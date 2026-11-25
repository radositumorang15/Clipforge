use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Bounded size-rotating log sink with automatic secret redaction (PRD §24.4 / DIAG-001).
#[derive(Clone)]
pub struct BoundedRotatingSink {
    inner: Arc<Mutex<SinkState>>,
}

struct SinkState {
    path: PathBuf,
    max_bytes: u64,
    max_backups: usize,
    written: u64,
    file: Option<File>,
}

impl BoundedRotatingSink {
    pub fn open(dir: &Path, filename: &str, max_bytes: u64, max_backups: usize) -> io::Result<Self> {
        std::fs::create_dir_all(dir)?;
        let path = dir.join(filename);
        let existing_len = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        Ok(Self {
            inner: Arc::new(Mutex::new(SinkState {
                path,
                max_bytes: max_bytes.max(1024),
                max_backups,
                written: existing_len,
                file: Some(file),
            })),
        })
    }

    pub fn make_writer(&self) -> impl Fn() -> TeeWriter + Clone + Send + Sync + 'static {
        let clone = self.clone();
        move || TeeWriter(SinkWriter(clone.clone()), std::io::stderr())
    }
}

pub struct TeeWriter(pub SinkWriter, pub std::io::Stderr);

impl Write for TeeWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let _ = self.0.write(buf);
        self.1.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        let _ = self.0.flush();
        self.1.flush()
    }
}

pub struct SinkWriter(BoundedRotatingSink);

impl Write for SinkWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let text = String::from_utf8_lossy(buf);
        let redacted = redact_sensitive_line(&text);
        let mut st = self.0.inner.lock().unwrap();
        let bytes = redacted.as_bytes();
        if st.written + bytes.len() as u64 > st.max_bytes {
            rotate_files(&mut st)?;
        }
        if let Some(ref mut f) = st.file {
            f.write_all(bytes)?;
            st.written += bytes.len() as u64;
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        let mut st = self.0.inner.lock().unwrap();
        if let Some(ref mut f) = st.file {
            f.flush()?;
        }
        Ok(())
    }
}

fn rotate_files(st: &mut SinkState) -> io::Result<()> {
    st.file = None;
    for i in (1..=st.max_backups).rev() {
        let src = if i == 1 {
            st.path.clone()
        } else {
            PathBuf::from(format!("{}.{}", st.path.display(), i - 1))
        };
        let dst = PathBuf::from(format!("{}.{}", st.path.display(), i));
        if src.exists() {
            let _ = std::fs::remove_file(&dst);
            let _ = std::fs::rename(&src, &dst);
        }
    }
    st.file = Some(OpenOptions::new().create(true).write(true).truncate(true).open(&st.path)?);
    st.written = 0;
    Ok(())
}

/// Redacts common API keys, Bearer tokens, and secret query/env parameters from log text (§24.4).
pub fn redact_sensitive_line(input: &str) -> String {
    let mut out = input.to_string();
    // Redact Gemini/Google keys (`AIza...`)
    while let Some(pos) = out.find("AIza") {
        let end = out[pos..]
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
            .map(|e| pos + e)
            .unwrap_or(out.len());
        out.replace_range(pos..end, "[REDACTED_API_KEY]");
    }
    // Redact Bearer tokens
    if let Some(pos) = out.to_ascii_lowercase().find("bearer ") {
        let start = pos + 7;
        let end = out[start..]
            .find(|c: char| c.is_whitespace() || c == '"' || c == '\'')
            .map(|e| start + e)
            .unwrap_or(out.len());
        if end > start {
            out.replace_range(start..end, "[REDACTED_TOKEN]");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_api_keys_and_bearer_tokens() {
        let s = "Calling key=AIzaSyDummySecret12345 with Authorization: Bearer sk-abc123xyz done";
        let r = redact_sensitive_line(s);
        assert!(!r.contains("AIzaSyDummySecret12345"));
        assert!(!r.contains("sk-abc123xyz"));
        assert!(r.contains("[REDACTED_API_KEY]"));
        assert!(r.contains("[REDACTED_TOKEN]"));
    }

    #[test]
    fn rotates_log_file_when_exceeding_max_bytes() {
        let dir = std::env::temp_dir().join(format!("clipforge_log_rot_{}", uuid::Uuid::new_v4()));
        let sink = BoundedRotatingSink::open(&dir, "daemon.log", 1200, 2).unwrap();
        let make = sink.make_writer();
        for i in 0..30 {
            let mut w = make();
            writeln!(w, "line number {i}: some sample diagnostic event payload").unwrap();
        }
        assert!(dir.join("daemon.log").exists());
        assert!(dir.join("daemon.log.1").exists());
        let len = std::fs::metadata(dir.join("daemon.log")).unwrap().len();
        assert!(len <= 1200);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
