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

/// Pembuatan file ASS yang mendukung koreografi per-beat dan grafis Skia / Rive dari motion_spec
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
        preset.font.size_px,
        text_color_ass,
        text_color_ass,
        outline_color_ass,
        shadow_color_ass,
        preset.outline_px,
        preset.shadow_px,
        preset.position.margin_x_px,
        preset.position.margin_x_px,
        margin_v
    ));

    // 2. Style untuk Stacked Kinetic Typography (Montserrat Bold + Georgia Italic)
    ass.push_str(&format!(
        "Style: KineticBold,Montserrat,96,{},{},&H00000000&,&H80000000&,-1,0,0,0,100,100,0,0,1,6,4,5,60,60,60,1\n",
        text_color_ass, active_color_ass
    ));
    ass.push_str(&format!(
        "Style: KineticSerif,Georgia,104,{},{},&H00000000&,&H80000000&,-1,-1,0,0,100,100,0,0,1,6,4,5,60,60,60,1\n",
        active_color_ass, text_color_ass
    ));

    // 3. Style Highlight Box
    ass.push_str(&format!(
        "Style: BoxCap,{},{},&H00000000&,&H00000000&,{},{},-1,0,0,0,100,100,2,0,3,14,0,2,{},{},{},1\n",
        preset.font.family,
        preset.font.size_px,
        active_color_ass,
        active_color_ass,
        preset.position.margin_x_px,
        preset.position.margin_x_px,
        margin_v
    ));

    // 4. Style tambahan untuk White Interlude & Split-Screen Point Cards (Sesuai Konsep Teuku Habiibi)
    ass.push_str(
        "Style: InterludeBg,Arial,10,&H00F5F2F0&,&H00F5F2F0&,&H00000000&,&H00000000&,0,0,0,0,100,100,0,0,1,0,0,7,0,0,0,1\n",
    );
    ass.push_str(
        "Style: InterludeCard,Arial,10,&H00FFFFFF&,&H00FFFFFF&,&H00D0D5DD&,&H80000000&,0,0,0,0,100,100,0,0,1,4,12,5,0,0,0,1\n",
    );
    ass.push_str(
        "Style: InterludeBlack,Montserrat,64,&H00111111&,&H00111111&,&H00FFFFFF&,&H00FFFFFF&,-1,0,0,0,100,100,0,0,1,0,0,8,40,40,40,1\n",
    );
    ass.push_str(
        "Style: SplitCard,Montserrat,40,&H00111111&,&H00111111&,&H002E1DE1&,&H40000000&,-1,0,0,0,100,100,0,0,3,14,4,5,20,20,20,1\n\n",
    );

    // Events
    ass.push_str("[Events]\n");
    ass.push_str("Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n");


    for (p_idx, page) in pages.iter().enumerate() {
        if page.words.is_empty() {
            continue;
        }

        let mid_page_s = (page.start_s + page.end_s) / 2.0;
        let (_beat_cam, beat_typo, beat_family, _beat_why) = get_active_beat_info(motion_spec, mid_page_s);
        let page_end_str = format_ass_time(page.end_s);

        let is_kinetic_slam = beat_typo == "TYPO_KINETIC_SLAM"
            || beat_typo == "TYPO_STICKER_WORD"
            || beat_family == "duotone_flash_hit"
            || beat_family == "icon_hero_zoom"
            || beat_family == "badge_pills"
            || beat_family == "hand_circle_emphasis"
            || beat_family == "quote_serif_over_blur"
            || beat_typo.contains("STAIRCASE")
            || beat_typo.contains("SLAM")
            || beat_typo.contains("HERO")
            || beat_typo.contains("STACK")
            || beat_typo.contains("CONTRAST")
            || beat_typo.contains("ITALIC")
            || beat_typo.contains("SERIF")
            || beat_typo.contains("NUMBER")
            || beat_typo.contains("ROLL")
            || beat_typo.contains("ANTITHESIS")
            || beat_typo.contains("PULSE")
            || beat_typo.contains("HIGHLIGHT");

        // Top Pill Badge untuk Generative Family
        if !beat_family.is_empty() && (p_idx == 0 || p_idx % 2 == 0) {
            let badge_title = match beat_family.as_str() {
                "icon_hero_zoom" => "[ 📈 FORMULA COMPOUND ]",
                "badge_pills" => "[ 🏷️ STRATEGI INVESTASI ]",
                "hand_circle_emphasis" => "[ ⭕ FAKTA UTAMA ]",
                "quote_serif_over_blur" => "[ “ PRINSIP PENTING ” ]",
                "duotone_flash_hit" => "[ ⚡ PERHATIKAN INI ]",
                "interlude_icon_row" => "[ 01 ── 02 ── 03 ]",
                _ => "[ 💡 TIPS KUNCI ]",
            };
            let p_start = format_ass_time(page.start_s);
            let p_end = format_ass_time(page.end_s);
            ass.push_str(&format!(
                "Dialogue: 4,{},{},KineticBold,,0,0,0,,{{\\an8\\pos(540,260)\\fs48\\c&H00FFFFFF&\\3c&H00000000&\\bord5\\t(0,100,\\fscx108\\fscy108)\\t(100,200,\\fscx100\\fscy100)}}{}\n",
                p_start, p_end, badge_title
            ));
        }

        let w_texts: Vec<String> = page.words.iter().map(|w| w.text.trim_matches(|c: char| !c.is_alphanumeric()).to_uppercase()).filter(|s| !s.is_empty()).collect();
        let (p1, p2, p3) = if w_texts.len() >= 3 {
            (w_texts[0].clone(), w_texts[1].clone(), w_texts[2].clone())
        } else if w_texts.len() == 2 {
            (w_texts[0].clone(), w_texts[1].clone(), "SUKSES".to_string())
        } else if w_texts.len() == 1 {
            (w_texts[0].clone(), "STRATEGI".to_string(), "HASIL".to_string())
        } else {
            ("MODAL".to_string(), "RETURN".to_string(), "HASIL".to_string())
        };

        // ADEGAN A: STUDIO INTERLUDE CANVAS (interlude_icon_row / vignette_title_card)
        if beat_family == "interlude_icon_row" || beat_family == "vignette_title_card" {
            let p_start_str = format_ass_time(page.start_s);
            let p_end_str = format_ass_time(page.end_s);
            // 1. Studio light background
            ass.push_str(&format!(
                "Dialogue: 1,{},{},InterludeBg,,0,0,0,,{{\\an7\\pos(0,0)\\p1}}m 0 0 l 1080 0 l 1080 1920 l 0 1920{{\\p0}}\n",
                p_start_str, p_end_str
            ));
            // 2. White elevated studio card in center (880x1200)
            ass.push_str(&format!(
                "Dialogue: 2,{},{},InterludeCard,,0,0,0,,{{\\an7\\pos(100,360)\\p1}}m 0 0 l 880 0 l 880 1200 l 0 1200{{\\p0}}\n",
                p_start_str, p_end_str
            ));
            // 3. Headline in center top of card
            ass.push_str(&format!(
                "Dialogue: 3,{},{},InterludeBlack,,0,0,0,,{{\\an8\\pos(540,480)\\fs54\\c&H00111111&\\b1}}{}\n",
                p_start_str, p_end_str, page.text
            ));
            // 4. 3 Staggered Icon Pill Badges
            ass.push_str(&format!(
                "Dialogue: 4,{},{},SplitCard,,0,0,0,,{{\\an5\\pos(540,760)\\fs42\\c&H00111111&\\3c&H002E1DE1&\\bord4}}[ 01 | 🎯 {} ]\n",
                p_start_str, p_end_str, p1
            ));
            ass.push_str(&format!(
                "Dialogue: 4,{},{},SplitCard,,0,0,0,,{{\\an5\\pos(540,940)\\fs42\\c&H00111111&\\3c&H002E1DE1&\\bord4}}[ 02 | 📈 {} ]\n",
                p_start_str, p_end_str, p2
            ));
            ass.push_str(&format!(
                "Dialogue: 4,{},{},SplitCard,,0,0,0,,{{\\an5\\pos(540,1120)\\fs42\\c&H00111111&\\3c&H002E1DE1&\\bord4}}[ 03 | 💰 {} ]\n",
                p_start_str, p_end_str, p3
            ));
            continue;
        }

        // ADEGAN B: KHUSUS QUOTE SERIF (quote_serif_over_blur)
        if beat_family == "quote_serif_over_blur" {
            let p_start_str = format_ass_time(page.start_s);
            let p_end_str = format_ass_time(page.end_s);
            // 1. Center card container (860x680)
            ass.push_str(&format!(
                "Dialogue: 2,{},{},InterludeCard,,0,0,0,,{{\\an7\\pos(110,640)\\p1\\c&H00FFFFFF&\\3c&H002E1DE1&\\bord5\\shad12}}m 0 0 l 860 0 l 860 680 l 0 680{{\\p0}}\n",
                p_start_str, p_end_str
            ));
            // 2. Top red badge tag
            ass.push_str(&format!(
                "Dialogue: 3,{},{},KineticBold,,0,0,0,,{{\\an5\\pos(540,730)\\fs36\\c&H00FFFFFF&\\3c&H002E1DE1&\\bord4}}[ “ PRINSIP PENTING ” ]\n",
                p_start_str, p_end_str
            ));
            // 3. Serif italic quotation inside card
            ass.push_str(&format!(
                "Dialogue: 4,{},{},KineticSerif,,0,0,0,,{{\\an5\\pos(540,960)\\fs62\\c&H00111111&\\3c&H00FFFFFF&\\bord2}}“ {} ”\n",
                p_start_str, p_end_str, page.text
            ));
            continue;
        }

        // ADEGAN C: BADGE PILLS (SPLIT-SCREEN / SIDE CARD CASCADE)
        if beat_family == "badge_pills" {
            let p_start_str = format_ass_time(page.start_s);
            let p_end_str = format_ass_time(page.end_s);
            ass.push_str(&format!(
                "Dialogue: 3,{},{},SplitCard,,0,0,0,,{{\\an5\\pos(820,720)\\fs38\\c&H00111111&\\3c&H002E1DE1&\\bord3}}[ 🏷️ {} ]\n",
                p_start_str, p_end_str, p1
            ));
            ass.push_str(&format!(
                "Dialogue: 3,{},{},SplitCard,,0,0,0,,{{\\an5\\pos(820,920)\\fs38\\c&H00111111&\\3c&H002E1DE1&\\bord3}}[ 🏷️ {} ]\n",
                p_start_str, p_end_str, p2
            ));
            ass.push_str(&format!(
                "Dialogue: 3,{},{},SplitCard,,0,0,0,,{{\\an5\\pos(820,1120)\\fs38\\c&H00111111&\\3c&H002E1DE1&\\bord3}}[ 🏷️ {} ]\n",
                p_start_str, p_end_str, p3
            ));
            ass.push_str(&format!(
                "Dialogue: 4,{},{},KineticBold,,0,0,0,,{{\\an5\\pos(580,920)\\fs64\\c&H002E1DE1&}}👈\n",
                p_start_str, p_end_str
            ));
            continue;
        }

        // ADEGAN D: HAND CIRCLE EMPHASIS
        if beat_family == "hand_circle_emphasis" {
            let p_start_str = format_ass_time(page.start_s);
            let p_end_str = format_ass_time(page.end_s);
            // Goresan lingkaran aksen merah melingkari area tengah bawah
            ass.push_str(&format!(
                "Dialogue: 3,{},{},KineticBold,,0,0,0,,{{\\an5\\pos(540,1280)\\p1\\c&H002E1DE1&\\3c&H00000000&\\bord8}}m -220 0 b -220 -60 220 -60 220 0 b 220 60 -220 60 -220 0{{\\p0}}\n",
                p_start_str, p_end_str
            ));
            ass.push_str(&format!(
                "Dialogue: 4,{},{},KineticBold,,0,0,0,,{{\\an5\\pos(540,1160)\\fs52\\c&H002E1DE1&}}👇\n",
                p_start_str, p_end_str
            ));
        }

        // ADEGAN C: PUZZLE KINETIC TYPOGRAPHY DI DALAM KARTU VIDEO (TYPO_KINETIC_SLAM / TYPO_STICKER_WORD)
        if is_kinetic_slam {
            let puzzle_slots: &[(i32, i32, u32, &str)] = &[
                (440, 1110, 68, "KineticBold"),   // Kata 1: kiri atas
                (450, 1185, 76, "KineticBold"),   // Kata 2: kiri tengah
                (630, 1180, 106, "KineticSerif"), // Kata 3: KANAN BESAR (Serif Italic)
                (520, 1265, 86, "KineticBold"),   // Kata 4: tengah bawah
            ];

            for (w_i, w) in page.words.iter().enumerate() {
                let word_start_str = format_ass_time(w.start_s);
                let (x_pos, y_pos, fs, style_name) = puzzle_slots[w_i % puzzle_slots.len()];

                ass.push_str(&format!(
                    "Dialogue: 2,{},{},{},,0,0,0,,{{\\an5\\pos({},{})\\fs{}\\fscx75\\fscy75\\t(0,100,\\fscx110\\fscy110)\\t(100,160,\\fscx100\\fscy100)}}{}\n",
                    word_start_str, page_end_str, style_name, x_pos, y_pos, fs, w.text
                ));
            }
            continue;
        }

        // ADEGAN D: SUBTITLE KARAOKE KUNING DI DALAM KARTU (TYPO_PILL_KARAOKE / default)
        for (active_idx, active_word) in page.words.iter().enumerate() {
            let start_str = format_ass_time(active_word.start_s);
            let end_str = format_ass_time(active_word.end_s);

            let mut line_text = String::new();
            for (w_i, w) in page.words.iter().enumerate() {
                if w_i > 0 {
                    line_text.push(' ');
                }
                if w_i == active_idx {
                    line_text.push_str(&format!(
                        "{{\\c{}\\fscx{}\\fscy{}}}{}{{\\r}}",
                        active_color_ass, scale_pct, scale_pct, w.text
                    ));
                } else {
                    line_text.push_str(&w.text);
                }
            }

            if motion_spec.is_some() {
                ass.push_str(&format!(
                    "Dialogue: 1,{},{},Cap,,0,0,0,,{{\\an2\\pos(540,1280)\\fs60}}{}\n",
                    start_str, end_str, line_text
                ));
            } else {
                ass.push_str(&format!(
                    "Dialogue: 0,{},{},Cap,,0,0,0,,{}\n",
                    start_str, end_str, line_text
                ));
            }
        }
    }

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
        assert!(ass.contains("Dialogue: 0,0:00:00.20,0:00:00.50,Cap,,0,0,0,,{\\c&H0000E6FF&\\fscx112\\fscy112}INI{\\r} CARA KAYA"));
        assert!(ass.contains("Dialogue: 0,0:00:00.60,0:00:00.90,Cap,,0,0,0,,INI {\\c&H0000E6FF&\\fscx112\\fscy112}CARA{\\r} KAYA"));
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
        assert!(ass.contains("Style: KineticBold,Montserrat,96"));
        assert!(ass.contains("Style: KineticSerif,Georgia,104"));
        assert!(ass.contains("Dialogue: 2,"));
        assert!(ass.contains(r"\an5\pos("));
        assert!(ass.contains("STOP"));
        assert!(ass.contains("SCROLLING"));
    }

    }
