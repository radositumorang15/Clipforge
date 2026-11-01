# DESIGN.md: ClipForge Design System

Dokumen ini adalah satu-satunya sumber kebenaran untuk tampilan dan perilaku UI ClipForge (Flutter, desktop dan HP). Semua layar, komponen, dan kode UI harus mengikuti token di sini. Warna, ukuran, atau font yang ditulis langsung (hardcode) di widget dianggap bug.

Dokumen ini melengkapi PRD bagian 12 (UI/UX) dan bagian 16 (editor dan referensi UI). Bila ada konflik soal perilaku fitur, PRD yang menang. Bila konflik soal tampilan, dokumen ini yang menang.

---

## 1. Prinsip desain

1. **Gelap dan fokus ke video.** Antarmuka berwarna netral gelap supaya warna video dan preview menjadi hal paling terang di layar. Warna aksen dipakai hemat dan selalu bermakna.
2. **Satu keputusan per klip dalam 30 detik.** Setiap layar Review dan Editor dirancang agar aksi utama (Approve, Tolak, Trim) terlihat tanpa menggulir.
3. **Warna adalah bahasa.** Satu warna selalu berarti hal yang sama di seluruh aplikasi: warna trek di timeline, warna sinyal skor, dan warna status pipeline memakai palet yang sama (bagian 3.4 dan 3.5).
4. **Satu basis kode, dua cara pakai.** HP adalah klien ringan (review, edit cepat, impor dari galeri). Desktop adalah tempat kerja utama (layout multi-panel, keyboard). Komponennya sama, hanya komposisinya berbeda (bagian 6).
5. **Bisa dipercaya.** Setiap skor AI selalu disertai alasan. Aksi destruktif selalu bisa dibatalkan. Kegagalan selalu menyebut tahap yang gagal dan tombol coba lagi.
6. **Dapat diakses.** Kontras minimal WCAG AA, target sentuh 48 dp di HP, navigasi keyboard penuh di desktop, dan warna tidak pernah menjadi satu-satunya pembawa makna.

---

## 2. Referensi gambar: yang diambil dan yang tidak

Empat gambar referensi menunjukkan aplikasi editor video seluler bertema gelap. Yang kita ambil adalah pola dan suasananya. Aset dan nama merek mereka tidak disalin (sesuai PRD bagian 16).

