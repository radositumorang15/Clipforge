# AI Director v2 — Phase 2A Implementation Report (Isolated Module Only)

**Acuan:** [PRD_Clipper_AI_Director_v1.2_Focused_Additive_Optimization.md](file:///d:/flutter_project/Clipforge/docs/performance/PRD_Clipper_AI_Director_v1.2_Focused_Additive_Optimization.md) & [AI_DIRECTOR_V2_PHASE2_IMPLEMENTATION_PLAN.md](file:///d:/flutter_project/Clipforge/docs/performance/AI_DIRECTOR_V2_PHASE2_IMPLEMENTATION_PLAN.md)  
**Tanggal:** 2026-11-26  
**Status Fase:** **Modul Terisolasi & Tes Selesai — ZERO perubahan pada `lib.rs`, `orchestrator.rs`, metode V1, database, maupun feature flag (`V2` tetap OFF, Phase 2B belum dimulai).**

---

## 1. Baseline Test Results (Sebelum Coding)

- **Git Commit:** `74277519aebeab69d7eb54d2239c0c99dc9020ab`
- **Status Working Tree Sebelum Phase 2A:** Tidak ada file Phase 2A; perubahan sebelumnya hanya hardening UI & dokumen Phase 0/1.
- **`cargo test --workspace` Baseline:** **211 passed, 0 failed** di seluruh 11 crate workspace (0 pre-existing failures).

---

## 2. New Module Architecture (Isolated)

Untuk mematuhi aturan isolasi tanpa menyentuh `crates/scoring/src/lib.rs`, modul baru ditempatkan di:
- **Modul Baru:** [crates/scoring/src/event_selector.rs](file:///d:/flutter_project/Clipforge/crates/scoring/src/event_selector.rs)
- **Suite Test Terisolasi:** [crates/scoring/tests/event_selector_phase2a_test.rs](file:///d:/flutter_project/Clipforge/crates/scoring/tests/event_selector_phase2a_test.rs) (mengimpor via `#[path = "../src/event_selector.rs"] mod event_selector;`, sehingga kode produksi eksisting tidak tersentuh sama sekali).

### Struktur & Fungsi Utama
1. **`EventSelectorConfig::for_preset(min_duration_s, max_duration_s)`**: Menyetel parameter dengan guard ketat `max_output_overlap_ratio = 0.30` dan `quality_threshold = 0.32` (lantai kualitas keras; target clip count hanya menjadi batas atas/ceiling).
2. **`overlap_ratio(start_a, end_a, start_b, end_b)`**: Menghitung tepat `intersection_length / min(duration_a, duration_b)` (bukan IoU).
3. **`identify_audio_event_cores`**: Mendeteksi puncak lokal RMS (`spike > 0.12`), memperluas inti kontinu `[core_start_s, core_end_s]` (`rms >= local_avg + 0.08 * max_rms`, maks ±15s), serta mendeduplikasi berdasarkan inti kejadian (`core_overlap > 0.35` atau kedekatan `< 6.0s`) dengan mencatat `RejectionReason::SameEventCore`.
4. **`construct_output_window`**: Membungkus `[core_start_s - 12s, core_end_s + 12s]`, memperluas secara proporsional ke `min_duration_s` (`30s` / `90s`) dalam batas `[0, duration_s]` tanpa pernah memotong `EventCore`.
5. **`try_trim_non_core_overlap` & Neighbor Context Rebalancing**: Ketika dua kejadian berbeda (`core_overlap <= 0.35`) memiliki output window bertumpang tindih `> 0.30`, algoritma mencoba menggeser/memangkas konteks non-inti kandidat (dan bila perlu menyeimbangkan konteks non-inti tetangga hingga `overlap_ratio <= 0.30` tanpa menyentuh `EventCore` maupun turun di bawah `min_duration_s`). Jika secara geometris tidak memungkinkan, kandidat ditolak dengan `RejectionReason::OutputOverlapGuard`.
6. **`select_event_clips`**: Menjalankan pipeline Phase 2A lengkap, memberi skor berdasarkan `audio_energy` + `energy_spike = core.peak_spike.max(window_es)` (agar event tajam seperti pelukan 7 detik tidak tercuci oleh rata-rata jendela konteks), menjaga `score >= 0.32`, serta menghitung `SelectionMetrics`.

### Pseudocode Ringkas
```text
1. peaks = local_maxima(rms) where spike > 0.12, sorted desc by spike
2. cores = deduplicate_by_core(peaks, core_overlap <= 0.35, proximity >= 6s)
3. for core in cores: win = construct_output_window(core, min_dur, max_dur, [0, dur])
4. score = percentile_composite(audio_energy, max(core.peak_spike, window_es)) + climax_boost
5. for cand in ranked(cores, desc by score):
     if cand.score < 0.32 -> reject(BelowQualityThreshold)
     if selected.len() >= ceiling -> reject(TargetCeilingReached)
     if core_overlap(cand, selected) > 0.35 -> reject(SameEventCore)
     if try_trim_non_core_overlap(cand) succeeds -> keep(selected)
     else if rebalance_neighbor_non_core(cand, selected) succeeds -> keep(selected)
     else -> reject(OutputOverlapGuard)
```

---

## 3. Test & Verification Results (Setelah Edit Terakhir)

Detail lengkap validasi pra-integrasi (termasuk uji properti `1,200` skenario, studi ablasi `8` kejadian, dan diagnostik E2E `V2 -> V1`) tersedia pada [AI_DIRECTOR_V2_PHASE2A_PREINTEGRATION_VALIDATION.md](file:///d:/flutter_project/Clipforge/docs/performance/AI_DIRECTOR_V2_PHASE2A_PREINTEGRATION_VALIDATION.md).

- **`cargo test -p clipforge-scoring --test event_selector_phase2a_test -- --nocapture`:** **8 passed, 0 failed**:
  1. `phase2a_v1_baseline_remains_unchanged_and_unaffected_by_new_module`: **PASS**
  2. `phase2a_strict_030_overlap_guard_and_five_distinct_overlapping_cases`: **PASS** (menguji 5 kasus overlap kejadian berbeda + adaptive trimming + rejection geometris + batas video).
  3. `phase2a_quality_floor_duplicate_rejection_and_insufficient_candidates`: **PASS** (menguji duplicate `SameEventCore`, target ceiling tidak menurunkan `quality_threshold >= 0.32`, audio datar `0` klip, sumber lebih pendek dari `min_duration`).
  4. `phase2a_preset_15_30_rejects_oversized_core_without_truncating`: **PASS** (memverifikasi `EventCore > max_duration_s` ditolak dengan `RejectionReason::EventCoreExceedsMaxDuration` tanpa memotong inti maupun mengubah preset).
  5. `phase2a_red_hulk_hug_30_60_and_90_180_and_v1_gta_baseline`: **PASS** (memverifikasi V1 tetap menghasilkan tepat **`31` klip**, sedangkan Phase 2A memulihkan pelukan Red Hulk **`4530.4–4537.4s`** pada **kedua preset**).
  6. `phase2a_property_based_1200_scenarios_preserve_all_invariants`: **PASS** (`1,200` skenario, `10,571` klip terpilih, `975` skenario rebalanced — `0` pelanggaran invarian).
  7. `phase2a_eight_event_ablation_30_60_and_90_180`: **PASS** (ablasi `Rebal` & `SpikeOvr` pada `30-60s` dan `90-180s`).
  8. `phase2a_end_to_end_with_v1_shortlist_mock_llm_and_v1_incremental`: **PASS** (`v2_windows=56 -> v1_shortlist=56 -> v1_final=29`, `text_hook_kept=true`).
- **`cargo test --workspace`:** **219 passed, 0 failed** (211 baseline + 8 test Phase 2A).

### Hasil Red Hulk & Metrik Overlap (Sumber GTA 81 Menit `4887s`, `499` Puncak Awal, `160` Cores)

| Preset | Selected | Pairs `> 30%` Overlap | Max Pairwise Overlap (`inter/min_dur`) | Unique Coverage | Red Hulk Hug `[4530.4, 4537.4]` |
|---|---|---|---|---|---|
| **V1 Baseline (`90-180s`)** | **31** | `0` | `0.0000` | `2790.0s` (`57.1%`) | **`MISSED`** |
| **Phase 2A (`30-60s`)** | **50** | **`0`** | **`0.3000`** | `1372.4s` (`28.1%`) | **`RECOVERED`** (`ev_4532`, `win=[4517.75, 4547.75]`, trimmed=`true`) |
| **Phase 2A (`90-180s`)** | **50** | **`0`** | **`0.3000`** | `3807.2s` (`77.9%`) | **`RECOVERED`** (`ev_4548`, `win=[4486.20, 4576.20]`, trimmed=`true`) |

**Bagaimana Red Hulk Diidentifikasi & Dibangun Batasnya:**
- Pada preset **`30-60s`**: Puncak audio tepat di tengah pelukan **`ev_4532`** (`core=[4532.0, 4533.0]`, `peak_spike=0.4095`, `score=0.692`) awalnya tergeser oleh tetangga `ev_4548` (`[4533.2, 4563.2]`) dan `ev_4496`. Penyeimbangan konteks non-inti tetangga menggeser batas non-inti tanpa menyentuh `EventCore`, sehingga `ev_4532` ditempatkan pada **`[4517.75, 4547.75]`** yang mencakup penuh `4530.4–4537.4s`.
- Pada preset **`90-180s`**: `ev_4548` (`[4486.20, 4576.20]`) dipertahankan dengan guard overlap ketat `<= 0.3000`, mencakup utuh `4530.4–4537.4s`.

---

## 4. Hardware Benchmark & Identification

- **Target Hardware Utama (`Intel i5-10300H, NVIDIA GTX 1650 Ti 4 GB VRAM, 16 GB RAM`):** **`BLOCKED`** — mesin target fisik tidak tersedia pada sesi ini. Hasil di bawah **tidak boleh** diklaim sebagai performa GTX 1650 Ti.
- **Perangkat Uji Sekunder Aktual (Pembanding Saja):** `NVIDIA GeForce RTX 3060 12 GB`, `64 GB RAM`, `24 CPU threads`:
  - **Phase 2A `30-60s` (`499` puncak -> `160` cores -> `50` klip):** **`1.0065 ms`** (CPU-only, `0 MB` VRAM, `0` panggilan LLM pada modul selector murni).
  - **Phase 2A `90-180s` (`499` puncak -> `160` cores -> `50` klip):** **`1.8517 ms`** (CPU-only, `0 MB` VRAM).

---

## 5. Known Limitations

1. **Audio-Only Scope (Phase 2A):** Modul ini masih berbasis energi audio RMS; adegan sunyi murni (seperti `ev3` gym atau `ev4` humor wardrobe yang kalah oleh puncak aksi) baru akan ditangani oleh sumber kandidat transkrip/konteks independen pada **Phase 2B** (dan visual pada **Phase 3**).
2. **Validasi Lintas Kategori:** Pengukuran baru menggunakan sumber GTA 81 menit; kategori Podcast dan Comedy belum diuji.

---

## 6. Proposed Production Integration Diff (BELUM DITERAPKAN — Menunggu Persetujuan)

Titik integrasi minimal yang diusulkan untuk review Anda sebelum mengubah file produksi apa pun:

### A. [crates/core/src/feature_flags.rs](file:///d:/flutter_project/Clipforge/crates/core/src/feature_flags.rs)
- **Baris:** `struct FeatureFlags` (L7–26) & `FeatureFlags::from_lookup` (L47–55).
- **Perubahan:** Tambah field `pub ai_director_v2: bool` (default **`false`**), dibaca dari `CLIPFORGE_FLAG_AI_DIRECTOR_V2` (`parse_bool_env(..., false)`).
- **Alasan:** Memastikan jalur V2 mati total secara default dan dapat di-rollback instan lewat env var.

### B. [crates/scoring/src/lib.rs](file:///d:/flutter_project/Clipforge/crates/scoring/src/lib.rs)
- **Baris:** Bagian atas deklarasi modul (L1–12).
- **Perubahan:** Tambah `pub mod event_selector;`.
- **Alasan:** Mengekspos modul Phase 2A ke `clipforge-pipeline` tanpa mengubah fungsi V1 (`build_windows`, `select_diverse_shortlist`, `select_incremental_clips`).

### C. [crates/pipeline/src/lib.rs](file:///d:/flutter_project/Clipforge/crates/pipeline/src/lib.rs)
- **Titik Integrasi Tunggal (Minimal):** `process_incremental_analyze` tepat pada baris `1706` (`let ranges = build_windows(&niche_profile, &facts);`).
- **Ruang Lingkup Ketat:** Hanya mengganti tahap generasi jendela (`build_event_peak_windows`) untuk **`Niche::Gaming`** saja ketika `CLIPFORGE_FLAG_AI_DIRECTOR_V2=true`. `Podcast`, `Comedy`, dan niche lain tetap di V1. `select_diverse_shortlist`, evaluasi LLM, dan `select_incremental_clips` V1 **tetap utuh tanpa diubah**.
- **Perubahan yang Diusulkan (Konseptual, Ber-Flag):**
  ```rust
  let ranges = if clipforge_core::feature_flags().ai_director_v2
      && brief.niche == clipforge_core::models::Niche::Gaming
  {
      let cfg = clipforge_scoring::event_selector::EventSelectorConfig::for_preset(
          min_dur_s,
          max_dur_s,
      );
      let sel = clipforge_scoring::event_selector::select_event_clips(
          &facts.audio_rms_1hz,
          facts.duration_s,
          needed_count.max(50),
          &cfg,
      );
      if sel.selected.is_empty() {
          build_windows(&niche_profile, &facts) // V1 fallback otomatis
      } else {
          // Konversi EventClip -> Vec<(f64, f64)> dan catat provenance V2 di log/metadata in-memory
          sel.selected.iter().map(|c| (c.start_s, c.end_s)).collect()
      }
  } else {
      build_windows(&niche_profile, &facts)
  };
  ```
- **V2 Provenance Tanpa Migrasi DB:** `core_start_s`, `core_end_s`, `peak_s`, dan `rejection_summary` dicatat di log terstruktur / telemetry in-memory tanpa menyentuh skema SQLite.
- **Perilaku V1 Fallback & Rollback:** Jika `CLIPFORGE_FLAG_AI_DIRECTOR_V2=false` (default), cabang V2 tidak pernah dijalankan (`31` klip identik pada GTA 81m). Jika cabang V2 mengembalikan kosong/error, pipeline jatuh kembali ke `build_windows(&niche_profile, &facts)`. Rollback instan cukup dengan menyetel/menghapus `CLIPFORGE_FLAG_AI_DIRECTOR_V2=false`.

---

**STOP — Menunggu persetujuan eksplisit Anda atas laporan Phase 2A dan Proposed Integration Diff di atas sebelum menyentuh file produksi apa pun.**
