//! Media pengguna per klip (B-roll, foto, stiker): impor, upload clipboard, stok Pexels/Pixabay,
//! potong latar (rembg di sidecar), dan rekomendasi slot B-roll AI.

use std::path::{Path as FsPath, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axum::{
    Json,
    body::Bytes,
    extract::{Path, Query, State},
    http::StatusCode,
};
use clipforge_media::FfmpegMedia;
use keyring::Entry;
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::Row;
use tokio::process::Command;
use uuid::Uuid;

use crate::AppState;

type ApiError = (StatusCode, Json<Value>);

const VIDEO_EXT: &[&str] = &["mp4", "mov", "m4v", "webm", "mkv", "gif"];
const IMAGE_EXT: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp"];
const MAX_DOWNLOAD_BYTES: u64 = 400 * 1024 * 1024;
const THUMBS: &str = "_thumbs";
const META: &str = "_meta";
const KEYRING_SERVICE: &str = "clipforge";

fn err(code: StatusCode, msg: impl Into<String>) -> ApiError {
    (code, Json(json!({ "error": msg.into() })))
}

fn internal(e: impl std::fmt::Display) -> ApiError {
    err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
}

fn media_dir(state: &AppState, clip: Uuid) -> PathBuf {
    state.config.work_dir.join("media").join(clip.to_string())
}

async fn clip_range(state: &AppState, clip: Uuid) -> Result<(f64, f64), ApiError> {
    let row = sqlx::query("SELECT start_s::float8 AS s, end_s::float8 AS e FROM clips WHERE id = $1")
        .bind(clip)
        .fetch_optional(&state.pool)
        .await
        .map_err(internal)?
        .ok_or_else(|| err(StatusCode::NOT_FOUND, "Klip tidak ditemukan"))?;
    Ok((row.get("s"), row.get("e")))
}

fn ext_of(name: &str) -> String {
    FsPath::new(name).extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase()
}

fn kind_of(name: &str) -> Option<&'static str> {
    let e = ext_of(name);
    if VIDEO_EXT.contains(&e.as_str()) {
        Some("video")
    } else if IMAGE_EXT.contains(&e.as_str()) {
        Some("image")
    } else {
        None
    }
}

/// Nama file aman (huruf/angka/-/_), tidak diawali `_` (dipakai folder internal), unik di folder.
fn safe_name(dir: &FsPath, raw: &str) -> String {
    let ext = ext_of(raw);
    let stem = FsPath::new(raw).file_stem().and_then(|s| s.to_str()).unwrap_or("media");
    let mut clean: String = stem
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c.to_ascii_lowercase() } else { '_' })
        .collect::<String>()
        .trim_matches('_')
        .chars()
        .take(48)
        .collect();
    if clean.is_empty() {
        clean = "media".into();
    }
    let mut name = format!("{clean}.{ext}");
    let mut n = 2;
    while dir.join(&name).exists() {
        name = format!("{clean}-{n}.{ext}");
        n += 1;
    }
    name
}

/// Nama file dari URL/klien: hanya nama polos di dalam folder media.
fn checked_file(name: &str) -> Result<&str, ApiError> {
    if name.is_empty() || name.starts_with('_') || name.contains(['/', '\\']) || name.contains("..") || kind_of(name).is_none() {
        return Err(err(StatusCode::BAD_REQUEST, "Nama file media tidak valid"));
    }
    Ok(name)
}

async fn make_thumb(path: &FsPath, thumb: &FsPath, is_video: bool) {
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y"]);
    if is_video {
        cmd.args(["-ss", "0.5"]);
    }
    cmd.arg("-i").arg(path).args(["-frames:v", "1", "-vf", "scale=320:-2"]).arg(thumb);
    let ok = cmd.status().await.map(|s| s.success()).unwrap_or(false);
    if !ok && is_video {
        // Video lebih pendek dari 0.5 detik
        let _ = Command::new("ffmpeg")
            .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-i"])
            .arg(path)
            .args(["-frames:v", "1", "-vf", "scale=320:-2"])
            .arg(thumb)
            .status()
            .await;
    }
}

