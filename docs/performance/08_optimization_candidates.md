# 08. Prioritized Optimization Candidates & Approval Questions (Stage -1 Audit)

> Setiap kandidat di bawah terhubung langsung ke temuan `VERIFIED` / `OBSERVED`, Requirement ID PRD §18, dan fase implementasi PRD §6/§27. **Tidak ada kandidat yang boleh dieksekusi sebelum Stage -1 disetujui dan Phase terkait diotorisasi secara eksplisit.**

---

## Ringkasan Prioritas

| Priority | Kandidat | Phase PRD | Requirement IDs |
|---|---|---|---|
| **P0** | 0. Benchmark & Safe Telemetry Instrumentation (Per-crate, SSD-safe) | Phase 0 | `TEST-001`, `DIAG-001` |
| **P0** | 1. Penyatuan Save Queue di `ReviewScreen` & Debounce State Lokal tanpa Full Invalidation | Phase 1 | `STATE-001`, `STATE-002`, `UI-001` |
| **P0** | 2. Transparansi Bake/Job Progress Nyata (Hapus Fake Curve & "Bake idle" ambigu) | Phase 1 / Task | `TASK-001`, `TASK-002`, `TASK-003`, `UI-002` |
| **P0** | 3. Player Lifecycle & Preview Request Identity (`await dispose` + `_gen` guard + `clip_cuts` fallback di Editor) | Phase 2 | `PREV-001`, `PREV-002` |
| **P0** | 4. Export Atomic Temp Write + Output `ffprobe` Validation + Cancel + Streaming Download | Phase 4 / 8 | `REND-001`, `REND-002`, `SAFE-001`, `SAFE-002`, `MEDIA-001` |
| **P0** | 5. Bounded Media Concurrency, Worker Reaper Timeout Fix (120s -> 600s + heartbeat) & Hardware Capability Smoke Test | Phase 5 / 6 | `HW-001`, `HW-002`, `RES-002` |
| **P1** | 6. Isolasi Rebuild 60fps & Memoisasi `TimelineEffect.activeAt` + `ClipTimeline` drag state | Phase 3 | `UI-001` |
| **P1** | 7. Optimalisasi Pipeline Rust/FFmpeg (`prepare_motion_render` cache, `learn_style` single-pass, `pack.rs` proxy NVENC+faststart, deterministic SHA-256 cache key) | Phase 4 / 6 / 7 | `CACHE-001`, `REND-001`, `RES-001` |
| **P1** | 8. Reduksi I/O SSD & Thermal Protection (Sidecar matte I/O & cache span, cleanup `packs/` & `imports/` temp, bounded `previews`/`proxies` TTL) | Phase 4 / 5 / 7 | `RES-001`, `CACHE-001`, `SAFE-002` |
| **P2** | 9. Event-Driven Transport (`/ws` job/bake push + `PG LISTEN`) menggantikan HTTP polling | Phase 1 / 4 | `TASK-001`, `DIAG-001` |
| **P2** | 10. Adopsi / Konsolidasi `ClipPlaybackController` & Pembersihan Dead Code `core/editor/` | Phase 2 / 3 | `PREV-001` |

---

## Detail Kandidat Optimasi (8 Poin Wajib PRD & Master Prompt)

### [P0-1] Serialized Save Queue di `ReviewScreen` & Optimistic State Sync (Phase 1 — `STATE-001`, `STATE-002`)
- **Current behavior:** `ReviewScreen._handleTimelineSpecPatch` (`review_screen.dart:706-755`) mem-bypass `ClipEditController` dan langsung `await updateClipData(...)` dengan `edit_rev` snapshot, lalu bergantung pada `clipsProvider` invalidation.
- **Evidence & Confirmed Bottleneck:** `VERIFIED` di `review_screen.dart:738-755` dan `editor_screen.dart` (yg sudah pakai `ClipEditController`). Geser angles (180ms) + trim (150ms) bersamaan berpotensi memicu HTTP `409 Conflict` tanpa mekanisme adopsi `edit_rev` otomatis.
- **Files / Functions Likely Affected:** `app/lib/features/review/screens/review_screen.dart` (`_handleTimelineSpecPatch`, `_handleTrim`, `_handleAnglesChanged`), `app/lib/core/motion/clip_edit_controller.dart`.
- **Expected Benefit:** Nol kehilangan edit saat drag/geser cepat di Review, tidak ada `409 Conflict` snackbar palsu, dan pengurangan reload full `clipsProvider`.
- **Existing Behavior to Preserve:** Kontrak JSON `PUT /api/v1/clips/{id}`, perilaku merge `captions.overrides`, handling `motion_rev` conflict.
- **Risks & Regressions:** Kesalahan sinkronisasi `_trimOverrides` lokal jika user langsung keluar ke Editor sebelum queue flush.
- **Required Tests:** Unit test queue ordering & 409 recovery di `clip_edit_controller_test.dart`, widget test rapid trim+angles di `review_screen_test.dart`.
- **Rollback Plan:** Revert pemanggilan ke `_handleTimelineSpecPatch` lama tanpa menyentuh backend.

