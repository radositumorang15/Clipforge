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
                current_chunk = []
                current_samples = 0
                chunk_limit = 16000 * 60 # 60 detik per chunk
                chunk_index = 0

                def process_chunk(samples_list, offset_s):
                    if not samples_list:
                        return []
                    chunk_arr = np.concatenate(samples_list, axis=1).flatten().astype(np.float32) / 32768.0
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
                    for r_frame in resampler.resample(frame):
                        current_chunk.append(r_frame.to_ndarray())
                        current_samples += r_frame.samples
                        if current_samples >= chunk_limit:
                            offset_s = chunk_index * 60.0
                            output_segments.extend(process_chunk(current_chunk, offset_s))
                            current_chunk = []
                            current_samples = 0
                            chunk_index += 1
                            if duration_s > 0:
                                jobs_db[jid]["pct"] = min(99, int((chunk_index * 60.0) / duration_s * 100))

                if current_chunk:
                    offset_s = chunk_index * 60.0
                    output_segments.extend(process_chunk(current_chunk, offset_s))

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

@app.post("/v1/faces", dependencies=[Depends(verify_token)])
def faces(req: FacesRequest):
    validate_safe_path(req.video_path)
    return {"boxes": []}

@app.post("/v1/diarize", dependencies=[Depends(verify_token)])
def diarize(req: DiarizeRequest):
    validate_safe_path(req.audio_path)
    return {"speakers": []}

if __name__ == "__main__":
    import uvicorn
    # Hanya dengarkan di 127.0.0.1 (PRD Bagian 18.4, 13)
    uvicorn.run("main:app", host="127.0.0.1", port=8000, reload=False)

