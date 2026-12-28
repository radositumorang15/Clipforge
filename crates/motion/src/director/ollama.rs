use std::time::Duration;

use async_trait::async_trait;
use clipforge_core::CoreError;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tracing::warn;

use super::router::LocalFallbackHandler;
use super::rule_based::RuleBasedDirector;
use super::{CreativeConceptPitch, CreativeDirector, HookTextResult};
use crate::director::repair::RepairManager;
use crate::spec::SemanticMotionPlan;
use crate::validator::MotionValidator;

/// Director lokal menggunakan Ollama (mis. Qwen 2.5) sebagai fallback sebelum rule-based (PRD §4.1).
pub struct OllamaDirector {
    base_url: String,
    model: String,
    client: Client,
    rule_based: RuleBasedDirector,
    /// Bearer token proxy Ollama remote (mode kedua Colab); None = lokal.
    auth_token: Option<String>,
}

/// Sama seperti crates/llm: token hanya untuk Ollama remote non-default.
fn ollama_auth_token_from_env(base_url: &str) -> Option<String> {
    let remote_env = std::env::var("CLIPFORGE_REMOTE_WORKER")
        .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"))
        .unwrap_or(false);
    let host = base_url
        .split("://")
        .nth(1)
        .unwrap_or(base_url)
        .split(['/', ':', '?', '#'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let remote = remote_env || !matches!(host.as_str(), "127.0.0.1" | "localhost" | "::1" | "");
    if !remote {
        return None;
    }
    std::env::var("CLIPFORGE_SIDECAR_TOKEN")
        .ok()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty() && t != "dev_token_clipforge")
}

#[derive(Serialize)]
struct OllamaChatMessage<'a> {
    role: &'a str,
    content: &'a str,
}

#[derive(Serialize)]
struct OllamaChatRequest<'a> {
    model: &'a str,
    messages: Vec<OllamaChatMessage<'a>>,
    stream: bool,
    format: &'a str,
}

#[derive(Deserialize)]
struct OllamaChatResponse {
    message: OllamaMessageContent,
}

#[derive(Deserialize)]
struct OllamaMessageContent {
    content: String,
}

impl OllamaDirector {
    pub fn new(base_url: &str, model: &str) -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(60))
            .build()
            .unwrap_or_else(|_| Client::new());

        Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            model: model.to_string(),
            client,
            rule_based: RuleBasedDirector::new(),
            auth_token: ollama_auth_token_from_env(base_url),
        }
    }

    pub fn default_local() -> Self {
        let model = std::env::var("CLIPFORGE_OLLAMA_MODEL")
            .unwrap_or_else(|_| "qwen2.5:1.5b".to_string());
        let host = std::env::var("CLIPFORGE_OLLAMA_URL")
            .unwrap_or_else(|_| "http://127.0.0.1:11434".to_string());
        Self::new(&host, &model)
    }

    async fn send_chat(&self, system: Option<&str>, user: &str) -> Result<String, CoreError> {
        let url = format!("{}/api/chat", self.base_url);
        let mut messages = Vec::new();
        if let Some(sys) = system {
            messages.push(OllamaChatMessage {
                role: "system",
                content: sys,
            });
        }
        messages.push(OllamaChatMessage {
            role: "user",
            content: user,
        });

        let req = OllamaChatRequest {
            model: &self.model,
            messages,
            stream: false,
            format: "json",
        };

        let mut request = self.client.post(&url);
        if let Some(token) = &self.auth_token {
            request = request.bearer_auth(token);
        }
        let resp = request
            .json(&req)
            .send()
            .await
            .map_err(|e| {
                CoreError::ExternalService(format!("Gagal menghubungi Ollama di {}: {}", url, e))
            })?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(CoreError::ExternalService(format!(
                "Ollama HTTP {}: {}",
                status, body
            )));
        }

        let chat_res: OllamaChatResponse = resp.json().await.map_err(|e| {
            CoreError::ExternalService(format!("Gagal parse respons JSON Ollama: {}", e))
        })?;

        Ok(chat_res.message.content)
    }
}

#[async_trait]
impl LocalFallbackHandler for OllamaDirector {
    async fn execute_local_qwen(
        &self,
        system: Option<&str>,
        user: &str,
    ) -> Result<String, CoreError> {
        self.send_chat(system, user).await
    }

    async fn execute_rule_based(&self, task: &str, user: &str) -> Result<String, CoreError> {
        self.rule_based.execute_task(task, user)
    }
}

