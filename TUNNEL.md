# 🌐 ClipForge - Cloudflare Tunnel & Remote Access Guide

Dokumentasi konfigurasi Cloudflare Tunnel untuk mengakses backend ClipForge (Port 3000) dan aplikasi Flutter dari perangkat lain (HP Android fisik, laptop, atau PC lain) melalui internet publik tanpa perlu port forwarding atau kabel USB.

---

## ⚡ URL Publik Aktif Saat Ini

| Komponen | URL Publik | Keterangan |
| :--- | :--- | :--- |
| **Public Tunnel URL** | `https://realtors-hill-linear-shown.trycloudflare.com` | Akses web publik & file media proxy |
| **API Endpoint** | `https://realtors-hill-linear-shown.trycloudflare.com/api/v1` | Endpoint REST API Flutter |
| **Local Target** | `http://127.0.0.1:3000` | Server Axum Rust Backend lokal |

> **Catatan:** Quick Tunnel `trycloudflare.com` aktif secara gratis tanpa login. Jika tunnel dimulai ulang, URL baru akan dibuat otomatis dan disinkronkan oleh skrip `start-tunnel.ps1`.

---

## 📱 Cara Mengakses dari Perangkat Lain

### 1. Dari HP Android (Fisik) Tanpa Kabel
Aplikasi Flutter telah dikonfigurasi menggunakan URL publik di atas sebagai default API Base URL. Anda tidak perlu lagi menjalankan `adb reverse tcp:3000 tcp:3000`. Cukup buka dan jalankan aplikasi:
```bash
flutter run -d <id_perangkat_android>
```
Atau jika membuat file APK release:
```bash
flutter build apk --release
```
Aplikasi yang terpasang di HP Android akan langsung terhubung ke backend ClipForge Anda dari jaringan internet mana pun (Wi-Fi, 4G, 5G).

### 2. Dari PC / Laptop Lain
Pada perangkat lain, Anda dapat menjalankan aplikasi Flutter dengan menyetel argumen define:
```bash
flutter run -d windows --dart-define=API_BASE_URL=https://realtors-hill-linear-shown.trycloudflare.com/api/v1
```

### 3. Akses via Web Browser (Flutter Web)
```bash
flutter run -d chrome --dart-define=API_BASE_URL=https://realtors-hill-linear-shown.trycloudflare.com/api/v1
```

---

## 🛠️ Manajemen Cloudflare Tunnel (`start-tunnel.ps1`)

Gunakan skrip PowerShell `start-tunnel.ps1` di root proyek untuk mengontrol tunnel:

### Memulai / Restart Tunnel
```powershell
.\start-tunnel.ps1
```
*Skrip ini akan otomatis mendeteksi URL baru dari Cloudflare dan memperbarui file `.env` serta `api_client.dart` secara instan.*

### Memeriksa Status Tunnel
```powershell
.\start-tunnel.ps1 -Status
```

### Menghentikan Tunnel
```powershell
.\start-tunnel.ps1 -Stop
```

---

## ⚙️ File Konfigurasi Terkait

1. **`.env` & `app/.env`:**
   ```env
   API_BASE_URL=https://realtors-hill-linear-shown.trycloudflare.com/api/v1
   PUBLIC_TUNNEL_URL=https://realtors-hill-linear-shown.trycloudflare.com
   LOCAL_API_URL=http://127.0.0.1:3000/api/v1
   ```

2. **`app/lib/core/network/api_client.dart`:**
   ```dart
   String _resolveBaseUrl() {
     return const String.fromEnvironment(
       'API_BASE_URL',
       defaultValue: 'https://realtors-hill-linear-shown.trycloudflare.com/api/v1',
     );
   }
   ```
