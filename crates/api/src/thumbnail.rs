use crate::{ApiError, AppState};
use axum::extract::{Path, Query, State};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::Utc;
use clipforge_core::CoreError;
use clipforge_media::MediaPriority;
use clipforge_thumbnail::{
    build_signature, builtin_templates, evaluate_similarity, extract_candidate_frames_batched,
    extract_single_frame_at_ms, find_template, generate_hook_suggestions, plan_candidate_timestamps,
    probe_video_duration_ms, render_thumbnail_document, resolve_fonts_dir,
    resolve_template_to_document, validate_document, BrandKit, CandidateFrame, ExportMetadata,
    ExportThumbnailRequest, ExportThumbnailResult, GenerateThumbnailRequest,
    GenerateThumbnailResponse, HookSuggestionRequest, SaveThumbnailDocumentRequest,
    SaveThumbnailDocumentResponse, StorageError, ThumbnailErrorPayload,
    ThumbnailJobResultsResponse, ThumbnailJobStage, ThumbnailJobStatus, ThumbnailStorage,
    ThumbnailTemplate, ThumbnailVariant, MAX_CANDIDATE_COUNT,
};
use serde::Deserialize;
use sqlx::Row;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use uuid::Uuid;

#[derive(Default)]
struct ThumbnailJobStore {
    jobs: HashMap<String, ThumbnailJobStatus>,
    results: HashMap<String, ThumbnailJobResultsResponse>,
    exports: HashMap<String, ExportThumbnailResult>,
}

fn job_store() -> &'static Mutex<ThumbnailJobStore> {
    static STORE: OnceLock<Mutex<ThumbnailJobStore>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(ThumbnailJobStore::default()))
}

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/v1/thumbnail/templates", get(list_templates_handler).post(save_template_handler))
        .route("/api/v1/thumbnail/jobs", post(start_generation_handler))
        .route("/api/v1/thumbnail/jobs/{job_id}", get(get_job_status_handler))
        .route("/api/v1/thumbnail/jobs/{job_id}/results", get(get_job_results_handler))
        .route("/api/v1/thumbnail/jobs/{job_id}/cancel", post(cancel_job_handler))
        .route("/api/v1/thumbnail/hooks", post(suggest_hooks_handler))
        .route("/api/v1/thumbnail/frames/manual", post(extract_manual_frame_handler))
        .route(
            "/api/v1/projects/{project_id}/thumbnail",
            get(get_project_thumbnail_handler).put(save_project_thumbnail_handler),
        )
        .route(
            "/api/v1/projects/{project_id}/thumbnail/brand-kit",
            put(save_brand_kit_handler),
        )
        .route("/api/v1/thumbnail/exports", post(export_thumbnail_handler))
        .route("/api/v1/thumbnail/exports/{export_id}", get(get_export_handler))
}

#[derive(Deserialize)]
struct TemplateListQuery {
    project_id: Option<String>,
    category: Option<String>,
}

async fn list_templates_handler(
    State(state): State<Arc<AppState>>,
    Query(q): Query<TemplateListQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let mut all = builtin_templates();
    if let Some(pid) = q.project_id.as_deref() {
        let storage = ThumbnailStorage::new(&state.config.work_dir);
        if let Ok(manifest) = storage.load_manifest(pid).await {
            all.extend(manifest.custom_templates);
        }
    }
    if let Some(cat) = q.category.as_deref()
        && !cat.is_empty()
        && cat != "all"
    {
        all.retain(|t| t.category.eq_ignore_ascii_case(cat));
    }
    Ok(Json(serde_json::json!({
        "templates": all,
        "categories": ["gaming", "storytelling", "commentary", "podcast", "clean_pro"],
    })))
}

#[derive(Deserialize)]
struct SaveTemplateBody {
    project_id: String,
    template: ThumbnailTemplate,
}

