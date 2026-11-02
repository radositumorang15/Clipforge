use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SourceStatus {
    New,
    Analyzing,
    Ready,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceOptions {
    #[serde(default = "default_mode")]
    pub mode: String,
    #[serde(default = "default_aspect_ratio")]
    pub aspect_ratio: String,
    #[serde(default = "default_target_clip_count", alias = "clip_count")]
    pub target_clip_count: u32,
    #[serde(default = "default_crop_mode")]
    pub crop_mode: String,
    pub language: Option<String>,
    pub output_resolution: Option<String>,
    #[serde(default = "default_duration_preset", alias = "target_duration")]
    pub duration_preset: String,
    #[serde(default = "default_niche")]
    pub niche: String,
    #[serde(default = "default_video_goal")]
    pub video_goal: String,
    #[serde(default)]
    pub target_audience: String,
    #[serde(default)]
    pub custom_prompt: String,
    #[serde(default = "default_background_mode")]
    pub background_mode: String,
    #[serde(default = "default_layout")]
    pub layout: String,
    #[serde(default = "default_export_resolution")]
    pub export_resolution: String,
}

fn default_mode() -> String {
    "ai_short_clips".to_string()
}
fn default_aspect_ratio() -> String {
    "9:16".to_string()
}
fn default_target_clip_count() -> u32 {
    10
}
fn default_crop_mode() -> String {
    "blur_fill".to_string()
}
fn default_duration_preset() -> String { "auto".to_string() }
fn default_niche() -> String { "general".to_string() }
fn default_video_goal() -> String { "viral".to_string() }
fn default_background_mode() -> String { "blur".to_string() }
fn default_layout() -> String { "auto_frame".to_string() }
fn default_export_resolution() -> String { "1080p".to_string() }

impl Default for SourceOptions {
    fn default() -> Self {
        Self {
            mode: default_mode(),
            aspect_ratio: default_aspect_ratio(),
            target_clip_count: default_target_clip_count(),
            crop_mode: default_crop_mode(),
            language: Some("id".to_string()),
            output_resolution: Some("1080x1920".to_string()),
            duration_preset: default_duration_preset(),
            niche: default_niche(),
            video_goal: default_video_goal(),
            target_audience: String::new(),
            custom_prompt: String::new(),
            background_mode: default_background_mode(),
            layout: default_layout(),
            export_resolution: default_export_resolution(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Source {
    pub id: Uuid,
    pub path: String,
    pub sha256: Vec<u8>,
    pub duration_s: Option<f64>,
    pub proxy_audio_path: Option<String>,
    pub proxy_video_path: Option<String>,
    pub rights_confirmed_at: Option<DateTime<Utc>>,
    pub status: SourceStatus,
    pub options: SourceOptions,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranscriptWord {
    pub source_id: Uuid,
    pub idx: i32,
    pub start_s: f64,
    pub end_s: f64,
    pub word: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ClipState {
    Candidate,
    Approved,
    Rejected,
    Rendered,
    Uploaded,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ClipSignals {
    pub audio_energy: Option<f32>,
    pub scene_motion: Option<f32>,
    pub audio_event: Option<f32>,
    pub visual_epic: Option<f32>,
    pub text_hook: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ClipFeatures {
    pub signals: ClipSignals,
    pub prompt_version: Option<i32>,
    pub hook_length_words: Option<usize>,
    pub extra: HashMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EditSpec {
    pub format: Option<serde_json::Value>,
    pub audio: Option<serde_json::Value>,
    pub text: Option<serde_json::Value>,
    pub effects: Option<serde_json::Value>,
    pub overlay: Option<serde_json::Value>,
    pub captions: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Clip {
    pub id: Uuid,
    pub source_id: Uuid,
    pub start_s: f64,
    pub end_s: f64,
    pub score: f32,
    pub features: ClipFeatures,
    pub reason: Option<String>,
    pub state: ClipState,
    pub render_path: Option<String>,
    pub title: Option<String>,
    pub description: Option<String>,
    pub hashtags: Option<Vec<String>>,
    pub edit_spec: EditSpec,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum JobKind {
    Ingest,
    Transcribe,
    Analyze,
    Render,
    Upload,
    SyncAnalytics,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum JobState {
    Queued,
    Running,
    Done,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Job {
    pub id: Uuid,
    pub kind: JobKind,
    pub payload: serde_json::Value,
    pub state: JobState,
    pub attempts: i32,
    pub run_at: DateTime<Utc>,
    pub locked_at: Option<DateTime<Utc>>,
    pub last_error: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChannelAccount {
    pub id: Uuid,
    pub platform: String,
    pub channel_id: String,
    pub refresh_token_enc: Vec<u8>,
    pub scopes: Vec<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Upload {
    pub id: Uuid,
    pub clip_id: Uuid,
    pub account_id: Uuid,
    pub platform: String,
    pub platform_post_id: Option<String>,
    pub youtube_video_id: Option<String>,
    pub privacy: String,
    pub publish_at: Option<DateTime<Utc>>,
    pub state: String,
    pub session_uri: Option<String>,
    pub arms: Option<serde_json::Value>,
    pub uploaded_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoreWeights {
    pub version: i32,
    pub weights: HashMap<String, f32>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewDecision {
    pub id: Uuid,
    pub clip_id: Uuid,
    pub decision: String, // "approved", "rejected", "trimmed"
    pub trim_start_s: Option<f64>,
    pub trim_end_s: Option<f64>,
    pub features_snapshot: serde_json::Value,
    pub weights_version: Option<i32>,
    pub decided_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Notification {
    pub id: Uuid,
    pub kind: String,
    pub payload: serde_json::Value,
    pub read_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrandKit {
    pub id: Uuid,
    pub name: String,
    pub spec: serde_json::Value,
    pub logo_path: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StylePreset {
    pub id: Uuid,
    pub kind: String,
    pub name: String,
    pub spec: serde_json::Value,
    pub builtin: bool,
}
