# AI Director v2 — Phase 0 Mandatory Repository & Event Trace Audit

**Acuan PRD:** [PRD_Clipper_AI_Director_v1.2_Focused_Additive_Optimization.md](file:///d:/flutter_project/Clipforge/docs/performance/PRD_Clipper_AI_Director_v1.2_Focused_Additive_Optimization.md) (§18 & §19 Phase 0)  
**Tanggal Audit:** 2026-11-26  
**Status Fase:** **Selesai (Read-Only Trace & Audit — Tidak ada perubahan source code, konfigurasi, threshold, paket Python/Rust, database, maupun cache).**

---

## 1. Konfirmasi Kepatuhan Aturan Phase 0 (§18.1)

- **Lokasi PRD:** Dipindahkan ke [docs/performance/PRD_Clipper_AI_Director_v1.2_Focused_Additive_Optimization.md](file:///d:/flutter_project/Clipforge/docs/performance/PRD_Clipper_AI_Director_v1.2_Focused_Additive_Optimization.md).
- **Zero Package Install:** Tidak ada `pip install` atau perubahan `sidecar/requirements.txt` / `Cargo.toml` / `pubspec.yaml` (`pg8000` sudah ada di Python sistem sebelum audit; hanya dicek secara pasif via `importlib.util.find_spec`).
- **Skrip Diagnostik Read-Only di Luar Repo:** Seluruh skrip diagnostik sementara ditempatkan di folder `scratch/` konversasi (`phase0_trace.py`, `phase0_rms_sim.py`, `phase0_overlap_sim.py`) dan hanya melakukan operasi baca (`SELECT` / `GET` / `ffmpeg` pipe ke memori / contact sheet ke `scratch/`).

---

## 2. Repository Map & Sequence (§18.2)

| Komponen / Peran | File Path & Simbol Aktual |
|---|---|
| **AI Director Entry Point** | [crates/pipeline/src/lib.rs](file:///d:/flutter_project/Clipforge/crates/pipeline/src/lib.rs#L1008) (`process_transcribe_and_analyze`, `process_incremental_analyze` L1392) |
| **Studio UI Options & Trigger** | [studio_screen.dart](file:///d:/flutter_project/Clipforge/app/lib/features/studio/screens/studio_screen.dart#L50-L73) (`_selectedNiche`, `_nicheOptions`, `_startPipeline` L432) |
| **Niche & Gaming Resolver** | [crates/core/src/models.rs](file:///d:/flutter_project/Clipforge/crates/core/src/models.rs#L383-L581) (`enum Niche`, `is_speech_centric`, `is_event_centric`); [crates/scoring/src/niche.rs](file:///d:/flutter_project/Clipforge/crates/scoring/src/niche.rs#L34-L80) (`NicheProfile::for_niche`) |
| **Audio RMS & Peak Detection** | [crates/media/src/lib.rs](file:///d:/flutter_project/Clipforge/crates/media/src/lib.rs#L639) (`extract_audio_rms_profile`); [crates/scoring/src/niche.rs](file:///d:/flutter_project/Clipforge/crates/scoring/src/niche.rs#L196-L256) (`build_event_peak_windows`) |
| **Candidate-Window Construction** | [crates/scoring/src/niche.rs](file:///d:/flutter_project/Clipforge/crates/scoring/src/niche.rs#L94-L105) (`build_windows`: `SentenceGroups`, `EventPeaks`, `Sliding`) |
| **Candidate Shortlist Selection** | [crates/scoring/src/lib.rs](file:///d:/flutter_project/Clipforge/crates/scoring/src/lib.rs#L229-L301) (`select_diverse_shortlist`, dipanggil dari `crates/pipeline/src/lib.rs:1833` dengan `k1 = (needed_count * 4).clamp(20, 160)`) |
| **Overlap & Deduplication Filtering** | [crates/scoring/src/lib.rs](file:///d:/flutter_project/Clipforge/crates/scoring/src/lib.rs#L428-L465) (`calculate_overlap`, `non_maximum_suppression`), [#L555-L594](file:///d:/flutter_project/Clipforge/crates/scoring/src/lib.rs#L555-L594) (`is_duplicate_of_existing`, `filter_non_duplicate_candidates`) |
| **Transcript Candidate Generation** | [crates/scoring/src/niche.rs](file:///d:/flutter_project/Clipforge/crates/scoring/src/niche.rs#L134-L194) (`sentence_ends`, `build_sentence_group_windows`), `window_text` / `nearest_window_text` (`L259-L290`) |
| **CLIP / Visual Model Check** | [sidecar/main.py](file:///d:/flutter_project/Clipforge/sidecar/main.py#L380-L383) (`visual_score` stub konstan `0.5`); [sidecar/requirements.txt](file:///d:/flutter_project/Clipforge/sidecar/requirements.txt#L1-L28) |
| **Ollama Request & Parsing** | [crates/llm/src/lib.rs](file:///d:/flutter_project/Clipforge/crates/llm/src/lib.rs#L86-L358) (`OllamaLlm::evaluate_window_text`, `generate_metadata_action_clip` L108) |
| **Scoring & Ranking** | [crates/scoring/src/lib.rs](file:///d:/flutter_project/Clipforge/crates/scoring/src/lib.rs#L306-L362) (`compute_composite_score_advanced`), [#L499-L521](file:///d:/flutter_project/Clipforge/crates/scoring/src/lib.rs#L499-L521) (`apply_climax_boost`) |
| **Incremental Clip Selection** | [crates/scoring/src/lib.rs](file:///d:/flutter_project/Clipforge/crates/scoring/src/lib.rs#L491-L496) (`adaptive_min_gap_s`), [#L624-L655](file:///d:/flutter_project/Clipforge/crates/scoring/src/lib.rs#L624-L655) (`select_incremental_clips`) |
| **Clip Extraction & Preview Render** | [crates/pipeline/src/lib.rs](file:///d:/flutter_project/Clipforge/crates/pipeline/src/lib.rs#L3224-L3643) (`process_preview_render`, `process_render_variant`); [crates/media/src/lib.rs](file:///d:/flutter_project/Clipforge/crates/media/src/lib.rs) |
| **Review Persistence** | [crates/api/src/lib.rs](file:///d:/flutter_project/Clipforge/crates/api/src/lib.rs#L1485-L1525) (`approve_clip`, `reject_clip`); [review_screen.dart](file:///d:/flutter_project/Clipforge/app/lib/features/review/screens/review_screen.dart) |
| **Task Progress & Cancellation** | [crates/api/src/lib.rs](file:///d:/flutter_project/Clipforge/crates/api/src/lib.rs#L2550-L2749) (`TaskProgressTracker`); [studio_job_overlay.dart](file:///d:/flutter_project/Clipforge/app/lib/core/widgets/studio_job_overlay.dart) |
| **Hardware Profile & GPU Info** | [crates/media/src/hw_profile.rs](file:///d:/flutter_project/Clipforge/crates/media/src/hw_profile.rs#L357-L501) (`hardware_capabilities`) |
| **Feature Flags** | [crates/core/src/feature_flags.rs](file:///d:/flutter_project/Clipforge/crates/core/src/feature_flags.rs#L7-L62) (`FeatureFlags`) |

---

## 3. Penjelasan Status Query `transcript_words` (§18.3)

- **Error `phase0_trace.py` (`pg8000`):** Query SQL langsung ke PostgreSQL `127.0.0.1:5432/clipforge` gagal dengan `pg8000.exceptions.DatabaseError: {'C': '28P01', 'M': 'password authentication failed for user "postgres"'}` karena `DATABASE_URL` tidak tersedia di environment shell audit (dan tidak boleh melakukan bypass kredensial).
- **Dampak Kejujuran Data:** Kata transkrip pada tabel `transcript_words` di luar 31 klip terpilih berstatus **tidak dapat diaudit via SQL langsung** (tidak pernah disimpulkan "tidak ada transkrip").
- **Data Transkrip yang Berhasil Diverifikasi via REST API (`GET /api/v1/clips/{id}/transcript`):**
  Karena user sebelumnya memperluas klip `171513c1-4b9f-40e6-8ce0-f6d87ee20f4f` hingga `4513.835s – 4636.40s` dan klip `47f8e674-a034-455b-b388-e8c9ffbc598c` mencakup `4437.70s – 4528.40s`, seluruh rentang kejadian pelukan **`4515s – 4555s`** tetap terbaca di REST API `/transcript`:
  - `4525.51s – 4526.81s`: `"Ya, kamu teman -kawan."`
  - `4532.35s – 4532.87s`: `"Kebajikan!"`
  - `4535.65s – 4536.37s`: `"Kekerasan, Kel."` *(ucapan "peluk" oleh streamer ditranskrip Whisper menjadi `"Kel."` / `"pelu."`)*
  - `4542.95s – 4543.87s`: `"Kekerasan, Kel."`
  - `4544.05s – 4545.09s`: `"Cari aku. Cari aku."`

---

## 4. Timestamp Halus Kejadian Red Hulk Hug (`e44eae63-9821-4897-a8de-6ff868e2757b.mp4`)

Diperiksa menggunakan contact sheet FFmpeg resolusi **`fps=5` (0,2 detik per frame)** pada `4527.0s – 4540.8s` (`hug_5fps_4527_4541.jpg`):
- **Persiapan / membuka tangan:** `4527.0s – 4530.2s` (karakter berjalan masuk ke pelukan mulai `4529.0s`).
- **Pelukan inti (Red Hulk memeluk karakter):** **`4530.4s – 4537.4s`** (**durasi inti `7,0s`**).
- **Melepas pelukan & berdiri:** `4537.6s – 4539.6s`.

*(Klip terpilih `7cdfafbb-4d48-45ba-a7d1-047139e9a710` pada `4660.7s – 4751.4s` `"Masuk Motel, Status Gampang Banget"` adalah adegan motel setelahnya yang hanya menyebut Red Hulk secara lisan, bukan adegan pelukan.)*

---

## 5. Verifikasi Kode `min_gap = 25.0s` & Rumus Overlap (Ratio vs IoU) (§18.4)

### A. `min_gap = 25.0s` di `build_event_peak_windows`
Di [crates/scoring/src/niche.rs](file:///d:/flutter_project/Clipforge/crates/scoring/src/niche.rs#L221):
```rust
let min_gap = (target * 0.6).clamp(8.0, 25.0);
```
Dengan `duration_preset = "90-180s"` -> `min_duration = 90.0`, `max_duration = 180.0`, `target = ((90.0 + 180.0) / 2.0).clamp(15.0, 4886.92) = 135.0` -> `min_gap = (135.0 * 0.6).clamp(8.0, 25.0) = 25.0` detik.
- Puncak audio tepat di tengah pelukan **`t = 4532s`** (`spike = 0.4095`, rank `#21/499`) **langsung dibuang di `build_event_peak_windows`** karena berjarak `20.0s < 25.0s` dari puncak rank `#10` (`t = 4512s`).

### B. Rumus Overlap Aktual di Rust vs IoU
Di [crates/scoring/src/lib.rs](file:///d:/flutter_project/Clipforge/crates/scoring/src/lib.rs#L248-L250) (`select_diverse_shortlist`, ambang `overlap_threshold = 0.45` dari `crates/pipeline/src/lib.rs:1833`) memanggil [`calculate_overlap`](file:///d:/flutter_project/Clipforge/crates/scoring/src/lib.rs#L428-L442):
```rust
pub fn calculate_overlap(start_a: f64, end_a: f64, start_b: f64, end_b: f64) -> f64 {
    let inter_start = start_a.max(start_b);
    let inter_end = end_a.min(end_b);
    let inter_len = (inter_end - inter_start).max(0.0);

    let dur_a = end_a - start_a;
    let dur_b = end_b - start_b;
    let min_dur = dur_a.min(dur_b);

    if min_dur > 0.0 { inter_len / min_dur } else { 0.0 }
}
```
Rust memakai **rasio terhadap durasi minimum (`inter_len / min(dur_a, dur_b)`)**, **BUKAN IoU** (`inter_len / union_len`).

Untuk `Niche::Gaming` (`pre_roll_s = 5.0`, `post_roll_s = 5.0`, `min_duration = 90.0` di [crates/scoring/src/niche.rs](file:///d:/flutter_project/Clipforge/crates/scoring/src/niche.rs#L57-L63), [#L236-L248](file:///d:/flutter_project/Clipforge/crates/scoring/src/niche.rs#L236-L248)), tiap puncak membentuk jendela `[peak - 45.0, peak + 45.0]` (durasi `90.0s`):
- Kandidat terambil #1: **`peak 4483`** (`rank #6`) -> `[4438.0, 4528.0]` (`47f8e674`, berakhir `4528.40s`)
- Kandidat terambil #2: **`peak 4591`** (`rank #18`) -> `[4546.0, 4636.0]` (`171513c1` sebelum trim manual)

Hasil simulasi exact (`phase0_overlap_sim.py`, ambang `0.45`):

| Pasangan Kandidat | Pembilang (`inter_len`) | Penyebut Ratio (`min_dur`) | **Ratio Aktual Rust** | Penyebut IoU (`union_len`) | **IoU** |
|---|---|---|---|---|---|
| **`peak 4512` `[4467, 4557]`** vs `peak 4483` `[4438, 4528]` | `61.0` | `90.0` | **`0.6778` (> 0.45 -> REJECT)** | `119.0` | **`0.5126` (> 0.45 -> REJECT)** |
| **`peak 4548` `[4503, 4593]`** vs `peak 4591` `[4546, 4636]` | `47.0` | `90.0` | **`0.5222` (> 0.45 -> REJECT)** | `133.0` | **`0.3534` (<= 0.45 -> KEEP)** |
| **`peak 4548` `[4503, 4593]`** vs `peak 4483` `[4438, 4528]` | `25.0` | `90.0` | **`0.2778` (<= 0.45 -> KEEP)** | `155.0` | **`0.1613` (<= 0.45 -> KEEP)** |

**Kesimpulan Terbukti:**
1. **`min_gap = 25.0s`** (`crates/scoring/src/niche.rs:221`) membuang puncak tepat pada pelukan (`t = 4532s`).
2. **`calculate_overlap` (`inter_len / min_dur > 0.45`)** membuang jendela tetangga `[4503, 4593]` (`0.5222 > 0.45`), padahal di bawah **IoU** jendela `[4503, 4593]` (`0.3534 <= 0.45`) **seharusnya selamat** dan mencakup penuh pelukan `4530.4s–4537.4s`.

---

## 6. Verifikasi CLIP (§18.5) & Rencana Lanjut Setelah Persetujuan

- **Status CLIP:** **`Not present`** (`sidecar/requirements.txt` tidak memuat paket CLIP; `sidecar/main.py:380-383` `/v1/visual-score` adalah stub `0.5` yang tidak dipanggil).
- **Catatan untuk Phase 1 Setelah Persetujuan:** Karena kejadian pelukan Red Hulk terbukti memiliki puncak audio kuat (`t = 4532s`, `spike = 0.4095`, rank `#21/499`), langkah awal setelah Phase 0 disetujui adalah **simulasi diagnostik non-maximum suppression per kejadian (IoU vs ratio + `min_gap`) dan pemisahan durasi event vs panjang klip output**, sedangkan spike model visual (`MobileViCLIP-Tiny` / `CLIP`) dapat ditunda hingga ada contoh kejadian benar-benar sunyi.

**Berhenti di sini sesuai gerbang Phase 0 — menunggu persetujuan Anda sebelum melanjutkan.**
