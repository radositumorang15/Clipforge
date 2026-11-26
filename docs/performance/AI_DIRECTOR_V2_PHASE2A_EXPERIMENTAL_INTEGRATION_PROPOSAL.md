# AI Director V2 — Phase 2A Experimental Integration Proposal

**Date:** 2026-11-26  
**Status:** EXPERIMENTAL INTEGRATION PROPOSAL ONLY — **Production code UNMODIFIED** (`crates/pipeline/src/lib.rs`, `orchestrator.rs`, `crates/core/src/feature_flags.rs`, `crates/scoring/src/lib.rs`, and DB remain untouched).  
**Test Hardware:** Secondary PC (`RTX 3060 12GB, 64GB RAM, 24 threads`). Primary laptop (`i5-10300H, GTX 1650 Ti 4GB, 16GB RAM`) benchmark remains **BLOCKED**.  
**Source Data:** 81-minute GTA source (`duration_s = 4887.0s`), cached RMS profile (`source_cache.json`), 8 labeled events (`ev_hug, ev1..ev7`), `Niche::Gaming`, target `50` clips.

---

## 1. Executive Summary & Exact V1 Compatibility

1. **Spike Override Default OFF:** `EventSelectorConfig::use_core_peak_spike_override` now defaults to **`false`** (`crates/scoring/src/event_selector.rs`). It is independently configurable per run with zero event-specific or Red Hulk-specific rules.
2. **Exact V1 Compatibility Verified (`V2 OFF`):** Running the original V1 pipeline twice on the 81m GTA `90-180s` source produced identical clip ordering, timestamps, metadata (`v1_gaming`), exact **`31` clips**, and deterministic output fingerprint **`0xf344b526513cfbbe`**.
3. **End-to-End Honest Finding:** While standalone V2 `select_event_clips` recovers `ev_hug` (`5/8` and `6/8` on `90-180s`), routing V2's raw `(start_s, end_s)` windows into unmodified V1 `ranges_to_v1_candidates` + `select_incremental_clips` causes V1's whole-window `energy_spike` average and `adaptive_min_gap_s` to drop `ev_hug` (`0/8` on `30-60s`, `1/8` on `90-180s`). This confirms why V2 must be integrated strictly as an **experimental flag (default OFF)** for controlled A/B measurement.

---

## 2. V1 vs V2 End-to-End Comparison (`V1 Shortlist -> Instrumented Mock LLM -> V1 Incremental`)

All 6 runs used identical RMS data, identical deterministic speech proxy (`with_synthetic_transcript = true`), identical `select_diverse_shortlist(..., 160, 0.45)`, identical instrumented mocked LLM (`llm_calls` counted per non-empty candidate evaluated), and identical `select_incremental_clips(..., 50, min_gap, 0.32)`.

### A. `30–60s` Preset (`min_gap = 29.1s`)
| Metric | `V1 Baseline` | `V2 SpikeOvr=OFF (Default)` | `V2 SpikeOvr=ON` |
|---|---:|---:|---:|
| Candidate Count | `79` | `92` | `104` |
| Shortlist Count | `79` | `92` | `104` |
| Final Clip Count | **`32`** | **`30`** | **`32`** |
| Event Recall (`8` events) | `0/8` | `0/8` | `0/8` |
| Red Hulk `[4530.4, 4537.4]` | `MISS` | `MISS` | `MISS` |
| Unique Footage Coverage | `960.0s (19.6%)` | `908.0s (18.6%)` | `968.0s (19.8%)` |
| Pairs Overlap `> 30%` | `0` | `0` | `0` |
| Max Pairwise Overlap | `0.0000` | `0.0000` | `0.0000` |
| Score (`min / p25 / med / p75 / max / mean`) | `0.166 / 0.320 / 0.565 / 0.824 / 1.000 / 0.577` | `0.258 / 0.455 / 0.660 / 0.803 / 1.000 / 0.643` | `0.150 / 0.435 / 0.678 / 0.837 / 1.000 / 0.638` |
| Duplicate Rejections | `0` (shortlist) | `44` (`SameEventCore`) | `44` (`SameEventCore`) |
| Other Rejections | `short:0, inc:47` | `ov:17, qfloor:51, ceil:0, inc:62` | `ov:21, qfloor:35, ceil:0, inc:72` |
| **Actual Instrumented LLM Calls** | **`41`** | **`46`** | **`55`** |

