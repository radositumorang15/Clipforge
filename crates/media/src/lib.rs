use clipforge_core::CoreError;
use std::path::Path;
use tokio::process::Command;
use tracing::{info, warn};

pub mod caption;

pub struct FfmpegMedia;

#[derive(Debug, Clone)]
pub struct FfmpegCapabilities {
    pub available: bool,
    pub has_libass: bool,
    pub has_nvenc: bool,
    pub version: Option<String>,
}

impl FfmpegMedia {
    pub async fn check_capabilities() -> FfmpegCapabilities {
        let version_out = Command::new("ffmpeg")
            .args(["-nostdin", "-hide_banner", "-version"])
            .output()
            .await;

        let available = version_out.is_ok();
        let version = version_out.ok().and_then(|o| {
            let s = String::from_utf8_lossy(&o.stdout);
            s.lines().next().map(|l| l.to_string())
        });

        let mut has_libass = false;
        let mut has_nvenc = false;

        if available {
            // PRD M3: Periksa nama filter persis agar tidak false positive dengan lowpass/highpass
            if let Ok(filter_out) = Command::new("ffmpeg")
                .args(["-nostdin", "-hide_banner", "-filters"])
                .output()
                .await
            {
                let s = String::from_utf8_lossy(&filter_out.stdout);
                has_libass = s.lines().any(|l| {
                    let parts: Vec<&str> = l.split_whitespace().collect();
                    parts.get(1).map_or(false, |&name| name == "ass" || name == "subtitles")
                });
            }

            // Check encoders for nvenc (h264_nvenc, hevc_nvenc)
            if let Ok(enc_out) = Command::new("ffmpeg")
                .args(["-nostdin", "-hide_banner", "-encoders"])
                .output()
                .await
            {
                let s = String::from_utf8_lossy(&enc_out.stdout);
                has_nvenc = s.contains("nvenc");
            }
        }

        FfmpegCapabilities {
            available,
            has_libass,
            has_nvenc,
            version,
        }
    }

