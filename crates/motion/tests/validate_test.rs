use clipforge_motion::spec::{
    Anchor, AnimIn, BeatMode, CustomComposition, Ease, FrameShape, Layer, LayerKind, MotionBeat,
    SemanticMotionPlan, VideoTransform,
};
use clipforge_motion::validate::{compute_composition_signature, MotionValidator, SAFE_ZONE_TOP};

#[test]
fn test_validator_v01_continuity_and_v02_duration() {
    let mut plan = SemanticMotionPlan {
        beats: vec![
            MotionBeat {
                beat_id: "b1".to_string(),
                start_ms: 0,
                end_ms: 1000, // < 1500ms (V02)
                mode: BeatMode::Plain,
                ..Default::default()
            },
            MotionBeat {
                beat_id: "b2".to_string(),
                start_ms: 1200, // Celah 200ms dari b1 (V01)
                end_ms: 9000,   // > 7000ms durasi (V02)
                mode: BeatMode::Plain,
                ..Default::default()
            },
            MotionBeat {
                beat_id: "b3".to_string(),
                start_ms: 9000,
                end_ms: 12000,
                mode: BeatMode::Plain,
                ..Default::default()
            },
            MotionBeat {
                beat_id: "b4".to_string(),
                start_ms: 12000,
                end_ms: 15000,
                mode: BeatMode::Plain,
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let res = MotionValidator::validate_and_repair(&mut plan, None, None);
    assert!(res.is_valid);
    assert_eq!(plan.beats[0].end_ms, 1500); // Diperpanjang ke 1500ms (V02)
    assert_eq!(plan.beats[1].start_ms, 1500); // Disambungkan tanpa celah (V01)
    assert!(res.repairs_applied.iter().any(|r| r.contains("V01_continuity")));
    assert!(res.repairs_applied.iter().any(|r| r.contains("V02_min_duration")));
}

#[test]
fn test_validator_v03_max_layers_and_v04_max_chars() {
    let mut layers = Vec::new();
    for i in 0..8 {
        layers.push(Layer {
            kind: if i < 3 { LayerKind::Icon } else { LayerKind::Text },
            text: Some("Ini adalah kalimat yang luar biasa sangat panjang sekali melebihi enam puluh karakter batas standar PRD v4".to_string()),
            ..Default::default()
        });
    }

    let mut plan = SemanticMotionPlan {
        beats: vec![
            MotionBeat {
                beat_id: "b1".to_string(),
                start_ms: 0,
                end_ms: 3000,
                mode: BeatMode::Custom,
                custom: Some(CustomComposition {
                    layers,
                    ..Default::default()
                }),
                ..Default::default()
            },
            MotionBeat {
                beat_id: "b2".to_string(),
                start_ms: 3000,
                end_ms: 6000,
                mode: BeatMode::Plain,
                ..Default::default()
            },
            MotionBeat {
                beat_id: "b3".to_string(),
                start_ms: 6000,
                end_ms: 9000,
                mode: BeatMode::Plain,
                ..Default::default()
            },
            MotionBeat {
                beat_id: "b4".to_string(),
                start_ms: 9000,
                end_ms: 12000,
                mode: BeatMode::Plain,
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let res = MotionValidator::validate_and_repair(&mut plan, None, None);
    let custom = plan.beats[0].custom.as_ref().unwrap();
    assert_eq!(custom.layers.len(), 6); // V03: Maks 6 layer
    assert!(custom.layers[0].text.as_ref().unwrap().len() <= 60); // V04: Dipotong ke maks 60 char
    assert!(res.repairs_applied.iter().any(|r| r.contains("V03_max_layers")));
    assert!(res.repairs_applied.iter().any(|r| r.contains("V04_max_chars")));
}

#[test]
fn test_validator_v05_safe_zone_and_v06_overlap() {
    let mut plan = SemanticMotionPlan {
        beats: vec![
            MotionBeat {
                beat_id: "b1".to_string(),
                start_ms: 0,
                end_ms: 3000,
                mode: BeatMode::Custom,
                custom: Some(CustomComposition {
                    layers: vec![
                        Layer {
                            kind: LayerKind::Text,
                            pos: [0.01, 0.02], // Di luar safe zone (V05)
                            size: Some(0.20),  // Font terlalu besar (V05)
                            ..Default::default()
                        },
                        Layer {
                            kind: LayerKind::Text,
                            pos: [0.06, 0.12], // Bertumpuk dengan layer 1 (V06)
                            size: Some(0.08),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }),
                ..Default::default()
            },
            MotionBeat {
                beat_id: "b2".to_string(),
                start_ms: 3000,
                end_ms: 6000,
                mode: BeatMode::Plain,
                ..Default::default()
            },
            MotionBeat {
                beat_id: "b3".to_string(),
                start_ms: 6000,
                end_ms: 9000,
                mode: BeatMode::Plain,
                ..Default::default()
            },
            MotionBeat {
                beat_id: "b4".to_string(),
                start_ms: 9000,
                end_ms: 12000,
                mode: BeatMode::Plain,
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let res = MotionValidator::validate_and_repair(&mut plan, None, None);
    let layers = &plan.beats[0].custom.as_ref().unwrap().layers;
    assert!(layers[0].pos[0] >= 0.06); // Clamped ke safe zone
    assert!(layers[0].pos[1] >= SAFE_ZONE_TOP);
    assert!(layers[0].size.unwrap() <= 0.12); // Auto-fit
    assert!(layers[1].pos[1] > layers[0].pos[1]); // Digeser ke bawah menghindari overlap (V06)
    assert!(res.repairs_applied.iter().any(|r| r.contains("V05_autofit_size")));
    assert!(res.repairs_applied.iter().any(|r| r.contains("V06_text_overlap")));
}

#[test]
fn test_validator_v14_face_safe_zone() {
    let face_bbox = [0.20, 0.30, 0.50, 0.70]; // Wajah di y: 0.20..0.50, x: 0.30..0.70

    let mut plan = SemanticMotionPlan {
        beats: vec![
            MotionBeat {
                beat_id: "b1".to_string(),
                start_ms: 0,
                end_ms: 3000,
                mode: BeatMode::Custom,
                custom: Some(CustomComposition {
                    layers: vec![Layer {
                        kind: LayerKind::Text,
                        pos: [0.45, 0.35], // Di hidung/wajah pembicara (V14)
                        size: Some(0.04),
                        ..Default::default()
                    }],
                    ..Default::default()
                }),
                ..Default::default()
            },
            MotionBeat {
                beat_id: "b2".to_string(),
                start_ms: 3000,
                end_ms: 6000,
                mode: BeatMode::Plain,
                ..Default::default()
            },
            MotionBeat {
                beat_id: "b3".to_string(),
                start_ms: 6000,
                end_ms: 9000,
                mode: BeatMode::Plain,
                ..Default::default()
            },
            MotionBeat {
                beat_id: "b4".to_string(),
                start_ms: 9000,
                end_ms: 12000,
                mode: BeatMode::Plain,
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let res = MotionValidator::validate_and_repair(&mut plan, None, Some(face_bbox));
    let layer = &plan.beats[0].custom.as_ref().unwrap().layers[0];
    assert!(layer.pos[1] >= 0.54); // Dipindahkan ke bawah dagu
    assert!(res.repairs_applied.iter().any(|r| r.contains("V14_face_shield")));
}

#[test]
fn test_signature_computation_and_v09_dedup() {
    let beat1 = MotionBeat {
        beat_id: "b1".to_string(),
        start_ms: 0,
        end_ms: 3000,
        mode: BeatMode::Custom,
        custom: Some(CustomComposition {
            video: VideoTransform {
                frame: FrameShape::Full,
                ease: Ease::OutCubic,
                ..Default::default()
            },
            layers: vec![Layer {
                kind: LayerKind::Text,
                anim_in: AnimIn::RiseFade,
                anchor: Anchor::Center,
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };

    let sig1 = compute_composition_signature(&beat1);
    assert!(sig1.starts_with("sig_"));

    // Beat 2 sama persis dengan beat 1
    let mut beat2 = beat1.clone();
    beat2.beat_id = "b2".to_string();
    beat2.start_ms = 3000;
    beat2.end_ms = 6000;

    let mut plan = SemanticMotionPlan {
        beats: vec![
            beat1,
            beat2,
            MotionBeat {
                beat_id: "b3".to_string(),
                start_ms: 6000,
                end_ms: 9000,
                mode: BeatMode::Plain,
                ..Default::default()
            },
            MotionBeat {
                beat_id: "b4".to_string(),
                start_ms: 9000,
                end_ms: 12000,
                mode: BeatMode::Plain,
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let res = MotionValidator::validate_and_repair(&mut plan, None, None);
    // V09: Beat 2 harus dimutasi framenya agar tidak sama persis dengan Beat 1
    assert_ne!(
        plan.beats[1].custom.as_ref().unwrap().video.frame,
        FrameShape::Full
    );
    assert!(res.repairs_applied.iter().any(|r| r.contains("V09_signature_dedup")));
}
