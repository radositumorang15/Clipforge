# 01. Architecture Map — ClipForge (Stage -1 Audit)

> Dokumen ini memetakan integrasi nyata Flutter ↔ Rust ↔ FFmpeg ↔ PostgreSQL ↔ Python Sidecar berdasarkan source code aktual (`VERIFIED`). Tidak ada FFI atau JNI; seluruh komunikasi UI ke backend menggunakan **HTTP REST (`Dio`) + Static File Server (`ServeDir`)**, sementara Rust berkomunikasi dengan FFmpeg melalui **subprocess `tokio::process::Command`**, PostgreSQL via **SQLx**, dan AI/CV sidecar via **HTTP (`reqwest`)**.

---

## 1. Topologi Sistem Aktual (VERIFIED)

```mermaid
flowchart LR
    UI["Flutter Desktop App (Windows)\napp/lib/main.dart"] -->|"HTTP REST :3000/api/v1/*\n(Dio client)"| API["Rust Axum API\ncrates/api/src/lib.rs"]
    UI -.->|"ws://127.0.0.1:3000/ws\n(DEFINED di websocket_client.dart, UNUSED)"| API
    UI -->|"HTTP Range Stream / Local File\n/media/* & /workspace/*"| API
    API -->|"SQLx Pool & Jobs Enqueue"| PG["PostgreSQL :5432\ntables: sources, clips, jobs, style_presets"]
    WK["Rust Worker Loop\ncrates/daemon/src/main.rs\n(Poll 2s SKIP LOCKED)"] -->|"Poll & Update"| PG
    WK -->|"PipelineOrchestrator"| PIPE["Rust Pipeline & Media\ncrates/pipeline + crates/media"]
    API -->|"Direct Render / Preview / Style\n(DI LUAR JobQueue!)"| PIPE
    PIPE -->|"spawn subprocess\ntokio::process::Command"| FF["FFmpeg / FFprobe 9.0.2\n(CPU libx264 / libass / optional h264_nvenc)"]
    PIPE -->|"HTTP :8000/v1/*"| SID["Python FastAPI Sidecar\nsidecar/main.py\n(Whisper CUDA, OpenCV Haar, RVM ONNX)"]
    PIPE -->|"HTTP :11434 / HTTPS"| LLM["Ollama / Gemini AI Director\ncrates/motion/src/director"]
```

---

## 2. Module Map (PRD §17.4 A)

