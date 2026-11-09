//! Rekomendasi B-roll: momen di transkrip yang sebaiknya ditutup video/foto pendukung.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::resolve::WordTimestamp;

pub const BROLL_MODES: &[&str] = &["full", "card", "pip", "sticker"];
const MIN_SLOT_MS: u32 = 1500;
const MAX_SLOT_MS: u32 = 4500;
const MIN_GAP_MS: u32 = 1500;
/// Hook pembuka tetap memperlihatkan pembicara.
const HOOK_GUARD_MS: u32 = 1200;

/// Satu slot B-roll; waktu relatif awal klip.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BrollSlot {
    pub start_ms: u32,
    pub end_ms: u32,
    pub mode: String,
    /// Deskripsi visual yang dicari (bahasa transkrip).
    pub visual: String,
    /// Kata kunci pencarian stok (Inggris, untuk Pexels/Pixabay).
    pub query_en: String,
    /// Kata kunci dalam bahasa transkrip.
    pub query_local: String,
    pub reason: String,
    /// "none" | "bw" | "vintage".
    pub look: String,
    /// Kalimat yang diucapkan di rentang slot.
    pub spoken: String,
}

/// Jumlah slot maksimum untuk durasi klip.
pub fn max_slots(clip_ms: u32) -> usize {
    ((clip_ms / 7000) as usize).clamp(2, 8)
}

pub fn suggest_prompt(words: &[WordTimestamp], clip_ms: u32) -> String {
    let transcript: Vec<String> = words.iter().enumerate().map(|(i, w)| format!("{i}:{}", w.word.trim())).collect();
    format!(
        "Kamu editor video pendek (Reels/TikTok) yang menambahkan B-roll dramatis seperti editor profesional.\n\
         Transkrip klip berdurasi {:.1} detik (format indeks:kata, bahasa apa pun):\n{}\n\n\
         Pilih maksimal {} momen yang paling kuat untuk ditutup video/foto pendukung: benda, tempat, tokoh, \
         angka, sejarah, atau metafora yang bisa divisualkan. Jangan pilih kata pembuka (indeks 0-3).\n\
         Untuk tiap momen isi:\n\
         - start_word/end_word: indeks kata (rentang 1.5-4 detik ucapan)\n\
         - mode: full (B-roll menutupi pembicara), card (gambar di tengah latar polos, cocok untuk foto/arsip), \
           pip (jendela kecil, pembicara tetap terlihat), sticker (objek tanpa latar di atas pembicara)\n\
         - visual: apa yang tampil, singkat dan konkret (bahasa transkrip)\n\
         - query_en: 2-4 kata kunci bahasa Inggris untuk mencari stok video di Pexels\n\
         - query_local: kata kunci bahasa transkrip\n\
         - look: none, bw (hitam putih, untuk sejarah/serius), vintage (arsip lama)\n\
         - reason: alasan singkat\n\
         Sebar momen di sepanjang klip dan beri jeda minimal 1.5 detik antar momen.",
        clip_ms as f64 / 1000.0,
        transcript.join(" "),
        max_slots(clip_ms)
    )
}

pub fn suggest_schema() -> Value {
    json!({
        "type": "OBJECT",
        "properties": {
            "slots": {
                "type": "ARRAY",
                "items": {
                    "type": "OBJECT",
                    "properties": {
                        "start_word": { "type": "INTEGER" },
                        "end_word": { "type": "INTEGER" },
                        "mode": { "type": "STRING", "enum": BROLL_MODES },
                        "visual": { "type": "STRING" },
                        "query_en": { "type": "STRING" },
                        "query_local": { "type": "STRING" },
                        "look": { "type": "STRING", "enum": ["none", "bw", "vintage"] },
                        "reason": { "type": "STRING" }
                    },
                    "required": ["start_word", "end_word", "mode", "visual", "query_en"]
                }
            }
        },
        "required": ["slots"]
    })
}

fn spoken(words: &[WordTimestamp], a: u32, b: u32) -> String {
    words
        .iter()
        .filter(|w| w.start_ms >= a && w.start_ms < b)
        .map(|w| w.word.trim())
        .collect::<Vec<_>>()
        .join(" ")
}

fn clip_text(s: Option<&str>, max: usize) -> String {
    s.unwrap_or_default().trim().chars().take(max).collect()
}

/// Ubah jawaban AI menjadi slot yang selaras dengan kata, tidak tumpang tindih, dan di dalam klip.
pub fn parse_slots(v: &Value, words: &[WordTimestamp], clip_ms: u32) -> Vec<BrollSlot> {
    let Some(list) = v.get("slots").and_then(|s| s.as_array()) else {
        return Vec::new();
    };
    if words.is_empty() {
        return Vec::new();
    }
    let n = words.len();
    let slots = list
        .iter()
        .filter_map(|s| {
            let sw = s.get("start_word")?.as_u64()? as usize;
            let ew = s.get("end_word").and_then(|e| e.as_u64()).map(|e| e as usize).unwrap_or(sw);
            if sw >= n {
                return None;
            }
            let start = words[sw].start_ms;
            let end = words[ew.clamp(sw, n - 1)].end_ms;
            let query_en = clip_text(s.get("query_en").and_then(|q| q.as_str()), 60);
            let visual = clip_text(s.get("visual").and_then(|q| q.as_str()), 120);
            if query_en.is_empty() && visual.is_empty() {
                return None;
            }
            let pick = |k: &str, allowed: &[&str], def: &str| {
                s.get(k).and_then(|x| x.as_str()).filter(|x| allowed.contains(x)).unwrap_or(def).to_string()
            };
            Some(BrollSlot {
                start_ms: start,
                end_ms: end,
                mode: pick("mode", BROLL_MODES, "full"),
                query_local: clip_text(s.get("query_local").and_then(|q| q.as_str()), 60),
                reason: clip_text(s.get("reason").and_then(|q| q.as_str()), 160),
                look: pick("look", &["none", "bw", "vintage"], "none"),
                spoken: String::new(),
                visual,
                query_en,
            })
        })
        .collect();
    normalize(slots, words, clip_ms)
}

