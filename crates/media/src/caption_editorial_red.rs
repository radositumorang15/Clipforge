//! Tipografi "editorial_red" untuk template Jude Editorial Red:
//! - Teks bertumpuk rapat mencampur sans bold putih (`JWhiteSans`), serif italic merah
//!   (`JRedItalic`), dan serif italic putih besar (`JHeroItalic`).
//! - Posisi bergantian di zona bebas wajah (kiri-atas, kanan-atas, dan dada).
//! - Kartu jeda krem (`#D5D4C8`) + lingkaran merah (`#9E1D22`) + kata serif italic putih di tengah.

use clipforge_motion::style::{ClipStyle, TypographyRules};

use crate::caption::{format_ass_time, rgb_to_ass_color, CaptionPage, CaptionWord};
use crate::caption_lockup::{norm, STOPWORDS};
use crate::motion_scene::font_scale;

fn scaled(res_x: u32, res_y: u32) -> (f64, f64, f64) {
    let k = res_x.min(res_y) as f64 / 576.0;
    let sans = (34.0 * k).round();
    let red_it = (42.0 * k).round();
    let hero_it = (62.0 * k).round();
    (sans, red_it, hero_it)
}

pub fn styles(_t: &TypographyRules, res_x: u32, res_y: u32) -> String {
    let (sans, red_it, hero_it) = scaled(res_x, res_y);
    let sans_s = (sans * font_scale("Montserrat Bold")).round();
    let red_s = (red_it * font_scale("Playfair Display")).round();
    let hero_s = (hero_it * font_scale("Playfair Display")).round();
    let card_s = (red_it * 1.15 * font_scale("Playfair Display")).round();
    let red = rgb_to_ass_color("#E02020");
    let cream = rgb_to_ass_color("#D5D4C8");
    let crimson = rgb_to_ass_color("#9E1D22");

    let mut out = String::new();
    out.push_str(&format!(
        "Style: JWhiteSans,Montserrat Bold,{sans_s},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H44000000&,-1,0,0,0,100,100,-0.5,0,1,0,1.2,5,0,0,0,1\n"
    ));
    out.push_str(&format!(
        "Style: JRedItalic,Playfair Display,{red_s},{red},{red},&H00000000&,&H44000000&,0,-1,0,0,100,100,-0.5,0,1,0,1.2,5,0,0,0,1\n"
    ));
    out.push_str(&format!(
        "Style: JHeroItalic,Playfair Display,{hero_s},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H44000000&,0,-1,0,0,100,100,-0.5,0,1,0,1.4,5,0,0,0,1\n"
    ));
    out.push_str(&format!(
        "Style: JCardWord,Playfair Display,{card_s},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H00000000&,0,-1,0,0,100,100,0,0,1,0,0,5,0,0,0,1\n"
    ));
    out.push_str(&format!(
        "Style: JBgCream,Arial,20,{cream},{cream},{cream},{cream},0,0,0,0,100,100,0,0,1,0,0,7,0,0,0,1\n"
    ));
    out.push_str(&format!(
        "Style: JBgCircle,Arial,20,{crimson},{crimson},{crimson},{crimson},0,0,0,0,100,100,0,0,1,0,0,7,0,0,0,1\n"
    ));
    out
}

fn clean(w: &str) -> String {
    w.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'' && c != '-')
        .to_lowercase()
}

fn ass_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('{', "\\{").replace('}', "\\}")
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
                cur.len() >= 6 || gap >= 0.45 || span > 2.2 || sent_end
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