| Pola di referensi | Kita pakai sebagai |
| --- | --- |
| Latar hampir hitam dengan permukaan abu gelap bertingkat | Skala permukaan `bg`, `surface`, `surface-raised`, `surface-high` (3.1) |
| Aksen mint/teal pada kartu folder | Warna merek utama `brand` (#2FD3B7) |
| Trek timeline berwarna: ungu (musik), hijau (teks), pink (filter), biru (voice over) | Warna trek dan warna sinyal skor (3.4, 3.5) |
| Klip utama berbingkai kuning dengan handle berpanah di kedua ujung | Handle trim kuning `selection` (#F6C214) |
| Penanda berbentuk belah ketupat di bawah klip | Titik snap ke batas kata dan kalimat |
| Playhead putih dengan label waktu di ruler | Playhead dan chip waktu (4.8) |
| Bilah tab bawah dengan ikon dan label (Cut, Text, Music, Sticker, Filter, Adjust) | Bilah alat editor enam tab: Format, Audio, Text, Effects, Overlay, Captions (5.4) |
| Panel "Typography": tombol X di kiri, judul di tengah, centang di kanan, baris label dan kontrol | Pola panel alat (4.9) |
| Kontrol segmen (Align, Case) dan dropdown font | Komponen `SegmentedControl` dan `SelectField` (4.4) |
| Layar beranda: sapaan, banner dengan kolom cari, ikon aksi cepat bulat, folder, daftar proyek, tombol tambah (+) di tengah bilah bawah | Layar Library dan Studio (5.1) |
| Tipografi geometris bersih (grotesk) | Geist (3.7) |

Dua hal yang sengaja berbeda dari referensi:

- **Teks pada blok warna memakai warna gelap, bukan putih.** Putih di atas hijau trek hanya berkontras 2,6:1, di bawah batas AA. Teks gelap `on-accent` (#0C0C0C) memberi 5,4:1 sampai 11,8:1 di semua warna trek.
- **Banner dan ilustrasi dibuat sendiri.** Banner beranda memakai gradien dari palet kita (mint, ungu, pink), bukan gambar abstrak dari referensi.

---

## 3. Token dasar

Semua nilai di bawah adalah token. Nama token dipakai di kode (bagian 8), bukan nilai hex.

### 3.1 Warna netral (permukaan dan teks)

Tema default dan satu-satunya untuk MVP adalah gelap. Editor video memerlukan lingkungan netral agar warna klip dinilai dengan benar. Tema terang masuk daftar v2.

Elevasi dinyatakan dengan **tingkat permukaan yang lebih terang**, bukan bayangan. Makin tinggi objek, makin terang permukaannya.

| Token | Hex | Pemakaian |
| --- | --- | --- |
| `bg` | `#0C0C0C` | Latar aplikasi, area di balik timeline dan bilah navigasi |
| `surface` | `#141414` | Kartu, panel, sheet, area timeline |
| `surface-raised` | `#1E1E1E` | Field input, kartu di dalam panel, baris terpilih |
| `surface-high` | `#292929` | Tombol sekunder, chip, tab aktif, menu |
| `fill-chip` | `#313131` | Latar ikon aksi bulat, chip tidak aktif |
| `border` | `#2A2A2A` | Garis pemisah dan bingkai kartu (dekoratif) |
| `border-strong` | `#6E6E6E` | Bingkai kontrol yang tidak punya isian (kontras 3:1) |
| `text-primary` | `#F5F5F5` | Judul dan teks utama (kontras 16,9:1 di `surface`) |
| `text-secondary` | `#A3A3A3` | Teks pendukung, label (7,3:1) |
| `text-tertiary` | `#8A8A8A` | Placeholder, keterangan kecil (5,3:1) |
| `text-disabled` | `#5A5A5A` | Hanya untuk elemen nonaktif |
| `on-accent` | `#0C0C0C` | Teks dan ikon di atas warna aksen terang |
| `scrim` | `#000000` pada 60% | Latar di balik dialog dan sheet modal |

### 3.2 Warna aksen

| Token | Hex | Arti | Kontras di `surface` |
| --- | --- | --- | --- |
| `brand` | `#2FD3B7` | Aksi utama, tombol primer, fokus, progres, skor total | 9,8:1 |
| `brand-pressed` | `#26B59C` | Tombol primer saat ditekan | - |
| `brand-container` | `#0F3B34` | Latar lembut untuk status aktif atau terpilih bernuansa brand | - |
| `selection` | `#F6C214` | Seleksi klip, handle trim, kata terpilih di transkrip | 11,1:1 |

Aturan pemakaian: di satu layar, `brand` hanya untuk satu aksi utama dan indikator progres. Jangan mewarnai banyak elemen sekaligus dengan `brand`.

### 3.3 Warna semantik (status)

| Token | Hex | Pemakaian |
| --- | --- | --- |
| `success` | `#22B866` | Job selesai, upload berhasil, pengecekan lulus |
| `warning` | `#F6C214` | Peringatan, VRAM mepet, pengecekan dengan catatan |
| `error` | `#FF5C5C` | Job gagal, validasi gagal, pengecekan gagal |
| `info` | `#169DDF` | Informasi netral, tautan, tips |

Setiap status selalu disertai ikon dan teks, tidak hanya warna.

### 3.4 Warna trek timeline dan editor

Warna trek berasal langsung dari referensi (disetel agar lolos kontras). Dipakai di timeline editor, tab alat, dan ikon fitur yang sama.

| Token | Hex | Trek atau fitur | Tab editor |
| --- | --- | --- | --- |
| `track-video` | `#F6C214` (bingkai) | Klip video utama | (trim) |
| `track-audio` | `#A27CF4` | Musik dan efek suara | Audio |
| `track-text` | `#22B866` | Hook headline dan teks | Text |
| `track-effect` | `#F2456C` | Filter dan preset warna | Effects |
| `track-voice` | `#169DDF` | Voice over dan audio enhancement | Audio |
| `track-caption` | `#2FD3B7` | Caption per kata | Captions |
| `track-overlay` | `#E08A3C` | Watermark, timer bar, intro dan outro | Overlay |

Blok trek memakai latar warna penuh, teks `on-accent`, tinggi 40 dp di HP dan 32 dp di desktop, radius 8, dan pola garis diagonal tipis (opasitas 12%) untuk membedakannya dari tombol.

### 3.5 Warna sinyal skor

Bar skor kecil di kartu kandidat (PRD bagian 12) memakai warna yang sama dengan bahasa trek supaya pengguna belajar satu palet.

| Sinyal | Token | Hex |
| --- | --- | --- |
| Skor total | `brand` | `#2FD3B7` |
| Hook | `selection` | `#F6C214` |
| Punchline | `track-effect` | `#F2456C` |
| Climax | `track-audio` | `#A27CF4` |
| Standalone | `track-voice` | `#169DDF` |
| Event audio (tawa, sorak) | `track-text` | `#22B866` |
| Visual | `track-overlay` | `#E08A3C` |

### 3.6 Gradien banner

Hanya untuk banner beranda dan kartu kosong: gradien linear 135 derajat dari `#0F9183` ke `#A27CF4` ke `#F2456C` dengan lapisan gelap 35% di atasnya agar teks putih terbaca.

### 3.7 Tipografi

Font: **Geist** untuk antarmuka dan **Geist Mono** untuk kode waktu dan angka. Geist berlisensi open source (OFL); konfirmasi lisensi saat setup. Font dibundel di aset aplikasi (aplikasi berjalan lokal, tidak bergantung pada Google Fonts). Cadangan: Inter, lalu font sistem.

| Gaya | Ukuran / tinggi baris | Bobot | Pemakaian |
| --- | --- | --- | --- |
| `display` | 32 / 40 | 600 | Banner beranda, judul layar kosong |
| `headline` | 24 / 32 | 600 | Judul layar |
| `title` | 18 / 24 | 600 | Judul panel dan kartu |
| `body` | 14 / 20 | 400 | Teks isi, transkrip |
| `body-strong` | 14 / 20 | 600 | Penekanan dalam teks |
| `label` | 12 / 16 | 500 | Label tombol, chip, tab |
| `caption` | 11 / 14 | 400 | Keterangan, metadata |
| `timecode` | 13 / 16 | 500, Geist Mono, angka tabular | Waktu 00:14 / 01:54, durasi klip |

Aturan: maksimal tiga ukuran berbeda dalam satu panel. Teks tidak boleh lebih kecil dari 11 dp. Aplikasi harus tetap rapi pada skala teks sistem sampai 130%.

### 3.8 Spasi, radius, ukuran

Grid dasar 4 dp.

| Token | Nilai |
| --- | --- |
| `space-1` sampai `space-10` | 4, 8, 12, 16, 20, 24, 32, 40, 48, 64 |
| `radius-xs` | 6 (handle trim, tag kecil) |
| `radius-sm` | 8 (blok trek, chip persegi) |
| `radius-md` | 12 (field, tombol, kartu kecil) |
| `radius-lg` | 16 (kartu, panel) |
| `radius-xl` | 24 (sheet, banner) |
| `radius-pill` | 999 (chip, tombol aksi bulat, tombol tambah) |

Ukuran minimal target interaktif:

| Platform | Minimal |
| --- | --- |
| HP (sentuh) | 48 x 48 dp |
| Desktop (pointer) | 36 x 36 dp, jarak antar target minimal 8 dp |

Ukuran ikon: 20 dp (padat, desktop), 24 dp (default), 32 dp (tombol aksi cepat). Gaya ikon: outline, ujung membulat, tebal garis 1,5 sampai 2 dp, satu keluarga ikon saja untuk seluruh aplikasi (pilih satu paket di Fase 0, misalnya Lucide atau Material Symbols Rounded, jangan dicampur).

### 3.9 Gerak

| Token | Durasi | Pemakaian |
| --- | --- | --- |
| `motion-fast` | 120 ms | Hover, tekan, toggle |
| `motion-base` | 200 ms | Buka tutup panel, pergantian tab |
| `motion-slow` | 320 ms | Sheet, transisi layar, kartu masuk |

Kurva default `easeOutCubic` untuk masuk dan `easeInCubic` untuk keluar. Hormati pengaturan "kurangi gerakan" sistem: bila aktif, ganti animasi geser dengan fade 120 ms. Playhead dan scrubbing tidak pernah dianimasikan dengan easing, harus mengikuti jari atau kursor secara langsung.

---

## 4. Komponen

Setiap komponen punya status: default, hover (desktop), pressed, focused, disabled, dan bila relevan loading dan error.

### 4.1 Tombol

| Varian | Latar | Teks | Pemakaian |
| --- | --- | --- | --- |
| Primer | `brand` | `on-accent` | Satu per layar: Approve, Mulai Render, Upload |
| Sekunder | `surface-high` | `text-primary` | Aksi pendukung |
| Teks | transparan | `brand` | Aksi tersier, tautan |
| Destruktif | `error` pada 16% latar, teks `error` | - | Tolak, Hapus (selalu dengan undo atau konfirmasi) |
| Aksi bulat | `fill-chip` | `text-primary` | Ikon aksi cepat dengan label di bawah (Impor, URL, Galeri, Caption, AutoCut) |
| Tambah (FAB tengah) | `text-primary` (putih) | `bg` | Tombol + di bilah bawah HP untuk proyek baru, seperti di referensi |

Tinggi tombol: 48 (HP), 40 (desktop). Radius `radius-md`, kecuali aksi bulat dan tombol tambah (`radius-pill`).

### 4.2 Chip dan tag

Tinggi 32 dp, radius pill. Chip aktif memakai `brand-container` dengan teks `brand`. Tag status (Selesai, Gagal, Antre) memakai warna semantik pada 16% latar, ikon kecil, dan teks.

### 4.3 Kolom cari dan input teks

Latar `surface-raised`, radius `radius-md`, tinggi 48 (HP) atau 40 (desktop), label di atas bukan di dalam. Fokus: bingkai 2 dp `brand`. Error: bingkai `error` plus pesan di bawah dengan ikon. Kolom cari di banner beranda berlatar putih dengan teks gelap, seperti referensi.

### 4.4 Kontrol pilihan

- **SegmentedControl** (Align, Case, rasio 9:16 / 1:1 / 16:9, mode crop): wadah `surface-raised`, segmen aktif `surface-high` dengan teks `text-primary`, segmen tidak aktif `text-secondary`.
- **SelectField** (font, preset, bahasa): tampilan seperti input dengan panah bawah. Desktop membuka menu, HP membuka bottom sheet.
- **Switch**: aktif `brand`, tidak aktif `surface-high`.
- **Slider**: jalur `surface-high`, bagian terisi `brand`, jempol putih 20 dp (area sentuh 48 dp).
- **Swatch warna**: bulatan 40 dp, bingkai putih 2 dp saat terpilih.

### 4.5 Kartu

| Kartu | Isi | Catatan |
| --- | --- | --- |
| Folder/Proyek | Ikon folder `brand` (versi gambar kita sendiri), nama, jumlah item | Kartu horizontal bisa digulir di HP, grid di desktop |
| Baris proyek | Thumbnail 64 x 64, judul, tanggal, ukuran, menu tiga titik | Seperti daftar "Projects" di referensi |
| Kandidat klip | Thumbnail 9:16, rentang waktu dan durasi, skor total, hook headline, alasan satu kalimat, bar skor per sinyal (3.5) | Komponen terpenting di aplikasi |
| Kartu pipeline | Nama tahap, status, persen, model yang dipakai, tombol Batal, detail yang bisa dibuka | Empat kartu: Ingest, Transkripsi, Analisis hook, Render |
| Kartu antrean upload | Thumbnail, judul, platform, privasi, waktu terbit, status | Di layar Jadwal |

Kartu memakai `surface`, radius `radius-lg`, padding 16, tanpa bayangan. Kartu yang bisa diklik mendapat peningkatan ke `surface-raised` saat hover dan bingkai `brand` saat dipilih.

### 4.6 Bar skor

Tinggi 4 dp, radius pill, jalur `surface-high`, isian berwarna sinyal. Di sampingnya angka `caption` (mis. 0,82). Bar boleh dikelompokkan empat sampai tujuh buah. Bila ruang sempit (kartu HP), tampilkan tiga sinyal teratas dan sisanya di balik tombol "Detail".

### 4.7 Progres dan status job

Bar linear untuk tahap berdurasi panjang, lingkaran kecil untuk tindakan sebentar. Warna isian `brand`, jalur `surface-high`. Job gagal: ikon `error`, nama tahap yang gagal, pesan error ringkas, tombol "Coba lagi" (PRD bagian 12).

### 4.8 Timeline

Inti editor. Mengikuti anatomi referensi.

| Bagian | Spesifikasi |
| --- | --- |
| Ruler | Tinggi 24 dp, label `timecode` tiap 5 detik (menyesuaikan zoom), garis kecil di antaranya, warna `text-tertiary` |
| Trek utama (video) | Strip thumbnail frame, bingkai `selection` 2 dp, radius 8 |
| Handle trim | Lebar 14 dp (area sentuh 48 dp), latar `selection`, ikon panah `<` dan `>` berwarna `on-accent`, radius `radius-xs` |
| Titik snap | Belah ketupat 6 dp berwarna `text-tertiary` di bawah klip pada batas kata dan kalimat. Handle menempel (snap) ke titik ini |
| Trek lain | Blok berwarna sesuai 3.4, tinggi 40 (HP) atau 32 (desktop), jarak antar trek 8 dp |
| Playhead | Garis putih 2 dp setinggi seluruh timeline, di atasnya chip putih berisi waktu (teks `bg`, `timecode`) |
| Zoom | HP: cubit dua jari. Desktop: Ctrl + roda mouse atau slider zoom |
| Kontrol putar | Play, waktu sekarang / total, undo, redo, layar penuh, tersusun seperti di referensi |

### 4.9 Panel alat (pola "Typography")

Pola dari referensi dipakai untuk semua alat editor.

- **HP:** bottom sheet yang menggantikan area timeline, preview tetap terlihat di atas. Header: tombol X (batal) di kiri, judul di tengah, tombol centang (terapkan) di kanan. Isi: baris label di kiri, kontrol di kanan, jarak antar baris 12 dp.
- **Desktop:** panel inspektor tetap di sisi kanan. Perubahan langsung diterapkan ke preview (tanpa X dan centang), dengan tombol "Reset" dan "Urungkan" di header.

### 4.10 Navigasi

| Ukuran jendela | Navigasi |
| --- | --- |
| Compact (HP) | Bilah bawah: Beranda, Template/Studio, tombol tambah (+) di tengah, Jadwal, Profil/Pengaturan. Tinggi 64 dp + area aman |
| Medium (tablet, jendela sempit) | Rail samping 80 dp berisi ikon dan label pendek |
| Expanded dan Large (desktop) | Sidebar 240 dp dengan label penuh, bisa dilipat menjadi rail |

Item aktif memakai ikon dan label `text-primary` dengan indikator `brand`. Item tidak aktif memakai `text-secondary`.

### 4.11 Dialog, sheet, snackbar

- Dialog dan sheet memakai `surface-raised`, `radius-xl`, di atas `scrim`. Maksimal dua tombol, aksi utama di kanan.
- Snackbar "Dibatalkan? Urungkan" muncul 6 detik setelah Approve, Tolak, atau Hapus. Posisinya di atas bilah navigasi (HP) atau di kiri bawah (desktop).
- Konfirmasi hanya untuk aksi yang tidak bisa diurungkan (mis. hapus proyek permanen).

### 4.12 Keadaan kosong, memuat, dan error

- **Kosong:** ikon besar `text-tertiary`, judul `title`, satu kalimat penjelasan, satu tombol primer (mis. "Impor video pertama").
- **Memuat:** kerangka (skeleton) dengan shimmer 1,2 detik pada `surface-raised`. Jangan memakai spinner penuh layar untuk daftar.
- **Error:** ikon `error`, tahap atau sumber masalah, pesan, tombol "Coba lagi", dan tautan ke halaman Kesehatan sistem bila terkait model atau GPU.

---

## 5. Layar dan komposisinya

### 5.1 Library dan Studio (beranda)

Urutan dari atas, sama di semua ukuran:

1. Sapaan dan akun, ikon notifikasi.
2. Banner gradien (3.6) dengan judul dan kolom cari proyek atau template.
3. Baris aksi cepat bulat: Impor file, Dari URL, Galeri (HP), Caption, Auto Clip.
4. Folder (kartu horizontal).
5. Daftar proyek dengan ukuran dan tanggal.

Di desktop, banner dan aksi cepat berada di kolom kiri, daftar proyek di kolom kanan, atau grid kartu proyek bila lebar cukup.

Layar Studio (setelah memilih sumber) berisi formulir opsi: bahasa ucapan, resolusi, mode, rasio, jumlah klip, mode crop, platform tujuan (FR-41, FR-42). Tombol primer "Mulai" tetap terlihat di bawah (HP) atau di pojok kanan atas (desktop). Setelah dimulai, layar menampilkan empat kartu pipeline.

### 5.2 Review

Layar terpenting. Targetnya satu keputusan per klip dalam 30 detik.

**HP (compact), satu kolom:**

```text
+-------------------------+
| < Klip 1 dari 8      [i] |
|  [ preview 9:16 + crop ] |
|  00:14 / 00:54  [play]   |
|  timeline trim + snap    |
|  Skor 0,86  [bar skor]   |
|  Alasan: satu kalimat    |
|  Hook headline (edit)    |
|  Judul / deskripsi / tag |
| [ Tolak ]   [ Approve ]  |
+-------------------------+
```

Pergantian klip dengan geser horizontal pada kartu kandidat (bukan di timeline, agar tidak bentrok dengan gulir timeline). Geser kanan = Approve, geser kiri = Tolak, keduanya dengan snackbar urungkan.

**Desktop medium (dua panel):** kiri daftar kandidat terurut skor (lebar 320 dp), kanan preview dan timeline di atas, panel judul dan deskripsi di bawah.

**Desktop expanded dan large (tiga panel):**

```text
+----------+----------------------+-------------+
| Kandidat | Preview 9:16 + crop  | Inspektor   |
| (daftar  | kontrol putar        | judul, desk,|
| berskor) |----------------------| hashtag,    |
|          | Timeline trim + snap | skor sinyal |
+----------+----------------------+-------------+
|        [ Tolak ]  [ Approve ]  [ Mulai Render ]  |
+--------------------------------------------------+
```

### 5.3 Pipeline dan Media Vault

Pipeline: empat kartu (Ingest, Transkripsi, Analisis hook, Render). HP menyusunnya vertikal, desktop dua kolom kali dua atau empat sejajar. Media Vault: daftar proyek dengan ID, di dalamnya sumber, ringkasan pipeline, dan kartu klip. Graf node ditunda ke v2 (FR-45).

### 5.4 Editor per klip (enam tab)

Tab: Format, Audio, Text, Effects, Overlay, Captions (PRD bagian 16). Tab memakai ikon berwarna sesuai 3.4 saat aktif.

**HP:**

```text
+-------------------------+
| < Judul klip  1080p  [share] |
|  [ preview ]             |
|  00:14 / 00:54 undo redo |
|  ruler                   |
|  trek video (kuning)     |
|  trek audio  trek text   |
|  trek efek   trek voice  |
+-------------------------+
| Format Audio Text Effects Overlay Captions |
+-------------------------+
```

Memilih tab membuka panel alat (4.9) sebagai bottom sheet. Bila enam tab tidak muat pada layar sempit, bilah dapat digulir horizontal.

**Desktop:**

```text
+------+----------------------------+-----------+
| Tab  |        Preview             | Inspektor |
| alat |   kontrol putar            | (panel    |
| (vert)|---------------------------| alat aktif|
|      | Timeline multi-trek        |  + Reset) |
+------+----------------------------+-----------+
```

Tab alat tersusun vertikal di kiri sebagai rail ikon. Inspektor kanan menampilkan panel alat yang aktif.

### 5.5 Jadwal, Analytics, Pengaturan

- **Jadwal:** daftar antrean (kartu antrean upload), filter status lewat chip, pemilih privasi dan waktu terbit.
- **Analytics:** tabel klip dengan views, retensi, subscribers gained. Di HP tabel berubah menjadi daftar kartu. Saran dari feedback loop selalu menampilkan ketidakpastiannya (rentang, bukan angka tunggal).
- **Pengaturan:** daftar grup (Akun, LLM, Folder kerja, Batas VRAM, Bobot scoring, Kesehatan sistem). Halaman Kesehatan sistem menampilkan tiap pengecekan `doctor` sebagai lulus (`success`), peringatan (`warning`), atau gagal (`error`) beserta cara memperbaikinya.

---

## 6. Responsif

Memakai kelas ukuran jendela ala Material 3. Satu basis kode Flutter, satu pohon widget, layout dipilih oleh lebar jendela, bukan oleh platform.

| Kelas | Lebar | Perangkat tipikal | Navigasi | Kolom konten |
| --- | --- | --- | --- | --- |
| `compact` | < 600 dp | HP | Bilah bawah | 1 |
| `medium` | 600 sampai 839 dp | Tablet, jendela desktop sempit | Rail | 1 sampai 2 |
| `expanded` | 840 sampai 1199 dp | Laptop | Sidebar | 2 |
| `large` | 1200 dp ke atas | Monitor | Sidebar | 3 (Review, Editor) |

Aturan responsif:

1. **Komposisi berubah, komponen tidak.** Kartu kandidat di HP dan desktop adalah widget yang sama dengan parameter kepadatan berbeda.
2. **Lebar konten dibatasi.** Teks bacaan dan formulir maksimal 720 dp. Daftar dan grid boleh melebar.
3. **Preview 9:16 tidak pernah ditarik melebar.** Ia dipusatkan dengan tinggi maksimal sesuai ruang, latar sekitarnya `bg`.
4. **Layar landscape HP** memakai layout `medium` untuk Review dan Editor: preview di kiri, timeline dan panel di kanan.
5. **Area aman.** Hormati inset notch, bilah gestur, dan bilah status di semua sisi.
6. **Kepadatan.** Desktop memakai kontrol 40 dp dan jarak 8 sampai 12 dp. HP memakai kontrol 48 dp dan jarak 12 sampai 16 dp.
7. **Input.** Desktop wajib mendukung keyboard dan hover. HP mendukung gestur. Tidak ada fungsi yang hanya bisa dicapai lewat hover atau lewat gestur tanpa alternatif tombol.

### Pintasan keyboard (desktop)

Usulan awal, selaraskan dengan PRD sebelum dikunci.

| Tombol | Aksi |
| --- | --- |
| Spasi | Putar atau jeda |
| Panah kiri atau kanan | Mundur atau maju satu kata |
| Shift + panah kiri atau kanan | Mundur atau maju satu kalimat |
| Panah atas atau bawah | Kandidat sebelumnya atau berikutnya |
| I dan O | Tetapkan awal dan akhir klip |
| A | Approve |
| R | Tolak |
| Ctrl + Z dan Ctrl + Shift + Z | Urungkan dan ulangi |
| Ctrl + Enter | Mulai Render |

Tampilkan pintasan di tooltip tombol terkait dan di dialog bantuan (tombol `?`).

---

## 7. Aksesibilitas

- **Kontras:** teks normal minimal 4,5:1, teks besar dan ikon fungsional minimal 3:1. Token di bagian 3 sudah dicek terhadap `bg`, `surface`, dan `surface-raised`.
- **Fokus:** cincin fokus 2 dp `brand` dengan offset 2 dp, terlihat di semua elemen interaktif. Urutan tab mengikuti urutan visual.
- **Label semantik:** semua ikon tombol punya label untuk pembaca layar. Bar skor mengumumkan nilai (mis. "Hook 0,82 dari 1").
- **Bukan hanya warna:** trek timeline selalu punya ikon dan label teks. Status selalu punya ikon dan kata.
- **Gerak:** hormati "kurangi gerakan" (3.9). Tidak ada efek berkedip lebih dari 3 kali per detik.
- **Skala teks:** layout tidak boleh terpotong sampai skala 130%. Teks panjang memakai elipsis dengan tooltip atau lipat.
- **Pembatalan:** semua aksi massal dan aksi Approve atau Tolak bisa diurungkan (PRD bagian 12).

---

## 8. Implementasi Flutter

Lokasi usulan, mengikuti struktur feature-first di PRD bagian 7:

```text
app/lib/core/theme/
  tokens.dart            warna, spasi, radius, gerak
  extensions.dart        ThemeExtension untuk warna trek dan sinyal skor
  app_theme.dart         ThemeData
  typography.dart        TextTheme Geist
app/lib/core/responsive/
  breakpoints.dart       kelas ukuran jendela dan widget layout
app/lib/core/widgets/
  score_bar.dart, clip_card.dart, timeline/, tool_panel.dart, ...
app/assets/fonts/        Geist dan Geist Mono
```

### 8.1 Token warna dan spasi

```dart
// app/lib/core/theme/tokens.dart
import 'package:flutter/material.dart';

abstract final class CfColors {
  // Netral
  static const bg = Color(0xFF0C0C0C);
  static const surface = Color(0xFF141414);
  static const surfaceRaised = Color(0xFF1E1E1E);
  static const surfaceHigh = Color(0xFF292929);
  static const fillChip = Color(0xFF313131);
  static const border = Color(0xFF2A2A2A);
  static const borderStrong = Color(0xFF6E6E6E);
  static const textPrimary = Color(0xFFF5F5F5);
  static const textSecondary = Color(0xFFA3A3A3);
  static const textTertiary = Color(0xFF8A8A8A);
  static const textDisabled = Color(0xFF5A5A5A);
  static const onAccent = Color(0xFF0C0C0C);

  // Aksen
  static const brand = Color(0xFF2FD3B7);
  static const brandPressed = Color(0xFF26B59C);
  static const brandContainer = Color(0xFF0F3B34);
  static const selection = Color(0xFFF6C214);

  // Semantik
  static const success = Color(0xFF22B866);
  static const warning = Color(0xFFF6C214);
  static const error = Color(0xFFFF5C5C);
  static const info = Color(0xFF169DDF);
}

abstract final class CfSpace {
  static const s1 = 4.0, s2 = 8.0, s3 = 12.0, s4 = 16.0, s5 = 20.0;
  static const s6 = 24.0, s7 = 32.0, s8 = 40.0, s9 = 48.0, s10 = 64.0;
}

abstract final class CfRadius {
  static const xs = Radius.circular(6);
  static const sm = Radius.circular(8);
  static const md = Radius.circular(12);
  static const lg = Radius.circular(16);
  static const xl = Radius.circular(24);
  static const pill = Radius.circular(999);
}

abstract final class CfMotion {
  static const fast = Duration(milliseconds: 120);
  static const base = Duration(milliseconds: 200);
  static const slow = Duration(milliseconds: 320);
  static const curveIn = Curves.easeOutCubic;
  static const curveOut = Curves.easeInCubic;
}
```

### 8.2 Warna trek dan sinyal skor (ThemeExtension)

```dart
// app/lib/core/theme/extensions.dart
import 'package:flutter/material.dart';

@immutable
class CfTrackColors extends ThemeExtension<CfTrackColors> {
  const CfTrackColors({
    required this.video,
    required this.audio,
    required this.text,
    required this.effect,
    required this.voice,
    required this.caption,
    required this.overlay,
  });

  final Color video, audio, text, effect, voice, caption, overlay;

  static const standard = CfTrackColors(
    video: Color(0xFFF6C214),
    audio: Color(0xFFA27CF4),
    text: Color(0xFF22B866),
    effect: Color(0xFFF2456C),
    voice: Color(0xFF169DDF),
    caption: Color(0xFF2FD3B7),
    overlay: Color(0xFFE08A3C),
  );

  @override
  CfTrackColors copyWith({
    Color? video, Color? audio, Color? text, Color? effect,
    Color? voice, Color? caption, Color? overlay,
  }) => CfTrackColors(
        video: video ?? this.video,
        audio: audio ?? this.audio,
        text: text ?? this.text,
        effect: effect ?? this.effect,
        voice: voice ?? this.voice,
        caption: caption ?? this.caption,
        overlay: overlay ?? this.overlay,
      );

  @override
  CfTrackColors lerp(CfTrackColors? other, double t) {
    if (other == null) return this;
    return CfTrackColors(
      video: Color.lerp(video, other.video, t)!,
      audio: Color.lerp(audio, other.audio, t)!,
      text: Color.lerp(text, other.text, t)!,
      effect: Color.lerp(effect, other.effect, t)!,
      voice: Color.lerp(voice, other.voice, t)!,
      caption: Color.lerp(caption, other.caption, t)!,
      overlay: Color.lerp(overlay, other.overlay, t)!,
    );
  }
}

// Pemakaian: Theme.of(context).extension<CfTrackColors>()!.audio
// Warna sinyal skor memakai pemetaan tetap di 3.5 lewat satu enum ScoreSignal
// yang mengembalikan warna dari CfColors dan CfTrackColors, bukan hex baru.
```

### 8.3 ThemeData

```dart
// app/lib/core/theme/app_theme.dart
import 'package:flutter/material.dart';
import 'tokens.dart';
import 'extensions.dart';

ThemeData buildAppTheme() {
  const scheme = ColorScheme(
    brightness: Brightness.dark,
    primary: CfColors.brand,
    onPrimary: CfColors.onAccent,
    secondary: CfColors.selection,
    onSecondary: CfColors.onAccent,
    error: CfColors.error,
    onError: CfColors.onAccent,
    surface: CfColors.surface,
    onSurface: CfColors.textPrimary,
    surfaceContainerLowest: CfColors.bg,
    surfaceContainer: CfColors.surfaceRaised,
    surfaceContainerHighest: CfColors.surfaceHigh,
    outline: CfColors.borderStrong,
    outlineVariant: CfColors.border,
  );

  return ThemeData(
    useMaterial3: true,
    colorScheme: scheme,
    scaffoldBackgroundColor: CfColors.bg,
    fontFamily: 'Geist',
    extensions: const [CfTrackColors.standard],
    cardTheme: const CardThemeData(
      color: CfColors.surface,
      elevation: 0,
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.all(CfRadius.lg)),
    ),
    inputDecorationTheme: InputDecorationTheme(
      filled: true,
      fillColor: CfColors.surfaceRaised,
      border: OutlineInputBorder(
        borderRadius: const BorderRadius.all(CfRadius.md),
        borderSide: BorderSide.none,
      ),
      focusedBorder: OutlineInputBorder(
        borderRadius: const BorderRadius.all(CfRadius.md),
        borderSide: const BorderSide(color: CfColors.brand, width: 2),
      ),
    ),
    filledButtonTheme: FilledButtonThemeData(
      style: FilledButton.styleFrom(
        backgroundColor: CfColors.brand,
        foregroundColor: CfColors.onAccent,
        minimumSize: const Size(64, 48),
        shape: const RoundedRectangleBorder(
          borderRadius: BorderRadius.all(CfRadius.md),
        ),
      ),
    ),
  );
}
```

Catatan: nama kelas tema (`CardThemeData`) dan parameter `ColorScheme` mengikuti Flutter 3.x terbaru. Sesuaikan bila versi Flutter yang dikunci berbeda.

### 8.4 Layout responsif

```dart
// app/lib/core/responsive/breakpoints.dart
import 'package:flutter/widgets.dart';

enum WindowClass { compact, medium, expanded, large }

WindowClass windowClassOf(double width) {
  if (width < 600) return WindowClass.compact;
  if (width < 840) return WindowClass.medium;
  if (width < 1200) return WindowClass.expanded;
  return WindowClass.large;
}

class AdaptiveLayout extends StatelessWidget {
  const AdaptiveLayout({
    super.key,
    required this.compact,
    this.medium,
    this.expanded,
    this.large,
  });

  final WidgetBuilder compact;
  final WidgetBuilder? medium, expanded, large;

  @override
  Widget build(BuildContext context) {
    final w = MediaQuery.sizeOf(context).width;
    return switch (windowClassOf(w)) {
      WindowClass.compact => compact(context),
      WindowClass.medium => (medium ?? compact)(context),
      WindowClass.expanded => (expanded ?? medium ?? compact)(context),
      WindowClass.large => (large ?? expanded ?? medium ?? compact)(context),
    };
  }
}
```

---

## 9. Aturan konsistensi

Agar semua desain tetap senada, sewarna, dan setara:

**Wajib**

1. Ambil warna, spasi, radius, dan gerak hanya dari token (`CfColors`, `CfSpace`, `CfRadius`, `CfMotion`). Dilarang menulis `Color(0x...)` di luar `tokens.dart` dan `extensions.dart`.
2. Satu warna, satu arti. Warna trek dan warna sinyal mengikuti tabel 3.4 dan 3.5 di semua layar, tooltip, dan grafik.
3. Pakai komponen bersama dari `core/widgets`. Bila perlu varian baru, tambahkan dulu ke dokumen ini.
4. Satu aksi primer (`brand`) per layar.
5. Teks di atas warna aksen terang memakai `on-accent`.
6. Tiap fitur baru diuji di empat kelas jendela (compact, medium, expanded, large) dan skala teks 130%.

**Dilarang**

1. Bayangan tebal atau gradien liar di panel. Elevasi hanya lewat tingkat permukaan.
2. Mencampur keluarga ikon.
3. Warna baru untuk fitur baru tanpa memperbarui tabel token.
4. Teks putih di atas hijau, pink, atau kuning trek.
5. Aksi yang hanya bisa dilakukan lewat hover atau gestur.
6. Menyalin nama, ikon, atau aset aplikasi referensi.

### Daftar periksa sebelum UI dianggap selesai

- [ ] Hanya memakai token, tanpa hex atau angka ukuran liar.
- [ ] Terlihat benar di compact, medium, expanded, dan large.
- [ ] Target sentuh 48 dp (HP) dan 36 dp (desktop), fokus keyboard terlihat.
- [ ] Kontras lolos AA, status punya ikon dan teks.
- [ ] Ada keadaan kosong, memuat, dan error.
- [ ] Aksi destruktif bisa diurungkan.
- [ ] Pembaca layar membaca label yang masuk akal.
- [ ] Gerak mengikuti pengaturan kurangi gerakan (3.9).

---

## 10. Pekerjaan lanjutan dan hal yang belum diputuskan

| Hal | Status |
| --- | --- |
| Keluarga ikon (Lucide atau Material Symbols Rounded) | Putuskan di Fase 0 setelah mencoba di timeline |
| Lisensi Geist dan Geist Mono | Konfirmasi di sumber resmi saat setup |
| Warna `track-overlay` (#E08A3C) | Tambahan kita, tidak ada di referensi. Tinjau setelah ada mockup Overlay |
| Tema terang | v2 |
| Ilustrasi keadaan kosong dan gambar folder | Dibuat sendiri, belum ada |
| Pintasan keyboard | Usulan di bagian 6, selaraskan dengan PRD |
| Mockup layar (Figma atau lainnya) | Belum ada. Buat untuk Review dan Editor lebih dulu |
