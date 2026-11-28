"""Source region detection & temporal tracking for ClipForge Gaming Motion Engine (Phase 2).

Isolated from `/v1/faces` and existing `ClipStyle` pipelines:
- Does NOT hardcode any corner for facecam.
- Estimates facecam bounding box from detected face(s), tracks persistence and stability
  over sampled frames, and computes calibrated confidence + drift flags.
- Estimates gameplay region and HUD occlusion risk without claiming to recover pixels
  occluded behind a baked-in facecam.
"""

from __future__ import annotations

import math
import statistics
from typing import Any, Callable, Dict, List, Optional, Tuple


def _clamp01(v: float) -> float:
    return max(0.0, min(1.0, float(v)))


def _expand_face_to_webcam_box(
    fx: float, fy: float, fw: float, fh: float
) -> Tuple[float, float, float, float]:
    """Expand a tight face box into an estimated webcam overlay box (normalized 0..1)."""
    cx = fx + fw * 0.5
    cy = fy + fh * 0.45
    bw = max(0.14, min(0.55, fw * 2.3))
    bh = max(0.14, min(0.55, fh * 1.9))
    x = _clamp01(cx - bw * 0.5)
    y = _clamp01(cy - bh * 0.5)
    bw = min(bw, 1.0 - x)
    bh = min(bh, 1.0 - y)
    return (x, y, bw, bh)


def _iou(a: Tuple[float, float, float, float], b: Tuple[float, float, float, float]) -> float:
    ax1, ay1, aw, ah = a
    bx1, by1, bw, bh = b
    ax2, ay2 = ax1 + aw, ay1 + ah
    bx2, by2 = bx1 + bw, by1 + bh
    ix1, iy1 = max(ax1, bx1), max(ay1, by1)
    ix2, iy2 = min(ax2, bx2), min(ay2, by2)
    iw, ih = max(0.0, ix2 - ix1), max(0.0, iy2 - iy1)
    inter = iw * ih
    union = aw * ah + bw * bh - inter
    return inter / union if union > 1e-6 else 0.0


def track_facecam_samples(
    samples: List[Dict[str, Any]],
    total_frames: int,
) -> Dict[str, Any]:
    """Cluster and track facecam candidates across sampled frames.

    Each sample dict has normalized `{t, x, y, w, h, score}`.
    Returns `{facecam_region, persistence, stability, movement, drifted, timeline}`.
    """
    if total_frames <= 0 or not samples:
        return {
            "facecam_region": None,
            "persistence": 0.0,
            "stability": 0.0,
            "movement": 0.0,
            "drifted": False,
            "timeline": [],
        }

    candidates = []
    for s in samples:
        box = _expand_face_to_webcam_box(s["x"], s["y"], s["w"], s["h"])
        candidates.append((s["t"], box, float(s.get("score", 0.7))))

    # Greedy spatial clustering to find the most persistent facecam cluster.
    clusters: List[List[Tuple[float, Tuple[float, float, float, float], float]]] = []
    for item in candidates:
        placed = False
        for cl in clusters:
            anchor_box = cl[0][1]
            if _iou(anchor_box, item[1]) >= 0.35:
                cl.append(item)
                placed = True
                break
        if not placed:
            clusters.append([item])

    best = max(clusters, key=len)
    persistence = min(1.0, len(best) / float(total_frames))

    xs = [b[1][0] for b in best]
    ys = [b[1][1] for b in best]
    ws = [b[1][2] for b in best]
    hs = [b[1][3] for b in best]
    scores = [b[2] for b in best]

    med_x = statistics.median(xs)
    med_y = statistics.median(ys)
    med_w = statistics.median(ws)
    med_h = statistics.median(hs)

    if len(best) >= 2:
        cxs = [x + w * 0.5 for x, w in zip(xs, ws)]
        cys = [y + h * 0.5 for y, h in zip(ys, hs)]
        std_pos = math.sqrt(statistics.pvariance(cxs) + statistics.pvariance(cys))
        max_drift = max(
            math.hypot(cx - (med_x + med_w * 0.5), cy - (med_y + med_h * 0.5))
            for cx, cy in zip(cxs, cys)
        )
    else:
        std_pos = 0.0
        max_drift = 0.0

    stability = _clamp01(1.0 - std_pos * 5.0)
    drifted = max_drift > 0.15
    avg_score = sum(scores) / len(scores)

    # Calibrated confidence combines persistence, stability, and detector score.
    confidence = _clamp01(0.45 * persistence + 0.35 * stability + 0.20 * avg_score)
    if drifted:
        confidence = min(confidence, 0.55)

    return {
        "facecam_region": {
            "x": round(med_x, 4),
            "y": round(med_y, 4),
            "width": round(med_w, 4),
            "height": round(med_h, 4),
            "confidence": round(confidence, 4),
            "source": "auto",
        },
        "persistence": round(persistence, 4),
        "stability": round(stability, 4),
        "movement": round(max_drift, 4),
        "drifted": drifted,
        "timeline": [
            {
                "t": round(t, 3),
                "x": round(box[0], 4),
                "y": round(box[1], 4),
                "width": round(box[2], 4),
                "height": round(box[3], 4),
            }
            for (t, box, _) in best
        ],
    }


