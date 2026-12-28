//! Isolated REST endpoints for the ClipForge Gaming Motion Engine (Phase 6–7).
//!
//! Stores versioned `GamingCompositionPlan` inside `clips.edit_spec["gaming_composition"]`
//! using existing `edit_rev` optimistic concurrency — zero DB migration or breaking
//! change to existing `edit_spec` / `motion_spec` projects.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::Json;
use serde::Deserialize;
use serde_json::json;
use sqlx::Row;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use clipforge_core::feature_flags;
use clipforge_media::gaming_composition_render::{
    composition_cache_key, render_gaming_composition_to_file, CompositionRenderQuality,
};
use clipforge_media::FfmpegMedia;
use clipforge_motion::gaming_composition::{
    CompositionLayout, DetectedRegion, GamingCompositionPlan, RegionSource, SourceAnalysis,
};
use clipforge_motion::gaming_composition_planner::{
    gaming_motion_template, plan_gaming_composition, plan_gaming_motion_with_template_signals,
    GamingEventSignal,
};
use clipforge_motion::gaming_motion_template::motion_template_library;

use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct PutGamingCompositionBody {
    pub plan: serde_json::Value,
    #[serde(default)]
    pub expected_edit_rev: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct PlanGamingCompositionBody {
    #[serde(default = "default_template_id")]
    pub template_id: String,
    #[serde(default)]
    pub motion_template_id: Option<String>,
    #[serde(default)]
    pub layout_override: Option<CompositionLayout>,
    #[serde(default)]
    pub source_analysis: Option<SourceAnalysis>,
    #[serde(default)]
    pub hud_occlusion_risk: Option<f32>,
    #[serde(default)]
    pub signals: Vec<GamingEventSignal>,
}

#[derive(Debug, Deserialize)]
pub struct PreviewGamingCompositionBody {
    #[serde(default)]
    pub high_quality: bool,
    #[serde(default)]
    pub force: bool,
}

fn default_template_id() -> String {
    "gaming_dynamic_pro".to_string()
}

/// Bangun `SourceAnalysis` langsung dari sudut kamera Live/Bake user (`edit_spec.reframe` +
/// `edit_spec.gaming_layout`) agar Gaming Motion Engine menganimasikan framing yang sudah
/// diatur user, bukan menebak ulang dari awal.
fn source_analysis_from_live_edit_spec(
    source_id: &str,
    edit_spec: &serde_json::Value,
) -> Option<SourceAnalysis> {
    let reframe = edit_spec.get("reframe")?.as_array()?;
    let split_seg = reframe
        .iter()
        .find(|seg| {
            seg.get("layout").and_then(|v| v.as_str()) == Some("split")
                && !seg
                    .get("id")
                    .and_then(|v| v.as_str())
                    .is_some_and(|id| id.starts_with("gme_"))
        })
        .or_else(|| {
            reframe
                .iter()
                .find(|seg| seg.get("layout").and_then(|v| v.as_str()) == Some("split"))
        })
        .or_else(|| reframe.first())?;

    let is_split = split_seg.get("layout").and_then(|v| v.as_str()) == Some("split");
    if !is_split {
        return None;
    }

    let num = |k: &str, d: f32| {
        split_seg
            .get(k)
            .and_then(|v| v.as_f64())
            .filter(|v| v.is_finite())
            .map(|v| v as f32)
            .unwrap_or(d)
    };
    let face_frac = edit_spec
        .get("gaming_layout")
        .and_then(|g| g.get("face_frac"))
        .and_then(|v| v.as_f64())
        .map(|v| (v as f32).clamp(0.22, 0.55))
        .unwrap_or(0.38);

    // Hitung crop ternormalisasi yang sama dengan `transform.rs::view_panel` (asumsi 16:9).
    let src_aspect = 16.0_f32 / 9.0;
    let panel_aspect_face = (9.0_f32 / 16.0) / face_frac;
    let fw_norm = (panel_aspect_face / src_aspect).min(1.0);
    let fh_norm = (src_aspect / panel_aspect_face).min(1.0);

    let fc_zoom = num("zoom", 1.5).clamp(1.0, 4.0);
    let fc_w = (fw_norm / fc_zoom).clamp(0.10, 0.95);
    let fc_h = (fh_norm / fc_zoom).clamp(0.10, 0.95);
    let fc_cx = num("x", 0.5).clamp(0.0, 1.0);
    let fc_cy = num("y", 0.35).clamp(0.0, 1.0);
    let fc_x = (fc_cx - fc_w * 0.5).clamp(0.0, 1.0 - fc_w);
    let fc_y = (fc_cy - fc_h * 0.5).clamp(0.0, 1.0 - fc_h);

    let gp_zoom = num("zoom2", 1.0).clamp(1.0, 4.0);
    let gp_w = (1.0 / gp_zoom).clamp(0.20, 1.0);
    let gp_h = (1.0 / gp_zoom).clamp(0.20, 1.0);
    let gp_cx = num("x2", 0.5).clamp(0.0, 1.0);
    let gp_cy = num("y2", 0.5).clamp(0.0, 1.0);
    let gp_x = (gp_cx - gp_w * 0.5).clamp(0.0, 1.0 - gp_w);
    let gp_y = (gp_cy - gp_h * 0.5).clamp(0.0, 1.0 - gp_h);

    Some(SourceAnalysis {
        source_id: source_id.to_string(),
        facecam_region: Some(DetectedRegion {
            x: fc_x,
            y: fc_y,
            width: fc_w,
            height: fc_h,
            confidence: 1.0,
            source: RegionSource::Manual,
        }),
        gameplay_region: Some(DetectedRegion {
            x: gp_x,
            y: gp_y,
            width: gp_w,
            height: gp_h,
            confidence: 1.0,
            source: RegionSource::Manual,
        }),
        analysis_version: "live-reframe-v1".to_string(),
    })
}

fn ensure_flag_enabled() -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    if !feature_flags().gaming_motion_engine {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({
                "error": "Gaming Motion Engine disabled (set CLIPFORGE_FLAG_GAMING_MOTION_ENGINE=true)"
            })),
        ));
    }
    Ok(())
}

