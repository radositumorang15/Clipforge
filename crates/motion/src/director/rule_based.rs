use async_trait::async_trait;
use clipforge_core::CoreError;
use serde_json::{json, Value};

use super::{CreativeConceptPitch, CreativeDirector, HookTextResult};
use crate::director::sampler::ConstraintSampler;
use crate::resolve::compute_seed;
use crate::spec::{
    Anchor, AnimIn, AudioSFXLayer, BeatContent, BeatMode, CameraAndLayout, CameraKeyframe,
    CanvasTheme, ChoreographyItem, ColorToken, CompositionFamily, CustomComposition, Ease,
    EmphasisAnnotation, FontToken, FrameShape, Layer, LayerKind, MotionAxes, MotionBeat,
    SemanticMotionPlan, SfxCue, Shake, ShapeKind, TransitionSpec, TypographyChoreography,
    VideoTransform, CURRENT_PROMPT_VERSION, CURRENT_SCHEMA_VERSION,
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

        // Ekstrak teks transkrip riil jika dibungkus JSON
        let raw_text = if let Ok(val) = serde_json::from_str::<Value>(transcript) {
            val.get("transcript_words")
                .or_else(|| val.get("transcript"))
                .and_then(|v| v.as_str())
                .unwrap_or(transcript)
                .to_string()
        } else {
            transcript.to_string()
        };

        let total_ms = self.extract_max_ms(transcript).unwrap_or(45000).max(12000);

        let timed = timed_words(&raw_text);
        let rotate = timed.len() >= 6;
        let (segments, beat_timings) = if rotate {
            timed_segments(&timed, total_ms)
        } else {
            self.untimed_segments(&raw_text, total_ms)
        };
        let num_beats = segments.len();

        let seed = compute_seed(&raw_text, "clip_plan");
        let mut sampler = ConstraintSampler::default().with_seed(seed);
        let cards = sampler.sample_clip_plan(num_beats);

        let mut beats = Vec::new();
        for (i, seg) in segments.iter().enumerate() {
            let card = &cards[i % cards.len()];
            let (s_ms, e_ms) = beat_timings[i];
            // Kartu dan video bersih bergantian supaya tidak ada grafis yang menutup layar terus-menerus
            if rotate && i % 2 == 1 {
                let mut b = crate::pacing::breather(s_ms, e_ms, i);
                b.beat_id = format!("beat_{:03}", i + 1);
                beats.push(b);
                continue;
            }
            self.push_card_beat(&mut beats, i, seg, card, s_ms, e_ms);
        }

        SemanticMotionPlan {
            schema_version: CURRENT_SCHEMA_VERSION.to_string(),
            prompt_version: CURRENT_PROMPT_VERSION.to_string(),
            director_engine: "rule_based".to_string(),
            director_tier: "rule_based".to_string(),
            fallback_trace: vec![],
            usage: Default::default(),
            canvas_theme: theme,
            style_pack_id: Some("editorial_light".to_string()),
            archetype: Some("ARCHETYPE_HORMOZI_HYPE".to_string()),
            primary_font: Some("Montserrat-ExtraBold".to_string()),
            secondary_font: Some("PlayfairDisplay-Italic".to_string()),
            beats,
            ..Default::default()
        }
    }

    /// Transkrip tanpa timestamp: bagi rata menjadi 6 segmen proporsional panjang teks.
    fn untimed_segments(&self, raw_text: &str, total_ms: u32) -> (Vec<String>, Vec<(u32, u32)>) {
        // Pecah transkrip menjadi segmen kalimat atau frasa alami (PRD v4 §6 Aturan 4)
        let raw_sentences: Vec<String> = raw_text
            .split(['.', '!', '?', '\n'])
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && s.len() > 3)
            .collect();

        let mut segments: Vec<String> = raw_sentences;
        // Pastikan minimal 6 beat (sesuai constraint PRD dan tes)
        if segments.len() < 6 {
            let words: Vec<&str> = raw_text.split_whitespace().collect();
            if !words.is_empty() && words.len() >= 6 {
                segments.clear();
                let chunk_size = (words.len() as f64 / 6.0).ceil() as usize;
                for chunk in words.chunks(chunk_size.max(1)) {
                    segments.push(chunk.join(" "));
                }
            }
            while segments.len() < 6 {
                let idx = segments.len() + 1;
                segments.push(format!("Poin Penjelasan {}", idx));
            }
        } else if segments.len() > 8 {
            let step = (segments.len() as f64 / 6.0).ceil() as usize;
            let mut merged = Vec::new();
            for chunk in segments.chunks(step.max(1)) {
                merged.push(chunk.join(". "));
            }
            segments = merged;
        }

        segments.truncate(6);

        // Alokasikan start_ms & end_ms dinamis proporsional terhadap panjang teks tiap segmen
        let total_chars: usize = segments.iter().map(|s| s.chars().count().max(1)).sum();
        let mut beat_timings: Vec<(u32, u32)> = Vec::new();
        let mut current_ms = 0u32;
        for (i, seg) in segments.iter().enumerate() {
            let seg_chars = seg.chars().count().max(1);
            let seg_dur = if i == segments.len() - 1 {
                total_ms.saturating_sub(current_ms).max(1500)
            } else {
                (((seg_chars as f64) / (total_chars as f64)) * (total_ms as f64)).round() as u32
            };
            let end_ms = (current_ms + seg_dur.max(1500)).min(total_ms);
            beat_timings.push((current_ms, end_ms));
            current_ms = end_ms;
        }
        (segments, beat_timings)
    }

    fn push_card_beat(
        &self,
        beats: &mut Vec<MotionBeat>,
        i: usize,
        seg: &str,
        card: &crate::spec::ConstraintCard,
        s_ms: u32,
        e_ms: u32,
    ) {
        {
            let b_id = format!("beat_{:03}", i + 1);
            let beat_seed = compute_seed("rule_based", &b_id);

            // Ekstrak kata-kata kunci nyata dari segmen
            let clean_words: Vec<String> = seg
                .split_whitespace()
                .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_uppercase())
                .filter(|w| !w.is_empty())
                .collect();

            let headline = if clean_words.len() >= 3 {
                clean_words[..3].to_vec()
            } else if !clean_words.is_empty() {
                clean_words.clone()
            } else {
                vec!["POIN".to_string(), "UTAMA".to_string()]
            };

            let emphasis = if clean_words.len() >= 2 {
                vec![clean_words[1].clone()]
            } else {
                headline.clone()
            };

            let why = format!("Menyoroti frasa '{}' menggunakan komposisi {:?}", headline.join(" "), card.family);

            let sfx_id = match i {
                0 => "SFX_WHOOSH_SOFT",
                1 => "SFX_CLICK_MECHANICAL",
                2 => "SFX_POP_BUBBLE",
                3 => "SFX_CASH_CHIME",
                4 => "SFX_POWER_UP_RISER",
                _ => "SFX_IMPACT_LOW",
            };

            let (scale_to, dur_ms, ease, tilt_deg) = match card.family {
                CompositionFamily::PortraitBrollDuotone => (1.25, 350, Ease::OutCubic, 0.0),
                CompositionFamily::QuoteSerifOverBlur => (1.08, 450, Ease::OutCubic, 0.0),
                CompositionFamily::InterludeIconRow => (1.05, 400, Ease::Linear, 0.0),
                CompositionFamily::IconHeroZoom => (1.18, 500, Ease::InOutSine, -1.5),
                CompositionFamily::HandCircleEmphasis => (1.15, 400, Ease::OutCubic, 0.0),
                CompositionFamily::BadgePills => (1.12, 300, Ease::OutBack, -2.0),
                CompositionFamily::DuotoneFlashHit => (1.10, 600, Ease::InOutSine, 0.5),
                CompositionFamily::VignetteTitleCard => (1.08, 500, Ease::OutCubic, 0.0),
            };

            let transform = VideoTransform {
                frame: FrameShape::Full,
                scale_from: 1.0,
                scale_to,
                dur_ms,
                ease,
                tilt_deg,
                shake: if card.family == CompositionFamily::BadgePills {
                    Some(Shake { amp: 8.0, decay_ms: 200 })
                } else {
                    None
                },
                desaturate: 0.0,
                dim_surround: 0.0,
            };

            let (p1, p2, p3) = if clean_words.len() >= 3 {
                (clean_words[0].clone(), clean_words[1].clone(), clean_words[2].clone())
            } else if clean_words.len() == 2 {
                (clean_words[0].clone(), clean_words[1].clone(), "SUKSES".to_string())
            } else if clean_words.len() == 1 {
                (clean_words[0].clone(), "STRATEGI".to_string(), "HASIL".to_string())
            } else {
                ("MODAL".to_string(), "RETURN".to_string(), "HASIL".to_string())
            };

            let layers = match card.family {
                CompositionFamily::InterludeIconRow => {
                    let items = vec![
                        format!("01 | 🎯 {}", p1),
                        format!("02 | 📈 {}", p2),
                        format!("03 | 💰 {}", p3),
                    ];
                    vec![
                        Layer {
                            kind: LayerKind::Card,
                            items: Some(items),
                            pos: [0.5, 0.5],
                            anchor: Anchor::Center,
                            anim_in: AnimIn::RiseFade,
                            dur_ms: 400,
                            ..Default::default()
                        },
                        Layer {
                            kind: LayerKind::Text,
                            text: Some(headline.join(" ")),
                            font: Some(FontToken::SansBlack),
                            size: Some(48.0),
                            color: Some(ColorToken::Ink),
                            pos: [0.5, 0.28],
                            anchor: Anchor::Center,
                            anim_in: AnimIn::RiseFade,
                            dur_ms: 350,
                            ..Default::default()
                        },
                    ]
                }
                CompositionFamily::BadgePills => {
                    let items = vec![
                        format!("🏷️ {}", p1),
                        format!("🏷️ {}", p2),
                        format!("🏷️ {}", p3),
                    ];
                    vec![
                        Layer {
                            kind: LayerKind::Shape,
                            shape: Some(ShapeKind::Pill),
                            items: Some(items),
                            pos: [0.75, 0.45],
                            anchor: Anchor::Center,
                            anim_in: AnimIn::Pop,
                            dur_ms: 350,
                            ..Default::default()
                        },
                        Layer {
                            kind: LayerKind::Shape,
                            shape: Some(ShapeKind::ArrowCurved),
                            pos: [0.55, 0.48],
                            anchor: Anchor::Center,
                            anim_in: AnimIn::RiseFade,
                            dur_ms: 300,
                            ..Default::default()
                        },
                    ]
                }
                CompositionFamily::QuoteSerifOverBlur => {
                    let quote_text = seg.to_string();
                    vec![
                        Layer {
                            kind: LayerKind::Card,
                            pos: [0.5, 0.5],
                            anchor: Anchor::Center,
                            anim_in: AnimIn::RiseFade,
                            dur_ms: 400,
                            ..Default::default()
                        },
                        Layer {
                            kind: LayerKind::Text,
                            text: Some("PRINSIP UTAMA".to_string()),
                            font: Some(FontToken::SansBold),
                            size: Some(24.0),
                            color: Some(ColorToken::Accent),
                            pos: [0.5, 0.38],
                            anchor: Anchor::Center,
                            anim_in: AnimIn::RiseFade,
                            dur_ms: 300,
                            ..Default::default()
                        },
                        Layer {
                            kind: LayerKind::Text,
                            text: Some(format!("“{}”", quote_text)),
                            font: Some(FontToken::SerifItalic),
                            size: Some(36.0),
                            color: Some(ColorToken::Ink),
                            pos: [0.5, 0.52],
                            anchor: Anchor::Center,
                            anim_in: AnimIn::RiseFade,
                            dur_ms: 450,
                            ..Default::default()
                        },
                    ]
                }
                CompositionFamily::HandCircleEmphasis => {
                    vec![
                        Layer {
                            kind: LayerKind::Shape,
                            shape: Some(ShapeKind::CircleHand),
                            color: Some(ColorToken::Accent),
                            pos: [0.5, 0.65],
                            anchor: Anchor::Center,
                            anim_in: AnimIn::Draw,
                            dur_ms: 350,
                            ..Default::default()
                        },
                        Layer {
                            kind: LayerKind::Shape,
                            shape: Some(ShapeKind::ArrowCurved),
                            color: Some(ColorToken::Accent),
                            pos: [0.5, 0.55],
                            anchor: Anchor::Center,
                            anim_in: AnimIn::RiseFade,
                            dur_ms: 300,
                            ..Default::default()
                        },
                        Layer {
                            kind: LayerKind::Text,
                            text: Some(headline.join(" ")),
                            font: Some(FontToken::SansBlack),
                            size: Some(44.0),
                            color: Some(ColorToken::Accent),
                            pos: [0.5, 0.65],
                            anchor: Anchor::Center,
                            anim_in: AnimIn::RiseFade,
                            dur_ms: 350,
                            ..Default::default()
                        },
                    ]
                }
                CompositionFamily::IconHeroZoom => {
                    vec![
                        Layer {
                            kind: LayerKind::Card,
                            pos: [0.5, 0.5],
                            anchor: Anchor::Center,
                            anim_in: AnimIn::Pop,
                            dur_ms: 400,
                            ..Default::default()
                        },
                        Layer {
                            kind: LayerKind::Icon,
                            text: Some("📈".to_string()),
                            size: Some(64.0),
                            pos: [0.5, 0.44],
                            anchor: Anchor::Center,
                            anim_in: AnimIn::Pop,
                            dur_ms: 350,
                            ..Default::default()
                        },
                        Layer {
                            kind: LayerKind::Text,
                            text: Some(headline.join(" ")),
                            font: Some(FontToken::SansBlack),
                            size: Some(38.0),
                            color: Some(ColorToken::Accent),
                            pos: [0.5, 0.58],
                            anchor: Anchor::Center,
                            anim_in: AnimIn::RiseFade,
                            dur_ms: 350,
                            ..Default::default()
                        },
                    ]
                }
                CompositionFamily::VignetteTitleCard => {
                    vec![
                        Layer {
                            kind: LayerKind::Shape,
                            shape: Some(ShapeKind::Pill),
                            text: Some("KUNCI UTAMA".to_string()),
                            color: Some(ColorToken::Accent),
                            pos: [0.5, 0.35],
                            anchor: Anchor::Center,
                            anim_in: AnimIn::RiseFade,
                            dur_ms: 300,
                            ..Default::default()
                        },
                        Layer {
                            kind: LayerKind::Text,
                            text: Some(headline.join(" ")),
                            font: Some(FontToken::SansBlack),
                            size: Some(52.0),
                            color: Some(ColorToken::Ink),
                            pos: [0.5, 0.48],
                            anchor: Anchor::Center,
                            anim_in: AnimIn::RiseFade,
                            dur_ms: 400,
                            ..Default::default()
                        },
                    ]
                }
                _ => {
                    vec![
                        Layer {
                            kind: LayerKind::Text,
                            text: Some(headline.join(" ")),
                            font: Some(FontToken::SansBlack),
                            size: Some(44.0),
                            color: Some(ColorToken::Accent),
                            pos: [0.5, 0.72],
                            anchor: Anchor::Center,
                            anim_in: AnimIn::RiseFade,
                            dur_ms: 350,
                            ..Default::default()
                        },
                    ]
                }
            };

            let content = BeatContent {
                headline: headline.clone(),
                emphasis_words: emphasis,
                ..Default::default()
            };

            let family_cam = match card.family {
                CompositionFamily::PortraitBrollDuotone => CameraAndLayout::CamPunchInSpeaker,
                CompositionFamily::QuoteSerifOverBlur => CameraAndLayout::Motion12CreepingTensionPush,
                CompositionFamily::InterludeIconRow => CameraAndLayout::CamStaticFull,
                CompositionFamily::IconHeroZoom => CameraAndLayout::Motion11PunchInChinFocus,
                CompositionFamily::HandCircleEmphasis => CameraAndLayout::CamPunchInSpeaker,
                CompositionFamily::BadgePills => CameraAndLayout::Motion12CreepingTensionPush,
                CompositionFamily::DuotoneFlashHit => CameraAndLayout::Motion14ImpactEarthquakeShake,
                CompositionFamily::VignetteTitleCard => CameraAndLayout::CamStaticFull,
            };

            let typo = match card.family {
                CompositionFamily::PortraitBrollDuotone => TypographyChoreography::Typo02Staircase2wordContrast,
                CompositionFamily::QuoteSerifOverBlur => TypographyChoreography::Typo07BlackoutSingleSerifFlash,
                CompositionFamily::InterludeIconRow => TypographyChoreography::Typo01ErgonomicChinKaraoke,
                CompositionFamily::IconHeroZoom => TypographyChoreography::Typo13SlotMachineNumberRoll,
                CompositionFamily::HandCircleEmphasis => TypographyChoreography::Typo14MarkerHighlightSwipe,
                CompositionFamily::BadgePills => TypographyChoreography::Typo10PillBoxSlideTracker,
                CompositionFamily::DuotoneFlashHit => TypographyChoreography::Typo21NeonGlowPulseKeyword,
                CompositionFamily::VignetteTitleCard => TypographyChoreography::Typo01ErgonomicChinKaraoke,
            };

            let start_sec = (s_ms as f32) / 1000.0;
            let (enter_tr, exit_tr, keyframes, micro_items, annos) = match card.family {
                CompositionFamily::InterludeIconRow => (
                    Some(TransitionSpec {
                        transition_type: "PAPER_SLIDE_UP".to_string(),
                        duration: 0.28,
                        sfx: Some("paper_slide".to_string()),
                    }),
                    Some(TransitionSpec {
                        transition_type: "FILM_BURN_FLASH".to_string(),
                        duration: 0.35,
                        sfx: Some("film_burn".to_string()),
                    }),
                    vec![
                        CameraKeyframe {
                            t: start_sec + 0.1,
                            zoom: 1.0,
                            x: 0.0,
                            y: 0.0,
                            target_ids: vec![],
                            bg_blur: 0.0,
                            sfx: None,
                        },
                        CameraKeyframe {
                            t: start_sec + 1.8,
                            zoom: 1.75,
                            x: 0.0,
                            y: 0.0,
                            target_ids: vec!["item_2".to_string(), "item_3".to_string()],
                            bg_blur: 8.0,
                            sfx: Some("whoosh_fast".to_string()),
                        },
                    ],
                    vec![
                        ChoreographyItem {
                            id: "item_1".to_string(),
                            label: p1.clone(),
                            icon: "university".to_string(),
                            appear_t: start_sec + 0.3,
                            sfx: Some("pop_bubble".to_string()),
                            badge: None,
                        },
                        ChoreographyItem {
                            id: "item_2".to_string(),
                            label: p2.clone(),
                            icon: "house".to_string(),
                            appear_t: start_sec + 0.8,
                            sfx: Some("pop_bubble".to_string()),
                            badge: None,
                        },
                        ChoreographyItem {
                            id: "item_3".to_string(),
                            label: p3.clone(),
                            icon: "reading".to_string(),
                            appear_t: start_sec + 1.3,
                            sfx: Some("pop_bubble".to_string()),
                            badge: None,
                        },
                    ],
                    vec![],
                ),
                CompositionFamily::HandCircleEmphasis => (
                    None,
                    None,
                    vec![],
                    vec![],
                    vec![EmphasisAnnotation {
                        annotation_type: "HAND_DRAWN_RED_OVAL".to_string(),
                        target_id: p1.clone(),
                        appear_t: start_sec + 0.25,
                        duration: 0.38,
                        sfx: Some("marker_draw".to_string()),
                    }],
                ),
                CompositionFamily::BadgePills => (
                    Some(TransitionSpec {
                        transition_type: "ZOOM_IN_BOUNCE".to_string(),
                        duration: 0.30,
                        sfx: Some("paper_slide_02".to_string()),
                    }),
                    None,
                    vec![],
                    vec![
                        ChoreographyItem {
                            id: "pill_1".to_string(),
                            label: p1.clone(),
                            icon: "deal_handshake".to_string(),
                            appear_t: start_sec + 0.2,
                            sfx: Some("pop_bubble".to_string()),
                            badge: Some("7 JAM".to_string()),
                        },
                        ChoreographyItem {
                            id: "pill_2".to_string(),
                            label: p2.clone(),
                            icon: "money_stack".to_string(),
                            appear_t: start_sec + 0.6,
                            sfx: Some("pop_bubble".to_string()),
                            badge: Some("5 JAM".to_string()),
                        },
                        ChoreographyItem {
                            id: "pill_3".to_string(),
                            label: p3.clone(),
                            icon: "chart_growth".to_string(),
                            appear_t: start_sec + 1.0,
                            sfx: Some("pop_bubble".to_string()),
                            badge: Some("2 JAM".to_string()),
                        },
                    ],
                    vec![],
                ),
                _ => (None, None, vec![], vec![], vec![]),
            };

            beats.push(MotionBeat {
                beat_id: b_id,
                start_ms: s_ms,
                end_ms: e_ms,
                camera: family_cam,
                typography: typo,
                audio_sfx: Some(AudioSFXLayer::SfxWhooshSoft),
                energy_level: Some(8),
                energy: 8,
                semantic_intent: Some("generative_beat".to_string()),
                family: Some(card.family),
                mode: BeatMode::Custom,
                axes: Some(MotionAxes {
                    layout: Some(card.layout.clone()),
                    reveal: Some(card.reveal.clone()),
                    emphasis: Some(card.emphasis.clone()),
                    camera: Some(card.camera.clone()),
                    ..Default::default()
                }),
                constraint_card: Some(card.clone()),
                why: Some(why),
                content: Some(content),
                custom: Some(CustomComposition {
                    video: transform,
                    layers,
                    background: None,
                }),
                enter_transition: enter_tr,
                exit_transition: exit_tr,
                camera_keyframes: keyframes,
                micro_items,
                annotations: annos,
                sfx: Some(SfxCue {
                    id: sfx_id.to_string(),
                    at_word: 0,
                }),
                seed: beat_seed,
                repairs_applied: vec!["generative_card_assigned".to_string()],
                ..Default::default()
            });
        }
    }
}

