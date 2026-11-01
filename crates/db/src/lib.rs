use clipforge_core::CoreError;
use sqlx::postgres::{PgPool, PgPoolOptions};
use std::time::Duration;
use tracing::info;

pub type DbPool = PgPool;

pub async fn create_pool(database_url: &str) -> Result<DbPool, CoreError> {
    PgPoolOptions::new()
        .max_connections(10)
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

