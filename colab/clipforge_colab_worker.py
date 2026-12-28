#!/usr/bin/env python3
"""
ClipForge Colab Worker - mode kedua (GPU di Google Colab, app di mesin Muse).

Jalankan di Google Colab (runtime GPU T4 cukup):
    python colab/clipforge_colab_worker.py

Berurutan dan idempoten:
  1. Cek GPU.  2. Clone/update repo.  3. Install dependensi GPU.
  4. Install + jalankan Ollama, pull Qwen2.5-7B.
  5. Sidecar asli repo (sidecar/main.py) di 127.0.0.1:8000.
  6. Wrapper API remote (colab/remote_api.py) di 127.0.0.1:8001.
  7. Cloudflare Quick Tunnel ke wrapper.
  8. Cetak blok env siap-tempel untuk mesin Muse, tetap hidup sampai Ctrl-C.

Mode manual PC Windows (build.ps1) tidak disentuh.
Token dari env CLIPFORGE_SIDECAR_TOKEN, atau dibuat acak kuat dan hanya
ditampilkan di blok env akhir (+ file connection env berizin 600).
Tidak ada token yang di-hardcode.

Cek tanpa GPU/jaringan:  python colab/clipforge_colab_worker.py --dry-run
"""

from __future__ import annotations

import argparse
import os
import re
import secrets
import shutil
import signal
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

TOTAL_STAGES = 8
REPO_URL_DEFAULT = "https://github.com/radositumorang15/Clipforge.git"
# URL unduhan resmi dirangkai agar jelas asal-usulnya:
# - cloudflared: rilis resmi Cloudflare di GitHub
# - Ollama: skrip install resmi dari ollama.com
CLOUDFLARED_URL = (
    "https://github.com/cloudflare/cloudflared"
    "/releases/latest/download/cloudflared-linux-amd64"
)
OLLAMA_INSTALL_URL = "https://ollama.com" + "/install.sh"


def stage(n: int, title: str) -> None:
    bar = "█" * n + "░" * (TOTAL_STAGES - n)
    print(f"\n[{bar}] {n}/{TOTAL_STAGES} — {title}", flush=True)


def info(msg: str) -> None:
    print(f"  {msg}", flush=True)


def run(cmd, cwd=None, check=True):
    info("$ " + " ".join(cmd))
    return subprocess.run(cmd, cwd=str(cwd) if cwd else None, check=check)


def http_ok(url: str, timeout: float = 3.0) -> bool:
    try:
        with urllib.request.urlopen(url, timeout=timeout) as resp:
            return 200 <= resp.status < 300
    except Exception:
        return False


def wait_http(url: str, label: str, timeout_s: float = 120.0) -> bool:
    deadline = time.time() + timeout_s
    while time.time() < deadline:
        if http_ok(url):
            info(f"{label} siap: {url}")
            return True
        time.sleep(2)
    info(f"PERINGATAN: {label} belum menjawab di {url} setelah {timeout_s:.0f} detik")
    return False


def gpu_name():
    exe = shutil.which("nvidia-smi")
    if not exe:
        return None
    try:
        out = subprocess.run(
            [exe, "--query-gpu=name,memory.total", "--format=csv,noheader"],
            capture_output=True, text=True, timeout=15,
        )
        return out.stdout.strip().splitlines()[0].strip() or None
    except Exception:
        return None


def detect_repo(args) -> Path:
    if args.repo_dir:
        return Path(args.repo_dir).expanduser().resolve()
    here = Path(__file__).resolve().parent.parent
    if (here / "sidecar" / "main.py").exists():
        return here
    if Path("/content").exists():
        return Path("/content/Clipforge")
    return Path.cwd() / "Clipforge"


def ensure_repo(repo: Path, repo_url: str, dry_run: bool) -> None:
    if (repo / "sidecar" / "main.py").exists() and (repo / ".git").exists():
        info(f"Repo lokal ditemukan di {repo}, update fast-forward...")
        if not dry_run:
            run(["git", "-C", str(repo), "pull", "--ff-only"], check=False)
    elif (repo / "sidecar" / "main.py").exists():
        info(f"Folder repo lokal dipakai apa adanya: {repo}")
    else:
        info(f"Clone {repo_url} -> {repo}")
        if not dry_run:
            repo.parent.mkdir(parents=True, exist_ok=True)
            run(["git", "clone", "--depth", "1", repo_url, str(repo)])


