# 02. User Action Flows & Required Mermaid Diagrams (Stage -1 Audit)

> Seluruh trace disusun dari source code aktual (`VERIFIED`). Semua alur UI ↔ Backend memakai HTTP REST `Dio` ke `http://127.0.0.1:3000/api/v1` — tidak ada FFI atau active WebSocket event push.

---

## 1. Edit Parameter -> Live Preview & Bake Sync (WAJIB #1)

```mermaid
flowchart TD
    A["User ubah slider/efek/teks/angle di EditorScreen"] -->|"Langsung"| B["setState / ValueNotifier update UI lokal"]
    B --> C{"Apakah komponen memutar\nVideoPlayerController source?"}
    C -- "Ya: Effect / Text / Caption" --> D["Live Preview Lokal:\nValueListenableBuilder playbackMs ->\nTimelineEffect.activeAt + combinedEffectMatrix\n(re-parse & sort tiap tick 60fps!)"]
    C -- "Tidak / Butuh Bake" --> E["Debounced Persistence"]

    E --> F{"Asal Layar?"}
    F -- "EditorScreen" --> G["_editCtl.enqueue(patch)\ndebounce 450-600ms\nSingle in-flight queue per clipId"]
    F -- "ReviewScreen (_handleTimelineSpecPatch)" --> H["BYPASS ClipEditController!\nawait updateClipData langsung (unserialized!)"]

    G -->|"PUT /api/v1/clips/{id} + edit_rev"| I["crates/api/src/lib.rs: update_clip\nSQLx FOR UPDATE tx -> bump edit_rev"]
    H --> I
    I -->|"409 edit_rev / motion_rev"| J["Editor retry dg rev server / onMotionStale;\nReview: tampilkan SnackBar error & trimOverride basi"]
    I -->|"200 OK"| K["_armIdleBake (Editor): Timer 9s\natau Foreground Bake Button"]
    K -->|"POST /api/v1/clips/{id}/preview"| L["Render Bake 720x1280 di Rust"]
    L -->|"Cache hit / Selesai + ?t=rev"| M["MotionPreviewPlayer._load() -> VideoPlayerController\n(prev?.dispose() UNAWAITED!)"]
```

**Temuan Kunci pada Flow ini (VERIFIED):**
- Mengapa parameter bisa "lambat atau tidak terlihat di preview":
  1. Jika yang diubah termasuk item yang hanya tampak pada hasil Bake (`hook`, `watermark`, `media`, `camera_director`, `behind`), Live Preview lokal **tidak merender ulang**, melainkan menunggu debounce simpan (`450–600ms`) + idle timer **9 detik** (`_armIdleBake`, `editor_screen.dart`) + durasi FFmpeg Bake penuh (yang jika digeser lagi dibatalkan lalu ulang).
  2. `ReviewScreen._handleTimelineSpecPatch` (`review_screen.dart:706-755`) mem-bypass `ClipEditController` sehingga edit cepat (mis. angles 180ms + trim 150ms) bisa bertabrakan (409 conflict atau invalidasi list klip penuh `ref.invalidate(clipsProvider)`).
  3. Di `EditorScreen._loadMotionPreview` (`editor_screen.dart:3430`), request foreground Bake tidak memegang request token sebelum `await fetchMotionPreview`, dan `MotionPreviewPlayer.didUpdateWidget` (`motion_preview_player.dart:195`) memanggil `prev?.dispose()` tanpa `await`.

---

## 2. Scrub / Seek Playhead -> Decoder -> Displayed Frame (WAJIB #2)

```mermaid
flowchart TD
    U["User drag / tap ruler di ClipTimeline\n(clip_timeline.dart)"] --> D["_dragUpdate / tap -> setState()\npada seluruh ClipTimeline 5,016 LOC"]
    D --> PH["_playhead.value = newMs\n(update visual jarum langsung)"]
    PH --> TH{"_seek() throttle 40ms\n(atau drag end -> force)"}
    TH -->|"Panggil onSeek(ms)"| ED["EditorScreen / ReviewScreen"]
    ED --> VC["VideoPlayerController.seekTo(Duration(ms))"]
    VC --> MP["Jika MotionPreviewPlayer aktif:\n_syncToLeader(followPositionMs)\ndrift >180ms -> seekTo (+ settle 280ms)"]
    ED --> PL["Playback Running:\nClipTimeline._onFrame Ticker 60fps\ninterpolasi _playhead -> callback playbackMs"]
    PL --> REB["ValueListenableBuilder playbackMs:\n1) TimelineEffect.activeAt() allocate Matrix 60x/s!\n2) MotionTextLayer rebuild + ShaderMask!\n3) TextOverlayLayer rebuild!\n4) _buildRightShadowOverlay rebuild!"]
```

**Catatan Arsitektur (`VERIFIED`):** `app/lib/core/editor/clip_playback_controller.dart` sebenarnya sudah ditulis dengan `_loadToken`, `_seeking`/`_pendingSeekMs` coalescing, dan `await old?.dispose()`, namun **belum dipakai** baik di `EditorScreen` maupun `ReviewScreen`.

---

