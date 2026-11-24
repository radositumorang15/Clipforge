use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use clipforge_core::CoreError;
use rand::Rng;
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use super::cache::ResponseCache;
use super::gemini::adapter::{
    GeminiFamilyAdapter, GemmaFamilyAdapter, GenerateContentRequest, InlineImage,
    ModelFamilyAdapter,
};
use super::gemini::client::GeminiClient;
use super::gemini::errors::GeminiError;
use super::gemini::limiter::RateLimiter;
use super::registry::{ModelRegistry, Role};
use super::{FallbackTraceEntry, UsageMetrics};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DirectorExecutionRequest {
    pub task: String,
    pub system_instruction: Option<String>,
    pub user_prompt: String,
    pub response_schema: Option<serde_json::Value>,
    pub transcript_words_normalized: String,
    pub brief_json: String,
    pub manifest_hash: String,
    pub schema_version: String,
    pub prompt_version: String,
    /// Bila true: jangan baca cache (generate baru tetap memanggil model).
    #[serde(default)]
    pub skip_cache: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DirectorExecutionResult {
    pub content: String,
    pub director_engine: String,
    pub director_tier: String,
    pub fallback_trace: Vec<FallbackTraceEntry>,
    pub usage: UsageMetrics,
    pub from_cache: bool,
}

#[async_trait]
pub trait LocalFallbackHandler: Send + Sync {
    async fn execute_local_qwen(
        &self,
        system: Option<&str>,
        user: &str,
    ) -> Result<String, CoreError>;
    async fn execute_rule_based(&self, task: &str, user: &str) -> Result<String, CoreError>;
}

pub struct DirectorRouter {
    registry: Arc<Mutex<ModelRegistry>>,
    client: Arc<GeminiClient>,
    limiter: RateLimiter,
    cache: ResponseCache,
}

impl DirectorRouter {
    pub fn new(
        registry: Arc<Mutex<ModelRegistry>>,
        client: Arc<GeminiClient>,
        limiter: RateLimiter,
        cache: ResponseCache,
    ) -> Self {
        Self {
            registry,
            client,
            limiter,
            cache,
        }
    }

    /// Menghitung backoff eksponensial dengan jitter (§7.2)
    pub fn calculate_backoff(attempt: u32, retry_after_s: Option<u64>) -> Duration {
        if let Some(s) = retry_after_s {
            return Duration::from_secs(s);
        }
        let base_ms = 500u64;
        let exponential_ms = base_ms.saturating_mul(1 << attempt.min(4));
        let capped_ms = exponential_ms.min(8000);
        let jitter_ms = rand::thread_rng().gen_range(0..250);
        Duration::from_millis(capped_ms + jitter_ms)
    }

    fn cache_key(role: Role, req: &DirectorExecutionRequest) -> String {
        ResponseCache::compute_key(
            &req.task,
            &req.transcript_words_normalized,
            &req.brief_json,
            &req.user_prompt,
            &req.manifest_hash,
            &req.schema_version,
            &req.prompt_version,
            role.as_key(),
        )
    }

    /// Buang respons ter-cache untuk permintaan ini agar panggilan berikutnya ke model lagi.
    pub async fn evict(&self, role: Role, req: &DirectorExecutionRequest) {
        self.cache.remove(&Self::cache_key(role, req)).await;
    }

    /// Menjalankan rantai fallback terurut sesuai peran (§4.1, §7.1)
    pub async fn run(
        &self,
        role: Role,
        req: &DirectorExecutionRequest,
        api_key: Option<&str>,
        local_handler: Option<&dyn LocalFallbackHandler>,
    ) -> Result<DirectorExecutionResult, CoreError> {
        self.run_with_images(role, req, &[], api_key, local_handler)
            .await
    }

    /// Seperti `run`, dengan gambar inline. Bila ada gambar, kandidat lokal
    /// (teks saja) dilewati.
    pub async fn run_with_images(
        &self,
        role: Role,
        req: &DirectorExecutionRequest,
        images: &[InlineImage],
        api_key: Option<&str>,
        local_handler: Option<&dyn LocalFallbackHandler>,
    ) -> Result<DirectorExecutionResult, CoreError> {
        let local_handler = if images.is_empty() { local_handler } else { None };
        let start_time = Instant::now();
        let hard_timeout = match req.task.as_str() {
            "learn_style" => Duration::from_secs(150),
            "generate_motion_plan" => Duration::from_secs(90),
            "suggest_concepts" => Duration::from_secs(30),
            "broll_suggest" | "typo_fix" => Duration::from_secs(60),
            "revise_beat" | "generate_hook_text" => Duration::from_secs(15),
            // Filter caption gaming: jangan nunggu rantai Gemini timeout panjang.
            "gaming_transcript_filter" => Duration::from_secs(12),
            _ => Duration::from_secs(30),
        };

        // 1. Cek cache respons terlebih dahulu (§7.4) — kecuali skip_cache (generate baru).
        let cache_key = Self::cache_key(role, req);

        if req.skip_cache {
            self.cache.remove(&cache_key).await;
            info!(
                "Lewati cache untuk task '{}' peran {:?} (force refresh)",
                req.task, role
            );
        } else if let Some(cached_text) = self.cache.get(&cache_key).await {
            info!("Hit cache untuk task '{}' peran {:?}", req.task, role);
            return Ok(DirectorExecutionResult {
                content: cached_text,
                director_engine: "cache".to_string(),
                director_tier: "cache".to_string(),
                fallback_trace: vec![FallbackTraceEntry {
                    model: "cache".to_string(),
                    outcome: "ok".to_string(),
                }],
                usage: UsageMetrics {
                    prompt_tokens: 0,
                    output_tokens: 0,
                    thought_tokens: 0,
                    latency_ms: start_time.elapsed().as_millis() as u64,
                    est_cost_usd: 0.0,
                },
                from_cache: true,
            });
        }

        // 2. Ambil daftar kandidat terurut dari registry
        let (candidates, max_retries) = {
            let reg = self.registry.lock().unwrap();
            (reg.resolve(role), reg.config.defaults.max_retries)
        };

        if candidates.is_empty() {
            return Err(CoreError::Validation(format!(
                "Tidak ada model yang tersedia untuk peran {:?}",
                role
            )));
        }

        let mut fallback_trace = Vec::new();
        let total_candidates = candidates.len();

        for (idx, candidate) in candidates.iter().enumerate() {
            let is_primary = idx == 0;
            let model_id = &candidate.model_id;

            if start_time.elapsed() >= hard_timeout
                && candidate.family != "ollama"
                && candidate.family != "rule_based"
            {
                fallback_trace.push(FallbackTraceEntry {
                    model: model_id.clone(),
                    outcome: "skipped_deadline_exceeded".to_string(),
                });
                continue;
            }

            // Kasus A: Rule-Based Fallback
            if candidate.family == "rule_based" {
                let Some(handler) = local_handler else {
                    continue;
                };
                match handler
                    .execute_rule_based(&req.task, &req.user_prompt)
                    .await
                {
                    Ok(content) => {
                        fallback_trace.push(FallbackTraceEntry {
                            model: "rule_based".to_string(),
                            outcome: "ok".to_string(),
                        });
                        return Ok(DirectorExecutionResult {
                            content,
                            director_engine: "rule_based".to_string(),
                            director_tier: "rule_based".to_string(),
                            fallback_trace,
                            usage: UsageMetrics {
                                prompt_tokens: 0,
                                output_tokens: 0,
                                thought_tokens: 0,
                                latency_ms: start_time.elapsed().as_millis() as u64,
                                est_cost_usd: 0.0,
                            },
                            from_cache: false,
                        });
                    }
                    Err(e) => {
                        fallback_trace.push(FallbackTraceEntry {
                            model: "rule_based".to_string(),
                            outcome: format!("error: {}", e),
                        });
                        continue;
                    }
                }
            }

            // Kasus B: Local Ollama (Qwen)
            if candidate.family == "ollama" {
                let Some(handler) = local_handler else {
                    continue;
                };
                match handler
                    .execute_local_qwen(req.system_instruction.as_deref(), &req.user_prompt)
                    .await
                {
                    Ok(content) => {
                        fallback_trace.push(FallbackTraceEntry {
                            model: model_id.clone(),
                            outcome: "ok".to_string(),
                        });
                        return Ok(DirectorExecutionResult {
                            content,
                            director_engine: model_id.clone(),
                            director_tier: "local".to_string(),
                            fallback_trace,
                            usage: UsageMetrics {
                                prompt_tokens: 0,
                                output_tokens: 0,
                                thought_tokens: 0,
                                latency_ms: start_time.elapsed().as_millis() as u64,
                                est_cost_usd: 0.0,
                            },
                            from_cache: false,
                        });
                    }
                    Err(e) => {
                        warn!("Ollama lokal gagal untuk {}: {}", model_id, e);
                        fallback_trace.push(FallbackTraceEntry {
                            model: model_id.clone(),
                            outcome: format!("error: {}", e),
                        });
                        continue;
                    }
                }
            }

            // Kasus C: Cloud Gemini / Gemma
            let Some(key) = api_key.filter(|k| !k.trim().is_empty()) else {
                fallback_trace.push(FallbackTraceEntry {
                    model: model_id.clone(),
                    outcome: "skipped_no_api_key".to_string(),
                });
                continue;
            };

            // Periksa circuit breaker
            if self.limiter.is_circuit_open(model_id) {
                fallback_trace.push(FallbackTraceEntry {
                    model: model_id.clone(),
                    outcome: "circuit_open_cooldown".to_string(),
                });
                continue;
            }

            // Gunakan quota model dari registry; fallback ke nilai konservatif bila config kosong.
            let rpm = if candidate.rpm == 0 { 10 } else { candidate.rpm };
            let rpd = if candidate.rpd == 0 { 250 } else { candidate.rpd };
            if let Err(e) = self.limiter.check_and_acquire(model_id, rpm, rpd) {
                fallback_trace.push(FallbackTraceEntry {
                    model: model_id.clone(),
                    outcome: format!("rate_limited: {}", e),
                });
                continue;
            }

            let adapter: Box<dyn ModelFamilyAdapter> = if candidate.family == "gemma" {
                Box::new(GemmaFamilyAdapter)
            } else {
                Box::new(GeminiFamilyAdapter)
            };

            // Analisis gambar cukup dengan thinking rendah; thinking tinggi + banyak frame sering timeout.
            let mut thinking = if images.is_empty() {
                candidate.default_thinking.clone()
            } else {
                candidate.default_thinking.as_ref().map(|_| "low".to_string())
            };
            let mut attempt = 0;
            let mut last_error_outcome = String::new();

            while attempt <= max_retries {
                let call_req = GenerateContentRequest {
                    system_instruction: req.system_instruction.clone(),
                    user_prompt: req.user_prompt.clone(),
                    response_schema: req.response_schema.clone(),
                    max_output_tokens: candidate.max_output_tokens,
                    thinking_level: thinking.clone(),
                    sampling_params_allowed: candidate.sampling_params_allowed,
                    supports_response_schema: candidate.supports_response_schema,
                };

                let remaining = hard_timeout.saturating_sub(start_time.elapsed());
                if remaining.is_zero() {
                    last_error_outcome = "deadline_exceeded".to_string();
                    break;
                }
                // Sisakan waktu untuk kandidat cloud berikutnya bila model ini lambat
                let has_next_cloud = candidates[idx + 1..]
                    .iter()
                    .any(|c| c.family != "ollama" && c.family != "rule_based");
                let per_call = if has_next_cloud {
                    remaining.min(hard_timeout * 3 / 5)
                } else {
                    remaining
                };

                let result = tokio::time::timeout(
                    per_call,
                    self.client.generate_content_with_images(
                        model_id,
                        key,
                        &call_req,
                        adapter.as_ref(),
                        images,
                    ),
                )
                .await
                .unwrap_or(Err(GeminiError::Timeout));

                match result
                {
                    Ok(resp) => {
                        self.limiter.record_success(model_id);
                        fallback_trace.push(FallbackTraceEntry {
                            model: model_id.clone(),
                            outcome: "ok".to_string(),
                        });

                        // Simpan ke cache
                        self.cache.put(&cache_key, resp.text.clone()).await;

                        let tier = if candidate.family == "gemma" {
                            "gemma".to_string()
                        } else if is_primary {
                            "cloud_primary".to_string()
                        } else {
                            "cloud_fallback".to_string()
                        };

                        return Ok(DirectorExecutionResult {
                            content: resp.text,
                            director_engine: model_id.clone(),
                            director_tier: tier,
                            fallback_trace,
                            usage: UsageMetrics {
                                prompt_tokens: resp.prompt_tokens,
                                output_tokens: resp.candidates_tokens,
                                thought_tokens: resp.thoughts_tokens,
                                latency_ms: start_time.elapsed().as_millis() as u64,
                                est_cost_usd: 0.0,
                            },
                            from_cache: false,
                        });
                    }
                    Err(e) => {
                        warn!("Gemini API call failed for model {}: {:?}", model_id, e);
                        self.limiter.record_failure(model_id);
                        last_error_outcome = format!("{:?}", e);

                        // Aturan §7.1: AuthError (401/403) -> hentikan seluruh cloud, langsung ke lokal/rule_based
                        if e.is_auth_failure() {
                            warn!(
                                "API Key invalid/unauthorized ({}). Menghentikan cloud chain.",
                                e
                            );
                            fallback_trace.push(FallbackTraceEntry {
                                model: model_id.clone(),
                                outcome: "auth_failed".to_string(),
                            });
                            break;
                        }

                        // Model tidak ditemukan (404) -> jangan retry, lanjut kandidat berikutnya
                        if matches!(e, GeminiError::NotFound(_)) {
                            fallback_trace.push(FallbackTraceEntry {
                                model: model_id.clone(),
                                outcome: "not_found_404".to_string(),
                            });
                            break;
                        }

                        // Terpotong batas token -> coba sekali lagi dengan thinkingLevel diturunkan (§7.1)
                        if matches!(e, GeminiError::MaxTokensTruncated)
                            && thinking != Some("low".to_string())
                        {
                            thinking = Some("low".to_string());
                            attempt += 1;
                            continue;
                        }

                        // Diblokir kebijakan keselamatan -> jangan retry, lanjut ke lokal
                        if matches!(e, GeminiError::BlockedBySafety(_)) {
                            fallback_trace.push(FallbackTraceEntry {
                                model: model_id.clone(),
                                outcome: "blocked_by_safety".to_string(),
                            });
                            break;
                        }

                        // Kuota habis / overload / timeout: bila masih ada kandidat cloud lain, langsung
                        // pindah dan istirahatkan model ini agar generate berikutnya tidak menunggunya lagi.
                        if has_next_cloud && e.is_retryable() {
                            let cooldown = match &e {
                                GeminiError::RateLimited { retry_after_s, .. } => {
                                    Duration::from_secs(retry_after_s.unwrap_or(300).clamp(30, 3600))
                                }
                                GeminiError::Timeout => Duration::from_secs(120),
                                _ => Duration::from_secs(60),
                            };
                            self.limiter.trip(model_id, cooldown);
                            break;
                        }
                        let retry_limit = if e.is_timeout() { 1 } else { max_retries };
                        if e.is_retryable() && attempt < retry_limit {
                            let retry_after =
                                if let GeminiError::RateLimited { retry_after_s, .. } = e {
                                    retry_after_s
                                } else {
                                    None
                                };
                            let backoff = Self::calculate_backoff(attempt, retry_after);
                            tokio::time::sleep(backoff).await;
                            attempt += 1;
                        } else {
                            break;
                        }
                    }
                }
            }

            fallback_trace.push(FallbackTraceEntry {
                model: model_id.clone(),
                outcome: last_error_outcome,
            });
        }

        Err(CoreError::ExternalService(format!(
            "Semua {} kandidat model gagal dijalankan. Trace: {:?}",
            total_candidates, fallback_trace
        )))
    }
}
