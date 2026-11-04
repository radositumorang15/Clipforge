use std::sync::Arc;

use async_trait::async_trait;
use clipforge_core::CoreError;
use serde_json::Value;
use tracing::info;

use crate::director::prompts::PromptManager;
use crate::director::repair::RepairManager;
use crate::director::router::{DirectorExecutionRequest, DirectorRouter, LocalFallbackHandler};
use crate::director::{
    CreativeConceptPitch, CreativeDirector, HookTextResult, Role,
};
use crate::spec::{
    CURRENT_SCHEMA_VERSION, SemanticMotionPlan,
};
use crate::validator::MotionValidator;

pub type ApiKeyProvider = Arc<dyn Fn() -> Option<String> + Send + Sync>;

/// Director berbasis Gemini Cloud dengan fallback terotomasi ke Ollama lokal dan Rule-Based (PRD §4.2).
pub struct GeminiDirector {
    router: Arc<DirectorRouter>,
    fallback: Arc<dyn LocalFallbackHandler>,
    api_key_provider: ApiKeyProvider,
    prompts: PromptManager,
}

impl GeminiDirector {
    pub fn new(
        router: Arc<DirectorRouter>,
        fallback: Arc<dyn LocalFallbackHandler>,
        api_key_provider: ApiKeyProvider,
    ) -> Self {
        Self {
            router,
            fallback,
            api_key_provider,
            prompts: PromptManager::new(),
        }
    }

    pub fn with_prompts(
        router: Arc<DirectorRouter>,
        fallback: Arc<dyn LocalFallbackHandler>,
        api_key_provider: ApiKeyProvider,
        prompts: PromptManager,
    ) -> Self {
        Self {
            router,
            fallback,
            api_key_provider,
            prompts,
        }
    }

    pub fn with_static_key(
        router: Arc<DirectorRouter>,
        fallback: Arc<dyn LocalFallbackHandler>,
        api_key: Option<String>,
    ) -> Self {
        let provider: ApiKeyProvider = Arc::new(move || api_key.clone());
        Self::new(router, fallback, provider)
    }

    fn get_api_key(&self) -> Option<String> {
        (self.api_key_provider)()
    }
}

#[async_trait]
impl CreativeDirector for GeminiDirector {
    async fn suggest_concepts(
        &self,
        transcript: &str,
    ) -> Result<Vec<CreativeConceptPitch>, CoreError> {
        let system_instruction = Some(self.prompts.build_system_instruction());
        let user_prompt = self.prompts.build_suggest_concepts_prompt(transcript, None);

        let req = DirectorExecutionRequest {
            task: "suggest_concepts".to_string(),
            system_instruction,
            user_prompt,
            response_schema: None,
            transcript_words_normalized: transcript.to_string(),
            brief_json: "{}".to_string(),
            manifest_hash: self.prompts.manifest().digest(),
            schema_version: CURRENT_SCHEMA_VERSION.to_string(),
            prompt_version: self.prompts.prompt_version(),
        };

        let res = self
            .router
            .run(
                Role::DirectorPrimary,
                &req,
                self.get_api_key().as_deref(),
                Some(self.fallback.as_ref()),
            )
            .await?;

        let clean = RepairManager::clean_markdown_json(&res.content);
        match serde_json::from_str::<Vec<CreativeConceptPitch>>(&clean) {
            Ok(concepts) => Ok(concepts),
            Err(e) => {
                info!("Gagal parse konsep AI, mencoba parse perbaikan: {}", e);
                // Jika berbentuk objek {"concepts": [...]}
                if let Ok(val) = serde_json::from_str::<Value>(&clean) {
                    let maybe_concepts = val
                        .get("concepts")
                        .and_then(|c| c.as_array())
                        .and_then(|arr| {
                            serde_json::from_value::<Vec<CreativeConceptPitch>>(Value::Array(
                                arr.clone(),
                            ))
                            .ok()
                        });
                    if let Some(concepts) = maybe_concepts {
                        return Ok(concepts);
                    }
                }
                Err(CoreError::Validation(format!(
                    "Gagal memvalidasi output konsep AI: {}",
                    e
                )))
            }
        }
    }

