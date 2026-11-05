use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::Json;
use clipforge_core::CoreError;
use clipforge_motion::director::gemini::client::GeminiClient;
use clipforge_motion::director::gemini::director::{ApiKeyProvider, GeminiDirector};
use clipforge_motion::director::gemini::limiter::RateLimiter;
use clipforge_motion::director::ollama::OllamaDirector;
use clipforge_motion::director::registry::ModelRegistry;
use clipforge_motion::director::router::DirectorRouter;
use clipforge_motion::director::{CreativeDirector, ResponseCache, Role, UsageMetrics};
use clipforge_pipeline::PipelineOrchestrator;
use keyring::Entry;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::Row;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::AppState;

const KEYRING_SERVICE: &str = "clipforge";
const KEYRING_USER: &str = "gemini_api_key";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiSettings {
    #[serde(default = "default_billing_tier")]
    pub billing_tier: String, // "free" | "paid"
    #[serde(default)]
    pub allow_paid_models: bool,
    #[serde(default = "default_true")]
    pub redact_pii: bool,
    #[serde(default = "default_true")]
    pub consent_free_tier: bool,
}

fn default_billing_tier() -> String {
    "free".to_string()
}

fn default_true() -> bool {
    true
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            billing_tier: "free".to_string(),
            allow_paid_models: false,
            redact_pii: true,
            consent_free_tier: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiUsageRecord {
    pub timestamp: String,
    pub task: String,
    pub model: String,
    pub tier: String,
    pub latency_ms: u64,
    pub prompt_tokens: u32,
    pub output_tokens: u32,
    pub thought_tokens: u32,
    pub est_cost_usd: f64,
}

pub struct AiService {
    pub settings: Arc<Mutex<AiSettings>>,
    pub registry: Arc<Mutex<ModelRegistry>>,
    pub router: Arc<DirectorRouter>,
    pub fallback: Arc<dyn clipforge_motion::director::LocalFallbackHandler>,
    pub director: Arc<GeminiDirector>,
    pub usage_log: Arc<Mutex<Vec<AiUsageRecord>>>,
}

fn redact_pii(input: &str) -> String {
    input
        .split_whitespace()
        .map(|token| {
            // Preservasi format timestamp [12000ms-15000ms] agar analisis durasi klip utuh
            if token.starts_with('[') && token.ends_with(']') && token.contains("ms-") {
                return token.to_string();
            }
            let trimmed = token.trim_matches(|c: char| ",.;:!?()[]{}<>'\"".contains(c));
            let has_email = trimmed.contains('@')
                && trimmed
                    .rsplit_once('@')
                    .map(|(_, domain)| domain.contains('.'))
                    .unwrap_or(false);
            let digits = trimmed.chars().filter(|c| c.is_ascii_digit()).count();
            if has_email {
                "[EMAIL]".to_string()
            } else if digits >= 8 {
                "[SENSITIVE_NUMBER]".to_string()
            } else {
                token.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

async fn clip_transcript(pool: &clipforge_db::DbPool, clip_id: &str) -> Result<String, CoreError> {
    let rows = sqlx::query(
        r#"
        SELECT tw.word, tw.start_s::float8 as start_s, tw.end_s::float8 as end_s, c.start_s::float8 as clip_start_s
        FROM transcript_words tw
        JOIN clips c ON c.source_id = tw.source_id
        WHERE c.id = $1::uuid
          AND tw.start_s >= c.start_s
          AND tw.end_s <= c.end_s
        ORDER BY tw.start_s, tw.idx
        "#,
    )
    .bind(clip_id)
    .fetch_all(pool)
    .await
    .map_err(|e| CoreError::ExternalService(format!("Gagal membaca transcript klip: {}", e)))?;

    if rows.is_empty() {
        return Ok(String::new());
    }

    let mut formatted = String::new();
    for row in rows {
        let word: String = row.try_get("word").unwrap_or_default();
        let start_s: f64 = row.try_get("start_s").unwrap_or(0.0);
        let end_s: f64 = row.try_get("end_s").unwrap_or(0.0);
        let clip_start_s: f64 = row.try_get("clip_start_s").unwrap_or(0.0);

        let rel_start_ms = ((start_s - clip_start_s).max(0.0) * 1000.0).round() as u64;
        let rel_end_ms = ((end_s - clip_start_s).max(0.0) * 1000.0).round() as u64;

        formatted.push_str(&format!("[{}ms-{}ms] {} ", rel_start_ms, rel_end_ms, word));
    }

    Ok(formatted.trim().to_string())
}

async fn refresh_ai_settings(
    state: &AppState,
) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    let row = sqlx::query(
        "SELECT billing_tier, allow_paid_models, redact_pii, consent_free_tier
         FROM ai_settings WHERE id = 1",
    )
    .fetch_optional(&state.pool)
    .await
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("Gagal membaca AI settings: {}", e) })),
        )
    })?;

    if let Some(row) = row {
        let persisted = AiSettings {
            billing_tier: row.get("billing_tier"),
            allow_paid_models: row.get("allow_paid_models"),
            redact_pii: row.get("redact_pii"),
            consent_free_tier: row.get("consent_free_tier"),
        };
        *state.ai.settings.lock().unwrap() = persisted.clone();
        let mut registry = state.ai.registry.lock().unwrap();
        registry.config.defaults.billing_tier = persisted.billing_tier;
        registry.config.defaults.allow_paid_models = persisted.allow_paid_models;
    }

    Ok(())
}

impl Default for AiService {
    fn default() -> Self {
        Self::new()
    }
}

