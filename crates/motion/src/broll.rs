//! Slot aset kosong: AI menyarankan apa yang user harus generate/isi (chart, jam, UI, B-roll).

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::resolve::WordTimestamp;

pub const BROLL_MODES: &[&str] = &["full", "card", "pip", "sticker", "behind"];
/// Jenis slot kosong yang user isi sendiri (bukan aset bawaan ClipForge).
pub const ASSET_KINDS: &[&str] = &["broll", "chart", "clock", "ui", "badge", "number"];
const MIN_SLOT_MS: u32 = 1500;
const MAX_SLOT_MS: u32 = 4500;
/// Mode behind: aset boleh lebih panjang supaya drift + fade menyatu dengan bicara.
const MAX_BEHIND_SLOT_MS: u32 = 7000;
const MIN_GAP_MS: u32 = 1500;
/// Hook pembuka tetap memperlihatkan pembicara.
const HOOK_GUARD_MS: u32 = 1200;

/// Satu slot kosong; waktu relatif awal klip. `file` sengaja tidak diisi — user generate aset.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BrollSlot {
    pub start_ms: u32,
    pub end_ms: u32,
    pub mode: String,
    /// chart | clock | ui | badge | number | broll
    #[serde(default = "default_kind")]
    pub kind: String,
    /// Instruksi visual konkret untuk aset yang harus digenerate user.
    pub visual: String,
    /// Kata kunci pencarian stok (Inggris) — opsional bila user generate sendiri.
    pub query_en: String,
    /// Kata kunci dalam bahasa transkrip.
    pub query_local: String,
    pub reason: String,
    /// "none" | "bw" | "vintage".
    pub look: String,
    /// Kalimat yang diucapkan di rentang slot.
    pub spoken: String,
    /// Prompt singkat untuk generator aset user (Midjourney/Runway/AE, dll.).
    #[serde(default)]
    pub generate_hint: String,
}

fn default_kind() -> String {
    "broll".into()
}

/// Jumlah slot maksimum untuk durasi klip.
pub fn max_slots(clip_ms: u32) -> usize {
    ((clip_ms / 7000) as usize).clamp(2, 8)
}

pub fn suggest_prompt(words: &[WordTimestamp], clip_ms: u32) -> String {
    suggest_prompt_for_style(words, clip_ms, None)
}

