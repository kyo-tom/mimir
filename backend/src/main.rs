mod agent;
mod auth;
mod history;
mod llm_client;
mod server;
mod state;
mod tools;
mod user;

use std::net::SocketAddr;
use std::sync::Arc;
use anyhow::Result;

#[tokio::main]
async fn main() -> Result<()> {
    let _ = dotenvy::dotenv();

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "mimir_backend=debug,tower_http=info".into()),
        )
        .init();

    tools::ssh_setup();

    let pool = history::init_db().await?;
    auth::ensure_admin(&pool).await?;
    let state = Arc::new(state::AppState::new(pool));

    // Background cleanup every hour
    let state_clone = state.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(3600));
        loop {
            interval.tick().await;
            state_clone.cleanup_sessions();
            if let Err(e) = tools::cleanup_old_repos(30).await {
                tracing::warn!("Repo cleanup error: {e}");
            }
        }
    });

    let app = server::create_router(state);
    let addr = SocketAddr::from(([0, 0, 0, 0], 8000));
    tracing::info!("Listening on {addr}");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}
