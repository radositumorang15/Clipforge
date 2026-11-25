use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use tracing::info;

/// Bounded disk cache policy for disposable intermediate artifacts (`previews/`, `previews/mattes/`, `thumbnails/`).
/// NEVER touches user media directories (`downloads/`, `proxies/`, `renders/`, `clip_cuts/`, `media/`, `styles/`).
#[derive(Debug, Clone)]
pub struct StorageCleanupConfig {
    pub max_previews_bytes: u64,
    pub max_mattes_bytes: u64,
    pub max_thumbnails_bytes: u64,
    pub orphan_tmp_max_age: Duration,
    pub active_grace: Duration,
}

impl Default for StorageCleanupConfig {
    fn default() -> Self {
        let mb = |key: &str, default_mb: u64| -> u64 {
            std::env::var(key)
                .ok()
                .and_then(|s| s.trim().parse::<u64>().ok())
                .unwrap_or(default_mb)
                .saturating_mul(1024 * 1024)
        };
        Self {
            max_previews_bytes: mb("CLIPFORGE_MAX_PREVIEWS_MB", 4096),
            max_mattes_bytes: mb("CLIPFORGE_MAX_MATTES_MB", 2048),
            max_thumbnails_bytes: mb("CLIPFORGE_MAX_THUMBS_MB", 512),
            orphan_tmp_max_age: Duration::from_secs(15 * 60),
            active_grace: Duration::from_secs(5 * 60),
        }
    }
}

#[derive(Debug, Default, Clone, serde::Serialize)]
pub struct StorageUsageReport {
    pub previews_bytes: u64,
    pub mattes_bytes: u64,
    pub thumbnails_bytes: u64,
    pub reclaimed_bytes: u64,
    pub removed_entries: usize,
}

/// Cleans orphaned temporary extraction/export/render leftovers older than `max_age`.
/// Safe to run at daemon boot and periodically; user `downloads/`, `proxies/`, and `renders/` are untouched.
pub async fn cleanup_orphan_temps_on_boot(work_dir: &Path, max_age: Duration) -> StorageUsageReport {
    let dir = work_dir.to_path_buf();
    tokio::task::spawn_blocking(move || cleanup_orphan_temps_sync(&dir, max_age))
        .await
        .unwrap_or_default()
}

/// Enforces LRU size caps on disposable caches (`previews/`, `previews/mattes/`, `thumbnails/`).
/// Skips entries modified within `cfg.active_grace` so active previews/renders are never evicted.
pub async fn enforce_disk_cache_budgets(
    work_dir: &Path,
    cfg: StorageCleanupConfig,
) -> StorageUsageReport {
    let dir = work_dir.to_path_buf();
    tokio::task::spawn_blocking(move || enforce_disk_cache_budgets_sync(&dir, &cfg, SystemTime::now()))
        .await
        .unwrap_or_default()
}

/// Inspects current byte usage of disposable cache directories without deleting anything.
pub async fn inspect_cache_usage(work_dir: &Path) -> StorageUsageReport {
    let dir = work_dir.to_path_buf();
    tokio::task::spawn_blocking(move || StorageUsageReport {
        previews_bytes: dir_flat_files_size(&dir.join("previews")),
        mattes_bytes: dir_tree_size(&dir.join("previews").join("mattes")),
        thumbnails_bytes: dir_tree_size(&dir.join("thumbnails")),
        reclaimed_bytes: 0,
        removed_entries: 0,
    })
    .await
    .unwrap_or_default()
}

fn is_older_than(modified: Option<SystemTime>, now: SystemTime, threshold: Duration) -> bool {
    let Some(m) = modified else {
        return false;
    };
    now.duration_since(m).unwrap_or(Duration::ZERO) >= threshold
}

