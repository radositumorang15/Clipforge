use clipforge_core::CoreError;

use std::path::Path;

use tokio::process::Command;

use tracing::{info, warn};

pub mod caption;
pub mod overlay;
pub mod transform;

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

    /// Ekstrak contact sheet 6-8 frame dalam grid 4x2 untuk visual feedback Critic (Gemini B)
    pub async fn extract_contact_sheet(
        input_path: &Path,
        output_path: &Path,
        duration_s: f64,
    ) -> Result<(), CoreError> {
        let fps = (8.0 / duration_s.max(1.0)).min(2.0);
        let filter = format!("fps={:.3},scale=270:480,tile=4x2", fps);

        let output = Command::new("ffmpeg")
            .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-i"])
            .arg(input_path.as_os_str())
            .args(["-vf", &filter, "-vframes", "1", "-q:v", "3"])
            .arg(output_path.as_os_str())
            .output()
            .await
            .map_err(|e| CoreError::ExternalService(format!("Failed to run ffmpeg for contact sheet: {}", e)))?;

        if !output.status.success() {
            let err_text = String::from_utf8_lossy(&output.stderr);
            return Err(CoreError::ExternalService(format!(
                "FFmpeg contact sheet extraction failed: {}",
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

            1080,

            1920,

            try_nvenc,

            None,

        )

        .await

    }

    /// FR-12, FR-64, PRD OPT-21, M8, M9: Render clip dengan aspek rasio dinamis, crop cerdas, dan pembakaran subtitle ASS

    pub async fn render_clip_with_ass(

        input_path: &Path,

        output_path: &Path,

        start_s: f64,

        end_s: f64,

        crop_mode: &str,

        target_w: u32,

        target_h: u32,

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

            "Rendering clip ({:.2}s to {:.2}s, duration {:.2}s, res {}x{}, crop {}, with_ass: {})",

            start_s,

            end_s,

            duration,

            target_w,

            target_h,

            crop_mode,

            ass_path.is_some()

        );

        // PRD C3: fontsdir untuk libass di Windows

        let ass_filter_suffix = if let Some(ass_file) = ass_path {

            let ass_escaped = ass_file

                .to_string_lossy()

                .replace('\\', "/")

                .replace(':', "\\:");

            format!(",ass='{}':fontsdir='C\\:/Windows/Fonts'", ass_escaped)

        } else {

            String::new()

        };

        let vf_filter = match crop_mode {

            "blur_fill" | "blur" | "blur_bg" => {

                let ass_filter = if ass_filter_suffix.is_empty() {

                    String::new()

                } else {

                    format!(";[composed]{}", ass_filter_suffix.trim_start_matches(','))

                };

                format!(
                    "[0:v]scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h},boxblur=20:20[bg];[0:v]scale={w}:{h}:force_original_aspect_ratio=decrease,scale=trunc(iw/2)*2:trunc(ih/2)*2[fg];[bg][fg]overlay=(W-w)/2:(H-h)/2[composed]{ass_filter}",
                    w = target_w,
                    h = target_h,
                    ass_filter = ass_filter
                )

            }

            "white" | "white_bg" | "black" | "black_bg" => {

                let bg = if crop_mode.contains("white") { "white" } else { "black" };

                format!(

                    "color=c={bg}:s={w}x{h}:d={duration}:r=30[bg];[0:v]scale={w}:{h}:force_original_aspect_ratio=decrease[fg];[bg][fg]overlay=(W-w)/2:(H-h)/2{ass_suffix}",

                    bg = bg,

                    w = target_w,

                    h = target_h,

                    duration = duration,

                    ass_suffix = ass_filter_suffix

                )

            }

            "square_frame" | "square" | "gaming" => {

                format!(

                    "color=c=black:s={w}x{h}:d={duration}:r=30[bg];[0:v]scale={w}:{w}:force_original_aspect_ratio=decrease[fg];[bg][fg]overlay=(W-w)/2:(H-h)/2{ass_suffix}",

                    w = target_w,

                    h = target_h,

                    duration = duration,

                    ass_suffix = ass_filter_suffix

                )

            }

            "center" | "crop_9_16" | "face_follow" | "face" | "face_tracking" => {

                // PRD OPT-21: Center / face follow crop proporsional tanpa meregangkan video

                format!(

                    "crop=min(iw\\,ih*{w}/{h}):min(ih\\,iw*{h}/{w}),scale={w}:{h}{ass_suffix}",

                    w = target_w,

                    h = target_h,

                    ass_suffix = ass_filter_suffix

                )

            }

            _ => {

                format!("scale={w}:{h}{ass_suffix}", w = target_w, h = target_h, ass_suffix = ass_filter_suffix)

            }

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

    /// Ekspresi waktu FFmpeg untuk beat tertentu (CAM_PUNCH_IN_SPEAKER, CAM_SPLIT_SCREEN, CAM_PAN_DOCUMENT)
    pub fn build_camera_expr(
        motion_spec: Option<&serde_json::Value>,
        target_cam: &str,
    ) -> Option<String> {
        let beats = motion_spec?.get("beats")?.as_array()?;
        let mut intervals = Vec::new();
        for b in beats {
            let cam = b.get("camera").and_then(|v| v.as_str()).unwrap_or("");
            let matches = match target_cam {
                "punch" => cam == "CAM_PUNCH_IN_SPEAKER" || cam.contains("PUNCH") || cam.contains("ZOOM") || cam.contains("SHAKE") || cam.contains("GLITCH") || cam.contains("CHIN") || cam.contains("TENSION") || cam.contains("SPOTLIGHT") || cam.contains("COMBO") || cam.contains("EARTHQUAKE"),
                "split" => cam == "CAM_SPLIT_SCREEN" || cam.contains("SPLIT") || cam.contains("BENTO") || cam.contains("SIDE_BY_SIDE") || cam.contains("CARD_STACK") || cam.contains("PILL_CASCADE"),
                "interlude" => cam == "CAM_PAN_DOCUMENT" || cam.contains("INTERLUDE") || cam.contains("BLACKOUT") || cam.contains("WHITE") || cam.contains("UI_"),
                _ => cam == target_cam || (target_cam == "CAM_PUNCH_IN_SPEAKER" && (cam.contains("PUNCH") || cam.contains("ZOOM") || cam.contains("SHAKE")))
                     || (target_cam == "CAM_SPLIT_SCREEN" && (cam.contains("SPLIT") || cam.contains("BENTO")))
                     || (target_cam == "CAM_PAN_DOCUMENT" && cam.contains("INTERLUDE")),
            };
            if matches {
                let s = b.get("start_ms").and_then(|v| v.as_f64()).unwrap_or(0.0) / 1000.0;
                let e = b.get("end_ms").and_then(|v| v.as_f64()).unwrap_or(0.0) / 1000.0;
                if e > s {
                    intervals.push(format!("between(t\\,{:.2}\\,{:.2})", s, e));
                }
            }
        }
        if intervals.is_empty() {
            None
        } else {
            Some(intervals.join("+"))
        }
    }

    /// Alias kompatibilitas
    #[allow(dead_code)]
    fn build_punch_in_expr(motion_spec: Option<&serde_json::Value>) -> Option<String> {
        Self::build_camera_expr(motion_spec, "CAM_PUNCH_IN_SPEAKER")
    }

    /// Membangun rantai audio filter kompleks untuk efek suara foley sinkron per beat (PRD v3.0 §8.1)
    fn build_sfx_audio_filter(motion_spec: Option<&serde_json::Value>) -> Option<String> {
        let beats = motion_spec?.get("beats")?.as_array()?;
        let mut sfx_chains = Vec::new();
        let mut inputs_count = 1usize; // [0:a] adalah stream ucapan utama

        for b in beats {
            let sfx = match b.get("audio_sfx").and_then(|v| v.as_str()) {
                Some(s) if !s.is_empty() => s,
                _ => continue,
            };
            let start_ms = b.get("start_ms").and_then(|v| v.as_u64()).unwrap_or(0);
            let sfx_idx = inputs_count;
            inputs_count += 1;

            let synth = match sfx {
                "SFX_WHOOSH_SOFT" | "SFX_WHOOSH_TRANSITION" | "SFX_WHOOSH_CHIME" => "anoisesrc=d=0.3:c=pink:r=44100,afade=t=in:ss=0:d=0.1,afade=t=out:st=0.15:d=0.15,bandpass=f=750:w=500,volume=0.25",
                "SFX_POP_BUBBLE" | "SFX_MULTI_POP_CASCADE" | "SFX_POP_CLICK" => "sine=f=520:d=0.12:r=44100,afade=t=out:st=0.03:d=0.09,volume=0.25",
                "SFX_CLICK_MECHANICAL" | "SFX_KEYBOARD_CLACK" | "SFX_MOUSE_CLICK" | "SFX_DIGITAL_TICK" => "sine=f=1200:d=0.05:r=44100,afade=t=out:st=0.01:d=0.04,volume=0.3",
                "SFX_IMPACT_LOW" | "SFX_SUB_BASS_DROP" | "SFX_IMPACT_PUNCH" => "sine=f=80:d=0.4:r=44100,afade=t=out:st=0.05:d=0.35,volume=0.4",
                "SFX_CASH_CHIME" | "SFX_DING_CORRECT" => "sine=f=1800:d=0.3:r=44100,afade=t=out:st=0.05:d=0.25,volume=0.3",
                "SFX_RECORD_SCRATCH" | "SFX_BUZZER_WRONG" => "anoisesrc=d=0.25:c=brown:r=44100,bandpass=f=1200:w=800,volume=0.3",
                _ => "anoisesrc=d=0.2:c=pink:r=44100,volume=0.2",
            };

            sfx_chains.push(format!(
                "{},adelay={}|{}[sfx{}]",
                synth, start_ms, start_ms, sfx_idx
            ));
        }

        if sfx_chains.is_empty() {
            return None;
        }

        let mut mix_inputs = "[0:a]".to_string();
        for i in 1..inputs_count {
            mix_inputs.push_str(&format!("[sfx{}]", i));
        }

        Some(format!(
            "{};{}amix=inputs={}:duration=first[aout]",
            sfx_chains.join(";"),
            mix_inputs,
            inputs_count
        ))
    }

    /// Render clip dengan multi-beat dynamic camera zoom, pembakaran ASS, dan audio SFX tanpa bug pad [composed]
    #[allow(clippy::too_many_arguments)]
    pub async fn render_clip_with_motion(
        input_path: &Path,
        output_path: &Path,
        start_s: f64,
        end_s: f64,
        crop_mode: &str,
        target_w: u32,
        target_h: u32,
        try_nvenc: bool,
        ass_path: Option<&Path>,
        motion_spec: Option<&serde_json::Value>,
    ) -> Result<(), CoreError> {
        let duration = end_s - start_s;
        if duration <= 0.0 {
            return Err(CoreError::Validation("Clip duration must be positive".to_string()));
        }

        let ass_filter_suffix = if let Some(ass_file) = ass_path {
            let ass_escaped = ass_file
                .to_string_lossy()
                .replace('\\', "/")
                .replace(':', "\\:");
            format!(",ass='{}':fontsdir='C\\:/Windows/Fonts'", ass_escaped)
        } else {
            String::new()
        };

        let has_motion = motion_spec
            .and_then(|m| m.get("beats"))
            .and_then(|b| b.as_array())
            .map(|a| !a.is_empty())
            .unwrap_or(false);

        // Coba parsing dan resolusi menggunakan Motion v4 ResolvedMotionPlan
        let resolved_plan = motion_spec.and_then(|spec| {
            let plan: Option<clipforge_motion::SemanticMotionPlan> = serde_json::from_value(spec.clone()).ok()
                .or_else(|| clipforge_motion::SemanticMotionPlan::migrate_from_json(spec).ok());
            let pack_id = spec.get("style_pack_id").and_then(|v| v.as_str()).unwrap_or("");
            let theme = spec.get("canvas_theme").and_then(|v| v.as_str()).unwrap_or("");
            let pack = if pack_id == "editorial_dark" || theme == "THEME_MINIMAL_DARK" || theme == "THEME_NEON_CYBER" {
                clipforge_motion::resolve::StylePack::default_editorial_dark()
            } else if pack_id == "paper_calm" || theme == "THEME_PAPER_DOC" {
                clipforge_motion::resolve::StylePack::default_paper_calm()
            } else {
                clipforge_motion::resolve::StylePack::default_editorial_light()
            };
            plan.map(|p| clipforge_motion::resolve::resolve_motion_plan(&p, "clip", &[], &pack))
        });

        let (vf_filter, resolved_sfx) = if let Some(plan) = &resolved_plan {
            let vf = crate::transform::build_ffmpeg_motion_filter(plan, target_w, target_h, duration, &ass_filter_suffix);
            let sfx = crate::transform::build_ffmpeg_sfx_filter(plan);
            (vf, sfx)
        } else if has_motion {
            let punch_expr = Self::build_camera_expr(motion_spec, "CAM_PUNCH_IN_SPEAKER")
                .unwrap_or_else(|| "0".to_string());

            let vf = format!(
                "[0:v]crop=w='min(iw\\,ih*{w}/{h})/if({punch}\\,1.25\\,1.0)':h='min(ih\\,iw*{h}/{w})/if({punch}\\,1.25\\,1.0)',\
                 scale={w}:{h}{ass_suffix}[vout]",
                w = target_w,
                h = target_h,
                punch = punch_expr,
                ass_suffix = ass_filter_suffix
            );
            (vf, None)
        } else {
            return Self::render_clip_with_ass(
                input_path,
                output_path,
                start_s,
                end_s,
                crop_mode,
                target_w,
                target_h,
                try_nvenc,
                ass_path,
            )
            .await;
        };

        let start_str = format!("{:.3}", start_s);
        let duration_str = format!("{:.3}", duration);
        let codecs = if try_nvenc {
            vec!["h264_nvenc", "libx264"]
        } else {
            vec!["libx264"]
        };

        let sfx_filter = resolved_sfx.or_else(|| Self::build_sfx_audio_filter(motion_spec));
        let (full_filter, map_args) = if let Some(sfx) = sfx_filter {
            (
                format!("{};{}", vf_filter, sfx),
                vec!["-map".to_string(), "[vout]".to_string(), "-map".to_string(), "[aout]".to_string()],
            )
        } else {
            (
                vf_filter,
                vec!["-map".to_string(), "[vout]".to_string(), "-map".to_string(), "0:a?".to_string()],
            )
        };

        let mut last_err = String::new();
        for vcodec in codecs {
            let mut base_cmd = Command::new("ffmpeg");
            base_cmd
                .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-ss", &start_str, "-t", &duration_str, "-i"])
                .arg(input_path.as_os_str())
                .args(["-filter_complex", &full_filter]);

            for m in &map_args {
                base_cmd.arg(m);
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
                    warn!("FFmpeg motion render with {} failed: {}", vcodec, err_text);
                    last_err = err_text.trim().to_string();
                }
                Err(e) => {
                    last_err = e.to_string();
                }
            }
        }

        Err(CoreError::ExternalService(format!(
            "FFmpeg motion render failed for all codecs: {}",
            last_err
        )))
    }
}
