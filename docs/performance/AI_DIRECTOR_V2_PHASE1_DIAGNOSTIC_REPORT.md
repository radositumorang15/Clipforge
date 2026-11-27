# AI Director v2 — Phase 1 Diagnostic Report: Event-Based Candidate Selection

**Acuan PRD:** [PRD_Clipper_AI_Director_v1.2_Focused_Additive_Optimization.md](file:///d:/flutter_project/Clipforge/docs/performance/PRD_Clipper_AI_Director_v1.2_Focused_Additive_Optimization.md)  
**Tanggal:** 2026-11-26  
**Status Fase:** **Selesai (Eksperimen Diagnostik Read-Only di `scratch/` — ZERO perubahan pada kode produksi Rust, Python Sidecar, skema DB, threshold produksi, FFmpeg, paket, maupun feature flag `V2`).**

---

## 1. Baseline Architecture

Pada jalur produksi saat ini (`Niche::Gaming`, `duration_preset = "90-180s"`, `target_clip_count = 50`):
1. `FfmpegMedia::extract_audio_rms_profile` ([crates/media/src/lib.rs](file:///d:/flutter_project/Clipforge/crates/media/src/lib.rs#L639)) mengekstrak RMS audio per 1 detik.
2. `build_event_peak_windows` ([crates/scoring/src/niche.rs](file:///d:/flutter_project/Clipforge/crates/scoring/src/niche.rs#L196-L256)) mencari puncak lokal (`spike > 0.12` terhadap rata-rata ±20 detik), mengurutkan skor spike tertinggi, menyaring dengan `min_gap = (135 * 0.6).clamp(8, 25) = 25.0s`, membatasi **maksimal 80 puncak**, lalu memperluas tiap puncak (`pre_roll=5s, post_roll=5s`) menjadi **jendela `90.0s`** (`[peak - 45, peak + 45]`).
3. `select_diverse_shortlist` ([crates/scoring/src/lib.rs](file:///d:/flutter_project/Clipforge/crates/scoring/src/lib.rs#L229-L301)) mengambil `k1 = 160` dalam 3 pass memakai [`calculate_overlap`](file:///d:/flutter_project/Clipforge/crates/scoring/src/lib.rs#L428-L442) (`inter_len / min(dur_a, dur_b)` dengan ambang `0.45`, `+0.12`, `+0.08`) -> menghasilkan **62 kandidat sebelum LLM**.
4. `select_incremental_clips` ([crates/scoring/src/lib.rs](file:///d:/flutter_project/Clipforge/crates/scoring/src/lib.rs#L624)) menyaring lagi dengan `adaptive_min_gap_s = 5.0s` dan `overlap > 0.32` -> menghasilkan **31 klip final**.

**Verifikasi Angka `62` Kandidat Sebelum LLM:** Simulasi replikasi baseline di `scratch/phase1_full_experiments.py` menghasilkan tepat **`shortlist = 62`** sebelum LLM dan **`final = 31`** klip (identik 100% dengan log job produksi `ded0ec55-8584-4dc8-9b35-9f8642581a8a`), sekaligus mengonfirmasi bahwa `62` terjadi pada keluaran `select_diverse_shortlist` (tahap tepat sebelum evaluasi `OllamaLlm`).

---

## 2. Experimental Methodology & Guardrails

- **Sumber Uji:** Video GTA 81 menit (`e44eae63-9821-4897-a8de-6ff868e2757b.mp4`, durasi `4887s`, `max_rms = 0.6035`, `499` puncak RMS lokal `spike > 0.12`).
- **Skrip Diagnostik (Read-Only di `scratch/`):** `build_source_cache.py`, `phase1_sim.py`, `phase1_full_experiments.py`, `phase1_detail_trace.py`.
- **Proteksi Regresi (§8):** Pengukuran ini hanya mencakup sumber GTA (`Gaming`). Validasi lintas kategori (`Podcast`, `Comedy`, `General`) tetap **PENDING** sampai tersedia sumber representatif kategori tersebut.

---

## 3. Parameter Configurations (Experiments A–D)

| Eksperimen / Varian | `min_gap` Peak | Cap Peak | Deduplikasi Overlap | Konstruksi Batas Output |
|---|---|---|---|---|
| **Baseline** | `25.0s` | `80` | Output `inter/min_dur <= 0.45` (shortlist), `<= 0.32` (final) | `[peak - 45, peak + 45]` (`90s`) |
| **Variant A** | `15.0s` | `80` | Sama dgn Baseline | Sama dgn Baseline (`90s`) |
| **Variant B** | `10.0s` | `80` | Sama dgn Baseline | Sama dgn Baseline (`90s`) |
| **Variant C** | `8.0s` | `80` | Sama dgn Baseline | Sama dgn Baseline (`90s`) |
| **Variant D (Event-Core)** | Tanpa fixed gap (`core proximity >= 6s` & `core_ov <= 0.35`) | `140` | Event-core `inter/min_dur <= 0.35` + Output `IoU <= 0.45` | `[core_s - 12, core_e + 12]` diperluas proporsional ke `min_dur` (`30s` / `60s` / `90s`) |

---

## 4. Candidate Counts & Comparison Tables (Experiments A, B, D)

*Total puncak audio lokal awal (`spike > 0.12`): **499** puncak.*

| Varian | Retained Peaks | Rejected Peaks | Shortlist (Pra-LLM) | Final Clips | `ev_hug` Shortlist | `ev_hug` Final | Labeled Recovered (Final) | Duplicate Rate (Final) | Avg Max Output Overlap | Waktu Eksekusi |
|---|---|---|---|---|---|---|---|---|---|---|
| **Baseline (25s)** | 78 | 56 (`min_gap`) | **62** | **31** | `True` (via `pk_4548`) | **`False`** | **6 / 8** | 0.00 | 0.38 | 2.5 ms |
| **Variant A (15s)** | 78 | 24 (`min_gap`) | 51 | 30 | `True` | **`False`** | 4 / 8 | 0.00 | 0.30 | 2.2 ms |
| **Variant B (10s)** | 78 | 14 (`min_gap`) | 48 | 30 | `True` | **`False`** | 3 / 8 | 0.00 | 0.25 | 2.1 ms |
| **Variant C (8s)** | 77 | 12 (`min_gap`) | 48 | 30 | `True` | **`False`** | 3 / 8 | 0.00 | 0.25 | 2.0 ms |
| **Variant D (Core, shortlist only)** | 120 | 27 (`same_core`) | 90 | — | `True` | — | 7 / 8 (shortlist) | 0.34 | 0.59 | 7.0 ms |
| **Variant D + Final IoU<=0.45** | 140 | — | 90+ | **50 / 50** | `True` | **`True`** | **6 / 8** | **0.02** | **0.34** | < 10 ms |

**Temuan Kunci Experiment A:**
Memperkecil `min_gap` (`25s -> 15s -> 10s -> 8s`) **tanpa** memisahkan event-core justru **memperburuk** hasil (`shortlist: 62 -> 51 -> 48 -> 48`, `recall: 6/8 -> 3/8`) karena 80 slot puncak habis terisi beberapa spike dari adegan tempur yang sama, lalu digugurkan oleh filter overlap jendela `90s`.

---

## 5. Red Hulk Recovery Trace (Experiment B)

Jejak per-kandidat di sekitar pelukan Red Hulk (`4530.4s – 4537.4s`):

| Sistem | Candidate ID | Event Core | Output Window | Covers Hug | Score | Blocker / Overlap | Keputusan & Alasan |
|---|---|---|---|---|---|---|---|
| **Baseline** | `pk_4483` | `[4478.0, 4488.0]` | `[4438.0, 4528.0]` | `False` | `0.849` | `-` | **`FINAL_KEEP`** |
| **Baseline** | `pk_4512` | `[4507.0, 4517.0]` | `[4467.0, 4557.0]` | `True` | `0.433` | `pk_4483` (`ratio=0.678`, `iou=0.513`) | **`REJ_SHORTLIST`** (`ratio > 0.45`) |
| **Baseline** | `pk_4532` | `[4527.0, 4537.0]` | Tidak terbentuk | — | — | `pk_4512` (`gap=20s < 25s`) | **Dibuang di `build_event_peak_windows`** |
| **Baseline** | `pk_4548` | `[4543.0, 4553.0]` | `[4503.0, 4593.0]` | `True` | `0.548` | `pk_4591` (`ratio=0.522`, `iou=0.353`) | **`SHORTLIST_ONLY_REJ_FINAL`** (gugur di `overlap > 0.32`) |
| **Baseline** | `pk_4591` | `[4586.0, 4596.0]` | `[4546.0, 4636.0]` | `False` | `1.000` | `-` | **`FINAL_KEEP`** |
| **Variant D** | `ev_4467` | `[4466.0, 4468.0]` | `[4425.2, 4515.2]` | `False` | `0.844` | `-` | **`FINAL_KEEP`** |
| **Variant D** | **`ev_4522`** | `[4522.0, 4524.0]` | **`[4481.2, 4571.2]`** | **`True`** | `0.417` | Tidak melebihi `core_ov` & `IoU<=0.45` | **`FINAL_KEEP` — Red Hulk hug tercakup utuh!** |
| **Variant D** | `ev_4591` | `[4590.0, 4592.0]` | `[4549.2, 4639.2]` | `False` | `1.000` | `-` | **`FINAL_KEEP`** |

---

## 6. Experiment C: Clip Boundary Extension (`min_dur` 30s, 60s, 90s)

Pengujian konstruksi batas output di atas Event-Core (`core_ov <= 0.35`, `out_ov_cap = 0.78` pada shortlist):

| Preset `min_dur` | Shortlist | Avg Duration | Avg Output Overlap | Duplicate Rate (`>0.60`) | `ev_hug` Covered | Labeled Full-Span Covered |
|---|---|---|---|---|---|---|
| **`30s`** | 115 | `30.1s` | `0.29` | `0.09` | **`True`** | `1 / 8` *(karena 6 event lain durasi adegannya 24–44s > 30s)* |
| **`60s`** | 104 | `60.0s` | `0.49` | `0.27` | **`True`** | `5 / 8` |
| **`90s`** | 90 | `90.0s` | `0.59` | `0.34` | **`True`** | `7 / 8` *(turun ke `0.02` dup saat final `IoU <= 0.45`)* |

---

## 7. Experiment D: Additional Labeled Events (8 Kejadian Terverifikasi Manual)

Seluruh event diverifikasi secara visual lewat contact sheet FFmpeg dan profil RMS (`scratch/hulk_trace/ev1..ev7` + `hug_5fps`):

| ID | Jenis Kejadian | Core Timestamp | Top Peak RMS (`spike`) | Kategori Suara | Baseline Final | Variant D Final (`IoU<=0.45`) |
|---|---|---|---|---|---|---|
| **`ev_hug`** | Character Interaction (Red Hulk Hug) | `4530.4s – 4537.4s` | `4532s` (`0.4095`) | Kuat | **`False` (MISSED)** | **`True` (RECOVERED)** |
| **`ev1`** | Weak Audio / Cek HP & Jalan ke Klub | `352.0s – 364.0s` | `355s` (`0.2490`) | Lemah | `False` | **`True` (RECOVERED)** |
| **`ev2`** | Dialogue & Player Reaction (Backstage) | `526.0s – 554.0s` | `550s` (`0.3301`) | Sedang | `True` | `True` |
| **`ev3`** | Weak Audio / Gym Bench Press (Lucia) | `1814.0s – 1854.0s` | `1846s` (`0.2620`) | Lemah | `True` | `False` *(terkalahkan puncak aksi di top-50 RMS)* |
| **`ev4`** | Humor & Weak Audio (Celana Gemes) | `2252.0s – 2296.0s` | `2286s` (`0.2684`) | Lemah | `True` | `False` *(terkalahkan puncak aksi di top-50 RMS)* |
| **`ev5`** | Combat (Warehouse Gunfight & Water) | `3262.0s – 3288.0s` | `3296s` (`0.3341`) | Sedang-Kuat | `True` | `True` |
| **`ev6`** | Dialogue & Offroad Chase (Billy) | `3852.0s – 3882.0s` | `3876s` (`0.2853`) | Sedang | `True` | `True` |
| **`ev7`** | Surprise & Reaction (Car Explosions) | `4464.0s – 4488.0s` | `4483s` (`0.5466`) | Sangat Kuat | `True` | `True` |

---

## 8. Duplicate, False-Positive & Performance Analysis

- **Duplicate Rate:** Tanpa guard IoU output pada seleksi akhir, perluasan ke `90s` menghasilkan `dup = 0.34` (`34%` pasangan overlap `> 0.60`). Dengan menggabungkan **event-core deduplication (`core_ov <= 0.35`)** + **output IoU guard (`IoU <= 0.45`)**, `dup` turun menjadi **`0.02`** (1 pasangan) sambil memenuhi penuh target **`50/50`** klip!
- **False-Positive / Weak-Audio Starvation:** Ketika hanya mengandalkan skor RMS audio (`Variant D`), event tenang seperti `ev3` (gym) dan `ev4` (humor wardrobe) tetap tersisih di top-50 karena tidak ada kandidat berbasis **transkrip/konteks independen** dan **kuota sumber** (§8 PRD).
- **Performance:** Seluruh simulasi seleksi berjalan dalam **`2.0 – 7.3 ms`** di CPU (overhead nol terhadap GPU/VRAM GTX 1650 Ti 4 GB).

---

## 9. Recommended Algorithm (Untuk Phase 2)

Terapkan arsitektur aditif 5-tahap di balik feature flag `CLIPFORGE_FLAG_AI_DIRECTOR_V2=false`:
1. **Event Detection Multi-Source Independen:**
   - Audio RMS event detector (tanpa `min_gap` tetap berbasis durasi output; pakai clustering inti kejadian).
   - Transcript/Context event detector independen (penting untuk `ev3`, `ev4`, dan dialog penting agar tidak kalah oleh audio RMS).
2. **Event Core Identification:** Tentukan `[core_s, core_e]` dari aktivitas sinyal asli, terpisah dari durasi output preset.
3. **Event-Level Deduplication:** Deduplikasi kejadian identik berdasarkan `core_overlap <= 0.35` dan kedekatan inti kejadian.
4. **Clip Boundary Construction:** Bungkus `[core_s - pre_context, core_e + post_context]` lalu perluas ke `min_duration` preset (`30s`/`60s`/`90s`) di dalam batas `[0, duration_s]`.
5. **Source-Aware Shortlist + Final Output IoU Guard (`IoU <= 0.45`):** Jamin kuota sumber audio & transkrip masuk shortlist, lalu gunakan `IoU <= 0.45` pada tahap akhir agar tidak muncul duplikat berlebih maupun kehilangan momen seperti `pk_4548`.

---

## 10. Risks, Limitations & Proposed Integration Points

- **Keterbatasan:** Validasi baru mencakup 1 video Gaming 81 menit (`e44eae63-9821-4897-a8de-6ff868e2757b`). Performa pada Podcast, Comedy, dan video minim suara murni (yang mungkin membutuhkan visual spike) belum diuji.
- **Proposed Additive Integration Points (untuk fase berikutnya yang disetujui):**
  - [crates/core/src/feature_flags.rs](file:///d:/flutter_project/Clipforge/crates/core/src/feature_flags.rs): tambah `ai_director_v2: bool` (`CLIPFORGE_FLAG_AI_DIRECTOR_V2`, default `false`).
  - Modul aditif baru di `crates/scoring/src/` (mis. `event_union.rs`) dan `crates/pipeline/src/` (mis. `director_v2.rs`) dengan fallback otomatis ke pipeline V1 bila V2 OFF atau gagal.
  - **File Produksi yang Akan Membutuhkan Titik Integrasi Minimal di Fase Mendatang:** [crates/core/src/feature_flags.rs](file:///d:/flutter_project/Clipforge/crates/core/src/feature_flags.rs), [crates/pipeline/src/lib.rs](file:///d:/flutter_project/Clipforge/crates/pipeline/src/lib.rs) (satu cabang dispatch ber-flag), serta [crates/scoring/src/lib.rs](file:///d:/flutter_project/Clipforge/crates/scoring/src/lib.rs) (re-export modul baru).

---

**STOP — Menunggu persetujuan eksplisit Anda atas hasil Phase 1 dan rencana implementasi sebelum memulai Phase 2 atau mengubah source code produksi apa pun.**
