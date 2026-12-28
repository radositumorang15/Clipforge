# ClipForge Colab Worker — Mode Kedua

Cara kedua menjalankan ClipForge: **beban GPU di Google Colab**, aplikasi
(Rust backend + Flutter web) di mesin Muse. Mode manual di PC Windows
(`build.ps1`) tidak diubah sama sekali — folder `colab/` ini murni tambahan.

## Arsitektur

```
WhatsApp ──> Muse ──> Rust backend + Flutter web + PostgreSQL (mesin Muse, Linux)
                            │  env: CLIPFORGE_SIDECAR_URL / CLIPFORGE_OLLAMA_URL
                            ▼  HTTPS + Bearer token
                    Cloudflare Quick Tunnel
                            ▼
              Google Colab (GPU T4 cukup, A100 tidak wajib)
              ├─ wrapper API remote  127.0.0.1:8001  (colab/remote_api.py)
              ├─ sidecar asli repo   127.0.0.1:8000  (sidecar/main.py)
              └─ Ollama Qwen2.5-7B   127.0.0.1:11434
```

Kenapa ada wrapper? Sidecar asli hanya menerima **path file lokal**
(kontrak PRD, tidak diubah). Wrapper menerima **upload multipart** dari
mesin Muse, menyimpan file ke workdir Colab, lalu memanggil sidecar dengan
path Colab tersebut. Ollama tidak punya auth bawaan, jadi proxy
`/ollama/*` di wrapper dilindungi token yang sama.

Di GPU T4 (16 GB): Qwen2.5-7B kuantisasi Ollama ±5 GB, Whisper
large-v3-turbo ±2–4 GB, matte/rembg kecil — semuanya muat sekalian.

## Cara menjalankan di Colab

