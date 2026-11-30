//! Tipografi "kinetic_lockups" untuk template Quote Serif Kinetic Card:
//! - Blok 1–4 kata terjangkar di dalam kartu 4:3 (band Y ~46–58% tinggi kartu, hindari wajah).
//! - 6 pola lockup:
//!   1. `kicker_keyword_offset` (~60%): kata kecil (sans bold) kiri-atas + kata kunci besar (serif kontras tinggi) kanan-bawah
//!   2. `glow_gold_word` (maks 1/klip): serif caps ber-tracking lebar warna #FBF1BB + glow emas #F5C518 + tracking_out_glow
//!   3. `punch_full_width` (maks 1/klip): 1-2 kata punch selebar 95% kartu dengan punch_expand 270ms
//!   4. `cascade_decay` (maks 1/klip): 3 baris turun skala 100% / 60% / 45%
//!   5. `micro_caps_single`: 1 kata serif caps kecil dengan tracking sangat lebar
//!   6. `italic_whisper`: serif italic kecil tanpa kata kunci
//! - Pembungkus `[KURUNG]` (~1 dari 3 blok) dan `"KUTIP"` (maks 1/klip) dengan `letter_wipe`.
//! - Pembuka blok pertama memakai `text_enter_type` (~33 char/s + kursor `|`); keluar semua blok hard cut.

use clipforge_motion::style::{ClipStyle, TypographyRules};

use crate::caption::{format_ass_time, rgb_to_ass_color, CaptionPage, CaptionWord};
use crate::caption_lockup::{norm, STOPWORDS};
use crate::motion_scene::{font_scale, measure_text_width};
use crate::transform::{CARD_INSET_ASPECT, CARD_INSET_WIDTH_PCT};

