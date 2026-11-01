use axum::{
    Router,
    extract::{
        Path, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::StatusCode,
    response::{IntoResponse, Json, Response},
    routing::{get, post},
};
use clipforge_core::{AppConfig, CoreError, JobKind, SourceOptions};
use clipforge_db::DbPool;
use clipforge_queue::JobQueue;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::sync::Arc;
use tower_http::cors::CorsLayer;
use tower_http::services::ServeDir;
use tracing::info;
use uuid::Uuid;

#[derive(Clone)]
pub struct AppState {
    pub pool: DbPool,
    pub config: AppConfig,
}

#[derive(Serialize)]
pub struct ErrorResponse {
    pub error: ErrorDetail,
}

#[derive(Serialize)]
pub struct ErrorDetail {
    pub code: String,
    pub message: String,
}

pub struct ApiError(pub CoreError);

impl From<CoreError> for ApiError {
    fn from(err: CoreError) -> Self {
        ApiError(err)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code) = match &self.0 {
            CoreError::NotFound(_) => (StatusCode::NOT_FOUND, "NOT_FOUND"),
            CoreError::Validation(_) => (StatusCode::BAD_REQUEST, "VALIDATION_ERROR"),
            CoreError::Serialization(_) => (StatusCode::BAD_REQUEST, "BAD_REQUEST"),
            _ => (StatusCode::INTERNAL_SERVER_ERROR, "INTERNAL_ERROR"),
        };

        let body = Json(ErrorResponse {
            error: ErrorDetail {
                code: code.to_string(),
                message: self.0.to_string(),
            },
        });

        (status, body).into_response()
    }
}

pub fn create_router(state: AppState) -> Router {
    let work_dir = state.config.work_dir.clone();
    Router::new()
        .route("/api/v1/health", get(health_check))
        .route("/api/v1/sources", post(import_source).get(list_sources))
        .route("/api/v1/sources/{id}/clips", get(get_source_clips))
        .route("/api/v1/clips", get(list_all_clips))
        .route("/api/v1/clips/{id}/approve", post(approve_clip))
        .route("/api/v1/clips/{id}/reject", post(reject_clip))
        .route("/api/v1/jobs/{id}", get(get_job_status))
        .route("/api/v1/settings", get(get_settings).put(update_settings))
        .route("/api/v1/analytics", get(get_analytics))
        .route("/ws", get(ws_handler))
        .nest_service("/workspace", ServeDir::new(work_dir.clone()))
        .nest_service("/media", ServeDir::new(work_dir))
        .layer(CorsLayer::permissive())
        .with_state(Arc::new(state))
}

async fn health_check() -> impl IntoResponse {
    Json(serde_json::json!({
        "status": "healthy",
        "service": "clipforge-api",
        "version": env!("CARGO_PKG_VERSION")
    }))
}

async fn ws_handler(ws: WebSocketUpgrade) -> impl IntoResponse {
    ws.on_upgrade(handle_socket)
}

async fn handle_socket(mut socket: WebSocket) {
    let welcome = serde_json::json!({
        "type": "connected",
        "payload": { "message": "Connected to ClipForge event stream" }
    });
    if socket
        .send(Message::Text(welcome.to_string().into()))
        .await
        .is_err()
    {
        return;
    }

    let mut interval = tokio::time::interval(std::time::Duration::from_secs(10));
    loop {
        tokio::select! {
            _ = interval.tick() => {
                let ping = serde_json::json!({
                    "type": "heartbeat",
                    "payload": { "timestamp": chrono::Utc::now() }
                });
                if socket.send(Message::Text(ping.to_string().into())).await.is_err() {
                    break;
                }
            }
            msg = socket.recv() => {
                match msg {
                    Some(Ok(Message::Close(_))) | None => break,
                    _ => {}
                }
            }
        }
    }
}

#[derive(Deserialize)]
pub struct ImportSourceRequest {
    pub path: String,
    pub options: Option<SourceOptions>,
}

