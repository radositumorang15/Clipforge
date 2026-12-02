//! AI Composition Planner & Template Rules for Gaming Motion Engine (Phase 5).
//!
//! Separated from AI Director V1/V2 (`crates/scoring`) and `ClipStyle`:
//! - Models the 6 PRD §13 Gaming Motion Templates as configuration data.
//! - Evaluates multi-signal gameplay/facecam/audio/transcript evidence (loudness alone
//!   never triggers clutch/kill layout changes).
//! - Enforces cooldowns, minimum segment duration, HUD occlusion safety, and safe
//!   fallback when region detection is uncertain.
//! - Preserves all `locked` and `manual` segments during AI re-analysis.

use serde::{Deserialize, Serialize};

use crate::gaming_composition::{
    CanvasSpec, CompositionLayer, CompositionLayout, CompositionSegment, CompositionTransition,
    ConfidenceScores, EasingKind, GamingCompositionPlan, LayerKeyframe, LayerSourceRegion,
    NormalizedRect, SegmentOrigin, SourceAnalysis, TransitionKind,
    GAMING_COMPOSITION_SCHEMA_VERSION,
};
use crate::gaming_motion_template::{find_motion_template, MotionSequence, MotionTrigger};
use crate::gaming_region_tracker::MIN_AUTO_FACECAM_CONFIDENCE;

/// Configuration data for a Gaming Motion Template (PRD §13).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GamingMotionTemplate {
    pub id: String,
    pub default_layout: CompositionLayout,
    pub allowed_layouts: Vec<CompositionLayout>,
    pub default_transition: CompositionTransition,
    pub min_segment_ms: u32,
    pub max_segment_ms: u32,
    pub cooldown_ms: u32,
    pub require_approval_below_confidence: f32,
}

/// Look up one of the 6 PRD §13 Gaming Motion Templates (or map `gaming_*` style IDs).
pub fn gaming_motion_template(id: &str) -> GamingMotionTemplate {
    let key = match id {
        "gaming_neon_pulse" | "gaming_dynamic_pro" => "gaming_dynamic_pro",
        "gaming_dark_clutch" | "gaming_clutch_focus" => "gaming_clutch_focus",
        "gaming_reaction_cam" => "gaming_reaction_cam",
        "gaming_cinematic_story" | "gaming_cinematic_flow" => "gaming_cinematic_flow",
        "gaming_clean_esports" | "gaming_esports_split" => "gaming_esports_split",
        "gaming_arcade_retro" | "gaming_storytelling" => "gaming_storytelling",
        _ => "gaming_dynamic_pro",
    };

    match key {
        "gaming_clutch_focus" => GamingMotionTemplate {
            id: key.to_string(),
            default_layout: CompositionLayout::ClassicGrid,
            allowed_layouts: vec![
                CompositionLayout::OriginalFit,
                CompositionLayout::ClassicGrid,
                CompositionLayout::ClutchFocus,
                CompositionLayout::GameplayFocus,
            ],
            default_transition: CompositionTransition {
                kind: TransitionKind::SmoothScale,
                duration_ms: 300,
                easing: EasingKind::EaseOut,
            },
            min_segment_ms: 2000,
            max_segment_ms: 12000,
            cooldown_ms: 3000,
            require_approval_below_confidence: 0.72,
        },
        "gaming_reaction_cam" => GamingMotionTemplate {
            id: key.to_string(),
            default_layout: CompositionLayout::FacecamPip,
            allowed_layouts: vec![
                CompositionLayout::OriginalFit,
                CompositionLayout::FacecamPip,
                CompositionLayout::FacecamFocus,
                CompositionLayout::ClassicGrid,
            ],
            default_transition: CompositionTransition {
                kind: TransitionKind::Slide,
                duration_ms: 320,
                easing: EasingKind::EaseOut,
            },
            min_segment_ms: 2000,
            max_segment_ms: 10000,
            cooldown_ms: 2500,
            require_approval_below_confidence: 0.70,
        },
        "gaming_cinematic_flow" => GamingMotionTemplate {
            id: key.to_string(),
            default_layout: CompositionLayout::AsymmetricSplit,
            allowed_layouts: vec![
                CompositionLayout::OriginalFit,
                CompositionLayout::AsymmetricSplit,
                CompositionLayout::GameplayFocus,
                CompositionLayout::FacecamFocus,
            ],
            default_transition: CompositionTransition {
                kind: TransitionKind::SmoothScale,
                duration_ms: 420,
                easing: EasingKind::EaseInOut,
            },
            min_segment_ms: 3500,
            max_segment_ms: 18000,
            cooldown_ms: 4000,
            require_approval_below_confidence: 0.75,
        },
        "gaming_esports_split" => GamingMotionTemplate {
            id: key.to_string(),
            default_layout: CompositionLayout::FacecamPip,
            allowed_layouts: vec![
                CompositionLayout::OriginalFit,
                CompositionLayout::FacecamPip,
                CompositionLayout::AsymmetricSplit,
                CompositionLayout::GameplayFocus,
            ],
            default_transition: CompositionTransition {
                kind: TransitionKind::MaskReveal,
                duration_ms: 300,
                easing: EasingKind::EaseOut,
            },
            min_segment_ms: 2500,
            max_segment_ms: 15000,
            cooldown_ms: 3000,
            require_approval_below_confidence: 0.70,
        },
        "gaming_storytelling" => GamingMotionTemplate {
            id: key.to_string(),
            default_layout: CompositionLayout::ClassicGrid,
            allowed_layouts: vec![
                CompositionLayout::OriginalFit,
                CompositionLayout::ClassicGrid,
                CompositionLayout::GameplayFocus,
                CompositionLayout::FacecamFocus,
                CompositionLayout::TripleZone,
            ],
            default_transition: CompositionTransition {
                kind: TransitionKind::Slide,
                duration_ms: 350,
                easing: EasingKind::EaseInOut,
            },
            min_segment_ms: 3000,
            max_segment_ms: 15000,
            cooldown_ms: 3500,
            require_approval_below_confidence: 0.72,
        },
        _ => GamingMotionTemplate {
            id: "gaming_dynamic_pro".to_string(),
            default_layout: CompositionLayout::ClassicGrid,
            allowed_layouts: vec![
                CompositionLayout::OriginalFit,
                CompositionLayout::ClassicGrid,
                CompositionLayout::GameplayFocus,
                CompositionLayout::FacecamFocus,
                CompositionLayout::FacecamPip,
            ],
            default_transition: CompositionTransition {
                kind: TransitionKind::SmoothScale,
                duration_ms: 320,
                easing: EasingKind::EaseOut,
            },
            min_segment_ms: 2200,
            max_segment_ms: 14000,
            cooldown_ms: 3000,
            require_approval_below_confidence: 0.70,
        },
    }
}

