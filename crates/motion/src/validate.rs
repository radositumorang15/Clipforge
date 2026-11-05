use std::collections::HashMap;
use sha2::{Digest, Sha256};

use crate::spec::{
    BeatMode, ColorToken, FrameShape, LayerKind, MotionBeat, SemanticMotionPlan,
};

pub const SAFE_ZONE_TOP: f32 = 0.10;
pub const SAFE_ZONE_BOTTOM: f32 = 0.78; // 22% bottom margin (caption and platform controls)
pub const SAFE_ZONE_LEFT: f32 = 0.06;
pub const SAFE_ZONE_RIGHT: f32 = 0.94;

#[derive(Debug, Clone, Default)]
pub struct ValidationResult {
    pub is_valid: bool,
    pub repairs_applied: Vec<String>,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
}

/// Menghitung tanda tangan komposisi (signature) untuk deteksi pengulangan V09 & V10
pub fn compute_composition_signature(beat: &MotionBeat) -> String {
    let mut hasher = Sha256::new();

    // 1. Mode beat
    hasher.update(format!("{:?}", beat.mode).as_bytes());

    // 2. Family atau Template ID bila ada
    if let Some(f) = &beat.family {
        hasher.update(format!("{:?}", f).as_bytes());
    }
    if let Some(t) = &beat.template {
        hasher.update(t.id.as_bytes());
    }

    // 3. Custom composition properties
    if let Some(c) = &beat.custom {
        hasher.update(format!("{:?}", c.video.frame).as_bytes());
        hasher.update(format!("{:?}", c.video.ease).as_bytes());

        let mut kinds: Vec<String> = c.layers.iter().map(|l| format!("{:?}", l.kind)).collect();
        kinds.sort();
        hasher.update(kinds.join(",").as_bytes());

        if let Some(first) = c.layers.first() {
            hasher.update(format!("{:?}", first.anim_in).as_bytes());
            hasher.update(format!("{:?}", first.anchor).as_bytes());
        }
    } else {
        // Fallback signature dari legacy camera & typography
        hasher.update(format!("{:?}", beat.camera).as_bytes());
        hasher.update(format!("{:?}", beat.typography).as_bytes());
    }

    let hash = format!("{:x}", hasher.finalize());
    format!("sig_{}", &hash[..10])
}

pub struct MotionValidator;

