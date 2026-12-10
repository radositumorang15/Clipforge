# ClipForge App (Flutter Frontend)

Aplikasi frontend lintas platform untuk **ClipForge** — studio AI lokal untuk mengekstrak, menilai, mengedit, dan mengekspor klip vertikal (YouTube Shorts, TikTok, Instagram Reels) dari video berdurasi panjang.

Dirancang untuk pengalaman responsif di **Windows Desktop** (target utama), **Android**, **iOS**, dan **Web** dengan navigasi adaptif (Bottom Navigation untuk mobile, Navigation Rail 80dp untuk tablet, dan Sidebar 240dp untuk desktop).

---

## 🛠️ Tech Stack

### Core & Runtime
| Kategori | Teknologi | Versi / Keterangan |
|---|---|---|
| Framework | **Flutter** | `3.44+` (stable), Material Design 3 (dark theme) |
| Bahasa | **Dart SDK** | `^3.10.8` |
| State Management | **flutter_riverpod** | `^3.3.2` |
| Routing | **go_router** | `^17.5.0` (`ShellRoute` + full-screen editor/review routes) |
| HTTP Client | **dio** | `^5.11.1` (request correlation & error interceptor) |
| Real-Time Events | **web_socket_channel** | `^3.0.3` (auto-reconnect & event sequence tracking) |

### Media, Preview & Desktop UX
| Kategori | Paket | Fungsi |
|---|---|---|
| Video Player | `video_player ^2.11.1` + `video_player_win ^3.3.1` | Pemutaran 720p HTTP proxy stream & preview klip (registrasi native Windows) |
| Audio / SFX | `audioplayers ^6.0.0` | Pratinjau efek suara (SFX) di editor |
| Input & File | `file_picker ^13.3.2`, `desktop_drop ^0.8.4`, `pasteboard ^0.5.0`, `cross_file ^0.3.5` | Pilih file, drag-and-drop desktop, clipboard, dan simpan file lintas platform (`io` / `web`) |
| UI & Ikon | `lucide_icons_flutter ^4.0.1`, `google_fonts ^8.2.1`, `cached_network_image ^3.4.1`, `shimmer ^3.0.0` | Ikonografi, tipografi UI, caching thumbnail, dan skeleton loading |
| Motion / ASS Fonts | Bundled TTF (`assets/fonts/`) | `Poppins`, `Anton`, `Archivo Black`, `Crimson Text`, `DM Serif Display`, `Playfair Display`, `Montserrat` agar live preview identik dengan hasil render ASS/FFmpeg |
| Dev & Branding | `flutter_lints ^6.0.0`, `flutter_launcher_icons ^0.14.4`, `flutter_native_splash ^2.4.6` | Linting, ikon launcher multi-platform, dan native splash screen |

### Integrasi Backend (Monorepo)
Frontend ini berkomunikasi dengan backend lokal ClipForge melalui **REST API** (`/api/v1`) dan **WebSocket** (`/ws`):
- **Rust Daemon (`crates/daemon`)** — Axum `0.8` + SQLx `0.8` + PostgreSQL (`FOR UPDATE SKIP LOCKED` queue) + FFmpeg NVENC pipeline + engine motion/thumbnail (`crates/motion`, `crates/thumbnail`) di port `3000`.
- **Python ML Sidecar (`sidecar/`)** — FastAPI di port `8000` (Faster-Whisper CUDA, YAMNet audio events, MediaPipe/OpenCV face & motion tracking, `rembg` subject masking).
- **Ollama LLM** — Inferensi LLM lokal di port `11434`.

---

## ✨ Fitur Utama Aplikasi

- **Library (`/`)** — Manajemen proyek sumber, folder, pencarian, dan daftar klip hasil ekstraksi.
- **Studio (`/studio`)** — Ingest video dari URL maupun file lokal (mendukung drag-and-drop), serta pemantauan progres pipeline secara real-time via WebSocket.
- **30s Review (`/review`)** — Tinjauan cepat klip dengan indikator multi-signal AI score.
- **Multi-Track Editor (`/editor`)** — Editor klip layar penuh dengan:
  - Trim presisi & multi-track timeline (`ClipTimeline`, `MotionBeatsTimelineStrip`).
  - Caption interaktif bergaya CapCut (`CapCutCaptionOverlay`) & override per paragraf.
  - Live motion preview (`MotionPreviewPlayer`, `MotionCameraSampler`, `FlashBlur`, `MotionTextLayer`, dan AE asset slots).
  - Pengaturan angle/zoom framing (`AngleFramedVideo`) dan tata letak **Gaming Split-View** (`GamingCompositionPanel` & `GamingCompositionTrack`).
  - Media overlay, text overlay, dan sinkronisasi live preview vs server bake.