/// Multi-signal event candidate evaluated by the AI Composition Planner (PRD §7D).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct GamingEventSignal {
    pub start_ms: u32,
    pub end_ms: u32,
    pub audio_energy: f32,
    pub visual_activity: f32,
    pub facecam_reaction: f32,
    pub scene_change: bool,
    pub transcript_emphasis: bool,
    pub director_highlight_score: f32,
    pub manual_marker: bool,
}

impl GamingEventSignal {
    /// Count independent corroborating signals besides raw audio loudness (PRD §7D).
    fn corroborating_count(&self) -> u8 {
        let mut c = 0u8;
        if self.visual_activity >= 0.60 {
            c += 1;
        }
        if self.facecam_reaction >= 0.65 {
            c += 1;
        }
        if self.scene_change {
            c += 1;
        }
        if self.transcript_emphasis {
            c += 1;
        }
        if self.director_highlight_score >= 0.65 {
            c += 1;
        }
        if self.manual_marker {
            c += 2;
        }
        c
    }
}

fn build_layers_for_planner(
    layout: CompositionLayout,
    analysis: &SourceAnalysis,
) -> Vec<CompositionLayer> {
    let gp_crop = analysis
        .gameplay_region
        .as_ref()
        .map(|r| r.rect().clamped())
        .unwrap_or_else(NormalizedRect::full);
    let fc_crop = analysis
        .facecam_region
        .as_ref()
        .map(|r| r.rect().clamped());

    let mk = |id: &str,
              src: LayerSourceRegion,
              crop: Option<NormalizedRect>,
              x: f32,
              y: f32,
              w: f32,
              h: f32,
              z: i32| CompositionLayer {
        id: id.to_string(),
        source_region: src,
        crop_rect: crop,
        x,
        y,
        width: w,
        height: h,
        scale: 1.0,
        rotation_deg: 0.0,
        opacity: 1.0,
        anchor: [0.5, 0.5],
        z_index: z,
        corner_radius: 0.0,
        border_width: 0.0,
        border_color: None,
        shadow: 0.0,
    };

    match layout {
        CompositionLayout::OriginalFit => vec![mk(
            "original_layer",
            LayerSourceRegion::FullSource,
            Some(NormalizedRect::full()),
            0.0,
            0.0,
            1.0,
            1.0,
            0,
        )],
        CompositionLayout::ClassicGrid => vec![
            mk("facecam_layer", LayerSourceRegion::Facecam, fc_crop, 0.0, 0.0, 1.0, 0.38, 1),
            mk("gameplay_layer", LayerSourceRegion::Gameplay, Some(gp_crop), 0.0, 0.38, 1.0, 0.62, 0),
        ],
        CompositionLayout::GameplayFocus => {
            let mut layers = vec![mk(
                "gameplay_layer",
                LayerSourceRegion::Gameplay,
                Some(gp_crop),
                0.0,
                0.0,
                1.0,
                1.0,
                0,
            )];
            if fc_crop.is_some() {
                let mut pip = mk(
                    "facecam_layer",
                    LayerSourceRegion::Facecam,
                    fc_crop,
                    0.72,
                    0.76,
                    0.23,
                    0.14,
                    1,
                );
                pip.corner_radius = 0.02;
                pip.border_width = 0.002;
                pip.border_color = Some("#FFFFFF".to_string());
                layers.push(pip);
            }
            layers
        }
        CompositionLayout::ClutchFocus => {
            let mut layers = vec![mk(
                "gameplay_layer",
                LayerSourceRegion::Gameplay,
                Some(gp_crop),
                0.0,
                0.0,
                1.0,
                1.0,
                0,
            )];
            if fc_crop.is_some() {
                let mut pip = mk(
                    "facecam_layer",
                    LayerSourceRegion::Facecam,
                    fc_crop,
                    0.76,
                    0.79,
                    0.19,
                    0.12,
                    1,
                );
                pip.corner_radius = 0.02;
                pip.border_width = 0.002;
                pip.border_color = Some("#FF4057".to_string());
                layers.push(pip);
            }
            layers
        }
        CompositionLayout::FacecamFocus => vec![
            mk("facecam_layer", LayerSourceRegion::Facecam, fc_crop, 0.0, 0.0, 1.0, 0.72, 1),
            mk("gameplay_layer", LayerSourceRegion::Gameplay, Some(gp_crop), 0.0, 0.72, 1.0, 0.28, 0),
        ],
        CompositionLayout::FacecamPip => {
            let mut pip = mk(
                "facecam_layer",
                LayerSourceRegion::Facecam,
                fc_crop,
                0.68,
                0.70,
                0.28,
                0.18,
                1,
            );
            pip.corner_radius = 0.02;
            pip.border_width = 0.003;
            pip.border_color = Some("#FFFFFF".to_string());
            vec![
                mk("gameplay_layer", LayerSourceRegion::Gameplay, Some(gp_crop), 0.0, 0.0, 1.0, 1.0, 0),
                pip,
            ]
        }
        CompositionLayout::AsymmetricSplit => vec![
            mk("gameplay_layer", LayerSourceRegion::Gameplay, Some(gp_crop), 0.0, 0.0, 1.0, 0.65, 0),
            mk("facecam_layer", LayerSourceRegion::Facecam, fc_crop, 0.0, 0.65, 1.0, 0.35, 1),
        ],
        CompositionLayout::TripleZone => vec![
            mk("gameplay_layer", LayerSourceRegion::Gameplay, Some(gp_crop), 0.0, 0.0, 1.0, 0.56, 0),
            mk("facecam_layer", LayerSourceRegion::Facecam, fc_crop, 0.0, 0.56, 1.0, 0.28, 1),
            mk("info_panel_layer", LayerSourceRegion::InfoPanel, None, 0.0, 0.84, 1.0, 0.16, 2),
        ],
    }
}