| Module / File | Responsibility | Public Entry Points | Upstream / Downstream Deps | State Ownership | Async Behavior | Tests / Gaps | Risk | Evidence |
|---|---|---|---|---|---|---|---|---|
| `app/lib/main.dart` | Entry desktop Windows, register `WindowsVideoPlayer`, bungkus root dengan `StudioJobOverlayHost` | `main()`, `ClipForgeApp` | `app_shell`, `studio_job_overlay` | `ProviderScope` root | Sync init | Covered lightly (`widget_test.dart`) | Low | `main.dart:1-45` |
| `app/lib/core/network/api_client.dart` | Satu-satunya bridge aktif Flutter -> Rust HTTP REST (`127.0.0.1:3000/api/v1`) | `dioProvider`, `apiClientProvider`, `resolveMediaUrl` | Dipanggil semua screen & `clipforge_providers` | Stateless config (`receiveTimeout: 45m`) | Async `Dio` requests | Tidak ada integration mock test | Medium | `api_client.dart:1-222` |
| `app/lib/core/network/websocket_client.dart` | Client WebSocket ke `/ws` | `WsClient`, `wsClientProvider`, `wsEventsProvider` | **0 caller di `app/lib/`** | `StreamController.broadcast` | Reconnect loop | **NOT TESTED / DEAD CODE** | Low | `websocket_client.dart:1-206` |
| `app/lib/core/providers/studio_session_provider.dart` | KeepAlive session job ingest & polling `/jobs/{id}` | `StudioSessionNotifier`, `watchJob`, `restoreActiveJob`, `cancelActiveJob` | `StudioScreen`, `StudioJobOverlay` | Owns `StudioSession` in Riverpod | HTTP poll 1000ms loop | Tidak ada unit test | Medium | `studio_session_provider.dart:1-450` |
| `app/lib/core/motion/clip_edit_controller.dart` | Queue write terurut per `clipId` untuk `EditorScreen` (`PUT /clips/{id}`) | `ClipEditController`, `enqueue`, `flushNow` | `EditorScreen` | Owns `_pending`, `_confirmed`, `_inFlight` | Debounce 600ms (atau 450ms caller) + serial async loop | **Ada unit test** (`clip_edit_controller_test.dart`) | Medium | `clip_edit_controller.dart:1-350` |
| `app/lib/features/editor/screens/editor_screen.dart` | Editor utama (~9,800+ LOC): player, timeline, live filter/text, motion preview, idle bake, export trigger | `EditorScreen` | `clipforge_providers`, `ClipEditController`, `ClipTimeline`, `MotionPreviewPlayer`, `MotionTextLayer`, `TextOverlayLayer` | Monolithic StatefulWidget owning local `VideoPlayerController`, `_playbackMs`, `_draftClip`, `_motionPreviewUrl`, `_workChipTimer` | Unawaited controller dispose; 450ms bake polling; 9s idle bake delay + timer cancel | Minim unit test untuk async races (`editor_screen_test.dart` terbatas) | **Critical** | `editor_screen.dart:755-1050, 3350-3710, 4890-5020, 5690-5710` |
| `app/lib/features/review/screens/review_screen.dart` | Screen Review/Trim + AI Motion generation + quick angles + player fallback (`proxy`->`cut`->`source`) | `ReviewScreen` | `clipforge_providers`, `ClipTimeline`, `MotionGenerationProgress` | Owns `_videoController`, `_trimOverrides`, `_anglesTimer` | Polling 400ms motion progress; **langsung await `updateClipData`** tanpa `ClipEditController` | `review_screen_test.dart` | **High** | `review_screen.dart:230-860` |
| `app/lib/core/widgets/clip_timeline.dart` | Timeline canvas (~5,016 LOC): multi-track segments, trim handles, 60fps playhead interpolation, scrub seek | `ClipTimeline` | Dipakai `EditorScreen` & `ReviewScreen` | Owns `_playhead` `ValueNotifier<int>`, drag offsets | 60fps Ticker (`_onFrame`), 40ms seek throttle, 16ms `_scheduleMediaSync`, `setState` saat drag/zoom | `clip_timeline_editing_test.dart`, `clip_timeline_resize_test.dart` | **High** | `clip_timeline.dart:550-650, 1250-1750, 2800-3500` |
| `app/lib/core/models/timeline_effects.dart` | Parsing `edit_spec.timeline_segments.effect` & perkalian ColorFilter 4x5 matrix | `TimelineEffect.activeAt`, `combinedEffectMatrix`, `TimelineEffectLayer` | `EditorScreen` & `ReviewScreen` (di dalam `ValueListenableBuilder<int>`) | Stateless helper | Sync per-frame di UI isolate (**allocates & sorts on 60fps tick!**) | Tidak ada benchmark test | **High** | `timeline_effects.dart:1-187` |
| `app/lib/core/widgets/motion_preview_player.dart` | Player video hasil Bake (`MP4`) tersinkron ke `followPositionMs` | `MotionPreviewPlayer` | `EditorScreen` | Owns `VideoPlayerController` + `_gen` guard | Seek throttling (`50/180/280ms`); **unawaited `prev?.dispose()`** di `didUpdateWidget` | Tidak ada test | **High** | `motion_preview_player.dart:1-250` |
| `app/lib/core/editor/clip_playback_controller.dart` | Wrapper `VideoPlayerController` yg sudah punya `_loadToken` & `await old?.dispose()` | `ClipPlaybackController` | **UNUSED oleh semua Screen!** | Owns `_video` & `positionMs` | Async load token | Tidak dipakai -> dead abstraction | Medium | `clip_playback_controller.dart:1-242`, grep check |
| `crates/daemon/src/main.rs` | Binary server: Axum HTTP `:3000` + 1 sequential `worker_loop` + stale reaper | `main()`, `worker_loop` | `clipforge_api`, `clipforge_queue`, `clipforge_pipeline` | Pool DB, `CancelSignal` | Poll DB 2000ms; stale reap **120s** (bisa prematur saat job panjang); cancel poll 800ms | **Tidak ada daemon integration test** | **Critical** | `daemon/src/main.rs:1-250` |
| `crates/api/src/lib.rs`, `ai.rs`, `pack.rs`, `styles.rs` | REST router, `update_clip` (`FOR UPDATE` tx), `/preview`, `/render`, `/download`, `/styles/learn`, `/packs` | `app()`, `update_clip`, `preview_render_handler`, `render_clip_handler`, `learn_style_handler` | `PipelineOrchestrator`, `FfmpegMedia`, `AiService`, DB | `AppState.motion_progress` (`Mutex<HashMap>`, unbounded) | Handler `/preview` & `/render` **menjalankan FFmpeg langsung di HTTP handler** tanpa antrean worker | Minimal API tests; `ai.rs` ada inline test | **Critical** | `api/src/lib.rs:219, 1078-1268, 1680-2068`, `styles.rs:84-97`, `pack.rs:591-1087` |
| `crates/pipeline/src/lib.rs` | Orkestrasi Ingest, Transcribe/Analyze, Preview Bake, Behind Matte, Final Render | `process_ingest`, `prepare_motion_render`, `process_preview_render_with_progress`, `process_render_variant` | `FfmpegMedia`, Python Sidecar, `crates/motion` | Global `OnceLock` mutex per `clip_id` & `preview_cancel_state` (`AtomicU64` + `Notify`) | `apply_behind_layers` loop sekuensial; `process_render_variant` tulis langsung tanpa `.tmp` | Unit test cache key; minim integration media test | **Critical** | `pipeline/src/lib.rs:160-440, 2152-3341` |
| `crates/media/src/lib.rs` | Pembangun CLI `ffmpeg`/`ffprobe`, deteksi kapabilitas, proxy, ASS render, composite, bookend | `check_capabilities`, `run_ffmpeg`, `generate_proxy_video*`, `render_clip_with_motion`, `composite_behind` | Dipanggil `pipeline` & `pack` | Stateless static methods (`check_capabilities` tiap dipanggil selalu spawn ffmpeg) | `kill_on_drop(true)`, `-progress pipe:1` hanya di sebagian fungsi | Minim unit test FFmpeg command/progress | **High** | `media/src/lib.rs:80-270, 490-685, 1090-1608` |
| `sidecar/main.py` | FastAPI Python service (`:8000`) untuk Whisper, Haar faces, RVM/rembg person-matte | `/v1/transcribe`, `/v1/faces`, `/v1/person-matte` | Dipanggil `pipeline` via `reqwest` | In-memory `jobs_db`, `_FACE_CASCADES`, `loaded_models` | RVM write frame `.pgm` ke disk (`MATTE_MAX_FRAMES=900`); single uvicorn process | Tidak ada automated test | **High** | `sidecar/main.py:1-939` |

