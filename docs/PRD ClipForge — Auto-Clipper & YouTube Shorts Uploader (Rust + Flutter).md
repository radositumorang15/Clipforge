# PRD: ClipForge — Auto-Clipper & YouTube Shorts Uploader (Rust + Flutter)

Oct 22, 2026 · @Rado

## 1. Ringkasan eksekutif

ClipForge adalah aplikasi Flutter dengan backend Rust yang mengubah video panjang menjadi YouTube Shorts siap upload, lalu belajar dari performa kanalmu sendiri agar pemilihan clip makin tepat.

**Masalah.** Membuat Shorts dari video panjang berarti menonton ulang, mencari momen, memotong, crop ke 9:16, memberi caption, menulis judul, dan mengunggah satu per satu. Pekerjaan ini repetitif dan memakan waktu berjam-jam per video.

**Solusi.** Pipeline lokal mendeteksi momen kandidat dari audio, visual, dan transkrip, lalu memotong dan mereframe otomatis, membuat caption dan metadata, dan menampilkan hasilnya di Flutter untuk di-approve sebelum diunggah lewat YouTube Data API. Data YouTube Analytics dipakai untuk menyesuaikan bobot scoring.

**Tujuan**

- Satu video panjang menghasilkan 5-15 kandidat clip yang bisa direview dalam hitungan menit.
- Seluruh analisis berat berjalan lokal di laptop GTX 1650 Ti (4 GB VRAM) tanpa biaya inferensi.
- Upload terjadwal dengan retry otomatis dan penanganan kuota.
- Feedback loop: hasil nyata tiap clip menyesuaikan bobot scoring berikutnya.

**Non-tujuan (versi awal)**

- Tidak menebak atau mereplikasi algoritma internal YouTube. Sistem hanya belajar dari data kanal sendiri.
- Tidak mengunduh atau mengclip konten milik pihak lain.
- Tidak ada editor video penuh (timeline multi-track). Hanya trim batas clip.
- Tidak multi-tenant atau SaaS. Satu pengguna dulu.
- Platform selain YouTube Shorts dan TikTok (misalnya Reels) belum direncanakan. TikTok masuk v1 lewat adapter platform, lihat bagian 17.

**Metrik sukses.** Angka berikut adalah target awal yang saya usulkan, dikalibrasi ulang setelah prototipe berjalan.

| Metrik | Target awal | Cara ukur |
| --- | --- | --- |
| Waktu proses video 10 menit sampai kandidat siap | ≤ 10 menit di GTX 1650 Ti | Log durasi per tahap pipeline |
| Clip disetujui tanpa trim ulang | ≥ 50% | Rasio approve langsung di layar review |
| Waktu review per clip | ≤ 30 detik | Timestamp buka dan keputusan di UI |
| Upload berhasil (termasuk retry) | ≥ 99% | Status job upload |
| averageViewPercentage dibanding clip manual | Lebih tinggi setelah 50 clip | YouTube Analytics API |

## 2. Pengguna dan use case

Pengguna utama adalah satu kreator pemilik kanal YouTube yang mengelola video panjang miliknya sendiri atau yang berlisensi, bekerja dari laptop dan sesekali mereview dari HP.

**Persona**

| Persona | Konteks | Kebutuhan inti |
| --- | --- | --- |
| Kreator solo (pengguna utama) | Satu kanal (asumsi v1), laptop GTX 1650 Ti 4 GB | Hemat waktu memotong, kontrol penuh sebelum upload |
| Asisten atau editor (v2) | Akses terbatas ke antrean review | Menyetujui atau menolak clip tanpa akses ke akun YouTube |

**User stories**

| ID | Sebagai kreator, saya ingin... | Agar... | Prioritas |
| --- | --- | --- | --- |
| US-01 | Mengimpor video panjang dan melihat progres pemrosesan | Tahu kapan hasil siap | MVP |
| US-02 | Menerima daftar kandidat clip terurut skor beserta alasannya | Paham kenapa momen itu dipilih | MVP |
| US-03 | Preview, trim batas awal dan akhir, lalu approve atau tolak | Hasil akhir sesuai selera | MVP |
| US-04 | Menghubungkan akun YouTube dan mengunggah clip yang disetujui | Tidak perlu upload manual | MVP |
| US-05 | Crop 9:16 otomatis mengikuti subjek | Clip siap format Shorts | v1 |
| US-06 | Caption otomatis dari transkrip | Retensi lebih baik tanpa edit manual | v1 |
| US-07 | Judul, deskripsi, dan hashtag dibuatkan lalu bisa saya edit | Menghemat waktu menulis metadata | v1 |
| US-08 | Menjadwalkan upload | Konten terbit teratur | v1 |
| US-09 | Melihat performa tiap clip (views, retensi) | Tahu apa yang berhasil | v1 |
| US-10 | Mereview dan approve dari HP | Tidak harus di depan laptop | v1 |
| US-11 | Sistem menyarankan durasi, jam upload, dan gaya judul dari data kanal | Keputusan berbasis data | v2 |

## 3. Requirement fungsional

MVP mencakup jalur paling pendek dari video ke upload: impor, transkripsi, scoring audio, render, review, upload. Sisanya masuk v1 dan v2.

| ID | Modul | Requirement | Prioritas |
| --- | --- | --- | --- |
| FR-01 | Ingest | Impor file video lokal (mp4, mkv, mov) lewat file picker atau drag-drop di desktop | MVP |
| FR-02 | Ingest | Hitung hash file dan cache hasil analisis per hash agar tidak diulang | MVP |
| FR-03 | Ingest | Buat proxy analisis sekali: audio mono 16 kHz dan video 360p | MVP |
| FR-04 | Transkripsi | Whisper dengan VAD filter, keluaran teks dan timestamp per kata, bahasa Indonesia dan Inggris | MVP |
| FR-05 | Sinyal | Hitung energi audio, scene cut, dan tingkat gerak | MVP |
| FR-06 | Sinyal | Deteksi event audio (tawa, sorak, musik naik) | v1 |
| FR-07 | Sinyal | Skor visual "epic" per scene dengan CLIP atau SigLIP zero-shot pada frame sampel | v1 |
| FR-08 | Sinyal | Skor teks (hook, punchline, klimaks) oleh LLM, hanya pada kandidat | v1 |
| FR-09 | Scoring | Sliding window dengan cascade. Rentang durasi bisa diatur (default 20-90 detik, maksimum mengikuti batas platform), ambil top-N, batas disesuaikan ke akhir kalimat | MVP |
| FR-10 | Scoring | Tiap kandidat menyimpan skor per sinyal dan alasan singkat | MVP |
| FR-11 | Reframe | Crop 9:16 mengikuti wajah atau subjek | v1 |
| FR-12 | Render | Potong dan encode lewat FFmpeg, NVENC bila ada, fallback CPU | MVP |
| FR-13 | Caption | Burn-in subtitle dari transkrip dengan gaya yang bisa diatur | v1 |
| FR-14 | Metadata | Judul, deskripsi, hashtag dari LLM (lokal atau API), bisa diedit | v1 |
| FR-15 | Review | Daftar kandidat, preview, handle trim, approve atau tolak | MVP |
| FR-16 | Review | Progres job real-time lewat WebSocket | MVP |
| FR-17 | Upload | OAuth2 YouTube, token disimpan terenkripsi | MVP |
| FR-18 | Upload | Upload resumable dengan retry dan backoff, status tersimpan di DB | MVP |
| FR-19 | Upload | Default privacyStatus private, publik hanya setelah approve eksplisit | MVP |
| FR-20 | Scheduler | Jadwal upload memakai status.publishAt atau worker penjadwal | v1 |
| FR-21 | Analytics | Tarik metrik per video secara berkala dari YouTube Analytics API | v1 |
| FR-22 | Learning | Simpan fitur clip dan hasilnya, perbarui bobot scoring | v2 |
| FR-23 | Learning | Uji variasi durasi, jam upload, gaya judul dengan multi-armed bandit | v2 |
| FR-24 | Pengaturan | Pilih LLM lokal atau API, folder kerja, batas VRAM | v1 |
| FR-25 | Mobile | Review dan approve dari HP lewat koneksi ke backend desktop | v1 |

**Fitur tambahan.** Lanjutan tabel di atas. Pencatatan keputusan review masuk MVP karena sinyal belajar tercepat datang dari approve dan tolak, bukan dari analytics.

| ID | Modul | Requirement | Prioritas |
| --- | --- | --- | --- |
| FR-26 | Learning | Catat setiap keputusan approve, tolak, dan trim beserta fitur clip dan versi bobot saat itu | MVP |
| FR-27 | Learning | Pakai keputusan review sebagai label awal untuk menyetel bobot, sebelum data analytics cukup | v1 |
| FR-28 | Ingest | Konfirmasi hak atas video saat impor, disimpan sebagai rights\_confirmed\_at | MVP |
| FR-29 | Render | Ekspor clip hasil render ke folder tanpa upload | MVP |
| FR-30 | Scoring | Deteksi duplikat: tandai kandidat yang tumpang tindih lebih dari 50% dengan clip yang sudah disetujui atau diunggah, dalam satu video maupun antar video. Pakai tumpang tindih interval dan kemiripan teks transkrip (Jaccard pada shingle kata) | v1 |
| FR-31 | Notifikasi | Notifikasi di aplikasi (desktop dan HP) lewat WebSocket saat job selesai atau gagal, upload gagal, atau kuota habis | v1 |
| FR-32 | Render | Normalisasi loudness audio | v1 |
| FR-33 | Render | Potong jeda hening di dalam clip, bisa dimatikan | v1 |
| FR-34 | Caption | Template caption dan preset gaya (font, warna, posisi) | v1 |
| FR-35 | Render | Watermark atau branding (logo, posisi, transparansi) | v2 |
| FR-36 | Render | Teks hook di detik pertama, diusulkan LLM dan bisa diedit | v2 |
| FR-37 | Render | Musik atau SFX latar dengan ducking terhadap suara, hanya dari file berlisensi milik pengguna | v2 |
| FR-38 | Ingest | Impor batch dan folder yang dipantau | v2 |
| FR-39 | Caption | Caption dan terjemahan multi-bahasa | v2 |
| FR-40 | Akun | Beberapa kanal YouTube, dipilih per upload | v2 |

## 4. Requirement non-fungsional

Batas paling ketat adalah VRAM 4 GB: hanya satu model berat boleh aktif pada satu waktu.

| Kategori | Requirement | Cara verifikasi |
| --- | --- | --- |
| Performa | Tahap pipeline berjalan berurutan, satu model di VRAM per waktu, puncak VRAM ≤ 3,5 GB | Log nvidia-smi per tahap |
| Performa | Video 10 menit diproses sampai kandidat dalam ≤ 10 menit (target awal) | Benchmark tetap di CI lokal |
| Keandalan | Job idempoten dan bisa dilanjutkan setelah crash atau restart | Uji matikan proses di tengah job |
| Privasi | File video tidak pernah keluar dari mesin. Hanya teks kandidat yang boleh dikirim ke API LLM, dan itu opsional | Audit lalu lintas jaringan |
| Keamanan | Token OAuth terenkripsi dengan kunci di keychain OS. Backend bind ke localhost secara default, akses LAN memakai token | Review konfigurasi dan uji penetrasi ringan |
| Kepatuhan | Ikuti ketentuan YouTube API Services. Tandai konten sintetis lewat field status.containsSyntheticMedia bila relevan | Checklist audit API |
| Lisensi | Pakai komponen permisif (MIT, Apache). Hindari YOLO Ultralytics (AGPL) untuk jalur komersial. Cek lisensi build FFmpeg (libx264 = GPL) bila biner didistribusikan | Inventaris lisensi dengan cargo-deny |
| Portabilitas | Windows dan Linux sebagai target utama (asumsi, OS laptop belum dikonfirmasi) | Build CI di dua OS |
| Observability | Log terstruktur dan metrik durasi tiap tahap | Dashboard sederhana atau file log |

## 5. Arsitektur sistem

&#91;embedded content: arsitektur sistem · 4 modul backend, 5 dependensi lokal, 1 API eksternal\]

Flutter hanya UI. Backend Rust mengatur job dan memanggil sidecar ML, FFmpeg, dan LLM satu per satu, sehingga hanya satu model berat memegang VRAM pada satu waktu.

**Alur data satu video**

1. **Ingest.** Hitung hash, cek cache, buat proxy (audio mono 16 kHz, video 360p).
2. **Transkripsi.** faster-whisper dengan VAD filter. Hasil disimpan ke PostgreSQL, lalu model dibebaskan dari VRAM.
3. **Sinyal murah** di seluruh video menghasilkan sekitar 30 kandidat.
4. **Sinyal mahal** (event audio, CLIP, LLM) hanya pada kandidat, satu model per waktu.
5. **Skor akhir**, ambil top-N, batas disesuaikan ke akhir kalimat.
6. **Review di Flutter** memakai preview dari proxy. Render final (crop 9:16, caption, NVENC) baru berjalan setelah approve, sehingga encode tidak terbuang pada clip yang ditolak.
7. **Upload** resumable, lalu analytics ditarik berkala.

