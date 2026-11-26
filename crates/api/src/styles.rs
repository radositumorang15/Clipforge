use std::path::{Path as FsPath, PathBuf};
use std::sync::Arc;

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use base64::Engine;
use clipforge_media::FfmpegMedia;
use clipforge_motion::director::gemini::adapter::InlineImage;
use clipforge_motion::style::ReferenceStats;
use serde::Deserialize;
use serde_json::json;
use tokio::process::Command;

use crate::AppState;
use crate::ai::{refresh_ai_settings, style_library};

type ApiError = (StatusCode, Json<serde_json::Value>);

const SAMPLE_FRAMES: usize = 16;
const SCENE_THRESHOLD: f32 = 0.3;
const SCAN_LIMIT_S: f32 = 180.0;

fn err(code: StatusCode, msg: impl Into<String>) -> ApiError {
    (code, Json(json!({ "error": msg.into() })))
}

pub async fn list_styles_handler(State(state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    Json(json!({
        "styles": style_library(&state).list(),
        "default_id": clipforge_motion::style::DEFAULT_STYLE_ID,
    }))
}

pub async fn delete_style_handler(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let lib = style_library(&state);
    match lib.get(&id) {
        None => Err(err(StatusCode::NOT_FOUND, "Gaya tidak ditemukan")),
        Some(s) if s.source == "builtin" => {
            Err(err(StatusCode::BAD_REQUEST, "Gaya bawaan tidak bisa dihapus"))
        }
        Some(_) => {
            lib.delete(&id)
                .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
            Ok(Json(json!({ "deleted": id })))
        }
    }
}

#[derive(Deserialize)]
pub struct LearnStyleRequest {
    /// Path video referensi di disk lokal.
    pub path: String,
    #[serde(default)]
    pub name: Option<String>,
    /// ID task opsional dari client untuk tracking progres & pembatalan.
    #[serde(default)]
    pub task_id: Option<String>,
}

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn cancelled_style_err(task_id: &str, msg: &str) -> ApiError {
    (
        StatusCode::CONFLICT,
        Json(json!({
            "error": { "code": "CANCELLED", "message": msg },
            "status": "cancelled",
            "task_id": task_id,
        })),
    )
}

fn set_learn_style_progress(
    state: &AppState,
    task_id: &str,
    stage: &str,
    percent: f64,
    detail: Option<String>,
    queue_pos: Option<usize>,
    wait_reason: Option<&str>,
) {
    let now = chrono::Utc::now().timestamp_millis();
    let label = match stage {
        "probe" => "Membaca metadata video",
        "waiting" => "Menunggu resource tersedia",
        "extract_frames" => "Mengekstrak frame referensi",
        "analyze_style" => "AI menganalisis gaya video",
        "saving" => "Menyimpan gaya ke library",
        "done" => "Selesai",
        "cancelled" => "Dibatalkan",
        "error" => "Gagal",
        _ => "Memproses",
    };
    let phase = match stage {
        "done" => "completed",
        "cancelled" => "cancelled",
        "error" => "failed",
        "waiting" => "waiting_for_resource",
        _ => stage,
    };
    let clamped_pct = if (stage == "cancelled" || stage == "error") && percent < 0.0 {
        state
            .motion_progress
            .lock()
            .ok()
            .and_then(|m| m.get(task_id).and_then(|v| v["percent"].as_f64()))
            .unwrap_or(0.0)
    } else {
        percent
    };
    state.set_motion_progress_entry(
        task_id.to_string(),
        json!({
            "task_id": task_id,
            "stage": stage,
            "phase": phase,
            "label": label,
            "percent": clamped_pct.clamp(0.0, 100.0),
            "detail": detail,
            "queue_position": queue_pos,
            "wait_reason": wait_reason,
            "done": stage == "done" || stage == "error" || stage == "cancelled",
            "cancelled": stage == "cancelled",
            "error": if stage == "error" { detail } else { None },
            "updated_at_ms": now,
        }),
    );
}

pub async fn cancel_learn_style_handler(
    State(state): State<Arc<AppState>>,
    Path(task_id): Path<String>,
) -> Json<serde_json::Value> {
    let cancelled = state.task_registry.cancel(&task_id).is_some();
    if cancelled {
        set_learn_style_progress(
            &state,
            &task_id,
            "cancelled",
            -1.0,
            Some("Pelajari gaya dibatalkan oleh pengguna".into()),
            None,
            None,
        );
    }
    Json(json!({
        "task_id": task_id,
        "found": cancelled,
        "status": "cancelled",
    }))
}

pub async fn learn_style_handler(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<LearnStyleRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let task_id = payload
        .task_id
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let (token, _reg_guard) = state.task_registry.register(task_id.clone(), None);
    set_learn_style_progress(
        &state,
        &task_id,
        "probe",
        5.0,
        Some("Memeriksa file video referensi…".into()),
        None,
        None,
    );

    let res = learn_style_inner(state.clone(), payload, token.clone()).await;
    match &res {
        Ok(_) if token.is_cancelled() => {
            set_learn_style_progress(
                &state,
                &task_id,
                "cancelled",
                -1.0,
                Some("Pelajari gaya dibatalkan oleh pengguna".into()),
                None,
                None,
            );
            return Err(cancelled_style_err(
                &task_id,
                "Pelajari gaya dibatalkan oleh pengguna",
            ));
        }
        Ok(_) => {
            set_learn_style_progress(
                &state,
                &task_id,
                "done",
                100.0,
                Some("Gaya berhasil dipelajari".into()),
                None,
                None,
            );
        }
        Err((status, body)) => {
            let is_cancelled = *status == StatusCode::CONFLICT
                && (body.0.get("status").and_then(|v| v.as_str()) == Some("cancelled")
                    || body.0.get("error").and_then(|e| e.get("code")).and_then(|c| c.as_str())
                        == Some("CANCELLED"));
            if is_cancelled || token.is_cancelled() {
                set_learn_style_progress(
                    &state,
                    &task_id,
                    "cancelled",
                    -1.0,
                    Some("Pelajari gaya dibatalkan oleh pengguna".into()),
                    None,
                    None,
                );
            } else {
                let msg = body.0["error"]
                    .as_str()
                    .or_else(|| body.0["error"]["message"].as_str())
                    .unwrap_or("Gagal mempelajari gaya")
                    .to_string();
                set_learn_style_progress(&state, &task_id, "error", -1.0, Some(msg), None, None);
            }
        }
    }
    res
}

async fn learn_style_inner(
    state: Arc<AppState>,
    payload: LearnStyleRequest,
    token: crate::task_cancel::TaskCancellationToken,
) -> Result<Json<serde_json::Value>, ApiError> {
    let task_id = token.task_id().to_string();
    let path = PathBuf::from(payload.path.trim().trim_matches('"'));
    if !path.is_file() {
        return Err(err(
            StatusCode::BAD_REQUEST,
            format!("File video tidak ditemukan: {}", path.display()),
        ));
    }
    token
        .run_cancellable(refresh_ai_settings(&state))
        .await
        .map_err(|e| cancelled_style_err(&task_id, &e.to_string()))??;

    let duration_s = token
        .run_cancellable(FfmpegMedia::probe_duration(&path))
        .await
        .map_err(|e| cancelled_style_err(&task_id, &e.to_string()))?
        .map_err(|e| err(StatusCode::BAD_REQUEST, format!("Gagal membaca video: {e}")))?
        as f32;
    if duration_s < 1.0 {
        return Err(err(StatusCode::BAD_REQUEST, "Video referensi terlalu pendek"));
    }
    let (width, height) = token
        .run_cancellable(FfmpegMedia::probe_dimensions(&path))
        .await
        .map_err(|e| cancelled_style_err(&task_id, &e.to_string()))?
        .unwrap_or((0, 0));

    set_learn_style_progress(
        &state,
        &task_id,
        "extract_frames",
        15.0,
        Some("Mengekstrak frame contoh dengan FFmpeg…".into()),
        None,
        None,
    );
    let (cut_count, batch_imgs) = token
        .run_cancellable(async {
            tokio::join!(
                count_scene_cuts(&path, duration_s, &state, &task_id),
                extract_sample_frames_batch(&path, duration_s, SAMPLE_FRAMES, &state, &task_id),
            )
        })
        .await
        .map_err(|e| cancelled_style_err(&task_id, &e.to_string()))?;

    let mut frame_times_s = Vec::with_capacity(SAMPLE_FRAMES);
    let mut images = Vec::with_capacity(SAMPLE_FRAMES);
    if batch_imgs.len() >= 3 {
        let count = batch_imgs.len();
        for (i, jpeg) in batch_imgs.into_iter().enumerate() {
            let t = duration_s * (i as f32 + 0.5) / count as f32;
            frame_times_s.push((t * 10.0).round() / 10.0);
            images.push(InlineImage {
                mime_type: "image/jpeg".into(),
                data_b64: base64::engine::general_purpose::STANDARD.encode(jpeg),
            });
        }
    } else {
        for i in 0..SAMPLE_FRAMES {
            token
                .check_cancelled()
                .map_err(|e| cancelled_style_err(&task_id, &e.to_string()))?;
            let t = duration_s * (i as f32 + 0.5) / SAMPLE_FRAMES as f32;
            let frame = token
                .run_cancellable(grab_frame(&path, t))
                .await
                .map_err(|e| cancelled_style_err(&task_id, &e.to_string()))?;
            if let Some(jpeg) = frame {
                frame_times_s.push((t * 10.0).round() / 10.0);
                images.push(InlineImage {
                    mime_type: "image/jpeg".into(),
                    data_b64: base64::engine::general_purpose::STANDARD.encode(jpeg),
                });
            }
        }
    }
    if images.len() < 3 {
        return Err(err(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Gagal mengambil frame dari video referensi",
        ));
    }

    token
        .check_cancelled()
        .map_err(|e| cancelled_style_err(&task_id, &e.to_string()))?;
    set_learn_style_progress(
        &state,
        &task_id,
        "analyze_style",
        60.0,
        Some("AI menganalisis komposisi & ritme gaya…".into()),
        None,
        None,
    );
    let stats = ReferenceStats { duration_s, width, height, cut_count, frame_times_s };
    let name = payload.name.as_deref().map(str::trim).filter(|n| !n.is_empty());
    let style = token
        .run_cancellable(
            state
                .ai
                .director
                .learn_style(&stats, &images, name, Some(path.display().to_string())),
        )
        .await
        .map_err(|e| cancelled_style_err(&task_id, &e.to_string()))?
        .map_err(|e| err(StatusCode::BAD_GATEWAY, format!("Gagal mempelajari gaya: {e}")))?;

    token
        .check_cancelled()
        .map_err(|e| cancelled_style_err(&task_id, &e.to_string()))?;
    set_learn_style_progress(
        &state,
        &task_id,
        "saving",
        92.0,
        Some("Menyimpan gaya ke library…".into()),
        None,
        None,
    );
    let saved = style_library(&state)
        .save(style)
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, format!("Gagal menyimpan gaya: {e}")))?;

    Ok(Json(json!({ "task_id": task_id, "style": saved, "stats": stats })))
}

