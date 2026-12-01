//! Tipografi "editorial_red" untuk template Jude Editorial Red:
//! - Teks bertumpuk rapat mencampur sans extra-bold putih (`JWhiteSans`, Montserrat ExtraBold),
//!   serif bold italic merah (`JRedItalic`, Playfair Display), dan serif bold italic putih besar (`JHeroItalic`).
//! - Reveal per kata dengan soft fade-in (`\alpha&HFF&\t(dt,dt+160,\alpha&H00&)`), tanpa scale-pop.
//! - Penempatan anti-wajah berbasis `face_cx`: dada/bawah (`\an5`), kiri (`\an4`), atau kanan (`\an6`).
//! - Kartu jeda krem (`#D5D4C8`) + lingkaran merah (`#9E1D22`) beranimasi 4 fase (fade-in krem -> kata merah ->
//!   lingkaran muncul & membesar kontinu -> memenuhi seluruh kanvas 9:16 + frasa serif italic putih).

use clipforge_motion::style::{ClipStyle, TypographyRules};

use crate::caption::{format_ass_time, rgb_to_ass_color, CaptionPage, CaptionWord};
use crate::caption_lockup::{norm, STOPWORDS};
use crate::motion_scene::font_scale;

fn scaled(res_x: u32, res_y: u32) -> (f64, f64, f64) {
    let k = res_x.min(res_y) as f64 / 576.0;
    let sans = (48.0 * k).round();
    let red_it = (62.0 * k).round();
    let hero_it = (96.0 * k).round();
    (sans, red_it, hero_it)
}

pub fn styles(_t: &TypographyRules, res_x: u32, res_y: u32) -> String {
    let (sans, red_it, hero_it) = scaled(res_x, res_y);
    let sans_s = (sans * font_scale("Montserrat ExtraBold")).round();
    let red_s = (red_it * font_scale("Playfair Display")).round();
    let hero_s = (hero_it * font_scale("Playfair Display")).round();
    let card_s = (red_it * 1.15 * font_scale("Playfair Display")).round();
    let red = rgb_to_ass_color("#EE2424");
    let cream = rgb_to_ass_color("#D5D4C8");
    let crimson = rgb_to_ass_color("#9E1D22");

    let mut out = String::new();
    // Montserrat ExtraBold: Bold=0 karena bobot sudah di nama family
    out.push_str(&format!(
        "Style: JWhiteSans,Montserrat ExtraBold,{sans_s},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H68000000&,0,0,0,0,100,100,-1.2,0,1,0,2.2,5,0,0,0,1\n"
    ));
    // Playfair Display Bold Italic untuk kata kunci merah & hero putih
    out.push_str(&format!(
        "Style: JRedItalic,Playfair Display,{red_s},{red},{red},&H00000000&,&H68000000&,-1,-1,0,0,100,100,-0.5,0,1,0,2.2,5,0,0,0,1\n"
    ));
    out.push_str(&format!(
        "Style: JHeroItalic,Playfair Display,{hero_s},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H68000000&,-1,-1,0,0,100,100,-0.5,0,1,0,2.4,5,0,0,0,1\n"
    ));
    out.push_str(&format!(
        "Style: JCardWord,Playfair Display,{card_s},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H00000000&,-1,-1,0,0,100,100,0,0,1,0,0,5,0,0,0,1\n"
    ));
    out.push_str(&format!(
        "Style: JBgCream,Arial,20,{cream},{cream},{cream},{cream},0,0,0,0,100,100,0,0,1,0,0,7,0,0,0,1\n"
    ));
    out.push_str(&format!(
        "Style: JBgCircle,Arial,20,{crimson},{crimson},{crimson},{crimson},0,0,0,0,100,100,0,0,1,0,0,5,0,0,0,1\n"
    ));
    out
}

fn clean(w: &str) -> String {
    w.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'' && c != '-')
        .to_string()
}

fn ass_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('{', "\\{").replace('}', "\\}")
}

fn is_func_word(w: &str) -> bool {
    let n = norm(w);
    n.len() < 4 || STOPWORDS.contains(&n.as_str())
}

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
                cur.len() >= 6 || gap >= 0.38 || span > 2.2 || (sent_end && cur.len() >= 2)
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

