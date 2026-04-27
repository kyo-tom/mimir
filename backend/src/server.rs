use std::sync::Arc;
use std::time::Instant;
use axum::{
    Router,
    extract::{
        State, Query, Path,
        ws::{WebSocket, WebSocketUpgrade, Message},
    },
    response::{IntoResponse, Json, Response},
    routing::get,
};
use serde::Deserialize;
use serde_json::{json, Value};
use tower_http::services::ServeDir;

use crate::agent::{AgentParams, run_agent};
use crate::history::{get_history, save_qa};
use crate::state::{AppState, SessionData};
use crate::tools::ShellCache;

pub fn create_router(state: Arc<AppState>) -> Router {
    let frontend_dir = std::env::var("MIMIR_FRONTEND_DIR")
        .unwrap_or_else(|_| "./frontend".to_string());

    Router::new()
        .route("/", get(index))
        .route("/api/projects", get(api_projects))
        .route("/api/refs/{project_name}", get(api_refs))
        .route("/api/session/{session_id}/clear", get(clear_session))
        .route("/api/history", get(api_history))
        .route("/ws/ask", get(ws_ask))
        .nest_service("/static", ServeDir::new(&frontend_dir))
        .with_state(state)
}

async fn index() -> Response {
    let frontend_dir = std::env::var("MIMIR_FRONTEND_DIR")
        .unwrap_or_else(|_| "./frontend".to_string());
    let path = format!("{frontend_dir}/index.html");
    match tokio::fs::read_to_string(&path).await {
        Ok(html) => axum::response::Html(html).into_response(),
        Err(_) => (axum::http::StatusCode::NOT_FOUND, "index.html not found").into_response(),
    }
}

fn find_projects_file() -> String {
    if let Ok(p) = std::env::var("MIMIR_PROJECTS_FILE") {
        return p;
    }
    // Try CWD, then parent (for when running from backend/ subdir)
    for candidate in &["./projects.yml", "../projects.yml"] {
        if std::path::Path::new(candidate).exists() {
            return candidate.to_string();
        }
    }
    "./projects.yml".to_string()
}

fn load_projects() -> std::collections::HashMap<String, String> {
    let path = find_projects_file();
    let content = match std::fs::read_to_string(&path) {
        Ok(c) => c,
        Err(_) => return Default::default(),
    };
    let data: serde_yaml::Value = match serde_yaml::from_str(&content) {
        Ok(v) => v,
        Err(_) => return Default::default(),
    };
    let mut map = std::collections::HashMap::new();
    if let Some(projects) = data["projects"].as_mapping() {
        for (k, v) in projects {
            if let (Some(key), Some(val)) = (k.as_str(), v.as_str()) {
                map.insert(key.to_string(), val.to_string());
            }
        }
    }
    map
}

async fn api_projects() -> Json<Value> {
    Json(json!(load_projects()))
}

async fn api_refs(Path(project_name): Path<String>) -> Json<Value> {
    let repo_url = load_projects().get(&project_name).cloned();
    let (branches, tags) = crate::tools::get_refs(&project_name, repo_url.as_deref()).await;
    Json(json!({ "branches": branches, "tags": tags }))
}

async fn clear_session(
    Path(session_id): Path<String>,
    State(state): State<Arc<AppState>>,
) -> Json<Value> {
    let mut sessions = state.sessions.lock().unwrap();
    sessions.remove(&session_id);
    Json(json!({"ok": true}))
}

#[derive(Deserialize)]
struct HistoryQuery {
    #[serde(default)]
    project: String,
    #[serde(default)]
    r#ref: String,
    #[serde(default = "default_limit")]
    limit: i64,
}

fn default_limit() -> i64 { 50 }

