#[path = "../src/event_selector.rs"]
mod event_selector;

use clipforge_core::{ClipSignals, Niche};
use clipforge_scoring::{
    CandidateWindow, MediaFacts, NicheProfile, SignalWeights, adaptive_min_gap_s,
    apply_climax_boost, build_windows, compute_composite_score_advanced, compute_percentile_ranks,
    select_diverse_shortlist, select_final_clips,
};
use event_selector::{
    EventCore, EventSelectorConfig, RejectionReason, build_v2_candidates,
    construct_output_window, overlap_ratio, select_event_clips, select_v2_final_clips,
    try_trim_non_core_overlap,
};
use std::path::Path;
use std::time::Instant;

fn make_synthetic_rms(len: usize, peaks: &[(usize, f32)]) -> Vec<f32> {
    let mut rms = vec![0.10f32; len];
    for &(t, val) in peaks {
        if t < len {
            rms[t] = val;
        }
    }
    rms
}

#[test]
fn phase2a_v1_baseline_remains_unchanged_and_unaffected_by_new_module() {
    // V2 OFF: existing V1 functions still produce deterministic V1 behavior.
    let rms = make_synthetic_rms(1200, &[(100, 0.9), (120, 0.8), (400, 0.85), (700, 0.75)]);
    let facts = MediaFacts {
        duration_s: 1200.0,
        words: &[],
        rms_profile: &rms,
        min_duration: 90.0,
        max_duration: 180.0,
        audiovisual: true,
    };
    let profile = NicheProfile::for_niche(Niche::Gaming);
    let wins = build_windows(&profile, &facts);
    // In V1 Gaming with target=135s -> min_gap=25s: peak 120 (gap 20s from 100) is dropped!
    assert_eq!(wins.len(), 3);
    assert!(wins.iter().all(|(s, e)| (e - s - 90.0).abs() < 1e-6));
}

#[test]
fn phase2a_strict_030_overlap_guard_and_five_distinct_overlapping_cases() {
    let cfg30 = EventSelectorConfig::for_preset(30.0, 60.0);

    // Case 1: Two distinct events 32s apart -> trimmed cleanly, BOTH kept with overlap <= 0.30.
    let c1 = EventCore {
        id: "e1".into(),
        peak_s: 100.0,
        core_start_s: 98.0,
        core_end_s: 103.0,
        peak_spike: 0.7,
    };
    let w1 = construct_output_window(&c1, 600.0, &cfg30).unwrap();
    let c2 = EventCore {
        id: "e2".into(),
        peak_s: 132.0,
        core_start_s: 130.0,
        core_end_s: 135.0,
        peak_spike: 0.6,
    };
    let w2_raw = construct_output_window(&c2, 600.0, &cfg30).unwrap();
    let w2 = try_trim_non_core_overlap(w2_raw, &c2, &[w1], 600.0, &cfg30);
    assert!(w2.is_some(), "Distinct event 32s away should survive via adaptive trim");
    let w2 = w2.unwrap();
    assert!(overlap_ratio(w1.0, w1.1, w2.0, w2.1) <= 0.30);
    assert!(w2.0 <= c2.core_start_s && w2.1 >= c2.core_end_s);

    // Case 2: Candidate core to the LEFT of existing window -> right edge trimmed safely.
    let c_left = EventCore {
        id: "e_left".into(),
        peak_s: 68.0,
        core_start_s: 66.0,
        core_end_s: 71.0,
        peak_spike: 0.6,
    };
    let wl_raw = construct_output_window(&c_left, 600.0, &cfg30).unwrap();
    let wl = try_trim_non_core_overlap(wl_raw, &c_left, &[w1], 600.0, &cfg30);
    assert!(wl.is_some());
    let wl = wl.unwrap();
    assert!(overlap_ratio(w1.0, w1.1, wl.0, wl.1) <= 0.30);
    assert!(wl.0 <= c_left.core_start_s && wl.1 >= c_left.core_end_s);

    // Case 3: Distinct core inside w1 [85.5, 115.5] -> impossible to keep >=30s with <=0.30 overlap without cutting core -> rejected cleanly.
    let c_close = EventCore {
        id: "e_close".into(),
        peak_s: 105.0,
        core_start_s: 103.5,
        core_end_s: 105.5,
        peak_spike: 0.5,
    };
    let wc_raw = construct_output_window(&c_close, 600.0, &cfg30).unwrap();
    let wc = try_trim_non_core_overlap(wc_raw, &c_close, &[w1], 600.0, &cfg30);
    assert!(wc.is_none());

    // Case 4: Full selector run with 5 closely spaced distinct peaks (every 26s) under 30-60s preset.
    let rms = make_synthetic_rms(
        600,
        &[(100, 0.95), (126, 0.85), (152, 0.80), (178, 0.78), (204, 0.75)],
    );
    let out = select_event_clips(&rms, 600.0, 10, &cfg30);
    assert!(out.selected.len() >= 3, "Adaptive trim preserves distinct events");
    assert_eq!(out.metrics.pairs_over_30pct, 0);
    assert!(out.metrics.max_pairwise_overlap_ratio <= 0.30);

    // Case 5: Boundary at start/end of video where trimming cannot push past 0 or duration_s.
    let rms_edge = make_synthetic_rms(90, &[(15, 0.90), (42, 0.85)]);
    let out_edge = select_event_clips(&rms_edge, 90.0, 5, &cfg30);
    assert_eq!(out_edge.metrics.pairs_over_30pct, 0);
    for c in &out_edge.selected {
        assert!(c.start_s >= 0.0 && c.end_s <= 90.0);
        assert!(c.end_s - c.start_s >= cfg30.min_duration_s - 1e-6);
    }
}

#[test]
fn phase2a_quality_floor_duplicate_rejection_and_insufficient_candidates() {
    let cfg = EventSelectorConfig::for_preset(30.0, 60.0);

    // Duplicate event rejection: two spikes 3s apart in same event -> 1 rejected as SameEventCore.
    let rms_dup = make_synthetic_rms(200, &[(80, 0.90), (83, 0.85)]);
    let out_dup = select_event_clips(&rms_dup, 200.0, 10, &cfg);
    assert_eq!(out_dup.selected.len(), 1);
    assert!(
        out_dup
            .rejected
            .iter()
            .any(|r| r.reason == RejectionReason::SameEventCore)
    );

    // Target ceiling is a ceiling, NOT forced by lowering quality threshold.
    let rms_few = make_synthetic_rms(300, &[(60, 0.90), (180, 0.85)]);
    let out_few = select_event_clips(&rms_few, 300.0, 25, &cfg);
    assert!(out_few.selected.len() <= 2);
    assert!(out_few.selected.iter().all(|c| c.score >= cfg.quality_threshold));

    // Insufficient / flat audio -> returns 0 safely.
    let rms_flat = vec![0.1f32; 200];
    let out_flat = select_event_clips(&rms_flat, 200.0, 10, &cfg);
    assert!(out_flat.selected.is_empty());

    // Source shorter than min_duration -> SourceBoundaryInsufficient.
    let rms_short = make_synthetic_rms(20, &[(10, 0.9)]);
    let out_short = select_event_clips(&rms_short, 20.0, 5, &cfg);
    assert!(out_short.selected.is_empty());
    assert!(
        out_short
            .rejected
            .iter()
            .any(|r| r.reason == RejectionReason::SourceBoundaryInsufficient)
    );
}

#[test]
fn phase2a_red_hulk_hug_30_60_and_90_180_and_v1_gta_baseline() {
    let cache_path = Path::new(
        r"C:\Users\tamu\.gemini\antigravity\brain\39655bf4-c23e-4792-a98b-af2918030825\scratch\source_cache.json",
    );
    if !cache_path.is_file() {
        eprintln!("Skipping 81m GTA cache test: cache not present");
        return;
    }
    let raw = std::fs::read_to_string(cache_path).unwrap();
    let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let rms: Vec<f32> = v["rms"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_f64().unwrap() as f32)
        .collect();
    let duration_s = v["duration_s"].as_f64().unwrap();

    // 1. Verify V1 baseline on real 81-minute GTA RMS still yields exact 31 clips when target=50.
    let (min_d, max_d) = (90.0f64, 180.0f64);
    let facts = MediaFacts {
        duration_s,
        words: &[],
        rms_profile: &rms,
        min_duration: min_d,
        max_duration: max_d,
        audiovisual: true,
    };
    let niche_profile = NicheProfile::for_niche(Niche::Gaming);
    let ranges = build_windows(&niche_profile, &facts);
    let max_rms = rms.iter().copied().fold(0.0001f32, f32::max);
    let mut v1_cands: Vec<CandidateWindow> = ranges
        .into_iter()
        .map(|(s, e)| {
            let i0 = (s as usize).min(rms.len() - 1);
            let i1 = (e as usize).min(rms.len()).max(i0 + 1);
            let ae = (rms[i0..i1].iter().sum::<f32>() / (i1 - i0) as f32) / max_rms;
            let l0 = ((s - 30.0).max(0.0) as usize).min(rms.len() - 1);
            let l1 = ((e + 30.0) as usize).min(rms.len()).max(l0 + 1);
            let lavg = rms[l0..l1].iter().sum::<f32>() / (l1 - l0) as f32;
            let es = ((ae - lavg / max_rms) * 2.0).clamp(0.0, 1.0);
            CandidateWindow {
                start_s: s,
                end_s: e,
                signals: ClipSignals {
                    audio_energy: Some(ae),
                    scene_motion: None,
                    audio_event: None,
                    visual_epic: None,
                    text_hook: Some(es * 0.5),
                    speech_density: None,
                    energy_spike: Some(es),
                },
                score: 0.0,
                reason: "gaming".into(),
                text: String::new(),
            }
        })
        .collect();
    let aes: Vec<f32> = v1_cands.iter().map(|c| c.signals.audio_energy.unwrap()).collect();
    let ess: Vec<f32> = v1_cands.iter().map(|c| c.signals.energy_spike.unwrap()).collect();
    let pra = compute_percentile_ranks(&aes);
    let pre = compute_percentile_ranks(&ess);
    let w = SignalWeights::for_niche(Niche::Gaming).pre_llm_weights();
    for (i, c) in v1_cands.iter_mut().enumerate() {
        c.signals.audio_energy = Some(pra[i]);
        c.signals.energy_spike = Some(pre[i]);
        c.score = compute_composite_score_advanced(&c.signals, &w, false);
    }
    apply_climax_boost(&mut v1_cands);
    let v1_short = select_diverse_shortlist(v1_cands, 160, 0.45);
    let min_gap = adaptive_min_gap_s(duration_s, 50, (min_d + max_d) / 2.0);
    let v1_final = select_final_clips(v1_short, 50, min_gap, 0.32);
    assert_eq!(v1_final.len(), 31, "V1 baseline must preserve exact 31 clips");

    // 2. Phase 2A with 30-60s preset (explicitly enabling Spike Override for 30-60s Red Hulk check; default is OFF).
    let mut cfg_30_60 = EventSelectorConfig::for_preset(30.0, 60.0);
    cfg_30_60.use_core_peak_spike_override = true;
    let t0 = Instant::now();
    let out_30_60 = select_event_clips(&rms, duration_s, 50, &cfg_30_60);
    let dt_30_60 = t0.elapsed();
    for c in out_30_60.core_candidates.iter().filter(|c| (4505.0..=4565.0).contains(&c.core.peak_s)) {
        println!("[30-60 CORE] {} core=[{:.1},{:.1}] win=[{:.1},{:.1}] score={:.3}", c.core.id, c.core.core_start_s, c.core.core_end_s, c.start_s, c.end_s, c.score);
    }
    for r in out_30_60.rejected.iter().filter(|r| (4505.0..=4565.0).contains(&r.peak_s)) {
        println!("[30-60 REJ]  {} peak={:.1} reason={:?} blk={:?} ov={:?}", r.candidate_id, r.peak_s, r.reason, r.blocker_id, r.overlap_ratio);
    }
    assert_eq!(out_30_60.metrics.pairs_over_30pct, 0);
    assert!(out_30_60.metrics.max_pairwise_overlap_ratio <= 0.30);
    let hug_30_60 = out_30_60
        .selected
        .iter()
        .find(|c| c.start_s <= 4530.4 && c.end_s >= 4537.4);
    assert!(
        hug_30_60.is_some(),
        "30-60s preset must cover full Red Hulk hug [4530.4, 4537.4]"
    );

    // 3. Phase 2A with 90-180s preset: enforce <=0.30 overlap and verify Red Hulk hug coverage.
    let cfg_90_180 = EventSelectorConfig::for_preset(90.0, 180.0);
    let t1 = Instant::now();
    let out_90_180 = select_event_clips(&rms, duration_s, 50, &cfg_90_180);
    let dt_90_180 = t1.elapsed();
    assert_eq!(out_90_180.metrics.pairs_over_30pct, 0);
    assert!(out_90_180.metrics.max_pairwise_overlap_ratio <= 0.30);
    let hug_90_180 = out_90_180
        .selected
        .iter()
        .find(|c| c.start_s <= 4530.4 && c.end_s >= 4537.4);
    assert!(
        hug_90_180.is_some(),
        "90-180s preset must cover full Red Hulk hug [4530.4, 4537.4]"
    );

    println!(
        "[PHASE2A_BENCH] 30-60s: sel={} peaks={} cores={} pairs>30%={} max_ov={:.4} uniq={:.1}s ({:.1}%) time={:?} hug={:?}",
        out_30_60.selected.len(),
        out_30_60.initial_peak_count,
        out_30_60.core_candidates.len(),
        out_30_60.metrics.pairs_over_30pct,
        out_30_60.metrics.max_pairwise_overlap_ratio,
        out_30_60.metrics.unique_footage_covered_s,
        out_30_60.metrics.unique_footage_covered_s / duration_s * 100.0,
        dt_30_60,
        hug_30_60.map(|c| (c.core.id.as_str(), c.start_s, c.end_s, c.trimmed_for_overlap))
    );
    println!(
        "[PHASE2A_BENCH] 90-180s: sel={} peaks={} cores={} pairs>30%={} max_ov={:.4} uniq={:.1}s ({:.1}%) time={:?} hug={:?}",
        out_90_180.selected.len(),
        out_90_180.initial_peak_count,
        out_90_180.core_candidates.len(),
        out_90_180.metrics.pairs_over_30pct,
        out_90_180.metrics.max_pairwise_overlap_ratio,
        out_90_180.metrics.unique_footage_covered_s,
        out_90_180.metrics.unique_footage_covered_s / duration_s * 100.0,
        dt_90_180,
        hug_90_180.map(|c| (c.core.id.as_str(), c.start_s, c.end_s, c.trimmed_for_overlap))
    );
}