/// Sinkronkan `GamingCompositionPlan` ke `edit_spec.reframe` (`ClipAngle` / `ManualAngle`),
/// `edit_spec.crop_mode`, dan `edit_spec.gaming_layout` agar Live, Bake preview, dan Export
/// memakai komposisi yang sama.
fn sync_plan_to_edit_spec(
    edit_spec: &mut serde_json::Value,
    plan: &GamingCompositionPlan,
    clip_start_ms: i64,
    clip_end_ms: i64,
) {
    let Some(obj) = edit_spec.as_object_mut() else {
        return;
    };
    obj.insert("crop_mode".to_string(), json!("gaming"));

    let fc = plan.source_analysis.facecam_region.as_ref();
    let fc_cx = fc.map(|r| (r.x + r.width * 0.5).clamp(0.0, 1.0)).unwrap_or(0.5);
    let fc_cy = fc.map(|r| (r.y + r.height * 0.5).clamp(0.0, 1.0)).unwrap_or(0.35);
    let fc_zoom = fc
        .map(|r| (0.55 / r.width.max(0.15)).clamp(1.0, 2.5))
        .unwrap_or(1.4);

    let gp = plan.source_analysis.gameplay_region.as_ref();
    let gp_cx = gp.map(|r| (r.x + r.width * 0.5).clamp(0.0, 1.0)).unwrap_or(0.5);
    let gp_cy = gp.map(|r| (r.y + r.height * 0.5).clamp(0.0, 1.0)).unwrap_or(0.5);

    let mut angles = Vec::new();
    for seg in plan.segments.iter().filter(|s| s.enabled) {
        let abs_start = clip_start_ms + seg.start_ms as i64;
        let abs_end = (clip_start_ms + seg.end_ms as i64).min(clip_end_ms);
        if abs_end <= abs_start {
            continue;
        }
        let angle = match seg.layout {
            CompositionLayout::ClassicGrid
            | CompositionLayout::AsymmetricSplit
            | CompositionLayout::TripleZone
            | CompositionLayout::FacecamPip => json!({
                "id": format!("gme_{}", seg.id),
                "start_ms": abs_start,
                "end_ms": abs_end,
                "x": fc_cx,
                "y": fc_cy,
                "zoom": fc_zoom,
                "layout": "split",
                "x2": gp_cx,
                "y2": gp_cy,
                "zoom2": 1.0,
            }),
            CompositionLayout::FacecamFocus => json!({
                "id": format!("gme_{}", seg.id),
                "start_ms": abs_start,
                "end_ms": abs_end,
                "x": fc_cx,
                "y": fc_cy,
                "zoom": fc_zoom,
                "layout": "single",
            }),
            CompositionLayout::GameplayFocus
            | CompositionLayout::ClutchFocus
            | CompositionLayout::OriginalFit => json!({
                "id": format!("gme_{}", seg.id),
                "start_ms": abs_start,
                "end_ms": abs_end,
                "x": gp_cx,
                "y": gp_cy,
                "zoom": if seg.layout == CompositionLayout::ClutchFocus { 1.15 } else { 1.0 },
                "layout": "single",
            }),
        };
        angles.push(angle);
    }
    if !angles.is_empty() {
        obj.insert("reframe".to_string(), serde_json::Value::Array(angles));
    }
}

