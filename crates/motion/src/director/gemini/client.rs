use std::time::Duration;

use async_trait::async_trait;
use clipforge_core::CoreError;
use reqwest::{Client, StatusCode, header};
use serde_json::Value;
use tracing::debug;

use super::adapter::{GenerateContentRequest, InlineImage, ModelFamilyAdapter, attach_images};
use super::errors::GeminiError;
use crate::director::capabilities::{Capabilities, ThinkingLevel};
use crate::director::registry::ModelProbeClient;

const DEFAULT_BASE_URL: &str = "https://generativelanguage.googleapis.com";

/// "Please retry in 57m0.31s" / "retry in 12.5s" dari pesan 429 (header Retry-After sering kosong).
fn parse_retry_in(msg: &str) -> Option<u64> {
    let rest = &msg[msg.find("retry in ")? + "retry in ".len()..];
    let token = rest.split(|c: char| c.is_whitespace() || c == ',').next()?.trim_end_matches('.');
    let (mut secs, mut num) = (0.0f64, String::new());
    for c in token.chars() {
        match c {
            '0'..='9' | '.' => num.push(c),
            'h' | 'm' | 's' => {
                let v: f64 = num.parse().ok()?;
                secs += v * match c { 'h' => 3600.0, 'm' => 60.0, _ => 1.0 };
                num.clear();
            }
            _ => return None,
        }
    }
    (secs > 0.0).then(|| secs.ceil() as u64)
}

#[cfg(test)]
mod retry_in_tests {
    use super::parse_retry_in;

    #[test]
    fn parses_google_retry_hint() {
        assert_eq!(parse_retry_in("limit exceeded.\nPlease retry in 57m0.315425843s."), Some(3421));
        assert_eq!(parse_retry_in("Please retry in 12.5s."), Some(13));
        assert_eq!(parse_retry_in("no hint"), None);
    }
}

#[derive(Debug, Clone)]
pub struct GeminiResponse {
    pub text: String,
    pub finish_reason: String,
    pub prompt_tokens: u32,
    pub candidates_tokens: u32,
    pub thoughts_tokens: u32,
    pub total_tokens: u32,
}

pub struct GeminiClient {
    client: Client,
    base_url: String,
}

impl GeminiClient {
    pub fn new(base_url: Option<&str>, timeout: Option<Duration>) -> Self {
        let to = timeout.unwrap_or(Duration::from_secs(90));
        let client = Client::builder()
            .timeout(to)
            .build()
            .unwrap_or_else(|_| Client::new());

        let url = base_url
            .map(|s| s.trim_end_matches('/').to_string())
            .unwrap_or_else(|| DEFAULT_BASE_URL.to_string());

        Self {
            client,
            base_url: url,
        }
    }

    /// Mengirim permintaan generateContent ke Google Gemini REST API (§6.1, §6.2)
    pub async fn generate_content(
        &self,
        model_id: &str,
        api_key: &str,
        req: &GenerateContentRequest,
        adapter: &dyn ModelFamilyAdapter,
    ) -> Result<GeminiResponse, GeminiError> {
        self.generate_content_with_images(model_id, api_key, req, adapter, &[])
            .await
    }

    /// Sama seperti `generate_content`, dengan gambar inline tambahan (multimodal).
    pub async fn generate_content_with_images(
        &self,
        model_id: &str,
        api_key: &str,
        req: &GenerateContentRequest,
        adapter: &dyn ModelFamilyAdapter,
        images: &[InlineImage],
    ) -> Result<GeminiResponse, GeminiError> {
        let clean_model_id = model_id.trim_start_matches("models/");
        let url = format!(
            "{}/v1beta/models/{}:generateContent",
            self.base_url, clean_model_id
        );

        let mut body = adapter.build_request_body(req);
        attach_images(&mut body, images);

        debug!(
            "Calling Gemini generateContent for model: {} (url: {})",
            clean_model_id, url
        );

        let res = self
            .client
            .post(&url)
            .header("x-goog-api-key", api_key)
            .header(header::CONTENT_TYPE, "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| {
                if e.is_timeout() {
                    GeminiError::Timeout
                } else {
                    GeminiError::Network(e.to_string())
                }
            })?;

        let status = res.status();
        let retry_after_s = res
            .headers()
            .get("retry-after")
            .and_then(|h| h.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok());

        let text = res
            .text()
            .await
            .map_err(|e| GeminiError::Network(format!("Gagal membaca body respons: {}", e)))?;

        if !status.is_success() {
            return Err(Self::map_http_error(status, retry_after_s, &text));
        }

