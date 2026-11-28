//! Export / import project pack (ZIP) — plug-and-play antar PC.
//! ZIP berisi: video sumber + **file MP4 tiap potongan klip** + edit/motion + media + transkrip + gaya.
//! PC tujuan: Upload ZIP saja.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use axum::{
    Json,
    body::Body,
    extract::{Path as AxumPath, State},
    http::{StatusCode, header},
    response::Response,
};
use clipforge_core::CoreError;
use clipforge_media::FfmpegMedia;
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::Row;
use tokio_util::io::ReaderStream;
use uuid::Uuid;
use zip::ZipArchive;
use zip::write::SimpleFileOptions;

use crate::{ApiError, AppState};

const PACK_FORMAT: &str = "clipforge-project-pack";
/// v1 = config saja; v2 = + video sumber; v3 = + file MP4 tiap potongan klip (`clips/*.mp4`).
const PACK_VERSION: u32 = 3;

/// Potong rentang klip dari video sumber (stream copy, cepat, kualitas asli).
fn cut_clip_segment(source: &Path, start_s: f64, end_s: f64, out: &Path) -> Result<(), String> {
    let dur = (end_s - start_s).max(0.1);
    let status = Command::new("ffmpeg")
        .args([
            "-nostdin",
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-ss",
            &format!("{start_s:.3}"),
            "-i",
        ])
        .arg(source)
        .args(["-t", &format!("{dur:.3}"), "-c", "copy", "-avoid_negative_ts", "make_zero"])
        .arg(out)
        .status()
        .map_err(|e| format!("ffmpeg gagal dijalankan: {e}"))?;
    if !status.success() || !out.is_file() {
        // Fallback re-encode bila copy gagal (keyframe / codec aneh).
        let status2 = Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-ss",
                &format!("{start_s:.3}"),
                "-i",
            ])
            .arg(source)
            .args([
                "-t",
                &format!("{dur:.3}"),
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-crf",
                "18",
                "-c:a",
                "aac",
                "-b:a",
                "192k",
                "-movflags",
                "+faststart",
            ])
            .arg(out)
            .status()
            .map_err(|e| format!("ffmpeg re-encode gagal: {e}"))?;
        if !status2.success() || !out.is_file() {
            return Err(format!(
                "Gagal memotong klip {start_s:.1}-{end_s:.1}s dari {}",
                source.display()
            ));
        }
    }
    Ok(())
}

fn core(e: impl std::fmt::Display) -> ApiError {
    ApiError(CoreError::ExternalService(e.to_string()))
}

fn validation(e: impl Into<String>) -> ApiError {
    ApiError(CoreError::Validation(e.into()))
}