#[async_trait]
impl CreativeDirector for OllamaDirector {
    async fn suggest_concepts(
        &self,
        transcript: &str,
    ) -> Result<Vec<CreativeConceptPitch>, CoreError> {
        let system = "Anda sutradara kreatif video pendek. Hasilkan 3 konsep visual pendek dalam JSON array sesuai schema.";
        let user = format!(
            "Berikan 3 konsep visual dari transkrip berikut:\n\"{}\"",
            transcript
        );

        match self.send_chat(Some(system), &user).await {
            Ok(content) => {
                let clean = RepairManager::clean_markdown_json(&content);
                match serde_json::from_str::<Vec<CreativeConceptPitch>>(&clean) {
                    Ok(concepts) => Ok(concepts),
                    Err(e) => {
                        warn!("Gagal parse konsep dari Ollama, fallback ke rule-based: {}", e);
                        self.rule_based.suggest_concepts(transcript).await
                    }
                }
            }
            Err(e) => {
                warn!("Ollama offline atau gagal, fallback ke rule-based: {}", e);
                self.rule_based.suggest_concepts(transcript).await
            }
        }
    }

    async fn generate_motion_plan(
        &self,
        transcript: &str,
        concept_id: Option<&str>,
    ) -> Result<SemanticMotionPlan, CoreError> {
        let system = "Anda sutradara AI ClipForge. Hasilkan SemanticMotionPlan v2 dalam JSON murni.";
        let user = format!(
            "Konsep: {:?}\nTranskrip:\n\"{}\"",
            concept_id.unwrap_or("default"),
            transcript
        );

        match self.send_chat(Some(system), &user).await {
            Ok(content) => {
                let clean = RepairManager::clean_markdown_json(&content);
                match serde_json::from_str::<SemanticMotionPlan>(&clean) {
                    Ok(mut plan) => {
                        plan.director_engine = format!("ollama:{}", self.model);
                        plan.director_tier = "local".to_string();
                        let _ = MotionValidator::sanitize_and_validate(&mut plan, None);
                        Ok(plan)
                    }
                    Err(e) => {
                        warn!("Gagal parse plan dari Ollama, fallback ke rule-based: {}", e);
                        self.rule_based.generate_motion_plan(transcript, concept_id).await
                    }
                }
            }
            Err(e) => {
                warn!("Ollama offline atau gagal, fallback ke rule-based: {}", e);
                self.rule_based.generate_motion_plan(transcript, concept_id).await
            }
        }
    }

    async fn revise_beat(
        &self,
        beat_id: &str,
        instruction: &str,
    ) -> Result<Value, CoreError> {
        let system = "Anda sutradara AI ClipForge. Perbarui beat motion sesuai instruksi pengguna dalam JSON murni.";
        let user = format!("Beat ID: {}\nInstruksi: {}", beat_id, instruction);

        match self.send_chat(Some(system), &user).await {
            Ok(content) => {
                let clean = RepairManager::clean_markdown_json(&content);
                match serde_json::from_str(&clean) {
                    Ok(val) => Ok(val),
                    Err(_) => self.rule_based.revise_beat(beat_id, instruction).await,
                }
            }
            Err(_) => self.rule_based.revise_beat(beat_id, instruction).await,
        }
    }

    async fn generate_hook_text(&self, transcript: &str) -> Result<HookTextResult, CoreError> {
        let system = "Anda copywriter video pendek viral. Buat judul hook singkat (maksimal 6 kata) dalam format JSON {\"hook_headline\": \"...\"}.";
        let user = format!("Transkrip:\n\"{}\"", transcript);

        match self.send_chat(Some(system), &user).await {
            Ok(content) => {
                let clean = RepairManager::clean_markdown_json(&content);
                if let Ok(val) = serde_json::from_str::<Value>(&clean) {
                    let headline = val.get("hook_headline").and_then(|h| h.as_str());
                    if let Some(h) = headline {
                        return Ok(HookTextResult {
                            hook_headline: h.to_string(),
                            director_tier: "local".to_string(),
                            director_engine: format!("ollama:{}", self.model),
                            fallback_trace: vec![],
                            usage: Default::default(),
                        });
                    }
                }
                let mut res = self.rule_based.generate_hook_text(transcript).await?;
                res.director_tier = "local".to_string();
                res.director_engine = format!("ollama:{}", self.model);
                Ok(res)
            }
            Err(_) => self.rule_based.generate_hook_text(transcript).await,
        }
    }
}
