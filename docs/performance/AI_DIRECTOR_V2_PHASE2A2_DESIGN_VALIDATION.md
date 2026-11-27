# AI Director V2 — Phase 2A.2: Additive Selection Design & Validation Report

**Date:** 2026-11-26  
**Status:** **DESIGN AND EXPERIMENTATION ONLY — Production implementation is NOT authorized.**  
**Isolation Verified:** Zero modifications to `crates/pipeline/src/lib.rs`, `crates/scoring/src/lib.rs`, `crates/core/src/feature_flags.rs`, `orchestrator.rs`, or database schemas. `CLIPFORGE_FLAG_AI_DIRECTOR_V2=false`.  
**Test Hardware:** Secondary PC (`RTX 3060 12GB, 64GB RAM, 24 threads`). Primary laptop (`i5-10300H, GTX 1650 Ti 4GB, 16GB RAM`) benchmark remains **BLOCKED**.

---

## 1. Architecture Proposal (Two Additive V2 Methods)

Both additive methods are prototyped in isolation inside [crates/scoring/src/event_selector.rs](file:///d:/flutter_project/Clipforge/crates/scoring/src/event_selector.rs) without modifying any V1 function:

1. **Method A — `build_v2_candidates` (V2 Candidate Builder):**
   - Calls `identify_audio_event_cores` + `construct_output_window`.
   - Preserves `EventCore` (`core_start_s`, `core_end_s`, `peak_s`) and computes `audio_energy` & `energy_spike` around the **event core** (never diluted over 30–90s full-window averages).
   - Rejects oversized cores (`core_len > cfg.max_duration_s`) via `RejectionReason::EventCoreExceedsMaxDuration` without silent truncation.
   - Deterministic ordering: `(raw_score desc, start_s asc, core.id asc)`.
2. **Method B — `select_v2_final_clips` (V2-Specific Final Selection):**
   - Replaces V1's incompatible `far_from_picked` (`0%` edge-to-edge gap) with configurable `overlap_ratio <= cfg.max_output_overlap_ratio` (`0.30`, `intersection / min(dur_a, dur_b)`) and non-core trimming fallback (`try_trim_non_core_overlap`).
   - Preserves V1 text Jaccard duplicate protection (`<= 0.40`), `quality_threshold >= 0.32` (never forces target count), duration bounds `[min_duration_s, max_duration_s]`, core containment, and deterministic ordering.

---

## 2. Real LLM (`qwen2.5:1.5b`) Score Distribution & Saturation Analysis

All `406` calls (`0` failed) used Ollama `qwen2.5:1.5b` (`temperature=0.0`, `num_ctx=4096`, `format=json_schema`, exact production prompt from `crates/llm/src/lib.rs:378-395`) with real Whisper transcript words from `source_cache.json`:

| Variant (`n` called / skipped) | `min` | `max` | `mean` | `median` | `std` | `P10` | `P25` | `P75` | `P90` | `> 0.90` | Unique Values | Histogram `[<.2, .2-.4, .4-.6, .6-.8, .8-.9, >.9]` |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|
| `30-60s V1` (`68` / `11`) | `0.9637` | `1.0000` | `0.9753` | `0.9713` | `0.0137` | `0.9637` | `0.9637` | `0.9888` | `1.0000` | `68 (100.0%)` | `8` | `[0, 0, 0, 0, 0, 68]` |
| `30-60s V2_OFF` (`80` / `12`) | `0.0000` | `1.0000` | `0.9659` | `0.9713` | `0.1095` | `0.9637` | `0.9637` | `0.9888` | `1.0000` | `79 (98.8%)` | `9` | `[1, 0, 0, 0, 0, 79]` |
| `30-60s V2_ON` (`88` / `16`) | `0.9037` | `1.0000` | `0.9768` | `0.9763` | `0.0154` | `0.9637` | `0.9637` | `0.9888` | `1.0000` | `88 (100.0%)` | `10` | `[0, 0, 0, 0, 0, 88]` |
| `90-180s V1` (`62` / `0`) | `0.6250` | `1.0000` | `0.9794` | `0.9888` | `0.0480` | `0.9637` | `0.9637` | `1.0000` | `1.0000` | `61 (98.4%)` | `6` | `[0, 0, 0, 1, 0, 61]` |
| `90-180s V2_OFF` (`55` / `1`) | `0.6250` | `1.0000` | `0.9778` | `0.9888` | `0.0502` | `0.9637` | `0.9637` | `1.0000` | `1.0000` | `54 (98.2%)` | `7` | `[0, 0, 0, 1, 0, 54]` |
| `90-180s V2_ON` (`53` / `3`) | `0.9637` | `1.0000` | `0.9824` | `0.9888` | `0.0161` | `0.9637` | `0.9637` | `1.0000` | `1.0000` | `53 (100.0%)` | `5` | `[0, 0, 0, 0, 0, 53]` |

- **Score Saturation Finding:** **98.2% to 100.0%** of all `qwen2.5:1.5b` scores saturate in **`0.9637–1.0000`** with only **`5–10` unique values** because: (1) `qwen2.5:1.5b` outputs quantized decimal sub-scores (`0.7–1.0`), and (2) `composite_text_hook_with_goal(1.25)` (`Viral` multiplier) clamps any base score `>= 0.80` to `1.0000`. Uncalibrated `qwen2.5:1.5b` scores **cannot** be treated as calibrated probabilities of quality.
- **Accepted vs Rejected:** Because `98.2%–100.0%` of evaluated windows score `>= 0.90`, rejected candidates in both V1 and V2 are rejected almost exclusively by **overlap/gap/ceiling** constraints rather than low LLM scores (only `1` candidate `< 0.90` in `30-60s V2_OFF` [`0.0`], `90-180s V1` [`0.625`], and `90-180s V2_OFF` [`0.625`]).

---

## 3. Full-Output & Equal-Budget (`@31`) Comparison (`90-180s` & `30-60s`)

### A. `90–180s` Preset (Development `8` Events & Frozen Unseen-Event Holdout `7` Events)
| Evaluation Mode & Variant | Clips | Dev Recall (`x/8`) | Holdout Recall (`x/7`) | Red Hulk | Mean Raw Score* | Unique Coverage | Duplicate % | Pairs > 30% | Max Overlap |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| **Full Output — `V1`** | `31` | `3/8` (`ev2,ev3,ev4`) | `3/7` (`h1,h5,h7`) | `false` | `0.3480` | `2790.0s (57.1%)` | `0.0%` | `0` | `0.0000` |
| **Full Output — `V2_OFF` (Default)** | `50` | **`5/8`** (`ev_hug,ev2,ev3,ev4,ev5`) | **`7/7`** (`h1..h7`) | **`true`** | `0.6495` | `4157.5s (85.1%)` | `7.6%` | `0` | `0.3000` |
| **Full Output — `V2_ON`** | `50` | **`5/8`** (`ev_hug,ev1,ev2,ev3,ev4`) | **`7/7`** (`h1..h7`) | **`true`** | `0.6496` | `4101.4s (83.9%)` | `8.9%` | `0` | `0.3000` |
| **Equal-Budget `@31` — `V1`** | `31` | `3/8` (`ev2,ev3,ev4`) | `3/7` (`h1,h5,h7`) | `false` | `0.3480` | `2790.0s` | `0.0%` | `0` | `0.0000` |
| **Equal-Budget `@31` — `V2_OFF`** | `31` | **`4/8`** (`ev_hug,ev2,ev3,ev5`) | **`6/7`** (`h2..h7`) | **`true`** | `0.7028` | `2613.7s` | `6.3%` | `0` | `0.3000` |
| **Equal-Budget `@31` — `V2_ON`** | `31` | `3/8` (`ev_hug,ev2,ev3`) | **`6/7`** (`h2..h7`) | **`true`** | `0.7131` | `2581.1s` | `7.5%` | `0` | `0.3000` |

### B. `30–60s` Preset
| Evaluation Mode & Variant | Clips | Dev Recall (`x/8`) | Holdout Recall (`x/7`) | Red Hulk | Mean Raw Score* | Unique Coverage | Duplicate % | Pairs > 30% | Max Overlap |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| **Full Output — `V1`** | `44` | `1/8` (`ev4`) | `5/7` (`h1,h2,h5,h6,h7`) | `false` | `0.3240` | `1320.0s (27.0%)` | `0.0%` | `0` | `0.0000` |
| **Full Output — `V2_OFF`** | `50` | `1/8` (`ev4`) | `5/7` (`h2,h4,h5,h6,h7`) | `false` | `0.6672` | `1404.8s (28.7%)` | `6.8%` | `0` | `0.3000` |
| **Full Output — `V2_ON`** | `50` | `1/8` (`ev3`) | `5/7` (`h2,h4,h5,h6,h7`) | `false` | `0.6732` | `1415.3s (29.0%)` | `6.1%` | `0` | `0.3000` |
| **Equal-Budget `@31` — `V1`** | `31` | `1/8` | `3/7` | `false` | `0.3184` | `930.0s` | `0.0%` | `0` | `0.0000` |
| **Equal-Budget `@31` — `V2_OFF`** | `31` | `0/8` | **`5/7`** (`h2,h4,h5,h6,h7`) | `false` | `0.7086` | `904.1s` | `3.6%` | `0` | `0.3000` |
| **Equal-Budget `@31` — `V2_ON`** | `31` | `0/8` | **`5/7`** (`h2,h4,h5,h6,h7`) | `false` | `0.7128` | `912.5s` | `1.9%` | `0` | `0.3000` |

*\*Note on Raw Scores:* V1 `raw_mean` averages `audio_energy` and `energy_spike` across the full 30–90s window, whereas V2 `raw_mean` measures them around the event core; neither should be interpreted as an absolute engagement probability.

---

## 4. Independent Unseen-Event Holdout Dataset (Frozen Pre-Evaluation)

7 disjoint holdout events (`h1..h7`) on the 81m GTA source (`e44eae63`), frozen prior to running evaluation (**unseen-event holdout**, not cross-video generalization):
- `h1: [415.0, 423.0]`, `h2: [747.0, 755.0]`, `h3: [1341.0, 1349.0]`, `h4: [2329.0, 2337.0]`, `h5: [2967.0, 2975.0]`, `h6: [3783.0, 3791.0]`, `h7: [4339.0, 4347.0]`.
- On **`90-180s` Equal-Budget `@31`**, `V2_OFF` (Default) achieves **`6/7` (`85.7%`)** vs `V1`'s **`3/7` (`42.9%`)**; at full output (`n=50`), `V2_OFF` & `V2_ON` achieve **`7/7` (`100%`)**.
- On **`30-60s` Equal-Budget `@31`**, `V2_OFF` & `V2_ON` achieve **`5/7` (`71.4%`)** vs `V1`'s **`3/7` (`42.9%`)**.

---

## 5. Exact Proposed Integration Diff (NOT APPLIED)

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
In `process_transcribe_and_analyze` / `process_incremental_analyze`, read `clipforge_core::feature_flags().ai_director_v2` once at the entry point, run additive `build_v2_candidates` -> existing Ollama LLM -> `select_v2_final_clips` **only** for `Niche::Gaming` when enabled, fall back cleanly to V1 on empty/error, and record provenance in `ClipFeatures.extra` (existing JSONB column, zero DB migration):
```diff
--- a/crates/pipeline/src/lib.rs
+++ b/crates/pipeline/src/lib.rs
@@ -1703,6 +1703,14 @@
             max_duration,
             audiovisual: is_audiovisual_mode,
         };
+        let use_v2_gaming = clipforge_core::feature_flags().ai_director_v2
+            && brief.niche == Niche::Gaming;
+        if use_v2_gaming {
+            // Call additive V2 path: build_v2_candidates -> LLM eval -> select_v2_final_clips
+            // On empty result or error, log warning and fall through to V1 below.
+            // Store selector_version="v2_phase2a2" + core bounds in ClipFeatures.extra.
+        }
         let ranges = build_windows(&niche_profile, &facts);
```

---

## 6. Risk Register, Regression Plan, Hardware Limitations & Rollback

- **Risk Register:**
  1. `qwen2.5:1.5b` score saturation (`98.2%–100.0%` in `0.9637–1.0000`) limits LLM ranking power on Gaming transcripts.
  2. `30-60s` preset still misses Red Hulk (`0/8` dev `@31`) when competing against `>50` loud 30s gaming peaks.
  3. Unseen-event holdout uses the same 81m GTA source; cross-video Gaming generalization is not yet measured.
- **Regression Test Plan:** `cargo test --workspace` (`223` tests passing), V1 compatibility fingerprint (`0xf344b526513cfbbe`, `31` clips on GTA `90-180s`), `1,200`-scenario property tests, and `phase2a2_equal_budget_and_frozen_holdout_validation`.
- **Hardware Limitations:** Primary laptop (`i5-10300H, GTX 1650 Ti 4GB, 16GB RAM`) benchmark remains **BLOCKED**. Secondary PC (`RTX 3060 12GB, 64GB RAM`): selector `< 2ms` CPU-only, `qwen2.5:1.5b` `~538–619ms/call` (`~30.6–49.5s` per variant, `986 MB` model size).
- **Rollback Plan:** Set `CLIPFORGE_FLAG_AI_DIRECTOR_V2=false` (default) to bypass all V2 paths with zero DB migrations.

---

**STOP — Design & validation report complete. Awaiting explicit owner approval before any production modification.**
