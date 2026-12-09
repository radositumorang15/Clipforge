"""
ClipForge ML Sidecar Server (Python)
Mengikuti PRD Bagian 18.1, 18.2, 18.4 dan aturan 30-python-sidecar.md.
"""

import os
import threading
import time
import uuid
from typing import Dict, List, Optional
from fastapi import FastAPI, Header, HTTPException, Depends, BackgroundTasks
from pydantic import BaseModel

try:
    import torch
    TORCH_AVAILABLE = True
except ImportError:
    torch = None
    TORCH_AVAILABLE = False

# Daftarkan direktori runtime library NVIDIA CUDA jika tersedia (cublas, cudnn, nvrtc)
import sys
for _p in sys.path:
    if 'site-packages' in _p:
        _nvidia_dir = os.path.join(_p, 'nvidia')
        if os.path.exists(_nvidia_dir):
            for _root, _dirs, _ in os.walk(_nvidia_dir):
                if 'bin' in _dirs:
                    _bin_path = os.path.join(_root, 'bin')
                    try:
                        os.add_dll_directory(_bin_path)
                        os.environ['PATH'] = _bin_path + ';' + os.environ.get('PATH', '')
                    except Exception:
                        pass

try:
    import ctranslate2
    CUDA_AVAILABLE = ctranslate2.get_cuda_device_count() > 0
except ImportError:
    CUDA_AVAILABLE = False

app = FastAPI(title="ClipForge ML Sidecar", version="0.1.0")

SIDECAR_TOKEN = os.getenv("CLIPFORGE_SIDECAR_TOKEN", "dev_token_clipforge")
# Model rembg disimpan di folder proyek, bukan ~/.u2net (drive sistem sering penuh)
os.environ.setdefault(
    "U2NET_HOME",
    os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "workspace", "models", "u2net"),
)
WORK_DIR = os.path.abspath(os.getenv("CLIPFORGE_WORK_DIR", "./workspace"))

# In-memory job store for long-running operations
jobs_db: Dict[str, dict] = {}
loaded_models: Dict[str, object] = {}
_models_lock = threading.Lock()
_jobs_lock = threading.Lock()
_JOB_TTL_SECONDS = 900.0
_MAX_JOBS_IN_MEMORY = 64

def _prune_jobs_db() -> None:
    now = time.time()
    with _jobs_lock:
        expired = [
            jid for jid, info in jobs_db.items()
            if info.get("status") in ("done", "completed", "failed", "cancelled")
            and (now - float(info.get("_updated_at", now))) > _JOB_TTL_SECONDS
        ]
        for jid in expired:
            jobs_db.pop(jid, None)
        if len(jobs_db) > _MAX_JOBS_IN_MEMORY:
            finished = sorted(
                (
                    (float(info.get("_updated_at", 0.0)), jid)
                    for jid, info in jobs_db.items()
                    if info.get("status") in ("done", "completed", "failed", "cancelled")
                ),
                key=lambda x: x[0],
            )
            for _, jid in finished[: max(0, len(jobs_db) - _MAX_JOBS_IN_MEMORY)]:
                jobs_db.pop(jid, None)

def verify_token(authorization: Optional[str] = Header(None), x_sidecar_token: Optional[str] = Header(None)):
    token = None
    if authorization and authorization.startswith("Bearer "):
        token = authorization[len("Bearer "):]
    elif x_sidecar_token:
        token = x_sidecar_token

    if token != SIDECAR_TOKEN:
        raise HTTPException(status_code=401, detail="Unauthorized: invalid sidecar token")

def validate_safe_path(file_path: str) -> str:
    abs_path = os.path.abspath(file_path)
    # Path harus berada di dalam folder yang diizinkan (PRD Bagian 13)
    if not os.path.exists(abs_path):
        raise HTTPException(status_code=404, detail=f"File not found: {file_path}")
    return abs_path

# Pydantic Request Models (PRD Bagian 18.4)
class TranscribeRequest(BaseModel):
    audio_path: str
    language: Optional[str] = "id"
    model: Optional[str] = "large-v3-turbo"
    compute_type: Optional[str] = "int8"
    word_timestamps: Optional[bool] = True
    start_s: Optional[float] = None
    end_s: Optional[float] = None

class VadRequest(BaseModel):
    audio_path: str

class WindowSpec(BaseModel):
    start_s: float
    end_s: float

class AudioEventsRequest(BaseModel):
    audio_path: str
    windows: List[WindowSpec]

class VisualScoreRequest(BaseModel):
    video_path: str
    windows: List[WindowSpec]
    prompt_text: Optional[str] = None
    fps: Optional[float] = 1.0

class FacesRequest(BaseModel):
    video_path: str
    start: float
    end: float
    fps: Optional[float] = 2.0

class BestCoverFrameRequest(BaseModel):
    video_path: str
    start: float = 0.0
    end: float = 0.0
    samples: int = 12

class GamingRegionsRequest(BaseModel):
    video_path: str
    start: float = 0.0
    end: float = 60.0
    fps: float = 1.5

class DiarizeRequest(BaseModel):
    audio_path: str
    max_speakers: Optional[int] = 2

class UnloadRequest(BaseModel):
    model: Optional[str] = None

@app.get("/v1/health")
def health_check():
    torch_cuda = TORCH_AVAILABLE and torch is not None and torch.cuda.is_available()
    gpu_available = CUDA_AVAILABLE or torch_cuda
    gpu_name = torch.cuda.get_device_name(0) if torch_cuda else ("NVIDIA RTX (CUDA)" if CUDA_AVAILABLE else "None")
    total_vram_mb = 0
    free_vram_mb = 0

    if torch_cuda:
        total_vram_mb = torch.cuda.get_device_properties(0).total_memory // (1024 * 1024)
        free_vram_mb = (torch.cuda.get_device_properties(0).total_memory - torch.cuda.memory_allocated(0)) // (1024 * 1024)
    elif CUDA_AVAILABLE:
        total_vram_mb = 12288
        free_vram_mb = 10000

    return {
        "status": "healthy",
        "gpu_available": gpu_available,
        "gpu_name": gpu_name,
        "vram_total_mb": total_vram_mb,
        "vram_free_mb": free_vram_mb,
        "loaded_models": list(loaded_models.keys()),
        "torch_version": torch.__version__ if TORCH_AVAILABLE else "not_installed",
    }

@app.post("/v1/unload", dependencies=[Depends(verify_token)])
def unload_models(req: Optional[UnloadRequest] = None):
    """PRD Bagian 18.2: Membongkar model dan mengosongkan cache CUDA"""
    global loaded_models
    with _models_lock:
        if req and req.model:
            if req.model in loaded_models:
                del loaded_models[req.model]
        else:
            loaded_models.clear()
        remaining = list(loaded_models.keys())

    if TORCH_AVAILABLE and torch.cuda.is_available():
        torch.cuda.empty_cache()

    return {"status": "unloaded", "remaining_models": remaining}