1. Buka [Google Colab](https://colab.research.google.com), upload
   `colab/ClipForge_Colab_Worker.ipynb` (File → Upload notebook), atau
   clone repo ini lalu buka notebook-nya dari Drive/GitHub.
2. **Runtime → Change runtime type → GPU (T4)**. Simpan.
3. Jalankan sel dari atas ke bawah:
   - Sel GPU: pastikan `nvidia-smi` menampilkan Tesla T4.
   - Sel clone + install: mengunduh repo dan dependensi GPU
     (`colab/requirements-colab.txt`).
   - Sel worker: install Ollama, pull `qwen2.5:7b`, menyalakan sidecar +
     wrapper, membuka tunnel. Pull model pertama kali bisa beberapa menit.
   - Sel env: menunggu lalu mencetak blok env siap tempel.
4. Tempel blok env itu di mesin Muse (shell yang menjalankan backend
   Rust), lalu restart backend-nya:

   ```bash
   export CLIPFORGE_SIDECAR_URL=https://xxxx.trycloudflare.com
   export CLIPFORGE_OLLAMA_URL=https://xxxx.trycloudflare.com/ollama
   export CLIPFORGE_OLLAMA_MODEL=qwen2.5:7b
   export CLIPFORGE_SIDECAR_TOKEN=<token dari blok env>
   ```

5. Cek dari mesin Muse:

   ```bash
   curl $CLIPFORGE_SIDECAR_URL/health
   curl -H "Authorization: Bearer $CLIPFORGE_SIDECAR_TOKEN" \
        $CLIPFORGE_OLLAMA_URL/api/tags
   ```

Tanpa notebook pun bisa: di terminal Colab jalankan
`python colab/clipforge_colab_worker.py` dan biarkan prosesnya hidup.

## API wrapper (`remote_api.py`, port 8001 di Colab)

Semua endpoint kecuali `/health` wajib header
`Authorization: Bearer <token>` (atau `X-Sidecar-Token`).

| Endpoint | Isi |
|---|---|
| `GET /health` | Status GPU, sidecar, Ollama, model (publik) |
| `POST /v1/remote/transcribe` | Upload audio/video (multipart `file`, opsional `language`, `model`, `compute_type`, `start_s`, `end_s`) → job sidecar |
| `GET /v1/remote/jobs/{id}` | Status/hasil job transkripsi |
| `POST /v1/remote/jobs/{id}/cancel` | Batalkan job |
| `POST /v1/remote/faces` | Upload video + `start`, `end`, `fps` → tracking wajah |
| `POST /v1/remote/best_cover_frame` | Upload video + `start`, `end`, `samples` |
| `POST /v1/remote/remove-bg` | Upload gambar → PNG stiker, balas `download_path` |
| `POST /v1/remote/person-matte` | Upload video + `start_s`, `end_s`, `draft` → mask per frame, balas `download_path` zip |
| `GET /v1/remote/files/{path}` | Unduh hasil (zip mask/PNG), anti path-traversal |
| `/ollama/*` | Proxy Ollama dengan auth (mis. `/ollama/api/generate`, `/ollama/api/chat`, `/ollama/api/tags`) |
| `GET /v1/health`, `/v1/*` | Kompatibilitas kontrak sidecar lama (path-file) agar `CLIPFORGE_SIDECAR_URL` bisa langsung menunjuk wrapper |

Batas upload bawaan 512 MB (`CLIPFORGE_REMOTE_MAX_UPLOAD_MB`). Kirim audio
saja untuk transkrip dan segmen/proxy 720p untuk faces/matte — jangan
video sumber utuh bolak-balik lewat tunnel.

Catatan integrasi: jalur Rust untuk transkripsi, face tracking,
person-matte, remove-bg, health, dan LLM Ollama sudah mendukung mode
remote otomatis saat `CLIPFORGE_REMOTE_WORKER=1` (atau `CLIPFORGE_SIDECAR_URL`
non-localhost) dan `CLIPFORGE_SIDECAR_TOKEN` non-default terisi.

## Keamanan token

- Token dibuat acak kuat per sesi bila env `CLIPFORGE_SIDECAR_TOKEN` tidak
  diatur; tidak ada token default/hardcode di folder ini. Jangan pakai
  token dev bawaan repo untuk tunnel publik.
- Token hanya ditampilkan di blok env akhir dan file
  `workspace/colab_connection.env` (izin 600) di Colab.
- Siapa pun yang punya URL tunnel + token bisa memakai GPU-mu. Jangan
  bagikan blok env ke publik; bila bocor, restart worker untuk token baru
  (atau atur token tetap pilihanmu sendiri lewat env sebelum start).
- Sidecar, Ollama, dan wrapper hanya bind `127.0.0.1` di Colab; satu-satunya
  pintu keluar adalah tunnel ke wrapper.

## Batas sesi Colab & reconnect

- Sesi Colab bisa putus kapan saja (idle, batas waktu, runtime restart).
  Saat itu tunnel mati dan URL berubah pada sesi berikutnya.
- Reconnect: jalankan lagi notebook dari sel clone (repo + dependensi
  diunduh ulang, model Qwen/Whisper juga), tunggu blok env baru, tempel
  ulang di mesin Muse, restart backend. Tidak ada state penting yang
  hilang di Colab — hasil akhir tetap di mesin Muse.
- Job yang sedang jalan saat sesi putus harus diulang dari tahap ML-nya;
  antrean PostgreSQL di mesin Muse yang memegang status pekerjaan.
- Tips: jangan tutup tab Colab selama pipeline jalan; sesi gratis lebih
  cepat idle-timeout daripada Colab Pro.

## Troubleshooting singkat

| Gejala | Penyebab & obat |
|---|---|
| `nvidia-smi` kosong | Runtime masih CPU. Runtime → Change runtime type → GPU (T4), ulangi. |
| Worker berhenti di pull model | Jaringan Colab lambat/putus. Jalankan ulang sel worker; pull Ollama melanjutkan dari cache sesi yang sama. |
| URL tunnel tidak muncul | Cek `!tail -50 /content/clipforge-worker.log` dan log cloudflared di `workspace/logs/`. Quick Tunnel kadang rate-limit; tunggu semenit, restart worker. |
| `/health` status `degraded` | Lihat field `sidecar`/`ollama` di respons; log ada di `workspace/logs/sidecar.log` dan `ollama.log`. |
| 401 dari wrapper | Token di mesin Muse tidak sama dengan blok env sesi ini (biasanya env lama). Tempel ulang blok env terbaru. |
| 502 dari wrapper | Sidecar/Ollama lokal Colab mati; restart worker. |
| Transkrip lambat / VRAM penuh | Pastikan runtime T4, bukan CPU. Turunkan `compute_type` ke `int8`, atau model Whisper lebih kecil lewat form `model`. |
| Upload 413 | File di atas 512 MB. Kirim audio saja / segmen proxy, bukan sumber utuh. |

## File di folder ini

- `ClipForge_Colab_Worker.ipynb` — notebook siap jalan di Colab.
- `clipforge_colab_worker.py` — orkestrator (clone, install, Ollama,
  sidecar, wrapper, tunnel, blok env). `--dry-run` untuk cek tanpa GPU.
- `remote_api.py` — wrapper API upload + proxy Ollama ber-token.
- `requirements-colab.txt` — dependensi varian GPU (turunan
  `sidecar/requirements.txt`: headless OpenCV, `rembg[gpu]`,
  `onnxruntime-gpu`, cuDNN Linux; tanpa yt-dlp).