/// Probe + thumbnail + metadata sumber; ditulis ke `_meta/{name}.json`.
async fn register(dir: &FsPath, name: &str, source: Value) -> Value {
    let path = dir.join(name);
    let kind = kind_of(name).unwrap_or("image");
    let is_video = kind == "video";
    let duration_ms = if is_video {
        FfmpegMedia::probe_duration(&path).await.map(|d| (d * 1000.0).round() as u64).unwrap_or(0)
    } else {
        0
    };
    let (width, height) = FfmpegMedia::probe_dimensions(&path).await.unwrap_or((0, 0));
    let _ = tokio::fs::create_dir_all(dir.join(THUMBS)).await;
    let _ = tokio::fs::create_dir_all(dir.join(META)).await;
    make_thumb(&path, &dir.join(THUMBS).join(format!("{name}.png")), is_video).await;
    let meta = json!({
        "kind": kind,
        "duration_ms": duration_ms,
        "width": width,
        "height": height,
        "alpha": ext_of(name) == "png" || ext_of(name) == "webp",
        "source": source,
        "created_at": chrono::Utc::now().to_rfc3339(),
    });
    let _ = tokio::fs::write(dir.join(META).join(format!("{name}.json")), meta.to_string()).await;
    meta
}

fn item_json(clip: Uuid, dir: &FsPath, name: &str, meta: &Value) -> Value {
    let size = std::fs::metadata(dir.join(name)).map(|m| m.len()).unwrap_or(0);
    let base = format!("/workspace/media/{clip}");
    json!({
        "name": name,
        "kind": meta.get("kind").cloned().unwrap_or(json!("image")),
        "duration_ms": meta.get("duration_ms").cloned().unwrap_or(json!(0)),
        "width": meta.get("width").cloned().unwrap_or(json!(0)),
        "height": meta.get("height").cloned().unwrap_or(json!(0)),
        "alpha": meta.get("alpha").cloned().unwrap_or(json!(false)),
        "source": meta.get("source").cloned().unwrap_or(Value::Null),
        "size": size,
        "url": format!("{base}/{name}"),
        "thumb_url": format!("{base}/{THUMBS}/{name}.png"),
    })
}

async fn item_for(clip: Uuid, dir: &FsPath, name: &str) -> Value {
    let meta_path = dir.join(META).join(format!("{name}.json"));
    let meta = match tokio::fs::read(&meta_path).await.ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) {
        Some(m) => m,
        None => register(dir, name, Value::Null).await,
    };
    item_json(clip, dir, name, &meta)
}

pub async fn list_media_handler(
    State(state): State<Arc<AppState>>,
    Path(clip): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    clip_range(&state, clip).await?;
    let dir = media_dir(&state, clip);
    let mut names: Vec<(std::time::SystemTime, String)> = Vec::new();
    if let Ok(mut rd) = tokio::fs::read_dir(&dir).await {
        while let Ok(Some(e)) = rd.next_entry().await {
            let name = e.file_name().to_string_lossy().to_string();
            let is_file = e.file_type().await.map(|t| t.is_file()).unwrap_or(false);
            if is_file && !name.starts_with('_') && kind_of(&name).is_some() {
                let modified = e.metadata().await.and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
                names.push((modified, name));
            }
        }
    }
    names.sort_by_key(|n| std::cmp::Reverse(n.0));
    let mut items = Vec::new();
    for (_, n) in names {
        items.push(item_for(clip, &dir, &n).await);
    }
    Ok(Json(json!({ "items": items })))
}

#[derive(Deserialize)]
pub struct ImportRequest {
    /// Path file lokal (dari file picker / drag & drop).
    pub paths: Vec<String>,
}

