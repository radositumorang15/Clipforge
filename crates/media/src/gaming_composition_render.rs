//! Static composition FFmpeg filtergraph builder for Gaming Motion Engine (Phase 3).
//!
//! Completely isolated from `transform.rs` and existing `ClipStyle` renderers:
//! - Single decode (`[0:v]split=N[...]`) branched into derived gameplay/facecam crops
//! - Locked 9:16 output canvas (`1080x1920` export or scaled 9:16 preview)
//! - Supports all 8 PRD §5 layouts with automatic `OriginalFit` fallback when facecam
//!   detection is unavailable or low-confidence.

use clipforge_motion::gaming_composition::{
    CompositionLayer, CompositionLayout, CompositionSegment, CompositionTransition,
    GamingCompositionPlan, LayerKeyframe, LayerSourceRegion, NormalizedRect, SegmentOrigin,
    SourceAnalysis, TransitionKind, LOCKED_CANVAS_HEIGHT, LOCKED_CANVAS_WIDTH,
};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use thiserror::Error;

use crate::hw_profile::{acquire_prioritized_permit, MediaPriority};

const MIN_RELIABLE_FACECAM_CONFIDENCE: f32 = 0.35;
pub const GAMING_RENDERER_VERSION: &str = "gme-render-v4";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompositionRenderQuality {
    /// Lightweight 540x960 preview for GTX 1650 Ti 4 GB responsiveness.
    PreviewLow,
    /// Standard 720x1280 preview.
    PreviewStandard,
    /// Full locked 1080x1920 export.
    ExportFull,
}

impl CompositionRenderQuality {
    pub fn dimensions(self) -> (u32, u32) {
        match self {
            Self::PreviewLow => (540, 960),
            Self::PreviewStandard => (720, 1280),
            Self::ExportFull => (LOCKED_CANVAS_WIDTH, LOCKED_CANVAS_HEIGHT),
        }
    }

    pub fn preset(self) -> &'static str {
        match self {
            Self::PreviewLow | Self::PreviewStandard => "ultrafast",
            Self::ExportFull => "medium",
        }
    }
}

#[derive(Debug, Error)]
pub enum CompositionRenderError {
    #[error("invalid gaming composition plan: {0}")]
    InvalidPlan(String),
    #[error("output size {0}x{1} must be 9:16 portrait")]
    NonPortraitOutput(u32, u32),
    #[error("invalid source size {0}x{1}")]
    InvalidSourceSize(u32, u32),
    #[error("composition render cancelled")]
    Cancelled,
    #[error("render failed: {0}")]
    RenderFailed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaticCompositionGraph {
    pub filter_complex: String,
    pub output_label: String,
    pub output_width: u32,
    pub output_height: u32,
    pub segment_count: usize,
    pub branch_count: usize,
}

fn even_px(v: f32, min_val: u32, max_val: u32) -> u32 {
    let clamped = (v.round() as i64).clamp(min_val as i64, max_val as i64) as u32;
    let even = (clamped / 2) * 2;
    even.max(min_val.min(max_val))
}

fn format_ffmpeg_color(hex: Option<&str>) -> String {
    match hex {
        Some(raw) => {
            let trimmed = raw.trim().trim_start_matches('#');
            if trimmed.len() == 6 && trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
                format!("0x{trimmed}")
            } else {
                "0xFFFFFF".to_string()
            }
        }
        None => "0xFFFFFF".to_string(),
    }
}

/// Resolve a safe layout, falling back to `OriginalFit` when a facecam-dependent
/// layout lacks reliable facecam detection.
pub fn resolve_safe_layout(
    requested: CompositionLayout,
    analysis: &SourceAnalysis,
) -> CompositionLayout {
    let has_reliable_facecam = analysis
        .facecam_region
        .as_ref()
        .is_some_and(|r| r.confidence >= MIN_RELIABLE_FACECAM_CONFIDENCE);
    match requested {
        CompositionLayout::ClassicGrid
        | CompositionLayout::FacecamFocus
        | CompositionLayout::FacecamPip
        | CompositionLayout::AsymmetricSplit
        | CompositionLayout::TripleZone
            if !has_reliable_facecam =>
        {
            CompositionLayout::OriginalFit
        }
        other => other,
    }
}