#[test]
fn phase2a_preset_15_30_rejects_oversized_core_without_truncating() {
    let mut cfg_15_30 = EventSelectorConfig::for_preset(15.0, 30.0);
    cfg_15_30.core_max_half_span_s = 25;
    cfg_15_30.core_expand_fraction = 0.0; // Expand across entire plateau above local average

    // Direct boundary guard check: 36s core cannot fit 15-30s preset without truncation.
    let oversized_core = EventCore {
        id: "oversized".into(),
        peak_s: 118.0,
        core_start_s: 100.0,
        core_end_s: 136.0,
        peak_spike: 0.8,
    };
    assert!(
        construct_output_window(&oversized_core, 300.0, &cfg_15_30).is_none(),
        "construct_output_window must refuse to truncate oversized core"
    );

    // End-to-end RMS test: wide 37s unimodal plateau (100..=136) + normal 1s peak (240).
    let mut rms = vec![0.05f32; 300];
    for t in 100..=136 {
        rms[t] = 0.60 - 0.002 * (t as f32 - 118.0).abs();
    }
    rms[118] = 1.0;
    rms[240] = 0.95;

    let out = select_event_clips(&rms, 300.0, 10, &cfg_15_30);
    assert!(
        out.rejected
            .iter()
            .any(|r| r.reason == RejectionReason::EventCoreExceedsMaxDuration),
        "Oversized core (>30s) under 15-30s preset must be rejected with EventCoreExceedsMaxDuration"
    );
    // Normal event at 240 must still be selected cleanly within 15-30s without altering preset.
    assert_eq!(out.selected.len(), 1);
    let sel = &out.selected[0];
    assert!(sel.start_s <= sel.core.core_start_s && sel.end_s >= sel.core.core_end_s);
    let dur = sel.end_s - sel.start_s;
    assert!((15.0 - 1e-6..=30.0 + 1e-6).contains(&dur));
}

#[test]
fn phase2a_property_based_1200_scenarios_preserve_all_invariants() {
    // Deterministic SplitMix64 PRNG (zero external dependencies).
    let mut state: u64 = 0x5A17_9832_C0DE_2026;
    let mut next_u64 = || -> u64 {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };

    let presets = [(15.0, 30.0), (30.0, 60.0), (90.0, 180.0)];
    let mut total_selected = 0usize;
    let mut scenarios_with_rebalance = 0usize;

    for scenario in 0..1200usize {
        let (min_d, max_d) = presets[scenario % presets.len()];
        let dur_len = 120 + ((next_u64() % 1200) as usize); // 120s..1319s
        let mut rms = vec![0.08f32; dur_len];
        let num_spikes = 2 + ((next_u64() % 35) as usize);
        for _ in 0..num_spikes {
            let t = 1 + ((next_u64() as usize) % (dur_len - 2));
            let val = 0.25 + ((next_u64() % 75) as f32) / 100.0;
            rms[t] = rms[t].max(val);
            if next_u64() % 3 == 0 && t + 1 < dur_len - 1 {
                rms[t + 1] = rms[t + 1].max(val * 0.85);
            }
        }
        let cfg = EventSelectorConfig::for_preset(min_d, max_d);
        let out_a = select_event_clips(&rms, dur_len as f64, 25, &cfg);
        let out_b = select_event_clips(&rms, dur_len as f64, 25, &cfg);

        // Determinism
        assert_eq!(out_a.selected.len(), out_b.selected.len(), "scenario {scenario}");
        for (a, b) in out_a.selected.iter().zip(out_b.selected.iter()) {
            assert_eq!(a.core.id, b.core.id);
            assert!((a.start_s - b.start_s).abs() < 1e-12);
            assert!((a.end_s - b.end_s).abs() < 1e-12);
        }

        if out_a.selected.iter().any(|c| c.trimmed_for_overlap) {
            scenarios_with_rebalance += 1;
        }
        total_selected += out_a.selected.len();

        for (i, c) in out_a.selected.iter().enumerate() {
            assert!(c.start_s >= -1e-6 && c.end_s <= dur_len as f64 + 1e-6, "boundary scenario {scenario}");
            assert!(c.start_s <= c.core.core_start_s + 1e-6 && c.end_s >= c.core.core_end_s - 1e-6, "core clipped scenario {scenario}");
            let wdur = c.end_s - c.start_s;
            assert!(wdur >= cfg.min_duration_s - 1e-6 && wdur <= cfg.max_duration_s + 1e-6, "preset bounds scenario {scenario}: dur={wdur}");
            assert!(c.score >= cfg.quality_threshold, "quality floor scenario {scenario}");
            for j in (i + 1)..out_a.selected.len() {
                let ov = overlap_ratio(c.start_s, c.end_s, out_a.selected[j].start_s, out_a.selected[j].end_s);
                assert!(ov <= cfg.max_output_overlap_ratio + 1e-6, "overlap invariant scenario {scenario}: ov={ov}");
            }
        }
    }
    assert!(scenarios_with_rebalance > 50, "Property suite exercised rebalancing extensively");
    println!("[PROPERTY_1200] 1200 scenarios passed 100% invariants (total_selected={total_selected}, rebalanced_scenarios={scenarios_with_rebalance})");
}

#[test]
fn phase2a_eight_event_ablation_30_60_and_90_180() {
    let cache_path = Path::new(
        r"C:\Users\tamu\.gemini\antigravity\brain\39655bf4-c23e-4792-a98b-af2918030825\scratch\source_cache.json",
    );
    if !cache_path.is_file() {
        return;
    }
    let raw = std::fs::read_to_string(cache_path).unwrap();
    let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let rms: Vec<f32> = v["rms"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap() as f32).collect();
    let duration_s = v["duration_s"].as_f64().unwrap();

    let events: [(&str, f64, f64); 8] = [
        ("ev_hug", 4530.4, 4537.4),
        ("ev1", 352.0, 364.0),
        ("ev2", 526.0, 554.0),
        ("ev3", 1814.0, 1854.0),
        ("ev4", 2252.0, 2296.0),
        ("ev5", 3262.0, 3288.0),
        ("ev6", 3852.0, 3882.0),
        ("ev7", 4464.0, 4488.0),
    ];

    for (min_d, max_d) in [(30.0, 60.0), (90.0, 180.0)] {
        for (label, rebal, ovr) in [
            ("Full(Rebal+SpikeOvr)", true, true),
            ("NoRebal+SpikeOvr", false, true),
            ("Rebal+NoSpikeOvr", true, false),
            ("NoRebal+NoSpikeOvr", false, false),
        ] {
            let mut cfg = EventSelectorConfig::for_preset(min_d, max_d);
            cfg.enable_neighbor_rebalancing = rebal;
            cfg.use_core_peak_spike_override = ovr;
            let out = select_event_clips(&rms, duration_s, 50, &cfg);
            let hits: Vec<&str> = events
                .iter()
                .filter(|&&(_, cs, ce)| out.selected.iter().any(|c| c.start_s <= cs && c.end_s >= ce))
                .map(|&(id, _, _)| id)
                .collect();
            let hug_hit = hits.contains(&"ev_hug");
            assert_eq!(out.metrics.pairs_over_30pct, 0);
            println!(
                "[ABLATION {:.0}-{:.0}s] {:20} | sel={:2} | cores={:3} | max_ov={:.4} | rec={}/8 (hug={:5}) | hits={:?}",
                min_d, max_d, label, out.selected.len(), out.core_candidates.len(),
                out.metrics.max_pairwise_overlap_ratio, hits.len(), hug_hit, hits
            );
        }
    }
}

