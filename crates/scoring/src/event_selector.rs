//! AI Director V2 Phase 2A — Isolated Event-Based Audio Selector.
//!
//! This module separates:
//! 1. Event-core identification (`identify_audio_event_cores`)
//! 2. Event-level deduplication (`core_overlap <= 0.35` / proximity)
//! 3. Adaptive boundary extension & output clip construction (`construct_output_window`)
//! 4. Strict footage overlap protection (`intersection / min(dur_a, dur_b) <= 0.30`)
//!    with non-core context trimming (`try_trim_non_core_overlap`)
//!
//! Designed to remain strictly isolated and additive until approved for
//! feature-flagged production integration (`CLIPFORGE_FLAG_AI_DIRECTOR_V2`).

use serde::{Deserialize, Serialize};

/// Configuration for Phase 2A event-based audio selection.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventSelectorConfig {
    pub min_duration_s: f64,
    pub max_duration_s: f64,
    pub pre_context_s: f64,
    pub post_context_s: f64,
    pub spike_threshold: f32,
    pub core_expand_fraction: f32,
    pub core_max_half_span_s: usize,
    pub core_overlap_threshold: f64,
    pub core_proximity_s: f64,
    /// Strict footage overlap guard: `intersection / min(dur_a, dur_b) <= max_output_overlap_ratio`.
    pub max_output_overlap_ratio: f64,
    /// Minimum composite relative-percentile score (not an absolute quality guarantee; LLM remains final quality gate).
    pub quality_threshold: f32,
    pub max_initial_cores: usize,
    /// Enable non-core context rebalancing across adjacent distinct events.
    pub enable_neighbor_rebalancing: bool,
    /// Preserve the local event-core peak spike when computing `energy_spike`.
    pub use_core_peak_spike_override: bool,
}

impl Default for EventSelectorConfig {
    fn default() -> Self {
        Self::for_preset(90.0, 180.0)
    }
}

impl EventSelectorConfig {
    /// Build configuration for a given duration preset while preserving strict guards.
    pub fn for_preset(min_duration_s: f64, max_duration_s: f64) -> Self {
        let min_d = min_duration_s.max(5.0);
        let max_d = max_duration_s.max(min_d);
        let half_span = ((max_d * 0.4).floor() as usize).clamp(4, 15);
        Self {
            min_duration_s: min_d,
            max_duration_s: max_d,
            pre_context_s: 12.0,
            post_context_s: 12.0,
            spike_threshold: 0.12,
            core_expand_fraction: 0.08,
            core_max_half_span_s: half_span,
            core_overlap_threshold: 0.35,
            core_proximity_s: 6.0,
            max_output_overlap_ratio: 0.30,
            quality_threshold: 0.32,
            max_initial_cores: 160,
            enable_neighbor_rebalancing: true,
            use_core_peak_spike_override: false,
        }
    }
}

/// Automatically detected core bounds of an audio event.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventCore {
    pub id: String,
    pub peak_s: f64,
    pub core_start_s: f64,
    pub core_end_s: f64,
    pub peak_spike: f32,
}

/// Scored candidate with both independent event core and constructed output clip bounds.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventCandidate {
    pub core: EventCore,
    pub start_s: f64,
    pub end_s: f64,
    pub audio_energy: f32,
    pub energy_spike: f32,
    pub score: f32,
    pub trimmed_for_overlap: bool,
}

/// Explicit rejection reason for Phase 2A candidate decision tracing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RejectionReason {
    SameEventCore,
    EventCoreExceedsMaxDuration,
    SourceBoundaryInsufficient,
    BelowQualityThreshold,
    OutputOverlapGuard,
    TargetCeilingReached,
}

/// Rejected candidate record with blocker and overlap telemetry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RejectedCandidate {
    pub candidate_id: String,
    pub peak_s: f64,
    pub core_start_s: f64,
    pub core_end_s: f64,
    pub reason: RejectionReason,
    pub blocker_id: Option<String>,
    pub overlap_ratio: Option<f64>,
}

/// Summary overlap and coverage metrics for selected clips.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SelectionMetrics {
    pub selected_count: usize,
    pub duplicate_event_count: usize,
    pub pairs_over_30pct: usize,
    pub clips_in_overlap_over_30pct: usize,
    pub max_pairwise_overlap_ratio: f64,
    pub total_clip_duration_s: f64,
    pub unique_footage_covered_s: f64,
    pub repeated_footage_ratio: f64,
}

/// Complete output of isolated Phase 2A selection.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventSelectionOutcome {
    pub initial_peak_count: usize,
    pub core_candidates: Vec<EventCandidate>,
    pub selected: Vec<EventCandidate>,
    pub rejected: Vec<RejectedCandidate>,
    pub metrics: SelectionMetrics,
}

/// Strict footage overlap ratio: `intersection_length / min(duration_a, duration_b)`.
pub fn overlap_ratio(start_a: f64, end_a: f64, start_b: f64, end_b: f64) -> f64 {
    let inter = (end_a.min(end_b) - start_a.max(start_b)).max(0.0);
    let min_dur = (end_a - start_a).min(end_b - start_b);
    if min_dur > 0.0 {
        inter / min_dur
    } else {
        0.0
    }
}