fn build_layers_unchecked(
    layout: CompositionLayout,
    analysis: &SourceAnalysis,
) -> Vec<CompositionLayer> {
    let gameplay_crop = analysis
        .gameplay_region
        .as_ref()
        .map(|r| r.rect().clamped())
        .unwrap_or_else(NormalizedRect::full);
    let facecam_crop = analysis
        .facecam_region
        .as_ref()
        .map(|r| r.rect().clamped())
        .or(Some(NormalizedRect {
            x: 0.30,
            y: 0.05,
            width: 0.40,
            height: 0.35,
        }));

    let mk_layer = |id: &str,
                    source_region: LayerSourceRegion,
                    crop_rect: Option<NormalizedRect>,
                    x: f32,
                    y: f32,
                    width: f32,
                    height: f32,
                    z_index: i32| CompositionLayer {
        id: id.to_string(),
        source_region,
        crop_rect,
        x,
        y,
        width,
        height,
        scale: 1.0,
        rotation_deg: 0.0,
        opacity: 1.0,
        anchor: [0.5, 0.5],
        z_index,
        corner_radius: 0.0,
        border_width: 0.0,
        border_color: None,
        shadow: 0.0,
    };

    match layout {
        CompositionLayout::OriginalFit => vec![mk_layer(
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
            mk_layer(
                "facecam_layer",
                LayerSourceRegion::Facecam,
                facecam_crop,
                0.0,
                0.0,
                1.0,
                0.38,
                1,
            ),
            mk_layer(
                "gameplay_layer",
                LayerSourceRegion::Gameplay,
                Some(gameplay_crop),
                0.0,
                0.38,
                1.0,
                0.62,
                0,
            ),
        ],
        CompositionLayout::GameplayFocus => {
            let mut layers = vec![mk_layer(
                "gameplay_layer",
                LayerSourceRegion::Gameplay,
                Some(gameplay_crop),
                0.0,
                0.0,
                1.0,
                1.0,
                0,
            )];
            if analysis.facecam_region.is_some() {
                let mut pip = mk_layer(
                    "facecam_layer",
                    LayerSourceRegion::Facecam,
                    facecam_crop,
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
            let mut layers = vec![mk_layer(
                "gameplay_layer",
                LayerSourceRegion::Gameplay,
                Some(gameplay_crop),
                0.0,
                0.0,
                1.0,
                1.0,
                0,
            )];
            if analysis.facecam_region.is_some() {
                let mut pip = mk_layer(
                    "facecam_layer",
                    LayerSourceRegion::Facecam,
                    facecam_crop,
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
            mk_layer(
                "facecam_layer",
                LayerSourceRegion::Facecam,
                facecam_crop,
                0.0,
                0.0,
                1.0,
                0.72,
                1,
            ),
            mk_layer(
                "gameplay_layer",
                LayerSourceRegion::Gameplay,
                Some(gameplay_crop),
                0.0,
                0.72,
                1.0,
                0.28,
                0,
            ),
        ],
        CompositionLayout::FacecamPip => {
            let mut pip = mk_layer(
                "facecam_layer",
                LayerSourceRegion::Facecam,
                facecam_crop,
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
                mk_layer(
                    "gameplay_layer",
                    LayerSourceRegion::Gameplay,
                    Some(gameplay_crop),
                    0.0,
                    0.0,
                    1.0,
                    1.0,
                    0,
                ),
                pip,
            ]
        }
        CompositionLayout::AsymmetricSplit => vec![
            mk_layer(
                "gameplay_layer",
                LayerSourceRegion::Gameplay,
                Some(gameplay_crop),
                0.0,
                0.0,
                1.0,
                0.65,
                0,
            ),
            mk_layer(
                "facecam_layer",
                LayerSourceRegion::Facecam,
                facecam_crop,
                0.0,
                0.65,
                1.0,
                0.35,
                1,
            ),
        ],
        CompositionLayout::TripleZone => vec![
            mk_layer(
                "gameplay_layer",
                LayerSourceRegion::Gameplay,
                Some(gameplay_crop),
                0.0,
                0.0,
                1.0,
                0.56,
                0,
            ),
            mk_layer(
                "facecam_layer",
                LayerSourceRegion::Facecam,
                facecam_crop,
                0.0,
                0.56,
                1.0,
                0.28,
                1,
            ),
            mk_layer(
                "info_panel_layer",
                LayerSourceRegion::InfoPanel,
                None,
                0.0,
                0.84,
                1.0,
                0.16,
                2,
            ),
        ],
    }
}

/// Build static normalized layers for a given PRD §5 layout and source analysis.
pub fn build_static_layers(
    layout: CompositionLayout,
    analysis: &SourceAnalysis,
) -> Vec<CompositionLayer> {
    let safe = resolve_safe_layout(layout, analysis);
    build_layers_unchecked(safe, analysis)
}

fn effective_layers_for_segment(
    seg: &CompositionSegment,
    analysis: &SourceAnalysis,
) -> Vec<CompositionLayer> {
    // Manual user overrides always render the exact layout the user selected,
    // even if automatic facecam detection was uncertain.
    if seg.origin == SegmentOrigin::Manual {
        if seg.layers.is_empty() {
            return build_layers_unchecked(seg.layout, analysis);
        }
        let mut layers = seg.layers.clone();
        layers.sort_by_key(|l| l.z_index);
        return layers;
    }

    if seg.layers.is_empty() {
        return build_static_layers(seg.layout, analysis);
    }
    let safe = resolve_safe_layout(seg.layout, analysis);
    if safe == CompositionLayout::OriginalFit && seg.layout != CompositionLayout::OriginalFit {
        return build_static_layers(CompositionLayout::OriginalFit, analysis);
    }
    let mut layers = seg.layers.clone();
    layers.sort_by_key(|l| l.z_index);
    layers
}

fn resolve_crop_rect(layer: &CompositionLayer, analysis: &SourceAnalysis) -> NormalizedRect {
    if let Some(c) = layer.crop_rect {
        return c.clamped();
    }
    match layer.source_region {
        LayerSourceRegion::Facecam => analysis
            .facecam_region
            .as_ref()
            .map(|r| r.rect().clamped())
            .unwrap_or_else(NormalizedRect::full),
        LayerSourceRegion::Gameplay => analysis
            .gameplay_region
            .as_ref()
            .map(|r| r.rect().clamped())
            .unwrap_or_else(NormalizedRect::full),
        LayerSourceRegion::FullSource | LayerSourceRegion::InfoPanel => NormalizedRect::full(),
    }
}

fn safe_transition_duration_ms(
    tr: &CompositionTransition,
    prev_dur_ms: u32,
    next_dur_ms: u32,
) -> u32 {
    if tr.kind == TransitionKind::Cut || tr.duration_ms == 0 {
        return 0;
    }
    let max_allowed = (prev_dur_ms.min(next_dur_ms) as f32 * 0.45).floor() as u32;
    tr.duration_ms.min(max_allowed).min(1000)
}

fn piecewise_ramp_expr(pts: &[(f64, f64)]) -> String {
    if pts.is_empty() {
        return "0".to_string();
    }
    if pts.len() == 1 {
        return format!("{:.4}", pts[0].1);
    }
    let mut expr = format!("{:.4}", pts.last().unwrap().1);
    for w in pts.windows(2).rev() {
        let ((t0, v0), (t1, v1)) = (w[0], w[1]);
        let span = (t1 - t0).max(0.02);
        let seg = if (v1 - v0).abs() < 1e-4 {
            format!("{v0:.4}")
        } else {
            let u = format!("clip((t-{t0:.3})/{span:.3}\\,0\\,1)");
            format!("({v0:.4}+({:.4})*({u}*(2-{u})))", v1 - v0)
        };
        expr = format!("if(lt(t\\,{t1:.3})\\,{seg}\\,{expr})");
    }
    expr
}

fn overlay_pos_expr(
    base_px: u32,
    keyframes: &[LayerKeyframe],
    layer_id: &str,
    axis_is_x: bool,
    out_dim: u32,
    layer_dim: u32,
) -> String {
    let mut kfs: Vec<&LayerKeyframe> = keyframes
        .iter()
        .filter(|k| k.layer_id == layer_id)
        .filter(|k| if axis_is_x { k.x.is_some() } else { k.y.is_some() })
        .collect();
    kfs.sort_by_key(|k| k.time_ms);
    if kfs.is_empty() {
        return base_px.to_string();
    }
    let max_pos = out_dim.saturating_sub(layer_dim) as f32;
    let pts: Vec<(f64, f64)> = kfs
        .iter()
        .map(|k| {
            let norm = if axis_is_x { k.x.unwrap() } else { k.y.unwrap() };
            let px = (norm * out_dim as f32).clamp(0.0, max_pos).round() as f64;
            (k.time_ms as f64 / 1000.0, px)
        })
        .collect();
    if pts.len() == 1 {
        let target_px = pts[0].1.round() as i64;
        let dur_s = pts[0].0.max(0.05);
        let delta = target_px - base_px as i64;
        if delta == 0 {
            return base_px.to_string();
        }
        return format!("'{base_px}+{delta}*min(1,max(0,t/{dur_s:.3}))'");
    }
    let first_px = pts[0].1;
    if pts.iter().all(|(_, p)| (p - first_px).abs() < 0.5) && (first_px - base_px as f64).abs() < 0.5 {
        return base_px.to_string();
    }
    format!("'{}'", piecewise_ramp_expr(&pts))
}

fn build_xfade_name(kind: TransitionKind) -> Option<&'static str> {
    match kind {
        TransitionKind::Cut => None,
        TransitionKind::SmoothScale => Some("dissolve"),
        TransitionKind::Slide => Some("slideleft"),
        TransitionKind::MaskReveal => Some("wipeleft"),
        TransitionKind::ImpactCut => Some("fadewhite"),
    }
}

fn build_xfade_name_for(kind: TransitionKind, to_layout: CompositionLayout) -> Option<&'static str> {
    match (kind, to_layout) {
        (TransitionKind::Slide, CompositionLayout::ClassicGrid | CompositionLayout::AsymmetricSplit) => {
            Some("slideup")
        }
        (TransitionKind::MaskReveal, CompositionLayout::ClassicGrid | CompositionLayout::AsymmetricSplit) => {
            Some("wipeup")
        }
        _ => build_xfade_name(kind),
    }
}

use clipforge_motion::gaming_motion_template::{MotionEffect, MotionEffectKind, MotionKeyframe};

fn animated_scale_and_crop_step(
    lw: u32,
    lh: u32,
    dur_s: f64,
    keyframes: &[MotionKeyframe],
    blur_bg: bool,
    center_crop_only: bool,
) -> String {
    let blur = if blur_bg { ",boxblur=14:3,eq=brightness=-0.18" } else { "" };
    if keyframes.len() >= 2 {
        let mut sorted: Vec<&MotionKeyframe> = keyframes.iter().collect();
        sorted.sort_by_key(|k| k.timestamp_ms);
        let s_pts: Vec<(f64, f64)> = sorted
            .iter()
            .map(|k| ((k.timestamp_ms as f64 / 1000.0).min(dur_s), k.scale_x.clamp(1.0, 1.35) as f64))
            .collect();
        let px_pts: Vec<(f64, f64)> = sorted
            .iter()
            .map(|k| ((k.timestamp_ms as f64 / 1000.0).min(dur_s), k.position_x.clamp(0.0, 1.0) as f64))
            .collect();
        let py_pts: Vec<(f64, f64)> = sorted
            .iter()
            .map(|k| ((k.timestamp_ms as f64 / 1000.0).min(dur_s), k.position_y.clamp(0.0, 1.0) as f64))
            .collect();

        let varies = |pts: &[(f64, f64)]| {
            let min = pts.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
            let max = pts.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
            (max - min) > 0.005
        };

        if varies(&s_pts) || (!center_crop_only && (varies(&px_pts) || varies(&py_pts))) {
            let s_expr = piecewise_ramp_expr(&s_pts);
            let px_expr = if center_crop_only {
                "0.5".to_string()
            } else {
                piecewise_ramp_expr(&px_pts)
            };
            let py_expr = if center_crop_only {
                "0.5".to_string()
            } else {
                piecewise_ramp_expr(&py_pts)
            };
            return format!(
                "scale={lw}:{lh}:force_original_aspect_ratio=increase,\
                 scale=w='trunc(iw*({s_expr})/2)*2':h='trunc(ih*({s_expr})/2)*2':eval=frame,\
                 crop={lw}:{lh}:'(iw-{lw})*({px_expr})':'(ih-{lh})*({py_expr})'{blur}"
            );
        }
    }
    format!("scale={lw}:{lh}:force_original_aspect_ratio=increase,crop={lw}:{lh}{blur}")
}

fn build_creative_effects_chain(effects: &[MotionEffect], out_w: u32) -> String {
    let mut chain = String::new();
    let k = out_w as f64 / 1080.0;
    for e in effects {
        if e.end_ms <= e.start_ms || e.intensity <= 0.01 {
            continue;
        }
        let s = e.start_ms as f64 / 1000.0;
        let end = e.end_ms as f64 / 1000.0;
        let inten = e.intensity.clamp(0.0, 1.0) as f64;
        match e.kind {
            MotionEffectKind::Shake => {
                let amp = (inten * 14.0 * k).max(2.0);
                let pad = (amp.ceil() as u32 + 4) * 2;
                let half = pad / 2;
                chain.push_str(&format!(
                    ",pad=iw+{pad}:ih+{pad}:{half}:{half}:color=black,\
                     crop=iw-{pad}:ih-{pad}:\
                     '{half}+{amp:.1}*exp(-(t-{s:.3})/0.18)*sin(2*PI*18*(t-{s:.3}))*between(t\\,{s:.3}\\,{end:.3})':\
                     '{half}+{amp:.1}*exp(-(t-{s:.3})/0.18)*cos(2*PI*15*(t-{s:.3}))*between(t\\,{s:.3}\\,{end:.3})'"
                ));
            }
            MotionEffectKind::Flash => {
                let b = (0.24 * inten).clamp(0.08, 0.32);
                let shift = (inten * 9.0 * k).round().max(3.0) as i32;
                let rgb_end = (s + 0.12).min(end);
                chain.push_str(&format!(
                    ",eq=brightness={b:.3}:contrast={:.3}:enable='between(t\\,{s:.3}\\,{end:.3})',\
                     rgbashift=rh=-{shift}:bh={shift}:enable='between(t\\,{s:.3}\\,{rgb_end:.3})'",
                    1.0 + 0.16 * inten
                ));
            }
            MotionEffectKind::FreezeFrame => {
                chain.push_str(&format!(
                    ",hue=s={:.2}:enable='between(t\\,{s:.3}\\,{end:.3})',\
                     vignette=angle=0.85:enable='between(t\\,{s:.3}\\,{end:.3})'",
                    (1.0 - 0.65 * inten).max(0.15)
                ));
            }
            _ => {}
        }
    }
    chain
}

/// Build a single-decode multi-branch FFmpeg `filter_complex` graph for a validated
/// `GamingCompositionPlan`, rendering static & animated compositions + transitions into 9:16.
pub fn build_static_composition_filtergraph(
    plan: &GamingCompositionPlan,
    src_size: (u32, u32),
    out_size: Option<(u32, u32)>,
) -> Result<StaticCompositionGraph, CompositionRenderError> {
    if let Err(errs) = plan.validate() {
        let msg = errs
            .into_iter()
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
            .join("; ");
        return Err(CompositionRenderError::InvalidPlan(msg));
    }

    let (src_w, src_h) = src_size;
    if src_w < 16 || src_h < 16 {
        return Err(CompositionRenderError::InvalidSourceSize(src_w, src_h));
    }

    let (out_w, out_h) = out_size.unwrap_or((LOCKED_CANVAS_WIDTH, LOCKED_CANVAS_HEIGHT));
    if out_w < 16 || out_h < 16 || out_w >= out_h {
        return Err(CompositionRenderError::NonPortraitOutput(out_w, out_h));
    }
    let aspect = out_w as f64 / out_h as f64;
    if (aspect - (9.0 / 16.0)).abs() > 0.02 {
        return Err(CompositionRenderError::NonPortraitOutput(out_w, out_h));
    }
    let out_w = (out_w / 2) * 2;
    let out_h = (out_h / 2) * 2;

    let mut segments: Vec<&CompositionSegment> =
        plan.segments.iter().filter(|s| s.enabled).collect();
    segments.sort_by_key(|s| (s.start_ms, s.end_ms));

    // Collect resolved layers, transitions, and keyframes per segment.
    struct SegSpec {
        start_ms: u32,
        end_ms: u32,
        transition_in: CompositionTransition,
        layers: Vec<CompositionLayer>,
        keyframes: Vec<LayerKeyframe>,
    }

    let raw_specs: Vec<SegSpec> = if segments.is_empty() {
        vec![SegSpec {
            start_ms: 0,
            end_ms: 1000,
            transition_in: CompositionTransition::cut(),
            layers: build_static_layers(CompositionLayout::OriginalFit, &plan.source_analysis),
            keyframes: Vec::new(),
        }]
    } else {
        segments
            .iter()
            .map(|s| SegSpec {
                start_ms: s.start_ms,
                end_ms: s.end_ms,
                transition_in: s.transition_in.clone(),
                layers: effective_layers_for_segment(s, &plan.source_analysis),
                keyframes: s.keyframes.clone(),
            })
            .collect()
    };

    // Ensure strict timeline continuity from 0 ms: if a legacy or manually edited plan
    // has a gap between segments, fill it with a Cut segment so video never skips ahead of audio.
    let mut seg_specs: Vec<SegSpec> = Vec::with_capacity(raw_specs.len());
    let mut cursor_ms = 0u32;
    for sp in raw_specs {
        if sp.start_ms > cursor_ms {
            let filler_layers = seg_specs
                .last()
                .map(|prev: &SegSpec| prev.layers.clone())
                .unwrap_or_else(|| {
                    build_static_layers(CompositionLayout::OriginalFit, &plan.source_analysis)
                });
            seg_specs.push(SegSpec {
                start_ms: cursor_ms,
                end_ms: sp.start_ms,
                transition_in: CompositionTransition::cut(),
                layers: filler_layers,
                keyframes: Vec::new(),
            });
        }
        cursor_ms = cursor_ms.max(sp.end_ms);
        seg_specs.push(sp);
    }

    let video_branch_count: usize = seg_specs
        .iter()
        .flat_map(|sp| sp.layers.iter())
        .filter(|l| l.source_region != LayerSourceRegion::InfoPanel)
        .count()
        .max(1);

    let mut chains: Vec<String> = Vec::new();

    // Single decode normalized to CFR 30fps starting at PTS=0, then split into N branches.
    // Normalizing VFR/60fps/non-zero-start sources before `trim` keeps every segment boundary
    // frame-accurate against the audio timeline.
    if video_branch_count == 1 {
        chains.push("[0:v]setpts=PTS-STARTPTS,fps=30[b0]".to_string());
    } else {
        let labels: String = (0..video_branch_count).map(|i| format!("[b{i}]")).collect();
        chains.push(format!("[0:v]setpts=PTS-STARTPTS,fps=30,split={video_branch_count}{labels}"));
    }

    // Precompute xfade overlap (in ms) per segment.
    // Because FFmpeg's `xfade` overlaps [cur] and [next] by `tr_ms`, trimming
    // segment `i` starting `tr_ms` earlier preserves exact 1:1 audio lip-sync
    // after every transition.
    let mut xfade_overlap_ms: Vec<u32> = vec![0; seg_specs.len()];
    if seg_specs.len() > 1 {
        let mut running_dur_ms = seg_specs[0].end_ms.saturating_sub(seg_specs[0].start_ms);
        for i in 1..seg_specs.len() {
            let raw_dur_ms = seg_specs[i].end_ms.saturating_sub(seg_specs[i].start_ms);
            let tr_ms = if build_xfade_name(seg_specs[i].transition_in.kind).is_some() {
                safe_transition_duration_ms(&seg_specs[i].transition_in, running_dur_ms, raw_dur_ms)
                    .min(seg_specs[i].start_ms)
            } else {
                0
            };
            xfade_overlap_ms[i] = tr_ms;
            running_dur_ms += raw_dur_ms;
        }
    }

    let mut next_branch = 0usize;
    let mut seg_outs: Vec<String> = Vec::with_capacity(seg_specs.len());

    for (s_idx, spec) in seg_specs.iter().enumerate() {
        let eff_start_ms = spec.start_ms.saturating_sub(xfade_overlap_ms[s_idx]);
        let start_s = eff_start_ms as f64 / 1000.0;
        let end_s = spec.end_ms as f64 / 1000.0;
        let dur_s = (end_s - start_s).max(0.04);

        let mut base_label = format!("seg{s_idx}_base0");
        chains.push(format!(
            "color=c=black:s={out_w}x{out_h}:d={dur_s:.4}:r=30,format=yuv420p[{base_label}]"
        ));

        for (l_idx, layer) in spec.layers.iter().enumerate() {
            let lw = even_px(layer.width * out_w as f32, 2, out_w);
            let lh = even_px(layer.height * out_h as f32, 2, out_h);
            let lx = ((layer.x * out_w as f32).round() as i64)
                .clamp(0, (out_w.saturating_sub(lw)) as i64) as u32;
            let ly = ((layer.y * out_h as f32).round() as i64)
                .clamp(0, (out_h.saturating_sub(lh)) as i64) as u32;

            let layer_label = format!("seg{s_idx}_l{l_idx}");
            if layer.source_region == LayerSourceRegion::InfoPanel {
                chains.push(format!(
                    "color=c=0x111827:s={lw}x{lh}:d={dur_s:.4}:r=30,format=yuv420p[{layer_label}]"
                ));
            } else {
                let b = next_branch.min(video_branch_count - 1);
                next_branch += 1;

                let mut crop_norm = resolve_crop_rect(layer, &plan.source_analysis);
                // Safe restrained scale (clamp <= 1.35 to prevent unintended scale jumps).
                let safe_scale = layer.scale.clamp(1.0, 1.35);
                if safe_scale > 1.001 {
                    let nw = crop_norm.width / safe_scale;
                    let nh = crop_norm.height / safe_scale;
                    let nx = crop_norm.x + (crop_norm.width - nw) * layer.anchor[0].clamp(0.0, 1.0);
                    let ny = crop_norm.y + (crop_norm.height - nh) * layer.anchor[1].clamp(0.0, 1.0);
                    crop_norm = NormalizedRect {
                        x: nx,
                        y: ny,
                        width: nw,
                        height: nh,
                    }
                    .clamped();
                }

                let (cx, cy, cw, ch) = crop_norm.to_pixels(src_w, src_h);
                let cw = even_px(cw as f32, 2, src_w - cx);
                let ch = even_px(ch as f32, 2, src_h - cy);

                let scale_step = if layer.source_region == LayerSourceRegion::FullSource {
                    // Deliberate 9:16 portrait composition: blurred source fill background
                    // + centered crisp 16:9 foreground (no accidental black letterboxing).
                    format!(
                        "split[of_bg_{s_idx}_{l_idx}][of_fg_{s_idx}_{l_idx}];\
                         [of_bg_{s_idx}_{l_idx}]scale={lw}:{lh}:force_original_aspect_ratio=increase,crop={lw}:{lh},boxblur=18:4,eq=brightness=-0.22[of_bg_b_{s_idx}_{l_idx}];\
                         [of_fg_{s_idx}_{l_idx}]scale={lw}:{lh}:force_original_aspect_ratio=decrease[of_fg_s_{s_idx}_{l_idx}];\
                         [of_bg_b_{s_idx}_{l_idx}][of_fg_s_{s_idx}_{l_idx}]overlay=(W-w)/2:(H-h)/2"
                    )
                } else {
                    let matching_seq = plan.motion_sequences.get(s_idx).or_else(|| {
                        plan.motion_sequences
                            .iter()
                            .find(|ms| spec.start_ms >= ms.start_ms && spec.start_ms < ms.end_ms)
                    });
                    let seq_kfs: &[MotionKeyframe] = match (matching_seq, layer.source_region) {
                        (Some(ms), LayerSourceRegion::Gameplay) => &ms.gameplay_keyframes,
                        (Some(ms), LayerSourceRegion::Facecam) => &ms.facecam_keyframes,
                        _ => &[],
                    };
                    let blur_bg = matching_seq.is_some_and(|ms| {
                        layer.source_region == LayerSourceRegion::Gameplay
                            && ms.effects.iter().any(|e| e.kind == MotionEffectKind::BlurBackground)
                    });
                    let center_crop_only = layer.source_region == LayerSourceRegion::Facecam;
                    animated_scale_and_crop_step(lw, lh, dur_s, seq_kfs, blur_bg, center_crop_only)
                };

                let has_glow = plan.motion_sequences.get(s_idx).is_some_and(|ms| {
                    layer.source_region == LayerSourceRegion::Facecam
                        && ms.effects.iter().any(|e| e.kind == MotionEffectKind::Glow)
                });
                let border_step = if layer.border_width > 0.0 || has_glow {
                    let bw = ((layer.border_width.max(0.004) * out_w as f32).round() as u32).clamp(2, 16);
                    let bcol = format_ffmpeg_color(layer.border_color.as_deref());
                    if has_glow {
                        let outer_bw = (bw + 4).min(20);
                        format!(",drawbox=x=0:y=0:w=iw:h=ih:color={bcol}@0.38:t={outer_bw},drawbox=x=0:y=0:w=iw:h=ih:color={bcol}@0.95:t={bw}")
                    } else {
                        format!(",drawbox=x=0:y=0:w=iw:h=ih:color={bcol}@0.9:t={bw}")
                    }
                } else {
                    String::new()
                };

                let use_rounded = layer.source_region == LayerSourceRegion::Facecam
                    && layer.corner_radius > 0.005
                    && lw < out_w;
                if use_rounded {
                    let r = ((layer.corner_radius * lw.min(lh) as f32).round() as u32)
                        .clamp(4, lw.min(lh) / 3);
                    let pre_label = format!("{layer_label}_pre");
                    let mask_label = format!("{layer_label}_mask");
                    chains.push(format!(
                        "[b{b}]trim=start={start_s:.4}:end={end_s:.4},setpts=PTS-STARTPTS,\
                         crop={cw}:{ch}:{cx}:{cy},{scale_step},setsar=1{border_step},format=yuva420p[{pre_label}]"
                    ));
                    chains.push(format!(
                        "color=c=white:s={lw}x{lh}:d=0.04:r=30,format=gray,\
                         geq='clip(255*({r}+0.5-sqrt(pow(max(0\\,{r}-X)+max(0\\,X-({lw}-1-{r}))\\,2)+pow(max(0\\,{r}-Y)+max(0\\,Y-({lh}-1-{r}))\\,2)))\\,0\\,255)',\
                         loop=-1:size=1:start=0[{mask_label}]"
                    ));
                    chains.push(format!(
                        "[{pre_label}][{mask_label}]alphamerge[{layer_label}]"
                    ));
                } else {
                    chains.push(format!(
                        "[b{b}]trim=start={start_s:.4}:end={end_s:.4},setpts=PTS-STARTPTS,\
                         crop={cw}:{ch}:{cx}:{cy},{scale_step},setsar=1{border_step}[{layer_label}]"
                    ));
                }
            }

            let x_expr = overlay_pos_expr(lx, &spec.keyframes, &layer.id, true, out_w, lw);
            let y_expr = overlay_pos_expr(ly, &spec.keyframes, &layer.id, false, out_h, lh);
            let next_base = format!("seg{s_idx}_base{}", l_idx + 1);
            chains.push(format!(
                "[{base_label}][{layer_label}]overlay=x={x_expr}:y={y_expr}:shortest=1[{next_base}]"
            ));
            base_label = next_base;
        }

        let creative_effects = plan
            .motion_sequences
            .get(s_idx)
            .map(|ms| build_creative_effects_chain(&ms.effects, out_w))
            .unwrap_or_default();
        let has_explicit_flash = plan
            .motion_sequences
            .get(s_idx)
            .is_some_and(|ms| ms.effects.iter().any(|e| e.kind == MotionEffectKind::Flash));
        let impact_step = if spec.transition_in.kind == TransitionKind::ImpactCut
            && spec.transition_in.duration_ms > 0
            && !has_explicit_flash
        {
            let d = (spec.transition_in.duration_ms.min(250) as f64) / 1000.0;
            format!(",eq=brightness=0.16:enable='between(t,0,{d:.3})'")
        } else {
            String::new()
        };

        let seg_out = format!("seg{s_idx}_out");
        chains.push(format!(
            "[{base_label}]setsar=1,settb=1/30{impact_step}{creative_effects}[{seg_out}]"
        ));
        seg_outs.push(seg_out);
    }

    if seg_outs.len() == 1 {
        chains.push(format!("[{}]format=yuv420p[vout]", seg_outs[0]));
    } else {
        let has_xfade = xfade_overlap_ms.iter().skip(1).any(|&ms| ms > 0);
        if !has_xfade {
            let inputs: String = seg_outs.iter().map(|s| format!("[{s}]")).collect();
            chains.push(format!(
                "{inputs}concat=n={}:v=1:a=0,setsar=1,format=yuv420p[vout]",
                seg_outs.len()
            ));
        } else {
            let mut cur_label = seg_outs[0].clone();
            let mut cur_dur_ms = seg_specs[0].end_ms.saturating_sub(seg_specs[0].start_ms);
            for i in 1..seg_outs.len() {
                let next_label = &seg_outs[i];
                let tr_ms = xfade_overlap_ms[i];
                let eff_start_ms = seg_specs[i].start_ms.saturating_sub(tr_ms);
                let next_eff_dur_ms = seg_specs[i].end_ms.saturating_sub(eff_start_ms);
                let to_layout = plan
                    .segments
                    .get(i)
                    .map(|s| s.layout)
                    .unwrap_or(CompositionLayout::GameplayFocus);
                let xf_name = build_xfade_name_for(seg_specs[i].transition_in.kind, to_layout)
                    .unwrap_or("fade");
                let out_lbl = if i + 1 == seg_outs.len() {
                    "xf_final".to_string()
                } else {
                    format!("xf_{i}")
                };
                if tr_ms == 0 {
                    chains.push(format!(
                        "[{cur_label}][{next_label}]concat=n=2:v=1:a=0,settb=1/30[{out_lbl}]"
                    ));
                    cur_dur_ms += next_eff_dur_ms;
                } else {
                    let offset_s = cur_dur_ms.saturating_sub(tr_ms) as f64 / 1000.0;
                    let tr_s = tr_ms as f64 / 1000.0;
                    chains.push(format!(
                        "[{cur_label}][{next_label}]xfade=transition={xf_name}:duration={tr_s:.3}:offset={offset_s:.3},settb=1/30[{out_lbl}]"
                    ));
                    cur_dur_ms = cur_dur_ms + next_eff_dur_ms - tr_ms;
                }
                cur_label = out_lbl;
            }
            chains.push(format!("[{cur_label}]setsar=1,format=yuv420p[vout]"));
        }
    }

    Ok(StaticCompositionGraph {
        filter_complex: chains.join(";\n"),
        output_label: "vout".to_string(),
        output_width: out_w,
        output_height: out_h,
        segment_count: seg_outs.len(),
        branch_count: video_branch_count,
    })
}

/// Deterministic granular cache key covering source fingerprint, plan revision/segments,
/// renderer version, and target 9:16 resolution (PRD §11).
pub fn composition_cache_key(
    clip_id: &str,
    source_fingerprint: &str,
    plan: &GamingCompositionPlan,
    quality: CompositionRenderQuality,
) -> String {
    let (w, h) = quality.dimensions();
    let plan_bytes = serde_json::to_vec(plan).unwrap_or_default();
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in clip_id
        .as_bytes()
        .iter()
        .chain(b"|")
        .chain(source_fingerprint.as_bytes())
        .chain(b"|")
        .chain(GAMING_RENDERER_VERSION.as_bytes())
        .chain(b"|")
        .chain(plan_bytes.iter())
    {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{clip_id}_{w}x{h}_{hash:016x}")
}

/// Validate rendered output dimensions with `ffprobe` before atomic publication.
pub fn validate_rendered_video(
    output_path: &Path,
    expected_w: u32,
    expected_h: u32,
) -> Result<(), CompositionRenderError> {
    let probe = std::process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height",
            "-of",
            "csv=p=0:s=x",
        ])
        .arg(output_path)
        .output()
        .map_err(|e| CompositionRenderError::RenderFailed(format!("ffprobe error: {e}")))?;

    if !probe.status.success() {
        return Err(CompositionRenderError::RenderFailed(
            String::from_utf8_lossy(&probe.stderr).to_string(),
        ));
    }
    let dims = String::from_utf8_lossy(&probe.stdout).trim().to_string();
    let expected = format!("{expected_w}x{expected_h}");
    if dims != expected {
        return Err(CompositionRenderError::RenderFailed(format!(
            "unexpected output dimensions {dims}, expected {expected}"
        )));
    }
    Ok(())
}

/// Probe `(has_audio, video_start_s, audio_start_s)` from `source_path` using `ffprobe`.
fn probe_av_start_times(source_path: &Path) -> (bool, f64, f64) {
    let Ok(out) = std::process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_type,start_time",
            "-of",
            "csv=p=0",
        ])
        .arg(source_path)
        .output()
    else {
        return (false, 0.0, 0.0);
    };
    if !out.status.success() {
        return (false, 0.0, 0.0);
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut v_start = 0.0f64;
    let mut a_start = 0.0f64;
    let mut has_v = false;
    let mut has_a = false;
    for line in text.lines() {
        let mut parts = line.split(',');
        let kind = parts.next().unwrap_or("").trim();
        let st = parts.next().unwrap_or("0").trim().parse::<f64>().unwrap_or(0.0);
        if kind == "video" && !has_v {
            v_start = st;
            has_v = true;
        } else if kind == "audio" && !has_a {
            a_start = st;
            has_a = true;
        }
    }
    (has_a, v_start, a_start)
}

/// Render a `GamingCompositionPlan` to `dest_path` using resource-aware permit scheduling,
/// cancellation checks, optional source seek range `(start_s, end_s)`, and atomic temp-file
/// validation so stale previews are never corrupted.
pub async fn render_gaming_composition_to_file(
    source_path: &Path,
    dest_path: &Path,
    plan: &GamingCompositionPlan,
    src_size: (u32, u32),
    quality: CompositionRenderQuality,
    clip_range_s: Option<(f64, f64)>,
    cancel: Option<&AtomicBool>,
) -> Result<(u32, u32), CompositionRenderError> {
    if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
        return Err(CompositionRenderError::Cancelled);
    }
    let (out_w, out_h) = quality.dimensions();
    let graph = build_static_composition_filtergraph(plan, src_size, Some((out_w, out_h)))?;

    let priority = match quality {
        CompositionRenderQuality::PreviewLow | CompositionRenderQuality::PreviewStandard => {
            MediaPriority::Interactive
        }
        CompositionRenderQuality::ExportFull => MediaPriority::Background,
    };
    let _permit = acquire_prioritized_permit(priority).await;
    if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
        return Err(CompositionRenderError::Cancelled);
    }

    if let Some(parent) = dest_path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| CompositionRenderError::RenderFailed(e.to_string()))?;
    }

    let tmp_path = dest_path.with_extension("tmp.mp4");
    let _ = tokio::fs::remove_file(&tmp_path).await;

    let freeze_ranges: Vec<(f64, f64)> = plan
        .motion_sequences
        .iter()
        .flat_map(|ms| {
            ms.effects
                .iter()
                .filter(|e| e.kind == MotionEffectKind::FreezeFrame && e.end_ms > e.start_ms)
                .map(move |e| {
                    (
                        (ms.start_ms + e.start_ms) as f64 / 1000.0,
                        (ms.start_ms + e.end_ms).min(ms.end_ms) as f64 / 1000.0,
                    )
                })
        })
        .filter(|(a, b)| b > a)
        .collect();
    let muffle_filter = if freeze_ranges.is_empty() {
        String::new()
    } else {
        let en: Vec<String> = freeze_ranges
            .iter()
            .map(|(a, b)| format!("between(t\\,{a:.3}\\,{b:.3})"))
            .collect();
        format!(",lowpass=f=450:enable='{}',volume=0.85:enable='{}'", en.join("+"), en.join("+"))
    };

    let (has_audio, v_start_s, a_start_s) = probe_av_start_times(source_path);
    let mut filter_complex = graph.filter_complex.clone();
    let audio_map = if has_audio && clip_range_s.is_none() {
        let delta_ms = ((a_start_s - v_start_s) * 1000.0).round() as i64;
        if delta_ms > 1 {
            filter_complex.push_str(&format!(
                ";\n[0:a]asetpts=PTS-STARTPTS,adelay={delta_ms}:all=1{muffle_filter}[aout]"
            ));
        } else if delta_ms < -1 {
            let trim_s = (-delta_ms) as f64 / 1000.0;
            filter_complex.push_str(&format!(
                ";\n[0:a]asetpts=PTS-STARTPTS,atrim=start={trim_s:.4},asetpts=PTS-STARTPTS{muffle_filter}[aout]"
            ));
        } else {
            filter_complex.push_str(&format!(
                ";\n[0:a]asetpts=PTS-STARTPTS{muffle_filter}[aout]"
            ));
        }
        "[aout]"
    } else if has_audio && !muffle_filter.is_empty() {
        filter_complex.push_str(&format!(
            ";\n[0:a]asetpts=PTS-STARTPTS{muffle_filter}[aout]"
        ));
        "[aout]"
    } else {
        "0:a?"
    };

    let _permit = crate::acquire_prioritized_permit(crate::MediaPriority::Interactive).await;

    let codecs = crate::hw_profile::active_codec_chain(true, crate::hardware_capabilities().await);
    let mut last_err = String::new();
    let mut succeeded = false;
    for vcodec in codecs {
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return Err(CompositionRenderError::Cancelled);
        }
        let mut cmd = tokio::process::Command::new("ffmpeg");
        cmd.kill_on_drop(true);
        cmd.args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y"]);
        if let Some((ss, ee)) = clip_range_s {
            let dur = (ee - ss).max(0.1);
            cmd.args(["-ss", &format!("{ss:.3}"), "-t", &format!("{dur:.3}")]);
        }
        cmd.arg("-i")
            .arg(source_path)
            .args(["-filter_complex", &filter_complex, "-map", "[vout]"])
            .args(["-map", audio_map, "-c:v", vcodec]);
        if vcodec == "libx264" {
            cmd.args(["-preset", quality.preset()]);
        } else {
            cmd.args(crate::production_video_quality_args(vcodec));
        }
        cmd.args(["-c:a", "aac", "-pix_fmt", "yuv420p"]).arg(&tmp_path);

        let out = cmd
            .output()
            .await
            .map_err(|e| CompositionRenderError::RenderFailed(e.to_string()))?;

        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return Err(CompositionRenderError::Cancelled);
        }
        if out.status.success() {
            succeeded = true;
            break;
        }
        crate::hw_profile::mark_codec_runtime_failed(vcodec);
        let raw = String::from_utf8_lossy(&out.stderr);
        let tail: Vec<&str> = raw.lines().filter(|l| !l.trim().is_empty()).collect();
        last_err = if tail.len() > 15 {
            tail[tail.len() - 15..].join("\n")
        } else {
            tail.join("\n")
        };
    }

    if !succeeded {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(CompositionRenderError::RenderFailed(last_err));
    }

    let tmp_for_val = tmp_path.clone();
    let val_res = tokio::task::spawn_blocking(move || validate_rendered_video(&tmp_for_val, out_w, out_h))
        .await
        .map_err(|e| CompositionRenderError::RenderFailed(format!("validate join error: {e}")))?;
    if let Err(e) = val_res {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(e);
    }

    tokio::fs::rename(&tmp_path, dest_path)
        .await
        .map_err(|e| CompositionRenderError::RenderFailed(e.to_string()))?;

    Ok((out_w, out_h))
}

