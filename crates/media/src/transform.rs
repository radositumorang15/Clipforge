use crate::motion_scene::{ImageEl, MotionScene};
use clipforge_motion::resolve::{ResolvedBeat, ResolvedMotionPlan};
use clipforge_motion::spec::{AnimIn, Ease};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const MAX_TILT_DEG: f64 = 3.0;
/// Margin ekstra saat ada rotasi agar sudut frame tidak memperlihatkan area hitam.
const TILT_MARGIN: f64 = 1.10;

/// Satu sampel posisi wajah (dinormalisasi 0..1 terhadap frame sumber), `t` relatif awal klip.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct FaceSample {
    pub t: f64,
    pub cx: f64,
    pub cy: f64,
    #[serde(default)]
    pub w: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct FaceTrack {
    pub samples: Vec<FaceSample>,
    /// Wajah kedua (pembicara lain) bila terdeteksi; dipakai untuk split-screen.
    #[serde(default)]
    pub second: Vec<FaceSample>,
    /// Timestamp (detik relatif klip) pergantian kamera visual (HSV histogram cut dari sidecar).
    #[serde(default)]
    pub shot_cuts: Vec<f64>,
}

/// Median posisi wajah (cx, cy, w).
fn face_median(samples: &[FaceSample]) -> Option<(f64, f64, f64)> {
    if samples.is_empty() {
        return None;
    }
    let med = |mut v: Vec<f64>| {
        v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        v[v.len() / 2]
    };
    Some((
        med(samples.iter().map(|s| s.cx).collect()),
        med(samples.iter().map(|s| s.cy).collect()),
        med(samples.iter().map(|s| s.w).collect()),
    ))
}

/// Jarak horizontal minimum antar dua kelompok deteksi agar dianggap dua orang berbeda.
const SPLIT_MIN_GAP: f64 = 0.18;
/// Tiap orang harus terdeteksi di setidaknya fraksi ini dari waktu sampel dalam rentang split.
const SPLIT_MIN_PRESENCE: f64 = 0.5;

impl FaceTrack {
    /// Timestamp (detik) pergantian pembicara / sudut kamera asli untuk flash-blur.
    /// Memfilter false-cut pada 1 pembicara yang sama (tangan melambai / condong) dan
    /// menjaga jarak minimum `>= 3.2s` antar flash agar ritme tenang seperti referensi ssstik.
    pub fn camera_cut_times(&self) -> Vec<f64> {
        let mut sorted: Vec<&FaceSample> = self
            .samples
            .iter()
            .filter(|s| s.t.is_finite() && s.w >= 0.025)
            .collect();
        sorted.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));

        let med_in = |a: f64, b: f64| -> Option<(f64, f64)> {
            let mut xs: Vec<f64> = Vec::new();
            let mut ws: Vec<f64> = Vec::new();
            for s in &sorted {
                if s.t >= a && s.t <= b {
                    xs.push(s.cx);
                    ws.push(s.w);
                }
            }
            if xs.is_empty() {
                return None;
            }
            xs.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
            ws.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
            Some((xs[xs.len() / 2], ws[ws.len() / 2]))
        };

        let mut cuts = Vec::new();
        if !self.shot_cuts.is_empty() {
            let mut raw: Vec<f64> = self
                .shot_cuts
                .iter()
                .copied()
                .filter(|t| t.is_finite() && *t > 0.8)
                .collect();
            raw.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            for t in raw {
                // Cek sebelum vs sesudah cut: bila wajah tetap di posisi & ukuran yang sama,
                // itu 1 pembicara yang sama (bukan pergantian pembicara) -> jangan flash.
                let mut same_speaker_angle = false;
                let mut same_speaker_scale_only = false;
                if let (Some((cx0, w0)), Some((cx1, w1))) = (med_in(t - 1.1, t - 0.1), med_in(t + 0.1, t + 1.1)) {
                    let dcx = (cx1 - cx0).abs();
                    let dw = (w1 - w0).abs();
                    if dcx < 0.12 && dw < 0.05 {
                        same_speaker_angle = true;
                    } else if dcx < 0.08 {
                        // Wide <-> close-up pembicara yang sama: jangan terlalu sering di-flash
                        same_speaker_scale_only = true;
                    }
                }
                if same_speaker_angle {
                    continue;
                }
                let min_gap = if same_speaker_scale_only { 6.0 } else { 3.0 };
                if cuts.last().is_none_or(|&prev| t - prev >= min_gap) {
                    cuts.push(t);
                }
            }
        }
        // Sinyal kedua (universal untuk multi-cam maupun wide-shot 1 kamera):
        // buang glitch 1-frame terisolasi, lalu tangkap pergantian pembicara aktif nyata
        // (dx >= 0.22, jeda <= 4.5s) yang belum tercakup oleh visual `shot_cuts`.
        let mut clean: Vec<&FaceSample> = Vec::with_capacity(sorted.len());
        for i in 0..sorted.len() {
            if i > 0 && i + 1 < sorted.len() {
                let prev = sorted[i - 1];
                let curr = sorted[i];
                let next = sorted[i + 1];
                let jump_in = (curr.cx - prev.cx).abs() >= 0.20;
                let jump_back = (next.cx - curr.cx).abs() >= 0.20 && (next.cx - prev.cx).abs() < 0.14;
                if jump_in && jump_back && (next.t - prev.t) <= 1.2 {
                    continue;
                }
            }
            clean.push(sorted[i]);
        }
        for w in clean.windows(2) {
            let dx = (w[1].cx - w[0].cx).abs();
            let dt = w[1].t - w[0].t;
            if dt <= 4.5 && dx >= 0.22 {
                let cut_t = if dt > 1.0 {
                    (w[1].t - 0.15).max(w[0].t + 0.1)
                } else {
                    (w[0].t + w[1].t) * 0.5
                };
                if cut_t > 0.8 && cuts.iter().all(|&prev| (cut_t - prev).abs() >= 3.0) {
                    cuts.push(cut_t);
                }
            }
        }
        cuts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        cuts
    }

    /// Timestamp (detik) **pergantian pembicara aktif yang nyata** (bukan jitter 1–3 frame
    /// saat co-host tersenyum/mengangguk di frame yang sama, dan bukan timer random).
    ///
    /// Dipakai oleh efek `flash_yellow` (Malaka Editorial Card):
    /// 1. Visual `shot_cuts` yang benar-benar mengubah posisi pembicara (`|dcx| >= 0.14`) atau
    ///    framing nyata (`|dw| >= 0.05`) dan bertahan `>= 1.4s` sesudah cut.
    /// 2. Pergantian pembicara aktif berkelanjutan pada rolling median 7-sampel (~2.1s):
    ///    setiap pembicara harus bertahan minimal `1.6s` sebelum dan sesudah transisi (`|dcx| >= 0.22`
    ///    atau `|dw| >= 0.055`), lalu timestamp disnap tepat ke frame pergantian sampel mentah.
    /// 3. Jarak minimum antar flash `>= 3.2s` agar ritme bersih & sinematik.
    pub fn speaker_change_times(&self) -> Vec<f64> {
        let mut sorted: Vec<&FaceSample> = self
            .samples
            .iter()
            .filter(|s| s.t.is_finite() && s.w >= 0.025)
            .collect();
        sorted.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));
        if sorted.len() < 4 {
            return Vec::new();
        }

        let end_t = sorted.last().map(|s| s.t).unwrap_or(0.0);
        let mut second_sorted: Vec<&FaceSample> = self
            .second
            .iter()
            .filter(|s| s.t.is_finite() && s.w >= 0.025)
            .collect();
        second_sorted.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));

        let old_face_still_in_frame = |t: f64, cx0: f64| -> bool {
            second_sorted
                .iter()
                .filter(|s| s.t >= t && s.t <= t + 2.0 && (s.cx - cx0).abs() < 0.16)
                .count()
                >= 2
        };

        let med_in = |a: f64, b: f64| -> Option<(f64, f64, usize)> {
            let mut xs = Vec::new();
            let mut ws = Vec::new();
            for s in &sorted {
                if s.t >= a && s.t <= b {
                    xs.push(s.cx);
                    ws.push(s.w);
                }
            }
            let n = xs.len();
            if n < 2 {
                return None;
            }
            xs.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
            ws.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
            Some((xs[n / 2], ws[n / 2], n))
        };

        let mut shot_cuts: Vec<f64> = self
            .shot_cuts
            .iter()
            .copied()
            .filter(|t| t.is_finite() && *t > 1.0 && end_t - *t >= 2.0)
            .collect();
        shot_cuts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

        let mut cuts: Vec<f64> = Vec::new();

        // 1. Visual `shot_cuts` terverifikasi: posisi atau skala pembicara benar-benar berubah & bertahan.
        for &t in &shot_cuts {
            if let (Some((cx0, w0, _)), Some((cx1, w1, _))) =
                (med_in(t - 1.8, t - 0.15), med_in(t + 0.15, t + 1.8))
            {
                let dcx = (cx1 - cx0).abs();
                let dw = (w1 - w0).abs();
                if (dcx >= 0.14 || dw >= 0.05) && cuts.last().is_none_or(|&prev| t - prev >= 3.2) {
                    cuts.push(t);
                }
            }
        }

        // 2. Rolling median 7-sampel + cek simetris anti ping-pong co-host:
        //    Bila kamera tidak cut (`!near_shot`) dan wajah pembicara lama masih ada di `second`
        //    (same 2-person shot), transisi HANYA sah jika kedua sisi stabil penuh (`[t-4.0..t-2.2]`
        //    dan `[t+2.2..t+4.0]` konsisten di dua pembicara berbeda).
        let n = sorted.len();
        let half = 3usize;
        let mut sm_cx = Vec::with_capacity(n);
        let mut sm_w = Vec::with_capacity(n);
        for i in 0..n {
            let lo = i.saturating_sub(half);
            let hi = (i + half + 1).min(n);
            let mut xs: Vec<f64> = sorted[lo..hi].iter().map(|s| s.cx).collect();
            let mut ws: Vec<f64> = sorted[lo..hi].iter().map(|s| s.w).collect();
            xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            ws.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            sm_cx.push(xs[xs.len() / 2]);
            sm_w.push(ws[ws.len() / 2]);
        }

        let mut i = 1usize;
        while i < n {
            let dcx = (sm_cx[i] - sm_cx[i - 1]).abs();
            let dw = (sm_w[i] - sm_w[i - 1]).abs();
            if dcx >= 0.22 || dw >= 0.055 {
                let raw_t = sorted[i].t;
                if raw_t > 1.2 && end_t - raw_t >= 2.2 {
                    if let (Some((cx0, w0, _)), Some((cx1, w1, _))) =
                        (med_in(raw_t - 2.0, raw_t - 0.2), med_in(raw_t + 0.2, raw_t + 2.0))
                    {
                        let near_shot = shot_cuts.iter().any(|&sc| (raw_t - sc).abs() <= 1.2);
                        let same_2shot = !near_shot && old_face_still_in_frame(raw_t, cx0);
                        let ok = if same_2shot {
                            match (med_in(raw_t - 4.0, raw_t - 2.2), med_in(raw_t + 2.2, raw_t + 4.0)) {
                                (Some((ce, _, _)), Some((cl, _, _))) => {
                                    (ce - cx0).abs() < 0.14
                                        && (cl - cx1).abs() < 0.14
                                        && (cx1 - cx0).abs() >= 0.18
                                        && (cl - ce).abs() >= 0.18
                                }
                                _ => false,
                            }
                        } else {
                            (cx1 - cx0).abs() >= 0.18 || (w1 - w0).abs() >= 0.05
                        };
                        if ok {
                            let mid_cx = (cx0 + cx1) * 0.5;
                            let mid_w = (w0 + w1) * 0.5;
                            let use_cx = (cx1 - cx0).abs() >= 0.18;
                            let mut cut_t = raw_t;
                            let search_lo = i.saturating_sub(4);
                            let search_hi = (i + 4).min(n);
                            for j in (search_lo + 1)..search_hi {
                                let crossed = if use_cx {
                                    (sorted[j - 1].cx - mid_cx) * (sorted[j].cx - mid_cx) <= 0.0
                                } else {
                                    (sorted[j - 1].w - mid_w) * (sorted[j].w - mid_w) <= 0.0
                                };
                                if crossed {
                                    cut_t = (sorted[j - 1].t + sorted[j].t) * 0.5;
                                    break;
                                }
                            }
                            if cut_t > 1.2
                                && end_t - cut_t >= 2.2
                                && cuts.iter().all(|&prev| (cut_t - prev).abs() >= 3.2)
                            {
                                cuts.push(cut_t);
                            }
                        }
                    }
                }
                while i + 1 < n && sorted[i + 1].t - raw_t < 1.2 {
                    i += 1;
                }
            }
            i += 1;
        }

        cuts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        cuts
    }

    /// Dua wajah (kiri = atas, kanan = bawah) yang sama-sama terlihat sepanjang rentang `[a, b]` detik.
    /// Dihitung per rentang karena klip bisa berganti kamera; urutan `samples`/`second` tidak stabil
    /// (identitas bisa bertukar), jadi semua deteksi dikelompokkan menurut posisi horizontal.
    pub fn two_speakers_in(&self, a: f64, b: f64) -> Option<((f64, f64, f64), (f64, f64, f64))> {
        let mut pool: Vec<FaceSample> = self
            .samples
            .iter()
            .chain(self.second.iter())
            .filter(|s| s.t >= a && s.t <= b)
            .copied()
            .collect();
        let mut times: Vec<i64> = pool.iter().map(|s| (s.t * 1000.0).round() as i64).collect();
        times.sort_unstable();
        times.dedup();
        if times.len() < 3 {
            return None;
        }
        pool.sort_by(|x, y| x.cx.partial_cmp(&y.cx).unwrap_or(std::cmp::Ordering::Equal));
        let (cut, gap) = pool
            .windows(2)
            .enumerate()
            .map(|(i, w)| (i + 1, w[1].cx - w[0].cx))
            .max_by(|x, y| x.1.partial_cmp(&y.1).unwrap_or(std::cmp::Ordering::Equal))?;
        if gap < SPLIT_MIN_GAP {
            return None;
        }
        let (left, right) = pool.split_at(cut);
        let need = (times.len() as f64 * SPLIT_MIN_PRESENCE).ceil() as usize;
        if left.len() < need || right.len() < need {
            return None;
        }
        Some((face_median(left)?, face_median(right)?))
    }

    /// Kembalikan sub-rentang kontinu di dalam `[a, b]` di mana dua pembicara
    /// benar-benar terlihat bersamaan pada timestamp yang sama (bukan lintas cut).
    pub fn wide_two_speaker_spans(
        &self,
        a: f64,
        b: f64,
    ) -> Vec<((f64, f64), ((f64, f64, f64), (f64, f64, f64)))> {
        use std::collections::BTreeMap;

        let mut by_ts: BTreeMap<i64, Vec<FaceSample>> = BTreeMap::new();
        for s in self.samples.iter().chain(self.second.iter()) {
            if s.t >= a && s.t <= b && s.w >= 0.025 {
                let bucket = (s.t * 20.0).round() as i64;
                by_ts.entry(bucket).or_default().push(*s);
            }
        }
        let total_buckets = by_ts.len();
        if total_buckets < 3 {
            return Vec::new();
        }

        let mut all_ts: Vec<f64> = Vec::with_capacity(total_buckets);
        let mut valid_frames: Vec<(f64, FaceSample, FaceSample)> = Vec::new();
        for (_, mut faces) in by_ts {
            all_ts.push(faces[0].t);
            faces.sort_by(|x, y| x.cx.partial_cmp(&y.cx).unwrap_or(std::cmp::Ordering::Equal));
            if faces.len() != 2 {
                continue;
            }
            let (l, r) = (faces[0], faces[1]);
            let dx = r.cx - l.cx;
            let dy = (r.cy - l.cy).abs();
            let size_ratio = l.w.min(r.w) / l.w.max(r.w).max(1e-4);
            // Toleran terhadap pembicara miring/profil (mis. 0.06 vs 0.10 = 0.60), tapi tolak poster/tablet kecil.
            if dx >= 0.22 && dy <= 0.18 && size_ratio >= 0.45 {
                valid_frames.push((l.t, l, r));
            }
        }

        if valid_frames.len() * 100 >= total_buckets * 85 {
            let lefts: Vec<FaceSample> = valid_frames.iter().map(|x| x.1).collect();
            let rights: Vec<FaceSample> = valid_frames.iter().map(|x| x.2).collect();
            if let (Some(ml), Some(mr)) = (face_median(&lefts), face_median(&rights)) {
                return vec![((a, b), (ml, mr))];
            }
        }

        let mut dts: Vec<f64> = valid_frames
            .windows(2)
            .map(|w| (w[1].0 - w[0].0).max(0.01))
            .collect();
        dts.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
        let median_dt = dts.get(dts.len() / 2).copied().unwrap_or(0.36);
        let max_gap = (median_dt * 1.8).clamp(0.45, 1.15);

        let mut out = Vec::new();
        let mut run: Vec<(f64, FaceSample, FaceSample)> = Vec::new();
        let flush = |run: &mut Vec<(f64, FaceSample, FaceSample)>,
                     out: &mut Vec<((f64, f64), ((f64, f64, f64), (f64, f64, f64)))>| {
            if run.len() >= 3 {
                let t0 = run.first().unwrap().0;
                let t1 = run.last().unwrap().0;
                let prev_non = all_ts.iter().rev().find(|&&t| t < t0 - 1e-3).copied();
                let next_non = all_ts.iter().find(|&&t| t > t1 + 1e-3).copied();
                let lead = prev_non.map_or(0.3, |p| ((t0 - p) * 0.5).min(0.4));
                let tail = next_non.map_or(0.3, |n| ((n - t1) * 0.5).min(0.4));
                let s = (t0 - lead).max(a);
                let e = (t1 + tail).min(b);
                if e - s >= 1.0 {
                    let lefts: Vec<FaceSample> = run.iter().map(|x| x.1).collect();
                    let rights: Vec<FaceSample> = run.iter().map(|x| x.2).collect();
                    if let (Some(ml), Some(mr)) = (face_median(&lefts), face_median(&rights)) {
                        out.push(((s, e), (ml, mr)));
                    }
                }
            }
            run.clear();
        };

        for item in valid_frames {
            if let Some(last) = run.last() {
                if item.0 - last.0 > max_gap {
                    flush(&mut run, &mut out);
                }
            }
            run.push(item);
        }
        flush(&mut run, &mut out);
        // Gabungkan span wide-shot yang terputus sesaat (<=0.9s) tanpa pergantian shot_cut
        // agar grid tidak kedip mati-nyala saat 1 frame sempat terhalang tangan/mic.
        let mut merged: Vec<((f64, f64), ((f64, f64, f64), (f64, f64, f64)))> =
            Vec::with_capacity(out.len());
        for item in out {
            let can_merge = merged.last().is_some_and(|prev| {
                let gap = item.0.0 - prev.0.1;
                let same_pair = (item.1.0.0 - prev.1.0.0).abs() < 0.12
                    && (item.1.1.0 - prev.1.1.0).abs() < 0.12;
                let cut_between = self
                    .shot_cuts
                    .iter()
                    .any(|&ct| ct > prev.0.1 && ct < item.0.0);
                gap <= 0.9 && same_pair && !cut_between
            });
            if can_merge {
                let prev = merged.last_mut().unwrap();
                prev.0.1 = prev.0.1.max(item.0.1);
                prev.1.0 = (
                    (prev.1.0.0 + item.1.0.0) * 0.5,
                    (prev.1.0.1 + item.1.0.1) * 0.5,
                    (prev.1.0.2 + item.1.0.2) * 0.5,
                );
                prev.1.1 = (
                    (prev.1.1.0 + item.1.1.0) * 0.5,
                    (prev.1.1.1 + item.1.1.1) * 0.5,
                    (prev.1.1.2 + item.1.1.2) * 0.5,
                );
            } else {
                merged.push(item);
            }
        }
        merged
    }
}

fn ease_of(ease: Ease, u: &str) -> String {
    match ease {
        Ease::Linear => u.to_string(),
        Ease::OutCubic => format!("(1-pow(1-{u}\\,3))"),
        Ease::InCubic => format!("pow({u}\\,3)"),
        Ease::InOutSine => format!("(0.5*(1-cos(PI*{u})))"),
        Ease::OutBack => format!("(1+2.70158*pow({u}-1\\,3)+1.70158*pow({u}-1\\,2))"),
        Ease::OutExpo => format!("(1-pow(2\\,-10*{u}))"),
        Ease::Spring => format!("(1-cos({u}*4.5*PI)*exp(-{u}*5))"),
    }
}

/// Ekspresi FFmpeg per-frame untuk easing f(t) di [0, 1] mulai `t_start` selama `dur_s`.
pub fn build_easing_expr(ease: Ease, t_start: f64, dur_s: f64) -> String {
    let d = dur_s.max(0.05);
    let u = format!("clip((t-{:.3})/{:.3}\\,0\\,1)", t_start, d);
    ease_of(ease, &u)
}

/// Ekspresi faktor zoom S(t) untuk satu beat (scale_from -> scale_to dengan easing).
pub fn build_beat_scale_expr(beat: &ResolvedBeat) -> String {
    let t_start = beat.start_ms as f64 / 1000.0;
    let dur_s = (beat.video_transform.dur_ms as f64 / 1000.0).max(0.1);
    let s_from = beat.video_transform.scale_from;
    let s_to = beat.video_transform.scale_to;
    let ease_expr = build_easing_expr(beat.video_transform.ease, t_start, dur_s);
    format!("({:.3}+({:.3}-{:.3})*{})", s_from, s_to, s_from, ease_expr)
}

/// Ekspresi sudut tilt (radian) untuk satu beat.
pub fn build_beat_rotation_expr(beat: &ResolvedBeat) -> Option<String> {
    if beat.video_transform.tilt_deg.abs() < 0.1 {
        return None;
    }
    let t_start = beat.start_ms as f64 / 1000.0;
    let dur_s = (beat.video_transform.dur_ms as f64 / 1000.0).max(0.1);
    let rad = (beat.video_transform.tilt_deg as f64) * std::f64::consts::PI / 180.0;
    let ease_expr = build_easing_expr(beat.video_transform.ease, t_start, dur_s);
    Some(format!("({:.4}*{})", rad, ease_expr))
}

#[derive(Debug, Clone)]
struct Seg {
    t0: f64,
    t1: f64,
    v0: f64,
    v1: f64,
    ease: Ease,
}

/// Track nilai kamera piecewise: sebelum segmen pertama bernilai `initial`, di antara segmen
/// menahan nilai akhir segmen sebelumnya, di dalam segmen diinterpolasi dengan easing.
#[derive(Debug, Clone)]
struct Track {
    initial: f64,
    segs: Vec<Seg>,
}

impl Track {
    fn new(initial: f64) -> Self {
        Self { initial, segs: Vec::new() }
    }

    fn push(&mut self, t0: f64, t1: f64, v0: f64, v1: f64, ease: Ease) {
        let t0 = t0.max(self.segs.last().map(|s| s.t1).unwrap_or(0.0));
        let t1 = t1.max(t0 + 0.001);
        self.segs.push(Seg { t0, t1, v0, v1, ease });
    }

    fn jump(&mut self, t: f64, v: f64) {
        self.push(t, t + 0.001, v, v, Ease::Linear);
    }

    fn is_constant(&self) -> bool {
        self.segs
            .iter()
            .all(|s| (s.v0 - self.initial).abs() < 1e-4 && (s.v1 - self.initial).abs() < 1e-4)
    }

    fn value_at(&self, t: f64) -> f64 {
        let mut v = self.initial;
        for s in &self.segs {
            if t < s.t0 {
                return v;
            }
            if t < s.t1 {
                let u = ((t - s.t0) / (s.t1 - s.t0)).clamp(0.0, 1.0);
                return s.v0 + (s.v1 - s.v0) * ease_value(s.ease, u);
            }
            v = s.v1;
        }
        v
    }

    fn expr(&self) -> String {
        if self.is_constant() {
            return format!("{:.4}", self.initial);
        }
        let mut pieces: Vec<(f64, String)> = vec![(f64::NEG_INFINITY, format!("{:.4}", self.initial))];
        for s in &self.segs {
            let seg = if (s.v1 - s.v0).abs() < 1e-5 {
                format!("{:.4}", s.v1)
            } else {
                let u = format!("clip((t-{:.3})/{:.3}\\,0\\,1)", s.t0, s.t1 - s.t0);
                format!("({:.4}+({:.4})*{})", s.v0, s.v1 - s.v0, ease_of(s.ease, &u))
            };
            pieces.push((s.t0, seg));
            pieces.push((s.t1, format!("{:.4}", s.v1)));
        }
        piecewise_expr(&pieces)
    }
}

/// Ekspresi piecewise `t`: `pieces[i].1` berlaku mulai `pieces[i].0` (start potongan pertama diabaikan).
/// Disusun sebagai pohon biner seimbang karena parser ekspresi FFmpeg menolak `if()` bersarang
/// lebih dari ~96 tingkat; rantai linear gagal untuk motion plan dengan banyak beat.
fn piecewise_expr(pieces: &[(f64, String)]) -> String {
    match pieces.len() {
        0 => "0".into(),
        1 => pieces[0].1.clone(),
        n => {
            let mid = n / 2;
            format!(
                "if(lt(t\\,{:.3})\\,{}\\,{})",
                pieces[mid].0,
                piecewise_expr(&pieces[..mid]),
                piecewise_expr(&pieces[mid..])
            )
        }
    }
}

pub fn ease_value(ease: Ease, u: f64) -> f64 {
    let u = u.clamp(0.0, 1.0);
    match ease {
        Ease::Linear => u,
        Ease::OutCubic => 1.0 - (1.0 - u).powi(3),
        Ease::InCubic => u.powi(3),
        Ease::InOutSine => 0.5 * (1.0 - (std::f64::consts::PI * u).cos()),
        Ease::OutBack => 1.0 + 2.70158 * (u - 1.0).powi(3) + 1.70158 * (u - 1.0).powi(2),
        Ease::OutExpo => 1.0 - 2f64.powf(-10.0 * u),
        Ease::Spring => 1.0 - (u * 4.5 * std::f64::consts::PI).cos() * (-u * 5.0).exp(),
    }
}

/// Jalur kamera virtual lengkap untuk satu klip.
#[derive(Debug, Clone)]
pub struct CameraPath {
    zoom: Track,
    focus_x: Track,
    focus_y: Track,
    tilt: Track,
    zoom_bumps: Vec<(f64, f64, f64)>,
    shakes: Vec<(f64, f64, f64)>,
    base_x: Track,
    base_y: Track,
}

impl CameraPath {
    pub fn has_tilt(&self) -> bool {
        !self.tilt.is_constant() || self.tilt.initial.abs() > 1e-4
    }

    /// Nilai zoom efektif pada waktu t (untuk uji & debug).
    pub fn zoom_at(&self, t: f64) -> f64 {
        let mut z = self.zoom.value_at(t);
        for (t0, d, a) in &self.zoom_bumps {
            if t >= *t0 && t <= t0 + d {
                z *= 1.0 + a * (std::f64::consts::PI * (t - t0) / d).sin();
            }
        }
        z
    }

    fn zoom_expr(&self) -> String {
        let mut e = format!("({})", self.zoom.expr());
        for (t0, d, a) in &self.zoom_bumps {
            e.push_str(&format!(
                "*(1+{:.3}*between(t\\,{:.3}\\,{:.3})*sin(PI*clip((t-{:.3})/{:.3}\\,0\\,1)))",
                a, t0, t0 + d, t0, d
            ));
        }
        e
    }

    fn shake_expr(&self, px_per_amp: f64, freq: f64, phase: f64) -> Option<String> {
        if self.shakes.is_empty() {
            return None;
        }
        let parts: Vec<String> = self
            .shakes
            .iter()
            .map(|(t0, amp, decay)| {
                let a = amp * px_per_amp;
                format!(
                    "{:.2}*exp(-(t-{:.3})/{:.3})*sin(2*PI*{:.1}*(t-{:.3})+{:.2})*between(t\\,{:.3}\\,{:.3})",
                    a, t0, decay, freq, t0, phase, t0, t0 + decay * 4.0
                )
            })
            .collect();
        Some(parts.join("+"))
    }
}

/// Ringkas face track menjadi keyframe fokus ala operator kamera: hanya bergerak bila subjek
/// berpindah melewati deadzone, lalu meluncur halus ke posisi baru.
/// `deadzone` dalam satuan frame sumber; sebaiknya proporsional terhadap jendela crop.
fn face_keyframes(track: &FaceTrack, axis_x: bool, deadzone: f64) -> Vec<(f64, f64)> {
    let mut samples: Vec<(f64, f64)> = track
        .samples
        .iter()
        .filter(|s| s.t.is_finite() && s.cx.is_finite() && s.cy.is_finite() && s.w >= 0.025)
        .map(|s| (s.t.max(0.0), if axis_x { s.cx } else { s.cy }.clamp(0.0, 1.0)))
        .collect();
    if samples.is_empty() {
        samples = track
            .samples
            .iter()
            .filter(|s| s.t.is_finite() && s.cx.is_finite() && s.cy.is_finite())
            .map(|s| (s.t.max(0.0), if axis_x { s.cx } else { s.cy }.clamp(0.0, 1.0)))
            .collect();
    }
    samples.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    if samples.is_empty() {
        return Vec::new();
    }
    // Pecah per batas shot (dari `shot_cuts` visual maupun lompatan wajah >= 0.14)
    // agar median filter 5 sampel tidak melintasi pergantian kamera dan kamera berpindah tepat di frame cut.
    let mut chunks: Vec<(&[(f64, f64)], Option<f64>)> = Vec::new();
    let mut chunk_start = 0usize;
    let mut chunk_cut_t: Option<f64> = None;
    for i in 1..samples.len() {
        let t_prev = samples[i - 1].0;
        let t_curr = samples[i].0;
        let shot_cut_t = track
            .shot_cuts
            .iter()
            .copied()
            .find(|&ct| ct > t_prev && ct <= t_curr + 0.05);
        if shot_cut_t.is_some() || (samples[i].1 - samples[i - 1].1).abs() >= 0.14 {
            chunks.push((&samples[chunk_start..i], chunk_cut_t));
            chunk_start = i;
            chunk_cut_t = shot_cut_t;
        }
    }
    chunks.push((&samples[chunk_start..], chunk_cut_t));

    let mut out: Vec<(f64, f64)> = Vec::new();
    for (c_idx, (chunk, exact_cut)) in chunks.iter().enumerate() {
        if chunk.len() == 1 && c_idx > 0 && c_idx + 1 < chunks.len() {
            // 1 sampel terisolasi di tengah klip = glitch detektor, abaikan.
            continue;
        }
        let smoothed: Vec<(f64, f64)> = chunk
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let lo = i.saturating_sub(2);
                let hi = (i + 3).min(chunk.len());
                let mut win: Vec<f64> = chunk[lo..hi].iter().map(|x| x.1).collect();
                win.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                (s.0, win[win.len() / 2])
            })
            .collect();
        let start_t = if out.is_empty() {
            0.0
        } else if let Some(ct) = *exact_cut {
            // Snap tepat di frame `shot_cut` visual agar perpindahan kamera sinkron 100% dengan cut & flash.
            ct
        } else {
            let prev_t = chunks[c_idx - 1].0.last().map(|x| x.0).unwrap_or(smoothed[0].0);
            if smoothed[0].0 - prev_t > 0.9 {
                // Jangan lompat terlalu cepat di tengah jeda deteksi; pindah dekat munculnya pembicara baru.
                (smoothed[0].0 - 0.12).max(prev_t)
            } else {
                (prev_t + smoothed[0].0) / 2.0
            }
        };
        let mut current = smoothed[0].1;
        out.push((start_t, current));
        let mut pending: Option<(f64, usize)> = None;
        for (i, (t, v)) in smoothed.iter().enumerate().skip(1) {
            if (v - current).abs() > deadzone {
                match pending {
                    Some((pt, pi)) if i - pi >= 1 => {
                        let prev_t = smoothed[pi - 1].0;
                        out.push(((prev_t + pt) / 2.0, *v));
                        current = *v;
                        pending = None;
                    }
                    None => pending = Some((*t, i)),
                    _ => {}
                }
            } else {
                pending = None;
            }
        }
    }
    thin_keyframes(out, 0.55, 96)
}

/// Buang posisi yang hanya bertahan < `min_hold` detik (wajah utama berganti-ganti di wide shot), lalu
/// bila masih > `max` simpan posisi yang paling lama bertahan. Pemangkasan merata bisa membuang
/// perpindahan shot sehingga crop tertinggal di posisi lama berdetik-detik.
fn thin_keyframes(kfs: Vec<(f64, f64)>, min_hold: f64, max: usize) -> Vec<(f64, f64)> {
    let mut held: Vec<(f64, f64)> = Vec::with_capacity(kfs.len());
    for kf in kfs {
        if held.len() > 1 && kf.0 - held[held.len() - 1].0 < min_hold {
            held.pop();
        }
        held.push(kf);
    }
    if held.len() <= max {
        return held;
    }
    let hold = |i: usize| held.get(i + 1).map_or(f64::INFINITY, |n| n.0 - held[i].0);
    let mut order: Vec<usize> = (1..held.len()).collect();
    order.sort_by(|&a, &b| hold(b).partial_cmp(&hold(a)).unwrap_or(std::cmp::Ordering::Equal));
    let mut keep: Vec<usize> = std::iter::once(0).chain(order.into_iter().take(max - 1)).collect();
    keep.sort_unstable();
    keep.into_iter().map(|i| held[i]).collect()
}

/// Pergeseran sejauh ini (satuan track) dianggap pergantian shot di sumber: crop pindah seketika,
/// bukan pan yang menyapu latar kosong.
const HARD_CUT_DELTA: f64 = 0.2;

fn track_from_keyframes(kfs: &[(f64, f64)], initial: f64, move_s: f64) -> Track {
    let mut tr = Track::new(kfs.first().map(|k| k.1).unwrap_or(initial));
    let mut prev = tr.initial;
    for (t, v) in kfs.iter().skip(1) {
        if (v - prev).abs() >= HARD_CUT_DELTA {
            tr.jump(*t, *v);
        } else {
            tr.push((*t - move_s * 0.3).max(0.0), *t + move_s * 0.7, prev, *v, Ease::InOutSine);
        }
        prev = *v;
    }
    tr
}

/// Pan bias schedule: keyframe sudah bertiming (T+0.3 → T+1.6); ease S-curve antar titik.
fn track_from_bias_schedule(kfs: &[(f64, f64)]) -> Track {
    let mut tr = Track::new(kfs.first().map(|k| k.1).unwrap_or(0.5));
    let mut prev_t = kfs.first().map(|k| k.0).unwrap_or(0.0);
    let mut prev_v = tr.initial;
    for &(t, v) in kfs.iter().skip(1) {
        if (v - prev_v).abs() < 1e-5 {
            prev_t = t;
            continue;
        }
        if (v - prev_v).abs() >= HARD_CUT_DELTA {
            tr.jump(t, v);
        } else {
            let t1 = t.max(prev_t + 0.05);
            tr.push(prev_t, t1, prev_v, v, Ease::InOutSine);
        }
        prev_t = t;
        prev_v = v;
    }
    tr
}

/// Bias horizontal wajah di frame hasil (0.5 = tengah).
/// `align: left` → ~0.68 (wajah kanan, ruang negatif kiri untuk teks);
/// `align: right` → ~0.32.
pub fn face_bias_x_from_align(align: Option<&str>) -> f64 {
    face_bias_x_for_text_side(match align.map(|a| a.trim().to_ascii_lowercase()).as_deref() {
        Some("left") => "left",
        Some("right") => "right",
        _ => "center",
    })
}

/// Wajah di sisi lawan teks: teks kiri → wajah ~0.68 kanan (ruang negatif + shadow panel).
pub fn face_bias_x_for_text_side(text_side: &str) -> f64 {
    match text_side {
        "left" => 0.68,
        "right" => 0.32,
        _ => 0.5,
    }
}

