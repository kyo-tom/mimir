use anyhow::Result;
use sqlx::{SqlitePool, sqlite::SqliteConnectOptions, Row};
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

fn db_path() -> String {
    std::env::var("MIMIR_DB_PATH").unwrap_or_else(|_| "./mimir_history.db".to_string())
}

pub async fn init_db() -> Result<SqlitePool> {
    let opts = SqliteConnectOptions::from_str(&format!("sqlite:{}", db_path()))?
        .create_if_missing(true);
    let pool = SqlitePool::connect_with(opts).await?;
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS history (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            project_name TEXT NOT NULL,
            git_ref TEXT NOT NULL,
            question TEXT NOT NULL,
            answer TEXT NOT NULL,
            created_at REAL NOT NULL
        )",
    )
    .execute(&pool)
    .await?;
    Ok(pool)
}

pub async fn save_qa(
    pool: &SqlitePool,
    project_name: &str,
    git_ref: &str,
    question: &str,
    answer: &str,
) -> Result<()> {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64();
    sqlx::query(
        "INSERT INTO history (project_name, git_ref, question, answer, created_at) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(project_name)
    .bind(git_ref)
    .bind(question)
    .bind(answer)
    .bind(ts)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn get_history(
    pool: &SqlitePool,
    project_name: Option<&str>,
    git_ref: Option<&str>,
    limit: i64,
) -> Result<Vec<serde_json::Value>> {
    // Build dynamic query
    let mut conditions = Vec::new();
    if project_name.is_some() {
        conditions.push("project_name = ?");
    }
    if git_ref.is_some() {
        conditions.push("git_ref = ?");
    }
    let where_clause = if conditions.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", conditions.join(" AND "))
    };
    let sql = format!(
        "SELECT id, project_name, git_ref, question, answer, created_at FROM history{where_clause} ORDER BY created_at DESC LIMIT ?"
    );

    // We need to bind dynamically; use a macro-free approach
    let rows = {
        let mut q = sqlx::query(&sql);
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
                "project_name": row.get::<String, _>("project_name"),
                "git_ref": row.get::<String, _>("git_ref"),
                "question": row.get::<String, _>("question"),
                "answer": row.get::<String, _>("answer"),
                "created_at": row.get::<f64, _>("created_at"),
            })
        })
        .collect();
    Ok(result)
}
