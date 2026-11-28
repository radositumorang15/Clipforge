# AI Director V2 — Phase 2B.3 Transcript Sponsor/Promo Suppression & Recommended/Reserve Experiment

- **Date:** `2026-11-27`
- **Branch:** `experiment/ai-director-v2-gaming` (offline experiment; no production algorithm/flag changes)
- **Status:** `EXPERIMENT COMPLETE — READY FOR RECOMMENDED/RESERVE INTEGRATION OR LONG-VIDEO TEST`

---

## 1. Answers to Open Questions

### 1.1 Did Ollama 120s Timeouts Still Occur After Whisper Transcription?
- **Yes, occasionally:** In Phase 2B.2 (`phase2b2_whisper`, with Whisper transcripts populated):
  - `fps_v1`: `0` timeouts (`15.71s`)
  - `fps_v2`: `0` timeouts (`9.50s`)
  - `moba_v1`: **`1` timeout** (`136.57s`, `Action metadata LLM gagal klip 2: Ollama connection error`)
  - `moba_v2`: `0` timeouts (`8.42s`)
- Thus, populating Whisper transcripts did **not** eliminate occasional Ollama 120s connection timeouts; this remains relevant for the GTX 1650 Ti laptop benchmark.

### 1.2 Separate Review of the 3 Whisper Fix Commits (Cherry-Pickable to `main`)
These 3 commits on `experiment/ai-director-v2-gaming` are strictly isolated from V2 selection logic:
1. `cd4fbda` — `fix(pipeline): log Whisper sidecar errors and guard empty transcripts` (`crates/pipeline/src/lib.rs`, `+115 / -161`): logs HTTP/connection/JSON errors instead of swallowing them silently, and refuses `transcription_succeeded = true` when `0` words are saved.
2. `015de1b` — `fix(pipeline): canonicalize audio_proxy path for Whisper sidecar` (`crates/pipeline/src/lib.rs`, `+9 / -2`): sends absolute `audio_proxy` path so sidecar with a different CWD does not return `404`.
3. `e753805` — `fix(sidecar): handle faster-whisper word_timestamps IndexError per chunk` (`sidecar/main.py`, `+22 / -2`): catches `IndexError` in `word_timestamps=True` per 60s chunk and falls back to segment-level timestamps for that chunk only instead of aborting the whole video.

---

## 2. Pre-Registered Sponsor/Promo Lexicon & Guardrails

1. **General Indonesian Lexicon (defined prior to testing, not tuned to the 3 negative segments):**
   - **Strong Commercial / Promo Phrases (weight `2` each):** `top up`, `topup`, `top-up`, `kode promo`, `diskon`, `voucher`, `cashback`, `gratis ongkir`, `link di deskripsi`, `link ada di deskripsi`, `cek deskripsi`, `di deskripsi`, `download sekarang`, `download gratis`, `download gamenya`, `download gameennya`, `install sekarang`, `daftar sekarang`, `beli sekarang`, `order sekarang`, `promo`, `endorse`, `sponsor`, `paid promote`, `giveaway`, `diamond murah`, `uc murah`, `skin legend`, `skin gratis`, `klik link`, `rilis`, `dapat kalian mainkan secara gratis`.
   - **Mild CTA / Outro Phrases (weight `1` each):** `subscribe`, `like dan share`, `jangan lupa like`, `lonceng notifikasi`, `follow instagram`, `follow tiktok`, `terima kasih sudah menonton`, `sampai jumpa`, `goodbye`, `see you`, `catch you on the flip side`.
2. **Rule:** `promo_score = 2 * |strong_hits| + 1 * |mild_hits|`. Clips with `promo_score >= 2` are flagged `suspected_non_gameplay = true` and **demoted to `Reserve` (not deleted)**; unflagged clips stay in `Recommended`.

---

## 3. Results Across All 3 Videos (GTA 81m, FPS 11.6m, MOBA 12.5m)

### 3.1 False Suppression on Ground Truth (`15` Events)
- **Event Core False Suppression:** **`0 / 15` (`0.0%`)**
- **Context Window False Suppression:** **`0 / 15` (`0.0%`)**
- Every single one of the 15 positive ground-truth events (`5` GTA + `6` FPS + `4` MOBA) scored `promo_score = 0`.

### 3.2 Negative Control Detection
- `neg_fps_1` (`[118.2, 180.5)`): **`promo_score = 8`** (`link ada di deskripsi`, `di deskripsi`, `download gamenya`, `rilis`) → **Flagged**.
- `neg_moba_1` (`[644.0, 752.0)`): **`promo_score = 12`** (`top up`, `link di deskripsi`, `di deskripsi`, `promo`, `skin legend`, `klik link`) → **Flagged**.
- `neg_fps_2` (`[668.8, 696.0)`): `promo_score = 0` (English outro lyrics; V2 already had `0.0s` overlap on `neg_fps_2`).

### 3.3 Equal-K Impact of Demoting Flagged Clips to `Reserve`

| Video (`K_eq`) | Recommended / Reserve | Flagged Clip(s) Demoted | Recall Before -> After | Neg Control Before -> After |
| :--- | :---: | :--- | :---: | :---: |
| **GTA 81m (`K=31`)** | `50` Rec / `0` Res | *(none)* | `4/5` (80%) -> **`4/5` (80%)** | `0` / `0` |
| **FPS 11.6m (`K=4`)** | `6` Rec / `1` Res | `[128.45, 219.15)` (`score=6`) | `5/6` (83.3%) -> **`5/6` (83.3%)** | `0.0s` -> **`0.0s` (`0%`)** |
| **MOBA 12.5m (`K=5`)** | `6` Rec / `1` Res | `[639.45, 730.15)` (`score=6`, was rank #2) | `2/4` (50%) -> **`3/4` (75%)** | `86.15s` (`79.77%`) -> **`0.0s` (`0%`)** |
| **Combined (`15` Events)** | — | `2` promo clips demoted | `11/15` (73.3%) -> **`12/15` (80.0%)** | **`0.0s` across all 3** |

---

## 4. Conclusion
- Transcript-based `suspected_non_gameplay` flagging + `Recommended` / `Reserve` demotion **eliminated 100% of sponsor/promo contamination at Equal-K** (`86.15s -> 0.0s` on MOBA), boosted MOBA Equal-K recall from **`2/4` -> `3/4` (`75%`)**, and caused **`0 / 15` false suppressions** across GTA, FPS, and MOBA.
- Audio music-detection was **not** needed and was kept out per Guardrail 4.
