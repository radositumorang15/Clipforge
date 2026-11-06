//! Penulis event ASS untuk elemen motion graphics (teks, kartu, pill, bracket, transisi).

use crate::caption::{format_ass_time, rgb_to_ass_color};
use crate::motion_scene::{
    estimate_text_width, FlashEl, FlashKind, MotionScene, ShapeEl, TextEl, VectorShape,
};
use clipforge_motion::spec::{Anchor, AnimIn, AnimOut, Ease};

pub const MG_STYLE: &str = "Style: MG,Arial,48,&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H80000000&,0,0,0,0,100,100,0,0,1,0,0,5,0,0,0,1\n";

const LAYER_FLASH: u32 = 30;

fn accel(ease: Ease) -> f64 {
    match ease {
        Ease::Linear | Ease::InOutSine => 1.0,
        Ease::OutCubic => 0.45,
        Ease::InCubic => 2.2,
        Ease::OutBack | Ease::Spring => 0.5,
        Ease::OutExpo => 0.3,
    }
}

fn alpha_hex(opacity: f64) -> String {
    format!("&H{:02X}&", (255.0 * (1.0 - opacity.clamp(0.0, 1.0))).round() as u8)
}

fn color(hex: &str) -> String {
    let c = rgb_to_ass_color(hex);
    // &HAABBGGRR& -> &HBBGGRR& untuk tag \c
    if c.len() == 11 {
        format!("&H{}&", &c[4..10])
    } else {
        c
    }
}

fn sanitize(text: &str) -> String {
    text.replace('{', "(").replace('}', ")")
}

fn an_of(anchor: Anchor) -> u8 {
    match anchor {
        Anchor::Left => 4,
        Anchor::Center => 5,
        Anchor::Right => 6,
    }
}

struct Anim {
    pos: String,
    tags: String,
    fade_in: u32,
    fade_out: u32,
}

/// Tag animasi masuk/keluar bersama untuk teks maupun drawing.
#[allow(clippy::too_many_arguments)]
fn anim(
    anim_in: AnimIn,
    in_ms: u32,
    ease: Ease,
    anim_out: Option<AnimOut>,
    x: f64,
    y: f64,
    bbox_w: f64,
    bbox_h: f64,
    left_edge: f64,
    life_ms: u32,
    canvas_w: f64,
) -> Anim {
    let d = in_ms.clamp(60, 1200).min(life_ms.max(60));
    let a = accel(ease);
    let pos = format!("\\pos({:.0},{:.0})", x, y);
    let mut out = Anim { pos, tags: String::new(), fade_in: 0, fade_out: 0 };
    match anim_in {
        AnimIn::Fade => out.fade_in = d,
        AnimIn::RiseFade => {
            out.pos = format!("\\move({:.0},{:.0},{:.0},{:.0},0,{})", x, y + bbox_h.max(30.0) * 0.6, x, y, d);
            out.fade_in = (d as f64 * 0.8) as u32;
        }
        AnimIn::Slam => {
            let p = (d as f64 * 0.55) as u32;
            out.tags = format!("\\fscx170\\fscy170\\t(0,{p},{:.2},\\fscx92\\fscy92)\\t({p},{d},\\fscx100\\fscy100)", 0.3);
            out.fade_in = 40;
        }
        AnimIn::Pop => {
            let p = (d as f64 * 0.62) as u32;
            out.tags = format!("\\fscx15\\fscy15\\t(0,{p},{:.2},\\fscx114\\fscy114)\\t({p},{d},\\fscx100\\fscy100)", a);
            out.fade_in = 60.min(d);
        }
        AnimIn::SlideLeft => {
            out.pos = format!("\\move({:.0},{:.0},{:.0},{:.0},0,{})", x + canvas_w * 0.22, y, x, y, d);
            out.fade_in = (d as f64 * 0.6) as u32;
        }
        AnimIn::SlideRight => {
            out.pos = format!("\\move({:.0},{:.0},{:.0},{:.0},0,{})", x - canvas_w * 0.22, y, x, y, d);
            out.fade_in = (d as f64 * 0.6) as u32;
        }
        AnimIn::BlurIn => {
            out.tags = format!("\\blur18\\alpha&HFF&\\t(0,{d},{:.2},\\blur0\\alpha&H00&)", a);
        }
        AnimIn::MaskUp => {
            out.pos = format!("\\move({:.0},{:.0},{:.0},{:.0},0,{})", x, y + bbox_h, x, y, d);
            out.tags = format!(
                "\\clip(0,{:.0},{:.0},{:.0})",
                y - bbox_h * 0.62,
                canvas_w,
                y + bbox_h * 0.62
            );
        }
        AnimIn::Draw | AnimIn::Typewriter => {
            let x0 = left_edge.floor();
            let x1 = (left_edge + bbox_w).ceil();
            out.tags = format!(
                "\\clip({x0:.0},0,{x0:.0},9999)\\t(0,{d},{:.2},\\clip({x0:.0},0,{x1:.0},9999))",
                a
            );
        }
    }
    match anim_out {
        Some(AnimOut::Drop) if life_ms > 400 => {
            let s = life_ms - 240;
            out.tags.push_str(&format!("\\t({s},{life_ms},2,\\fscy30\\frx60\\alpha&HFF&)"));
        }
        Some(AnimOut::SlideOut) if life_ms > 400 => {
            let s = life_ms - 220;
            out.tags.push_str(&format!("\\t({s},{life_ms},2,\\fscx120\\alpha&HFF&)"));
        }
        Some(_) => out.fade_out = 160,
        None => {}
    }
    out
}

