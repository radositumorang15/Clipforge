# 06. Performance Baseline & Measurement Report (Stage -1 + Phase 0)

> Dokumen ini mencatat baseline terukur pada branch `performance-optimize` (base `a6fb24d`) beserta hasil instrumentasi non-blocking Phase 0 (`TEST-001`, `DIAG-001`).

---

## 1. Kondisi Lingkungan & Termal Hardware (VERIFIED)

| Parameter | Nilai Terukur |
|---|---|
| Device | Windows 10 Home `10.0.19045`, Intel Core i5-10300H (4C/8T), NVIDIA GTX 1650 Ti 4 GB VRAM, RAM 15.84 GB |
| NVMe SSD 0 (`WDC PC SN530`) | Idle `54–56°C`; naik ke **`69°C`** setelah 4-crate sequential Rust build `-j 2`; `TemperatureMax` historis `81°C` |
| NVMe SSD 1 (`HFM256GDJTNG`) | `43–45°C` (`TemperatureMax` `80°C`) |
| GPU Temp / VRAM | `81°C` (`392–397 MiB` / `4096 MiB` digunakan saat baseline test) |
| Build Mode | Flutter `debug` (`flutter test`), Rust `dev` (`unoptimized + debuginfo`), FFmpeg `9.0.2-full_build-www.gyan.dev` |

---

## 2. Instrumentasi Non-Blocking Phase 0 yang Ditambahkan

| Layer | File | Mekanisme & Output |
|---|---|---|
| Flutter Diagnostics | `app/lib/core/diagnostics/perf_trace.dart` | Ring-buffer 256 sampel (`kDebugMode` / `CLIPFORGE_PERF`); nol overhead release |
| Flutter Live Effects | `app/lib/core/models/timeline_effects.dart` | Sampling `TimelineEffect.activeAt` teragregasi per 60 panggilan (`effect_eval_batch_60`) |
| Flutter Persistence | `app/lib/core/motion/clip_edit_controller.dart` | Mencatat `clip_save` (`elapsedUs`, `ok`, `conflict`) per flush `PUT` |
| Flutter Player | `app/lib/core/widgets/motion_preview_player.dart` | Mencatat `motion_player_init` (`elapsedUs`, `gen`, `stale`) di `_load()` |
| Rust API Correlator | `crates/api/src/lib.rs` | Membuat `request_id = Uuid::new_v4()`, `.instrument(info_span!("preview_render_req" / "export_render_req"))`, log `cache_hit` & `total_ms` (`clipforge::perf`) |
| Rust Pipeline Stages | `crates/pipeline/src/lib.rs` | Mengukur `prepare_motion_ms`, `base_render_ms`, `behind_layer_ms`, `hook_close_ms`, `total_render_ms`, `cache_hit`, `success` pada `process_preview_render_with_progress` & `process_render_variant` |
| Rust Media / FFmpeg | `crates/media/src/lib.rs` | Mengukur `elapsed_ms` pada `run_ffmpeg` & `check_capabilities` |

---

## 3. Hasil Benchmark Terukur (Phase 0 Baseline)

### 3.1 Dart / Flutter Micro-Benchmarks (`app/test/perf/baseline_perf_test.dart`)

| Skenario Uji | Trial / Kondisi | P50 | P95 | Catatan |
|---|---|---|---|---|
| `TimelineEffect.activeAt + combinedEffectMatrix` (600 ticks @ 60fps = 10s, 6 segmen efek) | 15 trials setelah 120 warmup ticks (`PerfTrace.enabled = false`) | **Trial: `7.74 ms`** · **Per tick: `6 µs`** | **Trial: `19.03 ms`** · **Per tick: `29 µs`** | Alokasi & sort terjadi berulang 60x/s di main isolate meski matrix konstan di tiap segmen |
| `ClipEditController` 25 rapid edits (`debounceMs: 20` + 5ms mock `PUT`) | 1 trial serial coalesce | **29 ms total**, **1 PUT** (`samples=1`) | — | Terbukti coalesce berjalan di `EditorScreen`, berbeda dg `ReviewScreen` yg bypass |

### 3.2 Controlled FFmpeg Hardware Benchmark (`test_section_1080p.mp4`: `1920x1080`, `60fps`, slice `10s`)

> **Kondisi:** `test_section_1080p.mp4` (`14.12 MB`, H.264), output sementara ke scratch folder lalu dihapus segera setelah diukur. Suhu NVMe 0 sebelum = `56°C`, sesudah = `56°C` (nol kenaikan termal!).

