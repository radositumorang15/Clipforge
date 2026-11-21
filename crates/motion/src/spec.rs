use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::director::{FallbackTraceEntry, UsageMetrics};

pub const CURRENT_SCHEMA_VERSION: &str = "motion_plan/3";
pub const CURRENT_PROMPT_VERSION: &str = "director/v4";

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
#[serde(rename_all = "snake_case")]
pub enum BeatMode {
    #[default]
    #[serde(alias = "generative", alias = "GENERATIVE", alias = "CUSTOM")]
    Custom,
    Template,
    Plain,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "snake_case")]
pub enum CompositionFamily {
    #[default]
    PortraitBrollDuotone,
    QuoteSerifOverBlur,
    InterludeIconRow,
    IconHeroZoom,
    HandCircleEmphasis,
    BadgePills,
    DuotoneFlashHit,
    VignetteTitleCard,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum SemanticIntent {
    #[default]
    Hook,
    ShockNumber,
    MythBust,
    ListPoints,
    StepByStep,
    Contrast,
    Reflection,
    StoryFlashback,
    Warning,
    Proof,
    Cta,
    Transition,
    PlainTalk,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum FrameShape {
    #[default]
    Full,
    Card,
    PipCircle,
    SplitLeft,
    SplitRight,
    TopHalf,
    BottomHalf,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Ease {
    Linear,
    #[default]
    OutCubic,
    InCubic,
    InOutSine,
    OutBack,
    OutExpo,
    Spring,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum LayerKind {
    #[default]
    Text,
    Shape,
    Icon,
    Card,
    Counter,
    List,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum FontToken {
    SansBlack,
    #[default]
    SansBold,
    SerifItalic,
    Mono,
    SansBlackCaps,
    SansBoldCaps,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ColorToken {
    #[default]
    Ink,
    Paper,
    Accent,
    Accent2,
    Good,
    Bad,
    Muted,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ShapeKind {
    #[default]
    UnderlineScribble,
    CircleHand,
    ArrowCurved,
    BoxOutline,
    Pill,
    Strike,
    Bracket,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Anchor {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum AnimIn {
    Fade,
    #[default]
    RiseFade,
    Slam,
    Pop,
    Draw,
    Typewriter,
    SlideLeft,
    SlideRight,
    BlurIn,
    MaskUp,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum AnimOut {
    #[default]
    Fade,
    Drop,
    SlideOut,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Default)]
pub struct Shake {
    pub amp: f32,
    pub decay_ms: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Default)]
pub struct Background {
    #[serde(default)]
    pub kind: String, // "vignette_radial" | "paper_grain" | "solid"
    #[serde(default)]
    pub color: Option<ColorToken>,
    #[serde(default)]
    pub grain: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Default)]
pub struct SfxCue {
    pub id: String,
    #[serde(default)]
    pub at_word: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Default)]
pub struct NumberSpec {
    pub value: f64,
    #[serde(default)]
    pub prefix: Option<String>,
    #[serde(default)]
    pub suffix: Option<String>,
    #[serde(default)]
    pub from: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Default)]
pub struct TemplateRef {
    pub id: String,
    #[serde(default)]
    pub params: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Default)]
pub struct BeatContent {
    #[serde(default)]
    pub headline: Vec<String>,
    #[serde(default)]
    pub emphasis_words: Vec<String>,
    #[serde(default)]
    pub number: Option<NumberSpec>,
    #[serde(default)]
    pub list_items: Vec<String>,
    #[serde(default)]
    pub word_flashes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Default)]
pub struct VideoTransform {
    #[serde(default)]
    pub frame: FrameShape,
    #[serde(default = "default_scale_one")]
    pub scale_from: f32,
    #[serde(default = "default_scale_one")]
    pub scale_to: f32,
    #[serde(default)]
    pub ease: Ease,
    #[serde(default = "default_dur_ms")]
    pub dur_ms: u32,
    #[serde(default)]
    pub tilt_deg: f32,
    #[serde(default)]
    pub shake: Option<Shake>,
    #[serde(default)]
    pub desaturate: f32,
    #[serde(default)]
    pub dim_surround: f32,
}

fn default_scale_one() -> f32 {
    1.0
}
fn default_dur_ms() -> u32 {
    500
}

/// Satu struct datar tanpa untagged union agar lolos sanitize_gemini_schema
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Default)]
pub struct Layer {
    pub kind: LayerKind,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub font: Option<FontToken>,
    #[serde(default)]
    pub size: Option<f32>,
    #[serde(default)]
    pub color: Option<ColorToken>,
    #[serde(default)]
    pub shape: Option<ShapeKind>,
    #[serde(default)]
    pub items: Option<Vec<String>>,
    #[serde(default)]
    pub pos: [f32; 2],
    #[serde(default)]
    pub anchor: Anchor,
    #[serde(default)]
    pub anim_in: AnimIn,
    #[serde(default)]
    pub anim_out: Option<AnimOut>,
    #[serde(default)]
    pub ease: Ease,
    #[serde(default)]
    pub at_word: u32,
    #[serde(default = "default_layer_dur")]
    pub dur_ms: u32,
}

fn default_layer_dur() -> u32 {
    400
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Default)]
pub struct CustomComposition {
    #[serde(default)]
    pub video: VideoTransform,
    #[serde(default)]
    pub layers: Vec<Layer>,
    #[serde(default)]
    pub background: Option<Background>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Default)]
