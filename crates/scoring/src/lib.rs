use clipforge_core::{ClipSignals, Niche, TranscriptWord};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
pub struct CandidateWindow {
    pub start_s: f64,
    pub end_s: f64,
    pub signals: ClipSignals,
    pub score: f32,
    pub reason: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SignalWeights {
    pub speech_density: f32,
    pub audio_energy: f32,
    pub energy_spike: f32,
    pub audio_event: f32,
    pub scene_motion: f32,
    pub visual_epic: f32,
    pub text_hook: f32,
}

impl Default for SignalWeights {
    fn default() -> Self {
        Self::for_niche(Niche::General)
    }
}

impl SignalWeights {
    /// PRD Bagian 5: Profil bobot awal per niche
    pub fn for_niche(niche: Niche) -> Self {
        match niche {
            Niche::Humor => Self {
                speech_density: 0.10,
                audio_energy: 0.10,
                energy_spike: 0.10,
                audio_event: 0.30,
                scene_motion: 0.00,
                visual_epic: 0.00,
                text_hook: 0.40,
            },
            Niche::EpicClutch => Self {
                speech_density: 0.05,
                audio_energy: 0.20,
                energy_spike: 0.25,
                audio_event: 0.15,
                scene_motion: 0.15,
                visual_epic: 0.15,
                text_hook: 0.05,
            },
            Niche::ActionHighlight => Self {
                speech_density: 0.05,
                audio_energy: 0.15,
                energy_spike: 0.20,
                audio_event: 0.10,
                scene_motion: 0.20,
                visual_epic: 0.20,
                text_hook: 0.10,
            },
            Niche::PodcastTalk => Self {
                speech_density: 0.20,
                audio_energy: 0.05,
                energy_spike: 0.10,
                audio_event: 0.10,
                scene_motion: 0.00,
                visual_epic: 0.00,
                text_hook: 0.55,
            },
            Niche::TutorialTech => Self {
                speech_density: 0.20,
                audio_energy: 0.00,
                energy_spike: 0.00,
                audio_event: 0.00,
                scene_motion: 0.10,
                visual_epic: 0.00,
                text_hook: 0.70,
            },
            Niche::General => Self {
                speech_density: 0.15,
                audio_energy: 0.15,
                energy_spike: 0.15,
                audio_event: 0.10,
                scene_motion: 0.05,
                visual_epic: 0.05,
                text_hook: 0.35,
            },
        }
    }

