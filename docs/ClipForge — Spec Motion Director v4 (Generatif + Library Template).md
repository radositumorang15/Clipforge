# ClipForge — Spec Motion Director v4 (Generatif + Library Template)

Nov 5, 2026 · @Rado

## 1. Masalah dan tujuan

Motion Director v3 hanya memilih dari katalog, sehingga hasilnya selalu terasa template. v4 membuat Gemini menyusun komposisi sendiri per kalimat, dan komposisi yang bagus bisa disimpan sebagai template baru.

**Penyebab yang ditemukan di kode v3** (untuk agen: verifikasi tiap poin di repo sebelum mengubah)

1. `generate_gemini_response_schema()` menurunkan `CameraAndLayout` dan `TypographyChoreography` menjadi enum di `responseSchema`. Gemini tidak bisa menulis nilai di luar daftar, jadi tugasnya hanya memilih.
2. `build_camera_expr` di `crates/media/src/lib.rs` memetakan 75 preset ke 3 ember (`punch`, `split`, `interlude`) lewat `contains(...)`. Preset lain jatuh ke video penuh yang diam. `MOTION_14_SHAKE` dan `MOTION_11_PUNCH` sama-sama menjadi `if(punch,1.25,1.0)`.
3. Zoom meloncat 1.0 ke 1.25 tanpa easing. Inilah sumber utama rasa kaku.
4. `MotionBeat` tidak punya slot konten (headline, isi kartu poin, angka, kata yang di-flash). `overlay_widget` berupa `Value` bebas dan `MotionPrimitive` hanya berisi posisi. Widget yang dirender selalu generik.
5. Prompt `build_generate_plan_prompt` berisi tabel pencarian ("angka → MOTION\_14 + TYPO\_13"), dan `rule_based.rs` memakai pemetaan yang sama, jadi outputnya deterministik per jenis kalimat.
6. `canvas_theme` dan `archetype` ada di JSON tetapi tidak dibaca renderer pada versi `lib.rs` yang dilampirkan (warna `0xE2E4E8` hardcode). Cek apakah versi terbaru sudah berbeda.
7. Dataset 60 skenario berisi duplikat dan memakai nama enum lama (`LAYOUT_*`, `CAM_SLOW_PUSH`) yang tidak ada di v2.

**Tujuan v4**

| Kode | Tujuan | Cara mengukur |
| --- | --- | --- |
| G1 | Minimal 50% beat per klip berupa komposisi `custom` | Hitung `mode` pada plan; ambang bisa diatur lewat konfigurasi |
| G2 | Tidak ada dua beat berurutan dengan tanda tangan komposisi yang sama | Validator (bagian 6) |
| G3 | Tidak ada teks terpotong atau keluar safe zone | Tes bounding box per frame (bagian 9) |
| G4 | Komposisi yang disukai bisa disimpan dan dipakai ulang | Library template (bagian 7) |
| G5 | Tetap menghasilkan plan valid tanpa internet | Fallback rule-based v2 (bagian 6) |

**Di luar cakupan:** model video generatif, dan editor layer manual di UI (ditunda ke fase lanjutan).

## 3. Skema data MotionPlan v3

Setiap beat punya salah satu dari tiga mode: `template` (pakai template dari library), `custom` (komposisi layer buatan Gemini), atau `plain` (video penuh dengan caption biasa). Enum tetap dipakai, tetapi hanya untuk primitif (jenis layer, animasi, easing, font, warna), bukan untuk keseluruhan template.

**Aturan skema untuk agen**

1. `schema_version` menjadi `motion_plan/3`. Plan v2 dimigrasi dengan mengubah setiap beat menjadi `mode: template` (fungsi `migrate_from_json` di `spec.rs`).
2. Gemini hanya mengirim indeks kata (`start_word`, `end_word`). Kode yang menghitung `start_ms` dan `end_ms` dari timestamp Whisper, supaya perpindahan beat selalu jatuh di batas kata.
3. **Jangan memakai union (`oneOf`/`anyOf`) di skema Gemini.** `sanitize_gemini_schema` dan `expand_gemini_schema` di `spec.rs` membuang atau meratakan `anyOf`. Karena itu `Layer` dibuat sebagai satu struct datar dengan field `type` dan field opsional, bukan enum Rust bertag.
4. `seed` diisi oleh kode (hash dari `clip_id` + `beat_id`), bukan oleh Gemini.
5. Semua posisi dinormalisasi 0..1 di dalam safe zone. Kode yang meng-clamp, bukan prompt.

**Struct Rust (ringkas, untuk `crates/motion/src/spec.rs`)**

