use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::manifest::MotionManifest;

pub const PROMPT_SYSTEM: &str = include_str!("../../prompts/director/v3.system.md");
pub const PROMPT_SUGGEST_CONCEPTS: &str =
    include_str!("../../prompts/director/v3.suggest_concepts.md");
pub const PROMPT_GENERATE_PLAN: &str =
    include_str!("../../prompts/director/v3.generate_plan.md");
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

    /// Menghitung versi prompt berbasis hash isi prompt (§9.2, PRD v3.0)
    pub fn prompt_version(&self) -> String {
        let mut hasher = Sha256::new();
        hasher.update(PROMPT_SYSTEM.as_bytes());
        hasher.update(PROMPT_GENERATE_PLAN.as_bytes());
        let hash = format!("{:x}", hasher.finalize());
        format!("director/v3:{}", &hash[..8])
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

    /// User prompt untuk generate_plan
    pub fn build_generate_plan_prompt(
        &self,
        concept_id: Option<&str>,
        transcript: &str,
        brief: Option<&Value>,
    ) -> String {
        let manifest_val = self.manifest.summary_value();
        let brief_val = brief.cloned().unwrap_or_else(|| json!({}));

        json!({
            "task": "generate_motion_plan",
            "concept_id": concept_id,
            "transcript_words": transcript,
            "brief": brief_val,
            "manifest": manifest_val,
            "requirements": [
                "WAJIB merancang minimal 3 hingga 10 beats berkesinambungan yang mencakup seluruh rentang transkrip dari awal (0ms) sampai akhir video (end_ms beat terakhir = total durasi video).",
                "Array 'beats' DILARANG KOSONG.",
                "DILARANG KERAS mengulang template statis 4-beat yang sama untuk setiap video. Analisis makna, tensi, dan emosi tiap kalimat secara mendalam untuk menentukan kamera dan tipografi yang tepat:",
                "- HOOK AWAL / PERNYATAAN MENGEJUTKAN: Gunakan MOTION_11_PUNCH_IN_CHIN_FOCUS atau MOTION_14_IMPACT_EARTHQUAKE_SHAKE dengan TYPO_02_STAIRCASE_2WORD_CONTRAST atau TYPO_09_KINETIC_SPRING_SLAM (SFX_WHOOSH_SOFT / SFX_IMPACT_PUNCH).",
                "- ANGKA, PERSENTASE, NOMINAL UANG, BIAYA: Gunakan MOTION_14_IMPACT_EARTHQUAKE_SHAKE atau MOTION_11_PUNCH_IN_CHIN_FOCUS dengan TYPO_13_SLOT_MACHINE_NUMBER_ROLL atau TYPO_08_GIANT_NUMBER_SERIES_HEADER (SFX_CASH_CHIME / SFX_IMPACT_LOW).",
                "- PERTANYAAN, KERAGUAN, SINDIRAN/MITOS: Gunakan MOTION_15_DUTCH_TILT_SARCASM atau MOTION_12_CREEPING_TENSION_PUSH dengan TYPO_16_SPLIT_LEFT_RIGHT_ANTITHESIS atau TYPO_05_ITALIC_TOP_BOLD_BOTTOM (SFX_RECORD_SCRATCH).",
                "- DAFTAR POIN, TIPS, LANGKAH-LANGKAH, RINCIAN: Gunakan MOTION_04_SPLIT_LEFT_PILL_CASCADE_RIGHT atau MOTION_18_BENTO_3GRID_DASHBOARD dengan TYPO_10_PILL_BOX_SLIDE_TRACKER atau TYPO_14_MARKER_HIGHLIGHT_SWIPE (SFX_POP_BUBBLE).",
                "- JEDA DRAMATIS, BABAK BARU, POLA INTERUPSI: Gunakan MOTION_06_INTERLUDE_BLACKOUT_FOCUS atau MOTION_07_INTERLUDE_WHITE_STUDIO dengan TYPO_07_BLACKOUT_SINGLE_SERIF_FLASH (SFX_CLICK_MECHANICAL).",
                "- PENJELASAN SANTAI / NARASI NORMAL: Gunakan MOTION_01_FLOATING_SILVER_CARD, MOTION_02_FLOATING_DARK_BOKEH_3D, atau MOTION_30_BREATHING_MINIMAL_FRAME dengan TYPO_01_ERGONOMIC_CHIN_KARAOKE.",
                "- KLIMAKS / PENUTUP: Gunakan MOTION_29_DOUBLE_PUNCH_COMBO atau MOTION_28_SHRINK_TO_END_CARD dengan TYPO_21_NEON_GLOW_PULSE_KEYWORD atau TYPO_03_STAIRCASE_3WORD_SERIF_CLIMAX.",
                "Pilihlah ID kamera dan tipografi yang berbeda antar-beat berturutan agar video selalu dinamis dan tidak membosankan."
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
