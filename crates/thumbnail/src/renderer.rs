use crate::models::{
    ThumbnailDocument, ThumbnailLayer, ThumbnailLayerType, MAX_EXPORT_HEIGHT, MAX_EXPORT_WIDTH,
};
use crate::templates::validate_document;
use clipforge_media::{acquire_prioritized_permit, MediaPriority};
use std::path::{Path, PathBuf};
use tokio::process::Command;

#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    #[error("validation failed: {0}")]
    Validation(String),
    #[error("source image missing: {0}")]
    SourceMissing(String),
    #[error("ffmpeg render failed: {0}")]
    FfmpegFailed(String),
    #[error("output validation failed: {0}")]
    OutputInvalid(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

/// Render a ThumbnailDocument to JPG or PNG using FFmpeg filtergraph,
/// validate output dimensions & decodeability, and atomically publish (PRD §36.7).
pub async fn render_thumbnail_document(
    doc: &ThumbnailDocument,
    source_image: &Path,
    output_path: &Path,
    target_width: u32,
    target_height: u32,
    format: &str,
    quality: u8,
    fonts_dir: Option<&Path>,
    priority: MediaPriority,
) -> Result<u64, RenderError> {
    validate_document(doc).map_err(RenderError::Validation)?;
    if target_width == 0
        || target_height == 0
        || target_width > MAX_EXPORT_WIDTH
        || target_height > MAX_EXPORT_HEIGHT
    {
        return Err(RenderError::Validation(format!(
            "Target dimensions {target_width}x{target_height} out of bounds"
        )));
    }
    if !source_image.exists() {
        return Err(RenderError::SourceMissing(
            source_image.display().to_string(),
        ));
    }

    if let Some(parent) = output_path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }

    let _permit = acquire_prioritized_permit(priority).await;

    let ext = if format.eq_ignore_ascii_case("png") {
        "png"
    } else {
        "jpg"
    };
    let tmp_path = output_path.with_extension(format!("tmp.{ext}"));

    let mut layers = doc.layers.clone();
    layers.sort_by_key(|l| l.z_index);

    let mut base_filters: Vec<String> = Vec::new();
    let bg_layer = layers
        .iter()
        .find(|l| l.visible && l.layer_type == ThumbnailLayerType::BackgroundFrame);

    // Smart crop centered on detected focal_rect (or manual crop_rect) before scaling to target aspect ratio
    if let Some(bg) = bg_layer
        && let Some(rect) = &bg.crop_rect
    {
        let cx = (rect.x + rect.width / 2.0).clamp(0.15, 0.85);
        let cy = (rect.y + rect.height / 2.0).clamp(0.15, 0.85);
        let target_ar = target_width as f64 / target_height as f64;
        base_filters.push(format!(
            "crop='if(gt(iw/ih,{target_ar:.4}),ih*{target_ar:.4},iw)':'if(gt(iw/ih,{target_ar:.4}),ih,iw/{target_ar:.4})':'min(max((iw-ow)*{cx:.4},0),iw-ow)':'min(max((ih-oh)*{cy:.4},0),ih-oh)'"
        ));
    }

    // Base canvas
    base_filters.push(format!(
        "scale={target_width}:{target_height}:force_original_aspect_ratio=increase,crop={target_width}:{target_height},format=rgba"
    ));

    // Apply background adjustments from BackgroundFrame if present
    if let Some(bg) = bg_layer {
        if bg.flip_h {
            base_filters.push("hflip".to_string());
        }
        if bg.flip_v {
            base_filters.push("vflip".to_string());
        }
        if (bg.brightness).abs() > 0.01
            || (bg.contrast - 1.0).abs() > 0.01
            || (bg.saturation - 1.0).abs() > 0.01
        {
            base_filters.push(format!(
                "eq=brightness={:.3}:contrast={:.3}:saturation={:.3}",
                bg.brightness.clamp(-1.0, 1.0),
                bg.contrast.clamp(0.1, 3.0),
                bg.saturation.clamp(0.0, 3.0)
            ));
        }
        if bg.blur > 0.5 {
            base_filters.push(format!("boxblur={:.1}:1", bg.blur.clamp(0.5, 20.0)));
        }
    }

    // Collect FacecamCrop layers that need ROI extraction from original [0:v]
    let facecam_layers: Vec<&ThumbnailLayer> = layers
        .iter()
        .filter(|l| l.visible && l.layer_type == ThumbnailLayerType::FacecamCrop && l.crop_rect.is_some())
        .collect();

    let mut post_filters: Vec<String> = Vec::new();
    // Draw overlays, shapes, highlight boxes, and text layers deterministically
    for layer in &layers {
        if !layer.visible {
            continue;
        }
        let lx = (layer.x * target_width as f64).round() as i32;
        let ly = (layer.y * target_height as f64).round() as i32;
        let lw = (layer.width * target_width as f64).round().max(4.0) as i32;
        let lh = (layer.height * target_height as f64).round().max(4.0) as i32;

        match layer.layer_type {
            ThumbnailLayerType::BackgroundFrame => {}
            ThumbnailLayerType::GradientOverlay => {
                let hex = normalize_ffmpeg_color(layer.color.as_deref().unwrap_or("#000000"));
                let max_alpha = layer.opacity.clamp(0.15, 0.85);
                let top_anchor = layer.y < 0.25;
                let bands = 8;
                let band_h = (lh / bands).max(4);
                for b in 0..bands {
                    let frac = (b as f64 + 0.5) / bands as f64;
                    let a = if top_anchor {
                        max_alpha * (1.0 - frac)
                    } else {
                        max_alpha * frac
                    };
                    let by = ly + b * band_h;
                    post_filters.push(format!(
                        "drawbox=x={lx}:y={by}:w={lw}:h={band_h}:color={hex}@{a:.2}:t=fill"
                    ));
                }
            }
            ThumbnailLayerType::GlowOverlay => {
                post_filters.push("vignette=angle=PI/4".to_string());
            }
            ThumbnailLayerType::Shape => {
                let hex = normalize_ffmpeg_color(layer.color.as_deref().unwrap_or("#FFFFFF"));
                let alpha = layer.opacity.clamp(0.1, 0.9);
                post_filters.push(format!(
                    "drawbox=x={lx}:y={ly}:w={lw}:h={lh}:color={hex}@{alpha:.2}:t=fill"
                ));
            }
            ThumbnailLayerType::HighlightBox | ThumbnailLayerType::Arrow => {
                let hex = normalize_ffmpeg_color(layer.color.as_deref().unwrap_or("#FFD400"));
                let thick = ((layer.stroke_width.unwrap_or(0.006) * target_width as f64).round()
                    as i32)
                    .clamp(3, 12);
                post_filters.push(format!(
                    "drawbox=x={lx}:y={ly}:w={lw}:h={lh}:color={hex}@0.90:t={thick}"
                ));
            }
            ThumbnailLayerType::FacecamCrop | ThumbnailLayerType::GameplayCrop => {}
            ThumbnailLayerType::Text | ThumbnailLayerType::AccentText => {
                if let Some(dt) = build_drawtext_filter(layer, target_width, target_height, fonts_dir)
                {
                    post_filters.push(dt);
                }
            }
            ThumbnailLayerType::ForegroundCutout | ThumbnailLayerType::LogoBadge => {}
        }
    }

    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-y", "-i"]).arg(source_image);

    if facecam_layers.is_empty() {
        let mut all = base_filters;
        all.extend(post_filters);
        cmd.args(["-vf", &all.join(","), "-frames:v", "1"]);
    } else {
        // Multi-stream filter_complex: extract real Facecam ROI from [0:v], overlay onto gameplay, then draw text
        let mut fc_parts: Vec<String> = Vec::new();
        fc_parts.push(format!("[0:v]{}[bg0]", base_filters.join(",")));

        let mut cur_bg = "bg0".to_string();
        for (idx, fl) in facecam_layers.iter().enumerate() {
            let roi = fl.crop_rect.as_ref().unwrap();
            let rx = roi.x.clamp(0.0, 0.9);
            let ry = roi.y.clamp(0.0, 0.9);
            let rw = roi.width.clamp(0.08, 1.0 - rx);
            let rh = roi.height.clamp(0.08, 1.0 - ry);

            let lx = (fl.x * target_width as f64).round() as i32;
            let ly = (fl.y * target_height as f64).round() as i32;
            let lw = (fl.width * target_width as f64).round().max(16.0) as i32;
            let lh = (fl.height * target_height as f64).round().max(16.0) as i32;

            let mut fc_chain = vec![
                format!("crop=iw*{rw:.4}:ih*{rh:.4}:iw*{rx:.4}:ih*{ry:.4}"),
                format!("scale={lw}:{lh}:force_original_aspect_ratio=increase,crop={lw}:{lh},format=rgba"),
            ];
            if fl.flip_h {
                fc_chain.push("hflip".to_string());
            }
            if fl.outline {
                let bcol = normalize_ffmpeg_color(fl.outline_color.as_deref().unwrap_or("#FFFFFF"));
                let bw = ((fl.outline_width.unwrap_or(0.008) * target_width as f64).round() as i32)
                    .clamp(3, 12);
                fc_chain.push(format!("drawbox=x=0:y=0:w=iw:h=ih:color={bcol}@0.95:t={bw}"));
            }

            let fc_lbl = format!("fc{idx}");
            let next_bg = format!("bg{}", idx + 1);
            fc_parts.push(format!("[0:v]{}[{fc_lbl}]", fc_chain.join(",")));
            fc_parts.push(format!("[{cur_bg}][{fc_lbl}]overlay=x={lx}:y={ly}:shortest=1[{next_bg}]"));
            cur_bg = next_bg;
        }

        if !post_filters.is_empty() {
            fc_parts.push(format!("[{cur_bg}]{}[out]", post_filters.join(",")));
            cur_bg = "out".to_string();
        }

        cmd.args(["-filter_complex", &fc_parts.join(";"), "-map", &format!("[{cur_bg}]"), "-frames:v", "1"]);
    }

    if ext == "jpg" {
        let q = ((100 - quality.clamp(40, 100)) / 3).clamp(2, 15);
        cmd.args(["-q:v", &q.to_string()]);
    }
    cmd.arg(&tmp_path);

    let out = cmd.output().await?;
    if !out.status.success() {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(RenderError::FfmpegFailed(
            String::from_utf8_lossy(&out.stderr).to_string(),
        ));
    }

    let size_bytes = validate_output_image(&tmp_path, target_width, target_height).await?;
    tokio::fs::rename(&tmp_path, output_path).await?;
    Ok(size_bytes)
}

