import re

# 1. Patch crates/api/src/lib.rs
with open(r'crates/api/src/lib.rs', 'r', encoding='utf-8') as f:
    api_code = f.read()

active_job_pattern = re.compile(r'async fn get_active_job\s*\(.*?\}\s*None => Ok\(Json\(serde_json::json!\(\{\s*"has_active": false\s*\}\)\)\),\s*\}\s*\}', re.DOTALL)

new_active_job = '''async fn get_active_job(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    // Sinkronkan job orphan: jika source sudah ready, ubah status job yang tertinggal menjadi done
    let _ = sqlx::query(
        r#"
        UPDATE jobs j
        SET state = 'done', stage = 'done', progress = 1.0, stage_label = 'Selesai'
        FROM sources s
        WHERE (j.payload->>'source_id')::uuid = s.id
          AND j.state IN ('queued', 'running')
          AND s.status = 'ready'
        "#,
    )
    .execute(&state.pool)
    .await;

    let row = sqlx::query(
        r#"
        SELECT id, kind, state, stage, progress, stage_label, logs, attempts, last_error, payload, created_at
        FROM jobs
        WHERE state IN ('queued', 'running')
        ORDER BY created_at DESC
        LIMIT 1
        "#,
    )
    .fetch_optional(&state.pool)
    .await
    .map_err(|e| CoreError::ExternalService(e.to_string()))?;

    match row {
        Some(r) => {
            let id: Uuid = r.get("id");
            let kind: String = r.get("kind");
            let state_str: String = r.get("state");
            let stage: Option<String> = r.get("stage");
            let progress: Option<f32> = r.get("progress");
            let stage_label: Option<String> = r.get("stage_label");
            let logs: Option<serde_json::Value> = r.get("logs");
            let attempts: i32 = r.get("attempts");
            let last_error: Option<String> = r.get("last_error");
            let payload: serde_json::Value = r.get("payload");
            let source_id = payload.get("source_id").and_then(|v| v.as_str());

            Ok(Json(serde_json::json!({
                "has_active": true,
                "id": id,
                "job_id": id,
                "kind": kind,
                "state": state_str,
                "stage": stage.unwrap_or_else(|| state_str.clone()),
                "progress": progress.unwrap_or(0.0),
                "stage_label": stage_label.unwrap_or_else(|| "Memproses...".to_string()),
                "logs": logs.unwrap_or_else(|| serde_json::json!([])),
                "source_id": source_id,
                "attempts": attempts,
                "last_error": last_error,
            })))
        }
        None => Ok(Json(serde_json::json!({
            "has_active": false
        }))),
    }
}'''

assert active_job_pattern.search(api_code) is not None, 'Could not find get_active_job'
api_code = active_job_pattern.sub(new_active_job, api_code, count=1)

job_status_pattern = re.compile(r'async fn get_job_status\s*\(.*?None => Err\(CoreError::NotFound\(format!\("Job \{\} not found", job_id\)\)\.into\(\)\),\s*\}\s*\}', re.DOTALL)

new_job_status = '''async fn get_job_status(
    State(state): State<Arc<AppState>>,
    Path(job_id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    let row = sqlx::query(
        r#"
        SELECT id, kind, state, stage, progress, stage_label, logs, attempts, last_error, payload, created_at
        FROM jobs
        WHERE id = $1
        "#,
    )
    .bind(job_id)
    .fetch_optional(&state.pool)
    .await
    .map_err(|e| CoreError::ExternalService(e.to_string()))?;

    match row {
        Some(r) => {
            let id: Uuid = r.get("id");
            let kind: String = r.get("kind");
            let mut state_str: String = r.get("state");
            let mut stage: Option<String> = r.get("stage");
            let mut progress: Option<f32> = r.get("progress");
            let mut stage_label: Option<String> = r.get("stage_label");
            let logs: Option<serde_json::Value> = r.get("logs");
            let attempts: i32 = r.get("attempts");
            let last_error: Option<String> = r.get("last_error");
            let payload: serde_json::Value = r.get("payload");
            let source_id = payload.get("source_id").and_then(|v| v.as_str());

            // Jika job berstatus running/queued tetapi sourcenya sudah ready, sinkronkan ke done
            if (state_str == "running" || state_str == "queued") && source_id.is_some() {
                if let Ok(s_uuid) = Uuid::parse_str(source_id.unwrap()) {
                    let s_status: Option<String> = sqlx::query_scalar("SELECT status FROM sources WHERE id = $1")
                        .bind(s_uuid)
                        .fetch_optional(&state.pool)
                        .await
                        .unwrap_or(None);

                    if s_status.as_deref() == Some("ready") {
                        state_str = "done".to_string();
                        stage = Some("done".to_string());
                        progress = Some(1.0);
                        stage_label = Some("Selesai".to_string());

                        let _ = sqlx::query("UPDATE jobs SET state = 'done', stage = 'done', progress = 1.0, stage_label = 'Selesai' WHERE id = $1")
                            .bind(id)
                            .execute(&state.pool)
                            .await;
                    }
                }
            }

            Ok(Json(serde_json::json!({
                "id": id,
                "job_id": id,
                "kind": kind,
                "state": state_str,
                "stage": stage.unwrap_or_else(|| state_str.clone()),
                "progress": progress.unwrap_or(0.0),
                "stage_label": stage_label.unwrap_or_else(|| "Memproses...".to_string()),
                "logs": logs.unwrap_or_else(|| serde_json::json!([])),
                "attempts": attempts,
                "last_error": last_error,
                "source_id": source_id,
            })))
        }
        None => Err(CoreError::NotFound(format!("Job {} not found", job_id)).into()),
    }
}'''

