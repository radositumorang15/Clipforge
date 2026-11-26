# AI Director v2 — Phase 1 Verification Report

**Acuan:** [PRD_Clipper_AI_Director_v1.2_Focused_Additive_Optimization.md](file:///d:/flutter_project/Clipforge/docs/performance/PRD_Clipper_AI_Director_v1.2_Focused_Additive_Optimization.md) & [AI_DIRECTOR_V2_PHASE1_DIAGNOSTIC_REPORT.md](file:///d:/flutter_project/Clipforge/docs/performance/AI_DIRECTOR_V2_PHASE1_DIAGNOSTIC_REPORT.md)  
**Tanggal:** 2026-11-26  
**Status:** **Read-Only Verification (ZERO perubahan pada kode produksi Rust, Python Sidecar, DB, konfigurasi, threshold, maupun feature flag).**

---

## A. Duplicate Rate Verification

### Penjelasan Angka `duplicate_rate = 0.02` di Laporan Sebelumnya
Pada `scratch/phase1_full_experiments.py`, `duplicate_rate = 0.02` didefinisikan sebagai:
$$\text{dup}_{\text{sim}} = \frac{|\{i \mid \exists j > i,\ \frac{\text{inter}(W_i, W_j)}{\min(|W_i|, |W_j|)} > 0.60\}|}{N} = \frac{1}{50} = 0.02$$
Angka `0.02` tersebut **bukan** event duplication rate dan **tidak** menghitung overlap footage > 30%.

Selain itu, secara matematis untuk dua klip berdurasi sama $D$:
$$\text{IoU} = \frac{\text{inter}}{2D - \text{inter}} \le 0.45 \implies \frac{\text{inter}}{D} \le \frac{2 \times 0.45}{1 + 0.45} = 0.6207\ (62.07\%)$$
Artinya, guard `IoU <= 0.45` masih mengizinkan hingga **62,07% footage identik** antara dua klip.

### Perbandingan Tiga Metrik Terpisah (`phase1_verify_all.py`)

| Metrik (Sumber 4887s, preset `90-180s`) | Baseline (`25s`, `n=31`) | Variant D (`IoU <= 0.45`, `n=50`) | Variant D (`Strict Ratio <= 0.30`, `n=46`) |
|---|---|---|---|
| **1. Event duplication rate** (`core_ov > 0.35`) | `0 / 31 = 0.0000` | `0 / 50 = 0.0000` | `0 / 46 = 0.0000` |
| **2. Total durasi klip / Unique footage** | `2790.0s` / `2790.0s` (`57.1%`) | `4500.0s` / `3463.0s` (`70.9%`) | `4140.0s` / `3992.3s` (`81.7%`) |
| **3. Repeated footage ratio** (`(sum - unique)/sum`) | `0.00%` | **`23.04%`** (`1037.0s` berulang) | **`3.57%`** (`147.7s` berulang) |
| **4. Jumlah pasangan overlap > 30%** (`inter/min_dur > 0.30`) | `0` | **`20` pasangan** | **`0` pasangan** |
| **5. Klip terlibat overlap > 30%** | `0 / 31` (`0.0%`) | **`32 / 50` (`64.0%`)** | **`0 / 46` (`0.0%`)** |
| **6. Max pairwise overlap** (`ratio` / `IoU`) | `0.0000` / `0.0000` | **`0.6183`** / `0.4475` | **`0.2667`** / `0.1538` |
| **7. Avg pairwise overlap** (semua pasangan / pasangan >0) | `0.0000` / `0.0000` | `0.0097` / `0.3613` (`33` pasangan) | `0.0016` / `0.1492` (`11` pasangan) |

**Pasangan Representatif Overlap > 30% pada Variant D (`IoU <= 0.45`):**
1. `ev_3876 [3834.8–3924.8]` vs `ev_3912 [3869.1–3959.1]` -> `inter = 55.7s`, `ratio = 0.6183` (**61,8%**), `IoU = 0.4475`
2. `ev_3654 [3612.8–3702.8]` vs `ev_3692 [3651.0–3741.0]` -> `inter = 51.8s`, `ratio = 0.5750`, `IoU = 0.4035`
3. `ev_1254 [1212.7–1302.7]` vs `ev_1293 [1251.2–1341.2]` -> `inter = 51.5s`, `ratio = 0.5717`, `IoU = 0.4002`
4. `ev_4677 [4635.0–4725.0]` vs `ev_4715 [4673.6–4763.6]` -> `inter = 51.4s`, `ratio = 0.5706`, `IoU = 0.3991`
5. `ev_3835 [3795.9–3885.9]` vs `ev_3876 [3834.8–3924.8]` -> `inter = 51.1s`, `ratio = 0.5683`, `IoU = 0.3970`

*(Catatan: `Strict Ratio <= 0.30` mencegah seluruh pasangan >30% tersebut, meningkatkan unique coverage dari `70.9%` ke **`81.7%`**, dan hanya mengurangi jumlah klip dari `50` ke `46`.)*

---

## B. Clip Quality Verification (All 50 Variant D Clips)

- **Preset Durasi Eksperimen B, C, D:** `90-180s` (`min_duration = 90.0s`, `max_duration = 180.0s`), ditambah uji `30s` dan `60s` pada Eksperimen C. Seluruh 50 klip Variant D berdurasi aktual `90.0s`.
- **Konfirmasi Ambang Kualitas:** Variant D **tidak menurunkan** quality threshold `0.32` (`R01–R30`: `min=0.603`, `median=0.730`, `max=1.000`; `R31–R50`: `min=0.334`, `median=0.433`, `max=0.599`). Namun karena guard `IoU <= 0.45` terlalu longgar, **14 dari 20 klip pada Rank 31–50 (`70%`)** memiliki `overlap > 30%` dengan klip berperingkat lebih tinggi.

| Rank | ID | Auto Core | Output Window (90s) | Score | Audio | Div | MaxOv | Dup Risk | Keputusan | Deskripsi / Konteks Terdekat |
|---|---|---|---|---|---|---|---|---|---|---|
| R01 | `ev_4591` | 4590.0–4592.0 | 4549.2–4639.2 | 1.000 | 0.342 | 1.00 | 0.00 | LOW | KEEP | Aksi #30 · 4546–4636s (ov=0.97) |
| R02 | `ev_230` | 230.0–231.0 | 188.8–278.8 | 0.993 | 0.305 | 1.00 | 0.00 | LOW | KEEP | Aksi #2 · 185–275s (ov=0.96) |
| R03 | `ev_3363` | 3359.0–3373.0 | 3323.6–3413.6 | 0.972 | 0.301 | 1.00 | 0.00 | LOW | KEEP | Aksi #22 · 3318–3408s (ov=0.94) |
| R04 | `ev_3797` | 3794.0–3799.0 | 3754.6–3844.6 | 0.915 | 0.297 | 1.00 | 0.00 | LOW | KEEP | Audio RMS event (di luar 31 klip) |
| R05 | `ev_1254` | 1253.0–1256.0 | 1212.7–1302.7 | 0.915 | 0.331 | 1.00 | 0.00 | LOW | KEEP | Focus, Focus, Focus (ov=0.61) |
| R06 | `ev_4878` | 4878.0–4880.0 | 4797.0–4887.0 | 0.900 | 0.283 | 1.00 | 0.00 | LOW | KEEP | Audio RMS event (di luar 31 klip) |
| R07 | `ev_3654` | 3654.0–3655.0 | 3612.8–3702.8 | 0.899 | 0.275 | 1.00 | 0.00 | LOW | KEEP | Run Like Hell (ov=0.62) |
| R08 | `ev_1293` | 1292.0–1294.0 | 1251.2–1341.2 | 0.884 | 0.307 | 0.33 | 0.57 | **HIGH** | KEEP(OV>30%) | Focus, Focus, Focus (ov=0.97) |
| R09 | `ev_1003` | 1003.0–1007.0 | 963.1–1053.1 | 0.881 | 0.266 | 1.00 | 0.00 | LOW | KEEP | Oh, Tuhan! Tidak Ada (ov=0.95) |
| R10 | `ev_1503` | 1503.0–1506.0 | 1462.7–1552.7 | 0.868 | 0.255 | 1.00 | 0.00 | LOW | KEEP | Lucia's Adventure (ov=0.95) |
| R11 | `ev_4467` | 4466.0–4468.0 | 4425.2–4515.2 | 0.844 | 0.253 | 1.00 | 0.00 | LOW | KEEP | Kamu tidak perlu khawatir (`ev7`) |
| R12 | `ev_54` | 54.0–56.0 | 13.2–103.2 | 0.823 | 0.298 | 1.00 | 0.00 | LOW | KEEP | GTA 6 Live Action (ov=0.96) |
| R13 | `ev_550` | 550.0–552.0 | 509.2–599.2 | 0.796 | 0.242 | 1.00 | 0.00 | LOW | KEEP | Pemotretan Mario Kart (`ev2`) |
| R14 | `ev_4715` | 4714.0–4717.0 | 4673.6–4763.6 | 0.757 | 0.224 | 1.00 | 0.00 | LOW | KEEP | Masuk Motel, Status Gampang (ov=0.86) |
| R15 | `ev_4223` | 4219.0–4224.0 | 4179.6–4269.6 | 0.730 | 0.282 | 1.00 | 0.00 | LOW | KEEP | Event Offroad (ov=0.99) |
| R16 | `ev_3876` | 3876.0–3877.0 | 3834.8–3924.8 | 0.703 | 0.259 | 0.66 | 0.11 | LOW | KEEP | Awal Gue Ngendam Sama Billy (`ev6`) |
| R17 | `ev_3110` | 3109.0–3111.0 | 3068.2–3158.2 | 0.657 | 0.209 | 1.00 | 0.00 | LOW | KEEP | Dua Berdua Tuh Kayak Blunder (ov=0.97) |
| R18 | `ev_1707` | 1707.0–1709.0 | 1666.2–1756.2 | 0.653 | 0.241 | 1.00 | 0.00 | LOW | KEEP | Aksi #11 · 1662–1752s (ov=0.96) |
| R19 | `ev_4172` | 4170.0–4173.0 | 4129.6–4219.6 | 0.648 | 0.269 | 0.42 | 0.45 | **HIGH** | KEEP(OV>30%) | Event Offroad (ov=0.47) |
| R20 | `ev_355` | 355.0–357.0 | 314.2–404.2 | 0.646 | 0.224 | 1.00 | 0.00 | LOW | KEEP | DINGIN GANTI GUE (`ev1`) |
| R21 | `ev_3692` | 3690.0–3696.0 | 3651.0–3741.0 | 0.639 | 0.250 | 0.32 | 0.57 | **HIGH** | KEEP(OV>30%) | Run Like Hell (ov=0.96) |
| R22 | `ev_2879` | 2879.0–2884.0 | 2839.6–2929.6 | 0.629 | 0.204 | 1.00 | 0.00 | LOW | KEEP | Jual, jual, jual (ov=0.50) |
| R23 | `ev_649` | 648.0–651.0 | 607.6–697.6 | 0.626 | 0.250 | 0.82 | 0.00 | LOW | KEEP | Aksi #5 · 646–736s (ov=0.58) |
| R24 | `ev_4072` | 4072.0–4073.0 | 4030.8–4120.8 | 0.623 | 0.252 | 0.83 | 0.00 | LOW | KEEP | Tidak! Tidak! Tidak! (ov=0.98) |
| R25 | `ev_3586` | 3586.0–3587.0 | 3544.8–3634.8 | 0.623 | 0.229 | 0.57 | 0.24 | MED | KEEP | Audio RMS event (di luar 31 klip) |
| R26 | `ev_2481` | 2481.0–2485.0 | 2441.1–2531.1 | 0.618 | 0.226 | 1.00 | 0.00 | LOW | KEEP | Let's Go. Semuanya aja (ov=0.34) |
| R27 | `ev_4260` | 4260.0–4261.0 | 4218.8–4308.8 | 0.613 | 0.260 | 0.31 | 0.56 | **HIGH** | KEEP(OV>30%) | Event Offroad (ov=0.55) |
| R28 | `ev_3255` | 3255.0–3256.0 | 3213.8–3303.8 | 0.610 | 0.202 | 0.90 | 0.00 | LOW | KEEP | Dapet Bazooka Bro (`ev5`) |
| R29 | `ev_3472` | 3472.0–3475.0 | 3431.7–3521.7 | 0.608 | 0.210 | 0.91 | 0.00 | LOW | KEEP | Kyle & Balap (ov=0.95) |
| R30 | `ev_4351` | 4351.0–4352.0 | 4309.8–4399.8 | 0.603 | 0.207 | 0.76 | 0.00 | LOW | KEEP | I love bond (ov=0.87) |
| **R31** | `ev_2930` | 2929.0–2932.0 | 2888.7–2978.7 | 0.599 | 0.202 | 0.42 | 0.45 | **HIGH** | KEEP(OV>30%) | Jual, jual, jual (ov=0.96) |
| **R32** | `ev_897` | 896.0–898.0 | 855.2–945.2 | 0.593 | 0.228 | 0.88 | 0.00 | LOW | KEEP | Celana Polisi Gila (ov=0.58) |
| **R33** | `ev_1122` | 1121.0–1125.0 | 1081.1–1171.1 | 0.575 | 0.184 | 0.99 | 0.00 | LOW | KEEP | Gaming Momen 1077s (ov=0.96) |
| **R34** | `ev_2087` | 2085.0–2090.0 | 2045.5–2135.6 | 0.537 | 0.150 | 1.00 | 0.00 | LOW | KEEP | Membeli Sepatu Boot (ov=0.96) |
| **R35** | `ev_2426` | 2425.0–2427.0 | 2384.2–2474.2 | 0.495 | 0.189 | 0.46 | 0.37 | **HIGH** | KEEP(OV>30%) | Let's Go. Semuanya aja (ov=0.97) |
| **R36** | `ev_3835` | 3834.0–3842.0 | 3795.9–3885.9 | 0.484 | 0.269 | 0.32 | 0.57 | **HIGH** | KEEP(OV>30%) | Awal Gue Ngendam Sama Billy (ov=0.61) |
| **R37** | `ev_3320` | 3320.0–3321.0 | 3278.8–3368.8 | 0.462 | 0.258 | 0.36 | 0.50 | **HIGH** | KEEP(OV>30%) | Aksi #22 · 3318–3408s (ov=0.57) |
| **R38** | `ev_3408` | 3407.0–3410.0 | 3366.7–3456.7 | 0.459 | 0.258 | 0.38 | 0.52 | **HIGH** | KEEP(OV>30%) | Aksi #22 · 3318–3408s (ov=0.46) |
| **R39** | `ev_609` | 607.0–610.0 | 566.6–656.6 | 0.436 | 0.251 | 0.33 | 0.54 | **HIGH** | KEEP(OV>30%) | Pemotretan Mario Kart (ov=0.32) |
| **R40** | `ev_2178` | 2178.0–2179.0 | 2136.8–2226.8 | 0.433 | 0.164 | 0.76 | 0.00 | LOW | KEEP | Audio RMS event (di luar 31 klip) |
| **R41** | `ev_4522` | 4522.0–4524.0 | 4481.2–4571.2 | 0.417 | 0.245 | 0.46 | 0.38 | **HIGH** | KEEP(OV>30%) | **`ev_hug` Red Hulk Hug (mencakup 4530.4–4537.4)** |
| **R42** | `ev_4015` | 4015.0–4016.0 | 3973.8–4063.8 | 0.414 | 0.245 | 0.47 | 0.37 | **HIGH** | KEEP(OV>30%) | Tidak! Tidak! Tidak! (ov=0.35) |
| **R43** | `ev_2380` | 2380.0–2381.0 | 2338.8–2428.8 | 0.413 | 0.161 | 0.38 | 0.50 | **HIGH** | KEEP(OV>30%) | Let's Go. Semuanya aja (ov=0.53) |
| **R44** | `ev_691` | 691.0–693.0 | 650.2–740.2 | 0.404 | 0.242 | 0.35 | 0.53 | **HIGH** | KEEP(OV>30%) | Aksi #5 · 646–736s (ov=0.96) |
| **R45** | `ev_438` | 438.0–439.0 | 396.8–486.8 | 0.384 | 0.155 | 0.69 | 0.08 | LOW | KEEP | DINGIN GANTI GUE (ov=0.75) |
| **R46** | `ev_3974` | 3973.0–3976.0 | 3932.7–4022.7 | 0.382 | 0.233 | 0.34 | 0.54 | **HIGH** | KEEP(OV>30%) | Audio RMS event (di luar 31 klip) |
| **R47** | `ev_1182` | 1182.0–1183.0 | 1140.8–1230.8 | 0.379 | 0.232 | 0.50 | 0.34 | **HIGH** | KEEP(OV>30%) | Gaming Momen 1077s (ov=0.30) |
| **R48** | `ev_3912` | 3909.0–3913.0 | 3869.1–3959.1 | 0.376 | 0.230 | 0.30 | 0.62 | **HIGH** | KEEP(OV>30%) | Awal Gue Ngendam Sama Billy (ov=0.58) |
| **R49** | `ev_2659` | 2659.0–2660.0 | 2617.8–2707.8 | 0.357 | 0.140 | 1.00 | 0.00 | LOW | KEEP | Aksi #18 · 2656–2746s (ov=0.58) |
| **R50** | `ev_4677` | 4674.0–4680.0 | 4635.0–4725.0 | 0.334 | 0.220 | 0.32 | 0.57 | **HIGH** | KEEP(OV>30%) | Masuk Motel, Status Gampang (ov=0.71) |

*(Catatan penting: under `Strict Ratio <= 0.30`, `ev_4522` at R41 memiliki `ov=0.38` terhadap `ev_4467` di R11, sehingga bila ambang output terlalu ketat `<= 0.30` tanpa penggabungan/penyelarasan batas konteks, `ev_4522` juga berisiko tergeser kecuali `R11` & `R41` ditangani lewat aturan jarak inti atau `max_overlap_ratio` yang tepat.)*

---

## C. Ground Truth Verification (Manual vs Automatic Core)

**Jawaban Eksplisit atas Syarat Tambahan Owner:**
- `LABELED_EVENTS` (`ev_hug`, `ev1..ev7`) pada Phase 1 **dibuat melalui anotasi manual** dari contact sheet FFmpeg.
- Sementara itu, `core_s–core_e` pada Variant D (`ev_<peak>`) **dideteksi otomatis** oleh ekspansi RMS (`rms >= local_avg + 0.08 * max_rms`).
- **Keterbatasan Terbukti:** Untuk `ev_hug`, detektor otomatis menemukan `ev_4522 [4522.0–4524.0]` (lonjakan suara pra-pelukan), bukan pelukan visual `4530.4–4537.4s`. Kejadian tersebut hanya tercakup karena jendela output diperpanjang ke `90s`. Untuk event berdurasi panjang atau pelukan sunyi tanpa lonjakan di tengah, deteksi inti berbasis 1-puncak RMS belum menemukan batas kejadian penuh secara otomatis.

### 8 Contact Sheets & Paket Human Review
Contact sheet tersimpan di direktori scratch konversasi (`.../scratch/hulk_trace/`):
1. `hug_5fps_4527_4541.jpg` -> **`ev_hug`** (`4530.4s–4537.4s`, manual 0.2s): Interaksi Red Hulk memeluk karakter.
2. `ev1_340_390.jpg` -> **`ev1`** (`352.0s–364.0s`, manual 2s): Cek HP saat mengemudi & berjalan ke klub (suara lemah).
3. `ev2_520_570.jpg` -> **`ev2`** (`526.0s–554.0s`, manual 2s): Dialog konfrontasi backstage & reaksi facecam.
4. `ev3_1810_1860.jpg` -> **`ev3`** (`1814.0s–1854.0s`, manual 2s): Bench press gym bersama Lucia (suara lemah).
5. `ev4_2250_2300.jpg` -> **`ev4`** (`2252.0s–2296.0s`, manual 2s): Komedi ganti baju "Celana Gemes Merah" (suara lemah).
6. `ev5_3240_3290.jpg` -> **`ev5`** (`3262.0s–3288.0s`, manual 2s): Tembak-menembak di gudang & lompat ke air.
7. `ev6_3840_3890.jpg` -> **`ev6`** (`3852.0s–3882.0s`, manual 2s): Kejar-kejaran motor offroad di terowongan & bukit bersama Billy.
8. `ev7_4460_4510.jpg` -> **`ev7`** (`4464.0s–4488.0s`, manual 2s): Ledakan mobil beruntun Red Hulk & reaksi kaget facecam.

**Paket Human Review (Kandidat Tambahan + Potensi False-Positive + Low-Audio):**
- *Low-audio candidates:* `ev_355` (`ev1`), `ev_2087` (`Membeli Sepatu Boot`), `ev3` (`1814–1854s`), `ev4` (`2252–2296s`).
- *Potensi false-positive / redundant audio:* `ev_3912` (berbagi 61,8% footage dengan `ev_3876`), `ev_4677` (berbagi 57,1% dengan `ev_4715`), `ev_3797` & `ev_3974` (puncak suara di luar 31 klip tersimpan, perlu verifikasi manusia apakah adegan bermakna).

---

## D. Variant D Algorithm (Lengkap)

### Pseudocode
```text
1. DETECT_PEAKS:
   peaks = sorted([(i, spike) for i in 1..N-1 if local_max(rms[i]) and spike > 0.12], desc by spike)

2. GROUP_AND_DEDUP_EVENT_CORES (no fixed peak gap):
   picked_cores = []
   for (i, spike) in peaks:
     thr = local_avg(rms[i-20..i+20]) + 0.08 * max_rms
     core_s, core_e = expand_contiguous(i, rms >= thr, max_half_span=15s)
     if any(ov_ratio(p.core, [core_s, core_e]) > 0.35 or abs(p.peak - i) < 6.0 for p in picked_cores):
       reject("same_event_core")
     else:
       picked_cores.append(EventCore(i, core_s, core_e))
     if len(picked_cores) >= cap: break

3. CONSTRUCT_OUTPUT_WINDOWS:
   for ev in picked_cores:
     s = max(0, ev.core_s - 12.0)
     e = min(duration_s, ev.core_e + 12.0)
     if e - s < min_dur:
       need = min_dur - (e - s)
       s = max(0, s - 0.45 * need); e = min(duration_s, e + 0.55 * need)
       if e - s < min_dur: s = max(0, e - min_dur)
     score = composite_score(percentile(audio_energy), percentile(energy_spike)) + climax_boost

4. FINAL_SELECTION (Ranked desc by score; tie-breaker: earlier peak timestamp):
   selected = []
   for c in sorted(candidates, desc by score, asc by peak):
     if len(selected) >= target_count: break
     if any(ov_ratio(p.core, c.core) > 0.35 for p in selected): continue
     if any(output_guard_fails(p.win, c.win) for p in selected): continue
     selected.append(c)
```

- **Penanganan 2 Kejadian Berbeda dengan Output Window Bertumpang Tindih:**
  Jika `core_ov <= 0.35` (kejadian berbeda) tetapi perluasan ke `90s` membuat output window bertumpang tindih:
  - Di bawah `IoU <= 0.45`: kedua klip dipertahankan secara terpisah, namun hingga 61,8% footage terulang.
  - Rekomendasi perbaikan untuk Phase 2A: pakai **guard berbasis rasio footage (`ratio <= 0.35`) ATAU pangkas/geser batas kontekstual (`s/e`) di ruang non-inti** agar kedua kejadian berbeda tetap menjadi klip terpisah tanpa mengulang >30–35% footage!

---

## E. LLM Performance and Resource Cost

### Identitas Perangkat Pengukuran
- **Mesin Pengukuran Aktual (`GET /api/v1/health`):** **Secondary Device** — `NVIDIA GeForce RTX 3060` (`12,288 MB` VRAM, `3,945 MB` terpakai), `64 GB` RAM (`65,291 MB`, `32,512 MB` bebas), `24` CPU threads.
- **Model LLM:** `Ollama qwen2.5:1.5b` (GGUF, `Q4_K_M`, `1.5B` parameter, context `32,768`).
- **Peringatan Hardware Utama:** Hasil RTX 3060 **TIDAK BOLEH** diklaim sebagai performa target utama (`Intel i5-10300H, GTX 1650 Ti 4 GB VRAM, 16 GB RAM`). Pengukuran fisik di GTX 1650 Ti berstatus **PENDING**.

### Benchmark Inferensi Terukur (3 panggilan `qwen2.5:1.5b` pada Secondary RTX 3060)
- **Rata-rata latensi per panggilan:** **`1,316.8 ms`** (`1.32s`)
- **Input tokens terukur:** **`79` token/panggilan** (sampel teks pendek; dengan full 90s transcript ±150 kata estimasi `~220–300` token)
- **Output tokens terukur:** **`87, 126, 94` token** (rata-rata **`102.3` token/panggilan**)
- **Retry count:** `0`

### Perbandingan Beban LLM Antar Varian (Estimasi Berbasis Rasio Latensi Terukur `1.32s/call` pada Secondary RTX 3060)

| Varian | Kandidat Masuk LLM | Panggilan `evaluate_window_text` | Panggilan Metadata | Total Panggilan LLM | Est. Waktu LLM (RTX 3060) | Dampak ke VRAM 4 GB (GTX 1650 Ti) |
|---|---|---|---|---|---|---|
| **Baseline (25s)** | **62** | 62 | 31 | **93** | ~122s (~2,0 mnt) | Aman (`qwen2.5:1.5b Q4_K_M` ~1,1 GB) |
| **Variant A (15s)** | 51 | 51 | 30 | 81 | ~107s | Aman |
| **Variant B/C (10s/8s)** | 48 | 48 | 30 | 78 | ~103s | Aman |
| **Variant D (`IoU<=0.45`)** | **90** | 90 | 50 | **140** | ~184s (~3,1 mnt) | Aman VRAM, **+50% beban waktu LLM** |
| **Variant D (`Ratio<=0.30`)** | 90 | 90 | 46 | 136 | ~179s (~3,0 mnt) | Aman VRAM, +46% beban waktu LLM |
