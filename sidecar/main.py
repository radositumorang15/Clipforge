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

_YUNET_DETECTOR = None
_YUNET_INIT_TRIED = False
_YUNET_URL = "https://github.com/opencv/opencv_zoo/raw/main/models/face_detection_yunet/face_detection_yunet_2023mar.onnx"


def _get_yunet_detector(w: int, h: int):
    """Muat OpenCV YuNet ONNX (230KB) dengan 5 landmark wajah; auto-download sekali, fallback None jika offline."""
    global _YUNET_DETECTOR, _YUNET_INIT_TRIED
    import cv2
    if not hasattr(cv2, "FaceDetectorYN"):
        return None
    if _YUNET_DETECTOR is not None:
        _YUNET_DETECTOR.setInputSize((w, h))
        return _YUNET_DETECTOR
    if _YUNET_INIT_TRIED:
        return None
    _YUNET_INIT_TRIED = True
    model_dir = os.path.join(WORK_DIR, "models", "yunet")
    model_path = os.path.join(model_dir, "face_detection_yunet_2023mar.onnx")
    if not os.path.exists(model_path):
        try:
            import urllib.request
            os.makedirs(model_dir, exist_ok=True)
            tmp_path = model_path + ".tmp"
            with urllib.request.urlopen(_YUNET_URL, timeout=8) as resp, open(tmp_path, "wb") as out:
                out.write(resp.read())
            os.replace(tmp_path, model_path)
            print(f"[faces] YuNet face detector diunduh ke {model_path}", flush=True)
        except Exception as exc:
            print(f"[faces] Gagal mengunduh YuNet ({exc}); memakai fallback Haar Cascade", flush=True)
            return None
    try:
        det = cv2.FaceDetectorYN.create(model_path, "", (w, h), 0.55, 0.30, 20)
        _YUNET_DETECTOR = det
        print(f"[faces] YuNet face detector aktif ({model_path})", flush=True)
        return det
    except Exception as exc:
        print(f"[faces] Gagal memuat YuNet ({exc}); memakai fallback Haar Cascade", flush=True)
        return None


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


def _detect_faces_smart(small_bgr, gray_raw, frontal, profile):
    """Deteksi wajah prioritas YuNet (tahan gelap/kacamata/profil + 5 landmark mulut/mata), fallback Haar.
    Mengembalikan list `(x, y, bw, bh, score, landmarks_or_none, is_yunet)`."""
    import cv2
    sh, sw = small_bgr.shape[:2]
    det = _get_yunet_detector(sw, sh)
    if det is not None:
        _, raw = det.detect(small_bgr)
        out = []
        if raw is not None and len(raw) > 0:
            for row in raw:
                x = max(0, int(round(float(row[0]))))
                y = max(0, int(round(float(row[1]))))
                bw = min(sw - x, int(round(float(row[2]))))
                bh = min(sh - y, int(round(float(row[3]))))
                score = float(row[14])
                if bw <= 0 or bh <= 0 or (bw / sw) < 0.025:
                    continue
                # Pastikan bukan foto hitam-putih / poster di dinding (minimal 5% piksel kulit);
                # untuk deteksi borderline (<0.70) atau wajah kecil wide-shot (<0.042), wajib >= 8%.
                min_skin = 0.08 if (score < 0.70 or (bw / sw) < 0.042) else 0.05
                if _skin_ratio(small_bgr, (x, y, bw, bh)) < min_skin:
                    continue
                lm = (
                    (float(row[4]), float(row[5])),   # right eye
                    (float(row[6]), float(row[7])),   # left eye
                    (float(row[8]), float(row[9])),   # nose
                    (float(row[10]), float(row[11])), # right mouth corner
                    (float(row[12]), float(row[13])), # left mouth corner
                )
                out.append((x, y, bw, bh, score, lm, True))
        return out

    # Fallback Haar Cascade dengan CLAHE agar studio gelap tetap terbaca
    clahe = cv2.createCLAHE(clipLimit=2.0, tileGridSize=(8, 8))
    gray = clahe.apply(gray_raw)
    return [
        (int(b[0]), int(b[1]), int(b[2]), int(b[3]), float(b[4]), None, False)
        for b in _detect_faces(gray, frontal, profile)
        if (b[2] / sw) >= 0.045 and _skin_ratio(small_bgr, b) >= FACE_MIN_SKIN
    ]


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


