//! Posisi teks motion: otomatis (caption & hook turun ke bawah dagu bila wajah terdeteksi) atau
//! diatur pengguna lewat drag & resize di editor. Disimpan di `edit_spec.text_layout`:
//! `{ "caption": {x, y, scale}, "hook": {...}, "scene_3": {...} }` dengan x/y = titik tengah
//! blok (0..1 terhadap kanvas) dan `scale` = pengali ukuran.

use std::collections::BTreeMap;

use clipforge_motion::spec::Anchor;
use clipforge_motion::style::ClipStyle;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::caption::CaptionPage;
use crate::caption_lockup::{self, Placement};
use crate::motion_scene::{estimate_text_width, MotionScene, TextEl, VectorShape};
use crate::transform::FaceTrack;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TextXform {
    pub x: f64,
    pub y: f64,
    #[serde(default = "one")]
    pub scale: f64,
}

fn one() -> f64 {
    1.0
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextLayout {
    pub items: BTreeMap<String, TextXform>,
    /// Garis dagu (0..1 tinggi kanvas) untuk posisi otomatis; `None` = wajah tidak diketahui.
    pub face_floor: Option<f64>,
    /// Median `cx` wajah sumber (0..1); dipakai untuk sisi caption berlawanan muka.
    pub face_cx: Option<f64>,
    /// Sampel `(t, cx)` wajah di luar split-screen untuk menentukan sisi teks per stanza.
    pub face_samples: Vec<(f64, f64)>,
    /// Waktu pergantian shot/pembicara (detik relatif klip) agar blok caption tidak bocor lintas cut.
    pub camera_cuts: Vec<f64>,
    /// Rentang split-screen yang benar-benar dirender (detik relatif klip): caption otomatis
    /// ditaruh di garis sambungan agar tidak menutupi wajah atas maupun bawah.
    pub split: Vec<(f64, f64)>,
    /// Rentang B-roll sepenuh frame dari track Media (detik relatif klip).
    pub broll: Vec<(f64, f64)>,
    /// Rentang grid tambahan dari Media mode `grid` dan ManualAngle split (detik relatif klip).
    pub grid_extra: Vec<(f64, f64)>,
}

pub fn scene_key(i: usize) -> String {
    format!("scene_{i}")
}

impl TextLayout {
    pub fn from_edit_spec(spec: &Value) -> Self {
        let items = spec
            .get("text_layout")
            .and_then(|v| v.as_object())
            .map(|m| {
                m.iter()
                    .filter_map(|(k, v)| {
                        let x: TextXform = serde_json::from_value(v.clone()).ok()?;
                        (x.x.is_finite() && x.y.is_finite() && x.scale.is_finite()).then(|| {
                            let x = TextXform {
                                x: x.x.clamp(-0.2, 1.2),
                                y: x.y.clamp(-0.2, 1.2),
                                scale: x.scale.clamp(0.25, 4.0),
                            };
                            (k.clone(), x)
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        Self { items, ..Default::default() }
    }

    /// Lengkapi posisi otomatis dari track wajah: garis dagu di luar split-screen dan rentang split
    /// yang dirender (sama dengan syarat graph: dua wajah terlihat sepanjang rentang).
    pub fn with_face(mut self, face: Option<&FaceTrack>, src: Option<(u32, u32)>, motion_spec: Option<&Value>) -> Self {
        let Some(face) = face else { return self };
        self.split = motion_spec
            .map(crate::transform::split_ranges)
            .unwrap_or_default()
            .into_iter()
            .flat_map(|(a, b)| {
                face.wide_two_speaker_spans(a, b)
                    .into_iter()
                    .map(|(span, _)| span)
            })
            .collect();
        let solo = FaceTrack {
            samples: face.samples.iter().filter(|s| !self.in_split(s.t)).copied().collect(),
            second: Vec::new(),
            shot_cuts: face.shot_cuts.clone(),
        };
        self.face_floor = src.and_then(|src| face_floor(&solo, src, punch_zoom(motion_spec)));
        self.face_cx = crate::transform::face_cx_median(&solo);
        self.face_samples = solo
            .samples
            .iter()
            .filter(|s| s.cx.is_finite() && s.w >= 0.045)
            .map(|s| (s.t, s.cx))
            .collect();
        self.camera_cuts = face.camera_cut_times();
        self
    }

    /// Catat rentang B-roll sepenuh frame (segmen media mode `full` yang punya file)
    /// serta rentang grid tambahan (Media mode `grid` + ManualAngle split).
    pub fn with_broll(mut self, spec: &Value, clip_start_s: f64, clip_dur_s: f64) -> Self {
        let overlays = crate::transform::MediaOverlay::from_edit_spec(
            spec,
            std::path::Path::new(""),
            clip_start_s,
            clip_dur_s,
        );
        self.broll = overlays
            .iter()
            .filter(|m| m.mode == "full")
            .map(|m| (m.start_s, m.end_s))
            .collect();
        self.grid_extra = overlays
            .into_iter()
            .filter(|m| m.mode == "grid")
            .map(|m| (m.start_s, m.end_s))
            .collect();
        for m in crate::transform::ManualAngle::from_edit_spec(spec, clip_start_s, clip_dur_s) {
            if m.split.is_some() {
                self.grid_extra.push((m.start_s, m.end_s));
            }
        }
        self
    }

    /// Gabungan seluruh rentang split-screen & grid view yang aktif dirender.
    pub fn grid_ranges(&self) -> Vec<(f64, f64)> {
        let mut out = self.split.clone();
        out.extend_from_slice(&self.broll);
        out.extend_from_slice(&self.grid_extra);
        out
    }

    /// Posisi caption yang diatur pengguna, bila ada.
    pub fn custom_caption(&self, res_x: u32, res_y: u32) -> Option<Placement> {
        self.custom("caption", res_x, res_y)
    }

    fn in_split(&self, t: f64) -> bool {
        self.split.iter().any(|&(a, b)| t >= a && t <= b)
    }

    fn custom(&self, key: &str, res_x: u32, res_y: u32) -> Option<Placement> {
        self.items.get(key).map(|x| Placement {
            x: x.x * res_x as f64,
            y: x.y * res_y as f64,
            scale: x.scale,
            min_top: None,
        })
    }

    /// Posisi caption untuk halaman yang titik tengahnya di `mid_s`.
    pub fn caption_placement(&self, style: &ClipStyle, res_x: u32, res_y: u32, mid_s: f64) -> Placement {
        if let Some(p) = self.custom("caption", res_x, res_y) {
            return p;
        }
        if self.in_split(mid_s) {
            return Placement { x: res_x as f64 / 2.0, y: res_y as f64 / 2.0, scale: 1.0, min_top: None };
        }
        caption_lockup::auto_caption_placement(
            &style.typography,
            res_x,
            res_y,
            self.face_floor,
            self.face_cx,
        )
    }

    pub fn hook_placement(&self, style: &ClipStyle, res_x: u32, res_y: u32) -> Placement {
        self.custom("hook", res_x, res_y)
            .unwrap_or_else(|| caption_lockup::auto_hook_placement(&style.typography, res_x, res_y, self.face_floor))
    }

    /// Pindahkan & skalakan teks scene yang diatur pengguna, beserta bentuk latar (pill/kotak)
    /// yang muncul bersamanya di titik yang sama.
    pub fn apply_scene(&self, scene: &mut MotionScene) {
        let (w, h) = (scene.width as f64, scene.height as f64);
        for i in 0..scene.texts.len() {
            let Some(x) = self.items.get(&scene_key(i)).copied() else { continue };
            let (ox, oy) = text_center(&scene.texts[i]);
            let (nx, ny) = (x.x * w, x.y * h);
            let t0 = scene.texts[i].t0;
            for s in scene.shapes.iter_mut() {
                let reach = match &s.shape {
                    VectorShape::RoundRect { w, h, .. }
                    | VectorShape::Outline { w, h, .. }
                    | VectorShape::Brackets { w, h, .. } => w.max(*h) * 0.5,
                    VectorShape::Line { w, .. } => w * 0.5,
                    VectorShape::FullScreen => continue,
                };
                let near = (s.x - ox).hypot(s.y - oy) <= reach.max(40.0);
                if !near || s.t0.abs_diff(t0) > 200 {
                    continue;
                }
                s.x = nx + (s.x - ox) * x.scale;
                s.y = ny + (s.y - oy) * x.scale;
                scale_shape(&mut s.shape, x.scale);
            }
            let t = &mut scene.texts[i];
            t.size *= x.scale;
            let tw = estimate_text_width(&t.text, t.size, &t.font);
            t.x = match t.anchor {
                Anchor::Left => nx - tw / 2.0,
                Anchor::Center => nx,
                Anchor::Right => nx + tw / 2.0,
            };
            t.y = ny;
        }
    }
}

fn scale_shape(shape: &mut VectorShape, k: f64) {
    match shape {
        VectorShape::RoundRect { w, h, r } => {
            *w *= k;
            *h *= k;
            *r *= k;
        }
        VectorShape::Outline { w, h, r, stroke } => {
            *w *= k;
            *h *= k;
            *r *= k;
            *stroke *= k;
        }
        VectorShape::Line { w, stroke } => {
            *w *= k;
            *stroke *= k;
        }
        VectorShape::Brackets { w, h, arm, stroke } => {
            *w *= k;
            *h *= k;
            *arm *= k;
            *stroke *= k;
        }
        VectorShape::FullScreen => {}
    }
}

/// Titik tengah teks scene (px).
fn text_center(t: &TextEl) -> (f64, f64) {
    let tw = estimate_text_width(&t.text, t.size, &t.font);
    let x = match t.anchor {
        Anchor::Left => t.x + tw / 2.0,
        Anchor::Center => t.x,
        Anchor::Right => t.x - tw / 2.0,
    };
    (x, t.y)
}

/// Garis dagu (0..1 tinggi output) dari track wajah: persentil-75 agar posisi teks stabil
/// sepanjang klip. Kotak wajah persegi di sumber, jadi tingginya = lebar × rasio aspek sumber;
/// crop 9:16 dari sumber lanskap mempertahankan sumbu vertikal, punch-in kamera memperbesarnya.
pub fn face_floor(face: &FaceTrack, src: (u32, u32), punch_zoom: f64) -> Option<f64> {
    if face.samples.len() < 3 || src.1 == 0 {
        return None;
    }
    let aspect = src.0 as f64 / src.1 as f64;
    let mut chins: Vec<f64> = face
        .samples
        .iter()
        .map(|s| s.cy + 0.62 * s.w * aspect * punch_zoom.max(1.0))
        .collect();
    chins.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let v = chins[(chins.len() * 3 / 4).min(chins.len() - 1)];
    (v > 0.05 && v < 0.95).then_some(v)
}

pub fn punch_zoom(motion_spec: Option<&Value>) -> f64 {
    motion_spec
        .and_then(|m| m.pointer("/clip_style/camera/punch_zoom"))
        .and_then(|v| v.as_f64())
        .unwrap_or(1.0)
}

/// Ukuran em font (px) untuk ukuran ASS `fs`; dipakai editor agar pratinjau Flutter sama besar.
pub fn em_px(font: &str, fs: f64) -> f64 {
    let f = font.to_lowercase();
    let ratio = if f.contains("poppins") {
        1000.0 / 1762.0
    } else if f.contains("anton") {
        2048.0 / 3550.0
    } else if f.contains("dm serif") {
        1000.0 / 1371.0
    } else if f.contains("playfair") {
        1000.0 / 1410.0
    } else if f.contains("montserrat") {
        1000.0 / 1562.0
    } else {
        0.8
    };
    fs * ratio
}

/// Deskripsi semua teks motion untuk lapisan edit di editor: posisi (0..1), skala, waktu (ms
/// relatif klip), isi, dan font. Posisi sudah memperhitungkan `text_layout` & penghindaran wajah.
pub fn describe(
    pages: &[CaptionPage],
    motion_spec: Option<&Value>,
    scene: Option<&MotionScene>,
    layout: &TextLayout,
    muted: impl Fn(f64) -> bool,
    res_x: u32,
    res_y: u32,
) -> Value {
    let (rx, ry) = (res_x as f64, res_y as f64);
    let k = rx.min(ry) / 1080.0;
    let mut elements = Vec::new();

    if let Some(style) = caption_lockup::lockup_style(motion_spec) {
        let t = &style.typography;
        let chosen = caption_lockup::emphasis_words(motion_spec);
        let mut all_hits = motion_spec.map(crate::transform::hit_ranges).unwrap_or_default();
        if t.hook_title {
            all_hits.extend(motion_spec.and_then(caption_lockup::hook_range));
        }
        let plans = caption_lockup::plan_pages(pages, &style, &chosen, &all_hits, muted);
        let words = |ws: &[&crate::caption::CaptionWord]| {
            let s = ws.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
            if t.uppercase { s.to_uppercase() } else { s }
        };
        let ms = |s: f64| (s * 1000.0).round() as i64;
        // Kata muncul saat diucapkan (sama dengan reveal per kata di ASS)
        let reveal = |ws: &[&crate::caption::CaptionWord], upper: bool| -> Vec<Value> {
            ws.iter()
                .map(|w| {
                    let text = if upper || t.uppercase { w.text.to_uppercase() } else { w.text.clone() };
                    json!({ "text": text, "ms": ms(w.start_s) })
                })
                .collect()
        };
        // Build + auto: selang-seling L/R (Live ikut bake).
        let alternate = t.layout == "build" && t.align == "auto" && !layout.items.contains_key("caption");
        let start_left = crate::caption_build::auto_start_left(layout.face_cx);
        let mut alt = 0usize;
        let page_json: Vec<Value> = plans
            .iter()
            .map(|p| {
                let at = layout.caption_placement(&style, res_x, res_y, (p.start_s + p.end_s) / 2.0);
                let x = if alternate && p.start_s >= 4.5 {
                    let left = if start_left { alt % 2 == 0 } else { alt % 2 == 1 };
                    alt += 1;
                    if left {
                        rx * 0.28
                    } else if t.caption_behind {
                        rx * 0.58
                    } else {
                        rx * 0.70
                    }
                } else {
                    at.x
                };
                json!({
                    "start_ms": ms(p.start_s),
                    "end_ms": ms(p.end_s),
                    "pre": if p.variant == 3 { words(&p.pre).to_uppercase() } else { words(&p.pre) },
                    "emph": caption_lockup::emphasis_text(t, p.accent, &p.emph.text),
                    "post": words(&p.post),
                    "pre_words": reveal(&p.pre, p.variant == 3),
                    "post_words": reveal(&p.post, false),
                    "emph_ms": ms(p.emph.start_s),
                    "accent": p.accent,
                    "variant": p.variant,
                    "x": x / rx,
                    "y": at.y / ry,
                })
            })
            .collect();
        let place = layout.caption_placement(&style, res_x, res_y, -1.0);
        let emph_fs = t.emphasis_size as f64 * k * crate::motion_scene::font_scale(&t.emphasis_font);
        let sup_fs = t.support_size as f64 * k * crate::motion_scene::font_scale(&t.support_font);
        let accent_fs = t.accent_font.as_deref().map(|f| t.emphasis_size as f64 * k * crate::motion_scene::font_scale(f));
        elements.push(json!({
            "key": "caption",
            "kind": "caption",
            "label": "Caption",
            "x": place.x / rx,
            "y": place.y / ry,
            "scale": place.scale,
            "custom": layout.items.contains_key("caption"),
            "pages": page_json,
            "style": {
                "emph_font": t.emphasis_font,
                "emph_em": em_px(&t.emphasis_font, emph_fs),
                "support_font": t.support_font,
                "support_em": em_px(&t.support_font, sup_fs),
                "accent_font": t.accent_font,
                "accent_em": t.accent_font.as_deref().zip(accent_fs).map(|(f, fs)| em_px(f, fs)),
                "color": t.color,
                "emph_color": t.emphasis_color,
                "accent_color": t.accent_color,
                "accent_style": t.accent_style,
                "accent_label": t.accent_label,
                "layout": t.layout,
                "align": t.align,
                "caption_behind": t.caption_behind,
                "reveal_scale": t.reveal_scale,
                "box_scale": 0.8,
            },
        }));

        let hook = motion_spec
            .filter(|_| t.hook_title && !t.hook_behind)
            .and_then(|spec| Some((caption_lockup::hook_range(spec)?, caption_lockup::hook_text(spec)?)));
        if let Some(((s, e), text)) = hook {
            let place = layout.hook_placement(&style, res_x, res_y);
            let (fs, lines) = caption_lockup::hook_lines(t, text, res_x, res_y, 1.0);
            let step = fs * 1.32 * place.scale;
            let block_h = step * lines.len() as f64;
            let mut cy = place.y;
            if let Some(min_top) = place.min_top {
                cy = cy.max(min_top + block_h / 2.0).min(ry * 0.85 - block_h / 2.0);
            }
            elements.push(json!({
                "key": "hook",
                "kind": "hook",
                "label": "Judul hook",
                "x": place.x / rx,
                "y": cy / ry,
                "scale": place.scale,
                "custom": layout.items.contains_key("hook"),
                "start_ms": (s * 1000.0).round() as i64,
                "end_ms": (e * 1000.0).round() as i64,
                "lines": lines,
                "font": t.emphasis_font,
                "em": em_px(&t.emphasis_font, fs),
                "line_step": fs * 1.32 / rx,
                "color": "#FFFFFF",
                "box_color": "#000000",
            }));
        }
    }

    if let Some(scene) = scene {
        for (i, te) in scene.texts.iter().enumerate() {
            let key = scene_key(i);
            let (cx, cy) = text_center(te);
            let xf = layout.items.get(&key);
            elements.push(json!({
                "key": key,
                "kind": "scene",
                "label": te.text.replace("\\N", " "),
                "x": xf.map(|x| x.x).unwrap_or(cx / rx),
                "y": xf.map(|x| x.y).unwrap_or(cy / ry),
                "scale": xf.map(|x| x.scale).unwrap_or(1.0),
                "custom": xf.is_some(),
                "start_ms": te.t0,
                "end_ms": te.t1,
                "lines": te.text.split("\\N").collect::<Vec<_>>(),
                "font": te.font,
                "em": em_px(&te.font, te.size),
                "color": te.color,
            }));
        }
    }

    json!({
        "width": res_x,
        "height": res_y,
        "face_floor": layout.face_floor,
        "face_cx": layout.face_cx,
        "elements": elements,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transform::FaceSample;

    #[test]
    fn layout_parses_and_clamps() {
        let spec = json!({ "text_layout": {
            "caption": { "x": 0.5, "y": 0.7, "scale": 1.3 },
            "hook": { "x": 0.4, "y": 9.0 },
            "bad": { "x": "kiri" },
        }});
        let l = TextLayout::from_edit_spec(&spec);
        assert_eq!(l.items.len(), 2);
        assert_eq!(l.items["caption"].scale, 1.3);
        assert_eq!(l.items["hook"], TextXform { x: 0.4, y: 1.2, scale: 1.0 });
    }

    #[test]
    fn face_floor_uses_source_aspect_and_punch() {
        let samples = (0..8).map(|i| FaceSample { t: i as f64, cx: 0.43, cy: 0.375, w: 0.125 }).collect();
        let face = FaceTrack { samples, second: Vec::new(), shot_cuts: Vec::new() };
        let f = face_floor(&face, (1920, 1080), 1.15).unwrap();
        assert!((f - (0.375 + 0.62 * 0.125 * 1920.0 / 1080.0 * 1.15)).abs() < 1e-9);
        assert!(face_floor(&FaceTrack::default(), (1920, 1080), 1.0).is_none());
    }

    #[test]
    fn split_screen_pages_sit_on_the_seam() {
        let mut samples = Vec::new();
        let mut second = Vec::new();
        for i in 0..20 {
            let t = i as f64 * 0.5;
            samples.push(FaceSample { t, cx: if t < 5.0 { 0.45 } else { 0.2 }, cy: 0.4, w: 0.12 });
            if t >= 5.0 {
                second.push(FaceSample { t, cx: 0.7, cy: 0.45, w: 0.1 });
            }
        }
        let face = FaceTrack { samples, second, shot_cuts: Vec::new() };
        let spec = json!({ "split_moments": [{ "start_ms": 5500, "end_ms": 9000 }] });
        let l = TextLayout::default().with_face(Some(&face), Some((1920, 1080)), Some(&spec));
        assert_eq!(l.split, vec![(5.5, 9.0)]);
        let floor = l.face_floor.unwrap();
        assert!((floor - (0.4 + 0.62 * 0.12 * 1920.0 / 1080.0)).abs() < 0.02, "dagu dari close-up saja: {floor}");

        let style: ClipStyle = serde_json::from_value(json!({ "id": "x", "name": "x" })).unwrap();
        assert_eq!(l.caption_placement(&style, 1080, 1920, 7.0).y, 960.0);
        assert!(l.caption_placement(&style, 1080, 1920, 2.0).y > floor * 1920.0);
    }
}
