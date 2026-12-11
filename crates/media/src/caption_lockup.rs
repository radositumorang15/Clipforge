//! Tipografi "lockup": per halaman caption, satu kata penekanan tampil besar dan kata
//! pendukung kecil bertumpuk di sampingnya ("didasari rasa | KESAL"), muncul per kata.

use clipforge_motion::style::{ClipStyle, TypographyRules};

use crate::caption::{
    format_ass_time, rgb_to_ass_color, CaptionEditSpec, CaptionPage, CaptionPresetSpec, CaptionWord,
};
use crate::motion_scene::{baseline_and_cap, estimate_text_width, font_metrics, font_scale, measure_text_width};

pub(crate) const STOPWORDS: &[&str] = &[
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

pub(crate) fn norm(s: &str) -> String {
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
    if t.layout == "build" {
        return crate::caption_build::styles(t, res_x, res_y);
    }
    if t.mode == "kinetic_lockups" || t.layout == "kinetic_lockups" || t.text_anim == "quote_card" {
        return crate::caption_quote_card::styles(t, res_x, res_y);
    }
    if t.layout == "editorial_red" || t.text_anim == "jude_red" {
        return crate::caption_editorial_red::styles(t, res_x, res_y);
    }
    if t.layout == "seamless_crimson" || t.text_anim == "crimson_blur" {
        return crate::caption_seamless_crimson::styles(t, res_x, res_y);
    }
    if t.layout == "malaka_card" || t.text_anim == "malaka_editorial" {
        return crate::caption_malaka_card::styles(t, res_x, res_y);
    }
    if matches!(t.layout.as_str(), "crimson_cinema_card" | "crimson_cinema_full")
        || t.text_anim == "crimson_cinema"
    {
        return crate::caption_crimson_cinema::styles(t, res_x, res_y);
    }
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
        // Kotak aksen & label digambar sebagai vektor rapat (LkD); teksnya tanpa kotak bawaan libass
        out += &line("LkB", &t.emphasis_font, t.emphasis_size, "#FFFFFF");
        out += &line("LkL", &t.support_font, (t.support_size * 0.55).max(22.0), "#FFFFFF");
        out += &format!(
            "Style: LkD,Arial,20,{c},{c},&H00000000&,&H00000000&,0,0,0,0,100,100,0,0,1,0,0,7,0,0,0,1\n",
            c = rgb_to_ass_color(accent)
        );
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
pub fn hook_events(
    motion_spec: Option<&serde_json::Value>,
    style: &ClipStyle,
    res_x: u32,
    res_y: u32,
    place: Placement,
) -> String {
    let t = &style.typography;
    // hook_behind: judul digambar terpisah di belakang subjek (`behind_text`)
    let Some(spec) = motion_spec.filter(|_| t.hook_title && !t.hook_behind) else { return String::new() };
    let Some((s, e)) = hook_range(spec) else { return String::new() };
    let Some(text) = hook_text(spec) else { return String::new() };
    let (fs, lines) = hook_lines(t, text, res_x, res_y, place.scale);
    let step = fs * 1.32;
    let block_h = step * lines.len() as f64;
    let mut center = place.y;
    if let Some(min_top) = place.min_top {
        center = center.max(min_top + block_h / 2.0).min(res_y as f64 * 0.85 - block_h / 2.0);
    }
    let cy = center - step * (lines.len() as f64 - 1.0) / 2.0;
    let end = format_ass_time(e);
    let mut out = String::new();
    for (i, l) in lines.iter().enumerate() {
        let delay = (i as f64 * 0.09).min((e - s) / 3.0);
        out.push_str(&format!(
            "Dialogue: 22,{},{end},LkH,,0,0,0,,{{\\an5\\pos({:.0},{:.0})\\fs{fs:.0}\\bord{:.1}\\fscx118\\fscy118\\t(0,140,\\fscx100\\fscy100)\\fad(60,120)}}{l}\n",
            format_ass_time(s + delay),
            place.x,
            cy + step * i as f64,
            fs * 0.14,
        ));
    }
    out
}

pub fn hook_text(motion_spec: &serde_json::Value) -> Option<&str> {
    motion_spec.pointer("/hook_title/text").and_then(|v| v.as_str()).map(str::trim).filter(|x| !x.is_empty())
}

/// Ukuran font & baris judul hook (maks. 3 baris selebar 78% kanvas, sebelum pengali `scale`).
pub fn hook_lines(t: &TypographyRules, text: &str, res_x: u32, res_y: u32, scale: f64) -> (f64, Vec<String>) {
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
    (fs * scale, lines)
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
    reveal_text_soft(words, page_start, uppercase, line_break_at, false)
}

/// `soft`: fade+blur ±280ms; selain itu alpha cepat 60ms.
fn reveal_text_soft(
    words: &[&CaptionWord],
    page_start: f64,
    uppercase: bool,
    line_break_at: Option<usize>,
    soft: bool,
) -> String {
    let mut out = String::new();
    for (i, w) in words.iter().enumerate() {
        if i > 0 {
            out.push_str(if Some(i) == line_break_at { "\\N" } else { " " });
        }
        let dt = ((w.start_s - page_start) * 1000.0).max(0.0).round() as u32;
        let text = if uppercase { w.text.to_uppercase() } else { w.text.clone() };
        if soft {
            out.push_str(&format!(
                "{{\\alpha&HFF&\\blur4\\t({dt},{},\\alpha&H00&\\blur0)}}{text}",
                dt + 280
            ));
        } else if dt < 40 {
            out.push_str(&format!("{{\\alpha&H00&}}{text}"));
        } else {
            out.push_str(&format!("{{\\alpha&HFF&\\t({dt},{},\\alpha&H00&)}}{text}", dt + 60));
        }
    }
    out
}

/// Posisi blok teks (titik tengah, px kanvas) dan pengali ukurannya.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub x: f64,
    pub y: f64,
    pub scale: f64,
    /// Batas atas blok (px) agar tidak menutupi wajah; hanya untuk posisi otomatis.
    pub min_top: Option<f64>,
}

/// Satu potong teks lockup; posisi relatif titik jangkar blok.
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
    /// Persegi vektor (lebar, tinggi) berpusat di (dx, dy); `text` & `size` diabaikan.
    rect: Option<(f64, f64)>,
}