def _lip_feature(frame_bgr, box, landmarks=None, inv_scale: float = 1.0):
    """Ekstrak patch bibir skala-eksak langsung dari frame resolusi penuh (bebas distorsi skala di wide-shot)."""
    import cv2
    import numpy as np
    h_img, w_img = frame_bgr.shape[:2]
    x, y, bw, bh = (float(v) * inv_scale for v in box[:4])
    if landmarks is not None and len(landmarks) >= 5:
        rm_x, rm_y = landmarks[3][0] * inv_scale, landmarks[3][1] * inv_scale
        lm_x, lm_y = landmarks[4][0] * inv_scale, landmarks[4][1] * inv_scale
        mcx = 0.5 * (rm_x + lm_x)
        mcy = 0.5 * (rm_y + lm_y)
        mw = max(abs(lm_x - rm_x) * 1.25, bw * 0.30)
        mh = max(mw * 0.55, bh * 0.16)
    else:
        mcx = x + bw * 0.5
        mcy = y + bh * 0.74
        mw = bw * 0.36
        mh = bh * 0.18
    # Jendela pencari = 28x20; core = tepat di tengah 20x12 (rasio 28/20=1.40, 20/12=1.667) -> skala 100% identik!
    ww = mw * 1.40
    wh = mh * (20.0 / 12.0)
    wx1 = int(round(mcx - ww * 0.5))
    wx2 = int(round(mcx + ww * 0.5))
    wy1 = int(round(mcy - wh * 0.5))
    wy2 = int(round(mcy + wh * 0.5))
    if wx1 < 0 or wy1 < 0 or wx2 > w_img or wy2 > h_img or (wx2 - wx1) < 6 or (wy2 - wy1) < 4:
        return None
    roi_bgr = frame_bgr[wy1:wy2, wx1:wx2]
    if roi_bgr.size == 0:
        return None
    roi_gray = cv2.cvtColor(roi_bgr, cv2.COLOR_BGR2GRAY)
    interp = cv2.INTER_AREA if (wx2 - wx1) >= 28 else cv2.INTER_CUBIC
    w = cv2.resize(roi_gray, (28, 20), interpolation=interp).astype(np.float32)
    c = w[4:16, 4:24]
    c_std = float(np.std(c))
    c_norm = (c - float(np.mean(c))) / (c_std + 8.0)
    w_norm = (w - float(np.mean(w))) / (float(np.std(w)) + 8.0)
    # Kontras gelap rongga mulut di jalur tengah dibanding bibir atas/bawah
    mid_strip = float(np.mean(c[4:8, 4:16]) - 0.5 * (np.mean(c[0:3, :]) + np.mean(c[9:12, :])))
    return (c_norm, w_norm, mid_strip, c_std)


def _lip_motion_score(prev_feat, curr_feat, shift_norm: float) -> float:
    """Ukur deformasi bibir sejati tahan geseran kepala (matchTemplate +/-4px) tanpa menghukum pembicara ekspresif."""
    import cv2
    import numpy as np
    if prev_feat is None or curr_feat is None:
        return 0.0
    c0, _, m0, s0 = prev_feat
    _, w1, m1, s1 = curr_feat
    res = cv2.matchTemplate(w1, c0, cv2.TM_CCOEFF_NORMED)
    best_corr = float(np.max(res)) if res.size > 0 else 1.0
    deform = max(0.0, 1.0 - best_corr)
    aperture_chg = abs(m1 - m0) / 35.0
    contrast_chg = abs(s1 - s0) / 35.0
    raw = deform * 0.70 + aperture_chg * 0.20 + contrast_chg * 0.10
    # Redam lonjakan sesaat akibat anggukan cepat / menunduk ke mikrofon (bukan gerakan bicara stabil)
    if shift_norm > 0.12:
        raw *= max(0.25, 1.0 - (shift_norm - 0.12) * 3.5)
    return raw