/// Prompt saran slot kosong; `style_id` menyesuaikan jenis aset (finance/clock/snipp).
pub fn suggest_prompt_for_style(
    words: &[WordTimestamp],
    clip_ms: u32,
    style_id: Option<&str>,
) -> String {
    let transcript: Vec<String> = words
        .iter()
        .enumerate()
        .map(|(i, w)| format!("{i}:{}", w.word.trim()))
        .collect();
    let style_block = match style_id.unwrap_or("") {
        "ae_finance_monitor" => "\
TEMPLATE: AE Finance Monitor (Timothy/Raymond depth style).\n\
Prioritaskan kind: chart, number, ui, badge.\n\
DEFAULT mode: behind — aset 3D melayang DI BELAKANG kepala pembicara (bukan menutupi wajah).\n\
Boleh 2–3 slot behind yang overlap waktu (collage kiri+kanan kepala), durasi behind 3–7 detik.\n\
PROMPT BEHIND HARUS KREATIF: aset memanjang/elongated, fade-in soft, dissolve edges, menyatu dengan\
 podcast plate (bukan sticker kaku). Sesekali mode full untuk cutaway chart neon (1 slot saja).\n",
        "ae_clock_kinetic" => "\
TEMPLATE: AE Clock Kinetic.\n\
Prioritaskan kind: clock, badge, number. Mode behind untuk jam/ikon di belakang kepala (durasi 3–6s,\
 fade + tick drift); full untuk countdown dominan.\n\
PROMPT BEHIND: jam/ikon elongated, soft fade, ambient blend dengan talking-head, bukan hard cut.\n",
        "ae_snipp_punch" => "\
TEMPLATE: AE Snipp Punch.\n\
Prioritaskan kind: ui (dokumen kertas/app), number, badge. Mode card sangat cocok untuk kertas mengambang.\n",
        id if id.starts_with("ae_") => "\
TEMPLATE AE: pilih chart/clock/ui/badge/number/broll sesuai isi bicara.\n\
Finance/depth → prefer mode behind dengan prompt elongated + fade + blend.\n",
        _ => "\
Pilih broll/chart/clock/ui/number sesuai kata yang diucapkan.\n\
Bila mode behind: generate_hint harus elongated + fade + seamless blend.\n",
    };

    format!(
        "Kamu director motion-graphics untuk video pendek 9:16. Siapkan SLOT KOSONG + PROMPT GENERATE siap tempel.\n\
         User akan generate klip/video aset sendiri (Runway/Kling/Midjourney/AE/Veo) — jangan asumsikan file sudah ada.\n\
         {style_block}\n\
         Transkrip ({:.1}s, format indeks:kata):\n{}\n\n\
         Pilih maksimal {} momen. Jangan indeks 0-3.\n\
         Field tiap slot:\n\
         - start_word/end_word (behind: 3–7 detik; mode lain 1.5–4 detik)\n\
         - kind: chart|clock|ui|badge|number|broll\n\
         - mode: full|card|pip|sticker|behind\n\
           behind = aset melayang di BELAKANG kepala (chart/ikon/%); card = kertas di depan; full = cutaway penuh.\n\
         - visual: ringkas bahasa transkrip (apa yang harus terlihat)\n\
         - generate_hint: WAJIB prompt sinematik INGGRIS 3–5 kalimat.\n\
           MODE BEHIND (wajib beda dari full/card):\n\
           • subject elongated / stretched vertically or diagonally (tall floating form, not a square sticker)\n\
           • soft fade-in at start + gentle dissolve/fade-out at end (no hard pop)\n\
           • seamless blend with a dark podcast talking-head plate: soft vignette, ambient rim light,\
             slight bloom, edges dissolve into void (not hard cutout)\n\
           • slow parallax drift / gentle stretch / float behind head zone; alpha-friendly; NO full-frame BG\n\
           MODE LAIN: boleh plate penuh / dokumen / cutaway sesuai mode.\n\
         - query_en / query_local / look / reason\n\
         \n\
         CONTOH generate_hint behind (tiru kualitas — dark BG siap Screen/Lighten di Premiere/Clipforge):\n\
         \"3D motion graphics background of monochrome black and white financial newspaper clippings, \
         floating percentage numbers like \\\"0.56%\\\", and minimalist candlestick charts arranged in a 3D parallax space. \
         Subtle halftone dot texture, shallow depth of field with soft bokeh blur, low-key dark moody lighting, \
         slow smooth camera pan and subtle tilt, dark background overlay aesthetic, 4k, 60fps.\"\n\
         \n\
         Ambil angka/kata kunci dari transkrip. Sebar slot; behind boleh overlap.",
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
                        "kind": { "type": "STRING", "enum": ASSET_KINDS },
                        "mode": { "type": "STRING", "enum": BROLL_MODES },
                        "visual": { "type": "STRING" },
                        "generate_hint": { "type": "STRING" },
                        "query_en": { "type": "STRING" },
                        "query_local": { "type": "STRING" },
                        "look": { "type": "STRING", "enum": ["none", "bw", "vintage"] },
                        "reason": { "type": "STRING" }
                    },
                    "required": ["start_word", "end_word", "kind", "mode", "visual", "generate_hint"]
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

/// Suffix kreatif khusus mode behind: memanjang, fade, menyatu dengan talking-head.
fn behind_motion_suffix() -> &'static str {
    "Elongated tall floating form (not a square sticker), slow vertical stretch then ease, \
     soft fade-in at start and gentle dissolve/fade-out at end, edges bloom and melt into dark void, \
     ambient rim light matching a podcast talking-head plate, seamless depth composite behind the host, \
     gentle parallax drift, no hard border, alpha-friendly, vertical 9:16, 4k, 60fps."
}

fn looks_behind_ready(hint: &str) -> bool {
    let h = hint.to_lowercase();
    let depth = h.contains("behind")
        || h.contains("talking head")
        || h.contains("alpha")
        || h.contains("void")
        || h.contains("composite")
        || h.contains("overlay aesthetic")
        || h.contains("newspaper");
    let creative = h.contains("elongat")
        || h.contains("stretch")
        || h.contains("fade")
        || h.contains("dissolve")
        || h.contains("blend")
        || h.contains("drift")
        || h.contains("parallax")
        || h.contains("halftone")
        || h.contains("bokeh");
    depth && creative
}

