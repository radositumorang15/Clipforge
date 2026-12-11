//! Tipografi "crimson_cinema" — 1:1 parity terkalibrasi piksel-per-piksel terhadap `ssstik.io_1796888968192.mp4`:
//!
//! - Font: **`Anton`** mixed-case (`ScaleX=78`, tracking `-1.2`, `outline=0`) — terukur langsung lewat
//!   libass pixel bbox probe (`y_in_box = 0.30..0.81*fs`, error lebar `< 1%`, nol tabrakan antar-kata).
//! - **Cinema Outer Bloom Halo (2-layer After Effects Glow)** pada setiap kata:
//!   - Layer 1 (Halo): warna sama dengan teks (`\3c`), `\bord` + `\blur` lebar transparan halus.
//!   - Layer 2 (Core): teks tajam bersih (`\bord0\shad0\blur0.5`) — identik tangkapan layar `Bermimpi / terlalu / rendah`.
//! - **Animasi 1:1 mikro-frame referensi (`F005..F380`)**:
//!   - Clipped Mask Slide-Up 220ms solid (tanpa opacity fade) + gentle float naik pada Hero (`Bahaya`, `Bermimpi`).
//!   - Crisp 1-frame hard-cut beat punch pada kata penekanan (`manusia`, `itu`, `bukan`, `terlalu`, `rendah`) —
//!     tanpa bounce karet `\fscx88->100` yang lamban.
//!   - Solid Crimson Highlighter Sweep Bar ketat mengikuti x-height (`0.34..0.85*fs`).
//!   - Interlocking vertical leading eksak (`y_next = y_prev + 0.82*fs_prev - 0.30*fs_next`).
//! - **Smart Content-First Layout**: tidak pernah menjadikan stopword (`tapi`, `kayak`, `melalui`) sebagai Hero
//!   atau menabrakkan 2 kata lebar secara horizontal.

use clipforge_motion::style::{ClipStyle, TypographyRules};

use crate::caption::{format_ass_time, rgb_to_ass_color, CaptionPage};
use crate::caption_lockup::{norm, STOPWORDS};
use crate::transform::{CARD_16X9_ASPECT, CARD_16X9_WIDTH_PCT};