fn percentile_ranks(values: &[f32]) -> Vec<f32> {
    let n = values.len();
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![0.5];
    }
    let mut indexed: Vec<(usize, f32)> = values.iter().copied().enumerate().collect();
    indexed.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut ranks = vec![0.0f32; n];
    let mut i = 0;
    while i < n {
        let mut j = i;
        while j + 1 < n && (indexed[j + 1].1 - indexed[i].1).abs() <= f32::EPSILON {
            j += 1;
        }
        let avg = ((i + j) as f32 / 2.0) / (n - 1) as f32;
        for k in i..=j {
            ranks[indexed[k].0] = avg;
        }
        i = j + 1;
    }
    ranks
}

/// Stage 1 & 2: Identify audio RMS event cores and deduplicate by event core (`<= 0.35`).
pub fn identify_audio_event_cores(
    rms_profile: &[f32],
    duration_s: f64,
    cfg: &EventSelectorConfig,
) -> (usize, Vec<EventCore>, Vec<RejectedCandidate>) {
    if rms_profile.len() < 3 || duration_s <= 0.0 {
        return (0, Vec::new(), Vec::new());
    }
    let max_rms = rms_profile.iter().copied().fold(0.0001f32, f32::max);
    let mut peaks: Vec<(usize, f32)> = Vec::new();
    for i in 1..rms_profile.len().saturating_sub(1) {
        let v = rms_profile[i];
        if v >= rms_profile[i - 1] && v >= rms_profile[i + 1] {
            let lo = i.saturating_sub(20);
            let hi = (i + 20).min(rms_profile.len());
            let avg = rms_profile[lo..hi].iter().sum::<f32>() / (hi - lo) as f32;
            let spike = ((v - avg) / max_rms).max(0.0);
            if spike > cfg.spike_threshold {
                peaks.push((i, spike));
            }
        }
    }
    let initial_peak_count = peaks.len();
    peaks.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    let mut cores: Vec<EventCore> = Vec::new();
    let mut rejected: Vec<RejectedCandidate> = Vec::new();

    for (i, spike) in peaks {
        let lo = i.saturating_sub(20);
        let hi = (i + 20).min(rms_profile.len());
        let local_avg = rms_profile[lo..hi].iter().sum::<f32>() / (hi - lo) as f32;
        let thr = local_avg + cfg.core_expand_fraction * max_rms;

        let mut cs = i;
        while cs > 0 && (i - cs) < cfg.core_max_half_span_s && rms_profile[cs - 1] >= thr {
            cs -= 1;
        }
        let mut ce = i;
        while ce + 1 < rms_profile.len()
            && (ce - i) < cfg.core_max_half_span_s
            && rms_profile[ce + 1] >= thr
        {
            ce += 1;
        }

        let core_start_s = (cs as f64).max(0.0);
        let core_end_s = ((ce + 1) as f64).min(duration_s);
        let peak_s = i as f64;
        let cid = format!("ev_{i}");

        if let Some((blk, ov)) = cores.iter().find_map(|p| {
            let ov = overlap_ratio(p.core_start_s, p.core_end_s, core_start_s, core_end_s);
            if ov > cfg.core_overlap_threshold || (p.peak_s - peak_s).abs() < cfg.core_proximity_s
            {
                Some((p, ov))
            } else {
                None
            }
        }) {
            rejected.push(RejectedCandidate {
                candidate_id: cid,
                peak_s,
                core_start_s,
                core_end_s,
                reason: RejectionReason::SameEventCore,
                blocker_id: Some(blk.id.clone()),
                overlap_ratio: Some(ov),
            });
            continue;
        }

        cores.push(EventCore {
            id: cid,
            peak_s,
            core_start_s,
            core_end_s,
            peak_spike: spike,
        });
        if cores.len() >= cfg.max_initial_cores {
            break;
        }
    }

    (initial_peak_count, cores, rejected)
}

/// Stage 3: Construct output clip window around `EventCore` without clipping the core.
pub fn construct_output_window(
    core: &EventCore,
    duration_s: f64,
    cfg: &EventSelectorConfig,
) -> Option<(f64, f64)> {
    if duration_s < cfg.min_duration_s {
        return None;
    }
    let mut start = (core.core_start_s - cfg.pre_context_s).max(0.0);
    let mut end = (core.core_end_s + cfg.post_context_s).min(duration_s);

    if end - start < cfg.min_duration_s {
        let need = cfg.min_duration_s - (end - start);
        start = (start - need * 0.45).max(0.0);
        end = (end + need * 0.55).min(duration_s);
        if end - start < cfg.min_duration_s {
            if start <= 0.0 {
                end = cfg.min_duration_s.min(duration_s);
            } else {
                start = (end - cfg.min_duration_s).max(0.0);
            }
        }
    }

    if end - start > cfg.max_duration_s {
        let core_len = core.core_end_s - core.core_start_s;
        if core_len > cfg.max_duration_s + 1e-6 {
            // Never truncate an event core and never silently alter the user's preset.
            return None;
        }
        let mid = (core.core_start_s + core.core_end_s) * 0.5;
        start = (mid - cfg.max_duration_s * 0.5).max(0.0);
        end = (start + cfg.max_duration_s).min(duration_s);
        if start > core.core_start_s {
            start = core.core_start_s;
            end = (start + cfg.max_duration_s).min(duration_s);
        } else if end < core.core_end_s {
            end = core.core_end_s;
            start = (end - cfg.max_duration_s).max(0.0);
        }
    }

    if end - start + 1e-6 < cfg.min_duration_s {
        return None;
    }
    Some((start, end))
}