const SMALL_FUNC_WORDS: &[&str] = &[
    "a", "an", "the", "to", "of", "in", "on", "at", "for", "is", "are", "was", "were", "be",
    "been", "am", "it", "its", "you", "your", "i", "we", "he", "she", "they", "them", "their",
    "my", "me", "us", "our", "what", "that", "this", "will", "would", "can", "could", "should",
    "or", "but", "so", "if", "as", "by", "from", "with", "not", "just", "than", "then", "there",
    "when", "who", "how", "all", "into", "about", "very", "really", "every", "some", "any",
    "has", "have", "had", "own", "also", "too", "yang", "dan", "di", "ke", "dari", "itu", "ini",
    "kalau", "jadi", "aja", "saja", "kan", "ya", "tapi", "atau", "untuk", "dengan", "pada",
    "ada", "adalah", "akan", "juga", "lagi", "sudah", "kita", "kamu", "aku", "saya", "dia",
    "mereka", "karena", "bahwa", "bisa", "harus", "mau", "terus", "lalu", "sama", "buat",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LockupKind {
    KickerKeywordOffset,
    GlowGoldWord,
    PunchFullWidth,
    CascadeDecay,
    MicroCapsSingle,
    ItalicWhisper,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WrapperKind {
    None,
    Bracket,
    Quotes,
}

/// Ukuran dasar font pada kanvas 1080×1920 (proporsional dengan referensi 576×1024).
fn scaled_sizes(res_x: u32, res_y: u32) -> (f64, f64, f64) {
    let k = res_x.min(res_y) as f64 / 576.0;
    // Referensi 576w: support=18px (cap~18 -> font~25), keyword=38px (font~52), punch=94px (font~128)
    let support = (24.0 * k).round();
    let keyword = (52.0 * k).round();
    let punch = (128.0 * k).round();
    (support, keyword, punch)
}

/// Baris `Style:` ASS untuk Quote Serif Kinetic Card.
pub fn styles(_t: &TypographyRules, res_x: u32, res_y: u32) -> String {
    let (sup, kw, punch) = scaled_sizes(res_x, res_y);
    let sup_s = (sup * font_scale("Montserrat Bold")).round();
    let kw_s = (kw * font_scale("Crimson Text")).round();
    let kw_it_s = (sup * 1.15 * font_scale("Playfair Display")).round();
    let br_s = (kw * 0.90 * font_scale("Archivo Black")).round();
    let punch_s = (punch * font_scale("Crimson Text")).round();
    let micro_s = (sup * 1.05 * font_scale("Crimson Text")).round();
    let gold_core = rgb_to_ass_color("#FFF7CC");
    let gold_halo = rgb_to_ass_color("#F5C518");

    let mut out = String::new();
    // QSup: small upright serif (used for 'and I was', 'walk', 'peripheral') with soft shadow
    out.push_str(&format!(
        "Style: QSup,Crimson Text,{kw_it_s},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H66000000&,0,0,0,0,100,100,0.5,0,1,0,1.5,5,0,0,0,1\n"
    ));
    // QSupSans: small sans bold (used above gold word e.g. 'time to become' & cascade)
    out.push_str(&format!(
        "Style: QSupSans,Montserrat Bold,{sup_s},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H66000000&,-1,0,0,0,100,100,0,0,1,0,1.5,5,0,0,0,1\n"
    ));
    // QKw: high-contrast upright serif keyword (white, soft shadow)
    out.push_str(&format!(
        "Style: QKw,Crimson Text,{kw_s},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H66000000&,-1,0,0,0,100,100,4,0,1,0,1.8,5,0,0,0,1\n"
    ));
    // QBracket: bold sans for [FORWARD]/[OFF]
    out.push_str(&format!(
        "Style: QBracket,Archivo Black,{br_s},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H66000000&,0,0,0,0,100,100,2,0,1,0,1.8,5,0,0,0,1\n"
    ));
    // QGoldHalo: golden outer glow layer
    out.push_str(&format!(
        "Style: QGoldHalo,Crimson Text,{kw_s},{gold_halo},{gold_halo},{gold_halo},&H00000000&,-1,0,0,0,100,100,7,0,1,2,0,5,0,0,0,1\n"
    ));
    // QGoldCore: warm gold core
    out.push_str(&format!(
        "Style: QGoldCore,Crimson Text,{kw_s},{gold_core},{gold_core},&H00000000&,&H00000000&,-1,0,0,0,100,100,7,0,1,0,0,5,0,0,0,1\n"
    ));
    // QPunch: full-card-width punch phrase
    out.push_str(&format!(
        "Style: QPunch,Crimson Text,{punch_s},&H00EAEAEA&,&H00EAEAEA&,&H00000000&,&H00000000&,-1,0,0,0,100,100,4,0,1,0,0,5,0,0,0,1\n"
    ));
    // QWhisper: small italic serif
    out.push_str(&format!(
        "Style: QWhisper,Playfair Display,{kw_it_s},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H00000000&,0,-1,0,0,100,100,1,0,1,0,0,5,0,0,0,1\n"
    ));
    // QMicro: wide-tracked small serif caps
    out.push_str(&format!(
        "Style: QMicro,Crimson Text,{micro_s},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H00000000&,-1,0,0,0,100,100,14,0,1,0,0,5,0,0,0,1\n"
    ));
    out
}

fn is_small_word(w: &str) -> bool {
    let n = norm(w);
    n.is_empty() || SMALL_FUNC_WORDS.contains(&n.as_str()) || STOPWORDS.contains(&n.as_str())
}

fn clean_word(w: &str) -> String {
    w.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'' && c != '-')
        .to_string()
}

fn pick_keyword_index(words: &[&CaptionWord], chosen: &[String]) -> usize {
    // Prefer the LAST chosen/content word in the block so support words always precede the keyword
    // (e.g. "and I was / LIKE", "time to become / A MAN", "walk / [FORWARD]").
    for (i, w) in words.iter().enumerate().rev() {
        let nw = norm(&w.text);
        if chosen.iter().any(|c| c == &nw) {
            return i;
        }
    }
    words
        .iter()
        .enumerate()
        .rev()
        .max_by_key(|(i, w)| {
            let bonus = if is_small_word(&w.text) { 0 } else { 100 };
            bonus + norm(&w.text).len() + (*i * 2)
        })
        .map(|(i, _)| i)
        .unwrap_or(0)
}

/// Kelompokkan kata menjadi blok 1–4 kata (durasi khas 0.6–1.7 s).
fn group_blocks<'a>(
    pages: &'a [CaptionPage],
    muted: impl Fn(f64) -> bool,
) -> Vec<Vec<&'a CaptionWord>> {
    let words: Vec<&CaptionWord> = pages
        .iter()
        .flat_map(|p| p.words.iter())
        .filter(|w| !w.text.trim().is_empty())
        .filter(|w| !muted((w.start_s + w.end_s) / 2.0))
        .collect();

    let mut blocks: Vec<Vec<&CaptionWord>> = Vec::new();
    for w in words {
        let split = match blocks.last() {
            None => true,
            Some(cur) => {
                let prev = *cur.last().unwrap();
                let gap = w.start_s - prev.end_s;
                let span = w.end_s - cur[0].start_s;
                let sent_end = prev.text.trim_end().ends_with(['.', '?', '!']);
                cur.len() >= 4 || gap >= 0.42 || span > 1.75 || sent_end
            }
        };
        if split {
            blocks.push(vec![w]);
        } else {
            blocks.last_mut().unwrap().push(w);
        }
    }
    blocks
}

