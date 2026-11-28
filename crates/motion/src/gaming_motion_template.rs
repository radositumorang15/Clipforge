//! Temporal Motion Template Engine for ClipForge Gaming (PRD Upgrade).
//!
//! Separates three responsibilities cleanly:
//! - `CompositionLayout` (how gameplay + facecam are arranged)
//! - `MotionTemplateDefinition` + `MotionSequence` + `MotionKeyframe` (animated motion & transitions)
//! - AI Motion Planner (when each motion sequence is triggered)
//!
//! Backward compatible with `GamingCompositionPlan` via optional fields.

use serde::{Deserialize, Serialize};

use crate::gaming_composition::{CompositionLayout, CompositionTransition, EasingKind, TransitionKind};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
pub enum MotionEasing {
    Linear,
    EaseIn,
    #[default]
    EaseOut,
    EaseInOut,
    /// Normalized cubic bezier control points `[x1, y1, x2, y2]`.
    CubicBezier([f32; 4]),
}

/// Evaluate normalized progress `t` in `0.0..=1.0` using the selected easing curve.
pub fn eval_motion_easing(t: f32, easing: MotionEasing) -> f32 {
    let t = t.clamp(0.0, 1.0);
    match easing {
        MotionEasing::Linear => t,
        MotionEasing::EaseIn => t * t,
        MotionEasing::EaseOut => 1.0 - (1.0 - t) * (1.0 - t),
        MotionEasing::EaseInOut => {
            if t < 0.5 {
                2.0 * t * t
            } else {
                1.0 - (-2.0 * t + 2.0).powi(2) / 2.0
            }
        }
        MotionEasing::CubicBezier([x1, y1, x2, y2]) => {
            // Solve B_x(u) = t via binary search (monotonic clamp), then evaluate B_y(u).
            let x1 = x1.clamp(0.0, 1.0);
            let x2 = x2.clamp(0.0, 1.0);
            let mut lo = 0.0_f32;
            let mut hi = 1.0_f32;
            let mut u = t;
            for _ in 0..14 {
                u = (lo + hi) * 0.5;
                let omt = 1.0 - u;
                let bx = 3.0 * omt * omt * u * x1 + 3.0 * omt * u * u * x2 + u * u * u;
                if bx < t {
                    lo = u;
                } else {
                    hi = u;
                }
            }
            let omt = 1.0 - u;
            (3.0 * omt * omt * u * y1 + 3.0 * omt * u * u * y2 + u * u * u).clamp(0.0, 1.2)
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MotionKeyframe {
    pub timestamp_ms: u32,
    #[serde(default = "default_half")]
    pub position_x: f32,
    #[serde(default = "default_half")]
    pub position_y: f32,
    #[serde(default = "default_one")]
    pub scale_x: f32,
    #[serde(default = "default_one")]
    pub scale_y: f32,
    #[serde(default)]
    pub rotation_deg: f32,
    #[serde(default = "default_one")]
    pub opacity: f32,
    #[serde(default)]
    pub easing: MotionEasing,
}

fn default_half() -> f32 {
    0.5
}
fn default_one() -> f32 {
    1.0
}

impl Default for MotionKeyframe {
    fn default() -> Self {
        Self {
            timestamp_ms: 0,
            position_x: 0.5,
            position_y: 0.5,
            scale_x: 1.0,
            scale_y: 1.0,
            rotation_deg: 0.0,
            opacity: 1.0,
            easing: MotionEasing::EaseOut,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum MotionTrigger {
    #[default]
    Baseline,
    AudioPeak,
    FacecamReaction,
    SceneChange,
    GameplayClimax,
    BeatSync,
    Manual,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum MotionEffectKind {
    #[default]
    Shake,
    Flash,
    Glow,
    FreezeFrame,
    BlurBackground,
    KineticText,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MotionEffect {
    pub kind: MotionEffectKind,
    #[serde(default = "default_half")]
    pub intensity: f32,
    #[serde(default)]
    pub start_ms: u32,
    #[serde(default)]
    pub end_ms: u32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum PerformanceTier {
    Lightweight,
    #[default]
    Balanced,
    HighImpact,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MotionSequence {
    pub id: String,
    pub start_ms: u32,
    pub end_ms: u32,
    #[serde(default)]
    pub composition_layout: CompositionLayout,
    #[serde(default)]
    pub gameplay_keyframes: Vec<MotionKeyframe>,
    #[serde(default)]
    pub facecam_keyframes: Vec<MotionKeyframe>,
    #[serde(default)]
    pub transition_in: CompositionTransition,
    #[serde(default)]
    pub transition_out: CompositionTransition,
    #[serde(default)]
    pub effects: Vec<MotionEffect>,
    #[serde(default)]
    pub trigger_type: MotionTrigger,
    #[serde(default)]
    pub manual_override: bool,
    #[serde(default)]
    pub locked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MotionTemplateDefinition {
    pub id: String,
    pub name: String,
    pub description: String,
    pub category: String,
    pub supported_aspect_ratios: Vec<String>,
    pub motion_sequences: Vec<MotionSequence>,
    pub default_transitions: Vec<TransitionKind>,
    pub supported_triggers: Vec<MotionTrigger>,
    pub default_easing: MotionEasing,
    pub performance_tier: PerformanceTier,
    pub editable_parameters: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EvaluatedTransform {
    pub position_x: f32,
    pub position_y: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub rotation_deg: f32,
    pub opacity: f32,
}

impl Default for EvaluatedTransform {
    fn default() -> Self {
        Self {
            position_x: 0.5,
            position_y: 0.5,
            scale_x: 1.0,
            scale_y: 1.0,
            rotation_deg: 0.0,
            opacity: 1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EvaluatedMotionFrame {
    pub sequence_id: String,
    pub layout: CompositionLayout,
    pub gameplay: EvaluatedTransform,
    pub facecam: EvaluatedTransform,
    pub active_effects: Vec<MotionEffect>,
    pub transition_progress: f32,
}

/// Interpolate a slice of keyframes at local sequence timestamp `local_ms`.
pub fn interpolate_keyframes(keyframes: &[MotionKeyframe], local_ms: u32) -> EvaluatedTransform {
    if keyframes.is_empty() {
        return EvaluatedTransform::default();
    }
    let mut sorted: Vec<&MotionKeyframe> = keyframes.iter().collect();
    sorted.sort_by_key(|k| k.timestamp_ms);

    let to_eval = |k: &MotionKeyframe| EvaluatedTransform {
        position_x: k.position_x.clamp(0.0, 1.0),
        position_y: k.position_y.clamp(0.0, 1.0),
        scale_x: k.scale_x.clamp(0.25, 2.5),
        scale_y: k.scale_y.clamp(0.25, 2.5),
        rotation_deg: k.rotation_deg.clamp(-45.0, 45.0),
        opacity: k.opacity.clamp(0.0, 1.0),
    };

    if local_ms <= sorted[0].timestamp_ms {
        return to_eval(sorted[0]);
    }
    for win in sorted.windows(2) {
        let (a, b) = (win[0], win[1]);
        if local_ms <= b.timestamp_ms {
            let span = (b.timestamp_ms - a.timestamp_ms).max(1) as f32;
            let u = eval_motion_easing((local_ms - a.timestamp_ms) as f32 / span, b.easing);
            let lerp = |p: f32, q: f32| p + (q - p) * u;
            return EvaluatedTransform {
                position_x: lerp(a.position_x, b.position_x).clamp(0.0, 1.0),
                position_y: lerp(a.position_y, b.position_y).clamp(0.0, 1.0),
                scale_x: lerp(a.scale_x, b.scale_x).clamp(0.25, 2.5),
                scale_y: lerp(a.scale_y, b.scale_y).clamp(0.25, 2.5),
                rotation_deg: lerp(a.rotation_deg, b.rotation_deg).clamp(-45.0, 45.0),
                opacity: lerp(a.opacity, b.opacity).clamp(0.0, 1.0),
            };
        }
    }
    to_eval(sorted[sorted.len() - 1])
}

/// Evaluate the active `MotionSequence` at playback timestamp `t_ms`.
pub fn evaluate_motion_at(
    sequences: &[MotionSequence],
    t_ms: u32,
) -> Option<EvaluatedMotionFrame> {
    let seq = sequences
        .iter()
        .find(|s| t_ms >= s.start_ms && t_ms < s.end_ms)
        .or_else(|| sequences.last())?;
    let local_ms = t_ms.saturating_sub(seq.start_ms);
    let tr_dur = seq.transition_in.duration_ms;
    let transition_progress = if tr_dur == 0 || local_ms >= tr_dur {
        1.0
    } else {
        (local_ms as f32 / tr_dur as f32).clamp(0.0, 1.0)
    };
    let active_effects = seq
        .effects
        .iter()
        .filter(|e| local_ms >= e.start_ms && local_ms <= e.end_ms)
        .cloned()
        .collect();

    Some(EvaluatedMotionFrame {
        sequence_id: seq.id.clone(),
        layout: seq.composition_layout,
        gameplay: interpolate_keyframes(&seq.gameplay_keyframes, local_ms),
        facecam: interpolate_keyframes(&seq.facecam_keyframes, local_ms),
        active_effects,
        transition_progress,
    })
}

fn kf(t: u32, px: f32, py: f32, sx: f32, sy: f32, op: f32, easing: MotionEasing) -> MotionKeyframe {
    MotionKeyframe {
        timestamp_ms: t,
        position_x: px,
        position_y: py,
        scale_x: sx,
        scale_y: sy,
        rotation_deg: 0.0,
        opacity: op,
        easing,
    }
}

fn tr(kind: TransitionKind, duration_ms: u32) -> CompositionTransition {
    CompositionTransition {
        kind,
        duration_ms,
        easing: EasingKind::EaseOut,
    }
}

/// Return the 9 distinct Gaming Motion Template definitions (each with >= 3 temporal phases).
pub fn motion_template_library() -> Vec<MotionTemplateDefinition> {
    let std_params = vec![
        "scale".to_string(),
        "position".to_string(),
        "duration_ms".to_string(),
        "transition".to_string(),
        "easing".to_string(),
        "effect_intensity".to_string(),
    ];

    vec![
        // 1. Reaction Punch
        MotionTemplateDefinition {
            id: "reaction_punch".to_string(),
            name: "Reaction Punch".to_string(),
            description: "Facecam punch-in cepat dengan shake singkat saat reaksi ekstrem, lalu kembali normal.".to_string(),
            category: "Facecam Focus".to_string(),
            supported_aspect_ratios: vec!["9:16".to_string()],
            motion_sequences: vec![
                MotionSequence {
                    id: "rp_1".to_string(),
                    start_ms: 0,
                    end_ms: 2500,
                    composition_layout: CompositionLayout::GameplayFocus,
                    gameplay_keyframes: vec![
                        kf(0, 0.5, 0.5, 1.0, 1.0, 1.0, MotionEasing::Linear),
                        kf(2500, 0.5, 0.5, 1.04, 1.04, 1.0, MotionEasing::EaseOut),
                    ],
                    facecam_keyframes: vec![
                        kf(0, 0.78, 0.76, 0.85, 0.85, 1.0, MotionEasing::Linear),
                        kf(2500, 0.78, 0.76, 0.85, 0.85, 1.0, MotionEasing::Linear),
                    ],
                    transition_in: CompositionTransition::cut(),
                    transition_out: tr(TransitionKind::SmoothScale, 300),
                    effects: vec![],
                    trigger_type: MotionTrigger::Baseline,
                    manual_override: false,
                    locked: false,
                },
                MotionSequence {
                    id: "rp_2".to_string(),
                    start_ms: 2500,
                    end_ms: 5000,
                    composition_layout: CompositionLayout::FacecamPip,
                    gameplay_keyframes: vec![
                        kf(0, 0.5, 0.5, 1.04, 1.04, 1.0, MotionEasing::EaseOut),
                        kf(400, 0.48, 0.52, 1.08, 1.08, 0.88, MotionEasing::EaseOut),
                        kf(2500, 0.5, 0.5, 1.02, 1.02, 1.0, MotionEasing::EaseInOut),
                    ],
                    facecam_keyframes: vec![
                        kf(0, 0.78, 0.76, 0.85, 0.85, 1.0, MotionEasing::EaseOut),
                        kf(350, 0.50, 0.35, 1.25, 1.25, 1.0, MotionEasing::CubicBezier([0.2, 0.9, 0.3, 1.0])),
                        kf(2500, 0.78, 0.76, 1.0, 1.0, 1.0, MotionEasing::EaseInOut),
                    ],
                    transition_in: tr(TransitionKind::Slide, 300),
                    transition_out: tr(TransitionKind::SmoothScale, 300),
                    effects: vec![MotionEffect {
                        kind: MotionEffectKind::Shake,
                        intensity: 0.45,
                        start_ms: 250,
                        end_ms: 700,
                    }],
                    trigger_type: MotionTrigger::FacecamReaction,
                    manual_override: false,
                    locked: false,
                },
                MotionSequence {
                    id: "rp_3".to_string(),
                    start_ms: 5000,
                    end_ms: 8000,
                    composition_layout: CompositionLayout::GameplayFocus,
                    gameplay_keyframes: vec![
                        kf(0, 0.5, 0.5, 1.02, 1.02, 1.0, MotionEasing::EaseOut),
                        kf(1000, 0.5, 0.5, 1.0, 1.0, 1.0, MotionEasing::EaseOut),
                    ],
                    facecam_keyframes: vec![
                        kf(0, 0.78, 0.76, 1.0, 1.0, 1.0, MotionEasing::EaseOut),
                        kf(1000, 0.78, 0.76, 0.9, 0.9, 1.0, MotionEasing::EaseOut),
                    ],
                    transition_in: tr(TransitionKind::SmoothScale, 300),
                    transition_out: CompositionTransition::cut(),
                    effects: vec![],
                    trigger_type: MotionTrigger::Baseline,
                    manual_override: false,
                    locked: false,
                },
            ],
            default_transitions: vec![TransitionKind::Slide, TransitionKind::SmoothScale],
            supported_triggers: vec![MotionTrigger::FacecamReaction, MotionTrigger::AudioPeak],
            default_easing: MotionEasing::EaseOut,
            performance_tier: PerformanceTier::Balanced,
            editable_parameters: std_params.clone(),
        },
        // 2. Clutch Focus
        MotionTemplateDefinition {
            id: "clutch_focus".to_string(),
            name: "Clutch Focus".to_string(),
            description: "Zoom progresif menuju area aksi gameplay dengan facecam mengecil dan kembali mulus.".to_string(),
            category: "Gameplay Zoom".to_string(),
            supported_aspect_ratios: vec!["9:16".to_string()],
            motion_sequences: vec![
                MotionSequence {
                    id: "cf_1".to_string(),
                    start_ms: 0,
                    end_ms: 2500,
                    composition_layout: CompositionLayout::GameplayFocus,
                    gameplay_keyframes: vec![
                        kf(0, 0.5, 0.5, 1.0, 1.0, 1.0, MotionEasing::Linear),
                        kf(2500, 0.5, 0.5, 1.06, 1.06, 1.0, MotionEasing::EaseInOut),
                    ],
                    facecam_keyframes: vec![kf(0, 0.78, 0.78, 1.0, 1.0, 1.0, MotionEasing::Linear)],
                    transition_in: CompositionTransition::cut(),
                    transition_out: tr(TransitionKind::SmoothScale, 320),
                    effects: vec![],
                    trigger_type: MotionTrigger::Baseline,
                    manual_override: false,
                    locked: false,
                },
                MotionSequence {
                    id: "cf_2".to_string(),
                    start_ms: 2500,
                    end_ms: 6000,
                    composition_layout: CompositionLayout::ClutchFocus,
                    gameplay_keyframes: vec![
                        kf(0, 0.5, 0.5, 1.06, 1.06, 1.0, MotionEasing::EaseInOut),
                        kf(1500, 0.52, 0.48, 1.15, 1.15, 1.0, MotionEasing::EaseOut),
                        kf(3500, 0.5, 0.5, 1.04, 1.04, 1.0, MotionEasing::EaseInOut),
                    ],
                    facecam_keyframes: vec![
                        kf(0, 0.78, 0.78, 1.0, 1.0, 1.0, MotionEasing::EaseOut),
                        kf(600, 0.82, 0.82, 0.72, 0.72, 0.90, MotionEasing::EaseOut),
                        kf(3500, 0.78, 0.78, 0.95, 0.95, 1.0, MotionEasing::EaseInOut),
                    ],
                    transition_in: tr(TransitionKind::SmoothScale, 320),
                    transition_out: tr(TransitionKind::SmoothScale, 320),
                    effects: vec![],
                    trigger_type: MotionTrigger::GameplayClimax,
                    manual_override: false,
                    locked: false,
                },
                MotionSequence {
                    id: "cf_3".to_string(),
                    start_ms: 6000,
                    end_ms: 9000,
                    composition_layout: CompositionLayout::GameplayFocus,
                    gameplay_keyframes: vec![
                        kf(0, 0.5, 0.5, 1.04, 1.04, 1.0, MotionEasing::EaseOut),
                        kf(1200, 0.5, 0.5, 1.0, 1.0, 1.0, MotionEasing::EaseOut),
                    ],
                    facecam_keyframes: vec![kf(0, 0.78, 0.78, 1.0, 1.0, 1.0, MotionEasing::EaseOut)],
                    transition_in: tr(TransitionKind::SmoothScale, 320),
                    transition_out: CompositionTransition::cut(),
                    effects: vec![],
                    trigger_type: MotionTrigger::Baseline,
                    manual_override: false,
                    locked: false,
                },
            ],
            default_transitions: vec![TransitionKind::SmoothScale],
            supported_triggers: vec![MotionTrigger::GameplayClimax, MotionTrigger::SceneChange],
            default_easing: MotionEasing::EaseInOut,
            performance_tier: PerformanceTier::Lightweight,
            editable_parameters: std_params.clone(),
        },
        // 3. Facecam Spotlight
        MotionTemplateDefinition {
            id: "facecam_spotlight".to_string(),
            name: "Facecam Spotlight".to_string(),
            description: "Facecam membesar ke tengah dengan background gameplay blur/gelap dan glow border.".to_string(),
            category: "Reaction Spotlight".to_string(),
            supported_aspect_ratios: vec!["9:16".to_string()],
            motion_sequences: vec![
                MotionSequence {
                    id: "fs_1".to_string(),
                    start_ms: 0,
                    end_ms: 2000,
                    composition_layout: CompositionLayout::FacecamPip,
                    gameplay_keyframes: vec![kf(0, 0.5, 0.5, 1.0, 1.0, 1.0, MotionEasing::Linear)],
                    facecam_keyframes: vec![kf(0, 0.78, 0.76, 0.9, 0.9, 1.0, MotionEasing::Linear)],
                    transition_in: CompositionTransition::cut(),
                    transition_out: tr(TransitionKind::Slide, 350),
                    effects: vec![],
                    trigger_type: MotionTrigger::Baseline,
                    manual_override: false,
                    locked: false,
                },
                MotionSequence {
                    id: "fs_2".to_string(),
                    start_ms: 2000,
                    end_ms: 5500,
                    composition_layout: CompositionLayout::FacecamFocus,
                    gameplay_keyframes: vec![
                        kf(0, 0.5, 0.5, 1.0, 1.0, 0.75, MotionEasing::EaseOut),
                        kf(3500, 0.5, 0.5, 1.03, 1.03, 0.65, MotionEasing::EaseInOut),
                    ],
                    facecam_keyframes: vec![
                        kf(0, 0.78, 0.76, 0.9, 0.9, 0.95, MotionEasing::EaseOut),
                        kf(500, 0.50, 0.42, 1.28, 1.28, 1.0, MotionEasing::EaseOut),
                        kf(3500, 0.50, 0.44, 1.15, 1.15, 1.0, MotionEasing::EaseInOut),
                    ],
                    transition_in: tr(TransitionKind::Slide, 350),
                    transition_out: tr(TransitionKind::SmoothScale, 350),
                    effects: vec![
                        MotionEffect {
                            kind: MotionEffectKind::BlurBackground,
                            intensity: 0.7,
                            start_ms: 0,
                            end_ms: 3500,
                        },
                        MotionEffect {
                            kind: MotionEffectKind::Glow,
                            intensity: 0.6,
                            start_ms: 0,
                            end_ms: 3500,
                        },
                    ],
                    trigger_type: MotionTrigger::FacecamReaction,
                    manual_override: false,
                    locked: false,
                },
                MotionSequence {
                    id: "fs_3".to_string(),
                    start_ms: 5500,
                    end_ms: 8500,
                    composition_layout: CompositionLayout::FacecamPip,
                    gameplay_keyframes: vec![kf(0, 0.5, 0.5, 1.0, 1.0, 1.0, MotionEasing::EaseOut)],
                    facecam_keyframes: vec![kf(0, 0.78, 0.76, 0.9, 0.9, 1.0, MotionEasing::EaseOut)],
                    transition_in: tr(TransitionKind::SmoothScale, 350),
                    transition_out: CompositionTransition::cut(),
                    effects: vec![],
                    trigger_type: MotionTrigger::Baseline,
                    manual_override: false,
                    locked: false,
                },
            ],
            default_transitions: vec![TransitionKind::Slide, TransitionKind::SmoothScale],
            supported_triggers: vec![MotionTrigger::FacecamReaction],
            default_easing: MotionEasing::EaseOut,
            performance_tier: PerformanceTier::Balanced,
            editable_parameters: std_params.clone(),
        },
        // 4. Dynamic Split Switch
        MotionTemplateDefinition {
            id: "dynamic_split_switch".to_string(),
            name: "Dynamic Split Switch".to_string(),
            description: "Pergantian fokus mulus antara gameplay penuh dan split grid dengan wipe/slide.".to_string(),
            category: "Split Motion".to_string(),
            supported_aspect_ratios: vec!["9:16".to_string()],
            motion_sequences: vec![
                MotionSequence {
                    id: "dss_1".to_string(),
                    start_ms: 0,
                    end_ms: 2500,
                    composition_layout: CompositionLayout::GameplayFocus,
                    gameplay_keyframes: vec![kf(0, 0.5, 0.5, 1.0, 1.0, 1.0, MotionEasing::Linear)],
                    facecam_keyframes: vec![kf(0, 0.5, 0.15, 1.0, 1.0, 0.0, MotionEasing::Linear)],
                    transition_in: CompositionTransition::cut(),
                    transition_out: tr(TransitionKind::MaskReveal, 350),
                    effects: vec![],
                    trigger_type: MotionTrigger::Baseline,
                    manual_override: false,
                    locked: false,
                },
                MotionSequence {
                    id: "dss_2".to_string(),
                    start_ms: 2500,
                    end_ms: 5500,
                    composition_layout: CompositionLayout::ClassicGrid,
                    gameplay_keyframes: vec![
                        kf(0, 0.5, 0.69, 1.0, 1.0, 1.0, MotionEasing::EaseOut),
                        kf(3000, 0.5, 0.69, 1.05, 1.05, 1.0, MotionEasing::EaseInOut),
                    ],
                    facecam_keyframes: vec![
                        kf(0, 0.5, 0.0, 1.0, 1.0, 0.85, MotionEasing::EaseOut),
                        kf(400, 0.5, 0.19, 1.0, 1.0, 1.0, MotionEasing::EaseOut),
                    ],
                    transition_in: tr(TransitionKind::MaskReveal, 350),
                    transition_out: tr(TransitionKind::Slide, 350),
                    effects: vec![],
                    trigger_type: MotionTrigger::SceneChange,
                    manual_override: false,
                    locked: false,
                },
                MotionSequence {
                    id: "dss_3".to_string(),
                    start_ms: 5500,
                    end_ms: 8500,
                    composition_layout: CompositionLayout::AsymmetricSplit,
                    gameplay_keyframes: vec![kf(0, 0.5, 0.32, 1.02, 1.02, 1.0, MotionEasing::EaseInOut)],
                    facecam_keyframes: vec![kf(0, 0.5, 0.82, 1.0, 1.0, 1.0, MotionEasing::EaseInOut)],
                    transition_in: tr(TransitionKind::Slide, 350),
                    transition_out: CompositionTransition::cut(),
                    effects: vec![],
                    trigger_type: MotionTrigger::Baseline,
                    manual_override: false,
                    locked: false,
                },
            ],
            default_transitions: vec![TransitionKind::MaskReveal, TransitionKind::Slide],
            supported_triggers: vec![MotionTrigger::SceneChange, MotionTrigger::FacecamReaction],
            default_easing: MotionEasing::EaseOut,
            performance_tier: PerformanceTier::Balanced,
            editable_parameters: std_params.clone(),
        },
        // 5. Beat Sync Motion
        MotionTemplateDefinition {
            id: "beat_sync_motion".to_string(),
            name: "Beat Sync Motion".to_string(),
            description: "Pulse scale reaktif mengikuti beat audio dengan cooldown terkendali.".to_string(),
            category: "Audio Reactive".to_string(),
            supported_aspect_ratios: vec!["9:16".to_string()],
            motion_sequences: vec![
                MotionSequence {
                    id: "bs_1".to_string(),
                    start_ms: 0,
                    end_ms: 3000,
                    composition_layout: CompositionLayout::GameplayFocus,
                    gameplay_keyframes: vec![
                        kf(0, 0.5, 0.5, 1.0, 1.0, 1.0, MotionEasing::EaseOut),
                        kf(250, 0.5, 0.5, 1.06, 1.06, 1.0, MotionEasing::EaseOut),
                        kf(1000, 0.5, 0.5, 1.0, 1.0, 1.0, MotionEasing::EaseInOut),
                        kf(1750, 0.5, 0.5, 1.06, 1.06, 1.0, MotionEasing::EaseOut),
                        kf(2500, 0.5, 0.5, 1.0, 1.0, 1.0, MotionEasing::EaseInOut),
                    ],
                    facecam_keyframes: vec![
                        kf(0, 0.78, 0.76, 1.0, 1.0, 1.0, MotionEasing::EaseOut),
                        kf(250, 0.78, 0.76, 1.08, 1.08, 1.0, MotionEasing::EaseOut),
                        kf(1000, 0.78, 0.76, 1.0, 1.0, 1.0, MotionEasing::EaseInOut),
                    ],
                    transition_in: CompositionTransition::cut(),
                    transition_out: tr(TransitionKind::SmoothScale, 250),
                    effects: vec![],
                    trigger_type: MotionTrigger::BeatSync,
                    manual_override: false,
                    locked: false,
                },
                MotionSequence {
                    id: "bs_2".to_string(),
                    start_ms: 3000,
                    end_ms: 6000,
                    composition_layout: CompositionLayout::FacecamPip,
                    gameplay_keyframes: vec![
                        kf(0, 0.5, 0.5, 1.0, 1.0, 1.0, MotionEasing::EaseOut),
                        kf(300, 0.5, 0.5, 1.05, 1.05, 1.0, MotionEasing::EaseOut),
                        kf(1500, 0.5, 0.5, 1.0, 1.0, 1.0, MotionEasing::EaseOut),
                    ],
                    facecam_keyframes: vec![
                        kf(0, 0.78, 0.76, 1.0, 1.0, 1.0, MotionEasing::EaseOut),
                        kf(300, 0.78, 0.76, 1.12, 1.12, 1.0, MotionEasing::EaseOut),
                        kf(1500, 0.78, 0.76, 1.0, 1.0, 1.0, MotionEasing::EaseOut),
                    ],
                    transition_in: tr(TransitionKind::SmoothScale, 250),
                    transition_out: tr(TransitionKind::SmoothScale, 250),
                    effects: vec![],
                    trigger_type: MotionTrigger::BeatSync,
                    manual_override: false,
                    locked: false,
                },
                MotionSequence {
                    id: "bs_3".to_string(),
                    start_ms: 6000,
                    end_ms: 9000,
                    composition_layout: CompositionLayout::GameplayFocus,
                    gameplay_keyframes: vec![kf(0, 0.5, 0.5, 1.0, 1.0, 1.0, MotionEasing::EaseOut)],
                    facecam_keyframes: vec![kf(0, 0.78, 0.76, 1.0, 1.0, 1.0, MotionEasing::EaseOut)],
                    transition_in: tr(TransitionKind::SmoothScale, 250),
                    transition_out: CompositionTransition::cut(),
                    effects: vec![],
                    trigger_type: MotionTrigger::Baseline,
                    manual_override: false,
                    locked: false,
                },
            ],
            default_transitions: vec![TransitionKind::SmoothScale],
            supported_triggers: vec![MotionTrigger::BeatSync, MotionTrigger::AudioPeak],
            default_easing: MotionEasing::EaseOut,
            performance_tier: PerformanceTier::Lightweight,
            editable_parameters: std_params.clone(),
        },
        // 6. Cinematic Drift
        MotionTemplateDefinition {
            id: "cinematic_drift".to_string(),
            name: "Cinematic Drift".to_string(),
            description: "Slow pan & zoom halus mengikuti fokus cerita tanpa shake agresif.".to_string(),
            category: "Smooth Camera".to_string(),
            supported_aspect_ratios: vec!["9:16".to_string()],
            motion_sequences: vec![
                MotionSequence {
                    id: "cd_1".to_string(),
                    start_ms: 0,
                    end_ms: 4000,
                    composition_layout: CompositionLayout::GameplayFocus,
                    gameplay_keyframes: vec![
                        kf(0, 0.46, 0.50, 1.0, 1.0, 1.0, MotionEasing::EaseInOut),
                        kf(4000, 0.54, 0.50, 1.08, 1.08, 1.0, MotionEasing::EaseInOut),
                    ],
                    facecam_keyframes: vec![kf(0, 0.78, 0.78, 0.9, 0.9, 1.0, MotionEasing::Linear)],
                    transition_in: CompositionTransition::cut(),
                    transition_out: tr(TransitionKind::SmoothScale, 450),
                    effects: vec![],
                    trigger_type: MotionTrigger::Baseline,
                    manual_override: false,
                    locked: false,
                },
                MotionSequence {
                    id: "cd_2".to_string(),
                    start_ms: 4000,
                    end_ms: 8000,
                    composition_layout: CompositionLayout::AsymmetricSplit,
                    gameplay_keyframes: vec![
                        kf(0, 0.54, 0.48, 1.08, 1.08, 1.0, MotionEasing::EaseInOut),
                        kf(4000, 0.48, 0.50, 1.02, 1.02, 1.0, MotionEasing::EaseInOut),
                    ],
                    facecam_keyframes: vec![kf(0, 0.5, 0.82, 1.0, 1.0, 1.0, MotionEasing::EaseInOut)],
                    transition_in: tr(TransitionKind::SmoothScale, 450),
                    transition_out: tr(TransitionKind::SmoothScale, 450),
                    effects: vec![],
                    trigger_type: MotionTrigger::SceneChange,
                    manual_override: false,
                    locked: false,
                },
                MotionSequence {
                    id: "cd_3".to_string(),
                    start_ms: 8000,
                    end_ms: 11000,
                    composition_layout: CompositionLayout::GameplayFocus,
                    gameplay_keyframes: vec![
                        kf(0, 0.48, 0.50, 1.02, 1.02, 1.0, MotionEasing::EaseInOut),
                        kf(3000, 0.50, 0.50, 1.0, 1.0, 1.0, MotionEasing::EaseInOut),
                    ],
                    facecam_keyframes: vec![kf(0, 0.78, 0.78, 0.9, 0.9, 1.0, MotionEasing::Linear)],
                    transition_in: tr(TransitionKind::SmoothScale, 450),
                    transition_out: CompositionTransition::cut(),
                    effects: vec![],
                    trigger_type: MotionTrigger::Baseline,
                    manual_override: false,
                    locked: false,
                },
            ],
            default_transitions: vec![TransitionKind::SmoothScale],
            supported_triggers: vec![MotionTrigger::SceneChange],
            default_easing: MotionEasing::EaseInOut,
            performance_tier: PerformanceTier::Lightweight,
            editable_parameters: std_params.clone(),
        },
        // 7. Kill / Win Impact
        MotionTemplateDefinition {
            id: "kill_win_impact".to_string(),
            name: "Kill / Win Impact".to_string(),
            description: "Quick punch zoom, camera shake singkat, flash terkontrol, dan teks klimaks.".to_string(),
            category: "Impact Motion".to_string(),
            supported_aspect_ratios: vec!["9:16".to_string()],
            motion_sequences: vec![
                MotionSequence {
                    id: "kwi_1".to_string(),
                    start_ms: 0,
                    end_ms: 2500,
                    composition_layout: CompositionLayout::GameplayFocus,
                    gameplay_keyframes: vec![kf(0, 0.5, 0.5, 1.0, 1.0, 1.0, MotionEasing::Linear)],
                    facecam_keyframes: vec![kf(0, 0.78, 0.78, 0.9, 0.9, 1.0, MotionEasing::Linear)],
                    transition_in: CompositionTransition::cut(),
                    transition_out: tr(TransitionKind::ImpactCut, 150),
                    effects: vec![],
                    trigger_type: MotionTrigger::Baseline,
                    manual_override: false,
                    locked: false,
                },
                MotionSequence {
                    id: "kwi_2".to_string(),
                    start_ms: 2500,
                    end_ms: 4500,
                    composition_layout: CompositionLayout::ClutchFocus,
                    gameplay_keyframes: vec![
                        kf(0, 0.5, 0.5, 1.0, 1.0, 1.0, MotionEasing::EaseOut),
                        kf(200, 0.5, 0.48, 1.18, 1.18, 1.0, MotionEasing::EaseOut),
                        kf(2000, 0.5, 0.5, 1.05, 1.05, 1.0, MotionEasing::EaseInOut),
                    ],
                    facecam_keyframes: vec![kf(0, 0.78, 0.78, 0.85, 0.85, 1.0, MotionEasing::EaseOut)],
                    transition_in: tr(TransitionKind::ImpactCut, 150),
                    transition_out: tr(TransitionKind::SmoothScale, 300),
                    effects: vec![
                        MotionEffect {
                            kind: MotionEffectKind::Shake,
                            intensity: 0.65,
                            start_ms: 0,
                            end_ms: 450,
                        },
                        MotionEffect {
                            kind: MotionEffectKind::Flash,
                            intensity: 0.55,
                            start_ms: 0,
                            end_ms: 200,
                        },
                        MotionEffect {
                            kind: MotionEffectKind::KineticText,
                            intensity: 1.0,
                            start_ms: 100,
                            end_ms: 1600,
                        },
                    ],
                    trigger_type: MotionTrigger::GameplayClimax,
                    manual_override: false,
                    locked: false,
                },
                MotionSequence {
                    id: "kwi_3".to_string(),
                    start_ms: 4500,
                    end_ms: 7500,
                    composition_layout: CompositionLayout::GameplayFocus,
                    gameplay_keyframes: vec![
                        kf(0, 0.5, 0.5, 1.05, 1.05, 1.0, MotionEasing::EaseOut),
                        kf(1000, 0.5, 0.5, 1.0, 1.0, 1.0, MotionEasing::EaseOut),
                    ],
                    facecam_keyframes: vec![kf(0, 0.78, 0.78, 0.9, 0.9, 1.0, MotionEasing::EaseOut)],
                    transition_in: tr(TransitionKind::SmoothScale, 300),
                    transition_out: CompositionTransition::cut(),
                    effects: vec![],
                    trigger_type: MotionTrigger::Baseline,
                    manual_override: false,
                    locked: false,
                },
            ],
            default_transitions: vec![TransitionKind::ImpactCut, TransitionKind::SmoothScale],
            supported_triggers: vec![MotionTrigger::GameplayClimax, MotionTrigger::AudioPeak],
            default_easing: MotionEasing::EaseOut,
            performance_tier: PerformanceTier::HighImpact,
            editable_parameters: std_params.clone(),
        },
        // 8. Gaming Story Mode
        MotionTemplateDefinition {
            id: "gaming_story_mode".to_string(),
            name: "Gaming Story Mode".to_string(),
            description: "Framing progresif mengikuti narasi misi dengan transisi halus dan panel facecam konsisten.".to_string(),
            category: "Storytelling".to_string(),
            supported_aspect_ratios: vec!["9:16".to_string()],
            motion_sequences: vec![
                MotionSequence {
                    id: "gsm_1".to_string(),
                    start_ms: 0,
                    end_ms: 3500,
                    composition_layout: CompositionLayout::ClassicGrid,
                    gameplay_keyframes: vec![
                        kf(0, 0.5, 0.69, 1.0, 1.0, 1.0, MotionEasing::EaseInOut),
                        kf(3500, 0.5, 0.69, 1.05, 1.05, 1.0, MotionEasing::EaseInOut),
                    ],
                    facecam_keyframes: vec![kf(0, 0.5, 0.19, 1.0, 1.0, 1.0, MotionEasing::Linear)],
                    transition_in: CompositionTransition::cut(),
                    transition_out: tr(TransitionKind::SmoothScale, 400),
                    effects: vec![MotionEffect {
                        kind: MotionEffectKind::KineticText,
                        intensity: 0.7,
                        start_ms: 200,
                        end_ms: 2200,
                    }],
                    trigger_type: MotionTrigger::Baseline,
                    manual_override: false,
                    locked: false,
                },
                MotionSequence {
                    id: "gsm_2".to_string(),
                    start_ms: 3500,
                    end_ms: 7000,
                    composition_layout: CompositionLayout::AsymmetricSplit,
                    gameplay_keyframes: vec![
                        kf(0, 0.5, 0.32, 1.02, 1.02, 1.0, MotionEasing::EaseInOut),
                        kf(3500, 0.5, 0.32, 1.08, 1.08, 1.0, MotionEasing::EaseInOut),
                    ],
                    facecam_keyframes: vec![kf(0, 0.5, 0.82, 1.0, 1.0, 1.0, MotionEasing::Linear)],
                    transition_in: tr(TransitionKind::SmoothScale, 400),
                    transition_out: tr(TransitionKind::SmoothScale, 400),
                    effects: vec![],
                    trigger_type: MotionTrigger::SceneChange,
                    manual_override: false,
                    locked: false,
                },
                MotionSequence {
                    id: "gsm_3".to_string(),
                    start_ms: 7000,
                    end_ms: 10000,
                    composition_layout: CompositionLayout::GameplayFocus,
                    gameplay_keyframes: vec![kf(0, 0.5, 0.5, 1.0, 1.0, 1.0, MotionEasing::EaseOut)],
                    facecam_keyframes: vec![kf(0, 0.78, 0.78, 0.9, 0.9, 1.0, MotionEasing::EaseOut)],
                    transition_in: tr(TransitionKind::SmoothScale, 400),
                    transition_out: CompositionTransition::cut(),
                    effects: vec![],
                    trigger_type: MotionTrigger::Baseline,
                    manual_override: false,
                    locked: false,
                },
            ],
            default_transitions: vec![TransitionKind::SmoothScale],
            supported_triggers: vec![MotionTrigger::SceneChange, MotionTrigger::FacecamReaction],
            default_easing: MotionEasing::EaseInOut,
            performance_tier: PerformanceTier::Balanced,
            editable_parameters: std_params.clone(),
        },
        // 9. Dynamic Hybrid (Primary AI Adaptive Recommendation)
        MotionTemplateDefinition {
            id: "dynamic_hybrid".to_string(),
            name: "Dynamic Hybrid".to_string(),
            description: "AI menggabungkan Gameplay Focus, Reaction Punch, Clutch Focus, dan Kill Impact sesuai kejadian.".to_string(),
            category: "AI Adaptive".to_string(),
            supported_aspect_ratios: vec!["9:16".to_string()],
            motion_sequences: vec![
                MotionSequence {
                    id: "dh_1".to_string(),
                    start_ms: 0,
                    end_ms: 3000,
                    composition_layout: CompositionLayout::GameplayFocus,
                    gameplay_keyframes: vec![
                        kf(0, 0.5, 0.5, 1.0, 1.0, 1.0, MotionEasing::EaseInOut),
                        kf(3000, 0.5, 0.5, 1.05, 1.05, 1.0, MotionEasing::EaseInOut),
                    ],
                    facecam_keyframes: vec![kf(0, 0.78, 0.78, 0.85, 0.85, 1.0, MotionEasing::Linear)],
                    transition_in: CompositionTransition::cut(),
                    transition_out: tr(TransitionKind::Slide, 300),
                    effects: vec![],
                    trigger_type: MotionTrigger::Baseline,
                    manual_override: false,
                    locked: false,
                },
                MotionSequence {
                    id: "dh_2".to_string(),
                    start_ms: 3000,
                    end_ms: 5000,
                    composition_layout: CompositionLayout::FacecamPip,
                    gameplay_keyframes: vec![kf(0, 0.48, 0.5, 1.05, 1.05, 0.9, MotionEasing::EaseOut)],
                    facecam_keyframes: vec![
                        kf(0, 0.78, 0.78, 0.85, 0.85, 1.0, MotionEasing::EaseOut),
                        kf(400, 0.25, 0.25, 1.22, 1.22, 1.0, MotionEasing::EaseOut),
                        kf(2000, 0.78, 0.78, 1.0, 1.0, 1.0, MotionEasing::EaseInOut),
                    ],
                    transition_in: tr(TransitionKind::Slide, 300),
                    transition_out: tr(TransitionKind::SmoothScale, 300),
                    effects: vec![],
                    trigger_type: MotionTrigger::FacecamReaction,
                    manual_override: false,
                    locked: false,
                },
                MotionSequence {
                    id: "dh_3".to_string(),
                    start_ms: 5000,
                    end_ms: 7500,
                    composition_layout: CompositionLayout::ClutchFocus,
                    gameplay_keyframes: vec![
                        kf(0, 0.5, 0.5, 1.05, 1.05, 1.0, MotionEasing::EaseOut),
                        kf(1500, 0.52, 0.48, 1.14, 1.14, 1.0, MotionEasing::EaseOut),
                    ],
                    facecam_keyframes: vec![kf(0, 0.82, 0.82, 0.75, 0.75, 0.9, MotionEasing::EaseOut)],
                    transition_in: tr(TransitionKind::SmoothScale, 300),
                    transition_out: tr(TransitionKind::ImpactCut, 150),
                    effects: vec![],
                    trigger_type: MotionTrigger::GameplayClimax,
                    manual_override: false,
                    locked: false,
                },
                MotionSequence {
                    id: "dh_4".to_string(),
                    start_ms: 7500,
                    end_ms: 9500,
                    composition_layout: CompositionLayout::GameplayFocus,
                    gameplay_keyframes: vec![
                        kf(0, 0.5, 0.5, 1.16, 1.16, 1.0, MotionEasing::EaseOut),
                        kf(1500, 0.5, 0.5, 1.0, 1.0, 1.0, MotionEasing::EaseInOut),
                    ],
                    facecam_keyframes: vec![kf(0, 0.78, 0.78, 0.9, 0.9, 1.0, MotionEasing::EaseOut)],
                    transition_in: tr(TransitionKind::ImpactCut, 150),
                    transition_out: CompositionTransition::cut(),
                    effects: vec![MotionEffect {
                        kind: MotionEffectKind::Shake,
                        intensity: 0.5,
                        start_ms: 0,
                        end_ms: 350,
                    }],
                    trigger_type: MotionTrigger::AudioPeak,
                    manual_override: false,
                    locked: false,
                },
            ],
            default_transitions: vec![
                TransitionKind::Slide,
                TransitionKind::SmoothScale,
                TransitionKind::ImpactCut,
            ],
            supported_triggers: vec![
                MotionTrigger::Baseline,
                MotionTrigger::FacecamReaction,
                MotionTrigger::GameplayClimax,
                MotionTrigger::AudioPeak,
            ],
            default_easing: MotionEasing::EaseOut,
            performance_tier: PerformanceTier::Balanced,
            editable_parameters: std_params,
        },
    ]
}

pub fn find_motion_template(id: &str) -> MotionTemplateDefinition {
    let lib = motion_template_library();
    lib.into_iter()
        .find(|t| t.id == id)
        .unwrap_or_else(|| motion_template_library().into_iter().last().unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_contains_all_nine_distinct_templates_with_multi_phase_motion() {
        let lib = motion_template_library();
        assert_eq!(lib.len(), 9);
        for tpl in &lib {
            assert!(
                tpl.motion_sequences.len() >= 3,
                "template {} must have >= 3 temporal phases",
                tpl.id
            );
            assert!(tpl.supported_aspect_ratios.contains(&"9:16".to_string()));
            let json = serde_json::to_value(tpl).unwrap();
            let roundtrip: MotionTemplateDefinition = serde_json::from_value(json).unwrap();
            assert_eq!(&roundtrip, tpl);
        }
    }

    #[test]
    fn keyframe_evaluator_interpolates_cubic_bezier_and_selects_active_sequence() {
        let tpl = find_motion_template("reaction_punch");
        // t=0 -> sequence rp_1 (GameplayFocus, facecam scale 0.85)
        let f0 = evaluate_motion_at(&tpl.motion_sequences, 0).unwrap();
        assert_eq!(f0.sequence_id, "rp_1");
        assert!((f0.facecam.scale_x - 0.85).abs() < 1e-3);

        // t=2850 -> sequence rp_2 (350ms into rp_2: facecam punch-in to scale 1.25)
        let f_punch = evaluate_motion_at(&tpl.motion_sequences, 2850).unwrap();
        assert_eq!(f_punch.sequence_id, "rp_2");
        assert!((f_punch.facecam.scale_x - 1.25).abs() < 1e-2);
        assert!(!f_punch.active_effects.is_empty());

        // t=6000 -> sequence rp_3 (return to GameplayFocus, scale 1.0)
        let f_ret = evaluate_motion_at(&tpl.motion_sequences, 6000).unwrap();
        assert_eq!(f_ret.sequence_id, "rp_3");
        assert!((f_ret.gameplay.scale_x - 1.0).abs() < 1e-3);
    }
}
