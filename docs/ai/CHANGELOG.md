# ClipForge AI Director — Changelog

Dokumentasi riwayat pembaruan model, konfigurasi, dan arsitektur AI Creative Director.

---

## [3.0.0] — 2026-11-04

### Added
- **Arsitektur Dual-Tier Berbasis Peran**:
  - Penghapusan hardcoding nama model dari seluruh kode Rust (`crates/motion/src/`) dan Flutter (`app/lib/`).
  - Abstraksi peran logis: `director_primary`, `director_fast`, `director_premium`.
- **Model Registry & Dynamic Configuration**:
  - Konfigurasi terpusat di `config/models.toml` dengan dukungan override `config/models.user.toml`.
  - Integrasi model default Gemini: `gemini-3.8-flash` (primary), `gemini-3.6-flash` (fallback 1), `gemini-3.5-flash-lite` (fast), `gemma-4` (lite).
- **Gemini 3+ Family Adapter**:
  - Autentikasi header aman `x-goog-api-key`.
  - Dukungan `thinkingConfig: { thinkingLevel: ... }`.
  - Pembersihan otomatis parameter usang (`temperature`, `topP`, `topK`, `candidateCount`).
- **Resilience, RateLimiter & Router**:
  - Token bucket RPM dan counter RPD harian.
  - Circuit breaker (3-strike failures → cooldown 60 detik).
  - Exponential backoff dengan jitter untuk status 429 dan 503.
  - Multi-tier fallback chain: Gemini Primary → Cloud Fallback → Lite Cloud → Local Ollama → Rule-Based Engine.
  - In-memory request caching dengan digest SHA-256 dan single-flight request deduplication.
- **Contract & Validation**:
  - `SemanticMotionPlan` v2 dengan field versioning, audit trail, repairs applied, dan usage telemetry.
  - Skema JSON Gemini otomatis di `schemas/semantic_motion_plan.v2.json`.
  - `MotionValidator`: Validasi zona aman 1080×1920 (margin 60px horizontal, 180px vertikal), batas maksimal 12 beat, limit 20 primitif per beat, dan cooldown widget 5 detik.
  - `RepairManager`: Pemulihan format markdown JSON otomatis dan perbaikan skema interaktif.
- **Prompts & Asset Manifest**:
  - Prompt terstruktur (`crates/motion/prompts/director/v3.*.md`) dengan isolasi transkrip di objek JSON untuk mencegah *prompt injection*.
  - Manifest aset animasi Rive dan Skia primitives dengan digest SHA-256.
- **Backend API & OS Keyring Integration**:
  - Penyimpanan API key di OS Keyring (Windows Credential Manager) via crate `keyring`. Fallback ke `GEMINI_API_KEY`.
  - Endpoint RESTful: `/api/v1/ai/status`, `/api/v1/ai/settings`, `/api/v1/ai/gemini/key`, `/api/v1/ai/gemini/test`, `/api/v1/ai/usage`, `/api/v1/clips/{id}/text/generate`, `/api/v1/clips/{id}/motion/plan`.
  - Penegakan persetujuan privasi paket gratis (cloud call ditolak jika belum disetujui).
  - Redaksi PII otomatis (nomor telepon, email, rekening) sebelum dikirim ke cloud.
- **Flutter UI & Review Co-Pilot**:
  - Panel pengaturan `AiDirectorSettingsPanel` dengan toggle intip API key, billing tier selector, dialog persetujuan privasi, sakelar redaksi PII, dan diagram visual rantai fallback.
  - Badge sumber AI di kartu klip: `☁ Gemini`, `☁ Fallback`, `💻 Lokal`, `⚙ Rule-Based`.
  - Penanganan status error ramah pengguna (kuota habis, network timeout, offline mode).
- **CLI Tooling & Golden Evals**:
  - CLI `clipforge-models` (`list`, `audit`, `eval`).
  - 10 berkas evaluasi emas (*golden evaluation transcripts*) di `crates/motion/tests/eval/`.

### Deprecated
- `gemini-2.5-flash` dan `gemini-2.5-pro` (dijadwalkan pengalihan otomatis oleh Google per 1 Desember 2026). Seluruh konfigurasi produksi beralih ke lini Gemini 3+.
