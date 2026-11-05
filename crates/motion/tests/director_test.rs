use std::sync::{Arc, Mutex};
use std::time::Duration;

use clipforge_motion::director::gemini::client::GeminiClient;
use clipforge_motion::director::gemini::director::GeminiDirector;
use clipforge_motion::director::gemini::limiter::RateLimiter;
use clipforge_motion::director::ollama::OllamaDirector;
use clipforge_motion::director::registry::ModelRegistry;
use clipforge_motion::director::router::DirectorRouter;
use clipforge_motion::director::rule_based::RuleBasedDirector;
use clipforge_motion::director::ResponseCache;
use clipforge_motion::director::CreativeDirector;
use clipforge_motion::spec::{CanvasTheme, CURRENT_SCHEMA_VERSION};

#[tokio::test]
async fn test_rule_based_director_methods() {
    let director = RuleBasedDirector::new();

    // 1. Suggest concepts
    let concepts = director
        .suggest_concepts("Transkrip video uji coba")
        .await
        .expect("Concepts failed");
    assert_eq!(concepts.len(), 3);
    assert_eq!(concepts[0].name, "Clean Studio");

    // 2. Generate motion plan
    let plan = director
        .generate_motion_plan("Transkrip video uji coba", Some("concept_clean_studio"))
        .await
        .expect("Plan failed");
    assert_eq!(plan.schema_version, CURRENT_SCHEMA_VERSION);
    assert_eq!(plan.director_engine, "rule_based");
    assert_eq!(plan.director_tier, "rule_based");
    assert_eq!(plan.canvas_theme, CanvasTheme::ThemeCleanStudio);
    assert_eq!(plan.beats.len(), 6);

    // 3. Revise beat
    let revised = director
        .revise_beat("beat_001", "Ganti font lebih tebal")
        .await
        .expect("Revise beat failed");
    assert_eq!(revised["beat_id"], "beat_001");

    // 4. Generate hook text
    let hook = director
        .generate_hook_text("Cara mudah menghasilkan uang dari internet tanpa modal")
        .await
        .expect("Hook text failed");
    assert!(!hook.hook_headline.is_empty());
    assert_eq!(hook.director_tier, "rule_based");
    assert_eq!(hook.director_engine, "rule_based");
}

#[tokio::test]
async fn test_ollama_offline_fallback_to_rule_based() {
    // Port 65534 pasti offline/tidak ada Ollama
    let ollama = OllamaDirector::new("http://127.0.0.1:65534", "qwen2.5:7b");

    let concepts = ollama
        .suggest_concepts("Ini transkrip audio")
        .await
        .expect("Fallback to rule-based should succeed");
    assert_eq!(concepts.len(), 3);

    let plan = ollama
        .generate_motion_plan("Ini transkrip audio", None)
        .await
        .expect("Fallback to rule-based should succeed");
    assert_eq!(plan.director_tier, "rule_based");

    let hook = ollama
        .generate_hook_text("5 Kebiasaan orang sukses yang jarang diketahui")
        .await
        .expect("Fallback to rule-based hook text should succeed");
    assert!(!hook.hook_headline.is_empty());
}

#[tokio::test]
async fn test_gemini_director_fallback_chain_to_rule_based_when_cloud_offline() {
    // Muat registry konfigurasi standar
    let config_path = std::path::Path::new("../../config/models.toml");
    let fallback_path = std::path::Path::new("config/models.toml");
    let toml_path = if config_path.exists() {
        config_path
    } else {
        fallback_path
    };

    let registry = Arc::new(Mutex::new(
        ModelRegistry::load_from_path(toml_path).expect("Gagal memuat registry"),
    ));

    let client = Arc::new(GeminiClient::new(
        Some("http://127.0.0.1:65534"),
        Some(Duration::from_millis(500)),
    ));
    let limiter = RateLimiter::new();
    let cache = ResponseCache::default();
    let router = Arc::new(DirectorRouter::new(registry, client, limiter, cache));
    let fallback = Arc::new(OllamaDirector::new("http://127.0.0.1:65534", "qwen2.5:7b"));

    // GeminiDirector tanpa API key (None) -> cloud diskip -> Ollama offline -> fallback ke rule_based
    let director = GeminiDirector::with_static_key(router, fallback, None);

    let plan = director
        .generate_motion_plan("Video bicara tentang strategi bisnis 2027", None)
        .await
        .expect("Harus berhasil fallback ke rule_based");

    assert_eq!(plan.director_tier, "rule_based");
    assert_eq!(plan.director_engine, "rule_based");
    assert_eq!(plan.schema_version, CURRENT_SCHEMA_VERSION);
    assert!(!plan.fallback_trace.is_empty());

    let hook = director
        .generate_hook_text("Trik rahasia meningkatkan engagement penonton Shorts")
        .await
        .expect("Harus berhasil menghasilkan hook text");

    assert_eq!(hook.director_tier, "rule_based");
    assert_eq!(hook.director_engine, "rule_based");
    assert!(!hook.hook_headline.is_empty());
}
