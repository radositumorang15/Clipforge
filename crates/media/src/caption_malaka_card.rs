//! Tipografi "malaka_card" — 1:1 parity hasil 20 pass audit frame-per-frame 24fps referensi Malaka:
//!
//! Font terverifikasi pixel-for-pixel terhadap frame asli `sakit / hati sama`:
//! **`Times New Roman` Bold (`Bold=-1`, condensed `ScaleX=84..90`, tight negative tracking)**
//! dengan `Times New Roman` Bold Italic untuk istilah asing.
//!
//! 9 pola editorial otentik:
//! 1. `SoloHeroWords` (`00:00–00:03`, `00:46–00:50`): 1 kata BESAR (`0.170*card_w`) per ketukan (`\fad(35,0)`)
//! 2. `BigEditorialStack` (`00:04–00:05`: `sakit / hati sama / orang`): 2–3 baris BESAR (`0.148*card_w`, leading ketat `0.78×`, ease-out `120ms` per kata)
//! 3. `CleanBottomRunning` (`00:34–01:14`): backbone naratif 1–2 baris rapi di bawah kartu (`y=0.84`, ease-out `140ms` per kata)
//! 4. `DualZoneHeadlineAndSub` (`00:08–00:11`): headline 2 baris sudut gelap atas + kalimat 1 baris bawah dengan kata kunci merah `#E11D2E`
//! 5. `TopCornerEditorialStack` (`00:25–00:34`): tumpukan editorial rata-kiri sudut gelap atas (ease-out `190ms` per kata)
//! 6. `TopPhraseCrimsonPair` (`00:06–00:08`): frasa konteks atas + 2 kata kunci kapital merah besar bertingkat kiri/kanan bawah
//! 7. `SeamlessWordBoxStack` (`00:11–00:13`: `DAN ITU / BUKAN HAL YANG / BURUK / GITU`): blok potongan koran putih di sudut KIRI-ATAS (`x=5%, y=8%`),
//!    0px gap vertikal antar baris, abutment piksel bulat tanpa seam overlap, skala berjenjang `[1.05, 0.82, 1.22, 1.58]`, fade ease-out `150ms`
//! 8. `HeadlineAndWhiteRibbonWipe` (`00:15.8–00:18.6`): frasa atas + sapuan highlighter putih 2-tahap ease-out (`accel=0.36`, `640ms`) di atas teks gelap
//! 9. `KickerHeroStack` (`00:22–00:24`): baris kicker kecil + 1 kata hero serif besar di bawah (`140ms` ease-out fade)

use clipforge_motion::style::{ClipStyle, TypographyRules};

use crate::caption::{format_ass_time, rgb_to_ass_color, CaptionPage};
use crate::caption_lockup::{norm, STOPWORDS};
use crate::transform::{CARD_INSET_ASPECT, CARD_INSET_WIDTH_PCT};

const FOREIGN_ITALIC_WORDS: &[&str] = &[
    "self", "interest", "incentive", "disincentive", "therefore", "there", "expect", "hammer",
    "natural", "concept", "mindset", "feedback", "tradeoff", "system", "value", "impact",
    "survive", "normal", "real", "toxic", "mind", "focus", "skill", "fair", "fairness",
    "power", "hero", "ending", "story", "character", "and", "for", "in",
];

