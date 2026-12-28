# ClipForge Mode Kedua — Worker Google Colab (T4) + Mesin Muse

Mode manual di PC Windows (`build.ps1`, GPU lokal) **tidak berubah**.
Mode kedua adalah jalur tambahan: backend Rust + Flutter web jalan di
mesin Linux Muse, sedangkan beban GPU — Faster-Whisper, person-matte,
remove-bg, face tracking, dan LLM Qwen2.5-7B — jalan di Google Colab
(GPU T4 sudah cukup) di belakang Cloudflare tunnel.

## Arsitektur

```
WhatsApp (user) ── link YouTube / instruksi ──► Muse
                                                  │ API lokal
┌──────────────── Mesin Muse (Linux) ─────────────▼──────────────────┐
│ Rust daemon :3000 (API + worker + queue Postgres SKIP LOCKED)      │
│ PostgreSQL :5432 · yt-dlp download · workspace video · render CPU  │
│ Flutter web :8080 (Library/Studio/Review/Editor)                   │
└──────────────┬─────────────────────────────────────────────────────┘
               │ HTTPS tunnel + Bearer token (CLIPFORGE_SIDECAR_TOKEN)
┌──────────────▼──────────── Google Colab (T4) ──────────────────────┐
│ Wrapper API: GET /health                                           │
│   POST /v1/remote/transcribe|faces|person-matte|remove-bg|         │
│        best_cover_frame   (multipart upload, diteruskan ke sidecar)│
│   GET  /v1/remote/jobs/{id} · GET /v1/remote/files/{path}          │
│   /ollama/*  (proxy Ollama qwen2.5:7b, token sama)                 │
│ Sidecar Python lokal Colab + Ollama                                │
└────────────────────────────────────────────────────────────────────┘
```

Yang diunggah ke Colab hanya **audio proxy** (transcribe) dan
**segmen klip** yang dipotong ffmpeg (faces/person-matte) atau gambar
(remove-bg) — bukan video sumber utuh. Hasil mask/stiker diunduh balik
ke path lokal yang diharapkan pipeline.

## Alur pemakaian

1. User menjalankan notebook Colab; notebook mencetak URL tunnel +
   token. Isi `.env.mode2` dari output itu (lihat di bawah).
2. Di mesin Muse: `./run-linux.sh` (build + jalankan daemon & web).
3. User kirim link YouTube lewat WhatsApp. Muse membuat source +
   brief lewat API daemon lokal; pipeline mengunduh (yt-dlp), membuat
   proxy/audio, lalu tahap ML memanggil worker Colab.
4. Kandidat klip selesai → Muse mengirim opsi ke WhatsApp (judul hook,
   skor, durasi, thumbnail/preview).
5. User balas instruksi bebas, mis. “ambil 1 dan 3, gaya Podcast
   Sorotan, render”. Muse menerjemahkannya ke API approve/render.
6. Render final jalan di CPU mesin Muse (libx264, lebih lambat dari
   NVENC — lihat Batasan). Hasil MP4 dikirim balik / diberi link unduh.
   Editor Flutter web tetap bisa dipakai manual di `:8080`.

## Menyiapkan env dari output notebook Colab

```bash
cp .env.mode2.example .env.mode2
```

Isi dari output notebook (URL berubah tiap sesi Colab restart):

| Variabel | Isi |
|---|---|
| `CLIPFORGE_REMOTE_WORKER` | `1` |
| `CLIPFORGE_SIDECAR_URL` | `https://<tunnel>.trycloudflare.com` (root wrapper) |
| `CLIPFORGE_OLLAMA_URL` | root wrapper + `/ollama` |
| `CLIPFORGE_OLLAMA_MODEL` | `qwen2.5:7b` |
| `CLIPFORGE_SIDECAR_TOKEN` | token kuat yang sama dengan di notebook |

Lalu `./run-linux.sh`. Cek: `./run-linux.sh --status` menampilkan
health API lokal dan worker Colab. Berhenti: `./run-linux.sh --stop`.

### Stack lokal di mesin Muse (toolchain user-space)

Di mesin Muse toolchain terpasang user-space dan `run-linux.sh`
mendeteksinya otomatis bila direktori ini ada (di Linux umum tanpa
direktori itu, PATH/sistem biasa yang dipakai):

| Komponen | Lokasi / catatan |
|---|---|
| Rust 1.101 | `~/.cargo/bin` (ditambah ke PATH); `PKG_CONFIG_PATH` diarahkan ke `~/opt/dbus/usr/lib/x86_64-linux-gnu/pkgconfig` bila ada |
| Flutter 3.50.4 | `~/flutter/bin` (ditambah ke PATH); build web memakai `--no-wasm-dry-run` |
| PostgreSQL 16.16 | binary `~/opt/postgres`, data `~/opt/pghome/data`, jalan sebagai user `nobody` di `127.0.0.1:5432`, db/user `clipforge`; script menyalakannya bila belum jalan (`LD_LIBRARY_PATH=~/opt/postgres/usr/lib/x86_64-linux-gnu`) |
| yt-dlp | venv `~/opt/venv-clipforge`, dipakai lewat `CLIPFORGE_PYTHON=~/opt/venv-clipforge/bin/python` |
| DATABASE_URL | default `postgres://clipforge@127.0.0.1:5432/clipforge` bila Postgres user-space ada |

