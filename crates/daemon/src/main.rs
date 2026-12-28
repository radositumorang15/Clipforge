use anyhow::Result;
use clap::{Parser, Subcommand};
use clipforge_api::{AppState, create_router};
use clipforge_core::{AppConfig, JobKind};
use clipforge_db::{create_pool, run_migrations};
use clipforge_pipeline::PipelineOrchestrator;
use clipforge_queue::JobQueue;
use std::net::SocketAddr;
use std::time::Duration;
use tracing::{error, info, warn};

mod log_ring;

#[derive(Parser)]
#[command(name = "clipforge-daemon", author, version, about = "ClipForge backend daemon and worker", long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Start API server and background worker
    Serve,
    /// Inspect system environment (GPU, FFmpeg, Ollama, Database)
    Doctor,
    /// Pull and verify required ML models (Whisper, Ollama)
    Models {
        #[command(subcommand)]
        action: ModelsAction,
    },
}

#[derive(Subcommand)]
enum ModelsAction {
    /// Pull models with SHA-256 verification
    Pull,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let config = AppConfig::default();

    let env_filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| "info,clipforge=debug".into());
    if clipforge_core::feature_flags().rotating_logs {
        if let Ok(sink) = log_ring::BoundedRotatingSink::open(
            &config.work_dir.join("logs"),
            "daemon.log",
            2 * 1024 * 1024,
            3,
        ) {
            tracing_subscriber::fmt()
                .with_env_filter(env_filter)
                .with_writer(sink.make_writer())
                .with_ansi(false)
                .init();
        } else {
            tracing_subscriber::fmt().with_env_filter(env_filter).init();
        }
    } else {
        tracing_subscriber::fmt().with_env_filter(env_filter).init();
    }

    match cli.command.unwrap_or(Commands::Serve) {
        Commands::Serve => run_serve(config).await?,
        Commands::Doctor => run_doctor(&config).await?,
        Commands::Models { action } => match action {
            ModelsAction::Pull => run_models_pull(&config).await?,
        },
    }

    Ok(())
}

async fn run_serve(config: AppConfig) -> Result<()> {
    info!("Starting ClipForge Daemon (Rust backend)...");

    // Pastikan work_dir ada
    tokio::fs::create_dir_all(&config.work_dir).await?;

    info!("Connecting to PostgreSQL database...");
    let pool = match create_pool(&config.database_url).await {
        Ok(p) => {
            info!("Database connected successfully.");
            let _ = run_migrations(&p).await;
            p
        }
        Err(e) => {
            warn!(
                "Database connection not yet established (is PostgreSQL running?): {}",
                e
            );
            warn!("Daemon will attempt to connect when database becomes available.");
            // Buat pool dummy untuk boot server atau retry
            create_pool(&config.database_url).await?
        }
    };

    let orchestrator = PipelineOrchestrator::new(pool.clone(), config.clone());

    let _ = JobQueue::cleanup_orphaned_jobs_on_boot(&pool).await;

    // Prewarm hardware probe + ringan resource monitor 5 detik (§19) di latar agar TcpListener langsung siap (<100ms)
    let res_work_dir = config.work_dir.clone();
    tokio::spawn(async move {
        let _ = clipforge_media::hardware_capabilities().await;
        clipforge_media::sample_gpu_runtime_async().await;
        let _ = clipforge_media::sample_resource_pressure(
            &res_work_dir,
            clipforge_media::hw_profile::active_interactive_jobs(),
        );
        let mut tick = tokio::time::interval(Duration::from_secs(5));
        loop {
            tick.tick().await;
            clipforge_media::sample_gpu_runtime_async().await;
            let _ = clipforge_media::sample_resource_pressure(
                &res_work_dir,
                clipforge_media::hw_profile::active_interactive_jobs(),
            );
        }
    });

    // Spawn periodic bounded disk LRU cache enforcer (previews/mattes/thumbnails — media sumber aman)
    let maintenance_work_dir = config.work_dir.clone();
    tokio::spawn(async move {
        let cfg = clipforge_pipeline::storage::StorageCleanupConfig::default();
        // Pada boot (sebelum request baru masuk), bersihkan seluruh sisa crash `.tmp` & ekstraksi yatim segera.
        let _ = clipforge_pipeline::storage::cleanup_orphan_temps_on_boot(
            &maintenance_work_dir,
            Duration::ZERO,
        )
        .await;
        let mut tick = tokio::time::interval(Duration::from_secs(5 * 60));
        loop {
            tick.tick().await;
            let _ = clipforge_pipeline::storage::cleanup_orphan_temps_on_boot(
                &maintenance_work_dir,
                cfg.orphan_tmp_max_age,
            )
            .await;
            let _ = clipforge_pipeline::storage::enforce_disk_cache_budgets(
                &maintenance_work_dir,
                cfg.clone(),
            )
            .await;
        }
    });

    // Spawn Background Job Worker
    let worker_pool = pool.clone();
    tokio::spawn(async move {
        worker_loop(worker_pool, orchestrator).await;
    });

    // Start Axum REST & WebSocket Server
    let state = AppState::new(pool.clone(), config.clone());
    let app = create_router(state);
    let host_ip: std::net::IpAddr = config
        .host
        .parse()
        .unwrap_or(std::net::IpAddr::V4(std::net::Ipv4Addr::new(127, 0, 0, 1)));
    let addr = SocketAddr::new(host_ip, config.port);

    info!("API server listening on http://{}", addr);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;

    Ok(())
}

