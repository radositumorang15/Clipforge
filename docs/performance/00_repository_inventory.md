# 00. Repository Inventory — ClipForge (Stage -1 Audit)

> **Mode:** READ-ONLY AUDIT (tidak ada source code aplikasi yang diubah).  
> **Tanggal Audit:** 2026-11-25  
> **Repository Root:** `d:\flutterproject\Clipforge`  
> **Branch / Commit:** `performance-optimize` at `a6fb24d` (clean untuk tracked files; uncommitted changes user sebelumnya disimpan aman di `stash@{0}: On main: pre-pull-stash-2026-11-25`; untracked `media/`, `test_hls_speed.mp4`, `test_section_1080p.mp4`, `test_speed_1080p.mp4` dibiarkan utuh).

---

## 1. Environment, Hardware & Toolchain (VERIFIED)

| Komponen | Nilai Terverifikasi | Sumber Bukti |
|---|---|---|
| OS | Microsoft Windows 10 Home `10.0.19045` | `systeminfo` / WMI |
| CPU | Intel Core i5-10300H @ 2.50GHz (4 cores / 8 threads) | `Win32_Processor` |
| GPU 0 | Intel(R) UHD Graphics (1 GB) | `Win32_VideoController` |
| GPU 1 | NVIDIA GeForce GTX 1650 Ti Laptop GPU (4 GB VRAM) | `Win32_VideoController` |
| RAM | 15.84 GB | `Win32_ComputerSystem` |
| Storage (NVMe 0) | `WDC PC SN530 SDBPNPZ-256G-1002` — Status `Healthy` (**Temp saat idle: 55°C, TempMax tercatat: 81°C**) | `Get-PhysicalDisk`, `Get-StorageReliabilityCounter` |
| Storage (NVMe 1) | `HFM256GDJTNG-8310A` — Status `Healthy` (**Temp saat idle: 43°C, TempMax tercatat: 80°C**) | `Get-PhysicalDisk`, `Get-StorageReliabilityCounter` |
| Flutter / Dart | Flutter `3.38.9` · Dart `3.10.8` | `flutter --version` |
| Rust / Cargo | `rustc 1.97.1` · `cargo 1.97.1` (edition 2024) | `rustc --version`, `Cargo.toml` |
| FFmpeg | `ffmpeg version 9.0.2-full_build-www.gyan.dev` | `ffmpeg -version` |
| FFmpeg HW Encoders | `av1_nvenc`, `h264_nvenc`, `hevc_nvenc`, `h264_qsv`, `hevc_qsv`, `h264_amf`, `hevc_amf` | `ffmpeg -hide_banner -encoders` |
| FFmpeg CUVID Decoders | `av1_cuvid`, `h264_cuvid`, `hevc_cuvid`, `vp9_cuvid`, `vp8_cuvid`, dll. | `ffmpeg -hide_banner -decoders` |
| FFmpeg CUDA Filters | `scale_cuda`, `overlay_cuda`, `hwupload_cuda`, `colorspace_cuda`, `transpose_cuda`, `thumbnail_cuda`, dll. | `ffmpeg -hide_banner -filters` |
| NVENC Smoke Test | Synthetic 720p30 5s `h264_nvenc -preset p3` — **Exit 0** (`1,531,188` bytes) | PRD §10.6 test |
| CUVID Decode Test | **NOT RUN** (ditunda ke Phase 0 agar tidak membebani suhu SSD selama audit) | — |

---

## 2. Struktur Workspace & Jumlah File (VERIFIED)

| Layer | Lokasi | Jumlah / Anggota | Bahasa / Stack |
|---|---|---|---|
| Desktop UI | `app/lib/` (88 file `.dart`), `app/test/` (18 file `.dart`) | Entry `app/lib/main.dart`, router `app/lib/router.dart` | Flutter / Dart, Riverpod (`flutter_riverpod`), `dio`, `video_player` + `video_player_win`, `audioplayers` |
| Rust Backend Workspace | `Cargo.toml` (11 crates) | `core`, `db`, `queue`, `media`, `scoring`, `llm`, `youtube`, `pipeline`, `api`, `daemon`, `motion` (plus 11 external tests & 27 inline `#[cfg(test)]` modules) | Rust 2024, Tokio, Axum (`ws`), SQLx (PostgreSQL), Reqwest, `zip` |
| AI / Vision Sidecar | `sidecar/main.py` | 1 service file (FastAPI/Uvicorn port 8000) | Python, Faster-Whisper, OpenCV Haar, RVM ONNX / rembg |
| Database Migrations | `migrations/` | 7 file SQL (`20261031000001` s/d `20261120000001`) | PostgreSQL (port 5432) |
| Build & Ops Scripts | `build.ps1`, `scripts/` (`doctor.ps1`, `monitor_tasks.ps1`, `compare_text_motion.py`, `seed_transcripts.py`) | 5 file | PowerShell & Python |
| Workspace Data (`workspace/`) | `workspace/` (**~30.10 GB total**) | `downloads` (14,014.7 MB), `proxies` (8,975.5 MB), `renders` (2,592.04 MB), `imports` (2,158.34 MB), `previews` (1,274.49 MB), `clip_cuts` (692.77 MB), `models` (349.97 MB), `media` (35.36 MB), `thumbnails` (2.35 MB), `faces` (0.13 MB), `styles` (0.03 MB) | Media/cache/artifacts |

---

## 3. Daftar File Penting & Perannya

