# AI Director V2 — Final Diff Review (main...experiment/ai-director-v2-gaming)

## 1. Commit Graph (main..experiment/ai-director-v2-gaming)
`
a177f84 feat(ai-director): add V2 Recommended/Reserve tiers and non-gameplay filter
3f7356a feat: add clip range extension, full-source preview, and live trim re-bake
e753805 fix(sidecar): handle faster-whisper word_timestamps IndexError per chunk
015de1b fix(pipeline): canonicalize audio_proxy path for Whisper sidecar
cd4fbda fix(pipeline): log Whisper sidecar errors and guard empty transcripts
95eb5b2 fix(ai-director): enforce post-finishing overlap guard and 90-180s gate
e9a1549 feat(ai-director): experimental v2 gaming selector (flag OFF by default)
abd5271 chore: pre-v2 ui, hardening, and prd v1.3 baseline
`

## 2. Full Diff Stat (main...experiment/ai-director-v2-gaming --stat)
`
 app/lib/core/models/source.dart                    |   34 +
 app/lib/core/motion/clip_edit_controller.dart      |    2 +
 app/lib/core/network/api_client.dart               |   27 +-
 app/lib/core/platform/file_saver_io.dart           |   22 +-
 app/lib/core/providers/clipforge_providers.dart    |  185 +-
 .../core/providers/studio_session_provider.dart    |   19 +-
 app/lib/core/widgets/clip_range_panel.dart         |  448 ++
 app/lib/core/widgets/clip_style_picker.dart        |  156 +-
 app/lib/core/widgets/clip_timeline.dart            | 1755 ++++---
 app/lib/core/widgets/floating_progress_chip.dart   |   53 +-
 .../core/widgets/motion_generation_progress.dart   |  148 +-
 app/lib/core/widgets/project_list_tile.dart        |   45 +-
 app/lib/core/widgets/studio_job_overlay.dart       |   34 +-
 app/lib/core/widgets/task_error_dialog.dart        |   73 +-
 .../analytics/screens/analytics_screen.dart        |   55 +
 app/lib/features/editor/screens/editor_screen.dart | 2851 ++++++-----
 app/lib/features/editor/widgets/export_dialog.dart |  192 +-
 app/lib/features/editor/widgets/media_panel.dart   |    1 +
 .../features/library/screens/library_screen.dart   |  514 +-
 app/lib/features/review/screens/review_screen.dart | 2022 +++++---
 .../features/schedule/screens/schedule_screen.dart |   28 +-
 .../screens/ai_director_settings_panel.dart        |   34 +-
 .../features/settings/screens/settings_screen.dart |  193 +-
 app/lib/features/studio/screens/studio_screen.dart | 1301 ++---
 app/test/clip_range_panel_test.dart                |   63 +
 app/test/dynamic_clip_count_test.dart              |  225 +
 app/test/global_ui_compliance_regression_test.dart |  401 ++
 app/test/phase6_ws_error_diagnostics_test.dart     |   39 +-
 app/test/phase_a_cancel_test.dart                  |  241 +
 app/test/phase_b_task_failure_report_test.dart     |  224 +
 app/test/phase_c_review_regression_test.dart       |  318 ++
 crates/api/src/ai.rs                               |  213 +-
 crates/api/src/lib.rs                              |  904 +++-
 crates/api/src/styles.rs                           |  440 +-
 crates/api/src/task_cancel.rs                      |  229 +
 crates/core/src/feature_flags.rs                   |    8 +
 crates/daemon/src/main.rs                          |   80 +-
 crates/db/build.rs                                 |    3 +
 crates/media/src/caption_build.rs                  |    4 +-
 crates/media/src/hw_profile.rs                     |   92 +-
 crates/media/src/lib.rs                            |  251 +-
 crates/media/src/resource_monitor.rs               |  256 +-
 crates/media/tests/visual_quality_test.rs          |  284 ++
 crates/motion/schemas/semantic_motion_plan.v2.json |    8 +
 crates/motion/src/style.rs                         |    2 +-
 crates/pipeline/src/lib.rs                         | 1296 +++--
 crates/queue/src/lib.rs                            |    7 +-
 crates/scoring/src/event_selector.rs               | 1151 +++++
 crates/scoring/src/lib.rs                          |  212 +-
 .../scoring/tests/event_selector_phase2a_test.rs   | 1751 +++++++
 crates/scoring/tests/prd_evaluation_test.rs        |    5 +-
 .../AI_DIRECTOR_V2_DOWNSTREAM_REAL_LLM_REPORT.md   |   94 +
 ..._DIRECTOR_V2_EXPERIMENTAL_INTEGRATION_REPORT.md |   78 +
 docs/performance/AI_DIRECTOR_V2_PHASE0_AUDIT.md    |  116 +
 .../AI_DIRECTOR_V2_PHASE1_DIAGNOSTIC_REPORT.md     |  136 +
 .../AI_DIRECTOR_V2_PHASE1_VERIFICATION.md          |  194 +
 .../AI_DIRECTOR_V2_PHASE2A2_DESIGN_VALIDATION.md   |  150 +
 ...V2_PHASE2A_EXPERIMENTAL_INTEGRATION_PROPOSAL.md |  210 +
 ...AI_DIRECTOR_V2_PHASE2A_IMPLEMENTATION_REPORT.md |  140 +
 ...IRECTOR_V2_PHASE2A_PREINTEGRATION_VALIDATION.md |   86 +
 .../AI_DIRECTOR_V2_PHASE2_IMPLEMENTATION_PLAN.md   |   66 +
 docs/performance/AI_DIRECTOR_V2_PREFLIGHT_AUDIT.md |   73 +
 ..._Director_v1.2_Focused_Additive_Optimization.md | 2080 ++++++++
 .../PRD_Clipper_Performance_Optimization_v1.3.md   | 5213 ++++++++++++++++++++
 docs/performance/hardware_benchmark_secondary.md   |   12 +
 docs/performance/live_e2e_runbook.md               |   34 +
 docs/performance/visual_quality_report.md          |   14 +
 .../20261126000001_incremental_clip_generation.sql |   26 +
 scripts/e2e_hardening_check.ps1                    |   49 +
 scripts/hardware_benchmark.ps1                     |   72 +
 sidecar/main.py                                    |   24 +-
 71 files changed, 23751 insertions(+), 4015 deletions(-)
`