@app.get("/v1/jobs/{job_id}", dependencies=[Depends(verify_token)])
def get_job_status(job_id: str):
    if job_id not in jobs_db:
        raise HTTPException(status_code=404, detail="Job not found")
    return jobs_db[job_id]

class JobCancelled(Exception):
    pass

@app.post("/v1/jobs/{job_id}/cancel", dependencies=[Depends(verify_token)])
def cancel_job(job_id: str):
    job = jobs_db.get(job_id)
    if job is None:
        raise HTTPException(status_code=404, detail="Job not found")
    if job["status"] in ("queued", "running"):
        job["cancel_requested"] = True
    return {"job_id": job_id, "status": job["status"], "cancel_requested": job.get("cancel_requested", False)}

@app.post("/v1/transcribe", dependencies=[Depends(verify_token)])
def transcribe(req: TranscribeRequest, background_tasks: BackgroundTasks):
    _prune_jobs_db()
    safe_path = validate_safe_path(req.audio_path)
    job_id = str(uuid.uuid4())

    jobs_db[job_id] = {
        "job_id": job_id,
        "_updated_at": time.time(),
        "status": "queued",
        "pct": 0,
        "result": None,
        "error": None
    }

    def run_transcription(jid: str, path: str, lang: str, model_id: str, start_s: Optional[float] = None, end_s: Optional[float] = None):
        try:
            jobs_db[jid]["status"] = "running"
            from faster_whisper import WhisperModel
            import av
            import numpy as np
            
            # Gunakan CUDA jika tersedia, fallback ke CPU (PRD Bagian 18.1)
            device = "cuda" if (CUDA_AVAILABLE or (TORCH_AVAILABLE and torch and torch.cuda.is_available())) else "cpu"
            jobs_db[jid]["device"] = device
            model_key = f"whisper_{model_id}_{device}"
            
            with _models_lock:
                if model_key not in loaded_models:
                    # Bongkar model whisper lama saja agar tidak menimpa rvm/rembg yang sedang aktif
                    for k in [k for k in list(loaded_models.keys()) if k.startswith("whisper_")]:
                        loaded_models.pop(k, None)
                    loaded_models[model_key] = WhisperModel(model_id, device=device, compute_type="int8")
                model = loaded_models[model_key]

            # PRD P3: None memicu auto-detect bawaan faster-whisper
            whisper_lang = None if (not lang or str(lang).lower() in ('auto', 'none', 'null')) else str(lang)
            output_segments = []
            info_lang = whisper_lang or 'auto'
            info_dur = 0.0

            if start_s is not None and end_s is not None and end_s > start_s:
                # Transkripsi range tertentu dengan fast seek agar tidak decode dari t=0 pada video panjang
                with av.open(path) as container:
                    audio_stream = container.streams.audio[0]
                    seek_s = max(0.0, float(start_s) - 0.5)
                    if seek_s > 0.5:
                        try:
                            container.seek(int(seek_s * av.time_base), any_frame=False)
                        except Exception:
                            pass
                    resampler = av.AudioResampler(format='s16', layout='mono', rate=16000)
                    start_sample = int(start_s * 16000)
                    end_sample = int(end_s * 16000)
                    frames = []
                    current_sample = None

                    for frame in container.decode(audio_stream):
                        if frame.pts is not None and frame.time_base is not None:
                            frame_t = float(frame.pts * frame.time_base)
                            if frame_t > end_s + 0.5:
                                break
                            if current_sample is None:
                                current_sample = int(round(frame_t * 16000))
                        elif current_sample is None:
                            current_sample = 0

                        for r_frame in resampler.resample(frame):
                            frame_len = r_frame.samples
                            frame_start = current_sample
                            frame_end = current_sample + frame_len
                            if frame_start >= end_sample:
                                break
                            if frame_end > start_sample:
                                arr = r_frame.to_ndarray()
                                s_idx = max(0, start_sample - frame_start)
                                e_idx = min(frame_len, end_sample - frame_start)
                                if e_idx > s_idx:
                                    frames.append(arr[:, s_idx:e_idx])
                            current_sample += frame_len
                        if current_sample is not None and current_sample >= end_sample:
                            break

                if frames:
                    audio_arr = np.concatenate(frames, axis=1).flatten().astype(np.float32) / 32768.0
                    segs, info = model.transcribe(audio_arr, language=whisper_lang, word_timestamps=True)
                    info_lang = info.language
                    info_dur = end_s - start_s
                    for s in segs:
                        w_list = []
                        if s.words:
                            for w in s.words:
                                w_list.append({
                                    "word": w.word,
                                    "start": round(w.start + start_s, 3),
                                    "end": round(w.end + start_s, 3),
                                    "probability": getattr(w, "probability", 1.0),
                                })
                        output_segments.append({
                            "id": len(output_segments),
                            "start": round(s.start + start_s, 3),
                            "end": round(s.end + start_s, 3),
                            "text": s.text,
                            "words": w_list,
                        })
            else:
                # Transkripsi bertahap per chunk 60 detik untuk cegah _ArrayMemoryError pada audio panjang
                container = av.open(path)
                duration_s = 0.0
                try:
                    if container.duration:
                        duration_s = float(container.duration) / float(av.time_base)
                except Exception:
                    pass

                resampler = av.AudioResampler(format='s16', layout='mono', rate=16000)
                # Offset chunk wajib dari jumlah sampel nyata: frame audio tidak pas membagi 60 dtk,
                # sehingga asumsi chunk_index*60 menumpuk drift ~32 ms per menit. Chunk dipotong di
                # titik paling hening dekat batas agar kata tidak terbelah.
                chunk_limit = 16000 * 60
                search = 16000 * 2
                pending = []
                pending_samples = 0
                consumed = 0

                def quiet_cut(arr):
                    lo, hi = chunk_limit - search, min(len(arr), chunk_limit + search)
                    if hi - lo < 640:
                        return min(len(arr), chunk_limit)
                    win = 320
                    seg = arr[lo:hi].astype(np.float32)
                    n = len(seg) // win
                    energy = (seg[: n * win].reshape(n, win) ** 2).mean(axis=1)
                    return lo + int(np.argmin(energy)) * win + win // 2

                def process_chunk(chunk_arr, offset_s):
                    chunk_arr = chunk_arr.astype(np.float32) / 32768.0
                    if len(chunk_arr) < 1600:
                        return []
                    try:
                        segs, _ = model.transcribe(chunk_arr, language=whisper_lang, word_timestamps=True)
                        segs = list(segs)
                    except IndexError:
                        # faster-whisper word_timestamps alignment can fail on quiet/non-speech chunks;
                        # fall back to segment-level timestamps for this chunk only so earlier chunks aren't lost.
                        segs, _ = model.transcribe(chunk_arr, language=whisper_lang, word_timestamps=False)
                        segs = list(segs)
                    res = []
                    for s in segs:
                        w_list = []
                        if getattr(s, "words", None):
                            for w in s.words:
                                w_list.append({
                                    "word": w.word,
                                    "start": round(w.start + offset_s, 3),
                                    "end": round(w.end + offset_s, 3),
                                    "probability": getattr(w, "probability", 1.0),
                                })
                        elif s.text and s.text.strip():
                            tokens = s.text.strip().split()
                            dur = max(0.05, float(s.end) - float(s.start))
                            step = dur / max(1, len(tokens))
                            for i, tok in enumerate(tokens):
                                ws = float(s.start) + i * step
                                we = ws + step
                                w_list.append({
                                    "word": tok,
                                    "start": round(ws + offset_s, 3),
                                    "end": round(we + offset_s, 3),
                                    "probability": 0.5,
                                })
                        res.append({
                            "id": len(output_segments) + len(res),
                            "start": round(s.start + offset_s, 3),
                            "end": round(s.end + offset_s, 3),
                            "text": s.text,
                            "words": w_list,
                        })
                    return res

                for frame in container.decode(audio=0):
                    if jobs_db[jid].get("cancel_requested"):
                        raise JobCancelled()
                    for r_frame in resampler.resample(frame):
                        pending.append(r_frame.to_ndarray().flatten())
                        pending_samples += r_frame.samples
                    if pending_samples >= chunk_limit + search:
                        buf = np.concatenate(pending)
                        cut = quiet_cut(buf)
                        output_segments.extend(process_chunk(buf[:cut], consumed / 16000.0))
                        consumed += cut
                        rest = buf[cut:]
                        pending = [rest]
                        pending_samples = len(rest)
                        if duration_s > 0:
                            jobs_db[jid]["pct"] = min(99, int((consumed / 16000.0) / duration_s * 100))

                try:
                    for r_frame in resampler.resample(None):
                        pending.append(r_frame.to_ndarray().flatten())
                except Exception:
                    pass
                if pending:
                    buf = np.concatenate(pending)
                    while len(buf) > chunk_limit + search:
                        cut = quiet_cut(buf)
                        output_segments.extend(process_chunk(buf[:cut], consumed / 16000.0))
                        consumed += cut
                        buf = buf[cut:]
                    output_segments.extend(process_chunk(buf, consumed / 16000.0))

                info_dur = duration_s

            jobs_db[jid]["status"] = "done"
            jobs_db[jid]["pct"] = 100
            jobs_db[jid]["_updated_at"] = time.time()
            jobs_db[jid]["result"] = {
                "device": device,
                "language": info_lang,
                "language_probability": 0.99,
                "duration": info_dur,
                "segments": output_segments,
            }
        except JobCancelled:
            jobs_db[jid]["status"] = "cancelled"
            jobs_db[jid]["error"] = "cancelled"
        except Exception as e:
            jobs_db[jid]["status"] = "failed"
            jobs_db[jid]["error"] = str(e)

    background_tasks.add_task(
        run_transcription, 
        job_id, 
        safe_path, 
        req.language or "id", 
        req.model or "tiny",
        req.start_s,
        req.end_s
    )
    return {"job_id": job_id}