fn invalidate_clip_bake_preview(state: &AppState, clip_id: &str) {
    let previews = state.config.work_dir.join("previews");
    let _ = std::fs::remove_file(previews.join(format!("{clip_id}_preview.mp4")));
    let _ = std::fs::remove_file(previews.join(format!("{clip_id}_preview.key")));
    let _ = std::fs::remove_file(previews.join(format!("{clip_id}_preview_base.mp4")));
    let _ = std::fs::remove_file(previews.join(format!("{clip_id}_preview_base.key")));
}

async fn probe_video_dimensions(path: &std::path::Path) -> (u32, u32) {
    let out = tokio::process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height",
            "-of",
            "csv=p=0:s=x",
        ])
        .arg(path)
        .output()
        .await;
    if let Ok(o) = out {
        if o.status.success() {
            let txt = String::from_utf8_lossy(&o.stdout);
            if let Some((w, h)) = txt.trim().split_once('x') {
                if let (Ok(wi), Ok(hi)) = (w.parse::<u32>(), h.parse::<u32>()) {
                    if wi >= 16 && hi >= 16 {
                        return (wi, hi);
                    }
                }
            }
        }
    }
    (1280, 720)
}

async fn detect_regions_via_sidecar(
    state: &AppState,
    source_id: &str,
    video_path: &std::path::Path,
    start_s: f64,
    end_s: f64,
) -> (SourceAnalysis, f32) {
    let url = format!("{}/v1/gaming/regions", state.config.sidecar_url.trim_end_matches('/'));
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .ok();
    let mut analysis = SourceAnalysis {
        source_id: source_id.to_string(),
        ..Default::default()
    };
    let mut hud_risk = 0.0_f32;

    // Mode kedua: /v1/gaming/regions tidak diekspos wrapper Colab dan
    // berbasis path lokal, jadi pakai fallback aman di bawah.
    if state.config.remote_worker {
        tracing::warn!("Deteksi region gaming dilewati di mode worker Colab; memakai fallback");
    } else if let Some(cli) = client {
        let mut req = cli.post(&url).json(&json!({
            "video_path": video_path.to_string_lossy(),
            "start": start_s,
            "end": end_s.min(start_s + 20.0),
            "fps": 1.0,
        }));
        if !state.config.sidecar_token.is_empty() {
            req = req.header("x-sidecar-token", &state.config.sidecar_token);
        }
        if let Ok(resp) = req.send().await {
            if resp.status().is_success() {
                if let Ok(val) = resp.json::<serde_json::Value>().await {
                    if let Some(fc) = val.get("facecam_region").filter(|v| !v.is_null()) {
                        if let Ok(parsed) = serde_json::from_value::<DetectedRegion>(fc.clone()) {
                            analysis.facecam_region = Some(parsed);
                        }
                    }
                    if let Some(gp) = val.get("gameplay_region").filter(|v| !v.is_null()) {
                        if let Ok(parsed) = serde_json::from_value::<DetectedRegion>(gp.clone()) {
                            analysis.gameplay_region = Some(parsed);
                        }
                    }
                    hud_risk = val
                        .get("hud_occlusion_risk")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0) as f32;
                    return (analysis, hud_risk);
                }
            }
        }
    }

    // Safe fallback if sidecar is unavailable.
    analysis.gameplay_region = Some(DetectedRegion {
        x: 0.0,
        y: 0.0,
        width: 1.0,
        height: 1.0,
        confidence: 0.75,
        source: RegionSource::Fallback,
    });
    (analysis, hud_risk)
}

