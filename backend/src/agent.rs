use serde_json::{json, Value};
use tokio::sync::mpsc::UnboundedSender;
use once_cell::sync::Lazy;
use crate::llm_client::{create_client_from_config, ContentBlock, LlmConfig};
use crate::tools::{self, ShellCache};

static SYSTEM_PROMPT: Lazy<String> = Lazy::new(|| {
    // Try candidate paths relative to CWD (supports running from root or backend/)
    for path in &["./backend/config/system.txt", "./config/system.txt"] {
        if let Ok(content) = std::fs::read_to_string(path) {
            tracing::info!("Loaded system prompt from {path}");
            return content;
        }
    }
    tracing::warn!("system.txt not found, using built-in fallback prompt");
    include_str!("../config/system.txt").to_string()
});

const TOOL_RESULT_BUDGET: usize = 40_000;
// All remaining tools (run_shell, git_list_tags) are safe to run in parallel.

fn preview(s: &str, limit: usize) -> String {
    if s.len() > limit {
        let cut = s.char_indices()
            .map(|(i, _)| i)
            .take_while(|&i| i < limit)
            .last()
            .unwrap_or(0);
        format!("{}...", &s[..cut])
    } else {
        s.to_string()
    }
}

fn apply_tool_result_budget(messages: &[Value]) -> Vec<Value> {
    let mut all_results: Vec<(usize, usize, &Value)> = Vec::new();
    for (i, msg) in messages.iter().enumerate() {
        if msg["role"].as_str() != Some("user") {
            continue;
        }
        if let Some(content) = msg["content"].as_array() {
            for (j, block) in content.iter().enumerate() {
                if block["type"].as_str() == Some("tool_result") {
                    all_results.push((i, j, block));
                }
            }
        }
    }

    if all_results.is_empty() {
        return messages.to_vec();
    }

    let mut chars_used = 0usize;
    let mut keep = std::collections::HashSet::new();
    for (i, j, block) in all_results.iter().rev() {
        let size = block["content"].as_str().map(|s| s.len()).unwrap_or(0);
        if chars_used + size <= TOOL_RESULT_BUDGET {
            keep.insert((*i, *j));
            chars_used += size;
        }
    }

    let mut tid_to_cmd: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for msg in messages.iter() {
        if msg["role"].as_str() != Some("assistant") {
            continue;
        }
        if let Some(content) = msg["content"].as_array() {
            for block in content {
                if block["type"].as_str() == Some("tool_use") {
                    let id = block["id"].as_str().unwrap_or("").to_string();
                    let cmd = block["input"]["command"]
                        .as_str()
                        .or_else(|| block["name"].as_str())
                        .unwrap_or("?")
                        .to_string();
                    tid_to_cmd.insert(id, cmd);
                }
            }
        }
    }

    let mut result = Vec::new();
    for (i, msg) in messages.iter().enumerate() {
        if msg["role"].as_str() != Some("user") || !msg["content"].is_array() {
            result.push(msg.clone());
            continue;
        }
        let content = msg["content"].as_array().unwrap();
        let new_content: Vec<Value> = content
            .iter()
            .enumerate()
            .map(|(j, block)| {
                if block["type"].as_str() == Some("tool_result") && !keep.contains(&(i, j)) {
                    let original_len = block["content"].as_str().map(|s| s.len()).unwrap_or(0);
                    let tid = block["tool_use_id"].as_str().unwrap_or("");
                    let cmd = tid_to_cmd.get(tid).cloned().unwrap_or_else(|| "?".to_string());
                    let ellipsis = if cmd.len() > 60 { "..." } else { "" };
                    let summary = format!(
                        "[cmd: {}{} → {original_len} chars, evicted from context]",
                        &cmd[..cmd.len().min(60)],
                        ellipsis
                    );
                    let mut evicted = block.clone();
                    evicted["content"] = json!(summary);
                    evicted
                } else {
                    block.clone()
                }
            })
            .collect();
        let mut new_msg = msg.clone();
        new_msg["content"] = Value::Array(new_content);
        result.push(new_msg);
    }
    result
}

