use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::process::Command;
use tokio::sync::{OnceCell, Semaphore, SemaphorePermit};
use tracing::{info, warn};

use crate::FfmpegCapabilities;

/// Runtime probe status for an encoder/decoder capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityStatus {
    Unknown,
    Unavailable,
    Available,
}

impl CapabilityStatus {
    pub fn is_available(self) -> bool {
        matches!(self, Self::Available)
    }
}

/// Hardware performance tier controlling background/FFmpeg concurrency and adaptive draft sizing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PerformanceProfile {
    Low,
    Balanced,
    High,
}

impl PerformanceProfile {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Balanced => "balanced",
            Self::High => "high",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "low" => Some(Self::Low),
            "balanced" => Some(Self::Balanced),
            "high" => Some(Self::High),
            _ => None,
        }
    }

    pub fn max_concurrent_ffmpeg(self) -> usize {
        match self {
            Self::Low => 1,
            Self::Balanced => 2,
            Self::High => 3,
        }
    }
}

/// Priority class separating interactive preview/export from background proxy/ingest work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaPriority {
    Interactive,
    Background,
}

/// Detected host CPU/RAM/VRAM/GPU, FFmpeg binary features, and smoke-tested HW codecs.
#[derive(Debug, Clone, Serialize)]
pub struct HardwareCapabilities {
    pub cpu_threads: usize,
    pub ram_mb: u64,
    pub vram_mb: u64,
    pub gpu_name: Option<String>,
    #[serde(skip)]
    pub ffmpeg: FfmpegCapabilities,
    pub nvenc_status: CapabilityStatus,
    pub cuvid_status: CapabilityStatus,
    pub qsv_status: CapabilityStatus,
    pub amf_status: CapabilityStatus,
    pub profile: PerformanceProfile,
}

impl HardwareCapabilities {
    /// True only if NVENC passed smoke test and has not failed mid-session.
    pub fn can_use_nvenc(&self) -> bool {
        self.nvenc_status.is_available() && !is_nvenc_runtime_failed()
    }

    /// True only if CUVID / CUDA decode is smoke-tested and has not failed mid-session.
    pub fn can_use_cuvid(&self) -> bool {
        self.cuvid_status.is_available() && !is_cuvid_runtime_failed()
    }
}

static NVENC_RUNTIME_FAILED: AtomicBool = AtomicBool::new(false);
static QSV_RUNTIME_FAILED: AtomicBool = AtomicBool::new(false);
static AMF_RUNTIME_FAILED: AtomicBool = AtomicBool::new(false);
static CUVID_RUNTIME_FAILED: AtomicBool = AtomicBool::new(false);

/// 0 = auto (detected/env), 1 = Low, 2 = Balanced, 3 = High
static RUNTIME_PROFILE_OVERRIDE: AtomicU8 = AtomicU8::new(0);
static INTERACTIVE_ACTIVE_OR_WAITING: AtomicUsize = AtomicUsize::new(0);
static INTERACTIVE_QUEUE_WAITING: AtomicUsize = AtomicUsize::new(0);
static ACTIVE_FFMPEG_PROCESSES: AtomicUsize = AtomicUsize::new(0);

static HW_CAPS: OnceCell<HardwareCapabilities> = OnceCell::const_new();
static INTERACTIVE_SEMAPHORE: OnceCell<Semaphore> = OnceCell::const_new();
static BACKGROUND_SEMAPHORE: OnceCell<Semaphore> = OnceCell::const_new();

/// Records mid-session NVENC failure so subsequent renders skip NVENC directly.
pub fn mark_nvenc_runtime_failed() {
    if !NVENC_RUNTIME_FAILED.swap(true, Ordering::Relaxed) {
        warn!("NVENC runtime failure recorded; skipping NVENC for remainder of session");
    }
}