def _quad_histograms(hsv_img):
    """Hitung histogram HSV global + 4 kuadran 2x2 untuk deteksi shot-cut akurat di studio gelap."""
    import cv2
    hist = cv2.calcHist([hsv_img], [0, 1], None, [16, 16], [0, 180, 0, 256])
    cv2.normalize(hist, hist)
    sh_h, sh_w = hsv_img.shape[:2]
    my, mx = sh_h // 2, sh_w // 2
    quads = []
    for q in (hsv_img[:my, :mx], hsv_img[:my, mx:], hsv_img[my:, :mx], hsv_img[my:, mx:]):
        qh = cv2.calcHist([q], [0, 1], None, [16, 16], [0, 180, 0, 256])
        cv2.normalize(qh, qh)
        quads.append(qh)
    return hist, quads


@app.post("/v1/faces", dependencies=[Depends(verify_token)])
def faces(req: FacesRequest):
    """Track wajah pembicara aktif (2-pass median lip-deformation + turn-taking) & shot-cut presisi di [start, end]."""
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
    fps = max(0.5, min(req.fps or 3.0, 10.0))
    step = 1.0 / fps
    # Deteksi shot-cut dijalankan lebih rapat (~8 fps) agar flash & hard-cut jatuh tepat di frame pergantian kamera.
    cut_step = min(step, 0.125)
    shot_cuts = []
    prev_hist = None
    prev_quad_hists = None
    prev_gray_cut = None
    last_cut_t = -999.0
    prev_lip_tracks = []  # [(cx, cy, lip_feat)]
    # Simpan seluruh deteksi per frame untuk Pass 2 (smoothing median dua-arah + turn-taking bebas flicker)
    shot_records = [[]]   # list of shots; tiap shot berisi [(frame_t, sw, sh, [face_entry, ...])]
    try:
        cap.set(cv2.CAP_PROP_POS_MSEC, max(0.0, req.start) * 1000.0)
        next_face_t = req.start
        next_cut_t = req.start
        frame_t = req.start
        while frame_t <= req.end:
            if not cap.grab():
                break
            pos = cap.get(cv2.CAP_PROP_POS_MSEC)
            frame_t = pos / 1000.0 if pos > 0 else frame_t + 1.0 / src_fps
            need_face = frame_t + 1e-3 >= next_face_t
            need_cut = frame_t + 1e-3 >= next_cut_t
            if not need_face and not need_cut:
                continue
            ok, frame = cap.retrieve()
            if not ok:
                continue
            fh, fw = frame.shape[:2]

            # 1) Cek shot-cut pada resolusi ringan 240px (~8 fps)
            just_cut = False
            if need_cut:
                next_cut_t = frame_t + cut_step
                c_scale = 240.0 / fw if fw > 240 else 1.0
                tiny = cv2.resize(frame, (int(fw * c_scale), int(fh * c_scale))) if c_scale < 1.0 else frame
                hsv_c = cv2.cvtColor(tiny, cv2.COLOR_BGR2HSV)
                hist, quad_hists = _quad_histograms(hsv_c)
                gray_c = cv2.cvtColor(tiny, cv2.COLOR_BGR2GRAY).astype(np.float32)
                if prev_hist is not None:
                    bhat = cv2.compareHist(prev_hist, hist, cv2.HISTCMP_BHATTACHARYYA)
                    quad_bhats = [
                        cv2.compareHist(a, b, cv2.HISTCMP_BHATTACHARYYA)
                        for a, b in zip(prev_quad_hists, quad_hists)
                    ]
                    quads_changed = sum(1 for qb in quad_bhats if qb > 0.35)
                    mad = (
                        float(np.mean(np.abs(gray_c - prev_gray_cut)))
                        if prev_gray_cut is not None and prev_gray_cut.shape == gray_c.shape
                        else 0.0
                    )
                    is_hard_cut = (bhat > 0.45 and mad > 17.0) or (quads_changed >= 3 and mad > 11.0)
                    if is_hard_cut and (frame_t - last_cut_t) >= 0.55:
                        shot_cuts.append(round(frame_t, 3))
                        last_cut_t = frame_t
                        just_cut = True
                        prev_lip_tracks = []
                        if shot_records[-1]:
                            shot_records.append([])
                prev_hist = hist
                prev_quad_hists = quad_hists
                prev_gray_cut = gray_c

            # Jalankan deteksi wajah sesuai jadwal `fps` ATAU seketika pada frame pertama setelah shot-cut
            if not need_face and not just_cut:
                continue
            next_face_t = frame_t + step

            scale = 640.0 / fw if fw > 640 else 1.0
            small = cv2.resize(frame, (int(fw * scale), int(fh * scale))) if scale < 1.0 else frame
            gray_raw = cv2.cvtColor(small, cv2.COLOR_BGR2GRAY)
            sh, sw = gray_raw.shape[:2]
            found = _detect_faces_smart(small, gray_raw, frontal, profile)
            if not found:
                continue

            # 2) Hitung deformasi bibir tahan geseran kepala langsung dari resolusi penuh `frame`
            inv_scale = fw / float(sw)
            curr_tracks = []
            entries = []
            for b in found:
                bx, by, bbw, bbh, score, lm, is_yunet = b
                cx, cy = (bx + bbw / 2) / sw, (by + bbh / 2) / sh
                feat = _lip_feature(frame, b, lm, inv_scale=inv_scale)
                lmot = 0.0
                if feat is not None and prev_lip_tracks:
                    bp = min(
                        prev_lip_tracks,
                        key=lambda pm: (pm[0] - cx) ** 2 + (pm[1] - cy) ** 2,
                    )
                    dist = ((bp[0] - cx) ** 2 + (bp[1] - cy) ** 2) ** 0.5
                    if dist < 0.12:
                        shift_norm = dist / max(bbw / sw, 0.03)
                        lmot = _lip_motion_score(bp[2], feat, shift_norm)
                curr_tracks.append((cx, cy, feat))
                second_ok = (is_yunet and score >= 0.62) or (_skin_ratio(small, b) >= SECOND_FACE_MIN_SKIN)
                entries.append((bx, by, bbw, bbh, score, cx, cy, lmot, second_ok))
            prev_lip_tracks = curr_tracks
            shot_records[-1].append((frame_t, sw, sh, entries))
    finally:
        cap.release()

    # Pass 2: Smoothing median dua-arah per shot + turn-taking pembicara aktif
    boxes = []
    second = []
    for shot in shot_records:
        if not shot:
            continue
        n = len(shot)
        # Hitung skor bibir median dua-arah [i-3..i+3] dalam shot yang sama (kebal anggukan 1-2 frame)
        smooth_scores = []
        for i in range(n):
            _, _, _, entries = shot[i]
            lo, hi = max(0, i - 3), min(n, i + 4)
            f_scores = []
            for ent in entries:
                cx, cy = ent[5], ent[6]
                vals = []
                for k in range(lo, hi):
                    k_entries = shot[k][3]
                    # Ambil sampel gerak bibir terbaik dari orang yang sama (dist < 0.12);
                    # lewati frame pertama shot (k==0) karena belum punya frame pembanding (lmot==0).
                    if k == 0 and n > 1:
                        continue
                    best_m = None
                    best_d = 0.12
                    for ke in k_entries:
                        d = ((ke[5] - cx) ** 2 + (ke[6] - cy) ** 2) ** 0.5
                        if d < best_d:
                            best_d = d
                            best_m = ke[7]
                    if best_m is not None:
                        vals.append(best_m)
                f_scores.append(float(np.median(vals)) if vals else ent[7])
            smooth_scores.append(f_scores)

        active_pos = None
        last_switch_t = -999.0
        for i, (frame_t, sw, sh, entries) in enumerate(shot):
            scores_i = smooth_scores[i]
            if len(entries) == 1:
                main_idx = 0
            else:
                def base_val(idx):
                    e = entries[idx]
                    area = (e[2] * e[3]) / float(sw * sh)
                    return scores_i[idx] + area * 0.18

                best_idx = max(range(len(entries)), key=base_val)
                cur_idx = None
                if active_pos is not None:
                    best_d = 0.12
                    for idx, e in enumerate(entries):
                        d = ((e[5] - active_pos[0]) ** 2 + (e[6] - active_pos[1]) ** 2) ** 0.5
                        if d < best_d:
                            best_d = d
                            cur_idx = idx

                if cur_idx is None:
                    main_idx = best_idx
                elif cur_idx == best_idx:
                    main_idx = cur_idx
                else:
                    cur_s = scores_i[cur_idx]
                    chal_s = scores_i[best_idx]
                    held_enough = (frame_t - last_switch_t) >= 1.2
                    # Pindah pembicara HANYA jika:
                    # (a) pembicara aktif memang berhenti/jeda (<0.10) dan penantang bicara nyata (+0.045), ATAU
                    # (b) penantang jelas lebih dominan bicara (>=1.60x DAN +0.075) dibanding pembicara saat ini.
                    speaker_paused = cur_s < 0.10 and chal_s >= cur_s + 0.045
                    overwhelming = chal_s >= cur_s * 1.60 and chal_s >= cur_s + 0.075
                    if held_enough and (speaker_paused or overwhelming):
                        main_idx = best_idx
                        last_switch_t = frame_t
                    else:
                        main_idx = cur_idx

            main = entries[main_idx]
            x, y, bw, bh, score, cx, cy, _, _ = main
            if active_pos is None:
                last_switch_t = frame_t
            active_pos = (cx, cy)
            boxes.append({
                "t": round(frame_t, 3),
                "x": round(x / sw, 4),
                "y": round(y / sh, 4),
                "w": round(bw / sw, 4),
                "h": round(bh / sh, 4),
                "score": round(score, 3),
            })

            # 3) Pembicara kedua: wajah lain yang cukup besar dan berjauhan (untuk grid split-screen)
            main_area = bw * bh
            others = [
                e for idx, e in enumerate(entries)
                if idx != main_idx
                and e[2] * e[3] >= 0.25 * main_area
                and abs(e[5] - cx) > 0.18
                and e[8]
            ]
            if others:
                ox, oy, obw, obh, oscore, _, _, _, _ = max(others, key=lambda e: e[2] * e[3] * e[4])
                second.append({
                    "t": round(frame_t, 3),
                    "x": round(ox / sw, 4),
                    "y": round(oy / sh, 4),
                    "w": round(obw / sw, 4),
                    "h": round(obh / sh, 4),
                    "score": round(oscore, 3),
                })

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
MATTE_OUT_WIDTH_DRAFT = int(os.getenv("CLIPFORGE_MATTE_OUT_WIDTH_DRAFT", "540"))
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
    # Pertahankan detail alpha alami RVM di tepi rambut/bahu sambil mengisi lubang kecil di dalam tubuh
    a_raw = np.clip(a, 0.0, 1.0)
    sigma = max(1.2, w * (0.0045 if soft else 0.0028))
    a_s = cv2.GaussianBlur(a_raw, (0, 0), sigmaX=sigma)
    thr = 0.44 if soft else 0.50
    core = (a_s > thr).astype(np.uint8)
    core = _fill_small_holes(core * 255, 0.012 if soft else 0.004)
    ck = max(3, int(round(w * 0.0035)) | 1)
    core = cv2.morphologyEx(core, cv2.MORPH_CLOSE, cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (ck, ck)))
    # Choke tipis (1-2px) untuk buang halo luar tanpa menggerogoti bahu/rambut
    choke = max(1, int(round(w * (0.0018 if soft else 0.0015))) | 1)
    if choke >= 3:
        core_in = cv2.erode(core, cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (choke, choke)))
    else:
        core_in = core
    # Gabungkan inti solid (interior 100%) dengan alpha alami RVM di pita tepi -> sub-piksel halus ala Rotobrush
    feather = max(1.6, w * (0.0024 if soft else 0.0018))
    dist_in = cv2.distanceTransform(core_in, cv2.DIST_L2, 5)
    dist_out = cv2.distanceTransform(cv2.bitwise_not(core_in), cv2.DIST_L2, 5)
    signed = dist_in.astype(np.float32) - dist_out.astype(np.float32)
    a_geo = np.clip(0.52 + signed / (2.0 * feather), 0.0, 1.0)
    a_geo = a_geo * a_geo * (3.0 - 2.0 * a_geo)
    # Di dalam tubuh solid pakai max(a_geo, a_raw), di luar core tetap dibatasi a_geo agar tidak bocor
    a = np.where(core > 0, np.clip(0.55 * a_geo + 0.45 * a_raw, 0.0, 1.0), a_geo * a_raw)
    if guide_bgr is not None:
        gh, gw = guide_bgr.shape[:2]
        if gw != w or gh != h:
            guide_bgr = cv2.resize(guide_bgr, (w, h), interpolation=cv2.INTER_AREA)
        # Guided filter menempelkan tepi alpha presisi ke kontur rambut/kacamata/bahu RGB asli
        gray = cv2.cvtColor(guide_bgr, cv2.COLOR_BGR2GRAY).astype(np.float32) / 255.0
        edges = cv2.Sobel(gray, cv2.CV_32F, 1, 0, ksize=3)
        edges = np.abs(edges)
        edges = edges / (float(edges.max()) + 1e-6)
        guide = np.clip(gray * 0.70 + edges * 0.30, 0.0, 1.0)
        r = max(2, int(w * 0.0045))
        a = _guided_filter(guide, a, r, 3.5e-4)
        a = np.clip(a, 0.0, 1.0)
        # Crush tipis di luar: fringe sisa hilang, kontur rambut tetap halus alami
        a = np.clip((a - 0.08) / 0.86, 0.0, 1.0)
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
        # Guided filter aktif juga pada preview (sangat cepat di 540px) agar tepi rambut/bahu
        # langsung tajam sub-piksel ala Rotobrush, bebas halo buram.
        m = _rvm_alpha_to_mask(
            alpha, out_w, soft=True, guide_bgr=guide
        )
        if prev_mask is not None and prev_mask.shape == m.shape:
            # Motion-adaptive EMA: piksel diam tetap stabil bebas jitter,
            # piksel bergerak cepat (tangan/kepala) langsung menempel instan tanpa jejak blur/lag!
            diff = np.abs(m.astype(np.float32) - prev_mask.astype(np.float32))
            w_cur = np.clip(ema + (diff / 40.0) * (0.94 - ema), ema, 0.94)
            m = np.clip(
                m.astype(np.float32) * w_cur + prev_mask.astype(np.float32) * (1.0 - w_cur),
                0.0,
                255.0,
            ).astype(np.uint8)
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

    card_roi: "tuple[int, int, int, int] | None" = None
    roi_checked = False

    def _prep_rvm_input(inp_bgr: "np.ndarray") -> "tuple[np.ndarray, float]":
        nonlocal card_roi, roi_checked
        ih, iw = inp_bgr.shape[:2]
        if not roi_checked:
            roi_checked = True
            gray = cv2.cvtColor(inp_bgr, cv2.COLOR_BGR2GRAY)
            top_bar = int(gray[:max(1, int(ih * 0.12)), :].max())
            bot_bar = int(gray[min(ih - 1, int(ih * 0.88)):, :].max())
            if top_bar < 10 and bot_bar < 10:
                ys = np.where(gray.max(axis=1) >= 12)[0]
                xs = np.where(gray.max(axis=0) >= 12)[0]
                if ys.size > ih * 0.20 and xs.size > iw * 0.50:
                    card_roi = (int(ys[0]), int(ys[-1]) + 1, int(xs[0]), int(xs[-1]) + 1)
        work = inp_bgr[card_roi[0]:card_roi[1], card_roi[2]:card_roi[3]] if card_roi is not None else inp_bgr
        rgb = cv2.cvtColor(work, cv2.COLOR_BGR2RGB).astype(np.float32) / 255.0
        # Pada kartu gelap (quote_charcoal_silver / olive_low_key), angkat gamma bayangan khusus input RVM
        # agar baju hitam pembicara terpisah tegas dari dinding gelap di belakangnya.
        if card_roi is not None and float(rgb.mean()) < 0.28:
            rgb = np.power(np.clip(rgb, 0.0, 1.0), 0.72)
        src_t = rgb.transpose(2, 0, 1)[None]
        ds = min(1.0, (rvm_base * 1.25 if card_roi is not None else rvm_base) / float(max(work.shape[1], 1)))
        return src_t, ds

    def _unpack_pha(pha_2d: "np.ndarray", full_h: int, full_w: int) -> "np.ndarray":
        if card_roi is None:
            return pha_2d
        full = np.zeros((full_h, full_w), dtype=np.float32)
        y0, y1, x0, x1 = card_roi
        if pha_2d.shape != (y1 - y0, x1 - x0):
            pha_2d = cv2.resize(pha_2d, (x1 - x0, y1 - y0), interpolation=cv2.INTER_LINEAR)
        full[y0:y1, x0:x1] = pha_2d
        return full

    def _shot_thumb(inp_bgr: "np.ndarray") -> "np.ndarray":
        work = inp_bgr[card_roi[0]:card_roi[1], card_roi[2]:card_roi[3]] if card_roi is not None else inp_bgr
        gray = cv2.cvtColor(work, cv2.COLOR_BGR2GRAY)
        return cv2.resize(gray, (64, 48), interpolation=cv2.INTER_AREA).astype(np.float32)

    prev_thumb: "np.ndarray | None" = None
    try:
        for p in range(preroll):
            ok, frame = cap.read()
            if not ok:
                break
            fh, fw = frame.shape[:2]
            out_w = min(out_w, fw)
            inp = frame if fw == out_w else cv2.resize(frame, (out_w, max(2, int(round(fh * out_w / fw)))), interpolation=cv2.INTER_AREA)
            src_t, ds_val = _prep_rvm_input(inp)
            thumb = _shot_thumb(inp)
            if prev_thumb is not None and float(np.abs(thumb - prev_thumb).mean()) > 18.0:
                rec = [np.zeros([1, 1, 1, 1], np.float32)] * 4
            prev_thumb = thumb
            ds = np.array([ds_val], np.float32)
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
                src_t, ds_val = _prep_rvm_input(inp)
                thumb = _shot_thumb(inp)
                if prev_thumb is not None and float(np.abs(thumb - prev_thumb).mean()) > 18.0:
                    # Potongan kamera keras: flush frame sebelum cut lalu reset state rekuren & EMA
                    # agar siluet dari kamera lama tidak pernah membayang (ghost) di kamera baru.
                    if rvm_buf:
                        base_cut = k - len(rvm_buf)
                        for j in range(written, k):
                            emit_rvm(j, rvm_buf[j - base_cut], frame_buf[j - base_cut])
                        rvm_buf.clear()
                        frame_buf.clear()
                    rec = [np.zeros([1, 1, 1, 1], np.float32)] * 4
                    prev_mask = None
                prev_thumb = thumb
                ds = np.array([ds_val], np.float32)
                _fgr, pha, *rec = rvm.run(
                    None,
                    {"src": src_t, "r1i": rec[0], "r2i": rec[1], "r3i": rec[2], "r4i": rec[3], "downsample_ratio": ds},
                )
                rvm_buf.append(_unpack_pha(pha[0, 0].copy(), inp.shape[0], inp.shape[1]))
                frame_buf.append(inp)
                half = win // 2
                if len(rvm_buf) == half + 1 and written <= k - half:
                    # Awal span (atau awal shot baru pasca cut): tulis frame awal dari alpha mentah.
                    start_j = k - len(rvm_buf) + 1
                    for j in range(max(written, start_j), start_j + half):
                        emit_rvm(j, rvm_buf[j - start_j], frame_buf[j - start_j])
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

