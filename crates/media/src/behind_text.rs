//! Judul hook "di belakang subjek": satu kata raksasa di atas frame yang sebagian tertutup kepala
//! pembicara. Video dirender dulu, lalu sidecar membuat mask orang dari frame hasil render dan
//! `FfmpegMedia::composite_behind` menumpuk: video -> teks -> orang (video yang sama ber-mask).

use clipforge_motion::style::ClipStyle;

use crate::caption::{format_ass_time, rgb_to_ass_color};
use crate::caption_lockup::{hook_range, hook_text, norm, STOPWORDS};
use crate::motion_scene::{baseline_and_cap, estimate_text_width, measure_text_width};

const FONT: &str = "Anton";
/// Tebakan batas atas kepala (pecahan tinggi frame) bila mask tidak tersedia.
const DEFAULT_TOP: f64 = 0.16;
/// Bagian bawah huruf yang tertutup kepala (pecahan tinggi kapital).
const TUCK: f64 = 0.4;
const WIPE_MS: u32 = 320;

#[derive(Debug, Clone, PartialEq)]
pub struct BehindTitle {
    pub word: String,
    pub color: String,
    pub start_s: f64,
    pub end_s: f64,
}

/// Judul di belakang subjek dari motion plan (gaya dengan `typography.hook_behind`).
pub fn behind_title(motion_spec: &serde_json::Value) -> Option<BehindTitle> {
    let style: ClipStyle = serde_json::from_value(motion_spec.get("clip_style")?.clone()).ok()?;
    let t = &style.typography;
    if !(t.hook_title && t.hook_behind) {
        return None;
    }
    let (start_s, end_s) = hook_range(motion_spec)?;
    let word = key_word(hook_text(motion_spec)?)?;
    Some(BehindTitle { word, color: t.emphasis_color.clone(), start_s, end_s })
}

/// Kata pertama yang "berbobot" (bukan kata sambung, ≥4 huruf), atau kata terpanjang.
fn key_word(text: &str) -> Option<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let clean = |w: &str| w.trim_matches(|c: char| !c.is_alphanumeric()).to_uppercase();
    let pick = words
        .iter()
        .find(|w| {
            let n = norm(w);
            n.chars().count() >= 4 && !STOPWORDS.contains(&n.as_str())
        })
        .or_else(|| words.iter().rev().max_by_key(|w| norm(w).chars().count()))?;
    Some(clean(pick)).filter(|w| !w.is_empty())
}

/// Dokumen ASS berisi judul saja. `person_top` = batas atas kepala (0..1) dari mask, bila ada.
pub fn behind_ass(title: &BehindTitle, res_x: u32, res_y: u32, person_top: Option<f64>) -> String {
    let (w, h) = (res_x as f64, res_y as f64);
    let width_at = |fs: f64| measure_text_width(&title.word, fs, FONT).unwrap_or_else(|| estimate_text_width(&title.word, fs, FONT));
    let unit = width_at(100.0).max(1.0) / 100.0;
    let (_, cap_unit) = baseline_and_cap(FONT, 1.0);
    let fs = (w * 0.92 / unit).min(h * 0.2 / cap_unit);
    let (base_off, cap) = baseline_and_cap(FONT, fs);
    let top_px = person_top.unwrap_or(DEFAULT_TOP).clamp(0.05, 0.6) * h;
    let baseline = (top_px + cap * TUCK).max(h * 0.03 + cap);
    let y = baseline - base_off;
    let dur = ((title.end_s - title.start_s) * 1000.0).round().max(1.0) as u32;
    let fade_out = 160.min(dur / 3);
    let c = rgb_to_ass_color(&title.color);
    format!(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: {res_x}\nPlayResY: {res_y}\nWrapStyle: 2\nScaledBorderAndShadow: yes\n\n\
         [V4+ Styles]\n\
         Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n\
         Style: Behind,{FONT},{fs:.0},{c},{c},&H00000000&,&H00000000&,0,0,0,0,100,100,0,0,1,0,0,5,0,0,0,1\n\n\
         [Events]\n\
         Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n\
         Dialogue: 0,{},{},Behind,,0,0,0,,{{\\an5\\pos({:.0},{y:.0})\\clip(0,0,0,{res_y})\\t(0,{WIPE_MS},\\clip(0,0,{res_x},{res_y}))\\fad(0,{fade_out})}}{}\n",
        format_ass_time(title.start_s),
        format_ass_time(title.end_s),
        w / 2.0,
        title.word,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(behind: bool) -> serde_json::Value {
        let base = clipforge_motion::style::builtin_styles().into_iter().next().unwrap();
        let mut style = serde_json::to_value(base).unwrap();
        style["typography"]["mode"] = "lockup".into();
        style["typography"]["hook_title"] = true.into();
        style["typography"]["hook_behind"] = behind.into();
        style["typography"]["emphasis_color"] = "#FFD700".into();
        serde_json::json!({
            "clip_style": style,
            "hook_title": { "text": "BERARTI KITA SEMUA SAMA", "start_ms": 0, "end_ms": 1800 }
        })
    }

    #[test]
    fn picks_key_word_and_tucks_it_under_the_head() {
        assert!(behind_title(&spec(false)).is_none());
        let t = behind_title(&spec(true)).unwrap();
        assert_eq!(t.word, "BERARTI");
        let ass = behind_ass(&t, 1080, 1920, Some(0.135));
        assert!(ass.contains("Style: Behind,Anton,") && ass.contains("}BERARTI"));
        assert!(ass.contains("\\clip(0,0,0,1920)") && ass.contains("00D7FF"));
        let y: f64 = ass.split("\\pos(540,").nth(1).unwrap().split(')').next().unwrap().parse().unwrap();
        assert!(y > 100.0 && y < 1920.0 * 0.3, "y={y}");
    }

    #[test]
    fn skips_connector_words() {
        assert_eq!(key_word("KARENA YANG PENTING ITU").as_deref(), Some("PENTING"));
        assert_eq!(key_word("DIA ITU").as_deref(), Some("DIA"));
    }
}