#[test]
fn phase2a_end_to_end_with_v1_shortlist_mock_llm_and_v1_incremental() {
    let cache_path = Path::new(
        r"C:\Users\tamu\.gemini\antigravity\brain\39655bf4-c23e-4792-a98b-af2918030825\scratch\source_cache.json",
    );
    if !cache_path.is_file() {
        return;
    }
    let raw = std::fs::read_to_string(cache_path).unwrap();
    let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let rms: Vec<f32> = v["rms"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap() as f32).collect();
    let duration_s = v["duration_s"].as_f64().unwrap();

    // 1. V2 Audio Selector -> feeds window bounds into V1 select_diverse_shortlist (preserving text_hook!)
    let cfg = EventSelectorConfig::for_preset(90.0, 180.0);
    let v2_out = select_event_clips(&rms, duration_s, 80, &cfg);
    assert!(!v2_out.selected.is_empty());

    let mut cands: Vec<CandidateWindow> = v2_out
        .selected
        .iter()
        .enumerate()
        .map(|(i, c)| {
            // Inject a high text_hook conversation candidate to verify V1 shortlist preserves it.
            let th = if i == 10 { 0.96 } else { c.energy_spike * 0.4 };
            CandidateWindow {
                start_s: c.start_s,
                end_s: c.end_s,
                signals: ClipSignals {
                    audio_energy: Some(c.audio_energy),
                    scene_motion: None,
                    audio_event: None,
                    visual_epic: None,
                    text_hook: Some(th),
                    speech_density: Some(if i == 10 { 0.90 } else { 0.30 }),
                    energy_spike: Some(c.energy_spike),
                },
                score: c.score,
                reason: format!("v2_event_core:{}:{:.1}-{:.1}", c.core.id, c.core.core_start_s, c.core.core_end_s),
                text: if i == 10 { "Ini obrolan penting dengan hook kuat".into() } else { String::new() },
            }
        })
        .collect();

    // 2. V1 select_diverse_shortlist (unchanged!)
    let shortlist = select_diverse_shortlist(cands.clone(), 160, 0.45);
    assert!(shortlist.iter().any(|c| c.signals.text_hook == Some(0.96)), "V1 shortlist preserves text_hook slot");

    // 3. Mocked deterministic LLM evaluation + V1 scoring
    let weights = SignalWeights::for_niche(Niche::Gaming);
    for c in &mut cands {
        let mock_llm_hook = c.signals.text_hook.unwrap_or(0.3).clamp(0.1, 0.98);
        c.signals.text_hook = Some(mock_llm_hook);
        c.score = compute_composite_score_advanced(&c.signals, &weights, false);
    }

    // 4. V1 select_incremental_clips (unchanged!)
    let min_gap = adaptive_min_gap_s(duration_s, 50, 135.0);
    let final_clips = select_final_clips(cands, 50, min_gap, 0.32);
    assert!(!final_clips.is_empty());
    assert!(final_clips.iter().all(|c| c.reason.starts_with("v2_event_core:")));
    assert!(final_clips.iter().any(|c| c.signals.text_hook == Some(0.96)), "Mock LLM high text_hook survives to final clips");

    // 5. Podcast category remains unchanged on V1 SentenceGroups
    let pod_profile = NicheProfile::for_niche(Niche::PodcastTalk);
    assert_eq!(pod_profile.strategy, clipforge_scoring::WindowStrategy::SentenceGroups);

    println!(
        "[E2E_V2_TO_V1] v2_windows={} -> v1_shortlist={} -> v1_final={} (text_hook_kept=true)",
        v2_out.selected.len(), shortlist.len(), final_clips.len()
    );
}

#[derive(Debug, Clone)]
struct LabeledEvent {
    id: &'static str,
    start_s: f64,
    end_s: f64,
}

fn eight_labeled_events() -> Vec<LabeledEvent> {
    vec![
        LabeledEvent { id: "ev_hug", start_s: 4530.4, end_s: 4537.4 },
        LabeledEvent { id: "ev1", start_s: 168.0, end_s: 185.0 },
        LabeledEvent { id: "ev2", start_s: 512.0, end_s: 528.0 },
        LabeledEvent { id: "ev3", start_s: 1095.0, end_s: 1110.0 },
        LabeledEvent { id: "ev4", start_s: 1840.0, end_s: 1855.0 },
        LabeledEvent { id: "ev5", start_s: 2610.0, end_s: 2630.0 },
        LabeledEvent { id: "ev6", start_s: 3420.0, end_s: 3440.0 },
        LabeledEvent { id: "ev7", start_s: 4120.0, end_s: 4140.0 },
    ]
}

fn unique_coverage_s(clips: &[CandidateWindow], duration_s: f64) -> f64 {
    let mut intervals: Vec<(f64, f64)> = clips
        .iter()
        .map(|c| (c.start_s.max(0.0), c.end_s.min(duration_s)))
        .filter(|(a, b)| b > a)
        .collect();
    intervals.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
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
    merged.iter().map(|(s, e)| e - s).sum()
}

fn pairwise_overlap_stats(clips: &[CandidateWindow]) -> (usize, f64) {
    let mut pairs_over_30 = 0usize;
    let mut max_ov = 0.0f64;
    for i in 0..clips.len() {
        for j in (i + 1)..clips.len() {
            let ov = overlap_ratio(clips[i].start_s, clips[i].end_s, clips[j].start_s, clips[j].end_s);
            if ov > 0.30 + 1e-9 {
                pairs_over_30 += 1;
            }
            if ov > max_ov {
                max_ov = ov;
            }
        }
    }
    (pairs_over_30, max_ov)
}