fn file_name_of(path: &str) -> String {
    Path::new(path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("video")
        .to_string()
}

fn safe_zip_stem(name: &str) -> String {
    let s = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim_matches('_')
        .chars()
        .take(48)
        .collect::<String>();
    if s.is_empty() {
        "project".into()
    } else {
        s
    }
}

fn is_safe_entry_name(name: &str) -> bool {
    !name.is_empty()
        && !name.contains("..")
        && !name.starts_with('/')
        && !name.starts_with('\\')
        && !Path::new(name).is_absolute()
}

fn video_ext_ok(name: &str) -> bool {
    matches!(
        Path::new(name)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "mp4" | "mov" | "mkv" | "webm" | "m4v"
    )
}

fn collect_style_ids(edit: &Value, motion: &Value) -> HashSet<String> {
    let mut ids = HashSet::new();
    if let Some(s) = edit.get("style_id").and_then(|v| v.as_str()) {
        if !s.is_empty() {
            ids.insert(s.to_string());
        }
    }
    if let Some(s) = motion.get("style_pack_id").and_then(|v| v.as_str()) {
        if !s.is_empty() {
            ids.insert(s.to_string());
        }
    }
    if let Some(s) = motion.pointer("/clip_style/id").and_then(|v| v.as_str()) {
        if !s.is_empty() {
            ids.insert(s.to_string());
        }
    }
    ids
}

fn sanitize_edit_spec_for_pack(
    mut edit: Value,
    clip_id: Uuid,
    media_dir: &Path,
    extra_files: &mut HashMap<String, PathBuf>,
) -> Value {
    let old_id = clip_id.to_string();
    let rewrite_str = |s: &str, extras: &mut HashMap<String, PathBuf>| -> String {
        if s.contains("/workspace/media/") || s.contains("\\workspace\\media\\") {
            return s
                .replace(&format!("/workspace/media/{old_id}/"), "")
                .replace(&format!("\\workspace\\media\\{old_id}\\"), "")
                .replace(&format!("/workspace/media/{old_id}"), "")
                .replace(&format!("\\workspace\\media\\{old_id}"), "");
        }
        let p = Path::new(s);
        if p.is_absolute() && p.is_file() {
            let name = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("asset.bin")
                .to_string();
            let in_media = media_dir.join(&name);
            if in_media.is_file() {
                return name;
            }
            extras.entry(name.clone()).or_insert_with(|| p.to_path_buf());
            return name;
        }
        s.to_string()
    };

    fn walk(v: &mut Value, f: &mut dyn FnMut(&mut String)) {
        match v {
            Value::Object(map) => {
                for (k, child) in map.iter_mut() {
                    if matches!(k.as_str(), "file" | "url" | "path") {
                        if let Some(s) = child.as_str() {
                            let mut out = s.to_string();
                            f(&mut out);
                            *child = Value::String(out);
                        }
                    } else {
                        walk(child, f);
                    }
                }
            }
            Value::Array(arr) => {
                for child in arr {
                    walk(child, f);
                }
            }
            _ => {}
        }
    }

    walk(&mut edit, &mut |s| {
        *s = rewrite_str(s, extra_files);
    });
    edit
}

fn remap_edit_spec(mut edit: Value, id_map: &HashMap<String, String>) -> Value {
    let mut raw = edit.to_string();
    for (old, new) in id_map {
        raw = raw.replace(old, new);
        raw = raw.replace(
            &format!("/workspace/media/{old}/"),
            &format!("/workspace/media/{new}/"),
        );
        raw = raw.replace(
            &format!("\\workspace\\media\\{old}\\"),
            &format!("\\workspace\\media\\{new}\\"),
        );
    }
    if let Ok(v) = serde_json::from_str::<Value>(&raw) {
        edit = v;
    }

    fn strip_abs(v: &mut Value) {
        match v {
            Value::Object(map) => {
                for (k, child) in map.iter_mut() {
                    if matches!(k.as_str(), "file" | "url" | "path") {
                        if let Some(s) = child.as_str() {
                            let p = Path::new(s);
                            if p.is_absolute() || s.contains('/') || s.contains('\\') {
                                if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                                    if !s.starts_with("assets/") {
                                        *child = Value::String(name.to_string());
                                    }
                                }
                            }
                        }
                    } else {
                        strip_abs(child);
                    }
                }
            }
            Value::Array(arr) => {
                for child in arr {
                    strip_abs(child);
                }
            }
            _ => {}
        }
    }
    strip_abs(&mut edit);
    edit
}

