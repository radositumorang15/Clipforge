//! Tipografi "kinetic_lockups" v2 untuk template Quote Serif Kinetic Card:
//! - Blok frasa 1–4 kata (0.9–1.75 s) terjangkar di dalam kartu 4:3 (pita Y ~46–58% tinggi kartu).
//! - Ukuran terukur relatif lebar kartu (`card_w`):
//!   keyword_cap = 0.073 * card_w, support_cap = 0.035 * card_w, punch_cap = 0.180 * card_w.
//! - Font OFL dibundel (internal family name exact untuk libass + :fontsdir):
//!   Newsreader (Regular/Italic via flag), Gelasio (Bold via flag), Playfair Display, Poppins (Bold via flag), Archivo Black.
//! - 14+ primitif animasi: `caret_type`, `pop`+append, `fade_in_grey_to_white`, `slide_in_left_masked`
//!   (3-segmen piecewise `\move` bebas ghosting tmix), `slide_up_blur_masked`, `tail_dim_static`,
//!   `sweep_dim_rtl` (gradien 3 tingkat abu-putih), `tracking_out_glow` (2-layer bloom + core emas),
//!   `punch_expand`, `word_swap_caps`, `cascade_decay` (100/60/45%), `vertical_rotated`,
//!   `exit_fade_dim`, `exit_hard_cut`, `exit_backspace`.

use clipforge_motion::style::{ClipStyle, TypographyRules};

use crate::caption::{format_ass_time, rgb_to_ass_color, CaptionPage, CaptionWord};
use crate::caption_lockup::{norm, STOPWORDS};
use crate::motion_scene::{font_metrics, measure_text_width};
use crate::transform::{CARD_INSET_ASPECT, CARD_INSET_WIDTH_PCT};

const SMALL_FUNC_WORDS: &[&str] = &[
    // English function words
    "a", "an", "the", "to", "of", "in", "on", "at", "for", "is", "are", "was", "were", "be",
    "been", "am", "it", "its", "you", "your", "i", "we", "he", "she", "they", "them", "their",
    "my", "me", "us", "our", "what", "that", "this", "will", "would", "can", "could", "should",
    "or", "but", "so", "if", "as", "by", "from", "with", "not", "just", "than", "then", "there",
    "when", "who", "how", "all", "into", "about", "very", "really", "every", "some", "any",
    "has", "have", "had", "own", "also", "too",
    // Indonesian function / filler words (tidak boleh jadi kata kunci besar)
    "yang", "yg", "dan", "di", "ke", "dari", "itu", "ini", "kalau", "kalo", "kl", "jadi", "jd",
    "aja", "saja", "doang", "cuma", "cuman", "kan", "ya", "iya", "tapi", "tp", "atau", "untuk",
    "utk", "dengan", "dg", "dgn", "pada", "ada", "adalah", "ialah", "akan", "bakal", "juga",
    "lagi", "sudah", "udah", "udh", "sdh", "belum", "blm", "masih", "kita", "kamu", "aku",
    "saya", "dia", "mereka", "karena", "krn", "sebab", "bahwa", "bisa", "dapat", "harus",
    "mau", "ingin", "terus", "lalu", "kemudian", "sama", "buat", "nggak", "gak", "ga", "tidak",
    "tak", "bukan", "bukannya", "jangan", "memang", "emang", "memangnya", "hanya", "semua", "setiap", "lebih", "paling",
    "sangat", "sekali", "banget", "bgt", "sih", "deh", "dong", "kok", "nih", "tuh", "lah",
    "kah", "pun", "mah", "gitu", "gini", "kayak", "biar", "supaya", "jika", "bila", "ketika",
    "saat", "waktu", "seperti", "bagai", "pernah", "sedang", "telah", "oleh", "tentang",
    "sebelum", "setelah", "antara", "dalam", "luar", "atas", "bawah", "makanya", "pokoknya", "sebenarnya",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BlockPattern {
    CaretFadeDim,       // Blok 1: Newsreader solid caret + Playfair solid blur-in & blur-out
    PopGoldGlow,        // Blok 2: Poppins Bold solid pop + 3-layer Sun-Gold blur bloom + tracking-out
    CaretBracketTail,   // Blok 3: Newsreader solid caret+backspace + Archivo Black [BRACKET] textured glass
    SlideSweepRtl,      // Blok 4: Newsreader solid blur-slide-left + Playfair "QUOTES" textured glass RTL sweep
    PunchExpand,        // Blok 5: Playfair raksasa behind-person masked + per-char center-out optical blur bloom
    SlideLeftUpBlur,    // Blok 6: Newsreader solid blur-slide + Newsreader Kw blurry rise-up textured glass + blurry exit
    PopPhraseTailDim,   // Blok 7: Newsreader solid pop + Newsreader Kw [lowercase] textured glass + kicker blurry exit
    ItalicVerticalMix,  // Blok 8: Newsreader Italic solid slide + above-right blurry-in + +78° vertikal (`and start / becoming / the man`)
    RapidSwapCaps,      // Blok 9: Playfair Display Caps solid 1-kata/beat center swap + optical blur flash (`YOU / WANNA / BE`)
    BoldCascade,        // Blok 10: Gelasio Bold solid rata-kanan 3-baris 100/74/58% blurry-in (`instead of / acting / like it`)
    CaretBoldBracket,   // Blok 11: Gelasio Bold solid caret + Archivo Black [BRACKET] textured glass (`and putting it [OFF]`)
}

/// Hitung ukuran ASS `\fs` dari target cap-height relatif terhadap lebar kartu (`card_w`).
/// Kalibrasi 1:1 terhadap `qskc_v3_1_parity.jpg` (`F079 A MAN`, `F144 [FORWARD]`, `F183 "VISION"`, `F235 GET IT!`).
fn card_font_sizes(res_x: u32) -> (f64, f64, f64, f64, f64, f64, f64) {
    let card_w = res_x as f64 * CARD_INSET_WIDTH_PCT;
    let kw_cap = card_w * 0.073 * 1.24;
    let sup_cap = card_w * 0.035 * 1.18;
    let punch_cap = card_w * 0.180 * 1.24;

    let playfair_cap = font_metrics("Playfair Display").2;
    let poppins_cap = font_metrics("Poppins").2;
    let archivo_cap = font_metrics("Archivo Black").2;
    let news_cap = 0.68;

    let sup_serif_fs = (sup_cap / news_cap).round();
    let sup_sans_fs = (sup_cap / poppins_cap).round();
    let kw_display_fs = (kw_cap / playfair_cap).round();
    let kw_serif_fs = (kw_cap / news_cap).round();
    let bracket_fs = ((kw_cap * 0.84) / archivo_cap).round();
    let punch_fs = (punch_cap / playfair_cap).round();
    let whisper_fs = ((sup_cap * 1.12) / news_cap).round();
    (sup_serif_fs, sup_sans_fs, kw_display_fs, kw_serif_fs, bracket_fs, punch_fs, whisper_fs)
}

/// Baris `Style:` ASS untuk Quote Serif Kinetic Card v3:
/// - Semua style teks putih editorial memakai `Shadow=0` agar `blend=all_mode=exclusion` menghasilkan
///   tekstur kaca/inversi bersih tanpa pinggiran abu-abu kotor dari drop-shadow hitam.
/// - `QDisplayCaps` & `QGold*` memakai Playfair Display Bold (`-1`) + `ScaleX=110` agar batang serif gagah 1:1 referensi.
/// - `QBracket` memakai Archivo Black `ScaleX=114` selebar ~80% kartu (`[FORWARD]`).
/// - `QSansWhite` + `QGoldHalo` + `QGoldCore` masuk layer normal agar `time to become / A MAN` bersinar putih-emas murni.
pub fn styles(_t: &TypographyRules, res_x: u32, _res_y: u32) -> String {
    let (sup_serif_fs, sup_sans_fs, kw_display_fs, kw_serif_fs, bracket_fs, punch_fs, whisper_fs) =
        card_font_sizes(res_x);
    let gold_core = rgb_to_ass_color("#FFFBE2");
    let gold_halo = rgb_to_ass_color("#FFDE48");

    let mut out = String::new();
    // --- LAYER NORMAL (SOLID CRISP WHITE + SHADOW HALUS, terbaca jelas di semua latar podcast) ---
    // PENTING (Windows DirectWrite libass): Name ID 1 internal `Newsreader-Regular/Italic.ttf` adalah `Newsreader 16pt`!
    // Memakai `Newsreader` tanpa `16pt` menyebabkan DirectWrite diam-diam fallback ke ArialMT (sans-serif)!
    // QSerifReg: Newsreader 16pt Regular solid putih untuk semua kicker editorial (`and I was`, `walk`, `peripheral`, `own`)
    out.push_str(&format!(
        "Style: QSerifReg,Newsreader 16pt,{sup_serif_fs},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H58000000&,0,0,0,0,104,100,-0.4,0,1,0,1.0,5,0,0,0,1\n"
    ));
    // QSerifItal: Newsreader 16pt Italic solid putih (`and start / becoming / the man`)
    out.push_str(&format!(
        "Style: QSerifItal,Newsreader 16pt,{whisper_fs},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H58000000&,0,-1,0,0,102,100,0,0,1,0,1.0,5,0,0,0,1\n"
    ));
    // QSerifBold: Gelasio Bold solid putih untuk kicker berat (`and putting it`)
    out.push_str(&format!(
        "Style: QSerifBold,Gelasio,{sup_serif_fs},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H58000000&,-1,0,0,0,104,100,-0.4,0,1,0,1.0,5,0,0,0,1\n"
    ));
    // QSerifBoldKw: Gelasio Bold besar solid putih (`instead of / acting / like it`)
    out.push_str(&format!(
        "Style: QSerifBoldKw,Gelasio,{kw_serif_fs},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H58000000&,-1,0,0,0,104,100,-0.4,0,1,0,1.1,5,0,0,0,1\n"
    ));
    // QSansWhite: Poppins Bold putih murni di atas pendaran emas (`time to become`)
    out.push_str(&format!(
        "Style: QSansWhite,Poppins,{sup_sans_fs},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H55000000&,-1,0,0,0,102,100,-0.4,0,1,0,1.2,5,0,0,0,1\n"
    ));
    // QDisplaySolid: Playfair Display Bold solid putih (`LIKE`, `YOU / WANNA / BE`)
    out.push_str(&format!(
        "Style: QDisplaySolid,Playfair Display,{kw_display_fs},&H00FFFFFF&,&H00FFFFFF&,&H00FFFFFF&,&H50000000&,-1,0,0,0,108,100,2.5,0,1,0.6,1.1,5,0,0,0,1\n"
    ));
    // QGoldHalo & QGoldCore: Playfair Display Bold=-1 ScaleX=108 + 0.9px core weight emas berpendar 3-layer (`A MAN`)
    out.push_str(&format!(
        "Style: QGoldHalo,Playfair Display,{kw_display_fs},{gold_halo},{gold_halo},{gold_halo},&H00000000&,-1,0,0,0,108,100,5,0,1,6,0,5,0,0,0,1\n"
    ));
    out.push_str(&format!(
        "Style: QGoldCore,Playfair Display,{kw_display_fs},{gold_core},{gold_core},{gold_core},&H30000000&,-1,0,0,0,108,100,5,0,1,0.9,0.8,5,0,0,0,1\n"
    ));

    // --- LAYER EXCLUSION GLASS (Shadow=0 mutlak, tekstur paper/film grain + blend exclusion khusus kata hero kaca) ---
    // QSerifKw: Newsreader 16pt besar kaca frosted (`yourself`, `[courage]`)
    out.push_str(&format!(
        "Style: QSerifKw,Newsreader 16pt,{kw_serif_fs},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H00000000&,0,0,0,0,104,100,-0.4,0,1,0,0.0,5,0,0,0,1\n"
    ));
    // QSansBold: Poppins Bold (compat / glass accent)
    out.push_str(&format!(
        "Style: QSansBold,Poppins,{sup_sans_fs},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H00000000&,-1,0,0,0,102,100,-0.4,0,1,0,0.0,5,0,0,0,1\n"
    ));
    // QDisplayCaps: Playfair Display Bold=-1 kaca frosted untuk `"VISION"` RTL sweep
    out.push_str(&format!(
        "Style: QDisplayCaps,Playfair Display,{kw_display_fs},&H00FFFFFF&,&H00FFFFFF&,&H00FFFFFF&,&H00000000&,-1,0,0,0,108,100,2.5,0,1,0.7,0.0,5,0,0,0,1\n"
    ));
    // QBracket: Archivo Black ScaleX=106 kaca frosted (`[FORWARD]`, `[OFF]`)
    out.push_str(&format!(
        "Style: QBracket,Archivo Black,{bracket_fs},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H00000000&,0,0,0,0,106,100,0.8,0,1,0,0.0,5,0,0,0,1\n"
    ));

    // --- LAYER BEHIND-PERSON MASK (`GET IT!`) ---
    out.push_str(&format!(
        "Style: QPunch,Playfair Display,{punch_fs},&H00F8F8F8&,&H00F8F8F8&,&H00000000&,&H00000000&,-1,0,0,0,106,100,2,0,1,0,0.0,5,0,0,0,1\n"
    ));
    out
}

/// Pisahkan dokumen ASS Quote Serif Kinetic Card v5 menjadi 3 layer selektif (1:1 referensi):
/// 1. `normal_gold_ass`: semua teks putih solid tajam (`QSerifReg`, `QSerifItal`, `QSerifBold`, `QSerifBoldKw`,
///    `QSansWhite`, `QDisplaySolid`) + pendaran 3-layer emas (`QGoldHalo`, `QGoldCore`).
/// 2. `exclusion_glass_ass`: HANYA kata hero kaca bertekstur (`QBracket` `[FORWARD]`/`[OFF]`,
///    `QDisplayCaps` `"VISION"`, `QSerifKw` `yourself`/`[courage]`, `QSansBold`) → `blend=all_mode=exclusion` + grain.
/// 3. `behind_punch_ass`: `QPunch` (`GET IT!`) → layer `behind_captions_ass` tepat di balik `person_matte`.
pub fn split_quote_card_layers(ass_content: &str) -> Option<(String, String, String)> {
    if !ass_content.contains("Style: QSerifReg,") || !ass_content.contains("Style: QPunch,") {
        return None;
    }
    let mut header = String::new();
    let mut normal_events = String::new();
    let mut glass_events = String::new();
    let mut behind_events = String::new();
    let mut in_events = false;

    for line in ass_content.lines() {
        if line.starts_with("[Events]") {
            in_events = true;
            header.push_str(line);
            header.push('\n');
            continue;
        }
        if !in_events {
            header.push_str(line);
            header.push('\n');
            continue;
        }
        if line.starts_with("Format:") {
            header.push_str(line);
            header.push('\n');
            continue;
        }
        if line.starts_with("Dialogue:") {
            let style_name = line.split(',').nth(3).unwrap_or("").trim();
            match style_name {
                "QPunch" => {
                    behind_events.push_str(line);
                    behind_events.push('\n');
                }
                "QBracket" | "QDisplayCaps" | "QSerifKw" | "QSansBold" => {
                    glass_events.push_str(line);
                    glass_events.push('\n');
                }
                _ => {
                    normal_events.push_str(line);
                    normal_events.push('\n');
                }
            }
        }
    }
    let normal_doc = if normal_events.is_empty() {
        String::new()
    } else {
        format!("{header}{normal_events}")
    };
    let glass_doc = if glass_events.is_empty() {
        String::new()
    } else {
        format!("{header}{glass_events}")
    };
    let behind_doc = if behind_events.is_empty() {
        String::new()
    } else {
        format!("{header}{behind_events}")
    };
    Some((normal_doc, glass_doc, behind_doc))
}

fn is_small_word(w: &str) -> bool {
    let n = norm(w);
    n.is_empty() || SMALL_FUNC_WORDS.contains(&n.as_str()) || STOPWORDS.contains(&n.as_str())
}

fn clean_word(w: &str) -> String {
    w.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'' && c != '!')
        .to_string()
}

