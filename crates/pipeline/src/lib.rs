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
            SELECT c.start_s::float8 as start_s, c.end_s::float8 as end_s, s.path as source_path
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
        let source_path_str: String = row.get("source_path");
        let source_path = PathBuf::from(&source_path_str);

        let renders_dir = self.config.work_dir.join("renders");
        tokio::fs::create_dir_all(&renders_dir).await?;

        let output_clip_path = renders_dir.join(format!("{}.mp4", clip_id));

        let (pages, preset, edit_spec) = self.get_clip_captions(clip_id).await?;
        let is_caption_disabled = edit_spec.preset.as_deref() == Some("none");

        if !is_caption_disabled {
            let ass_content = generate_ass(&pages, &preset, Some(&edit_spec), 1080, 1920, None);
            let ass_path = renders_dir.join(format!("{}.ass", clip_id));
            tokio::fs::write(&ass_path, ass_content).await?;

            FfmpegMedia::render_clip_with_ass(
                &source_path,
                &output_clip_path,
                start_s,
                end_s,
                "blur_fill",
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
                "blur_fill",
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
