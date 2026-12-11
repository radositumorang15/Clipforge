//! Judul hook / caption "di belakang subjek": teks di layer ASS terpisah, lalu
//! `FfmpegMedia::composite_behind` menumpuk: video -> teks -> orang (video yang sama ber-mask).
//! Pola sama Social Pro/HD & podcast kinetik (`hook_behind`) dan Poins (`caption_behind`).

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

/// Parse waktu ASS `H:MM:SS.cc` → detik.
fn parse_ass_clock(t: &str) -> Option<f64> {
    let parts: Vec<&str> = t.split(':').collect();
    if parts.len() != 3 {
        return None;
    }
    let h: f64 = parts[0].parse().ok()?;
    let m: f64 = parts[1].parse().ok()?;
    let s: f64 = parts[2].parse().ok()?;
    Some(h * 3600.0 + m * 60.0 + s)
}

/// Rentang (start_s, end_s) dari baris Dialogue ASS — untuk person-matte hanya di momen teks.
pub fn ass_dialogue_spans(ass: &str) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for line in ass.lines() {
        let Some(rest) = line.strip_prefix("Dialogue:") else {
            continue;
        };
        let bits: Vec<&str> = rest.trim_start().splitn(10, ',').collect();
        if bits.len() < 3 {
            continue;
        }
        let Some(a) = parse_ass_clock(bits[1].trim()) else {
            continue;
        };
        let Some(b) = parse_ass_clock(bits[2].trim()) else {
            continue;
        };
        if b > a + 0.05 {
            out.push((a, b));
        }
    }
    out
}

/// Pertahankan hanya baris `Dialogue:` yang tumpang tindih dengan rentang `[span_start, span_end]`.
/// Wajib dipakai saat `apply_behind_layers` memproses beberapa span matte secara terpisah agar
/// span `i` TIDAK membakar ulang teks milik span lain tanpa mask (menimpa muka pembicara).
pub fn filter_ass_dialogues_in_span(ass: &str, span_start: f64, span_end: f64) -> String {
    let mut out = String::with_capacity(ass.len());
    let mut kept = 0usize;
    for line in ass.lines() {
        let Some(rest) = line.strip_prefix("Dialogue:") else {
            out.push_str(line);
            out.push('\n');
            continue;
        };
        let bits: Vec<&str> = rest.trim_start().splitn(10, ',').collect();
        if bits.len() < 3 {
            continue;
        }
        let (Some(a), Some(b)) = (parse_ass_clock(bits[1].trim()), parse_ass_clock(bits[2].trim())) else {
            continue;
        };
        if b > span_start - 0.05 && a < span_end + 0.05 {
            out.push_str(line);
            out.push('\n');
            kept += 1;
        }
    }
    if kept == 0 {
        String::new()
    } else {
        out
    }
}