Start/stop stack lokal (tanpa Colab pun daemon + web jalan; health
menunjukkan `sidecar`/`ollama` belum ok sampai env Colab diisi):

```bash
./run-linux.sh              # build release + Flutter web, lalu jalankan
./run-linux.sh --skip-build # pakai binary/build yang sudah ada
./run-linux.sh --status     # PID daemon/web/Postgres + health
./run-linux.sh --stop       # hentikan daemon + web (Postgres tetap jalan)
```

Daemon bind `127.0.0.1:3000`, Flutter web `127.0.0.1:8080`, PID dan
log di `.mode2/` (`daemon.pid`, `web.pid`, `daemon.log`, `web.log`).
Proses dijalankan dengan `nohup`, jadi tetap hidup setelah terminal
ditutup. Postgres user-space tidak dihentikan `--stop`; matikan manual
bila perlu: `pg_ctl -D ~/opt/pghome/data stop` sebagai user `nobody`.

### Langkah user: notebook Colab → tempel env

1. Upload `colab/ClipForge_Colab_Worker.ipynb` ke Google Colab, set
   Runtime → GPU **T4**, jalankan semua sel. Notebook mencetak blok
   env berisi URL tunnel + token.
2. Tempel nilai itu ke `.env.mode2` di mesin Muse, mengganti
   placeholder `GANTI-DARI-OUTPUT-NOTEBOOK` dan
   `GANTI_TOKEN_DARI_OUTPUT_NOTEBOOK` (`CLIPFORGE_SIDECAR_URL`,
   `CLIPFORGE_OLLAMA_URL`, `CLIPFORGE_SIDECAR_TOKEN`).
3. Restart stack: `./run-linux.sh --stop && ./run-linux.sh --skip-build`,
   lalu `./run-linux.sh --status` — health worker Colab harus merespons.
4. Kirim link YouTube contoh lewat WhatsApp untuk tes end-to-end.

Deteksi mode remote di kode: `CLIPFORGE_REMOTE_WORKER=1/true/yes`
mengaktifkan; `0/false/no` memaksa lokal; bila tidak diset,
`CLIPFORGE_SIDECAR_URL` non-localhost otomatis dianggap remote.
Tanpa mode remote, semua pemanggilan sidecar/Ollama persis seperti
sebelumnya (path file lokal, tanpa header auth tambahan).

## Keamanan

- API daemon **tidak punya auth** dan CORS permissive; `/workspace`
  di-serve statis. **Jangan** ekspos daemon ke internet apa adanya.
  Bind tetap `127.0.0.1`; akses dari luar hanya lewat Muse/WhatsApp
  atau tunnel ber-token yang kamu kendalikan.
- Wrapper Colab terekspos internet lewat tunnel: token wajib kuat dan
  bukan token dev (`dev_token_clipforge` ditolak sebagai kredensial
  remote oleh klien Ollama). Ollama tidak diekspos langsung, hanya
  lewat proxy `/ollama/*` ber-token yang sama.
- `.env.mode2` jangan di-commit (sudah di-`.gitignore`).
- Sesi Colab bisa putus kapan saja: job ML gagal dengan pesan jelas
  (“Worker Colab tidak terjangkau…”) dan queue Postgres me-retry;
  nyalakan lagi notebook, perbarui URL tunnel di `.env.mode2`,
  restart daemon (`./run-linux.sh --stop && ./run-linux.sh --skip-build`).

## Batasan

- **Render CPU libx264**: mesin Muse tanpa GPU/NVENC, bake/export
  lebih lambat dari PC Windows. Render NVENC di Colab belum termasuk
  fase ini.
- `/v1/gaming/regions` tidak diekspos wrapper Colab; di mode remote
  deteksi region gaming memakai fallback aman yang sudah ada.
- Upload segmen menambah waktu transfer; video sangat panjang tetap
  diunduh dan di-proxy di mesin Muse.
- Flutter di mesin Muse adalah **web** (tidak ada target Linux
  desktop di repo). URL WebSocket diturunkan dari `API_BASE_URL`
  (https→wss), jadi progres real-time jalan lewat tunnel HTTPS.

## Deviasi PRD — perlu dicatat user di DECISIONS.md

PRD/AGENTS menyatakan file video tidak keluar dari mesin dan sidecar
berbasis path lokal. Mode kedua menyimpang secara sadar dan terbatas:
audio proxy, segmen klip, dan gambar stiker dikirim ke worker Colab
milik user sendiri lewat tunnel ber-token, hanya bila
`CLIPFORGE_REMOTE_WORKER` aktif. Mode manual tidak terpengaruh.
Keputusan ini perlu dicatat resmi di `docs/DECISIONS.md` oleh user
sebelum mode kedua dipakai rutin, termasuk konflik lama soal ingest
yt-dlp dari platform lain yang sudah menjadi praktik repo.