pub fn mark_codec_runtime_failed(codec: &str) {
    match codec {
        "h264_nvenc" => mark_nvenc_runtime_failed(),
        "h264_qsv" => {
            if !QSV_RUNTIME_FAILED.swap(true, Ordering::Relaxed) {
                warn!("h264_qsv runtime failure recorded; skipping QSV for remainder of session");
            }
        }
        "h264_amf" => {
            if !AMF_RUNTIME_FAILED.swap(true, Ordering::Relaxed) {
                warn!("h264_amf runtime failure recorded; skipping AMF for remainder of session");
            }
        }
        _ => {}
    }
}

pub fn mark_cuvid_runtime_failed() {
    if !CUVID_RUNTIME_FAILED.swap(true, Ordering::Relaxed) {
        warn!("CUDA/CUVID hardware decode failed at runtime; falling back to CPU decode");
    }
}

pub fn is_nvenc_runtime_failed() -> bool {
    NVENC_RUNTIME_FAILED.load(Ordering::Relaxed)
}

pub fn is_cuvid_runtime_failed() -> bool {
    CUVID_RUNTIME_FAILED.load(Ordering::Relaxed)
}

/// Overrides the automatic hardware profile at runtime (`None` restores `auto`).
pub fn set_runtime_profile_override(profile: Option<PerformanceProfile>) {
    let code = match profile {
        None => 0,
        Some(PerformanceProfile::Low) => 1,
        Some(PerformanceProfile::Balanced) => 2,
        Some(PerformanceProfile::High) => 3,
    };
    RUNTIME_PROFILE_OVERRIDE.store(code, Ordering::Relaxed);
}

pub fn runtime_profile_override() -> Option<PerformanceProfile> {
    match RUNTIME_PROFILE_OVERRIDE.load(Ordering::Relaxed) {
        1 => Some(PerformanceProfile::Low),
        2 => Some(PerformanceProfile::Balanced),
        3 => Some(PerformanceProfile::High),
        _ => None,
    }
}

/// Returns the active performance profile honoring runtime UI override -> env -> hardware detection.
pub fn effective_profile(caps: &HardwareCapabilities) -> PerformanceProfile {
    if let Some(ov) = runtime_profile_override() {
        return ov;
    }
    caps.profile
}

/// Backward-compatible 2-choice codec selector (NVENC -> libx264).
pub fn select_codec_order(
    try_nvenc: bool,
    nvenc_capable: bool,
    runtime_failed: bool,
) -> &'static [&'static str] {
    if try_nvenc && nvenc_capable && !runtime_failed {
        &["h264_nvenc", "libx264"]
    } else {
        &["libx264"]
    }
}

/// Full capability-driven encoder fallback chain (NVENC -> QSV -> AMF -> libx264),
/// respecting per-codec smoke-test results and runtime failure flags.
pub fn select_codec_chain(
    try_hw: bool,
    nvenc_ok: bool,
    qsv_ok: bool,
    amf_ok: bool,
) -> Vec<&'static str> {
    let mut out = Vec::with_capacity(4);
    if try_hw {
        if nvenc_ok {
            out.push("h264_nvenc");
        }
        if qsv_ok {
            out.push("h264_qsv");
        }
        if amf_ok {
            out.push("h264_amf");
        }
    }
    out.push("libx264");
    out
}

pub fn active_codec_chain(try_hw: bool, caps: &HardwareCapabilities) -> Vec<&'static str> {
    let allow_hw = try_hw && clipforge_core::feature_flags().hw_encode;
    select_codec_chain(
        allow_hw,
        caps.nvenc_status.is_available() && !is_nvenc_runtime_failed(),
        caps.qsv_status.is_available() && !QSV_RUNTIME_FAILED.load(Ordering::Relaxed),
        caps.amf_status.is_available() && !AMF_RUNTIME_FAILED.load(Ordering::Relaxed),
    )
}

/// Active/waiting interactive preview or export count (used by resource monitor & wait hints).
pub fn active_interactive_jobs() -> usize {
    INTERACTIVE_ACTIVE_OR_WAITING.load(Ordering::Acquire)
}