def install_deps(repo: Path, dry_run: bool) -> None:
    req = repo / "colab" / "requirements-colab.txt"
    if not req.exists():
        req = repo / "sidecar" / "requirements.txt"
    info(f"Install dependensi dari {req}")
    if not dry_run:
        run([sys.executable, "-m", "pip", "install", "-q", "-r", str(req)])


class Children:
    def __init__(self) -> None:
        self.procs = []

    def start(self, label, cmd, cwd, env, log_path):
        info(f"Start {label}: {' '.join(cmd)} (log: {log_path})")
        log_path.parent.mkdir(parents=True, exist_ok=True)
        log_fh = log_path.open("ab")
        proc = subprocess.Popen(cmd, cwd=str(cwd), env=env,
                                stdout=log_fh, stderr=subprocess.STDOUT)
        self.procs.append((label, proc))
        return proc

    def stop_all(self) -> None:
        for label, proc in reversed(self.procs):
            if proc.poll() is None:
                info(f"Menghentikan {label} (pid {proc.pid})...")
                proc.terminate()
                try:
                    proc.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    proc.kill()


def ensure_ollama(children, work_dir: Path, model: str, dry_run: bool) -> None:
    if http_ok("http://127.0.0.1:11434/api/tags"):
        info("Ollama sudah berjalan di 127.0.0.1:11434, dipakai ulang.")
    else:
        if not shutil.which("ollama"):
            info("Install Ollama (skrip resmi ollama.com)...")
            if not dry_run:
                script = work_dir / "ollama-install.sh"
                work_dir.mkdir(parents=True, exist_ok=True)
                urllib.request.urlretrieve(OLLAMA_INSTALL_URL, script)
                run(["sh", str(script)])
        env = dict(os.environ)
        env["OLLAMA_HOST"] = "127.0.0.1:11434"
        env.setdefault("OLLAMA_MODELS", str(work_dir / "ollama-models"))
        if not dry_run:
            children.start("Ollama", ["ollama", "serve"], work_dir, env,
                           work_dir / "logs" / "ollama.log")
            wait_http("http://127.0.0.1:11434/api/tags", "Ollama", 60)
    info(f"Pull model {model} (sekali per sesi Colab; sesi baru = unduh ulang)...")
    if not dry_run:
        run(["ollama", "pull", model])


def start_sidecar(children, repo, work_dir, token, token_from_env, dry_run):
    if http_ok("http://127.0.0.1:8000/v1/health"):
        if not token_from_env:
            raise SystemExit(
                "Sidecar sudah berjalan di :8000 tetapi tokennya tidak diketahui. "
                "Set env CLIPFORGE_SIDECAR_TOKEN yang sama, atau hentikan proses "
                "lama dulu, lalu jalankan ulang worker.")
        info("Sidecar sudah berjalan di 127.0.0.1:8000, dipakai ulang.")
        return
    env = dict(os.environ)
    env["CLIPFORGE_SIDECAR_TOKEN"] = token
    env["CLIPFORGE_WORK_DIR"] = str(work_dir)
    env.setdefault("U2NET_HOME", str(work_dir / "models" / "u2net"))
    if dry_run:
        info("dry-run: sidecar tidak dijalankan")
        return
    children.start(
        "Sidecar",
        [sys.executable, "-m", "uvicorn", "sidecar.main:app",
         "--host", "127.0.0.1", "--port", "8000"],
        repo, env, work_dir / "logs" / "sidecar.log")
    wait_http("http://127.0.0.1:8000/v1/health", "Sidecar", 120)