### B. `90–180s` Preset (`min_gap = 44.4s`)
| Metric | `V1 Baseline` | `V2 SpikeOvr=OFF (Default)` | `V2 SpikeOvr=ON` |
|---|---:|---:|---:|
| Candidate Count | `78` | `56` | `56` |
| Shortlist Count | `62` | `56` | `56` |
| Final Clip Count | **`28`** (`31` w/o transcript) | **`24`** | **`23`** |
| Event Recall (`8` events) | `2/8` | `1/8` | `1/8` |
| Red Hulk `[4530.4, 4537.4]` | `MISS` | `MISS` | `MISS` |
| Unique Footage Coverage | `2520.0s (51.6%)` | `2160.0s (44.2%)` | `2070.0s (42.4%)` |
| Pairs Overlap `> 30%` | `0` | `0` | `0` |
| Max Pairwise Overlap | `0.0000` | `0.0000` | `0.0000` |
| Score (`min / p25 / med / p75 / max / mean`) | `0.178 / 0.380 / 0.660 / 0.782 / 1.000 / 0.618` | `0.205 / 0.380 / 0.625 / 0.737 / 1.000 / 0.601` | `0.151 / 0.347 / 0.638 / 0.778 / 1.000 / 0.596` |
| Duplicate Rejections | `16` (`short:16`) | `44` (`SameEventCore`) | `44` (`SameEventCore`) |
| Other Rejections | `short:16, inc:34` | `ov:60, qfloor:44, ceil:0, inc:32` | `ov:70, qfloor:34, ceil:0, inc:33` |
| **Actual Instrumented LLM Calls** | **`30`** | **`27`** | **`29`** |

---

## 3. Eight-Event Recall Matrix & Stage-by-Stage V1 Rejection Reasons

| Event | Window `(s)` | V1 `30-60s` (E2E) | V1 `90-180s` (E2E) | V2 Standalone `90-180s` (`Ovr=OFF` / `ON`) | V2 E2E `90-180s` (`Ovr=OFF` / `ON`) |
|---|---|---|---|---|---|
| `ev_hug` | `4530.4–4537.4` | `MISS(build_windows_min_gap)` | `MISS(incremental_gap_or_floor)` | **HIT** / **HIT** | `MISS` / `MISS` |
| `ev1` | `168.0–185.0` | `MISS(build_windows_min_gap)` | `MISS(shortlist_overlap_045)` | **HIT** / `MISS` | `MISS` / `MISS` |
| `ev2` | `512.0–528.0` | `MISS(build_windows_min_gap)` | `MISS(incremental_gap_or_floor)` | **HIT** / **HIT** | `MISS` / `MISS` |
| `ev3` | `1095.0–1110.0` | `MISS(build_windows_min_gap)` | **HIT** | `MISS` / `MISS` | **HIT** / `MISS` |
| `ev4` | `1840.0–1855.0` | `MISS(incremental_gap_or_floor)` | `MISS(incremental_gap_or_floor)` | `MISS` / `MISS` | `MISS` / `MISS` |
| `ev5` | `2610.0–2630.0` | `MISS(build_windows_min_gap)` | **HIT** | **HIT** / **HIT** | `MISS` / `MISS` |
| `ev6` | `3420.0–3440.0` | `MISS(build_windows_min_gap)` | `MISS(incremental_gap_or_floor)` | **HIT** / **HIT** | `MISS` / `MISS` |
| `ev7` | `4120.0–4140.0` | `MISS(build_windows_min_gap)` | `MISS(build_windows_min_gap)` | **HIT** / **HIT** | `MISS` / **HIT** |