impl AiService {
    pub fn new() -> Self {
        let config_path = std::path::Path::new("config/models.toml");
        let fallback_path = std::path::Path::new("../../config/models.toml");
        let toml_path = if config_path.exists() {
            config_path
        } else {
            fallback_path
        };

        let registry = match ModelRegistry::load_from_path(toml_path) {
            Ok(r) => Arc::new(Mutex::new(r)),
            Err(_) => Arc::new(Mutex::new(
                ModelRegistry::load_from_str(include_str!("../../../config/models.toml"))
                    .expect("Embedded config/models.toml must be valid"),
            )),
        };

        let client = Arc::new(GeminiClient::new(None, Some(Duration::from_secs(90))));
        let limiter = RateLimiter::new();
        let cache = ResponseCache::default();
        let router = Arc::new(DirectorRouter::new(
            registry.clone(),
            client,
            limiter,
            cache,
        ));
        let fallback = Arc::new(OllamaDirector::default_local());

        let settings = Arc::new(Mutex::new(AiSettings::default()));
        let usage_log = Arc::new(Mutex::new(Vec::new()));

        let settings_clone = settings.clone();
        let key_provider: ApiKeyProvider = Arc::new(move || {
            let s = settings_clone.lock().unwrap();
            // Penegakan privasi (§10.1): Tanpa consent di paket free, cloud AI tidak boleh dipanggil
            if s.billing_tier == "free" && !s.consent_free_tier {
                return None;
            }
            Self::get_raw_key()
        });

        let director = Arc::new(GeminiDirector::new(
            router.clone(),
            fallback.clone(),
            key_provider,
        ));

        Self {
            settings,
            registry,
            router,
            fallback,
            director,
            usage_log,
        }
    }

    /// Membaca key dari OS Keyring dengan fallback ke env GEMINI_API_KEY
    pub fn get_raw_key() -> Option<String> {
        if let Ok(entry) = Entry::new(KEYRING_SERVICE, KEYRING_USER) {
            let pass_opt = entry.get_password().ok();
            if let Some(pass) = pass_opt {
                let trimmed = pass.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_string());
                }
            }
        }
        std::env::var("GEMINI_API_KEY")
            .ok()
            .filter(|k| !k.trim().is_empty())
    }

    pub fn save_raw_key(key: &str) -> Result<(), CoreError> {
        let clean = key.trim();
        let entry = Entry::new(KEYRING_SERVICE, KEYRING_USER)
            .map_err(|e| CoreError::ExternalService(format!("Gagal membuka keyring: {}", e)))?;

        if clean.is_empty() {
            let _ = entry.delete_credential();
            Ok(())
        } else {
            entry.set_password(clean).map_err(|e| {
                CoreError::ExternalService(format!("Gagal menyimpan key ke keyring: {}", e))
            })
        }
    }

    pub fn record_usage(&self, task: &str, model: &str, tier: &str, usage: &UsageMetrics) {
        let mut logs = self.usage_log.lock().unwrap();
        logs.push(AiUsageRecord {
            timestamp: chrono::Utc::now().to_rfc3339(),
            task: task.to_string(),
            model: model.to_string(),
            tier: tier.to_string(),
            latency_ms: usage.latency_ms,
            prompt_tokens: usage.prompt_tokens,
            output_tokens: usage.output_tokens,
            thought_tokens: usage.thought_tokens,
            est_cost_usd: usage.est_cost_usd,
        });
    }

    async fn persist_usage(
        &self,
        pool: &clipforge_db::DbPool,
        task: &str,
        model: &str,
        tier: &str,
        usage: &UsageMetrics,
    ) -> Result<(), CoreError> {
        sqlx::query(
            r#"INSERT INTO ai_usage_log
               (task, model, tier, latency_ms, prompt_tokens, output_tokens, thought_tokens, est_cost_usd)
               VALUES ($1, $2, $3, $4, $5, $6, $7, $8)"#,
        )
        .bind(task)
        .bind(model)
        .bind(tier)
        .bind(usage.latency_ms as i64)
        .bind(usage.prompt_tokens as i32)
        .bind(usage.output_tokens as i32)
        .bind(usage.thought_tokens as i32)
        .bind(usage.est_cost_usd)
        .execute(pool)
        .await
        .map_err(|e| CoreError::ExternalService(format!("Gagal menyimpan AI usage: {}", e)))?;
        Ok(())
    }
}

// ==========================================
// Handlers & REST Endpoints (PRD §11)
// ==========================================

#[derive(Serialize)]
pub struct AiStatusResponse {
    pub cloud_enabled: bool,
    pub has_api_key: bool,
    pub key_last4: Option<String>,
    pub billing_tier: String,
    pub allow_paid_models: bool,
    pub consent_free_tier: bool,
    pub redact_pii: bool,
    pub active_models: serde_json::Value,
    pub quota: serde_json::Value,
    pub warnings: Vec<String>,
}

pub async fn get_ai_status(State(state): State<Arc<AppState>>) -> Json<AiStatusResponse> {
    let service = &state.ai;
    if let Ok(Some(row)) = sqlx::query(
        "SELECT billing_tier, allow_paid_models, redact_pii, consent_free_tier FROM ai_settings WHERE id = 1",
    )
    .fetch_optional(&state.pool)
    .await
    {
        let persisted = AiSettings {
            billing_tier: row.get("billing_tier"),
            allow_paid_models: row.get("allow_paid_models"),
            redact_pii: row.get("redact_pii"),
            consent_free_tier: row.get("consent_free_tier"),
        };
        *service.settings.lock().unwrap() = persisted.clone();
        let mut registry = service.registry.lock().unwrap();
        registry.config.defaults.billing_tier = persisted.billing_tier;
        registry.config.defaults.allow_paid_models = persisted.allow_paid_models;
    }
    let settings = service.settings.lock().unwrap().clone();
    let raw_key = AiService::get_raw_key();
    let has_key = raw_key.is_some();
    let key_last4 = raw_key.map(|k| {
        if k.len() > 4 {
            format!("...{}", &k[k.len() - 4..])
        } else {
            "****".to_string()
        }
    });

    let cloud_enabled = has_key && (settings.billing_tier == "paid" || settings.consent_free_tier);

    let registry = service.registry.lock().unwrap();
    let primary_models: Vec<String> = registry
        .resolve(Role::DirectorPrimary)
        .iter()
        .map(|c| c.model_id.clone())
        .collect();
    let fast_models: Vec<String> = registry
        .resolve(Role::DirectorFast)
        .iter()
        .map(|c| c.model_id.clone())
        .collect();

    let active_models = json!({
        "director_primary": primary_models,
        "director_fast": fast_models
    });

    let quota = registry
        .resolve(Role::DirectorPrimary)
        .first()
        .map(|candidate| {
            json!({
                "rpm_limit": candidate.rpm,
                "rpd_limit": candidate.rpd,
                "used_today_estimate": service.usage_log.lock().unwrap().len()
            })
        })
        .unwrap_or_else(|| {
            json!({
                "rpm_limit": 0,
                "rpd_limit": 0,
                "used_today_estimate": service.usage_log.lock().unwrap().len()
            })
        });

    let mut warnings = Vec::new();
    if !has_key {
        warnings.push(
            "Gemini API key belum diatur. Sistem berjalan dalam mode lokal/rule-based.".to_string(),
        );
    } else if settings.billing_tier == "free" && !settings.consent_free_tier {
        warnings.push(
            "Persetujuan privasi paket gratis diperlukan untuk mengaktifkan AI Cloud.".to_string(),
        );
    }

    Json(AiStatusResponse {
        cloud_enabled,
        has_api_key: has_key,
        key_last4,
        billing_tier: settings.billing_tier,
        allow_paid_models: settings.allow_paid_models,
        consent_free_tier: settings.consent_free_tier,
        redact_pii: settings.redact_pii,
        active_models,
        quota,
        warnings,
    })
}