impl Item {
    #[allow(clippy::too_many_arguments)]
    fn text(layer: u8, style: &'static str, an: u8, dx: f64, dy: f64, size: f64, text: String, extra: String) -> Self {
        Item { layer, style, an, dx, dy, size, text, extra, rect: None }
    }
}

pub(crate) fn text_width(s: &str, size: f64, font: &str) -> f64 {
    measure_text_width(s, size, font).unwrap_or_else(|| estimate_text_width(s, size, font))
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

/// Halaman caption yang tampil: pembagian kata, aksen, dan varian tata letak.
pub struct PagePlan<'a> {
    pub start_s: f64,
    pub end_s: f64,
    pub pre: Vec<&'a CaptionWord>,
    pub emph: &'a CaptionWord,
    pub post: Vec<&'a CaptionWord>,
    /// `serif` | `box` | `color` pada halaman beraksen.
    pub accent: Option<&'a str>,
    /// 0 = mendatar, 1 = bertingkat, 2 = tiga ukuran (kinetic), 3 = baris berkotak aksen.
    pub variant: usize,
}

pub fn plan_pages<'a>(
    pages: &'a [CaptionPage],
    style: &'a ClipStyle,
    chosen: &[String],
    hits: &[(f64, f64)],
    muted: impl Fn(f64) -> bool,
) -> Vec<PagePlan<'a>> {
    let t = &style.typography;
    let every = t.accent_every.max(2) as usize;
    let mut out = Vec::new();
    let mut n = 0usize;
    for page in pages {
        if page.words.is_empty() || muted((page.start_s + page.end_s) / 2.0) {
            continue;
        }
        let Some((start_s, end_s)) = clear_of_hits(page.start_s, page.end_s, hits) else {
            continue;
        };
        let accent = (t.accent_color.is_some() && n % every == every - 1).then_some(t.accent_style.as_str());
        let variant = match (t.layout.as_str(), accent) {
            (_, Some("box")) => 3,
            ("kinetic", _) => n % 3,
            ("stacked", _) => 1,
            _ => 0,
        };
        n += 1;
        let e = pick_emphasis(&page.words, chosen);
        out.push(PagePlan {
            start_s,
            end_s,
            pre: page.words[..e].iter().collect(),
            emph: &page.words[e],
            post: page.words[e + 1..].iter().collect(),
            accent,
            variant,
        });
    }
    out
}

/// Teks kata penekanan sesuai aksen & aturan huruf besar gaya.
pub fn emphasis_text(t: &TypographyRules, accent: Option<&str>, word: &str) -> String {
    match accent {
        Some("serif") => word.to_lowercase(),
        Some("box") => word.to_uppercase(),
        _ if t.emphasis_uppercase || t.uppercase => word.to_uppercase(),
        _ => word.to_string(),
    }
}

/// Ukuran (px) kata besar & kata pendukung setelah normalisasi font.
fn sizes(t: &TypographyRules, k: f64, emph_font: &str, boxed: bool) -> (f64, f64) {
    let es = t.emphasis_size as f64 * k * font_scale(emph_font) * if boxed { BOX_ROW_SCALE } else { 1.0 };
    (es, t.support_size as f64 * k * font_scale(&t.support_font))
}

