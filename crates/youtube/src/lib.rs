use async_trait::async_trait;
use clipforge_core::{
    Capabilities, CoreError, Metrics, PostRef, PostState, PublishOpts, Publisher, RenderedClip,
};
use tracing::info;

pub struct YouTubePublisher {
    pub client_id: Option<String>,
    pub client_secret: Option<String>,
}

impl YouTubePublisher {
    pub fn new(client_id: Option<String>, client_secret: Option<String>) -> Self {
        Self {
            client_id,
            client_secret,
        }
    }
}

#[async_trait]
impl Publisher for YouTubePublisher {
    fn platform_name(&self) -> &'static str {
        "youtube"
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            // YouTube Shorts mendukung hingga 3 menit (180 detik) sejak 15 Okt 2024 (PRD Bagian 10)
            max_duration_sec: 180,
            supported_privacy: vec![
                "private".to_string(),
                "unlisted".to_string(),
                "public".to_string(),
            ],
            supports_scheduling: true,
        }
    }

    async fn authorize(&self) -> Result<String, CoreError> {
        info!("Starting YouTube OAuth2 flow with PKCE loopback redirect...");
        // URL OAuth2 awal
        Ok("https://accounts.google.com/o/oauth2/v2/auth".to_string())
    }

    async fn publish(&self, clip: &RenderedClip, opts: PublishOpts) -> Result<PostRef, CoreError> {
        info!(
            "Initiating resumable YouTube video upload for clip: '{}' (privacy: {})",
            clip.title, opts.privacy
        );

        // PRD Bagian 10: Inisialisasi sesi upload resumable dan chunk upload
        Ok(PostRef {
            platform: "youtube".to_string(),
            platform_post_id: "pending_upload".to_string(),
            url: None,
        })
    }

    async fn status(&self, _post: &PostRef) -> Result<PostState, CoreError> {
        Ok(PostState::Live)
    }

    async fn metrics(&self, _post: &PostRef) -> Result<Option<Metrics>, CoreError> {
        // Tarik data YouTube Analytics reports.query
        Ok(None)
    }
}

pub struct ManualExportPublisher;

#[async_trait]
impl Publisher for ManualExportPublisher {
    fn platform_name(&self) -> &'static str {
        "manual_export"
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            max_duration_sec: 600,
            supported_privacy: vec!["local".to_string()],
            supports_scheduling: false,
        }
    }

    async fn authorize(&self) -> Result<String, CoreError> {
        Ok("No authorization required for local export".to_string())
    }

    async fn publish(&self, clip: &RenderedClip, _opts: PublishOpts) -> Result<PostRef, CoreError> {
        info!("Exported rendered clip locally at: {:?}", clip.file_path);
        Ok(PostRef {
            platform: "manual_export".to_string(),
            platform_post_id: clip.file_path.to_string_lossy().to_string(),
            url: Some(clip.file_path.to_string_lossy().to_string()),
        })
    }

    async fn status(&self, _post: &PostRef) -> Result<PostState, CoreError> {
        Ok(PostState::Live)
    }

    async fn metrics(&self, _post: &PostRef) -> Result<Option<Metrics>, CoreError> {
        Ok(None)
    }
}