fn add_dir_to_zip<W: Write + std::io::Seek>(
    zip: &mut zip::ZipWriter<W>,
    opts: SimpleFileOptions,
    dir: &Path,
    prefix: &str,
) -> Result<(), String> {
    if !dir.is_dir() {
        return Ok(());
    }
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let rd = std::fs::read_dir(&cur).map_err(|e| e.to_string())?;
        for ent in rd.flatten() {
            let path = ent.path();
            if path.is_dir() {
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if name.starts_with('_') {
                    continue;
                }
                stack.push(path);
                continue;
            }
            let rel = path.strip_prefix(dir).unwrap_or(&path);
            let name = format!("{prefix}/{}", rel.to_string_lossy().replace('\\', "/"));
            if !is_safe_entry_name(&name) {
                continue;
            }
            zip.start_file(&name, opts).map_err(|e| e.to_string())?;
            let mut f = File::open(&path).map_err(|e| e.to_string())?;
            std::io::copy(&mut f, zip).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn resolve_local_video(path: &str, work_dir: &Path) -> Option<PathBuf> {
    let p = PathBuf::from(path);
    if p.is_file() {
        return Some(p);
    }
    // Unduhan YouTube sering relatif ke workspace.
    let candidates = [
        work_dir.join(path),
        work_dir.join("downloads").join(file_name_of(path)),
        PathBuf::from(path.trim_start_matches("./")),
    ];
    candidates.into_iter().find(|c| c.is_file())
}

/// GET /api/v1/sources/{id}/pack — unduh ZIP plug-and-play (video + config + media).
pub async fn export_source_pack_handler(
    State(state): State<Arc<AppState>>,
    AxumPath(source_id): AxumPath<Uuid>,
) -> Result<Response, ApiError> {
    let source = sqlx::query(
        r#"
        SELECT id, path, duration_s::float8 AS duration_s, options, status
        FROM sources WHERE id = $1
        "#,
    )
    .bind(source_id)
    .fetch_optional(&state.pool)
    .await
    .map_err(core)?
    .ok_or_else(|| ApiError(CoreError::NotFound(format!("Source {source_id} not found"))))?;

    let src_path: String = source.get("path");
    let duration_s: Option<f64> = source.get("duration_s");
    let options: Value = source.get("options");
    let status: String = source.get("status");

    let video_file = resolve_local_video(&src_path, &state.config.work_dir).ok_or_else(|| {
        validation(format!(
            "File video sumber tidak ditemukan di disk: {src_path}. \
             Pastikan video masih ada sebelum Download ZIP."
        ))
    })?;

    let clip_rows = sqlx::query(
        r#"
        SELECT id, start_s::float8 AS start_s, end_s::float8 AS end_s, score, features, reason,
               state, title, description, hashtags, edit_spec, motion_spec, motion_schema_version,
               hook_headline
        FROM clips WHERE source_id = $1 ORDER BY start_s ASC
        "#,
    )
    .bind(source_id)
    .fetch_all(&state.pool)
    .await
    .map_err(core)?;

    if clip_rows.is_empty() {
        return Err(validation(
            "Proyek belum punya klip. Selesaikan analisis dulu sebelum export pack.",
        ));
    }

    let transcript_rows = sqlx::query(
        r#"
        SELECT idx, start_s::float8 AS start_s, end_s::float8 AS end_s, word
        FROM transcript_words WHERE source_id = $1 ORDER BY idx ASC
        "#,
    )
    .bind(source_id)
    .fetch_all(&state.pool)
    .await
    .map_err(core)?;

    let transcript: Vec<Value> = transcript_rows
        .into_iter()
        .map(|r| {
            json!({
                "idx": r.get::<i32, _>("idx"),
                "start_s": r.get::<f64, _>("start_s"),
                "end_s": r.get::<f64, _>("end_s"),
                "word": r.get::<String, _>("word"),
            })
        })
        .collect();

    let mut clips_json = Vec::new();
    let mut style_ids = HashSet::new();
    let mut extra_media: HashMap<(Uuid, String), PathBuf> = HashMap::new();

    for r in &clip_rows {
        let clip_id: Uuid = r.get("id");
        let edit: Value = r.get("edit_spec");
        let motion: Value = r.get("motion_spec");
        style_ids.extend(collect_style_ids(&edit, &motion));

        let media_dir = state.config.work_dir.join("media").join(clip_id.to_string());
        let mut extras = HashMap::new();
        let clean_edit = sanitize_edit_spec_for_pack(edit, clip_id, &media_dir, &mut extras);
        for (name, path) in extras {
            extra_media.insert((clip_id, name), path);
        }

        let hashtags: Option<Vec<String>> = r.try_get("hashtags").ok();
        let start_s: f64 = r.get("start_s");
        let end_s: f64 = r.get("end_s");
        clips_json.push(json!({
            "original_id": clip_id,
            "start_s": start_s,
            "end_s": end_s,
            "score": r.get::<f32, _>("score"),
            "features": r.get::<Value, _>("features"),
            "reason": r.get::<Option<String>, _>("reason"),
            "state": r.get::<String, _>("state"),
            "title": r.get::<Option<String>, _>("title"),
            "description": r.get::<Option<String>, _>("description"),
            "hashtags": hashtags,
            "hook_headline": r.get::<Option<String>, _>("hook_headline"),
            "edit_spec": clean_edit,
            "motion_spec": motion,
            "motion_schema_version": r.get::<String, _>("motion_schema_version"),
            "includes_cut": true,
            "cut_entry": format!("clips/{clip_id}.mp4"),
        }));
    }

    let styles_dir = state.config.work_dir.join("styles");
    let mut styles_json = Vec::new();
    let mut style_files: Vec<(String, PathBuf)> = Vec::new();
    for id in &style_ids {
        let path = styles_dir.join(format!("{id}.json"));
        if path.is_file() {
            if let Ok(bytes) = std::fs::read(&path) {
                if let Ok(v) = serde_json::from_slice::<Value>(&bytes) {
                    styles_json.push(v);
                }
            }
            style_files.push((format!("styles/{id}.json"), path));
        }
    }

    let video_entry_name = {
        let raw = file_name_of(&video_file.to_string_lossy());
        let safe = safe_zip_stem(
            Path::new(&raw)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("video"),
        );
        let ext = Path::new(&raw)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("mp4")
            .to_ascii_lowercase();
        format!("source/{safe}.{ext}")
    };

    let manifest = json!({
        "format": PACK_FORMAT,
        "version": PACK_VERSION,
        "exported_at": chrono::Utc::now().to_rfc3339(),
        "source": {
            "original_id": source_id,
            "file_name": file_name_of(&src_path),
            "duration_s": duration_s,
            "options": options,
            "status": status,
            "includes_video": true,
            "includes_clip_cuts": true,
            "video_entry": video_entry_name,
        },
        "clips": clips_json,
        "transcript": transcript,
        "styles": styles_json,
    });

    let manifest_bytes = serde_json::to_vec_pretty(&manifest).map_err(core)?;
    let work_dir = state.config.work_dir.clone();
    let packs_dir = work_dir.join("packs");
    tokio::fs::create_dir_all(&packs_dir).await.map_err(core)?;

    let download_name = format!(
        "clipforge_{}.zip",
        safe_zip_stem(&file_name_of(&src_path))
    );
    let out_zip = packs_dir.join(format!("{}_{download_name}", Uuid::new_v4()));
    let clip_ids: Vec<Uuid> = clip_rows.iter().map(|r| r.get("id")).collect();
    let clip_ranges: Vec<(Uuid, f64, f64)> = clip_rows
        .iter()
        .map(|r| (r.get("id"), r.get::<f64, _>("start_s"), r.get::<f64, _>("end_s")))
        .collect();
    let video_file_clone = video_file.clone();
    let video_entry = video_entry_name.clone();
    let out_zip_clone = out_zip.clone();

    let res = tokio::task::spawn_blocking(move || -> Result<(), String> {
        let cuts_tmp = packs_dir.join(format!("cuts_{}", Uuid::new_v4()));
        std::fs::create_dir_all(&cuts_tmp).map_err(|e| e.to_string())?;
        struct DirGuard(PathBuf);
        impl Drop for DirGuard {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cuts_guard = DirGuard(cuts_tmp.clone());

        let file = File::create(&out_zip_clone).map_err(|e| e.to_string())?;
        let mut zip = zip::ZipWriter::new(file);
        let opts = SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .large_file(true);
        // MP4 sudah terkompresi — Stored jauh lebih cepat & hemat RAM/CPU.
        // Aktifkan `large_file(true)` (ZIP64) agar video sumber & offset > 4 GB tidak gagal.
        let stored = SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored)
            .large_file(true);

        zip.start_file("manifest.json", opts)
            .map_err(|e| e.to_string())?;
        zip.write_all(&manifest_bytes).map_err(|e| e.to_string())?;

        zip.start_file(&video_entry, stored)
            .map_err(|e| e.to_string())?;
        {
            let mut vf = File::open(&video_file_clone).map_err(|e| e.to_string())?;
            std::io::copy(&mut vf, &mut zip).map_err(|e| e.to_string())?;
        }

        // Potongan video asli per klip → clips/{id}.mp4
        let mut cut_ok = 0usize;
        for (clip_id, start_s, end_s) in &clip_ranges {
            let cut_path = cuts_tmp.join(format!("{clip_id}.mp4"));
            match cut_clip_segment(&video_file_clone, *start_s, *end_s, &cut_path) {
                Ok(()) => {
                    let entry = format!("clips/{clip_id}.mp4");
                    zip.start_file(&entry, stored).map_err(|e| e.to_string())?;
                    let mut f = File::open(&cut_path).map_err(|e| e.to_string())?;
                    std::io::copy(&mut f, &mut zip).map_err(|e| e.to_string())?;
                    cut_ok += 1;
                }
                Err(e) => {
                    tracing::warn!("pack export: skip cut {clip_id}: {e}");
                }
            }
        }
        if cut_ok == 0 {
            return Err(
                "Gagal memotong semua klip ke MP4. Pastikan ffmpeg ada di PATH.".into(),
            );
        }

        for (name, path) in style_files {
            zip.start_file(&name, opts).map_err(|e| e.to_string())?;
            let mut f = File::open(&path).map_err(|e| e.to_string())?;
            std::io::copy(&mut f, &mut zip).map_err(|e| e.to_string())?;
        }

        for clip_id in clip_ids {
            let media_dir = work_dir.join("media").join(clip_id.to_string());
            let prefix = format!("media/{clip_id}");
            add_dir_to_zip(&mut zip, opts, &media_dir, &prefix)?;
        }

        for ((clip_id, name), path) in extra_media {
            if !path.is_file() {
                continue;
            }
            let entry = format!("media/{clip_id}/{name}");
            zip.start_file(&entry, opts).map_err(|e| e.to_string())?;
            let mut f = File::open(&path).map_err(|e| e.to_string())?;
            std::io::copy(&mut f, &mut zip).map_err(|e| e.to_string())?;
        }

        zip.finish().map_err(|e| e.to_string())?;
        Ok(())
    })
    .await
    .map_err(core)?;
    if let Err(e) = res {
        let _ = tokio::fs::remove_file(&out_zip).await;
        return Err(core(e));
    }

    struct CleanupFileReader {
        file: tokio::fs::File,
        cleanup_path: Option<PathBuf>,
    }
    impl tokio::io::AsyncRead for CleanupFileReader {
        fn poll_read(
            mut self: std::pin::Pin<&mut Self>,
            cx: &mut std::task::Context<'_>,
            buf: &mut tokio::io::ReadBuf<'_>,
        ) -> std::task::Poll<std::io::Result<()>> {
            std::pin::Pin::new(&mut self.file).poll_read(cx, buf)
        }
    }
    impl Drop for CleanupFileReader {
        fn drop(&mut self) {
            if let Some(path) = self.cleanup_path.take() {
                if let Ok(handle) = tokio::runtime::Handle::try_current() {
                    handle.spawn(async move {
                        let _ = tokio::fs::remove_file(&path).await;
                    });
                } else {
                    let _ = std::fs::remove_file(&path);
                }
            }
        }
    }

    let meta = match tokio::fs::metadata(&out_zip).await {
        Ok(m) => m,
        Err(e) => {
            let _ = tokio::fs::remove_file(&out_zip).await;
            return Err(core(e));
        }
    };
    let file = match tokio::fs::File::open(&out_zip).await {
        Ok(f) => f,
        Err(e) => {
            let _ = tokio::fs::remove_file(&out_zip).await;
            return Err(core(e));
        }
    };
    let reader = CleanupFileReader {
        file,
        cleanup_path: Some(out_zip),
    };
    let stream = ReaderStream::new(reader);
    let body = Body::from_stream(stream);

    Ok(Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/zip")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{download_name}\""),
        )
        .header(header::CONTENT_LENGTH, meta.len())
        .body(body)
        .map_err(|e| core(e))?)
}

