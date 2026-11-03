use chrono::{DateTime, Utc};

use serde::{Deserialize, Serialize};

use std::collections::HashMap;

use uuid::Uuid;

use crate::CoreError;



#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]

#[serde(rename_all = "snake_case")]

pub enum SourceStatus {

    New,

    Analyzing,

    Ready,

    Failed,

}



#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]

#[serde(rename_all = "snake_case")]

pub enum Lang {

    #[default]

    Id,

    En,

    Es,

    Fr,

    De,

    Ja,

    Zh,

    Auto,

}



impl Lang {

    pub fn as_str(&self) -> &'static str {

        match self {

            Self::Id => "id",

            Self::En => "en",

            Self::Es => "es",

            Self::Fr => "fr",

            Self::De => "de",

            Self::Ja => "ja",

            Self::Zh => "zh",

            Self::Auto => "auto",

        }

    }



    pub fn from_str_loose(s: &str) -> Self {

        let clean = s.trim().to_lowercase();

        if clean.contains("auto") {

            Self::Auto

        } else if clean.starts_with("en") {

            Self::En

        } else if clean.starts_with("es") {

            Self::Es

        } else if clean.starts_with("fr") {

            Self::Fr

        } else if clean.starts_with("de") {

            Self::De

        } else if clean.starts_with("ja") {

            Self::Ja

        } else if clean.starts_with("zh") {

            Self::Zh

        } else {

            Self::Id

        }

    }

}



#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]

#[serde(rename_all = "snake_case")]

pub enum Aspect {

    #[default]

    #[serde(rename = "9:16", alias = "9_16")]

    Ratio9_16,

    #[serde(rename = "1:1", alias = "1_1")]

    Ratio1_1,

    #[serde(rename = "16:9", alias = "16_9")]

    Ratio16_9,

}



impl Aspect {

    pub fn as_str(&self) -> &'static str {

        match self {

            Self::Ratio9_16 => "9:16",

            Self::Ratio1_1 => "1:1",

            Self::Ratio16_9 => "16:9",

        }

    }



    pub fn from_str_loose(s: &str) -> Self {

        let clean = s.trim().to_lowercase();

        if clean.contains("1:1") || clean.contains("1_1") {

            Self::Ratio1_1

        } else if clean.contains("16:9") || clean.contains("16_9") {

            Self::Ratio16_9

        } else {

            Self::Ratio9_16

        }

    }

}



#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]

#[serde(rename_all = "snake_case")]

pub enum CropMode {

    #[default]

    BlurFill,

    Center,

    FaceFollow,

    BlackBg,

    WhiteBg,

    SquareFrame,

}



impl CropMode {

    pub fn as_str(&self) -> &'static str {

        match self {

            Self::BlurFill => "blur_fill",

            Self::Center => "center",

            Self::FaceFollow => "face_follow",

            Self::BlackBg => "black_bg",

            Self::WhiteBg => "white_bg",

            Self::SquareFrame => "square_frame",

        }

    }



    pub fn from_str_loose(s: &str) -> Self {

        let clean = s.trim().to_lowercase();

        if clean.contains("center") || clean.contains("crop") {

            Self::Center

        } else if clean.contains("face") {

            Self::FaceFollow

        } else if clean.contains("white") {

            Self::WhiteBg

        } else if clean.contains("black") {

            Self::BlackBg

        } else if clean.contains("square") || clean.contains("gaming") {

            Self::SquareFrame

        } else {

            Self::BlurFill

        }

    }

}



#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]

#[serde(rename_all = "snake_case")]

pub enum DurationPreset {

    #[default]

    Auto,

    #[serde(rename = "15-30s", alias = "15_30", alias = "15-30")]

    S15_30,

    #[serde(rename = "30-60s", alias = "30_60", alias = "30-60")]

    S30_60,

    #[serde(rename = "60-90s", alias = "60_90", alias = "60-90")]

    S60_90,

    #[serde(rename = "90-180s", alias = "90_180", alias = "90-180", alias = "90_plus")]

    S90_180,

}



impl DurationPreset {

    pub fn min_max_duration(&self) -> (f64, f64) {

        match self {

            Self::Auto => (30.0, 45.0),

            Self::S15_30 => (15.0, 30.0),

            Self::S30_60 => (30.0, 60.0),

            Self::S60_90 => (60.0, 90.0),

            Self::S90_180 => (90.0, 180.0),

        }

    }



