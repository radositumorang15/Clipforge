use async_trait::async_trait;
use clipforge_core::CoreError;
use serde_json::{json, Value};

use super::{CreativeConceptPitch, CreativeDirector, HookTextResult};
use crate::spec::{
    CameraAndLayout, CanvasTheme, CURRENT_PROMPT_VERSION, CURRENT_SCHEMA_VERSION, MotionBeat,
    SemanticMotionPlan, TypographyChoreography,
};

/// Director deterministik tanpa LLM sebagai jaring pengaman terakhir (PRD §4.1, G5).
/// Menghasilkan rencana motion dan teks hook yang selalu valid tanpa koneksi internet.
#[derive(Debug, Clone, Default)]
pub struct RuleBasedDirector;

impl RuleBasedDirector {
    pub fn new() -> Self {
        Self
    }

    /// Eksekusi tugas rule-based langsung dari string prompt (untuk DirectorRouter fallback).
    pub fn execute_task(&self, task: &str, user_prompt: &str) -> Result<String, CoreError> {
        match task {
            "suggest_concepts" => {
                let concepts = self.default_concepts();
                serde_json::to_string(&concepts).map_err(|e| {
                    CoreError::Validation(format!("Gagal serialisasi rule-based concepts: {}", e))
                })
            }
            "generate_motion_plan" => {
                let plan = self.create_default_plan(user_prompt, None);
                serde_json::to_string(&plan).map_err(|e| {
                    CoreError::Validation(format!("Gagal serialisasi rule-based plan: {}", e))
                })
            }
            "revise_beat" => {
                let beat = json!({
                    "beat_id": "beat_001",
                    "camera": "CAM_STATIC_FULL",
                    "typography": "TYPO_PILL_KARAOKE",
                    "audio_sfx": null,
                    "primitives": [],
                    "repairs_applied": ["rule_based_revision_applied"]
                });
                serde_json::to_string(&beat).map_err(|e| {
                    CoreError::Validation(format!("Gagal serialisasi rule-based revise_beat: {}", e))
                })
            }
            "generate_hook_text" => {
                let hook = self.extract_hook_headline(user_prompt);
                let res = json!({
                    "hook_headline": hook,
                    "director_tier": "rule_based",
                    "director_engine": "rule_based"
                });
                serde_json::to_string(&res).map_err(|e| {
                    CoreError::Validation(format!("Gagal serialisasi rule-based hook_text: {}", e))
                })
            }
            _ => {
                let plan = self.create_default_plan(user_prompt, None);
                serde_json::to_string(&plan).map_err(|e| {
                    CoreError::Validation(format!("Gagal serialisasi fallback task: {}", e))
                })
            }
        }
    }

    fn default_concepts(&self) -> Vec<CreativeConceptPitch> {
        vec![
            CreativeConceptPitch {
                id: "concept_clean_studio".to_string(),
                name: "Clean Studio".to_string(),
                description: "Subtitle modern dengan pill highlight, visual minimalis dan profesional tanpa elemen bergerak berlebih.".to_string(),
                style: "clean_studio".to_string(),
            },
            CreativeConceptPitch {
                id: "concept_kinetic_bold".to_string(),
                name: "Kinetic Bold".to_string(),
                description: "Animasi tipografi dinamis, efek pop warna kontras tinggi untuk menarik perhatian awal di feed Shorts/TikTok.".to_string(),
                style: "kinetic_bold".to_string(),
            },
            CreativeConceptPitch {
                id: "concept_paper_doc".to_string(),
                name: "Paper Documentary".to_string(),
                description: "Teks bergaya editorial hangat dengan nuansa dokumenter dan transisi halus.".to_string(),
                style: "paper_doc".to_string(),
            },
        ]
    }

    fn extract_hook_headline(&self, text: &str) -> String {
        let clean = text.trim();
        if clean.is_empty() {
            return "FAKTA MENARIK!".to_string();
        }

        // Jika text berupa payload JSON (mis. {"transcript": "..."}), ekstrak transkripnya
        let extracted: Option<String> = serde_json::from_str::<Value>(clean)
            .ok()
            .and_then(|val| val.get("transcript").and_then(|v| v.as_str()).map(|s| s.to_string()));
        let target_text = extracted.as_deref().unwrap_or(clean);

        // Cari kalimat pertama atau ambil hingga 6 kata pertama
        let first_sentence = target_text
            .split(['.', '!', '?', '\n'])
            .next()
            .unwrap_or(target_text);
        let words: Vec<&str> = first_sentence.split_whitespace().collect();
        if words.is_empty() {
            "FAKTA MENARIK!".to_string()
        } else if words.len() <= 6 {
            words.join(" ").to_uppercase()
        } else {
            format!("{}...", words[..6].join(" ").to_uppercase())
        }
    }

    fn create_default_plan(
        &self,
        _transcript: &str,
        concept_id: Option<&str>,
    ) -> SemanticMotionPlan {
        let theme = match concept_id {
            Some(c) if c.contains("paper") => CanvasTheme::ThemePaperDoc,
            Some(c) if c.contains("kinetic") => CanvasTheme::ThemeNeonCyber,
            _ => CanvasTheme::ThemeCleanStudio,
        };

        let typo = match concept_id {
            Some(c) if c.contains("kinetic") => TypographyChoreography::TypoKineticSlam,
            _ => TypographyChoreography::TypoPillKaraoke,
        };

        let beat = MotionBeat {
            beat_id: "beat_001".to_string(),
            start_ms: 0,
            end_ms: 45000,
            camera: CameraAndLayout::CamStaticFull,
            typography: typo,
            audio_sfx: None,
            primitives: vec![],
            repairs_applied: vec!["rule_based_default_plan".to_string()],
        };

        SemanticMotionPlan {
            schema_version: CURRENT_SCHEMA_VERSION.to_string(),
            prompt_version: CURRENT_PROMPT_VERSION.to_string(),
            director_engine: "rule_based".to_string(),
            director_tier: "rule_based".to_string(),
            fallback_trace: vec![],
            usage: Default::default(),
            canvas_theme: theme,
            beats: vec![beat],
        }
    }
}

#[async_trait]
impl CreativeDirector for RuleBasedDirector {
    async fn suggest_concepts(
        &self,
        _transcript: &str,
    ) -> Result<Vec<CreativeConceptPitch>, CoreError> {
        Ok(self.default_concepts())
    }

    async fn generate_motion_plan(
        &self,
        transcript: &str,
        concept_id: Option<&str>,
    ) -> Result<SemanticMotionPlan, CoreError> {
        Ok(self.create_default_plan(transcript, concept_id))
    }

    async fn revise_beat(
        &self,
        beat_id: &str,
        _instruction: &str,
    ) -> Result<Value, CoreError> {
        let beat = json!({
            "beat_id": beat_id,
            "camera": "CAM_STATIC_FULL",
            "typography": "TYPO_PILL_KARAOKE",
            "audio_sfx": null,
            "primitives": [],
            "repairs_applied": ["rule_based_revision_applied"]
        });
        Ok(beat)
    }

    async fn generate_hook_text(&self, transcript: &str) -> Result<HookTextResult, CoreError> {
        let headline = self.extract_hook_headline(transcript);
        Ok(HookTextResult {
            hook_headline: headline,
            director_tier: "rule_based".to_string(),
            director_engine: "rule_based".to_string(),
            fallback_trace: vec![],
            usage: Default::default(),
        })
    }
}
