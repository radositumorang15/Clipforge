use clipforge_core::CoreError;

use std::path::Path;

use tokio::process::Command;

use tracing::{info, warn};

pub mod behind_text;
pub mod camera_director;
pub mod caption;
pub mod caption_build;
pub mod caption_crimson_cinema;
pub mod caption_editorial_red;
pub mod caption_lockup;
pub mod caption_malaka_card;
pub mod caption_quote_card;
pub mod caption_seamless_crimson;
mod font_widths;
pub mod gaming_composition_render;
pub mod hw_profile;
pub mod motion_ass;
pub mod motion_scene;
pub mod overlay;
pub mod resource_monitor;
pub mod text_layout;
pub mod transform;
mod win_job;

pub use clipforge_motion::gaming_composition;
pub use clipforge_motion::resolve::{ResolvedMotionPlan, WordTimestamp};
pub use hw_profile::{
    acquire_media_permit, acquire_media_permit_observed, acquire_prioritized_permit,
    acquire_prioritized_permit_observed, active_ffmpeg_processes, hardware_capabilities,
    interactive_queue_depth, is_nvenc_runtime_failed, mark_nvenc_runtime_failed,
    CapabilityStatus, HardwareCapabilities, MediaPriority, PerformanceProfile,
};
pub use resource_monitor::{
    current_pressure_level, ensure_sufficient_disk_space, latest_resource_snapshot,
    sample_gpu_runtime_async, sample_resource_pressure, ResourcePressureLevel, ResourceSnapshot,
};
pub use motion_scene::MotionScene;
pub use transform::{
    behind_media_span, behind_media_spans, close_footage_tail, cold_open_range, edit_has_behind_media,
    hook_footage_head, merge_spans, FaceSample, FaceTrack, ManualAngle, MediaOverlay, TimedEffect,
    TimelineSfx,
};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct FilmstripMeta {
    pub origin_ms: u64,
    pub interval_ms: u32,
    pub frame_w: u32,
    pub frame_h: u32,
    pub cols: u32,
    pub count: u32,
}

/// Data motion yang sudah disiapkan pipeline untuk satu render.
#[derive(Clone, Copy)]
pub struct MotionRenderOptions<'a> {
    pub resolved: Option<&'a ResolvedMotionPlan>,
    pub scene: Option<&'a MotionScene>,
    pub face_track: Option<&'a FaceTrack>,
    /// Awal render relatif awal klip (detik), mis. preview sebagian. Waktu plan/ASS relatif awal klip.
    pub time_offset_s: f64,
    /// Dipanggil dengan fraksi 0..1 selama FFmpeg encode (dari `-progress`).
    pub progress: Option<&'a (dyn Fn(f64) + Send + Sync)>,
    /// Efek warna/blur dari track Efek timeline editor.
    pub effects: &'a [transform::TimedEffect],
    /// Video/foto dari track Media timeline (B-roll, stiker).
    pub media: &'a [transform::MediaOverlay],
    /// SFX manual dari track Audio timeline editor.
    pub timeline_sfx: &'a [transform::TimelineSfx],
    /// Bila diisi, ikut tulis video tanpa teks ASS (setengah resolusi, tanpa audio) ke path ini.
    pub base_output: Option<&'a Path>,
    /// Bila diisi dan ada media `behind`, tulis render yang sama tanpa media `behind` ke path ini
    /// (sumber lapisan orang di `composite_behind`). File tidak dibuat bila tidak ada media `behind`.
    pub clean_output: Option<&'a Path>,
    /// Angle kamera manual dari tab Angle editor.
    pub angles: &'a [transform::ManualAngle],
    /// Preview: encode cepat berkualitas cukup, bukan pengaturan export final.
    pub draft: bool,
    /// Mode Gaming: fraksi tinggi/lebar panel face (None = 0.5 klasik).
    pub split_face_frac: Option<f64>,
    /// Mode Gaming: true = face|game berdampingan (hstack), false = atas-bawah.
    pub split_horizontal: bool,
    /// Mode Gaming: true = face di slot pertama (atas/kiri).
    pub split_face_first: bool,
    /// Jadwal reframe wajah L/R (t_s, bias) mengikuti selang-seling teks.
    pub face_bias_schedule: &'a [(f64, f64)],
}

impl Default for MotionRenderOptions<'_> {
    fn default() -> Self {
        Self {
            resolved: None,
            scene: None,
            face_track: None,
            time_offset_s: 0.0,
            progress: None,
            effects: &[],
            media: &[],
            timeline_sfx: &[],
            base_output: None,
            clean_output: None,
            angles: &[],
            draft: false,
            split_face_frac: None,
            split_horizontal: false,
            split_face_first: true,
            face_bias_schedule: &[],
        }
    }
}

/// Parameter kualitas encode klip final (TikTok/Reels re-encode sumber).
/// Target ~12–16 Mbps @1080p30 High Profile agar tetap tajam setelah upload.
pub fn production_video_quality_args(vcodec: &str) -> &'static [&'static str] {
    video_quality_args(vcodec)
}

fn video_quality_args(vcodec: &str) -> &'static [&'static str] {
    match vcodec {
        "h264_nvenc" => &[
            "-preset", "p5", "-tune", "hq", "-rc", "vbr",
            "-cq", "15", "-b:v", "14M", "-maxrate", "28M", "-bufsize", "56M",
            "-spatial-aq", "1", "-temporal-aq", "1", "-aq-strength", "8",
            "-profile:v", "high", "-bf", "2", "-g", "60",
        ],
        "h264_qsv" => &[
            "-preset", "medium", "-global_quality", "16", "-look_ahead", "0",
            "-profile:v", "high", "-bf", "2", "-g", "60",
        ],
        "h264_amf" => &[
            "-quality", "quality", "-rc", "cqp", "-qp_i", "15", "-qp_p", "16",
            "-profile:v", "high", "-g", "60",
        ],
        _ => &[
            "-preset", "medium", "-crf", "15", "-profile:v", "high",
            "-x264-params", "keyint=60:min-keyint=60:scenecut=0:ref=4:bframes=2",
            "-maxrate", "28M", "-bufsize", "56M",
        ],
    }
}

fn draft_video_quality_args(vcodec: &str) -> &'static [&'static str] {
    match vcodec {
        "h264_nvenc" => &["-preset", "p2", "-rc", "vbr", "-cq", "23", "-b:v", "0"],
        "h264_qsv" => &["-preset", "veryfast", "-global_quality", "23"],
        "h264_amf" => &["-quality", "speed", "-rc", "cqp", "-qp_i", "23", "-qp_p", "24"],
        _ => &["-preset", "veryfast", "-crf", "22"],
    }
}

/// Audio AAC untuk export final — 320k agar tidak terdengar “pipih” setelah re-encode platform.
pub fn production_audio_quality_args() -> &'static [&'static str] {
    audio_quality_args()
}

fn audio_quality_args() -> &'static [&'static str] {
    &["-c:a", "aac", "-b:a", "320k", "-ar", "48000", "-ac", "2"]
}

/// Spawn FFmpeg with Windows Job Object guard + active FFmpeg process counter + optional progress pipe.
pub async fn run_ffmpeg_tracked(
    cmd: Command,
    duration_s: f64,
    progress: Option<&(dyn Fn(f64) + Send + Sync)>,
) -> std::io::Result<(bool, String)> {
    run_ffmpeg(cmd, duration_s, progress).await
}