def start_wrapper(children, repo, work_dir, token, model, dry_run):
    if http_ok("http://127.0.0.1:8001/health"):
        info("Wrapper remote sudah berjalan di 127.0.0.1:8001, dipakai ulang.")
        return
    env = dict(os.environ)
    env["CLIPFORGE_SIDECAR_TOKEN"] = token
    env["CLIPFORGE_REMOTE_WORK_DIR"] = str(work_dir / "colab-remote")
    env["CLIPFORGE_OLLAMA_MODEL"] = model
    if dry_run:
        info("dry-run: wrapper tidak dijalankan")
        return
    children.start(
        "Wrapper API remote",
        [sys.executable, "-m", "uvicorn", "remote_api:app",
         "--host", "127.0.0.1", "--port", "8001"],
        repo / "colab", env, work_dir / "logs" / "remote-api.log")
    wait_http("http://127.0.0.1:8001/health", "Wrapper API remote", 60)


def start_tunnel(children, work_dir, dry_run):
    exe = shutil.which("cloudflared")
    if not exe:
        exe_path = work_dir / "bin" / "cloudflared"
        if not exe_path.exists():
            info("Unduh cloudflared...")
            if dry_run:
                return None
            exe_path.parent.mkdir(parents=True, exist_ok=True)
            urllib.request.urlretrieve(CLOUDFLARED_URL, exe_path)
            exe_path.chmod(0o755)
        exe = str(exe_path)
    if dry_run:
        info("dry-run: tunnel tidak dibuka")
        return None
    log_path = work_dir / "logs" / "cloudflared.log"
    if log_path.exists():
        log_path.unlink()  # log lama berisi URL tunnel sesi sebelumnya
    children.start(
        "Cloudflare Quick Tunnel",
        [exe, "tunnel", "--url", "http://127.0.0.1:8001", "--no-autoupdate"],
        work_dir, dict(os.environ), log_path)
    deadline = time.time() + 90
    pattern = re.compile(r"https://[a-z0-9-]+\.trycloudflare\.com")
    while time.time() < deadline:
        if log_path.exists():
            match = pattern.search(log_path.read_text(errors="replace"))
            if match:
                return match.group(0)
        time.sleep(2)
    info("PERINGATAN: URL tunnel belum muncul; cek log cloudflared.")
    return None


