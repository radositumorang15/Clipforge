//! Klien worker Colab (mode kedua, docs/MODE2_COLAB.md).
//!
//! Wrapper API di Colab (di belakang Cloudflare tunnel, Bearer token =
//! CLIPFORGE_SIDECAR_TOKEN) mengekspos:
//!   GET  /health
//!   POST /v1/remote/transcribe|faces|person-matte|remove-bg|best_cover_frame
//!        (multipart: field `file` + field form lain diteruskan ke sidecar lokal)
//!   GET  /v1/remote/jobs/{id}
//!   GET  /v1/remote/files/{path}   (unduh file hasil: mask/stiker)
//!   /ollama/*                      (proxy Ollama, token sama)
//!
//! Modul ini hanya dipakai bila `config.remote_worker` aktif; mode manual
//! PC Windows tidak melewati kode ini sama sekali.

use clipforge_core::AppConfig;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn base(config: &AppConfig) -> &str {
    config.sidecar_url.trim_end_matches('/')
}

/// Pesan error seragam agar job queue bisa retry dan user tahu penyebabnya.
pub fn worker_unreachable(context: &str, detail: &str) -> String {
    format!(
        "Worker Colab tidak terjangkau saat {context}: {detail}. \
         Pastikan notebook Colab masih jalan dan URL tunnel di .env.mode2 terbaru, lalu job akan dicoba lagi."
    )
}

fn mime_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "wav" => "audio/wav",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        _ => "application/octet-stream",
    }
}

/// POST multipart satu file + field form ke `{SIDECAR_URL}/v1/remote/{endpoint}`.
/// Mengembalikan body JSON wrapper (untuk transcribe berisi `job_id`,
/// untuk endpoint sinkron berisi hasil sidecar apa adanya).
pub async fn post_remote_file(
    client: &reqwest::Client,
    config: &AppConfig,
    endpoint: &str,
    file: &Path,
    fields: &[(String, String)],
    timeout: Duration,
) -> Result<serde_json::Value, String> {
    let url = format!("{}/v1/remote/{}", base(config), endpoint);
    let part = reqwest::multipart::Part::file(file)
        .await
        .map_err(|e| format!("Gagal membaca file untuk diunggah ke worker Colab ({file:?}): {e}"))?
        .mime_str(mime_for(file))
        .map_err(|e| format!("Mime type tidak valid untuk {file:?}: {e}"))?;
    let mut form = reqwest::multipart::Form::new().part("file", part);
    for (k, v) in fields {
        form = form.text(k.clone(), v.clone());
    }
    let resp = client
        .post(&url)
        .bearer_auth(&config.sidecar_token)
        .header("X-Sidecar-Token", &config.sidecar_token)
        .timeout(timeout)
        .multipart(form)
        .send()
        .await
        .map_err(|e| worker_unreachable(&format!("mengunggah ke {endpoint}"), &e.to_string()))?;
    let status = resp.status();
    let body: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| worker_unreachable(&format!("membaca respons {endpoint}"), &e.to_string()))?;
    if !status.is_success() {
        return Err(format!(
            "Worker Colab menolak {endpoint} (HTTP {status}): {body}"
        ));
    }
    Ok(body)
}

/// URL polling job remote (transcribe).
pub fn remote_job_url(config: &AppConfig, job_id: &str) -> String {
    format!("{}/v1/remote/jobs/{}", base(config), job_id)
}

/// Kumpulkan path file hasil dari respons wrapper/sidecar secara toleran:
/// `files`/`result_files` (array string atau objek {path|name}),
/// `output_path` (satu file), atau `output_dir` + `frames`/`written` tidak
/// dipakai — wrapper wajib menyertakan daftar file untuk matte.
pub fn result_file_paths(body: &serde_json::Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for key in ["files", "result_files"] {
        if let Some(arr) = body.get(key).and_then(|v| v.as_array()) {
            for item in arr {
                if let Some(s) = item.as_str() {
                    out.push(s.to_string());
                } else if let Some(s) = item
                    .get("path")
                    .or_else(|| item.get("name"))
                    .and_then(|v| v.as_str())
                {
                    out.push(s.to_string());
                }
            }
        }
    }
    if out.is_empty() {
        if let Some(s) = body.get("output_path").and_then(|v| v.as_str()) {
            out.push(s.to_string());
        }
    }
    out
}