async fn import_source(
    State(state): State<Arc<AppState>>,
    Json(req): Json<ImportSourceRequest>,
) -> Result<impl IntoResponse, ApiError> {
    info!("Importing video source: {}", req.path);

    let is_url = req.path.starts_with("http://") || req.path.starts_with("https://");

    if !is_url {
        let path_obj = std::path::Path::new(&req.path);
        if !path_obj.exists() {
            return Err(
                CoreError::NotFound(format!("Source path does not exist: {}", req.path)).into(),
            );
        }
    }

    let mut hash_bytes = vec![0u8; 32];
    for (i, b) in req.path.as_bytes().iter().enumerate() {
        hash_bytes[i % 32] ^= b;
    }

    let opts = serde_json::to_value(req.options.unwrap_or_default())
        .map_err(|e| CoreError::Validation(e.to_string()))?;

    let row = sqlx::query(
        r#"
        INSERT INTO sources (path, sha256, options, status, rights_confirmed_at, created_at)
        VALUES ($1, $2, $3, 'new', now(), now())
        ON CONFLICT (sha256) DO UPDATE
        SET path = EXCLUDED.path,
            options = EXCLUDED.options,
            status = 'new',
            rights_confirmed_at = now()
        RETURNING id
        "#,
    )
    .bind(&req.path)
    .bind(&hash_bytes)
    .bind(opts)
    .fetch_one(&state.pool)
    .await
    .map_err(|e| CoreError::ExternalService(format!("Failed to insert source: {}", e)))?;

    let source_id: Uuid = row.get("id");

    // Masukkan ke antrean job ingest
    let job_id = JobQueue::enqueue(
        &state.pool,
        JobKind::Ingest,
        serde_json::json!({ "source_id": source_id }),
    )
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({
            "source_id": source_id,
            "job_id": job_id,
            "status": "queued"
        })),
    ))
}

async fn list_sources(State(state): State<Arc<AppState>>) -> Result<impl IntoResponse, ApiError> {
    let rows = sqlx::query(
        "SELECT id, path, status, duration_s::float8 as duration_s, created_at FROM sources ORDER BY created_at DESC",
    )
    .fetch_all(&state.pool)
    .await
    .map_err(|e| CoreError::ExternalService(format!("Failed to list sources: {}", e)))?;

    let items: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|r| {
            let id: Uuid = r.get("id");
            let path: String = r.get("path");
            let status: String = r.get("status");
            let duration: Option<f64> = r.get("duration_s");
            let created_at: chrono::DateTime<chrono::Utc> = r.get("created_at");

            serde_json::json!({
                "id": id,
                "path": path,
                "status": status,
                "duration_s": duration,
                "created_at": created_at
            })
        })
        .collect();

    Ok(Json(items))
}

async fn list_all_clips(State(state): State<Arc<AppState>>) -> Result<impl IntoResponse, ApiError> {
    let rows = sqlx::query(
        r#"
        SELECT id, source_id, start_s::float8 as start_s, end_s::float8 as end_s, score::float4 as score, features, reason, state, title, description, hashtags, created_at
        FROM clips
        ORDER BY created_at DESC
        "#,
    )
    .fetch_all(&state.pool)
    .await
    .map_err(|e| CoreError::ExternalService(format!("Failed to get all clips: {}", e)))?;

    let items: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|r| {
            let id: Uuid = r.get("id");
            let src_id: Uuid = r.get("source_id");
            let start_s: f64 = r.get("start_s");
            let end_s: f64 = r.get("end_s");
            let score: f32 = r.get("score");
            let features: serde_json::Value = r.get("features");
            let reason: Option<String> = r.get("reason");
            let clip_state: String = r.get("state");
            let title: Option<String> = r.get("title");
            let description: Option<String> = r.get("description");
            let hashtags: Option<Vec<String>> = r.get("hashtags");
            let created_at: chrono::DateTime<chrono::Utc> = r.get("created_at");

            serde_json::json!({
                "id": id,
                "source_id": src_id,
                "start_s": start_s,
                "end_s": end_s,
                "score": score,
                "features": features,
                "reason": reason,
                "state": clip_state,
                "title": title,
                "description": description,
                "hashtags": hashtags,
                "created_at": created_at
            })
        })
        .collect();

    Ok(Json(items))
}

async fn get_analytics(State(state): State<Arc<AppState>>) -> Result<impl IntoResponse, ApiError> {
    let total_clips: i64 = sqlx::query_scalar("SELECT count(*) FROM clips")
        .fetch_one(&state.pool)
        .await
        .unwrap_or(0);

    let approved_clips: i64 = sqlx::query_scalar("SELECT count(*) FROM clips WHERE state = 'approved'")
        .fetch_one(&state.pool)
        .await
        .unwrap_or(0);

    let total_sources: i64 = sqlx::query_scalar("SELECT count(*) FROM sources")
        .fetch_one(&state.pool)
        .await
        .unwrap_or(0);

    let total_uploads: i64 = sqlx::query_scalar("SELECT count(*) FROM uploads")
        .fetch_one(&state.pool)
        .await
        .unwrap_or(0);

    Ok(Json(serde_json::json!({
        "total_clips": total_clips,
        "approved_clips": approved_clips,
        "total_sources": total_sources,
        "total_uploads": total_uploads,
    })))
}

