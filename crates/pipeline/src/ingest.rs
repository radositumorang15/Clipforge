//! Unduh video online (yt-dlp) dan buat proxy dengan progres nyata.
//! Semua proses anak memakai `kill_on_drop`, jadi membatalkan job (drop future) langsung menghentikannya.

use crate::PipelineOrchestrator;
use clipforge_core::CoreError;
use clipforge_media::FfmpegMedia;
use clipforge_queue::JobQueue;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tracing::{info, warn};
use uuid::Uuid;

/// Rentang progres keseluruhan job untuk unduhan dan pembuatan proxy (sisa tahap ingest sampai 0.50).
const DL_START: f32 = 0.02;
const DL_END: f32 = 0.35;
const PROXY_END: f32 = 0.49;
/// Sisi pendek minimum sebelum mencoba klien YouTube lain (format progresif 360p = gejala klien dibatasi).
const MIN_GOOD_SHORT_SIDE: u32 = 720;

const YTDLP_FORMAT: &str =
    "bv*[height<=1080][vcodec^=avc1]+ba[ext=m4a]/bv*[height<=1080]+ba/b[height<=1080]/b";
const PROGRESS_TEMPLATE: &str = "download:CFPROG|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress.speed)s|%(progress.eta)s";
const META_TEMPLATE: &str = "before_dl:CFMETA|%(format_id)s|%(duration)s|%(title)s";

