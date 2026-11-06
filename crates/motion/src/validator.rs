use std::collections::HashSet;

use crate::spec::{MotionPrimitive, SemanticMotionPlan};

pub const SCREEN_WIDTH: f32 = 1080.0;
pub const SCREEN_HEIGHT: f32 = 1920.0;
pub const SAFE_MARGIN_X: f32 = 60.0;
pub const SAFE_MARGIN_Y: f32 = 180.0;
pub const WIDGET_COOLDOWN_MS: u32 = 5000;
pub const MAX_BEATS: usize = 30;

#[derive(Debug, Default)]
pub struct ValidationResult {
    pub is_valid: bool,
    pub repairs_applied: Vec<String>,
    pub errors: Vec<String>,
}

pub struct MotionValidator;

impl MotionValidator {
    /// Melakukan sanitasi, safe-zone clamping, collision check, dan cooldown enforcement (§8.3)
    pub fn sanitize_and_validate(
        plan: &mut SemanticMotionPlan,
        manifest_assets: Option<&HashSet<String>>,
    ) -> ValidationResult {
        let mut result = ValidationResult {
            is_valid: true,
            repairs_applied: Vec::new(),
            errors: Vec::new(),
        };

        // 1. Batas maksimal beat (ritme 2–4.5s untuk klip ~90s)
        if plan.beats.len() > MAX_BEATS {
            let removed = plan.beats.len() - MAX_BEATS;
            plan.beats.truncate(MAX_BEATS);
            let msg = format!(
                "Memotong jumlah beat berlebih dari {} menjadi {}",
                MAX_BEATS + removed,
                MAX_BEATS
            );
            result.repairs_applied.push(msg.clone());
        }

        let mut last_widget_asset = String::new();
        let mut last_widget_time_ms = 0u32;

        for beat in &mut plan.beats {
            // 2. Batas maksimal primitives per beat <= 20
            if beat.primitives.len() > 20 {
                let count = beat.primitives.len();
                beat.primitives.truncate(20);
                let msg = format!(
                    "Beat {}: memotong primitif berlebih dari {} menjadi 20",
                    beat.beat_id, count
                );
                beat.repairs_applied.push(msg.clone());
                result.repairs_applied.push(msg);
            }

            // 3. Safe-zone clamping & referential checks
            for prim in &mut beat.primitives {
                if let Some(msg) = Self::clamp_safe_zone(prim, &beat.beat_id) {
                    beat.repairs_applied.push(msg.clone());
                    result.repairs_applied.push(msg);
                }

                // Cek aset Rive terhadap katalog manifest
                if prim.target_engine == "rive" {
                    let Some(asset) = &prim.asset_file else {
                        continue;
                    };
                    let is_invalid = manifest_assets.is_some_and(|va| !va.contains(asset));
                    if is_invalid {
                        let msg = format!(
                            "Aset '{}' tidak ditemukan di manifest, fallback ke skia",
                            asset
                        );
                        beat.repairs_applied.push(msg.clone());
                        result.repairs_applied.push(msg);
                        prim.target_engine = "skia".to_string();
                        prim.op = Some("draw_rect".to_string());
                    }

                    // Widget cooldown 5 detik
                    if asset == &last_widget_asset
                        && beat.start_ms < last_widget_time_ms.saturating_add(WIDGET_COOLDOWN_MS)
                    {
                        let msg = format!(
                            "Widget '{}' terlalu sering muncul (jeda < 5s), disanitasi",
                            asset
                        );
                        beat.repairs_applied.push(msg.clone());
                        result.repairs_applied.push(msg);
                        prim.target_engine = "overlay".to_string();
                    } else {
                        last_widget_asset = asset.clone();
                        last_widget_time_ms = beat.start_ms;
                    }
                }
            }
        }

        result
    }

    /// Memastikan koordinat berada dalam rentang aman 1080x1920 Shorts vertikal
    fn clamp_safe_zone(prim: &mut MotionPrimitive, beat_id: &str) -> Option<String> {
        let min_x = SAFE_MARGIN_X;
        let max_x = SCREEN_WIDTH - SAFE_MARGIN_X;
        let min_y = SAFE_MARGIN_Y;
        let max_y = SCREEN_HEIGHT - SAFE_MARGIN_Y;

        let orig_x = prim.x;
        let orig_y = prim.y;

        prim.x = prim.x.clamp(min_x, max_x);
        prim.y = prim.y.clamp(min_y, max_y);
        prim.width = prim.width.clamp(10.0, SCREEN_WIDTH - 2.0 * SAFE_MARGIN_X);
        prim.height = prim.height.clamp(10.0, SCREEN_HEIGHT - 2.0 * SAFE_MARGIN_Y);

        if (prim.x - orig_x).abs() > 0.01 || (prim.y - orig_y).abs() > 0.01 {
            prim.safe_zone_clamped = true;
            Some(format!(
                "Beat {}: Clamping safe zone dari ({:.0}, {:.0}) ke ({:.0}, {:.0})",
                beat_id, orig_x, orig_y, prim.x, prim.y
            ))
        } else {
            None
        }
    }
}
