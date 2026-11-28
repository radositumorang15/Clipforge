use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const THUMBNAIL_SCHEMA_VERSION: u32 = 1;
pub const MAX_CANDIDATE_COUNT: usize = 12;
pub const MAX_LAYER_COUNT: usize = 32;
pub const MAX_EXPORT_WIDTH: u32 = 3840;
pub const MAX_EXPORT_HEIGHT: u32 = 2160;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ThumbnailCanvas {
    pub aspect_ratio: String,
    pub width: u32,
    pub height: u32,
    #[serde(default = "default_safe_padding")]
    pub safe_padding: f64,
}

fn default_safe_padding() -> f64 {
    0.04
}

impl Default for ThumbnailCanvas {
    fn default() -> Self {
        Self::portrait_9_16()
    }
}

impl ThumbnailCanvas {
    pub fn portrait_9_16() -> Self {
        Self {
            aspect_ratio: "9:16".to_string(),
            width: 1080,
            height: 1920,
            safe_padding: 0.06,
        }
    }

    pub fn landscape_16_9() -> Self {
        Self {
            aspect_ratio: "16:9".to_string(),
            width: 1280,
            height: 720,
            safe_padding: 0.04,
        }
    }

    pub fn for_aspect_ratio(ratio: &str) -> Self {
        if ratio.trim() == "16:9" {
            Self::landscape_16_9()
        } else {
            Self::portrait_9_16()
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct NormalizedRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ThumbnailLayerType {
    BackgroundFrame,
    FacecamCrop,
    GameplayCrop,
    ForegroundCutout,
    Text,
    AccentText,
    Shape,
    Arrow,
    HighlightBox,
    GradientOverlay,
    GlowOverlay,
    LogoBadge,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ThumbnailLayer {
    pub id: String,
    #[serde(rename = "type")]
    pub layer_type: ThumbnailLayerType,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub crop_mode: Option<String>,
    #[serde(default)]
    pub crop_rect: Option<NormalizedRect>,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    #[serde(default)]
    pub z_index: i32,
    #[serde(default)]
    pub rotation: f64,
    #[serde(default = "default_one")]
    pub opacity: f64,
    #[serde(default)]
    pub flip_h: bool,
    #[serde(default)]
    pub flip_v: bool,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub font_family: Option<String>,
    #[serde(default)]
    pub font_size: Option<f64>,
    #[serde(default)]
    pub font_weight: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub align: Option<String>,
    #[serde(default)]
    pub uppercase: bool,
    #[serde(default)]
    pub outline: bool,
    #[serde(default)]
    pub outline_color: Option<String>,
    #[serde(default)]
    pub outline_width: Option<f64>,
    #[serde(default)]
    pub shadow: bool,
    #[serde(default)]
    pub shadow_color: Option<String>,
    #[serde(default)]
    pub shadow_strength: Option<f64>,
    #[serde(default)]
    pub glow: bool,
    #[serde(default)]
    pub glow_color: Option<String>,
    #[serde(default)]
    pub glow_strength: Option<f64>,
    #[serde(default)]
    pub blur: f64,
    #[serde(default)]
    pub brightness: f64,
    #[serde(default = "default_one")]
    pub contrast: f64,
    #[serde(default = "default_one")]
    pub saturation: f64,
    #[serde(default)]
    pub bg_chip: bool,
    #[serde(default)]
    pub bg_chip_color: Option<String>,
    #[serde(default = "default_line_spacing")]
    pub line_spacing: f64,
    #[serde(default)]
    pub letter_spacing: f64,
    #[serde(default)]
    pub max_line_width: Option<f64>,
    #[serde(default = "default_true")]
    pub auto_wrap: bool,
    #[serde(default)]
    pub shape_kind: Option<String>,
    #[serde(default)]
    pub stroke_width: Option<f64>,
    #[serde(default)]
    pub locked: bool,
    #[serde(default = "default_true")]
    pub visible: bool,
}

fn default_one() -> f64 {
    1.0
}

fn default_line_spacing() -> f64 {
    1.15
}

fn default_true() -> bool {
    true
}

impl ThumbnailLayer {
    pub fn base(id: impl Into<String>, layer_type: ThumbnailLayerType) -> Self {
        Self {
            id: id.into(),
            layer_type,
            name: None,
            source: None,
            crop_mode: None,
            crop_rect: None,
            x: 0.0,
            y: 0.0,
            width: 1.0,
            height: 1.0,
            z_index: 0,
            rotation: 0.0,
            opacity: 1.0,
            flip_h: false,
            flip_v: false,
            text: None,
            font_family: None,
            font_size: None,
            font_weight: None,
            color: None,
            align: None,
            uppercase: false,
            outline: false,
            outline_color: None,
            outline_width: None,
            shadow: false,
            shadow_color: None,
            shadow_strength: None,
            glow: false,
            glow_color: None,
            glow_strength: None,
            blur: 0.0,
            brightness: 0.0,
            contrast: 1.0,
            saturation: 1.0,
            bg_chip: false,
            bg_chip_color: None,
            line_spacing: 1.15,
            letter_spacing: 0.0,
            max_line_width: None,
            auto_wrap: true,
            shape_kind: None,
            stroke_width: None,
            locked: false,
            visible: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct ThumbnailStyle {
    #[serde(default = "default_accent_color")]
    pub accent_color: String,
    #[serde(default = "default_shadow_strength")]
    pub shadow_strength: f64,
    #[serde(default)]
    pub glow_strength: f64,
}

fn default_accent_color() -> String {
    "#FFD400".to_string()
}

fn default_shadow_strength() -> f64 {
    0.6
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ThumbnailTemplate {
    pub id: String,
    pub name: String,
    pub category: String,
    pub pack: String,
    pub description: String,
    #[serde(default = "default_schema_version")]
    pub version: u32,
    #[serde(default)]
    pub canvas: ThumbnailCanvas,
    #[serde(default)]
    pub placeholders: HashMap<String, String>,
    pub layers: Vec<ThumbnailLayer>,
    #[serde(default)]
    pub style: ThumbnailStyle,
}

fn default_schema_version() -> u32 {
    THUMBNAIL_SCHEMA_VERSION
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ThumbnailDocument {
    pub schema_version: u32,
    pub document_id: String,
    pub project_id: String,
    #[serde(default)]
    pub clip_id: Option<String>,
    #[serde(default)]
    pub source_id: Option<String>,
    pub revision: u64,
    pub source_asset_id: String,
    #[serde(default)]
    pub source_timestamp_ms: u64,
    #[serde(default)]
    pub canvas: ThumbnailCanvas,
    pub layers: Vec<ThumbnailLayer>,
    #[serde(default)]
    pub template_id: Option<String>,
    #[serde(default)]
    pub template_version: Option<u32>,
    #[serde(default)]
    pub brand_kit_id: Option<String>,
    #[serde(default)]
    pub style: ThumbnailStyle,
    #[serde(default)]
    pub similarity: Option<SimilarityReport>,
    #[serde(default)]
    pub is_active: bool,
    #[serde(default)]
    pub user_edited: bool,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BrandKit {
    pub id: String,
    pub name: String,
    /// "consistent" or "variety"
    #[serde(default = "default_brand_mode")]
    pub mode: String,
    #[serde(default = "default_brand_font")]
    pub primary_font: String,
    #[serde(default = "default_brand_font")]
    pub secondary_font: String,
    #[serde(default = "default_primary_color")]
    pub primary_color: String,
    #[serde(default = "default_accent_color")]
    pub accent_color: String,
    #[serde(default = "default_outline_color")]
    pub outline_color: String,
    #[serde(default = "default_outline_width")]
    pub outline_width: f64,
    #[serde(default = "default_shadow_strength")]
    pub shadow_strength: f64,
    #[serde(default)]
    pub logo_path: Option<String>,
    #[serde(default)]
    pub series_badge_style: Option<String>,
    #[serde(default)]
    pub preferred_templates: Vec<String>,
}

fn default_brand_mode() -> String {
    "consistent".to_string()
}

fn default_brand_font() -> String {
    "Montserrat Black".to_string()
}

fn default_primary_color() -> String {
    "#FFFFFF".to_string()
}

fn default_outline_color() -> String {
    "#000000".to_string()
}

fn default_outline_width() -> f64 {
    0.008
}

impl Default for BrandKit {
    fn default() -> Self {
        Self {
            id: "default".to_string(),
            name: "Default Brand Kit".to_string(),
            mode: "consistent".to_string(),
            primary_font: "Montserrat Black".to_string(),
            secondary_font: "Poppins ExtraBold".to_string(),
            primary_color: "#FFFFFF".to_string(),
            accent_color: "#FFD400".to_string(),
            outline_color: "#000000".to_string(),
            outline_width: 0.008,
            shadow_strength: 0.65,
            logo_path: None,
            series_badge_style: Some("pill".to_string()),
            preferred_templates: vec![],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CandidateFrame {
    pub frame_id: String,
    pub timestamp_ms: u64,
    pub image_path: String,
    pub preview_url: String,
    pub face_score: f64,
    pub expression_score: f64,
    pub readability_score: f64,
    pub motion_clarity_score: f64,
    pub scene_interest_score: f64,
    pub text_safe_score: f64,
    pub total_score: f64,
    pub source_kind: String,
    pub dhash: u64,
    pub dominant_colors: Vec<[u8; 3]>,
    #[serde(default)]
    pub focal_rect: Option<NormalizedRect>,
    #[serde(default)]
    pub facecam_rect: Option<NormalizedRect>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SimilarityReport {
    pub score: u8,
    /// "low", "medium", "high", "very_high"
    pub severity: String,
    pub reasons: Vec<String>,
    pub suggestions: Vec<String>,
    pub compared_count: usize,
}

impl Default for SimilarityReport {
    fn default() -> Self {
        Self {
            score: 0,
            severity: "low".to_string(),
            reasons: vec![],
            suggestions: vec![],
            compared_count: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ThumbnailVariant {
    pub variant_id: String,
    pub document: ThumbnailDocument,
    pub preview_path: String,
    pub preview_url: String,
    pub template_id: String,
    pub template_name: String,
    pub category: String,
    pub pack: String,
    pub hook_text: String,
    pub source_timestamp_ms: u64,
    pub variation_score: f64,
    pub similarity: SimilarityReport,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ThumbnailJobStage {
    Queued,
    Probing,
    ExtractingFrames,
    RankingCandidates,
    ResolvingTemplates,
    RenderingVariants,
    CheckingSimilarity,
    PersistingResults,
    Completed,
    Partial,
    Failed,
    Cancelling,
    Cancelled,
}

impl ThumbnailJobStage {
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            Self::Completed | Self::Partial | Self::Failed | Self::Cancelled
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThumbnailErrorPayload {
    pub code: String,
    pub message: String,
    #[serde(default)]
    pub technical_detail: Option<String>,
    pub retryable: bool,
    #[serde(default)]
    pub job_id: Option<String>,
    #[serde(default)]
    pub request_id: Option<String>,
    #[serde(default)]
    pub failed_stage: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThumbnailJobStatus {
    pub job_id: String,
    pub request_id: String,
    pub project_id: String,
    pub stage: ThumbnailJobStage,
    pub status: String,
    pub completed_units: usize,
    pub total_units: usize,
    pub message: String,
    pub event_sequence: u64,
    pub can_cancel: bool,
    #[serde(default)]
    pub error: Option<ThumbnailErrorPayload>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipRangeDto {
    pub start_ms: u64,
    pub end_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GenerateThumbnailRequest {
    pub project_id: String,
    pub source_id: String,
    #[serde(default)]
    pub clip_id: Option<String>,
    #[serde(default)]
    pub clip_range: Option<ClipRangeDto>,
    /// "9:16" (default Shorts/TikTok) or "16:9" (YouTube landscape)
    #[serde(default = "default_aspect_ratio")]
    pub aspect_ratio: String,
    #[serde(default = "default_candidate_count")]
    pub candidate_count: usize,
    #[serde(default)]
    pub template_categories: Vec<String>,
    #[serde(default)]
    pub template_ids: Vec<String>,
    /// "ai_ranked", "midpoint", "manual"
    #[serde(default = "default_frame_strategy")]
    pub frame_strategy: String,
    #[serde(default)]
    pub manual_timestamp_ms: Option<u64>,
    #[serde(default)]
    pub custom_hook_text: Option<String>,
    #[serde(default)]
    pub series_badge: Option<String>,
    #[serde(default = "default_hook_lang")]
    pub hook_language: String,
    #[serde(default = "default_sim_scope")]
    pub similarity_scope: String,
    #[serde(default)]
    pub brand_kit_id: Option<String>,
    #[serde(default)]
    pub request_id: Option<String>,
}

fn default_aspect_ratio() -> String {
    "9:16".to_string()
}

fn default_candidate_count() -> usize {
    8
}

fn default_frame_strategy() -> String {
    "ai_ranked".to_string()
}

fn default_hook_lang() -> String {
    "id".to_string()
}

fn default_sim_scope() -> String {
    "project_history".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GenerateThumbnailResponse {
    pub job_id: String,
    pub status: String,
    pub request_id: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThumbnailJobResultsResponse {
    pub job_id: String,
    pub stage: ThumbnailJobStage,
    pub candidates: Vec<CandidateFrame>,
    pub variants: Vec<ThumbnailVariant>,
    pub hook_suggestions: Vec<HookSuggestionItem>,
    #[serde(default)]
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveThumbnailDocumentRequest {
    pub document: ThumbnailDocument,
    pub expected_revision: u64,
    #[serde(default)]
    pub set_as_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveThumbnailDocumentResponse {
    pub document: ThumbnailDocument,
    pub similarity: SimilarityReport,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportThumbnailRequest {
    pub project_id: String,
    pub document: ThumbnailDocument,
    pub expected_revision: u64,
    /// "jpg" or "png"
    #[serde(default = "default_export_format")]
    pub format: String,
    #[serde(default = "default_export_width")]
    pub width: u32,
    #[serde(default = "default_export_height")]
    pub height: u32,
    #[serde(default = "default_jpg_quality")]
    pub quality: u8,
    #[serde(default)]
    pub set_as_active: bool,
}

fn default_export_format() -> String {
    "jpg".to_string()
}

fn default_export_width() -> u32 {
    1280
}

fn default_export_height() -> u32 {
    720
}

fn default_jpg_quality() -> u8 {
    92
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportMetadata {
    pub export_id: String,
    pub export_time: DateTime<Utc>,
    pub project_id: String,
    pub document_id: String,
    pub template_id: Option<String>,
    pub active_variant_id: Option<String>,
    pub format: String,
    pub width: u32,
    pub height: u32,
    pub file_path: String,
    pub download_url: String,
    pub file_size_bytes: u64,
    pub user_edited: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportThumbnailResult {
    pub export_id: String,
    pub status: String,
    pub metadata: ExportMetadata,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HookSuggestionRequest {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub transcript: Option<String>,
    #[serde(default)]
    pub clip_context: Option<String>,
    #[serde(default)]
    pub highlight_reason: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default = "default_hook_lang")]
    pub language: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HookSuggestionItem {
    pub hook_type: String,
    pub text: String,
    pub rationale: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ThumbnailSignature {
    pub document_id: String,
    pub dhash: u64,
    pub dominant_colors: Vec<[u8; 3]>,
    pub template_id: Option<String>,
    pub pack: Option<String>,
    pub face_rect: Option<NormalizedRect>,
    pub text_rect: Option<NormalizedRect>,
    pub hook_text: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProjectThumbnailManifest {
    pub project_id: String,
    #[serde(default)]
    pub active_document_id: Option<String>,
    #[serde(default)]
    pub active_export_path: Option<String>,
    #[serde(default)]
    pub active_export_url: Option<String>,
    #[serde(default)]
    pub saved_documents: Vec<String>,
    #[serde(default)]
    pub custom_templates: Vec<ThumbnailTemplate>,
    #[serde(default)]
    pub brand_kit: Option<BrandKit>,
    #[serde(default)]
    pub history_signatures: Vec<ThumbnailSignature>,
    #[serde(default)]
    pub exports: Vec<ExportMetadata>,
}
