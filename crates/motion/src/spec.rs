use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::director::{FallbackTraceEntry, UsageMetrics};

pub const CURRENT_SCHEMA_VERSION: &str = "motion_plan/2";
pub const CURRENT_PROMPT_VERSION: &str = "director/v3";

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CanvasTheme {
    ThemePaperDoc,
    ThemeNeonCyber,
    #[default]
    ThemeCleanStudio,
    ThemeWarmEditorial,
    ThemeMinimalDark,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CameraAndLayout {
    #[default]
    CamStaticFull,
    CamPunchInSpeaker,
    CamSplitScreen,
    CamPanDocument,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TypographyChoreography {
    #[default]
    TypoPillKaraoke,
    TypoKineticSlam,
    TypoHighlightBox,
    TypoStickerWord,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AudioSFXLayer {
    SfxWhooshSoft,
    SfxClickMechanical,
    SfxPopBubble,
    SfxImpactLow,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Default)]
pub struct MotionPrimitive {
    pub target_engine: String, // "rive" | "skia" | "overlay"
    #[serde(default)]
    pub asset_file: Option<String>,
    #[serde(default)]
    pub op: Option<String>,
    #[serde(default)]
    pub x: f32,
    #[serde(default)]
    pub y: f32,
    #[serde(default)]
    pub width: f32,
    #[serde(default)]
    pub height: f32,
    #[serde(default)]
    pub safe_zone_clamped: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Default)]
pub struct MotionBeat {
    pub beat_id: String,
    pub start_ms: u32,
    pub end_ms: u32,
    #[serde(default)]
    pub camera: CameraAndLayout,
    #[serde(default)]
    pub typography: TypographyChoreography,
    #[serde(default)]
    pub audio_sfx: Option<AudioSFXLayer>,
    #[serde(default)]
    pub primitives: Vec<MotionPrimitive>,
    #[serde(default)]
    pub repairs_applied: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Default)]
pub struct SemanticMotionPlan {
    #[serde(default = "default_schema_version")]
    pub schema_version: String,
    #[serde(default = "default_prompt_version")]
    pub prompt_version: String,
    #[serde(default)]
    pub director_engine: String,
    #[serde(default)]
    pub director_tier: String,
    #[serde(default)]
    pub fallback_trace: Vec<FallbackTraceEntry>,
    #[serde(default)]
    pub usage: UsageMetrics,
    #[serde(default)]
    pub canvas_theme: CanvasTheme,
    #[serde(default)]
    pub beats: Vec<MotionBeat>,
}

fn default_schema_version() -> String {
    CURRENT_SCHEMA_VERSION.to_string()
}

fn default_prompt_version() -> String {
    CURRENT_PROMPT_VERSION.to_string()
}

impl SemanticMotionPlan {
    /// Migrasi data plan lama (v1 / v2.1) ke format v2 (§8.1)
    pub fn migrate_from_json(val: &Value) -> Result<Self, clipforge_core::CoreError> {
        let mut plan: SemanticMotionPlan = serde_json::from_value(val.clone()).map_err(|e| {
            clipforge_core::CoreError::Validation(format!("Gagal deserialisasi motion plan: {}", e))
        })?;

        // 1. Jika schema_version kosong atau "motion_plan/1", mutasikan ke v2
        if plan.schema_version.is_empty() || plan.schema_version == "motion_plan/1" {
            plan.schema_version = CURRENT_SCHEMA_VERSION.to_string();
        }

        if plan.prompt_version.is_empty() {
            plan.prompt_version = CURRENT_PROMPT_VERSION.to_string();
        }

        // 2. Jika director_engine adalah model deprecated 2.5, catat migrasi tier
        if plan.director_engine.contains("2.5") {
            if plan.director_tier.is_empty() {
                plan.director_tier = "legacy_migrated".to_string();
            }
        } else if plan.director_tier.is_empty() {
            plan.director_tier = "cloud_primary".to_string();
        }

        Ok(plan)
    }

    /// Menghasilkan JSON Schema OpenAPI-subset untuk responseSchema Gemini (§8.2)
    pub fn generate_gemini_response_schema() -> Value {
        let schema = schemars::schema_for!(SemanticMotionPlan);
        let mut val = serde_json::to_value(&schema).unwrap_or(Value::Null);

        // Bersihkan $schema dan definitions agar ramah subset Gemini
        if let Some(map) = val.as_object_mut() {
            map.remove("$schema");
            map.remove("title");
        }
        val
    }
}