/// Poles / bangun prompt sinematik 9:16 siap generate (Runway/MJ/Kling/Veo).
/// `mode` = full|card|pip|sticker|behind — behind memakai bahasa elongated + fade + blend.
pub fn enrich_cinematic_prompt(kind: &str, visual: &str, spoken: &str, raw_hint: &str) -> String {
    enrich_cinematic_prompt_for_mode(kind, "full", visual, spoken, raw_hint)
}

pub fn enrich_cinematic_prompt_for_mode(
    kind: &str,
    mode: &str,
    visual: &str,
    spoken: &str,
    raw_hint: &str,
) -> String {
    let hint = raw_hint.trim();
    let behind = mode == "behind";

    // Sudah panjang & (untuk behind) sudah punya bahasa elongated/fade → pakai apa adanya
    if hint.len() >= 160
        && (hint.to_lowercase().contains("3d")
            || hint.to_lowercase().contains("cinematic")
            || hint.to_lowercase().contains("macro")
            || hint.to_lowercase().contains("4k")
            || hint.to_lowercase().contains("elongat"))
    {
        if behind && !looks_behind_ready(hint) {
            return format!("{hint} {}", behind_motion_suffix())
                .chars()
                .take(900)
                .collect();
        }
        return hint.chars().take(if behind { 900 } else { 720 }).collect();
    }

    let subject = if !visual.trim().is_empty() {
        visual.trim()
    } else if !spoken.trim().is_empty() {
        spoken.trim()
    } else {
        "key spoken idea"
    };
    let quote = spoken.trim();
    let number_bits: String = quote
        .split_whitespace()
        .filter(|w| w.chars().any(|c| c.is_ascii_digit()) || w.contains('%'))
        .take(4)
        .collect::<Vec<_>>()
        .join(", ");

    let pct = if number_bits.is_empty() {
        "0.56%".to_string()
    } else {
        number_bits.clone()
    };
    let core = if behind {
        // Prompt ala Premiere L2: monochrome financial depth, dark void, Screen-blend friendly.
        match kind {
            "chart" => format!(
                "3D motion graphics background of monochrome black and white financial newspaper clippings, \
                 floating percentage numbers like \"{pct}\", and minimalist candlestick charts about {subject} \
                 arranged in a 3D parallax space. Subtle halftone dot texture, shallow depth of field with soft bokeh blur, \
                 low-key dark moody lighting, slow smooth camera pan and subtle tilt, dark background overlay aesthetic \
                 for compositing behind a talking head, soft fade edges, vertical 9:16, 4k, 60fps."
            ),
            "clock" => format!(
                "3D motion graphics background of monochrome clock faces and ticker tape clippings for {subject}, \
                 floating time numerals, minimalist chronograph elements in a 3D parallax space. Subtle halftone texture, \
                 soft bokeh, low-key dark moody lighting, slow camera pan and tilt, dark background overlay aesthetic \
                 behind a talking head, vertical 9:16, 4k, 60fps."
            ),
            "number" => format!(
                "3D motion graphics background of monochrome black and white financial newspaper clippings, \
                 oversized floating percentage numbers like \"{pct}\" about {subject}, minimalist chart shards in 3D parallax space. \
                 Subtle halftone dot texture, soft bokeh blur, low-key dark moody lighting, slow camera pan and subtle tilt, \
                 dark background overlay aesthetic for behind-head composite, vertical 9:16, 4k, 60fps."
            ),
            "badge" | "ui" => format!(
                "3D motion graphics background of monochrome black and white document / badge clippings about {subject}{}, \
                 floating labels in a 3D parallax space. Subtle halftone texture, soft bokeh, low-key dark moody lighting, \
                 slow camera pan, dark background overlay aesthetic behind a talking head, vertical 9:16, 4k, 60fps.",
                if number_bits.is_empty() {
                    String::new()
                } else {
                    format!(", figures like \"{number_bits}\"")
                }
            ),
            _ => format!(
                "3D motion graphics background of monochrome black and white newspaper clippings and abstract motifs of {subject}, \
                 arranged in a 3D parallax space. Subtle halftone dot texture, soft bokeh blur, low-key dark moody lighting, \
                 slow smooth camera pan and subtle tilt, dark background overlay aesthetic for behind-head composite, \
                 vertical 9:16, 4k, 60fps."
            ),
        }
    } else {
        match kind {
            "ui" => format!(
                "3D motion graphics of a clean white textured paper document floating in a minimalist studio space, \
                 macro close-up shot with shallow depth of field. Subject: {subject}. Bold black typography \
                 summarizing the spoken idea{}, highlighted with a glowing emerald green rectangular marker. \
                 Soft directional sunlight casting realistic window blind shadows across the paper, subtle 3D \
                 camera tilt and smooth zoom-in, crisp editorial documentary style, vertical 9:16 short-form, 4k, 60fps.",
                if number_bits.is_empty() {
                    String::new()
                } else {
                    format!(" with numbers like \"{number_bits}\"")
                }
            ),
            "number" => format!(
                "3D motion graphics of oversized floating typography \"{}\" in a minimalist dark-to-light studio, \
                 macro close-up, shallow depth of field. Glowing emerald green highlight box around the key figure, \
                 soft sun shafts and subtle paper/fiber micro-texture in the background, slow push-in camera, \
                 crisp editorial style, vertical 9:16, 4k, 60fps. Context: {subject}.",
                if number_bits.is_empty() {
                    subject.to_string()
                } else {
                    number_bits.clone()
                }
            ),
            "chart" => format!(
                "3D floating financial candlestick / trading monitor panel about {subject}, isolated in dark void \
                 with transparent edges for compositing behind a talking head, glowing neon red-green candles, \
                 soft rim light, gentle parallax drift and slow orbit, alpha-friendly, no full-frame background plate, \
                 vertical 9:16 short-form, 4k, 60fps."
            ),
            "clock" => format!(
                "3D floating premium clock / countdown for {subject}, isolated in dark void with clean alpha edges \
                 for behind-head compositing, macro detail, soft rim light, subtle drift and tick motion, \
                 no full-frame set, vertical 9:16, 4k, 60fps."
            ),
            "badge" => format!(
                "3D floating frosted-glass badge / icon for {subject}, isolated in dark void with alpha edges, \
                 soft studio rim light, gentle pop and drift for behind-head collage, no full-frame background, \
                 vertical 9:16, 4k, 60fps."
            ),
            _ => format!(
                "Cinematic 3D motion graphics B-roll of {subject}, macro-to-medium shot, shallow depth of field, \
                 soft directional light, subtle camera tilt and smooth zoom, editorial documentary grade, \
                 vertical 9:16 short-form, 4k, 60fps."
            ),
        }
    };

    let out = if hint.is_empty() || hint.len() < 40 {
        core
    } else {
        format!("{core} Extra detail: {hint}")
    };
    out.chars().take(if behind { 900 } else { 720 }).collect()
}

