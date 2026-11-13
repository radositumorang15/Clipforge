use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::errors::GeminiError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CircuitState {
    Closed,
    Open(Instant),
    HalfOpen,
}

#[derive(Debug)]
struct ModelRateState {
    // Token bucket RPM
    tokens: f64,
    last_leak: Instant,
    rpm: u32,

    // Penghitung RPD
    rpd_count: u32,
    rpd_limit: u32,
    day_start: Instant,

    // Circuit Breaker
    consecutive_failures: u32,
    circuit_state: CircuitState,
    cooldown: Duration,
}

impl ModelRateState {
    fn new(rpm: u32, rpd: u32) -> Self {
        Self {
            tokens: rpm as f64,
            last_leak: Instant::now(),
            rpm,
            rpd_count: 0,
            rpd_limit: rpd,
            day_start: Instant::now(),
            consecutive_failures: 0,
            circuit_state: CircuitState::Closed,
            cooldown: DEFAULT_COOLDOWN,
        }
    }

    fn leak(&mut self) {
        let now = Instant::now();
        let elapsed = now.duration_since(self.last_leak).as_secs_f64();
        let rate_per_sec = self.rpm as f64 / 60.0;
        self.tokens = (self.tokens + elapsed * rate_per_sec).min(self.rpm as f64);
        self.last_leak = now;

        // Reset RPD jika sudah lewat 24 jam
        if now.duration_since(self.day_start) >= Duration::from_secs(86400) {
            self.rpd_count = 0;
            self.day_start = now;
        }

        // Transisi circuit breaker dari Open -> HalfOpen setelah 60s
        if matches!(self.circuit_state, CircuitState::Open(open_time) if now.duration_since(open_time) >= self.cooldown)
        {
            self.circuit_state = CircuitState::HalfOpen;
        }
    }

    fn check_and_consume(&mut self) -> Result<(), GeminiError> {
        self.leak();

        if let CircuitState::Open(_) = self.circuit_state {
            return Err(GeminiError::RateLimited {
                retry_after_s: Some(60),
                message: "Circuit breaker terbuka (3 kegagalan berurutan)".to_string(),
            });
        }

        if self.rpd_count >= self.rpd_limit {
            return Err(GeminiError::RateLimited {
                retry_after_s: Some(3600),
                message: "Batas harian RPD tercapai untuk model ini".to_string(),
            });
        }

        if self.tokens < 1.0 {
            let wait_secs = ((1.0 - self.tokens) / (self.rpm as f64 / 60.0)).ceil() as u64;
            return Err(GeminiError::RateLimited {
                retry_after_s: Some(wait_secs.max(1)),
                message: "Batas RPM tercapai (token bucket kosong)".to_string(),
            });
        }

        self.tokens -= 1.0;
        self.rpd_count += 1;
        Ok(())
    }

    fn record_success(&mut self) {
        self.consecutive_failures = 0;
        self.circuit_state = CircuitState::Closed;
    }

    fn record_failure(&mut self) {
        self.consecutive_failures += 1;
        if self.consecutive_failures >= 3 {
            self.circuit_state = CircuitState::Open(Instant::now());
            self.cooldown = DEFAULT_COOLDOWN;
        }
    }
}

const DEFAULT_COOLDOWN: Duration = Duration::from_secs(60);

#[derive(Clone, Default)]
pub struct RateLimiter {
    models: Arc<Mutex<HashMap<String, ModelRateState>>>,
}

impl RateLimiter {
    pub fn new() -> Self {
        Self {
            models: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn check_and_acquire(&self, model_id: &str, rpm: u32, rpd: u32) -> Result<(), GeminiError> {
        let mut guard = self.models.lock().unwrap();
        let state = guard
            .entry(model_id.to_string())
            .or_insert_with(|| ModelRateState::new(rpm, rpd));
        state.check_and_consume()
    }

    pub fn record_success(&self, model_id: &str) {
        let mut guard = self.models.lock().unwrap();
        if let Some(state) = guard.get_mut(model_id) {
            state.record_success();
        }
    }

    pub fn record_failure(&self, model_id: &str) {
        let mut guard = self.models.lock().unwrap();
        if let Some(state) = guard.get_mut(model_id) {
            state.record_failure();
        }
    }

    /// Buka circuit segera selama `cooldown` (kuota habis, overload, timeout): permintaan
    /// berikutnya langsung memakai kandidat lain tanpa menunggu model ini gagal lagi.
    pub fn trip(&self, model_id: &str, cooldown: Duration) {
        let mut guard = self.models.lock().unwrap();
        if let Some(state) = guard.get_mut(model_id) {
            state.circuit_state = CircuitState::Open(Instant::now());
            state.cooldown = cooldown;
        }
    }

    pub fn is_circuit_open(&self, model_id: &str) -> bool {
        let mut guard = self.models.lock().unwrap();
        if let Some(state) = guard.get_mut(model_id) {
            state.leak();
            matches!(state.circuit_state, CircuitState::Open(_))
        } else {
            false
        }
    }
}
