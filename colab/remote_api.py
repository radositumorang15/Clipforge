"""
ClipForge Colab Remote API (mode kedua).

Wrapper tipis di depan sidecar lokal (sidecar/main.py, :8000) dan Ollama
lokal (:11434) yang berjalan di Google Colab. Sidecar aslinya hanya menerima
path file lokal, jadi wrapper ini menerima upload multipart, menyimpan file
ke workdir Colab, lalu memanggil sidecar dengan path Colab tersebut.
Kontrak sidecar tidak diubah sama sekali.

Keamanan:
- Semua endpoint kecuali GET /health (dan GET /v1/health kompatibilitas)
  wajib header `Authorization: Bearer <token>` atau `X-Sidecar-Token`.
- Token dibaca dari env CLIPFORGE_SIDECAR_TOKEN. Tanpa token, endpoint
  terproteksi menjawab 503 (tidak ada token default).
- Nama file upload disanitasi, ukuran dibatasi, unduhan hasil diproteksi
  dari path traversal.

Env:
  CLIPFORGE_SIDECAR_TOKEN     token bersama (wajib)
  CLIPFORGE_REMOTE_WORK_DIR   folder kerja upload/hasil (default ./workspace/colab-remote)
  CLIPFORGE_SIDECAR_LOCAL_URL default http://127.0.0.1:8000
  CLIPFORGE_OLLAMA_LOCAL_URL  default http://127.0.0.1:11434
  CLIPFORGE_OLLAMA_MODEL      default qwen2.5:7b (untuk laporan /health)
  CLIPFORGE_REMOTE_MAX_UPLOAD_MB default 512
"""

from __future__ import annotations

import asyncio
import json
import os
import re
import secrets
import shutil
import subprocess
import time
import urllib.error
import urllib.request
import uuid
import zipfile
from pathlib import Path
from typing import Optional

from fastapi import Depends, FastAPI, File, Form, Header, HTTPException, Request, UploadFile
from fastapi.responses import FileResponse, JSONResponse, Response

TOKEN = os.getenv("CLIPFORGE_SIDECAR_TOKEN", "").strip()
WORK_DIR = Path(os.getenv("CLIPFORGE_REMOTE_WORK_DIR", "./workspace/colab-remote")).resolve()
SIDECAR_URL = os.getenv("CLIPFORGE_SIDECAR_LOCAL_URL", "http://127.0.0.1:8000").rstrip("/")
OLLAMA_URL = os.getenv("CLIPFORGE_OLLAMA_LOCAL_URL", "http://127.0.0.1:11434").rstrip("/")
OLLAMA_MODEL = os.getenv("CLIPFORGE_OLLAMA_MODEL", "qwen2.5:7b")
MAX_UPLOAD_BYTES = int(os.getenv("CLIPFORGE_REMOTE_MAX_UPLOAD_MB", "512")) * 1024 * 1024
WORK_TTL_SECONDS = int(os.getenv("CLIPFORGE_REMOTE_WORK_TTL_S", "7200"))

AUDIO_EXTS = {".wav", ".mp3", ".m4a", ".ogg", ".flac", ".webm", ".mp4", ".aac"}
VIDEO_EXTS = {".mp4", ".webm", ".mkv", ".mov", ".avi"}
IMAGE_EXTS = {".png", ".jpg", ".jpeg", ".webp", ".bmp"}

app = FastAPI(title="ClipForge Colab Remote API", version="0.1.0")


# --------------------------------------------------------------------------
# Util
# --------------------------------------------------------------------------

def verify_token(
    authorization: Optional[str] = Header(None),
    x_sidecar_token: Optional[str] = Header(None),
) -> None:
    if not TOKEN:
        raise HTTPException(
            status_code=503,
            detail="CLIPFORGE_SIDECAR_TOKEN belum diatur di worker Colab",
        )
    supplied = ""
    if authorization and authorization.startswith("Bearer "):
        supplied = authorization[len("Bearer "):].strip()
    elif x_sidecar_token:
        supplied = x_sidecar_token.strip()
    if not supplied or not secrets.compare_digest(supplied, TOKEN):
        raise HTTPException(status_code=401, detail="Unauthorized: token tidak valid")