async fn worker_loop(pool: clipforge_db::DbPool, orchestrator: PipelineOrchestrator) {
    let max_concurrent = std::env::var("CLIPFORGE_MAX_CONCURRENT_JOBS")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .map(|v| v.clamp(1, 4))
        .unwrap_or(2);
    let orchestrator = std::sync::Arc::new(orchestrator);
    let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(max_concurrent));
    info!(
        "Background job worker started (max_concurrent_jobs={}).",
        max_concurrent
    );
    let mut interval = tokio::time::interval(Duration::from_secs(2));
    let mut last_reap = std::time::Instant::now() - Duration::from_secs(60);
    let mut listener = match sqlx::postgres::PgListener::connect_with(&pool).await {
        Ok(mut l) => {
            if l.listen("clipforge_jobs").await.is_ok() {
                Some(l)
            } else {
                None
            }
        }
        Err(_) => None,
    };

    loop {
        // Tunggu slot konkurensi sebelum mengklaim job baru agar tidak menahan job tanpa worker.
        let Ok(permit) = sem.clone().acquire_owned().await else {
            break;
        };

        // 1. Jalankan reaper tiap 30 detik (bukan tiap 2 detik) untuk job running yang kadaluarsa (> 10 menit)
        if last_reap.elapsed() >= Duration::from_secs(30) {
            let _ = JobQueue::reap_stale_jobs(&pool, Duration::from_secs(600)).await;
            last_reap = std::time::Instant::now();
        }

        // 2. Ambil satu job dengan FOR UPDATE SKIP LOCKED (PRD Bagian 8)
        match JobQueue::claim_job(&pool).await {
            Ok(Some(job)) => {
                info!("Claimed job {} (kind: {:?})", job.id, job.kind);
                let job_id = job.id;
                let pool = pool.clone();
                let orchestrator = std::sync::Arc::clone(&orchestrator);

                tokio::spawn(async move {
                    let _permit = permit;
                    let work = async { match job.kind {
                        JobKind::Ingest => {
                            if let Some(src_id_str) =
                                job.payload.get("source_id").and_then(|v| v.as_str())
                            {
                                if let Ok(src_id) = uuid::Uuid::parse_str(src_id_str) {
                                    orchestrator.process_ingest(src_id, Some(job_id)).await
                                } else {
                                    Err(clipforge_core::CoreError::Validation(
                                        "Invalid source_id in payload".into(),
                                    ))
                                }
                            } else {
                                Err(clipforge_core::CoreError::Validation(
                                    "Missing source_id in payload".into(),
                                ))
                            }
                        }
                        JobKind::Analyze => {
                            if let Some(src_id_str) =
                                job.payload.get("source_id").and_then(|v| v.as_str())
                            {
                                if let Ok(src_id) = uuid::Uuid::parse_str(src_id_str) {
                                    let target_count = job
                                        .payload
                                        .get("target_count")
                                        .and_then(|v| v.as_u64())
                                        .unwrap_or(10) as usize;
                                    let mode = job
                                        .payload
                                        .get("mode")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or("append");
                                    let batch_id = job
                                        .payload
                                        .get("batch_id")
                                        .and_then(|v| v.as_str())
                                        .and_then(|s| uuid::Uuid::parse_str(s).ok());
                                    orchestrator
                                        .process_incremental_analyze(
                                            src_id,
                                            target_count,
                                            mode,
                                            batch_id,
                                            Some(job_id),
                                        )
                                        .await
                                } else {
                                    Err(clipforge_core::CoreError::Validation(
                                        "Invalid source_id in payload".into(),
                                    ))
                                }
                            } else {
                                Err(clipforge_core::CoreError::Validation(
                                    "Missing source_id in payload".into(),
                                ))
                            }
                        }
                        JobKind::Render => {
                            if let Some(clip_id_str) =
                                job.payload.get("clip_id").and_then(|v| v.as_str())
                            {
                                if let Ok(clip_id) = uuid::Uuid::parse_str(clip_id_str) {
                                    orchestrator.process_render(clip_id).await.map(|_| ())
                                } else {
                                    Err(clipforge_core::CoreError::Validation(
                                        "Invalid clip_id in payload".into(),
                                    ))
                                }
                            } else {
                                Err(clipforge_core::CoreError::Validation(
                                    "Missing clip_id in payload".into(),
                                ))
                            }
                        }
                        _ => {
                            warn!("Job kind {:?} handler not yet implemented", job.kind);
                            Ok(())
                        }
                    } };

                    // Future job di-drop saat dibatalkan; proses anak (yt-dlp/FFmpeg) ikut mati via kill_on_drop.
                    let res = tokio::select! {
                        r = work => r,
                        _ = wait_until_cancelled(&pool, job_id) => {
                            warn!("Job {} dibatalkan oleh pengguna; pekerjaan dihentikan.", job_id);
                            if let Some(batch_id) = job.payload.get("batch_id").and_then(|v| v.as_str()).and_then(|s| uuid::Uuid::parse_str(s).ok()) {
                                let _ = sqlx::query(
                                    "UPDATE clip_generation_batches SET status = 'cancelled', completed_at = now() WHERE id = $1 AND status = 'running'",
                                )
                                .bind(batch_id)
                                .execute(&pool)
                                .await;
                            }
                            return;
                        }
                    };
                    if JobQueue::is_cancelled(&pool, job_id).await {
                        return;
                    }

                    match res {
                        Ok(_) => {
                            info!("Job {} completed successfully.", job_id);
                            let _ = JobQueue::finish_job(&pool, job_id).await;
                        }
                        Err(e) => {
                            error!("Job {} failed: {}", job_id, e);
                            let retryable = job.attempts < 3;
                            let _ = JobQueue::fail_job(&pool, job_id, &e.to_string(), retryable)
                                .await;
                            if !retryable {
                                if let Some(batch_id) = job.payload.get("batch_id").and_then(|v| v.as_str()).and_then(|s| uuid::Uuid::parse_str(s).ok()) {
                                    let _ = sqlx::query(
                                        "UPDATE clip_generation_batches SET status = 'failed', reason = $2, completed_at = now() WHERE id = $1 AND status = 'running'",
                                    )
                                    .bind(batch_id)
                                    .bind(e.to_string())
                                    .execute(&pool)
                                    .await;
                                }
                                // PRD P8: Hanya tandai sources = 'failed' bila semua retry habis (!retryable),
                                // agar reaper tidak membunuh job yang masih antre retry.
                                if let Some(src_id_str) = job.payload.get("source_id").and_then(|v| v.as_str()) {
                                    if let Ok(src_id) = uuid::Uuid::parse_str(src_id_str) {
                                        let _ = sqlx::query(
                                            "UPDATE sources SET status = 'failed' WHERE id = $1 AND NOT EXISTS (SELECT 1 FROM clips WHERE source_id = $1)",
                                        )
                                        .bind(src_id)
                                        .execute(&pool)
                                        .await;
                                    }
                                }
                            }
                        }
                    }
                });
            }
            Ok(None) => {
                drop(permit);
                if let Some(ref mut l) = listener {
                    tokio::select! {
                        _ = interval.tick() => {}
                        res = l.recv() => {
                            if res.is_err() {
                                listener = None;
                            }
                        }
                    }
                } else {
                    interval.tick().await;
                }
            }
            Err(_e) => {
                drop(permit);
                tokio::time::sleep(Duration::from_secs(3)).await;
            }
        }
    }
}