/// Interactive jobs currently waiting for an FFmpeg concurrency permit.
pub fn interactive_queue_depth() -> usize {
    INTERACTIVE_QUEUE_WAITING.load(Ordering::Acquire)
}

/// Total FFmpeg child processes currently alive across interactive + background paths.
pub fn active_ffmpeg_processes() -> usize {
    ACTIVE_FFMPEG_PROCESSES.load(Ordering::Acquire)
}

/// RAII counter tracking live FFmpeg child processes.
pub struct ActiveFfmpegGuard;

impl ActiveFfmpegGuard {
    pub fn enter() -> Self {
        ACTIVE_FFMPEG_PROCESSES.fetch_add(1, Ordering::AcqRel);
        Self
    }
}

impl Drop for ActiveFfmpegGuard {
    fn drop(&mut self) {
        ACTIVE_FFMPEG_PROCESSES.fetch_sub(1, Ordering::Release);
    }
}

/// Effective profile for *draft preview only* respecting manual override, `adaptive_preview` flag,
/// and sustained runtime resource pressure hysteresis (never reduces final export settings).
pub fn effective_draft_profile(caps: &HardwareCapabilities) -> PerformanceProfile {
    if !clipforge_core::feature_flags().adaptive_preview {
        return PerformanceProfile::Balanced;
    }
    let base = effective_profile(caps);
    match crate::resource_monitor::current_pressure_level() {
        crate::resource_monitor::ResourcePressureLevel::High
        | crate::resource_monitor::ResourcePressureLevel::Critical => match base {
            PerformanceProfile::High => PerformanceProfile::Balanced,
            PerformanceProfile::Balanced | PerformanceProfile::Low => PerformanceProfile::Low,
        },
        _ => base,
    }
}

/// Classifies host hardware into Low / Balanced / High profile safely even when RAM or VRAM is unknown (`0`).
pub fn classify_profile_with_vram(
    cpu_threads: usize,
    ram_mb: u64,
    vram_mb: u64,
    has_hw_enc: bool,
    env_override: Option<&str>,
) -> PerformanceProfile {
    if let Some(p) = env_override.and_then(PerformanceProfile::parse) {
        return p;
    }

    if cpu_threads <= 4
        || (ram_mb > 0 && ram_mb < 8192)
        || (vram_mb > 0 && vram_mb < 2048)
    {
        PerformanceProfile::Low
    } else if cpu_threads >= 12
        && (ram_mb == 0 || ram_mb >= 16384)
        && (vram_mb == 0 || vram_mb >= 6144)
        && has_hw_enc
    {
        PerformanceProfile::High
    } else {
        PerformanceProfile::Balanced
    }
}

pub fn classify_profile(
    cpu_threads: usize,
    ram_mb: u64,
    has_hw_enc: bool,
    env_override: Option<&str>,
) -> PerformanceProfile {
    classify_profile_with_vram(cpu_threads, ram_mb, 0, has_hw_enc, env_override)
}

/// Adaptive draft preview resolution scaled by `PerformanceProfile` (final export untouched!).
pub fn draft_preview_dimensions(aspect_ratio: &str, profile: PerformanceProfile) -> (u32, u32) {
    let long_edge = match profile {
        PerformanceProfile::Low => 960,       // ~540x960
        PerformanceProfile::Balanced => 1280, // ~720x1280 (existing 2/3 baseline)
        PerformanceProfile::High => 1440,     // ~810x1440 (sharp yet lighter than 1080p)
    };
    let even = |v: u32| (v / 2) * 2;
    match aspect_ratio {
        "1:1" | "1_1" | "square" => {
            let s = even((long_edge * 3) / 4);
            (s, s)
        }
        "16:9" | "16_9" | "landscape" => {
            let w = even(long_edge);
            let h = even((long_edge * 9) / 16);
            (w, h)
        }
        _ => {
            let w = even((long_edge * 9) / 16);
            let h = even(long_edge);
            (w, h)
        }
    }
}

