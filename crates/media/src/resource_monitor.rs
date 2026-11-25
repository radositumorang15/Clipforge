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
    pub disk_free_mb: u64,
    pub active_interactive_jobs: usize,
    pub pressure: ResourcePressureLevel,
    pub sampled_at_ms: i64,
}

impl Default for ResourceSnapshot {
    fn default() -> Self {
        Self {
            ram_total_mb: 0,
            ram_available_mb: 0,
            ram_used_pct: 0,
            disk_free_mb: 0,
            active_interactive_jobs: 0,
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
    if disk_free_mb > 0 && disk_free_mb < 1024 {
        return ResourcePressureLevel::Critical;
    }
    if ram_total_mb > 0 {
        let used_pct = 100u64.saturating_sub(ram_avail_mb.saturating_mul(100) / ram_total_mb);
        if (ram_avail_mb > 0 && ram_avail_mb < 1024) || used_pct >= 94 {
            return ResourcePressureLevel::Critical;
        }
        if (ram_avail_mb > 0 && ram_avail_mb < 2048) || used_pct >= 88 {
            return ResourcePressureLevel::High;
        }
        if used_pct >= 80 || (disk_free_mb > 0 && disk_free_mb < 4096) {
            return ResourcePressureLevel::Elevated;
        }
    } else if disk_free_mb > 0 && disk_free_mb < 4096 {
        return ResourcePressureLevel::Elevated;
    }
    ResourcePressureLevel::Normal
}

struct MonitorState {
    hysteresis: HysteresisController,
    latest: ResourceSnapshot,
}

static STATE: OnceLock<Mutex<MonitorState>> = OnceLock::new();

fn state_lock() -> &'static Mutex<MonitorState> {
    STATE.get_or_init(|| {
        Mutex::new(MonitorState {
            hysteresis: HysteresisController::default(),
            latest: ResourceSnapshot::default(),
        })
    })
}

/// Takes a lightweight (<0.1ms on Windows) memory/disk sample, updates hysteresis, and stores snapshot.
pub fn sample_resource_pressure(work_dir: &Path, active_interactive_jobs: usize) -> ResourceSnapshot {
    if !clipforge_core::feature_flags().resource_monitor {
        return ResourceSnapshot::default();
    }
    let (ram_total_mb, ram_available_mb) = sample_system_memory_mb();
    let disk_free_mb = sample_disk_free_mb(work_dir);
    let ram_used_pct = if ram_total_mb > 0 {
        100u64.saturating_sub(ram_available_mb.saturating_mul(100) / ram_total_mb) as u8
    } else {
        0
    };
    let raw = evaluate_raw_pressure(ram_total_mb, ram_available_mb, disk_free_mb);
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);

    let mut guard = state_lock().lock().unwrap();
    let pressure = guard.hysteresis.observe(raw);
    let snap = ResourceSnapshot {
        ram_total_mb,
        ram_available_mb,
        ram_used_pct,
        disk_free_mb,
        active_interactive_jobs,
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
}