async fn get_source_clips(
    State(state): State<Arc<AppState>>,
    Path(source_id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    let rows = sqlx::query(
        r#"
        SELECT id, source_id, start_s::float8 as start_s, end_s::float8 as end_s, score::float4 as score, features, reason, state, title, description, hashtags, created_at
        FROM clips
        WHERE source_id = $1
        ORDER BY score DESC
        "#,
    )
    .bind(source_id)
    .fetch_all(&state.pool)
    .await
    .map_err(|e| CoreError::ExternalService(format!("Failed to get clips: {}", e)))?;

    let items: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|r| {
            let id: Uuid = r.get("id");
            let src_id: Uuid = r.get("source_id");
            let start_s: f64 = r.get("start_s");
            let end_s: f64 = r.get("end_s");
            let score: f32 = r.get("score");
            let features: serde_json::Value = r.get("features");
            let reason: Option<String> = r.get("reason");
            let clip_state: String = r.get("state");
            let title: Option<String> = r.get("title");
            let description: Option<String> = r.get("description");
            let hashtags: Option<Vec<String>> = r.get("hashtags");
            let created_at: chrono::DateTime<chrono::Utc> = r.get("created_at");

            serde_json::json!({
                "id": id,
                "source_id": src_id,
                "start_s": start_s,
                "end_s": end_s,
                "score": score,
                "features": features,
                "reason": reason,
                "state": clip_state,
                "title": title,
                "description": description,
                "hashtags": hashtags,
                "created_at": created_at
            })
        })
        .collect();

    Ok(Json(items))
}

async fn get_job_status(
    State(state): State<Arc<AppState>>,
    Path(job_id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    let row = sqlx::query(
        "SELECT id, kind, state, attempts, last_error, created_at FROM jobs WHERE id = $1",
    )
    .bind(job_id)
    .fetch_optional(&state.pool)
    .await
    .map_err(|e| CoreError::ExternalService(e.to_string()))?;

    match row {
        Some(r) => {
            let id: Uuid = r.get("id");
            let kind: String = r.get("kind");
            let state_str: String = r.get("state");
            let attempts: i32 = r.get("attempts");
            let last_error: Option<String> = r.get("last_error");

            Ok(Json(serde_json::json!({
                "id": id,
                "kind": kind,
                "state": state_str,
                "attempts": attempts,
                "last_error": last_error,
            })))
        }
        None => Err(CoreError::NotFound(format!("Job {} not found", job_id)).into()),
    }
}

async fn approve_clip(
    State(state): State<Arc<AppState>>,
    Path(clip_id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    // 1. Update state menjadi approved
    sqlx::query("UPDATE clips SET state = 'approved' WHERE id = $1")
        .bind(clip_id)
        .execute(&state.pool)
        .await
        .map_err(|e| CoreError::ExternalService(format!("Failed to approve clip: {}", e)))?;

    // 2. Buat job render
    let job_id = JobQueue::enqueue(
        &state.pool,
        JobKind::Render,
        serde_json::json!({ "clip_id": clip_id }),
    )
    .await?;

    Ok(Json(serde_json::json!({
        "clip_id": clip_id,
        "state": "approved",
        "render_job_id": job_id
    })))
}

async fn reject_clip(
    State(state): State<Arc<AppState>>,
    Path(clip_id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    sqlx::query("UPDATE clips SET state = 'rejected' WHERE id = $1")
        .bind(clip_id)
        .execute(&state.pool)
        .await
        .map_err(|e| CoreError::ExternalService(format!("Failed to reject clip: {}", e)))?;

    Ok(Json(serde_json::json!({
        "clip_id": clip_id,
        "state": "rejected"
    })))
}

async fn get_settings(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    Json(state.config.clone())
}

async fn update_settings(
    State(_state): State<Arc<AppState>>,
    Json(_config): Json<AppConfig>,
) -> impl IntoResponse {
    StatusCode::OK
}
