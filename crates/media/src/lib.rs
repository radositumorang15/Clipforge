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
        let version_out = Command::new("ffmpeg").arg("-version").output().await;

        let available = version_out.is_ok();
        let version = version_out.ok().and_then(|o| {
            let s = String::from_utf8_lossy(&o.stdout);
            s.lines().next().map(|l| l.to_string())
        });

        let mut has_libass = false;
        let mut has_nvenc = false;

        if available {
            // Check filters for libass (ass, subtitles)
            if let Ok(filter_out) = Command::new("ffmpeg")
                .args(["-hide_banner", "-filters"])
                .output()
                .await
            {
                let s = String::from_utf8_lossy(&filter_out.stdout);
                has_libass = s.contains("subtitles") || s.contains("ass");
            }

            // Check encoders for nvenc (h264_nvenc, hevc_nvenc)
            if let Ok(enc_out) = Command::new("ffmpeg")
                .args(["-hide_banner", "-encoders"])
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

    /// FR-03: Buat proxy audio mono 16 kHz untuk transkripsi Whisper
    pub async fn generate_proxy_audio(
        input_path: &Path,
        output_path: &Path,
    ) -> Result<(), CoreError> {
        info!(
            "Generating 16kHz mono audio proxy: {:?} -> {:?}",
            input_path, output_path
        );

        // FFmpeg argumen array tanpa shell (PRD Bagian 13)
        let status = Command::new("ffmpeg")
            .arg("-y")
            .arg("-i")
            .arg(input_path.as_os_str())
            .args(["-vn", "-acodec", "pcm_s16le", "-ar", "16000", "-ac", "1"])
            .arg(output_path.as_os_str())
            .status()
            .await
            .map_err(|e| CoreError::ExternalService(format!("Failed to run ffmpeg: {}", e)))?;

        if !status.success() {
            return Err(CoreError::ExternalService(format!(
                "FFmpeg audio extraction exited with status: {}",
                status
            )));
        }

        Ok(())
    }

    /// FR-03: Buat proxy video 360p untuk analisis dan preview cepat
    pub async fn generate_proxy_video(
        input_path: &Path,
        output_path: &Path,
    ) -> Result<(), CoreError> {
        info!(
            "Generating 360p video proxy: {:?} -> {:?}",
            input_path, output_path
        );

        let status = Command::new("ffmpeg")
            .arg("-y")
            .arg("-i")
            .arg(input_path.as_os_str())
            .args([
                "-vf",
                "scale=-2:360",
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
            .status()
            .await
            .map_err(|e| CoreError::ExternalService(format!("Failed to run ffmpeg: {}", e)))?;

        if !status.success() {
            return Err(CoreError::ExternalService(format!(
                "FFmpeg proxy video creation exited with status: {}",
                status
            )));
        }

        Ok(())
    }

    /// FR-12, FR-48: Render clip final dengan trim, opsi crop 9:16 (center / blur_fill), NVENC / CPU fallback
    pub async fn render_clip(
        input_path: &Path,
        output_path: &Path,
        start_s: f64,
        end_s: f64,
        crop_mode: &str, // "center" atau "blur_fill"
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

    /// FR-12, FR-64: Render clip dengan pembakaran subtitle ASS
    pub async fn render_clip_with_ass(
        input_path: &Path,
        output_path: &Path,
        start_s: f64,
        end_s: f64,
        crop_mode: &str, // "center" atau "blur_fill"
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

        // Filter video untuk 9:16 (1080x1920) dengan integrasi libass
        let vf_filter = match (crop_mode, ass_path) {
            ("blur_fill", Some(ass_file)) => {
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
            ("blur_fill", None) => {
                "[0:v]scale=1080:1920:force_original_aspect_ratio=increase,crop=1080:1920,boxblur=20:20[bg]; \
                 [0:v]scale=1080:1920:force_original_aspect_ratio=decrease,scale=trunc(iw/2)*2:trunc(ih/2)*2[fg]; \
                 [bg][fg]overlay=(W-w)/2:(H-h)/2".to_string()
            }
            ("center", Some(ass_file)) => {
                let ass_escaped = ass_file
                    .to_string_lossy()
                    .replace('\\', "/")
                    .replace(':', "\\:");
                format!("crop=ih*9/16:ih,scale=1080:1920,ass='{}'", ass_escaped)
            }
            ("center", None) => "crop=ih*9/16:ih,scale=1080:1920".to_string(),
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
                .arg("-y")
                .arg("-ss")
                .arg(&start_str)
                .arg("-t")
                .arg(&duration_str)
                .arg("-i")
                .arg(input_path.as_os_str());

            if crop_mode == "blur_fill" {
                base_cmd.args(["-filter_complex", &vf_filter]);
            } else {
                base_cmd.args(["-vf", &vf_filter]);
            }

            base_cmd.args(["-c:v", vcodec, "-c:a", "aac", "-b:a", "192k"]);
            base_cmd.arg(output_path.as_os_str());

            match base_cmd.status().await {
                Ok(status) if status.success() => return Ok(()),
                Ok(status) => {
                    warn!("FFmpeg render with {} failed ({})", vcodec, status);
                    last_err = format!("exit status: {}", status);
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