/// Jumlah pergantian shot (scene change) di `SCAN_LIMIT_S` detik pertama, diskalakan ke durasi penuh.
async fn count_scene_cuts(
    path: &FsPath,
    duration_s: f32,
    state: &AppState,
    task_id: &str,
) -> u32 {
    let on_wait = |q: usize, reason: &str| {
        set_learn_style_progress(
            state,
            task_id,
            "waiting",
            12.0,
            Some(format!("Menunggu slot background ({reason})…")),
            Some(q),
            Some(reason),
        );
    };
    let _permit = clipforge_media::acquire_prioritized_permit_observed(
        clipforge_media::MediaPriority::Background,
        Some(&on_wait),
    )
    .await;
    let scan = duration_s.min(SCAN_LIMIT_S);
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-hide_banner", "-nostats", "-t", &format!("{scan:.2}"), "-i"])
        .arg(path)
        .args([
            "-an",
            "-vf",
            &format!("scale=320:-2,select='gt(scene,{SCENE_THRESHOLD})',showinfo"),
            "-f",
            "null",
            "-",
        ]);
    let Ok((_ok, stderr)) = clipforge_media::run_ffmpeg_tracked(cmd, scan as f64, None).await else {
        return 0;
    };
    let cuts = stderr
        .lines()
        .filter(|l| l.contains("Parsed_showinfo") && l.contains("pts_time:"))
        .count() as f32;
    (cuts * duration_s / scan).round() as u32
}

