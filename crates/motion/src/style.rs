//! Gaya klip (ClipStyle): satu file JSON yang mengatur grafis, kamera, tipografi caption,
//! dan color grade. Gaya bawaan ikut terkompilasi; gaya hasil belajar dari video referensi
//! disimpan di `<work_dir>/styles/<id>.json`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::resolve::WordTimestamp;
use crate::spec::{
    BeatMode, CompositionFamily, CustomComposition, Ease, FrameShape, HitMoment, MotionBeat,
    SemanticMotionPlan, TimeRange, TransitionSpec, VideoTransform,
};

const BUILTIN_JSON: &[&str] = &[
    include_str!("../styles/explainer.json"),
    include_str!("../styles/premium_podcast.json"),
    include_str!("../styles/cinematic_letterbox.json"),
    include_str!("../styles/quote_serif_kinetic_card.json"),
    include_str!("../styles/jude_editorial_red.json"),
    include_str!("../styles/seamless_crimson_grid.json"),
    include_str!("../styles/podcast_flash_blur_v2.json"),
    include_str!("../styles/malaka_editorial_card.json"),
    include_str!("../styles/malaka_editorial_full.json"),
    include_str!("../styles/crimson_cinema_card.json"),
    include_str!("../styles/crimson_cinema_full.json"),
    include_str!("../styles/bold_hype.json"),
    include_str!("../styles/gaming.json"),
    include_str!("../styles/gaming_neon_pulse.json"),
    include_str!("../styles/gaming_clean_esports.json"),
    include_str!("../styles/gaming_dark_clutch.json"),
    include_str!("../styles/gaming_arcade_retro.json"),
    include_str!("../styles/gaming_cinematic_story.json"),
    include_str!("../styles/gaming_minimal_focus.json"),
];

