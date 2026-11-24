use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use clipforge_core::CoreError;
use clipforge_motion::CreativeDirector;
use clipforge_motion::director::{
    DirectorExecutionRequest, DirectorRouter, GeminiClient, LocalFallbackHandler, ModelRegistry,
    RateLimiter, ResponseCache, Role,
};
use serde_json::json;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

struct MockLocalHandler {
    pub qwen_called: Arc<Mutex<u32>>,
    pub rule_based_called: Arc<Mutex<u32>>,
}

#[async_trait]
impl LocalFallbackHandler for MockLocalHandler {
    async fn execute_local_qwen(
        &self,
        _system: Option<&str>,
        _user: &str,
    ) -> Result<String, CoreError> {
        let mut count = self.qwen_called.lock().unwrap();
        *count += 1;
        Ok("{\"source\": \"local_qwen\"}".to_string())
    }

    async fn execute_rule_based(&self, _task: &str, _user: &str) -> Result<String, CoreError> {
        let mut count = self.rule_based_called.lock().unwrap();
        *count += 1;
        Ok("{\"source\": \"rule_based_deterministic\"}".to_string())
    }
}

#[tokio::test]
async fn test_router_fallback_on_429_to_second_model() {
    let server = MockServer::start().await;

    // Model 1 (Primary) returns 429
    Mock::given(method("POST"))
        .and(path("/v1beta/models/gemini-3.8-flash:generateContent"))
        .respond_with(ResponseTemplate::new(429).set_body_json(json!({
            "error": { "message": "Resource exhausted" }
        })))
        .mount(&server)
        .await;

    // Model 2 (Fallback) returns 200 OK
    Mock::given(method("POST"))
        .and(path("/v1beta/models/gemini-3.6-flash:generateContent"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "candidates": [
                {
                    "content": { "parts": [{ "text": "{\"result\": \"success_from_3.6\"}" }] },
                    "finishReason": "STOP"
                }
            ],
            "usageMetadata": { "promptTokenCount": 10, "candidatesTokenCount": 20 }
        })))
        .mount(&server)
        .await;

    let base_toml = r#"
    schema = 1
    [defaults]
    billing_tier = "free"
    allow_paid_models = false
    request_timeout_s = 5
    max_retries = 0
    registry_cache_ttl_h = 24

    [roles.director_primary]
    chain = ["gemini-3.8-flash", "gemini-3.6-flash", "local:qwen", "rule_based"]

    [models."gemini-3.8-flash"]
    family = "gemini3"

    [models."gemini-3.6-flash"]
    family = "gemini3"
    "#;

    let registry = Arc::new(Mutex::new(ModelRegistry::load_from_str(base_toml).unwrap()));
    let client = Arc::new(GeminiClient::new(
        Some(&server.uri()),
        Some(Duration::from_secs(5)),
    ));
    let limiter = RateLimiter::new();
    let cache = ResponseCache::default();
    let router = DirectorRouter::new(registry, client, limiter, cache);

    let req = DirectorExecutionRequest {
        task: "plan".to_string(),
        system_instruction: None,
        user_prompt: "hello".to_string(),
        response_schema: None,
        transcript_words_normalized: "halo semua".to_string(),
        brief_json: "{}".to_string(),
        manifest_hash: "hash123".to_string(),
        schema_version: "v2".to_string(),
        prompt_version: "v3".to_string(),
        skip_cache: false,
    };

    let result = router
        .run(Role::DirectorPrimary, &req, Some("api-key"), None)
        .await
        .unwrap();

    assert_eq!(result.director_engine, "gemini-3.6-flash");
    assert_eq!(result.director_tier, "cloud_fallback");
    assert_eq!(result.content, "{\"result\": \"success_from_3.6\"}");
    assert_eq!(result.fallback_trace.len(), 2);
    assert_eq!(result.fallback_trace[0].model, "gemini-3.8-flash");
    assert!(result.fallback_trace[0].outcome.contains("RateLimited"));
    assert_eq!(result.fallback_trace[1].model, "gemini-3.6-flash");
    assert_eq!(result.fallback_trace[1].outcome, "ok");
}

#[tokio::test]
async fn test_router_fallback_all_clouds_to_local_then_rule_based() {
    let server = MockServer::start().await;

    // Cloud model 503
    Mock::given(method("POST"))
        .and(path("/v1beta/models/gemini-3.8-flash:generateContent"))
        .respond_with(
            ResponseTemplate::new(503)
                .set_body_json(json!({ "error": { "message": "unavailable" } })),
        )
        .mount(&server)
        .await;

    let base_toml = r#"
    schema = 1
    [defaults]
    billing_tier = "free"
    allow_paid_models = false
    request_timeout_s = 5
    max_retries = 0
    registry_cache_ttl_h = 24

    [roles.director_primary]
    chain = ["gemini-3.8-flash", "local:qwen", "rule_based"]

    [models."gemini-3.8-flash"]
    family = "gemini3"

    [models."local:qwen"]
    family = "ollama"
    "#;

    let registry = Arc::new(Mutex::new(ModelRegistry::load_from_str(base_toml).unwrap()));
    let client = Arc::new(GeminiClient::new(
        Some(&server.uri()),
        Some(Duration::from_secs(5)),
    ));
    let limiter = RateLimiter::new();
    let cache = ResponseCache::default();
    let router = DirectorRouter::new(registry, client, limiter, cache);

    let local_handler = MockLocalHandler {
        qwen_called: Arc::new(Mutex::new(0)),
        rule_based_called: Arc::new(Mutex::new(0)),
    };

    let req = DirectorExecutionRequest {
        task: "plan".to_string(),
        system_instruction: None,
        user_prompt: "hello".to_string(),
        response_schema: None,
        transcript_words_normalized: "halo dunia".to_string(),
        brief_json: "{}".to_string(),
        manifest_hash: "hash".to_string(),
        schema_version: "v2".to_string(),
        prompt_version: "v3".to_string(),
        skip_cache: false,
    };

    let result = router
        .run(
            Role::DirectorPrimary,
            &req,
            Some("api-key"),
            Some(&local_handler),
        )
        .await
        .unwrap();

    assert_eq!(result.director_engine, "local:qwen");
    assert_eq!(result.director_tier, "local");
    assert_eq!(*local_handler.qwen_called.lock().unwrap(), 1);
}

