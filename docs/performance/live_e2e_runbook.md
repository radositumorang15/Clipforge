# Live Multi-Service E2E & Failure Injection Runbook (Phase E)

Prosedur verifikasi end-to-end dengan **seluruh komponen aktif bersamaan**:
1. PostgreSQL (`127.0.0.1:5432`)
2. Python ML Sidecar (`127.0.0.1:8000`)
3. Ollama LLM (`127.0.0.1:11434`)
4. Rust Daemon terbaru (`127.0.0.1:3000`)
5. Flutter Desktop App (`clipforge_app` via `video_player_win` MediaFoundation nyata)

> **Catatan Kejujuran:** Pengujian mock/headless tidak menggantikan checklist E2E fisik di bawah ini. Jangan menandai Phase E selesai penuh sebelum skenario runtime dijalankan pada daemon & GUI live.

---

## 1. Menyalakan Seluruh Stack (Versi Build Terbaru)
```powershell
cd d:\flutter_project\Clipforge
.\build.ps1 -Status
# Rebuild & restart stack terbaru:
.\build.ps1
# Atau jalankan pengecekan live non-destruktif terhadap port daemon/sidecar/ollama/pg:
.\scripts\e2e_hardening_check.ps1
```

## 2. Skenario Wajib & Kriteria Lulus

| # | Skenario | Langkah Eksekusi | Kriteria Lulus |
|---|---|---|---|
| E1 | **Health & Resource Telemetry Live** | Buka `SettingsScreen` di Flutter Desktop & hit `GET /api/v1/health` | `pressure`, `cpu_used_pct`, `ram_available_mb`, `vram_used_mb/vram_total_mb`, `disk_free_mb`, `active_ffmpeg_processes`, `queue_depth` tampil nyata (tidak fallback `NORMAL` palsu). |
| E2 | **Cancellation AI Motion & Learn Style Live** | 1) Klik `Generate AI Motion`, klik `Batalkan` saat `AI Director` dan ulangi saat `Render preview`.<br>2) Buka `Pelajari Gaya dari Video` -> isi video referensi -> klik `Batalkan` saat ekstrak frame. | Status UI berubah `Dibatalkan`, endpoint `/cancel` merespons, `Get-Process ffmpeg` tidak menyisakan orphan `ffmpeg.exe`, `motion_spec` / `_preview.mp4` / `StyleLibrary` lama tetap utuh, dan tidak ada event stale menimpa status `cancelled`. |
| E3 | **Rapid Clip Switching (MediaFoundation Live)** | Di `ReviewScreen` & `EditorScreen`, klik pindah 10+ klip beruntun tiap ~250ms saat auto-bake berjalan. | Tidak ada freeze/crash `video_player_win`, preview klip sebelumnya tidak muncul di klip aktif (`_videoSetupGen` & `_motionPreviewReqId`), tidak ada leak player handle. |
| E4 | **Daemon Crash & Restart Recovery** | Saat render/import menulis file `.tmp`, jalankan `Stop-Process -Name clipforge-daemon -Force`, cek `.tmp` ada, lalu start ulang `.\build.ps1 -Only rust -SkipBuild`. | Semua child `ffmpeg.exe` ikut mati (`ChildJobGuard` Windows Job Object), boot daemon langsung menghapus `.tmp` yatim (`Duration::ZERO`), output `.mp4` valid lama tidak rusak. |
| E5 | **Disk Pressure & ENOSPC Pre-flight** | Uji volume dengan ruang bebas `< 256 MB` (preview) / `< 512 MB` (export), atau simulasi disk penuh via VHD kecil. | Backend menolak sebelum FFmpeg menulis separuh file (`Validation` / `TaskFailureReport`), tidak merusak file output sebelumnya, dan Settings menampilkan pressure `Critical`. |
| E6 | **Encoder Fallback Runtime (`NVENC -> QSV/libx264`)** | Jalankan `CLIPFORGE_FLAG_HW_ENCODE=0` atau picu kegagalan NVENC (mis. batas sesi NVENC penuh / driver sibuk). | Sistem fallback ke encoder berikutnya hingga `libx264` tanpa crash, hasil video tetap valid (audio+video), dan `TaskFailureReport` (jika gagal total) menampilkan ID korelasi `cf_*` serta tombol fallback CPU. |
| E7 | **Diagnostics Bundle & Bug Report UI** | Klik `Export Diagnostics` di `SettingsScreen` dan periksa zip/json dari `/api/v1/diagnostics/bundle`. | File bundle terekspor dengan redaksi API key/token dan berisi snapshot health + log rotasi terbaru. |