fn circle_ass_path(cx: f64, cy: f64, r: f64) -> String {
    // Bezier approximation of a circle (k ≈ 0.5522847)
    let k = 0.5522847 * r;
    let (top, right, bottom, left) = (cy - r, cx + r, cy + r, cx - r);
    let (kx_p, kx_n) = (cx + k, cx - k);
    let (ky_p, ky_n) = (cy + k, cy - k);
    format!(
        "m {cx:.1} {top:.1} \
         b {kx_p:.1} {top:.1} {right:.1} {ky_n:.1} {right:.1} {cy:.1} \
         b {right:.1} {ky_p:.1} {kx_p:.1} {bottom:.1} {cx:.1} {bottom:.1} \
         b {kx_n:.1} {bottom:.1} {left:.1} {ky_p:.1} {left:.1} {cy:.1} \
         b {left:.1} {ky_n:.1} {kx_n:.1} {top:.1} {cx:.1} {top:.1}"
    )
}

/// Format satu baris berisi 1–2 kata dengan reveal soft fade-in per kata (`\alpha&HFF&\t(dt,dt+160,\alpha&H00&)`).
fn format_soft_word_line(words: &[&CaptionWord], line_start_s: f64) -> String {
    let mut out = String::new();
    for (i, w) in words.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        let dt_ms = ((w.start_s - line_start_s).max(0.0) * 1000.0).round() as u32;
        let end_ms = dt_ms + 160;
        let txt = clean(&w.text).to_lowercase();
        if dt_ms == 0 {
            out.push_str(&format!(
                "{{\\alpha&HFF&\\t(0,160,\\alpha&H00&)}}{}",
                ass_escape(&txt)
            ));
        } else {
            out.push_str(&format!(
                "{{\\alpha&HFF&\\t({dt_ms},{end_ms},\\alpha&H00&)}}{}",
                ass_escape(&txt)
            ));
        }
    }
    out
}

