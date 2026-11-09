//! Tipografi "lockup": per halaman caption, satu kata penekanan tampil besar dan kata
//! pendukung kecil bertumpuk di sampingnya ("didasari rasa | KESAL"), muncul per kata.

use clipforge_motion::style::{ClipStyle, TypographyRules};

use crate::caption::{
    format_ass_time, rgb_to_ass_color, CaptionEditSpec, CaptionPage, CaptionPresetSpec, CaptionWord,
};
use crate::motion_scene::{estimate_text_width, font_scale};

const STOPWORDS: &[&str] = &[
    "yang", "dan", "di", "ke", "dari", "itu", "ini", "kalau", "jadi", "aja", "saja", "gitu", "kan", "ya", "nya", "sih",
    "tapi", "atau", "untuk", "dengan", "pada", "ada", "adalah", "akan", "juga", "lagi", "udah", "sudah", "kita", "kamu",
    "aku", "saya", "gue", "gua", "lu", "lo", "dia", "mereka", "kayak", "seperti", "karena", "bahwa", "the", "and", "to",
    "sebagainya", "lain", "begitu", "gimana", "bagaimana", "semua", "banyak", "bisa", "harus", "mau", "terus", "lalu",
    "loh", "lho", "dong", "kok", "deh", "nih", "tuh", "oke", "ok", "kalo", "lah", "pun", "sama", "buat", "emang",
    "memang", "cuma", "kayaknya", "pas", "tadi", "nah", "eh", "ah", "oh",
];

/// Gaya dari motion plan bila tipografinya lockup.
pub fn lockup_style(motion_spec: Option<&serde_json::Value>) -> Option<ClipStyle> {
    let style: ClipStyle = serde_json::from_value(motion_spec?.get("clip_style")?.clone()).ok()?;
    style.is_lockup().then_some(style)
}

/// Preset & edit spec caption karaoke yang ditimpa tipografi gaya (bila `apply_to_karaoke`).
pub fn karaoke_override(
    preset: &CaptionPresetSpec,
    edit_spec: Option<&CaptionEditSpec>,
    motion_spec: Option<&serde_json::Value>,
) -> Option<(CaptionPresetSpec, CaptionEditSpec)> {
    let style: ClipStyle = serde_json::from_value(motion_spec?.get("clip_style")?.clone()).ok()?;
    let t = &style.typography;
    if style.is_lockup() || !t.apply_to_karaoke {
        return None;
    }
    let mut p = preset.clone();
    p.font.family = t.emphasis_font.clone();
    p.font.size_px = t.emphasis_size.round() as u32;
    p.colors.text = t.color.clone();
    p.colors.active = t.emphasis_color.clone();
    p.outline_px = t.outline.round() as u32;
    p.shadow_px = (t.shadow * 6.0).round() as u32;
    p.position.y = t.position_y as f64;
    p.uppercase = t.uppercase;
    let mut e = edit_spec.cloned().unwrap_or_default();
    e.position_y = Some(t.position_y as f64);
    e.uppercase = Some(t.uppercase);
    e.active_word_color = Some(t.emphasis_color.clone());
    Some((p, e))
}

pub fn emphasis_words(motion_spec: Option<&serde_json::Value>) -> Vec<String> {
    motion_spec
        .and_then(|m| m.get("emphasis_words"))
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|s| s.as_str().map(norm)).filter(|s| !s.is_empty()).collect())
        .unwrap_or_default()
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}

/// Flag ASS (bold, italic) untuk font yang dibundel; file berbobot tebal dipilih lewat nama keluarganya.
fn font_flags(font: &str) -> (i8, i8) {
    let italic = matches!(font, "DM Serif Display" | "Playfair Display");
    let bold = font == "Montserrat";
    (if bold { -1 } else { 0 }, if italic { -1 } else { 0 })
}

