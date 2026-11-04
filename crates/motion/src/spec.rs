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
    // --- Modern 30 Creative Motions ---
    Motion01FloatingSilverCard,
    Motion02FloatingDarkBokeh3d,
    Motion03PodcastPhoneFrame,
    Motion04SplitLeftPillCascadeRight,
    Motion05SplitRightPillCascadeLeft,
    Motion06InterludeBlackoutFocus,
    Motion07InterludeWhiteStudio,
    Motion08Ui3dPerspectivePan,
    Motion09UiMacroTimelineSweep,
    Motion10SideBySideBeforeAfter,
    Motion11PunchInChinFocus,
    Motion12CreepingTensionPush,
    Motion13ReliefPullBack,
    Motion14ImpactEarthquakeShake,
    Motion15DutchTiltSarcasm,
    Motion16PendulumSwayFloat,
    Motion17SpotlightDimSurround,
    Motion18Bento3gridDashboard,
    Motion19PipCircleCornerFloat,
    Motion20WhipPanTransitionLeft,
    Motion21WhipZoomThroughPortal,
    Motion22ParallaxForegroundSlide,
    Motion23ColorDesaturateWasted,
    Motion24CardStackShuffle,
    Motion25FloatingPolaroidTilt,
    Motion26GlitchRgbInterrupt,
    Motion27VerticalSplitTopBottom,
    Motion28ShrinkToEndCard,
    Motion29DoublePunchCombo,
    Motion30BreathingMinimalFrame,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TypographyChoreography {
    #[default]
    TypoPillKaraoke,
    TypoKineticSlam,
    TypoHighlightBox,
    TypoStickerWord,
    // --- Modern 25 Spatial & Kinetic Typography ---
    Typo01ErgonomicChinKaraoke,
    Typo02Staircase2wordContrast,
    Typo03Staircase3wordSerifClimax,
    Typo04HeroTopSubBottomLeft,
    Typo05ItalicTopBoldBottom,
    Typo066wordDynamicPosterStack,
    Typo07BlackoutSingleSerifFlash,
    Typo08GiantNumberSeriesHeader,
    Typo09KineticSpringSlam,
    Typo10PillBoxSlideTracker,
    Typo11DarkRoundedBadgeCaption,
    Typo12StrikethroughCorrection,
    Typo13SlotMachineNumberRoll,
    Typo14MarkerHighlightSwipe,
    Typo15OutlineToSolidFill,
    Typo16SplitLeftRightAntithesis,
    Typo17TypewriterTerminalCursor,
    Typo18BoundingBoxEditorHandle,
    Typo19WhisperTrackingExpand,
    Typo20MaskRevealFromChinLine,
    Typo21NeonGlowPulseKeyword,
    Typo22Rotated90degSidePillar,
    Typo23BlurToSharpFocus,
    Typo24DropGravityStack,
    Typo25BoringBadExampleMock,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AudioSFXLayer {
    SfxWhooshSoft,
    SfxClickMechanical,
    SfxPopBubble,
    SfxImpactLow,
    // Extended Audio SFX
    SfxWhooshTransition,
    SfxSubBassDrop,
    SfxImpactPunch,
    SfxCashChime,
    SfxClockTickFast,
    SfxKeyboardClack,
    SfxPaperFlipRapid,
    SfxMultiPopCascade,
    SfxRecordScratch,
    SfxBuzzerWrong,
    SfxDingCorrect,
    SfxMouseClick,
    SfxDigitalTick,
    SfxPowerUpRiser,
    SfxLaserSweep,
    SfxUiScrollTick,
    SfxMarkerSwipe,
    SfxPopClick,
    SfxWhooshChime,
    SfxMessagePop,
    SfxPluckHuh,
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
    pub energy_level: Option<u8>,
    #[serde(default)]
    pub semantic_intent: Option<String>,
    #[serde(default)]
    pub overlay_widget: Option<serde_json::Value>,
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
    pub archetype: Option<String>,
    #[serde(default)]
    pub primary_font: Option<String>,
    #[serde(default)]
    pub secondary_font: Option<String>,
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

        let definitions = val
            .get("definitions")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();

        fn expand_gemini_schema(value: &mut Value, definitions: &serde_json::Map<String, Value>) {
            if let Some(object) = value.as_object_mut() {
                if let Some(reference) = object
                    .get("$ref")
                    .and_then(Value::as_str)
                    .and_then(|reference| reference.strip_prefix("#/definitions/"))
                    .and_then(|name| definitions.get(name))
                {
                    *value = reference.clone();
                    expand_gemini_schema(value, definitions);
                    return;
                }

                if let Some(all_of) = object.get("allOf").and_then(Value::as_array) {
                    if all_of.len() == 1 {
                        *value = all_of[0].clone();
                        expand_gemini_schema(value, definitions);
                        return;
                    }
                }

                if let Some(any_of) = object.get("anyOf").and_then(Value::as_array) {
                    if let Some(non_null) = any_of
                        .iter()
                        .find(|candidate| candidate.get("type") != Some(&Value::String("null".to_string())))
                    {
                        *value = non_null.clone();
                        expand_gemini_schema(value, definitions);
                        return;
                    }
                }

                if let Some(types) = object.get("type").and_then(Value::as_array) {
                    if let Some(non_null_type) = types
                        .iter()
                        .find(|candidate| candidate.as_str() != Some("null"))
                    {
                        object.insert("type".to_string(), non_null_type.clone());
                    }
                }

                for child in object.values_mut() {
                    expand_gemini_schema(child, definitions);
                }
                return;
            }

            if let Some(array) = value.as_array_mut() {
                for child in array {
                    expand_gemini_schema(child, definitions);
                }
            }
        }

        expand_gemini_schema(&mut val, &definitions);

        fn sanitize_gemini_schema(value: &mut Value) {
            if let Some(object) = value.as_object_mut() {
                // Hapus keywords yang tidak didukung OpenAPI subset Gemini API
                object.remove("$schema");
                object.remove("title");
                object.remove("definitions");
                object.remove("default");
                object.remove("minimum");
                object.remove("maximum");
                object.remove("minItems");
                object.remove("maxItems");
                object.remove("minLength");
                object.remove("maxLength");

                for child in object.values_mut() {
                    sanitize_gemini_schema(child);
                }
                return;
            }

            if let Some(array) = value.as_array_mut() {
                for child in array {
                    sanitize_gemini_schema(child);
                }
            }
        }

        sanitize_gemini_schema(&mut val);

        // Gemini responseSchema tidak menerima $ref/definitions/allOf dari schemars.
        // Sesuai PRD v3.0 §8.2: enforce required fields dan batasan schema.
        if let Some(map) = val.as_object_mut() {
            map.insert(
                "required".to_string(),
                serde_json::json!(["canvas_theme", "beats"]),
            );

            if let Some(props) = map.get_mut("properties").and_then(Value::as_object_mut) {
                props.remove("director_engine");
                props.remove("director_tier");
                props.remove("fallback_trace");
                props.remove("usage");

                if let Some(beats) = props.get_mut("beats").and_then(Value::as_object_mut) {
                    if let Some(items) = beats.get_mut("items").and_then(Value::as_object_mut) {
                        items.insert(
                            "required".to_string(),
                            serde_json::json!(["beat_id", "start_ms", "end_ms", "camera", "typography"]),
                        );
                        if let Some(item_props) = items.get_mut("properties").and_then(Value::as_object_mut) {
                            item_props.remove("repairs_applied");
                        }
                    }
                }
            }
        }
        val
    }
}
