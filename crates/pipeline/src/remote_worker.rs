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
    let token = config.remote_sidecar_token()?;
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
        .bearer_auth(token)
        .header("X-Sidecar-Token", token)
        .timeout(timeout)
        .multipart(form)
        .send()
        .await
        .map_err(|e| worker_unreachable(&format!("mengunggah ke {endpoint}"), &e.to_string()))?;
    let status = resp.status();
    let raw = resp
        .text()
        .await
        .map_err(|e| worker_unreachable(&format!("membaca respons {endpoint}"), &e.to_string()))?;
    if !status.is_success() {
        let snippet: String = raw.chars().take(400).collect();
        if status.is_server_error() {
            return Err(worker_unreachable(
                &format!("memanggil {endpoint}"),
                &format!("HTTP {status}: {snippet}"),
            ));
        }
        return Err(format!(
            "Worker Colab menolak {endpoint} (HTTP {status}): {snippet}"
        ));
    }
    serde_json::from_str::<serde_json::Value>(&raw).map_err(|e| {
        let snippet: String = raw.chars().take(200).collect();
        worker_unreachable(
            &format!("membaca JSON respons {endpoint}"),
            &format!("{e} (body: {snippet})"),
        )
    })
}

/// URL polling job remote (transcribe).
pub fn remote_job_url(config: &AppConfig, job_id: &str) -> String {
    format!("{}/v1/remote/jobs/{}", base(config), job_id)
}

/// Kumpulkan path file hasil relatif dari respons wrapper Colab secara toleran:
/// prioritas 1: `download_path` (path relatif resmi wrapper untuk remove-bg / person-matte zip),
/// prioritas 2: `files` / `result_files` (array string atau objek {path|name}),
/// prioritas 3: `output_path` (fallback satu file).
pub fn result_file_paths(body: &serde_json::Value) -> Vec<String> {
    if let Some(s) = body
        .get("download_path")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return vec![s.to_string()];
    }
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
    if out.is_empty()
        && let Some(s) = body.get("output_path").and_then(|v| v.as_str())
    {
        out.push(s.to_string());
    }
    out
}

fn encode_path_segments(path: &str) -> String {
    // Path hasil dari wrapper bersifat relatif (mis. results/<id>/matte.zip);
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
    let token = config.remote_sidecar_token()?;
    let url = format!(
        "{}/v1/remote/files/{}",
        base(config),
        encode_path_segments(remote_path)
    );
    let resp = client
        .get(&url)
        .bearer_auth(token)
        .header("X-Sidecar-Token", token)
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

fn extract_zip_flat(zip_path: &Path, out_dir: &Path) -> Result<Vec<PathBuf>, String> {
    let file = std::fs::File::open(zip_path)
        .map_err(|e| format!("Gagal membuka arsip hasil {zip_path:?}: {e}"))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|e| format!("Arsip hasil dari worker Colab rusak ({zip_path:?}): {e}"))?;
    let mut extracted = Vec::new();
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("Gagal membaca entri zip #{i}: {e}"))?;
        if entry.is_dir() {
            continue;
        }
        // Proteksi zip-slip: tolak entri yang keluar dari folder tujuan.
        let Some(enclosed) = entry.enclosed_name() else {
            return Err(format!(
                "Entri zip tidak aman ditolak: {}",
                entry.name()
            ));
        };
        let Some(fname) = enclosed.file_name() else {
            continue;
        };
        let dest = out_dir.join(fname);
        let mut out = std::fs::File::create(&dest)
            .map_err(|e| format!("Gagal membuat file ekstrak {dest:?}: {e}"))?;
        std::io::copy(&mut entry, &mut out)
            .map_err(|e| format!("Gagal mengekstrak file {dest:?}: {e}"))?;
        extracted.push(dest);
    }
    Ok(extracted)
}

/// Unduh semua file hasil dari respons ke `out_dir` (nama file dipertahankan).
/// Bila file hasil berupa arsip `.zip` (mis. `matte.zip` dari `/v1/remote/person-matte`),
/// arsip diekstrak langsung ke `out_dir` dan file `.zip` temporernya dihapus.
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
            "Worker Colab tidak menyertakan daftar file hasil (download_path/files/output_path) pada respons."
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
        if name.to_ascii_lowercase().ends_with(".zip") {
            let tmp_zip = out_dir.join(format!(
                ".remote_tmp_{}.zip",
                uuid::Uuid::now_v7().simple()
            ));
            download_remote_file(client, config, remote, &tmp_zip).await?;
            let zip_clone = tmp_zip.clone();
            let dir_clone = out_dir.to_path_buf();
            let extracted = tokio::task::spawn_blocking(move || {
                extract_zip_flat(&zip_clone, &dir_clone)
            })
            .await
            .map_err(|e| format!("Gagal menjalankan ekstraksi zip: {e}"))?;
            let _ = tokio::fs::remove_file(&tmp_zip).await;
            written.extend(extracted?);
        } else {
            let dest = out_dir.join(name);
            download_remote_file(client, config, remote, &dest).await?;
            written.push(dest);
        }
    }
    Ok(written)
}