async fn extract_sample_frames_batch(
    path: &FsPath,
    duration_s: f32,
    count: usize,
    state: &AppState,
    task_id: &str,
) -> Vec<Vec<u8>> {
    let on_wait = |q: usize, reason: &str| {
        set_learn_style_progress(
            state,
            task_id,
            "waiting",
            12.0,
            Some(format!("Menunggu slot background ({reason})…")),
            Some(q),
            Some(reason),
        );
    };
    let _permit = clipforge_media::acquire_prioritized_permit_observed(
        clipforge_media::MediaPriority::Background,
        Some(&on_wait),
    )
    .await;
    let dir = std::env::temp_dir().join(format!("clipforge_style_{}", uuid::Uuid::new_v4()));
    let _dir_guard = TempDirGuard(dir.clone());
    if tokio::fs::create_dir_all(&dir).await.is_err() {
        return Vec::new();
    }
    let pattern = dir.join("frame_%03d.jpg");
    let fps = (count as f32 / duration_s.max(1.0)).max(0.01);
    let mut cmd = Command::new("ffmpeg");
    cmd.args([
        "-nostdin",
        "-hide_banner",
        "-loglevel",
        "error",
        "-y",
        "-i",
    ]);
    cmd.arg(path);
    cmd.args([
        "-an",
        "-vf",
        &format!("fps={fps:.6},scale=540:-2"),
        "-frames:v",
        &count.to_string(),
        "-q:v",
        "4",
    ]);
    cmd.arg(&pattern);
    let cb = |frac: f64| {
        set_learn_style_progress(
            state,
            task_id,
            "extract_frames",
            15.0 + 40.0 * frac.clamp(0.0, 1.0),
            Some(format!("Mengekstrak frame contoh ({:.0}%)…", frac * 100.0)),
            None,
            None,
        );
    };
    let ok = clipforge_media::run_ffmpeg_tracked(cmd, duration_s as f64, Some(&cb))
        .await
        .map(|(s, _)| s)
        .unwrap_or(false);

    let mut out = Vec::new();
    if ok && let Ok(mut rd) = tokio::fs::read_dir(&dir).await {
        let mut names = Vec::new();
        while let Ok(Some(entry)) = rd.next_entry().await {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) == Some("jpg") {
                names.push(p);
            }
        }
        names.sort();
        for p in names.into_iter().take(count) {
            if let Ok(bytes) = tokio::fs::read(&p).await && !bytes.is_empty() {
                out.push(bytes);
            }
        }
    }
    let _ = tokio::fs::remove_dir_all(&dir).await;
    out
}