/// Generate a non-destructive `GamingCompositionPlan` from detected regions and event signals.
pub fn plan_gaming_composition(
    clip_duration_ms: u32,
    template: &GamingMotionTemplate,
    analysis: &SourceAnalysis,
    hud_occlusion_risk: f32,
    signals: &[GamingEventSignal],
    existing_plan: Option<&GamingCompositionPlan>,
) -> GamingCompositionPlan {
    let dur_ms = clip_duration_ms.max(1000);
    let fc_conf = analysis
        .facecam_region
        .as_ref()
        .map(|r| r.confidence)
        .unwrap_or(0.0);
    let gp_conf = analysis
        .gameplay_region
        .as_ref()
        .map(|r| r.confidence)
        .unwrap_or(0.7);
    let has_reliable_facecam = fc_conf >= MIN_AUTO_FACECAM_CONFIDENCE;

    let baseline_layout = if has_reliable_facecam {
        template.default_layout
    } else {
        CompositionLayout::OriginalFit
    };

    let mut proposals: Vec<(u32, u32, CompositionLayout, f32, ConfidenceScores, Vec<String>, Vec<String>)> =
        Vec::new();
    let mut last_switch_end = 0u32;

    let mut sorted_sigs = signals.to_vec();
    sorted_sigs.sort_by_key(|s| (s.start_ms, s.end_ms));

    for sig in sorted_sigs {
        let s = sig.start_ms.min(dur_ms.saturating_sub(template.min_segment_ms));
        let e = sig.end_ms.min(dur_ms).max(s + template.min_segment_ms);
        if e > dur_ms || s < last_switch_end.saturating_add(template.cooldown_ms) && !proposals.is_empty() {
            continue;
        }
        if !proposals.is_empty() && s < proposals.last().unwrap().1 {
            continue;
        }

        let corrob = sig.corroborating_count();
        let mut evidence = Vec::new();
        let mut warnings = Vec::new();

        // Loudness alone must never trigger clutch/kill layout switches (PRD §7D).
        let (chosen, ev_conf) = if sig.audio_energy >= 0.75 && corrob == 0 {
            warnings.push(
                "Lonjakan audio tanpa bukti visual/facecam pendukung; mempertahankan layout dasar."
                    .to_string(),
            );
            evidence.push("Audio peak terdeteksi tanpa konfirmasi sinyal lain.".to_string());
            (baseline_layout, 0.42)
        } else if sig.facecam_reaction >= 0.72
            && has_reliable_facecam
            && template.allowed_layouts.contains(&CompositionLayout::FacecamFocus)
        {
            evidence.push(format!(
                "Reaksi facecam terdeteksi (skor {:.2}); memfokuskan facecam.",
                sig.facecam_reaction
            ));
            (
                CompositionLayout::FacecamFocus,
                (0.50 * sig.facecam_reaction + 0.50 * fc_conf).clamp(0.0, 1.0),
            )
        } else if (sig.visual_activity >= 0.68 || sig.director_highlight_score >= 0.72 || sig.manual_marker)
            && corrob >= 1
        {
            let target = if template.allowed_layouts.contains(&CompositionLayout::ClutchFocus) {
                CompositionLayout::ClutchFocus
            } else if template.allowed_layouts.contains(&CompositionLayout::GameplayFocus) {
                CompositionLayout::GameplayFocus
            } else {
                baseline_layout
            };
            evidence.push(format!(
                "Aktivitas gameplay tinggi (visual {:.2}, director {:.2}).",
                sig.visual_activity, sig.director_highlight_score
            ));
            if hud_occlusion_risk >= 0.45 {
                warnings.push("Risiko oklusi HUD sedang/tinggi; tinjau crop sebelum export.".to_string());
            }
            (
                target,
                (0.45 * sig.visual_activity.max(sig.director_highlight_score) + 0.55 * gp_conf)
                    .clamp(0.0, 1.0),
            )
        } else {
            continue;
        };

        let scores = ConfidenceScores {
            event_confidence: ev_conf,
            facecam_tracking_confidence: fc_conf,
            gameplay_region_confidence: gp_conf,
            composition_fit_score: ev_conf,
            hud_occlusion_risk: hud_occlusion_risk.clamp(0.0, 1.0),
            transition_suitability: 0.85,
            temporal_stability: 0.88,
        };
        last_switch_end = e;
        proposals.push((s, e, chosen, ev_conf, scores, evidence, warnings));
    }

    // Fill timeline gaps with baseline layout so the full clip duration is covered cleanly.
    let mut ai_segments = Vec::new();
    let mut cursor = 0u32;
    let mut idx = 1usize;

    let push_baseline = |out: &mut Vec<CompositionSegment>, idx: &mut usize, start_ms: u32, end_ms: u32| {
        if end_ms <= start_ms {
            return;
        }
        let mut warnings = Vec::new();
        let mut evidence = vec!["Layout dasar segmen gaming.".to_string()];
        if !has_reliable_facecam {
            warnings.push("Deteksi facecam belum meyakinkan; memakai original_fit.".to_string());
            evidence = vec!["Fallback aman original_fit.".to_string()];
        }
        out.push(CompositionSegment {
            id: format!("gme_seg_{:03}", *idx),
            start_ms,
            end_ms,
            layout: baseline_layout,
            origin: SegmentOrigin::Ai,
            confidence: if has_reliable_facecam { fc_conf.min(0.95) } else { 0.50 },
            scores: Some(ConfidenceScores {
                event_confidence: 0.65,
                facecam_tracking_confidence: fc_conf,
                gameplay_region_confidence: gp_conf,
                composition_fit_score: if has_reliable_facecam { 0.82 } else { 0.55 },
                hud_occlusion_risk: hud_occlusion_risk.clamp(0.0, 1.0),
                transition_suitability: 0.90,
                temporal_stability: 0.92,
            }),
            locked: false,
            enabled: true,
            revision: 1,
            transition_in: CompositionTransition::cut(),
            transition_out: CompositionTransition::cut(),
            layers: build_layers_for_planner(baseline_layout, analysis),
            keyframes: Vec::new(),
            evidence,
            warnings,
        });
        *idx += 1;
    };

    for (s, e, layout, conf, scores, evidence, warnings) in proposals {
        if s > cursor {
            push_baseline(&mut ai_segments, &mut idx, cursor, s);
        }
        let tr_in = if ai_segments.is_empty() {
            CompositionTransition::cut()
        } else {
            template.default_transition.clone()
        };
        ai_segments.push(CompositionSegment {
            id: format!("gme_seg_{:03}", idx),
            start_ms: s,
            end_ms: e,
            layout,
            origin: SegmentOrigin::Ai,
            confidence: conf,
            scores: Some(scores),
            locked: false,
            enabled: true,
            revision: 1,
            transition_in: tr_in,
            transition_out: CompositionTransition::cut(),
            layers: build_layers_for_planner(layout, analysis),
            keyframes: Vec::new(),
            evidence,
            warnings,
        });
        idx += 1;
        cursor = e;
    }

    if cursor < dur_ms {
        push_baseline(&mut ai_segments, &mut idx, cursor, dur_ms);
    }

    if let Some(prev) = existing_plan {
        let mut merged = prev.clone();
        merged.template_id = Some(template.id.clone());
        merged.source_analysis = analysis.clone();
        merged.merge_ai_suggestions(ai_segments);
        merged
    } else {
        GamingCompositionPlan {
            schema_version: GAMING_COMPOSITION_SCHEMA_VERSION,
            template_id: Some(template.id.clone()),
            motion_template_id: None,
            canvas: CanvasSpec::default(),
            source_analysis: analysis.clone(),
            segments: ai_segments,
            motion_sequences: Vec::new(),
        }
    }
}