/// Potong segmen video [start_s, end_s] secara frame-accurate ke file temporer
/// (re-encode x264 ultrafast tanpa audio agar frame 0 tepat di `start_s` dan
/// ukuran upload kecil — stream copy `-c copy` meleset ke keyframe sebelumnya).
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
    .args([
        "-t",
        &format!("{dur:.3}"),
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        "-crf",
        "23",
        "-an",
        "-movflags",
        "+faststart",
    ])
    .arg(&out)
    .stdin(std::process::Stdio::null());
    let ok = cmd
        .status()
        .await
        .map(|s| s.success())
        .unwrap_or(false)
        && tokio::fs::metadata(&out)
            .await
            .map(|m| m.len() > 0)
            .unwrap_or(false);
    if ok {
        Ok(out)
    } else {
        let _ = tokio::fs::remove_file(&out).await;
        Err(format!(
            "Gagal memotong segmen video {video:?} [{start_s:.1}–{end_s:.1}s] untuk worker Colab"
        ))
    }
}

/// Potong segmen audio [start_s, end_s] ke WAV mono 16 kHz temporer agar
/// transkripsi satu klip di mode remote tidak mengunggah audio penuh.
pub async fn extract_audio_segment(
    audio: &Path,
    start_s: f64,
    end_s: f64,
    tag: &str,
) -> Result<PathBuf, String> {
    let dur = (end_s - start_s).max(0.1);
    let out = std::env::temp_dir().join(format!(
        "clipforge_remote_{tag}_{}.wav",
        uuid::Uuid::now_v7().simple()
    ));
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
    .arg(audio)
    .args([
        "-t",
        &format!("{dur:.3}"),
        "-ac",
        "1",
        "-ar",
        "16000",
        "-c:a",
        "pcm_s16le",
    ])
    .arg(&out)
    .stdin(std::process::Stdio::null());
    let ok = cmd
        .status()
        .await
        .map(|s| s.success())
        .unwrap_or(false)
        && tokio::fs::metadata(&out)
            .await
            .map(|m| m.len() > 0)
            .unwrap_or(false);
    if ok {
        Ok(out)
    } else {
        let _ = tokio::fs::remove_file(&out).await;
        Err(format!(
            "Gagal memotong segmen audio {audio:?} [{start_s:.1}–{end_s:.1}s] untuk worker Colab"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::{extract_zip_flat, result_file_paths};
    use std::io::Write;

    #[test]
    fn download_path_takes_priority_over_absolute_output_path() {
        let body = serde_json::json!({
            "output_path": "/content/Clipforge/workspace/colab-remote/results/abc/sticker.png",
            "download_path": "results/abc/sticker.png",
            "width": 512,
            "height": 512
        });
        assert_eq!(result_file_paths(&body), vec!["results/abc/sticker.png"]);

        let matte_body = serde_json::json!({
            "frames": 10,
            "fps": 30.0,
            "start_frame": 0,
            "download_path": "results/xyz/matte.zip",
            "mask_files": ["00000.pgm", "00001.pgm"]
        });
        assert_eq!(
            result_file_paths(&matte_body),
            vec!["results/xyz/matte.zip"]
        );
    }

    #[test]
    fn extract_zip_flat_extracts_masks_and_rejects_traversal() {
        let dir = std::env::temp_dir().join(format!(
            "clipforge_zip_test_{}",
            uuid::Uuid::now_v7().simple()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let zip_path = dir.join("matte.zip");
        {
            let f = std::fs::File::create(&zip_path).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("00000.pgm", opts).unwrap();
            zw.write_all(b"P5\n1 1\n255\n\xff").unwrap();
            zw.finish().unwrap();
        }
        let out_dir = dir.join("out");
        std::fs::create_dir_all(&out_dir).unwrap();
        let files = extract_zip_flat(&zip_path, &out_dir).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].file_name().unwrap(), "00000.pgm");
        assert!(out_dir.join("00000.pgm").exists());

        // Uji zip-slip ditolak
        let bad_zip = dir.join("bad.zip");
        {
            let f = std::fs::File::create(&bad_zip).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("../../evil.txt", opts).unwrap();
            zw.write_all(b"nope").unwrap();
            zw.finish().unwrap();
        }
        assert!(extract_zip_flat(&bad_zip, &out_dir).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