## 3. Bake -> Task Queue -> FFmpeg -> Progress -> Output (WAJIB #3)

```mermaid
flowchart TD
    S["Trigger Bake (Foreground atau Idle 9s)\nEditorScreen._loadMotionPreview"] --> UI["Tampil FloatingProgressChip\n(background ? 'Bake idle' : 'Bake Preview')\neditor_screen.dart:3455"]
    S -->|"POST /api/v1/clips/{id}/preview\n(DI LUAR JobQueue PostgreSQL!)"| API["preview_render_handler\ncrates/api/src/lib.rs:1781"]
    API --> LOCK["Acquire preview_lock per clip_id\n+ cancel epoch (cancel_preview_render)\n(Jika ada bake lama utk klip sama -> Notify cancel)"]
    LOCK --> PIPE["process_preview_render_with_progress\ncrates/pipeline/src/lib.rs:2740"]

    PIPE --> CHK{"Cek cache key\npreview_cache_key(edit+motion+ass+behind)\ndi workspace/previews/*.mp4"}
    CHK -- "Hit" --> RET["Return URL preview cached\n(SKIP render!)"]
    CHK -- "Miss" --> PREP["prepare_motion_render\n(NO stage cache: query DB + probe_dimensions + ASS)\non_progress(Prepare -> 5%)"]
    PREP --> FF["FfmpegMedia::render_clip_with_motion\nscale 720x1280 (-progress pipe:1)\non_progress(Render -> 10% + 70%*frac)"]
    FF --> BEH{"Ada behind layer?"}
    BEH -- "Ya" --> MAT["apply_behind_layers (LOOP SEKUENSIAL per span 8s):\n1) POST sidecar /v1/person-matte (.pgm frames ke disk!)\n2) composite_behind RE-ENCODE via FFmpeg\non_progress(Behind -> 80% + 18%*frac)"]
    BEH -- "Tidak" --> REN["Atomic rename .tmp.mp4 -> target\n(replace_file 10x300ms retry)"]
    MAT --> REN

    UI -.->|"Poll GET /clips/{id}/motion/progress\ntiap 450ms"| MAP["AppState.motion_progress Mutex HashMap\nPercent 10..80% + detail 'Bake FFmpeg 80%'"]
    UI -.->|"Jika serverPct == null"| FAKE["Fake exponential fallback curve\n8 + 72*(1 - exp(-t/14))!"]
```

**Root Cause Terverifikasi Gejala "Bake Idle 66% / Bake FFmpeg 80%" (`VERIFIED`):**
1. Label `"Bake idle"` diset eksplisit oleh `editor_screen.dart:3455` saat `background == true` (yaitu auto-bake setelah timer idle 9 detik), meskipun saat itu FFmpeg sedang aktif merender di server.
2. Backend (`crates/api/src/lib.rs:1848-1850`) menghitung `percent = 10.0 + 70.0 * frac`, sehingga saat FFmpeg internal berada di `frac = 0.80` (`"Bake FFmpeg 80%"`), `percent` keseluruhan bernilai `10 + 56 = 66%`.
3. Ketika `motion_progress` belum terisi atau kembali `idle` (serverPct `null`), `_pollWorkChip` (`editor_screen.dart:3383`) dan `MotionGenerationProgress` (`motion_generation_progress.dart:114`) mensintesis persentase kurva eksponensial palsu!

---

## 4. Final Export -> FFmpeg -> Validation -> Publication (WAJIB #4)

```mermaid
flowchart TD
    D["User klik Export di Editor -> showExportChoiceDialog\n(export_dialog.dart)"] --> RUN["_ExportProgressDialog._run()\nLoop sequential per varian: Motion / Plain"]
    RUN -->|"POST /api/v1/clips/{id}/render?variant=...\n(Direct HTTP handler, 45m timeout, NO JobQueue!)"| HAND["render_clip_handler\ncrates/api/src/lib.rs:1960"]
    RUN -.->|"Poll GET /clips/{id}/render/progress\ntiap 500ms"| RMAP["state.motion_progress[render_clip_variant]\nPercent: prepare 2-5%, render 10-80%, behind 80-98%"]

    HAND --> REN["process_render_variant\ncrates/pipeline/src/lib.rs:3107"]
    REN --> PREP["prepare_motion_render -> ASS/Scene (atau Plain ASS)"]
    PREP --> FFM["FFmpeg full target res (default 1080x1920)\ncrf/nvenc preset + libass"]
    FFM -->|"Tulis LANGSUNG ke renders/{clip_id}[_plain].mp4\nTIDAK ADA .tmp.mp4!"| HOOK["prepend_hook / append_close\n(RE-ENCODE seluruh video jika ada hook/close!)"]
    HOOK --> BEH["apply_behind_layers jika ada\n(RE-ENCODE ulang per span!)"]
    BEH --> VAL{"Output Validation?\n(probe duration/streams/decode)"}
    VAL -- "TIDAK ADA VALIDASI SAAT INI!" --> OK["Return 200 OK {render_path, download_url}"]
    OK --> DL["Flutter downloadRenderedClip:\nCopy lokal via render_path jika desktop;\nAtau GET /download -> tokio::fs::read SELURUH MP4 ke RAM!"]
```