/// Jika lebar estimasi melampaui `max_w`, kembalikan `(lebar_efektif, tag \fscx..\fscy..)` agar
/// kata panjang (mis. `GATEKEEPING`, `[PERBEDAAN]`) tidak pernah meluap keluar tepi kartu.
fn fit_scale_tag(est_w: f64, max_w: f64) -> (f64, String) {
    if est_w <= max_w || est_w <= 1.0 {
        return (est_w, String::new());
    }
    let sc = ((max_w / est_w) * 100.0).clamp(52.0, 100.0);
    (est_w * (sc / 100.0), format!("\\fscx{sc:.0}\\fscy{sc:.0}"))
}

fn pick_keyword_index(words: &[&CaptionWord], chosen: &[String]) -> usize {
    for (i, w) in words.iter().enumerate().rev() {
        let nw = norm(&w.text);
        if !is_small_word(&w.text) && chosen.iter().any(|c| c == &nw) {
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

/// Kelompokkan kata menjadi frasa 1–4 kata (durasi 0.9–1.75 s) dan pecah otomatis tepat di batas `camera_cuts`
/// agar teks Pembicara A tidak pernah bocor melintasi pergantian pembicara ke Pembicara B.
pub fn group_blocks_with_cuts<'a>(
    pages: &'a [CaptionPage],
    camera_cuts: &[f64],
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
                let crossed_cut = camera_cuts
                    .iter()
                    .any(|&ct| ct > prev.start_s + 0.05 && ct <= w.start_s + 0.05);
                crossed_cut
                    || cur.len() >= 4
                    || gap >= 0.65
                    || (gap >= 0.28 && cur.len() >= 2)
                    || span > 1.75
                    || (sent_end && cur.len() >= 2)
            }
        };
        if split {
            blocks.push(vec![w]);
        } else {
            blocks.last_mut().unwrap().push(w);
        }
    }

    // Gabungkan blok terlalu singkat (<0.70 s) jika masih dalam frasa wajar & tidak melintasi cut pembicara.
    let mut merged: Vec<Vec<&CaptionWord>> = Vec::with_capacity(blocks.len());
    for blk in blocks {
        let dur = blk.last().unwrap().end_s - blk[0].start_s;
        if let Some(prev) = merged.last_mut() {
            let prev_dur = prev.last().unwrap().end_s - prev[0].start_s;
            let prev_last = prev.last().unwrap();
            let gap = blk[0].start_s - prev_last.end_s;
            let combined_span = blk.last().unwrap().end_s - prev[0].start_s;
            let crossed_cut = camera_cuts
                .iter()
                .any(|&ct| ct > prev_last.start_s + 0.05 && ct <= blk[0].start_s + 0.05);
            if !crossed_cut
                && ((blk.len() == 1 && dur < 0.70) || (prev.len() == 1 && prev_dur < 0.70))
                && prev.len() + blk.len() <= 4
                && gap < 0.25
                && combined_span <= 1.90
            {
                prev.extend(blk);
                continue;
            }
        }
        merged.push(blk);
    }
    merged
}

