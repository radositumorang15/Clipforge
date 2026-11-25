# 04. FFmpeg, Subprocess & Resource Lifecycle (Stage -1 Audit)

> Inventaris seluruh child process yang di-spawn oleh ClipForge beserta ownership, progress, concurrency, timeout, cleanup, dan dampaknya pada CPU, GPU, RAM, dan **suhu NVMe SSD**.

---

## 1. Inventaris Subprocess (PRD §17.4 E — VERIFIED)

| Process | Pemanggil (File & Fungsi) | Lifecycle & Ownership | Concurrency Limit | Progress & Stdout/Stderr | Cancellation & Cleanup | Risiko & Temuan Kritis |
|---|---|---|---|---|---|---|
| **FFmpeg — Preview / Export Render** | `crates/media/src/lib.rs`: `render_clip`, `render_clip_with_ass`, `render_clip_with_motion` | Spawn via `tokio::process::Command` -> `run_ffmpeg` | **Preview:** Per-clip mutex (`preview_lock`) saja; antar klip berbeda **UNBOUNDED!**<br>**Export:** **UNBOUNDED!** Jalan langsung di HTTP handler! | `-progress pipe:1` dibaca line-by-line bila `progress: Some(...)`; stderr dikumpulkan | `kill_on_drop(true)`. Jika `select!` Preview cancel terpicu, child FFmpeg di-kill oleh Tokio runtime saat `Child` drop | **CRITICAL:** 2 klip Preview + 1 Export + 1 Ingest Proxy dapat men-spawn **4 proses FFmpeg + CPU x264/boxblur berat bersamaan**, memanaskan CPU & menulis ratusan MB ke SSD |
| **FFmpeg — Proxy 720p / 360p / Audio** | `ingest.rs` (`process_ingest` via `generate_proxy_video_with_progress`) & `pack.rs:1049` (`generate_proxy_video`) | `tokio::spawn` di `pack.rs`; inside worker di `ingest` | 1 worker ingest, atau background unbounded saat multi ZIP import | `with_progress`: parse `-progress pipe:1` + `h264_nvenc` + `+faststart`.<br>`generate_proxy_video` (dipakai `pack.rs`): **CPU `libx264 fast`**, no progress, no faststart, no `.tmp` | `kill_on_drop` (hanya jika task drop; `pack.rs` detach `tokio::spawn`!) | `pack.rs` memakai jalur CPU lambat + tidak atomic + detached task |
| **FFmpeg — Behind Composite & Bookends** | `crates/media/src/lib.rs`: `composite_behind`, `cut_to_ranges`, `append_tail_video`, `prepend_head_video` | Spawn langsung oleh `PipelineOrchestrator` | Sekuensial per span dalam 1 klip | `progress: None` (tidak ada pelaporan progress FFmpeg granular di fase ini!) | `kill_on_drop` | 1) Setiap span `behind` (chunk max 8s) & `hook/close` men-**re-encode ulang seluruh video** ke file baru;<br>2) `composite_behind` tidak pakai NVENC secara seragam atau re-encode multi-pass I/O ke SSD |
| **FFmpeg — Learn Style** | `crates/api/src/styles.rs:84-97`: `learn_style_handler` (`count_scene_cuts`, `grab_frame` x16) | Langsung di HTTP handler `/api/v1/styles/learn` | Sekuensial per request | Tidak ada progress (`await` full spawn 17+ kali!) | Tidak ada cancel | **17+ subprocess FFmpeg berturut-turut** hanya untuk ambil 16 sampel frame + scene detection |
| **FFmpeg — Capabilities Check** | `crates/media/src/lib.rs:180`: `check_capabilities` | Dipanggil berulang saat render/preview | Tidak di-cache | Spawn `ffmpeg -filters` + `ffmpeg -encoders` tiap panggilan | Output dibaca lalu dibuang | Hanya cek substring `"nvenc"`, **tidak ada smoke test**, tidak cek QSV/AMF/CUVID/VRAM |
| **FFprobe** | `crates/media/src/lib.rs`: `probe_duration`, `probe_dimensions`, `probe_has_audio` | Short-lived sync wait (`Command::output().await`) | Dipanggil berkali-kali termasuk saat `prepare_motion_render` | Stdout JSON/CSV | Selesai cepat | `prepare_motion_render` me-reprobe dimensi bahkan saat tidak berubah (`CACHE-001` gap) |
| **yt-dlp** | `crates/pipeline/src/ingest.rs` | Spawn di `process_ingest` | Maks 1 worker (`JobQueue`) | Parse stdout progress -> DB `jobs` | `kill_on_drop(true)` saat job cancel | Bagian file `.part` di `workspace/downloads/` terus terakumulasi jika tidak dikelola (**14.01 GB saat ini**) |
| **Python Sidecar (`uvicorn`)** | Eksternal (`build.ps1` / `sidecar/main.py`) | Standalone daemon di `:8000` | Single FastAPI process; `BackgroundTasks` Whisper & sync OpenCV/ONNX endpoints | HTTP polling `/v1/transcribe/{id}` untuk Whisper; sync HTTP untuk `/v1/faces` & `/v1/person-matte` | Endpoint cancel untuk `/v1/transcribe/{id}`; **tidak ada cancel untuk matte/faces** | `/v1/person-matte` menuliskan **hingga 900 frame uncompressed `.pgm` grayscale ke temp dir SSD per chunk** (`MATTE_MAX_FRAMES=900`, ~1–2 MB/frame -> GB traffic I/O!) |

---

## 2. Analisis Termal SSD & Storage Pressure (OBSERVED + VERIFIED)

- **Bukti Hardware Saat Audit (`Get-StorageReliabilityCounter`)**:
  - `WDC PC SN530` (NVMe 0, OS/Workspace): suhu idle sudah `55°C`, dan **`TemperatureMax` tercatat `81°C`** (sesuai laporan user bahwa laptop mengalami force-close akibat SSD panas saat kompilasi test workspace paralel).
  - `HFM256GDJTNG` (NVMe 1): suhu idle `43°C`, **`TemperatureMax` tercatat `80°C`**.
- **Penyebab Tekanan I/O SSD di Aplikasi & Toolchain (VERIFIED)**:
  1. `workspace/` saat ini memakan **~30.10 GB** tanpa TTL/eviction otomatis: `downloads/` (14.01 GB), `proxies/` (8.98 GB), `renders/` (2.59 GB), `imports/` (2.16 GB — termasuk `imports/{uuid}/` & `packs/{uuid}_*.zip` dari `pack.rs:598` yang dikomentari `"untuk sekarang biarkan di packs/"`!), `previews/` (1.27 GB).
  2. Pipeline `apply_behind_layers` menulis ratusan frame `.pgm` mentah per span di sidecar lalu FFmpeg membaca & meng-encode video berulang-ulang per span.
  3. Export `download_clip_handler` (`crates/api/src/lib.rs:2049`) melakukan `tokio::fs::read` (seluruh file ke RAM) lalu Flutter menyalinnya lagi ke `Downloads/`.
  4. `cargo test --workspace` secara paralel mengompilasi 11 crate + 38 unit/integration binary di drive NVMe sekaligus -> puncak thermal NVMe controller.
  5. **Kebijakan Audit & Fase Selanjutnya**: Selama verifikasi di laptop ini, hindari menjalankan `cargo test --workspace` penuh sekaligus; jalankan per-crate/targeted test (`cargo test -p clipforge-media`, dll.) dan batasi `-j` jobs jika suhu NVMe naik, serta prioritaskan penghapusan file sementara & pembatasan I/O duplikat di Phase 4/5/7.