/// Validate that the rendered image exists, is non-empty, decodable, and matches target dimensions (PRD §23.3).
pub async fn validate_output_image(
    path: &Path,
    expected_width: u32,
    expected_height: u32,
) -> Result<u64, RenderError> {
    let meta = tokio::fs::metadata(path).await.map_err(|_| {
        RenderError::OutputInvalid("Rendered thumbnail file does not exist".to_string())
    })?;
    if meta.len() < 128 {
        return Err(RenderError::OutputInvalid(
            "Rendered thumbnail file is empty or corrupt".to_string(),
        ));
    }

    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height",
            "-of",
            "csv=p=0:s=x",
        ])
        .arg(path)
        .output()
        .await?;

    if !out.status.success() {
        return Err(RenderError::OutputInvalid(
            "Output image failed ffprobe decode validation".to_string(),
        ));
    }

    let dims = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let expected = format!("{expected_width}x{expected_height}");
    if dims != expected {
        return Err(RenderError::OutputInvalid(format!(
            "Output dimensions {dims} did not match expected {expected}"
        )));
    }
    Ok(meta.len())
}

fn build_drawtext_filter(
    layer: &ThumbnailLayer,
    w: u32,
    h: u32,
    fonts_dir: Option<&Path>,
) -> Option<String> {
    let raw = layer.text.as_deref()?.trim();
    if raw.is_empty() {
        return None;
    }
    let text = if layer.uppercase {
        raw.to_uppercase()
    } else {
        raw.to_string()
    };

    let wrap_chars = if w < h { 14 } else { 18 };
    let wrapped = if layer.auto_wrap {
        wrap_text(&text, wrap_chars)
    } else {
        text
    };
    let escaped = escape_drawtext(&wrapped);

    let font_px = ((layer.font_size.unwrap_or(0.09) * h as f64).round() as i32).clamp(16, 220);
    let lx = (layer.x * w as f64).round() as i32;
    let ly = (layer.y * h as f64).round() as i32;
    let lw = (layer.width * w as f64).round() as i32;
    let lh = (layer.height * h as f64).round() as i32;

    let x_expr = match layer.align.as_deref() {
        Some("center") => format!("{lx}+({lw}-text_w)/2"),
        Some("right") => format!("{lx}+{lw}-text_w"),
        _ => format!("{lx}"),
    };
    let y_expr = format!("{ly}+({lh}-text_h)/2");

    let color = normalize_ffmpeg_color(layer.color.as_deref().unwrap_or("#FFFFFF"));
    let mut parts = vec![
        format!("text='{escaped}'"),
        format!("fontsize={font_px}"),
        format!("fontcolor={color}"),
        format!("x={x_expr}"),
        format!("y={y_expr}"),
    ];

    if let Some(font_path) = resolve_font_file(layer.font_family.as_deref(), fonts_dir) {
        let p = font_path
            .to_string_lossy()
            .replace('\\', "/")
            .replace(':', "\\:");
        parts.push(format!("fontfile='{p}'"));
    }

    if layer.outline {
        let oc = normalize_ffmpeg_color(layer.outline_color.as_deref().unwrap_or("#000000"));
        let ow = ((layer.outline_width.unwrap_or(0.008) * w as f64).round() as i32).clamp(2, 14);
        parts.push(format!("borderw={ow}"));
        parts.push(format!("bordercolor={oc}"));
    }

    if layer.shadow {
        parts.push("shadowcolor=black@0.8".to_string());
        parts.push("shadowx=3".to_string());
        parts.push("shadowy=3".to_string());
    }

    if layer.bg_chip {
        let bc = normalize_ffmpeg_color(layer.bg_chip_color.as_deref().unwrap_or("#FFD400"));
        parts.push("box=1".to_string());
        parts.push(format!("boxcolor={bc}@0.95"));
        parts.push("boxborderw=14".to_string());
    }

    Some(format!("drawtext={}", parts.join(":")))
}

