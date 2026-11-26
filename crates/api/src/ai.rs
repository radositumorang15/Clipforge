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

/// Kembalikan `true` untuk style bawaan `gaming` maupun varian `gaming_*`.
fn is_gaming_style(id: &str) -> bool {
    id == "gaming" || id.starts_with("gaming_")
}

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

async fn clip_transcript_words(
    pool: &clipforge_db::DbPool,
    clip_id: &str,
) -> Result<Vec<clipforge_motion::typo::TypoWord>, CoreError> {
    let rows = sqlx::query(
        r#"
        SELECT tw.idx, tw.word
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

    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let idx: i64 = row.try_get("idx").ok()?;
            let word: String = row.try_get("word").ok()?;
            let word = word.trim().to_string();
            if word.is_empty() {
                return None;
            }
            Some(clipforge_motion::typo::TypoWord { idx, word })
        })
        .collect())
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

pub(crate) async fn refresh_ai_settings(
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

#[derive(Deserialize)]
pub struct FixTyposRequest {
    /// "gemini" (cloud, fallback ke Qwen bila gagal) atau "qwen" (lokal saja).
    #[serde(default)]
    pub engine: String,
    pub words: Vec<clipforge_motion::typo::TypoWord>,
}

/// Usulan perbaikan typo kata transkrip; tidak mengubah apa pun sampai klien menerapkan override.
#[derive(Deserialize)]
pub struct GamingTranscriptFilterRequest {
    /// `gamer_only` | `with_game`
    #[serde(default)]
    pub transcript_mode: Option<String>,
    /// Paksa pakai Qwen lokal (tanpa cloud).
    #[serde(default)]
    pub engine: Option<String>,
}

/// Terapkan / hapus filter caption Gaming menurut `transcript_mode`.
/// `gamer_only` → AI tandai dialog game lalu simpan `drop_word_idxs`.
/// `with_game` → hapus filter agar semua kata caption tampil.
pub async fn apply_gaming_transcript_filter(
    State(state): State<Arc<AppState>>,
    Path(clip_id): Path<String>,
    Json(req): Json<GamingTranscriptFilterRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    refresh_ai_settings(&state).await?;
    let mode = match req.transcript_mode.as_deref() {
        Some("with_game") | Some("game") | Some("both") => "with_game",
        _ => "gamer_only",
    };
    let mut drop_idxs: Vec<i64> = Vec::new();
    let mut engine = "none".to_string();
    if mode == "gamer_only" {
        let words = clip_transcript_words(&state.pool, &clip_id)
            .await
            .map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": e.to_string() })),
                )
            })?;
        if !words.is_empty() {
            let local_only = req
                .engine
                .as_deref()
                .is_some_and(|e| e.eq_ignore_ascii_case("qwen"));
            match state
                .ai
                .director
                .filter_gaming_transcript(&words, local_only)
                .await
            {
                Ok((drop, eng)) => {
                    drop_idxs = drop;
                    engine = eng;
                }
                Err(e) => {
                    // Tetap simpan mode agar Live/export ikut gamer_only; drop kosong = belum dibersihkan AI.
                    tracing::warn!("Gagal filter transcript gaming (mode tetap disimpan): {e}");
                    engine = format!("error:{e}");
                }
            }
        }
    }
    let edit_rev = ensure_gaming_edit_spec(&state, &clip_id, mode, &drop_idxs)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": e })),
            )
        })?;
    Ok(Json(json!({
        "transcript_mode": mode,
        "drop_word_idxs": drop_idxs,
        "dropped": drop_idxs.len(),
        "engine": engine,
        "partial": engine.starts_with("error:"),
        "edit_rev": edit_rev,
    })))
}

pub async fn fix_transcript_typos(
    State(state): State<Arc<AppState>>,
    Path(_clip_id): Path<String>,
    Json(req): Json<FixTyposRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    refresh_ai_settings(&state).await?;
    let local_only = req.engine.eq_ignore_ascii_case("qwen");
    let redact = !local_only && state.ai.settings.lock().unwrap().redact_pii;
    let words: Vec<clipforge_motion::typo::TypoWord> = req
        .words
        .into_iter()
        .filter(|w| !w.word.trim().is_empty())
        .filter(|w| !redact || redact_pii(&w.word) == w.word)
        .take(1500)
        .collect();
    let (fixes, engine) = state
        .ai
        .director
        .fix_typos(&words, local_only)
        .await
        .map_err(|e| {
            (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "error": format!("Gagal memeriksa typo: {}", e) })),
            )
        })?;
    Ok(Json(json!({ "fixes": fixes, "engine": engine, "checked": words.len() })))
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
    #[serde(default)]
    pub style_id: Option<String>,
    /// Mode transcript Gaming: `gamer_only` | `with_game`.
    #[serde(default)]
    pub gaming_transcript_mode: Option<String>,
    /// Generate baru: lewati response cache director (default true).
    #[serde(default = "default_force_refresh")]
    pub force_refresh: bool,
    /// ID task opsional dari client untuk tracking & pembatalan deterministik.
    #[serde(default)]
    pub task_id: Option<String>,
}

fn default_force_refresh() -> bool {
    true
}

pub(crate) fn style_library(state: &AppState) -> clipforge_motion::style::StyleLibrary {
    clipforge_motion::style::StyleLibrary::new(state.config.work_dir.join("styles"))
}

fn motion_stage_label(stage: &str) -> &'static str {
    match stage {
        "transcript" => "Membaca transkrip klip",
        "director" => "AI Director merancang motion",
        "timing" => "Menyelaraskan beat dengan kata",
        "layers" => "Menyusun layer, ikon & transisi",
        "save" => "Menyimpan motion plan",
        "prepare" => "Menganalisis wajah & menyiapkan render",
        "render" => "Merender preview motion",
        "waiting" => "Menunggu resource tersedia",
        "finalizing" => "Memvalidasi preview",
        "done" => "Selesai",
        "cancelled" => "Dibatalkan",
        "error" => "Gagal",
        _ => "Memproses",
    }
}