```rust
#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BeatMode { Template, Custom, Plain }

#[derive(Serialize, Deserialize, JsonSchema, Clone)]
pub struct MotionBeat {
    pub beat_id: String,
    pub start_word: u32,          // indeks kata Whisper, inklusif
    pub end_word: u32,            // eksklusif
    #[serde(default)] pub start_ms: u32,   // diisi kode
    #[serde(default)] pub end_ms: u32,     // diisi kode
    pub intent: SemanticIntent,   // enum kecil, lihat bawah
    pub why: String,              // alasan visual terkait ucapan, maks 160 karakter
    pub energy: u8,               // 1..=9
    pub mode: BeatMode,
    #[serde(default)] pub template: Option<TemplateRef>,
    #[serde(default)] pub content: BeatContent,
    #[serde(default)] pub custom: Option<CustomComposition>,
    #[serde(default)] pub sfx: Option<SfxCue>,
    #[serde(default)] pub seed: u64,       // diisi kode
}

pub struct TemplateRef { pub id: String, pub params: Option<serde_json::Value> }

pub struct BeatContent {
    pub headline: Vec<String>,        // 1-3 baris
    pub emphasis_words: Vec<String>,
    pub number: Option<NumberSpec>,   // {value, prefix, suffix, from}
    pub list_items: Vec<String>,      // maks 4, maks 38 karakter per item
    pub word_flashes: Vec<String>,
}

pub struct CustomComposition {
    pub video: VideoTransform,
    pub layers: Vec<Layer>,           // maks 6
    pub background: Option<Background>,
}

pub struct VideoTransform {
    pub frame: FrameShape,            // full | card | pip_circle | split_left | split_right | top_half | bottom_half
    pub scale_from: f32, pub scale_to: f32,   // 1.0..=1.4
    pub ease: Ease, pub dur_ms: u32,
    pub tilt_deg: f32,                // -6.0..=6.0
    pub shake: Option<Shake>,         // {amp, decay_ms}
    pub desaturate: f32,              // 0..=1
    pub dim_surround: f32,            // 0..=0.8
}

// Satu struct datar, TANPA union, supaya lolos sanitize_gemini_schema.
pub struct Layer {
    pub kind: LayerKind,              // text | shape | icon | card | counter | list
    pub text: Option<String>,
    pub font: Option<FontToken>,      // sans_black | sans_bold | serif_italic | mono
    pub size: Option<f32>,            // tinggi relatif 0.02..=0.20 dari tinggi canvas
    pub color: Option<ColorToken>,    // ink | paper | accent | accent2 | good | bad | muted
    pub shape: Option<ShapeKind>,     // underline_scribble | circle_hand | arrow_curved | box_outline | pill | strike | bracket
    pub items: Option<Vec<String>>,   // untuk card / list
    pub pos: [f32; 2],                // 0..1, titik jangkar
    pub anchor: Anchor,               // left | center | right
    pub anim_in: AnimIn,              // fade | rise_fade | slam | pop | draw | typewriter | slide_left | slide_right | blur_in | mask_up
    pub anim_out: Option<AnimOut>,    // fade | drop | slide_out
    pub ease: Ease,                   // linear | out_cubic | in_cubic | in_out_sine | out_back | out_expo | spring
    pub at_word: u32,                 // dalam rentang beat
    pub dur_ms: u32,                  // 150..=1200
}
```

`SemanticIntent` (enum kecil, hanya untuk analitik dan pemilihan kandidat): `hook`, `shock_number`, `myth_bust`, `list_points`, `step_by_step`, `contrast`, `reflection`, `story_flashback`, `warning`, `proof`, `cta`, `transition`, `plain_talk`.

**Contoh beat `custom` (JSON yang dikirim Gemini)**

```json
{
  "beat_id": "beat_004", "start_word": 31, "end_word": 44,
  "intent": "myth_bust", "energy": 8,
  "why": "Kalimat membantah mitos; kata 'pasti' ditandai karena itu klaim yang disanggah.",
  "mode": "custom",
  "custom": {
    "video": {"frame": "full", "scale_from": 1.0, "scale_to": 1.12,
              "ease": "in_out_sine", "dur_ms": 2400, "tilt_deg": -3.0},
    "layers": [
      {"kind": "text", "text": "Katanya kerja keras", "font": "serif_italic", "size": 0.035,
       "color": "paper", "pos": [0.08, 0.26], "anchor": "left",
       "anim_in": "rise_fade", "ease": "out_cubic", "at_word": 31, "dur_ms": 450},
      {"kind": "text", "text": "pasti kaya?", "font": "sans_black", "size": 0.075,
       "color": "accent", "pos": [0.08, 0.31], "anchor": "left",
       "anim_in": "slam", "ease": "out_back", "at_word": 34, "dur_ms": 350},
      {"kind": "shape", "shape": "underline_scribble", "color": "bad",
       "pos": [0.08, 0.40], "anchor": "left",
       "anim_in": "draw", "ease": "out_cubic", "at_word": 36, "dur_ms": 500}
    ]
  },
  "sfx": {"id": "SFX_RECORD_SCRATCH", "at_word": 34}
}
```

**Batas yang ditegakkan kode (nilai awal, bisa diatur di `models.toml`)**

| Parameter | Batas |
| --- | --- |
| Layer per beat | 6 |
| Item per `list` / `card` | 4, maks 38 karakter |
| Teks per layer | 60 karakter |
| `dur_ms` animasi | 150 sampai 1200 |
| `scale_to` | 1.4 |
| `tilt_deg` | -6 sampai 6 |
| Posisi | di dalam safe zone (bagian 6) |
| Panjang beat | 1500 sampai 7000 ms |

## 4. Prompt director v4

Prompt v4 mengubah peran Gemini dari pemilih katalog menjadi perancang komposisi. Katalog tetap ada, tetapi berstatus kosakata dan contoh. File yang diubah: `crates/motion/prompts/director/v4.system.md`, `v4.generate_plan.md`, dan `prompts.rs` (hapus tabel pencarian di `requirements`).

**Perubahan wajib dibanding v3**

1. Hapus semua aturan berbentuk "angka → MOTION\_14 + TYPO\_13". Ganti dengan 3 sampai 4 contoh lengkap (few-shot) yang menunjukkan alasan, bukan tabel.
2. Katalog dikirim ringkas: `id`, satu baris deskripsi, dan `fits_intents`. Bukan seluruh deskripsi panjang.
3. Sertakan sampai 5 template dari library user (bagian 7) yang intent-nya paling dekat, dengan label `source: user_saved`. Gemini boleh memakainya langsung.
4. Wajibkan field `why` di setiap beat, supaya Gemini menjelaskan hubungan visual dengan kata-katanya.
5. Transkrip tetap dikirim sebagai data JSON dengan indeks kata, tidak diinterpolasi ke instruksi (anti prompt injection, sudah ada di v3).
6. `temperature` mulai dari 0.9 dan `thinking` tetap aktif untuk model utama. Nilai ini titik awal, evaluasi dengan tes variasi di bagian 9.

**Isi `v4.system.md` (salin sebagai dasar)**