pub async fn import_media_handler(
    State(state): State<Arc<AppState>>,
    Path(clip): Path<Uuid>,
    Json(req): Json<ImportRequest>,
) -> Result<Json<Value>, ApiError> {
    clip_range(&state, clip).await?;
    let dir = media_dir(&state, clip);
    tokio::fs::create_dir_all(&dir).await.map_err(internal)?;
    let mut items = Vec::new();
    let mut skipped = Vec::new();
    for raw in req.paths.iter().take(50) {
        let src = PathBuf::from(raw.trim().trim_matches('"'));
        let file_name = src.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string();
        if !src.is_file() || kind_of(&file_name).is_none() {
            skipped.push(raw.clone());
            continue;
        }
        let name = safe_name(&dir, &file_name);
        tokio::fs::copy(&src, dir.join(&name)).await.map_err(internal)?;
        let meta = register(&dir, &name, json!({ "provider": "local", "original": file_name })).await;
        items.push(item_json(clip, &dir, &name, &meta));
    }
    if items.is_empty() && !skipped.is_empty() {
        return Err(err(StatusCode::BAD_REQUEST, "Format tidak didukung. Pakai video (mp4/mov/webm) atau foto (png/jpg/webp)."));
    }
    Ok(Json(json!({ "items": items, "skipped": skipped })))
}

#[derive(Deserialize)]
pub struct UploadQuery {
    pub name: String,
}

/// Upload byte mentah (gambar dari clipboard Ctrl+V).
pub async fn upload_media_handler(
    State(state): State<Arc<AppState>>,
    Path(clip): Path<Uuid>,
    Query(q): Query<UploadQuery>,
    body: Bytes,
) -> Result<Json<Value>, ApiError> {
    clip_range(&state, clip).await?;
    if body.is_empty() {
        return Err(err(StatusCode::BAD_REQUEST, "Data kosong"));
    }
    if kind_of(&q.name).is_none() {
        return Err(err(StatusCode::BAD_REQUEST, "Ekstensi file tidak didukung"));
    }
    let dir = media_dir(&state, clip);
    tokio::fs::create_dir_all(&dir).await.map_err(internal)?;
    let name = safe_name(&dir, &q.name);
    tokio::fs::write(dir.join(&name), &body).await.map_err(internal)?;
    let meta = register(&dir, &name, json!({ "provider": "clipboard" })).await;
    Ok(Json(json!({ "item": item_json(clip, &dir, &name, &meta) })))
}

pub async fn delete_media_handler(
    State(state): State<Arc<AppState>>,
    Path((clip, name)): Path<(Uuid, String)>,
) -> Result<Json<Value>, ApiError> {
    let name = checked_file(&name)?;
    let dir = media_dir(&state, clip);
    let _ = tokio::fs::remove_file(dir.join(name)).await;
    let _ = tokio::fs::remove_file(dir.join(THUMBS).join(format!("{name}.png"))).await;
    let _ = tokio::fs::remove_file(dir.join(META).join(format!("{name}.json"))).await;
    Ok(Json(json!({ "deleted": name })))
}

#[derive(Deserialize, Default)]
pub struct CutoutRequest {
    /// Detik frame yang dipotong bila media berupa video.
    #[serde(default)]
    pub at_s: Option<f64>,
}

