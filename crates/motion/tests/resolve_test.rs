use clipforge_motion::resolve::{
    compute_seed, expand_slots, resolve_color, resolve_font, resolve_motion_plan,
    seed_variation_float, StylePack, WordTimestamp,
};
use clipforge_motion::spec::{
    BeatContent, ColorToken, CompositionFamily, CustomComposition, FontToken, Layer, LayerKind,
    MotionBeat, NumberSpec, SemanticMotionPlan,
};

#[test]
fn test_slot_expansion() {
    let content = BeatContent {
        headline: vec!["INI".to_string(), "CARA".to_string(), "KAYA".to_string()],
        emphasis_words: vec!["KAYA".to_string()],
        number: Some(NumberSpec {
            value: 100.0,
            suffix: Some("%".to_string()),
            prefix: None,
            from: None,
        }),
        list_items: vec!["Fokus".to_string(), "Konsisten".to_string()],
        word_flashes: vec![],
    };

    assert_eq!(
        expand_slots("{{headline.0}} {{headline.1}} {{headline.2}}!", &content),
        "INI CARA KAYA!"
    );
    assert_eq!(expand_slots("Target: {{number}}", &content), "Target: 100%");
    assert_eq!(
        expand_slots("Poin 1: {{list.0}}, Poin 2: {{list.1}}", &content),
        "Poin 1: Fokus, Poin 2: Konsisten"
    );
    assert_eq!(
        expand_slots("Fokus kata: {{emphasis.0}}", &content),
        "Fokus kata: KAYA"
    );
}

#[test]
fn test_deterministic_seed_variation() {
    let seed1 = compute_seed("clip_123", "beat_001");
    let seed2 = compute_seed("clip_123", "beat_001");
    let seed3 = compute_seed("clip_123", "beat_002");

    assert_eq!(seed1, seed2);
    assert_ne!(seed1, seed3);

    let var1 = seed_variation_float(seed1, "scale", 0.08);
    let var2 = seed_variation_float(seed2, "scale", 0.08);
    assert_eq!(var1, var2);
    assert!(var1 >= -0.08 && var1 <= 0.08);
}

#[test]
fn test_style_pack_token_resolution() {
    let pack = StylePack::default_editorial_light();

    assert_eq!(resolve_color(&ColorToken::Paper, &pack), "#EFEFEF");
    assert_eq!(resolve_color(&ColorToken::Ink, &pack), "#111111");
    assert_eq!(resolve_color(&ColorToken::Accent, &pack), "#E11D2E");

    assert_eq!(resolve_font(&FontToken::SansBlack, &pack), "Montserrat-Black");
    assert_eq!(resolve_font(&FontToken::SerifItalic, &pack), "PlayfairDisplay-Italic");
}

#[test]
fn test_resolve_motion_plan_pipeline() {
    let pack = StylePack::default_editorial_light();
    let words = vec![
        WordTimestamp { word: "INI".to_string(), start_ms: 100, end_ms: 400 },
        WordTimestamp { word: "CARA".to_string(), start_ms: 450, end_ms: 800 },
        WordTimestamp { word: "KAYA".to_string(), start_ms: 850, end_ms: 1300 },
    ];

    let mut plan = SemanticMotionPlan::default();
    plan.beats = vec![MotionBeat {
        beat_id: "beat_001".to_string(),
        start_ms: 0,
        end_ms: 3000,
        family: Some(CompositionFamily::PortraitBrollDuotone),
        content: Some(BeatContent {
            headline: vec!["INI".to_string(), "CARA".to_string(), "KAYA".to_string()],
            ..Default::default()
        }),
        custom: Some(CustomComposition {
            video: Default::default(),
            layers: vec![Layer {
                kind: LayerKind::Text,
                text: Some("{{headline.0}} {{headline.2}}".to_string()),
                font: Some(FontToken::SansBlack),
                color: Some(ColorToken::Accent),
                ..Default::default()
            }],
            background: None,
        }),
        ..Default::default()
    }];

    let resolved = resolve_motion_plan(&plan, "clip_test_1", &words, &pack);
    assert_eq!(resolved.beats.len(), 1);
    let beat = &resolved.beats[0];
    assert_eq!(beat.beat_id, "beat_001");
    assert_eq!(beat.family, CompositionFamily::PortraitBrollDuotone);
    assert_eq!(beat.layers.len(), 1);
    assert_eq!(beat.layers[0].text.as_deref(), Some("INI KAYA"));
    assert_eq!(beat.layers[0].color_hex, "#E11D2E");
    assert_eq!(beat.layers[0].font_family, "Montserrat-Black");
}

#[test]
fn test_asset_manifest_resolution() {
    use clipforge_motion::resolve::AssetManifest;

    let manifest = AssetManifest::load_or_default();
    assert!(!manifest.icons.is_empty(), "Manifest icons must not be empty");
    assert!(!manifest.stickers.is_empty(), "Manifest stickers must not be empty");
    assert!(!manifest.sfx.is_empty(), "Manifest sfx must not be empty");

    // Test resolving icons by ID and aliases
    let univ = manifest.resolve_icon("kuliah").expect("Should resolve kuliah");
    assert_eq!(univ.id, "university");
    assert!(univ.png_path.contains("university.png"));

    let deal = manifest.resolve_icon("dagang").expect("Should resolve dagang");
    assert_eq!(deal.id, "deal_handshake");
    assert!(deal.png_path.contains("deal_handshake.png"));

    let sleep = manifest.resolve_icon("turu").expect("Should resolve turu");
    assert_eq!(sleep.id, "sleeping");

    // Test resolving stickers
    let oval = manifest.resolve_sticker("red_circle").expect("Should resolve red_circle");
    assert_eq!(oval.id, "hand_drawn_red_oval");

    // Test resolving SFX
    let sfx = manifest.resolve_sfx("slide").expect("Should resolve slide");
    assert_eq!(sfx.id, "paper_slide");
    assert!(sfx.file.contains("paper_slide.wav"));
}