```text
Kamu adalah motion director untuk video pendek vertikal. Tugasmu merancang
koreografi visual yang spesifik untuk kalimat yang diucapkan, bukan memilih dari menu.

PRINSIP
1. Katalog template adalah kosakata dan contoh. Pakai template hanya bila benar-benar
   paling pas untuk kalimat itu. Selain itu, rancang komposisi sendiri (mode=custom).
2. Minimal {min_custom_ratio} dari beat yang bukan 'plain' harus mode=custom.
3. Setiap beat harus punya alasan di field 'why': hubungkan visual dengan KATA tertentu.
4. Satu beat = satu elemen utama. Jangan menumpuk. Beat tanpa gerak berlebihan
   (mode=plain) wajib ada di 30-40% durasi; gerak terasa kuat karena ada jeda.
5. Konten visual harus berasal dari ucapan: kutip kata/angka dari transkrip,
   jangan mengarang angka, nama, atau klaim.
6. Variasikan antar-beat berurutan: jangan ulang kombinasi kamera, tipografi, dan
   posisi yang sama dua kali berturut-turut.
7. Beat dipotong di batas kalimat/frasa. Kirim start_word dan end_word (indeks kata),
   jangan kirim milidetik.
8. Patuhi batas: maks 6 layer per beat, teks maks 60 karakter per layer, posisi 0..1.
9. Output hanya JSON valid sesuai skema. Teks yang tampil memakai bahasa ucapan.
```

**Isi `v4.generate_plan.md` (kerangka)**

```text
Input JSON:
{ "task": "generate_motion_plan",
  "words": [{"i":0,"w":"Katanya","s":120,"e":480}, ...],
  "brief": {...}, "theme_tokens": {...},
  "templates": [{"id":"MOTION_11_PUNCH_IN_CHIN_FOCUS","does":"zoom tegas 1.3x ke wajah",
                  "fits_intents":["hook","myth_bust"], "source":"builtin"}, ...],
  "user_templates": [ ...maks 5... ],
  "primitives": { "layer_kinds":[...], "anim_in":[...], "ease":[...], "shapes":[...] },
  "constraints": { "min_beats":4, "max_beats":12, "min_custom_ratio":0.5,
                   "plain_ratio":[0.3,0.4], "max_layers":6 } }

Kerjakan:
1. Bagi transkrip menjadi beat di batas frasa.
2. Untuk tiap beat, tentukan intent, energy, lalu pilih mode.
3. Untuk mode custom, susun layer yang menjawab kata-kata spesifik di beat itu.
4. Isi 'why' dengan kata yang dikutip dari transkrip.
```

**Contoh few-shot tambahan** (contoh pertama sudah ada di bagian 3; tambahkan dua lagi ke `v4.system.md` dalam format yang sama persis dengan skema)

| Kasus | Ringkasan komposisi yang harus ditunjukkan |
| --- | --- |
| Angka mengejutkan: "gaji naik 11 persen" | `counter` bergulir ke 11 dengan `suffix: "%"`, `shake` singkat pada kata "11", warna `good`, tanpa headline lain |
| Daftar tiga alasan | `list` 3 item muncul bertahap tiap kata "pertama / kedua / ketiga", video `split_left` |
| Kalimat santai biasa | `mode: plain`, tanpa layer, hanya caption karaoke |

**Peran template pengguna:** bila ada `user_templates` yang cocok, Gemini boleh memakainya sebagai `mode: template` dengan `params` yang disesuaikan, atau memakainya sebagai inspirasi untuk komposisi `custom` baru. Keduanya valid.

## 5. Renderer: satu layer engine untuk semua

Ide utamanya: **template adalah komposisi `custom` yang disimpan dengan slot parameter.** Dengan begitu renderer hanya perlu satu mesin yang membaca `VideoTransform` dan `Layer[]`. Tidak ada lagi fungsi khusus per preset dan tidak ada lagi ember `punch/split/interlude`.

**Alur render per klip (untuk `crates/media`)**

1. **Resolve.** Ubah indeks kata menjadi `start_ms`/`end_ms` dari Whisper. Isi `seed` per beat. Untuk `mode: template`, ekspansi template menjadi `CustomComposition` dengan mengisi slot dari `content` dan `params`. Hasil akhir selalu `CustomComposition` atau `plain`.
2. **Variasi dari seed.** Dengan template yang sama, seed mengubah parameter berikut sehingga dua klip tidak sama persis:

| Parameter | Rentang variasi |
| --- | --- |
| Arah (kiri/kanan, naik/turun) | pilih satu dari dua |
| `scale_to` | ±0.08 dari nilai template |
| `dur_ms` easing | ±20% |
| `ease` | pilih dari 2 sampai 3 easing yang diizinkan template |
| Warna aksen | `accent` atau `accent2` dari tema |
| `tilt_deg` | ±1.5 derajat |

3. **Track video.** Bangun filtergraph FFmpeg dari `VideoTransform`, dengan easing sebagai ekspresi per frame. Contoh `out_cubic`: `1-pow(1-clip((t-T0)/D,0,1),3)`. Zoom memakai `scale` dengan `eval=frame` lalu `crop`; tilt memakai `rotate`; shake memakai offset `crop` dengan `sin(t*40)*amp*exp(-(t-T0)/DECAY)`. Ekspresi ini belum diuji di mesin pengguna. Agen harus menguji di klip pendek dan memastikan variabel `t` tersedia untuk filter yang dipakai di versi FFmpeg yang terpasang.
4. **Track overlay.** Render layer tiap beat dari HTML/CSS di Chromium headless menjadi frame transparan 30 fps. Gerakan diatur dengan memajukan waktu animasi secara deterministik per frame (Web Animations API, tanpa `requestAnimationFrame` real-time). Enkode menjadi WebM VP9 beralpha (`yuva420p`) atau urutan PNG, lalu `overlay` dengan `enable='between(t,T0,T1)'`. Hanya segmen yang punya layer yang dirender.
5. **Caption.** Pipeline ASS yang sudah ada tetap dipakai dan dibakar terakhir, kecuali beat memakai layer teks yang menggantikan caption (flag `replace_caption` pada beat).
6. **Audio.** Ganti sinyal sintetis di `build_sfx_audio_filter` (sine dan noise) dengan file SFX nyata di `assets/sfx/<id>.wav`, ditempatkan dengan `adelay` pada `at_word` yang sudah di-resolve. Siapkan fallback ke sinyal sintetis hanya jika file tidak ada.
7. **Cache.** Kunci cache overlay = hash(`CustomComposition` + token tema + resolusi). Render ulang hanya beat yang berubah ketika user memakai Re-Generate atau Revise.

