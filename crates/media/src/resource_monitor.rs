use std::path::Path;
use std::sync::{Mutex, OnceLock};

use serde::Serialize;

/// Resource pressure classification with hysteresis (PRD §19.4–§19.5 / RES-001).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourcePressureLevel {
    Normal,
    Elevated,
    High,
    Critical,
}

impl ResourcePressureLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Elevated => "elevated",
            Self::High => "high",
            Self::Critical => "critical",
        }
    }

    fn step_toward(self, target: Self) -> Self {
        use ResourcePressureLevel::*;
        match (self, target) {
            // Escalate directly or step smoothly up, recover strictly one level at a time (§19.5)
            (a, b) if b > a => b,
            (Critical, b) if b < Critical => High,
            (High, b) if b < High => Elevated,
            (Elevated, Normal) => Normal,
            (a, _) => a,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ResourceSnapshot {
    pub ram_total_mb: u64,
    pub ram_available_mb: u64,
    pub ram_used_pct: u8,
    pub cpu_used_pct: u8,
    pub gpu_used_pct: Option<u8>,
    pub vram_used_mb: u64,
    pub vram_total_mb: u64,
    pub disk_free_mb: u64,
    pub active_interactive_jobs: usize,
    pub active_ffmpeg_processes: usize,
    pub queue_depth: usize,
    pub pressure: ResourcePressureLevel,
    pub sampled_at_ms: i64,
}

impl Default for ResourceSnapshot {
    fn default() -> Self {
        Self {
            ram_total_mb: 0,
            ram_available_mb: 0,
            ram_used_pct: 0,
            cpu_used_pct: 0,
            gpu_used_pct: None,
            vram_used_mb: 0,
            vram_total_mb: 0,
            disk_free_mb: 0,
            active_interactive_jobs: 0,
            active_ffmpeg_processes: 0,
            queue_depth: 0,
            pressure: ResourcePressureLevel::Normal,
            sampled_at_ms: 0,
        }
    }
}

/// Pure hysteresis filter requiring sustained consecutive samples before changing pressure state (§19.5).
#[derive(Debug, Clone)]
pub struct HysteresisController {
    current: ResourcePressureLevel,
    pending_target: Option<ResourcePressureLevel>,
    consecutive_count: usize,
    enter_samples: usize,
    recovery_samples: usize,
}

impl Default for HysteresisController {
    fn default() -> Self {
        Self::new(2, 3)
    }
}

impl HysteresisController {
    pub fn new(enter_samples: usize, recovery_samples: usize) -> Self {
        Self {
            current: ResourcePressureLevel::Normal,
            pending_target: None,
            consecutive_count: 0,
            enter_samples: enter_samples.max(1),
            recovery_samples: recovery_samples.max(1),
        }
    }

    pub fn current(&self) -> ResourcePressureLevel {
        self.current
    }

    pub fn observe(&mut self, raw: ResourcePressureLevel) -> ResourcePressureLevel {
        if raw == self.current {
            self.pending_target = None;
            self.consecutive_count = 0;
            return self.current;
        }
        if self.pending_target == Some(raw) {
            self.consecutive_count += 1;
        } else {
            self.pending_target = Some(raw);
            self.consecutive_count = 1;
        }

        let needed = if raw > self.current {
            self.enter_samples
        } else {
            self.recovery_samples
        };
        if self.consecutive_count >= needed {
            let next = self.current.step_toward(raw);
            if next != self.current {
                tracing::info!(
                    prev = self.current.as_str(),
                    next = next.as_str(),
                    raw = raw.as_str(),
                    "Resource pressure state transitioned"
                );
                self.current = next;
            }
            self.pending_target = None;
            self.consecutive_count = 0;
        }
        self.current
    }
}

/// Classifies raw memory/disk availability into a pressure tier without false alarms on unknown (`0`).
pub fn evaluate_raw_pressure(ram_total_mb: u64, ram_avail_mb: u64, disk_free_mb: u64) -> ResourcePressureLevel {
    evaluate_raw_pressure_with_metrics(ram_total_mb, ram_avail_mb, disk_free_mb, 0, 0, 0)
}

/// Evaluates pressure across RAM, Disk, CPU%, and VRAM usage without false alarms on unknown (`0`).
pub fn evaluate_raw_pressure_with_metrics(
    ram_total_mb: u64,
    ram_avail_mb: u64,
    disk_free_mb: u64,
    cpu_used_pct: u8,
    vram_used_mb: u64,
    vram_total_mb: u64,
) -> ResourcePressureLevel {
    if disk_free_mb > 0 && disk_free_mb < 1024 {
        return ResourcePressureLevel::Critical;
    }
    let vram_pct = if vram_total_mb > 0 {
        (vram_used_mb.saturating_mul(100) / vram_total_mb).min(100)
    } else {
        0
    };
    if vram_total_mb > 0 && (vram_pct >= 95 || vram_total_mb.saturating_sub(vram_used_mb) < 256) {
        return ResourcePressureLevel::Critical;
    }
    if ram_total_mb > 0 {
        let used_pct = 100u64.saturating_sub(ram_avail_mb.saturating_mul(100) / ram_total_mb);
        if (ram_avail_mb > 0 && ram_avail_mb < 1024) || used_pct >= 94 {
            return ResourcePressureLevel::Critical;
        }
        if (ram_avail_mb > 0 && ram_avail_mb < 2048)
            || used_pct >= 88
            || cpu_used_pct >= 92
            || (vram_total_mb > 0 && vram_pct >= 88)
        {
            return ResourcePressureLevel::High;
        }
        if used_pct >= 80
            || (disk_free_mb > 0 && disk_free_mb < 4096)
            || cpu_used_pct >= 80
            || (vram_total_mb > 0 && vram_pct >= 78)
        {
            return ResourcePressureLevel::Elevated;
        }
    } else if (disk_free_mb > 0 && disk_free_mb < 4096)
        || cpu_used_pct >= 80
        || (vram_total_mb > 0 && vram_pct >= 78)
    {
        return if cpu_used_pct >= 92 || (vram_total_mb > 0 && vram_pct >= 88) {
            ResourcePressureLevel::High
        } else {
            ResourcePressureLevel::Elevated
        };
    }
    ResourcePressureLevel::Normal
}

#[derive(Debug, Clone, Copy, Default)]
struct CpuTotals {
    idle: u64,
    total: u64,
}

#[derive(Debug, Clone, Copy, Default)]
struct GpuRuntimeSample {
    gpu_used_pct: Option<u8>,
    vram_used_mb: u64,
    vram_total_mb: u64,
    disabled: bool,
}

struct MonitorState {
    hysteresis: HysteresisController,
    latest: ResourceSnapshot,
    prev_cpu: Option<CpuTotals>,
    gpu_sample: GpuRuntimeSample,
}

static STATE: OnceLock<Mutex<MonitorState>> = OnceLock::new();

fn state_lock() -> &'static Mutex<MonitorState> {
    STATE.get_or_init(|| {
        Mutex::new(MonitorState {
            hysteresis: HysteresisController::default(),
            latest: ResourceSnapshot::default(),
            prev_cpu: None,
            gpu_sample: GpuRuntimeSample::default(),
        })
    })
}

fn compute_cpu_pct(prev: Option<CpuTotals>, cur: CpuTotals) -> u8 {
    let Some(p) = prev else {
        return 0;
    };
    let d_total = cur.total.saturating_sub(p.total);
    let d_idle = cur.idle.saturating_sub(p.idle);
    if d_total == 0 {
        return 0;
    }
    let busy = d_total.saturating_sub(d_idle);
    ((busy.saturating_mul(100)) / d_total).min(100) as u8
}

/// Samples NVIDIA GPU utilization & VRAM usage asynchronously without blocking `/health`.
pub async fn sample_gpu_runtime_async() {
    if !clipforge_core::feature_flags().resource_monitor {
        return;
    }
    if state_lock().lock().unwrap().gpu_sample.disabled {
        return;
    }
    let mut cmd = tokio::process::Command::new("nvidia-smi");
    cmd.args([
        "--query-gpu=utilization.gpu,memory.used,memory.total",
        "--format=csv,noheader,nounits",
    ])
    .kill_on_drop(true);
    match tokio::time::timeout(std::time::Duration::from_secs(2), cmd.output()).await {
        Ok(Ok(out)) if out.status.success() => {
            let txt = String::from_utf8_lossy(&out.stdout);
            if let Some(first) = txt.lines().next() {
                let mut parts = first.split(',').map(str::trim);
                let gpu_pct = parts.next().and_then(|s| s.parse::<u64>().ok()).map(|v| v.min(100) as u8);
                let used = parts.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
                let total = parts.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
                let mut guard = state_lock().lock().unwrap();
                guard.gpu_sample = GpuRuntimeSample {
                    gpu_used_pct: gpu_pct,
                    vram_used_mb: used,
                    vram_total_mb: total,
                    disabled: false,
                };
            }
        }
        Ok(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => {
            state_lock().lock().unwrap().gpu_sample.disabled = true;
        }
        _ => {}
    }
}

/// Pre-flight disk space check before starting heavy exports/renders/pack operations (`ENOSPC` prevention).
pub fn ensure_sufficient_disk_space(work_dir: &Path, min_free_mb: u64) -> Result<(), String> {
    let free = sample_disk_free_mb(work_dir);
    if free > 0 && free < min_free_mb {
        return Err(format!(
            "Ruang disk hampir penuh ({free} MB tersedia, minimal dibutuhkan {min_free_mb} MB untuk menulis output dengan aman)."
        ));
    }
    Ok(())
}

/// Takes a lightweight (<0.1ms on Windows) memory/CPU/disk/FFmpeg sample, updates hysteresis, and stores snapshot.
pub fn sample_resource_pressure(work_dir: &Path, active_interactive_jobs: usize) -> ResourceSnapshot {
    if !clipforge_core::feature_flags().resource_monitor {
        return ResourceSnapshot::default();
    }
    let (ram_total_mb, ram_available_mb) = sample_system_memory_mb();
    let disk_free_mb = sample_disk_free_mb(work_dir);
    let cpu_totals = sample_cpu_totals();
    let active_ffmpeg = crate::hw_profile::active_ffmpeg_processes();
    let queue_depth = crate::hw_profile::interactive_queue_depth();
    let ram_used_pct = if ram_total_mb > 0 {
        100u64.saturating_sub(ram_available_mb.saturating_mul(100) / ram_total_mb) as u8
    } else {
        0
    };
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);

    let mut guard = state_lock().lock().unwrap();
    let cpu_used_pct = match cpu_totals {
        Some(cur) => {
            let pct = compute_cpu_pct(guard.prev_cpu, cur);
            guard.prev_cpu = Some(cur);
            pct
        }
        None => 0,
    };
    let gpu = guard.gpu_sample;
    let raw = evaluate_raw_pressure_with_metrics(
        ram_total_mb,
        ram_available_mb,
        disk_free_mb,
        cpu_used_pct,
        gpu.vram_used_mb,
        gpu.vram_total_mb,
    );
    let pressure = guard.hysteresis.observe(raw);
    let snap = ResourceSnapshot {
        ram_total_mb,
        ram_available_mb,
        ram_used_pct,
        cpu_used_pct,
        gpu_used_pct: gpu.gpu_used_pct,
        vram_used_mb: gpu.vram_used_mb,
        vram_total_mb: gpu.vram_total_mb,
        disk_free_mb,
        active_interactive_jobs,
        active_ffmpeg_processes: active_ffmpeg,
        queue_depth,
        pressure,
        sampled_at_ms: now_ms,
    };
    guard.latest = snap.clone();
    snap
}

pub fn latest_resource_snapshot() -> ResourceSnapshot {
    state_lock().lock().unwrap().latest.clone()
}

pub fn current_pressure_level() -> ResourcePressureLevel {
    state_lock().lock().unwrap().latest.pressure
}

#[cfg(target_os = "windows")]
fn sample_cpu_totals() -> Option<CpuTotals> {
    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    #[allow(non_snake_case)]
    struct FILETIME {
        dwLowDateTime: u32,
        dwHighDateTime: u32,
    }
    impl FILETIME {
        fn to_u64(self) -> u64 {
            ((self.dwHighDateTime as u64) << 32) | (self.dwLowDateTime as u64)
        }
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetSystemTimes(
            lpIdleTime: *mut FILETIME,
            lpKernelTime: *mut FILETIME,
            lpUserTime: *mut FILETIME,
        ) -> i32;
    }
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    let ok = unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) };
    if ok == 0 {
        return None;
    }
    // kernel includes idle time on Windows
    let idle_u = idle.to_u64();
    let total_u = kernel.to_u64().saturating_add(user.to_u64());
    Some(CpuTotals {
        idle: idle_u,
        total: total_u,
    })
}