def estimate_gameplay_region(facecam_region: Optional[Dict[str, Any]]) -> Dict[str, Any]:
    """Estimate gameplay region and HUD occlusion risk from facecam placement."""
    if not facecam_region:
        return {
            "gameplay_region": {
                "x": 0.0,
                "y": 0.0,
                "width": 1.0,
                "height": 1.0,
                "confidence": 0.75,
                "source": "fallback",
            },
            "hud_occlusion_risk": 0.0,
            "warnings": ["Facecam tidak terdeteksi; menggunakan original_fit sebagai fallback aman."],
        }

    fx = float(facecam_region["x"])
    fy = float(facecam_region["y"])
    fw = float(facecam_region["width"])
    fh = float(facecam_region["height"])

    # If the source is already stacked vertically (wide facecam band top or bottom):
    if fw >= 0.70 and fh <= 0.55:
        if fy < 0.20:
            gy = _clamp01(fy + fh)
            gh = _clamp01(1.0 - gy)
            if gh >= 0.35:
                return {
                    "gameplay_region": {
                        "x": 0.0,
                        "y": round(gy, 4),
                        "width": 1.0,
                        "height": round(gh, 4),
                        "confidence": 0.86,
                        "source": "auto",
                    },
                    "hud_occlusion_risk": 0.1,
                    "warnings": [],
                }
        elif fy + fh > 0.80:
            gh = _clamp01(fy)
            if gh >= 0.35:
                return {
                    "gameplay_region": {
                        "x": 0.0,
                        "y": 0.0,
                        "width": 1.0,
                        "height": round(gh, 4),
                        "confidence": 0.86,
                        "source": "auto",
                    },
                    "hud_occlusion_risk": 0.1,
                    "warnings": [],
                }

    # Standard baked-in corner/edge overlay: gameplay spans full source frame.
    # Check typical HUD zones (bottom-left minimap, top-right killfeed, bottom-center bar).
    fc_box = (fx, fy, fw, fh)
    hud_zones = [
        (0.0, 0.70, 0.25, 0.30),   # bottom-left minimap
        (0.75, 0.0, 0.25, 0.20),   # top-right killfeed
        (0.30, 0.82, 0.40, 0.18),  # bottom-center HUD
    ]
    max_hud_iou = max(_iou(fc_box, hz) for hz in hud_zones)
    occlusion_risk = round(_clamp01(max_hud_iou * 2.5), 4)
    warnings = []
    if occlusion_risk >= 0.45:
        warnings.append(
            "Area facecam berpotensi berdekatan/menutupi zona HUD; periksa sebelum crop agresif."
        )

    return {
        "gameplay_region": {
            "x": 0.0,
            "y": 0.0,
            "width": 1.0,
            "height": 1.0,
            "confidence": 0.78,
            "source": "auto",
        },
        "hud_occlusion_risk": occlusion_risk,
        "warnings": warnings,
    }


def analyze_gaming_regions(
    video_path: str,
    start: float = 0.0,
    end: float = 60.0,
    fps: float = 1.5,
    detect_fn: Optional[Callable[[Any], List[Tuple[int, int, int, int, float]]]] = None,
) -> Dict[str, Any]:
    """Analyze a gaming source video for facecam + gameplay regions and confidence."""
    import cv2

    cap = cv2.VideoCapture(video_path)
    if not cap.isOpened():
        raise ValueError(f"Video tidak bisa dibuka: {video_path}")

    if detect_fn is None:
        from main import FACE_MIN_SKIN, _detect_faces, _face_cascades, _skin_ratio

        frontal, profile = _face_cascades()

        def _default_detect(small_bgr):
            gray = cv2.equalizeHist(cv2.cvtColor(small_bgr, cv2.COLOR_BGR2GRAY))
            return [
                b for b in _detect_faces(gray, frontal, profile)
                if _skin_ratio(small_bgr, b) >= FACE_MIN_SKIN
            ]

        detect_fn = _default_detect

    src_fps = cap.get(cv2.CAP_PROP_FPS) or 30.0
    step = 1.0 / max(0.25, min(fps, 5.0))
    samples: List[Dict[str, Any]] = []
    total_frames = 0
    try:
        cap.set(cv2.CAP_PROP_POS_MSEC, max(0.0, start) * 1000.0)
        next_t = start
        frame_t = start
        while frame_t <= end:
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
            total_frames += 1
            fh, fw = frame.shape[:2]
            scale = 480.0 / fw if fw > 480 else 1.0
            small = (
                cv2.resize(frame, (int(fw * scale), int(fh * scale)))
                if scale < 1.0
                else frame
            )
            sh, sw = small.shape[:2]
            found = detect_fn(small)
            if not found:
                continue
            # Pick highest-scoring face in frame.
            bx, by, bw, bh, score = max(found, key=lambda b: (b[2] * b[3]) * b[4])
            samples.append(
                {
                    "t": frame_t,
                    "x": bx / float(sw),
                    "y": by / float(sh),
                    "w": bw / float(sw),
                    "h": bh / float(sh),
                    "score": score,
                }
            )
    finally:
        cap.release()

    fc = track_facecam_samples(samples, total_frames)
    gp = estimate_gameplay_region(fc["facecam_region"])
    return {
        "analysis_version": "gaming-analysis-v1",
        "total_sampled_frames": total_frames,
        "facecam_region": fc["facecam_region"],
        "gameplay_region": gp["gameplay_region"],
        "persistence": fc["persistence"],
        "stability": fc["stability"],
        "movement": fc["movement"],
        "drifted": fc["drifted"],
        "hud_occlusion_risk": gp["hud_occlusion_risk"],
        "warnings": gp["warnings"],
        "timeline": fc["timeline"],
    }