pub struct MotionAxes {
    #[serde(default)]
    pub layout: Option<String>,
    #[serde(default)]
    pub reveal: Option<String>,
    #[serde(default)]
    pub emphasis: Option<String>,
    #[serde(default)]
    pub camera: Option<String>,
    #[serde(default)]
    pub transition: Option<String>,
    #[serde(default)]
    pub bg_tint: Option<String>,
    #[serde(default)]
    pub accent_choice: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Default)]
pub struct ConstraintCard {
    pub family: CompositionFamily,
    pub layout: String,
    pub reveal: String,
    pub emphasis: String,
    pub camera: String,
}

// --- Kompatibilitas Legacy v1 / v2 Preset Enums ---

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CameraAndLayout {
    #[default]
    CamStaticFull,
    CamPunchInSpeaker,
    CamSplitScreen,
    CamPanDocument,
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
pub struct TransitionSpec {
    #[serde(rename = "type")]
    pub transition_type: String, // "PAPER_SLIDE_UP", "FILM_BURN_FLASH", "ZOOM_IN_BOUNCE", "DUOTONE_HIT", "NONE"
    pub duration: f32, // detik, misal 0.28
    #[serde(default)]
    pub sfx: Option<String>, // "paper_slide", "film_burn", "whoosh_fast"
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Default)]
pub struct CameraKeyframe {
    pub t: f32, // detik relatif dalam klip, misal 5.8
    pub zoom: f32, // skala zoom, misal 1.85
    /// Geseran fokus dari wajah pembicara (-0.5..0.5, 0 = tepat di wajah/tengah).
    #[serde(default)]
    pub x: f32,
    #[serde(default)]
    pub y: f32,
    #[serde(default)]
    pub target_ids: Vec<String>, // elemen target yang difokuskan misal ["kuliah", "pulang"]
    #[serde(default)]
    pub bg_blur: f32, // radius blur untuk elemen non-target, misal 8.0
    #[serde(default)]
    pub sfx: Option<String>, // "whoosh_fast", "whoosh_soft"
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Default)]
pub struct ChoreographyItem {
    pub id: String, // "kuliah", "dagang", "turu"
    pub label: String, // "KULIAH", "DAGANG", "TURU"
    pub icon: String, // id icon di manifest: "university", "deal_handshake"
    pub appear_t: f32, // detik muncul, misal 3.4
    #[serde(default)]
    pub sfx: Option<String>, // "pop_bubble"
    #[serde(default)]
    pub badge: Option<String>, // "7 JAM", "5 JAM"
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Default)]
pub struct EmphasisAnnotation {
    pub annotation_type: String, // "HAND_DRAWN_RED_OVAL", "SKETCH_ARROW_CURVED", "UNDERLINE_BRUSH"
    pub target_id: String, // id item target: "dagang"
    pub appear_t: f32, // detik mulai digambar
    #[serde(default = "default_annotation_dur")]
    pub duration: f32, // durasi gambar stroke, misal 0.38 detik
    #[serde(default)]
    pub sfx: Option<String>, // "marker_draw"
}

