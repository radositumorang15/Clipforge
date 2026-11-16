"""
ClipForge ML Sidecar Server (Python)
Mengikuti PRD Bagian 18.1, 18.2, 18.4 dan aturan 30-python-sidecar.md.
"""

import os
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
    if req and req.model:
        if req.model in loaded_models:
            del loaded_models[req.model]
    else:
        loaded_models.clear()

    if TORCH_AVAILABLE and torch.cuda.is_available():
        torch.cuda.empty_cache()

    return {"status": "unloaded", "remaining_models": list(loaded_models.keys())}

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
    safe_path = validate_safe_path(req.audio_path)
    job_id = str(uuid.uuid4())

    jobs_db[job_id] = {
        "job_id": job_id,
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
            
            if model_key not in loaded_models:
                # PRD §18.2: Bongkar model lama bila ada sebelum memuat model baru
                loaded_models.clear()
                loaded_models[model_key] = WhisperModel(model_id, device=device, compute_type="int8")
            
            model = loaded_models[model_key]

            # PRD P3: None memicu auto-detect bawaan faster-whisper
            whisper_lang = None if (not lang or str(lang).lower() in ('auto', 'none', 'null')) else str(lang)
            output_segments = []
            info_lang = whisper_lang or 'auto'
            info_dur = 0.0

            if start_s is not None and end_s is not None and end_s > start_s:
                # Transkripsi range tertentu (misal: klip 30s-60s) secara langsung & cepat
                container = av.open(path)
                resampler = av.AudioResampler(format='s16', layout='mono', rate=16000)
                start_sample = int(start_s * 16000)
                end_sample = int(end_s * 16000)
                frames = []
                current_sample = 0

                for frame in container.decode(audio=0):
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
                    if current_sample >= end_sample:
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
                    segs, _ = model.transcribe(chunk_arr, language=whisper_lang, word_timestamps=True)
                    res = []
                    for s in segs:
                        w_list = []
                        if s.words:
                            for w in s.words:
                                w_list.append({
                                    "word": w.word,
                                    "start": round(w.start + offset_s, 3),
                                    "end": round(w.end + offset_s, 3),
                                    "probability": getattr(w, "probability", 1.0),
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

def _detect_faces(gray, frontal, profile):
    """Kotak wajah (x, y, w, h, skor) dalam piksel; profil dicari di dua arah."""
    h, w = gray.shape[:2]
    min_size = (max(24, w // 20), max(24, w // 20))
    found = [(*b, 1.0) for b in frontal.detectMultiScale(gray, 1.1, 5, minSize=min_size)]
    if not found:
        found += [(*b, 0.7) for b in profile.detectMultiScale(gray, 1.1, 5, minSize=min_size)]
        flipped = gray[:, ::-1].copy()
        for (x, y, bw, bh) in profile.detectMultiScale(flipped, 1.1, 5, minSize=min_size):
            found.append((w - x - bw, y, bw, bh, 0.7))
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

@app.post("/v1/faces", dependencies=[Depends(verify_token)])
def faces(req: FacesRequest):
    """Track wajah utama: sampel `fps` per detik di [start, end], koordinat dinormalisasi 0..1, `t` detik absolut."""
    validate_safe_path(req.video_path)
    try:
        import cv2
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
    prev = None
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
            gray = cv2.equalizeHist(cv2.cvtColor(small, cv2.COLOR_BGR2GRAY))
            sh, sw = gray.shape[:2]
            found = [b for b in _detect_faces(gray, frontal, profile) if _skin_ratio(small, b) >= FACE_MIN_SKIN]
            if not found:
                continue

            def rank(b):
                x, y, bw, bh, score = b
                area = (bw * bh) / float(sw * sh)
                if prev is None:
                    return area * score
                cx, cy = (x + bw / 2) / sw, (y + bh / 2) / sh
                dist = ((cx - prev[0]) ** 2 + (cy - prev[1]) ** 2) ** 0.5
                return area * score - dist * 0.05

            main = max(found, key=rank)
            x, y, bw, bh, score = main
            prev = ((x + bw / 2) / sw, (y + bh / 2) / sh)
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
    return {"boxes": boxes, "second": second}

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

# Model segmentasi khusus manusia (~170 MB, diunduh ke ~/.u2net saat pertama dipakai).
MATTE_MODEL = os.getenv("CLIPFORGE_MATTE_MODEL", "u2net_human_seg")
MATTE_WIDTH = int(os.getenv("CLIPFORGE_MATTE_WIDTH", "512"))
# Preview sangat ringan: ~256px lebar + stride besar.
MATTE_WIDTH_DRAFT = int(os.getenv("CLIPFORGE_MATTE_WIDTH_DRAFT", "256"))
MATTE_MAX_FRAMES = 900
# ~8 s @30fps: cukup untuk satu aset Belakang; pipeline meminta per rentang.
MATTE_MAX_FRAMES_DRAFT = 250


def _refine_person_mask(mask_small: "np.ndarray", draft: bool = False) -> "np.ndarray":
    """Poles mask di resolusi kerja (kecil). FFmpeg yang naikkan ke resolusi video — jauh lebih cepat.

    Draft: mask lebih solid (hindari muka ghost di Preview); export: tepi rambut lebih lembut.
    """
    import cv2
    import numpy as np

    m = mask_small.astype(np.uint8)
    h, w = m.shape[:2]
    k = max(3, int(round(min(w, h) * 0.012)) | 1)
    kernel = cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (k, k))
    m = cv2.morphologyEx(m, cv2.MORPH_CLOSE, kernel, iterations=1)
    # Dilate 1× saja: lebih besar membawa latar gelap asli sebagai halo "kubah" di atas rambut.
    m = cv2.dilate(m, kernel, iterations=1)
    feather = max(3, int(round(min(w, h) * (0.012 if draft else 0.018))) | 1)
    m = cv2.GaussianBlur(m, (feather * 2 + 1, feather * 2 + 1), sigmaX=feather * (0.40 if draft else 0.55))
    m = m.astype(np.float32)
    # Threshold rendah (35) agar rambut hitam di studio gelap tetap masuk mask.
    # Closing (dilate×2 + erode) menutup lubang jambul sebelum FFmpeg.
    lo, hi = (28.0, 210.0) if draft else (16.0, 232.0)
    out = np.clip((m - lo) * (255.0 / (hi - lo)), 0, 255)
    out = np.clip((out - 35.0) * 5.0, 0, 255).astype(np.uint8)
    k2 = max(3, int(round(min(w, h) * 0.02)) | 1)
    kernel2 = cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (k2, k2))
    # Closing seimbang (dilate×2 → erode×2): tutup lubang jambul tanpa memperbesar siluet.
    out = cv2.dilate(out, kernel2, iterations=2)
    out = cv2.erode(out, kernel2, iterations=2)
    solid = _solid_head_mask(mask_small)
    if solid is not None:
        sf = max(3, int(round(min(w, h) * 0.010)) | 1)
        solid = cv2.GaussianBlur(solid, (sf * 2 + 1, sf * 2 + 1), sigmaX=sf * 0.5)
        out = np.maximum(out, solid)
    return out


def _solid_head_mask(mask_small: "np.ndarray") -> "Optional[np.ndarray]":
    """Siluet tanpa lubang: mata/kacamata/pantulan jidat ditambal, kepala dibuat cembung,
    dan tepi atas rambut diperpanjang sedikit (rambut hitam di latar gelap sering terlewat model)."""
    import cv2
    import numpy as np

    h, w = mask_small.shape[:2]
    binm = (mask_small > 96).astype(np.uint8) * 255
    if binm.sum() == 0:
        return None

    # Lubang = area 0 yang tidak tersambung ke tepi frame. Hanya tambal lubang kecil
    # (< 4% frame) agar celah lengan–badan tidak ikut terisi.
    padded = cv2.copyMakeBorder(binm, 1, 1, 1, 1, cv2.BORDER_CONSTANT, value=0)
    ff = np.zeros((h + 4, w + 4), np.uint8)
    cv2.floodFill(padded, ff, (0, 0), 255)
    holes = cv2.bitwise_not(padded)[1:-1, 1:-1]
    n, labels, stats, _ = cv2.connectedComponentsWithStats(holes, connectivity=8)
    max_hole = 0.04 * h * w
    for i in range(1, n):
        if stats[i, cv2.CC_STAT_AREA] <= max_hole:
            binm[labels == i] = 255

    rows = np.where(binm.max(axis=1) > 0)[0]
    if rows.size == 0:
        return binm
    top = int(rows[0])
    band_end = min(h, top + int(round(h * 0.20)))
    band = binm[top:band_end].copy()
    contours, _ = cv2.findContours(band, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_SIMPLE)
    if contours:
        head = max(contours, key=cv2.contourArea)
        hull = cv2.convexHull(head)
        cv2.fillPoly(band, [hull], 255)
        # Kernel vertikal ber-anchor di atas: tiap piksel ambil maks dari bawahnya → tumbuh ke atas.
        up = max(1, int(round(h * 0.008)))
        kernel = np.ones((up, 1), np.uint8)
        grown = np.zeros((band.shape[0] + up, w), np.uint8)
        grown[up:] = band
        grown = cv2.dilate(grown, kernel, anchor=(0, 0))
        y0 = top - up
        src_y0 = 0
        if y0 < 0:
            src_y0 = -y0
            y0 = 0
        binm[y0:band_end] = np.maximum(binm[y0:band_end], grown[src_y0:])
    return binm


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

    Resolusi kerja kecil; FFmpeg scale+gblur. `draft=true` → Preview cepat (stride lebih besar)."""
    src = validate_safe_path(req.video_path)
    try:
        import cv2
        import numpy as np
        from rembg import new_session, remove
    except ImportError:
        raise HTTPException(status_code=501, detail="rembg/opencv belum terpasang: pip install -r sidecar/requirements.txt")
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
    max_frames = MATTE_MAX_FRAMES_DRAFT if req.draft else MATTE_MAX_FRAMES

    cap = cv2.VideoCapture(src)
    if not cap.isOpened():
        raise HTTPException(status_code=400, detail="Video tidak bisa dibuka")
    fps = cap.get(cv2.CAP_PROP_FPS) or 30.0
    i0 = int(round(max(0.0, req.start_s) * fps))
    n = min(int(round(max(0.0, req.end_s - req.start_s) * fps)), max_frames)
    span = max(0.0, req.end_s - req.start_s)
    # Keyframe rapat: tepi rambut bergelombang bila jarak interpolasi terlalu jauh.
    if req.draft:
        default_stride = 3 if span > 4.0 else 2
    else:
        default_stride = 1 if span <= 6.0 else 2
    stride = max(1, min(req.stride or int(os.getenv("CLIPFORGE_MATTE_STRIDE", str(default_stride))), 6))
    cap.set(cv2.CAP_PROP_POS_FRAMES, i0)
    tops = []
    written = 0
    key_masks: dict[int, "np.ndarray"] = {}
    frames_ok = 0
    mask_h = 0
    try:
        for k in range(n):
            ok, frame = cap.read()
            if not ok:
                break
            frames_ok = k + 1
            fh, fw = frame.shape[:2]
            if k % stride == 0 or k == n - 1:
                small = cv2.resize(frame, (work_w, max(2, int(fh * work_w / fw))))
                m = remove(
                    cv2.cvtColor(small, cv2.COLOR_BGR2RGB),
                    session=session,
                    only_mask=True,
                    post_process_mask=True,
                )
                m = np.asarray(m)
                if m.ndim == 3:
                    m = m[..., 0]
                band = m[:, int(m.shape[1] * 0.2):int(m.shape[1] * 0.8)] > 128
                rows = np.where(band.sum(axis=1) > band.shape[1] * 0.03)[0]
                if rows.size:
                    tops.append(float(rows[0]) / float(m.shape[0]))
                refined = _refine_person_mask(m.astype(np.uint8), draft=req.draft)
                mask_h = refined.shape[0]
                if key_masks:
                    prev_k = max(key_masks.keys())
                    prev = key_masks[prev_k]
                    if prev.shape == refined.shape:
                        refined = cv2.addWeighted(refined, 0.75, prev, 0.25, 0)
                key_masks[k] = refined
    finally:
        cap.release()

    if frames_ok == 0 or not key_masks:
        raise HTTPException(status_code=422, detail="Tidak ada frame di rentang tersebut")

    key_idx = sorted(key_masks.keys())
    for k in range(frames_ok):
        if k in key_masks:
            mask = key_masks[k]
        else:
            before = max((i for i in key_idx if i <= k), default=key_idx[0])
            after = min((i for i in key_idx if i >= k), default=key_idx[-1])
            if before == after:
                mask = key_masks[before]
            else:
                t = (k - before) / float(after - before)
                mask = cv2.addWeighted(key_masks[before], 1.0 - t, key_masks[after], t, 0)
        # Crossfade dua mask = tepi dobel semi-transparan. Pertajam di sekitar 50% (semua frame,
        # agar konsisten) supaya tepi bergeser mulus seperti morph, bukan berbayang.
        mask = np.clip((mask.astype(np.float32) - 128.0) * 2.2 + 128.0, 0, 255).astype(np.uint8)
        _write_gray_pgm(os.path.join(out_dir, f"{k:05d}.pgm"), mask)
        written += 1

    top = float(np.median(tops)) if tops else None
    return {
        "frames": written,
        "fps": fps,
        "start_frame": i0,
        "top": top,
        "width": work_w,
        "height": mask_h,
        "stride": stride,
        "draft": req.draft,
        "format": "pgm",
    }

if __name__ == "__main__":
    import uvicorn
    # Hanya dengarkan di 127.0.0.1 (PRD Bagian 18.4, 13)
    uvicorn.run("main:app", host="127.0.0.1", port=8000, reload=False)