/// Kata filler & pronomina percakapan Indonesia yang TIDAK boleh dijadikan sorotan merah/hero.
const MALAKA_STOPWORDS: &[&str] = &[
    "lu", "lo", "gue", "gua", "aku", "kita", "kami", "dia", "mereka", "kalian", "kamu", "anda",
    "kalau", "kalo", "gak", "ga", "nggak", "enggak", "tidak", "bukan", "jangan",
    "kan", "loh", "sih", "si", "ya", "iya", "tuh", "nih", "aja", "saja", "dong", "deh", "kok", "lah", "nah", "wah", "oh", "eh",
    "itu", "ini", "yang", "yg", "dan", "di", "ke", "dari", "sama", "tapi", "tetapi", "buat", "untuk", "utk",
    "bisa", "ada", "jadi", "jadinya", "kayak", "kaya", "gitu", "gini", "banget", "juga", "lagi", "terus", "trus",
    "cuma", "cuman", "udah", "sudah", "belum", "masih", "sedang", "mau", "tau", "tahu", "bilang", "emang", "memang",
    "apa", "kenapa", "gimana", "berapa", "mana", "siapa", "kapan", "semua", "hanya", "lebih", "paling", "sangat",
    "dengan", "dgn", "pada", "oleh", "sebagai", "adalah", "akan", "bila", "jika", "agar", "supaya",
    "karena", "soalnya", "setelah", "sebelum", "bahwa", "disitu", "disini", "menurut", "secara", "sendiri",
    "punya", "dapet", "dapat", "lihat", "liat", "orang", "nya", "padahal", "misalnya", "beberapa",
    "malah", "harus", "bakal", "pernah", "selama", "akhirnya", "tadi", "tadinya", "benar", "bener",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MalakaPattern {
    SoloHeroWords,
    BigEditorialStack,
    CleanBottomRunning,
    DualZoneHeadlineAndSub,
    TopCornerEditorialStack,
    TopPhraseCrimsonPair,
    SeamlessWordBoxStack,
    HeadlineAndWhiteRibbonWipe,
    KickerHeroStack,
}

#[derive(Debug, Clone, Copy)]
struct CardSizes {
    solo_fs: f64,
    big_stack_fs: f64,
    running_fs: f64,
    corner_fs: f64,
    kicker_fs: f64,
    crimson_fs: f64,
    box_fs: f64,
    ribbon_fs: f64,
}

/// Ukuran font `Times New Roman Bold` terkalibrasi langsung 1:1 terhadap overlay `sakit / hati sama`
/// (`114px` pada kartu `768px` = `0.148 * card_w`) dan kalibrasi kotak putih `tnr_box_cal.png`.
fn card_sizes(res_x: u32) -> CardSizes {
    let card_w = res_x as f64 * CARD_INSET_WIDTH_PCT;
    CardSizes {
        solo_fs: (card_w * 0.170).round(),      // ~165px @1080w / 124px @810w
        big_stack_fs: (card_w * 0.148).round(), // ~144px @1080w / 108px @810w (EXACT `sakit / hati sama`)
        running_fs: (card_w * 0.060).round(),   // ~58px  @1080w / 44px  @810w
        corner_fs: (card_w * 0.082).round(),    // ~80px  @1080w / 60px  @810w
        kicker_fs: (card_w * 0.062).round(),    // ~60px  @1080w / 45px  @810w
        crimson_fs: (card_w * 0.132).round(),   // ~128px @1080w / 96px  @810w
        box_fs: (card_w * 0.056).round(),       // ~54px  @1080w / 41px  @810w (skala baris 0.82x..1.58x)
        ribbon_fs: (card_w * 0.044).round(),    // ~43px  @1080w / 32px  @810w
    }
}

pub fn styles(t: &TypographyRules, res_x: u32, _res_y: u32) -> String {
    let sz = card_sizes(res_x);
    let fg = rgb_to_ass_color(&t.color);
    let crimson = rgb_to_ass_color(t.accent_color.as_deref().unwrap_or("#E11D2E"));
    let k = res_x as f64 / 1080.0;
    let sh = (2.4 * k).max(1.4);
    let sh_sm = (1.5 * k).max(0.9);
    let ol = (0.35 * k).max(0.25);

    let mut out = String::new();
    // Teks hero besar (`MlSolo`, `MlBigStack`): pure white tanpa outline/shadow agar saat dikomposit
    // lewat `blend=all_mode=exclusion` di transform.rs menghasilkan efek liquid-glass persis Malaka
    // (putih gading di gelap, kaca biru-perak di kulit/tangan, abu gelap terbaca di baju putih).
    out.push_str(&format!(
        "Style: MlSolo,Times New Roman,{},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H00000000&,-1,0,0,0,84,100,{:.1},0,1,0,0,5,0,0,0,1\n",
        sz.solo_fs,
        -2.5 * k
    ));
    out.push_str(&format!(
        "Style: MlBigStack,Times New Roman,{},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H00000000&,-1,0,0,0,84,100,{:.1},0,1,0,0,5,0,0,0,1\n",
        sz.big_stack_fs,
        -2.4 * k
    ));
    out.push_str(&format!(
        "Style: MlStack,Times New Roman,{},{fg},{fg},&HA8000000&,&H58000000&,-1,0,0,0,88,100,{:.1},0,1,{ol:.1},{sh_sm:.1},5,0,0,0,1\n",
        sz.running_fs,
        -0.6 * k
    ));
    out.push_str(&format!(
        "Style: MlCorner,Times New Roman,{},{fg},{fg},&HA8000000&,&H58000000&,-1,0,0,0,86,100,{:.1},0,1,{ol:.1},{sh_sm:.1},5,0,0,0,1\n",
        sz.corner_fs,
        -1.2 * k
    ));
    out.push_str(&format!(
        "Style: MlKicker,Times New Roman,{},{fg},{fg},&HA8000000&,&H58000000&,-1,0,0,0,88,100,{:.1},0,1,{ol:.1},{sh_sm:.1},5,0,0,0,1\n",
        sz.kicker_fs,
        -0.6 * k
    ));
    out.push_str(&format!(
        "Style: MlItalic,Times New Roman,{},{fg},{fg},&HA8000000&,&H58000000&,-1,-1,0,0,88,100,0,0,1,{ol:.1},{sh_sm:.1},5,0,0,0,1\n",
        sz.running_fs
    ));
    // `INSENTIF / DISINSENTIF` (`zoom_crimson.png`): Times New Roman Bold ITALIC merah menyala + drop shadow lembut
    out.push_str(&format!(
        "Style: MlCrimson,Times New Roman,{},{crimson},{crimson},&H80000000&,&H38000000&,-1,-1,0,0,88,100,{:.1},0,1,{ol:.1},{sh:.1},5,0,0,0,1\n",
        sz.crimson_fs,
        -0.4 * k
    ));
    out.push_str(&format!(
        "Style: MlBoxText,Times New Roman,{},&H000A0A0A&,&H000A0A0A&,&H00FFFFFF&,&H00FFFFFF&,-1,0,0,0,88,100,{:.1},0,1,0,0,5,0,0,0,1\n",
        sz.box_fs,
        -0.4 * k
    ));
    out.push_str(&format!(
        "Style: MlRibbonText,Times New Roman,{},&H000A0A0A&,&H000A0A0A&,&H00FFFFFF&,&H00FFFFFF&,-1,0,0,0,90,100,{:.1},0,1,0,0,5,0,0,0,1\n",
        sz.ribbon_fs,
        -0.2 * k
    ));
    out.push_str(
        "Style: MlBoxBg,Arial,20,&H00FFFFFF&,&H00FFFFFF&,&H00FFFFFF&,&H00FFFFFF&,0,0,0,0,100,100,0,0,1,0,0,7,0,0,0,1\n",
    );
    out
}

fn clean_token(s: &str) -> String {
    s.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'' && c != '-')
        .to_string()
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('{', "\\{").replace('}', "\\}")
}

/// Estimator lebar karakter proporsional `Times New Roman Bold` terkalibrasi langsung
/// dari uji render live libass (`p20_box_12fps.jpg` & `p20_ribbon_12fps.jpg`) agar kotak putih
/// & pita highlighter membungkus teks dengan padding presisi tanpa terpotong atau dempet.
fn tnr_width(text: &str, fs: f64, scale_x: f64) -> f64 {
    let mut em = 0.0_f64;
    for ch in text.chars() {
        em += match ch {
            ' ' => 0.26,
            '\'' | ',' | '.' | ':' | ';' | '!' | '|' => 0.25,
            '-' => 0.32,
            'i' | 'l' | 'j' => 0.28,
            'I' => 0.36,
            't' | 'f' | 'r' => 0.34,
            'm' | 'w' => 0.68,
            'W' | 'M' => 0.80,
            'A' | 'B' | 'C' | 'D' | 'G' | 'H' | 'K' | 'N' | 'O' | 'Q' | 'R' | 'U' | 'V' | 'X' | 'Y' => 0.64,
            'E' | 'F' | 'J' | 'L' | 'P' | 'S' | 'T' | 'Z' => 0.56,
            c if c.is_ascii_uppercase() => 0.62,
            _ => 0.46,
        };
    }
    em * fs * scale_x
}

fn is_foreign_italic(w: &str) -> bool {
    let n = norm(w);
    FOREIGN_ITALIC_WORDS.contains(&n.as_str())
}

