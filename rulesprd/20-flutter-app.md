# Aturan Flutter (aplikasi)

Berlaku untuk `app/**`. Aturan inti di `AGENTS.md` dan tampilan di `docs/DESIGN.md` tetap berlaku.

## Dari PRD

- Flutter hanya UI. Tidak ada logika pemrosesan video, scoring, atau pemanggilan model di aplikasi. [PRD bagian 5]
- Satu basis kode untuk desktop dan HP. Layout dua panel di desktop, satu kolom di HP. State di Riverpod. Data dari REST dan WebSocket yang sama. [PRD bagian 12]
- Struktur feature-first: `lib/core/` (klien REST dengan dio, klien WebSocket, model, tema) dan `lib/features/` (library, review, schedule, analytics, settings). [PRD bagian 7]
- Model data mengikuti skema JSON yang sama dengan Rust. Jangan menambah field yang tidak ada di kontrak API (PRD bagian 9). [PRD bagian 14]
- Layar Review adalah inti: satu keputusan per klip dalam 30 detik. Setiap kandidat menampilkan alasan dan skor per sinyal. Approve dan Tolak bisa dibatalkan. Job gagal menampilkan tahap, pesan, dan tombol coba lagi. [PRD bagian 12]
- Desktop punya pintasan keyboard. HP memakai geser. [PRD bagian 12]
- Tes: widget test layar Review, golden test, integration test desktop. [PRD bagian 14]
- Versi paket: jangan menulis dari ingatan. Ambil dari `flutter pub add` atau `pubspec.lock`.

## Dari DESIGN.md

- Semua warna, spasi, radius, dan gerak dari token (`CfColors`, `CfSpace`, `CfRadius`, `CfMotion`) dan `CfTrackColors`. Dilarang `Color(0x...)` di luar berkas token.
- Layout dipilih oleh lebar jendela lewat `AdaptiveLayout` (compact, medium, expanded, large), bukan oleh platform.
- Semua ikon tombol punya label semantik. Status punya ikon dan teks, bukan hanya warna.
- Fokus keyboard terlihat. Target sentuh 48 dp di HP dan 36 dp di desktop.

## Sebelum selesai

`flutter analyze` dan `flutter test`. Untuk perubahan UI, cek di empat kelas jendela dan skala teks 130%, lalu lampirkan hasil atau tangkapan layar. Bila tidak bisa menjalankan aplikasi, tulis "belum dijalankan".