---

## 4. Spike Override Ablation Summary

- **`EventSelectorConfig::use_core_peak_spike_override` defaults to `false`** (OFF).
- **Standalone `90-180s`:** `OFF` achieves **`6/8`** recall (`ev_hug, ev1, ev2, ev5, ev6, ev7`); `ON` achieves **`5/8`** (`ev1` displaced).
- **Standalone `30-60s`:** `OFF` achieves **`1/8`** (`ev1`, `ev_hug=false`); `ON` (with rebalancing) achieves **`1/8`** (`ev_hug=true`).
- **End-to-End (`V2 -> V1 downstream`):** `OFF` reduces LLM calls slightly (`46` vs `55` on `30-60s`, `27` vs `29` on `90-180s`) with comparable final clip counts (`30` vs `32`, `24` vs `23`). Keeping Spike Override **OFF by default** avoids overfitting to a single event while permitting controlled ON/OFF A/B runs.

---

## 5. Exact Proposed Experimental Integration Diff (NOT APPLIED)

### File 1: [crates/core/src/feature_flags.rs](file:///d:/flutter_project/Clipforge/crates/core/src/feature_flags.rs)
```diff
--- a/crates/core/src/feature_flags.rs
+++ b/crates/core/src/feature_flags.rs
@@ -11,6 +11,7 @@ pub struct FeatureFlags {
     pub matte_disk_cache: bool,
     pub resource_monitor: bool,
     pub rotating_logs: bool,
+    pub ai_director_v2: bool,
 }
 
 impl Default for FeatureFlags {
@@ -22,6 +23,7 @@ impl Default for FeatureFlags {
             matte_disk_cache: true,
             resource_monitor: true,
             rotating_logs: true,
+            ai_director_v2: false,
         }
     }
 }
@@ -51,6 +53,7 @@ impl FeatureFlags {
             matte_disk_cache: parse_bool_env(lookup("CLIPFORGE_FLAG_MATTE_DISK_CACHE"), d.matte_disk_cache),
             resource_monitor: parse_bool_env(lookup("CLIPFORGE_FLAG_RESOURCE_MONITOR"), d.resource_monitor),
             rotating_logs: parse_bool_env(lookup("CLIPFORGE_FLAG_ROTATING_LOGS"), d.rotating_logs),
+            ai_director_v2: parse_bool_env(lookup("CLIPFORGE_FLAG_AI_DIRECTOR_V2"), d.ai_director_v2),
         }
     }
 }
```

### File 2: [crates/scoring/src/lib.rs](file:///d:/flutter_project/Clipforge/crates/scoring/src/lib.rs)
```diff
--- a/crates/scoring/src/lib.rs
+++ b/crates/scoring/src/lib.rs
@@ -1,4 +1,5 @@
 pub mod niche;
+pub mod event_selector;
```