pub fn cleanup_orphan_temps_sync(work_dir: &Path, max_age: Duration) -> StorageUsageReport {
    let now = SystemTime::now();
    let mut report = StorageUsageReport::default();

    // 1. workspace/imports/* (leftover zip extraction folders if daemon crashed mid-import)
    let imports_dir = work_dir.join("imports");
    if let Ok(entries) = std::fs::read_dir(&imports_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let modified = entry.metadata().ok().and_then(|m| m.modified().ok());
            if is_older_than(modified, now, max_age) {
                let sz = dir_tree_size(&path);
                let ok = if path.is_dir() {
                    std::fs::remove_dir_all(&path).is_ok()
                } else {
                    std::fs::remove_file(&path).is_ok()
                };
                if ok {
                    report.reclaimed_bytes += sz;
                    report.removed_entries += 1;
                }
            }
        }
    }

    // 2. workspace/packs/* (orphan zip or cuts_* temp dirs left by interrupted pack export)
    let packs_dir = work_dir.join("packs");
    if let Ok(entries) = std::fs::read_dir(&packs_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let modified = entry.metadata().ok().and_then(|m| m.modified().ok());
            if is_older_than(modified, now, max_age) {
                let sz = dir_tree_size(&path);
                let ok = if path.is_dir() {
                    std::fs::remove_dir_all(&path).is_ok()
                } else {
                    std::fs::remove_file(&path).is_ok()
                };
                if ok {
                    report.reclaimed_bytes += sz;
                    report.removed_entries += 1;
                }
            }
        }
    }

    // 3. Orphan `.tmp*` / `.ass` inside `workspace/previews/` & incomplete `.tmp` matte dirs
    let previews_dir = work_dir.join("previews");
    if let Ok(entries) = std::fs::read_dir(&previews_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name == "mattes" {
                continue;
            }
            let is_tmp = name.contains(".tmp.")
                || name.ends_with(".tmp")
                || name.ends_with(".ass")
                || name.ends_with(".filter.txt")
                || name.starts_with("tmp_");
            if !is_tmp {
                continue;
            }
            let modified = entry.metadata().ok().and_then(|m| m.modified().ok());
            if is_older_than(modified, now, max_age) {
                let sz = dir_tree_size(&path);
                let ok = if path.is_dir() {
                    std::fs::remove_dir_all(&path).is_ok()
                } else {
                    std::fs::remove_file(&path).is_ok()
                };
                if ok {
                    report.reclaimed_bytes += sz;
                    report.removed_entries += 1;
                }
            }
        }
    }

    let mattes_dir = previews_dir.join("mattes");
    if let Ok(entries) = std::fs::read_dir(&mattes_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if !(name.ends_with(".tmp") || name.contains(".tmp")) {
                continue;
            }
            let modified = entry.metadata().ok().and_then(|m| m.modified().ok());
            if is_older_than(modified, now, max_age) {
                let sz = dir_tree_size(&path);
                if std::fs::remove_dir_all(&path).is_ok() {
                    report.reclaimed_bytes += sz;
                    report.removed_entries += 1;
                }
            }
        }
    }

    if report.removed_entries > 0 {
        info!(
            removed = report.removed_entries,
            reclaimed_mb = report.reclaimed_bytes as f64 / (1024.0 * 1024.0),
            "Cleaned orphaned temp artifacts"
        );
    }
    report
}

pub fn enforce_disk_cache_budgets_sync(
    work_dir: &Path,
    cfg: &StorageCleanupConfig,
    now: SystemTime,
) -> StorageUsageReport {
    let mut report = StorageUsageReport::default();

    let (p_left, p_rec, p_cnt) = evict_lru_entries(
        &work_dir.join("previews"),
        cfg.max_previews_bytes,
        cfg.active_grace,
        now,
        |name| name == "mattes",
    );
    let (m_left, m_rec, m_cnt) = evict_lru_entries(
        &work_dir.join("previews").join("mattes"),
        cfg.max_mattes_bytes,
        cfg.active_grace,
        now,
        |_| false,
    );
    let (t_left, t_rec, t_cnt) = evict_lru_entries(
        &work_dir.join("thumbnails"),
        cfg.max_thumbnails_bytes,
        cfg.active_grace,
        now,
        |_| false,
    );

    report.previews_bytes = p_left;
    report.mattes_bytes = m_left;
    report.thumbnails_bytes = t_left;
    report.reclaimed_bytes = p_rec + m_rec + t_rec;
    report.removed_entries = p_cnt + m_cnt + t_cnt;

    if report.removed_entries > 0 {
        info!(
            removed = report.removed_entries,
            reclaimed_mb = report.reclaimed_bytes as f64 / (1024.0 * 1024.0),
            previews_mb = report.previews_bytes as f64 / (1024.0 * 1024.0),
            mattes_mb = report.mattes_bytes as f64 / (1024.0 * 1024.0),
            "Enforced bounded disk cache LRU budgets"
        );
    }
    report
}

