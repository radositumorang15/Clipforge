use crate::models::{CandidateFrame, NormalizedRect};
use clipforge_media::{acquire_prioritized_permit, MediaPriority};
use std::path::{Path, PathBuf};
use tokio::process::Command;

#[derive(Debug, thiserror::Error)]
pub enum AnalyzerError {
    #[error("source file missing: {0}")]
    SourceMissing(String),
    #[error("ffprobe failed: {0}")]
    ProbeFailed(String),
    #[error("ffmpeg extraction failed: {0}")]
    ExtractionFailed(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

/// Probe media duration in milliseconds via ffprobe.
pub async fn probe_video_duration_ms(source_path: &Path) -> Result<u64, AnalyzerError> {
    if !source_path.exists() {
        return Err(AnalyzerError::SourceMissing(
            source_path.display().to_string(),
        ));
    }
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
        ])
        .arg(source_path)
        .output()
        .await?;

    if !out.status.success() {
        return Err(AnalyzerError::ProbeFailed(
            String::from_utf8_lossy(&out.stderr).to_string(),
        ));
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let secs: f64 = s.parse().unwrap_or(10.0);
    Ok((secs.max(0.5) * 1000.0) as u64)
}

/// Compute evenly spaced candidate timestamps within `[start_ms, end_ms]` avoiding dead edges.
pub fn plan_candidate_timestamps(start_ms: u64, end_ms: u64, count: usize) -> Vec<u64> {
    let count = count.clamp(1, 12);
    let span = end_ms.saturating_sub(start_ms).max(500);
    if count == 1 {
        return vec![start_ms + span / 2];
    }
    let pad = (span as f64 * 0.06) as u64;
    let usable_start = start_ms + pad;
    let usable_end = end_ms.saturating_sub(pad).max(usable_start + 100);
    let usable_span = usable_end - usable_start;

    (0..count)
        .map(|i| {
            let frac = i as f64 / (count - 1) as f64;
            usable_start + (usable_span as f64 * frac) as u64
        })
        .collect()
}

/// Extract multiple candidate frames in a single batched FFmpeg pass using fps/select,
/// avoiding spawning one FFmpeg process per candidate frame (PRD §36.5).
pub async fn extract_candidate_frames_batched(
    source_path: &Path,
    out_dir: &Path,
    project_id: &str,
    timestamps_ms: &[u64],
    priority: MediaPriority,
) -> Result<Vec<CandidateFrame>, AnalyzerError> {
    if !source_path.exists() {
        return Err(AnalyzerError::SourceMissing(
            source_path.display().to_string(),
        ));
    }
    if timestamps_ms.is_empty() {
        return Ok(vec![]);
    }
    tokio::fs::create_dir_all(out_dir).await?;

    let _permit = acquire_prioritized_permit(priority).await;

    let min_ms = *timestamps_ms.iter().min().unwrap_or(&0);
    let max_ms = *timestamps_ms.iter().max().unwrap_or(&0);
    let span_s = ((max_ms.saturating_sub(min_ms)) as f64 / 1000.0).max(0.5);
    let count = timestamps_ms.len();
    let fps = (count as f64 / span_s).clamp(0.1, 10.0);

    let batch_prefix = format!("batch_{}", chrono::Utc::now().timestamp_millis());
    let jpg_pattern = out_dir.join(format!("{batch_prefix}_%03d.jpg"));
    let start_s = format!("{:.3}", min_ms as f64 / 1000.0);
    let dur_s = format!("{:.3}", span_s + 0.35);

    // Single FFmpeg invocation to extract up to `count` JPEG frames at 960x540
    let vf = format!(
        "fps={fps:.4},scale=960:540:force_original_aspect_ratio=decrease,pad=960:540:(ow-iw)/2:(oh-ih)/2:black"
    );
    let out = Command::new("ffmpeg")
        .args([
            "-y",
            "-ss",
            &start_s,
            "-t",
            &dur_s,
            "-i",
        ])
        .arg(source_path)
        .args([
            "-vf",
            &vf,
            "-frames:v",
            &count.to_string(),
            "-q:v",
            "3",
        ])
        .arg(&jpg_pattern)
        .output()
        .await?;

    if !out.status.success() {
        return Err(AnalyzerError::ExtractionFailed(
            String::from_utf8_lossy(&out.stderr).to_string(),
        ));
    }

    let mut candidates = Vec::new();
    for (idx, ts_ms) in timestamps_ms.iter().enumerate() {
        let frame_num = idx + 1;
        let path = out_dir.join(format!("{batch_prefix}_{frame_num:03}.jpg"));
        if !path.exists() {
            continue;
        }
        let metrics = analyze_image_via_ppm(&path).await.unwrap_or_default();
        let frame_id = format!("{batch_prefix}_{frame_num:03}");
        let preview_url = format!(
            "/workspace/projects/{}/thumbnails/candidates/{}.jpg",
            sanitize(project_id),
            frame_id
        );

        let total_score = (metrics.face_score * 0.25
            + metrics.expression_score * 0.15
            + metrics.readability_score * 0.20
            + metrics.motion_clarity_score * 0.20
            + metrics.scene_interest_score * 0.10
            + metrics.text_safe_score * 0.10)
            .clamp(0.0, 1.0);

        candidates.push(CandidateFrame {
            frame_id,
            timestamp_ms: *ts_ms,
            image_path: path.to_string_lossy().to_string(),
            preview_url,
            face_score: metrics.face_score,
            expression_score: metrics.expression_score,
            readability_score: metrics.readability_score,
            motion_clarity_score: metrics.motion_clarity_score,
            scene_interest_score: metrics.scene_interest_score,
            text_safe_score: metrics.text_safe_score,
            total_score,
            source_kind: "batched_ai_ranked".to_string(),
            dhash: metrics.dhash,
            dominant_colors: metrics.dominant_colors,
            focal_rect: metrics.focal_rect,
            facecam_rect: metrics.facecam_rect,
        });
    }

    // Fallback if batched fps produced fewer frames on very short clips
    if candidates.is_empty()
        && let Some(&first_ts) = timestamps_ms.first()
        && let Ok(single) =
            extract_single_frame_at_ms(source_path, out_dir, project_id, first_ts, priority).await
    {
        candidates.push(single);
    }

    candidates.sort_by(|a, b| {
        b.total_score
            .partial_cmp(&a.total_score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    Ok(candidates)
}

/// Extract a single manual fallback frame at a specific timestamp.
pub async fn extract_single_frame_at_ms(
    source_path: &Path,
    out_dir: &Path,
    project_id: &str,
    timestamp_ms: u64,
    priority: MediaPriority,
) -> Result<CandidateFrame, AnalyzerError> {
    if !source_path.exists() {
        return Err(AnalyzerError::SourceMissing(
            source_path.display().to_string(),
        ));
    }
    tokio::fs::create_dir_all(out_dir).await?;
    let _permit = acquire_prioritized_permit(priority).await;

    let frame_id = format!("manual_{}_{}", timestamp_ms, chrono::Utc::now().timestamp_millis());
    let path = out_dir.join(format!("{frame_id}.jpg"));
    let ts_s = format!("{:.3}", timestamp_ms as f64 / 1000.0);

    let out = Command::new("ffmpeg")
        .args(["-y", "-ss", &ts_s, "-i"])
        .arg(source_path)
        .args([
            "-frames:v",
            "1",
            "-vf",
            "scale=960:540:force_original_aspect_ratio=decrease,pad=960:540:(ow-iw)/2:(oh-ih)/2:black",
            "-q:v",
            "3",
        ])
        .arg(&path)
        .output()
        .await?;

    if !out.status.success() || !path.exists() {
        return Err(AnalyzerError::ExtractionFailed(
            String::from_utf8_lossy(&out.stderr).to_string(),
        ));
    }

    let metrics = analyze_image_via_ppm(&path).await.unwrap_or_default();
    let total_score = (metrics.face_score * 0.25
        + metrics.expression_score * 0.15
        + metrics.readability_score * 0.20
        + metrics.motion_clarity_score * 0.20
        + metrics.scene_interest_score * 0.10
        + metrics.text_safe_score * 0.10)
        .clamp(0.0, 1.0);

    Ok(CandidateFrame {
        frame_id: frame_id.clone(),
        timestamp_ms,
        image_path: path.to_string_lossy().to_string(),
        preview_url: format!(
            "/workspace/projects/{}/thumbnails/candidates/{}.jpg",
            sanitize(project_id),
            frame_id
        ),
        face_score: metrics.face_score,
        expression_score: metrics.expression_score,
        readability_score: metrics.readability_score,
        motion_clarity_score: metrics.motion_clarity_score,
        scene_interest_score: metrics.scene_interest_score,
        text_safe_score: metrics.text_safe_score,
        total_score,
        source_kind: "manual".to_string(),
        dhash: metrics.dhash,
        dominant_colors: metrics.dominant_colors,
        focal_rect: metrics.focal_rect,
        facecam_rect: metrics.facecam_rect,
    })
}

#[derive(Debug, Clone)]
pub struct ImageAnalysisMetrics {
    pub face_score: f64,
    pub expression_score: f64,
    pub readability_score: f64,
    pub motion_clarity_score: f64,
    pub scene_interest_score: f64,
    pub text_safe_score: f64,
    pub dhash: u64,
    pub dominant_colors: Vec<[u8; 3]>,
    pub focal_rect: Option<NormalizedRect>,
    pub facecam_rect: Option<NormalizedRect>,
}

impl Default for ImageAnalysisMetrics {
    fn default() -> Self {
        Self {
            face_score: 0.5,
            expression_score: 0.5,
            readability_score: 0.6,
            motion_clarity_score: 0.6,
            scene_interest_score: 0.6,
            text_safe_score: 0.6,
            dhash: 0,
            dominant_colors: vec![[30, 30, 36], [220, 220, 220]],
            focal_rect: None,
            facecam_rect: None,
        }
    }
}

/// Convert image to a tiny 64x36 raw PPM in memory via ffmpeg pipe and compute perceptual hash & quality scores.
async fn analyze_image_via_ppm(image_path: &Path) -> Result<ImageAnalysisMetrics, AnalyzerError> {
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(image_path)
        .args([
            "-vf",
            "scale=64:36:flags=bilinear",
            "-f",
            "image2pipe",
            "-vcodec",
            "ppm",
            "-",
        ])
        .output()
        .await?;

    if !out.status.success() {
        return Ok(ImageAnalysisMetrics::default());
    }
    Ok(score_ppm_bytes(&out.stdout).unwrap_or_default())
}

/// Pure-Rust P6 PPM parser & frame scorer (zero external crate dependencies).
pub fn score_ppm_bytes(ppm: &[u8]) -> Option<ImageAnalysisMetrics> {
    let (w, h, pixels) = parse_ppm_p6(ppm)?;
    if w < 9 || h < 8 || pixels.len() < w * h * 3 {
        return None;
    }

    let mut luma = Vec::with_capacity(w * h);
    let mut sum_luma = 0.0;
    let mut skin_hits = 0usize;
    let mut skin_sum_x = 0.0;
    let mut skin_sum_y = 0.0;
    let mut corner_skin = [0usize; 4]; // TL, TR, BL, BR
    let mut left_edge_energy = 0.0;
    let mut total_edge_energy = 0.0;
    let mut bucket_r = [0u64; 4];
    let mut bucket_g = [0u64; 4];
    let mut bucket_b = [0u64; 4];
    let mut bucket_cnt = [0u64; 4];

    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) * 3;
            let r = pixels[idx] as f64;
            let g = pixels[idx + 1] as f64;
            let b = pixels[idx + 2] as f64;
            let lum = 0.299 * r + 0.587 * g + 0.114 * b;
            luma.push(lum);
            sum_luma += lum;

            // Simple skin-tone heuristic for face presence & focal centroid + corner facecam detection
            if r > 95.0 && g > 40.0 && b > 20.0 && r > g && r > b && (r - g).abs() > 15.0 {
                skin_hits += 1;
                let nx = x as f64 / w as f64;
                let ny = y as f64 / h as f64;
                skin_sum_x += nx;
                skin_sum_y += ny;
                if nx < 0.35 && ny < 0.45 {
                    corner_skin[0] += 1; // Top-Left
                } else if nx > 0.65 && ny < 0.45 {
                    corner_skin[1] += 1; // Top-Right
                } else if nx < 0.35 && ny > 0.55 {
                    corner_skin[2] += 1; // Bottom-Left
                } else if nx > 0.65 && ny > 0.55 {
                    corner_skin[3] += 1; // Bottom-Right
                }
            }

            let q = ((lum / 64.0) as usize).min(3);
            bucket_r[q] += r as u64;
            bucket_g[q] += g as u64;
            bucket_b[q] += b as u64;
            bucket_cnt[q] += 1;
        }
    }

    let n = (w * h) as f64;
    let mean_luma = sum_luma / n;
    let var_luma: f64 = luma.iter().map(|v| (v - mean_luma).powi(2)).sum::<f64>() / n;
    let contrast = (var_luma.sqrt() / 75.0).clamp(0.0, 1.0);

    for y in 1..(h - 1) {
        for x in 1..(w - 1) {
            let c = luma[y * w + x];
            let gx = (luma[y * w + x + 1] - luma[y * w + x - 1]).abs();
            let gy = (luma[(y + 1) * w + x] - luma[(y - 1) * w + x]).abs();
            let e = gx + gy;
            total_edge_energy += e;
            if x < w / 2 {
                left_edge_energy += e;
            }
            let _ = c;
        }
    }

    let avg_edge = total_edge_energy / n;
    let motion_clarity_score = (avg_edge / 42.0).clamp(0.15, 1.0);
    let readability_score = (contrast * 0.7 + (1.0 - ((mean_luma - 128.0).abs() / 128.0)) * 0.3).clamp(0.1, 1.0);
    let scene_interest_score = (contrast * 0.5 + motion_clarity_score * 0.5).clamp(0.1, 1.0);

    let left_ratio = if total_edge_energy > 1.0 {
        left_edge_energy / total_edge_energy
    } else {
        0.5
    };
    let text_safe_score = (1.0 - left_ratio * 0.8).clamp(0.2, 1.0);
    let skin_ratio = skin_hits as f64 / n;
    let face_score = (skin_ratio * 5.0).clamp(0.25, 0.98);
    let expression_score = (face_score * 0.6 + motion_clarity_score * 0.4).clamp(0.2, 0.98);

    // 64-bit dHash on 9x8 downsampled luma
    let dhash = compute_dhash_64(&luma, w, h);

    let mut dominant_colors = Vec::new();
    for q in 0..4 {
        if bucket_cnt[q] > 0 {
            dominant_colors.push([
                (bucket_r[q] / bucket_cnt[q]) as u8,
                (bucket_g[q] / bucket_cnt[q]) as u8,
                (bucket_b[q] / bucket_cnt[q]) as u8,
            ]);
        }
    }

    let focal_rect = if skin_hits >= 8 {
        let cx = (skin_sum_x / skin_hits as f64).clamp(0.18, 0.82);
        let cy = (skin_sum_y / skin_hits as f64).clamp(0.18, 0.82);
        Some(NormalizedRect {
            x: (cx - 0.18).clamp(0.0, 0.64),
            y: (cy - 0.18).clamp(0.0, 0.64),
            width: 0.36,
            height: 0.36,
        })
    } else {
        None
    };

    // Detect webcam ROI in the 4 corners (typical gaming facecam layout)
    let (best_corner_idx, &best_corner_hits) = corner_skin
        .iter()
        .enumerate()
        .max_by_key(|(_, c)| *c)
        .unwrap_or((0, &0));

    let facecam_rect = if best_corner_hits >= 4 {
        Some(match best_corner_idx {
            0 => NormalizedRect { x: 0.02, y: 0.04, width: 0.28, height: 0.36 }, // TL
            1 => NormalizedRect { x: 0.70, y: 0.04, width: 0.28, height: 0.36 }, // TR
            2 => NormalizedRect { x: 0.02, y: 0.58, width: 0.28, height: 0.38 }, // BL
            _ => NormalizedRect { x: 0.70, y: 0.58, width: 0.28, height: 0.38 }, // BR
        })
    } else {
        // Default gaming corner fallback (bottom-left) so user still gets an editable Facecam Panel
        Some(NormalizedRect { x: 0.02, y: 0.58, width: 0.28, height: 0.38 })
    };

    Some(ImageAnalysisMetrics {
        face_score,
        expression_score,
        readability_score,
        motion_clarity_score,
        scene_interest_score,
        text_safe_score,
        dhash,
        dominant_colors,
        focal_rect,
        facecam_rect,
    })
}

fn compute_dhash_64(luma: &[f64], w: usize, h: usize) -> u64 {
    let mut hash = 0u64;
    let mut bit = 0u32;
    for row in 0..8 {
        let sy = (row * h) / 8;
        for col in 0..8 {
            let sx1 = (col * w) / 9;
            let sx2 = ((col + 1) * w) / 9;
            let a = luma[sy * w + sx1.min(w - 1)];
            let b = luma[sy * w + sx2.min(w - 1)];
            if a > b {
                hash |= 1u64 << bit;
            }
            bit += 1;
        }
    }
    hash
}

fn parse_ppm_p6(data: &[u8]) -> Option<(usize, usize, &[u8])> {
    let mut i = 0;
    let mut tokens: Vec<String> = Vec::new();
    while i < data.len() && tokens.len() < 4 {
        while i < data.len() && data[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < data.len() && data[i] == b'#' {
            while i < data.len() && data[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        let start = i;
        while i < data.len() && !data[i].is_ascii_whitespace() {
            i += 1;
        }
        if start < i {
            tokens.push(String::from_utf8_lossy(&data[start..i]).to_string());
        }
    }
    if tokens.len() < 4 || tokens[0] != "P6" {
        return None;
    }
    let w: usize = tokens[1].parse().ok()?;
    let h: usize = tokens[2].parse().ok()?;
    if i < data.len() && data[i].is_ascii_whitespace() {
        i += 1;
    }
    Some((w, h, &data[i..]))
}

fn sanitize(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

pub fn resolve_fonts_dir(work_dir: &Path) -> Option<PathBuf> {
    let candidates = [
        PathBuf::from("app/assets/fonts"),
        work_dir.join("fonts"),
        PathBuf::from("../app/assets/fonts"),
    ];
    candidates.into_iter().find(|p| p.exists())
}
