use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::manifest::MotionManifest;

pub const PROMPT_SYSTEM: &str = include_str!("../../prompts/director/v4.system.md");
pub const PROMPT_SUGGEST_CONCEPTS: &str =
    include_str!("../../prompts/director/v3.suggest_concepts.md");
pub const PROMPT_GENERATE_PLAN: &str =
    include_str!("../../prompts/director/v4.generate_plan.md");
pub const PROMPT_REVISE_BEAT: &str = include_str!("../../prompts/director/v3.revise_beat.md");
pub const PROMPT_HOOK_TEXT: &str = include_str!("../../prompts/director/v3.hook_text.md");

#[derive(Default)]
pub struct PromptManager {
    manifest: MotionManifest,
}

impl PromptManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_manifest(manifest: MotionManifest) -> Self {
        Self { manifest }
    }

    /// Menghitung versi prompt berbasis hash isi prompt (§9.2, PRD v3.0, v4.1)
    pub fn prompt_version(&self) -> String {
        let mut hasher = Sha256::new();
        hasher.update(PROMPT_SYSTEM.as_bytes());
        hasher.update(PROMPT_GENERATE_PLAN.as_bytes());
        let hash = format!("{:x}", hasher.finalize());
        format!("{}:{}", crate::spec::CURRENT_PROMPT_VERSION, &hash[..8])
    }

    /// System instruction murni tanpa interpolasi transkrip (mencegah prompt injection)
    pub fn build_system_instruction(&self) -> String {
        PROMPT_SYSTEM.to_string()
    }

    /// User prompt untuk suggest_concepts dengan transkrip sebagai payload JSON aman
    pub fn build_suggest_concepts_prompt(&self, transcript: &str, brief: Option<&Value>) -> String {
        let manifest_val = self.manifest.summary_value();
        let brief_val = brief.cloned().unwrap_or_else(|| json!({}));

        json!({
            "task": "suggest_concepts",
            "transcript_words": transcript,
            "brief": brief_val,
            "manifest": manifest_val,
            "constraints": {
                "count": 3
            }
        })
        .to_string()
    }

    /// User prompt untuk generate_plan dengan injeksi kartu batasan S1 dan Style Pack v4.1
    pub fn build_generate_plan_prompt(
        &self,
        concept_id: Option<&str>,
        transcript: &str,
        brief: Option<&Value>,
    ) -> String {
        let manifest_val = self.manifest.summary_value();
        let brief_val = brief.cloned().unwrap_or_else(|| json!({}));

        let mut sampler = super::sampler::ConstraintSampler::default();
        let cards = sampler.sample_clip_plan(6);

        json!({
            "task": "generate_motion_plan",
            "concept_id": concept_id,
            "style_pack_id": "editorial_light",
            "transcript_words": transcript,
            "brief": brief_val,
            "manifest": manifest_val,
            "constraint_cards": cards,
            "requirements": [
                "WAJIB merancang minimal 3 hingga 10 beats berkesinambungan yang mencakup seluruh rentang transkrip dari awal (0ms) sampai akhir video (end_ms beat terakhir = total durasi video).",
                "Array 'beats' DILARANG KOSONG.",
                "DILARANG KERAS mengulang template statis 4-beat yang sama (PUNCH_IN -> SPLIT -> PAN -> STATIC). Gunakan 8 Famili Komposisi dan Constraint Cards yang diberikan.",
                "Setiap beat WAJIB memiliki 'family' (portrait_broll_duotone, quote_serif_over_blur, interlude_icon_row, icon_hero_zoom, hand_circle_emphasis, badge_pills, duotone_flash_hit, vignette_title_card).",
                "Sertakan 'enter_transition' (PAPER_SLIDE_UP, ZOOM_IN_BOUNCE) dan 'exit_transition' (FILM_BURN_FLASH) serta 'micro_items', 'camera_keyframes', dan 'annotations' untuk transisi dan zoom dinamis sekelas @rafzzedit.",
                "Tentukan 'mode' ('generative' atau 'template'), 'content' (headline, number, list_items), 'custom' (video transform & layers), dan 'why' (alasan visual sinematik).",
                "Pilihlah ID famili dan tipografi yang berbeda antar-beat berturutan agar video selalu dinamis dan kaya visual."
            ],
            "constraints": {
                "min_beats": 3,
                "max_beats": 12,
                "max_primitives_per_beat": 20
            }
        })
        .to_string()
    }

    /// User prompt untuk revise_beat
    pub fn build_revise_beat_prompt(&self, beat_id: &str, instruction: &str) -> String {
        let manifest_val = self.manifest.summary_value();

        json!({
            "task": "revise_beat",
            "beat_id": beat_id,
            "instruction": instruction,
            "manifest": manifest_val
        })
        .to_string()
    }

    /// User prompt untuk hook_text
    pub fn build_hook_text_prompt(&self, transcript: &str) -> String {
        json!({
            "task": "generate_hook_text",
            "transcript": transcript,
            "constraints": {
                "max_words": 6
            }
        })
        .to_string()
    }

    pub fn manifest(&self) -> &MotionManifest {
        &self.manifest
    }
}