fn evict_lru_entries<F>(
    dir: &Path,
    budget_bytes: u64,
    active_grace: Duration,
    now: SystemTime,
    skip_name: F,
) -> (u64, u64, usize)
where
    F: Fn(&str) -> bool,
{
    let Ok(rd) = std::fs::read_dir(dir) else {
        return (0, 0, 0);
    };

    struct EntryInfo {
        path: PathBuf,
        is_dir: bool,
        size: u64,
        modified: SystemTime,
    }

    let mut total = 0u64;
    let mut items = Vec::new();
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if skip_name(&name) {
            continue;
        }
        let path = entry.path();
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        let is_dir = meta.is_dir();
        let size = if is_dir {
            dir_tree_size(&path)
        } else {
            meta.len()
        };
        total += size;
        let modified = if is_dir {
            dir_latest_mtime(&path).unwrap_or_else(|| meta.modified().unwrap_or(now))
        } else {
            meta.modified().unwrap_or(now)
        };
        items.push(EntryInfo {
            path,
            is_dir,
            size,
            modified,
        });
    }

    if total <= budget_bytes {
        return (total, 0, 0);
    }

    // Oldest modified first (LRU)
    items.sort_by_key(|e| e.modified);

    let mut reclaimed = 0u64;
    let mut removed = 0usize;
    for item in items {
        if total <= budget_bytes {
            break;
        }
        // Protect active/recent cache artifacts
        if now.duration_since(item.modified).unwrap_or(Duration::ZERO) < active_grace {
            continue;
        }
        let ok = if item.is_dir {
            std::fs::remove_dir_all(&item.path).is_ok()
        } else {
            std::fs::remove_file(&item.path).is_ok()
        };
        if ok {
            total = total.saturating_sub(item.size);
            reclaimed += item.size;
            removed += 1;
        }
    }
    (total, reclaimed, removed)
}

fn dir_latest_mtime(path: &Path) -> Option<SystemTime> {
    let mut best = std::fs::metadata(path).ok().and_then(|m| m.modified().ok());
    if let Ok(rd) = std::fs::read_dir(path) {
        for entry in rd.flatten() {
            if let Ok(m) = entry.metadata() {
                if let Ok(t) = m.modified() {
                    if best.is_none_or(|b| t > b) {
                        best = Some(t);
                    }
                }
            }
        }
    }
    best
}

fn dir_flat_files_size(path: &Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(path) else {
        return 0;
    };
    rd.flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            m.is_file().then_some(m.len())
        })
        .sum()
}