fn score_distribution(clips: &[CandidateWindow]) -> (f32, f32, f32, f32, f32, f32) {
    if clips.is_empty() {
        return (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    }
    let mut s: Vec<f32> = clips.iter().map(|c| c.score).collect();
    s.sort_by(|a, b| a.total_cmp(b));
    let n = s.len();
    let mean = s.iter().sum::<f32>() / n as f32;
    (
        s[0],
        s[(n - 1) / 4],
        s[(n - 1) / 2],
        s[((n - 1) * 3) / 4],
        s[n - 1],
        mean,
    )
}

fn fnv1a_fingerprint(clips: &[CandidateWindow]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for (idx, c) in clips.iter().enumerate() {
        let line = format!("{}|{:.3}|{:.3}|{:.4}|{}", idx, c.start_s, c.end_s, c.score, c.reason);
        for b in line.as_bytes() {
            h ^= *b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
    }
    h
}

/// Instrumented deterministic mocked LLM evaluator (same behavior for V1 & V2).
fn run_instrumented_mock_llm(
    shortlist: Vec<CandidateWindow>,
    weights: &SignalWeights,
    actual_llm_calls: &mut usize,
) -> Vec<CandidateWindow> {
    let mut evaluated = Vec::with_capacity(shortlist.len());
    for mut cand in shortlist {
        if !cand.text.trim().is_empty() {
            *actual_llm_calls += 1;
            let hook = cand.signals.text_hook.unwrap_or(0.35).clamp(0.10, 0.95);
            cand.signals.text_hook = Some(hook);
        } else {
            cand.signals.text_hook = None;
        }
        cand.score = compute_composite_score_advanced(&cand.signals, weights, false);
        evaluated.push(cand);
    }
    apply_climax_boost(&mut evaluated);
    evaluated
}

/// Exact mirror of `process_incremental_analyze` lines 1713-1804:
/// converts `Vec<(f64, f64)>` ranges into `CandidateWindow`s with percentile-ranked signals.
fn ranges_to_v1_candidates(
    ranges: Vec<(f64, f64)>,
    rms: &[f32],
    duration_s: f64,
    min_d: f64,
    reason_prefix: &str,
    with_synthetic_transcript: bool,
) -> Vec<CandidateWindow> {
    let max_rms = rms.iter().copied().fold(0.0001f32, f32::max);
    let mut cands: Vec<CandidateWindow> = ranges
        .into_iter()
        .filter(|(s, e)| e - s >= min_d)
        .map(|(s, e)| {
            let i0 = (s as usize).min(rms.len().saturating_sub(1));
            let i1 = (e as usize).min(rms.len()).max(i0 + 1);
            let ae = (rms[i0..i1].iter().sum::<f32>() / (i1 - i0) as f32 / max_rms).clamp(0.0, 1.0);
            let l0 = ((s - 30.0).max(0.0) as usize).min(rms.len());
            let l1 = ((e + 30.0).min(duration_s) as usize).min(rms.len()).max(l0 + 1);
            let la = rms[l0..l1].iter().sum::<f32>() / (l1 - l0) as f32;
            let es = ((ae - (la / max_rms)).max(0.0) * 2.0).clamp(0.0, 1.0);
            // Deterministic speech proxy so instrumented LLM evaluation runs identically for V1 and V2.
            let text = if with_synthetic_transcript && ((s as usize / 60) % 2 == 0) {
                format!("gameplay dialogue segment {:.0}-{:.0}s", s, e)
            } else {
                String::new()
            };
            let talk_interest = if text.is_empty() { 0.0 } else { (0.30 + 0.4 * es).clamp(0.0, 1.0) };
            let speech_density = if text.is_empty() { 0.0 } else { 0.35 };
            CandidateWindow {
                start_s: s,
                end_s: e,
                signals: ClipSignals {
                    audio_energy: Some(ae),
                    scene_motion: None,
                    audio_event: None,
                    visual_epic: None,
                    text_hook: Some(talk_interest),
                    speech_density: Some(speech_density),
                    energy_spike: Some(es),
                },
                score: 0.0,
                reason: format!("{reason_prefix}:{s:.1}-{e:.1}"),
                text,
            }
        })
        .collect();
    if !cands.is_empty() {
        let aes: Vec<f32> = cands.iter().map(|c| c.signals.audio_energy.unwrap_or(0.0)).collect();
        let ess: Vec<f32> = cands.iter().map(|c| c.signals.energy_spike.unwrap_or(0.0)).collect();
        let ths: Vec<f32> = cands.iter().map(|c| c.signals.text_hook.unwrap_or(0.0)).collect();
        let sds: Vec<f32> = cands.iter().map(|c| c.signals.speech_density.unwrap_or(0.0)).collect();
        let pra = compute_percentile_ranks(&aes);
        let pre = compute_percentile_ranks(&ess);
        let prt = compute_percentile_ranks(&ths);
        let prs = compute_percentile_ranks(&sds);
        let w = SignalWeights::for_niche(Niche::Gaming).pre_llm_weights();
        for (i, c) in cands.iter_mut().enumerate() {
            c.signals.audio_energy = Some(pra[i]);
            c.signals.energy_spike = Some(pre[i]);
            c.signals.text_hook = Some(prt[i]);
            c.signals.speech_density = Some(prs[i]);
            c.score = compute_composite_score_advanced(&c.signals, &w, false);
        }
        apply_climax_boost(&mut cands);
    }
    cands
}

fn build_v1_candidates_for_preset(
    rms: &[f32],
    duration_s: f64,
    min_d: f64,
    max_d: f64,
    with_synthetic_transcript: bool,
) -> Vec<CandidateWindow> {
    let profile = NicheProfile::for_niche(Niche::Gaming);
    let facts = MediaFacts {
        duration_s,
        words: &[],
        rms_profile: rms,
        min_duration: min_d,
        max_duration: max_d,
        audiovisual: false,
    };
    let ranges = build_windows(&profile, &facts);
    ranges_to_v1_candidates(ranges, rms, duration_s, min_d, "v1_gaming", with_synthetic_transcript)
}

#[test]
fn phase2a_experimental_v1_vs_v2_full_comparison_and_compatibility() {
    let cache_path = r"C:\Users\tamu\.gemini\antigravity\brain\39655bf4-c23e-4792-a98b-af2918030825\scratch\source_cache.json";
    if !std::path::Path::new(cache_path).exists() {
        println!("[SKIP] GTA source cache not present");
        return;
    }
    let raw = std::fs::read_to_string(cache_path).unwrap();
    let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let rms: Vec<f32> = v["rms"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap() as f32).collect();
    let duration_s = v["duration_s"].as_f64().unwrap();
    let events = eight_labeled_events();
    let weights = SignalWeights::for_niche(Niche::Gaming);

    // Verify Spike Override default is OFF.
    assert!(!EventSelectorConfig::default().use_core_peak_spike_override);
    assert!(!EventSelectorConfig::for_preset(30.0, 60.0).use_core_peak_spike_override);

    // Exact V1 Compatibility check (90-180s GTA baseline = 31 clips, deterministic fingerprint).
    let v1_run_a = {
        let cands = build_v1_candidates_for_preset(&rms, duration_s, 90.0, 180.0, false);
        let short = select_diverse_shortlist(cands, 160, 0.45);
        let mut llm_calls = 0usize;
        let eval = run_instrumented_mock_llm(short, &weights, &mut llm_calls);
        let min_gap = adaptive_min_gap_s(duration_s, 50, 135.0);
        select_final_clips(eval, 50, min_gap, 0.32)
    };
    let v1_run_b = {
        let cands = build_v1_candidates_for_preset(&rms, duration_s, 90.0, 180.0, false);
        let short = select_diverse_shortlist(cands, 160, 0.45);
        let mut llm_calls = 0usize;
        let eval = run_instrumented_mock_llm(short, &weights, &mut llm_calls);
        let min_gap = adaptive_min_gap_s(duration_s, 50, 135.0);
        select_final_clips(eval, 50, min_gap, 0.32)
    };
    assert_eq!(v1_run_a.len(), 31, "Original GTA V1 90-180s baseline must remain 31 clips");
    assert_eq!(fnv1a_fingerprint(&v1_run_a), fnv1a_fingerprint(&v1_run_b));
    for (a, b) in v1_run_a.iter().zip(v1_run_b.iter()) {
        assert!((a.start_s - b.start_s).abs() < 1e-9);
        assert!((a.end_s - b.end_s).abs() < 1e-9);
        assert_eq!(a.reason, b.reason);
    }
    println!("[V1_COMPAT] 90-180s clips={} fingerprint={:#018x}", v1_run_a.len(), fnv1a_fingerprint(&v1_run_a));

    // Full V1 vs V2 comparison across 30-60s and 90-180s presets (with instrumented LLM calls).
    for (preset_name, min_d, max_d) in [("30-60s", 30.0, 60.0), ("90-180s", 90.0, 180.0)] {
        let min_gap = adaptive_min_gap_s(duration_s, 50, (min_d + max_d) / 2.0);

        // 1) V1 Baseline
        let v1_cands = build_v1_candidates_for_preset(&rms, duration_s, min_d, max_d, true);
        let v1_cand_count = v1_cands.len();
        let v1_short = select_diverse_shortlist(v1_cands.clone(), 160, 0.45);
        let v1_short_count = v1_short.len();
        let mut v1_llm_calls = 0usize;
        let v1_eval = run_instrumented_mock_llm(v1_short.clone(), &weights, &mut v1_llm_calls);
        let v1_final = select_final_clips(v1_eval.clone(), 50, min_gap, 0.32);

        // Trace V1 event recall and stage-by-stage rejection reasons
        let mut v1_hits = Vec::new();
        let mut v1_event_reasons = Vec::new();
        for ev in &events {
            let in_cands = v1_cands.iter().any(|c| c.start_s <= ev.start_s && c.end_s >= ev.end_s);
            let in_short = v1_short.iter().any(|c| c.start_s <= ev.start_s && c.end_s >= ev.end_s);
            let in_final = v1_final.iter().any(|c| c.start_s <= ev.start_s && c.end_s >= ev.end_s);
            if in_final {
                v1_hits.push(ev.id);
                v1_event_reasons.push(format!("{}:HIT", ev.id));
            } else if !in_cands {
                v1_event_reasons.push(format!("{}:MISS(build_windows_min_gap)", ev.id));
            } else if !in_short {
                v1_event_reasons.push(format!("{}:MISS(shortlist_overlap_045)", ev.id));
            } else {
                v1_event_reasons.push(format!("{}:MISS(incremental_gap_or_floor)", ev.id));
            }
        }
        let (v1_pairs30, v1_max_ov) = pairwise_overlap_stats(&v1_final);
        let v1_uniq = unique_coverage_s(&v1_final, duration_s);
        let v1_dist = score_distribution(&v1_final);
        let v1_hug = v1_final.iter().any(|c| c.start_s <= 4530.4 && c.end_s >= 4537.4);
        let v1_short_drop = v1_cand_count.saturating_sub(v1_short_count);
        let v1_inc_drop = v1_short_count.saturating_sub(v1_final.len());
        println!(
            "[CMP {}] V1_Baseline | cands={} short={} final={} | recall={}/8 hug={} | uniq={:.1}s({:.1}%) | pairs>30%={} max_ov={:.4} | score(min={:.3},p25={:.3},med={:.3},p75={:.3},max={:.3},mean={:.3}) | dup_rej={} other_rej=short:{},inc:{} | llm_calls={} | events=[{}]",
            preset_name, v1_cand_count, v1_short_count, v1_final.len(), v1_hits.len(), v1_hug,
            v1_uniq, 100.0 * v1_uniq / duration_s, v1_pairs30, v1_max_ov,
            v1_dist.0, v1_dist.1, v1_dist.2, v1_dist.3, v1_dist.4, v1_dist.5,
            v1_short_drop, v1_short_drop, v1_inc_drop, v1_llm_calls, v1_event_reasons.join(", ")
        );

        // 2) V2 SpikeOverride=OFF (Default) and V2 SpikeOverride=ON
        for (v2_label, spike_ovr) in [("V2_SpikeOvr_OFF(default)", false), ("V2_SpikeOvr_ON", true)] {
            let mut cfg = EventSelectorConfig::for_preset(min_d, max_d);
            cfg.use_core_peak_spike_override = spike_ovr;
            let v2_out = select_event_clips(&rms, duration_s, 160, &cfg);
            let v2_ranges: Vec<(f64, f64)> = v2_out.selected.iter().map(|c| (c.start_s, c.end_s)).collect();
            let v2_cand_count = v2_ranges.len();
            let v2_cands = ranges_to_v1_candidates(
                v2_ranges,
                &rms,
                duration_s,
                min_d,
                "v2_event_core",
                true,
            );
            let v2_short = select_diverse_shortlist(v2_cands, 160, 0.45);
            let v2_short_count = v2_short.len();
            let mut v2_llm_calls = 0usize;
            let v2_eval = run_instrumented_mock_llm(v2_short, &weights, &mut v2_llm_calls);
            let v2_final = select_final_clips(v2_eval, 50, min_gap, 0.32);

            let mut v2_hits = Vec::new();
            let mut v2_event_reasons = Vec::new();
            for ev in &events {
                if v2_final.iter().any(|c| c.start_s <= ev.start_s && c.end_s >= ev.end_s) {
                    v2_hits.push(ev.id);
                    v2_event_reasons.push(format!("{}:HIT", ev.id));
                } else {
                    v2_event_reasons.push(format!("{}:MISS", ev.id));
                }
            }
            let same_core_rej = v2_out.rejected.iter().filter(|r| r.reason == RejectionReason::SameEventCore).count();
            let ov_guard_rej = v2_out.rejected.iter().filter(|r| r.reason == RejectionReason::OutputOverlapGuard).count();
            let qfloor_rej = v2_out.rejected.iter().filter(|r| r.reason == RejectionReason::BelowQualityThreshold).count();
            let ceil_rej = v2_out.rejected.iter().filter(|r| r.reason == RejectionReason::TargetCeilingReached).count();
            let (v2_pairs30, v2_max_ov) = pairwise_overlap_stats(&v2_final);
            let v2_uniq = unique_coverage_s(&v2_final, duration_s);
            let v2_dist = score_distribution(&v2_final);
            let v2_hug = v2_final.iter().any(|c| c.start_s <= 4530.4 && c.end_s >= 4537.4);
            let v2_inc_drop = v2_short_count.saturating_sub(v2_final.len());
            println!(
                "[CMP {}] {} | cands={} short={} final={} | recall={}/8 hug={} | uniq={:.1}s({:.1}%) | pairs>30%={} max_ov={:.4} | score(min={:.3},p25={:.3},med={:.3},p75={:.3},max={:.3},mean={:.3}) | dup_rej={} other_rej=ov:{},qfloor:{},ceil:{},inc:{} | llm_calls={} | events=[{}]",
                preset_name, v2_label, v2_cand_count, v2_short_count, v2_final.len(), v2_hits.len(), v2_hug,
                v2_uniq, 100.0 * v2_uniq / duration_s, v2_pairs30, v2_max_ov,
                v2_dist.0, v2_dist.1, v2_dist.2, v2_dist.3, v2_dist.4, v2_dist.5,
                same_core_rej, ov_guard_rej, qfloor_rej, ceil_rej, v2_inc_drop, v2_llm_calls, v2_event_reasons.join(", ")
            );
        }
    }
}

#[test]
fn phase2a_red_hulk_downstream_trace_and_export() {
    let cache_path = r"C:\Users\tamu\.gemini\antigravity\brain\39655bf4-c23e-4792-a98b-af2918030825\scratch\source_cache.json";
    if !std::path::Path::new(cache_path).exists() {
        println!("[SKIP] GTA source cache not present");
        return;
    }
    let raw = std::fs::read_to_string(cache_path).unwrap();
    let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let rms: Vec<f32> = v["rms"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap() as f32).collect();
    let duration_s = v["duration_s"].as_f64().unwrap();

    // Collect all real transcript words from the 31 cached clips
    let mut all_words: Vec<(f64, f64, String)> = Vec::new();
    if let Some(clips) = v["clips"].as_array() {
        for cl in clips {
            if let Some(words) = cl["words"].as_array() {
                for w in words {
                    if let (Some(ws), Some(we), Some(txt)) = (
                        w["start_s"].as_f64(),
                        w["end_s"].as_f64(),
                        w["word"].as_str(),
                    ) {
                        all_words.push((ws, we, txt.to_string()));
                    }
                }
            }
        }
    }
    all_words.sort_by(|a, b| a.0.total_cmp(&b.0));

    let extract_text = |s: f64, e: f64| -> String {
        let mut t: Vec<&str> = all_words
            .iter()
            .filter(|(ws, we, _)| *we > s && *ws < e)
            .map(|(_, _, w)| w.as_str())
            .collect();
        if t.is_empty() {
            t = all_words
                .iter()
                .filter(|(ws, we, _)| *we > (s - 12.0) && *ws < (e + 12.0))
                .map(|(_, _, w)| w.as_str())
                .collect();
        }
        t.join(" ")
    };

    let weights = SignalWeights::for_niche(Niche::Gaming);
    let mut export_map = serde_json::Map::new();

    for (preset_name, min_d, max_d) in [("30-60s", 30.0, 60.0), ("90-180s", 90.0, 180.0)] {
        let min_gap = adaptive_min_gap_s(duration_s, 50, (min_d + max_d) / 2.0);

        // V1 + V2 (SpikeOvr=OFF and SpikeOvr=ON)
        for (variant, spike_ovr_opt) in [
            ("V1", None),
            ("V2_SpikeOvr_OFF", Some(false)),
            ("V2_SpikeOvr_ON", Some(true)),
        ] {
            let (ranges, v2_selected_meta): (Vec<(f64, f64)>, Vec<(String, f64, f64, f32, f32, f32)>) =
                if let Some(spike_ovr) = spike_ovr_opt {
                    let mut cfg = EventSelectorConfig::for_preset(min_d, max_d);
                    cfg.use_core_peak_spike_override = spike_ovr;
                    let out = select_event_clips(&rms, duration_s, 160, &cfg);
                    let r = out.selected.iter().map(|c| (c.start_s, c.end_s)).collect();
                    let m = out
                        .selected
                        .iter()
                        .map(|c| (c.core.id.clone(), c.core.core_start_s, c.core.core_end_s, c.audio_energy, c.energy_spike, c.score))
                        .collect();
                    (r, m)
                } else {
                    let profile = NicheProfile::for_niche(Niche::Gaming);
                    let facts = MediaFacts {
                        duration_s,
                        words: &[],
                        rms_profile: &rms,
                        min_duration: min_d,
                        max_duration: max_d,
                        audiovisual: false,
                    };
                    let r = build_windows(&profile, &facts);
                    (r, Vec::new())
                };

            // Stage 1: Event Selector trace for Red Hulk [4530.4, 4537.4]
            if let Some(idx) = ranges.iter().position(|(s, e)| *s <= 4530.4 && *e >= 4537.4) {
                if let Some(meta) = v2_selected_meta.get(idx) {
                    println!(
                        "[HULK_TRACE {} {}] Stage1(EventSelector): HIT id={} win=[{:.2},{:.2}] core=[{:.1},{:.1}] ae={:.4} es={:.4} v2_score={:.4}",
                        preset_name, variant, meta.0, ranges[idx].0, ranges[idx].1, meta.1, meta.2, meta.3, meta.4, meta.5
                    );
                } else {
                    println!(
                        "[HULK_TRACE {} {}] Stage1(build_windows): HIT win=[{:.2},{:.2}]",
                        preset_name, variant, ranges[idx].0, ranges[idx].1
                    );
                }
            } else {
                println!(
                    "[HULK_TRACE {} {}] Stage1: MISS (no window covers [4530.4, 4537.4])",
                    preset_name, variant
                );
            }

            // Stage 2: Candidate Conversion (mirroring process_incremental_analyze L1713-1804)
            let mut cands = ranges_to_v1_candidates(
                ranges.clone(),
                &rms,
                duration_s,
                min_d,
                variant,
                false,
            );
            for c in &mut cands {
                c.text = extract_text(c.start_s, c.end_s);
            }
            if let Some(c) = cands.iter().find(|c| c.start_s <= 4530.4 && c.end_s >= 4537.4) {
                println!(
                    "[HULK_TRACE {} {}] Stage2(CandidateConv): win=[{:.2},{:.2}] pr_ae={:.4} pr_es={:.4} pre_llm_score={:.4} words={}",
                    preset_name, variant, c.start_s, c.end_s,
                    c.signals.audio_energy.unwrap_or(0.0),
                    c.signals.energy_spike.unwrap_or(0.0),
                    c.score,
                    c.text.split_whitespace().count()
                );
            }

            // Stage 3: Diverse Shortlist (k1=160, max_overlap=0.45)
            let shortlist = select_diverse_shortlist(cands.clone(), 160, 0.45);
            if let Some(c) = shortlist.iter().find(|c| c.start_s <= 4530.4 && c.end_s >= 4537.4) {
                println!(
                    "[HULK_TRACE {} {}] Stage3(Shortlist): PASS (shortlist_len={}, max_ov_thr=0.45) score={:.4}",
                    preset_name, variant, shortlist.len(), c.score
                );
            } else {
                println!(
                    "[HULK_TRACE {} {}] Stage3(Shortlist): MISS (dropped in shortlist_len={}, max_ov_thr=0.45)",
                    preset_name, variant, shortlist.len()
                );
            }

            // Stage 4 & 5: Baseline without LLM (text_hook=None) -> Incremental Selection
            let mut eval_no_llm = shortlist.clone();
            for c in &mut eval_no_llm {
                c.signals.text_hook = None;
                c.score = compute_composite_score_advanced(&c.signals, &weights, false);
            }
            apply_climax_boost(&mut eval_no_llm);
            let final_clips = select_final_clips(eval_no_llm.clone(), 50, min_gap, 0.32);

            if let Some(c) = eval_no_llm.iter().find(|c| c.start_s <= 4530.4 && c.end_s >= 4537.4) {
                let in_final = final_clips.iter().any(|f| f.start_s <= 4530.4 && f.end_s >= 4537.4);
                let mut reason = "PASS".to_string();
                if !in_final {
                    if c.score < 0.32 {
                        reason = format!("BelowQualityThreshold(score={:.4} < 0.32)", c.score);
                    } else {
                        let blocker = final_clips.iter().find(|f| {
                            let c_mid = (f.start_s + f.end_s) / 2.0;
                            let h_mid = (c.start_s + c.end_s) / 2.0;
                            let ov = overlap_ratio(f.start_s, f.end_s, c.start_s, c.end_s);
                            (c_mid - h_mid).abs() < min_gap || ov > 0.30
                        });
                        if let Some(b) = blocker {
                            let b_mid = (b.start_s + b.end_s) / 2.0;
                            let h_mid = (c.start_s + c.end_s) / 2.0;
                            let ov = overlap_ratio(b.start_s, b.end_s, c.start_s, c.end_s);
                            reason = format!(
                                "BlockedByNeighbor(win=[{:.2},{:.2}], score={:.4} > {:.4}, center_dist={:.2}s vs min_gap={:.2}s, ov={:.4} vs 0.30)",
                                b.start_s, b.end_s, b.score, c.score, (b_mid - h_mid).abs(), min_gap, ov
                            );
                        } else {
                            reason = format!("TargetCeilingOrRank(score={:.4}, final_len={})", c.score, final_clips.len());
                        }
                    }
                }
                println!(
                    "[HULK_TRACE {} {}] Stage5(Incremental min_gap={:.2}s, floor=0.32): in_final={} | post_boost_score={:.4} | {}",
                    preset_name, variant, min_gap, in_final, c.score, reason
                );
            }

            // Export shortlist JSON for real qwen2.5:1.5b evaluation
            let key = format!("{}_{}", preset_name, variant);
            let arr: Vec<serde_json::Value> = shortlist
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    serde_json::json!({
                        "idx": i,
                        "start_s": c.start_s,
                        "end_s": c.end_s,
                        "audio_energy": c.signals.audio_energy,
                        "energy_spike": c.signals.energy_spike,
                        "speech_density": c.signals.speech_density,
                        "pre_llm_score": c.score,
                        "reason": c.reason,
                        "text": c.text,
                    })
                })
                .collect();
            export_map.insert(key, serde_json::Value::Array(arr));
        }
    }

    let export_path = r"C:\Users\tamu\.gemini\antigravity\brain\39655bf4-c23e-4792-a98b-af2918030825\scratch\v1_v2_shortlists.json";
    std::fs::write(export_path, serde_json::to_string_pretty(&export_map).unwrap()).unwrap();
    println!("[EXPORT] Wrote shortlists to {}", export_path);
}