## 3. crates/core/src/feature_flags.rs
`diff
diff --git a/crates/core/src/feature_flags.rs b/crates/core/src/feature_flags.rs
index f884cb2..e23fd95 100644
--- a/crates/core/src/feature_flags.rs
+++ b/crates/core/src/feature_flags.rs
@@ -11,6 +11,7 @@ pub struct FeatureFlags {
     pub matte_disk_cache: bool,
     pub resource_monitor: bool,
     pub rotating_logs: bool,
+    pub ai_director_v2: bool,
 }
 
 impl Default for FeatureFlags {
@@ -22,6 +23,7 @@ impl Default for FeatureFlags {
             matte_disk_cache: true,
             resource_monitor: true,
             rotating_logs: true,
+            ai_director_v2: false,
         }
     }
 }
@@ -51,6 +53,7 @@ impl FeatureFlags {
             matte_disk_cache: parse_bool_env(lookup("CLIPFORGE_FLAG_MATTE_DISK_CACHE"), d.matte_disk_cache),
             resource_monitor: parse_bool_env(lookup("CLIPFORGE_FLAG_RESOURCE_MONITOR"), d.resource_monitor),
             rotating_logs: parse_bool_env(lookup("CLIPFORGE_FLAG_ROTATING_LOGS"), d.rotating_logs),
+            ai_director_v2: parse_bool_env(lookup("CLIPFORGE_FLAG_AI_DIRECTOR_V2"), d.ai_director_v2),
         }
     }
 }
@@ -80,6 +83,11 @@ mod tests {
         assert!(flags.matte_disk_cache);
         assert!(flags.resource_monitor);
         assert!(flags.rotating_logs);
+        assert!(!flags.ai_director_v2);
+
+        let env_v2 = HashMap::from([("CLIPFORGE_FLAG_AI_DIRECTOR_V2", "true".to_string())]);
+        let flags_v2 = FeatureFlags::from_lookup(|k| env_v2.get(k).cloned());
+        assert!(flags_v2.ai_director_v2);
     }
 }
 
`

