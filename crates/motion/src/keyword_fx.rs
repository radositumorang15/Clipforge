//! Auto-attach SFX + ikon hero berdasarkan kata yang diucapkan.
//! Meniru edit AE/Premiere padat: setiap kata kunci punya foley + aset visual.

use crate::resolve::WordTimestamp;
use crate::spec::{
    CompositionFamily, ChoreographyItem, MotionBeat, SemanticMotionPlan, SfxCue, TransitionSpec,
};

#[derive(Debug, Clone, Copy)]
struct KeywordFx {
    keys: &'static [&'static str],
    sfx: &'static str,
    icon: &'static str,
    /// Paksa family IconHeroZoom (transisi aset penuh seperti jam / chart).
    force_hero: bool,
    priority: u8,
}

const RULES: &[KeywordFx] = &[
    KeywordFx {
        keys: &["jam", "waktu", "menit", "detik", "tahun", "bulan", "hari", "umur", "deadline", "time", "clock", "hour"],
        sfx: "clock_tick_fast",
        icon: "clock_time",
        force_hero: true,
        priority: 100,
    },
    KeywordFx {
        keys: &["uang", "duit", "modal", "cuan", "profit", "gaji", "rupiah", "dollar", "cash", "harga", "aset", "investasi", "saham"],
        sfx: "ding_success",
        icon: "money_stack",
        force_hero: true,
        priority: 95,
    },
    KeywordFx {
        keys: &["naik", "tumbuh", "growth", "bullish", "rally", "breakout", "melonjak"],
        sfx: "whoosh_soft",
        icon: "chart_growth",
        force_hero: true,
        priority: 90,
    },
    KeywordFx {
        keys: &["turun", "anjlok", "rugi", "loss", "bearish", "crash", "krisis", "bangkrut"],
        sfx: "whoosh_soft",
        icon: "chart_drop",
        force_hero: true,
        priority: 90,
    },
    KeywordFx {
        keys: &["persen", "%", "angka", "data", "statistik", "riset", "temuan", "summary", "laporan"],
        sfx: "keyboard_type",
        icon: "chart_growth",
        force_hero: false,
        priority: 80,
    },
    KeywordFx {
        keys: &["penting", "kunci", "rahasia", "wajib", "harus", "jangan", "salah", "benar", "fakta"],
        sfx: "pop_bubble",
        icon: "check_verified",
        force_hero: false,
        priority: 75,
    },
    KeywordFx {
        keys: &["bahaya", "risiko", "resiko", "warning", "awas", "hati"],
        sfx: "film_burn",
        icon: "warning_alert",
        force_hero: false,
        priority: 78,
    },
    KeywordFx {
        keys: &["ide", "solusi", "inovasi", "mindset", "strategi"],
        sfx: "pop_bubble",
        icon: "lightbulb_idea",
        force_hero: false,
        priority: 70,
    },
    KeywordFx {
        keys: &["kerja", "bisnis", "usaha", "karir", "deal", "partner"],
        sfx: "paper_slide",
        icon: "deal_handshake",
        force_hero: false,
        priority: 65,
    },
];

fn match_rule(word: &str) -> Option<&'static KeywordFx> {
    let lower = word.to_lowercase();
    let mut best: Option<&'static KeywordFx> = None;
    for rule in RULES {
        if rule.keys.iter().any(|k| lower.contains(k)) {
            best = Some(match best {
                Some(cur) if cur.priority >= rule.priority => cur,
                _ => rule,
            });
        }
    }
    best
}

/// Tempel SFX (+ opsional ikon bawaan) ke beat berdasarkan kata transkrip.
/// `sfx_only=true` (template asset_slots): hanya foley; visual dibiarkan slot kosong untuk user.
pub fn attach_keyword_fx(
    plan: &mut SemanticMotionPlan,
    words: &[WordTimestamp],
    max_sfx: usize,
) -> usize {
    attach_keyword_fx_opts(plan, words, max_sfx, false)
}