/// Jalankan FFmpeg; bila `progress` ada, baca `-progress pipe:1` dan laporkan fraksi waktu ter-encode.
/// Mengembalikan (sukses, stderr).
async fn run_ffmpeg(
    mut cmd: Command,
    duration_s: f64,
    progress: Option<&(dyn Fn(f64) + Send + Sync)>,
) -> std::io::Result<(bool, String)> {
    use std::process::Stdio;
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};

    let started = std::time::Instant::now();
    cmd.kill_on_drop(true);
    let _ffmpeg_counter = hw_profile::ActiveFfmpegGuard::enter();
    let Some(cb) = progress else {
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let child = cmd.spawn()?;
        let _job_guard = win_job::ChildJobGuard::attach(child.id());
        let out = child.wait_with_output().await?;
        let success = out.status.success();
        tracing::info!(
            target: "clipforge::perf",
            operation = "ffmpeg_exec",
            duration_s,
            elapsed_ms = started.elapsed().as_millis() as u64,
            has_progress = false,
            success,
            "[PERF]"
        );
        return Ok((success, String::from_utf8_lossy(&out.stderr).into_owned()));
    };
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn()?;
    let _job_guard = win_job::ChildJobGuard::attach(child.id());
    let stdout = child.stdout.take().expect("stdout piped");
    let mut stderr = child.stderr.take().expect("stderr piped");
    let err_task = tokio::spawn(async move {
        let mut s = String::new();
        let _ = stderr.read_to_string(&mut s).await;
        s
    });
    let mut lines = BufReader::new(stdout).lines();
    let mut last = -1.0;
    while let Some(line) = lines.next_line().await? {
        // out_time_ms di FFmpeg sebenarnya juga mikrodetik
        let v = line.strip_prefix("out_time_us=").or_else(|| line.strip_prefix("out_time_ms="));
        if let Some(us) = v.and_then(|v| v.trim().parse::<f64>().ok()) {
            let frac = if duration_s > 0.0 { (us / 1e6 / duration_s).clamp(0.0, 1.0) } else { 0.0 };
            if frac != last {
                last = frac;
                cb(frac);
            }
        } else if line == "progress=end" {
            cb(1.0);
        }
    }
    let status = child.wait().await?;
    let err = err_task.await.unwrap_or_default();
    let success = status.success();
    tracing::info!(
        target: "clipforge::perf",
        operation = "ffmpeg_exec",
        duration_s,
        elapsed_ms = started.elapsed().as_millis() as u64,
        has_progress = true,
        success,
        "[PERF]"
    );
    Ok((success, err))
}

