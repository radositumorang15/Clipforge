//! Camera director: satu jadwal gerakan dari stanza teks (pan + flash + level zoom).
//!
//! Single-cam = multicam virtual (wide / mid / close) dari crop + face track.
//! Multi-cam (dua wajah terdeteksi) = pan yang sama; framing mengikuti wajah aktif.

use crate::caption_build::Stanza;
use crate::transform::FaceTrack;

/// Pan halus menjauhi teks (ukur ssstik): ±4.6% lebar, delay 300ms, durasi 1.3s.
pub const PAN_AMP: f64 = 0.046;
pub const PAN_DELAY_S: f64 = 0.30;
pub const PAN_DUR_S: f64 = 1.30;
/// Tahan di puncak pan sebelum gerak berikutnya (ssstik ≈ 1–2 s).
pub const PAN_HOLD_S: f64 = 1.20;
/// Stanza lebih pendek dari ini: kamera diam (hanya teks + shadow).
pub const PAN_MIN_STANZA_S: f64 = 1.20;

/// Overscan dasar agar pan tidak memperlihatkan tepi (single-cam).
pub const OVERSCAN_Z: f64 = 1.10;
/// Level virtual single-cam (jangan lompat dua tingkat).
pub const LEVEL_WIDE: f64 = 1.00;
pub const LEVEL_MID: f64 = 1.12;
pub const LEVEL_CLOSE: f64 = 1.22;

/// Flash cut: white-mix per frame −2..+2 @30fps (bukan kotak konstan).
pub const FLASH_ENVELOPE: [f64; 5] = [0.06, 0.12, 0.24, 0.15, 0.06];
pub const FLASH_FRAME_S: f64 = 1.0 / 30.0;
/// Lead/tail untuk rentang total envelope (2 frame sebelum + 3 setelah cut).
pub const FLASH_LEAD_S: f64 = 2.0 * FLASH_FRAME_S;
pub const FLASH_TAIL_S: f64 = 3.0 * FLASH_FRAME_S;

#[derive(Debug, Clone, Default)]
pub struct CameraPlan {
    /// Keyframe face-bias (t_s, bias). Pan eased di renderer.
    pub pan: Vec<(f64, f64)>,
    /// Waktu hard cut (detik relatif klip) untuk flash.
    pub flashes: Vec<f64>,
    /// Mode: single (virtual levels) atau multi (dua wajah).
    pub multi: bool,
}

/// Deteksi multi bila track wajah kedua cukup sampel.
pub fn is_multicam(face: Option<&FaceTrack>) -> bool {
    face.map(|f| f.second.len() >= 8).unwrap_or(false)
}

/// Target bias: teks kiri → wajah sedikit kanan (menjauhi teks), dan sebaliknya.
pub fn bias_away_from_text(side: &str) -> f64 {
    match side {
        "left" => 0.5 + PAN_AMP,
        "right" => 0.5 - PAN_AMP,
        _ => 0.5,
    }
}

/// Jadwal pan ease-in-out dari stanza + sisi (selang-seling).
/// Satu pan tiap ganti sisi; tahan `PAN_HOLD_S` di puncak sebelum pan berikutnya.
pub fn camera_pan_keyframes(stanzas: &[Stanza], sides: &[&str]) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = vec![(0.0, 0.5)];
    let mut cur = 0.5;
    let mut earliest_next = 0.0_f64;
    for (s, side) in stanzas.iter().zip(sides.iter()) {
        if *side != "left" && *side != "right" {
            continue;
        }
        if (s.end_s - s.start_s) < PAN_MIN_STANZA_S {
            continue;
        }
        let target = bias_away_from_text(side);
        if (target - cur).abs() < 0.005 {
            continue;
        }
        let t0 = (s.start_s + PAN_DELAY_S).max(earliest_next);
        let t1 = (t0 + PAN_DUR_S).min(s.end_s - 0.05);
        if t1 <= t0 + 0.25 {
            continue;
        }
        // Keyframe hold di nilai lama → ease ke target; track menahan sampai keyframe berikutnya.
        out.push((t0, cur));
        out.push((t1, target));
        cur = target;
        earliest_next = t1 + PAN_HOLD_S;
    }
    out
}

/// Alias kompatibel: jadwal bias untuk GraphParams (pan eased, bukan hard jump).
pub fn face_bias_schedule(stanzas: &[Stanza], sides: &[&str]) -> Vec<(f64, f64)> {
    camera_pan_keyframes(stanzas, sides)
}

/// Rencana kamera lengkap: pan + flash di tiap cut.
pub fn plan_camera(
    stanzas: &[Stanza],
    sides: &[&str],
    cut_times_s: &[f64],
    face: Option<&FaceTrack>,
) -> CameraPlan {
    let multi = is_multicam(face);
    let pan = camera_pan_keyframes(stanzas, sides);
    let mut flashes: Vec<f64> = cut_times_s
        .iter()
        .copied()
        .filter(|&t| t > 0.25)
        .collect();
    flashes.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    flashes.dedup_by(|a, b| (*a - *b).abs() < 0.15);
    CameraPlan {
        pan,
        flashes,
        multi,
    }
}

/// Waktu cut dari beat kamera (`style_camera_cut`).
pub fn cut_times_from_repairs(beats: &[(f64, bool)]) -> Vec<f64> {
    beats
        .iter()
        .filter(|(_, is_cut)| *is_cut)
        .map(|(t, _)| *t)
        .filter(|&t| t > 0.25)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::caption_build::Stanza;

    fn stanza(start: f64, end: f64) -> Stanza<'static> {
        Stanza {
            start_s: start,
            end_s: end,
            words: vec![],
            card: false,
            broll: false,
        }
    }

    #[test]
    fn pan_keyframes_ease_away_from_text_and_skip_short() {
        let st = [
            stanza(5.0, 8.0),
            stanza(8.0, 9.0), // pendek → skip
            stanza(9.0, 12.5),
        ];
        let sides = ["left", "right", "right"];
        let k = camera_pan_keyframes(&st, &sides);
        assert!(k.len() >= 3);
        assert!((k[0].1 - 0.5).abs() < 1e-9);
        // left → bias > 0.5
        let peak = k.iter().map(|(_, b)| *b).fold(0.5_f64, f64::max);
        assert!((peak - (0.5 + PAN_AMP)).abs() < 1e-9);
        // delay 0.3 setelah start
        assert!((k[1].0 - (5.0 + PAN_DELAY_S)).abs() < 1e-9);
    }

    #[test]
    fn pan_hold_delays_next_move() {
        // Dua stanza panjang berganti sisi: pan kedua menunggu hold setelah puncak pertama.
        let st = [stanza(0.0, 4.0), stanza(4.0, 8.0)];
        let sides = ["left", "right"];
        let k = camera_pan_keyframes(&st, &sides);
        assert!(k.len() >= 5, "hold + dua pan: {k:?}");
        let first_arrive = k[2].0;
        let second_start = k[3].0;
        assert!(
            second_start + 1e-6 >= first_arrive + PAN_HOLD_S,
            "hold {PAN_HOLD_S}s sebelum pan balik: arrive={first_arrive} next={second_start}"
        );
    }

    #[test]
    fn plan_camera_dedupes_flashes() {
        let st = [stanza(5.0, 8.0)];
        let p = plan_camera(&st, &["left"], &[5.0, 5.05, 10.0], None);
        assert!(!p.multi);
        assert_eq!(p.flashes.len(), 2);
    }
}