fn cancelled_ai_response(task_id: &str, msg: &str) -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::CONFLICT,
        Json(json!({
            "error": { "code": "CANCELLED", "message": msg },
            "status": "cancelled",
            "task_id": task_id,
        })),
    )
}

fn set_motion_progress_with_task(
    state: &AppState,
    clip_id: &str,
    task_id: &str,
    stage: &str,
    percent: f64,
    detail: Option<String>,
) {
    let now = chrono::Utc::now().timestamp_millis();
    let entry = {
        let Ok(map) = state.motion_progress.lock() else { return };
        let prev = map.get(clip_id);
        let prev_pct = prev.and_then(|p| p["percent"].as_f64()).unwrap_or(0.0);
        let effective_pct = if stage == "cancelled" || stage == "error" {
            if percent < 0.0 { prev_pct } else { percent }
        } else {
            percent
        };
        let started = match prev {
            Some(p) if stage != "transcript" => p["started_at_ms"].as_i64().unwrap_or(now),
            _ => now,
        };
        let stage_started = match prev {
            Some(p) if p["stage"].as_str() == Some(stage) => p["stage_started_at_ms"].as_i64().unwrap_or(now),
            _ => now,
        };
        let detail = detail.or_else(|| {
            prev.filter(|p| p["stage"].as_str() == Some(stage))
                .and_then(|p| p["detail"].as_str().map(str::to_string))
        });
        let phase = match stage {
            "done" => "completed",
            "cancelled" => "cancelled",
            "error" => "failed",
            "waiting" => "waiting_for_resource",
            "finalizing" => "finalizing",
            _ => stage,
        };
        json!({
            "task_id": task_id,
            "clip_id": clip_id,
            "stage": stage,
            "phase": phase,
            "label": motion_stage_label(stage),
            "percent": effective_pct.clamp(0.0, 100.0),
            "detail": detail,
            "done": stage == "done" || stage == "error" || stage == "cancelled",
            "cancelled": stage == "cancelled",
            "error": if stage == "error" { detail.clone() } else { None },
            "started_at_ms": started,
            "stage_started_at_ms": stage_started,
            "updated_at_ms": now,
        })
    };
    state.set_motion_progress_entry(clip_id.to_string(), entry);
}

pub async fn get_motion_progress_handler(
    State(state): State<Arc<AppState>>,
    Path(clip_id): Path<String>,
) -> Json<serde_json::Value> {
    let entry = state
        .motion_progress
        .lock()
        .ok()
        .and_then(|m| m.get(&clip_id).cloned());
    Json(entry.unwrap_or_else(|| json!({ "clip_id": clip_id, "stage": "idle", "percent": 0.0, "done": false })))
}

pub async fn generate_motion_plan_handler(
    State(state): State<Arc<AppState>>,
    Path(clip_id): Path<String>,
    Json(payload): Json<MotionPlanRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let task_id = payload
        .task_id
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let alias = format!("motion:{clip_id}");
    let (token, _reg_guard) = state.task_registry.register(task_id.clone(), Some(&alias));
    if let Ok(clip_uuid) = clip_id.parse::<uuid::Uuid>() {
        token.set_on_cancel(move || {
            let _ = clipforge_pipeline::cancel_preview_render(clip_uuid);
        });
    }

    set_motion_progress_with_task(&state, &clip_id, &task_id, "transcript", 2.0, None);
    let mut res = generate_motion_plan_inner(
        state.clone(),
        clip_id.clone(),
        payload,
        token.clone(),
    )
    .await;
    if token.is_cancelled()
        && let Ok(_) = &res
    {
        res = Err(cancelled_ai_response(
            &task_id,
            "Generate AI Motion dibatalkan oleh pengguna",
        ));
    }
    match &mut res {
        Ok(body) => {
            if let Some(obj) = body.0.as_object_mut() {
                obj.insert("task_id".into(), json!(task_id));
            }
            set_motion_progress_with_task(&state, &clip_id, &task_id, "done", 100.0, None);
        }
        Err((status, body)) => {
            let is_cancelled = *status == StatusCode::CONFLICT
                && (body.0.get("status").and_then(|v| v.as_str()) == Some("cancelled")
                    || body.0.get("error").and_then(|e| e.get("code")).and_then(|c| c.as_str()) == Some("CANCELLED"));
            if is_cancelled || token.is_cancelled() {
                let msg = body.0["error"]["message"]
                    .as_str()
                    .unwrap_or("Generate AI Motion dibatalkan")
                    .to_string();
                set_motion_progress_with_task(&state, &clip_id, &task_id, "cancelled", -1.0, Some(msg));
            } else {
                let msg = body.0["error"]
                    .as_str()
                    .or_else(|| body.0["error"]["message"].as_str())
                    .unwrap_or("Gagal generate motion")
                    .to_string();
                set_motion_progress_with_task(&state, &clip_id, &task_id, "error", -1.0, Some(msg));
            }
        }
    }
    res
}

