use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

/// Feature flags for isolated optimization rollout & safe rollback (PRD §23 / REL-001).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeatureFlags {
    pub adaptive_preview: bool,
    pub hw_encode: bool,
    pub ws_progress_push: bool,
    pub matte_disk_cache: bool,
    pub resource_monitor: bool,
    pub rotating_logs: bool,
    pub ai_director_v2: bool,
    pub gaming_motion_engine: bool,
}

impl Default for FeatureFlags {
    fn default() -> Self {
        Self {
            adaptive_preview: true,
            hw_encode: true,
            ws_progress_push: true,
            matte_disk_cache: true,
            resource_monitor: true,
            rotating_logs: true,
            ai_director_v2: false,
            gaming_motion_engine: true,
        }
    }
}

fn parse_bool_env(val: Option<String>, default: bool) -> bool {
    match val.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("1") | Some("true") | Some("yes") | Some("on") => true,
        Some("0") | Some("false") | Some("no") | Some("off") => false,
        _ => default,
    }
}

impl FeatureFlags {
    pub fn from_env() -> Self {
        Self::from_lookup(|k| std::env::var(k).ok())
    }

    pub fn from_lookup<F>(lookup: F) -> Self
    where
        F: Fn(&str) -> Option<String>,
    {
        let d = Self::default();
        Self {
            adaptive_preview: parse_bool_env(lookup("CLIPFORGE_FLAG_ADAPTIVE_PREVIEW"), d.adaptive_preview),
            hw_encode: parse_bool_env(lookup("CLIPFORGE_FLAG_HW_ENCODE"), d.hw_encode),
            ws_progress_push: parse_bool_env(lookup("CLIPFORGE_FLAG_WS_PROGRESS_PUSH"), d.ws_progress_push),
            matte_disk_cache: parse_bool_env(lookup("CLIPFORGE_FLAG_MATTE_DISK_CACHE"), d.matte_disk_cache),
            resource_monitor: parse_bool_env(lookup("CLIPFORGE_FLAG_RESOURCE_MONITOR"), d.resource_monitor),
            rotating_logs: parse_bool_env(lookup("CLIPFORGE_FLAG_ROTATING_LOGS"), d.rotating_logs),
            ai_director_v2: parse_bool_env(lookup("CLIPFORGE_FLAG_AI_DIRECTOR_V2"), d.ai_director_v2),
            gaming_motion_engine: parse_bool_env(
                lookup("CLIPFORGE_FLAG_GAMING_MOTION_ENGINE"),
                d.gaming_motion_engine,
            ),
        }
    }
}

static FLAGS: OnceLock<FeatureFlags> = OnceLock::new();

pub fn feature_flags() -> &'static FeatureFlags {
    FLAGS.get_or_init(FeatureFlags::from_env)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn feature_flags_default_true_and_parse_env_overrides() {
        let env = HashMap::from([
            ("CLIPFORGE_FLAG_ADAPTIVE_PREVIEW", "false".to_string()),
            ("CLIPFORGE_FLAG_HW_ENCODE", "0".to_string()),
            ("CLIPFORGE_FLAG_WS_PROGRESS_PUSH", "on".to_string()),
        ]);
        let flags = FeatureFlags::from_lookup(|k| env.get(k).cloned());
        assert!(!flags.adaptive_preview);
        assert!(!flags.hw_encode);
        assert!(flags.ws_progress_push);
        assert!(flags.matte_disk_cache);
        assert!(flags.resource_monitor);
        assert!(flags.rotating_logs);
        assert!(!flags.ai_director_v2);
        assert!(flags.gaming_motion_engine);

        let env_v2 = HashMap::from([("CLIPFORGE_FLAG_AI_DIRECTOR_V2", "true".to_string())]);
        let flags_v2 = FeatureFlags::from_lookup(|k| env_v2.get(k).cloned());
        assert!(flags_v2.ai_director_v2);
        assert!(flags_v2.gaming_motion_engine);

        let env_gme_off = HashMap::from([("CLIPFORGE_FLAG_GAMING_MOTION_ENGINE", "false".to_string())]);
        let flags_gme_off = FeatureFlags::from_lookup(|k| env_gme_off.get(k).cloned());
        assert!(!flags_gme_off.gaming_motion_engine);
    }
}

