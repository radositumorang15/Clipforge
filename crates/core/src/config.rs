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
            youtube_client_id: std::env::var("CLIPFORGE_YOUTUBE_CLIENT_ID").ok(),
            youtube_client_secret: std::env::var("CLIPFORGE_YOUTUBE_CLIENT_SECRET").ok(),
        }
    }
}
