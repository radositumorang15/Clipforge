use axum::{
    Router,
    extract::{
        Path, Query, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::StatusCode,
    response::{IntoResponse, Json, Response},
    routing::{get, patch, post, put},
};
use clipforge_core::{AppConfig, Brief, CoreError, JobKind, SourceOptions};
use clipforge_db::DbPool;
use clipforge_llm::{Llm, OllamaLlm};
use clipforge_media::{FfmpegMedia, caption::{CaptionEditSpec, get_builtin_preset}};
use clipforge_pipeline::{
    cancel_export_render, cancel_preview_render, PipelineOrchestrator, PreviewStage, RenderVariant,
};
use clipforge_queue::JobQueue;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::sync::Arc;
use tower_http::cors::CorsLayer;
use tower_http::services::ServeDir;
use tracing::{Instrument, info};
use uuid::Uuid;

pub mod ai;
pub mod gaming_composition_api;
pub mod hook;
pub mod media;
pub mod motion_templates;
pub mod pack;
pub mod styles;
pub mod task_cancel;
pub mod thumbnail;

/// Resolve path video sumber (absolut, relatif `./workspace/...`, atau basename di downloads).
fn resolve_media_path(work_dir: &std::path::Path, raw: &str) -> std::path::PathBuf {
    let p = std::path::PathBuf::from(raw);
    if p.is_file() {
        return p;
    }
    let trimmed = raw
        .trim_start_matches("./")
        .trim_start_matches(".\\")
        .replace('/', std::path::MAIN_SEPARATOR_STR)
        .replace('\\', std::path::MAIN_SEPARATOR_STR);
    let candidates = [
        work_dir.join(&trimmed),
        std::path::PathBuf::from(&trimmed),
        work_dir.join("downloads").join(
            std::path::Path::new(raw)
                .file_name()
                .unwrap_or_default(),
        ),
        work_dir
            .parent()
            .unwrap_or(work_dir)
            .join(&trimmed),
    ];
    for c in candidates {
        if c.is_file() {
            return c;
        }
    }
    p
}

#[derive(Clone)]
pub struct AppState {
    pub pool: DbPool,
    pub config: AppConfig,
    pub ai: Arc<ai::AiService>,
    /// Progres generate motion per clip_id, dibaca UI lewat polling.
    pub motion_progress: Arc<std::sync::Mutex<std::collections::HashMap<String, serde_json::Value>>>,
    /// Broadcaster event real-time ke WebSocket `/ws`.
    pub events_tx: tokio::sync::broadcast::Sender<serde_json::Value>,
    /// Registri pembatalan task aktif (AI Motion, Learn Style, dll.) per `task_id` & alias.
    pub task_registry: task_cancel::TaskRegistry,
}

impl AppState {
    pub fn new(pool: DbPool, config: AppConfig) -> Self {
        let (events_tx, _) = tokio::sync::broadcast::channel(256);
        Self {
            pool,
            config,
            ai: Arc::new(ai::AiService::new()),
            motion_progress: Default::default(),
            events_tx,
            task_registry: task_cancel::TaskRegistry::new(),
        }
    }

    /// Bounded insert into `motion_progress` (Phase 7): prunes stale finished entries,
    /// injects monotonic `event_sequence`, protects terminal `cancelled` state from stale updates
    /// of the same `task_id`, and broadcasts via `/ws` when `ws_progress_push` is enabled.
    pub fn set_motion_progress_entry(&self, key: String, mut val: serde_json::Value) {
        static EVENT_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let seq = EVENT_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let now_ms = chrono::Utc::now().timestamp_millis();
        if let Some(obj) = val.as_object_mut() {
            obj.entry("task_id").or_insert_with(|| serde_json::Value::from(key.clone()));
            obj.insert("event_sequence".into(), serde_json::Value::from(seq));
            obj.entry("can_cancel").or_insert_with(|| serde_json::Value::from(true));
        }
        let incoming_tid = val.get("task_id").and_then(|v| v.as_str()).map(str::to_string);
        let incoming_stage = val.get("stage").and_then(|v| v.as_str()).unwrap_or("");
        if let Ok(mut map) = self.motion_progress.lock() {
            if let Some(existing) = map.get(&key) {
                let existing_cancelled =
                    existing.get("stage").and_then(|v| v.as_str()) == Some("cancelled");
                let existing_tid = existing.get("task_id").and_then(|v| v.as_str());
                let same_task = match (existing_tid, incoming_tid.as_deref()) {
                    (Some(a), Some(b)) => a == b,
                    _ => true,
                };
                if existing_cancelled && same_task && incoming_stage != "cancelled" {
                    return;
                }
            }
            Self::insert_bounded_progress(&mut map, key.clone(), val.clone(), now_ms, 256, 30 * 60 * 1000);
        }
        if clipforge_core::feature_flags().ws_progress_push {
            let _ = self.events_tx.send(serde_json::json!({
                "type": "progress",
                "event_sequence": seq,
                "payload": {
                    "key": key,
                    "data": val,
                }
            }));
        }
    }

    fn insert_bounded_progress(
        map: &mut std::collections::HashMap<String, serde_json::Value>,
        key: String,
        mut val: serde_json::Value,
        now_ms: i64,
        max_entries: usize,
        done_ttl_ms: i64,
    ) {
        if let Some(obj) = val.as_object_mut() {
            obj.entry("updated_at_ms")
                .or_insert_with(|| serde_json::Value::from(now_ms));
        }
        map.insert(key.clone(), val);
        if map.len() > max_entries {
            map.retain(|k, v| {
                if k == &key {
                    return true;
                }
                let done = v.get("done").and_then(|d| d.as_bool()).unwrap_or(false);
                if !done {
                    return true;
                }
                let updated = v
                    .get("updated_at_ms")
                    .and_then(|t| t.as_i64())
                    .unwrap_or(0);
                now_ms.saturating_sub(updated) < done_ttl_ms
            });
        }
        while map.len() > max_entries {
            let victim = map
                .iter()
                .filter(|(k, _)| *k != &key)
                .min_by_key(|(_, v)| {
                    (
                        !v.get("done").and_then(|d| d.as_bool()).unwrap_or(false),
                        v.get("updated_at_ms")
                            .and_then(|t| t.as_i64())
                            .unwrap_or(0),
                    )
                })
                .map(|(k, _)| k.clone());
            match victim {
                Some(k) => {
                    map.remove(&k);
                }
                None => break,
            }
        }
    }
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
            CoreError::BriefValidation(_) => (StatusCode::UNPROCESSABLE_ENTITY, "BRIEF_VALIDATION_ERROR"),
            CoreError::Validation(_) => (StatusCode::BAD_REQUEST, "VALIDATION_ERROR"),
            CoreError::Serialization(_) => (StatusCode::BAD_REQUEST, "BAD_REQUEST"),
            CoreError::Cancelled(_) => (StatusCode::CONFLICT, "CANCELLED"),
            CoreError::Conflict(_) => (StatusCode::CONFLICT, "CONFLICT"),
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
        .route("/api/v1/settings/profile", put(update_profile_handler))
        .route("/api/v1/diagnostics/bundle", get(diagnostics_bundle_handler))
        .route("/api/v1/sources", post(import_source).get(list_sources))
        .route("/api/v1/sources/{id}/clips", get(get_source_clips))
        .route("/api/v1/sources/{id}/generate-clips", post(generate_source_clips))
        .route("/api/v1/sources/{id}/batches", get(list_source_batches))
        .route("/api/v1/sources/{id}/thumbnail", get(get_source_thumbnail_handler))
        .route("/api/v1/clips/{id}/thumbnail", get(get_clip_thumbnail_handler))
        .route("/api/v1/clips/{id}/filmstrip", get(get_clip_filmstrip_handler))
        .route("/api/v1/sources/{id}/options", put(update_source_options))
        .route("/api/v1/sources/{id}", axum::routing::delete(delete_source))
        .route("/api/v1/sources/{id}/pack", get(pack::export_source_pack_handler))
        .route("/api/v1/packs/import", post(pack::import_pack_handler))
        .route("/api/v1/clips", get(list_all_clips))
        .route("/api/v1/clips/{id}", put(update_clip))
        .route("/api/v1/clips/{id}/reset", post(reset_clip_handler))
        .route("/api/v1/clips/{id}/transcript", get(get_clip_transcript))
        .route("/api/v1/clips/{id}/captions", get(get_clip_captions_handler))
        .route("/api/v1/clips/{id}/captions.ass", get(get_clip_ass_handler))
        .route("/api/v1/clips/{id}/edit", get(get_clip_edit_handler).put(update_clip_edit_handler))
        .route("/api/v1/clips/{id}/preview-render", post(preview_render_handler))
        .route(
            "/api/v1/clips/{id}/preview-render/cancel",
            post(cancel_preview_render_handler),
        )
        .route("/api/v1/clips/{id}/render", post(render_clip_handler))
        .route(
            "/api/v1/clips/{id}/render/cancel",
            post(cancel_export_render_handler),
        )
        .route("/api/v1/clips/{id}/render/progress", get(render_progress_handler))
        .route("/api/v1/clips/{id}/download", get(download_clip_handler))
        .route("/api/v1/clips/{id}/generate-text", post(generate_clip_text))
        .route("/api/v1/ai/status", get(ai::get_ai_status))
        .route("/api/v1/ai/settings", put(ai::update_ai_settings))
        .route("/api/v1/ai/gemini/key", put(ai::save_gemini_key))
        .route("/api/v1/ai/gemini/test", post(ai::test_gemini_connection))
        .route("/api/v1/ai/models", get(ai::get_ai_models))
        .route("/api/v1/ai/usage", get(ai::get_ai_usage_handler))
        .route("/api/v1/clips/{id}/text/generate", post(ai::generate_clip_text_v3))
        .route("/api/v1/clips/{id}/hook/suggest", post(hook::suggest_hook_handler).get(hook::suggest_hook_handler))
        .route("/api/v1/clips/{id}/transcript/fix-typos", post(ai::fix_transcript_typos))
        .route(
            "/api/v1/clips/{id}/gaming/transcript-filter",
            post(ai::apply_gaming_transcript_filter),
        )
        .route("/api/v1/clips/{id}/motion/concepts", post(ai::suggest_motion_concepts))
        .route("/api/v1/clips/{id}/motion/plan", post(ai::generate_motion_plan_handler))
        .route("/api/v1/clips/{id}/motion/plan/cancel", post(cancel_motion_plan_handler))
        .route(
            "/api/v1/clips/{id}/gaming-composition",
            get(gaming_composition_api::get_gaming_composition_handler)
                .put(gaming_composition_api::put_gaming_composition_handler),
        )
        .route(
            "/api/v1/clips/{id}/gaming-composition/plan",
            post(gaming_composition_api::plan_gaming_composition_handler),
        )
        .route(
            "/api/v1/clips/{id}/gaming-composition/preview",
            post(gaming_composition_api::preview_gaming_composition_handler),
        )
        .route("/api/v1/clips/{id}/motion/progress", get(ai::get_motion_progress_handler))
        .route("/api/v1/tasks/{task_id}/progress", get(get_task_progress_handler))
        .route("/api/v1/tasks/{task_id}/cancel", post(cancel_task_handler))
        .route("/api/v1/clips/{id}/motion/beats/{beat_id}/revise", post(ai::revise_motion_beat_handler))
        .route("/api/v1/motion/templates", get(motion_templates::list_motion_templates_handler).post(motion_templates::save_motion_template_handler))
        .route("/api/v1/motion/templates/{id}", patch(motion_templates::update_motion_template_handler).delete(motion_templates::delete_motion_template_handler))
        .route("/api/v1/style-presets", get(get_style_presets_handler))
        .route("/api/v1/styles", get(styles::list_styles_handler))
        .route("/api/v1/styles/learn", post(styles::learn_style_handler))
        .route("/api/v1/styles/learn/{task_id}/cancel", post(styles::cancel_learn_style_handler))
        .route("/api/v1/styles/{id}", axum::routing::delete(styles::delete_style_handler))
        .route("/api/v1/clips/{id}/media", get(media::list_media_handler))
        .route("/api/v1/clips/{id}/media/import", post(media::import_media_handler))
        .route(
            "/api/v1/clips/{id}/media/upload",
            post(media::upload_media_handler).layer(axum::extract::DefaultBodyLimit::max(512 * 1024 * 1024)),
        )
        .route("/api/v1/clips/{id}/media/stock", post(media::stock_download_handler))
        .route("/api/v1/clips/{id}/media/{name}", axum::routing::delete(media::delete_media_handler))
        .route("/api/v1/clips/{id}/media/{name}/cutout", post(media::cutout_media_handler))
        .route("/api/v1/clips/{id}/broll-suggest", post(media::broll_suggest_handler))
        .route("/api/v1/clips/{id}/text-layout", get(text_layout_handler))
        .route("/api/v1/stock/search", get(media::stock_search_handler))
        .route("/api/v1/stock/keys", get(media::stock_status_handler).put(media::save_stock_keys_handler))
        .route("/api/v1/clips/{id}/approve", post(approve_clip))
        .route("/api/v1/clips/{id}/reject", post(reject_clip))
        .route("/api/v1/jobs/active", get(get_active_job))
        .route("/api/v1/jobs/{id}", get(get_job_status))
        .route("/api/v1/jobs/{id}/cancel", post(cancel_job_handler))
        .route("/api/v1/settings", get(get_settings).put(update_settings))
        .route("/api/v1/analytics", get(get_analytics))
        .route("/ws", get(ws_handler))
        .merge(thumbnail::router())
        .nest_service("/workspace", ServeDir::new(work_dir.clone()))
        .nest_service("/media", ServeDir::new(work_dir))
        .layer(CorsLayer::permissive())
        .with_state(Arc::new(state))
}

async fn health_check(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let hw = clipforge_media::hardware_capabilities().await;
    let effective = clipforge_media::hw_profile::effective_profile(hw);
    let effective_draft = clipforge_media::hw_profile::effective_draft_profile(hw);
    let override_mode = clipforge_media::hw_profile::runtime_profile_override()
        .map(|p| p.as_str())
        .unwrap_or("auto");
    let storage = clipforge_pipeline::storage::inspect_cache_usage(&state.config.work_dir).await;
    let pressure = clipforge_media::sample_resource_pressure(
        &state.config.work_dir,
        clipforge_media::hw_profile::active_interactive_jobs(),
    );
    let max_jobs = clipforge_media::hw_profile::effective_ffmpeg_concurrency(
        effective,
        std::env::var("CLIPFORGE_MAX_FFMPEG_JOBS").ok().as_deref(),
    );
    let http_timeout = if state.config.remote_worker {
        std::time::Duration::from_millis(5000)
    } else {
        std::time::Duration::from_millis(350)
    };
    let http = reqwest::Client::builder()
        .timeout(http_timeout)
        .build()
        .ok();
    let ollama_url = format!("{}/api/tags", state.config.ollama_url.trim_end_matches('/'));
    let sidecar_url = format!("{}/v1/health", state.config.sidecar_url.trim_end_matches('/'));
    let (pg_res, ollama_res, sidecar_res) = tokio::join!(
        tokio::time::timeout(
            std::time::Duration::from_millis(350),
            sqlx::query_scalar::<_, i32>("SELECT 1").fetch_one(&state.pool),
        ),
        async {
            match &http {
                Some(c) => {
                    let mut req = c.get(&ollama_url);
                    if let Some(token) = state.config.ollama_bearer_token() {
                        req = req.bearer_auth(token);
                    }
                    req.send().await.map(|r| r.status().is_success()).unwrap_or(false)
                }
                None => false,
            }
        },
        async {
            match &http {
                Some(c) => {
                    if state.config.remote_worker {
                        let Ok(token) = state.config.remote_sidecar_token() else {
                            return false;
                        };
                        c.get(&sidecar_url)
                            .header("X-Sidecar-Token", token)
                            .bearer_auth(token)
                            .send()
                            .await
                            .map(|r| r.status().is_success())
                            .unwrap_or(false)
                    } else {
                        c.get(&sidecar_url)
                            .header("X-Sidecar-Token", &state.config.sidecar_token)
                            .send()
                            .await
                            .map(|r| r.status().is_success())
                            .unwrap_or(false)
                    }
                }
                None => false,
            }
        },
    );
    let pg_ok = matches!(pg_res, Ok(Ok(_)));
    Json(serde_json::json!({
        "status": "healthy",
        "service": "clipforge-api",
        "version": env!("CARGO_PKG_VERSION"),
        "commit": env!("GIT_HASH"),
        "services": {
            "postgres": { "ok": pg_ok },
            "ollama": { "ok": ollama_res, "url": state.config.ollama_url },
            "sidecar": { "ok": sidecar_res, "url": state.config.sidecar_url },
        },
        "hardware": {
            "profile": hw.profile.as_str(),
            "effective_profile": effective.as_str(),
            "effective_draft_profile": effective_draft.as_str(),
            "override": override_mode,
            "cpu_threads": hw.cpu_threads,
            "ram_mb": hw.ram_mb,
            "vram_mb": hw.vram_mb,
            "gpu_name": hw.gpu_name,
            "max_concurrent_ffmpeg": max_jobs,
            "nvenc": hw.nvenc_status,
            "qsv": hw.qsv_status,
            "amf": hw.amf_status,
            "cuvid": hw.cuvid_status,
            "libass": hw.ffmpeg.has_libass,
        },
        "resource_pressure": pressure,
        "feature_flags": clipforge_core::feature_flags(),
        "storage": storage,
    }))
}

/// Exportable redacted diagnostic bundle for support & debugging (PRD §24.5).
async fn diagnostics_bundle_handler(
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    let hw = clipforge_media::hardware_capabilities().await;
    let effective = clipforge_media::hw_profile::effective_profile(hw);
    let pressure = clipforge_media::sample_resource_pressure(
        &state.config.work_dir,
        clipforge_media::hw_profile::active_interactive_jobs(),
    );
    let storage = clipforge_pipeline::storage::inspect_cache_usage(&state.config.work_dir).await;
    let log_path = state.config.work_dir.join("logs").join("daemon.log");
    let log_tail = match tokio::fs::read(&log_path).await {
        Ok(bytes) => {
            let start = bytes.len().saturating_sub(12 * 1024);
            String::from_utf8_lossy(&bytes[start..]).into_owned()
        }
        Err(_) => String::new(),
    };
    let active_tasks: Vec<serde_json::Value> = state
        .motion_progress
        .lock()
        .map(|m| m.values().cloned().collect())
        .unwrap_or_default();

    Json(serde_json::json!({
        "generated_at": chrono::Utc::now().to_rfc3339(),
        "app": {
            "service": "clipforge-api",
            "version": env!("CARGO_PKG_VERSION"),
            "commit": env!("GIT_HASH"),
            "os": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
            "ffmpeg_version": hw.ffmpeg.version,
        },
        "hardware": {
            "profile": hw.profile.as_str(),
            "effective_profile": effective.as_str(),
            "effective_draft_profile": clipforge_media::hw_profile::effective_draft_profile(hw).as_str(),
            "cpu_threads": hw.cpu_threads,
            "ram_mb": hw.ram_mb,
            "vram_mb": hw.vram_mb,
            "gpu_name": hw.gpu_name,
            "nvenc": hw.nvenc_status,
            "qsv": hw.qsv_status,
            "amf": hw.amf_status,
            "cuvid": hw.cuvid_status,
        },
        "resource_pressure": pressure,
        "feature_flags": clipforge_core::feature_flags(),
        "storage": storage,
        "recent_tasks": active_tasks,
        "log_tail": log_tail,
    }))
}

#[derive(Deserialize)]
struct ProfileOverrideRequest {
    profile: String,
}

async fn update_profile_handler(
    Json(body): Json<ProfileOverrideRequest>,
) -> impl IntoResponse {
    let raw = body.profile.trim().to_ascii_lowercase();
    let parsed = if raw == "auto" {
        None
    } else {
        clipforge_media::PerformanceProfile::parse(&raw)
    };
    clipforge_media::hw_profile::set_runtime_profile_override(parsed);
    let hw = clipforge_media::hardware_capabilities().await;
    let effective = clipforge_media::hw_profile::effective_profile(hw);
    Json(serde_json::json!({
        "override": parsed.map(|p| p.as_str()).unwrap_or("auto"),
        "effective_profile": effective.as_str(),
        "detected_profile": hw.profile.as_str(),
    }))
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, state))
}

