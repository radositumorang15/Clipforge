use clipforge_motion::style::{ClipStyle, TypographyRules};

use crate::caption::{format_ass_time, rgb_to_ass_color, CaptionPage, CaptionWord};
use crate::caption_lockup::{norm, STOPWORDS};
use crate::motion_scene::{font_scale, measure_text_width};

fn sizes(res_x: u32, res_y: u32) -> (f64, f64, f64) {
    let k = res_x.min(res_y) as f64 / 1080.0;
    // Lowercase Poppins x-height butuh ~1.45x lebih besar agar visualnya setara referensi
    let kw = (142.0 * k * font_scale("Poppins ExtraBold")).round();
    let sup = (66.0 * k * font_scale("Playfair Display")).round();
    let solo = (128.0 * k * font_scale("Playfair Display")).round();
    (kw, sup, solo)
}

pub fn styles(_t: &TypographyRules, res_x: u32, res_y: u32) -> String {
    let (kw, sup, solo) = sizes(res_x, res_y);
    let k = res_x.min(res_y) as f64 / 1080.0;
    let track = (-2.2 * k).clamp(-4.0, -0.8);
    let sh = (3.0 * k).max(1.5);
    format!(
        "Style: ScKw,Poppins ExtraBold,{kw},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H55000000&,0,0,0,0,100,100,{track:.1},0,1,0,{sh:.1},5,0,0,0,1\n\
         Style: ScSup,Playfair Display,{sup},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H55000000&,0,-1,0,0,100,100,0,0,1,0,{sh:.1},5,0,0,0,1\n\
         Style: ScSolo,Playfair Display,{solo},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H55000000&,0,-1,0,0,100,100,0,0,1,0,{sh:.1},5,0,0,0,1\n"
    )
}

fn clean_lc(w: &str) -> String {
    w.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'' && c != '-')
        .to_lowercase()
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('{', "\\{").replace('}', "\\}")
}

fn est_w(text: &str, fs: f64, font: &str) -> f64 {
    measure_text_width(text, fs, font).unwrap_or_else(|| text.chars().count() as f64 * fs * 0.48)
}

fn group_phrases<'a>(
    pages: &'a [CaptionPage],
    muted: impl Fn(f64) -> bool,
) -> Vec<Vec<&'a CaptionWord>> {
    let words: Vec<&CaptionWord> = pages
        .iter()
        .flat_map(|p| p.words.iter())
        .filter(|w| !clean_lc(&w.text).is_empty())
        .filter(|w| !muted((w.start_s + w.end_s) / 2.0))
        .collect();

    let mut out: Vec<Vec<&CaptionWord>> = Vec::new();
    for w in words {
        let split = match out.last() {
            None => true,
            Some(cur) => {
                let prev = *cur.last().unwrap();
                let gap = w.start_s - prev.end_s;
                let span = w.end_s - cur[0].start_s;
                let sent_end = prev.text.trim_end().ends_with(['.', '?', '!', ',']);
                cur.len() >= 4 || gap >= 0.35 || span > 1.85 || (sent_end && cur.len() >= 2)
            }
        };
        if split {
            out.push(vec![w]);
        } else {
            out.last_mut().unwrap().push(w);
        }
    }
    // Gabungkan blok < 0.55s agar tidak berkedip seperti kata tunggal singkat di tengah kalimat
    let mut merged: Vec<Vec<&'a CaptionWord>> = Vec::with_capacity(out.len());
    for blk in out {
        let dur = blk.last().unwrap().end_s - blk[0].start_s;
        if let Some(prev) = merged.last_mut() {
            let gap = blk[0].start_s - prev.last().unwrap().end_s;
            let span = blk.last().unwrap().end_s - prev[0].start_s;
            if dur < 0.55 && gap < 0.25 && prev.len() + blk.len() <= 5 && span <= 2.1 {
                prev.extend(blk);
                continue;
            }
        }
        merged.push(blk);
    }
    merged
}

fn pick_kw(blk: &[&CaptionWord], chosen: &[String]) -> usize {
    for (i, w) in blk.iter().enumerate().rev() {
        let n = norm(&w.text);
        if !STOPWORDS.contains(&n.as_str()) && chosen.iter().any(|c| c == &n) {
            return i;
        }
    }
    blk.iter()
        .enumerate()
        .max_by_key(|(i, w)| {
            let n = norm(&w.text);
            let bonus = if STOPWORDS.contains(&n.as_str()) { 0 } else { 100 };
            bonus + n.chars().count() + *i
        })
        .map(|(i, _)| i)
        .unwrap_or(0)
}