**Keputusan arsitektur**

| Keputusan | Pilihan | Alasan |
| --- | --- | --- |
| Antrean job | Tabel PostgreSQL dengan SKIP LOCKED dan LISTEN/NOTIFY, dibuat sendiri | Job sedikit dan panjang, butuh kendali eksklusif atas GPU. apalis-postgres masih 1.0 RC dan versi beta.1 bergantung ke sqlx 0.8, sementara sqlx kini 0.9 |
| Runtime ML | Python sidecar lewat HTTP lokal | Ekosistem ML (faster-whisper, CLIP, YAMNet, MediaPipe) paling matang di Python. ort dipakai nanti untuk model yang sudah diekspor ke ONNX |
| Komunikasi UI dan backend | REST dan WebSocket | Satu kontrak untuk desktop dan HP |
| LLM | Trait Llm dengan implementasi Ollama dan API, dipilih lewat konfigurasi | Tidak terkunci ke satu penyedia, bisa pindah bila kualitas lokal kurang |
| Render | Final setelah approve, preview dari proxy | Hemat GPU dan waktu |
| Manajemen VRAM | Satu model berat aktif, dibebaskan sebelum tahap berikutnya | Batas 4 GB |

## 6. Tech stack dan versi

Versi di bawah saya cek per 22 Oktober 2026 lewat hasil pencarian web, bukan langsung dari registry. Konfirmasi saat setup, lalu kunci di rust-toolchain.toml, Cargo.lock, dan pubspec.lock.

| Lapisan | Komponen | Versi | Catatan |
| --- | --- | --- | --- |
| Backend | Rust stable, edition 2024 | 1.99.1 (15 Okt 2026) | Hindari 1.99.0: ada miscompile FFI bool di x86\_64 yang diperbaiki di 1.99.1 |
| Backend | tokio | 1.52.x (terbaru yang saya temukan: 1.52.4, Jul 2026) | LTS 1.51.x didukung sampai Mar 2027 |
| Backend | axum | 0.8.9 | MSRV 1.80 |
| Backend | sqlx (fitur postgres, migrate) | 0.9.0 | MSRV 1.94 |
| Backend | ort (ONNX Runtime, opsional) | 2.0.0-rc.13 | Masih RC, kunci versi persis. Membungkus ONNX Runtime 1.28, MSRV 1.88 |
| Backend | whisper-rs (opsional) | 0.16.0 | Bukan jalur MVP: ada dua bug callback yang masih terbuka |
| Backend | reqwest, oauth2, serde, tracing, anyhow, thiserror | Terbaru saat cargo add | Belum diverifikasi |
| Frontend | Flutter | 3.47.1 (19 Agu 2026), Dart 3.13.1 | Impeller jadi renderer default di Windows, Linux, macOS. Flutter 3.50 dijadwalkan November 2026 |
| Frontend | flutter\_riverpod | 3.3.1 (Mar 2026) | Butuh Dart 3.7 atau lebih baru |
| Frontend | dio, web\_socket\_channel, go\_router, media\_kit | Terbaru saat flutter pub add | Belum diverifikasi |
| Data | PostgreSQL | 18.6 (13 Agu 2026) | PostgreSQL 19 masih beta 4 pada laporan terakhir yang saya temukan, rilis diumumkan Oktober 2026. Tunggu 19.1 sebelum pindah |
| Media | FFmpeg | 8.1.2 (17 Jun 2026) | NVENC untuk encode, fallback libx264 |
| ML | faster-whisper dengan model large-v3-turbo, int8 | Terbaru saat pip install | Sekitar 2,1 GB VRAM pada int8 |
| ML | Silero VAD, YAMNet, CLIP atau SigLIP, MediaPipe | Terbaru saat setup | Belum diverifikasi |
| LLM lokal | Ollama dengan Qwen3.5-4B (kuantisasi Q4) | 0.40.x (0.40.11 pada changelog 27 Okt 2026) | Kandidat utama (Apache 2.0). Pembanding: Gemma 4 E2B, karena E4B kemungkinan tidak muat nyaman di 4 GB. Rincian di bagian 18 |
| LLM API | Gemini API tier gratis | - | Limit sering berubah, cek sebelum bergantung |
| Infra | Docker Compose (PostgreSQL dev), cargo-deny, GitHub Actions | Terbaru saat setup | Belum diverifikasi |

## 7. Struktur repo

Monorepo dengan satu workspace Rust, satu proyek Flutter, dan satu sidecar Python. Struktur crate di bawah adalah versi ringkas awal. Versi final dan terperinci ada di bagian 19 dan menggantikannya. Backend dikemas sebagai satu binary daemon (API dan worker) agar mudah dijalankan di laptop.

```text
clipforge/
├─ rust-toolchain.toml
├─ Cargo.toml                 workspace
├─ crates/
│  ├─ core/                   tipe domain, trait pipeline, config
│  ├─ db/                     sqlx, query, migrasi
│  ├─ queue/                  job queue (SKIP LOCKED)
│  ├─ media/                  pembungkus FFmpeg
│  ├─ scoring/                cascade, sliding window, bobot
│  ├─ llm/                    trait Llm, impl Ollama dan API
│  ├─ youtube/                OAuth2, upload resumable, analytics
│  ├─ pipeline/               orkestrasi tahap ingest sampai render
│  ├─ api/                    axum: REST, WebSocket, auth
│  └─ daemon/                 binary: API + worker
├─ sidecar/                   Python: faster-whisper, CLIP, YAMNet, MediaPipe
├─ app/                       proyek Flutter
├─ migrations/
├─ deploy/docker-compose.yml
└─ docs/
```

**Struktur Flutter (feature-first)**

- `lib/core/`: klien REST (dio), klien WebSocket, model, tema
- `lib/features/library/`: impor video dan daftar sumber
- `lib/features/review/`: daftar kandidat, preview, trim, approve
- `lib/features/schedule/`: antrean dan jadwal upload
- `lib/features/analytics/`: performa tiap clip
- `lib/features/settings/`: akun YouTube, LLM, folder kerja

**Aturan dependensi.** Crate `core` tidak bergantung ke crate lain. `pipeline` boleh memakai `media`, `scoring`, `llm`, dan `db`. `api` hanya memanggil `pipeline` dan `db`, tidak pernah FFmpeg atau sidecar secara langsung.

## 8. Desain database PostgreSQL

PostgreSQL 18 menyimpan sumber, transkrip, kandidat clip beserta fiturnya, antrean job, akun, upload, dan analytics. Primary key memakai `uuidv7()` (tersedia sejak PostgreSQL 18) supaya urut waktu dan ramah indeks.

| Tabel | Isi | Kunci dan indeks utama |
| --- | --- | --- |
| sources | Video sumber, hash, path proxy | sha256 unik |
| transcript\_words | Kata dengan timestamp | (source\_id, idx) |
| clips | Kandidat, skor, fitur (jsonb), state, metadata | (source\_id, score desc), state |
| jobs | Antrean kerja | (state, run\_at) |
| channel\_accounts | Akun YouTube, refresh token terenkripsi | channel\_id unik |
| uploads | Upload per clip, status, jadwal, session URI resumable, arm eksperimen | youtube\_video\_id unik |
| analytics\_daily | Metrik harian per upload | (upload\_id, day) |
| experiments | Statistik bandit per arm | (name, arm) |
| score\_weights | Versi bobot scoring | version |

```sql
create table sources (
  id uuid primary key default uuidv7(),
  path text not null,
  sha256 bytea not null unique,
  duration_s numeric(10,2),
  proxy_audio_path text,
  proxy_video_path text,
  rights_confirmed_at timestamptz,
  status text not null default 'new',  -- new, analyzing, ready, failed
  created_at timestamptz not null default now()
);

create table transcript_words (
  source_id uuid not null references sources(id) on delete cascade,
  idx int not null,
  start_s numeric(10,3) not null,
  end_s numeric(10,3) not null,
  word text not null,
  primary key (source_id, idx)
);

create table clips (
  id uuid primary key default uuidv7(),
  source_id uuid not null references sources(id) on delete cascade,
  start_s numeric(10,3) not null,
  end_s numeric(10,3) not null,
  score real not null,
  features jsonb not null,             -- skor per sinyal, panjang hook, dll
  reason text,
  state text not null default 'candidate',  -- candidate, approved, rejected, rendered, uploaded
  render_path text,
  title text,
  description text,
  hashtags text[],
  created_at timestamptz not null default now(),
  check (end_s > start_s)
);
create index on clips (source_id, score desc);
create index on clips (state);

create table jobs (
  id uuid primary key default uuidv7(),
  kind text not null,                  -- ingest, transcribe, analyze, render, upload, sync_analytics
  payload jsonb not null,
  state text not null default 'queued',  -- queued, running, done, failed
  attempts int not null default 0,
  run_at timestamptz not null default now(),
  locked_at timestamptz,
  last_error text,
  created_at timestamptz not null default now()
);
create index on jobs (state, run_at);

create table channel_accounts (
  id uuid primary key default uuidv7(),
  channel_id text not null unique,
  refresh_token_enc bytea not null,
  scopes text[] not null,
  created_at timestamptz not null default now()
);

create table uploads (
  id uuid primary key default uuidv7(),
  clip_id uuid not null references clips(id),
  account_id uuid not null references channel_accounts(id),
  youtube_video_id text unique,
  privacy text not null default 'private',
  publish_at timestamptz,
  state text not null default 'pending',  -- pending, uploading, processing, live, failed
  session_uri text,                    -- sesi upload resumable
  arms jsonb,                          -- varian eksperimen yang dipakai
  uploaded_at timestamptz
);

create table analytics_daily (
  upload_id uuid not null references uploads(id) on delete cascade,
  day date not null,
  views bigint,
  engaged_views bigint,
  avg_view_pct real,
  avg_view_duration_s real,
  subscribers_gained int,
  primary key (upload_id, day)
);

create table experiments (
  name text not null,                  -- duration, upload_hour, title_style
  arm text not null,
  pulls int not null default 0,
  reward_sum double precision not null default 0,
  primary key (name, arm)
);

create table score_weights (
  version int primary key,
  weights jsonb not null,
  created_at timestamptz not null default now()
);
```

Tambahan untuk fitur di atas:

```sql
create table review_decisions (
  id uuid primary key default uuidv7(),
  clip_id uuid not null references clips(id) on delete cascade,
  decision text not null,              -- approved, rejected, trimmed
  trim_start_s numeric(10,3),
  trim_end_s numeric(10,3),
  features_snapshot jsonb not null,    -- fitur clip saat keputusan diambil
  weights_version int references score_weights(version),
  decided_at timestamptz not null default now()
);
create index on review_decisions (clip_id);

create table notifications (
  id uuid primary key default uuidv7(),
  kind text not null,                  -- job_done, job_failed, upload_failed, quota_exhausted
  payload jsonb not null,
  read_at timestamptz,
  created_at timestamptz not null default now()
);
create index on notifications (read_at, created_at desc);
```

Tambahan untuk multi-platform dan editor (bagian 16 dan 17):

```sql
alter table sources add column options jsonb not null default '{}'::jsonb;  -- brief: mode, rasio, jumlah klip, durasi, niche, tujuan, audiens, prompt, crop, bahasa, resolusi
alter table clips add column edit_spec jsonb not null default '{}'::jsonb;  -- format, audio, text, effects, overlay, captions

alter table channel_accounts add column platform text not null default 'youtube';
alter table channel_accounts drop constraint channel_accounts_channel_id_key;
alter table channel_accounts add unique (platform, channel_id);

alter table uploads add column platform text not null default 'youtube';
alter table uploads add column platform_post_id text;  -- ID video YouTube atau publish_id TikTok

create table brand_kits (
  id uuid primary key default uuidv7(),
  name text not null,
  spec jsonb not null,                 -- watermark teks atau logo, posisi, outline
  logo_path text,
  created_at timestamptz not null default now()
);

create table style_presets (
  id uuid primary key default uuidv7(),
  kind text not null,                  -- caption, hook, color
  name text not null,
  spec jsonb not null,
  builtin boolean not null default false,
  unique (kind, name)
);
```

Contoh `clips.edit_spec`:

```json
{
  "format": { "aspect": "9:16", "crop": "blur_fill" },
  "audio": { "enhance": true },
  "text": { "hook": { "preset": "classy", "text": "BAHAYA INVESTASI", "lines": 1 } },
  "effects": { "color": "teal_orange" },
  "overlay": { "watermark": { "type": "text", "text": "@username", "outline_px": 1 }, "timer_bar": false },
  "captions": { "preset": "futuristic", "active_word_color": "#FFE600" }
}
```

**Klaim job.** Worker mengambil satu job dengan `FOR UPDATE SKIP LOCKED`. Job yang berstatus running melewati batas waktu dikembalikan ke queued oleh reaper.