pub const DEFAULT_STYLE_ID: &str = "explainer";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ClipStyle {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// "builtin" | "learned" | "custom"
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub graphics: GraphicsRules,
    #[serde(default)]
    pub camera: CameraRules,
    #[serde(default)]
    pub typography: TypographyRules,
    #[serde(default)]
    pub grade: GradeRules,
    #[serde(default)]
    pub effects: EffectRules,
    /// Arahan kreatif bebas yang diteruskan ke Gemini saat membuat plan.
    #[serde(default)]
    pub director_notes: String,
    /// Video referensi asal gaya hasil belajar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transitions: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vignette: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema_note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_primitives: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_timeline: Option<serde_json::Value>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GraphicsRules {
    /// false = tanpa kartu/ikon/anotasi sama sekali; hanya kamera, caption, dan grade.
    #[serde(default = "yes")]
    pub enabled: bool,
    /// Family komposisi yang boleh dipakai (kosong = semua).
    #[serde(default)]
    pub families: Vec<CompositionFamily>,
    #[serde(default = "yes")]
    pub annotations: bool,
    #[serde(default = "yes")]
    pub micro_items: bool,
    #[serde(default = "yes")]
    pub sfx: bool,
    /// true = sisakan slot media kosong; AI hanya menyarankan aset yang user generate/isi sendiri.
    #[serde(default)]
    pub asset_slots: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CardRules {
    #[serde(default = "card_width_pct")]
    pub width_pct_canvas: f32,
    #[serde(default = "card_aspect")]
    pub aspect_w_over_h: f32,
    #[serde(default = "card_radius_pct")]
    pub corner_radius_pct_canvas_w: f32,
    #[serde(default = "card_center_y")]
    pub center_y_pct_canvas: f32,
    #[serde(default = "card_bg")]
    pub background: String,
    #[serde(default)]
    pub border_width_px: u32,
    #[serde(default)]
    pub shadow: bool,
}

fn card_width_pct() -> f32 { 0.9 }
fn card_aspect() -> f32 { 4.0 / 3.0 }
fn card_radius_pct() -> f32 { 0.087 }
fn card_center_y() -> f32 { 0.5 }
fn card_bg() -> String { "#000000".into() }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CameraRules {
    /// "smooth" (zoom pelan) | "jump_cut" (ganti framing seketika di batas kalimat)
    /// | "push_cut" (jump cut + dorongan zoom pelan terus-menerus di dalam tiap potongan)
    /// | "locked_single" (kamera terkunci tanpa cut/zoom/drift)
    #[serde(default = "smooth")]
    pub mode: String,
    /// Zoom saat punch-in (1.0 = tanpa zoom).
    #[serde(default = "punch")]
    pub punch_zoom: f32,
    #[serde(default = "cut_min")]
    pub cut_min_ms: u32,
    #[serde(default = "cut_max")]
    pub cut_max_ms: u32,
    /// None = ikuti pengaturan klip; "crop" | "blur_fill" | "letterbox" | "frame_3x4" | "card_inset"
    #[serde(default)]
    pub framing: Option<String>,
    /// Sebagian potongan menjadi split-screen atas-bawah (hanya bila sumber berisi dua wajah).
    #[serde(default)]
    pub split_screen: bool,
    /// Tiap potongan ke-N menjadi split-screen (2 = sering, 6 = jarang).
    #[serde(default = "split_every")]
    pub split_every: u32,
    /// Zoom pembuka sekali di awal klip (1.0 = tidak ada). Poins ≈ 1.18 selama `opening_ms`.
    /// Setelah itu skala ditahan; `punch_zoom` tetap mengatur Ken Burns / jump-cut di shot berikutnya.
    #[serde(default = "opening_zoom_default")]
    pub opening_zoom: f32,
    /// Durasi zoom pembuka (ms). 0 = nonaktif meski `opening_zoom` > 1.
    #[serde(default)]
    pub opening_ms: u32,
    /// Pengaturan kartu inset 4:3 bersudut bulat di kanvas 9:16 (untuk `framing = "card_inset"`).
    #[serde(default)]
    pub card: Option<CardRules>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

fn split_every() -> u32 { 3 }
fn opening_zoom_default() -> f32 { 1.0 }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EffectRules {
    /// Jumlah "hit frame" per klip (0 = tidak ada): sekejap kontras tinggi + glitch + kata besar.
    #[serde(default)]
    pub hit_frames: u32,
    /// "glitch_rec" (glitch RGB + HUD kamera REC) | "flash" (hitam-putih kontras tanpa HUD)
    /// | "zoom_text" (light leak, zoom ekstrem ke wajah, frasa di pill merah yang bergeser)
    #[serde(default = "glitch_rec")]
    pub hit_style: String,
    /// Kartu teks hitam: satu kalimat utuh disusun di layar hitam polos, kira-kira tiap N detik (0 = tidak ada).
    #[serde(default)]
    pub text_card_every_s: u32,
    /// Flash putih di hard cut: 0 = off (Kinetik Grid 1 klasik); 2–6 = tiap cut ke-N (Grid 2).
    #[serde(default)]
    pub cut_flash_every: u32,
    /// Fade ke hitam di akhir klip (ms), diterapkan ke video dan teks sekaligus (0 = off).
    #[serde(default)]
    pub end_fade_ms: u32,
    /// Ekor hitam di akhir setelah fade (ms, 0 = off).
    #[serde(default)]
    pub black_tail_ms: u32,
}

fn glitch_rec() -> String { "glitch_rec".into() }

impl Default for EffectRules {
    fn default() -> Self {
        Self {
            hit_frames: 0,
            hit_style: glitch_rec(),
            text_card_every_s: 0,
            cut_flash_every: 0,
            end_fade_ms: 0,
            black_tail_ms: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TypographyRules {
    /// "karaoke" (caption biasa dari preset editor) | "lockup" (kata penekanan besar + pendukung kecil)
    #[serde(default = "karaoke")]
    pub mode: String,
    #[serde(default = "font_black")]
    pub emphasis_font: String,
    #[serde(default = "font_bold")]
    pub support_font: String,
    /// Ukuran px untuk sisi pendek 1080.
    #[serde(default = "emph_size")]
    pub emphasis_size: f32,
    #[serde(default = "sup_size")]
    pub support_size: f32,
    #[serde(default = "white")]
    pub color: String,
    #[serde(default = "white")]
    pub emphasis_color: String,
    #[serde(default)]
    pub uppercase: bool,
    #[serde(default)]
    pub emphasis_uppercase: bool,
    /// Posisi vertikal pusat lockup (0 atas .. 1 bawah).
    #[serde(default = "pos_y")]
    pub position_y: f32,
    /// 0..1 kekuatan bayangan lembut.
    #[serde(default = "shadow", deserialize_with = "de_f32_or_null")]
    pub shadow: f32,
    /// Ketebalan outline px (0 = tanpa outline).
    #[serde(default)]
    pub outline: f32,
    /// Mode karaoke: true = font/ukuran/warna/posisi di atas menimpa preset caption editor.
    #[serde(default)]
    pub apply_to_karaoke: bool,
    /// Lockup: "fixed" (satu susunan) | "kinetic" (susunan & posisi berganti tiap halaman, 3 tingkat ukuran)
    /// | "stacked" (pendukung kecil di atas/bawah kata besar)
    #[serde(default = "fixed")]
    pub layout: String,
    /// Warna aksen sesekali untuk kata penekanan (None = tidak ada).
    #[serde(default)]
    pub accent_color: Option<String>,
    /// Cara aksen tampil: "color" (warna saja) | "box" (kata di kotak warna aksen + label kecil)
    /// | "serif" (font aksen miring, huruf kecil, warna aksen bercahaya)
    #[serde(default = "accent_plain")]
    pub accent_style: String,
    #[serde(default)]
    pub accent_font: Option<String>,
    /// Label kecil di atas kotak aksen (mis. "SOROTAN").
    #[serde(default)]
    pub accent_label: Option<String>,
    /// Aksen muncul tiap halaman caption ke-N.
    #[serde(default = "accent_every")]
    pub accent_every: u32,
    /// 0..1 cahaya lembut di sekitar kata penekanan.
    #[serde(default, deserialize_with = "de_glow_f32")]
    pub glow: f32,
    /// Warna cahaya (None = warna kata; "#000000" = halo gelap).
    #[serde(default)]
    pub glow_color: Option<String>,
    /// Judul hook berkotak (teks putih di kotak hitam) di detik-detik awal klip.
    #[serde(default)]
    pub hook_title: bool,
    /// Judul hook berupa satu kata raksasa di belakang kepala/tubuh pembicara (butuh `hook_title`).
    #[serde(default)]
    pub hook_behind: bool,
    /// Caption lockup di belakang tubuh pembicara: orang di-composite di atas teks yang
    /// menumpuk dekat bahu/wajah (Poins). Butuh person-matte di bake/preview.
    #[serde(default)]
    pub caption_behind: bool,
    /// Layout "build": warna kata kunci yang bergiliran per kalimat (kosong = `emphasis_color`).
    #[serde(default)]
    pub palette: Vec<String>,
    /// Layout "build": perataan blok "auto" (kanan di shot pembicara, kiri di B-roll, tengah di kartu)
    /// | "left" | "center" | "right"
    /// Lockup `right` + `caption_behind`: pusat blok ≈62% lebar (tuck di samping wajah).
    #[serde(default = "auto")]
    pub align: String,
    /// Build/lockup: skala awal reveal kata besar (0 = hanya blur/fade; 0.25–0.45 = pop membesar ala judul Poins).
    #[serde(default)]
    pub reveal_scale: f32,
    /// Animasi teks layout `build` (satu gaya ≠ semua template):
    /// - `"calm_rise"`: naik+blur-fade + exit geser (Podcast Calm Blur-Fade saja)
    /// - `"word_blur"`: reveal per kata blur→tajam (Podcast Kinetik bawaan)
    /// - `"pop"`: membesar + blur (ikut `reveal_scale`)
    /// - `""`: legacy — calm hanya bila `id == podcast_calm_blurfade`
    #[serde(default)]
    pub text_anim: String,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

fn de_f32_or_null<'de, D>(de: D) -> Result<f32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Option::<f32>::deserialize(de)?.unwrap_or(0.0))
}

fn de_glow_f32<'de, D>(de: D) -> Result<f32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let v = serde_json::Value::deserialize(de)?;
    if let Some(n) = v.as_f64() {
        return Ok(n as f32);
    }
    if let Some(op) = v
        .get("layers")
        .and_then(|l| l.as_array())
        .and_then(|a| a.first())
        .and_then(|x| x.get("opacity"))
        .and_then(|x| x.as_f64())
    {
        return Ok(op as f32);
    }
    Ok(0.0)
}

fn fixed() -> String { "fixed".into() }
fn auto() -> String { "auto".into() }
fn accent_plain() -> String { "color".into() }
fn accent_every() -> u32 { 3 }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GradeRules {
    /// "none" | "warm_cinematic" | "dark_moody" | "teal_orange" | "clean_bright" | "noir" | "vibrant"
    #[serde(default = "none")]
    pub preset: String,
    #[serde(default = "intensity")]
    pub intensity: f32,
    #[serde(default, deserialize_with = "de_f32_or_str_zero")]
    pub vignette: f32,
    #[serde(default)]
    pub grain: f32,
    /// Gradasi gelap sisi kanan (0–1). Poins terukur: cerah sampai x≈0.65, lalu
    /// Soft ramp dari ~68% lebar (pow 1.15); intensity di-cap agar tidak banding.
    #[serde(default)]
    pub right_shadow: f32,
    /// Fade-in `right_shadow` dari 0 → penuh selama N ms di awal klip (0 = langsung penuh).
    /// Poins ≈ 700–900 ms bersamaan opening zoom.
    #[serde(default)]
    pub right_shadow_fade_ms: u32,
    /// Vignette kiri–kanan simetris (0–1). 0.5 ≈ tepi ±50% kecerahan tengah, rampa mulai
    /// ~22% dari tiap tepi. Jangan digabung dengan `right_shadow` di template yang sama.
    #[serde(default)]
    pub side_vignette: f32,
    /// Gradasi gelap dari atas (0–1). Podcast Cut Teks ≈ 0.55: sepertiga atas turun ke ~45%
    /// kecerahan tengah — “shadow dari atas” di belakang teks pembuka.
    #[serde(default)]
    pub top_shadow: f32,
    /// Fade-in `top_shadow` 0→penuh selama N ms di awal (referensi ≈ 800–1000 ms bersamaan
    /// teks pembuka). 0 = langsung penuh.
    #[serde(default)]
    pub top_shadow_fade_ms: u32,
    /// Gradasi gelap di sisi caption (0–1). Sisi mengikuti `typography.align`
    /// (left → gelap kiri; right → gelap kanan). Cut Teks ≈ 0.55–0.65: ruang negatif
    /// gelap dulu, lalu teks muncul; framing menggeser wajah ke sisi lawan.
    #[serde(default)]
    pub text_side_shadow: f32,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

fn de_f32_or_str_zero<'de, D>(de: D) -> Result<f32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let v = serde_json::Value::deserialize(de)?;
    Ok(v.as_f64().unwrap_or(0.0) as f32)
}

fn yes() -> bool { true }
fn smooth() -> String { "smooth".into() }
fn punch() -> f32 { 1.25 }
fn cut_min() -> u32 { 2200 }
fn cut_max() -> u32 { 4500 }
fn karaoke() -> String { "karaoke".into() }
fn font_black() -> String { "Montserrat Black".into() }
fn font_bold() -> String { "Montserrat".into() }
fn emph_size() -> f32 { 132.0 }
fn sup_size() -> f32 { 50.0 }
fn white() -> String { "#FFFFFF".into() }
fn pos_y() -> f32 { 0.64 }
fn shadow() -> f32 { 0.6 }
fn none() -> String { "none".into() }
fn intensity() -> f32 { 0.6 }

impl Default for GraphicsRules {
    fn default() -> Self {
        Self {
            enabled: true,
            families: Vec::new(),
            annotations: true,
            micro_items: true,
            sfx: true,
            asset_slots: false,
        }
    }
}
impl Default for CameraRules {
    fn default() -> Self {
        Self {
            mode: smooth(),
            punch_zoom: punch(),
            cut_min_ms: cut_min(),
            cut_max_ms: cut_max(),
            framing: None,
            split_screen: false,
            split_every: split_every(),
            opening_zoom: opening_zoom_default(),
            opening_ms: 0,
            card: None,
            extra: BTreeMap::new(),
        }
    }
}
impl Default for TypographyRules {
    fn default() -> Self {
        Self {
            mode: karaoke(),
            emphasis_font: font_black(),
            support_font: font_bold(),
            emphasis_size: emph_size(),
            support_size: sup_size(),
            color: white(),
            emphasis_color: white(),
            uppercase: false,
            emphasis_uppercase: false,
            position_y: pos_y(),
            shadow: shadow(),
            outline: 0.0,
            apply_to_karaoke: false,
            layout: fixed(),
            accent_color: None,
            accent_style: accent_plain(),
            accent_font: None,
            accent_label: None,
            accent_every: accent_every(),
            glow: 0.0,
            glow_color: None,
            hook_title: false,
            hook_behind: false,
            caption_behind: false,
            palette: Vec::new(),
            align: auto(),
            reveal_scale: 0.0,
            text_anim: String::new(),
            extra: BTreeMap::new(),
        }
    }
}

impl ClipStyle {
    /// True hanya untuk jalur ASS rise+blur-fade+exit (Podcast Calm). Kinetik/AE/dll tidak ikut.
    pub fn uses_calm_text_motion(&self) -> bool {
        match self.typography.text_anim.as_str() {
            "calm_rise" | "blurfade" => true,
            "word_blur" | "pop" | "kinetic" => false,
            _ => self.id == "podcast_calm_blurfade",
        }
    }
}

impl Default for GradeRules {
    fn default() -> Self {
        Self {
            preset: none(),
            intensity: intensity(),
            vignette: 0.0,
            grain: 0.0,
            right_shadow: 0.0,
            right_shadow_fade_ms: 0,
            side_vignette: 0.0,
            top_shadow: 0.0,
            top_shadow_fade_ms: 0,
            text_side_shadow: 0.0,
            extra: BTreeMap::new(),
        }
    }
}

pub const GRADE_PRESETS: &[&str] = &[
    "none",
    "warm_cinematic",
    "dark_moody",
    "teal_orange",
    "clean_bright",
    "noir",
    "vibrant",
    "low_key_neutral_warm",
    "olive_low_key",
    "quote_charcoal_silver",
];
pub const FONTS: &[&str] = &[
    "Montserrat Black",
    "Montserrat ExtraBold",
    "Montserrat Bold",
    "Montserrat",
    "Playfair Display",
    "Poppins Black",
    "Poppins ExtraBold",
    "Poppins Bold",
    "Poppins SemiBold",
    "Anton",
    "DM Serif Display",
    "Archivo Black",
    "Crimson Text",
    "Newsreader",
    "Newsreader Italic",
    "Gelasio Bold",
    "Times New Roman",
];
pub const ACCENT_STYLES: &[&str] = &["color", "box", "serif"];
pub const LAYOUTS: &[&str] = &["fixed", "kinetic", "stacked", "build", "kinetic_lockups", "editorial_red", "seamless_crimson", "malaka_card", "crimson_cinema_card", "crimson_cinema_full"];
pub const ALIGNS: &[&str] = &["auto", "left", "center", "right"];
pub const FRAMINGS: &[&str] = &["crop", "blur_fill", "letterbox", "frame_3x4", "card_inset", "card_16x9"];

impl ClipStyle {
    pub fn is_lockup(&self) -> bool {
        matches!(self.typography.mode.as_str(), "lockup" | "kinetic_lockups")
    }

    pub fn effective_end_fade_ms(&self) -> u32 {
        if self.effects.end_fade_ms > 0 {
            return self.effects.end_fade_ms;
        }
        self.transitions
            .as_ref()
            .and_then(|t| t.get("end_fade_to_black"))
            .and_then(|e| e.get("duration_ms"))
            .and_then(|v| v.as_u64())
            .map(|v| (v as u32).min(2000))
            .unwrap_or(0)
    }

    pub fn effective_black_tail_ms(&self) -> u32 {
        if self.effects.black_tail_ms > 0 {
            return self.effects.black_tail_ms;
        }
        self.transitions
            .as_ref()
            .and_then(|t| t.get("end_fade_to_black"))
            .and_then(|e| e.get("black_tail_s"))
            .and_then(|v| v.as_f64())
            .map(|s| ((s * 1000.0).round() as u32).min(600))
            .unwrap_or(0)
    }

    pub fn jump_cut(&self) -> bool {
        matches!(self.camera.mode.as_str(), "jump_cut" | "push_cut")
    }

    pub fn zoom_text_hits(&self) -> bool {
        self.effects.hit_style == "zoom_text"
    }

    /// Flash putih jarang di hard cut (Kinetik Grid 2). 0 = klasik tanpa cut-flash.
    pub fn cut_flash_every(&self) -> u32 {
        self.effects.cut_flash_every
    }

    /// Paksa nilai ke rentang yang bisa dirender (penting untuk gaya hasil Gemini).
    pub fn sanitize(&mut self) {
        self.id = slug(if self.id.trim().is_empty() { &self.name } else { &self.id });
        if self.id.is_empty() {
            self.id = "gaya_baru".into();
        }
        if self.name.trim().is_empty() {
            self.name = self.id.replace('_', " ");
        }
        self.name = self.name.chars().take(40).collect();
        self.description = self.description.chars().take(280).collect();
        self.director_notes = self.director_notes.chars().take(1200).collect();

        let c = &mut self.camera;
        if !matches!(c.mode.as_str(), "jump_cut" | "push_cut" | "locked_single") {
            c.mode = "smooth".into();
        }
        if c.mode == "locked_single" {
            c.punch_zoom = 1.0;
            c.opening_zoom = 1.0;
            c.opening_ms = 0;
            c.split_screen = false;
        } else {
            // Kinetik Grid 1 klasik memakai 1.25; jangan clamp ke 1.22 (itu yang meratakan v1).
            c.punch_zoom = finite_or(c.punch_zoom, 1.12).clamp(1.0, 1.28);
            c.opening_zoom = finite_or(c.opening_zoom, 1.0).clamp(1.0, 1.35);
            c.opening_ms = if c.opening_zoom <= 1.02 { 0 } else { c.opening_ms.clamp(0, 3500) };
        }
        c.cut_min_ms = c.cut_min_ms.clamp(1200, 6000);
        c.cut_max_ms = c.cut_max_ms.clamp(c.cut_min_ms + 500, 9000);
        c.framing = c.framing.take().filter(|f| FRAMINGS.contains(&f.as_str()));
        c.split_every = c.split_every.clamp(2, 6);
        if let Some(card) = &mut c.card {
            card.width_pct_canvas = finite_or(card.width_pct_canvas, 0.9).clamp(0.6, 1.0);
            card.aspect_w_over_h = finite_or(card.aspect_w_over_h, 4.0 / 3.0).clamp(0.5, 2.0);
            card.corner_radius_pct_canvas_w = finite_or(card.corner_radius_pct_canvas_w, 0.087).clamp(0.0, 0.2);
            card.center_y_pct_canvas = finite_or(card.center_y_pct_canvas, 0.5).clamp(0.2, 0.8);
            if !is_hex(&card.background) {
                card.background = card_bg();
            }
            card.border_width_px = card.border_width_px.min(16);
        }

        let t = &mut self.typography;
        if !matches!(t.mode.as_str(), "lockup" | "kinetic_lockups") {
            t.mode = "karaoke".into();
        }
        if !FONTS.contains(&t.emphasis_font.as_str()) {
            t.emphasis_font = font_black();
        }
        if !FONTS.contains(&t.support_font.as_str()) {
            t.support_font = font_bold();
        }
        let min_emph = if t.layout == "kinetic_lockups" { 56.0 } else { 70.0 };
        t.emphasis_size = finite_or(t.emphasis_size, emph_size()).clamp(min_emph, 200.0);
        t.support_size = finite_or(t.support_size, sup_size()).clamp(28.0, 90.0);
        if t.mode == "lockup" {
            t.emphasis_size = t.emphasis_size.max((t.support_size * 2.1).round()).min(200.0);
        }
        t.position_y = finite_or(t.position_y, pos_y()).clamp(0.3, 0.85);
        t.shadow = finite_or(t.shadow, shadow()).clamp(0.0, 1.0);
        t.outline = finite_or(t.outline, 0.0).clamp(0.0, 8.0);
        if !is_hex(&t.color) {
            t.color = white();
        }
        if !is_hex(&t.emphasis_color) {
            t.emphasis_color = t.color.clone();
        }
        if !LAYOUTS.contains(&t.layout.as_str()) {
            t.layout = fixed();
        }
        t.accent_color = t.accent_color.take().filter(|c| is_hex(c) && !c.eq_ignore_ascii_case(&t.emphasis_color));
        if !ACCENT_STYLES.contains(&t.accent_style.as_str()) {
            t.accent_style = accent_plain();
        }
        t.accent_font = t.accent_font.take().filter(|f| FONTS.contains(&f.as_str()));
        t.accent_label = t
            .accent_label
            .take()
            .map(|l| l.trim().chars().take(16).collect::<String>())
            .filter(|l| !l.is_empty());
        t.accent_every = t.accent_every.clamp(2, 8);
        t.hook_title |= t.hook_behind;
        // caption_behind hanya relevan untuk lockup di samping pembicara
        if t.mode != "lockup" {
            t.caption_behind = false;
        }
        t.glow = finite_or(t.glow, 0.0).clamp(0.0, 1.0);
        t.glow_color = t.glow_color.take().filter(|c| is_hex(c));
        t.palette.retain(|c| is_hex(c));
        t.palette.truncate(8);
        if !ALIGNS.contains(&t.align.as_str()) {
            t.align = auto();
        }
        t.reveal_scale = finite_or(t.reveal_scale, 0.0).clamp(0.0, 0.6);
        const TEXT_ANIM_OK: &[&str] = &["", "calm_rise", "blurfade", "word_blur", "pop", "kinetic", "quote_card", "jude_red", "crimson_blur", "malaka_editorial", "crimson_cinema"];
        if !TEXT_ANIM_OK.contains(&t.text_anim.as_str()) {
            t.text_anim.clear();
        }

        let fx = &mut self.effects;
        fx.hit_frames = fx.hit_frames.min(4);
        fx.end_fade_ms = fx.end_fade_ms.min(2000);
        fx.black_tail_ms = fx.black_tail_ms.min(2000);
        // "none" valid bila tanpa hit frame (Podcast Calm).
        // "flash_orange" = kilatan oranye ~270ms; "orange_glitch" = flash oranye lalu glitch RGB.
        const HIT_OK: &[&str] = &["flash", "zoom_text", "none", "glitch_rec", "flash_orange", "orange_glitch", "flash_yellow", "film_burn_35mm"];
        if fx.hit_frames == 0 && (fx.hit_style == "none" || fx.hit_style.is_empty()) {
            fx.hit_style = "none".into();
        } else if !HIT_OK.contains(&fx.hit_style.as_str()) {
            fx.hit_style = glitch_rec();
        }
        if fx.cut_flash_every > 0 {
            fx.cut_flash_every = fx.cut_flash_every.clamp(2, 6);
        }
        if fx.text_card_every_s > 0 {
            fx.text_card_every_s = fx.text_card_every_s.clamp(6, 60);
        }

        let g = &mut self.grade;
        if !GRADE_PRESETS.contains(&g.preset.as_str()) {
            g.preset = none();
        }
        g.intensity = finite_or(g.intensity, intensity()).clamp(0.0, 1.0);
        g.vignette = finite_or(g.vignette, 0.0).clamp(0.0, 1.0);
        g.grain = finite_or(g.grain, 0.0).clamp(0.0, 1.0);
        g.right_shadow = finite_or(g.right_shadow, 0.0).clamp(0.0, 1.0);
        g.right_shadow_fade_ms = if g.right_shadow < 0.01 {
            0
        } else {
            g.right_shadow_fade_ms.min(2500)
        };
        g.side_vignette = finite_or(g.side_vignette, 0.0).clamp(0.0, 1.0);
        g.top_shadow = finite_or(g.top_shadow, 0.0).clamp(0.0, 1.0);
        g.top_shadow_fade_ms = if g.top_shadow < 0.01 {
            0
        } else {
            g.top_shadow_fade_ms.min(2500)
        };
        g.text_side_shadow = finite_or(g.text_side_shadow, 0.0).clamp(0.0, 1.0);
    }
}

fn finite_or(v: f32, d: f32) -> f32 {
    if v.is_finite() { v } else { d }
}

fn is_hex(s: &str) -> bool {
    let h = s.trim_start_matches('#');
    s.starts_with('#') && (h.len() == 6 || h.len() == 8) && h.chars().all(|c| c.is_ascii_hexdigit())
}

pub fn slug(s: &str) -> String {
    let mut out = String::new();
    for ch in s.trim().to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
        } else if !out.ends_with('_') && !out.is_empty() {
            out.push('_');
        }
    }
    out.trim_end_matches('_').chars().take(48).collect()
}

pub fn builtin_styles() -> Vec<ClipStyle> {
    static CACHE: std::sync::OnceLock<Vec<ClipStyle>> = std::sync::OnceLock::new();
    CACHE
        .get_or_init(|| {
            BUILTIN_JSON
                .iter()
                .filter_map(|j| serde_json::from_str::<ClipStyle>(j).ok())
                .map(|mut s| {
                    s.source = "builtin".into();
                    s
                })
                .collect()
        })
        .clone()
}

/// Gaya bawaan + gaya tersimpan di `dir` (gaya tersimpan dengan id sama menimpa bawaan).
pub struct StyleLibrary {
    dir: PathBuf,
}

impl StyleLibrary {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn list(&self) -> Vec<ClipStyle> {
        let mut all = builtin_styles();
        if let Ok(rd) = std::fs::read_dir(&self.dir) {
            let mut saved: Vec<ClipStyle> = rd
                .flatten()
                .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
                .filter_map(|e| std::fs::read_to_string(e.path()).ok())
                .filter_map(|s| serde_json::from_str::<ClipStyle>(&s).ok())
                .map(|mut s| {
                    s.sanitize();
                    s
                })
                .collect();
            saved.sort_by(|a, b| a.name.cmp(&b.name));
            for s in saved {
                all.retain(|b| b.id != s.id);
                all.push(s);
            }
        }
        all
    }

    pub fn get(&self, id: &str) -> Option<ClipStyle> {
        self.list().into_iter().find(|s| s.id == id)
    }

    /// Simpan gaya; id dibuat unik bila bentrok dengan gaya bawaan atau gaya lain.
    pub fn save(&self, mut style: ClipStyle) -> std::io::Result<ClipStyle> {
        style.sanitize();
        let taken: Vec<String> = self.list().into_iter().map(|s| s.id).collect();
        let base = style.id.clone();
        let mut n = 2;
        while taken.contains(&style.id) {
            style.id = format!("{base}_{n}");
            n += 1;
        }
        std::fs::create_dir_all(&self.dir)?;
        let json = serde_json::to_string_pretty(&style).map_err(std::io::Error::other)?;
        std::fs::write(self.dir.join(format!("{}.json", style.id)), json)?;
        Ok(style)
    }

    /// Hanya gaya tersimpan yang bisa dihapus.
    pub fn delete(&self, id: &str) -> std::io::Result<bool> {
        let path = self.dir.join(format!("{}.json", slug(id)));
        if path.exists() {
            std::fs::remove_file(path)?;
            Ok(true)
        } else {
            Ok(false)
        }
    }
}

pub const FAMILY_IDS: &[&str] = &[
    "portrait_broll_duotone",
    "quote_serif_over_blur",
    "interlude_icon_row",
    "icon_hero_zoom",
    "hand_circle_emphasis",
    "badge_pills",
    "duotone_flash_hit",
    "vignette_title_card",
];

/// Statistik terukur dari video referensi, dikirim bersama frame ke Gemini.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ReferenceStats {
    pub duration_s: f32,
    pub width: u32,
    pub height: u32,
    pub cut_count: u32,
    /// Waktu (detik) tiap frame sampel, urut sesuai gambar yang dilampirkan.
    pub frame_times_s: Vec<f32>,
}

impl ReferenceStats {
    pub fn avg_shot_s(&self) -> f32 {
        if self.cut_count == 0 { self.duration_s } else { self.duration_s / (self.cut_count + 1) as f32 }
    }
}

/// Prompt untuk Gemini multimodal: tiru gaya edit video referensi sebagai `ClipStyle`.
pub fn learn_style_prompt(stats: &ReferenceStats, name_hint: Option<&str>) -> String {
    let times: Vec<String> = stats.frame_times_s.iter().map(|t| format!("{t:.1}s")).collect();
    format!(
        r##"Kamu adalah editor video short-form senior. Gambar terlampir adalah {n} frame berurutan dari SATU video referensi (waktu: {times}).
Statistik terukur: durasi {dur:.1}s, resolusi {w}x{h}, {cuts} pergantian shot terdeteksi (rata-rata shot {avg:.1}s).

Pelajari GAYA EDIT-nya (bukan isi pembicaraannya) lalu tuliskan sebagai satu objek JSON ClipStyle agar sistem bisa meniru gaya ini pada klip lain.
Aturan keputusan (periksa SETIAP frame):
- ABAIKAN bingkai promosi di luar video hasil edit: perbandingan "Raw" vs "Hasil edit", kartu/bingkai bercahaya yang membungkus video, handle akun, watermark, latar gradien di sekelilingnya. Nilai HANYA isi video hasil edit di dalamnya.
- typography.mode = "lockup" bila di frame mana pun satu kata caption tampil JAUH lebih besar (≥1.8x) dari kata lain di sebelahnya. "karaoke" hanya bila semua kata caption berukuran sama.
- Pada lockup: emphasis_size = tinggi kata besar, support_size = tinggi kata kecil (skala lebar 1080). Pada karaoke: emphasis_size = ukuran caption.
- graphics.enabled = true HANYA bila kartu, ikon, stiker, panah, judul, atau grafik terlihat berulang di atas video (minimal di 3 frame berbeda). Satu stiker/label kecil sesekali = false. Caption saja BUKAN grafis. Frame hit (hitam-putih/glitch/HUD REC/kata raksasa), split-screen, dan caption lockup/kinetik juga BUKAN grafis — catat di effects/camera/typography, bukan graphics.
- camera.framing: "frame_3x4" bila video (termasuk B-roll) selalu tampil dalam bingkai hampir 3:4 selebar layar dengan pita hitam di atas & bawah; "letterbox" bila pita hitamnya lebar (video lanskap utuh); "blur_fill" bila sisi video diisi versi blur; selain itu "crop".
- camera.mode = "jump_cut" bila ukuran wajah/framing berubah mendadak antar frame atau pergantian shot terdeteksi; "push_cut" bila selain itu wajah juga terus membesar pelan di dalam satu shot (dorongan zoom kontinu); "smooth" bila satu take tanpa potongan.
- uppercase = true bila caption pendukung ditulis kapital semua; emphasis_uppercase = true bila kata besar kapital semua.
- position_y: perkiraan posisi vertikal pusat caption terhadap tinggi frame penuh.
- typography.layout = "build" bila kata-kata satu kalimat menumpuk baris demi baris (satu kata besar per baris, kata sambung kecil terselip di samping) dan bertahan sampai kalimat selesai; palette = daftar warna kata kunci yang bergiliran tiap kalimat; align = "auto" bila blok teks pindah sisi mengikuti shot. "stacked" bila kata kecil selalu di atas/bawah kata besar (bertumpuk vertikal); "kinetic" bila susunan/posisi caption lockup berubah-ubah antar frame (bertingkat, kiri-kanan, ukuran kata bervariasi); "fixed" bila kata kecil di samping kata besar.
- typography.accent_color = warna hex bila sesekali kata penekanan diberi warna berbeda (mis. hijau/kuning/oranye); null bila semua putih.
- typography.accent_style = "box" bila kata aksen diberi kotak berwarna (accent_label = teks label kecil di atas kotak bila ada, mis. "SOROTAN"); "serif" bila kata aksen memakai font serif miring huruf kecil bercahaya (accent_font = font serif-nya); "color" bila hanya warnanya beda. accent_every = aksen muncul tiap N caption (2-8).
- typography.glow = 0-1 bila kata besar punya cahaya/halo lembut di sekelilingnya; glow_color = warna halo (mis. "#000000" untuk halo gelap), null = sewarna kata.
- typography.hook_title = true bila detik awal menampilkan judul/pertanyaan besar di kotak hitam, ATAU satu kata judul raksasa di bagian atas.
- typography.hook_behind = true bila kata judul raksasa di detik awal tampil DI BELAKANG kepala/tubuh pembicara (sebagian hurufnya tertutup kepala); hook_title juga harus true.
- typography.caption_behind = true bila caption lockup menumpuk dekat bahu/wajah dan sebagian tertutup tubuh (orang di-composite di atas teks; Poins).
- Font: Poppins = sans geometris bulat (huruf "a" satu tingkat); Anton = sans sangat sempit & tinggi; Montserrat = sans geometris lebar; Archivo Black = grotesk tebal ala Helvetica Heavy (di layout build tampil miring); DM Serif Display/Playfair Display = serif miring; Crimson Text = serif tegak ala Times.
- effects.text_card_every_s = jarak kira-kira (detik) antar kartu teks hitam (layar hitam polos berisi satu kalimat caption utuh); 0 bila tidak ada.
- effects.hit_frames = jumlah frame "hit" per 30 detik (0-4): frame sekejap dengan kontras ekstrem/hitam-putih, glitch RGB, HUD kamera (REC, timecode), atau satu kata raksasa di layar gelap. 0 bila tidak ada.
- effects.hit_style = "glitch_rec" bila hit frame memakai glitch warna / HUD REC; "flash" bila hanya hitam-putih kontras; "flash_orange" bila kilatan wash oranye ~0.27s (Poins hook); "orange_glitch" bila flash oranye lalu glitch RGB singkat (masuk/keluar B-roll); "zoom_text" bila kamera mendadak zoom sangat dekat (≥2x) ke wajah/mulut pembicara sementara satu frasa pendek tampil di kotak/pill berwarna (sering diawali kilatan cahaya oranye / light leak). Momen zoom_text juga dihitung sebagai hit frame.
- camera.split_screen = true bila ada frame yang menumpuk dua pembicara atas-bawah; split_every = 2 bila split sering muncul, 3 sedang, 5 jarang.

Field (pakai HANYA nilai yang diizinkan):
- "name": nama gaya pendek (maks 40 karakter){name_rule}
- "description": 1 kalimat ciri khas gaya
- "graphics": {{"enabled": bool, "families": [subset dari {families}] (kosong = semua, hanya relevan bila enabled), "annotations": bool, "micro_items": bool, "sfx": bool}}
- "camera": {{"mode": "smooth"|"jump_cut"|"push_cut", "punch_zoom": 1.0-1.6, "opening_zoom": 1.0-1.35, "opening_ms": 0-2500, "cut_min_ms": 1200-6000, "cut_max_ms": 1700-9000, "framing": null|"crop"|"blur_fill"|"letterbox"|"frame_3x4", "split_screen": bool, "split_every": 2-6}}
- "typography": {{"mode": "karaoke"|"lockup", "emphasis_font": {fonts}, "support_font": {fonts}, "emphasis_size": 70-200 (px pada lebar 1080), "support_size": 30-90, "color": "#RRGGBB", "emphasis_color": "#RRGGBB", "uppercase": bool, "emphasis_uppercase": bool, "position_y": 0.3-0.85 (pusat vertikal caption), "shadow": 0-1, "outline": 0-8, "layout": "fixed"|"kinetic"|"stacked"|"build", "palette": ["#RRGGBB", ...], "align": "auto"|"left"|"center"|"right", "accent_color": null|"#RRGGBB", "accent_style": "color"|"box"|"serif", "accent_font": null|{fonts}, "accent_label": null|string, "accent_every": 2-8, "glow": 0-1, "glow_color": null|"#RRGGBB", "hook_title": bool, "hook_behind": bool, "caption_behind": bool}}
- "grade": {{"preset": {grades}, "intensity": 0-1, "vignette": 0-1, "grain": 0-1, "right_shadow": 0-1, "right_shadow_fade_ms": 0-2500, "side_vignette": 0-1, "top_shadow": 0-1, "top_shadow_fade_ms": 0-2500, "text_side_shadow": 0-1}}
  (right_shadow = gradasi gelap kanan Poins. text_side_shadow = panel gelap sisi caption (ikuti align). side_vignette = gelap simetris kiri+kanan. top_shadow = gelap dari tepi atas. Jangan campur right_shadow dengan side_vignette/text_side_shadow.)
- "typography.reveal_scale": 0 = tanpa pop scale; 0.25–0.45 = kata besar muncul membesar (judul "JAGO NGECLIP" ≈ 0.35 dalam ±0.4s).
- "typography.text_anim": "calm_rise" (Podcast Calm naik+blur+exit) | "word_blur" (Kinetik reveal per kata) | "pop" | biarkan kosong.
- "effects": {{"hit_frames": 0-4, "hit_style": "glitch_rec"|"flash"|"flash_orange"|"orange_glitch"|"zoom_text"|"none", "text_card_every_s": 0|6-60, "cut_flash_every": 0|2-6}}
- "director_notes": 2-4 kalimat arahan kreatif untuk sutradara AI: ritme, kapan punch-in, kata apa yang ditekankan, apa yang harus dihindari.
- camera.punch_zoom ≤ 1.02 + mode "smooth" = kamera praktis statis setelah opening (tanpa Ken Burns berkelanjutan).
- camera.opening_zoom > 1.02 + opening_ms ≥ 300 = zoom-in sekali di 0–N ms lalu tahan (Poins ≈ 1.18 / 800ms), walau punch_zoom 1.0.

Sesuaikan cut_min_ms/cut_max_ms dengan rata-rata shot terukur. Keluarkan HANYA JSON."##,
        n = stats.frame_times_s.len(),
        times = times.join(", "),
        dur = stats.duration_s,
        w = stats.width,
        h = stats.height,
        cuts = stats.cut_count,
        avg = stats.avg_shot_s(),
        name_rule = name_hint
            .map(|n| format!(" — gunakan persis \"{}\"", n.replace('"', "'")))
            .unwrap_or_default(),
        families = serde_json::to_string(FAMILY_IDS).unwrap_or_default(),
        fonts = serde_json::to_string(FONTS).unwrap_or_default(),
        grades = serde_json::to_string(GRADE_PRESETS).unwrap_or_default(),
    )
}

/// Schema respons Gemini (subset OpenAPI) untuk belajar gaya; memaksa keluaran JSON valid.
pub fn learn_style_response_schema() -> serde_json::Value {
    use serde_json::json;
    let s = |e: Option<&[&str]>| match e {
        Some(v) => json!({ "type": "STRING", "enum": v }),
        None => json!({ "type": "STRING" }),
    };
    let n = || json!({ "type": "NUMBER" });
    let b = || json!({ "type": "BOOLEAN" });
    json!({
        "type": "OBJECT",
        "properties": {
            "name": s(None),
            "description": s(None),
            "director_notes": s(None),
            "graphics": { "type": "OBJECT", "properties": {
                "enabled": b(), "annotations": b(), "micro_items": b(), "sfx": b(),
                "families": { "type": "ARRAY", "items": s(Some(FAMILY_IDS)) }
            }},
            "camera": { "type": "OBJECT", "properties": {
                "mode": s(Some(&["smooth", "jump_cut", "push_cut"])), "punch_zoom": n(),
                "opening_zoom": n(), "opening_ms": { "type": "INTEGER" },
                "cut_min_ms": { "type": "INTEGER" }, "cut_max_ms": { "type": "INTEGER" },
                "framing": { "type": "STRING", "enum": FRAMINGS, "nullable": true },
                "split_screen": b(), "split_every": { "type": "INTEGER" }
            }},
            "typography": { "type": "OBJECT", "properties": {
                "mode": s(Some(&["karaoke", "lockup"])), "layout": s(Some(LAYOUTS)),
                "emphasis_font": s(Some(FONTS)), "support_font": s(Some(FONTS)),
                "emphasis_size": n(), "support_size": n(), "color": s(None), "emphasis_color": s(None),
                "accent_color": { "type": "STRING", "nullable": true },
                "accent_style": s(Some(ACCENT_STYLES)),
                "accent_font": { "type": "STRING", "enum": FONTS, "nullable": true },
                "accent_label": { "type": "STRING", "nullable": true },
                "accent_every": { "type": "INTEGER" }, "glow": n(), "hook_title": b(), "hook_behind": b(),
                "caption_behind": b(),
                "glow_color": { "type": "STRING", "nullable": true },
                "palette": { "type": "ARRAY", "items": s(None) }, "align": s(Some(ALIGNS)),
                "uppercase": b(), "emphasis_uppercase": b(), "position_y": n(), "shadow": n(), "outline": n(),
                "reveal_scale": n(),
                "text_anim": s(Some(&["calm_rise", "word_blur", "pop", "kinetic"]))
            }},
            "grade": { "type": "OBJECT", "properties": {
                "preset": s(Some(GRADE_PRESETS)), "intensity": n(), "vignette": n(), "grain": n(),
                "right_shadow": n(), "right_shadow_fade_ms": { "type": "INTEGER" }, "side_vignette": n(),
                "top_shadow": n(), "top_shadow_fade_ms": { "type": "INTEGER" }, "text_side_shadow": n()
            }},
            "effects": { "type": "OBJECT", "properties": {
                "hit_frames": { "type": "INTEGER" }, "hit_style": s(Some(&["glitch_rec", "flash", "flash_orange", "orange_glitch", "zoom_text", "none"])),
                "text_card_every_s": { "type": "INTEGER" },
                "cut_flash_every": { "type": "INTEGER" }
            }}
        },
        "required": ["name", "description", "director_notes", "graphics", "camera", "typography", "grade", "effects"]
    })
}

/// Ubah JSON hasil Gemini menjadi `ClipStyle` yang aman: nilai tak dikenal dibuang, sisanya di-clamp.
pub fn style_from_learned_json(mut v: serde_json::Value, name_hint: Option<&str>, reference: Option<String>) -> Result<ClipStyle, String> {
    let template = serde_json::to_value(ClipStyle {
        id: String::new(),
        name: String::new(),
        description: String::new(),
        source: String::new(),
        graphics: GraphicsRules::default(),
        camera: CameraRules::default(),
        typography: TypographyRules::default(),
        grade: GradeRules::default(),
        effects: EffectRules::default(),
        director_notes: String::new(),
        reference: None,
        version: None,
        layout: None,
        transitions: None,
        vignette: None,
        audio: None,
        schema_note: None,
        text_primitives: None,
        text_timeline: None,
        extra: BTreeMap::new(),
    })
    .map_err(|e| e.to_string())?;
    coerce_like(&template, &mut v);
    let obj = v.as_object_mut().ok_or("Respons gaya bukan objek JSON")?;
    if let Some(n) = name_hint.filter(|n| !n.trim().is_empty()) {
        obj.insert("name".into(), n.trim().into());
    }
    let name = obj.get("name").and_then(|n| n.as_str()).unwrap_or("Gaya Baru").to_string();
    obj.insert("name".into(), name.clone().into());
    obj.insert("id".into(), slug(&name).into());
    if let Some(fams) = obj.get_mut("graphics").and_then(|g| g.get_mut("families")).and_then(|f| f.as_array_mut()) {
        fams.retain(|f| f.as_str().is_some_and(|s| FAMILY_IDS.contains(&s)));
    }
    if let Some(cam) = obj.get_mut("camera").and_then(|c| c.as_object_mut()) {
        for key in ["cut_min_ms", "cut_max_ms"] {
            match cam.get(key).and_then(|x| x.as_f64()) {
                Some(f) => {
                    cam.insert(key.into(), (f.max(0.0).round() as u32).into());
                }
                None => {
                    cam.remove(key);
                }
            }
        }
    }
    let mut style: ClipStyle = serde_json::from_value(v).map_err(|e| format!("Gaya tidak valid: {e}"))?;
    style.source = "learned".into();
    style.reference = reference.map(serde_json::Value::String);
    style.typography.apply_to_karaoke = true;
    if !style.graphics.enabled {
        style.graphics.families.clear();
    }
    style.sanitize();
    Ok(style)
}

/// Samakan tipe tiap field dengan `template`; field yang tidak bisa diubah dihapus (jatuh ke default).
fn coerce_like(template: &serde_json::Value, v: &mut serde_json::Value) {
    use serde_json::Value;
    let (Some(tobj), Some(obj)) = (template.as_object(), v.as_object_mut()) else { return };
    obj.retain(|k, _| tobj.contains_key(k));
    let keys: Vec<String> = obj.keys().cloned().collect();
    for k in keys {
        let t = &tobj[&k];
        let val = obj.get_mut(&k).unwrap();
        let fixed: Option<Value> = match (t, &*val) {
            (Value::Object(_), Value::Object(_)) => {
                coerce_like(t, val);
                continue;
            }
            (Value::Array(_), Value::Array(_)) => continue,
            (Value::String(_) | Value::Null, Value::String(_)) => continue,
            (Value::Number(tn), Value::Number(n)) if tn.is_u64() && !n.is_u64() => {
                n.as_f64().map(|f| Value::from(f.max(0.0).round() as u64))
            }
            (Value::Number(_), Value::Number(_)) | (Value::Bool(_), Value::Bool(_)) => continue,
            (Value::Null, Value::Null) => continue,
            (Value::String(_) | Value::Null, Value::Array(a)) => {
                let parts: Vec<&str> = a.iter().filter_map(|x| x.as_str()).collect();
                (!parts.is_empty()).then(|| Value::String(parts.join(" ")))
            }
            (Value::String(_), Value::Number(n)) => Some(Value::String(n.to_string())),
            (Value::Number(tn), Value::String(s)) => s
                .trim()
                .trim_end_matches(['%', 'x', 's'])
                .parse::<f64>()
                .ok()
                .and_then(|f| {
                    if tn.is_u64() {
                        Some(Value::from(f.max(0.0).round() as u64))
                    } else {
                        serde_json::Number::from_f64(f).map(Value::Number)
                    }
                }),
            (Value::Bool(_), Value::String(s)) => match s.to_lowercase().as_str() {
                "true" | "yes" | "ya" => Some(Value::Bool(true)),
                "false" | "no" | "tidak" => Some(Value::Bool(false)),
                _ => None,
            },
            (Value::Bool(_), Value::Number(n)) => n.as_f64().map(|f| Value::Bool(f != 0.0)),
            _ => None,
        };
        match fixed {
            Some(f) => *val = f,
            None => {
                obj.remove(&k);
            }
        }
    }
}

/// Terapkan aturan gaya ke plan yang waktunya sudah final (setelah pacing).
pub fn apply_to_plan(plan: &mut SemanticMotionPlan, style: &ClipStyle, words: &[WordTimestamp]) {
    let emphasis = collect_emphasis(plan);
    let camera_led = camera_led(style);
    let mut accents = Vec::new();

    if camera_led {
        let total = plan
            .beats
            .iter()
            .map(|b| b.end_ms)
            .max()
            .unwrap_or(0)
            .max(words.last().map(|w| w.end_ms).unwrap_or(0));
        if style.graphics.enabled {
            accents = pick_graphic_accents(&plan.beats, style, total);
        }
        plan.beats = camera_cut_beats(words, total, style);
        apply_opening_zoom(&mut plan.beats, style);
        apply_caption_follow_camera(&mut plan.beats, words, style);
    } else {
        let allowed = &style.graphics.families;
        for (i, beat) in plan.beats.iter_mut().enumerate() {
            if crate::pacing::is_breather(beat) {
                continue;
            }
            if !allowed.is_empty() && beat.family.is_some_and(|f| !allowed.contains(&f)) {
                beat.family = Some(allowed[i % allowed.len()]);
                beat.custom = None;
            }
        }
        if style.jump_cut() {
            let mut k = 0;
            for beat in plan.beats.iter_mut().filter(|b| crate::pacing::is_breather(b)) {
                beat.custom = Some(cut_composition(k, style, beat.end_ms.saturating_sub(beat.start_ms), 1.0));
                k += 1;
            }
        }
    }
    enforce_graphics_limits(plan, style);

    let total = plan.beats.iter().map(|b| b.end_ms).max().unwrap_or(0);
    plan.hit_moments = pick_hit_moments(words, &emphasis, style.effects.hit_frames as usize, total, &style.effects.hit_style);
    if style.zoom_text_hits() {
        widen_hit_phrases(&mut plan.hit_moments, words);
        for h in plan.hit_moments.iter_mut() {
            h.end_ms = h.end_ms.min(total);
        }
    }
    if camera_led {
        let hits = &plan.hit_moments;
        accents.retain(|a| hits.iter().all(|h| h.end_ms <= a.start_ms || h.start_ms >= a.end_ms));
        let mut inserts = hit_beats(hits, style);
        inserts.extend(accents);
        overlay_beats(&mut plan.beats, inserts);
        enforce_graphics_limits(plan, style);
    }
    plan.hook_title = (style.is_lockup() && style.typography.hook_title)
        .then(|| hook_from_words(words, None))
        .flatten();
    plan.split_moments = if style.camera.split_screen {
        let hook_end = plan.hook_title.as_ref().map_or(0, |h| h.end_ms);
        pick_split_moments(&plan.beats, &plan.hit_moments, style.camera.split_every as usize)
            .into_iter()
            .filter(|s| s.start_ms >= hook_end)
            .collect()
    } else {
        Vec::new()
    };
    let mut busy: Vec<TimeRange> = plan.hit_moments.iter().map(|h| TimeRange { start_ms: h.start_ms, end_ms: h.end_ms }).collect();
    busy.extend(plan.hook_title.as_ref().map(|h| TimeRange { start_ms: 0, end_ms: h.end_ms }));
    plan.card_moments = pick_card_moments(words, style.effects.text_card_every_s, total, &busy);
    let cards = &plan.card_moments;
    plan.split_moments.retain(|s| cards.iter().all(|c| c.end_ms <= s.start_ms || c.start_ms >= s.end_ms));
    // AE asset-slots: saran flash_blur tiap cut ke-3 (enabled=false) — user acc/hapus di timeline.
    // Jangan attach enter_transition di sini; hanya saat momen diaktifkan.
    if style.graphics.asset_slots {
        plan.flash_blur_moments = pick_flash_blur_moments(&plan.beats, 3);
    }
    plan.emphasis_words = emphasis;
    plan.clip_style = Some(style.clone());
}

/// Momen flash_blur di awal cut kamera (setiap `every`-th cut).
fn pick_flash_blur_moments(beats: &[MotionBeat], every: usize) -> Vec<crate::spec::FlashBlurMoment> {
    let every = every.max(2);
    let mut n = 0usize;
    let mut out = Vec::new();
    for b in beats {
        if !b.repairs_applied.iter().any(|r| r == "style_camera_cut") {
            continue;
        }
        n += 1;
        if n % every != 0 {
            continue;
        }
        out.push(crate::spec::FlashBlurMoment::suggested_flash_blur(b.start_ms));
    }
    out
}

/// Pasang `enter_transition=FLASH_BLUR` pada beat yang cocok dengan momen (aktif).
/// Dipakai saat momen di-acc (bukan di generate — generate hanya menyimpan saran).
#[allow(dead_code)]
pub(crate) fn attach_flash_blur_transitions(plan: &mut SemanticMotionPlan) {
    for m in plan.flash_blur_moments.iter().filter(|m| m.enabled) {
        let kind = if m.kind.eq_ignore_ascii_case("portrait_flash") {
            "PORTRAIT_FLASH"
        } else {
            "FLASH_BLUR"
        };
        let dur = (m.total_ms() as f32 / 1000.0).clamp(0.12, 0.45);
        if let Some(beat) = plan
            .beats
            .iter_mut()
            .find(|b| b.start_ms == m.at_ms || (b.start_ms as i64 - m.at_ms as i64).abs() < 80)
        {
            beat.enter_transition = Some(TransitionSpec {
                transition_type: kind.into(),
                duration: dur,
                sfx: Some("whoosh_soft".into()),
            });
        }
    }
}

const CARD_MIN_MS: u32 = 1500;
const CARD_MAX_MS: u32 = 5000;
const CARD_MIN_WORDS: usize = 3;
const CARD_MAX_WORDS: usize = 12;
const CARD_HOLD_MS: u32 = 500;
const CARD_PAUSE_MS: u32 = 550;

/// Kartu teks hitam: kalimat pendek utuh (batas tanda baca atau jeda bicara) kira-kira tiap `every_s`
/// detik. Kalimat pertama (hook) dan beberapa detik terakhir klip tetap menampilkan pembicara.
pub fn pick_card_moments(words: &[WordTimestamp], every_s: u32, total_ms: u32, busy: &[TimeRange]) -> Vec<TimeRange> {
    if every_s == 0 || words.len() < CARD_MIN_WORDS {
        return Vec::new();
    }
    let ends_sentence = |w: &WordTimestamp| crate::resolve::strip_timing_tags(&w.word).trim_end().ends_with(['.', '?', '!']);
    let mut sentences: Vec<(usize, usize)> = Vec::new();
    let mut start = 0;
    for i in 0..words.len() {
        let pause = words.get(i + 1).is_none_or(|n| n.start_ms.saturating_sub(words[i].end_ms) >= CARD_PAUSE_MS);
        if pause || ends_sentence(&words[i]) {
            sentences.push((start, i));
            start = i + 1;
        }
    }
    let mut out: Vec<TimeRange> = Vec::new();
    let mut next_ok = 0u32;
    for &(a, b) in sentences.iter().skip(1) {
        let s = words[a].start_ms.saturating_sub(80);
        let last_end = words[b].end_ms;
        let next_start = words.get(b + 1).map_or(total_ms, |w| w.start_ms);
        let e = (last_end + CARD_HOLD_MS).min(next_start.max(last_end + 150)).min(total_ms);
        let n = b - a + 1;
        let fits = (CARD_MIN_WORDS..=CARD_MAX_WORDS).contains(&n) && (CARD_MIN_MS..=CARD_MAX_MS).contains(&e.saturating_sub(s));
        let clear = busy.iter().all(|r| r.end_ms <= s || r.start_ms >= e);
        if fits && clear && s >= next_ok && e + 1500 <= total_ms {
            out.push(TimeRange { start_ms: s, end_ms: e });
            next_ok = s + every_s * 1000;
        }
    }
    out
}

const ZOOM_TEXT_SNAP_MS: u32 = 180;
const ZOOM_TEXT_MAX_MS: u32 = 2000;
const ZOOM_TEXT_MAX_CHARS: usize = 22;

/// Hit `zoom_text` menampilkan frasa (kata sebelumnya + kata hit + kata sesudahnya bila nyambung), bukan satu kata.
fn widen_hit_phrases(hits: &mut [HitMoment], words: &[WordTimestamp]) {
    let clean = |w: &WordTimestamp| crate::resolve::strip_timing_tags(&w.word).trim_matches(|c: char| !c.is_alphanumeric()).to_string();
    for h in hits.iter_mut() {
        let Some(i) = words.iter().position(|w| w.start_ms >= h.start_ms && clean(w).eq_ignore_ascii_case(&h.word)) else {
            continue;
        };
        let (mut first, mut last) = (i, i);
        let len = |a: usize, b: usize| words[a..=b].iter().map(|w| clean(w).chars().count() + 1).sum::<usize>();
        if i > 0 {
            let p = &words[i - 1];
            let joined = !p.word.trim_end().ends_with(['.', '!', '?', ',']);
            if joined && words[i].start_ms.saturating_sub(p.end_ms) < 350 && len(i - 1, i) <= ZOOM_TEXT_MAX_CHARS && !clean(p).is_empty() {
                first = i - 1;
            }
        }
        if i + 1 < words.len() {
            let n = &words[i + 1];
            let joined = !words[i].word.trim_end().ends_with(['.', '!', '?', ',']);
            if joined && n.start_ms.saturating_sub(words[i].end_ms) < 250 && len(first, i + 1) <= ZOOM_TEXT_MAX_CHARS && !clean(n).is_empty() {
                last = i + 1;
            }
        }
        h.word = words[first..=last].iter().map(clean).collect::<Vec<_>>().join(" ");
        h.start_ms = words[first].start_ms.saturating_sub(HIT_LEAD_MS).min(h.start_ms);
        h.end_ms = h.end_ms.max(words[last].end_ms + 400).min(h.start_ms + ZOOM_TEXT_MAX_MS);
    }
}

const HIT_MIN_GAP_MS: u32 = 7000;
const HIT_LEAD_MS: u32 = 120;
/// Detik-detik awal adalah hook; biarkan penonton menangkap kalimat pembuka dulu.
const HIT_EARLIEST_MS: u32 = 5000;
/// Poins hook: flash ~6.6s + glitch ~9.3s → gap lebih rapat, hit pendek.
const HIT_HOOK_GAP_MS: u32 = 2500;
const HIT_HOOK_EARLIEST_MS: u32 = 5500;
const HIT_FLASH_ORANGE_MS: u32 = 270;
const HIT_GLITCH_MS: u32 = 100;

fn is_hook_flash_style(hit_style: &str) -> bool {
    matches!(hit_style, "flash_orange" | "orange_glitch")
}

/// Momen hit frame: kata penekanan Gemini (atau kata terberat) yang tersebar, tidak di awal/akhir klip.
pub fn pick_hit_moments(
    words: &[WordTimestamp],
    emphasis: &[String],
    n: usize,
    total_ms: u32,
    hit_style: &str,
) -> Vec<HitMoment> {
    if n == 0 || words.is_empty() {
        return Vec::new();
    }
    let hook = is_hook_flash_style(hit_style);
    let earliest = if hook { HIT_HOOK_EARLIEST_MS } else { HIT_EARLIEST_MS };
    let min_gap = if hook { HIT_HOOK_GAP_MS } else { HIT_MIN_GAP_MS };
    let norm = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    let wanted: Vec<String> = emphasis.iter().map(|e| norm(e)).filter(|e| e.chars().count() >= 3).collect();
    let mut cands: Vec<(i64, usize)> = words
        .iter()
        .enumerate()
        .filter(|(_, w)| w.start_ms >= earliest && w.end_ms + 1000 <= total_ms)
        .filter_map(|(i, w)| {
            let n = norm(&w.word);
            let len = n.chars().count() as i64;
            if len < 4 {
                return None;
            }
            let digits = n.chars().any(|c| c.is_ascii_digit());
            let score = if wanted.contains(&n) { 100 } else { 0 } + len + if digits { 8 } else { 0 };
            Some((score, i))
        })
        .collect();
    cands.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut picked: Vec<&WordTimestamp> = Vec::new();
    for (_, i) in cands {
        let w = &words[i];
        if picked.iter().all(|p| p.start_ms.abs_diff(w.start_ms) >= min_gap) {
            picked.push(w);
            if picked.len() == n {
                break;
            }
        }
    }
    picked.sort_by_key(|w| w.start_ms);
    picked
        .into_iter()
        .enumerate()
        .map(|(i, w)| {
            let start = w.start_ms.saturating_sub(HIT_LEAD_MS);
            let end = if hook {
                let dur = if hit_style == "orange_glitch" && i > 0 {
                    HIT_GLITCH_MS
                } else if hit_style == "flash_orange" || hit_style == "orange_glitch" {
                    HIT_FLASH_ORANGE_MS
                } else {
                    HIT_GLITCH_MS
                };
                (start + dur).min(total_ms).max(start + 50)
            } else {
                (w.end_ms + 450).clamp(start + 900, start + 1400).min(total_ms)
            };
            HitMoment {
                start_ms: start,
                end_ms: end,
                word: crate::resolve::strip_timing_tags(&w.word)
                    .trim_matches(|c: char| !c.is_alphanumeric())
                    .to_string(),
            }
        })
        .collect()
}

/// Gaya clipper modern (caption lockup / tanpa grafis): timeline dibangun dari potongan kamera di batas
/// kalimat, grafis hanya aksen sesekali. Gaya kaya grafis tetap memakai struktur beat Gemini.
fn camera_led(style: &ClipStyle) -> bool {
    !style.graphics.enabled || style.typography.mode == "lockup"
}

const ACCENT_MIN_GAP_MS: u32 = 15_000;
const ACCENT_MAX_MS: u32 = 3_200;

/// Keluarga yang isinya teks besar; dobel dengan caption lockup sehingga terasa tidak nyambung.
fn is_text_family(f: CompositionFamily) -> bool {
    matches!(f, CompositionFamily::QuoteSerifOverBlur | CompositionFamily::VignetteTitleCard | CompositionFamily::BadgePills)
}

/// Pilih sedikit beat grafis Gemini (maks. satu per 15 detik, energi tertinggi) sebagai aksen visual.
fn pick_graphic_accents(beats: &[MotionBeat], style: &ClipStyle, total_ms: u32) -> Vec<MotionBeat> {
    let allowed = &style.graphics.families;
    let lockup = style.typography.mode == "lockup";
    let mut cands: Vec<MotionBeat> = beats
        .iter()
        .filter(|b| !crate::pacing::is_breather(b) && b.start_ms >= 1500 && b.start_ms + 1500 <= total_ms)
        .filter_map(|b| {
            let fam = b.family?;
            let fam = if allowed.is_empty() || allowed.contains(&fam) {
                fam
            } else {
                *allowed.iter().find(|f| !(lockup && is_text_family(**f)))?
            };
            let has_text = b.custom.as_ref().is_some_and(|c| c.layers.iter().any(|l| l.text.as_deref().is_some_and(|t| !t.trim().is_empty())));
            if lockup && (is_text_family(fam) || has_text) {
                return None;
            }
            let mut a = b.clone();
            if a.family != Some(fam) {
                a.family = Some(fam);
                a.custom = None;
            }
            a.end_ms = a.end_ms.min(a.start_ms + ACCENT_MAX_MS);
            a.repairs_applied.push("style_accent".to_string());
            (a.end_ms >= a.start_ms + 1200).then_some(a)
        })
        .collect();
    cands.sort_by(|a, b| b.energy.cmp(&a.energy).then(a.start_ms.cmp(&b.start_ms)));
    let max = (total_ms / ACCENT_MIN_GAP_MS).max(1) as usize;
    let mut picked: Vec<MotionBeat> = Vec::new();
    for c in cands {
        if picked.len() < max && picked.iter().all(|p| p.start_ms.abs_diff(c.start_ms) >= ACCENT_MIN_GAP_MS) {
            picked.push(c);
        }
    }
    picked
}

/// Beat punch-in rapat untuk setiap hit frame.
fn hit_beats(hits: &[HitMoment], style: &ClipStyle) -> Vec<MotionBeat> {
    let zoom_text = style.zoom_text_hits();
    let locked = style.camera.punch_zoom <= 1.02 && style.camera.opening_zoom <= 1.02;
    let (z_from, z_to, ease_ms) = if zoom_text {
        // Kinetik zoom_text: close-up ekstrem ke wajah/mulut (bukan zoom AE yang dilunakkan).
        let z = (style.camera.punch_zoom + 0.9).clamp(2.0, 2.4);
        (z * 0.82, z, Some(ZOOM_TEXT_SNAP_MS))
    } else if locked || is_hook_flash_style(&style.effects.hit_style) {
        // Kamera terkunci (Poins body) / flash-glitch: jangan Ken Burns di beat hit.
        (1.0, 1.0, Some(100))
    } else {
        let z = (style.camera.punch_zoom.max(1.06) + 0.08).min(1.28);
        (z, z + 0.03, None)
    };
    hits.iter()
        .enumerate()
        .map(|(i, h)| MotionBeat {
            beat_id: format!("hit_{:02}", i + 1),
            start_ms: h.start_ms,
            end_ms: h.end_ms,
            energy: 9,
            mode: BeatMode::Plain,
            custom: Some(CustomComposition {
                video: VideoTransform {
                    frame: FrameShape::Full,
                    scale_from: z_from,
                    scale_to: z_to,
                    dur_ms: ease_ms.unwrap_or(h.end_ms - h.start_ms),
                    ease: Ease::OutCubic,
                    ..Default::default()
                },
                layers: Vec::new(),
                background: None,
            }),
            repairs_applied: vec![crate::pacing::BREATHER_TAG.to_string(), "style_hit".to_string()],
            ..Default::default()
        })
        .collect()
}

/// Sisipkan beat (hit/aksen) ke timeline kamera: beat kamera yang tertimpa dipotong, timeline tetap bersambung.
fn overlay_beats(beats: &mut Vec<MotionBeat>, inserts: Vec<MotionBeat>) {
    if inserts.is_empty() || beats.is_empty() {
        return;
    }
    let mut out: Vec<MotionBeat> = Vec::new();
    for b in beats.drain(..) {
        let mut segs = vec![(b.start_ms, b.end_ms)];
        for h in &inserts {
            segs = segs
                .into_iter()
                .flat_map(|(a, e)| {
                    let left = (a, e.min(h.start_ms));
                    let right = (a.max(h.end_ms), e);
                    [left, right].into_iter().filter(|(x, y)| y > x)
                })
                .collect();
        }
        for (a, e) in segs.into_iter().filter(|(a, e)| e - a >= 300) {
            out.push(MotionBeat { start_ms: a, end_ms: e, ..b.clone() });
        }
    }
    let inserted = |b: &MotionBeat| b.repairs_applied.iter().any(|r| r == "style_hit" || r == "style_accent");
    out.extend(inserts);
    out.sort_by_key(|b| b.start_ms);
    for i in 1..out.len() {
        let prev_end = out[i - 1].end_ms;
        if out[i].start_ms != prev_end {
            if inserted(&out[i]) {
                out[i - 1].end_ms = out[i].start_ms;
            } else {
                out[i].start_ms = prev_end;
            }
        }
    }
    *beats = out;
}

const HOOK_MIN_MS: u32 = 1800;
const HOOK_MAX_MS: u32 = 3200;
const HOOK_MAX_WORDS: usize = 7;

/// Judul hook: `headline` (hook_headline klip) bila ada, selain itu kalimat pembuka klip.
/// Tampil sampai kalimat pembuka selesai diucapkan (1.8–3.2 detik).
pub fn hook_from_words(words: &[WordTimestamp], headline: Option<&str>) -> Option<crate::spec::HookTitle> {
    let clean = |s: &str| crate::resolve::strip_timing_tags(s).trim().to_string();
    // Klip sering mulai di tengah kata ("le", "ya"): lewati potongan pendek di awal
    let skip = words
        .iter()
        .take(3)
        .take_while(|w| clean(&w.word).chars().filter(|c| c.is_alphanumeric()).count() <= 2)
        .count();
    let words = &words[skip.min(words.len().saturating_sub(1))..];
    let first = words.first()?;
    let mut end_idx = 0;
    for (i, w) in words.iter().enumerate().take(HOOK_MAX_WORDS) {
        end_idx = i;
        if clean(&w.word).ends_with(['.', '?', '!']) {
            break;
        }
    }
    let spoken: Vec<String> = words[..=end_idx].iter().map(|w| clean(&w.word)).filter(|w| !w.is_empty()).collect();
    let text = headline
        .map(|h| h.trim().trim_end_matches('.').trim().to_string())
        .filter(|h| !h.is_empty() && h.chars().count() <= 48)
        .unwrap_or_else(|| spoken.join(" ").trim_end_matches([',', '.']).to_string());
    if text.is_empty() {
        return None;
    }
    let start = first.start_ms.min(400);
    let end = words[end_idx].end_ms.clamp(start + HOOK_MIN_MS, start + HOOK_MAX_MS);
    Some(crate::spec::HookTitle { text: text.to_uppercase(), start_ms: start, end_ms: end })
}

/// Tiap potongan kamera polos ke-`every` menjadi split-screen (tidak bertabrakan dengan hit frame / grafis).
fn pick_split_moments(beats: &[MotionBeat], hits: &[HitMoment], every: usize) -> Vec<TimeRange> {
    let every = every.max(2);
    beats
        .iter()
        .filter(|b| !b.beat_id.starts_with("hit_"))
        .filter(|b| b.repairs_applied.iter().any(|r| r == "style_camera_cut") || crate::pacing::is_breather(b))
        .enumerate()
        .filter(|(k, _)| k % every == 1)
        .map(|(_, b)| b)
        .filter(|b| b.end_ms - b.start_ms >= 1500)
        .filter(|b| hits.iter().all(|h| h.end_ms <= b.start_ms || h.start_ms >= b.end_ms))
        .map(|b| TimeRange { start_ms: b.start_ms, end_ms: b.end_ms })
        .collect()
}

/// Buang elemen yang dilarang gaya (dipanggil lagi setelah layer otomatis ditambahkan).
pub fn enforce_graphics_limits(plan: &mut SemanticMotionPlan, style: &ClipStyle) {
    for beat in plan.beats.iter_mut() {
        if !style.graphics.annotations {
            beat.annotations.clear();
        }
        if !style.graphics.micro_items {
            beat.micro_items.clear();
        }
    }
    if !style.graphics.sfx {
        for beat in plan.beats.iter_mut() {
            beat.sfx = None;
            beat.audio_sfx = None;
            for t in [&mut beat.enter_transition, &mut beat.exit_transition].into_iter().flatten() {
                t.sfx = None;
            }
            for m in beat.micro_items.iter_mut() {
                m.sfx = None;
            }
            for a in beat.annotations.iter_mut() {
                a.sfx = None;
            }
        }
    }
}

/// Kata penekanan dari Gemini (per beat) untuk tipografi lockup.
fn collect_emphasis(plan: &SemanticMotionPlan) -> Vec<String> {
    let mut out: Vec<String> = plan.emphasis_words.clone();
    for b in &plan.beats {
        if let Some(c) = &b.content {
            for w in &c.emphasis_words {
                let w = crate::resolve::strip_timing_tags(w).trim().to_string();
                if !w.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(&w)) {
                    out.push(w);
                }
            }
        }
    }
    out
}

