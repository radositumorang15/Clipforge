# AI Director V2 — Final Pre-Flight Audit Report

**Date:** 2026-11-26  
**Branch:** `experiment/ai-director-v2-gaming`  
**Baseline Commit:** `74277519aebeab69d7eb54d2239c0c99dc9020ab`  
**Status:** **PRE-FLIGHT AUDIT ONLY** — Production code unmodified during audit; V2 remains **OFF** by default (`CLIPFORGE_FLAG_AI_DIRECTOR_V2=false`).

---

## A. Git Integrity Audit

1. **Committed Diff (`74277519..HEAD`):** `0` commits ahead of `74277519aebeab69d7eb54d2239c0c99dc9020ab` (`git diff --name-status 74277519..HEAD` is empty; `git diff --check 74277519..HEAD` exited `0`). All experimental integration changes live in the working tree on branch `experiment/ai-director-v2-gaming`.
2. **Uncommitted Working-Tree Changes (AI Director V2 Scope):**
   - [crates/core/src/feature_flags.rs](file:///d:/flutter_project/Clipforge/crates/core/src/feature_flags.rs): `+8 / -0` — added `pub ai_director_v2: bool` (default **`false`**) + env override unit tests.
   - [crates/scoring/src/lib.rs](file:///d:/flutter_project/Clipforge/crates/scoring/src/lib.rs): `+207 / -5` total (contains prior pre-Phase 2A PRD scoring/incremental tests in working tree; Phase 2A/5 added **1 line**: `pub mod event_selector;`). All V1 functions (`build_windows`, `select_diverse_shortlist`, `select_incremental_clips`) remain untouched.
   - [crates/pipeline/src/lib.rs](file:///d:/flutter_project/Clipforge/crates/pipeline/src/lib.rs): `+651 / -287` total (contains prior pre-Phase 2A pipeline hardening in working tree; Phase 5 added `try_run_v2_gaming_selection`, the `if use_v2_gaming` branch in `process_incremental_analyze`, and `ai_director_provenance` in `ClipFeatures.extra`).
   - [crates/scoring/src/event_selector.rs](file:///d:/flutter_project/Clipforge/crates/scoring/src/event_selector.rs) & [crates/scoring/tests/event_selector_phase2a_test.rs](file:///d:/flutter_project/Clipforge/crates/scoring/tests/event_selector_phase2a_test.rs): Untracked isolated V2 module and `15`-test suite.
3. **`git diff --check`:** Exited `0` (no trailing whitespace / conflict markers).

---

## B. Panic Safety Audit (`phase_preflight_panic_safety_and_real_fallback_paths`)

Verified via explicit boundary checks & slice bounds (`identify_audio_event_cores` returns immediately on `rms_profile.len() < 3 || duration_s <= 0.0`, `build_v2_candidates` clamps `cs_idx` & `ce_idx` within `rms_profile.len()`) without relying on `catch_unwind`:

| Input Condition | Expected Behavior | Verified Result |
|---|---|---|
| Empty RMS (`&[]`, `dur=100s`) | Return `0` candidates -> V1 fallback | **PASS (no panic, empty)** |
| Single-element RMS (`&[0.95]`, `dur=1s`) | No panic | **PASS (no panic, empty)** |
| Very short RMS (`2s` and `3s`) | No panic | **PASS (no panic, empty)** |
| RMS shorter than window (`15s` RMS vs `120s` `dur`, `30-60s`) | Safe clamping, no panic | **PASS (no panic)** |
| Invalid `duration_s` (`0.0`, `-10.0`) | Return `0` candidates -> V1 fallback | **PASS (no panic, empty)** |
| Invalid config (`min > max`, `max_initial_cores=0`, `overlap=-0.5`) | Safe return -> V1 fallback | **PASS (no panic, empty)** |

---

## C. Real Fallback & Dispatch Path Tests

Verified in `phase_preflight_panic_safety_and_real_fallback_paths` and `phase6_experimental_flag_default_off_and_v2_fallback_and_non_gaming_guard`:
- `CLIPFORGE_FLAG_AI_DIRECTOR_V2=false` + `Niche::Gaming` -> executes **V1** (`build_windows`).
- `CLIPFORGE_FLAG_AI_DIRECTOR_V2=true` + `Niche::PodcastTalk` -> executes **V1** (`SentenceGroups`).
- `CLIPFORGE_FLAG_AI_DIRECTOR_V2=true` + `Niche::Humor` -> executes **V1** (`SentenceGroups`).
- `CLIPFORGE_FLAG_AI_DIRECTOR_V2=true` + `Niche::Gaming` (valid RMS) -> executes **V2** (`build_v2_candidates` -> `select_v2_final_clips`) and writes `ai_director_provenance` (`selector_version = "v2_phase2a_exp"`).
- `CLIPFORGE_FLAG_AI_DIRECTOR_V2=true` + `Niche::Gaming` (empty/flat V2 output) -> falls back cleanly to **V1**.
- V1 text Jaccard deduplication (`> 0.40`) remains enforced in `select_v2_final_clips`.

---

## D. Isolated A/B Test Preparation (Ready for Owner Approval)

Do **not** reuse the existing GTA source record (`e44eae63-9821-4897-a8de-6ff868e2757b`) that already holds 31 clips in the primary library. Use two isolated workspaces/databases with identical media:

- **Source Video:** `D:\flutter_project\Clipforge\workspace\downloads\e44eae63-9821-4897-a8de-6ff868e2757b.mp4`
- **Verified SHA-256:** `3831596479DD91974C9DDF926928EF870E761CEA237AD3BD8D6BAC4773949279`
- **Shared Settings:** `Niche::Gaming`, same `DurationPreset` (`90-180s` or `30-60s`), `target_count = 50`, same `Goal` (`Viral`), same Ollama model (`qwen2.5:1.5b`) & prompt, fresh source record with `0` existing clips.

| Workspace | Database / Workspace Dir | Feature Flag | Purpose |
|---|---|---|---|
| **Workspace A (Baseline)** | `clipforge_ab_v1` / isolated `workspace_ab_v1` | `CLIPFORGE_FLAG_AI_DIRECTOR_V2=false` | Fresh V1 baseline generation |
| **Workspace B (Experiment)** | `clipforge_ab_v2` / isolated `workspace_ab_v2` | `CLIPFORGE_FLAG_AI_DIRECTOR_V2=true` | Fresh V2 Gaming generation |

---

## E. Remaining Risks

1. **Uncommitted Prior Working-Tree Changes:** `crates/pipeline/src/lib.rs` and `crates/scoring/src/lib.rs` carry pre-Phase 2A working-tree edits alongside Phase 5; commit cleanly by scope before merging anything later.
2. **Primary Target Hardware (`i5-10300H, GTX 1650 Ti 4 GB, 16 GB RAM`):** Still untested (`BLOCKED` until A/B run on target laptop).
3. **LLM Score Saturation (`qwen2.5:1.5b`):** `98.2%–100.0%` of windows score `0.9637–1.0000` under `Viral` `1.25x` multiplier.
4. **Cross-Video Gaming Generalization:** Pending 1–2 additional labeled Gaming source videos.

---

**STOP — Pre-flight audit complete. Awaiting explicit owner approval before running isolated A/B generation on GTX 1650 Ti.**