fn encode_path_segments(path: &str) -> String {
    // Path hasil dari wrapper bersifat relatif (mis. jobs/<id>/00000.pgm);
    // encode per segmen agar spasi/karakter khusus aman, '/' dipertahankan.
    path.trim_start_matches('/')
        .split('/')
        .map(|seg| {
            seg.bytes()
                .map(|b| match b {
                    b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                        (b as char).to_string()
                    }
                    _ => format!("%{b:02X}"),
                })
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// Unduh satu file hasil ke path lokal persis `dest`.
pub async fn download_remote_file(
    client: &reqwest::Client,
    config: &AppConfig,
    remote_path: &str,
    dest: &Path,
) -> Result<(), String> {
    let url = format!(
        "{}/v1/remote/files/{}",
        base(config),
        encode_path_segments(remote_path)
    );
    let resp = client
        .get(&url)
        .bearer_auth(&config.sidecar_token)
        .header("X-Sidecar-Token", &config.sidecar_token)
        .timeout(Duration::from_secs(600))
        .send()
        .await
        .map_err(|e| worker_unreachable("mengunduh hasil", &e.to_string()))?;
    if !resp.status().is_success() {
        return Err(format!(
            "Worker Colab gagal memberi file hasil {remote_path} (HTTP {})",
            resp.status()
        ));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| worker_unreachable("membaca file hasil", &e.to_string()))?;
    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| format!("Gagal membuat folder hasil {parent:?}: {e}"))?;
    }
    tokio::fs::write(dest, &bytes)
        .await
        .map_err(|e| format!("Gagal menulis file hasil {dest:?}: {e}"))
}

/// Unduh semua file hasil dari respons ke `out_dir` (nama file dipertahankan).
/// Mengembalikan daftar path lokal yang berhasil ditulis.
pub async fn download_result_files(
    client: &reqwest::Client,
    config: &AppConfig,
    body: &serde_json::Value,
    out_dir: &Path,
) -> Result<Vec<PathBuf>, String> {
    let paths = result_file_paths(body);
    if paths.is_empty() {
        return Err(
            "Worker Colab tidak menyertakan daftar file hasil (files/output_path) pada respons."
                .to_string(),
        );
    }
    tokio::fs::create_dir_all(out_dir)
        .await
        .map_err(|e| format!("Gagal membuat folder hasil {out_dir:?}: {e}"))?;
    let mut written = Vec::new();
    for remote in &paths {
        let name = Path::new(remote)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "hasil.bin".to_string());
        let dest = out_dir.join(name);
        download_remote_file(client, config, remote, &dest).await?;
        written.push(dest);
    }
    Ok(written)
}

/// Potong segmen video [start_s, end_s] ke file temporer (stream copy bila
/// bisa, fallback re-encode x264 sangat cepat) agar upload ke Colab kecil.
/// Mengembalikan path segmen; pemanggil menghapusnya setelah upload.
pub async fn extract_segment(
    video: &Path,
    start_s: f64,
    end_s: f64,
    tag: &str,
) -> Result<PathBuf, String> {
    let dur = (end_s - start_s).max(0.1);
    let out = std::env::temp_dir().join(format!(
        "clipforge_remote_{tag}_{}.mp4",
        uuid::Uuid::now_v7().simple()
    ));
    let run = |reencode: bool| {
        let mut cmd = tokio::process::Command::new("ffmpeg");
        cmd.args([
            "-nostdin",
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-ss",
            &format!("{start_s:.3}"),
            "-i",
        ])
        .arg(video)
        .args(["-t", &format!("{dur:.3}")]);
        if reencode {
            cmd.args(["-c:v", "libx264", "-preset", "veryfast", "-crf", "23", "-c:a", "aac"]);
        } else {
            cmd.args(["-c", "copy"]);
        }
        cmd.arg(&out).stdin(std::process::Stdio::null());
        cmd
    };
    let ok = run(false)
        .status()
        .await
        .map(|s| s.success())
        .unwrap_or(false)
        && tokio::fs::metadata(&out).await.map(|m| m.len() > 0).unwrap_or(false);
    if ok {
        return Ok(out);
    }
    let ok = run(true)
        .status()
        .await
        .map(|s| s.success())
        .unwrap_or(false);
    if ok {
        Ok(out)
    } else {
        Err(format!(
            "Gagal memotong segmen video {video:?} [{start_s:.1}–{end_s:.1}s] untuk worker Colab"
        ))
    }
}