pub fn attach_keyword_fx_opts(
    plan: &mut SemanticMotionPlan,
    words: &[WordTimestamp],
    max_sfx: usize,
    sfx_only: bool,
) -> usize {
    if words.is_empty() || max_sfx == 0 {
        return 0;
    }
    let mut attached = 0usize;
    let mut used_global: Vec<u32> = Vec::new();

    for beat in plan.beats.iter_mut() {
        if attached >= max_sfx {
            break;
        }
        if crate::pacing::is_breather(beat) {
            continue;
        }

        let (best_idx, rule) = best_keyword_in_beat(beat, words, &used_global);
        let Some(rule) = rule else { continue };
        let Some(wi) = best_idx else { continue };

        // SFX sinkron kata
        if beat.sfx.is_none() {
            beat.sfx = Some(SfxCue {
                id: rule.sfx.to_string(),
                at_word: wi,
            });
            used_global.push(wi);
            attached += 1;
        }

        if sfx_only {
            // Slot visual dikosongkan — user generate aset; hanya punch kamera. Suara sudah
            // dari SFX kata di atas, jadi transisi tidak ditambah whoosh (hindari dobel).
            if rule.force_hero && beat.enter_transition.is_none() {
                beat.enter_transition = Some(TransitionSpec {
                    transition_type: "ZOOM_IN_BOUNCE".into(),
                    duration: 0.28,
                    sfx: None,
                });
            }
            continue;
        }

        // Transisi aset bawaan (jam / chart ikon ClipForge)
        if rule.force_hero {
            let should_force = beat.family != Some(CompositionFamily::IconHeroZoom)
                && beat.family != Some(CompositionFamily::DuotoneFlashHit);
            if should_force {
                beat.family = Some(CompositionFamily::IconHeroZoom);
                if beat.enter_transition.is_none() {
                    beat.enter_transition = Some(TransitionSpec {
                        transition_type: "ZOOM_IN_BOUNCE".into(),
                        duration: 0.28,
                        sfx: Some("whoosh_soft".into()),
                    });
                }
            }
            if beat.micro_items.is_empty() {
                let label = words
                    .get(wi as usize)
                    .map(|w| w.word.trim().to_uppercase())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| rule.icon.to_uppercase());
                let appear = (words
                    .get(wi as usize)
                    .map(|w| w.start_ms)
                    .unwrap_or(beat.start_ms) as f32)
                    / 1000.0;
                beat.micro_items.push(ChoreographyItem {
                    id: format!("kw_{}", rule.icon),
                    label,
                    icon: rule.icon.to_string(),
                    appear_t: appear,
                    sfx: Some(rule.sfx.to_string()),
                    badge: None,
                });
            }
        } else if beat.micro_items.is_empty()
            && matches!(
                beat.family,
                Some(
                    CompositionFamily::InterludeIconRow
                        | CompositionFamily::BadgePills
                        | CompositionFamily::IconHeroZoom
                )
            )
        {
            let label = words
                .get(wi as usize)
                .map(|w| w.word.trim().to_uppercase())
                .unwrap_or_default();
            if !label.is_empty() {
                beat.micro_items.push(ChoreographyItem {
                    id: format!("kw_{}", rule.icon),
                    label,
                    icon: rule.icon.to_string(),
                    appear_t: beat.start_ms as f32 / 1000.0 + 0.2,
                    sfx: Some("pop_bubble".into()),
                    badge: None,
                });
            }
        }
    }

    attached
}

/// Jarak minimum antar whoosh di template AE (ms). Referensi Timothy/Raymond: aksen pendek
/// (tick/klik) yang rapat, whoosh panjang hampir tidak ada.
pub const AE_WHOOSH_MIN_GAP_MS: u32 = 4500;