/// Instantiate one of the 9 temporal Motion Templates scaled to `clip_duration_ms`,
/// preserving `locked` / `manual` segments and syncing `segments` + `motion_sequences`.
pub fn plan_gaming_motion_with_template(
    clip_duration_ms: u32,
    motion_template_id: &str,
    layout_override: Option<CompositionLayout>,
    analysis: &SourceAnalysis,
    hud_occlusion_risk: f32,
    existing_plan: Option<&GamingCompositionPlan>,
) -> GamingCompositionPlan {
    plan_gaming_motion_with_template_signals(
        clip_duration_ms,
        motion_template_id,
        layout_override,
        analysis,
        hud_occlusion_risk,
        &[],
        existing_plan,
    )
}

fn build_segment_from_sequence(
    seq: &MotionSequence,
    s_ms: u32,
    e_ms: u32,
    layout_override: Option<CompositionLayout>,
    analysis: &SourceAnalysis,
    hud_occlusion_risk: f32,
    template_name: &str,
    confidence: f32,
) -> (MotionSequence, CompositionSegment) {
    let layout = layout_override.unwrap_or(seq.composition_layout);
    let seg_dur = e_ms.saturating_sub(s_ms).max(200);
    let seq_span = seq.end_ms.saturating_sub(seq.start_ms).max(200) as f64;
    let kf_scale = seg_dur as f64 / seq_span;

    let mut scaled_seq = seq.clone();
    scaled_seq.start_ms = s_ms;
    scaled_seq.end_ms = e_ms;
    scaled_seq.composition_layout = layout;
    for k in &mut scaled_seq.gameplay_keyframes {
        k.timestamp_ms = ((k.timestamp_ms as f64 * kf_scale).round() as u32).min(seg_dur);
    }
    for k in &mut scaled_seq.facecam_keyframes {
        k.timestamp_ms = ((k.timestamp_ms as f64 * kf_scale).round() as u32).min(seg_dur);
    }

    let seg_kfs: Vec<LayerKeyframe> = scaled_seq
        .facecam_keyframes
        .iter()
        .map(|k| LayerKeyframe {
            layer_id: "facecam_layer".to_string(),
            time_ms: k.timestamp_ms,
            x: Some(k.position_x),
            y: Some(k.position_y),
            width: None,
            height: None,
            scale: Some(k.scale_x),
            opacity: Some(k.opacity),
            easing: EasingKind::EaseOut,
        })
        .collect();

    let seg = CompositionSegment {
        id: scaled_seq.id.clone(),
        start_ms: s_ms,
        end_ms: e_ms,
        layout,
        origin: SegmentOrigin::Ai,
        confidence,
        scores: Some(ConfidenceScores {
            event_confidence: confidence,
            facecam_tracking_confidence: analysis
                .facecam_region
                .as_ref()
                .map(|r| r.confidence)
                .unwrap_or(0.5),
            gameplay_region_confidence: analysis
                .gameplay_region
                .as_ref()
                .map(|r| r.confidence)
                .unwrap_or(0.8),
            composition_fit_score: confidence,
            hud_occlusion_risk: hud_occlusion_risk.clamp(0.0, 1.0),
            transition_suitability: 0.90,
            temporal_stability: 0.90,
        }),
        locked: false,
        enabled: true,
        revision: 1,
        transition_in: scaled_seq.transition_in.clone(),
        transition_out: scaled_seq.transition_out.clone(),
        layers: build_layers_for_planner(layout, analysis),
        keyframes: seg_kfs,
        evidence: vec![format!("Template {} ({:?})", template_name, scaled_seq.trigger_type)],
        warnings: vec![],
    };
    (scaled_seq, seg)
}

