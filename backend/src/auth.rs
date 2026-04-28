use anyhow::Result;
use jsonwebtoken::{encode, decode, Header, Algorithm, EncodingKey, DecodingKey, Validation};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Serialize, Deserialize)]
struct Claims {
    sub: i64,
    exp: u64,
}

pub fn hash_password(password: &str) -> String {
    bcrypt::hash(password, bcrypt::DEFAULT_COST).expect("bcrypt hash failed")
}

pub fn verify_password(password: &str, hash_str: &str) -> bool {
    bcrypt::verify(password, hash_str).unwrap_or(false)
}

pub fn create_token(user_id: i64, secret: &str) -> String {
    let exp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        + 86400; // 24h
    let claims = Claims { sub: user_id, exp };
    encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(secret.as_bytes()),
    )
    .expect("JWT encode failed")
}

pub fn verify_token(token: &str, secret: &str) -> Option<i64> {
    let validation = Validation::new(Algorithm::HS256);
    decode::<Claims>(token, &DecodingKey::from_secret(secret.as_bytes()), &validation)
        .ok()
        .map(|data| data.claims.sub)
}

pub async fn increment_login_count(pool: &SqlitePool, user_id: i64) {
    let _ = sqlx::query("UPDATE users SET login_count = login_count + 1 WHERE id = ?")
        .bind(user_id)
        .execute(pool)
        .await;
}

pub async fn ensure_admin(pool: &SqlitePool) -> Result<()> {
    let count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE username = 'admin'")
            .fetch_one(pool)
            .await?;
    if count == 0 {
        let password_hash =
            tokio::task::spawn_blocking(|| hash_password("admin")).await?;
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64();
        sqlx::query(
            "INSERT INTO users (username, password_hash, created_at) VALUES ('admin', ?, ?)",
        )
        .bind(password_hash)
        .bind(ts)
        .execute(pool)
        .await?;
        tracing::info!("Created default admin user (password: admin)");
    }
    Ok(())
}
