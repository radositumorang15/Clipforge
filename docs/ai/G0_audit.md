# Laporan Audit & Scaffolding Repositori (Task G0)

**Tanggal:** 4 November 2026  
**Dokumen Referensi:** `docs/PRD_ClipForge_Gemini_Integration_v3.md` (v3.0)  
**Status:** Selesai (Task G0)

---

## 1. Ringkasan Eksekutif

Task G0 merupakan langkah audit awal dan *scaffolding* fondasi untuk mengintegrasikan **Dual-Tier AI Director** (Gemini Cloud + Fallback Qwen/Ollama Lokal + Rule-Based) ke dalam arsitektur ClipForge tanpa mengubah perilaku sistem yang sudah ada.

Seluruh kriteria penerimaan (*Acceptance Criteria*) untuk G0 telah dipenuhi:
1. Struktur crate `crates/motion` telah berhasil di-scaffold dan terdaftar di workspace `Cargo.toml`.
2. File konfigurasi model terpusat `config/models.toml` telah dibuat sesuai spesifikasi §5 PRD v3.0 (tanpa hardcoding nama model di dalam kode Rust/Dart).
3. Seluruh dependensi yang disyaratkan (`reqwest`, `serde`, `serde_json`, `tokio`, `async-trait`, `thiserror`, `schemars`, `sha2`, `keyring`, `wiremock`, `insta`, `toml`) berhasil dikompilasi dengan bersih.
4. Repo build lulus 100% tanpa error (`cargo check --workspace` & `cargo check -p clipforge-motion`).

---

## 2. Hasil Audit Kondisi Awal Codebase

### 2.1 Crate & Modul Motion
- Sebelum Task G0, direktori `crates/motion` belum ada di workspace.
- File-file spesifikasi motion v2.1 (`director.rs`, `spec.rs`, `validator.rs`, `manifest.rs`) merupakan target implementasi bertahap yang akan dibangun di dalam `crates/motion`.

### 2.2 Integrasi LLM & Ollama yang Ada Saat Ini
- **Crate LLM (`crates/llm`)**:
  - Menyediakan trait `Llm` dengan metode:
    - `evaluate_hook`: Evaluasi skor teks hook video.
    - `evaluate_window_text`: Evaluasi jendela ucapan terhadap brief context.
    - `generate_metadata`: Membuat judul, deskripsi, hashtag, dan hook headline.
    - `unload_model`: Melepas bobot model dari VRAM.
  - Implementasi aktif: `OllamaLlm` (default `qwen2.5:1.5b` pada port 11434).
- **Titik Panggilan Backend (`crates/api/src/lib.rs`)**:
  - `POST /api/v1/clips/{id}/generate-text` (fungsi `generate_clip_text`): Mengambil kata ucapan dari tabel database `transcript_words`, lalu memanggil `OllamaLlm::generate_metadata`.
- **Titik Panggilan Frontend Flutter (`app/lib`)**:
  - `app/lib/core/providers/clipforge_providers.dart`: Fungsi `generateClipText(WidgetRef ref, String clipId)` memanggil endpoint `POST /clips/{id}/generate-text`.
  - Dipanggil pada:
    - `app/lib/features/editor/screens/editor_screen.dart` (`_generateTextFromSpokenWords`)
    - `app/lib/features/review/screens/review_screen.dart` (`_handleGenerateText`)
  - Jalur ini akan dialihkan ke router baru (`POST /clips/{id}/text/generate`) pada Task G7 dan G8 secara mulus dengan fallback tier.

---

## 3. Komponen yang Telah Dibuat pada Task G0

### 3.1 `config/models.toml`
Dibuat sesuai spesifikasi §5 PRD v3.0 sebagai **satu-satunya sumber kebenaran nama model**.
- **Peran yang didefinisikan:**
  - `roles.director_primary`: `["gemini-3.8-flash", "gemini-3.6-flash", "gemini-3.5-flash-lite", "gemma-4", "local:qwen", "rule_based"]`
  - `roles.director_fast`: `["gemini-3.5-flash-lite", "gemini-3.1-flash-lite", "local:qwen", "rule_based"]`
  - `roles.director_premium`: `["gemini-4-argon", "gemini-3.8-flash"]` (nonaktif secara default, `requires_paid = true`)
- **Metadata model:** Menetapkan `family`, batasan kuota konservatif RPM/RPD, harga promo, status masa berlaku, dan larangan parameter sampling (`sampling_params_allowed = false` untuk Gemini 3+).

### 3.2 Crate `clipforge-motion` (`crates/motion/`)
- `crates/motion/Cargo.toml`: Berisi dependensi produksi dan dev-dependencies untuk mock testing (`wiremock`, `insta`).
- `crates/motion/src/lib.rs`: Titik masuk library.
- `crates/motion/src/director/mod.rs`: Fondasi trait `CreativeDirector`:
  ```rust
  #[async_trait]
  pub trait CreativeDirector: Send + Sync {
      async fn suggest_concepts(&self, transcript: &str) -> Result<Vec<CreativeConceptPitch>, CoreError>;
      async fn generate_motion_plan(&self, transcript: &str, concept_id: Option<&str>) -> Result<SemanticMotionPlan, CoreError>;
      async fn revise_beat(&self, beat_id: &str, instruction: &str) -> Result<serde_json::Value, CoreError>;
      async fn generate_hook_text(&self, transcript: &str) -> Result<HookTextResult, CoreError>;
  }
  ```

### 3.3 Workspace `Cargo.toml`
Mendaftarkan `"crates/motion"` ke dalam `members` dan dependensi `clipforge-motion = { path = "crates/motion" }`.

---

## 4. Keamanan Kredensial & API Key

Sesuai aturan kerja §0.1 dan §10 PRD v3.0:
- API key yang diberikan oleh pengguna **TIDAK** dimasukkan ke dalam kode sumber, commit git, file konfigurasi publik, database, atau log.
- Repositori telah mengabaikan file `.env` melalui `.gitignore`. Kunci API disiapkan untuk dibaca via variabel lingkungan `GEMINI_API_KEY` dan penyimpanan aman OS (Windows Credential Manager via crate `keyring`) pada Task G7.

---

## 5. Rencana Langkah Berikutnya (Task G1)

Melanjutkan ke **Task G1 — Model Registry & Konfigurasi**:
- File: `crates/motion/src/director/registry.rs`, `crates/motion/src/director/capabilities.rs`
- Parser TOML + deep-merge override pengguna (`models.user.toml`).
- Struct `ModelDef`, `RoleDef`, `Capabilities`.
- Resolusi peran `resolve(role) -> Vec<Candidate>`.
- Probe kemampuan API (`models.list` / `models.get`) dengan HTTP mock injection.
- Pengujian otomatis registry dan validasi bahwa tidak ada nama model hardcoded di luar `config/` dan `tests/`.

