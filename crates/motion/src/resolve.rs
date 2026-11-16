use crate::spec::{
    Anchor, AnimIn, AnimOut, BeatContent, CameraKeyframe, ChoreographyItem, ColorToken,
    CompositionFamily, Ease, EmphasisAnnotation, FontToken, FrameShape, Layer, LayerKind,
    MotionAxes, SemanticMotionPlan, Shake, TransitionSpec, VideoTransform,
};
use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::Path;

/// Model timestamp kata sederhana dari Whisper/DB
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WordTimestamp {
    pub word: String,
    pub start_ms: u32,
    pub end_ms: u32,
}

/// Token Style Pack Palette
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StylePackPalette {
    pub paper: String,
    pub ink: String,
    pub accent: String,
    #[serde(default)]
    pub accent2: Option<String>,
    #[serde(default)]
    pub muted: Option<String>,
    #[serde(default)]
    pub good: Option<String>,
    #[serde(default)]
    pub bad: Option<String>,
}

/// Token Style Pack Background
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StylePackBackground {
    pub kind: String,
    pub center: String,
    pub edge: String,
    #[serde(default)]
    pub grain: Option<f32>,
}

/// Token Style Pack Fonts
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StylePackFonts {
    pub title: String,
    pub label: String,
    pub quote: String,
    #[serde(default)]
    pub mono: Option<String>,
}

/// Token Style Pack Motion Rules
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct StylePackMotion {
    pub ease_default: Option<String>,
    pub stagger_ms: Option<[u32; 2]>,
    pub dur_ms: Option<[u32; 2]>,
    pub max_simultaneous: Option<u32>,
}

/// Style Pack lengkap
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StylePack {
    pub id: String,
    pub version: u32,
    pub name: String,
    pub palette: StylePackPalette,
    pub background: StylePackBackground,
    pub fonts: StylePackFonts,
    #[serde(default)]
    pub motion: StylePackMotion,
}

impl StylePack {
    /// Load style pack dari file json
    pub fn from_file<P: AsRef<Path>>(path: P) -> Result<Self, String> {
        let content = std::fs::read_to_string(path.as_ref())
            .map_err(|e| format!("Gagal membaca style pack {}: {}", path.as_ref().display(), e))?;
        serde_json::from_str(&content)
            .map_err(|e| format!("Gagal mem-parse JSON style pack {}: {}", path.as_ref().display(), e))
    }

    /// Default Editorial Light
    pub fn default_editorial_light() -> Self {
        Self {
            id: "editorial_light".to_string(),
            version: 1,
            name: "Editorial Light".to_string(),
            palette: StylePackPalette {
                paper: "#EFEFEF".to_string(),
                ink: "#111111".to_string(),
                accent: "#E11D2E".to_string(),
                accent2: Some("#F5B800".to_string()),
                muted: Some("#6B6B6B".to_string()),
                good: Some("#10B981".to_string()),
                bad: Some("#EF4444".to_string()),
            },
            background: StylePackBackground {
                kind: "vignette_radial".to_string(),
                center: "#EFEFEF".to_string(),
                edge: "#BDBDBD".to_string(),
                grain: Some(0.04),
            },
            fonts: StylePackFonts {
                title: "Montserrat-Black".to_string(),
                label: "Montserrat-Bold".to_string(),
                quote: "PlayfairDisplay-Italic".to_string(),
                mono: Some("GeistMono-Regular".to_string()),
            },
            motion: StylePackMotion {
                ease_default: Some("out_expo".to_string()),
                stagger_ms: Some([60, 110]),
                dur_ms: Some([260, 520]),
                max_simultaneous: Some(4),
            },
        }
    }

