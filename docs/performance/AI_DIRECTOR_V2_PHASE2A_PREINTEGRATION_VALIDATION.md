# AI Director V2 — Phase 2A Pre-Integration Validation Report

**Date:** 2026-11-26  
**Status:** PRE-INTEGRATION VALIDATION COMPLETE (Production pipeline UNMODIFIED)  
**Test Hardware:** Secondary PC (`RTX 3060 12GB, 64GB RAM, 24 threads`). Primary laptop (`i5-10300H, GTX 1650 Ti 4GB, 16GB RAM`) benchmark remains **BLOCKED**.  
**Target Module:** `crates/scoring/src/event_selector.rs`  
**Test Suite:** `crates/scoring/tests/event_selector_phase2a_test.rs` (`8/8` passed)

---

## 1. Executive Summary

Before integrating Phase 2A (`event_selector.rs`) into the production pipeline, seven pre-integration validation checks were completed in strict isolation:
1. **`15-30s` Oversized Event Core Handling:** Fixed so cores longer than `cfg.max_duration_s` are **never truncated**, presets are never silently altered, and candidates are explicitly rejected with `RejectionReason::EventCoreExceedsMaxDuration`.
2. **Property-Based Invariant Testing (`1,200` Scenarios):** Deterministic property tests across 1,200 generated RMS profiles (`10,571` selected clips, `975` rebalanced scenarios) passed 100% of invariants (core containment, preset duration bounds, `<= 0.30` pairwise overlap ratio, source bounds, determinism, and safe rollback).
3. **Eight-Event Ablation Study (`30-60s` & `90-180s`):** Quantified the contribution of neighbor rebalancing and core-peak spike override on the 81m GTA source (`ev_hug, ev1..ev7`).
4. **Configurable Overlap Ratio Guard:** Replaced the hardcoded `0.30` in `compute_selection_metrics` with `cfg.max_output_overlap_ratio` (default `0.30`, formula `intersection / min(dur_a, dur_b)`).
5. **End-to-End Diagnostic (`V2 -> V1 Shortlist -> Mock LLM -> V1 Incremental`):** Verified `text_hook` preservation, zero regression on Podcast/Comedy, and V1-identical output when V2 is OFF.
6. **Quality Floor Caveat Documented:** Rank-percentile quality floor is explicitly documented as relative rank normalization, not an absolute entertainment/engagement guarantee.
7. **Generic Algorithm Comments:** Removed event-specific wording from `crates/scoring/src/event_selector.rs`.

---

## 2. Preset `15-30s` Oversized Event Core Validation

- **Rule:** If `core_end_s - core_start_s > cfg.max_duration_s + 1e-6`, `construct_output_window` returns `None` and `select_event_clips` records `RejectionReason::EventCoreExceedsMaxDuration` instead of trimming the core or mutating the user's preset.
- **Verification (`phase2a_preset_15_30_rejects_oversized_core_without_truncating`):**
  - Direct check: 36s core (`[100.0, 136.0]`) under `15-30s` preset returns `None`.
  - End-to-end RMS check: 37s unimodal plateau (`100..=136`) + normal peak (`240`) under `15-30s` preset rejects the oversized core with `RejectionReason::EventCoreExceedsMaxDuration`.

---

## 3. Property-Based Invariant Testing (`1,200` Scenarios)

`phase2a_property_based_1200_scenarios_preserve_all_invariants` ran `1,200` deterministic generated scenarios across `15-30s`, `30-60s`, and `90-180s` presets with varying source durations, multi-peak clusters, and plateau widths (`total_selected = 10,571`, `rebalanced_scenarios = 975`):

| Invariant | Formula / Condition | Result |
|---|---|---|
| Core Containment | `start_s <= core_start_s <= core_end_s <= end_s` | **100% PASS (0 violations)** |
| Preset Bounds | `min_duration_s <= end_s - start_s <= max_duration_s` | **100% PASS (0 violations)** |
| Pairwise Output Overlap | `intersection / min(dur_a, dur_b) <= cfg.max_output_overlap_ratio (0.30)` | **100% PASS (`0` pairs > `0.30`)** |
| Source Bounds | `0.0 <= start_s < end_s <= duration_s` | **100% PASS (0 violations)** |
| Determinism | Repeated execution on identical input yields identical output | **100% PASS** |
| Rebalancing Fallback | Failed rebalance rolls back cleanly without violating invariants | **100% PASS** |

---

## 4. Eight-Event Ablation Study (`81m` GTA Source)

