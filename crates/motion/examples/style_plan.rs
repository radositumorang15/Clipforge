//! Buat plan dari gaya klip tanpa Gemini (uji render gaya):
//! cargo run -p clipforge-motion --example style_plan -- <style_id> <words.json> <clip_start_s> <out.json> [kata,penekanan]
use clipforge_motion::resolve::WordTimestamp;
use clipforge_motion::spec::SemanticMotionPlan;
use clipforge_motion::style::{apply_to_plan, StyleLibrary};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let style = StyleLibrary::new("workspace/styles").get(&args[1]).expect("gaya tidak ditemukan");
    let raw = std::fs::read_to_string(&args[2]).expect("baca words");
    let list: Vec<serde_json::Value> = serde_json::from_str(raw.trim_start_matches('\u{feff}')).unwrap();
    let start: f64 = args[3].parse().unwrap();
    let words: Vec<WordTimestamp> = list
        .iter()
        .map(|v| WordTimestamp {
            word: v["word"].as_str().unwrap_or("").to_string(),
            start_ms: ((v["start_s"].as_f64().unwrap_or(0.0) - start).max(0.0) * 1000.0) as u32,
            end_ms: ((v["end_s"].as_f64().unwrap_or(0.0) - start).max(0.0) * 1000.0) as u32,
        })
        .collect();
    let mut plan = SemanticMotionPlan {
        emphasis_words: args.get(5).map(|s| s.split(',').map(String::from).collect()).unwrap_or_default(),
        ..Default::default()
    };
    apply_to_plan(&mut plan, &style, &words);
    println!("{} beat, gaya {}", plan.beats.len(), style.name);
    std::fs::write(&args[4], serde_json::to_string_pretty(&plan).unwrap()).unwrap();
}
