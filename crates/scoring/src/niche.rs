//! Plugin niche: cara membentuk jendela kandidat + profil bobot per kategori konten.
//!
//! Podcast/talk → batas kalimat. Olahraga/gaming → puncak peristiwa audio.
//! Kartun/vlog → geser (sliding) dengan bobot gerakan lebih tinggi.

use clipforge_core::{Niche, TranscriptWord};

use crate::{snap_to_sentence_boundaries, CandidateWindow, SignalWeights};

/// Cara membentuk jendela kandidat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowStrategy {
    /// Geser sepanjang video (lalu snap ke kalimat bila ada ucapan).
    Sliding,
    /// Pack kalimat berurutan sampai mendekati durasi target.
    SentenceGroups,
    /// Pusat jendela di puncak energi audio (peristiwa).
    EventPeaks,
}

/// Profil niche: strategi jendela + pre/post-roll + bobot skor.
#[derive(Debug, Clone)]
pub struct NicheProfile {
    pub niche: Niche,
    pub strategy: WindowStrategy,
    /// Detik sebelum puncak (hanya EventPeaks).
    pub pre_roll_s: f64,
    /// Detik setelah puncak (hanya EventPeaks).
    pub post_roll_s: f64,
    pub weights: SignalWeights,
}

impl NicheProfile {
    pub fn for_niche(niche: Niche) -> Self {
        let weights = SignalWeights::for_niche(niche);
        match niche {
            Niche::PodcastTalk
            | Niche::PodcastFinance
            | Niche::TutorialTech
            | Niche::InterviewDebate
            | Niche::Lecture
            | Niche::Humor
            | Niche::StandUp => Self {
                niche,
                strategy: WindowStrategy::SentenceGroups,
                pre_roll_s: 0.0,
                post_roll_s: 0.4,
                weights,
            },
            Niche::Sports => Self {
                niche,
                strategy: WindowStrategy::EventPeaks,
                pre_roll_s: 8.0,
                post_roll_s: 6.0,
                weights,
            },
            Niche::Gaming | Niche::EpicClutch | Niche::ActionHighlight => Self {
                niche,
                strategy: WindowStrategy::EventPeaks,
                pre_roll_s: 5.0,
                post_roll_s: 5.0,
                weights,
            },
            Niche::Concert => Self {
                niche,
                strategy: WindowStrategy::EventPeaks,
                pre_roll_s: 6.0,
                post_roll_s: 10.0,
                weights,
            },
            Niche::Cartoon | Niche::Vlog | Niche::General => Self {
                niche,
                strategy: WindowStrategy::Sliding,
                pre_roll_s: 0.0,
                post_roll_s: 0.0,
                weights,
            },
        }
    }
}

/// Fakta media yang dipakai pembangun jendela (ringan, tanpa OCR/ML berat).
pub struct MediaFacts<'a> {
    pub duration_s: f64,
    pub words: &'a [TranscriptWord],
    /// Profil RMS per detik (atau kosong).
    pub rms_profile: &'a [f32],
    pub min_duration: f64,
    pub max_duration: f64,
    pub audiovisual: bool,
}

/// Bangun jendela kandidat sesuai strategi niche (belum diisi skor LLM).
pub fn build_windows(profile: &NicheProfile, facts: &MediaFacts<'_>) -> Vec<(f64, f64)> {
    let target = ((facts.min_duration + facts.max_duration) / 2.0).clamp(15.0, facts.duration_s);
    match profile.strategy {
        WindowStrategy::SentenceGroups if !facts.words.is_empty() && !facts.audiovisual => {
            build_sentence_group_windows(facts, target)
        }
        WindowStrategy::EventPeaks if !facts.rms_profile.is_empty() => {
            build_event_peak_windows(profile, facts, target)
        }
        _ => build_sliding_windows(facts, target, profile.niche.is_speech_centric() && !facts.audiovisual),
    }
}

fn build_sliding_windows(facts: &MediaFacts<'_>, target: f64, snap: bool) -> Vec<(f64, f64)> {
    let stride = (target * 0.40).clamp(5.0, 30.0);
    let mut out = Vec::new();
    let mut t = 0.0;
    while t + facts.min_duration <= facts.duration_s {
        let mut start = t;
        let mut end = (t + target).min(facts.duration_s);
        if snap {
            let (s, e) = snap_to_sentence_boundaries(
                start,
                end,
                facts.words,
                facts.min_duration,
                facts.max_duration,
            );
            start = s;
            end = e;
        }
        if end - start >= facts.min_duration {
            out.push((start, end));
        }
        t += stride;
    }
    out
}

/// Akhiri kalimat di tanda baca atau jeda > 0,45 detik.
fn sentence_ends(words: &[TranscriptWord]) -> Vec<usize> {
    let punct = ['.', '!', '?', ';'];
    let mut ends = Vec::new();
    for (i, w) in words.iter().enumerate() {
        let punct_end = w.word.chars().last().is_some_and(|c| punct.contains(&c));
        let gap = words
            .get(i + 1)
            .map(|n| n.start_s - w.end_s)
            .unwrap_or(1.0);
        if punct_end || gap > 0.45 {
            ends.push(i);
        }
    }
    if ends.last().copied() != Some(words.len().saturating_sub(1)) && !words.is_empty() {
        ends.push(words.len() - 1);
    }
    ends
}