fn dir_tree_size(path: &Path) -> u64 {
    let Ok(meta) = std::fs::metadata(path) else {
        return 0;
    };
    if meta.is_file() {
        return meta.len();
    }
    let Ok(rd) = std::fs::read_dir(path) else {
        return 0;
    };
    rd.flatten().map(|e| dir_tree_size(&e.path())).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_budget_evicts_oldest_inactive_and_protects_user_media_and_recent_entries() {
        let root = std::env::temp_dir().join(format!("clipforge_storage_test_{}", uuid::Uuid::new_v4()));
        let previews = root.join("previews");
        let mattes = previews.join("mattes");
        let downloads = root.join("downloads");
        let renders = root.join("renders");
        let proxies = root.join("proxies");
        std::fs::create_dir_all(&mattes).unwrap();
        std::fs::create_dir_all(&downloads).unwrap();
        std::fs::create_dir_all(&renders).unwrap();
        std::fs::create_dir_all(&proxies).unwrap();

        // User media must NEVER be deleted regardless of tiny budget.
        let src_file = downloads.join("user_video.mp4");
        let rnd_file = renders.join("user_export.mp4");
        let prx_file = proxies.join("user_proxy.mp4");
        std::fs::write(&src_file, vec![1u8; 4096]).unwrap();
        std::fs::write(&rnd_file, vec![2u8; 4096]).unwrap();
        std::fs::write(&prx_file, vec![3u8; 4096]).unwrap();

        // Preview files: make one old, one fresh.
        let p_old = previews.join("old_preview.mp4");
        let p_new = previews.join("new_preview.mp4");
        std::fs::write(&p_old, vec![9u8; 2000]).unwrap();
        std::thread::sleep(Duration::from_millis(20));
        std::fs::write(&p_new, vec![8u8; 2000]).unwrap();

        // Pretend now is way in the future so p_old & p_new exceed active_grace when tested with grace=0,
        // and also verify active_grace protection works.
        let cfg_grace = StorageCleanupConfig {
            max_previews_bytes: 1000,
            max_mattes_bytes: 1000,
            max_thumbnails_bytes: 1000,
            orphan_tmp_max_age: Duration::from_secs(60),
            active_grace: Duration::from_secs(600),
        };
        let rep1 = enforce_disk_cache_budgets_sync(&root, &cfg_grace, SystemTime::now());
        assert_eq!(rep1.removed_entries, 0, "fresh files within active_grace must be protected");
        assert!(p_old.exists() && p_new.exists());

        let cfg_evict = StorageCleanupConfig {
            max_previews_bytes: 2100,
            max_mattes_bytes: 1000,
            max_thumbnails_bytes: 1000,
            orphan_tmp_max_age: Duration::from_secs(0),
            active_grace: Duration::from_secs(0),
        };
        let rep2 = enforce_disk_cache_budgets_sync(&root, &cfg_evict, SystemTime::now());
        assert_eq!(rep2.removed_entries, 1);
        assert!(!p_old.exists(), "oldest preview should be evicted first");
        assert!(p_new.exists(), "newer preview should stay under budget");

        // User media remains 100% intact.
        assert!(src_file.exists());
        assert!(rnd_file.exists());
        assert!(prx_file.exists());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn orphan_temp_cleanup_cleans_imports_and_packs_without_touching_proxies() {
        let root = std::env::temp_dir().join(format!("clipforge_orphan_test_{}", uuid::Uuid::new_v4()));
        let imports = root.join("imports").join("abc");
        let packs = root.join("packs");
        let previews = root.join("previews");
        let proxies = root.join("proxies");
        std::fs::create_dir_all(&imports).unwrap();
        std::fs::create_dir_all(&packs).unwrap();
        std::fs::create_dir_all(&previews).unwrap();
        std::fs::create_dir_all(&proxies).unwrap();

        let imp_file = imports.join("clip.mp4");
        let zip_file = packs.join("temp_export.zip");
        let tmp_prev = previews.join("123_preview.tmp.mp4");
        let valid_prev = previews.join("123_preview.mp4");
        let proxy_file = proxies.join("keep_me.mp4");

        std::fs::write(&imp_file, b"tmp").unwrap();
        std::fs::write(&zip_file, b"zip").unwrap();
        std::fs::write(&tmp_prev, b"tmpmp4").unwrap();
        std::fs::write(&valid_prev, b"goodmp4").unwrap();
        std::fs::write(&proxy_file, b"proxy").unwrap();

        let rep = cleanup_orphan_temps_sync(&root, Duration::ZERO);
        assert_eq!(rep.removed_entries, 3);
        assert!(!imports.exists());
        assert!(!zip_file.exists());
        assert!(!tmp_prev.exists());
        assert!(valid_prev.exists());
        assert!(proxy_file.exists());

        let _ = std::fs::remove_dir_all(&root);
    }
}

