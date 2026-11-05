# ClipForge — Tambahan v4.1: Style Pack, Resep, dan Mesin Keberagaman

Tambahan untuk `Spec Motion Director v4`. Tidak menggantikan v4: skema beat, renderer, validator V01 sampai V13, dan tabel `motion_templates` tetap dipakai. Yang ditambah: cara menghasilkan keberagaman yang terkendali, dan cara menjaga gaya tetap satu "rumah" seperti mp4 contoh.

Hal yang belum diverifikasi ditandai (belum diuji). Penilaian gaya mp4 dibuat dari 19 frame (1 frame per detik), jadi durasi dan easing gerak belum diukur.

## 1. Mengapa hasilnya monoton (hipotesis, verifikasi di log)

| Kode | Hipotesis | Cara memeriksa |
| --- | --- | --- |
| H1 | mp4 atau satu "Style DNA" dikirim di setiap panggilan, sehingga menjadi jangkar tunggal dan semua keluaran meniru satu video | Lihat prompt yang benar-benar terkirim. Bila ada referensi gaya tetap di tiap panggilan, H1 kuat |
| H2 | Satu panggilan menghasilkan konsep dan komposisi sekaligus. Model memilih jawaban "aman rata-rata" | Bandingkan 10 klip: apakah `layers` dan `anim_in` hampir sama |
| H3 | v4 mengandalkan suhu 0,9 dan tiga contoh few-shot. Contoh menjadi cetakan, suhu tinggi tidak menjamin struktur berbeda | Ukur entropi tuple (bagian 6) pada 10 klip |
| H4 | Keberagaman hanya ditegakkan setelah fakta (V09 sampai V11). Validator menolak, tidak menciptakan variasi. Pengiriman 5 template terdekat per intent membuat library yang sudah ada makin sering dipilih | Hitung berapa kali beat diganti oleh V09 dan V10 |
| H5 | "Selalu membuat template baru" membuat library penuh template mirip. `signature` (hash struktur) tidak menangkap kemiripan visual | Bandingkan thumbnail template di library |
| H6 | Critic dari keluarga model yang sama punya selera yang sama dengan pembuat | Kalibrasi dengan penilaian manusia (bagian 5) |

## 2. Gaya mp4 sebagai Style Pack "Editorial Light"

Pengamatan dari frame (belum diukur geraknya):

| Elemen | Pengamatan |
| --- | --- |
| Latar interlude | Abu-putih dengan vinyet radial (terang di tengah, abu di tepi) |
| Judul kartu | Sans tebal hitam, huruf kapital, rata tengah, ukuran kecil sampai sedang |
| Label | Kapital merah dengan glow lembut, di atas tiap ikon |
| Ikon | Ikon datar berwarna (satu per kata kunci), muncul berurutan mengikuti kata |
| Penekanan | Lingkaran merah gambar tangan, zoom ke satu ikon besar, pill merah teks putih untuk angka atau durasi |
| Tokoh | B-roll monokrom berbutir dengan goresan |
| Kutipan | Serif italic putih di atas video yang di-blur, dengan blok label merah |
| Kilatan | Duotone merah-kuning pada video pembicara sebagai "hit" singkat |
| Ritme | Video pembicara penuh bergantian dengan interlude penuh layar. Satu elemen utama per beat. Urutan muncul bertahap |

Yang diambil dari mp4 hanyalah **token gaya dan tata bahasa gerak**. Jangan membawa aset (ikon, watermark, layout persis), karena itu karya pihak ketiga.

Token Style Pack (disimpan sebagai JSON, bukan video):

```json
{
  "id": "editorial_light", "version": 1,
  "palette": {"paper": "#EFEFEF", "ink": "#111111", "accent": "#E11D2E", "accent2": "#F5B800", "muted": "#6B6B6B"},
  "background": {"kind": "vignette_radial", "center": "paper", "edge": "#BDBDBD", "grain": 0.04},
  "fonts": {"title": "sans_black_caps", "label": "sans_bold_caps", "quote": "serif_italic"},
  "scale": {"title": 0.030, "label": 0.022, "quote": 0.034, "badge": 0.020},
  "motion": {"ease_default": "out_expo", "stagger_ms": [60, 110], "dur_ms": [260, 520], "max_simultaneous": 4},
  "rules": {"one_hero_per_beat": true, "icon_style": "flat_color", "emphasis": ["hand_circle", "underline", "zoom_hero"]}
}
```

Tambahkan 1 sampai 2 Style Pack turunan yang berbagi tata letak dan bahasa gerak, tetapi berbeda palet dan huruf (misalnya "Editorial Dark" dengan aksen amber, atau "Paper Calm" dengan serif). Gemini memilih pack menurut mood klip. Keberagaman datang dari pack, bukan dari mengubah gaya setiap kali.