#[cfg(target_os = "linux")]
fn sample_cpu_totals() -> Option<CpuTotals> {
    let txt = std::fs::read_to_string("/proc/stat").ok()?;
    let line = txt.lines().find(|l| l.starts_with("cpu "))?;
    let nums: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .filter_map(|s| s.parse::<u64>().ok())
        .collect();
    if nums.len() < 4 {
        return None;
    }
    let idle = nums[3].saturating_add(*nums.get(4).unwrap_or(&0));
    let total: u64 = nums.iter().sum();
    Some(CpuTotals { idle, total })
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
fn sample_cpu_totals() -> Option<CpuTotals> {
    None
}

#[cfg(target_os = "windows")]
fn sample_system_memory_mb() -> (u64, u64) {
    #[repr(C)]
    #[allow(non_snake_case)]
    struct MEMORYSTATUSEX {
        dwLength: u32,
        dwMemoryLoad: u32,
        ullTotalPhys: u64,
        ullAvailPhys: u64,
        ullTotalPageFile: u64,
        ullAvailPageFile: u64,
        ullTotalVirtual: u64,
        ullAvailVirtual: u64,
        ullAvailExtendedVirtual: u64,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalMemoryStatusEx(lpBuffer: *mut MEMORYSTATUSEX) -> i32;
    }
    let mut mem = std::mem::MaybeUninit::<MEMORYSTATUSEX>::zeroed();
    unsafe {
        let ptr = mem.as_mut_ptr();
        (*ptr).dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(ptr) != 0 {
            let m = mem.assume_init();
            return (
                m.ullTotalPhys / (1024 * 1024),
                m.ullAvailPhys / (1024 * 1024),
            );
        }
    }
    (0, 0)
}

#[cfg(target_os = "windows")]
fn sample_disk_free_mb(path: &Path) -> u64 {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDiskFreeSpaceExW(
            lpDirectoryName: *const u16,
            lpFreeBytesAvailableToCaller: *mut u64,
            lpTotalNumberOfBytes: *mut u64,
            lpTotalNumberOfFreeBytes: *mut u64,
        ) -> i32;
    }
    let target = if path.exists() {
        path
    } else {
        Path::new(".")
    };
    let wide: Vec<u16> = target
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut avail: u64 = 0;
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut avail,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if ok != 0 {
        avail / (1024 * 1024)
    } else {
        0
    }
}

