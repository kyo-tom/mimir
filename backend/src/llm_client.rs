use anyhow::{Context, Result};
use serde_json::{json, Value};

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
        let base_url = std::env::var("ANTHROPIC_BASE_URL")
            .unwrap_or_else(|_| "https://api.anthropic.com".to_string());
        let model = std::env::var("ANTHROPIC_MODEL")
            .unwrap_or_else(|_| "claude-sonnet-4-6".to_string());
        let api_key = std::env::var("ANTHROPIC_API_KEY").unwrap_or_default();

        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert("x-api-key", api_key.parse().unwrap_or_else(|_| reqwest::header::HeaderValue::from_static("")));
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
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<LlmResponse>> + Send + 'a>> {
        Box::pin(async move {
            let body = json!({
                "model": self.model,
                "max_tokens": 32000,
                "thinking": {"type": "adaptive"},
                "system": system,
                "tools": tools,
                "messages": messages
            });

            let url = format!("{}/v1/messages", self.base_url);
            let resp = self
                .client
                .post(&url)
                .json(&body)
                .send()
                .await
                .context("Anthropic API request failed")?;

            if !resp.status().is_success() {
                let status = resp.status();
                let text = resp.text().await.unwrap_or_default();
                anyhow::bail!("Anthropic API error {status}: {text}");
            }

            let data: Value = resp.json().await.context("Failed to parse Anthropic response")?;

            let mut content = Vec::new();
            if let Some(blocks) = data["content"].as_array() {
                for block in blocks {
                    match block["type"].as_str() {
                        Some("text") => {
                            let text = block["text"].as_str().unwrap_or("").to_string();
                            content.push(ContentBlock::Text(TextBlock { text }));
                        }
                        Some("tool_use") => {
                            let id = block["id"].as_str().unwrap_or("").to_string();
                            let name = block["name"].as_str().unwrap_or("").to_string();
                            let input = block["input"].clone();
                            content.push(ContentBlock::ToolUse(ToolUseBlock { id, name, input }));
                        }
                        _ => {} // ignore thinking blocks and other types (matches Python behavior)
                    }
                }
            }

            let stop_reason = data["stop_reason"].as_str().unwrap_or("end_turn").to_string();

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
        let base_url = std::env::var("OPENAI_BASE_URL")
            .unwrap_or_else(|_| "https://api.openai.com".to_string());
        let model = std::env::var("OPENAI_MODEL").unwrap_or_else(|_| "gpt-4o".to_string());
        let api_key = std::env::var("OPENAI_API_KEY").unwrap_or_else(|_| "none".to_string());

        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(
            reqwest::header::AUTHORIZATION,
            format!("Bearer {api_key}").parse().unwrap_or_else(|_| reqwest::header::HeaderValue::from_static("")),
        );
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
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<LlmResponse>> + Send + 'a>> {
        Box::pin(async move {
            let mut openai_msgs = vec![json!({"role": "system", "content": system})];
            openai_msgs.extend(to_openai_messages(messages));
            let openai_tools = to_openai_tools(tools);

            let body = json!({
                "model": self.model,
                "messages": openai_msgs,
                "tools": if openai_tools.is_empty() { Value::Null } else { Value::Array(openai_tools) },
                "tool_choice": if tools.is_empty() { Value::Null } else { json!("auto") }
            });

            let url = format!("{}/v1/chat/completions", self.base_url);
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

            let data: Value = resp.json().await.context("Failed to parse OpenAI response")?;
            let msg = &data["choices"][0]["message"];
            let mut content = Vec::new();

            if let Some(text) = msg["content"].as_str() {
                if !text.is_empty() {
                    content.push(ContentBlock::Text(TextBlock { text: text.to_string() }));
                }
            }

            let has_tool_calls = msg["tool_calls"].is_array();
            if let Some(tool_calls) = msg["tool_calls"].as_array() {
                for tc in tool_calls {
                    let id = tc["id"].as_str().unwrap_or("").to_string();
                    let name = tc["function"]["name"].as_str().unwrap_or("").to_string();
                    let input: Value = tc["function"]["arguments"]
                        .as_str()
                        .and_then(|s| serde_json::from_str(s).ok())
                        .unwrap_or(Value::Object(Default::default()));
                    content.push(ContentBlock::ToolUse(ToolUseBlock { id, name, input }));
                }
            }

            let stop_reason = if has_tool_calls { "tool_use" } else { "end_turn" }.to_string();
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