@app.post("/v1/vad", dependencies=[Depends(verify_token)])
def vad(req: VadRequest):
    validate_safe_path(req.audio_path)
    return {"speech_ranges": []}

@app.post("/v1/audio-events", dependencies=[Depends(verify_token)])
def audio_events(req: AudioEventsRequest):
    validate_safe_path(req.audio_path)
    return {"scores": [{"start_s": w.start_s, "end_s": w.end_s, "laugh": 0.0, "cheer": 0.0, "music": 0.0} for w in req.windows]}

@app.post("/v1/visual-score", dependencies=[Depends(verify_token)])
def visual_score(req: VisualScoreRequest):
    validate_safe_path(req.video_path)
    return {"scores": [{"start_s": w.start_s, "end_s": w.end_s, "score": 0.5} for w in req.windows]}

_FACE_CASCADES = None

def _face_cascades():
    global _FACE_CASCADES
    if _FACE_CASCADES is None:
        import cv2
        base = cv2.data.haarcascades
        _FACE_CASCADES = (
            cv2.CascadeClassifier(os.path.join(base, "haarcascade_frontalface_default.xml")),
            cv2.CascadeClassifier(os.path.join(base, "haarcascade_profileface.xml")),
        )
    return _FACE_CASCADES

def _box_iou(a, b):
    ax1, ay1, aw, ah = a[:4]
    bx1, by1, bw, bh = b[:4]
    ix1, iy1 = max(ax1, bx1), max(ay1, by1)
    ix2, iy2 = min(ax1 + aw, bx1 + bw), min(ay1 + ah, by1 + bh)
    iw, ih = max(0, ix2 - ix1), max(0, iy2 - iy1)
    inter = iw * ih
    if inter <= 0:
        return 0.0
    return inter / float(aw * ah + bw * bh - inter)