fn build_sentence_group_windows(facts: &MediaFacts<'_>, target: f64) -> Vec<(f64, f64)> {
    let words = facts.words;
    if words.is_empty() {
        return build_sliding_windows(facts, target, false);
    }
    let ends = sentence_ends(words);
    let stride_s = (target * 0.35).clamp(6.0, 22.0);
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < ends.len() {
        let start_idx = if i == 0 { 0 } else { ends[i - 1] + 1 };
        if start_idx >= words.len() {
            break;
        }
        let start_s = words[start_idx].start_s;
        let mut end_i = i;
        let mut end_s = words[ends[end_i]].end_s;
        while end_s - start_s < target && end_i + 1 < ends.len() {
            end_i += 1;
            end_s = words[ends[end_i]].end_s;
            if end_s - start_s > facts.max_duration {
                break;
            }
        }
        if end_s - start_s > facts.max_duration && end_i > i {
            end_i -= 1;
            end_s = words[ends[end_i]].end_s;
        }
        let end_s = end_s.min(facts.duration_s);
        if end_s - start_s >= facts.min_duration {
            out.push((start_s, end_s));
        }
        // Maju ±stride_s di batas kalimat agar jendela saling tumpang tindih ringan
        // dan kandidat tidak terpartisi kaku tanpa celah antar-klip.
        let mut next_i = i + 1;
        while next_i <= end_i && next_i < ends.len() {
            let next_start_idx = ends[next_i - 1] + 1;
            if next_start_idx >= words.len() {
                next_i = ends.len();
                break;
            }
            if words[next_start_idx].start_s - start_s >= stride_s {
                break;
            }
            next_i += 1;
        }
        i = next_i.max(i + 1);
    }
    if out.is_empty() {
        return build_sliding_windows(facts, target, true);
    }
    out
}

