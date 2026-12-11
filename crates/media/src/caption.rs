//! Auto Caption Engine (PRD Section 16.1, FR-62, FR-63, FR-64, FR-65, FR-66)
//!
//! Logika pengelompokan halaman dan pembuatan file ASS sebagai fungsi murni
//! untuk memastikan hasil preview di Flutter dan render di FFmpeg 100% konsisten.

use serde::{Deserialize, Serialize};

pub use clipforge_core::TranscriptWord;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct CaptionOverride {
    #[serde(default)]
    pub idx: Option<i32>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub delete: Option<bool>,
    #[serde(default)]
    pub after_idx: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CaptionFontSpec {
    #[serde(default = "default_font_family")]
    pub family: String,
    #[serde(default = "default_font_weight")]
    pub weight: u32,
    #[serde(default = "default_font_size")]
    pub size_px: u32,
}

fn default_font_family() -> String {
    "Montserrat".to_string()
}
fn default_font_weight() -> u32 {
    800
}
fn default_font_size() -> u32 {
    88
}

impl Default for CaptionFontSpec {
    fn default() -> Self {
        Self {
            family: default_font_family(),
            weight: default_font_weight(),
            size_px: default_font_size(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CaptionColorsSpec {
    #[serde(default = "default_text_color")]
    pub text: String,
    #[serde(default = "default_active_color")]
    pub active: String,
    #[serde(default = "default_outline_color")]
    pub outline: String,
    #[serde(default = "default_shadow_color")]
    pub shadow: String,
}

fn default_text_color() -> String {
    "#FFFFFF".to_string()
}
fn default_active_color() -> String {
    "#FFE600".to_string()
}
fn default_outline_color() -> String {
    "#000000".to_string()
}
fn default_shadow_color() -> String {
    "#00000099".to_string()
}

impl Default for CaptionColorsSpec {
    fn default() -> Self {
        Self {
            text: default_text_color(),
            active: default_active_color(),
            outline: default_outline_color(),
            shadow: default_shadow_color(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CaptionPositionSpec {
    #[serde(default = "default_align")]
    pub align: String,
    #[serde(default = "default_pos_y")]
    pub y: f64,
    #[serde(default = "default_margin_x")]
    pub margin_x_px: u32,
}

fn default_align() -> String {
    "bottom_center".to_string()
}
fn default_pos_y() -> f64 {
    0.72
}
fn default_margin_x() -> u32 {
    60
}

impl Default for CaptionPositionSpec {
    fn default() -> Self {
        Self {
            align: default_align(),
            y: default_pos_y(),
            margin_x_px: default_margin_x(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CaptionGroupingSpec {
    #[serde(default = "default_max_words")]
    pub max_words: usize,
    #[serde(default = "default_max_chars_per_line")]
    pub max_chars_per_line: usize,
    #[serde(default = "default_max_lines")]
    pub max_lines: usize,
    #[serde(default = "default_gap_break_ms")]
    pub gap_break_ms: u64,
    #[serde(default = "default_min_page_ms")]
    pub min_page_ms: u64,
}

fn default_max_words() -> usize {
    3
}
fn default_max_chars_per_line() -> usize {
    18
}
fn default_max_lines() -> usize {
    2
}
fn default_gap_break_ms() -> u64 {
    300
}
fn default_min_page_ms() -> u64 {
    250
}

impl Default for CaptionGroupingSpec {
    fn default() -> Self {
        Self {
            max_words: default_max_words(),
            max_chars_per_line: default_max_chars_per_line(),
            max_lines: default_max_lines(),
            gap_break_ms: default_gap_break_ms(),
            min_page_ms: default_min_page_ms(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CaptionAnimationSpec {
    #[serde(default = "default_anim_type", rename = "type")]
    pub anim_type: String,
    #[serde(default = "default_anim_scale")]
    pub scale: f64,
}

fn default_anim_type() -> String {
    "pop".to_string()
}
fn default_anim_scale() -> f64 {
    1.12
}

impl Default for CaptionAnimationSpec {
    fn default() -> Self {
        Self {
            anim_type: default_anim_type(),
            scale: default_anim_scale(),
        }
    }
}

/// Spec preset caption lengkap (style_presets.spec, kind = caption)
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CaptionPresetSpec {
    #[serde(default)]
    pub font: CaptionFontSpec,
    #[serde(default)]
    pub colors: CaptionColorsSpec,
    #[serde(default = "default_outline_px")]
    pub outline_px: u32,
    #[serde(default = "default_shadow_px")]
    pub shadow_px: u32,
    #[serde(default)]
    pub position: CaptionPositionSpec,
    #[serde(default)]
    pub grouping: CaptionGroupingSpec,
    #[serde(default)]
    pub animation: CaptionAnimationSpec,
    #[serde(default = "default_uppercase")]
    pub uppercase: bool,
}

fn default_outline_px() -> u32 {
    6
}
fn default_shadow_px() -> u32 {
    2
}
fn default_uppercase() -> bool {
    true
}

impl Default for CaptionPresetSpec {
    fn default() -> Self {
        Self {
            font: CaptionFontSpec::default(),
            colors: CaptionColorsSpec::default(),
            outline_px: default_outline_px(),
            shadow_px: default_shadow_px(),
            position: CaptionPositionSpec::default(),
            grouping: CaptionGroupingSpec::default(),
            animation: CaptionAnimationSpec::default(),
            uppercase: default_uppercase(),
        }
    }
}

/// Konfigurasi captions per klip yang disimpan di clips.edit_spec["captions"]
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct CaptionEditSpec {
    #[serde(default)]
    pub preset: Option<String>,
    #[serde(default)]
    pub active_word_color: Option<String>,
    #[serde(default)]
    pub words_per_page: Option<usize>,
    #[serde(default)]
    pub position_y: Option<f64>,
    #[serde(default)]
    pub uppercase: Option<bool>,
    #[serde(default)]
    pub animation: Option<String>,
    #[serde(default)]
    pub overrides: Vec<CaptionOverride>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CaptionWord {
    pub idx: i32,
    pub start_s: f64,
    pub end_s: f64,
    pub text: String,
    pub interpolated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CaptionPage {
    pub id: usize,
    pub start_s: f64,
    pub end_s: f64,
    pub words: Vec<CaptionWord>,
    pub text: String,
}

/// Konversi warna heksadesimal RGB (#RRGGBB atau #RRGGBBAA) ke format BGR ASS (&H00BBGGRR& atau &HAABBGGRR&)
pub fn rgb_to_ass_color(hex_str: &str) -> String {
    let clean = hex_str.trim().trim_start_matches('#');
    let mut chars = clean.chars();

    let r1 = chars.next().unwrap_or('F');
    let r2 = chars.next().unwrap_or('F');
    let g1 = chars.next().unwrap_or('F');
    let g2 = chars.next().unwrap_or('F');
    let b1 = chars.next().unwrap_or('F');
    let b2 = chars.next().unwrap_or('F');

    // PRD C1: Di CSS/HEX RGBA, FF = buram (opaque). Di ASS, FF = transparan (transparent).
    // Jadi alfa ASS = 0xFF - AA. Bila hex 6 digit (tanpa alfa), bawaannya opaque (alfa ASS 00).
    let alpha_str = if clean.len() >= 8 {
        let aa_byte = u8::from_str_radix(&clean[6..8], 16).unwrap_or(255);
        format!("{:02X}", 255 - aa_byte)
    } else {
        "00".to_string()
    };

    format!("&H{}{}{}{}{}{}{}&", alpha_str, b1, b2, g1, g2, r1, r2)
}

/// Format detik ke format waktu ASS: H:MM:SS.cc (centiseconds)
pub fn format_ass_time(seconds: f64) -> String {
    let total_cs = (seconds.max(0.0) * 100.0).round() as u64;
    let cs = total_cs % 100;
    let total_s = total_cs / 100;
    let s = total_s % 60;
    let total_m = total_s / 60;
    let m = total_m % 60;
    let h = total_m / 60;

    format!("{}:{:02}:{:02}.{:02}", h, m, s, cs)
}

/// Mengambil salah satu preset bawaan berdasarkan nama
pub fn get_builtin_preset(name: &str) -> CaptionPresetSpec {
    match name {
        "bold_bounce" => CaptionPresetSpec {
            font: CaptionFontSpec {
                family: "Montserrat".to_string(),
                weight: 900,
                size_px: 92,
            },
            colors: CaptionColorsSpec {
                text: "#FFFFFF".to_string(),
                active: "#00FFA3".to_string(),
                outline: "#000000".to_string(),
                shadow: "#000000B3".to_string(),
            },
            outline_px: 7,
            shadow_px: 3,
            position: CaptionPositionSpec {
                align: "bottom_center".to_string(),
                y: 0.72,
                margin_x_px: 60,
            },
            grouping: CaptionGroupingSpec {
                max_words: 2,
                max_chars_per_line: 16,
                max_lines: 2,
                gap_break_ms: 280,
                min_page_ms: 220,
            },
            animation: CaptionAnimationSpec {
                anim_type: "pop".to_string(),
                scale: 1.15,
            },
            uppercase: true,
        },
        "classic_clean" => CaptionPresetSpec {
            font: CaptionFontSpec {
                family: "Arial".to_string(),
                weight: 700,
                size_px: 76,
            },
            colors: CaptionColorsSpec {
                text: "#E2E8F0".to_string(),
                active: "#FFFFFF".to_string(),
                outline: "#0F172A".to_string(),
                shadow: "#00000066".to_string(),
            },
            outline_px: 4,
            shadow_px: 1,
            position: CaptionPositionSpec {
                align: "bottom_center".to_string(),
                y: 0.75,
                margin_x_px: 80,
            },
            grouping: CaptionGroupingSpec {
                max_words: 4,
                max_chars_per_line: 24,
                max_lines: 2,
                gap_break_ms: 350,
                min_page_ms: 300,
            },
            animation: CaptionAnimationSpec {
                anim_type: "none".to_string(),
                scale: 1.0,
            },
            uppercase: false,
        },
        "highlight_box" => CaptionPresetSpec {
            font: CaptionFontSpec {
                family: "Montserrat".to_string(),
                weight: 800,
                size_px: 84,
            },
            colors: CaptionColorsSpec {
                text: "#FFFFFF".to_string(),
                active: "#FF3B30".to_string(),
                outline: "#000000".to_string(),
                shadow: "#000000CC".to_string(),
            },
            outline_px: 6,
            shadow_px: 3,
            position: CaptionPositionSpec {
                align: "bottom_center".to_string(),
                y: 0.70,
                margin_x_px: 60,
            },
            grouping: CaptionGroupingSpec {
                max_words: 3,
                max_chars_per_line: 18,
                max_lines: 2,
                gap_break_ms: 300,
                min_page_ms: 250,
            },
            animation: CaptionAnimationSpec {
                anim_type: "pop".to_string(),
                scale: 1.10,
            },
            uppercase: true,
        },
        "minimal_sub" => CaptionPresetSpec {
            font: CaptionFontSpec {
                family: "Geist".to_string(),
                weight: 700,
                size_px: 72,
            },
            colors: CaptionColorsSpec {
                text: "#F8FAFC".to_string(),
                active: "#38BDF8".to_string(),
                outline: "#020617".to_string(),
                shadow: "#00000080".to_string(),
            },
            outline_px: 4,
            shadow_px: 2,
            position: CaptionPositionSpec {
                align: "bottom_center".to_string(),
                y: 0.76,
                margin_x_px: 70,
            },
            grouping: CaptionGroupingSpec {
                max_words: 4,
                max_chars_per_line: 22,
                max_lines: 2,
                gap_break_ms: 320,
                min_page_ms: 250,
            },
            animation: CaptionAnimationSpec {
                anim_type: "none".to_string(),
                scale: 1.0,
            },
            uppercase: false,
        },
        _ => CaptionPresetSpec::default(), // futuristic default
    }
}

/// FR-63: Pengelompokan halaman caption sesuai 6 aturan di PRD Section 16.1 (fungsi murni).
pub fn group_caption_pages(
    source_words: &[TranscriptWord],
    clip_start_s: f64,
    clip_end_s: f64,
    preset: &CaptionPresetSpec,
    edit_spec: Option<&CaptionEditSpec>,
) -> Vec<CaptionPage> {
    if clip_end_s <= clip_start_s {
        return Vec::new();
    }

    // Ambil overrides dan pengaturan klip
    let empty_overrides = Vec::new();
    let overrides = edit_spec
        .map(|e| &e.overrides)
        .unwrap_or(&empty_overrides);

    let max_words = edit_spec
        .and_then(|e| e.words_per_page)
        .unwrap_or(preset.grouping.max_words)
        .max(1);

    let is_uppercase = edit_spec
        .and_then(|e| e.uppercase)
        .unwrap_or(preset.uppercase);

    let gap_break_s = (preset.grouping.gap_break_ms as f64) / 1000.0;
    let min_page_s = (preset.grouping.min_page_ms as f64) / 1000.0;
    let max_chars = preset.grouping.max_chars_per_line * preset.grouping.max_lines;

    // Aturan 1: Filter kata yang berada di rentang klip, potong batas, dan buat waktu relatif terhadap clip_start_s
    let mut filtered_words = Vec::new();

    for w in source_words {
        if w.end_s > clip_start_s && w.start_s < clip_end_s {
            let rel_start = (w.start_s.max(clip_start_s) - clip_start_s).max(0.0);
            let rel_end = (w.end_s.min(clip_end_s) - clip_start_s).max(0.0);

            filtered_words.push(TranscriptWord {
                idx: w.idx,
                start_s: rel_start,
                end_s: rel_end,
                word: w.word.clone(),
                interpolated: w.interpolated,
            });
        }
    }

    // Aturan 2: Terapkan overrides (edit, hapus, sisip)
    let mut processed_words: Vec<CaptionWord> = Vec::new();

    for w in filtered_words {
        // Cek apakah kata ini dihapus atau diubah
        let mut deleted = false;
        let mut final_text = w.word.trim().to_string();

        for ov in overrides {
            if ov.idx == Some(w.idx) {
                if ov.delete == Some(true) {
                    deleted = true;
                    break;
                }
                if let Some(txt) = &ov.text {
                    final_text = txt.trim().to_string();
                }
            }
        }

        if deleted {
            continue;
        }

        if is_uppercase {
            final_text = final_text.to_uppercase();
        }

        processed_words.push(CaptionWord {
            idx: w.idx,
            start_s: w.start_s,
            end_s: w.end_s,
            text: final_text,
            interpolated: w.interpolated,
        });

        // Cek apakah ada sisipan setelah idx ini (after_idx)
        for ov in overrides {
            if ov.after_idx == Some(w.idx)
                && let Some(ins_text) = &ov.text {
                    let mut text = ins_text.trim().to_string();
                    if is_uppercase {
                        text = text.to_uppercase();
                    }
                    let mid_time = (w.start_s + w.end_s) / 2.0;
                    processed_words.push(CaptionWord {
                        idx: -1, // tanda kata sisipan baru
                        start_s: mid_time,
                        end_s: w.end_s,
                        text,
                        interpolated: true,
                    });
                }
        }
    }

    if processed_words.is_empty() {
        return Vec::new();
    }

    // Aturan 3: Interpolasi kata tanpa waktu valid (start_s >= end_s atau durasi 0)
    for i in 0..processed_words.len() {
        if processed_words[i].end_s <= processed_words[i].start_s {
            processed_words[i].interpolated = true;
            let prev_end = if i > 0 {
                processed_words[i - 1].end_s
            } else {
                0.0
            };
            let next_start = if i + 1 < processed_words.len() && processed_words[i + 1].start_s > prev_end {
                processed_words[i + 1].start_s
            } else {
                prev_end + 0.35
            };

            processed_words[i].start_s = prev_end;
            processed_words[i].end_s = next_start.max(prev_end + 0.20);
        }
    }

    // Aturan 4 & 5: Pengelompokan ke dalam halaman-halaman (CaptionPage)
    let mut pages = Vec::new();
    let mut current_page_words: Vec<CaptionWord> = Vec::new();

    let flush_page = |words: Vec<CaptionWord>, page_id: usize, next_page_start: Option<f64>| -> Option<CaptionPage> {
        if words.is_empty() {
            return None;
        }

        let p_start = words.first().map(|w| w.start_s).unwrap_or(0.0);
        let mut p_end = words.last().map(|w| w.end_s + 0.08).unwrap_or(p_start + min_page_s);

        // Batasi halaman agar tidak melebihi awal halaman berikutnya
        if let Some(next_start) = next_page_start {
            p_end = p_end.min(next_start);
        }

        // Pastikan durasi minimal min_page_s
        if p_end < p_start + min_page_s {
            p_end = p_start + min_page_s;
            if let Some(next_start) = next_page_start {
                p_end = p_end.min(next_start);
            }
        }

        let page_text = words
            .iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");

        Some(CaptionPage {
            id: page_id,
            start_s: p_start,
            end_s: p_end,
            words,
            text: page_text,
        })
    };

    let count = processed_words.len();
    for i in 0..count {
        let word = processed_words[i].clone();
        current_page_words.push(word);

        let mut break_page = false;

        // Kondisi A: Jumlah kata mencapai max_words
        if current_page_words.len() >= max_words {
            break_page = true;
        }

        // Kondisi B: Total karakter melebihi batas baris
        let current_chars: usize = current_page_words.iter().map(|w| w.text.len() + 1).sum();
        if current_chars >= max_chars {
            break_page = true;
        }

        // Kondisi C: Jeda waktu ke kata berikutnya mencapai gap_break_ms
        if i + 1 < count {
            let next_word = &processed_words[i + 1];
            if next_word.start_s - current_page_words.last().unwrap().end_s >= gap_break_s {
                break_page = true;
            }
        }

        // Kondisi D: Tanda baca akhir kalimat (., !, ?)
        let last_word_text = &current_page_words.last().unwrap().text;
        if last_word_text.ends_with('.')
            || last_word_text.ends_with('!')
            || last_word_text.ends_with('?')
        {
            break_page = true;
        }

        if break_page || i == count - 1 {
            let next_start = if i + 1 < count {
                Some(processed_words[i + 1].start_s)
            } else {
                None
            };

            let page_id = pages.len() + 1;
            if let Some(page) = flush_page(std::mem::take(&mut current_page_words), page_id, next_start) {
                pages.push(page);
            }
        }
    }

    pages
}

/// Ambil info (camera, typography, family, why) dari beat yang aktif pada waktu `time_s`
fn get_active_beat_info(
    motion_spec: Option<&serde_json::Value>,
    time_s: f64,
) -> (String, String, String, String) {
    let Some(beats) = motion_spec.and_then(|m| m.get("beats")).and_then(|b| b.as_array()) else {
        return ("CAM_STATIC_FULL".to_string(), "TYPO_PILL_KARAOKE".to_string(), String::new(), String::new());
    };
    let time_ms = (time_s * 1000.0) as i64;
    let n = beats.len();
    for (i, b) in beats.iter().enumerate() {
        let mut s = b.get("start_ms").and_then(|v| v.as_i64()).unwrap_or(0);
        let mut e = b.get("end_ms").and_then(|v| v.as_i64()).unwrap_or(0);
        if s == 0 && e == 0 && n > 0 {
            // Estimasi fallback pembagian beat jika start_ms belum terisi
            s = (i as i64) * 6000;
            e = ((i + 1) as i64) * 6000;
        }
        if time_ms >= s && time_ms <= e {
            let cam = b.get("camera").and_then(|v| v.as_str()).unwrap_or("CAM_STATIC_FULL");
            let typo = b.get("typography").and_then(|v| v.as_str()).unwrap_or("TYPO_PILL_KARAOKE");
            let family = b.get("family").and_then(|v| v.as_str()).unwrap_or("");
            let why = b.get("why").and_then(|v| v.as_str()).unwrap_or("");
            return (cam.to_string(), typo.to_string(), family.to_string(), why.to_string());
        }
    }
    ("CAM_STATIC_FULL".to_string(), "TYPO_PILL_KARAOKE".to_string(), String::new(), String::new())
}

#[allow(dead_code)]
fn get_beat_typography(motion_spec: Option<&serde_json::Value>, time_s: f64) -> Option<String> {
    Some(get_active_beat_info(motion_spec, time_s).1)
}

/// FR-64: Pembuatan file ASS dengan satu event Dialogue per kata aktif
pub fn generate_ass(
    pages: &[CaptionPage],
    preset: &CaptionPresetSpec,
    edit_spec: Option<&CaptionEditSpec>,
    res_x: u32,
    res_y: u32,
    fonts_dir: Option<&str>,
) -> String {
    generate_ass_with_motion(pages, preset, edit_spec, res_x, res_y, fonts_dir, None)
}

/// Overlay teks buatan pengguna dari editor (`edit_spec.text_overlays`).
/// x/y = titik tengah 0..1, `size` = ukuran font pada kanvas referensi lebar 360px.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UserTextOverlay {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub start_ms: u64,
    #[serde(default)]
    pub end_ms: u64,
    #[serde(default = "default_overlay_x")]
    pub x: f64,
    #[serde(default = "default_overlay_y")]
    pub y: f64,
    #[serde(default = "default_overlay_size")]
    pub size: f64,
    #[serde(default)]
    pub color: String,
    #[serde(default = "default_overlay_template")]
    pub template: String,
    #[serde(default = "default_overlay_anim")]
    pub anim: String,
    #[serde(default)]
    pub font: String,
}

fn default_overlay_x() -> f64 {
    0.5
}
fn default_overlay_y() -> f64 {
    0.45
}
fn default_overlay_size() -> f64 {
    18.0
}
fn default_overlay_template() -> String {
    "plain".to_string()
}
fn default_overlay_anim() -> String {
    "pop".to_string()
}

/// Ambil `text_overlays` dari edit_spec mentah klip.
pub fn parse_user_overlays(edit_spec: &serde_json::Value) -> Vec<UserTextOverlay> {
    edit_spec
        .get("text_overlays")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|o| serde_json::from_value::<UserTextOverlay>(o.clone()).ok())
                .filter(|o| !o.text.trim().is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn user_overlay_events(overlays: &[UserTextOverlay], res_x: u32, res_y: u32) -> String {
    let mut out = String::new();
    for o in overlays {
        let start = o.start_ms;
        let end = if o.end_ms > start { o.end_ms } else { start + 3000 };
        let size = (o.size * res_x as f64 / 360.0).clamp(12.0, 260.0);
        let x = o.x.clamp(0.0, 1.0) * res_x as f64;
        let y = o.y.clamp(0.0, 1.0) * res_y as f64;
        let tpl = o.template.as_str();
        let custom_color = (!o.color.trim().is_empty()).then(|| o.color.trim().to_string());
        let (style, font, bold, italic, fg, outline, box_color, upper) = match tpl {
            "blocky_fill" => ("UBox", "Montserrat Black", 0, 0, "#111111", 0.0, Some("#FFE600"), true),
            "netflix" => ("UBox", "Montserrat Black", 0, 0, "#FFFFFF", 0.0, Some("#E50914"), true),
            "news" => ("UBox", "Montserrat", 1, 0, "#FFFFFF", 0.0, Some("#1D4ED8"), false),
            "classy" | "classy_2" => ("MG", "Playfair Display", 0, 1, "#FFFFFF", 0.0, None, false),
            "meme_style" | "meme_barat" => ("MG", "Impact", 0, 0, "#FFFFFF", size * 0.09, None, true),
            _ => ("MG", "Montserrat ExtraBold", 0, 0, "#FFFFFF", size * 0.07, None, false),
        };
        let (fg, box_color) = match (&custom_color, box_color) {
            (Some(c), Some(_)) => (fg.to_string(), Some(c.clone())),
            (Some(c), None) => (c.clone(), None),
            (None, b) => (fg.to_string(), b.map(str::to_string)),
        };
        let text = if upper { o.text.to_uppercase() } else { o.text.clone() };
        let text = text.replace('{', "(").replace('}', ")").replace('\n', "\\N");
        let mut tags = format!(
            "\\an5\\q2\\fn{}\\b{}\\i{}\\fs{:.0}\\c{}",
            font,
            bold,
            italic,
            size,
            &rgb_to_ass_color(&fg)
        );
        match &box_color {
            Some(bc) => tags.push_str(&format!("\\3c{}\\bord{:.0}\\shad0", rgb_to_ass_color(bc), size * 0.3)),
            None if outline > 0.0 => tags.push_str(&format!("\\3c&H00000000&\\bord{:.1}\\shad{:.1}", outline, size * 0.04)),
            None => tags.push_str(&format!("\\bord0\\shad{:.1}\\4a&H80&", size * 0.06)),
        }
        let anim = match o.anim.as_str() {
            "pop" => format!("\\pos({x:.0},{y:.0})\\fad(60,120)\\fscx40\\fscy40\\t(0,170,0.5,\\fscx110\\fscy110)\\t(170,280,\\fscx100\\fscy100)"),
            "fade" => format!("\\pos({x:.0},{y:.0})\\fad(280,200)"),
            "slide_up" => format!("\\move({x:.0},{:.0},{x:.0},{y:.0},0,280)\\fad(200,150)", y + size * 1.2),
            _ => format!("\\pos({x:.0},{y:.0})"),
        };
        out.push_str(&format!(
            "Dialogue: 12,{},{},{},,0,0,0,,{{{}{}}}{}\n",
            format_ass_time(start as f64 / 1000.0),
            format_ass_time(end as f64 / 1000.0),
            style,
            tags,
            anim,
            text
        ));
    }
    out
}

/// Pembuatan file ASS dengan koreografi motion dari motion_spec (scene dibangun otomatis).
#[allow(clippy::too_many_arguments)]
pub fn generate_ass_with_motion(
    pages: &[CaptionPage],
    preset: &CaptionPresetSpec,
    edit_spec: Option<&CaptionEditSpec>,
    res_x: u32,
    res_y: u32,
    fonts_dir: Option<&str>,
    motion_spec: Option<&serde_json::Value>,
) -> String {
    let words = crate::motion_scene::words_from_pages(pages);
    let scene = motion_spec
        .and_then(|m| crate::motion_scene::resolve_motion_spec(m, &words))
        .map(|plan| crate::motion_scene::build_motion_scene(&plan, res_x, res_y, &words));
    generate_ass_full(
        pages,
        preset,
        edit_spec,
        res_x,
        res_y,
        fonts_dir,
        motion_spec,
        scene.as_ref(),
        &[],
        &crate::text_layout::TextLayout::default(),
    )
}

/// ASS khusus caption lockup untuk layer di belakang subjek (`typography.caption_behind`).
/// Waktu tetap relatif awal klip (sama main ASS); `apply_behind_layers` menggeser ke timeline file.
#[allow(clippy::too_many_arguments)]
pub fn generate_caption_behind_ass(
    pages: &[CaptionPage],
    motion_spec: Option<&serde_json::Value>,
    scene: Option<&crate::motion_scene::MotionScene>,
    layout: &crate::text_layout::TextLayout,
    res_x: u32,
    res_y: u32,
) -> Option<String> {
    let style = crate::caption_lockup::lockup_style(motion_spec)?;
    let is_quote_card = style.typography.mode == "kinetic_lockups"
        || style.typography.layout == "kinetic_lockups"
        || style.typography.text_anim == "quote_card";
    if !style.typography.caption_behind && !is_quote_card {
        return None;
    }
    let mut hits = motion_spec.map(crate::transform::hit_ranges).unwrap_or_default();
    if style.typography.hook_title {
        hits.extend(motion_spec.and_then(crate::caption_lockup::hook_range));
    }
    let chosen = crate::caption_lockup::emphasis_words(motion_spec);
    let muted = |mid_s: f64| scene.is_some_and(|s| s.caption_muted_at((mid_s * 1000.0) as u32));
    let events = if is_quote_card {
        crate::caption_quote_card::events_with_face(
            pages,
            &style,
            &chosen,
            res_x,
            res_y,
            layout.face_cx,
            &layout.face_samples,
            &layout.camera_cuts,
            muted,
        )
    } else if style.typography.layout == "editorial_red" || style.typography.text_anim == "jude_red" {
        crate::caption_editorial_red::events(pages, &style, &chosen, res_x, res_y, layout.face_cx, muted)
    } else if style.typography.layout == "seamless_crimson" || style.typography.text_anim == "crimson_blur" {
        let grid_ranges = layout.grid_ranges();
        crate::caption_seamless_crimson::events(pages, &style, &chosen, &grid_ranges, res_x, res_y, muted)
    } else if style.typography.layout == "malaka_card" || style.typography.text_anim == "malaka_editorial" {
        crate::caption_malaka_card::events(pages, &style, &chosen, res_x, res_y, layout.face_cx, muted)
    } else if matches!(style.typography.layout.as_str(), "crimson_cinema_card" | "crimson_cinema_full")
        || style.typography.text_anim == "crimson_cinema"
    {
        crate::caption_crimson_cinema::events(pages, &style, &chosen, res_x, res_y, layout.face_cx, muted)
    } else if style.typography.layout == "build" {
        let cards = motion_spec.map(crate::transform::card_ranges).unwrap_or_default();
        let crossfade = if style.uses_calm_text_motion() {
            crate::caption_build::CALM_CROSSFADE_S
        } else {
            0.0
        };
        let stanzas = if style.uses_calm_text_motion() {
            crate::caption_build::plan_stanzas_calm(pages, &hits, &cards, &layout.broll, muted, crossfade)
        } else {
            crate::caption_build::plan_stanzas(pages, &hits, &cards, &layout.broll, muted, crossfade)
        };
        let custom = layout.custom_caption(res_x, res_y);
        crate::caption_build::events_with_face(
            &stanzas,
            &style,
            &chosen,
            res_x,
            res_y,
            custom,
            layout.face_cx,
            &layout.face_samples,
        )
    } else {
        let place = |mid_s: f64| layout.caption_placement(&style, res_x, res_y, mid_s);
        crate::caption_lockup::events(pages, &style, &chosen, &hits, res_x, res_y, place, muted)
    };
    if events.trim().is_empty() {
        return None;
    }
    let mut ass = String::new();
    ass.push_str("[Script Info]\nScriptType: v4.00+\n");
    ass.push_str(&format!("PlayResX: {res_x}\nPlayResY: {res_y}\n"));
    ass.push_str("WrapStyle: 2\nScaledBorderAndShadow: yes\n\n");
    ass.push_str("[V4+ Styles]\n");
    ass.push_str("Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n");
    ass.push_str(&crate::caption_lockup::styles(&style.typography, res_x, res_y));
    ass.push_str("\n[Events]\n");
    ass.push_str("Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n");
    ass.push_str(&events);
    if is_quote_card && !style.typography.caption_behind {
        return crate::caption_quote_card::split_quote_card_layers(&ass)
            .map(|(_, _, behind)| behind)
            .filter(|b| !b.trim().is_empty());
    }
    Some(ass)
}

/// Pembuatan file ASS lengkap: motion graphics dari scene, caption karaoke, dan overlay pengguna.
#[allow(clippy::too_many_arguments)]
pub fn generate_ass_full(
    pages: &[CaptionPage],
    preset: &CaptionPresetSpec,
    edit_spec: Option<&CaptionEditSpec>,
    res_x: u32,
    res_y: u32,
    fonts_dir: Option<&str>,
    motion_spec: Option<&serde_json::Value>,
    scene: Option<&crate::motion_scene::MotionScene>,
    user_overlays: &[UserTextOverlay],
    layout: &crate::text_layout::TextLayout,
) -> String {
    let styled = crate::caption_lockup::karaoke_override(preset, edit_spec, motion_spec);
    let (preset, edit_spec) = match &styled {
        Some((p, e)) => (p, Some(e)),
        None => (preset, edit_spec),
    };
    let active_color_hex = edit_spec
        .and_then(|e| e.active_word_color.as_deref())
        .unwrap_or(&preset.colors.active);
    let active_color_ass = rgb_to_ass_color(active_color_hex);

    let text_color_ass = rgb_to_ass_color(&preset.colors.text);
    let outline_color_ass = rgb_to_ass_color(&preset.colors.outline);
    let shadow_color_ass = rgb_to_ass_color(&preset.colors.shadow);

    let pos_y = edit_spec
        .and_then(|e| e.position_y)
        .unwrap_or(preset.position.y);
    let margin_v = ((1.0 - pos_y.clamp(0.1, 0.95)) * (res_y as f64)).round() as u32;
    // Ukuran preset dirancang untuk sisi pendek 1080px
    let k = (res_x.min(res_y) as f64) / 1080.0;
    let cap_size = ((preset.font.size_px as f64) * k).round() as u32;
    let cap_outline = ((preset.outline_px as f64) * k).round().max(1.0) as u32;
    let cap_shadow = ((preset.shadow_px as f64) * k).round() as u32;
    let cap_margin_x = ((preset.position.margin_x_px as f64) * k).round() as u32;

    let anim_type = edit_spec
        .and_then(|e| e.animation.as_deref())
        .unwrap_or(&preset.animation.anim_type);
    let scale_pct = if anim_type == "pop" {
        (preset.animation.scale * 100.0).round() as u32
    } else {
        100
    };

    let (text_color_ass, active_color_ass) = match motion_spec
        .and_then(|m| m.get("canvas_theme"))
        .and_then(|v| v.as_str())
    {
        Some("THEME_NEON_CYBER") => (
            "&H00FFFFFF&".to_string(),
            "&H00FFFF00&".to_string(), // Cyan in BGR
        ),
        Some("THEME_PAPER_DOC") => (
            "&H001A1A1A&".to_string(), // Dark ink charcoal
            "&H000677D9&".to_string(), // Warm amber in BGR
        ),
        Some("THEME_WARM_EDITORIAL") => (
            "&H00F0F5F5&".to_string(), // Cream
            "&H000C58EA&".to_string(), // Terracotta orange in BGR
        ),
        Some("THEME_MINIMAL_DARK") => (
            "&H00FFFFFF&".to_string(),
            "&H0015CCFA&".to_string(), // Yellow in BGR
        ),
        _ => (text_color_ass, active_color_ass),
    };

    let mut ass = String::new();

    // Script Info
    ass.push_str("[Script Info]\n");
    ass.push_str("Title: ClipForge Auto Captions\n");
    ass.push_str("ScriptType: v4.00+\n");
    ass.push_str(&format!("PlayResX: {}\n", res_x));
    ass.push_str(&format!("PlayResY: {}\n", res_y));
    ass.push_str("ScaledBorderAndShadow: yes\n");
    if let Some(fdir) = fonts_dir {
        ass.push_str(&format!("; FontsDir: {}\n", fdir));
    }
    ass.push('\n');

    // V4+ Styles
    ass.push_str("[V4+ Styles]\n");
    ass.push_str("Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n");

    // 1. Style standar karaoke
    ass.push_str(&format!(
        "Style: Cap,{},{},{},{},{},{},-1,0,0,0,100,100,0,0,1,{},{},2,{},{},{},1\n",
        preset.font.family,
        cap_size,
        text_color_ass,
        text_color_ass,
        outline_color_ass,
        shadow_color_ass,
        cap_outline,
        cap_shadow,
        cap_margin_x,
        cap_margin_x,
        margin_v
    ));

    // 2. Style Kinetic Typography (plan legacy v1/v2)
    let kin = |v: f64| (v * k).round() as u32;
    ass.push_str(&format!(
        "Style: KineticBold,Montserrat Black,{},{},{},&H00000000&,&H80000000&,0,0,0,0,100,100,0,0,1,{},{},5,{},{},{},1\n",
        kin(96.0), text_color_ass, active_color_ass, kin(6.0), kin(4.0), kin(60.0), kin(60.0), kin(60.0)
    ));
    ass.push_str(&format!(
        "Style: KineticSerif,Playfair Display,{},{},{},&H00000000&,&H80000000&,0,-1,0,0,100,100,0,0,1,{},{},5,{},{},{},1\n",
        kin(104.0), active_color_ass, text_color_ass, kin(6.0), kin(4.0), kin(60.0), kin(60.0), kin(60.0)
    ));

    // 3. Style motion graphics & overlay pengguna (semua properti di-override per event)
    ass.push_str(crate::motion_ass::MG_STYLE);
    ass.push_str(
        "Style: UBox,Montserrat Black,48,&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H00000000&,0,0,0,0,100,100,0,0,3,10,0,5,0,0,0,1\n",
    );
    let lockup = crate::caption_lockup::lockup_style(motion_spec);
    if let Some(style) = &lockup {
        ass.push_str(&crate::caption_lockup::styles(&style.typography, res_x, res_y));
    }
    let mut hits = motion_spec.map(crate::transform::hit_ranges).unwrap_or_default();
    if !hits.is_empty() {
        ass.push_str(&crate::caption_lockup::hit_styles(res_x, res_y));
    }
    let hook = lockup
        .as_ref()
        .filter(|s| s.typography.hook_title)
        .and_then(|_| motion_spec.and_then(crate::caption_lockup::hook_range));
    hits.extend(hook);
    ass.push('\n');

    // Events
    ass.push_str("[Events]\n");
    ass.push_str("Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n");

    if let Some(scene) = scene {
        ass.push_str(&crate::motion_ass::scene_events(scene));
    }
    ass.push_str(&crate::caption_lockup::hit_events(motion_spec, res_x, res_y));

    if let Some(style) = &lockup {
        let hook_place = layout.hook_placement(style, res_x, res_y);
        ass.push_str(&crate::caption_lockup::hook_events(motion_spec, style, res_x, res_y, hook_place));
        // caption_behind: lockup dibakar di layer ASS terpisah di belakang person-matte
        // (sama pola hook_behind) — jangan burn di video orang.
        if !style.typography.caption_behind {
            let chosen = crate::caption_lockup::emphasis_words(motion_spec);
            let muted = |mid_s: f64| scene.is_some_and(|s| s.caption_muted_at((mid_s * 1000.0) as u32));
            if style.typography.mode == "kinetic_lockups"
                || style.typography.layout == "kinetic_lockups"
                || style.typography.text_anim == "quote_card"
            {
                ass.push_str(&crate::caption_quote_card::events_with_face(
                    pages,
                    style,
                    &chosen,
                    res_x,
                    res_y,
                    layout.face_cx,
                    &layout.face_samples,
                    &layout.camera_cuts,
                    muted,
                ));
            } else if style.typography.layout == "editorial_red" || style.typography.text_anim == "jude_red" {
                ass.push_str(&crate::caption_editorial_red::events(
                    pages,
                    style,
                    &chosen,
                    res_x,
                    res_y,
                    layout.face_cx,
                    muted,
                ));
            } else if style.typography.layout == "seamless_crimson" || style.typography.text_anim == "crimson_blur" {
                let grid_ranges = layout.grid_ranges();
                ass.push_str(&crate::caption_seamless_crimson::events(
                    pages,
                    style,
                    &chosen,
                    &grid_ranges,
                    res_x,
                    res_y,
                    muted,
                ));
            } else if style.typography.layout == "malaka_card" || style.typography.text_anim == "malaka_editorial" {
                ass.push_str(&crate::caption_malaka_card::events(
                    pages,
                    style,
                    &chosen,
                    res_x,
                    res_y,
                    layout.face_cx,
                    muted,
                ));
            } else if matches!(style.typography.layout.as_str(), "crimson_cinema_card" | "crimson_cinema_full")
                || style.typography.text_anim == "crimson_cinema"
            {
                ass.push_str(&crate::caption_crimson_cinema::events(
                    pages,
                    style,
                    &chosen,
                    res_x,
                    res_y,
                    layout.face_cx,
                    muted,
                ));
            } else if style.typography.layout == "build" {
                let cards = motion_spec.map(crate::transform::card_ranges).unwrap_or_default();
                let crossfade = if style.uses_calm_text_motion() {
                    crate::caption_build::CALM_CROSSFADE_S
                } else {
                    0.0
                };
                let stanzas = if style.uses_calm_text_motion() {
                    crate::caption_build::plan_stanzas_calm(pages, &hits, &cards, &layout.broll, muted, crossfade)
                } else {
                    crate::caption_build::plan_stanzas(pages, &hits, &cards, &layout.broll, muted, crossfade)
                };
                let custom = layout.custom_caption(res_x, res_y);
                ass.push_str(&crate::caption_build::events_with_face(
                    &stanzas,
                    style,
                    &chosen,
                    res_x,
                    res_y,
                    custom,
                    layout.face_cx,
                    &layout.face_samples,
                ));
            } else {
                let place = |mid_s: f64| layout.caption_placement(style, res_x, res_y, mid_s);
                ass.push_str(&crate::caption_lockup::events(pages, style, &chosen, &hits, res_x, res_y, place, muted));
            }
        }
        ass.push_str(&user_overlay_events(user_overlays, res_x, res_y));
        return ass;
    }

    for page in pages.iter() {
        if page.words.is_empty() {
            continue;
        }

        let mid_page_s = (page.start_s + page.end_s) / 2.0;
        if scene.is_some_and(|s| s.caption_muted_at((mid_page_s * 1000.0) as u32))
            || hits.iter().any(|(a, b)| mid_page_s >= *a && mid_page_s <= *b)
        {
            continue;
        }
        let (_beat_cam, beat_typo, beat_family, _beat_why) = get_active_beat_info(motion_spec, mid_page_s);
        let page_end_str = format_ass_time(page.end_s);

        // Kinetic slam hanya untuk plan legacy (tanpa family) yang memintanya eksplisit
        let is_kinetic_slam = beat_family.is_empty()
            && (beat_typo == "TYPO_KINETIC_SLAM"
                || beat_typo == "TYPO_STICKER_WORD"
                || beat_typo.contains("STAIRCASE")
                || beat_typo.contains("SLAM"));

        // Kinetic slam legacy: kata menumpuk bergaya poster, posisi relatif resolusi
        if is_kinetic_slam {
            let sx = res_x as f64 / 1080.0;
            let sy = res_y as f64 / 1920.0;
            let puzzle_slots: &[(f64, f64, f64, &str)] = &[
                (440.0, 1110.0, 68.0, "KineticBold"),
                (450.0, 1185.0, 76.0, "KineticBold"),
                (630.0, 1180.0, 106.0, "KineticSerif"),
                (520.0, 1265.0, 86.0, "KineticBold"),
            ];

            for (w_i, w) in page.words.iter().enumerate() {
                let word_start_str = format_ass_time(w.start_s);
                let (x_pos, y_pos, fs, style_name) = puzzle_slots[w_i % puzzle_slots.len()];

                ass.push_str(&format!(
                    "Dialogue: 10,{},{},{},,0,0,0,,{{\\an5\\pos({:.0},{:.0})\\fs{:.0}\\fscx75\\fscy75\\t(0,100,\\fscx110\\fscy110)\\t(100,160,\\fscx100\\fscy100)}}{}\n",
                    word_start_str, page_end_str, style_name, x_pos * sx, y_pos * sy, fs * k, w.text
                ));
            }
            continue;
        }

        // Karaoke: kata aktif berganti warna dan "pop" (membesar lalu menetap)
        let settle_pct = (100 + scale_pct) / 2;
        for (active_idx, active_word) in page.words.iter().enumerate() {
            let start_str = format_ass_time(active_word.start_s);
            let end_str = format_ass_time(active_word.end_s);

            let mut line_text = String::new();
            if active_idx == 0 && motion_spec.is_some() {
                line_text.push_str("{\\fad(70,0)}");
            }
            for (w_i, w) in page.words.iter().enumerate() {
                if w_i > 0 {
                    line_text.push(' ');
                }
                if w_i == active_idx {
                    if scale_pct > 100 {
                        line_text.push_str(&format!(
                            "{{\\c{}\\fscx100\\fscy100\\t(0,90,\\fscx{}\\fscy{})\\t(90,180,\\fscx{}\\fscy{})}}{}{{\\r}}",
                            active_color_ass, scale_pct, scale_pct, settle_pct, settle_pct, w.text
                        ));
                    } else {
                        line_text.push_str(&format!("{{\\c{}}}{}{{\\r}}", active_color_ass, w.text));
                    }
                } else {
                    line_text.push_str(&w.text);
                }
            }

            ass.push_str(&format!(
                "Dialogue: 10,{},{},Cap,,0,0,0,,{}\n",
                start_str, end_str, line_text
            ));
        }
    }

    ass.push_str(&user_overlay_events(user_overlays, res_x, res_y));

    ass
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rgb_to_ass_color_conversion() {
        assert_eq!(rgb_to_ass_color("#FFE600"), "&H0000E6FF&");
        assert_eq!(rgb_to_ass_color("#FFFFFF"), "&H00FFFFFF&");
        assert_eq!(rgb_to_ass_color("#000000"), "&H00000000&");
        // PRD C1: Alfa terbalik: #000000B3 menjadi &H4C000000&
        assert_eq!(rgb_to_ass_color("#000000B3"), "&H4C000000&");
    }

    #[test]
    fn test_format_ass_time() {
        assert_eq!(format_ass_time(0.0), "0:00:00.00");
        assert_eq!(format_ass_time(1.25), "0:00:01.25");
        assert_eq!(format_ass_time(65.345), "0:01:05.35");
    }

    #[test]
    fn test_group_caption_pages_and_overrides() {
        let sample_words = vec![
            TranscriptWord { idx: 1, start_s: 10.0, end_s: 10.5, word: "Halo".to_string(), interpolated: false },
            TranscriptWord { idx: 2, start_s: 10.6, end_s: 11.2, word: "semuanya".to_string(), interpolated: false },
            TranscriptWord { idx: 3, start_s: 11.3, end_s: 11.9, word: "kembali".to_string(), interpolated: false },
            TranscriptWord { idx: 4, start_s: 12.0, end_s: 12.8, word: "lagi.".to_string(), interpolated: false },
            TranscriptWord { idx: 5, start_s: 14.5, end_s: 15.0, word: "Hari".to_string(), interpolated: false },
            TranscriptWord { idx: 6, start_s: 15.1, end_s: 15.7, word: "ini".to_string(), interpolated: false },
        ];

        let preset = get_builtin_preset("futuristic");

        // Override: ubah 'semuanya' -> 'kawan', hapus 'kembali'
        let edit_spec = CaptionEditSpec {
            preset: Some("futuristic".to_string()),
            words_per_page: Some(3),
            uppercase: Some(true),
            overrides: vec![
                CaptionOverride { idx: Some(2), text: Some("kawan".to_string()), delete: None, after_idx: None },
                CaptionOverride { idx: Some(3), text: None, delete: Some(true), after_idx: None },
            ],
            ..Default::default()
        };

        let pages = group_caption_pages(&sample_words, 10.0, 20.0, &preset, Some(&edit_spec));

        assert!(!pages.is_empty());
        // Halaman pertama berisi HALO, KAWAN (karena kembali dihapus dan jeda ke LAGI. > 300ms, memicu break page sesuai Aturan 4)
        assert_eq!(pages[0].words[0].text, "HALO");
        assert_eq!(pages[0].words[1].text, "KAWAN");
        assert_eq!(pages[1].words[0].text, "LAGI.");
        // Waktu relatif harus dimulai dari 0.0
        assert_eq!(pages[0].words[0].start_s, 0.0);
    }

    #[test]
    fn test_golden_ass_generation() {
        let sample_words = vec![
            TranscriptWord { idx: 1, start_s: 0.2, end_s: 0.5, word: "INI".to_string(), interpolated: false },
            TranscriptWord { idx: 2, start_s: 0.6, end_s: 0.9, word: "CARA".to_string(), interpolated: false },
            TranscriptWord { idx: 3, start_s: 1.0, end_s: 1.4, word: "KAYA".to_string(), interpolated: false },
        ];

        let preset = get_builtin_preset("futuristic");
        let pages = group_caption_pages(&sample_words, 0.0, 5.0, &preset, None);
        let ass = generate_ass(&pages, &preset, None, 1080, 1920, None);

        assert!(ass.contains("[Script Info]"));
        assert!(ass.contains("PlayResX: 1080"));
        assert!(ass.contains("PlayResY: 1920"));
        assert!(ass.contains("Style: Cap,Montserrat,88"));
        assert!(ass.contains("Dialogue: 10,0:00:00.20,0:00:00.50,Cap,,0,0,0,,{\\c&H0000E6FF&\\fscx100\\fscy100\\t(0,90,\\fscx112\\fscy112)\\t(90,180,\\fscx106\\fscy106)}INI{\\r} CARA KAYA"));
        assert!(ass.contains("Dialogue: 10,0:00:00.60,0:00:00.90,Cap,,0,0,0,,INI {\\c&H0000E6FF&\\fscx100\\fscy100\\t(0,90,\\fscx112\\fscy112)\\t(90,180,\\fscx106\\fscy106)}CARA{\\r} KAYA"));
    }
    #[test]
    fn test_motion_kinetic_slam_ass_generation() {
        let sample_words = vec![
            TranscriptWord { idx: 1, start_s: 0.1, end_s: 0.4, word: "STOP".to_string(), interpolated: false },
            TranscriptWord { idx: 2, start_s: 0.5, end_s: 0.9, word: "SCROLLING".to_string(), interpolated: false },
        ];

        let preset = get_builtin_preset("futuristic");
        let pages = group_caption_pages(&sample_words, 0.0, 3.0, &preset, None);
        let motion_spec = serde_json::json!({
            "beats": [
                {
                    "beat_id": "beat_001",
                    "start_ms": 0,
                    "end_ms": 3000,
                    "camera": "CAM_PUNCH_IN_SPEAKER",
                    "typography": "TYPO_KINETIC_SLAM"
                }
            ]
        });

        let ass = generate_ass_with_motion(&pages, &preset, None, 1080, 1920, None, Some(&motion_spec));
        assert!(ass.contains("Style: KineticBold,Montserrat Black,96"));
        assert!(ass.contains("Style: KineticSerif,Playfair Display,104"));
        assert!(ass.contains("Dialogue: 10,"));
        assert!(ass.contains(r"\an5\pos("));
        assert!(ass.contains("STOP"));
        assert!(ass.contains("SCROLLING"));
        assert!(!ass.contains("PortraitBrollDuotone"), "nama enum tidak boleh tampil di layar");
    }

    #[test]
    fn motion_plan_layers_replace_hardcoded_badges() {
        let sample_words = vec![
            TranscriptWord { idx: 1, start_s: 0.2, end_s: 0.6, word: "bunga".to_string(), interpolated: false },
            TranscriptWord { idx: 2, start_s: 0.7, end_s: 1.2, word: "majemuk".to_string(), interpolated: false },
            TranscriptWord { idx: 3, start_s: 4.2, end_s: 4.8, word: "rutin".to_string(), interpolated: false },
        ];
        let preset = get_builtin_preset("futuristic");
        let pages = group_caption_pages(&sample_words, 0.0, 8.0, &preset, None);
        let motion_spec = serde_json::json!({
            "schema_version": "motion_plan/3",
            "beats": [
                {
                    "beat_id": "b1", "start_ms": 0, "end_ms": 4000, "family": "icon_hero_zoom",
                    "custom": { "layers": [
                        { "kind": "text", "text": "BUNGA MAJEMUK", "font": "sans_black", "size": 44,
                          "color": "accent", "pos": [0.5, 0.22], "anim_in": "slam", "ease": "out_back", "dur_ms": 350 }
                    ]}
                },
                { "beat_id": "b2", "start_ms": 4000, "end_ms": 8000, "family": "interlude_icon_row" }
            ]
        });
        let ass = generate_ass_with_motion(&pages, &preset, None, 1080, 1920, None, Some(&motion_spec));
        assert!(ass.contains("}BUNGA MAJEMUK"));
        assert!(ass.contains("\\fscx170"), "anim slam dari plan");
        assert!(!ass.contains("STRATEGI INVESTASI"));
        assert!(!ass.contains("PRINSIP PENTING"));
        // Halaman di beat interlude disembunyikan karena kanvas penuh menutupi video
        assert!(!ass.contains("RUTIN"));
    }

    #[test]
    fn user_overlays_are_rendered() {
        let spec = serde_json::json!({ "text_overlays": [
            { "id": "t1", "text": "Hook keren", "start_ms": 500, "end_ms": 2500, "x": 0.5, "y": 0.3, "size": 20, "template": "netflix", "anim": "slide_up" }
        ]});
        let overlays = parse_user_overlays(&spec);
        assert_eq!(overlays.len(), 1);
        let preset = get_builtin_preset("futuristic");
        let ass = generate_ass_full(&[], &preset, None, 1080, 1920, None, None, None, &overlays, &Default::default());
        assert!(ass.contains("UBox"));
        assert!(ass.contains("HOOK KEREN"));
        assert!(ass.contains("\\move(540,"));
    }

    }
