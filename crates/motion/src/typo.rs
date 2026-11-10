//! Perbaikan typo transkrip Whisper dengan LLM (Gemini / Qwen lokal).
//!
//! Model hanya mengusulkan; satu usulan = satu kata (idx) diganti teks baru.
//! Pengguna memilih usulan mana yang diterapkan sebagai override caption.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TypoWord {
    pub idx: i64,
    pub word: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TypoFix {
    pub idx: i64,
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub reason: String,
}

pub const SYSTEM: &str = "Kamu korektor transkrip ucapan berbahasa Indonesia dan menjawab hanya dengan JSON valid.";

pub fn prompt(words: &[TypoWord]) -> String {
    let listed: Vec<String> = words.iter().map(|w| format!("{}:{}", w.idx, w.word)).collect();
    format!(
        "Berikut transkrip otomatis (Whisper) dari klip video ucapan santai berbahasa Indonesia. \
Format tiap kata `idx:kata`.\n\n{}\n\n\
Tugas: temukan kata yang SALAH TULIS atau SALAH DENGAR (typo, ejaan keliru, kata yang tidak masuk akal di kalimatnya, \
nama orang/tempat/merek yang salah eja).\n\
Aturan:\n\
- Jangan ubah gaya bicara santai/slang yang benar (gue, lu, nggak, gak, banget, kayak, kan, sih, dong, tuh).\n\
- Jangan ubah kata yang sudah benar hanya demi gaya atau sinonim.\n\
- Satu perbaikan = satu idx; `to` adalah pengganti kata itu saja (boleh tanda baca bila perlu).\n\
- Pertahankan huruf besar/kecil kata asli kecuali untuk nama diri.\n\
Contoh: jika ada `5:makn` maka usulannya {{\"idx\":5,\"to\":\"makan\",\"reason\":\"ejaan\"}}.\n\
Jawab hanya JSON berbentuk {{\"fixes\":[...]}}; daftar kosong bila tidak ada typo.",
        listed.join(" ")
    )
}

pub fn response_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "fixes": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "idx": { "type": "integer" },
                        "to": { "type": "string" },
                        "reason": { "type": "string" }
                    },
                    "required": ["idx", "to"]
                }
            }
        },
        "required": ["fixes"]
    })
}

/// Ambil usulan yang valid: idx dikenal, teks baru tidak kosong & beda dari asli, satu usulan per idx.
pub fn parse_fixes(v: &Value, words: &[TypoWord]) -> Vec<TypoFix> {
    let by_idx: HashMap<i64, &str> = words.iter().map(|w| (w.idx, w.word.as_str())).collect();
    let items = v.get("fixes").and_then(Value::as_array).or_else(|| v.as_array());
    let mut out: Vec<TypoFix> = Vec::new();
    for it in items.into_iter().flatten() {
        let Some(idx) = it.get("idx").and_then(|x| x.as_i64().or_else(|| x.as_str()?.parse().ok())) else {
            continue;
        };
        let Some(from) = by_idx.get(&idx) else { continue };
        let to = it.get("to").and_then(Value::as_str).unwrap_or("").trim();
        if to.is_empty() || to == *from || to.chars().count() > 40 || out.iter().any(|f| f.idx == idx) {
            continue;
        }
        out.push(TypoFix {
            idx,
            from: from.to_string(),
            to: to.to_string(),
            reason: it.get("reason").and_then(Value::as_str).unwrap_or("").trim().to_string(),
        });
    }
    out.sort_by_key(|f| f.idx);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words() -> Vec<TypoWord> {
        [(10, "gue"), (11, "pernah"), (12, "belajr"), (13, "di"), (14, "jakrta")]
            .iter()
            .map(|(i, w)| TypoWord { idx: *i, word: w.to_string() })
            .collect()
    }

    #[test]
    fn parses_and_filters() {
        let v = json!({ "fixes": [
            { "idx": 12, "to": "belajar", "reason": "ejaan" },
            { "idx": "14", "to": "Jakarta" },
            { "idx": 10, "to": "gue" },
            { "idx": 99, "to": "x" },
            { "idx": 12, "to": "ganda" },
            { "idx": 11, "to": "  " }
        ]});
        let fixes = parse_fixes(&v, &words());
        assert_eq!(fixes.len(), 2);
        assert_eq!((fixes[0].idx, fixes[0].from.as_str(), fixes[0].to.as_str()), (12, "belajr", "belajar"));
        assert_eq!((fixes[1].idx, fixes[1].to.as_str()), (14, "Jakarta"));
    }

    #[test]
    fn prompt_lists_indexed_words() {
        let p = prompt(&words());
        assert!(p.contains("12:belajr 13:di"));
    }
}
