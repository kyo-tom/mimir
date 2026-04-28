use anyhow::Result;
use sqlx::{SqlitePool, sqlite::SqliteConnectOptions, Row};
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

fn db_path() -> String {
    std::env::var("MIMIR_DB_PATH").unwrap_or_else(|_| "./data/mimir_history.db".to_string())
}

pub async fn init_db() -> Result<SqlitePool> {
    let opts = SqliteConnectOptions::from_str(&format!("sqlite:{}", db_path()))?
        .create_if_missing(true);
    let pool = SqlitePool::connect_with(opts).await?;

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS history (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            session_id TEXT NOT NULL DEFAULT '',
            project_name TEXT NOT NULL,
            git_ref TEXT NOT NULL,
            question TEXT NOT NULL,
            answer TEXT NOT NULL,
            created_at REAL NOT NULL,
            user_id INTEGER NOT NULL DEFAULT 0,
            pinned INTEGER NOT NULL DEFAULT 0
        )",
    )
    .execute(&pool)
    .await?;

    // Migrate existing tables
    let _ = sqlx::query("ALTER TABLE history ADD COLUMN session_id TEXT NOT NULL DEFAULT ''")
        .execute(&pool)
        .await;
    let _ = sqlx::query("ALTER TABLE history ADD COLUMN user_id INTEGER NOT NULL DEFAULT 0")
        .execute(&pool)
        .await;
    let _ = sqlx::query("ALTER TABLE history ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0")
        .execute(&pool)
        .await;

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS users (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            username TEXT NOT NULL UNIQUE,
            password_hash TEXT NOT NULL,
            llm_protocol TEXT NOT NULL DEFAULT 'anthropic',
            llm_api_key TEXT NOT NULL DEFAULT '',
            llm_model TEXT NOT NULL DEFAULT '',
            llm_base_url TEXT NOT NULL DEFAULT '',
            created_at REAL NOT NULL,
            login_count INTEGER NOT NULL DEFAULT 0
        )",
    )
    .execute(&pool)
    .await?;

    let _ = sqlx::query("ALTER TABLE users ADD COLUMN login_count INTEGER NOT NULL DEFAULT 0")
        .execute(&pool)
        .await;

    Ok(pool)
}

pub async fn save_qa(
    pool: &SqlitePool,
    session_id: &str,
    project_name: &str,
    git_ref: &str,
    question: &str,
    answer: &str,
    user_id: i64,
) -> Result<()> {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64();
    sqlx::query(
        "INSERT INTO history (session_id, project_name, git_ref, question, answer, created_at, user_id) \
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(session_id)
    .bind(project_name)
    .bind(git_ref)
    .bind(question)
    .bind(answer)
    .bind(ts)
    .bind(user_id)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn get_history(
    pool: &SqlitePool,
    user_id: i64,
    project_name: Option<&str>,
    git_ref: Option<&str>,
    limit: i64,
) -> Result<Vec<serde_json::Value>> {
    let mut conditions = vec!["user_id = ?"];
    if project_name.is_some() {
        conditions.push("project_name = ?");
    }
    if git_ref.is_some() {
        conditions.push("git_ref = ?");
    }
    let where_clause = format!(" WHERE {}", conditions.join(" AND "));
    let sql = format!(
        "SELECT id, session_id, project_name, git_ref, question, answer, created_at, pinned \
         FROM history{where_clause} ORDER BY pinned DESC, created_at DESC LIMIT ?"
    );

    let rows = {
        let mut q = sqlx::query(&sql);
        q = q.bind(user_id);
        if let Some(p) = project_name {
            q = q.bind(p);
        }
        if let Some(r) = git_ref {
            q = q.bind(r);
        }
        q.bind(limit).fetch_all(pool).await?
    };

    let result = rows
        .iter()
        .map(|row| {
            serde_json::json!({
                "id": row.get::<i64, _>("id"),
                "session_id": row.get::<String, _>("session_id"),
                "project_name": row.get::<String, _>("project_name"),
                "git_ref": row.get::<String, _>("git_ref"),
                "question": row.get::<String, _>("question"),
                "answer": row.get::<String, _>("answer"),
                "created_at": row.get::<f64, _>("created_at"),
                "pinned": row.get::<i64, _>("pinned") != 0,
            })
        })
        .collect();
    Ok(result)
}

pub async fn delete_session(pool: &SqlitePool, session_id: &str, user_id: i64) -> Result<()> {
    sqlx::query("DELETE FROM history WHERE session_id = ? AND user_id = ?")
        .bind(session_id)
        .bind(user_id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn get_user_stats(pool: &SqlitePool, user_id: i64) -> Result<(i64, i64)> {
    let row = sqlx::query("SELECT COUNT(*) as cnt FROM history WHERE user_id = ?")
        .bind(user_id)
        .fetch_one(pool)
        .await?;
    let question_count: i64 = row.get("cnt");

    let row2 = sqlx::query("SELECT login_count FROM users WHERE id = ?")
        .bind(user_id)
        .fetch_one(pool)
        .await?;
    let login_count: i64 = row2.get("login_count");

    Ok((question_count, login_count))
}

pub async fn set_session_pinned(
    pool: &SqlitePool,
    session_id: &str,
    user_id: i64,
    pinned: bool,
) -> Result<()> {
    sqlx::query("UPDATE history SET pinned = ? WHERE session_id = ? AND user_id = ?")
        .bind(pinned as i64)
        .bind(session_id)
        .bind(user_id)
        .execute(pool)
        .await?;
    Ok(())
}