    pub fn as_str(&self) -> &'static str {

        match self {

            Self::Auto => "auto",

            Self::S15_30 => "15-30s",

            Self::S30_60 => "30-60s",

            Self::S60_90 => "60-90s",

            Self::S90_180 => "90-180s",

        }

    }



    pub fn from_str_loose(s: &str) -> Self {

        let clean = s.trim().to_lowercase();

        if clean.contains("15") && clean.contains("30") {

            Self::S15_30

        } else if clean.contains("30") && clean.contains("60") {

            Self::S30_60

        } else if clean.contains("60") && clean.contains("90") {

            Self::S60_90

        } else if clean.contains("90") || clean.contains("180") {

            Self::S90_180

        } else {

            Self::Auto

        }

    }

}



#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]

#[serde(rename_all = "snake_case")]

pub enum Niche {

    #[default]

    General,

    Humor,

    EpicClutch,

    ActionHighlight,

    PodcastTalk,

    TutorialTech,

}



impl Niche {

    pub fn as_str(&self) -> &'static str {

        match self {

            Self::General => "general",

            Self::Humor => "humor",

            Self::EpicClutch => "epic_clutch",

            Self::ActionHighlight => "action_highlight",

            Self::PodcastTalk => "podcast_talk",

            Self::TutorialTech => "tutorial_tech",

        }

    }



    pub fn is_speech_centric(&self) -> bool {

        matches!(self, Self::PodcastTalk | Self::TutorialTech | Self::Humor)

    }



    pub fn from_str_loose(s: &str) -> Self {

        let clean = s.trim().to_lowercase();

        if clean.contains("humor") || clean.contains("comedy") {

            Self::Humor

        } else if clean.contains("epic") || clean.contains("clutch") {

            Self::EpicClutch

        } else if clean.contains("action") || clean.contains("highlight") {

            Self::ActionHighlight

        } else if clean.contains("podcast") || clean.contains("talk") {

            Self::PodcastTalk

        } else if clean.contains("tutorial") || clean.contains("tech") || clean.contains("edukasi") {

            Self::TutorialTech

        } else {

            Self::General

        }

    }

}



#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]

#[serde(rename_all = "snake_case")]

pub enum Goal {

    #[default]

    Viral,

    BestHighlights,

    Entertainment,

    Education,

}



impl Goal {

    pub fn as_str(&self) -> &'static str {

        match self {

            Self::Viral => "viral",

            Self::BestHighlights => "best_highlights",

            Self::Entertainment => "entertainment",

            Self::Education => "education",

        }

    }



    pub fn from_str_loose(s: &str) -> Self {

        let clean = s.trim().to_lowercase();

        if clean.contains("best") || clean.contains("highlight") {

            Self::BestHighlights

        } else if clean.contains("entertain") || clean.contains("hiburan") {

            Self::Entertainment

        } else if clean.contains("educat") || clean.contains("edukasi") {

            Self::Education

        } else {

            Self::Viral

        }

    }

}



#[derive(Debug, Clone, Serialize, Deserialize)]

pub struct Brief {

    #[serde(default = "default_brief_version")]

    pub brief_version: u8,

    #[serde(default)]

    pub language: Lang,

    #[serde(default)]

    pub aspect_ratio: Aspect,

    #[serde(default)]

    pub crop_mode: CropMode,

    #[serde(default = "default_brief_clip_count")]

    pub clip_count: u8,

    #[serde(default)]

    pub duration_preset: DurationPreset,

    #[serde(default)]

    pub niche: Niche,

    #[serde(default)]

    pub video_goal: Goal,

    #[serde(default)]

    pub target_audience: String,

    #[serde(default)]

    pub custom_prompt: String,

    #[serde(default = "default_caption_preset")]

    pub caption_preset: String,

}



fn default_brief_version() -> u8 {

    1

}



fn default_brief_clip_count() -> u8 {

    5

}



fn default_caption_preset() -> String {

    "futuristic".to_string()

}



impl Default for Brief {

    fn default() -> Self {

        Self {

            brief_version: default_brief_version(),

            language: Lang::default(),

            aspect_ratio: Aspect::default(),

            crop_mode: CropMode::default(),

            clip_count: default_brief_clip_count(),

            duration_preset: DurationPreset::default(),

            niche: Niche::default(),

            video_goal: Goal::default(),

            target_audience: String::new(),

            custom_prompt: String::new(),

            caption_preset: default_caption_preset(),

        }

    }

}