### [P0-2] Transparansi Bake/Job Progress Nyata & Eliminasi Fake Curves (Phase 1 / Task — `TASK-001`, `TASK-002`, `TASK-003`, `UI-002`)
- **Current behavior:** `editor_screen.dart:3455` melabeli auto-bake aktif sebagai `'Bake idle'`; `_pollWorkChip` (`3383`) & `MotionGenerationProgress` (`114`) menggambar kurva eksponensial palsu saat server `percent == null`; backend `api/src/lib.rs:1849` memetakan 80% FFmpeg menjadi 66% total sambil menulis detail `"Bake FFmpeg 80%"`.
- **Evidence & Confirmed Bottleneck:** `VERIFIED` langsung menjawab keluhan **"Bake Idle 66% / FFmpeg 80%"**.
- **Files / Functions Likely Affected:** `app/lib/features/editor/screens/editor_screen.dart` (`_beginWorkChip`, `_pollWorkChip`), `app/lib/core/widgets/motion_generation_progress.dart`, `app/lib/core/widgets/floating_progress_chip.dart`, `crates/api/src/lib.rs` (`preview_render_handler`).
- **Expected Benefit:** Pengguna melihat status akurat (`Auto-Bake Berjalan`, `Antre`, `Mempersiapkan`, `Render FFmpeg 80%`, `Menunggu/Stalled`) + elapsed time nyata tanpa persentase fiktif.
- **Existing Behavior to Preserve:** Chip tetap dapat di-drag/dismiss dan tidak menghalangi editing Live Preview saat auto-bake berjalan.
- **Risks & Regressions:** Perubahan tipe JSON progress jika field lama dihapus — hindari dengan mempertahankan field lama & menambah `active_phase` / `ffmpeg_pct` secara backward-compatible (atau minta approval jika mengubah kontrak DTO).
- **Required Tests:** Widget test UI state chip untuk queued / preparing / active indeterminate / percentage / stalled / error / cancelled.
- **Rollback Plan:** Restore teks & formula progress di Flutter & `preview_render_handler`.

### [P0-3] Player Lifecycle Guard, Atomic `await dispose`, & Editor Clip-Cut Fallback (Phase 2 — `PREV-001`, `PREV-002`)
- **Current behavior:** `EditorScreen._setupVideoForClip` (`editor_screen.dart:3656`) & `MotionPreviewPlayer.didUpdateWidget` (`motion_preview_player.dart:195`) memanggil `dispose()` tanpa `await`; `EditorScreen` punya typo path `D:/flutter_project/...`, tidak menjaga seluruh jalur load dengan `_gen` token, dan tidak memiliki fallback `clip_cuts`/`downloads` sebagaimana `ReviewScreen` (`review_screen.dart:412+`); `_loadMotionPreview` tidak punya pre-request generation token di foreground.
- **Evidence & Confirmed Bottleneck:** `VERIFIED` menyebabkan preview tertahan hasil lama, tabrakan decoder MediaFoundation Windows, atau preview kosong saat membuka klip hasil import ZIP.
- **Files / Functions Likely Affected:** `editor_screen.dart` (`_setupVideoForClip`, `_loadMotionPreview`), `motion_preview_player.dart` (`_load`, `didUpdateWidget`), potensial reuse `clip_playback_controller.dart`.
- **Expected Benefit:** Hanya hasil preview/controller terbaru yang di-attach; kegagalan render tidak menghapus preview valid sebelumnya; klip hasil ZIP import juga aman diputar di Editor.
- **Existing Behavior to Preserve:** Sinkronisasi playback master timeline <-> `MotionPreviewPlayer`, range trimming playback, retry saat proxy masih di-generate di background.
- **Risks & Regressions:** Deadlock/delay sebentar jika `await dispose()` lambat di Windows; perlu urutan dispose -> init + generation check agar tidak freeze UI.
- **Required Tests:** Async race tests (rapid clip switch & rapid parameter edit where older response finishes later -> older discarded), failure fallback retention test.
- **Rollback Plan:** Feature flag / revert per fungsi pada `_setupVideoForClip` & `MotionPreviewPlayer`.

