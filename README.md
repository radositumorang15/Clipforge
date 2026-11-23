# 🎬 ClipForge

> **High-Performance Local AI Video Repurposing Pipeline & Studio**  
> Automatically extract, score, transcribe, and edit viral 9:16 Shorts from long-form YouTube & TikTok videos on consumer hardware.

[![Rust](https://img.shields.io/badge/Rust-1.80%2B-orange?logo=rust)](https://www.rust-lang.org/)
[![Flutter](https://img.shields.io/badge/Flutter-3.24%2B-02569B?logo=flutter)](https://flutter.dev/)
[![Python](https://img.shields.io/badge/Python-3.10%2B-blue?logo=python)](https://python.org/)
[![PostgreSQL](https://img.shields.io/badge/PostgreSQL-15%2B-336791?logo=postgresql)](https://www.postgresql.org/)
[![Ollama](https://img.shields.io/badge/Ollama-Qwen2.5-black?logo=ollama)](https://ollama.ai/)
[![FFmpeg](https://img.shields.io/badge/FFmpeg-NVENC%20Hardware%20Accel-007808?logo=ffmpeg)](https://ffmpeg.org/)
[![License](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)

---

## 💡 Overview

**ClipForge** is an open-source, local-first platform designed to convert long-form videos (podcasts, tutorials, streams) into highly engaging vertical Shorts (YouTube Shorts, TikTok, Instagram Reels).

Built with a modular monorepo architecture, ClipForge processes hours of video in minutes and lets creators make approval and edit decisions in **less than 30 seconds** per clip.

### 🌟 Key Highlights

- **Local-First & Zero Cloud API Costs**: Powered by local AI engines (Ollama LLM + Faster-Whisper + OpenCV/CLIP), requiring no recurring cloud bills.
- **Consumer Hardware Friendly**: Optimized to run smoothly within a **4 GB VRAM** envelope (e.g., NVIDIA GeForce GTX 1650 Ti).
- **Multi-Signal AI Scoring**: Uses cascade scoring across 6 key signals:
  1. 🎯 **Hook Quality** (attention capture in first 3 seconds)
  2. 😂 **Punchline / Insight** (semantic resolution)
  3. 📈 **Climax & Pacing** (energy buildup)
  4. 🧩 **Standalone Completeness** (comprehensible without full context)
  5. 🔊 **Audio Energy & Events** (laughter, applause, tone inflection)
  6. 👁️ **Visual Dynamics** (motion intensity & facial presence)
- **Fast 720p HTTP Proxy Streaming**: Real-time seeking and video preview with dynamic timecode and trim handles.
- **Multi-Track 6-Tab Studio Editor**: Fine-tune captions, typography (Geist font family), crop modes (Center Crop, Face Tracking, Blur Fill), and audio.
- **ACID-Compliant Queue**: PostgreSQL worker utilizing `FOR UPDATE SKIP LOCKED` for reliable, crash-resilient background processing.

---

## 🏛️ Architecture

```
                                      ┌─────────────────────────────────┐
                                      │   Flutter Frontend (Desktop/HP) │
                                      │   - Library / Studio            │
                                      │   - 30s Review Screen           │
                                      │   - 6-Tab Multi-Track Editor    │
                                      └────────────────┬────────────────┘
                                                       │ REST + WebSocket
                                                       ▼
┌─────────────────────────┐           ┌─────────────────────────────────┐
│     PostgreSQL DB       │◄─────────►│     Rust API & Daemon Server    │
│  - Sources & Clips      │           │     (Port 3000, Axum + SQLx)    │
│  - SKIP LOCKED Queue    │           │  - Ingestion & Static Streaming │
└─────────────────────────┘           │  - Orchestration & Export       │
                                      └───────┬──────────────────┬──────┘
                                              │                  │
                         HTTP REST / IPC      ▼                  ▼
                    ┌───────────────────────────────┐      ┌────────────┐
                    │    Python ML Sidecar (Port 8000)│      │ Ollama LLM │
                    │  - Faster-Whisper (CUDA)      │      │ (Port 11434│
                    │  - YAMNet Audio Events        │      │ Qwen 2.5)  │
                    │  - MediaPipe & OpenCV Motion  │      └────────────┘
                    │  - rembg: stiker & mask orang │
                    └───────────────────────────────┘
```

---

## 📂 Repository Structure

ClipForge is organized as a monorepo:

```text
Clipforge/
├── Cargo.toml                 # Rust workspace configuration
├── rust-toolchain.toml        # Pinned Rust toolchain
├── build.ps1                  # Universal orchestration script (start/stop/status/build)
├── crates/                    # Rust backend micro-crates
│   ├── api/                   # Axum web server, REST API, WebSocket & static file streaming
│   ├── core/                  # Domain models, errors, and shared abstractions
│   ├── daemon/                # Single-binary entry point: API server + worker queue
│   ├── db/                    # Database migrations and SQLx connection pools
│   ├── llm/                   # Structured Ollama client & prompt management
│   ├── media/                 # FFmpeg wrapper (NVENC, probe, 720p proxy, blur-fill 9:16)
│   ├── pipeline/              # Ingest, transcribe, score, and render pipeline
│   ├── queue/                 # PostgreSQL SKIP LOCKED background task runner
│   ├── scoring/               # Multi-signal cascade heuristics & Non-Maximum Suppression (NMS)
│   └── youtube/               # yt-dlp downloader and YouTube Data API integration
├── sidecar/                   # Python ML service (FastAPI)
│   ├── main.py                # Whisper ASR, audio classification, and motion analysis
│   └── requirements.txt       # Python dependencies
├── app/                       # Flutter frontend application
│   ├── lib/
│   │   ├── core/              # Theme, network client (Dio), models, Riverpod providers
│   │   └── features/          # Feature screens (Library, Studio, Review, Editor, Schedule)
│   └── test/                  # Comprehensive unit and widget test suite
├── migrations/                # PostgreSQL SQL schema migrations
├── deploy/                    # Docker Compose configuration for dependencies
├── docs/                      # Architectural specs (PRD.md, DESIGN.md, DECISIONS.md)
├── seed/styles/               # Gaya edit hasil belajar (disalin ke workspace/styles oleh build.ps1)
└── scripts/                   # Monitor, maintenance & doctor.ps1 (cek lingkungan PC)
```

---

## ⚙️ Persyaratan Sistem

| | Minimum | PC referensi (hasil acuan) |
|---|---|---|
| OS | Windows 10/11 64-bit | Windows 11 |
| GPU | NVIDIA 4 GB VRAM (mis. **GTX 1650 Ti**) | RTX 3060 12 GB, driver 610.88 |
| RAM | 16 GB | |
| Disk | 20 GB kosong (video unduhan + proxy + render) | |

Tanpa GPU NVIDIA aplikasi tetap jalan, tetapi Whisper dan encode memakai CPU sehingga jauh lebih lambat.

Sisakan juga beberapa GB kosong di **drive sistem (C:)**. Python, pip, dan file sementara menulis ke sana; bila C: penuh, sidecar bisa mati di tengah proses (face tracking dan mask orang ikut gagal).

---

## 🔄 Update untuk PC lain (pull + migrasi)

Setelah `git pull` di PC 1 / laptop, jalankan daemon sekali agar migrasi SQL ikut diterapkan, lalu rebuild Flutter.

```powershell
cd D:\flutter_project\Clipforge   # sesuaikan path clone Anda
git pull
.\build.ps1                       # WAJIB rebuild daemon Rust — Zoom klip & fix caption export ada di FFmpeg
cd app
flutter pub get
flutter run -d windows
```

> **Penting:** setelah pull fitur Zoom klip / fix export caption, jalankan `.\build.ps1` atau `.\build.ps1 -Only rust`. Hot reload Flutter saja **tidak** cukup — bake Preview memakai binary daemon. Kalau daemon lama, slider Zoom terlihat di Live tapi hasil Bake tetap seperti zoom 100%.

### Migrasi wajib (20 Nov 2026)

| File | Isi |
|---|---|
| `migrations/20261120000001_clip_edit_revs.sql` | Kolom `clips.edit_rev` dan `clips.motion_rev` (`bigint NOT NULL DEFAULT 0`) |

Tanpa migrasi ini, PUT edit/motion bisa gagal. Cek cepat:

```sql
SELECT column_name FROM information_schema.columns
WHERE table_name = 'clips' AND column_name IN ('edit_rev', 'motion_rev');
```

Harus muncul dua baris. Bila kosong → restart daemon / `.\build.ps1`.

### Changelog ringkas (13–21 Nov 2026)

Urutan terbaru dulu. Detail fitur ada di bagian bawah README; ini agar PC lain tahu apa yang berubah sejak pull terakhir.

#### 21 Nov (sore) — Transfer proyek antar PC (ZIP pack plug-and-play)

Pindahkan proyek yang sudah diedit ke PC lain **tanpa** dump Postgres / salin `workspace` utuh — **satu file ZIP**.

1. **Home → Projects → menu titik tiga → Download sebagai ZIP**  
   Pack **v3** berisi: **video sumber** + **file MP4 tiap potongan klip** (`clips/{id}.mp4`) + metadata edit/motion + media B-roll + transkrip + gaya custom.
2. **Di PC tujuan:** Home → Projects → **Upload ZIP** → pilih `.zip` saja → proyek `ready` + Review terbuka (plug-and-play).
3. **API:** `GET /api/v1/sources/{id}/pack` (stream ZIP), `POST /api/v1/packs/import` `{ "zip_path" }` (`video_path` opsional, pack v1 lama).
4. **Format:** `clipforge-project-pack` v3 — `manifest.json` + `source/video.*` + `clips/*.mp4` + `media/{clip_id}/…` + opsional `styles/*.json`.
5. **Setelah `git pull`:** `.\build.ps1` / `.\build.ps1 -Only rust` (wajib; hot reload Flutter tidak cukup).

> ZIP lebih besar (video penuh + jumlah durasi semua potongan). Export memotong tiap klip lewat ffmpeg — bisa memakan waktu. Preview Motion bake tidak wajib ikut.

#### 21 Nov (pagi) — Fix FFmpeg pad overflow (Zoom klip 16:9), Realtime Bake Progress & MSVC 2025 Compatibility

1. **Fix Bake Preview Crash (FFmpeg Pad Overflow):** Pada slot Belakang (AE) dengan aset 16:9 yang di-zoom out (`content_zoom` < 100%), FFmpeg sebelumnya gagal dengan error `[Parsed_pad_44] Padded dimensions cannot be smaller than input dimensions (-22)`. Diperbaiki di `crates/media/src/transform.rs` dengan filter auto-crop & pad simetris (`crop='min(iw\,bw)':'min(ih\,bh)',pad=bw:bh:...`), aman untuk semua aspek rasio (16:9, 9:16, 1:1, 4:3) di semua tingkat zoom.
2. **Realtime Bake Progress & Fix Chip Freeze 0%:**
   - Backend `crates/api/src/lib.rs`: `preview-render` sekarang melaporkan progres encode FFmpeg secara realtime ke `state.motion_progress`.
   - Frontend `editor_screen.dart`: Polling chip progres visual menyaring status `stage: idle` milik generator AI, sehingga floating chip tidak lagi membeku di `Bake idle 0% idle` selama FFmpeg merender di latar.
3. **Kompabilitas MSVC 2025 & Flutter:**
   - Ditambahkan `-D_SILENCE_EXPERIMENTAL_COROUTINE_DEPRECATION_WARNINGS` pada `app/windows/CMakeLists.txt` untuk menonaktifkan error C2338 / STL1011 di MSVC C++ terbaru.
   - Dependensi `audioplayers` di `app/pubspec.yaml` dibuat kompatibel dengan rentang SDK Flutter tanpa error pub resolve.
4. **Wajib di PC RTX 3060:**
   - Setelah `git pull`, wajib build ulang daemon Rust agar perbaikan filter FFmpeg dan pelacakan progres realtime aktif:
     ```powershell
     .\build.ps1 -Only rust
     ```

#### 20 Nov (sore) — Zoom klip AE + fix transcript export

1. **Zoom klip** di panel Slot aset AE (mode Belakang): field `content_zoom` 50–200% (default slot baru 85%). 100% = cover lama; turunkan agar klip 16:9 tidak terlalu digigit di atas blur BG. Ikut Live + bake/export FFmpeg.
2. **Idle bake** ikut zoom/crop/Lebar/Tinggi (bukan hanya file/mode). Geser X/Y tetap tidak membatalkan bake. Setelah ubah Zoom → tunggu ~9 dtk atau tombol **Bake!**
3. **Bug export tanpa transcript:** Preview memaksa `with_captions: true`, sedangkan export menghormati `show_captions: false` (sering dari track Caption kosong di timeline) → lockup motion hilang di export. Perbaikan: tipografi lockup tetap memakai halaman transkrip; timeline `show_captions` hanya dari toggle mata track (bukan `segments.isNotEmpty`).
4. **Daemon harus di-rebuild** setelah pull ini (`.\build.ps1 -Only rust`). Tanpa itu Live/slider jalan, Bake tidak mengikuti Zoom klip.

#### 20 Nov (pagi) — Live ≈ export + concurrency (`e5ecf10`)

1. **`edit_rev` / `motion_rev`** — PUT dengan rev basi → `409` + `error.code = CONFLICT` (+ rev server di body).
2. **Caption-only** (`PUT /clips/{id}/edit` key `captions`) **tidak** menaikkan `edit_rev` (hindari 409 palsu setelah caption → angle).
3. **`ClipEditController`** — antrian patch per klip, `adoptServerEditRev` (rev hanya maju), flush saat tutup layar.
4. **Retry 409** hanya tanpa `motion_spec`. Payload berisi `motion_spec` → **tidak** di-retry; editor reload dari server (regenerate tidak tertimpa).
5. **Idle bake** — angle/gaming Live langsung; bake FFmpeg ~9 dtk setelah idle / stale-only (bukan tiap ketukan).
6. Generate/revise motion menaikkan `motion_rev`; slot aset AI menaikkan `edit_rev`.
7. Word override / typo / reset overrides / gaming / trim / caption publish rev lewat `clipServerRevProvider`.

Tes: `cd app && flutter test test/motion/clip_edit_controller_test.dart` (8 lulus).

> Review masih punya map bayangan (`_trimOverrides`, dll.); editor sudah jalur rev.

#### 19 Nov — Watermark, close footage, chip progres, sync Live (`cca7fa4`, `184a092`)

- **Floating progress chip** di Studio/Editor (job render/bake terlihat tanpa buka log).
- **Watermark PNG** (aset `watermark_motionklip.png`) + **close footage** di Live, bake, timeline, dan export. Hapus/ganti watermark ikut bake; close footage **append setelah** video habis (tidak memotong isi).
- Sync caption override & layout **gaming** ke Live tanpa menimpa bake salah.
- Koreksi transkrip ikut ke teks motion / `hook_behind` di Preview Motion.

#### 17 Nov — Reset klip, SFX, grid B-roll, audio Preview (`26b07c1`)

- **Reset klip ke asli** (hapus motion + `edit_spec`; rentang start/end tetap). Endpoint `POST /clips/{id}/reset`.
- **Track SFX** di timeline (aset bawaan + impor file); SFX ikut bake/export.
- **Mode Grid B-roll** — B-roll dengan klip asli di grid.
- **Audio bake hanya di Preview Motion** — Live dan Preview tidak kejar-kejaran suara.

#### 16 Nov — Belakang media / AE + niche Studio (`9c72741`, `017c7c0`)

- Mode media **Belakang**: blend Screen / Luma / Alpha / Normal / Latar, opacity, clean-plate person-matte (rambut lebih rapi).
- **Template AE** asset-slots di Editor (`ae_asset_slots_bar`) + gaya seed: `ae_clock_kinetic`, `ae_finance_monitor`, `ae_snipp_punch`.
- **Niche picker** di Studio + strategi scoring kalimat/event (klimaks audio, percakapan penting, adaptive fill target klip).
- Angle Live: drag/zoom lebih halus.

#### 14 Nov — Podcast Kinetik Result & Grid (`496420b`)

- Gaya `podcast_kinetik_result` / `podcast_kinetik_grid`: `push_cut`, `zoom_text`, judul **di belakang kepala** (`hook_behind` + person-matte sidecar). Lihat tabel gaya di bawah.

#### 13 Nov — Word Stack Sinematik + CapCut polish (`27fc063`)

- Gaya `word_stack_cinematic` (layout `build`, palette, `frame_3x4`).
- Perbaikan motion & Gemini fallback; fondasi editing ala CapCut (sudah dijelaskan di bagian Teks / Mode / Angle / Media).

#### 9–10 Nov (sudah di body README, ringkas)

Angle kamera + split panel, Preview Motion stale/auto-refresh, teks geser ala CapCut, Media/B-roll + rembg, typo AI transkrip, hapus proyek Home, toggle Motion/Tanpa Motion, play Live≠Preview terpisah.

### Aset / seed baru yang ikut `git pull`

| Path | Keterangan |
|---|---|
| `crates/api/src/pack.rs` | Export/import project pack ZIP antar PC |
| `migrations/20261120000001_clip_edit_revs.sql` | Migrasi rev |
| `seed/styles/ae_*.json` | Template AE Clock / Finance / Snipp |
| `seed/styles/podcast_kinetik_*.json`, `word_stack_cinematic.json` | Gaya motion (disalin ke `workspace/styles/` bila belum ada) |
| `assets/sfx/`, `app/assets/sfx/` | SFX bawaan (mis. `clockks.mp3`) |
| `app/assets/images/watermark_motionklip.png` + splash/icon | Watermark & branding app |
| `assets/asset_manifest.json` | Manifest aset AE/media |

Setelah pull: `.\build.ps1` menyalin `assets\` → `app\assets\` dan `seed\styles\` → `workspace\styles\` (hanya file yang belum ada — gaya yang sudah Anda edit lokal tidak ditimpa).

---

## 🖥️ Setup di PC Baru (mis. laptop GTX 1650 Ti) agar Hasilnya Sama

Hasil render (caption, gaya motion, ketajaman) bergantung pada **kode + tool + aset**. Repo hanya berisi kode, aset, dan gaya bawaan; data proyek (video, render, database) tetap lokal di tiap PC. Ikuti langkah di bawah berurutan, lalu jalankan `.\scripts\doctor.ps1` untuk memastikan semuanya sama.

### Data apa saja yang ikut git

| Data | Ikut git? | Keterangan |
|---|---|---|
| Kode, aset (`assets/`, `app/assets/`), font | Ya | |
| Gaya bawaan `seed/styles/` | Ya | disalin ke `workspace/styles/` oleh `build.ps1` |
| `workspace/` (video unduhan, proxy, preview, render, thumbnail, media, gaya) | **Tidak** | data lokal; dibuat ulang saat proyek diproses di PC itu |
| Database (sumber, klip, transkrip, motion plan) | **Tidak** | lokal di PostgreSQL masing-masing PC |
| Project pack `.zip` (export dari Home) | **Tidak** (file unduhan) | transfer plug-and-play: video + potongan + edit dalam satu ZIP — lihat **Transfer proyek antar PC** |
| Gemini API key | **Tidak** (secret) | isi lagi: menu **Settings** → panel **AI Creative Director** (tersimpan di Windows Credential Manager per PC) |
| API key stok Pexels / Pixabay | **Tidak** (secret) | isi lagi di Editor → tab **Media** → bagian *API key stok* (Windows Credential Manager) |
| `.env` | Tidak | hanya URL tunnel dari `start-tunnel.ps1`, berbeda per PC |
| FFmpeg, yt-dlp + Node.js, paket Python, driver | Tidak | pasang sesuai langkah 1–3 |

### Versi acuan

Gunakan versi yang sama (atau minimal sama mayor-nya) dengan PC referensi:

| Tool | Versi acuan | Catatan |
|---|---|---|
| Git | terbaru | |
| Rust | 1.98.1 (`rustup`) | perlu **Visual Studio Build Tools** workload *Desktop development with C++* |
| Flutter | 3.44.7 stable | |
| Python | **3.12.10** | dipanggil sebagai `python` di PATH (bukan venv) |
| Node.js | 24 LTS (atau Deno) | wajib untuk yt-dlp memecahkan JS YouTube → 1080p |
| FFmpeg | **8.1.2 full_build (gyan.dev)** | harus build *full*: butuh `libass`, `freetype`, `fontconfig`, `h264_nvenc` |
| PostgreSQL | 17.6 (atau 18 via Docker) | user `clipforge` / `clipforge_dev_password`, DB `clipforge` |
| Ollama | 0.40+ dengan `qwen2.5:1.5b` | fallback director lokal |
| Driver NVIDIA | 550+ (GTX 1650 Ti: pakai driver Game Ready/Studio terbaru) | driver lama → NVENC gagal → render pindah ke CPU |

### 1. Pasang tool sistem

Jalankan di PowerShell (sekali saja):

```powershell
winget install Git.Git
winget install Rustlang.Rustup
winget install Microsoft.VisualStudio.2022.BuildTools   # lalu centang "Desktop development with C++"
winget install Python.Python.3.12                       # centang "Add python.exe to PATH" bila ditanya
winget install OpenJS.NodeJS.LTS
winget install Gyan.FFmpeg                              # build FULL (ada libass); JANGAN versi "essentials"
winget install Ollama.Ollama
```

- **Flutter 3.44.7**: unduh dari [flutter.dev](https://docs.flutter.dev/release/archive), tambahkan `flutter\bin` ke PATH, lalu `flutter doctor`.
- **PostgreSQL**: ekstrak biner PostgreSQL 17 ke `D:\PostgreSQL\pgsql` dan inisialisasi data di `D:\PostgreSQL\data` (lokasi ini yang dipakai `build.ps1`), **atau** pasang Docker Desktop — `build.ps1` akan menjalankan `deploy/docker-compose.yml` (PostgreSQL 18) otomatis.
- Tutup lalu buka lagi terminal setelah instalasi agar PATH baru terbaca.

Cek cepat:

```powershell
ffmpeg -hide_banner -filters | Select-String " ass "   # harus muncul baris filter "ass"
python --version                                       # Python 3.12.x
node --version
```

### 2. Siapkan database PostgreSQL

Jika memakai biner di `D:\PostgreSQL` (bukan Docker):

```powershell
D:\PostgreSQL\pgsql\bin\initdb.exe -D D:\PostgreSQL\data -U postgres -E UTF8
D:\PostgreSQL\pgsql\bin\pg_ctl.exe start -D D:\PostgreSQL\data
D:\PostgreSQL\pgsql\bin\psql.exe -U postgres -c "CREATE USER clipforge WITH PASSWORD 'clipforge_dev_password';"
D:\PostgreSQL\pgsql\bin\psql.exe -U postgres -c "CREATE DATABASE clipforge OWNER clipforge;"
```

Tabel dibuat otomatis oleh daemon Rust saat start (migrasi di `migrations/`), termasuk preset caption bawaan.

### 3. Clone repo & pasang paket Python

```powershell
git clone https://github.com/radositumorang15/Clipforge.git
cd Clipforge
python -m pip install -r sidecar\requirements.txt
ollama pull qwen2.5:1.5b
```

`requirements.txt` sudah dipin ke versi PC referensi. Isinya antara lain:
- `faster-whisper` + `ctranslate2` (CUDA cuDNN sudah ikut di wheel Windows) + `nvidia-cublas-cu12`;
- `yt-dlp[default]` (termasuk `yt-dlp-ejs`);
- `rembg[cpu]` + `onnxruntime` untuk **Potong latar → stiker** dan **judul di belakang kepala** (model `u2net` dan `u2net_human_seg`, masing-masing ±170 MB, diunduh otomatis ke `workspace\models\u2net` saat pertama dipakai; ubah lewat env `U2NET_HOME`).

Tanpa `yt-dlp-ejs` + Node.js, YouTube sering hanya memberi video **360p**, sehingga hasil crop 9:16 terlihat buram.

### 4. Build & jalankan semua service

```powershell
.\build.ps1          # sinkron aset & gaya, build Rust + Flutter, start PostgreSQL, Ollama, sidecar, daemon
.\build.ps1 -Status  # cek status & VRAM
```

`build.ps1` setiap kali dijalankan otomatis:
- menyalin `assets\` → `app\assets\` (mirror);
- menyalin gaya dari `seed\styles\` ke `workspace\styles\` **hanya jika belum ada**, jadi gaya yang sudah Anda ubah di PC itu tidak ditimpa.

Lalu jalankan aplikasi:

```powershell
cd app
flutter pub get
flutter run -d windows
```

### 5. Isi pengaturan di aplikasi

1. Menu **Settings** → panel **AI Creative Director** → masukkan **Gemini API key** dan samakan tier/izin model berbayar dengan PC lain.
2. Di Studio, pilih **gaya edit** yang sama (mis. *Social Visuals Pro*). Gaya hasil belajar baru muncul setelah langkah 4.

### Template gaya bawaan

Gaya ada di `seed/styles/*.json` (disalin ke `workspace/styles/` oleh `build.ps1`) dan dipilih di Studio → **Gaya edit**. Gaya baru di rilis ini:

| Gaya | File | Ciri |
|---|---|---|
| **Podcast Sorotan** | `podcast_sorotan.json` | Caption Poppins ExtraBold bertumpuk, kotak merah berlabel **SOROTAN** tiap ±6 halaman, glow hitam, grade gelap + vignette, jump cut + punch 1.15×, split-screen dua wajah tiap 2 momen |
| **Clipper Hook Oranye** | `clipper_hook_oranye.json` | Judul hook di kotak hitam di awal klip, kata besar Anton kapital, aksen serif miring oranye (DM Serif Display), grade teal-orange, hit frame flash, split-screen dua wajah |
| **Word Stack Sinematik** | `word_stack_cinematic.json` | Kalimat menumpuk kata demi kata (layout `build`): kata isi besar Archivo Black miring & rapat, kata sambung kecil serif tegak (Crimson Text) terselip di samping, kata kunci berwarna palet bergiliran (magenta, kuning, mint, lavender, biru, ...), tiap kata fade-in saat diucapkan. Bingkai potret ~3:4 berpita hitam (`frame_3x4`, B-roll ikut dibingkai), potongan keras tanpa zoom, kartu teks hitam berisi satu kalimat utuh kira-kira tiap 15 detik. Blok rata kanan di shot pembicara, rata kiri di B-roll sepenuh frame, di tengah pada kartu |

| **Poins Smooth Oranye** | `poins_smooth_oranye.json` | Opening **1.12× / 900ms** + **right_shadow pekat** (dari ~52% lebar, pow 0.5, fade 1s). Caption **`stacked` center + `caption_behind`**: di celah/belakang kepala, slide+blur masuk. Oranye `#FF9A1F`. Kamera lalu tahan. |
| **Podcast Calm Blur-Fade** | `podcast_calm_blurfade.json` | Kamera **terkunci** (`punch_zoom` 1.0), cut keras 3.6–5.6s, **crop**. Teks `build` Poppins: masuk naik+blur-fade 0.5s, keluar blur+geser. **`side_vignette` 0.5**, grade gelap hangat. Tanpa zoom/kilatan/glitch/SFX |
| **Podcast Kinetik Result** | `podcast_kinetik_result.json` | Dipelajari dari bagian "Result" video referensi. Caption `build` Montserrat ExtraBold + Crimson Text, kata kunci kuning bercahaya yang muncul per kata dengan blur. Kamera `push_cut` (jump cut + dorongan zoom pelan di tiap potongan). Judul pembuka satu kata raksasa **di belakang kepala** pembicara (`hook_behind`). Momen **zoom ke teks** (`zoom_text`): light leak oranye, zoom ±2,2× ke wajah, frasa di pill merah yang bergeser. Kartu teks hitam ±tiap 14 detik, grade terang |
| **Podcast Kinetik Grid** | `podcast_kinetik_grid.json` | Semua fitur Kinetik Result + grid sinematik ala Podcast Sorotan: split-screen atas-bawah dua pembicara kira-kira tiap potongan ke-3 (hanya bila sumber berisi dua wajah), grade `dark_moody` + vignette |
| **AE Clock Kinetic** | `ae_clock_kinetic.json` | Template AE: slot aset jam/kinetic + SFX lebih hemat whoosh |
| **AE Finance Monitor** | `ae_finance_monitor.json` | Template AE: slot monitor/finance chart |
| **AE Snipp Punch** | `ae_snipp_punch.json` | Template AE: punch cut + slot aset pendek |

Font yang dipakai (Poppins, Anton, DM Serif Display, Archivo Black, Crimson Text) sudah ada di `assets/fonts/` beserta lisensi OFL.

### Fitur motion baru (dipakai template Kinetik)

Semua bisa dipakai gaya lain lewat field JSON gaya, dan dikenali otomatis oleh **Pelajari gaya dari video**:

| Field gaya | Nilai | Efek |
|---|---|---|
| `camera.mode` | `"push_cut"` | Seperti `jump_cut` (framing berganti di batas kalimat), ditambah zoom +0,1 halus sepanjang tiap potongan |
| `effects.hit_style` | `"zoom_text"` | Tiap hit frame: kilatan light leak oranye ±0,4 dtk, zoom cepat ke ±2,2× (boleh memotong wajah), frasa 1–3 kata (maks. 22 huruf) putih tebal di pill merah membulat yang masuk dengan blur lalu bergeser ke kiri. Caption biasa disembunyikan selama momen itu |
| `typography.hook_behind` | `true` (otomatis menyalakan `hook_title`) | Judul pembuka jadi satu kata kunci raksasa (Anton, warna penekanan, selebar ±92% layar) yang **tertutup kepala** pembicara, muncul dengan wipe kiri→kanan |
| layout `build` | — | Kata kini muncul dari blur ke tajam (bukan hanya fade) |
| `grade.side_vignette` | `0–1` (0.35 ≈ Podcast Cut Teks) | Gelap simetris kiri+kanan (bukan radial, bukan `right_shadow` Poins): pusat cerah, rampa mulai ~22% dari tiap tepi |
| `grade.top_shadow` (+ `top_shadow_fade_ms`) | `0.55` / `900` | Gradasi gelap dari tepi atas (~22% tinggi); fade-in di awal bersamaan teks pembuka (terukur top/mid ≈ 1.1→0.45 dalam ±0.9s) |
| `grade.text_side_shadow` | `0–1` (0.62 ≈ Cut Teks) | Pulse panel gelap per transisi teks: wipe fade-in dari kiri/kanan ~350ms sebelum caption, fade-out di akhir blok. Dipakai bersama face-bias |
| `camera.opening_zoom` + `opening_ms` | 1.0–1.35 / 0–2500 ms (Poins ≈ 1.18 / 800) | Zoom-in sekali di awal klip lalu tahan skala; independen dari `punch_zoom` (boleh 1.0 = tanpa Ken Burns setelahnya) |
| `grade.right_shadow_fade_ms` | 0–2500 (Poins ≈ 800) | Fade-in kekuatan `right_shadow` dari 0→penuh di awal (Live + bake geq `min(1,T/fade)`) |
| `typography.align` `right` (lockup) | — | Pusat blok ~68% lebar; dengan `caption_behind` ≈58% (tuck samping wajah) |
| `typography.caption_behind` | `true` (Poins) | Caption lockup di **layer ASS terpisah** di belakang person-matte (pola sama `hook_behind` / Social Pro): video → teks → orang; tepi rambut/bahu memotong huruf rapi |

Cara kerja judul di belakang kepala: video motion dirender seperti biasa, lalu sidecar membuat mask orang dari frame hasil render (`POST /v1/person-matte`, model `u2net_human_seg`; mask otomatis ikut zoom/crop kamera). FFmpeg kemudian menumpuk video → judul → orang ber-mask (`FfmpegMedia::composite_behind`). Batas atas kepala dari mask menentukan tinggi judul agar ±40% bagian bawah huruf tertutup. Menambah ±10–25 detik per render. Bila sidecar gagal, judul tetap tampil di atas video dan render tidak gagal. Judul ini tidak tampil di Live Edit (hanya Preview Motion dan export).

Yang **belum** bisa otomatis dari video referensi: ilustrasi B-roll (karakter, foto), kartu bergrid hijau berisi gambar potongan, dan judul atas berwarna lain per segmen. Tambahkan manual lewat tab Media di Editor.

Field gaya untuk Word Stack (bisa dipakai gaya lain / hasil belajar): `typography.layout: "build"`, `typography.palette` (daftar warna kata kunci), `typography.align` (`auto`/`left`/`center`/`right`), `camera.framing: "frame_3x4"`, `effects.text_card_every_s` (0 = tanpa kartu hitam). Watermark logo dan outro bermerek dari video referensi belum ditiru (butuh file logo milik sendiri).

Pembaruan tampilan template:

- **Kotak SOROTAN lebih rapat** (Podcast Sorotan): kotak merah digambar pas setinggi huruf kapital, satu baris dengan kata sebelumnya (mis. `PERNAH [MALU!]`), label SOROTAN kecil rata kiri di atas kotak. Lebar kotak dihitung dari tabel lebar glyph font (`crates/media/src/font_widths.rs`, dibangkitkan dari `assets/fonts` dengan fontTools).
- **Teks tidak menutupi wajah**: bila framing *crop* dan wajah terdeteksi, caption & judul hook otomatis turun ke bawah dagu (garis dagu dari track wajah). Saat split-screen dua wajah, caption ditaruh di garis sambungan atas-bawah.

### Teks motion: geser & ubah ukuran (ala CapCut)

Di panel **Live Edit** Editor, semua teks yang dibuat motion (caption lockup, judul hook, teks scene) tampil sebagai lapisan yang bisa diatur:

- **Klik** teks untuk memilih, **seret** untuk memindah, **tarik bulatan sudut** (atau pinch trackpad) untuk memperbesar/memperkecil.
- Caption berlaku untuk semua halaman caption sekaligus; judul hook dan tiap teks scene diatur sendiri-sendiri.
- **Reset** di bilah bawah mengembalikan posisi otomatis (termasuk penghindaran wajah).
- Posisi disimpan di `edit_spec.text_layout` (`{ "caption": {x, y, scale}, "hook": {...}, "scene_0": {...} }`, x/y = titik tengah 0..1) dan dipakai Preview Motion serta export. Klik ikon refresh di *Preview Motion* untuk melihat hasil render akhir.

### Mode editor & tata letak fleksibel

- **Live Edit mode Motion memakai video motion**: setiap render Preview Motion penuh sekaligus menulis `workspace/previews/{id}_preview_base.mp4` (540×960, tanpa audio): kamera/zoom, efek, dan B-roll yang sama tetapi **tanpa teks**. Video ini jadi latar Live Edit (ikut posisi & play/pause pemutar utama, suara tetap dari pemutar utama), lalu teks motion digambar di atasnya sehingga bisa digeser tanpa teks ganda. Video dasar tetap berlaku walau teks digeser atau gaya caption diganti; bila kamera/efek/media berubah, Live Edit kembali ke klip asli dengan tombol *muat video motion* (render ulang).
- **Preview Motion ikut berubah otomatis**: ±1,5 detik setelah edit terakhir di Live Edit (geser teks, simpan gaya), preview dirender ulang di latar (judul panel "memperbarui…"); preview lama tetap bisa diputar sampai versi baru siap. Video dasar tidak dirender ulang bila yang berubah hanya teks.
- **Preview langsung tampil saat membuka editor**: bila preview tersimpan sudah tidak cocok dengan pengaturan klip (status `stale` dari `preview-render` `cached_only`), versi lama tetap langsung diputar dengan label "versi lama" lalu diperbarui otomatis di latar, jadi tidak perlu menunggu layar render. Tombol refresh juga merender di latar bila preview sudah ada. URL preview memakai `?v=<mtime file>` sehingga pemutar hanya memuat ulang bila file benar-benar berubah.
- **Render preview lebih cepat**: Preview Motion dirender di 2/3 resolusi export (720×1280 untuk 9:16) dengan encode cepat (NVENC p2 / x264 veryfast). Teks, caption, dan kamera berskala proporsional sehingga tata letaknya sama dengan export, yang tetap 1080p berkualitas penuh. Video dasar Live Edit tetap 540×960. Klip 46 detik setelah angle diubah: ±19 dtk (sebelumnya ±37 dtk).
- **Play terpisah**: tombol play Live Edit dan Preview Motion berdiri sendiri; memutar salah satu otomatis menjeda yang lain agar suara tidak dobel.
- **Toggle mode di atas** (tengah top bar): **Motion** menampilkan lapisan teks motion yang bisa digeser + panel *Preview Motion*; **Tanpa Motion** menampilkan satu preview besar dengan caption karaoke & banner hook biasa (tanpa lapisan motion). Mode disimpan per klip di `edit_spec.editor_mode` dan menentukan varian yang tercentang di dialog Export. Klip tanpa motion plan selalu di mode Tanpa Motion.
- **Pembatas preview ↔ timeline bisa diseret** (garis dengan pegangan di atas timeline; klik 2x untuk reset). Tinggi track timeline ikut membesar mengikuti tinggi panelnya.
- Panel alat kanan bisa ditutup (tombol X) agar preview lebih lebar; klik tab di kiri untuk membukanya lagi.

### Angle kamera manual (ala CapCut)

Tab **Angle** di Editor memilih bagian video yang tampil di frame 9:16, per segmen waktu:

- **Langsung di Live Edit**: saat tab Angle terbuka, seret video untuk menggeser angle, scroll mouse / cubit untuk zoom (1–3×). Bila playhead belum punya angle, segmen **5 detik** dibuat mulai di playhead (dibatasi segmen tetangga), jadi angle/split tidak menutupi seluruh klip.
- **Rentang segmen bisa diketik**: kotak *Mulai* / *Selesai* (detik relatif awal klip, mis. `28.5` atau `0:28.5`, lalu Enter) di bawah judul segmen; ikon ⌖ mengambil posisi playhead. Rentang dijepit agar tidak menabrak segmen lain (minimal 0,3 dtk).
- **Penanda di timeline**: tiap segmen angle tampil sebagai blok kecil di dasar track video (hijau = angle tunggal, oranye = split). Klik blok untuk membuka tab Angle di segmen itu dan mengeditnya lagi.
- Live Edit tetap memakai **video motion asli** (tanpa teks). Begitu angle diubah, Live Edit sementara menampilkan klip sumber yang di-frame persis sesuai angle (chip "Angle baru · merender motion…"), lalu otomatis kembali ke video motion setelah render latar selesai. Video dasar yang sudah basi tetap dikirim server (`?v=stale-<mtime>`) agar Live Edit tidak jatuh ke klip asli.
- Format kanvas di Live Edit/tab Angle mengikuti yang dipakai render: framing gaya klip (`clip_style.camera.framing`) menang atas pilihan tab Format.
- **Potong angle di playhead** membagi segmen jadi dua (mis. pembicara kiri lalu kanan); preset *Kiri / Tengah / Kanan / Close-up / Lebar*, slider zoom & geser, serta peta mini frame sumber dengan kotak bagian yang tampil (bisa diseret).
- **Split-screen atas-bawah per panel**: tiap segmen bisa berlayout *Satu angle* atau *Split atas/bawah*. Saat playhead berada di momen split-screen AI, kartu "Momen split-screen AI" menawarkan **Atur angle panel** (split tetap, angle tiap panel bisa direvisi) atau **Jadikan satu angle**. Di Live Edit, seret/scroll di separuh atas mengubah panel atas, separuh bawah mengubah panel bawah (panel aktif diberi bingkai berwarna); di panel tab Angle pilih *Panel atas / Panel bawah* untuk preset, slider, dan peta mini (dua kotak "atas"/"bawah"). Daftar momen split AI di bawahnya bisa diklik untuk lompat.
- Bagian tanpa angle tetap otomatis mengikuti wajah; *Kembali otomatis* menghapus semua angle.
- Disimpan di `edit_spec.reframe` (`[{id, start_ms, end_ms, x, y, zoom, layout?, x2?, y2?, zoom2?}]`, ms absolut sumber; `x`/`y` = pusat pandangan 0..1; `layout: "split"` + `x2/y2/zoom2` = panel bawah, panel berasio lebar/(tinggi/2) mis. 1080×960). Saat render, angle menggantikan reframe wajah & offset kamera AI di rentangnya (zoom beat AI tetap dikalikan, split-screen yang bertabrakan dilewati). Berlaku untuk Preview Motion dan export motion maupun biasa. Paling pas dengan Format Kanvas **Auto Frame**; pada mode blur/latar polos angle bekerja lewat zoom.

### Media & B-roll di Editor (ala CapCut)

Tab **Media** di Editor menambah track **Media** di timeline (di bawah track video):

- **Masukkan file**: tombol *Impor file*, tarik & lepas dari Explorer ke editor, atau **Ctrl+V** (screenshot/gambar yang disalin atau file yang di-copy di Explorer). File disalin ke `workspace/media/{clip_id}/`.
- **Rekomendasi AI**: *Rekomendasikan momen B-roll* membaca transkrip (Gemini, fallback Ollama/rule-based) dan menaruh slot oranye di track Media lengkap dengan visual yang disarankan + kata kunci stok. Isi slot dengan *Cari stok* (Pexels/Pixabay), *Pakai library*, atau *Tempel*.
- **Tampilan per segmen**: Full (menutupi pembicara), Kartu (di tengah latar hitam/putih/blur), PiP, Stiker, **Grid** (B-roll + klip asli bersebelahan); warna Asli/Hitam-putih/Vintage; transisi Flash/Zoom/Fade; ukuran & posisi.
- **Mode Belakang**: media di belakang pembicara dengan blend **Screen / Luma / Alpha / Normal / Latar**, opacity, dan clean-plate person-matte (sidecar) agar rambut/tepi lebih rapi.
- **Zoom klip** (Belakang/AE): slider 50–200% (`content_zoom`). 100% = isi penuh bingkai (cover); turunkan bila sumber 16:9 terlalu digigit di atas blur BG. Default slot baru 85%. Ikut Live + idle bake + export (butuh daemon terbaru).
- **Template AE (asset slots)**: bilah slot di Editor mengisi momen visual dari gaya `ae_clock_kinetic` / `ae_finance_monitor` / `ae_snipp_punch` (atau saran AI setelah generate motion). Isi slot dari library/stok/generate.
- **Potong latar → stiker**: hapus latar foto/frame video menjadi PNG transparan (rembg di sidecar).
- Caption, hook, dan teks tetap tampil di atas B-roll; suara B-roll dibisukan. Berlaku untuk Preview Motion dan export (motion maupun biasa).

### SFX, watermark & close footage

- **Track SFX** di timeline: pilih aset bawaan (`assets/sfx/`) atau impor file audio. SFX ikut Preview Motion bake dan export (Live Edit tidak memutar SFX bake agar tidak dobel dengan Preview).
- **Watermark**: sisipkan PNG (bawaan `watermark_motionklip.png` atau file sendiri). Posisi/ukuran di timeline; hapus atau ganti ikut Live + bake + export.
- **Close footage**: klip/video penutup yang **ditambahkan setelah** akhir konten (append, tidak memotong isi). Tampil di timeline, bake, dan export.

### Reset klip & chip progres

- **Reset klip ke asli** (Editor / Review): hapus motion plan + seluruh `edit_spec` (caption override, media, SFX, angle, dll.). Rentang `start`/`end` klip **tetap**. Cache preview motion di server ikut dibersihkan. `POST /api/v1/clips/{id}/reset`.
- **Floating progress chip**: di Studio/Editor menampilkan progres job (render/bake/pipeline) tanpa membuka log.

### Niche Studio & pemilihan klip lebih pintar

Di **Studio**, pilih **niche** proyek (kategori konten). Pipeline memakai strategi jendela kalimat/event yang berbeda: boost klimaks audio, pertahankan percakapan penting di shortlist LLM, isi target jumlah klip dengan gap adaptif + multi-pass (mengurangi under-fill).

### Transkrip ucapan & perbaikan typo AI

Panel **Transkrip Ucapan** di layar Review menampilkan kata Whisper sebagai teks mengalir, dikelompokkan per kalimat/jeda dengan **timestamp** di kiri (klik untuk lompat). Klik kata untuk edit/trim; arahkan kursor ke kata lalu ✕ untuk menghapus. Warna menandai status: kuning diedit, merah dihapus, hijau sisipan, garis oranye waktu hasil estimasi. Ringkasan jumlah kata/diedit/dihapus ada di header.

- **Perbaiki Typo AI** → pilih **Gemini (cloud)** (paling akurat, otomatis fallback ke Qwen bila gagal) atau **Qwen lokal (Ollama)** (offline/privat; model 1.5b kurang akurat). AI hanya *mengusulkan*: dialog tinjauan menampilkan `salah → benar` + alasan; centang yang mau dipakai, teks pengganti bisa diubah, lalu **Terapkan**. Hasilnya disimpan sebagai override caption (bisa dibatalkan dengan *Pulihkan Asli*).
- Endpoint: `POST /api/v1/clips/{id}/transcript/fix-typos` body `{ "engine": "gemini"|"qwen", "words": [{ "idx", "word" }] }` → `{ fixes: [{ idx, from, to, reason }], engine }`. Untuk Gemini, kata yang terdeteksi PII (email/nomor panjang) tidak dikirim bila *redact PII* aktif.

### Transfer proyek antar PC (ZIP pack plug-and-play)

Satu ZIP berisi **video + potongan klip + semua edit** — di PC lain cukup Upload ZIP.

| Langkah | Di mana | Apa |
|---|---|---|
| 1. Export | Home → Projects → **⋮** → **Download sebagai ZIP** | ZIP v3: video sumber + **`clips/*.mp4` (potongan asli)** + edit/motion + B-roll + transkrip. |
| 2. Salin | USB / cloud | Bawa file `.zip` saja. |
| 3. Import | Home → Projects → **Upload ZIP** | Pilih ZIP → proyek `ready`, langsung Review / Editor. Potongan MP4 ikut ke `workspace/clip_cuts/`. |

- Endpoint export: `GET /api/v1/sources/{id}/pack` → `application/zip`
- Endpoint import: `POST /api/v1/packs/import` `{ "zip_path": "…" }`
- Kode: `crates/api/src/pack.rs`; UI: `library_screen.dart` + `project_list_tile.dart`
- Setelah pull: `.\build.ps1 -Only rust` (atau full `.\build.ps1`)
- Di Explorer: buka ZIP → folder **`clips/`** = file MP4 tiap potongan.

### Hapus proyek

Di Home, menu titik tiga pada tiap proyek punya **Hapus proyek** (dengan konfirmasi). Proyek dihapus dari database beserta semua klip, transkrip, keputusan review, upload, dan riwayat job-nya. File video asli dan hasil render di `workspace/` tidak ikut dihapus. Penghapusan ditolak bila proyek masih diproses (job `queued`/`running`).

- Endpoint: `DELETE /api/v1/sources/{id}` → `{ source_id, deleted: true, clips }`; 404 bila tidak ada, 400 bila masih diproses.

### 6. Verifikasi dengan doctor

```powershell
.\scripts\doctor.ps1
```

Skrip ini membandingkan PC dengan konfigurasi referensi dan menandai `[FAIL]` bila ada yang kurang:
- versi tool dan apakah kode sudah sama dengan `origin`;
- FFmpeg punya `libass`;
- font caption benar-benar terpakai: me-render tes caption, lalu memastikan `Montserrat Black` tidak jatuh ke font pengganti;
- NVENC jalan dengan setelan kualitas render;
- CUDA terlihat oleh Whisper;
- paket Python sama dengan `requirements.txt`;
- `app\assets` sinkron, gaya tersedia, dan Gemini key tersimpan.

Target: **0 gagal**. Peringatan versi pip yang berbeda biasanya aman, tetapi untuk hasil identik samakan versinya.

### Catatan khusus GTX 1650 Ti (4 GB VRAM)

- **Whisper** memakai `large-v3-turbo` int8 (~1–1,5 GB VRAM), aman untuk 4 GB. Hindari menjalankan game/aplikasi GPU berat bersamaan.
- **NVENC** GTX 1650 Ti mendukung H.264. Bila `doctor.ps1` melaporkan NVENC gagal, update driver; render tetap jalan lewat `libx264` (CPU) tetapi lebih lambat.
- **Ollama** `qwen2.5:1.5b` muat di 4 GB; model yang lebih besar (7b) akan berbagi VRAM dengan Whisper dan bisa membuat proses lambat.
- **Kecepatan:** waktu proses lebih lama dibanding RTX 3060, tetapi **tampilan hasil render harus sama**. Jika tampilannya berbeda, hampir selalu penyebabnya salah satu baris `[FAIL]` di `doctor.ps1`, bukan GPU-nya.

### Troubleshooting cepat

| Gejala | Penyebab umum | Solusi |
|---|---|---|
| Caption polos (bukan lockup kata besar) | Gaya hasil belajar tidak ada di `workspace/styles` | `.\build.ps1`, lalu pilih ulang gaya di Studio |
| Caption tidak muncul sama sekali di render | FFmpeg tanpa `libass` (build essentials/lama) | `winget install Gyan.FFmpeg` (full), pastikan `ffmpeg` di PATH menunjuk ke build itu |
| Font caption seperti Arial | `assets\fonts` tidak ditemukan / daemon dijalankan dari folder lain | Jalankan lewat `.\build.ps1` dari root repo, atau set `CLIPFORGE_ASSETS_ROOT` ke folder repo |
| Video hasil crop buram | Sumber terunduh 360p / encoder default | Pasang Node.js + `yt-dlp[default]`, unduh ulang video; cek log job "Resolusi Rendah" |
| Ikon/stiker hilang di aplikasi | `app\assets` kosong | `.\build.ps1` (sinkron otomatis) |
| Motion memakai "Fallback: gemini-…-lite" | Kuota model utama habis / tier berbeda | Samakan panel AI Creative Director, atau tunggu kuota harian reset |
| Transkrip/caption makin telat di video panjang | Sidecar versi lama (drift 32 ms/menit) | `git pull`, restart `.\build.ps1 -Only sidecar`, proses ulang video |
| Caption terlambat setelah edit di **Teks Bebas** | Versi lama menyelaraskan paragraf per posisi kata, sehingga sisipan menggeser waktu kata sesudahnya | Sudah diperbaiki (penyelarasan edit-distance di `app/lib/core/models/paragraph_overrides.dart`). Klip yang telanjur rusak: buka Teks Bebas lalu simpan ulang, atau *Pulihkan Asli* |
| Motion tidak terdeteksi walau API key sudah diganti | Gemini sempat 503 (high demand) dan plan kosong tersimpan di cache respons | Sudah diperbaiki: plan dengan kurang dari 3 beat dibuang dari cache. Tunggu sebentar lalu **Regenerate Motion** |
| Judul di belakang kepala tidak tertutup kepala | Sidecar mati / model mask gagal diunduh | Cek `logs\sidecar.log`, pastikan drive C: tidak penuh, restart `.\build.ps1 -Only sidecar` |
| Grid (split-screen) tidak muncul di Podcast Kinetik Grid | Sumber hanya berisi satu wajah | Wajar; split otomatis butuh dua wajah dalam frame. Bisa diatur manual di tab Angle → *Split atas/bawah* |
| PUT edit / angle dapat `409 CONFLICT` setelah pull | Migrasi `edit_rev`/`motion_rev` belum jalan, atau editor lama vs regenerate motion | `.\build.ps1` / restart daemon; cek kolom di SQL. Bila baru regenerate motion, biarkan editor reload (jangan paksa retry motion) |
| Zoom klip Live berubah, Bake tetap “zoom penuh” | Daemon Rust belum di-rebuild setelah pull | `.\build.ps1 -Only rust`, lalu Bake! / tunggu idle bake |
| Export motion tanpa transcript (Preview ada teks) | `show_captions: false` + lockup dikosongkan | Pull terbaru (lockup tetap pakai transkrip); cek toggle track Caption |
| Watermark lama tetap di bake setelah dihapus | Cache preview / bake belum refresh | Hapus watermark di Editor, tunggu idle bake, atau refresh Preview Motion |
| Suara dobel Live + Preview | Versi lama mem-bake audio di keduanya | Pull terbaru: audio bake hanya di Preview Motion |
| Gaya AE / Kinetik tidak muncul di Studio | Belum disalin ke `workspace/styles` | `.\build.ps1`, lalu pilih ulang gaya |

---

## 🧪 Testing & Code Quality Gates

We adhere to strict quality gates across both frontend and backend:

### Rust Backend
```bash
# Run unit & integration tests:
cargo test

# Check linting with strict warnings:
cargo clippy -- -D warnings
```

### Flutter Frontend
```bash
cd app

# Analyze code (0 warnings policy):
flutter analyze

# Run complete test suite:
flutter test
```

---

## 🎬 How to Use

1. **Ingest**: Open the **Studio** screen. Paste a YouTube or TikTok link, or select a local `.mp4` file.
2. **Auto-Process**: The pipeline will:
   - Download/import the video.
   - Generate a lightweight 720p preview proxy.
   - Transcribe audio with timestamps via Faster-Whisper.
   - Extract audio and visual energy signals.
   - Score and extract clip candidates with Ollama LLM.
3. **Review (The 30-Second Rule)**:
   - Navigate to the **Review** screen.
   - Watch the 9:16 vertical proxy video with synchronized captions.
   - Press **A** (`Approve`) or **R** (`Reject`).
4. **Editor & Export**:
   - Open the **Editor** to tweak crop boundaries (Face Tracking / Blur-fill), edit subtitles, and adjust typography.
   - Click **Mulai Render** to export the final high-definition 1080x1920 Short with NVENC hardware acceleration.

---

## 🤝 Contributing

Contributions, issues, and feature requests are welcome!

1. Fork the project.
2. Create your feature branch (`git checkout -b feat/amazing-feature`).
3. Commit your changes (`git commit -m "feat: add amazing feature"`).
4. Run code quality checks (`cargo clippy -- -D warnings` and `flutter analyze`).
5. Push to the branch (`git push origin feat/amazing-feature`).
6. Open a Pull Request.

---

## 📄 License

This project is licensed under the [MIT License](LICENSE).

