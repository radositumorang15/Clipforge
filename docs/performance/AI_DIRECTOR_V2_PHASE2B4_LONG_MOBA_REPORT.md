# AI Director V2 — Phase 2B.4 Long-Video MOBA Validation Report (102.4m)

- **Date:** `2026-11-27`
- **Branch / Commit:** `experiment/ai-director-v2-gaming` (`a177f84`)
- **Binary:** `D:\flutter_project\Clipforge\target_ab_2b3\release\clipforge-daemon.exe`
- **Binary SHA-256:** `C336D318488E7FE89B0194E4E2184F8FAAE3BA945BE60B333DBEABF044E25DB3`
- **Source Video:** `D:\clipforge_ab_work\sources\long_moba_uE1jSLv-g0Y.mp4` (`6142.0s` / `102.4m`, R7 Tatsumaki)
- **Source SHA-256:** `7A30806A1FC1B538F9CD518343DB225FFADC175299473D1D54BD2BAE47ED05A3`
- **Ground Truth Reference:** [AI_DIRECTOR_V2_PHASE2B4_LONG_MOBA_GROUND_TRUTH.md](file:///d:/flutter_project/Clipforge/docs/performance/AI_DIRECTOR_V2_PHASE2B4_LONG_MOBA_GROUND_TRUTH.md) (**10 events**, all visually & owner-verified in-game)

---

## 1. Execution, Whisper & `Reserve` Tier Verification

| Run | Tx Words | Tx Dur (`s`) | Selector Dur (`s`) | Ollama+Fin (`s`) | Ollama Fails | Total Elapsed (`s`) | Clips (`prov_v2`) | Tier Split (`Rec / Res`) | Guard Skips | Max Overlap | Peak VRAM / RAM |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| `long_moba_v1` | `8,046` | `611.20s` | `0.26s` | `435.36s` | `6` | `1060.88s` (`17.7m`) | `28` (`0/28`) | — | `0` | `0.0000` | `5179 MB` / `24.1 MB` |
| `long_moba_v2` | `7,852` | `613.79s` | `70.59s` | `626.51s` | `6` | `1322.95s` (`22.0m`) | `28` (`28/28`) | **`15` Rec / `13` Res** | `2` | **`0.2834`** | `4677 MB` / `17.8 MB` |

- **`Reserve` Tier End-to-End Verification:** PostgreSQL & `/api/v1/sources/{id}/clips` returned **`15` `recommended` clips followed by `13` `reserve` clips** (`tier_order_ok = true`).

---

## 2. Equal-K, Random Baseline & Negative-Control Comparison

Both V1 and V2 naturally produced **`28` clips** (`K=28`), giving a direct Equal-K comparison at full output as well as at `K=15` (`Recommended` cap):

| Slice | `K` | Gross Dur (`s`) | Unique Cov (`s` / `%`) | Event Core Recall | Hit IDs | Max Overlap | `neg_lm_1` (CTA) | `neg_lm_2` (Outro) | Lobby/Draft Touch |
| :--- | :---: | :---: | :---: | :---: | :--- | :---: | :---: | :---: | :---: |
| **V1 Full (`K=28`)** | 28 | `2539.3s` | `2539.3s` (`41.34%`) | `4/10` (`40.0%`) | `lm_12, lm_10, lm_05, lm_14` | `0.0000` | `0.0s` | `15.40s` (`42.8%`) | `1` (`24.4s`) |
| **V2 Full (`K=28`)** | 28 | `2539.6s` | `2488.25s` (`40.51%`) | **`5/10` (`50.0%`)** | `lm_12, lm_08, lm_05, lm_13, lm_14` | `0.2834` | `0.0s` | `19.15s` (`53.2%`) | `1` (`27.5s`) |
| **Random (`K=28`)** | 28 | — | `40.44%` | `3.372/10` (`33.72%`) | *(2,000 sims)* | — | — | — | — |
| **V1 Top 15 (`K=15`)** | 15 | `1360.5s` | `1360.5s` (`22.15%`) | `1/10` (`10.0%`) | `lm_14` | `0.0000` | `0.0s` | **`0.0s` (`0%`)** | `1` (`24.4s`) |
| **V2 Recommended (`K=15`)** | 15 | `1360.5s` | `1348.55s` (`21.96%`) | **`3/10` (`30.0%`)** | `lm_08, lm_13, lm_14` | `0.1080` | `0.0s` | `19.15s` (`53.2%`) | **`0` (`0.0s`)** |
| **Random (`K=15`)** | 15 | — | `21.92%` | `1.770/10` (`17.70%`) | *(2,000 sims)* | — | — | — | — |

---

## 3. Key Findings on 102.4m Generalization

1. **V2 Beats V1 & Random at Equal-K on Long MOBA:**
   - At `K=28` (slightly lower unique coverage `40.51%` vs `41.34%`): **V2 `5/10` (`50%`)** > **V1 `4/10` (`40%`)** > **Random `3.37/10` (`33.7%`)**.
   - At `K=15` (`Recommended` tier): **V2 `3/10` (`30%`)** > **Random `1.77/10` (`17.7%`)** > **V1 `1/10` (`10%`)**, with **`0` lobby/draft clips** in V2 `Recommended`.
2. **`Reserve` Tier & Overlap Guard:**
   - End-to-end `15 Recommended` + `13 Reserve` persisted cleanly in PostgreSQL with `tier_order_ok = true` and `0` pairs > `0.30` (`max_ov = 0.2834`).
3. **Remaining Gaps Observed:**
   - `neg_lm_2` outro (`"Thank you guys sudah nonton. Sampai jumpa..."`) was not caught by the Indonesian-only phrase `"terima kasih sudah menonton"` (`suspected_non_gameplay = 0`), leaking `19.15s` into `Recommended`.
   - `6` Ollama metadata failures occurred in both V1 and V2 across 28 clips (`~21%` failure rate under sustained load), reinforcing the need to monitor Ollama stability during the GTX 1650 Ti laptop benchmark.