## 4. crates/scoring/src/lib.rs (V2 exports & helpers)
`diff
diff --git a/crates/scoring/src/lib.rs b/crates/scoring/src/lib.rs
index 0908a1c..56ddaf0 100644
--- a/crates/scoring/src/lib.rs
+++ b/crates/scoring/src/lib.rs
@@ -1,6 +1,7 @@
 use clipforge_core::{ClipSignals, Niche, TranscriptWord};
 use std::collections::{HashMap, HashSet};
 
+pub mod event_selector;
 pub mod niche;
 pub use niche::{
     build_windows, nearest_window_text, window_text, MediaFacts, NicheProfile, WindowStrategy,
`

## 5. sidecar/main.py
`diff
diff --git a/sidecar/main.py b/sidecar/main.py
index a1406b9..668f6a6 100644
--- a/sidecar/main.py
+++ b/sidecar/main.py
@@ -286,11 +286,18 @@ def transcribe(req: TranscribeRequest, background_tasks: BackgroundTasks):
                     chunk_arr = chunk_arr.astype(np.float32) / 32768.0
                     if len(chunk_arr) < 1600:
                         return []
-                    segs, _ = model.transcribe(chunk_arr, language=whisper_lang, word_timestamps=True)
+                    try:
+                        segs, _ = model.transcribe(chunk_arr, language=whisper_lang, word_timestamps=True)
+                        segs = list(segs)
+                    except IndexError:
+                        # faster-whisper word_timestamps alignment can fail on quiet/non-speech chunks;
+                        # fall back to segment-level timestamps for this chunk only so earlier chunks aren't lost.
+                        segs, _ = model.transcribe(chunk_arr, language=whisper_lang, word_timestamps=False)
+                        segs = list(segs)
                     res = []
                     for s in segs:
                         w_list = []
-                        if s.words:
+                        if getattr(s, "words", None):
                             for w in s.words:
                                 w_list.append({
                                     "word": w.word,
@@ -298,6 +305,19 @@ def transcribe(req: TranscribeRequest, background_tasks: BackgroundTasks):
                                     "end": round(w.end + offset_s, 3),
                                     "probability": getattr(w, "probability", 1.0),
                                 })
+                        elif s.text and s.text.strip():
+                            tokens = s.text.strip().split()
+                            dur = max(0.05, float(s.end) - float(s.start))
+                            step = dur / max(1, len(tokens))
+                            for i, tok in enumerate(tokens):
+                                ws = float(s.start) + i * step
+                                we = ws + step
+                                w_list.append({
+                                    "word": tok,
+                                    "start": round(ws + offset_s, 3),
+                                    "end": round(we + offset_s, 3),
+                                    "probability": 0.5,
+                                })
                         res.append({
                             "id": len(output_segments) + len(res),
                             "start": round(s.start + offset_s, 3),
`

