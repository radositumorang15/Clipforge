use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum GeminiError {
    #[error("Argumen atau skema tidak valid (400): {0}")]
    InvalidArgument(String),

    #[error("Autentikasi gagal atau API key salah (401/403): {0}")]
    AuthError(String),

    #[error("Model tidak ditemukan di Google API (404): {0}")]
    NotFound(String),

    #[error(
        "Kuota API terlampaui (429 RESOURCE_EXHAUSTED). Retry after: {retry_after_s:?}s. Pesan: {message}"
    )]
    RateLimited {
        retry_after_s: Option<u64>,
        message: String,
    },

    #[error("Layanan Google Gemini sedang tidak tersedia (500/503): {0}")]
    ServerUnavailable(String),

    #[error("Permintaan ke Gemini API melebihi batas waktu (Timeout)")]
    Timeout,

    #[error("Keluaran model terpotong batas token (finishReason = MAX_TOKENS)")]
    MaxTokensTruncated,

    #[error("Prompt atau respons diblokir kebijakan keselamatan (SAFETY / BlockReason: {0})")]
    BlockedBySafety(String),

    #[error("Respons bukan format JSON yang valid: {0}")]
    InvalidJson(String),

    #[error("Jaringan atau koneksi gagal: {0}")]
    Network(String),
}

impl GeminiError {
    pub fn is_retryable(&self) -> bool {
        matches!(
            self,
            GeminiError::RateLimited { .. }
                | GeminiError::ServerUnavailable(_)
                | GeminiError::Timeout
                | GeminiError::MaxTokensTruncated
        )
    }

    pub fn is_auth_failure(&self) -> bool {
        matches!(self, GeminiError::AuthError(_))
    }

    pub fn is_timeout(&self) -> bool {
        matches!(self, GeminiError::Timeout)
    }
}