    /// Default Editorial Dark
    pub fn default_editorial_dark() -> Self {
        Self {
            id: "editorial_dark".to_string(),
            version: 1,
            name: "Editorial Dark".to_string(),
            palette: StylePackPalette {
                paper: "#0D0D11".to_string(),
                ink: "#F8FAFC".to_string(),
                accent: "#F59E0B".to_string(),
                accent2: Some("#EC4899".to_string()),
                muted: Some("#94A3B8".to_string()),
                good: Some("#10B981".to_string()),
                bad: Some("#EF4444".to_string()),
            },
            background: StylePackBackground {
                kind: "vignette_radial".to_string(),
                center: "#1E1E24".to_string(),
                edge: "#0A0A0C".to_string(),
                grain: Some(0.03),
            },
            fonts: StylePackFonts {
                title: "Montserrat-Black".to_string(),
                label: "Montserrat-Bold".to_string(),
                quote: "PlayfairDisplay-Italic".to_string(),
                mono: Some("GeistMono-Regular".to_string()),
            },
            motion: StylePackMotion {
                ease_default: Some("out_expo".to_string()),
                stagger_ms: Some([60, 110]),
                dur_ms: Some([260, 520]),
                max_simultaneous: Some(4),
            },
        }
    }

    /// Default Paper Calm
    pub fn default_paper_calm() -> Self {
        Self {
            id: "paper_calm".to_string(),
            version: 1,
            name: "Paper Calm".to_string(),
            palette: StylePackPalette {
                paper: "#FDFBF7".to_string(),
                ink: "#1F2937".to_string(),
                accent: "#0D9488".to_string(),
                accent2: Some("#D97706".to_string()),
                muted: Some("#78716C".to_string()),
                good: Some("#10B981".to_string()),
                bad: Some("#EF4444".to_string()),
            },
            background: StylePackBackground {
                kind: "paper_grain".to_string(),
                center: "#FDFBF7".to_string(),
                edge: "#E7E5E4".to_string(),
                grain: Some(0.05),
            },
            fonts: StylePackFonts {
                title: "PlayfairDisplay-Italic".to_string(),
                label: "Montserrat-Bold".to_string(),
                quote: "PlayfairDisplay-Italic".to_string(),
                mono: Some("GeistMono-Regular".to_string()),
            },
            motion: StylePackMotion {
                ease_default: Some("in_out_sine".to_string()),
                stagger_ms: Some([80, 140]),
                dur_ms: Some([300, 600]),
                max_simultaneous: Some(3),
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct ManifestIcon {
    pub id: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub category: String,
    pub svg_path: String,
    pub png_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct ManifestSticker {
    pub id: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    pub svg_path: String,
    pub png_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct ManifestSfx {
    pub id: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    pub file: String,
    pub duration_ms: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct AssetManifest {
    #[serde(default)]
    pub pack_name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub style: String,
    #[serde(default)]
    pub icons: Vec<ManifestIcon>,
    #[serde(default)]
    pub stickers: Vec<ManifestSticker>,
    #[serde(default)]
    pub sfx: Vec<ManifestSfx>,
}

impl AssetManifest {
    pub fn load_or_default() -> Self {
        for path in &["assets/asset_manifest.json", "../assets/asset_manifest.json", "../../assets/asset_manifest.json"] {
            if let Ok(content) = std::fs::read_to_string(path) {
                if let Ok(manifest) = serde_json::from_str::<Self>(&content) {
                    return manifest;
                }
            }
        }
        let embedded = include_str!("../../../assets/asset_manifest.json");
        serde_json::from_str(embedded).unwrap_or_default()
    }

    pub fn resolve_icon(&self, keyword: &str) -> Option<&ManifestIcon> {
        let norm = keyword.trim().to_lowercase();
        if norm.is_empty() {
            return None;
        }
        if let Some(i) = self.icons.iter().find(|i| i.id.to_lowercase() == norm) {
            return Some(i);
        }
        if let Some(i) = self.icons.iter().find(|i| i.aliases.iter().any(|a| a.to_lowercase() == norm)) {
            return Some(i);
        }
        if let Some(i) = self.icons.iter().find(|i| {
            norm.contains(&i.id.to_lowercase())
                || i.aliases.iter().any(|a| norm.contains(&a.to_lowercase()) || a.to_lowercase().contains(&norm))
        }) {
            return Some(i);
        }
        None
    }

    pub fn resolve_sticker(&self, keyword: &str) -> Option<&ManifestSticker> {
        let norm = keyword.trim().to_lowercase();
        if norm.is_empty() {
            return None;
        }
        if let Some(s) = self.stickers.iter().find(|s| s.id.to_lowercase() == norm) {
            return Some(s);
        }
        if let Some(s) = self.stickers.iter().find(|s| {
            norm.contains(&s.id.to_lowercase())
                || s.aliases.iter().any(|a| norm.contains(&a.to_lowercase()) || a.to_lowercase().contains(&norm))
        }) {
            return Some(s);
        }
        None
    }

    pub fn resolve_sfx(&self, keyword: &str) -> Option<&ManifestSfx> {
        let norm = keyword.trim().to_lowercase();
        if norm.is_empty() {
            return None;
        }
        if let Some(s) = self.sfx.iter().find(|s| s.id.to_lowercase() == norm) {
            return Some(s);
        }
        if let Some(s) = self.sfx.iter().find(|s| {
            norm.contains(&s.id.to_lowercase())
                || s.aliases.iter().any(|a| norm.contains(&a.to_lowercase()) || a.to_lowercase().contains(&norm))
        }) {
            return Some(s);
        }
        None
    }
}

/// Hasil resolusi layer dengan warna dan font token konkrit
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ResolvedLayer {
    pub kind: LayerKind,
    pub text: Option<String>,
    pub font_family: String,
    pub font_size_pt: f32,
    pub color_hex: String,
    pub anchor: Anchor,
    pub position: [f32; 2], // [x, y] rasio 0.0 s/d 1.0
    pub anim_in: AnimIn,
    pub anim_out: Option<AnimOut>,
    pub ease: Ease,
    pub start_offset_ms: u32,
    pub duration_ms: u32,
    #[serde(default)]
    pub asset_path: Option<String>,
    pub raw: Layer,
}

/// SFX audio yang sudah di-resolve waktunya
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ResolvedSfx {
    pub id: String,
    pub at_ms: u32,
    pub vol: f32,
    #[serde(default)]
    pub file_path: Option<String>,
}

/// Volume siluet (podcast depth): whoosh/tick pelan, impact jarang & lembut.
pub fn sfx_vol_for(id: &str) -> f32 {
    let s = id.to_uppercase();
    if s.contains("BASS") || s.contains("DROP") || s.contains("IMPACT") || s.contains("SLAM") || s.contains("BOOM") {
        0.18
    } else if s.contains("DING") || s.contains("CHIME") || s.contains("CASH") {
        0.22
    } else if s.contains("WHOOSH") || s.contains("RISER") || s.contains("TRANSITION") || s.contains("SLIDE") {
        if s.contains("SOFT") { 0.20 } else { 0.24 }
    } else if s.contains("TICK") || s.contains("CLICK") || s.contains("KEYBOARD") || s.contains("POP") {
        0.16
    } else {
        0.22
    }
}

/// Background yang sudah di-resolve warnanya
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ResolvedBackground {
    pub kind: String,
    pub center_color: String,
    pub edge_color: String,
    pub grain: f32,
}

/// Beat yang sudah di-resolve secara menyeluruh
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ResolvedBeat {
    pub beat_id: String,
    pub start_ms: u32,
    pub end_ms: u32,
    pub duration_ms: u32,
    pub family: CompositionFamily,
    pub axes: MotionAxes,
    pub video_transform: VideoTransform,
    pub background: ResolvedBackground,
    pub layers: Vec<ResolvedLayer>,
    pub sfx: Vec<ResolvedSfx>,
    #[serde(default)]
    pub enter_transition: Option<TransitionSpec>,
    #[serde(default)]
    pub exit_transition: Option<TransitionSpec>,
    #[serde(default)]
    pub camera_keyframes: Vec<CameraKeyframe>,
    #[serde(default)]
    pub micro_items: Vec<ChoreographyItem>,
    #[serde(default)]
    pub annotations: Vec<EmphasisAnnotation>,
    pub why: Option<String>,
    pub seed: u64,
}

/// Seluruh rencana gerak yang siap dikirim ke Motion Runtime HTML/JS & FFmpeg
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ResolvedMotionPlan {
    pub schema_version: String,
    pub style_pack_id: String,
    pub total_duration_ms: u32,
    pub beats: Vec<ResolvedBeat>,
}

/// Menghitung seed deterministik dari clip_id dan beat_id
pub fn compute_seed(clip_id: &str, beat_id: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    clip_id.hash(&mut hasher);
    beat_id.hash(&mut hasher);
    hasher.finish()
}

/// Menghasilkan variasi floating point deterministik dari seed: rentang [-amplitude, +amplitude]
pub fn seed_variation_float(seed: u64, salt: &str, amplitude: f32) -> f32 {
    let mut hasher = DefaultHasher::new();
    seed.hash(&mut hasher);
    salt.hash(&mut hasher);
    let val = hasher.finish();
    let norm = (val % 10000) as f32 / 10000.0; // 0.0 .. 1.0
    (norm * 2.0 - 1.0) * amplitude
}

/// Mengekspansi slot template seperti {{headline.0}}, {{number}}, {{list.0}} dari BeatContent
pub fn expand_slots(template_str: &str, content: &BeatContent) -> String {
    let mut result = template_str.to_string();

    for (i, word) in content.headline.iter().enumerate() {
        result = result.replace(&format!("{{{{headline.{}}}}}", i), word);
    }
    if !content.headline.is_empty() {
        result = result.replace("{{headline}}", &content.headline.join(" "));
    }

    if let Some(num) = &content.number {
        let display_num = if let Some(suffix) = &num.suffix {
            format!("{}{}", num.value, suffix)
        } else {
            num.value.to_string()
        };
        result = result.replace("{{number}}", &display_num);
    }

    for (i, item) in content.list_items.iter().enumerate() {
        result = result.replace(&format!("{{{{list.{}}}}}", i), item);
        result = result.replace(&format!("{{{{list_items.{}}}}}", i), item);
    }

    for (i, item) in content.emphasis_words.iter().enumerate() {
        result = result.replace(&format!("{{{{emphasis.{}}}}}", i), item);
    }

    for (i, item) in content.word_flashes.iter().enumerate() {
        result = result.replace(&format!("{{{{flash.{}}}}}", i), item);
    }

    strip_timing_tags(&result)
}

/// Transkrip dikirim ke director sebagai `[1200ms-1500ms] kata`; LLM kadang menyalin tag itu
/// ke teks layar. Buang tag-nya, dan kosongkan teks bila sisanya bukan kata yang bermakna.
pub fn strip_timing_tags(text: &str) -> String {
    fn is_tag(tok: &str) -> bool {
        let t = tok.trim_matches(|c: char| "[](),.;:".contains(c)).to_ascii_lowercase();
        let Some((a, b)) = t.split_once('-') else { return false };
        let is_ms = |s: &str| {
            s.strip_suffix("ms")
                .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
        };
        is_ms(a) && is_ms(b)
    }
    if !text.to_ascii_lowercase().contains("ms") {
        return text.to_string();
    }
    let had_tag = text.split_whitespace().any(is_tag);
    if !had_tag {
        return text.to_string();
    }
    let kept: Vec<&str> = text
        .lines()
        .flat_map(|l| l.split_whitespace().filter(|t| !is_tag(t)))
        .collect();
    let cleaned = kept.join(" ");
    if cleaned.chars().filter(|c| c.is_alphanumeric()).count() < 3 {
        return String::new();
    }
    cleaned
}

/// Resolve ColorToken ke kode Hex warna
pub fn resolve_color(token: &ColorToken, pack: &StylePack) -> String {
    match token {
        ColorToken::Paper => pack.palette.paper.clone(),
        ColorToken::Ink => pack.palette.ink.clone(),
        ColorToken::Accent => pack.palette.accent.clone(),
        ColorToken::Accent2 => pack.palette.accent2.clone().unwrap_or_else(|| pack.palette.accent.clone()),
        ColorToken::Muted => pack.palette.muted.clone().unwrap_or_else(|| "#888888".to_string()),
        ColorToken::Good => pack.palette.good.clone().unwrap_or_else(|| "#10B981".to_string()),
        ColorToken::Bad => pack.palette.bad.clone().unwrap_or_else(|| "#EF4444".to_string()),
    }
}

/// Resolve FontToken ke nama font riil
pub fn resolve_font(token: &FontToken, pack: &StylePack) -> String {
    match token {
        FontToken::SansBlack | FontToken::SansBlackCaps => pack.fonts.title.clone(),
        FontToken::SansBold | FontToken::SansBoldCaps => pack.fonts.label.clone(),
        FontToken::SerifItalic => pack.fonts.quote.clone(),
        FontToken::Mono => pack.fonts.mono.clone().unwrap_or_else(|| "GeistMono-Regular".to_string()),
    }
}

/// Resolver Utama: Mengubah SemanticMotionPlan menjadi ResolvedMotionPlan
pub fn resolve_motion_plan(
    plan: &SemanticMotionPlan,
    clip_id: &str,
    words: &[WordTimestamp],
    style_pack: &StylePack,
) -> ResolvedMotionPlan {
    let manifest = AssetManifest::load_or_default();
    let mut resolved_beats = Vec::new();
    let total_duration = plan.beats.iter().map(|b| b.end_ms).max().unwrap_or(0);

    for beat in &plan.beats {
        let seed = if beat.seed != 0 {
            beat.seed
        } else {
            compute_seed(clip_id, &beat.beat_id)
        };
        let (start_ms, end_ms) = if beat.start_ms > 0 || beat.end_ms > 0 {
            (beat.start_ms, beat.end_ms)
        } else if !words.is_empty() {
            let s_idx = (beat.start_word as usize).min(words.len() - 1);
            let e_idx = (beat.end_word as usize).max(s_idx + 1).min(words.len()) - 1;
            (words[s_idx].start_ms, words[e_idx].end_ms.max(words[s_idx].start_ms + 1200))
        } else {
            (0, 3000)
        };
        let duration_ms = end_ms.saturating_sub(start_ms);

        // Ambil composition family & axes
        let family = beat.family.clone().unwrap_or(CompositionFamily::PortraitBrollDuotone);
        let axes = beat.axes.clone().unwrap_or_default();

        // Terapkan variasi deterministik halus ke axes agar tidak seragam matematis
        let scale_jitter = seed_variation_float(seed, "scale", 0.04);
        let tilt_jitter = seed_variation_float(seed, "tilt", 1.2);

        // Video transform
        let video_transform = if let Some(custom) = &beat.custom {
            custom.video.clone()
        } else {
            // Default transform berdasarkan family
            match family {
                CompositionFamily::PortraitBrollDuotone => VideoTransform {
                    frame: FrameShape::Full,
                    scale_from: 1.0,
                    scale_to: 1.25 + scale_jitter,
                    dur_ms: 350,
                    ease: Ease::OutCubic,
                    tilt_deg: tilt_jitter,
                    shake: None,
                    desaturate: 0.0,
                    dim_surround: 0.0,
                },
                CompositionFamily::QuoteSerifOverBlur => VideoTransform {
                    frame: FrameShape::Full,
                    scale_from: 1.0,
                    scale_to: 1.08 + scale_jitter,
                    dur_ms: 450,
                    ease: Ease::OutCubic,
                    tilt_deg: 0.0,
                    shake: None,
                    desaturate: 0.0,
                    dim_surround: 0.0,
                },
                CompositionFamily::InterludeIconRow => VideoTransform {
                    frame: FrameShape::Full,
                    scale_from: 1.0,
                    scale_to: 1.05,
                    dur_ms: 300,
                    ease: Ease::Linear,
                    tilt_deg: 0.0,
                    shake: None,
                    desaturate: 0.0,
                    dim_surround: 0.0,
                },
                CompositionFamily::IconHeroZoom => VideoTransform {
                    frame: FrameShape::Full,
                    scale_from: 1.0,
                    scale_to: 1.18 + scale_jitter,
                    dur_ms: 500,
                    ease: Ease::InOutSine,
                    tilt_deg: -1.5 + tilt_jitter,
                    shake: None,
                    desaturate: 0.0,
                    dim_surround: 0.0,
                },
                CompositionFamily::HandCircleEmphasis => VideoTransform {
                    frame: FrameShape::Full,
                    scale_from: 1.0,
                    scale_to: 1.15 + scale_jitter,
                    dur_ms: 400,
                    ease: Ease::OutCubic,
                    tilt_deg: 0.0,
                    shake: None,
                    desaturate: 0.0,
                    dim_surround: 0.0,
                },
                CompositionFamily::BadgePills => VideoTransform {
                    frame: FrameShape::Full,
                    scale_from: 1.0,
                    scale_to: 1.12 + scale_jitter,
                    dur_ms: 300,
                    ease: Ease::OutBack,
                    tilt_deg: -2.0 + tilt_jitter,
                    shake: Some(Shake { amp: 8.0, decay_ms: 200 }),
                    desaturate: 0.0,
                    dim_surround: 0.0,
                },
                CompositionFamily::DuotoneFlashHit => VideoTransform {
                    frame: FrameShape::Full,
                    scale_from: 1.0,
                    scale_to: 1.10 + scale_jitter,
                    dur_ms: 1200,
                    ease: Ease::InOutSine,
                    tilt_deg: 0.5 + tilt_jitter,
                    shake: None,
                    desaturate: 0.0,
                    dim_surround: 0.0,
                },
                CompositionFamily::VignetteTitleCard => VideoTransform {
                    frame: FrameShape::Full,
                    scale_from: 1.0,
                    scale_to: 1.08 + scale_jitter,
                    dur_ms: 500,
                    ease: Ease::OutCubic,
                    tilt_deg: 0.0,
                    shake: None,
                    desaturate: 0.0,
                    dim_surround: 0.0,
                },
            }
        };

        // Resolusi Layers
        let mut resolved_layers = Vec::new();
        let default_content = BeatContent::default();
        let content = beat.content.as_ref().unwrap_or(&default_content);

        let empty_layers = Vec::new();
        let layers_source = if let Some(custom) = &beat.custom {
            &custom.layers
        } else {
            &empty_layers
        };

        // Fallback hanya dari headline konten; `why` adalah alasan internal director, bukan teks layar.
        let headline = strip_timing_tags(content.headline.join(" ").trim());
        let fallback_layers = if layers_source.is_empty() && !headline.is_empty() {
            let label = headline;
            match family {
                CompositionFamily::IconHeroZoom => vec![
                    Layer {
                        kind: LayerKind::Text,
                        text: Some(label),
                        font: Some(FontToken::SansBlack),
                        size: Some(42.0),
                        color: Some(ColorToken::Accent),
                        pos: [0.5, 0.22],
                        anchor: Anchor::Center,
                        anim_in: AnimIn::Slam,
                        ease: Ease::OutBack,
                        dur_ms: 350,
                        ..Default::default()
                    }
                ],
                CompositionFamily::BadgePills => vec![
                    Layer {
                        kind: LayerKind::Text,
                        text: Some(label),
                        font: Some(FontToken::SansBold),
                        size: Some(36.0),
                        color: Some(ColorToken::Paper),
                        pos: [0.5, 0.20],
                        anchor: Anchor::Center,
                        anim_in: AnimIn::RiseFade,
                        ease: Ease::OutCubic,
                        dur_ms: 300,
                        ..Default::default()
                    }
                ],
                CompositionFamily::HandCircleEmphasis => vec![
                    Layer {
                        kind: LayerKind::Text,
                        text: Some(label),
                        font: Some(FontToken::SansBlack),
                        size: Some(40.0),
                        color: Some(ColorToken::Accent),
                        pos: [0.5, 0.24],
                        anchor: Anchor::Center,
                        anim_in: AnimIn::Pop,
                        ease: Ease::Spring,
                        dur_ms: 380,
                        ..Default::default()
                    }
                ],
                CompositionFamily::QuoteSerifOverBlur => vec![
                    Layer {
                        kind: LayerKind::Text,
                        text: Some(label),
                        font: Some(FontToken::SerifItalic),
                        size: Some(44.0),
                        color: Some(ColorToken::Paper),
                        pos: [0.5, 0.25],
                        anchor: Anchor::Center,
                        anim_in: AnimIn::RiseFade,
                        ease: Ease::OutCubic,
                        dur_ms: 450,
                        ..Default::default()
                    }
                ],
                CompositionFamily::DuotoneFlashHit => vec![
                    Layer {
                        kind: LayerKind::Text,
                        text: Some(label),
                        font: Some(FontToken::SansBlack),
                        size: Some(48.0),
                        color: Some(ColorToken::Accent),
                        pos: [0.5, 0.22],
                        anchor: Anchor::Center,
                        anim_in: AnimIn::Slam,
                        ease: Ease::OutExpo,
                        dur_ms: 250,
                        ..Default::default()
                    }
                ],
                _ => vec![
                    Layer {
                        kind: LayerKind::Text,
                        text: Some(label),
                        font: Some(FontToken::SansBold),
                        size: Some(36.0),
                        color: Some(ColorToken::Accent),
                        pos: [0.5, 0.22],
                        anchor: Anchor::Center,
                        anim_in: AnimIn::RiseFade,
                        ease: Ease::OutCubic,
                        dur_ms: 300,
                        ..Default::default()
                    }
                ]
            }
        } else {
            Vec::new()
        };

        let active_layers = if layers_source.is_empty() {
            &fallback_layers
        } else {
            layers_source
        };

        for (i, layer) in active_layers.iter().enumerate() {
            let expanded_text = layer.text.as_ref().map(|t| expand_slots(t, content));
            let font_token = layer.font.as_ref().unwrap_or(&FontToken::SansBold);
            let font_family = resolve_font(font_token, style_pack);
            let color_token = layer.color.as_ref().unwrap_or(&ColorToken::Ink);
            let color_hex = resolve_color(color_token, style_pack);

            // Offset stagger bertahap
            let stagger_step = style_pack.motion.stagger_ms.map(|s| s[0]).unwrap_or(80);
            let start_offset = (i as u32) * stagger_step;
            let dur = if layer.dur_ms > 0 {
                layer.dur_ms
            } else {
                style_pack.motion.dur_ms.map(|d| d[0]).unwrap_or(350)
            };

            // Resolve concrete asset image jika Icon atau Shape
            let mut asset_path = None;
            if layer.kind == LayerKind::Icon {
                if let Some(txt) = &expanded_text {
                    if let Some(ic) = manifest.resolve_icon(txt) {
                        asset_path = Some(ic.png_path.clone());
                    }
                }
            } else if layer.kind == LayerKind::Shape {
                if let Some(shape) = layer.shape {
                    let shape_name = format!("{:?}", shape);
                    if let Some(stk) = manifest.resolve_sticker(&shape_name) {
                        asset_path = Some(stk.png_path.clone());
                    }
                }
            }

            resolved_layers.push(ResolvedLayer {
                kind: layer.kind,
                text: expanded_text,
                font_family,
                font_size_pt: layer.size.unwrap_or(36.0),
                color_hex,
                anchor: layer.anchor,
                position: layer.pos,
                anim_in: layer.anim_in,
                anim_out: layer.anim_out,
                ease: layer.ease,
                start_offset_ms: start_offset,
                duration_ms: dur,
                asset_path,
                raw: layer.clone(),
            });
        }

        // Kartu tanpa isi (mis. teksnya ternyata tag waktu yang dibuang) tampil sebagai kotak putih kosong.
        let card_has_content = resolved_layers.iter().any(|l| {
            let has_text = matches!(l.kind, LayerKind::Text | LayerKind::Counter | LayerKind::List)
                && l.text.as_deref().is_some_and(|t| !t.trim().is_empty());
            has_text || l.raw.items.as_ref().is_some_and(|it| it.iter().any(|i| !i.trim().is_empty()))
        }) || beat.micro_items.iter().any(|m| !strip_timing_tags(&m.label).trim().is_empty());
        if !card_has_content {
            resolved_layers.retain(|l| l.kind != LayerKind::Card);
        }

        // Resolusi SFX
        let mut resolved_sfx = Vec::new();
        if let Some(cue) = &beat.sfx {
            let at_ms = if cue.at_word > 0 {
                words.get(cue.at_word as usize)
                    .map(|w| w.start_ms.saturating_sub(beat.start_ms))
                    .unwrap_or(0)
            } else {
                0
            };

            let manifest_sfx = manifest.resolve_sfx(&cue.id);
            let file_path = manifest_sfx.map(|s| s.file.clone());

            resolved_sfx.push(ResolvedSfx {
                id: cue.id.clone(),
                at_ms,
                // Siluet lembut ala Timothy/Raymond — dialog tetap raja.
                vol: sfx_vol_for(&cue.id),
                file_path,
            });
        } else if let Some(legacy_sfx) = &beat.audio_sfx {
            let legacy_name = format!("{:?}", legacy_sfx);
            let manifest_sfx = manifest.resolve_sfx(&legacy_name);
            let file_path = manifest_sfx.map(|s| s.file.clone());

            resolved_sfx.push(ResolvedSfx {
                id: legacy_name.clone(),
                at_ms: 50,
                vol: sfx_vol_for(&legacy_name),
                file_path,
            });
        }

        // Resolusi Background
        let resolved_bg = ResolvedBackground {
            kind: style_pack.background.kind.clone(),
            center_color: style_pack.background.center.clone(),
            edge_color: style_pack.background.edge.clone(),
            grain: style_pack.background.grain.unwrap_or(0.04),
        };

        resolved_beats.push(ResolvedBeat {
            beat_id: beat.beat_id.clone(),
            start_ms,
            end_ms,
            duration_ms,
            family,
            axes,
            video_transform,
            background: resolved_bg,
            layers: resolved_layers,
            sfx: resolved_sfx,
            enter_transition: beat.enter_transition.clone(),
            exit_transition: beat.exit_transition.clone(),
            camera_keyframes: beat.camera_keyframes.clone(),
            micro_items: beat
                .micro_items
                .iter()
                .map(|m| ChoreographyItem {
                    label: strip_timing_tags(&m.label),
                    badge: m.badge.as_deref().map(strip_timing_tags).filter(|b| !b.is_empty()),
                    ..m.clone()
                })
                .collect(),
            annotations: beat.annotations.clone(),
            why: beat.why.clone(),
            seed,
        });
    }

    ResolvedMotionPlan {
        schema_version: plan.schema_version.clone(),
        style_pack_id: style_pack.id.clone(),
        total_duration_ms: total_duration,
        beats: resolved_beats,
    }
}

#[cfg(test)]
mod timing_tag_tests {
    use super::strip_timing_tags;

    #[test]
    fn strips_leaked_transcript_timing_tags() {
        assert_eq!(strip_timing_tags("[15840ms-16420ms] n [16420ms-16700ms]"), "");
        assert_eq!(strip_timing_tags("15840MS-16420MS"), "");
        assert_eq!(strip_timing_tags("[24160ms-24740ms] karena hasilnya"), "karena hasilnya");
        assert_eq!(strip_timing_tags("BUNGA MAJEMUK"), "BUNGA MAJEMUK");
        assert_eq!(strip_timing_tags("5 JAM"), "5 JAM");
    }
}
