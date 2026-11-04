# ClipForge Gemini Motion Engine & AI Creative Director (v3.0)

Dokumentasi arsitektur dan panduan pengembang untuk integrasi **Google Gemini 3+ Developer API** sebagai Creative Director pada ClipForge, dengan jaring pengaman berjenjang ke Ollama lokal (Qwen) dan mesin deterministik Rule-Based.

---

## 1. Arsitektur Dual-Tier Berbasis Peran

Sistem tidak pernah mengikat kode program ke ID model tertentu secara langsung (*hardcoded*). Pemanggilan API sutradara sepenuhnya diabstraksikan melalui **peran logis** (*Roles*):

| Peran | Tujuan Utama | Model Default | Thinking Level | Target Latensi (p50) |
|---|---|---|---|---|
| `director_primary` | Generate Semantic Motion Plan v2 & Suggest Concepts | `gemini-3.8-flash` | `medium` | ≤ 6–8 detik |
| `director_fast` | Revisi interaktif per beat & Generate Hook Headline | `gemini-3.5-flash-lite` | `low` | ≤ 2–3 detik |
| `director_premium` | Model reasoning mendalam (opsional, berbayar) | `gemini-4-argon` | `high` | Sesuai beban |

### Rantai Fallback Otomatis
```
[User Request]
       │
       ▼
[DirectorRouter]
       │
  (1) Cloud Gemini Primary (mis. 3.8 Flash) ───[429/503/Timeout/No Key]───┐
       │ (Berhasil)                                                       ▼
       ▼                                                     (2) Cloud Gemini Fallback (3.6 Flash)
 [Validasi Schema]                                                        │ (Gagal)
       │                                                                  ▼
       │                                                     (3) Cloud Lite / Gemma 4
       │                                                                  │ (Gagal)
       │                                                                  ▼
       │                                                     (4) Local Ollama (Qwen 2.5)
       │                                                                  │ (Offline/Gagal)
       │                                                                  ▼
       └───────────────────────────────────────────────────── (5) Deterministic Rule-Based
```

Aplikasi **100% berfungsi offline** bahkan tanpa internet, tanpa API key, atau tanpa server Ollama berkat `RuleBasedDirector`.

---

## 2. Keamanan Kredensial & Privasi Data

1. **Penyimpanan Kredensial**:
   - API key disimpan di **Windows Credential Manager / OS Keyring** menggunakan crate `keyring` (Service: `clipforge`, User: `gemini_api_key`) atau dibaca dari environment variable `GEMINI_API_KEY`.
   - API key **dilarang keras** disimpan di database SQLite, commit Git, log terminal, atau dikirim kembali ke UI (UI hanya menampilkan 4 digit terakhir, mis. `...6A`).
2. **Paket Akun & Persetujuan Privasi**:
   - **Paket Gratis (Free Tier)**: Sesuai ketentuan Google API, data prompt/respons di paket gratis dapat digunakan Google untuk peningkatan model. ClipForge mewajibkan pengguna memberikan persetujuan eksplisit melalui dialog privasi sebelum Cloud AI dapat diaktifkan.
   - **Minimisasi Data & Redaksi PII**: Hanya teks transkrip kata ucapan dan brief klip yang dikirim ke API. File video mentah, audio WAV, dan path lokal **tidak pernah** dikirim ke cloud. Fitur redaksi PII menyamarkan nomor telepon, rekening, dan email sebelum transmisi.

---

## 3. Komponen Utama (`crates/motion/`)

- `src/director/registry.rs`: Membaca `config/models.toml` dan `models.user.toml`, menyelesaikan peran ke daftar kandidat, dan memeriksa status kuota/harga.
- `src/director/gemini/client.rs`: Klien HTTP dengan autentikasi header `x-goog-api-key` (tidak pernah di query parameter URL).
- `src/director/gemini/adapter.rs`: Adapter parameter API. Menjamin model Gemini 3+ tidak pernah dikirimi parameter lama yang terlarang (`temperature`, `top_p`, `top_k`, `candidateCount`, `thinkingBudget`).
- `src/director/gemini/limiter.rs`: Token bucket RPM, penghitung RPD harian, dan 3-strike circuit breaker (cooldown 60 detik).
- `src/director/gemini/director.rs`: Sutradara kreatif cloud implementasi trait `CreativeDirector`.
- `src/director/ollama.rs`: Fallback sutradara lokal Ollama (Qwen).
- `src/director/rule_based.rs`: Sutradara deterministik instan tanpa LLM.
- `src/spec.rs`: Kontrak data `SemanticMotionPlan` v2 dan generator JSON Schema Gemini.
- `src/validator.rs`: Sanitasi safe zone 1080×1920 (margin 60px/180px), limit maksimal 12 beat, limit 20 primitif per beat, dan jeda widget 5 detik.
- `src/director/prompts.rs` & `manifest.rs`: Pemuat template prompt berversi dengan pertahanan *prompt injection* dan katalog aset Rive/Skia.
- `src/director/usage.rs`: Telemetri token, deteksi batas promo tarif (sebelum/sesudah 31 Des 2026), dan peringatan deprecation.

---

## 4. CLI Tool: `clipforge-models`

Binary pembantu untuk audit dan evaluasi kualitas:

```bash
# Menampilkan semua model dan peran terdaftar
cargo run --bin clipforge-models -- list

# Melakukan audit keselarasan konfigurasi dengan API Google
cargo run --bin clipforge-models -- audit

# Menjalankan evaluasi kualitas terhadap 10 transkrip emas (PRD §13.3)
cargo run --bin clipforge-models -- eval
```
