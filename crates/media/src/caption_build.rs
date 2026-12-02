//! Tipografi "build" (word-stack sinematik): kata-kata satu kalimat menumpuk baris demi baris.
//! Kata isi tampil besar (sans tebal miring, rapat), kata sambung kecil (serif tegak) terselip di
//! sampingnya, dan satu kata kunci per kalimat diberi warna palet yang bergiliran. Tiap kata muncul
//! (fade) saat diucapkan; susunan blok sudah final sejak awal sehingga tidak bergeser, dan blok
//! bertahan sampai kalimat berikutnya. Di kartu hitam blok di tengah, di B-roll rata kiri, selain
//! itu rata kanan di atas pembicara.

use clipforge_motion::style::{ClipStyle, TypographyRules};

use crate::caption::{format_ass_time, rgb_to_ass_color, CaptionPage, CaptionWord};
use crate::caption_lockup::{norm, pick_emphasis, text_width, Placement, STOPWORDS};
use crate::motion_scene::{baseline_and_cap, font_scale};
use crate::transform::FRAME34_ASPECT;

/// Kata sambung yang selalu kecil (selain `STOPWORDS`).
const SMALL_WORDS: &[&str] = &[
    "a", "an", "the", "to", "of", "in", "on", "at", "for", "is", "are", "was", "were", "be", "been", "am", "it", "its",
    "you", "your", "i", "we", "he", "she", "they", "them", "their", "my", "me", "us", "our", "what", "that", "this",
    "will", "would", "can", "could", "should", "or", "but", "so", "if", "as", "by", "from", "with", "not", "just",
    "than", "then", "there", "when", "who", "how", "all", "into", "about", "very", "really", "every", "some", "any",
    "has", "have", "had", "may", "might", "must", "own", "also", "too", "yg", "dgn", "utk", "dalam", "oleh", "para",
    "si", "sang", "agar", "supaya", "namun", "walau", "meski", "pernah", "sedang", "masih", "belum", "tidak", "nggak",
    "gak", "ga", "enggak", "bukan", "jangan", "kami", "anda", "kalian", "ia", "beliau", "lebih", "paling", "sangat",
];

const MAX_BIG_ROWS: usize = 4;
const MAX_WORDS: usize = 10;
const CARD_MAX_WORDS: usize = 14;
const MAX_STANZA_S: f64 = 4.5;
const PAUSE_S: f64 = 0.6;
const HOLD_S: f64 = 1.2;
const FADE_MS: u32 = 260;
/// Durasi pop-in skala kata besar (judul "JAGO NGECLIP" ≈ 0.4 s).
const POP_MS: u32 = 400;
/// Naik posisi (dy) — terpisah dari blur/fade.
const RISE_MS: u32 = 500;
/// Blur → tajam (ukur ssstik ≈ 0,33–0,40 s, mulus tanpa snap di ujung).
const BLUR_MS: u32 = 380;
/// Opacity 0 → 1: selesai bersamaan dengan blur (ukur ssstik tajam+opaque di frame sama).
const FADE_IN_MS: u32 = 380;
/// Jendela enter total = max(rise, blur, fade).
const ENTER_MS: u32 = 500;
/// Lead sebelum waktu ucap — blur-in mulai lebih awal, tajam mendekati saat kata diucapkan.
const BIG_LEAD_S: f64 = 0.25;
/// Skala terhadap tinggi baris kata kunci (9:16).
const RISE_LINES: f64 = 1.6;
/// Blur awal cukup kuat agar terasa (0.11 terlalu tipis → blur “hilang” di mata).
const BLUR_LINES: f64 = 0.16;
const DX_RATIO: f64 = 9.0 / 74.0;
/// Keluar calm: blur naik → geser (ukur ssstik ≈ 1,1–1,3 s).
const EXIT_BLUR_MS: u32 = 733;
/// Durasi jendela geser setelah blur (ukur ssstik ≈ 540 ms).
const EXIT_SLIDE_MS: u32 = 540;
const EXIT_FADE_MS: u32 = 130;
/// Durasi exit minimum — jangan kompres blur/slide pada stanza pendek.
const EXIT_MIN_MS: u32 = 1300;
/// Mulai exit sebelum teks baru agar push sudah jalan saat teks baru terbaca.
const EXIT_LEAD_S: f64 = 1.0;
/// Overlap setelah teks baru masuk — cukup agar exit lama ≥50% jalan sebelum teks baru tajam.
pub const CALM_CROSSFADE_S: f64 = 0.90;
/// Lebar huruf kata besar (persen `fscx`): grotesk tebal tampil rapat seperti Helvetica Heavy.
const BIG_SCALE_X: f64 = 0.86;
/// Lebar target satu baris terhadap lebar kanvas (ukur ssstik ≈ 25% lebar / baris lebih sempit).
const ROW_W: f64 = 0.42;
const CARD_ROW_W: f64 = 0.50;

/// Satu kalimat/frasa yang disusun sebagai satu blok.
#[derive(Debug)]
pub struct Stanza<'a> {
    pub start_s: f64,
    pub end_s: f64,
    pub words: Vec<&'a CaptionWord>,
    /// Blok berada di kartu hitam.
    pub card: bool,
    /// B-roll sepenuh frame tampil di tengah blok.
    pub broll: bool,
}

fn in_ranges(t: f64, ranges: &[(f64, f64)]) -> Option<usize> {
    ranges.iter().position(|&(a, b)| t >= a && t < b)
}

