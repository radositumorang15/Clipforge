use clipforge_core::CoreError;
use sqlx::postgres::{PgPool, PgPoolOptions};
use std::time::Duration;
use tracing::info;

pub type DbPool = PgPool;

pub async fn create_pool(database_url: &str) -> Result<DbPool, CoreError> {
    let max_conns = std::env::var("CLIPFORGE_DB_MAX_CONNECTIONS")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .map(|v| v.clamp(4, 64))
        .unwrap_or(24);
    PgPoolOptions::new()
        .max_connections(max_conns)
        .acquire_timeout(Duration::from_secs(5))
        .connect(database_url)
        .await
        .map_err(|e| CoreError::ExternalService(format!("Database connection failed: {}", e)))
}

pub async fn run_migrations(pool: &DbPool) -> Result<(), CoreError> {
    info!("Running pending database migrations from migrations/...");
    sqlx::migrate!("../../migrations")
        .run(pool)
        .await
        .map_err(|e| CoreError::ExternalService(format!("Database migration failed: {}", e)))?;
    info!("Database migrations applied successfully.");
    Ok(())
}