fn fad(a: &Anim) -> String {
    if a.fade_in == 0 && a.fade_out == 0 {
        String::new()
    } else {
        format!("\\fad({},{})", a.fade_in, a.fade_out)
    }
}

fn left_edge(anchor: Anchor, x: f64, w: f64) -> f64 {
    match anchor {
        Anchor::Left => x,
        Anchor::Center => x - w / 2.0,
        Anchor::Right => x - w,
    }
}

fn text_events(t: &TextEl, canvas_w: f64, out: &mut String) {
    if t.t1 <= t.t0 {
        return;
    }
    let life = t.t1 - t.t0;
    let bw = estimate_text_width(&t.text, t.size, &t.font);
    let lines = t.text.split("\\N").count() as f64;
    let bh = t.size * 1.2 * lines;
    let le = left_edge(t.anchor, t.x, bw);
    let base = {
        let mut s = format!(
            "\\q2\\an{}\\fn{}\\b{}\\i{}\\fs{:.0}\\c{}",
            an_of(t.anchor),
            t.font,
            if t.bold { 1 } else { 0 },
            if t.italic { 1 } else { 0 },
            t.size,
            color(&t.color)
        );
        match &t.outline {
            Some((c, px)) => s.push_str(&format!("\\3c{}\\bord{:.1}", color(c), px)),
            None => s.push_str("\\bord0"),
        }
        s.push_str(&format!("\\shad{:.1}\\4c&H000000&\\4a&H90&", t.shadow));
        s
    };

    if let Some(c) = &t.counter {
        let steps = 14u32;
        let roll = (t.in_ms.max(300) * 3).min(life.saturating_sub(100).max(200));
        let step_ms = (roll / steps).max(30);
        for i in 0..=steps {
            let s = t.t0 + i * step_ms;
            if s >= t.t1 {
                break;
            }
            let e = if i == steps { t.t1 } else { (s + step_ms).min(t.t1) };
            let u = i as f64 / steps as f64;
            let v = c.from + (c.to - c.from) * (1.0 - (1.0 - u).powi(3));
            let num = format_number(v, c.decimals);
            let txt = sanitize(&format!("{}{}{}", c.prefix, num, c.suffix));
            let first = i == 0;
            let a = anim(
                if first { t.anim_in } else { AnimIn::Fade },
                if first { t.in_ms } else { 0 },
                t.ease,
                if i == steps { t.anim_out } else { None },
                t.x,
                t.y,
                bw,
                bh,
                le,
                e - s,
                canvas_w,
            );
            let fade = if first || i == steps { fad(&a) } else { String::new() };
            let tags = if first { a.tags.clone() } else { String::new() };
            out.push_str(&format!(
                "Dialogue: {},{},{},MG,,0,0,0,,{{{}{}{}{}}}{}\n",
                t.z,
                format_ass_time(s as f64 / 1000.0),
                format_ass_time(e as f64 / 1000.0),
                base,
                a.pos,
                fade,
                tags,
                txt
            ));
        }
        return;
    }

    if t.anim_in == AnimIn::Typewriter {
        let chars: Vec<char> = t.text.chars().collect();
        let step = (t.in_ms.max(200) / chars.len().max(1) as u32).clamp(18, 70);
        let mut body = String::new();
        let mut k = 0u32;
        let mut i = 0;
        while i < chars.len() {
            if chars[i] == '\\' && i + 1 < chars.len() && chars[i + 1] == 'N' {
                body.push_str("\\N");
                i += 2;
                continue;
            }
            let ch = sanitize(&chars[i].to_string());
            body.push_str(&format!("{{\\alpha&HFF&\\t({},{},\\alpha&H00&)}}{}", k * step, k * step + 1, ch));
            k += 1;
            i += 1;
        }
        let fade_out = if t.anim_out.is_some() { "\\fad(0,160)" } else { "" };
        out.push_str(&format!(
            "Dialogue: {},{},{},MG,,0,0,0,,{{{}\\pos({:.0},{:.0}){}}}{}\n",
            t.z,
            format_ass_time(t.t0 as f64 / 1000.0),
            format_ass_time(t.t1 as f64 / 1000.0),
            base,
            t.x,
            t.y,
            fade_out,
            body
        ));
        return;
    }

    let a = anim(t.anim_in, t.in_ms, t.ease, t.anim_out, t.x, t.y, bw, bh, le, life, canvas_w);
    out.push_str(&format!(
        "Dialogue: {},{},{},MG,,0,0,0,,{{{}{}{}{}}}{}\n",
        t.z,
        format_ass_time(t.t0 as f64 / 1000.0),
        format_ass_time(t.t1 as f64 / 1000.0),
        base,
        a.pos,
        fad(&a),
        a.tags,
        sanitize(&t.text)
    ));
}