#[derive(Deserialize)]
pub struct ImportPackRequest {
    /// Path ZIP pack di disk lokal.
    pub zip_path: String,
    /// Opsional: override video. Kosongkan bila ZIP v2 sudah berisi video.
    #[serde(default)]
    pub video_path: Option<String>,
}

/// POST /api/v1/packs/import — buat proyek baru dari ZIP (video ikut bila v2).
pub async fn import_pack_handler(
    State(state): State<Arc<AppState>>,
    Json(req): Json<ImportPackRequest>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let zip_path = PathBuf::from(req.zip_path.trim().trim_matches('"'));
    if !zip_path.is_file() {
        return Err(validation(format!(
            "File ZIP tidak ditemukan: {}",
            zip_path.display()
        )));
    }

    let override_video = req
        .video_path
        .as_deref()
        .map(|s| s.trim().trim_matches('"').to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);

    let work_dir = state.config.work_dir.clone();
    let import_id = Uuid::new_v4();
    let extract_root = work_dir.join("imports").join(import_id.to_string());
    tokio::fs::create_dir_all(&extract_root).await.map_err(core)?;

    let res = import_pack_inner(
        state,
        zip_path,
        override_video,
        work_dir,
        extract_root.clone(),
    )
    .await;
    // Always remove temporary extracted import directory after files have been copied or on error.
    let _ = tokio::fs::remove_dir_all(&extract_root).await;
    res
}