/// Poles AE siluet: transisi visual di cut, whoosh jarang, tick halus — mirip Timothy/Raymond
/// (dialog forward). Dipanggil setelah `apply_to_plan` untuk template `asset_slots`.
pub fn polish_ae_punch(plan: &mut SemanticMotionPlan, words: &[WordTimestamp]) -> usize {
    let mut n = 0usize;
    let stop = [
        "yang", "dan", "atau", "ini", "itu", "di", "ke", "dari", "untuk", "dengan", "pada", "yang",
        "the", "and", "a", "to", "of", "in", "is", "it", "on", "for", "you", "we", "i",
    ];

    let mut cuts = 0usize;
    for beat in plan.beats.iter_mut() {
        let is_hit = beat.repairs_applied.iter().any(|r| r == "style_hit");
        let is_cut = beat.repairs_applied.iter().any(|r| r == "style_camera_cut");
        if is_hit {
            if beat.enter_transition.is_none() {
                beat.enter_transition = Some(TransitionSpec {
                    transition_type: "DUOTONE_HIT".into(),
                    duration: 0.18,
                    sfx: Some("whoosh_soft".into()),
                });
                n += 1;
            }
            continue;
        }
        if (is_cut || beat.enter_transition.is_none()) && beat.enter_transition.is_none() {
            // Zoom lembut saja. FLASH_BLUR dipasang di `apply_to_plan` (flash_blur_moments).
            let sfx = (cuts % 3 == 0).then(|| "whoosh_soft".to_string());
            beat.enter_transition = Some(TransitionSpec {
                transition_type: "ZOOM_IN_BOUNCE".into(),
                duration: 0.18,
                sfx,
            });
            cuts += 1;
            n += 1;
        }
    }

    // Aksen halus pada kata konten (~tiap 6 kata), max 6: tick pendek, bukan whoosh.
    let mut since = 0i32;
    let mut pops = 0usize;
    for (i, w) in words.iter().enumerate() {
        let clean: String = w
            .word
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
            .to_lowercase();
        if clean.chars().count() < 4 || stop.contains(&clean.as_str()) {
            continue;
        }
        since += 1;
        if since < 6 {
            continue;
        }
        since = 0;
        let Some(beat) = plan
            .beats
            .iter_mut()
            .find(|b| w.start_ms >= b.start_ms && w.start_ms < b.end_ms)
        else {
            continue;
        };
        if beat.sfx.is_some() {
            continue;
        }
        let t = (w.start_ms.saturating_sub(beat.start_ms) as f32) / 1000.0;
        if beat.camera_keyframes.iter().any(|k| (k.t - t).abs() < 0.12) {
            continue;
        }
        beat.camera_keyframes.push(crate::spec::CameraKeyframe {
            t,
            zoom: 1.0,
            sfx: Some("mouse_click".into()),
            ..Default::default()
        });
        pops += 1;
        n += 1;
        if pops >= 6 {
            break;
        }
        let _ = i;
    }
    thin_whooshes(plan, words, AE_WHOOSH_MIN_GAP_MS);
    n
}

fn is_whoosh(id: &str) -> bool {
    let s = id.to_lowercase();
    s.contains("whoosh") || s.contains("swoosh") || s.contains("riser") || s.contains("transition")
}