/// Baris `Style:` untuk kata penekanan (LkE), pendukung (LkS), aksen (LkA/LkB/LkL), dan judul hook (LkH).
pub fn styles(t: &TypographyRules, res_x: u32, res_y: u32) -> String {
    let k = res_x.min(res_y) as f64 / 1080.0;
    let back_alpha = (255.0 - 150.0 * t.shadow as f64).round().clamp(0.0, 255.0) as u8;
    let line = |name: &str, font: &str, size: f32, color: &str| {
        let (bold, italic) = font_flags(font);
        format!(
            "Style: {name},{font},{size},{c},{c},&H00000000&,&H{back_alpha:02X}000000&,{bold},{italic},0,0,100,100,0,0,1,{outline:.1},{shadow:.1},5,0,0,0,1\n",
            size = (size as f64 * k * font_scale(font)).round(),
            c = rgb_to_ass_color(color),
            outline = t.outline as f64 * k,
            shadow = (3.0 + 5.0 * t.shadow as f64) * k,
        )
    };
    let boxed = |name: &str, font: &str, size: f64, fill: &str, box_color: &str| {
        let (bold, italic) = font_flags(font);
        let size = size * k * font_scale(font);
        format!(
            "Style: {name},{font},{:.0},{f},{f},{b},{b},{bold},{italic},0,0,100,100,0,0,3,{:.1},0,5,0,0,0,1\n",
            size,
            size * 0.12,
            f = rgb_to_ass_color(fill),
            b = rgb_to_ass_color(box_color),
        )
    };
    let mut out = line("LkE", &t.emphasis_font, t.emphasis_size, &t.emphasis_color) + &line("LkS", &t.support_font, t.support_size, &t.color);
    if let Some(accent) = &t.accent_color {
        out += &line("LkA", t.accent_font.as_deref().unwrap_or(&t.emphasis_font), t.emphasis_size, accent);
        out += &boxed("LkB", &t.emphasis_font, t.emphasis_size as f64, &t.emphasis_color, accent);
        out += &boxed("LkL", &t.support_font, (t.support_size as f64 * 0.55).max(22.0), "#FFFFFF", accent);
    }
    if t.hook_title {
        out += &boxed("LkH", &t.emphasis_font, hook_size(t), "#FFFFFF", "#000000");
    }
    out
}

fn hook_size(t: &TypographyRules) -> f64 {
    (t.emphasis_size as f64 * 0.62).clamp(70.0, 130.0)
}

/// Rentang judul hook (detik) dari motion plan.
pub fn hook_range(motion_spec: &serde_json::Value) -> Option<(f64, f64)> {
    let h = motion_spec.get("hook_title")?;
    let s = h.get("start_ms")?.as_f64()? / 1000.0;
    let e = h.get("end_ms")?.as_f64()? / 1000.0;
    (e > s).then_some((s, e))
}

/// Judul hook: tiap baris di kotak hitam sendiri, muncul bergantian lalu hilang saat kalimat pembuka selesai.
pub fn hook_events(motion_spec: Option<&serde_json::Value>, style: &ClipStyle, res_x: u32, res_y: u32) -> String {
    let t = &style.typography;
    let Some(spec) = motion_spec.filter(|_| t.hook_title) else { return String::new() };
    let Some((s, e)) = hook_range(spec) else { return String::new() };
    let Some(text) = spec.pointer("/hook_title/text").and_then(|v| v.as_str()).map(str::trim).filter(|x| !x.is_empty()) else {
        return String::new();
    };
    let k = res_x.min(res_y) as f64 / 1080.0;
    let max_w = res_x as f64 * 0.78;
    let mut fs = hook_size(t) * k * font_scale(&t.emphasis_font);
    let mut lines: Vec<String> = Vec::new();
    for _ in 0..4 {
        lines = crate::motion_scene::wrap_text(text, fs, &t.emphasis_font, max_w).split("\\N").map(str::to_string).collect();
        let widest = lines.iter().map(|l| estimate_text_width(l, fs, &t.emphasis_font)).fold(0.0, f64::max);
        if lines.len() <= 3 && widest <= max_w {
            break;
        }
        fs *= 0.85;
    }
    let step = fs * 1.32;
    let cy = (t.position_y as f64 - 0.1).max(0.25) * res_y as f64 - step * (lines.len() as f64 - 1.0) / 2.0;
    let end = format_ass_time(e);
    let mut out = String::new();
    for (i, l) in lines.iter().enumerate() {
        let delay = (i as f64 * 0.09).min((e - s) / 3.0);
        out.push_str(&format!(
            "Dialogue: 22,{},{end},LkH,,0,0,0,,{{\\an5\\pos({:.0},{:.0})\\fs{fs:.0}\\bord{:.1}\\fscx118\\fscy118\\t(0,140,\\fscx100\\fscy100)\\fad(60,120)}}{l}\n",
            format_ass_time(s + delay),
            res_x as f64 / 2.0,
            cy + step * i as f64,
            fs * 0.14,
        ));
    }
    out
}