## 3. Tiga lapisan template

| Lapisan | Berubah | Pembuat |
| --- | --- | --- |
| Style Pack | Jarang (per proyek atau mood) | Kode dan data tetap |
| Tata bahasa koreografi (family + axes) | Tiap beat | Sampler kode dan Gemini |
| Konten | Tiap kalimat | Gemini dari ucapan, divalidasi V12 |

Template = `family + params + slot`. Family adalah jenis komposisi, params adalah nilai sumbu yang dipilih, slot adalah tempat konten.

**Family v1 (dari mp4)**

| ID | Isi |
| --- | --- |
| F1 `portrait_broll_duotone` | B-roll tokoh monokrom berbutir untuk menyebut seseorang |
| F2 `quote_serif_over_blur` | Kutipan serif italic di atas video blur, dengan blok label |
| F3 `interlude_icon_row` | Kartu judul, deretan ikon dengan label, muncul bertahap |
| F4 `icon_hero_zoom` | Satu ikon besar, label di atasnya, zoom masuk |
| F5 `hand_circle_emphasis` | Lingkaran atau garis bawah gambar tangan pada ikon atau kata |
| F6 `badge_pills` | Pill angka atau durasi di bawah elemen |
| F7 `duotone_flash_hit` | Kilatan duotone singkat pada video pembicara |
| F8 `vignette_title_card` | Kartu judul bersih dengan vinyet |

**Sumbu variasi (axes)**

| Sumbu | Nilai contoh |
| --- | --- |
| `layout` | row, grid2x2, arc, stack, diagonal |
| `reveal` | stagger_ltr, stagger_rtl, cascade_down, pop_all, word_synced |
| `emphasis` | hand_circle, underline, box, glow, zoom_hero |
| `camera` | push_in, pull_out, drift, hold |
| `transition` | wipe_up, mask_circle, blur_swap, flash_cut, push |
| `background` | vignette_light, paper_grain, graphite |
| `accent` | accent atau accent2 dari pack |

Sebagai gambaran besar ruangnya: 8 family kali 5 layout kali 5 reveal kali 5 emphasis kali 4 camera = 4.000 kombinasi, belum termasuk konten. Dengan ruang sebesar itu tidak perlu membuat template baru untuk setiap klip.

## 4. Pipeline v4.1

| Tahap | Pelaku | Isi |
| --- | --- | --- |
| S0 Fakta lokal | Kode | Energi suara dari `source_signals`, scene cut, kotak wajah (detektor lokal atau perkiraan Gemini, belum diuji), kata kunci, angka. Dikirim sebagai JSON bersama proxy 360p tanpa audio |
| S1 Sampler batasan | Kode | Pilih Style Pack menurut mood dan riwayat. Untuk tiap beat non-plain buat "kartu batasan" (family, layout, reveal, emphasis, camera) secara acak berbobot, dengan eksklusi kartu pada K klip terakhir (usulan K=5) dan pada beat sebelumnya. Seed dari `clip_id` |
| S2 Konsep | Gemini | Untuk tiap beat, tiga konsep singkat yang berbeda (1 sampai 2 kalimat, family, kata fokus). Kartu batasan wajib kecuali Gemini menolak dengan alasan (maks 1 beat per klip) |
| S3 Seleksi | Kode | Skor = kecocokan intent dan ketersediaan ikon + jarak dari riwayat (MMR) + kecocokan kurva energi. Pilih satu konsep per beat |
| S4 Komposisi | Gemini | Ubah konsep terpilih menjadi resep (family, params, slot, dan layer bila perlu) sesuai skema. Suhu rendah (usulan 0,3 sampai 0,5) agar patuh |
| S5 Validator dan asset resolver | Kode | V01 sampai V13 ditambah V14 (teks tidak menutup wajah), V15 (kontras teks minimal 4,5:1), V16 (ikon hanya dari set berlisensi) |
| S6 Runtime | Kode | HTML/JS, semua visual fungsi waktu `t`. Preview 540p di app, export 1080p lewat frame dan FFmpeg |
| S7 Pemeriksa frame | Kode | Dari frame yang dirender: teks keluar canvas, tumpang tindih, kontras, wajah tertutup, kepadatan gerak per detik |
| S8 Critic | Gemini | Satu contact sheet (6 sampai 8 frame) ditambah metrik S7. Rubrik 5 butir. Patch hanya beat yang skornya di bawah ambang, maksimal satu putaran |

