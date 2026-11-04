//! ClipForge Motion Engine & Gemini AI Director
//!
//! Provides the model-agnostic, role-based AI Director, Semantic Motion Plan,
//! and validator pipeline specified in PRD v3.0.

pub mod director;
pub mod spec;
pub mod validator;

pub use director::{
    CreativeConceptPitch, CreativeDirector, GeminiDirector, HookTextResult, OllamaDirector,
    RuleBasedDirector, SemanticMotionPlan,
};
pub use spec::{
    AudioSFXLayer, CURRENT_PROMPT_VERSION, CURRENT_SCHEMA_VERSION, CameraAndLayout, CanvasTheme,
    MotionBeat, MotionPrimitive, TypographyChoreography,
};
pub use validator::{MotionValidator, SCREEN_HEIGHT, SCREEN_WIDTH, ValidationResult};
