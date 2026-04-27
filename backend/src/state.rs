use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use sqlx::SqlitePool;
use crate::tools::ShellCache;
use std::sync::Arc;

pub struct SessionData {
    pub messages: Vec<serde_json::Value>,
    pub last_accessed: Instant,
    pub cache: Arc<ShellCache>,
    pub git_ref: String,
}

pub struct AppState {
    pub sessions: Mutex<HashMap<String, SessionData>>,
    pub db: SqlitePool,
}

impl AppState {
    pub fn new(db: SqlitePool) -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
            db,
        }
    }

    pub fn cleanup_sessions(&self) {
        let mut sessions = self.sessions.lock().unwrap();
        let ttl = Duration::from_secs(7200);
        sessions.retain(|_, v| v.last_accessed.elapsed() < ttl);
    }
}
