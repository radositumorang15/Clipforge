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
            host: "0.0.0.0".to_string(),
            port: 3000,
            database_url: "postgres://clipforge:clipforge_dev_password@127.0.0.1:5432/clipforge"
                .to_string(),
            work_dir: PathBuf::from("./workspace"),
            vram_limit_mb: 3500, // PRD Bagian 4: Puncak VRAM <= 3,5 GB
            ollama_url: "http://127.0.0.1:11434".to_string(),
            ollama_model: "qwen3.5:4b".to_string(), // PRD Bagian 18.1
            sidecar_url: "http://127.0.0.1:8000".to_string(),
            sidecar_token: "dev_token_clipforge".to_string(),
            youtube_client_id: None,
            youtube_client_secret: None,
        }
    }
}