/// Akhiran filter `ass=` dengan fontsdir ke font bundel (assets/fonts) bila ada.
pub fn ass_filter_suffix(ass_file: &Path) -> String {
    let fonts = motion_scene::resolve_asset_file("assets/fonts")
        .map(|p| transform::escape_filter_path(&p))
        .unwrap_or_else(|| "C\\:/Windows/Fonts".to_string());
    format!(",ass='{}':fontsdir='{}'", transform::escape_filter_path(ass_file), fonts)
}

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
        hw_profile::hardware_capabilities().await.ffmpeg.clone()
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

    /// Dimensi video (lebar, tinggi) stream video pertama via ffprobe
    pub async fn probe_dimensions(path: &Path) -> Result<(u32, u32), CoreError> {
        let output = Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-select_streams",
                "v:0",
                "-show_entries",
                "stream=width,height:stream_side_data=rotation",
                "-of",
                "default=noprint_wrappers=1",
            ])
            .arg(path.as_os_str())
            .output()
            .await
            .map_err(|e| CoreError::ExternalService(format!("Failed to run ffprobe: {}", e)))?;
        let s = String::from_utf8_lossy(&output.stdout);
        let mut w = 0u32;
        let mut h = 0u32;
        let mut rotation = 0i32;
        for line in s.lines() {
            if let Some(v) = line.strip_prefix("width=") {
                w = v.trim().parse().unwrap_or(0);
            } else if let Some(v) = line.strip_prefix("height=") {
                h = v.trim().parse().unwrap_or(0);
            } else if let Some(v) = line.strip_prefix("rotation=") {
                rotation = v.trim().parse().unwrap_or(0);
            }
        }
        if w == 0 || h == 0 {
            return Err(CoreError::Validation(format!("Cannot read video dimensions: {}", s.trim())));
        }
        if rotation.abs() == 90 || rotation.abs() == 270 {
            std::mem::swap(&mut w, &mut h);
        }
        Ok((w, h))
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

    /// Generate a 2D sprite sheet grid (`cols × rows`) for timeline filmstrip rendering.
    /// Uses fast keyframe seek (`-ss` before `-i`) and caps width to `10 × 128 = 1280 px`
    /// so it stays well within desktop GPU texture limits.
    pub async fn generate_filmstrip_sprite(
        input_path: &Path,
        output_jpg: &Path,
        start_s: f64,
        duration_s: f64,
    ) -> Result<FilmstripMeta, CoreError> {
        let dur = duration_s.max(1.0);
        let target_frames = (dur / 1.0).round().clamp(16.0, 60.0) as u32;
        let interval_s = (dur / target_frames as f64).max(0.25);
        let fps = 1.0 / interval_s;

        let (fw, fh) = (128u32, 72u32);
        let cols = 10u32;
        let rows = target_frames.div_ceil(cols).max(1);

        let vf = format!(
            "fps={fps:.4},scale={fw}:{fh}:force_original_aspect_ratio=increase,\
             crop={fw}:{fh},tile={cols}x{rows}"
        );

        let mut cmd = Command::new("ffmpeg");
        cmd.args([
            "-nostdin",
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-ss",
            &format!("{:.3}", start_s.max(0.0)),
            "-t",
            &format!("{:.3}", dur),
            "-i",
        ])
        .arg(input_path.as_os_str())
        .args(["-vf", &vf, "-frames:v", "1", "-q:v", "5"])
        .arg(output_jpg.as_os_str());

        let (ok, err) = run_ffmpeg(cmd, 0.0, None)
            .await
            .map_err(|e| CoreError::ExternalService(format!("ffmpeg filmstrip error: {e}")))?;
        if !ok {
            return Err(CoreError::ExternalService(format!(
                "Filmstrip gagal: {err}"
            )));
        }

        Ok(FilmstripMeta {
            origin_ms: (start_s.max(0.0) * 1000.0).round() as u64,
            interval_ms: (interval_s * 1000.0).round() as u32,
            frame_w: fw,
            frame_h: fh,
            cols,
            count: target_frames,
        })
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

            .kill_on_drop(true)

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

        let _permit = hw_profile::acquire_prioritized_permit(hw_profile::MediaPriority::Background).await;

        let mut cmd = Command::new("ffmpeg");
        cmd.args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-i"])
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
            .arg(output_path.as_os_str());

        let (ok, err_text) = run_ffmpeg(cmd, 0.0, None)
            .await
            .map_err(|e| CoreError::ExternalService(format!("Failed to run ffmpeg: {}", e)))?;

        if !ok {
            return Err(CoreError::ExternalService(format!(
                "FFmpeg 360p video creation failed: {}",
                err_text
            )));
        }

        Ok(())

    }

    /// Proxy pratinjau adaptif (540p Low / 720p Balanced / 1080p High):
    /// gunakan HW encoder teruji bila tersedia (NVENC/QSV/AMF), fallback libx264.
    /// Memakai prioritas Background agar tidak memblok preview/export interaktif.
    pub async fn generate_proxy_video_with_progress(
        input_path: &Path,
        output_path: &Path,
        duration_s: f64,
        progress: Option<&(dyn Fn(f64) + Send + Sync)>,
    ) -> Result<(), CoreError> {
        info!("Generating video preview proxy (progress): {:?} -> {:?}", input_path, output_path);
        let _permit = hw_profile::acquire_prioritized_permit(hw_profile::MediaPriority::Background).await;
        let hw = hw_profile::hardware_capabilities().await;
        let profile = hw_profile::effective_profile(hw);
        let max_h = hw_profile::proxy_max_height(profile);
        let vf = format!("scale=-2:'min({max_h},ih)'");
        let codec_order = hw_profile::active_codec_chain(true, hw);
        let mut last_err = String::new();
        let noop = |_: f64| {};
        let cb: &(dyn Fn(f64) + Send + Sync) = progress.unwrap_or(&noop);

        // NOTE: Measured benchmark on GTX 1650 Ti shows CPU decode + CPU scale + h264_nvenc
        // runs in 4,304 ms vs 10,221 ms with `-hwaccel cuda` (due to GPU->CPU frame download).
        for vcodec in codec_order {
            let enc: &[&str] = match vcodec {
                "h264_nvenc" => &[
                    "-c:v", "h264_nvenc", "-preset", "p1", "-rc", "vbr", "-cq", "28", "-b:v", "0",
                ],
                "h264_qsv" => &["-c:v", "h264_qsv", "-preset", "veryfast", "-global_quality", "26"],
                "h264_amf" => &["-c:v", "h264_amf", "-quality", "speed", "-rc", "cqp", "-qp_i", "26", "-qp_p", "28"],
                _ => &["-c:v", "libx264", "-preset", "veryfast", "-crf", "28"],
            };

            let mut cmd = Command::new("ffmpeg");
            cmd.args(["-nostdin", "-hide_banner", "-loglevel", "error", "-nostats", "-progress", "pipe:1", "-y", "-i"])
                .arg(input_path.as_os_str())
                .args(["-vf", &vf, "-fpsmax", "30"])
                .args(enc)
                .args(["-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "96k", "-movflags", "+faststart"])
                .arg(output_path.as_os_str());
            match run_ffmpeg(cmd, duration_s, Some(cb)).await {
                Ok((true, _)) => return Ok(()),
                Ok((false, err)) => {
                    hw_profile::mark_codec_runtime_failed(vcodec);
                    warn!("Proxy encoder {} gagal, mencoba fallback: {}", vcodec, err.trim());
                    last_err = err;
                }
                Err(e) => {
                    hw_profile::mark_codec_runtime_failed(vcodec);
                    last_err = e.to_string();
                }
            }
        }
        Err(CoreError::ExternalService(format!("FFmpeg proxy video creation failed: {}", last_err)))
    }

    /// Proxy audio mono 16 kHz (Whisper) dengan laporan progres 0..1.
    pub async fn generate_proxy_audio_with_progress(
        input_path: &Path,
        output_path: &Path,
        duration_s: f64,
        progress: Option<&(dyn Fn(f64) + Send + Sync)>,
    ) -> Result<(), CoreError> {
        let _permit = hw_profile::acquire_prioritized_permit(hw_profile::MediaPriority::Background).await;
        let mut cmd = Command::new("ffmpeg");
        cmd.args(["-nostdin", "-hide_banner", "-loglevel", "error", "-nostats", "-progress", "pipe:1", "-y", "-i"])
            .arg(input_path.as_os_str())
            .args(["-vn", "-acodec", "pcm_s16le", "-ar", "16000", "-ac", "1"])
            .arg(output_path.as_os_str());
        let noop = |_: f64| {};
        let cb: &(dyn Fn(f64) + Send + Sync) = progress.unwrap_or(&noop);
        match run_ffmpeg(cmd, duration_s, Some(cb)).await {
            Ok((true, _)) => Ok(()),
            Ok((false, err)) => Err(CoreError::ExternalService(format!("FFmpeg audio extraction failed: {}", err))),
            Err(e) => Err(CoreError::ExternalService(format!("Failed to run ffmpeg: {}", e))),
        }
    }

    /// Buat proxy video 720p untuk pratinjau Studio secara atomik (.tmp.mp4 -> rename) + HW/SW fallback.
    pub async fn generate_proxy_video(
        input_path: &Path,
        output_path: &Path,
    ) -> Result<(), CoreError> {
        let duration_s = Self::probe_duration(input_path).await.unwrap_or(0.0);
        let tmp = output_path.with_extension("tmp.mp4");
        let res = Self::generate_proxy_video_with_progress(input_path, &tmp, duration_s, None).await;
        match res {
            Ok(()) => {
                if let Err(e) = tokio::fs::rename(&tmp, output_path).await {
                    let _ = tokio::fs::remove_file(&tmp).await;
                    return Err(CoreError::ExternalService(format!(
                        "Failed to finalize proxy video: {}",
                        e
                    )));
                }
                Ok(())
            }
            Err(e) => {
                let _ = tokio::fs::remove_file(&tmp).await;
                Err(e)
            }
        }
    }

    /// Ekstraksi profil RMS audio per hop (detik) dari file WAV mono 16kHz PCM (PRD Bagian 6 & 16.1)
    /// Streaming via `spawn_blocking` + `BufReader` 64 KB agar tidak memuat ratusan MB WAV ke RAM.
    pub async fn extract_audio_rms_profile(
        wav_path: &Path,
        hop_s: f64,
    ) -> Result<Vec<f32>, CoreError> {
        let path = wav_path.to_path_buf();
        tokio::task::spawn_blocking(move || {
            use std::io::{BufReader, Read, Seek, SeekFrom};
            let file = std::fs::File::open(&path)
                .map_err(|e| CoreError::ExternalService(format!("Failed to read wav file: {}", e)))?;
            let file_len = file.metadata().map(|m| m.len()).unwrap_or(0);
            if file_len < 44 {
                return Ok(Vec::new());
            }
            let mut reader = BufReader::with_capacity(64 * 1024, file);
            let mut hdr = vec![0u8; file_len.min(4096) as usize];
            reader
                .read_exact(&mut hdr)
                .map_err(|e| CoreError::ExternalService(format!("Failed to read wav header: {}", e)))?;
            let mut data_start = 44u64;
            for i in 12..hdr.len().saturating_sub(4) {
                if &hdr[i..i + 4] == b"data" {
                    data_start = (i + 8) as u64;
                    break;
                }
            }
            if data_start >= file_len {
                return Ok(Vec::new());
            }
            reader
                .seek(SeekFrom::Start(data_start))
                .map_err(|e| CoreError::ExternalService(format!("Failed to seek wav data: {}", e)))?;

            let samples_per_hop = (16000.0f64 * hop_s).max(1.0) as usize;
            let mut rms_profile = Vec::new();
            let mut hop_sum_sq = 0.0f64;
            let mut hop_count = 0usize;
            let mut buf = [0u8; 64 * 1024];
            let mut carry: Option<u8> = None;

            loop {
                let n = reader
                    .read(&mut buf)
                    .map_err(|e| CoreError::ExternalService(format!("Failed to stream wav: {}", e)))?;
                if n == 0 {
                    break;
                }
                let mut idx = 0usize;
                if let Some(prev) = carry.take() {
                    let sample = i16::from_le_bytes([prev, buf[0]]) as f64 / 32768.0;
                    hop_sum_sq += sample * sample;
                    hop_count += 1;
                    if hop_count >= samples_per_hop {
                        rms_profile.push((hop_sum_sq / hop_count as f64).sqrt() as f32);
                        hop_sum_sq = 0.0;
                        hop_count = 0;
                    }
                    idx = 1;
                }
                while idx + 1 < n {
                    let sample = i16::from_le_bytes([buf[idx], buf[idx + 1]]) as f64 / 32768.0;
                    hop_sum_sq += sample * sample;
                    hop_count += 1;
                    if hop_count >= samples_per_hop {
                        rms_profile.push((hop_sum_sq / hop_count as f64).sqrt() as f32);
                        hop_sum_sq = 0.0;
                        hop_count = 0;
                    }
                    idx += 2;
                }
                if idx < n {
                    carry = Some(buf[idx]);
                }
            }
            if hop_count > 0 {
                rms_profile.push((hop_sum_sq / hop_count as f64).sqrt() as f32);
            }
            Ok(rms_profile)
        })
        .await
        .map_err(|e| CoreError::ExternalService(format!("WAV RMS task panicked: {}", e)))?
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
                    format!("[composed];[composed]{}", ass_filter_suffix.trim_start_matches(','))
                };

                format!(
                    "[0:v]scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h},boxblur=20:20[bg];[0:v]scale={w}:{h}:force_original_aspect_ratio=decrease,scale=trunc(iw/2)*2:trunc(ih/2)*2[fg];[bg][fg]overlay=(W-w)/2:(H-h)/2{ass_filter}",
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

            "frame_3x4" => {
                let fh = transform::BaseFill::Frame34.frame_height(target_w, target_h).unwrap_or(target_h);
                format!(
                    "crop=min(iw\\,ih*{w}/{fh}):min(ih\\,iw*{fh}/{w}),scale={w}:{fh},pad={w}:{h}:0:(oh-ih)/2:color=black{ass_suffix}",
                    w = target_w,
                    h = target_h,
                    fh = fh,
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

        let _permit = hw_profile::acquire_media_permit().await;
        let hw = hw_profile::hardware_capabilities().await;

        let start_str = format!("{:.3}", start_s);

        let duration_str = format!("{:.3}", duration);

        let codecs = hw_profile::active_codec_chain(try_nvenc, hw);

        let mut last_err = String::new();

        for &vcodec in codecs.iter() {

            let mut base_cmd = Command::new("ffmpeg");

            base_cmd

                .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-ss", &start_str, "-t", &duration_str, "-i"])

                .arg(input_path.as_os_str());

            if vf_filter.contains('[') {

                base_cmd.args(["-filter_complex", &vf_filter]);

            } else {

                base_cmd.args(["-vf", &vf_filter]);

            }

            base_cmd.args(["-c:v", vcodec]).args(video_quality_args(vcodec));
            base_cmd.args(["-pix_fmt", "yuv420p", "-movflags", "+faststart"]);
            base_cmd.args(audio_quality_args());

            base_cmd.arg(output_path.as_os_str());

            match run_ffmpeg(base_cmd, duration, None).await {

                Ok((true, _)) => return Ok(()),

                Ok((false, err_text)) => {
                    hw_profile::mark_codec_runtime_failed(vcodec);

                    warn!("FFmpeg render with {} failed: {}", vcodec, err_text);

                    last_err = err_text.trim().to_string();

                }

                Err(e) => {
                    hw_profile::mark_codec_runtime_failed(vcodec);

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

    /// Render clip motion: kamera virtual per frame (zoom/pan/tilt/shake + face follow),
    /// overlay ikon/stiker beranimasi, efek video, ASS (motion graphics + caption), dan SFX.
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
        opts: MotionRenderOptions<'_>,
    ) -> Result<(), CoreError> {
        let duration = end_s - start_s;
        if duration <= 0.0 {
            return Err(CoreError::Validation("Clip duration must be positive".to_string()));
        }

        let (ass_suffix, glass_ass_suffix) = match ass_path {
            Some(path) => {
                let raw_ass = tokio::fs::read_to_string(path).await.ok();
                let split_pair: Option<(String, String)> = raw_ass.as_deref().and_then(|raw| {
                    if let Some((normal_ass, glass_ass)) =
                        caption_malaka_card::split_malaka_glass_ass(raw)
                    {
                        Some((normal_ass, glass_ass))
                    } else if let Some((normal_gold_ass, glass_ass, _behind_punch_ass)) =
                        caption_quote_card::split_quote_card_layers(raw)
                    {
                        // Quote Serif Kinetic Card v3:
                        // - `normal_gold_ass` = hanya QGoldHalo/QGoldCore (render normal agar emas tetap hangat)
                        // - `glass_ass` = seluruh teks putih editorial (textured EXCLUSION blend!)
                        // - `behind_punch_ass` (`QPunch`) = dibakar terpisah di `apply_behind_layers` belakang person-matte!
                        Some((normal_gold_ass, glass_ass))
                    } else {
                        None
                    }
                });
                if let Some((normal_ass, glass_ass)) = split_pair {
                    let stem = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("sub");
                    let parent = path.parent().unwrap_or_else(|| Path::new("."));
                    let normal_path = parent.join(format!("{stem}_normal.ass"));
                    let glass_path = parent.join(format!("{stem}_glass.ass"));
                    let norm_ok = if normal_ass.trim().is_empty() {
                        true
                    } else {
                        tokio::fs::write(&normal_path, &normal_ass).await.is_ok()
                    };
                    let glass_ok = if glass_ass.trim().is_empty() {
                        true
                    } else {
                        tokio::fs::write(&glass_path, &glass_ass).await.is_ok()
                    };
                    if norm_ok && glass_ok {
                        let norm_sfx = if normal_ass.trim().is_empty() {
                            String::new()
                        } else {
                            ass_filter_suffix(&normal_path)
                        };
                        let glass_sfx = if glass_ass.trim().is_empty() {
                            String::new()
                        } else {
                            ass_filter_suffix(&glass_path)
                        };
                        (norm_sfx, glass_sfx)
                    } else {
                        (ass_filter_suffix(path), String::new())
                    }
                } else {
                    (ass_filter_suffix(path), String::new())
                }
            }
            None => (String::new(), String::new()),
        };

        let owned_plan;
        let resolved_plan = match opts.resolved {
            Some(p) => Some(p),
            None => {
                owned_plan = motion_spec.and_then(|s| motion_scene::resolve_motion_spec(s, &[]));
                owned_plan.as_ref()
            }
        };

        let wants_face_follow = matches!(crop_mode, "crop" | "face_follow" | "face" | "face_tracking" | "center" | "crop_9_16" | "frame_3x4");
        let empty_plan;
        let plan = match resolved_plan {
            Some(p) => p,
            None if (opts.face_track.is_some() && wants_face_follow)
                || !opts.effects.is_empty()
                || !opts.media.is_empty()
                || !opts.angles.is_empty() =>
            {
                empty_plan = ResolvedMotionPlan {
                    schema_version: clipforge_motion::spec::CURRENT_SCHEMA_VERSION.to_string(),
                    style_pack_id: String::new(),
                    total_duration_ms: (duration * 1000.0) as u32,
                    beats: Vec::new(),
                };
                &empty_plan
            }
            None => {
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
            }
        };

        let src_size = Self::probe_dimensions(input_path).await.ok();
        let fill = transform::BaseFill::from_crop_mode(crop_mode);
        // Blur/White/Black/Square = 16:9 (+blur/pad) di 9:16 — tanpa split facecam+game.
        let no_split = fill.disables_split();
        let split = if no_split {
            Vec::new()
        } else {
            motion_spec.map(transform::split_ranges).unwrap_or_default()
        };
        let angles_nosplit: Vec<transform::ManualAngle> = if no_split {
            opts.angles
                .iter()
                .map(|a| transform::ManualAngle {
                    split: None,
                    ..a.clone()
                })
                .collect()
        } else {
            Vec::new()
        };
        let angles: &[transform::ManualAngle] = if no_split {
            angles_nosplit.as_slice()
        } else {
            opts.angles
        };
        let align = motion_spec
            .and_then(|s| s.pointer("/clip_style/typography/align"))
            .and_then(|v| v.as_str())
            .unwrap_or("center");
        // Tanpa pan schedule (mis. Podcast Kinetik Grid 1/2): `align: "auto"` harus tetap
        // memfokuskan kamera tepat di tengah pembicara aktif (0.5), bukan menggeser permanen
        // ke 0.68/0.32. Offset statis hanya untuk align eksplisit `"left"` / `"right"`.
        let face_bias_x = if opts.face_bias_schedule.is_empty() {
            transform::face_bias_x_from_align(Some(align))
        } else {
            0.5
        };
        let graph = transform::build_motion_graph(&transform::GraphParams {
            angles,
            split: &split,
            plan,
            media: opts.media,
            effects: opts.effects,
            timeline_sfx: opts.timeline_sfx,
            fill,
            scene: opts.scene,
            face: opts.face_track,
            src_size,
            target_w,
            target_h,
            duration_s: duration,
            ass_suffix: &ass_suffix,
            glass_ass_suffix: &glass_ass_suffix,
            time_offset_s: opts.time_offset_s,
            base_out: opts.base_output.is_some(),
            clean_out: opts.clean_output.is_some(),
            split_face_frac: if no_split { None } else { opts.split_face_frac },
            split_horizontal: opts.split_horizontal,
            split_face_first: opts.split_face_first,
            face_bias_x,
            face_bias_schedule: opts.face_bias_schedule,
        });

        // Filter ditulis ke file: ekspresi kamera bisa melebihi batas panjang command line Windows
        let filter_path = output_path.with_extension("filter.txt");
        tokio::fs::write(&filter_path, &graph.filter_complex).await?;
        info!(
            "Motion render: {} beats, {} overlay images, {} sfx files, src {:?} -> {}x{}",
            plan.beats.len(),
            graph.image_inputs.len(),
            graph.audio_inputs.len(),
            src_size,
            target_w,
            target_h
        );

        let _permit = hw_profile::acquire_media_permit().await;
        let hw = hw_profile::hardware_capabilities().await;

        let start_str = format!("{:.3}", start_s);
        let duration_str = format!("{:.3}", duration);
        let loop_str = format!("{:.3}", duration + opts.time_offset_s.max(0.0) + 0.5);
        let codecs = hw_profile::active_codec_chain(try_nvenc, hw);

        let mut last_err = String::new();
        for &vcodec in codecs.iter() {
            let mut cmd = Command::new("ffmpeg");
            cmd.args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-ss", &start_str, "-t", &duration_str, "-i"])
                .arg(input_path.as_os_str());
            for img in &graph.image_inputs {
                cmd.args(["-framerate", "30", "-loop", "1", "-t", &loop_str, "-i"]).arg(img.as_os_str());
            }
            for m in &graph.media_inputs {
                cmd.args(&m.args).arg("-i").arg(m.path.as_os_str());
            }
            for sfx in &graph.audio_inputs {
                cmd.arg("-i").arg(sfx.as_os_str());
            }
            cmd.arg("-/filter_complex").arg(filter_path.as_os_str());
            cmd.args(["-map", "[vout]", "-map", if graph.has_audio_mix { "[aout]" } else { "0:a?" }]);
            cmd.args(["-c:v", vcodec]);
            if opts.draft {
                cmd.args(draft_video_quality_args(vcodec));
            } else {
                cmd.args(video_quality_args(vcodec));
            }
            cmd.args(["-pix_fmt", "yuv420p", "-r", "30", "-movflags", "+faststart"]);
            cmd.args(audio_quality_args());
            cmd.args(["-t", &duration_str]);
            if opts.progress.is_some() {
                cmd.args(["-progress", "pipe:1", "-nostats"]);
            }
            cmd.arg(output_path.as_os_str());
            if let Some(base) = opts.base_output {
                let quality: &[&str] = match vcodec {
                    "h264_nvenc" => &["-preset", "p4", "-rc", "vbr", "-cq", "27", "-b:v", "0"],
                    "h264_qsv" => &["-preset", "veryfast", "-global_quality", "26"],
                    "h264_amf" => &["-quality", "speed", "-rc", "cqp", "-qp_i", "26", "-qp_p", "27"],
                    _ => &["-preset", "veryfast", "-crf", "26"],
                };
                cmd.args(["-map", "[vbase]", "-an", "-c:v", vcodec])
                    .args(quality)
                    .args(["-pix_fmt", "yuv420p", "-r", "30", "-movflags", "+faststart", "-t", &duration_str])
                    .arg(base.as_os_str());
            }
            if let (Some(clean), true) = (opts.clean_output, graph.has_clean) {
                cmd.args(["-map", "[vclean]", "-an", "-c:v", vcodec]);
                if opts.draft {
                    cmd.args(draft_video_quality_args(vcodec));
                } else {
                    cmd.args(video_quality_args(vcodec));
                }
                cmd.args(["-pix_fmt", "yuv420p", "-r", "30", "-movflags", "+faststart", "-t", &duration_str])
                    .arg(clean.as_os_str());
            }

            match run_ffmpeg(cmd, duration, opts.progress).await {
                Ok((true, _)) => {
                    if std::env::var_os("CLIPFORGE_KEEP_FILTER").is_none() {
                        let _ = tokio::fs::remove_file(&filter_path).await;
                    }
                    return Ok(());
                }
                Ok((false, err_text)) => {
                    hw_profile::mark_codec_runtime_failed(vcodec);
                    warn!("FFmpeg motion render with {} failed: {}", vcodec, err_text);
                    last_err = err_text.trim().to_string();
                }
                Err(e) => {
                    hw_profile::mark_codec_runtime_failed(vcodec);
                    last_err = e.to_string();
                }
            }
        }

        Err(CoreError::ExternalService(format!(
            "FFmpeg motion render failed for all codecs (filter: {}): {}",
            filter_path.display(),
            last_err
        )))
    }

    /// Tumpuk layer di belakang subjek: video (+ opsional ASS judul) -> orang ber-mask di atas.
    /// Dipakai untuk judul `hook_behind` dan/atau media mode `behind` (chart melayang di belakang kepala).
    /// `matte` = (folder PNG 00000.png..., detik awal di video, fps).
    /// `clean` = render yang sama tanpa media `behind`; bila ada, piksel orang diambil dari sini
    /// supaya tekstur aset tidak ikut menempel di muka/rambut. File `video` ditimpa.
    pub async fn composite_behind(
        video: &Path,
        clean: Option<&Path>,
        behind_ass: Option<&Path>,
        matte: Option<(&Path, f64, f64)>,
        try_nvenc: bool,
    ) -> Result<(), CoreError> {
        // Pastikan video terbaca; ukuran matte diselaraskan via scale2ref (bukan hardcode).
        let _ = Self::probe_dimensions(video).await?;
        let suffix = behind_ass.map(ass_filter_suffix).unwrap_or_default();
        let bg_filter = if suffix.is_empty() {
            "null".to_string()
        } else {
            format!("null{suffix}")
        };
        let mut inputs: Vec<std::ffi::OsString> = vec!["-i".into(), video.as_os_str().into()];
        let graph = match matte {
            Some((dir, start_s, fps)) => {
                // Prefer PGM (tulisan cepat dari sidecar); fallback PNG lama.
                let (ext, frames) = {
                    let count = |e: &str| {
                        std::fs::read_dir(dir)
                            .map(|d| {
                                d.filter_map(Result::ok)
                                    .filter(|f| f.path().extension().is_some_and(|x| x == e))
                                    .count()
                            })
                            .unwrap_or(0)
                    };
                    let pgm = count("pgm");
                    if pgm > 0 {
                        ("pgm", pgm)
                    } else {
                        ("png", count("png"))
                    }
                };
                if frames == 0 {
                    return Err(CoreError::ExternalService("Mask orang kosong".into()));
                }
                let end_s = start_s + frames as f64 / fps;
                let clean = clean.filter(|c| c.exists());
                let (head, matte_idx) = match clean {
                    Some(c) => {
                        inputs.extend(["-i".into(), c.as_os_str().into()]);
                        (format!("[0:v]{bg_filter}[bgt];[1:v]"), 2)
                    }
                    None => (format!("[0:v]split[bg][fg0];[bg]{bg_filter}[bgt];[fg0]"), 1),
                };
                inputs.extend(["-framerate".into(), format!("{fps:.3}").into(), "-start_number".into(), "0".into(), "-i".into()]);
                inputs.push(dir.join(format!("%05d.{ext}")).into_os_string());
                // Mask sidecar sudah di resolusi video & tepinya dipandu frame (guided filter).
                // Hanya anti-alias tipis — blur besar membuat halo gelap di sekitar kepala.
                format!(
                    "{head}trim=start={start_s:.4}:end={end_s:.4},setpts=PTS-STARTPTS,format=rgba[fgt];\
                     [{matte_idx}:v][fgt]scale2ref=flags=bicubic[m0][fgt2];\
                     [m0]format=gray,gblur=sigma=0.85,format=gray,setpts=PTS-STARTPTS[m];\
                     [fgt2][m]alphamerge,setpts=PTS+{start_s:.4}/TB[fgm];\
                     [bgt][fgm]overlay=0:0:eof_action=pass:format=auto,format=yuv420p[vout]"
                )
            }
            None if !suffix.is_empty() => format!("[0:v]{bg_filter},format=yuv420p[vout]"),
            None => {
                return Ok(());
            }
        };
        let _permit = hw_profile::acquire_media_permit().await;
        let hw = hw_profile::hardware_capabilities().await;
        let tmp = video.with_extension("behind.tmp.mp4");
        let codecs = hw_profile::active_codec_chain(try_nvenc, hw);
        let mut last_err = String::new();
        for &vcodec in codecs.iter() {
            let mut cmd = Command::new("ffmpeg");
            cmd.args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y"])
                .args(&inputs)
                .args(["-filter_complex", &graph, "-map", "[vout]", "-map", "0:a?", "-c:v", vcodec])
                .args(video_quality_args(vcodec))
                .args(["-c:a", "copy", "-movflags", "+faststart"])
                .arg(tmp.as_os_str());
            match run_ffmpeg(cmd, 0.0, None).await {
                Ok((true, _)) => {
                    tokio::fs::rename(&tmp, video).await?;
                    return Ok(());
                }
                Ok((false, err)) => {
                    hw_profile::mark_codec_runtime_failed(vcodec);
                    warn!("Composite judul belakang subjek dengan {} gagal: {}", vcodec, err);
                    last_err = err.trim().to_string();
                }
                Err(e) => {
                    hw_profile::mark_codec_runtime_failed(vcodec);
                    last_err = e.to_string();
                }
            }
        }
        let _ = tokio::fs::remove_file(&tmp).await;
        Err(CoreError::ExternalService(format!("Composite judul belakang subjek gagal: {last_err}")))
    }

    /// Apakah file punya stream audio.
    pub async fn probe_has_audio(path: &Path) -> bool {
        Command::new("ffprobe")
            .args(["-v", "error", "-select_streams", "a", "-show_entries", "stream=index", "-of", "csv=p=0"])
            .arg(path.as_os_str())
            .output()
            .await
            .map(|o| !String::from_utf8_lossy(&o.stdout).trim().is_empty())
            .unwrap_or(false)
    }

    /// Buang bagian di luar `keep` (detik relatif file) dan sambung sisanya (jump cut).
    /// Dipakai setelah render final bila track video editor punya celah; file ditimpa.
    pub async fn cut_to_ranges(path: &Path, keep: &[(f64, f64)], try_nvenc: bool) -> Result<(), CoreError> {
        if keep.is_empty() {
            return Ok(());
        }
        let has_audio = Self::probe_has_audio(path).await;
        let _permit = hw_profile::acquire_media_permit().await;
        let hw = hw_profile::hardware_capabilities().await;
        let mut graph = String::new();
        let mut concat_in = String::new();
        for (i, (a, b)) in keep.iter().enumerate() {
            graph.push_str(&format!("[0:v]trim=start={a:.3}:end={b:.3},setpts=PTS-STARTPTS[v{i}];"));
            concat_in.push_str(&format!("[v{i}]"));
            if has_audio {
                graph.push_str(&format!("[0:a]atrim=start={a:.3}:end={b:.3},asetpts=PTS-STARTPTS[a{i}];"));
                concat_in.push_str(&format!("[a{i}]"));
            }
        }
        let n = keep.len();
        if has_audio {
            graph.push_str(&format!("{concat_in}concat=n={n}:v=1:a=1[vout][aout]"));
        } else {
            graph.push_str(&format!("{concat_in}concat=n={n}:v=1:a=0[vout]"));
        }

        let tmp = path.with_extension("cut.tmp.mp4");
        let codecs = hw_profile::active_codec_chain(try_nvenc, hw);
        let mut last_err = String::new();
        for &vcodec in codecs.iter() {
            let mut cmd = Command::new("ffmpeg");
            cmd.args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-i"])
                .arg(path.as_os_str())
                .args(["-filter_complex", &graph, "-map", "[vout]"]);
            if has_audio {
                cmd.args(["-map", "[aout]"]).args(audio_quality_args());
            }
            cmd.args(["-c:v", vcodec])
                .args(video_quality_args(vcodec))
                .args(["-pix_fmt", "yuv420p", "-r", "30", "-movflags", "+faststart"])
                .arg(tmp.as_os_str());
            match run_ffmpeg(cmd, 0.0, None).await {
                Ok((true, _)) => {
                    tokio::fs::rename(&tmp, path).await?;
                    info!("Jump cut: {} rentang dipertahankan -> {:?}", n, path);
                    return Ok(());
                }
                Ok((false, err_text)) => {
                    hw_profile::mark_codec_runtime_failed(vcodec);
                    last_err = err_text.trim().to_string();
                    warn!("FFmpeg cut with {} failed: {}", vcodec, last_err);
                }
                Err(e) => {
                    hw_profile::mark_codec_runtime_failed(vcodec);
                    last_err = e.to_string();
                }
            }
        }
        let _ = tokio::fs::remove_file(&tmp).await;
        Err(CoreError::ExternalService(format!("FFmpeg jump cut failed: {}", last_err)))
    }

    /// Sisipkan video outro di **akhir** file utama (concat), tanpa memotong isi sebelumnya.
    /// `tail` di-scale/pad ke `size`, dipotong ke `tail_dur_s` detik pertama.
    pub async fn append_tail_video(
        main: &Path,
        tail: &Path,
        tail_dur_s: f64,
        size: (u32, u32),
        try_nvenc: bool,
    ) -> Result<(), CoreError> {
        Self::concat_bookend_video(main, tail, tail_dur_s, size, try_nvenc, false).await
    }

    /// Sisipkan video hook di **depan** file utama (cold open), tanpa memotong isi.
    pub async fn prepend_head_video(
        main: &Path,
        head: &Path,
        head_dur_s: f64,
        size: (u32, u32),
        try_nvenc: bool,
    ) -> Result<(), CoreError> {
        Self::concat_bookend_video(main, head, head_dur_s, size, try_nvenc, true).await
    }

    /// `prepend=true` → head lalu main; `false` → main lalu tail.
    async fn concat_bookend_video(
        main: &Path,
        other: &Path,
        other_dur_s: f64,
        size: (u32, u32),
        try_nvenc: bool,
        prepend: bool,
    ) -> Result<(), CoreError> {
        let dur = other_dur_s.clamp(0.5, 120.0);
        let (w, h) = size;
        let main_dur = Self::probe_duration(main).await.unwrap_or(1.0).max(0.1);
        let main_a = Self::probe_has_audio(main).await;
        let other_a = Self::probe_has_audio(other).await;
        let vf = format!(
            "scale={w}:{h}:force_original_aspect_ratio=decrease:flags=lanczos,\
             pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color=black,setsar=1,fps=30,format=yuv420p"
        );
        let af = "aformat=sample_fmts=fltp:sample_rates=48000:channel_layouts=stereo";

        // Input: 0=main, 1=other, 2=silent
        let mut graph = String::new();
        graph.push_str(&format!("[0:v]{vf},setpts=PTS-STARTPTS[vm];"));
        graph.push_str(&format!(
            "[1:v]trim=0:{dur:.3},setpts=PTS-STARTPTS,{vf}[vo];"
        ));
        if main_a {
            graph.push_str(&format!("[0:a]{af},asetpts=PTS-STARTPTS[am];"));
        } else {
            graph.push_str(&format!(
                "[2:a]atrim=0:{main_dur:.3},asetpts=PTS-STARTPTS,{af}[am];"
            ));
        }
        if other_a {
            graph.push_str(&format!(
                "[1:a]atrim=0:{dur:.3},asetpts=PTS-STARTPTS,{af}[ao];"
            ));
        } else {
            graph.push_str(&format!(
                "[2:a]atrim=0:{dur:.3},asetpts=PTS-STARTPTS,{af}[ao];"
            ));
        }
        if prepend {
            graph.push_str("[vo][ao][vm][am]concat=n=2:v=1:a=1[vout][aout]");
        } else {
            graph.push_str("[vm][am][vo][ao]concat=n=2:v=1:a=1[vout][aout]");
        }

        let _permit = hw_profile::acquire_media_permit().await;
        let hw = hw_profile::hardware_capabilities().await;
        let tmp = main.with_extension(if prepend {
            "hook.tmp.mp4"
        } else {
            "outro.tmp.mp4"
        });
        let codecs = hw_profile::active_codec_chain(try_nvenc, hw);
        let mut last_err = String::new();
        for &vcodec in codecs.iter() {
            let mut cmd = Command::new("ffmpeg");
            cmd.args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y"]);
            cmd.arg("-i").arg(main.as_os_str());
            cmd.arg("-i").arg(other.as_os_str());
            cmd.args([
                "-f",
                "lavfi",
                "-t",
                &format!("{:.3}", main_dur.max(dur) + 1.0),
                "-i",
                "anullsrc=r=48000:cl=stereo",
            ]);
            cmd.args(["-filter_complex", &graph, "-map", "[vout]", "-map", "[aout]"]);
            cmd.args(["-c:v", vcodec])
                .args(video_quality_args(vcodec))
                .args(audio_quality_args())
                .args(["-pix_fmt", "yuv420p", "-r", "30", "-movflags", "+faststart"])
                .arg(tmp.as_os_str());
            match run_ffmpeg(cmd, main_dur + dur, None).await {
                Ok((true, _)) => {
                    tokio::fs::rename(&tmp, main).await?;
                    info!(
                        "{} footage {:.1}s {} isi -> {:?}",
                        if prepend { "Hook" } else { "Close" },
                        dur,
                        if prepend { "sebelum" } else { "setelah" },
                        main
                    );
                    return Ok(());
                }
                Ok((false, err_text)) => {
                    hw_profile::mark_codec_runtime_failed(vcodec);
                    last_err = err_text.trim().to_string();
                    warn!("FFmpeg bookend with {} failed: {}", vcodec, last_err);
                }
                Err(e) => {
                    hw_profile::mark_codec_runtime_failed(vcodec);
                    last_err = e.to_string();
                }
            }
        }
        let _ = tokio::fs::remove_file(&tmp).await;
        Err(CoreError::ExternalService(format!(
            "FFmpeg {} hook/close footage failed: {last_err}",
            if prepend { "prepend" } else { "append" }
        )))
    }

    /// Selipkan gambar cover (9:16 PNG/JPG) di depan video selama `cover_dur_s` detik
    /// dengan audio hening sinkron untuk fitur "Pasang di Depan Video".
    pub async fn prepend_cover_image(
        main_video: &Path,
        cover_png: &Path,
        cover_dur_s: f64,
        size: (u32, u32),
        try_nvenc: bool,
    ) -> Result<(), CoreError> {
        let dur = cover_dur_s.clamp(0.15, 2.0);
        let (w, h) = size;
        let main_has_a = Self::probe_has_audio(main_video).await;
        let tmp = main_video.with_extension("cover.tmp.mp4");

        let graph = if main_has_a {
            format!(
                "[0:v]scale={w}:{h}:flags=lanczos,setsar=1,fps=30,format=yuv420p[vc];\
                 [1:v]scale={w}:{h}:flags=lanczos,setsar=1,fps=30,format=yuv420p[vm];\
                 [2:a]atrim=0:{dur:.3},asetpts=PTS-STARTPTS,aformat=sample_fmts=fltp:sample_rates=48000:channel_layouts=stereo[ac];\
                 [1:a]aformat=sample_fmts=fltp:sample_rates=48000:channel_layouts=stereo,asetpts=PTS-STARTPTS[am];\
                 [vc][ac][vm][am]concat=n=2:v=1:a=1[vout][aout]"
            )
        } else {
            format!(
                "[0:v]scale={w}:{h}:flags=lanczos,setsar=1,fps=30,format=yuv420p[vc];\
                 [1:v]scale={w}:{h}:flags=lanczos,setsar=1,fps=30,format=yuv420p[vm];\
                 [vc][vm]concat=n=2:v=1:a=0[vout]"
            )
        };

        let mut cmd = Command::new("ffmpeg");
        cmd.args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y"])
            .args(["-loop", "1", "-t", &format!("{dur:.3}"), "-framerate", "30", "-i"])
            .arg(cover_png.as_os_str())
            .arg("-i")
            .arg(main_video.as_os_str());
        if main_has_a {
            cmd.args([
                "-f",
                "lavfi",
                "-t",
                &format!("{dur:.3}"),
                "-i",
                "anullsrc=r=48000:cl=stereo",
            ]);
        }
        cmd.args(["-filter_complex", &graph, "-map", "[vout]"]);
        if main_has_a {
            cmd.args(["-map", "[aout]"]).args(audio_quality_args());
        }
        let vcodec = if try_nvenc { "h264_nvenc" } else { "libx264" };
        cmd.args(["-c:v", vcodec])
            .args(video_quality_args(vcodec))
            .args(["-pix_fmt", "yuv420p", "-movflags", "+faststart"])
            .arg(tmp.as_os_str());

        let (ok, err) = run_ffmpeg(cmd, 0.0, None)
            .await
            .map_err(|e| CoreError::ExternalService(e.to_string()))?;
        if !ok {
            let _ = tokio::fs::remove_file(&tmp).await;
            return Err(CoreError::ExternalService(format!(
                "Prepend cover gagal: {err}"
            )));
        }
        tokio::fs::rename(&tmp, main_video).await?;
        Ok(())
    }
}

#[cfg(test)]
mod media_matrix_tests {
    use super::*;

    fn unique_test_dir(prefix: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("{prefix}_{}_{}", std::process::id(), nanos))
    }

    #[tokio::test]
    async fn matrix_720p_1080p_4k_and_portrait_landscape_av_sync() {
        let dir = unique_test_dir("clipforge_matrix");
        tokio::fs::create_dir_all(&dir).await.unwrap();
        let src = dir.join("src_720p.mp4");

        let mut gen_cmd = Command::new("ffmpeg");
        gen_cmd.args([
            "-nostdin", "-hide_banner", "-loglevel", "error", "-y",
            "-f", "lavfi", "-i", "testsrc2=size=1280x720:rate=30:duration=1.2",
            "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000:duration=1.2",
            "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p",
            "-c:a", "aac", "-shortest",
        ])
        .arg(&src);
        let (ok, err) = run_ffmpeg_tracked(gen_cmd, 1.2, None).await.unwrap();
        assert!(ok, "synthetic source generation failed: {err}");

        for (label, mode, w, h) in [
            ("720p_land", "crop", 1280u32, 720u32),
            ("1080p_port", "blur_fill", 1080u32, 1920u32),
            ("4k_land", "crop", 3840u32, 2160u32),
        ] {
            let out = dir.join(format!("out_{label}.mp4"));
            FfmpegMedia::render_clip_with_ass(&src, &out, 0.0, 0.8, mode, w, h, false, None)
                .await
                .unwrap_or_else(|e| panic!("{label} failed: {e}"));
            let dims = FfmpegMedia::probe_dimensions(&out).await.unwrap();
            assert_eq!(dims, (w, h), "{label} dimensions mismatch");
            let dur = FfmpegMedia::probe_duration(&out).await.unwrap();
            assert!((dur - 0.8).abs() <= 0.15, "{label} duration drift: {dur}");
            assert!(FfmpegMedia::probe_has_audio(&out).await, "{label} missing audio stream");
        }
        let _ = tokio::fs::remove_dir_all(&dir).await;
    }

    #[tokio::test]
    async fn matrix_hevc_input_and_vfr_60fps_motion_render_preserve_av_sync() {
        let dir = unique_test_dir("clipforge_hevc");
        tokio::fs::create_dir_all(&dir).await.unwrap();
        let src = dir.join("src_vfr_60.mp4");

        // Try HEVC input if libx265 exists, else H.264 60fps input, verify motion render 30fps CFR + A/V sync.
        let mut gen_cmd = Command::new("ffmpeg");
        gen_cmd.args([
            "-nostdin", "-hide_banner", "-loglevel", "error", "-y",
            "-f", "lavfi", "-i", "testsrc2=size=1280x720:rate=60:duration=1.2",
            "-f", "lavfi", "-i", "sine=frequency=520:sample_rate=48000:duration=1.2",
            "-c:v", "libx265", "-preset", "ultrafast", "-pix_fmt", "yuv420p",
            "-c:a", "aac", "-shortest",
        ])
        .arg(&src);
        let hevc_ok = run_ffmpeg_tracked(gen_cmd, 1.2, None)
            .await
            .map(|(s, _)| s)
            .unwrap_or(false);
        if !hevc_ok {
            let mut gen264 = Command::new("ffmpeg");
            gen264
                .args([
                    "-nostdin", "-hide_banner", "-loglevel", "error", "-y",
                    "-f", "lavfi", "-i", "testsrc2=size=1280x720:rate=60:duration=1.2",
                    "-f", "lavfi", "-i", "sine=frequency=520:sample_rate=48000:duration=1.2",
                    "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p",
                    "-c:a", "aac", "-shortest",
                ])
                .arg(&src);
            let (ok, err) = run_ffmpeg_tracked(gen264, 1.2, None).await.unwrap();
            assert!(ok, "fallback 60fps source failed: {err}");
        }

        let out = dir.join("out_motion.mp4");
        let opts = MotionRenderOptions {
            draft: true,
            effects: &[transform::TimedEffect {
                preset: "Vibrant".into(),
                intensity: 0.7,
                start_s: 0.0,
                end_s: 0.9,
            }],
            ..Default::default()
        };
        FfmpegMedia::render_clip_with_motion(
            &src,
            &out,
            0.0,
            0.9,
            "blur_fill",
            720,
            1280,
            false,
            None,
            None,
            opts,
        )
        .await
        .unwrap();
        assert_eq!(FfmpegMedia::probe_dimensions(&out).await.unwrap(), (720, 1280));
        let dur = FfmpegMedia::probe_duration(&out).await.unwrap();
        assert!((dur - 0.9).abs() <= 0.15, "motion render duration drift: {dur}");
        assert!(FfmpegMedia::probe_has_audio(&out).await);
        let _ = tokio::fs::remove_dir_all(&dir).await;
    }

    #[tokio::test]
    async fn child_job_guard_cleans_up_dropped_ffmpeg_process() {
        let mut cmd = Command::new("ffmpeg");
        cmd.args([
            "-nostdin", "-hide_banner", "-loglevel", "error",
            "-f", "lavfi", "-i", "color=c=black:s=320x240:d=30:r=30",
            "-f", "null", "-",
        ]);
        let mut child = cmd
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let job_guard = win_job::ChildJobGuard::attach(child.id());
        let active_guard = crate::hw_profile::ActiveFfmpegGuard::enter();
        assert!(active_ffmpeg_processes() >= 1);
        tokio::time::sleep(std::time::Duration::from_millis(80)).await;
        drop(job_guard);
        drop(active_guard);

        let mut exited = false;
        for _ in 0..20 {
            if let Ok(Some(_)) = child.try_wait() {
                exited = true;
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        assert!(exited, "ChildJobGuard must terminate the attached FFmpeg child process on drop");
    }
}
