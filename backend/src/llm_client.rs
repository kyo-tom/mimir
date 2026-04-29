use anyhow::{Context, Result};
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::mpsc::UnboundedSender;

// ── LlmConfig ─────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LlmConfig {
    pub protocol: String,
    pub api_key: String,
    pub model: String,
    pub base_url: String,
}

// ── Response types ────────────────────────────────────────────────────────────

#[derive(Debug)]
pub struct TextBlock {
    pub text: String,
}

#[derive(Debug)]
pub struct ToolUseBlock {
    pub id: String,
    pub name: String,
    pub input: Value,
}

#[derive(Debug)]
pub enum ContentBlock {
    Text(TextBlock),
    ToolUse(ToolUseBlock),
}

#[derive(Debug)]
pub struct LlmResponse {
    pub content: Vec<ContentBlock>,
    pub stop_reason: String, // "end_turn" | "tool_use"
}

// ── Trait ─────────────────────────────────────────────────────────────────────

pub trait LlmClient: Send + Sync {
    fn chat<'a>(
        &'a self,
        messages: &'a [Value],
        tools: &'a [Value],
        system: &'a str,
        event_tx: Option<UnboundedSender<Value>>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<LlmResponse>> + Send + 'a>>;
}

// ── Message conversion helpers ────────────────────────────────────────────────

fn to_openai_messages(messages: &[Value]) -> Vec<Value> {
    let mut out = Vec::new();
    for msg in messages {
        let role = msg["role"].as_str().unwrap_or("");
        let content = &msg["content"];

        if let Some(s) = content.as_str() {
            out.push(json!({"role": role, "content": s}));
            continue;
        }

        if let Some(arr) = content.as_array() {
            if role == "user" {
                let tool_results: Vec<&Value> = arr
                    .iter()
                    .filter(|b| b.get("type").and_then(|t| t.as_str()) == Some("tool_result"))
                    .collect();
                let plain: Vec<&Value> = arr
                    .iter()
                    .filter(|b| b.get("type").and_then(|t| t.as_str()) != Some("tool_result"))
                    .collect();

                if !plain.is_empty() {
                    let text: String = plain
                        .iter()
                        .map(|b| b.get("text").and_then(|t| t.as_str()).unwrap_or(""))
                        .collect();
                    out.push(json!({"role": "user", "content": text}));
                }
                for tr in tool_results {
                    let content_val = tr.get("content").cloned().unwrap_or(Value::Null);
                    let content_str = if content_val.is_string() {
                        content_val.as_str().unwrap().to_string()
                    } else {
                        content_val.to_string()
                    };
                    out.push(json!({
                        "role": "tool",
                        "tool_call_id": tr.get("tool_use_id").and_then(|v| v.as_str()).unwrap_or(""),
                        "content": content_str
                    }));
                }
            } else if role == "assistant" {
                let mut text_parts = Vec::new();
                let mut tool_calls = Vec::new();
                for b in arr {
                    match b.get("type").and_then(|t| t.as_str()) {
                        Some("text") => {
                            if let Some(t) = b.get("text").and_then(|t| t.as_str()) {
                                text_parts.push(t.to_string());
                            }
                        }
                        Some("tool_use") => {
                            let id = b.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                            let name = b.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                            let input = b.get("input").cloned().unwrap_or(Value::Null);
                            tool_calls.push(json!({
                                "id": id,
                                "type": "function",
                                "function": {
                                    "name": name,
                                    "arguments": input.to_string()
                                }
                            }));
                        }
                        _ => {}
                    }
                }
                let mut assistant_msg = json!({
                    "role": "assistant",
                    "content": text_parts.join("")
                });
                if !tool_calls.is_empty() {
                    assistant_msg["tool_calls"] = Value::Array(tool_calls);
                }
                out.push(assistant_msg);
            }
        }
    }
    out
}

