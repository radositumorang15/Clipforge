use async_trait::async_trait;
use clipforge_core::CoreError;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tracing::{info, warn};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HookEvaluation {
    pub hook: f32,
    pub punchline: f32,
    pub climax: f32,
    pub standalone: f32,
    #[serde(default)]
    pub conclusion: Option<f32>,
    #[serde(default)]
    pub topic_fit: Option<f32>,
    pub reason: String,
    #[serde(default)]
    pub title: Option<String>,
}

impl HookEvaluation {
    /// PRD Bagian 7: Menghitung skor gabungan teks hook dengan pengali tujuan video
    pub fn composite_text_hook(&self) -> f32 {
        self.composite_text_hook_with_goal(1.0)
    }

    pub fn composite_text_hook_with_goal(&self, goal_multiplier: f32) -> f32 {
        let fit = self.topic_fit.unwrap_or(0.5);
        let base = (0.35 * self.hook)
            + (0.20 * self.punchline)
            + (0.15 * self.climax)
            + (0.15 * self.standalone)
            + (0.15 * fit);
        (base * goal_multiplier).clamp(0.0, 1.0)
    }

    pub fn is_valid(&self) -> bool {
        let scores = [
            self.hook,
            self.punchline,
            self.climax,
            self.standalone,
            self.conclusion.unwrap_or(0.5),
            self.topic_fit.unwrap_or(0.5),
        ];
        scores.iter().all(|s| s.is_finite() && (0.0..=1.0).contains(s))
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

    async fn evaluate_window_text(
        &self,
        transcript_segment: &str,
        brief_context: &str,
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
    /// Bearer token proxy Ollama remote (mode kedua Colab); None = lokal.
    auth_token: Option<String>,
}

/// Token auth Ollama dari env: hanya bila mode remote aktif
/// (CLIPFORGE_REMOTE_WORKER=1 atau CLIPFORGE_OLLAMA_URL non-localhost)
/// dan CLIPFORGE_SIDECAR_TOKEN terisi non-default.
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

impl OllamaLlm {
    pub fn new(base_url: &str, model: &str) -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(120))
            .build()
            .unwrap_or_else(|_| Client::new());

        Self {
            client,
            base_url: base_url.trim_end_matches('/').to_string(),
            model: model.to_string(),
            auth_token: ollama_auth_token_from_env(base_url),
        }
    }

    fn post_generate(&self) -> reqwest::RequestBuilder {
        let req = self.client.post(format!("{}/api/generate", self.base_url));
        match &self.auth_token {
            Some(token) => req.bearer_auth(token),
            None => req,
        }
    }