Tested on the 81m GTA RMS profile (`499` peaks -> `160` deduplicated cores) across 4 variants toggling `enable_neighbor_rebalancing` and `use_core_peak_spike_override`:

### `30-60s` Preset (Target Ceiling = `50`)
| Variant | Selected | Cores | Max Overlap | Recall (`8` events) | `ev_hug` Recovered | Hits |
|---|---:|---:|---:|---:|:---:|---|
| `Full (Rebal + SpikeOvr)` | 50 | 160 | `0.3000` | `1/8` | **YES** | `["ev_hug"]` |
| `NoRebal + SpikeOvr` | 50 | 160 | `0.3000` | `0/8` | NO | `[]` |
| `Rebal + NoSpikeOvr` | 50 | 160 | `0.3000` | `1/8` | NO | `["ev1"]` |
| `NoRebal + NoSpikeOvr` | 50 | 160 | `0.3000` | `1/8` | NO | `["ev1"]` |

### `90-180s` Preset (Target Ceiling = `50`)
| Variant | Selected | Cores | Max Overlap | Recall (`8` events) | `ev_hug` Recovered | Hits |
|---|---:|---:|---:|---:|:---:|---|
| `Full (Rebal + SpikeOvr)` | 50 | 160 | `0.3000` | `5/8` | **YES** | `["ev_hug", "ev2", "ev5", "ev6", "ev7"]` |
| `NoRebal + SpikeOvr` | 50 | 160 | `0.3000` | `5/8` | **YES** | `["ev_hug", "ev2", "ev5", "ev6", "ev7"]` |
| `Rebal + NoSpikeOvr` | 50 | 160 | `0.3000` | `6/8` | **YES** | `["ev_hug", "ev1", "ev2", "ev5", "ev6", "ev7"]` |
| `NoRebal + NoSpikeOvr` | 50 | 160 | `0.3000` | `6/8` | **YES** | `["ev_hug", "ev1", "ev2", "ev5", "ev6", "ev7"]` |

**Ablation Takeaway:** On `30-60s`, **both** neighbor rebalancing and core-peak spike override are required to recover `ev_hug` (`Full` succeeds, removing either drops `ev_hug`). On `90-180s`, `ev_hug` is recovered across all 4 variants, while `NoSpikeOvr` admits `ev1` into top-50 (`6/8` vs `5/8`). Both toggles are kept configurable on `EventSelectorConfig` for production tuning.

---

## 5. End-to-End Diagnostic & Regression Matrix

`phase2a_end_to_end_with_v1_shortlist_mock_llm_and_v1_incremental` wired `V2 Event Selector -> V1 select_diverse_shortlist -> Mocked LLM -> V1 select_incremental_clips` on the 81m GTA source:
- **Observed Flow:** `[E2E_V2_TO_V1] v2_windows=56 -> v1_shortlist=56 -> v1_final=29 (text_hook_kept=true)`
- **`text_hook` Preservation:** Confirmed `select_diverse_shortlist` retains high-priority `text_hook` windows (`text_hook_kept=true`).
- **V1 Baseline Unchanged:** `phase2a_v1_baseline_remains_unchanged_and_unaffected_by_new_module` confirms V1 `build_windows` / `select_diverse_shortlist` / `select_incremental_clips` remain identical when V2 is OFF (`31` clips on GTA V1).
- **81m GTA Isolated Benchmark (`Secondary PC: RTX 3060 12GB, 64GB RAM`):**
  - `30-60s`: `sel=50`, `peaks=499`, `cores=160`, `pairs>30%=0`, `max_ov=0.3000`, `uniq=1372.4s (28.1%)`, `time=1.0065ms`, `hug=Some(("ev_4532", 4517.75, 4547.75, true))`
  - `90-180s`: `sel=50`, `peaks=499`, `cores=160`, `pairs>30%=0`, `max_ov=0.3000`, `uniq=3807.2s (77.9%)`, `time=1.8517ms`, `hug=Some(("ev_4548", 4486.1999, 4576.1999, true))`

---

## 6. Quality Floor Caveat

`EventSelectorConfig::quality_floor` (`0.25`) filters by rank-percentile within the source's detected event cores (`0.60 * audio_spike_rank + 0.40 * local_contrast_rank`). This is a **relative intra-source normalization** to drop the bottom 25% of weak audio fluctuations, **not** an absolute guarantee of clip quality or viewer engagement (which remains the responsibility of downstream multi-modal scoring and LLM evaluation in V1 / Phase 2B).