/// Median `cx` wajah di frame sumber (0..1). Dipakai untuk sisi caption berlawanan muka.
pub fn face_cx_median(face: &FaceTrack) -> Option<f64> {
    let mut xs: Vec<f64> = face
        .samples
        .iter()
        .map(|s| s.cx)
        .filter(|x| x.is_finite() && *x > 0.02 && *x < 0.98)
        .collect();
    if xs.len() < 3 {
        return None;
    }
    xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    Some(xs[xs.len() / 2])
}

fn bias_at(t: f64, schedule: &[(f64, f64)], default: f64) -> f64 {
    let mut b = default;
    for &(ts, bv) in schedule {
        if t + 1e-9 >= ts {
            b = bv;
        } else {
            break;
        }
    }
    b
}

/// Bangun jalur kamera dari plan + face track. `src_aspect` = lebar/tinggi video sumber.
/// `face_bias_x`: posisi target wajah di frame (0.5 = tengah; >0.5 = geser ke kanan).
/// `face_bias_schedule`: lompatan hard bias per ganti sisi teks (reframe L/R).
pub fn build_camera_path(
    plan: &ResolvedMotionPlan,
    face: Option<&FaceTrack>,
    src_aspect: Option<f64>,
    target_w: u32,
    target_h: u32,
    face_bias_x: f64,
    face_bias_schedule: &[(f64, f64)],
) -> CameraPath {
    build_camera_path_with_crop_aspect(
        plan,
        face,
        src_aspect,
        target_w,
        target_h,
        face_bias_x,
        face_bias_schedule,
        None,
    )
}

pub fn build_camera_path_with_crop_aspect(
    plan: &ResolvedMotionPlan,
    face: Option<&FaceTrack>,
    src_aspect: Option<f64>,
    target_w: u32,
    target_h: u32,
    face_bias_x: f64,
    face_bias_schedule: &[(f64, f64)],
    crop_aspect: Option<f64>,
) -> CameraPath {
    let target_aspect = crop_aspect.unwrap_or_else(|| target_w as f64 / target_h as f64);
    let mut zoom = Track::new(1.0);
    let mut tilt = Track::new(0.0);
    let mut off_x = Track::new(0.0);
    let mut off_y = Track::new(0.0);
    let mut zoom_bumps = Vec::new();
    let mut shakes = Vec::new();

    let mut beats: Vec<&ResolvedBeat> = plan.beats.iter().filter(|b| b.end_ms > b.start_ms).collect();
    beats.sort_by_key(|b| b.start_ms);

    // Lebar jendela crop sumber relatif frame sumber (1.0 = tidak di-crop horizontal)
    let crop_win_w = match src_aspect {
        Some(a) if a > target_aspect => target_aspect / a,
        _ => 1.0,
    };
    // Batasi zoom agar wajah yang sudah besar pada close-up tidak terpotong tepi atas/samping
    let zoom_cap = face
        .and_then(|f| {
            let mut ws: Vec<f64> = f.samples.iter().map(|s| s.w).filter(|w| w.is_finite() && *w > 0.0).collect();
            if ws.is_empty() {
                return None;
            }
            ws.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let rel = ws[ws.len() / 2] / crop_win_w;
            Some((0.48 / rel).clamp(1.0, 1.12))
        })
        .unwrap_or(2.4);
    let co = |o: f32| (o as f64).clamp(-0.5, 0.5);

    let mut prev_zoom_end = 1.0_f64;
    for beat in &beats {
        // Hit zoom_text sengaja memotong wajah (close-up ke mulut), dan Crimson Cinema
        // memakai drama zoom klimaks 1.00× → 1.34× → 1.00× seperti referensi sinematik.
        let cap = if beat.beat_id.starts_with("hit_") {
            zoom_cap.max(2.4)
        } else if beat.beat_id.starts_with("cc_cut_") {
            zoom_cap.max(1.38)
        } else {
            zoom_cap
        };
        let cz = |z: f32| (z as f64).clamp(1.0, cap);
        let bs = beat.start_ms as f64 / 1000.0;
        let be = beat.end_ms as f64 / 1000.0;
        let vt = &beat.video_transform;
        let mut kfs: Vec<_> = beat
            .camera_keyframes
            .iter()
            .filter(|k| k.t.is_finite() && (k.t as f64) >= bs - 0.25 && (k.t as f64) <= be + 0.05)
            .collect();
        kfs.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));

        if !kfs.is_empty() {
            // Kamera bergerak dari scale_from beat dan TIBA di tiap keyframe tepat pada waktunya
            let (mut pz, mut px, mut py, mut pt) = (cz(vt.scale_from), 0.0, 0.0, bs);
            zoom.jump(bs, pz);
            off_x.jump(bs, 0.0);
            off_y.jump(bs, 0.0);
            for k in kfs {
                let target = (k.t as f64).clamp(bs, be);
                let dur = (target - pt).clamp(0.2, 0.9);
                let ts = (target - dur).max(pt);
                let tb = target.max(ts + 0.2).min(be.max(ts + 0.05));
                let (z, x, y) = (cz(k.zoom), co(k.x), co(k.y));
                zoom.push(ts, tb, pz, z, Ease::InOutSine);
                off_x.push(ts, tb, px, x, Ease::InOutSine);
                off_y.push(ts, tb, py, y, Ease::InOutSine);
                (pz, px, py, pt) = (z, x, y, tb);
            }
            let rest = cz(vt.scale_to);
            if (pz - rest).abs() > 1e-3 && be - pt > 0.5 {
                let ts = (be - 0.8).max(pt + 0.1);
                zoom.push(ts, be, pz, rest, Ease::InOutSine);
                off_x.push(ts, be, px, 0.0, Ease::InOutSine);
                off_y.push(ts, be, py, 0.0, Ease::InOutSine);
                prev_zoom_end = rest;
            } else {
                prev_zoom_end = pz;
            }
        } else {
            let raw_from = cz(vt.scale_from);
            let to = cz(vt.scale_to);
            // Pada mode halus (dur >= 500ms, rentang zoom kecil), lanjutkan dari zoom akhir beat sebelumnya
            // agar tidak mental balik ke 1.0 di tengah kalimat.
            let from = if vt.dur_ms >= 500
                && (raw_from - 1.0).abs() < 0.01
                && (prev_zoom_end - 1.0).abs() > 0.005
                && (to - raw_from).abs() <= 0.12
            {
                prev_zoom_end
            } else {
                raw_from
            };
            let dur = (vt.dur_ms as f64 / 1000.0).clamp(0.1, (be - bs).max(0.1));
            zoom.push(bs, bs + dur, from, to, vt.ease);
            // Dorongan pelan (Ken Burns) hanya untuk shot punch-in nyata (to > 1.07) —
            // mode calm/smooth tetap tenang tanpa drift yang mental balik di beat berikutnya.
            if be - (bs + dur) > 0.6 && to > 1.07 && (to - from).abs() > 0.015 {
                let end_z = (to * 1.035).min(2.5);
                zoom.push(bs + dur, be, to, end_z, Ease::Linear);
                prev_zoom_end = end_z;
            } else {
                prev_zoom_end = to;
            }
            off_x.jump(bs, 0.0);
            off_y.jump(bs, 0.0);
        }

        let tilt_deg = (vt.tilt_deg as f64).clamp(-MAX_TILT_DEG, MAX_TILT_DEG);
        if tilt_deg.abs() >= 0.3 {
            let dur = (vt.dur_ms as f64 / 1000.0).clamp(0.15, 0.8);
            tilt.push(bs, bs + dur, 0.0, tilt_deg.to_radians(), vt.ease);
            tilt.jump(be, 0.0);
        }

        for tr in [&beat.enter_transition].into_iter().flatten() {
            let kind = tr.transition_type.to_uppercase();
            if kind.contains("FLASH_BLUR") {
                zoom_bumps.push((bs, (tr.duration as f64).clamp(0.12, 0.4), 0.12));
            } else if kind.contains("PORTRAIT_FLASH") {
                zoom_bumps.push((bs, (tr.duration as f64).clamp(0.1, 0.35), 0.08));
            } else if kind.contains("ZOOM") || kind.contains("BOUNCE") || kind.contains("PUNCH") {
                zoom_bumps.push((bs, (tr.duration as f64).clamp(0.15, 0.6), 0.08));
            }
        }
        if let Some(sh) = &vt.shake {
            if sh.amp > 0.5 {
                shakes.push((bs, (sh.amp as f64).min(30.0), (sh.decay_ms as f64 / 1000.0).clamp(0.08, 1.0)));
            }
        }
    }

    // Fokus wajah: dipakai untuk reframe sumber (base) dan target zoom.
    let mut base_x = Track::new(0.5);
    let mut base_y = Track::new(0.5);
    let mut face_fx = Track::new(0.5);
    let mut face_fy = Track::new(0.5);
    if let (Some(face), Some(src_aspect)) = (face, src_aspect) {
        if face.samples.len() >= 2 {
            // Lebar/tinggi jendela crop sumber relatif terhadap frame sumber
            let (cw, ch) = if src_aspect > target_aspect {
                (target_aspect / src_aspect, 1.0)
            } else {
                (1.0, src_aspect / target_aspect)
            };
            let bias0 = face_bias_x.clamp(0.28, 0.72);
            // Deadzone ±10% (x) / ±12% (y) dari frame hasil reframe
            let kx = face_keyframes(face, true, 0.10 * cw);
            let ky = face_keyframes(face, false, 0.12 * ch);
            // bias: wajah di posisi horizontal target (bukan selalu 0.5) → ruang negatif untuk teks
            let to_base = |c: f64, win: f64, target: f64| -> f64 {
                if win >= 0.999 {
                    0.5
                } else {
                    ((c - target * win) / (1.0 - win)).clamp(0.0, 1.0)
                }
            };
            let face_c_at = |t: f64| -> f64 {
                if kx.is_empty() {
                    return 0.5;
                }
                let mut best = kx[0].1;
                for &(tt, c) in &kx {
                    if tt <= t + 1e-6 {
                        best = c;
                    } else {
                        break;
                    }
                }
                best
            };
            let init_b = bias_at(0.0, face_bias_schedule, bias0);
            // Vertikal: arahkan sedikit di atas wajah agar headroom wajar
            let by: Vec<(f64, f64)> = ky
                .iter()
                .map(|(t, c)| (*t, to_base((*c + 0.05).min(1.0), ch, 0.5)))
                .collect();
            base_y = track_from_keyframes(&by, 0.5, 0.7);

            if !face_bias_schedule.is_empty() {
                // Gabungkan jadwal pan teks (±4.6%) DAN perubahan posisi wajah `kx`.
                // Jika posisi wajah sumber melompat >= 0.16 (ganti shot), gunakan hard jump;
                // jika wajah tetap dan hanya bias teks bergeser, pan halus dengan Ease::InOutSine.
                let mut times: Vec<f64> = face_bias_schedule
                    .iter()
                    .map(|&(t, _)| t)
                    .chain(kx.iter().map(|&(t, _)| t))
                    .collect();
                times.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                times.dedup_by(|a, b| (*a - *b).abs() < 0.05);
                let t0 = times.first().copied().unwrap_or(0.0);
                let mut prev_c = face_c_at(t0);
                let init_v = to_base(prev_c, cw, bias_at(t0, face_bias_schedule, bias0).clamp(0.28, 0.72));
                let mut tr = Track::new(init_v);
                let mut prev_t = t0;
                let mut prev_v = init_v;
                for t in times.into_iter().skip(1) {
                    let c = face_c_at(t);
                    let b = bias_at(t, face_bias_schedule, bias0).clamp(0.28, 0.72);
                    let v = to_base(c, cw, b);
                    if (v - prev_v).abs() < 1e-5 {
                        prev_t = t;
                        prev_c = c;
                        continue;
                    }
                    if (c - prev_c).abs() >= 0.16 {
                        tr.jump(t, v);
                    } else {
                        let t1 = t.max(prev_t + 0.05);
                        tr.push(prev_t, t1, prev_v, v, Ease::InOutSine);
                    }
                    prev_t = t;
                    prev_v = v;
                    prev_c = c;
                }
                base_x = tr;
            } else {
                let bx: Vec<(f64, f64)> = kx
                    .iter()
                    .map(|(t, c)| (*t, to_base(*c, cw, bias0)))
                    .collect();
                base_x = track_from_keyframes(&bx, if bx.is_empty() { bias0 } else { bx[0].1 }, 0.7);
                if (bias0 - 0.5).abs() > 0.02 && bx.len() <= 1 {
                    let c = kx.first().map(|(_, c)| *c).unwrap_or(0.5);
                    base_x = Track::new(to_base(c, cw, bias0));
                }
            }

            // Fokus zoom mengikuti posisi wajah aktual di dalam jendela crop yang stabil,
            // sehingga wajah tetap di frame saat zoom walau base crop belum bergeser.
            let to_focus = |t: f64, c: f64, win: f64, base: &Track| -> f64 {
                if win >= 0.999 {
                    c.clamp(0.15, 0.85)
                } else {
                    let x0 = base.value_at(t) * (1.0 - win);
                    ((c - x0) / win).clamp(0.1, 0.9)
                }
            };
            let fx: Vec<(f64, f64)> = face_keyframes(face, true, 0.09 * cw)
                .into_iter()
                .map(|(t, c)| (t, to_focus(t, c, cw, &base_x)))
                .collect();
            let fy: Vec<(f64, f64)> = face_keyframes(face, false, 0.10 * ch)
                .into_iter()
                .map(|(t, c)| (t, to_focus(t, (c + 0.08).min(0.85), ch, &base_y)))
                .collect();
            face_fx = track_from_keyframes(&fx, fx.first().map(|k| k.1).unwrap_or(init_b), 0.85);
            face_fy = track_from_keyframes(&fy, fy.first().map(|k| k.1).unwrap_or(0.42), 0.85);
        }
    }

    // Blur BG / tanpa face track: pan dari jadwal teks ke base_x saja.
    // Jangan isi face_fx — zoom-crop focus akan menggandakan amplitudo (~11% vs target 4.6%).
    if !face_bias_schedule.is_empty() && base_x.segs.is_empty() && (base_x.initial - 0.5).abs() < 1e-9 {
        let pan: Vec<(f64, f64)> = face_bias_schedule
            .iter()
            .map(|&(t, b)| (t, b.clamp(0.28, 0.72)))
            .collect();
        base_x = track_from_bias_schedule(&pan);
    }

    // Fokus zoom = posisi wajah dalam frame hasil reframe + offset dari keyframe Gemini
    let focus_x = combine_tracks(&face_fx, &off_x);
    let focus_y = combine_tracks(&face_fy, &off_y);

    CameraPath { zoom, focus_x, focus_y, tilt, zoom_bumps, shakes, base_x, base_y }
}

/// Jumlahkan dua track menjadi satu track bersampel (fokus + offset), dibatasi 0..1.
fn combine_tracks(a: &Track, b: &Track) -> Track {
    if b.is_constant() && b.initial.abs() < 1e-4 {
        return a.clone();
    }
    let mut times: Vec<f64> = a.segs.iter().chain(b.segs.iter()).flat_map(|s| [s.t0, s.t1]).collect();
    times.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
    times.dedup_by(|x, y| (*x - *y).abs() < 0.02);
    let mut tr = Track::new((a.value_at(0.0) + b.value_at(0.0)).clamp(0.0, 1.0));
    let mut prev_t = 0.0;
    let mut prev_v = tr.initial;
    for t in times {
        if t <= prev_t {
            continue;
        }
        let v = (a.value_at(t) + b.value_at(t)).clamp(0.0, 1.0);
        if (v - prev_v).abs() > 1e-4 {
            tr.push(prev_t, t, prev_v, v, Ease::Linear);
        }
        prev_t = t;
        prev_v = v;
    }
    tr
}

/// Hasil graph FFmpeg: filter_complex + input tambahan (gambar overlay & file SFX).
#[derive(Debug, Clone, Default)]
pub struct MotionGraph {
    pub filter_complex: String,
    /// Input gambar (PNG) berurutan setelah input video utama.
    pub image_inputs: Vec<PathBuf>,
    /// Input media timeline (B-roll/stiker) setelah input gambar.
    pub media_inputs: Vec<MediaInput>,
    /// Input audio SFX berurutan setelah input media.
    pub audio_inputs: Vec<PathBuf>,
    pub has_audio_mix: bool,
    /// Graph menulis `[vclean]`: render yang sama tanpa media `behind` (sumber orang bersih).
    pub has_clean: bool,
}

/// Cara sumber ditempatkan ke kanvas target sebelum kamera virtual.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BaseFill {
    /// Crop memenuhi frame (mengikuti wajah bila ada face track).
    Crop,
    /// Video utuh di tengah di atas salinan blur yang memenuhi frame.
    BlurFill,
    /// Video utuh di atas warna polos.
    Pad(&'static str),
    /// Video dimuat dalam kotak persegi selebar kanvas di atas hitam.
    SquareFrame,
    /// Crop (mengikuti wajah) ke bingkai potret ~3:4 selebar kanvas, pita hitam atas-bawah;
    /// B-roll sepenuh frame ikut dimuat ke bingkai yang sama.
    Frame34,
    /// Kartu video 4:3 bersudut bulat (90% lebar kanvas, terpusat) di atas kanvas hitam murni.
    CardInset,
    /// Kartu video 16:9 widescreen bersudut bulat halus (96.2% lebar kanvas, terpusat vertikal) di atas kanvas hitam murni (Crimson Cinema).
    WidescreenCard,
}

/// Rasio lebar/tinggi bingkai `BaseFill::Frame34`.
pub const FRAME34_ASPECT: f64 = 0.77;
/// Rasio lebar/tinggi kartu `BaseFill::CardInset` (4:3).
pub const CARD_INSET_ASPECT: f64 = 4.0 / 3.0;
/// Lebar kartu `BaseFill::CardInset` terhadap lebar kanvas (90%).
pub const CARD_INSET_WIDTH_PCT: f64 = 0.90;
/// Radius sudut kartu terhadap lebar kanvas (8.7% → ~94px di 1080w, ~50px di 576w).
pub const CARD_INSET_RADIUS_PCT: f64 = 0.087;
/// Rasio lebar/tinggi kartu `BaseFill::WidescreenCard` (~16:9 widescreen, audit 554×321 = 1.726).
pub const CARD_16X9_ASPECT: f64 = 16.0 / 9.0;
/// Lebar kartu `BaseFill::WidescreenCard` terhadap lebar kanvas (96.2% → 1038px @1080w).
pub const CARD_16X9_WIDTH_PCT: f64 = 0.962;
/// Radius sudut kartu 16:9 terhadap lebar kanvas (2.6% → ~28px @1080w, ~15px @576w).
pub const CARD_16X9_RADIUS_PCT: f64 = 0.026;

impl BaseFill {
    pub fn from_crop_mode(mode: &str) -> Self {
        match mode {
            "blur_fill" | "blur" | "blur_bg" => BaseFill::BlurFill,
            "white" | "white_bg" => BaseFill::Pad("white"),
            "black" | "black_bg" => BaseFill::Pad("black"),
            // Gaming pakai split layer, bukan SquareFrame letterbox.
            "square_frame" | "square" => BaseFill::SquareFrame,
            "gaming" => BaseFill::Crop,
            "frame_3x4" => BaseFill::Frame34,
            "card_inset" => BaseFill::CardInset,
            "card_16x9" => BaseFill::WidescreenCard,
            _ => BaseFill::Crop,
        }
    }

    /// Letterbox 16:9/1:1 di kanvas 9:16 — jangan pakai split facecam+game.
    pub fn disables_split(&self) -> bool {
        matches!(
            self,
            BaseFill::BlurFill
                | BaseFill::Pad(_)
                | BaseFill::SquareFrame
                | BaseFill::CardInset
                | BaseFill::WidescreenCard
        )
    }

    /// Mode yang memotong sumber sehingga perlu track wajah.
    pub fn follows_face(self) -> bool {
        matches!(
            self,
            BaseFill::Crop | BaseFill::Frame34 | BaseFill::CardInset | BaseFill::WidescreenCard
        )
    }

    /// Tinggi bingkai video (px) di kanvas `w`x`h` bila video tidak memenuhi kanvas.
    pub fn frame_height(self, w: u32, h: u32) -> Option<u32> {
        (self == BaseFill::Frame34).then(|| even(w as f64 / FRAME34_ASPECT).min(h))
    }

    /// Ukuran `(card_w, card_h, corner_radius_px)` untuk `BaseFill::CardInset` dan `BaseFill::WidescreenCard`.
    pub fn card_rect(self, w: u32, h: u32) -> Option<(u32, u32, u32)> {
        let (width_pct, aspect, radius_pct) = match self {
            BaseFill::CardInset => (CARD_INSET_WIDTH_PCT, CARD_INSET_ASPECT, CARD_INSET_RADIUS_PCT),
            BaseFill::WidescreenCard => (CARD_16X9_WIDTH_PCT, CARD_16X9_ASPECT, CARD_16X9_RADIUS_PCT),
            _ => return None,
        };
        let cw = even((w as f64 * width_pct).min(w as f64));
        let ch = even((cw as f64 / aspect).min(h as f64));
        let r = (w as f64 * radius_pct).round().max(4.0) as u32;
        Some((cw, ch, r))
    }
}

/// Rentang (detik) dari daftar `{start_ms, end_ms}` di motion plan, mis. `hit_moments`.
fn ms_ranges(motion_spec: &serde_json::Value, key: &str) -> Vec<(f64, f64)> {
    motion_spec
        .get(key)
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|h| {
                    let s = h.get("start_ms")?.as_f64()? / 1000.0;
                    let e = h.get("end_ms")?.as_f64()? / 1000.0;
                    (e > s).then_some((s, e))
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn hit_ranges(motion_spec: &serde_json::Value) -> Vec<(f64, f64)> {
    ms_ranges(motion_spec, "hit_moments")
}

/// Flash kuning modern (~260 ms): amber lead-in -> golden yellow peak -> warm decay.
fn push_yellow_flash(out: &mut Vec<TimedEffect>, t0: f64, hard_end: f64) {
    let end = (t0 + 0.260).min(hard_end).max(t0 + 0.08);
    let span = end - t0;
    let at = |f: f64| t0 + span * f;
    out.push(TimedEffect {
        preset: "hit_flash_yellow".into(),
        intensity: 0.35,
        start_s: at(0.0),
        end_s: at(0.24),
    });
    out.push(TimedEffect {
        preset: "hit_flash_yellow".into(),
        intensity: 0.95,
        start_s: at(0.24),
        end_s: at(0.50),
    });
    out.push(TimedEffect {
        preset: "hit_flash_yellow".into(),
        intensity: 0.48,
        start_s: at(0.50),
        end_s: at(0.76),
    });
    out.push(TimedEffect {
        preset: "hit_flash_yellow".into(),
        intensity: 0.18,
        start_s: at(0.76),
        end_s: at(1.0),
    });
}

/// Flash oranye Poins (~270ms / 9 frame @30fps): tint → kuning → puncak putih → wash oranye.
fn push_orange_flash(out: &mut Vec<TimedEffect>, t0: f64, hard_end: f64) {
    let end = (t0 + 0.270).min(hard_end).max(t0 + 0.08);
    let span = end - t0;
    let at = |f: f64| t0 + span * f;
    // f0–f2 tint in, f3 bright, f4 white peak, f5–f7 wash, f8 clean
    out.push(TimedEffect {
        preset: "hit_flash_orange".into(),
        intensity: 0.35,
        start_s: at(0.0),
        end_s: at(0.33),
    });
    out.push(TimedEffect {
        preset: "hit_flash_orange".into(),
        intensity: 0.72,
        start_s: at(0.33),
        end_s: at(0.44),
    });
    out.push(TimedEffect {
        preset: "hit_flash_orange".into(),
        intensity: 1.0,
        start_s: at(0.44),
        end_s: at(0.55),
    });
    out.push(TimedEffect {
        preset: "hit_flash_orange".into(),
        intensity: 0.92,
        start_s: at(0.55),
        end_s: at(1.0),
    });
}

pub fn split_ranges(motion_spec: &serde_json::Value) -> Vec<(f64, f64)> {
    ms_ranges(motion_spec, "split_moments")
}

/// Rentang kartu teks hitam (video tertutup hitam, kalimat disusun di tengah).
pub fn card_ranges(motion_spec: &serde_json::Value) -> Vec<(f64, f64)> {
    ms_ranges(motion_spec, "card_moments")
}

struct FlashBlurRange {
    start_s: f64,
    end_s: f64,
    intensity: f64,
    portrait: bool,
    smooth_v2: bool,
}

/// Momen `flash_blur_moments` (at_ms + lead/hold/tail) → rentang efek relatif klip.
fn flash_blur_ranges(motion_spec: &serde_json::Value) -> Vec<FlashBlurRange> {
    let Some(list) = motion_spec.get("flash_blur_moments").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|m| {
            // Hanya momen yang di-acc user (enabled=true). Saran AI = false / hilang → skip.
            if m.get("enabled") != Some(&serde_json::Value::Bool(true)) {
                return None;
            }
            let at = m.get("at_ms")?.as_f64()? / 1000.0;
            let lead = m.get("lead_ms").and_then(|v| v.as_f64()).unwrap_or(100.0) / 1000.0;
            let hold = m.get("hold_ms").and_then(|v| v.as_f64()).unwrap_or(60.0) / 1000.0;
            let tail = m.get("tail_ms").and_then(|v| v.as_f64()).unwrap_or(120.0) / 1000.0;
            let blur = m.get("blur").and_then(|v| v.as_f64()).unwrap_or(14.0);
            let kind = m.get("kind").and_then(|v| v.as_str()).unwrap_or("flash_blur");
            let start_s = (at - lead * 0.5).max(0.0);
            let end_s = at + hold + tail;
            (end_s > start_s).then_some(FlashBlurRange {
                start_s,
                end_s,
                intensity: (blur / 14.0).clamp(0.4, 1.2),
                portrait: kind.eq_ignore_ascii_case("portrait_flash"),
                smooth_v2: kind.eq_ignore_ascii_case("flash_blur_v2"),
            })
        })
        .collect()
}

/// Efek warna/blur dari track Efek di timeline editor; waktu relatif awal klip (detik).
#[derive(Debug, Clone, PartialEq)]
pub struct TimedEffect {
    pub preset: String,
    pub intensity: f64,
    pub start_s: f64,
    pub end_s: f64,
}

/// Rentang yang dipertahankan (detik relatif klip) bila track video timeline punya celah
/// (bagian tengah dihapus di editor). `None` = klip utuh, tidak perlu dipotong.
/// Celah lebih pendek dari 0,15 detik dianggap sambungan, bukan potongan.
pub fn timeline_keep_ranges(spec: &serde_json::Value, clip_start_s: f64, clip_end_s: f64) -> Option<Vec<(f64, f64)>> {
    const GAP_TOL_S: f64 = 0.15;
    let list = spec.pointer("/timeline_segments/video")?.as_array()?;
    let mut ranges: Vec<(f64, f64)> = list
        .iter()
        .filter_map(|seg| {
            let a = (seg.get("start_ms")?.as_f64()? / 1000.0).max(clip_start_s);
            let b = (seg.get("end_ms")?.as_f64()? / 1000.0).min(clip_end_s);
            (b - a > 0.05).then_some((a, b))
        })
        .collect();
    ranges.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut merged: Vec<(f64, f64)> = Vec::new();
    for (a, b) in ranges {
        match merged.last_mut() {
            Some(last) if a - last.1 <= GAP_TOL_S => last.1 = last.1.max(b),
            _ => merged.push((a, b)),
        }
    }
    (merged.len() > 1).then(|| merged.into_iter().map(|(a, b)| (a - clip_start_s, b - clip_start_s)).collect())
}

/// SFX manual dari track Audio timeline editor (`sfx_id` / `file`).
#[derive(Debug, Clone, PartialEq)]
pub struct TimelineSfx {
    pub id: String,
    /// Waktu relatif awal klip (ms).
    pub at_ms: u32,
    pub vol: f32,
    pub file: Option<PathBuf>,
}

impl TimelineSfx {
    /// Baca `edit_spec.timeline_segments.audio` yang punya `sfx_id` atau `file` SFX.
    pub fn from_edit_spec(spec: &serde_json::Value, clip_start_s: f64, clip_dur_s: f64) -> Vec<Self> {
        let Some(list) = spec
            .get("timeline_segments")
            .and_then(|t| t.get("audio"))
            .and_then(|e| e.as_array())
        else {
            return Vec::new();
        };
        list.iter()
            .filter_map(|seg| {
                let sfx_id = seg
                    .get("sfx_id")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                let file_raw = seg
                    .get("file")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                if sfx_id.is_none() && file_raw.is_none() {
                    return None;
                }
                let id = sfx_id
                    .clone()
                    .or_else(|| file_raw.clone())
                    .unwrap_or_else(|| "sfx".into());
                let start_ms = seg.get("start_ms")?.as_f64()?;
                let at = ((start_ms - clip_start_s * 1000.0).round() as i64).max(0) as u32;
                if at as f64 >= clip_dur_s * 1000.0 {
                    return None;
                }
                let vol = seg
                    .get("vol")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.25)
                    .clamp(0.05, 1.0) as f32;
                let file = file_raw
                    .as_deref()
                    .and_then(crate::motion_scene::resolve_asset_file)
                    .or_else(|| {
                        sfx_id.as_ref().and_then(|sid| {
                            crate::motion_scene::resolve_asset_file(&format!("assets/sfx/{sid}.wav"))
                        })
                    });
                Some(Self { id, at_ms: at, vol, file })
            })
            .collect()
    }
}

impl TimedEffect {
    /// Baca `edit_spec.timeline_segments.effect` (ms absolut sumber) menjadi efek relatif klip.
    /// Segmen tanpa field `filter` (segmen otomatis versi lama) diabaikan.
    pub fn from_edit_spec(spec: &serde_json::Value, clip_start_s: f64, clip_dur_s: f64) -> Vec<Self> {
        if spec.get("effects_enabled").and_then(|v| v.as_bool()) == Some(false) {
            return Vec::new();
        }
        let Some(list) = spec
            .get("timeline_segments")
            .and_then(|t| t.get("effect"))
            .and_then(|e| e.as_array())
        else {
            return Vec::new();
        };
        list.iter()
            .filter_map(|seg| {
                let preset = seg.get("filter")?.as_str()?.trim().to_string();
                if preset.is_empty() || preset.eq_ignore_ascii_case("normal") {
                    return None;
                }
                let intensity = seg.get("intensity").and_then(|v| v.as_f64()).unwrap_or(0.8).clamp(0.0, 1.0);
                let a = seg.get("start_ms")?.as_f64()? / 1000.0 - clip_start_s;
                let b = seg.get("end_ms")?.as_f64()? / 1000.0 - clip_start_s;
                let (a, b) = (a.max(0.0), b.min(clip_dur_s));
                (b - a > 0.05 && intensity > 0.0).then_some(Self { preset, intensity, start_s: a, end_s: b })
            })
            .collect()
    }