assert job_status_pattern.search(api_code) is not None, 'Could not find get_job_status'
api_code = job_status_pattern.sub(new_job_status, api_code, count=1)

with open(r'crates/api/src/lib.rs', 'w', encoding='utf-8') as f:
    f.write(api_code)
print('crates/api/src/lib.rs patched successfully')

# 2. Patch crates/queue/src/lib.rs
with open(r'crates/queue/src/lib.rs', 'r', encoding='utf-8') as f:
    queue_code = f.read()

reap_pattern = re.compile(r'pub async fn reap_stale_jobs\s*\(pool: &DbPool, timeout: Duration\)\s*->\s*Result<u64,\s*CoreError>\s*\{.*?Ok\(count\)\s*\}', re.DOTALL)

new_reap = '''pub async fn reap_stale_jobs(pool: &DbPool, timeout: Duration) -> Result<u64, CoreError> {
        // 1. Selesaikan job-job orphan yang sourcenya sudah berstatus 'ready'
        let _ = sqlx::query(
            r#"
            UPDATE jobs j
            SET state = 'done', stage = 'done', progress = 1.0, stage_label = 'Selesai'
            FROM sources s
            WHERE (j.payload->>'source_id')::uuid = s.id
              AND j.state IN ('queued', 'running')
              AND s.status = 'ready'
            "#,
        )
        .execute(pool)
        .await;

        // 2. Gagalkan job-job orphan yang sourcenya sudah 'failed'
        let _ = sqlx::query(
            r#"
            UPDATE jobs j
            SET state = 'failed', stage = 'failed', last_error = 'Source failed in prior run'
            FROM sources s
            WHERE (j.payload->>'source_id')::uuid = s.id
              AND j.state IN ('queued', 'running')
              AND s.status = 'failed'
            "#,
        )
        .execute(pool)
        .await;

        let timeout_secs = timeout.as_secs() as i64;
        let res = sqlx::query(
            r#"
            UPDATE jobs
            SET state = 'queued', locked_at = NULL, last_error = 'Stale job recovered by reaper'
            WHERE state = 'running' AND locked_at < (now() - ($1 * interval '1 second'))
            "#,
        )
        .bind(timeout_secs)
        .execute(pool)
        .await
        .map_err(|e| CoreError::ExternalService(format!("Failed to reap jobs: {}", e)))?;

        let count = res.rows_affected();
        if count > 0 {
            warn!("Reaped {} stale running jobs back to queued", count);
        }
        Ok(count)
    }

    /// Membersihkan job tertinggal saat daemon baru pertama kali booting
    pub async fn cleanup_orphaned_jobs_on_boot(pool: &DbPool) -> Result<(), CoreError> {
        Self::reap_stale_jobs(pool, Duration::from_secs(60)).await?;
        Ok(())
    }'''

assert reap_pattern.search(queue_code) is not None, 'Could not find reap_stale_jobs'
queue_code = reap_pattern.sub(new_reap, queue_code, count=1)

with open(r'crates/queue/src/lib.rs', 'w', encoding='utf-8') as f:
    f.write(queue_code)
print('crates/queue/src/lib.rs patched successfully')

# 3. Patch crates/daemon/src/main.rs
with open(r'crates/daemon/src/main.rs', 'r', encoding='utf-8') as f:
    daemon_code = f.read()

# Add cleanup_orphaned_jobs_on_boot after orchestrator creation
boot_target = 'let orchestrator = PipelineOrchestrator::new(pool.clone(), config.clone());'
boot_replace = '''let orchestrator = PipelineOrchestrator::new(pool.clone(), config.clone());

    // Bersihkan job yatim/stale dari sesi daemon sebelumnya saat boot
    let _ = JobQueue::cleanup_orphaned_jobs_on_boot(&pool).await;'''

if boot_target in daemon_code and 'cleanup_orphaned_jobs_on_boot' not in daemon_code:
    daemon_code = daemon_code.replace(boot_target, boot_replace, 1)

# Lower reap interval from 1800s to 120s
daemon_code = daemon_code.replace('Duration::from_secs(1800)', 'Duration::from_secs(120)')

with open(r'crates/daemon/src/main.rs', 'w', encoding='utf-8') as f:
    f.write(daemon_code)
print('crates/daemon/src/main.rs patched successfully')