/// Potong latar menjadi stiker PNG transparan lewat sidecar (rembg).
pub async fn cutout_media_handler(
    State(state): State<Arc<AppState>>,
    Path((clip, name)): Path<(Uuid, String)>,
    body: Option<Json<CutoutRequest>>,
) -> Result<Json<Value>, ApiError> {
    let name = checked_file(&name)?.to_string();
    let dir = media_dir(&state, clip);
    let src = dir.join(&name);
    if !src.is_file() {
        return Err(err(StatusCode::NOT_FOUND, "Media tidak ditemukan"));
    }
    let stem = FsPath::new(&name).file_stem().and_then(|s| s.to_str()).unwrap_or("media").to_string();
    let mut input = src.clone();
    let mut frame_tmp = None;
    if kind_of(&name) == Some("video") {
        let at = body.as_ref().and_then(|b| b.at_s).unwrap_or(0.5).max(0.0);
        let tmp = dir.join(THUMBS).join(format!("{stem}_frame.png"));
        let _ = tokio::fs::create_dir_all(dir.join(THUMBS)).await;
        let ok = Command::new("ffmpeg")
            .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-ss", &format!("{at:.3}"), "-i"])
            .arg(&src)
            .args(["-frames:v", "1"])
            .arg(&tmp)
            .status()
            .await
            .map(|s| s.success())
            .unwrap_or(false);
        if !ok {
            return Err(internal("Gagal mengambil frame video"));
        }
        input = tmp.clone();
        frame_tmp = Some(tmp);
    }
    let out_name = safe_name(&dir, &format!("{stem}_stiker.png"));
    let out = dir.join(&out_name);
    let client = reqwest::Client::builder().timeout(Duration::from_secs(300)).build().map_err(internal)?;
    if state.config.remote_worker {
        // Mode kedua: unggah gambar/frame, unduh PNG stiker ke `out`.
        let remote = clipforge_pipeline::remote_worker::post_remote_file(
            &client,
            &state.config,
            "remove-bg",
            &input,
            &[],
            Duration::from_secs(600),
        )
        .await;
        if let Some(t) = frame_tmp {
            let _ = tokio::fs::remove_file(t).await;
        }
        let body = remote.map_err(|e| err(StatusCode::BAD_GATEWAY, format!("Potong latar gagal: {e}")))?;
        let paths = clipforge_pipeline::remote_worker::result_file_paths(&body);
        let Some(first) = paths.first() else {
            return Err(err(
                StatusCode::BAD_GATEWAY,
                "Worker Colab tidak menyertakan file hasil potong latar".to_string(),
            ));
        };
        clipforge_pipeline::remote_worker::download_remote_file(&client, &state.config, first, &out)
            .await
            .map_err(|e| err(StatusCode::BAD_GATEWAY, format!("Potong latar gagal: {e}")))?;
    } else {
        let resp = client
            .post(format!("{}/v1/remove-bg", state.config.sidecar_url.trim_end_matches('/')))
            .header("X-Sidecar-Token", &state.config.sidecar_token)
            .json(&json!({ "input_path": input, "output_path": out }))
            .send()
            .await
            .map_err(|e| err(StatusCode::BAD_GATEWAY, format!("Sidecar tidak merespons: {e}")))?;
        if let Some(t) = frame_tmp {
            let _ = tokio::fs::remove_file(t).await;
        }
        if !resp.status().is_success() {
            let status = resp.status();
            let detail = resp
                .json::<Value>()
                .await
                .ok()
                .and_then(|v| v.get("detail").and_then(|d| d.as_str()).map(String::from))
                .unwrap_or_else(|| status.to_string());
            return Err(err(StatusCode::BAD_GATEWAY, format!("Potong latar gagal: {detail}")));
        }
    }
    let meta = register(&dir, &out_name, json!({ "provider": "cutout", "from": name })).await;
    Ok(Json(json!({ "item": item_json(clip, &dir, &out_name, &meta) })))
}

// ---------------------------------------------------------------------------
// Stok Pexels / Pixabay
// ---------------------------------------------------------------------------

fn stock_key(provider: &str) -> Option<String> {
    let user = format!("{provider}_api_key");
    if let Some(k) = Entry::new(KEYRING_SERVICE, &user)
        .ok()
        .and_then(|e| e.get_password().ok())
        .map(|k| k.trim().to_string())
        .filter(|k| !k.is_empty())
    {
        return Some(k);
    }
    std::env::var(format!("{}_API_KEY", provider.to_ascii_uppercase()))
        .ok()
        .filter(|k| !k.trim().is_empty())
}

pub async fn stock_status_handler() -> Json<Value> {
    Json(json!({
        "pexels": stock_key("pexels").is_some(),
        "pixabay": stock_key("pixabay").is_some(),
    }))
}