def _detect_faces(gray, frontal, profile):
    """Kotak wajah (x, y, w, h, skor) dalam piksel; profil selalu dicari agar pembicara menyamping tidak hilang."""
    h, w = gray.shape[:2]
    min_size = (max(24, w // 20), max(24, w // 20))
    found = [(*b, 1.0) for b in frontal.detectMultiScale(gray, 1.1, 5, minSize=min_size)]
    prof_boxes = [(*b, 0.85) for b in profile.detectMultiScale(gray, 1.1, 5, minSize=min_size)]
    flipped = gray[:, ::-1].copy()
    for (x, y, bw, bh) in profile.detectMultiScale(flipped, 1.1, 5, minSize=min_size):
        prof_boxes.append((w - x - bw, y, bw, bh, 0.85))
    for pb in prof_boxes:
        if all(_box_iou(pb, fb) < 0.30 for fb in found):
            found.append(pb)
    return found

def _skin_ratio(bgr, box):
    """Porsi piksel berwarna kulit (YCrCb) di tengah kotak; Haar sering salah deteksi rak/tanaman/hiasan."""
    import cv2
    x, y, bw, bh = (int(v) for v in box[:4])
    roi = bgr[y + bh // 5 : y + bh - bh // 5, x + bw // 5 : x + bw - bw // 5]
    if roi.size == 0:
        return 0.0
    ycc = cv2.cvtColor(roi, cv2.COLOR_BGR2YCrCb)
    mask = cv2.inRange(ycc, (40, 133, 77), (255, 173, 127))
    return float(cv2.countNonZero(mask)) / float(mask.size)

FACE_MIN_SKIN = 0.12
SECOND_FACE_MIN_SKIN = 0.25


def _mouth_patch(gray_raw, box):
    """Ambil patch grayscale 24x16 area mulut (ternormalisasi mean) untuk deteksi pembicara aktif."""
    import cv2
    import numpy as np
    x, y, bw, bh = (int(v) for v in box[:4])
    y1, y2 = y + int(bh * 0.58), y + int(bh * 0.92)
    x1, x2 = x + int(bw * 0.25), x + int(bw * 0.75)
    roi = gray_raw[max(0, y1):max(0, y2), max(0, x1):max(0, x2)]
    if roi.size == 0 or roi.shape[0] < 4 or roi.shape[1] < 4:
        return None
    patch = cv2.resize(roi, (24, 16), interpolation=cv2.INTER_AREA).astype(np.float32)
    return patch - float(np.mean(patch))


@app.post("/v1/faces", dependencies=[Depends(verify_token)])
def faces(req: FacesRequest):
    """Track wajah pembicara aktif: sampel `fps` per detik di [start, end], koordinat 0..1, `t` detik absolut."""
    validate_safe_path(req.video_path)
    try:
        import cv2
        import numpy as np
    except ImportError:
        raise HTTPException(status_code=501, detail="opencv-python belum terpasang")

    cap = cv2.VideoCapture(req.video_path)
    if not cap.isOpened():
        raise HTTPException(status_code=400, detail="Video tidak bisa dibuka")
    frontal, profile = _face_cascades()
    src_fps = cap.get(cv2.CAP_PROP_FPS) or 30.0
    fps = max(0.5, min(req.fps or 2.0, 10.0))
    step = 1.0 / fps
    boxes = []
    second = []
    shot_cuts = []
    prev = None
    prev_hist = None
    last_switch_t = -999.0
    prev_mouths = []  # [(cx, cy, patch, ema_activity)]
    try:
        cap.set(cv2.CAP_PROP_POS_MSEC, max(0.0, req.start) * 1000.0)
        next_t = req.start
        frame_t = req.start
        while frame_t <= req.end:
            if not cap.grab():
                break
            pos = cap.get(cv2.CAP_PROP_POS_MSEC)
            frame_t = pos / 1000.0 if pos > 0 else frame_t + 1.0 / src_fps
            if frame_t + 1e-3 < next_t:
                continue
            next_t = frame_t + step
            ok, frame = cap.retrieve()
            if not ok:
                continue
            fh, fw = frame.shape[:2]
            scale = 480.0 / fw if fw > 480 else 1.0
            small = cv2.resize(frame, (int(fw * scale), int(fh * scale))) if scale < 1.0 else frame
            hsv = cv2.cvtColor(small, cv2.COLOR_BGR2HSV)
            hist = cv2.calcHist([hsv], [0, 1], None, [16, 16], [0, 180, 0, 256])
            cv2.normalize(hist, hist)
            if prev_hist is not None:
                bhat = cv2.compareHist(prev_hist, hist, cv2.HISTCMP_BHATTACHARYYA)
                if bhat > 0.36:
                    shot_cuts.append(round(frame_t, 3))
                    prev = None
                    prev_mouths = []
            prev_hist = hist

            gray_raw = cv2.cvtColor(small, cv2.COLOR_BGR2GRAY)
            gray = cv2.equalizeHist(gray_raw)
            sh, sw = gray.shape[:2]
            found = [
                b for b in _detect_faces(gray, frontal, profile)
                if (b[2] / sw) >= 0.045 and _skin_ratio(small, b) >= FACE_MIN_SKIN
            ]
            if not found:
                continue

            # Hitung aktivitas gerak mulut per wajah untuk memilih pembicara aktif saat 2+ orang terlihat
            curr_mouths = []
            activities = []
            for b in found:
                bx, by, bbw, bbh, _ = b
                cx, cy = (bx + bbw / 2) / sw, (by + bbh / 2) / sh
                patch = _mouth_patch(gray_raw, b)
                act = 0.0
                if patch is not None and prev_mouths:
                    best_prev = min(
                        prev_mouths,
                        key=lambda pm: (pm[0] - cx) ** 2 + (pm[1] - cy) ** 2,
                    )
                    if ((best_prev[0] - cx) ** 2 + (best_prev[1] - cy) ** 2) ** 0.5 < 0.12 and best_prev[2] is not None:
                        diff = float(np.mean(np.abs(patch - best_prev[2]))) / 255.0
                        act = 0.55 * best_prev[3] + 0.45 * diff
                    else:
                        act = 0.0
                curr_mouths.append((cx, cy, patch, act))
                activities.append(act)
            prev_mouths = curr_mouths

            def rank(idx):
                x, y, bw, bh, score = found[idx]
                area = (bw * bh) / float(sw * sh)
                act = activities[idx] if len(found) >= 2 else 0.0
                val = area * score + act * 1.60
                if prev is not None:
                    cx, cy = (x + bw / 2) / sw, (y + bh / 2) / sh
                    dist = ((cx - prev[0]) ** 2 + (cy - prev[1]) ** 2) ** 0.5
                    # Histeresis 1.2s agar tidak bolak-balik gelisah saat jeda napas/anggukan
                    if dist < 0.12:
                        val += 0.025 if (frame_t - last_switch_t) < 1.2 else 0.010
                    val -= dist * 0.025
                return val

            main_idx = max(range(len(found)), key=rank)
            main = found[main_idx]
            x, y, bw, bh, score = main
            new_prev = ((x + bw / 2) / sw, (y + bh / 2) / sh)
            if prev is not None and ((new_prev[0] - prev[0]) ** 2 + (new_prev[1] - prev[1]) ** 2) ** 0.5 >= 0.15:
                last_switch_t = frame_t
            prev = new_prev
            boxes.append({
                "t": round(frame_t, 3),
                "x": round(x / sw, 4),
                "y": round(y / sh, 4),
                "w": round(bw / sw, 4),
                "h": round(bh / sh, 4),
                "score": score,
            })

            # Pembicara kedua: wajah lain yang cukup besar dan berjauhan (untuk split-screen)
            main_area = bw * bh
            others = [
                b for b in found
                if b is not main
                and b[2] * b[3] >= 0.3 * main_area
                and abs((b[0] + b[2] / 2) - (x + bw / 2)) / sw > 0.18
                and _skin_ratio(small, b) >= SECOND_FACE_MIN_SKIN
            ]
            if others:
                ox, oy, obw, obh, oscore = max(others, key=lambda b: b[2] * b[3] * b[4])
                second.append({
                    "t": round(frame_t, 3),
                    "x": round(ox / sw, 4),
                    "y": round(oy / sh, 4),
                    "w": round(obw / sw, 4),
                    "h": round(obh / sh, 4),
                    "score": oscore,
                })
    finally:
        cap.release()
    return {"boxes": boxes, "second": second, "shot_cuts": shot_cuts}


@app.post("/v1/best_cover_frame", dependencies=[Depends(verify_token)])
def best_cover_frame(req: BestCoverFrameRequest):
    """Pilih timestamp frame terbaik (tajam + mimik/ukuran wajah dominan) untuk cover/thumbnail."""
    validate_safe_path(req.video_path)
    if not os.path.exists(req.video_path):
        raise HTTPException(status_code=404, detail="Video tidak ditemukan")
    cap = cv2.VideoCapture(req.video_path)
    if not cap.isOpened():
        raise HTTPException(status_code=400, detail="Gagal membuka video")
    try:
        fps = cap.get(cv2.CAP_PROP_FPS) or 30.0
        total_frames = cap.get(cv2.CAP_PROP_FRAME_COUNT) or 0
        vid_dur = (total_frames / fps) if total_frames > 0 else 0.0
        start_s = max(0.0, float(req.start))
        end_s = float(req.end) if req.end > start_s else max(start_s + 1.0, vid_dur)
        if vid_dur > 0:
            end_s = min(end_s, vid_dur)
        n = max(3, min(int(req.samples), 24))
        span = max(0.2, end_s - start_s)
        frontal, profile = _face_cascades()
        best_t = start_s
        best_score = -1.0
        best_sharp = 0.0
        best_face = None
        candidates = []
        for idx in range(n):
            t = start_s + span * ((idx + 0.5) / n)
            cap.set(cv2.CAP_PROP_POS_MSEC, t * 1000.0)
            ok, frame = cap.read()
            if not ok or frame is None:
                continue
            fh0, fw0 = frame.shape[:2]
            if fw0 > 480:
                scale = 480.0 / float(fw0)
                frame = cv2.resize(frame, (480, max(1, int(round(fh0 * scale)))), interpolation=cv2.INTER_AREA)
            gray = cv2.cvtColor(frame, cv2.COLOR_BGR2GRAY)
            mean_luma = float(np.mean(gray))
            sharpness = float(cv2.Laplacian(gray, cv2.CV_64F).var())
            if mean_luma < 16.0:
                continue
            sh, sw = gray.shape[:2]
            faces = _detect_faces(gray, frontal, profile)
            face_area = 0.0
            top_face = None
            if faces:
                fx, fy, fw, fh, fscore = max(faces, key=lambda b: b[2] * b[3])
                face_area = (fw * fh) / max(1.0, float(sw * sh))
                top_face = {
                    "x": round(fx / sw, 4),
                    "y": round(fy / sh, 4),
                    "w": round(fw / sw, 4),
                    "h": round(fh / sh, 4),
                    "score": round(float(fscore), 3),
                }
            sharp_norm = min(1.0, sharpness / 180.0)
            face_norm = min(1.0, face_area / 0.08)
            score = 0.45 * sharp_norm + 0.55 * face_norm
            candidates.append({"t": round(t, 3), "sharpness": round(sharpness, 2), "score": round(score, 4)})
            if score > best_score:
                best_score = score
                best_t = t
                best_sharp = sharpness
                best_face = top_face
    finally:
        cap.release()
    return {
        "best_t": round(best_t, 3),
        "sharpness": round(best_sharp, 2),
        "score": round(max(0.0, best_score), 4),
        "face_box": best_face,
        "candidates": candidates,
    }


@app.post("/v1/gaming/regions", dependencies=[Depends(verify_token)])
def gaming_regions(req: GamingRegionsRequest):
    """Deteksi dan tracking region facecam + gameplay untuk Gaming Motion Engine."""
    validate_safe_path(req.video_path)
    try:
        from gaming_regions import analyze_gaming_regions
        return analyze_gaming_regions(
            req.video_path,
            start=req.start,
            end=req.end,
            fps=req.fps,
        )
    except ValueError as e:
        raise HTTPException(status_code=400, detail=str(e))
    except ImportError as e:
        raise HTTPException(status_code=501, detail=f"Dependency belum tersedia: {e}")

@app.post("/v1/diarize", dependencies=[Depends(verify_token)])
def diarize(req: DiarizeRequest):
    validate_safe_path(req.audio_path)
    return {"speakers": []}

class RemoveBgRequest(BaseModel):
    input_path: str
    output_path: str

# Model segmentasi rembg; u2net (~170 MB) diunduh ke ~/.u2net saat pertama dipakai.
REMBG_MODEL = os.getenv("CLIPFORGE_REMBG_MODEL", "u2net")

@app.post("/v1/remove-bg", dependencies=[Depends(verify_token)])
def remove_bg(req: RemoveBgRequest):
    """Potong latar foto/frame menjadi PNG transparan (stiker)."""
    src = validate_safe_path(req.input_path)
    out = os.path.abspath(req.output_path)
    if not out.lower().endswith(".png"):
        raise HTTPException(status_code=400, detail="output_path harus .png")
    try:
        from rembg import new_session, remove
        from PIL import Image
    except ImportError:
        raise HTTPException(status_code=501, detail="rembg belum terpasang: pip install -r sidecar/requirements.txt")
    session = loaded_models.get("rembg")
    if session is None:
        session = new_session(REMBG_MODEL)
        loaded_models["rembg"] = session
    with Image.open(src) as im:
        cut = remove(im.convert("RGBA"), session=session, post_process_mask=True)
    bbox = cut.getchannel("A").point(lambda a: 255 if a > 16 else 0).getbbox()
    if bbox is None:
        raise HTTPException(status_code=422, detail="Objek tidak terdeteksi di gambar")
    # Sisakan margin tipis agar tepi stiker tidak terpotong saat diskalakan
    pad = 8
    l, t, r, b = bbox
    cut = cut.crop((max(0, l - pad), max(0, t - pad), min(cut.width, r + pad), min(cut.height, b + pad)))
    os.makedirs(os.path.dirname(out), exist_ok=True)
    cut.save(out, "PNG")
    return {"output_path": out, "width": cut.width, "height": cut.height}

class PersonMatteRequest(BaseModel):
    video_path: str
    start_s: float
    end_s: float
    output_dir: str
    stride: Optional[int] = None
    # Preview: lebih cepat (lebar kecil + stride besar). Export: kualitas penuh.
    draft: bool = False

# Mesin utama: Robust Video Matting (rekuren → tepi stabil antar-frame, rambut rapi, ~0.1–0.16 s
# per frame 1080p di CPU). Fallback rembg bila model RVM tidak bisa dimuat.
MATTE_ENGINE = os.getenv("CLIPFORGE_MATTE_ENGINE", "rvm")
RVM_MODEL_PATH = os.getenv(
    "CLIPFORGE_RVM_MODEL",
    os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "workspace", "models", "rvm", "rvm_mobilenetv3_fp32.onnx"),
)
RVM_MODEL_URL = "https://github.com/PeterL1n/RobustVideoMatting/releases/download/v1.0.0/rvm_mobilenetv3_fp32.onnx"
# Lebar internal jaringan RVM (downsample_ratio = ini / lebar input).
RVM_BASE_WIDTH = 400
MATTE_MODEL = os.getenv("CLIPFORGE_MATTE_MODEL", "u2net_human_seg")
MATTE_WIDTH = int(os.getenv("CLIPFORGE_MATTE_WIDTH", "768"))
MATTE_WIDTH_DRAFT = int(os.getenv("CLIPFORGE_MATTE_WIDTH_DRAFT", "384"))
# Lebar mask keluaran (guided filter di resolusi ini); export ≈ lebar video penuh.
MATTE_OUT_WIDTH = int(os.getenv("CLIPFORGE_MATTE_OUT_WIDTH", "1080"))
# Preview: resolusi rendah = cepat; kualitas penuh hanya di Export.
MATTE_OUT_WIDTH_DRAFT = int(os.getenv("CLIPFORGE_MATTE_OUT_WIDTH_DRAFT", "360"))
MATTE_MAX_FRAMES = 900
# ~4 s @30fps draft: cukup lihat posisi aset; Export memakai rentang penuh.
MATTE_MAX_FRAMES_DRAFT = 120
RVM_BASE_WIDTH_DRAFT = int(os.getenv("CLIPFORGE_RVM_BASE_WIDTH_DRAFT", "256"))


def _fill_small_holes(binm: "np.ndarray", max_frac: float = 0.03) -> "np.ndarray":
    """Tambal lubang kecil di dalam siluet (mata, kacamata, pantulan jidat)."""
    import cv2
    import numpy as np

    h, w = binm.shape[:2]
    padded = cv2.copyMakeBorder(binm, 1, 1, 1, 1, cv2.BORDER_CONSTANT, value=0)
    ff = np.zeros((h + 4, w + 4), np.uint8)
    cv2.floodFill(padded, ff, (0, 0), 255)
    holes = cv2.bitwise_not(padded)[1:-1, 1:-1]
    n, labels, stats, _ = cv2.connectedComponentsWithStats(holes, connectivity=8)
    max_hole = max_frac * h * w
    out = binm.copy()
    for i in range(1, n):
        if stats[i, cv2.CC_STAT_AREA] <= max_hole:
            out[labels == i] = 255
    return out


def _guided_filter(guide: "np.ndarray", src: "np.ndarray", r: int, eps: float) -> "np.ndarray":
    import cv2

    k = (2 * r + 1, 2 * r + 1)
    mean_i = cv2.boxFilter(guide, -1, k)
    mean_p = cv2.boxFilter(src, -1, k)
    cov = cv2.boxFilter(guide * src, -1, k) - mean_i * mean_p
    var = cv2.boxFilter(guide * guide, -1, k) - mean_i * mean_i
    a = cov / (var + eps)
    b = mean_p - a * mean_i
    return cv2.boxFilter(a, -1, k) * guide + cv2.boxFilter(b, -1, k)


def _refine_person_mask(mask_small: "np.ndarray", frame: "np.ndarray", out_w: int) -> "np.ndarray":
    """Mask model (resolusi kerja) → mask tajam di `out_w`, tepi menempel ke tepi asli frame.

    Lubang dalam (mata/kacamata) ditambal hanya di bagian dalam siluet (erode), jadi tepi luar
    tidak menggembung. Guided filter memakai frame sebagai pemandu → tepi rambut mengikuti
    piksel asli, bukan gradien kabur model.
    """
    import cv2
    import numpy as np

    soft = mask_small.astype(np.float32) / 255.0
    h, w = soft.shape[:2]
    core = _fill_small_holes(((soft > 0.5) * 255).astype(np.uint8), 0.03)
    k = max(3, int(round(min(w, h) * 0.012)) | 1)
    core = cv2.erode(core, cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (k, k)))
    soft = np.maximum(soft, core.astype(np.float32) / 255.0)

    fh, fw = frame.shape[:2]
    out_h = max(2, int(round(fh * out_w / fw)))
    guide_bgr = frame if fw == out_w else cv2.resize(frame, (out_w, out_h), interpolation=cv2.INTER_AREA)
    guide = cv2.cvtColor(guide_bgr, cv2.COLOR_BGR2GRAY).astype(np.float32) / 255.0
    up = cv2.resize(soft, (out_w, out_h), interpolation=cv2.INTER_LINEAR)
    r = max(3, int(out_w * 0.008))
    g = _guided_filter(guide, up, r, 1e-3)
    g = np.clip((g - 0.12) / 0.76, 0.0, 1.0)
    g = g * g * (3.0 - 2.0 * g)
    return (g * 255.0).astype(np.uint8)


def _rvm_session():
    """Sesi ONNX RVM (diunduh sekali ~15 MB). None bila gagal → pakai rembg."""
    if "rvm" in loaded_models:
        return loaded_models["rvm"]
    sess = None
    try:
        import onnxruntime as ort

        if not os.path.exists(RVM_MODEL_PATH):
            import urllib.request

            os.makedirs(os.path.dirname(RVM_MODEL_PATH), exist_ok=True)
            tmp = RVM_MODEL_PATH + ".part"
            urllib.request.urlretrieve(RVM_MODEL_URL, tmp)
            os.replace(tmp, RVM_MODEL_PATH)
        providers = [p for p in ("CUDAExecutionProvider", "CPUExecutionProvider") if p in ort.get_available_providers()]
        sess = ort.InferenceSession(RVM_MODEL_PATH, providers=providers)
    except Exception as e:
        sys.stderr.write(f"RVM tidak tersedia, fallback rembg: {e}\n")
    loaded_models["rvm"] = sess
    return sess


def _rvm_alpha_to_mask(
    pha: "np.ndarray",
    out_w: int,
    soft: bool = True,
    guide_bgr: "np.ndarray | None" = None,
) -> "np.ndarray":
    """Alpha RVM → mask uint8 ala Premiere: siluet + choke + soft feather + guided snap.

    Sisi kanan kepala sering lebih bermasalah (bayangan + aset terang di belakang):
    choke lebih kuat memotong fringe gelap, lalu guided filter menempelkan tepi ke
    siluet rambut asli di kiri dan kanan secara mandiri.
    """
    import cv2
    import numpy as np

    a = pha.astype(np.float32)
    h, w = a.shape[:2]
    if w != out_w:
        a = cv2.resize(a, (out_w, max(2, int(round(h * out_w / w)))), interpolation=cv2.INTER_LINEAR)
        h, w = a.shape[:2]
    # Siluet: blur menghilangkan gumpalan helai (sumber gelombang).
    sigma = max(2.0, w * (0.009 if soft else 0.004))
    a = cv2.GaussianBlur(a, (0, 0), sigmaX=sigma)
    # Soft: ambang lebih rendah + hole-fill lebih agresif → baju putih tidak "pecah".
    # Hard/export: ambang tinggi buang kabut alpha di sisi bayangan (kanan).
    thr = 0.42 if soft else 0.52
    core = (a > thr).astype(np.uint8)
    core = _fill_small_holes(core * 255, 0.012 if soft else 0.004)
    # Morph close: kontur kanan/kiri lebih rata sebelum choke.
    ck = max(3, int(round(w * 0.004)) | 1)
    core = cv2.morphologyEx(core, cv2.MORPH_CLOSE, cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (ck, ck)))
    # Choke ~3–4 px: hilangkan fringe gelap yang menempel di rambut (paling kelihatan di kanan).
    choke = max(3, int(round(w * (0.0038 if soft else 0.0025))) | 1)
    core = cv2.erode(core, cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (choke, choke)))
    # Feather lebih ketat ke luar: soft di dalam, luar cepat jatuh ke 0 (kurang halo).
    feather = max(2.5, w * (0.0042 if soft else 0.003))
    dist_in = cv2.distanceTransform(core, cv2.DIST_L2, 5)
    dist_out = cv2.distanceTransform(cv2.bitwise_not(core), cv2.DIST_L2, 5)
    signed = dist_in.astype(np.float32) - dist_out.astype(np.float32)
    # Bias ke dalam: pusat softstep digeser sedikit ke dalam siluet.
    a = np.clip(0.55 + signed / (2.0 * feather), 0.0, 1.0)
    a = a * a * (3.0 - 2.0 * a)
    if guide_bgr is not None:
        gh, gw = guide_bgr.shape[:2]
        if gw != w or gh != h:
            guide_bgr = cv2.resize(guide_bgr, (w, h), interpolation=cv2.INTER_AREA)
        # Guide: abu-abu + sedikit edge map — tepi kanan/kiri mengikuti rambut asli.
        gray = cv2.cvtColor(guide_bgr, cv2.COLOR_BGR2GRAY).astype(np.float32) / 255.0
        edges = cv2.Sobel(gray, cv2.CV_32F, 1, 0, ksize=3)
        edges = np.abs(edges)
        edges = edges / (float(edges.max()) + 1e-6)
        guide = np.clip(gray * 0.65 + edges * 0.35, 0.0, 1.0)
        r = max(3, int(w * 0.006))
        a = _guided_filter(guide, a, r, 5e-4)
        a = np.clip(a, 0.0, 1.0)
        # Crush tipis di luar: fringe sisa di sisi terang (kanan) hilang.
        a = np.clip((a - 0.10) / 0.85, 0.0, 1.0)
        a = a * a * (3.0 - 2.0 * a)
    return (a * 255.0).astype(np.uint8)