pub fn group_blocks<'a>(
    pages: &'a [CaptionPage],
    muted: impl Fn(f64) -> bool,
) -> Vec<Vec<&'a CaptionWord>> {
    group_blocks_with_cuts(pages, &[], muted)
}

fn ass_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('{', "\\{").replace('}', "\\}")
}

fn est_width(text: &str, fs: f64, font: &str) -> f64 {
    measure_text_width(text, fs, font).unwrap_or_else(|| text.chars().count() as f64 * fs * 0.52)
}

/// Gradasi lembut abu-putih (3 tingkat warna + alpha moderat) agar tetap terbaca di latar podcast terang.
fn format_tail_gradient(text: &str, tail_chars: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    if n == 0 || tail_chars == 0 || tail_chars >= n {
        return ass_escape(text);
    }
    let split = n - tail_chars;
    let head: String = chars[..split].iter().collect();
    let tail = &chars[split..];
    let tlen = tail.len();
    // Di bawah real `EXCLUSION` blend, latar dinding sudah otomatis menghasilkan redup kaca alami,
    // sehingga gradasi ekor cukup sangat halus (silver-putih terang) tanpa membuat huruf kusam.
    let steps: [(&str, &str); 3] = [
        ("&HF4F4F4&", "&H00&"),
        ("&HE6E6E6&", "&H0A&"),
        ("&HD8D8D8&", "&H14&"),
    ];
    let mut out = format!("{{\\c&HFFFFFF&\\alpha&H00&}}{}", ass_escape(&head));
    for (idx, ch) in tail.iter().enumerate() {
        let bucket = (idx * steps.len() / tlen.max(1)).min(steps.len() - 1);
        let (col, alp) = steps[bucket];
        let mut s = String::new();
        s.push(*ch);
        out.push_str(&format!("{{\\c{col}\\alpha{alp}}}{}", ass_escape(&s)));
    }
    out
}

/// Primitif `caret_type`: ~30 fps per huruf + kursor `|` menempel di huruf terakhir, + opsional `fade_exit` & `exit_backspace`.
fn emit_caret_type(
    out: &mut String,
    text: &str,
    style: &str,
    t_start: f64,
    t_end: f64,
    x: f64,
    y: f64,
    exit_backspace: bool,
    fade_exit: bool,
) {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return;
    }
    let step_s = (1.0 / 30.0_f64)
        .max(0.034)
        .min((t_end - t_start) * 0.45 / chars.len().max(1) as f64)
        .max(1.0 / 30.0);
    let type_end = (t_start + chars.len() as f64 * step_s).min(t_end);
    let cursor_off = (type_end + 0.08).min(t_end);
    // Backspace di 0.16 s terakhir setelah keyword hard-cut (sesuai text_timeline Blok 3)
    let bs_dur = if exit_backspace && chars.len() >= 2 && (t_end - cursor_off) > 0.20 {
        0.16_f64.min((t_end - cursor_off) * 0.45)
    } else {
        0.0
    };
    let hold_end = (t_end - bs_dur).max(type_end);

    for ci in 1..=chars.len() {
        let c_start = t_start + (ci - 1) as f64 * step_s;
        if c_start >= hold_end - 0.01 {
            break;
        }
        let partial: String = chars[..ci].iter().collect();
        if ci < chars.len() {
            let c_end = (t_start + ci as f64 * step_s).min(hold_end);
            out.push_str(&format!(
                "Dialogue: 2,{},{},{style},,0,0,0,,{{\\an4\\pos({x:.1},{y:.1})}}{}|\n",
                format_ass_time(c_start),
                format_ass_time(c_end),
                ass_escape(&partial)
            ));
        } else {
            let emit_hold = |out: &mut String, s: f64, e: f64, suffix: &str| {
                let dur_ms = ((e - s) * 1000.0).round() as u32;
                let fade_tag = if fade_exit && dur_ms > 150 {
                    format!("\\t({},{},0.55,\\alpha&HFF&\\blur4.2)", dur_ms - 140, dur_ms)
                } else {
                    String::new()
                };
                out.push_str(&format!(
                    "Dialogue: 2,{},{},{style},,0,0,0,,{{\\an4\\pos({x:.1},{y:.1}){fade_tag}}}{}{suffix}\n",
                    format_ass_time(s),
                    format_ass_time(e),
                    ass_escape(&partial)
                ));
            };
            if cursor_off < hold_end - 0.02 {
                out.push_str(&format!(
                    "Dialogue: 2,{},{},{style},,0,0,0,,{{\\an4\\pos({x:.1},{y:.1})}}{}|\n",
                    format_ass_time(c_start),
                    format_ass_time(cursor_off),
                    ass_escape(&partial)
                ));
                emit_hold(out, cursor_off, hold_end, "");
            } else {
                emit_hold(out, c_start, hold_end, "");
            }
        }
    }

    // `exit_backspace`: hapus cepat dari kanan setelah keyword hard-cut
    if bs_dur > 0.02 {
        let bs_step = bs_dur / chars.len() as f64;
        for rem in (1..chars.len()).rev() {
            let s = hold_end + (chars.len() - 1 - rem) as f64 * bs_step;
            let e = (s + bs_step).min(t_end);
            let partial: String = chars[..rem].iter().collect();
            out.push_str(&format!(
                "Dialogue: 2,{},{},{style},,0,0,0,,{{\\an4\\pos({x:.1},{y:.1})}}{}|\n",
                format_ass_time(s),
                format_ass_time(e),
                ass_escape(&partial)
            ));
        }
    }
}

/// Gerak halus tunggal `\move` kontinu + optical blur settle + smooth fade (bebas patahan kecepatan & flicker).
fn emit_eased_move(
    out: &mut String,
    text: &str,
    style: &str,
    t_start: f64,
    t_end: f64,
    from: (f64, f64),
    to: (f64, f64),
    dur_s: f64,
    clip_box: (i32, i32, i32, i32),
    max_blur: f64,
    extra_tags: &str,
    fade_exit: bool,
) {
    let move_end = (t_start + dur_s).min(t_end);
    let dur_ms = ((move_end - t_start).max(0.06) * 1000.0).round() as u32;
    let total_ms = ((t_end - t_start).max(0.08) * 1000.0).round() as u32;
    let (cl, ct, cr, cb) = clip_box;
    let esc = ass_escape(text);
    let init_blur = if max_blur > 0.05 { max_blur } else { 3.2 };
    let blur_in = format!("\\blur{init_blur:.1}\\t(0,{dur_ms},0.35,\\blur0)");
    let fade_out_ms = if fade_exit { 145.min(total_ms / 3) } else { 40.min(total_ms / 4) };
    let fade_in_ms = 85.min(dur_ms / 2);
    let blur_out = if fade_exit && total_ms > dur_ms + 130 {
        format!("\\t({},{},0.55,\\blur4.5)", total_ms - fade_out_ms, total_ms)
    } else {
        String::new()
    };
    out.push_str(&format!(
        "Dialogue: 2,{},{},{style},,0,0,0,,{{\\an5\\move({:.2},{:.2},{:.2},{:.2},0,{dur_ms}){extra_tags}{blur_in}{blur_out}\\fad({fade_in_ms},{fade_out_ms})\\clip({cl},{ct},{cr},{cb})}}{esc}\n",
        format_ass_time(t_start),
        format_ass_time(t_end),
        from.0,
        from.1,
        to.0,
        to.1,
    ));
}

/// Primitif `slide_in_left_masked`: geser dari `x - 0.6w` ke `x` dengan `\move` kontinu + `\clip` kotak baris.
fn emit_slide_in_left_masked(
    out: &mut String,
    text: &str,
    style: &str,
    fs: f64,
    font: &str,
    t_start: f64,
    t_end: f64,
    x: f64,
    y: f64,
    dur_ms: u32,
    fade_exit: bool,
) {
    let w = est_width(text, fs, font).max(24.0);
    let x_from = x - w * 0.6;
    let c_left = (x - w * 0.52).round() as i32;
    let c_right = (x + w * 0.56).round() as i32;
    let c_top = (y - fs * 0.85).round() as i32;
    let c_bot = (y + fs * 0.85).round() as i32;
    emit_eased_move(
        out,
        text,
        style,
        t_start,
        t_end,
        (x_from, y),
        (x, y),
        dur_ms as f64 / 1000.0,
        (c_left, c_top, c_right, c_bot),
        0.0,
        "",
        fade_exit,
    );
}

/// Primitif `slide_up_blur_masked`: naik dari bawah kotak baris dengan `\move` kontinu + blur mengecil + `\clip`.
fn emit_slide_up_blur_masked(
    out: &mut String,
    text: &str,
    style: &str,
    fs: f64,
    font: &str,
    t_start: f64,
    t_end: f64,
    x: f64,
    y: f64,
    fit_tag: &str,
    fade_exit: bool,
) {
    let w = est_width(text, fs, font).max(24.0);
    let y_from = y + fs * 0.72;
    let c_left = (x - w * 0.58).round() as i32;
    let c_right = (x + w * 0.58).round() as i32;
    let c_top = (y - fs * 0.85).round() as i32;
    let c_bot = (y + fs * 0.90).round() as i32;
    emit_eased_move(
        out,
        text,
        style,
        t_start,
        t_end,
        (x, y_from),
        (x, y),
        0.20,
        (c_left, c_top, c_right, c_bot),
        4.0,
        fit_tag,
        fade_exit,
    );
}

