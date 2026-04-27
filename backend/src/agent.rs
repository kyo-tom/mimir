use serde_json::{json, Value};
use tokio::sync::mpsc::UnboundedSender;
use once_cell::sync::Lazy;
use crate::llm_client::{create_client, ContentBlock};
use crate::tools::{self, ShellCache};

static SYSTEM_PROMPT: Lazy<String> = Lazy::new(|| {
    // Try candidate paths relative to CWD (supports running from root or backend/)
    for path in &["./backend/prompts/system.txt", "./prompts/system.txt"] {
        if let Ok(content) = std::fs::read_to_string(path) {
            tracing::info!("Loaded system prompt from {path}");
            return content;
        }
    }
    tracing::warn!("system.txt not found, using built-in fallback prompt");
    include_str!("../prompts/system.txt").to_string()
});

const TOOL_RESULT_BUDGET: usize = 40_000;
const CONCURRENT_SAFE_TOOLS: &[&str] = &["run_shell", "git_list_tags", "git_checkout"];

fn preview(s: &str, limit: usize) -> String {
    if s.len() > limit {
        format!("{}...", &s[..limit])
    } else {
        s.to_string()
    }
}

fn apply_tool_result_budget(messages: &[Value]) -> Vec<Value> {
    // Collect all tool_result positions (msg_idx, block_idx, block)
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

    // Newest-to-oldest: mark which fit in budget
    let mut chars_used = 0usize;
    let mut keep = std::collections::HashSet::new();
    for (i, j, block) in all_results.iter().rev() {
        let size = block["content"].as_str().map(|s| s.len()).unwrap_or(0);
        if chars_used + size <= TOOL_RESULT_BUDGET {
            keep.insert((*i, *j));
            chars_used += size;
        }
    }

    // Build tool_use_id → command lookup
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

    // Rebuild messages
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
    let client = create_client();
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
        let response = client.chat(&trimmed, &tool_defs, SYSTEM_PROMPT.as_str()).await?;

        let tool_use_blocks: Vec<_> = response
            .content
            .iter()
            .filter_map(|b| if let ContentBlock::ToolUse(t) = b { Some(t) } else { None })
            .collect();

        // Emit text only on final turn (no tool calls)
        if tool_use_blocks.is_empty() {
            for block in &response.content {
                if let ContentBlock::Text(t) = block {
                    let _ = event_tx.send(json!({"type": "text_delta", "text": t.text}));
                }
            }
        }

        // Store assistant turn as plain dicts (preserve thinking blocks for multi-turn)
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

        if response.stop_reason == "end_turn" || tool_use_blocks.is_empty() {
            break;
        }

        // Split into serial (clone) and parallel
        let clone_blocks: Vec<_> = tool_use_blocks
            .iter()
            .filter(|b| !CONCURRENT_SAFE_TOOLS.contains(&b.name.as_str()))
            .collect();
        let parallel_blocks: Vec<_> = tool_use_blocks
            .iter()
            .filter(|b| CONCURRENT_SAFE_TOOLS.contains(&b.name.as_str()))
            .collect();

        let mut results: std::collections::HashMap<String, String> = std::collections::HashMap::new();

        // Serial: git_clone_or_update with progress
        for tb in &clone_blocks {
            let _ = event_tx.send(json!({
                "type": "tool_start",
                "id": tb.id,
                "tool": tb.name,
                "input": tb.input,
                "cmd_kind": null
            }));

            let (progress_tx, mut progress_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
            let repo_url = tb.input["repo_url"].as_str().unwrap_or("").to_string();
            let project_name = tb.input["project_name"].as_str().unwrap_or("").to_string();
            let tool_name = tb.name.clone();
            let tool_id = tb.id.clone();
            let tool_input = tb.input.clone();

            let result = if tool_name == "git_clone_or_update" {
                let clone_fut = tools::git_clone_or_update(&repo_url, &project_name, Some(progress_tx));
                tokio::pin!(clone_fut);
                loop {
                    tokio::select! {
                        res = &mut clone_fut => {
                            // drain remaining progress
                            while let Ok(msg) = progress_rx.try_recv() {
                                let _ = event_tx.send(json!({"type": "progress", "text": msg}));
                            }
                            break res;
                        }
                        Some(msg) = progress_rx.recv() => {
                            let _ = event_tx.send(json!({"type": "progress", "text": msg}));
                        }
                    }
                }
            } else {
                execute_single(tool_name.as_str(), &tool_input).await
            };

            let _ = event_tx.send(json!({
                "type": "tool_end",
                "id": tool_id,
                "tool": tb.name,
                "result": preview(&result, 500)
            }));
            results.insert(tb.id.clone(), result);
        }

        // Emit tool_start for parallel tools
        for tb in &parallel_blocks {
            let cmd_kind = if tb.name == "run_shell" {
                let cmd = tb.input["command"].as_str().unwrap_or("");
                Some(tools::classify_command(cmd))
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

        // Apply shell cache
        let mut cache_checked: Vec<(String, Option<String>)> = Vec::new();
        for tb in &parallel_blocks {
            if tb.name == "run_shell" {
                if let Some(cache) = shell_cache {
                    let proj = tb.input["project_name"].as_str().unwrap_or("");
                    let cmd = tb.input["command"].as_str().unwrap_or("");
                    cache_checked.push((tb.id.clone(), cache.get(proj, cmd)));
                } else {
                    cache_checked.push((tb.id.clone(), None));
                }
            } else {
                cache_checked.push((tb.id.clone(), None));
            }
        }

        let mut parallel_results: Vec<(String, String, bool)> = Vec::new();
        let mut uncached_futs = Vec::new();
        let mut uncached_ids = Vec::new();

        for (i, tb) in parallel_blocks.iter().enumerate() {
            if let Some(cached) = &cache_checked[i].1 {
                parallel_results.push((tb.id.clone(), cached.clone(), true));
            } else {
                let name = tb.name.clone();
                let input = tb.input.clone();
                let id = tb.id.clone();
                uncached_ids.push(id.clone());
                uncached_futs.push(async move {
                    (id, execute_single(&name, &input).await)
                });
            }
        }

        let uncached: Vec<(String, String)> = futures::future::join_all(uncached_futs).await;

        // Cache successful run_shell results
        for (id, res) in &uncached {
            if let Some(pos) = parallel_blocks.iter().position(|b| &b.id == id) {
                let tb = parallel_blocks[pos];
                if tb.name == "run_shell" {
                    if let Some(cache) = shell_cache {
                        if !res.starts_with("Blocked:") && !res.starts_with("Command failed") && !res.starts_with("Error") && !res.starts_with("(no output)") {
                            let proj = tb.input["project_name"].as_str().unwrap_or("");
                            let cmd = tb.input["command"].as_str().unwrap_or("");
                            cache.set(proj, cmd, res.clone());
                        }
                    }
                }
                if tb.name == "git_checkout" {
                    if let Some(cache) = shell_cache {
                        let proj = tb.input["project_name"].as_str().unwrap_or("");
                        cache.invalidate_project(proj);
                    }
                }
            }
            parallel_results.push((id.clone(), res.clone(), false));
        }

        // Emit tool_end for parallel results
        for (id, res, is_hit) in &parallel_results {
            let tb_match = parallel_blocks.iter().find(|b| &b.id == id);
            let tool_name = tb_match.map(|b| b.name.as_str()).unwrap_or("");
            if *is_hit {
                let _ = event_tx.send(json!({"type": "tool_cache_hit", "id": id, "tool": tool_name}));
            }
            let _ = event_tx.send(json!({
                "type": "tool_end",
                "id": id,
                "tool": tool_name,
                "result": preview(res, 500)
            }));
            results.insert(id.clone(), res.clone());
        }

        // Assemble tool_results in original order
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

async fn execute_single(name: &str, input: &Value) -> String {
    match name {
        "git_clone_or_update" => {
            let repo_url = input["repo_url"].as_str().unwrap_or("");
            let project_name = input["project_name"].as_str().unwrap_or("");
            tools::git_clone_or_update(repo_url, project_name, None).await
        }
        "git_checkout" => {
            let project_name = input["project_name"].as_str().unwrap_or("");
            let git_ref = input["ref"].as_str().unwrap_or("");
            tools::git_checkout(project_name, git_ref).await
        }
        "git_list_tags" => {
            let project_name = input["project_name"].as_str().unwrap_or("");
            tools::git_list_tags(project_name).await
        }
        "run_shell" => {
            let project_name = input["project_name"].as_str().unwrap_or("");
            let command = input["command"].as_str().unwrap_or("");
            tools::run_shell(project_name, command).await
        }
        _ => format!("Unknown tool: {name}"),
    }
}
