# Aturan Rust (backend)

Berlaku untuk `crates/**` dan `Cargo.toml`. Aturan inti di `AGENTS.md` tetap berlaku.

## Dari PRD

- Rust stable edition 2024, dikunci di `rust-toolchain.toml`. Pakai 1.99.1 atau lebih baru. Jangan 1.99.0 (miscompile FFI bool di x86_64). [PRD bagian 6]
- Aturan dependensi crate: `core` tidak bergantung ke crate lain. `pipeline` boleh memakai `media`, `scoring`, `llm`, `db`. `api` hanya memanggil `pipeline` dan `db`, tidak pernah FFmpeg atau sidecar langsung. [PRD bagian 7]
- Satu binary `daemon` (API dan worker). [PRD bagian 7]
- Antrean job: tabel PostgreSQL dengan SKIP LOCKED dan LISTEN/NOTIFY. Jangan menambah apalis. [PRD bagian 5]
- Job harus idempoten dan bisa dilanjutkan setelah crash. Tulis tes yang mematikan proses di tengah job. [PRD bagian 4, 14]
- Satu model berat di VRAM per waktu. Panggil `POST /v1/unload` pada sidecar dan `keep_alive` bernilai 0 pada Ollama setelah tahapnya selesai. [PRD bagian 18.2]
- LLM lewat trait `Llm`. Ollama dipanggil langsung dari Rust. Keluaran divalidasi dengan serde dan diulang sekali bila tidak valid. [PRD bagian 5, 18.3]
- `ort` masih RC: kunci versi persis dan isolasi di balik trait. `whisper-rs` bukan jalur MVP. [PRD bagian 6]
- sqlx memakai mode offline di CI. Query baru harus lolos pengecekan offline. [PRD bagian 14]
- FFmpeg dan sidecar dipanggil dengan argumen array lewat `std::process::Command` atau `tokio::process::Command`. Tanpa shell. [PRD bagian 13]
- Log lewat `tracing`, terstruktur. Catat durasi dan puncak VRAM per tahap per job. Jangan log token atau transkrip lengkap. [PRD bagian 14, 13]
- Batas karakter judul dan caption dibaca dari `capabilities()` tiap platform, bukan angka tetap di kode. [PRD bagian 18.3]
- Versi crate: jangan menulis versi dari ingatan. Ambil dari `cargo add` atau `Cargo.lock`.

## Konvensi (bukan dari PRD, pemilik proyek boleh mengubah)

- Kode non-tes tidak memakai `unwrap()` atau `expect()` tanpa komentar alasan. Gunakan `thiserror` di crate pustaka dan `anyhow` di binary.
- Fungsi scoring ditulis sebagai fungsi murni agar mudah diuji unit.
- Setiap migrasi punya nama yang berurutan dan tidak pernah diedit setelah digabung.

## Sebelum selesai

`cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`, dan `cargo deny check` bila dependensi berubah. Tempel hasilnya.