/// Generate a moment-driven `GamingCompositionPlan` from a Gaming Motion Studio template.
/// Short clips scale the template sequences directly; longer clips use Anchor + Motif choreography
/// so peak motifs keep crisp 1.8–3.2s timing anchored to audio/highlight signals.
pub fn plan_gaming_motion_with_template_signals(
    clip_duration_ms: u32,
    motion_template_id: &str,
    layout_override: Option<CompositionLayout>,
    analysis: &SourceAnalysis,
    hud_occlusion_risk: f32,
    signals: &[GamingEventSignal],
    existing_plan: Option<&GamingCompositionPlan>,
) -> GamingCompositionPlan {
    let dur_ms = clip_duration_ms.max(1500);
    let def = find_motion_template(motion_template_id);
    let tpl_total = def
        .motion_sequences
        .last()
        .map(|s| s.end_ms)
        .unwrap_or(9000)
        .max(1000);
    let fc_conf = analysis
        .facecam_region
        .as_ref()
        .map(|r| r.confidence)
        .unwrap_or(0.55);

    let mut sequences: Vec<MotionSequence> = Vec::new();
    let mut segments: Vec<CompositionSegment> = Vec::new();

    if dur_ms <= (tpl_total as f64 * 1.45).round() as u32 || def.motion_sequences.len() <= 1 {
        let scale_t = dur_ms as f64 / tpl_total as f64;
        for (i, seq) in def.motion_sequences.iter().enumerate() {
            let s_ms = ((seq.start_ms as f64 * scale_t).round() as u32).min(dur_ms.saturating_sub(200));
            let e_ms = if i + 1 == def.motion_sequences.len() {
                dur_ms
            } else {
                ((seq.end_ms as f64 * scale_t).round() as u32)
                    .max(s_ms + 200)
                    .min(dur_ms)
            };
            let conf = if seq.trigger_type == MotionTrigger::Baseline {
                (0.76 + fc_conf * 0.12).clamp(0.65, 0.92)
            } else {
                (0.84 + fc_conf * 0.10).clamp(0.75, 0.96)
            };
            let (s, seg) = build_segment_from_sequence(
                seq,
                s_ms,
                e_ms,
                layout_override,
                analysis,
                hud_occlusion_risk,
                &def.name,
                conf,
            );
            sequences.push(s);
            segments.push(seg);
        }
    } else {
        let baseline_seq = def
            .motion_sequences
            .iter()
            .find(|s| s.trigger_type == MotionTrigger::Baseline)
            .unwrap_or(&def.motion_sequences[0]);
        let motifs: Vec<&MotionSequence> = {
            let non_base: Vec<&MotionSequence> = def
                .motion_sequences
                .iter()
                .filter(|s| s.trigger_type != MotionTrigger::Baseline)
                .collect();
            if non_base.is_empty() {
                def.motion_sequences.iter().collect()
            } else {
                non_base
            }
        };

        // 1. Hook Burst (0..2.2s)
        let hook_end = 2200u32.min(dur_ms.saturating_sub(1500));
        let mut hook_seq = def.motion_sequences[0].clone();
        hook_seq.id = format!("{}_hook", def.id);
        let (s0, seg0) = build_segment_from_sequence(
            &hook_seq,
            0,
            hook_end,
            layout_override,
            analysis,
            hud_occlusion_risk,
            &def.name,
            (0.85 + fc_conf * 0.08).clamp(0.78, 0.95),
        );
        sequences.push(s0);
        segments.push(seg0);

        // 2. Collect peak anchor timestamps (min 5.5s spacing)
        let mut peaks: Vec<(u32, f32)> = signals
            .iter()
            .filter(|s| s.start_ms >= hook_end + 1200 && s.start_ms + 2200 <= dur_ms.saturating_sub(1800))
            .map(|s| {
                let score = s.director_highlight_score.max(s.audio_energy).max(s.visual_activity);
                (s.start_ms, score)
            })
            .filter(|&(_, sc)| sc >= 0.55)
            .collect();
        peaks.sort_by_key(|p| p.0);

        let mut chosen_peaks: Vec<(u32, f32)> = Vec::new();
        for (t, sc) in peaks {
            if chosen_peaks.last().is_none_or(|&(pt, _)| t >= pt + 5500) {
                chosen_peaks.push((t, sc));
            }
        }
        if chosen_peaks.is_empty() {
            let mut t = hook_end + 4000;
            while t + 2600 <= dur_ms.saturating_sub(2000) {
                chosen_peaks.push((t, 0.72));
                t += 8500;
            }
        }

        // 3. Interleave Baseline Breathers + Fixed-Duration Peak Motifs
        let mut cursor = hook_end;
        for (idx, (peak_start, sig_score)) in chosen_peaks.into_iter().enumerate() {
            if peak_start > cursor + 400 {
                let mut base = baseline_seq.clone();
                base.id = format!("{}_base_{idx}", def.id);
                let (sb, segb) = build_segment_from_sequence(
                    &base,
                    cursor,
                    peak_start,
                    layout_override,
                    analysis,
                    hud_occlusion_risk,
                    &def.name,
                    (0.74 + fc_conf * 0.12).clamp(0.65, 0.90),
                );
                sequences.push(sb);
                segments.push(segb);
                cursor = peak_start;
            }

            let motif_tpl = motifs[idx % motifs.len()];
            let motif_dur = motif_tpl
                .end_ms
                .saturating_sub(motif_tpl.start_ms)
                .clamp(1800, 3200);
            let motif_end = (cursor + motif_dur).min(dur_ms.saturating_sub(1200));
            if motif_end > cursor + 500 {
                let mut motif = motif_tpl.clone();
                motif.id = format!("{}_peak_{idx}", def.id);
                let (sm, segm) = build_segment_from_sequence(
                    &motif,
                    cursor,
                    motif_end,
                    layout_override,
                    analysis,
                    hud_occlusion_risk,
                    &def.name,
                    (0.80 + sig_score * 0.16).clamp(0.75, 0.98),
                );
                sequences.push(sm);
                segments.push(segm);
                cursor = motif_end;
            }
        }

        // 4. Payoff tail
        if cursor < dur_ms {
            let mut tail = baseline_seq.clone();
            tail.id = format!("{}_tail", def.id);
            let (st, segt) = build_segment_from_sequence(
                &tail,
                cursor,
                dur_ms,
                layout_override,
                analysis,
                hud_occlusion_risk,
                &def.name,
                (0.78 + fc_conf * 0.10).clamp(0.68, 0.92),
            );
            sequences.push(st);
            segments.push(segt);
        }
    }

    if let Some(prev) = existing_plan {
        let mut merged = prev.clone();
        merged.template_id = Some(def.id.clone());
        merged.motion_template_id = Some(def.id);
        merged.source_analysis = analysis.clone();
        merged.merge_ai_suggestions(segments);
        merged.motion_sequences = sequences;
        merged
    } else {
        GamingCompositionPlan {
            schema_version: GAMING_COMPOSITION_SCHEMA_VERSION,
            template_id: Some(def.id.clone()),
            motion_template_id: Some(def.id),
            canvas: CanvasSpec::default(),
            source_analysis: analysis.clone(),
            segments,
            motion_sequences: sequences,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gaming_composition::{DetectedRegion, RegionSource};

    fn reliable_analysis() -> SourceAnalysis {
        SourceAnalysis {
            source_id: "src_1".to_string(),
            facecam_region: Some(DetectedRegion {
                x: 0.70,
                y: 0.05,
                width: 0.25,
                height: 0.25,
                confidence: 0.90,
                source: RegionSource::Auto,
            }),
            gameplay_region: Some(DetectedRegion {
                x: 0.0,
                y: 0.0,
                width: 1.0,
                height: 1.0,
                confidence: 0.85,
                source: RegionSource::Auto,
            }),
            analysis_version: "gaming-analysis-v1".to_string(),
        }
    }

    #[test]
    fn loudness_alone_does_not_trigger_clutch_or_facecam_focus() {
        let tpl = gaming_motion_template("gaming_clutch_focus");
        let analysis = reliable_analysis();
        let signals = vec![GamingEventSignal {
            start_ms: 4000,
            end_ms: 7000,
            audio_energy: 0.95,
            ..Default::default()
        }];
        let plan = plan_gaming_composition(15000, &tpl, &analysis, 0.1, &signals, None);
        assert!(plan.validate().is_ok());
        assert!(plan
            .segments
            .iter()
            .all(|s| s.layout == CompositionLayout::ClassicGrid));
    }

    #[test]
    fn corroborated_reaction_and_clutch_propose_expected_layouts_and_preserve_manual() {
        let tpl = gaming_motion_template("gaming_dynamic_pro");
        let analysis = reliable_analysis();
        let signals = vec![
            GamingEventSignal {
                start_ms: 2000,
                end_ms: 5000,
                audio_energy: 0.85,
                facecam_reaction: 0.88,
                transcript_emphasis: true,
                ..Default::default()
            },
            GamingEventSignal {
                start_ms: 9000,
                end_ms: 12000,
                audio_energy: 0.80,
                visual_activity: 0.85,
                director_highlight_score: 0.82,
                ..Default::default()
            },
        ];
        let mut plan = plan_gaming_composition(15000, &tpl, &analysis, 0.1, &signals, None);
        assert!(plan.validate().is_ok());
        assert!(plan.segments.iter().any(|s| s.layout == CompositionLayout::FacecamFocus));
        assert!(plan.segments.iter().any(|s| s.layout == CompositionLayout::GameplayFocus));

        // Lock one manual segment and re-run AI planner: manual segment must survive intact.
        plan.segments[0].origin = SegmentOrigin::Manual;
        plan.segments[0].locked = true;
        plan.segments[0].layout = CompositionLayout::OriginalFit;
        let replanned = plan_gaming_composition(15000, &tpl, &analysis, 0.1, &signals, Some(&plan));
        assert_eq!(replanned.segments[0].layout, CompositionLayout::OriginalFit);
        assert!(replanned.segments[0].locked);
        assert!(replanned.validate().is_ok());
    }

    #[test]
    fn missing_facecam_falls_back_to_original_fit() {
        let tpl = gaming_motion_template("gaming_reaction_cam");
        let analysis = SourceAnalysis::default();
        let plan = plan_gaming_composition(10000, &tpl, &analysis, 0.0, &[], None);
        assert!(plan.validate().is_ok());
        assert_eq!(plan.segments.len(), 1);
        assert_eq!(plan.segments[0].layout, CompositionLayout::OriginalFit);
    }
}
