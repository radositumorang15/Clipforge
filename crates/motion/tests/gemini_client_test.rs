use clipforge_motion::director::{
    GeminiClient, GeminiError, GeminiFamilyAdapter, GenerateContentRequest, ModelFamilyAdapter,
};
use serde_json::json;
use std::time::Duration;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[tokio::test]
async fn test_gemini_client_200_ok_and_header_auth() {
    let server = MockServer::start().await;

    let response_body = json!({
        "candidates": [
            {
                "content": {
                    "parts": [
                        { "text": "{\"plan\": \"ok\"}" }
                    ]
                },
                "finishReason": "STOP"
            }
        ],
        "usageMetadata": {
            "promptTokenCount": 120,
            "candidatesTokenCount": 85,
            "thoughtsTokenCount": 200,
            "totalTokenCount": 405
        }
    });

    Mock::given(method("POST"))
        .and(path("/v1beta/models/gemini-3.8-flash:generateContent"))
        .and(header("x-goog-api-key", "secret-test-key-123"))
        .respond_with(ResponseTemplate::new(200).set_body_json(response_body))
        .mount(&server)
        .await;

    let client = GeminiClient::new(Some(&server.uri()), Some(Duration::from_secs(5)));
    let adapter = GeminiFamilyAdapter;
    let req = GenerateContentRequest {
        system_instruction: Some("Role: Director".to_string()),
        user_prompt: "{\"task\": \"test\"}".to_string(),
        response_schema: Some(json!({"type": "object"})),
        max_output_tokens: 4096,
        thinking_level: Some("medium".to_string()),
        sampling_params_allowed: false,
        supports_response_schema: true,
    };

    let res = client
        .generate_content("gemini-3.8-flash", "secret-test-key-123", &req, &adapter)
        .await
        .unwrap();

    assert_eq!(res.text, "{\"plan\": \"ok\"}");
    assert_eq!(res.finish_reason, "STOP");
    assert_eq!(res.prompt_tokens, 120);
    assert_eq!(res.candidates_tokens, 85);
    assert_eq!(res.thoughts_tokens, 200);
    assert_eq!(res.total_tokens, 405);
}

#[tokio::test]
async fn test_gemini_client_body_has_no_forbidden_sampling_params() {
    let adapter = GeminiFamilyAdapter;
    let req = GenerateContentRequest {
        system_instruction: Some("Role: Director".to_string()),
        user_prompt: "{\"task\": \"test\"}".to_string(),
        response_schema: Some(json!({"type": "object"})),
        max_output_tokens: 4096,
        thinking_level: Some("medium".to_string()),
        sampling_params_allowed: false,
        supports_response_schema: true,
    };

    let body = adapter.build_request_body(&req);
    let gen_config = &body["generationConfig"];

    // Aturan §6.2: Dilarang menyertakan parameter ini untuk Gemini 3+
    assert!(gen_config.get("temperature").is_none());
    assert!(gen_config.get("topP").is_none());
    assert!(gen_config.get("topK").is_none());
    assert!(gen_config.get("candidateCount").is_none());
    assert_eq!(gen_config["thinkingConfig"]["thinkingLevel"], "medium");
}

#[tokio::test]
async fn test_gemini_client_status_codes_error_mapping() {
    let server = MockServer::start().await;

    // 400
    Mock::given(method("POST"))
        .and(path("/v1beta/models/m-400:generateContent"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({
            "error": { "message": "Invalid schema" }
        })))
        .mount(&server)
        .await;

    // 401
    Mock::given(method("POST"))
        .and(path("/v1beta/models/m-401:generateContent"))
        .respond_with(ResponseTemplate::new(401).set_body_json(json!({
            "error": { "message": "API key invalid" }
        })))
        .mount(&server)
        .await;

    // 404
    Mock::given(method("POST"))
        .and(path("/v1beta/models/m-404:generateContent"))
        .respond_with(ResponseTemplate::new(404).set_body_json(json!({
            "error": { "message": "Model not found" }
        })))
        .mount(&server)
        .await;

    // 429
    Mock::given(method("POST"))
        .and(path("/v1beta/models/m-429:generateContent"))
        .respond_with(
            ResponseTemplate::new(429)
                .append_header("retry-after", "45")
                .set_body_json(json!({
                    "error": { "message": "Resource exhausted" }
                })),
        )
        .mount(&server)
        .await;

    // 503
    Mock::given(method("POST"))
        .and(path("/v1beta/models/m-503:generateContent"))
        .respond_with(ResponseTemplate::new(503).set_body_json(json!({
            "error": { "message": "Service unavailable" }
        })))
        .mount(&server)
        .await;

    let client = GeminiClient::new(Some(&server.uri()), Some(Duration::from_secs(5)));
    let adapter = GeminiFamilyAdapter;
    let req = GenerateContentRequest {
        system_instruction: None,
        user_prompt: "test".to_string(),
        response_schema: None,
        max_output_tokens: 1024,
        thinking_level: None,
        sampling_params_allowed: false,
        supports_response_schema: false,
    };

    // 400
    let err_400 = client
        .generate_content("m-400", "key", &req, &adapter)
        .await
        .unwrap_err();
    assert!(matches!(err_400, GeminiError::InvalidArgument(_)));

    // 401
    let err_401 = client
        .generate_content("m-401", "key", &req, &adapter)
        .await
        .unwrap_err();
    assert!(matches!(err_401, GeminiError::AuthError(_)));

    // 404
    let err_404 = client
        .generate_content("m-404", "key", &req, &adapter)
        .await
        .unwrap_err();
    assert!(matches!(err_404, GeminiError::NotFound(_)));

    // 429
    let err_429 = client
        .generate_content("m-429", "key", &req, &adapter)
        .await
        .unwrap_err();
    if let GeminiError::RateLimited { retry_after_s, .. } = err_429 {
        assert_eq!(retry_after_s, Some(45));
    } else {
        panic!("Harus menghasilkan GeminiError::RateLimited");
    }

    // 503
    let err_503 = client
        .generate_content("m-503", "key", &req, &adapter)
        .await
        .unwrap_err();
    assert!(matches!(err_503, GeminiError::ServerUnavailable(_)));
}