/// Adaptively trim non-core context of a distinct event's output window to satisfy
/// `overlap_ratio <= cfg.max_output_overlap_ratio` while keeping the entire `EventCore`
/// and `duration >= cfg.min_duration_s`.
pub fn try_trim_non_core_overlap(
    cand_win: (f64, f64),
    core: &EventCore,
    existing: &[(f64, f64)],
    duration_s: f64,
    cfg: &EventSelectorConfig,
) -> Option<(f64, f64)> {
    let fits_all = |s: f64, e: f64| -> bool {
        e - s + 1e-6 >= cfg.min_duration_s
            && s <= core.core_start_s + 1e-6
            && e >= core.core_end_s - 1e-6
            && existing
                .iter()
                .all(|&(es, ee)| overlap_ratio(es, ee, s, e) <= cfg.max_output_overlap_ratio)
    };

    if fits_all(cand_win.0, cand_win.1) {
        return Some(cand_win);
    }

    let mut cur_s = cand_win.0;
    let mut cur_e = cand_win.1;

    // Try shifting/trimming non-core edges away from the strongest overlapping window.
    for &(es, ee) in existing {
        if overlap_ratio(es, ee, cur_s, cur_e) <= cfg.max_output_overlap_ratio {
            continue;
        }
        let max_inter = (cfg.max_output_overlap_ratio * cfg.min_duration_s.min(ee - es) - 1e-4).max(0.0);
        if core.core_start_s >= ee - max_inter {
            // Candidate core lies to the right of existing clip -> trim/shift left edge right.
            let new_s = (ee - max_inter).min(core.core_start_s).max(0.0);
            let new_e = (new_s + (cur_e - cur_s).max(cfg.min_duration_s)).min(duration_s);
            if new_e - new_s >= cfg.min_duration_s && new_e >= core.core_end_s {
                cur_s = new_s;
                cur_e = new_e;
            }
        } else if core.core_end_s <= es + max_inter {
            // Candidate core lies to the left -> trim/shift right edge left.
            let new_e = (es + max_inter).max(core.core_end_s).min(duration_s);
            let new_s = (new_e - (cur_e - cur_s).max(cfg.min_duration_s)).max(0.0);
            if new_e - new_s >= cfg.min_duration_s && new_s <= core.core_start_s {
                cur_s = new_s;
                cur_e = new_e;
            }
        }
    }

    if fits_all(cur_s, cur_e) {
        Some((cur_s, cur_e))
    } else {
        None
    }
}

/// Compute overlap & coverage diagnostics for any selected clip list.
pub fn compute_selection_metrics(
    selected: &[EventCandidate],
    cfg: &EventSelectorConfig,
) -> SelectionMetrics {
    let mut m = SelectionMetrics {
        selected_count: selected.len(),
        ..Default::default()
    };
    if selected.is_empty() {
        return m;
    }

    let mut involved_gt30 = vec![false; selected.len()];
    for i in 0..selected.len() {
        if (i + 1..selected.len()).any(|j| {
            overlap_ratio(
                selected[i].core.core_start_s,
                selected[i].core.core_end_s,
                selected[j].core.core_start_s,
                selected[j].core.core_end_s,
            ) > cfg.core_overlap_threshold
        }) {
            m.duplicate_event_count += 1;
        }
        for j in (i + 1)..selected.len() {
            let r = overlap_ratio(
                selected[i].start_s,
                selected[i].end_s,
                selected[j].start_s,
                selected[j].end_s,
            );
            if r > m.max_pairwise_overlap_ratio {
                m.max_pairwise_overlap_ratio = r;
            }
            if r > cfg.max_output_overlap_ratio {
                m.pairs_over_30pct += 1;
                involved_gt30[i] = true;
                involved_gt30[j] = true;
            }
        }
    }
    m.clips_in_overlap_over_30pct = involved_gt30.into_iter().filter(|&x| x).count();

    let mut intervals: Vec<(f64, f64)> = selected.iter().map(|c| (c.start_s, c.end_s)).collect();
    intervals.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut merged: Vec<(f64, f64)> = Vec::new();
    for (s, e) in intervals {
        if let Some(last) = merged.last_mut() {
            if s <= last.1 {
                last.1 = last.1.max(e);
                continue;
            }
        }
        merged.push((s, e));
    }
    m.total_clip_duration_s = selected.iter().map(|c| c.end_s - c.start_s).sum();
    m.unique_footage_covered_s = merged.iter().map(|(s, e)| e - s).sum();
    if m.total_clip_duration_s > 0.0 {
        m.repeated_footage_ratio =
            (m.total_clip_duration_s - m.unique_footage_covered_s) / m.total_clip_duration_s;
    }
    m
}

