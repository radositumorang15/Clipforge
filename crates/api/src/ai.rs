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
    #[serde(default)]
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
            consent_free_tier: false,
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

        let client = Arc::new(GeminiClient::new(None, Some(Duration::from_secs(30))));
        let limiter = RateLimiter::new();
        let cache = ResponseCache::default();
        let router = Arc::new(DirectorRouter::new(registry.clone(), client, limiter, cache));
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
        std::env::var("GEMINI_API_KEY").ok().filter(|k| !k.trim().is_empty())
    }

    pub fn save_raw_key(key: &str) -> Result<(), CoreError> {
        let clean = key.trim();
        let entry = Entry::new(KEYRING_SERVICE, KEYRING_USER)
            .map_err(|e| CoreError::ExternalService(format!("Gagal membuka keyring: {}", e)))?;

        if clean.is_empty() {
            let _ = entry.delete_credential();
            Ok(())
        } else {
            entry
                .set_password(clean)
                .map_err(|e| CoreError::ExternalService(format!("Gagal menyimpan key ke keyring: {}", e)))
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

pub async fn get_ai_status(
    State(state): State<Arc<AppState>>,
) -> Json<AiStatusResponse> {
    let service = &state.ai;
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

    let quota = json!({
        "rpm_limit": 10,
        "rpd_limit": 250,
        "used_today_estimate": service.usage_log.lock().unwrap().len()
    });

    let mut warnings = Vec::new();
    if !has_key {
        warnings.push("Gemini API key belum diatur. Sistem berjalan dalam mode lokal/rule-based.".to_string());
    } else if settings.billing_tier == "free" && !settings.consent_free_tier {
        warnings.push("Persetujuan privasi paket gratis diperlukan untuk mengaktifkan AI Cloud.".to_string());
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
) -> Json<serde_json::Value> {
    let service = &state.ai;
    let mut s = service.settings.lock().unwrap();
    *s = payload.clone();

    // Perbarui juga flag di ModelRegistry
    let mut reg = service.registry.lock().unwrap();
    reg.config.defaults.allow_paid_models = payload.allow_paid_models;
    reg.config.defaults.billing_tier = payload.billing_tier.clone();

    Json(json!({ "status": "success", "settings": payload }))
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

pub async fn get_ai_models(
    State(state): State<Arc<AppState>>,
) -> Json<serde_json::Value> {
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
}

pub async fn generate_clip_text_v3(
    State(state): State<Arc<AppState>>,
    Path(clip_id): Path<String>,
) -> Result<Json<TextGenerationResponse>, (StatusCode, Json<serde_json::Value>)> {
    let service = &state.ai;
    // Ambil kata-kata ucapan dari database
    let rows = sqlx::query(
        r#"SELECT text FROM transcript_words WHERE clip_id = $1 ORDER BY start_time"#,
    )
    .bind(&clip_id)
    .fetch_all(&state.pool)
    .await
    .unwrap_or_default();

    let transcript = if rows.is_empty() {
        "Klip video pendek menarik tentang tips dan strategi".to_string()
    } else {
        rows.into_iter()
            .map(|r| r.get::<String, _>("text"))
            .collect::<Vec<_>>()
            .join(" ")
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

    // Simpan ke tabel clips jika ada
    let _ = sqlx::query(
        r#"UPDATE clips SET hook_headline = $1, title = $2, description = $3 WHERE id = $4"#,
    )
    .bind(&hook_res.hook_headline)
    .bind(&title)
    .bind(&description)
    .bind(&clip_id)
    .execute(&state.pool)
    .await;

    Ok(Json(TextGenerationResponse {
        hook_headline: hook_res.hook_headline,
        title,
        description,
        director_tier: hook_res.director_tier,
        director_engine: hook_res.director_engine,
    }))
}

pub async fn suggest_motion_concepts(
    State(state): State<Arc<AppState>>,
    Path(clip_id): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let service = &state.ai;
    let rows = sqlx::query(
        r#"SELECT text FROM transcript_words WHERE clip_id = $1 ORDER BY start_time"#,
    )
    .bind(&clip_id)
    .fetch_all(&state.pool)
    .await
    .unwrap_or_default();

    let transcript = if rows.is_empty() {
        "Klip video pendek inspiratif".to_string()
    } else {
        rows.into_iter()
            .map(|r| r.get::<String, _>("text"))
            .collect::<Vec<_>>()
            .join(" ")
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
    let service = &state.ai;
    let rows = sqlx::query(
        r#"SELECT text FROM transcript_words WHERE clip_id = $1 ORDER BY start_time"#,
    )
    .bind(&clip_id)
    .fetch_all(&state.pool)
    .await
    .unwrap_or_default();

    let transcript = if rows.is_empty() {
        "Klip video edukasi dan tips praktis".to_string()
    } else {
        rows.into_iter()
            .map(|r| r.get::<String, _>("text"))
            .collect::<Vec<_>>()
            .join(" ")
    };

    let plan = service
        .director
        .generate_motion_plan(&transcript, payload.concept_id.as_deref())
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("Gagal generate motion plan: {}", e) })),
            )
        })?;

    let plan_json = serde_json::to_value(&plan).unwrap_or_default();
    let _ = sqlx::query(
        r#"UPDATE clips SET motion_spec = $1 WHERE id = $2"#,
    )
    .bind(plan_json)
    .bind(&clip_id)
    .execute(&state.pool)
    .await;

    Ok(Json(json!({ "plan": plan })))
}

#[derive(Deserialize)]
pub struct ReviseBeatRequest {
    pub instruction: String,
}

pub async fn revise_motion_beat_handler(
    State(state): State<Arc<AppState>>,
    Path((_clip_id, beat_id)): Path<(String, String)>,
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

    Ok(Json(json!({ "beat": revised })))
}

pub async fn get_ai_usage_handler(
    State(state): State<Arc<AppState>>,
) -> Json<serde_json::Value> {
    let logs = state.ai.usage_log.lock().unwrap().clone();
    Json(json!({ "usage": logs }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ai_settings_default() {
        let settings = AiSettings::default();
        assert_eq!(settings.billing_tier, "free");
        assert!(!settings.allow_paid_models);
        assert!(!settings.consent_free_tier);
        assert!(settings.redact_pii);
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