async fn handle_socket(mut socket: WebSocket, state: Arc<AppState>) {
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

    let mut rx = state.events_tx.subscribe();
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
            ev = rx.recv() => {
                match ev {
                    Ok(payload) => {
                        if socket.send(Message::Text(payload.to_string().into())).await.is_err() {
                            break;
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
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

    let raw_val = serde_json::to_value(req.options.unwrap_or_default())
        .map_err(|e| CoreError::Validation(e.to_string()))?;
    let brief = Brief::from_options(&raw_val)?;
    let opts = serde_json::to_value(brief.to_source_options())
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

    // Cegah job duplikat/zombie: jika sudah ada job aktif untuk source ini, kembalikan job yang ada
    let existing_job_opt: Option<Uuid> = sqlx::query_scalar(
        r#"
        SELECT id FROM jobs
        WHERE state IN ('queued', 'running')
          AND (payload->>'source_id')::uuid = $1
        ORDER BY created_at DESC
        LIMIT 1
        "#,
    )
    .bind(source_id)
    .fetch_optional(&state.pool)
    .await
    .unwrap_or(None);

    let job_id = match existing_job_opt {
        Some(existing_id) => existing_id,
        None => {
            JobQueue::enqueue(
                &state.pool,
                JobKind::Ingest,
                serde_json::json!({ "source_id": source_id }),
            )
            .await?
        }
    };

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
        r#"
        SELECT
            s.id,
            s.path,
            s.status,
            s.duration_s::float8 as duration_s,
            s.options,
            s.created_at,
            (SELECT COUNT(*)::int FROM clips c WHERE c.source_id = s.id) as generated_count,
            (
                SELECT jsonb_build_object(
                    'id', b.id,
                    'job_id', b.job_id,
                    'mode', b.mode,
                    'target_count', b.target_count,
                    'existing_count', b.existing_count,
                    'requested_delta', b.requested_delta,
                    'generated_count', b.generated_count,
                    'status', b.status,
                    'reason', b.reason,
                    'created_at', b.created_at,
                    'completed_at', b.completed_at
                )
                FROM clip_generation_batches b
                WHERE b.source_id = s.id
                ORDER BY b.created_at DESC
                LIMIT 1
            ) as latest_batch
        FROM sources s
        ORDER BY s.created_at DESC
        "#,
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
            let raw_options: serde_json::Value = r.try_get("options").unwrap_or_else(|_| serde_json::json!({}));
            let options = normalize_source_options_json(raw_options);
            let generated_count: i32 = r.try_get("generated_count").unwrap_or(0);
            let target_clip_count: i64 = options
                .get("target_clip_count")
                .or_else(|| options.get("clip_count"))
                .and_then(|v| v.as_i64())
                .unwrap_or_else(|| if generated_count > 0 { generated_count as i64 } else { 5 });
            let latest_batch: Option<serde_json::Value> = r.try_get("latest_batch").ok().flatten();
            let created_at: chrono::DateTime<chrono::Utc> = r.get("created_at");

            serde_json::json!({
                "id": id,
                "path": path,
                "status": status,
                "duration_s": duration,
                "created_at": created_at,
                "clip_count": generated_count,
                "generated_count": generated_count,
                "target_clip_count": target_clip_count,
                "options": options,
                "latest_batch": latest_batch
            })
        })
        .collect();

    Ok(Json(items))
}

fn default_generate_mode() -> String {
    "append".to_string()
}

#[derive(Deserialize)]
pub struct GenerateClipsRequest {
    pub target_count: i64,
    #[serde(default = "default_generate_mode")]
    pub mode: String,
}

async fn generate_source_clips(
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
    Json(req): Json<GenerateClipsRequest>,
) -> Result<impl IntoResponse, ApiError> {
    if !(1..=50).contains(&req.target_count) {
        return Err(
            CoreError::BriefValidation("target_count harus di antara 1 dan 50".to_string()).into(),
        );
    }
    let mode = match req.mode.trim().to_ascii_lowercase().as_str() {
        "append" | "" => "append",
        "regenerate" | "replace" => "regenerate",
        other => {
            return Err(CoreError::Validation(format!(
                "Mode generasi '{}' tidak dikenali (gunakan 'append' atau 'regenerate')",
                other
            ))
            .into());
        }
    };

    let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM sources WHERE id = $1)")
        .bind(id)
        .fetch_one(&state.pool)
        .await
        .map_err(|e| CoreError::ExternalService(format!("Failed to check source: {}", e)))?;
    if !exists {
        return Err(CoreError::NotFound(format!("Source {} not found", id)).into());
    }

    // Jika sudah ada job ingest/analyze aktif untuk source ini, kembalikan job tersebut agar tidak ganda.
    let active_job: Option<Uuid> = sqlx::query_scalar(
        r#"
        SELECT id FROM jobs
        WHERE state IN ('queued', 'running')
          AND kind IN ('ingest', 'analyze')
          AND (payload->>'source_id')::uuid = $1
        ORDER BY created_at DESC
        LIMIT 1
        "#,
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await
    .unwrap_or(None);

    if let Some(job_id) = active_job {
        let existing_count: i32 =
            sqlx::query_scalar("SELECT COUNT(*)::int FROM clips WHERE source_id = $1")
                .bind(id)
                .fetch_one(&state.pool)
                .await
                .unwrap_or(0);
        return Ok((
            StatusCode::ACCEPTED,
            Json(serde_json::json!({
                "source_id": id,
                "job_id": job_id,
                "status": "running",
                "already_running": true,
                "existing_count": existing_count,
                "target_count": req.target_count,
                "message": "Proses generasi klip untuk proyek ini sedang berjalan."
            })),
        ));
    }

    let existing_count: i32 =
        sqlx::query_scalar("SELECT COUNT(*)::int FROM clips WHERE source_id = $1")
            .bind(id)
            .fetch_one(&state.pool)
            .await
            .map_err(|e| CoreError::ExternalService(format!("Failed to count clips: {}", e)))?;

    // Simpan target baru di sources.options tanpa menghapus edit/klip yang ada.
    let opts_patch = serde_json::json!({
        "target_clip_count": req.target_count,
        "clip_count": req.target_count,
    });
    sqlx::query("UPDATE sources SET options = COALESCE(options, '{}'::jsonb) || $1 WHERE id = $2")
        .bind(&opts_patch)
        .bind(id)
        .execute(&state.pool)
        .await
        .map_err(|e| CoreError::ExternalService(format!("Failed to update source target: {}", e)))?;

    let target_i32 = req.target_count as i32;
    if mode == "append" && target_i32 <= existing_count {
        let msg = if target_i32 == existing_count {
            format!("Target diperbarui ke {} klip (sudah sesuai dengan {} klip yang tersedia).", target_i32, existing_count)
        } else {
            format!(
                "Target diturunkan ke {} klip. {} klip yang sudah ada tidak dihapus otomatis.",
                target_i32, existing_count
            )
        };
        let batch_id: Uuid = sqlx::query_scalar(
            r#"
            INSERT INTO clip_generation_batches (
                source_id, mode, target_count, existing_count, requested_delta, generated_count, status, reason, completed_at
            )
            VALUES ($1, 'append', $2, $3, 0, 0, 'done', $4, now())
            RETURNING id
            "#,
        )
        .bind(id)
        .bind(target_i32)
        .bind(existing_count)
        .bind(&msg)
        .fetch_one(&state.pool)
        .await
        .map_err(|e| CoreError::ExternalService(format!("Failed to record batch: {}", e)))?;

        return Ok((
            StatusCode::OK,
            Json(serde_json::json!({
                "source_id": id,
                "batch_id": batch_id,
                "status": "no_op",
                "existing_count": existing_count,
                "target_count": target_i32,
                "requested_delta": 0,
                "added_count": 0,
                "message": msg
            })),
        ));
    }

    let requested_delta = if mode == "append" {
        (target_i32 - existing_count).max(0)
    } else {
        target_i32
    };

    let batch_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO clip_generation_batches (
            source_id, mode, target_count, existing_count, requested_delta, status
        )
        VALUES ($1, $2, $3, $4, $5, 'running')
        RETURNING id
        "#,
    )
    .bind(id)
    .bind(mode)
    .bind(target_i32)
    .bind(existing_count)
    .bind(requested_delta)
    .fetch_one(&state.pool)
    .await
    .map_err(|e| CoreError::ExternalService(format!("Failed to create batch: {}", e)))?;

    let job_id = JobQueue::enqueue(
        &state.pool,
        JobKind::Analyze,
        serde_json::json!({
            "source_id": id,
            "target_count": target_i32,
            "mode": mode,
            "batch_id": batch_id,
        }),
    )
    .await?;

    let _ = sqlx::query("UPDATE clip_generation_batches SET job_id = $1 WHERE id = $2")
        .bind(job_id)
        .bind(batch_id)
        .execute(&state.pool)
        .await;

    Ok((
        StatusCode::ACCEPTED,
        Json(serde_json::json!({
            "source_id": id,
            "job_id": job_id,
            "batch_id": batch_id,
            "status": "queued",
            "mode": mode,
            "existing_count": existing_count,
            "target_count": target_i32,
            "requested_delta": requested_delta,
        })),
    ))
}

async fn list_source_batches(
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    let rows = sqlx::query(
        r#"
        SELECT id, job_id, mode, target_count, existing_count, requested_delta,
               generated_count, status, reason, created_at, completed_at
        FROM clip_generation_batches
        WHERE source_id = $1
        ORDER BY created_at DESC
        LIMIT 20
        "#,
    )
    .bind(id)
    .fetch_all(&state.pool)
    .await
    .map_err(|e| CoreError::ExternalService(format!("Failed to list batches: {}", e)))?;

    let batches: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|r| {
            serde_json::json!({
                "id": r.get::<Uuid, _>("id"),
                "job_id": r.try_get::<Option<Uuid>, _>("job_id").ok().flatten(),
                "mode": r.get::<String, _>("mode"),
                "target_count": r.get::<i32, _>("target_count"),
                "existing_count": r.get::<i32, _>("existing_count"),
                "requested_delta": r.get::<i32, _>("requested_delta"),
                "generated_count": r.get::<i32, _>("generated_count"),
                "status": r.get::<String, _>("status"),
                "reason": r.try_get::<Option<String>, _>("reason").ok().flatten(),
                "created_at": r.get::<chrono::DateTime<chrono::Utc>, _>("created_at"),
                "completed_at": r.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("completed_at").ok().flatten(),
            })
        })
        .collect();

    Ok(Json(serde_json::json!({
        "source_id": id,
        "batches": batches
    })))
}