fn format_number(v: f64, decimals: usize) -> String {
    if decimals == 0 {
        let n = v.round() as i64;
        let s = n.abs().to_string();
        let mut grouped = String::new();
        for (i, ch) in s.chars().enumerate() {
            if i > 0 && (s.len() - i) % 3 == 0 {
                grouped.push('.');
            }
            grouped.push(ch);
        }
        if n < 0 {
            format!("-{grouped}")
        } else {
            grouped
        }
    } else {
        format!("{:.*}", decimals, v).replace('.', ",")
    }
}

/// Path drawing ASS persegi panjang membulat berukuran w x h (titik asal kiri atas).
pub fn rounded_rect_path(w: f64, h: f64, r: f64) -> String {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    let k = r * 0.5523;
    let f = |v: f64| format!("{:.0}", v);
    format!(
        "m {} 0 l {} 0 b {} 0 {} {} {} {} l {} {} b {} {} {} {} {} {} l {} {} b {} {} 0 {} 0 {} l 0 {} b 0 {} {} 0 {} 0",
        f(r),
        f(w - r),
        f(w - r + k), f(w), f(r - k), f(w), f(r),
        f(w), f(h - r),
        f(w), f(h - r + k), f(w - r + k), f(h), f(w - r), f(h),
        f(r), f(h),
        f(r - k), f(h), f(h - r + k), f(h - r),
        f(r),
        f(r - k), f(r - k), f(r)
    )
}

fn rect_path(x: f64, y: f64, w: f64, h: f64) -> String {
    format!(
        "m {:.0} {:.0} l {:.0} {:.0} l {:.0} {:.0} l {:.0} {:.0}",
        x, y, x + w, y, x + w, y + h, x, y + h
    )
}

fn shape_events(s: &ShapeEl, canvas_w: f64, canvas_h: f64, out: &mut String) {
    if s.t1 <= s.t0 {
        return;
    }
    let life = s.t1 - s.t0;
    let (path, bw, bh, full) = match &s.shape {
        VectorShape::RoundRect { w, h, r } => (rounded_rect_path(*w, *h, *r), *w, *h, false),
        VectorShape::Outline { w, h, r, .. } => (rounded_rect_path(*w, *h, *r), *w, *h, false),
        VectorShape::Line { w, stroke } => (rect_path(0.0, 0.0, *w, *stroke), *w, *stroke, false),
        VectorShape::Brackets { w, h, arm, stroke } => {
            let (w, h, a, t) = (*w, *h, *arm, *stroke);
            let parts = [
                rect_path(0.0, 0.0, a, t),
                rect_path(0.0, 0.0, t, a),
                rect_path(w - a, 0.0, a, t),
                rect_path(w - t, 0.0, t, a),
                rect_path(0.0, h - t, a, t),
                rect_path(0.0, h - a, t, a),
                rect_path(w - a, h - t, a, t),
                rect_path(w - t, h - a, t, a),
            ];
            (parts.join(" "), w, h, false)
        }
        VectorShape::FullScreen => (rect_path(0.0, 0.0, canvas_w, canvas_h), canvas_w, canvas_h, true),
    };

    let mut style = format!("\\c{}\\1a{}", color(&s.color), alpha_hex(s.opacity));
    match (&s.shape, &s.border) {
        (VectorShape::Outline { stroke, .. }, _) => {
            style = format!("\\1a&HFF&\\3c{}\\bord{:.1}", color(&s.color), stroke);
        }
        (_, Some((c, px))) => style.push_str(&format!("\\3c{}\\bord{:.1}", color(c), px)),
        _ => style.push_str("\\bord0"),
    }
    style.push_str(&format!("\\shad{:.1}\\4c&H000000&\\4a&HB0&", s.shadow));

    let (an, x, y) = if full { (7, 0.0, 0.0) } else { (5, s.x, s.y) };
    let a = anim(s.anim_in, s.in_ms, s.ease, s.anim_out, x, y, bw, bh, s.x - bw / 2.0, life, canvas_w);
    let pos = if full { "\\pos(0,0)".to_string() } else { a.pos.clone() };
    let tags = if full { String::new() } else { a.tags.clone() };
    out.push_str(&format!(
        "Dialogue: {},{},{},MG,,0,0,0,,{{\\an{an}{pos}{style}{}{}\\p1}}{path}{{\\p0}}\n",
        s.z,
        format_ass_time(s.t0 as f64 / 1000.0),
        format_ass_time(s.t1 as f64 / 1000.0),
        fad(&a),
        tags,
    ));
}