### [P0-4] Export Atomic Temp Write, `ffprobe` Validation, Cancel, & Streamed Download (Phase 4/8 — `REND-001`, `REND-002`, `SAFE-001`, `SAFE-002`)
- **Current behavior:** `process_render_variant` (`pipeline/src/lib.rs:3244`) menulis output final langsung ke `renders/{clip_id}[_plain].mp4` tanpa `.tmp.mp4` dan tanpa verifikasi stream; `_ExportProgressDialog` tidak memiliki Cancel; `download_clip_handler` (`api/src/lib.rs:2049`) membaca seluruh MP4 ke RAM dengan `tokio::fs::read`.
- **Evidence & Confirmed Bottleneck:** `VERIFIED` di `pipeline/src/lib.rs:3107-3280`, `api/src/lib.rs:1960-2055`, `export_dialog.dart:210-348`.
- **Files / Functions Likely Affected:** `crates/pipeline/src/lib.rs` (`process_render_variant`), `crates/api/src/lib.rs` (`render_clip_handler`, `download_clip_handler`), `app/lib/features/editor/widgets/export_dialog.dart`.
- **Expected Benefit:** Nol output final korup yang tertimpa jika gagal/batal; lonjakan RAM saat download hilang; pengguna dapat membatalkan Export yang macet/terlalu lama.
- **Existing Behavior to Preserve:** Preset bitrate/CRF, resolusi, `libass` subtitle burn-in, hook/close footage, varian `motion` vs `plain`, copy lokal desktop via `render_path`.
- **Risks & Regressions:** Perubahan endpoint cancel export jika ditambahkan membutuhkan endpoint baru (perubahan API additive — aman jika disetujui).
- **Required Tests:** Export cancellation + preservation of prior valid MP4, corrupt/0-byte temp file rejection test, HTTP range/stream download test, media output equivalence (`ffprobe` stream/duration/A-V sync).
- **Rollback Plan:** Kembalikan direct write & download handler lama via commit terisolasi.

### [P0-5] Hardware Detection Smoke Test, Bounded Concurrency & Reaper Fix (Phase 5/6 — `HW-001`, `HW-002`, `RES-002`)
- **Current behavior:** `FfmpegMedia::check_capabilities()` (`media/src/lib.rs:180`) men-spawn `ffmpeg` tiap dipanggil hanya untuk cek substring `"nvenc"`, tanpa smoke test encode/decode, tanpa cache profil device, tanpa batas konkurensi global Preview vs Export vs Ingest, dan `daemon` me-reap job setiap `120s` (`daemon/src/main.rs:121`).
- **Evidence & Confirmed Bottleneck:** `VERIFIED` di `media/src/lib.rs:180-250` & `daemon/src/main.rs:121`; diperkuat fakta target laptop memiliki GTX 1650 Ti 4 GB VRAM & NVMe yg mencapai 81°C saat beban paralel.
- **Files / Functions Likely Affected:** `crates/media/src/lib.rs`, `crates/daemon/src/main.rs`, `crates/pipeline/src/lib.rs`, `crates/motion/src/director/capabilities.rs`.
- **Expected Benefit:** Eliminasi spawn FFmpeg berulang untuk deteksi, fallback `libx264` yang terjamin aman saat NVENC penuh/gagal, pencegahan CPU/VRAM/SSD thrashing antar job serentak, tidak ada job transkrip/render panjang yg ter-reap prematur di 120s.
- **Existing Behavior to Preserve:** Aplikasi tetap jalan tanpa GPU NVIDIA (`nvidia-smi` opsional); fallback software otomatis; final export quality tidak diturunkan.
- **Risks & Regressions:** Jika concurrency terlalu sempit (mis. 1 slot penuh memblok preview oleh ingest), preview bisa terasa antre — mitigasi dengan priority/preemption (Preview meng-preempt background proxy/pack atau memiliki slot prioritas terpisah).
- **Required Tests:** Unit test capability matrix + fallback saat smoke test gagal; stress test preview cancel + export + ingest queue; reaper heartbeat test >120s.
- **Rollback Plan:** Toggle env/config flag `CLIPFORGE_HW_PROFILE` / concurrency limits ke default sebelumnya.