/// Geser semua timestamp Dialogue ASS (format `H:MM:SS.cc`) sebesar `delta_s` detik.
/// Dipakai saat ASS relatif awal klip dibakar ke file preview yang t=0 di tengah klip.
pub fn shift_ass_times(ass: &str, delta_s: f64) -> String {
    if delta_s.abs() < 0.0005 {
        return ass.to_string();
    }
    let shift = |t: &str| -> String {
        let parts: Vec<&str> = t.split(':').collect();
        if parts.len() != 3 {
            return t.to_string();
        }
        let h: f64 = parts[0].parse().unwrap_or(0.0);
        let m: f64 = parts[1].parse().unwrap_or(0.0);
        let s: f64 = parts[2].parse().unwrap_or(0.0);
        let v = (h * 3600.0 + m * 60.0 + s + delta_s).max(0.0);
        format_ass_time(v)
    };
    ass.lines()
        .map(|line| {
            let Some(rest) = line.strip_prefix("Dialogue:") else {
                return line.to_string();
            };
            // Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
            let bits: Vec<&str> = rest.trim_start().splitn(10, ',').collect();
            if bits.len() < 10 {
                return line.to_string();
            }
            format!(
                "Dialogue: {},{},{},{}",
                bits[0],
                shift(bits[1]),
                shift(bits[2]),
                bits[3..].join(",")
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
        + if ass.ends_with('\n') { "\n" } else { "" }
}

/// Gabung dua dokumen ASS (styles + events). Header dari `base`; event `extra` ditambah.
pub fn merge_ass_docs(base: &str, extra: &str) -> String {
    let mut out = base.trim_end().to_string();
    out.push('\n');
    let mut in_styles = false;
    let mut in_events = false;
    for line in extra.lines() {
        if line.starts_with("[V4+ Styles]") {
            in_styles = true;
            in_events = false;
            continue;
        }
        if line.starts_with("[Events]") {
            in_styles = false;
            in_events = true;
            continue;
        }
        if line.starts_with('[') {
            in_styles = false;
            in_events = false;
            continue;
        }
        if line.starts_with("Format:") {
            continue;
        }
        if in_styles && line.starts_with("Style:") {
            // Hindari duplikat nama style
            let name = line.split(',').next().unwrap_or("").trim_start_matches("Style: ");
            if !out.contains(&format!("Style: {name},")) {
                out.push_str(line);
                out.push('\n');
            }
        } else if in_events && line.starts_with("Dialogue:") {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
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

    #[test]
    fn ass_dialogue_spans_reads_clock() {
        let ass = "Dialogue: 0,0:00:01.00,0:00:02.50,LkE,,0,0,0,,hello\nDialogue: 1,0:00:10.00,0:00:11.00,LkE,,0,0,0,,hi\n";
        let s = ass_dialogue_spans(ass);
        assert_eq!(s.len(), 2);
        assert!((s[0].0 - 1.0).abs() < 1e-6 && (s[0].1 - 2.5).abs() < 1e-6);
        assert!((s[1].0 - 10.0).abs() < 1e-6);
    }

    #[test]
    fn shift_ass_times_moves_dialogue_clock() {
        let ass = "Dialogue: 0,0:00:01.00,0:00:02.50,LkE,,0,0,0,,hello\n";
        let out = shift_ass_times(ass, -0.5);
        assert!(out.contains("0:00:00.50") && out.contains("0:00:02.00"), "{out}");
        let merged = merge_ass_docs(
            "[Script Info]\n[V4+ Styles]\nFormat: Name\nStyle: A,Arial,20,&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H00000000&,0,0,0,0,100,100,0,0,1,0,0,5,0,0,0,1\n[Events]\nFormat: Layer\nDialogue: 0,0:00:00.00,0:00:01.00,A,,0,0,0,,a\n",
            "[V4+ Styles]\nStyle: B,Arial,20,&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H00000000&,0,0,0,0,100,100,0,0,1,0,0,5,0,0,0,1\n[Events]\nDialogue: 1,0:00:00.50,0:00:01.50,B,,0,0,0,,b\n",
        );
        assert!(merged.contains("Style: A,") && merged.contains("Style: B,"));
        assert!(merged.contains(",,a") && merged.contains(",,b"));
    }

    #[test]
    fn filter_ass_dialogues_keeps_only_active_span() {
        let doc = "[Script Info]\nPlayResX: 1080\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n\
            Dialogue: 2,0:00:03.56,0:00:04.64,QPunch,,0,0,0,,DIA JAHAT\n\
            Dialogue: 2,0:00:19.50,0:00:20.84,QPunch,,0,0,0,,MOHONNYA\n";
        let s0 = filter_ass_dialogues_in_span(doc, 3.56, 4.64);
        assert!(s0.contains("DIA JAHAT") && !s0.contains("MOHONNYA"), "span 0 bocor:\n{s0}");
        let s1 = filter_ass_dialogues_in_span(doc, 19.50, 20.84);
        assert!(s1.contains("MOHONNYA") && !s1.contains("DIA JAHAT"), "span 1 bocor:\n{s1}");
    }
}