/// End-to-end Phase 2A isolated selector.
pub fn select_event_clips(
    rms_profile: &[f32],
    duration_s: f64,
    target_ceiling: usize,
    cfg: &EventSelectorConfig,
) -> EventSelectionOutcome {
    let (initial_peak_count, cores, mut rejected) =
        identify_audio_event_cores(rms_profile, duration_s, cfg);
    let max_rms = rms_profile.iter().copied().fold(0.0001f32, f32::max);

    let mut core_candidates: Vec<EventCandidate> = Vec::new();
    for core in cores {
        let Some((s, e)) = construct_output_window(&core, duration_s, cfg) else {
            let core_len = core.core_end_s - core.core_start_s;
            let reason = if core_len > cfg.max_duration_s + 1e-6 {
                RejectionReason::EventCoreExceedsMaxDuration
            } else {
                RejectionReason::SourceBoundaryInsufficient
            };
            rejected.push(RejectedCandidate {
                candidate_id: core.id,
                peak_s: core.peak_s,
                core_start_s: core.core_start_s,
                core_end_s: core.core_end_s,
                reason,
                blocker_id: None,
                overlap_ratio: None,
            });
            continue;
        };

        let i0 = (s as usize).min(rms_profile.len().saturating_sub(1));
        let i1 = (e as usize).min(rms_profile.len()).max(i0 + 1);
        let ae = (rms_profile[i0..i1].iter().sum::<f32>() / (i1 - i0) as f32) / max_rms;

        let l0 = ((s - 30.0).max(0.0) as usize).min(rms_profile.len().saturating_sub(1));
        let l1 = ((e + 30.0) as usize).min(rms_profile.len()).max(l0 + 1);
        let lavg = rms_profile[l0..l1].iter().sum::<f32>() / (l1 - l0) as f32;
        let window_es = ((ae - lavg / max_rms) * 2.0).clamp(0.0, 1.0);
        // Preserve the local event-core peak spike so brief high-intensity events
        // are not diluted by surrounding activity inside the wider context window.
        let es = if cfg.use_core_peak_spike_override {
            core.peak_spike.max(window_es).clamp(0.0, 1.0)
        } else {
            window_es
        };

        core_candidates.push(EventCandidate {
            core,
            start_s: s,
            end_s: e,
            audio_energy: ae,
            energy_spike: es,
            score: 0.0,
            trimmed_for_overlap: false,
        });
    }

    if !core_candidates.is_empty() {
        let aes: Vec<f32> = core_candidates.iter().map(|c| c.audio_energy).collect();
        let ess: Vec<f32> = core_candidates.iter().map(|c| c.energy_spike).collect();
        let pr_ae = percentile_ranks(&aes);
        let pr_es = percentile_ranks(&ess);
        for (idx, c) in core_candidates.iter_mut().enumerate() {
            let base = (0.20 * pr_ae[idx] + 0.25 * pr_es[idx]) / 0.45;
            let boost = 0.12 * pr_es[idx] * c.energy_spike.clamp(0.0, 1.0);
            c.score = (base + boost).clamp(0.0, 1.0);
        }
    }

    // Rank descending by score, tie-break by earlier peak timestamp.
    let mut ranked = core_candidates.clone();
    ranked.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| a.core.peak_s.total_cmp(&b.core.peak_s))
    });

    let mut selected: Vec<EventCandidate> = Vec::new();
    for mut cand in ranked {
        if cand.score < cfg.quality_threshold {
            rejected.push(RejectedCandidate {
                candidate_id: cand.core.id,
                peak_s: cand.core.peak_s,
                core_start_s: cand.core.core_start_s,
                core_end_s: cand.core.core_end_s,
                reason: RejectionReason::BelowQualityThreshold,
                blocker_id: None,
                overlap_ratio: None,
            });
            continue;
        }
        if selected.len() >= target_ceiling {
            rejected.push(RejectedCandidate {
                candidate_id: cand.core.id,
                peak_s: cand.core.peak_s,
                core_start_s: cand.core.core_start_s,
                core_end_s: cand.core.core_end_s,
                reason: RejectionReason::TargetCeilingReached,
                blocker_id: None,
                overlap_ratio: None,
            });
            continue;
        }

        if let Some((blk, ov)) = selected.iter().find_map(|p| {
            let ov = overlap_ratio(
                p.core.core_start_s,
                p.core.core_end_s,
                cand.core.core_start_s,
                cand.core.core_end_s,
            );
            (ov > cfg.core_overlap_threshold).then_some((p, ov))
        }) {
            rejected.push(RejectedCandidate {
                candidate_id: cand.core.id,
                peak_s: cand.core.peak_s,
                core_start_s: cand.core.core_start_s,
                core_end_s: cand.core.core_end_s,
                reason: RejectionReason::SameEventCore,
                blocker_id: Some(blk.core.id.clone()),
                overlap_ratio: Some(ov),
            });
            continue;
        }

        let existing_wins: Vec<(f64, f64)> = selected.iter().map(|s| (s.start_s, s.end_s)).collect();
        if let Some((ts, te)) = try_trim_non_core_overlap(
            (cand.start_s, cand.end_s),
            &cand.core,
            &existing_wins,
            duration_s,
            cfg,
        ) {
            cand.trimmed_for_overlap =
                (ts - cand.start_s).abs() > 1e-3 || (te - cand.end_s).abs() > 1e-3;
            cand.start_s = ts;
            cand.end_s = te;
            selected.push(cand);
        } else {
            if cfg.enable_neighbor_rebalancing {
                // Try rebalancing non-core context of overlapping neighbor(s) while preserving their EventCore and >= min_duration.
                let mut trial_selected = selected.clone();
                for idx in 0..trial_selected.len() {
                    if overlap_ratio(
                        trial_selected[idx].start_s,
                        trial_selected[idx].end_s,
                        cand.start_s,
                        cand.end_s,
                    ) <= cfg.max_output_overlap_ratio + 1e-6
                    {
                        continue;
                    }
                    let nb_dur = (trial_selected[idx].end_s - trial_selected[idx].start_s)
                        .max(cfg.min_duration_s);
                    let max_inter =
                        (cfg.max_output_overlap_ratio * cfg.min_duration_s.min(nb_dur) - 1e-4)
                            .max(0.0);
                    let (new_ns, new_ne) =
                        if trial_selected[idx].core.core_start_s >= cand.core.core_end_s {
                            let desired_s = (cand.end_s - max_inter)
                                .min(trial_selected[idx].core.core_start_s);
                            let ns = desired_s.max(0.0);
                            let ne = (ns + nb_dur).min(duration_s);
                            (ns, ne)
                        } else if trial_selected[idx].core.core_end_s <= cand.core.core_start_s {
                            let desired_e = (cand.start_s + max_inter)
                                .max(trial_selected[idx].core.core_end_s);
                            let ne = desired_e.min(duration_s);
                            let ns = (ne - nb_dur).max(0.0);
                            (ns, ne)
                        } else {
                            continue;
                        };
                    if new_ne - new_ns + 1e-6 >= cfg.min_duration_s
                        && new_ns <= trial_selected[idx].core.core_start_s + 1e-6
                        && new_ne >= trial_selected[idx].core.core_end_s - 1e-6
                    {
                        let other_wins: Vec<(f64, f64)> = trial_selected
                            .iter()
                            .enumerate()
                            .filter(|&(j, _)| j != idx)
                            .map(|(_, s)| (s.start_s, s.end_s))
                            .collect();
                        if other_wins.iter().all(|&(os, oe)| {
                            overlap_ratio(os, oe, new_ns, new_ne) <= cfg.max_output_overlap_ratio
                        }) {
                            trial_selected[idx].start_s = new_ns;
                            trial_selected[idx].end_s = new_ne;
                            trial_selected[idx].trimmed_for_overlap = true;
                        }
                    }
                }
                let updated_wins: Vec<(f64, f64)> =
                    trial_selected.iter().map(|s| (s.start_s, s.end_s)).collect();
                if let Some((ts, te)) = try_trim_non_core_overlap(
                    (cand.start_s, cand.end_s),
                    &cand.core,
                    &updated_wins,
                    duration_s,
                    cfg,
                ) {
                    cand.trimmed_for_overlap = true;
                    cand.start_s = ts;
                    cand.end_s = te;
                    selected = trial_selected;
                    selected.push(cand);
                    continue;
                }
            }
            let (blk_id, max_ov) = selected
                .iter()
                .map(|p| {
                    (
                        p.core.id.clone(),
                        overlap_ratio(p.start_s, p.end_s, cand.start_s, cand.end_s),
                    )
                })
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .unwrap_or_default();
            rejected.push(RejectedCandidate {
                candidate_id: cand.core.id,
                peak_s: cand.core.peak_s,
                core_start_s: cand.core.core_start_s,
                core_end_s: cand.core.core_end_s,
                reason: RejectionReason::OutputOverlapGuard,
                blocker_id: Some(blk_id),
                overlap_ratio: Some(max_ov),
            });
        }
    }

    selected.sort_by(|a, b| a.start_s.total_cmp(&b.start_s));
    let metrics = compute_selection_metrics(&selected, cfg);

    EventSelectionOutcome {
        initial_peak_count,
        core_candidates,
        selected,
        rejected,
        metrics,
    }
}