```sql
update jobs set state = 'running', locked_at = now(), attempts = attempts + 1
where id = (
  select id from jobs
  where state = 'queued' and run_at <= now()
  order by run_at
  for update skip locked
  limit 1
)
returning *;
```

**Migrasi.** File bernomor di folder migrations/ dijalankan lewat sqlx migrate saat daemon start.

## 9. Desain API

Satu kontrak REST dan WebSocket melayani desktop maupun HP. Semua path diawali `/api/v1`. Backend bind ke localhost secara default. Akses dari HP lewat jaringan lokal atau VPN pribadi dengan bearer token, dan tidak pernah diekspos ke internet publik.

| Method | Path | Fungsi |
| --- | --- | --- |
| POST | /sources | Impor video (path lokal atau unggahan), membuat job ingest |
| GET | /sources | Daftar sumber dan statusnya |
| GET | /sources/{id}/clips | Kandidat clip terurut skor |
| PATCH | /clips/{id} | Ubah trim, judul, deskripsi, hashtag |
| POST | /clips/{id}/approve | Setujui clip, membuat job render |
| POST | /clips/{id}/reject | Tolak clip |
| GET | /clips/{id}/preview | Stream preview dari proxy, mendukung HTTP Range |
| POST | /uploads | Buat upload (clip\_id, privacy, publish\_at) |
| GET | /uploads | Daftar upload dan statusnya |
| GET | /auth/youtube/start | Mulai OAuth2 |
| GET | /auth/youtube/callback | Callback OAuth2 |
| GET | /analytics/clips/{id} | Metrik harian satu clip |
| GET, PUT | /settings | Pengaturan LLM, folder kerja, batas VRAM |
| GET | /ws | WebSocket untuk event real-time |

**Endpoint tambahan**

| Method | Path | Fungsi |
| --- | --- | --- |
| POST | /clips/{id}/export | Salin hasil render ke folder tujuan tanpa upload |
| GET | /clips/{id}/duplicates | Clip lain yang tumpang tindih dengan kandidat ini |
| GET | /notifications | Daftar notifikasi |
| POST | /notifications/{id}/read | Tandai sudah dibaca |
| POST | /sources/batch | Impor banyak file atau folder (v2) |

Event WebSocket tambahan: notification.created dengan kind dan payload.

**Endpoint untuk editor dan multi-platform**

| Method | Path | Fungsi |
| --- | --- | --- |
| GET, PUT | /clips/{id}/edit | Baca dan simpan edit\_spec klip |
| POST | /clips/{id}/preview-render | Render preview cepat dari proxy |
| POST | /sources/{id}/render-all | Render batch semua klip yang disetujui |
| POST | /jobs/{id}/cancel | Batalkan job yang berjalan |
| GET, POST | /brand-kits | Daftar dan buat Brand Kit |
| GET | /style-presets | Preset caption, hook, dan warna |
| GET | /platforms | Platform tersedia beserta kemampuan dan batas durasinya |

POST /uploads menerima field platform (youtube atau tiktok), dan /auth/{platform}/start menggantikan /auth/youtube/start.

**Endpoint untuk brief**

| Method | Path | Fungsi |
| --- | --- | --- |
| GET, PUT | /sources/{id}/brief | Baca dan simpan brief |
| POST | /sources/{id}/reanalyze | Analisis ulang dengan brief baru, memakai cache transkrip dan sinyal murah |

**Event WebSocket**

| Event | Isi |
| --- | --- |
| job.progress | job\_id, kind, stage, pct |
| job.done | job\_id, hasil ringkas |
| job.failed | job\_id, error |
| clip.candidates\_ready | source\_id, jumlah kandidat |
| upload.state | upload\_id, state |

**Kontrak kandidat clip**

```json
{
  "id": "0198f3a2-7c1e-7a10-9b3d-5e2f4c8a1d06",
  "source_id": "0198f3a2-1b44-7c02-8e55-3a9d7f60b2c1",
  "start_s": 312.4,
  "end_s": 341.9,
  "score": 0.82,
  "signals": {
    "audio_energy": 0.90,
    "scene_motion": 0.70,
    "audio_event": 0.60,
    "visual_epic": 0.80,
    "text_hook": 0.75
  },
  "reason": "Lonjakan sorak diikuti kalimat klimaks",
  "state": "candidate",
  "title": null
}
```

**Format error.** Semua error memakai bentuk `{ "error": { "code": "...", "message": "..." } }` dengan kode HTTP yang sesuai.

## 10. Integrasi YouTube

Kuota upload kini jauh lebih longgar dari yang saya sebut di awal percakapan: dokumentasi resmi (diperbarui 15 Oktober 2026) menyebut default 100 panggilan videos.insert per hari per project, dan upload dari project yang belum diaudit tidak lagi dikunci private. Koreksi ini penting untuk perencanaan.