**Pilihan engine overlay dan alasannya**

| Opsi | Kelebihan | Kekurangan | Rekomendasi |
| --- | --- | --- | --- |
| ASS/libass | Sudah ada, ringan, tanpa dependensi baru | Easing terbatas, bentuk dan kartu sulit, tidak ada blur atau mask | Dipakai hanya untuk caption |
| HTML/CSS + Chromium headless | Easing, mask, blur, kartu, counter, stagger semua mudah | Dependensi besar, waktu render lebih lama | **Utama untuk layer overlay** |
| Skia/Rive di Rust | Satu biner, deterministik | Biaya build tinggi di Windows, kurva belajar | Opsi lanjutan bila Chromium terlalu berat |

Waktu render dan memori Chromium belum diukur. Fase 1 (bagian 9) wajib mengukur waktu render per beat di laptop target (GTX 1650 Ti, RAM sering terpakai tinggi) sebelum fase berikutnya dimulai.

**Primitif yang wajib ada di fase pertama:** `text` (anim `rise_fade`, `slam`, `fade`), `shape` (`underline_scribble`, `box_outline`), `video_transform` penuh (zoom, tilt, shake, easing). Primitif lain (`card`, `counter`, `list`, `icon`) menyusul di fase berikutnya.

**Template bawaan.** Ke-75 preset yang ada dikonversi menjadi file komposisi di `assets/templates/builtin/*.json`. Preset kamera (`MOTION_11`, `MOTION_14`, `MOTION_15`, `MOTION_12`, dan seterusnya) menjadi `VideoTransform` berparameter. Preset tipografi dan widget menjadi susunan `Layer[]`. Konversi dilakukan bertahap, mulai dari preset yang paling sering muncul.

## 6. Guardrail, validator, dan fallback

Karena Gemini sekarang bebas menyusun komposisi, semua batas ditegakkan oleh kode setelah respons diterima. Prompt tidak boleh menjadi satu-satunya pengaman. Modul baru: `crates/motion/src/validate.rs`, dipanggil setelah deserialisasi dan sebelum render.

**Safe zone (nilai awal; verifikasi terhadap UI TikTok dan Shorts sebelum dikunci)**

| Sisi | Margin dari tepi canvas |
| --- | --- |
| Atas | 10% |
| Bawah | 22% (area caption, tombol, dan deskripsi platform) |
| Kiri dan kanan | 6% |

Semua `pos` di-clamp ke area ini. Caption karaoke tetap berada di zona bawah miliknya sendiri dan tidak boleh ditimpa layer lain.

**Aturan validator**

| Kode | Aturan | Perbaikan otomatis |
| --- | --- | --- |
| V01 | Beat menutup seluruh rentang kata tanpa celah atau tumpang tindih | Perpanjang atau potong beat tetangga ke batas kata terdekat |
| V02 | Panjang beat 1500 sampai 7000 ms | Gabung dengan beat tetangga, atau pecah di batas frasa |
| V03 | Layer per beat maks 6 | Buang layer dengan prioritas terendah (urutan: `icon`, `card`, `shape`, `text` kedua) |
| V04 | Teks maks 60 karakter per layer, item list maks 4 | Potong di batas kata, tambahkan elipsis |
| V05 | Bounding box teks di dalam safe zone | Auto-fit: kecilkan `size` bertahap sampai muat, turun ke dua baris, lalu kecilkan lagi. Batas bawah `size` 0.02 |
| V06 | Tidak ada dua layer teks dengan bounding box tumpang tindih lebih dari 10% | Geser layer kedua ke bawah satu langkah, ulangi |
| V07 | Maks satu layer `counter` atau angka besar per beat | Buang yang berprioritas lebih rendah |
| V08 | `at_word` berada di dalam rentang beat, `dur_ms` 150 sampai 1200 | Clamp |
| V09 | Tanda tangan komposisi beat berbeda dari beat sebelumnya | Ganti `ease`, arah, dan `frame`; jika masih sama, turunkan ke `plain` |
| V10 | Satu tanda tangan template maksimal 2 kali per klip | Ganti dengan kandidat lain dari `fits_intents` yang sama |
| V11 | Rasio `plain` dalam rentang 25% sampai 45% durasi | Ubah beat berenergi terendah menjadi `plain`, atau sebaliknya |
| V12 | Teks layer berasal dari transkrip (kata atau angka yang dikutip) | Jika tidak ada kecocokan, tandai peringatan dan buang layer |
| V13 | Nilai enum tak dikenal (font, warna, anim) | Ganti dengan nilai default untuk jenis layer itu |

**Tanda tangan komposisi** = hash dari (`frame`, `layer kinds` terurut, `anim_in` layer pertama, `ease`, arah). Dipakai untuk V09 dan V10, dan untuk menghitung G2 di bagian 1.

**Perbaikan dicatat.** Setiap perbaikan menambahkan kode ke `repairs_applied` pada beat (misalnya `V05_autofit`). Field ini tampil di kartu AI Motion Director di `review_screen.dart` supaya mudah melihat apakah Gemini sering melanggar aturan yang sama. Jika sebuah aturan sering melanggar, perbaiki prompt, bukan hanya validatornya.

**Jika setelah perbaikan beat masih tidak valid:** turun ke `mode: plain` untuk beat itu. Plan tidak boleh gagal total hanya karena satu beat buruk.

