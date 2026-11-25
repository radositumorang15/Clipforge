use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use tokio::sync::{Mutex, broadcast};

#[derive(Clone)]
pub struct CachedResponse {
    pub content: String,
    pub created_at: Instant,
    pub last_accessed: Instant,
}

const DEFAULT_MAX_ENTRIES: usize = 256;

type InFlightSender = broadcast::Sender<Result<String, String>>;
type InFlightMap = Arc<Mutex<HashMap<String, InFlightSender>>>;

#[derive(Clone)]
pub struct ResponseCache {
    store: Arc<Mutex<HashMap<String, CachedResponse>>>,
    in_flight: InFlightMap,
    ttl: Duration,
    max_entries: usize,
}

impl Default for ResponseCache {
    fn default() -> Self {
        Self::with_capacity(Duration::from_secs(30 * 86400), DEFAULT_MAX_ENTRIES) // 30 hari TTL bawaan
    }
}

impl ResponseCache {
    pub fn new(ttl: Duration) -> Self {
        Self::with_capacity(ttl, DEFAULT_MAX_ENTRIES)
    }

    pub fn with_capacity(ttl: Duration, max_entries: usize) -> Self {
        Self {
            store: Arc::new(Mutex::new(HashMap::new())),
            in_flight: Arc::new(Mutex::new(HashMap::new())),
            ttl,
            max_entries: max_entries.max(1),
        }
    }

    /// Menghasilkan SHA-256 hash key yang dinormalisasi (§7.4).
    /// `user_prompt` ikut di-hash agar beda gaya/instruksi tidak reuse respons lama.
    pub fn compute_key(
        task: &str,
        transcript_words_normalized: &str,
        brief: &str,
        user_prompt: &str,
        manifest_hash: &str,
        schema_version: &str,
        prompt_version: &str,
        role: &str,
    ) -> String {
        let mut hasher = Sha256::new();
        hasher.update(task.as_bytes());
        hasher.update(b"|");
        hasher.update(transcript_words_normalized.as_bytes());
        hasher.update(b"|");
        hasher.update(brief.as_bytes());
        hasher.update(b"|");
        hasher.update(user_prompt.as_bytes());
        hasher.update(b"|");
        hasher.update(manifest_hash.as_bytes());
        hasher.update(b"|");
        hasher.update(schema_version.as_bytes());
        hasher.update(b"|");
        hasher.update(prompt_version.as_bytes());
        hasher.update(b"|");
        hasher.update(role.as_bytes());
        format!("{:x}", hasher.finalize())
    }

    /// Cek apakah respons ada di cache dan belum kadaluwarsa
    pub async fn get(&self, key: &str) -> Option<String> {
        let mut guard = self.store.lock().await;
        let now = Instant::now();
        if let Some(entry) = guard.get_mut(key) {
            if now.saturating_duration_since(entry.created_at) < self.ttl {
                entry.last_accessed = now;
                return Some(entry.content.clone());
            } else {
                guard.remove(key);
            }
        }
        None
    }

    /// Simpan hasil respons ke cache dengan eviksi terikat (expired + LRU).
    pub async fn put(&self, key: &str, content: String) {
        let mut guard = self.store.lock().await;
        let now = Instant::now();
        guard.retain(|_, v| now.saturating_duration_since(v.created_at) < self.ttl);
        if !guard.contains_key(key) && guard.len() >= self.max_entries {
            if let Some(oldest_key) = guard
                .iter()
                .min_by_key(|(_, v)| v.last_accessed)
                .map(|(k, _)| k.clone())
            {
                guard.remove(&oldest_key);
            }
        }
        guard.insert(
            key.to_string(),
            CachedResponse {
                content,
                created_at: now,
                last_accessed: now,
            },
        );
    }

    pub async fn len(&self) -> usize {
        self.store.lock().await.len()
    }

    pub async fn is_empty(&self) -> bool {
        self.store.lock().await.is_empty()
    }

    /// Buang respons dari cache (mis. respons model yang ternyata tidak layak pakai).
    pub async fn remove(&self, key: &str) {
        self.store.lock().await.remove(key);
    }

    /// Single-flight coalescing: jika ada request identik yang sedang berjalan,
    /// tunggu hasil dari request tersebut tanpa mengirim panggilan duplikat (§7.4)
    pub async fn get_or_execute<F, Fut>(&self, key: &str, execute_fn: F) -> Result<String, String>
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = Result<String, String>>,
    {
        // 1. Cek cache memori
        if let Some(hit) = self.get(key).await {
            return Ok(hit);
        }

        // 2. Cek apakah ada panggilan serupa yang sedang berjalan
        let mut receiver_opt = None;
        {
            let mut in_flight = self.in_flight.lock().await;
            if let Some(sender) = in_flight.get(key) {
                receiver_opt = Some(sender.subscribe());
            } else {
                let (sender, _) = broadcast::channel(1);
                in_flight.insert(key.to_string(), sender);
            }
        }

        // Jika request sedang berjalan oleh worker lain, tunggu broadcast
        if let Some(mut rx) = receiver_opt {
            return match rx.recv().await {
                Ok(res) => res,
                Err(_) => Err("In-flight execution aborted".to_string()),
            };
        }

        // 3. Worker pertama mengeksekusi fungsi panggilan nyata
        let result = execute_fn().await;

        // 4. Broadcast hasil ke subscriber yang menunggu dan hapus dari in_flight
        {
            let mut in_flight = self.in_flight.lock().await;
            if let Some(sender) = in_flight.remove(key) {
                let _ = sender.send(result.clone());
            }
        }

        // 5. Jika sukses, simpan ke cache
        if let Ok(ref content) = result {
            self.put(key, content.clone()).await;
        }

        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn response_cache_bounds_entries_with_lru() {
        let cache = ResponseCache::with_capacity(Duration::from_secs(60), 2);
        cache.put("k1", "v1".into()).await;
        tokio::time::sleep(Duration::from_millis(5)).await;
        cache.put("k2", "v2".into()).await;
        tokio::time::sleep(Duration::from_millis(5)).await;
        // Touch k1 so k2 becomes least-recently-used.
        assert_eq!(cache.get("k1").await.as_deref(), Some("v1"));
        tokio::time::sleep(Duration::from_millis(5)).await;

        cache.put("k3", "v3".into()).await;
        assert_eq!(cache.len().await, 2);
        assert_eq!(cache.get("k1").await.as_deref(), Some("v1"));
        assert!(cache.get("k2").await.is_none());
        assert_eq!(cache.get("k3").await.as_deref(), Some("v3"));
    }

    #[tokio::test]
    async fn response_cache_evicts_expired_entries() {
        let cache = ResponseCache::with_capacity(Duration::from_millis(20), 2);
        cache.put("k1", "v1".into()).await;
        tokio::time::sleep(Duration::from_millis(35)).await;
        assert!(cache.get("k1").await.is_none());
        assert_eq!(cache.len().await, 0);
    }
}
