//! Versioned data model for the ClipForge Gaming Motion Engine (PRD v1.0).
//!
//! Completely isolated from `ClipStyle` and `SemanticMotionPlan`:
//! - Models one baked-in source video branched into derived crops (`gameplay`, `facecam`, etc.)
//! - Locks output canvas to portrait 9:16 (1080 x 1920)
//! - Stores normalized `0.0..=1.0` coordinates and validates bounds at the model boundary
//! - Preserves manual overrides and locked segments during AI re-analysis.

use serde::{Deserialize, Serialize};
use std::fmt;

pub const GAMING_COMPOSITION_SCHEMA_VERSION: u32 = 1;
pub const LOCKED_CANVAS_ASPECT_RATIO: &str = "9:16";
pub const LOCKED_CANVAS_WIDTH: u32 = 1080;
pub const LOCKED_CANVAS_HEIGHT: u32 = 1920;
pub const DEFAULT_ANALYSIS_VERSION: &str = "gaming-analysis-v1";
pub const MAX_TRANSITION_DURATION_MS: u32 = 2000;

/// Locked 9:16 output canvas specification.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CanvasSpec {
    #[serde(default = "default_aspect_ratio")]
    pub aspect_ratio: String,
    #[serde(default = "default_canvas_width")]
    pub width: u32,
    #[serde(default = "default_canvas_height")]
    pub height: u32,
    #[serde(default = "default_true")]
    pub locked: bool,
}

impl Default for CanvasSpec {
    fn default() -> Self {
        Self {
            aspect_ratio: LOCKED_CANVAS_ASPECT_RATIO.to_string(),
            width: LOCKED_CANVAS_WIDTH,
            height: LOCKED_CANVAS_HEIGHT,
            locked: true,
        }
    }
}

fn default_aspect_ratio() -> String {
    LOCKED_CANVAS_ASPECT_RATIO.to_string()
}

fn default_canvas_width() -> u32 {
    LOCKED_CANVAS_WIDTH
}

fn default_canvas_height() -> u32 {
    LOCKED_CANVAS_HEIGHT
}

fn default_true() -> bool {
    true
}

fn default_one() -> f32 {
    1.0
}

fn default_anchor() -> [f32; 2] {
    [0.5, 0.5]
}

fn default_schema_version() -> u32 {
    GAMING_COMPOSITION_SCHEMA_VERSION
}

fn default_analysis_version() -> String {
    DEFAULT_ANALYSIS_VERSION.to_string()
}

/// Normalized rectangle in `0.0..=1.0` relative to source frame or output canvas.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct NormalizedRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl NormalizedRect {
    pub fn full() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            width: 1.0,
            height: 1.0,
        }
    }

    /// Clamp coordinates and size into valid `0.0..=1.0` bounds without exceeding `1.0`.
    pub fn clamped(self) -> Self {
        let min_dim = 1e-4_f32;
        let w = if self.width.is_finite() {
            self.width.clamp(min_dim, 1.0)
        } else {
            1.0
        };
        let h = if self.height.is_finite() {
            self.height.clamp(min_dim, 1.0)
        } else {
            1.0
        };
        let x = if self.x.is_finite() {
            self.x.clamp(0.0, (1.0 - w).max(0.0))
        } else {
            0.0
        };
        let y = if self.y.is_finite() {
            self.y.clamp(0.0, (1.0 - h).max(0.0))
        } else {
            0.0
        };
        Self {
            x,
            y,
            width: w,
            height: h,
        }
    }

    pub fn validate(&self, field: &str) -> Result<(), CompositionValidationError> {
        let vals = [self.x, self.y, self.width, self.height];
        if vals.iter().any(|v| !v.is_finite()) {
            return Err(CompositionValidationError::new(
                field,
                "coordinates must be finite numbers",
            ));
        }
        if self.x < 0.0 || self.y < 0.0 || self.width <= 0.0 || self.height <= 0.0 {
            return Err(CompositionValidationError::new(
                field,
                "x/y must be >= 0.0 and width/height must be > 0.0",
            ));
        }
        if self.x + self.width > 1.0001 || self.y + self.height > 1.0001 {
            return Err(CompositionValidationError::new(
                field,
                "rectangle exceeds normalized 0.0..=1.0 bounds",
            ));
        }
        Ok(())
    }

    /// Convert to integer pixel `(x, y, w, h)` for a target frame size, clamping inside frame.
    pub fn to_pixels(&self, frame_w: u32, frame_h: u32) -> (u32, u32, u32, u32) {
        let c = self.clamped();
        let fw = frame_w.max(2) as f32;
        let fh = frame_h.max(2) as f32;
        let x = (c.x * fw).round().clamp(0.0, fw - 2.0) as u32;
        let y = (c.y * fh).round().clamp(0.0, fh - 2.0) as u32;
        let w = (c.width * fw).round().clamp(2.0, (frame_w - x) as f32) as u32;
        let h = (c.height * fh).round().clamp(2.0, (frame_h - y) as f32) as u32;
        (x, y, w, h)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum RegionSource {
    #[default]
    Auto,
    Manual,
    Fallback,
}

/// Detected or manually calibrated region in the baked-in source video.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DetectedRegion {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    #[serde(default)]
    pub confidence: f32,
    #[serde(default)]
    pub source: RegionSource,
}