async fn grab_frame(path: &FsPath, t: f32) -> Option<Vec<u8>> {
    let _permit = clipforge_media::acquire_prioritized_permit(clipforge_media::MediaPriority::Background).await;
    let out = Command::new("ffmpeg")
        .kill_on_drop(true)
        .args(["-hide_banner", "-loglevel", "error", "-ss", &format!("{t:.2}"), "-i"])
        .arg(path)
        .args([
            "-frames:v", "1", "-vf", "scale=540:-2", "-q:v", "4", "-f", "image2pipe", "-vcodec",
            "mjpeg", "pipe:1",
        ])
        .output()
        .await
        .ok()?;
    (out.status.success() && !out.stdout.is_empty()).then_some(out.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task_cancel::TaskRegistry;

    #[tokio::test]
    async fn learn_style_cancellation_stops_ffmpeg_cleans_temp_dir_and_preserves_library() {
        let work = std::env::temp_dir().join(format!("clipforge_style_test_{}", uuid::Uuid::new_v4()));
        tokio::fs::create_dir_all(&work).await.unwrap();
        let src = work.join("sample.mp4");

        // Buat video 4 detik sintetis dengan FFmpeg nyata.
        let mut gen_cmd = Command::new("ffmpeg");
        gen_cmd.args([
            "-nostdin", "-hide_banner", "-loglevel", "error", "-y",
            "-f", "lavfi", "-i", "testsrc2=size=640x360:rate=30:duration=4",
            "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p",
        ])
        .arg(&src);
        let (ok, err_msg) = clipforge_media::run_ffmpeg_tracked(gen_cmd, 4.0, None).await.unwrap();
        assert!(ok, "ffmpeg test source failed: {err_msg}");

        let pool = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy("postgres://postgres:postgres@127.0.0.1:5432/clipforge_unused")
            .unwrap();
        let mut cfg = clipforge_core::AppConfig::default();
        cfg.work_dir = work.clone();
        let state = Arc::new(AppState::new(pool, cfg));
        let initial_styles = style_library(&state).list().len();

        let task_id = format!("style-cancel-{}", uuid::Uuid::new_v4());
        let (token, _guard) = state.task_registry.register(task_id.clone(), None);

        let before_dirs: std::collections::HashSet<String> = std::fs::read_dir(std::env::temp_dir())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| n.starts_with("clipforge_style_"))
            .collect();

        let state_bg = state.clone();
        let src_bg = src.clone();
        let tid_bg = task_id.clone();
        let fut = tokio::spawn(async move {
            token
                .run_cancellable(extract_sample_frames_batch(&src_bg, 4.0, 16, &state_bg, &tid_bg))
                .await
        });

        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
        let _ = cancel_learn_style_handler(State(state.clone()), Path(task_id.clone())).await;
        let res = fut.await.unwrap();
        assert!(matches!(res, Err(clipforge_core::CoreError::Cancelled(_))));

        // Terminal cancelled tercatat di progress & event stale sesudahnya ditolak.
        set_learn_style_progress(&state, &task_id, "done", 100.0, Some("stale".into()), None, None);
        {
            let map = state.motion_progress.lock().unwrap();
            assert_eq!(map[&task_id]["stage"], "cancelled");
        }

        // Tidak ada style parsial tersimpan dan tidak ada direktori temporer `clipforge_style_*` tertinggal.
        assert_eq!(style_library(&state).list().len(), initial_styles);
        let after_dirs: std::collections::HashSet<String> = std::fs::read_dir(std::env::temp_dir())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| n.starts_with("clipforge_style_"))
            .collect();
        let leaked: Vec<_> = after_dirs.difference(&before_dirs).collect();
        assert!(leaked.is_empty(), "Temp dirs leaked after cancel: {leaked:?}");
        let _ = tokio::fs::remove_dir_all(&work).await;
    }

    #[tokio::test]
    async fn learn_style_cancellation_unblocks_immediately_while_waiting_for_permit() {
        let reg = TaskRegistry::new();
        let (tok, _guard) = reg.register("waiting-task", None);
        // Simulasikan task yang menunggu semaphore tidak kunjung bebas.
        let never_ready_lock = Arc::new(tokio::sync::Semaphore::new(0));
        let tok2 = tok.clone();
        let wait_fut = tokio::spawn(async move {
            tok2.run_cancellable(never_ready_lock.acquire_owned()).await
        });
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        assert_eq!(reg.cancel("waiting-task").as_deref(), Some("waiting-task"));
        let res = tokio::time::timeout(std::time::Duration::from_secs(2), wait_fut)
            .await
            .expect("waiting task did not cancel promptly")
            .unwrap();
        assert!(matches!(res, Err(clipforge_core::CoreError::Cancelled(_))));
    }
}
