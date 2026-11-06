//! Terapkan aturan ritme ke plan tersimpan:
//! cargo run -p clipforge-motion --example pace_plan -- <in.json> <out.json> <total_ms>
use clipforge_motion::pacing::enforce_pacing;
use clipforge_motion::spec::SemanticMotionPlan;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let raw = std::fs::read_to_string(&args[1]).expect("baca plan");
    let mut plan: SemanticMotionPlan =
        serde_json::from_str(raw.trim_start_matches('\u{feff}')).expect("parse plan");
    let total_ms: u32 = args.get(3).and_then(|v| v.parse().ok()).unwrap_or(0);
    let report = enforce_pacing(&mut plan.beats, &[], total_ms);
    println!("{report:?}");
    for b in &plan.beats {
        let kind = if clipforge_motion::pacing::is_breather(b) { "napas" } else { "kartu" };
        println!("{:<14} {:>6}-{:>6}ms {}", b.beat_id, b.start_ms, b.end_ms, kind);
    }
    std::fs::write(&args[2], serde_json::to_string_pretty(&plan).unwrap()).unwrap();
}
