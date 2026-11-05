pub mod cache;
pub mod capabilities;
pub mod gemini;
pub mod manifest;
pub mod ollama;
pub mod prompts;
pub mod registry;
pub mod repair;
pub mod router;
pub mod rule_based;
pub mod sampler;
pub mod usage;

pub use cache::ResponseCache;
pub use capabilities::{Capabilities, ThinkingLevel};
pub use gemini::{
    ApiKeyProvider, CircuitState, GeminiClient, GeminiDirector, GeminiError, GeminiFamilyAdapter,
    GeminiResponse, GemmaFamilyAdapter, GenerateContentRequest, ModelFamilyAdapter, RateLimiter,
};
pub use manifest::MotionManifest;
pub use ollama::OllamaDirector;
pub use prompts::PromptManager;
pub use registry::{
    Candidate, DefaultsDef, ModelDef, ModelProbeClient, ModelRegistry, ModelsConfig, Role, RoleDef,
};
pub use repair::RepairManager;
pub use router::{
    DirectorExecutionRequest, DirectorExecutionResult, DirectorRouter, LocalFallbackHandler,
};
pub use rule_based::RuleBasedDirector;
pub use sampler::ConstraintSampler;
pub use usage::{calculate_cost_usd, check_model_warnings, CostBreakdown};

pub use crate::spec::SemanticMotionPlan;

use async_trait::async_trait;
use clipforge_core::CoreError;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CreativeConceptPitch {
    pub id: String,
    pub name: String,
    pub description: String,
    pub style: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq, JsonSchema)]
pub struct FallbackTraceEntry {
    pub model: String,
    pub outcome: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, JsonSchema)]
pub struct UsageMetrics {
    pub prompt_tokens: u32,
    pub output_tokens: u32,
    pub thought_tokens: u32,
    pub latency_ms: u64,
    pub est_cost_usd: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct HookTextResult {
    pub hook_headline: String,
    pub director_tier: String,
    pub director_engine: String,
    #[serde(default)]
    pub fallback_trace: Vec<FallbackTraceEntry>,
    #[serde(default)]
    pub usage: UsageMetrics,
}

#[async_trait]
pub trait CreativeDirector: Send + Sync {
    async fn suggest_concepts(
        &self,
        transcript: &str,
    ) -> Result<Vec<CreativeConceptPitch>, CoreError>;
    async fn generate_motion_plan(
        &self,
        transcript: &str,
        concept_id: Option<&str>,
    ) -> Result<SemanticMotionPlan, CoreError>;
    async fn revise_beat(
        &self,
        beat_id: &str,
        instruction: &str,
    ) -> Result<serde_json::Value, CoreError>;
    async fn generate_hook_text(&self, transcript: &str) -> Result<HookTextResult, CoreError>;
}