fn ass_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('{', "\\{").replace('}', "\\}")
}

/// Hasilkan event ASS untuk semua blok `Quote Serif Kinetic Card`.
pub fn events(
    pages: &[CaptionPage],
    _style: &ClipStyle,
    chosen: &[String],
    res_x: u32,
    res_y: u32,
    face_cx: Option<f64>,
    muted: impl Fn(f64) -> bool,
) -> String {
    let blocks = group_blocks(pages, muted);
    if blocks.is_empty() {
        return String::new();
    }

    let (sup_sz, kw_sz, punch_sz) = scaled_sizes(res_x, res_y);
    let card_w = (res_x as f64 * CARD_INSET_WIDTH_PCT).round();
    let card_h = (card_w / CARD_INSET_ASPECT).round();
    let card_left = (res_x as f64 - card_w) / 2.0;
    let card_top = (res_y as f64 - card_h) / 2.0;

    // Band Y: 48–56% tinggi kartu (di bawah wajah yang di 10–40%, di atas pakaian gelap).
    let base_y = card_top + card_h * 0.52;
    let total_blocks = blocks.len();

    // Tentukan indeks blok untuk budget maks 1/klip: glow_gold, punch_full_width, cascade_decay, "quotes".
    let gold_idx = (total_blocks >= 3).then_some(1.min(total_blocks - 1));
    let punch_idx = (total_blocks >= 4).then(|| {
        blocks
            .iter()
            .enumerate()
            .skip(2)
            .filter(|(i, b)| Some(*i) != gold_idx && b.len() <= 2)
            .map(|(i, _)| i)
            .next()
            .unwrap_or((total_blocks * 2 / 3).min(total_blocks - 1))
    });
    let cascade_idx = (total_blocks >= 5).then(|| {
        blocks
            .iter()
            .enumerate()
            .skip(2)
            .filter(|(i, b)| Some(*i) != gold_idx && Some(*i) != punch_idx && b.len() >= 3)
            .map(|(i, _)| i)
            .next()
    }).flatten();
    let quotes_idx = (total_blocks >= 3).then(|| {
        blocks
            .iter()
            .enumerate()
            .skip(1)
            .filter(|(i, _)| Some(*i) != gold_idx && Some(*i) != punch_idx && Some(*i) != cascade_idx)
            .map(|(i, _)| i)
            .next()
    }).flatten();

    // Posisi X variasi (hindari wajah di tengah/kiri jika ada face_cx).
    let open_x_fracs: [f64; 3] = match face_cx {
        Some(fc) if fc < 0.45 => [0.56, 0.62, 0.48],
        Some(fc) if fc > 0.55 => [0.42, 0.36, 0.50],
        _ => [0.50, 0.43, 0.58],
    };

    let mut out = String::new();
    let mut bracket_count = 0usize;

    for (b_idx, blk) in blocks.iter().enumerate() {
        let t_start = blk[0].start_s;
        let last_end = blk.last().unwrap().end_s;
        let next_start = blocks
            .get(b_idx + 1)
            .map(|nb| nb[0].start_s)
            .unwrap_or(last_end + 0.65);
        // Hard cut: jangan pernah overlap ke blok berikutnya, tapi beri hold wajar.
        let t_end = (last_end + 0.25).min(next_start - 0.02).max(t_start + 0.35);

        let kind = if Some(b_idx) == gold_idx {
            LockupKind::GlowGoldWord
        } else if Some(b_idx) == punch_idx {
            LockupKind::PunchFullWidth
        } else if Some(b_idx) == cascade_idx {
            LockupKind::CascadeDecay
        } else if blk.len() == 1 && is_small_word(&blk[0].text) {
            LockupKind::MicroCapsSingle
        } else if blk.len() <= 2 && blk.iter().all(|w| is_small_word(&w.text)) && b_idx > 0 {
            LockupKind::ItalicWhisper
        } else {
            LockupKind::KickerKeywordOffset
        };

        let wrapper = if Some(b_idx) == quotes_idx && kind == LockupKind::KickerKeywordOffset {
            WrapperKind::Quotes
        } else if kind == LockupKind::KickerKeywordOffset
            && b_idx > 0
            && b_idx % 3 == 2
            && bracket_count < (total_blocks / 3).max(1)
        {
            bracket_count += 1;
            WrapperKind::Bracket
        } else {
            WrapperKind::None
        };

        let anchor_x = match kind {
            LockupKind::PunchFullWidth | LockupKind::GlowGoldWord => card_left + card_w * 0.50,
            _ => card_left + card_w * open_x_fracs[b_idx % open_x_fracs.len()],
        };
        let end_str = format_ass_time(t_end);

        match kind {
            LockupKind::GlowGoldWord => {
                let kw_i = pick_keyword_index(blk, chosen);
                let kw_text = clean_word(&blk[kw_i].text).to_uppercase();
                let sup_text: String = blk
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != kw_i)
                    .map(|(_, w)| clean_word(&w.text).to_lowercase())
                    .collect::<Vec<_>>()
                    .join(" ");

                let kw_y = base_y + kw_sz * 0.28;
                let sup_y = kw_y - kw_sz * 0.68;

                if !sup_text.is_empty() {
                    let sup_start = format_ass_time(t_start);
                    out.push_str(&format!(
                        "Dialogue: 2,{sup_start},{end_str},QSupSans,,0,0,0,,{{\\an5\\pos({anchor_x:.1},{sup_y:.1})}}{}\n",
                        ass_escape(&sup_text)
                    ));
                }
                let kw_start = format_ass_time(blk[kw_i].start_s);
                // Tracking_out_glow: huruf merenggang mulus via \fsp (tanpa distorsi) + 2-layer glow emas
                out.push_str(&format!(
                    "Dialogue: 0,{kw_start},{end_str},QGoldHalo,,0,0,0,,{{\\an5\\pos({anchor_x:.1},{kw_y:.1})\\blur32\\alpha&HB8&\\fsp4\\t(0,800,0.45,\\fsp16\\alpha&H98&)}}{}\n",
                    ass_escape(&kw_text)
                ));
                out.push_str(&format!(
                    "Dialogue: 1,{kw_start},{end_str},QGoldHalo,,0,0,0,,{{\\an5\\pos({anchor_x:.1},{kw_y:.1})\\blur16\\alpha&H65&\\fsp4\\t(0,800,0.45,\\fsp16\\alpha&H40&)}}{}\n",
                    ass_escape(&kw_text)
                ));
                out.push_str(&format!(
                    "Dialogue: 2,{kw_start},{end_str},QGoldCore,,0,0,0,,{{\\an5\\pos({anchor_x:.1},{kw_y:.1})\\fsp4\\t(0,800,0.45,\\fsp16)}}{}\n",
                    ass_escape(&kw_text)
                ));
            }
            LockupKind::PunchFullWidth => {
                let phrase: String = blk
                    .iter()
                    .map(|w| clean_word(&w.text).to_uppercase())
                    .collect::<Vec<_>>()
                    .join(" ");
                let est_w = measure_text_width(&phrase, punch_sz, "Crimson Text")
                    .unwrap_or_else(|| phrase.len() as f64 * punch_sz * 0.55)
                    .max(1.0);
                let target_scale = ((card_w * 0.92) / est_w * 100.0).clamp(55.0, 105.0);
                let s_str = format_ass_time(t_start);
                // Punch expand: melebar dari kecil ke ~95% lebar kartu dalam 270ms + alpha smooth
                out.push_str(&format!(
                    "Dialogue: 2,{s_str},{end_str},QPunch,,0,0,0,,{{\\an5\\pos({anchor_x:.1},{base_y:.1})\\fscx10\\fscy10\\alpha&H99&\\t(0,90,\\alpha&H00&)\\t(0,270,0.4,\\fscx{target_scale:.0}\\fscy{target_scale:.0})}}{}\n",
                    ass_escape(&phrase)
                ));
            }
            LockupKind::CascadeDecay => {
                let lines: Vec<String> = blk.iter().take(3).map(|w| clean_word(&w.text).to_lowercase()).collect();
                let scales = [100.0, 62.0, 46.0];
                let line_h = sup_sz * 1.15;
                for (li, (word, txt)) in blk.iter().take(3).zip(lines.iter()).enumerate() {
                    let s_str = format_ass_time(word.start_s);
                    let y = base_y - line_h + (li as f64) * (line_h * 0.85);
                    let x_off = (li as f64 - 1.0) * (res_x as f64 * 0.025);
                    let sc = scales[li];
                    out.push_str(&format!(
                        "Dialogue: 2,{s_str},{end_str},QSup,,0,0,0,,{{\\an5\\pos({:.1},{y:.1})\\fscx{sc:.0}\\fscy{sc:.0}}}{}\n",
                        anchor_x + x_off,
                        ass_escape(txt)
                    ));
                }
            }
            LockupKind::MicroCapsSingle => {
                let txt = clean_word(&blk[0].text).to_uppercase();
                let s_str = format_ass_time(t_start);
                out.push_str(&format!(
                    "Dialogue: 2,{s_str},{end_str},QMicro,,0,0,0,,{{\\an5\\pos({anchor_x:.1},{base_y:.1})}}{}\n",
                    ass_escape(&txt)
                ));
            }
            LockupKind::ItalicWhisper => {
                for (wi, w) in blk.iter().enumerate() {
                    let s_str = format_ass_time(w.start_s);
                    let y = base_y + (wi as f64 - 0.5) * sup_sz * 1.05;
                    let x = anchor_x + (wi as f64 - 0.5) * res_x as f64 * 0.04;
                    out.push_str(&format!(
                        "Dialogue: 2,{s_str},{end_str},QWhisper,,0,0,0,,{{\\an5\\pos({x:.1},{y:.1})}}{}\n",
                        ass_escape(&clean_word(&w.text).to_lowercase())
                    ));
                }
            }
            LockupKind::KickerKeywordOffset => {
                let kw_i = pick_keyword_index(blk, chosen);
                let raw_kw = clean_word(&blk[kw_i].text);
                let kw_core = if b_idx % 2 == 0 {
                    raw_kw.to_uppercase()
                } else {
                    raw_kw.to_lowercase()
                };
                let (kw_style, kw_formatted) = match wrapper {
                    WrapperKind::Bracket => (
                        "QBracket",
                        format!(
                            "{{\\alpha&H66&}}[{{\\alpha&H00&}}{}{{\\alpha&H66&}}]{{\\alpha&H00&}}",
                            ass_escape(&kw_core)
                        ),
                    ),
                    WrapperKind::Quotes => (
                        "QKw",
                        format!(
                            "{{\\alpha&H66&}}\"{{\\alpha&H00&}}{}{{\\alpha&H66&}}\"{{\\alpha&H00&}}",
                            ass_escape(&kw_core)
                        ),
                    ),
                    WrapperKind::None => ("QKw", ass_escape(&kw_core)),
                };

                // Hanya kata-kata sebelum kata kunci yang jadi kicker di atas (agar urutan baca selalu atas → bawah)
                let sup_words: Vec<&CaptionWord> = blk[..kw_i].to_vec();

                let kw_y = base_y + kw_sz * 0.28;
                let kw_x = anchor_x + res_x as f64 * 0.04;

                // Kata pendukung kecil di kiri-atas kata kunci
                if !sup_words.is_empty() {
                    let sup_text: String = sup_words
                        .iter()
                        .map(|w| clean_word(&w.text).to_lowercase())
                        .collect::<Vec<_>>()
                        .join(" ");
                    let sup_y = kw_y - kw_sz * 0.78;
                    let sup_x = (anchor_x - res_x as f64 * 0.05).max(card_left + card_w * 0.12);

                    if b_idx == 0 {
                        // Pembuka blok pertama: text_enter_type (~33 chars/s dengan kursor '|')
                        let chars: Vec<char> = sup_text.chars().collect();
                        let step_s = (0.27 / chars.len().max(1) as f64).max(0.025);
                        for ci in 1..=chars.len() {
                            let c_start = t_start + (ci - 1) as f64 * step_s;
                            let c_end = if ci == chars.len() {
                                t_end
                            } else {
                                (t_start + ci as f64 * step_s).min(t_end)
                            };
                            let partial: String = chars[..ci].iter().collect();
                            let with_cursor = if ci < chars.len() {
                                format!("{partial}|")
                            } else {
                                partial
                            };
                            out.push_str(&format!(
                                "Dialogue: 2,{},{},QSup,,0,0,0,,{{\\an4\\pos({sup_x:.1},{sup_y:.1})}}{}\n",
                                format_ass_time(c_start),
                                format_ass_time(c_end),
                                ass_escape(&with_cursor)
                            ));
                        }
                    } else {
                        // Word pop pada onset ucapan (muncul keras tanpa fade, kumulatif dalam blok)
                        for wi in 0..sup_words.len() {
                            let w_start = sup_words[wi].start_s;
                            let w_end = if wi + 1 < sup_words.len() {
                                sup_words[wi + 1].start_s.min(t_end).max(w_start + 0.04)
                            } else {
                                t_end
                            };
                            let prefix: String = sup_words[..=wi]
                                .iter()
                                .map(|w| clean_word(&w.text).to_lowercase())
                                .collect::<Vec<_>>()
                                .join(" ");
                            out.push_str(&format!(
                                "Dialogue: 2,{},{},QSup,,0,0,0,,{{\\an4\\pos({sup_x:.1},{sup_y:.1})}}{}\n",
                                format_ass_time(w_start),
                                format_ass_time(w_end),
                                ass_escape(&prefix)
                            ));
                        }
                    }
                }

                // Kata kunci besar: masuk halus 110ms (scale 90%→100% + alpha) + tracking drift lembut (tanpa masking)
                let kw_start_s = blk[kw_i].start_s;
                let kw_start = format_ass_time(kw_start_s);
                let kw_dur_ms = ((t_end - kw_start_s) * 1000.0).max(250.0).round() as u32;
                out.push_str(&format!(
                    "Dialogue: 2,{kw_start},{end_str},{kw_style},,0,0,0,,{{\\an5\\pos({kw_x:.1},{kw_y:.1})\\fscx90\\fscy90\\alpha&H80&\\fsp3\\t(0,110,0.4,\\fscx100\\fscy100\\alpha&H00&)\\t(0,{kw_dur_ms},\\fsp8)}}{kw_formatted}\n"
                ));
            }
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_pages() -> Vec<CaptionPage> {
        let mk = |t: &str, a: f64, b: f64| CaptionWord {
            idx: 0,
            text: t.into(),
            start_s: a,
            end_s: b,
            interpolated: false,
        };
        vec![CaptionPage {
            id: 0,
            start_s: 0.37,
            end_s: 14.8,
            text: String::new(),
            words: vec![
                mk("and", 0.37, 0.50),
                mk("I", 0.50, 0.60),
                mk("was", 0.60, 0.75),
                mk("like", 0.75, 1.13),
                mk("time", 1.63, 1.83),
                mk("to", 1.83, 2.00),
                mk("become", 2.00, 2.25),
                mk("man", 2.25, 3.03),
                mk("walk", 3.53, 3.80),
                mk("forward", 3.80, 5.23),
                mk("get", 10.9, 11.2),
                mk("it", 11.2, 12.0),
            ],
        }]
    }

    #[test]
    fn quote_card_styles_and_events_cover_lockups() {
        let style: ClipStyle = serde_json::from_str(include_str!(
            "../../motion/styles/quote_serif_kinetic_card.json"
        ))
        .expect("parse quote_serif_kinetic_card.json");
        let st = styles(&style.typography, 1080, 1920);
        assert!(st.contains("Style: QGoldCore,Crimson Text"));
        assert!(st.contains("Style: QPunch,Crimson Text"));

        let ev = events(
            &sample_pages(),
            &style,
            &["man".into(), "forward".into()],
            1080,
            1920,
            Some(0.45),
            |_| false,
        );
        assert!(ev.contains("QSup"), "harus ada support text: {ev}");
        assert!(ev.contains("QGoldCore"), "harus ada kata emas: {ev}");
        assert!(ev.contains("QPunch"), "harus ada punch expand: {ev}");
        assert!(ev.contains("\\fscx90\\fscy90"), "harus ada smooth pop-in kata kunci: {ev}");
        assert!(ev.contains("\\alpha&H66&"), "harus ada pembungkus [kurung]/\"kutip\" lembut: {ev}");
    }
}
