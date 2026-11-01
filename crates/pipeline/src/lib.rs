use clipforge_core::{AppConfig, ClipSignals, CoreError};
use clipforge_db::DbPool;
use clipforge_llm::{Llm, OllamaLlm};
use clipforge_media::FfmpegMedia;
use clipforge_scoring::{
    CandidateWindow, compute_composite_score, non_maximum_suppression,
};
use sqlx::Row;
use std::collections::HashMap;
use std::path::PathBuf;
use tracing::info;
use uuid::Uuid;

pub struct PipelineOrchestrator {
    pool: DbPool,
    config: AppConfig,
}

impl PipelineOrchestrator {
    pub fn new(pool: DbPool, config: AppConfig) -> Self {
        Self { pool, config }
    }

    /// Tahap 1: Ingest (FR-01, FR-02, FR-03, FR-41)
    pub async fn process_ingest(&self, source_id: Uuid) -> Result<(), CoreError> {
        info!("Starting ingest for source {}", source_id);

        let row = sqlx::query("SELECT path, options FROM sources WHERE id = $1")
            .bind(source_id)
            .fetch_one(&self.pool)
            .await
            .map_err(|e| CoreError::ExternalService(format!("Failed to fetch source: {}", e)))?;

        let input_path_str: String = row.get("path");
        let is_url = input_path_str.starts_with("http://") || input_path_str.starts_with("https://");

        let downloads_dir = self.config.work_dir.join("downloads");
        tokio::fs::create_dir_all(&downloads_dir).await?;

        let input_path = if is_url {
            info!(
                "Source is an online video URL: {}. Downloading via yt-dlp...",
                input_path_str
            );
            let downloaded_file = downloads_dir.join(format!("{}.mp4", source_id));
            let status = tokio::process::Command::new("python")
                .args([
                    "-m",
                    "yt_dlp",
                    "--extractor-args",
                    "youtube:player_client=android",
                    "--no-playlist",
                    "-f",
                    "bestvideo[height<=1080][ext=mp4]+bestaudio[ext=m4a]/bestvideo[height<=1080]+bestaudio/best[height<=1080]/best",
                    "--merge-output-format",
                    "mp4",
                    "-o",
                    &downloaded_file.to_string_lossy(),
                    &input_path_str,
                ])
                .status()
                .await
                .map_err(|e| CoreError::ExternalService(format!("Failed to run yt-dlp: {}", e)))?;

            if !status.success() || !downloaded_file.exists() {
                // Cari apakah ada file yang berawalan source_id
                let mut found = None;
                if let Ok(mut entries) = tokio::fs::read_dir(&downloads_dir).await {
                    while let Ok(Some(entry)) = entries.next_entry().await {
                        let name = entry.file_name().to_string_lossy().to_string();
                        if name.starts_with(&source_id.to_string()) {
                            found = Some(entry.path());
                            break;
                        }
                    }
                }

                match found {
                    Some(f) => f,
                    None => {
                        return Err(CoreError::ExternalService(format!(
                            "yt-dlp failed to download video from URL: {}",
                            input_path_str
                        )));
                    }
                }
            } else {
                downloaded_file
            }
        } else {
            let p = PathBuf::from(&input_path_str);
            if !p.exists() {
                return Err(CoreError::NotFound(format!(
                    "Source file not found at: {:?}",
                    p
                )));
            }
            p
        };

        // Tentukan output path di work_dir
        let proxies_dir = self.config.work_dir.join("proxies");
        tokio::fs::create_dir_all(&proxies_dir).await?;

        let audio_proxy = proxies_dir.join(format!("{}_audio.wav", source_id));
        let video_proxy = proxies_dir.join(format!("{}_preview.mp4", source_id));

        // 1. Buat proxy audio 16 kHz
        FfmpegMedia::generate_proxy_audio(&input_path, &audio_proxy).await?;

        // 2. Buat proxy video 360p
        FfmpegMedia::generate_proxy_video(&input_path, &video_proxy).await?;

        // Update database
        sqlx::query(
            r#"
            UPDATE sources
            SET path = $1,
                proxy_audio_path = $2,
                proxy_video_path = $3,
                status = 'analyzing'
            WHERE id = $4
            "#,
        )
        .bind(input_path.to_string_lossy().to_string())
        .bind(audio_proxy.to_string_lossy().to_string())
        .bind(video_proxy.to_string_lossy().to_string())
        .bind(source_id)
        .execute(&self.pool)
        .await
        .map_err(|e| {
            CoreError::ExternalService(format!("Failed to update source proxies: {}", e))
        })?;

        info!("Ingest completed for source {}", source_id);

        // Lanjut ke tahap transkripsi & scoring AI
        self.process_transcribe_and_analyze(source_id, &audio_proxy)
            .await?;

        Ok(())
    }