pub fn events(
    pages: &[CaptionPage],
    _style: &ClipStyle,
    chosen: &[String],
    res_x: u32,
    res_y: u32,
    muted: impl Fn(f64) -> bool,
) -> String {
    let blocks = group_blocks(pages, muted);
    if blocks.is_empty() {
        return String::new();
    }

    let (sans_sz, red_sz, hero_sz) = scaled(res_x, res_y);
    let (w, h) = (res_x as f64, res_y as f64);
    let total = blocks.len();
    // 1 kartu jeda krem + lingkaran merah di sekitar sepertiga/tengah klip (bila >= 3 blok)
    let card_idx = (total >= 3).then_some(total / 2);

    // Zona posisi bergantian: dada-tengah, kiri-atas, kanan-atas
    let zones: [(f64, f64); 3] = [(0.45, 0.62), (0.27, 0.30), (0.72, 0.30)];

    let mut out = String::new();
    for (b_idx, blk) in blocks.iter().enumerate() {
        let t_start = blk[0].start_s;
        let last_end = blk.last().unwrap().end_s;
        let next_start = blocks
            .get(b_idx + 1)
            .map(|nb| nb[0].start_s)
            .unwrap_or(last_end + 0.40);
        let t_end = (last_end + 0.18).min(next_start - 0.02).max(t_start + 0.30);
        let end_str = format_ass_time(t_end);

        // Kartu jeda krem + lingkaran merah + kata italic putih di tengah
        if Some(b_idx) == card_idx {
            let s_str = format_ass_time(t_start);
            let word = blk
                .iter()
                .rev()
                .find(|cw| !STOPWORDS.contains(&norm(&cw.text).as_str()))
                .unwrap_or(&blk[0]);
            let txt = clean(&word.text);
            let r = w * 0.255;
            let circ = circle_ass_path(w / 2.0, h / 2.0, r);
            out.push_str(&format!(
                "Dialogue: 0,{s_str},{end_str},JBgCream,,0,0,0,,{{\\pos(0,0)\\p1}}m 0 0 l {w:.0} 0 l {w:.0} {h:.0} l 0 {h:.0}{{\\p0}}\n"
            ));
            out.push_str(&format!(
                "Dialogue: 1,{s_str},{end_str},JBgCircle,,0,0,0,,{{\\pos(0,0)\\p1}}{circ}{{\\p0}}\n"
            ));
            out.push_str(&format!(
                "Dialogue: 2,{s_str},{end_str},JCardWord,,0,0,0,,{{\\an5\\pos({:.1},{:.1})\\fscx92\\fscy92\\t(0,110,0.4,\\fscx100\\fscy100)}}{}\n",
                w / 2.0,
                h / 2.0,
                ass_escape(&txt)
            ));
            continue;
        }

        // Susun menjadi 2-4 baris: baris-baris kecil/merah + opsional 1 kata hero putih di bawah
        let (zx, zy) = zones[b_idx % zones.len()];
        let anchor_x = w * zx;
        let anchor_y = h * zy;

        // Pilih 1 kata hero di akhir blok bila blok >= 4 kata
        let has_hero = blk.len() >= 4;
        let hero_word = has_hero.then(|| *blk.last().unwrap());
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

        // Pilih baris mana yang memakai serif italic merah (prioritas kata chosen/non-stopword)
        let red_line_idx = lines
            .iter()
            .enumerate()
            .rev()
            .find(|(_, l)| {
                l.iter().any(|cw| {
                    let n = norm(&cw.text);
                    chosen.contains(&n) || !STOPWORDS.contains(&n.as_str())
                })
            })
            .map(|(i, _)| i)
            .unwrap_or(lines.len().saturating_sub(1));

        let line_step = sans_sz * 0.92;
        for (li, line_words) in lines.iter().enumerate() {
            let is_red = li == red_line_idx;
            let style_name = if is_red { "JRedItalic" } else { "JWhiteSans" };
            let y = anchor_y + (li as f64 - lines.len() as f64 / 2.0) * line_step;
            let x_shift = if li % 2 == 1 { w * 0.03 } else { 0.0 };
            let s_str = format_ass_time(line_words[0].start_s);
            let txt: String = line_words
                .iter()
                .map(|cw| clean(&cw.text))
                .collect::<Vec<_>>()
                .join(" ");
            let _ = red_sz;
            out.push_str(&format!(
                "Dialogue: 2,{s_str},{end_str},{style_name},,0,0,0,,{{\\an5\\pos({:.1},{y:.1})\\fscx94\\fscy94\\alpha&H70&\\t(0,85,0.4,\\fscx100\\fscy100\\alpha&H00&)}}{}\n",
                anchor_x + x_shift,
                ass_escape(&txt)
            ));
        }

        if let Some(hw) = hero_word {
            let s_str = format_ass_time(hw.start_s);
            let y = anchor_y + (lines.len() as f64 / 2.0) * line_step + hero_sz * 0.25;
            out.push_str(&format!(
                "Dialogue: 2,{s_str},{end_str},JHeroItalic,,0,0,0,,{{\\an5\\pos({anchor_x:.1},{y:.1})\\fscx88\\fscy88\\alpha&H80&\\t(0,110,0.4,\\fscx100\\fscy100\\alpha&H00&)}}{}\n",
                ass_escape(&clean(&hw.text))
            ));
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editorial_red_renders_mixed_serif_red_and_circle_card() {
        let style: ClipStyle = serde_json::from_str(include_str!(
            "../../motion/styles/jude_editorial_red.json"
        ))
        .expect("parse jude_editorial_red.json");
        let st = styles(&style.typography, 1080, 1920);
        assert!(st.contains("Style: JWhiteSans,Montserrat Bold"));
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
                mk("stay", 2.5, 3.2),
                mk("in", 4.0, 4.2),
                mk("the", 4.2, 4.4),
                mk("absence", 4.4, 5.0),
            ],
        }];
        let ev = events(&pages, &style, &["greatest".into()], 1080, 1920, |_| false);
        assert!(ev.contains("JWhiteSans"));
        assert!(ev.contains("JRedItalic"));
        assert!(ev.contains("JHeroItalic"));
        assert!(ev.contains("JBgCream") && ev.contains("JBgCircle") && ev.contains("JCardWord"));
    }
}