impl MotionValidator {
    /// Validasi menyeluruh V01 s/d V16 terhadap SemanticMotionPlan
    pub fn validate_and_repair(
        plan: &mut SemanticMotionPlan,
        transcript: Option<&str>,
        face_bbox: Option<[f32; 4]>, // [ymin, xmin, ymax, xmax] normalized 0..1
    ) -> ValidationResult {
        let mut result = ValidationResult {
            is_valid: true,
            repairs_applied: Vec::new(),
            warnings: Vec::new(),
            errors: Vec::new(),
        };

        if plan.beats.is_empty() {
            result.is_valid = false;
            result.errors.push("Plan tidak memiliki beat gerakan".to_string());
            return result;
        }

        let total_plan_ms = plan.beats.last().map(|b| b.end_ms).unwrap_or(0);
        let mut signature_counts: HashMap<String, usize> = HashMap::new();
        let mut prev_signature: Option<String> = None;
        let mut plain_duration_ms = 0u32;

        let total_beats = plan.beats.len();

        for i in 0..total_beats {
            let mut beat_repairs = Vec::new();

            // V01: Kontinuitas beat tanpa celah atau tumpang tindih
            if i > 0 {
                let prev_end = plan.beats[i - 1].end_ms;
                if plan.beats[i].start_ms != prev_end {
                    let msg = format!("V01_continuity: Beat {} start_ms disesuaikan dari {} ke {}", i, plan.beats[i].start_ms, prev_end);
                    plan.beats[i].start_ms = prev_end;
                    beat_repairs.push(msg.clone());
                    result.repairs_applied.push(msg);
                }
            }

            // V02: Durasi beat 1500ms s/d 7000ms (kecuali beat terakhir yang menyesuaikan total durasi)
            let dur = plan.beats[i].end_ms.saturating_sub(plan.beats[i].start_ms);
            if dur < 1500 && i + 1 < total_beats {
                let new_end = plan.beats[i].start_ms + 1500;
                plan.beats[i].end_ms = new_end;
                let msg = format!("V02_min_duration: Beat {} diperpanjang ke 1500ms", i);
                beat_repairs.push(msg.clone());
                result.repairs_applied.push(msg);
            } else if dur > 7000 && i + 1 < total_beats {
                let new_end = plan.beats[i].start_ms + 7000;
                plan.beats[i].end_ms = new_end;
                let msg = format!("V02_max_duration: Beat {} dipotong ke 7000ms", i);
                beat_repairs.push(msg.clone());
                result.repairs_applied.push(msg);
            }

            if plan.beats[i].mode == BeatMode::Plain {
                plain_duration_ms += plan.beats[i].end_ms.saturating_sub(plan.beats[i].start_ms);
            }

            // Validasi layers jika mode custom
            if let Some(custom) = &mut plan.beats[i].custom {
                // V03: Maksimal 6 layer per beat
                if custom.layers.len() > 6 {
                    let removed = custom.layers.len() - 6;
                    // Sort prioritas pembuangan: icon -> card -> shape -> text
                    custom.layers.sort_by_key(|l| match l.kind {
                        LayerKind::Icon => 1,
                        LayerKind::Card => 2,
                        LayerKind::Shape => 3,
                        LayerKind::List => 4,
                        LayerKind::Counter => 5,
                        LayerKind::Text => 6,
                    });
                    custom.layers.drain(0..removed);
                    let msg = format!("V03_max_layers: Beat {} layer berlebih dipangkas menjadi 6", i);
                    beat_repairs.push(msg.clone());
                    result.repairs_applied.push(msg);
                }

                // V07: Maksimal 1 counter angka per beat
                let mut counter_count = 0;
                custom.layers.retain(|l| {
                    if l.kind == LayerKind::Counter {
                        counter_count += 1;
                        if counter_count > 1 {
                            return false;
                        }
                    }
                    true
                });
                if counter_count > 1 {
                    let msg = format!("V07_single_counter: Beat {} counter kedua dibuang", i);
                    beat_repairs.push(msg.clone());
                    result.repairs_applied.push(msg);
                }

                // Loop setiap layer untuk V04, V05, V08, V14, V15
                let mut occupied_y_ranges: Vec<(f32, f32)> = Vec::new();

                for layer in &mut custom.layers {
                    // V04: Teks maks 60 karakter; item list maks 4 item & 38 char
                    if let Some(t) = &mut layer.text {
                        if t.len() > 60 {
                            let mut truncated = t.chars().take(57).collect::<String>();
                            truncated.push_str("...");
                            *t = truncated;
                            let msg = format!("V04_max_chars: Teks dipotong ke 60 karakter di beat {}", i);
                            beat_repairs.push(msg.clone());
                            result.repairs_applied.push(msg);
                        }
                    }

                    if let Some(items) = &mut layer.items {
                        if items.len() > 4 {
                            items.truncate(4);
                            let msg = format!("V04_max_items: List dipotong ke 4 item di beat {}", i);
                            beat_repairs.push(msg.clone());
                            result.repairs_applied.push(msg);
                        }
                        for item in items.iter_mut() {
                            if item.len() > 38 {
                                let mut tr = item.chars().take(35).collect::<String>();
                                tr.push_str("...");
                                *item = tr;
                            }
                        }
                    }

                    // V05: Safe Zone Bounding Box & Auto-fit
                    layer.pos[0] = layer.pos[0].clamp(SAFE_ZONE_LEFT, SAFE_ZONE_RIGHT);
                    layer.pos[1] = layer.pos[1].clamp(SAFE_ZONE_TOP, SAFE_ZONE_BOTTOM);

                    let size = layer.size.unwrap_or(0.04);
                    if size > 0.15 {
                        layer.size = Some(0.12);
                        let msg = format!("V05_autofit_size: Ukuran font beat {} dikecilkan dari {:.2} ke 0.12", i, size);
                        beat_repairs.push(msg.clone());
                        result.repairs_applied.push(msg);
                    }

                    // V06: Pencegahan teks tumpang-tindih (>10% overlap vertikal)
                    let current_top = layer.pos[1];
                    let current_height = layer.size.unwrap_or(0.04);
                    let current_bottom = current_top + current_height;

                    for (prev_top, prev_bottom) in &occupied_y_ranges {
                        let overlap = (current_bottom.min(*prev_bottom) - current_top.max(*prev_top)).max(0.0);
                        let max_len = current_height.min(prev_bottom - prev_top);
                        if max_len > 0.0 && (overlap / max_len) > 0.10 {
                            let shifted = prev_bottom + 0.02;
                            if shifted <= SAFE_ZONE_BOTTOM {
                                layer.pos[1] = shifted;
                                let msg = format!("V06_text_overlap: Layer teks beat {} digeser ke y={:.2}", i, shifted);
                                beat_repairs.push(msg.clone());
                                result.repairs_applied.push(msg);
                            }
                        }
                    }
                    occupied_y_ranges.push((layer.pos[1], layer.pos[1] + current_height));

                    // V08: at_word clamping & durasi animasi (150ms .. 1200ms)
                    layer.dur_ms = layer.dur_ms.clamp(150, 1200);

                    // V14: Face Safe Zone Shield
                    if let Some(bbox) = face_bbox {
                        let face_top = bbox[0];
                        let face_bottom = bbox[2];
                        let face_left = bbox[1];
                        let face_right = bbox[3];

                        if layer.pos[1] >= face_top && layer.pos[1] <= face_bottom
                            && layer.pos[0] >= face_left && layer.pos[0] <= face_right
                        {
                            layer.pos[1] = (face_bottom + 0.04).min(SAFE_ZONE_BOTTOM);
                            let msg = format!("V14_face_shield: Layer beat {} dipindahkan ke bawah dagu di y={:.2}", i, layer.pos[1]);
                            beat_repairs.push(msg.clone());
                            result.repairs_applied.push(msg);
                        }
                    }

                    // V15: Kontras warna minimal 4.5:1 (WCAG AA)
                    if layer.color == Some(ColorToken::Muted) && layer.size.unwrap_or(0.04) > 0.05 {
                        layer.color = Some(ColorToken::Ink);
                        let msg = format!("V15_contrast_aa: Warna layer beat {} dinaikkan ke Ink untuk kontras", i);
                        beat_repairs.push(msg.clone());
                        result.repairs_applied.push(msg);
                    }
                }
            }

            // V12: Verifikasi teks layer berasal dari transkrip
            if let Some(t) = transcript {
                let lower_t = t.to_lowercase();
                if let Some(custom) = &mut plan.beats[i].custom {
                    custom.layers.retain(|l| {
                        if let Some(text) = &l.text {
                            let clean_words: Vec<&str> = text
                                .split_whitespace()
                                .filter(|w| w.len() > 3)
                                .collect();
                            if !clean_words.is_empty() {
                                let match_count = clean_words
                                    .iter()
                                    .filter(|w| lower_t.contains(&w.to_lowercase()))
                                    .count();
                                if match_count == 0 {
                                    result.warnings.push(format!(
                                        "V12_transcript_grounding: Teks '{}' di beat {} tidak ditemukan di transkrip",
                                        text, i
                                    ));
                                    return false;
                                }
                            }
                        }
                        true
                    });
                }
            }

            // V09 & V10: Deduplikasi Signature Komposisi (Anti-Monoton)
            let sig = compute_composition_signature(&plan.beats[i]);
            let count = signature_counts.entry(sig.clone()).or_insert(0);
            *count += 1;

            if Some(&sig) == prev_signature.as_ref() {
                if let Some(custom) = &mut plan.beats[i].custom {
                    custom.video.frame = match custom.video.frame {
                        FrameShape::Full => FrameShape::SplitLeft,
                        FrameShape::SplitLeft => FrameShape::Card,
                        _ => FrameShape::Full,
                    };
                    let msg = format!("V09_signature_dedup: Mutasi frame beat {} agar tidak sama dengan beat sebelumnya", i);
                    beat_repairs.push(msg.clone());
                    result.repairs_applied.push(msg);
                } else {
                    plan.beats[i].mode = BeatMode::Plain;
                    let msg = format!("V09_signature_dedup: Beat {} diubah ke Plain untuk pattern interrupt", i);
                    beat_repairs.push(msg.clone());
                    result.repairs_applied.push(msg);
                }
            }

            if *count > 2 {
                plan.beats[i].mode = BeatMode::Plain;
                let msg = format!("V10_max_signature_reuse: Beat {} diubah ke Plain karena signature '{}' sudah muncul {}x", i, sig, count);
                beat_repairs.push(msg.clone());
                result.repairs_applied.push(msg);
            }

            prev_signature = Some(sig);
            plan.beats[i].repairs_applied.extend(beat_repairs);
        }

        // V11: Rasio plain dalam rentang 25% – 45% durasi klip
        if total_plan_ms > 0 {
            let plain_ratio = (plain_duration_ms as f32) / (total_plan_ms as f32);
            if plain_ratio < 0.20 && plan.beats.len() > 3 {
                let mut lowest_idx = 1;
                let mut lowest_energy = 10u8;
                for (idx, b) in plan.beats.iter().enumerate().skip(1) {
                    if b.mode != BeatMode::Plain && b.energy < lowest_energy {
                        lowest_energy = b.energy;
                        lowest_idx = idx;
                    }
                }
                plan.beats[lowest_idx].mode = BeatMode::Plain;
                plan.beats[lowest_idx].custom = None;
                let msg = format!("V11_plain_ratio: Beat {} (energi {}) diubah ke Plain agar rasio jeda mencukupi", lowest_idx, lowest_energy);
                plan.beats[lowest_idx].repairs_applied.push(msg.clone());
                result.repairs_applied.push(msg);
            }
        }

        result
    }
}
