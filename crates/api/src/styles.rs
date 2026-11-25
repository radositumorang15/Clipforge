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
}

pub async fn learn_style_handler(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<LearnStyleRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let path = PathBuf::from(payload.path.trim().trim_matches('"'));
    if !path.is_file() {
        return Err(err(
            StatusCode::BAD_REQUEST,
            format!("File video tidak ditemukan: {}", path.display()),
        ));
    }
    refresh_ai_settings(&state).await?;

    let duration_s = FfmpegMedia::probe_duration(&path)
        .await
        .map_err(|e| err(StatusCode::BAD_REQUEST, format!("Gagal membaca video: {e}")))?
        as f32;
    if duration_s < 1.0 {
        return Err(err(StatusCode::BAD_REQUEST, "Video referensi terlalu pendek"));
    }
    let (width, height) = FfmpegMedia::probe_dimensions(&path).await.unwrap_or((0, 0));
    let (cut_count, batch_imgs) = tokio::join!(
        count_scene_cuts(&path, duration_s),
        extract_sample_frames_batch(&path, duration_s, SAMPLE_FRAMES),
    );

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
            let t = duration_s * (i as f32 + 0.5) / SAMPLE_FRAMES as f32;
            if let Some(jpeg) = grab_frame(&path, t).await {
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

    let stats = ReferenceStats { duration_s, width, height, cut_count, frame_times_s };
    let name = payload.name.as_deref().map(str::trim).filter(|n| !n.is_empty());
    let style = state
        .ai
        .director
        .learn_style(&stats, &images, name, Some(path.display().to_string()))
        .await
        .map_err(|e| err(StatusCode::BAD_GATEWAY, format!("Gagal mempelajari gaya: {e}")))?;
    let saved = style_library(&state)
        .save(style)
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, format!("Gagal menyimpan gaya: {e}")))?;

    Ok(Json(json!({ "style": saved, "stats": stats })))
}

/// Jumlah pergantian shot (scene change) di `SCAN_LIMIT_S` detik pertama, diskalakan ke durasi penuh.
async fn count_scene_cuts(path: &FsPath, duration_s: f32) -> u32 {
    let scan = duration_s.min(SCAN_LIMIT_S);
    let out = Command::new("ffmpeg")
        .args(["-hide_banner", "-nostats", "-t", &format!("{scan:.2}"), "-i"])
        .arg(path)
        .args([
            "-an",
            "-vf",
            &format!("scale=320:-2,select='gt(scene,{SCENE_THRESHOLD})',showinfo"),
            "-f",
            "null",
            "-",
        ])
        .output()
        .await;
    let Ok(out) = out else { return 0 };
    let cuts = String::from_utf8_lossy(&out.stderr)
        .lines()
        .filter(|l| l.contains("Parsed_showinfo") && l.contains("pts_time:"))
        .count() as f32;
    (cuts * duration_s / scan).round() as u32
}

async fn extract_sample_frames_batch(path: &FsPath, duration_s: f32, count: usize) -> Vec<Vec<u8>> {
    let dir = std::env::temp_dir().join(format!("clipforge_style_{}", uuid::Uuid::new_v4()));
    if tokio::fs::create_dir_all(&dir).await.is_err() {
        return Vec::new();
    }
    let pattern = dir.join("frame_%03d.jpg");
    let fps = (count as f32 / duration_s.max(1.0)).max(0.01);
    let mut cmd = Command::new("ffmpeg");
    cmd.kill_on_drop(true).args([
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
    let ok = cmd
        .output()
        .await
        .map(|o| o.status.success())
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
    let out = Command::new("ffmpeg")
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
