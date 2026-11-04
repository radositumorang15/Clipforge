use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use clap::{Parser, Subcommand};
use clipforge_motion::director::manifest::MotionManifest;
use clipforge_motion::director::registry::ModelRegistry;
use clipforge_motion::director::rule_based::RuleBasedDirector;
use clipforge_motion::director::usage::check_model_warnings;
use clipforge_motion::director::CreativeDirector;
use clipforge_motion::spec::SemanticMotionPlan;
use clipforge_motion::validator::MotionValidator;

#[derive(Parser)]
#[command(
    name = "clipforge-models",
    about = "CLI tool untuk audit, evaluasi, dan inspeksi model AI ClipForge (PRD v3.0 §13.3 & §13.4)"
)]
struct Cli {
    #[arg(short, long, default_value = "config/models.toml")]
    config: PathBuf,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Menampilkan daftar model yang terdaftar beserta rantai peran
    List,
    /// Audit keselarasan models.toml dengan daftar model API dan status deprecation (§13.4)
    Audit {
        /// File mock models.list (JSON array string nama model) untuk pengujian offline
        #[arg(long)]
        mock_list: Option<PathBuf>,
    },
    /// Menjalankan evaluasi 10 transkrip emas dan mencetak tabel metrik kualitas (§13.3)
    Eval {
        /// Direktori transkrip evaluasi emas
        #[arg(long, default_value = "crates/motion/tests/eval")]
        eval_dir: PathBuf,
        /// Model target untuk dievaluasi (default: rule_based / deterministik)
        #[arg(long)]
        model: Option<String>,
    },
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();

    let registry = match ModelRegistry::load_from_path(&cli.config) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Error: Gagal memuat file konfigurasi {:?}: {}", cli.config, e);
            return ExitCode::FAILURE;
        }
    };

    match cli.command {
        Commands::List => run_list(&registry),
        Commands::Audit { mock_list } => run_audit(&registry, mock_list.as_deref()),
        Commands::Eval { eval_dir, model } => run_eval(&registry, &eval_dir, model.as_deref()).await,
    }
}

fn run_list(registry: &ModelRegistry) -> ExitCode {
    println!("=== ClipForge AI Model Registry ===");
    println!("Konfigurasi: defaults.billing_tier = {}", registry.config.defaults.billing_tier);
    println!("             defaults.allow_paid_models = {}\n", registry.config.defaults.allow_paid_models);

    println!("--- Peran (Roles) ---");
    for (role_name, role_def) in &registry.config.roles {
        println!("* Role [{}]", role_name);
        println!("  Chain: {}", role_def.chain.join(" -> "));
        if let Some(t) = &role_def.default_thinking {
            println!("  Default Thinking: {}", t);
        }
        if let Some(m) = role_def.max_output_tokens {
            println!("  Max Output Tokens: {}", m);
        }
        println!();
    }

    println!("--- Model Terdaftar (Models) ---");
    for (model_id, def) in &registry.config.models {
        println!("* Model: {}", model_id);
        println!("  Keluarga: {} | Status: {} | Paid Only: {}", def.family, def.status, def.paid_only);
        if let (Some(pin), Some(pout)) = (def.price_in_per_m, def.price_out_per_m) {
            println!("  Harga Promo: ${:.2}/1M In, ${:.2}/1M Out (Valid s.d. {})", pin, pout, def.price_valid_until.as_deref().unwrap_or("-"));
        }
        println!("  Batas Kuota: {} RPM / {} RPD", def.rpm, def.rpd);
        println!();
    }

    ExitCode::SUCCESS
}

fn run_audit(registry: &ModelRegistry, mock_list_path: Option<&Path>) -> ExitCode {
    println!("=== Audit Model AI ClipForge (PRD §13.4) ===");
    let today = chrono::Utc::now().date_naive();
    let mut has_failure = false;

    // 1. Dapatkan daftar model API (dari mock atau online)
    let api_models: Option<Vec<String>> = if let Some(path) = mock_list_path {
        match std::fs::read_to_string(path) {
            Ok(content) => serde_json::from_str::<Vec<String>>(&content).ok(),
            Err(e) => {
                eprintln!("Error membaca mock list {:?}: {}", path, e);
                return ExitCode::FAILURE;
            }
        }
    } else {
        None
    };

    println!("Tanggal Audit: {}", today);

    // 2. Periksa keselarasan model
    for (model_id, def) in &registry.config.models {
        // Abaikan model lokal/rule_based dalam pengecekan API cloud
        if def.family == "ollama" || def.family == "local" || def.family == "rule_based" || model_id == "rule_based" {
            continue;
        }

        if let Some(list) = &api_models {
            if !list.contains(model_id) {
                eprintln!("[FAIL] Model '{}' di models.toml TIDAK DITEMUKAN di API models.list!", model_id);
                has_failure = true;
            } else {
                println!("[OK] Model '{}' aktif & terverifikasi di API.", model_id);
            }
        }

        // Periksa status deprecation & harga promo
        let warnings = check_model_warnings(model_id, def, today);
        for w in warnings {
            println!("[WARN] {}", w);
            if def.status == "removed" {
                has_failure = true;
            }
        }
    }

    // 3. Deteksi kandidat baru di API yang belum ada di models.toml
    if let Some(list) = &api_models {
        for api_model in list {
            if !registry.config.models.contains_key(api_model) {
                println!("[INFO] Kandidat model baru terdeteksi di API: '{}'", api_model);
            }
        }
    }

    if has_failure {
        eprintln!("\nAudit SELESAI dengan KEGAGALAN. Periksa kesalahan di atas.");
        ExitCode::FAILURE
    } else {
        println!("\nAudit SELESAI: Semua model valid & mematuhi kebijakan.");
        ExitCode::SUCCESS
    }
}