/// Adaptive proxy height target per PRD §7.2 (540p Low, 720p Balanced, 1080p High).
pub fn proxy_max_height(profile: PerformanceProfile) -> u32 {
    match profile {
        PerformanceProfile::Low => 540,
        PerformanceProfile::Balanced => 720,
        PerformanceProfile::High => 1080,
    }
}

/// Effective FFmpeg concurrency limit honoring `CLIPFORGE_MAX_FFMPEG_JOBS` (clamped `1..=4`).
pub fn effective_ffmpeg_concurrency(
    profile: PerformanceProfile,
    env_override: Option<&str>,
) -> usize {
    if let Some(parsed) = env_override.and_then(|s| s.trim().parse::<usize>().ok()) {
        return parsed.clamp(1, 4);
    }
    profile.max_concurrent_ffmpeg()
}

/// Cached startup probe of CPU/RAM/GPU/VRAM, FFmpeg filters/encoders, and 0.2s GPU smoke tests.
pub async fn hardware_capabilities() -> &'static HardwareCapabilities {
    HW_CAPS.get_or_init(probe_hardware_capabilities).await
}

/// Guard decrementing interactive waiter/runner counter even when cancelled/dropped.
pub struct MediaPermitGuard<'a> {
    _permit: SemaphorePermit<'a>,
    interactive: bool,
}

impl Drop for MediaPermitGuard<'_> {
    fn drop(&mut self) {
        if self.interactive {
            INTERACTIVE_ACTIVE_OR_WAITING.fetch_sub(1, Ordering::Release);
        }
    }
}

/// Acquires an interactive FFmpeg execution slot (Preview / Final Export).
pub async fn acquire_media_permit() -> MediaPermitGuard<'static> {
    acquire_prioritized_permit(MediaPriority::Interactive).await
}

/// Acquires an interactive permit and invokes `on_wait(queue_pos, reason)` if a slot is not immediately free.
pub async fn acquire_media_permit_observed<F>(on_wait: F) -> MediaPermitGuard<'static>
where
    F: Fn(usize, &str) + Send + Sync,
{
    acquire_prioritized_permit_observed(MediaPriority::Interactive, Some(&on_wait)).await
}

/// Acquires a prioritized FFmpeg execution slot. Background work (`Background`) yields cleanly
/// while interactive previews or exports are queued/running so UI editing stays responsive.
pub async fn acquire_prioritized_permit(priority: MediaPriority) -> MediaPermitGuard<'static> {
    acquire_prioritized_permit_observed(priority, None).await
}

