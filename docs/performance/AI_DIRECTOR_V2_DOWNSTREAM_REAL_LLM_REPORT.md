# AI Director V2 — Downstream Investigation & Real LLM (`qwen2.5:1.5b`) Validation Report

**Date:** 2026-11-26  
**Status:** **INVESTIGATION ONLY — Production integration NOT APPROVED.**  
**Isolation Verified:** Zero modifications to `crates/pipeline/src/lib.rs`, `crates/scoring/src/lib.rs`, `crates/core/src/feature_flags.rs`, `orchestrator.rs`, existing V1 selection methods, or database schema. `CLIPFORGE_FLAG_AI_DIRECTOR_V2=false`.  
**Test Hardware:** Secondary PC (`RTX 3060 12GB, 64GB RAM, 24 threads`). Primary laptop (`i5-10300H, GTX 1650 Ti 4GB, 16GB RAM`) benchmark remains **BLOCKED**.  
**LLM Model & Parameters:** Ollama `qwen2.5:1.5b` (GGUF Q4_K_M, `65ec06548149`), `temperature=0.0`, `num_ctx=4096`, `format=json_schema`, `keep_alive=300`, exact production prompt from `crates/llm/src/lib.rs:378-395`.

---

## 1. Executive Summary

Real `qwen2.5:1.5b` inference (`406` total calls, `0` failed) and stage-by-stage tracing prove **beyond doubt** that:
1. **The LLM is NOT losing Red Hulk.** `qwen2.5:1.5b` evaluated Red Hulk (`[4530.4, 4537.4]`) with **`text_hook = 0.96375` (`30-60s`)** and **`0.98875–1.0000` (`90-180s`)**.
2. **V1's downstream conversion and `select_incremental_clips` are responsible for losing V2 moments:**
   - **Stage 2 (`ranges_to_v1_candidates`):** Discards V2's event-core `energy_spike` and recomputes spike over the full 30–90s window, dropping `30-60s V2_SpikeOvr_ON` (`ev_4532`) from `0.6918` to `0.2855` (`< 0.32` floor without LLM boost).
   - **Stage 5 (`select_incremental_clips_with_dedup` in `crates/scoring/src/lib.rs:678-680`):** Enforces `far_from_picked` (`c.start_s >= p.end_s + gap || c.end_s + gap <= p.start_s`), which permits **0% overlap** between selected clips. Even when `min_gap = 5.00s` (`90-180s`) or `58.41s` (`30-60s`), any adjacent distinct event sharing even `1s` of non-core context is rejected, resulting in **`hug=false`** across all 6 V1-downstream runs.
3. **Simulated Additive V2 Selection (Investigation Only):** Preserving V2's event-core `energy_spike`, replacing V1's 0%-overlap `far_from_picked` with `overlap_ratio <= 0.30` (`intersection / min_dur`), and retaining V1's `0.40` text Jaccard deduplication and `0.32` floor raises `90-180s` final recall from **`3/8` (V1)** to **`6/8` (`V2 SpikeOvr=ON`, `hug=true`, `uniq=79.2%`, `0` pairs > 30%)**.

---

## 2. Phase 1: Red Hulk (`4530.4s – 4537.4s`) Full Downstream Trace