### [P1-6] Isolasi Rebuild 60fps & Memoisasi `TimelineEffect.activeAt` + `ClipTimeline` (Phase 3 — `UI-001`)
- **Current behavior:** `EditorScreen` & `ReviewScreen` memanggil `TimelineEffect.activeAt(clip.editSpec, ms)` (parse + sort + `List<double>` matrix multiplication) dan `_buildRightShadowOverlay` di dalam `ValueListenableBuilder<int>` pada tick `60fps`; `ClipTimeline._dragUpdate` & `_zoomTo` me-rebuild 5,016 baris widget lewat `setState`.
- **Evidence & Confirmed Bottleneck:** `VERIFIED` (`timeline_effects.dart:79-187`, `editor_screen.dart:4999, 5696`, `clip_timeline.dart:1549, 1740`).
- **Files / Functions Likely Affected:** `timeline_effects.dart`, `editor_screen.dart`, `review_screen.dart`, `clip_timeline.dart`, `motion_text_layer.dart`, `text_overlay_layer.dart`.
- **Expected Benefit:** Frame time playback & scrub di bawah 16.7ms (60fps), GC pressure turun drastis.
- **Existing Behavior to Preserve:** Presisi fade/blend effect & teks di setiap frame, interaksi drag/snap/zoom timeline.
- **Risks & Regressions:** Cache interval effect yg basi setelah edit effect intensity/duration jika tidak di-invalidate saat `editSpec` berubah.
- **Required Tests:** Benchmark UI frame time before/after, unit test kesamaan matrix output `TimelineEffect` sebelum vs sesudah memoization.
- **Rollback Plan:** Kembalikan evaluasi langsung di `activeAt`.

### [P1-7] Optimasi Pipeline Rust/FFmpeg & Cache Key Deterministik (Phase 4/6/7 — `CACHE-001`, `REND-001`)
- **Current behavior:**
  - `learn_style_handler` (`api/src/styles.rs:84-97`) men-spawn 17+ FFmpeg sekuensial.
  - `pack.rs:1049` pakai `generate_proxy_video` (CPU `libx264`, tanpa `+faststart`, langsung tulis tanpa `.tmp`).
  - `preview_cache_key` pakai `DefaultHasher` (tidak terjamin stabil lintas versi Rust).
  - `prepare_motion_render` selalu query DB + `ffprobe` ulang.
  - `composite_behind` & `hook/close` bookend melakukan multi-pass re-encode terpisah.
- **Evidence & Confirmed Bottleneck:** `VERIFIED` di sumber masing-masing.
- **Files / Functions Likely Affected:** `crates/api/src/styles.rs`, `crates/api/src/pack.rs`, `crates/pipeline/src/lib.rs`, `crates/media/src/lib.rs`.
- **Expected Benefit:** Learn Style berkali lipat lebih cepat (1–2 pass FFmpeg); proxy pack import kompatibel NVENC + `+faststart` + atomic `.tmp`; preview cache hit rate lebih tinggi dan konsisten antar update build.
- **Existing Behavior to Preserve:** Format style JSON, kompatibilitas pack ZIP v1/v2, kualitas visual compositing `behind` & bookends.
- **Risks & Regressions:** Penggabungan filtergraph/NVENC bisa mengubah pixel format atau memory VRAM di 4 GB GPU; wajib uji A/B visual & `ffprobe`.
- **Required Tests:** Unit test deterministic SHA-256 cache key & invalidasi per parameter; integration test learn_style output schema; quality parity test bookend & proxy.
- **Rollback Plan:** Kembalikan fungsi per-subsystem (flag per optimasi).

### [P1-8] Reduksi I/O SSD, Thermal Safety & Temp Storage Cleanup (Phase 4/5/7 — `RES-001`, `CACHE-001`, `SAFE-002`)
- **Current behavior:** `workspace/` sudah `30.10 GB` tanpa auto-prune; `pack.rs:598` membiarkan ZIP export di `packs/`; `apply_behind_layers` membuang `matte_dir` setiap kali selesai sehingga span tak berubah tetap mengulang tulis & baca `.pgm` masif di NVMe; tidak ada pemantauan suhu/disk space.
- **Evidence & Confirmed Bottleneck:** `VERIFIED` di kode & pengukuran disk (`30.10 GB`, NVMe `81°C` max).
- **Files / Functions Likely Affected:** `crates/api/src/pack.rs`, `crates/pipeline/src/lib.rs`, `sidecar/main.py`, modul storage cleanup baru (LRU/TTL untuk `packs/`, `imports/` yatim, `previews/` lama — **jangan pernah sentuh `sources` video asli user atau `renders/` tanpa izin!**).
- **Expected Benefit:** Pengurangan signifikan write amplification ke NVMe SSD, penurunan puncak suhu laptop, bebas kehabisan disk.
- **Existing Behavior to Preserve:** Video sumber, clip proyek tersimpan, dan hasil render final user TIDAK PERNAH terhapus otomatis secara diam-diam.
- **Risks & Regressions:** Penghapusan file yang masih direferensikan tab/player aktif jika tidak cek lock/active timestamp.
- **Required Tests:** Test retention policy (skip active/locked files, tidak sentuh media sumber, bersihkan temp `.tmp` & `packs/` lama).
- **Rollback Plan:** Nonaktifkan auto-cleanup scheduler lewat config flag.

