use std::collections::HashSet;

use clipforge_core::CoreError;
use serde_json::Value;

use crate::spec::SemanticMotionPlan;
use crate::validator::MotionValidator;

pub struct RepairManager;

impl RepairManager {
    /// Membersihkan blok pembungkus markdown seperti ```json ... ``` bila model mengeluarkannya
    pub fn clean_markdown_json(raw: &str) -> String {
        let trimmed = raw.trim();
        let stripped = if let Some(s) = trimmed.strip_prefix("```json") {
            s
        } else if let Some(s) = trimmed.strip_prefix("```") {
            s
        } else {
            return trimmed.to_string();
        };

        if let Some(end) = stripped.rfind("```") {
            stripped[..end].trim().to_string()
        } else {
            trimmed.to_string()
        }
    }

    /// Melakukan parsing, migrasi skema, dan repair sanitasi validator (§8.3)
    pub fn parse_and_repair(
        raw_text: &str,
        manifest_assets: Option<&HashSet<String>>,
    ) -> Result<SemanticMotionPlan, CoreError> {
        let clean = Self::clean_markdown_json(raw_text);

        let parsed_value: Value = serde_json::from_str(&clean).map_err(|e| {
            CoreError::Validation(format!(
                "JSON tidak valid pada keluaran AI: {}. Perbaiki sintaks JSON.",
                e
            ))
        })?;

        // 1. Migrasi dari skema v1 jika perlu
        let mut plan = SemanticMotionPlan::migrate_from_json(&parsed_value)?;

        // 2. Jalankan validator sanitasi (safe-zone clamping, batas primitif, cooldown)
        let val_res = MotionValidator::sanitize_and_validate(&mut plan, manifest_assets);

        // 3. Catat seluruh perbaikan yang diterapkan ke rencana
        if let Some(first_beat) = plan.beats.first_mut() {
            first_beat.repairs_applied.extend(val_res.repairs_applied);
        }

        Ok(plan)
    }

    /// Menghasilkan pesan instruksi perbaikan untuk repair-loop 1x jika AI menghasilkan JSON cacat
    pub fn build_repair_instruction(error_msg: &str) -> String {
        format!(
            "Keluaran sebelumnya gagal diparse dengan galat: {}.\nPerbaiki struktur dan balas HANYA dengan objek JSON murni yang sesuai skema, tanpa markdown.",
            error_msg
        )
    }
}