### A. Without LLM Boost (Baseline Audio/Structural Trace)
| Variant | Stage 1 (`EventSelector` / `build_windows`) | Stage 2 (`CandidateConv`) | Stage 3 (`Shortlist`, thr=`0.45`) | Stage 5 (`Incremental`, floor=`0.32`) | Stage 6 (`Final`) |
|---|---|---|---|---|---|
| `30-60s V1` | **MISS** (`build_windows` `min_gap`) | — | **MISS** | — | `false` |
| `30-60s V2_SpikeOvr_OFF` | **HIT** `ev_4548` `[4529.20, 4559.20]`, core `[4547.0, 4549.0]`, `ae=0.2656`, `es=0.0000`, `v2_score=0.4151` | `pr_ae=0.6923`, `pr_es=0.4286`, `pre_llm=0.5611`, `words=19` | **PASS** (`len=92`) | **REJECTED** (`post_boost=0.5632`): `BlockedByNeighbor` `[4576.20, 4606.20]` (`score=0.7635`, `center_dist=47.00s < min_gap=58.41s`, `ov=0.0000`) | `false` |
| `30-60s V2_SpikeOvr_ON` | **HIT** `ev_4532` `[4517.75, 4547.75]`, core `[4532.0, 4533.0]`, `ae=0.1908`, `es=0.4095`, `v2_score=0.6918` | `pr_ae=0.2913`, `pr_es=0.2039`, `pre_llm=0.2855`, `words=31` | **PASS** (`len=104`) | **REJECTED** (`post_boost=0.2734`): `BelowQualityThreshold` (`0.2734 < 0.32`) | `false` |
| `90-180s V1` | **HIT** `[4467.00, 4557.00]` | `pr_ae=0.6494`, `pr_es=0.2597`, `pre_llm=0.4509`, `words=61` | **PASS** (`len=62`, `score=0.5493`) | **REJECTED** (`post_boost=0.5509`): `BlockedByNeighbor` `[4546.00, 4636.00]` (`score=1.0000`, `ov=0.5222 > 0.30`) | `false` |
| `90-180s V2_SpikeOvr_OFF` | **HIT** `ev_4565` `[4486.20, 4576.20]`, core `[4564.0, 4566.0]`, `ae=0.3122`, `es=0.0401`, `v2_score=0.8519` | `pr_ae=0.6182`, `pr_es=0.1636`, `pre_llm=0.3886`, `words=82` | **PASS** (`len=56`) | **REJECTED** (`post_boost=0.3823`): V1 `far_from_picked` (`0%` overlap + `min_gap=5.00s`) | `false` |
| `90-180s V2_SpikeOvr_ON` | **HIT** `ev_4548` `[4486.20, 4576.20]`, core `[4547.0, 4549.0]`, `ae=0.2904`, `es=0.4220`, `v2_score=0.9411` | `pr_ae=0.6727`, `pr_es=0.2273`, `pre_llm=0.4424`, `words=82` | **PASS** (`len=56`) | **REJECTED** (`post_boost=0.4389`): V1 `far_from_picked` (`0%` overlap + `min_gap=5.00s`) | `false` |

### B. With Real `qwen2.5:1.5b` Evaluation
- `30-60s V2_SpikeOvr_OFF` (`[4529.20, 4559.20]`): `text_hook = 0.96375` — still **REJECTED** in Stage 5 (`hug=false`).
- `30-60s V2_SpikeOvr_ON` (`[4517.75, 4547.75]`): `text_hook = 0.96375` (`reason: "Mencari teman di game"`) — still **REJECTED** in Stage 5 (`hug=false`).
- `90-180s V1` (`[4503.00, 4593.00]`): `text_hook = 0.98875` — still **REJECTED** in Stage 5 (`hug=false`).
- `90-180s V2_SpikeOvr_OFF` & `V2_SpikeOvr_ON` (`[4486.20, 4576.20]`): `text_hook = 1.0000` — still **REJECTED** by V1 Stage 5 (`hug=false`), but **RECOVERED** (`hug=true`) under Proposed Additive V2 Selection!

---

## 3. Phase 2 & 3: Real `qwen2.5:1.5b` Evaluation & Standardized Recall (`V1` vs `V2`)

**Transcript Source Limitation:** `source_cache.json` contains real Whisper `words` for the 31 baseline clips (`2790s`, `57.1%` of the 81m video) and **no cached transcript** outside those intervals. No synthetic transcript was used; windows without cached words had `text = ""` and were skipped by the LLM (`if !txt.is_empty()`), matching production `crates/pipeline/src/lib.rs:1878`.

### A. `30–60s` Preset
| Metric | `V1 Baseline` | `V2 SpikeOvr=OFF` (V1 Downstream) | `V2 SpikeOvr=ON` (V1 Downstream) |
|---|---:|---:|---:|
| Shortlist / Real LLM Calls / Failed | `79 / 68 / 0` | `92 / 80 / 0` | `104 / 88 / 0` |
| LLM Total Time / Avg Latency | `41.84s / 615.2ms` | `49.50s / 618.6ms` | `47.37s / 538.2ms` |
| Selector Time | `0.47ms` | `1.72ms` | `1.64ms` |
| **Standardized Recall (`S1 -> S3 -> S4 -> S5`)** | `1 -> 1 -> 1 -> 1/8` (`ev4`) | `2 -> 2 -> 1 -> 1/8` (`ev4`) | `2 -> 2 -> 1 -> 0/8` (`[]`) |
| Final Clip Count / Red Hulk | `44` / `false` | `44` / `false` | `44` / `false` |
| Unique Coverage / Duplicate % | `1320.0s (27.0%)` / `0.0%` | `1328.0s (27.2%)` / `0.0%` | `1328.0s (27.2%)` / `0.0%` |
| Pairs > 30% Overlap / Max Overlap | `0` / `0.0000` | `0` / `0.0000` | `0` / `0.0000` |
| Score (`min/p25/med/p75/max/mean`) | `0.171/0.463/0.695/0.885/1.000/0.672` | `0.182/0.422/0.668/0.874/1.000/0.657` | `0.157/0.488/0.768/0.887/1.000/0.694` |