impl DetectedRegion {
    pub fn rect(&self) -> NormalizedRect {
        NormalizedRect {
            x: self.x,
            y: self.y,
            width: self.width,
            height: self.height,
        }
    }

    pub fn validate(&self, field: &str) -> Result<(), CompositionValidationError> {
        self.rect().validate(field)?;
        if !self.confidence.is_finite() || !(0.0..=1.0).contains(&self.confidence) {
            return Err(CompositionValidationError::new(
                field,
                "confidence must be within 0.0..=1.0",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct SourceAnalysis {
    pub source_id: String,
    #[serde(default)]
    pub facecam_region: Option<DetectedRegion>,
    #[serde(default)]
    pub gameplay_region: Option<DetectedRegion>,
    #[serde(default = "default_analysis_version")]
    pub analysis_version: String,
}

/// Eight initial composition layouts defined in PRD §5.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum CompositionLayout {
    #[default]
    OriginalFit,
    ClassicGrid,
    GameplayFocus,
    FacecamFocus,
    FacecamPip,
    AsymmetricSplit,
    TripleZone,
    ClutchFocus,
}

/// Transition types defined in PRD §6.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum TransitionKind {
    #[default]
    Cut,
    SmoothScale,
    Slide,
    MaskReveal,
    ImpactCut,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum EasingKind {
    #[default]
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct CompositionTransition {
    #[serde(rename = "type", default)]
    pub kind: TransitionKind,
    #[serde(default)]
    pub duration_ms: u32,
    #[serde(default)]
    pub easing: EasingKind,
}

impl CompositionTransition {
    pub fn cut() -> Self {
        Self {
            kind: TransitionKind::Cut,
            duration_ms: 0,
            easing: EasingKind::Linear,
        }
    }

    pub fn validate(&self, field: &str) -> Result<(), CompositionValidationError> {
        if self.kind == TransitionKind::Cut && self.duration_ms != 0 {
            return Err(CompositionValidationError::new(
                field,
                "cut transition must have duration_ms == 0",
            ));
        }
        if self.duration_ms > MAX_TRANSITION_DURATION_MS {
            return Err(CompositionValidationError::new(
                field,
                format!("duration_ms must be <= {MAX_TRANSITION_DURATION_MS}"),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum LayerSourceRegion {
    #[default]
    Gameplay,
    Facecam,
    FullSource,
    InfoPanel,
}

/// One layer inside a composition segment (e.g., gameplay base + facecam PiP).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CompositionLayer {
    pub id: String,
    #[serde(default)]
    pub source_region: LayerSourceRegion,
    /// Optional explicit normalized crop rectangle in the source video (`0.0..=1.0`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop_rect: Option<NormalizedRect>,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    #[serde(default = "default_one")]
    pub scale: f32,
    #[serde(default)]
    pub rotation_deg: f32,
    #[serde(default = "default_one")]
    pub opacity: f32,
    #[serde(default = "default_anchor")]
    pub anchor: [f32; 2],
    #[serde(default)]
    pub z_index: i32,
    #[serde(default)]
    pub corner_radius: f32,
    #[serde(default)]
    pub border_width: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border_color: Option<String>,
    #[serde(default)]
    pub shadow: f32,
}

impl CompositionLayer {
    pub fn canvas_rect(&self) -> NormalizedRect {
        NormalizedRect {
            x: self.x,
            y: self.y,
            width: self.width,
            height: self.height,
        }
    }

    pub fn validate(&self, field: &str) -> Result<(), CompositionValidationError> {
        if self.id.trim().is_empty() {
            return Err(CompositionValidationError::new(
                field,
                "layer id must not be empty",
            ));
        }
        self.canvas_rect().validate(field)?;
        if let Some(crop) = &self.crop_rect {
            crop.validate(&format!("{field}.crop_rect"))?;
        }
        if !self.scale.is_finite() || self.scale <= 0.0 || self.scale > 5.0 {
            return Err(CompositionValidationError::new(
                field,
                "scale must be finite and within (0.0, 5.0]",
            ));
        }
        if !self.opacity.is_finite() || !(0.0..=1.0).contains(&self.opacity) {
            return Err(CompositionValidationError::new(
                field,
                "opacity must be within 0.0..=1.0",
            ));
        }
        if !self.corner_radius.is_finite() || !(0.0..=0.5).contains(&self.corner_radius) {
            return Err(CompositionValidationError::new(
                field,
                "corner_radius must be within 0.0..=0.5",
            ));
        }
        if !self.border_width.is_finite() || !(0.0..=0.1).contains(&self.border_width) {
            return Err(CompositionValidationError::new(
                field,
                "border_width must be within 0.0..=0.1",
            ));
        }
        if !self.shadow.is_finite() || !(0.0..=1.0).contains(&self.shadow) {
            return Err(CompositionValidationError::new(
                field,
                "shadow must be within 0.0..=1.0",
            ));
        }
        Ok(())
    }
}

/// Keyframe relative to segment start (`time_ms` in `0..=(end_ms - start_ms)`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LayerKeyframe {
    pub layer_id: String,
    pub time_ms: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f32>,
    #[serde(default)]
    pub easing: EasingKind,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum SegmentOrigin {
    #[default]
    Ai,
    Manual,
}

/// Separate confidence & safety scores per PRD §8.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct ConfidenceScores {
    #[serde(default)]
    pub event_confidence: f32,
    #[serde(default)]
    pub facecam_tracking_confidence: f32,
    #[serde(default)]
    pub gameplay_region_confidence: f32,
    #[serde(default)]
    pub composition_fit_score: f32,
    #[serde(default)]
    pub hud_occlusion_risk: f32,
    #[serde(default)]
    pub transition_suitability: f32,
    #[serde(default)]
    pub temporal_stability: f32,
}

impl ConfidenceScores {
    pub fn validate(&self, field: &str) -> Result<(), CompositionValidationError> {
        let items = [
            ("event_confidence", self.event_confidence),
            ("facecam_tracking_confidence", self.facecam_tracking_confidence),
            ("gameplay_region_confidence", self.gameplay_region_confidence),
            ("composition_fit_score", self.composition_fit_score),
            ("hud_occlusion_risk", self.hud_occlusion_risk),
            ("transition_suitability", self.transition_suitability),
            ("temporal_stability", self.temporal_stability),
        ];
        for (name, val) in items {
            if !val.is_finite() || !(0.0..=1.0).contains(&val) {
                return Err(CompositionValidationError::new(
                    format!("{field}.{name}"),
                    "score must be within 0.0..=1.0",
                ));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CompositionSegment {
    pub id: String,
    pub start_ms: u32,
    pub end_ms: u32,
    #[serde(default)]
    pub layout: CompositionLayout,
    #[serde(default)]
    pub origin: SegmentOrigin,
    #[serde(default)]
    pub confidence: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scores: Option<ConfidenceScores>,
    #[serde(default)]
    pub locked: bool,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub revision: u64,
    #[serde(default)]
    pub transition_in: CompositionTransition,
    #[serde(default)]
    pub transition_out: CompositionTransition,
    #[serde(default)]
    pub layers: Vec<CompositionLayer>,
    #[serde(default)]
    pub keyframes: Vec<LayerKeyframe>,
    #[serde(default)]
    pub evidence: Vec<String>,
    #[serde(default)]
    pub warnings: Vec<String>,
}

impl CompositionSegment {
    pub fn duration_ms(&self) -> u32 {
        self.end_ms.saturating_sub(self.start_ms)
    }

    pub fn is_protected_from_ai(&self) -> bool {
        self.locked || self.origin == SegmentOrigin::Manual
    }

    pub fn validate(&self, field: &str) -> Result<(), CompositionValidationError> {
        if self.id.trim().is_empty() {
            return Err(CompositionValidationError::new(
                field,
                "segment id must not be empty",
            ));
        }
        if self.start_ms >= self.end_ms {
            return Err(CompositionValidationError::new(
                field,
                "start_ms must be < end_ms",
            ));
        }
        if !self.confidence.is_finite() || !(0.0..=1.0).contains(&self.confidence) {
            return Err(CompositionValidationError::new(
                format!("{field}.confidence"),
                "confidence must be within 0.0..=1.0",
            ));
        }
        if let Some(scores) = &self.scores {
            scores.validate(&format!("{field}.scores"))?;
        }
        self.transition_in
            .validate(&format!("{field}.transition_in"))?;
        self.transition_out
            .validate(&format!("{field}.transition_out"))?;
        for (i, layer) in self.layers.iter().enumerate() {
            layer.validate(&format!("{field}.layers[{i}]"))?;
        }
        let dur = self.duration_ms();
        for (i, kf) in self.keyframes.iter().enumerate() {
            if kf.time_ms > dur {
                return Err(CompositionValidationError::new(
                    format!("{field}.keyframes[{i}]"),
                    "keyframe time_ms exceeds segment duration",
                ));
            }
        }
        Ok(())
    }
}

/// Top-level versioned composition plan for a gaming clip.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GamingCompositionPlan {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion_template_id: Option<String>,
    #[serde(default)]
    pub canvas: CanvasSpec,
    #[serde(default)]
    pub source_analysis: SourceAnalysis,
    #[serde(default)]
    pub segments: Vec<CompositionSegment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub motion_sequences: Vec<crate::gaming_motion_template::MotionSequence>,
}

impl Default for GamingCompositionPlan {
    fn default() -> Self {
        Self {
            schema_version: GAMING_COMPOSITION_SCHEMA_VERSION,
            template_id: None,
            motion_template_id: None,
            canvas: CanvasSpec::default(),
            source_analysis: SourceAnalysis::default(),
            segments: Vec::new(),
            motion_sequences: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompositionValidationError {
    pub field: String,
    pub message: String,
}

impl CompositionValidationError {
    pub fn new(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            field: field.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for CompositionValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.field, self.message)
    }
}

impl GamingCompositionPlan {
    /// Parse a versioned JSON plan and reject unsupported future schema versions.
    pub fn parse_and_migrate(value: &serde_json::Value) -> Result<Self, String> {
        let ver = value
            .get("schema_version")
            .and_then(|v| v.as_u64())
            .unwrap_or(GAMING_COMPOSITION_SCHEMA_VERSION as u64);
        if ver == 0 || ver > GAMING_COMPOSITION_SCHEMA_VERSION as u64 {
            return Err(format!("unsupported gaming composition schema_version: {ver}"));
        }
        serde_json::from_value::<Self>(value.clone()).map_err(|e| e.to_string())
    }

    /// Validate canvas lock (9:16 1080x1920), bounds, segment timing, and non-overlap.
    pub fn validate(&self) -> Result<(), Vec<CompositionValidationError>> {
        let mut errs = Vec::new();
        if self.schema_version == 0 || self.schema_version > GAMING_COMPOSITION_SCHEMA_VERSION {
            errs.push(CompositionValidationError::new(
                "schema_version",
                "unsupported schema_version",
            ));
        }
        if self.canvas.aspect_ratio != LOCKED_CANVAS_ASPECT_RATIO
            || self.canvas.width != LOCKED_CANVAS_WIDTH
            || self.canvas.height != LOCKED_CANVAS_HEIGHT
            || !self.canvas.locked
        {
            errs.push(CompositionValidationError::new(
                "canvas",
                "output canvas must be locked to 9:16 (1080x1920)",
            ));
        }
        if let Some(fc) = &self.source_analysis.facecam_region {
            if let Err(e) = fc.validate("source_analysis.facecam_region") {
                errs.push(e);
            }
        }
        if let Some(gp) = &self.source_analysis.gameplay_region {
            if let Err(e) = gp.validate("source_analysis.gameplay_region") {
                errs.push(e);
            }
        }

        for (i, seg) in self.segments.iter().enumerate() {
            if let Err(e) = seg.validate(&format!("segments[{i}]")) {
                errs.push(e);
            }
        }

        let mut enabled: Vec<&CompositionSegment> =
            self.segments.iter().filter(|s| s.enabled).collect();
        enabled.sort_by_key(|s| (s.start_ms, s.end_ms));
        for pair in enabled.windows(2) {
            if pair[0].end_ms > pair[1].start_ms {
                errs.push(CompositionValidationError::new(
                    "segments",
                    format!(
                        "enabled segments '{}' and '{}' overlap ({} > {})",
                        pair[0].id, pair[1].id, pair[0].end_ms, pair[1].start_ms
                    ),
                ));
            }
        }

        if errs.is_empty() {
            Ok(())
        } else {
            Err(errs)
        }
    }

    /// Split a segment at `split_ms`, clamping keyframes to each half and bumping revision.
    pub fn split_segment(&mut self, segment_id: &str, split_ms: u32, new_id: String) -> bool {
        let Some(idx) = self.segments.iter().position(|s| s.id == segment_id) else {
            return false;
        };
        let orig = &self.segments[idx];
        if split_ms <= orig.start_ms || split_ms >= orig.end_ms {
            return false;
        }
        let left_dur = split_ms - orig.start_ms;
        let mut left = orig.clone();
        left.end_ms = split_ms;
        left.transition_out = CompositionTransition::cut();
        left.keyframes.retain(|kf| kf.time_ms <= left_dur);
        left.origin = SegmentOrigin::Manual;
        left.revision += 1;

        let mut right = orig.clone();
        right.id = new_id;
        right.start_ms = split_ms;
        right.transition_in = CompositionTransition::cut();
        right.keyframes = orig
            .keyframes
            .iter()
            .filter(|kf| kf.time_ms >= left_dur)
            .map(|kf| {
                let mut cloned = kf.clone();
                cloned.time_ms -= left_dur;
                cloned
            })
            .collect();
        right.origin = SegmentOrigin::Manual;
        right.revision += 1;

        self.segments[idx] = left;
        self.segments.insert(idx + 1, right);
        true
    }

    /// Trim a segment and clamp its keyframes to the new duration.
    pub fn trim_segment(&mut self, segment_id: &str, new_start_ms: u32, new_end_ms: u32) -> bool {
        if new_start_ms >= new_end_ms {
            return false;
        }
        let Some(seg) = self.segments.iter_mut().find(|s| s.id == segment_id) else {
            return false;
        };
        let old_start = seg.start_ms;
        seg.start_ms = new_start_ms;
        seg.end_ms = new_end_ms;
        let new_dur = seg.duration_ms();
        let shift_back = new_start_ms.saturating_sub(old_start);
        seg.keyframes = seg
            .keyframes
            .iter()
            .filter_map(|kf| {
                if kf.time_ms < shift_back {
                    None
                } else {
                    let t = (kf.time_ms - shift_back).min(new_dur);
                    let mut out = kf.clone();
                    out.time_ms = t;
                    Some(out)
                }
            })
            .collect();
        seg.origin = SegmentOrigin::Manual;
        seg.revision += 1;
        true
    }

    /// Merge fresh AI suggestions without ever overwriting locked or manual segments (PRD §7F).
    /// Partially overlapping AI segments are trimmed around protected segments so no timeline gaps
    /// are introduced (which would otherwise cause audio/video lip-sync drift).
    pub fn merge_ai_suggestions(&mut self, ai_suggestions: Vec<CompositionSegment>) {
        let protected: Vec<CompositionSegment> = self
            .segments
            .iter()
            .filter(|s| s.is_protected_from_ai())
            .cloned()
            .collect();

        let mut merged = protected.clone();
        for mut cand in ai_suggestions {
            cand.origin = SegmentOrigin::Ai;
            let orig_start = cand.start_ms;
            let mut pieces: Vec<(u32, u32)> = vec![(cand.start_ms, cand.end_ms)];
            for p in protected.iter().filter(|p| p.enabled && p.start_ms < p.end_ms) {
                let mut next_pieces = Vec::with_capacity(pieces.len());
                for (a, b) in pieces {
                    if p.end_ms <= a || p.start_ms >= b {
                        next_pieces.push((a, b));
                    } else {
                        if a < p.start_ms {
                            next_pieces.push((a, p.start_ms));
                        }
                        if p.end_ms < b {
                            next_pieces.push((p.end_ms, b));
                        }
                    }
                }
                pieces = next_pieces;
            }

            let multi = pieces.len() > 1;
            for (idx, (ps, pe)) in pieces.into_iter().enumerate() {
                if pe <= ps {
                    continue;
                }
                let mut seg = cand.clone();
                if multi {
                    seg.id = format!("{}_{}", cand.id, idx + 1);
                }
                seg.start_ms = ps;
                seg.end_ms = pe;
                let shift_back = ps.saturating_sub(orig_start);
                let new_dur = pe - ps;
                for kf in &mut seg.keyframes {
                    kf.time_ms = kf.time_ms.saturating_sub(shift_back).min(new_dur);
                }
                merged.push(seg);
            }
        }
        merged.sort_by_key(|s| (s.start_ms, s.end_ms));
        self.segments = merged;
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EvaluatedLayerState {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub scale: f32,
    pub opacity: f32,
}

/// Evaluate normalized easing curve `t` in `0.0..=1.0`.
pub fn eval_easing(t: f32, easing: EasingKind) -> f32 {
    let t = t.clamp(0.0, 1.0);
    match easing {
        EasingKind::Linear => t,
        EasingKind::EaseIn => t * t,
        EasingKind::EaseOut => 1.0 - (1.0 - t) * (1.0 - t),
        EasingKind::EaseInOut => {
            if t < 0.5 {
                2.0 * t * t
            } else {
                1.0 - (-2.0 * t + 2.0).powi(2) / 2.0
            }
        }
    }
}

/// Interpolate a layer's normalized properties at `local_ms` within a segment.
pub fn interpolate_layer_state(
    layer: &CompositionLayer,
    keyframes: &[LayerKeyframe],
    local_ms: u32,
) -> EvaluatedLayerState {
    let mut kfs: Vec<&LayerKeyframe> = keyframes
        .iter()
        .filter(|k| k.layer_id == layer.id)
        .collect();
    kfs.sort_by_key(|k| k.time_ms);

    let base = EvaluatedLayerState {
        x: layer.x,
        y: layer.y,
        width: layer.width,
        height: layer.height,
        scale: layer.scale,
        opacity: layer.opacity,
    };
    if kfs.is_empty() {
        return base;
    }

    let state_of = |k: &LayerKeyframe| EvaluatedLayerState {
        x: k.x.unwrap_or(layer.x),
        y: k.y.unwrap_or(layer.y),
        width: k.width.unwrap_or(layer.width),
        height: k.height.unwrap_or(layer.height),
        scale: k.scale.unwrap_or(layer.scale).clamp(0.25, 2.5),
        opacity: k.opacity.unwrap_or(layer.opacity).clamp(0.0, 1.0),
    };

    if local_ms <= kfs[0].time_ms {
        let first = state_of(kfs[0]);
        if kfs[0].time_ms == 0 {
            return first;
        }
        let u = eval_easing(local_ms as f32 / kfs[0].time_ms as f32, kfs[0].easing);
        return lerp_state(base, first, u);
    }

    for win in kfs.windows(2) {
        let (a, b) = (win[0], win[1]);
        if local_ms <= b.time_ms {
            let span = (b.time_ms - a.time_ms).max(1) as f32;
            let u = eval_easing((local_ms - a.time_ms) as f32 / span, b.easing);
            return lerp_state(state_of(a), state_of(b), u);
        }
    }

    state_of(kfs[kfs.len() - 1])
}

fn lerp_state(a: EvaluatedLayerState, b: EvaluatedLayerState, u: f32) -> EvaluatedLayerState {
    let lerp = |p: f32, q: f32| p + (q - p) * u;
    EvaluatedLayerState {
        x: lerp(a.x, b.x).clamp(0.0, 1.0),
        y: lerp(a.y, b.y).clamp(0.0, 1.0),
        width: lerp(a.width, b.width).clamp(0.01, 1.0),
        height: lerp(a.height, b.height).clamp(0.01, 1.0),
        scale: lerp(a.scale, b.scale).clamp(0.25, 2.5),
        opacity: lerp(a.opacity, b.opacity).clamp(0.0, 1.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_pip_segment(id: &str, start_ms: u32, end_ms: u32) -> CompositionSegment {
        CompositionSegment {
            id: id.to_string(),
            start_ms,
            end_ms,
            layout: CompositionLayout::FacecamPip,
            origin: SegmentOrigin::Ai,
            confidence: 0.88,
            scores: Some(ConfidenceScores {
                event_confidence: 0.85,
                facecam_tracking_confidence: 0.91,
                gameplay_region_confidence: 0.80,
                composition_fit_score: 0.88,
                hud_occlusion_risk: 0.15,
                transition_suitability: 0.90,
                temporal_stability: 0.92,
            }),
            locked: false,
            enabled: true,
            revision: 1,
            transition_in: CompositionTransition {
                kind: TransitionKind::SmoothScale,
                duration_ms: 350,
                easing: EasingKind::EaseOut,
            },
            transition_out: CompositionTransition::cut(),
            layers: vec![
                CompositionLayer {
                    id: "gameplay_layer".to_string(),
                    source_region: LayerSourceRegion::Gameplay,
                    crop_rect: Some(NormalizedRect::full()),
                    x: 0.0,
                    y: 0.0,
                    width: 1.0,
                    height: 1.0,
                    scale: 1.0,
                    rotation_deg: 0.0,
                    opacity: 1.0,
                    anchor: [0.5, 0.5],
                    z_index: 0,
                    corner_radius: 0.0,
                    border_width: 0.0,
                    border_color: None,
                    shadow: 0.0,
                },
                CompositionLayer {
                    id: "facecam_layer".to_string(),
                    source_region: LayerSourceRegion::Facecam,
                    crop_rect: Some(NormalizedRect {
                        x: 0.68,
                        y: 0.04,
                        width: 0.27,
                        height: 0.25,
                    }),
                    x: 0.70,
                    y: 0.70,
                    width: 0.25,
                    height: 0.20,
                    scale: 1.0,
                    rotation_deg: 0.0,
                    opacity: 1.0,
                    anchor: [0.5, 0.5],
                    z_index: 1,
                    corner_radius: 0.025,
                    border_width: 0.003,
                    border_color: Some("#00E5FF".to_string()),
                    shadow: 0.2,
                },
            ],
            keyframes: vec![LayerKeyframe {
                layer_id: "facecam_layer".to_string(),
                time_ms: 1000,
                x: Some(0.70),
                y: Some(0.68),
                width: None,
                height: None,
                scale: Some(1.05),
                opacity: None,
                easing: EasingKind::EaseOut,
            }],
            evidence: vec!["facecam_reaction".to_string()],
            warnings: vec![],
        }
    }

    #[test]
    fn valid_plan_passes_validation_and_roundtrips_json() {
        let plan = GamingCompositionPlan {
            schema_version: 1,
            template_id: Some("gaming_neon_pulse".to_string()),
            motion_template_id: None,
            canvas: CanvasSpec::default(),
            source_analysis: SourceAnalysis {
                source_id: "source_001".to_string(),
                facecam_region: Some(DetectedRegion {
                    x: 0.68,
                    y: 0.04,
                    width: 0.27,
                    height: 0.25,
                    confidence: 0.91,
                    source: RegionSource::Auto,
                }),
                gameplay_region: Some(DetectedRegion {
                    x: 0.0,
                    y: 0.0,
                    width: 1.0,
                    height: 1.0,
                    confidence: 0.72,
                    source: RegionSource::Auto,
                }),
                analysis_version: DEFAULT_ANALYSIS_VERSION.to_string(),
            },
            segments: vec![sample_pip_segment("comp_001", 0, 3000)],
            motion_sequences: vec![],
        };
        assert!(plan.validate().is_ok());

        let json = serde_json::to_value(&plan).unwrap();
        let decoded = GamingCompositionPlan::parse_and_migrate(&json).unwrap();
        assert_eq!(decoded, plan);
    }

    #[test]
    fn rejects_unlocked_or_non_9_16_canvas_and_invalid_bounds() {
        let mut plan = GamingCompositionPlan::default();
        plan.canvas.width = 1920;
        plan.canvas.height = 1080;
        plan.canvas.aspect_ratio = "16:9".to_string();
        plan.segments.push(sample_pip_segment("bad_seg", 0, 2000));
        plan.segments[0].layers[1].x = 0.9;
        plan.segments[0].layers[1].width = 0.25; // 0.9 + 0.25 > 1.0

        let errs = plan.validate().unwrap_err();
        assert!(errs.iter().any(|e| e.field == "canvas"));
        assert!(errs.iter().any(|e| e.field.contains("layers[1]")));
    }

    #[test]
    fn rejects_unsupported_schema_version() {
        let json = serde_json::json!({ "schema_version": 99 });
        let err = GamingCompositionPlan::parse_and_migrate(&json).unwrap_err();
        assert!(err.contains("unsupported"));
    }

    #[test]
    fn split_and_trim_preserve_valid_keyframes_and_mark_manual() {
        let mut plan = GamingCompositionPlan::default();
        plan.segments.push(sample_pip_segment("comp_001", 0, 4000));
        assert!(plan.split_segment("comp_001", 1500, "comp_002".to_string()));
        assert_eq!(plan.segments.len(), 2);
        assert_eq!(plan.segments[0].end_ms, 1500);
        assert_eq!(plan.segments[0].keyframes.len(), 1);
        assert_eq!(plan.segments[0].origin, SegmentOrigin::Manual);
        assert_eq!(plan.segments[1].start_ms, 1500);
        assert_eq!(plan.segments[1].keyframes.len(), 0);
        assert!(plan.validate().is_ok());

        assert!(plan.trim_segment("comp_001", 500, 1400));
        assert_eq!(plan.segments[0].duration_ms(), 900);
        assert_eq!(plan.segments[0].keyframes[0].time_ms, 500);
        assert!(plan.validate().is_ok());
    }

    #[test]
    fn ai_merge_never_overwrites_locked_or_manual_segments() {
        let mut manual = sample_pip_segment("manual_1", 1000, 4000);
        manual.origin = SegmentOrigin::Manual;

        let mut locked = sample_pip_segment("locked_1", 6000, 8000);
        locked.locked = true;

        let old_ai = sample_pip_segment("old_ai", 8000, 10000);

        let mut plan = GamingCompositionPlan {
            segments: vec![manual.clone(), locked.clone(), old_ai],
            ..Default::default()
        };

        let fresh_ai = vec![
            sample_pip_segment("ai_overlap_manual", 2000, 5000),
            sample_pip_segment("ai_overlap_locked", 5500, 7000),
            sample_pip_segment("ai_safe", 8500, 11000),
        ];
        plan.merge_ai_suggestions(fresh_ai);

        let ids: Vec<&str> = plan.segments.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "manual_1",
                "ai_overlap_manual",
                "ai_overlap_locked",
                "locked_1",
                "ai_safe",
            ]
        );
        assert_eq!((plan.segments[0].start_ms, plan.segments[0].end_ms), (1000, 4000));
        assert_eq!((plan.segments[1].start_ms, plan.segments[1].end_ms), (4000, 5000));
        assert_eq!((plan.segments[2].start_ms, plan.segments[2].end_ms), (5500, 6000));
        assert_eq!((plan.segments[3].start_ms, plan.segments[3].end_ms), (6000, 8000));
        assert_eq!((plan.segments[4].start_ms, plan.segments[4].end_ms), (8500, 11000));
        assert!(plan.validate().is_ok());
    }

    #[test]
    fn keyframe_interpolation_respects_easing_and_bounds() {
        let seg = sample_pip_segment("kf_1", 0, 2000);
        let layer = &seg.layers[1];
        let mid = interpolate_layer_state(layer, &seg.keyframes, 500);
        // EaseOut at t=0.5 gives u=0.75, so scale moves 75% from 1.0 -> 1.05 = 1.0375
        assert!((mid.scale - 1.0375).abs() < 1e-3);
        let end = interpolate_layer_state(layer, &seg.keyframes, 1500);
        assert!((end.scale - 1.05).abs() < 1e-4);
    }
}