async fn save_template_handler(
    State(state): State<Arc<AppState>>,
    Json(body): Json<SaveTemplateBody>,
) -> Result<Json<ThumbnailTemplate>, ApiError> {
    let storage = ThumbnailStorage::new(&state.config.work_dir);
    let saved = storage
        .save_custom_template(&body.project_id, body.template)
        .await
        .map_err(map_storage_err)?;
    Ok(Json(saved))
}

async fn start_generation_handler(
    State(state): State<Arc<AppState>>,
    Json(req): Json<GenerateThumbnailRequest>,
) -> Result<Json<GenerateThumbnailResponse>, ApiError> {
    if req.project_id.trim().is_empty() || req.source_id.trim().is_empty() {
        return Err(CoreError::Validation("project_id and source_id are required".into()).into());
    }

    let source_uuid = Uuid::parse_str(&req.source_id)
        .map_err(|_| CoreError::Validation("Invalid source_id UUID".into()))?;

    let row = sqlx::query("SELECT path, proxy_video_path FROM sources WHERE id = $1")
        .bind(source_uuid)
        .fetch_optional(&state.pool)
        .await
        .map_err(|e| CoreError::ExternalService(format!("DB query failed: {e}")))?;

    let Some(src_row) = row else {
        return Err(CoreError::NotFound(format!("Source not found: {}", req.source_id)).into());
    };

    let raw_path: String = src_row.try_get("path").unwrap_or_default();
    let proxy_path: Option<String> = src_row.try_get("proxy_video_path").ok();
    let mut source_title: Option<String> = None;
    let mut clip_facecam_rect: Option<clipforge_thumbnail::NormalizedRect> = None;
    let mut clip_gameplay_rect: Option<clipforge_thumbnail::NormalizedRect> = None;

    if let Some(cid_str) = req.clip_id.as_deref()
        && let Ok(cid) = Uuid::parse_str(cid_str)
        && let Ok(Some(crow)) = sqlx::query("SELECT title, edit_spec FROM clips WHERE id = $1")
            .bind(cid)
            .fetch_optional(&state.pool)
            .await
    {
        source_title = crow.try_get("title").ok();
        if let Ok(Some(spec)) = crow.try_get::<Option<serde_json::Value>, _>("edit_spec") {
            let (fc, gp) = extract_reframe_rects_from_edit_spec(&spec);
            clip_facecam_rect = fc;
            clip_gameplay_rect = gp;
        }
    }

    let source_path = proxy_path
        .as_deref()
        .map(PathBuf::from)
        .filter(|p| p.exists())
        .unwrap_or_else(|| PathBuf::from(&raw_path));

    let job_id = format!("thumbjob_{}", Uuid::new_v4().simple());
    let request_id = req
        .request_id
        .clone()
        .unwrap_or_else(|| format!("req_{}", Uuid::new_v4().simple()));
    let now = Utc::now();

    let initial_status = ThumbnailJobStatus {
        job_id: job_id.clone(),
        request_id: request_id.clone(),
        project_id: req.project_id.clone(),
        stage: ThumbnailJobStage::Queued,
        status: "queued".to_string(),
        completed_units: 0,
        total_units: req.candidate_count.clamp(1, MAX_CANDIDATE_COUNT),
        message: "Menyiapkan antrean Thumbnail Studio...".to_string(),
        event_sequence: 1,
        can_cancel: true,
        error: None,
        created_at: now,
        updated_at: now,
    };

    {
        let mut store = job_store().lock().unwrap();
        store.jobs.insert(job_id.clone(), initial_status.clone());
        store.results.insert(
            job_id.clone(),
            ThumbnailJobResultsResponse {
                job_id: job_id.clone(),
                stage: ThumbnailJobStage::Queued,
                candidates: vec![],
                variants: vec![],
                hook_suggestions: vec![],
                warnings: vec![],
            },
        );
    }

    let (cancel_token, _task_guard) = state.task_registry.register(job_id.clone(), None);
    let state_bg = state.clone();
    let job_id_bg = job_id.clone();

    tokio::spawn(async move {
        let _guard = _task_guard;
        run_thumbnail_job(
            state_bg,
            job_id_bg,
            request_id,
            req,
            source_path,
            source_title,
            clip_facecam_rect,
            clip_gameplay_rect,
            cancel_token,
        )
        .await;
    });

    Ok(Json(GenerateThumbnailResponse {
        job_id,
        status: "queued".to_string(),
        request_id: initial_status.request_id,
        created_at: now,
    }))
}

