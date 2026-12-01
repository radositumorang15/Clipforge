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
    CaretFadeDim,       // Blok 1: caret_type (Newsreader) + fade_in_grey_to_white (Playfair) + exit_fade_dim
    PopGoldGlow,        // Blok 2: pop+append (Poppins Bold) + tracking_out_glow 2-layer emas + exit_hard_cut
    CaretBracketTail,   // Blok 3: caret_type (Newsreader) + [BRACKET] tail_dim_static + exit_backspace setelah keyword
    SlideSweepRtl,      // Blok 4: slide_in_left_masked (Newsreader) + "QUOTES" sweep_dim_rtl + exit_hard_cut
    PunchExpand,        // Blok 5: punch_expand (Playfair) + exit_hard_cut
    SlideLeftUpBlur,    // Blok 6: slide_in_left_masked + slide_up_blur_masked (Newsreader) + exit_fade_dim
    PopPhraseTailDim,   // Blok 7: pop+append (Newsreader) + [lowercase] tail_dim_static + exit_fade_dim
    CascadeMix,         // Blok 8: cascade_decay (100/60/45%) / word_swap_caps / vertical_rotated + exit_hard_cut
    CaretBoldBracket,   // Blok 9: caret_type (Gelasio Bold) + [BRACKET] tail_dim_static + exit_hard_cut
}

/// Hitung ukuran ASS `\fs` dari target cap-height relatif terhadap lebar kartu (`card_w`).
/// Catatan JSON: `cap height ~0.68-0.7 em` untuk Newsreader/Gelasio agar proporsional dengan Playfair & Poppins.
fn card_font_sizes(res_x: u32) -> (f64, f64, f64, f64, f64, f64, f64) {
    let card_w = res_x as f64 * CARD_INSET_WIDTH_PCT;
    let kw_cap = card_w * 0.073;
    let sup_cap = card_w * 0.035;
    let punch_cap = card_w * 0.180;

    let playfair_cap = font_metrics("Playfair Display").2;
    let poppins_cap = font_metrics("Poppins").2;
    let archivo_cap = font_metrics("Archivo Black").2;
    let news_cap = 0.68;

    let sup_serif_fs = (sup_cap / news_cap).round();
    let sup_sans_fs = (sup_cap / poppins_cap).round();
    let kw_display_fs = (kw_cap / playfair_cap).round();
    let kw_serif_fs = (kw_cap / news_cap).round();
    let bracket_fs = ((kw_cap * 0.92) / archivo_cap).round();
    let punch_fs = (punch_cap / playfair_cap).round();
    let whisper_fs = ((sup_cap * 1.12) / news_cap).round();
    (sup_serif_fs, sup_sans_fs, kw_display_fs, kw_serif_fs, bracket_fs, punch_fs, whisper_fs)
}