def _sanitize_filename(name: str) -> str:
    base = os.path.basename(name or "upload.bin")
    base = re.sub(r"[^A-Za-z0-9._-]+", "_", base).strip("._") or "upload.bin"
    return base[:120]


def _prune_old_work_files() -> None:
    """Bersihkan folder upload/hasil lama agar disk Colab tidak penuh."""
    if WORK_TTL_SECONDS <= 0:
        return
    cutoff = time.time() - WORK_TTL_SECONDS
    for sub in ("uploads", "results"):
        root = WORK_DIR / sub
        if not root.is_dir():
            continue
        try:
            for entry in root.iterdir():
                try:
                    if entry.stat().st_mtime < cutoff:
                        shutil.rmtree(entry, ignore_errors=True)
                except OSError:
                    continue
        except OSError:
            continue


async def _save_upload(upload: UploadFile, allowed_exts: set[str]) -> Path:
    await asyncio.to_thread(_prune_old_work_files)
    filename = _sanitize_filename(upload.filename or "")
    ext = Path(filename).suffix.lower()
    if ext not in allowed_exts:
        raise HTTPException(
            status_code=415,
            detail=f"Ekstensi {ext or '(tanpa ekstensi)'} tidak didukung; "
                   f"yang diterima: {', '.join(sorted(allowed_exts))}",
        )
    dest_dir = WORK_DIR / "uploads" / uuid.uuid4().hex
    dest_dir.mkdir(parents=True, exist_ok=True)
    dest = dest_dir / filename
    written = 0
    try:
        with dest.open("wb") as fh:
            while True:
                chunk = await upload.read(1024 * 1024)
                if not chunk:
                    break
                written += len(chunk)
                if written > MAX_UPLOAD_BYTES:
                    fh.close()
                    shutil.rmtree(dest_dir, ignore_errors=True)
                    raise HTTPException(
                        status_code=413,
                        detail=f"Upload melebihi batas {MAX_UPLOAD_BYTES // (1024 * 1024)} MB",
                    )
                fh.write(chunk)
    finally:
        await upload.close()
    if written == 0:
        shutil.rmtree(dest_dir, ignore_errors=True)
        raise HTTPException(status_code=400, detail="File upload kosong")
    return dest


def _http_json(method: str, url: str, payload: Optional[dict] = None,
               timeout: float = 30.0) -> tuple[int, object]:
    """Panggil layanan lokal, kembalikan (status, json-atau-teks)."""
    data = None
    headers = {"Authorization": f"Bearer {TOKEN}"}
    if payload is not None:
        data = json.dumps(payload).encode("utf-8")
        headers["Content-Type"] = "application/json"
    req = urllib.request.Request(url, data=data, headers=headers, method=method)
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            body = resp.read()
            return resp.status, _maybe_json(body)
    except urllib.error.HTTPError as exc:
        return exc.code, _maybe_json(exc.read())
    except (urllib.error.URLError, TimeoutError, ConnectionError) as exc:
        raise HTTPException(
            status_code=502,
            detail=f"Layanan lokal tidak terjangkau ({url}): {exc}",
        ) from exc


async def _http_json_async(method: str, url: str, payload: Optional[dict] = None,
                           timeout: float = 30.0) -> tuple[int, object]:
    return await asyncio.to_thread(_http_json, method, url, payload, timeout)


def _http_raw(method: str, url: str, body: bytes, headers: dict,
              timeout: float, label: str) -> Response:
    req = urllib.request.Request(
        url, data=body if body else None, headers=headers, method=method,
    )
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            return Response(
                content=resp.read(),
                status_code=resp.status,
                media_type=resp.headers.get_content_type(),
            )
    except urllib.error.HTTPError as exc:
        return Response(content=exc.read(), status_code=exc.code,
                        media_type="application/json")
    except (urllib.error.URLError, TimeoutError, ConnectionError) as exc:
        raise HTTPException(status_code=502,
                            detail=f"{label} lokal tidak terjangkau: {exc}") from exc