/// Buang whoosh yang jaraknya < `min_gap_ms` dari whoosh sebelumnya (semua sumber: transisi,
/// SFX beat, keyframe kamera, item, anotasi). Mengembalikan jumlah yang dibuang.
pub fn thin_whooshes(plan: &mut SemanticMotionPlan, words: &[WordTimestamp], min_gap_ms: u32) -> usize {
    #[derive(Clone, Copy)]
    enum Loc {
        Enter(usize),
        Beat(usize),
        Cam(usize, usize),
        Item(usize, usize),
        Ann(usize, usize),
    }
    let mut found: Vec<(u32, Loc)> = Vec::new();
    for (bi, b) in plan.beats.iter().enumerate() {
        if b.enter_transition.as_ref().and_then(|t| t.sfx.as_deref()).is_some_and(is_whoosh) {
            found.push((b.start_ms, Loc::Enter(bi)));
        }
        if let Some(c) = b.sfx.as_ref().filter(|c| is_whoosh(&c.id)) {
            let at = words
                .get(c.at_word as usize)
                .filter(|_| c.at_word > 0)
                .map(|w| w.start_ms)
                .unwrap_or(b.start_ms);
            found.push((at, Loc::Beat(bi)));
        }
        for (k, kf) in b.camera_keyframes.iter().enumerate() {
            if kf.sfx.as_deref().is_some_and(is_whoosh) {
                found.push((b.start_ms + (kf.t.max(0.0) * 1000.0) as u32, Loc::Cam(bi, k)));
            }
        }
        for (k, it) in b.micro_items.iter().enumerate() {
            if it.sfx.as_deref().is_some_and(is_whoosh) {
                found.push(((it.appear_t.max(0.0) * 1000.0) as u32, Loc::Item(bi, k)));
            }
        }
        for (k, an) in b.annotations.iter().enumerate() {
            if an.sfx.as_deref().is_some_and(is_whoosh) {
                found.push(((an.appear_t.max(0.0) * 1000.0) as u32, Loc::Ann(bi, k)));
            }
        }
    }
    found.sort_by_key(|(t, _)| *t);
    let mut last: Option<u32> = None;
    let mut removed = 0usize;
    for (t, loc) in found {
        if last.is_some_and(|l| t < l + min_gap_ms) {
            let b = &mut plan.beats[match loc {
                Loc::Enter(b) | Loc::Beat(b) | Loc::Cam(b, _) | Loc::Item(b, _) | Loc::Ann(b, _) => b,
            }];
            match loc {
                Loc::Enter(_) => {
                    if let Some(tr) = b.enter_transition.as_mut() {
                        tr.sfx = None;
                    }
                }
                Loc::Beat(_) => b.sfx = None,
                Loc::Cam(_, k) => b.camera_keyframes[k].sfx = None,
                Loc::Item(_, k) => b.micro_items[k].sfx = None,
                Loc::Ann(_, k) => b.annotations[k].sfx = None,
            }
            removed += 1;
        } else {
            last = Some(t);
        }
    }
    removed
}