**Fakta dari dokumentasi resmi** ([videos.insert](https://developers.google.com/youtube/data/reference/rest/v3/videos/insert), [ringkasan Data API](https://developers.google.com/youtube/data/getting-started))

| Hal | Nilai |
| --- | --- |
| Kuota default per project | 100 panggilan search.list, 100 panggilan videos.insert, dan 10.000 unit per hari untuk semua endpoint lain |
| Biaya upload | 1 unit di bucket Video Uploads |
| Biaya operasi tulis lain | Biasanya 50 unit |
| Biaya operasi baca | Biasanya 1 unit |
| Project belum diaudit | Upload tidak dibatasi ke mode private |
| privacyStatus tidak diisi | Default public, kecuali pengaturan akun kreator menjadikannya private |
| Menambah kuota | Formulir permintaan perpanjangan kuota |
| Batas bisa berubah | Dokumentasi menyatakan kuota default dapat berubah, jadi cek Cloud Console |

**Keputusan desain**

1. **OAuth2 untuk aplikasi desktop** dengan authorization code dan PKCE, redirect loopback ke backend. Scope minimum: `youtube.upload` untuk upload dan `yt-analytics.readonly` untuk analytics. Refresh token dienkripsi, kunci di keychain OS.
2. **Selalu set `status.privacyStatus` secara eksplisit.** Default clip adalah `private`. Menjadi `public` atau terjadwal hanya setelah approve eksplisit di layar review.
3. **Upload resumable.** Backend membuka sesi, menyimpan `session_uri` di tabel uploads, lalu mengirim potongan berukuran kelipatan 256 KB dengan retry dan backoff. Setelah crash, upload dilanjutkan dari sesi yang tersimpan.
4. **Penjadwalan** memakai `status.publishAt`, sehingga YouTube yang menerbitkan tepat waktu dan backend tidak harus menyala saat itu.
5. **Metadata wajib:** `snippet.title`, `description`, `tags`, `categoryId`, `status.selfDeclaredMadeForKids`, dan `status.containsSyntheticMedia` bila clip memuat media sintetis.
6. **Error `uploadLimitExceeded`** (batas upload per kanal, terpisah dari kuota API) menghentikan antrean upload sampai hari berikutnya dan memberi tahu pengguna.
7. **Batas durasi Shorts** dibaca dari konfigurasi. Batas YouTube Shorts adalah 3 menit sejak 15 Oktober 2024 ([Engadget](https://engadget.com/entertainment/youtube/youtube-shorts-can-now-run-up-to-three-minutes-160002081.html)). Default clip memakai rentang 20-90 detik yang bisa diatur.

**Analytics.** Panggil `reports.query` per video dan per hari dengan metrik `views`, `engagedViews`, `averageViewDuration`, `averageViewPercentage`, `estimatedMinutesWatched`, dan `subscribersGained`. Data analytics bisa terlambat atau direvisi, jadi sinkron harian dan timpa baris yang sudah ada.

**Kepatuhan.** Ikuti [Terms of Service](https://developers.google.com/youtube/terms/api-services-terms-of-service) dan [Developer Policies](https://developers.google.com/youtube/terms/developer-policies). Untuk satu kanal milik sendiri, audit kepatuhan tidak diperlukan agar upload publik. Bila aplikasi nanti dipakai orang lain, ajukan audit lewat panduan [Quota and Compliance Audits](https://developers.google.com/youtube/data/guides/quota_and_compliance_audits).

## 11. Algoritma scoring dan feedback loop

Scoring memakai cascade: sinyal murah menyaring seluruh video, sinyal mahal hanya berjalan pada kandidat. Ini penghematan terbesar di GPU 4 GB. Sistem tidak menebak algoritma internal YouTube. Ia mengoptimalkan hasil kanal sendiri dari data yang nyata.

| Tahap | Sinyal | Biaya | Dijalankan pada |
| --- | --- | --- | --- |
| 1 | Energi audio, kepadatan bicara (VAD), scene cut, gerak | Murah, CPU | Semua window dalam rentang durasi yang diatur (default 20-90 detik, langkah 5 detik) |
| 1b | Non-maximum suppression, ambil sekitar 30 window teratas dengan tumpang tindih maksimal 50% | Murah | Hasil tahap 1 |
| 2 | Event audio (tawa, sorak, musik naik) dengan YAMNet | Sedang | Sekitar 30 kandidat |
| 3 | Skor visual zero-shot CLIP atau SigLIP pada satu frame per scene, skor teks oleh LLM (hook, punchline, klimaks) | Mahal, GPU | Sekitar 15 kandidat teratas |
| 4 | Snap batas ke akhir kalimat dari transkrip, jaga durasi dalam rentang yang diatur | Murah | Kandidat akhir |

Angka 30 dan 15 adalah titik awal yang saya usulkan. Keduanya menjadi dinamis mengikuti jumlah klip yang diminta (lihat Brief pengguna di bawah) dan disetel setelah benchmark.

```latex
\text{score}(w) = \sum_{k} \theta_k \, s_k(w), \qquad s_k(w) \in [0, 1]
```

Setiap sinyal s dinormalisasi per video dengan peringkat persentil agar adil di antara video berbeda. Bobot awal berikut adalah tebakan heuristik dan akan disetel dari data.

| Sinyal | Bobot awal |
| --- | --- |
| audio\_energy | 0,25 |
| scene\_motion | 0,15 |
| audio\_event | 0,15 |
| visual\_epic | 0,20 |
| text\_hook | 0,25 |

**Feedback loop dari YouTube Analytics**

1. **Reward per upload** adalah gabungan ternormalisasi dari `averageViewPercentage`, rasio `engagedViews` terhadap `views`, dan `subscribersGained` per views. Rasio engagedViews/views dipakai sebagai proksi retensi karena metrik viewed-vs-swiped-away tidak saya temukan di daftar metrik Analytics API. Bobot reward juga tebakan awal.
2. **Jeda evaluasi.** Reward baru dihitung setelah beberapa hari data terkumpul (usulan: 7 hari), karena angka awal belum stabil.
3. **Kurang dari 50 clip:** bobot heuristik tetap, sistem hanya mencatat fitur dan hasil.
4. **50 clip atau lebih:** regresi ridge dari fitur clip ke reward menghasilkan bobot baru, dibatasi non-negatif dan dinormalisasi. Versi disimpan di `score_weights`. Bobot baru hanya diaktifkan bila korelasi peringkat (Spearman) pada data uji lebih baik dari bobot heuristik.
5. **Variabel diskret** (kelompok durasi, jam upload, gaya judul) diuji dengan multi-armed bandit (Thompson sampling), statistik di tabel `experiments`, arm yang dipakai tercatat di `uploads.arms`.
6. **Guardrail.** Sampel kecil dan faktor pengganggu (isi video sumber, hari tayang) membuat hasil berisik. UI menampilkan saran beserta ketidakpastiannya, dan pengguna selalu bisa menimpa.

**Brief pengguna dan profil bobot**

Semua pilihan di layar Pre-Export dikumpulkan menjadi satu objek brief yang memengaruhi tiga hal: kandidat yang dibuat, bobot sinyal, dan konteks penilaian LLM. Brief disimpan di `sources.options`.

| Field | Nilai | Dampak |
| --- | --- | --- |
| count | 1, 3, 5, 10, 15, 25, 50 | Jumlah klip akhir dan ukuran kolam kandidat |
| duration | Auto (target 30-45 detik), 15-30, 30-60, 60-90, 90 ke atas | Rentang window, dibatasi batas platform |
| niche | Humor dan komedi, momen epik dan clutch, aksi dan highlight, dan seterusnya (daftar bisa diperluas) | Profil bobot |
| goal | Viral atau FYP, Best Highlights, Entertainment, Educational | Profil bobot dan gaya judul |
| audience | Teks bebas, opsional | Konteks prompt LLM |
| prompt | Teks bebas, opsional | Instruksi tambahan di prompt LLM |

Niche dan tujuan memilih profil bobot berupa pengali per sinyal. Bobot efektif dinormalisasi agar jumlahnya tetap 1:

```latex
\theta_k^{\text{eff}} = \frac{\theta_k \, m_k(\text{niche}) \, m_k(\text{goal})}{\sum_j \theta_j \, m_j(\text{niche}) \, m_j(\text{goal})}
```

| Niche atau tujuan | Sinyal yang dinaikkan | Sinyal yang diturunkan |
| --- | --- | --- |
| Humor dan komedi | audio\_event (tawa), text\_hook (punchline) | visual\_epic |
| Momen epik dan clutch | audio\_energy, scene\_motion, visual\_epic | text\_hook |
| Aksi dan highlight | scene\_motion, visual\_epic | text\_hook |
| Educational | text\_hook (terutama standalone) | audio\_event |
| Viral atau FYP | text\_hook (hook di kalimat pertama), durasi cenderung pendek | - |
| Best Highlights | Puncak gabungan semua sinyal | - |

Pengali awal 1,3 untuk dinaikkan dan 0,7 untuk diturunkan adalah usulan, disimpan di config sebagai JSON dan disetel dari data.

```text
brief = {count, durasi (min, max) atau auto, niche, goal, audiens, prompt}
windows = sliding(video, durasi, langkah 5 detik)
pool    = top(nms(skor_murah(windows)), k1 = clamp(3 x count, 15, 60))
pool    = top(skor_event_audio(pool),   k2 = clamp(2 x count, 8, 30))
llm     = nilai_llm(pool, brief)          # rubrik tetap, konteks dari brief
skor    = jumlah(bobot_efektif[niche, goal] x sinyal)
hasil   = pilih(count, skor, ambang_skor, jarak_minimum_antar_klip)
hasil   = snap_ke_kalimat(hasil), batasi durasi dan batas platform
```

Angka `clamp` adalah usulan dan disetel setelah benchmark.

**Aturan pemilihan**

1. **Batas efektif jumlah klip.** Video 10 menit dengan klip 30 detik hanya muat sekitar 20 klip tanpa tumpang tindih. UI menampilkan batas efektif ini dan tidak mengisi kekurangan dengan klip jelek.
2. **Ambang skor.** Lebih baik mengembalikan 7 klip bagus dari permintaan 10 daripada 10 klip dengan 3 yang buruk. Klip di bawah ambang ditandai, bukan dibuang diam-diam.
3. **Jarak minimum antar klip** dan deteksi duplikat (FR-30), supaya klip teratas tidak menumpuk di satu momen.
4. **Mode Auto** melebarkan atau mempersempit window mengikuti batas kalimat dan topik, dengan target 30-45 detik.
5. **Analisis ulang** dengan brief lain memakai ulang cache transkrip dan sinyal murah. Hanya penilaian dan pemilihan yang diulang.
6. **Brief tidak menjamin viral.** Niche dan tujuan hanya mengubah profil bobot. Yang benar-benar menyetel sistem adalah keputusan approve dan tolak (FR-26) serta data analytics.

## 12. Desain UI/UX Flutter

Layar Review adalah inti aplikasi. Targetnya: satu keputusan per clip dalam 30 detik atau kurang.

| Layar | Tujuan | Elemen utama |
| --- | --- | --- |
| Library | Impor dan pantau video sumber | Tombol impor, daftar sumber, progres job per tahap |
| Review | Memilih dan merapikan clip | Daftar kandidat terurut skor, player preview dengan overlay crop 9:16, timeline trim dengan handle dan penanda kalimat, panel judul, deskripsi, hashtag, tombol Approve dan Tolak |
| Jadwal | Mengatur upload | Antrean upload, pilihan privacy dan waktu terbit, status tiap upload |
| Analytics | Melihat performa | Tabel clip dengan views, retensi, subscribers gained, saran dari feedback loop beserta ketidakpastiannya |
| Pengaturan | Konfigurasi | Akun YouTube, pilihan LLM lokal atau API, folder kerja, batas VRAM, versi bobot scoring, halaman kesehatan sistem |

**Alur utama:** Library, lalu Review setelah job selesai, lalu Approve yang memicu render, lalu Jadwal atau upload langsung, lalu Analytics.

**Prinsip UX**

- Tiap kandidat menampilkan alasan pemilihan dan skor per sinyal sebagai bar kecil, supaya pengguna paham dan bisa percaya atau menolak.
- Preview otomatis berputar pada kandidat terpilih. Desktop punya shortcut keyboard untuk approve, tolak, dan pindah kandidat. HP memakai geser.
- Trim memakai handle di timeline dengan snap ke batas kata dan kalimat.
- Aksi approve dan tolak bisa dibatalkan.
- Job gagal menampilkan tahap yang gagal, pesan error, dan tombol coba lagi.
- Layout dua panel di desktop, satu kolom di HP. Satu basis kode, state di Riverpod, data dari REST dan WebSocket yang sama.

## 13. Keamanan, hak cipta, dan risiko

Risiko terbesar bukan teknis: mengclip konten pihak lain bisa menyebabkan strike dan clip tidak bisa dimonetisasi. Aplikasi dirancang untuk konten milik sendiri atau berlisensi.

**Keamanan**

- Refresh token OAuth dienkripsi di database, kuncinya di keychain OS, tidak pernah di repo atau log.
- Backend bind ke localhost. Akses HP memakai bearer token dan CORS yang ketat.
- Path impor divalidasi agar tidak keluar dari folder yang diizinkan.
- FFmpeg dan sidecar dipanggil dengan argumen berbentuk array, tidak lewat shell. Durasi dan ukuran file dibatasi.
- Log tidak memuat token atau isi transkrip lengkap.

**Hak cipta.** Saat impor, pengguna wajib mengonfirmasi memiliki hak atas video. Konfirmasi disimpan di kolom `rights_confirmed_at` pada tabel sources. Aplikasi tidak menyediakan unduh video dari platform lain.

**Risiko dan mitigasi**

| Risiko | Dampak | Mitigasi |
| --- | --- | --- |
| VRAM 4 GB habis (OOM) | Job gagal | Tahap berurutan, int8, turun otomatis ke model whisper lebih kecil, fallback CPU |
| Kualitas pilihan clip rendah di awal | Pengguna kecewa | Review manual wajib, alasan skor ditampilkan, evaluasi pada 20-30 clip berlabel, bobot disetel |
| LLM lokal 4B lemah untuk bahasa Indonesia | Judul dan skor teks buruk | Bandingkan Qwen dan Gemma, fallback ke API, pengguna bisa edit |
| Kuota atau kebijakan YouTube API berubah | Upload tertahan | Kuota dibaca dari konfigurasi, tangani error quotaExceeded dan uploadLimitExceeded, cek dokumentasi berkala |
| Strike hak cipta | Kanal terdampak | Hanya konten milik sendiri atau berlisensi, konfirmasi hak saat impor |
| Dependensi masih RC (ort, apalis-postgres) | Perubahan API yang merusak | Kunci versi persis, isolasi di balik trait, antrean job dibuat sendiri di PostgreSQL |
| Bug toolchain (contoh Rust 1.99.0) | Miscompile atau gagal build | Kunci di rust-toolchain.toml, pakai 1.99.1 atau lebih baru |
| Overfitting feedback loop pada sampel kecil | Saran yang menyesatkan | Ambang 50 clip, uji peringkat, bobot baru aktif hanya bila lebih baik, rollback versi |
| Setup sulit (CUDA, FFmpeg, Python) | Aplikasi tidak jalan | Skrip setup dan halaman kesehatan sistem |

**Pertanyaan terbuka**

- Sistem operasi laptop: tampaknya Windows (dari tangkapan Task Manager), mohon konfirmasi versi 10 atau 11. Ini menentukan paket FFmpeg, jalur CUDA, dan installer.
- Bahasa utama video: Indonesia, Inggris, atau campuran? Ini menentukan model Whisper dan LLM.
- Jenis konten (gaming, podcast, event, lainnya)? Bobot scoring awal berbeda untuk tiap jenis.
- Satu kanal saja untuk v1, atau beberapa?

## 14. Testing, CI/CD, deployment, observability

Pipeline ML sulit diuji dengan unit test saja, jadi PRD ini memisahkan uji cepat (tiap commit) dari uji GPU (lokal, sebelum rilis).

| Lapisan | Apa yang diuji | Di mana |
| --- | --- | --- |
| Unit | Scoring (fungsi murni), snap batas kalimat, normalisasi persentil, query SQL | CI |
| Integrasi | Pipeline end-to-end pada video fixture berdurasi 2 menit, klien YouTube dengan server tiruan, upload resumable yang dilanjutkan setelah putus, klaim job tanpa balapan | CI |
| Kontrak API | Skema JSON yang sama dipakai untuk model Rust dan Dart | CI |
| Flutter | Widget test layar Review, golden test, integration test desktop | CI |
| Performa | Satu video 10 menit tetap: waktu per tahap dan puncak VRAM. Regresi lebih dari 20% ditandai (usulan ambang) | Lokal dengan GPU |
| Kualitas clip | Set 20-30 clip berlabel manual, ukur ketepatan lima kandidat teratas | Lokal |

**CI/CD (GitHub Actions).** Matriks Windows dan Linux. Langkah: `cargo fmt --check`, `cargo clippy` dengan peringatan dianggap error, `cargo test`, `cargo deny` untuk lisensi dan advisory, pengecekan query sqlx mode offline, `flutter analyze` dan `flutter test`. Uji yang butuh GPU tidak jalan di runner hosted.

**Deployment.** Mode desktop adalah target utama: daemon berjalan sebagai proses latar, PostgreSQL lewat Docker Compose atau instalasi native, sidecar di virtualenv, FFmpeg di PATH atau dibundel, aplikasi Flutter desktop sebagai antarmuka. Mode HP: aplikasi Flutter terhubung ke daemon di jaringan lokal. Cadangan database dengan `pg_dump` terjadwal. Proxy dan hasil render lama dibersihkan sesuai kebijakan retensi di Pengaturan.

**Observability.** Log terstruktur dengan `tracing`, durasi dan puncak VRAM per tahap dicatat per job, dan halaman Kesehatan sistem mengecek FFmpeg, GPU, Ollama, database, dan validitas token YouTube.

## 15. Roadmap

&#91;embedded content: roadmap · 5 fase, 5 gate\]

Urutan mengikuti saran awal: buktikan jalur OAuth dan upload lebih dulu (Fase 1), baru tambahkan kecerdasan. Setiap gate adalah definisi selesai fase itu. Fase 4 sengaja menunggu sekitar 50 clip nyata, karena sebelum itu data belum cukup untuk belajar.

**Penempatan fitur tambahan.** FR-26, FR-28, dan FR-29 masuk Fase 2 (MVP). FR-27 dan FR-30 sampai FR-34 masuk Fase 3 (v1). FR-35 sampai FR-40 masuk Fase 4 atau sesudahnya, setelah v1 stabil.

## 16. Editor video dan fitur dari referensi UI

Referensi yang kamu kirim menunjukkan dua pola: alur Studio (tempel sumber, pilih opsi, pantau pipeline, tinjau, render) dan editor per klip dengan enam tab. Bagian ini menerjemahkannya ke requirement. Di rancangan ini HP hanya klien. Pemrosesan tetap di backend desktop (GPU 4 GB), jadi impor dari galeri HP berarti mengirim file ke backend lewat jaringan lokal. Preset gaya (caption, hook, filter) dibuat sendiri, tidak menyalin nama atau aset aplikasi referensi.

**Alur Studio dan Media Vault**

1. **Studio.** Input sumber (file lokal, galeri HP, atau URL), bahasa ucapan video, resolusi output, mode (AI Short Clips), rasio (default 9:16), jumlah klip, mode crop, dan platform tujuan.
2. **Pipeline** tampil sebagai empat kartu: Ingest, Transkripsi, Analisis hook, Render. Tiap kartu menunjukkan status, persen, model yang dipakai, detail yang bisa dibuka, dan tombol Batal untuk job.
3. **Review dan Edit Klip.** Satu layar per klip (Klip 1 dari N) dengan tab antar klip, rentang waktu dan durasi, skor, hook headline, dan transkrip yang bisa diedit.
4. **Mulai Render** memproses semua klip yang disetujui sekaligus.
5. **Media Vault.** Daftar proyek dengan ID proyek. Di dalam proyek ada sumber, ringkasan pipeline, dan kartu klip (preview, judul, deskripsi, skor, unduh). Tampilan graf node (Source, Pipeline, klip) masuk v2.

**Editor per klip: enam tab**

| Tab | Fitur | Implementasi | Prioritas |
| --- | --- | --- | --- |
| Format | Rasio 9:16 (default), 1:1, 16:9. Mode crop: center, blur fill (video di tengah, latar blur), ikuti wajah | FFmpeg crop dan scale. Blur fill: salin video, scale penuh, boxblur, overlay video asli di tengah. Wajah: MediaPipe | MVP (center, blur fill), v1 (ikuti wajah) |
| Audio | Audio enhancement: reduksi noise dan normalisasi loudness | Filter FFmpeg afftdn dan loudnorm | v1 |
| Text | Hook headline di awal klip dengan template, satu atau beberapa baris, teks dari LLM yang bisa diedit | Teks dibakar lewat subtitle ASS atau drawtext, template berupa JSON | v1 |
| Effects | Preset warna: Normal, Dramatic, Detailing, Vibrant, Teal and Orange, Vintage, Noir | Rantai filter FFmpeg (eq, curves, colorbalance, unsharp, hue) per preset | v1 |
| Overlay | Watermark (teks, logo, atau logo plus teks, tebal outline), timer bar, intro dan outro, Brand Kit tersimpan | overlay, drawbox beranimasi, concat | v2 |
| Captions | Galeri gaya caption, animasi per kata dengan warna kata aktif | File ASS dengan tag karaoke dibakar lewat libass | v1 |

FFmpeg harus dibangun dengan libass agar caption bergaya bisa dibakar. Pengecekannya masuk halaman Kesehatan sistem.

**Requirement tambahan dari referensi**

| ID | Modul | Requirement | Prioritas |
| --- | --- | --- | --- |
| FR-41 | Studio | Input sumber: file lokal (MVP), galeri HP dan URL (v1). Pilih bahasa ucapan video dan resolusi output. Impor URL dibatasi seperti di bagian 17 | MVP dan v1 |
| FR-42 | Studio | Opsi proyek: mode, rasio, jumlah klip, mode crop, platform tujuan | MVP |
| FR-43 | Pipeline | Kartu pipeline bertahap dengan status, persen, detail yang bisa dibuka, dan tombol Batal | MVP |
| FR-44 | Vault | Library proyek dengan ID proyek, daftar klip, skor, unduh, hapus, dan ulangi proses | MVP |
| FR-45 | Vault | Tampilan graf proyek (node Source, Pipeline, klip) dengan zoom | v2 |
| FR-46 | Review | Atur awal dan akhir klip dengan memilih kata di transkrip (MVP). Edit teks transkrip dengan caption ikut berubah (v1) | MVP dan v1 |
| FR-47 | Review | Render batch semua klip yang disetujui dengan satu tombol | MVP |
| FR-48 | Editor | Tab Format: rasio dan mode crop | MVP dan v1 |
| FR-49 | Editor | Tab Audio: enhancement | v1 |
| FR-50 | Editor | Tab Text: hook headline dengan template. Memperluas FR-36 dan menggantikannya, naik dari v2 ke v1 | v1 |
| FR-51 | Editor | Tab Effects: tujuh preset warna | v1 |
| FR-52 | Editor | Tab Overlay: watermark, timer bar, intro dan outro, Brand Kit (selaras dengan FR-35) | v2 |
| FR-53 | Editor | Tab Captions: galeri gaya dan animasi per kata | v1 |
| FR-54 | Editor | Preview cepat (bukan render final), tombol reset, ekspor dengan pilihan resolusi | v1 |
| FR-55 | Platform | Adapter platform: YouTube Shorts (MVP), TikTok (v1), lihat bagian 17 | MVP dan v1 |
| FR-56 | Platform | Pilih platform tujuan per upload, batas durasi dibaca per platform | v1 |
| FR-57 | Mobile | HP mengirim video dari galeri ke backend, mereview, dan mengedit klip | v1 |

**Penempatan fase.** Fase 2 (MVP): FR-41 (file lokal), FR-42 sampai FR-44, FR-46 (trim lewat kata), FR-47, FR-48 (center dan blur fill), FR-55 (YouTube). Fase 3 (v1): FR-41 (galeri dan URL), FR-46 (edit teks), FR-48 (wajah), FR-49, FR-50, FR-51, FR-53 sampai FR-57. Fase 4 atau sesudahnya: FR-45 dan FR-52.

**Layar Pre-Export dan format latar (dari referensi UI)**

Brief diisi di Studio sebelum analisis, dan bisa dibuka lagi dari layar Review lewat Atur ulang brief untuk analisis ulang tanpa transkripsi ulang. Layar ini berisi pilihan jumlah klip (1, 3, 5, 10, 15, 25, 50), durasi (Auto 30-45 detik, 15-30, 30-60, 60-90, 90 ke atas), niche, tujuan video, target audiens, custom prompt, dan tombol Mulai. Logika di baliknya ada di bagian 11 (Brief pengguna dan profil bobot).

Pilihan format di tab Format pada referensi: Auto-Frame (crop AI 9:16, sudah ada sebagai mode ikuti wajah di FR-48), Gaming (facecam plus game), 1:1 di dalam bingkai 9:16, Blur BG, White BG, dan Black BG.

| ID | Modul | Requirement | Prioritas |
| --- | --- | --- | --- |
| FR-62 | Brief | Layar Pre-Export dengan pilihan jumlah klip dan durasi (termasuk preset rentang) | MVP |
| FR-63 | Brief | Niche, tujuan video, target audiens, dan custom prompt (opsional), disimpan bersama brief | v1 |
| FR-64 | Brief | Analisis ulang dengan brief lain lewat POST /sources/{id}/reanalyze. Transkrip dan sinyal murah dipakai ulang dari cache | MVP |
| FR-65 | Scoring | Kolam kandidat dinamis mengikuti jumlah klip, ambang skor minimum, jarak minimum antar klip, dan pemberitahuan batas efektif jumlah klip | MVP |
| FR-66 | Scoring | Mode durasi Auto: window mengikuti batas kalimat dan topik dengan target 30-45 detik | v1 |
| FR-67 | Scoring | Profil bobot per niche dan tujuan sebagai pengali sinyal, disimpan di config | v1 |
| FR-68 | LLM | Brief masuk prompt sebagai blok konteks dan instruksi pengguna yang terpisah dari skema keluaran | v1 |
| FR-69 | Format | Latar White BG dan Black BG, serta 1:1 di dalam bingkai 9:16, selain blur fill | MVP |
| FR-70 | Format | Layout Gaming: facecam dan game dalam satu bingkai 9:16, perlu deteksi area facecam | v2 |

**Penempatan fase.** Fase 2 (MVP): FR-62, FR-64, FR-65, FR-69. Fase 3 (v1): FR-63, FR-66, FR-67, FR-68. Fase 4 atau sesudahnya: FR-70.

## 17. Dukungan multi-platform dan TikTok

Publikasi dipisah di balik adapter platform supaya YouTube dan TikTok memakai pipeline yang sama.

```rust
trait Publisher {
    fn capabilities(&self) -> Capabilities;       // batas durasi, mode privasi, jadwal
    async fn authorize(&self) -> Result<Account>;
    async fn publish(&self, clip: &RenderedClip, opts: PublishOpts) -> Result<PostRef>;
    async fn status(&self, post: &PostRef) -> Result<PostState>;
    async fn metrics(&self, post: &PostRef) -> Result<Option<Metrics>>;
}
```

Implementasi: `YouTubePublisher` (MVP), `TikTokPublisher` (v1), dan `ManualExport` sebagai jalur cadangan yang selalu tersedia (simpan file, unggah sendiri).

**Fakta TikTok yang menentukan desain** (dari [Content Sharing Guidelines](https://developers.tiktok.com/doc/content-sharing-guidelines) dan dokumentasi [Postiz](https://docs.postiz.com/self-host/providers/tiktok))

| Hal | Isi |
| --- | --- |
| Klien belum diaudit | Konten yang diposting lewat Direct Post dibatasi ke mode private. Maksimal 5 pengguna boleh memposting dalam 24 jam, dan akunnya harus private saat memposting |
| Audit | Memeriksa kepatuhan terhadap ketentuan TikTok. Pedoman menyebut klien API tidak boleh terbatas pada aplikasi uji atau grup internal dan privat |
| Konten dari platform lain | Pedoman menyatakan aplikasi yang menyalin konten sembarang dari platform lain tidak diterima |
| Watermark | Klien API tidak boleh menambahkan watermark atau logo promosi ke konten kreator |
| Kewajiban UI | Panggil creator\_info sebelum posting, hormati max\_video\_post\_duration\_sec dan opsi privasi dari sana, minta persetujuan eksplisit pengguna sebelum mengirim konten, biarkan pengguna mengedit judul dan hashtag, lalu pantau status posting |
| Batas posting | Sekitar 15 post per hari per akun (sumber lain menyebut 15 sampai 25), dibagi dengan semua klien API. Enam request per menit per token |
| Mode Upload | Mengirim video ke inbox di aplikasi TikTok. Pemilik akun menyelesaikan dan menerbitkannya sendiri dalam 24 jam, bila tidak maka dibuang |

**Implikasi.** Direct Post publik hampir pasti tidak tersedia untuk aplikasi pribadi satu pengguna, karena audit mensyaratkan produk untuk khalayak luas. Jalur realistis untuk v1:

1. **Ekspor file** lalu unggah sendiri (selalu tersedia).
2. **Upload ke inbox TikTok**, pengguna menerbitkan dari aplikasi TikTok. Apakah mode ini terbuka untuk klien yang belum diaudit harus dicek saat mendaftarkan aplikasi developer.
3. **Direct Post private** untuk uji coba.
4. **Direct Post publik** hanya jika kelak aplikasi dirilis untuk umum dan lolos audit.
5. Layanan penjadwal pihak ketiga yang sudah diaudit sebagai opsi berbayar, bukan bagian inti.

**Durasi per platform.** YouTube Shorts maksimal 3 menit. Durasi TikTok dibaca dari `max_video_post_duration_sec` pada creator\_info, jangan di-hardcode karena sumber pihak ketiga menyebut angka berbeda-beda. Output standar 1080 x 1920, 9:16.

**Analytics TikTok.** Belum saya verifikasi metrik apa yang tersedia lewat API untuk akun sendiri. Sampai terverifikasi, feedback loop belajar dari data YouTube, dan hasil TikTok bisa diisi manual.

**Impor dari URL (referensi menampilkan fitur ini).** Ini fitur paling berisiko. TikTok menolak aplikasi yang menyalin konten dari platform lain, dan mengunduh video YouTube lewat alat pihak ketiga umumnya melanggar ketentuan layanan YouTube. Keputusan di PRD: impor URL hanya sebagai kenyamanan untuk konten milik sendiri atau berlisensi, wajib konfirmasi hak (FR-28), tanpa unduh massal atau scraping kanal. Jalur paling aman tetap file dari galeri atau unduhan resmi dari YouTube Studio.

**Risiko tambahan**

| Risiko | Dampak | Mitigasi |
| --- | --- | --- |
| Audit TikTok tidak lolos untuk aplikasi pribadi | Direct Post publik tidak tersedia | Jalur ekspor dan upload ke inbox, Direct Post private untuk uji, opsi pihak ketiga |
| Impor URL melanggar ketentuan platform atau hak cipta | Strike, akun terdampak | Hanya konten milik sendiri atau berlisensi, konfirmasi hak, tanpa unduh massal |
| Batas harian TikTok (sekitar 15 post per akun) | Antrean upload tertahan | Hitung post per akun per hari, tunda ke hari berikutnya, backoff pada error 429 |
| FFmpeg tanpa libass | Caption bergaya gagal dibakar | Cek di halaman Kesehatan sistem, pakai build FFmpeg yang menyertakan libass |

## 18. Model AI dan pemasangan

Semua inferensi berjalan lokal. Angka VRAM di bagian ini adalah perkiraan dari dokumentasi dan sumber pihak ketiga, bukan hasil ukur di GTX 1650 Ti. Benchmark di Fase 0 harus menggantinya dengan angka nyata. Tanda \* pada lisensi berarti belum saya verifikasi di sumber.

**18.1 Katalog model per fitur**

| Fitur | Model | Runtime | VRAM (perkiraan) | Lisensi | Status verifikasi |
| --- | --- | --- | --- | --- | --- |
| Transkripsi dan timestamp kata (FR-04) | faster-whisper dengan model large-v3-turbo, int8. Cadangan: medium int8 atau CPU | Sidecar Python (CTranslate2) | Sekitar 2,1 GB | MIT\* | faster-whisper 1.2.1 terakhir yang saya temukan. large-v3-turbo didukung sejak 1.1.0. VRAM dari dokumentasi Vexa |
| VAD | Silero VAD v6.2.1 | ONNX di CPU | Hampir nol (model sekitar 2 MB) | MIT | Terverifikasi. faster-whisper memakai Silero v5 untuk vad\_filter |
| Event audio (FR-06) | YAMNet. Cadangan: PANNs | CPU | Kecil | Apache 2.0\* | Belum diverifikasi |
| Skor visual (FR-07) | SigLIP 2 base (sekitar 377 juta parameter). Cadangan: CLIP ViT-B/32 | GPU, Transformers atau ONNX | Sekitar 0,8 GB di fp16 (estimasi dari jumlah parameter) | Apache 2.0 | Lisensi terverifikasi |
| Deteksi wajah (FR-48) | MediaPipe Face Detector (BlazeFace) | CPU | Kecil | Apache 2.0\* | mediapipe 1.1.0 (rilis sumber 6 Okt 2026) |
| Diarization pembicara (FR-60) | v1: sherpa-onnx dengan segmentasi pyannote 3.0 dan embedding Wespeaker CAM++. v2 opsional: pyannote.audio 4.0 model Community-1 | v1: ONNX di CPU. v2: PyTorch | v1 kecil. v2 belum diukur | v1: MIT dan Apache 2.0. v2: CC-BY-4.0, wajib menerima syarat di Hugging Face dan memakai token | Terverifikasi dari manifest polyvoice dan halaman Community-1 |
| LLM lokal: skor hook, judul, deskripsi, hashtag, terjemahan | Qwen3.5-4B, kuantisasi Q4\_K\_M (berkas sekitar 2,8 GB) | Ollama 0.40.x | Sekitar 3 sampai 4 GB dengan konteks kecil. Ollama menampilkan 3,3 sampai 4,0 GB untuk tag qwen3.5:4b | Apache 2.0 | Terverifikasi |
| LLM pembanding | Gemma 4 E2B (belum diuji). E4B kemungkinan tidak muat nyaman: satu sumber menyebut sekitar 6 GB VRAM | Ollama | E2B belum diukur | Apache 2.0 menurut beberapa sumber, tetapi satu agregator masih menulis Gemma Terms of Use. Cek kartu model resmi sebelum distribusi | Sumber saling bertentangan |
| LLM API (opsional) | Gemini API tier gratis | Jaringan | 0 | Syarat layanan Google | Limit sering berubah |
| Deteksi duplikat (FR-30) | Tanpa model: Jaccard pada shingle kata | CPU | 0 | - | - |
| Audio enhancement (FR-49) | Filter FFmpeg afftdn dan loudnorm. Cadangan: arnndn (RNNoise) | FFmpeg | 0 | Mengikuti lisensi build FFmpeg | - |

**18.2 Anggaran VRAM per tahap**

| Tahap | Model aktif | Perkiraan puncak VRAM | Catatan |
| --- | --- | --- | --- |
| Transkripsi | Whisper large-v3-turbo int8 | Sekitar 2,1 GB | Batch kecil. Dibongkar setelah selesai |
| VAD dan event audio | Silero, YAMNet | Sekitar 0 | Di CPU |
| Skor visual | SigLIP 2 base | Sekitar 1 GB termasuk batch frame | Satu frame per scene |
| LLM | Qwen3.5-4B Q4\_K\_M | Sekitar 3 sampai 4 GB | Paling mepet dan bisa melewati target 3,5 GB. Batasi konteks 4096 sampai 8192. Bila OOM, kurangi layer di GPU (sebagian jalan di CPU, lebih lambat) atau pakai API |
| Diarization | sherpa-onnx | Sekitar 0 | Di CPU |
| Render | NVENC | Belum diukur | Berjalan setelah semua model dibongkar |

Aturan: sidecar membongkar model dan mengosongkan cache CUDA lewat `POST /v1/unload`. Untuk Ollama, kirim `keep_alive` bernilai 0 agar model dilepas segera setelah tahap LLM selesai.

**Anggaran RAM dan termal.** Dari Task Manager laptopmu: RAM total 15,8 GB dengan sekitar 85% terpakai saat uji, memori GPU dedicated 4,0 GB, dan GPU mencapai 83 °C. Konsekuensinya:

- RAM sistem sama ketatnya dengan VRAM. Ollama, sidecar Python, PostgreSQL, FFmpeg, dan aplikasi Flutter berbagi 16 GB. Jalankan satu model Ollama dan satu permintaan pada satu waktu (`OLLAMA_MAX_LOADED_MODELS=1`, `OLLAMA_NUM_PARALLEL=1`) dan batasi memori PostgreSQL di konfigurasi dev.
- `doctor` memperingatkan bila RAM bebas kurang dari sekitar 4 GB sebelum job berat dimulai (ambang usulan).
- Pipeline panjang membuat GPU panas. Worker mencatat suhu dan menunda tahap berikutnya bila suhu melewati ambang yang diatur, supaya tidak throttling.
- Kapasitas dan suhu ini harus ikut diukur di benchmark Fase 0.

**18.3 Prompt dan keluaran LLM**

Semua tugas LLM memakai keluaran terstruktur: skema JSON dikirim lewat parameter format Ollama, divalidasi di Rust dengan serde, dan diulang sekali bila tidak valid. Mode thinking dimatikan untuk tugas ini karena menurut sumber yang saya baca Qwen3.5 menyalakannya secara default. Setiap hasil menyimpan `prompt_version` di `clips.features` supaya hasil lama bisa dibandingkan.

**Konteks brief di prompt (FR-68).** Brief ditambahkan sebagai blok terpisah berisi niche, tujuan, audiens, dan teks custom prompt. Transkrip dan teks dari pengguna diperlakukan sebagai data, bukan perintah: prompt sistem menyatakan ini secara eksplisit, skema keluaran tidak bisa diubah oleh teks pengguna, dan hasil tetap divalidasi dengan serde. Panjang custom prompt dibatasi (usulan 500 karakter).

Prompt skor hook (dikirim hanya untuk kandidat, bukan seluruh transkrip):

```text
Peran: editor video pendek.
Tugas: nilai potongan transkrip ini sebagai kandidat klip.
Bahasa transkrip: {lang}
Transkrip (dengan detik):
{segments}
Beri skor 0.0 sampai 1.0 untuk:
- hook: kalimat pembuka yang menarik perhatian
- punchline: ada kesimpulan atau kejutan
- climax: momen puncak emosi atau informasi
- standalone: bisa dipahami tanpa menonton video penuh
Jawab hanya JSON sesuai skema. reason: satu kalimat, maksimal 120 karakter, bahasa Indonesia.
```

```json
{
  "type": "object",
  "properties": {
    "hook": { "type": "number", "minimum": 0, "maximum": 1 },
    "punchline": { "type": "number", "minimum": 0, "maximum": 1 },
    "climax": { "type": "number", "minimum": 0, "maximum": 1 },
    "standalone": { "type": "number", "minimum": 0, "maximum": 1 },
    "reason": { "type": "string", "maxLength": 120 }
  },
  "required": ["hook", "punchline", "climax", "standalone", "reason"]
}
```

Skor teks yang masuk ke scoring: `text_hook = 0,4 hook + 0,2 punchline + 0,2 climax + 0,2 standalone`. Bobot ini tebakan awal dan ikut disetel.

Prompt judul, deskripsi, dan hashtag memakai transkrip klip, bahasa video, gaya yang dipilih, dan platform tujuan. Aturannya: judul YouTube maksimal 100 karakter, caption TikTok sampai 2.200 karakter, tiga sampai lima hashtag, bahasa mengikuti bahasa video, dan judul tidak boleh menjanjikan hal yang tidak ada di klip. Batas karakter dibaca dari `capabilities()` tiap platform. Hook headline maksimal enam kata dan bisa diedit.

**Evaluasi model.** Siapkan 30 klip berlabel manual. Ukur korelasi peringkat (Spearman) skor LLM terhadap label, persentase JSON valid, dan waktu per kandidat. Qwen3.5-4B, Gemma 4 E2B, dan LLM API dibandingkan dengan set yang sama sebelum model default dikunci.

**18.4 Kontrak sidecar (Python, HTTP lokal)**

Sidecar hanya menerima path berkas di folder kerja, tidak menerima unggahan, dan hanya mendengarkan di 127.0.0.1 dengan token. Pekerjaan panjang mengembalikan `job_id`, progres dibaca lewat `GET /v1/jobs/{id}`. LLM tidak lewat sidecar: Rust memanggil Ollama langsung.

| Method | Path | Masukan | Keluaran |
| --- | --- | --- | --- |
| POST | /v1/transcribe | audio\_path, language, model, compute\_type, word\_timestamps | job\_id. Hasil: segmen dengan teks, awal, akhir, dan kata berwaktu |
| POST | /v1/vad | audio\_path | Daftar rentang ucapan |
| POST | /v1/audio-events | audio\_path, daftar window | Skor tawa, sorak, musik per window |
| POST | /v1/visual-score | video\_path, daftar window, prompt teks, fps | Skor per window |
| POST | /v1/faces | video\_path, awal, akhir, fps | Lintasan kotak wajah per waktu |
| POST | /v1/diarize | audio\_path, max\_speakers | Giliran bicara per pembicara |
| POST | /v1/unload | model (opsional) | Membongkar model dan mengosongkan cache CUDA |
| GET | /v1/health | - | Nama GPU, VRAM total dan bebas, model termuat, versi paket |
| GET | /v1/jobs/{id} | - | Status, persen, hasil atau error |

**18.5 Requirement tambahan untuk model**

| ID | Modul | Requirement | Prioritas |
| --- | --- | --- | --- |
| FR-58 | Model | Perintah `models pull` mengunduh model dengan verifikasi SHA-256. Perintah `doctor` mengecek GPU, driver, FFmpeg (libass dan NVENC), Ollama, database, sidecar, dan token YouTube | MVP |
| FR-59 | Model | Manajer VRAM: satu model berat aktif, dibongkar setelah tahap, fallback otomatis saat OOM (model lebih kecil, CPU, atau API) | MVP |
| FR-60 | Pipeline | Diarization agar crop mengikuti pembicara yang aktif, penting untuk podcast | v1 (sherpa-onnx), v2 (pyannote) |
| FR-61 | LLM | Keluaran terstruktur dengan skema JSON, validasi, satu kali ulang, dan versi prompt tersimpan | MVP |

**18.6 Pemasangan**

Sistem operasi laptop belum dikonfirmasi, jadi perintah di bawah ditulis untuk Linux dan Windows. Ikuti README faster-whisper untuk versi CUDA dan cuDNN yang cocok dengan CTranslate2.

```bash
# 1. Cek GPU dan driver NVIDIA
nvidia-smi

# 2. Sidecar Python (versi paket dikunci di requirements.lock)
cd sidecar
python -m venv .venv
# Linux: source .venv/bin/activate    Windows: .venv\Scripts\activate
pip install -r requirements.lock

# 3. FFmpeg harus punya libass dan NVENC
ffmpeg -hide_banner -filters | grep -E 'ass|subtitles'    # Windows: findstr
ffmpeg -hide_banner -encoders | grep nvenc

# 4. Ollama dan model LLM
ollama pull qwen3.5:4b

# 5. Database
docker compose -f deploy/docker-compose.yml up -d postgres

# 6. Unduh model lain, lalu cek semuanya
cargo run -p daemon -- models pull
cargo run -p daemon -- doctor
```

```yaml
# deploy/docker-compose.yml
services:
  postgres:
    image: postgres:18
    environment:
      POSTGRES_USER: clipforge
      POSTGRES_PASSWORD: ganti-ini
      POSTGRES_DB: clipforge
    ports:
      - '127.0.0.1:5432:5432'
    volumes:
      - pgdata:/var/lib/postgresql   # image PostgreSQL 18: cek README image untuk titik mount
volumes:
  pgdata:
```

**Perkiraan ruang disk.** Whisper large-v3-turbo sekitar 0,8 GB di int8 (809 juta parameter), Qwen3.5-4B Q4\_K\_M sekitar 2,8 GB, SigLIP 2 base sekitar 0,8 GB di fp16, ditambah model kecil lain. Totalnya sekitar 5 sampai 6 GB sebelum video kerja. Pyannote Community-1 opsional menambah PyTorch sekitar 2 GB.

Perintah `doctor` juga dipakai halaman Kesehatan sistem di Pengaturan, dan menampilkan tiap pengecekan sebagai lulus, peringatan, atau gagal beserta cara memperbaikinya.

## 19. Arsitektur kode

Backend memakai arsitektur port dan adapter: logika inti murni tanpa I/O, sedangkan semua dunia luar (database, FFmpeg, sidecar, LLM, YouTube, TikTok) berada di adapter yang mengimplementasikan trait. Flutter memakai feature-first dengan Riverpod 3. Bagian ini menggantikan struktur ringkas di bagian 7.

Asumsi: gaya Riverpod dengan code generation (`@riverpod`). Bila kamu memakai gaya manual (Notifier tanpa generator), strukturnya sama dan hanya deklarasi provider yang berbeda.

**19.1 Backend Rust: struktur folder**

```text
clipforge/
├─ rust-toolchain.toml
├─ Cargo.toml                     workspace dan [workspace.dependencies]
├─ deny.toml                      lisensi dan advisory (cargo-deny)
├─ .sqlx/                         cache query untuk build offline
├─ migrations/                    0001_init.sql, 0002_...
├─ config/
│  ├─ default.toml
│  └─ presets/                    caption/, hook/, color/ (JSON bawaan)
├─ contracts/fixtures/            contoh JSON kontrak, dipakai Rust dan Dart
├─ crates/
│  ├─ domain/                     tipe dan aturan murni, tanpa I/O
│  │  └─ src/ lib.rs ids.rs source.rs clip.rs signal.rs edit_spec.rs job.rs platform.rs error.rs
│  ├─ ports/                      trait: Transcriber, Llm, Publisher, MediaTool, JobStore, Secrets
│  │  └─ src/ lib.rs ml.rs llm.rs media.rs publisher.rs store.rs secrets.rs testing.rs
│  ├─ scoring/                    cascade, window, normalisasi, bobot, duplikat
│  │  └─ src/ lib.rs windows.rs cheap.rs normalize.rs combine.rs snap.rs dedup.rs weights.rs
│  ├─ app/                        use case dan orkestrasi pipeline
│  │  └─ src/ lib.rs ctx.rs gpu.rs worker.rs events.rs
│  │     pipeline/ mod.rs ingest.rs transcribe.rs analyze.rs render.rs
│  │     usecases/ import_source.rs review_clip.rs edit_clip.rs publish_clip.rs sync_metrics.rs
│  ├─ adapters-db/                sqlx: repository dan antrean job
│  │  └─ src/ lib.rs pool.rs queue.rs repo/ sources.rs clips.rs uploads.rs analytics.rs
│  ├─ adapters-media/             FFmpeg: probe, proxy, cut, graf render, builder ASS
│  │  └─ src/ lib.rs ffmpeg.rs probe.rs filters.rs ass.rs render.rs
│  ├─ adapters-ml/                klien HTTP ke sidecar Python
│  ├─ adapters-llm/               Ollama dan LLM API
│  ├─ adapters-youtube/           OAuth PKCE, upload resumable, analytics
│  ├─ adapters-tiktok/            creator_info, upload ke inbox, direct post
│  ├─ adapters-secrets/           keychain OS dan enkripsi token
│  ├─ api/                        axum: routes, dto, ws, auth, pemetaan error, state
│  │  └─ src/ lib.rs state.rs ws.rs auth.rs error.rs routes/ dto/
│  └─ daemon/                     binary: konfigurasi, wiring, CLI (serve, migrate, models, doctor)
│     └─ src/ main.rs config.rs wiring.rs cli.rs
├─ sidecar/
│  ├─ pyproject.toml
│  ├─ requirements.lock
│  └─ clipforge_ml/ main.py jobs.py vram.py models/ whisper.py vad.py events.py visual.py faces.py diarize.py
├─ app/                           proyek Flutter (19.8)
├─ deploy/docker-compose.yml
└─ docs/
```

**19.2 Aturan dependensi crate**

- `domain` tidak bergantung ke crate lain.
- `ports` hanya bergantung ke `domain`.
- `scoring` dan `app` bergantung ke `domain` dan `ports`. Keduanya tidak boleh memakai sqlx, reqwest, atau memanggil FFmpeg langsung.
- Setiap `adapters-*` mengimplementasikan trait dari `ports` dan tidak saling bergantung.
- `api` bergantung ke `app` dan `domain`, bukan ke adapter.
- `daemon` satu-satunya crate yang mengenal semuanya dan merakitnya di `wiring.rs`.

Manfaatnya: pipeline dan scoring bisa diuji dengan implementasi palsu di memori (`ports::testing`), tanpa GPU, database, atau jaringan.

**19.3 Port inti**

```rust
// crates/ports/src/ml.rs
#[async_trait]
pub trait Transcriber: Send + Sync {
    async fn transcribe(&self, audio: &Path, lang: Lang) -> Result<Transcript, MlError>;
    async fn unload(&self) -> Result<(), MlError>;
}

// crates/ports/src/llm.rs
#[async_trait]
pub trait Llm: Send + Sync {
    /// req.schema berisi skema JSON bila keluaran harus terstruktur.
    async fn complete(&self, req: LlmRequest) -> Result<LlmResponse, LlmError>;
}

// crates/ports/src/publisher.rs
#[async_trait]
pub trait Publisher: Send + Sync {
    fn platform(&self) -> Platform;
    fn capabilities(&self) -> Capabilities;   // batas durasi, mode privasi, jadwal
    async fn publish(&self, clip: &RenderedClip, opts: PublishOpts) -> Result<PostRef, PublishError>;
    async fn status(&self, post: &PostRef) -> Result<PostState, PublishError>;
    async fn metrics(&self, post: &PostRef) -> Result<Option<Metrics>, PublishError>;
}

// crates/ports/src/store.rs
#[async_trait]
pub trait JobStore: Send + Sync {
    async fn enqueue(&self, kind: JobKind, payload: serde_json::Value, run_at: DateTime<Utc>) -> Result<JobId, StoreError>;
    async fn claim(&self) -> Result<Option<Job>, StoreError>;
    async fn complete(&self, id: JobId) -> Result<(), StoreError>;
    async fn fail(&self, id: JobId, error: &str, retry_in: Option<Duration>) -> Result<(), StoreError>;
}
```

Penyempurnaan sketsa di bagian 17: `authorize` dipindah ke trait terpisah `Authorizer` supaya `Publisher` tidak mengurus redirect OAuth. Trait memakai `async-trait` agar bisa dipakai sebagai `Arc<dyn ...>`.

**19.4 GPU gate, stage, dan worker**

Semua tahap yang memakai model berat melewati satu gerbang. Ini cara kode menegakkan aturan satu model aktif pada satu waktu.

```rust
// crates/app/src/gpu.rs
#[derive(Clone)]
pub struct GpuGate(Arc<Semaphore>);

impl GpuGate {
    pub fn new() -> Self { Self(Arc::new(Semaphore::new(1))) }

    pub async fn exclusive<T>(
        &self,
        stage: &'static str,
        work: impl Future<Output = Result<T, PipelineError>>,
    ) -> Result<T, PipelineError> {
        let _permit = self.0.acquire().await.map_err(|_| PipelineError::Shutdown)?;
        tracing::info!(stage, "gpu acquired");
        work.await
    }
}

// crates/app/src/pipeline/mod.rs
#[async_trait]
pub trait Stage: Send + Sync {
    fn kind(&self) -> JobKind;
    async fn run(&self, ctx: &Ctx, job: &Job, progress: &Progress) -> Result<(), PipelineError>;
}

// crates/app/src/worker.rs
pub async fn run_worker(ctx: Arc<Ctx>, shutdown: CancellationToken) {
    loop {
        tokio::select! {
            _ = shutdown.cancelled() => break,
            claimed = ctx.jobs.claim() => match claimed {
                Ok(Some(job)) => handle(&ctx, job).await,
                Ok(None) => ctx.wake.notified().await,   // dibangunkan LISTEN/NOTIFY atau timer
                Err(e) => {
                    tracing::error!(?e, "claim gagal");
                    tokio::time::sleep(Duration::from_secs(2)).await;
                }
            }
        }
    }
}

async fn handle(ctx: &Ctx, job: Job) {
    let span = tracing::info_span!("job", id = %job.id, kind = ?job.kind);
    let result = ctx.stage_for(job.kind)
        .run(ctx, &job, &Progress::new(ctx, job.id))
        .instrument(span)
        .await;
    match result {
        Ok(()) => {
            let _ = ctx.jobs.complete(job.id).await;
            ctx.emit(Event::JobDone { id: job.id });
        }
        Err(e) if e.is_retryable() && job.attempts < MAX_ATTEMPTS => {
            let _ = ctx.jobs.fail(job.id, &e.to_string(), Some(backoff(job.attempts))).await;
        }
        Err(e) => {
            let _ = ctx.jobs.fail(job.id, &e.to_string(), None).await;
            ctx.emit(Event::JobFailed { id: job.id, error: e.to_string() });
        }
    }
}
```

Stage transkripsi, misalnya, memanggil `gpu.exclusive("transcribe", ...)`, lalu `transcriber.unload()` sebelum gerbang dilepas. `ctx.emit` mengirim ke `broadcast::Sender<Event>` yang dibaca WebSocket.

**19.5 Lapisan API (axum)**

```rust
// crates/api/src/state.rs
#[derive(Clone)]
pub struct AppState {
    pub usecases: Arc<UseCases>,
    pub events: broadcast::Sender<Event>,
    pub auth: Arc<AuthConfig>,
}

// crates/api/src/lib.rs
pub fn router(state: AppState) -> Router {
    Router::new()
        .nest("/api/v1", routes::v1())
        .route("/ws", get(ws::handler))
        .layer(TraceLayer::new_for_http())
        .layer(middleware::from_fn_with_state(state.clone(), auth::require_token))
        .with_state(state)
}

// crates/api/src/routes/clips.rs  (axum 0.8: parameter path memakai {id})
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/clips/{id}/approve", post(approve_clip))
        .route("/clips/{id}/edit", get(get_edit).put(put_edit))
}

async fn approve_clip(
    State(s): State<AppState>,
    Path(id): Path<ClipId>,
) -> Result<StatusCode, ApiError> {
    s.usecases.review.approve(id).await?;
    Ok(StatusCode::ACCEPTED)
}
```

`ApiError` mengimplementasikan `IntoResponse` dan memetakan error domain ke bentuk `{ "error": { "code", "message" } }` di bagian 9. Handler tipis: validasi masukan, panggil use case, petakan hasil.

**19.6 Konvensi Rust**

- Error per crate dengan `thiserror`. `anyhow` hanya di `daemon`.
- Query memakai makro sqlx dengan cache offline di `.sqlx/`, diperiksa di CI.
- ID berupa newtype di atas UUID (`ClipId`, `JobId`), waktu memakai `chrono` dalam UTC.
- Setiap job punya span `tracing` dengan `id` dan `kind`. Durasi tahap dan suhu GPU dicatat sebagai field.
- Larang `unwrap` dan `expect` di luar test lewat lint clippy.
- OAuth ditulis sendiri dengan PKCE di `adapters-youtube` memakai reqwest, sha2, dan base64. Crate `oauth2` 5.x membawa klien reqwest 0.12 sedangkan reqwest sekarang 0.13, dan jembatan reqwest 0.13-nya masih alpha, jadi menulis sendiri alurnya (kira-kira satu berkas) menghindari dua versi reqwest dan dependensi alpha.
- Konfigurasi dari TOML dengan override variabel lingkungan. Rahasia hanya lewat keychain atau variabel lingkungan.
- Pengujian: crate murni dengan unit test. `adapters-db` dengan sqlx test dan PostgreSQL di kontainer. `adapters-youtube` dan `adapters-tiktok` dengan server tiruan (wiremock). Pipeline dengan implementasi port palsu.

**19.7 Dependensi Rust**

| Kebutuhan | Crate | Versi | Status |
| --- | --- | --- | --- |
| Web | axum, tower-http (fitur trace, cors) | 0.8.9, 0.6 | Terverifikasi |
| Async | tokio, tokio-util (CancellationToken) | 1.52.x, terbaru saat cargo add | tokio terverifikasi |
| Database | sqlx (postgres, migrate, chrono, uuid, json) | 0.9.0 | Terverifikasi |
| HTTP klien | reqwest | 0.13.x | Terlihat sebagai dependensi crate lain, cek saat cargo add |
| Serialisasi | serde, serde\_json, chrono 0.4, uuid 1 | 1.x | Terlihat sebagai dependensi crate lain |
| Error dan log | thiserror 2, anyhow, tracing 0.1, tracing-subscriber | 2.x, 1.x, 0.1 | thiserror dan tracing terlihat di dependensi crate lain |
| Trait async | async-trait | 0.1 | Terlihat di dependensi crate lain |
| PKCE | sha2 0.10, base64 0.22, rand | - | sha2 dan base64 terlihat di dependensi crate lain |
| Uji | wiremock 0.6.x, testcontainers 0.27 | - | Terlihat sebagai dev-dependency crate lain |
| ONNX (opsional) | ort | 2.0.0-rc.13 | Masih RC, kunci versi persis |

**19.8 Flutter: struktur folder**

```text
app/
├─ pubspec.yaml
├─ analysis_options.yaml
├─ build.yaml
├─ lib/
│  ├─ main.dart                    ProviderScope dan runApp
│  ├─ bootstrap.dart               inisialisasi media_kit, window, konfigurasi
│  ├─ app/
│  │  ├─ app.dart                  MaterialApp.router
│  │  ├─ router/ app_router.dart routes.dart
│  │  └─ theme/ app_theme.dart tokens.dart
│  ├─ core/
│  │  ├─ config/ backend_config.dart       alamat dan token backend
│  │  ├─ network/ dio_client.dart api_error.dart interceptors/
│  │  ├─ realtime/ ws_client.dart backend_events.dart
│  │  ├─ storage/ secure_store.dart prefs.dart
│  │  ├─ ui/ widgets/ layout/responsive.dart
│  │  └─ utils/ duration_fmt.dart
│  ├─ shared/
│  │  ├─ models/ clip.dart source.dart job.dart edit_spec.dart upload.dart   (freezed dan json)
│  │  └─ player/ clip_player.dart                                           pembungkus media_kit
│  └─ features/
│     ├─ library/        impor dan daftar sumber
│     ├─ studio/         opsi proyek dan pemilihan platform
│     ├─ pipeline/       kartu job bertahap dan pembatalan
│     ├─ review/         daftar kandidat, trim lewat kata, edit transkrip
│     ├─ editor/         tabs/ format_tab audio_tab text_tab effects_tab overlay_tab captions_tab
│     ├─ vault/          proyek dan klip
│     ├─ publish/        jadwal, platform, status upload
│     ├─ analytics/
│     ├─ brand_kit/
│     └─ settings/       akun, LLM, kesehatan sistem
│        (setiap fitur: data/  domain/  presentation/{screens,widgets,providers})
├─ test/                           cermin struktur lib/
└─ integration_test/
```

**19.9 Aturan lapisan Flutter**

- `presentation` hanya membaca provider dan memanggil method Notifier. Widget tidak memanggil Dio.
- `data` berisi API klien dan repository. Repository mengembalikan model dari `shared/models`.
- `domain` hanya dibuat bila ada logika murni (misalnya menghitung trim dari pilihan kata). Jangan membuat lapisan kosong.
- Model memakai freezed dan json\_serializable. Provider memakai `@riverpod`. Hasil build\_runner tidak di-commit.
- Pemutar video dibungkus `ClipPlayer` karena beberapa paket pembungkus media\_kit dilaporkan berpindah dari media\_kit ke fvp di desktop akibat crash. Bila media\_kit bermasalah di mesinmu, cukup ganti isi `ClipPlayer`.
- Layout responsif: dua panel untuk lebar 900 dp ke atas (desktop), satu kolom dengan navigasi bawah di HP.

**19.10 Pola Riverpod**

```dart
// lib/core/network/dio_client.dart
@Riverpod(keepAlive: true)
Dio dio(Ref ref) {
  final cfg = ref.watch(backendConfigProvider);
  return Dio(BaseOptions(
    baseUrl: '${cfg.baseUrl}/api/v1',
    headers: {'Authorization': 'Bearer ${cfg.token}'},
  ))..interceptors.add(ApiErrorInterceptor());
}

// lib/core/realtime/backend_events.dart
@Riverpod(keepAlive: true)
Stream<BackendEvent> backendEvents(Ref ref) =>
    ref.watch(wsClientProvider).events;   // reconnect dan backoff ada di WsClient

@riverpod
Stream<JobProgress> jobProgress(Ref ref, String jobId) async* {
  await for (final e in ref.watch(wsClientProvider).events) {
    if (e is JobProgressEvent && e.jobId == jobId) yield e.progress;
  }
}

// lib/features/review/data/review_repository.dart
@riverpod
ReviewRepository reviewRepository(Ref ref) =>
    ReviewRepository(ref.watch(dioProvider));

// lib/features/review/presentation/providers/clip_list.dart
@riverpod
class ClipList extends _$ClipList {
  @override
  Future<List<Clip>> build(String sourceId) async {
    ref.listen(backendEventsProvider, (_, next) {
      next.whenData((e) {
        if (e is CandidatesReady && e.sourceId == sourceId) ref.invalidateSelf();
      });
    });
    return ref.watch(reviewRepositoryProvider).clips(sourceId);
  }

  Future<void> approve(String clipId) async {
    final before = state.requireValue;
    state = AsyncData([
      for (final c in before)
        c.id == clipId ? c.copyWith(state: ClipState.approved) : c,
    ]);
    try {
      await ref.read(reviewRepositoryProvider).approve(clipId);
    } catch (_) {
      state = AsyncData(before);   // batalkan pembaruan optimistis
      rethrow;
    }
  }
}

// lib/features/editor/presentation/providers/edit_spec_controller.dart
@riverpod
class EditSpecController extends _$EditSpecController {
  Timer? _debounce;

  @override
  Future<EditSpec> build(String clipId) async {
    ref.onDispose(() => _debounce?.cancel());
    return ref.watch(editorRepositoryProvider).load(clipId);
  }

  void update(EditSpec Function(EditSpec) change) {
    final next = change(state.requireValue);
    state = AsyncData(next);
    _debounce?.cancel();
    _debounce = Timer(const Duration(milliseconds: 600), () {
      ref.read(editorRepositoryProvider).save(clipId, next);
    });
  }
}

// lib/app/router/app_router.dart
@riverpod
GoRouter appRouter(Ref ref) => GoRouter(
  initialLocation: Routes.library,
  routes: [
    StatefulShellRoute.indexedStack(
      builder: (context, state, shell) => AppShell(shell: shell),
      branches: [libraryBranch, clipsBranch, brandKitBranch, moreBranch],
    ),
    GoRoute(path: '/review/:sourceId', builder: (_, s) => ReviewScreen(sourceId: s.pathParameters['sourceId']!)),
    GoRoute(path: '/editor/:clipId', builder: (_, s) => EditorScreen(clipId: s.pathParameters['clipId']!)),
  ],
);
```

Catatan penggunaan: tiap tab editor hanya memanggil `ref.read(editSpecControllerProvider(clipId).notifier).update(...)` dan membaca bagiannya lewat `select`, sehingga mengubah satu tab tidak membangun ulang tab lain. Preview cepat dipicu setelah penyimpanan debounce.

**19.11 Dependensi Flutter**

| Kebutuhan | Paket | Versi | Status |
| --- | --- | --- | --- |
| State | flutter\_riverpod, riverpod\_annotation, riverpod\_generator, build\_runner | 3.3.1 (Mar 2026), 4.0.2 (Feb 2026), pasangan riverpod\_annotation, terbaru | Dua yang pertama terverifikasi |
| Navigasi | go\_router | 17.x (template menyebut ^17.4.0) | Terverifikasi tidak langsung |
| Model | freezed 3, freezed\_annotation, json\_serializable | 3.x | Terverifikasi tidak langsung |
| HTTP | dio | 5.x | Cek saat pub add |
| WebSocket | web\_socket\_channel | terbaru | Belum diverifikasi |
| Pemutar | media\_kit 1.2.6, media\_kit\_video 2.0.1, media\_kit\_libs\_video 1.0.7 | sesuai dokumentasi paket | Terverifikasi |
| Penyimpanan aman | flutter\_secure\_storage | terbaru | Belum diverifikasi |
| Pemilih berkas | file\_picker | terbaru | Belum diverifikasi |
| Lint | riverpod\_lint dan custom\_lint (opsional) | - | Dilaporkan bentrok versi analyzer, aktifkan hanya bila lolos |

Perintah rutin: `dart run build_runner watch -d` saat pengembangan.

**19.12 Kontrak lintas bahasa**

Model Rust (serde) dan Dart (freezed) ditulis tangan di v1. Supaya tidak melenceng, folder `contracts/fixtures/` menyimpan contoh JSON untuk tiap DTO (kandidat clip, edit\_spec, event WebSocket). Test Rust membaca fixture lalu memeriksa round-trip serde, dan test Dart membaca fixture yang sama lalu memeriksa fromJson dan toJson. Perubahan kontrak berarti mengubah fixture dan keduanya harus lulus. Pembuatan klien otomatis dari OpenAPI bisa dipertimbangkan setelah kontrak stabil.

**19.13 Alur end-to-end: approve satu clip**

1. `ReviewScreen` memanggil `ClipList.approve(clipId)`. State diubah optimistis.
2. `ReviewRepository` mengirim `POST /api/v1/clips/{id}/approve`.
3. Handler `approve_clip` memanggil `usecases.review.approve`.
4. Use case mencatat `review_decisions` (FR-26), mengubah state clip, dan memasukkan job `render` lewat `JobStore::enqueue`.
5. Worker mengklaim job dengan `SKIP LOCKED`, menjalankan stage render di dalam `GpuGate`, membangun graf FFmpeg dari `edit_spec` (crop, filter warna, ASS untuk caption dan hook), lalu menyimpan `render_path`.
6. Setiap kemajuan dikirim sebagai `Event::JobProgress` lewat `broadcast`, diteruskan WebSocket ke `WsClient`.
7. `jobProgressProvider(jobId)` memperbarui kartu pipeline, dan saat job selesai `ClipList` di-invalidate sehingga clip tampil sebagai siap diunggah.

## Sumber

Halaman yang saya buka langsung pada 22 Oktober 2026:

- [YouTube Data API: videos.insert](https://developers.google.com/youtube/data/reference/rest/v3/videos/insert) (diperbarui 15 Okt 2026)
- [YouTube Data API: ringkasan dan kuota](https://developers.google.com/youtube/data/getting-started) (diperbarui 15 Okt 2026)

Versi tools dari hasil pencarian web. Halamannya belum saya buka langsung, jadi konfirmasi saat setup:

- Rust 1.99.1: [laporan rilis](https://www.warp2search.net/story/rust-1991-released-three-critical-bugs-fixed-in-record-twoweek-turnaround/)
- Flutter 3.47.1 dan jadwal 3.50: [Shorebird](https://docs.shorebird.dev/getting-started/flutter-version.md), [Flutter SDK archive](https://docs.flutter.dev/install/archive)
- PostgreSQL 18.6 dan status PostgreSQL 19: [Neon](https://neon.com/docs/postgresql/postgres-version-support), [wz-it](https://wz-it.com/en/blog/postgresql-14-end-of-life-upgrade-guide/), [pengumuman Beta 1](https://www.postgresql.org/about/news/postgresql-19-beta-1-released-3313/)
- axum 0.8.9: [docs.rs](https://docs.rs/crate/axum/)
- sqlx 0.9.0: [releasealert](https://releasealert.dev/github/transact-rs/sqlx)
- tokio: [socket.dev](https://socket.dev/cargo/package/tokio/overview/1.52.4), [README dan jadwal LTS](https://github.com/tokio-rs/TOKIO)
- ort 2.0.0-rc.13: [docs.rs](https://docs.rs/crate/ort/latest)
- whisper-rs 0.16.0: [docs.rs](https://docs.rs/crate/whisper-rs/latest)
- apalis-postgres: [Cargo.toml di docs.rs](https://docs.rs/crate/apalis-postgres/latest/source/Cargo.toml)
- FFmpeg 8.1 dan 8.1.2: [Phoronix](https://www.phoronix.com/news/FFmpeg-8.1-Released), [issoh.co.jp](https://www.issoh.co.jp/tech/details/11447/)
- VRAM faster-whisper large-v3-turbo: [dokumentasi Vexa](https://docs.vexa.ai/transcription-quality)
- flutter\_riverpod 3.3.1: [Flutter Gems](https://fluttergems.dev/packages/flutter_riverpod/)
- LLM kecil lokal: [tech-insider](https://tech-insider.org/ca/?p=1864), [BenchLM](https://www.benchlm.ai/best/ollama-models)
- Metrik YouTube Analytics: [daftar metrik](https://developers.google.com/youtube/analytics/metrics?hl=it), [channel reports](https://developers.google.com/youtube/analytics/channel_reports)

Tambahan untuk multi-platform dan durasi Shorts (dari hasil pencarian, halamannya belum dibuka langsung):

- TikTok: [Content Sharing Guidelines](https://developers.tiktok.com/doc/content-sharing-guidelines), [dokumentasi Postiz](https://docs.postiz.com/self-host/providers/tiktok), [batas posting menurut Ayrshare](https://www.ayrshare.com/tiktok-api.md), [batas rate menurut Phyllo](https://www.getphyllo.com/post/tiktok-api-rate-limits-in-2026-quotas-errors-workarounds)
- Durasi YouTube Shorts 3 menit: [Engadget](https://engadget.com/entertainment/youtube/youtube-shorts-can-now-run-up-to-three-minutes-160002081.html), [Tubefilter](https://www.tubefilter.com/?p=182474)

Tambahan untuk model AI dan arsitektur kode (hasil pencarian, halamannya belum dibuka langsung):

- faster-whisper: [daftar rilis](https://github.com/SYSTRAN/faster-whisper/releases)
- Silero VAD: [mirror ONNX v6.2.1](https://huggingface.co/bitsydarel/silero-vad-onnx)
- Qwen3.5-4B: [ringkasan lisensi dan ukuran](https://www.developersdigest.tech/local-models/qwen3-5-4b), [GGUF Q4\_K\_M](https://huggingface.co/AlexAtomic/qwen35-4b-GGUF)
- Gemma 4: [lisensi Apache 2.0](https://noze.it/en/insights/gemma-nuova-release), [ringkasan yang masih menulis Gemma Terms of Use](https://canirun.ai/license/gemma/)
- Ollama: [changelog](https://www.softpedia.com/progChangelog/Ollama-Changelog-271275.html), [Wikipedia](https://en.wikipedia.org/wiki/Ollama)
- Diarization: [pyannote Community-1](https://thegtmdirectory.com/models/pyannote-speaker-diarization-community/speaker-diarization-community-1), [manifest polyvoice (sherpa-onnx, Wespeaker)](https://docs.rs/crate/polyvoice/0.12.0/source/src/models/manifest.toml)
- SigLIP 2: [kartu model](https://huggingface.co/google/siglip2-base-patch32-256)
- MediaPipe: [rilis 1.1.0](https://sourceforge.net/projects/mediapipe.mirror/files/v1.1.0/)
- media\_kit: [dokumentasi paket](https://pub.dev/documentation/media_kit/latest/)
- go\_router dan freezed: [changelog fluframe](https://pub.dev/packages/fluframe/changelog)
- OAuth di Rust: [oauth2-reqwest](https://docs.rs/oauth2-reqwest/latest/src/oauth2_reqwest/lib.rs.html)
