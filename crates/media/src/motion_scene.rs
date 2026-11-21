//! Tata letak scene motion: mengubah `ResolvedMotionPlan` menjadi elemen ber-koordinat absolut
//! (piksel & milidetik relatif klip) yang dipakai bersama oleh generator ASS (teks & vektor)
//! dan graph FFmpeg (gambar PNG, blur, desaturasi). Satu sumber layout = preview & export konsisten.

use clipforge_motion::resolve::{
    AssetManifest, ResolvedBeat, ResolvedLayer, ResolvedMotionPlan, StylePack, WordTimestamp,
};
use clipforge_motion::spec::{
    Anchor, AnimIn, AnimOut, CompositionFamily, Ease, FontToken, LayerKind, ShapeKind,
    TransitionSpec,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Ukuran layer di motion plan dinyatakan pada kanvas referensi sisi pendek 540px.
pub const REF_SHORT_SIDE: f64 = 540.0;
const MAX_IMAGES: usize = 20;

#[derive(Debug, Clone, PartialEq)]
pub struct CounterSpec {
    pub from: f64,
    pub to: f64,
    pub decimals: usize,
    pub prefix: String,
    pub suffix: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TextEl {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub anchor: Anchor,
    pub font: String,
    pub bold: bool,
    pub italic: bool,
    pub size: f64,
    pub color: String,
    pub outline: Option<(String, f64)>,
    pub shadow: f64,
    pub t0: u32,
    pub t1: u32,
    pub anim_in: AnimIn,
    pub in_ms: u32,
    pub ease: Ease,
    pub anim_out: Option<AnimOut>,
    pub counter: Option<CounterSpec>,
    pub z: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum VectorShape {
    RoundRect { w: f64, h: f64, r: f64 },
    Outline { w: f64, h: f64, r: f64, stroke: f64 },
    Line { w: f64, stroke: f64 },
    Brackets { w: f64, h: f64, arm: f64, stroke: f64 },
    FullScreen,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShapeEl {
    pub shape: VectorShape,
    pub x: f64,
    pub y: f64,
    pub color: String,
    pub opacity: f64,
    pub border: Option<(String, f64)>,
    pub shadow: f64,
    pub t0: u32,
    pub t1: u32,
    pub anim_in: AnimIn,
    pub in_ms: u32,
    pub ease: Ease,
    pub anim_out: Option<AnimOut>,
    pub z: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ImageEl {
    pub path: PathBuf,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub t0: u32,
    pub t1: u32,
    pub anim_in: AnimIn,
    pub in_ms: u32,
    pub ease: Ease,
    pub anim_out: Option<AnimOut>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FlashKind {
    Flash,
    WipeUp,
    Tint,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FlashEl {
    pub kind: FlashKind,
    pub color: String,
    pub peak: f64,
    pub t0: u32,
    pub dur: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SceneSfx {
    pub id: String,
    pub at_ms: u32,
    pub file: Option<PathBuf>,
    pub vol: f32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MotionScene {
    pub width: u32,
    pub height: u32,
    pub texts: Vec<TextEl>,
    pub shapes: Vec<ShapeEl>,
    pub images: Vec<ImageEl>,
    pub flashes: Vec<FlashEl>,
    pub sfx: Vec<SceneSfx>,
    /// Rentang waktu di mana caption karaoke disembunyikan (kanvas penuh menutupi video).
    pub caption_mute: Vec<(u32, u32)>,
    pub blur: Vec<(u32, u32)>,
    pub desaturate: Vec<(u32, u32, f64)>,
}

impl MotionScene {
    pub fn caption_muted_at(&self, t_ms: u32) -> bool {
        self.caption_mute.iter().any(|(a, b)| t_ms >= *a && t_ms < *b)
    }
}

/// Cari file aset (PNG/WAV/font) dari path relatif repo, di beberapa lokasi kandidat.
pub fn resolve_asset_file(rel: &str) -> Option<PathBuf> {
    let norm = rel.replace('\\', "/");
    let p = Path::new(&norm);
    if p.is_absolute() {
        return p.exists().then(|| p.to_path_buf());
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(dir) = std::env::var("CLIPFORGE_ASSETS_ROOT") {
        candidates.push(Path::new(&dir).join(&norm));
    }
    candidates.push(PathBuf::from(&norm));
    candidates.push(Path::new("..").join(&norm));
    candidates.push(Path::new("../..").join(&norm));
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join(&norm));
            candidates.push(dir.join("data").join("flutter_assets").join(&norm));
            candidates.push(dir.join("..").join(&norm));
            candidates.push(dir.join("../..").join(&norm));
            candidates.push(dir.join("../../..").join(&norm));
        }
    }
    candidates.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(&norm));
    candidates
        .into_iter()
        .find(|c| c.exists())
        .map(|c| std::fs::canonicalize(&c).unwrap_or(c))
        .map(strip_verbatim)
}

fn strip_verbatim(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        p
    }
}

pub fn style_pack_for_id(id: &str) -> StylePack {
    match id {
        "editorial_dark" => StylePack::default_editorial_dark(),
        "paper_calm" => StylePack::default_paper_calm(),
        _ => StylePack::default_editorial_light(),
    }
}

/// Parse `clips.motion_spec` (v1-v3) lalu resolve dengan timestamp kata klip.
pub fn resolve_motion_spec(spec: &serde_json::Value, words: &[WordTimestamp]) -> Option<ResolvedMotionPlan> {
    let has_beats = spec
        .get("beats")
        .and_then(|b| b.as_array())
        .map(|a| !a.is_empty())
        .unwrap_or(false);
    if !has_beats {
        return None;
    }
    let plan: clipforge_motion::SemanticMotionPlan = match serde_json::from_value(spec.clone()) {
        Ok(p) => p,
        Err(e) => match clipforge_motion::SemanticMotionPlan::migrate_from_json(spec) {
            Ok(p) => p,
            Err(_) => {
                tracing::warn!("motion_spec tidak bisa di-parse, motion dilewati: {}", e);
                return None;
            }
        },
    };
    let pack_id = spec.get("style_pack_id").and_then(|v| v.as_str()).unwrap_or("");
    let theme = spec.get("canvas_theme").and_then(|v| v.as_str()).unwrap_or("");
    let pack = if pack_id == "editorial_dark" || theme == "THEME_MINIMAL_DARK" || theme == "THEME_NEON_CYBER" {
        StylePack::default_editorial_dark()
    } else if pack_id == "paper_calm" || theme == "THEME_PAPER_DOC" {
        StylePack::default_paper_calm()
    } else {
        StylePack::default_editorial_light()
    };
    Some(clipforge_motion::resolve::resolve_motion_plan(&plan, "clip", words, &pack))
}

/// Timestamp kata relatif klip dari halaman caption (urutan = indeks kata klip).
pub fn words_from_pages(pages: &[crate::caption::CaptionPage]) -> Vec<WordTimestamp> {
    pages
        .iter()
        .flat_map(|p| p.words.iter())
        .map(|w| WordTimestamp {
            word: w.text.clone(),
            start_ms: (w.start_s.max(0.0) * 1000.0).round() as u32,
            end_ms: (w.end_s.max(0.0) * 1000.0).round() as u32,
        })
        .collect()
}

/// Nama font style pack -> (nama keluarga ASS, bold, italic). Font dibundel di assets/fonts.
pub fn ass_font(name: &str) -> (String, bool, bool) {
    let n = name.to_lowercase();
    if n.contains("playfair") {
        ("Playfair Display".to_string(), false, true)
    } else if n.contains("dm serif") || n.contains("dmserif") {
        ("DM Serif Display".to_string(), false, true)
    } else if n.contains("archivo") {
        ("Archivo Black".to_string(), false, false)
    } else if n.contains("crimson") {
        ("Crimson Text".to_string(), false, false)
    } else if n.contains("anton") {
        ("Anton".to_string(), false, false)
    } else if n.contains("poppins") && n.contains("black") {
        ("Poppins Black".to_string(), false, false)
    } else if n.contains("poppins") && n.contains("extrabold") {
        ("Poppins ExtraBold".to_string(), false, false)
    } else if n.contains("poppins") {
        ("Poppins SemiBold".to_string(), false, false)
    } else if n.contains("montserrat") && n.contains("black") {
        ("Montserrat Black".to_string(), false, false)
    } else if n.contains("montserrat") && n.contains("extrabold") {
        ("Montserrat ExtraBold".to_string(), false, false)
    } else if n.contains("montserrat") {
        ("Montserrat".to_string(), true, false)
    } else if n.contains("mono") {
        ("Consolas".to_string(), false, false)
    } else {
        (name.split('-').next().unwrap_or("Arial").to_string(), true, false)
    }
}

/// Pengali ukuran ASS agar tinggi huruf setara Montserrat: libass mengukur font dari
/// usWinAscent+usWinDescent, yang jauh lebih tinggi pada Poppins/Anton.
pub fn font_scale(font: &str) -> f64 {
    let f = font.to_lowercase();
    if f.contains("poppins") {
        1.128
    } else if f.contains("anton") {
        1.109
    } else if f.contains("dm serif") {
        0.878
    } else if f.contains("playfair") {
        0.903
    } else {
        1.0
    }
}

/// Metrik vertikal font dibundel sebagai pecahan ukuran ASS `\fs` (= usWinAscent+usWinDescent):
/// (ascent, descent, tinggi huruf kapital).
pub fn font_metrics(font: &str) -> (f64, f64, f64) {
    let f = font.to_lowercase();
    if f.contains("poppins") {
        (0.644, 0.356, 0.402)
    } else if f.contains("anton") {
        (0.810, 0.190, 0.496)
    } else if f.contains("dm serif") {
        (0.756, 0.244, 0.481)
    } else if f.contains("playfair") {
        (0.822, 0.178, 0.502)
    } else if f.contains("archivo") {
        (0.768, 0.232, 0.511)
    } else if f.contains("crimson") {
        (0.788, 0.212, 0.468)
    } else {
        (0.710, 0.290, 0.448)
    }
}

/// Jarak baseline dari titik `\an5` (positif = di bawah) dan tinggi kapital, dalam px untuk ukuran `fs`.
pub fn baseline_and_cap(font: &str, fs: f64) -> (f64, f64) {
    let (asc, desc, cap) = font_metrics(font);
    ((asc - desc) / 2.0 * fs, cap * fs)
}

/// Lebar teks satu baris (px) dari tabel advance glyph font dibundel; `None` bila font tak dikenal.
/// Karakter non-ASCII memakai lebar rata-rata huruf kapital.
pub fn measure_text_width(text: &str, fs: f64, font: &str) -> Option<f64> {
    let f = font.to_lowercase();
    let (_, table) = crate::font_widths::FONT_WIDTHS.iter().find(|(key, _)| f.contains(key))?;
    let fallback = table[(b'N' - 32) as usize] as f64;
    let units: f64 = text
        .chars()
        .map(|c| match c as u32 {
            32..=126 => table[(c as u32 - 32) as usize] as f64,
            _ => fallback,
        })
        .sum();
    Some(units / 10000.0 * fs)
}

/// Estimasi lebar teks (px) untuk tata letak pill/kotak & penempatan anotasi.
pub fn estimate_text_width(text: &str, size: f64, font: &str) -> f64 {
    let f = font.to_lowercase();
    let factor = if f.contains("anton") {
        0.34
    } else if f.contains("poppins") && (f.contains("black") || f.contains("extrabold")) {
        0.54
    } else if f.contains("poppins") {
        0.46
    } else if f.contains("black") || f.contains("extrabold") {
        0.66
    } else if f.contains("dm serif") {
        0.42
    } else if f.contains("playfair") || f.contains("georgia") || f.contains("crimson") {
        0.50
    } else {
        0.58
    };
    let longest_line = text
        .split("\\N")
        .map(|l| l.chars().count())
        .max()
        .unwrap_or(0);
    longest_line as f64 * size * factor
}

/// Pecah teks panjang menjadi beberapa baris (\N) agar muat dalam `max_w` piksel.
pub fn wrap_text(text: &str, size: f64, font: &str, max_w: f64) -> String {
    if estimate_text_width(text, size, font) <= max_w {
        return text.to_string();
    }
    let per_char = (estimate_text_width("M", size, font)).max(1.0);
    let max_chars = ((max_w / per_char).floor() as usize).max(6);
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        if !cur.is_empty() && cur.chars().count() + 1 + word.chars().count() > max_chars {
            lines.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(word);
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines.join("\\N")
}

#[derive(Debug, Clone, Copy)]
struct BBox {
    cx: f64,
    cy: f64,
    w: f64,
    h: f64,
}

struct Builder<'a> {
    w: f64,
    h: f64,
    s: f64,
    words: &'a [WordTimestamp],
    manifest: AssetManifest,
    pack: StylePack,
    scene: MotionScene,
    targets: HashMap<String, BBox>,
}

/// Bangun scene lengkap dari plan yang sudah di-resolve.
pub fn build_motion_scene(
    plan: &ResolvedMotionPlan,
    width: u32,
    height: u32,
    words: &[WordTimestamp],
) -> MotionScene {
    let w = width as f64;
    let h = height as f64;
    let mut b = Builder {
        w,
        h,
        s: w.min(h) / REF_SHORT_SIDE,
        words,
        manifest: AssetManifest::load_or_default(),
        pack: style_pack_for_id(&plan.style_pack_id),
        scene: MotionScene {
            width,
            height,
            ..Default::default()
        },
        targets: HashMap::new(),
    };

    let mut beats: Vec<&ResolvedBeat> = plan.beats.iter().filter(|bt| bt.end_ms > bt.start_ms).collect();
    beats.sort_by_key(|bt| bt.start_ms);
    for beat in beats {
        b.targets.clear();
        b.build_beat(beat);
    }

    if b.scene.images.len() > MAX_IMAGES {
        b.scene.images.truncate(MAX_IMAGES);
    }
    b.scene
}

impl<'a> Builder<'a> {
    fn accent(&self) -> String {
        self.pack.palette.accent.clone()
    }
    fn ink(&self) -> String {
        self.pack.palette.ink.clone()
    }
    fn paper(&self) -> String {
        self.pack.palette.paper.clone()
    }

    fn clamp_x(&self, x: f64) -> f64 {
        x.clamp(self.w * 0.06, self.w * 0.94)
    }
    fn clamp_y(&self, y: f64) -> f64 {
        y.clamp(self.h * 0.07, self.h * 0.92)
    }

    fn add_sfx(&mut self, id: Option<&str>, at_ms: u32) {
        let Some(id) = id.filter(|s| !s.trim().is_empty()) else {
            return;
        };
        let file = self
            .manifest
            .resolve_sfx(id)
            .and_then(|s| resolve_asset_file(&s.file));
        self.scene.sfx.push(SceneSfx {
            id: id.to_string(),
            at_ms,
            file,
            // Siluet lembut — jangan menenggelamkan suara pembicara.
            vol: clipforge_motion::resolve::sfx_vol_for(id),
        });
    }

    fn icon_path(&self, key: &str) -> Option<PathBuf> {
        self.manifest
            .resolve_icon(key)
            .and_then(|i| resolve_asset_file(&i.png_path))
    }

    fn sticker_path(&self, key: &str) -> Option<PathBuf> {
        self.manifest
            .resolve_sticker(key)
            .and_then(|s| resolve_asset_file(&s.png_path))
    }

    fn word_time(&self, idx: u32) -> Option<u32> {
        self.words.get(idx as usize).map(|w| w.start_ms)
    }

    fn register_target(&mut self, key: &str, bbox: BBox) {
        let k = key.trim().to_lowercase();
        if !k.is_empty() {
            self.targets.insert(k, bbox);
        }
    }

    fn find_target(&self, key: &str) -> Option<BBox> {
        let k = key.trim().to_lowercase();
        if k.is_empty() {
            return None;
        }
        if let Some(b) = self.targets.get(&k) {
            return Some(*b);
        }
        self.targets
            .iter()
            .find(|(name, _)| name.contains(&k) || k.contains(name.as_str()))
            .map(|(_, b)| *b)
    }

    fn build_beat(&mut self, beat: &ResolvedBeat) {
        let bs = beat.start_ms;
        let be = beat.end_ms;
        let family = beat.family;
        let on_paper = matches!(
            family,
            CompositionFamily::InterludeIconRow | CompositionFamily::VignetteTitleCard
        );

        // 1. Perlakuan visual per family
        match family {
            CompositionFamily::InterludeIconRow | CompositionFamily::VignetteTitleCard => {
                let bg = beat.background.center_color.clone();
                self.scene.shapes.push(ShapeEl {
                    shape: VectorShape::FullScreen,
                    x: 0.0,
                    y: 0.0,
                    color: bg,
                    opacity: 1.0,
                    border: None,
                    shadow: 0.0,
                    t0: bs,
                    t1: be,
                    anim_in: AnimIn::Fade,
                    in_ms: 160,
                    ease: Ease::OutCubic,
                    anim_out: Some(AnimOut::Fade),
                    z: 0,
                });
                self.scene.caption_mute.push((bs, be));
            }
            CompositionFamily::QuoteSerifOverBlur => {
                self.scene.blur.push((bs, be));
                self.full_dim(bs, be, 0.45);
            }
            CompositionFamily::DuotoneFlashHit => {
                self.scene.desaturate.push((bs, be, 1.0));
                let accent = self.accent();
                self.scene.shapes.push(ShapeEl {
                    shape: VectorShape::FullScreen,
                    x: 0.0,
                    y: 0.0,
                    color: accent,
                    opacity: 0.28,
                    border: None,
                    shadow: 0.0,
                    t0: bs,
                    t1: be,
                    anim_in: AnimIn::Fade,
                    in_ms: 120,
                    ease: Ease::OutCubic,
                    anim_out: Some(AnimOut::Fade),
                    z: 0,
                });
            }
            _ => {}
        }
        if beat.video_transform.desaturate > 0.01 && family != CompositionFamily::DuotoneFlashHit {
            self.scene
                .desaturate
                .push((bs, be, beat.video_transform.desaturate.clamp(0.0, 1.0) as f64));
        }
        if beat.video_transform.dim_surround > 0.01 && family != CompositionFamily::QuoteSerifOverBlur {
            self.full_dim(bs, be, (beat.video_transform.dim_surround as f64).clamp(0.0, 0.8));
        }

        // 2. Layer dari plan (kartu dulu agar teks di dalamnya tahu permukaannya terang)
        let mut card_rects: Vec<BBox> = Vec::new();
        let mut layer_item_labels: Vec<String> = Vec::new();
        let mut layers: Vec<(usize, &ResolvedLayer)> = beat.layers.iter().enumerate().collect();
        layers.sort_by_key(|(_, l)| if l.kind == LayerKind::Card { 0 } else { 1 });

        for (i, layer) in layers {
            let mut t0 = bs + layer.start_offset_ms;
            if layer.raw.at_word > 0 {
                if let Some(wt) = self.word_time(layer.raw.at_word) {
                    if wt >= bs && wt < be {
                        t0 = wt;
                    }
                }
            }
            let t0 = t0.min(be.saturating_sub(200));
            let items = parse_items(layer.raw.items.as_deref().unwrap_or(&[]));
            for it in &items {
                layer_item_labels.push(it.label.to_lowercase());
            }
            match layer.kind {
                LayerKind::Card => {
                    let rect = self.layer_card(layer, family, &items, t0, be, i);
                    card_rects.push(rect);
                }
                LayerKind::Text => {
                    let on_light = on_paper || card_rects.iter().any(|r| contains(r, self.px(layer)));
                    self.layer_text(layer, t0, be, on_light);
                }
                LayerKind::Shape => self.layer_shape(layer, &items, t0, be),
                LayerKind::Icon => self.layer_icon(layer, t0, be),
                LayerKind::Counter => {
                    let on_light = on_paper || card_rects.iter().any(|r| contains(r, self.px(layer)));
                    self.layer_counter(layer, t0, be, on_light);
                }
                LayerKind::List => {
                    let on_light = on_paper || card_rects.iter().any(|r| contains(r, self.px(layer)));
                    self.layer_list(layer, &items, t0, be, on_light);
                }
            }
        }

        // 3. Micro items (ikon + label) yang belum diwakili layer
        let items: Vec<_> = beat
            .micro_items
            .iter()
            .filter(|m| !layer_item_labels.contains(&m.label.to_lowercase()))
            .collect();
        if !items.is_empty() {
            let region = card_rects.first().copied();
            self.micro_items(&items, region, bs, be, on_paper);
        }

        // 4. Anotasi tangan (oval, panah, garis bawah)
        for ann in &beat.annotations {
            self.annotation(ann, bs, be);
        }

        // 5. Transisi masuk/keluar
        if let Some(tr) = &beat.enter_transition {
            self.transition(tr, bs, be, true);
        }
        if let Some(tr) = &beat.exit_transition {
            self.transition(tr, bs, be, false);
        }

        // 6. SFX dari keyframe kamera
        for kf in &beat.camera_keyframes {
            let at = (kf.t.max(0.0) * 1000.0) as u32;
            self.add_sfx(kf.sfx.as_deref(), at);
        }
    }

    fn full_dim(&mut self, t0: u32, t1: u32, opacity: f64) {
        self.scene.shapes.push(ShapeEl {
            shape: VectorShape::FullScreen,
            x: 0.0,
            y: 0.0,
            color: "#000000".to_string(),
            opacity,
            border: None,
            shadow: 0.0,
            t0,
            t1,
            anim_in: AnimIn::Fade,
            in_ms: 220,
            ease: Ease::OutCubic,
            anim_out: Some(AnimOut::Fade),
            z: 0,
        });
    }

    fn px(&self, layer: &ResolvedLayer) -> (f64, f64) {
        let (x, y) = norm_pos(layer.position);
        (self.clamp_x(x * self.w), self.clamp_y(y * self.h))
    }

    fn font_for(&self, token: Option<FontToken>, fallback: &str) -> (String, bool, bool) {
        let name = match token {
            Some(FontToken::SansBlack) | Some(FontToken::SansBlackCaps) => self.pack.fonts.title.clone(),
            Some(FontToken::SansBold) | Some(FontToken::SansBoldCaps) => self.pack.fonts.label.clone(),
            Some(FontToken::SerifItalic) => self.pack.fonts.quote.clone(),
            Some(FontToken::Mono) => self.pack.fonts.mono.clone().unwrap_or_else(|| "Consolas".into()),
            None => fallback.to_string(),
        };
        ass_font(&name)
    }

    fn layer_card(
        &mut self,
        layer: &ResolvedLayer,
        family: CompositionFamily,
        items: &[Item],
        t0: u32,
        t1: u32,
        _idx: usize,
    ) -> BBox {
        let (cx, cy) = self.px(layer);
        let card_w = self.w * 0.84;
        let row_h = self.h.min(self.w * 1.9) * 0.085;
        let pad = 28.0 * self.s;
        let card_h = if !items.is_empty() {
            items.len() as f64 * row_h + pad * 2.0
        } else if family == CompositionFamily::QuoteSerifOverBlur {
            self.h * 0.30
        } else {
            self.h * 0.46
        };
        let card_h = card_h.min(self.h * 0.8);
        let cy = cy.clamp(self.h * 0.08 + card_h / 2.0, self.h * 0.92 - card_h / 2.0);
        let surface = if family == CompositionFamily::InterludeIconRow || family == CompositionFamily::VignetteTitleCard {
            "#FFFFFF".to_string()
        } else {
            "#FFFFFF".to_string()
        };
        self.scene.shapes.push(ShapeEl {
            shape: VectorShape::RoundRect {
                w: card_w,
                h: card_h,
                r: 28.0 * self.s,
            },
            x: cx,
            y: cy,
            color: surface,
            opacity: 1.0,
            border: Some(("#D8DCE3".to_string(), 1.5 * self.s)),
            shadow: 6.0 * self.s,
            t0,
            t1,
            anim_in: if layer.anim_in == AnimIn::Fade { AnimIn::Fade } else { AnimIn::RiseFade },
            in_ms: layer.duration_ms.clamp(200, 600),
            ease: layer.ease,
            anim_out: Some(AnimOut::Fade),
            z: 2,
        });
        let rect = BBox { cx, cy, w: card_w, h: card_h };

        let top = cy - card_h / 2.0 + pad;
        for (r, it) in items.iter().enumerate() {
            let row_cy = top + row_h * (r as f64 + 0.5);
            let rt0 = t0 + 220 + (r as u32) * 180;
            let icon_w = row_h * 0.78;
            let icon_cx = cx - card_w / 2.0 + pad + icon_w / 2.0;
            if let Some(p) = it.icon.as_deref().and_then(|k| self.icon_path(k)).or_else(|| self.icon_path(&it.label)) {
                self.scene.images.push(ImageEl {
                    path: p,
                    x: icon_cx,
                    y: row_cy,
                    w: icon_w,
                    t0: rt0,
                    t1,
                    anim_in: AnimIn::Pop,
                    in_ms: 320,
                    ease: Ease::OutBack,
                    anim_out: Some(AnimOut::Fade),
                });
            }
            let (font, bold, italic) = self.font_for(Some(FontToken::SansBlack), "Montserrat-Black");
            let size = 26.0 * self.s;
            let tx = icon_cx + icon_w / 2.0 + 20.0 * self.s;
            let label = it.label.to_uppercase();
            self.register_target(&it.label, BBox {
                cx: tx + estimate_text_width(&label, size, &font) / 2.0,
                cy: row_cy,
                w: estimate_text_width(&label, size, &font),
                h: size * 1.2,
            });
            if let Some(key) = &it.icon {
                self.register_target(key, BBox { cx: icon_cx, cy: row_cy, w: icon_w, h: icon_w });
            }
            self.scene.texts.push(TextEl {
                text: label,
                x: tx,
                y: row_cy,
                anchor: Anchor::Left,
                font,
                bold,
                italic,
                size,
                color: self.ink(),
                outline: None,
                shadow: 0.0,
                t0: rt0 + 60,
                t1,
                anim_in: AnimIn::SlideLeft,
                in_ms: 300,
                ease: Ease::OutCubic,
                anim_out: Some(AnimOut::Fade),
                counter: None,
                z: 4,
            });
        }
        rect
    }

    fn text_style(&self, on_light: bool) -> (Option<(String, f64)>, f64) {
        if on_light {
            (None, 0.0)
        } else {
            (Some(("#000000".to_string(), 3.0 * self.s)), 1.5 * self.s)
        }
    }

    fn layer_text(&mut self, layer: &ResolvedLayer, t0: u32, t1: u32, on_light: bool) {
        let Some(raw_text) = layer.text.as_deref().map(str::trim).filter(|t| !t.is_empty()) else {
            return;
        };
        let (x, y) = self.px(layer);
        let token = layer.raw.font;
        let (font, bold, italic) = ass_font(&layer.font_family);
        let caps = matches!(token, Some(FontToken::SansBlackCaps) | Some(FontToken::SansBoldCaps));
        let text = if caps { raw_text.to_uppercase() } else { raw_text.to_string() };
        let size = (layer.font_size_pt as f64 * self.s).clamp(14.0 * self.s, 110.0 * self.s);
        let is_badge = matches!(token, Some(FontToken::SansBold) | Some(FontToken::SansBoldCaps) | None)
            && layer.font_size_pt <= 28.0
            && text.chars().count() <= 28;

        let mut color = layer.color_hex.clone();
        if !on_light && is_dark(&color) && !is_badge {
            color = "#FFFFFF".to_string();
        }
        if on_light && is_light(&color) && !is_badge {
            color = self.ink();
        }

        if is_badge {
            // Badge pill: teks putih di atas pill aksen membulat
            let tw = estimate_text_width(&text.to_uppercase(), size, &font);
            let pill_w = tw + size * 1.6;
            let pill_h = size * 1.9;
            let pill_color = if is_light(&color) { self.accent() } else { color.clone() };
            self.scene.shapes.push(ShapeEl {
                shape: VectorShape::RoundRect { w: pill_w, h: pill_h, r: pill_h / 2.0 },
                x,
                y,
                color: pill_color,
                opacity: 1.0,
                border: None,
                shadow: 3.0 * self.s,
                t0,
                t1,
                anim_in: AnimIn::Pop,
                in_ms: layer.duration_ms.clamp(200, 450),
                ease: Ease::OutBack,
                anim_out: Some(AnimOut::Fade),
                z: 5,
            });
            self.register_target(raw_text, BBox { cx: x, cy: y, w: pill_w, h: pill_h });
            self.scene.texts.push(TextEl {
                text: text.to_uppercase(),
                x,
                y,
                anchor: Anchor::Center,
                font,
                bold,
                italic,
                size,
                color: "#FFFFFF".to_string(),
                outline: None,
                shadow: 0.0,
                t0: t0 + 60,
                t1,
                anim_in: AnimIn::Pop,
                in_ms: layer.duration_ms.clamp(200, 450),
                ease: Ease::OutBack,
                anim_out: Some(AnimOut::Fade),
                counter: None,
                z: 6,
            });
            return;
        }

        let max_w = self.w * 0.86;
        let wrapped = wrap_text(&text, size, &font, max_w);
        let tw = estimate_text_width(&wrapped, size, &font);
        let lines = wrapped.split("\\N").count() as f64;
        let x = match layer.anchor {
            Anchor::Left => x.min(self.w * 0.94 - tw),
            Anchor::Right => x.max(self.w * 0.06 + tw),
            Anchor::Center => x.clamp(self.w * 0.06 + tw / 2.0, self.w * 0.94 - tw / 2.0),
        };
        let bbox_cx = match layer.anchor {
            Anchor::Left => x + tw / 2.0,
            Anchor::Right => x - tw / 2.0,
            Anchor::Center => x,
        };
        self.register_target(raw_text, BBox { cx: bbox_cx, cy: y, w: tw, h: size * 1.2 * lines });
        for word in raw_text.split_whitespace() {
            let clean: String = word.chars().filter(|c| c.is_alphanumeric()).collect();
            if clean.chars().count() >= 3 {
                self.register_target(&clean, BBox { cx: bbox_cx, cy: y, w: tw, h: size * 1.2 * lines });
            }
        }
        let (outline, shadow) = self.text_style(on_light);
        self.scene.texts.push(TextEl {
            text: wrapped,
            x,
            y,
            anchor: layer.anchor,
            font,
            bold,
            italic,
            size,
            color,
            outline,
            shadow,
            t0,
            t1,
            anim_in: layer.anim_in,
            in_ms: layer.duration_ms.clamp(150, 900),
            ease: layer.ease,
            anim_out: layer.anim_out.or(Some(AnimOut::Fade)),
            counter: None,
            z: 6,
        });
    }

    fn layer_counter(&mut self, layer: &ResolvedLayer, t0: u32, t1: u32, on_light: bool) {
        let Some(text) = layer.text.as_deref().map(str::trim).filter(|t| !t.is_empty()) else {
            return;
        };
        let (x, y) = self.px(layer);
        let (font, bold, italic) = ass_font(&layer.font_family);
        let size = (layer.font_size_pt.max(56.0) as f64 * self.s).min(150.0 * self.s);
        let (outline, shadow) = self.text_style(on_light);
        let mut color = layer.color_hex.clone();
        if !on_light && is_dark(&color) {
            color = "#FFFFFF".to_string();
        }
        self.register_target(text, BBox { cx: x, cy: y, w: estimate_text_width(text, size, &font), h: size * 1.2 });
        self.scene.texts.push(TextEl {
            text: text.to_string(),
            x,
            y,
            anchor: Anchor::Center,
            font,
            bold,
            italic,
            size,
            color,
            outline,
            shadow,
            t0,
            t1,
            anim_in: AnimIn::Pop,
            in_ms: 300,
            ease: Ease::OutBack,
            anim_out: Some(AnimOut::Fade),
            counter: parse_counter(text),
            z: 6,
        });
    }

    fn layer_list(&mut self, layer: &ResolvedLayer, items: &[Item], t0: u32, t1: u32, on_light: bool) {
        let entries: Vec<String> = if !items.is_empty() {
            items.iter().map(|i| i.label.clone()).collect()
        } else {
            layer
                .text
                .as_deref()
                .unwrap_or("")
                .split(['\n', '|', ';'])
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        };
        if entries.is_empty() {
            return;
        }
        let (x, y) = self.px(layer);
        let (font, bold, italic) = self.font_for(Some(FontToken::SansBlack), "Montserrat-Black");
        let size = (layer.font_size_pt.clamp(24.0, 40.0) as f64) * self.s;
        let gap = size * 1.7;
        let top = y - gap * (entries.len() as f64 - 1.0) / 2.0;
        let (outline, shadow) = self.text_style(on_light);
        let left = (x - self.w * 0.32).max(self.w * 0.08);
        for (i, e) in entries.iter().enumerate() {
            let ly = top + gap * i as f64;
            let label = format!("{:02}  {}", i + 1, e.to_uppercase());
            self.register_target(e, BBox {
                cx: left + estimate_text_width(&label, size, &font) / 2.0,
                cy: ly,
                w: estimate_text_width(&label, size, &font),
                h: size * 1.2,
            });
            self.scene.texts.push(TextEl {
                text: label,
                x: left,
                y: ly,
                anchor: Anchor::Left,
                font: font.clone(),
                bold,
                italic,
                size,
                color: if on_light { self.ink() } else { "#FFFFFF".to_string() },
                outline: outline.clone(),
                shadow,
                t0: t0 + (i as u32) * 220,
                t1,
                anim_in: AnimIn::RiseFade,
                in_ms: 320,
                ease: Ease::OutCubic,
                anim_out: Some(AnimOut::Fade),
                counter: None,
                z: 6,
            });
        }
    }

    fn layer_icon(&mut self, layer: &ResolvedLayer, t0: u32, t1: u32) {
        let path = layer
            .asset_path
            .as_deref()
            .and_then(resolve_asset_file)
            .or_else(|| layer.text.as_deref().and_then(|t| self.icon_path(t)));
        let Some(path) = path else { return };
        let (x, y) = self.px(layer);
        let w = self.w * 0.30 * (layer.font_size_pt as f64 / 36.0).clamp(0.6, 1.8);
        if let Some(t) = &layer.text {
            self.register_target(t, BBox { cx: x, cy: y, w, h: w });
        }
        self.scene.images.push(ImageEl {
            path,
            x,
            y,
            w,
            t0,
            t1,
            anim_in: if layer.anim_in == AnimIn::RiseFade { AnimIn::Pop } else { layer.anim_in },
            in_ms: layer.duration_ms.clamp(200, 600),
            ease: Ease::OutBack,
            anim_out: Some(AnimOut::Fade),
        });
    }

    fn layer_shape(&mut self, layer: &ResolvedLayer, items: &[Item], t0: u32, t1: u32) {
        let (x, y) = self.px(layer);
        let accent = if layer.raw.color.is_some() { layer.color_hex.clone() } else { self.accent() };
        let shape = layer.raw.shape.unwrap_or_default();
        match shape {
            ShapeKind::Pill => {
                let entries: Vec<Item> = if !items.is_empty() {
                    items.to_vec()
                } else if let Some(t) = layer.text.as_deref().filter(|t| !t.trim().is_empty()) {
                    vec![Item { icon: None, label: t.trim().to_string() }]
                } else {
                    return;
                };
                let (font, bold, italic) = self.font_for(Some(FontToken::SansBlack), "Montserrat-Black");
                let size = 22.0 * self.s;
                let pill_h = size * 2.4;
                let gap = pill_h * 1.35;
                let widest = entries
                    .iter()
                    .map(|e| estimate_text_width(&e.label.to_uppercase(), size, &font))
                    .fold(0.0, f64::max);
                let pill_w = (widest + pill_h * 1.9).clamp(self.w * 0.30, self.w * 0.62);
                let x = x.clamp(self.w * 0.05 + pill_w / 2.0, self.w * 0.95 - pill_w / 2.0);
                let top = (y - gap * (entries.len() as f64 - 1.0) / 2.0).max(self.h * 0.1);
                for (i, e) in entries.iter().enumerate() {
                    let py = top + gap * i as f64;
                    let pt0 = t0 + (i as u32) * 220;
                    self.scene.shapes.push(ShapeEl {
                        shape: VectorShape::RoundRect { w: pill_w, h: pill_h, r: pill_h / 2.0 },
                        x,
                        y: py,
                        color: "#FFFFFF".to_string(),
                        opacity: 1.0,
                        border: Some((accent.clone(), 3.0 * self.s)),
                        shadow: 4.0 * self.s,
                        t0: pt0,
                        t1,
                        anim_in: AnimIn::Pop,
                        in_ms: 320,
                        ease: Ease::OutBack,
                        anim_out: Some(AnimOut::Fade),
                        z: 4,
                    });
                    let icon_w = pill_h * 0.72;
                    let icon_cx = x - pill_w / 2.0 + pill_h * 0.55;
                    let has_icon = if let Some(p) = e.icon.as_deref().and_then(|k| self.icon_path(k)) {
                        self.scene.images.push(ImageEl {
                            path: p,
                            x: icon_cx,
                            y: py,
                            w: icon_w,
                            t0: pt0 + 80,
                            t1,
                            anim_in: AnimIn::Pop,
                            in_ms: 300,
                            ease: Ease::OutBack,
                            anim_out: Some(AnimOut::Fade),
                        });
                        true
                    } else {
                        false
                    };
                    let label = e.label.to_uppercase();
                    let tx = if has_icon { icon_cx + icon_w / 2.0 + 14.0 * self.s } else { x - pill_w / 2.0 + pill_h * 0.5 };
                    self.register_target(&e.label, BBox { cx: x, cy: py, w: pill_w, h: pill_h });
                    self.scene.texts.push(TextEl {
                        text: label,
                        x: tx,
                        y: py,
                        anchor: Anchor::Left,
                        font: font.clone(),
                        bold,
                        italic,
                        size,
                        color: self.ink(),
                        outline: None,
                        shadow: 0.0,
                        t0: pt0 + 80,
                        t1,
                        anim_in: AnimIn::Fade,
                        in_ms: 200,
                        ease: Ease::OutCubic,
                        anim_out: Some(AnimOut::Fade),
                        counter: None,
                        z: 5,
                    });
                }
            }
            ShapeKind::CircleHand | ShapeKind::ArrowCurved | ShapeKind::UnderlineScribble => {
                let (key, width) = match shape {
                    ShapeKind::CircleHand => ("hand_drawn_red_oval", 0.55),
                    ShapeKind::ArrowCurved => ("sketch_arrow_curved", 0.30),
                    _ => ("underline_brush_red", 0.50),
                };
                if let Some(p) = layer.asset_path.as_deref().and_then(resolve_asset_file).or_else(|| self.sticker_path(key)) {
                    self.scene.images.push(ImageEl {
                        path: p,
                        x,
                        y,
                        w: self.w * width,
                        t0,
                        t1,
                        anim_in: AnimIn::Draw,
                        in_ms: layer.duration_ms.clamp(250, 600),
                        ease: Ease::OutCubic,
                        anim_out: Some(AnimOut::Fade),
                    });
                }
            }
            ShapeKind::BoxOutline => {
                self.scene.shapes.push(ShapeEl {
                    shape: VectorShape::Outline { w: self.w * 0.62, h: self.h * 0.10, r: 18.0 * self.s, stroke: 5.0 * self.s },
                    x,
                    y,
                    color: accent,
                    opacity: 1.0,
                    border: None,
                    shadow: 0.0,
                    t0,
                    t1,
                    anim_in: AnimIn::Draw,
                    in_ms: 380,
                    ease: Ease::OutCubic,
                    anim_out: Some(AnimOut::Fade),
                    z: 5,
                });
            }
            ShapeKind::Strike => {
                self.scene.shapes.push(ShapeEl {
                    shape: VectorShape::Line { w: self.w * 0.6, stroke: 9.0 * self.s },
                    x,
                    y,
                    color: accent,
                    opacity: 1.0,
                    border: None,
                    shadow: 0.0,
                    t0,
                    t1,
                    anim_in: AnimIn::Draw,
                    in_ms: 300,
                    ease: Ease::OutCubic,
                    anim_out: Some(AnimOut::Fade),
                    z: 7,
                });
            }
            ShapeKind::Bracket => {
                self.scene.shapes.push(ShapeEl {
                    shape: VectorShape::Brackets { w: self.w * 0.66, h: self.h * 0.36, arm: 46.0 * self.s, stroke: 6.0 * self.s },
                    x,
                    y,
                    color: accent,
                    opacity: 1.0,
                    border: None,
                    shadow: 0.0,
                    t0,
                    t1,
                    anim_in: AnimIn::Pop,
                    in_ms: 320,
                    ease: Ease::OutBack,
                    anim_out: Some(AnimOut::Fade),
                    z: 5,
                });
            }
        }
    }

    fn micro_items(
        &mut self,
        items: &[&clipforge_motion::spec::ChoreographyItem],
        region: Option<BBox>,
        bs: u32,
        be: u32,
        on_paper: bool,
    ) {
        let n = items.len().min(6);
        let (font, bold, italic) = self.font_for(Some(FontToken::SansBlack), "Montserrat-Black");
        let label_size = 22.0 * self.s;
        let slots: Vec<(f64, f64, f64)> = if let Some(r) = region {
            // Baris vertikal di dalam kartu
            let row_h = (r.h - 40.0 * self.s) / n as f64;
            let icon_w = (row_h * 0.75).min(r.w * 0.25);
            (0..n)
                .map(|i| (r.cx - r.w * 0.28, r.cy - r.h / 2.0 + 20.0 * self.s + row_h * (i as f64 + 0.5), icon_w))
                .collect()
        } else {
            let cols = if n <= 3 { n } else { (n + 1) / 2 };
            let rows = (n + cols - 1) / cols;
            let cell_w = self.w * 0.84 / cols as f64;
            let icon_w = (cell_w * 0.72).min(self.w * 0.26);
            let cell_h = icon_w + label_size * 2.6;
            let top = self.h * 0.40 - cell_h * (rows as f64 - 1.0) / 2.0;
            (0..n)
                .map(|i| {
                    let c = i % cols;
                    let r = i / cols;
                    let in_row = if r == rows - 1 { n - r * cols } else { cols };
                    let row_w = cell_w * in_row as f64;
                    let x = self.w / 2.0 - row_w / 2.0 + cell_w * (c as f64 + 0.5);
                    (x, top + cell_h * r as f64, icon_w)
                })
                .collect()
        };

        for (i, item) in items.iter().take(n).enumerate() {
            let (x, y, icon_w) = slots[i];
            let at = ((item.appear_t.max(0.0) * 1000.0) as u32).clamp(bs, be.saturating_sub(250));
            let label = item.label.to_uppercase();
            if let Some(p) = self.icon_path(&item.icon).or_else(|| self.icon_path(&item.label)) {
                self.scene.images.push(ImageEl {
                    path: p,
                    x,
                    y,
                    w: icon_w,
                    t0: at,
                    t1: be,
                    anim_in: AnimIn::Pop,
                    in_ms: 340,
                    ease: Ease::OutBack,
                    anim_out: Some(AnimOut::Fade),
                });
            }
            let (lx, ly, anchor) = if region.is_some() {
                (x + icon_w / 2.0 + 24.0 * self.s, y, Anchor::Left)
            } else {
                (x, y + icon_w / 2.0 + label_size * 1.1, Anchor::Center)
            };
            let lw = estimate_text_width(&label, label_size, &font);
            let bbox = BBox {
                cx: if anchor == Anchor::Left { lx + lw / 2.0 } else { x },
                cy: if region.is_some() { y } else { y + label_size * 0.6 },
                w: if region.is_some() { lw + icon_w } else { icon_w.max(lw) },
                h: if region.is_some() { icon_w } else { icon_w + label_size * 2.0 },
            };
            self.register_target(&item.id, bbox);
            self.register_target(&item.label, bbox);
            let light = on_paper || region.is_some();
            let (outline, shadow) = self.text_style(light);
            self.scene.texts.push(TextEl {
                text: label,
                x: lx,
                y: ly,
                anchor,
                font: font.clone(),
                bold,
                italic,
                size: label_size,
                color: if light { self.ink() } else { "#FFFFFF".to_string() },
                outline,
                shadow,
                t0: at + 90,
                t1: be,
                anim_in: AnimIn::RiseFade,
                in_ms: 280,
                ease: Ease::OutCubic,
                anim_out: Some(AnimOut::Fade),
                counter: None,
                z: 6,
            });
            if let Some(badge) = item.badge.as_deref().filter(|b| !b.trim().is_empty()) {
                let bsz = 16.0 * self.s;
                let bw = estimate_text_width(badge, bsz, &font) + bsz * 1.4;
                let bx = x + icon_w * 0.42;
                let by = y - icon_w * 0.42;
                self.scene.shapes.push(ShapeEl {
                    shape: VectorShape::RoundRect { w: bw, h: bsz * 1.8, r: bsz * 0.9 },
                    x: bx,
                    y: by,
                    color: self.accent(),
                    opacity: 1.0,
                    border: None,
                    shadow: 2.0 * self.s,
                    t0: at + 160,
                    t1: be,
                    anim_in: AnimIn::Pop,
                    in_ms: 260,
                    ease: Ease::OutBack,
                    anim_out: Some(AnimOut::Fade),
                    z: 8,
                });
                self.scene.texts.push(TextEl {
                    text: badge.to_uppercase(),
                    x: bx,
                    y: by,
                    anchor: Anchor::Center,
                    font: font.clone(),
                    bold,
                    italic,
                    size: bsz,
                    color: "#FFFFFF".to_string(),
                    outline: None,
                    shadow: 0.0,
                    t0: at + 160,
                    t1: be,
                    anim_in: AnimIn::Pop,
                    in_ms: 260,
                    ease: Ease::OutBack,
                    anim_out: Some(AnimOut::Fade),
                    counter: None,
                    z: 9,
                });
            }
            self.add_sfx(item.sfx.as_deref(), at);
        }
    }

    fn annotation(&mut self, ann: &clipforge_motion::spec::EmphasisAnnotation, bs: u32, be: u32) {
        let at = ((ann.appear_t.max(0.0) * 1000.0) as u32).clamp(bs, be.saturating_sub(200));
        let dur = ((ann.duration.max(0.15) * 1000.0) as u32).min(900);
        let kind = ann.annotation_type.to_uppercase();
        let target = self.find_target(&ann.target_id).unwrap_or(BBox {
            cx: self.w * 0.5,
            cy: self.h * 0.6,
            w: self.w * 0.5,
            h: self.h * 0.08,
        });
        let (key, x, y, w) = if kind.contains("OVAL") || kind.contains("CIRCLE") {
            ("hand_drawn_red_oval", target.cx, target.cy, (target.w * 1.35).max(self.w * 0.3).min(self.w * 0.9))
        } else if kind.contains("ARROW") {
            let w = self.w * 0.26;
            (
                "sketch_arrow_curved",
                (target.cx - target.w / 2.0 - w * 0.35).max(w / 2.0 + self.w * 0.03),
                target.cy + target.h / 2.0 + w * 0.25,
                w,
            )
        } else if kind.contains("UNDERLINE") || kind.contains("BRUSH") {
            ("underline_brush_red", target.cx, target.cy + target.h * 0.55, (target.w * 1.1).max(self.w * 0.25))
        } else if kind.contains("BURST") || kind.contains("COMIC") {
            ("comic_burst_emphasis", target.cx + target.w * 0.4, target.cy - target.h * 0.6, self.w * 0.22)
        } else {
            ("hand_drawn_red_oval", target.cx, target.cy, (target.w * 1.35).max(self.w * 0.3))
        };
        if let Some(p) = self.sticker_path(key) {
            self.scene.images.push(ImageEl {
                path: p,
                x: self.clamp_x(x),
                y: self.clamp_y(y),
                w,
                t0: at,
                t1: be,
                anim_in: if key == "comic_burst_emphasis" { AnimIn::Pop } else { AnimIn::Draw },
                in_ms: dur,
                ease: Ease::OutCubic,
                anim_out: Some(AnimOut::Fade),
            });
        }
        self.add_sfx(ann.sfx.as_deref(), at);
    }

    fn transition(&mut self, tr: &TransitionSpec, bs: u32, be: u32, enter: bool) {
        let kind = tr.transition_type.to_uppercase();
        if kind.is_empty() || kind == "NONE" {
            return;
        }
        let dur = ((tr.duration.clamp(0.1, 1.0)) * 1000.0) as u32;
        let t0 = if enter { bs } else { be.saturating_sub(dur) };
        let accent = self.accent();
        let paper = self.paper();
        // Flash+blur cut: kilatan singkat + boxblur di video (lead/hold/tail ≈ dur).
        if kind.contains("FLASH_BLUR") || kind.contains("PORTRAIT_FLASH") {
            let lead = (dur / 3).clamp(60, 120);
            let hold = (dur / 4).clamp(40, 80);
            let tail = dur.saturating_sub(lead + hold).max(80);
            let blur0 = t0.saturating_sub(lead / 2);
            let blur1 = t0 + hold + tail / 2;
            self.scene.blur.push((blur0, blur1));
            let (color, peak) = if kind.contains("PORTRAIT") {
                ("#FFE8D0".to_string(), 0.75)
            } else {
                ("#FFFFFF".to_string(), 0.92)
            };
            self.scene.flashes.push(FlashEl {
                kind: FlashKind::Flash,
                color,
                peak,
                t0: t0.saturating_sub(20),
                dur: (hold + lead / 2).max(80),
            });
            self.add_sfx(tr.sfx.as_deref(), t0);
            return;
        }
        let flash = if kind.contains("BURN") {
            Some(FlashEl { kind: FlashKind::Flash, color: "#FFB066".to_string(), peak: 0.85, t0, dur })
        } else if kind.contains("PAPER") || kind.contains("WIPE") {
            Some(FlashEl { kind: FlashKind::WipeUp, color: paper, peak: 1.0, t0: t0.saturating_sub(dur / 2), dur: dur * 2 })
        } else if kind.contains("DUOTONE") {
            self.scene.desaturate.push((t0, t0 + 500, 1.0));
            Some(FlashEl { kind: FlashKind::Tint, color: accent, peak: 0.55, t0, dur: dur.max(450) })
        } else if kind.contains("FLASH") || kind.contains("WHITE") {
            Some(FlashEl { kind: FlashKind::Flash, color: "#FFFFFF".to_string(), peak: 0.9, t0, dur })
        } else if kind.contains("WHIP") || kind.contains("SLIDE") || kind.contains("GLITCH") {
            Some(FlashEl { kind: FlashKind::Flash, color: "#FFFFFF".to_string(), peak: 0.35, t0, dur: dur.min(200) })
        } else {
            None
        };
        if let Some(f) = flash {
            self.scene.flashes.push(f);
        }
        self.add_sfx(tr.sfx.as_deref(), t0);
    }
}

#[derive(Debug, Clone)]
struct Item {
    icon: Option<String>,
    label: String,
}

/// Item layer berformat "icon_id:Label" atau "Label".
fn parse_items(raw: &[String]) -> Vec<Item> {
    raw.iter()
        .filter_map(|s| {
            let s = s.trim();
            if s.is_empty() {
                return None;
            }
            match s.split_once(':') {
                Some((icon, label)) if !label.trim().is_empty() => Some(Item {
                    icon: Some(icon.trim().to_string()).filter(|i| !i.is_empty()),
                    label: label.trim().to_string(),
                }),
                _ => Some(Item { icon: None, label: s.to_string() }),
            }
        })
        .collect()
}

/// Posisi layer [0,0] (default kosong) diartikan tengah layar.
fn norm_pos(p: [f32; 2]) -> (f64, f64) {
    let (x, y) = (p[0] as f64, p[1] as f64);
    if x == 0.0 && y == 0.0 {
        (0.5, 0.5)
    } else {
        (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0))
    }
}

fn contains(r: &BBox, p: (f64, f64)) -> bool {
    (p.0 - r.cx).abs() <= r.w / 2.0 && (p.1 - r.cy).abs() <= r.h / 2.0
}

fn luminance(hex: &str) -> f64 {
    let c = hex.trim().trim_start_matches('#');
    if c.len() < 6 {
        return 1.0;
    }
    let v = |i: usize| u8::from_str_radix(&c[i..i + 2], 16).unwrap_or(255) as f64 / 255.0;
    0.2126 * v(0) + 0.7152 * v(2) + 0.0722 * v(4)
}

fn is_dark(hex: &str) -> bool {
    luminance(hex) < 0.25
}

fn is_light(hex: &str) -> bool {
    luminance(hex) > 0.8
}

/// "7 JAM" -> 0..7 + " JAM", "Rp 1.500" -> 0..1500, "45%" -> 0..45 + "%".
pub fn parse_counter(text: &str) -> Option<CounterSpec> {
    for sep in ["->", "→", "=>", " ke ", " to ", " – ", " - "] {
        if let Some((a, b)) = text.split_once(sep) {
            if let (Some(from), Some(to)) = (parse_single_counter(a.trim()), parse_single_counter(b.trim())) {
                return Some(CounterSpec { from: from.to, decimals: from.decimals.max(to.decimals), ..to });
            }
        }
    }
    parse_single_counter(text)
}

fn parse_single_counter(text: &str) -> Option<CounterSpec> {
    let start = text.find(|c: char| c.is_ascii_digit())?;
    let rest = &text[start..];
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','))
        .unwrap_or(rest.len());
    let num_str = &rest[..end];
    let thousands_dot = num_str.matches('.').count() >= 1
        && num_str.split('.').skip(1).all(|g| g.len() == 3);
    let cleaned = if thousands_dot {
        num_str.replace('.', "").replace(',', ".")
    } else {
        num_str.replace(',', ".")
    };
    let to: f64 = cleaned.parse().ok()?;
    let decimals = if thousands_dot { 0 } else { cleaned.split('.').nth(1).map(|d| d.len()).unwrap_or(0) };
    Some(CounterSpec {
        from: 0.0,
        to,
        decimals,
        prefix: text[..start].to_string(),
        suffix: rest[end..].to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use clipforge_motion::resolve::{ResolvedBackground, ResolvedBeat};
    use clipforge_motion::spec::{ChoreographyItem, EmphasisAnnotation, Layer, VideoTransform};

    fn beat(family: CompositionFamily) -> ResolvedBeat {
        ResolvedBeat {
            beat_id: "b1".into(),
            start_ms: 1000,
            end_ms: 5000,
            duration_ms: 4000,
            family,
            axes: Default::default(),
            video_transform: VideoTransform::default(),
            background: ResolvedBackground {
                kind: "vignette_radial".into(),
                center_color: "#EFEFEF".into(),
                edge_color: "#BDBDBD".into(),
                grain: 0.0,
            },
            layers: vec![],
            sfx: vec![],
            enter_transition: None,
            exit_transition: None,
            camera_keyframes: vec![],
            micro_items: vec![],
            annotations: vec![],
            why: None,
            seed: 1,
        }
    }

    fn plan(beats: Vec<ResolvedBeat>) -> ResolvedMotionPlan {
        ResolvedMotionPlan {
            schema_version: "motion_plan/3".into(),
            style_pack_id: "editorial_light".into(),
            total_duration_ms: 5000,
            beats,
        }
    }

    fn text_layer(text: &str, size: f32) -> ResolvedLayer {
        ResolvedLayer {
            kind: LayerKind::Text,
            text: Some(text.into()),
            font_family: "Montserrat-Black".into(),
            font_size_pt: size,
            color_hex: "#E11D2E".into(),
            anchor: Anchor::Center,
            position: [0.5, 0.25],
            anim_in: AnimIn::Slam,
            anim_out: None,
            ease: Ease::OutBack,
            start_offset_ms: 0,
            duration_ms: 350,
            asset_path: None,
            raw: Layer { kind: LayerKind::Text, font: Some(FontToken::SansBlack), ..Default::default() },
        }
    }

    #[test]
    fn text_layer_uses_plan_text_and_scaled_position() {
        let mut b = beat(CompositionFamily::IconHeroZoom);
        b.layers.push(text_layer("BUNGA MAJEMUK", 44.0));
        let scene = build_motion_scene(&plan(vec![b]), 1080, 1920, &[]);
        let t = scene.texts.iter().find(|t| t.text == "BUNGA MAJEMUK").expect("teks dari plan");
        assert!((t.y - 480.0).abs() < 1.0);
        assert!((t.size - 88.0).abs() < 0.5);
        assert_eq!(t.t0, 1000);
        assert_eq!(t.anim_in, AnimIn::Slam);
    }

    #[test]
    fn interlude_mutes_captions_and_paints_backdrop() {
        let b = beat(CompositionFamily::InterludeIconRow);
        let scene = build_motion_scene(&plan(vec![b]), 1080, 1920, &[]);
        assert!(scene.caption_muted_at(2000));
        assert!(!scene.caption_muted_at(6000));
        assert!(scene.shapes.iter().any(|s| s.shape == VectorShape::FullScreen));
    }

    #[test]
    fn micro_items_and_annotation_become_images() {
        let mut b = beat(CompositionFamily::HandCircleEmphasis);
        b.micro_items.push(ChoreographyItem {
            id: "dagang".into(),
            label: "Dagang".into(),
            icon: "storefront_shop".into(),
            appear_t: 1.5,
            sfx: Some("pop_bubble".into()),
            badge: Some("5 JAM".into()),
        });
        b.annotations.push(EmphasisAnnotation {
            annotation_type: "HAND_DRAWN_RED_OVAL".into(),
            target_id: "dagang".into(),
            appear_t: 2.0,
            duration: 0.4,
            sfx: Some("marker_draw".into()),
        });
        let scene = build_motion_scene(&plan(vec![b]), 1080, 1920, &[]);
        assert!(scene.texts.iter().any(|t| t.text == "DAGANG"));
        assert!(scene.texts.iter().any(|t| t.text == "5 JAM"));
        assert_eq!(scene.images.len(), 2, "ikon + oval");
        let oval = &scene.images[1];
        assert_eq!(oval.anim_in, AnimIn::Draw);
        assert_eq!(oval.t0, 2000);
        assert_eq!(scene.sfx.len(), 2);
    }

    #[test]
    fn counter_parsing() {
        let c = parse_counter("7 JAM").unwrap();
        assert_eq!(c.to, 7.0);
        assert_eq!(c.suffix, " JAM");
        let c = parse_counter("Rp 1.500.000").unwrap();
        assert_eq!(c.to, 1_500_000.0);
        assert_eq!(c.prefix, "Rp ");
        let c = parse_counter("12,5%").unwrap();
        assert_eq!(c.decimals, 1);
        let c = parse_counter("Rp 0 -> Rp 25.000.000").unwrap();
        assert_eq!((c.from, c.to), (0.0, 25_000_000.0));
        assert_eq!(c.prefix, "Rp ");
        assert_eq!(c.suffix, "");
        let c = parse_counter("5 JAM → 9 JAM").unwrap();
        assert_eq!((c.from, c.to), (5.0, 9.0));
        assert_eq!(c.suffix, " JAM");
    }

    #[test]
    fn wrap_breaks_long_lines() {
        let w = wrap_text("INI ADALAH KALIMAT YANG SANGAT PANJANG SEKALI UNTUK SATU BARIS", 80.0, "Montserrat Black", 900.0);
        assert!(w.contains("\\N"));
    }
}