/// Beat tanpa grafis yang memotong klip di batas kalimat; framing bergantian lebar ↔ punch-in.
fn camera_cut_beats(words: &[WordTimestamp], total_ms: u32, style: &ClipStyle) -> Vec<MotionBeat> {
    let (min, max) = (style.camera.cut_min_ms, style.camera.cut_max_ms);
    let target = (min + max) / 2;
    let mut cuts = vec![0u32];
    let mut last = 0u32;
    for pair in words.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        let len = a.end_ms.saturating_sub(last);
        let pause = b.start_ms.saturating_sub(a.end_ms);
        let sentence = a.word.trim_end().ends_with(['.', '!', '?']);
        // Cut Teks: utamakan batas kalimat/jeda nyata agar potongan sinkron ganti lockup teks
        // (bukan koma di tengah frasa). Comma hanya bila shot sudah ≥ target.
        let hard = sentence || pause > 400;
        let soft = pause > 220 || a.word.ends_with(',');
        if len >= max || (len >= target && hard) || (len >= min && hard) || (len >= target && soft && pause > 280) {
            // Cut di awal frasa berikutnya agar framing baru = teks baru.
            let at = if pause >= 80 {
                b.start_ms.saturating_sub(40)
            } else {
                a.end_ms
            };
            cuts.push(at);
            last = at;
        }
    }
    if words.is_empty() {
        let mut t = target;
        while t + min < total_ms {
            cuts.push(t);
            t += target;
        }
    }
    let n = cuts.len();
    if n > 1 && total_ms.saturating_sub(cuts[n - 1]) < min && total_ms.saturating_sub(cuts[n - 2]) <= max {
        cuts.pop();
    }
    cuts.push(total_ms.max(cuts.last().copied().unwrap_or(0) + 1));

    let is_crimson = style.typography.text_anim == "crimson_cinema";
    cuts.windows(2)
        .enumerate()
        .map(|(k, w)| MotionBeat {
            beat_id: if is_crimson {
                format!("cc_cut_{:03}", k + 1)
            } else {
                format!("cut_{:03}", k + 1)
            },
            start_ms: w[0],
            end_ms: w[1],
            energy: if is_crimson && k % 3 == 2 { 8 } else { 5 },
            mode: BeatMode::Plain,
            custom: Some(if is_crimson {
                crimson_cinema_composition(k, w[1].saturating_sub(w[0]), style.camera.punch_zoom)
            } else if style.jump_cut() {
                cut_composition(k, style, w[1] - w[0], 1.0)
            } else {
                drift_composition(k, style.camera.punch_zoom)
            }),
            repairs_applied: vec![crate::pacing::BREATHER_TAG.to_string(), "style_camera_cut".to_string()],
            ..Default::default()
        })
        .collect()
}