#[tokio::test]
async fn test_gemini_client_safety_and_max_tokens() {
    let server = MockServer::start().await;

    // MAX_TOKENS
    Mock::given(method("POST"))
        .and(path("/v1beta/models/m-maxtokens:generateContent"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "candidates": [
                {
                    "content": { "parts": [{ "text": "{\"half" }] },
                    "finishReason": "MAX_TOKENS"
                }
            ]
        })))
        .mount(&server)
        .await;

    // SAFETY
    Mock::given(method("POST"))
        .and(path("/v1beta/models/m-safety:generateContent"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "promptFeedback": {
                "blockReason": "SAFETY"
            }
        })))
        .mount(&server)
        .await;

    let client = GeminiClient::new(Some(&server.uri()), Some(Duration::from_secs(5)));
    let adapter = GeminiFamilyAdapter;
    let req = GenerateContentRequest {
        system_instruction: None,
        user_prompt: "test".to_string(),
        response_schema: None,
        max_output_tokens: 1024,
        thinking_level: None,
        sampling_params_allowed: false,
        supports_response_schema: false,
    };

    let err_max = client
        .generate_content("m-maxtokens", "key", &req, &adapter)
        .await
        .unwrap_err();
    assert_eq!(err_max, GeminiError::MaxTokensTruncated);

    let err_safe = client
        .generate_content("m-safety", "key", &req, &adapter)
        .await
        .unwrap_err();
    assert!(matches!(err_safe, GeminiError::BlockedBySafety(_)));
}

#[tokio::test]
async fn test_api_key_not_in_logs_debug_or_errors() {
    let server = MockServer::start().await;
    let secret_key = "super-secret-api-key-xyz-987654321";

    // 401 Unauthorized dari Google
    Mock::given(method("POST"))
        .and(path("/v1beta/models/m-auth-test:generateContent"))
        .and(header("x-goog-api-key", secret_key))
        .respond_with(ResponseTemplate::new(401).set_body_json(json!({
            "error": {
                "code": 401,
                "message": "API key not valid. Please pass a valid API key.",
                "status": "UNAUTHENTICATED"
            }
        })))
        .mount(&server)
        .await;

    let client = GeminiClient::new(Some(&server.uri()), Some(Duration::from_secs(5)));
    let adapter = GeminiFamilyAdapter;
    let req = GenerateContentRequest {
        system_instruction: None,
        user_prompt: "secret leak audit test".to_string(),
        response_schema: None,
        max_output_tokens: 1024,
        thinking_level: None,
        sampling_params_allowed: false,
        supports_response_schema: false,
    };

    let err = client
        .generate_content("m-auth-test", secret_key, &req, &adapter)
        .await
        .unwrap_err();

    // 1. Error Display (to_string) tidak memuat secret key
    let display_err = format!("{}", err);
    assert!(
        !display_err.contains(secret_key),
        "API key bocor di Error Display: {}",
        display_err
    );

    // 2. Error Debug representation tidak memuat secret key
    let debug_err = format!("{:?}", err);
    assert!(
        !debug_err.contains(secret_key),
        "API key bocor di Error Debug: {}",
        debug_err
    );

    // 3. Verifikasi error enum lainnya tidak memuat key
    let simulated_errors = vec![
        GeminiError::InvalidArgument("invalid arg".into()),
        GeminiError::AuthError("unauthorized".into()),
        GeminiError::RateLimited {
            retry_after_s: Some(30),
            message: "too many requests".into(),
        },
        GeminiError::ServerUnavailable("server error".into()),
        GeminiError::Network("connection reset".into()),
        GeminiError::BlockedBySafety("HARM".into()),
        GeminiError::InvalidJson("parse error".into()),
    ];

    for e in simulated_errors {
        assert!(!format!("{}", e).contains(secret_key));
        assert!(!format!("{:?}", e).contains(secret_key));
    }
}