Dua prinsip: kreativitas disuntik **sebelum** generasi (S1, S2), bukan hanya ditolak sesudahnya. Konsep dibuat pendek dan beragam, lalu komposisi dibuat patuh dan deterministik.

Critic hanya dipakai bila terbukti selaras dengan penilaian manusia. Kalibrasi: nilai 30 klip secara manual (1 sampai 5), bandingkan dengan skor critic. Bila korelasi rendah (usulan di bawah 0,5), kurangi critic ke metrik kode saja.

Prompt tidak boleh memuat mp4 acuan. Style Pack berbentuk token. Bila memakai contoh visual, rotasi dari beberapa jangkar dengan tata letak berbeda.

## 5. Library dan promosi

| Status | Arti |
| --- | --- |
| `candidate` | Dibuat otomatis, kedaluwarsa 14 hari (usulan) bila tidak dipakai atau disimpan |
| `saved` | Disimpan user, atau dipertahankan saat review |
| `favorite` | Sering dipertahankan |
| `archived` | Sering diganti atau dibuang |

Aturan:

1. Family baru hanya bila tidak ada yang cocok, maksimal satu per klip, dan harus lolos validator serta ambang kemiripan terhadap library.
2. Kemiripan: `signature` struktural ditambah perceptual hash atau embedding thumbnail. `signature` saja tidak cukup (H5).
3. Pemilihan dari library memakai bandit (epsilon-greedy atau Thompson), reward = `keep_count` dikurangi `replace_count`, dengan eksplorasi sekitar 30% (usulan). Library tidak boleh selalu mengirim 5 template terdekat.
4. Mutasi: dari template `favorite`, ubah satu atau dua sumbu untuk membuat `candidate` baru, bukan membuat dari nol.
5. Simpan resep dan slot, tidak pernah teks klip (aturan v4 tetap).

## 6. Metrik keberagaman dan pengujian

| Metrik | Cara hitung | Target awal (usulan, ukur baseline v4 dulu) |
| --- | --- | --- |
| Entropi tuple | Entropi Shannon dari (family, layout, reveal, emphasis, camera) per 10 klip | Lebih tinggi dari baseline v4 |
| Pengulangan lintas klip | Proporsi tuple sama pada dua klip berurutan | 20% atau kurang |
| Jarak visual dalam klip | Rata-rata jarak perceptual hash antar beat | Di atas ambang yang ditentukan dari data |
| Penilaian manusia | 30 klip, skala 1 sampai 5: elegan, variatif, sesuai gaya mp4 | Rata-rata 4 atau lebih |
| A/B | v4 melawan v4.1 pada klip yang sama | v4.1 lebih tinggi pada variatif tanpa turun pada elegan |

Tes unit: sampler tidak mengulang kartu dalam jendela K, seed deterministik, V14 sampai V16 menangkap kasus uji (teks menutup wajah, kontras rendah, ikon tak berlisensi), library menolak `candidate` yang terlalu mirip.

## 7. Perubahan pada spec v4

| Bagian v4 | Perubahan |
| --- | --- |
| 3 Skema | Tambah `family`, `axes`, `slots`, `constraint_card` pada beat. Tambah `style_pack_id` pada plan |
| 4 Prompt | Dua tahap (konsep dan komposisi). Hapus referensi mp4 dari prompt. Kirim token Style Pack. Kartu batasan dari sampler |
| 6 Validator | Tambah V14, V15, V16 |
| 7 Library | Tambah status `candidate`, bandit, kemiripan visual, mutasi |
| 9 Tes | Tambah metrik keberagaman dan kalibrasi critic |

## 8. Risiko dan yang belum diverifikasi

1. Kemampuan Gemini membaca posisi wajah dari proxy 360p belum diuji. Alternatif: detektor wajah lokal ringan.
2. Dua tahap menambah latensi dan biaya. Ukur sebelum menjadikannya bawaan. Cache hasil tahap konsep per klip.
3. Critic visual bisa menjadi derau. Pakai hanya bila terkalibrasi.
4. Lisensi ikon. Dari hasil pencarian: Fluent Emoji berlisensi MIT dan Noto Emoji Apache 2.0 atau OFL, keduanya tanpa kewajiban atribusi per item (perlu menyertakan pemberitahuan lisensi). Twemoji berlisensi CC BY 4.0 (perlu atribusi). OpenMoji berlisensi CC BY-SA 4.0 (berbagi-serupa). Repositori "Animated Fluent Emojis" disebut hanya untuk pemakaian pribadi. Verifikasi lisensi di repositori masing-masing sebelum dibundel.
5. mp4 contoh adalah karya pihak ketiga. Hanya token gaya yang dipakai.
6. Kinerja WebView untuk preview 540p di Windows belum diukur.
