use async_trait::async_trait;
use clipforge_core::CoreError;
use serde_json::{json, Value};

use super::{CreativeConceptPitch, CreativeDirector, HookTextResult};
use crate::spec::{
    AudioSFXLayer, CameraAndLayout, CanvasTheme, CURRENT_PROMPT_VERSION, CURRENT_SCHEMA_VERSION,
    MotionBeat, SemanticMotionPlan, TypographyChoreography,
};

/// Director deterministik tanpa LLM sebagai jaring pengaman terakhir (PRD §4.1, G5).
/// Menghasilkan rencana motion dan teks hook yang selalu valid dan kreatif tanpa koneksi internet.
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
                    "camera": "MOTION_11_PUNCH_IN_CHIN_FOCUS",
                    "typography": "TYPO_02_STAIRCASE_2WORD_CONTRAST",
                    "audio_sfx": "SFX_WHOOSH_SOFT",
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
        let words: Vec<&str> = first_sentence
            .split_whitespace()
            .filter(|w| !w.starts_with('[') && !w.ends_with(']'))
            .collect();
        if words.is_empty() {
            "FAKTA MENARIK!".to_string()
        } else if words.len() <= 6 {
            words.join(" ").to_uppercase()
        } else {
            format!("{}...", words[..6].join(" ").to_uppercase())
        }
    }

    pub fn extract_max_ms(&self, text: &str) -> Option<u32> {
        let mut max_ms = 0u32;
        for part in text.split('[') {
            if let Some((_, end_part)) = part.split(']').next().and_then(|inner| inner.split_once('-')) {
                let num_str = end_part.trim_end_matches("ms").trim();
                if let Ok(ms) = num_str.parse::<u32>() {
                    max_ms = max_ms.max(ms);
                }
            }
        }
        if max_ms > 0 { Some(max_ms) } else { None }
    }

    pub fn create_default_plan(
        &self,
        transcript: &str,
        concept_id: Option<&str>,
    ) -> SemanticMotionPlan {
        let theme = match concept_id {
            Some(c) if c.contains("paper") => CanvasTheme::ThemePaperDoc,
            Some(c) if c.contains("kinetic") => CanvasTheme::ThemeNeonCyber,
            _ => CanvasTheme::ThemeCleanStudio,
        };

        let lower = transcript.to_lowercase();
        let has_money_or_numbers = lower.contains('%')
            || lower.contains("juta")
            || lower.contains("ribu")
            || lower.contains("rp")
            || lower.contains("persen")
            || lower.contains("gaji")
            || lower.contains("biaya")
            || lower.contains("omset")
            || lower.contains("untung");

        let has_questions_or_skepticism = lower.contains('?')
            || lower.contains("kenapa")
            || lower.contains("mengapa")
            || lower.contains("tapi")
            || lower.contains("apakah")
            || lower.contains("kok")
            || lower.contains("salah")
            || lower.contains("bukan")
            || lower.contains("jangan");

        let has_list_or_steps = lower.contains("tips")
            || lower.contains("alasan")
            || lower.contains("cara")
            || lower.contains("poin")
            || lower.contains("pertama")
            || lower.contains("kedua")
            || lower.contains("ketiga")
            || lower.contains("langkah")
            || lower.contains("daftar");

        let total_ms = self.extract_max_ms(transcript).unwrap_or(45000).max(10000);
        let b1_end = ((total_ms as f64) * 0.12).round() as u32; // ~5s
        let b2_end = ((total_ms as f64) * 0.28).round() as u32; // ~12s
        let b3_end = ((total_ms as f64) * 0.46).round() as u32; // ~20s
        let b4_end = ((total_ms as f64) * 0.65).round() as u32; // ~29s
        let b5_end = ((total_ms as f64) * 0.84).round() as u32; // ~38s
        let b6_end = total_ms;

        // Beat 1: Hook Pembuka Berenergi Tinggi
        let (b1_cam, b1_typo, b1_sfx) = if has_money_or_numbers {
            (
                CameraAndLayout::Motion14ImpactEarthquakeShake,
                TypographyChoreography::Typo13SlotMachineNumberRoll,
                AudioSFXLayer::SfxCashChime,
            )
        } else {
            (
                CameraAndLayout::Motion11PunchInChinFocus,
                TypographyChoreography::Typo02Staircase2wordContrast,
                AudioSFXLayer::SfxWhooshSoft,
            )
        };

        // Beat 2: Penjelasan Masalah / Pertanyaan Kritis
        let (b2_cam, b2_typo, b2_sfx) = if has_questions_or_skepticism {
            (
                CameraAndLayout::Motion15DutchTiltSarcasm,
                TypographyChoreography::Typo16SplitLeftRightAntithesis,
                AudioSFXLayer::SfxRecordScratch,
            )
        } else {
            (
                CameraAndLayout::Motion02FloatingDarkBokeh3d,
                TypographyChoreography::Typo09KineticSpringSlam,
                AudioSFXLayer::SfxClickMechanical,
            )
        };

        // Beat 3: Pemaparan Poin / Solusi Bento Card
        let (b3_cam, b3_typo, b3_sfx) = if has_list_or_steps {
            (
                CameraAndLayout::Motion04SplitLeftPillCascadeRight,
                TypographyChoreography::Typo10PillBoxSlideTracker,
                AudioSFXLayer::SfxPopBubble,
            )
        } else {
            (
                CameraAndLayout::Motion18Bento3gridDashboard,
                TypographyChoreography::Typo14MarkerHighlightSwipe,
                AudioSFXLayer::SfxPopBubble,
            )
        };

        // Beat 4: Jeda Reflektif / Kanvas Interlude
        let (b4_cam, b4_typo, b4_sfx) = (
            CameraAndLayout::Motion07InterludeWhiteStudio,
            TypographyChoreography::Typo07BlackoutSingleSerifFlash,
            AudioSFXLayer::SfxClickMechanical,
        );

        // Beat 5: Penegasan Klimaks Double Punch
        let (b5_cam, b5_typo, b5_sfx) = (
            CameraAndLayout::Motion29DoublePunchCombo,
            TypographyChoreography::Typo21NeonGlowPulseKeyword,
            AudioSFXLayer::SfxPowerUpRiser,
        );

        // Beat 6: Outro dan Kesimpulan
        let (b6_cam, b6_typo, b6_sfx) = (
            CameraAndLayout::Motion28ShrinkToEndCard,
            TypographyChoreography::Typo01ErgonomicChinKaraoke,
            AudioSFXLayer::SfxImpactLow,
        );

        let beats = vec![
            MotionBeat {
                beat_id: "beat_001".to_string(),
                start_ms: 0,
                end_ms: b1_end,
                camera: b1_cam,
                typography: b1_typo,
                audio_sfx: Some(b1_sfx),
                energy_level: Some(9),
                semantic_intent: Some("hook_opening".to_string()),
                overlay_widget: None,
                primitives: vec![],
                repairs_applied: vec!["creative_hook_assigned".to_string()],
            },
            MotionBeat {
                beat_id: "beat_002".to_string(),
                start_ms: b1_end,
                end_ms: b2_end,
                camera: b2_cam,
                typography: b2_typo,
                audio_sfx: Some(b2_sfx),
                energy_level: Some(7),
                semantic_intent: Some("problem_statement".to_string()),
                overlay_widget: None,
                primitives: vec![],
                repairs_applied: vec!["critical_twist_assigned".to_string()],
            },
            MotionBeat {
                beat_id: "beat_003".to_string(),
                start_ms: b2_end,
                end_ms: b3_end,
                camera: b3_cam,
                typography: b3_typo,
                audio_sfx: Some(b3_sfx),
                energy_level: Some(7),
                semantic_intent: Some("bento_solution".to_string()),
                overlay_widget: None,
                primitives: vec![],
                repairs_applied: vec!["points_breakdown_assigned".to_string()],
            },
            MotionBeat {
                beat_id: "beat_004".to_string(),
                start_ms: b3_end,
                end_ms: b4_end,
                camera: b4_cam,
                typography: b4_typo,
                audio_sfx: Some(b4_sfx),
                energy_level: Some(6),
                semantic_intent: Some("studio_interlude".to_string()),
                overlay_widget: None,
                primitives: vec![],
                repairs_applied: vec!["interlude_assigned".to_string()],
            },
            MotionBeat {
                beat_id: "beat_005".to_string(),
                start_ms: b4_end,
                end_ms: b5_end,
                camera: b5_cam,
                typography: b5_typo,
                audio_sfx: Some(b5_sfx),
                energy_level: Some(8),
                semantic_intent: Some("climax_punch".to_string()),
                overlay_widget: None,
                primitives: vec![],
                repairs_applied: vec!["climax_double_punch_assigned".to_string()],
            },
            MotionBeat {
                beat_id: "beat_006".to_string(),
                start_ms: b5_end,
                end_ms: b6_end,
                camera: b6_cam,
                typography: b6_typo,
                audio_sfx: Some(b6_sfx),
                energy_level: Some(5),
                semantic_intent: Some("outro_resolution".to_string()),
                overlay_widget: None,
                primitives: vec![],
                repairs_applied: vec!["outro_endcard_assigned".to_string()],
            },
        ];

        SemanticMotionPlan {
            schema_version: CURRENT_SCHEMA_VERSION.to_string(),
            prompt_version: CURRENT_PROMPT_VERSION.to_string(),
            director_engine: "rule_based".to_string(),
            director_tier: "rule_based".to_string(),
            fallback_trace: vec![],
            usage: Default::default(),
            canvas_theme: theme,
            archetype: Some("ARCHETYPE_HORMOZI_HYPE".to_string()),
            primary_font: Some("Montserrat-ExtraBold".to_string()),
            secondary_font: Some("PlayfairDisplay-Italic".to_string()),
            beats,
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
    ) -> Result<serde_json::Value, CoreError> {
        let beat = MotionBeat {
            beat_id: beat_id.to_string(),
            start_ms: 0,
            end_ms: 5000,
            camera: CameraAndLayout::Motion11PunchInChinFocus,
            typography: TypographyChoreography::Typo02Staircase2wordContrast,
            audio_sfx: Some(AudioSFXLayer::SfxWhooshSoft),
            energy_level: Some(8),
            semantic_intent: Some("revised".to_string()),
            overlay_widget: None,
            primitives: vec![],
            repairs_applied: vec!["rule_based_revised".to_string()],
        };
        serde_json::to_value(beat)
            .map_err(|e| CoreError::Validation(format!("Gagal serialisasi revisi beat: {}", e)))
    }

    async fn generate_hook_text(&self, transcript: &str) -> Result<HookTextResult, CoreError> {
        let hook = self.extract_hook_headline(transcript);
        Ok(HookTextResult {
            hook_headline: hook,
            director_tier: "rule_based".to_string(),
            director_engine: "rule_based".to_string(),
            fallback_trace: vec![],
            usage: Default::default(),
        })
    }
}