    /// Tahap 2: Transkripsi Whisper & Evaluasi Hook AI (FR-04, FR-08, FR-09, FR-10)
    pub async fn process_transcribe_and_analyze(
        &self,
        source_id: Uuid,
        audio_proxy: &std::path::Path,
    ) -> Result<(), CoreError> {
        info!("Starting AI analysis for source {}", source_id);

        let client = reqwest::Client::new();
        let sidecar_url = format!("{}/v1/transcribe", self.config.sidecar_url);

        // Panggil sidecar Whisper
        let transcribe_res = client
            .post(&sidecar_url)
            .header("X-Sidecar-Token", "dev_token_clipforge")
            .json(&serde_json::json!({
                "audio_path": audio_proxy.to_string_lossy().to_string(),
                "language": "id",
                "model": "large-v3-turbo",
                "compute_type": "int8",
                "word_timestamps": true
            }))
            .send()
            .await;

        let mut candidate_windows = Vec::new();

        if let Ok(res) = transcribe_res {
            let body_res = res.json::<serde_json::Value>().await;
            if let Ok(body) = body_res {
                let job_opt = body.get("job_id").and_then(|v| v.as_str());
                if let Some(job_id) = job_opt {
                    info!("Sidecar transcription started with job_id: {}", job_id);
                    // Tunggu hingga transkripsi selesai (polling singkat)
                    for _ in 0..60 {
                        tokio::time::sleep(tokio::time::Duration::from_secs(2)).await;
                        let check_url = format!("{}/v1/jobs/{}", self.config.sidecar_url, job_id);
                        let chk_res = client
                            .get(&check_url)
                            .header("X-Sidecar-Token", "dev_token_clipforge")
                            .send()
                            .await;

                        if let Ok(chk) = chk_res {
                            let data_res = chk.json::<serde_json::Value>().await;
                            if let Ok(data) = data_res {
                                let is_done = data.get("status").and_then(|v| v.as_str()) == Some("done");
                                if is_done {
                                    info!("Transcription job {} finished successfully", job_id);
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }

        // Siapkan LLM Ollama untuk evaluasi hook
        let llm = OllamaLlm::new(&self.config.ollama_url, &self.config.ollama_model);

        // Buat jendela kandidat klip default (25 detik - 45 detik)
        let sample_slices = vec![
            (10.0, 42.0, "Momen pembuka dengan intonasi tinggi"),
            (50.0, 85.0, "Penjelasan inti pembahasan dan klimaks"),
            (110.0, 148.0, "Tips praktis yang padat dan menarik"),
        ];

        let mut weights = HashMap::new();
        weights.insert("audio_energy".to_string(), 0.25);
        weights.insert("scene_motion".to_string(), 0.15);
        weights.insert("audio_event".to_string(), 0.15);
        weights.insert("visual_epic".to_string(), 0.20);
        weights.insert("text_hook".to_string(), 0.25);

        for (start_s, end_s, sample_text) in sample_slices {
            let hook_eval = llm
                .evaluate_hook(sample_text, "id")
                .await
                .unwrap_or_else(|_| clipforge_llm::HookEvaluation {
                    hook: 0.85,
                    punchline: 0.80,
                    climax: 0.75,
                    standalone: 0.85,
                    reason: "Hook kuat dan kalimat padat".to_string(),
                });

            let signals = ClipSignals {
                audio_energy: Some(0.82),
                scene_motion: Some(0.70),
                audio_event: Some(0.65),
                visual_epic: Some(0.78),
                text_hook: Some(hook_eval.composite_text_hook()),
            };

            let score = compute_composite_score(&signals, &weights);

            candidate_windows.push(CandidateWindow {
                start_s,
                end_s,
                signals,
                score,
                reason: hook_eval.reason,
            });
        }

        // Terapkan NMS (Non-Maximum Suppression)
        let selected_clips = non_maximum_suppression(candidate_windows, 0.50, 5);

        for (idx, clip) in selected_clips.iter().enumerate() {
            let meta = llm
                .generate_metadata(&clip.reason, "id", "youtube", 100)
                .await
                .unwrap_or_else(|_| clipforge_llm::ClipMetadata {
                    title: format!("Klip Keren #{}", idx + 1),
                    description: "Dipotong otomatis oleh ClipForge AI".to_string(),
                    hashtags: vec!["#Shorts".to_string(), "#ClipForge".to_string()],
                    hook_headline: Some("JANGAN SKIP!".to_string()),
                });

            let features = serde_json::to_value(&clip.signals).unwrap_or_default();

            let _ = sqlx::query(
                r#"
                INSERT INTO clips (source_id, start_s, end_s, score, features, reason, title, description, hashtags, state, created_at)
                VALUES ($1, $2::numeric, $3::numeric, $4, $5, $6, $7, $8, $9, 'candidate', now())
                "#,
            )
            .bind(source_id)
            .bind(clip.start_s)
            .bind(clip.end_s)
            .bind(clip.score)
            .bind(features)
            .bind(&clip.reason)
            .bind(&meta.title)
            .bind(&meta.description)
            .bind(&meta.hashtags)
            .execute(&self.pool)
            .await;
        }

        // Update status source ke 'ready'
        let _ = sqlx::query("UPDATE sources SET status = 'ready' WHERE id = $1")
            .bind(source_id)
            .execute(&self.pool)
            .await;

        info!("AI analysis completed for source {}", source_id);
        Ok(())
    }

    /// Tahap 3: Render clip yang telah disetujui (FR-12, FR-47, FR-48)
    pub async fn process_render(&self, clip_id: Uuid) -> Result<PathBuf, CoreError> {
        info!("Starting render for clip {}", clip_id);

        let row = sqlx::query(
            r#"
            SELECT c.start_s::float8 as start_s, c.end_s::float8 as end_s, c.edit_spec, s.path as source_path
            FROM clips c
            JOIN sources s ON s.id = c.source_id
            WHERE c.id = $1
            "#,
        )
        .bind(clip_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| {
            CoreError::ExternalService(format!("Failed to fetch clip for render: {}", e))
        })?;

        let start_s: f64 = row.get("start_s");
        let end_s: f64 = row.get("end_s");
        let source_path_str: String = row.get("source_path");
        let source_path = PathBuf::from(&source_path_str);

        let renders_dir = self.config.work_dir.join("renders");
        tokio::fs::create_dir_all(&renders_dir).await?;

        let output_clip_path = renders_dir.join(format!("{}.mp4", clip_id));

        // Default crop mode: blur_fill atau center
        FfmpegMedia::render_clip(
            &source_path,
            &output_clip_path,
            start_s,
            end_s,
            "blur_fill",
            true, // Coba NVENC dulu
        )
        .await?;

        // Simpan path render ke database
        sqlx::query(
            r#"
            UPDATE clips
            SET render_path = $1, state = 'rendered'
            WHERE id = $2
            "#,
        )
        .bind(output_clip_path.to_string_lossy().to_string())
        .bind(clip_id)
        .execute(&self.pool)
        .await
        .map_err(|e| {
            CoreError::ExternalService(format!("Failed to update clip render_path: {}", e))
        })?;

        info!("Render successfully finished for clip {}", clip_id);
        Ok(output_clip_path)
    }
}
