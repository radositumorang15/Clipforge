# AI Director V2 — Experimental Branch Integration Report

**Date:** 2026-11-26  
**Git Branch:** `experiment/ai-director-v2-gaming`  
**Baseline Commit:** `74277519aebeab69d7eb54d2239c0c99dc9020ab`  
**Master Feature Flag Default:** **`CLIPFORGE_FLAG_AI_DIRECTOR_V2 = false` (CONFIRMED OFF)**  
**Status:** Experimental branch ready for owner review. **NOT merged into main; V2 NOT enabled by default.**

---

## 1. Git Branch & Files Changed (Experimental Phase 5)

| File | Role | Change Summary |
|---|---|---|
| [crates/core/src/feature_flags.rs](file:///d:/flutter_project/Clipforge/crates/core/src/feature_flags.rs) | Feature Flag | Added `pub ai_director_v2: bool` (default **`false`**), parsed from `CLIPFORGE_FLAG_AI_DIRECTOR_V2` + unit tests. |
| [crates/scoring/src/lib.rs](file:///d:/flutter_project/Clipforge/crates/scoring/src/lib.rs) | Module Export | Added `pub mod event_selector;` only. All V1 functions (`build_windows`, `select_diverse_shortlist`, `select_incremental_clips`) remain untouched. |
| [crates/scoring/src/event_selector.rs](file:///d:/flutter_project/Clipforge/crates/scoring/src/event_selector.rs) | V2 Selector & Tie-Break | Added `V2Candidate::normalized_signal_strength()` and updated `select_v2_final_clips` tie-break (`final_score -> normalized_signal_strength -> start_s -> core.id`). |
| [crates/pipeline/src/lib.rs](file:///d:/flutter_project/Clipforge/crates/pipeline/src/lib.rs) | Pipeline Dispatch | Added `try_run_v2_gaming_selection` gated by `feature_flags().ai_director_v2 && brief.niche == Niche::Gaming`, V1 fallback on empty/error, and `ai_director_provenance` in `ClipFeatures.extra`. |
| [crates/scoring/tests/event_selector_phase2a_test.rs](file:///d:/flutter_project/Clipforge/crates/scoring/tests/event_selector_phase2a_test.rs) | Regression Tests | Added `phase2_tiebreak_prefers_stronger_normalized_core_signal_over_timestamp` and `phase6_experimental_flag_default_off_and_v2_fallback_and_non_gaming_guard` (`14/14` passing). |

---

## 2. Exact Integration Diff Summary

- **Entry Point (`crates/pipeline/src/lib.rs` -> `process_incremental_analyze`):**
  1. Reads `clipforge_core::feature_flags().ai_director_v2` **once** alongside `brief.niche == clipforge_core::Niche::Gaming`.
  2. When `false` (default) or non-Gaming (`PodcastTalk`, `Humor`, etc.), executes the **100% untouched V1 path** (`build_windows` -> `select_diverse_shortlist` -> `OllamaLlm` -> `select_incremental_clips`).
  3. When `true` and `Niche::Gaming`, calls `try_run_v2_gaming_selection`:
     - `build_v2_candidates(&rms_profile, duration_s, &cfg)`
     - Filters duplicates against `existing_refs` (`overlap > 0.35`)
     - Evaluates windows with existing `OllamaLlm::evaluate_window_text` (identical prompt, model, and `goal_multiplier`)
     - Runs `select_v2_final_clips(..., 0.40)` (V1 Jaccard `<= 0.40`, output overlap `<= 0.30`, `>= 0.32` floor, Phase 2 tie-break)
     - Falls back automatically to V1 (`None`) if candidates or final clips are empty
     - Writes provenance JSON (`selector_version: "v2_phase2a_exp"`, `spike_override`, `event_core_id`, `core_start_s`, `core_end_s`, `peak_s`, `trimmed_for_overlap`, `normalized_signal_strength`) into `ClipFeatures.extra["ai_director_provenance"]` (zero DB migrations).

---

## 3. Tie-Break Audit & Phase 2 Implementation

- **V1 Audit (Preserved Untouched):**
  - `non_maximum_suppression` (`crates/scoring/src/lib.rs:450`) and `select_incremental_clips_with_dedup` (`crates/scoring/src/lib.rs:652`) sort with `candidates.sort_by(|a, b| b.score.total_cmp(&a.score))` (stable sort preserving chronological `start_s` input order on equal scores). Preserved intact as the V1 baseline.
  - Because `qwen2.5:1.5b` saturates `98.2%–100.0%` of evaluated windows in `0.9637–1.0000`, equal-score ties previously fell back directly to chronological timestamp (`start_s`).
- **V2 Tie-Break (`crates/scoring/src/event_selector.rs` -> `select_v2_final_clips`):**
  1. Primary score (`final_score` including LLM `text_hook`)
  2. `normalized_signal_strength()` = `(0.60 * core.peak_spike.clamp(0.0, 1.0) + 0.40 * audio_energy.clamp(0.0, 1.0)).clamp(0.0, 1.0)` (not raw RMS alone, so sharp contrast spikes beat sustained loud flat segments)
  3. `start_s` ascending & `core.id` ascending as final deterministic tie-break.

---

## 4. Holdout Selection Methodology & Cross-Video Status

- **Unseen-Event Holdout (`h1..h7` on 81m GTA `e44eae63`):** Selected from `7` disjoint 500s buckets far from the 8 development events (`h1: [415,423]`, `h2: [747,755]`, `h3: [1341,1349]`, `h4: [2329,2337]`, `h5: [2967,2975]`, `h6: [3783,3791]`, `h7: [4339,4347]`) by picking the highest local audio RMS spike (`spike = 0.284..0.656`, `rel_rms = 0.446..1.000`). Visual frames were not manually inspected for `h1..h7`; labels were frozen prior to evaluation and never used for tuning.
- **Cross-Video Validation (1–2 Additional Gaming Videos):** **PENDING / REQUESTED FROM OWNER.** While `workspace/downloads/` contains additional `.mp4` files, none currently have verified Gaming category metadata, transcripts, or ground-truth event labels. Per Phase 4 rules (*no invented/synthetic results*), cross-video validation is halted until 1–2 additional Gaming source videos (with ground-truth event labels) are provided.

---

## 5. V1 vs V2 Metrics (`qwen2.5:1.5b` Real Inference, GTA 81m)

| Preset & Mode | Clips | Dev Recall (`x/8`) | Holdout Recall (`x/7`) | Red Hulk | Unique Coverage | Dup % | Pairs > 30% |
|---|---:|---:|---:|---:|---:|---:|---:|
| `90-180s V1` (Full / `@31`) | `31` | `3/8` | `3/7` | `false` | `2790.0s (57.1%)` | `0.0%` | `0` |
| `90-180s V2_OFF` (Full) | `50` | **`5/8`** | **`7/7`** | **`true`** | `4157.5s (85.1%)` | `7.6%` | `0` |
| `90-180s V2_OFF` (`@31`) | `31` | **`4/8`** | **`6/7`** | **`true`** | `2613.7s` | `6.3%` | `0` |
| `30-60s V1` (Full / `@31`) | `44` / `31` | `1/8` / `1/8` | `5/7` / `3/7` | `false` | `1320.0s` / `930.0s` | `0.0%` | `0` |
| `30-60s V2_OFF` (Full / `@31`) | `50` / `31` | `1/8` / `0/8` | `5/7` / **`5/7`** | `false` | `1404.8s` / `904.1s` | `6.8%` / `3.6%` | `0` |

---

## 6. Regression Test Results, Hardware Limitations & Rollback

- **`cargo test --workspace`:** **`225 passed, 0 failed, 0 ignored`** across all workspace crates (`14/14` in `event_selector_phase2a_test.rs`, `3/3` in `clipforge-core`, `11/11` in `clipforge-scoring` unit tests, `6/6` in `prd_evaluation_test.rs`, `15/15` in `clipforge-api`, `86+12` in `clipforge-media`, etc.).
- **Hardware Limitations:** Primary target (`Intel i5-10300H, NVIDIA GTX 1650 Ti 4 GB, 16 GB RAM`) remains **BLOCKED** (not available in this session). Secondary PC (`RTX 3060 12 GB, 64 GB RAM`) timings (`~538–619ms/call` `qwen2.5:1.5b`, `<2ms` selector) are supplementary only.
- **Known Issues:** (1) `qwen2.5:1.5b` score saturation (`98.2%–100.0%` in `0.9637–1.0000`); (2) `30-60s` Red Hulk `0/8` dev recall at `@31`; (3) cross-video Gaming benchmark pending labeled source videos.
- **Rollback Procedure:** `CLIPFORGE_FLAG_AI_DIRECTOR_V2` defaults to **`false`**. Setting/leaving it `false` (or switching back to `main`) immediately restores 100% V1 execution with zero database changes.

---

**STOP — Experimental branch `experiment/ai-director-v2-gaming` is complete and verified. NOT merged into `main`; `CLIPFORGE_FLAG_AI_DIRECTOR_V2=false` remains default.**