/// Kelompokkan kata caption menjadi blok: batas kalimat, jeda bicara, pergantian kartu/B-roll,
/// atau blok sudah penuh. Kata di dalam hit frame / rentang yang dibisukan dilewati.
/// `crossfade_s` > 0 → blok lama bertahan overlapping ke blok baru (blur-out + masking di depan).
pub fn plan_stanzas<'a>(
    pages: &'a [CaptionPage],
    hits: &[(f64, f64)],
    cards: &[(f64, f64)],
    broll: &[(f64, f64)],
    muted: impl Fn(f64) -> bool,
    crossfade_s: f64,
) -> Vec<Stanza<'a>> {
    let words: Vec<&CaptionWord> = pages
        .iter()
        .flat_map(|p| p.words.iter())
        .filter(|w| !w.text.trim().is_empty())
        .filter(|w| {
            let mid = (w.start_s + w.end_s) / 2.0;
            in_ranges(mid, hits).is_none() && !muted(mid)
        })
        .collect();
    let mut groups: Vec<Vec<&CaptionWord>> = Vec::new();
    for (i, w) in words.iter().enumerate() {
        let mid = (w.start_s + w.end_s) / 2.0;
        let split = match (i.checked_sub(1).map(|j| words[j]), groups.last()) {
            (Some(prev), Some(g)) => {
                let pmid = (prev.start_s + prev.end_s) / 2.0;
                let card = in_ranges(mid, cards);
                if card != in_ranges(pmid, cards) || in_ranges(mid, broll) != in_ranges(pmid, broll) {
                    true
                } else if card.is_some() {
                    g.len() >= CARD_MAX_WORDS
                } else {
                    let bigs = g.iter().filter(|x| !is_small(&x.text)).count();
                    prev.text.trim_end().ends_with(['.', '?', '!'])
                        || w.start_s - prev.end_s >= PAUSE_S
                        || g.len() >= MAX_WORDS
                        || (bigs >= MAX_BIG_ROWS && !is_small(&w.text))
                        || w.end_s - g[0].start_s > MAX_STANZA_S
                }
            }
            _ => true,
        };
        if split {
            groups.push(Vec::new());
        }
        groups.last_mut().unwrap().push(*w);
    }
    let mut out: Vec<Stanza> = Vec::new();
    for (i, g) in groups.iter().enumerate() {
        let first = g[0];
        let last = g[g.len() - 1];
        let mid = (first.start_s + first.end_s) / 2.0;
        let card = in_ranges(mid, cards);
        let start = match card {
            Some(c) => cards[c].0.max(first.start_s - 0.3),
            None => (first.start_s - 0.05).max(0.0),
        };
        let mut end = last.end_s + HOLD_S;
        if let Some(c) = card {
            end = cards[c].1;
        }
        if let Some(next) = groups.get(i + 1) {
            // Tanpa crossfade: potong sebelum kata berikutnya.
            // Dengan crossfade: paksa overlap melewati awal blok baru (blur-out + masking).
            if crossfade_s > 0.05 {
                end = (next[0].start_s + crossfade_s).max(last.end_s + 0.2);
            } else {
                end = end.min(next[0].start_s - 0.05);
            }
        }
        for &(a, _) in hits.iter().chain(cards).chain(broll) {
            if a > last.start_s && a < end {
                end = a;
            }
        }
        if end - start > 0.2 {
            out.push(Stanza { start_s: start, end_s: end, words: g.clone(), card: card.is_some(), broll: in_ranges(mid, broll).is_some() });
        }
    }
    out
}

fn is_connector(text: &str) -> bool {
    let n = norm(text);
    SMALL_WORDS.contains(&n.as_str()) || STOPWORDS.contains(&n.as_str())
}

fn is_small(text: &str) -> bool {
    norm(text).chars().count() <= 2 || is_connector(text)
}

/// Kata besar per posisi: kata isi (kata pembuka blok boleh pendek, mis. "Do"), kecuali kata isi yang
/// langsung menempel kata besar sebelumnya ("best [advice]", "past [mistakes]") supaya ritme
/// besar-kecil tetap terasa.
fn big_flags(words: &[&CaptionWord]) -> Vec<bool> {
    let mut big: Vec<bool> = Vec::with_capacity(words.len());
    for (i, w) in words.iter().enumerate() {
        let after_big = i > 0 && big[i - 1];
        let content = if i == 0 { !is_connector(&w.text) && !norm(&w.text).is_empty() } else { !is_small(&w.text) };
        big.push(content && !after_big);
    }
    if !big.iter().any(|b| *b)
        && let Some(i) = (0..words.len()).max_by_key(|&i| norm(&words[i].text).chars().count())
    {
        big[i] = true;
    }
    big
}

/// Kata berwarna: kata kunci (pilihan Gemini bila ada, selain itu kata besar terberat); blok
/// dengan 4+ kata besar juga mewarnai kata besar terakhir dengan warna palet berikutnya.
/// Blok dengan satu kata besar saja tetap putih.
fn colored_words(words: &[&CaptionWord], big: &mut [bool], chosen: &[String]) -> Vec<usize> {
    let picked = words.iter().position(|w| {
        let n = norm(&w.text);
        !is_connector(&w.text) && chosen.contains(&n)
    });
    let key = picked.unwrap_or_else(|| {
        let bigs: Vec<CaptionWord> = words.iter().zip(big.iter()).filter(|(_, b)| **b).map(|(w, _)| (*w).clone()).collect();
        let i = pick_emphasis(&bigs, &[]);
        words.iter().position(|w| bigs.get(i).is_some_and(|b| b.idx == w.idx)).unwrap_or(0)
    });
    if !big[key] {
        // Kata kunci yang dinaikkan menjadi besar: kata isi sesudahnya ganti menjadi kecil ("past [mistakes]")
        big[key] = true;
        if let Some(next) = big.get_mut(key + 1) {
            *next = false;
        }
    }
    let n_big = big.iter().filter(|b| **b).count();
    if n_big < 2 {
        return Vec::new();
    }
    let mut out = vec![key];
    if let Some(last) = big.iter().rposition(|b| *b).filter(|&l| l != key && n_big >= 4) {
        out.push(last);
    }
    out
}

/// Teks kata besar: tanda titik/koma penutup dibuang ("come." -> "come"), elipsis & tanda tanya tetap.
fn big_text(t: &TypographyRules, s: &str) -> String {
    let s = if s.ends_with("...") { s } else { s.trim_end_matches(['.', ',']) };
    case(t, s)
}

#[derive(Debug, Default)]
struct Row<'a> {
    left: Vec<&'a CaptionWord>,
    big: Option<&'a CaptionWord>,
    right: Vec<&'a CaptionWord>,
}

/// Susun baris: tiap kata besar satu baris; maks. dua kata kecil sebelum kata besar terselip di
/// kirinya (lebih dari dua: semua kecuali yang terakhir menjadi baris kecil tersendiri), sisa kata
/// kecil di akhir blok di kanan kata besar terakhir.
fn rows<'a>(words: &[&'a CaptionWord], big: &[bool]) -> Vec<Row<'a>> {
    let mut rows: Vec<Row> = Vec::new();
    let mut pending: Vec<&CaptionWord> = Vec::new();
    for (i, w) in words.iter().enumerate() {
        if !big[i] {
            pending.push(*w);
            continue;
        }
        if pending.len() > 2 {
            let tail = pending.split_off(pending.len() - 1);
            rows.push(Row { right: std::mem::replace(&mut pending, tail), ..Default::default() });
        }
        rows.push(Row { left: std::mem::take(&mut pending), big: Some(*w), right: Vec::new() });
    }
    if !pending.is_empty() {
        match rows.last_mut() {
            Some(r) if r.big.is_some() && r.right.is_empty() && pending.len() <= 2 => r.right = pending,
            _ => rows.push(Row { right: pending, ..Default::default() }),
        }
    }
    rows
}

/// Gaya ASS: kata besar (BdB, rapat; miring hanya Archivo ala Word Stack) dan kata kecil (BdS).
/// Bayangan digambar sebagai
/// lapisan terpisah yang di-blur, jadi gaya sendiri tanpa bayangan.
pub fn styles(t: &TypographyRules, res_x: u32, res_y: u32) -> String {
    let k = res_x.min(res_y) as f64 / 1080.0;
    let line = |name: &str, font: &str, size: f64, italic: i8, scale_x: f64, spacing: f64| {
        format!(
            "Style: {name},{font},{:.0},{c},{c},&H00000000&,&H00000000&,0,{italic},0,0,{:.0},100,{spacing:.1},0,1,0,0,5,0,0,0,1\n",
            size * k * font_scale(font),
            scale_x * 100.0,
            c = rgb_to_ass_color(&t.color),
        )
    };
    // Archivo Black di Word Stack memang miring; Poppins/Montserrat (Cut Teks, Poins) tegak.
    let emph_italic = if t.emphasis_font.to_ascii_lowercase().contains("archivo") { -1 } else { 0 };
    line("BdB", &t.emphasis_font, t.emphasis_size as f64, emph_italic, BIG_SCALE_X, -1.5 * k)
        + &line("BdS", &t.support_font, t.support_size as f64, 0, 1.0, 0.0)
}