**Masalah tampilan yang sudah terlihat di screenshot dan harus ditangkap V05 dan V06:** teks terpotong ("ECKLIST 12 BUL") dan overlay "10 %" yang bertumpuk dengan elemen lain. Tambahkan keduanya sebagai kasus tes (bagian 9).

**Fallback rule-based v2** (`crates/motion/src/director/rule_based.rs`)

1. Hapus pemetaan kunci kata ke satu preset. Fallback memakai pembangun yang sama dengan jalur Gemini: ekstrak `content` dari transkrip (angka, kata kunci, daftar), lalu pilih template dari library dan `builtin` yang `fits_intents`-nya cocok.
2. Pilihan memakai `seed` yang sama, jadi hasil berbeda antar klip tetapi stabil untuk klip yang sama.
3. Hasil tetap melewati validator yang sama (V01 sampai V13).
4. Beat dibagi di batas kalimat dari transkrip, bukan dengan persentase tetap 12/28/46/65/84 seperti sekarang.
5. `director_tier` tetap mencatat `rule_based` agar UI jujur memberi tahu user bahwa ini jalur cadangan.

**Urutan fallback model:** `gemini-3.8-flash` (timeout 90 detik) → `gemini-3.5-flash-lite` → `rule_based v2`. Jika memakai flash-lite, tetapkan `min_custom_ratio` lebih rendah (misalnya 0.25), karena model tanpa penalaran lebih sering menghasilkan komposisi buruk.

## 7. Library template: simpan, pakai ulang, promosi

Komposisi `custom` yang disukai user bisa disimpan sebagai template. Template tersimpan dikirim kembali ke Gemini sebagai kosakata, jadi library tumbuh dari pemakaian nyata dan Gemini ikut belajar gaya user.

**Alur**

1. Gemini menghasilkan beat `custom`. User melihat hasilnya di kartu AI Motion Director dan pratinjau.
2. User menekan **Simpan sebagai template** pada beat (atau pada seluruh klip). Server mengubah komposisi menjadi template: teks literal diganti slot (`{{headline.0}}`, `{{number}}`, `{{list.0}}`), posisi dan animasi dipertahankan.
3. Template masuk library dengan status `saved`. Server menghitung `signature`, `intent_tags` (dari `intent` beat asal), dan menyimpan miniatur dari frame pratinjau.
4. Pada generate berikutnya, server mengambil sampai 5 template `saved` yang `intent_tags`-nya paling dekat dengan beat kandidat dan mengirimnya sebagai `user_templates`.
5. Template yang sering dipakai dan sering dipertahankan user (tidak diganti saat review) naik status menjadi `favorite`, dan diprioritaskan pada langkah 4.
6. Template yang sering diganti atau dibuang turun peringkat. Template dengan skor rendah berkelanjutan diarsipkan, bukan dihapus.

**Tabel PostgreSQL (migrasi baru)**

```sql
CREATE TABLE motion_templates (
  id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  owner_id      UUID NOT NULL,
  name          TEXT NOT NULL,
  source        TEXT NOT NULL CHECK (source IN ('builtin','saved','generated')),
  status        TEXT NOT NULL DEFAULT 'saved' CHECK (status IN ('saved','favorite','archived')),
  intent_tags   TEXT[] NOT NULL DEFAULT '{}',
  composition   JSONB NOT NULL,          -- CustomComposition dengan slot {{...}}
  slots         JSONB NOT NULL DEFAULT '{}', -- definisi slot: tipe, batas karakter, wajib/opsional
  signature     TEXT NOT NULL,
  theme_hint    TEXT,
  thumbnail_path TEXT,
  origin_clip_id UUID,
  origin_beat_id TEXT,
  schema_version TEXT NOT NULL DEFAULT 'motion_plan/3',
  use_count     INTEGER NOT NULL DEFAULT 0,
  keep_count    INTEGER NOT NULL DEFAULT 0,   -- dipertahankan saat review
  replace_count INTEGER NOT NULL DEFAULT 0,   -- diganti atau dibuang saat review
  created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX motion_templates_owner_sig ON motion_templates (owner_id, signature)
  WHERE status <> 'archived';
CREATE INDEX motion_templates_intents ON motion_templates USING GIN (intent_tags);
```

Indeks unik pada `signature` mencegah library penuh duplikat. Jika user menyimpan komposisi yang tanda tangannya sudah ada, server menaikkan `use_count` dan menawarkan untuk menamai ulang saja.

**Template `builtin`** (75 preset yang dikonversi, bagian 5) dimuat dari `assets/templates/builtin/*.json` dengan `source = 'builtin'`, dibaca-saja, dan tidak bisa diubah user. User bisa menduplikasinya menjadi template `saved`.

**Kontrak API (axum)**

| Metode dan rute | Fungsi |
| --- | --- |
| `GET /api/v1/motion/templates?intent=&status=` | Daftar template, bisa difilter |
| `POST /api/v1/clips/{clip_id}/motion/beats/{beat_id}/save-template` | Simpan komposisi beat sebagai template. Body: `{name, intent_tags?}` |
| `PATCH /api/v1/motion/templates/{id}` | Ubah nama, tag, atau status (`favorite`, `archived`) |
| `DELETE /api/v1/motion/templates/{id}` | Hapus template `saved` milik user |
| `POST /api/v1/clips/{clip_id}/motion/beats/{beat_id}/apply-template` | Terapkan template ke beat dengan `content` yang diisi ulang |

Semua rute mengikuti konvensi API yang sudah ada di proyek (kontrak enum, 422 untuk nilai tak dikenal).

**Aturan penyimpanan**

1. Hanya komposisi yang lolos validator (bagian 6) yang boleh disimpan. Komposisi dengan perbaikan `V05` lebih dari batas wajar tidak ditawarkan untuk disimpan.
2. Teks literal selalu diganti slot sebelum disimpan. Template yang berisi teks klip asal tidak boleh masuk library.
3. Slot punya batas karakter. Saat template diterapkan ke klip lain, teks yang terlalu panjang dipotong atau memicu auto-fit (V05).
4. `keep_count` dan `replace_count` dihitung dari aksi nyata user di layar review, bukan ditebak.