/// Koreografi kamera Crimson Cinema (1:1 referensi sinematik):
/// - Beat 0 (Hook): diam bersih 1.00x agar animasi slide-up & bar merah terbaca tegas.
/// - Beat k%3==1: dorongan halus 1.00x → 1.08x membangun tensi.
/// - Beat k%3==2: zoom-in klimaks dramatis 1.08x → 1.34x sepanjang beat (InOutSine).
/// - Beat k%3==0 (k>0): snap-back tegas 260ms 1.34x → 1.00x (OutCubic), lalu tenang di 1.00x.
fn crimson_cinema_composition(k: usize, dur_ms: u32, punch: f32) -> CustomComposition {
    let climax = (punch + 0.06).clamp(1.26, 1.36);
    let (from, to, ease_ms, ease) = if k == 0 {
        (1.0, 1.0, 100u32, Ease::Linear)
    } else if k % 3 == 1 {
        (1.0, 1.08, dur_ms.max(400), Ease::InOutSine)
    } else if k % 3 == 2 {
        (1.08, climax, dur_ms.max(600), Ease::InOutSine)
    } else {
        (climax, 1.0, 260u32, Ease::OutCubic)
    };
    CustomComposition {
        video: VideoTransform {
            frame: FrameShape::Full,
            scale_from: from,
            scale_to: to,
            dur_ms: ease_ms,
            ease,
            ..Default::default()
        },
        layers: Vec::new(),
        background: None,
    }
}

