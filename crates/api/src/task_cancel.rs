use std::collections::HashMap;
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use clipforge_core::CoreError;
use tokio::sync::Notify;

/// Token pembatalan kolaboratif berbasis task ID yang aman dibagikan antar task async dan FFmpeg guard.
#[derive(Clone)]
pub struct TaskCancellationToken {
    task_id: String,
    cancelled: Arc<AtomicBool>,
    notify: Arc<Notify>,
    on_cancel: Arc<Mutex<Option<Box<dyn FnOnce() + Send>>>>,
}

impl TaskCancellationToken {
    pub fn new(task_id: impl Into<String>) -> Self {
        Self {
            task_id: task_id.into(),
            cancelled: Arc::new(AtomicBool::new(false)),
            notify: Arc::new(Notify::new()),
            on_cancel: Arc::new(Mutex::new(None)),
        }
    }

    pub fn task_id(&self) -> &str {
        &self.task_id
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    /// Daftarkan hook sinkron tambahan saat task dibatalkan (mis. memanggil `cancel_preview_render`).
    /// Jika token sudah berstatus cancelled saat hook dipasang, hook langsung dijalankan.
    pub fn set_on_cancel(&self, cb: impl FnOnce() + Send + 'static) {
        let mut cb_opt: Option<Box<dyn FnOnce() + Send>> = Some(Box::new(cb));
        let early = {
            if let Ok(mut slot) = self.on_cancel.lock() {
                if self.is_cancelled() {
                    cb_opt.take()
                } else {
                    *slot = cb_opt.take();
                    None
                }
            } else {
                None
            }
        };
        if let Some(early_cb) = early {
            early_cb();
        }
    }

    /// Tandai task dibatalkan, jalankan hook pembatalan anak proses bila ada, dan bangunkan semua waiter.
    pub fn cancel(&self) {
        let first = !self.cancelled.swap(true, Ordering::SeqCst);
        if first {
            if let Ok(mut slot) = self.on_cancel.lock()
                && let Some(cb) = slot.take()
            {
                cb();
            }
        }
        self.notify.notify_waiters();
    }

    pub async fn cancelled(&self) {
        if self.is_cancelled() {
            return;
        }
        loop {
            let notified = self.notify.notified();
            if self.is_cancelled() {
                return;
            }
            notified.await;
            if self.is_cancelled() {
                return;
            }
        }
    }

    pub fn check_cancelled(&self) -> Result<(), CoreError> {
        if self.is_cancelled() {
            Err(CoreError::Cancelled(format!(
                "task {} dibatalkan oleh pengguna",
                self.task_id
            )))
        } else {
            Ok(())
        }
    }

    /// Jalankan future yang otomatis di-drop bila token dibatalkan (termasuk saat menunggu semaphore/LLM/FFmpeg).
    pub async fn run_cancellable<T, F: Future<Output = T>>(&self, fut: F) -> Result<T, CoreError> {
        self.check_cancelled()?;
        tokio::select! {
            biased;
            _ = self.cancelled() => Err(CoreError::Cancelled(format!(
                "task {} dibatalkan oleh pengguna",
                self.task_id
            ))),
            out = fut => Ok(out),
        }
    }
}

#[derive(Default)]
struct RegistryInner {
    entries: HashMap<String, TaskCancellationToken>,
    aliases: HashMap<String, String>,
}

/// Registri task aktif per `task_id` dan alias (mis. `motion:<clip_id>`) untuk pembatalan lintas endpoint.
#[derive(Clone, Default)]
pub struct TaskRegistry {
    inner: Arc<Mutex<RegistryInner>>,
}

impl TaskRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Daftarkan task baru. Bila terdapat task aktif dengan `alias` yang sama, task lama ikut dibatalkan
    /// agar tidak ada duplikat job yang saling menimpa output.
    pub fn register(
        &self,
        task_id: impl Into<String>,
        alias: Option<&str>,
    ) -> (TaskCancellationToken, TaskRegistrationGuard) {
        let task_id = task_id.into();
        let token = TaskCancellationToken::new(task_id.clone());
        let superseded: Option<TaskCancellationToken> = {
            let mut inner = self.inner.lock().unwrap();
            let prev = alias.and_then(|a| {
                inner
                    .aliases
                    .get(a)
                    .filter(|old_id| *old_id != &task_id)
                    .and_then(|old_id| inner.entries.get(old_id).cloned())
            });
            inner.entries.insert(task_id.clone(), token.clone());
            if let Some(a) = alias {
                inner.aliases.insert(a.to_string(), task_id.clone());
            }
            prev
        };
        if let Some(old) = superseded {
            old.cancel();
        }
        let guard = TaskRegistrationGuard {
            inner: self.inner.clone(),
            task_id,
            alias: alias.map(str::to_string),
        };
        (token, guard)
    }

    /// Batalkan task berdasarkan `task_id` atau `alias`. Mengembalikan `task_id` yang dibatalkan bila aktif.
    pub fn cancel(&self, id_or_alias: &str) -> Option<String> {
        let token = {
            let inner = self.inner.lock().unwrap();
            inner.entries.get(id_or_alias).cloned().or_else(|| {
                inner
                    .aliases
                    .get(id_or_alias)
                    .and_then(|tid| inner.entries.get(tid).cloned())
            })
        }?;
        token.cancel();
        Some(token.task_id().to_string())
    }

    pub fn active_count(&self) -> usize {
        self.inner.lock().unwrap().entries.len()
    }
}

pub struct TaskRegistrationGuard {
    inner: Arc<Mutex<RegistryInner>>,
    task_id: String,
    alias: Option<String>,
}

impl Drop for TaskRegistrationGuard {
    fn drop(&mut self) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.entries.remove(&self.task_id);
            if let Some(a) = &self.alias
                && inner.aliases.get(a).is_some_and(|tid| tid == &self.task_id)
            {
                inner.aliases.remove(a);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn cancel_by_task_id_and_alias_stops_waiting_future_and_runs_hook() {
        let reg = TaskRegistry::new();
        let (tok, guard) = reg.register("task-abc", Some("motion:clip-1"));
        let hook_fired = Arc::new(AtomicBool::new(false));
        let hook_flag = hook_fired.clone();
        tok.set_on_cancel(move || {
            hook_flag.store(true, Ordering::SeqCst);
        });

        let tok2 = tok.clone();
        let handle = tokio::spawn(async move {
            tok2.run_cancellable(tokio::time::sleep(std::time::Duration::from_secs(30)))
                .await
        });
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        assert_eq!(reg.cancel("motion:clip-1").as_deref(), Some("task-abc"));
        let res = handle.await.unwrap();
        assert!(matches!(res, Err(CoreError::Cancelled(_))));
        assert!(hook_fired.load(Ordering::SeqCst));
        drop(guard);
        assert_eq!(reg.active_count(), 0);
    }
}