def _maybe_json(body: bytes) -> object:
    if not body:
        return {}
    try:
        return json.loads(body.decode("utf-8"))
    except (ValueError, UnicodeDecodeError):
        return {"raw": body.decode("utf-8", errors="replace")[:2000]}


async def _sidecar_post_async(path: str, payload: dict, timeout: float = 1800.0) -> JSONResponse:
    status, data = await _http_json_async("POST", f"{SIDECAR_URL}{path}", payload, timeout=timeout)
    return JSONResponse(status_code=status, content=data if isinstance(data, dict) else {"result": data})


def _gpu_info() -> dict:
    exe = shutil.which("nvidia-smi")
    if not exe:
        return {"available": False, "name": None, "vram_total_mb": None, "vram_free_mb": None}
    try:
        out = subprocess.run(
            [exe, "--query-gpu=name,memory.total,memory.free",
             "--format=csv,noheader,nounits"],
            capture_output=True, text=True, timeout=10,
        )
        line = out.stdout.strip().splitlines()[0]
        name, total, free = [part.strip() for part in line.split(",")]
        return {"available": True, "name": name,
                "vram_total_mb": int(float(total)), "vram_free_mb": int(float(free))}
    except Exception:
        return {"available": False, "name": None, "vram_total_mb": None, "vram_free_mb": None}


# --------------------------------------------------------------------------
# Health (publik hanya GET /health; /v1/health wajib token)
# --------------------------------------------------------------------------

@app.get("/health")
def health() -> dict:
    sidecar: dict = {"ok": False}
    try:
        status, data = _http_json("GET", f"{SIDECAR_URL}/v1/health", timeout=5)
        sidecar = {"ok": status == 200, "detail": data}
    except HTTPException as exc:
        sidecar = {"ok": False, "detail": exc.detail}

    ollama: dict = {"ok": False, "model": OLLAMA_MODEL, "model_present": False}
    try:
        status, data = _http_json("GET", f"{OLLAMA_URL}/api/tags", timeout=5)
        models = []
        if isinstance(data, dict):
            models = [m.get("name", "") for m in data.get("models", []) if isinstance(m, dict)]
        ollama = {
            "ok": status == 200,
            "model": OLLAMA_MODEL,
            "model_present": any(
                m == OLLAMA_MODEL or m.split(":")[0] == OLLAMA_MODEL.split(":")[0]
                for m in models
            ),
            "models": models,
        }
    except HTTPException as exc:
        ollama["detail"] = exc.detail

    return {
        "status": "healthy" if (sidecar["ok"] and ollama["ok"]) else "degraded",
        "service": "clipforge-colab-remote",
        "token_configured": bool(TOKEN),
        "gpu": _gpu_info(),
        "sidecar": sidecar,
        "ollama": ollama,
    }


@app.get("/v1/health", dependencies=[Depends(verify_token)])
def sidecar_health_compat() -> JSONResponse:
    """Kompatibilitas Rust: CLIPFORGE_SIDECAR_URL menunjuk wrapper ini."""
    status, data = _http_json("GET", f"{SIDECAR_URL}/v1/health", timeout=5)
    return JSONResponse(status_code=status,
                        content=data if isinstance(data, dict) else {"result": data})


# --------------------------------------------------------------------------
# Endpoint remote (upload multipart -> path Colab -> sidecar lokal)
# --------------------------------------------------------------------------