| Benchmark | Command Ringkas | Exit Code | Durasi Wall-Clock | Speed Relatif | Output Size | Temuan Kunci |
|---|---|---|---|---|---|---|
| **CPU `blur_fill` Preview (720x1280)** | CPU decode + `boxblur=20:20` + `libx264 -preset medium -crf 15` | `0` | **`35,350 ms`** (`35.35s`) | `0.28x` | `3,067,949` B | Sangat lambat (3.5x lebih lama dari durasi klip) |
| **NVENC `blur_fill` Preview (720x1280)** | CPU decode + `boxblur=20:20` + `h264_nvenc -preset p5 -cq 15` | `0` | **`30,421 ms`** (`30.42s`) | `0.33x` | `11,064,155` B | **Hanya ~14% lebih cepat** karena filter CPU (`boxblur` + `scale`) menjadi bottleneck, GPU encoder menunggu CPU! |
| **CUVID + NVENC Smoke/Pipeline (1080p)** | `-hwaccel cuda -c:v h264_cuvid` + `h264_nvenc -preset p3` | `0` | **`1,721 ms`** (`1.72s`) | `5.81x` | `2,475,194` B | Membuktikan dekoder CUDA (`h264_cuvid`) bekerja mulus & GPU pipeline berpotensi ~17–20x lebih cepat jika filter dipindah/diringankan |
| **Learn Style Frame Grab (Saat Ini: 16x spawn)** | Loop `for 0..16 { ffmpeg -ss t -i ... -frames:v 1 }` | `0` | **`4,598 ms`** | — | 16 JPEG | Startup overhead `16x` container open |
| **Learn Style Single Pass (Kandidat)** | 1x `ffmpeg -i ... -vf fps=16/30 -frames:v 16` | `0` | **`2,530 ms`** | **45% lebih cepat** | 16 JPEG | Lebih hemat spawn pada video 30s; jauh lebih signifikan di video panjang |

---

## 4. Hasil Pemeriksaan Statis & Automated Test Baseline (`a6fb24d` + Phase 0 Instrumentation)

| Check / Command | Status | Ringkasan Output |
|---|---|---|
| `flutter analyze` (in `app/`) | **PASSED** (exit `0`, `2.9s`) | 8 `info` pre-existing, 0 warning, 0 error |
| `flutter test` (in `app/`) | **PASSED** (exit `0`, `11s`) | **64/64 tests passed** (62 lama + 2 baru di `test/perf/baseline_perf_test.dart`) |
| `cargo check -j 2 -p clipforge-media -p clipforge-pipeline -p clipforge-api` | **PASSED** (exit `0`, `4.16s`) | 0 error, 1 pre-existing warning (`crates/api/src/lib.rs:1485` unused `mut`) |
| `cargo test -j 2 -p clipforge-core --lib` | **PASSED** (`2/2`) | — |
| `cargo test -j 2 -p clipforge-pipeline --lib` | **PASSED** (`4/4`) | — |
| `cargo test -j 2 -p clipforge-api --lib` | **PASSED** (`9/9`) | — |
| `cargo test -j 2 -p clipforge-media --lib` | **PARTIAL / FAILED (`74/75`, 1 PRE-EXISTING FAIL)** | Gagal di `caption_build::tests::events_fade_words_color_keyword_and_align_by_shot` (`crates/media/src/caption_build.rs:965:9: B-roll: rata kiri`) — kode `caption_build.rs` tidak tersentuh oleh Phase 0 (berasal dari `a6fb24d`). |
| `cargo fmt --check` | **NOT RE-RUN (pre-existing FAIL)** | Banyak diff formatting bawaan repo; tidak dijalankan `cargo fmt` |
| End-to-End Daemon + Live App Bake Profiling | **NOT RUN** | Daemon (`:3000`) & Sidecar (`:8000`) tidak dijalankan interaktif saat Phase 0; runtime stage log `clipforge::perf` sudah siap merekam begitu daemon dijalankan pada Phase 1–4. |

---

## 5. Hasil Optimasi & Validasi Final (Phase 1 – Phase 8)

> Pengukuran ulang dilakukan pada kondisi akhir setelah seluruh edit Phase 1–8 selesai (branch `performance-optimize`).

### 5.1 Before / After Micro-Benchmark & Media Parity

