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
- **Fast 360p HTTP Proxy Streaming**: Real-time seeking and video preview with dynamic timecode and trim handles.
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
│   ├── media/                 # FFmpeg wrapper (NVENC, probe, 360p proxy, blur-fill 9:16)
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
└── scripts/                   # Auxiliary monitor and maintenance scripts
```

---

## ⚙️ Prerequisites & System Requirements

### Minimum Requirements
- **OS**: Windows 10/11 64-bit or Linux (Ubuntu 22.04+)
- **GPU**: NVIDIA GPU with minimum 4 GB VRAM (CUDA 12+ recommended)
- **RAM**: 16 GB System Memory
- **Disk**: 20 GB free space for downloads and proxy video storage

### Required Software
1. **Rust**: 1.80+ (`rustup default stable`)
2. **Flutter SDK**: 3.24+ with Dart 3.5+
3. **Python**: 3.10 or 3.11 with `pip`
4. **PostgreSQL**: 15+ (Running locally on port 5432)
5. **Ollama**: Installed and running with `qwen2.5:1.5b` or `qwen2.5:7b`
6. **FFmpeg & yt-dlp**: In system `PATH` (compiled with `h264_nvenc` support)

---

## 🚀 Quick Start Guide

### 1. Clone the Repository

```bash
git clone https://github.com/radositumorang15/Clipforge.git
cd Clipforge
```

### 2. Configure Environment

Create a `.env` file or export environment variables:

```env
DATABASE_URL=postgres://postgres:postgres@localhost:5432/clipforge
OLLAMA_URL=http://localhost:11434
SIDECAR_URL=http://localhost:8000
WORKSPACE_DIR=./workspace
RUST_LOG=info
```

### 3. Pull Ollama Model

```bash
ollama pull qwen2.5:1.5b
```

### 4. Setup Python Sidecar

```bash
cd sidecar
python -m venv .venv
# Windows:
.venv\Scripts\activate
# Linux/macOS:
# source .venv/bin/activate
pip install -r requirements.txt
# Pastikan pustaka NVIDIA CUDA terpasang untuk akselerasi Faster-Whisper GPU:
pip install nvidia-cublas-cu12 nvidia-cudnn-cu12
cd ..
```

### 5. Launch All Services with One Command (Windows)

We provide an orchestration script that starts and verifies Ollama, PostgreSQL, the Python Sidecar, and the Rust Daemon:

```powershell
# Start all background services and verify health:
.\build.ps1

# Check real-time service health & VRAM metrics:
.\build.ps1 -Status

# Stop all running services:
.\build.ps1 -Stop
```

### 6. Run the Flutter Studio App

```bash
cd app
flutter pub get
flutter run -d windows
```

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
   - Generate a lightweight 360p preview proxy.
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

