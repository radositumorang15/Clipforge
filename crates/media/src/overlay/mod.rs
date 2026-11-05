use clipforge_core::CoreError;
use std::path::{Path, PathBuf};
use tokio::process::Command;
use tracing::info;

/// Mendeteksi path browser headless yang terinstall di Windows
pub fn detect_headless_browser() -> Option<PathBuf> {
    let chrome_path = PathBuf::from(r"C:\Program Files\Google\Chrome\Application\chrome.exe");
    if chrome_path.exists() {
        return Some(chrome_path);
    }
    let edge_path = PathBuf::from(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe");
    if edge_path.exists() {
        return Some(edge_path);
    }
    None
}

/// Menangkap satu frame tangkapan layar transparan dari Motion Runtime HTML
pub async fn render_overlay_screenshot(
    html_path: &Path,
    output_png: &Path,
    time_ms: u32,
) -> Result<(), CoreError> {
    let browser = detect_headless_browser().ok_or_else(|| {
        CoreError::ExternalService("Headless browser (Chrome/Edge) tidak ditemukan".to_string())
    })?;

    let file_url = format!(
        "file:///{}?t={}",
        html_path.to_string_lossy().replace('\\', "/"),
        time_ms
    );

    let output = Command::new(&browser)
        .args([
            "--headless=new",
            "--disable-gpu",
            "--hide-scrollbars",
            "--default-background-color=00000000",
            "--window-size=1080,1920",
        ])
        .arg(format!("--screenshot={}", output_png.to_string_lossy()))
        .arg(&file_url)
        .output()
        .await
        .map_err(|e| CoreError::ExternalService(format!("Gagal mengeksekusi headless browser: {}", e)))?;

    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        return Err(CoreError::ExternalService(format!(
            "Browser screenshot gagal: {}",
            err
        )));
    }

    info!("Rendered overlay screenshot at {}ms -> {:?}", time_ms, output_png);
    Ok(())
}