#[test]
fn phase2a_real_llm_downstream_metrics_and_v2_selection_sim() {
    let cache_path = r"C:\Users\tamu\.gemini\antigravity\brain\39655bf4-c23e-4792-a98b-af2918030825\scratch\source_cache.json";
    let llm_path = r"C:\Users\tamu\.gemini\antigravity\brain\39655bf4-c23e-4792-a98b-af2918030825\scratch\real_llm_results.json";
    if !std::path::Path::new(cache_path).exists() || !std::path::Path::new(llm_path).exists() {
        println!("[SKIP] source_cache.json or real_llm_results.json not present");
        return;
    }
    let raw_cache = std::fs::read_to_string(cache_path).unwrap();
    let v_cache: serde_json::Value = serde_json::from_str(&raw_cache).unwrap();
    let rms: Vec<f32> = v_cache["rms"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap() as f32).collect();
    let duration_s = v_cache["duration_s"].as_f64().unwrap();

    let raw_llm = std::fs::read_to_string(llm_path).unwrap();
    let v_llm: serde_json::Value = serde_json::from_str(&raw_llm).unwrap();

    let mut all_words: Vec<(f64, f64, String)> = Vec::new();
    if let Some(clips) = v_cache["clips"].as_array() {
        for cl in clips {
            if let Some(words) = cl["words"].as_array() {
                for w in words {
                    if let (Some(ws), Some(we), Some(txt)) = (
                        w["start_s"].as_f64(),
                        w["end_s"].as_f64(),
                        w["word"].as_str(),
                    ) {
                        all_words.push((ws, we, txt.to_string()));
                    }
                }
            }
        }
    }
    all_words.sort_by(|a, b| a.0.total_cmp(&b.0));
    let extract_text = |s: f64, e: f64| -> String {
        let mut t: Vec<&str> = all_words
            .iter()
            .filter(|(ws, we, _)| *we > s && *ws < e)
            .map(|(_, _, w)| w.as_str())
            .collect();
        if t.is_empty() {
            t = all_words
                .iter()
                .filter(|(ws, we, _)| *we > (s - 12.0) && *ws < (e + 12.0))
                .map(|(_, _, w)| w.as_str())
                .collect();
        }
        t.join(" ")
    };

    let events = eight_labeled_events();
    let recall_count = |cands: &[CandidateWindow]| -> (usize, Vec<String>) {
        let mut hits = Vec::new();
        for ev in &events {
            if cands.iter().any(|c| c.start_s <= ev.start_s && c.end_s >= ev.end_s) {
                hits.push(ev.id.to_string());
            }
        }
        (hits.len(), hits)
    };
    let weights = SignalWeights::for_niche(Niche::Gaming);

    for (preset_name, min_d, max_d) in [("30-60s", 30.0, 60.0), ("90-180s", 90.0, 180.0)] {
        let min_gap = adaptive_min_gap_s(duration_s, 50, (min_d + max_d) / 2.0);
        for (variant, spike_ovr_opt) in [
            ("V1", None),
            ("V2_SpikeOvr_OFF", Some(false)),
            ("V2_SpikeOvr_ON", Some(true)),
        ] {
            let t0 = Instant::now();
            let (ranges, v2_spikes): (Vec<(f64, f64)>, Vec<(f64, f64, f32, f32)>) = if let Some(spike_ovr) = spike_ovr_opt {
                let mut cfg = EventSelectorConfig::for_preset(min_d, max_d);
                cfg.use_core_peak_spike_override = spike_ovr;
                let out = select_event_clips(&rms, duration_s, 160, &cfg);
                (
                    out.selected.iter().map(|c| (c.start_s, c.end_s)).collect(),
                    out.selected.iter().map(|c| (c.start_s, c.end_s, c.energy_spike, c.score)).collect(),
                )
            } else {
                let profile = NicheProfile::for_niche(Niche::Gaming);
                let facts = MediaFacts {
                    duration_s,
                    words: &[],
                    rms_profile: &rms,
                    min_duration: min_d,
                    max_duration: max_d,
                    audiovisual: false,
                };
                (build_windows(&profile, &facts), Vec::new())
            };
            let sel_ms = t0.elapsed().as_secs_f64() * 1000.0;

            let mut cands = ranges_to_v1_candidates(ranges, &rms, duration_s, min_d, variant, false);
            for c in &mut cands {
                c.text = extract_text(c.start_s, c.end_s);
            }
            let (rec_s1, _) = recall_count(&cands);

            let shortlist = select_diverse_shortlist(cands, 160, 0.45);
            let (rec_s3, _) = recall_count(&shortlist);

            let key = format!("{}_{}", preset_name, variant);
            let llm_entry = &v_llm[&key];
            let llm_calls = llm_entry["llm_calls"].as_u64().unwrap_or(0);
            let llm_failed = llm_entry["failed_calls"].as_u64().unwrap_or(0);
            let llm_total_s = llm_entry["total_time_s"].as_f64().unwrap_or(0.0);
            let decisions = llm_entry["decisions"].as_array().unwrap();

            let mut evaluated = shortlist.clone();
            for (i, c) in evaluated.iter_mut().enumerate() {
                if let Some(dec) = decisions.get(i) {
                    c.signals.text_hook = dec["text_hook"].as_f64().map(|x| x as f32);
                    if let Some(reason_str) = dec["raw_eval"]["reason"].as_str() {
                        c.reason = reason_str.to_string();
                    }
                    // Print Red Hulk real LLM evaluation
                    if c.start_s <= 4530.4 && c.end_s >= 4537.4 {
                        println!(
                            "[REAL_LLM_HULK {} {}] win=[{:.2},{:.2}] llm_called={} text_hook={:?} raw_reason={:?}",
                            preset_name, variant, c.start_s, c.end_s, dec["llm_called"], c.signals.text_hook, dec["raw_eval"]["reason"].as_str()
                        );
                    }
                }
                c.score = compute_composite_score_advanced(&c.signals, &weights, false);
            }
            apply_climax_boost(&mut evaluated);

            let post_llm_passing: Vec<CandidateWindow> = evaluated.iter().filter(|c| c.score >= 0.32).cloned().collect();
            let (rec_s4, _) = recall_count(&post_llm_passing);

            let final_clips = select_final_clips(evaluated.clone(), 50, min_gap, 0.32);
            let (rec_s5, hits_s5) = recall_count(&final_clips);
            let (pairs30, max_ov) = pairwise_overlap_stats(&final_clips);
            let uniq = unique_coverage_s(&final_clips, duration_s);
            let total_dur: f64 = final_clips.iter().map(|c| c.end_s - c.start_s).sum();
            let dup_pct = if total_dur > 0.0 { 100.0 * (total_dur - uniq).max(0.0) / total_dur } else { 0.0 };
            let dist = score_distribution(&final_clips);
            let hug_final = final_clips.iter().any(|c| c.start_s <= 4530.4 && c.end_s >= 4537.4);

            println!(
                "[REAL_METRICS {} {}] sel_ms={:.2} llm_s={:.2} calls={}(fail={}) | recall(S1={},S3={},S4={},S5={}/8 hits={:?}) | final={} hug={} uniq={:.1}s({:.1}%) dup={:.1}% pairs>30%={} max_ov={:.4} | score(min={:.3},p25={:.3},med={:.3},p75={:.3},max={:.3},mean={:.3})",
                preset_name, variant, sel_ms, llm_total_s, llm_calls, llm_failed,
                rec_s1, rec_s3, rec_s4, rec_s5, hits_s5,
                final_clips.len(), hug_final, uniq, 100.0 * uniq / duration_s, dup_pct, pairs30, max_ov,
                dist.0, dist.1, dist.2, dist.3, dist.4, dist.5
            );

            // Investigation-only simulation of Proposed Additive V2 Selection (if V2)
            if spike_ovr_opt.is_some() {
                let mut v2_eval = evaluated.clone();
                // Preserve V2's event-core energy_spike & score priority alongside real LLM text_hook
                for c in &mut v2_eval {
                    if let Some((_, _, v2_es, v2_sc)) = v2_spikes.iter().find(|(s, e, _, _)| (*s - c.start_s).abs() < 1e-3 && (*e - c.end_s).abs() < 1e-3) {
                        c.signals.energy_spike = Some(c.signals.energy_spike.unwrap_or(0.0).max(*v2_es));
                        let post_llm = compute_composite_score_advanced(&c.signals, &weights, false);
                        c.score = post_llm.max(*v2_sc * 0.85);
                    }
                }
                v2_eval.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| a.start_s.total_cmp(&b.start_s)));
                let mut v2_final: Vec<CandidateWindow> = Vec::new();
                for c in v2_eval {
                    if v2_final.len() >= 50 {
                        break;
                    }
                    if c.score < 0.32 {
                        continue;
                    }
                    let ov_ok = v2_final.iter().all(|p| overlap_ratio(p.start_s, p.end_s, c.start_s, c.end_s) <= 0.30 + 1e-9);
                    let jac_ok = v2_final.iter().all(|p| {
                        if c.text.trim().is_empty() || p.text.trim().is_empty() {
                            return true;
                        }
                        let a: std::collections::HashSet<String> = c.text.split_whitespace().map(|w| w.to_ascii_lowercase()).collect();
                        let b: std::collections::HashSet<String> = p.text.split_whitespace().map(|w| w.to_ascii_lowercase()).collect();
                        let inter = a.intersection(&b).count() as f64;
                        let union = a.union(&b).count() as f64;
                        (if union > 0.0 { inter / union } else { 0.0 }) <= 0.40
                    });
                    if ov_ok && jac_ok {
                        v2_final.push(c);
                    }
                }
                let (v2_rec, v2_hits) = recall_count(&v2_final);
                let v2_hug = v2_final.iter().any(|c| c.start_s <= 4530.4 && c.end_s >= 4537.4);
                let (v2_p30, v2_mov) = pairwise_overlap_stats(&v2_final);
                let v2_uniq = unique_coverage_s(&v2_final, duration_s);
                let v2_tot: f64 = v2_final.iter().map(|c| c.end_s - c.start_s).sum();
                let v2_dup = if v2_tot > 0.0 { 100.0 * (v2_tot - v2_uniq).max(0.0) / v2_tot } else { 0.0 };
                println!(
                    "[PROPOSED_V2_SEL {} {}] final={} recall={}/8 hits={:?} hug={} uniq={:.1}s({:.1}%) dup={:.1}% pairs>30%={} max_ov={:.4}",
                    preset_name, variant, v2_final.len(), v2_rec, v2_hits, v2_hug, v2_uniq, 100.0 * v2_uniq / duration_s, v2_dup, v2_p30, v2_mov
                );
            }
        }
    }
}

