use clipforge_core::{ClipSignals, TranscriptWord};
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct CandidateWindow {
    pub start_s: f64,
    pub end_s: f64,
    pub signals: ClipSignals,
    pub score: f32,
    pub reason: String,
}

/// PRD Bagian 11: Menghitung skor gabungan ternormalisasi
/// score(w) = sum(theta_k * s_k(w))
pub fn compute_composite_score(signals: &ClipSignals, weights: &HashMap<String, f32>) -> f32 {
    let w_audio = weights.get("audio_energy").copied().unwrap_or(0.25);
    let w_motion = weights.get("scene_motion").copied().unwrap_or(0.15);
    let w_event = weights.get("audio_event").copied().unwrap_or(0.15);
    let w_visual = weights.get("visual_epic").copied().unwrap_or(0.20);
    let w_text = weights.get("text_hook").copied().unwrap_or(0.25);

    let s_audio = signals.audio_energy.unwrap_or(0.0);
    let s_motion = signals.scene_motion.unwrap_or(0.0);
    let s_event = signals.audio_event.unwrap_or(0.0);
    let s_visual = signals.visual_epic.unwrap_or(0.0);
    let s_text = signals.text_hook.unwrap_or(0.0);

    let raw = (w_audio * s_audio)
        + (w_motion * s_motion)
        + (w_event * s_event)
        + (w_visual * s_visual)
        + (w_text * s_text);

    let total_weights = w_audio + w_motion + w_event + w_visual + w_text;
    if total_weights > 0.0 {
        raw / total_weights
    } else {
        0.0
    }
}

/// Menghitung persentase overlap (Intersection over Union atau Overlap / Min Duration)
pub fn calculate_overlap(start_a: f64, end_a: f64, start_b: f64, end_b: f64) -> f64 {
    let inter_start = start_a.max(start_b);
    let inter_end = end_a.min(end_b);
    let inter_len = (inter_end - inter_start).max(0.0);

    let dur_a = end_a - start_a;
    let dur_b = end_b - start_b;
    let min_dur = dur_a.min(dur_b);

    if min_dur > 0.0 {
        inter_len / min_dur
    } else {
        0.0
    }
}

/// PRD Bagian 11 (Tahap 1b): Non-maximum suppression dengan tumpang tindih maksimal 50%
pub fn non_maximum_suppression(
    mut candidates: Vec<CandidateWindow>,
    max_overlap: f64,
    top_n: usize,
) -> Vec<CandidateWindow> {
    // Urutkan dari skor tertinggi ke terendah
    candidates.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut selected: Vec<CandidateWindow> = Vec::new();

    for candidate in candidates {
        let has_high_overlap = selected.iter().any(|s| {
            calculate_overlap(s.start_s, s.end_s, candidate.start_s, candidate.end_s) > max_overlap
        });

        if !has_high_overlap {
            selected.push(candidate);
            if selected.len() >= top_n {
                break;
            }
        }
    }

    selected
}

/// PRD Bagian 11 (Tahap 4): Snap batas klip ke akhir kalimat / kata terdekat
pub fn snap_to_sentence_boundaries(
    start_s: f64,
    end_s: f64,
    words: &[TranscriptWord],
    min_duration: f64,
    max_duration: f64,
) -> (f64, f64) {
    if words.is_empty() {
        return (start_s, end_s);
    }

    // Cari kata pembuka terdekat (>= start_s - 1.0)
    let best_start = words
        .iter()
        .filter(|w| (w.start_s - start_s).abs() <= 2.0)
        .min_by(|a, b| {
            let da = (a.start_s - start_s).abs();
            let db = (b.start_s - start_s).abs();
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|w| w.start_s)
        .unwrap_or(start_s);

    // Cari kata penutup yang berakhiran tanda baca (. ! ?) di sekitar end_s
    let punctuation = ['.', '!', '?'];
    let sentence_end = words
        .iter()
        .filter(|w| {
            w.end_s >= best_start + min_duration
                && w.end_s <= best_start + max_duration
                && (w.end_s - end_s).abs() <= 4.0
                && w.word
                    .chars()
                    .last()
                    .map(|c| punctuation.contains(&c))
                    .unwrap_or(false)
        })
        .min_by(|a, b| {
            let da = (a.end_s - end_s).abs();
            let db = (b.end_s - end_s).abs();
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|w| w.end_s);

    let final_end = match sentence_end {
        Some(e) => e,
        None => {
            // Fallback: kata terakhir sebelum batas max_duration
            words
                .iter()
                .filter(|w| {
                    w.end_s >= best_start + min_duration && w.end_s <= best_start + max_duration
                })
                .min_by(|a, b| {
                    let da = (a.end_s - end_s).abs();
                    let db = (b.end_s - end_s).abs();
                    da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
                })
                .map(|w| w.end_s)
                .unwrap_or(end_s)
        }
    };

    (best_start, final_end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compute_composite_score() {
        let signals = ClipSignals {
            audio_energy: Some(0.8),
            scene_motion: Some(0.6),
            audio_event: Some(0.5),
            visual_epic: Some(0.7),
            text_hook: Some(0.9),
        };

        let weights = HashMap::from([
            ("audio_energy".to_string(), 0.25),
            ("scene_motion".to_string(), 0.15),
            ("audio_event".to_string(), 0.15),
            ("visual_epic".to_string(), 0.20),
            ("text_hook".to_string(), 0.25),
        ]);

        let score = compute_composite_score(&signals, &weights);
        // 0.25*0.8 + 0.15*0.6 + 0.15*0.5 + 0.20*0.7 + 0.25*0.9
        // = 0.2 + 0.09 + 0.075 + 0.14 + 0.225 = 0.73
        assert!((score - 0.73).abs() < 1e-4);
    }

    #[test]
    fn test_overlap_and_nms() {
        let w1 = CandidateWindow {
            start_s: 10.0,
            end_s: 40.0,
            signals: ClipSignals::default(),
            score: 0.9,
            reason: "first".into(),
        };
        let w2 = CandidateWindow {
            start_s: 15.0,
            end_s: 42.0, // High overlap with w1
            signals: ClipSignals::default(),
            score: 0.8,
            reason: "second".into(),
        };
        let w3 = CandidateWindow {
            start_s: 60.0,
            end_s: 90.0, // No overlap with w1
            signals: ClipSignals::default(),
            score: 0.7,
            reason: "third".into(),
        };

        let result = non_maximum_suppression(vec![w1, w2, w3], 0.5, 5);
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].reason, "first");
        assert_eq!(result[1].reason, "third");
    }
}