/// Baris berkotak aksen memakai kata besar yang sedikit diperkecil agar kata pendukung muat sebaris.
const BOX_ROW_SCALE: f64 = 0.8;

/// Geometri kotak aksen untuk ukuran baris `rs`: (padding x, tinggi kotak, tinggi kapital).
fn box_geometry(font: &str, rs: f64) -> (f64, f64, f64) {
    let (_, cap) = baseline_and_cap(font, rs);
    (0.30 * cap, cap * 1.48, cap)
}

/// Label kecil di atas kotak: (ukuran font, tinggi kapital).
fn label_size(support_font: &str, row_cap: f64) -> (f64, f64) {
    let (_, _, cap_ratio) = font_metrics(support_font);
    let cap = 0.30 * row_cap;
    (cap / cap_ratio, cap)
}

/// Jarak terjauh tepi atas blok caption di atas titik jangkarnya (px), untuk menghindari wajah.
fn caption_top_extent(t: &TypographyRules, k: f64) -> f64 {
    let (es, ss) = sizes(t, k, &t.emphasis_font, false);
    let (_, ec) = baseline_and_cap(&t.emphasis_font, es);
    let (_, sc) = baseline_and_cap(&t.support_font, ss);
    let stacked = ec / 2.0 + STACK_GAP * sc + sc * 1.15;
    let boxed = if t.accent_style == "box" && t.accent_color.is_some() {
        let (rs, _) = sizes(t, k, &t.emphasis_font, true);
        let (_, bh, rc) = box_geometry(&t.emphasis_font, rs);
        let (_, lc) = label_size(&t.support_font, rc);
        bh / 2.0 + LABEL_GAP * rc + lc * LABEL_H
    } else {
        0.0
    };
    stacked.max(boxed)
}

/// Jarak vertikal pendukung↔kata besar (× tinggi kapital pendukung). Lebih rapat = stack “nempel” di samping wajah.
const STACK_GAP: f64 = 0.28;
const LABEL_GAP: f64 = 0.16;
const LABEL_H: f64 = 2.0;

/// Posisi otomatis blok caption: `position_y` gaya, diturunkan ke bawah dagu bila wajah terdeteksi.
/// `align` right + `caption_behind` → ~58% (kantong shadow kanan, ref Poins single-speaker).
/// Dengan `caption_behind`, wajah tidak mendorong teks ke bawah — teks tetap setinggi bahu/wajah.
/// `face_cx`: median wajah — `align: auto` menaruh teks di sisi lawan muka.
pub fn auto_caption_placement(
    t: &TypographyRules,
    res_x: u32,
    res_y: u32,
    face_floor: Option<f64>,
    face_cx: Option<f64>,
) -> Placement {
    let k = res_x.min(res_y) as f64 / 1080.0;
    let (w, h) = (res_x as f64, res_y as f64);
    let mut y = t.position_y as f64 * h;
    if let Some(floor) = face_floor.filter(|_| !t.caption_behind) {
        let need = floor * h + 0.018 * h + caption_top_extent(t, k);
        y = y.max(need).min(0.8 * h);
    }
    // caption_behind + right: teks di zona shadow kanan (ref luma turun tajam >60% lebar).
    // center + caption_behind → 50% (dua pembicara, teks di celah tengah).
    // auto: sisi berlawanan wajah agar caption tidak menutupi muka pemateri.
    let side = crate::caption_build::text_side_for_align(t.align.as_str(), face_cx);
    let x = match (t.align.as_str(), side) {
        ("center", _) if t.caption_behind => w * 0.50,
        ("center", _) => w / 2.0,
        (_, "right") if t.caption_behind => w * 0.58,
        (_, "right") => w * 0.70,
        (_, "left") => w * 0.28,
        _ => w / 2.0,
    };
    Placement { x, y, scale: 1.0, min_top: None }
}

/// Posisi otomatis judul hook (pusat blok), di atas posisi caption kecuali wajah menghalangi.
pub fn auto_hook_placement(t: &TypographyRules, res_x: u32, res_y: u32, face_floor: Option<f64>) -> Placement {
    let h = res_y as f64;
    Placement {
        x: res_x as f64 / 2.0,
        y: (t.position_y as f64 - 0.1).max(0.25) * h,
        scale: 1.0,
        min_top: face_floor.map(|f| f * h + 0.018 * h),
    }
}