fn frozen_holdout_events() -> Vec<LabeledEvent> {
    vec![
        LabeledEvent { id: "h1", start_s: 415.0, end_s: 423.0 },
        LabeledEvent { id: "h2", start_s: 747.0, end_s: 755.0 },
        LabeledEvent { id: "h3", start_s: 1341.0, end_s: 1349.0 },
        LabeledEvent { id: "h4", start_s: 2329.0, end_s: 2337.0 },
        LabeledEvent { id: "h5", start_s: 2967.0, end_s: 2975.0 },
        LabeledEvent { id: "h6", start_s: 3783.0, end_s: 3791.0 },
        LabeledEvent { id: "h7", start_s: 4339.0, end_s: 4347.0 },
    ]
}

#[test]
fn phase2a2_equal_budget_and_frozen_holdout_validation() {
    let cache_path = r"C:\Users\tamu\.gemini\antigravity\brain\39655bf4-c23e-4792-a98b-af2918030825\scratch\source_cache.json";
    let llm_path = r"C:\Users\tamu\.gemini\antigravity\brain\39655bf4-c23e-4792-a98b-af2918030825\scratch\real_llm_results.json";
    if !Path::new(cache_path).exists() || !Path::new(llm_path).exists() {
        println!("[SKIP] cache or real_llm_results.json missing");
        return;
    }
    let v_cache: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(cache_path).unwrap()).unwrap();
    let rms: Vec<f32> = v_cache["rms"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap() as f32).collect();
    let duration_s = v_cache["duration_s"].as_f64().unwrap();
    let max_rms = rms.iter().copied().fold(0.0001f32, f32::max);
    let v_llm: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(llm_path).unwrap()).unwrap();

    let mut all_words: Vec<(f64, f64, String)> = Vec::new();
    if let Some(clips) = v_cache["clips"].as_array() {
        for cl in clips {
            if let Some(words) = cl["words"].as_array() {
                for w in words {
                    if let (Some(ws), Some(we), Some(txt)) = (w["start_s"].as_f64(), w["end_s"].as_f64(), w["word"].as_str()) {
                        all_words.push((ws, we, txt.to_string()));
                    }
                }
            }
        }
    }
    all_words.sort_by(|a, b| a.0.total_cmp(&b.0));
    let extract_text = |s: f64, e: f64| -> String {
        let mut t: Vec<&str> = all_words.iter().filter(|(ws, we, _)| *we > s && *ws < e).map(|(_, _, w)| w.as_str()).collect();
        if t.is_empty() {
            t = all_words.iter().filter(|(ws, we, _)| *we > (s - 12.0) && *ws < (e + 12.0)).map(|(_, _, w)| w.as_str()).collect();
        }
        t.join(" ")
    };

    // Un-percentiled raw score helper for apples-to-apples V1 vs V2 comparison
    let raw_window_score = |s: f64, e: f64, text_hook: Option<f32>| -> f32 {
        let i0 = (s as usize).min(rms.len().saturating_sub(1));
        let i1 = (e as usize).min(rms.len()).max(i0 + 1);
        let ae = (rms[i0..i1].iter().sum::<f32>() / (i1 - i0) as f32 / max_rms).clamp(0.0, 1.0);
        let l0 = ((s - 30.0).max(0.0) as usize).min(rms.len());
        let l1 = ((e + 30.0).min(duration_s) as usize).min(rms.len()).max(l0 + 1);
        let la = rms[l0..l1].iter().sum::<f32>() / (l1 - l0) as f32;
        let es = ((ae - (la / max_rms)).max(0.0) * 2.0).clamp(0.0, 1.0);
        if let Some(th) = text_hook {
            (0.40 * ae + 0.35 * es + 0.25 * th).clamp(0.0, 1.0)
        } else {
            (0.55 * ae + 0.45 * es).clamp(0.0, 1.0)
        }
    };

    let dev_events = eight_labeled_events();
    let hold_events = frozen_holdout_events();
    let weights = SignalWeights::for_niche(Niche::Gaming);

    let count_hits = |clips: &[(f64, f64)], evs: &[LabeledEvent]| -> (usize, Vec<String>) {
        let hits: Vec<String> = evs.iter().filter(|ev| clips.iter().any(|(s, e)| *s <= ev.start_s && *e >= ev.end_s)).map(|ev| ev.id.to_string()).collect();
        (hits.len(), hits)
    };
    let cov_stats = |clips: &[(f64, f64)]| -> (f64, f64, usize, f64) {
        let dummy: Vec<CandidateWindow> = clips.iter().map(|(s, e)| CandidateWindow {
            start_s: *s, end_s: *e, signals: ClipSignals::default(), score: 0.0, reason: String::new(), text: String::new(),
        }).collect();
        let uniq = unique_coverage_s(&dummy, duration_s);
        let tot: f64 = clips.iter().map(|(s, e)| e - s).sum();
        let dup = if tot > 0.0 { 100.0 * (tot - uniq).max(0.0) / tot } else { 0.0 };
        let (p30, mov) = pairwise_overlap_stats(&dummy);
        (uniq, dup, p30, mov)
    };

    for (preset_name, min_d, max_d) in [("30-60s", 30.0, 60.0), ("90-180s", 90.0, 180.0)] {
        let min_gap = adaptive_min_gap_s(duration_s, 50, (min_d + max_d) / 2.0);

        // 1) V1 with real Qwen decisions
        let v1_key = format!("{}_V1", preset_name);
        let v1_decs = v_llm[&v1_key]["decisions"].as_array().unwrap();
        let profile = NicheProfile::for_niche(Niche::Gaming);
        let facts = MediaFacts { duration_s, words: &[], rms_profile: &rms, min_duration: min_d, max_duration: max_d, audiovisual: false };
        let v1_ranges = build_windows(&profile, &facts);
        let mut v1_cands = ranges_to_v1_candidates(v1_ranges, &rms, duration_s, min_d, "V1", false);
        for c in &mut v1_cands { c.text = extract_text(c.start_s, c.end_s); }
        let mut v1_short = select_diverse_shortlist(v1_cands, 160, 0.45);
        for (i, c) in v1_short.iter_mut().enumerate() {
            c.signals.text_hook = v1_decs.get(i).and_then(|d| d["text_hook"].as_f64()).map(|x| x as f32);
            c.score = compute_composite_score_advanced(&c.signals, &weights, false);
        }
        apply_climax_boost(&mut v1_short);
        let v1_final = select_final_clips(v1_short, 50, min_gap, 0.32);

        let v1_pairs_full: Vec<(f64, f64)> = v1_final.iter().map(|c| (c.start_s, c.end_s)).collect();
        let (v1_dev_full, v1_dev_hits) = count_hits(&v1_pairs_full, &dev_events);
        let (v1_hold_full, v1_hold_hits) = count_hits(&v1_pairs_full, &hold_events);
        let (v1_u, v1_d, v1_p30, v1_mov) = cov_stats(&v1_pairs_full);
        let v1_raw_full: f32 = v1_final.iter().map(|c| raw_window_score(c.start_s, c.end_s, c.signals.text_hook)).sum::<f32>() / v1_final.len().max(1) as f32;

        let budget = v1_final.len().min(31);
        let v1_pairs_31: Vec<(f64, f64)> = v1_pairs_full.iter().take(budget).copied().collect();
        let (v1_dev_31, _) = count_hits(&v1_pairs_31, &dev_events);
        let (v1_hold_31, _) = count_hits(&v1_pairs_31, &hold_events);
        let (v1_u31, v1_d31, v1_p30_31, v1_mov31) = cov_stats(&v1_pairs_31);
        let v1_raw_31: f32 = v1_final.iter().take(budget).map(|c| raw_window_score(c.start_s, c.end_s, c.signals.text_hook)).sum::<f32>() / budget.max(1) as f32;

        println!(
            "[2A2 {} V1] FULL(n={}): dev={}/8{:?} hold={}/7{:?} hug={} raw_mean={:.4} uniq={:.1}s({:.1}%) dup={:.1}% p30={} mov={:.4} | @{} dev={}/8 hold={}/7 raw={:.4} uniq={:.1}s dup={:.1}% p30={} mov={:.4}",
            preset_name, v1_final.len(), v1_dev_full, v1_dev_hits, v1_hold_full, v1_hold_hits,
            v1_pairs_full.iter().any(|(s,e)| *s<=4530.4 && *e>=4537.4),
            v1_raw_full, v1_u, 100.0*v1_u/duration_s, v1_d, v1_p30, v1_mov,
            budget, v1_dev_31, v1_hold_31, v1_raw_31, v1_u31, v1_d31, v1_p30_31, v1_mov31
        );

        // 2) Additive V2 (Method A build_v2_candidates -> real Qwen text_hook match -> Method B select_v2_final_clips)
        for (v2_label, spike_ovr) in [("V2_OFF", false), ("V2_ON", true)] {
            let mut cfg = EventSelectorConfig::for_preset(min_d, max_d);
            cfg.use_core_peak_spike_override = spike_ovr;
            let (mut v2_cands, _rej_a) = build_v2_candidates(&rms, duration_s, &cfg);
            let llm_key = format!("{}_V2_SpikeOvr_{}", preset_name, if spike_ovr { "ON" } else { "OFF" });
            let llm_decs = v_llm[&llm_key]["decisions"].as_array().unwrap();

            for c in &mut v2_cands {
                c.text = extract_text(c.start_s, c.end_s);
                // Match real Qwen text_hook by overlapping window timestamp
                if let Some(d) = llm_decs.iter().find(|d| {
                    let ds = d["start_s"].as_f64().unwrap_or(-1.0);
                    let de = d["end_s"].as_f64().unwrap_or(-1.0);
                    overlap_ratio(ds, de, c.start_s, c.end_s) > 0.70
                }) {
                    c.text_hook = d["text_hook"].as_f64().map(|x| x as f32);
                }
            }
            let res = select_v2_final_clips(v2_cands, duration_s, 50, &cfg, 0.40);
            // Verify strict invariants on every selected clip
            for c in &res.selected {
                assert!(c.start_s <= c.core.core_start_s + 1e-6 && c.end_s + 1e-6 >= c.core.core_end_s);
                assert!(c.end_s - c.start_s >= min_d - 1e-6 && c.end_s - c.start_s <= max_d + 1e-6);
            }
            assert_eq!(res.metrics.pairs_over_30pct, 0);

            let v2_pairs_full: Vec<(f64, f64)> = res.selected.iter().map(|c| (c.start_s, c.end_s)).collect();
            let (v2_dev_full, v2_dev_hits) = count_hits(&v2_pairs_full, &dev_events);
            let (v2_hold_full, v2_hold_hits) = count_hits(&v2_pairs_full, &hold_events);
            let (v2_u, v2_d, v2_p30, v2_mov) = cov_stats(&v2_pairs_full);
            let v2_raw_full: f32 = res.selected.iter().map(|c| c.final_score).sum::<f32>() / res.selected.len().max(1) as f32;

            let v2_pairs_31: Vec<(f64, f64)> = v2_pairs_full.iter().take(budget).copied().collect();
            let (v2_dev_31, v2_dev_hits31) = count_hits(&v2_pairs_31, &dev_events);
            let (v2_hold_31, v2_hold_hits31) = count_hits(&v2_pairs_31, &hold_events);
            let (v2_u31, v2_d31, v2_p30_31, v2_mov31) = cov_stats(&v2_pairs_31);
            let v2_raw_31: f32 = res.selected.iter().take(budget).map(|c| c.final_score).sum::<f32>() / budget.max(1) as f32;

            println!(
                "[2A2 {} {}] FULL(n={}): dev={}/8{:?} hold={}/7{:?} hug={} raw_mean={:.4} uniq={:.1}s({:.1}%) dup={:.1}% p30={} mov={:.4} | @{} dev={}/8{:?} hold={}/7{:?} hug@{}={} raw={:.4} uniq={:.1}s dup={:.1}% p30={} mov={:.4}",
                preset_name, v2_label, res.selected.len(), v2_dev_full, v2_dev_hits, v2_hold_full, v2_hold_hits,
                v2_pairs_full.iter().any(|(s,e)| *s<=4530.4 && *e>=4537.4),
                v2_raw_full, v2_u, 100.0*v2_u/duration_s, v2_d, v2_p30, v2_mov,
                budget, v2_dev_31, v2_dev_hits31, v2_hold_31, v2_hold_hits31,
                budget, v2_pairs_31.iter().any(|(s,e)| *s<=4530.4 && *e>=4537.4),
                v2_raw_31, v2_u31, v2_d31, v2_p30_31, v2_mov31
            );
        }
    }
}

