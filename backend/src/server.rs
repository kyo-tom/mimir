use std::sync::Arc;
use std::time::Instant;
use axum::{
    Router,
    extract::{
        State, Query, Path,
        ws::{WebSocket, WebSocketUpgrade, Message},
    },
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Json, Response},
    routing::{delete, get, post, put},
};
use serde::Deserialize;
use sqlx::Row;
use serde_json::{json, Value};
use tower_http::services::ServeDir;

use crate::agent::{AgentParams, run_agent};
use crate::auth;
use crate::history::{delete_session, get_history, get_user_stats, save_qa, set_session_pinned};
use crate::llm_client::LlmConfig;
use crate::state::{AppState, SessionData};
use crate::tools::ShellCache;
use crate::user;

pub fn create_router(state: Arc<AppState>) -> Router {
    let frontend_dir = std::env::var("MIMIR_FRONTEND_DIR")
        .unwrap_or_else(|_| "./frontend".to_string());

    Router::new()
        .route("/", get(index))
        .route("/api/projects", get(api_projects))
        .route("/api/refs/{project_name}", get(api_refs))
        .route("/api/session/{session_id}/clear", get(clear_session))
        .route("/api/history", get(api_history))
        .route("/api/history/session/{session_id}", delete(api_delete_session))
        .route("/api/history/session/{session_id}/pin", put(api_pin_session))
        .route("/api/auth/login", post(auth_login))
        .route("/api/auth/register", post(auth_register))
        .route("/api/auth/me", get(auth_me))
        .route("/api/profile/llm", get(profile_get_llm).put(profile_update_llm))
        .route("/api/profile/password", put(profile_change_password))
        .route("/api/profile/stats", get(profile_stats))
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
        Err(_) => (StatusCode::NOT_FOUND, "index.html not found").into_response(),
    }
}

fn find_projects_file() -> String {
    if let Ok(p) = std::env::var("MIMIR_PROJECTS_FILE") {
        return p;
    }
    for candidate in &["./config/projects.yml", "./projects.yml"] {
        if std::path::Path::new(candidate).exists() {
            return candidate.to_string();
        }
    }
    "./config/projects.yml".to_string()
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

fn extract_user_id(headers: &HeaderMap, secret: &str) -> Option<i64> {
    let token = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .unwrap_or("");
    auth::verify_token(token, secret)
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

// ── Auth endpoints ─────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct LoginRequest {
    username: String,
    password: String,
}

async fn auth_login(
    State(state): State<Arc<AppState>>,
    Json(body): Json<LoginRequest>,
) -> impl IntoResponse {
    let Some((user_id, password_hash, user)) =
        user::get_user_by_username(&state.db, &body.username).await
    else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error": "Invalid credentials"})),
        )
            .into_response();
    };

    let password = body.password.clone();
    let is_valid = tokio::task::spawn_blocking(move || {
        auth::verify_password(&password, &password_hash)
    })
    .await
    .unwrap_or(false);

    if !is_valid {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error": "Invalid credentials"})),
        )
            .into_response();
    }

    auth::increment_login_count(&state.db, user_id).await;
    let token = auth::create_token(user_id, &state.jwt_secret);
    Json(json!({
        "token": token,
        "user": {
            "id": user.id,
            "username": user.username,
        }
    }))
    .into_response()
}

async fn auth_register(
    State(state): State<Arc<AppState>>,
    Json(body): Json<LoginRequest>,
) -> impl IntoResponse {
    if body.username.trim().is_empty() || body.password.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": "用户名和密码不能为空"})),
        )
            .into_response();
    }

    let password = body.password.clone();
    let password_hash =
        match tokio::task::spawn_blocking(move || auth::hash_password(&password)).await {
            Ok(h) => h,
            Err(_) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({"error": "内部错误"})),
                )
                    .into_response()
            }
        };

    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64();

    let result = sqlx::query(
        "INSERT INTO users (username, password_hash, created_at) VALUES (?, ?, ?)",
    )
    .bind(body.username.trim())
    .bind(&password_hash)
    .bind(ts)
    .execute(&state.db)
    .await;

    match result {
        Ok(r) => {
            let user_id = r.last_insert_rowid();
            let token = auth::create_token(user_id, &state.jwt_secret);
            Json(json!({
                "token": token,
                "user": { "id": user_id, "username": body.username.trim() }
            }))
            .into_response()
        }
        Err(e) if e.to_string().contains("UNIQUE") => (
            StatusCode::CONFLICT,
            Json(json!({"error": "用户名已存在"})),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

async fn auth_me(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let Some(user_id) = extract_user_id(&headers, &state.jwt_secret) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": "Unauthorized"}))).into_response();
    };
    match user::get_user_by_id(&state.db, user_id).await {
        Some(u) => Json(json!({"id": u.id, "username": u.username})).into_response(),
        None => (StatusCode::UNAUTHORIZED, Json(json!({"error": "User not found"}))).into_response(),
    }
}

// ── Profile endpoints ──────────────────────────────────────────────────────────

async fn profile_get_llm(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let Some(user_id) = extract_user_id(&headers, &state.jwt_secret) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": "Unauthorized"}))).into_response();
    };
    match user::get_user_by_id(&state.db, user_id).await {
        Some(u) => {
            let cfg = u.to_llm_config();
            Json(json!({
                "protocol": cfg.protocol,
                "api_key": cfg.api_key,
                "model": cfg.model,
                "base_url": cfg.base_url,
            }))
            .into_response()
        }
        None => {
            (StatusCode::UNAUTHORIZED, Json(json!({"error": "User not found"}))).into_response()
        }
    }
}

