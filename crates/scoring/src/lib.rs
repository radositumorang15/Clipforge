use clipforge_core::{ClipSignals, Niche, TranscriptWord};
use std::collections::{HashMap, HashSet};

pub mod event_selector;
pub mod niche;
pub use niche::{
    build_windows, nearest_window_text, window_text, MediaFacts, NicheProfile, WindowStrategy,
};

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
            Niche::Humor | Niche::StandUp => Self {
                speech_density: 0.10,
                audio_energy: 0.10,
                energy_spike: 0.10,
                audio_event: 0.30,
                scene_motion: 0.00,
                visual_epic: 0.00,
                text_hook: 0.40,
            },
            Niche::EpicClutch | Niche::Gaming => Self {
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
            Niche::Sports => Self {
                speech_density: 0.05,
                audio_energy: 0.25,
                energy_spike: 0.30,
                audio_event: 0.25,
                scene_motion: 0.10,
                visual_epic: 0.05,
                text_hook: 0.00,
            },
            Niche::PodcastTalk | Niche::PodcastFinance | Niche::InterviewDebate => Self {
                speech_density: 0.18,
                audio_energy: 0.08,
                energy_spike: 0.18, // klimaks/emosi suara, jangan tenggelam di text_hook
                audio_event: 0.10,
                scene_motion: 0.00,
                visual_epic: 0.00,
                text_hook: 0.46,
            },
            Niche::TutorialTech | Niche::Lecture => Self {
                speech_density: 0.18,
                audio_energy: 0.05,
                energy_spike: 0.10,
                audio_event: 0.00,
                scene_motion: 0.10,
                visual_epic: 0.00,
                text_hook: 0.57,
            },
            Niche::Cartoon => Self {
                speech_density: 0.05,
                audio_energy: 0.15,
                energy_spike: 0.15,
                audio_event: 0.10,
                scene_motion: 0.30,
                visual_epic: 0.15,
                text_hook: 0.10,
            },
            Niche::Concert => Self {
                speech_density: 0.00,
                audio_energy: 0.30,
                energy_spike: 0.25,
                audio_event: 0.30,
                scene_motion: 0.10,
                visual_epic: 0.05,
                text_hook: 0.00,
            },
            Niche::Vlog => Self {
                speech_density: 0.10,
                audio_energy: 0.10,
                energy_spike: 0.10,
                audio_event: 0.05,
                scene_motion: 0.20,
                visual_epic: 0.25,
                text_hook: 0.20,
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

    /// Bobot untuk penyaringan awal sebelum LLM (sinyal murah saja).
    /// Pertahankan sebagian text_hook agar heuristik obrolan penting masuk shortlist.
    pub fn pre_llm_weights(&self) -> Self {
        Self {
            speech_density: self.speech_density,
            audio_energy: self.audio_energy,
            energy_spike: self.energy_spike,
            audio_event: self.audio_event,
            scene_motion: self.scene_motion,
            visual_epic: self.visual_epic,
            // Sebelum LLM: max 0.28 dari bobot niche agar energi tidak menenggelamkan dialog
            text_hook: (self.text_hook * 0.55).clamp(0.0, 0.28),
        }
    }
}

/// Heuristik murah: seberapa "penting" teks obrolan sebelum evaluasi LLM.
/// Menangkap pertanyaan, kontras, klaim kuat, angka/fakta, dan kata emosional.
pub fn estimate_conversation_interest(text: &str) -> f32 {
    let t = text.trim();
    if t.is_empty() {
        return 0.0;
    }
    let lower = t.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|w| !w.is_empty())
        .collect();
    if words.len() < 4 {
        return 0.05;
    }

    let mut score = 0.18f32;

    // Pertanyaan / ajakan berpikir
    if t.contains('?') || lower.contains("mengapa") || lower.contains("kenapa")
        || lower.contains("bagaimana") || lower.contains("apakah")
        || lower.contains("why ") || lower.contains("how ") || lower.contains("what if")
    {
        score += 0.18;
    }

    // Kontras / twist / penegasan
    const CONTRAST: &[&str] = &[
        "tapi", "tetapi", "namun", "justru", "padahal", "malah", "kenyataannya",
        "sebenarnya", "faktanya", "intinya", "kesimpulannya", "yang penting",
        "but ", "however", "actually", "the truth", "in reality", "turns out",
    ];
    if CONTRAST.iter().any(|k| lower.contains(k)) {
        score += 0.16;
    }

    // Klaim kuat / opini tegas
    const CLAIM: &[&str] = &[
        "harus", "wajib", "jangan", "salah", "benar", "penting", "bahaya",
        "rahasia", "kunci", "tips", "strategi", "never", "always", "must",
        "secret", "mistake", "wrong", "critical",
    ];
    let claim_hits = CLAIM.iter().filter(|k| lower.contains(*k)).count();
    score += (claim_hits as f32 * 0.06).min(0.18);

    // Angka / uang / persen → fakta konkret
    let has_digit = t.chars().any(|c| c.is_ascii_digit());
    if has_digit
        || lower.contains('%')
        || lower.contains("persen")
        || lower.contains("juta")
        || lower.contains("miliar")
        || lower.contains("rupiah")
        || lower.contains("dollar")
    {
        score += 0.12;
    }

    // Emosi / klimaks verbal
    const EMOTION: &[&str] = &[
        "gila", "wah", "astaga", "kaget", "sedih", "bahagia", "marah", "takut",
        "love", "hate", "crazy", "insane", "shocked", "amazing", "terrible",
    ];
    if EMOTION.iter().any(|k| lower.contains(k)) {
        score += 0.10;
    }

    // Kepadatan makna: terlalu pendek / terlalu rambling
    let len = words.len();
    if (12..=90).contains(&len) {
        score += 0.08;
    } else if len > 120 {
        score -= 0.06;
    }

    score.clamp(0.0, 1.0)
}