fn to_openai_tools(tools: &[Value]) -> Vec<Value> {
    tools
        .iter()
        .map(|t| {
            json!({
                "type": "function",
                "function": {
                    "name": t["name"],
                    "description": t.get("description").cloned().unwrap_or(Value::Null),
                    "parameters": t["input_schema"]
                }
            })
        })
        .collect()
}

// ── Anthropic client ──────────────────────────────────────────────────────────

pub struct AnthropicClient {
    client: reqwest::Client,
    model: String,
    base_url: String,
}

impl AnthropicClient {
    pub fn new() -> Self {
        let api_key = std::env::var("ANTHROPIC_API_KEY").unwrap_or_default();
        let model = std::env::var("ANTHROPIC_MODEL")
            .unwrap_or_else(|_| "claude-sonnet-4-6".to_string());
        let base_url = std::env::var("ANTHROPIC_BASE_URL")
            .unwrap_or_else(|_| "https://api.anthropic.com".to_string());
        Self::with_config(api_key, model, base_url)
    }

    pub fn with_config(api_key: String, model: String, base_url: String) -> Self {
        let api_key = api_key.trim().to_string();
        let mut headers = reqwest::header::HeaderMap::new();
        // Send both headers: x-api-key for official Anthropic, Authorization for proxies
        if let Ok(v) = api_key.parse() {
            headers.insert("x-api-key", v);
        }
        if let Ok(v) = format!("Bearer {api_key}").parse() {
            headers.insert(reqwest::header::AUTHORIZATION, v);
        }
        if api_key.is_empty() {
            tracing::warn!("Anthropic api_key is empty");
        }
        headers.insert("anthropic-version", "2023-06-01".parse().unwrap());
        headers.insert(
            reqwest::header::CONTENT_TYPE,
            "application/json".parse().unwrap(),
        );

        let client = reqwest::Client::builder()
            .default_headers(headers)
            .timeout(std::time::Duration::from_secs(300))
            .build()
            .expect("Failed to build reqwest client");

        Self { client, model, base_url }
    }
}