async fn update_source_options(
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
    Json(options): Json<serde_json::Value>,
) -> Result<impl IntoResponse, ApiError> {
    if !options.is_object() {
        return Err(CoreError::Validation("Source options must be an object".to_string()).into());
    }
    let allowed = [
        "target_clip_count", "clip_count", "duration_preset", "target_duration", "niche", "video_goal",
        "target_audience", "custom_prompt", "aspect_ratio", "background_mode",
        "layout", "export_resolution", "crop_mode", "language", "platform", "selection_engine",
    ];
    let mut sanitized = serde_json::Map::new();
    for key in allowed {
        if let Some(value) = options.get(key) {
            sanitized.insert(key.to_string(), value.clone());
        }
    }
    let value = serde_json::Value::Object(sanitized);
    sqlx::query(
        "UPDATE sources SET options = COALESCE(options, '{}'::jsonb) || $1 WHERE id = $2",
    )
    .bind(&value)
    .bind(id)
    .execute(&state.pool)
    .await
    .map_err(|e| CoreError::ExternalService(format!("Failed to update source options: {}", e)))?;
    Ok(Json(serde_json::json!({ "source_id": id, "options": value })))
}

/// Hapus path hanya jika berada di dalam `work_dir` (aman dari path di luar workspace).
fn path_under_work(work_dir: &std::path::Path, path: &std::path::Path) -> bool {
    let Ok(work) = work_dir.canonicalize() else {
        return false;
    };
    let candidate = path
        .canonicalize()
        .unwrap_or_else(|_| path.to_path_buf());
    candidate.starts_with(&work)
}

async fn remove_fs_quiet(path: &std::path::Path) {
    if !path.exists() {
        return;
    }
    if path.is_dir() {
        if let Err(e) = tokio::fs::remove_dir_all(path).await {
            tracing::warn!("Gagal hapus folder {:?}: {}", path, e);
        }
    } else if let Err(e) = tokio::fs::remove_file(path).await {
        tracing::warn!("Gagal hapus file {:?}: {}", path, e);
    }
}

/// Hapus semua file/folder di `dir` yang namanya diawali `prefix` (hanya di dalam dir itu).
async fn remove_prefixed_in_dir(dir: &std::path::Path, prefix: &str) {
    let Ok(mut rd) = tokio::fs::read_dir(dir).await else {
        return;
    };
    while let Ok(Some(entry)) = rd.next_entry().await {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with(prefix) {
            continue;
        }
        let path = entry.path();
        // Parent sudah di workspace; tetap tolak traversal aneh.
        if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with(prefix))
        {
            remove_fs_quiet(&path).await;
        }
    }
}

async fn purge_if_under_work(work_dir: &std::path::Path, path: &std::path::Path) -> bool {
    if path.as_os_str().is_empty() || !path.exists() {
        return false;
    }
    if !path_under_work(work_dir, path) {
        return false;
    }
    remove_fs_quiet(path).await;
    true
}

/// Bersihkan artefak workspace lokal untuk satu source + klipnya.
async fn purge_source_workspace(
    work_dir: &std::path::Path,
    source_id: Uuid,
    source_path: &str,
    proxy_audio: Option<&str>,
    proxy_video: Option<&str>,
    clip_ids: &[Uuid],
    render_paths: &[Option<String>],
) -> usize {
    let mut removed = 0usize;

    // Video sumber (hanya salinan di workspace, bukan file asli di luar app).
    if purge_if_under_work(work_dir, &resolve_media_path(work_dir, source_path)).await {
        removed += 1;
    }
    for raw in [proxy_audio, proxy_video].into_iter().flatten() {
        if purge_if_under_work(work_dir, &resolve_media_path(work_dir, raw)).await {
            removed += 1;
        }
    }

    let sid = source_id.to_string();
    for rel in [
        format!("proxies/{sid}_audio.wav"),
        format!("proxies/{sid}_preview.mp4"),
        format!("thumbnails/source_{sid}.jpg"),
    ] {
        if purge_if_under_work(work_dir, &work_dir.join(rel)).await {
            removed += 1;
        }
    }
    // Unduhan: `{source_id}.ext` atau nama lain yang diawali id.
    remove_prefixed_in_dir(&work_dir.join("downloads"), &sid).await;

    // Scan each artifact directory once instead of O(N_clips × N_files)
    let clip_prefixes: std::collections::HashSet<String> =
        clip_ids.iter().map(|id| id.to_string()).collect();
    for cid in &clip_prefixes {
        if purge_if_under_work(work_dir, &work_dir.join("media").join(cid)).await {
            removed += 1;
        }
    }
    if !clip_prefixes.is_empty() {
        for sub in ["previews", "renders", "clip_cuts", "faces", "thumbnails"] {
            let dir = work_dir.join(sub);
            if let Ok(mut rd) = tokio::fs::read_dir(&dir).await {
                while let Ok(Some(entry)) = rd.next_entry().await {
                    if let Some(name) = entry.file_name().to_str() {
                        let prefix = name
                            .split(['_', '.'])
                            .next()
                            .unwrap_or("");
                        if clip_prefixes.contains(prefix) && purge_if_under_work(work_dir, &entry.path()).await {
                            removed += 1;
                        }
                    }
                }
            }
        }
    }

    for rp in render_paths.iter().flatten() {
        if purge_if_under_work(work_dir, &resolve_media_path(work_dir, rp)).await {
            removed += 1;
        }
    }

    removed
}

