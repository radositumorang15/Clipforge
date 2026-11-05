use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use clipforge_core::CoreError;
use serde::{Deserialize, Serialize};

use super::capabilities::Capabilities;

fn default_active_status() -> String {
    "active".to_string()
}

fn default_true() -> bool {
    true
}

fn default_rpm() -> u32 {
    10
}

fn default_rpd() -> u32 {
    250
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    DirectorPrimary,
    DirectorFast,
    DirectorPremium,
}

impl Role {
    pub fn as_key(&self) -> &'static str {
        match self {
            Role::DirectorPrimary => "director_primary",
            Role::DirectorFast => "director_fast",
            Role::DirectorPremium => "director_premium",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DefaultsDef {
    pub billing_tier: String,    // "free" | "paid"
    pub allow_paid_models: bool, // jika false, model paid_only=true diabaikan
    #[serde(default = "default_timeout")]
    pub request_timeout_s: u64,
    #[serde(default = "default_retries")]
    pub max_retries: u32,
    #[serde(default = "default_ttl")]
    pub registry_cache_ttl_h: u64,
}

fn default_timeout() -> u64 {
    30
}
fn default_retries() -> u32 {
    2
}
fn default_ttl() -> u64 {
    24
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoleDef {
    pub chain: Vec<String>,
    #[serde(default)]
    pub default_thinking: Option<String>,
    #[serde(default)]
    pub max_output_tokens: Option<u32>,
    #[serde(default)]
    pub requires_paid: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelDef {
    pub family: String,
    #[serde(default)]
    pub paid_only: bool,
    #[serde(default)]
    pub free_only: bool,
    #[serde(default = "default_active_status")]
    pub status: String,
    #[serde(default)]
    pub thinking_levels: Vec<String>,
    #[serde(default = "default_true")]
    pub supports_response_schema: bool,
    #[serde(default)]
    pub sampling_params_allowed: bool,
    #[serde(default)]
    pub resolve_by_prefix: Option<String>,
    #[serde(default)]
    pub context_tokens: Option<u64>,
    #[serde(default)]
    pub max_output_tokens: Option<u32>,
    #[serde(default)]
    pub price_in_per_m: Option<f64>,
    #[serde(default)]
    pub price_out_per_m: Option<f64>,
    #[serde(default)]
    pub price_valid_until: Option<String>,
    #[serde(default)]
    pub price_next_in_per_m: Option<f64>,
    #[serde(default)]
    pub price_next_out_per_m: Option<f64>,
    #[serde(default = "default_rpm")]
    pub rpm: u32,
    #[serde(default = "default_rpd")]
    pub rpd: u32,
    #[serde(default)]
    pub endpoint: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FeaturesDef {
    #[serde(default)]
    pub motion_v4: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelsConfig {
    pub schema: u32,
    pub defaults: DefaultsDef,
    pub roles: HashMap<String, RoleDef>,
    pub models: HashMap<String, ModelDef>,
    #[serde(default)]
    pub features: Option<FeaturesDef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Candidate {
    pub model_id: String,
    pub family: String,
    pub default_thinking: Option<String>,
    pub max_output_tokens: u32,
    pub supports_response_schema: bool,
    pub sampling_params_allowed: bool,
    pub endpoint: Option<String>,
    pub status: String,
    pub rpm: u32,
    pub rpd: u32,
}

#[async_trait]
pub trait ModelProbeClient: Send + Sync {
    async fn list_models(&self, api_key: &str) -> Result<Vec<String>, CoreError>;
    async fn get_model_info(
        &self,
        model_id: &str,
        api_key: &str,
    ) -> Result<Capabilities, CoreError>;
}

pub struct ModelRegistry {
    pub config: ModelsConfig,
    pub capabilities_cache: HashMap<String, (Capabilities, Instant)>,
    pub resolved_prefix_cache: HashMap<String, String>,
}

impl ModelRegistry {
    pub fn new(config: ModelsConfig) -> Self {
        Self {
            config,
            capabilities_cache: HashMap::new(),
            resolved_prefix_cache: HashMap::new(),
        }
    }

    pub fn load_from_str(toml_str: &str) -> Result<Self, CoreError> {
        let config: ModelsConfig = toml::from_str(toml_str)
            .map_err(|e| CoreError::Validation(format!("Gagal membaca models.toml: {}", e)))?;
        if config.schema != 1 {
            return Err(CoreError::Validation(format!(
                "Skema konfigurasi model tidak dikenal: {}",
                config.schema
            )));
        }
        Ok(Self::new(config))
    }

    pub fn load_from_path(path: &Path) -> Result<Self, CoreError> {
        let content = std::fs::read_to_string(path).map_err(|e| {
            CoreError::NotFound(format!(
                "File konfigurasi {:?} tidak ditemukan: {}",
                path, e
            ))
        })?;
        Self::load_from_str(&content)
    }

    /// Melakukan deep-merge override pengguna dari models.user.toml (§5, §5.1)
    pub fn merge_user_config(&mut self, user_toml_str: &str) -> Result<(), CoreError> {
        let user_val: toml::Value = toml::from_str(user_toml_str)
            .map_err(|e| CoreError::Validation(format!("Format models.user.toml salah: {}", e)))?;

        // Merge defaults
        if let Some(user_defaults) = user_val.get("defaults").and_then(|v| v.as_table()) {
            if let Some(tier) = user_defaults.get("billing_tier").and_then(|v| v.as_str()) {
                self.config.defaults.billing_tier = tier.to_string();
            }
            if let Some(allow) = user_defaults
                .get("allow_paid_models")
                .and_then(|v| v.as_bool())
            {
                self.config.defaults.allow_paid_models = allow;
            }
            if let Some(timeout) = user_defaults
                .get("request_timeout_s")
                .and_then(|v| v.as_integer())
            {
                self.config.defaults.request_timeout_s = timeout as u64;
            }
            if let Some(retries) = user_defaults
                .get("max_retries")
                .and_then(|v| v.as_integer())
            {
                self.config.defaults.max_retries = retries as u32;
            }
        }

        // Merge roles
        if let Some(user_roles) = user_val.get("roles").and_then(|v| v.as_table()) {
            for (role_name, role_data) in user_roles {
                if let Ok(role_def) = role_data.clone().try_into::<RoleDef>() {
                    self.config.roles.insert(role_name.clone(), role_def);
                }
            }
        }

        // Merge models
        if let Some(user_models) = user_val.get("models").and_then(|v| v.as_table()) {
            for (model_name, model_data) in user_models {
                if let Ok(model_def) = model_data.clone().try_into::<ModelDef>() {
                    self.config.models.insert(model_name.clone(), model_def);
                }
            }
        }

        Ok(())
    }

    /// Menyelesaikan peran ke daftar kandidat terurut berdasarkan aturan (§4.1, §5.1)
    pub fn resolve(&self, role: Role) -> Vec<Candidate> {
        let role_key = role.as_key();
        let Some(role_def) = self.config.roles.get(role_key) else {
            return Vec::new();
        };

        let is_paid_allowed =
            self.config.defaults.allow_paid_models && self.config.defaults.billing_tier == "paid";

        if role_def.requires_paid && !is_paid_allowed {
            return Vec::new();
        }

        let mut candidates = Vec::new();

        for model_id in &role_def.chain {
            if model_id == "rule_based" {
                candidates.push(Candidate {
                    model_id: "rule_based".to_string(),
                    family: "rule_based".to_string(),
                    default_thinking: None,
                    max_output_tokens: role_def.max_output_tokens.unwrap_or(4096),
                    supports_response_schema: false,
                    sampling_params_allowed: false,
                    endpoint: None,
                    status: "active".to_string(),
                    rpm: 0,
                    rpd: 0,
                });
                continue;
            }

            // Periksa jika model memiliki prefix yang sudah diresolve
            let actual_id = self.resolved_prefix_cache.get(model_id).unwrap_or(model_id);

            let Some(model_def) = self
                .config
                .models
                .get(actual_id)
                .or_else(|| self.config.models.get(model_id))
            else {
                continue;
            };

            // Rule: status = "removed" dilewati
            if model_def.status == "removed" {
                continue;
            }

            // Rule: paid_only = true dilewati bila allow_paid_models = false atau billing_tier = "free"
            if model_def.paid_only && !is_paid_allowed {
                continue;
            }

            // Tentukan kemampuan dari cache hasil probe jika tersedia, atau dari konfigurasi model
            let (supports_schema, sampling_allowed, max_tokens) =
                if let Some((caps, _)) = self.capabilities_cache.get(actual_id) {
                    (
                        caps.supports_response_schema,
                        caps.sampling_params_allowed,
                        caps.max_output_tokens,
                    )
                } else {
                    (
                        model_def.supports_response_schema,
                        model_def.sampling_params_allowed,
                        role_def
                            .max_output_tokens
                            .or(model_def.max_output_tokens)
                            .unwrap_or(8192),
                    )
                };

            candidates.push(Candidate {
                model_id: actual_id.clone(),
                family: model_def.family.clone(),
                default_thinking: role_def.default_thinking.clone(),
                max_output_tokens: max_tokens,
                supports_response_schema: supports_schema,
                sampling_params_allowed: sampling_allowed,
                endpoint: model_def.endpoint.clone(),
                status: model_def.status.clone(),
                rpm: model_def.rpm,
                rpd: model_def.rpd,
            });
        }

        candidates
    }

    /// Melakukan probe kemampuan model secara dinamis tanpa menghabiskan kuota generate (§5.2)
    pub async fn probe(
        &mut self,
        probe_client: &dyn ModelProbeClient,
        api_key: &str,
    ) -> Result<(), CoreError> {
        let available_models = probe_client.list_models(api_key).await?;

        // 1. Resolve model by prefix (misal gemma-4)
        for (key, model_def) in &self.config.models {
            let found_opt = model_def.resolve_by_prefix.as_ref().and_then(|prefix| {
                available_models
                    .iter()
                    .find(|id| id.contains(prefix.as_str()) || id.starts_with(prefix.as_str()))
            });
            if let Some(found_id) = found_opt {
                self.resolved_prefix_cache
                    .insert(key.clone(), found_id.clone());
            }
        }

        // 2. Baca kapabilitas model dan simpan ke cache 24 jam
        let ttl = Duration::from_secs(self.config.defaults.registry_cache_ttl_h * 3600);
        let now = Instant::now();

        for candidate_id in available_models {
            if let Ok(caps) = probe_client.get_model_info(&candidate_id, api_key).await {
                self.capabilities_cache.insert(candidate_id, (caps, now));
            }
        }

        // Hapus entri cache yang sudah kadaluwarsa
        self.capabilities_cache
            .retain(|_, (_, time)| now.duration_since(*time) < ttl);

        Ok(())
    }
}