## 6. crates/pipeline/src/lib.rs (bd5271..a177f84, -w)
`diff
diff --git a/crates/pipeline/src/lib.rs b/crates/pipeline/src/lib.rs
index 04b0446..d04166e 100644
--- a/crates/pipeline/src/lib.rs
+++ b/crates/pipeline/src/lib.rs
@@ -1003,6 +1003,161 @@ impl PipelineOrchestrator {
 
 
 
+    /// Experimental additive AI Director V2 selector for Gaming only (`CLIPFORGE_FLAG_AI_DIRECTOR_V2=true`).
+    /// Returns `None` on empty/error so the caller falls back cleanly to V1.
+    #[allow(clippy::too_many_arguments)]
+    async fn try_run_v2_gaming_selection(
+        &self,
+        main_job_id: Option<Uuid>,
+        llm: &OllamaLlm,
+        brief: &Brief,
+        all_words: &[TranscriptWord],
+        rms_profile: &[f32],
+        duration_s: f64,
+        min_duration: f64,
+        max_duration: f64,
+        needed_count: usize,
+        existing_refs: &[ExistingClipRef],
+        provenance_out: &mut Vec<((f64, f64), serde_json::Value)>,
+    ) -> Option<Vec<CandidateWindow>> {
+        let cfg = clipforge_scoring::event_selector::EventSelectorConfig::for_preset(
+            min_duration,
+            max_duration,
+        );
+        let (mut v2_cands, rej_build) =
+            clipforge_scoring::event_selector::build_v2_candidates(rms_profile, duration_s, &cfg);
+        if v2_cands.is_empty() {
+            warn!(
+                "AI Director V2 returned 0 Gaming candidates (rejected={}); falling back to V1",
+                rej_build.len()
+            );
+            return None;
+        }
+
+        // Filter out candidates overlapping existing incremental clips
+        v2_cands.retain(|c| {
+            !existing_refs.iter().any(|e| {
+                clipforge_scoring::calculate_overlap(e.start_s, e.end_s, c.start_s, c.end_s) > 0.35
+            })
+        });
+        if v2_cands.is_empty() {
+            warn!("AI Director V2 has 0 fresh non-duplicate candidates; falling back to V1");
+            return None;
+        }
+
+        let goal_multiplier = match brief.video_goal {
+            Goal::Viral => 1.25,
+            Goal::BestHighlights => 1.15,
+            Goal::Entertainment => 1.10,
+            Goal::Education => 1.05,
+        };
+        let brief_context = format!(
+            "Niche: {}. Video Goal: {}. Target Audience: {}. Custom Prompt: {}",
+            brief.niche.as_str(),
+            brief.video_goal.as_str(),
+            brief.target_audience,
+            brief.custom_prompt
+        );
+
+        let total_v2 = v2_cands.len().max(1);
+        for (i, c) in v2_cands.iter_mut().enumerate() {
+            let mut text = window_text(all_words, c.start_s, c.end_s);
+            if text.trim().is_empty() {
+                text = nearest_window_text(all_words, c.start_s, c.end_s, 12.0);
+            }
+            c.text = text;
+            if i % 4 == 0 {
+                self.set_progress(
+                    main_job_id,
+                    "analyze",
+                    0.40 + 0.35 * (i as f32 / total_v2 as f32),
+                    &format!("Evaluasi kandidat V2 {}/{}...", i + 1, total_v2),
+                )
+                .await;
+            }
+            if !c.text.trim().is_empty() {
+                if let Ok(eval) = llm
+                    .evaluate_window_text(&c.text, &brief_context, brief.language.as_str())
+                    .await
+                {
+                    c.text_hook = Some(eval.composite_text_hook_with_goal(goal_multiplier));
+                }
+            }
+        }
+
+        let res = clipforge_scoring::event_selector::select_v2_final_clips(
+            v2_cands,
+            duration_s,
+            needed_count,
+            &cfg,
+            0.40,
+        );
+        if res.selected.is_empty() {
+            warn!(
+                "AI Director V2 final selection returned 0 clips (rejected={}); falling back to V1",
+                res.rejected.len()
+            );
+            return None;
+        }
+
+        let texts: Vec<&str> = res.selected.iter().map(|c| c.text.as_str()).collect();
+        let recommended_cap = (needed_count / 2).max(4);
+        let tiered = clipforge_scoring::event_selector::assign_v2_tiers(&texts, recommended_cap);
+
+        info!(
+            "AI Director V2 Gaming active: selected={} rejected={} spike_override={} pairs>30%={} rec_cap={}",
+            res.selected.len(),
+            res.rejected.len(),
+            cfg.use_core_peak_spike_override,
+            res.metrics.pairs_over_30pct,
+            recommended_cap
+        );
+
+        let mut out = Vec::with_capacity(res.selected.len());
+        for t in tiered {
+            let c = &res.selected[t.clip_index];
+            let effective_score = if t.promo.suspected_non_gameplay {
+                (c.final_score - 0.50).max(0.01)
+            } else {
+                c.final_score
+            };
+            provenance_out.push((
+                (c.start_s, c.end_s),
+                serde_json::json!({
+                    "selector_version": "v2_phase2a_exp",
+                    "spike_override": cfg.use_core_peak_spike_override,
+                    "event_core_id": c.core.id,
+                    "core_start_s": c.core.core_start_s,
+                    "core_end_s": c.core.core_end_s,
+                    "peak_s": c.core.peak_s,
+                    "trimmed_for_overlap": c.trimmed_for_overlap,
+                    "normalized_signal_strength": c.normalized_signal_strength(),
+                    "tier": t.tier.as_str(),
+                    "suspected_non_gameplay": t.promo.suspected_non_gameplay,
+                    "promo_score": t.promo.promo_score,
+                    "promo_matches": t.promo.matched_phrases,
+                }),
+            ));
+            out.push(CandidateWindow {
+                start_s: c.start_s,
+                end_s: c.end_s,
+                signals: ClipSignals {
+                    audio_energy: Some(c.audio_energy),
+                    scene_motion: None,
+                    audio_event: None,
+                    visual_epic: None,
+                    text_hook: c.text_hook,
+                    speech_density: Some(c.speech_density),
+                    energy_spike: Some(c.energy_spike),
+                },
+                score: effective_score,
+                reason: format!("v2_event_core:{}", c.core.id),
+                text: c.text.clone(),
+            });
+        }
+        Some(out)
+    }
+
     /// Tahap 2: Transkripsi Whisper & Evaluasi Momen AI Sepanjang Video (PRD OPT-01 s/d OPT-13)
 
     pub async fn process_transcribe_and_analyze(
@@ -1101,48 +1256,47 @@ impl PipelineOrchestrator {
 
 
 
-        // Panggil sidecar Whisper dengan token dari config
-
+        // Panggil sidecar Whisper dengan token dari config (gunakan path absolut agar sidecar dengan CWD berbeda tetap menemukannya)
+        let abs_audio_proxy = std::fs::canonicalize(&audio_proxy)
+            .map(|p| p.to_string_lossy().trim_start_matches(r"\\?\").to_string())
+            .unwrap_or_else(|_| {
+                std::env::current_dir()
+                    .map(|d| d.join(&audio_proxy).to_string_lossy().to_string())
+                    .unwrap_or_else(|_| audio_proxy.to_string_lossy().to_string())
+            });
+        let transcribe_started_at = std::time::Instant::now();
         let transcribe_res = client
-
             .post(&sidecar_url)
-
             .header("X-Sidecar-Token", &self.config.sidecar_token)
-
             .json(&serde_json::json!({
-
-                "audio_path": audio_proxy.to_string_lossy().to_string(),
-
+                "audio_path": abs_audio_proxy,
                 "language": whisper_lang,
-
                 "model": "large-v3-turbo",
-
                 "compute_type": "int8",
-
                 "word_timestamps": true
-
             }))
-
             .send()
-
             .await;
 
-
-
         let mut transcription_succeeded = false;
 
-
-
-        if let Ok(res) = transcribe_res {
-
-            if let Ok(body) = res.json::<serde_json::Value>().await {
-
+        match transcribe_res {
+            Err(e) => {
+                error!("Whisper sidecar request failed ({}): {}", sidecar_url, e);
+            }
+            Ok(res) if !res.status().is_success() => {
+                let status = res.status();
+                let err_body = res.text().await.unwrap_or_default();
+                error!("Whisper sidecar HTTP error {} ({}): {}", status, sidecar_url, err_body);
+            }
+            Ok(res) => match res.json::<serde_json::Value>().await {
+                Err(e) => {
+                    error!("Whisper sidecar response JSON parse failed: {}", e);
+                }
+                Ok(body) => {
                     if let Some(job_id) = body.get("job_id").and_then(|v| v.as_str()) {
-
                         info!("Whisper job started with id: {}", job_id);
 
-
-
                         let mut sidecar_guard = ingest::SidecarJobGuard::new(client.clone(), &self.config.sidecar_url, &self.config.sidecar_token, job_id);
                         let poll_every = tokio::time::Duration::from_millis(1500);
                         let max_attempts = ((duration_s * 2.0).max(1800.0) / 1.5) as u32;
@@ -1160,7 +1314,11 @@ impl PipelineOrchestrator {
                                 .send()
                                 .await;
 
-                        if let Ok(chk) = chk_res {
+                            match chk_res {
+                                Err(e) => {
+                                    warn!("Whisper poll failed for job {}: {}", job_id, e);
+                                }
+                                Ok(chk) => {
                                     if chk.status() == reqwest::StatusCode::NOT_FOUND {
                                         sidecar_guard.disarm();
                                         warn!("Whisper job {} not found on sidecar (404), aborting poll", job_id);
@@ -1191,108 +1349,66 @@ impl PipelineOrchestrator {
                                         }
 
                                         if status == "done" {
-
                                             let dev_str = data.get("result").and_then(|r| r.get("device")).and_then(|v| v.as_str()).unwrap_or("cuda").to_uppercase();
-                                    info!("Transcription job {} finished successfully on device: {}", job_id, dev_str);
-
-
+                                            info!("Transcription job {} finished on device: {} in {:.2}s", job_id, dev_str, transcribe_started_at.elapsed().as_secs_f64());
 
+                                            let mut w_idx = 0;
                                             if let Some(segments) = data
-
                                                 .get("result")
-
                                                 .and_then(|r| r.get("segments"))
-
                                                 .and_then(|s| s.as_array())
-
                                             {
-
-                                        let mut w_idx = 0;
-
                                                 for seg in segments {
-
                                                     if let Some(words) = seg.get("words").and_then(|w| w.as_array()) {
-
                                                         for w in words {
-
                                                             let word_text = w.get("word").and_then(|v| v.as_str()).unwrap_or("").trim();
-
                                                             let w_start = w.get("start").and_then(|v| v.as_f64()).unwrap_or(0.0);
-
                                                             let w_end = w.get("end").and_then(|v| v.as_f64()).unwrap_or(w_start + 0.25);
-
                                                             if !word_text.is_empty() {
-
                                                                 sqlx::query(
-
                                                                     r#"
-
                                                                     INSERT INTO transcript_words (source_id, idx, start_s, end_s, word)
-
                                                                     VALUES ($1, $2, $3::numeric, $4::numeric, $5)
-
                                                                     ON CONFLICT (source_id, idx) DO UPDATE
-
                                                                     SET start_s = EXCLUDED.start_s, end_s = EXCLUDED.end_s, word = EXCLUDED.word
-
                                                                     "#
-
                                                                 )
-
                                                                 .bind(source_id)
-
                                                                 .bind(w_idx)
-
                                                                 .bind(w_start)
-
                                                                 .bind(w_end)
-
                                                                 .bind(word_text)
-
                                                                 .execute(&self.pool)
-
                                                                 .await
-
                                                                 .map_err(|e| CoreError::ExternalService(format!("Failed to save word: {}", e)))?;
-
                                                                 w_idx += 1;
-
                                                             }
-
                                                         }
-
                                                     }
-
                                                 }
-
-                                        info!("Saved {} transcript words to database", w_idx);
-
                                             }
 
+                                            info!("Saved {} transcript words to database in {:.2}s", w_idx, transcribe_started_at.elapsed().as_secs_f64());
+                                            if w_idx > 0 {
                                                 transcription_succeeded = true;
-
+                                            } else {
+                                                warn!("Whisper transcription returned 0 words (empty transcript) on device {}", dev_str);
+                                            }
                                             break;
-
                                         } else if status == "failed" {
-
                                             let err_msg = data.get("error").and_then(|v| v.as_str()).unwrap_or("Sidecar job failed");
-
                                             warn!("Whisper transcription failed: {}", err_msg);
-
                                             break;
-
                                         }
-
                                     }
-
                                 }
-
                             }
-
                         }
-
+                    } else {
+                        error!("Whisper sidecar response missing job_id: {}", body);
+                    }
+                }
             }
-
         }
 
 
@@ -1696,6 +1812,32 @@ impl PipelineOrchestrator {
         }
         let is_best_highlights = brief.video_goal == Goal::BestHighlights;
         let llm = OllamaLlm::new(&self.config.ollama_url, &self.config.ollama_model);
+        let use_v2_gaming = clipforge_core::feature_flags().ai_director_v2
+            && brief.niche == clipforge_core::Niche::Gaming
+            && brief.duration_preset == clipforge_core::DurationPreset::S90_180;
+        let mut v2_provenance: Vec<((f64, f64), serde_json::Value)> = Vec::new();
+        let v2_selected_clips = if use_v2_gaming {
+            self.try_run_v2_gaming_selection(
+                main_job_id,
+                &llm,
+                &brief,
+                &all_words,
+                &rms_profile,
+                duration_s,
+                min_duration,
+                max_duration,
+                needed_count,
+                &existing_refs,
+                &mut v2_provenance,
+            )
+            .await
+        } else {
+            None
+        };
+
+        let selected_clips = if let Some(v2_clips) = v2_selected_clips {
+            v2_clips
+        } else {
         let facts = MediaFacts {
             duration_s,
             words: &all_words,
@@ -1926,6 +2068,8 @@ impl PipelineOrchestrator {
             min_gap,
             0.32,
         );
+        selected_clips
+        };
 
         self.log_step(
             main_job_id,
@@ -1944,10 +2088,45 @@ impl PipelineOrchestrator {
         let mut inserted_count = 0usize;
         let total_after = existing_count + selected_clips.len();
         let niche_label = brief.niche.as_str();
+        let mut v2_accepted_finished: Vec<(f64, f64)> = Vec::new();
 
         for (idx, clip) in selected_clips.iter().enumerate() {
             let ordinal = existing_count + idx + 1;
-            let (finished_start, finished_end) = apply_finishing_margins(clip.start_s, clip.end_s, duration_s);
+            let (raw_fin_start, raw_fin_end) = apply_finishing_margins(clip.start_s, clip.end_s, duration_s);
+            let matched_prov = v2_provenance
+                .iter()
+                .find(|((s, e), _)| (*s - clip.start_s).abs() < 1e-3 && (*e - clip.end_s).abs() < 1e-3)
+                .map(|(_, p)| p);
+            let (finished_start, finished_end) = if let Some(prov) = matched_prov {
+                let cs = prov.get("core_start_s").and_then(|v| v.as_f64()).unwrap_or(clip.start_s);
+                let ce = prov.get("core_end_s").and_then(|v| v.as_f64()).unwrap_or(clip.end_s);
+                match clipforge_scoring::event_selector::enforce_post_finishing_overlap_guard(
+                    raw_fin_start,
+                    raw_fin_end,
+                    clip.start_s,
+                    clip.end_s,
+                    cs,
+                    ce,
+                    min_duration,
+                    max_duration,
+                    &v2_accepted_finished,
+                    0.30,
+                ) {
+                    Some(bounds) => {
+                        v2_accepted_finished.push(bounds);
+                        bounds
+                    }
+                    None => {
+                        warn!(
+                            "Post-finishing V2 overlap/invariant guard skipped clip [{:.2}, {:.2}]",
+                            raw_fin_start, raw_fin_end
+                        );
+                        continue;
+                    }
+                }
+            } else {
+                (raw_fin_start, raw_fin_end)
+            };
 
             let clip_text = if !clip.text.trim().is_empty() {
                 clip.text.clone()
@@ -2049,6 +2228,18 @@ impl PipelineOrchestrator {
             if let Some(hh) = &meta.hook_headline {
                 features.extra.insert("hook_headline".to_string(), serde_json::json!(hh));
             }
+            if let Some((_, prov)) = v2_provenance
+                .iter()
+                .find(|((s, e), _)| (*s - clip.start_s).abs() < 1e-3 && (*e - clip.end_s).abs() < 1e-3)
+            {
+                if let Some(tier) = prov.get("tier") {
+                    features.extra.insert("tier".to_string(), tier.clone());
+                }
+                if let Some(sng) = prov.get("suspected_non_gameplay") {
+                    features.extra.insert("suspected_non_gameplay".to_string(), sng.clone());
+                }
+                features.extra.insert("ai_director_provenance".to_string(), prov.clone());
+            }
             let features_val = serde_json::to_value(&features).unwrap_or_default();
 
             let edit_spec = serde_json::json!({
`