/// Phase 2A.2 additive candidate preserving event core and original event-level spike.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct V2Candidate {
    pub core: EventCore,
    pub start_s: f64,
    pub end_s: f64,
    pub audio_energy: f32,
    pub energy_spike: f32,
    pub speech_density: f32,
    pub text_hook: Option<f32>,
    pub raw_score: f32,
    pub final_score: f32,
    pub text: String,
    pub trimmed_for_overlap: bool,
}

/// Output of Phase 2A.2 additive V2-specific selection.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct V2SelectionResult {
    pub selected: Vec<V2Candidate>,
    pub rejected: Vec<RejectedCandidate>,
    pub metrics: SelectionMetrics,
}

fn word_jaccard(a: &str, b: &str) -> f64 {
    let set_a: std::collections::HashSet<String> = a
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_ascii_lowercase())
        .filter(|w| !w.is_empty())
        .collect();
    let set_b: std::collections::HashSet<String> = b
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_ascii_lowercase())
        .filter(|w| !w.is_empty())
        .collect();
    if set_a.is_empty() || set_b.is_empty() {
        return 0.0;
    }
    let inter = set_a.intersection(&set_b).count() as f64;
    let union = set_a.union(&set_b).count() as f64;
    if union > 0.0 { inter / union } else { 0.0 }
}