pub async fn acquire_prioritized_permit_observed(
    priority: MediaPriority,
    on_wait: Option<&(dyn Fn(usize, &str) + Send + Sync)>,
) -> MediaPermitGuard<'static> {
    let caps = hardware_capabilities().await;
    let profile = effective_profile(caps);
    let interactive_sem = INTERACTIVE_SEMAPHORE
        .get_or_init(|| async {
            let env_val = std::env::var("CLIPFORGE_MAX_FFMPEG_JOBS").ok();
            let slots = effective_ffmpeg_concurrency(profile, env_val.as_deref());
            info!(
                profile = profile.as_str(),
                max_concurrent_ffmpeg = slots,
                gpu = caps.gpu_name.as_deref().unwrap_or("unknown"),
                vram_mb = caps.vram_mb,
                "Initialized bounded FFmpeg concurrency semaphore"
            );
            Semaphore::new(slots)
        })
        .await;

    let background_sem = BACKGROUND_SEMAPHORE
        .get_or_init(|| async { Semaphore::new(1) })
        .await;

    let started = Instant::now();
    match priority {
        MediaPriority::Interactive => {
            INTERACTIVE_ACTIVE_OR_WAITING.fetch_add(1, Ordering::AcqRel);
            let permit = match interactive_sem.try_acquire() {
                Ok(p) => p,
                Err(_) => {
                    let q_pos = INTERACTIVE_QUEUE_WAITING.fetch_add(1, Ordering::AcqRel) + 1;
                    struct WaitGuard;
                    impl Drop for WaitGuard {
                        fn drop(&mut self) {
                            INTERACTIVE_QUEUE_WAITING.fetch_sub(1, Ordering::Release);
                        }
                    }
                    let _wg = WaitGuard;
                    if let Some(cb) = on_wait {
                        cb(q_pos, "Menunggu slot encoder FFmpeg tersedia");
                    }
                    interactive_sem.acquire().await.expect("media semaphore closed")
                }
            };
            let waited_ms = started.elapsed().as_millis() as u64;
            if waited_ms > 5 {
                tracing::info!(
                    target: "clipforge::perf",
                    operation = "media_permit_wait",
                    priority = "interactive",
                    waited_ms,
                    "[PERF]"
                );
            }
            MediaPermitGuard {
                _permit: permit,
                interactive: true,
            }
        }
        MediaPriority::Background => {
            // Yield when interactive previews/exports are active or system pressure is Critical (§19.4/RES-002).
            let mut notified_wait = false;
            loop {
                let pressure = crate::resource_monitor::current_pressure_level();
                let critical = pressure == crate::resource_monitor::ResourcePressureLevel::Critical;
                let interactive_busy = INTERACTIVE_ACTIVE_OR_WAITING.load(Ordering::Acquire) > 0;
                let elapsed = started.elapsed();
                if (!critical && !interactive_busy)
                    || (critical && elapsed >= Duration::from_secs(120))
                    || (!critical && elapsed >= Duration::from_secs(30))
                {
                    break;
                }
                if !notified_wait {
                    notified_wait = true;
                    if let Some(cb) = on_wait {
                        let reason = if critical {
                            "Menunggu tekanan resource sistem turun dari Critical"
                        } else {
                            "Menunggu preview/export interaktif selesai"
                        };
                        cb(1, reason);
                    }
                }
                tokio::time::sleep(Duration::from_millis(120)).await;
            }
            let permit = background_sem.acquire().await.expect("background semaphore closed");
            let waited_ms = started.elapsed().as_millis() as u64;
            if waited_ms > 10 {
                tracing::info!(
                    target: "clipforge::perf",
                    operation = "media_permit_wait",
                    priority = "background",
                    waited_ms,
                    "[PERF]"
                );
            }
            MediaPermitGuard {
                _permit: permit,
                interactive: false,
            }
        }
    }
}