/// Indeks kata penekanan: kata yang dipilih Gemini, atau kata paling "berat" di halaman.
pub fn pick_emphasis(words: &[CaptionWord], chosen: &[String]) -> usize {
    if let Some(i) = words.iter().position(|w| {
        let n = norm(&w.text);
        !n.is_empty() && !STOPWORDS.contains(&n.as_str()) && chosen.iter().any(|c| *c == n)
    }) {
        return i;
    }
    words
        .iter()
        .enumerate()
        .map(|(i, w)| {
            let n = norm(&w.text);
            let digits = n.chars().any(|c| c.is_ascii_digit());
            let score = if STOPWORDS.contains(&n.as_str()) { 0 } else { n.chars().count() + if digits { 6 } else { 0 } };
            (score, std::cmp::Reverse(i), i)
        })
        .max()
        .map(|(_, _, i)| i)
        .unwrap_or(0)
}

/// Teks satu blok dengan reveal per kata (kata yang belum diucapkan transparan).
fn reveal_text(words: &[&CaptionWord], page_start: f64, uppercase: bool, line_break_at: Option<usize>) -> String {
    let mut out = String::new();
    for (i, w) in words.iter().enumerate() {
        if i > 0 {
            out.push_str(if Some(i) == line_break_at { "\\N" } else { " " });
        }
        let dt = ((w.start_s - page_start) * 1000.0).max(0.0).round() as u32;
        let text = if uppercase { w.text.to_uppercase() } else { w.text.clone() };
        if dt < 40 {
            out.push_str(&format!("{{\\alpha&H00&}}{text}"));
        } else {
            out.push_str(&format!("{{\\alpha&HFF&\\t({dt},{},\\alpha&H00&)}}{text}", dt + 60));
        }
    }
    out
}

/// Satu potong teks lockup; posisi relatif titik jangkar blok (pusat horizontal, garis tengah `y`).
struct Item {
    layer: u8,
    style: &'static str,
    /// Tag alignment ASS (4 = kiri-tengah, 6 = kanan-tengah, 5 = tengah, 1 = kiri-bawah).
    an: u8,
    dx: f64,
    dy: f64,
    size: f64,
    text: String,
    extra: String,
}

/// Rentang halaman yang tidak bertabrakan dengan hit frame (None = halaman dilewati).
fn clear_of_hits(start: f64, end: f64, hits: &[(f64, f64)]) -> Option<(f64, f64)> {
    let (mut s, mut e) = (start, end);
    for &(a, b) in hits {
        if b <= s || a >= e {
            continue;
        }
        let mid = (start + end) / 2.0;
        if mid >= a && mid <= b {
            return None;
        }
        if mid < a {
            e = e.min(a);
        } else {
            s = s.max(b);
        }
    }
    (e - s > 0.25).then_some((s, e))
}