async fn import_pack_inner(
    state: Arc<AppState>,
    zip_path: PathBuf,
    override_video: Option<PathBuf>,
    work_dir: PathBuf,
    extract_root: PathBuf,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let zip_path_clone = zip_path.clone();
    let extract_root_clone = extract_root.clone();

    let (manifest, video_from_zip, media_copies, style_copies, cut_copies) =
        tokio::task::spawn_blocking(move || -> Result<(Value, Option<PathBuf>, Vec<(String, String, PathBuf)>, Vec<(String, PathBuf)>, Vec<(String, PathBuf)>), String> {
            let file = File::open(&zip_path_clone).map_err(|e| e.to_string())?;
            let mut archive = ZipArchive::new(file).map_err(|e| e.to_string())?;

            let mut manifest: Option<Value> = None;
            let mut video_out: Option<PathBuf> = None;
            let mut media_out: Vec<(String, String, PathBuf)> = Vec::new(); // old_clip, file_name, path
            let mut style_out: Vec<(String, PathBuf)> = Vec::new();
            let mut cut_out: Vec<(String, PathBuf)> = Vec::new(); // old_clip_id, path

            for i in 0..archive.len() {
                let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
                let name = entry.name().to_string();
                if !is_safe_entry_name(&name) || name.ends_with('/') {
                    continue;
                }

                if name == "manifest.json" {
                    let mut buf = Vec::new();
                    entry.read_to_end(&mut buf).map_err(|e| e.to_string())?;
                    manifest = Some(
                        serde_json::from_slice(&buf)
                            .map_err(|e| format!("manifest.json rusak: {e}"))?,
                    );
                    continue;
                }

                if let Some(rest) = name.strip_prefix("source/") {
                    if rest.is_empty()
                        || rest.contains("..")
                        || rest.contains('/')
                        || rest.contains('\\')
                        || !video_ext_ok(rest)
                    {
                        continue;
                    }
                    let dest = extract_root_clone.join(rest);
                    if let Some(parent) = dest.parent() {
                        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                    }
                    let mut out = File::create(&dest).map_err(|e| e.to_string())?;
                    std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
                    video_out = Some(dest);
                    continue;
                }

                if let Some(rest) = name.strip_prefix("clips/") {
                    if rest.is_empty()
                        || rest.contains("..")
                        || rest.contains('/')
                        || rest.contains('\\')
                        || !rest.to_ascii_lowercase().ends_with(".mp4")
                    {
                        continue;
                    }
                    let old_id = rest.trim_end_matches(".mp4").trim_end_matches(".MP4");
                    let dest = extract_root_clone.join("clips").join(rest);
                    std::fs::create_dir_all(dest.parent().unwrap()).map_err(|e| e.to_string())?;
                    let mut out = File::create(&dest).map_err(|e| e.to_string())?;
                    std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
                    cut_out.push((old_id.to_string(), dest));
                    continue;
                }

                if let Some(rest) = name.strip_prefix("styles/") {
                    if rest.is_empty()
                        || rest.contains("..")
                        || rest.contains('/')
                        || rest.contains('\\')
                    {
                        continue;
                    }
                    let dest = extract_root_clone.join("styles").join(rest);
                    std::fs::create_dir_all(dest.parent().unwrap()).map_err(|e| e.to_string())?;
                    let mut out = File::create(&dest).map_err(|e| e.to_string())?;
                    std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
                    style_out.push((rest.to_string(), dest));
                    continue;
                }

                if let Some(rest) = name.strip_prefix("media/") {
                    let parts: Vec<&str> = rest.splitn(2, '/').collect();
                    if parts.len() != 2 {
                        continue;
                    }
                    let old_clip = parts[0];
                    let file_name = parts[1];
                    if file_name.is_empty()
                        || file_name.contains("..")
                        || file_name.contains('/')
                        || file_name.contains('\\')
                        || file_name.starts_with('_')
                    {
                        continue;
                    }
                    let dest = extract_root_clone
                        .join("media")
                        .join(old_clip)
                        .join(file_name);
                    std::fs::create_dir_all(dest.parent().unwrap()).map_err(|e| e.to_string())?;
                    let mut out = File::create(&dest).map_err(|e| e.to_string())?;
                    std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
                    media_out.push((old_clip.to_string(), file_name.to_string(), dest));
                }
            }

            let manifest = manifest.ok_or_else(|| "manifest.json tidak ada di ZIP".to_string())?;
            Ok((manifest, video_out, media_out, style_out, cut_out))
        })
        .await
        .map_err(|e| core(e))?
        .map_err(validation)?;

    let format = manifest.get("format").and_then(|v| v.as_str()).unwrap_or("");
    let version = manifest.get("version").and_then(|v| v.as_u64()).unwrap_or(0);
    if format != PACK_FORMAT {
        return Err(validation(format!(
            "Bukan ClipForge project pack (format={format})"
        )));
    }
    if !(1..=PACK_VERSION as u64).contains(&version) {
        return Err(validation(format!(
            "Versi pack tidak didukung: {version} (butuh 1–{PACK_VERSION})"
        )));
    }

    let extracted_or_override = if let Some(p) = override_video {
        if !p.is_file() {
            return Err(validation(format!(
                "File video tidak ditemukan: {}",
                p.display()
            )));
        }
        p
    } else if let Some(p) = video_from_zip {
        p
    } else {
        return Err(validation(
            "ZIP ini tidak berisi video sumber (pack lama). \
             Pilih video secara manual, atau export ulang ZIP dari app terbaru.",
        ));
    };

    let duration_s = FfmpegMedia::probe_duration(&extracted_or_override)
        .await
        .map_err(|e| validation(format!("Gagal membaca video: {e}")))?;
    if duration_s <= 0.0 {
        return Err(validation("Durasi video tidak valid"));
    }

    let options = manifest
        .pointer("/source/options")
        .cloned()
        .unwrap_or_else(|| json!({}));

    // Simpan seperti ingest normal: downloads/{source_id}.ext + path absolut
    // agar thumbnail/proxy/player di Review tidak "kosong".
    let source_id = Uuid::new_v4();
    let ext = extracted_or_override
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("mp4")
        .to_ascii_lowercase();
    let downloads = work_dir.join("downloads");
    tokio::fs::create_dir_all(&downloads).await.map_err(core)?;
    let dest_video = downloads.join(format!("{source_id}.{ext}"));
    tokio::fs::copy(&extracted_or_override, &dest_video)
        .await
        .map_err(core)?;
    let video_path_str = dest_video
        .canonicalize()
        .unwrap_or(dest_video.clone())
        .to_string_lossy()
        .to_string();

    let mut hash_bytes = Uuid::new_v4().as_bytes().to_vec();
    hash_bytes.resize(32, 0);
    for (i, b) in video_path_str.as_bytes().iter().enumerate() {
        hash_bytes[i % 32] ^= b;
    }

    let clips_in_manifest = manifest
        .get("clips")
        .and_then(|v| v.as_array())
        .map(|a| a.len())
        .unwrap_or(0);
    if clips_in_manifest == 0 {
        return Err(validation(
            "ZIP tidak berisi potongan klip (clips[] kosong). Export ulang dari Home → Download ZIP.",
        ));
    }

    let mut tx = state.pool.begin().await.map_err(core)?;

    sqlx::query(
        r#"
        INSERT INTO sources (id, path, sha256, options, status, duration_s, rights_confirmed_at, created_at)
        VALUES ($1, $2, $3, $4, 'ready', $5::numeric, now(), now())
        "#,
    )
    .bind(source_id)
    .bind(&video_path_str)
    .bind(&hash_bytes)
    .bind(&options)
    .bind(duration_s)
    .execute(&mut *tx)
    .await
    .map_err(core)?;

    if let Some(words) = manifest.get("transcript").and_then(|v| v.as_array()) {
        for w in words {
            let idx = w.get("idx").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let start_s = w.get("start_s").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let end_s = w.get("end_s").and_then(|v| v.as_f64()).unwrap_or(start_s);
            let word = w.get("word").and_then(|v| v.as_str()).unwrap_or("");
            if word.is_empty() {
                continue;
            }
            sqlx::query(
                r#"
                INSERT INTO transcript_words (source_id, idx, start_s, end_s, word)
                VALUES ($1, $2, $3::numeric, $4::numeric, $5)
                ON CONFLICT (source_id, idx) DO UPDATE
                SET start_s = EXCLUDED.start_s, end_s = EXCLUDED.end_s, word = EXCLUDED.word
                "#,
            )
            .bind(source_id)
            .bind(idx)
            .bind(start_s)
            .bind(end_s)
            .bind(word)
            .execute(&mut *tx)
            .await
            .map_err(core)?;
        }
    }

    let clips = manifest
        .get("clips")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut id_map: HashMap<String, String> = HashMap::new();
    let mut clip_payloads: Vec<(Uuid, Uuid, Value)> = Vec::new();

    for clip in &clips {
        let old_id = clip
            .get("original_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let new_id = Uuid::new_v4();
        if !old_id.is_empty() {
            id_map.insert(old_id.clone(), new_id.to_string());
        }
        let old_uuid = Uuid::parse_str(&old_id).unwrap_or_else(|_| Uuid::nil());
        clip_payloads.push((old_uuid, new_id, clip.clone()));
    }

    if clip_payloads.is_empty() {
        return Err(validation("Tidak ada klip yang bisa diimpor dari ZIP."));
    }

    let mut imported_clips = Vec::new();
    for (old_id, new_id, clip) in &clip_payloads {
        let start_s = clip.get("start_s").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let end_s = clip
            .get("end_s")
            .and_then(|v| v.as_f64())
            .unwrap_or(start_s + 1.0)
            .max(start_s + 0.1);
        let score = clip.get("score").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
        let features = clip.get("features").cloned().unwrap_or_else(|| json!({}));
        let reason = clip.get("reason").and_then(|v| v.as_str());
        let state = clip
            .get("state")
            .and_then(|v| v.as_str())
            .unwrap_or("candidate");
        let title = clip.get("title").and_then(|v| v.as_str());
        let description = clip.get("description").and_then(|v| v.as_str());
        let hashtags: Option<Vec<String>> = clip
            .get("hashtags")
            .and_then(|v| serde_json::from_value(v.clone()).ok());
        let hook_headline = clip.get("hook_headline").and_then(|v| v.as_str());
        let motion_schema = clip
            .get("motion_schema_version")
            .and_then(|v| v.as_str())
            .unwrap_or("motion_plan/1");
        let mut edit = clip.get("edit_spec").cloned().unwrap_or_else(|| json!({}));
        let mut motion = clip.get("motion_spec").cloned().unwrap_or_else(|| json!({}));
        edit = remap_edit_spec(edit, &id_map);
        let motion_raw = motion.to_string();
        let mut motion_fixed = motion_raw;
        for (old, new) in &id_map {
            motion_fixed = motion_fixed.replace(old, new);
        }
        motion = serde_json::from_str(&motion_fixed).unwrap_or(motion);

        sqlx::query(
            r#"
            INSERT INTO clips (
                id, source_id, start_s, end_s, score, features, reason, state,
                title, description, hashtags, edit_spec, motion_spec, motion_schema_version,
                hook_headline, created_at
            )
            VALUES (
                $1, $2, $3::numeric, $4::numeric, $5, $6, $7, $8,
                $9, $10, $11, $12, $13, $14, $15, now()
            )
            "#,
        )
        .bind(new_id)
        .bind(source_id)
        .bind(start_s)
        .bind(end_s)
        .bind(score)
        .bind(&features)
        .bind(reason)
        .bind(state)
        .bind(title)
        .bind(description)
        .bind(&hashtags)
        .bind(&edit)
        .bind(&motion)
        .bind(motion_schema)
        .bind(hook_headline)
        .execute(&mut *tx)
        .await
        .map_err(core)?;

        imported_clips.push(json!({
            "original_id": old_id,
            "id": new_id,
            "title": title,
            "start_s": start_s,
            "end_s": end_s,
        }));
    }

    tx.commit().await.map_err(core)?;

    let media_root = state.config.work_dir.join("media");
    let styles_root = state.config.work_dir.join("styles");
    tokio::fs::create_dir_all(&styles_root).await.map_err(core)?;

    for (name, path) in style_copies {
        let dest = styles_root.join(&name);
        tokio::fs::copy(&path, &dest).await.map_err(core)?;
    }

    for (old_clip, file_name, path) in media_copies {
        let Some(new_id) = id_map.get(&old_clip) else {
            continue;
        };
        let dir = media_root.join(new_id);
        tokio::fs::create_dir_all(&dir).await.map_err(core)?;
        tokio::fs::copy(&path, dir.join(&file_name))
            .await
            .map_err(core)?;
    }

    // Potongan MP4 asli → workspace/clip_cuts/{new_id}.mp4 (+ render_path)
    let cuts_root = state.config.work_dir.join("clip_cuts");
    tokio::fs::create_dir_all(&cuts_root).await.map_err(core)?;
    let mut cuts_restored = 0usize;
    for (old_clip, path) in cut_copies {
        let Some(new_id) = id_map.get(&old_clip) else {
            continue;
        };
        let dest = cuts_root.join(format!("{new_id}.mp4"));
        tokio::fs::copy(&path, &dest).await.map_err(core)?;
        let dest_str = dest
            .canonicalize()
            .unwrap_or(dest)
            .to_string_lossy()
            .to_string();
        let _ = sqlx::query("UPDATE clips SET render_path = $1 WHERE id = $2::uuid")
            .bind(&dest_str)
            .bind(new_id)
            .execute(&state.pool)
            .await;
        cuts_restored += 1;
    }

    // Proxy preview di latar agar thumbnail/Review langsung bisa dipakai.
    let proxy_out = state
        .config
        .work_dir
        .join("proxies")
        .join(format!("{source_id}_preview.mp4"));
    let pool = state.pool.clone();
    let dest_for_proxy = dest_video.clone();
    tokio::spawn(async move {
        if let Err(e) = tokio::fs::create_dir_all(proxy_out.parent().unwrap_or(Path::new("."))).await
        {
            tracing::warn!("pack import: gagal buat folder proxy: {e}");
            return;
        }
        match FfmpegMedia::generate_proxy_video(&dest_for_proxy, &proxy_out).await {
            Ok(()) => {
                let path_str = proxy_out.to_string_lossy().to_string();
                let _ = sqlx::query(
                    "UPDATE sources SET proxy_video_path = $1 WHERE id = $2",
                )
                .bind(&path_str)
                .bind(source_id)
                .execute(&pool)
                .await;
                tracing::info!("pack import: proxy siap untuk source {source_id}");
            }
            Err(e) => tracing::warn!("pack import: proxy gagal untuk {source_id}: {e}"),
        }
    });

    tracing::info!(
        "Imported project pack → source {source_id} ({} clips, {} cuts, video={})",
        imported_clips.len(),
        cuts_restored,
        video_path_str
    );

    Ok((
        StatusCode::CREATED,
        Json(json!({
            "source_id": source_id,
            "clips": imported_clips,
            "clip_count": imported_clips.len(),
            "cut_count": cuts_restored,
            "status": "ready",
            // Proxy FFmpeg masih di latar — Review harus fallback ke clip_cuts / retry.
            "proxy_pending": true,
            "video_path": video_path_str,
            "includes_video": true,
            "includes_clip_cuts": cuts_restored > 0,
        })),
    ))
}