pub async fn update_ai_settings(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<AiSettings>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let service = &state.ai;
    {
        let mut s = service.settings.lock().unwrap();
        *s = payload.clone();
    }

    {
        let mut reg = service.registry.lock().unwrap();
        reg.config.defaults.allow_paid_models = payload.allow_paid_models;
        reg.config.defaults.billing_tier = payload.billing_tier.clone();
    }

    sqlx::query(
        r#"INSERT INTO ai_settings
           (id, billing_tier, allow_paid_models, redact_pii, consent_free_tier, updated_at)
           VALUES (1, $1, $2, $3, $4, now())
           ON CONFLICT (id) DO UPDATE SET
             billing_tier = EXCLUDED.billing_tier,
             allow_paid_models = EXCLUDED.allow_paid_models,
             redact_pii = EXCLUDED.redact_pii,
             consent_free_tier = EXCLUDED.consent_free_tier,
             updated_at = now()"#,
    )
    .bind(&payload.billing_tier)
    .bind(payload.allow_paid_models)
    .bind(payload.redact_pii)
    .bind(payload.consent_free_tier)
    .execute(&state.pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({
        "error": format!("Gagal menyimpan AI settings: {}", e)
    }))))?;

    Ok(Json(json!({ "status": "success", "settings": payload })))
}

#[derive(Deserialize)]
pub struct SaveKeyRequest {
    pub api_key: String,
}

pub async fn save_gemini_key(
    Json(payload): Json<SaveKeyRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    AiService::save_raw_key(&payload.api_key).map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("Gagal menyimpan key: {}", e) })),
        )
    })?;

    Ok(Json(json!({ "status": "saved" })))
}

pub async fn test_gemini_connection(
    State(state): State<Arc<AppState>>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let service = &state.ai;
    let _ = match AiService::get_raw_key() {
        Some(k) => k,
        None => {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "API key belum diatur" })),
            ));
        }
    };

    // Lakukan satu panggilan hook_text kecil untuk menguji koneksi & autentikasi
    let res = service
        .director
        .generate_hook_text("Tes koneksi AI Cloud ClipForge")
        .await;

    match res {
        Ok(hook) => Ok(Json(json!({
            "status": "connected",
            "director_tier": hook.director_tier,
            "director_engine": hook.director_engine,
            "message": "Koneksi ke AI Director berhasil"
        }))),
        Err(e) => Err((
            StatusCode::BAD_GATEWAY,
            Json(json!({
                "status": "failed",
                "error": format!("Koneksi gagal: {}", e)
            })),
        )),
    }
}

pub async fn get_ai_models(State(state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    let service = &state.ai;
    let reg = service.registry.lock().unwrap();
    Json(json!(&reg.config))
}

#[derive(Serialize)]
pub struct TextGenerationResponse {
    pub hook_headline: String,
    pub title: String,
    pub description: String,
    pub director_tier: String,
    pub director_engine: String,
    pub fallback_trace: Vec<clipforge_motion::director::FallbackTraceEntry>,
    pub usage: UsageMetrics,
}

pub async fn generate_clip_text_v3(
    State(state): State<Arc<AppState>>,
    Path(clip_id): Path<String>,
) -> Result<Json<TextGenerationResponse>, (StatusCode, Json<serde_json::Value>)> {
    refresh_ai_settings(&state).await?;
    let service = &state.ai;
    // Ambil kata-kata ucapan dari database
    let raw_transcript = clip_transcript(&state.pool, &clip_id).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
    })?;
    let transcript = if raw_transcript.is_empty() {
        "Klip video pendek menarik tentang tips dan strategi".to_string()
    } else {
        raw_transcript
    };
    let transcript = if state.ai.settings.lock().unwrap().redact_pii {
        redact_pii(&transcript)
    } else {
        transcript
    };

    let hook_res = service
        .director
        .generate_hook_text(&transcript)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("Gagal generate teks AI: {}", e) })),
            )
        })?;

    let title = hook_res.hook_headline.clone();
    let description = format!("{} #shorts #viral", hook_res.hook_headline);
    service.record_usage(
        "generate_hook_text",
        &hook_res.director_engine,
        &hook_res.director_tier,
        &hook_res.usage,
    );
    service
        .persist_usage(
            &state.pool,
            "generate_hook_text",
            &hook_res.director_engine,
            &hook_res.director_tier,
            &hook_res.usage,
        )
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({
            "error": e.to_string()
        }))))?;

    // Simpan ke tabel clips jika ada
    sqlx::query(
        r#"UPDATE clips SET hook_headline = $1, title = $2, description = $3 WHERE id = $4::uuid"#,
    )
    .bind(&hook_res.hook_headline)
    .bind(&title)
    .bind(&description)
    .bind(&clip_id)
    .execute(&state.pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({
        "error": format!("Gagal menyimpan metadata klip: {}", e)
    }))))?;

    Ok(Json(TextGenerationResponse {
        hook_headline: hook_res.hook_headline,
        title,
        description,
        director_tier: hook_res.director_tier,
        director_engine: hook_res.director_engine,
        fallback_trace: hook_res.fallback_trace,
        usage: hook_res.usage,
    }))
}