#[derive(Deserialize)]
pub struct StockKeysRequest {
    pub pexels: Option<String>,
    pub pixabay: Option<String>,
}

/// Simpan key stok ke Windows Credential Manager; string kosong = hapus.
pub async fn save_stock_keys_handler(Json(req): Json<StockKeysRequest>) -> Result<Json<Value>, ApiError> {
    for (provider, key) in [("pexels", req.pexels), ("pixabay", req.pixabay)] {
        let Some(key) = key else { continue };
        let entry = Entry::new(KEYRING_SERVICE, &format!("{provider}_api_key")).map_err(internal)?;
        if key.trim().is_empty() {
            let _ = entry.delete_credential();
        } else {
            entry.set_password(key.trim()).map_err(internal)?;
        }
    }
    Ok(stock_status_handler().await)
}

#[derive(Deserialize)]
pub struct StockSearchQuery {
    pub q: String,
    #[serde(default = "default_kind")]
    pub kind: String,
    #[serde(default)]
    pub page: Option<u32>,
}

fn default_kind() -> String {
    "video".into()
}

fn http() -> Result<reqwest::Client, ApiError> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent("ClipForge/1.0")
        .build()
        .map_err(internal)
}

/// File video Pexels terbaik yang sisi panjangnya tidak lebih dari 1920 px.
fn pexels_best_file(files: &[Value]) -> Option<(String, u64, u64)> {
    files
        .iter()
        .filter(|f| f.get("file_type").and_then(|t| t.as_str()) == Some("video/mp4"))
        .filter_map(|f| {
            let w = f.get("width")?.as_u64()?;
            let h = f.get("height")?.as_u64()?;
            Some((f.get("link")?.as_str()?.to_string(), w, h))
        })
        .filter(|(_, w, h)| (*w).max(*h) <= 1920)
        .max_by_key(|(_, w, h)| w * h)
}

async fn search_pexels(client: &reqwest::Client, key: &str, q: &str, video: bool, page: u32) -> Result<Vec<Value>, String> {
    let url = if video { "https://api.pexels.com/videos/search" } else { "https://api.pexels.com/v1/search" };
    let page_s = page.to_string();
    let v: Value = client
        .get(url)
        .header("Authorization", key)
        .query(&[("query", q), ("per_page", "15"), ("page", page_s.as_str()), ("orientation", "portrait")])
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    if video {
        for it in v.get("videos").and_then(|x| x.as_array()).into_iter().flatten() {
            let Some((link, w, h)) = it.get("video_files").and_then(|f| f.as_array()).and_then(|f| pexels_best_file(f)) else {
                continue;
            };
            out.push(json!({
                "provider": "pexels",
                "id": format!("pexels-v{}", it.get("id").and_then(|i| i.as_u64()).unwrap_or(0)),
                "kind": "video",
                "thumb": it.get("image"),
                "download_url": link,
                "width": w,
                "height": h,
                "duration_ms": it.get("duration").and_then(|d| d.as_u64()).unwrap_or(0) * 1000,
                "author": it.pointer("/user/name"),
                "page_url": it.get("url"),
            }));
        }
    } else {
        for it in v.get("photos").and_then(|x| x.as_array()).into_iter().flatten() {
            out.push(json!({
                "provider": "pexels",
                "id": format!("pexels-p{}", it.get("id").and_then(|i| i.as_u64()).unwrap_or(0)),
                "kind": "image",
                "thumb": it.pointer("/src/medium"),
                "download_url": it.pointer("/src/large2x"),
                "width": it.get("width"),
                "height": it.get("height"),
                "duration_ms": 0,
                "author": it.get("photographer"),
                "page_url": it.get("url"),
            }));
        }
    }
    Ok(out)
}