fn default_annotation_dur() -> f32 {
    0.35
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Default)]
pub struct MotionBeat {
    pub beat_id: String,
    #[serde(default)]
    pub start_word: u32,
    #[serde(default)]
    pub end_word: u32,
    #[serde(default)]
    pub start_ms: u32,
    #[serde(default)]
    pub end_ms: u32,
    #[serde(default)]
    pub intent: Option<SemanticIntent>,
    #[serde(default)]
    pub why: Option<String>,
    #[serde(default = "default_energy")]
    pub energy: u8,
    #[serde(default)]
    pub mode: BeatMode,
    #[serde(default)]
    pub family: Option<CompositionFamily>,
    #[serde(default)]
    pub axes: Option<MotionAxes>,
    #[serde(default)]
    pub constraint_card: Option<ConstraintCard>,
    #[serde(default)]
    pub template: Option<TemplateRef>,
    #[serde(default)]
    pub content: Option<BeatContent>,
    #[serde(default)]
    pub custom: Option<CustomComposition>,
    #[serde(default)]
    pub enter_transition: Option<TransitionSpec>,
    #[serde(default)]
    pub exit_transition: Option<TransitionSpec>,
    #[serde(default)]
    pub camera_keyframes: Vec<CameraKeyframe>,
    #[serde(default)]
    pub micro_items: Vec<ChoreographyItem>,
    #[serde(default)]
    pub annotations: Vec<EmphasisAnnotation>,
    #[serde(default)]
    pub sfx: Option<SfxCue>,
    #[serde(default)]
    pub seed: u64,
    #[serde(default)]
    pub slots: Option<std::collections::HashMap<String, String>>,
    /// Beat dikunci editor: revisi Gemini / regenerate tidak menimpa field yang sudah diedit.
    #[serde(default)]
    pub locked: bool,
    /// Overlay posisi teks dari editor live (`key` → {x,y,scale}); dipakai writeback Flutter.
    #[serde(default)]
    pub editor_overlays: Option<std::collections::HashMap<String, serde_json::Value>>,

    // Kompatibilitas mundur dengan legacy v1 / v2:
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

fn default_energy() -> u8 {
    6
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
    pub style_pack_id: Option<String>,
    #[serde(default)]
    pub archetype: Option<String>,
    #[serde(default)]
    pub primary_font: Option<String>,
    #[serde(default)]
    pub secondary_font: Option<String>,
    #[serde(default)]
    pub beats: Vec<MotionBeat>,
    /// Kata penekanan per frasa untuk tipografi lockup (dikumpulkan dari beat Gemini).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(skip)]
    pub emphasis_words: Vec<String>,
    /// Gaya yang dipakai saat plan dibuat; dibaca renderer untuk caption, kamera, dan grade.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(skip)]
    pub clip_style: Option<crate::style::ClipStyle>,
    /// Momen "hit frame" (glitch + kata besar) yang dipilih dari gaya; ms relatif awal klip.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(skip)]
    pub hit_moments: Vec<HitMoment>,
    /// Rentang split-screen atas-bawah; hanya dirender bila sumber berisi dua wajah.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(skip)]
    pub split_moments: Vec<TimeRange>,
    /// Kartu teks hitam: video ditutup layar hitam, satu kalimat utuh disusun di tengah.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(skip)]
    pub card_moments: Vec<TimeRange>,
    /// Judul hook berkotak di awal klip (gaya dengan `typography.hook_title`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(skip)]
    pub hook_title: Option<HookTitle>,
    /// Transisi flash+blur di cut (AE / editor). `enabled=false` = penanda tetap, efek mati.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(skip)]
    pub flash_blur_moments: Vec<FlashBlurMoment>,
}

/// Kilatan singkat di cut: lead → hold → tail (zoom bump + blur + flash).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FlashBlurMoment {
    pub at_ms: u32,
    #[serde(default = "default_fb_lead")]
    pub lead_ms: u32,
    #[serde(default = "default_fb_hold")]
    pub hold_ms: u32,
    #[serde(default = "default_fb_tail")]
    pub tail_ms: u32,
    /// Delta zoom (0.08–0.18), bukan absolut.
    #[serde(default = "default_fb_zoom")]
    pub zoom: f32,
    #[serde(default = "default_fb_blur")]
    pub blur: f32,
    /// `flash_blur` (putih) | `portrait_flash` (kilatan potret hangat).
    #[serde(default = "default_fb_kind")]
    pub kind: String,
    #[serde(default = "default_true_bool")]
    pub enabled: bool,
}

