use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThinkingLevel {
    Low,
    Medium,
    High,
}

impl ThinkingLevel {
    pub fn as_str(&self) -> &'static str {
        match self {
            ThinkingLevel::Low => "low",
            ThinkingLevel::Medium => "medium",
            ThinkingLevel::High => "high",
        }
    }
}

/// Kemampuan model hasil probe API atau konfigurasi bawaan (§5.3)
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Capabilities {
    pub supports_response_schema: bool,
    pub supports_system_instruction: bool,
    pub thinking_levels: Vec<ThinkingLevel>,
    pub sampling_params_allowed: bool,
    pub max_output_tokens: u32,
}

impl Default for Capabilities {
    fn default() -> Self {
        Self {
            supports_response_schema: true,
            supports_system_instruction: true,
            thinking_levels: vec![
                ThinkingLevel::Low,
                ThinkingLevel::Medium,
                ThinkingLevel::High,
            ],
            sampling_params_allowed: false,
            max_output_tokens: 8192,
        }
    }
}
