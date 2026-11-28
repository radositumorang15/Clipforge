//! ClipForge Motion Engine & Gemini AI Director
//!
//! Provides the model-agnostic, role-based AI Director, Semantic Motion Plan,
//! Style Packs, and validator pipeline specified in PRD v4 & v4.1.

pub mod broll;
pub mod director;
pub mod gaming_composition;
pub mod gaming_composition_planner;
pub mod gaming_motion_template;
pub mod gaming_region_tracker;
pub mod gaming_transcript;
pub mod keyword_fx;
pub mod pacing;
pub mod resolve;
pub mod spec;
pub mod style;
pub mod typo;
pub mod validate;
pub mod validator;

pub use director::{
    CreativeConceptPitch, CreativeDirector, GeminiDirector, HookTextResult, OllamaDirector,
    RuleBasedDirector, SemanticMotionPlan,
};
pub use resolve::{
    compute_seed, expand_slots, resolve_color, resolve_font, resolve_motion_plan, sfx_vol_for,
    AssetManifest, ManifestIcon, ManifestSfx, ManifestSticker,
    ResolvedBackground, ResolvedBeat, ResolvedLayer, ResolvedMotionPlan, ResolvedSfx, StylePack,
    StylePackBackground, StylePackFonts, StylePackPalette, WordTimestamp,
};
pub use spec::{
    Anchor, AnimIn, AnimOut, AudioSFXLayer, BeatContent, BeatMode, CURRENT_PROMPT_VERSION,
    CURRENT_SCHEMA_VERSION, CameraAndLayout, CameraKeyframe, CanvasTheme, ChoreographyItem,
    ColorToken, CompositionFamily, ConstraintCard, CustomComposition, Ease, EmphasisAnnotation,
    FlashBlurMoment, FontToken, FrameShape, HitMoment, Layer, LayerKind, MotionAxes, MotionBeat,
    MotionPrimitive, NumberSpec, SemanticIntent, SfxCue, ShapeKind, TemplateRef, TimeRange,
    TransitionSpec, TypographyChoreography, VideoTransform,
};
pub use validator::{MotionValidator, SCREEN_HEIGHT, SCREEN_WIDTH, ValidationResult};