/// Method A (Phase 2A.2): V2 Candidate Builder.
/// Preserves event cores and event-level spikes without recalculating short spikes over full windows.
pub fn build_v2_candidates(
    rms_profile: &[f32],
    duration_s: f64,
    cfg: &EventSelectorConfig,
) -> (Vec<V2Candidate>, Vec<RejectedCandidate>) {
    let (_peaks, cores, mut rejected) = identify_audio_event_cores(rms_profile, duration_s, cfg);
    let max_rms = rms_profile.iter().copied().fold(0.0001f32, f32::max);

    let mut out: Vec<V2Candidate> = Vec::new();
    for core in cores {
        if core.core_end_s - core.core_start_s > cfg.max_duration_s + 1e-6 {
            rejected.push(RejectedCandidate {
                candidate_id: core.id.clone(),
                peak_s: core.peak_s,
                core_start_s: core.core_start_s,
                core_end_s: core.core_end_s,
                reason: RejectionReason::EventCoreExceedsMaxDuration,
                blocker_id: None,
                overlap_ratio: None,
            });
            continue;
        }
        let Some((ws, we)) = construct_output_window(&core, duration_s, cfg) else {
            rejected.push(RejectedCandidate {
                candidate_id: core.id.clone(),
                peak_s: core.peak_s,
                core_start_s: core.core_start_s,
                core_end_s: core.core_end_s,
                reason: RejectionReason::SourceBoundaryInsufficient,
                blocker_id: None,
                overlap_ratio: None,
            });
            continue;
        };

        // Measure audio_energy around the event core (not diluted by full 90s context)
        let cs_idx = (core.core_start_s as usize).min(rms_profile.len().saturating_sub(1));
        let ce_idx = (core.core_end_s.ceil() as usize).min(rms_profile.len()).max(cs_idx + 1);
        let core_ae = (rms_profile[cs_idx..ce_idx].iter().sum::<f32>()
            / (ce_idx - cs_idx) as f32
            / max_rms)
            .clamp(0.0, 1.0);

        let local_lo = cs_idx.saturating_sub(20);
        let local_hi = (ce_idx + 20).min(rms_profile.len()).max(local_lo + 1);
        let local_avg = rms_profile[local_lo..local_hi].iter().sum::<f32>()
            / (local_hi - local_lo) as f32;
        let core_local_spike = ((core_ae - (local_avg / max_rms)).max(0.0) * 2.0).clamp(0.0, 1.0);
        let energy_spike = if cfg.use_core_peak_spike_override {
            core.peak_spike.max(core_local_spike).clamp(0.0, 1.0)
        } else {
            core_local_spike
        };

        let raw_score = (0.55 * core_ae + 0.45 * energy_spike).clamp(0.0, 1.0);
        out.push(V2Candidate {
            core,
            start_s: ws,
            end_s: we,
            audio_energy: core_ae,
            energy_spike,
            speech_density: 0.0,
            text_hook: None,
            raw_score,
            final_score: raw_score,
            text: String::new(),
            trimmed_for_overlap: false,
        });
    }

    // Deterministic ordering by (raw_score desc, start_s asc, core.id asc)
    out.sort_by(|a, b| {
        b.raw_score
            .total_cmp(&a.raw_score)
            .then_with(|| a.start_s.total_cmp(&b.start_s))
            .then_with(|| a.core.id.cmp(&b.core.id))
    });
    out.truncate(cfg.max_initial_cores);
    (out, rejected)
}

impl V2Candidate {
    /// Normalized event-core signal strength combining relative local spike contrast
    /// and core audio energy in `[0.0, 1.0]` (never raw RMS alone).
    pub fn normalized_signal_strength(&self) -> f32 {
        (0.60 * self.core.peak_spike.clamp(0.0, 1.0) + 0.40 * self.audio_energy.clamp(0.0, 1.0))
            .clamp(0.0, 1.0)
    }
}