@app.post("/v1/remote/transcribe", dependencies=[Depends(verify_token)])
async def remote_transcribe(
    file: UploadFile = File(...),
    language: str = Form("id"),
    model: str = Form("large-v3-turbo"),
    compute_type: str = Form("int8_float16"),
    word_timestamps: bool = Form(True),
    start_s: Optional[float] = Form(None),
    end_s: Optional[float] = Form(None),
) -> JSONResponse:
    path = await _save_upload(file, AUDIO_EXTS | VIDEO_EXTS)
    payload = {
        "audio_path": str(path),
        "language": language,
        "model": model,
        "compute_type": compute_type,
        "word_timestamps": word_timestamps,
        "start_s": start_s,
        "end_s": end_s,
    }
    status, data = await _http_json_async("POST", f"{SIDECAR_URL}/v1/transcribe", payload, timeout=60)
    body = data if isinstance(data, dict) else {"result": data}
    body["remote_file"] = str(path.relative_to(WORK_DIR))
    return JSONResponse(status_code=status, content=body)


@app.get("/v1/remote/jobs/{job_id}", dependencies=[Depends(verify_token)])
def remote_job(job_id: str) -> JSONResponse:
    status, data = _http_json("GET", f"{SIDECAR_URL}/v1/jobs/{job_id}", timeout=15)
    return JSONResponse(status_code=status,
                        content=data if isinstance(data, dict) else {"result": data})


@app.post("/v1/remote/jobs/{job_id}/cancel", dependencies=[Depends(verify_token)])
def remote_job_cancel(job_id: str) -> JSONResponse:
    status, data = _http_json("POST", f"{SIDECAR_URL}/v1/jobs/{job_id}/cancel", {}, timeout=15)
    return JSONResponse(status_code=status,
                        content=data if isinstance(data, dict) else {"result": data})


@app.post("/v1/remote/faces", dependencies=[Depends(verify_token)])
async def remote_faces(
    file: UploadFile = File(...),
    start: float = Form(...),
    end: float = Form(...),
    fps: float = Form(2.0),
) -> JSONResponse:
    path = await _save_upload(file, VIDEO_EXTS)
    try:
        return await _sidecar_post_async(
            "/v1/faces",
            {"video_path": str(path), "start": start, "end": end, "fps": fps},
        )
    finally:
        shutil.rmtree(path.parent, ignore_errors=True)


@app.post("/v1/remote/best_cover_frame", dependencies=[Depends(verify_token)])
async def remote_best_cover_frame(
    file: UploadFile = File(...),
    start: float = Form(0.0),
    end: float = Form(0.0),
    samples: int = Form(12),
) -> JSONResponse:
    path = await _save_upload(file, VIDEO_EXTS)
    try:
        return await _sidecar_post_async(
            "/v1/best_cover_frame",
            {"video_path": str(path), "start": start, "end": end, "samples": samples},
        )
    finally:
        shutil.rmtree(path.parent, ignore_errors=True)


@app.post("/v1/remote/remove-bg", dependencies=[Depends(verify_token)])
async def remote_remove_bg(file: UploadFile = File(...)) -> JSONResponse:
    path = await _save_upload(file, IMAGE_EXTS)
    out_dir = WORK_DIR / "results" / uuid.uuid4().hex
    out_dir.mkdir(parents=True, exist_ok=True)
    out_path = out_dir / "sticker.png"
    try:
        status, data = await _http_json_async(
            "POST", f"{SIDECAR_URL}/v1/remove-bg",
            {"input_path": str(path), "output_path": str(out_path)},
            timeout=600,
        )
    finally:
        shutil.rmtree(path.parent, ignore_errors=True)
    body = data if isinstance(data, dict) else {"result": data}
    if status == 200 and out_path.exists():
        body["download_path"] = str(out_path.relative_to(WORK_DIR))
    return JSONResponse(status_code=status, content=body)


def _zip_masks(out_dir: Path) -> tuple[Optional[Path], list[str]]:
    masks = sorted(p for p in out_dir.iterdir() if p.suffix.lower() in {".pgm", ".png"})
    if not masks:
        return None, []
    zip_path = out_dir.parent / "matte.zip"
    with zipfile.ZipFile(zip_path, "w", zipfile.ZIP_DEFLATED) as zf:
        for mask in masks:
            zf.write(mask, arcname=mask.name)
    # Hapus folder mask mentah setelah dikemas ke zip agar hemat disk Colab.
    shutil.rmtree(out_dir, ignore_errors=True)
    return zip_path, [m.name for m in masks]