    /// Deteksi durasi video nyata (dalam detik) via ffprobe
    pub async fn probe_duration(path: &Path) -> Result<f64, CoreError> {
        let output = Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-show_entries",
                "format=duration",
                "-of",
                "default=noprint_wrappers=1:nokey=1",
            ])
            .arg(path.as_os_str())
            .output()
            .await
            .map_err(|e| CoreError::ExternalService(format!("Failed to run ffprobe: {}", e)))?;

        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr);
            return Err(CoreError::ExternalService(format!("ffprobe error: {}", err)));
        }

        let s = String::from_utf8_lossy(&output.stdout);
        let duration: f64 = s
            .trim()
            .parse()
            .map_err(|e| CoreError::Validation(format!("Invalid duration output: {}", e)))?;

        Ok(duration)
    }

    /// Ekstrak thumbnail JPEG dari video pada timestamp tertentu (scale 360:-1)
    pub async fn extract_thumbnail(
        input_path: &Path,
        timestamp_s: f64,
        output_path: &Path,
    ) -> Result<(), CoreError> {
        let ts_str = format!("{:.2}", timestamp_s.max(0.0));
        let output = Command::new("ffmpeg")
            .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-ss", &ts_str])
            .arg("-i")
            .arg(input_path.as_os_str())
            .args(["-vf", "scale=360:-1", "-vframes", "1", "-q:v", "3"])
            .arg(output_path.as_os_str())
            .output()
            .await
            .map_err(|e| CoreError::ExternalService(format!("Failed to run ffmpeg for thumbnail: {}", e)))?;

        if !output.status.success() {
            let err_text = String::from_utf8_lossy(&output.stderr);
            return Err(CoreError::ExternalService(format!(
                "FFmpeg thumbnail extraction failed: {}",
                err_text
            )));
        }

        Ok(())
    }

    /// FR-03: Buat proxy audio mono 16 kHz untuk transkripsi Whisper
    pub async fn generate_proxy_audio(
        input_path: &Path,
        output_path: &Path,
    ) -> Result<(), CoreError> {
        info!(
            "Generating 16kHz mono audio proxy: {:?} -> {:?}",
            input_path, output_path
        );

        let output = Command::new("ffmpeg")
            .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-i"])
            .arg(input_path.as_os_str())
            .args(["-vn", "-acodec", "pcm_s16le", "-ar", "16000", "-ac", "1"])
            .arg(output_path.as_os_str())
            .output()
            .await
            .map_err(|e| CoreError::ExternalService(format!("Failed to run ffmpeg: {}", e)))?;

        if !output.status.success() {
            let err_text = String::from_utf8_lossy(&output.stderr);
            return Err(CoreError::ExternalService(format!(
                "FFmpeg audio extraction failed: {}",
                err_text
            )));
        }

        Ok(())
    }

    /// PRD OPT-10 / M2: Buat proxy video 360p ringan untuk analisis cepat tanpa beban berat
    pub async fn generate_proxy_video_360p(
        input_path: &Path,
        output_path: &Path,
    ) -> Result<(), CoreError> {
        info!(
            "Generating lightweight 360p video proxy: {:?} -> {:?}",
            input_path, output_path
        );

        let output = Command::new("ffmpeg")
            .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-i"])
            .arg(input_path.as_os_str())
            .args([
                "-vf",
                "scale=-2:360,fps=15",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-crf",
                "32",
                "-an",
            ])
            .arg(output_path.as_os_str())
            .output()
            .await
            .map_err(|e| CoreError::ExternalService(format!("Failed to run ffmpeg: {}", e)))?;

        if !output.status.success() {
            let err_text = String::from_utf8_lossy(&output.stderr);
            return Err(CoreError::ExternalService(format!(
                "FFmpeg 360p video creation failed: {}",
                err_text
            )));
        }

        Ok(())
    }

    /// Buat proxy video 720p/1080p untuk pratinjau Studio
    pub async fn generate_proxy_video(
        input_path: &Path,
        output_path: &Path,
    ) -> Result<(), CoreError> {
        info!(
            "Generating video preview proxy: {:?} -> {:?}",
            input_path, output_path
        );

        let output = Command::new("ffmpeg")
            .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-i"])
            .arg(input_path.as_os_str())
            .args([
                "-vf",
                "scale=-2:720",
                "-c:v",
                "libx264",
                "-preset",
                "fast",
                "-crf",
                "28",
                "-c:a",
                "aac",
                "-b:a",
                "96k",
            ])
            .arg(output_path.as_os_str())
            .output()
            .await
            .map_err(|e| CoreError::ExternalService(format!("Failed to run ffmpeg: {}", e)))?;

        if !output.status.success() {
            let err_text = String::from_utf8_lossy(&output.stderr);
            return Err(CoreError::ExternalService(format!(
                "FFmpeg proxy video creation failed: {}",
                err_text
            )));
        }

        Ok(())
    }

    /// Ekstraksi profil RMS audio per hop (detik) dari file WAV mono 16kHz PCM (PRD Bagian 6 & 16.1)
    pub async fn extract_audio_rms_profile(
        wav_path: &Path,
        hop_s: f64,
    ) -> Result<Vec<f32>, CoreError> {
        let bytes = tokio::fs::read(wav_path)
            .await
            .map_err(|e| CoreError::ExternalService(format!("Failed to read wav file: {}", e)))?;

        if bytes.len() < 44 {
            return Ok(Vec::new());
        }

        // Cari chunk "data" di header WAV
        let mut data_start = 44;
        for i in 12..bytes.len().saturating_sub(4) {
            if &bytes[i..i + 4] == b"data" {
                data_start = i + 8;
                break;
            }
        }

        if data_start >= bytes.len() {
            return Ok(Vec::new());
        }

        let pcm_data = &bytes[data_start..];
        let num_samples = pcm_data.len() / 2;
        let sample_rate = 16000.0f64;
        let samples_per_hop = (sample_rate * hop_s).max(1.0) as usize;

        let mut rms_profile = Vec::new();
        let mut hop_sum_sq = 0.0f64;
        let mut hop_count = 0usize;

        for i in 0..num_samples {
            let b0 = pcm_data[i * 2];
            let b1 = pcm_data[i * 2 + 1];
            let sample = i16::from_le_bytes([b0, b1]) as f64 / 32768.0;

            hop_sum_sq += sample * sample;
            hop_count += 1;

            if hop_count >= samples_per_hop {
                let rms = (hop_sum_sq / hop_count as f64).sqrt() as f32;
                rms_profile.push(rms);
                hop_sum_sq = 0.0;
                hop_count = 0;
            }
        }

        if hop_count > 0 {
            let rms = (hop_sum_sq / hop_count as f64).sqrt() as f32;
            rms_profile.push(rms);
        }

        Ok(rms_profile)
    }

    /// FR-12, FR-48: Render clip final dengan trim, opsi crop 9:16 (center / blur_fill), NVENC / CPU fallback
    pub async fn render_clip(
        input_path: &Path,
        output_path: &Path,
        start_s: f64,
        end_s: f64,
        crop_mode: &str,
        try_nvenc: bool,
    ) -> Result<(), CoreError> {
        Self::render_clip_with_ass(
            input_path,
            output_path,
            start_s,
            end_s,
            crop_mode,
            try_nvenc,
            None,
        )
        .await
    }

    /// FR-12, FR-64, PRD M8, M9: Render clip dengan pembakaran subtitle ASS, pixel format yuv420p & movflags +faststart
    pub async fn render_clip_with_ass(
        input_path: &Path,
        output_path: &Path,
        start_s: f64,
        end_s: f64,
        crop_mode: &str,
        try_nvenc: bool,
        ass_path: Option<&Path>,
    ) -> Result<(), CoreError> {
        let duration = end_s - start_s;
        if duration <= 0.0 {
            return Err(CoreError::Validation(
                "Clip duration must be positive".to_string(),
            ));
        }

        info!(
            "Rendering clip ({:.2}s to {:.2}s, duration {:.2}s, crop {}, with_ass: {})",
            start_s,
            end_s,
            duration,
            crop_mode,
            ass_path.is_some()
        );

        let vf_filter = match (crop_mode, ass_path) {
            ("blur_fill" | "blur" | "blur_bg", Some(ass_file)) => {
                let ass_escaped = ass_file
                    .to_string_lossy()
                    .replace('\\', "/")
                    .replace(':', "\\:");
                format!(
                    "[0:v]scale=1080:1920:force_original_aspect_ratio=increase,crop=1080:1920,boxblur=20:20[bg]; \
                     [0:v]scale=1080:1920:force_original_aspect_ratio=decrease,scale=trunc(iw/2)*2:trunc(ih/2)*2[fg]; \
                     [bg][fg]overlay=(W-w)/2:(H-h)/2[composed]; \
                     [composed]ass='{}'",
                    ass_escaped
                )
            }
            ("blur_fill" | "blur" | "blur_bg", None) => {
                "[0:v]scale=1080:1920:force_original_aspect_ratio=increase,crop=1080:1920,boxblur=20:20[bg]; \
                 [0:v]scale=1080:1920:force_original_aspect_ratio=decrease,scale=trunc(iw/2)*2:trunc(ih/2)*2[fg]; \
                 [bg][fg]overlay=(W-w)/2:(H-h)/2".to_string()
            }
            ("white" | "white_bg", Some(ass_file)) | ("black" | "black_bg", Some(ass_file)) => {
                let bg = if crop_mode.contains("white") { "white" } else { "black" };
                let ass_escaped = ass_file.to_string_lossy().replace('\\', "/").replace(':', "\\:");
                format!(
                    "color=c={bg}:s=1080x1920:d={duration}[bg];[0:v]scale=1080:1920:force_original_aspect_ratio=decrease[fg];[bg][fg]overlay=(W-w)/2:(H-h)/2,ass='{ass_escaped}'"
                )
            }
            ("white" | "white_bg", None) | ("black" | "black_bg", None) => {
                let bg = if crop_mode.contains("white") { "white" } else { "black" };
                format!(
                    "color=c={bg}:s=1080x1920:d={duration}[bg];[0:v]scale=1080:1920:force_original_aspect_ratio=decrease[fg];[bg][fg]overlay=(W-w)/2:(H-h)/2"
                )
            }
            ("square_frame" | "square" | "gaming", Some(ass_file)) => {
                let ass_escaped = ass_file.to_string_lossy().replace('\\', "/").replace(':', "\\:");
                format!("color=c=black:s=1080x1920:d={duration}[bg];[0:v]scale=1080:1080:force_original_aspect_ratio=decrease[fg];[bg][fg]overlay=(W-w)/2:(H-h)/2,ass='{ass_escaped}'")
            }
            ("square_frame" | "square" | "gaming", None) => {
                format!("color=c=black:s=1080x1920:d={duration}[bg];[0:v]scale=1080:1080:force_original_aspect_ratio=decrease[fg];[bg][fg]overlay=(W-w)/2:(H-h)/2")
            }
            ("center" | "crop_9_16", Some(ass_file)) => {
                let ass_escaped = ass_file
                    .to_string_lossy()
                    .replace('\\', "/")
                    .replace(':', "\\:");
                format!("crop=ih*9/16:ih,scale=1080:1920,ass='{}'", ass_escaped)
            }
            ("center" | "crop_9_16", None) => "crop=ih*9/16:ih,scale=1080:1920".to_string(),
            (_, Some(ass_file)) => {
                let ass_escaped = ass_file
                    .to_string_lossy()
                    .replace('\\', "/")
                    .replace(':', "\\:");
                format!("scale=1080:1920,ass='{}'", ass_escaped)
            }
            (_, None) => "scale=1080:1920".to_string(),
        };

        let start_str = format!("{:.3}", start_s);
        let duration_str = format!("{:.3}", duration);

        let codecs = if try_nvenc {
            vec!["h264_nvenc", "libx264"]
        } else {
            vec!["libx264"]
        };

        let mut last_err = String::new();

        for vcodec in codecs {
            let mut base_cmd = Command::new("ffmpeg");
            base_cmd
                .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-ss", &start_str, "-t", &duration_str, "-i"])
                .arg(input_path.as_os_str());

            if vf_filter.contains('[') {
                base_cmd.args(["-filter_complex", &vf_filter]);
            } else {
                base_cmd.args(["-vf", &vf_filter]);
            }

            base_cmd.args([
                "-c:v", vcodec,
                "-pix_fmt", "yuv420p",
                "-movflags", "+faststart",
                "-c:a", "aac",
                "-b:a", "192k",
            ]);
            base_cmd.arg(output_path.as_os_str());

            match base_cmd.output().await {
                Ok(out) if out.status.success() => return Ok(()),
                Ok(out) => {
                    let err_text = String::from_utf8_lossy(&out.stderr);
                    warn!("FFmpeg render with {} failed: {}", vcodec, err_text);
                    last_err = err_text.trim().to_string();
                }
                Err(e) => {
                    warn!("FFmpeg render with {} failed to start: {}", vcodec, e);
                    last_err = e.to_string();
                }
            }
        }

        Err(CoreError::ExternalService(format!(
            "FFmpeg render failed for all codecs: {}",
            last_err
        )))
    }
}