/// Baris `Style:` ASS untuk Quote Serif Kinetic Card v2 (family name exact + Bold/Italic flags).
pub fn styles(_t: &TypographyRules, res_x: u32, _res_y: u32) -> String {
    let (sup_serif_fs, sup_sans_fs, kw_display_fs, kw_serif_fs, bracket_fs, punch_fs, whisper_fs) =
        card_font_sizes(res_x);
    let gold_core = rgb_to_ass_color("#FDE892");
    let gold_halo = rgb_to_ass_color("#F5C518");

    let mut out = String::new();
    // QSerifReg: Newsreader Regular
    out.push_str(&format!(
        "Style: QSerifReg,Newsreader,{sup_serif_fs},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H40000000&,0,0,0,0,100,100,-0.4,0,1,0,2.0,5,0,0,0,1\n"
    ));
    // QSerifKw: Newsreader Regular ukuran keyword
    out.push_str(&format!(
        "Style: QSerifKw,Newsreader,{kw_serif_fs},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H40000000&,0,0,0,0,100,100,-0.4,0,1,0,2.2,5,0,0,0,1\n"
    ));
    // QSerifItal: Newsreader dengan flag Italic=-1
    out.push_str(&format!(
        "Style: QSerifItal,Newsreader,{whisper_fs},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H40000000&,0,-1,0,0,100,100,0,0,1,0,1.8,5,0,0,0,1\n"
    ));
    // QSerifBold: Gelasio dengan flag Bold=-1
    out.push_str(&format!(
        "Style: QSerifBold,Gelasio,{sup_serif_fs},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H40000000&,-1,0,0,0,100,100,-0.4,0,1,0,2.0,5,0,0,0,1\n"
    ));
    // QSerifBoldKw: Gelasio Bold ukuran keyword
    out.push_str(&format!(
        "Style: QSerifBoldKw,Gelasio,{kw_serif_fs},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H40000000&,-1,0,0,0,100,100,-0.4,0,1,0,2.2,5,0,0,0,1\n"
    ));
    // QSansBold: Poppins dengan flag Bold=-1
    out.push_str(&format!(
        "Style: QSansBold,Poppins,{sup_sans_fs},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H40000000&,-1,0,0,0,100,100,0,0,1,0,2.0,5,0,0,0,1\n"
    ));
    // QDisplayCaps: Playfair Display
    out.push_str(&format!(
        "Style: QDisplayCaps,Playfair Display,{kw_display_fs},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H40000000&,0,0,0,0,100,100,2,0,1,0,2.2,5,0,0,0,1\n"
    ));
    // QBracket: Archivo Black
    out.push_str(&format!(
        "Style: QBracket,Archivo Black,{bracket_fs},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H40000000&,0,0,0,0,100,100,1.5,0,1,0,2.2,5,0,0,0,1\n"
    ));
    // QGoldHalo & QGoldCore: Playfair Display Bold=-1 emas bercahaya
    out.push_str(&format!(
        "Style: QGoldHalo,Playfair Display,{kw_display_fs},{gold_halo},{gold_halo},{gold_halo},&H00000000&,-1,0,0,0,100,100,4,0,1,4,0,5,0,0,0,1\n"
    ));
    out.push_str(&format!(
        "Style: QGoldCore,Playfair Display,{kw_display_fs},{gold_core},{gold_core},&H00000000&,&H40000000&,-1,0,0,0,100,100,4,0,1,0,1.5,5,0,0,0,1\n"
    ));
    // QPunch: Playfair Display raksasa selebar kartu
    out.push_str(&format!(
        "Style: QPunch,Playfair Display,{punch_fs},&H00EAEAEA&,&H00EAEAEA&,&H00000000&,&H40000000&,-1,0,0,0,100,100,2,0,1,0,2.0,5,0,0,0,1\n"
    ));
    out
}

fn is_small_word(w: &str) -> bool {
    let n = norm(w);
    n.is_empty() || SMALL_FUNC_WORDS.contains(&n.as_str()) || STOPWORDS.contains(&n.as_str())
}

fn clean_word(w: &str) -> String {
    w.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'' && c != '-' && c != '!')
        .to_string()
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

