use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use super::registry::ModelDef;

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct CostBreakdown {
    pub prompt_tokens: u32,
    pub output_tokens: u32,
    pub effective_price_in_per_m: f64,
    pub effective_price_out_per_m: f64,
    pub is_promo_rate: bool,
    pub est_cost_usd: f64,
}

/// Menghitung estimasi biaya USD berdasarkan tanggal permintaan dan tarif di models.toml (PRD §5, §14 G9).
pub fn calculate_cost_usd(
    model_def: &ModelDef,
    prompt_tokens: u32,
    output_tokens: u32,
    request_date: NaiveDate,
    billing_tier: &str,
) -> CostBreakdown {
    // Paket gratis tidak dikenakan biaya moneter ($0.0)
    if billing_tier == "free" && !model_def.paid_only {
        return CostBreakdown {
            prompt_tokens,
            output_tokens,
            effective_price_in_per_m: 0.0,
            effective_price_out_per_m: 0.0,
            is_promo_rate: false,
            est_cost_usd: 0.0,
        };
    }

    let base_in = model_def.price_in_per_m.unwrap_or(0.0);
    let base_out = model_def.price_out_per_m.unwrap_or(0.0);

    let (effective_in, effective_out, is_promo) =
        if let Some(valid_until_str) = &model_def.price_valid_until {
            if let Ok(valid_until) = NaiveDate::parse_from_str(valid_until_str, "%Y-%m-%d") {
                if request_date <= valid_until {
                    (base_in, base_out, true)
                } else {
                    let next_in = model_def.price_next_in_per_m.unwrap_or(base_in);
                    let next_out = model_def.price_next_out_per_m.unwrap_or(base_out);
                    (next_in, next_out, false)
                }
            } else {
                (base_in, base_out, false)
            }
        } else {
            (base_in, base_out, false)
        };

    let cost_in = (prompt_tokens as f64 / 1_000_000.0) * effective_in;
    let cost_out = (output_tokens as f64 / 1_000_000.0) * effective_out;
    let total_cost = cost_in + cost_out;

    CostBreakdown {
        prompt_tokens,
        output_tokens,
        effective_price_in_per_m: effective_in,
        effective_price_out_per_m: effective_out,
        is_promo_rate: is_promo,
        est_cost_usd: total_cost,
    }
}

/// Memeriksa peringatan deprecation atau promo hampir berakhir untuk model (§12.1)
pub fn check_model_warnings(model_id: &str, model_def: &ModelDef, today: NaiveDate) -> Vec<String> {
    let mut warnings = Vec::new();

    if model_def.status == "deprecated" {
        warnings.push(format!(
            "Model {} telah ditandai deprecated oleh penyedia. Disarankan beralih ke model penerus.",
            model_id
        ));
    }

    let valid_until_opt = model_def
        .price_valid_until
        .as_deref()
        .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());

    if let Some(valid_until) = valid_until_opt {
        let valid_until_str = model_def.price_valid_until.as_deref().unwrap_or_default();
        let days_left = (valid_until - today).num_days();
        if (0..=30).contains(&days_left) {
            warnings.push(format!(
                "Tarif promo {} akan berakhir dalam {} hari ({}). Tarif berikutnya: ${:.2}/1M input, ${:.2}/1M output.",
                model_id,
                days_left,
                valid_until_str,
                model_def.price_next_in_per_m.unwrap_or(0.0),
                model_def.price_next_out_per_m.unwrap_or(0.0),
            ));
        } else if days_left < 0 {
            warnings.push(format!(
                "Tarif promo {} telah berakhir pada {}. Tarif standar berlaku.",
                model_id, valid_until_str
            ));
        }
    }

    warnings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_calculate_cost_before_and_after_promo_expiration() {
        let model = ModelDef {
            family: "gemini3".to_string(),
            paid_only: false,
            free_only: false,
            status: "active".to_string(),
            thinking_levels: vec![],
            supports_response_schema: true,
            sampling_params_allowed: false,
            resolve_by_prefix: None,
            context_tokens: None,
            max_output_tokens: None,
            price_in_per_m: Some(0.75),
            price_out_per_m: Some(3.75),
            price_valid_until: Some("2026-12-31".to_string()),
            price_next_in_per_m: Some(1.50),
            price_next_out_per_m: Some(7.50),
            rpm: 10,
            rpd: 250,
            endpoint: None,
            model: None,
        };

        let prompt_tokens = 5000;
        let output_tokens = 4000;

        // 1. Paket Gratis -> $0.0
        let free_cost = calculate_cost_usd(
            &model,
            prompt_tokens,
            output_tokens,
            NaiveDate::from_ymd_opt(2026, 11, 4).unwrap(),
            "free",
        );
        assert_eq!(free_cost.est_cost_usd, 0.0);

        // 2. Paket Berbayar SEBELUM 2026-12-31 (Tarif Promo)
        // 5000 * 0.75 / 1M = 0.00375
        // 4000 * 3.75 / 1M = 0.015
        // Total = 0.01875
        let promo_date = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        let promo_cost = calculate_cost_usd(
            &model,
            prompt_tokens,
            output_tokens,
            promo_date,
            "paid",
        );
        assert!(promo_cost.is_promo_rate);
        assert_eq!(promo_cost.effective_price_in_per_m, 0.75);
        assert!((promo_cost.est_cost_usd - 0.01875).abs() < 1e-6);

        // 3. Paket Berbayar SETELAH 2026-12-31 (Tarif Naik 2x Lipat)
        // 5000 * 1.50 / 1M = 0.0075
        // 4000 * 7.50 / 1M = 0.030
        // Total = 0.0375
        let post_promo_date = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        let post_cost = calculate_cost_usd(
            &model,
            prompt_tokens,
            output_tokens,
            post_promo_date,
            "paid",
        );
        assert!(!post_cost.is_promo_rate);
        assert_eq!(post_cost.effective_price_in_per_m, 1.50);
        assert!((post_cost.est_cost_usd - 0.0375).abs() < 1e-6);
    }

    #[test]
    fn test_model_deprecation_and_promo_warning() {
        let model = ModelDef {
            family: "gemini3".to_string(),
            paid_only: false,
            free_only: false,
            status: "deprecated".to_string(),
            thinking_levels: vec![],
            supports_response_schema: true,
            sampling_params_allowed: false,
            resolve_by_prefix: None,
            context_tokens: None,
            max_output_tokens: None,
            price_in_per_m: Some(0.75),
            price_out_per_m: Some(3.75),
            price_valid_until: Some("2026-12-31".to_string()),
            price_next_in_per_m: Some(1.50),
            price_next_out_per_m: Some(7.50),
            rpm: 10,
            rpd: 250,
            endpoint: None,
            model: None,
        };

        let today = NaiveDate::from_ymd_opt(2026, 12, 10).unwrap();
        let warnings = check_model_warnings("cloud-model-test", &model, today);
        assert_eq!(warnings.len(), 2);
        assert!(warnings[0].contains("deprecated"));
        assert!(warnings[1].contains("21 hari"));
    }
}