fn infer_kind(visual: &str, query: &str, style_id: Option<&str>) -> String {
    let blob = format!("{visual} {query}").to_lowercase();
    if ["jam", "clock", "waktu", "timer", "countdown"]
        .iter()
        .any(|k| blob.contains(k))
    {
        return "clock".into();
    }
    if ["chart", "grafik", "saham", "candlestick", "monitor", "ticker", "stock"]
        .iter()
        .any(|k| blob.contains(k))
    {
        return "chart".into();
    }
    if ["ui", "app", "dokumen", "laporan", "screen", "interface"]
        .iter()
        .any(|k| blob.contains(k))
    {
        return "ui".into();
    }
    if ["persen", "%", "angka", "number", "statistik"]
        .iter()
        .any(|k| blob.contains(k))
    {
        return "number".into();
    }
    if ["badge", "pill", "label", "tag"]
        .iter()
        .any(|k| blob.contains(k))
    {
        return "badge".into();
    }
    match style_id.unwrap_or("") {
        "ae_finance_monitor" => "chart".into(),
        "ae_clock_kinetic" => "clock".into(),
        "ae_snipp_punch" => "ui".into(),
        _ => "broll".into(),
    }
}

fn default_mode_for_kind(kind: &str) -> &'static str {
    match kind {
        "chart" | "clock" | "number" | "badge" => "behind",
        "ui" => "card", // dokumen kertas sering di depan / card
        _ => "full",
    }
}