/// Render 4-fase kartu jeda krem + lingkaran merah membesar memenuhi layar 9:16.
fn emit_four_phase_circle_card(
    out: &mut String,
    blk: &[&CaptionWord],
    t_start: f64,
    t_end: f64,
    w: f64,
    h: f64,
) {
    let s_str = format_ass_time(t_start);
    let end_str = format_ass_time(t_end);
    let unit_circ = circle_ass_path(100.0, 100.0, 100.0);
    let diag = (w * w + h * h).sqrt();
    let s_small = (w * 0.22).round();
    let s_full = (diag * 0.56).round();

    let n = blk.len();
    let mid_i = (n / 3).max(1).min(n - 1);
    let exp_i = ((n * 2) / 3).max(mid_i + 1).min(n - 1);
    let t_circ = blk[mid_i].start_s.max(t_start + 0.25).min(t_end - 0.35);
    let t_expand = blk[exp_i].start_s.max(t_circ + 0.22).min(t_end - 0.25);
    let d_to_mid = ((t_expand - t_circ).max(0.20) * 1000.0).round() as u32;
    let d_to_full = d_to_mid + 260;

    // Fase 1: Layar krem fade-in + kata pembuka merah italic
    out.push_str(&format!(
        "Dialogue: 0,{s_str},{end_str},JBgCream,,0,0,0,,{{\\an7\\pos(0,0)\\fad(180,0)\\p1}}m 0 0 l {w:.0} 0 l {w:.0} {h:.0} l 0 {h:.0}{{\\p0}}\n"
    ));
    let phase1_words = &blk[..mid_i];
    let phase1_txt = format_soft_word_line(phase1_words, t_start);
    out.push_str(&format!(
        "Dialogue: 2,{s_str},{},JRedItalic,,0,0,0,,{{\\an5\\pos({:.1},{:.1})}}{phase1_txt}\n",
        format_ass_time(t_circ + 0.05),
        w / 2.0,
        h * 0.48,
    ));

    // Fase 2-4: Lingkaran merah muncul di tengah -> membesar -> menutupi layar 9:16 penuh
    out.push_str(&format!(
        "Dialogue: 1,{},{end_str},JBgCircle,,0,0,0,,{{\\an5\\pos({:.1},{:.1})\\fscx10\\fscy10\\t(0,180,0.4,\\fscx{s_small:.0}\\fscy{s_small:.0})\\t({d_to_mid},{d_to_full},0.45,\\fscx{s_full:.0}\\fscy{s_full:.0})\\p1}}{unit_circ}{{\\p0}}\n",
        format_ass_time(t_circ),
        w / 2.0,
        h / 2.0,
    ));

    let phase2_words = &blk[mid_i..exp_i];
    if !phase2_words.is_empty() {
        let p2_txt = format_soft_word_line(phase2_words, t_circ);
        out.push_str(&format!(
            "Dialogue: 2,{},{},JCardWord,,0,0,0,,{{\\an5\\pos({:.1},{:.1})}}{p2_txt}\n",
            format_ass_time(t_circ),
            format_ass_time(t_expand + 0.05),
            w / 2.0,
            h / 2.0,
        ));
    }

    let phase3_words = &blk[exp_i..];
    if !phase3_words.is_empty() {
        let p3_txt = format_soft_word_line(phase3_words, t_expand);
        out.push_str(&format!(
            "Dialogue: 2,{},{end_str},JHeroItalic,,0,0,0,,{{\\an5\\pos({:.1},{:.1})}}{p3_txt}\n",
            format_ass_time(t_expand),
            w / 2.0,
            h * 0.52,
        ));
    }
}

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

    let (sans_sz, red_sz, hero_sz) = scaled(res_x, res_y);
    let (w, h) = (res_x as f64, res_y as f64);

    // Jadwalkan kartu jeda 4-fase maks 1 kali tiap ~20-25 detik (hanya pada blok >= 4 kata)
    let mut card_indices = Vec::new();
    let mut last_card_s = -15.0_f64;
    for (i, blk) in blocks.iter().enumerate() {
        if i > 0 && blk.len() >= 4 && blk[0].start_s - last_card_s >= 20.0 && card_indices.len() < 3 {
            card_indices.push(i);
            last_card_s = blk[0].start_s;
        }
    }
    if card_indices.is_empty() && blocks.len() >= 3 {
        if let Some((i, _)) = blocks.iter().enumerate().skip(1).find(|(_, b)| b.len() >= 4) {
            card_indices.push(i);
        }
    }

    // Zona aman berdasarkan face_cx: (x_frac, y_frac, align_tag)
    let safe_zones: Vec<(f64, f64, u8)> = match face_cx {
        Some(fc) if fc > 0.52 => vec![(0.50, 0.65, 5), (0.08, 0.32, 4)],
        Some(fc) if fc < 0.48 => vec![(0.50, 0.65, 5), (0.92, 0.32, 6)],
        _ => vec![(0.50, 0.65, 5)],
    };

    let mut out = String::new();
    let mut zone_i = 0usize;
    for (b_idx, blk) in blocks.iter().enumerate() {
        let t_start = blk[0].start_s;
        let last_end = blk.last().unwrap().end_s;
        let next_start = blocks
            .get(b_idx + 1)
            .map(|nb| nb[0].start_s)
            .unwrap_or(last_end + 0.40);
        let t_end = (last_end + 0.18).min(next_start - 0.02).max(t_start + 0.30);
        let end_str = format_ass_time(t_end);

        if card_indices.contains(&b_idx) {
            emit_four_phase_circle_card(&mut out, blk, t_start, t_end, w, h);
            continue;
        }

        let (zx, zy, an) = safe_zones[zone_i % safe_zones.len()];
        zone_i += 1;
        let anchor_x = w * zx;
        let anchor_y = h * zy;

        // Pilih kata hero hanya jika >= 4 huruf dan bukan stopword
        let last_w = *blk.last().unwrap();
        let has_hero = blk.len() >= 4 && !is_func_word(&last_w.text);
        let hero_word = has_hero.then_some(last_w);
        let body_words = if has_hero { &blk[..blk.len() - 1] } else { &blk[..] };

        // Kelompokkan body_words menjadi baris maks 2 kata
        let mut lines: Vec<Vec<&CaptionWord>> = Vec::new();
        for bw in body_words {
            if lines.last().is_some_and(|l| l.len() < 2) {
                lines.last_mut().unwrap().push(bw);
            } else {
                lines.push(vec![bw]);
            }
        }

        // Pilih baris serif merah (prioritas kata chosen/non-stopword)
        let red_line_idx = lines
            .iter()
            .enumerate()
            .rev()
            .find(|(_, l)| {
                l.iter().any(|cw| {
                    let n = norm(&cw.text);
                    chosen.contains(&n) || !is_func_word(&cw.text)
                })
            })
            .map(|(i, _)| i)
            .unwrap_or(lines.len().saturating_sub(1));

        // Hitung tinggi aktual tiap baris agar rapat editorial & tidak bertabrakan
        let mut line_heights: Vec<f64> = lines
            .iter()
            .enumerate()
            .map(|(li, _)| if li == red_line_idx { red_sz * 0.80 } else { sans_sz * 0.78 })
            .collect();
        if hero_word.is_some() {
            line_heights.push(hero_sz * 0.78);
        }
        let total_h: f64 = line_heights.iter().sum();
        let mut cur_y = anchor_y - total_h / 2.0;

        for (li, line_words) in lines.iter().enumerate() {
            let lh = line_heights[li];
            let y = cur_y + lh * 0.5;
            cur_y += lh;

            let is_red = li == red_line_idx;
            let style_name = if is_red { "JRedItalic" } else { "JWhiteSans" };
            let x_shift = if an == 5 && li % 2 == 1 {
                w * 0.025
            } else if an == 6 && li % 2 == 1 {
                -w * 0.03
            } else {
                0.0
            };
            let line_start = line_words[0].start_s;
            let s_str = format_ass_time(line_start);
            let formatted = format_soft_word_line(line_words, line_start);
            out.push_str(&format!(
                "Dialogue: 2,{s_str},{end_str},{style_name},,0,0,0,,{{\\an{an}\\pos({:.1},{y:.1})}}{formatted}\n",
                anchor_x + x_shift,
            ));
        }

        if let Some(hw) = hero_word {
            let lh = *line_heights.last().unwrap();
            let y = cur_y + lh * 0.52;
            let s_str = format_ass_time(hw.start_s);
            let txt = clean(&hw.text).to_lowercase();
            out.push_str(&format!(
                "Dialogue: 2,{s_str},{end_str},JHeroItalic,,0,0,0,,{{\\an{an}\\pos({anchor_x:.1},{y:.1})\\alpha&HFF&\\t(0,180,\\alpha&H00&)}}{}\n",
                ass_escape(&txt)
            ));
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editorial_red_renders_mixed_serif_red_and_4phase_circle_card() {
        let style: ClipStyle = serde_json::from_str(include_str!(
            "../../motion/styles/jude_editorial_red.json"
        ))
        .expect("parse jude_editorial_red.json");
        let st = styles(&style.typography, 1080, 1920);
        assert!(st.contains("Style: JWhiteSans,Montserrat ExtraBold"));
        assert!(st.contains("Style: JRedItalic,Playfair Display"));
        assert!(st.contains("Style: JBgCircle,Arial"));

        let mk = |t: &str, a: f64, b: f64| CaptionWord {
            idx: 0,
            text: t.into(),
            start_s: a,
            end_s: b,
            interpolated: false,
        };
        let pages = vec![CaptionPage {
            id: 0,
            start_s: 0.2,
            end_s: 7.0,
            text: String::new(),
            words: vec![
                mk("the", 0.2, 0.35),
                mk("single", 0.35, 0.6),
                mk("greatest", 0.6, 0.9),
                mk("skill", 0.9, 1.2),
                mk("develop", 1.2, 1.7),
                mk("the", 2.4, 2.55),
                mk("ability", 2.55, 2.85),
                mk("to", 2.85, 3.0),
                mk("stay", 3.0, 3.3),
                mk("good", 3.3, 3.6),
                mk("mood", 3.6, 4.0),
                mk("in", 4.6, 4.8),
                mk("the", 4.8, 5.0),
                mk("absence", 5.0, 5.6),
                mk("dari", 5.6, 6.0),
            ],
        }];
        let ev = events(&pages, &style, &["greatest".into()], 1080, 1920, Some(0.60), |_| false);
        assert!(ev.contains("JWhiteSans"));
        assert!(ev.contains("JRedItalic"));
        assert!(ev.contains("JHeroItalic"));
        assert!(ev.contains("JBgCream") && ev.contains("JBgCircle") && ev.contains("\\fscx"));
        assert!(!ev.contains("JHeroItalic,,0,0,0,,{\\an4\\pos(86.4,"), "stopword 'dari' tidak boleh jadi hero");
        assert!(ev.contains("\\an4"), "face_cx > 0.52 harus pilih zona kiri \\an4");
    }
}
