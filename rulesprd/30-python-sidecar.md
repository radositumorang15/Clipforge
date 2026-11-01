# Aturan Python (sidecar ML)

Berlaku untuk `sidecar/**`. Aturan inti di `AGENTS.md` tetap berlaku.

## Dari PRD

- Kontrak endpoint hanya yang ada di PRD bagian 18.4: `/v1/transcribe`, `/v1/vad`, `/v1/audio-events`, `/v1/visual-score`, `/v1/faces`, `/v1/diarize`, `/v1/unload`, `/v1/health`, `/v1/jobs/{id}`. Jangan menambah, mengubah, atau mengganti nama endpoint atau field tanpa persetujuan dan pembaruan PRD.
- Dengarkan hanya di `127.0.0.1` dan wajibkan token. Terima hanya path berkas di folder kerja. Tidak ada unggahan. [PRD bagian 18.4, 13]
- Pekerjaan panjang mengembalikan `job_id`. Progres dibaca lewat `GET /v1/jobs/{id}`. [PRD bagian 18.4]
- LLM tidak lewat sidecar. Jangan menambah endpoint LLM. [PRD bagian 18.4]
- Satu model berat aktif. `POST /v1/unload` membongkar model dan mengosongkan cache CUDA. Saat OOM: turun ke model lebih kecil, CPU, atau API, sesuai FR-59. [PRD bagian 18.2, 18.5]
- Model dan lisensi mengikuti PRD bagian 18.1. Model di luar tabel itu (atau model berstatus "belum diverifikasi") tidak dipasang sebelum lisensinya dicek di sumber resmi dan disetujui.
- Pustaka dikunci di `requirements.lock`. Jangan menulis versi paket dari ingatan. Ambil dari `pip index versions` atau hasil `pip freeze` yang sudah diuji.
- Unduhan model memakai verifikasi SHA-256 (FR-58). Jangan mengarang nilai hash. Ambil dari sumber resmi model.
- Subproses (misalnya FFmpeg) dipanggil dengan argumen list, bukan string shell. [PRD bagian 13]
- Log tidak memuat isi transkrip lengkap. [PRD bagian 13]
- Angka VRAM di PRD adalah perkiraan. Hanya klaim angka baru bila diukur di GPU dan dilampirkan keluaran `nvidia-smi`.

## Sebelum selesai

Instal bersih dari `requirements.lock`, jalankan uji kontrak untuk endpoint yang diubah, dan cek `/v1/health`. Tempel hasilnya. Bila tidak ada GPU, tulis "belum diuji di GPU".