    async fn generate_motion_plan(
        &self,
        transcript: &str,
        concept_id: Option<&str>,
    ) -> Result<SemanticMotionPlan, CoreError> {
        let system_instruction = Some(self.prompts.build_system_instruction());
        let user_prompt = self
            .prompts
            .build_generate_plan_prompt(concept_id, transcript, None);

        let req = DirectorExecutionRequest {
            task: "generate_motion_plan".to_string(),
            system_instruction,
            user_prompt,
            response_schema: Some(SemanticMotionPlan::generate_gemini_response_schema()),
            transcript_words_normalized: transcript.to_string(),
            brief_json: "{}".to_string(),
            manifest_hash: self.prompts.manifest().digest(),
            schema_version: CURRENT_SCHEMA_VERSION.to_string(),
            prompt_version: self.prompts.prompt_version(),
        };

        let res = self
            .router
            .run(
                Role::DirectorPrimary,
                &req,
                self.get_api_key().as_deref(),
                Some(self.fallback.as_ref()),
            )
            .await?;

        let clean = RepairManager::clean_markdown_json(&res.content);
        let mut plan: SemanticMotionPlan = serde_json::from_str(&clean).map_err(|e| {
            CoreError::Validation(format!("Gagal parse SemanticMotionPlan dari AI: {}", e))
        })?;

        // Injeksi metadata eksekusi aktual dari router
        plan.director_engine = res.director_engine;
        plan.director_tier = res.director_tier;
        plan.fallback_trace = res.fallback_trace;
        plan.usage = res.usage;

        // Validasi dan perbaikan otomatis safe zone & batasan
        let _ = MotionValidator::sanitize_and_validate(&mut plan, None);

        Ok(plan)
    }

    async fn revise_beat(
        &self,
        beat_id: &str,
        instruction: &str,
    ) -> Result<Value, CoreError> {
        let system_instruction = Some(self.prompts.build_system_instruction());
        let user_prompt = self.prompts.build_revise_beat_prompt(beat_id, instruction);

        let req = DirectorExecutionRequest {
            task: "revise_beat".to_string(),
            system_instruction,
            user_prompt,
            response_schema: None,
            transcript_words_normalized: format!("{}:{}", beat_id, instruction),
            brief_json: "{}".to_string(),
            manifest_hash: self.prompts.manifest().digest(),
            schema_version: CURRENT_SCHEMA_VERSION.to_string(),
            prompt_version: self.prompts.prompt_version(),
        };

        let res = self
            .router
            .run(
                Role::DirectorFast,
                &req,
                self.get_api_key().as_deref(),
                Some(self.fallback.as_ref()),
            )
            .await?;

        let clean = RepairManager::clean_markdown_json(&res.content);
        serde_json::from_str(&clean)
            .map_err(|e| CoreError::Validation(format!("Gagal parse revisi beat AI: {}", e)))
    }

    async fn generate_hook_text(&self, transcript: &str) -> Result<HookTextResult, CoreError> {
        let system_instruction = Some(self.prompts.build_system_instruction());
        let user_prompt = self.prompts.build_hook_text_prompt(transcript);

        let req = DirectorExecutionRequest {
            task: "generate_hook_text".to_string(),
            system_instruction,
            user_prompt,
            response_schema: None,
            transcript_words_normalized: transcript.to_string(),
            brief_json: "{}".to_string(),
            manifest_hash: self.prompts.manifest().digest(),
            schema_version: CURRENT_SCHEMA_VERSION.to_string(),
            prompt_version: self.prompts.prompt_version(),
        };

        let res = self
            .router
            .run(
                Role::DirectorFast,
                &req,
                self.get_api_key().as_deref(),
                Some(self.fallback.as_ref()),
            )
            .await?;

        let clean = RepairManager::clean_markdown_json(&res.content);
        if let Ok(val) = serde_json::from_str::<Value>(&clean) {
            let headline = val.get("hook_headline").and_then(|h| h.as_str());
            if let Some(h) = headline {
                return Ok(HookTextResult {
                    hook_headline: h.to_string(),
                    director_tier: res.director_tier.clone(),
                    director_engine: res.director_engine.clone(),
                    fallback_trace: res.fallback_trace.clone(),
                    usage: res.usage.clone(),
                });
            }
        }

        // Fallback ekstraksi kalimat jika JSON tidak memiliki field 'hook_headline'
        let first_line = clean.lines().next().unwrap_or("FAKTA MENARIK!");
        let headline = first_line.trim_matches(|c| c == '"' || c == '\'' || c == '`');
        Ok(HookTextResult {
            hook_headline: headline.to_string(),
            director_tier: res.director_tier,
            director_engine: res.director_engine,
            fallback_trace: res.fallback_trace,
            usage: res.usage,
        })
    }
}