async fn api_history(
    State(state): State<Arc<AppState>>,
    Query(params): Query<HistoryQuery>,
) -> impl IntoResponse {
    let project = if params.project.is_empty() { None } else { Some(params.project.as_str()) };
    let git_ref = if params.r#ref.is_empty() { None } else { Some(params.r#ref.as_str()) };
    let limit = params.limit.min(200);
    match get_history(&state.db, project, git_ref, limit).await {
        Ok(rows) => Json(Value::Array(rows)).into_response(),
        Err(e) => (axum::http::StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn ws_ask(
    ws: WebSocketUpgrade,
    State(state): State<Arc<AppState>>,
) -> Response {
    ws.on_upgrade(move |socket| handle_ws(socket, state))
}

async fn handle_ws(mut socket: WebSocket, state: Arc<AppState>) {
    let raw = match socket.recv().await {
        Some(Ok(Message::Text(t))) => t,
        _ => return,
    };

    let payload: Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(e) => {
            let _ = socket.send(Message::Text(json!({"type":"error","text": e.to_string()}).to_string().into())).await;
            return;
        }
    };

    let project_name = payload["project_name"].as_str().unwrap_or("").trim().to_string();
    let git_ref = payload["git_ref"].as_str().unwrap_or("").trim().to_string();
    let question = payload["question"].as_str().unwrap_or("").trim().to_string();
    let session_id = payload["session_id"].as_str().unwrap_or("").trim().to_string();

    let mut repo_url = payload["repo_url"].as_str().unwrap_or("").trim().to_string();
    if repo_url.is_empty() && !project_name.is_empty() {
        if let Some(url) = load_projects().get(&project_name) {
            repo_url = url.clone();
        }
    }

    if repo_url.is_empty() || project_name.is_empty() || git_ref.is_empty() || question.is_empty() {
        let _ = socket.send(Message::Text(
            json!({"type":"error","text":"Missing required fields (repo_url not found in payload or projects.yml)."})
                .to_string()
                .into(),
        )).await;
        return;
    }

    // Extract session state; discard if git_ref changed (branch switch)
    let (initial_messages, shell_cache) = {
        let mut sessions = state.sessions.lock().unwrap();
        if !session_id.is_empty() {
            if let Some(data) = sessions.get_mut(&session_id) {
                data.last_accessed = Instant::now();
                if data.git_ref == git_ref {
                    (Some(data.messages.clone()), data.cache.clone())
                } else {
                    // Branch changed — reset session context but keep cache
                    (None, data.cache.clone())
                }
            } else {
                (None, Arc::new(ShellCache::new()))
            }
        } else {
            (None, Arc::new(ShellCache::new()))
        }
    };

    let params = AgentParams {
        repo_url,
        project_name: project_name.clone(),
        git_ref: git_ref.clone(),
        question: question.clone(),
        initial_messages,
    };

    let (event_tx, mut event_rx) = tokio::sync::mpsc::unbounded_channel::<Value>();
    let cache_ref = shell_cache.clone();

    // Run agent in a separate task
    let agent_handle = tokio::spawn(async move {
        let cache = cache_ref.as_ref();
        run_agent(params, event_tx, Some(cache)).await
    });

    // Forward events to WebSocket, accumulate answer
    let mut answer_parts: Vec<String> = Vec::new();
    while let Some(event) = event_rx.recv().await {
        if event["type"].as_str() == Some("text_delta") {
            if let Some(text) = event["text"].as_str() {
                answer_parts.push(text.to_string());
            }
        }
        if socket.send(Message::Text(event.to_string().into())).await.is_err() {
            break;
        }
    }

    let out_messages = agent_handle.await.unwrap_or_default();

    // Persist session
    if !session_id.is_empty() && !out_messages.is_empty() {
        let mut sessions = state.sessions.lock().unwrap();
        sessions.insert(
            session_id.clone(),
            SessionData {
                messages: out_messages,
                last_accessed: Instant::now(),
                cache: shell_cache.clone(),
                git_ref: git_ref.clone(),
            },
        );
    }

    // Save Q&A to history
    let answer = answer_parts.join("").trim().to_string();
    if !answer.is_empty() {
        let pool = state.db.clone();
        tokio::spawn(async move {
            if let Err(e) = save_qa(&pool, &project_name, &git_ref, &question, &answer).await {
                tracing::warn!("Failed to save history: {e}");
            }
        });
    }
}