/// Method B (Phase 2A.2): V2-Specific Final Selection.
/// Enforces overlap_ratio <= cfg.max_output_overlap_ratio (0.30), Jaccard <= max_jaccard,
/// core containment, preset duration bounds, and quality_threshold without V1 far_from_picked.
pub fn select_v2_final_clips(
    mut candidates: Vec<V2Candidate>,
    duration_s: f64,
    max_count: usize,
    cfg: &EventSelectorConfig,
    max_jaccard: f64,
) -> V2SelectionResult {
    // Compute raw composite score combining preserved event spike/energy with LLM text_hook (when present)
    for c in &mut candidates {
        c.final_score = if let Some(th) = c.text_hook {
            (0.40 * c.audio_energy + 0.35 * c.energy_spike + 0.25 * th).clamp(0.0, 1.0)
        } else {
            c.raw_score
        };
    }
    // Phase 2 tie-break: (1) primary/LLM score, (2) normalized event-core signal strength, (3) timestamp fallback.
    candidates.sort_by(|a, b| {
        b.final_score
            .total_cmp(&a.final_score)
            .then_with(|| {
                b.normalized_signal_strength()
                    .total_cmp(&a.normalized_signal_strength())
            })
            .then_with(|| a.start_s.total_cmp(&b.start_s))
            .then_with(|| a.core.id.cmp(&b.core.id))
    });

    let mut selected: Vec<V2Candidate> = Vec::new();
    let mut rejected: Vec<RejectedCandidate> = Vec::new();

    for mut cand in candidates {
        let dur = cand.end_s - cand.start_s;
        if cand.start_s > cand.core.core_start_s + 1e-6 || cand.end_s + 1e-6 < cand.core.core_end_s {
            rejected.push(RejectedCandidate {
                candidate_id: cand.core.id,
                peak_s: cand.core.peak_s,
                core_start_s: cand.core.core_start_s,
                core_end_s: cand.core.core_end_s,
                reason: RejectionReason::EventCoreExceedsMaxDuration,
                blocker_id: None,
                overlap_ratio: None,
            });
            continue;
        }
        if dur < cfg.min_duration_s - 1e-6 || dur > cfg.max_duration_s + 1e-6 {
            rejected.push(RejectedCandidate {
                candidate_id: cand.core.id,
                peak_s: cand.core.peak_s,
                core_start_s: cand.core.core_start_s,
                core_end_s: cand.core.core_end_s,
                reason: RejectionReason::SourceBoundaryInsufficient,
                blocker_id: None,
                overlap_ratio: None,
            });
            continue;
        }
        if cand.final_score < cfg.quality_threshold {
            rejected.push(RejectedCandidate {
                candidate_id: cand.core.id,
                peak_s: cand.core.peak_s,
                core_start_s: cand.core.core_start_s,
                core_end_s: cand.core.core_end_s,
                reason: RejectionReason::BelowQualityThreshold,
                blocker_id: None,
                overlap_ratio: None,
            });
            continue;
        }
        if selected.len() >= max_count {
            rejected.push(RejectedCandidate {
                candidate_id: cand.core.id,
                peak_s: cand.core.peak_s,
                core_start_s: cand.core.core_start_s,
                core_end_s: cand.core.core_end_s,
                reason: RejectionReason::TargetCeilingReached,
                blocker_id: None,
                overlap_ratio: None,
            });
            continue;
        }
        // Core-level duplicate guard
        if let Some(blk) = selected.iter().find(|p| {
            overlap_ratio(p.core.core_start_s, p.core.core_end_s, cand.core.core_start_s, cand.core.core_end_s)
                > cfg.core_overlap_threshold
                || (p.core.peak_s - cand.core.peak_s).abs() < cfg.core_proximity_s
        }) {
            let ov = overlap_ratio(blk.core.core_start_s, blk.core.core_end_s, cand.core.core_start_s, cand.core.core_end_s);
            rejected.push(RejectedCandidate {
                candidate_id: cand.core.id,
                peak_s: cand.core.peak_s,
                core_start_s: cand.core.core_start_s,
                core_end_s: cand.core.core_end_s,
                reason: RejectionReason::SameEventCore,
                blocker_id: Some(blk.core.id.clone()),
                overlap_ratio: Some(ov),
            });
            continue;
        }
        // V1-compatible text Jaccard duplicate protection
        if !cand.text.trim().is_empty()
            && selected.iter().any(|p| !p.text.trim().is_empty() && word_jaccard(&cand.text, &p.text) > max_jaccard)
        {
            rejected.push(RejectedCandidate {
                candidate_id: cand.core.id,
                peak_s: cand.core.peak_s,
                core_start_s: cand.core.core_start_s,
                core_end_s: cand.core.core_end_s,
                reason: RejectionReason::SameEventCore,
                blocker_id: None,
                overlap_ratio: None,
            });
            continue;
        }
        // Output overlap guard <= cfg.max_output_overlap_ratio (0.30) with non-core trimming fallback
        let fits_direct = selected.iter().all(|p| {
            overlap_ratio(p.start_s, p.end_s, cand.start_s, cand.end_s)
                <= cfg.max_output_overlap_ratio + 1e-9
        });
        if fits_direct {
            selected.push(cand);
            continue;
        }
        let existing_wins: Vec<(f64, f64)> = selected.iter().map(|p| (p.start_s, p.end_s)).collect();
        if let Some((ns, ne)) = try_trim_non_core_overlap(
            (cand.start_s, cand.end_s),
            &cand.core,
            &existing_wins,
            duration_s,
            cfg,
        ) {
            cand.start_s = ns;
            cand.end_s = ne;
            cand.trimmed_for_overlap = true;
            selected.push(cand);
        } else {
            let (blk_id, max_ov) = selected
                .iter()
                .map(|p| (p.core.id.clone(), overlap_ratio(p.start_s, p.end_s, cand.start_s, cand.end_s)))
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .unwrap_or_default();
            rejected.push(RejectedCandidate {
                candidate_id: cand.core.id,
                peak_s: cand.core.peak_s,
                core_start_s: cand.core.core_start_s,
                core_end_s: cand.core.core_end_s,
                reason: RejectionReason::OutputOverlapGuard,
                blocker_id: Some(blk_id),
                overlap_ratio: Some(max_ov),
            });
        }
    }

    let as_ec: Vec<EventCandidate> = selected
        .iter()
        .map(|p| EventCandidate {
            core: p.core.clone(),
            start_s: p.start_s,
            end_s: p.end_s,
            audio_energy: p.audio_energy,
            energy_spike: p.energy_spike,
            score: p.final_score,
            trimmed_for_overlap: p.trimmed_for_overlap,
        })
        .collect();
    let metrics = compute_selection_metrics(&as_ec, cfg);
    V2SelectionResult {
        selected,
        rejected,
        metrics,
    }
}

