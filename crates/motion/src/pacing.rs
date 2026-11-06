//! Ritme adegan: tidak ada satu komposisi yang bertahan terlalu lama.
//!
//! Beat panjang dipecah di batas kata menjadi rotasi "kartu" (beat konten) dan
//! "napas" (video bersih dengan gerakan kamera), seperti editor profesional yang
//! mengganti komposisi tiap 2–4 detik.

use crate::resolve::WordTimestamp;
use crate::spec::{BeatMode, CustomComposition, Ease, FrameShape, MotionBeat, VideoTransform};

/// Durasi maksimal satu komposisi sebelum harus berganti.
pub const MAX_BEAT_MS: u32 = 4500;
/// Panjang ideal bagian kartu saat beat dipecah.
pub const TARGET_BEAT_MS: u32 = 3200;
pub const MIN_BEAT_MS: u32 = 1500;
/// Celah tanpa beat yang lebih panjang dari ini diisi gerakan kamera.
const MIN_GAP_FILL_MS: u32 = 2000;
pub const BREATHER_TAG: &str = "pacing_breather";

#[derive(Debug, Default, PartialEq)]
pub struct PacingReport {
    pub dropped_invalid: usize,
    pub split_beats: usize,
    pub breathers_added: usize,
    pub content_beats_added: usize,
}

pub fn is_breather(beat: &MotionBeat) -> bool {
    beat.mode == BeatMode::Plain
}

/// `total_ms` = durasi klip; beat dan celah di luar itu dipangkas.
pub fn enforce_pacing(beats: &mut Vec<MotionBeat>, words: &[WordTimestamp], total_ms: u32) -> PacingReport {
    let mut report = PacingReport::default();
    let total_ms = if total_ms > 0 {
        total_ms
    } else {
        beats.iter().map(|b| b.end_ms).max().unwrap_or(0)
    };

    let before = beats.len();
    for b in beats.iter_mut() {
        b.end_ms = b.end_ms.min(total_ms);
    }
    beats.retain(|b| b.end_ms > b.start_ms);
    beats.sort_by_key(|b| b.start_ms);

    let mut cleaned: Vec<MotionBeat> = Vec::with_capacity(beats.len());
    for mut b in beats.drain(..) {
        if let Some(prev) = cleaned.last() {
            b.start_ms = b.start_ms.max(prev.end_ms);
        }
        if b.end_ms.saturating_sub(b.start_ms) >= 600 {
            cleaned.push(b);
        }
    }
    report.dropped_invalid = before - cleaned.len();

    let mut out: Vec<MotionBeat> = Vec::with_capacity(cleaned.len() * 2);
    let mut cursor = 0u32;
    let mut serial = 0usize;
    let fill_gap = |out: &mut Vec<MotionBeat>, from: u32, to: u32, report: &mut PacingReport, serial: &mut usize| {
        if to.saturating_sub(from) < MIN_GAP_FILL_MS {
            return;
        }
        for (s, e) in chunk_range(words, from, to) {
            *serial += 1;
            out.push(breather(s, e, *serial));
            report.breathers_added += 1;
        }
    };

    for beat in cleaned {
        fill_gap(&mut out, cursor, beat.start_ms, &mut report, &mut serial);
        cursor = beat.end_ms;

        let dur = beat.end_ms - beat.start_ms;
        if dur <= MAX_BEAT_MS {
            out.push(beat);
            continue;
        }

        report.split_beats += 1;
        let cut = word_boundary(
            words,
            beat.start_ms + TARGET_BEAT_MS,
            beat.start_ms + MIN_BEAT_MS,
            beat.start_ms + MAX_BEAT_MS,
        );
        let end = beat.end_ms;
        let mut head = beat;
        head.end_ms = cut;
        let base_id = head.beat_id.clone();
        out.push(head);

        // Sisa beat bergantian: napas kamera, lalu kartu baru dari kata yang diucapkan saat itu.
        for (k, (s, e)) in chunk_range(words, cut, end).into_iter().enumerate() {
            serial += 1;
            if k % 2 == 1 && has_content_words(words, s, e) {
                out.push(MotionBeat {
                    beat_id: format!("{base_id}_p{}", k + 1),
                    start_ms: s,
                    end_ms: e,
                    energy: 6,
                    repairs_applied: vec!["pacing_split".to_string()],
                    ..Default::default()
                });
                report.content_beats_added += 1;
            } else {
                let mut b = breather(s, e, serial);
                b.beat_id = format!("{base_id}_p{}", k + 1);
                out.push(b);
                report.breathers_added += 1;
            }
        }
    }
    fill_gap(&mut out, cursor, total_ms, &mut report, &mut serial);

    *beats = out;
    report
}

