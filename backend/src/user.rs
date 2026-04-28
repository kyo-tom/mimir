use anyhow::Result;
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};

use crate::llm_client::LlmConfig;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct User {
    pub id: i64,
    pub username: String,
    pub llm_protocol: String,
    pub llm_api_key: String,
    pub llm_model: String,
    pub llm_base_url: String,
}

impl User {
    pub fn to_llm_config(&self) -> LlmConfig {
        LlmConfig {
            protocol: self.llm_protocol.clone(),
            api_key: self.llm_api_key.clone(),
            model: self.llm_model.clone(),
            base_url: self.llm_base_url.clone(),
        }
    }
}

pub async fn get_user_by_username(
    pool: &SqlitePool,
    username: &str,
) -> Option<(i64, String, User)> {
    let row = sqlx::query(
        "SELECT id, username, password_hash, llm_protocol, llm_api_key, llm_model, llm_base_url \
         FROM users WHERE username = ?",
    )
    .bind(username)
    .fetch_optional(pool)
    .await
    .ok()
    .flatten()?;

    let id: i64 = row.get("id");
    let password_hash: String = row.get("password_hash");
    let user = User {
        id,
        username: row.get("username"),
        llm_protocol: row.get("llm_protocol"),
        llm_api_key: row.get("llm_api_key"),
        llm_model: row.get("llm_model"),
        llm_base_url: row.get("llm_base_url"),
    };
    Some((id, password_hash, user))
}

pub async fn get_user_by_id(pool: &SqlitePool, id: i64) -> Option<User> {
    let row = sqlx::query(
        "SELECT id, username, llm_protocol, llm_api_key, llm_model, llm_base_url \
         FROM users WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .ok()
    .flatten()?;

    Some(User {
        id: row.get("id"),
        username: row.get("username"),
        llm_protocol: row.get("llm_protocol"),
        llm_api_key: row.get("llm_api_key"),
        llm_model: row.get("llm_model"),
        llm_base_url: row.get("llm_base_url"),
    })
}

pub async fn update_llm_config(
    pool: &SqlitePool,
    user_id: i64,
    config: &LlmConfig,
) -> Result<()> {
    sqlx::query(
        "UPDATE users SET llm_protocol = ?, llm_api_key = ?, llm_model = ?, llm_base_url = ? \
         WHERE id = ?",
    )
    .bind(&config.protocol)
    .bind(&config.api_key)
    .bind(&config.model)
    .bind(&config.base_url)
    .bind(user_id)
    .execute(pool)
    .await?;
    Ok(())
}