**Risiko Kritis Terverifikasi pada Flow Export:**
- Output ditulis **langsung** ke path final `renders/{clip_id}.mp4` tanpa atomic temporary file + tanpa post-render validation (`probe_duration` / `probe_has_audio` / non-zero check), melanggar `REND-002` & `SAFE-002`.
- Tidak ada tombol Cancel pada `_ExportProgressDialog` (`canPop: _finished`), dan `download_clip_handler` (`crates/api/src/lib.rs:2049`) membaca seluruh file MP4 ke RAM via `tokio::fs::read` alih-alih `ReaderStream`.

---

## 5. Save -> Revision -> Persistence (WAJIB #5)

```mermaid
flowchart TD
    ED["EditorScreen: Slider/Timeline/Text/Effect"] -->|"_mediaPersistTimer 200/450ms"| CTL["ClipEditController.enqueue(patch)\ndebounce 600ms default\nSingle in-flight loop per clipId"]
    REV["ReviewScreen: Trim / Angles"] -->|"handleTrim: 150ms / Angles: 180ms"| DIR["BYPASS ClipEditController!\nDirect updateClipData(edit_rev)"]

    CTL -->|"PUT /api/v1/clips/{id} (with expected edit_rev, motion_rev)\nAtau PUT /clips/{id}/edit"| API["crates/api/src/lib.rs: update_clip\nPostgreSQL BEGIN TX -> SELECT ... FOR UPDATE"]
    DIR --> API

    API --> CHK{"Cek expected_edit_rev == db.edit_rev\ndan expected_motion_rev == db.motion_rev?"}
    CHK -- "Mismatch" --> C409["HTTP 409 Conflict + {current_edit_rev, current_motion_rev}"]
    CHK -- "Match" --> MRG["JSONB merge edit_spec (strip/preserve captions),\nedit_rev = edit_rev + 1, COMMIT"]
    MRG --> ACK["200 OK {edit_spec, edit_rev, motion_rev}"]

    C409 -- "Editor ClipEditController" --> REC{"Jenis Conflict?"}
    REC -- "edit_rev stale" --> RETRY["Adopsi server rev & retry patch lokal"]
    REC -- "motion_rev stale" --> STALE["Clear queue + panggil onMotionStale -> dialog reload"]
    C409 -- "ReviewScreen" --> RERR["Tidak ada retry/adopsi -> SnackBar gagal!"]
    ACK --> REF["clipServerRevProvider update\n+ opsional invalidate clipsProvider"]
```

---

## 6. Trace Ringkas Aksi Wajib Lainnya (PRD §17.4 B)

- **Import Media / Studio Pipeline (`StudioScreen._startPipeline` -> `JobQueue`)**:
  1. `POST /api/v1/sources` (`crates/api/src/lib.rs:261`) menyisipkan row di tabel `sources`, lalu `JobQueue::enqueue(JobKind::Ingest)` (`NOTIFY clipforge_jobs`).
  2. `daemon/src/main.rs` (`worker_loop`) tidak `LISTEN` notifikasi melainkan poll DB setiap **2000ms**, klaim 1 job sekaligus (`FOR UPDATE SKIP LOCKED`), lalu menjalankan `process_ingest` (`tokio::join!` proxy 720p + `transcribe_and_analyze` ke Python Sidecar `/v1/transcribe`).
  3. **Project Pack Import (`LibraryScreen._importProjectPack` -> `POST /api/v1/packs/import`)**: Mengekstrak ZIP di thread blocking, menyalin source/media/cuts ke `workspace/`, mengembalikan `201 Created` (`proxy_pending: true`), dan `tokio::spawn` `FfmpegMedia::generate_proxy_video` (saat ini masih pakai CPU `libx264 -preset fast` tanpa NVENC maupun `-movflags +faststart`).
- **Cancel Background Task**:
  - **Studio Ingest Job**: `POST /api/v1/jobs/{id}/cancel` ubah status di DB -> `daemon` mem-poll DB tiap **800ms** (`wait_until_cancelled`) -> membatalkan `tokio::select!` branch -> Rust drop Future -> `kill_on_drop(true)` mematikan FFmpeg/yt-dlp child process.
  - **Motion Preview Bake**: `POST /api/v1/clips/{id}/preview/cancel` menaikkan epoch `AtomicU64` + `Notify` -> memutus `select!` `process_preview_render` -> `kill_on_drop(true)` FFmpeg & bersihkan `.tmp.mp4`.
  - **Final Export / Generate Motion AI / Style Learn**: **TIDAK MEMILIKI MEKANISME CANCEL** di UI maupun endpoint API.
- **Reopen / Restore Project & Crash Recovery**:
  - Startup Flutter memanggil `StudioSessionNotifier.restoreActiveJob()` (`GET /jobs/active`) untuk memulihkan chip progress ingest yang masih jalan.
  - Proyek dibuka ulang dari PostgreSQL (`GET /sources`, `GET /sources/{id}/clips`). Preview yang sudah di-bake dicek melalui `POST /clips/{id}/preview` dengan `cached_only: true`.