pub struct AgentParams {
    pub repo_url: String,
    pub project_name: String,
    pub git_ref: String,
    pub question: String,
    pub initial_messages: Option<Vec<Value>>,
    pub llm_config: LlmConfig,
    pub work_dir: std::path::PathBuf,
}

/// Run the agentic loop, sending events to `event_tx`.
/// Returns the final message list (for session storage).
pub async fn run_agent(
    params: AgentParams,
    event_tx: UnboundedSender<Value>,
    shell_cache: Option<&ShellCache>,
) -> Vec<Value> {
    match run_agent_inner(params, &event_tx, shell_cache).await {
        Ok(messages) => {
            let _ = event_tx.send(json!({"type": "done"}));
            messages
        }
        Err(e) => {
            tracing::error!("Agent error: {:#}", e);
            let _ = event_tx.send(json!({"type": "error", "text": e.to_string()}));
            vec![]
        }
    }
}

async fn run_agent_inner(
    params: AgentParams,
    event_tx: &UnboundedSender<Value>,
    shell_cache: Option<&ShellCache>,
) -> anyhow::Result<Vec<Value>> {
    let work_dir = params.work_dir.clone();
    let client = create_client_from_config(&params.llm_config);
    let tool_defs = tools::tool_definitions();

    let mut messages: Vec<Value> = if let Some(initial) = params.initial_messages {
        let user_msg = format!(
            "（后续问题，项目同前，版本/Tag: {}）\n问题: {}\n\n请用中文回答。",
            params.git_ref, params.question
        );
        let mut msgs = initial;
        msgs.push(json!({"role": "user", "content": user_msg}));
        msgs
    } else {
        let user_msg = format!(
            "项目: {}\nGit仓库: {}\n版本/Tag: {}\n\n问题: {}\n\n请用中文回答。",
            params.project_name, params.repo_url, params.git_ref, params.question
        );
        vec![json!({"role": "user", "content": user_msg})]
    };

    loop {
        let trimmed = apply_tool_result_budget(&messages);
        let _ = event_tx.send(json!({"type": "llm_start"}));
        let response = {
            let mut attempt = 0u32;
            loop {
                match client.chat(&trimmed, &tool_defs, SYSTEM_PROMPT.as_str(), Some(event_tx.clone())).await {
                    Ok(r) => {
                        let has_text = r.content.iter().any(|b| matches!(b, ContentBlock::Text(_)));
                        let has_tools = r.content.iter().any(|b| matches!(b, ContentBlock::ToolUse(_)));
                        // Thinking-only response: model consumed all tokens thinking, no answer produced
                        if r.stop_reason == "end_turn" && !has_text && !has_tools && attempt < 2 {
                            attempt += 1;
                            tracing::warn!("LLM returned thinking-only response (no text), retrying ({attempt}/2)");
                            let _ = event_tx.send(json!({
                                "type": "progress",
                                "text": format!("模型未生成回答，正在重试（{attempt}/2）…")
                            }));
                            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                            continue;
                        }
                        break r;
                    }
                    Err(e) if attempt < 2 => {
                        attempt += 1;
                        tracing::warn!("LLM request failed, retrying ({attempt}/2): {e:#}");
                        let _ = event_tx.send(json!({
                            "type": "progress",
                            "text": format!("网络异常，正在重试（{attempt}/2）…")
                        }));
                        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                    }
                    Err(e) => return Err(e),
                }
            }
        };

        let tool_use_blocks: Vec<_> = response
            .content
            .iter()
            .filter_map(|b| if let ContentBlock::ToolUse(t) = b { Some(t) } else { None })
            .filter(|t| !t.name.is_empty() && t.name != "null")
            .collect();

        let text_preview: String = response.content.iter()
            .filter_map(|b| if let ContentBlock::Text(t) = b { Some(t.text.chars().take(200).collect::<String>()) } else { None })
            .collect::<Vec<_>>()
            .join(" | ");
        tracing::info!(
            stop_reason = %response.stop_reason,
            tool_calls = tool_use_blocks.len(),
            text_blocks = response.content.iter().filter(|b| matches!(b, ContentBlock::Text(_))).count(),
            text_preview = %text_preview,
            "LLM response"
        );

        // Text is now streamed in real-time by the LLM client

        let assistant_content: Vec<Value> = response
            .content
            .iter()
            .filter_map(|b| match b {
                ContentBlock::Text(t) => Some(json!({"type": "text", "text": t.text})),
                ContentBlock::ToolUse(t) => Some(json!({
                    "type": "tool_use",
                    "id": t.id,
                    "name": t.name,
                    "input": t.input
                })),
            })
            .collect();
        messages.push(json!({"role": "assistant", "content": assistant_content}));

        if tool_use_blocks.is_empty() {
            break;
        }

        let mut results: std::collections::HashMap<String, String> = std::collections::HashMap::new();

        // Emit tool_start for all tools
        for tb in &tool_use_blocks {
            let cmd_kind = if tb.name == "run_shell" {
                Some(tools::classify_command(tb.input["command"].as_str().unwrap_or("")))
            } else {
                None
            };
            let _ = event_tx.send(json!({
                "type": "tool_start",
                "id": tb.id,
                "tool": tb.name,
                "input": tb.input,
                "cmd_kind": cmd_kind
            }));
        }

        // Check shell cache; collect uncached tools for parallel execution
        let mut uncached_futs = Vec::new();
        for tb in &tool_use_blocks {
            if tb.name == "run_shell" {
                if let Some(cache) = shell_cache {
                    let proj = tb.input["project_name"].as_str().unwrap_or("");
                    let cmd = tb.input["command"].as_str().unwrap_or("");
                    if let Some(cached) = cache.get(proj, cmd) {
                        let _ = event_tx.send(json!({"type": "tool_cache_hit", "id": tb.id, "tool": tb.name}));
                        let _ = event_tx.send(json!({
                            "type": "tool_end",
                            "id": tb.id,
                            "tool": tb.name,
                            "result": preview(&cached, 500)
                        }));
                        results.insert(tb.id.clone(), cached);
                        continue;
                    }
                }
            }
            let name = tb.name.clone();
            let input = tb.input.clone();
            let id = tb.id.clone();
            let wd = work_dir.clone();
            uncached_futs.push(async move { (id, execute_single(&name, &input, &wd).await) });
        }

        // Run uncached tools in parallel
        let uncached: Vec<(String, String)> = futures::future::join_all(uncached_futs).await;
        for (id, res) in &uncached {
            let tb_match = tool_use_blocks.iter().find(|b| &b.id == id);
            let tool_name = tb_match.map(|b| b.name.as_str()).unwrap_or("");
            if tool_name == "run_shell" {
                if let Some(cache) = shell_cache {
                    if let Some(tb) = tb_match {
                        if !res.starts_with("Blocked:") && !res.starts_with("Command failed")
                            && !res.starts_with("Error") && !res.starts_with("(no output)")
                        {
                            let proj = tb.input["project_name"].as_str().unwrap_or("");
                            let cmd = tb.input["command"].as_str().unwrap_or("");
                            cache.set(proj, cmd, res.clone());
                        }
                    }
                }
            }
            let _ = event_tx.send(json!({
                "type": "tool_end",
                "id": id,
                "tool": tool_name,
                "result": preview(res, 500)
            }));
            results.insert(id.clone(), res.clone());
        }

        let tool_results: Vec<Value> = tool_use_blocks
            .iter()
            .map(|tb| json!({
                "type": "tool_result",
                "tool_use_id": tb.id,
                "content": results.get(&tb.id).cloned().unwrap_or_default()
            }))
            .collect();
        messages.push(json!({"role": "user", "content": tool_results}));
    }

    Ok(messages)
}

async fn execute_single(name: &str, input: &Value, work_dir: &std::path::Path) -> String {
    match name {
        "git_list_tags" => {
            let project_name = input["project_name"].as_str().unwrap_or("");
            tools::git_list_tags(project_name).await
        }
        "run_shell" => {
            let command = input["command"].as_str().unwrap_or("");
            tools::run_shell(work_dir, command).await
        }
        _ => format!("Unknown tool: {name}"),
    }
}
