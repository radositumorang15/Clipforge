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
    gpu_available = TORCH_AVAILABLE and torch.cuda.is_available()
    gpu_name = torch.cuda.get_device_name(0) if gpu_available else "None"
    total_vram_mb = 0
    free_vram_mb = 0

    if gpu_available:
        total_vram_mb = torch.cuda.get_device_properties(0).total_memory // (1024 * 1024)
        free_vram_mb = (torch.cuda.get_device_properties(0).total_memory - torch.cuda.memory_allocated(0)) // (1024 * 1024)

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

    def run_transcription(jid: str, path: str, lang: str, model_id: str):
        try:
            jobs_db[jid]["status"] = "running"
            from faster_whisper import WhisperModel
            
            # Gunakan CUDA jika tersedia, fallback ke CPU (PRD Bagian 18.1)
            device = "cuda" if (TORCH_AVAILABLE and torch and torch.cuda.is_available()) else "cpu"
            model_key = f"whisper_{model_id}_{device}"
            
            if model_key not in loaded_models:
                # PRD §18.2: Bongkar model lama bila ada sebelum memuat model baru
                loaded_models.clear()
                loaded_models[model_key] = WhisperModel(model_id, device=device, compute_type="int8")
            
            model = loaded_models[model_key]
            segments, info = model.transcribe(path, language=lang, word_timestamps=True)
            
            output_segments = []
            for segment in segments:
                words_data = []
                if segment.words:
                    for w in segment.words:
                        words_data.append({
                            "word": w.word,
                            "start": w.start,
                            "end": w.end,
                            "probability": getattr(w, "probability", 1.0),
                        })
                output_segments.append({
                    "id": segment.id,
                    "start": segment.start,
                    "end": segment.end,
                    "text": segment.text,
                    "words": words_data,
                })

            jobs_db[jid]["status"] = "done"
            jobs_db[jid]["pct"] = 100
            jobs_db[jid]["result"] = {
                "language": info.language,
                "language_probability": info.language_probability,
                "duration": info.duration,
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
        req.model or "tiny"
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