        Self::parse_response(&text)
    }

    fn map_http_error(status: StatusCode, retry_after_s: Option<u64>, body: &str) -> GeminiError {
        let msg = match serde_json::from_str::<Value>(body) {
            Ok(v) => v["error"]["message"].as_str().unwrap_or(body).to_string(),
            Err(_) => body.to_string(),
        };

        match status {
            StatusCode::BAD_REQUEST => GeminiError::InvalidArgument(msg),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => GeminiError::AuthError(msg),
            StatusCode::NOT_FOUND => GeminiError::NotFound(msg),
            StatusCode::TOO_MANY_REQUESTS => GeminiError::RateLimited {
                retry_after_s: retry_after_s.or_else(|| parse_retry_in(&msg)),
                message: msg,
            },
            StatusCode::INTERNAL_SERVER_ERROR | StatusCode::SERVICE_UNAVAILABLE => {
                GeminiError::ServerUnavailable(msg)
            }
            _ => GeminiError::Network(format!("HTTP {}: {}", status, msg)),
        }
    }

    fn parse_response(body_str: &str) -> Result<GeminiResponse, GeminiError> {
        let json: Value = serde_json::from_str(body_str)
            .map_err(|e| GeminiError::InvalidJson(format!("JSON parsing error: {}", e)))?;

        // 1. Cek promptFeedback blockReason
        if let Some(block_reason) = json["promptFeedback"]["blockReason"].as_str() {
            return Err(GeminiError::BlockedBySafety(block_reason.to_string()));
        }

        let candidates = json["candidates"].as_array().ok_or_else(|| {
            GeminiError::InvalidJson("Field 'candidates' tidak ditemukan".to_string())
        })?;

        if candidates.is_empty() {
            return Err(GeminiError::InvalidJson(
                "Array candidates kosong".to_string(),
            ));
        }

        let candidate = &candidates[0];
        let finish_reason = candidate["finishReason"]
            .as_str()
            .unwrap_or("STOP")
            .to_string();

        if finish_reason == "SAFETY" {
            return Err(GeminiError::BlockedBySafety(
                "candidate safety violation".to_string(),
            ));
        }
        if finish_reason == "MAX_TOKENS" {
            return Err(GeminiError::MaxTokensTruncated);
        }

        // Gabungkan seluruh part teks
        let mut full_text = String::new();
        if let Some(parts) = candidate["content"]["parts"].as_array() {
            for part in parts {
                if let Some(t) = part["text"].as_str() {
                    full_text.push_str(t);
                }
            }
        }

        // Usage metadata (§6.3)
        let usage = &json["usageMetadata"];
        let prompt_tokens = usage["promptTokenCount"].as_u64().unwrap_or(0) as u32;
        let candidates_tokens = usage["candidatesTokenCount"].as_u64().unwrap_or(0) as u32;
        let thoughts_tokens = usage["thoughtsTokenCount"].as_u64().unwrap_or(0) as u32;
        let total_tokens = usage["totalTokenCount"].as_u64().unwrap_or(0) as u32;

        Ok(GeminiResponse {
            text: full_text,
            finish_reason,
            prompt_tokens,
            candidates_tokens,
            thoughts_tokens,
            total_tokens,
        })
    }
}

#[async_trait]
impl ModelProbeClient for GeminiClient {
    async fn list_models(&self, api_key: &str) -> Result<Vec<String>, CoreError> {
        let url = format!("{}/v1beta/models", self.base_url);
        let res = self
            .client
            .get(&url)
            .header("x-goog-api-key", api_key)
            .send()
            .await
            .map_err(|e| {
                CoreError::ExternalService(format!("models.list request failed: {}", e))
            })?;

        if !res.status().is_success() {
            let status = res.status();
            let err_text = res.text().await.unwrap_or_default();
            return Err(CoreError::ExternalService(format!(
                "models.list failed with HTTP {}: {}",
                status, err_text
            )));
        }

        let data: Value = res
            .json()
            .await
            .map_err(|e| CoreError::ExternalService(format!("models.list invalid JSON: {}", e)))?;

        let mut models = Vec::new();
        if let Some(arr) = data["models"].as_array() {
            for item in arr {
                if let Some(name) = item["name"].as_str() {
                    models.push(name.to_string());
                }
            }
        }
        Ok(models)
    }

    async fn get_model_info(
        &self,
        model_id: &str,
        api_key: &str,
    ) -> Result<Capabilities, CoreError> {
        let clean_id = model_id.trim_start_matches("models/");
        let url = format!("{}/v1beta/models/{}", self.base_url, clean_id);

        let res = self
            .client
            .get(&url)
            .header("x-goog-api-key", api_key)
            .send()
            .await
            .map_err(|e| CoreError::ExternalService(format!("models.get failed: {}", e)))?;

        if !res.status().is_success() {
            let status = res.status();
            return Err(CoreError::ExternalService(format!(
                "models.get failed: HTTP {}",
                status
            )));
        }

        let data: Value = res
            .json()
            .await
            .map_err(|e| CoreError::ExternalService(format!("models.get invalid JSON: {}", e)))?;

        let max_output_tokens = data["outputTokenLimit"].as_u64().unwrap_or(8192) as u32;

        // Cek kemampuan berdasarkan nama dan metode yang dilaporkan
        let is_gemini = clean_id.contains("gemini");
        Ok(Capabilities {
            supports_response_schema: is_gemini,
            supports_system_instruction: true,
            thinking_levels: if is_gemini {
                vec![
                    ThinkingLevel::Low,
                    ThinkingLevel::Medium,
                    ThinkingLevel::High,
                ]
            } else {
                vec![]
            },
            sampling_params_allowed: !is_gemini,
            max_output_tokens,
        })
    }
}