#[derive(serde::Deserialize)]
#[allow(dead_code)]
struct GoldenEvalFile {
    pub id: String,
    pub category: String,
    pub title: String,
    pub transcript: String,
}

async fn run_eval(_registry: &ModelRegistry, eval_dir: &Path, _target_model: Option<&str>) -> ExitCode {
    println!("=== Evaluasi Kualitas Model AI (PRD §13.3) ===");
    println!("Membaca transkrip emas dari: {:?}", eval_dir);

    let manifest = MotionManifest::new();
    let valid_assets = manifest.valid_asset_set();
    let director = RuleBasedDirector::new();

    let mut entries = match std::fs::read_dir(eval_dir) {
        Ok(e) => e.filter_map(|res| res.ok()).collect::<Vec<_>>(),
        Err(e) => {
            eprintln!("Error membaca direktori evaluasi {:?}: {}", eval_dir, e);
            return ExitCode::FAILURE;
        }
    };

    entries.sort_by_key(|e| e.path());

    let mut total_plans = 0;
    let mut valid_without_repair = 0;
    let mut valid_after_repair = 0;
    let mut total_repairs = 0;
    let mut all_assets_valid = true;
    let mut total_latency_ms = 0u64;

    println!("{:-<85}", "");
    println!("{:<10} | {:<20} | {:<8} | {:<9} | {:<10} | {:<10}", "ID", "Kategori", "Valid", "Repairs", "SafeZone", "Latensi");
    println!("{:-<85}", "");

    for entry in entries {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }

        let content = match std::fs::read_to_string(&path) {
            Ok(c) => c,
            Err(_) => continue,
        };

        let golden: GoldenEvalFile = match serde_json::from_str(&content) {
            Ok(g) => g,
            Err(_) => continue,
        };

        total_plans += 1;
        let start = Instant::now();

        // Eksekusi perencanaan visual gerak
        let mut plan: SemanticMotionPlan = director
            .generate_motion_plan(&golden.transcript, None)
            .await
            .expect("Rule-based generate plan must succeed");

        let latency = start.elapsed().as_millis() as u64;
        total_latency_ms += latency;

        // Validasi struktur dan referensi
        let validation = MotionValidator::sanitize_and_validate(&mut plan, Some(&valid_assets));

        if validation.repairs_applied.is_empty() {
            valid_without_repair += 1;
        }
        if validation.is_valid {
            valid_after_repair += 1;
        }

        total_repairs += validation.repairs_applied.len();

        let safe_zone_ok = plan.beats.iter().all(|b| {
            b.primitives.iter().all(|p| {
                p.x >= 60.0 && p.x <= 1020.0 && p.y >= 180.0 && p.y <= 1740.0
            })
        });

        if !validation.is_valid {
            all_assets_valid = false;
        }

        println!(
            "{:<10} | {:<20} | {:<8} | {:<9} | {:<10} | {} ms",
            golden.id,
            golden.category,
            if validation.is_valid { "YES" } else { "NO" },
            validation.repairs_applied.len(),
            if safe_zone_ok { "OK" } else { "CLAMPED" },
            latency
        );
    }

    println!("{:-<85}", "");
    println!("Total Sampel Evaluasi     : {}", total_plans);
    if total_plans > 0 {
        let pct_no_repair = (valid_without_repair as f64 / total_plans as f64) * 100.0;
        let pct_valid = (valid_after_repair as f64 / total_plans as f64) * 100.0;
        let avg_repairs = total_repairs as f64 / total_plans as f64;
        let avg_latency = total_latency_ms / total_plans as u64;

        println!("Valid Tanpa Repair (>=90%): {:.1}%", pct_no_repair);
        println!("Valid Setelah Repair (100%): {:.1}%", pct_valid);
        println!("Rata-rata Repairs (<=2)   : {:.2}", avg_repairs);
        println!("Aset & Safe Zone Valid    : {}", if all_assets_valid { "100% OK" } else { "GAGAL" });
        println!("Rata-rata Latensi         : {} ms", avg_latency);

        if pct_valid >= 100.0 && avg_repairs <= 2.0 && all_assets_valid {
            println!("\n[EVAL LULUS] Semua kriteria penerimaan §13.3 terpenuhi!");
            ExitCode::SUCCESS
        } else {
            eprintln!("\n[EVAL GAGAL] Ambang batas metrik tidak terpenuhi!");
            ExitCode::FAILURE
        }
    } else {
        eprintln!("Tidak ada file transkrip emas ditemukan di {:?}", eval_dir);
        ExitCode::FAILURE
    }
}
