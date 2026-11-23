//! Saran Hook depan (hybrid): aturan murah menyaring kandidat dari transkrip,
//! opsional Gemini merapikan headline, user memilih di editor.

use std::sync::Arc;

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::Serialize;
use serde_json::{Value, json};
use sqlx::Row;
use uuid::Uuid;

use clipforge_motion::CreativeDirector;

use crate::AppState;
use crate::ai::refresh_ai_settings;

type ApiError = (StatusCode, Json<Value>);

fn err(code: StatusCode, msg: impl Into<String>) -> ApiError {
    (code, Json(json!({ "error": msg.into() })))
}

#[derive(Clone, Debug)]
struct Word {
    word: String,
    start_s: f64,
    end_s: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct HookCandidate {
    pub id: String,
    pub text: String,
    pub headline: String,
    pub start_ms: u64,
    pub end_ms: u64,
    pub duration_s: f64,
    pub score: i32,
    pub reasons: Vec<String>,
    pub spoiler_risk: bool,
    pub engine: String,
}

fn filler(w: &str) -> bool {
    matches!(
        w.to_lowercase().as_str(),
        "jadi" | "nah" | "terus" | "emang" | "kayak" | "gitu" | "udah" | "eh" | "umm" | "ehh"
    )
}

fn weak_ref(w: &str) -> bool {
    matches!(
        w.to_lowercase().as_str(),
        "itu" | "ini" | "tersebut" | "begitu" | "begini"
    )
}

fn headline_from(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().take(8).collect();
    let mut h = words.join(" ");
    if h.chars().count() > 64 {
        h = h.chars().take(64).collect();
    }
    h
}

fn score_window(words: &[Word], clip_start: f64, clip_end: f64) -> (i32, Vec<String>) {
    let mut score = 40;
    let mut reasons = Vec::new();
    let text = words
        .iter()
        .map(|w| w.word.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let lower = text.to_lowercase();
    let n = words.len();
    let dur = words.last().map(|w| w.end_s).unwrap_or(0.0) - words[0].start_s;

    if (5..=12).contains(&n) {
        score += 12;
        reasons.push("panjang ideal 5–12 kata".into());
    } else if n < 5 {
        score -= 15;
    } else {
        score -= 8;
    }
    if dur > 0.8 && dur <= 3.5 {
        score += 10;
        reasons.push(format!("durasi ucap {dur:.1}s"));
    } else if dur > 3.5 {
        score -= 12;
    }

    if text.chars().any(|c| c.is_ascii_digit()) || lower.contains('%') || lower.contains("rp") {
        score += 18;
        reasons.push("ada angka/uang".into());
    }
    if lower.contains('?')
        || lower.contains("kenapa")
        || lower.contains("ternyata")
        || lower.contains("rahasia")
        || lower.contains("bagaimana")
    {
        score += 16;
        reasons.push("open loop / pertanyaan".into());
    }
    if lower.contains("bukan")
        || lower.contains("jangan")
        || lower.contains("salah")
        || lower.contains("tapi")
        || lower.contains("padahal")
    {
        score += 14;
        reasons.push("kontras / klaim berani".into());
    }

    let mid = (clip_start + clip_end) / 2.0;
    if words[0].start_s >= mid {
        score += 10;
        reasons.push("dari paruh akhir (cocok cold open)".into());
    }

    if filler(&words[0].word) {
        score -= 20;
        reasons.push("diawali kata pengisi".into());
    }
    if weak_ref(&words[0].word) {
        score -= 14;
        reasons.push("rujukan ambigu di awal".into());
    }

    (score.clamp(0, 100), reasons)
}

fn build_candidates(words: &[Word], clip_start: f64, clip_end: f64) -> Vec<HookCandidate> {
    if words.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut i = 0;
    while i < words.len() {
        // Jendela 1–2 "kalimat": sampai tanda baca / jeda > 0.45s / max 12 kata.
        let mut j = i;
        while j < words.len() {
            let w = &words[j];
            let gap = if j > i {
                w.start_s - words[j - 1].end_s
            } else {
                0.0
            };
            let punct = w.word.contains(['.', '!', '?', '…']);
            j += 1;
            if punct || gap > 0.45 || (j - i) >= 12 {
                break;
            }
            let dur = words[j - 1].end_s - words[i].start_s;
            if dur >= 3.5 {
                break;
            }
        }
        if j <= i {
            i += 1;
            continue;
        }
        let slice = &words[i..j];
        let text = slice
            .iter()
            .map(|w| w.word.trim())
            .filter(|w| !w.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let dur = slice.last().unwrap().end_s - slice[0].start_s;
        let n = slice.len();
        if n >= 4 && n <= 14 && dur >= 0.8 && dur <= 4.0 && !text.is_empty() {
            let (score, reasons) = score_window(slice, clip_start, clip_end);
            if score >= 35 {
                let start_ms = (slice[0].start_s * 1000.0).round() as u64;
                let end_ms = (slice.last().unwrap().end_s * 1000.0).round() as u64;
                out.push(HookCandidate {
                    id: format!("hook_{start_ms}_{end_ms}"),
                    text: text.clone(),
                    headline: headline_from(&text),
                    start_ms,
                    end_ms,
                    duration_s: (end_ms.saturating_sub(start_ms) as f64) / 1000.0,
                    score,
                    reasons,
                    spoiler_risk: text.split_whitespace().count() > 10,
                    engine: "rules".into(),
                });
            }
        }
        i = j.max(i + 1);
    }
    out.sort_by(|a, b| b.score.cmp(&a.score).then(a.start_ms.cmp(&b.start_ms)));
    out.dedup_by(|a, b| a.start_ms == b.start_ms && a.end_ms == b.end_ms);
    out
}

/// GET/POST /api/v1/clips/{id}/hook/suggest — 3 kandidat hook cold-open.
pub async fn suggest_hook_handler(
    State(state): State<Arc<AppState>>,
    Path(clip_id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    let _ = refresh_ai_settings(&state).await;

    let row = sqlx::query(
        r#"
        SELECT start_s::float8 AS start_s, end_s::float8 AS end_s, source_id,
               COALESCE(hook_headline, '') AS hook_headline
        FROM clips WHERE id = $1
        "#,
    )
    .bind(clip_id)
    .fetch_optional(&state.pool)
    .await
    .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .ok_or_else(|| err(StatusCode::NOT_FOUND, "Klip tidak ditemukan"))?;

    let clip_start: f64 = row.get("start_s");
    let clip_end: f64 = row.get("end_s");
    let source_id: Uuid = row.get("source_id");
    let current_hook: String = row.get("hook_headline");

    let words_rows = sqlx::query(
        r#"
        SELECT idx, word, start_s::float8 AS start_s, end_s::float8 AS end_s
        FROM transcript_words
        WHERE source_id = $1 AND start_s >= $2 AND end_s <= $3
        ORDER BY start_s ASC, idx ASC
        "#,
    )
    .bind(source_id)
    .bind(clip_start)
    .bind(clip_end)
    .fetch_all(&state.pool)
    .await
    .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let words: Vec<Word> = words_rows
        .into_iter()
        .filter_map(|r| {
            let word: String = r.try_get("word").ok()?;
            let word = word.trim().to_string();
            if word.is_empty() {
                return None;
            }
            Some(Word {
                word,
                start_s: r.try_get("start_s").ok()?,
                end_s: r.try_get("end_s").ok()?,
            })
        })
        .collect();

    if words.is_empty() {
        return Err(err(
            StatusCode::BAD_REQUEST,
            "Belum ada transkrip di rentang klip ini. Jalankan ingest/transcribe dulu.",
        ));
    }

    let mut cands = build_candidates(&words, clip_start, clip_end);
    // Ambil 8 teratas untuk (opsional) polish headline via generate_hook_text pada teks kandidat.
    cands.truncate(8);

    // Gemini/local: rapikan headline top-3 saja (satu panggilan per kandidat terlalu mahal —
    // pakai generate_hook_text pada gabungan top-3 sebagai konteks, lalu map manual).
    let mut engine = "rules".to_string();
    if !cands.is_empty() {
        let bundle = cands
            .iter()
            .take(3)
            .enumerate()
            .map(|(i, c)| format!("{}. {}", i + 1, c.text))
            .collect::<Vec<_>>()
            .join("\n");
        let prompt = format!(
            "Dari 3 kalimat cold-open berikut, buat headline ≤8 kata untuk masing-masing \
             (satu baris per nomor, format `N: HEADLINE`). Jangan tambah fakta di luar teks.\n{bundle}"
        );
        match state.ai.director.generate_hook_text(&prompt).await {
            Ok(res) => {
                engine = res.director_engine.clone();
                // Parse "1: ..." lines loosely; fallback keep rule headline.
                for line in res.hook_headline.lines().chain(res.hook_headline.split(';')) {
                    let line = line.trim();
                    if line.is_empty() {
                        continue;
                    }
                    let (num, rest) = if let Some((a, b)) = line.split_once(':') {
                        (a.trim().parse::<usize>().ok(), b.trim())
                    } else if let Some((a, b)) = line.split_once('.') {
                        (a.trim().parse::<usize>().ok(), b.trim())
                    } else {
                        continue;
                    };
                    if let Some(n) = num {
                        if (1..=3).contains(&n) && !rest.is_empty() {
                            if let Some(c) = cands.get_mut(n - 1) {
                                c.headline = headline_from(rest);
                                c.engine = engine.clone();
                            }
                        }
                    }
                }
                state.ai.record_usage(
                    "suggest_hook",
                    &res.director_engine,
                    &res.director_tier,
                    &res.usage,
                );
            }
            Err(e) => {
                tracing::warn!("suggest_hook: polish AI dilewati ({e})");
            }
        }
    }

    cands.truncate(3);
    Ok(Json(json!({
        "clip_id": clip_id,
        "current_hook": current_hook,
        "engine": engine,
        "candidates": cands,
        "hint": "Pilih satu kandidat di editor. Footage pembuka diisi manual di slot Hook depan.",
    })))
}