async fn search_pixabay(client: &reqwest::Client, key: &str, q: &str, video: bool, page: u32) -> Result<Vec<Value>, String> {
    let url = if video { "https://pixabay.com/api/videos/" } else { "https://pixabay.com/api/" };
    let page_s = page.to_string();
    let mut params = vec![("key", key), ("q", q), ("per_page", "15"), ("page", page_s.as_str()), ("safesearch", "true")];
    if !video {
        params.push(("image_type", "photo"));
    }
    let v: Value = client
        .get(url)
        .query(&params)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for it in v.get("hits").and_then(|x| x.as_array()).into_iter().flatten() {
        let id = it.get("id").and_then(|i| i.as_u64()).unwrap_or(0);
        if video {
            let pick = ["large", "medium", "small"].iter().find_map(|k| {
                let f = it.pointer(&format!("/videos/{k}"))?;
                let w = f.get("width")?.as_u64()?;
                let link = f.get("url")?.as_str()?;
                (w > 0 && w <= 1920 && !link.is_empty()).then(|| (f.clone(), link.to_string()))
            });
            let Some((f, link)) = pick else { continue };
            out.push(json!({
                "provider": "pixabay",
                "id": format!("pixabay-v{id}"),
                "kind": "video",
                "thumb": f.get("thumbnail").or_else(|| it.pointer("/videos/tiny/thumbnail")),
                "download_url": link,
                "width": f.get("width"),
                "height": f.get("height"),
                "duration_ms": it.get("duration").and_then(|d| d.as_u64()).unwrap_or(0) * 1000,
                "author": it.get("user"),
                "page_url": it.get("pageURL"),
            }));
        } else {
            out.push(json!({
                "provider": "pixabay",
                "id": format!("pixabay-p{id}"),
                "kind": "image",
                "thumb": it.get("webformatURL").or_else(|| it.get("previewURL")),
                "download_url": it.get("largeImageURL"),
                "width": it.get("imageWidth"),
                "height": it.get("imageHeight"),
                "duration_ms": 0,
                "author": it.get("user"),
                "page_url": it.get("pageURL"),
            }));
        }
    }
    Ok(out)
}

/// Cari stok di Pexels & Pixabay (yang punya key), hasil diselang-seling.
pub async fn stock_search_handler(Query(q): Query<StockSearchQuery>) -> Result<Json<Value>, ApiError> {
    let query = q.q.trim();
    if query.is_empty() {
        return Err(err(StatusCode::BAD_REQUEST, "Kata kunci kosong"));
    }
    let video = q.kind != "photo" && q.kind != "image";
    let page = q.page.unwrap_or(1).clamp(1, 20);
    let (pexels, pixabay) = (stock_key("pexels"), stock_key("pixabay"));
    if pexels.is_none() && pixabay.is_none() {
        return Err(err(
            StatusCode::PRECONDITION_FAILED,
            "Belum ada API key stok. Isi key Pexels atau Pixabay (gratis) di Pengaturan.",
        ));
    }
    let client = http()?;
    let (a, b) = tokio::join!(
        async {
            match &pexels {
                Some(k) => search_pexels(&client, k, query, video, page).await,
                None => Ok(Vec::new()),
            }
        },
        async {
            match &pixabay {
                Some(k) => search_pixabay(&client, k, query, video, page).await,
                None => Ok(Vec::new()),
            }
        }
    );
    let mut errors = Vec::new();
    let a = a.unwrap_or_else(|e| {
        errors.push(format!("Pexels: {e}"));
        Vec::new()
    });
    let b = b.unwrap_or_else(|e| {
        errors.push(format!("Pixabay: {e}"));
        Vec::new()
    });
    let mut results = Vec::with_capacity(a.len() + b.len());
    let (mut ia, mut ib) = (a.into_iter(), b.into_iter());
    loop {
        let (x, y) = (ia.next(), ib.next());
        if x.is_none() && y.is_none() {
            break;
        }
        results.extend(x);
        results.extend(y);
    }
    Ok(Json(json!({ "results": results, "errors": errors })))
}