async fn profile_update_llm(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(config): Json<LlmConfig>,
) -> impl IntoResponse {
    let Some(user_id) = extract_user_id(&headers, &state.jwt_secret) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": "Unauthorized"}))).into_response();
    };
    match user::update_llm_config(&state.db, user_id, &config).await {
        Ok(_) => Json(json!({"ok": true})).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
struct ChangePasswordRequest {
    current_password: String,
    new_password: String,
}

async fn profile_change_password(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<ChangePasswordRequest>,
) -> impl IntoResponse {
    let Some(user_id) = extract_user_id(&headers, &state.jwt_secret) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": "Unauthorized"}))).into_response();
    };
    if body.new_password.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({"error": "新密码不能为空"}))).into_response();
    }

    // Fetch current password hash
    let row = sqlx::query("SELECT password_hash FROM users WHERE id = ?")
        .bind(user_id)
        .fetch_optional(&state.db)
        .await;
    let hash = match row {
        Ok(Some(r)) => r.get::<String, _>("password_hash"),
        _ => return (StatusCode::UNAUTHORIZED, Json(json!({"error": "用户不存在"}))).into_response(),
    };

    // Verify current password
    let current = body.current_password.clone();
    let valid = tokio::task::spawn_blocking(move || auth::verify_password(&current, &hash))
        .await
        .unwrap_or(false);
    if !valid {
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": "当前密码错误"}))).into_response();
    }

    // Hash new password and update
    let new_pw = body.new_password.clone();
    let new_hash = match tokio::task::spawn_blocking(move || auth::hash_password(&new_pw)).await {
        Ok(h) => h,
        Err(_) => return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error": "内部错误"}))).into_response(),
    };
    match sqlx::query("UPDATE users SET password_hash = ? WHERE id = ?")
        .bind(&new_hash)
        .bind(user_id)
        .execute(&state.db)
        .await
    {
        Ok(_) => Json(json!({"ok": true})).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error": e.to_string()}))).into_response(),
    }
}

async fn profile_stats(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let Some(user_id) = extract_user_id(&headers, &state.jwt_secret) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": "Unauthorized"}))).into_response();
    };
    match get_user_stats(&state.db, user_id).await {
        Ok((question_count, login_count)) => Json(json!({
            "question_count": question_count,
            "login_count": login_count,
        }))
        .into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error": e.to_string()}))).into_response(),
    }
}

// ── History ────────────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct HistoryQuery {
    #[serde(default)]
    project: String,
    #[serde(default)]
    r#ref: String,
    #[serde(default = "default_limit")]
    limit: i64,
}

fn default_limit() -> i64 {
    50
}

async fn api_history(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(params): Query<HistoryQuery>,
) -> impl IntoResponse {
    let Some(user_id) = extract_user_id(&headers, &state.jwt_secret) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": "Unauthorized"}))).into_response();
    };
    let project = if params.project.is_empty() { None } else { Some(params.project.as_str()) };
    let git_ref = if params.r#ref.is_empty() { None } else { Some(params.r#ref.as_str()) };
    let limit = params.limit.min(200);
    match get_history(&state.db, user_id, project, git_ref, limit).await {
        Ok(rows) => Json(Value::Array(rows)).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn api_delete_session(
    Path(session_id): Path<String>,
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let Some(user_id) = extract_user_id(&headers, &state.jwt_secret) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": "Unauthorized"}))).into_response();
    };
    match delete_session(&state.db, &session_id, user_id).await {
        Ok(_) => Json(json!({"ok": true})).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error": e.to_string()}))).into_response(),
    }
}

#[derive(Deserialize)]
struct PinRequest {
    pinned: bool,
}

async fn api_pin_session(
    Path(session_id): Path<String>,
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<PinRequest>,
) -> impl IntoResponse {
    let Some(user_id) = extract_user_id(&headers, &state.jwt_secret) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": "Unauthorized"}))).into_response();
    };
    match set_session_pinned(&state.db, &session_id, user_id, body.pinned).await {
        Ok(_) => Json(json!({"ok": true})).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error": e.to_string()}))).into_response(),
    }
}