async fn probe_hardware_capabilities() -> HardwareCapabilities {
    let started = Instant::now();
    let cpu_threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);

    let (ram_mb, gpu_info, version_out, filters_out, encoders_out, decoders_out) = tokio::join!(
        probe_system_ram_mb(),
        probe_system_gpu(),
        run_probe_cmd("ffmpeg", &["-nostdin", "-hide_banner", "-version"]),
        run_probe_cmd("ffmpeg", &["-nostdin", "-hide_banner", "-filters"]),
        run_probe_cmd("ffmpeg", &["-nostdin", "-hide_banner", "-encoders"]),
        run_probe_cmd("ffmpeg", &["-nostdin", "-hide_banner", "-decoders"]),
    );
    let (gpu_name, vram_mb) = gpu_info;

    let available = version_out.is_some();
    let version = version_out.and_then(|s| s.lines().next().map(|l| l.to_string()));

    let has_libass = filters_out.as_deref().is_some_and(|s| {
        s.lines().any(|l| {
            let mut parts = l.split_whitespace();
            let _flags = parts.next();
            matches!(parts.next(), Some("ass") | Some("subtitles"))
        })
    });

    let enc_text = encoders_out.unwrap_or_default();
    let dec_text = decoders_out.unwrap_or_default();

    let listed_nvenc = available && enc_text.contains("h264_nvenc");
    let listed_qsv = available && enc_text.contains("h264_qsv");
    let listed_amf = available && enc_text.contains("h264_amf");
    let listed_cuvid = available && dec_text.contains("h264_cuvid");

    let (nvenc_status, qsv_status, amf_status, cuvid_ok) = tokio::join!(
        smoke_test_listed_encoder("h264_nvenc", listed_nvenc),
        smoke_test_listed_encoder("h264_qsv", listed_qsv),
        smoke_test_listed_encoder("h264_amf", listed_amf),
        smoke_test_cuda_decode(listed_cuvid && listed_nvenc),
    );

    let cuvid_status = if !available {
        CapabilityStatus::Unknown
    } else if cuvid_ok {
        CapabilityStatus::Available
    } else {
        CapabilityStatus::Unavailable
    };

    let has_hw_enc =
        nvenc_status.is_available() || qsv_status.is_available() || amf_status.is_available();
    let env_profile = std::env::var("CLIPFORGE_HW_PROFILE").ok();
    let profile = classify_profile_with_vram(
        cpu_threads,
        ram_mb,
        vram_mb,
        has_hw_enc,
        env_profile.as_deref(),
    );

    let ffmpeg = FfmpegCapabilities {
        available,
        has_libass,
        has_nvenc: nvenc_status.is_available(),
        version,
    };

    tracing::info!(
        target: "clipforge::perf",
        operation = "hardware_probe",
        elapsed_ms = started.elapsed().as_millis() as u64,
        cpu_threads,
        ram_mb,
        vram_mb,
        gpu = gpu_name.as_deref().unwrap_or("unknown"),
        profile = profile.as_str(),
        has_libass,
        has_nvenc = ffmpeg.has_nvenc,
        nvenc = ?nvenc_status,
        cuvid = ?cuvid_status,
        qsv = ?qsv_status,
        amf = ?amf_status,
        "[PERF]"
    );

    HardwareCapabilities {
        cpu_threads,
        ram_mb,
        vram_mb,
        gpu_name,
        ffmpeg,
        nvenc_status,
        cuvid_status,
        qsv_status,
        amf_status,
        profile,
    }
}

async fn run_probe_cmd(program: &str, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new(program);
    cmd.args(args).kill_on_drop(true);
    let out = tokio::time::timeout(Duration::from_secs(4), cmd.output())
        .await
        .ok()?
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

async fn smoke_test_listed_encoder(codec: &str, listed: bool) -> CapabilityStatus {
    if !listed {
        return CapabilityStatus::Unavailable;
    }
    let mut cmd = Command::new("ffmpeg");
    cmd.args([
        "-nostdin",
        "-hide_banner",
        "-loglevel",
        "error",
        "-f",
        "lavfi",
        "-i",
        "color=c=black:s=256x256:d=0.2:r=25",
        "-frames:v",
        "5",
        "-c:v",
        codec,
        "-f",
        "null",
        "-",
    ])
    .kill_on_drop(true);

    match tokio::time::timeout(Duration::from_secs(5), cmd.output()).await {
        Ok(Ok(out)) if out.status.success() => CapabilityStatus::Available,
        Ok(Ok(_)) | Ok(Err(_)) | Err(_) => CapabilityStatus::Unavailable,
    }
}

async fn smoke_test_cuda_decode(listed: bool) -> bool {
    if !listed {
        return false;
    }
    // Verify `-hwaccel cuda` initializes cleanly in this environment without crashing.
    let mut cmd = Command::new("ffmpeg");
    cmd.args([
        "-nostdin",
        "-hide_banner",
        "-loglevel",
        "error",
        "-hwaccel",
        "cuda",
        "-f",
        "lavfi",
        "-i",
        "color=c=black:s=256x256:d=0.1:r=25",
        "-frames:v",
        "2",
        "-f",
        "null",
        "-",
    ])
    .kill_on_drop(true);
    matches!(
        tokio::time::timeout(Duration::from_secs(4), cmd.output()).await,
        Ok(Ok(out)) if out.status.success()
    )
}

async fn probe_system_gpu() -> (Option<String>, u64) {
    if let Ok(raw) = std::env::var("CLIPFORGE_VRAM_MB") {
        if let Ok(mb) = raw.trim().parse::<u64>() {
            return (std::env::var("CLIPFORGE_GPU_NAME").ok(), mb);
        }
    }

    // Try nvidia-smi first only for exact VRAM (>4 GB GPUs avoid WMI 32-bit cap), non-fatal if absent.
    let mut nv_name: Option<String> = None;
    let mut nv_vram_mb: u64 = 0;
    if let Some(out) = run_probe_cmd(
        "nvidia-smi",
        &["--query-gpu=name,memory.total", "--format=csv,noheader,nounits"],
    )
    .await
    {
        if let Some(first) = out.lines().next() {
            let mut parts = first.split(',').map(str::trim);
            nv_name = parts.next().filter(|s| !s.is_empty()).map(str::to_string);
            nv_vram_mb = parts.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
        }
    }

    #[cfg(target_os = "windows")]
    {
        let mut cmd = Command::new("powershell");
        cmd.args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Get-CimInstance Win32_VideoController | Select-Object Name,AdapterRAM | ConvertTo-Json -Compress",
        ])
        .kill_on_drop(true);
        if let Ok(Ok(out)) = tokio::time::timeout(Duration::from_secs(3), cmd.output()).await {
            if out.status.success() {
                if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&out.stdout) {
                    let list = if let Some(arr) = val.as_array() {
                        arr.clone()
                    } else {
                        vec![val]
                    };
                    let mut best_name: Option<String> = None;
                    let mut best_vram: u64 = 0;
                    for item in list {
                        let name = item.get("Name").and_then(|n| n.as_str()).map(str::to_string);
                        let bytes = item.get("AdapterRAM").and_then(|r| r.as_u64()).unwrap_or(0);
                        let mb = bytes / (1024 * 1024);
                        if mb >= best_vram {
                            best_vram = mb;
                            if name.is_some() {
                                best_name = name;
                            }
                        }
                    }
                    let final_name = nv_name.or(best_name);
                    let final_vram = nv_vram_mb.max(best_vram);
                    return (final_name, final_vram);
                }
            }
        }
    }

    (nv_name, nv_vram_mb)
}