#[derive(Deserialize)]
pub struct StockDownloadRequest {
    pub download_url: String,
    pub kind: String,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub page_url: Option<String>,
    /// Dasar nama file, mis. kata kunci pencarian.
    #[serde(default)]
    pub name_hint: Option<String>,
}

fn allowed_stock_host(url: &reqwest::Url) -> bool {
    url.scheme() == "https"
        && url.host_str().is_some_and(|h| {
            ["pexels.com", "pixabay.com"].iter().any(|d| h == *d || h.ends_with(&format!(".{d}")))
        })
}

/// Unduh hasil stok ke folder media klip.
pub async fn stock_download_handler(
    State(state): State<Arc<AppState>>,
    Path(clip): Path<Uuid>,
    Json(req): Json<StockDownloadRequest>,
) -> Result<Json<Value>, ApiError> {
    clip_range(&state, clip).await?;
    let url = reqwest::Url::parse(req.download_url.trim()).map_err(|_| err(StatusCode::BAD_REQUEST, "URL tidak valid"))?;
    if !allowed_stock_host(&url) {
        return Err(err(StatusCode::BAD_REQUEST, "Hanya URL Pexels/Pixabay yang diizinkan"));
    }
    let video = req.kind == "video";
    let ext = {
        let e = ext_of(url.path());
        let list = if video { VIDEO_EXT } else { IMAGE_EXT };
        if list.contains(&e.as_str()) { e } else if video { "mp4".into() } else { "jpg".into() }
    };
    let dir = media_dir(&state, clip);
    tokio::fs::create_dir_all(&dir).await.map_err(internal)?;
    let hint = req.name_hint.as_deref().filter(|h| !h.trim().is_empty()).unwrap_or("stok");
    let name = safe_name(&dir, &format!("{hint}.{ext}"));
    let tmp = dir.join(format!("_{name}.part"));

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(600))
        .user_agent("ClipForge/1.0")
        .build()
        .map_err(internal)?;
    let mut resp = client
        .get(url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| err(StatusCode::BAD_GATEWAY, format!("Unduh gagal: {e}")))?;
    let mut file = tokio::fs::File::create(&tmp).await.map_err(internal)?;
    let mut total: u64 = 0;
    use tokio::io::AsyncWriteExt;
    loop {
        match resp.chunk().await {
            Ok(Some(chunk)) => {
                total += chunk.len() as u64;
                if total > MAX_DOWNLOAD_BYTES {
                    drop(file);
                    let _ = tokio::fs::remove_file(&tmp).await;
                    return Err(err(StatusCode::BAD_REQUEST, "File stok terlalu besar (>400 MB)"));
                }
                file.write_all(&chunk).await.map_err(internal)?;
            }
            Ok(None) => break,
            Err(e) => {
                drop(file);
                let _ = tokio::fs::remove_file(&tmp).await;
                return Err(err(StatusCode::BAD_GATEWAY, format!("Unduh terputus: {e}")));
            }
        }
    }
    file.flush().await.map_err(internal)?;
    drop(file);
    tokio::fs::rename(&tmp, dir.join(&name)).await.map_err(internal)?;
    let meta = register(
        &dir,
        &name,
        json!({ "provider": req.provider, "id": req.id, "author": req.author, "page_url": req.page_url }),
    )
    .await;
    Ok(Json(json!({ "item": item_json(clip, &dir, &name, &meta) })))
}

// ---------------------------------------------------------------------------
// Rekomendasi B-roll AI
// ---------------------------------------------------------------------------

#[derive(Deserialize, Default)]
pub struct SuggestRequest {
    /// Angka berbeda = minta rekomendasi baru (lewati cache).
    #[serde(default)]
    pub variant: u32,
    /// Template gaya (ae_finance_monitor, dll.) — menyesuaikan jenis slot kosong.
    #[serde(default)]
    pub style_id: Option<String>,
}

