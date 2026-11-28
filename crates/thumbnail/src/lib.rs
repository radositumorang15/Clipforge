pub mod analyzer;
pub mod hooks;
pub mod models;
pub mod renderer;
pub mod similarity;
pub mod storage;
pub mod templates;

pub use analyzer::{
    extract_candidate_frames_batched, extract_single_frame_at_ms, plan_candidate_timestamps,
    probe_video_duration_ms, resolve_fonts_dir, score_ppm_bytes, AnalyzerError,
};
pub use hooks::generate_hook_suggestions;
pub use models::*;
pub use renderer::{render_thumbnail_document, validate_output_image, RenderError};
pub use similarity::{build_signature, evaluate_similarity};
pub use storage::{StorageError, ThumbnailStorage};
pub use templates::{
    builtin_templates, find_template, resolve_template_to_document, validate_document,
    validate_template,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_catalog_has_all_five_packs_and_validates() {
        let templates = builtin_templates();
        assert!(templates.len() >= 30, "expected >= 30 built-in templates");
        for tpl in &templates {
            validate_template(tpl).unwrap_or_else(|e| panic!("{} failed: {}", tpl.id, e));
        }
        let packs: std::collections::HashSet<_> = templates.iter().map(|t| t.pack.as_str()).collect();
        for expected in ["gaming_viral", "storytelling", "commentary", "podcast", "clean_pro"] {
            assert!(packs.contains(expected), "missing pack {expected}");
        }
    }

    #[test]
    fn placeholder_and_brand_kit_resolution_works() {
        let tpl = find_template("gaming_reaction_bigface", &[]).expect("template");
        let bk = BrandKit {
            mode: "variety".to_string(),
            ..Default::default()
        };
        let doc = resolve_template_to_document(
            &tpl,
            "proj_1",
            Some("clip_1"),
            Some("src_1"),
            "frame_1",
            12500,
            "GILA BANGET!",
            Some("PART 2"),
            Some(&bk),
            1,
            "9:16",
            None,
            None,
        );
        validate_document(&doc).expect("valid document");
        assert_eq!(doc.canvas.width, 1080);
        assert_eq!(doc.canvas.height, 1920);
        let headline = doc
            .layers
            .iter()
            .find(|l| l.id == "headline")
            .and_then(|l| l.text.as_deref())
            .unwrap();
        assert_eq!(headline, "GILA BANGET!");
    }

    #[test]
    fn path_traversal_in_layer_source_is_rejected() {
        let tpl = find_template("clean_cinematic_minimal", &[]).unwrap();
        let mut doc = resolve_template_to_document(
            &tpl,
            "proj_1",
            None,
            None,
            "frame_1",
            0,
            "TEST",
            None,
            None,
            0,
            "16:9",
            None,
            None,
        );
        doc.layers[0].source = Some("../../etc/passwd".to_string());
        assert!(validate_document(&doc).is_err());
    }

    #[test]
    fn similarity_detects_identical_template_and_hash() {
        let tpl = find_template("gaming_reaction_bigface", &[]).unwrap();
        let doc1 = resolve_template_to_document(
            &tpl,
            "proj_1",
            None,
            None,
            "frame_1",
            1000,
            "HOOK A",
            None,
            None,
            0,
            "16:9",
            None,
            None,
        );
        let doc2 = resolve_template_to_document(
            &tpl,
            "proj_1",
            None,
            None,
            "frame_2",
            2000,
            "HOOK B",
            None,
            None,
            0,
            "16:9",
            None,
            None,
        );
        let sig1 = build_signature(&doc1, 0xAAAA_5555_AAAA_5555, vec![[200, 180, 40]]);
        let sig2 = build_signature(&doc2, 0xAAAA_5555_AAAA_5555, vec![[202, 179, 42]]);
        let report = evaluate_similarity(&sig2, &[sig1]);
        assert!(report.score >= 70, "expected high similarity, got {}", report.score);
        assert!(matches!(report.severity.as_str(), "high" | "very_high"));
    }

    #[test]
    fn hook_generator_returns_all_seven_types() {
        let req = HookSuggestionRequest {
            title: Some("Misteri Portal Nether di Base".to_string()),
            transcript: None,
            clip_context: None,
            highlight_reason: None,
            category: Some("gaming".to_string()),
            language: "id".to_string(),
        };
        let items = generate_hook_suggestions(&req);
        assert_eq!(items.len(), 7);
    }

    #[tokio::test]
    async fn storage_optimistic_concurrency_rejects_stale_revision() {
        let tmp = std::env::temp_dir().join(format!("cf_thumb_test_{}", uuid::Uuid::new_v4().simple()));
        let storage = ThumbnailStorage::new(&tmp);
        let tpl = find_template("clean_bold_headline", &[]).unwrap();
        let doc = resolve_template_to_document(
            &tpl,
            "proj_test",
            None,
            None,
            "frame_1",
            0,
            "HELLO",
            None,
            None,
            0,
            "16:9",
            None,
            None,
        );
        let saved = storage.save_document(doc.clone(), 1, true).await.unwrap();
        assert_eq!(saved.revision, 1);

        let err = storage.save_document(doc, 0, false).await.unwrap_err();
        assert!(matches!(err, StorageError::RevisionConflict { .. }));

        let _ = tokio::fs::remove_dir_all(&tmp).await;
    }
}
