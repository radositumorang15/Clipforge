# AI Director v2 — Phase 2 Execution Plan (Phase 2A & Phase 2B)

**Acuan:** [PRD_Clipper_AI_Director_v1.2_Focused_Additive_Optimization.md](file:///d:/flutter_project/Clipforge/docs/performance/PRD_Clipper_AI_Director_v1.2_Focused_Additive_Optimization.md) & [AI_DIRECTOR_V2_PHASE1_VERIFICATION.md](file:///d:/flutter_project/Clipforge/docs/performance/AI_DIRECTOR_V2_PHASE1_VERIFICATION.md)  
**Status:** **Menunggu Persetujuan Eksplisit Owner — Implementasi Kode Produksi BELUM DIIZINKAN.**

---

## 1. Aturan Perlindungan Wajib (Mandatory Protection Rules)

1. **V1 tetap utuh:** Jangan mengganti, menghapus, atau memodifikasi metode seleksi produksi V1 (`build_event_peak_windows`, `select_diverse_shortlist`, `select_incremental_clips`, jalur default `process_transcribe_and_analyze` & `process_incremental_analyze`).
2. **Feature Flag Default OFF:** Tambahkan `ai_director_v2: bool` (`CLIPFORGE_FLAG_AI_DIRECTOR_V2`, default **`false`**) pada [crates/core/src/feature_flags.rs](file:///d:/flutter_project/Clipforge/crates/core/src/feature_flags.rs).
3. **Fallback Otomatis:** Jika flag `false` atau modul V2 gagal, sistem wajib jatuh kembali secara aman ke jalur V1.
4. **Tanpa Migrasi DB / Perubahan Sidecar / Visual Model:** Tidak ada migrasi skema database, tidak ada perubahan `sidecar/main.py`, dan model visual (`CLIP` / `MobileViCLIP-Tiny`) tetap ditunda ke Phase 3.

---

## 2. PHASE 2A: Event-Based Audio Selector (Tahap Implementasi Pertama)

### Tujuan & Cakupan Modul Terisolasi
Menambahkan modul aditif baru (mis. `crates/scoring/src/event_selector.rs` dan adaptor `crates/pipeline/src/director_v2.rs`) yang **hanya dipanggil saat `CLIPFORGE_FLAG_AI_DIRECTOR_V2=true`**, mengimplementasikan 5 komponen:
1. **Event Candidate Identification:** Pindai puncak lokal RMS tanpa `min_gap` tetap berbasis durasi output (`25s`).
2. **Event-Core Determination:** Ekspansi batas inti kejadian `[core_s, core_e]` di sekitar puncak (serta dokumentasikan batasan RMS tunggal untuk adegan tenang).
3. **Event-Level Deduplication:** Deduplikasi berbasis inti kejadian (`core_overlap <= 0.35`, jarak puncak inti `>= 6.0s`) agar satu kejadian tidak menghasilkan beberapa kandidat duplikat.
4. **Adaptive Boundary Extension & Output Clip Construction:** Bangun jendela output `[core_s - pre_ctx, core_e + post_ctx]` lalu perluas ke `min_duration` preset (`30s`/`60s`/`90s`).
5. **Strict Output Overlap Guard:** Berdasarkan hasil verifikasi Phase 1 (di mana `IoU <= 0.45` membiarkan 61,8% footage berulang pada 20 pasangan), Phase 2A menerapkan guard output **berbasis rasio footage (`inter_len / min_dur <= 0.35`) atau pemangkasan konteks non-inti** sehingga dua kejadian berbeda tetap terpisah tanpa duplikasi footage >30–35%.

### Test Cases Wajib Phase 2A
- **Unit tests (`crates/scoring`):**
  - Pengujian `CLIPFORGE_FLAG_AI_DIRECTOR_V2=false` menghasilkan keluaran identik V1.
  - Pengujian event berjarak 15–20 detik (`ev_hug`-like) tetap menghasilkan dua inti kejadian terpisah saat `core_ov <= 0.35`.
  - Pengujian dua spike dalam satu kejadian (`< 6s` / `core_ov > 0.35`) terdeduplikasi menjadi 1 kandidat.
  - Pengujian preset `30s`, `60s`, `90s` tidak pernah memotong inti kejadian dan menjaga `repeated_footage_ratio` rendah.
- **Regression tests:**
  - `cargo test --workspace` seluruhnya lulus tanpa regresi pada tes V1.

---

## 3. PHASE 2B: Multi-Source Candidate Union (Hanya Setelah Phase 2A Lulus)

### Tujuan & Cakupan
Menyelesaikan keterbatasan yang terbukti pada Phase 1 (di mana event tenang seperti `ev3` gym dan `ev4` humor wardrobe kalah oleh puncak RMS pada seleksi top-50) melalui modul aditif baru (mis. `crates/scoring/src/candidate_union.rs`):
1. **Audio Candidates:** Dari selector Phase 2A.
2. **Transcript/Context Candidates:** Sumber kandidat independen berbasis segmen transkrip, kepadatan bicara, dan kata kunci / `custom_prompt` (tanpa bergantung pada puncak RMS).
3. **Normalized Provenance & Source-Aware Shortlist:** Setiap kandidat membawa `source_kind` (`audio`, `transcript`), `event_core`, dan skor ternormalisasi per sumber.
4. **Profile-Aware Candidate Quotas:** Jamin kuota minimum kandidat transkrip masuk ke shortlist pra-LLM agar momen dialog/humor bersuara lembut tidak tergeser 100% oleh puncak aksi.
5. **Rejection Reason Tracking:** Catat alasan penolakan terstruktur (`same_event_core`, `output_overlap_guard`, `quota_full`, `below_threshold`) untuk diagnosa.

### Test Cases Wajib Phase 2B
- **Unit & Integration tests:**
  - Kandidat transkrip bersuara rendah (`spike = 0.0`) tetap masuk shortlist via kuota sumber.
  - Penggabungan (union) audio + transkrip pada event yang sama terdeduplikasi di level `event_core` sambil mempertahankan provenance gabungan.
  - Validasi lintas kategori (Gaming, Podcast, Comedy) dengan fixture uji masing-masing.

---

## 4. Risiko & Strategi Rollback

- **Risiko Utama:**
  1. Penambahan kandidat masuk LLM (`62 -> 90`) meningkatkan waktu pemrosesan Ollama (~+50% pada RTX 3060; perlu pengukuran nyata di GTX 1650 Ti saat Phase 5).
  2. Deteksi inti kejadian berbasis RMS tetap belum dapat menemukan event sunyi murni tanpa suara/transkrip (ditangani bertahap di Phase 2B via transkrip, lalu Phase 3 via model visual bila diperlukan).
- **Strategi Rollback:**
  - Set `CLIPFORGE_FLAG_AI_DIRECTOR_V2=false` (atau hapus variabel environment) -> daemon langsung kembali 100% ke jalur V1 tanpa migrasi DB atau perubahan file klip yang sudah ada.

---

**STOP — Menunggu persetujuan eksplisit Anda atas Verifikasi Phase 1 dan Rencana Eksekusi Phase 2A/2B sebelum menulis kode produksi apa pun.**