/// Primitif `tail_dim_static`: huruf awal 100% putih, ekor 30-45% huruf terakhir bergradien abu-putih lembut.
fn emit_tail_dim_static(
    out: &mut String,
    text: &str,
    pure_word_len: usize,
    style: &str,
    t_start: f64,
    t_end: f64,
    x: f64,
    y: f64,
    fit_tag: &str,
    fade_exit: bool,
) {
    let tail_n = if pure_word_len >= 4 {
        ((pure_word_len as f64) * 0.35).round().max(1.0) as usize
    } else {
        0
    };
    let formatted = format_tail_gradient(text, tail_n);
    let exit_tag = if fade_exit {
        "\\fad(65,110)".to_string()
    } else {
        "\\fad(65,55)".to_string()
    };
    out.push_str(&format!(
        "Dialogue: 2,{},{},{style},,0,0,0,,{{\\an5\\pos({x:.1},{y:.1}){fit_tag}{exit_tag}}}{formatted}\n",
        format_ass_time(t_start),
        format_ass_time(t_end)
    ));
}

/// Primitif `sweep_dim_rtl`: muncul putih penuh, lalu meredup bergradien dari kanan ke kiri (~0.10 s/huruf).
fn emit_sweep_dim_rtl(
    out: &mut String,
    text: &str,
    style: &str,
    t_start: f64,
    t_end: f64,
    x: f64,
    y: f64,
    fit_tag: &str,
) {
    let n = text.chars().count().max(1);
    let dur = (t_end - t_start).max(0.25);
    let step_s = 0.10_f64.min((dur * 0.55) / n as f64).max(0.05);
    let sweep_steps = n.min(4);
    let sweep_total = sweep_steps as f64 * step_s;
    let hold_end = (t_end - sweep_total).max(t_start + 0.15).min(t_end);

    out.push_str(&format!(
        "Dialogue: 2,{},{},{style},,0,0,0,,{{\\an5\\pos({x:.1},{y:.1}){fit_tag}\\fad(90,0)}}{}\n",
        format_ass_time(t_start),
        format_ass_time(hold_end),
        ass_escape(text)
    ));

    for s_i in 1..=sweep_steps {
        let s = hold_end + (s_i - 1) as f64 * step_s;
        if s >= t_end - 0.01 {
            break;
        }
        let e = if s_i == sweep_steps { t_end } else { (s + step_s).min(t_end) };
        let formatted = format_tail_gradient(text, s_i);
        out.push_str(&format!(
            "Dialogue: 2,{},{},{style},,0,0,0,,{{\\an5\\pos({x:.1},{y:.1}){fit_tag}}}{formatted}\n",
            format_ass_time(s),
            format_ass_time(e)
        ));
    }
}

/// Primitif `pop` dengan mode `append` dan opsi `fade_exit`.
fn emit_pop_phrase_append(
    out: &mut String,
    words: &[&CaptionWord],
    style: &str,
    t_end: f64,
    x: f64,
    y: f64,
    lowercase: bool,
    fade_exit: bool,
) {
    for wi in 0..words.len() {
        let w_start = words[wi].start_s;
        let is_last = wi + 1 == words.len();
        let w_end = if !is_last {
            words[wi + 1].start_s.min(t_end).max(w_start + 0.04)
        } else {
            t_end
        };
        let prefix: String = words[..=wi]
            .iter()
            .map(|w| {
                let c = clean_word(&w.text);
                if lowercase { c.to_lowercase() } else { c }
            })
            .collect::<Vec<_>>()
            .join(" ");
        let dur_ms = ((w_end - w_start) * 1000.0).round() as u32;
        let fade_tag = if is_last && fade_exit && dur_ms > 150 {
            format!("\\t({},{},0.55,\\alpha&HFF&\\blur4.2)", dur_ms - 140, dur_ms)
        } else {
            String::new()
        };
        out.push_str(&format!(
            "Dialogue: 2,{},{},{style},,0,0,0,,{{\\an4\\pos({x:.1},{y:.1}){fade_tag}}}{}\n",
            format_ass_time(w_start),
            format_ass_time(w_end),
            ass_escape(&prefix)
        ));
    }
}

/// Estimasi `face_cx` aktif pada rentang blok `[t_start, t_end]` dari sampel wajah dinamis.
fn block_face_cx(t_start: f64, t_end: f64, face_samples: &[(f64, f64)], fallback: Option<f64>) -> Option<f64> {
    if face_samples.is_empty() {
        return fallback;
    }
    let mut vals: Vec<f64> = face_samples
        .iter()
        .filter(|&&(t, _)| t >= t_start - 0.15 && t <= t_end + 0.15)
        .map(|&(_, cx)| cx)
        .collect();
    if vals.is_empty() {
        let mid = (t_start + t_end) * 0.5;
        return face_samples
            .iter()
            .min_by(|a, b| (a.0 - mid).abs().partial_cmp(&(b.0 - mid).abs()).unwrap_or(std::cmp::Ordering::Equal))
            .map(|&(_, cx)| cx)
            .or(fallback);
    }
    vals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    Some(vals[vals.len() / 2])
}

