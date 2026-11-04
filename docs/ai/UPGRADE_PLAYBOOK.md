# ClipForge AI Director — Upgrade & Maintenance Playbook (v3.0)

Panduan operasional dan standar prosedur untuk memperbarui, mengganti, dan mengevaluasi model kecerdasan buatan (Gemini Cloud API, Ollama lokal, maupun Rule-Based engine) pada ClipForge.

---

## 1. Prinsip Utama Arsitektur

Sebelum melakukan perubahan konfigurasi model:
1. **Model Abstraction via Logical Roles**: Kode sumber Rust (`crates/motion/src/`) dan Flutter (`app/lib/`) **tidak boleh** memuat nama/ID model secara langsung (*hardcoded*). Kode program hanya memanggil peran logis:
   - `Role::DirectorPrimary` (`director_primary`)
   - `Role::DirectorFast` (`director_fast`)
   - `Role::DirectorPremium` (`director_premium`)
2. **Konfigurasi Deklaratif**: Seluruh pemetaan ID model, endpoint, kuota (RPM/RPD), dan harga didefinisikan dalam `config/models.toml` atau file override lokal pengguna `config/models.user.toml`.
3. **Keamanan Kredensial (Strict)**: Kunci API Gemini disimpan di OS Keyring (Windows Credential Manager / macOS Keychain / Secret Service Linux) atau environment variable `GEMINI_API_KEY`. **Dilarang keras** memasukkan API key ke dalam Git, file konfigurasi publik, database SQLite, atau log aplikasi.
4. **Offline Resilience**: ClipForge harus selalu 100% berfungsi meskipun perangkat dalam keadaan offline tanpa koneksi internet atau tanpa API key. `RuleBasedDirector` dan `OllamaDirector` berfungsi sebagai jaring pengaman terakhir (*fail-safe*).

---

## 2. Prosedur Menambah / Mengganti Model AI

Ketika Google AI Studio merilis model baru (misalnya generasi model baru untuk tugas primary atau fast):

### Langkah 1: Daftarkan Model Baru di Konfigurasi
Buka `config/models.toml` (atau buat `config/models.user.toml` tanpa perlu recompiling biner) dan tambahkan blok model:

```toml
[models."<model-id-baru>"]
provider = "gemini"
family = "gemini-3"             # atau adapter baru jika format parameter berbeda
context_window = 1048576
max_output_tokens = 65536
free_tier_rpm = 15
free_tier_rpd = 1500
paid_rpm = 1000
sampling_params_allowed = false # false untuk Gemini 3+ (menolak temperature/topP)
supported_thinking = ["low", "medium", "high"]
default_thinking = "medium"
status = "active"
price_input_1m = 0.75
price_output_1m = 3.75
```

### Langkah 2: Jalankan Audit Model
Verifikasi apakah ID model valid dan didukung oleh Google Developer API:

```bash
cargo run --bin clipforge-models -- audit
```
CLI akan memanggil Google API `models.list` (atau mock saat testing) dan memeriksa:
- Apakah ID model terdaftar di Google API?
- Apakah ada peringatan masa berakhir harga promo (`price_valid_until`)?
- Apakah ada peringatan deprecation model lama?

Jika audit keluar dengan kode 0 (lulus), lanjutkan ke evaluasi.

### Langkah 3: Jalankan Evaluasi Kualitas Model
Jalankan benchmark otomatis terhadap 10 transkrip emas (*golden evaluation transcripts*):

```bash
cargo run --bin clipforge-models -- eval --model <model-id-baru>
```
Periksa metrik keluaran terhadap standar minimum PRD (§13.3):
- **Skema valid tanpa repair**: ≥ 90%
- **Skema valid setelah repair**: 100%
- **Repairs applied rata-rata**: ≤ 2
- **Validitas kata & aset Rive/Skia**: 100%
- **Latensi p50**:
  - `director_primary`: ≤ 6–8 detik
  - `director_fast`: ≤ 2–3 detik

### Langkah 4: Masukkan ke Rantai Rute (Fallback Chain)
Jika model baru lulus audit dan evaluasi, posisikan model tersebut pada rantai peran di `config/models.toml`:

```toml
[roles.director_primary]
description = "Sutradara utama: motion plan lengkap & konsep kreatif"
chain = [
    "<model-id-baru>",          # Kandidat utama
    "gemini-3.6-flash",          # Fallback cloud cadangan
    "gemini-3.5-flash-lite",     # Fallback cloud ringan
    "local:qwen",                # Fallback lokal Ollama
    "builtin:rule-based"         # Fallback deterministik instan
]
```

### Langkah 5: Catat Perubahan
Dokumentasikan perubahan versi model, tanggal, dan hasil evaluasi di `docs/ai/CHANGELOG.md`.

---

## 3. Menangani Generasi Model Baru (Family Adapter Baru)

Jika Google AI merilis keluarga model baru dengan arsitektur parameter yang berbeda dari Gemini 3 (misalnya Gemini 4 dengan skema request baru):

1. **Buat Adapter Baru**:
   Buka `crates/motion/src/director/gemini/adapter.rs`.
   Tambahkan implementasi adapter baru (mis. `Gemini4FamilyAdapter`) yang mengimplementasikan trait `FamilyAdapter`.
2. **Jangan Mengubah Adapter Lama**:
   Adapter `gemini-3` harus tetap utuh agar model-model eksisting (`3.8-flash`, `3.5-flash-lite`) tidak mengalami regresi.
3. **Daftarkan di Factory**:
   Tambahkan mapping string `family = "gemini-4"` di `adapter_for_family()`.
4. **Jalankan Unit Test**:
   ```bash
   cargo test -p clipforge-motion
   ```

---

## 4. Prosedur Deprecation Model

Ketika Google AI mengumumkan jadwal penghentian (*deprecation*) model:

1. **Deteksi Dini**:
   Perintah `clipforge-models audit` akan menampilkan peringatan 30 hari sebelum masa deprecation berakhir.
2. **Perbarui Status Model**:
   Di `config/models.toml`:
   ```toml
   [models."<model-lama>"]
   status = "deprecated"
   deprecated_at = "2026-11-01"
   switch_to = "<model-baru>"
   auto_switch_at = "2026-12-01"
   ```
3. **Uji Transisi**:
   Pastikan `<model-baru>` sudah terdaftar di `chain` sebelum tanggal `auto_switch_at`.
4. **Deploy Konfigurasi**:
   Untuk instalasi yang sudah berjalan di komputer pengguna, pengguna cukup memperbarui file `config/models.user.toml` tanpa perlu menginstal ulang aplikasi (*zero-downtime config update*).

---

## 5. Peta Jalan Fitur Lanjutan (Future Roadmap)

Fitur berikut telah disiapkan fondasi arsitekturnya dan dapat diintegrasikan di versi mendatang:
- **Cloud Word-Level Audio Transcription**: Evaluasi model audio gratis `gemini-3.5-transcribe` sebagai opsi paralel Whisper.
- **AI Narration / Voiceover**: Pemanfaatan `gemini-3.8-flash-tts` untuk dubbing / hook audio.
- **Multimodal Video Understanding**: Analisis visual cuplikan video untuk deteksi reaksi wajah dan aksi dramatis (hanya diaktifkan dengan persetujuan privasi pengguna khusus).
- **Premium Tier**: Jalur `director_premium` untuk pengguna berbayar dengan reasoning level tinggi (`gemini-4-argon`).