fn default_mode_for_kind_style(kind: &str, style_id: Option<&str>) -> &'static str {
    match style_id.unwrap_or("") {
        "ae_finance_monitor" | "ae_clock_kinetic" => match kind {
            "ui" => "behind", // di style depth, UI juga di belakang kepala
            "broll" => "behind",
            _ => default_mode_for_kind(kind),
        },
        "ae_snipp_punch" => match kind {
            "ui" | "number" => "card",
            "badge" => "sticker",
            _ => "full",
        },
        _ => default_mode_for_kind(kind),
    }
}

/// Ubah jawaban AI menjadi slot kosong yang selaras kata, tidak tumpang tindih.
pub fn parse_slots(v: &Value, words: &[WordTimestamp], clip_ms: u32) -> Vec<BrollSlot> {
    parse_slots_for_style(v, words, clip_ms, None)
}

pub fn parse_slots_for_style(
    v: &Value,
    words: &[WordTimestamp],
    clip_ms: u32,
    style_id: Option<&str>,
) -> Vec<BrollSlot> {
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
            let ew = s
                .get("end_word")
                .and_then(|e| e.as_u64())
                .map(|e| e as usize)
                .unwrap_or(sw);
            if sw >= n {
                return None;
            }
            let start = words[sw].start_ms;
            let end = words[ew.clamp(sw, n - 1)].end_ms;
            let query_en = clip_text(s.get("query_en").and_then(|q| q.as_str()), 60);
            let visual = clip_text(s.get("visual").and_then(|q| q.as_str()), 160);
            if query_en.is_empty() && visual.is_empty() {
                return None;
            }
            let pick = |k: &str, allowed: &[&str], def: &str| {
                s.get(k)
                    .and_then(|x| x.as_str())
                    .filter(|x| allowed.contains(x))
                    .unwrap_or(def)
                    .to_string()
            };
            let kind_raw = s.get("kind").and_then(|x| x.as_str()).unwrap_or("");
            let kind = if ASSET_KINDS.contains(&kind_raw) {
                kind_raw.to_string()
            } else {
                infer_kind(&visual, &query_en, style_id)
            };
            let mode_default = default_mode_for_kind_style(&kind, style_id);
            let generate_hint = clip_text(s.get("generate_hint").and_then(|q| q.as_str()), 720);
            Some(BrollSlot {
                start_ms: start,
                end_ms: end,
                mode: pick("mode", BROLL_MODES, mode_default),
                kind,
                query_local: clip_text(s.get("query_local").and_then(|q| q.as_str()), 60),
                reason: clip_text(s.get("reason").and_then(|q| q.as_str()), 180),
                look: pick("look", &["none", "bw", "vintage"], "none"),
                spoken: String::new(),
                visual,
                query_en,
                generate_hint,
            })
        })
        .collect();
    normalize(slots, words, clip_ms)
}