fn default_fb_lead() -> u32 {
    100
}
fn default_fb_hold() -> u32 {
    60
}
fn default_fb_tail() -> u32 {
    120
}
fn default_fb_zoom() -> f32 {
    0.08
}
fn default_fb_blur() -> f32 {
    14.0
}
fn default_fb_kind() -> String {
    "flash_blur".into()
}
fn default_true_bool() -> bool {
    true
}

impl Default for FlashBlurMoment {
    fn default() -> Self {
        Self {
            at_ms: 0,
            lead_ms: default_fb_lead(),
            hold_ms: default_fb_hold(),
            tail_ms: default_fb_tail(),
            zoom: default_fb_zoom(),
            blur: default_fb_blur(),
            kind: default_fb_kind(),
            enabled: true,
        }
    }
}

impl FlashBlurMoment {
    pub fn flash_blur(at_ms: u32) -> Self {
        Self {
            at_ms,
            kind: "flash_blur".into(),
            ..Default::default()
        }
    }

    /// Saran AI (seperti Grid AI): tampil di timeline, belum aktif sampai user acc.
    pub fn suggested_flash_blur(at_ms: u32) -> Self {
        Self {
            at_ms,
            zoom: 0.08,
            blur: 12.0,
            kind: "flash_blur".into(),
            enabled: false,
            ..Default::default()
        }
    }

    pub fn portrait_flash(at_ms: u32) -> Self {
        Self {
            at_ms,
            lead_ms: 80,
            hold_ms: 50,
            tail_ms: 100,
            zoom: 0.06,
            blur: 10.0,
            kind: "portrait_flash".into(),
            enabled: true,
        }
    }

    pub fn total_ms(&self) -> u32 {
        self.lead_ms.saturating_add(self.hold_ms).saturating_add(self.tail_ms)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct HookTitle {
    pub text: String,
    pub start_ms: u32,
    pub end_ms: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct HitMoment {
    pub start_ms: u32,
    pub end_ms: u32,
    pub word: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
pub struct TimeRange {
    pub start_ms: u32,
    pub end_ms: u32,
}

fn default_schema_version() -> String {
    CURRENT_SCHEMA_VERSION.to_string()
}

fn default_prompt_version() -> String {
    CURRENT_PROMPT_VERSION.to_string()
}

impl SemanticMotionPlan {
    /// Migrasi data plan lama (v1 / v2) ke format v3
    pub fn migrate_from_json(val: &Value) -> Result<Self, clipforge_core::CoreError> {
        let mut plan: SemanticMotionPlan = serde_json::from_value(val.clone()).map_err(|e| {
            clipforge_core::CoreError::Validation(format!("Gagal deserialisasi motion plan: {}", e))
        })?;

        // 1. Jika schema_version lama atau kosong, mutasikan ke v3
        if plan.schema_version.is_empty()
            || plan.schema_version == "motion_plan/1"
            || plan.schema_version == "motion_plan/2"
        {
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

        // 3. Migrasi tiap beat lama ke BeatMode::Template bila custom belum ada
        for beat in &mut plan.beats {
            if beat.custom.is_none() && beat.mode != BeatMode::Plain {
                beat.mode = BeatMode::Template;
                if beat.template.is_none() {
                    beat.template = Some(TemplateRef {
                        id: format!("{:?}", beat.camera),
                        params: None,
                    });
                }
            }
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
                object.remove("additionalProperties");
                object.remove("pattern");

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
                            serde_json::json!(["beat_id", "mode", "family", "why", "start_word", "end_word"]),
                        );
                        if let Some(item_props) = items.get_mut("properties").and_then(Value::as_object_mut) {
                            item_props.remove("repairs_applied");
                            item_props.remove("seed");
                            item_props.remove("slots");
                            item_props.remove("camera");
                            item_props.remove("typography");
                            item_props.remove("audio_sfx");
                            item_props.remove("energy_level");
                            item_props.remove("semantic_intent");
                            item_props.remove("overlay_widget");
                            item_props.remove("primitives");
                        }
                    }
                }
            }
        }
        val
    }
}
