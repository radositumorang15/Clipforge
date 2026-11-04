use async_trait::async_trait;
use clipforge_core::CoreError;
use clipforge_motion::director::{
    Capabilities, ModelProbeClient, ModelRegistry, Role, ThinkingLevel,
};
use std::path::Path;

struct MockProbeClient {
    available_models: Vec<String>,
}

#[async_trait]
impl ModelProbeClient for MockProbeClient {
    async fn list_models(&self, _api_key: &str) -> Result<Vec<String>, CoreError> {
        Ok(self.available_models.clone())
    }

    async fn get_model_info(
        &self,
        model_id: &str,
        _api_key: &str,
    ) -> Result<Capabilities, CoreError> {
        if model_id.contains("flash") {
            Ok(Capabilities {
                supports_response_schema: true,
                supports_system_instruction: true,
                thinking_levels: vec![
                    ThinkingLevel::Low,
                    ThinkingLevel::Medium,
                    ThinkingLevel::High,
                ],
                sampling_params_allowed: false,
                max_output_tokens: 16384,
            })
        } else {
            Ok(Capabilities {
                supports_response_schema: false,
                supports_system_instruction: true,
                thinking_levels: vec![],
                sampling_params_allowed: true,
                max_output_tokens: 8192,
            })
        }
    }
}

#[test]
fn test_load_models_toml_and_resolve() {
    let toml_path = Path::new("../../config/models.toml");
    let fallback_path = Path::new("config/models.toml");
    let registry = if toml_path.exists() {
        ModelRegistry::load_from_path(toml_path).unwrap()
    } else {
        ModelRegistry::load_from_path(fallback_path).unwrap()
    };

    assert_eq!(registry.config.schema, 1);
    assert_eq!(registry.config.defaults.billing_tier, "free");
    assert!(!registry.config.defaults.allow_paid_models);

    // Resolve DirectorPrimary
    let candidates = registry.resolve(Role::DirectorPrimary);
    assert!(
        !candidates.is_empty(),
        "DirectorPrimary harus memiliki kandidat"
    );

    // Pastikan tidak ada model paid_only pada mode free
    for c in &candidates {
        assert_ne!(
            c.model_id, "gemini-4-argon",
            "Model paid-only tidak boleh muncul di tier gratis"
        );
    }

    // Pastikan rule_based selalu ada di akhir rantai
    assert_eq!(
        candidates.last().unwrap().model_id,
        "rule_based",
        "Kandidat terakhir harus rule_based sebagai fallback mutlak"
    );

    // Resolve DirectorPremium pada tier gratis harus kosong
    let premium_candidates = registry.resolve(Role::DirectorPremium);
    assert!(
        premium_candidates.is_empty(),
        "DirectorPremium harus kosong jika belum tier paid"
    );
}

#[test]
fn test_merge_user_config_overrides() {
    let base_toml = r#"
    schema = 1
    [defaults]
    billing_tier = "free"
    allow_paid_models = false
    request_timeout_s = 30
    max_retries = 2
    registry_cache_ttl_h = 24

    [roles.director_primary]
    chain = ["local:qwen", "rule_based"]

    [models."local:qwen"]
    family = "ollama"
    endpoint = "http://127.0.0.1:11434"
    "#;

    let mut registry = ModelRegistry::load_from_str(base_toml).unwrap();

    let user_override = r#"
    [defaults]
    billing_tier = "paid"
    allow_paid_models = true
    request_timeout_s = 60

    [models."custom:cloud"]
    family = "gemini3"
    paid_only = true
    "#;

    registry.merge_user_config(user_override).unwrap();

    assert_eq!(registry.config.defaults.billing_tier, "paid");
    assert!(registry.config.defaults.allow_paid_models);
    assert_eq!(registry.config.defaults.request_timeout_s, 60);
    assert!(registry.config.models.contains_key("custom:cloud"));
}

#[tokio::test]
async fn test_model_probe_and_prefix_resolution() {
    let base_toml = r#"
    schema = 1
    [defaults]
    billing_tier = "free"
    allow_paid_models = false
    request_timeout_s = 30
    max_retries = 2
    registry_cache_ttl_h = 24

    [roles.director_primary]
    chain = ["gemma-4", "rule_based"]

    [models."gemma-4"]
    family = "gemma"
    resolve_by_prefix = "gemma-4"
    "#;

    let mut registry = ModelRegistry::load_from_str(base_toml).unwrap();

    let probe_client = MockProbeClient {
        available_models: vec![
            "models/gemma-4-it-preview".to_string(),
            "models/gemini-3.8-flash".to_string(),
        ],
    };

    registry.probe(&probe_client, "fake-key").await.unwrap();

    // Pastikan prefix ter-resolve otomatis
    assert_eq!(
        registry
            .resolved_prefix_cache
            .get("gemma-4")
            .map(|s| s.as_str()),
        Some("models/gemma-4-it-preview")
    );

    let candidates = registry.resolve(Role::DirectorPrimary);
    assert_eq!(candidates[0].model_id, "models/gemma-4-it-preview");
    assert_eq!(candidates[1].model_id, "rule_based");
}

#[test]
fn test_no_gemini_model_names_in_src_code() {
    // Sesuai Aturan 0.1 #2, Acceptance Criteria G1, & Audit Keamanan Poin 5:
    // Tidak boleh ada string "gemini-" di dalam crates/motion/src, crates/api/src, crates/daemon/src, dan app/lib
    let mut check_dirs = Vec::new();

    // Jalur relatif dari crates/motion atau dari root repo
    let candidate_dirs = [
        ("crates/motion/src", "src"),
        ("crates/api/src", "../../crates/api/src"),
        ("crates/daemon/src", "../../crates/daemon/src"),
        ("app/lib", "../../app/lib"),
    ];

    for (from_root, from_crate) in candidate_dirs {
        let p_root = Path::new(from_root);
        let p_crate = Path::new(from_crate);
        if p_root.exists() {
            check_dirs.push(p_root.to_path_buf());
        } else if p_crate.exists() {
            check_dirs.push(p_crate.to_path_buf());
        }
    }

    assert!(!check_dirs.is_empty(), "Direktori target harus ditemukan");

    let mut found_violations = Vec::new();

    fn check_dir(dir: &Path, violations: &mut Vec<String>) {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    check_dir(&path, violations);
                } else if let Some(ext) = path.extension().and_then(|s| s.to_str()) {
                    if ext == "rs" || ext == "dart" {
                        let content = std::fs::read_to_string(&path).unwrap_or_default();
                        if content.contains("gemini-") {
                            violations.push(path.display().to_string());
                        }
                    }
                }
            }
        }
    }

    for dir in &check_dirs {
        check_dir(dir, &mut found_violations);
    }

    assert!(
        found_violations.is_empty(),
        "Pelanggaran Aturan 0.1 #2 / Audit 5: Ditemukan nama model 'gemini-' di dalam kode sumber: {:?}",
        found_violations
    );
}