impl LlmClient for AnthropicClient {
    fn chat<'a>(
        &'a self,
        messages: &'a [Value],
        tools: &'a [Value],
        system: &'a str,
        event_tx: Option<UnboundedSender<Value>>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<LlmResponse>> + Send + 'a>> {
        Box::pin(async move {
            let body = json!({
                "model": self.model,
                "max_tokens": 32000,
                "thinking": {"type": "adaptive"},
                "stream": true,
                "system": system,
                "tools": tools,
                "messages": messages
            });

            let url = format!("{}/v1/messages", self.base_url);
            tracing::info!(url = %url, model = %self.model, "Calling Anthropic API (streaming)");
            let resp = self
                .client
                .post(&url)
                .json(&body)
                .send()
                .await
                .with_context(|| format!("Anthropic API request failed (url={})", url))?;

            if !resp.status().is_success() {
                let status = resp.status();
                let text = resp.text().await.unwrap_or_default();
                anyhow::bail!("Anthropic API error {status}: {text}");
            }

            struct BlockAcc {
                block_type: String,
                text: String,
                id: String,
                name: String,
                json_buf: String,
            }

            let mut blocks: Vec<Option<BlockAcc>> = Vec::new();
            let mut stop_reason = "end_turn".to_string();
            let mut byte_buf: Vec<u8> = Vec::new();

            let mut stream = resp.bytes_stream();
            while let Some(chunk_result) = stream.next().await {
                let chunk = chunk_result.context("Stream read error")?;
                byte_buf.extend_from_slice(&chunk);

                loop {
                    let Some(pos) = byte_buf.iter().position(|&b| b == b'\n') else { break };
                    let line_bytes: Vec<u8> = byte_buf.drain(..=pos).collect();
                    let line = String::from_utf8_lossy(&line_bytes);
                    let line = line.trim_end_matches(|c| c == '\n' || c == '\r');

                    let Some(data) = line.strip_prefix("data: ") else { continue };
                    if data == "[DONE]" { continue; }
                    let Ok(event) = serde_json::from_str::<Value>(data) else { continue };

                    match event["type"].as_str() {
                        Some("content_block_start") => {
                            let idx = event["index"].as_u64().unwrap_or(0) as usize;
                            let cb = &event["content_block"];
                            let block_type = cb["type"].as_str().unwrap_or("").to_string();
                            let id = cb["id"].as_str().unwrap_or("").to_string();
                            let name = cb["name"].as_str().unwrap_or("").to_string();
                            if block_type == "thinking" {
                                tracing::info!("Thinking block started");
                            }
                            while blocks.len() <= idx { blocks.push(None); }
                            blocks[idx] = Some(BlockAcc {
                                block_type,
                                text: String::new(),
                                id,
                                name,
                                json_buf: String::new(),
                            });
                        }
                        Some("content_block_delta") => {
                            let idx = event["index"].as_u64().unwrap_or(0) as usize;
                            let delta = &event["delta"];
                            if let Some(Some(blk)) = blocks.get_mut(idx) {
                                match delta["type"].as_str() {
                                    Some("text_delta") => {
                                        if let Some(chunk) = delta["text"].as_str() {
                                            blk.text.push_str(chunk);
                                            if let Some(ref tx) = event_tx {
                                                let _ = tx.send(json!({"type": "text_delta", "text": chunk}));
                                            }
                                        }
                                    }
                                    Some("thinking_delta") => {
                                        if let Some(chunk) = delta["thinking"].as_str() {
                                            blk.text.push_str(chunk);
                                        }
                                    }
                                    Some("input_json_delta") => {
                                        if let Some(partial) = delta["partial_json"].as_str() {
                                            blk.json_buf.push_str(partial);
                                        }
                                    }
                                    _ => {}
                                }
                            }
                        }
                        Some("content_block_stop") => {
                            let idx = event["index"].as_u64().unwrap_or(0) as usize;
                            if let Some(Some(blk)) = blocks.get(idx) {
                                if blk.block_type == "thinking" {
                                    tracing::info!(len = blk.text.len(), "Thinking block completed");
                                }
                            }
                        }
                        Some("message_delta") => {
                            if let Some(reason) = event["delta"]["stop_reason"].as_str() {
                                stop_reason = reason.to_string();
                            }
                        }
                        _ => {}
                    }
                }
            }

            let mut content = Vec::new();
            for blk_opt in blocks {
                if let Some(blk) = blk_opt {
                    match blk.block_type.as_str() {
                        "text" if !blk.text.is_empty() => {
                            content.push(ContentBlock::Text(TextBlock { text: blk.text }));
                        }
                        "tool_use" => {
                            let input: Value = serde_json::from_str(&blk.json_buf)
                                .unwrap_or(Value::Object(Default::default()));
                            content.push(ContentBlock::ToolUse(ToolUseBlock {
                                id: blk.id,
                                name: blk.name,
                                input,
                            }));
                        }
                        _ => {}
                    }
                }
            }

            tracing::info!(stop_reason = %stop_reason, text_blocks = content.iter().filter(|b| matches!(b, ContentBlock::Text(_))).count(), tool_blocks = content.iter().filter(|b| matches!(b, ContentBlock::ToolUse(_))).count(), "Anthropic stream complete");

            if stop_reason == "max_tokens" {
                anyhow::bail!("回答被截断：模型输出超出 max_tokens 限制，请尝试缩短问题或减少上下文。");
            }

            Ok(LlmResponse { content, stop_reason })
        })
    }
}

// ── OpenAI client ─────────────────────────────────────────────────────────────

pub struct OpenAiClient {
    client: reqwest::Client,
    model: String,
    base_url: String,
}

