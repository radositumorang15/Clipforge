//! Source region tracking, manual calibration, and safe fallback logic
//! for the ClipForge Gaming Motion Engine (Phase 2).
//!
//! Separated from `gaming_composition` schema and `ClipStyle`:
//! - Never hardcodes one facecam corner.
//! - Computes persistence, stability, drift, and calibrated confidence.
//! - Preserves manual ROI calibration and falls back safely when uncertain.

use serde::{Deserialize, Serialize};

use crate::gaming_composition::{
    DetectedRegion, NormalizedRect, RegionSource, SourceAnalysis, DEFAULT_ANALYSIS_VERSION,
};

pub const MIN_AUTO_FACECAM_CONFIDENCE: f32 = 0.35;
pub const REVIEW_REQUIRED_CONFIDENCE: f32 = 0.65;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FacecamSample {
    pub t_s: f64,
    pub rect: NormalizedRect,
    pub score: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RegionTrackingSummary {
    pub analysis: SourceAnalysis,
    pub persistence: f32,
    pub stability: f32,
    pub max_drift: f32,
    pub drifted: bool,
    pub hud_occlusion_risk: f32,
    pub review_required: bool,
    pub warnings: Vec<String>,
}

fn iou(a: NormalizedRect, b: NormalizedRect) -> f32 {
    let ax2 = a.x + a.width;
    let ay2 = a.y + a.height;
    let bx2 = b.x + b.width;
    let by2 = b.y + b.height;
    let ix1 = a.x.max(b.x);
    let iy1 = a.y.max(b.y);
    let ix2 = ax2.min(bx2);
    let iy2 = ay2.min(by2);
    let inter = (ix2 - ix1).max(0.0) * (iy2 - iy1).max(0.0);
    let union = a.width * a.height + b.width * b.height - inter;
    if union > 1e-6 {
        inter / union
    } else {
        0.0
    }
}

fn median(vals: &mut [f32]) -> f32 {
    vals.sort_by(|a, b| a.total_cmp(b));
    let mid = vals.len() / 2;
    if vals.len() % 2 == 1 {
        vals[mid]
    } else {
        (vals[mid - 1] + vals[mid]) * 0.5
    }
}

/// Cluster facecam samples over time, compute stability/confidence, and estimate gameplay region.
pub fn track_facecam_and_gameplay(
    source_id: &str,
    samples: &[FacecamSample],
    total_sampled_frames: usize,
) -> RegionTrackingSummary {
    if total_sampled_frames == 0 || samples.is_empty() {
        return RegionTrackingSummary {
            analysis: fallback_source_analysis(source_id),
            persistence: 0.0,
            stability: 0.0,
            max_drift: 0.0,
            drifted: false,
            hud_occlusion_risk: 0.0,
            review_required: true,
            warnings: vec![
                "Facecam tidak terdeteksi; menggunakan original_fit sebagai fallback aman."
                    .to_string(),
            ],
        };
    }

    // Greedy IoU clustering so any corner/position is supported without hardcoding.
    let mut clusters: Vec<Vec<&FacecamSample>> = Vec::new();
    for s in samples {
        let clamped = s.rect.clamped();
        if let Some(cl) = clusters
            .iter_mut()
            .find(|c| iou(c[0].rect.clamped(), clamped) >= 0.35)
        {
            cl.push(s);
        } else {
            clusters.push(vec![s]);
        }
    }

    let best = clusters
        .into_iter()
        .max_by_key(|c| c.len())
        .unwrap_or_default();
    let persistence = (best.len() as f32 / total_sampled_frames as f32).clamp(0.0, 1.0);

    let mut xs: Vec<f32> = best.iter().map(|s| s.rect.clamped().x).collect();
    let mut ys: Vec<f32> = best.iter().map(|s| s.rect.clamped().y).collect();
    let mut ws: Vec<f32> = best.iter().map(|s| s.rect.clamped().width).collect();
    let mut hs: Vec<f32> = best.iter().map(|s| s.rect.clamped().height).collect();

    let mx = median(&mut xs);
    let my = median(&mut ys);
    let mw = median(&mut ws);
    let mh = median(&mut hs);
    let med_rect = NormalizedRect {
        x: mx,
        y: my,
        width: mw,
        height: mh,
    }
    .clamped();

    let med_cx = med_rect.x + med_rect.width * 0.5;
    let med_cy = med_rect.y + med_rect.height * 0.5;
    let mut max_drift = 0.0_f32;
    let mut var_sum = 0.0_f32;
    for s in &best {
        let r = s.rect.clamped();
        let cx = r.x + r.width * 0.5;
        let cy = r.y + r.height * 0.5;
        let d = ((cx - med_cx).powi(2) + (cy - med_cy).powi(2)).sqrt();
        max_drift = max_drift.max(d);
        var_sum += d * d;
    }
    let std_pos = (var_sum / best.len() as f32).sqrt();
    let stability = (1.0 - std_pos * 5.0).clamp(0.0, 1.0);
    let drifted = max_drift > 0.15;
    let avg_score = best.iter().map(|s| s.score.clamp(0.0, 1.0)).sum::<f32>() / best.len() as f32;

    let mut confidence = (0.45 * persistence + 0.35 * stability + 0.20 * avg_score).clamp(0.0, 1.0);
    if drifted {
        confidence = confidence.min(0.55);
    }

    let hud_zones = [
        NormalizedRect {
            x: 0.0,
            y: 0.70,
            width: 0.25,
            height: 0.30,
        },
        NormalizedRect {
            x: 0.75,
            y: 0.0,
            width: 0.25,
            height: 0.20,
        },
        NormalizedRect {
            x: 0.30,
            y: 0.82,
            width: 0.40,
            height: 0.18,
        },
    ];
    let max_hud_iou = hud_zones
        .iter()
        .map(|hz| iou(med_rect, *hz))
        .fold(0.0_f32, f32::max);
    let hud_occlusion_risk = (max_hud_iou * 2.5).clamp(0.0, 1.0);

    let mut warnings = Vec::new();
    if drifted {
        warnings.push("Posisi facecam bergeser antar frame; gunakan segmen aman atau kalibrasi manual.".to_string());
    }
    if hud_occlusion_risk >= 0.45 {
        warnings.push("Area facecam berdekatan dengan zona HUD; periksa risiko oklusi.".to_string());
    }

    let facecam_region = DetectedRegion {
        x: med_rect.x,
        y: med_rect.y,
        width: med_rect.width,
        height: med_rect.height,
        confidence,
        source: RegionSource::Auto,
    };

    let gameplay_region = DetectedRegion {
        x: 0.0,
        y: 0.0,
        width: 1.0,
        height: 1.0,
        confidence: 0.78,
        source: RegionSource::Auto,
    };

    RegionTrackingSummary {
        analysis: SourceAnalysis {
            source_id: source_id.to_string(),
            facecam_region: Some(facecam_region),
            gameplay_region: Some(gameplay_region),
            analysis_version: DEFAULT_ANALYSIS_VERSION.to_string(),
        },
        persistence,
        stability,
        max_drift,
        drifted,
        hud_occlusion_risk,
        review_required: confidence < REVIEW_REQUIRED_CONFIDENCE || drifted,
        warnings,
    }
}

/// Apply manual ROI calibration, marking regions as `RegionSource::Manual` with confidence 1.0.
pub fn apply_manual_calibration(
    analysis: &mut SourceAnalysis,
    facecam_override: Option<NormalizedRect>,
    gameplay_override: Option<NormalizedRect>,
) {
    if let Some(fc) = facecam_override {
        let c = fc.clamped();
        analysis.facecam_region = Some(DetectedRegion {
            x: c.x,
            y: c.y,
            width: c.width,
            height: c.height,
            confidence: 1.0,
            source: RegionSource::Manual,
        });
    }
    if let Some(gp) = gameplay_override {
        let c = gp.clamped();
        analysis.gameplay_region = Some(DetectedRegion {
            x: c.x,
            y: c.y,
            width: c.width,
            height: c.height,
            confidence: 1.0,
            source: RegionSource::Manual,
        });
    }
}

pub fn needs_manual_review(analysis: &SourceAnalysis) -> bool {
    match &analysis.facecam_region {
        None => true,
        Some(fc) => fc.source != RegionSource::Manual && fc.confidence < REVIEW_REQUIRED_CONFIDENCE,
    }
}

pub fn fallback_source_analysis(source_id: &str) -> SourceAnalysis {
    SourceAnalysis {
        source_id: source_id.to_string(),
        facecam_region: None,
        gameplay_region: Some(DetectedRegion {
            x: 0.0,
            y: 0.0,
            width: 1.0,
            height: 1.0,
            confidence: 0.75,
            source: RegionSource::Fallback,
        }),
        analysis_version: DEFAULT_ANALYSIS_VERSION.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_any_corner_without_hardcoding_and_tracks_stability() {
        // Facecam placed in bottom-left corner (not top-right).
        let samples: Vec<FacecamSample> = (0..10)
            .map(|i| FacecamSample {
                t_s: i as f64,
                rect: NormalizedRect {
                    x: 0.03,
                    y: 0.72,
                    width: 0.22,
                    height: 0.22,
                },
                score: 0.92,
            })
            .collect();
        let res = track_facecam_and_gameplay("src_bl", &samples, 10);
        let fc = res.analysis.facecam_region.as_ref().unwrap();
        assert!((fc.x - 0.03).abs() < 1e-4);
        assert!((fc.y - 0.72).abs() < 1e-4);
        assert!(fc.confidence > 0.85);
        assert!(!res.drifted);
        // Bottom-left overlaps minimap HUD zone, so occlusion risk is flagged.
        assert!(res.hud_occlusion_risk > 0.45);
    }

    #[test]
    fn empty_samples_fall_back_safely_and_require_review() {
        let res = track_facecam_and_gameplay("src_empty", &[], 10);
        assert!(res.analysis.facecam_region.is_none());
        assert!(needs_manual_review(&res.analysis));
        assert!(res.review_required);
    }

    #[test]
    fn manual_calibration_overrides_auto_and_clears_review() {
        let mut res = track_facecam_and_gameplay("src_m", &[], 10);
        apply_manual_calibration(
            &mut res.analysis,
            Some(NormalizedRect {
                x: 0.70,
                y: 0.05,
                width: 0.25,
                height: 0.25,
            }),
            None,
        );
        let fc = res.analysis.facecam_region.as_ref().unwrap();
        assert_eq!(fc.source, RegionSource::Manual);
        assert_eq!(fc.confidence, 1.0);
        assert!(!needs_manual_review(&res.analysis));
    }
}
