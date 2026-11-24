use std::sync::Arc;

use async_trait::async_trait;
use clipforge_core::CoreError;
use serde_json::Value;
use tracing::{info, warn};

use crate::director::prompts::PromptManager;
use crate::director::repair::RepairManager;
use crate::director::router::{DirectorExecutionRequest, DirectorRouter, LocalFallbackHandler};
use crate::director::rule_based::RuleBasedDirector;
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

    /// Pelajari gaya edit dari frame video referensi (Gemini multimodal, tanpa fallback lokal).
    pub async fn learn_style(
        &self,
        stats: &crate::style::ReferenceStats,
        images: &[crate::director::gemini::adapter::InlineImage],
        name_hint: Option<&str>,
        reference: Option<String>,
    ) -> Result<crate::style::ClipStyle, CoreError> {
        if images.is_empty() {
            return Err(CoreError::Validation("Tidak ada frame referensi".into()));
        }
        let frames_digest: String = images.iter().map(|i| i.data_b64.as_str()).collect();
        let req = DirectorExecutionRequest {
            task: "learn_style".to_string(),
            system_instruction: Some(
                "Kamu menganalisis gaya visual video dan menjawab hanya dengan JSON valid.".into(),
            ),
            user_prompt: crate::style::learn_style_prompt(stats, name_hint),
            response_schema: Some(crate::style::learn_style_response_schema()),
            transcript_words_normalized: String::new(),
            brief_json: serde_json::json!({
                "frames": crate::resolve::compute_seed(&frames_digest, "learn_style"),
                "n": images.len(),
                "name": name_hint,
            })
            .to_string(),
            manifest_hash: String::new(),
            schema_version: CURRENT_SCHEMA_VERSION.to_string(),
            prompt_version: "learn_style_v7".to_string(),
            skip_cache: false,
        };
        let res = self
            .router
            .run_with_images(
                Role::DirectorPrimary,
                &req,
                images,
                self.get_api_key().as_deref(),
                None,
            )
            .await?;
        let clean = RepairManager::clean_markdown_json(&res.content);
        let val: Value = serde_json::from_str(&clean)
            .map_err(|e| CoreError::Validation(format!("JSON gaya tidak valid: {}", e)))?;
        crate::style::style_from_learned_json(val, name_hint, reference).map_err(CoreError::Validation)
    }

    /// Rekomendasi slot aset kosong dari transkrip. Gemini -> Ollama; bila gagal, rule-based.
    /// `style_id` menyesuaikan jenis saran (chart/clock/ui untuk template AE).
    pub async fn suggest_broll(
        &self,
        words: &[crate::resolve::WordTimestamp],
        clip_ms: u32,
        variant: u32,
    ) -> (Vec<crate::broll::BrollSlot>, String) {
        self.suggest_broll_for_style(words, clip_ms, variant, None).await
    }

    pub async fn suggest_broll_for_style(
        &self,
        words: &[crate::resolve::WordTimestamp],
        clip_ms: u32,
        variant: u32,
        style_id: Option<&str>,
    ) -> (Vec<crate::broll::BrollSlot>, String) {
        use crate::broll;
        let transcript: String = words.iter().map(|w| w.word.trim()).collect::<Vec<_>>().join(" ");
        let req = DirectorExecutionRequest {
            task: "broll_suggest".to_string(),
            system_instruction: Some(
                "Kamu editor video. Jawab hanya JSON valid. Siapkan SLOT KOSONG + saran aset; user yang generate filenya.".into(),
            ),
            user_prompt: broll::suggest_prompt_for_style(words, clip_ms, style_id),
            response_schema: Some(broll::suggest_schema()),
            transcript_words_normalized: transcript,
            brief_json: serde_json::json!({
                "clip_ms": clip_ms,
                "variant": variant,
                "style_id": style_id.unwrap_or(""),
            })
            .to_string(),
            manifest_hash: String::new(),
            schema_version: CURRENT_SCHEMA_VERSION.to_string(),
            prompt_version: "broll_v3_cinematic".to_string(),
            skip_cache: false,
        };
        match self
            .router
            .run(Role::DirectorPrimary, &req, self.get_api_key().as_deref(), Some(self.fallback.as_ref()))
            .await
        {
            Ok(res) => {
                let clean = RepairManager::clean_markdown_json(&res.content);
                let slots = serde_json::from_str::<Value>(&clean)
                    .map(|v| broll::parse_slots_for_style(&v, words, clip_ms, style_id))
                    .unwrap_or_default();
                if !slots.is_empty() {
                    return (slots, res.director_engine);
                }
                warn!(
                    "Rekomendasi slot aset dari {} kosong/tidak valid, pakai rule-based",
                    res.director_engine
                );
            }
            Err(e) => warn!("Rekomendasi slot aset AI gagal ({e}), pakai rule-based"),
        }
        (
            broll::rule_based_slots_for_style(words, clip_ms, style_id),
            "rule_based".into(),
        )
    }

    /// Usulan perbaikan typo transkrip. `local_only`: langsung Qwen lokal (tanpa cloud).
    /// Mengembalikan usulan + nama engine yang dipakai.
    pub async fn fix_typos(
        &self,
        words: &[crate::typo::TypoWord],
        local_only: bool,
    ) -> Result<(Vec<crate::typo::TypoFix>, String), CoreError> {
        use crate::typo;
        if words.is_empty() {
            return Ok((Vec::new(), "none".into()));
        }
        let user_prompt = typo::prompt(words);
        let (content, engine) = if local_only {
            let content = self.fallback.execute_local_qwen(Some(typo::SYSTEM), &user_prompt).await?;
            (content, "qwen-lokal".to_string())
        } else {
            let transcript: String = words.iter().map(|w| w.word.as_str()).collect::<Vec<_>>().join(" ");
            let req = DirectorExecutionRequest {
                task: "typo_fix".to_string(),
                system_instruction: Some(typo::SYSTEM.into()),
                user_prompt,
                response_schema: Some(typo::response_schema()),
                transcript_words_normalized: transcript,
                brief_json: String::new(),
                manifest_hash: String::new(),
                schema_version: CURRENT_SCHEMA_VERSION.to_string(),
                prompt_version: "typo_v1".to_string(),
                skip_cache: false,
            };
            let res = self
                .router
                .run(Role::DirectorFast, &req, self.get_api_key().as_deref(), Some(self.fallback.as_ref()))
                .await?;
            (res.content, res.director_engine)
        };
        let clean = RepairManager::clean_markdown_json(&content);
        let v: Value = serde_json::from_str(&clean)
            .map_err(|e| CoreError::Validation(format!("Jawaban {} bukan JSON valid: {}", engine, e)))?;
        Ok((typo::parse_fixes(&v, words), engine))
    }

    /// Tandai kata Whisper yang terdengar sebagai dialog/announcer game (bukan mic gamer).
    /// Preferensi: Qwen lokal dulu (cepat/stabil), lalu cloud bila lokal gagal.
    pub async fn filter_gaming_transcript(
        &self,
        words: &[crate::typo::TypoWord],
        local_only: bool,
    ) -> Result<(Vec<i64>, String), CoreError> {
        use crate::gaming_transcript as gt;
        if words.is_empty() {
            return Ok((Vec::new(), "none".into()));
        }
        let user_prompt = gt::prompt(words);

        // 1) Lokal dulu — hindari antrian Gemini timeout saat mode gamer_only.
        match self
            .fallback
            .execute_local_qwen(Some(gt::SYSTEM), &user_prompt)
            .await
        {
            Ok(content) => {
                let clean = RepairManager::clean_markdown_json(&content);
                if let Ok(v) = serde_json::from_str::<Value>(&clean) {
                    return Ok((gt::parse_drop(&v, words), "qwen-lokal".into()));
                }
                tracing::warn!(
                    "Filter gaming lokal bukan JSON valid; {}",
                    if local_only {
                        "gagal (local_only)"
                    } else {
                        "lanjut cloud"
                    }
                );
                if local_only {
                    return Err(CoreError::Validation(
                        "Jawaban qwen-lokal bukan JSON valid".into(),
                    ));
                }
            }
            Err(e) => {
                if local_only {
                    return Err(e);
                }
                tracing::warn!("Filter gaming lokal gagal ({e}); lanjut cloud");
            }
        }

        // 2) Cloud (timeout pendek di router untuk task ini).
        let transcript: String = words
            .iter()
            .map(|w| w.word.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        let req = DirectorExecutionRequest {
            task: "gaming_transcript_filter".to_string(),
            system_instruction: Some(gt::SYSTEM.into()),
            user_prompt,
            response_schema: Some(gt::response_schema()),
            transcript_words_normalized: transcript,
            brief_json: String::new(),
            manifest_hash: String::new(),
            schema_version: CURRENT_SCHEMA_VERSION.to_string(),
            prompt_version: "gaming_transcript_v1".to_string(),
            skip_cache: false,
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
        let v: Value = serde_json::from_str(&clean).map_err(|e| {
            CoreError::Validation(format!(
                "Jawaban {} bukan JSON valid: {}",
                res.director_engine, e
            ))
        })?;
        Ok((gt::parse_drop(&v, words), res.director_engine))
    }

    /// Plan motion yang mengikuti aturan gaya klip; `None` = perilaku bawaan.
    /// `force_refresh`: true = lewati response cache (tombol Generate baru).
    pub async fn generate_motion_plan_styled(
        &self,
        transcript: &str,
        concept_id: Option<&str>,
        style: Option<&crate::style::ClipStyle>,
    ) -> Result<SemanticMotionPlan, CoreError> {
        self.generate_motion_plan_styled_ex(transcript, concept_id, style, false)
            .await
    }

    pub async fn generate_motion_plan_styled_ex(
        &self,
        transcript: &str,
        concept_id: Option<&str>,
        style: Option<&crate::style::ClipStyle>,
        force_refresh: bool,
    ) -> Result<SemanticMotionPlan, CoreError> {
        let system_instruction = Some(self.prompts.build_system_instruction());
        let user_prompt = self
            .prompts
            .build_styled_plan_prompt(concept_id, transcript, None, style);
        let brief_json = serde_json::json!({
            "concept_id": concept_id,
            "style_id": style.map(|s| s.id.as_str()),
            "style": style.map(|s| {
                crate::resolve::compute_seed(
                    &serde_json::to_string(s).unwrap_or_default(),
                    "style",
                )
            }),
        })
        .to_string();

        let req = DirectorExecutionRequest {
            task: "generate_motion_plan".to_string(),
            system_instruction,
            user_prompt,
            response_schema: Some(SemanticMotionPlan::generate_gemini_response_schema()),
            transcript_words_normalized: transcript.to_string(),
            brief_json,
            manifest_hash: self.prompts.manifest().digest(),
            schema_version: CURRENT_SCHEMA_VERSION.to_string(),
            prompt_version: self.prompts.prompt_version(),
            skip_cache: force_refresh,
        };

        let plan_result: Result<SemanticMotionPlan, CoreError> = async {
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
            let mut val: Value = serde_json::from_str(&clean)
                .map_err(|e| CoreError::Validation(format!("Invalid JSON: {}", e)))?;

            // Sanitasi numeric fields agar tidak pernah 'number out of range'
            if let Some(beats) = val.get_mut("beats").and_then(|b| b.as_array_mut()) {
                for beat in beats {
                    if let Some(s) = beat.get("start_ms").and_then(|v| v.as_f64()) {
                        beat["start_ms"] = serde_json::json!((s.max(0.0).round() as u64).min(u32::MAX as u64) as u32);
                    }
                    if let Some(e) = beat.get("end_ms").and_then(|v| v.as_f64()) {
                        beat["end_ms"] = serde_json::json!((e.max(0.0).round() as u64).min(u32::MAX as u64) as u32);
                    }
                    if let Some(prims) = beat.get_mut("primitives").and_then(|p| p.as_array_mut()) {
                        for prim in prims {
                            if let Some(x) = prim.get("x").and_then(|v| v.as_f64()) {
                                prim["x"] = serde_json::json!(x as f32);
                            }
                            if let Some(y) = prim.get("y").and_then(|v| v.as_f64()) {
                                prim["y"] = serde_json::json!(y as f32);
                            }
                            if let Some(w) = prim.get("width").and_then(|v| v.as_f64()) {
                                prim["width"] = serde_json::json!(w as f32);
                            }
                            if let Some(h) = prim.get("height").and_then(|v| v.as_f64()) {
                                prim["height"] = serde_json::json!(h as f32);
                            }
                        }
                    }
                }
            }

            let mut plan: SemanticMotionPlan = serde_json::from_value(val).map_err(|e| {
                CoreError::Validation(format!("Gagal parse SemanticMotionPlan dari AI: {}", e))
            })?;

            plan.director_engine = res.director_engine;
            plan.director_tier = res.director_tier;
            plan.fallback_trace = res.fallback_trace;
            plan.usage = res.usage;

            Ok(plan)
        }
        .await;

        // Respons rusak/terlalu tipis jangan dipakai ulang dari cache: regenerate harus memanggil model lagi
        if plan_result.as_ref().map_or(true, |p| p.beats.len() < 3) {
            self.router.evict(Role::DirectorPrimary, &req).await;
        }

        let mut plan = match plan_result {
            Ok(p) => p,
            Err(e) => {
                warn!("Gagal menghasilkan plan dari AI ({}), beralih ke RuleBasedDirector...", e);
                let mut def = RuleBasedDirector::new().create_default_plan(transcript, concept_id);
                def.fallback_trace.push(crate::director::FallbackTraceEntry {
                    model: "gemini_error_fallback".to_string(),
                    outcome: format!("error: {}", e),
                });
                def
            }
        };

        // Auto-repair & enrich: pastikan beats mencakup seluruh durasi klip hingga akhir
        let total_ms = RuleBasedDirector::new()
            .extract_max_ms(transcript)
            .unwrap_or(45000)
            .max(10000);

        if plan.beats.len() < 3 {
            warn!(
                "Model {} hanya mengembalikan {} beat gerakan! Melakukan auto-repair dengan fallback rule-based...",
                plan.director_engine,
                plan.beats.len()
            );
            let default_plan = RuleBasedDirector::new().create_default_plan(transcript, concept_id);
            if plan.beats.is_empty() {
                plan.beats = default_plan.beats;
            } else {
                let last_end = plan.beats.last().map(|b| b.end_ms).unwrap_or(0);
                for def_b in default_plan.beats {
                    if def_b.start_ms >= last_end {
                        plan.beats.push(def_b);
                    }
                }
            }
            if plan.canvas_theme == crate::spec::CanvasTheme::default() {
                plan.canvas_theme = default_plan.canvas_theme;
            }
            plan.fallback_trace.push(crate::director::FallbackTraceEntry {
                model: "auto_repair_beats".to_string(),
                outcome: "rule_based_beats_injected".to_string(),
            });
        }

        // Perpanjang beat hingga mencakup seluruh durasi klip (tidak berhenti di tengah video)
        let last_end = plan.beats.last().map(|b| b.end_ms).unwrap_or(0);
        if last_end < total_ms.saturating_sub(2000) {
            let mut cur_start = last_end;
            let mut beat_num = plan.beats.len() + 1;
            while cur_start < total_ms && plan.beats.len() < 12 {
                let cur_end = (cur_start + 5500).min(total_ms);
                let (cam, typo, sfx) = match beat_num % 4 {
                    0 => (
                        crate::spec::CameraAndLayout::CamPunchInSpeaker,
                        crate::spec::TypographyChoreography::TypoKineticSlam,
                        crate::spec::AudioSFXLayer::SfxWhooshSoft,
                    ),
                    1 => (
                        crate::spec::CameraAndLayout::CamSplitScreen,
                        crate::spec::TypographyChoreography::TypoHighlightBox,
                        crate::spec::AudioSFXLayer::SfxPopBubble,
                    ),
                    2 => (
                        crate::spec::CameraAndLayout::CamPanDocument,
                        crate::spec::TypographyChoreography::TypoKineticSlam,
                        crate::spec::AudioSFXLayer::SfxClickMechanical,
                    ),
                    _ => (
                        crate::spec::CameraAndLayout::CamStaticFull,
                        crate::spec::TypographyChoreography::TypoPillKaraoke,
                        crate::spec::AudioSFXLayer::SfxImpactLow,
                    ),
                };

                plan.beats.push(crate::spec::MotionBeat {
                    beat_id: format!("beat_{:03}", beat_num),
                    start_ms: cur_start,
                    end_ms: cur_end,
                    camera: cam,
                    typography: typo,
                    audio_sfx: Some(sfx),
                    energy_level: Some(5),
                    semantic_intent: None,
                    overlay_widget: None,
                    primitives: vec![],
                    repairs_applied: vec![],
                    ..Default::default()
                });

                cur_start = cur_end;
                beat_num += 1;
            }
        }

        // Pastikan setiap beat memiliki audio_sfx yang sinkron sesuai kamera & tipografi jika absen
        for (i, beat) in plan.beats.iter_mut().enumerate() {
            if beat.audio_sfx.is_none() {
                beat.audio_sfx = Some(match beat.camera {
                    crate::spec::CameraAndLayout::CamPunchInSpeaker => crate::spec::AudioSFXLayer::SfxWhooshSoft,
                    _ if i % 2 == 0 => crate::spec::AudioSFXLayer::SfxPopBubble,
                    _ => crate::spec::AudioSFXLayer::SfxClickMechanical,
                });
            }
        }

        // Validasi dan perbaikan otomatis safe zone & batasan
        let _ = MotionValidator::sanitize_and_validate(&mut plan, None);

        Ok(plan)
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
            skip_cache: false,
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
        self.generate_motion_plan_styled(transcript, concept_id, None).await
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
            skip_cache: false,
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
            user_prompt: user_prompt.clone(),
            response_schema: None,
            transcript_words_normalized: transcript.to_string(),
            brief_json: serde_json::json!({
                "prompt": crate::resolve::compute_seed(&user_prompt, "hook_prompt"),
            })
            .to_string(),
            manifest_hash: self.prompts.manifest().digest(),
            schema_version: CURRENT_SCHEMA_VERSION.to_string(),
            prompt_version: self.prompts.prompt_version(),
            skip_cache: false,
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