/// Framing per potongan (jump cut).
/// Podcast calm (`text_anim=calm_rise`): scale tetap overscan (~1.10) —
/// variasi komposisi lewat pan teks, bukan step zoom 0.90↔1.08.
/// Style lain (kinetik, AE, …): wide ↔ punch bergantian.
/// `hold_z` = lantai zoom setelah opening. `push_cut` = dorongan pelan di dalam potongan.
fn cut_composition(k: usize, style: &ClipStyle, dur_ms: u32, hold_z: f32) -> CustomComposition {
    let hold = hold_z.clamp(1.0, 1.35);
    let p = style.camera.punch_zoom.clamp(1.0, 1.15);
    let calm_pan = style.uses_calm_text_motion();
    let (z_from, z_to, ease_ms, ease) = if calm_pan {
        // Overscan konstan agar pan ±4.6% tidak membuka tepi; tanpa step zoom.
        // Bila hold dari opening_zoom (>1.12), tahan di lantai itu — jangan clamp
        // ke 1.12 yang lebih kecil (panic f32::clamp min>max).
        let lo = hold.max(1.08);
        let hi = lo.max(1.12).min(1.35);
        let z = (hold * p.max(1.08)).clamp(lo, hi);
        (z, z, 100u32, Ease::Linear)
    } else {
        let wide = hold;
        let punch = (hold * p).clamp(hold, 1.35);
        let z = if k % 2 == 0 { wide } else { punch };
        let push = style.camera.mode == "push_cut";
        (
            z,
            if push { (z + 0.035).min(1.38) } else { z },
            if push { dur_ms.max(100) } else { 100 },
            if push { Ease::InOutSine } else { Ease::Linear },
        )
    };
    CustomComposition {
        video: VideoTransform {
            frame: FrameShape::Full,
            scale_from: z_from,
            scale_to: z_to,
            dur_ms: ease_ms,
            ease,
            ..Default::default()
        },
        layers: Vec::new(),
        background: None,
    }
}