#[derive(Debug, Clone, PartialEq)]
pub struct DownloadMeta {
    pub title: String,
    pub duration_s: Option<f64>,
    /// Jumlah stream yang diunduh terpisah (video+audio = 2).
    pub parts: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ProgressSample {
    pub downloaded: u64,
    pub total: Option<u64>,
    pub speed: Option<f64>,
    pub eta_s: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DownloadStats {
    /// Indeks stream yang sedang diunduh (0-based).
    pub part: u32,
    pub parts: u32,
    /// 0..1 untuk seluruh unduhan.
    pub overall: f64,
    pub sample: ProgressSample,
}

fn num<T: std::str::FromStr>(s: &str) -> Option<T> {
    let s = s.trim();
    if s.is_empty() || s == "NA" || s == "None" {
        return None;
    }
    s.parse().ok()
}

pub fn parse_meta_line(line: &str) -> Option<DownloadMeta> {
    let rest = line.trim().strip_prefix("CFMETA|")?;
    let mut it = rest.splitn(3, '|');
    let format_id = it.next()?;
    let duration_s = it.next().and_then(num::<f64>);
    let title = it.next().unwrap_or("").trim().to_string();
    Some(DownloadMeta { title, duration_s, parts: format_id.split('+').count().max(1) as u32 })
}

pub fn parse_progress_line(line: &str) -> Option<ProgressSample> {
    let rest = line.trim().strip_prefix("CFPROG|")?;
    let f: Vec<&str> = rest.split('|').collect();
    if f.len() < 5 {
        return None;
    }
    let downloaded = num::<f64>(f[0])? as u64;
    let total = num::<f64>(f[1]).or_else(|| num::<f64>(f[2])).map(|t| t as u64).filter(|t| *t > 0);
    Some(ProgressSample { downloaded, total, speed: num(f[3]), eta_s: num::<f64>(f[4]).map(|e| e as u64) })
}

/// Menggabungkan progres per stream (yt-dlp mengulang dari 0 untuk tiap stream) menjadi satu angka.
pub struct ProgressTracker {
    parts: u32,
    part: u32,
    last: u64,
}

impl ProgressTracker {
    pub fn new(parts: u32) -> Self {
        Self { parts: parts.max(1), part: 0, last: 0 }
    }

    pub fn set_parts(&mut self, parts: u32) {
        self.parts = parts.max(1);
    }

    pub fn update(&mut self, s: ProgressSample) -> DownloadStats {
        if s.downloaded < self.last / 2 && self.part + 1 < self.parts {
            self.part += 1;
        }
        self.last = s.downloaded;
        let frac = s.total.map(|t| (s.downloaded as f64 / t as f64).clamp(0.0, 1.0)).unwrap_or(0.0);
        // Stream video jauh lebih besar daripada audio
        let weights: Vec<f64> = match self.parts {
            1 => vec![1.0],
            2 => vec![0.88, 0.12],
            n => vec![1.0 / n as f64; n as usize],
        };
        let done: f64 = weights.iter().take(self.part as usize).sum();
        let overall = (done + weights.get(self.part as usize).copied().unwrap_or(0.0) * frac).clamp(0.0, 1.0);
        DownloadStats { part: self.part, parts: self.parts, overall, sample: s }
    }
}

pub fn human_bytes(b: u64) -> String {
    let b = b as f64;
    if b >= 1024.0 * 1024.0 * 1024.0 {
        format!("{:.2} GB", b / 1024.0 / 1024.0 / 1024.0)
    } else if b >= 1024.0 * 1024.0 {
        format!("{:.1} MB", b / 1024.0 / 1024.0)
    } else {
        format!("{:.0} KB", b / 1024.0)
    }
}

pub fn human_duration(s: u64) -> String {
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

pub fn download_label(st: &DownloadStats) -> String {
    let what = match (st.parts, st.part) {
        (1, _) => "video".to_string(),
        (2, 0) => "video (1/2)".to_string(),
        (2, _) => "audio (2/2)".to_string(),
        (n, p) => format!("bagian {}/{}", p + 1, n),
    };
    let mut s = format!("Mengunduh {} {:.0}%", what, st.overall * 100.0);
    match st.sample.total {
        Some(t) => s.push_str(&format!(" · {} / {}", human_bytes(st.sample.downloaded), human_bytes(t))),
        None => s.push_str(&format!(" · {}", human_bytes(st.sample.downloaded))),
    }
    if let Some(sp) = st.sample.speed.filter(|v| *v > 0.0) {
        s.push_str(&format!(" · {}/s", human_bytes(sp as u64)));
    }
    if let Some(eta) = st.sample.eta_s.filter(|e| *e > 0) {
        s.push_str(&format!(" · sisa {}", human_duration(eta)));
    }
    s
}

/// File hasil unduhan final `<source_id>.<ext>` (bukan `.part`, bukan stream sementara `.f137.mp4`).
pub async fn find_completed_download(dir: &Path, source_id: Uuid) -> Option<PathBuf> {
    let stem = source_id.to_string();
    let preferred = dir.join(format!("{stem}.mp4"));
    if preferred.exists() {
        return Some(preferred);
    }
    let mut entries = tokio::fs::read_dir(dir).await.ok()?;
    while let Ok(Some(e)) = entries.next_entry().await {
        let p = e.path();
        let ok_ext = p.extension().and_then(|x| x.to_str()).is_some_and(|x| matches!(x, "mp4" | "mkv" | "webm" | "mov"));
        if ok_ext && p.file_stem().and_then(|s| s.to_str()) == Some(stem.as_str()) {
            return Some(p);
        }
    }
    None
}

async fn valid_media(p: &Path) -> bool {
    let big_enough = tokio::fs::metadata(p).await.map(|m| m.len() > 1024).unwrap_or(false);
    big_enough && FfmpegMedia::probe_duration(p).await.map(|d| d > 0.0).unwrap_or(false)
}

async fn newer_than(p: &Path, reference: &Path) -> bool {
    let m = |p: &Path| {
        let p = p.to_path_buf();
        async move { tokio::fs::metadata(&p).await.and_then(|m| m.modified()).ok() }
    };
    matches!((m(p).await, m(reference).await), (Some(a), Some(b)) if a >= b)
}

fn tmp_path(final_path: &Path) -> PathBuf {
    let stem = final_path.file_stem().and_then(|s| s.to_str()).unwrap_or("proxy");
    let ext = final_path.extension().and_then(|s| s.to_str()).unwrap_or("mp4");
    final_path.with_file_name(format!("{stem}.tmp.{ext}"))
}

impl PipelineOrchestrator {
    /// Perbarui progres tanpa menambah entri log (untuk update berfrekuensi tinggi).
    pub(crate) async fn set_progress(&self, job_id: Option<Uuid>, stage: &str, progress: f32, label: &str) {
        if let Some(jid) = job_id {
            let _ = JobQueue::update_progress(&self.pool, jid, stage, progress, label, None).await;
        }
    }

    /// Unduh video online ke `downloads/<source_id>.mp4`. Unduhan yang sudah selesai dipakai ulang,
    /// dan unduhan yang terputus (dibatalkan) dilanjutkan dari file `.part`.
    pub(crate) async fn download_online_video(
        &self,
        url: &str,
        downloads_dir: &Path,
        source_id: Uuid,
        job_id: Option<Uuid>,
    ) -> Result<PathBuf, CoreError> {
        if let Some(existing) = find_completed_download(downloads_dir, source_id).await {
            if valid_media(&existing).await {
                self.log_step(job_id, "ingest", DL_END, "Video Sudah Tersedia", "Video ini sudah pernah diunduh; memakai file yang ada tanpa mengunduh ulang.").await;
                return Ok(existing);
            }
            let _ = tokio::fs::remove_file(&existing).await;
        }

        let template = downloads_dir.join(format!("{source_id}.%(ext)s"));
        let is_youtube = url.contains("youtube.com") || url.contains("youtu.be");
        let attempts: &[Option<&str>] = if is_youtube { &[None, Some("youtube:player_client=default,android")] } else { &[None] };
        let mut last_err = String::new();
        let mut low_res: Option<(PathBuf, u32)> = None;
        for (i, extractor) in attempts.iter().enumerate() {
            if i > 0 {
                self.log_step(job_id, "ingest", DL_START, "Mencoba Ulang Unduhan", &format!("Percobaan pertama gagal ({last_err}). Mencoba klien YouTube alternatif...")).await;
            }
            match self.run_ytdlp(url, &template, *extractor, None, job_id).await {
                Ok(()) => match find_completed_download(downloads_dir, source_id).await {
                    Some(f) => {
                        let short_side = FfmpegMedia::probe_dimensions(&f).await.map(|(w, h)| w.min(h)).unwrap_or(0);
                        info!("Unduhan selesai: {:?} ({}p)", f, short_side);
                        if short_side >= MIN_GOOD_SHORT_SIDE || short_side == 0 || i + 1 == attempts.len() {
                            if short_side > 0 && short_side < MIN_GOOD_SHORT_SIDE {
                                self.log_step(job_id, "ingest", DL_END, "Resolusi Rendah", &format!("Sumber hanya tersedia {short_side}p; hasil crop 9:16 akan terlihat kurang tajam.")).await;
                            }
                            if let Some((kept, _)) = &low_res {
                                let _ = tokio::fs::remove_file(kept).await;
                            }
                            return Ok(f);
                        }
                        let kept = tmp_path(&f);
                        let _ = tokio::fs::rename(&f, &kept).await;
                        low_res = Some((kept, short_side));
                        last_err = format!("YouTube hanya memberi {short_side}p");
                    }
                    None => last_err = "file hasil unduhan tidak ditemukan".into(),
                },
                Err(e) => last_err = e,
            }
        }
        if let Some((kept, short_side)) = low_res {
            let ext = kept.extension().and_then(|e| e.to_str()).unwrap_or("mp4");
            let final_path = downloads_dir.join(format!("{source_id}.{ext}"));
            if tokio::fs::rename(&kept, &final_path).await.is_ok() {
                self.log_step(job_id, "ingest", DL_END, "Resolusi Rendah", &format!("Sumber hanya tersedia {short_side}p; hasil crop 9:16 akan terlihat kurang tajam.")).await;
                return Ok(final_path);
            }
        }
        // Fallback otomatis: bila YouTube meminta konfirmasi usia / login, coba cookies dari browser lokal.
        let needs_auth = is_youtube
            && (last_err.contains("confirm your age")
                || last_err.contains("Sign in to confirm")
                || last_err.contains("--cookies"));
        if needs_auth {
            for browser in ["firefox", "edge", "chrome", "brave"] {
                self.log_step(
                    job_id,
                    "ingest",
                    DL_START,
                    "Otentikasi Cookies Browser",
                    &format!("Video memerlukan login YouTube; mencoba otomatis cookies dari {browser}..."),
                )
                .await;
                if self
                    .run_ytdlp(url, &template, None, Some(browser), job_id)
                    .await
                    .is_ok()
                    && let Some(f) = find_completed_download(downloads_dir, source_id).await
                {
                    return Ok(f);
                }
            }
        }
        Err(CoreError::ExternalService(format!("Gagal mengunduh video: {last_err}")))
    }

    async fn run_ytdlp(
        &self,
        url: &str,
        template: &Path,
        extractor: Option<&str>,
        cookies_browser_override: Option<&str>,
        job_id: Option<Uuid>,
    ) -> Result<(), String> {
        // Portabel: CLIPFORGE_PYTHON menang; Windows tetap "python",
        // Linux/macOS memakai "python3" (python sering tidak ada).
        let python = std::env::var("CLIPFORGE_PYTHON")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| {
                if cfg!(windows) {
                    "python".to_string()
                } else {
                    "python3".to_string()
                }
            });
        let mut cmd = tokio::process::Command::new(python);
        cmd.args(["-m", "yt_dlp", "--no-playlist", "--newline", "--progress", "--no-simulate", "--no-colors"])
            .args(["--print", META_TEMPLATE, "--progress-template", PROGRESS_TEMPLATE])
            .args(["-N", "4", "--retries", "10", "--fragment-retries", "10", "--socket-timeout", "30"])
            // Tanpa JS runtime YouTube sering hanya memberi format progresif 360p (butuh yt-dlp-ejs).
            .args(["--js-runtimes", "deno", "--js-runtimes", "node"])
            .args(["-f", YTDLP_FORMAT, "--merge-output-format", "mp4", "-o"])
            .arg(template);
        if let Some(x) = extractor {
            cmd.args(["--extractor-args", x]);
        }
        // Dukungan cookies untuk video YouTube age-restricted / butuh login:
        // 1) env CLIPFORGE_YTDLP_COOKIES, 2) workspace/youtube_cookies.txt atau cookies.txt, 3) env CLIPFORGE_YTDLP_COOKIES_BROWSER
        let cookie_file = std::env::var("CLIPFORGE_YTDLP_COOKIES")
            .ok()
            .map(std::path::PathBuf::from)
            .filter(|p| p.is_file())
            .or_else(|| {
                let p = self.config.work_dir.join("youtube_cookies.txt");
                p.is_file().then_some(p)
            })
            .or_else(|| {
                let p = self.config.work_dir.join("cookies.txt");
                p.is_file().then_some(p)
            });
        if let Some(browser) = cookies_browser_override {
            info!("yt-dlp auto-fallback cookies dari browser: {}", browser);
            cmd.args(["--cookies-from-browser", browser]);
        } else if let Some(cf) = cookie_file {
            info!("yt-dlp menggunakan file cookies: {:?}", cf);
            cmd.arg("--cookies").arg(cf);
        } else if let Ok(browser) = std::env::var("CLIPFORGE_YTDLP_COOKIES_BROWSER") {
            let b = browser.trim();
            if !b.is_empty() {
                info!("yt-dlp menggunakan cookies dari browser: {}", b);
                cmd.args(["--cookies-from-browser", b]);
            }
        }
        cmd.arg("--")
            .arg(url)
            .env("PYTHONIOENCODING", "utf-8")
            .env("PYTHONUTF8", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        let mut child = cmd.spawn().map_err(|e| format!("yt-dlp tidak bisa dijalankan: {e}"))?;
        let mut stderr = child.stderr.take().expect("stderr piped");
        let err_task = tokio::spawn(async move {
            let mut buf = Vec::new();
            let _ = stderr.read_to_end(&mut buf).await;
            String::from_utf8_lossy(&buf).into_owned()
        });

        let mut reader = BufReader::new(child.stdout.take().expect("stdout piped"));
        let mut tracker = ProgressTracker::new(1);
        let mut last_emit = Instant::now() - Duration::from_secs(5);
        let mut last_logged_quarter = 0u32;
        let mut buf = Vec::new();
        loop {
            buf.clear();
            if reader.read_until(b'\n', &mut buf).await.map_err(|e| e.to_string())? == 0 {
                break;
            }
            let line = String::from_utf8_lossy(&buf);
            if let Some(meta) = parse_meta_line(&line) {
                tracker.set_parts(meta.parts);
                let dur = meta.duration_s.map(|d| format!(" ({})", human_duration(d as u64))).unwrap_or_default();
                info!("yt-dlp: {}{} format parts={}", meta.title, dur, meta.parts);
                self.log_step(job_id, "ingest", DL_START, "Mengunduh Video", &format!("Mengunduh \"{}\"{}...", meta.title, dur)).await;
            } else if let Some(sample) = parse_progress_line(&line) {
                let st = tracker.update(sample);
                let p = DL_START + st.overall as f32 * (DL_END - DL_START);
                let quarter = (st.overall * 4.0).floor() as u32;
                if quarter > last_logged_quarter && quarter < 4 {
                    last_logged_quarter = quarter;
                    self.log_step(job_id, "ingest", p, &download_label(&st), &format!("Unduhan {}% selesai.", quarter * 25)).await;
                    last_emit = Instant::now();
                } else if last_emit.elapsed() >= Duration::from_millis(700) {
                    self.set_progress(job_id, "ingest", p, &download_label(&st)).await;
                    last_emit = Instant::now();
                }
                if st.overall >= 0.999 && st.part + 1 >= st.parts && st.parts > 1 {
                    self.set_progress(job_id, "ingest", DL_END, "Menggabungkan video & audio...").await;
                }
            }
        }

        let status = child.wait().await.map_err(|e| e.to_string())?;
        let err = err_task.await.unwrap_or_default();
        if status.success() {
            self.log_step(job_id, "ingest", DL_END, "Unduhan Selesai", "Video berhasil diunduh.").await;
            return Ok(());
        }
        let reason = err
            .lines()
            .rev()
            .find(|l| l.contains("ERROR"))
            .or_else(|| err.lines().rev().find(|l| !l.trim().is_empty()))
            .unwrap_or("yt-dlp keluar dengan kode error")
            .trim()
            .to_string();
        warn!("yt-dlp gagal: {}", reason);
        Err(reason)
    }

    /// Proxy audio 16 kHz untuk Whisper. Ditulis ke `.tmp` lalu di-rename, jadi proxy utuh dari run
    /// sebelumnya (mis. setelah dibatalkan) dipakai ulang.
    pub(crate) async fn build_audio_proxy(&self, input: &Path, audio_proxy: &Path, job_id: Option<Uuid>) -> Result<(), CoreError> {
        if newer_than(audio_proxy, input).await && valid_media(audio_proxy).await {
            self.log_step(job_id, "ingest", PROXY_END, "Audio Sudah Tersedia", "Proxy audio 16 kHz sudah ada; melewati ekstraksi ulang.").await;
            return Ok(());
        }
        self.log_step(job_id, "ingest", DL_END, "Mengekstrak Audio", "Mengekstrak audio mono 16 kHz untuk Whisper...").await;
        let duration_s = FfmpegMedia::probe_duration(input).await.unwrap_or(0.0);
        let frac = Arc::new(AtomicU64::new(0f64.to_bits()));
        let sink = frac.clone();
        let cb = move |f: f64| sink.store(f.to_bits(), Ordering::Relaxed);
        let tmp = tmp_path(audio_proxy);
        let work = FfmpegMedia::generate_proxy_audio_with_progress(input, &tmp, duration_s, Some(&cb));
        tokio::pin!(work);
        let mut tick = tokio::time::interval(Duration::from_millis(900));
        loop {
            tokio::select! {
                r = &mut work => { r?; break; }
                _ = tick.tick() => {
                    let f = f64::from_bits(frac.load(Ordering::Relaxed));
                    let p = DL_END + f as f32 * (PROXY_END - DL_END);
                    self.set_progress(job_id, "ingest", p, &format!("Mengekstrak audio 16 kHz {:.0}%", f * 100.0)).await;
                }
            }
        }
        tokio::fs::rename(&tmp, audio_proxy).await?;
        Ok(())
    }

    /// Proxy pratinjau 720p (NVENC). Tidak melapor progres ke job karena berjalan paralel dengan transkripsi.
    pub(crate) async fn build_video_proxy(&self, input: &Path, video_proxy: &Path, duration_s: f64) -> Result<(), CoreError> {
        if newer_than(video_proxy, input).await && valid_media(video_proxy).await {
            return Ok(());
        }
        let started = Instant::now();
        let tmp = tmp_path(video_proxy);
        FfmpegMedia::generate_proxy_video_with_progress(input, &tmp, duration_s, None).await?;
        tokio::fs::rename(&tmp, video_proxy).await?;
        info!("Proxy pratinjau siap dalam {:.1}s: {:?}", started.elapsed().as_secs_f64(), video_proxy);
        Ok(())
    }
}

/// Minta sidecar menghentikan job Whisper bila future transkripsi di-drop (job dibatalkan) sebelum selesai.
pub(crate) struct SidecarJobGuard {
    client: reqwest::Client,
    url: String,
    token: String,
    armed: bool,
}

impl SidecarJobGuard {
    pub fn new(client: reqwest::Client, sidecar_url: &str, token: &str, job_id: &str) -> Self {
        let url = format!("{}/v1/jobs/{}/cancel", sidecar_url.trim_end_matches('/'), job_id);
        Self { client, url, token: token.to_string(), armed: true }
    }

    pub fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for SidecarJobGuard {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let Ok(rt) = tokio::runtime::Handle::try_current() else { return };
        let (client, url, token) = (self.client.clone(), std::mem::take(&mut self.url), std::mem::take(&mut self.token));
        rt.spawn(async move {
            let _ = client.post(&url).header("X-Sidecar-Token", token).timeout(Duration::from_secs(5)).send().await;
            info!("Permintaan batal dikirim ke sidecar: {}", url);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ytdlp_lines() {
        let m = parse_meta_line("CFMETA|137+140|19|Me at | the zoo\r\n").unwrap();
        assert_eq!(m.parts, 2);
        assert_eq!(m.duration_s, Some(19.0));
        assert_eq!(m.title, "Me at | the zoo");

        let p = parse_progress_line("CFPROG|1024|433081|NA|1021881.34|7").unwrap();
        assert_eq!(p.downloaded, 1024);
        assert_eq!(p.total, Some(433081));
        assert_eq!(p.eta_s, Some(7));
        let p = parse_progress_line("CFPROG|3072|NA|900000|NA|NA").unwrap();
        assert_eq!(p.total, Some(900000));
        assert_eq!(p.speed, None);
        assert!(parse_progress_line("[download] 10%").is_none());
    }

    #[test]
    fn tracker_combines_video_and_audio_streams() {
        let mut t = ProgressTracker::new(2);
        let s = |d, tot| ProgressSample { downloaded: d, total: Some(tot), ..Default::default() };
        assert!((t.update(s(500, 1000)).overall - 0.44).abs() < 1e-9);
        assert!((t.update(s(1000, 1000)).overall - 0.88).abs() < 1e-9);
        let st = t.update(s(10, 100));
        assert_eq!(st.part, 1);
        assert!((st.overall - 0.892).abs() < 1e-9);
        assert!((t.update(s(100, 100)).overall - 1.0).abs() < 1e-9);
        assert!(download_label(&st).starts_with("Mengunduh audio (2/2)"));
    }
}