fn best_keyword_in_beat(
    beat: &MotionBeat,
    words: &[WordTimestamp],
    used: &[u32],
) -> (Option<u32>, Option<&'static KeywordFx>) {
    let mut best: Option<(u32, &'static KeywordFx)> = None;
    for (i, w) in words.iter().enumerate() {
        let wi = i as u32;
        if used.contains(&wi) {
            continue;
        }
        // Prefer word index range; fallback to ms overlap
        let in_range = if beat.end_word > beat.start_word {
            wi >= beat.start_word && wi <= beat.end_word
        } else {
            w.start_ms >= beat.start_ms.saturating_sub(40) && w.start_ms < beat.end_ms
        };
        if !in_range {
            continue;
        }
        let Some(rule) = match_rule(&w.word) else { continue };
        best = Some(match best {
            Some((bi, br)) if br.priority >= rule.priority => (bi, br),
            _ => (wi, rule),
        });
    }
    match best {
        Some((i, r)) => (Some(i), Some(r)),
        None => (None, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::MotionBeat;

    fn word(w: &str, ms: u32) -> WordTimestamp {
        WordTimestamp {
            word: w.into(),
            start_ms: ms,
            end_ms: ms + 300,
        }
    }

    #[test]
    fn clock_word_gets_tick_sfx_and_hero() {
        let words = vec![
            word("dalam", 0),
            word("waktu", 400),
            word("tiga", 800),
            word("jam", 1200),
        ];
        let mut plan = SemanticMotionPlan {
            beats: vec![MotionBeat {
                beat_id: "b1".into(),
                start_ms: 0,
                end_ms: 2000,
                start_word: 0,
                end_word: 3,
                family: Some(CompositionFamily::PortraitBrollDuotone),
                ..Default::default()
            }],
            ..Default::default()
        };
        let n = attach_keyword_fx(&mut plan, &words, 8);
        assert!(n >= 1);
        let beat = &plan.beats[0];
        assert_eq!(beat.sfx.as_ref().unwrap().id, "clock_tick_fast");
        assert_eq!(beat.family, Some(CompositionFamily::IconHeroZoom));
        assert!(beat.micro_items.iter().any(|m| m.icon == "clock_time"));
    }

    #[test]
    fn ae_polish_adds_whoosh_and_pops() {
        let words = vec![
            word("harga", 0),
            word("saham", 400),
            word("naik", 800),
            word("karena", 1200),
            word("banyak", 1600),
            word("orang", 2000),
            word("beli", 2400),
            word("aset", 2800),
        ];
        let mut plan = SemanticMotionPlan {
            beats: vec![
                MotionBeat {
                    beat_id: "cut_001".into(),
                    start_ms: 0,
                    end_ms: 1600,
                    repairs_applied: vec!["style_camera_cut".into()],
                    ..Default::default()
                },
                MotionBeat {
                    beat_id: "hit_01".into(),
                    start_ms: 1600,
                    end_ms: 3200,
                    repairs_applied: vec!["style_hit".into()],
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let n = polish_ae_punch(&mut plan, &words);
        assert!(n >= 2, "n={n}");
        assert!(plan.beats[0].enter_transition.is_some());
        assert_eq!(
            plan.beats[0].enter_transition.as_ref().unwrap().sfx.as_deref(),
            Some("whoosh_soft")
        );
        assert!(plan.beats[1].sfx.is_some() || plan.beats[1].enter_transition.is_some());
        assert!(plan.beats.iter().any(|b| !b.camera_keyframes.is_empty()));
    }

    #[test]
    fn ae_polish_keeps_whooshes_sparse() {
        let words: Vec<WordTimestamp> = (0..60)
            .map(|i| word(if i % 2 == 0 { "investasi" } else { "keuntungan" }, i * 500))
            .collect();
        let beats = (0..15)
            .map(|i| MotionBeat {
                beat_id: format!("cut_{i}"),
                start_ms: i * 2000,
                end_ms: (i + 1) * 2000,
                repairs_applied: vec!["style_camera_cut".into()],
                ..Default::default()
            })
            .collect();
        let mut plan = SemanticMotionPlan { beats, ..Default::default() };
        polish_ae_punch(&mut plan, &words);
        let mut times: Vec<u32> = Vec::new();
        for b in &plan.beats {
            if b.enter_transition.as_ref().and_then(|t| t.sfx.as_deref()).is_some_and(is_whoosh) {
                times.push(b.start_ms);
            }
            for kf in &b.camera_keyframes {
                assert!(!kf.sfx.as_deref().is_some_and(is_whoosh), "aksen kata bukan whoosh");
            }
        }
        assert!(plan.beats.iter().all(|b| b.enter_transition.is_some()), "transisi visual tetap");
        assert!(times.len() <= 30_000 / AE_WHOOSH_MIN_GAP_MS as usize + 1, "whoosh {times:?}");
        assert!(times.windows(2).all(|w| w[1] - w[0] >= AE_WHOOSH_MIN_GAP_MS), "{times:?}");
    }

    #[test]
    fn money_word_gets_ding() {
        let words = vec![word("cari", 0), word("cuan", 500)];
        let mut plan = SemanticMotionPlan {
            beats: vec![MotionBeat {
                beat_id: "b1".into(),
                start_ms: 0,
                end_ms: 1200,
                start_word: 0,
                end_word: 1,
                ..Default::default()
            }],
            ..Default::default()
        };
        attach_keyword_fx(&mut plan, &words, 4);
        assert_eq!(
            plan.beats[0].sfx.as_ref().map(|s| s.id.as_str()),
            Some("ding_success")
        );
    }
}