/// Dorongan berkecepatan konstan yang menyambung antar beat (smooth + caption_behind).
fn soft_push_composition(from: f32, dur_ms: u32) -> (CustomComposition, f32) {
    let from = from.clamp(1.0, 1.35);
    let to = (from + 0.012 * dur_ms as f32 / 1000.0).min(1.35);
    (
        CustomComposition {
            video: VideoTransform {
                frame: FrameShape::Full,
                scale_from: from,
                scale_to: to,
                dur_ms: dur_ms.max(100),
                ease: Ease::Linear,
                ..Default::default()
            },
            layers: Vec::new(),
            background: None,
        },
        to,
    )
}

/// `punch ≤ 1.02` → kamera statis (Poins setelah opening). Di atas itu: Ken Burns ringan.
fn drift_composition(k: usize, punch: f32) -> CustomComposition {
    let (from, to) = if punch <= 1.02 {
        (1.0, 1.0)
    } else if k % 2 == 0 {
        (1.0, 1.0 + (punch - 1.0).clamp(0.02, 0.06))
    } else {
        (1.0 + (punch - 1.0).clamp(0.02, 0.08), 1.02)
    };
    CustomComposition {
        video: VideoTransform {
            frame: FrameShape::Full,
            scale_from: from,
            scale_to: to,
            dur_ms: if (from - to).abs() < 0.001 { 100 } else { 2500 },
            ease: Ease::InOutSine,
            ..Default::default()
        },
        layers: Vec::new(),
        background: None,
    }
}

/// Zoom-in sekali di awal (OutCubic), lalu tahan di `z`.
fn opening_composition(z: f32, dur_ms: u32) -> CustomComposition {
    CustomComposition {
        video: VideoTransform {
            frame: FrameShape::Full,
            scale_from: 1.0,
            scale_to: z,
            dur_ms: dur_ms.max(100),
            ease: Ease::OutCubic,
            ..Default::default()
        },
        layers: Vec::new(),
        background: None,
    }
}

fn hold_composition(z: f32) -> CustomComposition {
    CustomComposition {
        video: VideoTransform {
            frame: FrameShape::Full,
            scale_from: z,
            scale_to: z,
            dur_ms: 100,
            ease: Ease::Linear,
            ..Default::default()
        },
        layers: Vec::new(),
        background: None,
    }
}

/// Sisipkan beat zoom pembuka 0→`opening_ms`, lalu lanjut di lantai zoom `z`
/// (push_cut/jump_cut reframe di atas `z`; smooth = soft push terus-menerus).
fn apply_opening_zoom(beats: &mut Vec<MotionBeat>, style: &ClipStyle) {
    let z = style.camera.opening_zoom.clamp(1.0, 1.35);
    let oms = style.camera.opening_ms;
    if z <= 1.02 || oms < 200 || beats.is_empty() {
        return;
    }
    let oms = oms.clamp(200, 3500);
    let first = &mut beats[0];
    let start = first.start_ms;
    let end = first.end_ms;
    let rebase = |beats: &mut [MotionBeat], from: usize, start_z: f32| {
        let mut k = 0usize;
        let mut zc = start_z;
        for b in beats.iter_mut().skip(from) {
            let dur = b.end_ms.saturating_sub(b.start_ms);
            b.custom = Some(if style.jump_cut() {
                cut_composition(k, style, dur, z)
            } else if style.typography.caption_behind {
                let (c, to) = soft_push_composition(zc, dur);
                zc = to;
                c
            } else {
                hold_composition(z)
            });
            if !b.repairs_applied.iter().any(|r| r == "style_opening_hold") {
                b.repairs_applied.push("style_opening_hold".into());
            }
            k += 1;
        }
    };
    if end <= start + oms + 150 {
        first.custom = Some(opening_composition(z, end.saturating_sub(start).max(100)));
        if !first.repairs_applied.iter().any(|r| r == "style_opening_zoom") {
            first.repairs_applied.push("style_opening_zoom".into());
        }
        rebase(beats, 1, z);
        return;
    }
    let mut rest = first.clone();
    rest.beat_id = format!("{}_hold", first.beat_id);
    rest.start_ms = start + oms;
    rest.end_ms = end;
    let mut zc = z;
    rest.custom = Some(if style.jump_cut() {
        cut_composition(0, style, end.saturating_sub(start + oms), z)
    } else if style.typography.caption_behind {
        let (c, to) = soft_push_composition(zc, end.saturating_sub(start + oms));
        zc = to;
        c
    } else {
        hold_composition(z)
    });
    rest.repairs_applied.push("style_opening_hold".into());

    first.end_ms = start + oms;
    first.custom = Some(opening_composition(z, oms));
    first.repairs_applied.push("style_opening_zoom".into());

    beats.insert(1, rest);
    rebase(beats, 2, zc);
}