/// Shortlist beragam: isi mayoritas by skor, sisakan slot untuk obrolan penting
/// yang overlap-nya longgar agar dialog tenang tidak kalah lonjakan audio.
pub fn select_diverse_shortlist(
    mut candidates: Vec<CandidateWindow>,
    capacity: usize,
    overlap_threshold: f64,
) -> Vec<CandidateWindow> {
    if capacity == 0 || candidates.is_empty() {
        return Vec::new();
    }
    candidates.sort_by(|a, b| b.score.total_cmp(&a.score));

    // Sisakan minimal ~30% (min 1 bila capacity>=2) untuk pass obrolan penting
    let talk_reserve = if capacity >= 2 {
        ((capacity as f32) * 0.30).ceil() as usize
    } else {
        0
    };
    let score_slots = capacity.saturating_sub(talk_reserve).max(1);
    let mut picked: Vec<CandidateWindow> = Vec::new();

    let overlaps = |pool: &[CandidateWindow], c: &CandidateWindow, thresh: f64| -> bool {
        pool.iter().any(|s| calculate_overlap(s.start_s, s.end_s, c.start_s, c.end_s) > thresh)
    };

    for c in &candidates {
        if picked.len() >= score_slots {
            break;
        }
        if !overlaps(&picked, c, overlap_threshold) {
            picked.push(c.clone());
        }
    }

    // Pass minat obrolan: prioritaskan text_hook heuristik tinggi
    let mut by_talk = candidates.clone();
    by_talk.sort_by(|a, b| {
        let ta = a.signals.text_hook.unwrap_or(0.0);
        let tb = b.signals.text_hook.unwrap_or(0.0);
        tb.total_cmp(&ta).then_with(|| b.score.total_cmp(&a.score))
    });
    let talk_overlap = (overlap_threshold + 0.12).min(0.70);
    for c in &by_talk {
        if picked.len() >= capacity {
            break;
        }
        if overlaps(&picked, c, talk_overlap) {
            continue;
        }
        // Sudah masuk di pass skor
        if picked.iter().any(|p| (p.start_s - c.start_s).abs() < 0.75) {
            continue;
        }
        picked.push(c.clone());
    }

    // Sisa kapasitas: isi lagi dari ranking skor dengan overlap lebih longgar
    // (tetap hindari start hampir identik) agar kandidat bergeser tidak terbuang saat shortlist masih longgar.
    if picked.len() < capacity {
        let loose = (overlap_threshold + 0.25).min(0.75);
        for c in &candidates {
            if picked.len() >= capacity {
                break;
            }
            if picked.iter().any(|p| (p.start_s - c.start_s).abs() < 10.0) {
                continue;
            }
            if !overlaps(&picked, c, loose) {
                picked.push(c.clone());
            }
        }
    }

    picked.sort_by(|a, b| a.start_s.total_cmp(&b.start_s));
    picked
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

/// Jarak minimum antar klip menyesuaikan durasi video & target jumlah.
/// Gap tetap 60s membuat video 16 menit maksimal ~16 klip walau user minta 25.
pub fn adaptive_min_gap_s(duration_s: f64, clip_count: usize, avg_clip_s: f64) -> f64 {
    let n = clip_count.max(1) as f64;
    let remaining = (duration_s - n * avg_clip_s * 0.9).max(0.0);
    let gaps = (n - 1.0).max(1.0);
    (remaining / gaps).clamp(5.0, 60.0)
}

/// Naikkan skor jendela yang punya lonjakan energi (klimaks) agar tidak kalah oleh teks biasa.
pub fn apply_climax_boost(candidates: &mut [CandidateWindow]) {
    if candidates.is_empty() {
        return;
    }
    let spikes: Vec<f32> = candidates
        .iter()
        .map(|c| c.signals.energy_spike.unwrap_or(0.0))
        .collect();
    let ranks = compute_percentile_ranks(&spikes);
    for (c, &pr) in candidates.iter_mut().zip(ranks.iter()) {
        let spike = c.signals.energy_spike.unwrap_or(0.0);
        // Bonus hingga +0.12 untuk puncak energi teratas
        let bonus = 0.12 * pr * spike.clamp(0.0, 1.0);
        c.score = (c.score + bonus).clamp(0.0, 1.0);
        if pr >= 0.8 && spike >= 0.35 && !c.reason.contains("klimaks") {
            c.reason = if c.reason.is_empty() {
                "Momen klimaks (lonjakan energi)".into()
            } else {
                format!("{} · klimaks audio", c.reason)
            };
        }
    }
}

/// Referensi klip yang sudah tersimpan di project untuk mencegah duplikasi saat generasi inkremental.
#[derive(Debug, Clone)]
pub struct ExistingClipRef {
    pub start_s: f64,
    pub end_s: f64,
    pub text: String,
    pub fingerprint: Option<String>,
}

/// Sidik jari deterministik FNV-1a untuk mendeteksi segmen/teks klip yang sama.
pub fn clip_fingerprint(start_s: f64, end_s: f64, text: &str) -> String {
    let start_bucket = (start_s * 2.0).round() as i64;
    let end_bucket = (end_s * 2.0).round() as i64;
    let norm_words: Vec<String> = text
        .split_whitespace()
        .take(12)
        .map(|w| {
            w.trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase()
        })
        .filter(|w| !w.is_empty())
        .collect();
    let canonical = format!("{start_bucket}:{end_bucket}:{}", norm_words.join(" "));
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in canonical.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

/// Cek apakah kandidat beririsan atau duplikat dengan salah satu klip yang sudah ada.
pub fn is_duplicate_of_existing(
    cand: &CandidateWindow,
    existing: &[ExistingClipRef],
    max_overlap: f64,
    max_jaccard: f64,
) -> bool {
    let cand_fp = clip_fingerprint(cand.start_s, cand.end_s, &cand.text);
    existing.iter().any(|e| {
        if let Some(fp) = e.fingerprint.as_deref() {
            if !fp.is_empty() && fp == cand_fp {
                return true;
            }
        }
        if (cand.start_s - e.start_s).abs() < 1.5 && (cand.end_s - e.end_s).abs() < 1.5 {
            return true;
        }
        if calculate_overlap(e.start_s, e.end_s, cand.start_s, cand.end_s) > max_overlap {
            return true;
        }
        !cand.text.trim().is_empty()
            && !e.text.trim().is_empty()
            && word_jaccard_similarity(&cand.text, &e.text) > max_jaccard
    })
}

/// Saring kandidat yang tidak berduplikasi dengan klip yang sudah ada sebelum masuk shortlist LLM.
pub fn filter_non_duplicate_candidates(
    candidates: Vec<CandidateWindow>,
    existing: &[ExistingClipRef],
    max_overlap: f64,
    max_jaccard: f64,
) -> Vec<CandidateWindow> {
    if existing.is_empty() {
        return candidates;
    }
    candidates
        .into_iter()
        .filter(|c| !is_duplicate_of_existing(c, existing, max_overlap, max_jaccard))
        .collect()
}

/// PRD Bagian 6 (Langkah 8 & OPT-08): Seleksi klip akhir greedy + pengisian ulang bila kurang target.
pub fn select_final_clips(
    candidates: Vec<CandidateWindow>,
    target_count: usize,
    min_gap_s: f64,
    score_threshold: f32,
) -> Vec<CandidateWindow> {
    select_final_clips_with_dedup(candidates, target_count, min_gap_s, score_threshold, 0.40)
}

pub fn select_final_clips_with_dedup(
    candidates: Vec<CandidateWindow>,
    target_count: usize,
    min_gap_s: f64,
    score_threshold: f32,
    max_jaccard: f64,
) -> Vec<CandidateWindow> {
    select_incremental_clips_with_dedup(
        candidates,
        &[],
        target_count,
        min_gap_s,
        score_threshold,
        max_jaccard,
    )
}

/// Seleksi klip tambahan (inkremental) yang menghormati klip yang sudah ada dan menolak duplikasi.
pub fn select_incremental_clips(
    candidates: Vec<CandidateWindow>,
    existing: &[ExistingClipRef],
    needed_count: usize,
    min_gap_s: f64,
    score_threshold: f32,
) -> Vec<CandidateWindow> {
    select_incremental_clips_with_dedup(
        candidates,
        existing,
        needed_count,
        min_gap_s,
        score_threshold,
        0.40,
    )
}

pub fn select_incremental_clips_with_dedup(
    mut candidates: Vec<CandidateWindow>,
    existing: &[ExistingClipRef],
    target_count: usize,
    min_gap_s: f64,
    score_threshold: f32,
    max_jaccard: f64,
) -> Vec<CandidateWindow> {
    if target_count == 0 || candidates.is_empty() {
        return Vec::new();
    }
    candidates.sort_by(|a, b| b.score.total_cmp(&a.score));

    let pick = |pool: &[CandidateWindow],
                picked: &mut Vec<CandidateWindow>,
                gap: f64,
                max_overlap: f64,
                thresh: f32,
                jaccard: f64| {
        for c in pool {
            if picked.len() >= target_count {
                break;
            }
            if c.score < thresh {
                continue;
            }
            // Sudah terpilih di pass sebelumnya
            if picked.iter().any(|p| (p.start_s - c.start_s).abs() < 0.75) {
                continue;
            }
            // Tolak bila overlap atau duplikat dengan klip yang sudah ada sebelumnya
            if is_duplicate_of_existing(c, existing, max_overlap, jaccard) {
                continue;
            }
            let far_from_existing = existing.iter().all(|e| {
                if gap > 0.0 {
                    c.start_s >= e.end_s + gap || c.end_s + gap <= e.start_s
                } else {
                    calculate_overlap(e.start_s, e.end_s, c.start_s, c.end_s) <= max_overlap
                }
            });
            let far_from_picked = picked.iter().all(|p| {
                if gap > 0.0 {
                    c.start_s >= p.end_s + gap || c.end_s + gap <= p.start_s
                } else {
                    (p.start_s - c.start_s).abs() >= 10.0
                        && calculate_overlap(p.start_s, p.end_s, c.start_s, c.end_s) <= max_overlap
                }
            });
            let is_duplicate = !c.text.is_empty()
                && picked.iter().any(|p| {
                    !p.text.is_empty() && word_jaccard_similarity(&c.text, &p.text) > jaccard
                });
            if far_from_existing && far_from_picked && !is_duplicate {
                picked.push(c.clone());
            }
        }
    };

    let mut picked: Vec<CandidateWindow> = Vec::new();
    // Pass 1: ketat (skor & gap penuh)
    pick(&candidates, &mut picked, min_gap_s, 0.25, score_threshold, max_jaccard);

    // Pass 2: longgarkan ambang skor bila kurang target
    if picked.len() < target_count {
        pick(
            &candidates,
            &mut picked,
            min_gap_s,
            0.25,
            (score_threshold * 0.55).max(0.18),
            max_jaccard,
        );
    }

    // Pass 3: longgarkan jarak agar target klip rapat tetap tercapai tanpa terhadang jeda kalimat singkat
    if picked.len() < target_count {
        let pass3_gap = if min_gap_s < 25.0 {
            0.0
        } else {
            (min_gap_s * 0.55).max(4.0)
        };
        pick(
            &candidates,
            &mut picked,
            pass3_gap,
            0.0,
            (score_threshold * 0.45).max(0.12),
            (max_jaccard + 0.1).min(0.55),
        );
    }

    // Pass 4: isi celah saat target masih kurang (mode padat atau penambahan klip inkremental)
    if picked.len() < target_count && (!existing.is_empty() || min_gap_s < 25.0) {
        // 4a: prioritaskan klip tanpa overlap terlebih dahulu
        pick(
            &candidates,
            &mut picked,
            0.0,
            0.0,
            0.05,
            (max_jaccard + 0.12).min(0.58),
        );
        // 4b: bila masih kurang (mis. 25 klip 60-90s pada video 27 menit), izinkan overlap tepi ringan
        if picked.len() < target_count {
            pick(
                &candidates,
                &mut picked,
                0.0,
                0.35,
                0.05,
                (max_jaccard + 0.12).min(0.55),
            );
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
    fn adaptive_gap_allows_25_clips_on_short_video() {
        // Video 16 menit minta 25 klip: gap tetap 60s hanya muat ~16
        let gap = adaptive_min_gap_s(16.0 * 60.0, 25, 35.0);
        assert!(gap < 60.0, "gap={gap}");
        assert!(gap >= 5.0);
        // Perkiraan slot kasar harus mendekati durasi
        let slots = 25.0 * 35.0 + 24.0 * gap;
        assert!(slots <= 16.0 * 60.0 * 1.15, "slots={slots}");
    }

    #[test]
    fn conversation_interest_boosts_important_talk() {
        let quiet_important = estimate_conversation_interest(
            "Tapi kenapa orang selalu salah paham? Faktanya kunci sukses itu disiplin, bukan bakat.",
        );
        let filler = estimate_conversation_interest(
            "iya iya oke baik nanti kita lanjut aja dulu ya seperti biasa",
        );
        assert!(quiet_important > filler + 0.15, "{quiet_important} vs {filler}");
        assert!(quiet_important >= 0.45, "{quiet_important}");
    }

    #[test]
    fn diverse_shortlist_keeps_high_talk_interest() {
        let mk = |start: f64, score: f32, talk: f32, text: &str| CandidateWindow {
            start_s: start,
            end_s: start + 25.0,
            signals: ClipSignals {
                text_hook: Some(talk),
                ..Default::default()
            },
            score,
            reason: text.into(),
            text: text.into(),
        };
        // 3 slot: 2 keras audio + 1 dialog tenang tapi penting (jauh di timeline)
        let cands = vec![
            mk(0.0, 0.95, 0.20, "keras satu"),
            mk(40.0, 0.92, 0.22, "keras dua"),
            mk(80.0, 0.90, 0.18, "keras tiga"),
            mk(200.0, 0.55, 0.88, "obrolan penting kenapa harus begini"),
        ];
        let short = select_diverse_shortlist(cands, 3, 0.45);
        assert_eq!(short.len(), 3);
        assert!(
            short.iter().any(|c| c.text.contains("obrolan penting")),
            "talk window missing: {:?}",
            short.iter().map(|c| &c.text).collect::<Vec<_>>()
        );
    }

    #[test]
    fn fill_pass_reaches_target_when_threshold_blocks() {
        let mk = |start: f64, score: f32, text: &str| CandidateWindow {
            start_s: start,
            end_s: start + 20.0,
            signals: ClipSignals::default(),
            score,
            reason: text.into(),
            text: text.into(),
        };
        // 5 kandidat tersebar; hanya 2 di atas 0.40
        let cands = vec![
            mk(0.0, 0.9, "a satu dua tiga"),
            mk(80.0, 0.85, "b empat lima enam"),
            mk(160.0, 0.35, "c tujuh delapan sembilan"),
            mk(240.0, 0.30, "d sepuluh sebelas dua belas"),
            mk(320.0, 0.25, "e tiga belas empat belas"),
        ];
        let selected = select_final_clips(cands, 5, 10.0, 0.40);
        assert!(selected.len() >= 4, "got {}", selected.len());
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

    #[test]
    fn incremental_selection_skips_existing_and_picks_new() {
        let mk = |start: f64, end: f64, score: f32, text: &str| CandidateWindow {
            start_s: start,
            end_s: end,
            signals: ClipSignals::default(),
            score,
            reason: text.into(),
            text: text.into(),
        };
        let existing = vec![
            ExistingClipRef {
                start_s: 10.0,
                end_s: 35.0,
                text: "kalimat pembuka yang sudah dipilih sebelumnya".into(),
                fingerprint: Some(clip_fingerprint(10.0, 35.0, "kalimat pembuka yang sudah dipilih sebelumnya")),
            },
            ExistingClipRef {
                start_s: 120.0,
                end_s: 150.0,
                text: "momen klimaks kedua yang sudah diedit user".into(),
                fingerprint: None,
            },
        ];
        let cands = vec![
            // Duplikat persis & beririsan dengan existing
            mk(10.2, 35.1, 0.99, "kalimat pembuka yang sudah dipilih sebelumnya"),
            mk(125.0, 155.0, 0.95, "momen klimaks kedua yang sudah diedit"),
            // Kandidat baru yang aman
            mk(55.0, 80.0, 0.88, "pembahasan baru topik investasi jangka panjang"),
            mk(180.0, 210.0, 0.82, "tips praktis mengatur keuangan bulanan rumah tangga"),
            mk(250.0, 280.0, 0.76, "kesimpulan menarik dari wawancara narasumber"),
        ];

        let filtered = filter_non_duplicate_candidates(cands.clone(), &existing, 0.35, 0.40);
        assert_eq!(filtered.len(), 3);

        let picked = select_incremental_clips(filtered, &existing, 2, 10.0, 0.50);
        assert_eq!(picked.len(), 2);
        assert!(picked.iter().all(|p| p.start_s != 10.2 && p.start_s != 125.0));
        assert_eq!(picked[0].start_s, 55.0);
        assert_eq!(picked[1].start_s, 180.0);
    }

    #[test]
    fn incremental_selection_reports_fewer_when_exhausted() {
        let mk = |start: f64, end: f64, score: f32, text: &str| CandidateWindow {
            start_s: start,
            end_s: end,
            signals: ClipSignals::default(),
            score,
            reason: text.into(),
            text: text.into(),
        };
        let existing = vec![ExistingClipRef {
            start_s: 0.0,
            end_s: 30.0,
            text: "klip pertama".into(),
            fingerprint: None,
        }];
        let cands = vec![mk(35.0, 60.0, 0.7, "klip kedua unik")];
        // Minta 5 tambahan tetapi hanya 1 kandidat non-duplikat tersedia
        let picked = select_incremental_clips(cands, &existing, 5, 10.0, 0.30);
        assert_eq!(picked.len(), 1);
        assert_eq!(picked[0].start_s, 35.0);
    }

    #[test]
    fn podcast_27min_60_90_reaches_25_clips_initial_and_append() {
        let mut words = Vec::new();
        let mut t = 0.0f64;
        let mut s_idx = 0usize;
        let mut w_idx = 0i32;
        while t < 1616.0 {
            for wi in 0..14usize {
                let word = if wi == 13 {
                    format!("ujung{}_{}.", s_idx, wi)
                } else {
                    format!("topik{}_k{}", s_idx, wi)
                };
                words.push(TranscriptWord {
                    idx: w_idx,
                    start_s: t,
                    end_s: t + 0.45,
                    word,
                    interpolated: false,
                });
                w_idx += 1;
                t += 0.50;
            }
            t += 0.60;
            s_idx += 1;
        }
        let duration_s: f64 = 1622.4;
        let min_duration: f64 = 60.0;
        let max_duration: f64 = 90.0;
        let slot_budget_s = duration_s / 25.0;
        let window_max_duration = (slot_budget_s * 1.15).clamp(min_duration, max_duration);
        let facts = MediaFacts {
            duration_s,
            words: &words,
            rms_profile: &[],
            min_duration,
            max_duration: window_max_duration,
            audiovisual: false,
        };
        let profile = NicheProfile::for_niche(Niche::PodcastTalk);
        let ranges = build_windows(&profile, &facts);
        let cands: Vec<CandidateWindow> = ranges
            .into_iter()
            .enumerate()
            .map(|(i, (s, e))| CandidateWindow {
                start_s: s,
                end_s: e,
                signals: ClipSignals::default(),
                score: 0.95 - (i as f32 * 0.004),
                reason: "ok".into(),
                text: window_text(&words, s, e),
            })
            .collect();

        // 1) Initial generation requesting 25 clips
        let shortlist = select_diverse_shortlist(cands.clone(), 100, 0.45);
        let min_gap = adaptive_min_gap_s(duration_s, 25, 75.0);
        let initial_picked = select_incremental_clips(shortlist, &[], 25, min_gap, 0.32);
        assert_eq!(
            initial_picked.len(),
            25,
            "initial generation should reach 25 clips, got {}",
            initial_picked.len()
        );

        // 2) Incremental append from 8 spread-out existing clips (mirroring DB state) -> +17 to reach 25
        let existing_ranges = [
            (75.6, 155.2),
            (315.6, 393.5),
            (469.3, 545.8),
            (621.8, 699.6),
            (850.3, 935.5),
            (1013.8, 1079.2),
            (1154.8, 1243.0),
            (1393.8, 1470.8),
        ];
        let existing: Vec<ExistingClipRef> = existing_ranges
            .iter()
            .map(|&(s, e)| ExistingClipRef {
                start_s: s,
                end_s: e,
                text: window_text(&words, s, e),
                fingerprint: None,
            })
            .collect();
        let fresh = filter_non_duplicate_candidates(cands, &existing, 0.35, 0.40);
        let append_short = select_diverse_shortlist(fresh, 17 * 4, 0.45);
        let appended = select_incremental_clips(append_short, &existing, 17, min_gap, 0.32);
        assert!(
            appended.len() >= 15,
            "append generation should fill available holes/slots (>=15 -> >=23/25), got {}",
            appended.len()
        );
    }
}