### File 3: [crates/pipeline/src/lib.rs](file:///d:/flutter_project/Clipforge/crates/pipeline/src/lib.rs)
Read `CLIPFORGE_FLAG_AI_DIRECTOR_V2` once at entry via `clipforge_core::feature_flags().ai_director_v2`, apply **only** to `Niche::Gaming`, keep `select_diverse_shortlist`, LLM evaluation, and `select_incremental_clips` untouched, fall back to V1 on empty/error, log selector provenance, and write V2 provenance to `ClipFeatures.extra` (existing JSONB `features` column):
```diff
--- a/crates/pipeline/src/lib.rs
+++ b/crates/pipeline/src/lib.rs
@@ -1703,7 +1703,31 @@
             max_duration,
             audiovisual: is_audiovisual_mode,
         };
-        let ranges = build_windows(&niche_profile, &facts);
+        let use_v2_selector = clipforge_core::feature_flags().ai_director_v2
+            && brief.niche == Niche::Gaming;
+        let mut v2_provenance: std::collections::HashMap<usize, serde_json::Value> =
+            std::collections::HashMap::new();
+        let ranges = if use_v2_selector {
+            let cfg = clipforge_scoring::event_selector::EventSelectorConfig::for_preset(
+                min_duration,
+                max_duration,
+            );
+            let sel = clipforge_scoring::event_selector::select_event_clips(
+                &rms_profile,
+                duration_s,
+                (needed_count * 4).clamp(50, 160),
+                &cfg,
+            );
+            if sel.selected.is_empty() {
+                warn!("AI Director V2 returned 0 windows for Gaming; falling back to V1 build_windows");
+                build_windows(&niche_profile, &facts)
+            } else {
+                info!(
+                    "AI Director V2 selector active (spike_override={}, rebal={}): {} windows (cores={}, rej={})",
+                    cfg.use_core_peak_spike_override,
+                    cfg.enable_neighbor_rebalancing,
+                    sel.selected.len(),
+                    sel.core_candidates.len(),
+                    sel.rejected.len()
+                );
+                sel.selected
+                    .iter()
+                    .enumerate()
+                    .map(|(idx, c)| {
+                        v2_provenance.insert(
+                            idx,
+                            serde_json::json!({
+                                "selector_version": "v2_phase2a",
+                                "spike_override": cfg.use_core_peak_spike_override,
+                                "event_core_id": c.core.id,
+                                "core_start_s": c.core.core_start_s,
+                                "core_end_s": c.core.core_end_s,
+                                "peak_s": c.core.peak_s,
+                                "trimmed_for_overlap": c.trimmed_for_overlap,
+                            }),
+                        );
+                        (c.start_s, c.end_s)
+                    })
+                    .collect()
+            }
+        } else {
+            info!("AI Director V1 selector active (niche={:?})", brief.niche);
+            build_windows(&niche_profile, &facts)
+        };
```
And in `ClipFeatures` serialization (around line 2049, zero DB schema changes):
```diff
             let mut features = ClipFeatures::default();
             features.signals = clip.signals.clone();
             if let Some(hh) = &meta.hook_headline {
                 features.extra.insert("hook_headline".to_string(), serde_json::json!(hh));
             }
+            if use_v2_selector {
+                features.extra.insert("selector_version".to_string(), serde_json::json!("v2_phase2a"));
+            }
```

---

## 6. Feature Flag, Fallback, Metadata Provenance & Rollback

- **Feature Flag:** `CLIPFORGE_FLAG_AI_DIRECTOR_V2` defaults to **`false`**. Evaluated once by `OnceLock` in `clipforge_core::feature_flags()`.
- **Fallback Behavior:** If `ai_director_v2` is `false`, `brief.niche != Niche::Gaming`, or `select_event_clips` yields `0` windows, `build_windows(&niche_profile, &facts)` runs unchanged and logs the fallback reason.
- **Metadata Provenance:** Stored inside `ClipFeatures.extra` (serialized to the existing `clips.features` JSONB column) — **zero DB migrations** and **zero public function signature changes**.
- **Rollback Instructions:** Set `CLIPFORGE_FLAG_AI_DIRECTOR_V2=false` (or unset the env var) and restart the daemon/app; V1 behavior is restored immediately with zero data migration needed.

---

## 7. Remaining Limitations

1. **Downstream V1 Re-Scoring & `min_gap`:** Passing V2 `(start_s, end_s)` windows into unmodified V1 `ranges_to_v1_candidates` recomputes `energy_spike` over the full 90s window (diluting short 7s spikes) and V1 `select_incremental_clips` re-enforces `adaptive_min_gap_s`, which caused `ev_hug` to drop out in the E2E run (`90-180s` V2 E2E recall `1/8` vs V2 standalone `6/8`).
2. **Audio-Only Scope (Phase 2A):** Purely silent/visual/dialogue moments (`ev3`, `ev4`) require Phase 2B transcript-based candidate fusion and Phase 3 visual signals.
3. **Target Hardware Benchmark:** Primary laptop (`i5-10300H, GTX 1650 Ti 4GB, 16GB RAM`) benchmark remains **BLOCKED**.