/// Slot aset kosong untuk klip; waktu absolut (ms sumber). User mengisi file sendiri.
pub async fn broll_suggest_handler(
    State(state): State<Arc<AppState>>,
    Path(clip): Path<Uuid>,
    body: Option<Json<SuggestRequest>>,
) -> Result<Json<Value>, ApiError> {
    let (start_s, end_s) = clip_range(&state, clip).await?;
    crate::ai::refresh_ai_settings(&state).await?;
    let rows = sqlx::query(
        r#"
        SELECT tw.word, tw.start_s::float8 AS start_s, tw.end_s::float8 AS end_s
        FROM transcript_words tw
        JOIN clips c ON c.source_id = tw.source_id
        WHERE c.id = $1 AND tw.start_s >= c.start_s AND tw.end_s <= c.end_s
        ORDER BY tw.start_s, tw.idx
        "#,
    )
    .bind(clip)
    .fetch_all(&state.pool)
    .await
    .map_err(internal)?;
    let words: Vec<clipforge_motion::resolve::WordTimestamp> = rows
        .iter()
        .map(|r| {
            let s: f64 = r.get("start_s");
            let e: f64 = r.get("end_s");
            clipforge_motion::resolve::WordTimestamp {
                word: r.get("word"),
                start_ms: ((s - start_s).max(0.0) * 1000.0).round() as u32,
                end_ms: ((e - start_s).max(0.0) * 1000.0).round() as u32,
            }
        })
        .collect();
    if words.len() < 8 {
        return Err(err(StatusCode::BAD_REQUEST, "Transkrip klip belum ada atau terlalu pendek"));
    }
    let clip_ms = ((end_s - start_s) * 1000.0).round() as u32;
    let body = body.map(|b| b.0).unwrap_or_default();
    let style_id = body.style_id.as_deref();
    let (slots, engine) = state
        .ai
        .director
        .suggest_broll_for_style(&words, clip_ms, body.variant, style_id)
        .await;
    let base = (start_s * 1000.0).round() as u64;
    let slots: Vec<Value> = slots
        .into_iter()
        .map(|s| {
            let mut v = serde_json::to_value(&s).unwrap_or_default();
            v["start_ms"] = json!(base + s.start_ms as u64);
            v["end_ms"] = json!(base + s.end_ms as u64);
            v["file"] = json!("");
            v["asset_kind"] = json!(s.kind);
            v["label"] = json!(format!(
                "AI · {} · {}",
                s.kind.to_uppercase(),
                if s.visual.is_empty() { s.query_en.clone() } else { s.visual.clone() }
            ));
            v
        })
        .collect();
    Ok(Json(json!({
        "slots": slots,
        "engine": engine,
        "style_id": style_id.unwrap_or(""),
        "note": "Slot kosong — generate/isi aset sesuai visual & generate_hint"
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_sanitized_and_unique() {
        let dir = std::env::temp_dir().join(format!("cf_media_test_{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(safe_name(&dir, "Otak Manusia (1).MP4"), "otak_manusia__1.mp4");
        assert_eq!(safe_name(&dir, "__x.png"), "x.png");
        std::fs::write(dir.join("x.png"), b"1").unwrap();
        assert_eq!(safe_name(&dir, "x.png"), "x-2.png");
        assert!(checked_file("../a.png").is_err());
        assert!(checked_file("_thumbs").is_err());
        assert!(checked_file("a.exe").is_err());
        assert!(checked_file("a.png").is_ok());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn only_stock_hosts_are_downloadable() {
        let ok = |u: &str| allowed_stock_host(&reqwest::Url::parse(u).unwrap());
        assert!(ok("https://videos.pexels.com/video-files/1/a.mp4"));
        assert!(ok("https://cdn.pixabay.com/video/x.mp4"));
        assert!(!ok("https://evilpexels.com/a.mp4"));
        assert!(!ok("http://images.pexels.com/a.jpg"));
        assert!(!ok("https://127.0.0.1/a.jpg"));
    }
}
