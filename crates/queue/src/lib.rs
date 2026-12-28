use chrono::{DateTime, Utc};
use clipforge_core::{CoreError, Job, JobKind, JobState};
use clipforge_db::DbPool;
use sqlx::Row;
use std::time::Duration;
use tracing::warn;
use uuid::Uuid;

pub struct JobQueue;

impl JobQueue {
    pub async fn enqueue(
        pool: &DbPool,
        kind: JobKind,
        payload: serde_json::Value,
    ) -> Result<Uuid, CoreError> {
        let kind_str = match kind {
            JobKind::Ingest => "ingest",
            JobKind::Transcribe => "transcribe",
            JobKind::Analyze => "analyze",
            JobKind::Render => "render",
            JobKind::Upload => "upload",
            JobKind::SyncAnalytics => "sync_analytics",
        };

        let row = sqlx::query(
            r#"
            INSERT INTO jobs (kind, payload, state, attempts, run_at, created_at)
            VALUES ($1, $2, 'queued', 0, now(), now())
            RETURNING id
            "#,
        )
        .bind(kind_str)
        .bind(payload)
        .fetch_one(pool)
        .await
        .map_err(|e| CoreError::ExternalService(format!("Failed to enqueue job: {}", e)))?;

        let id: Uuid = row.get("id");

        // Notify workers via PostgreSQL LISTEN/NOTIFY (PRD Bagian 5)
        let _ = sqlx::query("NOTIFY clipforge_jobs, 'new_job'")
            .execute(pool)
            .await;

        Ok(id)
    }

    pub async fn claim_job(pool: &DbPool) -> Result<Option<Job>, CoreError> {
        // Query sesuai PRD Bagian 8: update jobs set state = 'running' ... FOR UPDATE SKIP LOCKED
        let row_opt = sqlx::query(
            r#"
            UPDATE jobs
            SET state = 'running', locked_at = now(), attempts = attempts + 1
            WHERE id = (
                SELECT id FROM jobs
                WHERE state = 'queued' AND run_at <= now()
                ORDER BY run_at
                FOR UPDATE SKIP LOCKED
                LIMIT 1
            )
            RETURNING id, kind, payload, state, attempts, run_at, locked_at, last_error, created_at
            "#,
        )
        .fetch_optional(pool)
        .await
        .map_err(|e| CoreError::ExternalService(format!("Failed to claim job: {}", e)))?;

        match row_opt {
            Some(row) => {
                let id: Uuid = row.get("id");
                let kind_str: String = row.get("kind");
                let payload: serde_json::Value = row.get("payload");
                let state_str: String = row.get("state");
                let attempts: i32 = row.get("attempts");
                let run_at: DateTime<Utc> = row.get("run_at");
                let locked_at: Option<DateTime<Utc>> = row.get("locked_at");
                let last_error: Option<String> = row.get("last_error");
                let created_at: DateTime<Utc> = row.get("created_at");

                let kind = match kind_str.as_str() {
                    "ingest" => JobKind::Ingest,
                    "transcribe" => JobKind::Transcribe,
                    "analyze" => JobKind::Analyze,
                    "render" => JobKind::Render,
                    "upload" => JobKind::Upload,
                    "sync_analytics" => JobKind::SyncAnalytics,
                    other => {
                        return Err(CoreError::Validation(format!(
                            "Unknown job kind: {}",
                            other
                        )));
                    }
                };

                let state = match state_str.as_str() {
                    "queued" => JobState::Queued,
                    "running" => JobState::Running,
                    "done" => JobState::Done,
                    "failed" => JobState::Failed,
                    other => {
                        return Err(CoreError::Validation(format!(
                            "Unknown job state: {}",
                            other
                        )));
                    }
                };

                Ok(Some(Job {
                    id,
                    kind,
                    payload,
                    state,
                    attempts,
                    run_at,
                    locked_at,
                    last_error,
                    created_at,
                }))
            }
            None => Ok(None),
        }
    }

    /// Tandai job antre/berjalan sebagai dibatalkan. `None` bila job tidak aktif (sudah selesai/gagal/tidak ada).
    pub async fn cancel_job(pool: &DbPool, job_id: Uuid) -> Result<Option<serde_json::Value>, CoreError> {
        let entry = serde_json::json!([{
            "time": chrono::Utc::now().format("%H:%M:%S").to_string(),
            "stage": "cancelled",
            "message": "Proses dibatalkan oleh pengguna."
        }]);
        let payload: Option<serde_json::Value> = sqlx::query_scalar(
            r#"
            UPDATE jobs
            SET state = 'cancelled', stage = 'cancelled', stage_label = 'Dibatalkan oleh pengguna',
                locked_at = NULL, last_error = 'Dibatalkan oleh pengguna', logs = logs || $2::jsonb
            WHERE id = $1 AND state IN ('queued', 'running')
            RETURNING payload
            "#,
        )
        .bind(job_id)
        .bind(entry)
        .fetch_optional(pool)
        .await
        .map_err(|e| CoreError::ExternalService(format!("Failed to cancel job: {}", e)))?;
        Ok(payload)
    }

    pub async fn is_cancelled(pool: &DbPool, job_id: Uuid) -> bool {
        sqlx::query_scalar::<_, String>("SELECT state FROM jobs WHERE id = $1")
            .bind(job_id)
            .fetch_optional(pool)
            .await
            .ok()
            .flatten()
            .is_some_and(|s| s == "cancelled")
    }