/// Kata bertimestamp dari format `[1200ms-1500ms] kata`.
fn timed_words(text: &str) -> Vec<(u32, u32, String)> {
    let mut out = Vec::new();
    let mut pending: Option<(u32, u32)> = None;
    for tok in text.split_whitespace() {
        if let Some(inner) = tok.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
            let parse = |s: &str| s.trim().trim_end_matches("ms").parse::<u32>().ok();
            if let Some((a, b)) = inner.split_once('-') {
                if let (Some(a), Some(b)) = (parse(a), parse(b)) {
                    pending = Some((a, b));
                    continue;
                }
            }
        }
        if let Some((a, b)) = pending.take() {
            out.push((a, b, tok.to_string()));
        }
    }
    out
}

/// Segmen ~3.5 detik dari waktu ucapan asli, dipotong di akhir kalimat atau jeda bicara.
fn timed_segments(words: &[(u32, u32, String)], total_ms: u32) -> (Vec<String>, Vec<(u32, u32)>) {
    const TARGET_MS: u32 = 3500;
    let mut segs: Vec<(u32, u32, Vec<&str>)> = Vec::new();
    let mut cur: Vec<&str> = Vec::new();
    let mut seg_start = 0u32;
    for (k, (s, e, w)) in words.iter().enumerate() {
        if cur.is_empty() {
            seg_start = if segs.is_empty() { 0 } else { *s };
        }
        cur.push(w);
        let len = e.saturating_sub(seg_start);
        let pause = words.get(k + 1).map(|n| n.0.saturating_sub(*e)).unwrap_or(0);
        let sentence_end = w.ends_with(['.', '!', '?']);
        if len >= crate::pacing::MAX_BEAT_MS
            || (len >= TARGET_MS && (sentence_end || pause > 250 || w.ends_with(',')))
            || (len >= crate::pacing::MIN_BEAT_MS * 2 && (sentence_end || pause > 600))
        {
            segs.push((seg_start, *e, std::mem::take(&mut cur)));
        }
    }
    if !cur.is_empty() {
        match segs.last_mut() {
            Some(last) if words.last().map(|w| w.1).unwrap_or(0).saturating_sub(seg_start) < crate::pacing::MIN_BEAT_MS => {
                last.2.extend(cur);
            }
            _ => segs.push((seg_start, words.last().map(|w| w.1).unwrap_or(total_ms), cur)),
        }
    }
    // Sambungkan tanpa celah dan tutup sampai akhir klip
    for k in 1..segs.len() {
        segs[k].0 = segs[k - 1].1;
    }
    if let Some(last) = segs.last_mut() {
        last.1 = last.1.max(total_ms);
    }
    segs.truncate(crate::validator::MAX_BEATS);
    let texts = segs.iter().map(|(_, _, w)| w.join(" ")).collect();
    let timings = segs.iter().map(|(s, e, _)| (*s, *e)).collect();
    (texts, timings)
}

#[cfg(test)]
mod timed_tests {
    use super::*;

    #[test]
    fn timed_transcript_gives_short_clean_beats() {
        let transcript: String = (0..120)
            .map(|i| {
                let w = if i % 10 == 9 { "investasi." } else { "bunga" };
                format!("[{}ms-{}ms] {} ", i * 370, i * 370 + 300, w)
            })
            .collect();
        let plan = RuleBasedDirector::new().create_default_plan(&transcript, None);
        assert!(plan.beats.len() >= 10, "{}", plan.beats.len());
        for b in &plan.beats {
            assert!(b.end_ms - b.start_ms <= crate::pacing::MAX_BEAT_MS + 1500, "{} {}-{}", b.beat_id, b.start_ms, b.end_ms);
            let text = serde_json::to_string(b).unwrap().to_lowercase();
            assert!(!text.contains("ms-"), "tag waktu bocor di {}", b.beat_id);
        }
        assert!(plan.beats.iter().any(crate::pacing::is_breather));
        assert!(plan.beats.windows(2).all(|w| w[0].end_ms == w[1].start_ms));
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
            ..Default::default()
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