fn resolve_font_file(family: Option<&str>, fonts_dir: Option<&Path>) -> Option<PathBuf> {
    let dir = fonts_dir?;
    let name = family.unwrap_or("Montserrat Black").to_lowercase();
    let filename = if name.contains("anton") {
        "Anton-Regular.ttf"
    } else if name.contains("archivo") {
        "ArchivoBlack-Regular.ttf"
    } else if name.contains("poppins") && name.contains("black") {
        "Poppins-Black.ttf"
    } else if name.contains("poppins") {
        "Poppins-ExtraBold.ttf"
    } else if name.contains("montserrat") && name.contains("extra") {
        "Montserrat-ExtraBold.ttf"
    } else if name.contains("montserrat") && name.contains("bold") {
        "Montserrat-Bold.ttf"
    } else {
        "Montserrat-Black.ttf"
    };
    let path = dir.join(filename);
    if path.exists() {
        Some(path)
    } else {
        None
    }
}

fn wrap_text(text: &str, max_chars: usize) -> String {
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        if current.is_empty() {
            current.push_str(word);
        } else if current.len() + 1 + word.len() <= max_chars {
            current.push(' ');
            current.push_str(word);
        } else {
            lines.push(current);
            current = word.to_string();
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines.join("\n")
}

fn escape_drawtext(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace(':', "\\:")
        .replace('\'', "\\'")
        .replace('%', "\\%")
}

fn normalize_ffmpeg_color(raw: &str) -> String {
    let s = raw.trim();
    if let Some(hex) = s.strip_prefix('#') {
        if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return format!("0x{hex}");
        }
    }
    "0xFFFFFF".to_string()
}