/// Hapus proyek (source) dari database + seluruh artefak footage di workspace lokal
/// (downloads, proxies, media/, previews, renders, clip_cuts, thumbnails, faces).
/// File di luar `work_dir` (video asli user) tidak disentuh.
async fn delete_source(
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    let db_err = |e: sqlx::Error| CoreError::ExternalService(format!("Failed to delete source: {}", e));
    let sid = id.to_string();
    let job_match = "(payload->>'source_id' = $1 OR payload->>'clip_id' IN \
                     (SELECT id::text FROM clips WHERE source_id::text = $1))";

    let mut tx = state.pool.begin().await.map_err(db_err)?;
    let src_row = sqlx::query(
        "SELECT path, proxy_audio_path, proxy_video_path FROM sources WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db_err)?;
    let Some(src_row) = src_row else {
        return Err(CoreError::NotFound(format!("Source {} not found", id)).into());
    };
    let source_path: String = src_row.get("path");
    let proxy_audio: Option<String> = src_row.get("proxy_audio_path");
    let proxy_video: Option<String> = src_row.get("proxy_video_path");

    let busy: bool = sqlx::query_scalar(&format!(
        "SELECT EXISTS (SELECT 1 FROM jobs WHERE state IN ('queued', 'running') AND {job_match})"
    ))
    .bind(&sid)
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;
    if busy {
        return Err(CoreError::Validation(
            "Proyek masih diproses. Batalkan atau tunggu job-nya selesai sebelum menghapus.".to_string(),
        )
        .into());
    }

    let clip_rows = sqlx::query("SELECT id, render_path FROM clips WHERE source_id = $1")
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db_err)?;
    let clip_ids: Vec<Uuid> = clip_rows.iter().map(|r| r.get("id")).collect();
    let render_paths: Vec<Option<String>> = clip_rows.iter().map(|r| r.get("render_path")).collect();
    let clips = clip_ids.len() as i64;

    sqlx::query("DELETE FROM uploads WHERE clip_id IN (SELECT id FROM clips WHERE source_id = $1)")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    sqlx::query(&format!("DELETE FROM jobs WHERE {job_match}"))
        .bind(&sid)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    sqlx::query("DELETE FROM sources WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;

    let purged = purge_source_workspace(
        &state.config.work_dir,
        id,
        &source_path,
        proxy_audio.as_deref(),
        proxy_video.as_deref(),
        &clip_ids,
        &render_paths,
    )
    .await;

    info!(
        "Source {} deleted ({} clips, ~{} workspace paths purged)",
        id, clips, purged
    );
    Ok(Json(serde_json::json!({
        "source_id": id,
        "deleted": true,
        "clips": clips,
        "workspace_purged": purged,
    })))
}

async fn list_all_clips(State(state): State<Arc<AppState>>) -> Result<impl IntoResponse, ApiError> {
    let rows = sqlx::query(
        r#"
        SELECT id, source_id, start_s::float8 as start_s, end_s::float8 as end_s, score::float4 as score, features, reason, state, title, description, hashtags, created_at, edit_spec, motion_spec, motion_schema_version,
               COALESCE(edit_rev, 0)::bigint AS edit_rev, COALESCE(motion_rev, 0)::bigint AS motion_rev,
               render_path
        FROM clips
        ORDER BY created_at DESC
        "#,
    )
    .fetch_all(&state.pool)
    .await
    .map_err(|e| CoreError::ExternalService(format!("Failed to get all clips: {}", e)))?;

    let items: Vec<serde_json::Value> = rows.into_iter().map(clip_row_to_json).collect();

    Ok(Json(items))
}

async fn get_analytics(State(state): State<Arc<AppState>>) -> Result<impl IntoResponse, ApiError> {
    let row = sqlx::query(
        r#"
        SELECT
            (SELECT count(*) FROM clips) AS total_clips,
            (SELECT count(*) FROM clips WHERE state = 'approved') AS approved_clips,
            (SELECT count(*) FROM sources) AS total_sources,
            (SELECT count(*) FROM uploads) AS total_uploads
        "#,
    )
    .fetch_one(&state.pool)
    .await;

    let (total_clips, approved_clips, total_sources, total_uploads) = match row {
        Ok(r) => (
            r.try_get::<i64, _>("total_clips").unwrap_or(0),
            r.try_get::<i64, _>("approved_clips").unwrap_or(0),
            r.try_get::<i64, _>("total_sources").unwrap_or(0),
            r.try_get::<i64, _>("total_uploads").unwrap_or(0),
        ),
        Err(_) => (0, 0, 0, 0),
    };

    Ok(Json(serde_json::json!({
        "total_clips": total_clips,
        "approved_clips": approved_clips,
        "total_sources": total_sources,
        "total_uploads": total_uploads,
    })))
}

/// Serialisasi baris klip → JSON API (termasuk render_path / clip_cut_url untuk Live preview).
fn clip_row_to_json(r: sqlx::postgres::PgRow) -> serde_json::Value {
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
    let edit_spec: serde_json::Value = r.get("edit_spec");
    let motion_spec: serde_json::Value = r.try_get("motion_spec").unwrap_or(serde_json::Value::Null);
    let motion_schema_version: Option<String> = r.try_get("motion_schema_version").ok();
    let edit_rev: i64 = r.try_get("edit_rev").unwrap_or(0);
    let motion_rev: i64 = r.try_get("motion_rev").unwrap_or(0);
    let render_path: Option<String> = r.try_get("render_path").ok().flatten();
    let clip_cut_url = render_path
        .as_ref()
        .map(|_| format!("/workspace/clip_cuts/{id}.mp4"));

    serde_json::json!({
        "id": id,
        "source_id": src_id,
        "start_s": start_s,
        "end_s": end_s,
        "score": score,
        "features": features.clone(),
        "hook_headline": features.get("hook_headline").cloned().unwrap_or(serde_json::Value::Null),
        "reason": reason,
        "state": clip_state,
        "title": title,
        "description": description,
        "hashtags": hashtags,
        "created_at": created_at,
        "edit_spec": edit_spec,
        "motion_spec": motion_spec,
        "motion_schema_version": motion_schema_version,
        "edit_rev": edit_rev,
        "motion_rev": motion_rev,
        "render_path": render_path,
        "clip_cut_url": clip_cut_url,
    })
}

async fn get_source_clips(
    State(state): State<Arc<AppState>>,
    Path(source_id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    let rows = sqlx::query(
        r#"
        SELECT id, source_id, start_s::float8 as start_s, end_s::float8 as end_s, score::float4 as score, features, reason, state, title, description, hashtags, created_at, edit_spec, motion_spec, motion_schema_version,
               COALESCE(edit_rev, 0)::bigint AS edit_rev, COALESCE(motion_rev, 0)::bigint AS motion_rev,
               render_path
        FROM clips
        WHERE source_id = $1
        ORDER BY score DESC
        "#,
    )
    .bind(source_id)
    .fetch_all(&state.pool)
    .await
    .map_err(|e| CoreError::ExternalService(format!("Failed to get clips: {}", e)))?;

    let items: Vec<serde_json::Value> = rows.into_iter().map(clip_row_to_json).collect();

    Ok(Json(items))
}

/// Options source untuk UI Studio: alias `clip_count` / `target_duration` agar hydrate konsisten.
fn normalize_source_options_json(mut opts: serde_json::Value) -> serde_json::Value {
    if let Some(obj) = opts.as_object_mut() {
        if !obj.contains_key("clip_count") {
            if let Some(v) = obj.get("target_clip_count").cloned() {
                obj.insert("clip_count".into(), v);
            }
        }
        if !obj.contains_key("target_clip_count") {
            if let Some(v) = obj.get("clip_count").cloned() {
                obj.insert("target_clip_count".into(), v);
            }
        }
        if !obj.contains_key("target_duration") {
            if let Some(v) = obj.get("duration_preset").cloned() {
                obj.insert("target_duration".into(), v);
            }
        }
        if !obj.contains_key("duration_preset") {
            if let Some(v) = obj.get("target_duration").cloned() {
                obj.insert("duration_preset".into(), v);
            }
        }
    }
    opts
}

async fn fetch_source_options_json(
    pool: &DbPool,
    source_id: Option<&str>,
) -> Option<serde_json::Value> {
    let sid = Uuid::parse_str(source_id?).ok()?;
    let opts: serde_json::Value = sqlx::query_scalar("SELECT options FROM sources WHERE id = $1")
        .bind(sid)
        .fetch_optional(pool)
        .await
        .ok()
        .flatten()?;
    Some(normalize_source_options_json(opts))
}

async fn get_active_job(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    // Read-only: hindari write UPDATE dengan unindexed JSONB cast di setiap poll GET /api/jobs/active.
    let row = sqlx::query(
        r#"
        SELECT id, kind, state, stage, progress, stage_label, logs, attempts, last_error, payload, created_at
        FROM jobs
        WHERE state IN ('queued', 'running')
        ORDER BY created_at DESC
        LIMIT 1
        "#,
    )
    .fetch_optional(&state.pool)
    .await
    .map_err(|e| CoreError::ExternalService(e.to_string()))?;

    match row {
        Some(r) => {
            let id: Uuid = r.get("id");
            let kind: String = r.get("kind");
            let state_str: String = r.get("state");
            let stage: Option<String> = r.get("stage");
            let progress: Option<f32> = r.get("progress");
            let stage_label: Option<String> = r.get("stage_label");
            let logs: Option<serde_json::Value> = r.get("logs");
            let attempts: i32 = r.get("attempts");
            let last_error: Option<String> = r.get("last_error");
            let payload: serde_json::Value = r.get("payload");
            let source_id = payload.get("source_id").and_then(|v| v.as_str());
            let options = fetch_source_options_json(&state.pool, source_id).await;

            Ok(Json(serde_json::json!({
                "has_active": true,
                "id": id,
                "job_id": id,
                "kind": kind,
                "state": state_str,
                "stage": stage.unwrap_or_else(|| state_str.clone()),
                "progress": progress.unwrap_or(0.0),
                "stage_label": stage_label.unwrap_or_else(|| "Memproses...".to_string()),
                "logs": logs.unwrap_or_else(|| serde_json::json!([])),
                "source_id": source_id,
                "options": options,
                "attempts": attempts,
                "last_error": last_error,
            })))
        }
        None => Ok(Json(serde_json::json!({
            "has_active": false
        }))),
    }
}

async fn get_job_status(
    State(state): State<Arc<AppState>>,
    Path(job_id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    let row = sqlx::query(
        r#"
        SELECT id, kind, state, stage, progress, stage_label, logs, attempts, last_error, payload, created_at
        FROM jobs
        WHERE id = $1
        "#,
    )
    .bind(job_id)
    .fetch_optional(&state.pool)
    .await
    .map_err(|e| CoreError::ExternalService(e.to_string()))?;

    match row {
        Some(r) => {
            let id: Uuid = r.get("id");
            let kind: String = r.get("kind");
            let mut state_str: String = r.get("state");
            let mut stage: Option<String> = r.get("stage");
            let mut progress: Option<f32> = r.get("progress");
            let mut stage_label: Option<String> = r.get("stage_label");
            let logs: Option<serde_json::Value> = r.get("logs");
            let attempts: i32 = r.get("attempts");
            let last_error: Option<String> = r.get("last_error");
            let payload: serde_json::Value = r.get("payload");
            let source_id = payload.get("source_id").and_then(|v| v.as_str());

            // Jika job ingest berstatus running/queued tetapi sourcenya sudah ready atau klip sudah ada di DB, sinkronkan ke done.
            // Job 'analyze' inkremental berjalan pada source yang memang sudah ready & memiliki klip.
            let source_uuid_opt = source_id.and_then(|sid| Uuid::parse_str(sid).ok());
            if let (true, Some(s_uuid)) = (kind == "ingest" && (state_str == "running" || state_str == "queued"), source_uuid_opt) {
                    let s_status: Option<String> = sqlx::query_scalar("SELECT status FROM sources WHERE id = $1")
                        .bind(s_uuid)
                        .fetch_optional(&state.pool)
                        .await
                        .unwrap_or(None);

                    let has_clips: bool = sqlx::query_scalar(
                        "SELECT EXISTS (SELECT 1 FROM clips WHERE source_id = $1)",
                    )
                    .bind(s_uuid)
                    .fetch_one(&state.pool)
                    .await
                    .unwrap_or(false);

                    if s_status.as_deref() == Some("ready") || has_clips {
                        state_str = "done".to_string();
                        stage = Some("done".to_string());
                        progress = Some(1.0);
                        stage_label = Some("Selesai".to_string());

                        let _ = sqlx::query("UPDATE jobs SET state = 'done', stage = 'done', progress = 1.0, stage_label = 'Selesai' WHERE id = $1")
                            .bind(id)
                            .execute(&state.pool)
                            .await;
                    }
            }

            let options = fetch_source_options_json(&state.pool, source_id).await;

            Ok(Json(serde_json::json!({
                "id": id,
                "job_id": id,
                "kind": kind,
                "state": state_str,
                "stage": stage.unwrap_or_else(|| state_str.clone()),
                "progress": progress.unwrap_or(0.0),
                "stage_label": stage_label.unwrap_or_else(|| "Memproses...".to_string()),
                "logs": logs.unwrap_or_else(|| serde_json::json!([])),
                "attempts": attempts,
                "last_error": last_error,
                "source_id": source_id,
                "options": options,
            })))
        }
        None => Err(CoreError::NotFound(format!("Job {} not found", job_id)).into()),
    }
}

async fn cancel_job_handler(
    State(state): State<Arc<AppState>>,
    Path(job_id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    let Some(payload) = JobQueue::cancel_job(&state.pool, job_id).await? else {
        return Err(CoreError::Validation("Job sudah tidak aktif (selesai, gagal, atau sudah dibatalkan)".into()).into());
    };
    if let Some(src) = payload.get("source_id").and_then(|v| v.as_str()).and_then(|s| Uuid::parse_str(s).ok()) {
        let _ = sqlx::query(
            "UPDATE sources SET status = 'cancelled' WHERE id = $1 AND NOT EXISTS (SELECT 1 FROM clips WHERE source_id = $1)",
        )
        .bind(src)
        .execute(&state.pool)
        .await;
    }
    if let Some(batch_id) = payload.get("batch_id").and_then(|v| v.as_str()).and_then(|s| Uuid::parse_str(s).ok()) {
        let _ = sqlx::query(
            "UPDATE clip_generation_batches SET status = 'cancelled', completed_at = now() WHERE id = $1 AND status = 'running'",
        )
        .bind(batch_id)
        .execute(&state.pool)
        .await;
    }
    info!("Job {} dibatalkan oleh pengguna", job_id);
    Ok(Json(serde_json::json!({ "job_id": job_id, "state": "cancelled" })))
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

/// Buang segmen `__wm_*` dari array media bila watermark dimatikan / embed tanpa file.
fn strip_wm_media_segments(tl: &mut serde_json::Value) {
    let Some(media) = tl.get_mut("media").and_then(|m| m.as_array_mut()) else {
        return;
    };
    media.retain(|seg| {
        !seg
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .starts_with("__wm_")
    });
}

/// Saat client clear watermark tanpa (atau dengan) timeline parsial, pastikan patch
/// membawa `timeline_segments.media` tanpa `__wm_*` agar `jsonb ||` menimpa yang lama.
fn sanitize_watermark_edit_patch(
    spec: &mut serde_json::Value,
    existing: Option<&serde_json::Value>,
) {
    let wm_off = spec.get("watermark").and_then(|v| v.as_bool()) == Some(false);
    let emb = spec.get("watermark_embed");
    let emb_file = emb
        .and_then(|e| e.get("file"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    let emb_cleared = emb
        .map(|e| {
            e.as_object()
                .map(|o| o.is_empty() || emb_file.is_empty())
                .unwrap_or(emb_file.is_empty())
        })
        .unwrap_or(false);

    if !(wm_off || emb_cleared) {
        return;
    }

    // Pastikan embed benar-benar kosong di DB setelah merge.
    if emb_cleared || wm_off {
        spec["watermark_embed"] = serde_json::json!({});
    }

    let mut tl = spec
        .get("timeline_segments")
        .cloned()
        .or_else(|| existing.and_then(|e| e.get("timeline_segments").cloned()))
        .unwrap_or_else(|| serde_json::json!({}));

    if !tl.is_object() {
        tl = serde_json::json!({});
    }
    if tl.get("media").is_none() {
        tl["media"] = serde_json::json!([]);
    }
    strip_wm_media_segments(&mut tl);
    spec["timeline_segments"] = tl;
}

#[derive(Deserialize)]
struct UpdateClipRequest {
    title: Option<String>,
    hook_headline: Option<String>,
    description: Option<String>,
    hashtags: Option<Vec<String>>,
    start_ms: Option<i64>,
    end_ms: Option<i64>,
    edit_spec: Option<serde_json::Value>,
    /// Writeback dari Editor live (locked beats / editor_overlays).
    motion_spec: Option<serde_json::Value>,
    /// Rev `edit_spec` terakhir yang dilihat klien. Wajib cocok bila mengirim edit_spec.
    edit_rev: Option<i64>,
    /// Rev `motion_spec` terakhir yang dilihat klien. Wajib cocok bila mengirim motion_spec.
    motion_rev: Option<i64>,
}

async fn update_clip(
    State(state): State<Arc<AppState>>,
    Path(clip_id): Path<Uuid>,
    Json(payload): Json<UpdateClipRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let mut tx = state
        .pool
        .begin()
        .await
        .map_err(|e| CoreError::ExternalService(format!("begin tx: {e}")))?;

    let row = sqlx::query(
        r#"SELECT start_s::float8 AS start_s, end_s::float8 AS end_s,
                  edit_spec, motion_spec,
                  COALESCE(edit_rev, 0)::bigint AS edit_rev,
                  COALESCE(motion_rev, 0)::bigint AS motion_rev
           FROM clips WHERE id = $1 FOR UPDATE"#,
    )
    .bind(clip_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| CoreError::ExternalService(format!("lock clip: {e}")))?;

    let Some(row) = row else {
        return Err(CoreError::NotFound(format!("Clip {clip_id} not found")).into());
    };

    let old_start_ms: i64 = (row.get::<f64, _>("start_s") * 1000.0).round() as i64;
    let old_end_ms: i64 = (row.get::<f64, _>("end_s") * 1000.0).round() as i64;
    let mut edit_rev: i64 = row.get("edit_rev");
    let mut motion_rev: i64 = row.get("motion_rev");
    let existing_edit: serde_json::Value = row.get("edit_spec");
    let existing_motion: Option<serde_json::Value> = row.get("motion_spec");

    if payload.edit_spec.is_some() {
        if let Some(client_rev) = payload.edit_rev {
            if client_rev != edit_rev {
                let _ = tx.rollback().await;
                // Sertakan rev server agar klien bisa seed + retry (bukan rollback buta).
                return Ok((
                    StatusCode::CONFLICT,
                    Json(serde_json::json!({
                        "error": {
                            "code": "CONFLICT",
                            "message": format!(
                                "edit_rev stale: client={client_rev} server={edit_rev}"
                            ),
                        },
                        "edit_rev": edit_rev,
                        "motion_rev": motion_rev,
                    })),
                ));
            }
        }
    }
    if payload.motion_spec.is_some() {
        if let Some(client_rev) = payload.motion_rev {
            if client_rev != motion_rev {
                let _ = tx.rollback().await;
                return Ok((
                    StatusCode::CONFLICT,
                    Json(serde_json::json!({
                        "error": {
                            "code": "CONFLICT",
                            "message": format!(
                                "motion_rev stale: client={client_rev} server={motion_rev}"
                            ),
                        },
                        "edit_rev": edit_rev,
                        "motion_rev": motion_rev,
                    })),
                ));
            }
        } else {
            // Tanpa motion_rev: tolak replace sepihak agar plan server tidak tertimpa.
            let _ = tx.rollback().await;
            return Err(CoreError::Validation(
                "motion_spec requires motion_rev".into(),
            )
            .into());
        }
    }

    if let Some(title) = payload.title {
        sqlx::query("UPDATE clips SET title = $1 WHERE id = $2")
            .bind(title)
            .bind(clip_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| CoreError::ExternalService(format!("update title: {e}")))?;
    }
    if let Some(desc) = payload.description {
        sqlx::query("UPDATE clips SET description = $1 WHERE id = $2")
            .bind(desc)
            .bind(clip_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| CoreError::ExternalService(format!("update description: {e}")))?;
    }
    if let Some(tags) = payload.hashtags {
        sqlx::query("UPDATE clips SET hashtags = $1 WHERE id = $2")
            .bind(tags)
            .bind(clip_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| CoreError::ExternalService(format!("update hashtags: {e}")))?;
    }
    let trim_changed = payload.start_ms.is_some() || payload.end_ms.is_some();
    let new_start_ms = payload.start_ms.unwrap_or(old_start_ms);
    let new_end_ms = payload.end_ms.unwrap_or(old_end_ms);
    if let Some(s) = payload.start_ms {
        sqlx::query("UPDATE clips SET start_s = $1::numeric WHERE id = $2")
            .bind(s as f64 / 1000.0)
            .bind(clip_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| CoreError::ExternalService(format!("update start_s: {e}")))?;
    }
    if let Some(e) = payload.end_ms {
        sqlx::query("UPDATE clips SET end_s = $1::numeric WHERE id = $2")
            .bind(e as f64 / 1000.0)
            .bind(clip_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| CoreError::ExternalService(format!("update end_s: {e}")))?;
    }
    if trim_changed && payload.edit_spec.is_none() {
        sqlx::query("UPDATE clips SET edit_rev = edit_rev + 1 WHERE id = $1")
            .bind(clip_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| CoreError::ExternalService(format!("bump edit_rev: {e}")))?;
        edit_rev += 1;
    }
    if new_start_ms != old_start_ms && payload.motion_spec.is_none() {
        if let Some(mut ms_val) = existing_motion {
            if let Some(obj) = ms_val.as_object_mut() {
                let delta = old_start_ms - new_start_ms;
                let new_dur = (new_end_ms - new_start_ms).max(1000);
                if let Some(beats) = obj.get_mut("beats").and_then(|v| v.as_array_mut()) {
                    let mut shifted = Vec::with_capacity(beats.len());
                    for mut b in beats.drain(..) {
                        if let Some(bm) = b.as_object_mut() {
                            if let (Some(bs), Some(be)) = (
                                bm.get("start_ms").and_then(|v| v.as_i64()),
                                bm.get("end_ms").and_then(|v| v.as_i64()),
                            ) {
                                let ns = (bs + delta).clamp(0, new_dur);
                                let ne = (be + delta).clamp(0, new_dur);
                                if ne > ns {
                                    bm.insert("start_ms".into(), serde_json::json!(ns));
                                    bm.insert("end_ms".into(), serde_json::json!(ne));
                                    shifted.push(b);
                                }
                                continue;
                            }
                        }
                        shifted.push(b);
                    }
                    *beats = shifted;
                }
            }
            sqlx::query(
                r#"UPDATE clips SET motion_spec = $1, motion_rev = motion_rev + 1 WHERE id = $2"#,
            )
            .bind(ms_val)
            .bind(clip_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| CoreError::ExternalService(format!("shift motion_spec: {e}")))?;
            motion_rev += 1;
        }
    }
    if let Some(mut spec) = payload.edit_spec {
        if let Some(caps) = spec.get_mut("captions") {
            let incoming_empty = caps
                .get("overrides")
                .and_then(|v| v.as_array())
                .map(|a| a.is_empty())
                .unwrap_or(true);
            if incoming_empty {
                if let Some(ov) = existing_edit.pointer("/captions/overrides") {
                    caps["overrides"] = ov.clone();
                }
            }
        }
        sanitize_watermark_edit_patch(&mut spec, Some(&existing_edit));

        sqlx::query(
            r#"UPDATE clips SET
                edit_spec = COALESCE(edit_spec, '{}'::jsonb) || $1,
                edit_rev = edit_rev + 1
               WHERE id = $2"#,
        )
        .bind(spec)
        .bind(clip_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| CoreError::ExternalService(format!("update edit_spec: {e}")))?;
        edit_rev += 1;
    }
    if let Some(ms) = payload.motion_spec {
        sqlx::query(
            r#"UPDATE clips SET
                motion_spec = $1,
                motion_rev = motion_rev + 1
               WHERE id = $2"#,
        )
        .bind(ms)
        .bind(clip_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| CoreError::ExternalService(format!("update motion_spec: {e}")))?;
        motion_rev += 1;
    }
    if let Some(hh) = payload.hook_headline {
        sqlx::query(
            r#"UPDATE clips SET features = jsonb_set(
                COALESCE(features, '{}'::jsonb), '{hook_headline}', to_jsonb($1::text), true
            ) WHERE id = $2"#,
        )
        .bind(hh)
        .bind(clip_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| CoreError::ExternalService(format!("update hook_headline: {e}")))?;
    }

    tx.commit()
        .await
        .map_err(|e| CoreError::ExternalService(format!("commit: {e}")))?;

    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "clip_id": clip_id,
            "status": "updated",
            "edit_rev": edit_rev,
            "motion_rev": motion_rev,
        })),
    ))
}

/// Reset satu klip ke kondisi asli: hapus motion plan + edit_spec (media/caption/timeline/angle).
/// Rentang start/end klip tetap. Preview motion cache ikut dibersihkan.
async fn reset_clip_handler(
    State(state): State<Arc<AppState>>,
    Path(clip_id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    let exists: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM clips WHERE id = $1")
        .bind(clip_id)
        .fetch_optional(&state.pool)
        .await
        .map_err(|e| CoreError::ExternalService(format!("Gagal cek klip: {e}")))?;
    if exists.is_none() {
        return Err(CoreError::NotFound(format!("Clip {clip_id} not found")).into());
    }

    // motion_spec & motion_schema_version NOT NULL — reset ke default kosong, bukan NULL.
    sqlx::query(
        r#"UPDATE clips SET
            edit_spec = '{}'::jsonb,
            motion_spec = '{}'::jsonb,
            motion_schema_version = 'motion_plan/1',
            edit_rev = edit_rev + 1,
            motion_rev = motion_rev + 1
         WHERE id = $1"#,
    )
    .bind(clip_id)
    .execute(&state.pool)
    .await
    .map_err(|e| CoreError::ExternalService(format!("Gagal reset klip: {e}")))?;

    let previews = state.config.work_dir.join("previews");
    for name in [
        format!("{clip_id}_preview.mp4"),
        format!("{clip_id}_preview.key"),
        format!("{clip_id}_preview.tmp.mp4"),
        format!("{clip_id}_preview.ass"),
        format!("{clip_id}_preview_base.mp4"),
        format!("{clip_id}_preview_base.key"),
        format!("{clip_id}_preview_base.tmp.mp4"),
        format!("{clip_id}_preview.filter.txt"),
    ] {
        let _ = tokio::fs::remove_file(previews.join(name)).await;
    }
    // Media B-roll/stiker yang diunggah untuk klip ini — hapus folder library.
    let media_dir = state.config.work_dir.join("media").join(clip_id.to_string());
    if let Err(e) = tokio::fs::remove_dir_all(&media_dir).await {
        tracing::warn!("Reset klip {clip_id}: gagal hapus media dir {}: {e}", media_dir.display());
    }

    Ok(Json(serde_json::json!({
        "clip_id": clip_id,
        "status": "reset",
        "edit_spec": {},
        "motion_spec": {},
    })))
}

async fn ensure_clip_transcribed(
    pool: &sqlx::PgPool,
    config: &clipforge_core::AppConfig,
    source_id: Uuid,
    start_s: f64,
    end_s: f64,
) {
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM transcript_words WHERE source_id = $1 AND start_s >= $2 AND end_s <= $3",
    )
    .bind(source_id)
    .bind(start_s)
    .bind(end_s)
    .fetch_one(pool)
    .await
    .unwrap_or(0);

    if count > 0 {
        return;
    }

    let audio_path = format!("workspace/proxies/{}_audio.wav", source_id);
    let full_path = std::path::Path::new(&audio_path);
    if !full_path.exists() {
        return;
    }

    let Ok(abs_audio_path) = std::fs::canonicalize(full_path) else {
        return;
    };

    static SIDECAR_CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    let client = SIDECAR_CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(5))
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    });
    let body = serde_json::json!({
        "audio_path": abs_audio_path.to_string_lossy().to_string(),
        "language": "id",
        "model": "tiny",
        "start_s": start_s,
        "end_s": end_s,
        "word_timestamps": true
    });

    // Mode kedua: potong & unggah segmen audio klip saja ke worker Colab
    // agar tidak mengirim file audio utuh; timestamp hasil digeser +start_s.
    let mut remote_time_offset = 0.0_f64;
    let remote_token = if config.remote_worker {
        match config.remote_sidecar_token() {
            Ok(t) => Some(t.to_string()),
            Err(e) => {
                tracing::warn!("ensure_clip_transcribed dilewati: {e}");
                return;
            }
        }
    } else {
        None
    };
    let job_data: serde_json::Value = if config.remote_worker {
        let clip_dur = (end_s - start_s).max(0.1);
        let (upload_path, tmp_seg, req_start, req_end) =
            match clipforge_pipeline::remote_worker::extract_audio_segment(
                full_path,
                start_s,
                end_s,
                "clip_asr",
            )
            .await
            {
                Ok(seg) => {
                    remote_time_offset = start_s;
                    (seg.clone(), Some(seg), 0.0, clip_dur)
                }
                Err(e) => {
                    tracing::warn!("Potong segmen audio gagal ({e}); fallback unggah audio penuh");
                    (full_path.to_path_buf(), None, start_s, end_s)
                }
            };
        let fields = vec![
            ("language".to_string(), "id".to_string()),
            ("model".to_string(), "tiny".to_string()),
            ("start_s".to_string(), format!("{req_start:.3}")),
            ("end_s".to_string(), format!("{req_end:.3}")),
            ("word_timestamps".to_string(), "true".to_string()),
        ];
        let res = clipforge_pipeline::remote_worker::post_remote_file(
            client,
            config,
            "transcribe",
            &upload_path,
            &fields,
            std::time::Duration::from_secs(1800),
        )
        .await;
        if let Some(seg) = tmp_seg {
            let _ = tokio::fs::remove_file(seg).await;
        }
        match res {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!("ensure_clip_transcribed remote gagal: {e}");
                return;
            }
        }
    } else {
        let Ok(resp) = client
            .post(format!("{}/v1/transcribe", config.sidecar_url.trim_end_matches('/')))
            .header("X-Sidecar-Token", &config.sidecar_token)
            .json(&body)
            .send()
            .await else {
            return;
        };
        let Ok(v) = resp.json::<serde_json::Value>().await else {
            return;
        };
        v
    };

    let Some(job_id) = job_data.get("job_id").and_then(|v| v.as_str()) else {
        return;
    };

    let (max_polls, poll_delay) = if config.remote_worker {
        (60usize, tokio::time::Duration::from_millis(1000))
    } else {
        (20usize, tokio::time::Duration::from_millis(500))
    };
    let mut poll_errors = 0u32;

    for _ in 0..max_polls {
        tokio::time::sleep(poll_delay).await;
        let jobs_url = if config.remote_worker {
            clipforge_pipeline::remote_worker::remote_job_url(config, job_id)
        } else {
            format!("{}/v1/jobs/{}", config.sidecar_url.trim_end_matches('/'), job_id)
        };
        let chk_req = if let Some(tok) = remote_token.as_deref() {
            client
                .get(jobs_url)
                .header("X-Sidecar-Token", tok)
                .bearer_auth(tok)
        } else {
            client
                .get(jobs_url)
                .header("X-Sidecar-Token", &config.sidecar_token)
        };
        let Ok(chk) = chk_req.send().await else {
            poll_errors += 1;
            if config.remote_worker && poll_errors >= 5 {
                return;
            }
            continue;
        };
        if !chk.status().is_success() {
            poll_errors += 1;
            if config.remote_worker && (chk.status().as_u16() == 404 || poll_errors >= 5) {
                return;
            }
            continue;
        }
        poll_errors = 0;

        let Ok(data) = chk.json::<serde_json::Value>().await else {
            continue;
        };

        let status = data.get("status").and_then(|v| v.as_str());
        if status == Some("failed") {
            return;
        }
        if status != Some("done") {
            continue;
        }

        if let Some(segments) = data
            .get("result")
            .and_then(|r| r.get("segments"))
            .and_then(|s| s.as_array())
        {
            let base_idx: i32 = sqlx::query_scalar(
                "SELECT COALESCE(MAX(idx), -1) + 1 FROM transcript_words WHERE source_id = $1",
            )
            .bind(source_id)
            .fetch_one(pool)
            .await
            .unwrap_or(0);

            let mut cur_idx = base_idx;
            let mut batch: Vec<(i32, f64, f64, String)> = Vec::new();
            for seg in segments {
                if let Some(words) = seg.get("words").and_then(|w| w.as_array()) {
                    for w in words {
                        let w_text = w.get("word").and_then(|v| v.as_str()).unwrap_or("").trim();
                        let w_start = w
                            .get("start")
                            .and_then(|v| v.as_f64())
                            .map(|t| t + remote_time_offset)
                            .unwrap_or(start_s);
                        let w_end = w
                            .get("end")
                            .and_then(|v| v.as_f64())
                            .map(|t| t + remote_time_offset)
                            .unwrap_or(w_start + 0.25);
                        if !w_text.is_empty() {
                            batch.push((cur_idx, w_start, w_end, w_text.to_string()));
                            cur_idx += 1;
                        }
                    }
                }
            }
            for chunk in batch.chunks(1000) {
                let idxs: Vec<i32> = chunk.iter().map(|r| r.0).collect();
                let starts: Vec<f64> = chunk.iter().map(|r| r.1).collect();
                let ends: Vec<f64> = chunk.iter().map(|r| r.2).collect();
                let words: Vec<String> = chunk.iter().map(|r| r.3.clone()).collect();
                let _ = sqlx::query(
                    r#"
                    INSERT INTO transcript_words (source_id, idx, start_s, end_s, word)
                    SELECT $1, idx, start_s::numeric, end_s::numeric, word
                    FROM UNNEST($2::int4[], $3::float8[], $4::float8[], $5::text[])
                        AS t(idx, start_s, end_s, word)
                    ON CONFLICT DO NOTHING
                    "#,
                )
                .bind(source_id)
                .bind(&idxs)
                .bind(&starts)
                .bind(&ends)
                .bind(&words)
                .execute(pool)
                .await;
            }
        }
        break;
    }
}