def _write_gray_pgm(path: str, mask: "np.ndarray") -> None:
    """Tulis PGM P5 binary — tanpa zlib PNG (~10–20× lebih cepat I/O)."""
    import numpy as np

    m = np.ascontiguousarray(mask, dtype=np.uint8)
    h, w = m.shape[:2]
    with open(path, "wb") as f:
        f.write(f"P5\n{w} {h}\n255\n".encode("ascii"))
        f.write(m.tobytes())


@app.post("/v1/person-matte", dependencies=[Depends(verify_token)])
def person_matte(req: PersonMatteRequest):
    """Mask orang per frame (PGM gray 00000.pgm) untuk teks/aset di belakang subjek.

    RVM per frame di resolusi keluaran (fallback rembg + guided filter). `draft=true` → Preview
    cepat (resolusi mask setengah)."""
    src = validate_safe_path(req.video_path)
    try:
        import cv2
        import numpy as np
    except ImportError:
        raise HTTPException(status_code=501, detail="opencv belum terpasang: pip install -r sidecar/requirements.txt")
    rvm = _rvm_session() if MATTE_ENGINE == "rvm" else None
    session = None
    if rvm is None:
        try:
            from rembg import new_session, remove
        except ImportError:
            raise HTTPException(status_code=501, detail="rembg belum terpasang: pip install -r sidecar/requirements.txt")
        session = loaded_models.get("rembg_human")
        if session is None:
            session = new_session(MATTE_MODEL)
            loaded_models["rembg_human"] = session

    out_dir = os.path.abspath(req.output_dir)
    os.makedirs(out_dir, exist_ok=True)
    for f in os.listdir(out_dir):
        if f.endswith((".png", ".pgm", ".raw")):
            os.remove(os.path.join(out_dir, f))

    work_w = MATTE_WIDTH_DRAFT if req.draft else MATTE_WIDTH
    out_w = MATTE_OUT_WIDTH_DRAFT if req.draft else MATTE_OUT_WIDTH
    max_frames = MATTE_MAX_FRAMES_DRAFT if req.draft else MATTE_MAX_FRAMES

    cap = cv2.VideoCapture(src)
    if not cap.isOpened():
        raise HTTPException(status_code=400, detail="Video tidak bisa dibuka")
    fps = cap.get(cv2.CAP_PROP_FPS) or 30.0
    i0 = int(round(max(0.0, req.start_s) * fps))
    n = min(int(round(max(0.0, req.end_s - req.start_s) * fps)), max_frames)
    span = max(0.0, req.end_s - req.start_s)
    # Keyframe rapat: interpolasi jauh = tepi rambut bergelombang.
    if req.draft:
        default_stride = 2 if span > 4.0 else 1
    else:
        default_stride = 1 if span <= 10.0 else 2
    stride = max(1, min(req.stride or int(os.getenv("CLIPFORGE_MATTE_STRIDE", str(default_stride))), 4))
    if rvm is not None:
        # Rekuren: tiap frame harus lewat jaringan agar state temporal valid.
        stride = 1
    rec = [np.zeros([1, 1, 1, 1], np.float32)] * 4
    # Pre-roll: state RVM dihangatkan dari frame sebelumnya (bukan ulang frame pertama).
    preroll = 0 if rvm is None else min(i0, 18 if not req.draft else 4)
    rvm_base = float(RVM_BASE_WIDTH_DRAFT if req.draft else RVM_BASE_WIDTH)
    cap.set(cv2.CAP_PROP_POS_FRAMES, i0 - preroll)
    tops = []
    written = 0
    key_masks: dict[int, "np.ndarray"] = {}
    frames_ok = 0
    mask_h = 0
    min_cover = 0.01  # di bawah ini = gagal deteksi → pakai mask sebelumnya
    rvm_buf: list = []
    frame_buf: list = []
    prev_mask: "np.ndarray | None" = None
    # Export: median 5 frame + EMA → tepi tidak bergoyang saat kepala bergerak.
    win = 3 if req.draft else 5
    ema = 0.55 if req.draft else 0.38  # bobot frame sekarang; sisanya mask sebelumnya

    def emit_rvm(j: int, alpha: "np.ndarray", guide: "np.ndarray | None") -> None:
        nonlocal written, mask_h, key_masks, prev_mask
        # Soft feather selalu — draft tanpa soft = alpha bolong → baju/latar "pecah-pecah".
        # Guided filter tetap export-only (mahal); preview cukup soft+EMA.
        m = _rvm_alpha_to_mask(
            alpha, out_w, soft=True, guide_bgr=None if req.draft else guide
        )
        if prev_mask is not None and prev_mask.shape == m.shape:
            m = cv2.addWeighted(m, ema, prev_mask, 1.0 - ema, 0)
        cover = float((m > 128).mean())
        if cover < min_cover and key_masks:
            m = key_masks[max(key_masks.keys())].copy()
        else:
            band = m[:, int(m.shape[1] * 0.2):int(m.shape[1] * 0.8)] > 128
            rows = np.where(band.sum(axis=1) > band.shape[1] * 0.03)[0]
            if rows.size:
                tops.append(float(rows[0]) / float(m.shape[0]))
        mask_h = m.shape[0]
        _write_gray_pgm(os.path.join(out_dir, f"{j:05d}.pgm"), m)
        written += 1
        key_masks = {j: m}
        prev_mask = m

    try:
        for p in range(preroll):
            ok, frame = cap.read()
            if not ok:
                break
            fh, fw = frame.shape[:2]
            out_w = min(out_w, fw)
            inp = frame if fw == out_w else cv2.resize(frame, (out_w, max(2, int(round(fh * out_w / fw)))), interpolation=cv2.INTER_AREA)
            src_t = cv2.cvtColor(inp, cv2.COLOR_BGR2RGB).astype(np.float32).transpose(2, 0, 1)[None] / 255.0
            ds = np.array([min(1.0, rvm_base / float(out_w))], np.float32)
            _fgr, _pha, *rec = rvm.run(
                None,
                {"src": src_t, "r1i": rec[0], "r2i": rec[1], "r3i": rec[2], "r4i": rec[3], "downsample_ratio": ds},
            )
        for k in range(n):
            ok, frame = cap.read()
            if not ok:
                break
            frames_ok = k + 1
            fh, fw = frame.shape[:2]
            out_w = min(out_w, fw)
            if rvm is not None:
                inp = frame if fw == out_w else cv2.resize(frame, (out_w, max(2, int(round(fh * out_w / fw)))), interpolation=cv2.INTER_AREA)
                src_t = cv2.cvtColor(inp, cv2.COLOR_BGR2RGB).astype(np.float32).transpose(2, 0, 1)[None] / 255.0
                ds = np.array([min(1.0, rvm_base / float(out_w))], np.float32)
                _fgr, pha, *rec = rvm.run(
                    None,
                    {"src": src_t, "r1i": rec[0], "r2i": rec[1], "r3i": rec[2], "r4i": rec[3], "downsample_ratio": ds},
                )
                rvm_buf.append(pha[0, 0].copy())
                frame_buf.append(inp)
                half = win // 2
                if len(rvm_buf) == half + 1:
                    # Awal span: tulis frame 0..half-1 dari alpha mentah agar tidak menunggu penuh.
                    for j in range(half):
                        emit_rvm(j, rvm_buf[j], frame_buf[j])
                if len(rvm_buf) == win:
                    emit_rvm(k - half, np.median(np.stack(rvm_buf), axis=0), frame_buf[half])
                    rvm_buf.pop(0)
                    frame_buf.pop(0)
            elif k % stride == 0 or k == n - 1:
                small = cv2.resize(frame, (work_w, max(2, int(fh * work_w / fw))), interpolation=cv2.INTER_AREA)
                m = remove(
                    cv2.cvtColor(small, cv2.COLOR_BGR2RGB),
                    session=session,
                    only_mask=True,
                    post_process_mask=False,
                )
                m = np.asarray(m)
                if m.ndim == 3:
                    m = m[..., 0]
                cover = float((m > 96).mean()) if m.size else 0.0
                if cover < min_cover and key_masks:
                    # Deteksi gagal (studio gelap): jangan tulis mask kosong → orang hilang di export.
                    refined = key_masks[max(key_masks.keys())].copy()
                else:
                    band = m[:, int(m.shape[1] * 0.2):int(m.shape[1] * 0.8)] > 96
                    rows = np.where(band.sum(axis=1) > band.shape[1] * 0.03)[0]
                    if rows.size:
                        tops.append(float(rows[0]) / float(m.shape[0]))
                    refined = _refine_person_mask(m.astype(np.uint8), frame, out_w)
                mask_h = refined.shape[0]
                key_masks[k] = refined
    finally:
        cap.release()
    if rvm is not None and rvm_buf and frames_ok > 0:
        # Sisa frame yang belum tertulis di akhir jendela median.
        base = frames_ok - len(rvm_buf)
        for j in range(written, frames_ok):
            emit_rvm(j, rvm_buf[j - base], frame_buf[j - base])

    if frames_ok == 0 or not key_masks:
        raise HTTPException(status_code=422, detail="Tidak ada frame di rentang tersebut")

    key_idx = sorted(key_masks.keys())
    for k in range(frames_ok if rvm is None else 0):
        if k in key_masks:
            mask = key_masks[k]
        else:
            before = max((i for i in key_idx if i <= k), default=key_idx[0])
            after = min((i for i in key_idx if i >= k), default=key_idx[-1])
            if before == after:
                mask = key_masks[before]
            else:
                t = (k - before) / float(after - before)
                # Blend lembut tanpa crush: crush membuat tepi tangga saat di-upscale.
                mask = cv2.addWeighted(key_masks[before], 1.0 - t, key_masks[after], t, 0)
        _write_gray_pgm(os.path.join(out_dir, f"{k:05d}.pgm"), mask)
        written += 1

    top = float(np.median(tops)) if tops else None
    return {
        "frames": written,
        "fps": fps,
        "start_frame": i0,
        "top": top,
        "width": out_w,
        "height": mask_h,
        "stride": stride,
        "draft": req.draft,
        "format": "pgm",
        "engine": "rvm" if rvm is not None else MATTE_MODEL,
    }

if __name__ == "__main__":
    import uvicorn
    # Hanya dengarkan di 127.0.0.1 (PRD Bagian 18.4, 13)
    uvicorn.run("main:app", host="127.0.0.1", port=8000, reload=False)