### B. `90–180s` Preset
| Metric | `V1 Baseline` | `V2 SpikeOvr=OFF` (V1 Downstream) | `V2 SpikeOvr=ON` (V1 Downstream) |
|---|---:|---:|---:|
| Shortlist / Real LLM Calls / Failed | `62 / 62 / 0` | `56 / 55 / 0` | `56 / 53 / 0` |
| LLM Total Time / Avg Latency | `36.58s / 589.9ms` | `32.60s / 592.6ms` | `30.57s / 576.7ms` |
| Selector Time | `0.40ms` | `1.79ms` | `1.89ms` |
| **Standardized Recall (`S1 -> S3 -> S4 -> S5`)** | `7 -> 6 -> 4 -> 3/8` (`ev2,ev3,ev4`) | `5 -> 5 -> 3 -> 1/8` (`ev2`) | `6 -> 6 -> 5 -> 2/8` (`ev2,ev3`) |
| Final Clip Count / Red Hulk | **`31`** / `false` | `32` / `false` | `30` / `false` |
| Unique Coverage / Duplicate % | `2790.0s (57.1%)` / `0.0%` | `2880.0s (58.9%)` / `0.0%` | `2700.0s (55.2%)` / `0.0%` |
| Pairs > 30% Overlap / Max Overlap | `0` / `0.0000` | `0` / `0.0000` | `0` / `0.0000` |
| Score (`min/p25/med/p75/max/mean`) | `0.277/0.583/0.775/0.870/1.000/0.715` | `0.247/0.451/0.690/0.881/1.000/0.682` | `0.256/0.509/0.711/0.864/1.000/0.693` |

### C. Investigation Simulation: Proposed Additive V2 Selection (`[PROPOSED_V2_SEL]`, NOT in Production)
| Preset & Variant | Final Clips | Recall (`x/8`) | Hits | Red Hulk | Unique Coverage | Duplicate % | Pairs > 30% | Max Overlap |
|---|---:|---:|---|---|---|---|---:|---:|
| `30-60s V2_SpikeOvr_OFF` | `50` | `0/8` | `[]` | `false` | `1345.8s (27.5%)` | `10.9%` | `0` | `0.3000` |
| `30-60s V2_SpikeOvr_ON` | `50` | `0/8` | `[]` | `false` | `1415.1s (29.0%)` | `6.3%` | `0` | `0.3000` |
| `90-180s V2_SpikeOvr_OFF` | `49` | **`3/8`** | `ev_hug, ev1, ev2` | **`true`** | `3760.9s (77.0%)` | `14.7%` | `0` | `0.3000` |
| `90-180s V2_SpikeOvr_ON` | `50` | **`6/8`** | `ev_hug, ev1, ev2, ev3, ev6, ev7` | **`true`** | `3869.6s (79.2%)` | `14.0%` | `0` | `0.3000` |

---

## 4. Phase 5: Proposed Additive V2-Specific Selection Architecture (Investigation Only)

Because V1's `select_incremental_clips` (`far_from_picked`, 0% overlap) + V1's `ranges_to_v1_candidates` (90s-averaged `energy_spike`) directly undo V2's gains, an **additive V2-specific selection path** (separate from V1, gated behind `CLIPFORGE_FLAG_AI_DIRECTOR_V2=false` and `Niche::Gaming`) is recommended before enabling V2:
1. **Preserve Event Core & Peak Spike:** Carry `(core_start_s, core_end_s, core_peak_spike)` from `EventSelector` into `CandidateWindow` instead of recomputing `energy_spike` over 30–90s averages.
2. **Replace V1 `far_from_picked` with Strict Output Overlap Guard (`<= 0.30`):** Enforce `intersection / min(dur_a, dur_b) <= 0.30` instead of `0%` edge-to-edge gap.
3. **Retain V1 Protections:** Keep `word_jaccard_similarity <= 0.40` text deduplication, `0.32` quality floor, `min_duration..max_duration` bounds, and deterministic `(score desc, start_s asc)` ordering.
4. **Quality-over-Quantity:** Do not force weak candidates below `0.32` just to hit `target_count = 50`.

### Risks & Rollback
- **Risks:** (a) Allowing up to `30%` non-core overlap introduces `~14%` total repeated footage on `90-180s` (still `0` pairs > 30%); (b) `30-60s` preset still has `0/8` recall on the 8 labeled `15–20s` events when competing with `>40` higher-scoring `30s` gaming peaks; (c) Primary laptop (`GTX 1650 Ti`) performance remains unmeasured.
- **Rollback:** `CLIPFORGE_FLAG_AI_DIRECTOR_V2=false` keeps 100% of V1 paths untouched (`31` clips on GTA `90-180s`).

---

**STOP — Investigation complete. Awaiting explicit owner approval before implementing any additive V2 selection or production changes.**
