use std::path::Path;
use std::time::Instant;

use clipforge_media::hw_profile::CapabilityStatus;
use clipforge_media::{
    hardware_capabilities, production_audio_quality_args, production_video_quality_args,
    run_ffmpeg_tracked,
};
use serde::Serialize;
use tokio::process::Command;

#[derive(Debug, Serialize)]
struct EncoderQualityResult {
    encoder: String,
    available: bool,
    status_note: String,
    encode_ms: u64,
    size_bytes: u64,
    ssim_all: Option<f64>,
    psnr_avg: Option<f64>,
    video_frames: Option<u64>,
    video_duration_s: Option<f64>,
    audio_duration_s: Option<f64>,
    av_duration_delta_s: Option<f64>,
    av_start_delta_s: Option<f64>,
    codec_name: Option<String>,
    pix_fmt: Option<String>,
    resolution: Option<String>,
    frame_rate: Option<String>,
}

fn parse_metric(text: &str, key: &str) -> Option<f64> {
    // FFmpeg ssim/psnr formats: "All:0.987654", "average:41.234567"
    for token in text.split_whitespace() {
        if let Some(rest) = token.strip_prefix(key) {
            let cleaned = rest.trim_matches(|c: char| !c.is_ascii_digit() && c != '.' && c != '-');
            if let Ok(v) = cleaned.parse::<f64>() {
                return Some(v);
            }
        }
    }
    None
}

async fn measure_ssim_psnr(reference: &Path, encoded: &Path) -> (Option<f64>, Option<f64>) {
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-nostdin", "-hide_banner", "-i"])
        .arg(encoded)
        .arg("-i")
        .arg(reference)
        .args([
            "-lavfi",
            "[0:v][1:v]ssim;[0:v][1:v]psnr",
            "-f",
            "null",
            "-",
        ]);
    let Ok((_ok, stderr)) = run_ffmpeg_tracked(cmd, 3.0, None).await else {
        return (None, None);
    };
    let ssim = stderr
        .lines()
        .rev()
        .find_map(|l| if l.contains("SSIM") { parse_metric(l, "All:") } else { None });
    let psnr = stderr
        .lines()
        .rev()
        .find_map(|l| if l.contains("PSNR") { parse_metric(l, "average:") } else { None });
    (ssim, psnr)
}

async fn inspect_output_metadata(path: &Path) -> serde_json::Value {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-count_frames",
            "-show_streams",
            "-show_format",
            "-of",
            "json",
        ])
        .arg(path)
        .output()
        .await
        .expect("ffprobe failed");
    assert!(out.status.success(), "ffprobe returned non-zero for {:?}", path);
    serde_json::from_slice(&out.stdout).expect("invalid ffprobe json")
}