- **Thumbnail Studio** — Generator dan editor cover/thumbnail berbasis template (`features/thumbnail_studio/`).
- **Pre-Export (`/pre-export`)** — Konfigurasi akhir & ekspor batch.
- **Schedule (`/schedule`), Analytics (`/analytics`), & Settings (`/settings`)** — Penjadwalan konten, ringkasan analitik, serta konfigurasi sistem & AI Director.

---

## 📂 Struktur Direktori

```text
app/
├── assets/
│   ├── fonts/               # Font render ASS/motion untuk pratinjau presisi
│   ├── images/              # Ikon aplikasi, splash screen, watermark
│   ├── motion_icons/png/    # Aset ikon motion
│   ├── sfx/                 # Aset efek suara untuk pratinjau audio
│   ├── stickers/png/        # Aset stiker overlay
│   └── style_packs/         # Preset gaya visual
├── lib/
│   ├── main.dart            # Entry point, ProviderScope, WindowsVideoPlayer init
│   ├── router.dart          # Konfigurasi GoRouter (ShellRoute & full-screen routes)
│   ├── app_shell.dart       # Navigasi adaptif (Mobile / Tablet / Desktop)
│   ├── core/
│   │   ├── diagnostics/     # Perf tracing (perf_trace.dart)
│   │   ├── editor/          # Session edit, playback controller, trim math & timeline
│   │   ├── models/          # Model domain (Clip, Caption, Angle, Gaming, Motion, Job, dll.)
│   │   ├── motion/          # Engine live motion (camera sampler, easing, flash blur, commands)
│   │   ├── network/         # Dio ApiClient & WsClient (auto-reconnect)
│   │   ├── platform/        # File saver abstraksi IO & Web
│   │   ├── providers/       # Riverpod providers (clipforge, media, motion_text, studio_session)
│   │   ├── responsive/      # AdaptiveLayout & density tokens
│   │   ├── theme/           # Design tokens (warna, tipografi, spacing, radius, motion, track)
│   │   └── widgets/         # Komponen UI reusable (timeline, player, caption overlay, dll.)
│   └── features/
│       ├── analytics/
│       ├── editor/          # EditorScreen + widgets (angle, gaming split, media, motion text, export)
│       ├── export/          # PreExportScreen
│       ├── library/
│       ├── review/
│       ├── schedule/
│       ├── settings/
│       ├── studio/
│       └── thumbnail_studio/
├── test/                    # Unit, widget, regression, motion, dan perf tests
├── build.ps1                # Wrapper menuju ..\build.ps1 di root monorepo
└── pubspec.yaml
```

---

## 🚀 Menjalankan & Pengembangan

### 1. Prasyarat
- Flutter SDK `3.44+` (Dart `3.10.8+`)
- Backend ClipForge berjalan di `http://127.0.0.1:3000` (lihat [README.md](../README.md) di root repo).

### 2. Instalasi Dependensi
```powershell
cd d:\flutter_project\Clipforge\app
flutter pub get
```

### 3. Menjalankan Aplikasi
- **Windows Desktop (default, langsung ke `127.0.0.1:3000`)**:
  ```powershell
  flutter run -d windows
  ```
- **Web (Chrome)**:
  ```powershell
  flutter run -d chrome
  ```
- **Android via USB (gunakan `adb reverse`)**:
  ```powershell
  adb reverse tcp:3000 tcp:3000
  flutter run -d android
  ```
- **Android / Remote via Cloudflare Tunnel atau custom endpoint**:
  ```powershell
  flutter run -d android --dart-define=API_BASE_URL=https://<tunnel-anda>.trycloudflare.com/api/v1
  ```

> **Catatan:** Wrapper `.\build.ps1` tersedia di folder `app/` untuk langsung memanggil skrip orkestrasi root (`..\build.ps1`), misalnya `.\build.ps1 -Only rust` setelah menarik perubahan pada backend/FFmpeg.

---

## 🧪 Testing & Maintenance

```powershell
# Static analysis
flutter analyze

# Jalankan seluruh unit & widget test
flutter test

# Regenerasi launcher icon (setelah mengubah assets/images/clipforge-icon.png)
dart run flutter_launcher_icons

# Regenerasi native splash screen
dart run flutter_native_splash:create
```