/// Kelompokkan kata menjadi frasa 1–4 kata (durasi 0.9–1.75 s; tidak ada blok <0.9 s kecuali punch).
pub fn group_blocks<'a>(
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
                cur.len() >= 4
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

    // Gabungkan blok terlalu singkat (<0.70 s) jika masih dalam frasa wajar agar tidak choppy.
    let mut merged: Vec<Vec<&CaptionWord>> = Vec::with_capacity(blocks.len());
    for blk in blocks {
        let dur = blk.last().unwrap().end_s - blk[0].start_s;
        if let Some(prev) = merged.last_mut() {
            let prev_dur = prev.last().unwrap().end_s - prev[0].start_s;
            let gap = blk[0].start_s - prev.last().unwrap().end_s;
            let combined_span = blk.last().unwrap().end_s - prev[0].start_s;
            if ((blk.len() == 1 && dur < 0.70) || (prev.len() == 1 && prev_dur < 0.70))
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
    let steps: [(&str, &str); 3] = [
        ("&HD8D8D8&", "&H22&"),
        ("&HA8A8A8&", "&H48&"),
        ("&H8A8A8A&", "&H64&"),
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
                    format!("\\t({},{},\\alpha&H8C&)", dur_ms - 120, dur_ms)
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

fn ease_out_cubic(t: f64) -> f64 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// Gerak dengan 3 segmen piecewise `\move` kontinu (bebas ghosting `tmix` pada 60/120 fps).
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
    fade_exit: bool,
) {
    let move_end = (t_start + dur_s).min(t_end);
    let actual_dur = (move_end - t_start).max(0.04);
    let (cl, ct, cr, cb) = clip_box;
    let esc = ass_escape(text);

    let knots = [0.0_f64, 0.30, 0.65, 1.0];
    for w in knots.windows(2) {
        let (u0, u1) = (w[0], w[1]);
        let ts = t_start + actual_dur * u0;
        let te = if u1 >= 1.0 { move_end } else { t_start + actual_dur * u1 };
        if te <= ts + 0.005 {
            continue;
        }
        let (k0, k1) = (ease_out_cubic(u0), ease_out_cubic(u1));
        let (x0, y0) = (from.0 + (to.0 - from.0) * k0, from.1 + (to.1 - from.1) * k0);
        let (x1, y1) = (from.0 + (to.0 - from.0) * k1, from.1 + (to.1 - from.1) * k1);
        let dur_ms = ((te - ts) * 1000.0).round() as u32;
        let blur_tag = if max_blur > 0.05 {
            let b0 = (1.0 - k0) * max_blur;
            let b1 = (1.0 - k1) * max_blur;
            format!("\\blur{b0:.1}\\t(0,{dur_ms},\\blur{b1:.1})")
        } else {
            String::new()
        };
        out.push_str(&format!(
            "Dialogue: 2,{},{},{style},,0,0,0,,{{\\an5\\move({x0:.2},{y0:.2},{x1:.2},{y1:.2},0,{dur_ms}){blur_tag}\\clip({cl},{ct},{cr},{cb})}}{esc}\n",
            format_ass_time(ts),
            format_ass_time(te),
        ));
    }

    if t_end > move_end + 0.01 {
        let hold_ms = ((t_end - move_end) * 1000.0).round() as u32;
        let exit_tag = if fade_exit && hold_ms > 150 {
            format!("\\t({},{},\\alpha&H8C&)", hold_ms - 120, hold_ms)
        } else {
            String::new()
        };
        out.push_str(&format!(
            "Dialogue: 2,{},{},{style},,0,0,0,,{{\\an5\\pos({:.2},{:.2})\\clip({cl},{ct},{cr},{cb}){exit_tag}}}{esc}\n",
            format_ass_time(move_end),
            format_ass_time(t_end),
            to.0,
            to.1,
        ));
    }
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
    fade_exit: bool,
) {
    let w = est_width(text, fs, font).max(24.0);
    let y_from = y + fs * 0.72;
    let c_left = (x - w * 0.58).round() as i32;
    let c_right = (x + w * 0.58).round() as i32;
    let c_top = (y - fs * 0.80).round() as i32;
    let c_bot = (y + fs * 0.65).round() as i32;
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
    fade_exit: bool,
) {
    let tail_n = if pure_word_len >= 4 {
        ((pure_word_len as f64) * 0.35).round().max(1.0) as usize
    } else {
        0
    };
    let formatted = format_tail_gradient(text, tail_n);
    let exit_tag = if fade_exit {
        let total_ms = ((t_end - t_start) * 1000.0).round() as u32;
        if total_ms > 150 {
            format!("\\t({},{},\\alpha&H8C&)", total_ms - 120, total_ms)
        } else {
            String::new()
        }
    } else {
        String::new()
    };
    out.push_str(&format!(
        "Dialogue: 2,{},{},{style},,0,0,0,,{{\\an5\\pos({x:.1},{y:.1}){exit_tag}}}{formatted}\n",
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
) {
    let n = text.chars().count().max(1);
    let dur = (t_end - t_start).max(0.25);
    let step_s = 0.10_f64.min((dur * 0.55) / n as f64).max(0.05);
    let sweep_steps = n.min(4);
    let sweep_total = sweep_steps as f64 * step_s;
    let hold_end = (t_end - sweep_total).max(t_start + 0.15).min(t_end);

    out.push_str(&format!(
        "Dialogue: 2,{},{},{style},,0,0,0,,{{\\an5\\pos({x:.1},{y:.1})}}{}\n",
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
            "Dialogue: 2,{},{},{style},,0,0,0,,{{\\an5\\pos({x:.1},{y:.1})}}{formatted}\n",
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
            format!("\\t({},{},\\alpha&H8C&)", dur_ms - 120, dur_ms)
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

/// Hasilkan event ASS untuk semua blok `Quote Serif Kinetic Card` v2.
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

    // Variasi X menghindari wajah (jika face_cx di kiri/tengah/kanan).
    let open_x_fracs: [f64; 3] = match face_cx {
        Some(fc) if fc < 0.45 => [0.56, 0.62, 0.48],
        Some(fc) if fc > 0.55 => [0.42, 0.36, 0.50],
        _ => [0.50, 0.43, 0.57],
    };

    let cycle = [
        BlockPattern::CaretFadeDim,
        BlockPattern::PopGoldGlow,
        BlockPattern::CaretBracketTail,
        BlockPattern::SlideSweepRtl,
        BlockPattern::PunchExpand,
        BlockPattern::SlideLeftUpBlur,
        BlockPattern::PopPhraseTailDim,
        BlockPattern::CascadeMix,
        BlockPattern::CaretBoldBracket,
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
            .unwrap_or(last_end + 0.65);

        let all_small = blk.iter().all(|w| is_small_word(&w.text));
        let mut pat = cycle[b_idx % cycle.len()];

        // Budget: punch_expand maks 1 per 15s (tidak dibatalkan bila blk.len() > 2), tracking_out_glow maks 1 per 10s
        if all_small {
            pat = BlockPattern::SlideLeftUpBlur;
        } else {
            if pat == BlockPattern::PunchExpand && (t_start - last_punch_s < 15.0) {
                pat = BlockPattern::SlideLeftUpBlur;
            }
            if pat == BlockPattern::PopGoldGlow && (t_start - last_gold_s < 10.0) {
                pat = BlockPattern::CaretFadeDim;
            }
        }

        let min_dur = if pat == BlockPattern::PunchExpand { 0.60 } else { 0.90 };
        let t_end = (last_end + 0.30)
            .max(t_start + min_dur)
            .min(next_start - 0.02)
            .max(t_start + 0.10);

        let anchor_x = match pat {
            BlockPattern::PunchExpand | BlockPattern::PopGoldGlow => card_left + card_w * 0.50,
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
                let kw_w = est_width(&kw, kw_display_fs, "Playfair Display");
                let half = (kw_w / 2.0).min(card_w * 0.44);
                let kw_x = (anchor_x + card_w * 0.04)
                    .clamp(card_left + card_w * 0.06 + half, card_left + card_w * 0.94 - half);
                let kw_y = base_y + kw_cap * 0.48;
                if !sup_text.is_empty() {
                    let sup_x = (kw_x - half * 0.85).clamp(card_left + card_w * 0.08, card_left + card_w * 0.60);
                    let sup_y = kw_y - kw_cap * 1.15 - sup_cap * 0.25;
                    emit_caret_type(&mut out, &sup_text, "QSerifReg", t_start, t_end, sup_x, sup_y, false, true);
                }
                let kw_start = blk[kw_i].start_s.min(t_end - 0.05);
                let total_ms = ((t_end - kw_start) * 1000.0).max(200.0).round() as u32;
                let fade_out = if total_ms > 150 {
                    format!("\\t({},{},\\alpha&H8C&)", total_ms - 120, total_ms)
                } else {
                    String::new()
                };
                out.push_str(&format!(
                    "Dialogue: 2,{},{},QDisplayCaps,,0,0,0,,{{\\an5\\pos({kw_x:.1},{kw_y:.1})\\alpha&HA0&\\t(0,130,\\alpha&H00&){fade_out}}}{}\n",
                    format_ass_time(kw_start),
                    format_ass_time(t_end),
                    ass_escape(&kw)
                ));
            }
            BlockPattern::PopGoldGlow => {
                last_gold_s = t_start;
                let kw = raw_kw.to_uppercase();
                let kw_y = base_y + kw_cap * 0.45;
                let sup_y = kw_y - kw_cap * 1.15;
                if !sup_words.is_empty() {
                    let sup_w = est_width(&sup_text, sup_sans_fs, "Poppins");
                    let sup_x = (anchor_x - sup_w / 2.0).clamp(card_left + card_w * 0.08, card_left + card_w * 0.85);
                    emit_pop_phrase_append(&mut out, sup_words, "QSansBold", t_end, sup_x, sup_y, true, false);
                }
                let base_w = est_width(&kw, kw_display_fs, "Playfair Display").max(1.0);
                let gaps = kw.chars().count().saturating_sub(1).max(1) as f64;
                let max_extra = ((card_w * 0.85 - base_w).max(0.0) / gaps).min(14.0);
                let target_extra = ((base_w * 0.26) / gaps).clamp(2.0, max_extra.max(2.0));
                let fsp0 = (target_extra * 0.2).round() as i32;
                let fsp1 = target_extra.round() as i32;
                let kw_start_s = blk[kw_i].start_s.min(t_end - 0.12);
                let kw_start = format_ass_time(kw_start_s);
                let end_str = format_ass_time(t_end);

                // 2 layer glow emas berskala resolusi (14px & 30px @ 576w) + core bold emas
                let blur_inner = (14.0 * scale_576).round();
                let blur_outer = (30.0 * scale_576).round();
                let glow_ms = ((t_end - kw_start_s) * 1000.0).clamp(250.0, 800.0).round() as u32;

                out.push_str(&format!(
                    "Dialogue: 0,{kw_start},{end_str},QGoldHalo,,0,0,0,,{{\\an5\\pos({anchor_x:.1},{kw_y:.1})\\bord{:.1}\\blur{blur_outer:.0}\\alpha&HA6&\\fsp{fsp0}\\t(0,{glow_ms},0.45,\\fsp{fsp1}\\alpha&H80&)}}{}\n",
                    6.0 * scale_576,
                    ass_escape(&kw)
                ));
                out.push_str(&format!(
                    "Dialogue: 1,{kw_start},{end_str},QGoldHalo,,0,0,0,,{{\\an5\\pos({anchor_x:.1},{kw_y:.1})\\bord{:.1}\\blur{blur_inner:.0}\\alpha&H6B&\\fsp{fsp0}\\t(0,{glow_ms},0.45,\\fsp{fsp1}\\alpha&H33&)}}{}\n",
                    3.5 * scale_576,
                    ass_escape(&kw)
                ));
                out.push_str(&format!(
                    "Dialogue: 2,{kw_start},{end_str},QGoldCore,,0,0,0,,{{\\an5\\pos({anchor_x:.1},{kw_y:.1})\\fsp{fsp0}\\t(0,{glow_ms},0.45,\\fsp{fsp1})}}{}\n",
                    ass_escape(&kw)
                ));
            }
            BlockPattern::CaretBracketTail | BlockPattern::CaretBoldBracket => {
                let kw = format!("[{}]", raw_kw.to_uppercase());
                let kw_w = est_width(&kw, bracket_fs, "Archivo Black");
                let half = (kw_w / 2.0).min(card_w * 0.44);
                let kw_x = anchor_x.clamp(card_left + card_w * 0.06 + half, card_left + card_w * 0.94 - half);
                let kw_y = base_y + kw_cap * 0.48;
                let kicker_style = if pat == BlockPattern::CaretBoldBracket { "QSerifBold" } else { "QSerifReg" };
                let kw_start_s = blk[kw_i].start_s.min(t_end - 0.12);
                let do_bs = pat == BlockPattern::CaretBracketTail && (t_end - kw_start_s) > 0.36;
                let kw_end_s = if do_bs { (t_end - 0.16).max(kw_start_s + 0.12) } else { t_end };
                if !sup_text.is_empty() {
                    let sup_x = (kw_x - half * 0.85).clamp(card_left + card_w * 0.08, card_left + card_w * 0.60);
                    let sup_y = kw_y - kw_cap * 1.15 - sup_cap * 0.25;
                    emit_caret_type(&mut out, &sup_text, kicker_style, t_start, t_end, sup_x, sup_y, do_bs, false);
                }
                emit_tail_dim_static(&mut out, &kw, raw_kw.chars().count(), "QBracket", kw_start_s, kw_end_s, kw_x, kw_y, false);
            }
            BlockPattern::SlideSweepRtl => {
                let kw = format!("\"{}\"", raw_kw.to_uppercase());
                let kw_w = est_width(&kw, kw_display_fs, "Playfair Display");
                let half = (kw_w / 2.0).min(card_w * 0.44);
                let kw_x = anchor_x.clamp(card_left + card_w * 0.06 + half, card_left + card_w * 0.94 - half);
                let kw_y = base_y + kw_cap * 0.48;
                if !sup_text.is_empty() {
                    let sup_x = (kw_x - half * 0.55).clamp(card_left + card_w * 0.14, card_left + card_w * 0.72);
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
                        270,
                        false,
                    );
                }
                emit_sweep_dim_rtl(&mut out, &kw, "QDisplayCaps", blk[kw_i].start_s.min(t_end - 0.12), t_end, kw_x, kw_y);
            }
            BlockPattern::PunchExpand => {
                last_punch_s = t_start;
                // Jika > 2 kata, ambil hanya 1-2 kata puncak agar tetap selebar kartu & terbaca
                let phrase = if blk.len() <= 2 {
                    blk.iter().map(|w| clean_word(&w.text).to_uppercase()).collect::<Vec<_>>().join(" ")
                } else if kw_i > 0
                    && (clean_word(&blk[kw_i - 1].text).chars().count() + raw_kw.chars().count()) <= 10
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
                let target_scale = ((card_w * 0.95) / est_w * 100.0).clamp(50.0, 102.0);
                let c_l = card_left.round() as i32;
                let c_r = (card_left + card_w).round() as i32;
                let c_t = card_top.round() as i32;
                let c_b = (card_top + card_h).round() as i32;
                out.push_str(&format!(
                    "Dialogue: 2,{},{},QPunch,,0,0,0,,{{\\an5\\pos({anchor_x:.1},{base_y:.1})\\fscx12\\fscy12\\t(0,270,0.4,\\fscx{target_scale:.0}\\fscy{target_scale:.0})\\clip({c_l},{c_t},{c_r},{c_b})}}{}\n",
                    format_ass_time(t_start),
                    format_ass_time(t_end),
                    ass_escape(&phrase)
                ));
            }
            BlockPattern::SlideLeftUpBlur => {
                let kw = raw_kw.to_lowercase();
                let kw_w = est_width(&kw, kw_serif_fs, "Newsreader");
                let half = (kw_w / 2.0).min(card_w * 0.44);
                let kw_x = anchor_x.clamp(card_left + card_w * 0.06 + half, card_left + card_w * 0.94 - half);
                let kw_y = base_y + kw_cap * 0.45;
                if !sup_text.is_empty() {
                    let sup_x = (kw_x - half * 0.70).clamp(card_left + card_w * 0.14, card_left + card_w * 0.72);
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
                    true,
                );
            }
            BlockPattern::PopPhraseTailDim => {
                let kw = format!("[{}]", raw_kw.to_lowercase());
                let kw_w = est_width(&kw, kw_serif_fs, "Newsreader");
                let half = (kw_w / 2.0).min(card_w * 0.44);
                let kw_x = anchor_x.clamp(card_left + card_w * 0.06 + half, card_left + card_w * 0.94 - half);
                let kw_y = base_y + kw_cap * 0.48;
                if !sup_words.is_empty() {
                    let sup_x = (kw_x - half * 0.85).clamp(card_left + card_w * 0.08, card_left + card_w * 0.60);
                    let sup_y = kw_y - kw_cap * 1.15 - sup_cap * 0.25;
                    emit_pop_phrase_append(&mut out, sup_words, "QSerifReg", t_end, sup_x, sup_y, true, true);
                }
                emit_tail_dim_static(&mut out, &kw, raw_kw.chars().count(), "QSerifKw", blk[kw_i].start_s.min(t_end - 0.12), t_end, kw_x, kw_y, true);
            }
            BlockPattern::CascadeMix => {
                if blk.len() >= 3 && b_idx % 18 != 7 {
                    // `cascade_decay`: QSerifBold skala 100/60/45% (relatif 125/75/56%) dengan Y kumulatif anti-tabrak
                    let scales = [125.0_f64, 75.0, 56.0];
                    let rx = (anchor_x + card_w * 0.22).min(card_left + card_w * 0.90);
                    let mut y = base_y - sup_serif_fs * 0.85;
                    for (li, w) in blk.iter().take(3).enumerate() {
                        let sc = scales[li];
                        let cur_h = sup_serif_fs * (sc / 100.0) * 0.78;
                        if li > 0 {
                            let prev_h = sup_serif_fs * (scales[li - 1] / 100.0) * 0.78;
                            y += prev_h * 0.55 + cur_h * 0.55 + 6.0 * scale_576;
                        }
                        out.push_str(&format!(
                            "Dialogue: 2,{},{},QSerifBold,,0,0,0,,{{\\an6\\pos({rx:.1},{y:.1})\\fscx{sc:.0}\\fscy{sc:.0}}}{}\n",
                            format_ass_time(w.start_s),
                            format_ass_time(t_end),
                            ass_escape(&clean_word(&w.text).to_lowercase())
                        ));
                    }
                } else if blk.len() >= 2 {
                    // `word_swap_caps`: kata kapital bergantian satu per satu di tengah (+ vertical_rotated di kata awal)
                    let rot_x = (anchor_x - card_w * 0.18).max(card_left + card_w * 0.16);
                    out.push_str(&format!(
                        "Dialogue: 2,{},{},QSerifItal,,0,0,0,,{{\\an5\\pos({rot_x:.1},{base_y:.1})\\frz75}}{}\n",
                        format_ass_time(blk[0].start_s),
                        format_ass_time(blk[1].start_s.min(t_end)),
                        ass_escape(&clean_word(&blk[0].text).to_lowercase())
                    ));
                    for wi in 1..blk.len() {
                        let ws = blk[wi].start_s;
                        let we = if wi + 1 < blk.len() {
                            blk[wi + 1].start_s.min(t_end).max(ws + 0.06)
                        } else {
                            t_end
                        };
                        out.push_str(&format!(
                            "Dialogue: 2,{},{},QDisplayCaps,,0,0,0,,{{\\an5\\pos({anchor_x:.1},{base_y:.1})\\fsp10}}{}\n",
                            format_ass_time(ws),
                            format_ass_time(we),
                            ass_escape(&clean_word(&blk[wi].text).to_uppercase())
                        ));
                    }
                } else {
                    out.push_str(&format!(
                        "Dialogue: 2,{},{},QSerifItal,,0,0,0,,{{\\an5\\pos({anchor_x:.1},{base_y:.1})\\alpha&HA0&\\t(0,130,\\alpha&H00&)}}{}\n",
                        format_ass_time(t_start),
                        format_ass_time(t_end),
                        ass_escape(&clean_word(&blk[0].text).to_lowercase())
                    ));
                }
                let _ = whisper_fs;
            }
        }
    }

    out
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
        assert!(st.contains("Style: QSerifReg,Newsreader,"));
        assert!(st.contains("Style: QSerifItal,Newsreader,"));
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
            !stderr.contains("falling back to"),
            "font tidak boleh fallback ke default: {stderr}"
        );
        assert!(std::fs::metadata(&out_mp4).map(|m| m.len() > 10_000).unwrap_or(false));
    }
}