#[tokio::test]
async fn visual_quality_validation_across_available_encoders() {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("clipforge_vq_{}_{}", std::process::id(), nanos));
    tokio::fs::create_dir_all(&dir).await.unwrap();

    // 1. Referensi lossless-like (ffv1/raw) 1080x1920 @ 30fps, durasi 3.0s = tepat 90 frame + audio 48kHz stereo.
    let ref_path = dir.join("reference_1080x1920_30fps.mkv");
    let mut ref_cmd = Command::new("ffmpeg");
    ref_cmd.args([
        "-nostdin", "-hide_banner", "-loglevel", "error", "-y",
        "-f", "lavfi", "-i", "testsrc2=size=1080x1920:rate=30:duration=3.0",
        "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000:duration=3.0",
        "-c:v", "ffv1", "-pix_fmt", "yuv420p",
        "-c:a", "pcm_s16le", "-ac", "2", "-ar", "48000", "-shortest",
    ])
    .arg(&ref_path);
    let (ref_ok, ref_err) = run_ffmpeg_tracked(ref_cmd, 3.0, None).await.unwrap();
    assert!(ref_ok, "reference generation failed: {ref_err}");

    let caps = hardware_capabilities().await;
    let candidates = [
        ("h264_nvenc", caps.nvenc_status == CapabilityStatus::Available),
        ("h264_qsv", caps.qsv_status == CapabilityStatus::Available),
        ("h264_amf", caps.amf_status == CapabilityStatus::Available),
        ("libx264", true),
    ];

    let mut results = Vec::new();
    for (codec, available) in candidates {
        if !available {
            results.push(EncoderQualityResult {
                encoder: codec.into(),
                available: false,
                status_note: "NOT AVAILABLE on this host (smoke test failed/unsupported)".into(),
                encode_ms: 0,
                size_bytes: 0,
                ssim_all: None,
                psnr_avg: None,
                video_frames: None,
                video_duration_s: None,
                audio_duration_s: None,
                av_duration_delta_s: None,
                av_start_delta_s: None,
                codec_name: None,
                pix_fmt: None,
                resolution: None,
                frame_rate: None,
            });
            continue;
        }

        let out_path = dir.join(format!("out_{codec}.mp4"));
        let started = Instant::now();
        let mut cmd = Command::new("ffmpeg");
        cmd.args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-i"])
            .arg(&ref_path)
            .args(["-r", "30", "-c:v", codec])
            .args(production_video_quality_args(codec))
            .args(["-pix_fmt", "yuv420p", "-movflags", "+faststart"])
            .args(production_audio_quality_args())
            .arg(&out_path);
        let (ok, err_text) = run_ffmpeg_tracked(cmd, 3.0, None).await.unwrap();
        let encode_ms = started.elapsed().as_millis() as u64;
        assert!(ok, "encoder {codec} failed: {err_text}");

        let size_bytes = tokio::fs::metadata(&out_path).await.unwrap().len();
        assert!(size_bytes > 0, "{codec} produced empty output");

        let (ssim, psnr) = measure_ssim_psnr(&ref_path, &out_path).await;
        let meta = inspect_output_metadata(&out_path).await;
        let streams = meta["streams"].as_array().unwrap();
        let v_stream = streams.iter().find(|s| s["codec_type"] == "video").expect("missing video stream");
        let a_stream = streams.iter().find(|s| s["codec_type"] == "audio").expect("missing audio stream");

        let video_frames = v_stream["nb_read_frames"]
            .as_str()
            .and_then(|s| s.parse::<u64>().ok())
            .or_else(|| v_stream["nb_frames"].as_str().and_then(|s| s.parse::<u64>().ok()));
        let v_dur = v_stream["duration"].as_str().and_then(|s| s.parse::<f64>().ok());
        let a_dur = a_stream["duration"].as_str().and_then(|s| s.parse::<f64>().ok());
        let v_start = v_stream["start_time"].as_str().and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0);
        let a_start = a_stream["start_time"].as_str().and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0);
        let av_dur_delta = v_dur.zip(a_dur).map(|(v, a)| (v - a).abs());
        let av_start_delta = Some((v_start - a_start).abs());

        let codec_name = v_stream["codec_name"].as_str().map(str::to_string);
        let pix_fmt = v_stream["pix_fmt"].as_str().map(str::to_string);
        let resolution = Some(format!(
            "{}x{}",
            v_stream["width"].as_u64().unwrap_or(0),
            v_stream["height"].as_u64().unwrap_or(0)
        ));
        let frame_rate = v_stream["r_frame_rate"].as_str().map(str::to_string);

        // Record & print metrics before applying threshold assertions so comparison across all codecs is visible.
        let ssim_val = ssim.unwrap_or_else(|| panic!("{codec} SSIM missing"));
        let psnr_val = psnr.unwrap_or_else(|| panic!("{codec} PSNR missing"));
        eprintln!(
            "[VQ] codec={codec} encode_ms={encode_ms} size_kb={:.1} ssim={ssim_val:.5} psnr={psnr_val:.2} frames={video_frames:?} av_dur_delta={av_dur_delta:?} av_start_delta={av_start_delta:?}",
            size_bytes as f64 / 1024.0
        );
        assert!(ssim_val >= 0.90, "{codec} SSIM too low: {ssim_val}");
        assert!(psnr_val >= 30.0, "{codec} PSNR too low: {psnr_val}");
        assert_eq!(video_frames, Some(90), "{codec} expected 90 frames for 3.0s @30fps");
        assert!(av_dur_delta.unwrap_or(99.0) <= 0.10, "{codec} A/V duration drift: {av_dur_delta:?}");
        assert!(av_start_delta.unwrap_or(99.0) <= 0.05, "{codec} A/V start offset: {av_start_delta:?}");
        assert_eq!(codec_name.as_deref(), Some("h264"));
        assert_eq!(pix_fmt.as_deref(), Some("yuv420p"));
        assert_eq!(resolution.as_deref(), Some("1080x1920"));

        results.push(EncoderQualityResult {
            encoder: codec.into(),
            available: true,
            status_note: "PASSED".into(),
            encode_ms,
            size_bytes,
            ssim_all: Some(ssim_val),
            psnr_avg: Some(psnr_val),
            video_frames,
            video_duration_s: v_dur,
            audio_duration_s: a_dur,
            av_duration_delta_s: av_dur_delta,
            av_start_delta_s: av_start_delta,
            codec_name,
            pix_fmt,
            resolution,
            frame_rate,
        });
    }

    // Cross-encoder parity check vs libx264 baseline (ensures fallback consistency).
    if let Some(x264) = results.iter().find(|r| r.encoder == "libx264" && r.available) {
        let base_ssim = x264.ssim_all.unwrap();
        let base_psnr = x264.psnr_avg.unwrap();
        for r in results.iter().filter(|r| r.available && r.encoder != "libx264") {
            let ssim_diff = (r.ssim_all.unwrap() - base_ssim).abs();
            let psnr_diff = (r.psnr_avg.unwrap() - base_psnr).abs();
            assert!(ssim_diff <= 0.02, "{} SSIM diverged from libx264: diff={ssim_diff}", r.encoder);
            assert!(psnr_diff <= 2.0, "{} PSNR diverged from libx264: diff={psnr_diff}", r.encoder);
        }
    }

    if std::env::var("CLIPFORGE_WRITE_QUALITY_REPORT").as_deref() == Ok("1") {
        let report_path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("docs")
            .join("performance")
            .join("visual_quality_report.md");
        let mut md = String::new();
        md.push_str("# Visual Quality Validation Report (Phase D)\n\n");
        md.push_str(&format!(
            "- **Device GPU:** `{}` (VRAM detected: `{} MB`, RAM: `{} MB`, CPU threads: `{}`)\n",
            caps.gpu_name.as_deref().unwrap_or("Unknown"),
            caps.vram_mb,
            caps.ram_mb,
            caps.cpu_threads
        ));
        md.push_str("- **Input Reference:** Lossless `ffv1` 1080x1920 @ 30fps (90 frames, 3.0s) + PCM 48kHz stereo\n");
        md.push_str("- **Encoder Profile:** ClipForge `production_video_quality_args` (`yuv420p`, `aac 320k 48kHz`, `+faststart`, defaults unchanged)\n\n");
        md.push_str("| Encoder | Status | Encode (ms) | Size (KB) | SSIM (All) | PSNR (Avg dB) | Frames | A/V Dur Delta (s) | Res / FPS |\n");
        md.push_str("|---|---|---:|---:|---:|---:|---:|---:|---|\n");
        for r in &results {
            if r.available {
                md.push_str(&format!(
                    "| `{}` | {} | {} | {:.1} | {:.5} | {:.2} | {} | {:.4} | {} @ {} |\n",
                    r.encoder,
                    r.status_note,
                    r.encode_ms,
                    r.size_bytes as f64 / 1024.0,
                    r.ssim_all.unwrap_or(0.0),
                    r.psnr_avg.unwrap_or(0.0),
                    r.video_frames.unwrap_or(0),
                    r.av_duration_delta_s.unwrap_or(0.0),
                    r.resolution.as_deref().unwrap_or("-"),
                    r.frame_rate.as_deref().unwrap_or("-"),
                ));
            } else {
                md.push_str(&format!(
                    "| `{}` | {} | - | - | - | - | - | - | - |\n",
                    r.encoder, r.status_note
                ));
            }
        }
        md.push_str("\n> Note: Default encoder fallback chain (`NVENC -> QSV -> AMF -> libx264`) was intentionally NOT changed.\n");
        tokio::fs::write(&report_path, md).await.unwrap();
    }

    let _ = tokio::fs::remove_dir_all(&dir).await;
}
