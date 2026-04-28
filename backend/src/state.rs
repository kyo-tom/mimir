use std::collections::HashMap;
use std::io::Read;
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
    pub jwt_secret: String,
}

impl AppState {
    pub fn new(db: SqlitePool) -> Self {
        let jwt_secret = std::env::var("JWT_SECRET").unwrap_or_else(|_| generate_secret());
        Self {
            sessions: Mutex::new(HashMap::new()),
            db,
            jwt_secret,
        }
    }

    pub fn cleanup_sessions(&self) {
        let mut sessions = self.sessions.lock().unwrap();
        let ttl = Duration::from_secs(7200);
        sessions.retain(|_, v| v.last_accessed.elapsed() < ttl);
    }
}

fn generate_secret() -> String {
    let mut buf = [0u8; 32];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        let _ = f.read(&mut buf);
    } else {
        // Fallback using PID + time
        let pid = std::process::id() as u64;
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos() as u64)
            .unwrap_or(0);
        for (i, b) in buf.iter_mut().enumerate() {
            *b = ((pid ^ ts ^ (i as u64 * 7919)) & 0xff) as u8;
        }
    }
    buf.iter().map(|b| format!("{:02x}", b)).collect()
}