fn normalize(mut slots: Vec<BrollSlot>, words: &[WordTimestamp], clip_ms: u32) -> Vec<BrollSlot> {
    slots.sort_by_key(|s| s.start_ms);
    let mut out: Vec<BrollSlot> = Vec::new();
    let mut behind_side = false;
    for mut s in slots {
        s.start_ms = s.start_ms.max(HOOK_GUARD_MS);
        if let Some(prev) = out.last() {
            let collage = prev.mode == "behind" && s.mode == "behind";
            if collage {
                // Collage belakang kepala: boleh overlap, tapi geser mulai ≥400ms.
                s.start_ms = s.start_ms.max(prev.start_ms.saturating_add(400));
            } else {
                s.start_ms = s.start_ms.max(prev.end_ms + MIN_GAP_MS);
            }
        }
        let max_dur = if s.mode == "behind" {
            MAX_BEHIND_SLOT_MS
        } else {
            MAX_SLOT_MS
        };
        s.end_ms = s
            .end_ms
            .clamp(s.start_ms + MIN_SLOT_MS, s.start_ms + max_dur)
            .min(clip_ms);
        if s.end_ms < s.start_ms + MIN_SLOT_MS * 2 / 3 {
            continue;
        }
        s.spoken = spoken(words, s.start_ms, s.end_ms);
        // Angka/dokumen full → card; chart finance tanpa cutaway → behind
        if matches!(s.kind.as_str(), "ui" | "number") && s.mode == "full" {
            s.mode = "card".into();
        }
        if matches!(s.kind.as_str(), "chart" | "badge") && s.mode == "sticker" {
            s.mode = "behind".into();
        }
        // Alternating hint sides encoded in visual for editor defaults (x left/right).
        if s.mode == "behind" {
            behind_side = !behind_side;
            if !s.visual.contains("left") && !s.visual.contains("right") {
                s.visual = format!(
                    "{} ({})",
                    s.visual,
                    if behind_side { "left of head" } else { "right of head" }
                );
            }
            // Perpanjang sedikit bila AI memberi slot pendek — biar fade + stretch sempat terasa.
            if s.end_ms - s.start_ms < 3200 {
                s.end_ms = (s.start_ms + 4200).min(clip_ms).max(s.end_ms);
            }
        }
        s.generate_hint = enrich_cinematic_prompt_for_mode(
            &s.kind,
            &s.mode,
            &s.visual,
            &s.spoken,
            &s.generate_hint,
        );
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

fn rule_kind_for_word(key: &str, style_id: Option<&str>) -> (&'static str, &'static str) {
    let k = key.to_lowercase();
    if ["jam", "waktu", "menit", "tahun", "bulan", "deadline", "time", "clock"]
        .iter()
        .any(|x| k.contains(x))
    {
        return ("clock", "behind");
    }
    if ["saham", "harga", "chart", "grafik", "investasi", "cuan", "uang", "aset", "profit", "market", "short"]
        .iter()
        .any(|x| k.contains(x))
    {
        return ("chart", "behind");
    }
    if ["persen", "angka", "data", "statistik"]
        .iter()
        .any(|x| k.contains(x))
    {
        return ("number", "behind");
    }
    match style_id.unwrap_or("") {
        "ae_finance_monitor" => ("chart", "behind"),
        "ae_clock_kinetic" => ("clock", "behind"),
        "ae_snipp_punch" => ("ui", "card"),
        _ => ("broll", "full"),
    }
}

/// Cadangan tanpa AI: slot kosong per ~7 detik pada kata konten.
pub fn rule_based_slots(words: &[WordTimestamp], clip_ms: u32) -> Vec<BrollSlot> {
    rule_based_slots_for_style(words, clip_ms, None)
}

pub fn rule_based_slots_for_style(
    words: &[WordTimestamp],
    clip_ms: u32,
    style_id: Option<&str>,
) -> Vec<BrollSlot> {
    let window = 7000u32;
    let mut slots = Vec::new();
    let mut t = 2500u32;
    while t + MIN_SLOT_MS < clip_ms {
        let best = words
            .iter()
            .filter(|w| w.start_ms >= t && w.start_ms < t + window)
            .map(|w| {
                (
                    w,
                    w.word
                        .trim_matches(|c: char| !c.is_alphanumeric())
                        .to_lowercase(),
                )
            })
            .filter(|(_, k)| k.chars().count() >= 5 && !STOPWORDS.contains(&k.as_str()))
            .max_by_key(|(_, k)| k.chars().count());
        if let Some((w, key)) = best {
            let (kind, mode) = rule_kind_for_word(&key, style_id);
            let visual = match kind {
                "chart" => format!("3D finance monitor / candlestick about “{key}”"),
                "clock" => format!("3D floating clock / countdown for “{key}”"),
                "ui" => format!("White paper document / report card about “{key}”"),
                "number" => format!("Oversized percentage / statistic “{key}”"),
                _ => format!("Supporting B-roll for “{key}”"),
            };
            slots.push(BrollSlot {
                start_ms: w.start_ms,
                end_ms: w.start_ms + 2600,
                mode: mode.into(),
                kind: kind.into(),
                visual: visual.clone(),
                query_en: key.clone(),
                query_local: key.clone(),
                reason: "Kata kunci konten — generate aset dengan prompt di generate_hint".into(),
                look: "none".into(),
                spoken: String::new(),
                generate_hint: String::new(), // diisi enrich di normalize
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
                word: if i % 9 == 4 {
                    format!("perpustakaan{i}")
                } else {
                    "kita".into()
                },
                start_ms: i * 400,
                end_ms: i * 400 + 350,
            })
            .collect()
    }

    #[test]
    fn ai_slots_are_aligned_clamped_and_spaced() {
        let w = words(100);
        let v = json!({ "slots": [
            { "start_word": 0, "end_word": 2, "kind": "broll", "mode": "full", "visual": "otak", "generate_hint": "brain 3d", "query_en": "brain" },
            { "start_word": 5, "end_word": 40, "mode": "weird", "visual": "kota", "generate_hint": "city", "query_en": "city" },
            { "start_word": 12, "end_word": 14, "kind": "ui", "mode": "card", "visual": "arsip", "generate_hint": "archive ui", "query_en": "archive", "look": "bw" },
            { "start_word": 999, "end_word": 1000, "visual": "x", "query_en": "x" }
        ]});
        let s = parse_slots(&v, &w, 40_000);
        assert_eq!(s.len(), 3);
        assert_eq!(s[0].start_ms, HOOK_GUARD_MS, "tidak menutup hook pembuka");
        assert_eq!(s[1].mode, "full", "mode tak dikenal jadi full");
        assert!(s[1].end_ms - s[1].start_ms <= MAX_SLOT_MS);
        assert!(s[2].start_ms >= s[1].end_ms + MIN_GAP_MS);
        assert_eq!(s[2].look, "bw");
        assert_eq!(s[2].kind, "ui");
        assert!(!s[0].spoken.is_empty());
        assert!(!s[0].generate_hint.is_empty());
    }

    #[test]
    fn finance_style_infers_chart_slots() {
        let w = vec![
            WordTimestamp { word: "harga".into(), start_ms: 2000, end_ms: 2300 },
            WordTimestamp { word: "saham".into(), start_ms: 2400, end_ms: 2800 },
            WordTimestamp { word: "naik".into(), start_ms: 2900, end_ms: 3200 },
        ];
        // pad so normalize has room
        let mut all = words(40);
        all.splice(5..8, w);
        let s = rule_based_slots_for_style(&all, 20_000, Some("ae_finance_monitor"));
        assert!(s.iter().any(|x| x.kind == "chart" || x.generate_hint.contains("chart")));
    }

    #[test]
    fn rule_based_picks_content_words() {
        let w = words(100);
        let s = rule_based_slots(&w, 40_000);
        assert!(s.len() >= 3);
        assert!(s.iter().all(|x| x.query_en.starts_with("perpustakaan")));
    }

    #[test]
    fn cinematic_prompt_matches_document_style() {
        let p = enrich_cinematic_prompt(
            "ui",
            "laporan instruktur 56.6%",
            "56.6% of instructors",
            "",
        );
        assert!(p.to_lowercase().contains("paper"));
        assert!(p.contains("56.6") || p.contains("emerald"));
        assert!(p.contains("9:16"));
        assert!(p.to_lowercase().contains("4k"));
        assert!(p.len() > 180);
    }

    #[test]
    fn behind_prompt_is_newspaper_parallax_depth() {
        let p = enrich_cinematic_prompt_for_mode(
            "chart",
            "behind",
            "candlestick (left of head)",
            "harga saham naik 12%",
            "",
        );
        let low = p.to_lowercase();
        assert!(low.contains("newspaper") || low.contains("parallax"), "{p}");
        assert!(low.contains("halftone") || low.contains("bokeh") || low.contains("dark"), "{p}");
        assert!(low.contains("talking") || low.contains("behind") || low.contains("overlay"), "{p}");
        assert!(p.contains("9:16") || p.contains("4k"));
    }

    #[test]
    fn behind_hint_keeps_newspaper_style_when_already_rich() {
        let raw = "3D motion graphics background of monochrome black and white financial newspaper clippings, \
             floating percentage numbers like \"0.56%\", and minimalist candlestick charts arranged in a 3D parallax space. \
             Subtle halftone dot texture, shallow depth of field with soft bokeh blur, low-key dark moody lighting, \
             slow smooth camera pan and subtle tilt, dark background overlay aesthetic, 4k, 60fps.";
        let p = enrich_cinematic_prompt_for_mode("number", "behind", "12%", "naik 12 persen", raw);
        assert!(p.to_lowercase().contains("newspaper"));
        assert!(p.to_lowercase().contains("parallax"));
    }
}