/// Item satu halaman dan lebar total bloknya (px sebelum diskalakan).
fn page_items(p: &PagePlan, t: &TypographyRules, k: f64, accent: Option<&str>) -> (Vec<Item>, f64) {
    let (emph_style, emph_font) = match p.accent {
        Some("serif") => ("LkA", t.accent_font.as_deref().unwrap_or(&t.emphasis_font)),
        Some("box") => ("LkB", t.emphasis_font.as_str()),
        _ => ("LkE", t.emphasis_font.as_str()),
    };
    let emph_text = emphasis_text(t, p.accent, &p.emph.text);
    let case = |s: String| if t.uppercase { s.to_uppercase() } else { s };
    let join = |ws: &[&CaptionWord]| case(ws.iter().map(|w| w.text.clone()).collect::<Vec<_>>().join(" "));
    let half = |ws: &[&CaptionWord]| (ws.len() >= 2).then(|| ws.len().div_ceil(2));

    let (es, ss) = sizes(t, k, emph_font, p.accent == Some("box"));
    let (eb, ec) = baseline_and_cap(emph_font, es);
    let (sb, sc) = baseline_and_cap(&t.support_font, ss);
    // Titik an5 yang menaruh pusat huruf kapital tepat di garis jangkar
    let ey = -(eb - ec / 2.0);
    let sy = -(sb - sc / 2.0);
    let gap = 0.22 * ss;
    let emph_w = text_width(&emph_text, es, emph_font);
    let dt = ((p.emph.start_s - p.start_s) * 1000.0).max(0.0).round() as u32;
    // reveal_scale > 0.05 → pop membesar. layout build + 0 → blur+fade (Podcast Cut).
    // stacked/fixed/kinetic + 0 + UPPER → hard pop 1 frame (Poins body "SISTEMNYA").
    let soft = t.reveal_scale > 0.05;
    let hard_pop = !soft && t.layout != "build" && (t.uppercase || t.emphasis_uppercase);
    let fade_only = !soft && !hard_pop;
    let pop_ms = if soft { 400u32 } else { 280u32 };
    let pop = if soft {
        let pop_from = ((100.0 * t.reveal_scale).round() as u32).clamp(10, 90);
        format!(
            "\\fscx{pop_from}\\fscy{pop_from}\\t({dt},{},\\fscx100\\fscy100)",
            dt + pop_ms
        )
    } else {
        String::new()
    };
    let accent_tags = match (p.accent, accent) {
        (Some("serif"), Some(c)) => format!("\\3c{c}\\bord{:.1}\\blur{:.1}", 2.5 * k, 7.0 * k),
        (Some("box"), _) => "\\shad0".to_string(),
        (Some(_), Some(c)) => format!("\\1c{c}"),
        _ => String::new(),
    };
    // caption_behind: blur masuk lebih tebal (motion-blur ala "besar" di ref) lalu tajam.
    let blur_in = if !hard_pop && (t.glow > 0.0 || soft || fade_only) && p.accent != Some("box") {
        let blur = if t.caption_behind && soft {
            14.0 * k
        } else if soft {
            7.0 * k
        } else {
            6.0 * k
        };
        format!("\\blur{blur:.1}\\t({dt},{},\\blur0)", dt + pop_ms)
    } else {
        String::new()
    };
    let fade_ms = if soft { 180 } else { 280 };
    let fade_in = |delay: u32| {
        if hard_pop {
            pop.clone()
        } else {
            format!(
                "\\alpha&HFF&{pop}\\t({},{},\\alpha&H00&)",
                dt + delay,
                dt + delay + fade_ms
            )
        }
    };
    let emph_extra = format!("{}{blur_in}{accent_tags}", fade_in(0));
    let emph_item = |an: u8, dx: f64, dy: f64| Item::text(12, emph_style, an, dx, dy, es, emph_text.clone(), emph_extra.clone());
    // Support: hard pop = muncul penuh; selain itu soft/fade.
    let soft_sup = !hard_pop && (soft || fade_only);
    let page_start = p.start_s;
    let upper = t.uppercase;
    let sup = |an: u8, dx: f64, dy: f64, size: f64, ws: &[&CaptionWord], brk: Option<usize>| {
        Item::text(
            11,
            "LkS",
            an,
            dx,
            dy,
            size,
            reveal_text_soft(ws, page_start, upper, brk, soft_sup),
            String::new(),
        )
    };

    let (mut items, total_w): (Vec<Item>, f64) = match p.variant {
        // Bertingkat vertikal: pendukung di atas, kata besar, pendukung di bawah.
        // Bila caption_behind / align kanan: pre sedikit ke kiri (dekat pembicara), post ke kanan.
        1 => {
            let tuck = if t.caption_behind || t.align == "right" {
                emph_w * 0.12
            } else {
                0.0
            };
            let mut v = vec![emph_item(5, 0.0, ey)];
            let mut w = emph_w;
            if !p.pre.is_empty() {
                let pre_w = text_width(&join(&p.pre), ss, &t.support_font);
                v.push(sup(
                    5,
                    -tuck,
                    -ec / 2.0 - STACK_GAP * sc - sb,
                    ss,
                    &p.pre,
                    None,
                ));
                w = w.max(pre_w + tuck);
            }
            if !p.post.is_empty() {
                let descends = !emph_text.chars().all(|c| !"gjpqy".contains(c));
                let below = ec / 2.0 + STACK_GAP * sc + if descends { 0.24 * ec } else { 0.0 };
                let post_w = text_width(&join(&p.post), ss, &t.support_font);
                v.push(sup(5, tuck * 0.55, below - (sb - sc), ss, &p.post, None));
                w = w.max(post_w + tuck * 0.55);
            }
            (v, w)
        }
        // Tiga ukuran: pendukung sedang di atas-kiri, kata besar, pendukung kecil di kanan bawah
        2 => {
            let mid = ss * 1.4;
            let small = ss * 0.85;
            let post_w = if p.post.is_empty() { 0.0 } else { text_width(&join(&p.post), small, &t.support_font) };
            let row = emph_w + if p.post.is_empty() { 0.0 } else { gap + post_w };
            let x0 = -row / 2.0;
            let mut v = vec![emph_item(4, x0, ey)];
            let mut w = row;
            if !p.pre.is_empty() {
                v.push(sup(1, x0 + es * 0.04, -ec / 2.0 - 0.3 * sc, mid, &p.pre, None));
                w = w.max(text_width(&join(&p.pre), mid, &t.support_font));
            }
            if !p.post.is_empty() {
                let long = half(&p.post).filter(|_| p.post.len() > 2);
                v.push(sup(4, x0 + emph_w + gap, ec * 0.3, small, &p.post, long));
            }
            (v, w)
        }
        // Sebaris "PERNAH [MALU!]": kata sebelum + kata berkotak rapat, label di atas kotak,
        // kata sesudahnya kecil di bawah
        3 => {
            let (rb, rc) = (eb, ec);
            let (padx, bh, _) = box_geometry(emph_font, es);
            let bw = emph_w + 2.0 * padx;
            let pre_text = join(&p.pre).to_uppercase();
            let pre_w = if p.pre.is_empty() { 0.0 } else { text_width(&pre_text, es, emph_font) };
            let row_gap = if p.pre.is_empty() { 0.0 } else { 0.22 * rc };
            let row = pre_w + row_gap + bw;
            let x0 = -row / 2.0;
            let bx = x0 + pre_w + row_gap + bw / 2.0;
            let ty = -(rb - rc / 2.0);
            let mut v = Vec::new();
            if !p.pre.is_empty() {
                let text = reveal_text(&p.pre, p.start_s, true, None);
                v.push(Item::text(11, "LkB", 6, x0 + pre_w, ty, es, text, "\\shad0".to_string()));
            }
            v.push(Item { rect: Some((bw, bh)), ..Item::text(12, "LkD", 5, bx, 0.0, 0.0, String::new(), fade_in(0)) });
            v.push(emph_item(5, bx, ty));
            if let Some(label) = t.accent_label.as_deref().map(str::trim).filter(|l| !l.is_empty()) {
                let label = label.to_uppercase();
                let (ls, lc) = label_size(&t.support_font, rc);
                let (lb, _) = baseline_and_cap(&t.support_font, ls);
                let lw = text_width(&label, ls, &t.support_font) + 1.1 * lc;
                let lh = lc * LABEL_H;
                let lx = bx - bw / 2.0 + lw / 2.0;
                let ly = -bh / 2.0 - LABEL_GAP * rc - lh / 2.0;
                v.push(Item { rect: Some((lw, lh)), ..Item::text(12, "LkD", 5, lx, ly, 0.0, String::new(), fade_in(60)) });
                v.push(Item::text(13, "LkL", 5, lx, ly - (lb - lc / 2.0), ls, label, format!("\\bord0\\shad0{}", fade_in(60))));
            }
            if !p.post.is_empty() {
                let below = bh / 2.0 + STACK_GAP * sc;
                v.push(sup(5, 0.0, below - (sb - sc), ss, &p.post, None));
            }
            let post_w = if p.post.is_empty() { 0.0 } else { text_width(&join(&p.post), ss, &t.support_font) };
            (v, row.max(post_w))
        }
        // Mendatar: pendukung bertumpuk | KATA | pendukung bertumpuk
        _ => {
            let stack_w = |ws: &[&CaptionWord]| match half(ws) {
                Some(m) => text_width(&join(&ws[..m]), ss, &t.support_font).max(text_width(&join(&ws[m..]), ss, &t.support_font)),
                None => ws.first().map(|w| text_width(&case(w.text.clone()), ss, &t.support_font)).unwrap_or(0.0),
            };
            let pre_w = stack_w(&p.pre);
            let post_w = stack_w(&p.post);
            let gaps = gap * (!p.pre.is_empty() as u8 + !p.post.is_empty() as u8) as f64;
            let total = pre_w + emph_w + post_w + gaps;
            let x0 = -total / 2.0;
            let x_emph = x0 + pre_w + if p.pre.is_empty() { 0.0 } else { gap };
            let mut v = vec![emph_item(4, x_emph, ey)];
            if !p.pre.is_empty() {
                v.push(sup(6, x0 + pre_w, sy, ss, &p.pre, half(&p.pre)));
            }
            if !p.post.is_empty() {
                v.push(sup(4, x_emph + emph_w + gap, sy, ss, &p.post, half(&p.post)));
            }
            (v, total)
        }
    };

    // Cahaya lembut: salinan kata besar di bawahnya, isi transparan, outline lebar yang di-blur
    if let Some(main) = items.iter().find(|it| it.style == "LkE").filter(|_| t.glow > 0.0) {
        let a = (255.0 - 170.0 * t.glow as f64).round().clamp(0.0, 255.0) as u8;
        let glow = Item::text(
            10,
            "LkE",
            main.an,
            main.dx,
            main.dy,
            main.size,
            main.text.clone(),
            format!(
                "\\1a&HFF&\\3a&HFF&\\4a&HFF&\\3c{}\\bord{:.1}\\blur{:.1}{pop}\\t({dt},{},\\3a&H{a:02X}&)",
                rgb_to_ass_color(t.glow_color.as_deref().unwrap_or(&t.emphasis_color)),
                es * 0.08 * t.glow as f64 + 2.0 * k,
                es * 0.12,
                dt + 50
            ),
        );
        items.push(glow);
    }
    (items, total_w)
}