#[cfg(test)]
mod tests {
    use super::*;
    use clipforge_motion::gaming_composition::{
        CanvasSpec, CompositionTransition, DetectedRegion, RegionSource, SegmentOrigin,
    };

    fn analysis_with_facecam() -> SourceAnalysis {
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
    fn builds_all_eight_layouts_and_falls_back_without_facecam() {
        let with_fc = analysis_with_facecam();
        let layouts = [
            CompositionLayout::OriginalFit,
            CompositionLayout::ClassicGrid,
            CompositionLayout::GameplayFocus,
            CompositionLayout::FacecamFocus,
            CompositionLayout::FacecamPip,
            CompositionLayout::AsymmetricSplit,
            CompositionLayout::TripleZone,
            CompositionLayout::ClutchFocus,
        ];
        for layout in layouts {
            let layers = build_static_layers(layout, &with_fc);
            assert!(!layers.is_empty());
            for (i, l) in layers.iter().enumerate() {
                assert!(l.validate(&format!("layer[{i}]")).is_ok());
            }
        }

        let no_fc = SourceAnalysis::default();
        assert_eq!(
            resolve_safe_layout(CompositionLayout::FacecamPip, &no_fc),
            CompositionLayout::OriginalFit
        );
        assert_eq!(
            resolve_safe_layout(CompositionLayout::GameplayFocus, &no_fc),
            CompositionLayout::GameplayFocus
        );
    }

    #[test]
    fn builds_single_decode_graph_and_rejects_non_9_16_output() {
        let analysis = analysis_with_facecam();
        let plan = GamingCompositionPlan {
            schema_version: 1,
            template_id: None,
            motion_template_id: None,
            canvas: CanvasSpec::default(),
            source_analysis: analysis.clone(),
            motion_sequences: vec![],
            segments: vec![
                CompositionSegment {
                    id: "s1".to_string(),
                    start_ms: 0,
                    end_ms: 1000,
                    layout: CompositionLayout::ClassicGrid,
                    origin: SegmentOrigin::Manual,
                    confidence: 1.0,
                    scores: None,
                    locked: false,
                    enabled: true,
                    revision: 1,
                    transition_in: CompositionTransition::cut(),
                    transition_out: CompositionTransition::cut(),
                    layers: build_static_layers(CompositionLayout::ClassicGrid, &analysis),
                    keyframes: vec![],
                    evidence: vec![],
                    warnings: vec![],
                },
                CompositionSegment {
                    id: "s2".to_string(),
                    start_ms: 1000,
                    end_ms: 2000,
                    layout: CompositionLayout::FacecamPip,
                    origin: SegmentOrigin::Manual,
                    confidence: 1.0,
                    scores: None,
                    locked: false,
                    enabled: true,
                    revision: 1,
                    transition_in: CompositionTransition::cut(),
                    transition_out: CompositionTransition::cut(),
                    layers: build_static_layers(CompositionLayout::FacecamPip, &analysis),
                    keyframes: vec![],
                    evidence: vec![],
                    warnings: vec![],
                },
            ],
        };

        assert!(build_static_composition_filtergraph(&plan, (1280, 720), Some((1280, 720))).is_err());

        let graph = build_static_composition_filtergraph(&plan, (1280, 720), None).unwrap();
        assert_eq!(graph.output_width, 1080);
        assert_eq!(graph.output_height, 1920);
        assert_eq!(graph.segment_count, 2);
        assert_eq!(graph.branch_count, 4);
        assert!(graph
            .filter_complex
            .contains("[0:v]setpts=PTS-STARTPTS,fps=30,split=4[b0][b1][b2][b3]"));
        assert!(graph.filter_complex.contains("concat=n=2:v=1:a=0"));
    }

    #[test]
    fn ffmpeg_renders_static_multi_segment_1080x1920_if_available() {
        let Ok(check) = std::process::Command::new("ffmpeg").arg("-version").output() else {
            return;
        };
        if !check.status.success() {
            return;
        }

        let analysis = analysis_with_facecam();
        let plan = GamingCompositionPlan {
            schema_version: 1,
            template_id: None,
            motion_template_id: None,
            canvas: CanvasSpec::default(),
            source_analysis: analysis.clone(),
            motion_sequences: vec![],
            segments: vec![
                CompositionSegment {
                    id: "s1".to_string(),
                    start_ms: 0,
                    end_ms: 1000,
                    layout: CompositionLayout::ClassicGrid,
                    origin: SegmentOrigin::Manual,
                    confidence: 1.0,
                    scores: None,
                    locked: false,
                    enabled: true,
                    revision: 1,
                    transition_in: CompositionTransition::cut(),
                    transition_out: CompositionTransition::cut(),
                    layers: build_static_layers(CompositionLayout::ClassicGrid, &analysis),
                    keyframes: vec![],
                    evidence: vec![],
                    warnings: vec![],
                },
                CompositionSegment {
                    id: "s2".to_string(),
                    start_ms: 1000,
                    end_ms: 2000,
                    layout: CompositionLayout::FacecamPip,
                    origin: SegmentOrigin::Manual,
                    confidence: 1.0,
                    scores: None,
                    locked: false,
                    enabled: true,
                    revision: 1,
                    transition_in: CompositionTransition::cut(),
                    transition_out: CompositionTransition::cut(),
                    layers: build_static_layers(CompositionLayout::FacecamPip, &analysis),
                    keyframes: vec![],
                    evidence: vec![],
                    warnings: vec![],
                },
            ],
        };

        let graph = build_static_composition_filtergraph(&plan, (1280, 720), None).unwrap();
        let tmp = std::env::temp_dir().join("clipforge_gme_phase3_test.mp4");
        let _ = std::fs::remove_file(&tmp);

        let status = std::process::Command::new("ffmpeg")
            .args([
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=1280x720:rate=30:duration=2",
                "-filter_complex",
                &graph.filter_complex,
                "-map",
                "[vout]",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-t",
                "2",
            ])
            .arg(&tmp)
            .output()
            .expect("run ffmpeg");

        assert!(
            status.status.success(),
            "ffmpeg failed: {}",
            String::from_utf8_lossy(&status.stderr)
        );

        let probe = std::process::Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-select_streams",
                "v:0",
                "-show_entries",
                "stream=width,height",
                "-of",
                "csv=p=0:s=x",
            ])
            .arg(&tmp)
            .output()
            .expect("run ffprobe");
        let dims = String::from_utf8_lossy(&probe.stdout).trim().to_string();
        let _ = std::fs::remove_file(&tmp);
        assert_eq!(dims, "1080x1920");
    }

    #[test]
    fn ffmpeg_renders_slide_transition_and_keyframe_1080x1920_if_available() {
        let Ok(check) = std::process::Command::new("ffmpeg").arg("-version").output() else {
            return;
        };
        if !check.status.success() {
            return;
        }

        let analysis = analysis_with_facecam();
        let mut s2_layers = build_static_layers(CompositionLayout::FacecamPip, &analysis);
        let pip_id = s2_layers[1].id.clone();

        let plan = GamingCompositionPlan {
            schema_version: 1,
            template_id: None,
            motion_template_id: None,
            canvas: CanvasSpec::default(),
            source_analysis: analysis.clone(),
            motion_sequences: vec![],
            segments: vec![
                CompositionSegment {
                    id: "s1".to_string(),
                    start_ms: 0,
                    end_ms: 1000,
                    layout: CompositionLayout::ClassicGrid,
                    origin: SegmentOrigin::Manual,
                    confidence: 1.0,
                    scores: None,
                    locked: false,
                    enabled: true,
                    revision: 1,
                    transition_in: CompositionTransition::cut(),
                    transition_out: CompositionTransition::cut(),
                    layers: build_static_layers(CompositionLayout::ClassicGrid, &analysis),
                    keyframes: vec![],
                    evidence: vec![],
                    warnings: vec![],
                },
                CompositionSegment {
                    id: "s2".to_string(),
                    start_ms: 1000,
                    end_ms: 2000,
                    layout: CompositionLayout::FacecamPip,
                    origin: SegmentOrigin::Manual,
                    confidence: 1.0,
                    scores: None,
                    locked: false,
                    enabled: true,
                    revision: 1,
                    transition_in: CompositionTransition {
                        kind: TransitionKind::Slide,
                        duration_ms: 300,
                        easing: clipforge_motion::gaming_composition::EasingKind::EaseOut,
                    },
                    transition_out: CompositionTransition::cut(),
                    layers: s2_layers.drain(..).collect(),
                    keyframes: vec![LayerKeyframe {
                        layer_id: pip_id,
                        time_ms: 500,
                        x: Some(0.05),
                        y: Some(0.70),
                        width: None,
                        height: None,
                        scale: None,
                        opacity: None,
                        easing: clipforge_motion::gaming_composition::EasingKind::Linear,
                    }],
                    evidence: vec![],
                    warnings: vec![],
                },
            ],
        };

        let graph = build_static_composition_filtergraph(&plan, (1280, 720), None).unwrap();
        assert!(graph.filter_complex.contains("xfade=transition=slideleft"));

        let tmp = std::env::temp_dir().join("clipforge_gme_phase4_test.mp4");
        let _ = std::fs::remove_file(&tmp);

        let status = std::process::Command::new("ffmpeg")
            .args([
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=1280x720:rate=30:duration=2",
                "-filter_complex",
                &graph.filter_complex,
                "-map",
                "[vout]",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
            ])
            .arg(&tmp)
            .output()
            .expect("run ffmpeg");

        assert!(
            status.status.success(),
            "ffmpeg failed: {}",
            String::from_utf8_lossy(&status.stderr)
        );

        let probe = std::process::Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-select_streams",
                "v:0",
                "-show_entries",
                "stream=width,height",
                "-of",
                "csv=p=0:s=x",
            ])
            .arg(&tmp)
            .output()
            .expect("run ffprobe");
        let dims = String::from_utf8_lossy(&probe.stdout).trim().to_string();
        let _ = std::fs::remove_file(&tmp);
        assert_eq!(dims, "1080x1920");
    }

    #[test]
    fn cache_key_changes_with_quality_and_plan_edits() {
        let analysis = analysis_with_facecam();
        let mut plan = GamingCompositionPlan {
            schema_version: 1,
            template_id: Some("gaming_dynamic_pro".to_string()),
            motion_template_id: None,
            canvas: CanvasSpec::default(),
            source_analysis: analysis.clone(),
            motion_sequences: vec![],
            segments: vec![CompositionSegment {
                id: "s1".to_string(),
                start_ms: 0,
                end_ms: 1000,
                layout: CompositionLayout::ClassicGrid,
                origin: SegmentOrigin::Manual,
                confidence: 1.0,
                scores: None,
                locked: false,
                enabled: true,
                revision: 1,
                transition_in: CompositionTransition::cut(),
                transition_out: CompositionTransition::cut(),
                layers: build_static_layers(CompositionLayout::ClassicGrid, &analysis),
                keyframes: vec![],
                evidence: vec![],
                warnings: vec![],
            }],
        };

        let k_low = composition_cache_key("c1", "fp1", &plan, CompositionRenderQuality::PreviewLow);
        let k_full = composition_cache_key("c1", "fp1", &plan, CompositionRenderQuality::ExportFull);
        assert_ne!(k_low, k_full);
        assert!(k_low.contains("540x960"));
        assert!(k_full.contains("1080x1920"));

        plan.segments[0].revision += 1;
        let k_low_edited = composition_cache_key("c1", "fp1", &plan, CompositionRenderQuality::PreviewLow);
        assert_ne!(k_low, k_low_edited);
    }

    #[test]
    fn ffmpeg_soak_all_layouts_preview_and_export_if_available() {
        let Ok(check) = std::process::Command::new("ffmpeg").arg("-version").output() else {
            return;
        };
        if !check.status.success() {
            return;
        }

        let analysis = analysis_with_facecam();
        let layouts = [
            CompositionLayout::OriginalFit,
            CompositionLayout::ClassicGrid,
            CompositionLayout::GameplayFocus,
            CompositionLayout::FacecamFocus,
            CompositionLayout::FacecamPip,
            CompositionLayout::AsymmetricSplit,
            CompositionLayout::TripleZone,
            CompositionLayout::ClutchFocus,
        ];
        let segments: Vec<CompositionSegment> = layouts
            .iter()
            .enumerate()
            .map(|(i, layout)| CompositionSegment {
                id: format!("soak_{i}"),
                start_ms: (i as u32) * 500,
                end_ms: ((i as u32) + 1) * 500,
                layout: *layout,
                origin: SegmentOrigin::Ai,
                confidence: 0.9,
                scores: None,
                locked: false,
                enabled: true,
                revision: 1,
                transition_in: CompositionTransition::cut(),
                transition_out: CompositionTransition::cut(),
                layers: build_static_layers(*layout, &analysis),
                keyframes: vec![],
                evidence: vec![],
                warnings: vec![],
            })
            .collect();

        let plan = GamingCompositionPlan {
            schema_version: 1,
            template_id: Some("gaming_dynamic_pro".to_string()),
            motion_template_id: None,
            canvas: CanvasSpec::default(),
            source_analysis: analysis.clone(),
            segments,
            motion_sequences: vec![],
        };

        for quality in [
            CompositionRenderQuality::PreviewLow,
            CompositionRenderQuality::ExportFull,
        ] {
            let (out_w, out_h) = quality.dimensions();
            let t0 = std::time::Instant::now();
            let graph =
                build_static_composition_filtergraph(&plan, (1280, 720), Some((out_w, out_h)))
                    .unwrap();
            let tmp = std::env::temp_dir().join(format!("clipforge_gme_soak_{out_w}x{out_h}.mp4"));
            let _ = std::fs::remove_file(&tmp);

            let out = std::process::Command::new("ffmpeg")
                .args([
                    "-y",
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc=size=1280x720:rate=30:duration=4",
                    "-filter_complex",
                    &graph.filter_complex,
                    "-map",
                    "[vout]",
                    "-c:v",
                    "libx264",
                    "-preset",
                    quality.preset(),
                ])
                .arg(&tmp)
                .output()
                .expect("run ffmpeg soak");

            assert!(
                out.status.success(),
                "ffmpeg soak ({out_w}x{out_h}) failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            assert!(validate_rendered_video(&tmp, out_w, out_h).is_ok());
            let _ = std::fs::remove_file(&tmp);
            eprintln!(
                "GME_SOAK quality={:?} ({}x{}) elapsed_ms={}",
                quality,
                out_w,
                out_h,
                t0.elapsed().as_millis()
            );
        }
    }

    #[tokio::test]
    async fn failed_render_preserves_existing_valid_preview_file() {
        let analysis = analysis_with_facecam();
        let plan = GamingCompositionPlan {
            schema_version: 1,
            template_id: None,
            motion_template_id: None,
            canvas: CanvasSpec::default(),
            source_analysis: analysis.clone(),
            motion_sequences: vec![],
            segments: vec![CompositionSegment {
                id: "s1".to_string(),
                start_ms: 0,
                end_ms: 1000,
                layout: CompositionLayout::GameplayFocus,
                origin: SegmentOrigin::Manual,
                confidence: 1.0,
                scores: None,
                locked: false,
                enabled: true,
                revision: 1,
                transition_in: CompositionTransition::cut(),
                transition_out: CompositionTransition::cut(),
                layers: build_static_layers(CompositionLayout::GameplayFocus, &analysis),
                keyframes: vec![],
                evidence: vec![],
                warnings: vec![],
            }],
        };

        let dest = std::env::temp_dir().join("clipforge_gme_preserve_valid.mp4");
        std::fs::write(&dest, b"VALID_PREVIOUS_PREVIEW").unwrap();

        let missing_src = std::env::temp_dir().join("clipforge_missing_source_xyz.mp4");
        let res = render_gaming_composition_to_file(
            &missing_src,
            &dest,
            &plan,
            (1280, 720),
            CompositionRenderQuality::PreviewLow,
            Some((0.0, 1.0)),
            None,
        )
        .await;

        assert!(res.is_err());
        assert_eq!(std::fs::read(&dest).unwrap(), b"VALID_PREVIOUS_PREVIEW");
        let _ = std::fs::remove_file(&dest);
    }

    #[test]
    fn ffmpeg_renders_animated_motion_template_without_black_letterboxing() {
        let Ok(check) = std::process::Command::new("ffmpeg").arg("-version").output() else {
            return;
        };
        if !check.status.success() {
            return;
        }

        let tpl = clipforge_motion::gaming_motion_template::find_motion_template("reaction_punch");
        let analysis = analysis_with_facecam();
        let seqs: Vec<_> = tpl
            .motion_sequences
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let mut cloned = s.clone();
                cloned.start_ms = (i as u32) * 800;
                cloned.end_ms = ((i as u32) + 1) * 800;
                cloned
            })
            .collect();
        let segs: Vec<CompositionSegment> = seqs
            .iter()
            .map(|s| CompositionSegment {
                id: s.id.clone(),
                start_ms: s.start_ms,
                end_ms: s.end_ms,
                layout: s.composition_layout,
                origin: SegmentOrigin::Ai,
                confidence: 0.9,
                scores: None,
                locked: false,
                enabled: true,
                revision: 1,
                transition_in: s.transition_in.clone(),
                transition_out: s.transition_out.clone(),
                layers: build_static_layers(s.composition_layout, &analysis),
                keyframes: vec![],
                evidence: vec![],
                warnings: vec![],
            })
            .collect();

        let plan = GamingCompositionPlan {
            schema_version: 1,
            template_id: Some("reaction_punch".to_string()),
            motion_template_id: Some("reaction_punch".to_string()),
            canvas: CanvasSpec::default(),
            source_analysis: analysis.clone(),
            segments: segs,
            motion_sequences: seqs,
        };

        let graph = build_static_composition_filtergraph(&plan, (1280, 720), None).unwrap();
        assert!(graph.filter_complex.contains("eval=frame"));

        let tmp = std::env::temp_dir().join("clipforge_gme_animated_rp.mp4");
        let _ = std::fs::remove_file(&tmp);
        let status = std::process::Command::new("ffmpeg")
            .args([
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=1280x720:rate=30:duration=3",
                "-filter_complex",
                &graph.filter_complex,
                "-map",
                "[vout]",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
            ])
            .arg(&tmp)
            .output()
            .expect("run ffmpeg animated");

        assert!(
            status.status.success(),
            "ffmpeg animated failed: {}",
            String::from_utf8_lossy(&status.stderr)
        );
        assert!(validate_rendered_video(&tmp, 1080, 1920).is_ok());
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn ffmpeg_renders_dynamic_hybrid_motion_template() {
        let Ok(check) = std::process::Command::new("ffmpeg").arg("-version").output() else {
            return;
        };
        if !check.status.success() {
            return;
        }
        let analysis = analysis_with_facecam();
        let plan = clipforge_motion::gaming_composition_planner::plan_gaming_motion_with_template(
            14_000,
            "dynamic_hybrid",
            None,
            &analysis,
            0.2,
            None,
        );
        let graph = build_static_composition_filtergraph(&plan, (1280, 720), Some((540, 960))).unwrap();
        let tmp = std::env::temp_dir().join("clipforge_gme_dynamic_hybrid.mp4");
        let _ = std::fs::remove_file(&tmp);
        let status = std::process::Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=1280x720:rate=30:duration=14",
                "-filter_complex",
                &graph.filter_complex,
                "-map",
                "[vout]",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
            ])
            .arg(&tmp)
            .output()
            .expect("run ffmpeg dynamic_hybrid");
        assert!(
            status.status.success(),
            "ffmpeg dynamic_hybrid failed: {}",
            String::from_utf8_lossy(&status.stderr)
        );
        let _ = std::fs::remove_file(&tmp);
    }

    #[tokio::test]
    async fn ffmpeg_av_sync_60fps_multi_transition_and_gap_fill() {
        if std::process::Command::new("ffmpeg").arg("-version").output().is_err() {
            return;
        }
        let src_tmp = std::env::temp_dir().join("clipforge_gme_60fps_av_src.mp4");
        let out_tmp = std::env::temp_dir().join("clipforge_gme_60fps_av_out.mp4");
        let _ = std::fs::remove_file(&src_tmp);
        let _ = std::fs::remove_file(&out_tmp);

        // Generate 4s 60fps source with audio.
        let src_gen = std::process::Command::new("ffmpeg")
            .args([
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=1280x720:rate=60:duration=4",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=880:duration=4",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-c:a",
                "aac",
            ])
            .arg(&src_tmp)
            .output()
            .expect("generate 60fps av source");
        assert!(src_gen.status.success());

        // Plan with an intentional 1000ms gap (1500..2500) + multiple transitions.
        let analysis = analysis_with_facecam();
        let make_seg = |id: &str, start_ms: u32, end_ms: u32, layout: CompositionLayout, tr: CompositionTransition| CompositionSegment {
            id: id.to_string(),
            start_ms,
            end_ms,
            layout,
            origin: SegmentOrigin::Ai,
            confidence: 0.9,
            scores: None,
            locked: false,
            enabled: true,
            revision: 1,
            transition_in: tr,
            transition_out: CompositionTransition::cut(),
            layers: build_static_layers(layout, &analysis),
            keyframes: vec![],
            evidence: vec![],
            warnings: vec![],
        };

        let plan = GamingCompositionPlan {
            schema_version: 1,
            template_id: Some("dynamic_split_switch".to_string()),
            motion_template_id: Some("dynamic_split_switch".to_string()),
            canvas: CanvasSpec::default(),
            source_analysis: analysis.clone(),
            motion_sequences: vec![],
            segments: vec![
                make_seg("s0", 0, 1500, CompositionLayout::AsymmetricSplit, CompositionTransition::cut()),
                make_seg(
                    "s1",
                    2500,
                    4000,
                    CompositionLayout::GameplayFocus,
                    CompositionTransition {
                        kind: TransitionKind::Slide,
                        duration_ms: 350,
                        easing: clipforge_motion::gaming_composition::EasingKind::EaseOut,
                    },
                ),
            ],
        };

        let res = render_gaming_composition_to_file(
            &src_tmp,
            &out_tmp,
            &plan,
            (1280, 720),
            CompositionRenderQuality::PreviewLow,
            None,
            None,
        )
        .await;
        assert!(res.is_ok(), "render failed: {:?}", res.err());

        let probe = std::process::Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-show_entries",
                "stream=codec_type,duration",
                "-of",
                "csv=p=0",
            ])
            .arg(&out_tmp)
            .output()
            .expect("ffprobe av out");
        assert!(probe.status.success());
        let txt = String::from_utf8_lossy(&probe.stdout);
        let mut v_dur = 0.0f64;
        let mut a_dur = 0.0f64;
        for line in txt.lines() {
            let mut parts = line.split(',');
            let kind = parts.next().unwrap_or("").trim();
            let dur = parts.next().unwrap_or("0").trim().parse::<f64>().unwrap_or(0.0);
            if kind == "video" {
                v_dur = dur;
            } else if kind == "audio" {
                a_dur = dur;
            }
        }
        assert!(
            (v_dur - a_dur).abs() <= 0.04,
            "A/V duration mismatch > 40ms: video={v_dur:.4}s audio={a_dur:.4}s"
        );
        let _ = std::fs::remove_file(&src_tmp);
        let _ = std::fs::remove_file(&out_tmp);
    }
}
