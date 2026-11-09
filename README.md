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

---

## 🖥️ Setup di PC Baru (mis. laptop GTX 1650 Ti) agar Hasilnya Sama

Hasil render (caption, gaya motion, ketajaman) bergantung pada **kode + tool + aset + data lokal**. Hanya kode dan aset yang ikut `git pull`; sisanya harus disiapkan di setiap PC. Ikuti langkah di bawah berurutan, lalu jalankan `.\scripts\doctor.ps1` untuk memastikan semuanya sama.

### Apa saja yang TIDAK ikut git (dan dampaknya bila tidak ada)

| Yang tidak ikut git | Dampak bila tidak ada | Cara menyiapkan |
|---|---|---|
| `workspace/styles/*.json` (gaya hasil "belajar gaya") | **Caption lockup (kata besar + kata pendukung), hit frame, split-screen hilang** → caption kembali ke karaoke biasa | Otomatis: `build.ps1` menyalin `seed/styles/` → `workspace/styles/` |
| `app/assets/` (ikon motion, stiker, style pack, SFX, font) | Aplikasi Flutter gagal build / ikon & stiker tidak tampil | Otomatis: `build.ps1` menyinkronkan `assets/` → `app/assets/` |
| Gemini API key | Director AI & belajar gaya tidak jalan / memakai fallback lokal | Isi lagi di aplikasi → menu **Settings** → panel **AI Creative Director** (disimpan di Windows Credential Manager, per PC) |
| Pengaturan AI (tier billing, model berbayar) | Model Gemini yang dipilih berbeda → gaya motion berbeda | Samakan di panel **AI Creative Director** (Paket Akun AI, Izinkan Model Berbayar) |
| Database PostgreSQL (sumber, klip, transkrip) | Proyek lama tidak ada di PC baru | Normal; proses ulang video di PC baru |
| FFmpeg, yt-dlp + JS runtime, paket Python | Caption tidak ter-render, video 360p, Whisper di CPU | Langkah 1–3 di bawah |
| `.env` | Hanya untuk tunnel/URL publik (`start-tunnel.ps1`) | Tidak wajib untuk pemakaian lokal |

> Gaya yang Anda pelajari di satu PC tidak otomatis pindah. Setelah membuat gaya baru yang ingin dibagikan, salin file JSON-nya dari `workspace/styles/` ke `seed/styles/` lalu commit.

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
- `yt-dlp[default]` (termasuk `yt-dlp-ejs`).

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

---


### 3. Clone repo & pasang paket Python

```powershell
git clone https://github.com/radositumorang15/Clipforge.git
cd Clipforge
python -m pip install -r sidecar\requirements.txt
ollama pull qwen2.5:1.5b
```

`requirements.txt` sudah dipin ke versi PC referensi. Isinya antara lain:
- `faster-whisper` + `ctranslate2` (CUDA cuDNN sudah ikut di wheel Windows) + `nvidia-cublas-cu12`;
- `yt-dlp[default]` (termasuk `yt-dlp-ejs`).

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

