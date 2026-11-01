# Rekam Keputusan Arsitektur & Deviasi (DECISIONS.md)

Dokumen ini mencatat keputusan arsitektural dan deviasi dari PRD sesuai panduan AGENTS.md Bagian 3.4.

---

### DECISION-001: Pemisahan Folder Flutter App ke Luar Monorepo Backend
* **Tanggal:** 31 Oktober 2026
* **Dasar PRD:** PRD Bagian 7 mengusulkan struktur direktori monorepo (`app/` di dalam folder root `Clipforge`).
* **Instruksi Pengguna:** Pengguna menginstruksikan secara eksplisit agar project Flutter ditaruh di folder terpisah di luar `Clipforge` (`D:\flutterproject\clipforge_app`).
* **Keputusan:** Folder `D:\flutterproject\clipforge_app` dibuat sebagai Flutter project independen, dengan backend Rust tetap berada di `D:\flutterproject\Clipforge`.
* **Dampak:** Backend dan frontend memiliki repositori/manajemen dependensi mandiri namun tetap berbagi skema kontrak REST dan WebSocket JSON yang sama persis (PRD Bagian 9 & 14).

---

### DECISION-002: Penggunaan Toolchain Rust GNU (x86_64-pc-windows-gnu)
* **Tanggal:** 31 Oktober 2026
* **Dasar PRD:** PRD Bagian 6 merekomendasikan Rust 1.99.1.
* **Kondisi Lingkungan:** Lingkungan mesin Windows pengguna belum memiliki MSVC `link.exe` dan download toolchain 1.99.1 mengalami timeout pada jaringan.
* **Keputusan:** Menggunakan `stable-x86_64-pc-windows-gnu` (Rust 1.97.1) yang sudah terinstall lokal dan terverifikasi berhasil meng-compile seluruh 10 crates, lolos `cargo check`, `cargo fmt`, `cargo clippy -- -D warnings`, dan `cargo test`.
* **Dampak:** Kompilasi backend berjalan lancar tanpa ketergantungan pada Visual Studio C++ build tools.

---

### DECISION-003: Implementasi UI Flutter Sesuai Token DESIGN.md & Screenshot Referensi
* **Tanggal:** 31 Oktober 2026
* **Dasar PRD:** PRD Bagian 12 & 16, dan DESIGN.md Bagian 1–8.
* **Implementasi:**
  1. Palet warna netral gelap (`#0C0C0C`, `#141414`, `#1E1E1E`, `#292929`), aksen brand mint/teal (`#2FD3B7`), selection kuning (`#F6C214`), serta warna trek timeline (video, audio, text, effect, voice, caption, overlay).
  2. Layar Library/Beranda: Header sapaan, banner gradien (`#0F9183` → `#A27CF4` → `#F2456C`) dengan search field putih, aksi cepat bulat (Camera, AI model, Retouch, Caption, AutoCut), kartu folder mint, dan baris proyek.
  3. Layar Review: Pratinjau 9:16, timeline trim handle kuning, bar skor komposit dan 6 sinyal AI, hook headline, tombol Tolak dan Approve.
  4. Layar Editor 6-Tab: Multi-track timeline (video kuning, audio ungu, teks hijau, efek pink, voice biru), kontrol playhead & ruler, bilah tab (Cut, Text, Music, Sticker, Filter, Adjust), serta panel alat Typography (font Geist, berat font, swatch warna, kontrol segmented align & case).
  5. Layar Jadwal, Analytics, Settings (System Health / Doctor), dan Studio Ingest.
  6. Navigasi adaptif: Bottom navigation bar di HP (dengan tombol + putih di tengah) dan Sidebar / Rail di Desktop/Tablet.