#[allow(clippy::too_many_arguments)]
pub fn events(
    pages: &[CaptionPage],
    style: &ClipStyle,
    chosen: &[String],
    grid_ranges: &[(f64, f64)],
    res_x: u32,
    res_y: u32,
    muted: impl Fn(f64) -> bool,
) -> String {
    let blocks = group_phrases(pages, muted);
    if blocks.is_empty() {
        return String::new();
    }

    let (kw_fs, sup_fs, _solo_fs) = sizes(res_x, res_y);
    let k = res_x.min(res_y) as f64 / 1080.0;
    let (w, h) = (res_x as f64, res_y as f64);
    let bright_red = rgb_to_ass_color(style.typography.accent_color.as_deref().unwrap_or("#FF2430"));
    let _ = bright_red;
    let bloom_red = rgb_to_ass_color("#FF2430");
    let tight_fsp = (-2.2 * k).clamp(-4.0, -0.8);
    let start_fsp = (14.0 * k).round();
    let blur_sup = (5.0 * k).clamp(2.5, 7.0);
    let rise = (16.0 * k).round();

    let mut out = String::new();
    for (idx, blk) in blocks.iter().enumerate() {
        let t_start = blk[0].start_s;
        let last_end = blk.last().unwrap().end_s;
        let next_start = blocks
            .get(idx + 1)
            .map(|b| b[0].start_s)
            .unwrap_or(last_end + 0.35);
        let t_end = (last_end + 0.16).min(next_start - 0.02).max(t_start + 0.35);
        let mid = (t_start + t_end) * 0.5;
        let end_str = format_ass_time(t_end);

        // Saat grid/split aktif, jangkarkan tepat di garis sambungan tengah (0.50*H)
        let in_grid = grid_ranges.iter().any(|&(a, b)| mid >= a && mid <= b);
        let base_y = if in_grid {
            h * 0.50
        } else {
            h * (style.typography.position_y as f64).clamp(0.45, 0.72)
        };
        let cx = w * 0.50;

        // 1. Blok pendek 1 kata / tiap blok ke-4: Serif Italic solo (2-layer red bloom + white core / soft blur-fade)
        if blk.len() == 1 || (blk.len() == 2 && idx % 4 == 1) {
            let txt: String = blk.iter().map(|cw| clean_lc(&cw.text)).collect::<Vec<_>>().join(" ");
            let dur_ms = ((t_end - t_start).max(0.35) * 1000.0).round() as u32;
            let in_ms = 300u32.min(dur_ms / 2).max(160);
            let out_ms = 160u32.min(dur_ms / 3).max(80);
            let out_start = dur_ms.saturating_sub(out_ms);
            let solo_move = format!("\\move({cx:.1},{:.1},{cx:.1},{base_y:.1},0,{in_ms})", base_y + rise * 0.7);
            let st_str = format_ass_time(t_start);
            if idx % 2 == 1 {
                out.push_str(&format!(
                    "Dialogue: 11,{st_str},{end_str},ScSolo,,0,0,0,,{{\\an5{solo_move}\\1c{bloom_red}\\bord{:.1}\\3c{bloom_red}\\blur{:.1}\\alpha&H38&\\t(0,{},0.40,\\blur{:.1}\\alpha&HFF&)}}{}\n",
                    3.0 * k,
                    12.0 * k,
                    (in_ms + 80).min(dur_ms),
                    20.0 * k,
                    esc(&txt)
                ));
                out.push_str(&format!(
                    "Dialogue: 12,{st_str},{end_str},ScSolo,,0,0,0,,{{\\an5{solo_move}\\blur{:.1}\\alpha&HFF&\\t(40,{in_ms},0.35,\\blur0\\alpha&H00&)\\t({out_start},{dur_ms},1.8,\\blur{:.1}\\alpha&HFF&)}}{}\n",
                    7.0 * k,
                    5.5 * k,
                    esc(&txt)
                ));
            } else {
                out.push_str(&format!(
                    "Dialogue: 12,{st_str},{end_str},ScSolo,,0,0,0,,{{\\an5{solo_move}\\alpha&HFF&\\blur{blur_sup:.1}\\t(0,220,0.40,\\alpha&H00&\\blur0)\\t({out_start},{dur_ms},1.8,\\alpha&HFF&\\blur{blur_sup:.1})}}{}\n",
                    esc(&txt)
                ));
            }
            continue;
        }

        let kw_i = pick_kw(blk, chosen);
        let kw_word = clean_lc(&blk[kw_i].text);
        let kw_start = blk[kw_i].start_s;
        let pre: String = blk[..kw_i].iter().map(|cw| clean_lc(&cw.text)).collect::<Vec<_>>().join(" ");
        let post: String = blk[kw_i + 1..].iter().map(|cw| clean_lc(&cw.text)).collect::<Vec<_>>().join(" ");

        // Fit lebar kata kunci agar tidak keluar margin 86% kanvas
        let raw_w = est_w(&kw_word, kw_fs, "Poppins ExtraBold").max(1.0);
        let max_w = w * 0.86;
        let fs_fit = if raw_w > max_w { kw_fs * (max_w / raw_w) } else { kw_fs };
        let kw_w = est_w(&kw_word, fs_fit, "Poppins ExtraBold");
        let gap_top = fs_fit * 0.56 + sup_fs * 0.42;
        let gap_bot = fs_fit * 0.54 + sup_fs * 0.42;

        let dur_ms = ((t_end - kw_start).max(0.35) * 1000.0).round() as u32;
        let in_ms = 320u32.min(dur_ms / 2).max(160);
        let out_ms = 160u32.min(dur_ms / 3).max(80);
        let out_start = dur_ms.saturating_sub(out_ms);
        let kw_move = format!("\\move({cx:.1},{:.1},{cx:.1},{base_y:.1},0,{in_ms})", base_y + rise);
        let kw_st_str = format_ass_time(kw_start);

        // Pilih primitif kata kunci: Tracking Collapse atau 2-layer Red Bloom + White Core
        let use_tracking_collapse = kw_word.chars().count() >= 7 && idx % 3 == 2;
        if use_tracking_collapse {
            out.push_str(&format!(
                "Dialogue: 12,{kw_st_str},{end_str},ScKw,,0,0,0,,{{\\an5\\pos({cx:.1},{base_y:.1})\\fs{fs_fit:.0}\\fsp{start_fsp:.0}\\blur{:.1}\\alpha&HFF&\\t(0,{in_ms},0.30,\\fsp{tight_fsp:.1}\\blur0\\alpha&H00&)\\t({out_start},{dur_ms},1.8,\\blur{:.1}\\alpha&HFF&)}}{}\n",
                9.0 * k,
                6.0 * k,
                esc(&kw_word)
            ));
        } else {
            // Layer 11: Red Bloom menyala cerah (#FF2430) yang memudar mulus saat teks mengkristal
            out.push_str(&format!(
                "Dialogue: 11,{kw_st_str},{end_str},ScKw,,0,0,0,,{{\\an5{kw_move}\\fs{fs_fit:.0}\\1c{bloom_red}\\bord{:.1}\\3c{bloom_red}\\blur{:.1}\\alpha&H38&\\t(0,{},0.40,\\blur{:.1}\\alpha&HFF&)}}{}\n",
                3.5 * k,
                14.0 * k,
                (in_ms + 80).min(dur_ms),
                22.0 * k,
                esc(&kw_word)
            ));
            // Layer 12: White Core fokus halus (blur 8 -> 0, alpha FF -> 0, lalu blur-out 160ms)
            out.push_str(&format!(
                "Dialogue: 12,{kw_st_str},{end_str},ScKw,,0,0,0,,{{\\an5{kw_move}\\fs{fs_fit:.0}\\blur{:.1}\\alpha&HFF&\\t(40,{in_ms},0.35,\\blur0\\alpha&H00&)\\t({out_start},{dur_ms},1.8,\\blur{:.1}\\alpha&HFF&)}}{}\n",
                8.0 * k,
                6.0 * k,
                esc(&kw_word)
            ));
        }

        // Kicker sebelum kata kunci: selalu di atas & tidak mengambang > 0.45s sebelum kata kunci
        if !pre.is_empty() {
            let pre_s = blk[0].start_s.max(kw_start - 0.45);
            let pre_dur = ((t_end - pre_s).max(0.30) * 1000.0).round() as u32;
            let pre_out = pre_dur.saturating_sub(out_ms);
            let (an, px) = if idx % 2 == 0 {
                (4, (cx - kw_w * 0.46).max(w * 0.08))
            } else {
                (6, (cx + kw_w * 0.46).min(w * 0.92))
            };
            let py = base_y - gap_top;
            out.push_str(&format!(
                "Dialogue: 13,{},{end_str},ScSup,,0,0,0,,{{\\an{an}\\move({px:.1},{:.1},{px:.1},{py:.1},0,220)\\alpha&HFF&\\blur{blur_sup:.1}\\t(0,220,0.35,\\alpha&H00&\\blur0)\\t({pre_out},{pre_dur},1.8,\\alpha&HFF&\\blur{blur_sup:.1})}}{}\n",
                format_ass_time(pre_s),
                py + 10.0 * k,
                esc(&pre)
            ));
        }

        // Kicker sesudah kata kunci: selalu di bawah-kanan dengan jarak aman ascender/descender
        if !post.is_empty() {
            let post_s = blk[kw_i + 1].start_s;
            let post_dur = ((t_end - post_s).max(0.30) * 1000.0).round() as u32;
            let post_out = post_dur.saturating_sub(out_ms);
            let px = (cx + kw_w * 0.46).min(w * 0.92);
            let py = base_y + gap_bot;
            out.push_str(&format!(
                "Dialogue: 13,{},{end_str},ScSup,,0,0,0,,{{\\an6\\move({px:.1},{:.1},{px:.1},{py:.1},0,220)\\alpha&HFF&\\blur{blur_sup:.1}\\t(0,220,0.35,\\alpha&H00&\\blur0)\\t({post_out},{post_dur},1.8,\\alpha&HFF&\\blur{blur_sup:.1})}}{}\n",
                format_ass_time(post_s),
                py + 10.0 * k,
                esc(&post)
            ));
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use clipforge_motion::style::StyleLibrary;

    #[test]
    fn seamless_crimson_grid_renders_red_blur_tracking_collapse_and_grid_anchor() {
        let dir = std::path::Path::new("nonexistent");
        let style = StyleLibrary::new(dir)
            .get("seamless_crimson_grid")
            .expect("seamless_crimson_grid builtin");
        let st = styles(&style.typography, 1080, 1920);
        assert!(st.contains("Style: ScKw,Poppins ExtraBold"));
        assert!(st.contains("Style: ScSup,Playfair Display"));
        assert!(st.contains("Style: ScSolo,Playfair Display"));

        let cw = |idx: i32, text: &str, start_s: f64, end_s: f64| CaptionWord {
            idx,
            text: text.into(),
            start_s,
            end_s,
            interpolated: false,
        };
        let pages = vec![CaptionPage {
            id: 0,
            start_s: 0.0,
            end_s: 6.5,
            text: "Bahagia karena gua bisa gua bisa konsisten terus".into(),
            words: vec![
                cw(0, "Bahagia", 0.2, 0.8),
                cw(1, "karena", 1.4, 1.7),
                cw(2, "gua", 1.7, 2.0),
                cw(3, "bisa", 2.0, 2.3),
                cw(4, "gua", 2.9, 3.1),
                cw(5, "bisa", 3.1, 3.3),
                cw(6, "konsisten", 3.3, 3.9),
                cw(7, "terus", 3.9, 4.2),
            ],
        }];
        // Blok ke-3 (idx=2, "gua bisa konsisten terus") berada di grid_ranges (2.8..4.5)
        let ev = events(
            &pages,
            &style,
            &["konsisten".into()],
            &[(2.8, 4.5)],
            1080,
            1920,
            |_| false,
        );
        assert!(ev.contains("ScSolo") && ev.contains("bahagia"));
        assert!(ev.contains("\\1c&H003024FF&") && ev.contains("Dialogue: 11,"));
        assert!(ev.contains("\\fsp14") && ev.contains("\\fsp-2.2"));
        // Di luar grid: y = 0.64 * 1920 = 1228.8
        assert!(ev.contains(",540.0,1228.8,"));
        // Di dalam grid: y = 0.50 * 1920 = 960.0
        assert!(ev.contains("\\pos(540.0,960.0)"));
    }
}