async fn generate_motion_plan_inner(
    state: Arc<AppState>,
    clip_id: String,
    payload: MotionPlanRequest,
    token: crate::task_cancel::TaskCancellationToken,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let task_id = token.task_id().to_string();
    let set_progress = |stage: &str, pct: f64, detail: Option<String>| {
        set_motion_progress_with_task(&state, &clip_id, &task_id, stage, pct, detail);
    };
    token
        .run_cancellable(refresh_ai_settings(&state))
        .await
        .map_err(|e| cancelled_ai_response(&task_id, &e.to_string()))??;
    let service = &state.ai;
    let raw_transcript = token
        .run_cancellable(clip_transcript(&state.pool, &clip_id))
        .await
        .map_err(|e| cancelled_ai_response(&task_id, &e.to_string()))?
        .map_err(|e| {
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

    let styles = style_library(&state);
    let gaming_transcript_mode = payload
        .gaming_transcript_mode
        .as_deref()
        .map(|s| match s {
            "with_game" | "game" | "both" => "with_game",
            _ => "gamer_only",
        })
        .or_else(|| {
            // Default Gaming: suara gamer saja.
            payload
                .style_id
                .as_deref()
                .is_some_and(is_gaming_style)
                .then_some("gamer_only")
        });
    let mut style = payload
        .style_id
        .as_deref()
        .and_then(|id| styles.get(id))
        .or_else(|| styles.get(clipforge_motion::style::DEFAULT_STYLE_ID));
    if let (Some(s), Some(mode)) = (style.as_mut(), gaming_transcript_mode) {
        if is_gaming_style(&s.id) {
            let note = match mode {
                "with_game" => {
                    "TRANSCRIPT: Captionkan ucapan gamer/streamer DAN dialog/announcer/NPC dari dalam game. \
                     Hit frame & lockup boleh menekan kata dari keduanya."
                }
                _ => {
                    "TRANSCRIPT: HANYA captionkan ucapan gamer/streamer (mic facecam). \
                     ABAIKAN dialog NPC, cutscene, announcer, dan suara UI game. \
                     Hit frame & lockup hanya dari kata yang diucapkan gamer."
                }
            };
            if !s.director_notes.contains("TRANSCRIPT:") {
                s.director_notes = format!("{}\n{}", s.director_notes.trim(), note);
            }
        }
    }

    // Gaming gamer_only: buang dialog in-game dari teks yang dikirim ke director + caption.
    let mut gaming_drop_idxs: Vec<i64> = Vec::new();
    let mut transcript = transcript;
    if gaming_transcript_mode == Some("gamer_only")
        && style.as_ref().is_some_and(|s| is_gaming_style(&s.id))
    {
        set_progress(
            "transcript",
            5.0,
            Some("Memisahkan ucapan gamer vs dialog game".into()),
        );
        match clip_transcript_words(&state.pool, &clip_id).await {
            Ok(words) if !words.is_empty() => {
                match token
                    .run_cancellable(service.director.filter_gaming_transcript(&words, false))
                    .await
                    .map_err(|e| cancelled_ai_response(&task_id, &e.to_string()))?
                {
                    Ok((drop, engine)) => {
                        gaming_drop_idxs = drop;
                        let filtered =
                            clipforge_motion::gaming_transcript::filtered_transcript(
                                &words,
                                &gaming_drop_idxs,
                            );
                        if !filtered.trim().is_empty() {
                            transcript = filtered;
                        }
                        tracing::info!(
                            "Gaming transcript filter ({engine}): drop {} kata dialog game",
                            gaming_drop_idxs.len()
                        );
                    }
                    Err(e) => {
                        tracing::warn!("Gagal filter transcript gaming: {e}");
                    }
                }
            }
            Ok(_) => {}
            Err(e) => tracing::warn!("Gagal baca kata transcript untuk filter gaming: {e}"),
        }
    }

    let word_count = transcript.split_whitespace().count();
    set_progress(
        "director",
        8.0,
        Some(format!(
            "{word_count} kata dikirim ke AI · gaya {}",
            style.as_ref().map(|s| s.name.as_str()).unwrap_or("bawaan")
        )),
    );
    let mut plan = token
        .run_cancellable(service.director.generate_motion_plan_styled_ex(
            &transcript,
            payload.concept_id.as_deref(),
            style.as_ref(),
            payload.force_refresh,
        ))
        .await
        .map_err(|e| cancelled_ai_response(&task_id, &e.to_string()))?
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("Gagal generate motion plan: {}", e) })),
            )
        })?;
    set_progress(
        "timing",
        45.0,
        Some(format!("{} beat dari {}", plan.beats.len(), plan.director_engine)),
    );

    // Query kata-kata Whisper untuk resolusi waktu beat dan slot
    let word_rows = sqlx::query(
        r#"
        SELECT tw.idx, tw.word, tw.start_s::float8 as start_s, tw.end_s::float8 as end_s,
               c.start_s::float8 as clip_start_s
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

    let drop_set: std::collections::HashSet<i64> =
        gaming_drop_idxs.iter().copied().collect();
    let clip_words: Vec<clipforge_motion::resolve::WordTimestamp> = word_rows
        .iter()
        .filter(|r| {
            if drop_set.is_empty() {
                return true;
            }
            let idx: i64 = sqlx::Row::try_get(*r, "idx").unwrap_or(-1);
            !drop_set.contains(&idx)
        })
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

    token
        .check_cancelled()
        .map_err(|e| cancelled_ai_response(&task_id, &e.to_string()))?;
    set_progress("layers", 50.0, None);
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
    }

    let clip_total_ms = clip_words
        .last()
        .map(|w| w.end_ms)
        .unwrap_or(0)
        .max(plan.beats.iter().map(|b| b.end_ms).max().unwrap_or(0));
    let pacing = clipforge_motion::pacing::enforce_pacing(&mut plan.beats, &clip_words, clip_total_ms);
    tracing::info!(
        "Pacing clip {}: {} beat (dipecah {}, napas +{}, kartu +{}, rusak -{})",
        clip_id,
        plan.beats.len(),
        pacing.split_beats,
        pacing.breathers_added,
        pacing.content_beats_added,
        pacing.dropped_invalid
    );

    if let Some(style) = &style {
        clipforge_motion::style::apply_to_plan(&mut plan, style, &clip_words);
        if plan.hook_title.is_some() {
            let headline: Option<String> = sqlx::query_scalar("SELECT hook_headline FROM clips WHERE id = $1::uuid")
                .bind(&clip_id)
                .fetch_optional(&state.pool)
                .await
                .ok()
                .flatten()
                .flatten();
            if let Some(h) = headline.as_deref().map(|h| h.trim_end_matches('.')).filter(|h| !h.trim().is_empty()) {
                plan.hook_title = clipforge_motion::style::hook_from_words(&clip_words, Some(h)).or(plan.hook_title.take());
            }
        }
    }
    let allowed_families = style
        .as_ref()
        .map(|s| s.graphics.families.clone())
        .unwrap_or_default();

    let mut content_idx = 0usize;
    for beat in plan.beats.iter_mut() {
        if clipforge_motion::pacing::is_breather(beat) {
            continue;
        }
        let i = content_idx;
        content_idx += 1;

        // Family hanya diisi bila Gemini tidak memilih; pilihan kreatif Gemini tidak ditimpa
        if beat.family.is_none() {
            let assigned_family = if !allowed_families.is_empty() {
                allowed_families[i % allowed_families.len()]
            } else {
                match i % 6 {
                    0 => clipforge_motion::spec::CompositionFamily::InterludeIconRow,
                    1 => clipforge_motion::spec::CompositionFamily::BadgePills,
                    2 => clipforge_motion::spec::CompositionFamily::IconHeroZoom,
                    3 => clipforge_motion::spec::CompositionFamily::HandCircleEmphasis,
                    4 => clipforge_motion::spec::CompositionFamily::QuoteSerifOverBlur,
                    _ => clipforge_motion::spec::CompositionFamily::DuotoneFlashHit,
                }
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

        // Label on-screen selalu dari headline Gemini atau kata penting transkrip beat (bukan placeholder)
        let h_words: Vec<String> = beat
            .content
            .as_ref()
            .map(|c| c.headline.iter().map(|w| w.trim().to_uppercase()).filter(|w| !w.is_empty()).collect())
            .unwrap_or_default();
        let spoken = salient_words(&clip_words, beat.start_ms, beat.end_ms, 3);
        let mut labels: Vec<String> = h_words.clone();
        for w in &spoken {
            if labels.len() >= 3 {
                break;
            }
            if !labels.iter().any(|l| l == w) {
                labels.push(w.clone());
            }
        }
        let headline_str = if !h_words.is_empty() { h_words.join(" ") } else { spoken.join(" ") };
        let fallback_icons = ["chart_growth", "money_stack", "target_bullseye"];
        let item_specs: Vec<(String, String)> = labels
            .iter()
            .enumerate()
            .map(|(k, l)| (icon_for_word(l, fallback_icons[k % fallback_icons.len()]), l.clone()))
            .collect();
        let p1 = labels.first().cloned().unwrap_or_default();

        let needs_layers = match &beat.custom {
            None => true,
            Some(c) => c.layers.is_empty() || (c.layers.len() == 1 && c.layers[0].kind == clipforge_motion::spec::LayerKind::Text),
        };
        // Bila kita sendiri yang menulis daftar item ke layer, jangan ulangi sebagai micro_items
        let mut layers_have_items = beat
            .custom
            .as_ref()
            .is_some_and(|c| c.layers.iter().any(|l| l.items.as_ref().is_some_and(|it| !it.is_empty())));

        // Pastikan custom layers terisi dengan kartu, ikon, dan stiker jika belum lengkap
        if needs_layers && !headline_str.is_empty() {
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
                    let items: Vec<String> = item_specs.iter().map(|(icon, l)| format!("{icon}:{l}")).collect();
                    layers_have_items = !items.is_empty();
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
                    let items: Vec<String> = item_specs.iter().map(|(icon, l)| format!("{icon}:{l}")).collect();
                    layers_have_items = !items.is_empty();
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
        let make_items = |prefix: &str, first: f32, step: f32, numbered: bool| -> Vec<clipforge_motion::spec::ChoreographyItem> {
            item_specs
                .iter()
                .enumerate()
                .map(|(k, (icon, label))| clipforge_motion::spec::ChoreographyItem {
                    id: format!("{prefix}_{}", k + 1),
                    label: label.clone(),
                    icon: icon.clone(),
                    appear_t: start_sec + first + step * k as f32,
                    sfx: Some("pop_bubble".to_string()),
                    badge: numbered.then(|| (k + 1).to_string()),
                })
                .collect()
        };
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
                        if beat.micro_items.is_empty() && !layers_have_items {
                            beat.micro_items = make_items("item", 0.3, 0.5, false);
                        }
                    }
                    clipforge_motion::spec::CompositionFamily::BadgePills => {
                        beat.enter_transition = Some(clipforge_motion::spec::TransitionSpec {
                            transition_type: "ZOOM_IN_BOUNCE".to_string(),
                            duration: 0.30,
                            sfx: Some("paper_slide_02".to_string()),
                        });
                        if beat.micro_items.is_empty() && !layers_have_items {
                            beat.micro_items = make_items("pill", 0.2, 0.4, true);
                        }
                        if beat.annotations.is_empty() && !p1.is_empty() {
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
                        if beat.annotations.is_empty() && !p1.is_empty() {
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
                        if beat.micro_items.is_empty() && !layers_have_items {
                            beat.micro_items = make_items("hero", 0.2, 0.0, false);
                            beat.micro_items.truncate(1);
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

    // Foley dari kata kunci; bila asset_slots=true hanya SFX (visual = slot kosong user)
    let asset_slots = style.as_ref().map(|s| s.graphics.asset_slots).unwrap_or(false);
    if style.as_ref().map(|s| s.graphics.sfx).unwrap_or(true) {
        let n = clipforge_motion::keyword_fx::attach_keyword_fx_opts(
            &mut plan,
            &clip_words,
            14,
            asset_slots,
        );
        if n > 0 {
            tracing::info!(
                "Keyword FX clip {}: {} SFX{} ditempel dari transkrip",
                clip_id,
                n,
                if asset_slots { " (slot visual dikosongkan)" } else { "/aset" }
            );
        }
    }

    // Template AE: poles whoosh/punch/pop biar sepadan snipp/Timothy (teks + SFX + transisi)
    if asset_slots {
        let n = clipforge_motion::keyword_fx::polish_ae_punch(&mut plan, &clip_words);
        if n > 0 {
            tracing::info!("AE punch polish clip {}: {} transisi/SFX", clip_id, n);
        }
    }

    if let Some(style) = &style {
        clipforge_motion::style::enforce_graphics_limits(&mut plan, style);
    }

    token
        .check_cancelled()
        .map_err(|e| cancelled_ai_response(&task_id, &e.to_string()))?;
    set_progress("save", 55.0, None);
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
    token
        .check_cancelled()
        .map_err(|e| cancelled_ai_response(&task_id, &e.to_string()))?;
    sqlx::query(
        r#"UPDATE clips SET motion_spec = $1, motion_schema_version = $2,
               motion_rev = COALESCE(motion_rev, 0) + 1
           WHERE id = $3::uuid"#,
    )
    .bind(plan_json)
    .bind(&plan.schema_version)
    .bind(&clip_id)
    .execute(&state.pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({
        "error": format!("Gagal menyimpan motion plan: {}", e)
    }))))?;

    // Template AE: auto-siapkan slot media kosong + saran aset dari transkrip
    if asset_slots {
        let style_id = payload.style_id.as_deref().or(style.as_ref().map(|s| s.id.as_str()));
        if let Err(e) = merge_asset_slots_into_edit_spec(
            &state,
            &clip_id,
            &clip_words,
            style_id,
        )
        .await
        {
            tracing::warn!("Gagal menulis slot aset kosong ke edit_spec klip {}: {}", clip_id, e);
        }
    }

    // Gaya Gaming: paksa crop_mode + layout facecam/game + angle split full-klip.
    let style_id = payload.style_id.as_deref().or(style.as_ref().map(|s| s.id.as_str()));
    if style_id.is_some_and(is_gaming_style) {
        if let Err(e) = ensure_gaming_edit_spec(
            &state,
            &clip_id,
            gaming_transcript_mode.unwrap_or("gamer_only"),
            &gaming_drop_idxs,
        )
        .await
        {
            tracing::warn!("Gagal menulis gaming layout ke edit_spec klip {}: {}", clip_id, e);
        }
    } else if let Some(framing) = style.as_ref().and_then(|s| s.camera.framing.as_deref()) {
        // Framing template (crop / blur_fill / …) menimpa crop_mode Studio agar preview
        // tidak tetap letterbox blur saat gaya mensyaratkan crop penuh (Cut Teks, Poins, …).
        if let Err(e) = ensure_style_framing_edit_spec(&state, &clip_id, framing).await {
            tracing::warn!("Gagal menulis framing gaya ke edit_spec klip {}: {}", clip_id, e);
        }
    }

    let clip_uuid = clip_id.parse().map_err(|e| {
        (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": format!("ID klip tidak valid: {}", e) })),
        )
    })?;
    token
        .check_cancelled()
        .map_err(|e| cancelled_ai_response(&task_id, &e.to_string()))?;
    let on_progress = |stage: clipforge_pipeline::PreviewStage, frac: f64| match stage {
        clipforge_pipeline::PreviewStage::WaitingForResource(q) => set_progress(
            "waiting",
            58.0,
            Some(format!("Menunggu antrean resource (#{q})")),
        ),
        clipforge_pipeline::PreviewStage::Prepare => {
            set_progress("prepare", 58.0, None)
        }
        clipforge_pipeline::PreviewStage::Render => set_progress(
            "render",
            65.0 + 23.0 * frac,
            Some(format!("{:.0}% ter-encode", frac * 100.0)),
        ),
        // Person-matte + composite caption_behind — sering lebih lama dari encode untuk Poins.
        clipforge_pipeline::PreviewStage::Behind => set_progress(
            "render",
            88.0 + 10.0 * frac,
            Some(format!("Person-matte {:.0}%", frac * 100.0)),
        ),
        clipforge_pipeline::PreviewStage::Finalizing => set_progress(
            "finalizing",
            98.0 + 2.0 * frac,
            Some("Memvalidasi preview…".into()),
        ),
    };
    let render_res = token
        .run_cancellable(
            PipelineOrchestrator::new(state.pool.clone(), state.config.clone())
                .process_preview_render_with_progress(clip_uuid, None, true, Some(&on_progress)),
        )
        .await
        .map_err(|e| cancelled_ai_response(&task_id, &e.to_string()))?;
    let preview_url = match render_res {
        Ok(_) => Some(format!("/media/previews/{}_preview.mp4", clip_id)),
        Err(CoreError::Cancelled(msg)) => {
            return Err(cancelled_ai_response(&task_id, &msg));
        }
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
    if beat.get("locked").and_then(|v| v.as_bool()).unwrap_or(false) {
        return Err((
            StatusCode::CONFLICT,
            Json(json!({
                "error": format!(
                    "Beat {} terkunci (diedit di Editor). Buka kunci dulu sebelum revisi AI.",
                    beat_id
                )
            })),
        ));
    }
    if let Some(beat_obj) = beat.as_object_mut() {
        if let Some(rev_obj) = revised.as_object() {
            for (k, v) in rev_obj {
                if k != "beat_id" && k != "start_ms" && k != "end_ms" && k != "locked"
                    && k != "editor_overlays"
                {
                    beat_obj.insert(k.clone(), v.clone());
                }
            }
        }
    }

    sqlx::query(
        r#"UPDATE clips SET motion_spec = $1, motion_rev = COALESCE(motion_rev, 0) + 1
           WHERE id = $2::uuid"#,
    )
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

/// Samakan `edit_spec.crop_mode` dengan `clip_style.camera.framing` (kecuali gaming).
async fn ensure_style_framing_edit_spec(
    state: &AppState,
    clip_id: &str,
    framing: &str,
) -> Result<i64, String> {
    let allowed = ["crop", "blur_fill", "letterbox", "frame_3x4"];
    if !allowed.contains(&framing) {
        return Ok(0);
    }
    let row = sqlx::query(r#"SELECT edit_spec FROM clips WHERE id = $1::uuid"#)
        .bind(clip_id)
        .fetch_optional(&state.pool)
        .await
        .map_err(|e| e.to_string())?;
    let Some(row) = row else {
        return Ok(0);
    };
    let mut edit_spec: serde_json::Value = row
        .try_get::<Option<serde_json::Value>, _>("edit_spec")
        .ok()
        .flatten()
        .unwrap_or_else(|| json!({}));
    if !edit_spec.is_object() {
        edit_spec = json!({});
    }
    let obj = edit_spec
        .as_object_mut()
        .ok_or_else(|| "edit_spec bukan objek".to_string())?;
    let current = obj.get("crop_mode").and_then(|v| v.as_str()).unwrap_or("");
    if current == framing || current == "gaming" {
        return Ok(0);
    }
    obj.insert("crop_mode".into(), json!(framing));
    let rev_row = sqlx::query(
        r#"UPDATE clips SET edit_spec = $1, edit_rev = COALESCE(edit_rev, 0) + 1
           WHERE id = $2::uuid
           RETURNING edit_rev"#,
    )
    .bind(&edit_spec)
    .bind(clip_id)
    .fetch_one(&state.pool)
    .await
    .map_err(|e| e.to_string())?;
    let edit_rev: i64 = rev_row.get("edit_rev");
    tracing::info!(
        "Framing gaya '{}' diterapkan ke crop_mode klip {} (edit_rev={})",
        framing,
        clip_id,
        edit_rev
    );
    Ok(edit_rev)
}

/// Aktifkan layout Gaming di edit_spec setelah generate motion gaya `gaming`.
/// Mengembalikan `edit_rev` baru.
async fn ensure_gaming_edit_spec(
    state: &AppState,
    clip_id: &str,
    transcript_mode: &str,
    drop_word_idxs: &[i64],
) -> Result<i64, String> {
    let row = sqlx::query(
        r#"SELECT start_s::float8 AS start_s, end_s::float8 AS end_s, edit_spec
           FROM clips WHERE id = $1::uuid"#,
    )
    .bind(clip_id)
    .fetch_optional(&state.pool)
    .await
    .map_err(|e| e.to_string())?;
    let Some(row) = row else {
        return Ok(0);
    };
    let start_s: f64 = row.try_get("start_s").unwrap_or(0.0);
    let end_s: f64 = row.try_get("end_s").unwrap_or(start_s + 30.0);
    let start_ms = (start_s * 1000.0).round() as i64;
    let end_ms = (end_s * 1000.0).round() as i64;
    let mut edit_spec: serde_json::Value = row
        .try_get::<Option<serde_json::Value>, _>("edit_spec")
        .ok()
        .flatten()
        .unwrap_or_else(|| json!({}));
    if !edit_spec.is_object() {
        edit_spec = json!({});
    }
    let obj = edit_spec
        .as_object_mut()
        .ok_or_else(|| "edit_spec bukan objek".to_string())?;
    obj.insert("crop_mode".into(), json!("gaming"));
    let mode = match transcript_mode {
        "with_game" | "game" | "both" => "with_game",
        _ => "gamer_only",
    };
    let mut gl = obj
        .get("gaming_layout")
        .cloned()
        .unwrap_or_else(|| {
            json!({
                "face_frac": 0.38,
                "position": "top",
                "gap_px": 2,
                "border_color": "#3B82F6",
                "swap": false
            })
        });
    if let Some(map) = gl.as_object_mut() {
        map.insert("transcript_mode".into(), json!(mode));
        if mode == "gamer_only" {
            map.insert("drop_word_idxs".into(), json!(drop_word_idxs));
        } else {
            map.remove("drop_word_idxs");
        }
    }
    obj.insert("gaming_layout".into(), gl);
    // Seed angle split full-klip bila belum ada yang menutup hampir seluruh klip.
    let reframe = obj
        .get("reframe")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let dur = (end_ms - start_ms).max(1);
    let has_covering = reframe.iter().any(|a| {
        let split = a.get("layout").and_then(|v| v.as_str()) == Some("split");
        let a0 = a.get("start_ms").and_then(|v| v.as_i64()).unwrap_or(0);
        let a1 = a.get("end_ms").and_then(|v| v.as_i64()).unwrap_or(0);
        split && a0 <= start_ms + 200 && a1 >= end_ms - 200 && (a1 - a0) >= dur * 85 / 100
    });
    if !has_covering {
        let seeded = json!({
            "id": format!("angle_gaming_{}", start_ms),
            "start_ms": start_ms,
            "end_ms": end_ms,
            "layout": "split",
            "x": 0.5,
            "y": 0.36,
            "zoom": 1.9,
            "x2": 0.5,
            "y2": 0.55,
            "zoom2": 1.12
        });
        let mut next: Vec<serde_json::Value> = reframe
            .into_iter()
            .filter(|a| {
                let split = a.get("layout").and_then(|v| v.as_str()) == Some("split");
                let a0 = a.get("start_ms").and_then(|v| v.as_i64()).unwrap_or(0);
                let a1 = a.get("end_ms").and_then(|v| v.as_i64()).unwrap_or(0);
                // Buang split lama yang overlapping besar dengan full-klip.
                !(split && a0 < end_ms && a1 > start_ms && (a1 - a0) > dur / 2)
            })
            .collect();
        next.insert(0, seeded);
        obj.insert("reframe".into(), json!(next));
    }
    let rev_row = sqlx::query(
        r#"UPDATE clips SET edit_spec = $1, edit_rev = COALESCE(edit_rev, 0) + 1
           WHERE id = $2::uuid
           RETURNING edit_rev"#,
    )
    .bind(&edit_spec)
    .bind(clip_id)
    .fetch_one(&state.pool)
    .await
    .map_err(|e| e.to_string())?;
    let edit_rev: i64 = rev_row.get("edit_rev");
    tracing::info!(
        "Gaming layout diterapkan ke edit_spec klip {} (edit_rev={})",
        clip_id,
        edit_rev
    );
    Ok(edit_rev)
}

/// Tulis slot media kosong ke `edit_spec` agar user tinggal generate/isi aset.
async fn merge_asset_slots_into_edit_spec(
    state: &AppState,
    clip_id: &str,
    words: &[clipforge_motion::resolve::WordTimestamp],
    style_id: Option<&str>,
) -> Result<(), String> {
    if words.len() < 4 {
        return Ok(());
    }
    let clip_ms = words.iter().map(|w| w.end_ms).max().unwrap_or(0).max(3000);
    let (slots, engine) = state
        .ai
        .director
        .suggest_broll_for_style(words, clip_ms, 0, style_id)
        .await;
    if slots.is_empty() {
        return Ok(());
    }

    let row = sqlx::query("SELECT start_s::float8 AS start_s, edit_spec FROM clips WHERE id = $1::uuid")
        .bind(clip_id)
        .fetch_optional(&state.pool)
        .await
        .map_err(|e| e.to_string())?;
    let Some(row) = row else {
        return Ok(());
    };
    let clip_start_s: f64 = row.try_get("start_s").unwrap_or(0.0);
    let base_ms = (clip_start_s * 1000.0).round() as u64;
    let mut edit_spec: serde_json::Value = row
        .try_get::<Option<serde_json::Value>, _>("edit_spec")
        .ok()
        .flatten()
        .unwrap_or_else(|| json!({}));

    if !edit_spec.is_object() {
        edit_spec = json!({});
    }
    let edit_obj = edit_spec
        .as_object_mut()
        .ok_or_else(|| "edit_spec bukan objek".to_string())?;
    let segs = edit_obj
        .entry("timeline_segments")
        .or_insert_with(|| json!({}));
    if !segs.is_object() {
        *segs = json!({});
    }
    let segs_obj = segs
        .as_object_mut()
        .ok_or_else(|| "timeline_segments tidak valid".to_string())?;
    let media = segs_obj.entry("media").or_insert_with(|| json!([]));

    let mut list: Vec<serde_json::Value> = media
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|m| {
            // Pertahankan media yang sudah punya file; buang slot kosong lama
            let file = m.get("file").and_then(|f| f.as_str()).unwrap_or("");
            !file.is_empty()
        })
        .collect();

    for (i, s) in slots.iter().enumerate() {
        let start = base_ms + s.start_ms as u64;
        let end = base_ms + s.end_ms as u64;
        let clash = list.iter().any(|m| {
            let a = m.get("start_ms").and_then(|x| x.as_u64()).unwrap_or(0);
            let b = m.get("end_ms").and_then(|x| x.as_u64()).unwrap_or(0);
            start < b && end > a
        });
        if clash {
            continue;
        }
        list.push(json!({
            "id": format!("slot_ai_{i}_{}", s.start_ms),
            "label": format!("AI · {} · {}", s.kind.to_uppercase(), s.visual),
            "file": "",
            "asset_kind": s.kind,
            "mode": s.mode,
            "look": s.look,
            "visual": s.visual,
            "generate_hint": s.generate_hint,
            "query_en": s.query_en,
            "query_local": s.query_local,
            "reason": s.reason,
            "spoken": s.spoken,
            "start_ms": start,
            "end_ms": end,
        }));
    }
    list.sort_by_key(|m| m.get("start_ms").and_then(|x| x.as_u64()).unwrap_or(0));
    *media = json!(list);

    sqlx::query(
        r#"UPDATE clips SET edit_spec = $1, edit_rev = COALESCE(edit_rev, 0) + 1
           WHERE id = $2::uuid"#,
    )
    .bind(&edit_spec)
    .bind(clip_id)
    .execute(&state.pool)
    .await
    .map_err(|e| e.to_string())?;

    tracing::info!(
        "Slot aset kosong klip {}: {} saran ({engine}, style={:?})",
        clip_id,
        slots.len(),
        style_id
    );
    Ok(())
}

/// Kata pengisi bahasa Indonesia/Inggris yang tidak layak jadi label on-screen.
const STOPWORDS: &[&str] = &[
    "yang", "dan", "atau", "ini", "itu", "ada", "akan", "dari", "untuk", "dengan", "pada", "dalam", "kita", "kamu",
    "saya", "aku", "mereka", "dia", "kalau", "jadi", "juga", "tidak", "nggak", "gak", "enggak", "sudah", "udah",
    "bisa", "harus", "lagi", "karena", "sama", "seperti", "tapi", "tetapi", "biar", "supaya", "gitu", "begitu",
    "kayak", "banget", "sih", "dong", "nih", "deh", "lah", "kan", "yaitu", "adalah", "punya", "terus", "lalu",
    "the", "and", "that", "this", "with", "for", "you", "are", "have", "just", "like", "what", "they", "your",
    "orang", "hal", "cara", "bagaimana", "kenapa", "mana", "apa", "siapa", "kapan", "semua", "setiap", "masih",
    "sangat", "lebih", "paling", "hanya", "cuma", "baru", "mau", "ingin", "perlu", "buat", "bikin", "tahu", "tau",
];

/// Kata paling menonjol (huruf kapital, urutan kemunculan) di rentang waktu beat, untuk label & item.
fn salient_words(
    words: &[clipforge_motion::resolve::WordTimestamp],
    start_ms: u32,
    end_ms: u32,
    n: usize,
) -> Vec<String> {
    let mut cands: Vec<(usize, String, usize)> = Vec::new();
    for (i, w) in words.iter().enumerate() {
        if w.start_ms + 50 < start_ms || w.start_ms >= end_ms {
            continue;
        }
        let clean: String = w.word.chars().filter(|c| c.is_alphanumeric()).collect();
        let lower = clean.to_lowercase();
        let numeric = clean.chars().any(|c| c.is_ascii_digit());
        if (!numeric && clean.chars().count() < 4) || STOPWORDS.contains(&lower.as_str()) {
            continue;
        }
        if cands.iter().any(|(_, c, _)| c.to_lowercase() == lower) {
            continue;
        }
        let score = clean.chars().count() + if numeric { 6 } else { 0 };
        cands.push((i, clean.to_uppercase(), score));
    }
    let mut top = cands.clone();
    top.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(&b.0)));
    top.truncate(n);
    top.sort_by_key(|c| c.0);
    top.into_iter().map(|c| c.1).collect()
}

/// Ikon manifest yang paling cocok dengan kata; `fallback` bila tidak ada yang cocok.
fn icon_for_word(word: &str, fallback: &str) -> String {
    const MAP: &[(&[&str], &str)] = &[
        (&["uang", "modal", "duit", "gaji", "rupiah", "rp", "invest", "tabung", "nabung", "harga", "money", "bayar", "cuan", "profit"], "money_stack"),
        (&["naik", "tumbuh", "untung", "return", "hasil", "growth", "majemuk", "bunga", "meningkat"], "chart_growth"),
        (&["turun", "rugi", "jatuh", "loss", "krisis", "bangkrut", "utang", "hutang"], "chart_drop"),
        (&["waktu", "jam", "menit", "tahun", "bulan", "hari", "time", "umur", "usia"], "clock_time"),
        (&["kerja", "kantor", "laptop", "work", "karir", "karier", "kerjaan"], "laptop_work"),
        (&["kuliah", "kampus", "sekolah", "belajar", "pendidikan", "ilmu"], "university"),
        (&["tidur", "istirahat", "malas", "sleep", "rebahan"], "sleeping"),
        (&["sehat", "sakit", "dokter", "kesehatan", "obat"], "medical_health"),
        (&["ide", "solusi", "kreatif", "idea", "inovasi"], "lightbulb_idea"),
        (&["target", "tujuan", "fokus", "goal", "sasaran"], "target_bullseye"),
        (&["rumah", "kpr", "properti", "house", "tanah"], "house"),
        (&["bisnis", "usaha", "toko", "jualan", "dagang", "jual", "shop"], "storefront_shop"),
        (&["sosmed", "hp", "ponsel", "tiktok", "instagram", "scroll", "konten", "youtube"], "smartphone_scroll"),
        (&["menang", "juara", "sukses", "berhasil", "prestasi"], "trophy_winner"),
        (&["salah", "gagal", "keliru", "mitos", "jangan"], "cross_wrong"),
        (&["benar", "betul", "terbukti", "fakta", "pasti"], "check_verified"),
        (&["otak", "pikir", "mindset", "mental", "pola"], "brain_mindset"),
        (&["baca", "buku", "membaca", "reading"], "reading"),
        (&["olahraga", "gym", "latihan", "fisik"], "dumbbell_gym"),
        (&["kopi", "energi", "semangat"], "coffee_energy"),
        (&["game", "main", "hiburan"], "gamepad_play"),
        (&["kerjakeras", "usaha", "berjuang", "konsisten", "disiplin", "effort"], "fire_effort"),
        (&["bahaya", "risiko", "resiko", "waspada", "hati"], "warning_alert"),
        (&["deal", "kerjasama", "partner", "kesepakatan", "kolaborasi"], "deal_handshake"),
    ];
    let lower = word.to_lowercase();
    MAP.iter()
        .find(|(keys, _)| keys.iter().any(|k| lower.contains(k)))
        .map(|(_, icon)| icon.to_string())
        .unwrap_or_else(|| fallback.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn salient_words_come_from_beat_transcript() {
        let w = |word: &str, s: u32| clipforge_motion::resolve::WordTimestamp { word: word.into(), start_ms: s, end_ms: s + 300 };
        let words = vec![w("jadi", 0), w("kalau", 300), w("investasi", 600), w("bunga", 900), w("majemuk,", 1200), w("tidur", 5000)];
        assert_eq!(salient_words(&words, 0, 2000, 3), vec!["INVESTASI", "BUNGA", "MAJEMUK"]);
        assert!(salient_words(&words, 0, 2000, 3).iter().all(|s| s != "JADI"));
        assert_eq!(icon_for_word("INVESTASI", "x"), "money_stack");
        assert_eq!(icon_for_word("MAJEMUK", "x"), "chart_growth");
        assert_eq!(icon_for_word("APAPUN", "x"), "x");
    }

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