async fn probe_system_ram_mb() -> u64 {
    if let Some(mb) = std::env::var("CLIPFORGE_RAM_MB")
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
    {
        return mb;
    }

    #[cfg(target_os = "windows")]
    {
        let mut cmd = Command::new("powershell");
        cmd.args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "(Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory",
        ])
        .kill_on_drop(true);
        if let Ok(Ok(out)) = tokio::time::timeout(Duration::from_secs(3), cmd.output()).await {
            if out.status.success() {
                if let Ok(bytes) = String::from_utf8_lossy(&out.stdout).trim().parse::<u64>() {
                    return bytes / (1024 * 1024);
                }
            }
        }
        0
    }

    #[cfg(target_os = "linux")]
    {
        if let Ok(meminfo) = tokio::fs::read_to_string("/proc/meminfo").await {
            for line in meminfo.lines() {
                if let Some(rest) = line.strip_prefix("MemTotal:") {
                    if let Some(kb) = rest
                        .split_whitespace()
                        .next()
                        .and_then(|s| s.parse::<u64>().ok())
                    {
                        return kb / 1024;
                    }
                }
            }
        }
        0
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_classification_handles_tiers_vram_and_unknown_values() {
        // Low CPU or Low RAM or Low VRAM (< 2 GB) -> Low
        assert_eq!(classify_profile_with_vram(4, 16384, 4096, true, None), PerformanceProfile::Low);
        assert_eq!(classify_profile_with_vram(8, 4096, 4096, true, None), PerformanceProfile::Low);
        assert_eq!(classify_profile_with_vram(8, 16384, 1024, true, None), PerformanceProfile::Low);
        // GTX 1650 Ti 4 GB + 16 GB RAM -> Balanced
        assert_eq!(classify_profile_with_vram(8, 16384, 4096, true, None), PerformanceProfile::Balanced);
        // RTX 3060 12 GB + 12+ threads + 16+ GB RAM -> High
        assert_eq!(classify_profile_with_vram(12, 16384, 12288, true, None), PerformanceProfile::High);
        // Unknown RAM/VRAM (0) with 16 threads + HW -> High, without HW -> Balanced
        assert_eq!(classify_profile_with_vram(16, 0, 0, true, None), PerformanceProfile::High);
        assert_eq!(classify_profile_with_vram(16, 0, 0, false, None), PerformanceProfile::Balanced);
        // Overrides
        assert_eq!(classify_profile_with_vram(16, 32768, 12288, true, Some("low")), PerformanceProfile::Low);
        assert_eq!(classify_profile_with_vram(2, 2048, 0, false, Some("HIGH")), PerformanceProfile::High);
    }

    #[test]
    fn adaptive_draft_dimensions_are_even_and_scale_by_profile() {
        assert_eq!(draft_preview_dimensions("9:16", PerformanceProfile::Low), (540, 960));
        assert_eq!(draft_preview_dimensions("9:16", PerformanceProfile::Balanced), (720, 1280));
        assert_eq!(draft_preview_dimensions("9:16", PerformanceProfile::High), (810, 1440));
        assert_eq!(draft_preview_dimensions("16:9", PerformanceProfile::Low), (960, 540));
        assert_eq!(draft_preview_dimensions("1:1", PerformanceProfile::Balanced), (960, 960));
        assert_eq!(proxy_max_height(PerformanceProfile::Low), 540);
        assert_eq!(proxy_max_height(PerformanceProfile::Balanced), 720);
        assert_eq!(proxy_max_height(PerformanceProfile::High), 1080);
    }

    #[test]
    fn codec_chain_includes_tested_hw_encoders_and_always_ends_with_x264() {
        assert_eq!(
            select_codec_chain(true, true, true, true),
            vec!["h264_nvenc", "h264_qsv", "h264_amf", "libx264"]
        );
        assert_eq!(
            select_codec_chain(true, false, true, false),
            vec!["h264_qsv", "libx264"]
        );
        assert_eq!(
            select_codec_chain(true, false, false, true),
            vec!["h264_amf", "libx264"]
        );
        assert_eq!(select_codec_chain(false, true, true, true), vec!["libx264"]);
    }

    #[test]
    fn concurrency_slots_respect_profile_and_clamped_override() {
        assert_eq!(effective_ffmpeg_concurrency(PerformanceProfile::Low, None), 1);
        assert_eq!(
            effective_ffmpeg_concurrency(PerformanceProfile::Balanced, None),
            2
        );
        assert_eq!(effective_ffmpeg_concurrency(PerformanceProfile::High, None), 3);
        assert_eq!(
            effective_ffmpeg_concurrency(PerformanceProfile::High, Some("0")),
            1
        );
        assert_eq!(
            effective_ffmpeg_concurrency(PerformanceProfile::Low, Some("99")),
            4
        );
    }

    #[test]
    fn runtime_profile_override_switches_effective_profile() {
        let caps = HardwareCapabilities {
            cpu_threads: 8,
            ram_mb: 16384,
            vram_mb: 4096,
            gpu_name: Some("GTX 1650 Ti".into()),
            ffmpeg: FfmpegCapabilities {
                available: true,
                has_libass: true,
                has_nvenc: true,
                version: None,
            },
            nvenc_status: CapabilityStatus::Available,
            cuvid_status: CapabilityStatus::Available,
            qsv_status: CapabilityStatus::Unavailable,
            amf_status: CapabilityStatus::Unavailable,
            profile: PerformanceProfile::Balanced,
        };
        set_runtime_profile_override(Some(PerformanceProfile::Low));
        assert_eq!(effective_profile(&caps), PerformanceProfile::Low);
        set_runtime_profile_override(Some(PerformanceProfile::High));
        assert_eq!(effective_profile(&caps), PerformanceProfile::High);
        set_runtime_profile_override(None);
        assert_eq!(effective_profile(&caps), PerformanceProfile::Balanced);
    }
}