    /// Color grade, vignette, grain, dan hit flash/glitch dari `clip_style` di motion plan.
    pub fn from_style_grade(motion_spec: &serde_json::Value, clip_dur_s: f64) -> Vec<Self> {
        let g = motion_spec.get("clip_style").and_then(|s| s.get("grade"));
        let num = |k: &str| {
            g.and_then(|g| g.get(k))
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0)
                .clamp(0.0, 1.0)
        };
        let whole = |preset: &str, intensity: f64| Self {
            preset: preset.to_string(),
            intensity,
            start_s: 0.0,
            end_s: clip_dur_s,
        };
        let mut out = Vec::new();
        if let Some(g) = g {
            if let Some(p) = g
                .get("preset")
                .and_then(|v| v.as_str())
                .filter(|p| *p != "none" && !p.is_empty())
            {
                out.push(whole(p, num("intensity")));
            }
            if num("vignette") > 0.01 {
                out.push(whole("vignette", num("vignette")));
            }
            if num("grain") > 0.01 {
                out.push(whole("grain", num("grain")));
            }
            if num("right_shadow") > 0.01 {
                let fade_ms = g.get("right_shadow_fade_ms").and_then(|v| v.as_u64()).unwrap_or(0);
                let preset = if fade_ms >= 50 {
                    format!("right_shadow_fade_{fade_ms}")
                } else {
                    "right_shadow".into()
                };
                out.push(Self {
                    preset,
                    intensity: num("right_shadow"),
                    start_s: 0.0,
                    end_s: clip_dur_s,
                });
            }
            if num("side_vignette") > 0.01 {
                out.push(whole("side_vignette", num("side_vignette")));
            }
            if num("top_shadow") > 0.01 {
                let fade_ms = g.get("top_shadow_fade_ms").and_then(|v| v.as_u64()).unwrap_or(0);
                let preset = if fade_ms >= 50 {
                    format!("top_shadow_fade_{fade_ms}")
                } else {
                    "top_shadow".into()
                };
                out.push(Self {
                    preset,
                    intensity: num("top_shadow"),
                    start_s: 0.0,
                    end_s: clip_dur_s,
                });
            }
            // text_side_shadow: pulse per transisi caption (lihat `text_side_shadow_pulses`).
            if num("text_side_shadow") > 0.01 {
                let align = motion_spec
                    .pointer("/clip_style/typography/align")
                    .and_then(|v| v.as_str())
                    .unwrap_or("left");
                let side = if align.eq_ignore_ascii_case("right") {
                    "right"
                } else {
                    "left"
                };
                out.push(whole(&format!("text_side_shadow_{side}"), num("text_side_shadow")));
            }
        }
        let hit_style = motion_spec.pointer("/clip_style/effects/hit_style").and_then(|v| v.as_str());
        for (hi, h) in hit_ranges(motion_spec).into_iter().enumerate() {
            let end = h.1.min(clip_dur_s);
            if hit_style == Some("zoom_text") {
                // Light leak singkat di awal zoom (lebih pendek/lembut supaya tidak “flash terus”).
                let (a, b) = ((h.0 + 0.10).min(end), (h.0 + 0.28).min(end));
                out.push(Self { preset: "hit_leak".into(), intensity: 0.72, start_s: h.0, end_s: a });
                out.push(Self { preset: "hit_leak".into(), intensity: 0.28, start_s: a, end_s: b });
                continue;
            }
            if hit_style == Some("flash_yellow") {
                push_yellow_flash(&mut out, h.0, end);
                continue;
            }
            // Poins: flash oranye ~270ms (tint→puncak putih→wash); orange_glitch hit ke-2+ = glitch RGB ~100ms.
            if hit_style == Some("flash_orange")
                || (hit_style == Some("orange_glitch") && hi == 0)
            {
                push_orange_flash(&mut out, h.0, end);
                continue;
            }
            if hit_style == Some("orange_glitch") {
                let g_end = (h.0 + 0.10).min(end);
                out.push(Self {
                    preset: "hit_glitch".into(),
                    intensity: 1.0,
                    start_s: h.0,
                    end_s: g_end.max(h.0 + 0.05),
                });
                continue;
            }
            let preset = if hit_style == Some("flash") { "hit_flash" } else { "hit_glitch" };
            out.push(Self { preset: preset.into(), intensity: 0.8, start_s: h.0, end_s: end });
        }
        for c in card_ranges(motion_spec) {
            out.push(Self { preset: "card_black".into(), intensity: 1.0, start_s: c.0, end_s: c.1.min(clip_dur_s) });
        }
        // Opening & closing lens-blur kontinu (focus-pull 0.00-0.52s di awal & soft defocus 0.85s di akhir).
        let is_calm = motion_spec
            .pointer("/clip_style/typography/text_anim")
            .and_then(|v| v.as_str())
            .is_some_and(|a| a.eq_ignore_ascii_case("calm_rise"));
        if is_calm && clip_dur_s >= 0.6 {
            out.push(Self {
                preset: "opening_lens_blur".into(),
                intensity: 1.0,
                start_s: 0.0,
                end_s: 0.52_f64.min(clip_dur_s),
            });
            if clip_dur_s >= 1.8 {
                let outro_d = 0.85_f64.min(clip_dur_s * 0.25);
                out.push(Self {
                    preset: "closing_lens_blur".into(),
                    intensity: 1.0,
                    start_s: (clip_dur_s - outro_d).max(0.6),
                    end_s: clip_dur_s,
                });
            }
        }
        // Flash-blur cuts (plan-level): flash_blur_v2 memakai alpha-blend kontinu per frame.
        for fb in flash_blur_ranges(motion_spec) {
            let end = fb.end_s.min(clip_dur_s);
            let span = end - fb.start_s;
            if span < 0.05 {
                continue;
            }
            if fb.smooth_v2 {
                out.push(Self {
                    preset: "flash_blur_v2".into(),
                    intensity: fb.intensity.clamp(0.2, 1.0),
                    start_s: fb.start_s,
                    end_s: end,
                });
                continue;
            }
            let preset = if fb.portrait {
                "flash_blur_portrait"
            } else {
                "flash_blur"
            };
            const ENV: [f64; 5] = [0.25, 0.70, 1.0, 0.65, 0.25];
            let step = span / ENV.len() as f64;
            for (k, &gain) in ENV.iter().enumerate() {
                let a = fb.start_s + k as f64 * step;
                let b = (a + step).min(end);
                if b - a >= 0.015 {
                    out.push(Self {
                        preset: preset.into(),
                        intensity: (fb.intensity * gain).clamp(0.05, 1.0),
                        start_s: a,
                        end_s: b,
                    });
                }
            }
        }
        out.retain(|e| clip_dur_s > 0.05 && !e.filter_chain().is_empty());
        out
    }

    /// Pasang transisi sinematik ala ssstik di setiap pergantian pembicara/kamera asli:
    /// - Cut normal: asymmetric dreamy lens focus-pull (`-70ms` snap-in blur -> `+520ms` silky resolve).
    /// - Setiap cut ke-`warm_every`: golden-amber + creamy-white optical light-leak (`film_burn_v2`, ~240ms)
    ///   berpadu soft lens blur, persis seperti `00:08.60` di video referensi ssstik.
    pub fn with_camera_cut_flash_blurs(
        mut base: Vec<Self>,
        cuts: &[f64],
        clip_dur_s: f64,
        warm_every: usize,
    ) -> Vec<Self> {
        for (idx, &cut_t) in cuts.iter().enumerate() {
            if cut_t < 0.6 || cut_t > clip_dur_s - 0.3 {
                continue;
            }
            let is_warm_burn = warm_every > 0 && (idx + 1) % warm_every == 0;
            if is_warm_burn {
                let fa = (cut_t - 0.08).max(0.0);
                let fb = (cut_t + 0.18).min(clip_dur_s);
                if fb - fa >= 0.08 {
                    base.push(Self {
                        preset: "film_burn_v2".into(),
                        intensity: 0.92,
                        start_s: fa,
                        end_s: fb,
                    });
                }
                // Padukan dengan soft optical blur singkat agar flare terasa organik di lensa
                let ba = (cut_t - 0.06).max(0.0);
                let bb = (cut_t + 0.28).min(clip_dur_s);
                if bb - ba >= 0.08 {
                    base.push(Self {
                        preset: "flash_blur_v2".into(),
                        intensity: 0.75,
                        start_s: ba,
                        end_s: bb,
                    });
                }
            } else {
                // Asymmetric dreamy lens focus-pull ala ssstik (11.27s / 15.0s / 18.87s):
                // -70ms cepat masuk blur -> +520ms pelan & halus kembali fokus tajam.
                let a0 = (cut_t - 0.07).max(0.0);
                let b0 = (cut_t + 0.52).min(clip_dur_s);
                if b0 - a0 >= 0.12 {
                    base.push(Self {
                        preset: "flash_blur_v2".into(),
                        intensity: 0.90,
                        start_s: a0,
                        end_s: b0,
                    });
                }
            }
        }
        base
    }

    /// Pasang flash kuning modern 1-sisi kontinu (~360ms asimetris: 75ms naik -> 285ms tail halus)
    /// di setiap pergantian pembicara nyata (Malaka Editorial Card).
    pub fn with_yellow_cut_flashes(
        mut effects: Vec<Self>,
        cuts: &[f64],
        clip_dur_s: f64,
        every: usize,
    ) -> Vec<Self> {
        let step = every.max(1);
        for (idx, &cut_t) in cuts.iter().enumerate() {
            if (idx + 1) % step != 0 || cut_t < 0.8 || cut_t > clip_dur_s - 0.35 {
                continue;
            }
            let a = (cut_t - 0.075).max(0.0);
            let b = (cut_t + 0.285).min(clip_dur_s);
            if b - a >= 0.10 {
                effects.push(Self {
                    preset: "hit_flash_yellow".into(),
                    intensity: 0.88,
                    start_s: a,
                    end_s: b,
                });
            }
        }
        effects
    }

    /// Pasang 35mm Film-Burn Light Leak 9 frame (~300ms: crimson -> burnt orange -> golden blowout -> white-out vignette)
    /// di momen transisi/klimaks (Crimson Cinema 16:9 & Full).
    pub fn with_film_burn_35mm(
        mut effects: Vec<Self>,
        cuts: &[f64],
        clip_dur_s: f64,
        every: usize,
    ) -> Vec<Self> {
        let step = every.max(1);
        for (idx, &cut_t) in cuts.iter().enumerate() {
            if (idx + 1) % step != 0 || cut_t < 1.0 || cut_t > clip_dur_s - 0.35 {
                continue;
            }
            let a = (cut_t - 0.14).max(0.0);
            let b = (cut_t + 0.18).min(clip_dur_s);
            if b - a >= 0.14 {
                effects.push(Self {
                    preset: "film_burn_35mm".into(),
                    intensity: 0.95,
                    start_s: a,
                    end_s: b,
                });
            }
        }
        effects
    }

    /// Pasang segmen Hitam-Putih (B&W) dramatis setelah transisi film-burn klimaks (Crimson Cinema Act 2).
    pub fn with_bw_climax(mut effects: Vec<Self>, start_s: f64, clip_dur_s: f64) -> Vec<Self> {
        if clip_dur_s - start_s >= 1.2 && start_s > 1.0 {
            effects.push(Self {
                preset: "bw_climax".into(),
                intensity: 1.0,
                start_s,
                end_s: clip_dur_s,
            });
        }
        effects
    }

    /// Flash putih di hard cut: envelope kurva 5 frame (bukan kotak strobo).
    /// `every` = tiap cut ke-N (1 = semua cut; 3 = jarang). `gain` menskala intensitas envelope.
    pub fn with_cut_flashes(effects: Vec<Self>, cut_times_s: &[f64], clip_dur_s: f64) -> Vec<Self> {
        Self::with_cut_flashes_thinned(effects, cut_times_s, clip_dur_s, 1, 1.0)
    }

    /// Seperti [`with_cut_flashes`], tapi jarangkan kemunculan + opsional soften.
    pub fn with_cut_flashes_thinned(
        mut effects: Vec<Self>,
        cut_times_s: &[f64],
        clip_dur_s: f64,
        every: usize,
        gain: f64,
    ) -> Vec<Self> {
        use crate::camera_director::{FLASH_ENVELOPE, FLASH_FRAME_S};
        let every = every.max(1);
        let gain = gain.clamp(0.15, 1.0);
        let thinned: Vec<f64> = cut_times_s
            .iter()
            .copied()
            .filter(|&t| t > 0.25 && t < clip_dur_s)
            .enumerate()
            .filter(|(i, _)| i % every == 0)
            .map(|(_, t)| t)
            .collect();
        for t in thinned {
            for (i, &mix) in FLASH_ENVELOPE.iter().enumerate() {
                // Frame −2..+2 relatif cut (puncak di frame 0).
                let start = t + (i as f64 - 2.0) * FLASH_FRAME_S;
                let end = start + FLASH_FRAME_S;
                if end <= 0.0 || start >= clip_dur_s {
                    continue;
                }
                effects.push(Self {
                    preset: "cut_flash".into(),
                    intensity: mix * gain,
                    start_s: start.max(0.0),
                    end_s: end.min(clip_dur_s),
                });
            }
        }
        effects
    }

    /// Ganti `text_side_shadow_*` whole-clip dengan pulse per transisi caption.
    /// `windows`: (start_s, end_s, is_right) — kiri lag setelah teks; kanan lead sebelum teks.
    pub fn with_text_side_shadow_pulses(mut effects: Vec<Self>, windows: &[(f64, f64, bool)], intensity: f64) -> Vec<Self> {
        if intensity < 0.01 || windows.is_empty() {
            return effects;
        }
        effects.retain(|e| !e.preset.starts_with("text_side_shadow"));
        for &(a, b, right) in windows {
            if b - a < 0.08 {
                continue;
            }
            let preset = if right {
                "text_side_shadow_right"
            } else {
                "text_side_shadow_left"
            };
            effects.push(Self {
                preset: preset.into(),
                intensity,
                start_s: a.max(0.0),
                end_s: b,
            });
        }
        effects
    }

    /// Tambahkan gradient shadow bawah lembut untuk stanza yang tampil di tengah-bawah (`side == "center"`).
    pub fn with_text_bottom_shadow_pulses(mut effects: Vec<Self>, windows: &[(f64, f64)], intensity: f64) -> Vec<Self> {
        if intensity < 0.01 || windows.is_empty() {
            return effects;
        }
        effects.retain(|e| e.preset != "text_bottom_shadow");
        for &(a, b) in windows {
            if b - a < 0.08 {
                continue;
            }
            effects.push(Self {
                preset: "text_bottom_shadow".into(),
                intensity,
                start_s: a.max(0.0),
                end_s: b,
            });
        }
        effects
    }

    /// Rantai filter FFmpeg (diawali koma) yang hanya aktif di rentang efek.
    pub fn filter_chain(&self) -> String {
        let i = self.intensity;
        let en = format!("enable='between(t\\,{:.3}\\,{:.3})'", self.start_s, self.end_s);
        let preset_lc = self.preset.to_ascii_lowercase();
        let parts: Vec<String> = match preset_lc.as_str() {
            "vibrant" => vec![format!("eq=saturation={:.3}:contrast={:.3}", 1.0 + 0.6 * i, 1.0 + 0.08 * i)],
            "dramatic" => vec![format!(
                "eq=contrast={:.3}:brightness={:.3}:saturation={:.3}",
                1.0 + 0.35 * i,
                -0.04 * i,
                1.0 - 0.15 * i
            )],
            "detailing" => vec![format!("unsharp=5:5:{:.3}:5:5:0", 1.5 * i)],
            "teal & orange" | "teal_orange" => vec![format!(
                "colorbalance=rs={:.3}:bs={:.3}:rh={:.3}:bh={:.3}",
                -0.15 * i,
                0.15 * i,
                0.15 * i,
                -0.15 * i
            )],
            "vintage" => vec![
                format!("eq=saturation={:.3}:contrast={:.3}", 1.0 - 0.35 * i, 1.0 - 0.1 * i),
                format!("colorbalance=rm={:.3}:gm={:.3}:bm={:.3}", 0.12 * i, 0.04 * i, -0.12 * i),
            ],
            "noir" => vec![format!("hue=s={:.3}", 1.0 - i), format!("eq=contrast={:.3}", 1.0 + 0.25 * i)],
            "warm" => vec![format!(
                "colorbalance=rm={:.3}:bm={:.3}:rh={:.3}:bh={:.3}",
                0.15 * i,
                -0.15 * i,
                0.1 * i,
                -0.1 * i
            )],
            "cool" => vec![format!("colorbalance=rm={:.3}:bm={:.3}:bh={:.3}", -0.12 * i, 0.15 * i, 0.1 * i)],
            "blur" => vec![format!("boxblur={}", ((20.0 * i).round() as u32).max(1))],
            "warm_cinematic" => vec![
                format!("colorbalance=rs={:.3}:rm={:.3}:bm={:.3}:rh={:.3}:bh={:.3}", 0.06 * i, 0.08 * i, -0.08 * i, 0.05 * i, -0.06 * i),
                format!("eq=contrast={:.3}:saturation={:.3}", 1.0 + 0.08 * i, 1.0 - 0.1 * i),
            ],
            // Lebih halus: contrast/desat dikurangi agar bayangan tidak posterize ("pecah").
            "dark_moody" => vec![
                format!(
                    "eq=brightness={:.3}:contrast={:.3}:saturation={:.3}",
                    -0.03 * i,
                    1.0 + 0.06 * i,
                    1.0 - 0.12 * i
                ),
                format!("colorbalance=bs={:.3}:rh={:.3}", 0.04 * i, 0.03 * i),
            ],
            // Warm Low-Key Studio ala Malaka: mood studio hangat & filmic tanpa menghancurkan bayangan/warna kulit.
            "low_key_neutral_warm" => vec![
                format!(
                    "eq=brightness={:.3}:contrast={:.3}:saturation={:.3}:gamma={:.3}",
                    -0.065 * i,
                    1.0 + 0.06 * i,
                    1.0 - 0.22 * i,
                    1.0 - 0.08 * i
                ),
                format!(
                    "colorbalance=rs={:.3}:rm={:.3}:rh={:.3}:bs={:.3}:bm={:.3}:bh={:.3}",
                    0.025 * i,
                    0.035 * i,
                    0.04 * i,
                    -0.018 * i,
                    -0.028 * i,
                    -0.035 * i
                ),
            ],
            // Low-Key Olive Warm Cinema (audit Crimson Cinema 16:9: dinding #211D18, crushed blacks, sat ~0.72).
            "olive_low_key" => vec![
                format!(
                    "eq=brightness={:.3}:contrast={:.3}:saturation={:.3}:gamma={:.3}",
                    -0.085 * i,
                    1.0 + 0.10 * i,
                    1.0 - 0.28 * i,
                    1.0 - 0.10 * i
                ),
                format!(
                    "colorbalance=rs={:.3}:gs={:.3}:bs={:.3}:rm={:.3}:gm={:.3}:bm={:.3}:rh={:.3}:bh={:.3}",
                    0.022 * i,
                    0.012 * i,
                    -0.045 * i,
                    0.038 * i,
                    0.018 * i,
                    -0.058 * i,
                    0.035 * i,
                    -0.048 * i
                ),
            ],
            // Low-Key Charcoal-Silver Studio (audit Quote Serif Kinetic Card v5: saturasi ~0.38, midtone gelap di bawah
            // zona mati exclusion 128 agar teks kaca frosted berkilau kontras di dinding podcast manapun).
            "quote_charcoal_silver" => vec![
                format!(
                    "eq=brightness={:.3}:contrast={:.3}:saturation={:.3}:gamma={:.3}",
                    -0.088 * i,
                    1.0 + 0.15 * i,
                    (1.0 - 0.62 * i).max(0.28),
                    1.0 - 0.13 * i
                ),
                format!(
                    "colorbalance=rs={:.3}:rm={:.3}:rh={:.3}:bs={:.3}:bm={:.3}:bh={:.3}",
                    0.014 * i,
                    0.020 * i,
                    0.022 * i,
                    -0.010 * i,
                    -0.014 * i,
                    -0.016 * i
                ),
            ],
            // Babak 2 Hitam-Putih dramatis pasca film-burn (Crimson Cinema Act 2).
            "bw_climax" => vec![
                "hue=s=0".into(),
                format!(
                    "eq=brightness={:.3}:contrast={:.3}:gamma={:.3}",
                    -0.035 * i,
                    1.0 + 0.12 * i,
                    1.0 - 0.05 * i
                ),
            ],
            "film_burn_35mm" => vec![],
            "end_fade_to_black" => vec![],
            "clean_bright" => vec![format!("eq=brightness={:.3}:contrast={:.3}:saturation={:.3}", 0.04 * i, 1.0 + 0.05 * i, 1.0 + 0.12 * i)],
            "vignette" => vec![format!("vignette=angle={:.3}", 0.35 + 0.5 * i)],
            "grain" => vec![format!("noise=alls={:.0}:allf=t", 4.0 + 14.0 * i)],
            // Gradasi gelap kanan: mulai ~68% lebar, pow 1.15 (lebih lembut dari 0.8)
            // agar tidak banding/pecah di mid-tone. WAJIB `max(0,…)` — jangan invert luma.
            // Opsional `right_shadow_band_TOP_BOTTOM` → hanya di pita letterbox 16:9 (Blur BG).
            p if p == "right_shadow"
                || p.starts_with("right_shadow_fade_")
                || p.starts_with("right_shadow_band_") =>
            {
                let (fade, band) = parse_right_shadow_preset(p);
                let fade_expr = match fade {
                    Some(s) => format!("min(1\\,T/{s:.3})"),
                    None => "1".into(),
                };
                let i_eff = (i * 0.85).clamp(0.0, 0.92);
                let shade = format!(
                    "16+(lum(X\\,Y)-16)*max(0\\,1-{i_eff:.3}*{fade}*pow(clip((X/W-0.68)/0.32\\,0\\,1)\\,1.15))",
                    i_eff = i_eff,
                    fade = fade_expr
                );
                let lum = match band {
                    Some((top, bot)) => format!(
                        "if(between(Y\\,{top}\\,{bot})\\,{shade}\\,lum(X\\,Y))",
                        top = top,
                        bot = bot,
                        shade = shade
                    ),
                    None => shade,
                };
                vec![format!(
                    "geq=lum='{lum}':cb='cb(X\\,Y)':cr='cr(X\\,Y)'",
                    lum = lum
                )]
            }
            // Vignette kiri–kanan simetris: pusat cerah sampai |x-0.5|<0.28, lalu rampa 22% ke tepi.
            // Opsional `side_vignette_band_TOP_BOT` → hanya di pita letterbox (Pad/Square).
            p if p == "side_vignette" || p.starts_with("side_vignette_band_") => {
                let y_band = p.strip_prefix("side_vignette_band_").and_then(|rest| {
                    let mut parts = rest.split('_');
                    let top: u32 = parts.next()?.parse().ok()?;
                    let bot: u32 = parts.next()?.parse().ok()?;
                    (bot > top).then_some((top, bot))
                });
                let shade = format!(
                    "16+(lum(X\\,Y)-16)*(1-{i:.3}*pow(clip((abs(X/W-0.5)-0.28)/0.22\\,0\\,1)\\,1.3))",
                    i = i
                );
                let lum = match y_band {
                    Some((top, bot)) => format!(
                        "if(between(Y\\,{top}\\,{bot})\\,{shade}\\,lum(X\\,Y))",
                        top = top,
                        bot = bot,
                        shade = shade
                    ),
                    None => shade,
                };
                vec![format!(
                    "geq=lum='{lum}':cb='cb(X\\,Y)':cr='cr(X\\,Y)'",
                    lum = lum
                )]
            }
            // Shadow dari atas (Podcast Cut Teks): sepertiga atas gelap; fade_N = naik di awal klip.
            // Terukur: top/mid ≈ 1.1 → 0.45 dalam ±0.8–1.0 s saat teks pembuka masuk.
            p if p == "top_shadow" || p.starts_with("top_shadow_fade_") => {
                let fade_s = p
                    .strip_prefix("top_shadow_fade_")
                    .and_then(|s| s.parse::<f64>().ok())
                    .filter(|ms| *ms >= 50.0)
                    .map(|ms| ms / 1000.0);
                let fade = match fade_s {
                    Some(s) => format!("min(1\\,T/{s:.3})"),
                    None => "1".into(),
                };
                vec![format!(
                    "geq=lum='16+(lum(X\\,Y)-16)*(1-{i:.3}*{fade}*pow(clip((0.22-Y/H)/0.22\\,0\\,1)\\,1.15))':cb='cb(X\\,Y)':cr='cr(X\\,Y)'",
                    i = i,
                    fade = fade
                )]
            }
            // Panel gelap sisi caption: wipe L/R + fade-out (sinkron `SHADOW_*` di caption_build).
            // Kurva masuk/keluar: smoothstep p²(3-2p) — bukan linear (ukur ssstik ≈ 0,9–1,0 s).
            // Opsional `…_band_TOP_BOT` → hanya setinggi pita video aktif (Blur BG letterbox).
            p if p.starts_with("text_side_shadow_left") || p.starts_with("text_side_shadow_right") => {
                use crate::caption_build::{
                    SHADOW_FADE_OUT_S, SHADOW_LEFT_WIPE_S, SHADOW_RIGHT_WIPE_S,
                };
                let left = p.contains("shadow_left");
                let y_band = parse_text_side_shadow_band(&p);
                let wipe = if left {
                    SHADOW_LEFT_WIPE_S
                } else {
                    SHADOW_RIGHT_WIPE_S
                };
                // Linear 0..1 lalu smoothstep.
                let u_in = format!(
                    "min(1\\,max(0\\,(T-{s:.3})/{w:.3}))",
                    s = self.start_s,
                    w = wipe
                );
                let fin = format!("({u})*({u})*(3-2*({u}))", u = u_in);
                let u_out = format!(
                    "min(1\\,max(0\\,({e:.3}-T)/{fo:.3}))",
                    e = self.end_s,
                    fo = SHADOW_FADE_OUT_S
                );
                let fout = format!("({u})*({u})*(3-2*({u}))", u = u_out);
                let i_eff = i.clamp(0.0, 1.0);
                // Panel ~48% — cukup untuk teks, tidak terlalu pekat ke tengah.
                let band_w = 0.48;
                let shade = if left {
                    format!(
                        "16+(lum(X\\,Y)-16)*(1-{i_eff:.3}*{fout}*pow(clip(({band_w}*{fin}-X/W)/max({band_w}*{fin}\\,0.01)\\,0\\,1)\\,1.05))"
                    )
                } else {
                    format!(
                        "16+(lum(X\\,Y)-16)*(1-{i_eff:.3}*{fout}*pow(clip((X/W-(1-{band_w}*{fin}))/max({band_w}*{fin}\\,0.01)\\,0\\,1)\\,1.05))"
                    )
                };
                let lum = match y_band {
                    Some((top, bot)) => format!(
                        "if(between(Y\\,{top}\\,{bot})\\,{shade}\\,lum(X\\,Y))",
                        top = top,
                        bot = bot,
                        shade = shade
                    ),
                    None => shade,
                };
                vec![format!(
                    "geq=lum='{lum}':cb='cb(X\\,Y)':cr='cr(X\\,Y)'",
                    lum = lum
                )]
            }
            // Hit frame: glitch RGB + slice (ref Poins B-roll in/out ~3 frame).
            "hit_glitch" => vec![
                format!("rgbashift=rh=-{s}:bh={s}:rv={v}:bv=-{v}", s = (8.0 + 10.0 * i).round(), v = (3.0 + 4.0 * i).round()),
                format!("eq=contrast={:.3}:brightness={:.3}:saturation={:.3}", 1.2 + 0.25 * i, -0.06 * i, 1.15 + 0.2 * i),
                format!("noise=alls={:.0}:allf=t", 12.0 + 10.0 * i),
                "vignette=angle=1.05".into(),
            ],
            "hit_flash" => vec![
                "hue=s=0".into(),
                "curves=all='0/0 0.35/0.05 0.7/0.9 1/1'".into(),
                "vignette=angle=1.0".into(),
            ],
            // Flash cut podcast (ukur ssstik): white_mix per-frame dari envelope.
            // `intensity` = mix absolut (0.06 / 0.12 / 0.24 / …), bukan skala 0–1 generik.
            "cut_flash" => {
                let mix = i.clamp(0.0, 0.35);
                vec![format!(
                    "eq=brightness={mix:.4}:contrast={c:.3}:saturation={sat:.3}",
                    mix = mix,
                    c = 1.0 + 0.15 * mix,
                    sat = 1.0 + 0.35 * mix
                )]
            }
            // Flash kuning modern (Malaka Editorial 4:3): amber -> golden yellow -> warm ivory bloom.
            "hit_flash_yellow" => vec![
                format!(
                    "colorbalance=rs={:.3}:gs={:.3}:bs={:.3}:rm={:.3}:gm={:.3}:bm={:.3}:rh={:.3}:gh={:.3}:bh={:.3}",
                    0.22 * i,
                    0.18 * i,
                    -0.30 * i,
                    0.38 * i,
                    0.32 * i,
                    -0.42 * i,
                    0.45 * i,
                    0.38 * i,
                    -0.48 * i
                ),
                format!(
                    "eq=brightness={:.3}:contrast={:.3}:saturation={:.3}",
                    0.08 + 0.28 * i,
                    1.0 + 0.06 * i,
                    1.10 + 0.35 * i
                ),
                format!("gblur=sigma={:.1}", (0.4 + 1.8 * i).clamp(0.4, 2.4)),
            ],
            // Kilatan wash oranye (Poins ~6.6s): tint → kuning → puncak → wash merah-oranye.
            "hit_flash_orange" => vec![
                format!(
                    "colorbalance=rs={:.3}:rm={:.3}:rh={:.3}:bs={:.3}:bm={:.3}:bh={:.3}",
                    0.55 * i,
                    0.42 * i,
                    0.28 * i,
                    -0.35 * i,
                    -0.28 * i,
                    -0.18 * i
                ),
                format!(
                    "eq=brightness={:.3}:contrast={:.3}:saturation={:.3}",
                    0.12 + 0.48 * i,
                    1.0 + 0.1 * i,
                    1.15 + 0.55 * i
                ),
                format!("gblur=sigma={:.1}", (0.4 + 2.2 * i).clamp(0.4, 3.0)),
            ],
            "hit_leak" => vec![
                format!(
                    "colorbalance=rs={:.3}:rm={:.3}:rh={:.3}:bs={:.3}:bm={:.3}:bh={:.3}",
                    0.45 * i, 0.35 * i, 0.25 * i, -0.3 * i, -0.25 * i, -0.15 * i
                ),
                format!("eq=brightness={:.3}:saturation={:.3}", 0.22 * i, 1.0 + 0.3 * i),
                format!("gblur=sigma={:.1}", 1.0 + 7.0 * i),
            ],
            "card_black" => vec!["drawbox=x=0:y=0:w=iw:h=ih:color=black:t=fill".into()],
            // Opening & closing lens-blur kontinu (focus-pull di awal & soft defocus di akhir).
            "opening_lens_blur" | "closing_lens_blur" => {
                vec![format!("gblur=sigma={:.1}", (i * 18.0).clamp(1.0, 22.0))]
            }
            // Flash-blur cut: blur singkat + kilatan lembut (tidak membakar frame).
            "flash_blur" => vec![
                format!("gblur=sigma={:.1}", 3.5 + 10.5 * i),
                format!("eq=brightness={:.3}:contrast={:.3}", 0.18 * i, 1.0 + 0.06 * i),
            ],
            // Flash-blur V2 (Smooth ala ssstik): defocus lensa halus + exposure lift sangat lembut.
            "flash_blur_v2" => vec![
                format!("gblur=sigma={:.1}", 2.2 + 9.8 * i),
                format!(
                    "colorbalance=rs={:.3}:rm={:.3}:bs={:.3}:bm={:.3}",
                    0.07 * i,
                    0.05 * i,
                    -0.04 * i,
                    -0.03 * i
                ),
                format!("eq=brightness={:.3}:contrast={:.3}", 0.10 * i, 1.0 + 0.04 * i),
            ],
            // Film-burn V2 (dirender via continuous optical light-leak overlay di post_text_effects).
            "film_burn_v2" => vec![format!("eq=brightness={:.3}", 0.12 * i)],
            // Film-burn pre-peak (1 frame ledakan amber-oranye hangat sebelum white blowout).
            "film_burn_warm" => vec![
                format!(
                    "colorbalance=rs={:.3}:rm={:.3}:rh={:.3}:gs={:.3}:gm={:.3}:gh={:.3}:bs={:.3}:bm={:.3}:bh={:.3}",
                    0.72 * i,
                    0.58 * i,
                    0.45 * i,
                    0.22 * i,
                    0.18 * i,
                    0.12 * i,
                    -0.55 * i,
                    -0.45 * i,
                    -0.35 * i
                ),
                format!(
                    "eq=brightness={:.3}:contrast={:.3}:saturation={:.3}",
                    0.38 * i,
                    1.0 + 0.22 * i,
                    1.0 + 0.85 * i
                ),
                format!("gblur=sigma={:.1}", (3.5 * i).clamp(1.0, 6.0)),
            ],
            // Film-burn peak (1 frame white blowout + bloom lembut).
            "film_burn_peak" => vec![
                format!(
                    "eq=brightness={:.3}:contrast={:.3}:saturation={:.3}",
                    0.85 * i,
                    1.0 + 0.35 * i,
                    (1.0 - 0.75 * i).clamp(0.15, 1.0)
                ),
                format!("gblur=sigma={:.1}", (8.0 * i).clamp(2.0, 12.0)),
            ],
            // Film-burn tail (sisa warm peach/amber bloom + lens blur yang surut cepat).
            "film_burn_tail" => vec![
                format!(
                    "colorbalance=rs={:.3}:rm={:.3}:rh={:.3}:gs={:.3}:gm={:.3}:bs={:.3}:bm={:.3}",
                    0.38 * i,
                    0.28 * i,
                    0.20 * i,
                    0.12 * i,
                    0.08 * i,
                    -0.22 * i,
                    -0.16 * i
                ),
                format!(
                    "eq=brightness={:.3}:contrast={:.3}:saturation={:.3}",
                    0.36 * i,
                    1.0 + 0.08 * i,
                    1.0 + 0.35 * i
                ),
                format!("gblur=sigma={:.1}", (8.5 * i).clamp(1.0, 12.0)),
            ],
            // Kilatan potret: blur lebih ringan + warmth.
            "flash_blur_portrait" => vec![
                format!("gblur=sigma={:.1}", 3.0 + 8.0 * i),
                format!(
                    "colorbalance=rs={:.3}:rm={:.3}:rh={:.3}",
                    0.18 * i,
                    0.12 * i,
                    0.08 * i
                ),
                format!("eq=brightness={:.3}", 0.22 * i),
            ],
            _ => Vec::new(),
        };
        parts.iter().map(|p| format!(",{p}:{en}")).collect()
    }

    /// Jika efek ini merupakan pengali luminance `geq` berpola `16 + (lum - 16) * factor`,
    /// kembalikan ekspresi `factor` (sudah termasuk band Y & jendela waktu jika ada)
    /// agar beberapa efek `geq` berurutan dapat digabung menjadi satu pass FFmpeg.
    fn geq_luminance_factor(&self) -> Option<String> {
        let i = self.intensity.clamp(0.0, 1.0);
        if i <= 0.001 {
            return None;
        }
        let p = self.preset.as_str();
        let (factor, y_band): (String, Option<(u32, u32)>) = if p == "right_shadow"
            || p.starts_with("right_shadow_fade_")
            || p.starts_with("right_shadow_band_")
        {
            let (fade, band) = parse_right_shadow_preset(p);
            let fade_expr = match fade {
                Some(s) => format!("min(1\\,T/{s:.3})"),
                None => "1".into(),
            };
            let i_eff = (i * 0.85).clamp(0.0, 0.92);
            (
                format!(
                    "max(0\\,1-{i_eff:.3}*{fade_expr}*pow(clip((X/W-0.68)/0.32\\,0\\,1)\\,1.15))"
                ),
                band,
            )
        } else if p == "side_vignette" || p.starts_with("side_vignette_band_") {
            let band = p.strip_prefix("side_vignette_band_").and_then(|rest| {
                let mut parts = rest.split('_');
                let top: u32 = parts.next()?.parse().ok()?;
                let bot: u32 = parts.next()?.parse().ok()?;
                (bot > top).then_some((top, bot))
            });
            (
                format!("(1-{i:.3}*pow(clip((abs(X/W-0.5)-0.28)/0.22\\,0\\,1)\\,1.3))"),
                band,
            )
        } else if p == "top_shadow" || p.starts_with("top_shadow_fade_") {
            let fade_s = p
                .strip_prefix("top_shadow_fade_")
                .and_then(|s| s.parse::<f64>().ok())
                .filter(|ms| *ms >= 50.0)
                .map(|ms| ms / 1000.0);
            let fade = match fade_s {
                Some(s) => format!("min(1\\,T/{s:.3})"),
                None => "1".into(),
            };
            (
                format!("(1-{i:.3}*{fade}*pow(clip((0.22-Y/H)/0.22\\,0\\,1)\\,1.15))"),
                None,
            )
        } else if p.starts_with("text_side_shadow_left") || p.starts_with("text_side_shadow_right")
        {
            use crate::caption_build::{
                SHADOW_FADE_OUT_S, SHADOW_LEFT_WIPE_S, SHADOW_RIGHT_WIPE_S,
            };
            let left = p.contains("shadow_left");
            let band = parse_text_side_shadow_band(p);
            let wipe = if left {
                SHADOW_LEFT_WIPE_S
            } else {
                SHADOW_RIGHT_WIPE_S
            };
            let u_in = format!(
                "min(1\\,max(0\\,(T-{s:.3})/{w:.3}))",
                s = self.start_s,
                w = wipe
            );
            let fin = format!("({u_in})*({u_in})*(3-2*({u_in}))");
            let u_out = format!(
                "min(1\\,max(0\\,({e:.3}-T)/{fo:.3}))",
                e = self.end_s,
                fo = SHADOW_FADE_OUT_S
            );
            let fout = format!("({u_out})*({u_out})*(3-2*({u_out}))");
            let i_eff = i.clamp(0.0, 1.0);
            let band_w = 0.48;
            let raw = if left {
                format!(
                    "(1-{i_eff:.3}*{fout}*pow(clip(({band_w}*{fin}-X/W)/max({band_w}*{fin}\\,0.01)\\,0\\,1)\\,1.05))"
                )
            } else {
                format!(
                    "(1-{i_eff:.3}*{fout}*pow(clip((X/W-(1-{band_w}*{fin}))/max({band_w}*{fin}\\,0.01)\\,0\\,1)\\,1.05))"
                )
            };
            (raw, band)
        } else {
            return None;
        };

        let banded = match y_band {
            Some((top, bot)) => format!("if(between(Y\\,{top}\\,{bot})\\,{factor}\\,1)"),
            None => factor,
        };
        let timed = if self.end_s > self.start_s {
            format!(
                "if(between(T\\,{:.3}\\,{:.3})\\,{banded}\\,1)",
                self.start_s, self.end_s
            )
        } else {
            banded
        };
        Some(timed)
    }
}

/// Gabungkan seluruh efek `geq` luminance-multiplier dalam satu daftar efek menjadi
/// satu filter `geq` tunggal (`16+(lum(X,Y)-16)*(f1)*(f2)...`) tanpa mengubah urutan
/// atau hasil visual efek lainnya.
fn append_effects_merged(out: &mut String, effects: &[TimedEffect]) {
    let mut geq_factors: Vec<String> = Vec::new();
    let mut geq_sources: Vec<&TimedEffect> = Vec::new();
    for fx in effects {
        if let Some(f) = fx.geq_luminance_factor() {
            geq_factors.push(f);
            geq_sources.push(fx);
        } else {
            out.push_str(&fx.filter_chain());
        }
    }
    if geq_sources.len() == 1 {
        out.push_str(&geq_sources[0].filter_chain());
    } else if geq_sources.len() > 1 {
        let combined = geq_factors.join("*");
        out.push_str(&format!(
            ",geq=lum='16+(lum(X\\,Y)-16)*({combined})':cb='cb(X\\,Y)':cr='cr(X\\,Y)'"
        ));
    }
}

/// Video/foto tambahan (B-roll, stiker) dari track Media timeline; waktu relatif awal klip (detik).
#[derive(Debug, Clone, PartialEq)]
pub struct MediaOverlay {
    pub path: PathBuf,
    pub is_video: bool,
    /// "full" | "card" | "pip" | "sticker" | "grid" | "behind" (melayang di belakang kepala; butuh person-matte).
    pub mode: String,
    /// Card: "black" | "white" | "blur" | "none". Grid: posisi B-roll "left" | "right" | "top" | "bottom".
    pub bg: String,
    /// "none" | "bw" | "vintage".
    pub look: String,
    /// "none" | "fade" | "zoom" | "flash".
    pub transition: String,
    /// Titik tengah elemen (fraksi kanvas).
    pub x: f64,
    pub y: f64,
    /// Lebar elemen sebagai fraksi lebar kanvas (card/pip/sticker/behind).
    pub scale: f64,
    /// Tinggi elemen sebagai fraksi tinggi kanvas. `None` = turunan dari `scale` (kompat lama).
    pub scale_y: Option<f64>,
    /// Crop lebar (horizontal) tengah sumber 0..0.4 (memperbesar isi / memotong tepi).
    pub crop: f64,
    /// Crop tinggi (vertikal) 0..0.4; `None` = ikut `crop` (kompat lama).
    pub crop_y: Option<f64>,
    /// Zoom isi dalam bingkai Belakang: 1.0 = cover, <1 zoom out, >1 zoom in (0.50–2.00).
    pub content_zoom: f64,
    /// Ambang 0..0.60 (fraksi 0–255): titik hitam untuk `screen`, cutoff alpha untuk `luma`.
    pub luma_cutoff: f64,
    /// Mode Belakang: "screen" | "luma" | "alpha" | "normal" | "backdrop" (ganti latar solid).
    pub blend: String,
    /// Kepekatan aset Belakang 0.10..1.0 (default 0.92).
    pub opacity: f64,
    pub start_s: f64,
    pub end_s: f64,
    /// Posisi mulai di dalam file video sumber media.
    pub src_in_s: f64,
}