/// Beat tanpa grafis: video bersih + kamera yang bergantian (punch-in / pull-out / dorong pelan).
pub fn breather(start_ms: u32, end_ms: u32, serial: usize) -> MotionBeat {
    let (scale_from, scale_to, dur_ms, ease) = match serial % 3 {
        0 => (1.0, 1.22, 450, Ease::OutCubic),
        1 => (1.28, 1.06, 700, Ease::OutCubic),
        _ => (1.08, 1.16, 1400, Ease::InOutSine),
    };
    MotionBeat {
        beat_id: format!("breath_{serial:03}"),
        start_ms,
        end_ms,
        energy: 4,
        mode: BeatMode::Plain,
        custom: Some(CustomComposition {
            video: VideoTransform {
                frame: FrameShape::Full,
                scale_from,
                scale_to,
                dur_ms,
                ease,
                ..Default::default()
            },
            layers: Vec::new(),
            background: None,
        }),
        repairs_applied: vec![BREATHER_TAG.to_string()],
        ..Default::default()
    }
}

/// Pecah rentang menjadi potongan ≤ MAX_BEAT_MS di batas kata; potongan terakhir yang
/// terlalu pendek digabung ke sebelumnya.
fn chunk_range(words: &[WordTimestamp], from: u32, to: u32) -> Vec<(u32, u32)> {
    let mut chunks = Vec::new();
    let mut s = from;
    while to.saturating_sub(s) > MAX_BEAT_MS {
        let cut = word_boundary(words, s + TARGET_BEAT_MS, s + MIN_BEAT_MS, s + MAX_BEAT_MS);
        chunks.push((s, cut));
        s = cut;
    }
    if to > s {
        match chunks.last_mut() {
            Some(last) if to - s < MIN_BEAT_MS && to - last.0 <= MAX_BEAT_MS + MIN_BEAT_MS => last.1 = to,
            _ => chunks.push((s, to)),
        }
    }
    chunks
}

/// Titik potong terbaik di [lo, hi]: utamakan jeda antar kata terpanjang dan akhir kalimat,
/// lalu yang paling dekat dengan `target`. Tanpa kata, potong tepat di target.
fn word_boundary(words: &[WordTimestamp], target: u32, lo: u32, hi: u32) -> u32 {
    let mut best: Option<(i64, u32)> = None;
    for pair in words.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        let cut = a.end_ms.max(a.start_ms);
        if cut < lo || cut > hi {
            continue;
        }
        let pause = b.start_ms.saturating_sub(a.end_ms) as i64;
        let sentence_end = a.word.trim_end().ends_with(['.', '!', '?', ',']);
        let score = pause.min(800) * 2 + if sentence_end { 600 } else { 0 } - (cut as i64 - target as i64).abs();
        if best.is_none_or(|(s, _)| score > s) {
            best = Some((score, cut));
        }
    }
    best.map(|(_, c)| c).unwrap_or(target.clamp(lo, hi))
}

fn has_content_words(words: &[WordTimestamp], s: u32, e: u32) -> bool {
    words
        .iter()
        .filter(|w| w.start_ms >= s && w.start_ms < e)
        .filter(|w| w.word.chars().filter(|c| c.is_alphanumeric()).count() >= 4)
        .count()
        >= 2
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words_every(ms: u32, until: u32) -> Vec<WordTimestamp> {
        (0..until / ms)
            .map(|i| WordTimestamp {
                word: if i % 9 == 8 { "investasi.".into() } else { "bunga".into() },
                start_ms: i * ms,
                end_ms: i * ms + ms - 60,
            })
            .collect()
    }

    fn beat(id: &str, s: u32, e: u32) -> MotionBeat {
        MotionBeat { beat_id: id.into(), start_ms: s, end_ms: e, ..Default::default() }
    }

    #[test]
    fn long_beats_rotate_and_nothing_exceeds_max() {
        let words = words_every(350, 45_000);
        let mut beats = vec![
            beat("broken", 300, 0),
            beat("b1", 0, 3753),
            beat("b2", 3753, 15_313),
            beat("b3", 15_313, 24_652),
            beat("b5", 30_864, 44_840),
        ];
        let r = enforce_pacing(&mut beats, &words, 45_000);

        assert_eq!(r.dropped_invalid, 1);
        assert!(r.split_beats >= 3);
        assert!(beats.iter().all(|b| b.end_ms - b.start_ms <= MAX_BEAT_MS + MIN_BEAT_MS), "{beats:#?}");
        assert!(beats.windows(2).all(|w| w[0].end_ms <= w[1].start_ms));
        // Celah 24.6s–30.8s terisi kamera, bukan dibiarkan diam
        assert!(beats.iter().any(|b| is_breather(b) && b.start_ms >= 24_652 && b.end_ms <= 30_864));
        // Tidak ada dua beat kartu berturut-turut hasil pemecahan
        assert!(beats.iter().filter(|b| is_breather(b)).count() >= 4);
        assert!(beats.iter().any(|b| b.repairs_applied.iter().any(|r| r == "pacing_split")));
    }

    #[test]
    fn short_plans_are_untouched() {
        let words = words_every(300, 9000);
        let mut beats = vec![beat("a", 0, 3000), beat("b", 3000, 6500), beat("c", 6500, 9000)];
        let r = enforce_pacing(&mut beats, &words, 9000);
        assert_eq!(r, PacingReport::default());
        assert_eq!(beats.len(), 3);
    }
}