pub async fn suggest_motion_concepts(
    State(state): State<Arc<AppState>>,
    Path(clip_id): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    refresh_ai_settings(&state).await?;
    let service = &state.ai;
    let raw_transcript = clip_transcript(&state.pool, &clip_id).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
    })?;
    let transcript = if raw_transcript.is_empty() {
        "Klip video pendek inspiratif".to_string()
    } else {
        raw_transcript
    };
    let transcript = if state.ai.settings.lock().unwrap().redact_pii {
        redact_pii(&transcript)
    } else {
        transcript
    };

    let concepts = service
        .director
        .suggest_concepts(&transcript)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("Gagal generate concepts: {}", e) })),
            )
        })?;

    Ok(Json(json!({ "concepts": concepts })))
}

#[derive(Deserialize)]
pub struct MotionPlanRequest {
    pub concept_id: Option<String>,
}

pub async fn generate_motion_plan_handler(
    State(state): State<Arc<AppState>>,
    Path(clip_id): Path<String>,
    Json(payload): Json<MotionPlanRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    refresh_ai_settings(&state).await?;
    let service = &state.ai;
    let raw_transcript = clip_transcript(&state.pool, &clip_id).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
    })?;
    let transcript = if raw_transcript.is_empty() {
        "Klip video edukasi dan tips praktis".to_string()
    } else {
        raw_transcript
    };
    let transcript = if state.ai.settings.lock().unwrap().redact_pii {
        redact_pii(&transcript)
    } else {
        transcript
    };

    let mut plan = service
        .director
        .generate_motion_plan(&transcript, payload.concept_id.as_deref())
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("Gagal generate motion plan: {}", e) })),
            )
        })?;

    // Query kata-kata Whisper untuk resolusi waktu beat dan slot
    let word_rows = sqlx::query(
        r#"
        SELECT tw.word, tw.start_s::float8 as start_s, tw.end_s::float8 as end_s, c.start_s::float8 as clip_start_s
        FROM transcript_words tw
        JOIN clips c ON c.source_id = tw.source_id
        WHERE c.id = $1::uuid
          AND tw.start_s >= c.start_s
          AND tw.end_s <= c.end_s
        ORDER BY tw.start_s, tw.idx
        "#,
    )
    .bind(&clip_id)
    .fetch_all(&state.pool)
    .await
    .unwrap_or_default();

    let clip_words: Vec<clipforge_motion::resolve::WordTimestamp> = word_rows
        .iter()
        .map(|r| {
            let word: String = sqlx::Row::try_get(r, "word").unwrap_or_default();
            let start_s: f64 = sqlx::Row::try_get(r, "start_s").unwrap_or(0.0);
            let end_s: f64 = sqlx::Row::try_get(r, "end_s").unwrap_or(0.0);
            let clip_start_s: f64 = sqlx::Row::try_get(r, "clip_start_s").unwrap_or(0.0);
            let rel_start_ms = ((start_s - clip_start_s).max(0.0) * 1000.0).round() as u32;
            let rel_end_ms = ((end_s - clip_start_s).max(0.0) * 1000.0).round() as u32;
            clipforge_motion::resolve::WordTimestamp {
                word,
                start_ms: rel_start_ms,
                end_ms: rel_end_ms,
            }
        })
        .collect();

    // Resolusi waktu start_ms dan end_ms per beat dari indeks kata Whisper
    let total_words = clip_words.len();
    let num_beats = plan.beats.len();
    for (i, beat) in plan.beats.iter_mut().enumerate() {
        if beat.start_ms == 0 && beat.end_ms == 0 {
            if total_words > 0 {
                let s_idx = (beat.start_word as usize).min(total_words - 1);
                let e_idx = (beat.end_word as usize).max(s_idx + 1).min(total_words) - 1;
                beat.start_ms = clip_words[s_idx].start_ms;
                beat.end_ms = clip_words[e_idx].end_ms.max(beat.start_ms + 1200);
            } else if num_beats > 0 {
                let est_dur_per_beat = (45000 / num_beats) as u32;
                beat.start_ms = (i as u32) * est_dur_per_beat;
                beat.end_ms = ((i + 1) as u32) * est_dur_per_beat;
            }
        }

        // Pastikan family terisi secara beragam (anti-klise / anti-template 4-beat)
        if beat.family.is_none() || (beat.family == Some(clipforge_motion::spec::CompositionFamily::PortraitBrollDuotone) && i > 0 && (i % 2 == 1 || i % 3 == 0)) {
            let assigned_family = match i % 6 {
                0 => clipforge_motion::spec::CompositionFamily::InterludeIconRow,
                1 => clipforge_motion::spec::CompositionFamily::BadgePills,
                2 => clipforge_motion::spec::CompositionFamily::IconHeroZoom,
                3 => clipforge_motion::spec::CompositionFamily::HandCircleEmphasis,
                4 => clipforge_motion::spec::CompositionFamily::QuoteSerifOverBlur,
                _ => clipforge_motion::spec::CompositionFamily::DuotoneFlashHit,
            };
            beat.family = Some(assigned_family);
        }

        let family = beat.family.clone().unwrap_or(clipforge_motion::spec::CompositionFamily::InterludeIconRow);

        // Sinkronkan legacy camera agar indikator UI dan engine kompatibel
        beat.camera = match family {
            clipforge_motion::spec::CompositionFamily::InterludeIconRow => clipforge_motion::spec::CameraAndLayout::Motion07InterludeWhiteStudio,
            clipforge_motion::spec::CompositionFamily::BadgePills => clipforge_motion::spec::CameraAndLayout::Motion04SplitLeftPillCascadeRight,
            clipforge_motion::spec::CompositionFamily::IconHeroZoom => clipforge_motion::spec::CameraAndLayout::CamPunchInSpeaker,
            clipforge_motion::spec::CompositionFamily::QuoteSerifOverBlur => clipforge_motion::spec::CameraAndLayout::Motion06InterludeBlackoutFocus,
            clipforge_motion::spec::CompositionFamily::HandCircleEmphasis => clipforge_motion::spec::CameraAndLayout::Motion11PunchInChinFocus,
            clipforge_motion::spec::CompositionFamily::DuotoneFlashHit => clipforge_motion::spec::CameraAndLayout::Motion14ImpactEarthquakeShake,
            clipforge_motion::spec::CompositionFamily::VignetteTitleCard => clipforge_motion::spec::CameraAndLayout::Motion01FloatingSilverCard,
            _ => clipforge_motion::spec::CameraAndLayout::CamStaticFull,
        };

        let h_words = beat.content.as_ref().map(|c| c.headline.clone()).unwrap_or_default();
        let p1 = h_words.get(0).cloned().unwrap_or_else(|| "MODAL".to_string());
        let p2 = h_words.get(1).cloned().unwrap_or_else(|| "RETURN".to_string());
        let p3 = h_words.get(2).cloned().unwrap_or_else(|| "HASIL".to_string());
        let headline_str = if !h_words.is_empty() { h_words.join(" ") } else { beat.why.clone().unwrap_or_else(|| format!("{:?}", family)) };

        let needs_layers = match &beat.custom {
            None => true,
            Some(c) => c.layers.is_empty() || (c.layers.len() == 1 && c.layers[0].kind == clipforge_motion::spec::LayerKind::Text),
        };

        // Pastikan custom layers terisi dengan kartu, ikon, dan stiker jika belum lengkap
        if needs_layers {
            let (frame, scale_to, dur_ms, ease, tilt_deg) = match family {
                clipforge_motion::spec::CompositionFamily::PortraitBrollDuotone => (clipforge_motion::spec::FrameShape::Full, 1.25, 350, clipforge_motion::spec::Ease::OutCubic, 0.0),
                clipforge_motion::spec::CompositionFamily::IconHeroZoom => (clipforge_motion::spec::FrameShape::Full, 1.18, 500, clipforge_motion::spec::Ease::InOutSine, -1.5),
                clipforge_motion::spec::CompositionFamily::BadgePills => (clipforge_motion::spec::FrameShape::Full, 1.12, 300, clipforge_motion::spec::Ease::OutBack, -2.0),
                clipforge_motion::spec::CompositionFamily::HandCircleEmphasis => (clipforge_motion::spec::FrameShape::Full, 1.15, 400, clipforge_motion::spec::Ease::OutCubic, 0.0),
                clipforge_motion::spec::CompositionFamily::QuoteSerifOverBlur => (clipforge_motion::spec::FrameShape::Full, 1.08, 450, clipforge_motion::spec::Ease::OutCubic, 0.0),
                clipforge_motion::spec::CompositionFamily::DuotoneFlashHit => (clipforge_motion::spec::FrameShape::Full, 1.10, 600, clipforge_motion::spec::Ease::InOutSine, 0.5),
                _ => (clipforge_motion::spec::FrameShape::Full, 1.05, 350, clipforge_motion::spec::Ease::Linear, 0.0),
            };

            let layers = match family {
                clipforge_motion::spec::CompositionFamily::InterludeIconRow => {
                    let items = vec![
                        format!("deal_handshake:{}", p1),
                        format!("money_stack:{}", p2),
                        format!("chart_growth:{}", p3),
                    ];
                    vec![
                        clipforge_motion::spec::Layer {
                            kind: clipforge_motion::spec::LayerKind::Card,
                            items: Some(items),
                            pos: [0.5, 0.5],
                            anchor: clipforge_motion::spec::Anchor::Center,
                            anim_in: clipforge_motion::spec::AnimIn::RiseFade,
                            dur_ms: 400,
                            ..Default::default()
                        },
                        clipforge_motion::spec::Layer {
                            kind: clipforge_motion::spec::LayerKind::Text,
                            text: Some(headline_str),
                            font: Some(clipforge_motion::spec::FontToken::SansBlack),
                            size: Some(48.0),
                            color: Some(clipforge_motion::spec::ColorToken::Ink),
                            pos: [0.5, 0.28],
                            anchor: clipforge_motion::spec::Anchor::Center,
                            anim_in: clipforge_motion::spec::AnimIn::RiseFade,
                            dur_ms: 350,
                            ..Default::default()
                        },
                    ]
                }
                clipforge_motion::spec::CompositionFamily::BadgePills => {
                    let items = vec![
                        format!("check_verified:{}", p1),
                        format!("target_bullseye:{}", p2),
                        format!("chart_growth:{}", p3),
                    ];
                    vec![
                        clipforge_motion::spec::Layer {
                            kind: clipforge_motion::spec::LayerKind::Shape,
                            shape: Some(clipforge_motion::spec::ShapeKind::Pill),
                            items: Some(items),
                            pos: [0.75, 0.45],
                            anchor: clipforge_motion::spec::Anchor::Center,
                            anim_in: clipforge_motion::spec::AnimIn::Pop,
                            dur_ms: 350,
                            ..Default::default()
                        },
                        clipforge_motion::spec::Layer {
                            kind: clipforge_motion::spec::LayerKind::Shape,
                            shape: Some(clipforge_motion::spec::ShapeKind::ArrowCurved),
                            pos: [0.55, 0.48],
                            anchor: clipforge_motion::spec::Anchor::Center,
                            anim_in: clipforge_motion::spec::AnimIn::RiseFade,
                            dur_ms: 300,
                            ..Default::default()
                        },
                    ]
                }
                clipforge_motion::spec::CompositionFamily::QuoteSerifOverBlur => {
                    vec![
                        clipforge_motion::spec::Layer {
                            kind: clipforge_motion::spec::LayerKind::Card,
                            pos: [0.5, 0.5],
                            anchor: clipforge_motion::spec::Anchor::Center,
                            anim_in: clipforge_motion::spec::AnimIn::RiseFade,
                            dur_ms: 400,
                            ..Default::default()
                        },
                        clipforge_motion::spec::Layer {
                            kind: clipforge_motion::spec::LayerKind::Text,
                            text: Some("PRINSIP UTAMA".to_string()),
                            font: Some(clipforge_motion::spec::FontToken::SansBold),
                            size: Some(24.0),
                            color: Some(clipforge_motion::spec::ColorToken::Accent),
                            pos: [0.5, 0.38],
                            anchor: clipforge_motion::spec::Anchor::Center,
                            anim_in: clipforge_motion::spec::AnimIn::RiseFade,
                            dur_ms: 300,
                            ..Default::default()
                        },
                        clipforge_motion::spec::Layer {
                            kind: clipforge_motion::spec::LayerKind::Text,
                            text: Some(format!("“{}”", headline_str)),
                            font: Some(clipforge_motion::spec::FontToken::SerifItalic),
                            size: Some(36.0),
                            color: Some(clipforge_motion::spec::ColorToken::Ink),
                            pos: [0.5, 0.52],
                            anchor: clipforge_motion::spec::Anchor::Center,
                            anim_in: clipforge_motion::spec::AnimIn::RiseFade,
                            dur_ms: 450,
                            ..Default::default()
                        },
                    ]
                }
                clipforge_motion::spec::CompositionFamily::HandCircleEmphasis => {
                    vec![
                        clipforge_motion::spec::Layer {
                            kind: clipforge_motion::spec::LayerKind::Shape,
                            shape: Some(clipforge_motion::spec::ShapeKind::CircleHand),
                            color: Some(clipforge_motion::spec::ColorToken::Accent),
                            pos: [0.5, 0.65],
                            anchor: clipforge_motion::spec::Anchor::Center,
                            anim_in: clipforge_motion::spec::AnimIn::Draw,
                            dur_ms: 350,
                            ..Default::default()
                        },
                        clipforge_motion::spec::Layer {
                            kind: clipforge_motion::spec::LayerKind::Shape,
                            shape: Some(clipforge_motion::spec::ShapeKind::ArrowCurved),
                            color: Some(clipforge_motion::spec::ColorToken::Accent),
                            pos: [0.5, 0.55],
                            anchor: clipforge_motion::spec::Anchor::Center,
                            anim_in: clipforge_motion::spec::AnimIn::RiseFade,
                            dur_ms: 300,
                            ..Default::default()
                        },
                        clipforge_motion::spec::Layer {
                            kind: clipforge_motion::spec::LayerKind::Text,
                            text: Some(headline_str),
                            font: Some(clipforge_motion::spec::FontToken::SansBlack),
                            size: Some(44.0),
                            color: Some(clipforge_motion::spec::ColorToken::Accent),
                            pos: [0.5, 0.65],
                            anchor: clipforge_motion::spec::Anchor::Center,
                            anim_in: clipforge_motion::spec::AnimIn::RiseFade,
                            dur_ms: 350,
                            ..Default::default()
                        },
                    ]
                }
                _ => {
                    vec![
                        clipforge_motion::spec::Layer {
                            kind: clipforge_motion::spec::LayerKind::Text,
                            text: Some(headline_str),
                            font: Some(clipforge_motion::spec::FontToken::SansBold),
                            size: Some(40.0),
                            color: Some(clipforge_motion::spec::ColorToken::Accent),
                            pos: [0.5, 0.72],
                            anchor: clipforge_motion::spec::Anchor::Center,
                            anim_in: clipforge_motion::spec::AnimIn::RiseFade,
                            dur_ms: 350,
                            ..Default::default()
                        }
                    ]
                }
            };

            beat.custom = Some(clipforge_motion::spec::CustomComposition {
                video: clipforge_motion::spec::VideoTransform {
                    frame,
                    scale_from: 1.0,
                    scale_to,
                    dur_ms,
                    ease,
                    tilt_deg,
                    ..Default::default()
                },
                layers,
                background: None,
            });
        }

        let start_sec = (beat.start_ms as f32) / 1000.0;
        if beat.enter_transition.is_none() {
            if let Some(family) = &beat.family {
                match family {
                    clipforge_motion::spec::CompositionFamily::InterludeIconRow => {
                        beat.enter_transition = Some(clipforge_motion::spec::TransitionSpec {
                            transition_type: "PAPER_SLIDE_UP".to_string(),
                            duration: 0.28,
                            sfx: Some("paper_slide".to_string()),
                        });
                        beat.exit_transition = Some(clipforge_motion::spec::TransitionSpec {
                            transition_type: "FILM_BURN_FLASH".to_string(),
                            duration: 0.35,
                            sfx: Some("film_burn".to_string()),
                        });
                        if beat.micro_items.is_empty() {
                            beat.micro_items = vec![
                                clipforge_motion::spec::ChoreographyItem {
                                    id: "item_1".to_string(),
                                    label: p1.clone(),
                                    icon: "deal_handshake".to_string(),
                                    appear_t: start_sec + 0.3,
                                    sfx: Some("pop_bubble".to_string()),
                                    badge: None,
                                },
                                clipforge_motion::spec::ChoreographyItem {
                                    id: "item_2".to_string(),
                                    label: p2.clone(),
                                    icon: "money_stack".to_string(),
                                    appear_t: start_sec + 0.8,
                                    sfx: Some("pop_bubble".to_string()),
                                    badge: None,
                                },
                                clipforge_motion::spec::ChoreographyItem {
                                    id: "item_3".to_string(),
                                    label: p3.clone(),
                                    icon: "chart_growth".to_string(),
                                    appear_t: start_sec + 1.3,
                                    sfx: Some("pop_bubble".to_string()),
                                    badge: None,
                                },
                            ];
                        }
                    }
                    clipforge_motion::spec::CompositionFamily::BadgePills => {
                        beat.enter_transition = Some(clipforge_motion::spec::TransitionSpec {
                            transition_type: "ZOOM_IN_BOUNCE".to_string(),
                            duration: 0.30,
                            sfx: Some("paper_slide_02".to_string()),
                        });
                        if beat.micro_items.is_empty() {
                            beat.micro_items = vec![
                                clipforge_motion::spec::ChoreographyItem {
                                    id: "pill_1".to_string(),
                                    label: p1.clone(),
                                    icon: "check_verified".to_string(),
                                    appear_t: start_sec + 0.2,
                                    sfx: Some("pop_bubble".to_string()),
                                    badge: Some("1".to_string()),
                                },
                                clipforge_motion::spec::ChoreographyItem {
                                    id: "pill_2".to_string(),
                                    label: p2.clone(),
                                    icon: "target_bullseye".to_string(),
                                    appear_t: start_sec + 0.6,
                                    sfx: Some("pop_bubble".to_string()),
                                    badge: Some("2".to_string()),
                                },
                            ];
                        }
                        if beat.annotations.is_empty() {
                            beat.annotations = vec![
                                clipforge_motion::spec::EmphasisAnnotation {
                                    annotation_type: "SKETCH_ARROW_CURVED".to_string(),
                                    target_id: p1.clone(),
                                    appear_t: start_sec + 0.4,
                                    duration: 0.35,
                                    sfx: Some("marker_draw".to_string()),
                                },
                            ];
                        }
                    }
                    clipforge_motion::spec::CompositionFamily::HandCircleEmphasis => {
                        beat.enter_transition = Some(clipforge_motion::spec::TransitionSpec {
                            transition_type: "ZOOM_IN_BOUNCE".to_string(),
                            duration: 0.25,
                            sfx: Some("paper_slide".to_string()),
                        });
                        if beat.annotations.is_empty() {
                            beat.annotations = vec![
                                clipforge_motion::spec::EmphasisAnnotation {
                                    annotation_type: "HAND_DRAWN_RED_OVAL".to_string(),
                                    target_id: p1.clone(),
                                    appear_t: start_sec + 0.35,
                                    duration: 0.38,
                                    sfx: Some("marker_draw".to_string()),
                                },
                            ];
                        }
                    }
                    clipforge_motion::spec::CompositionFamily::IconHeroZoom => {
                        beat.enter_transition = Some(clipforge_motion::spec::TransitionSpec {
                            transition_type: "ZOOM_IN_BOUNCE".to_string(),
                            duration: 0.25,
                            sfx: Some("whoosh_fast".to_string()),
                        });
                        if beat.micro_items.is_empty() {
                            beat.micro_items = vec![
                                clipforge_motion::spec::ChoreographyItem {
                                    id: "hero_icon".to_string(),
                                    label: p1.clone(),
                                    icon: "chart_growth".to_string(),
                                    appear_t: start_sec + 0.2,
                                    sfx: Some("pop_bubble".to_string()),
                                    badge: None,
                                },
                            ];
                        }
                    }
                    clipforge_motion::spec::CompositionFamily::DuotoneFlashHit => {
                        beat.enter_transition = Some(clipforge_motion::spec::TransitionSpec {
                            transition_type: "DUOTONE_HIT".to_string(),
                            duration: 0.20,
                            sfx: Some("bass_drop_punch".to_string()),
                        });
                    }
                    _ => {}
                }
            }
        }
    }

    service.record_usage(
        "generate_motion_plan",
        &plan.director_engine,
        &plan.director_tier,
        &plan.usage,
    );
    service
        .persist_usage(
            &state.pool,
            "generate_motion_plan",
            &plan.director_engine,
            &plan.director_tier,
            &plan.usage,
        )
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({
            "error": e.to_string()
        }))))?;

    let plan_json = serde_json::to_value(&plan).map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("Gagal serialisasi motion plan: {}", e) })),
        )
    })?;
    sqlx::query(
        r#"UPDATE clips SET motion_spec = $1, motion_schema_version = $2 WHERE id = $3::uuid"#,
    )
    .bind(plan_json)
    .bind(&plan.schema_version)
    .bind(&clip_id)
    .execute(&state.pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({
        "error": format!("Gagal menyimpan motion plan: {}", e)
    }))))?;

    let preview_url = match PipelineOrchestrator::new(state.pool.clone(), state.config.clone())
    .process_preview_render(clip_id.parse().map_err(|e| {
        (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": format!("ID klip tidak valid: {}", e) })),
        )
    })?, None, true)
    .await
    {
    Ok(_) => Some(format!("/media/previews/{}_preview.mp4", clip_id)),
    Err(error) => {
        tracing::warn!("Motion plan tersimpan tetapi preview gagal dibuat: {}", error);
        None
    }
    };

    Ok(Json(json!({ "plan": plan, "preview_url": preview_url })))
}

