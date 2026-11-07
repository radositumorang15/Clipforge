use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GenerateContentRequest {
    pub system_instruction: Option<String>,
    pub user_prompt: String,
    pub response_schema: Option<Value>,
    pub max_output_tokens: u32,
    pub thinking_level: Option<String>,
    pub sampling_params_allowed: bool,
    pub supports_response_schema: bool,
}

/// Gambar inline (base64) untuk permintaan multimodal.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InlineImage {
    pub mime_type: String,
    pub data_b64: String,
}

/// Menambahkan part `inline_data` ke pesan user pertama.
pub fn attach_images(body: &mut Value, images: &[InlineImage]) {
    if images.is_empty() {
        return;
    }
    if let Some(parts) = body["contents"][0]["parts"].as_array_mut() {
        for img in images {
            parts.push(json!({
                "inline_data": { "mime_type": img.mime_type, "data": img.data_b64 }
            }));
        }
    }
}

pub trait ModelFamilyAdapter: Send + Sync {
    fn build_request_body(&self, req: &GenerateContentRequest) -> Value;
}

pub struct GeminiFamilyAdapter;

impl ModelFamilyAdapter for GeminiFamilyAdapter {
    fn build_request_body(&self, req: &GenerateContentRequest) -> Value {
        let mut body = json!({
            "contents": [
                {
                    "role": "user",
                    "parts": [{ "text": req.user_prompt }]
                }
            ]
        });

        // 1. systemInstruction jika ada
        if let Some(sys) = &req.system_instruction {
            body["systemInstruction"] = json!({
                "parts": [{ "text": sys }]
            });
        }

        // 2. generationConfig (§6.2)
        let mut gen_config = json!({
            "responseMimeType": "application/json",
            "maxOutputTokens": req.max_output_tokens,
        });

        // responseSchema jika didukung
        if let (true, Some(schema)) = (req.supports_response_schema, &req.response_schema) {
            gen_config["responseSchema"] = schema.clone();
        }

        // thinkingConfig: "low" | "medium" | "high" (dilarang "minimal" atau thinkingBudget)
        if let Some(tl) = &req.thinking_level {
            let normalized = match tl.to_lowercase().as_str() {
                "low" => "low",
                "high" => "high",
                _ => "medium",
            };
            gen_config["thinkingConfig"] = json!({
                "thinkingLevel": normalized
            });
        }

        // Aturan ketat §6.2: DILARANG menyertakan temperature, topP, topK, candidateCount
        // bila sampling_params_allowed == false
        if req.sampling_params_allowed {
            // Jika model masa depan mengizinkan sampling
            gen_config["temperature"] = json!(0.2);
        }

        body["generationConfig"] = gen_config;
        body
    }
}

pub struct GemmaFamilyAdapter;

impl ModelFamilyAdapter for GemmaFamilyAdapter {
    fn build_request_body(&self, req: &GenerateContentRequest) -> Value {
        let prompt_text = if !req.supports_response_schema {
            format!(
                "{}\n\n[INSTRUKSI WAJIB: Keluarkan hanya blok JSON murni tanpa markdown, tanpa teks pembuka/penutup]",
                req.user_prompt
            )
        } else {
            req.user_prompt.clone()
        };

        let mut body = json!({
            "contents": [
                {
                    "role": "user",
                    "parts": [{ "text": prompt_text }]
                }
            ]
        });

        if let Some(sys) = &req.system_instruction {
            body["systemInstruction"] = json!({
                "parts": [{ "text": sys }]
            });
        }

        let mut gen_config = json!({
            "responseMimeType": "application/json",
            "maxOutputTokens": req.max_output_tokens,
        });

        if let (true, Some(schema)) = (req.supports_response_schema, &req.response_schema) {
            gen_config["responseSchema"] = schema.clone();
        }

        body["generationConfig"] = gen_config;
        body
    }
}