async fn run_thumbnail_job(
    state: Arc<AppState>,
    job_id: String,
    request_id: String,
    req: GenerateThumbnailRequest,
    source_path: PathBuf,
    source_title: Option<String>,
    clip_facecam_rect: Option<clipforge_thumbnail::NormalizedRect>,
    clip_gameplay_rect: Option<clipforge_thumbnail::NormalizedRect>,
    cancel: crate::task_cancel::TaskCancellationToken,
) {
    let storage = ThumbnailStorage::new(&state.config.work_dir);
    let _ = storage.ensure_dirs(&req.project_id).await;
    let total_variants = req.candidate_count.clamp(4, MAX_CANDIDATE_COUNT);

    let update_progress = |stage: ThumbnailJobStage, completed: usize, total: usize, msg: &str, err: Option<ThumbnailErrorPayload>| {
        let mut store = job_store().lock().unwrap();
        if let Some(job) = store.jobs.get_mut(&job_id) {
            job.stage = stage.clone();
            job.status = if stage.is_terminal() {
                format!("{:?}", stage).to_lowercase()
            } else {
                "running".to_string()
            };
            job.completed_units = completed;
            job.total_units = total;
            job.message = msg.to_string();
            job.event_sequence += 1;
            job.can_cancel = !stage.is_terminal();
            job.error = err;
            job.updated_at = Utc::now();

            state.set_motion_progress_entry(
                job_id.clone(),
                serde_json::json!({
                    "task_id": job_id,
                    "request_id": request_id,
                    "kind": "thumbnail_job",
                    "stage": job.status,
                    "job_stage": stage,
                    "completed_units": completed,
                    "total_units": total,
                    "message": msg,
                    "done": stage.is_terminal(),
                    "can_cancel": job.can_cancel,
                }),
            );
        }
        if let Some(res) = store.results.get_mut(&job_id) {
            res.stage = stage;
        }
    };

    if cancel.is_cancelled() {
        update_progress(ThumbnailJobStage::Cancelled, 0, total_variants, "Dibatalkan", None);
        return;
    }

    update_progress(ThumbnailJobStage::Probing, 0, total_variants, "Memeriksa media sumber...", None);

    let duration_ms = match probe_video_duration_ms(&source_path).await {
        Ok(d) => d,
        Err(e) => {
            update_progress(
                ThumbnailJobStage::Failed,
                0,
                total_variants,
                "Media sumber tidak ditemukan atau gagal dibaca",
                Some(ThumbnailErrorPayload {
                    code: "SOURCE_PROBE_FAILED".to_string(),
                    message: "Tidak dapat membaca durasi video sumber.".to_string(),
                    technical_detail: Some(e.to_string()),
                    retryable: true,
                    job_id: Some(job_id.clone()),
                    request_id: Some(request_id.clone()),
                    failed_stage: Some("probing".to_string()),
                }),
            );
            return;
        }
    };

    if cancel.is_cancelled() {
        update_progress(ThumbnailJobStage::Cancelled, 0, total_variants, "Dibatalkan", None);
        return;
    }

    update_progress(
        ThumbnailJobStage::ExtractingFrames,
        1,
        total_variants,
        "Mengekstrak frame kandidat secara batch...",
        None,
    );

    let (start_ms, end_ms) = match &req.clip_range {
        Some(r) if r.end_ms > r.start_ms => (r.start_ms, r.end_ms.min(duration_ms)),
        _ => (0, duration_ms),
    };

    let timestamps = if req.frame_strategy == "manual"
        && let Some(ts) = req.manual_timestamp_ms
    {
        vec![ts.min(duration_ms)]
    } else if req.frame_strategy == "midpoint" {
        vec![(start_ms + end_ms) / 2]
    } else {
        plan_candidate_timestamps(start_ms, end_ms, 6)
    };

    let cand_dir = storage.candidates_dir(&req.project_id);
    let candidates = match extract_candidate_frames_batched(
        &source_path,
        &cand_dir,
        &req.project_id,
        &timestamps,
        MediaPriority::Background,
    )
    .await
    {
        Ok(c) if !c.is_empty() => c,
        Ok(_) | Err(_) => {
            // Fallback to midpoint single frame
            match extract_single_frame_at_ms(
                &source_path,
                &cand_dir,
                &req.project_id,
                (start_ms + end_ms) / 2,
                MediaPriority::Background,
            )
            .await
            {
                Ok(single) => vec![single],
                Err(e) => {
                    update_progress(
                        ThumbnailJobStage::Failed,
                        1,
                        total_variants,
                        "Gagal mengekstrak frame kandidat",
                        Some(ThumbnailErrorPayload {
                            code: "FRAME_EXTRACTION_FAILED".to_string(),
                            message: "Gagal mengambil frame dari video. Coba pilih frame manual.".to_string(),
                            technical_detail: Some(e.to_string()),
                            retryable: true,
                            job_id: Some(job_id.clone()),
                            request_id: Some(request_id.clone()),
                            failed_stage: Some("extracting_frames".to_string()),
                        }),
                    );
                    return;
                }
            }
        }
    };

    if cancel.is_cancelled() {
        update_progress(ThumbnailJobStage::Cancelled, 1, total_variants, "Dibatalkan", None);
        return;
    }

    update_progress(
        ThumbnailJobStage::RankingCandidates,
        2,
        total_variants,
        "Menilai ekspresi, keterbacaan, dan komposisi...",
        None,
    );

    let hooks = generate_hook_suggestions(&HookSuggestionRequest {
        title: source_title.clone(),
        transcript: None,
        clip_context: None,
        highlight_reason: None,
        category: req.template_categories.first().cloned(),
        language: req.hook_language.clone(),
    });

    {
        let mut store = job_store().lock().unwrap();
        if let Some(res) = store.results.get_mut(&job_id) {
            res.candidates = candidates.clone();
            res.hook_suggestions = hooks.clone();
        }
    }

    update_progress(
        ThumbnailJobStage::ResolvingTemplates,
        3,
        total_variants,
        "Menyusun variasi template...",
        None,
    );

    let manifest = storage.load_manifest(&req.project_id).await.unwrap_or_default();
    let mut pool_templates = builtin_templates();
    pool_templates.extend(manifest.custom_templates.clone());

    let selected_templates: Vec<ThumbnailTemplate> = if !req.template_ids.is_empty() {
        req.template_ids
            .iter()
            .filter_map(|id| find_template(id, &manifest.custom_templates))
            .collect()
    } else if !req.template_categories.is_empty() {
        pool_templates
            .into_iter()
            .filter(|t| {
                req.template_categories
                    .iter()
                    .any(|c| c.eq_ignore_ascii_case(&t.category))
            })
            .collect()
    } else {
        pool_templates
    };

    let templates_to_use = if selected_templates.is_empty() {
        builtin_templates()
    } else {
        selected_templates
    };

    let brand_kit = manifest.brand_kit.clone();
    let fonts_dir = resolve_fonts_dir(&state.config.work_dir);
    let previews_dir = storage.previews_dir(&req.project_id);
    let mut variants = Vec::new();
    let mut warnings = Vec::new();

    for i in 0..total_variants {
        if cancel.is_cancelled() {
            update_progress(
                ThumbnailJobStage::Cancelled,
                i,
                total_variants,
                "Dibatalkan oleh pengguna",
                None,
            );
            return;
        }

        let tpl = &templates_to_use[i % templates_to_use.len()];
        let cand: &CandidateFrame = &candidates[i % candidates.len()];
        let hook_text = req
            .custom_hook_text
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| {
                hooks
                    .get(i % hooks.len())
                    .map(|h| h.text.clone())
                    .unwrap_or_else(|| "MOMEN SERU!".to_string())
            });

        let effective_focal = clip_gameplay_rect.as_ref().or(cand.focal_rect.as_ref());
        let effective_facecam = clip_facecam_rect.as_ref().or(cand.facecam_rect.as_ref());

        let mut doc = resolve_template_to_document(
            tpl,
            &req.project_id,
            req.clip_id.as_deref(),
            Some(&req.source_id),
            &cand.frame_id,
            cand.timestamp_ms,
            &hook_text,
            req.series_badge.as_deref(),
            brand_kit.as_ref(),
            i,
            &req.aspect_ratio,
            effective_focal,
            effective_facecam,
        );

        let sig = build_signature(&doc, cand.dhash, cand.dominant_colors.clone());
        let sim = evaluate_similarity(&sig, &manifest.history_signatures);
        doc.similarity = Some(sim.clone());

        let preview_name = format!("{}.jpg", doc.document_id);
        let preview_path = previews_dir.join(&preview_name);
        let src_img = PathBuf::from(&cand.image_path);
        let (prev_w, prev_h) = if req.aspect_ratio.trim() == "16:9" {
            (640, 360)
        } else {
            (360, 640)
        };

        update_progress(
            ThumbnailJobStage::RenderingVariants,
            i + 1,
            total_variants,
            &format!("Merender variasi {} dari {}...", i + 1, total_variants),
            None,
        );

        match render_thumbnail_document(
            &doc,
            &src_img,
            &preview_path,
            prev_w,
            prev_h,
            "jpg",
            86,
            fonts_dir.as_deref(),
            MediaPriority::Background,
        )
        .await
        {
            Ok(_) => {
                let preview_url = format!(
                    "/workspace/projects/{}/thumbnails/previews/{}",
                    clipforge_thumbnail::storage::sanitize_id(&req.project_id),
                    preview_name
                );
                variants.push(ThumbnailVariant {
                    variant_id: doc.document_id.clone(),
                    document: doc,
                    preview_path: preview_path.to_string_lossy().to_string(),
                    preview_url,
                    template_id: tpl.id.clone(),
                    template_name: tpl.name.clone(),
                    category: tpl.category.clone(),
                    pack: tpl.pack.clone(),
                    hook_text,
                    source_timestamp_ms: cand.timestamp_ms,
                    variation_score: (cand.total_score * 100.0).round(),
                    similarity: sim,
                });
            }
            Err(e) => {
                warnings.push(format!("Variasi {} ({}) gagal dirender: {}", i + 1, tpl.name, e));
            }
        }
    }

    update_progress(
        ThumbnailJobStage::PersistingResults,
        total_variants,
        total_variants,
        "Menyimpan hasil kandidat...",
        None,
    );

    let final_stage = if variants.is_empty() {
        ThumbnailJobStage::Failed
    } else if !warnings.is_empty() {
        ThumbnailJobStage::Partial
    } else {
        ThumbnailJobStage::Completed
    };

    {
        let mut store = job_store().lock().unwrap();
        if let Some(res) = store.results.get_mut(&job_id) {
            res.variants = variants;
            res.warnings = warnings;
            res.stage = final_stage.clone();
        }
    }

    let _ = storage.prune_previews_under_budget(&req.project_id, 64).await;

    let done_msg = match final_stage {
        ThumbnailJobStage::Completed => "Thumbnail siap dipilih",
        ThumbnailJobStage::Partial => "Sebagian variasi berhasil dibuat",
        _ => "Gagal membuat variasi thumbnail",
    };
    update_progress(final_stage, total_variants, total_variants, done_msg, None);
}