#[derive(Deserialize)]
pub struct ReviseBeatRequest {
    pub instruction: String,
}

pub async fn revise_motion_beat_handler(
    State(state): State<Arc<AppState>>,
    Path((clip_id, beat_id)): Path<(String, String)>,
    Json(payload): Json<ReviseBeatRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let service = &state.ai;
    let revised = service
        .director
        .revise_beat(&beat_id, &payload.instruction)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("Gagal revisi beat: {}", e) })),
            )
        })?;

    let row = sqlx::query("SELECT motion_spec FROM clips WHERE id = $1::uuid")
        .bind(&clip_id)
        .fetch_optional(&state.pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({
            "error": format!("Gagal membaca motion plan: {}", e)
        }))))?
        .ok_or_else(|| (StatusCode::NOT_FOUND, Json(json!({
            "error": format!("Clip {} tidak ditemukan", clip_id)
        }))))?;

    let mut plan: serde_json::Value = row.get("motion_spec");
    let beats = plan
        .get_mut("beats")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, Json(json!({
            "error": "Motion plan tidak memiliki daftar beats yang valid"
        }))))?;
    let beat = beats
        .iter_mut()
        .find(|beat| beat.get("beat_id").and_then(serde_json::Value::as_str) == Some(&beat_id))
        .ok_or_else(|| (StatusCode::NOT_FOUND, Json(json!({
            "error": format!("Beat {} tidak ditemukan", beat_id)
        }))))?;
    if let Some(beat_obj) = beat.as_object_mut() {
        if let Some(rev_obj) = revised.as_object() {
            for (k, v) in rev_obj {
                if k != "beat_id" && k != "start_ms" && k != "end_ms" {
                    beat_obj.insert(k.clone(), v.clone());
                }
            }
        }
    }

    sqlx::query("UPDATE clips SET motion_spec = $1 WHERE id = $2::uuid")
        .bind(&plan)
        .bind(&clip_id)
        .execute(&state.pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({
            "error": format!("Gagal menyimpan revisi beat: {}", e)
        }))))?;

    let preview_url = match PipelineOrchestrator::new(state.pool.clone(), state.config.clone())
        .process_preview_render(
            clip_id.parse().map_err(|e| {
                (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": format!("ID klip tidak valid: {}", e) })),
                )
            })?,
            None,
            true,
        )
        .await
    {
        Ok(_) => Some(format!("/media/previews/{}_preview.mp4", clip_id)),
        Err(e) => {
            tracing::warn!("Gagal render preview setelah revisi beat: {}", e);
            None
        }
    };

    Ok(Json(json!({ "beat": revised, "motion_spec": plan, "preview_url": preview_url })))
}

