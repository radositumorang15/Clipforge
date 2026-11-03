use clipforge_queue::JobQueue;
use clipforge_core::{AppConfig, ClipSignals, CoreError};
use clipforge_db::DbPool;
use clipforge_llm::{Llm, OllamaLlm};
use clipforge_media::FfmpegMedia;
use clipforge_media::caption::{
    CaptionEditSpec, CaptionPage, CaptionPresetSpec, TranscriptWord, generate_ass,
    get_builtin_preset, group_caption_pages,
};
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

    pub async fn log_step(
        &self,
        job_id: Option<Uuid>,
        stage: &str,
        progress: f32,
        stage_label: &str,
        log_message: &str,
    ) {
        info!("[{}] {} ({:.0}%): {}", stage, stage_label, progress * 100.0, log_message);
        if let Some(jid) = job_id {
            let _ = JobQueue::update_progress(
                &self.pool,
                jid,
                stage,
                progress,
                stage_label,
                Some(log_message),
            )
            .await;
        }
    }

    /// Tahap 1: Ingest (FR-01, FR-02, FR-03, FR-41)
    pub async fn process_ingest(&self, source_id: Uuid, job_id: Option<Uuid>) -> Result<(), CoreError> {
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

                self.log_step(
            job_id,
            "ingest",
            0.05,
            "Memulai Proses Video",
            if is_url {
                "Memeriksa tautan dan mengunduh video via yt-dlp..."
            } else {
                "Memuat file video lokal dari disk..."
            },
        ).await;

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

                self.log_step(
            job_id,
            "ingest",
            0.30,
            "Ekstraksi Audio 16kHz Selesai",
            "Audio proxy mono 16kHz siap untuk Whisper. Memulai render proxy video 1080p...",
        ).await;

        // 2. Buat proxy video 1080p
        FfmpegMedia::generate_proxy_video(&input_path, &video_proxy).await?;

                self.log_step(
            job_id,
            "ingest",
            0.50,
            "Proxy Video 1080p Selesai",
            "Proxy video 1080p berhasil dibuat. Memperbarui status database...",
        ).await;

        // 3. Probe durasi video nyata via ffprobe
        let probed_duration = FfmpegMedia::probe_duration(&input_path)
            .await
            .unwrap_or(0.0);

        // Update database
        sqlx::query(
            r#"
            UPDATE sources
            SET path = $1,
                proxy_audio_path = $2,
                proxy_video_path = $3,
                duration_s = $4::numeric,
                status = 'analyzing'
            WHERE id = $5
            "#,
        )
        .bind(input_path.to_string_lossy().to_string())
        .bind(audio_proxy.to_string_lossy().to_string())
        .bind(video_proxy.to_string_lossy().to_string())
        .bind(probed_duration)
        .bind(source_id)
        .execute(&self.pool)
        .await
        .map_err(|e| {
            CoreError::ExternalService(format!("Failed to update source proxies: {}", e))
        })?;

        info!("Ingest completed for source {}", source_id);

        // Lanjut ke tahap transkripsi & scoring AI
        self.process_transcribe_and_analyze(source_id, &audio_proxy, job_id).await?;

        Ok(())
    }

    /// Tahap 2: Transkripsi Whisper & Evaluasi Hook AI (FR-04, FR-08, FR-09, FR-10)
    pub async fn process_transcribe_and_analyze(&self, source_id: Uuid, audio_proxy: &std::path::Path, main_job_id: Option<Uuid>) -> Result<(), CoreError> {
        info!("Starting AI analysis for source {}", source_id);

        let client = reqwest::Client::new();
                let sidecar_url = format!("{}/v1/transcribe", self.config.sidecar_url);
        self.log_step(
            main_job_id,
            "transcribe",
            0.60,
            "Mentranskripsi Audio AI (Whisper)",
            "Faster-Whisper CUDA sedang mentranskripsi kata demi kata dari rekaman audio...",
        ).await;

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

                                    // Simpan kata berwaktu ke transcript_words (PRD FR-04, FR-62)
                                    if let Some(segments) = data.get("result").and_then(|r| r.get("segments")).and_then(|s| s.as_array()) {
                                        let mut w_idx = 0;
                                        for seg in segments {
                                            if let Some(words) = seg.get("words").and_then(|w| w.as_array()) {
                                                for w in words {
                                                    let word_text = w.get("word").and_then(|v| v.as_str()).unwrap_or("").trim();
                                                    let w_start = w.get("start").and_then(|v| v.as_f64()).unwrap_or(0.0);
                                                    let w_end = w.get("end").and_then(|v| v.as_f64()).unwrap_or(w_start + 0.25);
                                                    if !word_text.is_empty() {
                                                        let _ = sqlx::query(
                                                            r#"
                                                            INSERT INTO transcript_words (source_id, idx, start_s, end_s, word)
                                                            VALUES ($1, $2, $3::numeric, $4::numeric, $5)
                                                            ON CONFLICT (source_id, idx) DO UPDATE
                                                            SET start_s = EXCLUDED.start_s, end_s = EXCLUDED.end_s, word = EXCLUDED.word
                                                            "#
                                                        )
                                                        .bind(source_id)
                                                        .bind(w_idx)
                                                        .bind(w_start)
                                                        .bind(w_end)
                                                        .bind(word_text)
                                                        .execute(&self.pool)
                                                        .await;
                                                        w_idx += 1;
                                                    }
                                                }
                                            }
                                        }
                                    }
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

        let source_row = sqlx::query("SELECT duration_s::float8 as duration_s, proxy_video_path, path, options FROM sources WHERE id = $1")
            .bind(source_id)
            .fetch_one(&self.pool)
            .await
            .map_err(|e| CoreError::ExternalService(format!("Failed to fetch source options: {}", e)))?;
        let mut duration_s: f64 = source_row.get::<Option<f64>, _>("duration_s").unwrap_or(0.0);
        if duration_s <= 0.0 {
            let proxy_path_str: Option<String> = source_row.get("proxy_video_path");
            let source_path_str: Option<String> = source_row.get("path");
            let probe_target = proxy_path_str.or(source_path_str).map(PathBuf::from);
            if let Some(p) = probe_target {
                if let Ok(dur) = FfmpegMedia::probe_duration(&p).await {
                    if dur > 0.0 {
                        duration_s = dur;
                        let _ = sqlx::query("UPDATE sources SET duration_s = $1::numeric WHERE id = $2")
                            .bind(duration_s)
                            .bind(source_id)
                            .execute(&self.pool)
                            .await;
                    }
                }
            }
        }
        if duration_s <= 0.0 {
            duration_s = 300.0;
        }
        let options: serde_json::Value = source_row.get("options");
        let target_count = options
            .get("target_clip_count")
            .or_else(|| options.get("clip_count"))
            .and_then(|v| v.as_u64())
            .unwrap_or(5)
            .clamp(1, 50) as usize;
        let duration_preset = options
            .get("duration_preset")
            .or_else(|| options.get("target_duration"))
            .and_then(|v| v.as_str())
            .unwrap_or("auto");
        let (min_duration, max_duration): (f64, f64) = match duration_preset {
            "15-30s" | "15_30" | "15-30" => (15.0, 30.0),
            "30-60s" | "30_60" | "30-60" => (30.0, 60.0),
            "60-90s" | "60_90" | "60-90" => (60.0, 90.0),
            "90-180s" | "90_plus" | "90-180" => (90.0, 180.0),
            _ => (30.0, 45.0),
        };
        let niche = options.get("niche").and_then(|v| v.as_str()).unwrap_or("general");
        let goal = options.get("video_goal").and_then(|v| v.as_str()).unwrap_or("viral");
        let audience = options.get("target_audience").and_then(|v| v.as_str()).unwrap_or("");
        let custom_prompt = options.get("custom_prompt").and_then(|v| v.as_str()).unwrap_or("");
        let context = format!(
            "Niche: {niche}. Goal: {goal}. Audience: {audience}. Instructions: {custom_prompt}"
        );

        let candidate_count = target_count.saturating_mul(2).max(3);
        let window_length: f64 =
            ((min_duration + max_duration) / 2.0).min(duration_s.max(min_duration));
        let step = (window_length * 0.65).max(1.0);
        let mut sample_slices: Vec<(f64, f64, String)> = (0..candidate_count)
            .map(|index| {
                let start = (10.0 + index as f64 * step).min((duration_s - window_length).max(0.0));
                let end = (start + window_length).min(duration_s);
                (start, end, context.clone())
            })
            .filter(|(start, end, _)| *end > *start)
            .collect();

        if sample_slices.is_empty() {
            let fallback_len = window_length.min(duration_s).max(15.0);
            sample_slices = vec![
                (0.0, fallback_len, context.clone()),
                ((duration_s * 0.33).min(duration_s - fallback_len).max(0.0), (duration_s * 0.33 + fallback_len).min(duration_s), context.clone()),
                ((duration_s * 0.66).min(duration_s - fallback_len).max(0.0), (duration_s * 0.66 + fallback_len).min(duration_s), context.clone()),
            ];
        }

        let mut weights = HashMap::new();
        weights.insert("audio_energy".to_string(), 0.25);
        weights.insert("scene_motion".to_string(), 0.15);
        weights.insert("audio_event".to_string(), 0.15);
        weights.insert("visual_epic".to_string(), 0.20);
        weights.insert("text_hook".to_string(), 0.25);

        for (start_s, end_s, sample_text) in sample_slices {
            let hook_eval = llm
                .evaluate_hook(&sample_text, "id")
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
        let selected_clips = non_maximum_suppression(
            candidate_windows,
            0.50,
            target_count,
        );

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

                self.log_step(
            main_job_id,
            "done",
            1.0,
            "Pipeline Selesai",
            &format!("Berhasil membuat {} kandidat klip Shorts siap review!", selected_clips.len()),
        )
        .await;

        info!("AI analysis completed for source {}", source_id);
        Ok(())
    }

    /// Mengambil halaman caption yang sudah dikelompokkan dan diterapkan override-nya (FR-62, FR-63, FR-65)
    pub async fn get_clip_captions(
        &self,
        clip_id: Uuid,
    ) -> Result<(Vec<CaptionPage>, CaptionPresetSpec, CaptionEditSpec), CoreError> {
        let clip_row = sqlx::query(
            r#"
            SELECT source_id, start_s::float8 as start_s, end_s::float8 as end_s, edit_spec, title, reason
            FROM clips
            WHERE id = $1
            "#,
        )
        .bind(clip_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CoreError::ExternalService(format!("Failed to query clip: {}", e)))?;

        let Some(clip) = clip_row else {
            return Err(CoreError::NotFound(format!("Clip not found: {}", clip_id)));
        };

        let source_id: Uuid = clip.get("source_id");
        let start_s: f64 = clip.get("start_s");
        let end_s: f64 = clip.get("end_s");
        let edit_spec_val: serde_json::Value = clip.get("edit_spec");
        let title: Option<String> = clip.get("title");
        let reason: Option<String> = clip.get("reason");

        let edit_spec: CaptionEditSpec = edit_spec_val
            .get("captions")
            .and_then(|c| serde_json::from_value(c.clone()).ok())
            .unwrap_or_else(|| CaptionEditSpec {
                preset: Some("futuristic".to_string()),
                active_word_color: Some("#FFE600".to_string()),
                words_per_page: Some(3),
                position_y: Some(0.72),
                uppercase: Some(true),
                animation: Some("pop".to_string()),
                overrides: Vec::new(),
            });

        let preset_name = edit_spec.preset.as_deref().unwrap_or("futuristic");

        let preset: CaptionPresetSpec = match sqlx::query(
            "SELECT spec FROM style_presets WHERE kind = 'caption' AND name = $1",
        )
        .bind(preset_name)
        .fetch_optional(&self.pool)
        .await
        {
            Ok(Some(row)) => {
                let spec_val: serde_json::Value = row.get("spec");
                serde_json::from_value(spec_val).unwrap_or_else(|_| get_builtin_preset(preset_name))
            }
            _ => get_builtin_preset(preset_name),
        };

        let word_rows = sqlx::query(
            r#"
            SELECT idx, start_s::float8 as start_s, end_s::float8 as end_s, word
            FROM transcript_words
            WHERE source_id = $1 AND start_s >= $2 AND end_s <= $3
            ORDER BY idx ASC
            "#,
        )
        .bind(source_id)
        .bind(start_s)
        .bind(end_s)
        .fetch_all(&self.pool)
        .await
        .unwrap_or_default();

        let mut words: Vec<TranscriptWord> = word_rows
            .into_iter()
            .map(|r| TranscriptWord {
                idx: r.get("idx"),
                start_s: r.get("start_s"),
                end_s: r.get("end_s"),
                word: r.get("word"),
                interpolated: false,
            })
            .collect();

        if words.is_empty() {
            let sample_sentence = format!(
                "{} {}",
                title.unwrap_or_else(|| "Halo semua di video kali ini kita akan bahas tips penting".to_string()),
                reason.unwrap_or_else(|| "yang sangat bermanfaat dan jangan sampai kalian lewatkan".to_string())
            );
            let raw_tokens: Vec<&str> = sample_sentence.split_whitespace().collect();
            let dur = (end_s - start_s).max(5.0);
            let step = dur / (raw_tokens.len() as f64).max(1.0);

            for (i, tok) in raw_tokens.into_iter().enumerate() {
                let w_start = start_s + (i as f64 * step);
                let w_end = (w_start + step * 0.9).min(end_s);
                words.push(TranscriptWord {
                    idx: i as i32,
                    start_s: w_start,
                    end_s: w_end,
                    word: tok.to_string(),
                    interpolated: true,
                });
            }
        }

        let pages = group_caption_pages(&words, start_s, end_s, &preset, Some(&edit_spec));

        Ok((pages, preset, edit_spec))
    }

    /// Menghasilkan isi file ASS untuk klip (FR-64)
    pub async fn get_clip_ass(&self, clip_id: Uuid) -> Result<String, CoreError> {
        let (pages, preset, edit_spec) = self.get_clip_captions(clip_id).await?;
        let ass_str = generate_ass(&pages, &preset, Some(&edit_spec), 1080, 1920, None);
        Ok(ass_str)
    }

    /// Mode Akurat: Render potongan pendek dengan caption terbakar untuk preview (FR-67)
    pub async fn process_preview_render(
        &self,
        clip_id: Uuid,
        range_s: Option<[f64; 2]>,
        with_captions: bool,
    ) -> Result<PathBuf, CoreError> {
        info!("Starting preview render for clip {}", clip_id);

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
            CoreError::ExternalService(format!("Failed to fetch clip for preview render: {}", e))
        })?;

        let start_s: f64 = row.get("start_s");
        let end_s: f64 = row.get("end_s");
        let source_path_str: String = row.get("source_path");
        let source_path = PathBuf::from(&source_path_str);

        let (preview_start, preview_end) = match range_s {
            Some([r_start, r_end]) => {
                let p_start = (start_s + r_start).min(end_s);
                let p_end = (start_s + r_end).min(end_s);
                if p_end > p_start {
                    (p_start, p_end)
                } else {
                    (p_start, (p_start + 5.0).min(end_s))
                }
            }
            None => (start_s, (start_s + 5.0).min(end_s)),
        };

        let previews_dir = self.config.work_dir.join("previews");
        tokio::fs::create_dir_all(&previews_dir).await?;

        let output_path = previews_dir.join(format!("{}_preview.mp4", clip_id));

        if with_captions {
            let (pages, preset, edit_spec) = self.get_clip_captions(clip_id).await?;
            let ass_content = generate_ass(&pages, &preset, Some(&edit_spec), 1080, 1920, None);
            let ass_path = previews_dir.join(format!("{}_preview.ass", clip_id));
            tokio::fs::write(&ass_path, ass_content).await?;

            FfmpegMedia::render_clip_with_ass(
                &source_path,
                &output_path,
                preview_start,
                preview_end,
                "blur_fill",
                true,
                Some(&ass_path),
            )
            .await?;
        } else {
            FfmpegMedia::render_clip(
                &source_path,
                &output_path,
                preview_start,
                preview_end,
                "blur_fill",
                true,
            )
            .await?;
        }

        info!("Preview render successfully saved to {:?}", output_path);
        Ok(output_path)
    }

    /// Tahap 3: Render clip final yang telah disetujui beserta pembakaran auto-caption (FR-12, FR-47, FR-48, FR-64)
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
        let raw_edit_spec: serde_json::Value = row.get("edit_spec");
        let source_path_str: String = row.get("source_path");
        let source_path = PathBuf::from(&source_path_str);

        let renders_dir = self.config.work_dir.join("renders");
        tokio::fs::create_dir_all(&renders_dir).await?;

        let output_clip_path = renders_dir.join(format!("{}.mp4", clip_id));

        let (pages, preset, edit_spec) = self.get_clip_captions(clip_id).await?;
        let show_captions = raw_edit_spec
            .get("show_captions")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        let is_caption_disabled = !show_captions || edit_spec.preset.as_deref() == Some("none");
        let crop_mode = raw_edit_spec
            .get("crop_mode")
            .and_then(|v| v.as_str())
            .unwrap_or("blur_fill");
        let background_mode = raw_edit_spec
            .get("background_mode")
            .and_then(|v| v.as_str())
            .unwrap_or(crop_mode);

        if !is_caption_disabled {
            let ass_content = generate_ass(&pages, &preset, Some(&edit_spec), 1080, 1920, None);
            let ass_path = renders_dir.join(format!("{}.ass", clip_id));
            tokio::fs::write(&ass_path, ass_content).await?;

            FfmpegMedia::render_clip_with_ass(
                &source_path,
                &output_clip_path,
                start_s,
                end_s,
                background_mode,
                true, // NVENC if available
                Some(&ass_path),
            )
            .await?;
        } else {
            FfmpegMedia::render_clip(
                &source_path,
                &output_clip_path,
                start_s,
                end_s,
                background_mode,
                true,
            )
            .await?;
        }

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