/// Post-finishing overlap & invariant guard after `apply_finishing_margins`.
/// Ensures DB-stored V2 clips never exceed `max_overlap` (0.30), never cut the event core,
/// and stay within `[min_dur, max_dur]`.
#[allow(clippy::too_many_arguments)]
pub fn enforce_post_finishing_overlap_guard(
    finished_start: f64,
    finished_end: f64,
    pre_margin_start: f64,
    pre_margin_end: f64,
    core_start_s: f64,
    core_end_s: f64,
    min_dur: f64,
    max_dur: f64,
    accepted: &[(f64, f64)],
    max_overlap: f64,
) -> Option<(f64, f64)> {
    let valid_candidate = |s: f64, e: f64| -> bool {
        let dur = e - s;
        s <= core_start_s + 1e-6
            && e + 1e-6 >= core_end_s
            && dur >= min_dur - 1e-6
            && dur <= max_dur + 1e-6
            && accepted
                .iter()
                .all(|&(as_, ae_)| overlap_ratio(as_, ae_, s, e) <= max_overlap + 1e-9)
    };

    if valid_candidate(finished_start, finished_end) {
        Some((finished_start, finished_end))
    } else if valid_candidate(pre_margin_start, pre_margin_end) {
        Some((pre_margin_start, pre_margin_end))
    } else {
        None
    }
}

/// Output tier for V2 clips: non-gameplay filter + count cap (not an absolute quality claim).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipTier {
    Recommended,
    Reserve,
}

impl ClipTier {
    pub fn as_str(&self) -> &'static str {
        match self {
            ClipTier::Recommended => "recommended",
            ClipTier::Reserve => "reserve",
        }
    }
}

/// Result of transcript-based non-gameplay / sponsor / promo detection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromoCheckResult {
    pub promo_score: u32,
    pub suspected_non_gameplay: bool,
    pub matched_phrases: Vec<String>,
}

/// General Indonesian sponsor/promo/CTA detector (English-only streams are not covered).
/// Single mild creator-chat words ("subscribe", "follow ...") score 1 (< 2) and do not flag.
pub fn detect_suspected_non_gameplay(text: &str) -> PromoCheckResult {
    const STRONG_COMMERCIAL: &[&str] = &[
        "top up",
        "topup",
        "top-up",
        "kode promo",
        "diskon",
        "voucher",
        "cashback",
        "gratis ongkir",
        "link di deskripsi",
        "link ada di deskripsi",
        "cek deskripsi",
        "di deskripsi",
        "download sekarang",
        "download gratis",
        "install sekarang",
        "daftar sekarang",
        "beli sekarang",
        "order sekarang",
        "promo",
        "endorse",
        "sponsor",
        "paid promote",
        "giveaway",
        "diamond murah",
        "uc murah",
        "klik link",
    ];
    const MILD_CTA_OUTRO: &[&str] = &[
        "subscribe",
        "like dan share",
        "jangan lupa like",
        "lonceng notifikasi",
        "follow instagram",
        "follow tiktok",
        "terima kasih sudah menonton",
        "sampai jumpa",
    ];

    let normalized = text
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");

    let mut matched = Vec::new();
    let mut score = 0u32;
    for &p in STRONG_COMMERCIAL {
        if normalized.contains(p) {
            matched.push(p.to_string());
            score += 2;
        }
    }
    for &p in MILD_CTA_OUTRO {
        if normalized.contains(p) {
            matched.push(p.to_string());
            score += 1;
        }
    }

    PromoCheckResult {
        promo_score: score,
        suspected_non_gameplay: score >= 2,
        matched_phrases: matched,
    }
}

/// Tier assignment for a single V2 clip index in score-sorted order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TieredV2Clip {
    pub clip_index: usize,
    pub tier: ClipTier,
    pub promo: PromoCheckResult,
}

/// Partition V2 clips into `Recommended` (unflagged, up to `recommended_cap`) and
/// `Reserve` (all `suspected_non_gameplay` clips plus excess unflagged clips beyond cap).
/// Returns entries ordered `Recommended` first, then `Reserve`.
pub fn assign_v2_tiers(texts: &[&str], recommended_cap: usize) -> Vec<TieredV2Clip> {
    let mut recommended = Vec::new();
    let mut reserve = Vec::new();

    for (idx, &txt) in texts.iter().enumerate() {
        let promo = detect_suspected_non_gameplay(txt);
        if !promo.suspected_non_gameplay && recommended.len() < recommended_cap {
            recommended.push(TieredV2Clip {
                clip_index: idx,
                tier: ClipTier::Recommended,
                promo,
            });
        } else {
            reserve.push(TieredV2Clip {
                clip_index: idx,
                tier: ClipTier::Reserve,
                promo,
            });
        }
    }

    recommended.extend(reserve);
    recommended
}

/// Map a V2 clip's `final_score` (clamped `[0.0, 1.0]`) into an effective DB score so that
/// every `Recommended` clip (`[0.5, 1.0]`) strictly outscores every `Reserve` clip (`[0.0, 0.49]`).
pub fn effective_tier_score(final_score: f32, tier: ClipTier) -> f32 {
    let s = final_score.clamp(0.0, 1.0);
    match tier {
        ClipTier::Recommended => 0.5 + 0.5 * s,
        ClipTier::Reserve => 0.49 * s,
    }
}