| Skenario Uji | Phase 0 Baseline | Phase 8 Post-Optimization | Delta |
|---|---|---|---|
| **Dart `TimelineEffect.activeAt + combinedEffectMatrix` (600 ticks @ 60fps)** | `trial_p50=7.74 ms`, `trial_p95=19.03 ms`, `per_tick_p50=6 µs`, `per_tick_p95=29 µs` | **`trial_p50=2.16 ms`**, **`trial_p95=7.03 ms`**, **`per_tick_p50=1 µs`**, **`per_tick_p95=7 µs`** | **`-72.1%` P50**, **`-63.1%` P95**, **`-83.3%` tick P50** |
| **Dart `ClipEditController` 25 rapid edits** | `29 ms total`, `1 PUT` | **`21 ms total`, `1 PUT`** | Disatukan pula di `ReviewScreen` |
| **FFmpeg Proxy 720p (`test_section_1080p.mp4`, 30.07s)** | CPU `libx264`: **`6,430 ms`** (`2,354,907 B`) | NVENC `h264_nvenc -preset p1` + `+faststart`: **`4,304 ms`** (`10,773,804 B`) | **`-33.1%` lebih cepat**; `ffprobe` identik: `[h264\|1280\|720\|yuv420p 30.066667]` (`-hwaccel cuda` + CPU scale terukur `10,221 ms` karena transfer GPU->CPU, sehingga jalur proxy sengaja memakai CPU decode + NVENC) |
| **FFmpeg `learn_style` Frame Grab (16 frame @ 30s)** | 16x spawn sekuensial: **`4,598 ms`** | 1x batch pass `fps=16/30`: **`2,530 ms`** | **`-45.0%` lebih cepat** (di `styles.rs`) |

### 5.2 Hasil Uji Statis & Unit/Widget Test Final (Post-Edit)

| Check / Command | Status | Ringkasan Output |
|---|---|---|
| `flutter analyze --no-fatal-infos` (in `app/`) | **PASSED** (exit `0`, `0` error, `0` warning, `6` info bawaan) | Turun dari `8` menjadi `6` `info`; 0 isu di kode optimasi |
| `flutter test` (in `app/`) | **PASSED** (exit `0`) | **`81/81` tests passed** (termasuk `phase5_settings_and_ui_isolation_test.dart` & `phase6_ws_error_diagnostics_test.dart`) |
| `cargo check -j 2 --workspace` | **PASSED** (exit `0`) | `0` error; `1` warning pre-existing di `crates/api/src/lib.rs:1701` (`unused mut`) |
| `cargo test -j 2 -p clipforge-core --lib` | **PASSED** (exit `0`) | **`3/3` passed** (termasuk `feature_flags::tests`) |
| `cargo test -j 2 -p clipforge-scoring --lib` | **PASSED** (exit `0`) | **`9/9` passed** |
| `cargo test -j 2 -p clipforge-pipeline --lib` | **PASSED** (exit `0`) | **`11/11` passed** (`phase4_tests` termasuk failure-injection corrupt temp MP4, `storage::tests` LRU/orphan cleanup) |
| `cargo test -j 2 -p clipforge-api --lib` | **PASSED** (exit `0`) | **`10/10` passed** (termasuk `phase7_tests`) |
| `cargo test -j 2 -p clipforge-daemon --bin clipforge-daemon` | **PASSED** (exit `0`) | **`2/2` passed** (`log_ring::tests` rotasi 2MBx3 & redaksi kunci) |
| `cargo test -j 2 -p clipforge-media --lib` | **PARTIAL (`81/82`, 1 PRE-EXISTING FAIL)** | `5/5` `hw_profile::tests` & `resource_monitor::tests` lulus; 1 gagal pre-existing di `caption_build::tests::events_fade_words_color_keyword_and_align_by_shot` (`caption_build.rs:965`, tidak disentuh) |
| `cargo test -j 2 -p clipforge-motion --lib` | **PARTIAL (`37/38`, 1 PRE-EXISTING FAIL)** | `2/2` `director::cache::tests` lulus; 1 gagal pre-existing di `style::tests::learned_json_is_tolerant` (`style.rs:1983`, tidak disentuh) |
| Live `clipforge-daemon` `:3099` + `doctor` (`/health`, `/diagnostics/bundle`, `/settings/profile`, `/render/cancel`, `/ws`) | **PASSED** (`exit 0`) | Terdeteksi real: `GTX 1650 Ti` (`4096 MB` VRAM, `16220 MB` RAM, `8` thread, `profile="balanced"`, `nvenc/cuvid/qsv=Available`), `DIAG_BUNDLE` OK, runtime override `low`/`auto` OK, `/ws` connected (`type="connected"`), PostgreSQL PASS (Ollama & Python sidecar sedang offline) |
| Matrix Kompatibilitas Media & A/V Sync (`ffmpeg` / `ffprobe` via `test_section_1080p.mp4`) | **PASSED** (`exit 0`) | 1080p `libx264` & `h264_nvenc` (`av_delta=0.0s`), portrait 9:16 `1080x1920`, clip tanpa audio `-an` proxy, remux `.mov`/`.mkv -> .mp4` semuanya lulus; temp bersih |
| Suhu NVMe SSD Akhir | **AMAN** | `DeviceId 0` (`WDC PC SN530`): **`63°C`** (`Max 81°C`); `DeviceId 1`: **`45°C`** (`Max 80°C`) |
