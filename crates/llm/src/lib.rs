use async_trait::async_trait;
use clipforge_core::CoreError;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HookEvaluation {
    pub hook: f32,
    pub punchline: f32,
    pub climax: f32,
    pub standalone: f32,
    pub reason: String,
}

impl HookEvaluation {
    /// PRD Bagian 18.3: text_hook = 0.4 hook + 0.2 punchline + 0.2 climax + 0.2 standalone
    pub fn composite_text_hook(&self) -> f32 {
        (0.4 * self.hook) + (0.2 * self.punchline) + (0.2 * self.climax) + (0.2 * self.standalone)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipMetadata {
    pub title: String,
    pub description: String,
    pub hashtags: Vec<String>,
    pub hook_headline: Option<String>,
}

#[async_trait]
pub trait Llm: Send + Sync {
    async fn evaluate_hook(
        &self,
        transcript_segment: &str,
        language: &str,
    ) -> Result<HookEvaluation, CoreError>;

    async fn generate_metadata(
        &self,
        transcript_segment: &str,
        language: &str,
        platform: &str,
        max_title_len: usize,
    ) -> Result<ClipMetadata, CoreError>;

    async fn unload_model(&self) -> Result<(), CoreError>;
}

pub struct OllamaLlm {
    client: Client,
    base_url: String,
    model: String,
}

impl OllamaLlm {
    pub fn new(base_url: &str, model: &str) -> Self {
        Self {
            client: Client::new(),
            base_url: base_url.trim_end_matches('/').to_string(),
            model: model.to_string(),
        }
    }
}

#[derive(Serialize)]
struct OllamaGenerateRequest<'a> {
    model: &'a str,
    prompt: &'a str,
    stream: bool,
    format: serde_json::Value,
    options: serde_json::Value,
    keep_alive: Option<i32>,
}

#[derive(Deserialize)]
struct OllamaGenerateResponse {
    response: String,
}

#[async_trait]
impl Llm for OllamaLlm {
    async fn evaluate_hook(
        &self,
        transcript_segment: &str,
        language: &str,
    ) -> Result<HookEvaluation, CoreError> {
        let prompt = format!(
            "Peran: editor video pendek.\nTugas: nilai potongan transkrip ini sebagai kandidat klip.\nBahasa transkrip: {}\nTranskrip:\n{}\nBeri skor 0.0 sampai 1.0 untuk:\n- hook: kalimat pembuka yang menarik perhatian\n- punchline: ada kesimpulan atau kejutan\n- climax: momen puncak emosi atau informasi\n- standalone: bisa dipahami tanpa menonton video penuh\nJawab hanya JSON sesuai skema. reason: satu kalimat, maksimal 120 karakter, bahasa Indonesia.",
            language, transcript_segment
        );

        let json_schema = serde_json::json!({
            "type": "object",
            "properties": {
                "hook": { "type": "number", "minimum": 0, "maximum": 1 },
                "punchline": { "type": "number", "minimum": 0, "maximum": 1 },
                "climax": { "type": "number", "minimum": 0, "maximum": 1 },
                "standalone": { "type": "number", "minimum": 0, "maximum": 1 },
                "reason": { "type": "string", "maxLength": 120 }
            },
            "required": ["hook", "punchline", "climax", "standalone", "reason"]
        });

        // Coba panggil dengan satu kali retry jika parsing JSON gagal (PRD Bagian 18.3, FR-61)
        for attempt in 1..=2 {
            let req = OllamaGenerateRequest {
                model: &self.model,
                prompt: &prompt,
                stream: false,
                format: json_schema.clone(),
                options: serde_json::json!({
                    "temperature": 0.2,
                    "num_ctx": 4096,
                    "num_gpu": 0
                }),
                keep_alive: Some(300), // Keep warm during batch
            };

            let res = self
                .client
                .post(format!("{}/api/generate", self.base_url))
                .json(&req)
                .send()
                .await
                .map_err(|e| {
                    CoreError::ExternalService(format!("Ollama connection error: {}", e))
                })?;

            if !res.status().is_success() {
                let err_text = res.text().await.unwrap_or_default();
                return Err(CoreError::ExternalService(format!(
                    "Ollama error status: {}",
                    err_text
                )));
            }

            let resp_body: OllamaGenerateResponse = res.json().await.map_err(|e| {
                CoreError::ExternalService(format!("Failed to parse Ollama response: {}", e))
            })?;

            match serde_json::from_str::<HookEvaluation>(&resp_body.response) {
                Ok(eval) => return Ok(eval),
                Err(e) if attempt == 1 => {
                    warn!("Ollama response invalid JSON on attempt 1, retrying: {}", e);
                    continue;
                }
                Err(e) => {
                    return Err(CoreError::Validation(format!(
                        "Ollama structured output failed after retry: {}",
                        e
                    )));
                }
            }
        }

        Err(CoreError::Validation("Ollama evaluation failed".into()))
    }

