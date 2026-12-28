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

pub fn url_host_is_local(url: &str) -> bool {
    let after_scheme = url.split("://").nth(1).unwrap_or(url);
    let authority = after_scheme.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = if let Some(rest) = host_port.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or("")
    }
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

/// Token auth Ollama dari env untuk `OllamaLlm` / `OllamaDirector`:
/// - `CLIPFORGE_REMOTE_WORKER=0/false/no/off` memaksa lokal -> `None`.
/// - `CLIPFORGE_REMOTE_WORKER=1/true/yes/on` atau `base_url` non-localhost -> remote.
/// - Mengembalikan `Some(token)` hanya bila `CLIPFORGE_SIDECAR_TOKEN` non-kosong & non-default.
pub fn ollama_auth_token_for_url(base_url: &str) -> Option<String> {
    let remote = match std::env::var("CLIPFORGE_REMOTE_WORKER") {
        Ok(v) => match v.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => true,
            "0" | "false" | "no" | "off" => false,
            _ => !url_host_is_local(base_url),
        },
        Err(_) => !url_host_is_local(base_url),
    };
    if !remote {
        return None;
    }
    std::env::var("CLIPFORGE_SIDECAR_TOKEN")
        .ok()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty() && t != DEFAULT_SIDECAR_TOKEN)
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

    /// Token untuk worker sidecar remote. Menolak token kosong atau token dev bawaan
    /// agar kredensial default tidak pernah dikirim lewat tunnel publik.
    pub fn remote_sidecar_token(&self) -> Result<&str, String> {
        let t = self.sidecar_token.trim();
        if t.is_empty() || t == DEFAULT_SIDECAR_TOKEN {
            Err(
                "CLIPFORGE_SIDECAR_TOKEN belum diisi atau masih token default dev \
                 ('dev_token_clipforge'); ditolak untuk mode worker remote. \
                 Isi token kuat dari output notebook Colab di .env.mode2."
                    .to_string(),
            )
        } else {
            Ok(t)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{url_host_is_local, AppConfig, DEFAULT_SIDECAR_TOKEN};

    #[test]
    fn local_hosts() {
        assert!(url_host_is_local("http://127.0.0.1:8000"));
        assert!(url_host_is_local("http://localhost:8000"));
        assert!(url_host_is_local("http://[::1]:11434"));
        assert!(!url_host_is_local("http://[2001:db8::1]:11434"));
        assert!(!url_host_is_local("https://abc.trycloudflare.com"));
        assert!(!url_host_is_local("https://abc.trycloudflare.com/ollama"));
    }

    #[test]
    fn remote_token_rejects_default_and_empty() {
        let mut cfg = AppConfig::default();
        cfg.remote_worker = true;
        cfg.sidecar_token = DEFAULT_SIDECAR_TOKEN.to_string();
        assert!(cfg.remote_sidecar_token().is_err());
        assert!(cfg.ollama_bearer_token().is_none());

        cfg.sidecar_token = "   ".to_string();
        assert!(cfg.remote_sidecar_token().is_err());

        cfg.sidecar_token = "super_secret_random_token_12345".to_string();
        assert_eq!(
            cfg.remote_sidecar_token().unwrap(),
            "super_secret_random_token_12345"
        );
        assert_eq!(
            cfg.ollama_bearer_token(),
            Some("super_secret_random_token_12345")
        );
    }
}
