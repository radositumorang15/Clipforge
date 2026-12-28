use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub host: String,
    pub port: u16,
    pub database_url: String,
    pub work_dir: PathBuf,
    pub vram_limit_mb: u32,
    pub ollama_url: String,
    pub ollama_model: String,
    pub sidecar_url: String,
    pub sidecar_token: String,
    /// Mode kedua (Colab worker): sidecar/Ollama remote di belakang tunnel.
    /// Aktif bila CLIPFORGE_REMOTE_WORKER=1/true/yes, ATAU CLIPFORGE_SIDECAR_URL
    /// menunjuk host non-localhost. Lihat docs/MODE2_COLAB.md.
    #[serde(default)]
    pub remote_worker: bool,
    pub youtube_client_id: Option<String>,
    pub youtube_client_secret: Option<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            // PRD K9: Host bawaan adalah loopback 127.0.0.1 untuk keamanan lokal
            host: std::env::var("CLIPFORGE_HOST").unwrap_or_else(|_| "127.0.0.1".to_string()),
            port: std::env::var("CLIPFORGE_PORT")
                .ok()
                .and_then(|p| p.parse().ok())
                .unwrap_or(3000),
            database_url: std::env::var("DATABASE_URL").unwrap_or_else(|_| {
                "postgres://clipforge:clipforge_dev_password@127.0.0.1:5432/clipforge".to_string()
            }),
            work_dir: PathBuf::from("./workspace"),
            vram_limit_mb: 3500, // PRD Bagian 4: Puncak VRAM <= 3,5 GB
            ollama_url: std::env::var("CLIPFORGE_OLLAMA_URL")
                .unwrap_or_else(|_| "http://127.0.0.1:11434".to_string()),
            ollama_model: std::env::var("CLIPFORGE_OLLAMA_MODEL")
                .unwrap_or_else(|_| "qwen2.5:1.5b".to_string()),
            sidecar_url: std::env::var("CLIPFORGE_SIDECAR_URL")
                .unwrap_or_else(|_| "http://127.0.0.1:8000".to_string()),
            // PRD OPT-09 / K9: Token dibaca dari env var CLIPFORGE_SIDECAR_TOKEN
            sidecar_token: std::env::var("CLIPFORGE_SIDECAR_TOKEN")
                .unwrap_or_else(|_| "dev_token_clipforge".to_string()),
            remote_worker: remote_worker_from_env(),
            youtube_client_id: std::env::var("CLIPFORGE_YOUTUBE_CLIENT_ID").ok(),
            youtube_client_secret: std::env::var("CLIPFORGE_YOUTUBE_CLIENT_SECRET").ok(),
        }
    }
}

/// Token bawaan dev; tidak pernah dipakai sebagai kredensial remote yang sah.
pub const DEFAULT_SIDECAR_TOKEN: &str = "dev_token_clipforge";

fn url_host_is_local(url: &str) -> bool {
    let after_scheme = url.split("://").nth(1).unwrap_or(url);
    let host = after_scheme
        .split(['/', ':', '?', '#'])
        .next()
        .unwrap_or("")
        .trim_matches(['[', ']'])
        .to_ascii_lowercase();
    matches!(host.as_str(), "127.0.0.1" | "localhost" | "::1" | "")
}

/// Deteksi mode kedua: eksplisit via CLIPFORGE_REMOTE_WORKER menang;
/// bila env itu tidak diset, URL sidecar non-localhost dianggap remote.
/// CLIPFORGE_REMOTE_WORKER=0/false/no memaksa mode lokal (perilaku lama).
fn remote_worker_from_env() -> bool {
    if let Ok(v) = std::env::var("CLIPFORGE_REMOTE_WORKER") {
        match v.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => return true,
            "0" | "false" | "no" | "off" => return false,
            _ => {}
        }
    }
    let sidecar = std::env::var("CLIPFORGE_SIDECAR_URL")
        .unwrap_or_else(|_| "http://127.0.0.1:8000".to_string());
    !url_host_is_local(&sidecar)
}

impl AppConfig {
    /// Token Bearer untuk proxy Ollama remote (/ollama/* di wrapper Colab).
    /// `Some` hanya bila mode remote aktif dan token non-default terisi,
    /// sehingga Ollama lokal tanpa auth tidak berubah perilakunya.
    pub fn ollama_bearer_token(&self) -> Option<&str> {
        let t = self.sidecar_token.trim();
        if self.remote_worker && !t.is_empty() && t != DEFAULT_SIDECAR_TOKEN {
            Some(t)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::url_host_is_local;

    #[test]
    fn local_hosts() {
        assert!(url_host_is_local("http://127.0.0.1:8000"));
        assert!(url_host_is_local("http://localhost:8000"));
        assert!(!url_host_is_local("https://abc.trycloudflare.com"));
    }
}