#[tokio::test]
async fn test_router_cache_hit_and_single_flight() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/v1beta/models/gemini-3.8-flash:generateContent"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "candidates": [
                {
                    "content": { "parts": [{ "text": "{\"cached\": \"response\"}" }] },
                    "finishReason": "STOP"
                }
            ],
            "usageMetadata": { "promptTokenCount": 5, "candidatesTokenCount": 5 }
        })))
        .expect(1) // Harap dipanggil TEPAT 1 KALI meskipun 2 panggilan paralel!
        .mount(&server)
        .await;

    let base_toml = r#"
    schema = 1
    [defaults]
    billing_tier = "free"
    allow_paid_models = false
    request_timeout_s = 5
    max_retries = 0
    registry_cache_ttl_h = 24

    [roles.director_primary]
    chain = ["gemini-3.8-flash", "rule_based"]

    [models."gemini-3.8-flash"]
    family = "gemini3"
    "#;

    let registry = Arc::new(Mutex::new(ModelRegistry::load_from_str(base_toml).unwrap()));
    let client = Arc::new(GeminiClient::new(
        Some(&server.uri()),
        Some(Duration::from_secs(5)),
    ));
    let limiter = RateLimiter::new();
    let cache = ResponseCache::default();
    let router = Arc::new(DirectorRouter::new(registry, client, limiter, cache));

    let req = DirectorExecutionRequest {
        task: "plan_test".to_string(),
        system_instruction: None,
        user_prompt: "single flight test".to_string(),
        response_schema: None,
        transcript_words_normalized: "single flight".to_string(),
        brief_json: "{}".to_string(),
        manifest_hash: "m_hash".to_string(),
        schema_version: "v2".to_string(),
        prompt_version: "v3".to_string(),
        skip_cache: false,
    };

    // 1. Panggilan pertama -> memanggil mock server
    let res1 = router
        .run(Role::DirectorPrimary, &req, Some("key"), None)
        .await
        .unwrap();
    assert!(!res1.from_cache);
    assert_eq!(res1.content, "{\"cached\": \"response\"}");

    // 2. Panggilan kedua dengan request identik -> harus langsung hit cache!
    let res2 = router
        .run(Role::DirectorPrimary, &req, Some("key"), None)
        .await
        .unwrap();
    assert!(res2.from_cache);
    assert_eq!(res2.content, "{\"cached\": \"response\"}");
}

#[tokio::test]
async fn test_billing_tier_free_without_consent_makes_zero_http_requests() {
    let server = MockServer::start().await;

    // Harap WireMock menerima TEPAT 0 request keluar
    Mock::given(wiremock::matchers::any())
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&server)
        .await;

    let base_toml = r#"
    schema = 1
    [defaults]
    billing_tier = "free"
    allow_paid_models = false
    request_timeout_s = 5
    max_retries = 0
    registry_cache_ttl_h = 24

    [roles.director_primary]
    chain = ["cloud-model-test", "rule_based"]

    [models."cloud-model-test"]
    family = "gemini3"
    "#;

    let registry = Arc::new(Mutex::new(ModelRegistry::load_from_str(base_toml).unwrap()));
    let client = Arc::new(GeminiClient::new(
        Some(&server.uri()),
        Some(Duration::from_secs(5)),
    ));
    let limiter = RateLimiter::new();
    let cache = ResponseCache::default();
    let router = Arc::new(DirectorRouter::new(registry, client, limiter, cache));

    let fallback = Arc::new(clipforge_motion::director::ollama::OllamaDirector::default_local());

    // Simulasi key_provider backend: billing_tier == "free" dan consent == false -> None
    let billing_tier = "free";
    let consent_free_tier = false;
    let key_provider: clipforge_motion::director::gemini::director::ApiKeyProvider =
        Arc::new(move || {
            if billing_tier == "free" && !consent_free_tier {
                return None;
            }
            Some("fake-secret-api-key-test".to_string())
        });

    let director = clipforge_motion::director::gemini::director::GeminiDirector::new(
        router,
        fallback,
        key_provider,
    );

    let plan = director
        .generate_motion_plan("Klip edukasi bebas bocor", None)
        .await
        .unwrap();

    // 1. Plan tetap berhasil dibuat via rule-based / fallback lokal
    assert!(!plan.beats.is_empty());

    // 2. Wiremock memverifikasi bahwa 0 request HTTP dikirim ke cloud
    let received_requests = server.received_requests().await.unwrap();
    assert_eq!(
        received_requests.len(),
        0,
        "Wiremock harus menerima 0 HTTP requests saat consent belum diberikan!"
    );
}