    async fn generate_metadata(
        &self,
        transcript_segment: &str,
        language: &str,
        platform: &str,
        max_title_len: usize,
    ) -> Result<ClipMetadata, CoreError> {
        let prompt = format!(
            "Buat metadata video pendek untuk platform {}.\nBahasa: {}\nBatas judul: maksimal {} karakter.\nTranskrip:\n{}\nKeluarkan JSON dengan title, description, hashtags (3-5 buah), hook_headline (maksimal 6 kata).",
            platform, language, max_title_len, transcript_segment
        );

        let json_schema = serde_json::json!({
            "type": "object",
            "properties": {
                "title": { "type": "string" },
                "description": { "type": "string" },
                "hashtags": { "type": "array", "items": { "type": "string" } },
                "hook_headline": { "type": "string" }
            },
            "required": ["title", "description", "hashtags"]
        });

        let req = OllamaGenerateRequest {
            model: &self.model,
            prompt: &prompt,
            stream: false,
            format: json_schema,
            options: serde_json::json!({
                "temperature": 0.4,
                "num_gpu": 0
            }),
            keep_alive: Some(300),
        };

        let res = self
            .client
            .post(format!("{}/api/generate", self.base_url))
            .json(&req)
            .send()
            .await
            .map_err(|e| CoreError::ExternalService(format!("Ollama connection error: {}", e)))?;

        let status = res.status();
        if !status.is_success() {
            let err_text = res.text().await.unwrap_or_default();
            warn!("Ollama HTTP {} error: {}", status, err_text);
            return Err(CoreError::ExternalService(format!("Ollama HTTP error: {}", err_text)));
        }

        let resp_body: OllamaGenerateResponse = res.json().await.map_err(|e| {
            CoreError::ExternalService(format!("Failed to parse Ollama response: {}", e))
        })?;

        let meta: ClipMetadata = serde_json::from_str(&resp_body.response)
            .map_err(|e| CoreError::Validation(format!("Invalid metadata JSON: {}", e)))?;

        Ok(meta)
    }

    /// PRD Bagian 18.2: Bebaskan VRAM segera dengan keep_alive = 0
    async fn unload_model(&self) -> Result<(), CoreError> {
        info!("Unloading Ollama model {} from VRAM...", self.model);
        let req = OllamaGenerateRequest {
            model: &self.model,
            prompt: "",
            stream: false,
            format: serde_json::Value::Null,
            options: serde_json::json!({}),
            keep_alive: Some(0),
        };

        let _ = self
            .client
            .post(format!("{}/api/generate", self.base_url))
            .json(&req)
            .send()
            .await;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hook_evaluation_score() {
        let eval = HookEvaluation {
            hook: 0.8,
            punchline: 0.5,
            climax: 0.9,
            standalone: 0.7,
            reason: "Menarik dan klimaks kuat".into(),
        };

        // 0.4*0.8 + 0.2*0.5 + 0.2*0.9 + 0.2*0.7 = 0.32 + 0.1 + 0.18 + 0.14 = 0.74
        let score = eval.composite_text_hook();
        assert!((score - 0.74).abs() < 1e-4);
    }
}