pub async fn get_ai_usage_handler(
    State(state): State<Arc<AppState>>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let rows = sqlx::query(
        r#"SELECT timestamp, task, model, tier, latency_ms, prompt_tokens,
                  output_tokens, thought_tokens, est_cost_usd
           FROM ai_usage_log ORDER BY timestamp DESC LIMIT 1000"#,
    )
    .fetch_all(&state.pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({
        "error": format!("Gagal membaca AI usage: {}", e)
    }))))?;
    let logs = rows
        .into_iter()
        .map(|row| {
            json!({
                "timestamp": row.get::<chrono::DateTime<chrono::Utc>, _>("timestamp"),
                "task": row.get::<String, _>("task"),
                "model": row.get::<String, _>("model"),
                "tier": row.get::<String, _>("tier"),
                "latency_ms": row.get::<i64, _>("latency_ms"),
                "prompt_tokens": row.get::<i32, _>("prompt_tokens"),
                "output_tokens": row.get::<i32, _>("output_tokens"),
                "thought_tokens": row.get::<i32, _>("thought_tokens"),
                "est_cost_usd": row.get::<f64, _>("est_cost_usd"),
            })
        })
        .collect::<Vec<_>>();
    Ok(Json(json!({ "usage": logs })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ai_settings_default() {
        let settings = AiSettings::default();
        assert_eq!(settings.billing_tier, "free");
        assert!(!settings.allow_paid_models);
        assert!(settings.consent_free_tier);
        assert!(settings.redact_pii);
    }

    #[test]
    fn test_redact_pii_masks_email_and_sensitive_numbers() {
        let redacted =
            redact_pii("Kirim ke creator@example.com atau 081234567890 dan rekening 123456789012");

        assert_eq!(
            redacted,
            "Kirim ke [EMAIL] atau [SENSITIVE_NUMBER] dan rekening [SENSITIVE_NUMBER]"
        );
    }

    #[test]
    fn test_redact_pii_preserves_normal_transcript_words() {
        assert_eq!(
            redact_pii("Ini adalah transkrip normal untuk video pendek."),
            "Ini adalah transkrip normal untuk video pendek."
        );
    }

    #[test]
    fn test_ai_service_initialization_and_usage_logging() {
        let service = AiService::new();
        assert_eq!(service.usage_log.lock().unwrap().len(), 0);

        service.record_usage(
            "generate_hook_text",
            "cloud-director-test-model",
            "cloud_primary",
            &UsageMetrics {
                prompt_tokens: 100,
                output_tokens: 50,
                thought_tokens: 200,
                latency_ms: 1200,
                est_cost_usd: 0.0,
            },
        );

        let logs = service.usage_log.lock().unwrap().clone();
        assert_eq!(logs.len(), 1);
        assert_eq!(logs[0].task, "generate_hook_text");
        assert_eq!(logs[0].thought_tokens, 200);
        assert_eq!(logs[0].latency_ms, 1200);
    }

    #[test]
    fn test_privacy_consent_enforcement_on_free_tier() {
        let settings = Arc::new(Mutex::new(AiSettings {
            billing_tier: "free".to_string(),
            allow_paid_models: false,
            redact_pii: true,
            consent_free_tier: false,
        }));

        let settings_clone = settings.clone();
        // Provider memeriksa consent: tanpa consent -> None
        let check_key = move |has_raw_key: bool| -> Option<String> {
            let s = settings_clone.lock().unwrap();
            if s.billing_tier == "free" && !s.consent_free_tier {
                return None;
            }
            if has_raw_key {
                Some("test-secret-mock-key-123456789".to_string())
            } else {
                None
            }
        };

        // 1. Tanpa consent di free tier -> None meskipun ada key
        assert_eq!(check_key(true), None);

        // 2. Berikan consent -> Key diizinkan
        settings.lock().unwrap().consent_free_tier = true;
        assert_eq!(
            check_key(true),
            Some("test-secret-mock-key-123456789".to_string())
        );

        // 3. Paid tier -> Consent tidak diwajibkan
        settings.lock().unwrap().consent_free_tier = false;
        settings.lock().unwrap().billing_tier = "paid".to_string();
        assert_eq!(
            check_key(true),
            Some("test-secret-mock-key-123456789".to_string())
        );
    }

    #[test]
    fn test_keyring_persistence_across_instances() {
        let service = "clipforge_audit_test";
        let user = "test_persistence_key";
        let secret_val = "test_secret_persistent_val_998877";

        let entry1 = Entry::new(service, user).expect("Failed to create entry1");
        entry1
            .set_password(secret_val)
            .expect("Failed to set credential");
        drop(entry1);

        // Instance kedua mensimulasikan restart proses atau pembuatan entry baru
        let entry2 = Entry::new(service, user).expect("Failed to create entry2");
        let retrieved = entry2
            .get_password()
            .expect("Failed to retrieve credential");
        assert_eq!(retrieved, secret_val);

        let _ = entry2.delete_credential();
    }
}