/// Hasilkan event ASS untuk semua blok `Quote Serif Kinetic Card` v3 dengan pelacakan pembicara dinamis
/// (`face_samples` + `camera_cuts`) agar posisi teks otomatis berpindah sisi saat pembicara berganti.
pub fn events_with_face(
    pages: &[CaptionPage],
    _style: &ClipStyle,
    chosen: &[String],
    res_x: u32,
    res_y: u32,
    face_cx: Option<f64>,
    face_samples: &[(f64, f64)],
    camera_cuts: &[f64],
    muted: impl Fn(f64) -> bool,
) -> String {
    let blocks = group_blocks_with_cuts(pages, camera_cuts, muted);
    if blocks.is_empty() {
        return String::new();
    }

    let (sup_serif_fs, sup_sans_fs, kw_display_fs, kw_serif_fs, bracket_fs, punch_fs, whisper_fs) =
        card_font_sizes(res_x);
    let card_w = (res_x as f64 * CARD_INSET_WIDTH_PCT).round();
    let card_h = (card_w / CARD_INSET_ASPECT).round();
    let card_left = (res_x as f64 - card_w) / 2.0;
    let card_top = (res_y as f64 - card_h) / 2.0;
    let kw_cap = card_w * 0.073;
    let sup_cap = card_w * 0.035;
    let scale_576 = res_x as f64 / 576.0;

    // Pita Y: 46–58% tinggi kartu (di bawah wajah 10–40%).
    let base_y = card_top + card_h * 0.52;

    let cycle = [
        BlockPattern::CaretFadeDim,      // 1. `and I was LIKE` (Newsreader solid + Playfair solid blur-in/out)
        BlockPattern::PopGoldGlow,       // 2. `time to become A MAN` (Poppins solid + 3-layer Sun-Gold blur bloom)
        BlockPattern::CaretBracketTail,  // 3. `walk [FORWARD]` (Newsreader solid + Archivo Black textured glass)
        BlockPattern::SlideSweepRtl,     // 4. `peripheral "VISION"` (Newsreader blur-slide + Playfair textured glass RTL)
        BlockPattern::PunchExpand,       // 5. `GET IT!` (Playfair giant behind-person masked center-out blur bloom)
        BlockPattern::SlideLeftUpBlur,   // 6. `own yourself` (Newsreader blur-slide + Newsreader Kw blurry rise-up glass)
        BlockPattern::PopPhraseTailDim,  // 7. `walk forward with more [courage]` (Newsreader solid pop + glass bracket)
        BlockPattern::ItalicVerticalMix, // 8. `and start / becoming / the man` (Newsreader Italic + +78° vertical)
        BlockPattern::RapidSwapCaps,     // 9. `YOU -> WANNA -> BE` (Playfair solid rapid center swap + blur flash)
        BlockPattern::BoldCascade,       // 10. `instead of / acting / like it` (Gelasio Bold solid right-aligned cascade)
        BlockPattern::CaretBoldBracket,  // 11. `and putting it [OFF]` (Gelasio Bold solid caret + Archivo Black glass)
    ];

    let mut out = String::new();
    let mut last_gold_s = -100.0_f64;
    let mut last_punch_s = -100.0_f64;

    for (b_idx, blk) in blocks.iter().enumerate() {
        let t_start = blk[0].start_s;
        let last_end = blk.last().unwrap().end_s;
        let next_start = blocks
            .get(b_idx + 1)
            .map(|nb| nb[0].start_s)
            .unwrap_or(last_end + 0.50);
        // Jangan biarkan blok melampaui batas cut pembicara berikutnya
        let cut_ceiling = camera_cuts
            .iter()
            .copied()
            .find(|&ct| ct > t_start + 0.12 && ct < next_start)
            .unwrap_or(next_start);

        let all_small = blk.iter().all(|w| is_small_word(&w.text));
        let mut pat = cycle[b_idx % cycle.len()];

        // Budget & adaptasi semantik jumlah kata:
        // - PunchBehind (`GET IT!`) maks 1 per 14s & butuh durasi bersih >=0.55s sebelum cut kamera
        // - GoldGlow (`A MAN`) maks 1 per 10s
        // - ItalicVerticalMix / RapidSwapCaps / BoldCascade otomatis turun ke SlideLeftUpBlur jika blok cuma 1 kata
        let avail_before_cut = (cut_ceiling - 0.03 - t_start).max(0.0);
        if all_small {
            pat = BlockPattern::SlideLeftUpBlur;
        } else {
            if pat == BlockPattern::PunchExpand
                && ((t_start - last_punch_s < 14.0) || avail_before_cut < 0.55)
            {
                pat = BlockPattern::SlideLeftUpBlur;
            }
            if pat == BlockPattern::PopGoldGlow && (t_start - last_gold_s < 10.0) {
                pat = BlockPattern::CaretFadeDim;
            }
            if matches!(
                pat,
                BlockPattern::ItalicVerticalMix | BlockPattern::RapidSwapCaps | BlockPattern::BoldCascade
            ) && blk.len() < 2
            {
                pat = BlockPattern::SlideLeftUpBlur;
            }
        }

        // Tail padding rapat (+0.14s normal, +0.10s behind-person) agar jeda antar pikiran bersih & tidak bocor cut
        let tail_pad = match pat {
            BlockPattern::PunchExpand => 0.10,
            BlockPattern::RapidSwapCaps => 0.12,
            _ => 0.15,
        };
        let min_dur = if pat == BlockPattern::PunchExpand { 0.55 } else { 0.78 };
        let t_end = (last_end + tail_pad)
            .max(t_start + min_dur)
            .min(cut_ceiling - 0.03)
            .max(t_start + 0.10);

        // Variasi X dinamis per blok mengikuti pembicara aktif (`face_cx(t)`).
        let dyn_face = block_face_cx(t_start, t_end, face_samples, face_cx);
        let open_x_fracs: [f64; 3] = match dyn_face {
            Some(fc) if fc < 0.45 => [0.56, 0.62, 0.48],
            Some(fc) if fc > 0.55 => [0.42, 0.36, 0.50],
            _ => [0.50, 0.43, 0.57],
        };
        let anchor_x = match pat {
            BlockPattern::PunchExpand | BlockPattern::PopGoldGlow | BlockPattern::RapidSwapCaps => {
                card_left + card_w * 0.50
            }
            _ => card_left + card_w * open_x_fracs[b_idx % open_x_fracs.len()],
        };

        let kw_i = pick_keyword_index(blk, chosen);
        let raw_kw = clean_word(&blk[kw_i].text);
        let sup_words = &blk[..kw_i];
        let sup_text: String = sup_words
            .iter()
            .map(|w| clean_word(&w.text).to_lowercase())
            .collect::<Vec<_>>()
            .join(" ");

        match pat {
            BlockPattern::CaretFadeDim => {
                let kw = raw_kw.to_uppercase();
                let raw_w = est_width(&kw, kw_display_fs, "Playfair Display") * 1.06;
                let (kw_w, fit_tag) = fit_scale_tag(raw_w, card_w * 0.86);
                let half = (kw_w / 2.0).min(card_w * 0.43);
                let kw_x = (anchor_x + card_w * 0.04)
                    .clamp(card_left + card_w * 0.07 + half, card_left + card_w * 0.93 - half);
                let kw_y = base_y + kw_cap * 0.48;
                if !sup_text.is_empty() {
                    let sup_w = est_width(&sup_text, sup_serif_fs, "Newsreader");
                    let sup_x = (kw_x - half * 0.85)
                        .clamp(card_left + card_w * 0.08, (card_left + card_w * 0.92 - sup_w).max(card_left + card_w * 0.08));
                    let sup_y = kw_y - kw_cap * 1.15 - sup_cap * 0.25;
                    emit_caret_type(&mut out, &sup_text, "QSerifReg", t_start, t_end, sup_x, sup_y, false, true);
                }
                let kw_start = blk[kw_i].start_s.min(t_end - 0.05);
                let total_ms = ((t_end - kw_start) * 1000.0).max(200.0).round() as u32;
                let fade_out = if total_ms > 200 {
                    format!("\\t({},{},0.55,\\alpha&HFF&\\blur4.5)", total_ms - 140, total_ms)
                } else {
                    String::new()
                };
                // `LIKE` solid putih Playfair Display: masuk dengan optical blur halus & keluar blur-dissolve (1:1 `deep_A`)
                out.push_str(&format!(
                    "Dialogue: 2,{},{},QDisplaySolid,,0,0,0,,{{\\an5\\pos({kw_x:.1},{kw_y:.1}){fit_tag}\\alpha&HFF&\\blur4.5\\t(0,180,0.38,\\alpha&H00&\\blur0){fade_out}}}{}\n",
                    format_ass_time(kw_start),
                    format_ass_time(t_end),
                    ass_escape(&kw)
                ));
            }
            BlockPattern::PopGoldGlow => {
                last_gold_s = t_start;
                let kw = raw_kw.to_uppercase();
                let kw_y = base_y + kw_cap * 0.42;
                // Kicker rapat tepat di atas pendaran emas tanpa menyentuh puncak huruf (`time to become`)
                let sup_y = kw_y - kw_cap * 1.02;
                if !sup_words.is_empty() {
                    let sup_w = est_width(&sup_text, sup_sans_fs, "Poppins");
                    let sup_x = (anchor_x - sup_w / 2.0)
                        .clamp(card_left + card_w * 0.08, (card_left + card_w * 0.92 - sup_w).max(card_left + card_w * 0.08));
                    emit_pop_phrase_append(&mut out, sup_words, "QSansWhite", t_end, sup_x, sup_y, true, false);
                }
                let raw_base_w = est_width(&kw, kw_display_fs, "Playfair Display").max(1.0) * 1.06;
                let (base_w, fit_tag) = fit_scale_tag(raw_base_w, card_w * 0.80);
                let gaps = kw.chars().count().saturating_sub(1).max(1) as f64;
                let max_extra = ((card_w * 0.86 - base_w).max(0.0) / gaps).min(16.0);
                let target_extra = ((base_w * 0.24) / gaps).clamp(2.0, max_extra.max(2.0));
                let fsp0 = (target_extra * 0.25).round() as i32;
                let fsp1 = target_extra.round() as i32;
                let kw_start_s = blk[kw_i].start_s.min(t_end - 0.12);
                let kw_start = format_ass_time(kw_start_s);
                let end_str = format_ass_time(t_end);

                // 3-layer Sun-Gold Atmospheric Bloom (`deep_A` Row 3 Col 1-6 `A MAN` 1:1):
                // Masuk dengan pendaran optikal blurry (`\blur6.5 -> 0`) sambil tracking huruf melebar perlahan.
                let blur_inner = (16.0 * scale_576).round();
                let blur_outer = (38.0 * scale_576).round();
                let glow_ms = ((t_end - kw_start_s) * 1000.0).clamp(250.0, 800.0).round() as u32;
                let focus_ms = (glow_ms / 2).clamp(160, 260);

                out.push_str(&format!(
                    "Dialogue: 0,{kw_start},{end_str},QGoldHalo,,0,0,0,,{{\\an5\\pos({anchor_x:.1},{kw_y:.1}){fit_tag}\\3c&H0018B8F0&\\bord{:.1}\\blur{blur_outer:.0}\\alpha&H78&\\fad(140,80)\\fsp{fsp0}\\t(0,{glow_ms},0.45,\\fsp{fsp1}\\alpha&H48&)}}{}\n",
                    13.0 * scale_576,
                    ass_escape(&kw)
                ));
                out.push_str(&format!(
                    "Dialogue: 1,{kw_start},{end_str},QGoldHalo,,0,0,0,,{{\\an5\\pos({anchor_x:.1},{kw_y:.1}){fit_tag}\\3c&H0048DEFF&\\bord{:.1}\\blur{blur_inner:.0}\\alpha&H44&\\fad(140,80)\\fsp{fsp0}\\t(0,{glow_ms},0.45,\\fsp{fsp1}\\alpha&H18&)}}{}\n",
                    5.5 * scale_576,
                    ass_escape(&kw)
                ));
                out.push_str(&format!(
                    "Dialogue: 2,{kw_start},{end_str},QGoldCore,,0,0,0,,{{\\an5\\pos({anchor_x:.1},{kw_y:.1}){fit_tag}\\blur6.5\\t(0,{focus_ms},0.35,\\blur0)\\fad(130,80)\\fsp{fsp0}\\t(0,{glow_ms},0.45,\\fsp{fsp1})}}{}\n",
                    ass_escape(&kw)
                ));
            }
            BlockPattern::CaretBracketTail | BlockPattern::CaretBoldBracket => {
                let kw = format!("[{}]", raw_kw.to_uppercase());
                let raw_w = est_width(&kw, bracket_fs, "Archivo Black") * 1.14;
                let (kw_w, fit_tag) = fit_scale_tag(raw_w, card_w * 0.86);
                let half = (kw_w / 2.0).min(card_w * 0.43);
                let kw_x = anchor_x.clamp(card_left + card_w * 0.07 + half, card_left + card_w * 0.93 - half);
                let kw_y = base_y + kw_cap * 0.44;
                let kicker_style = if pat == BlockPattern::CaretBoldBracket { "QSerifBold" } else { "QSerifReg" };
                let kw_start_s = blk[kw_i].start_s.min(t_end - 0.12);
                let do_bs = pat == BlockPattern::CaretBracketTail && (t_end - kw_start_s) > 0.36;
                let kw_end_s = if do_bs { (t_end - 0.16).max(kw_start_s + 0.12) } else { t_end };
                if !sup_text.is_empty() {
                    let sup_w = est_width(&sup_text, sup_serif_fs, "Newsreader");
                    let sup_x = (kw_x - half * 0.45)
                        .clamp(card_left + card_w * 0.08, (card_left + card_w * 0.92 - sup_w).max(card_left + card_w * 0.08));
                    // Kicker `walk` duduk bersih tepat di atas puncak `[FORWARD]` tanpa menabrak huruf
                    let sup_y = kw_y - kw_cap * 0.98;
                    emit_caret_type(&mut out, &sup_text, kicker_style, t_start, t_end, sup_x, sup_y, do_bs, false);
                }
                emit_tail_dim_static(&mut out, &kw, raw_kw.chars().count(), "QBracket", kw_start_s, kw_end_s, kw_x, kw_y, &fit_tag, false);
            }
            BlockPattern::SlideSweepRtl => {
                let kw = format!("\"{}\"", raw_kw.to_uppercase());
                let raw_w = est_width(&kw, kw_display_fs, "Playfair Display") * 1.10;
                let (kw_w, fit_tag) = fit_scale_tag(raw_w, card_w * 0.86);
                let half = (kw_w / 2.0).min(card_w * 0.43);
                let kw_x = anchor_x.clamp(card_left + card_w * 0.07 + half, card_left + card_w * 0.93 - half);
                let kw_y = base_y + kw_cap * 0.44;
                if !sup_text.is_empty() {
                    let sup_w = est_width(&sup_text, sup_serif_fs, "Newsreader");
                    let sup_half = (sup_w / 2.0).min(card_w * 0.42);
                    let sup_x = (kw_x - half * 0.15)
                        .clamp(card_left + card_w * 0.08 + sup_half, card_left + card_w * 0.92 - sup_half);
                    // Kicker `peripheral` duduk bersih tepat di atas `"VISION"` tanpa menabrak huruf
                    let sup_y = kw_y - kw_cap * 1.06;
                    emit_slide_in_left_masked(
                        &mut out,
                        &sup_text,
                        "QSerifReg",
                        sup_serif_fs,
                        "Newsreader",
                        t_start,
                        t_end,
                        sup_x,
                        sup_y,
                        270,
                        false,
                    );
                }
                emit_sweep_dim_rtl(&mut out, &kw, "QDisplayCaps", blk[kw_i].start_s.min(t_end - 0.12), t_end, kw_x, kw_y, &fit_tag);
            }
            BlockPattern::PunchExpand => {
                // v4 Behind-Person Mask (`GET IT!` F217..F240 1:1):
                // Dirender di layer `behind_captions_ass` tepat di balik kepala & bahu pembicara (person-matte)!
                // Memakai animasi per-huruf center-out smooth optical bloom (`\alpha&HFF&\blur7.5` -> `\alpha&H00&\blur0`)
                // memancar dari huruf tengah ke tepi kiri+kanan (tanpa potongan pisau `\clip` keras!) + micro-settle 96%->100%.
                last_punch_s = t_start;
                let short_two = blk.len() <= 2
                    && blk.iter().map(|w| clean_word(&w.text).chars().count()).sum::<usize>() <= 7;
                let phrase = if short_two {
                    blk.iter().map(|w| clean_word(&w.text).to_uppercase()).collect::<Vec<_>>().join(" ")
                } else if kw_i > 0
                    && (clean_word(&blk[kw_i - 1].text).chars().count() + raw_kw.chars().count()) <= 7
                {
                    format!(
                        "{} {}",
                        clean_word(&blk[kw_i - 1].text).to_uppercase(),
                        raw_kw.to_uppercase()
                    )
                } else {
                    raw_kw.to_uppercase()
                };
                let est_w = est_width(&phrase, punch_fs, "Playfair Display").max(1.0);
                // Isi selebar 94% kartu dengan tinggi tetap megah (`target_y >= 76%`) seperti `GET IT!`
                let target_x = ((card_w * 0.94) / est_w * 100.0).clamp(48.0, 114.0);
                let target_y = target_x.max(76.0).min(114.0);
                let start_x = (target_x * 0.96).round();
                let start_y = (target_y * 0.96).round();
                // Duduk di pita leher & bahu (48% tinggi kartu — identik `GET IT!`)
                let punch_y = card_top + card_h * 0.48;
                let span_ms = ((t_end - t_start) * 1000.0).max(320.0);
                let settle_ms = (span_ms * 0.46).clamp(260.0, 400.0).round() as i32;
                let fade_out_ms = (span_ms * 0.16).clamp(85.0, 130.0).round() as i32;

                // Per-character center-out liquid bloom (After Effects Range Selector Smooth Center-Out)
                let chars: Vec<char> = phrase.chars().collect();
                let n_chars = chars.len().max(1);
                let center = (n_chars as f64 - 1.0) * 0.5;
                let max_dist = center.max(1.0);
                let total_stagger = (span_ms * 0.24).clamp(130.0, 210.0);
                let per_char_fade = (span_ms * 0.28).clamp(170.0, 230.0);
                let mut bloom_body = String::with_capacity(phrase.len() * 48);
                for (ci, ch) in chars.iter().enumerate() {
                    let s = ch.to_string();
                    let esc = ass_escape(&s);
                    if *ch == ' ' {
                        bloom_body.push_str("{\\alpha&H00&\\blur0} ");
                        continue;
                    }
                    let dist = (ci as f64 - center).abs();
                    let t0 = ((dist / max_dist) * total_stagger).round() as i32;
                    let t1 = (t0 as f64 + per_char_fade).min(span_ms * 0.72).max(t0 as f64 + 90.0).round() as i32;
                    bloom_body.push_str(&format!(
                        "{{\\alpha&HFF&\\blur7.5\\t({t0},{t1},0.42,\\alpha&H00&\\blur0)}}{esc}"
                    ));
                }
                out.push_str(&format!(
                    "Dialogue: 2,{},{},QPunch,,0,0,0,,{{\\an5\\pos({anchor_x:.1},{punch_y:.1})\\fscx{start_x:.0}\\fscy{start_y:.0}\\t(0,{settle_ms},0.35,\\fscx{target_x:.0}\\fscy{target_y:.0})\\fad(0,{fade_out_ms})}}{bloom_body}\n",
                    format_ass_time(t_start),
                    format_ass_time(t_end),
                ));
            }
            BlockPattern::SlideLeftUpBlur => {
                let kw = raw_kw.to_lowercase();
                let raw_w = est_width(&kw, kw_serif_fs, "Newsreader") * 1.05;
                let (kw_w, fit_tag) = fit_scale_tag(raw_w, card_w * 0.86);
                let half = (kw_w / 2.0).min(card_w * 0.43);
                let kw_x = anchor_x.clamp(card_left + card_w * 0.07 + half, card_left + card_w * 0.93 - half);
                let kw_y = base_y + kw_cap * 0.45;
                if !sup_text.is_empty() {
                    let sup_w = est_width(&sup_text, sup_serif_fs, "Newsreader");
                    let sup_half = (sup_w / 2.0).min(card_w * 0.42);
                    let sup_x = (kw_x - half * 0.55)
                        .clamp(card_left + card_w * 0.08 + sup_half, card_left + card_w * 0.92 - sup_half);
                    let sup_y = kw_y - kw_cap * 1.15 - sup_cap * 0.25;
                    emit_slide_in_left_masked(
                        &mut out,
                        &sup_text,
                        "QSerifReg",
                        sup_serif_fs,
                        "Newsreader",
                        t_start,
                        t_end,
                        sup_x,
                        sup_y,
                        140,
                        true,
                    );
                }
                emit_slide_up_blur_masked(
                    &mut out,
                    &kw,
                    "QSerifKw",
                    kw_serif_fs,
                    "Newsreader",
                    blk[kw_i].start_s.min(t_end - 0.12),
                    t_end,
                    kw_x,
                    kw_y,
                    &fit_tag,
                    true,
                );
            }
            BlockPattern::PopPhraseTailDim => {
                let kw = format!("[{}]", raw_kw.to_lowercase());
                let raw_w = est_width(&kw, kw_serif_fs, "Newsreader") * 1.05;
                let (kw_w, fit_tag) = fit_scale_tag(raw_w, card_w * 0.86);
                let half = (kw_w / 2.0).min(card_w * 0.43);
                let kw_x = anchor_x.clamp(card_left + card_w * 0.07 + half, card_left + card_w * 0.93 - half);
                let kw_y = base_y + kw_cap * 0.48;
                if !sup_words.is_empty() {
                    let sup_w = est_width(&sup_text, sup_serif_fs, "Newsreader");
                    let sup_x = (kw_x - half * 0.85)
                        .clamp(card_left + card_w * 0.08, (card_left + card_w * 0.92 - sup_w).max(card_left + card_w * 0.08));
                    let sup_y = kw_y - kw_cap * 1.15 - sup_cap * 0.25;
                    emit_pop_phrase_append(&mut out, sup_words, "QSerifReg", t_end, sup_x, sup_y, true, true);
                }
                emit_tail_dim_static(&mut out, &kw, raw_kw.chars().count(), "QSerifKw", blk[kw_i].start_s.min(t_end - 0.12), t_end, kw_x, kw_y, &fit_tag, true);
            }
            BlockPattern::ItalicVerticalMix => {
                // Blok 8 (`deep_C` Row 3 `and start / becoming / the man` 1:1):
                // Newsreader Italic solid putih: frasa 1 geser masuk dari kanan, kata 2 mekar blurry->tajam di atas-kanan,
                // kata 3 miring vertikal +78° tepat di sampingnya!
                let rx = (anchor_x + card_w * 0.16).clamp(card_left + card_w * 0.56, card_left + card_w * 0.88);
                let main_y = card_top + card_h * 0.56;
                let top_y = main_y - whisper_fs * 0.92;
                let lead_phrase = if blk.len() >= 3 {
                    format!(
                        "{} {}",
                        clean_word(&blk[0].text).to_lowercase(),
                        clean_word(&blk[1].text).to_lowercase()
                    )
                } else {
                    clean_word(&blk[0].text).to_lowercase()
                };
                let lead_w = est_width(&lead_phrase, whisper_fs, "Newsreader").max(30.0);
                let lead_x = (rx - lead_w * 0.5).clamp(card_left + card_w * 0.24, card_left + card_w * 0.78);
                let lead_from = lead_x + lead_w * 0.45;
                emit_eased_move(
                    &mut out,
                    &lead_phrase,
                    "QSerifItal",
                    blk[0].start_s,
                    t_end,
                    (lead_from, main_y),
                    (lead_x, main_y),
                    0.22,
                    (
                        (lead_x - lead_w * 0.58).round() as i32,
                        (main_y - whisper_fs * 0.9).round() as i32,
                        (lead_x + lead_w * 0.58).round() as i32,
                        (main_y + whisper_fs * 0.9).round() as i32,
                    ),
                    3.8,
                    "",
                    true,
                );
                let second_i = if blk.len() >= 3 { 2 } else { 1 };
                if let Some(w2) = blk.get(second_i) {
                    let s2 = w2.start_s.min(t_end - 0.10);
                    let dur2 = ((t_end - s2) * 1000.0).max(160.0).round() as u32;
                    let out2 = if dur2 > 180 {
                        format!("\\t({},{},0.55,\\alpha&HFF&\\blur4.5)", dur2 - 120, dur2)
                    } else {
                        String::new()
                    };
                    let x2 = (lead_x + lead_w * 0.18).clamp(card_left + card_w * 0.22, card_left + card_w * 0.84);
                    out.push_str(&format!(
                        "Dialogue: 2,{},{},QSerifItal,,0,0,0,,{{\\an5\\pos({x2:.1},{top_y:.1})\\alpha&HFF&\\blur5.0\\t(0,190,0.38,\\alpha&H00&\\blur0){out2}}}{}\n",
                        format_ass_time(s2),
                        format_ass_time(t_end),
                        ass_escape(&clean_word(&w2.text).to_lowercase())
                    ));
                }
                if let Some(w3) = blk.get(3) {
                    let s3 = w3.start_s.min(t_end - 0.10);
                    let rot_x = (lead_x - lead_w * 0.44).clamp(card_left + card_w * 0.16, card_left + card_w * 0.72);
                    let rot_y = (main_y + top_y) * 0.5 - whisper_fs * 0.20;
                    out.push_str(&format!(
                        "Dialogue: 2,{},{},QSerifItal,,0,0,0,,{{\\an5\\pos({rot_x:.1},{rot_y:.1})\\frz78\\alpha&HFF&\\blur4.0\\t(0,140,0.38,\\alpha&H00&\\blur0)\\fad(0,90)}}{}\n",
                        format_ass_time(s3),
                        format_ass_time(t_end),
                        ass_escape(&clean_word(&w3.text).to_lowercase())
                    ));
                }
            }
            BlockPattern::RapidSwapCaps => {
                // Blok 9 (`deep_C` Row 4 `YOU -> WANNA -> BE` 1:1):
                // Playfair Display Caps solid putih di tengah, tracking lebar `\fsp10`,
                // setiap ganti kata masuk dengan optical blur flash singkat (`\blur5.5 -> 0`).
                for wi in 0..blk.len() {
                    let ws = blk[wi].start_s;
                    let we = if wi + 1 < blk.len() {
                        blk[wi + 1].start_s.min(t_end).max(ws + 0.08)
                    } else {
                        t_end
                    };
                    let cap_w = clean_word(&blk[wi].text).to_uppercase();
                    if cap_w.is_empty() {
                        continue;
                    }
                    let raw_w = est_width(&cap_w, kw_display_fs, "Playfair Display") * 1.18;
                    let (eff_w, fit_tag) = fit_scale_tag(raw_w, card_w * 0.84);
                    let half = (eff_w / 2.0).min(card_w * 0.42);
                    let wx = anchor_x.clamp(card_left + card_w * 0.08 + half, card_left + card_w * 0.92 - half);
                    let swap_ms = ((we - ws) * 1000.0 * 0.45).clamp(80.0, 145.0).round() as u32;
                    out.push_str(&format!(
                        "Dialogue: 2,{},{},QDisplaySolid,,0,0,0,,{{\\an5\\pos({wx:.1},{base_y:.1}){fit_tag}\\fsp10\\blur5.5\\alpha&HC0&\\t(0,{swap_ms},0.32,\\blur0\\alpha&H00&)\\fad(0,40)}}{}\n",
                        format_ass_time(ws),
                        format_ass_time(we),
                        ass_escape(&cap_w)
                    ));
                }
            }
            BlockPattern::BoldCascade => {
                // Blok 10 (`deep_D` Row 1 `instead of / acting / like it` 1:1):
                // Gelasio Bold solid putih rata kanan, 3 tingkat ukuran `100% -> 74% -> 58%`, masuk blurry->tajam + keluar blurry.
                let scales = [100.0_f64, 74.0, 58.0];
                let rx = (anchor_x + card_w * 0.26).clamp(card_left + card_w * 0.58, card_left + card_w * 0.90);
                let max_line_w = (rx - (card_left + card_w * 0.08)).max(card_w * 0.42);
                let mut y = card_top + card_h * 0.48;
                for (li, w) in blk.iter().take(3).enumerate() {
                    let word = clean_word(&w.text).to_lowercase();
                    let raw_sc = scales[li];
                    let w_est = est_width(&word, kw_serif_fs * (raw_sc / 100.0), "Gelasio").max(1.0);
                    let sc = if w_est > max_line_w {
                        (raw_sc * (max_line_w / w_est)).clamp(48.0, raw_sc)
                    } else {
                        raw_sc
                    };
                    let cur_h = kw_serif_fs * (sc / 100.0) * 0.72;
                    if li > 0 {
                        let prev_h = kw_serif_fs * (scales[li - 1] / 100.0) * 0.72;
                        y += prev_h * 0.48 + cur_h * 0.48 + 5.0 * scale_576;
                    }
                    let line_ms = ((t_end - w.start_s) * 1000.0).max(160.0).round() as u32;
                    let blur_out = if line_ms > 180 {
                        format!("\\t({},{},0.55,\\alpha&HFF&\\blur4.0)", line_ms - 120, line_ms)
                    } else {
                        String::new()
                    };
                    out.push_str(&format!(
                        "Dialogue: 2,{},{},QSerifBoldKw,,0,0,0,,{{\\an6\\pos({rx:.1},{y:.1})\\fscx{sc:.0}\\fscy{sc:.0}\\alpha&HFF&\\blur4.0\\t(0,145,0.36,\\alpha&H00&\\blur0){blur_out}}}{}\n",
                        format_ass_time(w.start_s),
                        format_ass_time(t_end),
                        ass_escape(&word)
                    ));
                }
            }
        }
    }

    out
}