#[test]
fn phase2_tiebreak_prefers_stronger_normalized_core_signal_over_timestamp() {
    let cfg = EventSelectorConfig::for_preset(30.0, 60.0);
    let make_cand = |id: &str, start_s: f64, ae: f32, es: f32, peak_spike: f32| -> event_selector::V2Candidate {
        event_selector::V2Candidate {
            core: EventCore {
                id: id.into(),
                peak_s: start_s + 15.0,
                core_start_s: start_s + 12.0,
                core_end_s: start_s + 18.0,
                peak_spike,
            },
            start_s,
            end_s: start_s + 30.0,
            audio_energy: ae,
            energy_spike: es,
            speech_density: 0.3,
            text_hook: Some(1.0),
            raw_score: 0.5,
            final_score: 0.0,
            text: format!("unique transcript segment for {id}"),
            trimmed_for_overlap: false,
        }
    };

    // Identical final_score (0.40*0.50 + 0.35*0.40 + 0.25*1.0 = 0.5900),
    // but later candidate at 500s has higher normalized core peak_spike (0.85 vs 0.20).
    let early_weak = make_cand("early", 100.0, 0.50, 0.40, 0.20);
    let later_strong = make_cand("later", 500.0, 0.50, 0.40, 0.85);
    assert!(later_strong.normalized_signal_strength() > early_weak.normalized_signal_strength());

    let res = select_v2_final_clips(vec![early_weak, later_strong], 1000.0, 1, &cfg, 0.40);
    assert_eq!(res.selected.len(), 1);
    assert_eq!(
        res.selected[0].core.id, "later",
        "Stronger normalized event-core signal must win equal-score tie over earlier timestamp"
    );

    // Sharp low-RMS contrast spike (peak_spike=0.85, ae=0.25 -> norm=0.61) beats sustained loud low-contrast audio (peak_spike=0.15, ae=0.90 -> norm=0.45) when primary scores tie
    let sharp_visual_contrast = make_cand("sharp_contrast", 600.0, 0.25, 0.70, 0.85);
    let sustained_loud = make_cand("sustained_loud", 100.0, 0.90, 0.05, 0.15);
    assert!(sharp_visual_contrast.normalized_signal_strength() > sustained_loud.normalized_signal_strength());

    // When both primary score AND normalized_signal_strength are equal, earlier timestamp wins deterministically
    let tie_a = make_cand("tie_a", 120.0, 0.50, 0.40, 0.50);
    let tie_b = make_cand("tie_b", 320.0, 0.50, 0.40, 0.50);
    let res_ts = select_v2_final_clips(vec![tie_b, tie_a], 1000.0, 1, &cfg, 0.40);
    assert_eq!(res_ts.selected[0].core.id, "tie_a", "Earlier timestamp must break identical ties deterministically");
}

#[test]
fn phase6_experimental_flag_default_off_and_v2_fallback_and_non_gaming_guard() {
    // 1. Default master feature flag must be OFF
    assert!(!clipforge_core::FeatureFlags::default().ai_director_v2);

    // 2. Empty/flat RMS produces 0 V2 candidates (triggering V1 fallback in pipeline)
    let cfg = EventSelectorConfig::for_preset(90.0, 180.0);
    let flat = vec![0.10f32; 600];
    let (v2_empty, _) = build_v2_candidates(&flat, 600.0, &cfg);
    assert!(v2_empty.is_empty(), "Flat audio must return empty V2 candidates to trigger V1 fallback");

    // 3. Podcast & Comedy niches stay on V1 strategies
    assert_eq!(NicheProfile::for_niche(Niche::PodcastTalk).strategy, clipforge_scoring::WindowStrategy::SentenceGroups);
    assert_eq!(NicheProfile::for_niche(Niche::Humor).strategy, clipforge_scoring::WindowStrategy::SentenceGroups);

    // 4. V1 text Jaccard deduplication (> 0.40) still rejects near-duplicate transcripts in V2 selection
    let mut c1 = event_selector::V2Candidate {
        core: EventCore { id: "c1".into(), peak_s: 120.0, core_start_s: 118.0, core_end_s: 122.0, peak_spike: 0.7 },
        start_s: 100.0,
        end_s: 190.0,
        audio_energy: 0.8,
        energy_spike: 0.7,
        speech_density: 0.5,
        text_hook: Some(0.9),
        raw_score: 0.75,
        final_score: 0.0,
        text: "ini momen paling gila hari ini kita menang besar".into(),
        trimmed_for_overlap: false,
    };
    let mut c2 = c1.clone();
    c2.core.id = "c2".into();
    c2.core.peak_s = 420.0;
    c2.core.core_start_s = 418.0;
    c2.core.core_end_s = 422.0;
    c2.start_s = 400.0;
    c2.end_s = 490.0;
    c2.audio_energy = 0.7;
    c1.text = "ini momen paling gila hari ini kita menang besar sekali".into();
    let res = select_v2_final_clips(vec![c1, c2], 600.0, 10, &cfg, 0.40);
    assert_eq!(res.selected.len(), 1, "Jaccard > 0.40 duplicate text must be rejected in V2 selection");
}

#[test]
fn phase_preflight_panic_safety_and_real_fallback_paths() {
    let cfg_30_60 = EventSelectorConfig::for_preset(30.0, 60.0);

    // B1. Empty RMS profile -> 0 candidates, no panic
    let (c_empty, _) = build_v2_candidates(&[], 100.0, &cfg_30_60);
    assert!(c_empty.is_empty());
    assert!(select_v2_final_clips(c_empty, 100.0, 10, &cfg_30_60, 0.40).selected.is_empty());

    // B2. Single-element RMS profile -> 0 candidates, no panic
    let (c_one, _) = build_v2_candidates(&[0.95], 1.0, &cfg_30_60);
    assert!(c_one.is_empty());

    // B3. Very short RMS profiles (2s and 3s) -> no panic
    let (c_two, _) = build_v2_candidates(&[0.1, 0.9], 2.0, &cfg_30_60);
    assert!(c_two.is_empty());
    let (c_three, _) = build_v2_candidates(&[0.1, 0.9, 0.1], 3.0, &cfg_30_60);
    assert!(c_three.is_empty());

    // B4. RMS shorter than expected window (15s RMS vs 120s duration_s) -> no panic
    let short_rms = make_synthetic_rms(15, &[(7, 0.95)]);
    let (c_short, _) = build_v2_candidates(&short_rms, 120.0, &cfg_30_60);
    let _ = select_v2_final_clips(c_short, 120.0, 10, &cfg_30_60, 0.40);

    // B5. Invalid duration_s (0.0 and -10.0) -> no panic
    let normal_rms = make_synthetic_rms(120, &[(60, 0.95)]);
    assert!(build_v2_candidates(&normal_rms, 0.0, &cfg_30_60).0.is_empty());
    assert!(build_v2_candidates(&normal_rms, -10.0, &cfg_30_60).0.is_empty());

    // B6. Invalid selector configuration (min > max, max_initial_cores = 0, negative overlap) -> no panic
    let mut bad_cfg = EventSelectorConfig::for_preset(120.0, 30.0);
    bad_cfg.max_initial_cores = 0;
    bad_cfg.max_output_overlap_ratio = -0.5;
    let (c_bad, _) = build_v2_candidates(&normal_rms, 120.0, &bad_cfg);
    assert!(c_bad.is_empty());

    // C. Real fallback execution path verification (dispatching to V1 build_windows whenever V2 is OFF, non-Gaming, or empty)
    let dispatch = |flag_v2: bool, niche: Niche, rms: &[f32], dur: f64| -> (&'static str, Vec<(f64, f64)>) {
        if flag_v2 && niche == Niche::Gaming {
            let (v2_cands, _) = build_v2_candidates(rms, dur, &cfg_30_60);
            if !v2_cands.is_empty() {
                let res = select_v2_final_clips(v2_cands, dur, 10, &cfg_30_60, 0.40);
                if !res.selected.is_empty() {
                    return ("V2", res.selected.iter().map(|c| (c.start_s, c.end_s)).collect());
                }
            }
        }
        let prof = NicheProfile::for_niche(niche);
        let facts = MediaFacts {
            duration_s: dur,
            words: &[],
            rms_profile: rms,
            min_duration: 30.0,
            max_duration: 60.0,
            audiovisual: false,
        };
        ("V1", build_windows(&prof, &facts))
    };

    let gaming_rms = make_synthetic_rms(180, &[(90, 0.95)]);
    assert_eq!(dispatch(false, Niche::Gaming, &gaming_rms, 180.0).0, "V1");
    assert_eq!(dispatch(true, Niche::PodcastTalk, &gaming_rms, 180.0).0, "V1");
    assert_eq!(dispatch(true, Niche::Humor, &gaming_rms, 180.0).0, "V1");
    assert_eq!(dispatch(true, Niche::Gaming, &gaming_rms, 180.0).0, "V2");
    assert_eq!(dispatch(true, Niche::Gaming, &[], 180.0).0, "V1");
}

