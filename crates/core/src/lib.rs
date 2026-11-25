pub mod config;
pub mod error;
pub mod feature_flags;
pub mod models;
pub mod publisher;

pub use config::AppConfig;
pub use error::CoreError;
pub use feature_flags::{feature_flags, FeatureFlags};
pub use models::*;
pub use publisher::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_source_options_default() {
        let opts = SourceOptions::default();
        assert_eq!(opts.mode, "ai_short_clips");
        assert_eq!(opts.aspect_ratio, "9:16");
        assert_eq!(opts.target_clip_count, 10);
    }

    #[test]
    fn test_clip_serialization() {
        let clip_id = uuid::Uuid::now_v7();
        let source_id = uuid::Uuid::now_v7();
        let clip = Clip {
            id: clip_id,
            source_id,
            start_s: 10.0,
            end_s: 40.0,
            score: 0.85,
            features: ClipFeatures::default(),
            reason: Some("High engagement audio and speech climax".to_string()),
            state: ClipState::Candidate,
            render_path: None,
            title: Some("Epic Moment".to_string()),
            description: None,
            hashtags: Some(vec!["#shorts".to_string(), "#gaming".to_string()]),
            edit_spec: EditSpec::default(),
            created_at: chrono::Utc::now(),
        };

        let json = serde_json::to_string(&clip).expect("serialize clip");
        assert!(json.contains("candidate"));
        assert!(json.contains("Epic Moment"));
    }
}