// ── WebSocket ──────────────────────────────────────────────────────────────────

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
            let _ = socket
                .send(Message::Text(
                    json!({"type":"error","text": e.to_string()}).to_string().into(),
                ))
                .await;
            return;
        }
    };

    // Authenticate via token in payload
    let token = payload["token"].as_str().unwrap_or("");
    let Some(user_id) = auth::verify_token(token, &state.jwt_secret) else {
        let _ = socket
            .send(Message::Text(
                json!({"type":"error","text":"Unauthorized: invalid or missing token"})
                    .to_string()
                    .into(),
            ))
            .await;
        return;
    };

    // Get user's LLM config
    let llm_config = match user::get_user_by_id(&state.db, user_id).await {
        Some(u) => {
            let cfg = u.to_llm_config();
            if cfg.api_key.is_empty() {
                let _ = socket
                    .send(Message::Text(
                        json!({"type":"error","text":"请先在左下角 Settings → LLM 配置中填写您的 API Key，再开始问答。"})
                            .to_string()
                            .into(),
                    ))
                    .await;
                return;
            }
            tracing::info!(
                user_id,
                protocol = %cfg.protocol,
                api_key_len = cfg.api_key.len(),
                api_key_prefix = %if cfg.api_key.len() >= 8 { &cfg.api_key[..8] } else { &cfg.api_key },
                model = %cfg.model,
                base_url = %cfg.base_url,
                "WS: using LLM config"
            );
            cfg
        }
        None => {
            let _ = socket
                .send(Message::Text(
                    json!({"type":"error","text":"User not found"}).to_string().into(),
                ))
                .await;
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
        let _ = socket
            .send(Message::Text(
                json!({"type":"error","text":"Missing required fields (repo_url not found in payload or projects.yml)."})
                    .to_string()
                    .into(),
            ))
            .await;
        return;
    }

    // Prepare repository: clone/fetch + checkout + pull (with live progress)
    let work_dir = {
        let (prep_tx, mut prep_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
        let prep_fut = crate::tools::prepare_repo(&repo_url, &project_name, &git_ref, Some(prep_tx));
        tokio::pin!(prep_fut);
        let prep_result = loop {
            tokio::select! {
                result = &mut prep_fut => {
                    while let Ok(msg) = prep_rx.try_recv() {
                        let _ = socket.send(Message::Text(
                            json!({"type": "progress", "text": msg}).to_string().into(),
                        )).await;
                    }
                    break result;
                }
                Some(msg) = prep_rx.recv() => {
                    let _ = socket.send(Message::Text(
                        json!({"type": "progress", "text": msg}).to_string().into(),
                    )).await;
                }
            }
        };
        match prep_result {
            Ok(dir) => dir,
            Err(e) => {
                let _ = socket.send(Message::Text(
                    json!({"type": "error", "text": e}).to_string().into(),
                )).await;
                return;
            }
        }
    };

    // Extract session state; discard if git_ref changed (branch switch)
    let (initial_messages, shell_cache) = {
        let mut sessions = state.sessions.lock().unwrap();
        if !session_id.is_empty() {
            if let Some(data) = sessions.get_mut(&session_id) {
                data.last_accessed = Instant::now();
                if data.git_ref == git_ref {
                    (Some(data.messages.clone()), data.cache.clone())
                } else {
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
        llm_config,
        work_dir,
    };

    let (event_tx, mut event_rx) = tokio::sync::mpsc::unbounded_channel::<Value>();
    let cache_ref = shell_cache.clone();

    let agent_handle = tokio::spawn(async move {
        let cache = cache_ref.as_ref();
        run_agent(params, event_tx, Some(cache)).await
    });

    // Forward events to WebSocket; simultaneously watch for client disconnect.
    // Without the select!, a long LLM thinking phase (no events) would block
    // event_rx.recv() and delay detection of client closure by up to minutes.
    let mut answer_parts: Vec<String> = Vec::new();
    let mut client_disconnected = false;
    loop {
        tokio::select! {
            Some(event) = event_rx.recv() => {
                if event["type"].as_str() == Some("text_delta") {
                    if let Some(text) = event["text"].as_str() {
                        answer_parts.push(text.to_string());
                    }
                }
                if socket.send(Message::Text(event.to_string().into())).await.is_err() {
                    client_disconnected = true;
                    break;
                }
            }
            msg = socket.recv() => {
                // None means the client closed the connection
                if msg.is_none() {
                    client_disconnected = true;
                    break;
                }
            }
        }
        // Stop looping once the agent channel is closed (agent finished)
        if event_rx.is_closed() { break; }
    }

    // If client disconnected early, abort the agent and skip session save
    let out_messages = if client_disconnected {
        agent_handle.abort();
        vec![]
    } else {
        agent_handle.await.unwrap_or_default()
    };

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
            if let Err(e) =
                save_qa(&pool, &session_id, &project_name, &git_ref, &question, &answer, user_id)
                    .await
            {
                tracing::warn!("Failed to save history: {e}");
            }
        });
    }
}
