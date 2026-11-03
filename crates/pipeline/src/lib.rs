use clipforge_core::{
    AppConfig, Brief, ClipFeatures, ClipSignals, CoreError, Goal,
};
use clipforge_db::DbPool;
use clipforge_llm::{Llm, OllamaLlm};
use clipforge_media::caption::{
    CaptionEditSpec, CaptionPage, CaptionPresetSpec, TranscriptWord, generate_ass,
    get_builtin_preset, group_caption_pages,
};
use clipforge_media::FfmpegMedia;
use clipforge_queue::JobQueue;
use clipforge_scoring::{
    CandidateWindow, SignalWeights, compute_composite_score_with_weights,
    select_final_clips, snap_to_sentence_boundaries,
};
use sqlx::Row;
use std::path::{Path, PathBuf};
use tracing::{info, warn};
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
                let mut found = None;
                if let Ok(mut entries) = tokio::fs::read_dir(&downloads_dir).await {
                    while let Ok(Some(entry)) = entries.next_entry().await {
                        let name = entry.file_name().to_string_lossy().to_string();
                        if name.starts_with(&source_id.to_string()) && !name.ends_with(".part") {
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
            "Audio proxy mono 16kHz siap untuk Whisper. Memulai render proxy video...",
        ).await;

        // 2. Buat proxy video untuk pratinjau & thumbnail
        FfmpegMedia::generate_proxy_video(&input_path, &video_proxy).await?;

        self.log_step(
            job_id,
            "ingest",
            0.50,
            "Proxy Video Siap",
            "Proxy video berhasil dibuat. Mengukur durasi video nyata...",
        ).await;

        // 3. Probe durasi video nyata via ffprobe
        let probed_duration = FfmpegMedia::probe_duration(&input_path).await?;
        if probed_duration <= 0.0 {
            return Err(CoreError::Validation("Durasi video tidak valid atau 0 detik".into()));
        }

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

        info!("Ingest completed for source {}. Starting transcribe & analyze...", source_id);

        self.process_transcribe_and_analyze(source_id, &audio_proxy, job_id).await?;

        Ok(())
    }

    /// Tahap 2: Transkripsi Whisper & Evaluasi Momen AI Sepanjang Video (PRD OPT-01 s/d OPT-08)
    pub async fn process_transcribe_and_analyze(
        &self,
        source_id: Uuid,
        audio_proxy: &Path,
        main_job_id: Option<Uuid>,
    ) -> Result<(), CoreError> {
        info!("Starting AI transcribe and analysis for source {}", source_id);

        // Ambil data source & brief options
        let source_row = sqlx::query(
            "SELECT duration_s::float8 as duration_s, proxy_video_path, path, options FROM sources WHERE id = $1"
        )
        .bind(source_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| CoreError::ExternalService(format!("Failed to fetch source: {}", e)))?;

        let duration_s: f64 = source_row.get::<Option<f64>, _>("duration_s").unwrap_or(0.0);
        if duration_s <= 0.0 {
            return Err(CoreError::Validation("Durasi video tidak diketahui".into()));
        }

        let raw_options: serde_json::Value = source_row.get("options");
        let brief = Brief::from_options(&raw_options)?;

        self.log_step(
            main_job_id,
            "transcribe",
            0.55,
            "Mentranskripsi Audio AI (Whisper)",
            &format!(
                "Faster-Whisper CUDA sedang mentranskripsi audio (bahasa: {})...",
                brief.language.as_str()
            ),
        ).await;

        let client = reqwest::Client::new();
        let sidecar_url = format!("{}/v1/transcribe", self.config.sidecar_url.trim_end_matches('/'));

        // Panggil sidecar Whisper dengan token dari config
        let transcribe_res = client
            .post(&sidecar_url)
            .header("X-Sidecar-Token", &self.config.sidecar_token)
            .json(&serde_json::json!({
                "audio_path": audio_proxy.to_string_lossy().to_string(),
                "language": brief.language.as_str(),
                "model": "large-v3-turbo",
                "compute_type": "int8",
                "word_timestamps": true
            }))
            .send()
            .await;

        let mut transcription_succeeded = false;

        if let Ok(res) = transcribe_res {
            if let Ok(body) = res.json::<serde_json::Value>().await {
                if let Some(job_id) = body.get("job_id").and_then(|v| v.as_str()) {
                    info!("Whisper job started with id: {}", job_id);

                    // Polling dinamis dengan backoff (PRD OPT-05)
                    let mut delay_secs = 2u64;
                    let mut attempts = 0;
                    let max_attempts = 300; // Hingga 15-20 menit untuk video panjang

                    while attempts < max_attempts {
                        tokio::time::sleep(tokio::time::Duration::from_secs(delay_secs)).await;
                        attempts += 1;
                        if delay_secs < 8 {
                            delay_secs += 1;
                        }

                        let check_url = format!(
                            "{}/v1/jobs/{}",
                            self.config.sidecar_url.trim_end_matches('/'),
                            job_id
                        );
                        let chk_res = client
                            .get(&check_url)
                            .header("X-Sidecar-Token", &self.config.sidecar_token)
                            .send()
                            .await;

                        if let Ok(chk) = chk_res {
                            if let Ok(data) = chk.json::<serde_json::Value>().await {
                                let status = data.get("status").and_then(|v| v.as_str()).unwrap_or("");
                                if status == "done" {
                                    info!("Transcription job {} finished successfully", job_id);

                                    // Simpan kata berwaktu ke transcript_words dengan query terverifikasi
                                    if let Some(segments) = data
                                        .get("result")
                                        .and_then(|r| r.get("segments"))
                                        .and_then(|s| s.as_array())
                                    {
                                        let mut w_idx = 0;
                                        for seg in segments {
                                            if let Some(words) = seg.get("words").and_then(|w| w.as_array()) {
                                                for w in words {
                                                    let word_text = w.get("word").and_then(|v| v.as_str()).unwrap_or("").trim();
                                                    let w_start = w.get("start").and_then(|v| v.as_f64()).unwrap_or(0.0);
                                                    let w_end = w.get("end").and_then(|v| v.as_f64()).unwrap_or(w_start + 0.25);
                                                    if !word_text.is_empty() {
                                                        sqlx::query(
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
                                                        .await
                                                        .map_err(|e| CoreError::ExternalService(format!("Failed to save word: {}", e)))?;
                                                        w_idx += 1;
                                                    }
                                                }
                                            }
                                        }
                                        info!("Saved {} transcript words to database", w_idx);
                                    }
                                    transcription_succeeded = true;
                                    break;
                                } else if status == "failed" {
                                    let err_msg = data.get("error").and_then(|v| v.as_str()).unwrap_or("Sidecar job failed");
                                    warn!("Whisper transcription failed: {}", err_msg);
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }

        if !transcription_succeeded {
            warn!("Transkripsi audio tidak berhasil diselesaikan dari sidecar. Mengecek kata yang ada di database...");
        }

        // Ambil semua transcript words dari DB
        let word_rows = sqlx::query(
            r#"
            SELECT idx, start_s::float8 as start_s, end_s::float8 as end_s, word
            FROM transcript_words
            WHERE source_id = $1
            ORDER BY idx ASC
            "#
        )
        .bind(source_id)
        .fetch_all(&self.pool)
        .await
        .unwrap_or_default();

        let all_words: Vec<TranscriptWord> = word_rows
            .into_iter()
            .map(|r| TranscriptWord {
                                idx: r.get("idx"),
                start_s: r.get("start_s"),
                end_s: r.get("end_s"),
                word: r.get("word"),
                interpolated: false,
            })
            .collect();

        self.log_step(
            main_job_id,
            "transcribe",
            0.70,
            "Transkripsi Siap",
            &format!("Memuat {} kata transkrip. Menganalisis profil energi audio...", all_words.len()),
        ).await;

        // Ekstraksi profil energi audio RMS (PRD OPT-02)
        let rms_profile = FfmpegMedia::extract_audio_rms_profile(audio_proxy, 1.0)
            .await
            .unwrap_or_default();
        let max_rms = rms_profile
            .iter()
            .copied()
            .fold(0.0001f32, |a, b| a.max(b));

        self.log_step(
            main_job_id,
            "scoring",
            0.75,
            "Pemindaian Momen Seluruh Video",
            &format!(
                "Membangun kandidat momen epik di seluruh durasi video ({:.0} detik)...",
                duration_s
            ),
        ).await;

        // Bangun window kandidat di SEPANJANG seluruh durasi video (PRD OPT-01)
        let (min_duration, max_duration) = brief.duration_preset.min_max_duration();
        let target_len = ((min_duration + max_duration) / 2.0).clamp(15.0, duration_s);
        let stride = (target_len * 0.40).clamp(5.0, 30.0);

        let mut candidate_windows = Vec::new();
        let weights = SignalWeights::for_niche(brief.niche);

        let mut t = 0.0f64;
        while t + min_duration <= duration_s {
            let mut w_start = t;
            let mut w_end = (t + target_len).min(duration_s);

            // Snap ke batas kalimat jika ada kata transkrip
            if !all_words.is_empty() {
                let (snapped_start, snapped_end) = snap_to_sentence_boundaries(
                    w_start,
                    w_end,
                    &all_words,
                    min_duration,
                    max_duration,
                );
                w_start = snapped_start;
                w_end = snapped_end;
            }

            let dur = w_end - w_start;
            if dur >= min_duration {
                // Hitung sinyal nyata (PRD OPT-02)
                let words_in_window: Vec<&TranscriptWord> = all_words
                    .iter()
                    .filter(|w| w.end_s > w_start && w.start_s < w_end)
                    .collect();

                let speech_density = (words_in_window.len() as f32 / dur as f32 / 3.5).clamp(0.0, 1.0);

                // Audio energy dari profil RMS
                let audio_energy = if !rms_profile.is_empty() {
                    let idx_start = (w_start as usize).min(rms_profile.len().saturating_sub(1));
                    let idx_end = (w_end as usize).min(rms_profile.len());
                    let slice = &rms_profile[idx_start..idx_end.max(idx_start + 1)];
                    let avg_rms = slice.iter().sum::<f32>() / slice.len() as f32;
                    (avg_rms / max_rms).clamp(0.0, 1.0)
                } else {
                    0.5
                };

                // Lonjakan energi (energy spike) terhadap baseline lokal
                let energy_spike = if !rms_profile.is_empty() {
                    let local_start = ((w_start - 30.0).max(0.0) as usize).min(rms_profile.len());
                    let local_end = ((w_end + 30.0) as usize).min(rms_profile.len());
                    let local_slice = &rms_profile[local_start..local_end.max(local_start + 1)];
                    let local_avg = local_slice.iter().sum::<f32>() / local_slice.len() as f32;
                    ((audio_energy - (local_avg / max_rms)).max(0.0) * 2.0).clamp(0.0, 1.0)
                } else {
                    0.0
                };

                // Saring window minim kata jika niche berfokus pada percakapan
                if brief.niche.is_speech_centric() && words_in_window.len() < 5 && !all_words.is_empty() {
                    t += stride;
                    continue;
                }

                let signals = ClipSignals {
                    audio_energy: Some(audio_energy),
                    scene_motion: None,
                    audio_event: None,
                    visual_epic: None,
                    text_hook: None,
                    speech_density: Some(speech_density),
                    energy_spike: Some(energy_spike),
                };

                let pre_score = compute_composite_score_with_weights(&signals, &weights.pre_llm_weights());

                let window_text = if !words_in_window.is_empty() {
                    words_in_window.iter().map(|w| w.word.as_str()).collect::<Vec<_>>().join(" ")
                } else {
                    String::new()
                };

                candidate_windows.push((
                    CandidateWindow {
                        start_s: w_start,
                        end_s: w_end,
                        signals,
                        score: pre_score,
                        reason: String::new(),
                    },
                    window_text,
                ));
            }

            t += stride;
        }

        info!("Total candidate windows generated across video: {}", candidate_windows.len());

        // Ambil shortlist NMS untuk evaluasi LLM (k1)
        let k1 = (brief.clip_count as usize * 3).clamp(8, 40);
        let mut sorted_for_shortlist = candidate_windows;
        sorted_for_shortlist.sort_by(|a, b| b.0.score.total_cmp(&a.0.score));

        let mut shortlist = Vec::new();
        for (cand, text) in sorted_for_shortlist {
            let overlaps = shortlist.iter().any(|(s, _): &(CandidateWindow, String)| {
                clipforge_scoring::calculate_overlap(s.start_s, s.end_s, cand.start_s, cand.end_s) > 0.45
            });
            if !overlaps {
                shortlist.push((cand, text));
                if shortlist.len() >= k1 {
                    break;
                }
            }
        }

        self.log_step(
            main_job_id,
            "scoring",
            0.82,
            "Evaluasi AI Hook (Ollama LLM)",
            &format!(
                "Ollama {} sedang menganalisis transkrip ucapan pada {} kandidat momen terbaik...",
                self.config.ollama_model,
                shortlist.len()
            ),
        ).await;

        let llm = OllamaLlm::new(&self.config.ollama_url, &self.config.ollama_model);
        let goal_multiplier = match brief.video_goal {
            Goal::Viral => 1.25,
            Goal::BestHighlights => 1.15,
            Goal::Entertainment => 1.10,
            Goal::Education => 1.05,
        };

        let brief_context = format!(
            "Niche: {}. Video Goal: {}. Target Audience: {}. Custom Prompt: {}",
            brief.niche.as_str(),
            brief.video_goal.as_str(),
            brief.target_audience,
            brief.custom_prompt
        );

        let mut evaluated_windows = Vec::new();

        for (mut cand, text) in shortlist {
            if !text.trim().is_empty() {
                match llm
                    .evaluate_window_text(&text, &brief_context, brief.language.as_str())
                    .await
                {
                    Ok(eval) => {
                        let tx_score = eval.composite_text_hook_with_goal(goal_multiplier);
                        cand.signals.text_hook = Some(tx_score);
                        cand.reason = eval.reason;
                    }
                    Err(e) => {
                        warn!("LLM evaluation failed for window [{:.1}-{:.1}]: {}. Storing without fake fallback.", cand.start_s, cand.end_s, e);
                        cand.signals.text_hook = None;
                        cand.reason = "Momen terdeteksi dari lonjakan energi audio dan kepadatan bicara".to_string();
                    }
                }
            } else {
                cand.signals.text_hook = None;
                cand.reason = "Momen aksi audio-visual epik".to_string();
            }

            // Hitung skor akhir dengan sinyal yang benar-benar tersedia (PRD OPT-07 & S1)
            cand.score = compute_composite_score_with_weights(&cand.signals, &weights);
            evaluated_windows.push((cand, text));
        }

        // Seleksi akhir dengan minimum gap & ambang skor (PRD OPT-08)
        let candidates_only: Vec<CandidateWindow> = evaluated_windows.iter().map(|(c, _)| c.clone()).collect();
        let selected_clips = select_final_clips(
            candidates_only,
            brief.clip_count as usize,
            45.0, // min_gap_s: 45 detik agar sebarannya luas
            0.35, // score_threshold
        );

        self.log_step(
            main_job_id,
            "scoring",
            0.92,
            "Menghasilkan Metadata Klip",
            &format!("Membuat judul cerdas untuk {} klip terpilih...", selected_clips.len()),
        ).await;

        for (idx, clip) in selected_clips.iter().enumerate() {
            // Ambil teks transkrip nyata untuk klip ini
            let clip_text: String = all_words
                .iter()
                .filter(|w| w.end_s > clip.start_s && w.start_s < clip.end_s)
                .map(|w| w.word.as_str())
                .collect::<Vec<_>>()
                .join(" ");

            let meta = if !clip_text.trim().is_empty() {
                llm.generate_metadata(&clip_text, brief.language.as_str(), "youtube", 75)
                    .await
                    .unwrap_or_else(|_| {
                        let sample_title = clip_text
                            .split_whitespace()
                            .take(6)
                            .collect::<Vec<_>>()
                            .join(" ");
                        let clean_title = if sample_title.is_empty() {
                            format!("Klip Momen #{}", idx + 1)
                        } else {
                            sample_title
                        };
                        clipforge_llm::ClipMetadata {
                            title: clean_title,
                            description: format!("Sorotan pilihan ClipForge AI:\n\"{}\"", clip_text),
                            hashtags: vec!["#Shorts".to_string(), "#ClipForge".to_string()],
                            hook_headline: Some("JANGAN SKIP!".to_string()),
                        }
                    })
            } else {
                clipforge_llm::ClipMetadata {
                    title: format!("Momen Epik #{}: {:.0}s - {:.0}s", idx + 1, clip.start_s, clip.end_s),
                    description: "Sorotan aksi video pilihan ClipForge AI".to_string(),
                    hashtags: vec!["#Shorts".to_string(), "#ClipForge".to_string()],
                    hook_headline: Some("WAJIB LIHAT!".to_string()),
                }
            };

            let mut features = ClipFeatures::default();
            features.signals = clip.signals.clone();
            if let Some(hh) = &meta.hook_headline {
                features.extra.insert("hook_headline".to_string(), serde_json::json!(hh));
            }
            let features_val = serde_json::to_value(&features).unwrap_or_default();

            // Simpan edit_spec dengan pilihan mode crop dan aspek rasio dari Brief (PRD P5)
            let edit_spec = serde_json::json!({
                "crop_mode": brief.crop_mode.as_str(),
                "aspect_ratio": brief.aspect_ratio.as_str(),
                "hook_headline": meta.hook_headline,
                "captions": {
                    "preset": "futuristic",
                    "active_word_color": "#FFE600",
                    "words_per_page": 3,
                    "position_y": 0.72,
                    "uppercase": true,
                    "animation": "pop",
                    "overrides": []
                }
            });

            sqlx::query(
                r#"
                INSERT INTO clips (
                    source_id, start_s, end_s, score, features, reason, title, description, hashtags, state, edit_spec, created_at
                )
                VALUES ($1, $2::numeric, $3::numeric, $4, $5, $6, $7, $8, $9, 'candidate', $10, now())
                "#,
            )
            .bind(source_id)
            .bind(clip.start_s)
            .bind(clip.end_s)
            .bind(clip.score)
            .bind(features_val)
            .bind(&clip.reason)
            .bind(&meta.title)
            .bind(&meta.description)
            .bind(&meta.hashtags)
            .bind(edit_spec)
            .execute(&self.pool)
            .await
            .map_err(|e| CoreError::ExternalService(format!("Failed to insert clip: {}", e)))?;
        }

        // Bebaskan VRAM Ollama segera (PRD L8)
        let _ = llm.unload_model().await;

        // Tandai status source ke ready
        sqlx::query("UPDATE sources SET status = 'ready' WHERE id = $1")
            .bind(source_id)
            .execute(&self.pool)
            .await
            .map_err(|e| CoreError::ExternalService(format!("Failed to update source status: {}", e)))?;

        self.log_step(
            main_job_id,
            "done",
            1.0,
            "Pipeline Selesai",
            &format!(
                "Berhasil memilih {} momen epik dari seluruh durasi video!",
                selected_clips.len()
            ),
        ).await;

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

        // Filter kata yang bertumpang tindih dengan klip (PRD P6)
        let word_rows = sqlx::query(
            r#"
            SELECT idx, start_s::float8 as start_s, end_s::float8 as end_s, word
            FROM transcript_words
            WHERE source_id = $1 AND end_s > $2 AND start_s < $3
            ORDER BY idx ASC
            "#,
        )
        .bind(source_id)
        .bind(start_s)
        .bind(end_s)
        .fetch_all(&self.pool)
        .await
        .unwrap_or_default();

        let words: Vec<TranscriptWord> = word_rows
            .into_iter()
            .map(|r| TranscriptWord {
                                idx: r.get("idx"),
                start_s: r.get("start_s"),
                end_s: r.get("end_s"),
                word: r.get("word"),
                interpolated: false,
            })
            .collect();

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
            SELECT c.start_s::float8 as start_s, c.end_s::float8 as end_s, c.edit_spec, s.path as source_path, s.proxy_video_path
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
        let proxy_video_path_str: Option<String> = row.get("proxy_video_path");
        let raw_edit_spec: serde_json::Value = row.get("edit_spec");

        let crop_mode = raw_edit_spec
            .get("crop_mode")
            .and_then(|v| v.as_str())
            .unwrap_or("blur_fill");

        // Utamakan proxy jika ada agar preview render sangat cepat
        let source_path = if let Some(p) = proxy_video_path_str.map(PathBuf::from) {
            if p.exists() {
                p
            } else {
                PathBuf::from(&source_path_str)
            }
        } else {
            PathBuf::from(&source_path_str)
        };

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
                crop_mode,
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
                crop_mode,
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
                true,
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