    /// Metadata untuk klip aksi (gaming/olahraga) yang minim/tidak ada transkrip di jendela.
    /// Wajib menghasilkan hook_headline unik per konteks waktu — jangan frasa generik berulang.
    pub async fn generate_metadata_action_clip(
        &self,
        language: &str,
        platform: &str,
        max_title_len: usize,
        clip_index: usize,
        total_clips: usize,
        start_s: f64,
        end_s: f64,
        niche: &str,
        energy: f32,
        spike: f32,
        nearby_speech: &str,
        reason: &str,
    ) -> Result<ClipMetadata, CoreError> {
        let speech_block = if nearby_speech.trim().is_empty() {
            "(tidak ada ucapan di dekat momen ini — fokus pada aksi/audio)".to_string()
        } else {
            format!("Ucapan terdekat:\n\"{}\"", nearby_speech.trim())
        };

        let prompt = format!(
            r#"Buat judul & hook unik untuk klip aksi video pendek ({platform}).
Bahasa: {language}
Niche: {niche}
Klip ke-{clip_index} dari {total_clips}
Rentang waktu: {start_s:.0}s – {end_s:.0}s (durasi {dur:.0}s)
Energi audio: {energy:.0}% | Lonjakan: {spike:.0}%
Alasan deteksi: {reason}
{speech_block}

Keluarkan JSON:
- title: judul spesifik untuk MOMEN INI (sebut aksi/waktu/konteks; maks {max_title_len} karakter). JANGAN ulang judul klip lain.
- description: 1 kalimat spesifik untuk momen ini
- hashtags: 3-5 hashtag
- hook_headline: 2-5 kata HURUF KAPITAL yang UNIK untuk momen ini (boleh sebut detik/aksi). LARANGAN KERAS: jangan pakai "WAJIB LIHAT", "JANGAN SKIP", "WAJIB NONTON", atau frasa generik yang sama untuk semua klip."#,
            platform = platform,
            language = language,
            niche = niche,
            clip_index = clip_index,
            total_clips = total_clips,
            start_s = start_s,
            end_s = end_s,
            dur = (end_s - start_s).max(1.0),
            energy = energy * 100.0,
            spike = spike * 100.0,
            reason = reason,
            speech_block = speech_block,
            max_title_len = max_title_len,
        );

        let json_schema = serde_json::json!({
            "type": "object",
            "properties": {
                "title": { "type": "string" },
                "description": { "type": "string" },
                "hashtags": { "type": "array", "items": { "type": "string" } },
                "hook_headline": { "type": "string" }
            },
            "required": ["title", "description", "hashtags", "hook_headline"]
        });

        let req = OllamaGenerateRequest {
            model: &self.model,
            prompt: &prompt,
            stream: false,
            format: json_schema,
            options: serde_json::json!({
                "temperature": 0.55,
                "num_ctx": 4096,
            }),
            keep_alive: Some(300),
        };

        let res = self
            .post_generate()
            .json(&req)
            .send()
            .await
            .map_err(|e| CoreError::ExternalService(format!("Ollama connection error: {}", e)))?;

        let status = res.status();
        if !status.is_success() {
            let err_text = res.text().await.unwrap_or_default();
            return Err(CoreError::ExternalService(format!(
                "Ollama HTTP error: {}",
                err_text
            )));
        }

        let resp_body: OllamaGenerateResponse = res.json().await.map_err(|e| {
            CoreError::ExternalService(format!("Failed to parse Ollama response: {}", e))
        })?;

        let mut meta: ClipMetadata = serde_json::from_str(&resp_body.response)
            .map_err(|e| CoreError::Validation(format!("Invalid metadata JSON: {}", e)))?;

        if meta.title.len() > max_title_len {
            meta.title = meta
                .title
                .chars()
                .take(max_title_len)
                .collect::<String>()
                .trim()
                .to_string();
        }
        if meta.title.is_empty() {
            meta.title = format!("Aksi #{} · {:.0}s", clip_index, start_s);
        }

        let banned = [
            "WAJIB LIHAT",
            "JANGAN SKIP",
            "WAJIB NONTON",
            "MUST WATCH",
            "DON'T SKIP",
        ];
        let hook_raw = meta
            .hook_headline
            .as_deref()
            .unwrap_or("")
            .trim()
            .to_uppercase();
        let hook_banned =
            hook_raw.is_empty() || banned.iter().any(|b| hook_raw.contains(b));
        if hook_banned {
            meta.hook_headline =
                Some(unique_action_hook(clip_index, start_s, end_s, energy, spike));
        } else {
            meta.hook_headline = Some(hook_raw);
        }

        meta.hashtags = meta
            .hashtags
            .into_iter()
            .take(5)
            .map(|t| {
                let clean = t.trim();
                if clean.starts_with('#') {
                    clean.to_string()
                } else {
                    format!("#{}", clean)
                }
            })
            .collect();
        if meta.hashtags.is_empty() {
            meta.hashtags = vec![
                "#Shorts".to_string(),
                "#Gaming".to_string(),
                "#ClipForge".to_string(),
            ];
        }

        Ok(meta)
    }
}

/// Hook unik berbasis waktu/sinyal — dipakai fallback agar 25 klip tidak sama semua.
pub fn unique_action_hook(
    clip_index: usize,
    start_s: f64,
    end_s: f64,
    energy: f32,
    spike: f32,
) -> String {
    let templates = [
        "AKSI DETIK {t}!",
        "CLUTCH {t}s",
        "EPIC #{n}",
        "FULL SEND {t}",
        "PEAK {t}s",
        "INSANE {t}!",
        "HIGHLIGHT #{n}",
        "COMBO {t}s",
        "FIGHT {t}!",
        "MOMEN {t}s",
        "RUSH #{n}",
        "CHAOS {t}",
    ];
    let pick = (clip_index
        .wrapping_mul(17)
        .wrapping_add(start_s as usize)
        .wrapping_add((energy * 100.0) as usize)
        .wrapping_add((spike * 50.0) as usize))
        % templates.len();
    templates[pick]
        .replace("{t}", &format!("{:.0}", start_s))
        .replace("{n}", &(clip_index).to_string())
        .replace("{e}", &format!("{:.0}", end_s))
}