#[cfg(target_os = "linux")]
fn sample_system_memory_mb() -> (u64, u64) {
    let Ok(txt) = std::fs::read_to_string("/proc/meminfo") else {
        return (0, 0);
    };
    let mut total = 0u64;
    let mut avail = 0u64;
    for line in txt.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            total = rest.split_whitespace().next().and_then(|s| s.parse().ok()).unwrap_or(0) / 1024;
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            avail = rest.split_whitespace().next().and_then(|s| s.parse().ok()).unwrap_or(0) / 1024;
        }
    }
    (total, avail)
}

#[cfg(not(target_os = "windows"))]
fn sample_disk_free_mb(_path: &Path) -> u64 {
    0
}

#[cfg(all(not(target_os = "windows"), not(target_os = "linux")))]
fn sample_system_memory_mb() -> (u64, u64) {
    (0, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hysteresis_prevents_oscillation_and_recovers_one_step_at_a_time() {
        let mut h = HysteresisController::new(2, 3);
        assert_eq!(h.current(), ResourcePressureLevel::Normal);

        // Single High spike ignored
        assert_eq!(h.observe(ResourcePressureLevel::High), ResourcePressureLevel::Normal);
        // Second consecutive High triggers escalation
        assert_eq!(h.observe(ResourcePressureLevel::High), ResourcePressureLevel::High);

        // Step up to Critical on 2 samples
        assert_eq!(h.observe(ResourcePressureLevel::Critical), ResourcePressureLevel::High);
        assert_eq!(h.observe(ResourcePressureLevel::Critical), ResourcePressureLevel::Critical);

        // Recovery toward Normal requires 3 samples and steps down one level at a time
        assert_eq!(h.observe(ResourcePressureLevel::Normal), ResourcePressureLevel::Critical);
        assert_eq!(h.observe(ResourcePressureLevel::Normal), ResourcePressureLevel::Critical);
        assert_eq!(h.observe(ResourcePressureLevel::Normal), ResourcePressureLevel::High);

        // Still Normal signals -> step down High -> Elevated after 3 samples
        h.observe(ResourcePressureLevel::Normal);
        h.observe(ResourcePressureLevel::Normal);
        assert_eq!(h.observe(ResourcePressureLevel::Normal), ResourcePressureLevel::Elevated);
    }

    #[test]
    fn raw_pressure_evaluator_detects_memory_and_disk_pressure_safely() {
        assert_eq!(evaluate_raw_pressure(0, 0, 0), ResourcePressureLevel::Normal);
        assert_eq!(evaluate_raw_pressure(16384, 8000, 50_000), ResourcePressureLevel::Normal);
        assert_eq!(evaluate_raw_pressure(16384, 2500, 50_000), ResourcePressureLevel::Elevated);
        assert_eq!(evaluate_raw_pressure(16384, 1500, 50_000), ResourcePressureLevel::High);
        assert_eq!(evaluate_raw_pressure(16384, 512, 50_000), ResourcePressureLevel::Critical);
        assert_eq!(evaluate_raw_pressure(16384, 8000, 500), ResourcePressureLevel::Critical);
    }

    #[test]
    fn raw_pressure_evaluator_detects_cpu_and_vram_pressure_and_serializes_expected_keys() {
        assert_eq!(
            evaluate_raw_pressure_with_metrics(16384, 8000, 50_000, 85, 1000, 4096),
            ResourcePressureLevel::Elevated
        );
        assert_eq!(
            evaluate_raw_pressure_with_metrics(16384, 8000, 50_000, 95, 1000, 4096),
            ResourcePressureLevel::High
        );
        assert_eq!(
            evaluate_raw_pressure_with_metrics(16384, 8000, 50_000, 20, 3900, 4096),
            ResourcePressureLevel::Critical
        );
        assert_eq!(
            compute_cpu_pct(Some(CpuTotals { idle: 100, total: 200 }), CpuTotals { idle: 120, total: 300 }),
            80
        );
        let json = serde_json::to_value(ResourceSnapshot::default()).unwrap();
        for key in [
            "pressure",
            "ram_available_mb",
            "disk_free_mb",
            "cpu_used_pct",
            "vram_used_mb",
            "active_ffmpeg_processes",
            "queue_depth",
        ] {
            assert!(json.get(key).is_some(), "missing expected JSON key {key}");
        }
    }
}