async fn get_clip_transcript(
    State(state): State<Arc<AppState>>,
    Path(clip_id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    let clip_row = sqlx::query(
        "SELECT source_id, start_s::float8 as start_s, end_s::float8 as end_s, title, reason FROM clips WHERE id = $1"
    )
    .bind(clip_id)
    .fetch_optional(&state.pool)
    .await
    .map_err(|e| CoreError::ExternalService(format!("Failed to query clip: {}", e)))?;

    let Some(clip) = clip_row else {
        return Err(CoreError::NotFound(format!("Clip not found: {}", clip_id)).into());
    };

    let source_id: Uuid = clip.get("source_id");
    let start_s: f64 = clip.get("start_s");
    let end_s: f64 = clip.get("end_s");
    let clip_title: Option<String> = clip.get("title");
    let clip_reason: Option<String> = clip.get("reason");

    ensure_clip_transcribed(&state.pool, &state.config, source_id, start_s, end_s).await;

    let words_rows = sqlx::query(
        r#"
        SELECT idx, start_s::float8 as start_s, end_s::float8 as end_s, word
        FROM transcript_words
        WHERE source_id = $1 AND start_s >= $2 AND end_s <= $3
        ORDER BY idx ASC
        "#,
    )
    .bind(source_id)
    .bind(start_s)
    .bind(end_s)
    .fetch_all(&state.pool)
    .await
    .unwrap_or_default();

    let words: Vec<serde_json::Value> = words_rows
        .into_iter()
        .map(|r| {
            let idx: i32 = r.get("idx");
            let s: f64 = r.get("start_s");
            let e: f64 = r.get("end_s");
            let w: String = r.get("word");
            serde_json::json!({
                "idx": idx,
                "start_s": s,
                "end_s": e,
                "start_ms": (s * 1000.0) as i64,
                "end_ms": (e * 1000.0) as i64,
                "word": w
            })
        })
        .collect();

    // Jangan mengarang kata dari title/reason — UI harus tahu bila Whisper kosong
    // (sering di gaming audiovisual: peak audio tanpa VO di jendela klip).
    let _ = (clip_title, clip_reason);

    Ok(Json(serde_json::json!({
        "clip_id": clip_id,
        "source_id": source_id,
        "total_words": words.len(),
        "words": words,
        "empty_reason": if words.is_empty() {
            Some("Tidak ada kata Whisper di rentang klip ini. Video mungkin minim ucapan (mode audio-visual) atau transkripsi belum lengkap.")
        } else {
            None
        },
    })))
}

async fn generate_clip_text(
    State(state): State<Arc<AppState>>,
    Path(clip_id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    let clip_row = sqlx::query(
        "SELECT source_id, start_s::float8 as start_s, end_s::float8 as end_s, title, reason FROM clips WHERE id = $1"
    )
    .bind(clip_id)
    .fetch_optional(&state.pool)
    .await
    .map_err(|e| CoreError::ExternalService(format!("Failed to query clip: {}", e)))?;

    let Some(clip) = clip_row else {
        return Err(CoreError::NotFound(format!("Clip not found: {}", clip_id)).into());
    };

    let source_id: Uuid = clip.get("source_id");
    let start_s: f64 = clip.get("start_s");
    let end_s: f64 = clip.get("end_s");
    let old_title: Option<String> = clip.get("title");
    let old_reason: Option<String> = clip.get("reason");

    ensure_clip_transcribed(&state.pool, &state.config, source_id, start_s, end_s).await;

    let word_rows: Vec<String> = sqlx::query_scalar(
        "SELECT word FROM transcript_words WHERE source_id = $1 AND start_s >= $2 AND end_s <= $3 ORDER BY idx ASC"
    )
    .bind(source_id)
    .bind(start_s)
    .bind(end_s)
    .fetch_all(&state.pool)
    .await
    .unwrap_or_default();

    let spoken_text = if !word_rows.is_empty() {
        word_rows.join(" ")
    } else {
        let clean_title = old_title
            .as_deref()
            .unwrap_or("Konten edukasi dan bisnis")
            .replace("Rahasia Penting: ", "")
            .replace("Rahasia Penting:", "");
        format!("{}. {}", clean_title.trim(), old_reason.as_deref().unwrap_or("Tips rahasia sukses dan kalimat hook kuat"))
    };

    let llm = OllamaLlm::new(&state.config.ollama_url, &state.config.ollama_model);
    let meta = llm.generate_metadata(&spoken_text, "id", "youtube", 90).await.unwrap_or_else(|_| {
        let clean_old_title = old_title
            .unwrap_or_else(|| "Tips Sukses".to_string())
            .replace("Rahasia Penting: ", "")
            .replace("Rahasia Penting:", "")
            .trim()
            .to_string();
        let fallback_title = if clean_old_title.is_empty() {
            "Tips Sukses Menarik".to_string()
        } else {
            clean_old_title
        };
        clipforge_llm::ClipMetadata {
            title: fallback_title,
            description: format!("Dipotong otomatis dari transkrip video:\n\"{}\"\n\n#Shorts #ClipForge #Tips", spoken_text),
            hashtags: vec!["#Shorts".to_string(), "#Viral".to_string(), "#Tips".to_string()],
            hook_headline: Some("JANGAN SKIP INI!".to_string()),
        }
    });

    let hook_headline = meta.hook_headline.clone().unwrap_or_else(|| "WAJIB NONTON!".to_string());

    let _ = sqlx::query(
        r#"
        UPDATE clips
        SET title = $1,
            description = $2,
            hashtags = $3,
            features = jsonb_set(COALESCE(features, '{}'::jsonb), '{hook_headline}', to_jsonb($4::text), true)
        WHERE id = $5
        "#,
    )
    .bind(&meta.title)
    .bind(&meta.description)
    .bind(&meta.hashtags)
    .bind(&hook_headline)
    .bind(clip_id)
    .execute(&state.pool)
    .await;

    Ok(Json(serde_json::json!({
        "clip_id": clip_id,
        "title": meta.title,
        "description": meta.description,
        "hashtags": meta.hashtags,
        "hook_headline": hook_headline,
        "spoken_context": spoken_text
    })))
}

async fn get_clip_captions_handler(
    State(state): State<Arc<AppState>>,
    Path(clip_id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    let orchestrator = PipelineOrchestrator::new(state.pool.clone(), state.config.clone());
    let (pages, preset, edit_spec) = orchestrator
        .get_clip_captions(clip_id)
        .await
        .map_err(ApiError)?;

    Ok(Json(serde_json::json!({
        "clip_id": clip_id,
        "preset": preset,
        "edit_spec": edit_spec,
        "pages": pages,
    })))
}

async fn get_clip_ass_handler(
    State(state): State<Arc<AppState>>,
    Path(clip_id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    let orchestrator = PipelineOrchestrator::new(state.pool.clone(), state.config.clone());
    let ass_text = orchestrator
        .get_clip_ass(clip_id)
        .await
        .map_err(ApiError)?;

    Ok((
        [(axum::http::header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        ass_text,
    ))
}

async fn get_clip_edit_handler(
    State(state): State<Arc<AppState>>,
    Path(clip_id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    let row = sqlx::query("SELECT edit_spec FROM clips WHERE id = $1")
        .bind(clip_id)
        .fetch_optional(&state.pool)
        .await
        .map_err(|e| CoreError::ExternalService(format!("Failed to fetch edit_spec: {}", e)))?;

    match row {
        Some(r) => {
            let spec: serde_json::Value = r.get("edit_spec");
            Ok(Json(serde_json::json!({
                "clip_id": clip_id,
                "edit_spec": spec,
            })))
        }
        None => Err(CoreError::NotFound(format!("Clip {} not found", clip_id)).into()),
    }
}

#[derive(Deserialize)]
pub struct UpdateClipEditPayload {
    #[serde(default)]
    pub edit_spec: Option<serde_json::Value>,
    #[serde(default)]
    pub captions: Option<CaptionEditSpec>,
    #[serde(default)]
    pub clear_overrides: bool,
}

async fn update_clip_edit_handler(
    State(state): State<Arc<AppState>>,
    Path(clip_id): Path<Uuid>,
    Json(payload): Json<UpdateClipEditPayload>,
) -> Result<impl IntoResponse, ApiError> {
    let mut tx = state
        .pool
        .begin()
        .await
        .map_err(|e| CoreError::ExternalService(format!("begin tx: {e}")))?;

    let row = sqlx::query(
        r#"SELECT edit_spec, COALESCE(edit_rev, 0)::bigint AS edit_rev
           FROM clips WHERE id = $1 FOR UPDATE"#,
    )
    .bind(clip_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| CoreError::ExternalService(format!("Failed to fetch edit_spec: {}", e)))?;

    let Some(r) = row else {
        return Err(CoreError::NotFound(format!("Clip {} not found", clip_id)).into());
    };

    let mut current_spec: serde_json::Value = r.get("edit_spec");
    let mut edit_rev: i64 = r.get("edit_rev");
    if !current_spec.is_object() {
        current_spec = serde_json::json!({});
    }

    // Patch JSONB dalam transaksi (FOR UPDATE).
    // Naikkan edit_rev hanya bila kunci selain `captions` berubah — PUT /clips
    // sudah strip captions, jadi edit caption saja tidak boleh membuat editor 409.
    let mut bump_edit_rev = false;
    if let Some(new_spec) = payload.edit_spec
        && let Some(obj) = new_spec.as_object()
    {
        let touched_camera = obj.contains_key("reframe") || obj.contains_key("gaming_layout");
        let explicit_gme = obj
            .get("gaming_composition_active")
            .and_then(|v| v.as_bool())
            == Some(true);
        for (k, v) in obj {
            if k != "captions" {
                bump_edit_rev = true;
            }
            current_spec[k] = v.clone();
        }
        if touched_camera && !explicit_gme && current_spec.get("gaming_composition").is_some() {
            current_spec["gaming_composition_active"] = serde_json::json!(false);
            bump_edit_rev = true;
        }
    }

    if let Some(mut captions) = payload.captions {
        if !payload.clear_overrides
            && captions.overrides.is_empty()
            && let Some(existing_cap) = current_spec.get("captions")
            && let Some(existing_ov) = existing_cap.get("overrides")
            && let Ok(ov_list) = serde_json::from_value::<
                Vec<clipforge_media::caption::CaptionOverride>,
            >(existing_ov.clone())
        {
            captions.overrides = ov_list;
        }
        current_spec["captions"] = serde_json::to_value(captions).unwrap_or_default();
        // captions-only: bump_edit_rev tetap false
    }

    if bump_edit_rev {
        sqlx::query(
            r#"UPDATE clips SET edit_spec = $1, edit_rev = edit_rev + 1 WHERE id = $2"#,
        )
        .bind(&current_spec)
        .bind(clip_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| CoreError::ExternalService(format!("Failed to update edit_spec: {}", e)))?;
        edit_rev += 1;
    } else {
        sqlx::query(r#"UPDATE clips SET edit_spec = $1 WHERE id = $2"#)
            .bind(&current_spec)
            .bind(clip_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| CoreError::ExternalService(format!("Failed to update edit_spec: {}", e)))?;
    }

    tx.commit()
        .await
        .map_err(|e| CoreError::ExternalService(format!("commit: {e}")))?;

    Ok(Json(serde_json::json!({
        "clip_id": clip_id,
        "edit_spec": current_spec,
        "edit_rev": edit_rev,
        "status": "updated"
    })))
}

#[derive(Deserialize)]
pub struct PreviewRenderRequest {
    pub range_s: Option<[f64; 2]>,
    pub with_captions: Option<bool>,
    /// Render ulang walau preview yang cocok sudah ada.
    #[serde(default)]
    pub force: bool,
    /// Hanya kembalikan preview yang sudah ada (status "missing" bila belum ada); tidak merender.
    #[serde(default)]
    pub cached_only: bool,
}

async fn preview_render_handler(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Path(clip_id): Path<Uuid>,
    Json(payload): Json<PreviewRenderRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let request_id = headers
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| Uuid::parse_str(s.trim()).ok())
        .unwrap_or_else(Uuid::new_v4);
    let session_id = headers
        .get("x-session-id")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let started = std::time::Instant::now();
    let orchestrator = PipelineOrchestrator::new(state.pool.clone(), state.config.clone());
    let with_captions = payload.with_captions.unwrap_or(true);
    let base_file = state.config.work_dir.join("previews").join(format!("{}_preview_base.mp4", clip_id));
    // Video dasar basi tetap dikirim (`?v=stale-<mtime>`): Live Edit lebih baik memakai motion lama
    // daripada kembali ke klip asli sampai render berikutnya selesai.
    let base_url = |o: Option<(std::path::PathBuf, String)>| -> Option<String> {
        let v = match o {
            Some((_, key)) => key,
            None => {
                let meta = std::fs::metadata(&base_file).ok().filter(|m| m.len() > 0)?;
                let t = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
                format!("stale-{}", t.as_millis())
            }
        };
        Some(format!("/media/previews/{}_preview_base.mp4?v={}", clip_id, v))
    };
    let preview_file = state.config.work_dir.join("previews").join(format!("{}_preview.mp4", clip_id));
    // Versi = mtime file: URL sama selama file tidak berubah, jadi pemutar tidak memuat ulang tanpa perlu.
    let preview_version = || -> Option<String> {
        let meta = std::fs::metadata(&preview_file).ok().filter(|m| m.len() > 0)?;
        let t = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
        Some(t.as_millis().to_string())
    };
    if payload.range_s.is_none() && !payload.force {
        if let Some(path) = orchestrator.cached_preview(clip_id, with_captions).await {
            tracing::info!(
                target: "clipforge::perf",
                operation = "motion_preview",
                %request_id,
                session_id = %session_id,
                %clip_id,
                cache_hit = true,
                total_ms = started.elapsed().as_millis() as u64,
                status = "ready",
                "[PERF]"
            );
            return Ok(Json(serde_json::json!({
                "clip_id": clip_id,
                "preview_path": path.to_string_lossy().to_string(),
                "preview_url": format!("/media/previews/{}_preview.mp4", clip_id),
                "preview_version": preview_version(),
                "base_url": base_url(orchestrator.cached_preview_base(clip_id).await),
                "with_captions": with_captions,
                "status": "ready",
                "cached": true
            })));
        }
    }
    if payload.cached_only {
        // Preview lama yang sudah basi tetap dikirim agar editor bisa langsung menampilkannya
        // sambil merender versi baru di latar.
        if let Some(version) = preview_version() {
            tracing::info!(
                target: "clipforge::perf",
                operation = "motion_preview_lookup",
                %request_id,
                session_id = %session_id,
                %clip_id,
                cache_hit = false,
                total_ms = started.elapsed().as_millis() as u64,
                status = "stale",
                "[PERF]"
            );
            return Ok(Json(serde_json::json!({
                "clip_id": clip_id,
                "status": "stale",
                "preview_url": format!("/media/previews/{}_preview.mp4", clip_id),
                "preview_version": version,
                "base_url": base_url(orchestrator.cached_preview_base(clip_id).await),
            })));
        }
        tracing::info!(
            target: "clipforge::perf",
            operation = "motion_preview_lookup",
            %request_id,
            session_id = %session_id,
            %clip_id,
            cache_hit = false,
            total_ms = started.elapsed().as_millis() as u64,
            status = "missing",
            "[PERF]"
        );
        return Ok(Json(serde_json::json!({
            "clip_id": clip_id,
            "status": "missing",
            "base_url": base_url(orchestrator.cached_preview_base(clip_id).await),
        })));
    }
    let tracker = Arc::new(TaskProgressTracker::new(
        state.clone(),
        clip_id.to_string(),
        true,
    ));
    let _hb = tracker.clone().spawn_heartbeat();
    tracker.emit(PreviewStage::Prepare, 0.0);
    let tracker_cb = tracker.clone();
    let on_progress = move |stage: PreviewStage, frac: f64| {
        tracker_cb.emit(stage, frac);
    };
    let span = tracing::info_span!(target: "clipforge::perf", "preview_render_req", %request_id, %clip_id);
    let render_res = orchestrator
        .process_preview_render_with_progress(clip_id, payload.range_s, with_captions, Some(&on_progress))
        .instrument(span)
        .await;
    drop(_hb);
    tracker.finish(&render_res);
    tracing::info!(
        target: "clipforge::perf",
        operation = "motion_preview_http",
        %request_id,
        %clip_id,
        total_ms = started.elapsed().as_millis() as u64,
        success = render_res.is_ok(),
        "[PERF]"
    );
    match render_res
    {
        Ok(preview_path) => Ok(Json(serde_json::json!({
            "clip_id": clip_id,
            "preview_path": preview_path.to_string_lossy().to_string(),
            "preview_url": format!("/media/previews/{}_preview.mp4", clip_id),
            "preview_version": preview_version(),
            "base_url": base_url(orchestrator.cached_preview_base(clip_id).await),
            "with_captions": with_captions,
            "status": "ready"
        }))),
        Err(CoreError::Cancelled(msg)) => Ok(Json(serde_json::json!({
            "clip_id": clip_id,
            "status": "cancelled",
            "message": msg,
            "base_url": base_url(orchestrator.cached_preview_base(clip_id).await),
        }))),
        Err(e) => Err(ApiError(e)),
    }
}

async fn cancel_preview_render_handler(
    Path(clip_id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    let epoch = cancel_preview_render(clip_id);
    Ok(Json(serde_json::json!({
        "clip_id": clip_id,
        "status": "cancelled",
        "epoch": epoch,
    })))
}

async fn get_task_progress_handler(
    State(state): State<Arc<AppState>>,
    Path(task_id): Path<String>,
) -> Json<serde_json::Value> {
    let entry = state
        .motion_progress
        .lock()
        .ok()
        .and_then(|m| m.get(&task_id).cloned());
    Json(entry.unwrap_or_else(|| {
        serde_json::json!({
            "task_id": task_id,
            "stage": "idle",
            "percent": 0.0,
            "done": false,
        })
    }))
}

async fn cancel_task_handler(
    State(state): State<Arc<AppState>>,
    Path(task_id): Path<String>,
) -> Json<serde_json::Value> {
    let cancelled_tid = state.task_registry.cancel(&task_id);
    Json(serde_json::json!({
        "task_id": cancelled_tid.as_deref().unwrap_or(&task_id),
        "found": cancelled_tid.is_some(),
        "status": "cancelled",
    }))
}

async fn cancel_motion_plan_handler(
    State(state): State<Arc<AppState>>,
    Path(clip_id): Path<Uuid>,
) -> Json<serde_json::Value> {
    let alias = format!("motion:{clip_id}");
    let cancelled_tid = state.task_registry.cancel(&alias);
    let epoch = cancel_preview_render(clip_id);
    Json(serde_json::json!({
        "clip_id": clip_id,
        "task_id": cancelled_tid,
        "epoch": epoch,
        "status": "cancelled",
    }))
}

/// Teks motion klip & posisi efektifnya untuk lapisan drag/resize editor.
async fn text_layout_handler(
    State(state): State<Arc<AppState>>,
    Path(clip_id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    let orchestrator = PipelineOrchestrator::new(state.pool.clone(), state.config.clone());
    Ok(Json(orchestrator.clip_text_layout(clip_id).await.map_err(ApiError)?))
}

#[derive(Deserialize, Default)]
pub struct RenderRequest {
    /// "motion" (default) atau "plain".
    pub variant: Option<String>,
}

fn render_progress_key(clip_id: Uuid, variant: RenderVariant) -> String {
    format!("render:{}:{}", variant.as_str(), clip_id)
}

/// Pelacak lifecycle progres terpadu untuk preview bake dan export final (§14):
/// menghitung `elapsed_ms`, `eta_s`, `stage_percent`, `queue_position`, `wait_reason`,
/// serta heartbeat berkala untuk mendeteksi status `stalled` nyata.
struct TaskProgressTracker {
    state: Arc<AppState>,
    key: String,
    task_id: String,
    is_preview: bool,
    started: std::time::Instant,
    inner: std::sync::Mutex<TrackerSnapshot>,
}

struct TrackerSnapshot {
    last_pct: f64,
    last_stage: String,
    last_phase: String,
    last_detail: String,
    last_advance: std::time::Instant,
    finished: bool,
}

struct HeartbeatGuard(tokio::task::JoinHandle<()>);
impl Drop for HeartbeatGuard {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl TaskProgressTracker {
    fn new(state: Arc<AppState>, key: String, is_preview: bool) -> Self {
        let now = std::time::Instant::now();
        Self {
            state,
            key,
            task_id: Uuid::new_v4().to_string(),
            is_preview,
            started: now,
            inner: std::sync::Mutex::new(TrackerSnapshot {
                last_pct: 0.0,
                last_stage: "prepare".into(),
                last_phase: "preparing".into(),
                last_detail: "Menyiapkan…".into(),
                last_advance: now,
                finished: false,
            }),
        }
    }

    fn compute_eta_s(elapsed_ms: u64, pct: f64) -> Option<u64> {
        if !(5.0..99.9).contains(&pct) || elapsed_ms < 1000 {
            return None;
        }
        let elapsed_s = elapsed_ms as f64 / 1000.0;
        let rem = (elapsed_s * (100.0 - pct) / pct).round();
        (rem.is_finite() && rem >= 0.0).then_some(rem as u64)
    }

    fn emit(&self, stage: PreviewStage, frac: f64) {
        let (stage_str, phase, pct, stage_pct, detail, queue_pos, wait_reason): (
            &str,
            &str,
            f64,
            f64,
            String,
            Option<usize>,
            Option<&str>,
        ) = match stage {
            PreviewStage::WaitingForResource(q) => (
                "waiting",
                "waiting_for_resource",
                1.0,
                0.0,
                format!("Menunggu antrean resource (#{q})…"),
                Some(q),
                Some("Menunggu slot encoder FFmpeg atau lock klip"),
            ),
            PreviewStage::Prepare => (
                "prepare",
                "preparing",
                5.0,
                0.0,
                "Menyiapkan render…".into(),
                None,
                None,
            ),
            PreviewStage::Render => {
                let p = 10.0 + 70.0 * frac;
                let sp = (frac * 100.0).clamp(0.0, 100.0);
                let live_q = clipforge_media::interactive_queue_depth();
                (
                    "render",
                    "rendering",
                    p,
                    sp,
                    format!("Render FFmpeg {:.0}% (total {:.0}%)", sp, p),
                    (live_q > 0 && frac <= 0.0).then_some(live_q),
                    (live_q > 0 && frac <= 0.0).then_some("Menunggu slot FFmpeg"),
                )
            }
            PreviewStage::Behind => {
                let p = 80.0 + 18.0 * frac;
                let sp = (frac * 100.0).clamp(0.0, 100.0);
                (
                    "render",
                    "compositing",
                    p,
                    sp,
                    format!("Person-matte {:.0}% (total {:.0}%)", sp, p),
                    None,
                    Some("person-matte"),
                )
            }
            PreviewStage::Finalizing => {
                let p = 98.0 + 2.0 * frac.clamp(0.0, 1.0);
                let sp = (frac * 100.0).clamp(0.0, 100.0);
                (
                    "finalizing",
                    "finalizing",
                    p,
                    sp,
                    "Memvalidasi & menyimpan output…".into(),
                    None,
                    None,
                )
            }
        };

        let now = std::time::Instant::now();
        let elapsed_ms = self.started.elapsed().as_millis() as u64;
        let eta_s = Self::compute_eta_s(elapsed_ms, pct);
        {
            if let Ok(mut g) = self.inner.lock() {
                if g.finished {
                    return;
                }
                if pct > g.last_pct + 0.1 || phase != g.last_phase {
                    g.last_advance = now;
                }
                g.last_pct = pct;
                g.last_stage = stage_str.to_string();
                g.last_phase = phase.to_string();
                g.last_detail = detail.clone();
            }
        }
        let hb_ms = chrono::Utc::now().timestamp_millis();
        self.state.set_motion_progress_entry(
            self.key.clone(),
            serde_json::json!({
                "task_id": self.task_id,
                "stage": if self.is_preview && stage_str == "prepare" { "render" } else { stage_str },
                "phase": phase,
                "percent": pct,
                "stage_percent": stage_pct,
                "detail": detail,
                "elapsed_ms": elapsed_ms,
                "eta_s": eta_s,
                "heartbeat_at_ms": hb_ms,
                "stalled": false,
                "queue_position": queue_pos,
                "wait_reason": wait_reason,
                "done": false,
            }),
        );
    }

    fn spawn_heartbeat(self: Arc<Self>) -> HeartbeatGuard {
        let handle = tokio::spawn(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(3));
            tick.tick().await;
            loop {
                tick.tick().await;
                let snap = {
                    let Ok(g) = self.inner.lock() else { break };
                    if g.finished {
                        break;
                    }
                    let stalled = g.last_advance.elapsed() >= std::time::Duration::from_secs(15);
                    (
                        g.last_pct,
                        g.last_stage.clone(),
                        g.last_phase.clone(),
                        g.last_detail.clone(),
                        stalled,
                    )
                };
                let (pct, stage_str, phase, detail, stalled) = snap;
                let elapsed_ms = self.started.elapsed().as_millis() as u64;
                let eta_s = Self::compute_eta_s(elapsed_ms, pct);
                let hb_ms = chrono::Utc::now().timestamp_millis();
                self.state.set_motion_progress_entry(
                    self.key.clone(),
                    serde_json::json!({
                        "task_id": self.task_id,
                        "stage": stage_str,
                        "phase": if stalled { "stalled" } else { phase.as_str() },
                        "percent": pct,
                        "detail": detail,
                        "elapsed_ms": elapsed_ms,
                        "eta_s": eta_s,
                        "heartbeat_at_ms": hb_ms,
                        "stalled": stalled,
                        "wait_reason": stalled.then_some("Proses berjalan lambat / menunggu respons FFmpeg"),
                        "done": false,
                    }),
                );
            }
        });
        HeartbeatGuard(handle)
    }

    fn finish<T>(&self, res: &Result<T, CoreError>) {
        let last_pct = {
            let Ok(mut g) = self.inner.lock() else { return };
            g.finished = true;
            g.last_pct
        };
        let elapsed_ms = self.started.elapsed().as_millis() as u64;
        let hb_ms = chrono::Utc::now().timestamp_millis();
        let mut payload = Self::build_finish_payload(res, last_pct, elapsed_ms, hb_ms);
        if let Some(obj) = payload.as_object_mut() {
            obj.insert("task_id".into(), serde_json::Value::from(self.task_id.clone()));
        }
        self.state.set_motion_progress_entry(self.key.clone(), payload);
    }

    fn build_finish_payload<T>(
        res: &Result<T, CoreError>,
        last_pct: f64,
        elapsed_ms: u64,
        hb_ms: i64,
    ) -> serde_json::Value {
        match res {
            Ok(_) => serde_json::json!({
                "stage": "done",
                "phase": "completed",
                "percent": 100.0,
                "stage_percent": 100.0,
                "detail": "Selesai",
                "elapsed_ms": elapsed_ms,
                "eta_s": 0,
                "heartbeat_at_ms": hb_ms,
                "stalled": false,
                "done": true,
            }),
            Err(CoreError::Cancelled(msg)) => serde_json::json!({
                "stage": "cancelled",
                "phase": "cancelled",
                "percent": last_pct,
                "detail": msg,
                "elapsed_ms": elapsed_ms,
                "heartbeat_at_ms": hb_ms,
                "stalled": false,
                "done": true,
            }),
            Err(e) => {
                let msg = e.to_string();
                serde_json::json!({
                    "stage": "error",
                    "phase": "failed",
                    "percent": last_pct,
                    "detail": msg,
                    "error": msg,
                    "elapsed_ms": elapsed_ms,
                    "heartbeat_at_ms": hb_ms,
                    "stalled": false,
                    "done": true,
                })
            }
        }
    }
}

async fn render_file_name(state: &AppState, clip_id: Uuid, variant: RenderVariant) -> Result<String, ApiError> {
    let clip_row = sqlx::query("SELECT title, edit_spec FROM clips WHERE id = $1")
        .bind(clip_id)
        .fetch_optional(&state.pool)
        .await
        .map_err(|e| CoreError::ExternalService(e.to_string()))?;

    let raw_title = clip_row
        .as_ref()
        .and_then(|r| {
            r.get::<Option<String>, _>("title").or_else(|| {
                r.get::<Option<serde_json::Value>, _>("edit_spec")
                    .and_then(|spec| spec.get("hook_headline").and_then(|h| h.as_str().map(|s| s.to_string())))
            })
        })
        .unwrap_or_else(|| format!("clip_{}", &clip_id.to_string()[..8]));

    let safe_title: String = raw_title
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    let suffix = match variant {
        RenderVariant::Motion => "motion",
        RenderVariant::Plain => "biasa",
    };
    Ok(format!("{}_{}.mp4", safe_title, suffix))
}

async fn render_clip_handler(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Path(clip_id): Path<Uuid>,
    body: Option<Json<RenderRequest>>,
) -> Result<impl IntoResponse, ApiError> {
    let request_id = headers
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| Uuid::parse_str(s.trim()).ok())
        .unwrap_or_else(Uuid::new_v4);
    let session_id = headers
        .get("x-session-id")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let started = std::time::Instant::now();
    let variant = RenderVariant::parse(body.and_then(|b| b.0.variant).as_deref().unwrap_or("motion"));
    info!(
        "Starting direct {} render for clip {} (request_id={}, session_id={})",
        variant.as_str(),
        clip_id,
        request_id,
        session_id
    );
    let key = render_progress_key(clip_id, variant);
    let tracker = Arc::new(TaskProgressTracker::new(state.clone(), key, false));
    let _hb = tracker.clone().spawn_heartbeat();
    tracker.emit(PreviewStage::Prepare, 0.0);
    let tracker_cb = tracker.clone();
    let on_progress = move |stage: PreviewStage, frac: f64| {
        tracker_cb.emit(stage, frac);
    };
    let orchestrator = PipelineOrchestrator::new(state.pool.clone(), state.config.clone());
    let span = tracing::info_span!(
        target: "clipforge::perf",
        "export_render_req",
        %request_id,
        session_id = %session_id,
        %clip_id,
        variant = variant.as_str()
    );
    let result = orchestrator
        .process_render_variant(clip_id, variant, Some(&on_progress))
        .instrument(span)
        .await;
    drop(_hb);
    tracing::info!(
        target: "clipforge::perf",
        operation = "final_export_http",
        %request_id,
        session_id = %session_id,
        %clip_id,
        variant = variant.as_str(),
        total_ms = started.elapsed().as_millis() as u64,
        success = result.is_ok(),
        "[PERF]"
    );
    tracker.finish(&result);
    let output_clip_path = result.map_err(ApiError)?;
    // Path absolut agar klien desktop (cwd ≠ daemon) bisa salin lokal tanpa gagal.
    let render_path_abs = tokio::fs::canonicalize(&output_clip_path)
        .await
        .unwrap_or_else(|_| {
            if output_clip_path.is_absolute() {
                output_clip_path.clone()
            } else {
                std::env::current_dir()
                    .map(|cwd| cwd.join(&output_clip_path))
                    .unwrap_or_else(|_| output_clip_path.clone())
            }
        });

    let file_name = render_file_name(&state, clip_id, variant).await?;

    Ok(Json(serde_json::json!({
        "clip_id": clip_id,
        "status": "rendered",
        "variant": variant.as_str(),
        "render_path": render_path_abs.to_string_lossy().to_string(),
        "download_url": format!("/media/renders/{}", variant.file_name(clip_id)),
        "api_download_url": format!("/api/v1/clips/{}/download?variant={}", clip_id, variant.as_str()),
        "file_name": file_name,
    })))
}

async fn cancel_export_render_handler(
    Path(clip_id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    let epoch = cancel_export_render(clip_id);
    Ok(Json(serde_json::json!({
        "clip_id": clip_id,
        "status": "cancelled",
        "epoch": epoch,
    })))
}

async fn render_progress_handler(
    State(state): State<Arc<AppState>>,
    Path(clip_id): Path<Uuid>,
    Query(q): Query<RenderRequest>,
) -> Json<serde_json::Value> {
    let variant = RenderVariant::parse(q.variant.as_deref().unwrap_or("motion"));
    let entry = state
        .motion_progress
        .lock()
        .ok()
        .and_then(|m| m.get(&render_progress_key(clip_id, variant)).cloned());
    Json(entry.unwrap_or_else(|| serde_json::json!({ "stage": "idle", "percent": 0.0, "done": false })))
}

async fn download_clip_handler(
    State(state): State<Arc<AppState>>,
    Path(clip_id): Path<Uuid>,
    Query(q): Query<RenderRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let variant = RenderVariant::parse(q.variant.as_deref().unwrap_or("motion"));
    let renders_dir = state.config.work_dir.join("renders");
    let clip_mp4 = renders_dir.join(variant.file_name(clip_id));

    let file_path = if clip_mp4.exists() {
        clip_mp4
    } else {
        let orchestrator = PipelineOrchestrator::new(state.pool.clone(), state.config.clone());
        orchestrator
            .process_render_variant(clip_id, variant, None)
            .await
            .map_err(ApiError)?
    };

    let file_name = render_file_name(&state, clip_id, variant).await?;

    // Stream file langsung dari disk agar export besar tidak memakan ratusan MB RAM.
    let meta = tokio::fs::metadata(&file_path)
        .await
        .map_err(|e| CoreError::ExternalService(format!("Failed to stat rendered clip: {}", e)))?;
    let file = tokio::fs::File::open(&file_path)
        .await
        .map_err(|e| CoreError::ExternalService(format!("Failed to open rendered clip: {}", e)))?;
    let stream = tokio_util::io::ReaderStream::new(file);
    let body = axum::body::Body::from_stream(stream);
    let content_disposition = format!("attachment; filename=\"{}\"", file_name);

    Response::builder()
        .status(StatusCode::OK)
        .header(axum::http::header::CONTENT_TYPE, "video/mp4")
        .header(axum::http::header::CONTENT_DISPOSITION, content_disposition)
        .header(axum::http::header::CONTENT_LENGTH, meta.len())
        .body(body)
        .map_err(|e| CoreError::ExternalService(format!("Failed to build download response: {}", e)).into())
}

#[derive(Deserialize)]
pub struct PresetQueryParams {
    pub kind: Option<String>,
}

async fn get_style_presets_handler(
    State(state): State<Arc<AppState>>,
    Query(params): Query<PresetQueryParams>,
) -> Result<impl IntoResponse, ApiError> {
    let kind = params.kind.as_deref().unwrap_or("caption");

    let rows = sqlx::query(
        "SELECT id, kind, name, spec, builtin FROM style_presets WHERE kind = $1 ORDER BY name ASC"
    )
    .bind(kind)
    .fetch_all(&state.pool)
    .await
    .unwrap_or_default();

    if !rows.is_empty() {
        let items: Vec<serde_json::Value> = rows
            .into_iter()
            .map(|r| {
                let id: Uuid = r.get("id");
                let k: String = r.get("kind");
                let n: String = r.get("name");
                let s: serde_json::Value = r.get("spec");
                let b: bool = r.get("builtin");
                serde_json::json!({
                    "id": id,
                    "kind": k,
                    "name": n,
                    "spec": s,
                    "builtin": b,
                })
            })
            .collect();
        return Ok(Json(serde_json::to_value(items).unwrap_or_default()));
    }

    let names = vec!["futuristic", "bold_bounce", "classic_clean", "highlight_box", "minimal_sub"];
    let items: Vec<serde_json::Value> = names
        .into_iter()
        .map(|name| {
            let spec = get_builtin_preset(name);
            serde_json::json!({
                "id": Uuid::nil(),
                "kind": "caption",
                "name": name,
                "spec": spec,
                "builtin": true,
            })
        })
        .collect();

    Ok(Json(serde_json::to_value(items).unwrap_or_default()))
}

async fn get_clip_thumbnail_handler(
    State(state): State<Arc<AppState>>,
    Path(clip_id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    let thumbs_dir = state.config.work_dir.join("thumbnails");
    tokio::fs::create_dir_all(&thumbs_dir).await.ok();

    let clip_row = sqlx::query("SELECT source_id, start_s::float8 as start_s FROM clips WHERE id = $1")
        .bind(clip_id)
        .fetch_optional(&state.pool)
        .await
        .map_err(|e| CoreError::ExternalService(format!("Failed to query clip: {}", e)))?;

    let Some(clip) = clip_row else {
        return Err(CoreError::NotFound(format!("Clip not found: {}", clip_id)).into());
    };

    let source_id: Uuid = clip.get("source_id");
    let start_s: f64 = clip.get("start_s");
    // Include quantized start_ms so trimming the clip IN point invalidates stale thumbnails cleanly (§7.3).
    let start_ms = (start_s * 1000.0).round() as i64;
    let thumb_path = thumbs_dir.join(format!("{}_{}.jpg", clip_id, start_ms));

    if thumb_path.exists() {
        if let Ok(bytes) = tokio::fs::read(&thumb_path).await {
            return Ok(([(axum::http::header::CONTENT_TYPE, "image/jpeg")], bytes));
        }
    }

    let proxy_path = state.config.work_dir.join("proxies").join(format!("{}_preview.mp4", source_id));
    let video_input = if proxy_path.exists() {
        proxy_path
    } else {
        let src_row = sqlx::query("SELECT path, proxy_video_path FROM sources WHERE id = $1")
            .bind(source_id)
            .fetch_optional(&state.pool)
            .await
            .map_err(|e| CoreError::ExternalService(format!("Failed to query source: {}", e)))?;
        let Some(s) = src_row else {
            return Err(CoreError::NotFound(format!("Source not found: {}", source_id)).into());
        };
        let p: String = s.get("path");
        resolve_media_path(&state.config.work_dir, &p)
    };

    if !video_input.exists() {
        return Err(CoreError::NotFound(format!("Video file not found: {:?}", video_input)).into());
    }

    FfmpegMedia::extract_thumbnail(&video_input, start_s + 0.5, &thumb_path)
        .await
        .map_err(ApiError)?;

    // Prune older stale start_s thumbnails for this clip id cleanly.
    let prefix = format!("{}_", clip_id);
    if let Ok(mut rd) = tokio::fs::read_dir(&thumbs_dir).await {
        while let Ok(Some(entry)) = rd.next_entry().await {
            let p = entry.path();
            if p != thumb_path
                && let Some(name) = p.file_name().and_then(|n| n.to_str())
                && (name == format!("{clip_id}.jpg") || name.starts_with(&prefix))
            {
                let _ = tokio::fs::remove_file(&p).await;
            }
        }
    }

    let bytes = tokio::fs::read(&thumb_path)
        .await
        .map_err(|e| CoreError::ExternalService(format!("Failed to read thumbnail: {}", e)))?;

    Ok(([(axum::http::header::CONTENT_TYPE, "image/jpeg")], bytes))
}

async fn get_clip_filmstrip_handler(
    State(state): State<Arc<AppState>>,
    Path(clip_id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    let previews_dir = state.config.work_dir.join("previews");
    tokio::fs::create_dir_all(&previews_dir).await.ok();

    let clip_row = sqlx::query(
        "SELECT source_id, start_s::float8 as start_s, end_s::float8 as end_s FROM clips WHERE id = $1",
    )
    .bind(clip_id)
    .fetch_optional(&state.pool)
    .await
    .map_err(|e| CoreError::ExternalService(format!("Failed to query clip: {}", e)))?;

    let Some(clip) = clip_row else {
        return Err(CoreError::NotFound(format!("Clip not found: {}", clip_id)).into());
    };

    let source_id: Uuid = clip.get("source_id");
    let start_s: f64 = clip.get("start_s");
    let end_s: f64 = clip.get("end_s");
    // Pad ±10s around [start_s, end_s] so trimming outward reveals frames immediately.
    let pad_start_s = (start_s - 10.0).max(0.0);
    let pad_dur_s = ((end_s + 10.0) - pad_start_s).max(2.0);
    let q_start = (start_s * 1000.0).round() as i64;
    let q_end = (end_s * 1000.0).round() as i64;

    let strip_name = format!("{}_{}_{}_strip.jpg", clip_id, q_start, q_end);
    let meta_name = format!("{}_{}_{}_strip.json", clip_id, q_start, q_end);
    let strip_path = previews_dir.join(&strip_name);
    let meta_path = previews_dir.join(&meta_name);

    if strip_path.exists() && meta_path.exists() {
        if let Ok(raw) = tokio::fs::read_to_string(&meta_path).await
            && let Ok(meta) = serde_json::from_str::<clipforge_media::FilmstripMeta>(&raw)
        {
            return Ok(Json(serde_json::json!({
                "url": format!("/media/previews/{}", strip_name),
                "origin_ms": meta.origin_ms,
                "interval_ms": meta.interval_ms,
                "frame_w": meta.frame_w,
                "frame_h": meta.frame_h,
                "cols": meta.cols,
                "count": meta.count,
            })));
        }
    }

    let proxy_path = state
        .config
        .work_dir
        .join("proxies")
        .join(format!("{}_preview.mp4", source_id));
    let video_input = if proxy_path.exists() {
        proxy_path
    } else {
        let src_row = sqlx::query("SELECT path, proxy_video_path FROM sources WHERE id = $1")
            .bind(source_id)
            .fetch_optional(&state.pool)
            .await
            .map_err(|e| CoreError::ExternalService(format!("Failed to query source: {}", e)))?;
        let Some(s) = src_row else {
            return Err(CoreError::NotFound(format!("Source not found: {}", source_id)).into());
        };
        let proxy_col: Option<String> = s.try_get("proxy_video_path").ok().flatten();
        if let Some(pp) = proxy_col.filter(|v| !v.is_empty()) {
            let resolved = resolve_media_path(&state.config.work_dir, &pp);
            if resolved.exists() {
                resolved
            } else {
                let p: String = s.get("path");
                resolve_media_path(&state.config.work_dir, &p)
            }
        } else {
            let p: String = s.get("path");
            resolve_media_path(&state.config.work_dir, &p)
        }
    };

    if !video_input.exists() {
        return Err(CoreError::NotFound(format!(
            "Video file not found: {:?}",
            video_input
        ))
        .into());
    }

    let meta = FfmpegMedia::generate_filmstrip_sprite(
        &video_input,
        &strip_path,
        pad_start_s,
        pad_dur_s,
    )
    .await
    .map_err(ApiError)?;

    if let Ok(json_str) = serde_json::to_string(&meta) {
        let _ = tokio::fs::write(&meta_path, json_str).await;
    }

    Ok(Json(serde_json::json!({
        "url": format!("/media/previews/{}", strip_name),
        "origin_ms": meta.origin_ms,
        "interval_ms": meta.interval_ms,
        "frame_w": meta.frame_w,
        "frame_h": meta.frame_h,
        "cols": meta.cols,
        "count": meta.count,
    })))
}

async fn get_source_thumbnail_handler(
    State(state): State<Arc<AppState>>,
    Path(source_id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    let thumbs_dir = state.config.work_dir.join("thumbnails");
    tokio::fs::create_dir_all(&thumbs_dir).await.ok();
    let thumb_path = thumbs_dir.join(format!("source_{}.jpg", source_id));

    if thumb_path.exists() {
        let read_res = tokio::fs::read(&thumb_path).await;
        if let Ok(bytes) = read_res {
            return Ok(([(axum::http::header::CONTENT_TYPE, "image/jpeg")], bytes));
        }
    }

    let src_row = sqlx::query("SELECT path, proxy_video_path FROM sources WHERE id = $1")
        .bind(source_id)
        .fetch_optional(&state.pool)
        .await
        .map_err(|e| CoreError::ExternalService(format!("Failed to query source: {}", e)))?;

    let Some(s) = src_row else {
        return Err(CoreError::NotFound(format!("Source not found: {}", source_id)).into());
    };

    let proxy_path = state.config.work_dir.join("proxies").join(format!("{}_preview.mp4", source_id));
    let video_input = if proxy_path.exists() {
        proxy_path
    } else {
        let p: String = s.get("path");
        resolve_media_path(&state.config.work_dir, &p)
    };

    if !video_input.exists() {
        return Err(CoreError::NotFound(format!("Video file not found: {:?}", video_input)).into());
    }

    FfmpegMedia::extract_thumbnail(&video_input, 2.0, &thumb_path)
        .await
        .map_err(ApiError)?;

    let bytes = tokio::fs::read(&thumb_path)
        .await
        .map_err(|e| CoreError::ExternalService(format!("Failed to read thumbnail: {}", e)))?;

    Ok(([(axum::http::header::CONTENT_TYPE, "image/jpeg")], bytes))
}

#[cfg(test)]
mod phase7_tests {
    use super::AppState;
    use std::collections::HashMap;

    #[test]
    fn motion_progress_map_prunes_stale_done_and_caps_size() {
        let mut map = HashMap::new();
        let now = 10_000_000i64;
        // Stale done entries (age > 30s in test override) + 1 active entry.
        AppState::insert_bounded_progress(
            &mut map,
            "old_done".into(),
            serde_json::json!({"stage": "done", "done": true, "updated_at_ms": now - 100_000}),
            now - 100_000,
            2,
            30_000,
        );
        AppState::insert_bounded_progress(
            &mut map,
            "active".into(),
            serde_json::json!({"stage": "render", "done": false, "updated_at_ms": now - 50_000}),
            now,
            2,
            30_000,
        );
        AppState::insert_bounded_progress(
            &mut map,
            "newest".into(),
            serde_json::json!({"stage": "done", "done": true, "updated_at_ms": now}),
            now,
            2,
            30_000,
        );
        assert!(map.len() <= 2);
        assert!(map.contains_key("active"));
        assert!(map.contains_key("newest"));
        assert!(!map.contains_key("old_done"));
    }

    #[test]
    fn task_progress_tracker_distinguishes_completed_cancelled_and_failed_states_and_eta() {
        assert_eq!(super::TaskProgressTracker::compute_eta_s(10_000, 50.0), Some(10));
        assert_eq!(super::TaskProgressTracker::compute_eta_s(500, 50.0), None);
        assert_eq!(super::TaskProgressTracker::compute_eta_s(10_000, 2.0), None);

        let ok_res: Result<(), clipforge_core::CoreError> = Ok(());
        let ok_json = super::TaskProgressTracker::build_finish_payload(&ok_res, 88.0, 5000, 123);
        assert_eq!(ok_json["stage"], "done");
        assert_eq!(ok_json["phase"], "completed");
        assert_eq!(ok_json["eta_s"], 0);

        let cancel_res: Result<(), clipforge_core::CoreError> =
            Err(clipforge_core::CoreError::Cancelled("user cancelled".into()));
        let cancel_json = super::TaskProgressTracker::build_finish_payload(&cancel_res, 42.0, 2000, 123);
        assert_eq!(cancel_json["stage"], "cancelled");
        assert_eq!(cancel_json["phase"], "cancelled");
        assert_eq!(cancel_json["percent"], 42.0);

        let err_res: Result<(), clipforge_core::CoreError> =
            Err(clipforge_core::CoreError::ExternalService("nvenc boom".into()));
        let err_json = super::TaskProgressTracker::build_finish_payload(&err_res, 61.0, 3000, 123);
        assert_eq!(err_json["stage"], "error");
        assert_eq!(err_json["phase"], "failed");
        assert_eq!(err_json["percent"], 61.0);
    }

    #[tokio::test]
    async fn cancelled_terminal_state_ignores_stale_events_for_same_task_but_allows_new_task() {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy("postgres://postgres:postgres@127.0.0.1:5432/clipforge_unused")
            .unwrap();
        let state = std::sync::Arc::new(AppState::new(pool, clipforge_core::AppConfig::default()));

        state.set_motion_progress_entry(
            "clip-1".into(),
            serde_json::json!({"task_id": "t1", "stage": "cancelled", "done": true}),
        );
        // Stale event from t1 must NOT overwrite cancelled.
        state.set_motion_progress_entry(
            "clip-1".into(),
            serde_json::json!({"task_id": "t1", "stage": "done", "percent": 100.0, "done": true}),
        );
        {
            let map = state.motion_progress.lock().unwrap();
            assert_eq!(map["clip-1"]["stage"], "cancelled");
        }

        // New run with new task_id t2 replaces cancelled cleanly.
        state.set_motion_progress_entry(
            "clip-1".into(),
            serde_json::json!({"task_id": "t2", "stage": "transcript", "done": false}),
        );
        {
            let map = state.motion_progress.lock().unwrap();
            assert_eq!(map["clip-1"]["stage"], "transcript");
            assert_eq!(map["clip-1"]["task_id"], "t2");
        }

        // Endpoint cancel motion plan membatalkan alias `motion:{clip_id}` dan hook-nya.
        let clip_id = uuid::Uuid::new_v4();
        let (tok, _guard) = state
            .task_registry
            .register("motion-task-1", Some(&format!("motion:{clip_id}")));
        let fut = tokio::spawn({
            let tok2 = tok.clone();
            async move {
                tok2.run_cancellable(tokio::time::sleep(std::time::Duration::from_secs(30)))
                    .await
            }
        });
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        let resp = super::cancel_motion_plan_handler(
            axum::extract::State(state.clone()),
            axum::extract::Path(clip_id),
        )
        .await;
        assert_eq!(resp.0["status"], "cancelled");
        assert_eq!(resp.0["task_id"], "motion-task-1");
        let res = fut.await.unwrap();
        assert!(matches!(res, Err(clipforge_core::CoreError::Cancelled(_))));
    }
}