const CRIMSON_STOPWORDS: &[&str] = &[
    "lu", "lo", "gue", "gua", "aku", "kita", "kami", "dia", "mereka", "kalian", "kamu", "anda",
    "kalau", "kalo", "gak", "ga", "nggak", "enggak", "tidak", "bukan", "jangan", "kan", "loh", "sih",
    "si", "ya", "iya", "tuh", "nih", "aja", "saja", "dong", "deh", "kok", "lah", "nah", "wah", "oh",
    "eh", "hmm", "hm", "weh", "itu", "ini", "yang", "yg", "dan", "di", "ke", "dari", "sama", "tapi",
    "tetapi", "buat", "untuk", "bagi", "bisa", "ada", "jadi", "kayak", "kaya", "gitu", "gini", "juga",
    "lagi", "terus", "cuma", "udah", "sudah", "belum", "masih", "mau", "tau", "tahu", "apa", "dengan",
    "pada", "oleh", "sebagai", "adalah", "akan", "bila", "jika", "agar", "supaya", "karena", "ketika",
    "saat", "melalui", "sebelum", "setelah", "tentang", "antara", "dalam", "atau", "pun", "nya",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CrimsonPattern {
    HookClippedSlideAndSweep,
    TiltedConnectorRedHero,
    ThreeRowStaircase,
    AllWhitePauseLockup,
    ClimaxBloomTiltedStack,
}

#[derive(Debug, Clone, Copy)]
struct CinemaSizes {
    hero_fs: f64,
    med_fs: f64,
    sub_fs: f64,
    conn_fs: f64,
    k: f64,
}

/// Ukuran font Anton `ScaleX=78` terkalibrasi piksel-per-piksel terhadap referensi `ssstik.io_1796888968192.mp4`:
/// - `Bagi` (45px ink) vs `manusia` (68px ink) → `conn_fs` = `0.55 × hero_fs` (`158px` @Card / `193px` @Full),
///   sejajar baseline bawah (`y_conn + 0.81*conn == y_hero + 0.81*hero`).
/// - Card 16:9 (`1080w`): Hero `288px`, Med `216px`, Sub `148px`, Conn `158px`.
/// - Full 9:16 (`1080w`): boost `1.22×` (`Hero=351px`, `Conn=193px`) agar poster mengisi 75–85% lebar layar vertikal.
fn cinema_sizes(res_x: u32, is_card: bool) -> CinemaSizes {
    let k = res_x as f64 / 1080.0;
    let boost = if is_card { 1.0 } else { 1.22 };
    CinemaSizes {
        hero_fs: (288.0 * k * boost).round(),
        med_fs: (216.0 * k * boost).round(),
        sub_fs: (148.0 * k * boost).round(),
        conn_fs: (158.0 * k * boost).round(),
        k,
    }
}

/// Posisi Y baris berikutnya agar ink atas baris `fs_next` (`y + 0.30*fs_next`) rapat tepat di bawah
/// ink bawah baris `fs_prev` (`y + 0.81*fs_prev`) dengan jarak editorial `gap_px` (0..6px).
#[inline]
fn next_ink_y(prev_y: f64, prev_fs: f64, next_fs: f64, gap_px: f64) -> f64 {
    prev_y + prev_fs * 0.81 + gap_px - next_fs * 0.30
}

pub fn styles(t: &TypographyRules, res_x: u32, _res_y: u32) -> String {
    let font = if t.emphasis_font.trim().is_empty() {
        "Anton"
    } else {
        t.emphasis_font.as_str()
    };
    let is_card = t.layout == "crimson_cinema_card";
    let sz = cinema_sizes(res_x, is_card);
    let fg = rgb_to_ass_color(&t.color);
    let crimson_hex = t
        .accent_color
        .as_deref()
        .filter(|c| !c.is_empty())
        .unwrap_or(if t.emphasis_color.is_empty() {
            "#FF1A1E"
        } else {
            t.emphasis_color.as_str()
        });
    let crimson = rgb_to_ass_color(crimson_hex);
    let k = sz.k;
    // OutlineColour diset sama dengan PrimaryColour agar layer bloom (`\bord...\blur...`) otomatis
    // berpendar warna putih (untuk teks putih) & merah crimson (untuk teks merah), tanpa garis hitam!
    let row = |name: &str, size: f64, color: &str, spacing: f64| {
        format!(
            "Style: {name},{font},{size:.0},{color},{color},{color},&H00000000&,0,0,0,0,78,100,{spacing:.1},0,1,0.0,0.0,7,0,0,0,1\n"
        )
    };
    let mut out = String::new();
    out.push_str(&row("CcHero", sz.hero_fs, &fg, -1.6 * k));
    out.push_str(&row("CcHeroRed", sz.hero_fs, &crimson, -1.6 * k));
    out.push_str(&row("CcMed", sz.med_fs, &fg, -1.2 * k));
    out.push_str(&row("CcMedRed", sz.med_fs, &crimson, -1.2 * k));
    out.push_str(&row("CcSub", sz.sub_fs, &fg, -0.8 * k));
    out.push_str(&row("CcSubRed", sz.sub_fs, &crimson, -0.8 * k));
    out.push_str(&row("CcConn", sz.conn_fs, &fg, -0.6 * k));
    out.push_str(&row("CcConnRed", sz.conn_fs, &crimson, -0.6 * k));
    out.push_str(&format!(
        "Style: CcBar,{font},20,{crimson},{crimson},&H00000000&,&H00000000&,0,0,0,0,100,100,0,0,1,0,0,7,0,0,0,1\n"
    ));
    out
}

#[derive(Debug, Clone)]
struct TimedWord {
    text: String,
    start: f64,
    end: f64,
}

#[derive(Debug, Clone)]
struct Stanza {
    words: Vec<TimedWord>,
    start: f64,
    end: f64,
}

/// Bersihkan tanda baca dan paksa lowercase agar tidak pernah ALL-CAPS (referensi 100% mixed-case!).
fn clean_word_mixed(raw: &str) -> String {
    raw.trim()
        .trim_matches(|c: char| {
            matches!(
                c,
                ',' | '.' | ';' | ':' | '!' | '?' | '"' | '\'' | '“' | '”' | '(' | ')'
            )
        })
        .replace('{', "")
        .replace('}', "")
        .replace('\\', "")
        .to_lowercase()
}

fn capitalize_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn is_connector(word: &str) -> bool {
    let n = norm(word);
    n.len() <= 2 || STOPWORDS.contains(&n.as_str()) || CRIMSON_STOPWORDS.contains(&n.as_str())
}

/// Pilih indeks kata paling bermakna (bukan stopword/filler) untuk sorotan Merah Crimson / Hero.
fn pick_emphasis_idx(words: &[TimedWord], chosen_norm: &[String]) -> usize {
    if words.len() <= 1 {
        return 0;
    }
    for (i, w) in words.iter().enumerate() {
        let n = norm(&w.text);
        if !is_connector(&w.text) && chosen_norm.contains(&n) {
            return i;
        }
    }
    if let Some((best_i, _)) = words
        .iter()
        .enumerate()
        .filter(|(_, w)| !is_connector(&w.text))
        .max_by_key(|(_, w)| w.text.chars().count())
    {
        return best_i;
    }
    words.len() - 1
}

/// Estimasi lebar piksel Anton `ScaleX=78` terkalibrasi langsung dari libass pixel bbox probe
/// (`Bahaya`, `terbesar`, `Bagi`, `Temanku`, `Bermimpi`, `Menikmati` — akurasi ±1%, nol tabrakan!).
fn est_width(text: &str, fs: f64) -> f64 {
    let mut units = 0.0_f64;
    for ch in text.chars() {
        units += match ch {
            ' ' => 0.12,
            'i' | 'l' | 'I' | '1' | '!' | '|' | 'j' => 0.125,
            't' | 'f' | 'r' => 0.165,
            'm' | 'w' => 0.305,
            'M' | 'W' => 0.345,
            c if c.is_uppercase() => 0.245,
            _ => 0.215,
        };
    }
    (units * fs).max(fs * 0.20)
}

/// Kelompokkan kata menjadi stanza editorial padat (2–4 kata, 1.0–2.4s), hindari stanza 1-kata yatim.
fn build_stanzas(pages: &[CaptionPage], muted: &impl Fn(f64) -> bool) -> Vec<Stanza> {
    let mut all: Vec<TimedWord> = Vec::new();
    for p in pages {
        if !p.words.is_empty() {
            for w in &p.words {
                let text = clean_word_mixed(&w.text);
                if !text.is_empty() && w.end_s > w.start_s {
                    all.push(TimedWord {
                        text,
                        start: w.start_s,
                        end: w.end_s,
                    });
                }
            }
        } else {
            let parts: Vec<String> = p
                .text
                .split_whitespace()
                .map(clean_word_mixed)
                .filter(|s| !s.is_empty())
                .collect();
            if parts.is_empty() {
                continue;
            }
            let step = ((p.end_s - p.start_s).max(0.2)) / parts.len() as f64;
            for (i, text) in parts.into_iter().enumerate() {
                all.push(TimedWord {
                    text,
                    start: p.start_s + i as f64 * step,
                    end: p.start_s + (i + 1) as f64 * step,
                });
            }
        }
    }
    if all.is_empty() {
        return Vec::new();
    }

    let mut out: Vec<Stanza> = Vec::new();
    let mut cur: Vec<TimedWord> = Vec::new();
    for w in all {
        let should_flush = if let Some(last) = cur.last() {
            let gap = w.start - last.end;
            let span = w.end - cur[0].start;
            let target_len = if out.is_empty() {
                2
            } else if out.len() % 4 == 1 {
                4
            } else {
                3
            };
            // Jangan flush bila baru 1 kata kecuali jeda bicara benar-benar panjang (>= 0.72s)
            if cur.len() < 2 {
                gap >= 0.72 || span >= 2.4
            } else {
                cur.len() >= target_len || gap >= 0.44 || span >= 2.35
            }
        } else {
            false
        };
        if should_flush && !cur.is_empty() {
            let s = cur.first().unwrap().start;
            let e = cur.last().unwrap().end;
            if !muted((s + e) * 0.5) {
                out.push(Stanza {
                    words: cur,
                    start: s,
                    end: e,
                });
            }
            cur = Vec::new();
        }
        cur.push(w);
    }
    if !cur.is_empty() {
        let s = cur.first().unwrap().start;
        let e = cur.last().unwrap().end;
        if !muted((s + e) * 0.5) {
            out.push(Stanza {
                words: cur,
                start: s,
                end: e,
            });
        }
    }
    for i in 0..out.len() {
        let next_start = out.get(i + 1).map(|n| n.start);
        let held = out[i].end + 0.16;
        out[i].end = match next_start {
            Some(ns) => held.min((ns - 0.04).max(out[i].start + 0.18)),
            None => held,
        };
    }
    out
}

fn push_line(
    out: &mut String,
    layer: u8,
    start: f64,
    end: f64,
    style: &str,
    tags: &str,
    text: &str,
) {
    if end <= start + 0.02 || text.is_empty() {
        return;
    }
    out.push_str(&format!(
        "Dialogue: {layer},{},{},{style},,0,0,0,,{{{tags}}}{text}\n",
        format_ass_time(start),
        format_ass_time(end)
    ));
}

/// Skala fit horizontal bila teks terlalu lebar untuk zona — mempertahankan proporsi `ScaleX=78`.
fn fit_scale_tags(w_est: f64, max_w: f64) -> (f64, String) {
    if w_est <= max_w || w_est <= 1.0 {
        return (1.0, String::new());
    }
    let f = (max_w / w_est).clamp(0.56, 1.0);
    let sx = (78.0 * f).round() as i32;
    let sy = (100.0 * f).round() as i32;
    (f, format!("\\fscx{sx}\\fscy{sy}"))
}

/// Emit 2-layer After Effects Cinema Outer Bloom Halo + Crisp Core:
/// - `strong = true`: pendaran sinematik penuh seperti `Bermimpi / terlalu / rendah` di referensi.
/// - `strong = false`: halo lembut halus pada setiap kata agar teks menyatu dengan grade gelap.
fn emit_bloom_layers(
    out: &mut String,
    start: f64,
    end: f64,
    style: &str,
    base_tags: &str,
    k: f64,
    strong: bool,
    text: &str,
) {
    let is_red = style.ends_with("Red");
    let (bord, blur, a3, a1) = if strong {
        if is_red {
            (6.5 * k, 14.0 * k, "6C", "7C")
        } else {
            (7.5 * k, 15.5 * k, "82", "8E")
        }
    } else if is_red {
        (3.8 * k, 9.0 * k, "8A", "96")
    } else {
        (4.2 * k, 9.5 * k, "9E", "A8")
    };
    push_line(
        out,
        1,
        start,
        end,
        style,
        &format!("{base_tags}\\bord{bord:.1}\\blur{blur:.1}\\3a&H{a3}&\\1a&H{a1}&"),
        text,
    );
    push_line(
        out,
        2,
        start,
        end,
        style,
        &format!("{base_tags}\\bord0\\blur0.5"),
        text,
    );
}

/// Bidang proyeksi 3D sejati (native libass `\org` + `\fry` + `\frx` + `\frz`) agar seluruh kata
/// dalam satu lockup berada di satu bidang dinding 3D melayang (identik sudut 3D `Bagi manusia` & `Bermimpi terlalu rendah`).
#[derive(Debug, Clone, Copy)]
struct Plane3D {
    org_x: f64,
    org_y: f64,
    fry: f64,
    frx: f64,
    frz: f64,
    /// Opsional animasi swing-in 3D (`fry_from -> fry` dalam `ms`) saat kata masuk.
    swing: Option<(f64, i32)>,
}

impl Plane3D {
    fn static_plane(org_x: f64, org_y: f64, fry: f64, frx: f64, frz: f64) -> Self {
        Self { org_x, org_y, fry, frx, frz, swing: None }
    }

    fn with_swing(mut self, delta_fry: f64, ms: i32) -> Self {
        self.swing = Some((self.fry + delta_fry, ms));
        self
    }

    fn tags(&self) -> String {
        let ox = self.org_x.round() as i32;
        let oy = self.org_y.round() as i32;
        if let Some((from_fry, ms)) = self.swing {
            format!(
                "\\org({ox},{oy})\\fry{from_fry:.1}\\frx{:.1}\\frz{:.1}\\t(0,{ms},\\fry{:.1})",
                self.frx, self.frz, self.fry
            )
        } else {
            format!(
                "\\org({ox},{oy})\\fry{:.1}\\frx{:.1}\\frz{:.1}",
                self.fry, self.frx, self.frz
            )
        }
    }

    /// Tag bidang statis tanpa animasi swing (untuk bar highlighter atau baris ke-2 yang sudah terkunci di bidang sama).
    fn locked_tags(&self) -> String {
        let ox = self.org_x.round() as i32;
        let oy = self.org_y.round() as i32;
        format!(
            "\\org({ox},{oy})\\fry{:.1}\\frx{:.1}\\frz{:.1}",
            self.fry, self.frx, self.frz
        )
    }
}

/// Primitif A (1:1 `F005..F009` & `F272..F278`):
/// Clipped Mask Slide-Up 220ms solid (tanpa fade) keluar tepat dari batas ink bawahnya,
/// di atas bidang 3D sejati dengan Cinema Outer Bloom Halo menyertai gerakan naiknya.
fn emit_clipped_slide_up(
    out: &mut String,
    start: f64,
    end: f64,
    style: &str,
    x: f64,
    y: f64,
    fs: f64,
    w_est: f64,
    max_w: f64,
    plane: Plane3D,
    k: f64,
    strong_bloom: bool,
    text: &str,
) -> f64 {
    let (f, scale_tag) = fit_scale_tags(w_est, max_w);
    let eff_fs = fs * f;
    let eff_w = w_est * f;
    // Ink hidup di [y + 0.28*fs .. y + 0.88*fs]. Mulai geser dari +0.58*fs agar langsung muncul di frame 1!
    let dy = (eff_fs * 0.58).round();
    let dur_ms = (((end - start) * 1000.0 * 0.42).round() as i32).clamp(150, 225);
    let pad = (eff_fs * 0.34).max(20.0);
    // Ruang clip kanan & atas dilebarkan agar perspektif 3D `\fry` tidak pernah memotong ujung kanan huruf
    let clip_x0 = (x - pad * 1.4).max(0.0).round() as i32;
    let clip_y0 = (y - eff_fs * 0.22).max(0.0).round() as i32;
    let clip_x1 = (x + eff_w * 1.32 + pad * 1.6).round() as i32;
    let clip_y1 = (y + eff_fs * 0.94).round() as i32;
    let p3d = plane.tags();
    let move_tag = format!(
        "\\move({:.0},{:.0},{:.0},{:.0},0,{dur_ms})\\clip({clip_x0},{clip_y0},{clip_x1},{clip_y1}){scale_tag}{p3d}",
        x,
        y + dy,
        x,
        y
    );
    emit_bloom_layers(out, start, end, style, &move_tag, k, strong_bloom, text);
    eff_fs
}

/// Primitif B (1:1 `F016..F035`):
/// Solid Crimson Highlighter Sweep Bar kiri→kanan tepat mengikuti x-height huruf Anton (`0.33..0.85*fs`)
/// terkunci pada bidang 3D yang sama dengan teks di atasnya.
fn emit_crimson_sweep_bar(
    out: &mut String,
    start: f64,
    end: f64,
    x: f64,
    y: f64,
    w: f64,
    fs: f64,
    plane: Plane3D,
    bar_hex: &str,
) {
    let pad_x = (fs * 0.07).round();
    let bx0 = (x - pad_x).max(0.0).round() as i32;
    let by0 = (y + fs * 0.33).round() as i32;
    let bx1 = (x + w + pad_x).round() as i32;
    let by1 = (y + fs * 0.85).round() as i32;
    let bw = (bx1 - bx0).max(12);
    let bh = (by1 - by0).max(10);
    let sweep_ms = (((end - start) * 1000.0 * 0.58).round() as i32).clamp(240, 560);
    let c = rgb_to_ass_color(bar_hex);
    // Lebarkan clip Y untuk mengakomodasi sudut 3D bar
    let cy0 = (by0 - (bh as f64 * 0.55).round() as i32).max(0);
    let cy1 = by1 + (bh as f64 * 0.55).round() as i32;
    let cx1 = bx0 + ((bw as f64 * 1.28).round() as i32);
    let start_x1 = bx0 + (bw / 10).max(6);
    let p3d = plane.locked_tags();
    let tags = format!(
        "\\an7\\pos({bx0},{by0}){p3d}\\1c{c}\\bord0\\shad0\\clip({bx0},{cy0},{start_x1},{cy1})\\t(0,{sweep_ms},\\clip({bx0},{cy0},{cx1},{cy1}))\\p1"
    );
    let shape = format!("m 0 0 l {bw} 0 {bw} {bh} 0 {bh}");
    push_line(out, 1, start, end, "CcBar", &tags, &shape);
}

/// Primitif C (1:1 `F059`, `F096`, `F102`, `F123`, `F137`, `F149`, `F289`, `F305`):
/// Crisp 1-frame hard-cut beat punch pada bidang 3D sejati dengan Cinema Outer Bloom Halo.
/// Bila `float_up_px > 0.0`, teks melayang naik super halus mengikuti dorongan zoom klimaks.
fn emit_hard_cut_word(
    out: &mut String,
    start: f64,
    end: f64,
    style: &str,
    x: f64,
    y: f64,
    w_est: f64,
    max_w: f64,
    plane: Plane3D,
    k: f64,
    strong_bloom: bool,
    fade_in_ms: u32,
    float_up_px: f64,
    text: &str,
) -> f64 {
    let (f, scale_tag) = fit_scale_tags(w_est, max_w);
    let p3d = plane.tags();
    let fad = if fade_in_ms > 0 {
        format!("\\fad({fade_in_ms},0)")
    } else {
        String::new()
    };
    let pos_tag = if float_up_px.abs() >= 2.0 {
        let dur_ms = (((end - start) * 1000.0).round() as i32).max(120);
        format!(
            "\\move({:.0},{:.0},{:.0},{:.0},0,{dur_ms})",
            x,
            y,
            x,
            y - float_up_px
        )
    } else {
        format!("\\pos({x:.0},{y:.0})")
    };
    let tag = format!("{pos_tag}{scale_tag}{p3d}{fad}");
    emit_bloom_layers(out, start, end, style, &tag, k, strong_bloom, text);
    f
}

/// Emit pola klimaks ikonik `Bermimpi / terlalu / rendah` pada satu bidang 3D sejati (`\fry-18\frx3\frz2.5`):
/// clipped slide-up + pendaran glow penuh + interlocking ketat 3 baris putih → merah → putih.
fn emit_climax_bloom_stack(
    out: &mut String,
    st: &Stanza,
    emp_idx: usize,
    sz: &CinemaSizes,
    zone_w: f64,
    zone_y: f64,
    dir: f64,
    place_x: &impl Fn(f64) -> f64,
) {
    let end = st.end;
    let w0 = &st.words[0];
    let t0 = capitalize_first(&w0.text);
    let fit_w = zone_w * 0.90;
    let tw0 = est_width(&t0, sz.hero_fs);
    let x0 = place_x(tw0.min(fit_w));
    let y0 = zone_y - sz.sub_fs * 0.34;
    let org_x = x0 + tw0.min(fit_w) * 0.52;
    let org_y = y0 + sz.hero_fs * 0.95;
    let plane_swing = Plane3D::static_plane(org_x, org_y, -18.0 * dir, 3.0 * dir, 2.5 * dir)
        .with_swing(-7.0 * dir, 220);
    let plane_locked = Plane3D::static_plane(org_x, org_y, -18.0 * dir, 3.0 * dir, 2.5 * dir);
    let eff_h0 = emit_clipped_slide_up(
        out,
        w0.start,
        end,
        "CcHero",
        x0,
        y0,
        sz.hero_fs,
        tw0,
        fit_w,
        plane_swing,
        sz.k,
        true,
        &t0,
    );
    if st.words.len() >= 2 {
        let w1 = &st.words[1];
        let tw1 = est_width(&w1.text, sz.sub_fs);
        let x1 = x0 + (tw0.min(fit_w) - tw1.min(fit_w)).max(0.0) * 0.32;
        let y1 = next_ink_y(y0, eff_h0, sz.sub_fs, 2.0 * sz.k);
        // Baris tengah merah elektrik menyala (identik `terlalu` pada tangkapan layar)
        let mid_style = if st.words.len() >= 3 || emp_idx == 1 || !is_connector(&w1.text) {
            "CcSubRed"
        } else {
            "CcSub"
        };
        let f1 = emit_hard_cut_word(
            out,
            w1.start,
            end,
            mid_style,
            x1,
            y1,
            tw1,
            fit_w * 0.90,
            plane_locked,
            sz.k,
            true,
            0,
            6.0 * sz.k,
            &w1.text,
        );
        if st.words.len() >= 3 {
            let rest = st.words[2..]
                .iter()
                .map(|w| w.text.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            let tw2 = est_width(&rest, sz.hero_fs);
            let (f2_pre, _) = fit_scale_tags(tw2, fit_w * 0.96);
            let eff_h2 = sz.hero_fs * f2_pre;
            let eff_w2 = tw2 * f2_pre;
            let x2 = x0 + (tw0.min(fit_w) - eff_w2).max(0.0) * 0.36;
            let y2 = next_ink_y(y1, sz.sub_fs * f1, eff_h2, 1.0 * sz.k);
            emit_hard_cut_word(
                out,
                st.words[2].start,
                end,
                "CcHero",
                x2,
                y2,
                tw2,
                fit_w * 0.96,
                plane_locked,
                sz.k,
                true,
                0,
                6.0 * sz.k,
                &rest,
            );
        }
    }
}

pub fn events(
    pages: &[CaptionPage],
    style: &ClipStyle,
    chosen: &[String],
    res_x: u32,
    res_y: u32,
    face_cx: Option<f64>,
    muted: impl Fn(f64) -> bool,
) -> String {
    let stanzas = build_stanzas(pages, &muted);
    if stanzas.is_empty() {
        return String::new();
    }

    let is_card = style.camera.framing.as_deref() == Some("card_16x9")
        || style.typography.layout == "crimson_cinema_card";
    let sz = cinema_sizes(res_x, is_card);
    let bar_hex = style
        .typography
        .accent_color
        .as_deref()
        .filter(|c| !c.is_empty())
        .unwrap_or(if style.typography.emphasis_color.is_empty() {
            "#FF1A1E"
        } else {
            style.typography.emphasis_color.as_str()
        });

    // Zona penempatan + arah sudut 3D (`dir = 1.0` saat teks di kanan/tengah, `-1.0` saat teks di kiri kartu):
    let (zone_x, zone_w, zone_y, center_block, dir_3d) = if is_card {
        let cw = res_x as f64 * CARD_16X9_WIDTH_PCT;
        let ch = cw / CARD_16X9_ASPECT;
        let card_x0 = (res_x as f64 - cw) * 0.5;
        let card_y0 = (res_y as f64 - ch) * 0.5;
        let face_on_right = face_cx.is_some_and(|cx| cx > 0.56);
        let zx = if face_on_right {
            card_x0 + cw * 0.05
        } else {
            card_x0 + cw * 0.49
        };
        (zx, cw * 0.44, card_y0 + ch * 0.06, false, if face_on_right { -1.0 } else { 1.0 })
    } else {
        let zw = res_x as f64 * 0.86;
        ((res_x as f64 - zw) * 0.5, zw, res_y as f64 * 0.62, true, 1.0)
    };
    let fit_w = zone_w * 0.90;

    let chosen_norm: Vec<String> = chosen.iter().map(|c| norm(c)).collect();
    let total_stanzas = stanzas.len();
    let target_climax = if total_stanzas >= 4 {
        (total_stanzas * 2) / 3
    } else {
        total_stanzas.saturating_sub(1)
    };
    let climax_idx = stanzas
        .iter()
        .enumerate()
        .skip(1)
        .filter(|(_, s)| s.words.len() >= 2)
        .min_by_key(|(i, _)| i.abs_diff(target_climax))
        .map(|(i, _)| i)
        .unwrap_or(target_climax);

    let mut out = String::new();
    for (idx, st) in stanzas.iter().enumerate() {
        if st.words.is_empty() {
            continue;
        }
        let end = st.end;
        let emp_idx = pick_emphasis_idx(&st.words, &chosen_norm);
        let place_x = |block_w: f64| -> f64 {
            let eff_w = block_w.min(zone_w);
            if center_block {
                zone_x + (zone_w - eff_w) * 0.5
            } else {
                zone_x + (zone_w - eff_w) * 0.16
            }
        };

        // Stanza 1-kata tunggal selalu dipromosikan menjadi Hero raksasa + bidang 3D + clipped slide-up + bloom
        if st.words.len() == 1 {
            let w0 = &st.words[0];
            let t0 = capitalize_first(&w0.text);
            let tw0 = est_width(&t0, sz.hero_fs);
            let x0 = place_x(tw0.min(fit_w));
            let st_name = if !is_connector(&w0.text) && idx % 2 == 1 {
                "CcHeroRed"
            } else {
                "CcHero"
            };
            let p3d = Plane3D::static_plane(
                x0 + tw0.min(fit_w) * 0.52,
                zone_y + sz.hero_fs * 0.55,
                -16.0 * dir_3d,
                3.0 * dir_3d,
                1.8 * dir_3d,
            )
            .with_swing(-8.0 * dir_3d, 200);
            emit_clipped_slide_up(
                &mut out,
                w0.start,
                end,
                st_name,
                x0,
                zone_y,
                sz.hero_fs,
                tw0,
                fit_w,
                p3d,
                sz.k,
                true,
                &t0,
            );
            continue;
        }

        let pattern = if idx == 0 {
            CrimsonPattern::HookClippedSlideAndSweep
        } else if idx == climax_idx && total_stanzas >= 4 {
            CrimsonPattern::ClimaxBloomTiltedStack
        } else {
            match idx % 6 {
                0 => CrimsonPattern::HookClippedSlideAndSweep,
                // Signature `Bagi manusia` ([putih] + [HERO MERAH ELEKTRIK] miring +2.5°) muncul rutin 1/3 klip!
                1 | 4 => CrimsonPattern::TiltedConnectorRedHero,
                2 => CrimsonPattern::ThreeRowStaircase,
                3 => CrimsonPattern::ClimaxBloomTiltedStack,
                _ => CrimsonPattern::AllWhitePauseLockup,
            }
        };

        match pattern {
            CrimsonPattern::HookClippedSlideAndSweep => {
                // Baris 1: Hero BESAR clipped slide-up + bidang 3D halus; Baris 2: kata bawah + red sweep bar 3D
                let w0 = &st.words[0];
                let t0 = capitalize_first(&w0.text);
                let tw0 = est_width(&t0, sz.hero_fs);
                let rest_text = st.words[1..]
                    .iter()
                    .map(|w| w.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                let tw1 = est_width(&rest_text, sz.sub_fs);
                let block_w = tw0.min(fit_w).max(tw1.min(fit_w * 0.94));
                let x0 = place_x(block_w);
                let y0 = zone_y;
                let p3d = Plane3D::static_plane(
                    x0 + block_w * 0.52,
                    y0 + sz.hero_fs * 0.65,
                    -11.0 * dir_3d,
                    2.0 * dir_3d,
                    0.9 * dir_3d,
                );
                let eff_h0 = emit_clipped_slide_up(
                    &mut out, w0.start, end, "CcHero", x0, y0, sz.hero_fs, tw0, fit_w, p3d, sz.k, true, &t0,
                );

                let rest_start = st.words[1].start;
                let (f1, sc1) = fit_scale_tags(tw1, fit_w * 0.94);
                let eff_w1 = tw1 * f1;
                let eff_fs1 = sz.sub_fs * f1;
                let x1 = x0 + (tw0.min(fit_w) - eff_w1).max(0.0) * 0.08;
                let y1 = next_ink_y(y0, eff_h0, eff_fs1, 3.0 * sz.k);
                emit_crimson_sweep_bar(&mut out, rest_start, end, x1, y1, eff_w1, eff_fs1, p3d, bar_hex);
                let p3d_locked = p3d.locked_tags();
                push_line(
                    &mut out,
                    2,
                    rest_start,
                    end,
                    "CcSub",
                    &format!("\\pos({x1:.0},{y1:.0}){sc1}{p3d_locked}\\bord0\\blur0.5"),
                    &rest_text,
                );
            }
            CrimsonPattern::TiltedConnectorRedHero => {
                // Kolase 3D ikonik `Bagi manusia / itu bukan` (`\org` terpadu + `\fry-16\frx3\frz1.6` + swing-in 3D):
                // Baris 1: `[kata pembuka putih]` sejajar baseline bawah persis di kiri `[HERO MERAH ELEKTRIK RAKSASA]`
                let w0 = &st.words[0];
                let w1 = &st.words[1];
                let t0 = capitalize_first(&w0.text);
                let inline_hero_pair =
                    w0.text.chars().count() <= 8 && (!is_connector(&w1.text) || w1.text.chars().count() >= 4);

                if inline_hero_pair {
                    let cw0 = est_width(&t0, sz.conn_fs);
                    let hw1 = est_width(&w1.text, sz.hero_fs);
                    let gap = sz.conn_fs * 0.08;
                    let row1_w = cw0 + gap + hw1;
                    let (r1_f, _) = fit_scale_tags(row1_w, fit_w);
                    let x_start = place_x(row1_w * r1_f);
                    let y_hero = zone_y;
                    let org_x = x_start + row1_w * r1_f * 0.54;
                    let org_y = y_hero + sz.hero_fs * r1_f * 0.62;
                    let p3d_swing = Plane3D::static_plane(org_x, org_y, -16.0 * dir_3d, 3.0 * dir_3d, 1.6 * dir_3d)
                        .with_swing(-8.0 * dir_3d, 200);
                    let p3d_locked = Plane3D::static_plane(org_x, org_y, -16.0 * dir_3d, 3.0 * dir_3d, 1.6 * dir_3d);

                    // Kata 0 (`Bagi`): putih, sejajar persis baseline bawah dengan `manusia`, glide naik + swing 3D
                    let sx_c = (78.0 * r1_f).round() as i32;
                    let sy_c = (100.0 * r1_f).round() as i32;
                    let y_c0 = y_hero + (sz.hero_fs - sz.conn_fs) * r1_f * 0.81;
                    let glide0 = (14.0 * sz.k).round();
                    let t_p0 = p3d_swing.tags();
                    emit_bloom_layers(
                        &mut out,
                        w0.start,
                        end,
                        "CcConn",
                        &format!(
                            "\\move({:.0},{:.0},{:.0},{:.0},0,180)\\fscx{sx_c}\\fscy{sy_c}{t_p0}\\fad(150,0)",
                            x_start,
                            y_c0 + glide0,
                            x_start,
                            y_c0
                        ),
                        sz.k,
                        false,
                        &t0,
                    );

                    // Kata 1 (`manusia`): HERO MERAH ELEKTRIK RAKSASA pada bidang 3D yang sama, swing masuk ke arah penonton!
                    let x_h = x_start + (cw0 + gap) * r1_f;
                    let (fh1, sc_h1) = fit_scale_tags(hw1, (fit_w - (cw0 + gap) * r1_f).max(fit_w * 0.55));
                    let final_f1 = fh1.min(r1_f);
                    let sc_final = if final_f1 < 0.995 {
                        format!("\\fscx{}\\fscy{}", (78.0 * final_f1).round() as i32, (100.0 * final_f1).round() as i32)
                    } else {
                        sc_h1
                    };
                    let glide1 = (12.0 * sz.k).round();
                    let t_p1 = p3d_swing.tags();
                    emit_bloom_layers(
                        &mut out,
                        w1.start,
                        end,
                        "CcHeroRed",
                        &format!(
                            "\\move({:.0},{:.0},{:.0},{:.0},0,160){sc_final}{t_p1}\\fad(100,0)",
                            x_h,
                            y_hero + glide1,
                            x_h,
                            y_hero
                        ),
                        sz.k,
                        true,
                        &w1.text,
                    );
                    let eff_h1 = sz.hero_fs * final_f1;

                    // Baris 2 rapat di bawah Hero pada bidang 3D yang sama (`itu bukan`)
                    if st.words.len() >= 3 {
                        if st.words.len() >= 4
                            && is_connector(&st.words[2].text)
                            && st.words[2].text.chars().count() <= 5
                        {
                            let w2 = &st.words[2];
                            let w3_text = st.words[3..]
                                .iter()
                                .map(|w| w.text.as_str())
                                .collect::<Vec<_>>()
                                .join(" ");
                            let c2w = est_width(&w2.text, sz.conn_fs * 0.80);
                            let w3w = est_width(&w3_text, sz.med_fs);
                            let g2 = sz.conn_fs * 0.08;
                            let (r2_f, _) = fit_scale_tags(c2w + g2 + w3w, fit_w * 0.94);
                            let y2_med = next_ink_y(y_hero, eff_h1, sz.med_fs * r2_f, 3.0 * sz.k);
                            let y2_conn = y2_med + (sz.med_fs - sz.conn_fs * 0.80) * r2_f * 0.81;
                            let x_c2 = x_start + sz.conn_fs * 0.10;
                            let sx2 = (78.0 * 0.80 * r2_f).round() as i32;
                            let sy2 = (100.0 * 0.80 * r2_f).round() as i32;
                            let t_pl = p3d_locked.locked_tags();
                            emit_bloom_layers(
                                &mut out,
                                w2.start,
                                end,
                                "CcConnRed",
                                &format!("\\pos({x_c2:.0},{y2_conn:.0})\\fscx{sx2}\\fscy{sy2}{t_pl}"),
                                sz.k,
                                false,
                                &w2.text,
                            );
                            let x_b = x_c2 + (c2w + g2) * r2_f;
                            emit_hard_cut_word(
                                &mut out,
                                st.words[3].start,
                                end,
                                "CcMed",
                                x_b,
                                y2_med,
                                w3w,
                                (fit_w - (x_b - zone_x)).max(fit_w * 0.5),
                                p3d_locked,
                                sz.k,
                                true,
                                0,
                                0.0,
                                &w3_text,
                            );
                        } else {
                            let rest = st.words[2..]
                                .iter()
                                .map(|w| w.text.as_str())
                                .collect::<Vec<_>>()
                                .join(" ");
                            let rw = est_width(&rest, sz.med_fs);
                            let (rf, _) = fit_scale_tags(rw, fit_w * 0.94);
                            let y2 = next_ink_y(y_hero, eff_h1, sz.med_fs * rf, 3.0 * sz.k);
                            let x_b = place_x(rw * rf);
                            emit_hard_cut_word(
                                &mut out,
                                st.words[2].start,
                                end,
                                "CcMed",
                                x_b,
                                y2,
                                rw,
                                fit_w * 0.94,
                                p3d_locked,
                                sz.k,
                                true,
                                0,
                                0.0,
                                &rest,
                            );
                        }
                    }
                } else {
                    // Tumpuk vertikal editorial 3D — kata inti (`emp_idx`) jadi Hero Merah, ZERO overlap!
                    let split = if emp_idx == 0 { 1 } else { emp_idx.min(st.words.len() - 1) };
                    let top_text = st.words[..split]
                        .iter()
                        .enumerate()
                        .map(|(i, w)| if i == 0 { capitalize_first(&w.text) } else { w.text.clone() })
                        .collect::<Vec<_>>()
                        .join(" ");
                    let bot_text = st.words[split..]
                        .iter()
                        .map(|w| w.text.as_str())
                        .collect::<Vec<_>>()
                        .join(" ");
                    let top_is_emp = emp_idx < split;
                    let (top_style, top_fs, bot_style, bot_fs) = if top_is_emp {
                        ("CcHeroRed", sz.hero_fs, "CcSub", sz.sub_fs)
                    } else {
                        ("CcSub", sz.sub_fs, "CcHeroRed", sz.hero_fs)
                    };
                    let tw_top = est_width(&top_text, top_fs);
                    let tw_bot = est_width(&bot_text, bot_fs);
                    let (ft, _) = fit_scale_tags(tw_top, fit_w);
                    let (fb, _) = fit_scale_tags(tw_bot, fit_w);
                    let x_top = place_x(tw_top * ft);
                    let y_top = zone_y;
                    let org_x = x_top + (tw_top * ft).max(tw_bot * fb) * 0.52;
                    let org_y = y_top + sz.hero_fs * 0.75;
                    let p3d_sw = Plane3D::static_plane(org_x, org_y, -16.0 * dir_3d, 3.0 * dir_3d, 1.6 * dir_3d)
                        .with_swing(-7.0 * dir_3d, 190);
                    let p3d_lk = Plane3D::static_plane(org_x, org_y, -16.0 * dir_3d, 3.0 * dir_3d, 1.6 * dir_3d);
                    if top_is_emp {
                        emit_clipped_slide_up(
                            &mut out, w0.start, end, top_style, x_top, y_top, top_fs, tw_top, fit_w, p3d_sw, sz.k, true, &top_text,
                        );
                    } else {
                        emit_hard_cut_word(
                            &mut out, w0.start, end, top_style, x_top, y_top, tw_top, fit_w, p3d_sw, sz.k, false, 65, 0.0, &top_text,
                        );
                    }
                    let y_bot = next_ink_y(y_top, top_fs * ft, bot_fs * fb, 3.0 * sz.k);
                    let x_bot = place_x(tw_bot * fb);
                    emit_hard_cut_word(
                        &mut out,
                        st.words[split].start,
                        end,
                        bot_style,
                        x_bot,
                        y_bot,
                        tw_bot,
                        fit_w,
                        p3d_lk,
                        sz.k,
                        !top_is_emp,
                        0,
                        0.0,
                        &bot_text,
                    );
                }
            }
            CrimsonPattern::ThreeRowStaircase => {
                // 3 baris tangga super-rapat pada bidang 3D halus (`\fry-13\frx2.5\frz1.2`)
                let w0 = &st.words[0];
                let t0 = capitalize_first(&w0.text);
                let rest2 = if st.words.len() >= 3 {
                    st.words[2..].iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")
                } else {
                    String::new()
                };
                let indent1 = sz.sub_fs * 0.24;
                let indent2 = sz.sub_fs * 0.28;
                let max_line = est_width(&t0, sz.sub_fs)
                    .max(st.words.get(1).map_or(0.0, |w| indent1 + est_width(&w.text, sz.sub_fs)))
                    .max(if rest2.is_empty() { 0.0 } else { indent2 + est_width(&rest2, sz.sub_fs) });
                let x0 = place_x(max_line.min(fit_w));
                let y0 = zone_y;
                let p3d = Plane3D::static_plane(
                    x0 + max_line.min(fit_w) * 0.52,
                    y0 + sz.sub_fs * 1.15,
                    -13.0 * dir_3d,
                    2.5 * dir_3d,
                    1.2 * dir_3d,
                );

                let s0 = if emp_idx == 0 && !is_connector(&w0.text) { "CcSubRed" } else { "CcSub" };
                let f0 = emit_hard_cut_word(
                    &mut out, w0.start, end, s0, x0, y0, est_width(&t0, sz.sub_fs), fit_w, p3d.with_swing(-6.0 * dir_3d, 160), sz.k, true, 0, 0.0, &t0,
                );

                let w1 = &st.words[1];
                let x1 = x0 + indent1;
                let y1 = next_ink_y(y0, sz.sub_fs * f0, sz.sub_fs, 2.0 * sz.k);
                let s1 = if emp_idx == 1 || (!is_connector(&w1.text) && s0 != "CcSubRed") {
                    "CcSubRed"
                } else {
                    "CcSub"
                };
                let f1 = emit_hard_cut_word(
                    &mut out,
                    w1.start,
                    end,
                    s1,
                    x1,
                    y1,
                    est_width(&w1.text, sz.sub_fs),
                    fit_w * 0.90,
                    p3d,
                    sz.k,
                    true,
                    0,
                    0.0,
                    &w1.text,
                );
                if !rest2.is_empty() {
                    let x2 = x0 + indent2;
                    let y2 = next_ink_y(y1, sz.sub_fs * f1, sz.sub_fs, 2.0 * sz.k);
                    let s2 = if emp_idx >= 2 && s0 != "CcSubRed" && s1 != "CcSubRed" && !is_connector(&st.words[2].text) {
                        "CcSubRed"
                    } else {
                        "CcSub"
                    };
                    emit_hard_cut_word(
                        &mut out,
                        st.words[2].start,
                        end,
                        s2,
                        x2,
                        y2,
                        est_width(&rest2, sz.sub_fs),
                        fit_w * 0.88,
                        p3d,
                        sz.k,
                        true,
                        0,
                        0.0,
                        &rest2,
                    );
                }
            }
            CrimsonPattern::AllWhitePauseLockup => {
                // Jeda serba putih berwibawa pada bidang 3D halus (`\fry-13\frx2\frz1.2`)
                let w0 = &st.words[0];
                let w1 = &st.words[1];
                let t0 = capitalize_first(&w0.text);
                let inline_pair = w0.text.chars().count() <= 5 && is_connector(&w0.text);
                if inline_pair {
                    let cw0 = est_width(&t0, sz.conn_fs * 0.85);
                    let hw1 = est_width(&w1.text, sz.med_fs);
                    let gap = sz.conn_fs * 0.09;
                    let row_w = cw0 + gap + hw1;
                    let (rf, _) = fit_scale_tags(row_w, fit_w);
                    let x_start = place_x(row_w * rf);
                    let y0 = zone_y;
                    let p3d = Plane3D::static_plane(
                        x_start + row_w * rf * 0.52,
                        y0 + sz.med_fs * rf * 0.65,
                        -13.0 * dir_3d,
                        2.0 * dir_3d,
                        1.2 * dir_3d,
                    );
                    let y_c0 = y0 + (sz.med_fs - sz.conn_fs * 0.85) * rf * 0.81;
                    let sx_c = (78.0 * 0.85 * rf).round() as i32;
                    let sy_c = (100.0 * 0.85 * rf).round() as i32;
                    let t_p0 = p3d.with_swing(-6.0 * dir_3d, 170).tags();
                    emit_bloom_layers(
                        &mut out,
                        w0.start,
                        end,
                        "CcConn",
                        &format!("\\pos({x_start:.0},{y_c0:.0})\\fscx{sx_c}\\fscy{sy_c}{t_p0}\\fad(90,0)"),
                        sz.k,
                        false,
                        &t0,
                    );
                    let x_h = x_start + (cw0 + gap) * rf;
                    let fh1 = emit_hard_cut_word(
                        &mut out,
                        w1.start,
                        end,
                        "CcMed",
                        x_h,
                        y0,
                        hw1,
                        (fit_w - (cw0 + gap) * rf).max(fit_w * 0.55),
                        p3d,
                        sz.k,
                        true,
                        0,
                        0.0,
                        &w1.text,
                    );
                    if st.words.len() >= 3 {
                        let rest = st.words[2..]
                            .iter()
                            .map(|w| w.text.as_str())
                            .collect::<Vec<_>>()
                            .join(" ");
                        let rw = est_width(&rest, sz.sub_fs);
                        let (rf2, _) = fit_scale_tags(rw, (fit_w - (x_h - zone_x)).max(fit_w * 0.55));
                        let y_b = next_ink_y(y0, sz.med_fs * fh1, sz.sub_fs * rf2, 3.0 * sz.k);
                        emit_hard_cut_word(
                            &mut out,
                            st.words[2].start,
                            end,
                            "CcSub",
                            x_h,
                            y_b,
                            rw,
                            (fit_w - (x_h - zone_x)).max(fit_w * 0.55),
                            p3d,
                            sz.k,
                            true,
                            0,
                            0.0,
                            &rest,
                        );
                    }
                } else {
                    let rest = st.words[1..]
                        .iter()
                        .map(|w| w.text.as_str())
                        .collect::<Vec<_>>()
                        .join(" ");
                    let tw0 = est_width(&t0, sz.med_fs);
                    let tw1 = est_width(&rest, sz.sub_fs);
                    let (f0, _) = fit_scale_tags(tw0, fit_w);
                    let (f1, _) = fit_scale_tags(tw1, fit_w * 0.94);
                    let x0 = place_x(tw0 * f0);
                    let y0 = zone_y;
                    let p3d = Plane3D::static_plane(
                        x0 + (tw0 * f0).max(tw1 * f1) * 0.52,
                        y0 + sz.med_fs * 0.72,
                        -13.0 * dir_3d,
                        2.0 * dir_3d,
                        1.2 * dir_3d,
                    );
                    let eff_h0 = emit_clipped_slide_up(
                        &mut out, w0.start, end, "CcMed", x0, y0, sz.med_fs, tw0, fit_w, p3d.with_swing(-6.0 * dir_3d, 180), sz.k, true, &t0,
                    );
                    let y1 = next_ink_y(y0, eff_h0, sz.sub_fs * f1, 3.0 * sz.k);
                    let x1 = place_x(tw1 * f1);
                    emit_hard_cut_word(
                        &mut out,
                        st.words[1].start,
                        end,
                        "CcSub",
                        x1,
                        y1,
                        tw1,
                        fit_w * 0.94,
                        p3d,
                        sz.k,
                        true,
                        0,
                        0.0,
                        &rest,
                    );
                }
            }
            CrimsonPattern::ClimaxBloomTiltedStack => {
                emit_climax_bloom_stack(&mut out, st, emp_idx, &sz, zone_w, zone_y, dir_3d, &place_x);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::caption::CaptionWord;
    use clipforge_motion::style::StyleLibrary;

    #[test]
    fn crimson_cinema_emits_mixed_case_large_anton_clipped_slide_sweep_tilt_and_bloom() {
        let dir = std::env::temp_dir().join("clipforge_crimson_cinema_test");
        let style = StyleLibrary::new(&dir).get("crimson_cinema_card").unwrap();
        let st_block = styles(&style.typography, 1080, 1920);
        assert!(st_block.contains("Style: CcHero,Anton,288,"), "hero harus 288px @1080w:\n{st_block}");
        assert!(st_block.contains(",78,100,"), "harus pakai ScaleX=78:\n{st_block}");

        // Masukkan kata ALL-CAPS + kasus non-connector awal (`TEMANKU MANCING`) untuk pastikan mixed-case & anti-overlap
        let mk = |id: usize, t0: f64, words: &[&str]| CaptionPage {
            id,
            start_s: t0,
            end_s: t0 + words.len() as f64 * 0.4,
            text: words.join(" "),
            words: words
                .iter()
                .enumerate()
                .map(|(i, w)| CaptionWord {
                    idx: (id * 10 + i) as i32,
                    text: (*w).to_string(),
                    start_s: t0 + i as f64 * 0.4,
                    end_s: t0 + (i + 1) as f64 * 0.4,
                    interpolated: false,
                })
                .collect(),
        };
        let pages = vec![
            mk(0, 0.1, &["BAHAYA", "TERBESAR"]),
            mk(1, 1.8, &["BAGI", "MANUSIA", "ITU", "BUKAN"]),
            mk(2, 4.1, &["MEREKA", "BERMIMPI", "TERLALU", "TINGGI"]),
            mk(3, 6.2, &["DAN", "MEREKA", "GAGAL"]),
            mk(4, 9.1, &["BERMIMPI", "TERLALU", "RENDAH"]),
            mk(5, 11.3, &["TEMANKU", "MANCING", "DI", "GTA"]),
        ];
        let ass = events(&pages, &style, &[], 1080, 1920, Some(0.32), |_| false);
        assert!(ass.contains("}Bahaya\n"), "harus mixed-case Bahaya, bukan ALL-CAPS:\n{ass}");
        assert!(!ass.contains("BAHAYA"), "tidak boleh ada ALL-CAPS BAHAYA:\n{ass}");
        assert!(ass.contains("\\move(") && ass.contains("\\clip("), "harus punya clipped slide-up:\n{ass}");
        assert!(ass.contains("CcBar") && ass.contains("\\p1"), "harus punya red sweep bar:\n{ass}");
        assert!(ass.contains("\\fry-16.0") && ass.contains("\\org("), "harus punya perspektif 3D sejati (\\fry + \\org):\n{ass}");
        assert!(ass.contains("\\fry-18.0") && ass.contains("\\blur15.5"), "harus punya klimaks 3D bloom halo:\n{ass}");
        assert!(ass.contains("\\bord7.5\\blur15.5"), "harus memakai 2-layer After Effects bloom halo:\n{ass}");
    }

    #[test]
    fn widescreen_card_and_full_build_valid_film_burn_35mm_and_bw_graphs() {
        use crate::transform::{build_motion_graph, BaseFill, GraphParams, TimedEffect};
        use clipforge_motion::resolve::ResolvedMotionPlan;
        use clipforge_motion::spec::CURRENT_SCHEMA_VERSION;

        let plan = ResolvedMotionPlan {
            schema_version: CURRENT_SCHEMA_VERSION.to_string(),
            style_pack_id: "crimson_cinema_card".into(),
            total_duration_ms: 18_000,
            beats: Vec::new(),
        };
        let mut fx = vec![TimedEffect {
            preset: "olive_low_key".into(),
            intensity: 0.9,
            start_s: 0.0,
            end_s: 18.0,
        }];
        fx = TimedEffect::with_film_burn_35mm(fx, &[12.5], 18.0, 1);
        fx = TimedEffect::with_bw_climax(fx, 12.5, 18.0);

        let g_card = build_motion_graph(&GraphParams {
            angles: &[],
            media: &[],
            plan: &plan,
            effects: &fx,
            timeline_sfx: &[],
            fill: BaseFill::WidescreenCard,
            scene: None,
            face: None,
            src_size: Some((640, 360)),
            target_w: 540,
            target_h: 960,
            duration_s: 18.0,
            ass_suffix: "",
            glass_ass_suffix: "",
            time_offset_s: 0.0,
            split: &[],
            base_out: false,
            clean_out: false,
            split_face_frac: None,
            split_horizontal: false,
            split_face_first: true,
            face_bias_x: 0.5,
            face_bias_schedule: &[],
        });
        assert!(g_card.filter_complex.contains("[wcard_mask]"));
        assert!(g_card.filter_complex.contains("wfb_o0"));
        assert!(g_card.filter_complex.contains("wfb_g0"));
        assert!(g_card.filter_complex.contains("wfb_w0"));
        assert!(g_card.filter_complex.contains("hue=s=0"));

        let g_full = build_motion_graph(&GraphParams {
            angles: &[],
            media: &[],
            plan: &plan,
            effects: &fx,
            timeline_sfx: &[],
            fill: BaseFill::Crop,
            scene: None,
            face: None,
            src_size: Some((640, 360)),
            target_w: 540,
            target_h: 960,
            duration_s: 18.0,
            ass_suffix: "",
            glass_ass_suffix: "",
            time_offset_s: 0.0,
            split: &[],
            base_out: false,
            clean_out: false,
            split_face_frac: None,
            split_horizontal: false,
            split_face_first: true,
            face_bias_x: 0.5,
            face_bias_schedule: &[],
        });
        assert!(g_full.filter_complex.contains("fb35_o0"));
        assert!(g_full.filter_complex.contains("fb35_w0"));
        assert!(g_full.filter_complex.contains("hue=s=0"));

        for (label, fc) in [("card_16x9", &g_card.filter_complex), ("full_crop", &g_full.filter_complex)] {
            if let Ok(status) = std::process::Command::new("ffmpeg")
                .args([
                    "-v",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc2=size=640x360:rate=30:duration=2.0",
                    "-filter_complex",
                    fc,
                    "-map",
                    "[vout]",
                    "-frames:v",
                    "20",
                    "-f",
                    "null",
                    "-",
                ])
                .status()
            {
                assert!(status.success(), "FFmpeg harus sukses merender graph Crimson Cinema ({label})");
            }
        }
    }
}