    /// Bobot untuk penyaringan awal sebelum LLM (sinyal murah saja)
    pub fn pre_llm_weights(&self) -> Self {
        Self {
            speech_density: self.speech_density,
            audio_energy: self.audio_energy,
            energy_spike: self.energy_spike,
            audio_event: self.audio_event,
            scene_motion: self.scene_motion,
            visual_epic: self.visual_epic,
            text_hook: 0.0,
        }
    }
}

/// PRD Bagian 6 & 15.2: Menghitung skor gabungan ternormalisasi
/// S(w) = sum(theta_k * s_k(w)) / sum(theta_k untuk sinyal yang tersedia)
/// Untuk Best Highlights, skor memakai nilai puncak (maksimum sinyal yang tersedia)
pub fn compute_composite_score_with_weights(
    signals: &ClipSignals,
    weights: &SignalWeights,
) -> f32 {
    compute_composite_score_advanced(signals, weights, false)
}

pub fn compute_composite_score_advanced(
    signals: &ClipSignals,
    weights: &SignalWeights,
    is_best_highlights: bool,
) -> f32 {
    let signal_pairs: &[(Option<f32>, f32)] = &[
        (signals.speech_density, weights.speech_density),
        (signals.audio_energy, weights.audio_energy),
        (signals.energy_spike, weights.energy_spike),
        (signals.audio_event, weights.audio_event),
        (signals.scene_motion, weights.scene_motion),
        (signals.visual_epic, weights.visual_epic),
        (signals.text_hook, weights.text_hook),
    ];

    if is_best_highlights {
        let mut max_val = 0.0f32;
        let mut has_any = false;
        for &(sig_opt, weight) in signal_pairs {
            if let Some(val) = sig_opt {
                if val.is_finite() && weight > 0.0 {
                    max_val = max_val.max(val.clamp(0.0, 1.0));
                    has_any = true;
                }
            }
        }
        return if has_any { max_val } else { 0.0 };
    }

    let mut sum_weighted = 0.0f32;
    let mut sum_weights = 0.0f32;

    for &(sig_opt, weight) in signal_pairs {
        if let Some(val) = sig_opt {
            if val.is_finite() && weight > 0.0 {
                sum_weighted += val.clamp(0.0, 1.0) * weight;
                sum_weights += weight;
            }
        }
    }

    if sum_weights > 0.0 {
        (sum_weighted / sum_weights).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Kompatibilitas mundur dengan HashMap
pub fn compute_composite_score(signals: &ClipSignals, weights: &HashMap<String, f32>) -> f32 {
    let mut sum_weighted = 0.0f32;
    let mut sum_weights = 0.0f32;

    let signal_pairs: &[(Option<f32>, &str, f32)] = &[
        (signals.speech_density, "speech_density", 0.15),
        (signals.audio_energy, "audio_energy", 0.25),
        (signals.energy_spike, "energy_spike", 0.15),
        (signals.audio_event, "audio_event", 0.15),
        (signals.scene_motion, "scene_motion", 0.15),
        (signals.visual_epic, "visual_epic", 0.20),
        (signals.text_hook, "text_hook", 0.25),
    ];

    for &(sig_opt, key, default_w) in signal_pairs {
        if let Some(val) = sig_opt {
            let weight = weights.get(key).copied().unwrap_or(default_w);
            if val.is_finite() && weight > 0.0 {
                sum_weighted += val.clamp(0.0, 1.0) * weight;
                sum_weights += weight;
            }
        }
    }

    if sum_weights > 0.0 {
        (sum_weighted / sum_weights).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// PRD Bagian 6 Langkah 3: Mengubah slice nilai mentah menjadi peringkat persentil 0.0 sampai 1.0
pub fn compute_percentile_ranks(values: &[f32]) -> Vec<f32> {
    let n = values.len();
    if n <= 1 {
        return vec![0.5; n];
    }

    let mut indexed: Vec<(usize, f32)> = values.iter().copied().enumerate().collect();
    indexed.sort_by(|a, b| a.1.total_cmp(&b.1));

    let mut ranks = vec![0.0f32; n];
    let mut i = 0;
    while i < n {
        let val = indexed[i].1;
        let mut j = i + 1;
        while j < n && (indexed[j].1 - val).abs() < 1e-6 {
            j += 1;
        }

        // PRD Bagian 6 Langkah 3: Rata-rata peringkat untuk nilai yang sama (ties / fractional ranking)
        let avg_rank = (i + j - 1) as f32 / 2.0;
        let pr = avg_rank / (n - 1) as f32;

        for k in i..j {
            let orig_idx = indexed[k].0;
            ranks[orig_idx] = pr;
        }

        i = j;
    }

    ranks
}

/// Menghitung persentase overlap (Intersection over Min Duration)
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

/// PRD Bagian 6 & 15.2 (Tahap 1b): Non-maximum suppression dengan pengurutan stabil total_cmp
pub fn non_maximum_suppression(
    mut candidates: Vec<CandidateWindow>,
    max_overlap: f64,
    top_n: usize,
) -> Vec<CandidateWindow> {
    candidates.sort_by(|a, b| b.score.total_cmp(&a.score));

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

/// Menghitung kesamaan Jaccard antara dua string kata (PRD FR-30)
pub fn word_jaccard_similarity(text_a: &str, text_b: &str) -> f64 {
    let set_a: HashSet<&str> = text_a.split_whitespace().collect();
    let set_b: HashSet<&str> = text_b.split_whitespace().collect();

    if set_a.is_empty() || set_b.is_empty() {
        return 0.0;
    }

    let intersection = set_a.intersection(&set_b).count();
    let union = set_a.union(&set_b).count();

    if union > 0 {
        intersection as f64 / union as f64
    } else {
        0.0
    }
}

/// PRD Bagian 6 (Langkah 8 & OPT-08): Seleksi klip akhir greedy dengan jarak minimum 60s, ambang skor, & dedup Jaccard
pub fn select_final_clips(
    candidates: Vec<CandidateWindow>,
    target_count: usize,
    min_gap_s: f64,
    score_threshold: f32,
) -> Vec<CandidateWindow> {
    select_final_clips_with_dedup(candidates, target_count, min_gap_s, score_threshold, 0.40)
}

pub fn select_final_clips_with_dedup(
    mut candidates: Vec<CandidateWindow>,
    target_count: usize,
    min_gap_s: f64,
    score_threshold: f32,
    max_jaccard: f64,
) -> Vec<CandidateWindow> {
    candidates.sort_by(|a, b| b.score.total_cmp(&a.score));

    let mut picked: Vec<CandidateWindow> = Vec::new();

    for c in candidates {
        if picked.len() >= target_count || c.score < score_threshold {
            break;
        }

        // Syarat jarak minimum antar klip (PRD Bagian 6 butir 8)
        let is_far_enough = picked.iter().all(|p| {
            c.start_s >= p.end_s + min_gap_s || c.end_s + min_gap_s <= p.start_s
        });

        // Syarat bukan duplikat teks (Jaccard similarity pada kata)
        let is_duplicate = !c.text.is_empty() && picked.iter().any(|p| {
            !p.text.is_empty() && word_jaccard_similarity(&c.text, &p.text) > max_jaccard
        });

        if is_far_enough && !is_duplicate {
            picked.push(c);
        }
    }

    picked.sort_by(|a, b| a.start_s.total_cmp(&b.start_s));
    picked
}

/// PRD Bagian 6 butir 9: Finishing klip (0.3s sebelum kata pertama, 0.4s setelah kata terakhir)
pub fn apply_finishing_margins(start_s: f64, end_s: f64, max_duration_s: f64) -> (f64, f64) {
    let finished_start = (start_s - 0.3).max(0.0);
    let finished_end = (end_s + 0.4).min(max_duration_s);
    (finished_start, finished_end)
}

/// PRD Bagian 11 & 15.2 (Tahap 4): Snap batas klip ke batas kalimat atau jeda pembicaraan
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
            da.total_cmp(&db)
        })
        .map(|w| w.start_s)
        .unwrap_or(start_s);

    // Cari kata penutup yang berakhiran tanda baca (. ! ?) atau jeda di sekitar end_s
    let punctuation = ['.', '!', '?', ';'];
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
            da.total_cmp(&db)
        })
        .map(|w| w.end_s);

    let final_end = match sentence_end {
        Some(e) => e,
        None => {
            words
                .iter()
                .filter(|w| {
                    w.end_s >= best_start + min_duration && w.end_s <= best_start + max_duration
                })
                .min_by(|a, b| {
                    let da = (a.end_s - end_s).abs();
                    let db = (b.end_s - end_s).abs();
                    da.total_cmp(&db)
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
    fn test_compute_composite_score_renormalization() {
        let signals = ClipSignals {
            text_hook: Some(0.9),
            speech_density: Some(0.6),
            audio_energy: None,
            scene_motion: None,
            audio_event: None,
            visual_epic: None,
            energy_spike: None,
        };

        let weights = SignalWeights {
            speech_density: 0.20,
            audio_energy: 0.20,
            energy_spike: 0.10,
            audio_event: 0.10,
            scene_motion: 0.10,
            visual_epic: 0.10,
            text_hook: 0.20,
        };

        let score = compute_composite_score_with_weights(&signals, &weights);
        assert!((score - 0.75).abs() < 1e-4);
    }

    #[test]
    fn test_select_final_clips_min_gap_and_dedup() {
        let w1 = CandidateWindow {
            start_s: 10.0,
            end_s: 40.0,
            signals: ClipSignals::default(),
            score: 0.95,
            reason: "first".into(),
            text: "tips penting cara investasi bitcoin untuk pemula".into(),
        };
        let w2 = CandidateWindow {
            start_s: 45.0,
            end_s: 75.0, // Terlalu dekat (< 60s)
            signals: ClipSignals::default(),
            score: 0.90,
            reason: "too_close".into(),
            text: "strategi manajemen risiko trading harian".into(),
        };
        let w3 = CandidateWindow {
            start_s: 150.0,
            end_s: 180.0, // Duplikat teks dengan w1
            signals: ClipSignals::default(),
            score: 0.88,
            reason: "duplicate_text".into(),
            text: "tips penting cara investasi bitcoin untuk pemula sekarang".into(),
        };
        let w4 = CandidateWindow {
            start_s: 300.0,
            end_s: 330.0, // Jauh dan teks unik
            signals: ClipSignals::default(),
            score: 0.82,
            reason: "unique_and_far".into(),
            text: "kesimpulan akhir penutup diskusi hari ini".into(),
        };

        let selected = select_final_clips(vec![w1, w2, w3, w4], 3, 60.0, 0.50);
        assert_eq!(selected.len(), 2);
        assert_eq!(selected[0].reason, "first");
        assert_eq!(selected[1].reason, "unique_and_far");
    }

    #[test]
    fn test_best_highlights_uses_maximum() {
        let signals = ClipSignals {
            audio_energy: Some(0.95),
            speech_density: Some(0.40),
            energy_spike: Some(0.90),
            scene_motion: None,
            audio_event: None,
            visual_epic: None,
            text_hook: None,
        };
        let weights = SignalWeights::for_niche(Niche::ActionHighlight);

        let max_score = compute_composite_score_advanced(&signals, &weights, true);
        assert_eq!(max_score, 0.95);
    }
}