pub async fn get_gaming_composition_handler(
    State(state): State<Arc<AppState>>,
    Path(clip_id): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let row = sqlx::query(
        r#"SELECT edit_rev, edit_spec FROM clips WHERE id = $1::uuid"#,
    )
    .bind(&clip_id)
    .fetch_optional(&state.pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?;

    let Some(row) = row else {
        return Err((StatusCode::NOT_FOUND, Json(json!({ "error": "Clip not found" }))));
    };

    let edit_rev: i64 = row.try_get("edit_rev").unwrap_or(0);
    let edit_spec: Option<serde_json::Value> = row.try_get("edit_spec").ok().flatten();
    let plan = edit_spec
        .as_ref()
        .and_then(|s| s.get("gaming_composition"))
        .cloned();
    let active = edit_spec
        .as_ref()
        .and_then(|s| s.get("gaming_composition_active"))
        .and_then(|v| v.as_bool())
        .unwrap_or(true);

    Ok(Json(json!({
        "clip_id": clip_id,
        "edit_rev": edit_rev,
        "enabled": feature_flags().gaming_motion_engine,
        "active": active,
        "plan": plan,
    })))
}

pub async fn put_gaming_composition_handler(
    State(state): State<Arc<AppState>>,
    Path(clip_id): Path<String>,
    Json(body): Json<PutGamingCompositionBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    ensure_flag_enabled()?;

    let plan = GamingCompositionPlan::parse_and_migrate(&body.plan)
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))))?;
    if let Err(errs) = plan.validate() {
        let msg = errs
            .into_iter()
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
            .join("; ");
        return Err((StatusCode::BAD_REQUEST, Json(json!({ "error": msg }))));
    }

    let plan_val = serde_json::to_value(&plan)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?;

    let row = sqlx::query(
        r#"SELECT start_s::float8 AS start_s, end_s::float8 AS end_s, edit_rev, edit_spec FROM clips WHERE id = $1::uuid"#,
    )
    .bind(&clip_id)
    .fetch_optional(&state.pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?;

    let Some(row) = row else {
        return Err((StatusCode::NOT_FOUND, Json(json!({ "error": "Clip not found" }))));
    };
    let start_s: f64 = row.try_get("start_s").unwrap_or(0.0);
    let end_s: f64 = row.try_get("end_s").unwrap_or(start_s + 30.0);
    let current_rev: i64 = row.try_get("edit_rev").unwrap_or(0);
    if let Some(exp) = body.expected_edit_rev {
        if exp != current_rev {
            return Err((
                StatusCode::CONFLICT,
                Json(json!({ "error": "edit_rev conflict", "edit_rev": current_rev })),
            ));
        }
    }

    let mut edit_spec = row
        .try_get::<Option<serde_json::Value>, _>("edit_spec")
        .ok()
        .flatten()
        .filter(|v| v.is_object())
        .unwrap_or_else(|| json!({}));
    if let Some(obj) = edit_spec.as_object_mut() {
        obj.insert("gaming_composition".to_string(), plan_val.clone());
        obj.insert("gaming_composition_active".to_string(), json!(true));
    }
    sync_plan_to_edit_spec(
        &mut edit_spec,
        &plan,
        (start_s * 1000.0).round() as i64,
        (end_s * 1000.0).round() as i64,
    );

    let new_rev = current_rev + 1;
    sqlx::query(
        r#"UPDATE clips SET edit_spec = $2, edit_rev = $3 WHERE id = $1::uuid"#,
    )
    .bind(&clip_id)
    .bind(&edit_spec)
    .bind(new_rev)
    .execute(&state.pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?;

    invalidate_clip_bake_preview(&state, &clip_id);

    Ok(Json(json!({
        "clip_id": clip_id,
        "edit_rev": new_rev,
        "plan": plan_val,
    })))
}

pub async fn plan_gaming_composition_handler(
    State(state): State<Arc<AppState>>,
    Path(clip_id): Path<String>,
    Json(body): Json<PlanGamingCompositionBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    ensure_flag_enabled()?;

    let row = sqlx::query(
        r#"SELECT c.source_id::text AS source_id, c.start_s::float8 AS start_s, c.end_s::float8 AS end_s,
                  c.edit_rev, c.edit_spec, c.score::float8 AS score, s.path AS src_path, s.proxy_video_path
           FROM clips c
           JOIN sources s ON s.id = c.source_id
           WHERE c.id = $1::uuid"#,
    )
    .bind(&clip_id)
    .fetch_optional(&state.pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?;

    let Some(row) = row else {
        return Err((StatusCode::NOT_FOUND, Json(json!({ "error": "Clip not found" }))));
    };

    let source_id: String = row.try_get("source_id").unwrap_or_default();
    let start_s: f64 = row.try_get("start_s").unwrap_or(0.0);
    let end_s: f64 = row.try_get("end_s").unwrap_or(start_s + 30.0);
    let dur_ms = ((end_s - start_s).max(1.0) * 1000.0).round() as u32;
    let current_rev: i64 = row.try_get("edit_rev").unwrap_or(0);
    let clip_score: f32 = row.try_get::<f64, _>("score").unwrap_or(0.7) as f32;
    let src_path: String = row.try_get("src_path").unwrap_or_default();
    let proxy_path: Option<String> = row.try_get("proxy_video_path").ok().flatten();

    let mut edit_spec = row
        .try_get::<Option<serde_json::Value>, _>("edit_spec")
        .ok()
        .flatten()
        .filter(|v| v.is_object())
        .unwrap_or_else(|| json!({}));

    let existing_plan = edit_spec
        .get("gaming_composition")
        .and_then(|v| GamingCompositionPlan::parse_and_migrate(v).ok());

    let (analysis, detected_hud_risk) = if let Some(sa) = body.source_analysis {
        (sa, body.hud_occlusion_risk.unwrap_or(0.0))
    } else if let Some(live_sa) = source_analysis_from_live_edit_spec(&source_id, &edit_spec) {
        (live_sa, body.hud_occlusion_risk.unwrap_or(0.0))
    } else if let Some(prev) = existing_plan
        .as_ref()
        .filter(|p| p.source_analysis.facecam_region.as_ref().is_some_and(|r| r.source == RegionSource::Manual))
    {
        (prev.source_analysis.clone(), body.hud_occlusion_risk.unwrap_or(0.0))
    } else {
        let video_path = proxy_path
            .as_deref()
            .filter(|p| !p.is_empty() && std::path::Path::new(p).exists())
            .unwrap_or(src_path.as_str());
        if !video_path.is_empty() && std::path::Path::new(video_path).exists() {
            detect_regions_via_sidecar(&state, &source_id, std::path::Path::new(video_path), start_s, end_s).await
        } else {
            (
                SourceAnalysis {
                    source_id,
                    ..Default::default()
                },
                0.0,
            )
        }
    };

    let signals = if body.signals.is_empty() && dur_ms >= 8000 {
        let video_path = proxy_path
            .as_deref()
            .filter(|p| !p.is_empty() && std::path::Path::new(p).exists())
            .unwrap_or(src_path.as_str());
        let audio_signals = if !video_path.is_empty() && std::path::Path::new(video_path).exists() {
            extract_audio_peak_signals(
                &state.config.work_dir,
                &clip_id,
                std::path::Path::new(video_path),
                start_s,
                end_s,
                clip_score,
            )
            .await
        } else {
            Vec::new()
        };
        if !audio_signals.is_empty() {
            audio_signals
        } else {
            let mid = dur_ms / 2;
            vec![GamingEventSignal {
                start_ms: mid.saturating_sub(2000),
                end_ms: (mid + 2500).min(dur_ms),
                audio_energy: clip_score.clamp(0.5, 0.95),
                visual_activity: clip_score.clamp(0.55, 0.90),
                director_highlight_score: clip_score.clamp(0.5, 0.95),
                ..Default::default()
            }]
        }
    } else {
        body.signals
    };

    let motion_id = body
        .motion_template_id
        .as_deref()
        .unwrap_or(&body.template_id);
    let is_motion_lib_tpl = motion_template_library().iter().any(|t| t.id == motion_id);

    let plan = if is_motion_lib_tpl || body.motion_template_id.is_some() {
        plan_gaming_motion_with_template_signals(
            dur_ms,
            motion_id,
            body.layout_override,
            &analysis,
            body.hud_occlusion_risk.unwrap_or(detected_hud_risk),
            &signals,
            existing_plan.as_ref(),
        )
    } else {
        let tpl = gaming_motion_template(&body.template_id);
        plan_gaming_composition(
            dur_ms,
            &tpl,
            &analysis,
            body.hud_occlusion_risk.unwrap_or(detected_hud_risk),
            &signals,
            existing_plan.as_ref(),
        )
    };

    let plan_val = serde_json::to_value(&plan)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?;
    if let Some(obj) = edit_spec.as_object_mut() {
        obj.insert("gaming_composition".to_string(), plan_val.clone());
        obj.insert("gaming_composition_active".to_string(), json!(true));
    }
    sync_plan_to_edit_spec(
        &mut edit_spec,
        &plan,
        (start_s * 1000.0).round() as i64,
        (end_s * 1000.0).round() as i64,
    );
    let new_rev = current_rev + 1;
    sqlx::query(
        r#"UPDATE clips SET edit_spec = $2, edit_rev = $3 WHERE id = $1::uuid"#,
    )
    .bind(&clip_id)
    .bind(&edit_spec)
    .bind(new_rev)
    .execute(&state.pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?;

    invalidate_clip_bake_preview(&state, &clip_id);

    Ok(Json(json!({
        "clip_id": clip_id,
        "edit_rev": new_rev,
        "plan": plan_val,
    })))
}

async fn extract_audio_peak_signals(
    work_dir: &std::path::Path,
    clip_id: &str,
    video_path: &std::path::Path,
    start_s: f64,
    end_s: f64,
    clip_score: f32,
) -> Vec<GamingEventSignal> {
    let dur_s = (end_s - start_s).max(1.0);
    let wav_path = work_dir.join("tmp").join(format!("gme_rms_{clip_id}.wav"));
    if let Some(parent) = wav_path.parent() {
        let _ = tokio::fs::create_dir_all(parent).await;
    }
    let out = tokio::process::Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-ss",
            &format!("{start_s:.3}"),
            "-t",
            &format!("{dur_s:.3}"),
            "-i",
        ])
        .arg(video_path)
        .args(["-vn", "-ac", "1", "-ar", "16000", "-f", "wav"])
        .arg(&wav_path)
        .output()
        .await;
    let Ok(out) = out else {
        return Vec::new();
    };
    if !out.status.success() {
        let _ = tokio::fs::remove_file(&wav_path).await;
        return Vec::new();
    }
    let rms = FfmpegMedia::extract_audio_rms_profile(&wav_path, 0.25)
        .await
        .unwrap_or_default();
    let _ = tokio::fs::remove_file(&wav_path).await;
    if rms.len() < 8 {
        return Vec::new();
    }
    let mean = rms.iter().copied().sum::<f32>() / rms.len() as f32;
    let var = rms.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / rms.len() as f32;
    let std_dev = var.sqrt();
    let thresh = mean + 0.65 * std_dev;
    let max_rms = rms.iter().copied().fold(0.001_f32, f32::max);

    let mut peaks: Vec<(usize, f32)> = rms
        .iter()
        .enumerate()
        .filter(|&(i, &v)| {
            let prev = i.checked_sub(1).and_then(|j| rms.get(j)).copied().unwrap_or(0.0);
            let next = rms.get(i + 1).copied().unwrap_or(0.0);
            v >= thresh && v >= prev && v >= next
        })
        .map(|(i, &v)| (i, (v / max_rms).clamp(0.55, 0.98)))
        .collect();
    peaks.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    let dur_ms = (dur_s * 1000.0).round() as u32;
    let mut chosen: Vec<GamingEventSignal> = Vec::new();
    for (idx, energy) in peaks {
        let t_ms = (idx as u32) * 250;
        let s_ms = t_ms.saturating_sub(400);
        if chosen.iter().any(|c| c.start_ms.abs_diff(s_ms) < 5500) {
            continue;
        }
        chosen.push(GamingEventSignal {
            start_ms: s_ms,
            end_ms: (s_ms + 2600).min(dur_ms),
            audio_energy: energy,
            visual_activity: clip_score.clamp(0.55, 0.90),
            director_highlight_score: energy.max(clip_score.clamp(0.55, 0.90)),
            ..Default::default()
        });
        if chosen.len() >= 6 {
            break;
        }
    }
    chosen.sort_by_key(|c| c.start_ms);
    chosen
}

pub async fn preview_gaming_composition_handler(
    State(state): State<Arc<AppState>>,
    Path(clip_id): Path<String>,
    Json(body): Json<PreviewGamingCompositionBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    ensure_flag_enabled()?;

    let row = sqlx::query(
        r#"SELECT c.start_s::float8 AS start_s, c.end_s::float8 AS end_s, c.edit_rev, c.edit_spec, s.path AS src_path, s.proxy_video_path
           FROM clips c
           JOIN sources s ON s.id = c.source_id
           WHERE c.id = $1::uuid"#,
    )
    .bind(&clip_id)
    .fetch_optional(&state.pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?;

    let Some(row) = row else {
        return Err((StatusCode::NOT_FOUND, Json(json!({ "error": "Clip not found" }))));
    };
    let start_s: f64 = row.try_get("start_s").unwrap_or(0.0);
    let end_s: f64 = row.try_get("end_s").unwrap_or(start_s + 30.0);
    let edit_rev: i64 = row.try_get("edit_rev").unwrap_or(0);
    let edit_spec: Option<serde_json::Value> = row.try_get("edit_spec").ok().flatten();
    let src_path: String = row.try_get("src_path").unwrap_or_default();
    let proxy_path: Option<String> = row.try_get("proxy_video_path").ok().flatten();
    let Some(plan_val) = edit_spec.as_ref().and_then(|s| s.get("gaming_composition")) else {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Clip has no gaming_composition plan" })),
        ));
    };
    let plan = GamingCompositionPlan::parse_and_migrate(plan_val)
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))))?;

    let quality = if body.high_quality {
        CompositionRenderQuality::PreviewStandard
    } else {
        CompositionRenderQuality::PreviewLow
    };
    let cache_key = composition_cache_key(&clip_id, &format!("rev_{edit_rev}"), &plan, quality);
    let (mut w, mut h) = quality.dimensions();
    let cache_path = state
        .config
        .work_dir
        .join("previews")
        .join(format!("{cache_key}.mp4"));
    let mut cached = !body.force && cache_path.exists();

    if !cached {
        let video_input: PathBuf = proxy_path
            .as_deref()
            .filter(|p| !p.is_empty() && std::path::Path::new(p).exists())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(&src_path));
        if video_input.exists() {
            let src_size = probe_video_dimensions(&video_input).await;
            let (rw, rh) = render_gaming_composition_to_file(
                &video_input,
                &cache_path,
                &plan,
                src_size,
                quality,
                Some((start_s, end_s)),
                None,
            )
            .await
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?;
            w = rw;
            h = rh;
            cached = true;
        }
    }

    Ok(Json(json!({
        "clip_id": clip_id,
        "edit_rev": edit_rev,
        "cache_key": cache_key,
        "width": w,
        "height": h,
        "cached": cached,
        "preview_url": format!("/media/previews/{cache_key}.mp4"),
    })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn flag_env_controls_mutation_gate() {
        let off = clipforge_core::FeatureFlags::from_lookup(|k| {
            HashMap::from([("CLIPFORGE_FLAG_GAMING_MOTION_ENGINE", "false".to_string())])
                .get(k)
                .cloned()
        });
        assert!(!off.gaming_motion_engine);
    }

    #[test]
    fn extracts_facecam_and_gameplay_roi_from_live_reframe() {
        let spec = json!({
            "crop_mode": "gaming",
            "gaming_layout": { "face_frac": 0.38 },
            "reframe": [{
                "id": "angle_live_1",
                "layout": "split",
                "x": 0.9487,
                "y": 0.6123,
                "zoom": 2.816,
                "x2": 0.5,
                "y2": 0.5,
                "zoom2": 1.0,
                "start_ms": 0,
                "end_ms": 5000
            }]
        });
        let sa = super::source_analysis_from_live_edit_spec("src_1", &spec).unwrap();
        let fc = sa.facecam_region.unwrap();
        assert_eq!(fc.source, RegionSource::Manual);
        assert_eq!(fc.confidence, 1.0);
        assert!(fc.x > 0.65 && fc.y > 0.35);
        let gp = sa.gameplay_region.unwrap();
        assert_eq!(gp.width, 1.0);
    }
}