    pub async fn finish_job(pool: &DbPool, job_id: Uuid) -> Result<(), CoreError> {
        sqlx::query("UPDATE jobs SET state = 'done', stage = 'done', progress = 1.0, stage_label = 'Selesai', locked_at = NULL WHERE id = $1 AND state <> 'cancelled'")
            .bind(job_id)
            .execute(pool)
            .await
            .map_err(|e| CoreError::ExternalService(format!("Failed to finish job: {}", e)))?;
        Ok(())
    }

    pub async fn fail_job(
        pool: &DbPool,
        job_id: Uuid,
        error_msg: &str,
        retryable: bool,
    ) -> Result<(), CoreError> {
        if retryable {
            // Exponential backoff: retry in 30s * attempts
            sqlx::query(
                r#"
                UPDATE jobs
                SET state = 'queued',
                    stage = 'failed',
                    stage_label = 'Gagal, menjadwalkan ulang...',
                    locked_at = NULL,
                    last_error = $2,
                    run_at = now() + (interval '30 seconds' * attempts)
                WHERE id = $1 AND state <> 'cancelled'
                "#,
            )
            .bind(job_id)
            .bind(error_msg)
            .execute(pool)
            .await
            .map_err(|e| CoreError::ExternalService(format!("Failed to schedule retry: {}", e)))?;
        } else {
            sqlx::query(
                "UPDATE jobs SET state = 'failed', stage = 'failed', stage_label = 'Pemrosesan Gagal', locked_at = NULL, last_error = $2 WHERE id = $1 AND state <> 'cancelled'",
            )
            .bind(job_id)
            .bind(error_msg)
            .execute(pool)
            .await
            .map_err(|e| CoreError::ExternalService(format!("Failed to mark job failed: {}", e)))?;
        }
        Ok(())
    }

    pub async fn reap_stale_jobs(pool: &DbPool, timeout: Duration) -> Result<u64, CoreError> {
        // 1. Selesaikan job-job ingest orphan yang sourcenya sudah berstatus 'ready' atau klip sudah ada di DB.
        // Jangan tutup job 'analyze' inkremental karena source memang sudah 'ready' dan sudah memiliki klip.
        let _ = sqlx::query(
            r#"
            UPDATE jobs j
            SET state = 'done', stage = 'done', progress = 1.0, stage_label = 'Selesai'
            FROM sources s
            WHERE (j.payload->>'source_id')::uuid = s.id
              AND j.kind = 'ingest'
              AND j.state IN ('queued', 'running')
              AND (s.status = 'ready' OR EXISTS (SELECT 1 FROM clips WHERE clips.source_id = s.id))
            "#,
        )
        .execute(pool)
        .await;

        // 2. Gagalkan job-job ingest orphan lama yang sourcenya sudah 'failed' (> 60s, bukan retry baru).
        // Tabel jobs tidak punya updated_at; pakai aktivitas terakhir (created_at / run_at / locked_at):
        // retry baru (run_at di masa depan) dan job yang sedang aktif berjalan (locked_at baru) tidak digagalkan.
        let _ = sqlx::query(
            r#"
            UPDATE jobs j
            SET state = 'failed', stage = 'failed', last_error = 'Source failed in prior run'
            FROM sources s
            WHERE (j.payload->>'source_id')::uuid = s.id
              AND j.kind = 'ingest'
              AND j.state IN ('queued', 'running')
              AND s.status = 'failed'
              AND GREATEST(j.created_at, j.run_at, COALESCE(j.locked_at, j.created_at)) < (now() - interval '60 seconds')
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
    }

    /// Memperbarui progres persentase, tahap aktif, label, dan mencatat log langkah ke database
    pub async fn update_progress(
        pool: &DbPool,
        job_id: Uuid,
        stage: &str,
        progress: f32,
        stage_label: &str,
        log_message: Option<&str>,
    ) -> Result<(), CoreError> {
        let now_str = chrono::Utc::now().format("%H:%M:%S").to_string();
        let log_entry = log_message.map(|msg| {
            serde_json::json!({
                "time": now_str,
                "stage": stage,
                "message": msg
            })
        });

        if let Some(entry) = log_entry {
            sqlx::query(
                r#"
                UPDATE jobs
                SET stage = $2,
                    progress = $3,
                    stage_label = $4,
                    locked_at = now(),
                    logs = logs || $5::jsonb
                WHERE id = $1 AND state <> 'cancelled'
                "#,
            )
            .bind(job_id)
            .bind(stage)
            .bind(progress)
            .bind(stage_label)
            .bind(serde_json::json!([entry]))
            .execute(pool)
            .await
            .map_err(|e| CoreError::ExternalService(format!("Failed to update job progress: {}", e)))?;
        } else {
            sqlx::query(
                r#"
                UPDATE jobs
                SET stage = $2,
                    progress = $3,
                    stage_label = $4,
                    locked_at = now()
                WHERE id = $1 AND state <> 'cancelled'
                "#,
            )
            .bind(job_id)
            .bind(stage)
            .bind(progress)
            .bind(stage_label)
            .execute(pool)
            .await
            .map_err(|e| CoreError::ExternalService(format!("Failed to update job progress: {}", e)))?;
        }
        Ok(())
    }
}
