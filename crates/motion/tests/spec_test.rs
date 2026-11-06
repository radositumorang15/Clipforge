use std::collections::HashSet;
use std::fs;
use std::path::Path;

use clipforge_motion::director::RepairManager;
use clipforge_motion::spec::{
    CURRENT_PROMPT_VERSION, CURRENT_SCHEMA_VERSION, CameraAndLayout, CanvasTheme, MotionBeat,
    MotionPrimitive, SemanticMotionPlan, TypographyChoreography,
};
use clipforge_motion::validator::{
    MotionValidator, SAFE_MARGIN_X, SAFE_MARGIN_Y, SCREEN_HEIGHT, SCREEN_WIDTH,
};
use serde_json::json;

#[test]
fn test_generate_and_save_gemini_schema() {
    let schema = SemanticMotionPlan::generate_gemini_response_schema();
    assert!(schema.is_object());

    let schema_dir = Path::new("../../schemas");
    let fallback_dir = Path::new("schemas");
    let target_dir = if schema_dir.exists() {
        schema_dir
    } else {
        fallback_dir
    };

    let _ = fs::create_dir_all(target_dir);
    let output_path = target_dir.join("semantic_motion_plan.v2.json");
    let formatted = serde_json::to_string_pretty(&schema).unwrap();
    let _ = fs::write(&output_path, formatted);

    assert!(schema.get("properties").is_some());
}

#[test]
fn test_migration_from_legacy_v1_plan() {
    // Sesuai AC G4: Fixture plan v2.1 lama dengan "gemini-2.5-flash"
    let legacy_json = json!({
        "director_engine": "gemini-2.5-flash",
        "canvas_theme": "THEME_PAPER_DOC",
        "beats": [
            {
                "beat_id": "b1",
                "start_ms": 0,
                "end_ms": 3000,
                "camera": "CAM_STATIC_FULL",
                "typography": "TYPO_PILL_KARAOKE",
                "primitives": []
            }
        ]
    });

    let migrated = SemanticMotionPlan::migrate_from_json(&legacy_json).unwrap();

    assert_eq!(migrated.schema_version, CURRENT_SCHEMA_VERSION);
    assert_eq!(migrated.prompt_version, CURRENT_PROMPT_VERSION);
    assert_eq!(migrated.director_engine, "gemini-2.5-flash");
    assert_eq!(migrated.director_tier, "legacy_migrated");
    assert_eq!(migrated.canvas_theme, CanvasTheme::ThemePaperDoc);
    assert_eq!(migrated.beats.len(), 1);
    assert_eq!(migrated.beats[0].camera, CameraAndLayout::CamStaticFull);
    assert_eq!(
        migrated.beats[0].typography,
        TypographyChoreography::TypoPillKaraoke
    );
}

#[test]
fn test_property_validator_safe_zone_clamping() {
    let mut plan = SemanticMotionPlan {
        schema_version: CURRENT_SCHEMA_VERSION.to_string(),
        prompt_version: CURRENT_PROMPT_VERSION.to_string(),
        beats: vec![MotionBeat {
            beat_id: "b1".to_string(),
            start_ms: 0,
            end_ms: 2000,
            primitives: vec![MotionPrimitive {
                target_engine: "skia".to_string(),
                x: -100.0, // di luar batas kiri
                y: 2500.0, // di luar batas bawah
                width: 2000.0,
                height: 3000.0,
                safe_zone_clamped: false,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    let res = MotionValidator::sanitize_and_validate(&mut plan, None);

    let prim = &plan.beats[0].primitives[0];
    assert!(prim.safe_zone_clamped);
    assert!(prim.x >= SAFE_MARGIN_X && prim.x <= SCREEN_WIDTH - SAFE_MARGIN_X);
    assert!(prim.y >= SAFE_MARGIN_Y && prim.y <= SCREEN_HEIGHT - SAFE_MARGIN_Y);
    assert!(prim.width <= SCREEN_WIDTH - 2.0 * SAFE_MARGIN_X);
    assert!(prim.height <= SCREEN_HEIGHT - 2.0 * SAFE_MARGIN_Y);
    assert!(!res.repairs_applied.is_empty());
}

#[test]
fn test_property_validator_limits_and_cooldown() {
    let mut assets = HashSet::new();
    assets.insert("valid_widget.riv".to_string());

    let mut beats = Vec::new();
    for i in 0..(clipforge_motion::validator::MAX_BEATS as u32 + 5) {
        beats.push(MotionBeat {
            beat_id: format!("b{}", i),
            start_ms: i * 2000,
            end_ms: (i + 1) * 2000,
            primitives: (0..25)
                .map(|_| MotionPrimitive {
                    target_engine: "rive".to_string(),
                    asset_file: Some("valid_widget.riv".to_string()),
                    x: 200.0,
                    y: 400.0,
                    width: 100.0,
                    height: 100.0,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        });
    }

    let mut plan = SemanticMotionPlan {
        beats,
        ..Default::default()
    };

    let res = MotionValidator::sanitize_and_validate(&mut plan, Some(&assets));

    assert_eq!(plan.beats.len(), clipforge_motion::validator::MAX_BEATS);
    // Maksimal 20 primitif per beat
    assert_eq!(plan.beats[0].primitives.len(), 20);
    assert!(!res.repairs_applied.is_empty());
}

#[test]
fn test_repair_manager_clean_markdown() {
    let raw = "```json\n{\"schema_version\": \"motion_plan/2\"}\n```";
    let cleaned = RepairManager::clean_markdown_json(raw);
    assert_eq!(cleaned, "{\"schema_version\": \"motion_plan/2\"}");

    let plan = RepairManager::parse_and_repair(raw, None).unwrap();
    assert_eq!(plan.schema_version, CURRENT_SCHEMA_VERSION);
}