**UI Flutter (`review_screen.dart`)**

1. Kartu AI Motion Director menampilkan setiap beat dengan `mode` (Template / Custom / Plain), `why`, dan lencana perbaikan.
2. Tombol **Simpan sebagai template** muncul pada beat `custom` dan `template`, membuka dialog nama dan tag intent.
3. Tombol **Ganti** pada beat membuka daftar: template library (difilter intent beat), template bawaan, atau **Minta Gemini membuat ulang beat ini** (memanggil `revise_beat`).
4. Tab **Library** baru: grid miniatur, filter intent dan status, aksi favorit, arsipkan, hapus, dan duplikasi template bawaan.
5. Penggunaan Riverpod: `motionTemplatesProvider` (daftar, `AsyncNotifier`) dan `saveTemplateProvider` (aksi). Ikuti pola `@riverpod` yang sudah dipakai di proyek.

## 8. Perubahan per file dan migrasi

Daftar ini untuk agen coding. Path mengikuti struktur repo `d:\flutter_project\Clipforge` yang terlihat di log; verifikasi tiap path sebelum mengedit, karena beberapa file baru mungkin sudah ada dengan nama berbeda.

| File atau folder | Perubahan |
| --- | --- |
| `crates/motion/src/spec.rs` | Tambah struct v3 (`BeatMode`, `MotionBeat`, `BeatContent`, `CustomComposition`, `VideoTransform`, `Layer`, enum primitif). `schema_version = motion_plan/3`. Perbarui `migrate_from_json` (v1 dan v2 → v3, beat lama menjadi `mode: template`). Perbarui `generate_gemini_response_schema()`: tetap tanpa union, `required` baru untuk beat (`beat_id`, `start_word`, `end_word`, `intent`, `why`, `mode`), buang enum template penuh |
| `crates/motion/src/resolve.rs` (baru) | Kata → ms dari Whisper, isi `seed`, ekspansi template menjadi `CustomComposition`, terapkan variasi seed (bagian 5) |
| `crates/motion/src/validate.rs` (baru) | Aturan V01 sampai V13, auto-fit, catat `repairs_applied`, hitung tanda tangan |
| `crates/motion/src/templates.rs` (baru) | Trait `TemplateRepo`, pemuat `builtin`, pencarian kandidat berdasarkan `intent_tags` |
| `crates/motion/src/director/prompts.rs` | Ganti ke prompt v4, hapus daftar `requirements` berbentuk tabel pencarian, kirim `templates`, `user_templates`, `primitives`, `theme_tokens`, `words` berindeks. `prompt_version()` ikut meng-hash file v4 |
| `crates/motion/prompts/director/v4.system.md`, `v4.generate_plan.md` (baru) | Isi sesuai bagian 4. Pertahankan file v3 untuk rollback |
| `crates/motion/src/director/rule_based.rs` | Fallback v2 (bagian 6): pembagi beat per kalimat, ekstraksi `content`, seed, lewat validator yang sama |
| `crates/media/src/lib.rs` | Hapus `build_camera_expr` dengan ember `contains`. Ganti dengan pembangun filtergraph dari `VideoTransform` (easing sebagai ekspresi per frame). Baca `canvas_theme`, jangan hardcode warna. SFX dari file nyata |
| `crates/media/src/overlay/` (baru) | Renderer HTML → frame transparan, runner Chromium headless, cache berbasis hash, enkode WebM alpha |
| `assets/overlay/` (baru) | Runtime HTML (`layer-engine.js`, CSS tema, font) dan token tema |
| `assets/templates/builtin/*.json` (baru) | 75 preset dikonversi bertahap menjadi komposisi (bagian 5) |
| `assets/sfx/*.wav` (baru) | Satu file per ID SFX. Pastikan lisensinya jelas sebelum dibundel |
| `crates/db/migrations/` | Tabel `motion_templates` (bagian 7) |
| `crates/db/src/` | Repository template: list, save, patch, delete, hitung `keep_count` dan `replace_count` |
| `crates/api/src/` | Rute template (bagian 7). `router.rs`: rantai fallback sesuai bagian 6. Konfigurasi di `models.toml` (`min_custom_ratio`, `max_layers`, safe zone, suhu) |
| `app/lib/features/review/` | Kartu beat dengan `mode`, `why`, lencana perbaikan, tombol simpan dan ganti (bagian 7) |
| `app/lib/features/motion_library/` (baru) | Layar Library, model `freezed`, `motionTemplatesProvider`, `saveTemplateProvider` |

**Migrasi dan kompatibilitas**

1. Tambahkan flag `motion_v4` di konfigurasi. Bila mati, alur v3 berjalan seperti sekarang. Flag dimatikan secara default sampai gate fase 2 (bagian 9) lolos.
2. Plan lama (v1, v2) yang sudah tersimpan di DB tetap bisa dirender: `migrate_from_json` mengubahnya menjadi v3 saat dibaca, tanpa menulis ulang baris di DB.
3. Tombol Re-Generate selalu menghasilkan plan v3 baru, dan menyimpan `prompt_version` serta `director_engine` seperti sekarang.
4. Kontrak enum API tetap 422 untuk nilai tak dikenal. Nilai enum baru (`mode`, `layer.kind`, dan seterusnya) ditambahkan ke daftar kontrak dan tes kontrak.
5. Jangan mengubah pipeline pemilihan klip di `crates/pipeline` dalam pekerjaan ini. Perbaikan itu punya spesifikasi sendiri (PRD Optimasi).

## 9. Tes, kriteria penerimaan, fase kerja, dan risiko

Pekerjaan dibagi lima fase. Setiap fase punya gate: fase berikutnya baru dimulai setelah gate lolos, dan flag `motion_v4` baru dinyalakan setelah gate fase 2.

**Tes**