/// Saat caption/lockup: punch kamera pelan ke wajah pada kata penekanan (ikuti pembicara).
/// Face-follow crop mengisi pan; keyframe hanya menambah zoom soft di momen teks.
fn apply_caption_follow_camera(beats: &mut [MotionBeat], words: &[WordTimestamp], style: &ClipStyle) {
    // Kamera terkunci (Poins hook body): tanpa soft punch keyframe.
    if style.camera.punch_zoom <= 1.02 && style.camera.opening_zoom <= 1.02 {
        return;
    }
    if !style.typography.caption_behind || beats.is_empty() || words.is_empty() {
        return;
    }
    let base = style.camera.opening_zoom.max(style.camera.punch_zoom).clamp(1.0, 1.3);
    let stop = [
        "yang", "dan", "di", "ke", "dari", "itu", "ini", "ada", "juga", "udah", "sudah", "buat", "pada", "dengan",
        "the", "and", "for", "that", "this", "with", "from", "into", "about",
    ];
    let mut since = 0i32;
    let mut n = 0usize;
    for w in words {
        let clean: String = w
            .word
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
            .to_lowercase();
        if clean.chars().count() < 4 || stop.contains(&clean.as_str()) {
            continue;
        }
        since += 1;
        if since < 5 {
            continue;
        }
        since = 0;
        let Some(beat) = beats
            .iter_mut()
            .find(|b| w.start_ms >= b.start_ms && w.start_ms < b.end_ms)
        else {
            continue;
        };
        // Skip beat opening murni
        if beat.repairs_applied.iter().any(|r| r == "style_opening_zoom") && beat.end_ms - beat.start_ms <= style.camera.opening_ms + 50
        {
            continue;
        }
        let t = (w.start_ms.saturating_sub(beat.start_ms) as f32) / 1000.0;
        if beat.camera_keyframes.iter().any(|k| (k.t - t).abs() < 0.35) {
            continue;
        }
        let beat_zoom = beat
            .custom
            .as_ref()
            .map(|c| c.video.scale_from)
            .unwrap_or(base)
            .clamp(1.0, 1.35);
        let punch = (beat_zoom * 1.05).min(1.38);
        beat.camera_keyframes.push(crate::spec::CameraKeyframe {
            t,
            zoom: punch,
            x: 0.0,
            y: 0.0,
            ..Default::default()
        });
        if !beat.repairs_applied.iter().any(|r| r == "style_caption_follow") {
            beat.repairs_applied.push("style_caption_follow".into());
        }
        n += 1;
        if n >= 10 {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(n: u32) -> Vec<WordTimestamp> {
        (0..n)
            .map(|i| WordTimestamp {
                word: if i % 8 == 7 { "kesal.".into() } else { "kata".into() },
                start_ms: i * 400,
                end_ms: i * 400 + 340,
            })
            .collect()
    }

    #[test]
    fn builtins_parse_and_are_sane() {
        let all = builtin_styles();
        assert_eq!(all.len(), BUILTIN_JSON.len());
        for mut s in all.clone() {
            let before = s.clone();
            s.sanitize();
            assert_eq!(s, before, "gaya bawaan {} harus sudah valid", before.id);
        }
        assert!(all.iter().any(|s| s.id == DEFAULT_STYLE_ID));
    }

    #[test]
    fn quote_serif_kinetic_card_v2_round_trips_without_dropping_keys() {
        let raw = include_str!("../styles/quote_serif_kinetic_card.json");
        let mut s: ClipStyle = serde_json::from_str(raw).expect("parse v2 json");
        s.sanitize();
        let v = serde_json::to_value(&s).expect("serialize v2");
        assert_eq!(v.get("version").and_then(|x| x.as_u64()), Some(2));
        assert!(v.get("text_primitives").is_some(), "text_primitives harus dipertahankan");
        assert!(v.get("text_timeline").and_then(|x| x.as_array()).is_some_and(|a| a.len() == 9));
        let typo = v.get("typography").expect("typography");
        assert!(typo.get("fonts").is_some(), "typography.fonts");
        assert!(typo.get("sizes_relative_to_card_width").is_some(), "sizes_relative_to_card_width");
        assert!(
            typo.get("pacing").and_then(|p| p.get("phrase_accumulation")).is_some(),
            "pacing.phrase_accumulation"
        );
        assert!(typo.get("keyword_choice").is_some(), "keyword_choice");
        assert!(v.get("layout").and_then(|l| l.get("card")).is_some(), "layout.card");
        assert!(v.get("transitions").and_then(|t| t.get("letter_wipe")).is_some(), "transitions.letter_wipe");
        assert_eq!(s.effective_end_fade_ms(), 330);
    }

    #[test]
    fn sanitize_clamps_learned_values() {
        let mut s: ClipStyle = serde_json::from_value(serde_json::json!({
            "id": "Gaya Podcast Gelap!", "name": "",
            "camera": { "mode": "zoomy", "punch_zoom": 9.0, "framing": "fisheye" },
            "typography": { "mode": "lockup", "emphasis_font": "Comic Sans", "emphasis_size": 999, "color": "white" },
            "grade": { "preset": "matrix", "vignette": 4 }
        }))
        .unwrap();
        s.sanitize();
        assert_eq!(s.id, "gaya_podcast_gelap");
        assert_eq!(s.camera.mode, "smooth");
        assert_eq!(s.camera.punch_zoom, 1.28);
        assert_eq!(s.camera.framing, None);
        assert_eq!(s.typography.emphasis_font, "Montserrat Black");
        assert_eq!(s.typography.emphasis_size, 200.0);
        assert_eq!(s.typography.color, "#FFFFFF");
        assert_eq!(s.grade.preset, "none");
        assert_eq!(s.grade.vignette, 1.0);
    }

    #[test]
    fn poins_opening_zoom_then_soft_follow() {
        let lib = StyleLibrary::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../seed/styles"));
        let mut s = lib.get("poins_smooth_oranye").expect("template poins");
        let before = s.clone();
        s.sanitize();
        assert_eq!(s, before, "poins_smooth_oranye harus sudah valid");
        assert!((s.camera.opening_zoom - 1.12).abs() < 1e-4);
        assert_eq!(s.camera.opening_ms, 900);
        assert!((s.camera.punch_zoom - 1.0).abs() < 1e-4);
        assert_eq!(s.camera.mode, "smooth");
        assert_eq!(s.typography.layout, "stacked");
        assert_eq!(s.typography.align, "right");
        assert!(s.typography.caption_behind);
        assert!((s.typography.position_y - 0.48).abs() < 1e-4);
        assert!((s.typography.reveal_scale - 0.35).abs() < 1e-4);
        assert_eq!(s.grade.right_shadow_fade_ms, 1000);
        assert!((s.grade.right_shadow - 0.7).abs() < 1e-4);
        assert!(s.grade.intensity <= 0.25, "grade ringan agar tidak pecah");
        assert!(s.grade.grain < 0.01, "grain off — noise+shadow invert bikin berbintik");
        assert_eq!(s.effects.hit_frames, 0);
        assert_eq!(s.effects.hit_style, "none");

        let mut plan = SemanticMotionPlan::default();
        apply_to_plan(&mut plan, &s, &words(40));
        assert!(plan.beats.len() >= 2, "opening split + soft push");
        let open = plan.beats[0].custom.as_ref().unwrap();
        assert!((open.video.scale_from - 1.0).abs() < 1e-4);
        assert!((open.video.scale_to - 1.12).abs() < 1e-4);
        assert_eq!(plan.beats[0].end_ms - plan.beats[0].start_ms, 900);
        assert!(plan.beats[0].repairs_applied.iter().any(|r| r == "style_opening_zoom"));
        let hold = plan.beats[1].custom.as_ref().unwrap();
        assert!((hold.video.scale_from - 1.12).abs() < 1e-4);
        assert!(hold.video.scale_to > hold.video.scale_from + 0.02, "soft push setelah opening");
        assert!(
            plan.beats.iter().any(|b| b.repairs_applied.iter().any(|r| r == "style_caption_follow")),
            "kamera ikut punch saat teks penekanan"
        );
        assert!(
            plan.beats.iter().any(|b| !b.camera_keyframes.is_empty()),
            "caption-follow menulis camera_keyframes"
        );
    }

    #[test]
    fn poins_hook_flash_glitch_is_locked_with_orange_hits() {
        let lib = StyleLibrary::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../seed/styles"));
        let mut s = lib.get("poins_hook_flash_glitch").expect("template poins hook");
        let before = s.clone();
        s.sanitize();
        assert_eq!(s, before, "poins_hook_flash_glitch harus sudah valid");
        assert!((s.camera.punch_zoom - 1.0).abs() < 1e-4);
        assert!(s.camera.opening_zoom <= 1.02);
        assert_eq!(s.effects.hit_style, "orange_glitch");
        assert_eq!(s.effects.hit_frames, 3);
        assert!(s.graphics.sfx);
        assert!(s.typography.uppercase && s.typography.emphasis_uppercase);
        assert!(s.typography.reveal_scale < 0.05);
        assert_eq!(s.typography.align, "right");
        assert!((s.typography.position_y - 0.46).abs() < 1e-4);
        assert!((s.grade.right_shadow - 0.7).abs() < 1e-4);

        let mut plan = SemanticMotionPlan::default();
        apply_to_plan(&mut plan, &s, &words(80));
        assert!(
            plan.hit_moments.len() >= 2,
            "flash + glitch hits: {:?}",
            plan.hit_moments.len()
        );
        let flash = &plan.hit_moments[0];
        assert!(
            flash.end_ms - flash.start_ms <= 300,
            "flash oranye ~270ms, got {}",
            flash.end_ms - flash.start_ms
        );
        if plan.hit_moments.len() >= 2 {
            let g = &plan.hit_moments[1];
            assert!(
                g.end_ms - g.start_ms <= 120,
                "glitch ~100ms, got {}",
                g.end_ms - g.start_ms
            );
        }
        assert!(
            plan.beats.iter().all(|b| b.camera_keyframes.is_empty()),
            "kamera terkunci: tanpa caption-follow keyframes"
        );
        let open_z = plan.beats[0]
            .custom
            .as_ref()
            .map(|c| c.video.scale_to)
            .unwrap_or(1.0);
        assert!((open_z - 1.0).abs() < 0.02, "tanpa opening zoom, got {open_z}");
    }

    #[test]
    fn podcast_calm_blurfade_is_locked_cut_with_side_vignette() {
        let lib = StyleLibrary::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../seed/styles"));
        let mut s = lib.get("podcast_calm_blurfade").expect("template podcast_calm_blurfade");
        let before = s.clone();
        s.sanitize();
        assert_eq!(s, before, "podcast_calm_blurfade harus sudah valid");
        assert_eq!(s.camera.mode, "jump_cut");
        // Overscan 1.10 untuk headroom pan; cut 3.6–5.6s; opening push.
        assert!((s.camera.punch_zoom - 1.10).abs() < 1e-4, "overscan, got {}", s.camera.punch_zoom);
        assert_eq!((s.camera.cut_min_ms, s.camera.cut_max_ms), (3600, 5600));
        assert!((s.camera.opening_zoom - 1.14).abs() < 1e-4);
        assert_eq!(s.camera.opening_ms, 3100);
        assert_eq!(s.typography.layout, "build");
        assert!(s.typography.reveal_scale < 0.05, "naik+blur-fade, tanpa pop scale");
        assert_eq!(s.camera.framing.as_deref(), Some("crop"));
        // Shadow lebih lembut (ukur ssstik ≈ −33% sisi / hampir tanpa vignette tetap).
        assert!((s.grade.side_vignette - 0.10).abs() < 1e-4);
        assert!((s.grade.top_shadow - 0.35).abs() < 1e-4);
        assert_eq!(s.grade.top_shadow_fade_ms, 900);
        assert!((s.grade.text_side_shadow - 0.36).abs() < 1e-4);
        assert!(s.grade.right_shadow < 0.01);
        assert!((s.grade.grain).abs() < 1e-4);
        assert_eq!(s.typography.align, "auto");
        assert!((s.typography.position_y - 0.52).abs() < 1e-4);
        assert_eq!(s.effects.hit_frames, 0);
        assert_eq!(s.effects.hit_style, "none");
        // Calm: scale konstan overscan di tiap cut (bukan step wide↔punch).
        let a = cut_composition(0, &s, 4000, 1.0).video.scale_from;
        let b = cut_composition(1, &s, 4000, 1.0).video.scale_from;
        assert!((a - 1.10).abs() < 1e-4 && (b - a).abs() < 1e-4, "calm overscan flat, got {a}/{b}");
    }

    #[test]
    fn podcast_text_anim_is_unique_per_template() {
        let lib = StyleLibrary::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../seed/styles"));
        let mut calm = lib.get("podcast_calm_blurfade").expect("calm");
        calm.sanitize();
        assert_eq!(calm.typography.text_anim, "calm_rise");
        assert!(calm.uses_calm_text_motion(), "calm → rise+blur-fade+exit");

        for id in ["podcast_kinetik_grid", "podcast_kinetik_grid_v2", "podcast_kinetik_result"] {
            let mut s = lib.get(id).unwrap_or_else(|| panic!("template {id}"));
            s.sanitize();
            assert_eq!(s.typography.text_anim, "word_blur", "{id}");
            assert!(
                !s.uses_calm_text_motion(),
                "{id}: harus word_blur bawaan, bukan calm_rise"
            );
            assert!(s.typography.reveal_scale < 0.05, "{id}: tanpa pop scale");
        }
        let mut g1 = lib.get("podcast_kinetik_grid").unwrap();
        g1.sanitize();
        assert_eq!(g1.name, "Podcast Kinetik Grid 1");
        assert_eq!(g1.cut_flash_every(), 0, "Grid 1 klasik: tanpa cut flash");
        assert!(g1.zoom_text_hits());
        let mut g2 = lib.get("podcast_kinetik_grid_v2").unwrap();
        g2.sanitize();
        assert_eq!(g2.name, "Podcast Kinetik Grid 2");
        assert_eq!(g2.cut_flash_every(), 3, "Grid 2: flash tiap cut ke-3");
        assert!(g2.zoom_text_hits());
    }

    #[test]
    fn word_stack_template_picks_spaced_text_cards_on_whole_sentences() {
        let lib = StyleLibrary::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../seed/styles"));
        let s = lib.get("word_stack_cinematic").expect("template word_stack_cinematic");
        assert_eq!((s.typography.layout.as_str(), s.camera.framing.as_deref()), ("build", Some("frame_3x4")));
        assert!(FONTS.contains(&s.typography.emphasis_font.as_str()) && FONTS.contains(&s.typography.support_font.as_str()));
        assert_eq!(s.typography.palette.len(), 8);

        // Kalimat 4 kata (1.2 s) dipisah jeda 0.8 s, 40 detik
        let mut w = Vec::new();
        let mut t = 0u32;
        for i in 0..80u32 {
            let end_sentence = i % 4 == 3;
            w.push(WordTimestamp { word: if end_sentence { "akhir.".into() } else { "kata".into() }, start_ms: t, end_ms: t + 250 });
            t += if end_sentence { 1100 } else { 300 };
        }
        let total = t;
        let mut plan = SemanticMotionPlan::default();
        apply_to_plan(&mut plan, &s, &w);
        let cards = &plan.card_moments;
        assert!(cards.len() >= 2, "{cards:?}");
        assert!(cards[0].start_ms > 0, "kalimat pertama (hook) bukan kartu");
        assert!(cards.windows(2).all(|c| c[1].start_ms >= c[0].start_ms + 15_000));
        for c in cards {
            assert!(w.iter().filter(|x| x.start_ms >= c.start_ms && x.end_ms <= c.end_ms).count() == 4, "satu kalimat utuh");
            assert!(c.end_ms + 1500 <= total);
        }
        assert!(pick_card_moments(&w, 0, total, &[]).is_empty());
    }

    #[test]
    fn seed_templates_are_valid_and_hook_uses_opening_sentence() {
        let lib = StyleLibrary::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../seed/styles"));
        for id in ["podcast_sorotan", "clipper_hook_oranye"] {
            let s = lib.get(id).unwrap_or_else(|| panic!("template {id} tidak ada"));
            assert!(s.camera.split_screen && s.is_lockup());
            assert!(FONTS.contains(&s.typography.emphasis_font.as_str()), "{id}: font tidak dikenal");
        }
        let hooked = lib.get("clipper_hook_oranye").unwrap();
        assert_eq!(hooked.typography.accent_style, "serif");
        assert_eq!(hooked.typography.accent_font.as_deref(), Some("DM Serif Display"));

        let w: Vec<WordTimestamp> = ["Nge-save", "nama", "anak?", "CV?", "Iya", "beneran"]
            .iter()
            .enumerate()
            .map(|(i, x)| WordTimestamp { word: x.to_string(), start_ms: 200 + i as u32 * 300, end_ms: 450 + i as u32 * 300 })
            .collect();
        let h = hook_from_words(&w, None).unwrap();
        assert_eq!(h.text, "NGE-SAVE NAMA ANAK?");
        assert!(h.end_ms - h.start_ms >= HOOK_MIN_MS && h.end_ms - h.start_ms <= HOOK_MAX_MS);
        assert_eq!(hook_from_words(&w, Some("Kenapa nama anak disimpan?")).unwrap().text, "KENAPA NAMA ANAK DISIMPAN?");

        let mut plan = SemanticMotionPlan::default();
        apply_to_plan(&mut plan, &hooked, &words(80));
        let hook_end = plan.hook_title.as_ref().unwrap().end_ms;
        assert!(plan.split_moments.iter().all(|s| s.start_ms >= hook_end));

        let mut often = lib.get("podcast_sorotan").unwrap();
        let mut plan_a = SemanticMotionPlan::default();
        apply_to_plan(&mut plan_a, &often, &words(120));
        often.camera.split_every = 6;
        let mut plan_b = SemanticMotionPlan::default();
        apply_to_plan(&mut plan_b, &often, &words(120));
        assert!(plan_a.split_moments.len() > plan_b.split_moments.len());
    }

    #[test]
    fn learned_json_is_tolerant() {
        let v = serde_json::json!({
            "name": "Podcast Hangat",
            "graphics": { "enabled": true, "families": ["badge_pills", "laser_beam"] },
            "camera": { "mode": "jump_cut", "cut_min_ms": 1800.6, "cut_max_ms": "lama" },
            "typography": { "mode": 3, "emphasis_size": 150.0 },
            "grade": { "preset": "warm_cinematic" }
        });
        let s = style_from_learned_json(v, None, Some("ref.mp4".into())).unwrap();
        let odd = serde_json::json!({
            "name": ["Gaya", "Aneh"], "director_notes": ["Satu.", "Dua."],
            "camera": { "framing": ["letterbox"], "punch_zoom": "1.3x" },
            "typography": { "uppercase": "true", "emphasis_size": "140" },
            "grade": { "vignette": [0.3] }
        });
        let o = style_from_learned_json(odd, None, None).unwrap();
        assert_eq!(o.id, "gaya_aneh");
        assert_eq!(o.director_notes, "Satu. Dua.");
        assert_eq!(o.camera.framing.as_deref(), Some("letterbox"));
        assert!((o.camera.punch_zoom - 1.28).abs() < 1e-4);
        assert!(o.typography.uppercase);
        assert_eq!(o.typography.emphasis_size, 140.0);
        assert_eq!(o.grade.vignette, 0.0);
        assert_eq!(s.id, "podcast_hangat");
        assert_eq!(s.source, "learned");
        assert_eq!(s.graphics.families, vec![CompositionFamily::BadgePills]);
        assert_eq!(s.camera.cut_min_ms, 1801);
        assert_eq!(s.camera.cut_max_ms, 4500);
        assert_eq!(s.typography.mode, "karaoke");
        assert_eq!(s.grade.preset, "warm_cinematic");
        assert!(learn_style_prompt(&ReferenceStats { duration_s: 30.0, cut_count: 9, frame_times_s: vec![1.0, 2.0], ..Default::default() }, Some("X")).contains("\"X\""));
    }

    #[test]
    fn no_graphics_style_produces_clean_jump_cuts() {
        let style = builtin_styles().into_iter().find(|s| s.id == "premium_podcast").unwrap();
        let mut plan = SemanticMotionPlan {
            beats: vec![MotionBeat {
                beat_id: "g1".into(),
                start_ms: 0,
                end_ms: 20_000,
                family: Some(CompositionFamily::BadgePills),
                content: Some(crate::spec::BeatContent { emphasis_words: vec!["kesal".into()], ..Default::default() }),
                ..Default::default()
            }],
            ..Default::default()
        };
        let w = words(60);
        apply_to_plan(&mut plan, &style, &w);
        assert!(plan.beats.len() >= 5);
        assert!(plan.beats.iter().all(|b| b.mode == BeatMode::Plain && b.family.is_none() && b.micro_items.is_empty()));
        assert!(plan.beats.iter().all(|b| b.end_ms - b.start_ms <= style.camera.cut_max_ms + 400));
        let zooms: Vec<f32> = plan.beats.iter().map(|b| b.custom.as_ref().unwrap().video.scale_from).collect();
        assert!(zooms.windows(2).all(|z| (z[0] - z[1]).abs() > 0.05), "framing harus berganti tiap potongan: {zooms:?}");
        assert_eq!(plan.emphasis_words, vec!["kesal".to_string()]);
        assert_eq!(plan.clip_style.as_ref().map(|s| s.id.as_str()), Some("premium_podcast"));
    }

    #[test]
    fn hit_frames_are_spread_and_cut_into_camera_beats() {
        let style = builtin_styles().into_iter().find(|s| s.id == "premium_podcast").unwrap();
        let w: Vec<WordTimestamp> = (0..100u32)
            .map(|i| WordTimestamp {
                word: match i % 12 { 5 => "penghasilan".into(), 11 => "kesal.".into(), _ => "kata".into() },
                start_ms: i * 400,
                end_ms: i * 400 + 340,
            })
            .collect();
        let mut plan = SemanticMotionPlan {
            beats: vec![MotionBeat { beat_id: "g1".into(), start_ms: 0, end_ms: 40_000, ..Default::default() }],
            emphasis_words: vec!["penghasilan".into()],
            ..Default::default()
        };
        apply_to_plan(&mut plan, &style, &w);
        assert_eq!(plan.hit_moments.len(), 2);
        let (a, b) = (&plan.hit_moments[0], &plan.hit_moments[1]);
        assert!(b.start_ms - a.start_ms >= HIT_MIN_GAP_MS);
        assert!(plan.hit_moments.iter().all(|h| h.word == "penghasilan" && h.end_ms - h.start_ms >= 900));
        let hit_beats: Vec<_> = plan.beats.iter().filter(|b| b.beat_id.starts_with("hit_")).collect();
        assert_eq!(hit_beats.len(), 2);
        for pair in plan.beats.windows(2) {
            assert_eq!(pair[0].end_ms, pair[1].start_ms, "beat harus bersambung");
        }
        assert!(plan.split_moments.iter().all(|s| plan.hit_moments.iter().all(|h| h.end_ms <= s.start_ms || h.start_ms >= s.end_ms)));
        assert!(!plan.split_moments.is_empty());
    }

    #[test]
    fn zoom_text_hits_show_phrase_and_zoom_hard() {
        let mut style = builtin_styles().into_iter().find(|s| s.id == "premium_podcast").unwrap();
        style.effects.hit_style = "zoom_text".into();
        style.camera.mode = "push_cut".into();
        style.sanitize();
        assert!(style.zoom_text_hits() && style.jump_cut());
        let w: Vec<WordTimestamp> = (0..100u32)
            .map(|i| WordTimestamp {
                word: match i % 12 { 4 => "dikisah".into(), 5 => "penghasilan".into(), 11 => "kesal.".into(), _ => "kata".into() },
                start_ms: i * 400,
                end_ms: i * 400 + 340,
            })
            .collect();
        let mut plan = SemanticMotionPlan {
            beats: vec![MotionBeat { beat_id: "g1".into(), start_ms: 0, end_ms: 40_000, ..Default::default() }],
            emphasis_words: vec!["penghasilan".into()],
            ..Default::default()
        };
        apply_to_plan(&mut plan, &style, &w);
        assert!(!plan.hit_moments.is_empty());
        assert!(plan.hit_moments.iter().all(|h| h.word == "dikisah penghasilan"));
        let hit = plan.beats.iter().find(|b| b.beat_id.starts_with("hit_")).unwrap();
        let vt = &hit.custom.as_ref().unwrap().video;
        assert!(
            vt.scale_to >= 2.0 && vt.scale_to <= 2.4 && vt.scale_from < vt.scale_to,
            "zoom_text harus close-up keras, got {}→{}",
            vt.scale_from,
            vt.scale_to
        );
        let cut = plan.beats.iter().find(|b| b.beat_id.starts_with("cut_")).unwrap();
        let cv = &cut.custom.as_ref().unwrap().video;
        assert!(cv.scale_to > cv.scale_from);
    }

    #[test]
    fn lockup_style_with_graphics_keeps_only_sparse_non_text_accents() {
        let mut style = builtin_styles().into_iter().find(|s| s.id == "premium_podcast").unwrap();
        style.graphics.enabled = true;
        style.graphics.families = vec![CompositionFamily::QuoteSerifOverBlur, CompositionFamily::HandCircleEmphasis];
        let beats: Vec<MotionBeat> = (0..15u32)
            .map(|i| MotionBeat {
                beat_id: format!("g{i}"),
                start_ms: i * 3000,
                end_ms: i * 3000 + 3000,
                energy: (i % 5) as u8 + 3,
                mode: BeatMode::Custom,
                family: Some(if i % 2 == 0 { CompositionFamily::QuoteSerifOverBlur } else { CompositionFamily::HandCircleEmphasis }),
                ..Default::default()
            })
            .collect();
        let mut plan = SemanticMotionPlan { beats, ..Default::default() };
        apply_to_plan(&mut plan, &style, &words(112));
        let accents: Vec<_> = plan.beats.iter().filter(|b| b.family.is_some()).collect();
        assert!(!accents.is_empty() && accents.len() <= 3, "aksen harus jarang: {}", accents.len());
        assert!(accents.iter().all(|b| b.family == Some(CompositionFamily::HandCircleEmphasis)));
        let spans: Vec<(u32, u32)> = plan.beats.iter().map(|b| (b.start_ms, b.end_ms)).collect();
        // celah < 300 ms sebelum hit frame boleh ditutup oleh aksen
        assert!(accents.iter().all(|b| b.end_ms - b.start_ms <= ACCENT_MAX_MS + 300), "{spans:?}");
        assert!(accents.windows(2).all(|p| p[1].start_ms - p[0].start_ms >= ACCENT_MIN_GAP_MS));
        for pair in plan.beats.windows(2) {
            assert_eq!(pair[0].end_ms, pair[1].start_ms, "beat harus bersambung");
        }
    }

    #[test]
    fn library_saves_unique_ids_and_overrides() {
        let dir = std::env::temp_dir().join(format!("cf_styles_{}", std::process::id()));
        let lib = StyleLibrary::new(&dir);
        let mut s = builtin_styles().remove(0);
        s.source = "learned".into();
        let saved = lib.save(s.clone()).unwrap();
        assert_ne!(saved.id, s.id, "tidak boleh menimpa gaya bawaan");
        assert!(lib.get(&saved.id).is_some());
        assert!(lib.delete(&saved.id).unwrap());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// opening_zoom 1.14 + calm overscan cap 1.12 tidak boleh panic di cut_composition.
    #[test]
    fn podcast_calm_opening_zoom_above_overscan_cap() {
        let lib = StyleLibrary::new(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../seed/styles"),
        );
        let style = lib
            .get("podcast_calm_blurfade")
            .expect("template podcast_calm_blurfade");
        assert!(style.camera.opening_zoom > 1.12);
        let w = words(80);
        let mut plan = SemanticMotionPlan {
            beats: vec![MotionBeat {
                beat_id: "g1".into(),
                start_ms: 0,
                end_ms: 40_000,
                ..Default::default()
            }],
            ..Default::default()
        };
        apply_to_plan(&mut plan, &style, &w);
        assert!(plan.beats.len() >= 3);
        assert!(plan.beats.iter().all(|b| {
            b.custom.as_ref().map_or(true, |c| {
                c.video.scale_from.is_finite() && c.video.scale_to.is_finite()
            })
        }));
    }

    #[test]
    fn crimson_cinema_camera_has_climax_zoom_and_snap_back() {
        for id in ["crimson_cinema_card", "crimson_cinema_full"] {
            let style = builtin_styles()
                .into_iter()
                .find(|s| s.id == id)
                .unwrap_or_else(|| panic!("builtin {id}"));
            let w = words(60);
            let mut plan = SemanticMotionPlan {
                beats: vec![MotionBeat {
                    beat_id: "g1".into(),
                    start_ms: 0,
                    end_ms: 30_000,
                    ..Default::default()
                }],
                ..Default::default()
            };
            apply_to_plan(&mut plan, &style, &w);
            assert!(plan.beats.len() >= 4, "{id}: minimal 4 beat");
            assert!(plan.beats[0].beat_id.starts_with("cc_cut_"));
            let v0 = &plan.beats[0].custom.as_ref().unwrap().video;
            let v1 = &plan.beats[1].custom.as_ref().unwrap().video;
            let v2 = &plan.beats[2].custom.as_ref().unwrap().video;
            let v3 = &plan.beats[3].custom.as_ref().unwrap().video;
            assert!((v0.scale_from - 1.0).abs() < 1e-3 && (v0.scale_to - 1.0).abs() < 1e-3, "hook diam");
            assert!(v1.scale_to > 1.05, "beat 1 drift halus");
            assert!(v2.scale_to >= 1.30, "beat 2 zoom klimaks >=1.30x, got {}", v2.scale_to);
            assert!(v3.scale_from >= 1.30 && (v3.scale_to - 1.0).abs() < 1e-3 && v3.dur_ms <= 300, "beat 3 snap-back 260ms");
        }
    }
}