pub const MEDIA_MODES: &[&str] = &["full", "card", "pip", "sticker", "grid", "behind"];

/// Transform mode Belakang: Lebar/Tinggi = bingkai viewport, bukan stretch mentah.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BehindTransform {
    /// Slider Lebar (fraksi lebar kanvas).
    pub box_w_frac: f64,
    /// Slider Tinggi (fraksi tinggi kanvas).
    pub box_h_frac: f64,
    /// Slider Crop lebar 0..0.40 → zoom horizontal.
    pub crop_frac: f64,
    /// Slider Crop tinggi 0..0.40 → zoom vertikal.
    pub crop_y_frac: f64,
    /// Zoom isi klip 0.50–2.00 (1.0 = cover penuh bingkai).
    pub content_zoom: f64,
    /// Titik tengah aset (bukan pojok kiri-atas).
    pub center_x: f64,
    pub center_y: f64,
}

/// Hasil resolve: kotak genap + offset center-anchored di kanvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedBehindRect {
    pub box_w: u32,
    pub box_h: u32,
    /// Target scale cover (+ crop zoom) sebelum crop ke box — untuk FFmpeg tanpa probe sumber.
    pub cover_w: u32,
    pub cover_h: u32,
    pub offset_x: i32,
    pub offset_y: i32,
}

impl BehindTransform {
    pub fn from_overlay(m: &MediaOverlay) -> Self {
        // Lebar boleh 100% (mentok kanan-kiri); tinggi independen saat kunci rasio mati.
        let box_w = m.scale.clamp(0.15, 1.0);
        let box_h = m
            .scale_y
            .unwrap_or(0.65)
            .clamp(0.10, 1.0);
        let crop = m.crop.clamp(0.0, 0.40);
        Self {
            box_w_frac: box_w,
            box_h_frac: box_h,
            crop_frac: crop,
            crop_y_frac: m.crop_y.unwrap_or(crop).clamp(0.0, 0.40),
            content_zoom: m.content_zoom.clamp(0.50, 2.00),
            center_x: m.x.clamp(0.0, 1.0),
            center_y: m.y.clamp(0.0, 1.0),
        }
    }

    /// Cover × crop-zoom × content_zoom, pivot di pusat.
    /// `content_zoom` < 1 → cover lebih kecil dari box (zoom out; pad di FFmpeg).
    pub fn resolve(&self, canvas_w: u32, canvas_h: u32) -> ResolvedBehindRect {
        let w_frac = self.box_w_frac.clamp(0.15, 1.0);
        let h_frac = self.box_h_frac.clamp(0.10, 1.0);
        let box_w = even(canvas_w as f64 * w_frac).max(16).min(canvas_w);
        let box_h = even(canvas_h as f64 * h_frac).max(16).min(canvas_h);
        let z = self.content_zoom.clamp(0.50, 2.00);
        let zoom_x = (1.0 / (1.0 - self.crop_frac.clamp(0.0, 0.40))) * z;
        let zoom_y = (1.0 / (1.0 - self.crop_y_frac.clamp(0.0, 0.40))) * z;
        let cover_w = even(box_w as f64 * zoom_x).max(16);
        let cover_h = even(box_h as f64 * zoom_y).max(16);
        let half_w = box_w as f64 / 2.0;
        let half_h = box_h as f64 / 2.0;
        let max_cx = (canvas_w as f64 - half_w).max(half_w);
        let max_cy = (canvas_h as f64 - half_h).max(half_h);
        let cx = (canvas_w as f64 * self.center_x).clamp(half_w, max_cx);
        let cy = (canvas_h as f64 * self.center_y).clamp(half_h, max_cy);
        ResolvedBehindRect {
            box_w,
            box_h,
            cover_w,
            cover_h,
            offset_x: (cx - half_w).round() as i32,
            offset_y: (cy - half_h).round() as i32,
        }
    }
}

/// True bila edit_spec punya media mode `behind` yang sudah diisi file.
pub fn edit_has_behind_media(spec: &serde_json::Value) -> bool {
    behind_media_span(spec, 0.0, f64::MAX).is_some()
}

/// Union rentang media `behind` (detik relatif ke `video_start_abs_s` di file hasil render).
/// `start_ms`/`end_ms` di edit_spec = ms absolut sumber.
pub fn behind_media_span(
    spec: &serde_json::Value,
    video_start_abs_s: f64,
    duration_s: f64,
) -> Option<(f64, f64)> {
    let spans = behind_media_spans(spec, video_start_abs_s, duration_s);
    Some((spans.first()?.0, spans.last()?.1))
}

/// Rentang media `behind` terurut; yang bersentuhan/berjarak < `0.5` s digabung.
pub fn behind_media_spans(
    spec: &serde_json::Value,
    video_start_abs_s: f64,
    duration_s: f64,
) -> Vec<(f64, f64)> {
    let Some(list) = spec.pointer("/timeline_segments/media").and_then(|l| l.as_array()) else {
        return Vec::new();
    };
    let mut spans: Vec<(f64, f64)> = Vec::new();
    for seg in list {
        if seg.get("mode").and_then(|m| m.as_str()) != Some("behind") {
            continue;
        }
        let file = seg.get("file").and_then(|f| f.as_str()).unwrap_or("").trim();
        if file.is_empty() {
            continue;
        }
        let (Some(s), Some(e)) = (
            seg.get("start_ms").and_then(|v| v.as_f64()),
            seg.get("end_ms").and_then(|v| v.as_f64()),
        ) else {
            continue;
        };
        let s = (s / 1000.0 - video_start_abs_s).clamp(0.0, duration_s);
        let e = (e / 1000.0 - video_start_abs_s).clamp(0.0, duration_s);
        if e - s < 0.05 {
            continue;
        }
        spans.push((s, e));
    }
    merge_spans(spans, 0.5)
}

/// Urutkan lalu gabungkan rentang yang jaraknya <= `gap` detik.
pub fn merge_spans(mut spans: Vec<(f64, f64)>, gap: f64) -> Vec<(f64, f64)> {
    spans.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut out: Vec<(f64, f64)> = Vec::new();
    for (s, e) in spans {
        match out.last_mut() {
            Some(last) if s <= last.1 + gap => last.1 = last.1.max(e),
            _ => out.push((s, e)),
        }
    }
    out
}

/// Close footage dari `edit_spec.close_footage`: file di `media_dir` + durasi detik.
/// Dipakai untuk append setelah render utama (bukan overlay di dalam klip).
pub fn close_footage_tail(spec: &serde_json::Value, media_dir: &Path) -> Option<(std::path::PathBuf, f64)> {
    let cf = spec.get("close_footage")?;
    if cf.get("enabled").and_then(|v| v.as_bool()) != Some(true) {
        return None;
    }
    let file = cf.get("file").and_then(|v| v.as_str())?.trim();
    if file.is_empty() || file.contains(['/', '\\']) || file.contains("..") {
        return None;
    }
    let path = media_dir.join(file);
    if !path.is_file() {
        return None;
    }
    let dur_s = cf
        .get("duration_ms")
        .and_then(|v| v.as_f64())
        .map(|ms| ms / 1000.0)
        .unwrap_or(5.0)
        .clamp(0.5, 120.0);
    Some((path, dur_s))
}

/// Hook footage dari `edit_spec.hook_footage`: file di `media_dir` + durasi detik.
/// Dipakai untuk prepend di depan render utama (cold open visual).
pub fn hook_footage_head(spec: &serde_json::Value, media_dir: &Path) -> Option<(std::path::PathBuf, f64)> {
    let hf = spec.get("hook_footage")?;
    if hf.get("enabled").and_then(|v| v.as_bool()) != Some(true) {
        return None;
    }
    let file = hf.get("file").and_then(|v| v.as_str())?.trim();
    if file.is_empty() || file.contains(['/', '\\']) || file.contains("..") {
        return None;
    }
    let path = media_dir.join(file);
    if !path.is_file() {
        return None;
    }
    let dur_s = hf
        .get("duration_ms")
        .and_then(|v| v.as_f64())
        .map(|ms| ms / 1000.0)
        .unwrap_or(3.0)
        .clamp(0.5, 12.0);
    Some((path, dur_s))
}

/// Cold open dari potongan transkrip di sumber: `edit_spec.cold_open` {enabled, start_ms, end_ms}.
/// Mengembalikan (start_s, end_s) absolut di video sumber.
///
/// `timeline_only` / `enabled != true` = penanda Hook di detik pembuka (angle/grid),
/// bukan intro mentah yang di-prepend.
pub fn cold_open_range(spec: &serde_json::Value) -> Option<(f64, f64)> {
    let co = spec.get("cold_open")?;
    if co.get("enabled").and_then(|v| v.as_bool()) != Some(true) {
        return None;
    }
    if co.get("timeline_only").and_then(|v| v.as_bool()) == Some(true) {
        return None;
    }
    let start_ms = co.get("start_ms").and_then(|v| v.as_f64())?;
    let end_ms = co.get("end_ms").and_then(|v| v.as_f64())?;
    let start_s = (start_ms / 1000.0).max(0.0);
    let end_s = (end_ms / 1000.0).max(start_s + 0.5);
    let dur = end_s - start_s;
    if !(1.0..=4.0).contains(&dur) {
        return None;
    }
    Some((start_s, end_s))
}

impl MediaOverlay {
    /// Baca `edit_spec.timeline_segments.media` (ms absolut sumber). Segmen tanpa `file` (slot rekomendasi AI) diabaikan.
    /// `file` hanya nama file di dalam `media_dir`; path dengan pemisah folder ditolak.
    pub fn from_edit_spec(spec: &serde_json::Value, media_dir: &Path, clip_start_s: f64, clip_dur_s: f64) -> Vec<Self> {
        if spec.get("media_enabled").and_then(|v| v.as_bool()) == Some(false) {
            return Vec::new();
        }
        let Some(list) = spec.pointer("/timeline_segments/media").and_then(|e| e.as_array()) else {
            return Vec::new();
        };
        let text = |seg: &serde_json::Value, k: &str, allowed: &[&str], def: &str| -> String {
            seg.get(k)
                .and_then(|v| v.as_str())
                .filter(|s| allowed.contains(s))
                .unwrap_or(def)
                .to_string()
        };
        list.iter()
            .filter_map(|seg| {
                let file = seg.get("file")?.as_str()?.trim();
                if file.is_empty() || file.contains(['/', '\\']) || file.contains("..") {
                    return None;
                }
                // Close footage di-append setelah render utama — jangan overlay di dalam klip
                // (itu yang memotong/menimpa detik terakhir video).
                let id = seg.get("id").and_then(|v| v.as_str()).unwrap_or("");
                if id.starts_with("__close_")
                    || id.starts_with("__hook_")
                    || seg.get("brand").and_then(|v| v.as_str()) == Some("close_footage")
                    || seg.get("brand").and_then(|v| v.as_str()) == Some("hook_footage")
                {
                    return None;
                }
                let a = seg.get("start_ms")?.as_f64()? / 1000.0 - clip_start_s;
                let b = seg.get("end_ms")?.as_f64()? / 1000.0 - clip_start_s;
                let (a0, b) = (a.max(0.0), b.min(clip_dur_s));
                if b - a0 <= 0.05 {
                    return None;
                }
                let is_video = seg.get("kind").and_then(|v| v.as_str()) == Some("video");
                let mode = text(seg, "mode", MEDIA_MODES, "full");
                let default_scale = match mode.as_str() {
                    "card" => 0.86,
                    "pip" => 0.46,
                    "sticker" => 0.55,
                    // Grid: fraksi kanvas untuk sel B-roll.
                    "grid" => 0.5,
                    // Belakang: full-width editorial backdrop di belakang kepala.
                    "behind" => 1.0,
                    _ => 1.0,
                };
                let num = |k: &str, def: f64, lo: f64, hi: f64| {
                    seg.get(k).and_then(|v| v.as_f64()).unwrap_or(def).clamp(lo, hi)
                };
                let src_in = num("src_in_ms", 0.0, 0.0, 1e9) / 1000.0;
                let default_x = if mode == "behind" { 0.5 } else { 0.5 };
                let default_y = match mode.as_str() {
                    "pip" => 0.3,
                    "behind" => 0.32,
                    _ => 0.5,
                };
                let (x, y, scale) = {
                    let x = num("x", default_x, 0.0, 1.0);
                    let y = num("y", default_y, 0.0, 1.0);
                    let scale = match mode.as_str() {
                        "behind" => num("scale", default_scale, 0.15, 1.0),
                        "grid" => num("scale", default_scale, 0.35, 0.65),
                        // Sticker/watermark boleh >1 agar cocok dengan slider Editor.
                        "sticker" => num("scale", default_scale, 0.08, 1.5),
                        _ => num("scale", default_scale, 0.1, 1.0),
                    };
                    (x, y, scale)
                };
                let bg = if mode == "grid" {
                    text(seg, "bg", &["left", "right", "top", "bottom"], "right")
                } else {
                    text(seg, "bg", &["black", "white", "blur", "none"], "black")
                };
                Some(Self {
                    path: media_dir.join(file),
                    is_video,
                    bg,
                    look: text(seg, "look", &["none", "bw", "vintage"], "none"),
                    transition: text(
                        seg,
                        "transition",
                        &["none", "fade", "zoom", "flash"],
                        if mode == "full" {
                            "flash"
                        } else if mode == "behind" || mode == "grid" {
                            "fade"
                        } else {
                            "zoom"
                        },
                    ),
                    x,
                    y,
                    scale,
                    scale_y: {
                        let raw = seg.get("scale_y").and_then(|v| v.as_f64());
                        if mode == "behind" {
                            Some(raw.unwrap_or(0.65).clamp(0.10, 1.0))
                        } else {
                            raw.map(|v| v.clamp(0.15, 1.0))
                        }
                    },
                    crop: num("crop", 0.0, 0.0, 0.40),
                    crop_y: seg.get("crop_y").and_then(|v| v.as_f64()).map(|v| v.clamp(0.0, 0.40)),
                    content_zoom: num("content_zoom", 1.0, 0.50, 2.00),
                    luma_cutoff: num("luma_cutoff", 0.22, 0.0, 0.60),
                    blend: text(seg, "blend", &["screen", "luma", "alpha", "normal", "backdrop"], "screen"),
                    opacity: num("opacity", 0.92, 0.10, 1.0),
                    mode,
                    // Segmen yang terpotong awal klip melanjutkan dari posisi yang sesuai di videonya
                    src_in_s: src_in + (a0 - a),
                    start_s: a0,
                    end_s: b,
                })
            })
            .collect()
    }
}

/// Input FFmpeg untuk satu media overlay (argumen sebelum `-i` + path).
#[derive(Debug, Clone, PartialEq)]
pub struct MediaInput {
    pub args: Vec<String>,
    pub path: PathBuf,
}

#[allow(clippy::too_many_arguments)]
/// Rantai filter satu media: hasil berlabel `[{out}]` yang di-overlay di atas `[{base}]`.
fn media_chains(m: &MediaOverlay, input_idx: usize, base: &str, out: &str, a: f64, b: f64, w: u32, h: u32, frame_h: Option<u32>, chains: &mut Vec<String>) {
    let d = (b - a).max(0.05);
    let fh = frame_h.unwrap_or(h);
    let tag = format!("md{input_idx}");
    let look = match m.look.as_str() {
        "bw" => ",hue=s=0,eq=contrast=1.18:brightness=-0.02",
        "vintage" => ",hue=s=0.2,curves=preset=vintage,noise=alls=14:allf=t,vignette=angle=0.9",
        _ => "",
    };
    let fps = if m.is_video { ",fps=30" } else { "" };
    let head = format!("[{input_idx}:v]setpts=PTS-STARTPTS+{a:.4}/TB{fps}{look}");
    let zoom_in = m.transition == "zoom";
    // Gerak pelan foto (Ken Burns) + sentakan zoom di awal untuk elemen sepenuh frame
    let full_zoom = {
        let mut z = Vec::new();
        // max(0,t-a): sebelum jendela overlay, faktor tetap ≥1 agar crop {w}x{fh}
        // tidak gagal saat FFmpeg configure (t≈0).
        if !m.is_video {
            z.push(format!("(1+0.07*max(0\\,t-{a:.3})/{d:.3})"));
        }
        if zoom_in {
            z.push(format!("(1+0.16*max(0\\,1-(t-{a:.3})/0.35))"));
        }
        (!z.is_empty()).then(|| {
            let z = z.join("*");
            format!(",scale=w='trunc({w}*{z}/2)*2':h='trunc({fh}*{z}/2)*2':eval=frame,crop={w}:{fh}")
        })
    };
    let even_fit = "scale=trunc(iw/2)*2:trunc(ih/2)*2";
    let bw = even(w as f64 * m.scale);
    // Sticker/watermark: tinggi ikut rasio sumber (bukan kotak 0.62 tetap).
    // PNG full-frame 9:16 (mis. banner watermark) sebelumnya dipaksa muat ke
    // tinggi 62% kanvas → mengecil meski scale=1.0; Live Flutter memakai lebar×scale.
    let bh = even(h as f64 * match m.mode.as_str() {
        "sticker" => m.scale.clamp(0.08, 1.5),
        "behind" => m
            .scale_y
            .unwrap_or_else(|| (0.48 + m.scale * 0.40).clamp(0.50, 0.88)),
        _ => m.scale_y.unwrap_or(0.8),
    });
    let y_expr = format!("clip({h}*{:.3}-ih/2\\,0\\,oh-ih)", m.y);
    // Behind: hormati Transisi masuk (fade/zoom/flash/potong).
    let fade = if m.mode == "behind" {
        match m.transition.as_str() {
            "none" => String::new(),
            "fade" | "zoom" | "flash" | _ => {
                let din = ((b - a) * 0.16).clamp(0.35, 0.60);
                let dout = ((b - a) * 0.14).clamp(0.30, 0.50);
                format!(
                    ",fade=t=in:st={a:.3}:d={din:.3}:alpha=1,fade=t=out:st={:.3}:d={dout:.3}:alpha=1",
                    (b - dout).max(a)
                )
            }
        }
    } else if m.transition == "fade" {
        format!(
            ",fade=t=in:st={a:.3}:d=0.28:alpha=1,fade=t=out:st={:.3}:d=0.25:alpha=1",
            (b - 0.25).max(a)
        )
    } else {
        String::new()
    };
    let mut overlay_xy = ("0".to_string(), "0".to_string());
    match (m.mode.as_str(), m.bg.as_str()) {
        ("full", _) => chains.push(format!(
            "{head},scale={w}:{fh}:force_original_aspect_ratio=increase:flags=lanczos,crop={w}:{fh}{}{},setsar=1,format=rgba{fade}[{out}]",
            full_zoom.unwrap_or_default(),
            if fh < h { format!(",pad={w}:{h}:0:(oh-ih)/2:color=black") } else { String::new() }
        )),
        ("card", "black" | "white") => chains.push(format!(
            "{head},scale={bw}:{bh}:force_original_aspect_ratio=decrease:flags=lanczos,{even_fit},\
             pad={w}:{h}:(ow-iw)/2:'{y_expr}':color={},setsar=1{},format=rgba{fade}[{out}]",
            m.bg,
            full_zoom.unwrap_or_default()
        )),
        ("card", "blur") => {
            chains.push(format!("{head},split[{tag}b][{tag}f]"));
            chains.push(format!(
                "[{tag}b]scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h},boxblur=24:2,eq=brightness=-0.12[{tag}bg]"
            ));
            chains.push(format!(
                "[{tag}f]scale={bw}:{bh}:force_original_aspect_ratio=decrease:flags=lanczos,{even_fit}[{tag}fg]"
            ));
            chains.push(format!(
                "[{tag}bg][{tag}fg]overlay=(W-w)/2:'clip({h}*{:.3}-h/2\\,0\\,H-h)',setsar=1{},format=rgba{fade}[{out}]",
                m.y,
                full_zoom.unwrap_or_default()
            ));
        }
        ("grid", _) => {
            // Split clip asli + B-roll: hstack/vstack menutupi frame penuh selama enable.
            let frac = m.scale.clamp(0.35, 0.65);
            let layout = match m.bg.as_str() {
                "left" | "top" | "bottom" => m.bg.as_str(),
                _ => "right",
            };
            let (spk_w, spk_h, br_w, br_h) = match layout {
                "left" | "right" => {
                    let br_w = even(w as f64 * frac).clamp(16, w.saturating_sub(16));
                    let spk_w = even(w.saturating_sub(br_w) as f64).clamp(16, w.saturating_sub(16));
                    // Pastikan jumlah genap = lebar kanvas (hindari pad yang merusak rasio).
                    let br_w = if spk_w + br_w > w {
                        w.saturating_sub(spk_w).max(16)
                    } else if spk_w + br_w < w {
                        w.saturating_sub(spk_w).max(16)
                    } else {
                        br_w
                    };
                    (spk_w, h, br_w, h)
                }
                _ => {
                    let br_h = even(h as f64 * frac).clamp(16, h.saturating_sub(16));
                    let spk_h = even(h.saturating_sub(br_h) as f64).clamp(16, h.saturating_sub(16));
                    let br_h = if spk_h + br_h != h {
                        h.saturating_sub(spk_h).max(16)
                    } else {
                        br_h
                    };
                    (w, spk_h, w, br_h)
                }
            };
            let grid_fade = if m.transition == "none" {
                String::new()
            } else {
                fade.clone()
            };
            // Cover-crop tiap sel (rgba + dimensi genap) lalu hstack/vstack.
            chains.push(format!(
                "{head},format=rgba,\
                 scale={br_w}:{br_h}:force_original_aspect_ratio=increase:flags=lanczos,\
                 crop={br_w}:{br_h},setsar=1{grid_fade}[{out}br]"
            ));
            chains.push(format!("[{base}]split[{out}bk][{out}bs]"));
            chains.push(format!(
                "[{out}bs]format=rgba,\
                 scale={spk_w}:{spk_h}:force_original_aspect_ratio=increase:flags=lanczos,\
                 crop={spk_w}:{spk_h},setsar=1[{out}spk]"
            ));
            let stack = match layout {
                "left" => format!("[{out}br][{out}spk]hstack=inputs=2[{out}row]"),
                "top" => format!("[{out}br][{out}spk]vstack=inputs=2[{out}row]"),
                "bottom" => format!("[{out}spk][{out}br]vstack=inputs=2[{out}row]"),
                _ => format!("[{out}spk][{out}br]hstack=inputs=2[{out}row]"),
            };
            chains.push(stack);
            chains.push(format!(
                "[{out}row]scale={w}:{h}:flags=lanczos,format=rgba,setsar=1[{out}]"
            ));
            let flash = if m.transition == "flash" {
                format!(
                    ",drawbox=x=0:y=0:w=iw:h=ih:color=white@0.85:t=fill:enable='between(t\\,{:.3}\\,{:.3})'",
                    (a - 0.03).max(0.0),
                    a + 0.1
                )
            } else {
                String::new()
            };
            chains.push(format!(
                "[{out}bk][{out}]overlay=x=0:y=0:eval=frame:eof_action=pass:\
                 enable='between(t\\,{a:.3}\\,{b:.3})'{flash}[{out}o]"
            ));
            return;
        }
        ("behind", _) => {
            // Blend per aset: screen (default, hitam hilang tanpa threshold), luma (alpha dari
            // kecerahan), alpha (PNG/video ber-alpha), normal. Person-matte menaruh orang di depan.
            let bt = BehindTransform::from_overlay(m);
            let rect = bt.resolve(w, h);
            let full_w = bt.box_w_frac >= 0.95;
            let drift_x = if full_w { 0 } else { (w as f64 * 0.008).round() as i32 };
            let drift_y = (h as f64 * 0.006).round() as i32;
            let cutoff = (m.luma_cutoff.clamp(0.0, 0.60) * 255.0).round() as i32;
            let range = (235 - cutoff).max(50);
            let side = if full_w {
                "1".to_string()
            } else {
                "clip(X/(W*0.10)\\,0\\,1)*clip((W-1-X)/(W*0.10)\\,0\\,1)".to_string()
            };
            let edge = format!("{side}*pow(clip(1-Y/H\\,0\\,1)\\,1.6)");
            let keep_rgb = "r='r(X\\,Y)':g='g(X\\,Y)':b='b(X\\,Y)'";
            let op = format!("{:.3}", m.opacity.clamp(0.10, 1.0));
            let prep = match m.blend.as_str() {
                "luma" => format!(
                    ",hue=s=0,eq=contrast=1.85:brightness=-0.20,gblur=sigma=2.2,format=rgba,\
                     geq=r='240':g='240':b='235':\
                     a='st(0\\,max(max(r(X\\,Y)\\,g(X\\,Y))\\,b(X\\,Y)));\
                     st(1\\,pow(clip((ld(0)-{cutoff})/{range}\\,0\\,1)\\,1.3));\
                     255*{op}*ld(1)*{edge}'"
                ),
                "alpha" => format!(",format=rgba,geq={keep_rgb}:a='alpha(X\\,Y)*{op}*{edge}'"),
                // Latar editorial: gelap tembus (key luma lembut), warna asli tetap, blur DOF tipis.
                // Orang di depan dari person-matte, jadi aset boleh pekat di belakang kepala.
                "backdrop" => {
                    let blur = (w as f64 / 1080.0 * 1.6).max(0.6);
                    let hi = cutoff + 90;
                    format!(
                        ",eq=brightness=-0.04:saturation=0.85,gblur=sigma={blur:.2},format=rgba,\
                         geq={keep_rgb}:\
                         a='st(0\\,clip((max(max(r(X\\,Y)\\,g(X\\,Y))\\,b(X\\,Y))-{cutoff})/{span}\\,0\\,1));\
                         255*{op}*ld(0)*ld(0)*(3-2*ld(0))*{edge}'",
                        span = hi - cutoff
                    )
                }
                "normal" => format!(",format=rgba,geq={keep_rgb}:a='255*{op}*{edge}'"),
                // Screen: titik hitam (Ambang) menenggelamkan abu gelap ke hitam murni.
                _ => {
                    let bp = cutoff.min(200);
                    let lut = format!("clip((val-{bp})*255/{}\\,0\\,255)", 255 - bp);
                    format!(
                        ",gblur=sigma=1.2,lutrgb=r='{lut}':g='{lut}':b='{lut}',format=rgba,\
                         geq={keep_rgb}:a='255*{op}*{edge}'"
                    )
                }
            };
            // Pangkas bila melebihi bingkai, pad bila lebih kecil — fokus isi mengikuti x/y
            // (sama Live OverflowBox alignment), bukan selalu pusat.
            let fx = bt.center_x.clamp(0.0, 1.0);
            let fy = bt.center_y.clamp(0.0, 1.0);
            let fit = format!(
                "crop='min(iw\\,{bw})':'min(ih\\,{bh})':\
                 '(iw-min(iw\\,{bw}))*{fx}':'(ih-min(ih\\,{bh}))*{fy}',\
                 pad={bw}:{bh}:(ow-iw)*{fx}:(oh-ih)*{fy}:black@0",
                bw = rect.box_w,
                bh = rect.box_h,
                fx = fx,
                fy = fy,
            );
            chains.push(format!(
                "{head},format=rgba,\
                 scale={cw}:{ch}:force_original_aspect_ratio=increase:flags=lanczos,\
                 {fit},\
                 scale=trunc(iw/2)*2:trunc(ih/2)*2{prep},setsar=1{fade}[{out}]",
                cw = rect.cover_w,
                ch = rect.cover_h,
            ));
            let ox = format!("{}+{drift_x}*sin((t-{a:.3})*0.85)", rect.offset_x);
            let oy = format!("{}+{drift_y}*sin((t-{a:.3})*0.70+1.1)", rect.offset_y);
            if !matches!(m.blend.as_str(), "luma" | "alpha" | "normal" | "backdrop") {
                // Screen asli butuh kanvas penuh: aset di atas hitam (alpha → premultiplied),
                // lalu blend RGB dengan base. Hitam = tidak mengubah base.
                chains.push(format!("[{base}]split[{out}b1][{out}b2]"));
                chains.push(format!(
                    "[{out}b2]drawbox=x=0:y=0:w=iw:h=ih:color=black:t=fill[{out}k]"
                ));
                chains.push(format!(
                    "[{out}k][{out}]overlay=x='{ox}':y='{oy}':eval=frame:eof_action=pass:\
                     enable='between(t\\,{a:.3}\\,{b:.3})',format=gbrp[{out}s]"
                ));
                chains.push(format!("[{out}b1]format=gbrp[{out}g]"));
                chains.push(format!(
                    "[{out}g][{out}s]blend=all_mode=screen,format=yuv420p[{out}o]"
                ));
                return;
            }
            overlay_xy = (ox, oy);
        }
        (mode, _) => {
            let border = if mode == "pip" { ",pad=iw+16:ih+16:8:8:color=white" } else { "" };
            let pop = if zoom_in {
                format!(",scale=w='trunc(iw*min(1\\,0.72+0.28*(t-{a:.3})/0.22)/2)*2':h=-2:eval=frame")
            } else {
                String::new()
            };
            // Sticker: kunci ke LEBAR (scale×kanvas), tinggi otomatis — parity Live Flutter.
            // Pip/card tetap pakai kotak bw×bh + decrease.
            let scale_filter = if mode == "sticker" {
                format!("scale={bw}:-2:flags=lanczos")
            } else {
                format!(
                    "scale={bw}:{bh}:force_original_aspect_ratio=decrease:flags=lanczos"
                )
            };
            chains.push(format!(
                "{head},format=rgba,{scale_filter},{even_fit}{border}{pop},setsar=1{fade}[{out}]"
            ));
            overlay_xy = (format!("{w}*{:.3}-w/2", m.x), format!("{h}*{:.3}-h/2", m.y));
        }
    }
    let flash = if m.transition == "flash" {
        format!(",drawbox=x=0:y=0:w=iw:h=ih:color=white@0.85:t=fill:enable='between(t\\,{:.3}\\,{:.3})'", (a - 0.03).max(0.0), a + 0.1)
    } else {
        String::new()
    };
    chains.push(format!(
        "[{base}][{out}]overlay=x='{}':y='{}':eval=frame:eof_action=pass:enable='between(t\\,{a:.3}\\,{b:.3})'{flash}[{out}o]",
        overlay_xy.0, overlay_xy.1
    ));
}

/// Angle kamera manual dari tab Angle editor (`edit_spec.reframe`), waktu relatif awal klip (detik).
/// `x`/`y` = pusat pandangan di frame sumber (0..1); `zoom` >= 1 memperbesar dari jendela 9:16 penuh.
/// Di rentangnya, angle ini menggantikan face follow dan offset kamera AI; zoom beat AI tetap dikalikan.
#[derive(Debug, Clone, PartialEq)]
pub struct ManualAngle {
    pub start_s: f64,
    pub end_s: f64,
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
    /// Layout split atas-bawah: (x, y, zoom) panel bawah; panel atas memakai `x`/`y`/`zoom`.
    pub split: Option<(f64, f64, f64)>,
}

impl ManualAngle {
    /// Baca `edit_spec.reframe` (`[{start_ms, end_ms, x, y, zoom}]`, ms absolut sumber).
    pub fn from_edit_spec(spec: &serde_json::Value, clip_start_s: f64, clip_dur_s: f64) -> Vec<Self> {
        let Some(list) = spec.get("reframe").and_then(|v| v.as_array()) else {
            return Vec::new();
        };
        let num = |seg: &serde_json::Value, k: &str, d: f64| seg.get(k).and_then(|v| v.as_f64()).filter(|v| v.is_finite()).unwrap_or(d);
        let mut out: Vec<Self> = list
            .iter()
            .filter_map(|seg| {
                let a = seg.get("start_ms")?.as_f64()? / 1000.0 - clip_start_s;
                let b = seg.get("end_ms")?.as_f64()? / 1000.0 - clip_start_s;
                let (a, b) = (a.max(0.0), b.min(clip_dur_s));
                let split = (seg.get("layout").and_then(|v| v.as_str()) == Some("split")).then(|| {
                    (
                        num(seg, "x2", 0.7).clamp(0.0, 1.0),
                        num(seg, "y2", 0.5).clamp(0.0, 1.0),
                        num(seg, "zoom2", 1.0).clamp(1.0, 4.0),
                    )
                });
                (b - a > 0.05).then(|| Self {
                    start_s: a,
                    end_s: b,
                    x: num(seg, "x", 0.5).clamp(0.0, 1.0),
                    y: num(seg, "y", 0.5).clamp(0.0, 1.0),
                    zoom: num(seg, "zoom", 1.0).clamp(1.0, 4.0),
                    split,
                })
            })
            .collect();
        out.sort_by(|p, q| p.start_s.partial_cmp(&q.start_s).unwrap_or(std::cmp::Ordering::Equal));
        out
    }
}

/// `orig` diganti nilai konstan di tiap rentang (rentang pertama yang cocok menang).
fn override_expr(orig: String, ranges: &[(f64, f64, f64)]) -> String {
    if ranges.len() <= 16 {
        return ranges.iter().rev().fold(orig, |e, (a, b, v)| {
            format!("if(between(t\\,{a:.3}\\,{b:.3})\\,{v:.4}\\,{e})")
        });
    }
    let mut cuts: Vec<f64> = ranges.iter().flat_map(|(a, b, _)| [*a, *b]).collect();
    cuts.sort_by(|p, q| p.partial_cmp(q).unwrap_or(std::cmp::Ordering::Equal));
    cuts.dedup_by(|p, q| (*p - *q).abs() < 1e-6);
    let pick = |t: f64| ranges.iter().find(|(a, b, _)| t >= *a && t <= *b).map(|r| r.2);
    let mut pieces: Vec<(f64, Option<f64>)> = vec![(f64::NEG_INFINITY, None)];
    for (i, c) in cuts.iter().enumerate() {
        let v = cuts.get(i + 1).and_then(|n| pick((c + n) / 2.0));
        if pieces.last().map(|p| p.1) != Some(v) {
            pieces.push((*c, v));
        }
    }
    let flag: Vec<(f64, String)> =
        pieces.iter().map(|(t, v)| (*t, if v.is_some() { "1".into() } else { "0".into() })).collect();
    let val: Vec<(f64, String)> = pieces.iter().map(|(t, v)| (*t, format!("{:.4}", v.unwrap_or(0.0)))).collect();
    format!("if({}\\,{}\\,{})", piecewise_expr(&flag), piecewise_expr(&val), orig)
}