#[allow(clippy::too_many_arguments)]
pub fn events(
    pages: &[CaptionPage],
    style: &ClipStyle,
    chosen: &[String],
    hits: &[(f64, f64)],
    res_x: u32,
    res_y: u32,
    placement: impl Fn(f64) -> Placement,
    muted: impl Fn(f64) -> bool,
) -> String {
    let t = &style.typography;
    let k = res_x.min(res_y) as f64 / 1080.0;
    let accent = t.accent_color.as_deref().map(rgb_to_ass_color);
    // Slide keluar dari shadow kanan → ke kantong samping wajah (±0.45s, trail blur).
    let slide = t.caption_behind && t.reveal_scale > 0.05;
    let slide_px = 128.0 * k;
    let slide_ms = 450u32;
    let mut out = String::new();
    for p in plan_pages(pages, style, chosen, hits, muted) {
        let place = placement((p.start_s + p.end_s) / 2.0);
        let (items, total_w) = page_items(&p, t, k, accent.as_deref());
        let max_w = res_x as f64 * 0.9;
        let f = if total_w * place.scale > max_w { max_w / total_w } else { place.scale };
        let jitter = if t.layout == "kinetic" { [0.0, -0.025, 0.02][p.variant.min(2)] * res_y as f64 } else { 0.0 };
        let (cx, cy) = (place.x, place.y + jitter);
        let start = format_ass_time(p.start_s);
        let end = format_ass_time(p.end_s);
        for it in items {
            let (x, y) = (cx + it.dx * f, cy + it.dy * f);
            let pos = if slide && it.rect.is_none() {
                format!(
                    "\\move({:.0},{y:.0},{x:.0},{y:.0},0,{slide_ms})",
                    x + slide_px
                )
            } else {
                format!("\\pos({x:.0},{y:.0})")
            };
            match it.rect {
                Some((w, h)) => out.push_str(&format!(
                    "Dialogue: {},{start},{end},{},,0,0,0,,{{\\an5\\pos({x:.0},{y:.0})\\bord0\\shad0\\fad(0,80){}\\p1}}m 0 0 l {w:.0} 0 l {w:.0} {h:.0} l 0 {h:.0}{{\\p0}}\n",
                    it.layer,
                    it.style,
                    it.extra,
                    w = w * f,
                    h = h * f,
                )),
                None => out.push_str(&format!(
                    "Dialogue: {},{start},{end},{},,0,0,0,,{{\\an{}{pos}\\fs{:.0}\\fad(0,80){}}}{}\n",
                    it.layer,
                    it.style,
                    it.an,
                    it.size * f,
                    it.extra,
                    it.text
                )),
            }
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

const PILL_RED: &str = "&H2B26E0&";

/// Hit `zoom_text`: frasa putih tebal di pill merah membulat yang bergeser pelan ke kiri, masuk dengan blur.
fn zoom_text_pill(phrase: &str, upper: bool, s: f64, e: f64, w: f64, h: f64, k: f64) -> String {
    let text = if upper { phrase.to_uppercase() } else { phrase.to_lowercase() };
    let chars = text.chars().count().max(1) as f64;
    let per_char = if upper { 0.64 } else { 0.42 };
    let fs = (96.0 * k).min(w * 0.78 / (chars * per_char));
    let (pw, ph) = (chars * fs * per_char + fs * 1.1, fs * 1.35);
    let r = ph * 0.32;
    let c = r * 0.448;
    let pill = format!(
        "m {r:.0} 0 l {:.0} 0 b {:.0} 0 {pw:.0} {:.0} {pw:.0} {r:.0} l {pw:.0} {:.0} b {pw:.0} {:.0} {:.0} {ph:.0} {:.0} {ph:.0} \
         l {r:.0} {ph:.0} b {:.0} {ph:.0} 0 {:.0} 0 {:.0} l 0 {r:.0} b 0 {:.0} {:.0} 0 {r:.0} 0",
        pw - r, pw - r + c, r - c,
        ph - r, ph - r + c, pw - r + c, pw - r,
        r - c, ph - r + c, ph - r,
        r - c, r - c,
    );
    let (y, drift) = (h * 0.6, w * 0.07);
    let (x0, x1) = (w / 2.0 + drift, w / 2.0 - drift);
    let dur = ((e - s) * 1000.0).round().max(1.0) as u32;
    let (start, end) = (format_ass_time(s), format_ass_time(e));
    let mv = format!("\\move({x0:.0},{y:.0},{x1:.0},{y:.0},0,{dur})");
    // Pop singkat: sinkron snap zoom (~280 ms), jangan blur lama yang membuat pill “telat”.
    let pop = "\\fscx118\\fscy118\\t(0,120,\\fscx100\\fscy100)\\fad(40,90)";
    format!(
        "Dialogue: 20,{start},{end},HitW,,0,0,0,,{{\\an5{mv}{pop}\\bord0\\shad{:.1}\\1c{PILL_RED}\\p1}}{pill}{{\\p0}}\n\
         Dialogue: 21,{start},{end},HitW,,0,0,0,,{{\\an5{mv}{pop}\\fs{fs:.0}\\bord0\\shad0\\blur5\\t(0,90,\\blur0)}}{text}\n",
        4.0 * k
    )
}

/// Event hit frame dari `hit_moments` motion plan: kata raksasa di tengah + HUD REC (gaya glitch_rec).
pub fn hit_events(motion_spec: Option<&serde_json::Value>, res_x: u32, res_y: u32) -> String {
    let Some(spec) = motion_spec else { return String::new() };
    let Some(list) = spec.get("hit_moments").and_then(|v| v.as_array()) else { return String::new() };
    let hit_style = spec.pointer("/clip_style/effects/hit_style").and_then(|v| v.as_str());
    let rec = !matches!(hit_style, Some("flash") | Some("zoom_text"));
    let zoom_text = hit_style == Some("zoom_text");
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
        if zoom_text {
            if !word.is_empty() {
                out.push_str(&zoom_text_pill(word, upper, s, e, w, h, k));
            }
            continue;
        }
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
    fn zoom_text_hit_draws_sliding_pill_without_rec_hud() {
        let spec = serde_json::json!({
            "hit_moments": [{ "start_ms": 6000, "end_ms": 7500, "word": "dikisah hidupnya" }],
            "clip_style": { "effects": { "hit_style": "zoom_text" } }
        });
        let ev = hit_events(Some(&spec), 1080, 1920);
        assert!(ev.contains("\\p1") && ev.contains(PILL_RED));
        assert!(ev.contains("\\move(") && ev.contains("dikisah hidupnya"));
        assert!(!ev.contains("REC"));
    }

    #[test]
    fn box_accent_adds_label_and_glow() {
        let s = style("podcast_sorotan");
        let css = styles(&s.typography, 1080, 1920);
        assert!(css.contains("Style: LkE,Poppins ExtraBold,"));
        assert!(css.contains("Style: LkB,Poppins ExtraBold,") && css.contains("Style: LkD,"));
        let ev = events(&pages(6), &s, &[], &[], 1080, 1920, |_| place(), |_| false);
        assert_eq!(ev.matches(",LkD,").count(), 2, "kotak kata + label, tiap 6 halaman");
        assert!(ev.contains("\\p1}m 0 0 l "));
        assert!(ev.contains(",LkL,") && ev.contains("SOROTAN"));
        assert!(ev.contains("}DULU") && ev.contains("}YANG"), "baris kotak huruf besar: LU YANG [DULU]");
        assert!(ev.matches("Dialogue: 10,").count() >= 5, "glow di bawah kata besar non-aksen");
    }

    fn place() -> Placement {
        Placement { x: 540.0, y: 960.0, scale: 1.0, min_top: None }
    }

    #[test]
    fn poins_align_right_places_caption_mid_right() {
        let t = style("poins_smooth_oranye").typography;
        assert_eq!(t.align, "right");
        assert!(t.caption_behind, "Poins: teks di belakang kepala (person-matte)");
        let p = auto_caption_placement(&t, 1080, 1920, None, None);
        assert!((p.x - 1080.0 * 0.58).abs() < 1.0, "x={}", p.x);
        assert!((p.y - 0.48 * 1920.0).abs() < 1.0, "y={}", p.y);
        // caption_behind: face_floor tidak mendorong teks ke bawah dagu
        let beside = auto_caption_placement(&t, 1080, 1920, Some(0.55), None);
        assert!((beside.y - p.y).abs() < 1.0, "y tetap setinggi wajah, got {}", beside.y);
        assert!(t.reveal_scale > 0.3);
    }

    #[test]
    fn auto_align_places_caption_opposite_face() {
        let mut t = style("podcast_calm_blurfade").typography;
        t.align = "auto".into();
        let left = auto_caption_placement(&t, 1080, 1920, None, Some(0.62));
        let right = auto_caption_placement(&t, 1080, 1920, None, Some(0.35));
        assert!((left.x - 1080.0 * 0.28).abs() < 1.0, "wajah kanan → teks kiri {}", left.x);
        assert!((right.x - 1080.0 * 0.70).abs() < 1.0, "wajah kiri → teks kanan {}", right.x);
    }

    #[test]
    fn face_floor_pushes_captions_below_chin_and_scale_applies() {
        let t = style("podcast_sorotan").typography;
        let free = auto_caption_placement(&t, 1080, 1920, None, None);
        assert_eq!(free.y, 960.0);
        let below = auto_caption_placement(&t, 1080, 1920, Some(0.55), None);
        assert!(below.y > 0.55 * 1920.0 + 100.0 && below.y <= 0.8 * 1920.0, "{}", below.y);

        let s = style("podcast_sorotan");
        let big = events(&pages(1), &s, &[], &[], 1080, 1920, |_| Placement { scale: 1.5, ..place() }, |_| false);
        let normal = events(&pages(1), &s, &[], &[], 1080, 1920, |_| place(), |_| false);
        let fs = |ev: &str| ev.lines().find(|l| l.contains(",LkE,")).and_then(|l| l.split("\\fs").nth(1)).and_then(|r| r.split('\\').next()).and_then(|v| v.parse::<f64>().ok()).unwrap();
        assert!(fs(&big) > fs(&normal) * 1.4);
    }

    #[test]
    fn serif_accent_is_lowercase_italic_and_hook_mutes_captions() {
        let s = style("clipper_hook_oranye");
        let css = styles(&s.typography, 1080, 1920);
        assert!(css.contains("Style: LkA,DM Serif Display,") && css.contains("Style: LkE,Anton,"));
        assert!(css.contains("Style: LkH,Anton,"));
        let ev = events(&pages(4), &s, &[], &[], 1080, 1920, |_| place(), |_| false);
        assert_eq!(ev.matches(",LkA,").count(), 2);
        assert!(ev.contains("}dulu") && ev.contains("}DULU"));

        let spec = serde_json::json!({ "hook_title": { "text": "NGE-SAVE NAMA ANAK? CV?", "start_ms": 0, "end_ms": 2500 } });
        let hook = hook_events(Some(&spec), &s, 1080, 1920, auto_hook_placement(&s.typography, 1080, 1920, None));
        assert!(hook.contains(",LkH,") && hook.contains("NGE-SAVE"));
        let low = hook_events(Some(&spec), &s, 1080, 1920, auto_hook_placement(&s.typography, 1080, 1920, Some(0.6)));
        let first_y = |ev: &str| ev.split("\\pos(").nth(1).and_then(|r| r.split(',').nth(1)).and_then(|v| v.split(')').next()).and_then(|v| v.parse::<f64>().ok()).unwrap();
        assert!(first_y(&low) > 0.6 * 1920.0, "hook di bawah wajah");
        assert_eq!(hook_range(&spec), Some((0.0, 2.5)));
        let muted = events(&pages(4), &s, &[], &[(0.0, 2.5)], 1080, 1920, |_| place(), |_| false);
        assert!(!muted.contains("Dialogue: 12,0:00:00.00,"), "caption tidak tampil bersamaan dengan hook");
    }
}