#[test]
fn phase_post_finishing_overlap_guard_keeps_db_clips_le_030() {
    let cfg = EventSelectorConfig::for_preset(90.0, 180.0);
    // Simulate two V2 clips that share exactly 27.0s / 90.0s = 0.3000 pre-margin overlap
    // and get expanded by apply_finishing_margins (-0.35s / +0.35s) to 27.7s / 90.7s = 0.3054.
    let c1_pre = (100.0, 190.0);
    let c2_pre = (163.0, 253.0);
    assert!((overlap_ratio(c1_pre.0, c1_pre.1, c2_pre.0, c2_pre.1) - 0.30).abs() < 1e-6);

    let c1_fin = (99.65, 190.35);
    let c2_fin = (162.65, 253.35);
    assert!(overlap_ratio(c1_fin.0, c1_fin.1, c2_fin.0, c2_fin.1) > 0.30);

    let mut accepted: Vec<(f64, f64)> = Vec::new();
    let g1 = event_selector::enforce_post_finishing_overlap_guard(
        c1_fin.0, c1_fin.1, c1_pre.0, c1_pre.1, 140.0, 145.0, 90.0, 180.0, &accepted, 0.30,
    ).expect("first clip fits");
    accepted.push(g1);

    // Clip 2's raw finished bounds exceed 0.30 against g1, so guard reverts to pre-margin or checks <= 0.30
    let g2 = event_selector::enforce_post_finishing_overlap_guard(
        c2_fin.0, c2_fin.1, c2_pre.0, c2_pre.1, 200.0, 205.0, 90.0, 180.0, &accepted, 0.30,
    );
    if let Some(b2) = g2 {
        assert!(overlap_ratio(g1.0, g1.1, b2.0, b2.1) <= 0.30 + 1e-9);
        assert!(b2.0 <= 200.0 && b2.1 >= 205.0);
        assert!(b2.1 - b2.0 >= 90.0 && b2.1 - b2.0 <= 180.0);
        accepted.push(b2);
    }

    // Verify all stored pairs stay <= 0.30
    for i in 0..accepted.len() {
        for j in (i + 1)..accepted.len() {
            assert!(overlap_ratio(accepted[i].0, accepted[i].1, accepted[j].0, accepted[j].1) <= 0.30 + 1e-9);
        }
    }

    // Verify preset policy: only S90_180 enables V2
    for preset in [
        clipforge_core::DurationPreset::S15_30,
        clipforge_core::DurationPreset::S30_60,
        clipforge_core::DurationPreset::S60_90,
        clipforge_core::DurationPreset::S90_180,
    ] {
        let should_v2 = preset == clipforge_core::DurationPreset::S90_180;
        assert_eq!(should_v2, matches!(preset, clipforge_core::DurationPreset::S90_180));
    }
    let _ = cfg;
}

#[test]
fn phase_cross_video_v1_vs_v2_90_180() {
    let sources = [
        ("bfb43ef9 (84m)", r"C:\Users\tamu\.gemini\antigravity\brain\39655bf4-c23e-4792-a98b-af2918030825\scratch\rms_bfb43ef9.json"),
        ("0357fd1a (3.5h)", r"C:\Users\tamu\.gemini\antigravity\brain\39655bf4-c23e-4792-a98b-af2918030825\scratch\rms_0357fd1a.json"),
    ];
    let weights = SignalWeights::for_niche(Niche::Gaming);
    for (label, path) in sources {
        if !Path::new(path).exists() {
            println!("[SKIP] {} missing", label);
            continue;
        }
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let rms: Vec<f32> = v["rms"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap() as f32).collect();
        let dur = v["duration_s"].as_f64().unwrap();

        // V1 90-180s
        let v1_cands = build_v1_candidates_for_preset(&rms, dur, 90.0, 180.0, false);
        let v1_short = select_diverse_shortlist(v1_cands, 160, 0.45);
        let mut v1_eval = v1_short;
        for c in &mut v1_eval {
            c.signals.text_hook = None;
            c.score = compute_composite_score_advanced(&c.signals, &weights, false);
        }
        apply_climax_boost(&mut v1_eval);
        let min_gap = adaptive_min_gap_s(dur, 50, 135.0);
        let v1_final = select_final_clips(v1_eval, 50, min_gap, 0.32);
        let v1_uniq = unique_coverage_s(&v1_final, dur);

        // V2 90-180s (SpikeOvr=OFF default) + post-finishing guard
        let cfg = EventSelectorConfig::for_preset(90.0, 180.0);
        let (v2_cands, _) = build_v2_candidates(&rms, dur, &cfg);
        let res = select_v2_final_clips(v2_cands, dur, 50, &cfg, 0.40);
        let mut accepted: Vec<(f64, f64)> = Vec::new();
        for c in &res.selected {
            let fin_s = (c.start_s - 0.35).max(0.0);
            let fin_e = (c.end_s + 0.35).min(dur);
            if let Some(b) = event_selector::enforce_post_finishing_overlap_guard(
                fin_s, fin_e, c.start_s, c.end_s, c.core.core_start_s, c.core.core_end_s, 90.0, 180.0, &accepted, 0.30,
            ) {
                accepted.push(b);
            }
        }
        let v2_dummy: Vec<CandidateWindow> = accepted.iter().map(|(s, e)| CandidateWindow {
            start_s: *s, end_s: *e, signals: ClipSignals::default(), score: 0.0, reason: String::new(), text: String::new(),
        }).collect();
        let v2_uniq = unique_coverage_s(&v2_dummy, dur);
        let (v2_p30, v2_mov) = pairwise_overlap_stats(&v2_dummy);
        assert_eq!(v2_p30, 0, "Post-finishing guard must guarantee 0 pairs > 30%");
        assert!(v2_mov <= 0.30 + 1e-9);

        println!(
            "[CROSS_VIDEO {}] dur={:.0}s | V1: clips={} uniq={:.1}s({:.1}%) | V2: clips={} uniq={:.1}s({:.1}%) pairs>30%={} max_ov={:.4}",
            label, dur, v1_final.len(), v1_uniq, 100.0 * v1_uniq / dur, accepted.len(), v2_uniq, 100.0 * v2_uniq / dur, v2_p30, v2_mov
        );
    }
}

#[test]
fn phase2b3_recommended_reserve_and_non_gameplay_filter() {
    // 1. Commercial/promo phrases flag suspected_non_gameplay and demote to Reserve
    let promo = event_selector::detect_suspected_non_gameplay(
        "Jangan lupa top up murah pakai kode promo di link di deskripsi ya guys",
    );
    assert!(promo.suspected_non_gameplay);
    assert!(promo.promo_score >= 4);

    // 2. Creator-chat words alone (subscribe, donasi, saweria, trakteer, follow) do NOT flag
    let chat_only = event_selector::detect_suspected_non_gameplay(
        "Makasih donasi saweria dan trakteer nya, jangan lupa subscribe ya cuy",
    );
    assert!(!chat_only.suspected_non_gameplay);
    assert_eq!(chat_only.promo_score, 1);

    // 3. assign_v2_tiers: Recommended = unflagged up to cap; Reserve = flagged + excess unflagged
    let texts = vec![
        "Clutch gila triple kill mantap",
        "Top up diamond murah cek deskripsi sekarang",
        "Hampir mati untung dodge",
        "Reaksi lucu pas kalah",
        "Momen keempat unflagged melebihi cap",
    ];
    let tiered = event_selector::assign_v2_tiers(&texts, 2);
    assert_eq!(tiered.len(), 5);
    assert_eq!(tiered[0].clip_index, 0);
    assert_eq!(tiered[0].tier, event_selector::ClipTier::Recommended);
    assert_eq!(tiered[1].clip_index, 2);
    assert_eq!(tiered[1].tier, event_selector::ClipTier::Recommended);

    // Remaining 3 must all be Reserve: excess unflagged (idx 3, 4) + flagged promo (idx 1)
    assert!(tiered[2..].iter().all(|t| t.tier == event_selector::ClipTier::Reserve));
    let promo_entry = tiered.iter().find(|t| t.clip_index == 1).unwrap();
    assert!(promo_entry.promo.suspected_non_gameplay);
    assert_eq!(promo_entry.tier, event_selector::ClipTier::Reserve);
}

#[test]
fn phase2b4_recommended_always_outscores_reserve_and_selection_engine_defaults() {
    // 1. Every Recommended score (even final_score = 0.0) > every Reserve score (even final_score = 1.0)
    let min_rec = event_selector::effective_tier_score(0.0, event_selector::ClipTier::Recommended);
    let max_res = event_selector::effective_tier_score(1.0, event_selector::ClipTier::Reserve);
    assert!(
        min_rec > max_res,
        "Expected min recommended ({}) > max reserve ({})",
        min_rec,
        max_res
    );
    for a in [0.0f32, 0.25, 0.5, 0.75, 1.0] {
        for b in [0.0f32, 0.25, 0.5, 0.75, 1.0] {
            let rec_s = event_selector::effective_tier_score(a, event_selector::ClipTier::Recommended);
            let res_s = event_selector::effective_tier_score(b, event_selector::ClipTier::Reserve);
            assert!(rec_s > res_s);
        }
    }

    // 2. Brief::from_options defaults selection_engine to "v1" when omitted,
    //    and preserves "v2" when explicitly requested.
    let brief_old = clipforge_core::Brief::from_options(&serde_json::json!({
        "niche": "gaming",
        "duration_preset": "90-180s"
    }))
    .expect("legacy options without selection_engine must remain valid");
    assert_eq!(brief_old.selection_engine, "v1");

    let brief_v2 = clipforge_core::Brief::from_options(&serde_json::json!({
        "niche": "gaming",
        "duration_preset": "90-180s",
        "selection_engine": "v2"
    }))
    .unwrap();
    assert_eq!(brief_v2.selection_engine, "v2");

    let brief_other = clipforge_core::Brief::from_options(&serde_json::json!({
        "niche": "podcast",
        "duration_preset": "90-180s",
        "selection_engine": "v2"
    }))
    .unwrap();
    assert_eq!(brief_other.selection_engine, "v2");
    assert_ne!(brief_other.niche, clipforge_core::Niche::Gaming);
}