pub fn events(
    pages: &[CaptionPage],
    style: &ClipStyle,
    chosen: &[String],
    hits: &[(f64, f64)],
    res_x: u32,
    res_y: u32,
    muted: impl Fn(f64) -> bool,
) -> String {
    let t = &style.typography;
    let k = res_x.min(res_y) as f64 / 1080.0;
    let accent = t.accent_color.as_deref().map(rgb_to_ass_color);
    let every = t.accent_every.max(2) as usize;
    let mut out = String::new();
    let mut n = 0usize;

    for page in pages {
        if page.words.is_empty() || muted((page.start_s + page.end_s) / 2.0) {
            continue;
        }
        let Some((p_start, p_end)) = clear_of_hits(page.start_s, page.end_s, hits) else {
            continue;
        };
        let accent_here = accent.as_ref().filter(|_| n % every == every - 1);
        let accent_kind = accent_here.map(|_| t.accent_style.as_str());
        let variant = match (t.layout.as_str(), accent_kind) {
            // Kotak aksen + label butuh ruang di atas kata besar
            (_, Some("box")) => 0,
            ("kinetic", _) => n % 3,
            ("stacked", _) => 1,
            _ => 0,
        };
        n += 1;

        let e = pick_emphasis(&page.words, chosen);
        let pre: Vec<&CaptionWord> = page.words[..e].iter().collect();
        let post: Vec<&CaptionWord> = page.words[e + 1..].iter().collect();
        let emph = &page.words[e];
        let (emph_style, emph_font) = match accent_kind {
            Some("serif") => ("LkA", t.accent_font.as_deref().unwrap_or(&t.emphasis_font)),
            Some("box") => ("LkB", t.emphasis_font.as_str()),
            _ => ("LkE", t.emphasis_font.as_str()),
        };
        let emph_text = if accent_kind == Some("serif") {
            emph.text.to_lowercase()
        } else if t.emphasis_uppercase || t.uppercase {
            emph.text.to_uppercase()
        } else {
            emph.text.clone()
        };
        let case = |s: String| if t.uppercase { s.to_uppercase() } else { s };
        let join = |ws: &[&CaptionWord]| case(ws.iter().map(|w| w.text.clone()).collect::<Vec<_>>().join(" "));
        let half = |ws: &[&CaptionWord]| (ws.len() >= 2).then(|| ws.len().div_ceil(2));
        let width = |s: &str, size: f64, font: &str| estimate_text_width(s, size, font);

        let es = t.emphasis_size as f64 * k * font_scale(emph_font);
        let ss = t.support_size as f64 * k * font_scale(&t.support_font);
        let gap = 0.22 * ss;
        let emph_w = width(&emph_text, es, emph_font);
        let dt = ((emph.start_s - p_start) * 1000.0).max(0.0).round() as u32;
        let pop = format!("\\fscx86\\fscy86\\t({dt},{},\\fscx100\\fscy100)", dt + 160);
        let accent_tags = match (accent_kind, accent_here) {
            (Some("serif"), Some(c)) => format!("\\3c{c}\\bord{:.1}\\blur{:.1}", 2.5 * k, 7.0 * k),
            (Some("box"), _) => format!("\\bord{:.1}\\shad0", es * 0.12),
            (Some(_), Some(c)) => format!("\\1c{c}"),
            _ => String::new(),
        };
        let blur_in = if t.glow > 0.0 { format!("\\blur{:.1}\\t({dt},{},\\blur0)", 9.0 * k, dt + 180) } else { String::new() };
        let emph_extra = format!("\\alpha&HFF&{pop}\\t({dt},{},\\alpha&H00&){blur_in}{accent_tags}", dt + 50);
        let emph_item = |an: u8, dx: f64, dy: f64| Item {
            layer: 12,
            style: emph_style,
            an,
            dx,
            dy,
            size: es,
            text: emph_text.clone(),
            extra: emph_extra.clone(),
        };
        // Cahaya lembut: salinan kata di bawahnya, isi transparan, outline lebar yang di-blur
        let glow_item = |it: &Item| {
            let a = (255.0 - 170.0 * t.glow as f64).round().clamp(0.0, 255.0) as u8;
            Item {
                layer: 10,
                style: "LkE",
                an: it.an,
                dx: it.dx,
                dy: it.dy,
                size: it.size,
                text: it.text.clone(),
                extra: format!(
                    "\\1a&HFF&\\3a&HFF&\\4a&HFF&\\3c{}\\bord{:.1}\\blur{:.1}{pop}\\t({dt},{},\\3a&H{a:02X}&)",
                    rgb_to_ass_color(t.glow_color.as_deref().unwrap_or(&t.emphasis_color)),
                    es * 0.08 * t.glow as f64 + 2.0 * k,
                    es * 0.12,
                    dt + 50
                ),
            }
        };
        let sup = |an: u8, dx: f64, dy: f64, size: f64, ws: &[&CaptionWord], brk: Option<usize>| Item {
            layer: 11,
            style: "LkS",
            an,
            dx,
            dy,
            size,
            text: reveal_text(ws, p_start, t.uppercase, brk),
            extra: String::new(),
        };

        // Susun item & lebar total blok untuk varian ini
        let (mut items, total_w): (Vec<Item>, f64) = match variant {
            // Bertingkat vertikal: pendukung di atas, kata besar, pendukung di bawah
            1 => {
                let mut v = vec![emph_item(5, 0.0, 0.0)];
                let mut w = emph_w;
                if !pre.is_empty() {
                    v.push(sup(2, 0.0, -es * 0.42, ss, &pre, None));
                    w = w.max(width(&join(&pre), ss, &t.support_font));
                }
                if !post.is_empty() {
                    v.push(sup(8, 0.0, es * 0.42, ss, &post, None));
                    w = w.max(width(&join(&post), ss, &t.support_font));
                }
                (v, w)
            }
            // Tiga ukuran: pendukung sedang di atas-kiri, kata besar, pendukung kecil di kanan bawah
            2 => {
                let mid = ss * 1.4;
                let small = ss * 0.85;
                let post_w = if post.is_empty() { 0.0 } else { width(&join(&post), small, &t.support_font) };
                let row = emph_w + if post.is_empty() { 0.0 } else { gap + post_w };
                let x0 = -row / 2.0;
                let mut v = vec![emph_item(4, x0, 0.0)];
                let mut w = row;
                if !pre.is_empty() {
                    v.push(sup(1, x0 + es * 0.04, -es * 0.38, mid, &pre, None));
                    w = w.max(width(&join(&pre), mid, &t.support_font));
                }
                if !post.is_empty() {
                    v.push(sup(4, x0 + emph_w + gap, es * 0.16, small, &post, half(&post).filter(|_| post.len() > 2)));
                }
                (v, w)
            }
            // Mendatar: pendukung bertumpuk | KATA | pendukung bertumpuk
            _ => {
                let stack_w = |ws: &[&CaptionWord]| match half(ws) {
                    Some(m) => width(&join(&ws[..m]), ss, &t.support_font).max(width(&join(&ws[m..]), ss, &t.support_font)),
                    None => ws.first().map(|w| width(&case(w.text.clone()), ss, &t.support_font)).unwrap_or(0.0),
                };
                let pre_w = stack_w(&pre);
                let post_w = stack_w(&post);
                let gaps = gap * (!pre.is_empty() as u8 + !post.is_empty() as u8) as f64;
                let total = pre_w + emph_w + post_w + gaps;
                let x0 = -total / 2.0;
                let x_emph = x0 + pre_w + if pre.is_empty() { 0.0 } else { gap };
                let mut v = vec![emph_item(4, x_emph, 0.0)];
                if !pre.is_empty() {
                    v.push(sup(6, x0 + pre_w, 0.0, ss, &pre, half(&pre)));
                }
                if !post.is_empty() {
                    v.push(sup(4, x_emph + emph_w + gap, 0.0, ss, &post, half(&post)));
                }
                (v, total)
            }
        };

        if let Some(main) = items.iter().find(|it| it.style == "LkE").filter(|_| t.glow > 0.0) {
            let g = glow_item(main);
            items.push(g);
        }
        if let (Some("box"), Some(label), Some(main)) = (accent_kind, &t.accent_label, items.iter().find(|it| it.style == "LkB")) {
            let ls = (ss * 0.55).max(22.0 * k);
            let x = if main.an == 4 { main.dx + emph_w / 2.0 } else { main.dx };
            items.push(Item {
                layer: 13,
                style: "LkL",
                an: 2,
                dx: x,
                dy: -es * 0.62,
                size: ls,
                text: label.to_uppercase(),
                extra: format!("\\bord{:.1}\\shad0\\alpha&HFF&\\t({dt},{},\\alpha&H00&)", ls * 0.35, dt + 80),
            });
        }

        let max_w = res_x as f64 * 0.9;
        let f = if total_w > max_w { max_w / total_w } else { 1.0 };
        let cx = res_x as f64 / 2.0;
        let jitter = if t.layout == "kinetic" { [0.0, -0.025, 0.02][variant] } else { 0.0 };
        let cy = (t.position_y as f64 + jitter) * res_y as f64;
        let start = format_ass_time(p_start);
        let end = format_ass_time(p_end);
        for it in items {
            out.push_str(&format!(
                "Dialogue: {},{start},{end},{},,0,0,0,,{{\\an{}\\pos({:.0},{:.0})\\fs{:.0}\\fad(0,80){}}}{}\n",
                it.layer,
                it.style,
                it.an,
                cx + it.dx * f,
                cy + it.dy * f,
                it.size * f,
                it.extra,
                it.text
            ));
        }
    }
    out
}