pub struct GraphParams<'a> {
    pub plan: &'a ResolvedMotionPlan,
    /// Angle manual pengguna (menggantikan reframe otomatis di rentangnya).
    pub angles: &'a [ManualAngle],
    /// Video/foto dari track Media timeline (di atas kamera & gambar scene, di bawah teks ASS).
    pub media: &'a [MediaOverlay],
    /// Efek dari track Efek timeline (bukan dari motion plan).
    pub effects: &'a [TimedEffect],
    /// SFX manual dari track Audio timeline editor.
    pub timeline_sfx: &'a [TimelineSfx],
    pub fill: BaseFill,
    pub scene: Option<&'a MotionScene>,
    pub face: Option<&'a FaceTrack>,
    pub src_size: Option<(u32, u32)>,
    pub target_w: u32,
    pub target_h: u32,
    pub duration_s: f64,
    /// Akhiran filter ASS (",ass='...'") atau string kosong.
    pub ass_suffix: &'a str,
    /// Opsional akhiran filter ASS terpisah untuk teks hero liquid-glass (`blend=all_mode=exclusion`, Malaka).
    pub glass_ass_suffix: &'a str,
    /// Posisi awal render relatif awal klip (detik). Waktu plan/scene/ASS tetap relatif awal klip.
    pub time_offset_s: f64,
    /// Rentang split-screen (detik relatif klip); hanya dipakai bila `face` berisi dua pembicara.
    pub split: &'a [(f64, f64)],
    /// Tambah keluaran `[vbase]`: video yang sama tanpa ASS, setengah resolusi
    /// (latar Live Edit motion; teks digambar ulang oleh editor).
    pub base_out: bool,
    /// Tambah keluaran `[vclean]` (resolusi penuh) bila ada media `behind` di jendela render:
    /// lapisan orang untuk `composite_behind` diambil dari sini, bukan dari video yang sudah berisi aset.
    pub clean_out: bool,
    /// Fraksi kanvas panel face untuk split Gaming (None / di luar rentang → 0.5).
    pub split_face_frac: Option<f64>,
    /// true = hstack (kiri-kanan), false = vstack (atas-bawah).
    pub split_horizontal: bool,
    /// true = face di slot pertama (atas atau kiri).
    pub split_face_first: bool,
    /// Posisi target wajah horizontal (0.5 = tengah; 0.68 = kanan untuk teks kiri).
    pub face_bias_x: f64,
    /// Jadwal lompatan bias (t_s, bias) — selang-seling teks L/R. Kosong = pakai `face_bias_x` tetap.
    pub face_bias_schedule: &'a [(f64, f64)],
}

fn even(v: f64) -> u32 {
    ((v / 2.0).round() as u32).max(1) * 2
}

/// Pita Y konten 16:9 (atau kotak) di kanvas 9:16 untuk Blur/Pad/Square — None = full frame.
fn letterbox_content_y_band(fill: BaseFill, w: u32, h: u32) -> Option<(u32, u32)> {
    let content_h = match fill {
        BaseFill::BlurFill | BaseFill::Pad(_) => even(w as f64 * 9.0 / 16.0).min(h),
        BaseFill::SquareFrame => even(w as f64).min(h),
        BaseFill::Crop | BaseFill::Frame34 | BaseFill::CardInset | BaseFill::WidescreenCard => return None,
    };
    if content_h >= h.saturating_sub(4) {
        return None;
    }
    let top = (h.saturating_sub(content_h)) / 2;
    let bot = (top + content_h).min(h.saturating_sub(1));
    (bot > top + 8).then_some((top, bot))
}

/// Cover shadow yang harus menempel di strip video aktif (bukan band blur).
/// Di BlurFill dipasang ke `[bfit]` sebelum overlay.
fn is_letterbox_fit_cover(preset: &str) -> bool {
    let p = preset.to_ascii_lowercase();
    p.starts_with("text_side_shadow")
        || p == "side_vignette"
        || p == "right_shadow"
        || p.starts_with("right_shadow_")
        || p == "top_shadow"
        || p.starts_with("top_shadow_")
}

/// `right_shadow` / `right_shadow_fade_N` → `right_shadow_band_TOP_BOT[_fade_N]`.
fn right_shadow_band_preset(preset: &str, top: u32, bot: u32) -> String {
    if let Some(ms) = preset.strip_prefix("right_shadow_fade_") {
        format!("right_shadow_band_{top}_{bot}_fade_{ms}")
    } else {
        format!("right_shadow_band_{top}_{bot}")
    }
}

/// `text_side_shadow_left` / `_right` → `…_band_TOP_BOT` (tinggi = pita video Blur BG).
#[cfg_attr(not(test), allow(dead_code))]
fn text_side_shadow_band_preset(preset: &str, top: u32, bot: u32) -> String {
    if preset.starts_with("text_side_shadow_right") {
        format!("text_side_shadow_right_band_{top}_{bot}")
    } else {
        format!("text_side_shadow_left_band_{top}_{bot}")
    }
}

/// Parse `text_side_shadow_{left|right}_band_TOP_BOT` → `(top, bot)`.
fn parse_text_side_shadow_band(preset: &str) -> Option<(u32, u32)> {
    let rest = preset
        .strip_prefix("text_side_shadow_left_band_")
        .or_else(|| preset.strip_prefix("text_side_shadow_right_band_"))?;
    let mut parts = rest.split('_');
    let top = parts.next()?.parse().ok()?;
    let bot = parts.next()?.parse().ok()?;
    (bot > top).then_some((top, bot))
}

/// Parse preset right_shadow (+ opsional fade detik, + opsional band Y).
fn parse_right_shadow_preset(p: &str) -> (Option<f64>, Option<(u32, u32)>) {
    // right_shadow_band_TOP_BOT_fade_MS | right_shadow_band_TOP_BOT | right_shadow_fade_MS | right_shadow
    if let Some(rest) = p.strip_prefix("right_shadow_band_") {
        let parts: Vec<&str> = rest.split('_').collect();
        // TOP BOT [fade MS]
        if parts.len() >= 2 {
            let top = parts[0].parse::<u32>().ok();
            let bot = parts[1].parse::<u32>().ok();
            let fade = if parts.len() >= 4 && parts[2] == "fade" {
                parts[3]
                    .parse::<f64>()
                    .ok()
                    .filter(|ms| *ms >= 50.0)
                    .map(|ms| ms / 1000.0)
            } else {
                None
            };
            if let (Some(t), Some(b)) = (top, bot) {
                return (fade, Some((t, b)));
            }
        }
        return (None, None);
    }
    if let Some(ms) = p.strip_prefix("right_shadow_fade_") {
        let fade = ms
            .parse::<f64>()
            .ok()
            .filter(|v| *v >= 50.0)
            .map(|v| v / 1000.0);
        return (fade, None);
    }
    (None, None)
}

/// 35mm Film-Burn Light Leak 9 frame (~300ms, audit F374–F382):
/// Layer 1 = deep crimson -> burnt orange sweep dari kiri-tengah;
/// Layer 2 = golden-yellow hot blowout core (#FFF078);
/// Layer 3 = peak white-out (#F6F6F0) dengan sudut vignette gelap memudar ke babak B&W.
fn append_film_burn_35mm_overlays(
    chains: &mut Vec<String>,
    cur: &mut String,
    out_w: u32,
    out_h: u32,
    burns: &[(f64, f64, f64)],
    prefix: &str,
) {
    for (k, &(a, b, intensity)) in burns.iter().enumerate() {
        let dur = (b - a).max(0.14);
        let peak_t = a + dur * 0.44;

        // Layer 1: Deep crimson (#B8240C) -> burnt amber-orange (#EE7A14) sweeping from left-center
        let l1_in = (peak_t - a).max(0.05);
        let l1_out = (dur * 0.36).max(0.06);
        let l1_end = (peak_t + l1_out).min(b);
        let a_org = (228.0 * intensity).round().clamp(110.0, 240.0);
        let o_lbl = format!("{prefix}_o{k}");
        let om_lbl = format!("{prefix}_om{k}");
        chains.push(format!(
            "color=c=black:s=64x64:d=0.04:r=30,format=rgba,\
             geq=r='225+30*clip(1-X/W\\,0\\,1)':\
             g='62+110*clip(1-hypot(X/W-0.34\\,Y/H-0.48)*1.35\\,0\\,1)':\
             b='14+30*clip(1-hypot(X/W-0.34\\,Y/H-0.48)*1.6\\,0\\,1)':\
             a='{a_org:.0}*(0.48+0.52*clip(1-hypot(X/W-0.36\\,Y/H-0.48)*1.25\\,0\\,1))',\
             loop=-1:size=1:start=0,setpts=N/30/TB,scale={out_w}:{out_h}:flags=bilinear,\
             fade=t=in:st={a:.3}:d={l1_in:.3}:alpha=1,\
             fade=t=out:st={peak_t:.3}:d={l1_out:.3}:alpha=1[{o_lbl}]"
        ));
        chains.push(format!(
            "[{cur}][{o_lbl}]overlay=0:0:format=auto:shortest=1:enable='between(t\\,{a:.3}\\,{l1_end:.3})'[{om_lbl}]"
        ));
        *cur = om_lbl;

        // Layer 2: Blinding golden-yellow hot core (#FFF080) right before white-out peak
        let l2_st = (peak_t - 0.06).max(a);
        let l2_in = (peak_t - l2_st).max(0.03);
        let l2_out = 0.08_f64.min((b - peak_t).max(0.03));
        let l2_end = (peak_t + l2_out).min(b);
        let a_gold = (232.0 * intensity).round().clamp(120.0, 244.0);
        let g_lbl = format!("{prefix}_g{k}");
        let gm_lbl = format!("{prefix}_gm{k}");
        chains.push(format!(
            "color=c=black:s=64x64:d=0.04:r=30,format=rgba,\
             geq=r='255':g='232+22*clip(1-hypot(X/W-0.40\\,Y/H-0.48)*1.5\\,0\\,1)':\
             b='110+120*clip(1-hypot(X/W-0.40\\,Y/H-0.48)*1.7\\,0\\,1)':\
             a='{a_gold:.0}*clip(1-hypot(X/W-0.40\\,Y/H-0.48)*0.92\\,0.22\\,1)',\
             loop=-1:size=1:start=0,setpts=N/30/TB,scale={out_w}:{out_h}:flags=bilinear,\
             fade=t=in:st={l2_st:.3}:d={l2_in:.3}:alpha=1,\
             fade=t=out:st={peak_t:.3}:d={l2_out:.3}:alpha=1[{g_lbl}]"
        ));
        chains.push(format!(
            "[{cur}][{g_lbl}]overlay=0:0:format=auto:shortest=1:enable='between(t\\,{l2_st:.3}\\,{l2_end:.3})'[{gm_lbl}]"
        ));
        *cur = gm_lbl;

        // Layer 3: Peak white-out (#F5F5EE) dengan sudut vignette gelap lembut, memudar ke babak B&W
        let l3_st = (peak_t - 0.02).max(a);
        let l3_in = 0.035_f64;
        let l3_mid = (l3_st + l3_in).min(b - 0.03);
        let l3_out = (b - l3_mid).max(0.04);
        let a_wh = (242.0 * intensity).round().clamp(140.0, 250.0);
        let w_lbl = format!("{prefix}_w{k}");
        let wm_lbl = format!("{prefix}_wm{k}");
        chains.push(format!(
            "color=c=black:s=64x64:d=0.04:r=30,format=rgba,\
             geq=r='246':g='245':b='238':\
             a='{a_wh:.0}*clip(1-0.52*(pow(2*X/W-1\\,2)+pow(2*Y/H-1\\,2))*0.5\\,0.32\\,1)',\
             loop=-1:size=1:start=0,setpts=N/30/TB,scale={out_w}:{out_h}:flags=bilinear,\
             fade=t=in:st={l3_st:.3}:d={l3_in:.3}:alpha=1,\
             fade=t=out:st={l3_mid:.3}:d={l3_out:.3}:alpha=1[{w_lbl}]"
        ));
        chains.push(format!(
            "[{cur}][{w_lbl}]overlay=0:0:format=auto:shortest=1:enable='between(t\\,{l3_st:.3}\\,{b:.3})'[{wm_lbl}]"
        ));
        *cur = wm_lbl;
    }
}

