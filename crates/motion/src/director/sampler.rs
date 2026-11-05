use crate::spec::{CompositionFamily, ConstraintCard};
use std::collections::VecDeque;

/// Mesin Sampling Batasan S1 untuk menjamin keragaman dan mencegah kebosanan visual
#[derive(Debug, Clone)]
pub struct ConstraintSampler {
    history_window_size: usize,
    recent_tuples: VecDeque<String>,
    rng_state: u64,
}

impl Default for ConstraintSampler {
    fn default() -> Self {
        Self::new(5)
    }
}

impl ConstraintSampler {
    pub fn new(history_window_size: usize) -> Self {
        Self {
            history_window_size,
            recent_tuples: VecDeque::new(),
            rng_state: 123456789,
        }
    }

    /// Set seed awal untuk pengujian deterministik
    pub fn with_seed(mut self, seed: u64) -> Self {
        self.rng_state = seed.max(1);
        self
    }

    /// LCG pseudo-random generator sederhana
    fn next_u32(&mut self) -> u32 {
        self.rng_state = self.rng_state.wrapping_mul(6364136223846793005).wrapping_add(1);
        (self.rng_state >> 32) as u32
    }

    fn sample_slice<'a, T>(&mut self, slice: &'a [T]) -> &'a T {
        let idx = (self.next_u32() as usize) % slice.len();
        &slice[idx]
    }

    /// Daftar pilihan sumbu layout
    const LAYOUT_POOL: &'static [&'static str] = &[
        "center_hero",
        "split_left_pill_cascade",
        "split_right_asymmetric",
        "staircase_stagger",
        "floating_card_silver",
        "dark_bokeh_depth",
        "bento_3grid",
        "polaroid_tilt",
    ];

    /// Daftar pilihan sumbu reveal
    const REVEAL_POOL: &'static [&'static str] = &[
        "rise_fade",
        "kinetic_slam",
        "pop_spring",
        "mask_chin_line",
        "typewriter_tick",
        "staircase_diagonal",
        "slot_roll",
        "blur_to_sharp",
    ];

    /// Daftar pilihan sumbu emphasis
    const EMPHASIS_POOL: &'static [&'static str] = &[
        "marker_swipe",
        "circle_hand_drawn",
        "curved_arrow",
        "neon_pulse",
        "strikethrough_red",
        "badge_box",
        "staircase_contrast",
    ];

    /// Daftar pilihan sumbu camera
    const CAMERA_POOL: &'static [&'static str] = &[
        "punch_chin_1_25",
        "creeping_push_slow",
        "dutch_tilt_sarcasm",
        "earthquake_shake",
        "pendulum_float",
        "relief_pull_back",
        "double_punch",
        "ambient_breath",
    ];

    /// Daftar 8 famili komposisi
    const FAMILY_POOL: &'static [CompositionFamily] = &[
        CompositionFamily::PortraitBrollDuotone,
        CompositionFamily::QuoteSerifOverBlur,
        CompositionFamily::InterludeIconRow,
        CompositionFamily::IconHeroZoom,
        CompositionFamily::HandCircleEmphasis,
        CompositionFamily::BadgePills,
        CompositionFamily::DuotoneFlashHit,
        CompositionFamily::VignetteTitleCard,
    ];

    /// Mengambil satu kartu batasan dengan menghindari pengulangan tuple dalam riwayat
    pub fn sample_card(
        &mut self,
        avoid_family: Option<CompositionFamily>,
        energy: u8,
    ) -> ConstraintCard {
        for _ in 0..30 {
            // Pilih famili yang cocok dengan energi
            let family = match energy {
                8..=10 => {
                    let high_energy = [
                        CompositionFamily::PortraitBrollDuotone,
                        CompositionFamily::DuotoneFlashHit,
                        CompositionFamily::HandCircleEmphasis,
                    ];
                    *self.sample_slice(&high_energy)
                }
                5..=7 => {
                    let mid_energy = [
                        CompositionFamily::BadgePills,
                        CompositionFamily::QuoteSerifOverBlur,
                        CompositionFamily::IconHeroZoom,
                    ];
                    *self.sample_slice(&mid_energy)
                }
                _ => {
                    let calm_energy = [
                        CompositionFamily::InterludeIconRow,
                        CompositionFamily::VignetteTitleCard,
                        CompositionFamily::QuoteSerifOverBlur,
                    ];
                    *self.sample_slice(&calm_energy)
                }
            };

            if let Some(avoid) = avoid_family {
                if family == avoid {
                    continue;
                }
            }

            let layout = (*self.sample_slice(Self::LAYOUT_POOL)).to_string();
            let reveal = (*self.sample_slice(Self::REVEAL_POOL)).to_string();
            let emphasis = (*self.sample_slice(Self::EMPHASIS_POOL)).to_string();
            let camera = (*self.sample_slice(Self::CAMERA_POOL)).to_string();

            let tuple_sig = format!("{:?}:{}:{}:{}", family, layout, reveal, camera);
            if self.recent_tuples.contains(&tuple_sig) {
                continue;
            }

            // Catat ke riwayat
            if self.recent_tuples.len() >= self.history_window_size {
                self.recent_tuples.pop_front();
            }
            self.recent_tuples.push_back(tuple_sig);

            return ConstraintCard {
                family,
                layout,
                reveal,
                emphasis,
                camera,
            };
        }

        // Fallback jika semua kombinasi ditolak
        let family = *self.sample_slice(Self::FAMILY_POOL);
        ConstraintCard {
            family,
            layout: "center_hero".to_string(),
            reveal: "rise_fade".to_string(),
            emphasis: "circle_hand_drawn".to_string(),
            camera: "punch_chin_1_25".to_string(),
        }
    }

    /// Menghasilkan rantai kartu batasan untuk seluruh klip
    pub fn sample_clip_plan(&mut self, num_beats: usize) -> Vec<ConstraintCard> {
        let mut cards = Vec::new();
        let mut last_family = None;

        for i in 0..num_beats {
            // Pola energi dinamis: Hook (tinggi) -> Tensi (sedang) -> Poin (sedang) -> Interlude (rendah) -> Klimaks (tinggi) -> Outro (rendah)
            let energy = match i % 6 {
                0 => 9,
                1 => 7,
                2 => 6,
                3 => 4,
                4 => 10,
                _ => 3,
            };

            let card = self.sample_card(last_family, energy);
            last_family = Some(card.family);
            cards.push(card);
        }

        cards
    }
}