/// Wrapper kompatibel untuk pemanggil tanpa `face_samples` / `camera_cuts`.
pub fn events(
    pages: &[CaptionPage],
    style: &ClipStyle,
    chosen: &[String],
    res_x: u32,
    res_y: u32,
    face_cx: Option<f64>,
    muted: impl Fn(f64) -> bool,
) -> String {
    events_with_face(pages, style, chosen, res_x, res_y, face_cx, &[], &[], muted)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(t: &str, a: f64, b: f64) -> CaptionWord {
        CaptionWord {
            idx: 0,
            text: t.into(),
            start_s: a,
            end_s: b,
            interpolated: false,
        }
    }

    fn reference_17s_pages() -> Vec<CaptionPage> {
        vec![CaptionPage {
            id: 0,
            start_s: 0.37,
            end_s: 15.03,
            text: String::new(),
            words: vec![
                // Block 1: 0.37..1.13
                mk("and", 0.37, 0.45), mk("I", 0.45, 0.52), mk("was", 0.52, 0.63), mk("like", 0.63, 1.13),
                // Block 2: 1.63..3.03
                mk("time", 1.70, 1.90), mk("to", 1.90, 2.00), mk("become", 2.00, 2.10), mk("man", 2.10, 3.00),
                // Block 3: 3.53..5.27
                mk("walk", 3.53, 3.87), mk("forward", 4.47, 5.03),
                // Block 4: 5.33..6.57
                mk("peripheral", 5.33, 5.80), mk("vision", 5.80, 6.57),
                // Block 5: 7.27..7.97
                mk("get", 7.27, 7.50), mk("it!", 7.50, 7.97),
                // Block 6: 8.33..9.07
                mk("own", 8.33, 8.53), mk("yourself", 8.53, 9.07),
                // Block 7: 9.37..10.67
                mk("walk", 9.37, 9.67), mk("forward", 9.67, 9.87), mk("with", 9.87, 10.17), mk("courage", 10.17, 10.67),
                // Block 8: 10.77..14.03
                mk("and", 10.77, 11.07), mk("becoming", 11.07, 11.97), mk("instead", 12.67, 13.10), mk("of", 13.10, 13.37), mk("acting", 13.37, 13.67), mk("like it", 13.67, 14.03),
                // Block 9: 14.03..14.83
                mk("and", 14.03, 14.20), mk("putting", 14.20, 14.37), mk("off", 14.37, 14.83),
            ],
        }]
    }

    #[test]
    fn quote_card_styles_and_events_cover_all_v2_primitives() {
        let style: ClipStyle = serde_json::from_str(include_str!(
            "../../motion/styles/quote_serif_kinetic_card.json"
        ))
        .expect("parse quote_serif_kinetic_card.json v2");
        let st = styles(&style.typography, 1080, 1920);
        assert!(st.contains("Style: QSerifReg,Newsreader 16pt,"));
        assert!(st.contains("Style: QSerifItal,Newsreader 16pt,"));
        assert!(st.contains("Style: QSerifBold,Gelasio,"));
        assert!(st.contains("Style: QDisplayCaps,Playfair Display,"));
        assert!(st.contains("Style: QSansBold,Poppins,"));
        assert!(st.contains("Style: QBracket,Archivo Black,"));

        let ev = events(
            &reference_17s_pages(),
            &style,
            &["man".into(), "forward".into(), "vision".into()],
            1080,
            1920,
            Some(0.45),
            |_| false,
        );
        assert!(ev.contains("|"), "harus ada caret_type kursor '|'");
        assert!(ev.contains("\\c&HD8D8D8&"), "harus ada tail_dim / sweep_dim_rtl gradien");
        assert!(ev.contains("\\blur"), "harus ada slide_up_blur_masked");
        assert!(ev.contains("\\move("), "harus ada piecewise \\move bebas ghosting");
        assert!(ev.contains("\\clip("), "harus ada masked clip");
        assert!(ev.contains("QGoldCore"), "harus ada tracking_out_glow");
        assert!(ev.contains("QPunch"), "harus ada punch_expand");
    }

    #[test]
    fn timeline_blocks_match_reference_within_two_frames() {
        let pages = reference_17s_pages();
        let blocks = group_blocks(&pages, |_| false);
        assert!(blocks.len() >= 9 && blocks.len() <= 10, "got {} blocks", blocks.len());
        let expected_starts = [0.37, 1.70, 3.53, 5.33, 7.27, 8.33, 9.37, 10.77];
        for (i, (blk, exp_s)) in blocks.iter().zip(expected_starts.iter()).enumerate() {
            let diff = (blk[0].start_s - exp_s).abs();
            assert!(
                diff <= 0.067,
                "blok {} start {}s menyimpang >2 frame dari {}s",
                i + 1,
                blk[0].start_s,
                exp_s
            );
        }
        let last_diff = (blocks.last().unwrap()[0].start_s - 14.03).abs();
        assert!(last_diff <= 0.067, "blok akhir menyimpang >2 frame");
    }

    #[test]
    fn function_words_never_picked_over_content_word() {
        let words = [mk("kalau", 0.0, 0.2), mk("batuk", 0.2, 0.5), mk("ya", 0.5, 0.7)];
        let refs: Vec<&CaptionWord> = words.iter().collect();
        let idx = pick_keyword_index(&refs, &["kalau".into(), "ya".into()]);
        assert_eq!(idx, 1, "harus pilih 'batuk', bukan kata fungsi 'kalau'/'ya'");
    }

    #[test]
    fn indonesian_batuk_clip_has_no_short_blocks_and_no_function_keywords() {
        let pages = vec![CaptionPage {
            id: 0,
            start_s: 0.0,
            end_s: 5.0,
            text: String::new(),
            words: vec![
                mk("kalau", 0.1, 0.3),
                mk("ya", 0.4, 0.55),
                mk("itu", 0.6, 0.75),
                mk("batuk", 0.8, 1.3),
                mk("bisa", 1.8, 2.0),
                mk("jadi", 2.0, 2.2),
                mk("resiko", 2.2, 2.8),
                mk("besar", 3.3, 4.1),
            ],
        }];
        let blocks = group_blocks(&pages, |_| false);
        for blk in &blocks {
            let span = blk.last().unwrap().end_s - blk[0].start_s;
            assert!(span >= 0.65, "blok terlalu pendek ({span:.2}s): {blk:?}");
            let kw = clean_word(&blk[pick_keyword_index(blk, &["kalau".into(), "ya".into()])].text);
            assert!(!is_small_word(&kw), "kata fungsi '{kw}' tidak boleh jadi kata kunci");
        }
    }

    #[test]
    fn ffmpeg_renders_17s_v2_and_loads_bundled_fonts() {
        if std::process::Command::new("ffmpeg").arg("-version").output().is_err() {
            return;
        }
        let style: ClipStyle = serde_json::from_str(include_str!(
            "../../motion/styles/quote_serif_kinetic_card.json"
        ))
        .expect("parse v2");
        let pages = reference_17s_pages();
        let st = styles(&style.typography, 576, 1024);
        let ev = events(
            &pages,
            &style,
            &["man".into(), "forward".into(), "vision".into()],
            576,
            1024,
            Some(0.45),
            |_| false,
        );
        let ass_doc = format!(
            "[Script Info]\nScriptType: v4.00+\nPlayResX: 576\nPlayResY: 1024\nWrapStyle: 2\nScaledBorderAndShadow: yes\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n{st}\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n{ev}"
        );
        let tmp = std::env::temp_dir().join("clipforge_qc_v2_verify");
        let _ = std::fs::create_dir_all(&tmp);
        let ass_path = tmp.join("qc_v2.ass");
        let out_mp4 = tmp.join("qc_v2_17s.mp4");
        std::fs::write(&ass_path, ass_doc).expect("write ass");

        let fonts_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
        let esc = |p: &std::path::Path| {
            p.to_string_lossy()
                .replace('\\', "/")
                .replace(':', "\\:")
                .replace('\'', "\\'")
        };
        let vf = format!("ass='{}':fontsdir='{}'", esc(&ass_path), esc(&fonts_dir));
        let out = std::process::Command::new("ffmpeg")
            .args(["-y", "-f", "lavfi", "-i", "color=c=#181818:s=576x1024:r=30:d=16.0", "-vf", &vf, "-c:v", "libx264", "-preset", "ultrafast"])
            .arg(&out_mp4)
            .output()
            .expect("ffmpeg render 17s");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "ffmpeg gagal: {stderr}");
        assert!(
            !stderr.contains("falling back to") && !stderr.contains("ArialMT"),
            "font tidak boleh fallback ke default/Arial: {stderr}"
        );
        assert!(std::fs::metadata(&out_mp4).map(|m| m.len() > 10_000).unwrap_or(false));
    }

    #[test]
    fn v3_splits_three_layers_and_respects_speaker_cuts_and_dynamic_face_cx() {
        let style: ClipStyle = serde_json::from_str(include_str!(
            "../../motion/styles/quote_serif_kinetic_card.json"
        ))
        .expect("parse v3");
        let pages = reference_17s_pages();
        let st = styles(&style.typography, 1080, 1920);
        // Semua style putih editorial harus Shadow=0 agar exclusion blend bersih
        assert!(st.contains("Style: QSerifReg,Newsreader 16pt,") && st.contains(",0.0,5,0,0,0,1"));
        assert!(st.contains("Style: QGoldCore,Playfair Display,"));

        // Uji split di batas cut pembicara (t=4.10s) & dynamic face_cx kiri (0.30) -> kanan (0.72)
        let samples = vec![(0.5, 0.30), (2.0, 0.30), (4.5, 0.72), (8.0, 0.72)];
        let cuts = vec![4.10];
        let ev = events_with_face(
            &pages,
            &style,
            &["man".into(), "forward".into(), "vision".into()],
            1080,
            1920,
            Some(0.45),
            &samples,
            &cuts,
            |_| false,
        );
        let full_ass = format!(
            "[Script Info]\nScriptType: v4.00+\nPlayResX: 1080\nPlayResY: 1920\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n{st}\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n{ev}"
        );
        let (normal, glass, behind) =
            split_quote_card_layers(&full_ass).expect("harus memisahkan 3 layer Quote Serif v5");
        // Layer normal: kicker putih solid (`QSerifReg`), Playfair solid (`QDisplaySolid`), & 3-layer emas (`QGoldCore`)
        assert!(
            normal.contains(",QSerifReg,")
                && normal.contains(",QGoldCore,")
                && normal.contains(",QDisplaySolid,")
                && !normal.contains(",QPunch,")
                && !normal.contains(",QBracket,")
        );
        // Layer glass exclusion: HANYA kata hero kaca (`QBracket`, `QDisplayCaps`, `QSerifKw`) — kicker tidak boleh kusam!
        assert!(
            glass.contains(",QBracket,")
                && glass.contains(",QSerifKw,")
                && !glass.contains(",QSerifReg,")
                && !glass.contains(",QGoldCore,")
                && !glass.contains(",QPunch,")
        );
        // Layer behind-person: HANYA `QPunch`
        assert!(behind.contains(",QPunch,") && !behind.contains(",QGoldCore,") && !behind.contains(",QSerifReg,"));
        // Pastikan QPunch memakai center-out per-character smooth optical bloom (bukan \fscx12 zoom karet
        // dan bukan potongan keras \clip vertikal).
        assert!(behind.contains("\\t(0,") && behind.contains("\\blur7.5") && !behind.contains("\\fscx12"));
        let punch_line = behind
            .lines()
            .find(|l| l.contains(",QPunch,"))
            .expect("ada baris QPunch");
        assert!(
            punch_line.contains("\\alpha&HFF&\\blur7.5\\t(") && !punch_line.contains("\\clip("),
            "QPunch v4 wajib memakai per-char smooth alpha+blur bloom: {punch_line}"
        );
        // Pastikan leading/trailing '-' dibersihkan tapi tanda hubung internal dipertahankan
        assert_eq!(clean_word("-gatekeeping"), "gatekeeping");
        assert_eq!(clean_word("non-stop"), "non-stop");
    }
}