/// Bangun graph video + audio lengkap untuk satu render motion.
pub fn build_motion_graph(p: &GraphParams) -> MotionGraph {
    let w = p.target_w;
    let h = p.target_h;
    let ta = w as f64 / h as f64;
    let src_aspect = p.src_size.map(|(sw, sh)| sw as f64 / sh.max(1) as f64);
    let frame_h = p.fill.frame_height(w, h);
    let card_rect = p.fill.card_rect(w, h);
    let ca = match p.fill {
        BaseFill::CardInset => CARD_INSET_ASPECT,
        BaseFill::WidescreenCard => CARD_16X9_ASPECT,
        _ => frame_h.map_or(ta, |fh| w as f64 / fh as f64),
    };
    let cam = build_camera_path_with_crop_aspect(
        p.plan,
        p.face,
        src_aspect,
        w,
        h,
        p.face_bias_x,
        p.face_bias_schedule,
        Some(ca),
    );
    let mut chains: Vec<String> = Vec::new();

    // Angle manual: posisi jendela crop sumber (bx, by) + fokus zoom di frame target (fx, fy).
    let (win_w, win_h) = match src_aspect {
        Some(a) if a > ca => (ca / a, 1.0),
        Some(a) => (1.0, a / ca),
        None => (1.0, 1.0),
    };
    let to_base = |c: f64, win: f64| if win >= 0.999 { 0.5 } else { ((c - win / 2.0) / (1.0 - win)).clamp(0.0, 1.0) };
    let mut ang_bx = Vec::new();
    let mut ang_by = Vec::new();
    let mut ang_fx = Vec::new();
    let mut ang_fy = Vec::new();
    let mut ang_z = Vec::new();
    for a in p.angles {
        let r = (a.start_s, a.end_s);
        let (fx, fy) = match (p.fill, src_aspect) {
            (BaseFill::Crop, _) => {
                let (bx, by) = (to_base(a.x, win_w), to_base(a.y, win_h));
                ang_bx.push((r.0, r.1, bx));
                ang_by.push((r.0, r.1, by));
                let f = |c: f64, b: f64, win: f64| if win >= 0.999 { c } else { ((c - b * (1.0 - win)) / win).clamp(0.0, 1.0) };
                (f(a.x, bx, win_w), f(a.y, by, win_h))
            }
            // Sumber utuh di tengah kanvas: petakan titik sumber ke posisinya di kanvas.
            (BaseFill::SquareFrame, Some(sa)) => {
                let (bw, bh) = if sa >= 1.0 { (1.0, 1.0 / sa) } else { (sa, 1.0) };
                (0.5 + (a.x - 0.5) * bw, 0.5 + (a.y - 0.5) * bh * ta)
            }
            (_, Some(sa)) if sa > ta => (a.x, 0.5 + (a.y - 0.5) * ta / sa),
            (_, Some(sa)) => (0.5 + (a.x - 0.5) * sa / ta, a.y),
            (_, None) => (a.x, a.y),
        };
        ang_fx.push((r.0, r.1, fx));
        ang_fy.push((r.0, r.1, fy));
        ang_z.push((r.0, r.1, a.zoom));
    }

    // 1. Reframe sumber ke rasio target / bingkai (mengikuti wajah bila ada)
    let base_crop = match p.src_size {
        Some((sw, sh)) => {
            let (cw, ch) = if (sw as f64 / sh as f64) > ca {
                (even(sh as f64 * ca).min(sw), sh - sh % 2)
                } else {
                (sw - sw % 2, even(sw as f64 / ca).min(sh))
            };
            let x = if sw > cw { format!("({}*{})", sw - cw, override_expr(cam.base_x.expr(), &ang_bx)) } else { "0".into() };
            let y = if sh > ch { format!("({}*{})", sh - ch, override_expr(cam.base_y.expr(), &ang_by)) } else { "0".into() };
            format!("crop={cw}:{ch}:x='{x}':y='{y}'")
        }
        None => {
            let ch = frame_h.unwrap_or(h);
            format!("crop=w='min(iw\\,ih*{w}/{ch})':h='min(ih\\,iw*{ch}/{w})'")
        }
    };

    // 2. Zoom + pan per frame (posisi crop dihitung dari ekspresi zoom yang sama)
    let margin = if cam.has_tilt() { TILT_MARGIN } else { 1.0 };
    let wm = even(w as f64 * margin);
    let hm = even(h as f64 * margin);
    let z_raw = if ang_z.is_empty() {
        cam.zoom_expr()
    } else {
        format!("({})*({})", cam.zoom_expr(), override_expr("1".into(), &ang_z))
    };
    // Letterbox 16:9 + blur: izinkan zoom motion, tapi batasi ekstrem agar tidak crop penuh 9:16.
    let z = if p.fill.disables_split() {
        format!("min(({z_raw})\\,1.85)")
    } else {
        z_raw
    };
    let ss = if w <= 720 { 1.0 } else { 1.15 };
    let (wms, hms) = (even(wm as f64 * ss), even(hm as f64 * ss));
    let zw = format!("(trunc({wms}*({z})/2)*2)");
    let zh = format!("(trunc({hms}*({z})/2)*2)");
    let fx = override_expr(cam.focus_x.expr(), &ang_fx);
    let fy = override_expr(cam.focus_y.expr(), &ang_fy);
    let sx = cam.shake_expr(w as f64 / 1080.0 * ss, 17.0, 0.0);
    let sy = cam.shake_expr(w as f64 / 1080.0 * ss, 13.0, 1.3);
    // Titik fokus digeser ke posisi target (bias atau tengah) seiring zoom (dibatasi tepi gambar)
    let anchor_x = if ang_fx.is_empty() && !p.face_bias_schedule.is_empty() {
        let clamped: Vec<(f64, f64)> = p
            .face_bias_schedule
            .iter()
            .map(|&(t, b)| (t, b.clamp(0.28, 0.72)))
            .collect();
        let bias_tr = track_from_bias_schedule(&clamped);
        format!("{wms}*({})", bias_tr.expr())
    } else if ang_fx.is_empty() && (p.face_bias_x - 0.5).abs() > 0.02 {
        format!("{wms}*{:.3}", p.face_bias_x.clamp(0.28, 0.72))
    } else {
        (wms / 2).to_string()
    };
    let cx = format!(
        "clip({zw}*{fx}-{anchor_x}{}\\,0\\,{zw}-{wms})",
        sx.as_ref().map(|s| format!("+{s}")).unwrap_or_default()
    );
    let cy = format!(
        "clip({zh}*{fy}-{}{}\\,0\\,{zh}-{hms})",
        hms / 2,
        sy.as_ref().map(|s| format!("+{s}")).unwrap_or_default()
    );
    let off = p.time_offset_s.max(0.0);
    let shift = if off > 0.0005 { format!("setpts=PTS-STARTPTS+{:.4}/TB,", off) } else { String::new() };
    let even_fit = "scale=trunc(iw/2)*2:trunc(ih/2)*2";

    // Split atas-bawah (atau kiri-kanan): panel = crop (x, y, w, h) piksel sumber.
    // Otomatis dari dua wajah atau angle manual berlayout split. Gaming: face_frac ≠ 0.5.
    type Panel = (f64, f64, f64, f64);
    let face_frac = p
        .split_face_frac
        .unwrap_or(0.5)
        .clamp(0.22, 0.55);
    let (face_span, game_span) = if p.split_horizontal {
        let fw = even(w as f64 * face_frac);
        let gw = even(w as f64 - fw as f64).max(2);
        (fw, gw)
    } else {
        let fh = even(h as f64 * face_frac);
        let gh = even(h as f64 - fh as f64).max(2);
        (fh, gh)
    };
    let pa_face = if p.split_horizontal {
        face_span as f64 / h as f64
    } else {
        w as f64 / face_span as f64
    };
    let pa_game = if p.split_horizontal {
        game_span as f64 / h as f64
    } else {
        w as f64 / game_span as f64
    };
    // Legacy 50/50 aspect (auto two-speaker).
    let pa = (pa_face + pa_game) / 2.0;
    type SplitGroup = ((Panel, Panel), Vec<(f64, f64)>);
    let mut split_groups: Vec<SplitGroup> = Vec::new();
    if let Some((sw, sh)) = p.src_size {
        let (sw, sh) = (sw as f64, sh as f64);
        let face_panel = |(cx, cy, fw): (f64, f64, f64)| -> Panel {
            let mut cw = (fw.max(0.05) * sw * 3.2).max(sw * 0.25).min(sw);
            let mut ch = cw / pa;
            if ch > sh {
                ch = sh;
                cw = ch * pa;
            }
            ((cx * sw - cw / 2.0).clamp(0.0, sw - cw), (cy * sh - ch * 0.38).clamp(0.0, sh - ch), cw, ch)
        };
        // Sama dengan `ClipAngle.cropWindow` di editor (rasio panel).
        let view_panel = |(x, y, zoom): (f64, f64, f64), panel_pa: f64| -> Panel {
            let (fw, fh) = if sw / sh > panel_pa {
                (sh * panel_pa, sh)
            } else {
                (sw, sw / panel_pa)
            };
            let (cw, ch) = (fw / zoom, fh / zoom);
            (
                (x * sw - cw / 2.0).clamp(0.0, sw - cw),
                (y * sh - ch / 2.0).clamp(0.0, sh - ch),
                cw,
                ch,
            )
        };
        let mut push = |panels: (Panel, Panel), range: (f64, f64)| {
            let near = |g: &(Panel, Panel)| {
                [(g.0, panels.0), (g.1, panels.1)].iter().all(|(q, r)| {
                    (q.0 - r.0).abs() < sw * 0.02 && (q.1 - r.1).abs() < sh * 0.02 && (q.2 - r.2).abs() < sw * 0.02
                })
            };
            match split_groups.iter_mut().find(|(g, _)| near(g)) {
                Some((_, ranges)) => ranges.push(range),
                None => split_groups.push((panels, vec![range])),
            }
        };
        if let Some(face) = p.face {
            if !p.split.is_empty() {
                // Deteksi otomatis universal di semua klip:
                // 1) Pasang terlebih dahulu setiap jendela `p.split` yang memang beririsan dengan
                //    momen 2 pembicara nyata (menjaga ritme klip wide-shot statis & kontrak jadwal).
                // 2) Jika klip multi-kamera (wide-shot < 55% durasi) dan masih ada wide-shot nyata
                //    yang meleset dari jadwal `p.split` sintetis, otomatis tambahkan grid di momen itu.
                let mut used_ranges: Vec<(f64, f64)> = Vec::new();
                for &(a, b) in p.split {
                    if p.angles.iter().any(|m| m.start_s < b && m.end_s > a) {
                        continue;
                    }
                    for ((sa, sb), (top, bottom)) in face.wide_two_speaker_spans(a, b) {
                        push((face_panel(top), face_panel(bottom)), (sa, sb));
                        used_ranges.push((sa, sb));
                    }
                }
                let all_wide = face.wide_two_speaker_spans(0.0, p.duration_s);
                let total_wide_s: f64 = all_wide
                    .iter()
                    .map(|((sa, sb), _)| (sb - sa).max(0.0))
                    .sum();
                let mostly_static_wide =
                    p.duration_s > 0.0 && total_wide_s >= p.duration_s * 0.55;
                let max_splits = p.split.len().clamp(2, 6);
                if !mostly_static_wide && used_ranges.len() < max_splits {
                    for ((sa, sb), (top, bottom)) in all_wide {
                        if used_ranges.len() >= max_splits {
                            break;
                        }
                        let start = sa.max(0.4);
                        let end = sb.min(start + 4.8).min(p.duration_s);
                        if end - start < 1.0 {
                            continue;
                        }
                        // Jangan tumpang tindih atau terlalu rapat (<3.0s) dengan grid yang sudah ada.
                        if used_ranges
                            .iter()
                            .any(|&(ua, ub)| start < ub + 3.0 && end > ua - 3.0)
                        {
                            continue;
                        }
                        if p.angles.iter().any(|m| m.start_s < end && m.end_s > start) {
                            continue;
                        }
                        if p.effects.iter().any(|fx| {
                            (fx.preset == "card_black" || fx.preset == "hit_leak")
                                && fx.start_s < end
                                && fx.end_s > start
                        }) {
                            continue;
                        }
                        push((face_panel(top), face_panel(bottom)), (start, end));
                        used_ranges.push((start, end));
                    }
                }
            }
        }
        for m in p.angles {
            if let Some(bottom) = m.split {
                push(
                    (
                        view_panel((m.x, m.y, m.zoom), pa_face),
                        view_panel(bottom, pa_game),
                    ),
                    (m.start_s, m.end_s),
                );
            }
        }
    }
    let split_layer = (!split_groups.is_empty()).then_some(()).and(p.src_size);
    let src = if split_layer.is_some() {
        chains.push("[0:v]split[src0][srcS]".into());
        "[src0]"
    } else {
        "[0:v]"
    };
    let base = match p.fill {
        BaseFill::Crop => format!("{src}{shift}{base_crop},scale={wms}:{hms}:flags=lanczos,setsar=1"),
        BaseFill::BlurFill => {
            // CapCut-style: fit 16:9 + blur bg. Overscan + pan:
            // `base_x` = bias visual (0.5±PAN_AMP). Map ke posisi crop agar geser konten = ±4.6%:
            //   x_norm = 0.5 + (bias-0.5)/(os-1)
            let os = crate::camera_director::OVERSCAN_Z;
            let bias = override_expr(cam.base_x.expr(), &ang_bx);
            let pan_y = override_expr(cam.base_y.expr(), &ang_by);
            let pan_x = format!("clip(0.5+(({bias})-0.5)/({os}-1)\\,0\\,1)");
            chains.push(format!(
                "{src}{shift}scale=trunc(iw*{os}/2)*2:trunc(ih*{os}/2)*2:flags=lanczos,\
                 crop=trunc(iw/{os}/2)*2:trunc(ih/{os}/2)*2:\
                 x='(iw-ow)*({pan_x})':y='(ih-oh)*({pan_y})',\
                 scale={wm}:{hm}:force_original_aspect_ratio=decrease:flags=lanczos,{even_fit},split[bfit][bforblur]"
            ));
            let (bw, bh) = (even(wm as f64 * 0.25).max(32), even(hm as f64 * 0.25).max(32));
            chains.push(format!(
                "[bforblur]scale={bw}:{bh}:force_original_aspect_ratio=increase:flags=bilinear,crop={bw}:{bh},boxblur=8:2,scale={wm}:{hm}:flags=bilinear[bblur]"
            ));
            // Cover shadow di `[bfit]` (tinggi = frame video aktif), baru di-overlay ke blur.
            // Ini menjamin shadow menutupi full strip video dan TIDAK merembes ke band blur.
            let mut cover_effects: Vec<TimedEffect> = Vec::new();
            for fx in p.effects {
                if is_letterbox_fit_cover(&fx.preset) {
                    // Unbanded: geq relatif ke ukuran strip fit (bukan kanvas 9:16).
                    let preset = fx
                        .preset
                        .strip_prefix("text_side_shadow_left_band_")
                        .map(|_| "text_side_shadow_left".to_string())
                        .or_else(|| {
                            fx.preset
                                .strip_prefix("text_side_shadow_right_band_")
                                .map(|_| "text_side_shadow_right".to_string())
                        })
                        .unwrap_or_else(|| {
                            if fx.preset.starts_with("right_shadow_band_") {
                                "right_shadow".into()
                            } else {
                                fx.preset.clone()
                            }
                        });
                    cover_effects.push(TimedEffect {
                        preset,
                        intensity: fx.intensity,
                        start_s: fx.start_s,
                        end_s: fx.end_s,
                    });
                }
            }
            let mut cover = String::new();
            append_effects_merged(&mut cover, &cover_effects);
            if cover.is_empty() {
                "[bblur][bfit]overlay=(W-w)/2:(H-h)/2,setsar=1".to_string()
            } else {
                chains.push(format!("[bfit]format=yuv420p{cover}[bfitc]"));
                "[bblur][bfitc]overlay=(W-w)/2:(H-h)/2,setsar=1".to_string()
            }
        }
        BaseFill::Pad(color) => format!(
            "{src}{shift}scale={wm}:{hm}:force_original_aspect_ratio=decrease:flags=bicubic,{even_fit},\
             pad={wm}:{hm}:(ow-iw)/2:(oh-ih)/2:color={color},setsar=1"
        ),
        BaseFill::SquareFrame => format!(
            "{src}{shift}scale={wm}:{wm}:force_original_aspect_ratio=decrease:flags=bicubic,{even_fit},\
             pad={wm}:{hm}:(ow-iw)/2:(oh-ih)/2:color=black,setsar=1"
        ),
        BaseFill::Frame34 => {
            let fhm = even(frame_h.unwrap_or(h) as f64 * margin).min(hm);
            format!("{src}{shift}{base_crop},scale={wm}:{fhm}:flags=lanczos,pad={wm}:{hm}:0:(oh-ih)/2:color=black,setsar=1")
        }
        BaseFill::CardInset => {
            let (cw, ch, r) = card_rect.unwrap_or((even(wm as f64 * 0.9), even(wm as f64 * 0.9 / CARD_INSET_ASPECT), 94));
            let cwm = even(cw as f64 * margin).min(wm);
            let chm = even(ch as f64 * margin).min(hm);
            let rm = ((r as f64 * margin).round() as u32).min(cwm / 2).min(chm / 2);
            // Terapkan grade, vignette, soft bottom scrim, dan golden-yellow light-leak
            // DI DALAM kartu 4:3 sebelum alphamerge agar kanvas luar tetap hitam murni #000000.
            let card_inline_fx: Vec<TimedEffect> = p
                .effects
                .iter()
                .filter(|fx| {
                    fx.preset != "end_fade_to_black"
                        && fx.preset != "hit_flash_yellow"
                        && !matches!(
                            fx.preset.as_str(),
                            "opening_lens_blur"
                                | "closing_lens_blur"
                                | "flash_blur_v2"
                                | "film_burn_v2"
                                | "film_burn_warm"
                                | "film_burn_peak"
                                | "film_burn_tail"
                        )
                })
                .cloned()
                .collect();
            let mut raw_chain = format!("{src}{shift}{base_crop},scale={cwm}:{chm}:flags=lanczos");
            if !card_inline_fx.is_empty() {
                append_effects_merged(&mut raw_chain, &card_inline_fx);
            }
            raw_chain.push_str("[card_raw]");
            chains.push(raw_chain);
            let mut card_cur = "card_raw".to_string();
            let is_quote_charcoal = p.effects.iter().any(|fx| fx.preset == "quote_charcoal_silver");
            if !is_quote_charcoal {
                // Scrim bawah lembut (40% bawah kartu, max alpha ~45%) + top scrim ultra-halus
                // untuk Malaka Editorial agar teks putih terbaca di baju terang tanpa menggelapkan wajah.
                let scrim_h = even(chm as f64 * 0.40).max(2);
                let scrim_y = chm.saturating_sub(scrim_h);
                chains.push(format!(
                    "color=c=black:s=2x128:d=0.04:r=30,format=yuva420p,\
                     geq=r=0:g=0:b=0:a='116*pow(clip(Y/H\\,0\\,1)\\,1.65)',\
                     loop=-1:size=1:start=0,scale={cwm}:{scrim_h}:flags=bilinear[card_scrim]"
                ));
                chains.push(format!(
                    "[{card_cur}][card_scrim]overlay=0:{scrim_y}:shortest=1[card_sc]"
                ));
                card_cur = "card_sc".to_string();

                let top_scrim_h = even(chm as f64 * 0.24).max(2);
                chains.push(format!(
                    "color=c=black:s=2x64:d=0.04:r=30,format=yuva420p,\
                     geq=r=0:g=0:b=0:a='56*pow(clip(1-Y/H\\,0\\,1)\\,1.8)',\
                     loop=-1:size=1:start=0,scale={cwm}:{top_scrim_h}:flags=bilinear[card_tscrim]"
                ));
                chains.push(format!(
                    "[{card_cur}][card_tscrim]overlay=0:0:shortest=1[card_tsc]"
                ));
                card_cur = "card_tsc".to_string();
            }

            // Modern Golden-Yellow Cinema Edge Light-Leak kontinu di dalam kartu 4:3 (Malaka):
            let mut card_yellow_fx: Vec<(f64, f64, f64, bool)> = p
                .effects
                .iter()
                .filter(|fx| fx.preset == "hit_flash_yellow")
                .enumerate()
                .map(|(idx, fx)| (fx.start_s, fx.end_s, fx.intensity, idx % 2 == 0))
                .collect();
            if !is_quote_charcoal {
                if let Some(ef) = p.effects.iter().find(|fx| fx.preset == "end_fade_to_black") {
                    let leak_end = (ef.start_s + 0.15).min(ef.end_s);
                    let leak_start = (leak_end - 0.42).max(0.4);
                    if leak_end - leak_start >= 0.18 {
                        card_yellow_fx.push((leak_start, leak_end, 0.88, true));
                    }
                }
            }
            for (k, &(raw_a, raw_b, raw_i, right_edge)) in card_yellow_fx.iter().enumerate() {
                let a = raw_a.max(0.0);
                let b = raw_b.max(a + 0.10);
                let dur = b - a;
                // Kurva asimetris elegan: naik cepat di ~22% durasi tepat di titik cut, lalu meluruh mulus panjang
                let cut_mid = a + dur * 0.22;
                let intensity = raw_i.clamp(0.3, 1.0);

                // Layer 1: Champagne-Gold Cinema Edge Light-Leak ramping di 1 sisi (36% tepi kanan/kiri,
                // feather pangkat 2.6 + taper bokeh vertikal halus agar terasa organik bukan kotak datar).
                let d1_in = (cut_mid - a).max(0.035);
                let d1_out = (b - cut_mid).max(0.08);
                let alpha_edge = (188.0 * intensity).round().clamp(75.0, 205.0);
                let edge_u = if right_edge {
                    "clip((X/W-0.64)/0.36\\,0\\,1)"
                } else {
                    "clip((0.36-X/W)/0.36\\,0\\,1)"
                };
                let core_u = if right_edge {
                    "clip((X/W-0.82)/0.18\\,0\\,1)"
                } else {
                    "clip((0.18-X/W)/0.18\\,0\\,1)"
                };
                let v_taper = "(1-0.26*pow(2*Y/H-1\\,2))";
                let yg = format!("cy_g{k}");
                let ygm = format!("cy_gm{k}");
                chains.push(format!(
                    "color=c=black:s=64x64:d=0.04:r=30,format=rgba,\
                     geq=r='255':g='192+50*{edge_u}':b='28+70*pow({edge_u}\\,2)':\
                     a='{alpha_edge:.0}*pow({edge_u}\\,2.6)*{v_taper}',\
                     loop=-1:size=1:start=0,setpts=N/30/TB,scale={cwm}:{chm}:flags=bilinear,\
                     fade=t=in:st={a:.3}:d={d1_in:.3}:alpha=1,\
                     fade=t=out:st={cut_mid:.3}:d={d1_out:.3}:alpha=1[{yg}]"
                ));
                chains.push(format!(
                    "[{card_cur}][{yg}]overlay=0:0:format=auto:shortest=1:enable='between(t\\,{a:.3}\\,{b:.3})'[{ygm}]"
                ));
                card_cur = ygm;

                // Layer 2: Delicate Champagne-Ivory Specular Rim (#FFF8CC) di 18% tepi terluar
                let a2 = (cut_mid - 0.025).max(a);
                let d2_in = 0.045_f64;
                let mid2 = (a2 + d2_in).min(b - 0.04);
                let d2_out = (b - mid2).max(0.06);
                let alpha_iv = (142.0 * intensity).round().clamp(50.0, 160.0);
                let yc = format!("cy_c{k}");
                let ycm = format!("cy_cm{k}");
                chains.push(format!(
                    "color=c=black:s=64x64:d=0.04:r=30,format=rgba,\
                     geq=r='255':g='248':b='204':\
                     a='{alpha_iv:.0}*pow({core_u}\\,2.1)*{v_taper}',\
                     loop=-1:size=1:start=0,setpts=N/30/TB,scale={cwm}:{chm}:flags=bilinear,\
                     fade=t=in:st={a2:.3}:d={d2_in:.3}:alpha=1,\
                     fade=t=out:st={mid2:.3}:d={d2_out:.3}:alpha=1[{yc}]"
                ));
                chains.push(format!(
                    "[{card_cur}][{yc}]overlay=0:0:format=auto:shortest=1:enable='between(t\\,{a2:.3}\\,{b:.3})'[{ycm}]"
                ));
                card_cur = ycm;
            }
            chains.push(format!("[{card_cur}]format=yuva420p[card_src]"));
            chains.push(format!(
                "color=c=white:s={cwm}x{chm}:d=0.04:r=30,format=gray,\
                 geq='clip(255*({rm}+0.5-sqrt(pow(max(0\\,{rm}-X)+max(0\\,X-({cwm}-1-{rm}))\\,2)+pow(max(0\\,{rm}-Y)+max(0\\,Y-({chm}-1-{rm}))\\,2)))\\,0\\,255)',\
                 loop=loop=-1:size=1[card_mask]"
            ));
            chains.push("[card_src][card_mask]alphamerge=shortest=1[card_rgba]".to_string());
            chains.push(format!(
                "color=c=black:s={wm}x{hm}:r=30,format=yuv420p[card_bg]"
            ));
            "[card_bg][card_rgba]overlay=(W-w)/2:(H-h)/2:shortest=1,setsar=1".to_string()
        }
        BaseFill::WidescreenCard => {
            // Kartu widescreen 16:9 bersudut bulat halus (96.2% lebar, radius 2.6% ≈ 28px @1080p)
            // di kanvas hitam murni #000000 (Crimson Cinema 16:9 + Film Burn).
            let (cw, ch, r) = card_rect.unwrap_or((
                even(wm as f64 * CARD_16X9_WIDTH_PCT),
                even(wm as f64 * CARD_16X9_WIDTH_PCT / CARD_16X9_ASPECT),
                28,
            ));
            let cwm = even(cw as f64 * margin).min(wm);
            let chm = even(ch as f64 * margin).min(hm);
            let rm = ((r as f64 * margin).round() as u32).min(cwm / 2).min(chm / 2);

            let card_inline_fx: Vec<TimedEffect> = p
                .effects
                .iter()
                .filter(|fx| {
                    fx.preset != "end_fade_to_black"
                        && fx.preset != "hit_flash_yellow"
                        && fx.preset != "film_burn_35mm"
                        && !matches!(
                            fx.preset.as_str(),
                            "opening_lens_blur"
                                | "closing_lens_blur"
                                | "flash_blur_v2"
                                | "film_burn_v2"
                                | "film_burn_warm"
                                | "film_burn_peak"
                                | "film_burn_tail"
                        )
                })
                .cloned()
                .collect();

            // Zoom & pan kamera dijalankan DI DALAM kartu 16:9 sebelum alphamerge agar tepi kartu
            // tetap terkunci mulus (0% goyang) saat tarikan zoom dramatis 1.00x -> 1.38x -> 1.00x.
            let cw_z = format!("(trunc({cwm}*({z})/2)*2)");
            let ch_z = format!("(trunc({chm}*({z})/2)*2)");
            let cx_z = format!("clip({cw_z}*{fx}-{}/2\\,0\\,{cw_z}-{cwm})", cwm);
            let cy_z = format!("clip({ch_z}*{fy}-{}/2\\,0\\,{ch_z}-{chm})", chm);
            let mut raw_chain = format!(
                "{src}{shift}{base_crop},scale={cwm}:{chm}:flags=lanczos,\
                 scale=w='{cw_z}':h='{ch_z}':eval=frame:flags=bicubic,\
                 crop={cwm}:{chm}:x='{cx_z}':y='{cy_z}':exact=1,setsar=1"
            );
            if !card_inline_fx.is_empty() {
                append_effects_merged(&mut raw_chain, &card_inline_fx);
            }
            raw_chain.push_str("[wcard_raw]");
            chains.push(raw_chain);
            let mut card_cur = "wcard_raw".to_string();

            // 35mm Film-Burn Light Leak 9 frame di dalam kartu 16:9 (menjaga kanvas luar #000000).
            let burns_35: Vec<(f64, f64, f64)> = p
                .effects
                .iter()
                .filter(|fx| fx.preset == "film_burn_35mm")
                .map(|fx| (fx.start_s.max(0.0), fx.end_s.max(fx.start_s + 0.14), fx.intensity.clamp(0.4, 1.0)))
                .collect();
            if !burns_35.is_empty() {
                append_film_burn_35mm_overlays(&mut chains, &mut card_cur, cwm, chm, &burns_35, "wfb");
            }

            chains.push(format!("[{card_cur}]format=yuva420p[wcard_src]"));
            chains.push(format!(
                "color=c=white:s={cwm}x{chm}:d=0.04:r=30,format=gray,\
                 geq='clip(255*({rm}+0.5-sqrt(pow(max(0\\,{rm}-X)+max(0\\,X-({cwm}-1-{rm}))\\,2)+pow(max(0\\,{rm}-Y)+max(0\\,Y-({chm}-1-{rm}))\\,2)))\\,0\\,255)',\
                 loop=loop=-1:size=1[wcard_mask]"
            ));
            chains.push("[wcard_src][wcard_mask]alphamerge=shortest=1[wcard_rgba]".to_string());
            chains.push(format!(
                "color=c=black:s={wm}x{hm}:r=30,format=yuv420p[wcard_bg]"
            ));
            "[wcard_bg][wcard_rgba]overlay=(W-w)/2:(H-h)/2:shortest=1,setsar=1".to_string()
        }
    };
    let cam_scale_flags = "bicubic";
    let mut v = if matches!(p.fill, BaseFill::WidescreenCard) {
        // Zoom sudah diterapkan di dalam kartu 16:9 agar bingkai kartu tetap statis tajam.
        base
    } else {
        let pre_cam = if matches!(p.fill, BaseFill::Crop) {
            base
        } else {
            format!("{base},scale={wms}:{hms}:flags=bicubic")
        };
        format!(
            "{pre_cam},scale=w='{zw}':h='{zh}':eval=frame:flags={cam_scale_flags},crop={wms}:{hms}:x='{cx}':y='{cy}':exact=1,scale={wm}:{hm}:flags=lanczos,setsar=1"
        )
    };
    // Sumber beresolusi rendah yang diperbesar (mis. crop 9:16 dari 1080p = 608px -> 1080px) terlihat lembek.
    let upscale = p.src_size.map_or(1.0, |(sw, sh)| {
        let (fx, fy) = (w as f64 / sw.max(1) as f64, h as f64 / sh.max(1) as f64);
        if p.fill.follows_face() { fx.max(fy) } else { fx.min(fy) }
    });
    if upscale > 1.15 {
        let amount = ((upscale - 1.0) * 0.6).clamp(0.25, 0.7);
        v.push_str(&format!(",unsharp=5:5:{amount:.2}:5:5:0"));
    }
    if cam.has_tilt() {
        v.push_str(&format!(",rotate=a='{}':ow={w}:oh={h}:c=black", cam.tilt.expr()));
    }

    // 3. Efek video dari scene: desaturasi & blur
    if let Some(scene) = p.scene {
        if !scene.desaturate.is_empty() {
            let terms: Vec<String> = scene
                .desaturate
                .iter()
                .map(|(a, b, amt)| format!("{:.2}*between(t\\,{:.3}\\,{:.3})", amt, *a as f64 / 1000.0, *b as f64 / 1000.0))
                .collect();
            v.push_str(&format!(",hue=s='max(0\\,1-({}))'", terms.join("+")));
        }
        if !scene.blur.is_empty() {
            let en: Vec<String> = scene
                .blur
                .iter()
                .map(|(a, b)| format!("between(t\\,{:.3}\\,{:.3})", *a as f64 / 1000.0, *b as f64 / 1000.0))
                .collect();
            v.push_str(&format!(",boxblur=16:enable='{}'", en.join("+")));
        }
    }
    if split_layer.is_some() {
        v.push_str("[vsingle]");
        chains.push(v);
        let scale_panel = |label: &str, out_w: u32, out_h: u32, (x, y, cw, ch): Panel| {
            format!(
                "[{label}]crop={}:{}:{}:{},scale={out_w}:{out_h}:flags=lanczos,setsar=1[{label}o]",
                even(cw),
                even(ch),
                x.round(),
                y.round()
            )
        };
        let n = split_groups.len();
        if n == 1 {
            chains.push(format!("[srcS]{shift}null[sg0]"));
        } else {
            let outs: String = (0..n).map(|k| format!("[sg{k}]")).collect();
            chains.push(format!("[srcS]{shift}split={n}{outs}"));
        }
        let mut prev = "vsingle".to_string();
        v = String::new();
        for (step, (k, ((face_p, game_p), ranges))) in split_groups.iter().enumerate().rev().enumerate() {
            chains.push(format!("[sg{k}]split[spa{k}][spb{k}]"));
            // spa = face, spb = game — ukuran sel mengikuti face_frac.
            if p.split_horizontal {
                chains.push(scale_panel(&format!("spa{k}"), face_span, h, *face_p));
                chains.push(scale_panel(&format!("spb{k}"), game_span, h, *game_p));
                let stack = if p.split_face_first {
                    format!("[spa{k}o][spb{k}o]hstack")
                } else {
                    format!("[spb{k}o][spa{k}o]hstack")
                };
                chains.push(format!("{stack},scale={w}:{h}[vsplit{k}]"));
            } else {
                chains.push(scale_panel(&format!("spa{k}"), w, face_span, *face_p));
                chains.push(scale_panel(&format!("spb{k}"), w, game_span, *game_p));
                let stack = if p.split_face_first {
                    format!("[spa{k}o][spb{k}o]vstack")
                } else {
                    format!("[spb{k}o][spa{k}o]vstack")
                };
                chains.push(format!("{stack},scale={w}:{h}[vsplit{k}]"));
            }
            let en: Vec<String> = ranges
                .iter()
                .map(|(a, b)| format!("between(t\\,{a:.3}\\,{b:.3})"))
                .collect();
            let overlay = format!(
                "[{prev}][vsplit{k}]overlay=0:0:eof_action=pass:enable='{}'",
                en.join("+")
            );
            if step + 1 == n {
                v = overlay;
            } else {
                chains.push(format!("{overlay}[vsplitmix{step}]"));
                prev = format!("vsplitmix{step}");
            }
        }
    }
    // BlurFill: cover shadow sudah di `[bfit]` — jangan ulangi di kanvas full (akan kena blur).
    // Pad/Square: banding Y ke pita letterbox.
    let shadow_band = letterbox_content_y_band(p.fill, p.target_w, p.target_h);
    let cover_on_fit = matches!(p.fill, BaseFill::BlurFill);
    let mut vcam_effects: Vec<TimedEffect> = Vec::new();
    let mut fast_shadows: Vec<TimedEffect> = Vec::new();
    let mut post_text_effects: Vec<TimedEffect> = Vec::new();
    for fx in p.effects {
        if cover_on_fit && is_letterbox_fit_cover(&fx.preset) {
            continue;
        }
        // Pada CardInset & WidescreenCard, grade, vignette, hit_flash_yellow, dan film_burn_35mm
        // sudah diterapkan langsung pada stream kartu sebelum alphamerge.
        if matches!(p.fill, BaseFill::CardInset | BaseFill::WidescreenCard)
            && fx.preset != "end_fade_to_black"
            && !matches!(
                fx.preset.as_str(),
                "opening_lens_blur"
                    | "closing_lens_blur"
                    | "flash_blur_v2"
                    | "film_burn_v2"
                    | "film_burn_warm"
                    | "film_burn_peak"
                    | "film_burn_tail"
            )
        {
            continue;
        }
        // Efek optik Adjustment Layer (opening lens blur, zoom/defocus cut, film-burn flash):
        // diterapkan SETELAH overlay teks ASS agar teks & video ikut blur/bloom menyatu.
        let is_post_text_optical = matches!(
            fx.preset.as_str(),
            "opening_lens_blur"
                | "closing_lens_blur"
                | "flash_blur_v2"
                | "film_burn_v2"
                | "film_burn_35mm"
                | "film_burn_warm"
                | "film_burn_peak"
                | "film_burn_tail"
        );
        if is_post_text_optical {
            post_text_effects.push(fx.clone());
            continue;
        }
        let is_fast_shadow = fx.preset == "side_vignette"
            || fx.preset == "top_shadow"
            || fx.preset.starts_with("top_shadow_fade_")
            || fx.preset.starts_with("text_side_shadow_left")
            || fx.preset.starts_with("text_side_shadow_right")
            || fx.preset == "text_bottom_shadow";
        if is_fast_shadow {
            fast_shadows.push(fx.clone());
            continue;
        }
        let resolved = if let Some((top, bot)) = shadow_band {
            if fx.preset == "right_shadow" || fx.preset.starts_with("right_shadow_fade_") {
                TimedEffect {
                    preset: right_shadow_band_preset(&fx.preset, top, bot),
                    intensity: fx.intensity,
                    start_s: fx.start_s,
                    end_s: fx.end_s,
                }
            } else {
                fx.clone()
            }
        } else {
            fx.clone()
        };
        vcam_effects.push(resolved);
    }
    append_effects_merged(&mut v, &vcam_effects);
    v.push_str("[vcam]");
    chains.push(v);

    // 4. Overlay gambar (ikon, stiker, anotasi) dengan animasi per frame
    let mut last = "vcam".to_string();
    // Fast 1D gradient shadow overlays (256-pixel geq computed once + SIMD bilinear scale & overlay).
    for (s_idx, fx) in fast_shadows.iter().enumerate() {
        let i = fx.intensity.clamp(0.0, 1.0);
        if i <= 0.001 {
            continue;
        }
        let sh_lbl = format!("sh_f{s_idx}");
        let out_lbl = format!("vsh{s_idx}");
        let (band_top, band_h) = match shadow_band {
            Some((top, bot)) if bot > top + 4 => (top, even((bot - top) as f64)),
            _ => (0, h),
        };
        if fx.preset == "side_vignette" {
            chains.push(format!(
                "color=c=black:s=128x2:d=0.04:r=30,format=yuva420p,\
                 geq=r=0:g=0:b=0:a='255*{i:.3}*pow(clip(abs(X/W-0.5)*2-0.48\\,0\\,0.52)/0.52\\,1.5)',\
                 loop=-1:size=1:start=0,scale={w}:{band_h}:flags=bilinear[{sh_lbl}]"
            ));
            chains.push(format!(
                "[{last}][{sh_lbl}]overlay=0:{band_top}:shortest=1[{out_lbl}]"
            ));
            last = out_lbl;
        } else if fx.preset == "top_shadow" || fx.preset.starts_with("top_shadow_fade_") {
            let fade_s = fx
                .preset
                .strip_prefix("top_shadow_fade_")
                .and_then(|s| s.parse::<f64>().ok())
                .filter(|ms| *ms >= 50.0)
                .map(|ms| ms / 1000.0);
            let fade_in = fade_s
                .map(|s| format!(",fade=t=in:st=0:d={s:.3}:alpha=1"))
                .unwrap_or_default();
            chains.push(format!(
                "color=c=black:s=2x128:d=0.04:r=30,format=yuva420p,\
                 geq=r=0:g=0:b=0:a='255*{i:.3}*pow(clip((0.22-Y/H)/0.22\\,0\\,1)\\,1.15)',\
                 loop=-1:size=1:start=0,setpts=N/30/TB,scale={w}:{h}:flags=bilinear{fade_in}[{sh_lbl}]"
            ));
            chains.push(format!(
                "[{last}][{sh_lbl}]overlay=0:0:shortest=1[{out_lbl}]"
            ));
            last = out_lbl;
        } else if fx.preset.starts_with("text_side_shadow_left")
            || fx.preset.starts_with("text_side_shadow_right")
        {
            use crate::caption_build::{
                SHADOW_FADE_OUT_S, SHADOW_LEFT_WIPE_S, SHADOW_RIGHT_WIPE_S,
            };
            let left = fx.preset.contains("shadow_left");
            let wipe = if left { SHADOW_LEFT_WIPE_S } else { SHADOW_RIGHT_WIPE_S };
            // Strip lebar 68% + kurva pow 1.85 agar tepi dalam meluruh sangat mulus tanpa garis potong
            let sw = even(w as f64 * 0.68).min(w);
            let ox = if left { 0 } else { w.saturating_sub(sw) };
            let grad = if left {
                format!("255*{i:.3}*pow(clip(1-X/W\\,0\\,1)\\,1.85)")
            } else {
                format!("255*{i:.3}*pow(clip(X/W\\,0\\,1)\\,1.85)")
            };
            let s = fx.start_s.max(0.0);
            let e = fx.end_s.max(s + 0.05);
            let fo_st = (e - SHADOW_FADE_OUT_S).max(s);
            let slide_in = (w as f64 * 0.055).round();
            let slide_out = (w as f64 * 0.035).round();
            // Gerakan glide masuk & keluar yang sinkron dengan dinamika motion text
            let x_expr = if left {
                format!(
                    "-{slide_in:.0}*pow(1-clip((t-{s:.3})/{wipe:.3}\\,0\\,1)\\,2)-{slide_out:.0}*pow(clip((t-{fo_st:.3})/{SHADOW_FADE_OUT_S:.3}\\,0\\,1)\\,2)"
                )
            } else {
                format!(
                    "{ox}+{slide_in:.0}*pow(1-clip((t-{s:.3})/{wipe:.3}\\,0\\,1)\\,2)+{slide_out:.0}*pow(clip((t-{fo_st:.3})/{SHADOW_FADE_OUT_S:.3}\\,0\\,1)\\,2)"
                )
            };
            chains.push(format!(
                "color=c=black:s=128x2:d=0.04:r=30,format=yuva420p,\
                 geq=r=0:g=0:b=0:a='{grad}',\
                 loop=-1:size=1:start=0,setpts=N/30/TB,scale={sw}:{band_h}:flags=bilinear,\
                 fade=t=in:st={s:.3}:d={wipe:.3}:alpha=1,\
                 fade=t=out:st={fo_st:.3}:d={SHADOW_FADE_OUT_S:.3}:alpha=1[{sh_lbl}]"
            ));
            chains.push(format!(
                "[{last}][{sh_lbl}]overlay=x='{x_expr}':y={band_top}:shortest=1:enable='between(t\\,{s:.3}\\,{e:.3})'[{out_lbl}]"
            ));
            last = out_lbl;
        } else if fx.preset == "text_bottom_shadow" {
            use crate::caption_build::{SHADOW_FADE_OUT_S, SHADOW_LEFT_WIPE_S};
            let wipe = SHADOW_LEFT_WIPE_S;
            let s = fx.start_s.max(0.0);
            let e = fx.end_s.max(s + 0.05);
            let fo_st = (e - SHADOW_FADE_OUT_S).max(s);
            let sh_h = even(h as f64 * 0.46).min(h);
            let oy = h.saturating_sub(sh_h);
            let glide = (h as f64 * 0.02).round();
            let y_expr = format!(
                "{oy}+{glide:.0}*pow(1-clip((t-{s:.3})/{wipe:.3}\\,0\\,1)\\,2)+{glide:.0}*pow(clip((t-{fo_st:.3})/{SHADOW_FADE_OUT_S:.3}\\,0\\,1)\\,2)"
            );
            chains.push(format!(
                "color=c=black:s=2x128:d=0.04:r=30,format=yuva420p,\
                 geq=r=0:g=0:b=0:a='255*{i:.3}*pow(clip(Y/H\\,0\\,1)\\,1.65)',\
                 loop=-1:size=1:start=0,setpts=N/30/TB,scale={w}:{sh_h}:flags=bilinear,\
                 fade=t=in:st={s:.3}:d={wipe:.3}:alpha=1,\
                 fade=t=out:st={fo_st:.3}:d={SHADOW_FADE_OUT_S:.3}:alpha=1[{sh_lbl}]"
            ));
            chains.push(format!(
                "[{last}][{sh_lbl}]overlay=x=0:y='{y_expr}':shortest=1:enable='between(t\\,{s:.3}\\,{e:.3})'[{out_lbl}]"
            ));
            last = out_lbl;
        }
    }
    let mut image_inputs: Vec<PathBuf> = Vec::new();
    if let Some(scene) = p.scene {
        let mut uses: Vec<Vec<&ImageEl>> = Vec::new();
        for img in &scene.images {
            match image_inputs.iter().position(|q| q == &img.path) {
                Some(i) => uses[i].push(img),
                None => {
                    image_inputs.push(img.path.clone());
                    uses.push(vec![img]);
                }
            }
        }
        let mut n = 0usize;
        for (i, group) in uses.iter().enumerate() {
            let input_idx = i + 1;
            let labels: Vec<String> = (0..group.len()).map(|k| format!("im{}_{}", i, k)).collect();
            if group.len() > 1 {
                chains.push(format!(
                    "[{}:v]{shift}format=rgba,split={}{}",
                    input_idx,
                    group.len(),
                    labels.iter().map(|l| format!("[{l}]")).collect::<String>()
                ));
            } else {
                chains.push(format!("[{}:v]{shift}format=rgba[{}]", input_idx, labels[0]));
            }
            for (k, img) in group.iter().enumerate() {
                let out = format!("ov{n}");
                let (prep, ox, oy) = image_overlay(img, &labels[k]);
                chains.push(prep);
                let t0 = img.t0 as f64 / 1000.0;
                let t1 = img.t1 as f64 / 1000.0;
                chains.push(format!(
                    "[{last}][{}p]overlay=x='{ox}':y='{oy}':eval=frame:eof_action=pass:enable='between(t\\,{:.3}\\,{:.3})'[{out}]",
                    labels[k], t0, t1
                ));
                last = out;
                n += 1;
            }
        }
    }

    // 5. Media timeline: behind dulu (di bawah), lalu full/card/pip/sticker di atas.
    let mut media_ordered: Vec<&MediaOverlay> = p.media.iter().collect();
    media_ordered.sort_by_key(|m| if m.mode == "behind" { 0 } else { 1 });
    let mut media_inputs: Vec<MediaInput> = Vec::new();
    let has_clean = p.clean_out
        && p.media.iter().any(|m| {
            m.mode == "behind" && m.end_s.min(off + p.duration_s) - m.start_s.max(off) >= 0.05
        });
    let mut clean_last = String::new();
    if has_clean {
        chains.push(format!("[{last}]split=2[vmain][vcl]"));
        last = "vmain".to_string();
        clean_last = "vcl".to_string();
    }
    for m in media_ordered {
        let a = m.start_s.max(off);
        let b = m.end_s.min(off + p.duration_s);
        if b - a < 0.05 {
            continue;
        }
        let dur = format!("{:.3}", b - a + 0.1);
        let args = if m.is_video {
            let ss = format!("{:.3}", m.src_in_s + (a - m.start_s));
            vec!["-stream_loop".into(), "-1".into(), "-ss".into(), ss, "-t".into(), dur]
        } else {
            vec!["-framerate".into(), "30".into(), "-loop".into(), "1".into(), "-t".into(), dur]
        };
        let input_idx = 1 + image_inputs.len() + media_inputs.len();
        media_inputs.push(MediaInput { args, path: m.path.clone() });
        let out = format!("mv{}", media_inputs.len() - 1);
        media_chains(m, input_idx, &last, &out, a, b, p.target_w, p.target_h, frame_h, &mut chains);
        last = format!("{out}o");
        if has_clean && m.mode != "behind" {
            let cout = format!("cv{}", media_inputs.len() - 1);
            media_chains(m, input_idx, &clean_last, &cout, a, b, p.target_w, p.target_h, frame_h, &mut chains);
            clean_last = format!("{cout}o");
        }
    }
    if let Some(bar) = frame_h.map(|fh| (h - fh) / 2).filter(|b| *b > 0) {
        let bars = format!(
            "drawbox=x=0:y=0:w=iw:h={bar}:color=black:t=fill,drawbox=x=0:y=ih-{bar}:w=iw:h={bar}:color=black:t=fill"
        );
        chains.push(format!("[{last}]{bars}[vframe]"));
        last = "vframe".to_string();
        if has_clean {
            chains.push(format!("[{clean_last}]{bars}[vclframe]"));
            clean_last = "vclframe".to_string();
        }
    }

    // 6. ASS (teks, kartu, caption) paling atas
    let ass = p.ass_suffix.trim_start_matches(',');
    let unshift = if shift.is_empty() { "" } else { ",setpts=PTS-STARTPTS" };
    if p.base_out {
        // Ada media behind: latar Live diambil dari cabang bersih (Live menggambar aset sendiri;
        // tanpa person-matte aset yang dibakar di sini akan menutupi muka).
        if has_clean {
            chains.push(format!("[{clean_last}]split=2[vclpre][vbsrc]"));
            clean_last = "vclpre".to_string();
        } else {
            chains.push(format!("[{last}]split=2[vpre][vbsrc]"));
            last = "vpre".to_string();
        }
        // Sisi terpendek 540 px berapa pun resolusi render (preview 720p maupun 1080p).
        let f = (540.0 / w.min(h) as f64).min(1.0);
        let (bw, bh) = (even(w as f64 * f), even(h as f64 * f));
        chains.push(format!("[vbsrc]scale={bw}:{bh}{unshift}[vbase]"));
    }
    let end_fade_suffix = p
        .effects
        .iter()
        .find(|fx| fx.preset == "end_fade_to_black" && fx.end_s > fx.start_s)
        .map(|fx| {
            let st = (fx.start_s - off).max(0.0);
            let d = (fx.end_s - fx.start_s).max(0.05);
            let tail = if fx.intensity > 0.01 {
                format!(",tpad=stop_mode=add:stop_duration={:.3}:color=black", fx.intensity.clamp(0.0, 2.0))
            } else {
                String::new()
            };
            format!(",fade=t=out:st={st:.3}:d={d:.3}{tail}")
        })
        .unwrap_or_default();

    let glass_ass = p.glass_ass_suffix.trim_start_matches(',');
    if !glass_ass.is_empty() {
        // Textured Liquid-Glass Exclusion Blend Mode (Malaka & Quote Serif Kinetic Card v3):
        // 1. Kanvas hitam (0,0,0) + teks ASS putih -> dikalikan tekstur paper/film grain halus
        //    (0 * grain = 0 di luar huruf sehingga 0% noise bocor ke video latar; huruf mewarisi tekstur organik!).
        // 2. Dikomposit lewat `blend=all_mode=exclusion`: putih di atas sweater gelap, abu-kaca elegan di atas
        //    dinding terang, & gelap-inversi di atas kerah putih — bereaksi dinamis dengan gerak tubuh.
        chains.push(format!(
            "color=c=black:s={w}x{h}:r=30:d={:.3},setpts=PTS+{off:.4}/TB,format=gbrp,\
             {glass_ass}:original_size={w}x{h},format=gbrp[vglraw]",
            p.duration_s + 0.1
        ));
        chains.push(format!(
            "color=c=#F7F7F7:s=180x320:d=0.04:r=30,format=gbrp,\
             noise=alls=10:allf=u,loop=-1:size=1:start=0,setpts=N/30/TB,\
             scale={w}:{h}:flags=bilinear,format=gbrp[vglgr]"
        ));
        chains.push(
            "[vglraw][vglgr]blend=all_mode=multiply:shortest=1,format=gbrp[vgltxt]".to_string(),
        );
        chains.push(format!("[{last}]fps=30,format=gbrp[vglbase]"));
        chains.push(
            "[vglbase][vgltxt]blend=all_mode=exclusion:all_opacity=0.98:shortest=1,format=gbrp,format=yuv420p[vgl]"
                .to_string(),
        );
        last = "vgl".into();
    }

    if !ass.is_empty() {
        let (tw, th) = (w, h);
        if w <= 720 {
            // Fast 30fps preview path: skip 60fps gbrap + tmix=2 overhead on draft previews.
            chains.push(format!(
                "color=c=black@0:s={tw}x{th}:r=30:d={:.3},setpts=PTS+{off:.4}/TB,format=rgba,\
                 {ass}:alpha=1:original_size={w}x{h}[vtxt]",
                p.duration_s + 0.1
            ));
        } else {
            let (txt_fps, tmix_n) = (60, 2);
            chains.push(format!(
                "color=c=black@0:s={tw}x{th}:r={txt_fps}:d={:.3},setpts=PTS+{off:.4}/TB,format=gbrap,\
                 {ass}:alpha=1:original_size={w}x{h},\
                 premultiply=inplace=1,tmix=frames={tmix_n},unpremultiply=inplace=1,\
                 fps=30,format=rgba[vtxt]",
                p.duration_s + 0.1
            ));
        }
        chains.push(format!("[{last}][vtxt]overlay=format=auto:shortest=1[vtx]"));
        last = "vtx".into();
    }
    if !post_text_effects.is_empty() {
        // Pisahkan opening_lens_blur, closing_lens_blur, flash_blur_v2 & film_burn_v2 untuk
        // dirender via alpha-blended continuous optics (kurva fade=alpha=1 kontinu per frame).
        // Mode blur: 0 = opening (out), 1 = closing (in), 2 = flash_blur_v2 (asymmetric snap-in -> slow resolve).
        let mut cont_blurs: Vec<(u8, f64, f64)> = Vec::new();
        let mut film_burns: Vec<(f64, f64, f64)> = Vec::new();
        let mut film_burns_35: Vec<(f64, f64, f64)> = Vec::new();
        let mut other_post: Vec<TimedEffect> = Vec::new();
        for fx in &post_text_effects {
            if fx.preset == "film_burn_v2" {
                let a = fx.start_s.max(0.0);
                let b = fx.end_s.max(a + 0.08);
                film_burns.push((a, b, fx.intensity.clamp(0.3, 1.0)));
                continue;
            }
            if fx.preset == "film_burn_35mm" {
                let a = fx.start_s.max(0.0);
                let b = fx.end_s.max(a + 0.14);
                film_burns_35.push((a, b, fx.intensity.clamp(0.4, 1.0)));
                continue;
            }
            let mode = match fx.preset.as_str() {
                "opening_lens_blur" => Some(0u8),
                "closing_lens_blur" => Some(1u8),
                "flash_blur_v2" => Some(2u8),
                _ => None,
            };
            if let Some(m) = mode {
                let a = fx.start_s.max(0.0);
                let b = fx.end_s.max(a + 0.04);
                cont_blurs.push((m, a, b));
            } else {
                other_post.push(fx.clone());
            }
        }
        if !cont_blurs.is_empty() {
            let en_expr = cont_blurs
                .iter()
                .map(|&(_, a, b)| format!("between(t\\,{a:.3}\\,{b:.3})"))
                .collect::<Vec<_>>()
                .join("+");
            chains.push(format!("[{last}]split[vbl_sharp][vbl_src]"));
            chains.push(format!(
                "[vbl_src]gblur=sigma=21.0:enable='{en_expr}',\
                 eq=brightness=0.05:contrast=1.02:enable='{en_expr}',\
                 format=yuva420p[vbl_raw]"
            ));
            let n = cont_blurs.len();
            if n > 1 {
                let outs = (0..n).map(|k| format!("[vbl_in{k}]")).collect::<String>();
                chains.push(format!("[vbl_raw]split={n}{outs}"));
            }
            let mut cur = "vbl_sharp".to_string();
            for (k, &(mode, a, b)) in cont_blurs.iter().enumerate() {
                let src_lbl = if n == 1 { "vbl_raw".to_string() } else { format!("vbl_in{k}") };
                let faded_lbl = format!("vbl_f{k}");
                let out_lbl = format!("vbl_m{k}");
                let dur = (b - a).max(0.04);
                let fade_chain = match mode {
                    0 => format!("fade=t=out:st={a:.3}:d={dur:.3}:alpha=1"),
                    1 => format!("fade=t=in:st={a:.3}:d={dur:.3}:alpha=1"),
                    _ => {
                        // Asymmetric ala ssstik: cepat masuk blur (~70ms) lalu pelan fokus tajam (~500ms)
                        let din = (dur * 0.14).clamp(0.04, 0.09);
                        let dout = (dur - din).max(0.04);
                        let mid = a + din;
                        format!("fade=t=in:st={a:.3}:d={din:.3}:alpha=1,fade=t=out:st={mid:.3}:d={dout:.3}:alpha=1")
                    }
                };
                chains.push(format!("[{src_lbl}]{fade_chain}[{faded_lbl}]"));
                chains.push(format!(
                    "[{cur}][{faded_lbl}]overlay=0:0:format=auto:eof_action=pass:enable='between(t\\,{a:.3}\\,{b:.3})'[{out_lbl}]"
                ));
                cur = out_lbl;
            }
            last = cur;
        }
        // Continuous golden-amber + creamy-white optical light-leak (persis ssstik 00:08.60)
        if !film_burns.is_empty() {
            let mut cur = last;
            for (k, &(a, b, intensity)) in film_burns.iter().enumerate() {
                let dur = (b - a).max(0.12);
                let cut_mid = a + dur * 0.34;
                // Layer 1: Golden-amber flare (kiri-tengah hangat, pre-cut -> puncak cut)
                let a1 = a;
                let d1_in = (cut_mid - a1).max(0.03);
                let d1_out = (dur * 0.42).max(0.04);
                let b1 = (cut_mid + d1_out).min(b);
                let alpha_gold = (210.0 * intensity).round().clamp(80.0, 235.0);
                let g_lbl = format!("fb_g{k}");
                let gm_lbl = format!("fb_gm{k}");
                chains.push(format!(
                    "color=c=black:s=64x64:d=0.04:r=30,format=rgba,\
                     geq=r='255':g='192+48*clip(1-hypot(X/W-0.38\\,Y/H-0.48)*1.3\\,0\\,1)':b='42+110*clip(1-hypot(X/W-0.38\\,Y/H-0.48)*1.6\\,0\\,1)':\
                     a='{alpha_gold:.0}*(0.55+0.45*clip(1-hypot(X/W-0.38\\,Y/H-0.48)*1.2\\,0\\,1))',\
                     loop=-1:size=1:start=0,setpts=N/30/TB,scale={w}:{h}:flags=bilinear,\
                     fade=t=in:st={a1:.3}:d={d1_in:.3}:alpha=1,\
                     fade=t=out:st={cut_mid:.3}:d={d1_out:.3}:alpha=1[{g_lbl}]"
                ));
                chains.push(format!(
                    "[{cur}][{g_lbl}]overlay=0:0:format=auto:shortest=1:enable='between(t\\,{a1:.3}\\,{b1:.3})'[{gm_lbl}]"
                ));
                cur = gm_lbl;

                // Layer 2: Creamy white-peach optical bloom (puncak cut -> ekor halus)
                let a2 = (cut_mid - 0.025).max(a);
                let d2_in = 0.045_f64;
                let mid2 = a2 + d2_in;
                let d2_out = (b - mid2).max(0.05);
                let alpha_cream = (195.0 * intensity).round().clamp(70.0, 225.0);
                let c_lbl = format!("fb_c{k}");
                let cm_lbl = format!("fb_cm{k}");
                chains.push(format!(
                    "color=c=black:s=64x64:d=0.04:r=30,format=rgba,\
                     geq=r='255':g='242':b='228':\
                     a='{alpha_cream:.0}*(0.42+0.58*clip(abs(X/W-0.55)*1.7\\,0\\,1))',\
                     loop=-1:size=1:start=0,setpts=N/30/TB,scale={w}:{h}:flags=bilinear,\
                     fade=t=in:st={a2:.3}:d={d2_in:.3}:alpha=1,\
                     fade=t=out:st={mid2:.3}:d={d2_out:.3}:alpha=1[{c_lbl}]"
                ));
                chains.push(format!(
                    "[{cur}][{c_lbl}]overlay=0:0:format=auto:shortest=1:enable='between(t\\,{a2:.3}\\,{b:.3})'[{cm_lbl}]"
                ));
                cur = cm_lbl;
            }
            last = cur;
        }
        if !film_burns_35.is_empty() {
            append_film_burn_35mm_overlays(&mut chains, &mut last, w, h, &film_burns_35, "fb35");
        }
        if !other_post.is_empty() {
            let mut adj = format!("[{last}]null");
            append_effects_merged(&mut adj, &other_post);
            adj.push_str("[vadj]");
            chains.push(adj);
            last = "vadj".into();
        }
    }
    if end_fade_suffix.is_empty() {
        chains.push(format!("[{last}]null{unshift}[vout]"));
    } else {
        let f = end_fade_suffix.trim_start_matches(',');
        chains.push(format!("[{last}]{f}{unshift}[vout]"));
    }
    if has_clean {
        chains.push(format!("[{clean_last}]null{unshift}{end_fade_suffix}[vclean]"));
    }

    // 6. Audio: SFX dari plan + scene
    let mut audio_inputs = Vec::new();
    let first_audio_input = 1 + image_inputs.len() + media_inputs.len();
    let sfx = build_sfx_chains(
        p.plan,
        p.scene,
        p.timeline_sfx,
        first_audio_input,
        (off * 1000.0).round() as u32,
        ((off + p.duration_s) * 1000.0).round() as u32,
        &mut audio_inputs,
    );
    let has_audio_mix = sfx.is_some();
    if let Some(a) = sfx {
        chains.push(a);
    }

    MotionGraph {
        filter_complex: chains.join(";\n"),
        image_inputs,
        media_inputs,
        audio_inputs,
        has_audio_mix,
        has_clean,
    }
}