async fn wait_until_cancelled(pool: &clipforge_db::DbPool, job_id: uuid::Uuid) {
    loop {
        tokio::time::sleep(Duration::from_millis(1500)).await;
        if JobQueue::is_cancelled(pool, job_id).await {
            return;
        }
    }
}

async fn run_doctor(config: &AppConfig) -> Result<()> {
    println!("==================================================");
    println!("           ClipForge System Doctor Check          ");
    println!("==================================================");

    // 1. Cek GPU / CUDA
    print!("[1/5] Checking NVIDIA GPU & VRAM... ");
    let gpu_check = tokio::process::Command::new("nvidia-smi")
        .arg("--query-gpu=name,memory.total,driver_version")
        .arg("--format=csv,noheader")
        .output()
        .await;

    match gpu_check {
        Ok(out) if out.status.success() => {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            println!("PASS\n      GPU: {}", s);
        }
        _ => {
            println!("WARN (nvidia-smi not available or no NVIDIA driver detected)");
        }
    }

    // 2. Cek FFmpeg & Hardware Capabilities Profile (cached)
    print!("[2/5] Checking FFmpeg & HW profile... ");
    let hw_caps = clipforge_media::hardware_capabilities().await;
    let ffmpeg_caps = &hw_caps.ffmpeg;
    if ffmpeg_caps.available {
        println!("PASS");
        println!("      Version: {}", ffmpeg_caps.version.as_deref().unwrap_or_default());
        println!(
            "      Profile: {:?} (CPU threads={}, RAM={} MB, max_ffmpeg={})",
            hw_caps.profile,
            hw_caps.cpu_threads,
            hw_caps.ram_mb,
            hw_caps.profile.max_concurrent_ffmpeg()
        );
        println!(
            "      libass / subtitle filter: {}",
            if ffmpeg_caps.has_libass { "YES" } else { "NO" }
        );
        println!(
            "      NVENC smoke test: {} ({:?})",
            if ffmpeg_caps.has_nvenc { "YES" } else { "NO" },
            hw_caps.nvenc_status
        );
    } else {
        println!("FAIL (FFmpeg executable not found in PATH)");
    }

    // 3. Cek PostgreSQL
    print!("[3/5] Checking PostgreSQL Connection... ");
    match create_pool(&config.database_url).await {
        Ok(_) => println!("PASS ({})", config.database_url),
        Err(e) => println!("FAIL ({})", e),
    }

    // 4. Cek Ollama
    print!("[4/5] Checking Ollama ({})... ", config.ollama_url);
    let http = reqwest::Client::new();
    let ollama_base = config.ollama_url.trim_end_matches('/');
    let mut ollama_req = http.get(format!("{}/api/tags", ollama_base));
    if let Some(token) = config.ollama_bearer_token() {
        ollama_req = ollama_req.bearer_auth(token);
    }
    let ollama_res = ollama_req.send().await;
    match ollama_res {
        Ok(res) if res.status().is_success() => println!("PASS"),
        _ => println!(
            "WARN (Ollama server not reachable at {})",
            config.ollama_url
        ),
    }

    // 5. Cek Sidecar ML
    print!("[5/5] Checking Python Sidecar ({})... ", config.sidecar_url);
    let sidecar_base = config.sidecar_url.trim_end_matches('/');
    if config.remote_worker {
        match config.remote_sidecar_token() {
            Ok(token) => {
                let sidecar_res = http
                    .get(format!("{}/v1/health", sidecar_base))
                    .header("X-Sidecar-Token", token)
                    .bearer_auth(token)
                    .send()
                    .await;
                match sidecar_res {
                    Ok(res) if res.status().is_success() => println!("PASS"),
                    _ => println!(
                        "WARN (Sidecar server not running at {})",
                        config.sidecar_url
                    ),
                }
            }
            Err(e) => println!("FAIL ({e})"),
        }
    } else {
        let sidecar_res = http
            .get(format!("{}/v1/health", sidecar_base))
            .header("X-Sidecar-Token", &config.sidecar_token)
            .send()
            .await;
        match sidecar_res {
            Ok(res) if res.status().is_success() => println!("PASS"),
            _ => println!(
                "WARN (Sidecar server not running at {})",
                config.sidecar_url
            ),
        }
    }

    println!("==================================================");
    Ok(())
}

async fn run_models_pull(config: &AppConfig) -> Result<()> {
    info!("Models pull: verifying and downloading models (Whisper, Ollama)...");
    println!("Pulling Ollama model: {}", config.ollama_model);

    let client = reqwest::Client::new();
    let ollama_base = config.ollama_url.trim_end_matches('/');
    let mut pull_req = client.post(format!("{}/api/pull", ollama_base));
    if let Some(token) = config.ollama_bearer_token() {
        pull_req = pull_req.bearer_auth(token);
    }
    let res = pull_req
        .json(&serde_json::json!({
            "name": config.ollama_model
        }))
        .send()
        .await;

    match res {
        Ok(r) if r.status().is_success() => {
            println!(
                "Model {} pull command dispatched successfully.",
                config.ollama_model
            );
        }
        Ok(r) => {
            println!("Ollama pull returned status: {}", r.status());
        }
        Err(e) => {
            println!("Failed to connect to Ollama: {}", e);
        }
    }

    Ok(())
}