### 3.1 Flutter (`app/lib/`)
- **Entry & Shell**: `main.dart`, `router.dart`, `app_shell.dart`
- **Network & Bridge**: `core/network/api_client.dart` (`Dio` ke `http://127.0.0.1:3000/api/v1`), `core/network/websocket_client.dart` (**UNUSED** di UI)
- **Providers & Session**: `core/providers/clipforge_providers.dart`, `core/providers/studio_session_provider.dart`, `core/providers/media_providers.dart`, `core/providers/motion_text_providers.dart`
- **Motion & Edit Queue**: `core/motion/clip_edit_controller.dart`, `core/motion/editor_scene_source.dart`, `core/motion/motion_camera_sampler.dart`, `core/motion/motion_edit_commands.dart`, `core/motion/ease.dart`, `core/motion/flash_blur.dart`
- **Orphaned / Unused Core Editor Abstractions**: `core/editor/clip_playback_controller.dart`, `core/editor/clip_edit_session.dart`, `core/editor/trim_timeline.dart` (terverifikasi tidak di-import oleh screen manapun; hanya `trim_math.dart` yang dipakai test/model)
- **Models**: `clip.dart`, `source.dart`, `job.dart`, `caption.dart`, `clip_angle.dart`, `timeline_effects.dart`, `text_overlay.dart`, `media_overlay.dart`, `motion_text_layout.dart`, `paragraph_overrides.dart`, `gaming_layout.dart`, `pre_export_settings.dart`, `transcript_word.dart`
- **Screens**:
  - `features/library/screens/library_screen.dart` (daftar project/folder, export/import ZIP pack)
  - `features/studio/screens/studio_screen.dart` (ingest URL/file, pre-export brief, polling job, cancel job)
  - `features/review/screens/review_screen.dart` (preview klip + trim + generate AI Motion + quick angle patch + playback proxy/cut fallback)
  - `features/editor/screens/editor_screen.dart` (editor utama ~9,800+ baris: timeline, live effect preview, caption/text/angle/media, motion preview bake & idle bake, export trigger)
  - `features/export/screens/pre_export_screen.dart`, `features/settings/screens/*`, `features/schedule/screens/*`, `features/analytics/screens/*`
- **Key Widgets**: `clip_timeline.dart` (~5,016 baris), `motion_preview_player.dart`, `motion_generation_progress.dart`, `floating_progress_chip.dart`, `studio_job_overlay.dart`, `motion_text_layer.dart`, `text_overlay_layer.dart`, `capcut_caption_overlay.dart`, `angle_framed_video.dart`, `gaming_split_view.dart`, `export_dialog.dart`, `media_panel.dart`, `angle_panel.dart`

### 3.2 Rust Backend (`crates/`)
- `crates/daemon/src/main.rs`: Axum HTTP+WS server (`:3000`), worker loop PostgreSQL queue (poll 2s, stale reap 120s), cancel monitor (poll 800ms)
- `crates/api/src/lib.rs`, `ai.rs`, `pack.rs`, `media.rs`, `styles.rs`, `hook.rs`, `motion_templates.rs`: REST endpoints `/api/v1/*`, `ServeDir` `/workspace` & `/media`, `/ws` (heartbeat only)
- `crates/queue/src/lib.rs`: PostgreSQL `jobs` table (`FOR UPDATE SKIP LOCKED`, `NOTIFY clipforge_jobs`)
- `crates/pipeline/src/lib.rs`, `ingest.rs`: `PipelineOrchestrator` (ingest, transcribe/analyze, `prepare_motion_render`, `apply_behind_layers`, `process_preview_render_with_progress`, `process_render_variant`, cache key & atomic preview helper)
- `crates/media/src/lib.rs`, `transform.rs`, `motion_scene.rs`, `motion_ass.rs`, `caption*.rs`, `behind_text.rs`, `camera_director.rs`, `text_layout.rs`: FFmpeg/FFprobe process wrapper, ASS subtitle/motion generator, `check_capabilities()`
- `crates/motion/src/`: AI Director (`router.rs`, `cache.rs` ResponseCache, `capabilities.rs`, `gemini/`, `ollama.rs`, `rule_based.rs`), pacing, resolve, validate
- `crates/core/`, `crates/db/`, `crates/scoring/`, `crates/llm/`, `crates/youtube/`: Config, errors (`CoreError::Conflict`, `Cancelled`, dll.), scoring PRD, LLM client, YouTube upload

---

## 4. Perintah Build, Analisis & Test Terverifikasi

| Command | Hasil saat Audit | Catatan |
|---|---|---|
| `flutter analyze` (in `app/`) | **PASSED (Exit 0)** — 8 `info` hints, 0 errors, 0 warnings (`8.9s`) | `file_saver_io.dart`, `editor_screen.dart`, `review_screen.dart` |
| `flutter test` (in `app/`) | **PASSED (Exit 0)** — `+62: All tests passed!` (`18s`, 17 files) | `widget_test.dart` dkk. |
| `cargo check --workspace` | **PASSED (Exit 0)** — 1 warning (`unused mut` di `crates/api/src/lib.rs:1485`, `1m 53s`) | Memverifikasi seluruh 11 crates |
| `cargo fmt --check` | **FAILED (Exit 1)** — diff formatting pre-existing di banyak file (`crates/api/build.rs`, `ai.rs`, `prd_evaluation_test.rs`, dll.) | **TIDAK dijalankan `cargo fmt`** karena mode read-only |
| `cargo test --workspace` | **INTERRUPTED / NOT COMPLETED** | Terhenti saat compile test targets akibat SSD thermal shutdown (`WDC PC SN530` menyentuh `81°C`); sengaja tidak diulang selama Stage -1 read-only |