/// Rantai persiapan satu gambar overlay: hasilnya berlabel "<label>p" + ekspresi x/y overlay.
fn image_overlay(img: &ImageEl, label: &str) -> (String, String, String) {
    let t0 = img.t0 as f64 / 1000.0;
    let t1 = img.t1 as f64 / 1000.0;
    let d = (img.in_ms.max(80) as f64) / 1000.0;
    let size = even(img.w.max(8.0));
    let u = format!("clip((t-{:.3})/{:.3}\\,0\\,1)", t0, d);
    let mut f = format!("[{label}]scale={size}:-2:flags=bicubic");
    let mut x = format!("{:.1}-{}/2", img.x, size);
    let mut y = format!("{:.1}-overlay_h/2", img.y);
    match img.anim_in {
        AnimIn::Pop | AnimIn::Slam => {
            let p = if img.anim_in == AnimIn::Slam {
                format!("(1.6-0.6*{})", ease_of(Ease::OutCubic, &u))
            } else {
                format!("max(0.02\\,{})", ease_of(Ease::OutBack, &u))
            };
            f.push_str(&format!(",scale=w='max(2\\,trunc({size}*{p}/2)*2)':h=-2:eval=frame"));
            x = format!("{:.1}-{size}*{p}/2", img.x);
            y = format!("{:.1}-{:.1}*{p}", img.y, img.w / 2.0);
            if img.anim_in == AnimIn::Slam {
                f.push_str(&format!(",fade=t=in:st={:.3}:d={:.3}:alpha=1", t0, (d * 0.5).max(0.04)));
            }
        }
        AnimIn::Draw | AnimIn::MaskUp => {
            f.push_str(&format!(
                ",geq=r='r(X\\,Y)':g='g(X\\,Y)':b='b(X\\,Y)':a='alpha(X\\,Y)*lte(X\\,W*{})'",
                ease_of(img.ease, &format!("clip((T-{:.3})/{:.3}\\,0\\,1)", t0, d))
            ));
        }
        AnimIn::RiseFade | AnimIn::SlideLeft | AnimIn::SlideRight => {
            f.push_str(&format!(",fade=t=in:st={:.3}:d={:.3}:alpha=1", t0, d));
            let e = ease_of(Ease::OutCubic, &u);
            match img.anim_in {
                AnimIn::RiseFade => y = format!("{}+{:.1}*(1-{})", y, img.w * 0.25, e),
                AnimIn::SlideLeft => x = format!("{}+{:.1}*(1-{})", x, img.w * 0.6, e),
                _ => x = format!("{}-{:.1}*(1-{})", x, img.w * 0.6, e),
            }
        }
        _ => {
            f.push_str(&format!(",fade=t=in:st={:.3}:d={:.3}:alpha=1", t0, d));
        }
    }
    if img.anim_out.is_some() && t1 - t0 > 0.5 {
        f.push_str(&format!(",fade=t=out:st={:.3}:d=0.18:alpha=1", (t1 - 0.18).max(t0)));
    }
    f.push_str(&format!("[{label}p]"));
    (f, x, y)
}

/// Rantai audio SFX (plan + scene). File nyata dijadikan input agar aman dari escaping path.
fn build_sfx_chains(
    plan: &ResolvedMotionPlan,
    scene: Option<&MotionScene>,
    timeline: &[TimelineSfx],
    first_input: usize,
    window_start_ms: u32,
    window_end_ms: u32,
    audio_inputs: &mut Vec<PathBuf>,
) -> Option<String> {
    struct Cue {
        id: String,
        at_ms: u32,
        vol: f32,
        file: Option<PathBuf>,
    }
    let mut cues: Vec<Cue> = Vec::new();
    for beat in &plan.beats {
        for s in &beat.sfx {
            cues.push(Cue {
                id: s.id.clone(),
                at_ms: beat.start_ms + s.at_ms,
                vol: s.vol,
                file: s.file_path.as_deref().and_then(crate::motion_scene::resolve_asset_file),
            });
        }
    }
    if let Some(scene) = scene {
        for s in &scene.sfx {
            cues.push(Cue { id: s.id.clone(), at_ms: s.at_ms, vol: s.vol, file: s.file.clone() });
        }
    }
    for s in timeline {
        cues.push(Cue {
            id: s.id.clone(),
            at_ms: s.at_ms,
            vol: s.vol,
            file: s.file.clone(),
        });
    }
    cues.retain(|c| c.at_ms >= window_start_ms && c.at_ms < window_end_ms);
    for c in &mut cues {
        c.at_ms -= window_start_ms;
    }
    cues.sort_by_key(|c| c.at_ms);
    // Hindari tumpukan SFX (identik atau beda) dalam jendela singkat — mix siluet.
    // Whoosh berjarak minimal 3 s: rentetan whoosh terasa lebay, aksen pendek tetap boleh rapat.
    let is_whoosh = |id: &str| {
        let s = id.to_uppercase();
        s.contains("WHOOSH") || s.contains("SWOOSH") || s.contains("RISER") || s.contains("TRANSITION")
    };
    let mut deduped: Vec<Cue> = Vec::new();
    for c in cues {
        if deduped.iter().any(|d| {
            c.at_ms.abs_diff(d.at_ms) < 180 && (d.id == c.id || c.at_ms.abs_diff(d.at_ms) < 90)
        }) {
            continue;
        }
        if is_whoosh(&c.id) && deduped.iter().any(|d| is_whoosh(&d.id) && c.at_ms.abs_diff(d.at_ms) < 3000) {
            continue;
        }
        deduped.push(c);
    }
    deduped.truncate(22);
    if deduped.is_empty() {
        return None;
    }

    let mut chains = Vec::new();
    let mut labels = Vec::new();
    for (i, c) in deduped.iter().enumerate() {
        let label = format!("sfx{}", i);
        let delay = format!("adelay={}|{}", c.at_ms, c.at_ms);
        // Cap volume siluet untuk SFX motion AI. File user (file_*) boleh lebih keras.
        let is_user_file = c.id.starts_with("file_")
            || c.file
                .as_ref()
                .map(|p| {
                    let s = p.to_string_lossy();
                    !s.contains("assets/sfx") && !s.contains("assets\\sfx")
                })
                .unwrap_or(false);
        let vol = if is_user_file {
            c.vol.clamp(0.2, 1.0)
        } else if is_whoosh(&c.id) {
            (c.vol * 0.65).clamp(0.04, 0.20)
        } else {
            (c.vol * 0.85).clamp(0.05, 0.32)
        };
        match &c.file {
            Some(file) => {
                let idx = match audio_inputs.iter().position(|q| q == file) {
                    Some(pos) => pos,
                    None => {
                        audio_inputs.push(file.clone());
                        audio_inputs.len() - 1
                    }
                };
                // Satu input bisa dipakai beberapa kali: asplit dibuat terpisah di bawah
                labels.push((label.clone(), Some(first_input + idx)));
                chains.push(format!(
                    "{{IN{}}}aformat=sample_rates=44100:channel_layouts=stereo,volume={vol:.2},{delay}[{label}]",
                    first_input + idx
                ));
            }
            None => {
                let synth = synth_sfx(&c.id);
                labels.push((label.clone(), None));
                chains.push(format!(
                    "{synth},aformat=sample_rates=44100:channel_layouts=stereo,volume={vol:.2},{delay}[{label}]"
                ));
            }
        }
    }

    // Pecah input audio yang dipakai berulang dengan asplit
    let mut prefix = Vec::new();
    for (k, _) in audio_inputs.iter().enumerate() {
        let idx = first_input + k;
        let users: Vec<usize> = labels
            .iter()
            .enumerate()
            .filter(|(_, (_, inp))| *inp == Some(idx))
            .map(|(i, _)| i)
            .collect();
        if users.len() == 1 {
            let u = users[0];
            chains[u] = chains[u].replace(&format!("{{IN{}}}", idx), &format!("[{}:a]", idx));
        } else if users.len() > 1 {
            let outs: Vec<String> = users.iter().map(|u| format!("a{}_{}", idx, u)).collect();
            prefix.push(format!(
                "[{}:a]asplit={}{}",
                idx,
                users.len(),
                outs.iter().map(|o| format!("[{o}]")).collect::<String>()
            ));
            for (u, o) in users.iter().zip(outs.iter()) {
                chains[*u] = chains[*u].replace(&format!("{{IN{}}}", idx), &format!("[{o}]"));
            }
        }
    }

    let mix_inputs: String = std::iter::once("[0:a]".to_string())
        .chain(labels.iter().map(|(l, _)| format!("[{l}]")))
        .collect();
    let mut all = prefix;
    all.extend(chains);
    all.push(format!(
        "{mix_inputs}amix=inputs={}:duration=first:normalize=0:dropout_transition=0,alimiter=limit=0.95[aout]",
        labels.len() + 1
    ));
    Some(all.join(";\n"))
}

fn synth_sfx(id: &str) -> &'static str {
    // Synth pendek & lembut (volume akhir di-cap lagi di build_sfx_chains).
    let s = id.to_uppercase();
    if s.contains("SOFT") && (s.contains("WHOOSH") || s.contains("TRANSITION")) {
        "anoisesrc=d=0.16:c=pink:r=44100,afade=t=in:ss=0:d=0.04,afade=t=out:st=0.06:d=0.10,bandpass=f=900:w=500,volume=0.55"
    } else if s.contains("WHOOSH") || s.contains("RISER") || s.contains("TRANSITION") || s.contains("SLIDE") {
        "anoisesrc=d=0.18:c=pink:r=44100,afade=t=in:ss=0:d=0.04,afade=t=out:st=0.07:d=0.11,bandpass=f=850:w=550,volume=0.60"
    } else if s.contains("POP") || s.contains("BUBBLE") {
        "sine=f=720:d=0.06:r=44100,afade=t=out:st=0.01:d=0.05,volume=0.50"
    } else if s.contains("CLICK") || s.contains("TICK") || s.contains("KEYBOARD") {
        "sine=f=1400:d=0.03:r=44100,afade=t=out:st=0.005:d=0.025,volume=0.45"
    } else if s.contains("IMPACT") || s.contains("DROP") || s.contains("SLAM") || s.contains("BOOM") || s.contains("BASS") {
        // Soft thump — bukan bass yang menggelegar.
        "sine=f=110:d=0.14:r=44100,afade=t=out:st=0.02:d=0.12,volume=0.40"
    } else if s.contains("CASH") || s.contains("CHIME") || s.contains("DING") {
        "sine=f=1760:d=0.12:r=44100,afade=t=out:st=0.02:d=0.10,volume=0.45"
    } else if s.contains("SCRATCH") || s.contains("BUZZER") || s.contains("WRONG") {
        "anoisesrc=d=0.12:c=brown:r=44100,bandpass=f=1200:w=600,volume=0.40"
    } else {
        "anoisesrc=d=0.12:c=pink:r=44100,afade=t=out:st=0.03:d=0.09,volume=0.40"
    }
}