/// Metadata fallback unik tanpa LLM (gaming / audiovisual).
pub fn fallback_action_metadata(
    clip_index: usize,
    start_s: f64,
    end_s: f64,
    energy: f32,
    spike: f32,
) -> ClipMetadata {
    let hook = unique_action_hook(clip_index, start_s, end_s, energy, spike);
    ClipMetadata {
        title: format!(
            "Aksi #{} · {:.0}–{:.0}s (energi {:.0}%)",
            clip_index,
            start_s,
            end_s,
            energy * 100.0
        ),
        description: format!(
            "Sorotan aksi {:.0}–{:.0}s · lonjakan audio {:.0}%.",
            start_s,
            end_s,
            spike * 100.0
        ),
        hashtags: vec![
            "#Shorts".to_string(),
            "#Gaming".to_string(),
            "#ClipForge".to_string(),
        ],
        hook_headline: Some(hook),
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
        self.evaluate_window_text(transcript_segment, "", language).await
    }

    /// PRD Bagian 7: Evaluasi teks transkrip window dengan konteks brief terpisah
    async fn evaluate_window_text(
        &self,
        transcript_segment: &str,
        brief_context: &str,
        language: &str,
    ) -> Result<HookEvaluation, CoreError> {
        let clean_text = transcript_segment.trim();
        if clean_text.is_empty() {
            return Err(CoreError::Validation(
                "Tidak ada teks transkrip untuk dievaluasi".to_string(),
            ));
        }

        let context_block = if !brief_context.trim().is_empty() {
            format!("\nPreferensi & Sasaran:\n{}\n", brief_context.trim())
        } else {
            String::new()
        };

        let prompt = format!(
            r#"Peran: Editor profesional video pendek (Shorts/Reels/TikTok).
Tugas: Analisis transkrip ucapan berikut dan nilai potensinya sebagai momen video pendek yang berdiri sendiri.
Bahasa transkrip: {}
{}
<transkrip>
{}
</transkrip>

Beri skor desimal 0.0 sampai 1.0 untuk:
- hook: seberapa kuat dan memikat kalimat pembuka untuk menahan penonton agar tidak scroll
- punchline: ada kesimpulan memuaskan, fakta menarik, atau kejutan di akhir
- climax: ada momen puncak informasi atau emosi yang jelas
- standalone: bisa dipahami dan dinikmati tanpa perlu menonton sisa video penuh
- topic_fit: kesesuaian dengan sasaran/topik yang diminta
- reason: SATU kalimat ringkas mengutip inti ucapan tersebut (maksimal 100 karakter, bahasa Indonesia)
- title: judul pendek menarik yang merefleksikan isi ucapan (maksimal 60 karakter)

Keluarkan HANYA JSON valid sesuai skema yang diminta."#,
            language, context_block, clean_text
        );

        let json_schema = serde_json::json!({
            "type": "object",
            "properties": {
                "hook": { "type": "number", "minimum": 0, "maximum": 1 },
                "punchline": { "type": "number", "minimum": 0, "maximum": 1 },
                "climax": { "type": "number", "minimum": 0, "maximum": 1 },
                "standalone": { "type": "number", "minimum": 0, "maximum": 1 },
                "topic_fit": { "type": "number", "minimum": 0, "maximum": 1 },
                "reason": { "type": "string", "maxLength": 120 },
                "title": { "type": "string", "maxLength": 70 }
            },
            "required": ["hook", "punchline", "climax", "standalone", "reason"]
        });

        for attempt in 1..=2 {
            let req = OllamaGenerateRequest {
                model: &self.model,
                prompt: &prompt,
                stream: false,
                format: json_schema.clone(),
                options: serde_json::json!({
                    "temperature": 0.0,
                    "num_ctx": 4096,
                }),
                keep_alive: Some(300),
            };

            let res = self
                .post_generate()
                .json(&req)
                .send()
                .await;

            let res = match res {
                Ok(r) => r,
                Err(e) if attempt == 1 => {
                    warn!("Ollama connection error on attempt 1, retrying: {}", e);
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    continue;
                }
                Err(e) => {
                    return Err(CoreError::ExternalService(format!(
                        "Ollama connection error: {}",
                        e
                    )));
                }
            };

            if !res.status().is_success() {
                let err_text = res.text().await.unwrap_or_default();
                if attempt == 1 {
                    warn!("Ollama HTTP error on attempt 1, retrying: {}", err_text);
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    continue;
                }
                return Err(CoreError::ExternalService(format!(
                    "Ollama error status: {}",
                    err_text
                )));
            }

            let resp_body: OllamaGenerateResponse = match res.json().await {
                Ok(b) => b,
                Err(e) if attempt == 1 => {
                    warn!("Failed to parse Ollama JSON on attempt 1, retrying: {}", e);
                    continue;
                }
                Err(e) => {
                    return Err(CoreError::ExternalService(format!(
                        "Failed to parse Ollama response body: {}",
                        e
                    )));
                }
            };

            match serde_json::from_str::<HookEvaluation>(&resp_body.response) {
                Ok(mut eval) => {
                    if !eval.is_valid() {
                        if attempt == 1 {
                            warn!("Ollama evaluation scores out of range, retrying");
                            continue;
                        }
                        return Err(CoreError::Validation(
                            "Ollama returned scores outside [0.0, 1.0]".to_string(),
                        ));
                    }
                    if eval.reason.len() > 140 {
                        eval.reason = eval.reason[..140].to_string();
                    }
                    return Ok(eval);
                }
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
        let clean_transcript = transcript_segment.trim();
        let prompt = format!(
            r#"Buat judul dan metadata video pendek viral untuk platform {}.
Bahasa: {}
Batas judul: maksimal {} karakter. Judul harus menangkap isi nyata dari transkrip ucapan di bawah!
Transkrip Klip:
<transkrip>
{}
</transkrip>

Keluarkan JSON dengan:
- title: judul menarik berbasis isi ucapan (maksimal {} karakter)
- description: deskripsi ringkas yang merangkum isi klip (1-2 kalimat)
- hashtags: array 3-5 hashtag relevan
- hook_headline: 2-5 kata huruf kapital penarik perhatian yang spesifik terhadap fakta unik atau pertanyaan di dalam klip ini (buat bervariasi sesuai konteks percakapan asli, JANGAN gunakan frasa generik berulang)"#,
            platform, language, max_title_len, clean_transcript, max_title_len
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
                "temperature": 0.3,
                "num_ctx": 4096,
            }),
            keep_alive: Some(300),
        };

        let res = self
            .post_generate()
            .json(&req)
            .send()
            .await
            .map_err(|e| CoreError::ExternalService(format!("Ollama connection error: {}", e)))?;

        let status = res.status();
        if !status.is_success() {
            let err_text = res.text().await.unwrap_or_default();
            warn!("Ollama HTTP {} error: {}", status, err_text);
            return Err(CoreError::ExternalService(format!(
                "Ollama HTTP error: {}",
                err_text
            )));
        }

        let resp_body: OllamaGenerateResponse = res.json().await.map_err(|e| {
            CoreError::ExternalService(format!("Failed to parse Ollama response: {}", e))
        })?;

        let mut meta: ClipMetadata = serde_json::from_str(&resp_body.response)
            .map_err(|e| CoreError::Validation(format!("Invalid metadata JSON: {}", e)))?;

        // Validasi dan normalisasi judul
        if meta.title.len() > max_title_len {
            meta.title = meta.title[..max_title_len].trim().to_string();
        }
        if meta.title.is_empty() {
            meta.title = "Klip Sorotan Video".to_string();
        }

        // Normalisasi hashtag
        meta.hashtags = meta
            .hashtags
            .into_iter()
            .take(5)
            .map(|t| {
                let clean = t.trim();
                if clean.starts_with('#') {
                    clean.to_string()
                } else {
                    format!("#{}", clean)
                }
            })
            .collect();

        if meta.hashtags.is_empty() {
            meta.hashtags = vec!["#Shorts".to_string(), "#ClipForge".to_string()];
        }

        Ok(meta)
    }

    /// PRD Bagian 18.2 & L8: Bebaskan VRAM segera dengan keep_alive = 0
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

        if let Err(e) = self
            .post_generate()
            .json(&req)
            .send()
            .await
        {
            warn!("Failed to unload Ollama model: {}", e);
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hook_evaluation_score_composite() {
        let eval = HookEvaluation {
            hook: 0.8,
            punchline: 0.6,
            climax: 0.7,
            standalone: 0.9,
            conclusion: Some(0.8),
            topic_fit: Some(0.8),
            reason: "Menarik dan ada klimaks kuat".into(),
            title: Some("Rahasia Sukses".into()),
        };

        assert!(eval.is_valid());
        let score = eval.composite_text_hook_with_goal(1.0);
        // 0.35*0.8 + 0.20*0.6 + 0.15*0.7 + 0.15*0.9 + 0.15*0.8
        // = 0.28 + 0.12 + 0.105 + 0.135 + 0.12 = 0.76
        assert!((score - 0.76).abs() < 1e-4);
    }
}