impl Brief {

    pub fn from_options(v: &serde_json::Value) -> Result<Self, CoreError> {

        let mut brief = Self::default();

        if !v.is_object() {

            return Ok(brief);

        }



        if let Some(cnt) = v

            .get("clip_count")

            .or_else(|| v.get("target_clip_count"))

            .and_then(|val| val.as_i64())

        {

            if cnt < 1 || cnt > 50 {

                return Err(CoreError::BriefValidation("clip_count harus di antara 1 dan 50".to_string()));

            }

            brief.clip_count = cnt as u8;

        }



        if let Some(l) = v.get("language").and_then(|val| val.as_str()) {

            brief.language = Lang::from_str_loose(l);

        }



        if let Some(a) = v.get("aspect_ratio").and_then(|val| val.as_str()) {

            brief.aspect_ratio = Aspect::from_str_loose(a);

        }



        if let Some(c) = v

            .get("crop_mode")

            .or_else(|| v.get("background_mode"))

            .and_then(|val| val.as_str())

        {

            brief.crop_mode = CropMode::from_str_loose(c);

        }



        if let Some(d) = v

            .get("duration_preset")

            .or_else(|| v.get("target_duration"))

            .and_then(|val| val.as_str())

        {

            brief.duration_preset = DurationPreset::from_str_loose(d);

        }



        if let Some(n) = v.get("niche").and_then(|val| val.as_str()) {

            brief.niche = Niche::from_str_loose(n);

        }



        if let Some(g) = v

            .get("video_goal")

            .or_else(|| v.get("goal"))

            .and_then(|val| val.as_str())

        {

            brief.video_goal = Goal::from_str_loose(g);

        }



        if let Some(aud) = v.get("target_audience").and_then(|val| val.as_str()) {

            let trimmed = aud.trim();

            if trimmed.len() > 200 {

                return Err(CoreError::BriefValidation("target_audience melebihi batas maksimal 200 karakter".to_string()));

            }

            brief.target_audience = trimmed.to_string();

        }



        if let Some(cp) = v.get("custom_prompt").and_then(|val| val.as_str()) {

            let trimmed = cp.trim();

            if trimmed.len() > 500 {

                return Err(CoreError::BriefValidation("custom_prompt melebihi batas maksimal 500 karakter".to_string()));

            }

            brief.custom_prompt = trimmed.to_string();

        }



        if let Some(preset) = v.get("caption_preset").or_else(|| v.get("preset")).and_then(|val| val.as_str()) {

            let trimmed = preset.trim().to_lowercase();

            if !trimmed.is_empty() {

                brief.caption_preset = trimmed;

            }

        }



        Ok(brief)

    }



    pub fn to_source_options(&self) -> SourceOptions {

        SourceOptions {

            mode: "ai_short_clips".to_string(),

            aspect_ratio: self.aspect_ratio.as_str().to_string(),

            target_clip_count: self.clip_count as u32,

            crop_mode: self.crop_mode.as_str().to_string(),

            language: Some(self.language.as_str().to_string()),

            output_resolution: Some("1080x1920".to_string()),

            duration_preset: self.duration_preset.as_str().to_string(),

            niche: self.niche.as_str().to_string(),

            video_goal: self.video_goal.as_str().to_string(),

            target_audience: self.target_audience.clone(),

            custom_prompt: self.custom_prompt.clone(),

            background_mode: self.crop_mode.as_str().to_string(),

            layout: "auto_frame".to_string(),

            export_resolution: "1080p".to_string(),

        }

    }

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

fn default_duration_preset() -> String {

    "auto".to_string()

}

fn default_niche() -> String {

    "general".to_string()

}

fn default_video_goal() -> String {

    "viral".to_string()

}

fn default_background_mode() -> String {

    "blur".to_string()

}

fn default_layout() -> String {

    "auto_frame".to_string()

}

fn default_export_resolution() -> String {

    "1080p".to_string()

}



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



#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]

pub struct TranscriptWord {

    pub idx: i32,

    pub start_s: f64,

    pub end_s: f64,

    pub word: String,

    #[serde(default)]

    pub interpolated: bool,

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

    pub speech_density: Option<f32>,

    pub energy_spike: Option<f32>,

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

