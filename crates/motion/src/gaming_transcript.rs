//! Filter transkrip Gaming: pisahkan ucapan gamer vs dialog/announcer dalam game.
//!
//! Mode `gamer_only` menyimpan indeks kata Whisper yang harus di-drop dari caption
//! dan dari teks yang dikirim ke motion director.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::typo::TypoWord;

pub const SYSTEM: &str = "\
Kamu asisten editor klip gaming/streaming. Kamu memisahkan ucapan streamer/gamer \
dari dialog NPC, cutscene, announcer, dan suara UI game. Jawab hanya JSON valid.";

pub fn prompt(words: &[TypoWord]) -> String {
    let listed: Vec<String> = words
        .iter()
        .map(|w| format!("{}:{}", w.idx, w.word))
        .collect();
    format!(
        "Berikut transkrip otomatis (Whisper) dari klip gaming/streaming. \
Format tiap kata `idx:kata`.\n\n{}\n\n\
Tugas: tandai idx kata yang berasal dari DIALOG GAME (NPC, cutscene, announcer, \
voice-over musuh, UI voice, radio game) — BUKAN dari mic gamer/streamer.\n\
Aturan:\n\
- Drop hanya dialog/announcer game yang jelas terdengar sebagai audio in-game.\n\
- Pertahankan ucapan gamer/streamer (reaksi, komentar, tips, chat dengan penonton).\n\
- Bila ragu apakah kata itu dari gamer atau game, JANGAN drop.\n\
- Jika hampir semua terdengar seperti gamer saja, kembalikan drop kosong.\n\
- Satu idx = satu kata; jangan drop seluruh kalimat kecuali semua katanya dari game.\n\
Jawab hanya JSON {{\"drop\":[idx,...]}}.",
        listed.join(" ")
    )
}

pub fn response_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "drop": {
                "type": "array",
                "items": { "type": "integer" }
            }
        },
        "required": ["drop"]
    })
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GamingTranscriptFilter {
    pub drop: Vec<i64>,
}

/// Ambil idx drop yang valid (ada di daftar kata, unik, terurut).
pub fn parse_drop(v: &Value, words: &[TypoWord]) -> Vec<i64> {
    let known: HashSet<i64> = words.iter().map(|w| w.idx).collect();
    let items = v
        .get("drop")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    let mut out: Vec<i64> = Vec::new();
    let mut seen = HashSet::new();
    for it in items {
        let Some(idx) = it
            .as_i64()
            .or_else(|| it.as_u64().map(|u| u as i64))
            .or_else(|| it.as_str()?.parse().ok())
        else {
            continue;
        };
        if !known.contains(&idx) || !seen.insert(idx) {
            continue;
        }
        out.push(idx);
    }
    out.sort_unstable();
    out
}

/// Gabungkan kata yang TIDAK ada di `drop` menjadi string transkrip.
pub fn filtered_transcript(words: &[TypoWord], drop: &[i64]) -> String {
    let drop: HashSet<i64> = drop.iter().copied().collect();
    words
        .iter()
        .filter(|w| !drop.contains(&w.idx))
        .map(|w| w.word.as_str())
        .filter(|w| !w.trim().is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_drop_keeps_known_unique_sorted() {
        let words = vec![
            TypoWord {
                idx: 1,
                word: "Bro".into(),
            },
            TypoWord {
                idx: 2,
                word: "Enemy".into(),
            },
            TypoWord {
                idx: 3,
                word: "spotted".into(),
            },
            TypoWord {
                idx: 4,
                word: "gas".into(),
            },
        ];
        let v = json!({"drop": [3, 2, 2, 99, "4"]});
        assert_eq!(parse_drop(&v, &words), vec![2, 3, 4]);
    }

    #[test]
    fn filtered_transcript_skips_dropped() {
        let words = vec![
            TypoWord {
                idx: 1,
                word: "Wah".into(),
            },
            TypoWord {
                idx: 2,
                word: "Mission".into(),
            },
            TypoWord {
                idx: 3,
                word: "failed".into(),
            },
            TypoWord {
                idx: 4,
                word: "gg".into(),
            },
        ];
        assert_eq!(
            filtered_transcript(&words, &[2, 3]),
            "Wah gg"
        );
    }
}