| Jenis | Isi | Fase |
| --- | --- | --- |
| Unit validator | Satu tes per aturan V01 sampai V13, termasuk kasus "ECKLIST 12 BUL" (teks terpotong) dan overlay "10 %" yang bertumpuk | 0 |
| Golden JSON | Plan v1 dan v2 lama dimigrasi ke v3 dan hasilnya dibandingkan dengan berkas acuan | 0 |
| Tes kontrak enum | Nilai tak dikenal menghasilkan 422; enum baru terdaftar | 0 |
| Render frame | Render frame tengah tiap beat dari komposisi uji, bandingkan dengan snapshot; tes bounding box teks tidak keluar canvas | 1 |
| Tes easing | Nilai skala pada t=0, t=T0+D/2, dan t=T0+D dari filtergraph sama dengan hasil fungsi easing acuan | 1 |
| Tes variasi | 10 klip dengan transkrip berbeda: ukur rasio `custom`, rasio `plain`, tingkat tanda tangan unik, dan tingkat perbaikan per aturan | 2 |
| Tes fallback offline | Matikan jaringan: plan `rule_based v2` tetap valid dan lolos validator | 2 |
| Tes siklus library | Simpan komposisi → slot terisi → terpakai di klip lain → `keep_count` naik | 3 |
| Tes beban | Waktu render per beat dan puncak RAM di laptop target | 1 dan 4 |

**Kriteria penerimaan (angka awal; sesuaikan setelah pengukuran fase 1 dan 2)**

1. Dari 10 klip uji, rata-rata minimal 50% beat non-`plain` berupa `custom` (G1).
2. Tidak ada klip yang memiliki dua beat berurutan dengan tanda tangan sama setelah validator (G2).
3. Nol teks keluar safe zone pada seluruh frame uji (G3).
4. Tingkat tanda tangan unik minimal 80% dari jumlah beat per klip.
5. Tingkat perbaikan validator per aturan dilaporkan; aturan yang dilanggar lebih dari 30% beat memicu perbaikan prompt.
6. Satu komposisi berhasil disimpan, ditemukan kembali, dan diterapkan ke klip lain (G4).
7. Plan `rule_based v2` valid tanpa internet (G5).
8. Batas waktu render per klip ditetapkan setelah fase 1 dan menjadi kriteria tetap sesudahnya.

**Risiko dan mitigasi**

| Risiko | Dampak | Mitigasi |
| --- | --- | --- |
| Gemini menyusun komposisi jelek karena tidak melihat hasilnya | Visual tidak enak, tidak ada yang menangkap | Validator (bagian 6). Opsional di fase 4: render frame pratinjau, kirim ke Gemini untuk dinilai, revisi satu kali |
| Latensi dan kuota Gemini naik karena output lebih panjang | Timeout, jatuh ke model lebih lemah | Timeout 90 detik tetap; pantau persentase jatuh ke flash-lite; rasio `custom` diturunkan otomatis di jalur flash-lite |
| Chromium headless berat di laptop 4 GB VRAM dan RAM sering penuh | Render lambat atau gagal | Ukur di fase 1; cache per beat; render hanya segmen ber-layer; opsi Skia bila perlu |
| Teks transkrip menyisipkan instruksi (prompt injection) | Layer berisi teks tak diinginkan | Transkrip hanya sebagai data; V12 mewajibkan teks layer berasal dari transkrip; skema membatasi kunci |
| Lisensi SFX dan font | Masalah hak cipta saat dipublikasi | Hanya aset berlisensi jelas; catat sumber di `assets/LICENSES.md` |
| Library menumpuk template mirip | Pilihan membingungkan | Indeks unik tanda tangan; arsip otomatis berdasarkan `replace_count` |
| Pekerjaan terlalu besar sekaligus | Tidak selesai | Fase dengan gate; primitif lanjutan ditunda ke fase 4 |

**Hal yang belum diverifikasi dan harus dicek agen sebelum mengerjakan**

1. Versi terbaru `crates/media/src/lib.rs` (lampiran saya masih versi kartu 560x840; log menyebut sudah full-screen).
2. Apakah `canvas_theme` sudah dibaca renderer pada versi terbaru.
3. Variabel `t` dan `n` tersedia untuk `scale`, `rotate`, dan `crop` pada versi FFmpeg yang terpasang di mesin pengguna.
4. Apakah Chromium atau Edge WebView sudah tersedia di mesin pengguna, dan bagaimana distribusinya dalam aplikasi desktop.

## 13. Preview live Editor (proxy + layer Flutter) dan kriteria performa

**Keputusan arsitektur (Nov 2026)**

Preview Motion di Editor **bukan** dua video bake berdampingan. Satu pane, toggle **Live | Bake**:

| Mode | Isi | Decoder |
| --- | --- | --- |
| **Live** | Proxy + layer Flutter `f(t)` | 1 (`VideoPlayerController` proxy) |
| **Bake** | MP4 hasil `prepare_motion_render` | 1 (player bake); proxy di-pause & **tidak di-mount** |

Tidak pernah mount dua pemutar bersamaan. FFmpeg hanya saat pengguna memilih Bake (atau Export).

```
Live:  Proxy ──► CameraSampler(f(t)) ──► Angle / Media-grid / Text / Caption
Bake:  MP4 bake saja (cek final)
                ▲
     EditorSceneSource(motion_spec + edit_spec) ── sama dengan export
```

### Lima gerbang penerimaan (wajib sebelum “performa beres”)

1. **Satu decoder.** Toggle Live | Bake; assertion manual: DevTools / task manager tidak membuka dua decoder saat scrub Live.
2. **Satu sumber data.** `EditorSceneSource`: pasangan `motion_spec` + `edit_spec` — bukan dua model independen. Export = `prepare_motion_render` membaca pasangan yang sama dari DB setelah PUT.
3. **Easing + kamera bersama.** `ease_value` Rust ↔ Dart; tes emas `ease_value_golden_parity_with_dart` + `ease_parity_test.dart` harus lulus keduanya.
4. **Transcript, grid, angle ikut sinkron.**
   - Angle → `edit_spec.reframe` + `locked` beat
   - Grid/media → `edit_spec.timeline_segments` + `locked`
   - Caption/transcript override → `edit_spec.captions` (+ stale bake)
   - Teks motion → `edit_spec.text_layout` + `motion_spec.editor_overlays` + `locked`