impl OpenAiClient {
    pub fn new() -> Self {
        let api_key = std::env::var("OPENAI_API_KEY").unwrap_or_else(|_| "none".to_string());
        let model = std::env::var("OPENAI_MODEL").unwrap_or_else(|_| "gpt-4o".to_string());
        let base_url = std::env::var("OPENAI_BASE_URL")
            .unwrap_or_else(|_| "https://api.openai.com".to_string());
        Self::with_config(api_key, model, base_url)
    }

    pub fn with_config(api_key: String, model: String, base_url: String) -> Self {
        let api_key = api_key.trim().to_string();
        let mut headers = reqwest::header::HeaderMap::new();
        match format!("Bearer {api_key}").parse() {
            Ok(v) => { headers.insert(reqwest::header::AUTHORIZATION, v); }
            Err(_) => tracing::warn!("OpenAI api_key contains invalid characters, header not set"),
        };
        headers.insert(
            reqwest::header::CONTENT_TYPE,
            "application/json".parse().unwrap(),
        );

        let client = reqwest::Client::builder()
            .default_headers(headers)
            .timeout(std::time::Duration::from_secs(300))
            .build()
            .expect("Failed to build reqwest client");

        Self { client, model, base_url }
    }
}

impl LlmClient for OpenAiClient {
    fn chat<'a>(
        &'a self,
        messages: &'a [Value],
        tools: &'a [Value],
        system: &'a str,
        event_tx: Option<UnboundedSender<Value>>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<LlmResponse>> + Send + 'a>> {
        Box::pin(async move {
            let mut openai_msgs = vec![json!({"role": "system", "content": system})];
            openai_msgs.extend(to_openai_messages(messages));
            let openai_tools = to_openai_tools(tools);

            let body = json!({
                "model": self.model,
                "messages": openai_msgs,
                "tools": if openai_tools.is_empty() { Value::Null } else { Value::Array(openai_tools) },
                "tool_choice": if tools.is_empty() { Value::Null } else { json!("auto") },
                "stream": true
            });

            let url = format!("{}/v1/chat/completions", self.base_url);
            tracing::info!(url = %url, model = %self.model, "Calling OpenAI API (streaming)");
            let resp = self
                .client
                .post(&url)
                .json(&body)
                .send()
                .await
                .context("OpenAI API request failed")?;

            if !resp.status().is_success() {
                let status = resp.status();
                let text = resp.text().await.unwrap_or_default();
                anyhow::bail!("OpenAI API error {status}: {text}");
            }

            // SSE streaming: accumulate text and tool call deltas
            let mut text_buf = String::new();
            // tool_calls[index] -> (id, name, json_buf)
            let mut tool_calls: Vec<(String, String, String)> = Vec::new();
            let mut finish_reason = String::new();
            let mut byte_buf: Vec<u8> = Vec::new();

            let mut stream = resp.bytes_stream();
            while let Some(chunk_result) = stream.next().await {
                let chunk = chunk_result.context("OpenAI stream read error")?;
                byte_buf.extend_from_slice(&chunk);

                loop {
                    let Some(pos) = byte_buf.iter().position(|&b| b == b'\n') else { break };
                    let line_bytes: Vec<u8> = byte_buf.drain(..=pos).collect();
                    let line = String::from_utf8_lossy(&line_bytes);
                    let line = line.trim_end_matches(|c| c == '\n' || c == '\r');

                    let Some(data) = line.strip_prefix("data: ") else { continue };
                    if data == "[DONE]" { continue; }
                    let Ok(event) = serde_json::from_str::<Value>(data) else { continue };

                    let choice = &event["choices"][0];
                    let delta = &choice["delta"];

                    // Accumulate text content
                    if let Some(text_chunk) = delta["content"].as_str() {
                        if !text_chunk.is_empty() {
                            text_buf.push_str(text_chunk);
                            if let Some(ref tx) = event_tx {
                                let _ = tx.send(json!({"type": "text_delta", "text": text_chunk}));
                            }
                        }
                    }

                    // Accumulate tool call deltas
                    if let Some(tc_deltas) = delta["tool_calls"].as_array() {
                        for tc in tc_deltas {
                            let idx = tc["index"].as_u64().unwrap_or(0) as usize;
                            while tool_calls.len() <= idx {
                                tool_calls.push((String::new(), String::new(), String::new()));
                            }
                            if let Some(id) = tc["id"].as_str() {
                                tool_calls[idx].0 = id.to_string();
                            }
                            if let Some(name) = tc["function"]["name"].as_str() {
                                tool_calls[idx].1 = name.to_string();
                            }
                            if let Some(args) = tc["function"]["arguments"].as_str() {
                                tool_calls[idx].2.push_str(args);
                            }
                        }
                    }

                    if let Some(reason) = choice["finish_reason"].as_str() {
                        if !reason.is_empty() && reason != "null" {
                            finish_reason = reason.to_string();
                        }
                    }
                }
            }

            let mut content = Vec::new();
            if !text_buf.is_empty() {
                content.push(ContentBlock::Text(TextBlock { text: text_buf }));
            }
            for (id, name, json_buf) in tool_calls {
                let input: Value = serde_json::from_str(&json_buf)
                    .unwrap_or(Value::Object(Default::default()));
                content.push(ContentBlock::ToolUse(ToolUseBlock { id, name, input }));
            }

            let has_tools = content.iter().any(|b| matches!(b, ContentBlock::ToolUse(_)));
            let stop_reason = if has_tools || finish_reason == "tool_calls" {
                "tool_use"
            } else {
                "end_turn"
            }
            .to_string();

            tracing::info!(stop_reason = %stop_reason, "OpenAI stream complete");
            Ok(LlmResponse { content, stop_reason })
        })
    }
}