fn build_event_peak_windows(
    profile: &NicheProfile,
    facts: &MediaFacts<'_>,
    target: f64,
) -> Vec<(f64, f64)> {
    let rms = facts.rms_profile;
    if rms.len() < 3 {
        return build_sliding_windows(facts, target, false);
    }
    let max_rms = rms.iter().copied().fold(0.0001f32, f32::max);
    let mut scores: Vec<(usize, f32)> = Vec::new();
    for i in 1..rms.len().saturating_sub(1) {
        let v = rms[i];
        if v >= rms[i - 1] && v >= rms[i + 1] {
            let lo = i.saturating_sub(20);
            let hi = (i + 20).min(rms.len());
            let local = &rms[lo..hi];
            let avg = local.iter().sum::<f32>() / local.len() as f32;
            let spike = ((v - avg) / max_rms).max(0.0);
            if spike > 0.12 {
                scores.push((i, spike));
            }
        }
    }
    scores.sort_by(|a, b| b.1.total_cmp(&a.1));
    let min_gap = (target * 0.6).clamp(8.0, 25.0);
    let mut picked: Vec<f64> = Vec::new();
    for (i, _) in scores {
        let t = i as f64;
        if picked.iter().any(|p| (p - t).abs() < min_gap) {
            continue;
        }
        picked.push(t);
        if picked.len() >= 80 {
            break;
        }
    }
    picked.sort_by(|a, b| a.total_cmp(b));
    let mut out = Vec::new();
    for peak in picked {
        let mut start = (peak - profile.pre_roll_s).max(0.0);
        let mut end = (peak + profile.post_roll_s).min(facts.duration_s);
        if end - start < facts.min_duration {
            let need = facts.min_duration - (end - start);
            start = (start - need / 2.0).max(0.0);
            end = (end + need / 2.0).min(facts.duration_s);
        }
        if end - start > facts.max_duration {
            let mid = (start + end) / 2.0;
            start = (mid - facts.max_duration / 2.0).max(0.0);
            end = (start + facts.max_duration).min(facts.duration_s);
        }
        if end - start >= facts.min_duration {
            out.push((start, end));
        }
    }
    if out.len() < 80 {
        let sliding = build_sliding_windows(facts, target, false);
        for (ss, se) in sliding {
            let overlaps = out.iter().any(|&(os, oe)| {
                let inter = (oe.min(se) - os.max(ss)).max(0.0);
                let min_len = (oe - os).min(se - ss).max(1.0);
                inter / min_len > 0.45
            });
            if !overlaps {
                out.push((ss, se));
            }
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
    }
    out
}

/// Isi teks jendela dari kata yang overlap.
pub fn window_text(words: &[TranscriptWord], start_s: f64, end_s: f64) -> String {
    words
        .iter()
        .filter(|w| w.end_s > start_s && w.start_s < end_s)
        .map(|w| w.word.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Ambil teks terdekat di sekitar jendela (untuk puncak aksi gaming tanpa VO tepat di tengah).
/// Cari kata dalam `[start-pad, end+pad]`; bila tetap kosong, ambil segmen terdekat di video.
pub fn nearest_window_text(
    words: &[TranscriptWord],
    start_s: f64,
    end_s: f64,
    pad_s: f64,
) -> String {
    let padded = window_text(words, (start_s - pad_s).max(0.0), end_s + pad_s);
    if !padded.trim().is_empty() {
        return padded;
    }
    if words.is_empty() {
        return String::new();
    }
    let mid = (start_s + end_s) * 0.5;
    let mut best_i = 0usize;
    let mut best_dist = f64::MAX;
    for (i, w) in words.iter().enumerate() {
        let wmid = (w.start_s + w.end_s) * 0.5;
        let d = (wmid - mid).abs();
        if d < best_dist {
            best_dist = d;
            best_i = i;
        }
    }
    // Ambil ±8 kata di sekitar kata terdekat agar metadata punya konteks.
    let from = best_i.saturating_sub(8);
    let to = (best_i + 9).min(words.len());
    words[from..to]
        .iter()
        .map(|w| w.word.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Helper: buat CandidateWindow kosong-skor dari rentang.
pub fn draft_candidate(start_s: f64, end_s: f64, text: String) -> CandidateWindow {
    CandidateWindow {
        start_s,
        end_s,
        signals: Default::default(),
        score: 0.0,
        reason: String::new(),
        text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clipforge_core::TranscriptWord;

    fn words(pairs: &[(&str, f64, f64)]) -> Vec<TranscriptWord> {
        pairs
            .iter()
            .enumerate()
            .map(|(i, (w, s, e))| TranscriptWord {
                idx: i as i32,
                start_s: *s,
                end_s: *e,
                word: (*w).into(),
                interpolated: false,
            })
            .collect()
    }

    #[test]
    fn podcast_builds_sentence_groups() {
        let w = words(&[
            ("Satu.", 0.0, 1.0),
            ("Dua", 1.2, 2.0),
            ("tiga.", 2.1, 3.0),
            ("Empat", 3.2, 8.0),
            ("lima.", 8.1, 16.0),
            ("Enam", 16.2, 20.0),
            ("tujuh.", 20.1, 25.0),
        ]);
        let facts = MediaFacts {
            duration_s: 30.0,
            words: &w,
            rms_profile: &[],
            min_duration: 15.0,
            max_duration: 45.0,
            audiovisual: false,
        };
        let profile = NicheProfile::for_niche(Niche::PodcastTalk);
        assert_eq!(profile.strategy, WindowStrategy::SentenceGroups);
        let wins = build_windows(&profile, &facts);
        assert!(!wins.is_empty());
        assert!(wins.iter().all(|(s, e)| e - s >= 14.0));
    }

    #[test]
    fn sports_centers_on_audio_peaks() {
        let mut rms = vec![0.1f32; 60];
        rms[20] = 1.0; // puncak di detik 20
        rms[45] = 0.9;
        let facts = MediaFacts {
            duration_s: 60.0,
            words: &[],
            rms_profile: &rms,
            min_duration: 12.0,
            max_duration: 40.0,
            audiovisual: true,
        };
        let profile = NicheProfile::for_niche(Niche::Sports);
        assert_eq!(profile.strategy, WindowStrategy::EventPeaks);
        let wins = build_windows(&profile, &facts);
        assert!(!wins.is_empty());
        // Puncak 20 harus masuk jendela dengan pre_roll 8
        assert!(wins.iter().any(|(s, e)| *s <= 20.0 && *e >= 20.0));
    }

    #[test]
    fn podcast_sentence_groups_produce_overlapping_windows() {
        // 1622s (~27 min) continuous podcast speech with sentence pauses every ~8s
        let mut pairs = Vec::new();
        let mut t = 0.0f64;
        let mut s_idx = 0usize;
        while t < 1615.0 {
            let sent_words = 14usize;
            for wi in 0..sent_words {
                let is_last = wi + 1 == sent_words;
                let w = if is_last {
                    format!("kalimat{}.", s_idx)
                } else {
                    format!("kata{}_{}", s_idx, wi)
                };
                pairs.push((w, t, t + 0.45));
                t += 0.50;
            }
            t += 0.60; // 0.6s sentence pause
            s_idx += 1;
        }
        let words: Vec<TranscriptWord> = pairs
            .into_iter()
            .enumerate()
            .map(|(i, (word, start_s, end_s))| TranscriptWord {
                idx: i as i32,
                start_s,
                end_s,
                word,
                interpolated: false,
            })
            .collect();
        let facts = MediaFacts {
            duration_s: 1622.4,
            words: &words,
            rms_profile: &[],
            min_duration: 60.0,
            max_duration: 90.0,
            audiovisual: false,
        };
        let profile = NicheProfile::for_niche(Niche::PodcastTalk);
        let wins = build_windows(&profile, &facts);
        // Previously only ~20 rigid non-overlapping windows were generated; now should be >= 50.
        assert!(wins.len() >= 50, "expected >= 50 overlapping windows, got {}", wins.len());
    }
}