5. **Kriteria tes (bukan hanya daftar file):**

| Metrik | Target | Cara ukur |
| --- | --- | --- |
| Frame budget | ≤ 16,6 ms build+raster | `flutter run -d windows --profile` → DevTools Performance |
| Decoder aktif | 1 | Hanya satu `VideoPlayer` di tree (Live XOR Bake) |
| Auto FFmpeg saat edit | 0 | Network: tidak ada `POST …/preview-render` saat seret/ketik |
| Caption lookup | O(log n) | unit test binary search |
| Easing parity | Δ < 1e-9 | `cargo test ease_value_golden` + `flutter test ease_parity` |
| Uji beban | 50 klip / 10 gambar / 300 kata | proyek realistis di Editor |
| Paritas visual Bake | selisih font/AA kecil | bandingkan frame Live vs Bake pada `t` sama |

**Ukur ulang setelah perubahan:** catat frame time sebelum/sesudah di DevTools; jangan anggap bottleneck selesai tanpa angka.

**Command & undo**

- Snapshot `edit_spec` + `motion_spec` (`MotionEditCommandStack`, Ctrl+Z/Y).
- Revisi Gemini beat menolak `locked` (HTTP 409).

**Provider**

- Playhead: `ValueNotifier<int>` di luar Riverpod.
- Autosave debounce ~160–500 ms; jangan HTTP per frame.

**File kunci**

| Area | Path |
| --- | --- |
| Editor Live\|Bake | `app/lib/features/editor/screens/editor_screen.dart` |
| Sumber tunggal | `app/lib/core/motion/editor_scene_source.dart` |
| Easing bersama | `app/lib/core/motion/ease.dart` ↔ `crates/media/src/transform.rs` |
| Sampler kamera | `app/lib/core/motion/motion_camera_sampler.dart` |
| Undo + lock | `app/lib/core/motion/motion_edit_commands.dart` |
| Export/bake | `crates/pipeline/src/lib.rs` `prepare_motion_render` |

**Catatan batas**

- Preview Flutter adalah pendekatan. Person-matte / blur berat akurat hanya setelah Bake/Export.
- Chromium headless **tidak** dipakai; production = FFmpeg+libass.

### 13.9 Matriks paritas Live ↔ Bake ↔ Export

Tiga permukaan, kemiripan berbeda:

| | Cara kerja | vs Export |
| --- | --- | --- |
| **Live** | Flutter dari `motion_spec + edit_spec` (satu decoder + layer) | Mendekati; elemen perkiraan pakai lencana |
| **Bake** (Preview Motion) | `prepare_motion_render` + FFmpeg **`draft: true`** (resolusi ~⅔, matte ≤4s) | Paling dekat; bukan 100% |
| **Export** | **Jalur `prepare_motion_render` yang sama**, `draft: false`, resolusi penuh | Acuan |

Label UI: cukup **"Live"** sampai tes paritas frame lulus — jangan "sama dengan export".

| Elemen | Sumber data | Live (Flutter) | Akurasi |
| --- | --- | --- | --- |
| Angle / reframe, split, zoom, geser | `edit_spec.reframe`, `gaming_layout` | `Matrix4` per panel | Bisa persis |
| Beat kamera (ZOOM dll.) | `motion_spec.beats` | Tabel easing sama dengan export | Bisa persis |
| Hook / judul, teks motion | `motion_spec`, `text_layout` | Layer teks Flutter (font sama) | Hampir persis |
| Caption / transcript | `edit_spec.captions` | Layer Flutter | Hampir persis |
| Media / B-roll / grid | `timeline_segments.media` | Layer gambar/video | Bisa persis |
| SFX / audio | `timeline_segments.audio` | `audioplayers` | Perkiraan + lencana `sfx ≈` |
| Judul di belakang orang, media "behind" | Mask sidecar | Tidak bisa persis di Flutter | Perkiraan + lencana `behind ≈` |
| Efek berat (blur latar, filter) | `effects` | Perkiraan | Perkiraan + lencana `blur ≈` |

**Kebijakan bake idle (wajib)**

1. Live = tampilan utama saat edit; tidak ada `POST …/preview-render` pada tiap edit.
2. Setelah **idle ~9 detik** tanpa edit: bake draft di latar (`background: true`), tetap di Live, bisa dibatalkan jika ada edit baru (`_idleBakeGen` / `_motionRefreshQueued`).
3. Tombol Bake = cek final segera (boleh pindah pane Bake).
4. Export: flush `ClipEditController` dulu; render tanpa draft — hanya kualitas yang beda dari bake.

**Kriteria tes paritas**

1. Edit hook / transcript / angle / media → layar berubah, Network tanpa `preview-render`.
2. Tutup-buka klip → edit tetap.
3. Frame Live vs export pada t ≈ 1s, 5s, 10s — baris "bisa persis" ≈ Δ0; "perkiraan" dicatat.
4. Edit beruntun <1s → keduanya tersimpan (`GET /clips/{id}`).
5. Baru setelah (3) lulus: label boleh "Live · paritas OK".

**Prasyarat implementasi**

1. ~~Auto-bake mati; Live layer aktif.~~
2. ~~`ClipEditController` + invalidate `text-layout` setelah flush sukses.~~
3. ~~Bake idle 9s.~~
4. Server: patch per sub-kunci + tolak `edit_rev` lama (JSONB `||` masih risiko).
5. Tes paritas otomatis frame.
6. Idle bake cancel: `POST /clips/{id}/preview-render/cancel` menaikkan epoch; FFmpeg di-drop (`kill_on_drop`), bukan hanya diabaikan di klien.