fn flash_events(f: &FlashEl, canvas_w: f64, canvas_h: f64, out: &mut String) {
    let d = f.dur.max(80);
    let start = format_ass_time(f.t0 as f64 / 1000.0);
    let end = format_ass_time((f.t0 + d) as f64 / 1000.0);
    let rect = rect_path(0.0, 0.0, canvas_w, canvas_h);
    let c = color(&f.color);
    let peak = alpha_hex(f.peak);
    let tags = match f.kind {
        FlashKind::Flash => {
            let p = (d as f64 * 0.3) as u32;
            format!("\\an7\\pos(0,0)\\c{c}\\bord0\\shad0\\alpha&HFF&\\t(0,{p},\\alpha{peak})\\t({p},{d},\\alpha&HFF&)")
        }
        FlashKind::WipeUp => format!(
            "\\an7\\move(0,{:.0},0,{:.0},0,{d})\\c{c}\\bord0\\shad0\\alpha{peak}",
            canvas_h, -canvas_h
        ),
        FlashKind::Tint => format!("\\an7\\pos(0,0)\\c{c}\\bord0\\shad0\\alpha{peak}\\t(0,{d},\\alpha&HFF&)"),
    };
    out.push_str(&format!(
        "Dialogue: {LAYER_FLASH},{start},{end},MG,,0,0,0,,{{{tags}\\p1}}{rect}{{\\p0}}\n"
    ));
}

/// Semua event motion graphics untuk satu scene.
pub fn scene_events(scene: &MotionScene) -> String {
    let w = scene.width as f64;
    let h = scene.height as f64;
    let mut out = String::new();
    for s in &scene.shapes {
        shape_events(s, w, h, &mut out);
    }
    for t in &scene.texts {
        text_events(t, w, &mut out);
    }
    for f in &scene.flashes {
        flash_events(f, w, h, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion_scene::CounterSpec;

    fn text(anim_in: AnimIn) -> TextEl {
        TextEl {
            text: "HALO".into(),
            x: 540.0,
            y: 480.0,
            anchor: Anchor::Center,
            font: "Montserrat Black".into(),
            bold: false,
            italic: false,
            size: 88.0,
            color: "#E11D2E".into(),
            outline: None,
            shadow: 0.0,
            t0: 1000,
            t1: 3000,
            anim_in,
            in_ms: 350,
            ease: Ease::OutBack,
            anim_out: Some(AnimOut::Fade),
            counter: None,
            z: 6,
        }
    }

    #[test]
    fn slam_text_has_scale_transform_and_real_position() {
        let mut out = String::new();
        text_events(&text(AnimIn::Slam), 1080.0, &mut out);
        assert!(out.contains("\\fscx170"));
        assert!(out.contains("\\pos(540,480)"));
        assert!(out.contains("\\fnMontserrat Black"));
        assert!(out.contains("0:00:01.00,0:00:03.00"));
        assert!(out.contains("\\c&H2E1DE1&"));
    }

    #[test]
    fn rise_fade_uses_move() {
        let mut out = String::new();
        text_events(&text(AnimIn::RiseFade), 1080.0, &mut out);
        assert!(out.contains("\\move(540,"));
        assert!(out.contains("\\fad("));
    }

    #[test]
    fn counter_rolls_up() {
        let mut t = text(AnimIn::Pop);
        t.text = "7 JAM".into();
        t.counter = Some(CounterSpec { from: 0.0, to: 7.0, decimals: 0, prefix: String::new(), suffix: " JAM".into() });
        let mut out = String::new();
        text_events(&t, 1080.0, &mut out);
        assert!(out.lines().count() > 5);
        assert!(out.contains("}7 JAM"));
        assert!(out.contains("}0 JAM"));
    }

    #[test]
    fn rounded_rect_path_is_closed_shape() {
        let p = rounded_rect_path(200.0, 100.0, 20.0);
        assert!(p.starts_with("m 20 0"));
        assert!(p.contains(" b "));
    }

    #[test]
    fn number_formatting_uses_indonesian_grouping() {
        assert_eq!(format_number(1500000.0, 0), "1.500.000");
        assert_eq!(format_number(12.5, 1), "12,5");
    }
}
