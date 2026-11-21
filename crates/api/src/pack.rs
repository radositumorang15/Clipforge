//! Export / import project pack (ZIP): config klip + media + transkrip, tanpa video sumber.
//! Alur: di PC A unduh ZIP dari menu proyek → di PC B impor video + ZIP.

use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::{
    Json,
    extract::{Path as AxumPath, State},
    http::StatusCode,
    response::IntoResponse,
};
use clipforge_core::CoreError;
use clipforge_media::FfmpegMedia;
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::Row;
use uuid::Uuid;
use zip::ZipArchive;
use zip::write::SimpleFileOptions;

use crate::{ApiError, AppState};

const PACK_FORMAT: &str = "clipforge-project-pack";
const PACK_VERSION: u32 = 1;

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

fn is_safe_entry_name(name: &str) -> bool {
    !name.is_empty()
        && !name.contains("..")
        && !name.starts_with('/')
        && !name.starts_with('\\')
        && !Path::new(name).is_absolute()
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
    if let Some(s) = motion
        .pointer("/clip_style/id")
        .and_then(|v| v.as_str())
    {
        if !s.is_empty() {
            ids.insert(s.to_string());
        }
    }
    ids
}

/// Ubah path absolut di edit_spec jadi basename; salin file eksternal ke `extra_files`.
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
        // Basename / relatif assets/sfx tetap.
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

    // Pastikan field file/url yang masih absolut di-normalisasi ke basename.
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
                    continue; // skip _thumbs / _meta
                }
                stack.push(path);
                continue;
            }
            let rel = path.strip_prefix(dir).unwrap_or(&path);
            let name = format!("{prefix}/{}", rel.to_string_lossy().replace('\\', "/"));
            if !is_safe_entry_name(&name) {
                continue;
            }
            let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
            zip.start_file(name, opts).map_err(|e| e.to_string())?;
            zip.write_all(&bytes).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// GET /api/v1/sources/{id}/pack — unduh ZIP config proyek.
pub async fn export_source_pack_handler(
    State(state): State<Arc<AppState>>,
    AxumPath(source_id): AxumPath<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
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
        clips_json.push(json!({
            "original_id": clip_id,
            "start_s": r.get::<f64, _>("start_s"),
            "end_s": r.get::<f64, _>("end_s"),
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
        }));
    }

    let styles_dir = state.config.work_dir.join("styles");
    let mut styles_json = Vec::new();
    let mut style_files: Vec<(String, Vec<u8>)> = Vec::new();
    for id in &style_ids {
        let path = styles_dir.join(format!("{id}.json"));
        if path.is_file() {
            let bytes = std::fs::read(&path).map_err(core)?;
            if let Ok(v) = serde_json::from_slice::<Value>(&bytes) {
                styles_json.push(v);
            }
            style_files.push((format!("styles/{id}.json"), bytes));
        }
    }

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
        },
        "clips": clips_json,
        "transcript": transcript,
        "styles": styles_json,
    });

    let manifest_bytes = serde_json::to_vec_pretty(&manifest).map_err(core)?;
    let work_dir = state.config.work_dir.clone();
    let clip_ids: Vec<Uuid> = clip_rows.iter().map(|r| r.get("id")).collect();

    let zip_bytes = tokio::task::spawn_blocking(move || -> Result<Vec<u8>, String> {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            zip.start_file("manifest.json", opts)
                .map_err(|e| e.to_string())?;
            zip.write_all(&manifest_bytes).map_err(|e| e.to_string())?;

            for (name, bytes) in style_files {
                zip.start_file(&name, opts).map_err(|e| e.to_string())?;
                zip.write_all(&bytes).map_err(|e| e.to_string())?;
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
                let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
                zip.start_file(&entry, opts).map_err(|e| e.to_string())?;
                zip.write_all(&bytes).map_err(|e| e.to_string())?;
            }

            zip.finish().map_err(|e| e.to_string())?;
        }
        Ok(cursor.into_inner())
    })
    .await
    .map_err(|e| core(e))?
    .map_err(core)?;

    let safe_name = file_name_of(&src_path)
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
    let download_name = format!(
        "clipforge_{}.zip",
        if safe_name.is_empty() {
            source_id.to_string()
        } else {
            safe_name
        }
    );

    Ok((
        [
            (axum::http::header::CONTENT_TYPE, "application/zip".to_string()),
            (
                axum::http::header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{download_name}\""),
            ),
        ],
        zip_bytes,
    ))
}

#[derive(Deserialize)]
pub struct ImportPackRequest {
    /// Path ZIP pack di disk lokal.
    pub zip_path: String,
    /// Path video sumber di disk lokal (bukan URL).
    pub video_path: String,
}