@app.post("/v1/remote/person-matte", dependencies=[Depends(verify_token)])
async def remote_person_matte(
    file: UploadFile = File(...),
    start_s: float = Form(...),
    end_s: float = Form(...),
    stride: Optional[int] = Form(None),
    draft: bool = Form(False),
) -> JSONResponse:
    path = await _save_upload(file, VIDEO_EXTS)
    out_dir = WORK_DIR / "results" / uuid.uuid4().hex / "matte"
    out_dir.mkdir(parents=True, exist_ok=True)
    payload = {
        "video_path": str(path),
        "start_s": start_s,
        "end_s": end_s,
        "output_dir": str(out_dir),
        "stride": stride,
        "draft": draft,
    }
    try:
        status, data = await _http_json_async(
            "POST", f"{SIDECAR_URL}/v1/person-matte", payload, timeout=1800,
        )
    finally:
        shutil.rmtree(path.parent, ignore_errors=True)
    body = data if isinstance(data, dict) else {"result": data}
    if status == 200:
        zip_path, mask_names = await asyncio.to_thread(_zip_masks, out_dir)
        if zip_path is not None:
            body["download_path"] = str(zip_path.relative_to(WORK_DIR))
            body["mask_files"] = mask_names
    return JSONResponse(status_code=status, content=body)


@app.get("/v1/remote/files/{rel_path:path}", dependencies=[Depends(verify_token)])
def remote_file(rel_path: str) -> FileResponse:
    target = (WORK_DIR / rel_path).resolve()
    if WORK_DIR not in target.parents and target != WORK_DIR:
        raise HTTPException(status_code=403, detail="Path di luar workdir remote")
    if not target.is_file():
        raise HTTPException(status_code=404, detail="File hasil tidak ditemukan")
    return FileResponse(target, filename=target.name)


# --------------------------------------------------------------------------
# Proxy Ollama (auth token yang sama; Ollama tidak punya auth bawaan)
# CLIPFORGE_OLLAMA_URL = <tunnel>/ollama  ->  /ollama/api/generate dst.
# --------------------------------------------------------------------------

@app.api_route("/ollama/{path:path}", methods=["GET", "POST", "PUT", "DELETE"],
               dependencies=[Depends(verify_token)])
async def ollama_proxy(path: str, request: Request) -> Response:
    body = await request.body()
    headers = {}
    content_type = request.headers.get("content-type")
    if content_type:
        headers["Content-Type"] = content_type
    clean_path = path.lstrip("/")
    url = f"{OLLAMA_URL}/{clean_path}"
    if request.url.query:
        url = f"{url}?{request.url.query}"
    return await asyncio.to_thread(_http_raw, request.method, url, body, headers, 1800, "Ollama")


# --------------------------------------------------------------------------
# Passthrough sidecar berbasis path (kompatibilitas kontrak lama).
# Berguna untuk /v1/jobs, /v1/unload, dan endpoint path bila file-nya memang
# sudah ada di Colab. Untuk file dari mesin Muse pakai /v1/remote/*.
# --------------------------------------------------------------------------

@app.api_route("/v1/{path:path}", methods=["GET", "POST"],
               dependencies=[Depends(verify_token)])
async def sidecar_passthrough(path: str, request: Request) -> Response:
    body = await request.body()
    headers = {"Authorization": f"Bearer {TOKEN}"}
    content_type = request.headers.get("content-type")
    if content_type:
        headers["Content-Type"] = content_type
    clean_path = path.lstrip("/")
    url = f"{SIDECAR_URL}/v1/{clean_path}"
    if request.url.query:
        url = f"{url}?{request.url.query}"
    return await asyncio.to_thread(_http_raw, request.method, url, body, headers, 1800, "Sidecar")


if __name__ == "__main__":
    import uvicorn

    uvicorn.run(app, host="127.0.0.1", port=int(os.getenv("CLIPFORGE_REMOTE_PORT", "8001")))