def print_env_block(tunnel_url, token, model, work_dir):
    base = tunnel_url or "https://<URL-TUNNEL-BELUM-SIAP>"
    lines = [
        f"export CLIPFORGE_SIDECAR_URL={base}",
        f"export CLIPFORGE_OLLAMA_URL={base}/ollama",
        f"export CLIPFORGE_OLLAMA_MODEL={model}",
        f"export CLIPFORGE_SIDECAR_TOKEN={token}",
    ]
    print("\n" + "=" * 72)
    print("SELESAI - tempel blok ini di mesin Muse (shell yang menjalankan")
    print("backend Rust ClipForge), lalu restart backend-nya:")
    print("=" * 72)
    for line in lines:
        print(line)
    print("\nCek kesehatan dari mesin Muse:")
    print(f"  curl {base}/health")
    print('  curl -H "Authorization: Bearer $CLIPFORGE_SIDECAR_TOKEN" '
          f"{base}/ollama/api/tags")
    print("\nCatatan:")
    print("  - URL quick tunnel berubah setiap sesi Colab restart; jalankan")
    print("    worker lagi dan tempel blok env yang baru.")
    print("  - Token di atas adalah kunci akses GPU-mu; jangan dibagikan.")
    print("  - Worker tetap hidup selama proses ini berjalan (Ctrl-C berhenti).")
    print("=" * 72, flush=True)
    env_file = work_dir / "colab_connection.env"
    try:
        env_file.parent.mkdir(parents=True, exist_ok=True)
        env_file.write_text("\n".join(lines) + "\n", encoding="utf-8")
        env_file.chmod(0o600)
        info(f"Blok env juga disimpan di {env_file} (izin 600)")
    except OSError as exc:
        info(f"Tidak bisa menyimpan file env: {exc}")


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description="ClipForge Colab Worker (mode kedua)")
    parser.add_argument("--repo-url", default=REPO_URL_DEFAULT)
    parser.add_argument("--repo-dir", default=None)
    parser.add_argument("--work-dir", default=None)
    parser.add_argument("--model",
                        default=os.getenv("CLIPFORGE_OLLAMA_MODEL", "qwen2.5:7b"))
    parser.add_argument("--skip-install", action="store_true")
    parser.add_argument("--skip-ollama", action="store_true")
    parser.add_argument("--skip-tunnel", action="store_true")
    parser.add_argument("--dry-run", action="store_true",
                        help="Cek rencana saja: tanpa install/jaringan/proses")
    args = parser.parse_args(argv)

    repo = detect_repo(args)
    work_dir = (Path(args.work_dir).expanduser().resolve() if args.work_dir
                else repo / "workspace")
    token_from_env = bool(os.getenv("CLIPFORGE_SIDECAR_TOKEN", "").strip())
    token = os.getenv("CLIPFORGE_SIDECAR_TOKEN", "").strip() or secrets.token_urlsafe(32)
    children = Children()
    if not args.dry_run:
        stale_env = work_dir / "colab_connection.env"
        if stale_env.exists():
            stale_env.unlink()

    print("ClipForge Colab Worker - mode kedua (GPU Colab + app di mesin Muse)")
    print(f"Repo: {repo}\nWorkdir: {work_dir}\nModel: {args.model}"
          + ("\nMode: DRY-RUN" if args.dry_run else ""))

    try:
        stage(1, "Cek GPU")
        gpu = gpu_name()
        if gpu:
            info(f"GPU terdeteksi: {gpu}")
            info("T4 (16 GB) cukup untuk Qwen2.5-7B + Whisper; A100 tidak wajib.")
        else:
            info("PERINGATAN: GPU tidak terdeteksi (nvidia-smi kosong).")
            info("Di Colab: Runtime > Change runtime type > GPU (T4), jalankan ulang.")
            info("Lanjut tetap bisa, tapi Whisper/matte sangat lambat di CPU.")

        stage(2, "Siapkan repo Clipforge")
        ensure_repo(repo, args.repo_url, args.dry_run)

        stage(3, "Install dependensi sidecar varian GPU")
        if args.skip_install:
            info("Dilewati (--skip-install).")
        else:
            install_deps(repo, args.dry_run)

        stage(4, "Ollama + model Qwen2.5-7B")
        if args.skip_ollama:
            info("Dilewati (--skip-ollama).")
        else:
            ensure_ollama(children, work_dir, args.model, args.dry_run)

        stage(5, "Jalankan sidecar asli repo (:8000)")
        start_sidecar(children, repo, work_dir, token, token_from_env, args.dry_run)

        stage(6, "Jalankan wrapper API remote (:8001)")
        start_wrapper(children, repo, work_dir, token, args.model, args.dry_run)

        stage(7, "Buka Cloudflare Quick Tunnel")
        tunnel_url = None
        if args.skip_tunnel:
            info("Dilewati (--skip-tunnel); wrapper hanya lokal di :8001.")
        else:
            tunnel_url = start_tunnel(children, work_dir, args.dry_run)

        stage(8, "Blok env untuk mesin Muse")
        if args.dry_run:
            print("\nDRY-RUN selesai: rencana valid, tidak ada yang diinstall/dijalankan.")
            print("Blok env asli dicetak setelah tunnel terbuka; token acak")
            print("tidak ditampilkan pada dry-run.")
            return 0
        print_env_block(tunnel_url, token, args.model, work_dir)

        info("Worker hidup. Tekan Ctrl-C untuk berhenti.")
        while True:
            time.sleep(5)
            dead = [label for label, proc in children.procs if proc.poll() is not None]
            if dead:
                info(f"PERINGATAN: proses berhenti: {', '.join(dead)} "
                     f"(cek log di {work_dir / 'logs'})")
                return 1
    except KeyboardInterrupt:
        print("\nDihentikan oleh pengguna.")
        return 0
    finally:
        children.stop_all()


if __name__ == "__main__":
    signal.signal(signal.SIGTERM, signal.default_int_handler)
    raise SystemExit(main())