/// Style ASS untuk hit frame: kata raksasa (HitW) dan HUD kamera (HitH).
pub fn hit_styles(res_x: u32, res_y: u32) -> String {
    let k = res_x.min(res_y) as f64 / 1080.0;
    format!(
        "Style: HitW,Montserrat Black,{:.0},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H96000000&,0,0,0,0,100,100,0,0,1,0,{:.1},5,0,0,0,1\n\
         Style: HitH,Montserrat,{:.0},&H00FFFFFF&,&H00FFFFFF&,&H00000000&,&H00000000&,-1,0,0,0,100,100,2,0,1,0,0,7,0,0,0,1\n",
        150.0 * k,
        6.0 * k,
        40.0 * k
    )
}

/// Event hit frame dari `hit_moments` motion plan: kata raksasa di tengah + HUD REC (gaya glitch_rec).
pub fn hit_events(motion_spec: Option<&serde_json::Value>, res_x: u32, res_y: u32) -> String {
    let Some(spec) = motion_spec else { return String::new() };
    let Some(list) = spec.get("hit_moments").and_then(|v| v.as_array()) else { return String::new() };
    let rec = spec.pointer("/clip_style/effects/hit_style").and_then(|v| v.as_str()) != Some("flash");
    let upper = spec.pointer("/clip_style/typography/emphasis_uppercase").and_then(|v| v.as_bool()).unwrap_or(false);
    let (w, h) = (res_x as f64, res_y as f64);
    let k = res_x.min(res_y) as f64 / 1080.0;
    let mut out = String::new();
    for hm in list {
        let (Some(s), Some(e)) = (hm.get("start_ms").and_then(|v| v.as_f64()), hm.get("end_ms").and_then(|v| v.as_f64())) else {
            continue;
        };
        let (s, e) = (s / 1000.0, e / 1000.0);
        let word = hm.get("word").and_then(|v| v.as_str()).unwrap_or("").trim();
        let (start, end) = (format_ass_time(s), format_ass_time(e));
        if !word.is_empty() {
            let text = if upper { word.to_uppercase() } else { word.to_lowercase() };
            let fs = (150.0 * k).min(w * 0.9 / (text.chars().count().max(1) as f64 * 0.62));
            out.push_str(&format!(
                "Dialogue: 20,{start},{end},HitW,,0,0,0,,{{\\an5\\pos({:.0},{:.0})\\fs{fs:.0}\\fscx130\\fscy130\\t(0,140,\\fscx100\\fscy100)\\fad(0,90)}}{text}\n",
                w / 2.0,
                h * 0.62
            ));
        }
        if rec {
            let m = 60.0 * k;
            let secs = s.max(0.0);
            let tc = format!("00:00:{:02}:{:02}", (secs as u32) % 60, ((secs.fract()) * 30.0) as u32);
            out.push_str(&format!(
                "Dialogue: 21,{start},{end},HitH,,0,0,0,,{{\\an7\\pos({m:.0},{:.0})}}{{\\1c&H0000FF&}}●{{\\1c&HFFFFFF&}} REC\n",
                m * 1.6
            ));
            out.push_str(&format!(
                "Dialogue: 21,{start},{end},HitH,,0,0,0,,{{\\an9\\pos({:.0},{:.0})}}{tc}\n",
                w - m,
                m * 1.6
            ));
            let bw = (3.0 * k).max(1.0);
            let arm = 70.0 * k;
            let corner = |x: f64, y: f64, sx: f64, sy: f64| {
                format!(
                    "Dialogue: 21,{start},{end},HitH,,0,0,0,,{{\\an7\\pos(0,0)\\p1\\bord0\\shad0}}m {x:.0} {y:.0} l {:.0} {y:.0} l {:.0} {:.0} l {:.0} {:.0} l {:.0} {:.0} l {x:.0} {:.0}{{\\p0}}\n",
                    x + sx * arm, x + sx * arm, y + sy * bw, x + sx * bw, y + sy * bw, x + sx * bw, y + sy * arm, y + sy * arm
                )
            };
            out.push_str(&corner(m, m * 3.2, 1.0, 1.0));
            out.push_str(&corner(w - m, m * 3.2, -1.0, 1.0));
            out.push_str(&corner(m, h - m * 3.2, 1.0, -1.0));
            out.push_str(&corner(w - m, h - m * 3.2, -1.0, -1.0));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use clipforge_motion::style::StyleLibrary;

    fn style(id: &str) -> ClipStyle {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../seed/styles");
        StyleLibrary::new(dir).get(id).unwrap()
    }

    fn pages(n: usize) -> Vec<CaptionPage> {
        (0..n)
            .map(|i| {
                let t0 = i as f64 * 1.5;
                let words: Vec<CaptionWord> = ["lu", "yang", "dulu"]
                    .iter()
                    .enumerate()
                    .map(|(j, w)| CaptionWord { idx: (i * 3 + j) as i32, start_s: t0 + j as f64 * 0.4, end_s: t0 + j as f64 * 0.4 + 0.35, text: w.to_string(), interpolated: false })
                    .collect();
                CaptionPage { id: i, start_s: t0, end_s: t0 + 1.4, text: "lu yang dulu".into(), words }
            })
            .collect()
    }

    #[test]
    fn box_accent_adds_label_and_glow() {
        let s = style("podcast_sorotan");
        let css = styles(&s.typography, 1080, 1920);
        assert!(css.contains("Style: LkE,Poppins ExtraBold,"));
        assert!(css.contains("Style: LkB,Poppins ExtraBold,") && css.contains(",3,"));
        let ev = events(&pages(6), &s, &[], &[], 1080, 1920, |_| false);
        assert_eq!(ev.matches(",LkB,").count(), 1, "aksen kotak tiap 6 halaman");
        assert!(ev.contains(",LkL,") && ev.contains("SOROTAN"));
        assert!(ev.matches("Dialogue: 10,").count() >= 5, "glow di bawah kata besar non-aksen");
    }

    #[test]
    fn serif_accent_is_lowercase_italic_and_hook_mutes_captions() {
        let s = style("clipper_hook_oranye");
        let css = styles(&s.typography, 1080, 1920);
        assert!(css.contains("Style: LkA,DM Serif Display,") && css.contains("Style: LkE,Anton,"));
        assert!(css.contains("Style: LkH,Anton,"));
        let ev = events(&pages(4), &s, &[], &[], 1080, 1920, |_| false);
        assert_eq!(ev.matches(",LkA,").count(), 2);
        assert!(ev.contains("}dulu") && ev.contains("}DULU"));

        let spec = serde_json::json!({ "hook_title": { "text": "NGE-SAVE NAMA ANAK? CV?", "start_ms": 0, "end_ms": 2500 } });
        let hook = hook_events(Some(&spec), &s, 1080, 1920);
        assert!(hook.contains(",LkH,") && hook.contains("NGE-SAVE"));
        assert_eq!(hook_range(&spec), Some((0.0, 2.5)));
        let muted = events(&pages(4), &s, &[], &[(0.0, 2.5)], 1080, 1920, |_| false);
        assert!(!muted.contains("Dialogue: 12,0:00:00.00,"), "caption tidak tampil bersamaan dengan hook");
    }
}