### [P2-9 & P2-10] WebSocket Push + `PG LISTEN` & Konsolidasi `ClipPlaybackController`
- **Current behavior:** `/ws` & `WsClient` idle; polling HTTP 400ms–2000ms dipakai di Studio, Editor, Export, Daemon; `ClipPlaybackController` sudah ada di `core/editor/` namun belum dipakai.
- **Expected Benefit & Risks:** Mengurangi HTTP noise & latensi queue wake-up hingga <50ms, namun perubahan transport event lebih luas (Phase 1/2/4 setelah P0 stabil).

---

## Status Implementasi Akhir (Phases 0–8 + PRD §§13–31 Lengkap)

- **Implemented (`[P0-1]` – `[P2-9]` & Enterprise Controls):**
  - **Phase 1 & 2:** `ClipEditController` + `ReviewScreen` save serialization, penghapusan fake progress curves & `'Bake idle'`, fase progress jujur (`phase`, `stage_percent`), `await dispose()` + `_gen` cancellation guard + `local-source` fallback, event push `/ws` via `AppState.events_tx` dengan monotonic `event_sequence` stale-event guard (§14.10), propagasi `X-Request-Id` / `X-Session-Id` (§24), dan chip progres global + tombol Batalkan + indikator antre/alasan lambat via `activeBakeTaskProvider` & `StudioJobOverlayHost` (§14.11–§14.12).
  - **Phase 3:** `EffectStateCache` 60fps memoization, skip `_buildRightShadowOverlay` jika `fadeMs <= 0`, serta `RepaintBoundary` & empty fast-path di `MotionTextLayer`, `TextOverlayLayer`, dan `ClipTimeline` (`_RulerPainter`, `_ShadePainter`, `_playhead`), serta async `CfThumbnail` probing.
  - **Phase 4:** Deterministic FNV-1a cache key, export atomic `.tmp.mp4` + `ffprobe` validation + `POST /api/v1/clips/{id}/render/cancel`, streaming `download_clip_handler`, single-pass `learn_style`, in-memory `FaceTrack` LRU (32), persistent disk cache `person-matte` (`workspace/previews/mattes/`), dan thumbnail per trim `{clip_id}_{start_ms}.jpg`.
  - **Phase 5 & 6:** `hw_profile` dengan deteksi CPU/RAM/GPU/VRAM (`Win32_VideoController` + optional `nvidia-smi`), smoke test paralel (`h264_nvenc`/`qsv`/`amf`/`cuvid`), `MediaPriority` (`Interactive` > `Background`), `ChildJobGuard` Windows job-object (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`), rantai fallback penuh (`NVENC -> QSV -> AMF -> libx264`) + session failure flags, UI override profil & diag bundle viewer ter-redaksi (`/api/v1/diagnostics/bundle`) di `SettingsScreen`, `TaskFailureReport` 7-bagian (§13.7), resolusi draft adaptif per profil (`Low`/`Balanced`/`High`), `ResourceMonitor` (`GlobalMemoryStatusEx`/`GetDiskFreeSpaceExW` + hysteresis) tiap 5 detik, feature flags `CLIPFORGE_FLAG_*`, rotating log `2MBx3`, dan reaper daemon `120s -> 600s`.
  - **Phase 7:** `storage::cleanup_orphan_temps_on_boot` & `storage::enforce_disk_cache_budgets` (LRU `previews/`, `previews/mattes/`, `thumbnails/` dengan `active_grace` 5 menit dan proteksi total `downloads/`/`proxies/`/`renders/`), auto-cleanup `workspace/packs/*.zip` + `workspace/imports/*`, serta memory caps `ResponseCache` & `AppState.motion_progress`.
- **Sisa Batasan / Verifikasi Fisik Luar Ruang Lingkup Sesi Headless:**
  - Konsolidasi internal `ClipPlaybackController` sengaja tidak dipaksakan untuk menghindari risiko regresi state screen yang sudah stabil (`ReviewScreen` / `EditorScreen` sudah memakai `_gen` + `await dispose()`).
  - Pengujian fisik pada PC spek lain (RTX 3060 PC, Low-spec CPU-only PC), GUI interaktif visual manual / screenshot soak 10+ klip beruntun, serta live end-to-end dengan layanan eksternal Python Sidecar (`:8000`) + Ollama (`:11434`) belum dijalankan dalam sesi headless ini.