async fn get_job_status_handler(
    Path(job_id): Path<String>,
) -> Result<Json<ThumbnailJobStatus>, ApiError> {
    let store = job_store().lock().unwrap();
    let job = store
        .jobs
        .get(&job_id)
        .cloned()
        .ok_or_else(|| CoreError::NotFound(format!("Thumbnail job not found: {job_id}")))?;
    Ok(Json(job))
}

async fn get_job_results_handler(
    Path(job_id): Path<String>,
) -> Result<Json<ThumbnailJobResultsResponse>, ApiError> {
    let store = job_store().lock().unwrap();
    let res = store
        .results
        .get(&job_id)
        .cloned()
        .ok_or_else(|| CoreError::NotFound(format!("Thumbnail job results not found: {job_id}")))?;
    Ok(Json(res))
}

async fn cancel_job_handler(
    State(state): State<Arc<AppState>>,
    Path(job_id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    state.task_registry.cancel(&job_id);
    let mut store = job_store().lock().unwrap();
    if let Some(job) = store.jobs.get_mut(&job_id) {
        if !job.stage.is_terminal() {
            job.stage = ThumbnailJobStage::Cancelling;
            job.status = "cancelling".to_string();
            job.can_cancel = false;
            job.message = "Membatalkan proses thumbnail...".to_string();
            job.updated_at = Utc::now();
        }
    }
    Ok(Json(serde_json::json!({ "job_id": job_id, "cancelled": true })))
}

async fn suggest_hooks_handler(
    Json(req): Json<HookSuggestionRequest>,
) -> Json<serde_json::Value> {
    let items = generate_hook_suggestions(&req);
    Json(serde_json::json!({ "hooks": items }))
}

#[derive(Deserialize)]
struct ManualFrameRequest {
    project_id: String,
    source_id: String,
    timestamp_ms: u64,
}

async fn extract_manual_frame_handler(
    State(state): State<Arc<AppState>>,
    Json(req): Json<ManualFrameRequest>,
) -> Result<Json<CandidateFrame>, ApiError> {
    let source_uuid = Uuid::parse_str(&req.source_id)
        .map_err(|_| CoreError::Validation("Invalid source_id UUID".into()))?;

    let row = sqlx::query("SELECT path, proxy_video_path FROM sources WHERE id = $1")
        .bind(source_uuid)
        .fetch_optional(&state.pool)
        .await
        .map_err(|e| CoreError::ExternalService(format!("DB query failed: {e}")))?
        .ok_or_else(|| CoreError::NotFound(format!("Source not found: {}", req.source_id)))?;

    let raw_path: String = row.try_get("path").unwrap_or_default();
    let proxy_path: Option<String> = row.try_get("proxy_video_path").ok();
    let source_path = proxy_path
        .as_deref()
        .map(PathBuf::from)
        .filter(|p| p.exists())
        .unwrap_or_else(|| PathBuf::from(&raw_path));

    let storage = ThumbnailStorage::new(&state.config.work_dir);
    let cand_dir = storage.candidates_dir(&req.project_id);
    let frame = extract_single_frame_at_ms(
        &source_path,
        &cand_dir,
        &req.project_id,
        req.timestamp_ms,
        MediaPriority::Interactive,
    )
    .await
    .map_err(|e| CoreError::ExternalService(e.to_string()))?;

    Ok(Json(frame))
}

async fn get_project_thumbnail_handler(
    State(state): State<Arc<AppState>>,
    Path(project_id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let storage = ThumbnailStorage::new(&state.config.work_dir);
    let manifest = storage
        .load_manifest(&project_id)
        .await
        .map_err(map_storage_err)?;
    let active_document = storage
        .load_active_document(&project_id)
        .await
        .map_err(map_storage_err)?;
    Ok(Json(serde_json::json!({
        "manifest": manifest,
        "active_document": active_document,
    })))
}

async fn save_project_thumbnail_handler(
    State(state): State<Arc<AppState>>,
    Path(project_id): Path<String>,
    Json(mut req): Json<SaveThumbnailDocumentRequest>,
) -> Result<Json<SaveThumbnailDocumentResponse>, ApiError> {
    req.document.project_id = project_id.clone();
    let storage = ThumbnailStorage::new(&state.config.work_dir);
    let saved = storage
        .save_document(req.document, req.expected_revision, req.set_as_active)
        .await
        .map_err(map_storage_err)?;

    let mut manifest = storage
        .load_manifest(&project_id)
        .await
        .map_err(map_storage_err)?;
    let sig = build_signature(&saved, 0, vec![]);
    let similarity = evaluate_similarity(&sig, &manifest.history_signatures);
    if req.set_as_active {
        manifest.history_signatures.retain(|s| s.document_id != saved.document_id);
        manifest.history_signatures.push(sig);
        if manifest.history_signatures.len() > 25 {
            let drain = manifest.history_signatures.len() - 25;
            manifest.history_signatures.drain(0..drain);
        }
        let _ = storage.save_manifest(&project_id, &manifest).await;
    }

    Ok(Json(SaveThumbnailDocumentResponse {
        document: saved,
        similarity,
    }))
}

async fn save_brand_kit_handler(
    State(state): State<Arc<AppState>>,
    Path(project_id): Path<String>,
    Json(kit): Json<BrandKit>,
) -> Result<Json<BrandKit>, ApiError> {
    let storage = ThumbnailStorage::new(&state.config.work_dir);
    let saved = storage
        .save_brand_kit(&project_id, kit)
        .await
        .map_err(map_storage_err)?;
    Ok(Json(saved))
}

async fn export_thumbnail_handler(
    State(state): State<Arc<AppState>>,
    Json(req): Json<ExportThumbnailRequest>,
) -> Result<Json<ExportThumbnailResult>, ApiError> {
    validate_document(&req.document).map_err(CoreError::Validation)?;
    let storage = ThumbnailStorage::new(&state.config.work_dir);
    let saved_doc = storage
        .save_document(req.document.clone(), req.expected_revision, req.set_as_active)
        .await
        .map_err(map_storage_err)?;

    let cand_dir = storage.candidates_dir(&req.project_id);
    let src_image = cand_dir.join(format!("{}.jpg", saved_doc.source_asset_id));
    if !src_image.exists() {
        return Err(CoreError::NotFound(format!(
            "Source frame asset not found: {}",
            saved_doc.source_asset_id
        ))
        .into());
    }

    let ext = if req.format.eq_ignore_ascii_case("png") {
        "png"
    } else {
        "jpg"
    };
    let export_id = format!("thumbexp_{}", Uuid::new_v4().simple());
    let file_name = format!("{export_id}.{ext}");
    let out_path = storage.exports_dir(&req.project_id).join(&file_name);
    let fonts_dir = resolve_fonts_dir(&state.config.work_dir);

    let size_bytes = render_thumbnail_document(
        &saved_doc,
        &src_image,
        &out_path,
        req.width,
        req.height,
        ext,
        req.quality,
        fonts_dir.as_deref(),
        MediaPriority::Interactive,
    )
    .await
    .map_err(|e| CoreError::ExternalService(format!("Thumbnail export failed: {e}")))?;

    let download_url = format!(
        "/workspace/projects/{}/thumbnails/exports/{}",
        clipforge_thumbnail::storage::sanitize_id(&req.project_id),
        file_name
    );

    let meta = ExportMetadata {
        export_id: export_id.clone(),
        export_time: Utc::now(),
        project_id: req.project_id.clone(),
        document_id: saved_doc.document_id.clone(),
        template_id: saved_doc.template_id.clone(),
        active_variant_id: Some(saved_doc.document_id.clone()),
        format: ext.to_string(),
        width: req.width,
        height: req.height,
        file_path: out_path.to_string_lossy().to_string(),
        download_url,
        file_size_bytes: size_bytes,
        user_edited: saved_doc.user_edited,
    };

    storage
        .record_export(&req.project_id, meta.clone(), req.set_as_active)
        .await
        .map_err(map_storage_err)?;

    let res = ExportThumbnailResult {
        export_id: export_id.clone(),
        status: "completed".to_string(),
        metadata: meta,
    };
    job_store().lock().unwrap().exports.insert(export_id, res.clone());
    Ok(Json(res))
}

async fn get_export_handler(
    Path(export_id): Path<String>,
) -> Result<Json<ExportThumbnailResult>, ApiError> {
    let store = job_store().lock().unwrap();
    let res = store
        .exports
        .get(&export_id)
        .cloned()
        .ok_or_else(|| CoreError::NotFound(format!("Export not found: {export_id}")))?;
    Ok(Json(res))
}

fn map_storage_err(err: StorageError) -> ApiError {
    match err {
        StorageError::RevisionConflict { expected, current } => CoreError::Validation(format!(
            "Konflik revisi dokumen (expected {expected}, current {current}). Muat ulang dokumen sebelum menyimpan."
        ))
        .into(),
        StorageError::Validation(msg) => CoreError::Validation(msg).into(),
        StorageError::NotFound(msg) => CoreError::NotFound(msg).into(),
        other => CoreError::ExternalService(other.to_string()).into(),
    }
}

/// Extract exact facecam & gameplay ROIs from `clips.edit_spec.reframe` (Gaming split angle).
fn extract_reframe_rects_from_edit_spec(
    spec: &serde_json::Value,
) -> (
    Option<clipforge_thumbnail::NormalizedRect>,
    Option<clipforge_thumbnail::NormalizedRect>,
) {
    let Some(reframe) = spec.get("reframe").and_then(|v| v.as_array()) else {
        return (None, None);
    };
    let entry = reframe
        .iter()
        .find(|item| item.get("layout").and_then(|l| l.as_str()) == Some("split"))
        .or_else(|| reframe.first());
    let Some(e) = entry else {
        return (None, None);
    };

    let fx = e.get("x").and_then(|v| v.as_f64()).unwrap_or(0.5);
    let fy = e.get("y").and_then(|v| v.as_f64()).unwrap_or(0.5);
    let fz = e.get("zoom").and_then(|v| v.as_f64()).unwrap_or(1.6).max(1.0);
    let fw = (0.48 / fz).clamp(0.16, 0.55);
    let fh = (0.62 / fz).clamp(0.20, 0.70);
    let facecam = clipforge_thumbnail::NormalizedRect {
        x: (fx - fw / 2.0).clamp(0.0, 1.0 - fw),
        y: (fy - fh / 2.0).clamp(0.0, 1.0 - fh),
        width: fw,
        height: fh,
    };

    let gameplay = if e.get("layout").and_then(|l| l.as_str()) == Some("split") {
        let gx = e.get("x2").and_then(|v| v.as_f64()).unwrap_or(0.5);
        let gy = e.get("y2").and_then(|v| v.as_f64()).unwrap_or(0.5);
        let gz = e.get("zoom2").and_then(|v| v.as_f64()).unwrap_or(1.0).max(1.0);
        let gw = (0.60 / gz).clamp(0.25, 0.85);
        let gh = (0.75 / gz).clamp(0.30, 0.90);
        Some(clipforge_thumbnail::NormalizedRect {
            x: (gx - gw / 2.0).clamp(0.0, 1.0 - gw),
            y: (gy - gh / 2.0).clamp(0.0, 1.0 - gh),
            width: gw,
            height: gh,
        })
    } else {
        None
    };

    (Some(facecam), gameplay)
}