fn normalize(mut slots: Vec<BrollSlot>, words: &[WordTimestamp], clip_ms: u32) -> Vec<BrollSlot> {
    slots.sort_by_key(|s| s.start_ms);
    let mut out: Vec<BrollSlot> = Vec::new();
    for mut s in slots {
        s.start_ms = s.start_ms.max(HOOK_GUARD_MS);
        if let Some(prev) = out.last() {
            s.start_ms = s.start_ms.max(prev.end_ms + MIN_GAP_MS);
        }
        s.end_ms = s.end_ms.clamp(s.start_ms + MIN_SLOT_MS, s.start_ms + MAX_SLOT_MS).min(clip_ms);
        if s.end_ms < s.start_ms + MIN_SLOT_MS * 2 / 3 {
            continue;
        }
        s.spoken = spoken(words, s.start_ms, s.end_ms);
        out.push(s);
        if out.len() >= max_slots(clip_ms) {
            break;
        }
    }
    out
}

const STOPWORDS: &[&str] = &[
    "yang", "dan", "itu", "ini", "kita", "kamu", "saya", "aku", "dia", "mereka", "tidak", "bukan", "karena", "kalau",
    "jadi", "tapi", "untuk", "dengan", "dari", "pada", "dalam", "akan", "sudah", "masih", "bisa", "harus", "adalah",
    "seperti", "sangat", "lebih", "banyak", "semua", "orang", "sebenarnya", "makanya", "gitu", "begitu", "kemudian",
    "terus", "nanti", "sekarang", "the", "and", "that", "this", "with", "from", "have", "they", "there", "about",
    "would", "could", "should", "because", "really", "people", "think", "going", "something", "things",
];

/// Cadangan tanpa AI: satu slot per ~7 detik pada kata konten terpanjang.
pub fn rule_based_slots(words: &[WordTimestamp], clip_ms: u32) -> Vec<BrollSlot> {
    let window = 7000u32;
    let mut slots = Vec::new();
    let mut t = 2500u32;
    while t + MIN_SLOT_MS < clip_ms {
        let best = words
            .iter()
            .filter(|w| w.start_ms >= t && w.start_ms < t + window)
            .map(|w| (w, w.word.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase()))
            .filter(|(_, k)| k.chars().count() >= 5 && !STOPWORDS.contains(&k.as_str()))
            .max_by_key(|(_, k)| k.chars().count());
        if let Some((w, key)) = best {
            slots.push(BrollSlot {
                start_ms: w.start_ms,
                end_ms: w.start_ms + 2600,
                mode: "full".into(),
                visual: key.clone(),
                query_en: key.clone(),
                query_local: key,
                reason: "Kata kunci terpanjang di segmen ini (tanpa AI)".into(),
                look: "none".into(),
                spoken: String::new(),
            });
        }
        t += window;
    }
    normalize(slots, words, clip_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(n: u32) -> Vec<WordTimestamp> {
        (0..n)
            .map(|i| WordTimestamp {
                word: if i % 9 == 4 { format!("perpustakaan{i}") } else { "kita".into() },
                start_ms: i * 400,
                end_ms: i * 400 + 350,
            })
            .collect()
    }

    #[test]
    fn ai_slots_are_aligned_clamped_and_spaced() {
        let w = words(100);
        let v = json!({ "slots": [
            { "start_word": 0, "end_word": 2, "mode": "full", "visual": "otak", "query_en": "brain" },
            { "start_word": 5, "end_word": 40, "mode": "weird", "visual": "kota", "query_en": "city" },
            { "start_word": 12, "end_word": 14, "mode": "card", "visual": "arsip", "query_en": "archive", "look": "bw" },
            { "start_word": 999, "end_word": 1000, "visual": "x", "query_en": "x" }
        ]});
        let s = parse_slots(&v, &w, 40_000);
        assert_eq!(s.len(), 3);
        assert_eq!(s[0].start_ms, HOOK_GUARD_MS, "tidak menutup hook pembuka");
        assert_eq!(s[1].mode, "full", "mode tak dikenal jadi full");
        assert!(s[1].end_ms - s[1].start_ms <= MAX_SLOT_MS);
        assert!(s[2].start_ms >= s[1].end_ms + MIN_GAP_MS);
        assert_eq!(s[2].look, "bw");
        assert!(!s[0].spoken.is_empty());
    }

    #[test]
    fn rule_based_picks_content_words() {
        let w = words(100);
        let s = rule_based_slots(&w, 40_000);
        assert!(s.len() >= 3);
        assert!(s.iter().all(|x| x.query_en.starts_with("perpustakaan")));
    }
}
