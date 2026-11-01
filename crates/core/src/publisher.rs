use crate::error::CoreError;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Capabilities {
    pub max_duration_sec: u32,
    pub supported_privacy: Vec<String>,
    pub supports_scheduling: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderedClip {
    pub file_path: PathBuf,
    pub title: String,
    pub description: String,
    pub hashtags: Vec<String>,
    pub duration_s: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublishOpts {
    pub privacy: String, // "private", "public", "unlisted"
    pub publish_at: Option<chrono::DateTime<chrono::Utc>>,
    pub contains_synthetic_media: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostRef {
    pub platform: String,
    pub platform_post_id: String,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum PostState {
    Pending,
    Uploading,
    Processing,
    Live,
    Failed(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Metrics {
    pub views: i64,
    pub engaged_views: i64,
    pub avg_view_pct: f32,
    pub avg_view_duration_s: f32,
    pub subscribers_gained: i32,
}

#[async_trait]
pub trait Publisher: Send + Sync {
    fn platform_name(&self) -> &'static str;
    fn capabilities(&self) -> Capabilities;
    async fn authorize(&self) -> Result<String, CoreError>;
    async fn publish(&self, clip: &RenderedClip, opts: PublishOpts) -> Result<PostRef, CoreError>;
    async fn status(&self, post: &PostRef) -> Result<PostState, CoreError>;
    async fn metrics(&self, post: &PostRef) -> Result<Option<Metrics>, CoreError>;
}