/// Kompatibilitas: filter video motion tanpa scene/face (dipakai test & jalur lama).
pub fn build_ffmpeg_motion_filter(
    plan: &ResolvedMotionPlan,
    target_w: u32,
    target_h: u32,
    duration_s: f64,
    ass_suffix: &str,
) -> String {
    let g = build_motion_graph(&GraphParams {
        angles: &[],
        media: &[],
        plan,
        effects: &[],
        timeline_sfx: &[],
        fill: BaseFill::Crop,
        scene: None,
        face: None,
        src_size: None,
        target_w,
        target_h,
        duration_s,
        ass_suffix,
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
    g.filter_complex
        .split(";\n")
        .filter(|c| !c.contains("[aout]") && !c.contains("[sfx"))
        .collect::<Vec<_>>()
        .join(";")
}

/// Kompatibilitas: rantai audio SFX dari plan saja (file nyata via amovie tidak lagi dipakai).
pub fn build_ffmpeg_sfx_filter(plan: &ResolvedMotionPlan) -> Option<String> {
    let mut inputs = Vec::new();
    build_sfx_chains(plan, None, &[], 1, 0, u32::MAX, &mut inputs)
}

pub fn escape_filter_path(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/").replace(':', "\\:").replace('\'', "\\'")
}

#[cfg(test)]
mod tests {
    use super::*;
    use clipforge_motion::resolve::{ResolvedBackground, ResolvedSfx};
    use clipforge_motion::spec::{CameraKeyframe, CompositionFamily, FrameShape, Shake, TransitionSpec, VideoTransform};

    #[test]
    fn behind_resolve_keeps_center_when_box_grows() {
        // Pusat di tengah: membesarkan box tidak menggeser pivot.
        let small = BehindTransform {
            box_w_frac: 0.40,
            box_h_frac: 0.30,
            crop_frac: 0.0,
            crop_y_frac: 0.0,
            content_zoom: 1.0,
            center_x: 0.50,
            center_y: 0.32,
        }
        .resolve(1080, 1920);
        let big = BehindTransform {
            box_w_frac: 1.0,
            box_h_frac: 0.50, // masih muat di Y=0.32 tanpa clamp keluar
            crop_frac: 0.0,
            crop_y_frac: 0.0,
            content_zoom: 1.0,
            center_x: 0.50,
            center_y: 0.32,
        }
        .resolve(1080, 1920);
        let cx_s = small.offset_x as f64 + small.box_w as f64 / 2.0;
        let cx_b = big.offset_x as f64 + big.box_w as f64 / 2.0;
        let cy_s = small.offset_y as f64 + small.box_h as f64 / 2.0;
        let cy_b = big.offset_y as f64 + big.box_h as f64 / 2.0;
        assert!((cx_s - cx_b).abs() < 1.5, "cx {cx_s} vs {cx_b}");
        assert!((cy_s - cy_b).abs() < 1.5, "cy {cy_s} vs {cy_b}");
        assert!((cx_s - 540.0).abs() < 1.5);
        assert_eq!(big.box_w, 1080, "Lebar 100% mentok kanvas");
        assert_eq!(big.offset_x, 0);
        assert!(big.cover_w >= big.box_w && big.cover_h >= big.box_h);

        // Box sangat tinggi → pusat diklem agar tidak keluar kanvas.
        let tall = BehindTransform {
            box_w_frac: 1.0,
            box_h_frac: 0.80,
            crop_frac: 0.0,
            crop_y_frac: 0.0,
            content_zoom: 1.0,
            center_x: 0.50,
            center_y: 0.20,
        }
        .resolve(1080, 1920);
        assert_eq!(tall.offset_x, 0);
        assert!(tall.offset_y >= 0);
        assert!(tall.offset_y as u32 + tall.box_h <= 1920);
    }

    #[test]
    fn behind_crop_zooms_cover_target() {
        let r = BehindTransform {
            box_w_frac: 0.50,
            box_h_frac: 0.40,
            crop_frac: 0.20,
            crop_y_frac: 0.20,
            content_zoom: 1.0,
            center_x: 0.5,
            center_y: 0.5,
        }
        .resolve(1080, 1920);
        let zoom = 1.0 / 0.80;
        assert!((r.cover_w as f64 - r.box_w as f64 * zoom).abs() <= 2.0);

        let out = BehindTransform {
            box_w_frac: 1.0,
            box_h_frac: 0.65,
            crop_frac: 0.0,
            crop_y_frac: 0.0,
            content_zoom: 0.70,
            center_x: 0.5,
            center_y: 0.5,
        }
        .resolve(1080, 1920);
        assert!(out.cover_w < out.box_w, "zoom out: cover lebih sempit dari bingkai");
        assert!(out.cover_h < out.box_h);
    }

    fn max_paren_depth(e: &str) -> usize {
        let (mut d, mut m) = (0usize, 0usize);
        for c in e.chars() {
            match c {
                '(' => {
                    d += 1;
                    m = m.max(d);
                }
                ')' => d = d.saturating_sub(1),
                _ => {}
            }
        }
        m
    }

    #[test]
    fn long_track_expr_stays_shallow_and_piecewise() {
        let mut tr = Track::new(1.0);
        for i in 0..120 {
            let t0 = i as f64 * 0.5;
            tr.push(t0, t0 + 0.3, 1.0 + (i % 3) as f64 * 0.1, 1.0 + ((i + 1) % 3) as f64 * 0.1, Ease::OutCubic);
        }
        let e = tr.expr();
        assert!(max_paren_depth(&e) < 40, "depth {}", max_paren_depth(&e));
        assert_eq!(e.matches("if(").count(), 240);
        let ov = override_expr(e, &(0..60).map(|i| (i as f64, i as f64 + 0.4, 2.0)).collect::<Vec<_>>());
        assert!(max_paren_depth(&ov) < 50, "depth {}", max_paren_depth(&ov));
    }

    #[test]
    fn keep_ranges_none_for_contiguous_video() {
        let spec = serde_json::json!({ "timeline_segments": { "video": [
            { "start_ms": 10_000, "end_ms": 15_000 },
            { "start_ms": 15_100, "end_ms": 20_000 },
        ]}});
        assert!(timeline_keep_ranges(&spec, 10.0, 20.0).is_none());
        assert!(timeline_keep_ranges(&serde_json::json!({}), 10.0, 20.0).is_none());
    }

    #[test]
    fn keep_ranges_skip_deleted_middle() {
        let spec = serde_json::json!({ "timeline_segments": { "video": [
            { "start_ms": 14_000, "end_ms": 20_000 },
            { "start_ms": 9_000, "end_ms": 12_000 },
        ]}});
        let r = timeline_keep_ranges(&spec, 10.0, 20.0).unwrap();
        assert_eq!(r, vec![(0.0, 2.0), (4.0, 10.0)]);
    }

    fn beat(start: u32, end: u32) -> ResolvedBeat {
        ResolvedBeat {
            beat_id: "beat_001".to_string(),
            start_ms: start,
            end_ms: end,
            duration_ms: end - start,
            family: CompositionFamily::PortraitBrollDuotone,
            axes: Default::default(),
            video_transform: VideoTransform {
                frame: FrameShape::Full,
                scale_from: 1.0,
                scale_to: 1.25,
                dur_ms: 400,
                ease: Ease::OutCubic,
                tilt_deg: 0.0,
                shake: None,
                desaturate: 0.0,
                dim_surround: 0.0,
            },
            background: ResolvedBackground {
                kind: "vignette_radial".to_string(),
                center_color: "0xEFEFEF".to_string(),
                edge_color: "0xBDBDBD".to_string(),
                grain: 0.04,
            },
            layers: vec![],
            sfx: vec![ResolvedSfx {
                id: "SFX_WHOOSH_SOFT".to_string(),
                at_ms: 100,
                vol: 0.85,
                file_path: None,
            }],
            enter_transition: None,
            exit_transition: None,
            camera_keyframes: vec![],
            micro_items: vec![],
            annotations: vec![],
            why: None,
            seed: 42,
        }
    }

    fn plan(beats: Vec<ResolvedBeat>) -> ResolvedMotionPlan {
        ResolvedMotionPlan {
            schema_version: "motion_plan/3".to_string(),
            style_pack_id: "editorial_light".to_string(),
            total_duration_ms: beats.iter().map(|b| b.end_ms).max().unwrap_or(0),
            beats,
        }
    }

    #[test]
    fn test_easing_expressions() {
        let linear = build_easing_expr(Ease::Linear, 0.0, 1.0);
        assert!(linear.contains("clip("));
        let out_cubic = build_easing_expr(Ease::OutCubic, 1.5, 0.5);
        assert!(out_cubic.contains("pow(1-"));
        let in_out_sine = build_easing_expr(Ease::InOutSine, 2.0, 1.2);
        assert!(in_out_sine.contains("cos(PI*"));
    }

    /// Tabel emas shared dengan `app/test/motion/ease_parity_test.dart`.
    /// Jangan ubah angka tanpa memperbarui tes Dart.
    #[test]
    fn ease_value_golden_parity_with_dart() {
        let u = [0.0, 0.25, 0.5, 0.75, 1.0];
        let check = |ease: Ease, expected: [f64; 5]| {
            for (i, &ui) in u.iter().enumerate() {
                let got = ease_value(ease, ui);
                assert!(
                    (got - expected[i]).abs() < 1e-9,
                    "{:?} u={ui}: got {got} expected {}",
                    ease,
                    expected[i]
                );
            }
        };
        check(Ease::Linear, [0.0, 0.25, 0.5, 0.75, 1.0]);
        check(Ease::OutCubic, [0.0, 0.578125, 0.875, 0.984375, 1.0]);
        check(Ease::InCubic, [0.0, 0.015625, 0.125, 0.421875, 1.0]);
        check(
            Ease::InOutSine,
            [0.0, 0.1464466094067262, 0.5, 0.8535533905932737, 1.0],
        );
        check(
            Ease::OutBack,
            [0.0, 0.8174096875, 1.0876975, 1.0641365625, 1.0],
        );
        check(
            Ease::OutExpo,
            [0.0, 0.8232233047033631, 0.96875, 0.99447572827198, 0.9990234375],
        );
        check(
            Ease::Spring,
            [0.0, 1.2646959177854336, 0.9419571408393528, 1.0089998517056675, 1.0],
        );
    }

    #[test]
    fn zoom_track_animates_per_beat() {
        let p = plan(vec![beat(0, 3000), beat(3000, 6000)]);
        let cam = build_camera_path(&p, None, None, 1080, 1920, 0.5, &[]);
        assert!((cam.zoom_at(0.0) - 1.0).abs() < 1e-3);
        assert!((cam.zoom_at(0.4) - 1.25).abs() < 1e-2);
        assert!(cam.zoom_at(2.9) > 1.25, "ken burns drift");
        assert!((cam.zoom_at(3.0) - 1.0).abs() < 2e-2, "reset di beat berikutnya");
    }

    #[test]
    fn camera_keyframes_drive_zoom() {
        let mut b = beat(2000, 8000);
        b.camera_keyframes = vec![
            CameraKeyframe { t: 2.1, zoom: 1.0, ..Default::default() },
            CameraKeyframe { t: 5.0, zoom: 1.8, ..Default::default() },
        ];
        let cam = build_camera_path(&plan(vec![b]), None, None, 1080, 1920, 0.5, &[]);
        assert!((cam.zoom_at(3.0) - 1.0).abs() < 1e-3);
        assert!((cam.zoom_at(5.0) - 1.8).abs() < 1e-2);
        assert!((cam.zoom_at(7.0) - 1.8).abs() < 1e-2);
    }

    #[test]
    fn zoom_bounce_transition_adds_bump() {
        let mut b = beat(1000, 4000);
        b.video_transform.scale_to = 1.0;
        b.enter_transition = Some(TransitionSpec { transition_type: "ZOOM_IN_BOUNCE".into(), duration: 0.3, sfx: None });
        let cam = build_camera_path(&plan(vec![b]), None, None, 1080, 1920, 0.5, &[]);
        assert!(cam.zoom_at(1.15) > 1.05);
        assert!((cam.zoom_at(2.0) - 1.0).abs() < 0.05);
    }

    #[test]
    fn split_screen_stacks_two_speakers_only_in_range() {
        let s = |cx: f64| (0..10).map(|i| FaceSample { t: i as f64, cx, cy: 0.4, w: 0.12 }).collect::<Vec<_>>();
        let face = FaceTrack { samples: s(0.7), second: s(0.25), ..Default::default() };
        let (top, bottom) = face.two_speakers_in(2.0, 4.5).expect("dua wajah");
        assert!(top.0 < bottom.0);
        let split = [(2.0, 4.5)];
        let g = build_motion_graph(&GraphParams {
            angles: &[],
            media: &[],
            plan: &plan(vec![beat(0, 10000)]),
            effects: &[],
            timeline_sfx: &[],
            fill: BaseFill::Crop,
            scene: None,
            face: Some(&face),
            src_size: Some((1920, 1080)),
            target_w: 1080,
            target_h: 1920,
            duration_s: 10.0,
            ass_suffix: "",
            glass_ass_suffix: "",
            time_offset_s: 0.0,
            split: &split,
            base_out: false,
            clean_out: false,
            split_face_frac: None,
            split_horizontal: false,
            split_face_first: true,
        face_bias_x: 0.5,
        face_bias_schedule: &[],
        });
        assert!(g.filter_complex.contains("[0:v]split[src0][srcS]"));
        assert!(g.filter_complex.contains("vstack"));
        assert!(g.filter_complex.contains("enable='between(t\\,2.000\\,4.500)'"));
        let single = FaceTrack { samples: s(0.5), second: Vec::new(), ..Default::default() };
        assert!(single.two_speakers_in(0.0, 10.0).is_none());
    }

    #[test]
    fn mixed_closeup_and_wide_shot_splits_only_the_wide_subrange() {
        // Pola aktual Klip 2: 6.13..7.93 close-up 1 orang, 8.29..9.73 wide shot 2 orang (w=0.10 & 0.06),
        // 10.09..10.81 close-up 1 orang.
        let mut samples = Vec::new();
        let mut second = Vec::new();
        for t in [6.13, 6.49, 7.21, 7.57, 7.93] {
            samples.push(FaceSample { t, cx: 0.51, cy: 0.28, w: 0.15 });
        }
        for t in [8.29, 8.65, 9.01, 9.37, 9.73] {
            samples.push(FaceSample { t, cx: 0.77, cy: 0.26, w: 0.10 });
            second.push(FaceSample { t, cx: 0.30, cy: 0.32, w: 0.06 });
        }
        for t in [10.09, 10.45, 10.81] {
            samples.push(FaceSample { t, cx: 0.47, cy: 0.25, w: 0.12 });
        }
        let face = FaceTrack { samples, second, ..Default::default() };
        let spans = face.wide_two_speaker_spans(6.0, 10.8);
        assert_eq!(spans.len(), 1);
        let ((sa, sb), (left, right)) = spans[0];
        assert!(sa >= 8.0 && sb <= 10.0, "hanya wide shot 8.29..9.73 yg di-split: {sa:.2}..{sb:.2}");
        assert!((left.0 - 0.30).abs() < 0.02 && (right.0 - 0.77).abs() < 0.02);
    }

    #[test]
    fn split_faces_are_measured_per_range_even_when_identities_swap() {
        // Klip berganti kamera: close-up (wajah tengah) lalu wide shot dua orang di 0.17 & 0.72,
        // dengan urutan samples/second yang bertukar di tengah rentang.
        let mut samples = Vec::new();
        let mut second = Vec::new();
        for i in 0..20 {
            let t = i as f64 * 0.5;
            if t < 5.0 {
                samples.push(FaceSample { t, cx: 0.47, cy: 0.3, w: 0.13 });
                if i % 3 == 0 {
                    second.push(FaceSample { t, cx: 0.93, cy: 0.4, w: 0.05 });
                }
            } else {
                let (x, y) = if t < 7.5 { (0.72, 0.17) } else { (0.17, 0.72) };
                samples.push(FaceSample { t, cx: x, cy: 0.35, w: 0.06 });
                second.push(FaceSample { t, cx: y, cy: 0.35, w: 0.06 });
            }
        }
        let face = FaceTrack { samples, second, ..Default::default() };
        let (top, bottom) = face.two_speakers_in(5.0, 9.5).expect("wide shot punya dua wajah");
        assert!((top.0 - 0.17).abs() < 0.02 && (bottom.0 - 0.72).abs() < 0.02);
        assert!(face.two_speakers_in(0.0, 4.5).is_none(), "close-up tidak boleh di-split");

        let split = [(0.5, 4.0), (5.5, 9.0)];
        let g = build_motion_graph(&GraphParams {
            angles: &[],
            media: &[],
            plan: &plan(vec![beat(0, 10000)]),
            effects: &[],
            timeline_sfx: &[],
            fill: BaseFill::Crop,
            scene: None,
            face: Some(&face),
            src_size: Some((640, 360)),
            target_w: 1080,
            target_h: 1920,
            duration_s: 10.0,
            ass_suffix: "",
            glass_ass_suffix: "",
            time_offset_s: 0.0,
            split: &split,
            base_out: false,
            clean_out: false,
            split_face_frac: None,
            split_horizontal: false,
            split_face_first: true,
        face_bias_x: 0.5,
        face_bias_schedule: &[],
        });
        assert!(g.filter_complex.contains("enable='between(t\\,5.500\\,9.000)'"));
        assert!(!g.filter_complex.contains("between(t\\,0.500\\,4.000)"));
    }

    #[test]
    fn speaker_change_times_rejects_cohost_pingpong_and_catches_real_speaker_turns() {
        // Skenario 2-shot statis (pembicara A di cx=0.33, co-host B di cx=0.70 selalu terlihat di `second`):
        // A bicara 0..16s dengan ping-pong sesaat 1.8s ke co-host di t=6.0..7.8s (harus DITOLAK),
        // lalu B benar-benar mengambil alih pada t=16.0..24.0s (harus TERDETEKSI tepat 1 kali di ~16s).
        let mut samples = Vec::new();
        let mut second = Vec::new();
        for i in 0..75 {
            let t = i as f64 * 0.333;
            let on_b = (6.0..7.8).contains(&t) || t >= 16.0;
            if on_b {
                samples.push(FaceSample { t, cx: 0.70, cy: 0.35, w: 0.125 });
                second.push(FaceSample { t, cx: 0.33, cy: 0.35, w: 0.195 });
            } else {
                samples.push(FaceSample { t, cx: 0.33, cy: 0.35, w: 0.195 });
                second.push(FaceSample { t, cx: 0.70, cy: 0.35, w: 0.125 });
            }
        }
        let face = FaceTrack { samples, second, shot_cuts: Vec::new() };
        let cuts = face.speaker_change_times();
        assert_eq!(cuts.len(), 1, "harus tepat 1 pergantian pembicara nyata (bukan lirikan co-host 1.8s): {cuts:?}");
        assert!(
            (cuts[0] - 16.0).abs() < 0.6,
            "timestamp harus tepat di perpindahan t≈16s, dapat {:?}",
            cuts
        );
    }

    #[test]
    fn card_inset_builds_glass_exclusion_text_layer() {
        let p = plan(vec![beat(0, 2000)]);
        let g = build_motion_graph(&GraphParams {
            plan: &p,
            angles: &[],
            media: &[],
            effects: &[],
            timeline_sfx: &[],
            fill: BaseFill::CardInset,
            scene: None,
            face: None,
            src_size: Some((1280, 720)),
            target_w: 1080,
            target_h: 1920,
            duration_s: 2.0,
            ass_suffix: ",ass='normal.ass'",
            glass_ass_suffix: ",ass='glass.ass'",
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
        assert!(g.filter_complex.contains("blend=all_mode=exclusion:all_opacity=0.98"));
        assert!(g.filter_complex.contains("[vglbase][vgltxt]blend=all_mode=exclusion"));
        assert!(g.filter_complex.contains("ass='glass.ass'"));
        assert!(g.filter_complex.contains("ass='normal.ass'"));
    }

    #[test]
    fn card_inset_builds_rounded_4x3_card_and_end_fade() {
        let p = plan(vec![beat(0, 2000)]);
        let fx = vec![
            TimedEffect {
                preset: "low_key_neutral_warm".into(),
                intensity: 0.35,
                start_s: 0.0,
                end_s: 2.0,
            },
            TimedEffect {
                preset: "end_fade_to_black".into(),
                intensity: 0.30,
                start_s: 1.67,
                end_s: 2.0,
            },
        ];
        let g = build_motion_graph(&GraphParams {
            plan: &p,
            angles: &[],
            media: &[],
            effects: &fx,
            timeline_sfx: &[],
            fill: BaseFill::CardInset,
            scene: None,
            face: None,
            src_size: Some((1280, 720)),
            target_w: 1080,
            target_h: 1920,
            duration_s: 2.0,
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
        assert!(g.filter_complex.contains("[card_src][card_mask]alphamerge=shortest=1[card_rgba]"));
        assert!(g.filter_complex.contains("color=c=black:s=1080x1920"));
        assert!(g.filter_complex.contains("fade=t=out:st=1.670:d=0.330"));
        assert!(g.filter_complex.contains("tpad=stop_mode=add:stop_duration=0.300:color=black"));

        if std::process::Command::new("ffmpeg").arg("-version").output().is_ok() {
            let out = std::env::temp_dir().join("clipforge_card_inset_test.mp4");
            let _ = std::fs::remove_file(&out);
            let st = std::process::Command::new("ffmpeg")
                .args([
                    "-y",
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc=size=1280x720:rate=30:duration=2[out0];anullsrc=r=44100:cl=stereo:d=2[out1]",
                    "-filter_complex",
                    &g.filter_complex,
                    "-map",
                    "[vout]",
                    "-map",
                    "[aout]",
                    "-c:v",
                    "libx264",
                    "-preset",
                    "ultrafast",
                ])
                .arg(&out)
                .output()
                .expect("ffmpeg card_inset");
            assert!(
                st.status.success(),
                "ffmpeg card_inset failed: {}",
                String::from_utf8_lossy(&st.stderr)
            );
            let _ = std::fs::remove_file(&out);
        }
    }

    #[test]
    fn manual_angle_overrides_crop_zoom_and_split() {
        let spec = serde_json::json!({ "reframe": [
            { "start_ms": 101000, "end_ms": 103000, "x": 0.9, "y": 0.5, "zoom": 1.5 },
            { "start_ms": 50000, "end_ms": 50010, "x": 0.1 }
        ]});
        let angles = ManualAngle::from_edit_spec(&spec, 100.0, 10.0);
        assert_eq!(angles.len(), 1, "segmen di luar klip / terlalu pendek dibuang");
        assert_eq!((angles[0].start_s, angles[0].end_s, angles[0].zoom), (1.0, 3.0, 1.5));

        let split = [(2.0, 4.0)];
        let g = build_motion_graph(&GraphParams {
            angles: &angles,
            media: &[],
            plan: &plan(vec![beat(0, 10000)]),
            effects: &[],
            timeline_sfx: &[],
            fill: BaseFill::Crop,
            scene: None,
            face: None,
            src_size: Some((1920, 1080)),
            target_w: 1080,
            target_h: 1920,
            duration_s: 10.0,
            ass_suffix: "",
            glass_ass_suffix: "",
            time_offset_s: 0.0,
            split: &split,
            base_out: false,
            clean_out: false,
            split_face_frac: None,
            split_horizontal: false,
            split_face_first: true,
        face_bias_x: 0.5,
        face_bias_schedule: &[],
        });
        let f = &g.filter_complex;
        // x=0.9 di sumber 16:9 -> jendela crop di kanan (base_x dibatasi 1.0)
        assert!(f.contains("if(between(t\\,1.000\\,3.000)\\,1.0000\\,"), "{f}");
        assert!(f.contains("if(between(t\\,1.000\\,3.000)\\,1.5000\\,1)"), "{f}");
        assert!(!f.contains("between(t\\,2.000\\,4.000)"), "split yang bertabrakan dengan angle dilewati");
    }

    #[test]
    fn frame_3x4_crops_into_portrait_box_and_masks_broll_and_cards() {
        let spec = serde_json::json!({
            "clip_style": { "grade": { "preset": "none" } },
            "card_moments": [{ "start_ms": 1200, "end_ms": 4000 }],
            "timeline_segments": { "media": [{ "file": "a.mp4", "kind": "video", "mode": "full", "start_ms": 5000, "end_ms": 8000 }] }
        });
        let effects = TimedEffect::from_style_grade(&spec, 10.0);
        assert!(effects.iter().any(|e| e.preset == "card_black" && e.start_s == 1.2 && e.end_s == 4.0));
        let media = MediaOverlay::from_edit_spec(&spec, Path::new("m"), 0.0, 10.0);
        let fill = BaseFill::from_crop_mode("frame_3x4");
        assert!(fill.follows_face());
        assert_eq!(fill.frame_height(1080, 1920), Some(1402));
        let g = build_motion_graph(&GraphParams {
            angles: &[],
            media: &media,
            plan: &plan(vec![beat(0, 10000)]),
            effects: &effects,
            timeline_sfx: &[],
            fill,
            scene: None,
            face: None,
            src_size: Some((1920, 1080)),
            target_w: 1080,
            target_h: 1920,
            duration_s: 10.0,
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
        let f = &g.filter_complex;
        // Sumber 16:9 di-crop ke 0.77 (832x1080), diperkecil ke 1080x1402 lalu diberi pita hitam
        assert!(f.contains("crop=832:1080:"), "{f}");
        assert!(f.contains("scale=1080:1402:flags=lanczos,pad=1080:1920:0:(oh-ih)/2:color=black"), "{f}");
        assert!(f.contains("drawbox=x=0:y=0:w=iw:h=ih:color=black:t=fill:enable='between(t\\,1.200\\,4.000)'"), "{f}");
        assert!(f.contains("scale=1080:1402:force_original_aspect_ratio=increase") && f.contains("crop=1080:1402"), "B-roll dimuat ke bingkai: {f}");
        assert!(f.contains("drawbox=x=0:y=0:w=iw:h=259:color=black:t=fill,drawbox=x=0:y=ih-259"), "{f}");
    }

    #[test]
    fn manual_split_angle_builds_two_panels() {
        let spec = serde_json::json!({ "reframe": [
            { "start_ms": 4000, "end_ms": 7000, "layout": "split", "x": 0.25, "y": 0.4, "zoom": 2.0, "x2": 0.75, "y2": 0.4, "zoom2": 2.0 }
        ]});
        let angles = ManualAngle::from_edit_spec(&spec, 0.0, 10.0);
        assert_eq!(angles[0].split, Some((0.75, 0.4, 2.0)));
        let g = build_motion_graph(&GraphParams {
            angles: &angles,
            media: &[],
            plan: &plan(vec![beat(0, 10000)]),
            effects: &[],
            timeline_sfx: &[],
            fill: BaseFill::Crop,
            scene: None,
            face: None,
            src_size: Some((1920, 1080)),
            target_w: 1080,
            target_h: 1920,
            duration_s: 10.0,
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
        let f = &g.filter_complex;
        // Panel 1080x960 (rasio 1.125) dari sumber 1080p, zoom 2: 608x540; kiri di x=0.25*1920-304=176
        assert!(f.contains("crop=608:540:176:162"), "{f}");
        assert!(f.contains("crop=608:540:1136:162"), "{f}");
        assert!(f.contains("vstack") && f.contains("enable='between(t\\,4.000\\,7.000)'"), "{f}");
    }

    #[test]
    fn face_track_pans_landscape_source() {
        let face = FaceTrack {
            samples: (0..20)
                .map(|i| FaceSample { t: i as f64 * 0.5, cx: if i < 10 { 0.3 } else { 0.7 }, cy: 0.4, w: 0.1 })
                .collect(),
            ..Default::default()
        };
        let cam = build_camera_path(&plan(vec![beat(0, 10000)]), Some(&face), Some(16.0 / 9.0), 1080, 1920, 0.5, &[]);
        let early = cam.base_x.value_at(1.0);
        let late = cam.base_x.value_at(9.5);
        assert!(early < 0.4, "awal mengikuti wajah kiri: {early}");
        assert!(late > 0.6, "akhir mengikuti wajah kanan: {late}");
    }

    #[test]
    fn close_up_after_long_flickering_wide_shot_is_still_framed() {
        // 38 detik wide shot: wajah utama berganti kiri/kanan tiap ~1 detik, lalu close-up di tengah
        let mut samples: Vec<FaceSample> = (0..114)
            .map(|i| FaceSample { t: i as f64 / 3.0, cx: if (i / 3) % 2 == 0 { 0.17 } else { 0.72 }, cy: 0.45, w: 0.09 })
            .collect();
        samples.extend((0..15).map(|i| FaceSample { t: 39.7 + i as f64 / 3.0, cx: 0.46, cy: 0.28, w: 0.13 }));
        let face = FaceTrack { samples, ..Default::default() };
        let cam = build_camera_path(&plan(vec![beat(0, 45000)]), Some(&face), Some(16.0 / 9.0), 1080, 1920, 0.5, &[]);
        let cw = (1080.0 / 1920.0) / (16.0 / 9.0);
        let want = (0.46 - cw / 2.0) / (1.0 - cw);
        let got = cam.base_x.value_at(41.5);
        assert!((got - want).abs() < 0.05, "close-up harus di-crop di wajah: {got} vs {want}");
    }

    #[test]
    fn graph_contains_per_frame_zoom_and_mix_without_normalize() {
        let mut b = beat(0, 3000);
        b.video_transform.tilt_deg = 2.0;
        b.video_transform.shake = Some(Shake { amp: 8.0, decay_ms: 200 });
        let p = plan(vec![b]);
        let g = build_motion_graph(&GraphParams {
            angles: &[],
            media: &[],
            plan: &p,
            effects: &[],
            timeline_sfx: &[],
            fill: BaseFill::Crop,
            scene: None,
            face: None,
            src_size: Some((1920, 1080)),
            target_w: 1080,
            target_h: 1920,
            duration_s: 3.0,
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
        assert!(g.filter_complex.contains("eval=frame"));
        assert!(g.filter_complex.contains("rotate=a="));
        assert!(g.filter_complex.contains("[vout]"));
        assert!(g.filter_complex.contains("normalize=0"));
        assert!(g.filter_complex.contains("adelay=100|100"));
    }

    #[test]
    fn timeline_effects_parse_and_apply_only_in_range() {
        let spec = serde_json::json!({
            "timeline_segments": { "effect": [
                { "id": "e1", "start_ms": 11000, "end_ms": 13000, "filter": "Vibrant", "intensity": 0.5 },
                { "id": "old", "start_ms": 10000, "end_ms": 40000, "label": "Filter: Vibrant (80%)" },
                { "id": "e2", "start_ms": 9000, "end_ms": 10500, "filter": "Noir" },
                { "id": "e3", "start_ms": 12000, "end_ms": 14000, "filter": "Normal" }
            ]}
        });
        let fx = TimedEffect::from_edit_spec(&spec, 10.0, 20.0);
        assert_eq!(fx.len(), 2, "segmen lama tanpa filter & Normal diabaikan");
        assert_eq!(fx[0].preset, "Vibrant");
        assert!((fx[0].start_s - 1.0).abs() < 1e-9 && (fx[0].end_s - 3.0).abs() < 1e-9);
        assert!((fx[1].start_s - 0.0).abs() < 1e-9, "dipotong ke awal klip");

        let p = plan(vec![beat(0, 3000)]);
        let g = build_motion_graph(&GraphParams {
            angles: &[],
            media: &[],
            plan: &p,
            effects: &fx,
            timeline_sfx: &[],
            fill: BaseFill::Crop,
            scene: None,
            face: None,
            src_size: Some((1920, 1080)),
            target_w: 1080,
            target_h: 1920,
            duration_s: 20.0,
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
        assert!(g.filter_complex.contains("eq=saturation=1.300:contrast=1.040:enable='between(t\\,1.000\\,3.000)'"));
        assert!(g.filter_complex.contains("hue=s=0.200:enable='between(t\\,0.000\\,0.500)'"));
    }

    #[test]
    fn timeline_media_parse_and_overlay_before_ass() {
        let dir = Path::new("W:/media/clip");
        let spec = serde_json::json!({
            "timeline_segments": { "media": [
                { "id": "m1", "start_ms": 12000, "end_ms": 14000, "file": "otak.mp4", "kind": "video", "mode": "full", "look": "bw" },
                { "id": "slot", "start_ms": 15000, "end_ms": 17000, "file": "", "query": "brain" },
                { "id": "m2", "start_ms": 9000, "end_ms": 11000, "file": "stiker.png", "kind": "image", "mode": "sticker", "x": 0.7 },
                { "id": "bad", "start_ms": 16000, "end_ms": 18000, "file": "../x.png" },
                { "id": "m3", "start_ms": 18000, "end_ms": 20000, "file": "kartu.jpg", "mode": "card", "bg": "white" }
            ]}
        });
        let media = MediaOverlay::from_edit_spec(&spec, dir, 10.0, 20.0);
        assert_eq!(media.len(), 3, "slot kosong & path keluar folder diabaikan");
        assert_eq!(media[0].path, dir.join("otak.mp4"));
        assert_eq!((media[0].transition.as_str(), media[1].transition.as_str()), ("flash", "zoom"));
        assert!((media[1].start_s - 0.0).abs() < 1e-9 && (media[1].src_in_s - 1.0).abs() < 1e-9, "dipotong ke awal klip");

        let p = plan(vec![beat(0, 3000)]);
        let g = build_motion_graph(&GraphParams {
            angles: &[],
            media: &media,
            plan: &p,
            effects: &[],
            timeline_sfx: &[],
            fill: BaseFill::Crop,
            scene: None,
            face: None,
            src_size: Some((1920, 1080)),
            target_w: 1080,
            target_h: 1920,
            duration_s: 20.0,
            ass_suffix: ",ass='x.ass'",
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
        assert_eq!(g.media_inputs.len(), 3);
        assert_eq!(g.media_inputs[0].args[..2], ["-stream_loop".to_string(), "-1".to_string()]);
        assert_eq!(g.media_inputs[1].args[2..4], ["-loop".to_string(), "1".to_string()]);
        let fc = &g.filter_complex;
        assert!(fc.contains("[1:v]setpts=PTS-STARTPTS+2.0000/TB,fps=30,hue=s=0"));
        assert!(fc.contains("[vcam][mv0]overlay="), "{fc}");
        assert!(fc.contains("color=white@0.85"), "transisi flash");
        assert!(fc.contains("pad=1080:1920:(ow-iw)/2:'clip(1920*0.500-ih/2\\,0\\,oh-ih)':color=white"));
        assert!(fc.contains("ass='x.ass'") && fc.contains("[mv2o][vtxt]overlay="), "ASS tetap paling atas: {fc}");

        // Mode behind: drift + di bawah media depan; edit_has_behind_media mendeteksi file terisi.
        let behind_spec = serde_json::json!({
            "timeline_segments": { "media": [
                { "file": "chart.mp4", "kind": "video", "mode": "behind", "start_ms": 11000, "end_ms": 14000 },
                { "file": "stiker.png", "kind": "image", "mode": "sticker", "start_ms": 12000, "end_ms": 13000, "x": 0.8 }
            ]}
        });
        assert!(edit_has_behind_media(&behind_spec));
        assert_eq!(
            behind_media_span(&behind_spec, 10.0, 20.0),
            Some((1.0, 4.0)),
            "behind span relatif awal video render"
        );
        let behind = MediaOverlay::from_edit_spec(&behind_spec, dir, 10.0, 20.0);
        assert_eq!(behind[0].mode, "behind");
        assert!((behind[0].x - 0.5).abs() < 1e-9 && (behind[0].y - 0.32).abs() < 1e-9);
        assert!((behind[0].scale - 1.0).abs() < 1e-9);
        assert!((behind[0].scale_y.unwrap_or(0.0) - 0.65).abs() < 1e-9);
        let gb = build_motion_graph(&GraphParams {
            angles: &[],
            media: &behind,
            plan: &p,
            effects: &[],
            timeline_sfx: &[],
            fill: BaseFill::Crop,
            scene: None,
            face: None,
            src_size: Some((1920, 1080)),
            target_w: 1080,
            target_h: 1920,
            duration_s: 20.0,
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
        let fb = &gb.filter_complex;
        assert_eq!(behind[0].blend, "screen", "default blend Belakang = screen");
        assert!(fb.contains("sin((t-1.000)*0.85)"), "behind drift: {fb}");
        assert!(fb.contains("pow(clip(1-Y/H"), "behind bottom fade: {fb}");
        assert!(fb.contains("lutrgb=r='clip((val-56)"), "screen black point: {fb}");
        assert!(fb.contains("blend=all_mode=screen"), "screen blend asli: {fb}");
        assert!(fb.contains("[mv0o]"), "screen menghasilkan label keluaran: {fb}");
        assert!(fb.contains("fade=t=in"), "behind soft fade-in: {fb}");
        assert!(fb.contains("scale=1080:1248"), "behind full-width box: {fb}");
        assert!(gb.media_inputs[0].path.ends_with("chart.mp4"), "behind di-overlay lebih dulu");

        // Mode grid: clip asli + B-roll di-hstack/vstack.
        let grid_spec = serde_json::json!({
            "timeline_segments": { "media": [
                { "file": "broll.mp4", "kind": "video", "mode": "grid", "bg": "right", "scale": 0.5, "start_ms": 11000, "end_ms": 14000 }
            ]}
        });
        let grid = MediaOverlay::from_edit_spec(&grid_spec, dir, 10.0, 20.0);
        assert_eq!(grid.len(), 1);
        assert_eq!(grid[0].mode, "grid");
        assert_eq!(grid[0].bg, "right");
        assert!((grid[0].scale - 0.5).abs() < 1e-9);
        let gg = build_motion_graph(&GraphParams {
            angles: &[],
            media: &grid,
            plan: &p,
            effects: &[],
            timeline_sfx: &[],
            fill: BaseFill::Crop,
            scene: None,
            face: None,
            src_size: Some((1920, 1080)),
            target_w: 1080,
            target_h: 1920,
            duration_s: 20.0,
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
        let fg = &gg.filter_complex;
        assert!(fg.contains("hstack=inputs=2"), "grid kanan-kiri: {fg}");
        assert!(fg.contains("split[mv0bk][mv0bs]"), "grid ambil clip asli: {fg}");
        assert!(fg.contains("[mv0bk][mv0]overlay=x=0:y=0"), "grid menutupi frame: {fg}");

        let mut luma = behind.clone();
        luma[0].blend = "luma".into();
        let gl = build_motion_graph(&GraphParams {
            angles: &[],
            media: &luma,
            plan: &p,
            effects: &[],
            timeline_sfx: &[],
            fill: BaseFill::Crop,
            scene: None,
            face: None,
            src_size: Some((1920, 1080)),
            target_w: 1080,
            target_h: 1920,
            duration_s: 20.0,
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
        let gc = build_motion_graph(&GraphParams {
            angles: &[],
            media: &behind,
            plan: &p,
            effects: &[],
            timeline_sfx: &[],
            fill: BaseFill::Crop,
            scene: None,
            face: None,
            src_size: Some((1920, 1080)),
            target_w: 1080,
            target_h: 1920,
            duration_s: 20.0,
            ass_suffix: ",ass='x.ass'",
            glass_ass_suffix: "",
            time_offset_s: 0.0,
            split: &[],
            base_out: true,
            clean_out: true,
            split_face_frac: None,
            split_horizontal: false,
            split_face_first: true,
        face_bias_x: 0.5,
        face_bias_schedule: &[],
        });
        let fc = &gc.filter_complex;
        assert!(gc.has_clean);
        assert!(fc.contains("split=2[vclpre][vbsrc]"), "latar Live dari cabang bersih: {fc}");
        assert!(fc.contains("[vclpre]null[vclean]"), "{fc}");
        assert!(fc.contains("split=2[vmain][vcl]"), "clean split sebelum media: {fc}");
        assert!(fc.contains("[vcl][cv1]overlay="), "stiker ikut di clean plate: {fc}");
        assert!(!fc.contains("[vcl][mv0"), "aset behind tidak masuk clean plate: {fc}");
        assert!(!gb.has_clean, "tanpa clean_out tidak ada [vclean]");

        let fl = &gl.filter_complex;
        assert!(fl.contains("(ld(0)-56)/"), "luma cutoff: {fl}");
        assert!(fl.contains("eq=contrast=1.85"), "luma crush kertas abu: {fl}");
        assert!(!fl.contains("all_mode=screen"), "luma tanpa screen blend: {fl}");

        let mut backdrop = behind.clone();
        backdrop[0].blend = "backdrop".into();
        let gd = build_motion_graph(&GraphParams {
            angles: &[],
            media: &backdrop,
            plan: &p,
            effects: &[],
            timeline_sfx: &[],
            fill: BaseFill::Crop,
            scene: None,
            face: None,
            src_size: Some((1920, 1080)),
            target_w: 1080,
            target_h: 1920,
            duration_s: 20.0,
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
        let fd = &gd.filter_complex;
        assert!(fd.contains("gblur=sigma=1.60"), "latar blur DOF: {fd}");
        assert!(fd.contains("255*0.920*ld(0)"), "opacity default 0.92: {fd}");
        assert!(fd.contains("-56)/90"), "latar key luma lembut dari ambang: {fd}");
        assert!(fd.contains("r='r(X\\,Y)'"), "latar pertahankan warna asli: {fd}");
        assert!(!fd.contains("all_mode=screen"), "latar tanpa screen: {fd}");

        let spans = merge_spans(vec![(18.0, 22.0), (1.0, 2.5), (22.3, 23.0)], 0.5);
        assert_eq!(spans, vec![(1.0, 2.5), (18.0, 23.0)], "rentang jauh tidak digabung");

        // Preview sebagian: media di luar jendela tidak dimuat, posisi video sumber ikut bergeser
        let g = build_motion_graph(&GraphParams {
            angles: &[],
            media: &media,
            plan: &p,
            effects: &[],
            timeline_sfx: &[],
            fill: BaseFill::Crop,
            scene: None,
            face: None,
            src_size: Some((1920, 1080)),
            target_w: 1080,
            target_h: 1920,
            duration_s: 2.0,
            ass_suffix: "",
            glass_ass_suffix: "",
            time_offset_s: 3.0,
            split: &[],
            base_out: false,
            clean_out: false,
            split_face_frac: None,
            split_horizontal: false,
            split_face_first: true,
        face_bias_x: 0.5,
        face_bias_schedule: &[],
        });
        assert_eq!(g.media_inputs.len(), 1);
        assert_eq!(g.media_inputs[0].args[3], "1.000");
    }

    #[test]
    fn base_output_skips_ass() {
        let p = plan(vec![beat(0, 3000)]);
        let g = build_motion_graph(&GraphParams {
            angles: &[],
            media: &[],
            plan: &p,
            effects: &[],
            timeline_sfx: &[],
            fill: BaseFill::Crop,
            scene: None,
            face: None,
            src_size: Some((1920, 1080)),
            target_w: 1080,
            target_h: 1920,
            duration_s: 3.0,
            ass_suffix: ",ass='x.ass'",
            glass_ass_suffix: "",
            time_offset_s: 0.0,
            split: &[],
            base_out: true,
            clean_out: false,
            split_face_frac: None,
            split_horizontal: false,
            split_face_first: true,
        face_bias_x: 0.5,
        face_bias_schedule: &[],
        });
        let fc = &g.filter_complex;
        assert!(fc.contains("split=2[vpre][vbsrc]"), "{fc}");
        assert!(fc.contains("ass='x.ass'") && fc.contains("[vpre][vtxt]overlay="), "{fc}");
        let base = fc.split(';').find(|c| c.ends_with("[vbase]")).expect("rantai vbase");
        assert!(!base.contains("ass="), "{base}");
        assert!(base.contains("scale=540:960"), "{base}");
    }

    #[test]
    fn right_shadow_fade_encodes_time_ramp_in_geq() {
        let spec = serde_json::json!({
            "clip_style": { "grade": { "right_shadow": 1.0, "right_shadow_fade_ms": 800 } }
        });
        let fx = TimedEffect::from_style_grade(&spec, 12.0);
        let e = fx.iter().find(|e| e.preset.starts_with("right_shadow")).expect("right_shadow");
        assert_eq!(e.preset, "right_shadow_fade_800");
        let chain = e.filter_chain();
        assert!(chain.contains("min(1\\,T/0.800)"), "{chain}");
        assert!(chain.contains("pow(clip((X/W-0.68)/0.32"), "{chain}");
        assert!(
            chain.contains("max(0\\,1-"),
            "luma multiplier harus di-clamp agar tidak invert: {chain}"
        );
    }

    #[test]
    fn orange_glitch_hit_style_emits_flash_then_glitch() {
        let spec = serde_json::json!({
            "clip_style": { "effects": { "hit_style": "orange_glitch" } },
            "hit_moments": [
                { "start_ms": 6600, "end_ms": 6870, "word": "awal" },
                { "start_ms": 9330, "end_ms": 9430, "word": "clip" }
            ]
        });
        let fx = TimedEffect::from_style_grade(&spec, 44.0);
        let orange: Vec<_> = fx.iter().filter(|e| e.preset == "hit_flash_orange").collect();
        let glitch: Vec<_> = fx.iter().filter(|e| e.preset == "hit_glitch").collect();
        assert!(orange.len() >= 3, "flash oranye multi-fase: {orange:?}");
        assert!((orange[0].start_s - 6.6).abs() < 0.05);
        assert!(
            orange.last().unwrap().end_s - orange[0].start_s <= 0.28,
            "total flash ≤270ms"
        );
        assert_eq!(glitch.len(), 1, "{glitch:?}");
        assert!((glitch[0].start_s - 9.33).abs() < 0.05);
        assert!(glitch[0].end_s - glitch[0].start_s <= 0.12);
        let chain = orange[0].filter_chain();
        assert!(chain.contains("colorbalance="), "{chain}");
    }

    #[test]
    fn right_shadow_band_confines_to_letterbox_y() {
        let banded = TimedEffect {
            preset: right_shadow_band_preset("right_shadow_fade_800", 656, 1264),
            intensity: 1.0,
            start_s: 0.0,
            end_s: 10.0,
        };
        assert_eq!(banded.preset, "right_shadow_band_656_1264_fade_800");
        let chain = banded.filter_chain();
        assert!(chain.contains("between(Y\\,656\\,1264)"), "{chain}");
        assert!(chain.contains("min(1\\,T/0.800)"), "{chain}");
        let band = letterbox_content_y_band(BaseFill::BlurFill, 1080, 1920).expect("band");
        assert!(band.0 > 400 && band.1 < 1600 && band.1 > band.0 + 400, "{band:?}");
    }

    #[test]
    fn text_side_shadow_band_confines_to_letterbox_y() {
        let (top, bot) = letterbox_content_y_band(BaseFill::BlurFill, 1080, 1920).expect("band");
        let preset = text_side_shadow_band_preset("text_side_shadow_left", top, bot);
        assert_eq!(preset, format!("text_side_shadow_left_band_{top}_{bot}"));
        let fx = TimedEffect {
            preset,
            intensity: 0.58,
            start_s: 1.0,
            end_s: 4.0,
        };
        let chain = fx.filter_chain();
        assert!(
            chain.contains(&format!("between(Y\\,{top}\\,{bot})")),
            "shadow hanya setinggi video aktif: {chain}"
        );
        // Crop / full-frame: tanpa band Y.
        let full = TimedEffect {
            preset: "text_side_shadow_right".into(),
            intensity: 0.5,
            start_s: 0.0,
            end_s: 2.0,
        };
        assert!(!full.filter_chain().contains("between(Y\\,"));
    }

    #[test]
    fn top_shadow_fade_encodes_vertical_ramp() {
        let spec = serde_json::json!({
            "clip_style": { "grade": { "top_shadow": 0.55, "top_shadow_fade_ms": 900 } }
        });
        let fx = TimedEffect::from_style_grade(&spec, 12.0);
        let e = fx.iter().find(|e| e.preset.starts_with("top_shadow")).expect("top_shadow");
        assert_eq!(e.preset, "top_shadow_fade_900");
        assert!((e.intensity - 0.55).abs() < 1e-6);
        let chain = e.filter_chain();
        assert!(chain.contains("min(1\\,T/0.900)"), "{chain}");
        assert!(chain.contains("pow(clip((0.22-Y/H)/0.22"), "{chain}");
    }

    #[test]
    fn text_side_shadow_follows_typography_align() {
        let left = serde_json::json!({
            "clip_style": {
                "typography": { "align": "left" },
                "grade": { "text_side_shadow": 0.62 }
            }
        });
        let fx = TimedEffect::from_style_grade(&left, 10.0);
        let e = fx.iter().find(|e| e.preset.starts_with("text_side_shadow")).expect("shadow");
        assert_eq!(e.preset, "text_side_shadow_left");
        let chain = e.filter_chain();
        // Wipe kiri + smoothstep + panel ~0.48.
        let wipe_s = format!("/{:.3}", crate::caption_build::SHADOW_LEFT_WIPE_S);
        let fade_s = format!("/{:.3}", crate::caption_build::SHADOW_FADE_OUT_S);
        assert!(
            chain.contains("0.48*") && chain.contains("T-0.000") && chain.contains(&wipe_s),
            "{chain}"
        );
        assert!(chain.contains(&fade_s), "fade-out: {chain}");
        assert!(chain.contains("*(3-2*("), "smoothstep: {chain}");

        let right = serde_json::json!({
            "clip_style": {
                "typography": { "align": "right" },
                "grade": { "text_side_shadow": 0.5 }
            }
        });
        let fx_r = TimedEffect::from_style_grade(&right, 10.0);
        let er = fx_r.iter().find(|e| e.preset.starts_with("text_side_shadow")).expect("shadow");
        assert_eq!(er.preset, "text_side_shadow_right");

        let pulsed = TimedEffect::with_text_side_shadow_pulses(
            fx_r,
            &[(1.0, 3.5, false), (4.0, 7.0, true)],
            0.62,
        );
        assert!(pulsed.iter().all(|e| !e.preset.starts_with("text_side_shadow") || e.end_s < 10.0));
        assert_eq!(
            pulsed
                .iter()
                .filter(|e| e.preset.starts_with("text_side_shadow"))
                .count(),
            2
        );
        let p0 = pulsed.iter().find(|e| e.preset == "text_side_shadow_left").unwrap();
        assert!((p0.start_s - 1.0).abs() < 1e-6 && (p0.end_s - 3.5).abs() < 1e-6);
        let wipe = p0.filter_chain();
        assert!(wipe.contains("T-1.000") && wipe.contains("3.500-T"), "{wipe}");
    }

    #[test]
    fn face_bias_left_align_shifts_base_toward_right() {
        assert!((face_bias_x_from_align(Some("left")) - 0.68).abs() < 1e-6);
        assert!((face_bias_x_from_align(Some("right")) - 0.32).abs() < 1e-6);
        assert!((face_bias_x_from_align(Some("center")) - 0.5).abs() < 1e-6);
        assert!((face_bias_x_from_align(Some("auto")) - 0.5).abs() < 1e-6);
        assert!((face_bias_x_for_text_side("left") - 0.68).abs() < 1e-6);
    }

    #[test]
    fn camera_cut_times_filters_single_frame_glitch_and_catches_gap_switch() {
        let face = FaceTrack {
            samples: vec![
                // Pembicara A (kiri)
                FaceSample { t: 1.0, cx: 0.30, cy: 0.4, w: 0.10 },
                FaceSample { t: 2.0, cx: 0.31, cy: 0.4, w: 0.10 },
                // Pindah ke pembicara B (kanan) setelah jeda deteksi 2.5s
                FaceSample { t: 4.5, cx: 0.72, cy: 0.4, w: 0.12 },
                FaceSample { t: 5.0, cx: 0.70, cy: 0.4, w: 0.12 },
                // Glitch 1 frame ke kiri lalu balik lagi ke kanan — bukan ganti pembicara
                FaceSample { t: 10.0, cx: 0.68, cy: 0.4, w: 0.12 },
                FaceSample { t: 10.3, cx: 0.25, cy: 0.4, w: 0.11 },
                FaceSample { t: 10.6, cx: 0.69, cy: 0.4, w: 0.12 },
                // Ganti pembicara nyata kembali ke kiri
                FaceSample { t: 15.0, cx: 0.68, cy: 0.4, w: 0.12 },
                FaceSample { t: 15.4, cx: 0.28, cy: 0.4, w: 0.11 },
                FaceSample { t: 15.8, cx: 0.29, cy: 0.4, w: 0.11 },
            ],
            second: Vec::new(),
            shot_cuts: Vec::new(),
        };
        let cuts = face.camera_cut_times();
        assert_eq!(cuts.len(), 2, "harus tepat 2 pergantian pembicara: {cuts:?}");
        assert!((cuts[0] - 4.35).abs() < 0.2, "cut pertama dekat 4.35s: {cuts:?}");
        assert!((cuts[1] - 15.2).abs() < 0.2, "cut kedua dekat 15.2s: {cuts:?}");
    }

    #[test]
    fn face_cx_median_ignores_outliers_and_needs_samples() {
        let face = FaceTrack {
            samples: (0..8)
                .map(|i| FaceSample {
                    t: i as f64,
                    cx: if i < 4 { 0.62 } else { 0.64 },
                    cy: 0.4,
                    w: 0.12,
                })
                .collect(),
            second: Vec::new(),
            shot_cuts: Vec::new(),
        };
        let cx = face_cx_median(&face).unwrap();
        assert!((cx - 0.63).abs() < 0.02 || (cx - 0.62).abs() < 0.02);
        assert!(face_cx_median(&FaceTrack::default()).is_none());

        let face = FaceTrack {
            samples: (0..20)
                .map(|i| FaceSample {
                    t: i as f64 * 0.5,
                    cx: 0.5,
                    cy: 0.45,
                    w: 0.12,
                })
                .collect(),
            ..Default::default()
        };
        let cam_c = build_camera_path(
            &plan(vec![beat(0, 10000)]),
            Some(&face),
            Some(16.0 / 9.0),
            1080,
            1920,
            0.5,
            &[],
        );
        let cam_l = build_camera_path(
            &plan(vec![beat(0, 10000)]),
            Some(&face),
            Some(16.0 / 9.0),
            1080,
            1920,
            0.68,
            &[],
        );
        // Bias kanan → base_x lebih kecil (jendela crop geser kiri → wajah di kanan frame).
        assert!(
            cam_l.base_x.value_at(2.0) < cam_c.base_x.value_at(2.0) - 0.02,
            "left-align bias should pull base_x lower: {} vs {}",
            cam_l.base_x.value_at(2.0),
            cam_c.base_x.value_at(2.0)
        );
    }

    #[test]
    fn legacy_filter_helpers_still_work() {
        let p = plan(vec![beat(0, 3000)]);
        let vf = build_ffmpeg_motion_filter(&p, 1080, 1920, 3.0, "");
        assert!(vf.contains("crop="));
        assert!(vf.contains("[vout]"));
        let sfx = build_ffmpeg_sfx_filter(&p).unwrap();
        assert!(sfx.contains("adelay=100|100"));
        assert!(sfx.contains("amix=inputs=2"));
    }

    #[test]
    fn text_bias_schedule_pans_without_face_track() {
        // Blur BG tidak fetch face — pan harus tetap hidup dari jadwal teks.
        let sched = [(0.0, 0.5), (1.0, 0.5), (2.3, 0.546), (5.0, 0.546), (6.3, 0.454)];
        let cam = build_camera_path(
            &plan(vec![beat(0, 12000)]),
            None,
            Some(16.0 / 9.0),
            1080,
            1920,
            0.5,
            &sched,
        );
        let mid = cam.base_x.value_at(3.0);
        let late = cam.base_x.value_at(8.0);
        assert!(mid > 0.52, "teks kiri → pan kanan: {mid}");
        assert!(late < 0.48, "teks kanan → pan kiri: {late}");
    }

    #[test]
    fn blur_fill_graph_includes_overscan_pan() {
        let sched = [(0.0, 0.5), (1.0, 0.546)];
        let p = plan(vec![beat(0, 5000)]);
        let g = build_motion_graph(&GraphParams {
            angles: &[],
            media: &[],
            plan: &p,
            effects: &[],
            timeline_sfx: &[],
            fill: BaseFill::BlurFill,
            scene: None,
            face: None,
            src_size: Some((1920, 1080)),
            target_w: 1080,
            target_h: 1920,
            duration_s: 5.0,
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
            face_bias_schedule: &sched,
        });
        let f = &g.filter_complex;
        assert!(f.contains("boxblur"), "blur bg: {f}");
        assert!(
            f.contains("force_original_aspect_ratio=decrease"),
            "letterbox fit: {f}"
        );
        // Overscan scale + map bias→crop agar pan visual ±4.6%.
        assert!(f.contains("trunc(iw*"), "overscan scale: {f}");
        assert!(f.contains("x='(iw-ow)*"), "pan crop: {f}");
        assert!(
            f.contains("0.5+(") && f.contains(")/(1.1-1)"),
            "bias→overscan map: {f}"
        );
    }

    #[test]
    fn blur_fill_applies_cover_shadow_on_fit_layer_only() {
        let p = plan(vec![beat(0, 5000)]);
        let effects = vec![
            TimedEffect {
                preset: "text_side_shadow_left".into(),
                intensity: 0.58,
                start_s: 0.0,
                end_s: 5.0,
            },
            TimedEffect {
                preset: "side_vignette".into(),
                intensity: 0.4,
                start_s: 0.0,
                end_s: 5.0,
            },
        ];
        let g = build_motion_graph(&GraphParams {
            angles: &[],
            media: &[],
            plan: &p,
            effects: &effects,
            timeline_sfx: &[],
            fill: BaseFill::BlurFill,
            scene: None,
            face: None,
            src_size: Some((1920, 1080)),
            target_w: 1080,
            target_h: 1920,
            duration_s: 5.0,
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
        let f = &g.filter_complex;
        // Shadow di strip fit → label bfitc, lalu overlay ke blur.
        assert!(f.contains("[bfitc]"), "cover on fit: {f}");
        assert!(
            f.contains("[bblur][bfitc]overlay"),
            "overlay after shaded fit: {f}"
        );
        // Tidak ada text_side_shadow banding di kanvas full setelah overlay.
        assert!(
            !f.contains("text_side_shadow_left_band_"),
            "jangan banding di full canvas: {f}"
        );
    }

    #[test]
    fn cut_flash_thinned_keeps_every_nth_softer() {
        let cuts = [1.0, 3.0, 5.0, 7.0, 9.0, 11.0];
        let full = TimedEffect::with_cut_flashes(Vec::new(), &cuts, 20.0);
        let thin = TimedEffect::with_cut_flashes_thinned(Vec::new(), &cuts, 20.0, 3, 0.55);
        let n_full = full.iter().filter(|e| e.preset == "cut_flash").count();
        let n_thin = thin.iter().filter(|e| e.preset == "cut_flash").count();
        assert_eq!(n_full, 6 * 5);
        assert_eq!(n_thin, 2 * 5, "every 3rd of 6 → 2 flashes × 5 frames");
        let peak = thin
            .iter()
            .filter(|e| e.preset == "cut_flash")
            .map(|e| e.intensity)
            .fold(0.0_f64, f64::max);
        assert!((peak - 0.24 * 0.55).abs() < 1e-9, "gain 0.55: {peak}");
    }

    #[test]
    fn cut_flash_uses_curved_envelope_not_flat_box() {
        let fx = TimedEffect::with_cut_flashes(Vec::new(), &[5.0], 20.0);
        let flashes: Vec<_> = fx.iter().filter(|e| e.preset == "cut_flash").collect();
        assert_eq!(flashes.len(), 5, "5 frame envelope");
        let mixes: Vec<f64> = flashes.iter().map(|e| e.intensity).collect();
        assert!(
            (mixes[0] - 0.06).abs() < 1e-9
                && (mixes[2] - 0.24).abs() < 1e-9
                && (mixes[4] - 0.06).abs() < 1e-9,
            "envelope {mixes:?}"
        );
        // Puncak di frame cut (index 2), bukan plateau konstan.
        assert!(mixes[2] > mixes[1] && mixes[2] > mixes[3]);
        let mid = flashes[2];
        assert!((mid.start_s - 5.0).abs() < 1e-6);
    }

    #[test]
    fn merges_multiple_geq_luminance_effects_into_single_pass() {
        let mut out = String::new();
        let fx = vec![
            TimedEffect {
                preset: "side_vignette".into(),
                intensity: 0.10,
                start_s: 0.0,
                end_s: 10.0,
            },
            TimedEffect {
                preset: "top_shadow_fade_900".into(),
                intensity: 0.35,
                start_s: 0.0,
                end_s: 10.0,
            },
            TimedEffect {
                preset: "text_side_shadow_right".into(),
                intensity: 0.36,
                start_s: 1.0,
                end_s: 5.0,
            },
        ];
        append_effects_merged(&mut out, &fx);
        assert_eq!(out.matches("geq=").count(), 1, "expected single geq pass: {out}");
        assert!(out.contains("16+(lum(X\\,Y)-16)*("), "{out}");
    }
}