fn is_punchy_keyword(w: &str) -> bool {
    let n = norm(w);
    n.chars().count() >= 5
        && !STOPWORDS.contains(&n.as_str())
        && !MALAKA_STOPWORDS.contains(&n.as_str())
}

#[derive(Debug, Clone)]
struct CleanWord {
    text: String,
    start_s: f64,
    end_s: f64,
    sent_end: bool,
}

/// Normalisasi & kebersihan token transkrip:
/// - Menggabungkan sufiks bertanda hubung (`-nya`, `-tiba`, `-beda`) ke kata sebelumnya
///   agar tidak pernah muncul kotak patah `-TIBA` / `-NYA`.
/// - Menyaring duplikat timestamp tumpang-tindih dari ASR (`start_s < prev.start_s + 0.04`).
fn group_stanzas(
    pages: &[CaptionPage],
    muted: impl Fn(f64) -> bool,
) -> Vec<Vec<CleanWord>> {
    let mut merged: Vec<CleanWord> = Vec::new();
    for w in pages.iter().flat_map(|p| p.words.iter()) {
        let tok = clean_token(&w.text);
        if tok.is_empty() || muted((w.start_s + w.end_s) / 2.0) {
            continue;
        }
        let sent_end = w.text.trim_end().ends_with(['.', '?', '!']);
        if tok.starts_with('-') {
            if let Some(prev) = merged.last_mut() {
                if !prev.text.ends_with(&tok) {
                    prev.text.push_str(&tok);
                }
                prev.end_s = prev.end_s.max(w.end_s);
                prev.sent_end = prev.sent_end || sent_end;
                continue;
            }
        }
        if let Some(prev) = merged.last_mut() {
            // Buang duplikat identik / overlap ASR dalam 60ms
            if w.start_s < prev.start_s + 0.05 && norm(&prev.text) == norm(&tok) {
                prev.end_s = prev.end_s.max(w.end_s);
                continue;
            }
        }
        let start_s = merged
            .last()
            .map(|p| w.start_s.max(p.start_s + 0.04))
            .unwrap_or(w.start_s);
        let end_s = w.end_s.max(start_s + 0.08);
        merged.push(CleanWord {
            text: tok,
            start_s,
            end_s,
            sent_end,
        });
    }

    let mut blocks: Vec<Vec<CleanWord>> = Vec::new();
    for w in merged {
        let split = match blocks.last() {
            None => true,
            Some(cur) => {
                let prev = cur.last().unwrap();
                let gap = w.start_s - prev.end_s;
                let span = w.end_s - cur[0].start_s;
                cur.len() >= 7 || gap >= 0.44 || span > 2.6 || (prev.sent_end && cur.len() >= 2)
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

/// Format satu baris dengan ease-out opacity fade halus (`accel=0.45`) per kata,
/// otomatis miring (`\i1`) untuk istilah asing & opsional merah crimson untuk kata kunci.
fn format_word_fade_line(
    words: &[&CleanWord],
    line_start_s: f64,
    fade_ms: u32,
    highlight_idx: Option<usize>,
    crimson_hex: &str,
) -> String {
    words
        .iter()
        .enumerate()
        .map(|(i, cw)| {
            let dt = ((cw.start_s - line_start_s) * 1000.0).max(0.0).round() as u32;
            let raw = cw.text.to_lowercase();
            let tok = esc(&raw);
            if highlight_idx == Some(i) {
                format!(
                    "{{\\alpha&HFF&\\1c{crimson_hex}\\t({dt},{},0.45,\\alpha&H00&)}}{tok}{{\\r}}",
                    dt + fade_ms
                )
            } else if is_foreign_italic(&raw) {
                format!(
                    "{{\\alpha&HFF&\\i1\\t({dt},{},0.45,\\alpha&H00&)}}{tok}{{\\r}}",
                    dt + fade_ms
                )
            } else {
                format!(
                    "{{\\alpha&HFF&\\t({dt},{},0.45,\\alpha&H00&)}}{tok}",
                    dt + fade_ms
                )
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Bagi daftar kata menjadi baris yang muat dalam `max_w` piksel.
fn wrap_words_by_width<'a>(
    words: &[&'a CleanWord],
    fs: f64,
    scale_x: f64,
    max_w: f64,
    max_words_per_line: usize,
) -> Vec<Vec<&'a CleanWord>> {
    let mut lines: Vec<Vec<&'a CleanWord>> = Vec::new();
    let space_w = 0.16 * fs * scale_x;
    let mut cur_w = 0.0_f64;
    for &w in words {
        let tw = tnr_width(&w.text.to_lowercase(), fs, scale_x);
        let need_new = match lines.last() {
            None => true,
            Some(l) => l.len() >= max_words_per_line || (cur_w + space_w + tw > max_w),
        };
        if need_new {
            lines.push(vec![w]);
            cur_w = tw;
        } else {
            lines.last_mut().unwrap().push(w);
            cur_w += space_w + tw;
        }
    }
    lines
}

/// Bagi kata untuk `SeamlessWordBoxStack` menjadi 3–4 baris berjenjang ala Malaka
/// (`DAN ITU` / `BUKAN HAL YANG` / `BURUK` / `GITU`).
fn split_box_rows<'a>(blk: &'a [CleanWord]) -> Vec<Vec<&'a CleanWord>> {
    let n = blk.len();
    let refs: Vec<&CleanWord> = blk.iter().collect();
    if n >= 6 {
        // 4 baris: [2, n-4, 1, 1] -> mis. 6 kata: [2, 2, 1, 1]; 7 kata: [2, 3, 1, 1]
        vec![
            refs[0..2].to_vec(),
            refs[2..(n - 2)].to_vec(),
            refs[(n - 2)..(n - 1)].to_vec(),
            refs[(n - 1)..n].to_vec(),
        ]
    } else if n == 5 {
        // 3 baris: [2, 2, 1]
        vec![refs[0..2].to_vec(), refs[2..4].to_vec(), refs[4..5].to_vec()]
    } else if n == 4 {
        // 3 baris: [1, 2, 1]
        vec![refs[0..1].to_vec(), refs[1..3].to_vec(), refs[3..4].to_vec()]
    } else {
        vec![refs]
    }
}

#[allow(clippy::too_many_arguments)]
pub fn events(
    pages: &[CaptionPage],
    style: &ClipStyle,
    chosen: &[String],
    res_x: u32,
    res_y: u32,
    face_cx: Option<f64>,
    muted: impl Fn(f64) -> bool,
) -> String {
    let blocks = group_stanzas(pages, muted);
    if blocks.is_empty() {
        return String::new();
    }

    let sz = card_sizes(res_x);
    let card_w = res_x as f64 * CARD_INSET_WIDTH_PCT;
    let card_h = card_w / CARD_INSET_ASPECT;
    let card_left = (res_x as f64 - card_w) / 2.0;
    let card_top = (res_y as f64 - card_h) / 2.0;
    let cx_mid = res_x as f64 * 0.50;
    let corner_right = face_cx.unwrap_or(0.45) <= 0.56;
    let corner_cx = if corner_right {
        card_left + card_w * 0.74
    } else {
        card_left + card_w * 0.26
    };
    let corner_lx = if corner_right {
        card_left + card_w * 0.56
    } else {
        card_left + card_w * 0.06
    };
    let corner_top_y = card_top + card_h * 0.16;
    let bottom_run_y = card_top + card_h * 0.84;
    let hero_y = card_top + card_h * 0.68;
    let crimson_hex =
        rgb_to_ass_color(style.typography.accent_color.as_deref().unwrap_or("#E11D2E"));
    let clean_chosen: Vec<String> = chosen
        .iter()
        .map(|c| norm(c))
        .filter(|c| is_punchy_keyword(c))
        .collect();

    let mut out = String::new();
    let mut last_crimson_s = -12.0_f64;
    let mut last_box_s = -10.0_f64;
    let mut last_ribbon_s = -10.0_f64;

    for (b_idx, blk) in blocks.iter().enumerate() {
        let t_start = blk[0].start_s;
        let last_end = blk.last().unwrap().end_s;
        let next_start = blocks
            .get(b_idx + 1)
            .map(|nb| nb[0].start_s)
            .unwrap_or(last_end + 0.25);
        let t_end = (last_end + 0.12).min(next_start - 0.015).max(t_start + 0.22);
        let end_str = format_ass_time(t_end);

        let punchy_indices: Vec<usize> = blk
            .iter()
            .enumerate()
            .filter(|(_, w)| is_punchy_keyword(&w.text))
            .map(|(i, _)| i)
            .collect();

        // Ritme editorial Malaka:
        // b_idx=0 SoloHeroWords -> b_idx=1 BigEditorialStack (`sakit / hati sama / orang`!)
        // -> mayoritas CleanBottomRunning & BigEditorialStack, diselingi CrimsonPair, DualZone,
        //    SeamlessWordBoxStack (kiri-atas), HeadlineAndWhiteRibbonWipe (highlighter), KickerHero, CornerStack.
        let pattern = if b_idx == 0 && blk.len() >= 3 {
            MalakaPattern::SoloHeroWords
        } else if b_idx == 1 && blk.len() >= 3 && blk.len() <= 6 {
            MalakaPattern::BigEditorialStack
        } else if punchy_indices.len() >= 2
            && (t_start - last_crimson_s >= 11.0)
            && (b_idx % 6 == 2)
        {
            last_crimson_s = t_start;
            MalakaPattern::TopPhraseCrimsonPair
        } else if blk.len() >= 4 && (t_start - last_box_s >= 11.0) && (b_idx % 8 == 4) {
            last_box_s = t_start;
            MalakaPattern::SeamlessWordBoxStack
        } else if blk.len() >= 5 && (t_start - last_ribbon_s >= 12.0) && (b_idx % 9 == 5) {
            last_ribbon_s = t_start;
            MalakaPattern::HeadlineAndWhiteRibbonWipe
        } else if blk.len() >= 5 && !punchy_indices.is_empty() && b_idx % 7 == 3 {
            MalakaPattern::DualZoneHeadlineAndSub
        } else if blk.len() >= 3 && !punchy_indices.is_empty() && b_idx % 7 == 1 {
            MalakaPattern::KickerHeroStack
        } else if blk.len() >= 3 && blk.len() <= 5 && b_idx % 6 == 0 {
            MalakaPattern::BigEditorialStack
        } else if blk.len() >= 3 && blk.len() <= 5 && b_idx % 5 == 0 {
            MalakaPattern::TopCornerEditorialStack
        } else if blk.len() <= 2 && b_idx % 3 == 0 {
            MalakaPattern::SoloHeroWords
        } else {
            MalakaPattern::CleanBottomRunning
        };

        let blk_refs: Vec<&CleanWord> = blk.iter().collect();

        match pattern {
            // 1. SoloHeroWords (`m_solo.jpg`, `m_p4_47.jpg`): 1 kata BESAR (`Times New Roman Bold`)
            MalakaPattern::SoloHeroWords => {
                for (wi, w) in blk.iter().enumerate() {
                    let ws = w.start_s;
                    let we = if wi + 1 < blk.len() {
                        blk[wi + 1].start_s.min(t_end).max(ws + 0.06)
                    } else {
                        t_end
                    };
                    let txt = w.text.to_lowercase();
                    let raw_w = tnr_width(&txt, sz.solo_fs, 0.84);
                    let fs_fit = if raw_w > card_w * 0.84 {
                        (sz.solo_fs * ((card_w * 0.84) / raw_w)).max(sz.corner_fs)
                    } else {
                        sz.solo_fs
                    };
                    out.push_str(&format!(
                        "Dialogue: 12,{},{},MlSolo,,0,0,0,,{{\\an5\\pos({cx_mid:.1},{hero_y:.1})\\fs{fs_fit:.0}\\fad(35,0)}}{}\n",
                        format_ass_time(ws),
                        format_ass_time(we),
                        esc(&txt)
                    ));
                }
            }

            // 2. BigEditorialStack (`sakit / hati sama / orang` — EXACT match screenshot 1):
            //    2–3 baris Times New Roman Bold BESAR, leading ketat 0.78×, ease-out 120ms per kata
            MalakaPattern::BigEditorialStack => {
                let lines = wrap_words_by_width(&blk_refs, sz.big_stack_fs, 0.84, card_w * 0.78, 2);
                let step_y = sz.big_stack_fs * 0.78;
                let total_h = (lines.len() as f64 - 1.0) * step_y;
                let base_y = (hero_y - total_h * 0.45).max(card_top + card_h * 0.48);

                for (li, lw) in lines.iter().enumerate() {
                    let ls = lw[0].start_s;
                    let y = base_y + li as f64 * step_y;
                    let line_txt = lw
                        .iter()
                        .map(|w| w.text.to_lowercase())
                        .collect::<Vec<_>>()
                        .join(" ");
                    let rw = tnr_width(&line_txt, sz.big_stack_fs, 0.84);
                    let fs_tag = if rw > card_w * 0.84 {
                        let fit = (sz.big_stack_fs * ((card_w * 0.84) / rw)).max(sz.corner_fs);
                        format!("\\fs{fit:.0}")
                    } else {
                        String::new()
                    };
                    let body = format_word_fade_line(lw, ls, 120, None, &crimson_hex);
                    out.push_str(&format!(
                        "Dialogue: 12,{},{end_str},MlBigStack,,0,0,0,,{{\\an5\\pos({cx_mid:.1},{y:.1}){fs_tag}}}{body}\n",
                        format_ass_time(ls)
                    ));
                }
            }

            // 3. DualZoneHeadlineAndSub (`m_p1_08.jpg`: `sebenarnya / manusia` kanan-atas
            //    + `semuanya itu punya kepentingan` 1 baris bawah dengan kata kunci merah `#E11D2E`)
            MalakaPattern::DualZoneHeadlineAndSub => {
                let top_ws = &blk_refs[..2];
                let bot_ws = &blk_refs[2..];

                for (ti, tw) in top_ws.iter().enumerate() {
                    let fs_t = if ti == 0 {
                        sz.corner_fs
                    } else {
                        (sz.corner_fs * 0.84).round()
                    };
                    let ty = corner_top_y + ti as f64 * (sz.corner_fs * 0.78);
                    let txt = tw.text.to_lowercase();
                    out.push_str(&format!(
                        "Dialogue: 12,{},{end_str},MlCorner,,0,0,0,,{{\\an5\\pos({corner_cx:.1},{ty:.1})\\fs{fs_t:.0}\\alpha&HFF&\\t(0,110,0.45,\\alpha&H00&)}}{}\n",
                        format_ass_time(tw.start_s),
                        esc(&txt)
                    ));
                }

                if !bot_ws.is_empty() {
                    let hi_local = bot_ws
                        .iter()
                        .rposition(|w| is_punchy_keyword(&w.text))
                        .or_else(|| Some(bot_ws.len() - 1));
                    let bot_lines = wrap_words_by_width(bot_ws, sz.running_fs, 0.88, card_w * 0.84, 6);
                    let step_y = sz.running_fs * 0.88;
                    let base_y = bottom_run_y - (bot_lines.len() as f64 - 1.0) * step_y * 0.5;
                    let mut consumed = 0usize;
                    for (li, lw) in bot_lines.iter().enumerate() {
                        let ls = lw[0].start_s;
                        let y = base_y + li as f64 * step_y;
                        let local_hi = hi_local.and_then(|idx| {
                            if idx >= consumed && idx < consumed + lw.len() {
                                Some(idx - consumed)
                            } else {
                                None
                            }
                        });
                        let body = format_word_fade_line(lw, ls, 110, local_hi, &crimson_hex);
                        out.push_str(&format!(
                            "Dialogue: 12,{},{end_str},MlStack,,0,0,0,,{{\\an5\\pos({cx_mid:.1},{y:.1})}}{body}\n",
                            format_ass_time(ls)
                        ));
                        consumed += lw.len();
                    }
                }
            }

            // 4. TopCornerEditorialStack (`m_p3_25.jpg`): sudut gelap atas, ease-out 190ms per kata
            MalakaPattern::TopCornerEditorialStack => {
                let lines = wrap_words_by_width(&blk_refs, sz.kicker_fs, 0.88, card_w * 0.38, 3);
                let step_y = sz.kicker_fs * 0.86;
                for (li, lw) in lines.iter().enumerate() {
                    let ls = lw[0].start_s;
                    let y = corner_top_y + li as f64 * step_y;
                    let body = format_word_fade_line(lw, ls, 190, None, &crimson_hex);
                    out.push_str(&format!(
                        "Dialogue: 12,{},{end_str},MlKicker,,0,0,0,,{{\\an4\\pos({corner_lx:.1},{y:.1})}}{body}\n",
                        format_ass_time(ls)
                    ));
                }
            }

            // 5. TopPhraseCrimsonPair (`m_crimson.jpg`): konteks atas + 2 kata kunci kapital merah besar
            MalakaPattern::TopPhraseCrimsonPair => {
                let i1 = punchy_indices[0];
                let i2 = *punchy_indices.last().unwrap();
                let ctx_ws: Vec<&CleanWord> = blk
                    .iter()
                    .enumerate()
                    .filter(|&(i, _)| i != i1 && i != i2)
                    .map(|(_, w)| w)
                    .collect();
                if !ctx_ws.is_empty() {
                    let ctx_y = card_top + card_h * 0.13;
                    let ctx_body = format_word_fade_line(&ctx_ws, t_start, 95, None, &crimson_hex);
                    out.push_str(&format!(
                        "Dialogue: 12,{},{end_str},MlKicker,,0,0,0,,{{\\an5\\pos({cx_mid:.1},{ctx_y:.1})}}{ctx_body}\n",
                        format_ass_time(t_start)
                    ));
                }

                let w1 = blk[i1].text.to_uppercase();
                let w2 = blk[i2].text.to_uppercase();
                let fit = |txt: &str| {
                    let rw = tnr_width(txt, sz.crimson_fs, 0.86);
                    let lim = card_w * 0.64;
                    if rw > lim {
                        (sz.crimson_fs * (lim / rw)).max(sz.corner_fs)
                    } else {
                        sz.crimson_fs
                    }
                };
                let fs1 = fit(&w1);
                let fs2 = fit(&w2);
                let w1_px = tnr_width(&w1, fs1, 0.86);
                let w2_px = tnr_width(&w2, fs2, 0.86);
                let x1 = (card_left + card_w * 0.34).max(card_left + w1_px * 0.54 + 22.0);
                let y1 = card_top + card_h * 0.65;
                let x2 = (card_left + card_w * 0.66).min(card_left + card_w - w2_px * 0.54 - 22.0);
                let y2 = y1 + fs1 * 0.78;

                out.push_str(&format!(
                    "Dialogue: 12,{},{end_str},MlCrimson,,0,0,0,,{{\\an5\\pos({x1:.1},{y1:.1})\\fs{fs1:.0}\\fad(65,0)}}{}\n",
                    format_ass_time(blk[i1].start_s),
                    esc(&w1)
                ));
                out.push_str(&format!(
                    "Dialogue: 12,{},{end_str},MlCrimson,,0,0,0,,{{\\an5\\pos({x2:.1},{y2:.1})\\fs{fs2:.0}\\fad(65,0)}}{}\n",
                    format_ass_time(blk[i2].start_s),
                    esc(&w2)
                ));
            }

            // 6. SeamlessWordBoxStack (`ref_box_24fps_a/b.jpg`: `DAN ITU / BUKAN HAL YANG / BURUK / GITU`):
            //    - Sudut KIRI-ATAS kartu (`x=5%, y=8%`) di ruang studio gelap (tidak menabrak baju putih bawah)
            //    - 0px gap vertikal antar baris + abutment piksel bulat tanpa seam overlap ganda
            //    - Skala berjenjang [1.05, 0.82, 1.22, 1.58] + ease-out fade 150ms (`accel=0.45`)
            MalakaPattern::SeamlessWordBoxStack => {
                let rows = split_box_rows(blk);
                let row_scales: &[f64] = match rows.len() {
                    4 => &[1.05, 0.82, 1.22, 1.58],
                    3 => &[1.02, 0.84, 1.42],
                    2 => &[0.96, 1.32],
                    _ => &[1.05],
                };
                let lx = (card_left + card_w * 0.05).round();
                let mut cur_top = (card_top + card_h * 0.08).round();
                let max_right = (card_left + card_w * 0.62).round();

                for (li, lw) in rows.iter().enumerate() {
                    let mult = row_scales.get(li).copied().unwrap_or(1.0);
                    let mut line_fs = (sz.box_fs * mult).round();
                    // Pastikan seluruh baris muat di sisi kiri tanpa menabrak wajah tengah
                    let raw_line_w: f64 = lw
                        .iter()
                        .map(|cw| tnr_width(&cw.text.to_uppercase(), line_fs, 0.88) + line_fs * 0.24)
                        .sum::<f64>()
                        + line_fs * 0.20;
                    if lx + raw_line_w > max_right {
                        line_fs = (line_fs * ((max_right - lx) / raw_line_w)).max(sz.ribbon_fs).round();
                    }

                    // Metrik Times New Roman Bold terkalibrasi (`tnr_box_cal.png`):
                    // bh = 0.78 * fs, 0px celah vertikal antar baris!
                    let bh = (line_fs * 0.78).round();
                    let by = cur_top + bh * 0.52;
                    let edge_pad = (line_fs * 0.24).round();
                    let mid_pad = (line_fs * 0.17).round();

                    let mut cur_x = lx;
                    for (wi, cw) in lw.iter().enumerate() {
                        let txt = cw.text.to_uppercase();
                        let tw = tnr_width(&txt, line_fs, 0.88);
                        let left_p = if wi == 0 { edge_pad } else { mid_pad };
                        let right_p = if wi + 1 == lw.len() { edge_pad } else { mid_pad };
                        // Abutment piksel bulat TANPA overlap agar tidak ada garis double-alpha saat fade-in!
                        let seg_left = cur_x.round();
                        let next_x = (cur_x + left_p + tw + right_p).round().min(card_left + card_w * 0.94);
                        let seg_w = (next_x - seg_left).max(16.0);
                        let text_cx = seg_left + left_p + tw * 0.5;
                        let ws_str = format_ass_time(cw.start_s);
                        let fade_tag = "\\alpha&HFF&\\t(0,150,0.45,\\alpha&H00&)";

                        out.push_str(&format!(
                            "Dialogue: 11,{ws_str},{end_str},MlBoxBg,,0,0,0,,{{\\an7\\pos({seg_left:.0},{cur_top:.0}){fade_tag}\\p1}}m 0 0 l {seg_w:.0} 0 l {seg_w:.0} {bh:.0} l 0 {bh:.0}{{\\p0}}\n",
                        ));
                        out.push_str(&format!(
                            "Dialogue: 12,{ws_str},{end_str},MlBoxText,,0,0,0,,{{\\an5\\pos({text_cx:.1},{by:.1})\\fs{line_fs:.0}{fade_tag}}}{}\n",
                            esc(&txt)
                        ));
                        cur_x = next_x;
                    }
                    cur_top += bh; // 0px celah vertikal — menyatu jadi 1 blok koran editorial
                }
            }

            // 7. HeadlineAndWhiteRibbonWipe (`ref_ribbon_24fps.jpg`: `dan sayang sekali` + pita highlighter putih
            //    `kata 'kepentingan' jadi buruk` dengan sapuan ease-out 2-tahap `accel=0.36`)
            MalakaPattern::HeadlineAndWhiteRibbonWipe => {
                let split_at = (blk.len() / 2).clamp(2, 3);
                let top_ws = &blk_refs[..split_at];
                let rib_ws = &blk_refs[split_at..];

                let top_y = corner_top_y + card_h * 0.02;
                let top_body = format_word_fade_line(top_ws, t_start, 110, None, &crimson_hex);
                out.push_str(&format!(
                    "Dialogue: 12,{},{end_str},MlKicker,,0,0,0,,{{\\an5\\pos({corner_cx:.1},{top_y:.1})}}{top_body}\n",
                    format_ass_time(t_start)
                ));

                if !rib_ws.is_empty() {
                    let rib_txt = rib_ws
                        .iter()
                        .map(|w| w.text.to_lowercase())
                        .collect::<Vec<_>>()
                        .join(" ");
                    let max_rib_w = card_w * 0.46;
                    let raw_tw = tnr_width(&rib_txt, sz.ribbon_fs, 0.90);
                    let rib_fs = if raw_tw > max_rib_w * 0.86 {
                        (sz.ribbon_fs * ((max_rib_w * 0.86) / raw_tw))
                            .max(sz.ribbon_fs * 0.74)
                            .round()
                    } else {
                        sz.ribbon_fs
                    };
                    let tw = tnr_width(&rib_txt, rib_fs, 0.90);
                    let pad_x = (rib_fs * 0.34).round();
                    let bw = (tw * 1.06 + pad_x * 2.0).round().min(card_w * 0.86);
                    // Kalibrasi Times New Roman lowercase (`tnr_box_cal.png`): bh = 0.92 * fs
                    let bh = (rib_fs * 0.92).round();
                    let box_left = (corner_cx - bw * 0.5)
                        .clamp(card_left + card_w * 0.06, card_left + card_w * 0.94 - bw)
                        .round();
                    let box_top = (top_y + sz.kicker_fs * 0.46).round();
                    let text_cx = box_left + bw * 0.5;
                    let text_cy = box_top + bh * 0.48;
                    let rib_start = rib_ws[0].start_s;
                    let ghost_start = (rib_start - 0.12).max(t_start);
                    let avail_ms = (t_end - rib_start - 0.14).max(0.28) * 1000.0;
                    let rib_dur_ms = (((rib_ws.last().unwrap().end_s - rib_start) * 1000.0)
                        .min(avail_ms)
                        .clamp(320.0, 740.0))
                    .round() as u32;
                    let x0 = box_left as i32;
                    let y0 = (box_top - 4.0) as i32;
                    let x1 = (box_left + bw + 2.0) as i32;
                    let y1 = (box_top + bh + 6.0) as i32;
                    // Ease-out decelerating highlighter sweep (accel=0.36) persis `ref_ribbon_24fps.jpg`
                    let clip_wipe = format!(
                        "\\clip({x0},{y0},{x0},{y1})\\t(0,{rib_dur_ms},0.36,\\clip({x0},{y0},{x1},{y1}))"
                    );
                    let rs_str = format_ass_time(rib_start);
                    let gs_str = format_ass_time(ghost_start);

                    // Tahap 1: Teks gelap halus hadir tepat sebelum sapuan highlighter putih
                    out.push_str(&format!(
                        "Dialogue: 10,{gs_str},{end_str},MlRibbonText,,0,0,0,,{{\\an5\\pos({text_cx:.1},{text_cy:.1})\\fs{rib_fs:.0}\\alpha&HFF&\\t(0,110,\\alpha&H80&)}}{}\n",
                        esc(&rib_txt)
                    ));
                    // Tahap 2: Pita highlighter putih + teks hitam pekat menyapu mulus kiri-ke-kanan
                    out.push_str(&format!(
                        "Dialogue: 11,{rs_str},{end_str},MlBoxBg,,0,0,0,,{{\\an7\\pos({box_left:.0},{box_top:.0})\\fad(75,0){clip_wipe}\\p1}}m 0 0 l {bw:.0} 0 l {bw:.0} {bh:.0} l 0 {bh:.0}{{\\p0}}\n"
                    ));
                    out.push_str(&format!(
                        "Dialogue: 12,{rs_str},{end_str},MlRibbonText,,0,0,0,,{{\\an5\\pos({text_cx:.1},{text_cy:.1})\\fs{rib_fs:.0}{clip_wipe}}}{}\n",
                        esc(&rib_txt)
                    ));
                }
            }

            // 8. KickerHeroStack (`m_hero2.jpg`): baris kicker kecil + 1 kata hero besar di bawah
            MalakaPattern::KickerHeroStack => {
                let hero_idx = *punchy_indices.last().unwrap();
                let hero_w = &blk[hero_idx];
                let kicker_ws: Vec<&CleanWord> = blk
                    .iter()
                    .enumerate()
                    .filter(|&(i, _)| i != hero_idx)
                    .map(|(_, w)| w)
                    .collect();
                let hero_txt = hero_w.text.to_lowercase();
                let hero_target_fs = (sz.kicker_fs * 2.25).round();
                let raw_w = tnr_width(&hero_txt, hero_target_fs, 0.84);
                let hero_fs = if raw_w > card_w * 0.82 {
                    (hero_target_fs * ((card_w * 0.82) / raw_w)).max(sz.corner_fs)
                } else {
                    hero_target_fs
                };

                let y_kicker = hero_y - hero_fs * 0.44;
                let y_hero = hero_y + sz.kicker_fs * 0.36;

                if !kicker_ws.is_empty() {
                    let kicker_body =
                        format_word_fade_line(&kicker_ws, t_start, 110, None, &crimson_hex);
                    out.push_str(&format!(
                        "Dialogue: 12,{},{end_str},MlKicker,,0,0,0,,{{\\an5\\pos({cx_mid:.1},{y_kicker:.1})}}{kicker_body}\n",
                        format_ass_time(t_start)
                    ));
                }
                let hero_style_tag = if is_foreign_italic(&hero_txt) { "\\i1" } else { "" };
                out.push_str(&format!(
                    "Dialogue: 12,{},{end_str},MlSolo,,0,0,0,,{{\\an5\\pos({cx_mid:.1},{y_hero:.1})\\fs{hero_fs:.0}{hero_style_tag}\\alpha&HFF&\\t(0,140,0.45,\\alpha&H00&)}}{}\n",
                    format_ass_time(hero_w.start_s),
                    esc(&hero_txt)
                ));
            }

            // 9. CleanBottomRunning (`m_p6_28_46.jpg` & `m_p7_50_74.jpg`): backbone editorial Malaka
            MalakaPattern::CleanBottomRunning => {
                let lines = wrap_words_by_width(&blk_refs, sz.running_fs, 0.88, card_w * 0.82, 6);
                let step_y = sz.running_fs * 0.88;
                let base_y = bottom_run_y - (lines.len() as f64 - 1.0) * step_y * 0.5;

                for (li, lw) in lines.iter().enumerate() {
                    let ls = lw[0].start_s;
                    let y = base_y + li as f64 * step_y;
                    let hi = if b_idx % 4 == 2 {
                        lw.iter()
                            .position(|w| clean_chosen.iter().any(|c| c == &norm(&w.text)))
                    } else {
                        None
                    };
                    let body = format_word_fade_line(lw, ls, 140, hi, &crimson_hex);
                    out.push_str(&format!(
                        "Dialogue: 12,{},{end_str},MlStack,,0,0,0,,{{\\an5\\pos({cx_mid:.1},{y:.1})}}{body}\n",
                        format_ass_time(ls)
                    ));
                }
            }
        }
    }

    out
}

/// Pisahkan file ASS Malaka menjadi `(normal_ass, glass_ass)` agar teks hero besar (`MlSolo`, `MlBigStack`)
/// dapat dikomposit lewat `blend=all_mode=exclusion` (efek liquid-glass gradien persis Malaka),
/// sementara teks merah (`MlCrimson`), kotak putih (`MlBoxBg`/`MlBoxText`), pita highlighter, dan teks
/// naratif kecil tetap dirender via overlay alpha normal.
/// Mengembalikan `None` jika ASS bukan template Malaka atau tidak memiliki event glass hero.
pub fn split_malaka_glass_ass(ass_content: &str) -> Option<(String, String)> {
    if !ass_content.contains("Style: MlSolo,") && !ass_content.contains("Style: MlBigStack,") {
        return None;
    }
    let mut normal = String::with_capacity(ass_content.len());
    let mut glass = String::with_capacity(ass_content.len() / 2);
    let mut in_events = false;
    let mut glass_count = 0usize;

    for line in ass_content.lines() {
        let trimmed = line.trim_start();
        if trimmed.eq_ignore_ascii_case("[Events]") {
            in_events = true;
            normal.push_str(line);
            normal.push('\n');
            glass.push_str(line);
            glass.push('\n');
            continue;
        }
        if !in_events {
            normal.push_str(line);
            normal.push('\n');
            glass.push_str(line);
            glass.push('\n');
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("Dialogue:") {
            // Format ASS: Layer, Start, End, Style, Name, ...
            let style_name = rest.split(',').nth(3).map(str::trim).unwrap_or("");
            if matches!(style_name, "MlSolo" | "MlBigStack") {
                glass.push_str(line);
                glass.push('\n');
                glass_count += 1;
            } else {
                normal.push_str(line);
                normal.push('\n');
            }
        } else {
            normal.push_str(line);
            normal.push('\n');
            glass.push_str(line);
            glass.push('\n');
        }
    }

    if glass_count == 0 {
        None
    } else {
        Some((normal, glass))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::caption::CaptionWord;
    use clipforge_motion::style::StyleLibrary;

    fn page(words_list: &[&str], t0: f64) -> CaptionPage {
        let words: Vec<CaptionWord> = words_list
            .iter()
            .enumerate()
            .map(|(i, w)| CaptionWord {
                idx: i as i32,
                start_s: t0 + i as f64 * 0.28,
                end_s: t0 + i as f64 * 0.28 + 0.24,
                text: (*w).into(),
                interpolated: false,
            })
            .collect();
        CaptionPage {
            id: 0,
            start_s: t0,
            end_s: t0 + words.len() as f64 * 0.28,
            text: words_list.join(" "),
            words,
        }
    }

    #[test]
    fn malaka_card_renders_all_editorial_primitives() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../seed/styles");
        let style = StyleLibrary::new(dir).get("malaka_editorial_card").unwrap();
        let css = styles(&style.typography, 1080, 1920);
        assert!(css.contains("Style: MlSolo,Times New Roman,"));
        assert!(css.contains("Style: MlBigStack,Times New Roman,"));
        assert!(css.contains("Style: MlCorner,Times New Roman,"));
        assert!(css.contains("Style: MlKicker,Times New Roman,"));
        assert!(css.contains("Style: MlCrimson,Times New Roman,"));
        assert!(css.contains("Style: MlRibbonText,Times New Roman,"));
        assert!(css.contains("Style: MlBoxBg,"));

        let pages = vec![
            page(&["salah", "satu", "pelajaran", "yang", "gue", "dapetin"], 0.2),      // b_idx=0 SoloHeroWords
            page(&["sakit", "hati", "sama", "orang"], 2.4),                            // b_idx=1 BigEditorialStack
            page(&["itu", "soal", "insentif", "dan", "disinsentif"], 4.8),             // b_idx=2 TopPhraseCrimsonPair
            page(&["sebenarnya", "manusia", "semuanya", "punya", "kepentingan"], 7.4), // b_idx=3 DualZone
            page(&["dan", "itu", "bukan", "hal", "buruk", "gitu"], 10.2),              // b_idx=4 SeamlessWordBoxStack
            page(&["dan", "sayang", "sekali", "kata", "kepentingan", "buruk"], 13.2),  // b_idx=5 RibbonWipe
            page(&["dan", "kita", "harus", "paham", "self", "interest"], 16.4),        // b_idx=6 CleanBottomRunning
            page(&["tiba", "-tiba", "mc", "-nya"], 19.2),                              // hyphen merge check
        ];
        let ev = events(
            &pages,
            &style,
            &["lu".into(), "kepentingan".into()],
            1080,
            1920,
            Some(0.42),
            |_| false,
        );
        assert!(ev.contains(",MlSolo,"), "harus ada solo hero words: {ev}");
        assert!(ev.contains(",MlBigStack,"), "harus ada big editorial stack (`sakit / hati sama`): {ev}");
        assert!(ev.contains(",MlCrimson,"), "harus ada crimson contrast: {ev}");
        assert!(ev.contains(",MlCorner,"), "harus ada dual-zone corner headline: {ev}");
        assert!(ev.contains(",MlBoxBg,") && ev.contains(",MlBoxText,"), "harus ada seamless white box stack: {ev}");
        assert!(ev.contains(",MlRibbonText,") && ev.contains("0.36,\\clip("), "harus ada smooth ease-out ribbon highlighter: {ev}");
        assert!(ev.contains("\\t(0,150,0.45,\\alpha&H00&)"), "kotak putih harus pakai ease-out 150ms: {ev}");
        assert!(ev.contains("tiba-tiba") && ev.contains("mc-nya"), "sufiks -tiba/-nya harus digabung: {ev}");
        assert!(ev.contains("\\i1"), "istilah asing self/interest harus italic: {ev}");
        assert!(!is_punchy_keyword("lu") && !is_punchy_keyword("kalau") && !is_punchy_keyword("gak"));

        // Verifikasi pemisahan layer glass-exclusion vs normal
        let full_ass = format!("[V4+ Styles]\n{css}\n[Events]\n{ev}");
        let (normal, glass) = split_malaka_glass_ass(&full_ass).expect("harus memisahkan glass hero");
        assert!(glass.contains(",MlSolo,") && glass.contains(",MlBigStack,"));
        assert!(!glass.contains(",MlCrimson,") && !glass.contains(",MlBoxBg,"));
        assert!(normal.contains(",MlCrimson,") && normal.contains(",MlBoxBg,"));
        assert!(!normal.contains(",MlSolo,") && !normal.contains(",MlBigStack,"));
    }
}