/// POST /api/v1/packs/import — buat proyek baru dari video + ZIP config.
pub async fn import_pack_handler(
    State(state): State<Arc<AppState>>,
    Json(req): Json<ImportPackRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let zip_path = PathBuf::from(req.zip_path.trim().trim_matches('"'));
    let video_path = PathBuf::from(req.video_path.trim().trim_matches('"'));

    if !zip_path.is_file() {
        return Err(validation(format!(
            "File ZIP tidak ditemukan: {}",
            zip_path.display()
        )));
    }
    if !video_path.is_file() {
        return Err(validation(format!(
            "File video tidak ditemukan: {}",
            video_path.display()
        )));
    }

    let zip_bytes = tokio::fs::read(&zip_path).await.map_err(core)?;
    let manifest = tokio::task::spawn_blocking(move || -> Result<(Value, Vec<(String, Vec<u8>)>), String> {
        let cursor = Cursor::new(zip_bytes);
        let mut archive = ZipArchive::new(cursor).map_err(|e| e.to_string())?;
        let mut files = Vec::new();
        let mut manifest_raw = None;
        for i in 0..archive.len() {
            let mut file = archive.by_index(i).map_err(|e| e.to_string())?;
            let name = file.name().to_string();
            if !is_safe_entry_name(&name) || name.ends_with('/') {
                continue;
            }
            let mut buf = Vec::new();
            file.read_to_end(&mut buf).map_err(|e| e.to_string())?;
            if name == "manifest.json" {
                manifest_raw = Some(buf);
            } else {
                files.push((name, buf));
            }
        }
        let raw = manifest_raw.ok_or_else(|| "manifest.json tidak ada di ZIP".to_string())?;
        let manifest: Value =
            serde_json::from_slice(&raw).map_err(|e| format!("manifest.json rusak: {e}"))?;
        Ok((manifest, files))
    })
    .await
    .map_err(|e| core(e))?
    .map_err(validation)?;

    let (manifest, files) = manifest;
    let format = manifest.get("format").and_then(|v| v.as_str()).unwrap_or("");
    let version = manifest.get("version").and_then(|v| v.as_u64()).unwrap_or(0);
    if format != PACK_FORMAT {
        return Err(validation(format!(
            "Bukan ClipForge project pack (format={format})"
        )));
    }
    if version != PACK_VERSION as u64 {
        return Err(validation(format!(
            "Versi pack tidak didukung: {version} (butuh {PACK_VERSION})"
        )));
    }

    let duration_s = FfmpegMedia::probe_duration(&video_path)
        .await
        .map_err(|e| validation(format!("Gagal membaca video: {e}")))?;
    if duration_s <= 0.0 {
        return Err(validation("Durasi video tidak valid"));
    }

    let options = manifest
        .pointer("/source/options")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let video_path_str = video_path.to_string_lossy().to_string();

    // SHA unik agar tidak bentrok dengan sumber lama yang sama path-nya.
    let mut hash_bytes = Uuid::new_v4().as_bytes().to_vec();
    hash_bytes.resize(32, 0);
    for (i, b) in video_path_str.as_bytes().iter().enumerate() {
        hash_bytes[i % 32] ^= b;
    }

    let mut tx = state.pool.begin().await.map_err(core)?;

    let source_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO sources (path, sha256, options, status, duration_s, rights_confirmed_at, created_at)
        VALUES ($1, $2, $3, 'ready', $4::numeric, now(), now())
        RETURNING id
        "#,
    )
    .bind(&video_path_str)
    .bind(&hash_bytes)
    .bind(&options)
    .bind(duration_s)
    .fetch_one(&mut *tx)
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
    let mut clip_payloads: Vec<(Uuid, Uuid, Value)> = Vec::new(); // (old, new, clip_json)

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
        // motion_spec juga bisa memuat path/url dengan clip id lama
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
        }));
    }

    tx.commit().await.map_err(core)?;

    // Tulis media + styles ke disk (setelah commit agar UUID klip pasti ada).
    let media_root = state.config.work_dir.join("media");
    let styles_root = state.config.work_dir.join("styles");
    tokio::fs::create_dir_all(&styles_root).await.map_err(core)?;

    for (name, bytes) in &files {
        if let Some(rest) = name.strip_prefix("styles/") {
            if rest.is_empty() || rest.contains("..") || rest.contains('/') || rest.contains('\\')
            {
                continue;
            }
            let dest = styles_root.join(rest);
            tokio::fs::write(&dest, bytes).await.map_err(core)?;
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
            let Some(new_id) = id_map.get(old_clip) else {
                continue;
            };
            let dir = media_root.join(new_id);
            tokio::fs::create_dir_all(&dir).await.map_err(core)?;
            tokio::fs::write(dir.join(file_name), bytes)
                .await
                .map_err(core)?;
        }
    }

    info_imported(source_id, imported_clips.len());

    Ok((
        StatusCode::CREATED,
        Json(json!({
            "source_id": source_id,
            "clips": imported_clips,
            "clip_count": imported_clips.len(),
            "status": "ready",
        })),
    ))
}

fn info_imported(source_id: Uuid, n: usize) {
    tracing::info!("Imported project pack → source {source_id} ({n} clips)");
}