/// Huruf sesuai gaya. Halaman caption bisa sudah dikapitalkan preset caption editor; tanpa
/// `uppercase` gaya, kata kapital semua dikembalikan ke huruf kecil seperti diucapkan.
fn case(t: &TypographyRules, s: &str) -> String {
    let all_caps = s.chars().filter(|c| c.is_alphabetic()).count() >= 2 && !s.chars().any(|c| c.is_lowercase());
    if t.uppercase {
        s.to_uppercase()
    } else if all_caps {
        s.to_lowercase()
    } else {
        s.to_string()
    }
}

/// Potongan teks blok, koordinat relatif pojok kiri-atas blok (px sebelum diskalakan).
struct Piece {
    style: &'static str,
    /// Tepi kiri teks.
    x: f64,
    /// Garis dasar (baseline).
    baseline: f64,
    size: f64,
    words: Vec<(f64, String)>,
    color: Option<String>,
}

struct Block {
    pieces: Vec<Piece>,
    w: f64,
    h: f64,
    /// Jumlah warna palet yang terpakai.
    colors_used: usize,
}

/// Dua baris seimbang untuk tumpukan kata kecil (satu kata = satu baris).
fn stack_lines<'a>(ws: &[&'a CaptionWord]) -> Vec<Vec<&'a CaptionWord>> {
    match ws.len() {
        0 => Vec::new(),
        1 => vec![ws.to_vec()],
        n => {
            let m = n.div_ceil(2);
            vec![ws[..m].to_vec(), ws[m..].to_vec()]
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn layout(s: &Stanza, t: &TypographyRules, k: f64, res_x: f64, chosen: &[String], colors: &[String], align: &str) -> Block {
    let big_font = t.emphasis_font.as_str();
    let small_font = t.support_font.as_str();
    let es = t.emphasis_size as f64 * k * font_scale(big_font);
    let ss = t.support_size as f64 * k * font_scale(small_font);
    let target = res_x * if s.card { CARD_ROW_W } else { ROW_W };
    let mut flags = big_flags(&s.words);
    let colored: Vec<(i32, String)> = colored_words(&s.words, &mut flags, chosen)
        .into_iter()
        .zip(colors)
        .map(|(i, c)| (s.words[i].idx, c.clone()))
        .collect();
    let key_idx = colored.first().map(|c| c.0);
    let (_, scap) = baseline_and_cap(small_font, ss);
    let gap = 0.18 * ss;
    let line_step = ss * 0.92;
    let row_gap = 0.02 * es;
    let small_w = |ws: &[&CaptionWord]| {
        stack_lines(ws)
            .iter()
            .map(|l| text_width(&case(t, &l.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")), ss, small_font))
            .fold(0.0, f64::max)
    };
    let mut pieces: Vec<Piece> = Vec::new();
    let mut y = 0.0;
    let mut row_spans: Vec<(usize, f64)> = Vec::new();
    let mut block_w: f64 = 0.0;
    let small_piece = |x: f64, baseline: f64, ws: &[&CaptionWord]| Piece {
        style: "BdS",
        x,
        baseline,
        size: ss,
        words: ws.iter().map(|w| (w.start_s, case(t, &w.text))).collect(),
        color: None,
    };
    for row in rows(&s.words, &flags) {
        let first_piece = pieces.len();
        let Some(bw) = row.big else {
            let lines = if row.right.len() > 4 { stack_lines(&row.right) } else { vec![row.right.clone()] };
            let n = lines.len().max(1) as f64;
            let top = y + 0.1 * ss;
            let mut w: f64 = 0.0;
            for (i, l) in lines.iter().enumerate() {
                pieces.push(small_piece(0.0, top + scap + i as f64 * line_step, l));
                w = w.max(text_width(&case(t, &l.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")), ss, small_font));
            }
            y = top + scap + (n - 1.0) * line_step + 0.3 * ss + row_gap;
            block_w = block_w.max(w);
            row_spans.push((first_piece, w));
            continue;
        };
        let is_key = Some(bw.idx) == key_idx;
        let color = colored.iter().find(|(i, _)| *i == bw.idx).map(|(_, c)| c.clone());
        let text = big_text(t, &bw.text);
        let (lw, rw) = (small_w(&row.left), small_w(&row.right));
        let sides = lw + rw + gap * (!row.left.is_empty() as u8 + !row.right.is_empty() as u8) as f64;
        let unit = text_width(&text, 1.0, big_font) * BIG_SCALE_X;
        let (lo, hi) = if is_key { (0.9, 1.6) } else { (0.7, 1.4) };
        let fs = ((target - sides).max(target * 0.3) / unit.max(1e-6)).clamp(es * lo, es * hi);
        let (_, cap) = baseline_and_cap(big_font, fs);
        let big_w = unit * fs + 0.12 * cap;
        let baseline = y + cap;
        let mut x = 0.0;
        if !row.left.is_empty() {
            let lines = stack_lines(&row.left);
            let n = lines.len();
            for (i, l) in lines.iter().enumerate() {
                let lwi = text_width(&case(t, &l.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")), ss, small_font);
                pieces.push(small_piece(x + lw - lwi, baseline - (n - 1 - i) as f64 * line_step, l));
            }
            x += lw + gap;
        }
        pieces.push(Piece {
            style: "BdB",
            x,
            baseline,
            size: fs,
            words: vec![(bw.start_s, text.clone())],
            color,
        });
        x += big_w;
        if !row.right.is_empty() {
            x += gap;
            let lines = stack_lines(&row.right);
            let n = lines.len();
            for (i, l) in lines.iter().enumerate() {
                pieces.push(small_piece(x, baseline - (n - 1 - i) as f64 * line_step, l));
            }
            x += rw;
        }
        let descends = text.chars().any(|c| "gjpqy".contains(c));
        y = baseline + if descends { 0.12 * fs } else { 0.0 } + row_gap;
        block_w = block_w.max(x);
        row_spans.push((first_piece, x));
    }
    // Ratakan tiap baris di dalam blok
    for (i, &(first, w)) in row_spans.iter().enumerate() {
        let end = row_spans.get(i + 1).map_or(pieces.len(), |r| r.0);
        let dx = match align {
            "left" => 0.0,
            "right" => block_w - w,
            _ => (block_w - w) / 2.0,
        };
        for p in &mut pieces[first..end] {
            p.x += dx;
        }
    }
    Block { pieces, w: block_w, h: (y - row_gap).max(1.0), colors_used: colored.len() }
}

/// Teks satu potongan dengan reveal per kata: alfa 0 -> penuh selama `FADE_MS` saat kata diucapkan
/// (teks utama juga blur -> tajam). `pop_fscx` = (awal, akhir) % untuk pop membesar (Poins ≈ 0.35× → fscx penuh).
/// `horiz_blur`: blur + stretch horizontal (Cut Teks) — hanya untuk kata besar, bukan support.
fn reveal(
    words: &[(f64, String)],
    start_s: f64,
    shadow: bool,
    pop_fscx: Option<(u32, u32)>,
    horiz_blur: bool,
) -> String {
    let full = if shadow { "&H70&" } else { "&H00&" };
    words
        .iter()
        .map(|(ws, text)| {
            let dt = ((ws - start_s) * 1000.0).max(0.0).round() as u32;
            if shadow {
                format!("{{\\alpha&HFF&\\t({dt},{},\\alpha{full})}}{text}", dt + FADE_MS)
            } else if let Some((from, to)) = pop_fscx {
                let fy = ((from as f64 / to.max(1) as f64) * 100.0).round().clamp(10.0, 90.0) as u32;
                format!(
                    "{{\\alpha&HFF&\\blur6\\fscx{from}\\fscy{fy}\\t({dt},{},\\alpha{full}\\fscx{to}\\fscy100)\\t({dt},{},\\blur0)}}{text}",
                    dt + POP_MS,
                    dt + POP_MS,
                )
            } else if horiz_blur {
                // Blur + stretch horizontal → tajam (jejak motion blur kanan ala Cut Teks).
                format!(
                    "{{\\alpha&HFF&\\blur8\\fscx128\\t({dt},{},\\alpha{full}\\blur0\\fscx100)}}{text}",
                    dt + FADE_MS
                )
            } else {
                format!(
                    "{{\\alpha&HFF&\\blur4\\t({dt},{},\\alpha{full})\\t({dt},{},\\blur0)}}{text}",
                    dt + FADE_MS,
                    dt + FADE_MS
                )
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Preferensi sisi pertama untuk `align: auto` (lalu selang-seling).
/// Wajah kiri sumber → teks mulai kanan; selain itu mulai kiri.
pub fn auto_start_left(face_cx: Option<f64>) -> bool {
    !matches!(face_cx, Some(cx) if cx <= 0.48)
}

/// Sisi teks vs wajah (tanpa selang-seling). Dipakai align left/right tetap.
pub fn text_side_for_align(align: &str, face_cx: Option<f64>) -> &'static str {
    match align.trim().to_ascii_lowercase().as_str() {
        "left" => "left",
        "right" => "right",
        "auto" => {
            if auto_start_left(face_cx) {
                "left"
            } else {
                "right"
            }
        }
        _ => "center",
    }
}

/// Sisi caption per stanza. `align: auto` → selang-seling L/R (`alt_i` = indeks medium).
pub fn stanza_side(
    s: &Stanza,
    align: &str,
    custom: bool,
    face_cx: Option<f64>,
    alt_i: Option<usize>,
) -> &'static str {
    match (custom, s.card, align) {
        (true, _, _) | (_, true, _) => "center",
        // Opening wide (0–4.5s): teks di ruang negatif atas-tengah (top_shadow), kecuali B-roll.
        (_, _, "left" | "auto") if s.start_s < 4.5 && !s.broll => "center",
        (_, _, "auto") => {
            let start_left = auto_start_left(face_cx);
            let i = alt_i.unwrap_or(0);
            let left = if start_left { i % 2 == 0 } else { i % 2 == 1 };
            if left {
                "left"
            } else {
                "right"
            }
        }
        (_, _, "left") => "left",
        (_, _, "right") => "right",
        _ => "center",
    }
}

/// Sisi tiap stanza (selang-seling untuk `auto`).
pub fn assign_stanza_sides(
    stanzas: &[Stanza],
    align: &str,
    custom: bool,
    face_cx: Option<f64>,
) -> Vec<&'static str> {
    let mut alt = 0usize;
    stanzas
        .iter()
        .map(|s| {
            let side = stanza_side(s, align, custom, face_cx, Some(alt));
            if side == "left" || side == "right" {
                alt += 1;
            }
            side
        })
        .collect()
}

/// Jadwal pan kamera (eased ±4.6%) — lihat `camera_director`.
pub use crate::camera_director::{camera_pan_keyframes, face_bias_schedule};

/// Timing shadow vs teks (ukur ssstik):
/// - **Kiri:** teks dulu, shadow menyusul (~0,4–0,7 s lag), wipe ~1,0 s.
/// - **Kanan:** shadow dulu (~220 ms lead), wipe ~0,95 s.
/// - **Tail:** bertahan setelah stanza; fade-out geq = `SHADOW_FADE_OUT_S`.
pub const SHADOW_LEFT_LAG_S: f64 = 0.22;
pub const SHADOW_RIGHT_LEAD_S: f64 = 0.16;
pub const SHADOW_LEFT_WIPE_S: f64 = 0.34;
pub const SHADOW_RIGHT_WIPE_S: f64 = 0.34;
/// Tahan shadow setelah teks selesai.
pub const SHADOW_TAIL_S: f64 = 0.40;
/// Fade-out panel shadow (harus sinkron dengan shadow overlay/geq di `transform.rs`).
pub const SHADOW_FADE_OUT_S: f64 = 0.30;

/// Jendela shadow per stanza. `(start_s, end_s, is_right)`.
pub fn shadow_windows(stanzas: &[Stanza], align: &str, face_cx: Option<f64>) -> Vec<(f64, f64, bool)> {
    let sides = assign_stanza_sides(stanzas, align, false, face_cx);
    stanzas
        .iter()
        .zip(sides.iter())
        .filter_map(|(s, side)| {
            if *side == "center" {
                return None; // opening pakai top_shadow
            }
            let right = *side == "right";
            let start = if right {
                (s.start_s - SHADOW_RIGHT_LEAD_S).max(0.0)
            } else {
                s.start_s + SHADOW_LEFT_LAG_S
            };
            let wipe = if right {
                SHADOW_RIGHT_WIPE_S
            } else {
                SHADOW_LEFT_WIPE_S
            };
            // Jendela harus memuat wipe penuh + fade-out (jangan di-clamp pendek).
            let end = (s.end_s + SHADOW_TAIL_S)
                .max(start + wipe + SHADOW_FADE_OUT_S);
            Some((start, end, right))
        })
        .collect()
}

/// Teks polos (tanpa per-kata alpha) — opacity/blur diurus tag blok calm.
fn plain_text(words: &[(f64, String)]) -> String {
    words.iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>().join(" ")
}

/// Sample kurva masuk dengan jendela **terpisah** (bukan satu `p` untuk semua):
/// - rise  `RISE_MS`: dy = rise*(1-p)²
/// - fade  `FADE_IN_MS` (= BLUR_MS): opacity linear, selesai bersamaan tajam
/// - blur  `BLUR_MS`: σ = b0·(1−p)^1.3 — turun cepat lalu melandai (ukur ssstik)
fn calm_enter_sample(t_ms: f64, rise_px: f64, blur0: f64) -> (f64, f64, f64, u32) {
    let p_rise = (t_ms / RISE_MS as f64).clamp(0.0, 1.0);
    let p_fade = (t_ms / FADE_IN_MS as f64).clamp(0.0, 1.0);
    let p_blur = (t_ms / BLUR_MS as f64).clamp(0.0, 1.0);
    let q = (1.0 - p_rise) * (1.0 - p_rise);
    let dy = rise_px * q;
    let dx = -dy * DX_RATIO;
    // Fit ketajaman ssstik: blur turun cepat di awal, melandai di akhir (bukan ease-in/snap).
    let blur = blur0 * (1.0 - p_blur).powf(1.3);
    // ASS: &HFF& = transparan. Fade linear → penuh di FADE_IN_MS (= BLUR_MS).
    let alpha = ((1.0 - p_fade) * 255.0).round().clamp(0.0, 255.0) as u32;
    (dx, dy, blur, alpha)
}

/// Keluar: blur keyframe + geser (skala lebar frame / 1024), fade di ujung.
/// `dur_ms` sudah dijamin ≥ `EXIT_MIN_MS` oleh pemanggil — jangan kompres blur/slide.
fn calm_exit_tags(x: f64, y: f64, slide_sign: f64, frame_w: f64, dur_ms: u32) -> String {
    let s = frame_w / 1024.0;
    let dur_ms = dur_ms.max(EXIT_MIN_MS);
    // Blur dulu, lalu jendela geser tetap ≈ EXIT_SLIDE_MS (bukan sisa setelah fade).
    let blur_end = EXIT_BLUR_MS.min(dur_ms.saturating_sub(EXIT_SLIDE_MS));
    let slide_end = (blur_end + EXIT_SLIDE_MS).min(dur_ms.saturating_sub(20));
    let fade_a = dur_ms.saturating_sub(EXIT_FADE_MS);
    // −82 px @1024 → ×sign (kiri bila teks di kanan, dll.)
    let x2 = x + slide_sign * 82.0 * s;
    let blur_peak = (10.0 * s).clamp(4.0, 18.0);
    format!(
        "\\move({x:.0},{y:.0},{x2:.0},{y:.0},{blur_end},{slide_end})\\blur0\\t(0,{blur_end},\\blur{blur_peak:.0})\\t({fade_a},{dur_ms},\\alpha&HFF&)"
    )
}

/// Dialogue ASS semua blok. `custom` = posisi caption yang diatur pengguna (blok rata tengah di titik itu).
/// `face_cx` = median wajah sumber — sisi caption berlawanan muka.
#[allow(clippy::too_many_arguments)]
pub fn events(
    stanzas: &[Stanza],
    style: &ClipStyle,
    chosen: &[String],
    res_x: u32,
    res_y: u32,
    custom: Option<Placement>,
    face_cx: Option<f64>,
) -> String {
    let t = &style.typography;
    let k = res_x.min(res_y) as f64 / 1080.0;
    let (w, h) = (res_x as f64, res_y as f64);
    let framed = style.camera.framing.as_deref() == Some("frame_3x4");
    let frame_h = if framed { (w / FRAME34_ASPECT).min(h) } else { h * 0.8 };
    let frame_top = (h - frame_h) / 2.0;
    let margin = 0.08 * w;
    // Calm Blur-Fade hanya bila style meminta `text_anim=calm_rise` (atau id calm).
    // Kinetik/AE/build lain → reveal per kata (`word_blur`), bukan rise+exit yang sama.
    let calm = style.uses_calm_text_motion();
    let mut out = String::new();
    let mut next_color = 0usize;
    let sides = assign_stanza_sides(stanzas, t.align.as_str(), custom.is_some(), face_cx);
    for (si, s) in stanzas.iter().enumerate() {
        let colors: Vec<String> = if t.palette.is_empty() {
            vec![t.emphasis_color.clone(); 2]
        } else {
            (0..2).map(|j| t.palette[(next_color + j) % t.palette.len()].clone()).collect()
        };
        let side = sides.get(si).copied().unwrap_or("center");
        let b = layout(s, t, k, w, chosen, &colors, side);
        next_color += b.colors_used;
        let max_h = frame_h * 0.78;
        let mut f = custom.map_or(1.0, |c| c.scale);
        f = f.min(max_h / b.h).min((w - 2.0 * margin) / b.w);
        let (bw, bh) = (b.w * f, b.h * f);
        let (x0, y0) = match (custom, side) {
            (Some(c), _) => (c.x - bw / 2.0, c.y - bh / 2.0),
            (None, "left") => (margin, (t.position_y as f64 * h - bh / 2.0).clamp(frame_top + 0.04 * h, frame_top + frame_h - bh - 0.04 * h)),
            // Poins & sejenis: teks di tengah-kanan vertikal mengikuti position_y (bukan menempel atas).
            (None, "right") => (
                w - margin - bw,
                (t.position_y as f64 * h - bh / 2.0)
                    .clamp(frame_top + 0.04 * h, frame_top + frame_h - bh - 0.04 * h),
            ),
            _ => ((w - bw) / 2.0, (h - bh) / 2.0),
        };
        let start = format_ass_time(s.start_s);
        let end = format_ass_time(s.end_s);
        let dur = (s.end_s - s.start_s).max(0.2);
        let sh = (2.0 + 4.0 * t.shadow as f64) * k * f;
        // Layer naik per stanza → teks baru di depan saat overlap singkat.
        let layer_main = 11 + si as u32;
        let layer_sh = 10 + si as u32;
        // Geser keluar menjauhi teks baru (−1 = ke kiri @1024).
        let slide_sign = match side {
            "left" => 1.0,
            _ => -1.0,
        };
        let has_next = stanzas.get(si + 1).is_some();
        // Mulai exit sebelum teks berikutnya; jamin sisa ≥ EXIT_MIN (jangan kompres blur).
        let min_exit_s = EXIT_MIN_MS as f64 / 1000.0;
        let exit_at_s = if calm && has_next {
            let next_rel = stanzas[si + 1].start_s - s.start_s;
            let preferred = next_rel - EXIT_LEAD_S;
            // Jangan mulai exit sebelum enter (lead + ENTER_MS) selesai.
            let earliest = ENTER_MS as f64 / 1000.0 + BIG_LEAD_S + 0.15;
            let latest = (dur - min_exit_s).max(earliest);
            preferred.clamp(earliest, latest)
        } else {
            dur
        };
        let hold_end = format_ass_time(s.start_s + exit_at_s);
        let (exit_dur_ms, exit_end_s) = if calm && has_next && exit_at_s < dur - 0.05 {
            let raw = ((s.end_s - (s.start_s + exit_at_s)) * 1000.0).round() as u32;
            let want = raw.max(EXIT_MIN_MS);
            let end_s = (s.start_s + exit_at_s + want as f64 / 1000.0).max(s.end_s);
            (want, end_s)
        } else {
            (0u32, s.end_s)
        };
        let exit_end = format_ass_time(exit_end_s);
        for p in &b.pieces {
            let big = p.style == "BdB";
            let (font, scale_x) = if big { (t.emphasis_font.as_str(), BIG_SCALE_X) } else { (t.support_font.as_str(), 1.0) };
            let (bl, _) = baseline_and_cap(font, p.size * f);
            let x = x0 + p.x * f;
            let y = y0 + p.baseline * f - bl;
            let fs = p.size * f;
            let fscx = (scale_x * 100.0).round() as u32;
            // Pop-in hanya pada kata besar (BdB); animasi fscx dari reveal_scale×target → target.
            let pop = if big && t.reveal_scale > 0.05 {
                let from = ((fscx as f32) * t.reveal_scale).round().clamp(10.0, (fscx as f32) - 1.0) as u32;
                Some((from, fscx))
            } else {
                None
            };
            let fscx_tag = if pop.is_some() {
                String::new()
            } else {
                format!("\\fscx{fscx}")
            };
            let color = p.color.as_deref().map(|c| format!("\\1c{}", rgb_to_ass_color(c))).unwrap_or_default();
            if calm {
                let rise_px = RISE_LINES * fs;
                let blur0 = BLUR_LINES * fs;
                let plain = plain_text(&p.words);
                let a_end = if has_next && exit_at_s < dur - 0.05 {
                    hold_end.as_str()
                } else {
                    end.as_str()
                };
                if big {
                    // Animasi dari waktu ucap kata (bukan awal stanza) → kata besar muncul bergiliran.
                    let word_t = p.words.first().map(|w| w.0).unwrap_or(s.start_s);
                    let anim_start = (word_t - BIG_LEAD_S).max(s.start_s);
                    // Segmen padat di jendela ENTER_MS penuh — jangan kompres ke exit (itu yang
                    // memotong blur-in jadi ~0,13 s). Exit boleh overlap singkat setelah enter.
                    const STEPS: usize = 8;
                    let enter_end = anim_start + ENTER_MS as f64 / 1000.0;
                    for i in 0..STEPS {
                        let t0_ms = i as f64 / STEPS as f64 * ENTER_MS as f64;
                        let t1_ms = (i + 1) as f64 / STEPS as f64 * ENTER_MS as f64;
                        let (dx0, dy0, b0, a0) = calm_enter_sample(t0_ms, rise_px, blur0);
                        let (dx1, dy1, b1, a1) = calm_enter_sample(t1_ms, rise_px, blur0);
                        let t0 = anim_start + t0_ms / 1000.0;
                        let t1 = anim_start + t1_ms / 1000.0;
                        if t1 <= t0 + 0.01 {
                            continue;
                        }
                        let seg0 = format_ass_time(t0);
                        let seg1 = format_ass_time(t1);
                        let dur_ms = ((t1 - t0) * 1000.0).round().max(40.0) as u32;
                        let tags = format!(
                            "\\move({:.0},{:.0},{:.0},{:.0},0,{dur_ms})\\blur{b0:.1}\\alpha&H{a0:02X}&\\t(0,{dur_ms},\\blur{b1:.1}\\alpha&H{a1:02X}&)",
                            x + dx0,
                            y + dy0,
                            x + dx1,
                            y + dy1,
                        );
                        out.push_str(&format!(
                            "Dialogue: {layer_main},{seg0},{seg1},{},,0,0,0,,{{\\an4\\pos({x:.0},{y:.0})\\fs{fs:.0}{fscx_tag}{color}{tags}}}{plain}\n",
                            p.style
                        ));
                        if t.shadow > 0.0 {
                            let sx = x + sh * 0.6;
                            let sy = y + sh;
                            let tags_sh = format!(
                                "\\move({:.0},{:.0},{:.0},{:.0},0,{dur_ms})\\blur{b0:.1}\\alpha&H{a0:02X}&\\t(0,{dur_ms},\\blur{b1:.1}\\alpha&H{a1:02X}&)",
                                sx + dx0,
                                sy + dy0,
                                sx + dx1,
                                sy + dy1,
                            );
                            out.push_str(&format!(
                                "Dialogue: {layer_sh},{seg0},{seg1},{},,0,0,0,,{{\\an4\\pos({sx:.0},{sy:.0})\\fs{fs:.0}{fscx_tag}\\1c&H000000&\\blur{:.1}{tags_sh}}}{plain}\n",
                                p.style,
                                sh * 1.6
                            ));
                        }
                    }
                    // Tahan tajam sampai exit (tanpa move) — mulai setelah ENTER selesai.
                    if s.start_s + exit_at_s > enter_end + 0.05 {
                        let hold0 = format_ass_time(enter_end);
                        out.push_str(&format!(
                            "Dialogue: {layer_main},{hold0},{a_end},{},,0,0,0,,{{\\an4\\pos({x:.0},{y:.0})\\fs{fs:.0}{fscx_tag}{color}}}{plain}\n",
                            p.style
                        ));
                        if t.shadow > 0.0 {
                            out.push_str(&format!(
                                "Dialogue: {layer_sh},{hold0},{a_end},{},,0,0,0,,{{\\an4\\pos({:.0},{:.0})\\fs{fs:.0}{fscx_tag}\\1c&H000000&\\blur{:.1}}}{plain}\n",
                                p.style,
                                x + sh * 0.6,
                                y + sh,
                                sh * 1.6
                            ));
                        }
                    }
                } else {
                    // Support: blur-fade singkat (~150 ms) + stagger kata sesuai ucapan.
                    let enter = "\\blur3\\alpha&HAA&\\t(0,150,\\blur0\\alpha&H00&)";
                    let body = reveal(&p.words, s.start_s, false, None, false);
                    if t.shadow > 0.0 {
                        out.push_str(&format!(
                            "Dialogue: {layer_sh},{start},{a_end},{},,0,0,0,,{{\\an4\\pos({:.0},{:.0})\\fs{fs:.0}{fscx_tag}\\1c&H000000&\\blur{:.1}{enter}}}{}\n",
                            p.style,
                            x + sh * 0.6,
                            y + sh,
                            sh * 1.6,
                            reveal(&p.words, s.start_s, true, None, false)
                        ));
                    }
                    out.push_str(&format!(
                        "Dialogue: {layer_main},{start},{a_end},{},,0,0,0,,{{\\an4\\pos({x:.0},{y:.0})\\fs{fs:.0}{fscx_tag}{color}{enter}}}{body}\n",
                        p.style
                    ));
                }
                // Event B: blur-push keluar — durasi ≥ EXIT_MIN_MS, boleh melewati end stanza.
                if has_next && exit_at_s < dur - 0.05 && exit_dur_ms >= EXIT_MIN_MS {
                    let exit_start = hold_end.as_str();
                    let exit_tag = calm_exit_tags(x, y, slide_sign, w, exit_dur_ms);
                    if t.shadow > 0.0 {
                        let sx = x + sh * 0.6;
                        let sy = y + sh;
                        out.push_str(&format!(
                            "Dialogue: {layer_sh},{exit_start},{exit_end},{},,0,0,0,,{{\\an4\\pos({sx:.0},{sy:.0})\\fs{fs:.0}{fscx_tag}\\1c&H000000&\\blur{:.1}{}}}{plain}\n",
                            p.style,
                            sh * 1.6,
                            calm_exit_tags(sx, sy, slide_sign, w, exit_dur_ms),
                        ));
                    }
                    out.push_str(&format!(
                        "Dialogue: {layer_main},{exit_start},{exit_end},{},,0,0,0,,{{\\an4\\pos({x:.0},{y:.0})\\fs{fs:.0}{fscx_tag}{color}{exit_tag}}}{plain}\n",
                        p.style
                    ));
                }
            } else {
                let horiz = false;
                let out_tag = String::new();
                if t.shadow > 0.0 {
                    out.push_str(&format!(
                        "Dialogue: {layer_sh},{start},{end},{},,0,0,0,,{{\\an4\\pos({:.0},{:.0})\\fs{fs:.0}{fscx_tag}\\1c&H000000&\\blur{:.1}{out_tag}}}{}\n",
                        p.style,
                        x + sh * 0.6,
                        y + sh,
                        sh * 1.6,
                        reveal(&p.words, s.start_s, true, None, false)
                    ));
                }
                out.push_str(&format!(
                    "Dialogue: {layer_main},{start},{end},{},,0,0,0,,{{\\an4\\pos({x:.0},{y:.0})\\fs{fs:.0}{fscx_tag}{color}{out_tag}}}{}\n",
                    p.style,
                    reveal(&p.words, s.start_s, false, pop, horiz)
                ));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use clipforge_motion::style::StyleLibrary;

    fn page(text: &str, t0: f64) -> CaptionPage {
        let words: Vec<CaptionWord> = text
            .split(' ')
            .enumerate()
            .map(|(j, w)| CaptionWord { idx: j as i32, start_s: t0 + j as f64 * 0.3, end_s: t0 + j as f64 * 0.3 + 0.25, text: w.into(), interpolated: false })
            .collect();
        CaptionPage { id: 0, start_s: t0, end_s: t0 + words.len() as f64 * 0.3, text: text.into(), words }
    }

    fn style() -> ClipStyle {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../seed/styles");
        StyleLibrary::new(dir).get("word_stack_cinematic").unwrap()
    }

    #[test]
    fn content_words_big_connectors_tucked_beside() {
        let p = [page("Do what you love and the rest will come.", 0.0)];
        let st = plan_stanzas(&p, &[], &[], &[], |_| false, 0.0);
        assert_eq!(st.len(), 1);
        let mut flags = big_flags(&st[0].words);
        let big: Vec<&str> = st[0].words.iter().zip(&flags).filter(|(_, b)| **b).map(|(w, _)| w.text.as_str()).collect();
        assert_eq!(big, ["Do", "love", "rest", "come."]);
        let colored = colored_words(&st[0].words, &mut flags, &["love".into()]);
        let texts: Vec<&str> = colored.iter().map(|&i| st[0].words[i].text.as_str()).collect();
        assert_eq!(texts, ["love", "come."], "kata kunci + kata besar terakhir pada blok 4 baris");
        let r = rows(&st[0].words, &flags);
        assert_eq!(r.len(), 4);
        assert_eq!(r[1].left.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(), ["what", "you"]);
        assert_eq!(r[2].left.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(), ["and", "the"]);
        assert_eq!(r[3].left.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(), ["will"]);
        assert_eq!(big_text(&style().typography, "come."), "come");
        assert_eq!(big_text(&style().typography, "is..."), "is...");
    }

    #[test]
    fn content_word_right_after_big_stays_small_and_long_connector_runs_get_own_row() {
        let p = [page("acknowledging past mistakes", 0.0), page("changing from them is really important", 2.0)];
        let st = plan_stanzas(&p, &[], &[], &[], |_| false, 0.0);
        let flags = big_flags(&st[0].words);
        assert_eq!(flags, [true, false, true], "\"past\" menempel kata besar -> kecil, \"mistakes\" besar");
        let mut flags = flags;
        colored_words(&st[0].words, &mut flags, &["past".into()]);
        assert_eq!(flags, [true, true, false], "kata kunci \"past\" besar, \"mistakes\" jadi kecil");
        let last = st.last().unwrap();
        let r = rows(&last.words, &big_flags(&last.words));
        let texts = |ws: &[&CaptionWord]| ws.iter().map(|w| w.text.clone()).collect::<Vec<_>>();
        assert_eq!(texts(&r[1].right), ["from", "them", "is"]);
        assert_eq!(texts(&r[2].left), ["really"]);
    }

    #[test]
    fn stanzas_break_on_sentences_cards_and_broll() {
        let p = [page("Best advice is. always be willing to grow and change", 0.0)];
        let st = plan_stanzas(&p, &[], &[], &[], |_| false, 0.0);
        assert_eq!(st.len(), 2);
        assert!(st[0].end_s <= st[1].start_s);
        let cards = [(1.15, 4.0)];
        let st = plan_stanzas(&p, &[], &cards, &[], |_| false, 0.0);
        assert!(st.iter().any(|s| s.card && s.start_s >= 1.15 && s.end_s <= 4.0));
        let broll = [(1.75, 9.0)];
        let st = plan_stanzas(&p, &[], &[], &broll, |_| false, 0.0);
        assert!(st.iter().any(|s| s.broll) && st.iter().any(|s| !s.broll));
    }

    #[test]
    fn events_fade_words_color_keyword_and_align_by_shot() {
        let s = style();
        assert_eq!(s.typography.layout, "build");
        let css = styles(&s.typography, 1080, 1920);
        assert!(css.contains("Style: BdB,Archivo Black,") && css.contains("Style: BdS,Crimson Text,"));
        let p = [page("Do what you love and the rest will come.", 0.0), page("always be willing to grow", 4.0)];
        let st = plan_stanzas(&p, &[], &[(0.0, 3.5)], &[(3.9, 8.0)], |_| false, 0.0);
        assert_eq!(st.len(), 2);
        let ev = events(&st, &s, &["love".into()], 1080, 1920, None, None);
        assert!(ev.contains("\\t(") && ev.contains("\\alpha&H00&"));
        let first_color = rgb_to_ass_color(&s.typography.palette[0]);
        assert!(ev.lines().any(|l| l.contains(&format!("\\1c{first_color}")) && l.contains("love")));
        let xs = |needle: &str| {
            ev.lines()
                .filter(|l| l.starts_with("Dialogue: 11,") && l.contains(needle))
                .filter_map(|l| l.split("\\pos(").nth(1)?.split(',').next()?.parse::<f64>().ok())
                .next()
                .unwrap()
        };
        assert!(xs("always") < 300.0, "B-roll: rata kiri");
        assert!(xs("}Do") > 200.0 && xs("}Do") < 700.0, "kartu: di tengah");
    }

    #[test]
    fn calm_enter_curves_decouple_blur_fade_rise() {
        let rise = 100.0;
        let blur0 = 20.0;
        // Fade & blur selesai bersamaan.
        assert_eq!(FADE_IN_MS, BLUR_MS);
        let (_, _, b_end, a_fade) = calm_enter_sample(FADE_IN_MS as f64, rise, blur0);
        assert_eq!(a_fade, 0, "fade linear penuh di FADE_IN_MS");
        assert!(b_end < 0.5, "blur habis di BLUR_MS: {b_end}");
        // (1−p)^1.3 di p=0.5 → ≈0.406·blur0 (turun cepat lalu melandai).
        let (_, _, b_mid, _) = calm_enter_sample(BLUR_MS as f64 * 0.5, rise, blur0);
        assert!(
            b_mid > blur0 * 0.35 && b_mid < blur0 * 0.5,
            "setengah jalan blur ≈0.41×: {b_mid}"
        );
        // Rise selesai di RISE_MS.
        let (_, dy0, _, _) = calm_enter_sample(0.0, rise, blur0);
        let (_, dy1, _, _) = calm_enter_sample(RISE_MS as f64, rise, blur0);
        assert!((dy0 - rise).abs() < 0.01);
        assert!(dy1.abs() < 0.01);
        // Segmen terakhir enter (t=ENTER_MS) harus opaque + sharp (tanpa snap ke hold).
        let (_, _, b_hold, a_hold) = calm_enter_sample(ENTER_MS as f64, rise, blur0);
        assert_eq!(a_hold, 0);
        assert!(b_hold < 0.5);
    }

    #[test]
    fn kinetik_word_blur_is_not_calm_rise_ass() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../seed/styles");
        let mut kin = StyleLibrary::new(&dir).get("podcast_kinetik_grid").unwrap();
        kin.sanitize();
        assert!(!kin.uses_calm_text_motion());
        let p = [
            page("karena lu udah pasti rugi", 5.0),
            page("tapi tetap maju terus saja", 8.0),
        ];
        let st = plan_stanzas(&p, &[], &[], &[], |_| false, 0.0);
        let ev = events(&st, &kin, &[], 1080, 1920, None, Some(0.62));
        // Bawaan kinetik: reveal per kata blur→tajam, tanpa segmen rise/move enter calm.
        assert!(ev.contains("\\blur4"), "word blur reveal: {ev}");
        assert!(
            !ev.contains("\\move("),
            "kinetik tidak boleh pakai calm rise/exit move: {ev}"
        );
        let mut calm = StyleLibrary::new(&dir).get("podcast_calm_blurfade").unwrap();
        calm.sanitize();
        let st_c = plan_stanzas(&p, &[], &[], &[], |_| false, CALM_CROSSFADE_S);
        let ev_c = events(&st_c, &calm, &[], 1080, 1920, None, Some(0.62));
        assert!(ev_c.contains("\\move("), "calm tetap rise/exit");
        assert_ne!(ev, ev_c, "ASS kinetik dan calm harus berbeda");
    }

    #[test]
    fn cut_teks_crossfade_blur_out_and_shadow_windows() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../seed/styles");
        let mut s = StyleLibrary::new(dir).get("podcast_calm_blurfade").unwrap();
        s.sanitize();
        assert!(s.uses_calm_text_motion());
        assert_eq!(s.typography.text_anim, "calm_rise");
        let p = [
            page("karena lu udah pasti rugi", 5.0),
            page("tapi tetap maju terus saja", 8.0),
        ];
        let st = plan_stanzas(&p, &[], &[], &[], |_| false, CALM_CROSSFADE_S);
        assert_eq!(st.len(), 2);
        assert!(
            st[0].end_s > st[1].start_s,
            "crossfade: blok lama overlapping blok baru {} vs {}",
            st[0].end_s,
            st[1].start_s
        );
        let ev = events(&st, &s, &[], 1080, 1920, None, Some(0.62));
        assert!(ev.contains("\\move("), "masuk naik / keluar geser: {ev}");
        assert!(ev.contains("\\blur"), "blur enter/exit: {ev}");
        assert!(ev.contains("\\alpha&HFF&") || ev.contains("\\alpha&H"), "alpha enter: {ev}");
        assert!(ev.contains("Dialogue: 12,") || ev.contains("Dialogue: 13,"), "layer stacking: {ev}");
        // Enter kata besar pertama: 8 segmen berurutan = ENTER_MS penuh (bukan terpotong ~0,13 s).
        let parse_ass = |t: &str| -> Option<f64> {
            let mut p = t.split(':');
            let h: f64 = p.next()?.parse().ok()?;
            let m: f64 = p.next()?.parse().ok()?;
            let s: f64 = p.next()?.parse().ok()?;
            Some(h * 3600.0 + m * 60.0 + s)
        };
        let mut segs: Vec<(f64, f64)> = Vec::new();
        for line in ev.lines().filter(|l| {
            l.starts_with("Dialogue: 11,") && l.contains("\\move(") && l.contains("BdB")
        }) {
            let parts: Vec<&str> = line.splitn(4, ',').collect();
            if parts.len() < 3 {
                continue;
            }
            if let (Some(a), Some(b)) = (parse_ass(parts[1]), parse_ass(parts[2])) {
                segs.push((a, b));
            }
        }
        assert!(segs.len() >= 8, "butuh ≥8 segmen enter, dapat {}", segs.len());
        let enter_span = segs[7].1 - segs[0].0;
        assert!(
            (enter_span - ENTER_MS as f64 / 1000.0).abs() < 0.05,
            "enter ASS span {enter_span:.3}s ≠ {}ms",
            ENTER_MS
        );

        // Selang-seling: mulai kiri (wajah kanan), lalu kanan.
        let sides = assign_stanza_sides(&st, "auto", false, Some(0.62));
        assert_eq!(sides, vec!["left", "right"]);
        let win = shadow_windows(&st, "auto", Some(0.62));
        assert_eq!(win.len(), 2);
        assert!(!win[0].2 && win[1].2, "L lalu R");
        assert!(
            (win[0].0 - (st[0].start_s + SHADOW_LEFT_LAG_S)).abs() < 1e-9,
            "left lag {}",
            win[0].0
        );
        assert!(
            (win[1].0 - (st[1].start_s - SHADOW_RIGHT_LEAD_S).max(0.0)).abs() < 1e-9,
            "right lead {}",
            win[1].0
        );
        // Wajah kiri → mulai kanan lalu kiri.
        assert_eq!(
            assign_stanza_sides(&st, "auto", false, Some(0.35)),
            vec!["right", "left"]
        );
        // Pan ±4.6% eased (bukan hard jump 0.32↔0.68).
        let bias = face_bias_schedule(&st, &sides);
        assert!(bias.len() >= 3, "start + pan pairs");
        let peaks: Vec<f64> = bias.iter().map(|(_, b)| *b).collect();
        assert!(peaks.iter().any(|b| (*b - (0.5 + crate::camera_director::PAN_AMP)).abs() < 1e-9));
        assert!(peaks.iter().any(|b| (*b - (0.5 - crate::camera_director::PAN_AMP)).abs() < 1e-9));
    }
}
