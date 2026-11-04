//! ClipForge Motion Engine & Gemini AI Director
//!
//! Provides the model-agnostic, role-based AI Director and motion planning pipeline
//! specified in PRD v3.0.

pub mod director;

pub use director::{CreativeConceptPitch, CreativeDirector, SemanticMotionPlan};