// ── Factory ───────────────────────────────────────────────────────────────────

pub fn create_client() -> Box<dyn LlmClient> {
    match std::env::var("LLM_PROTOCOL").as_deref() {
        Ok("openai") => Box::new(OpenAiClient::new()),
        _ => Box::new(AnthropicClient::new()),
    }
}

pub fn create_client_from_config(config: &LlmConfig) -> Box<dyn LlmClient> {
    let protocol = if config.protocol.is_empty() {
        std::env::var("LLM_PROTOCOL").unwrap_or_else(|_| "anthropic".to_string())
    } else {
        config.protocol.clone()
    };

    match protocol.as_str() {
        "openai" => {
            let api_key = if config.api_key.is_empty() {
                std::env::var("OPENAI_API_KEY").unwrap_or_default()
            } else {
                config.api_key.clone()
            };
            let model = if config.model.is_empty() {
                std::env::var("OPENAI_MODEL").unwrap_or_else(|_| "gpt-4o".to_string())
            } else {
                config.model.clone()
            };
            let base_url = if config.base_url.is_empty() {
                std::env::var("OPENAI_BASE_URL")
                    .unwrap_or_else(|_| "https://api.openai.com".to_string())
            } else {
                config.base_url.clone()
            };
            Box::new(OpenAiClient::with_config(api_key, model, base_url))
        }
        _ => {
            let api_key = if config.api_key.is_empty() {
                std::env::var("ANTHROPIC_API_KEY").unwrap_or_default()
            } else {
                config.api_key.clone()
            };
            let model = if config.model.is_empty() {
                std::env::var("ANTHROPIC_MODEL")
                    .unwrap_or_else(|_| "claude-sonnet-4-6".to_string())
            } else {
                config.model.clone()
            };
            let base_url = if config.base_url.is_empty() {
                std::env::var("ANTHROPIC_BASE_URL")
                    .unwrap_or_else(|_| "https://api.anthropic.com".to_string())
            } else {
                config.base_url.clone()
            };
            Box::new(AnthropicClient::with_config(api_key, model, base_url))
        }
    }
}
