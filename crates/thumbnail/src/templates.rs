use crate::models::{
    BrandKit, NormalizedRect, ThumbnailCanvas, ThumbnailDocument, ThumbnailLayer,
    ThumbnailLayerType, ThumbnailStyle, ThumbnailTemplate, MAX_LAYER_COUNT,
    THUMBNAIL_SCHEMA_VERSION,
};
use chrono::Utc;
use std::collections::HashMap;
use uuid::Uuid;

/// Return all built-in template packs and their 32 templates (PRD §18.2 & §32).
pub fn builtin_templates() -> Vec<ThumbnailTemplate> {
    let mut list = Vec::new();

    // Pack A — Gaming Viral (8)
    list.push(make_reaction_tpl(
        "gaming_reaction_bigface",
        "Big Face Reaction",
        "gaming",
        "gaming_viral",
        "Large facecam emphasis with bold gameplay background and dramatic headline.",
        "#FFD400",
        "#FFFFFF",
        "{HOOK}",
        Some("{PART}"),
        true,
    ));
    list.push(make_mystery_tpl(
        "gaming_mystery_portal",
        "Mystery Portal",
        "gaming",
        "gaming_viral",
        "Dark vignette with glowing highlight box and mystery hook.",
        "#A855F7",
        "{HOOK}",
        Some("MISTERI"),
    ));
    list.push(make_highlight_tpl(
        "gaming_vehicle_discovery",
        "Vehicle Discovery",
        "gaming",
        "gaming_viral",
        "Pointer arrow and highlight box for rare vehicle or item discovery.",
        "#22C55E",
        "{HOOK}",
        "BARU!",
    ));
    list.push(make_reaction_tpl(
        "gaming_clutch_highlight",
        "Clutch Highlight",
        "gaming",
        "gaming_viral",
        "High-contrast action frame with left-aligned impact headline and badge.",
        "#EF4444",
        "#FFFFFF",
        "{HOOK}",
        Some("CLUTCH"),
        false,
    ));
    list.push(make_reaction_tpl(
        "gaming_tidak_masuk_akal",
        "Tidak Masuk Akal",
        "gaming",
        "gaming_viral",
        "Shock reaction layout with bold yellow accent text.",
        "#FFD400",
        "#FFD400",
        "TIDAK MASUK AKAL!",
        Some("{PART}"),
        true,
    ));
    list.push(make_mystery_tpl(
        "gaming_misteri_hook",
        "Misteri…",
        "gaming",
        "gaming_viral",
        "Suspenseful gaming mystery layout with cyan glow.",
        "#06B6D4",
        "MISTERI...",
        None,
    ));
    list.push(make_reaction_tpl(
        "gaming_part_series",
        "Part 1 / Part 2",
        "gaming",
        "gaming_viral",
        "Series-ready layout with prominent episode badge.",
        "#3B82F6",
        "#FFFFFF",
        "{HOOK}",
        Some("PART 1"),
        true,
    ));
    list.push(make_mystery_tpl(
        "gaming_dark_horror",
        "Dark Horror Game",
        "gaming",
        "gaming_viral",
        "Low-key horror vignette with crimson accent headline.",
        "#DC2626",
        "{HOOK}",
        Some("SERAM"),
    ));

    // Pack B — Storytelling (8)
    list.push(make_story_tpl(
        "story_emotional_reveal",
        "Emotional Reveal",
        "storytelling",
        "storytelling",
        "Warm gradient overlay with emotional bottom headline.",
        "#F59E0B",
        "{HOOK}",
        None,
    ));
    list.push(make_split_tpl(
        "story_dulu_vs_sekarang",
        "Dulu vs Sekarang",
        "storytelling",
        "storytelling",
        "Before/After split comparison with dual labels.",
        "#F97316",
        "DULU",
        "SEKARANG",
    ));
    list.push(make_mystery_tpl(
        "story_secret_discovery",
        "Secret Discovery",
        "storytelling",
        "storytelling",
        "Spotlight circle with curiosity headline.",
        "#EAB308",
        "{HOOK}",
        Some("RAHASIA"),
    ));
    list.push(make_story_tpl(
        "story_character_tension",
        "Character Tension",
        "storytelling",
        "storytelling",
        "Close-up character crop with dramatic serif/bold contrast.",
        "#EF4444",
        "{HOOK}",
        Some("TEGANG"),
    ));
    list.push(make_story_tpl(
        "story_leaving_moment",
        "Betrayal / Leaving",
        "storytelling",
        "storytelling",
        "Emotional departure hook with high-contrast subtitle chip.",
        "#EC4899",
        "AKU MENINGGALKANNYA...",
        None,
    ));
    list.push(make_split_tpl(
        "story_transformation",
        "Transformation",
        "storytelling",
        "storytelling",
        "Before/After transformation layout with arrow.",
        "#10B981",
        "SEBELUM",
        "SESUDAH",
    ));
    list.push(make_highlight_tpl(
        "story_unexpected_event",
        "Unexpected Event",
        "storytelling",
        "storytelling",
        "Callout box highlighting the unexpected twist.",
        "#F59E0B",
        "{HOOK}",
        "TAK TERDUGA",
    ));
    list.push(make_story_tpl(
        "story_ending_tease",
        "Ending Tease",
        "storytelling",
        "storytelling",
        "Cinematic dark bottom bar teasing the ending.",
        "#6366F1",
        "{HOOK}",
        Some("ENDING"),
    ));

    // Pack C — Commentary / Reaction (6)
    list.push(make_reaction_tpl(
        "commentary_hot_take",
        "Hot Take",
        "commentary",
        "commentary",
        "Bold opinion headline with speaker facecam on the right.",
        "#F97316",
        "#FFFFFF",
        "{HOOK}",
        Some("HOT TAKE"),
        true,
    ));
    list.push(make_reaction_tpl(
        "commentary_shock_statement",
        "Shocked Face",
        "commentary",
        "commentary",
        "Large reaction facecam with yellow impact text.",
        "#FFD400",
        "#FFD400",
        "{HOOK}",
        None,
        true,
    ));
    list.push(make_reaction_tpl(
        "commentary_serius",
        "Serius?!",
        "commentary",
        "commentary",
        "Punchy 1-word reaction with red accent badge.",
        "#EF4444",
        "#FFFFFF",
        "SERIUS?!",
        Some("FAKTA"),
        false,
    ));
    list.push(make_story_tpl(
        "commentary_contradiction",
        "Contradiction",
        "commentary",
        "commentary",
        "Contrast card highlighting a contradiction.",
        "#EF4444",
        "{HOOK}",
        Some("TIDAK..."),
    ));
    list.push(make_split_tpl(
        "commentary_before_after",
        "Before / After Opinion",
        "commentary",
        "commentary",
        "Side-by-side opinion shift layout.",
        "#3B82F6",
        "DULU",
        "SEKARANG",
    ));
    list.push(make_highlight_tpl(
        "commentary_proof_evidence",
        "Proof / Evidence",
        "commentary",
        "commentary",
        "Evidence highlight rectangle with pointer arrow.",
        "#22C55E",
        "{HOOK}",
        "BUKTI",
    ));

    // Pack D — Podcast / Talking Head (5)
    list.push(make_podcast_tpl(
        "podcast_quote_card",
        "Quote Card",
        "podcast",
        "podcast",
        "Clean quote card with dark gradient and bold pull-quote.",
        "#38BDF8",
        "\"{HOOK}\"",
        Some("QUOTE"),
    ));
    list.push(make_podcast_tpl(
        "podcast_insight_highlight",
        "Insight Highlight",
        "podcast",
        "podcast",
        "Talking head with highlighted insight chip.",
        "#FACC15",
        "{HOOK}",
        Some("INSIGHT"),
    ));
    list.push(make_split_tpl(
        "podcast_debate_split",
        "2 Speaker Split",
        "podcast",
        "podcast",
        "Two-speaker split contrast with central tension divider.",
        "#EC4899",
        "PRO",
        "KONTRA",
    ));
    list.push(make_podcast_tpl(
        "podcast_topic_tension",
        "Topic Tension",
        "podcast",
        "podcast",
        "High-contrast topic headline over moody studio frame.",
        "#EF4444",
        "{HOOK}",
        Some("DEBAT"),
    ));
    list.push(make_podcast_tpl(
        "podcast_takeaway",
        "Main Takeaway",
        "podcast",
        "podcast",
        "Clean editorial takeaway layout.",
        "#10B981",
        "{HOOK}",
        Some("INTISARI"),
    ));

    // Pack E — Clean Pro (5)
    list.push(make_clean_tpl(
        "clean_cinematic_minimal",
        "Cinematic Minimal",
        "clean_pro",
        "clean_pro",
        "Minimalist cinematic crop with crisp white typography.",
        "#FFFFFF",
        "{HOOK}",
        None,
    ));
    list.push(make_clean_tpl(
        "clean_bold_headline",
        "Bold Headline",
        "clean_pro",
        "clean_pro",
        "Strong typographic hierarchy with subtle bottom scrim.",
        "#3B82F6",
        "{HOOK}",
        Some("{PART}"),
    ));
    list.push(make_clean_tpl(
        "clean_face_context",
        "Face + Context",
        "clean_pro",
        "clean_pro",
        "Balanced facecam and background context with clean border.",
        "#10B981",
        "{HOOK}",
        None,
    ));
    list.push(make_clean_tpl(
        "clean_modern_editorial",
        "Modern Editorial",
        "clean_pro",
        "clean_pro",
        "Magazine-style editorial headline with accent rule.",
        "#F59E0B",
        "{HOOK}",
        Some("EDISI"),
    ));
    list.push(make_clean_tpl(
        "clean_high_contrast_minimal",
        "High Contrast Minimal",
        "clean_pro",
        "clean_pro",
        "Maximum legibility minimal layout.",
        "#FFD400",
        "{HOOK}",
        None,
    ));

    // Pack F — Editorial Cover Presets (6)
    list.push(make_clean_tpl(
        "editorial_berita_putih",
        "Berita Putih",
        "clean_pro",
        "clean_pro",
        "Gradient scrim gelap di bawah + garis aksen merah tipis & headline putih tegas tanpa outline.",
        "#EF4444",
        "{HOOK}",
        Some("BERITA"),
    ));
    list.push(make_clean_tpl(
        "editorial_kartu_pop",
        "Kartu Pop",
        "clean_pro",
        "clean_pro",
        "Kartu bersih dengan highlight aksen biru elektrik yang kontras & rapi.",
        "#3B82F6",
        "{HOOK}",
        Some("POP"),
    ));
    list.push(make_clean_tpl(
        "editorial_social_feed",
        "Social Feed",
        "clean_pro",
        "clean_pro",
        "Tata letak gaya postingan sosial modern dengan badge ringkas.",
        "#22D3EE",
        "{HOOK}",
        Some("THREAD"),
    ));
    list.push(make_clean_tpl(
        "editorial_studio_viu",
        "Studio Viu",
        "clean_pro",
        "clean_pro",
        "Bingkai editorial gelap dengan aksen amber hangat.",
        "#F59E0B",
        "{HOOK}",
        Some("SOROTAN"),
    ));
    list.push(make_clean_tpl(
        "editorial_clean",
        "Editorial",
        "clean_pro",
        "clean_pro",
        "Tipografi editorial kontras tinggi dengan scrim halus.",
        "#C81E28",
        "{HOOK}",
        None,
    ));
    list.push(make_split_tpl(
        "editorial_split_2_foto",
        "Split 2 Foto",
        "podcast",
        "podcast",
        "Dua panel foto sejajar dengan judul pembanding yang bersih.",
        "#3B82F6",
        "SEBELUM",
        "SESUDAH",
    ));

    list
}

pub fn find_template(id: &str, custom: &[ThumbnailTemplate]) -> Option<ThumbnailTemplate> {
    custom
        .iter()
        .find(|t| t.id == id)
        .cloned()
        .or_else(|| builtin_templates().into_iter().find(|t| t.id == id))
}

/// Validate a template definition (bounds, layer count, path-traversal safety).
pub fn validate_template(tpl: &ThumbnailTemplate) -> Result<(), String> {
    if tpl.id.trim().is_empty() || tpl.name.trim().is_empty() {
        return Err("Template id and name must not be empty".to_string());
    }
    if tpl.layers.is_empty() {
        return Err("Template must contain at least one layer".to_string());
    }
    if tpl.layers.len() > MAX_LAYER_COUNT {
        return Err(format!("Template exceeds max layer count ({MAX_LAYER_COUNT})"));
    }
    if tpl.canvas.width == 0 || tpl.canvas.height == 0 {
        return Err("Canvas dimensions must be positive".to_string());
    }
    for layer in &tpl.layers {
        validate_layer(layer)?;
    }
    Ok(())
}

/// Validate an editable ThumbnailDocument before save or export.
pub fn validate_document(doc: &ThumbnailDocument) -> Result<(), String> {
    if doc.schema_version == 0 || doc.schema_version > THUMBNAIL_SCHEMA_VERSION {
        return Err(format!("Unsupported schema_version: {}", doc.schema_version));
    }
    if doc.document_id.trim().is_empty() || doc.project_id.trim().is_empty() {
        return Err("document_id and project_id are required".to_string());
    }
    if doc.layers.len() > MAX_LAYER_COUNT {
        return Err(format!("Document exceeds max layer count ({MAX_LAYER_COUNT})"));
    }
    if doc.canvas.width < 64 || doc.canvas.height < 64 {
        return Err("Canvas dimensions too small".to_string());
    }
    for layer in &doc.layers {
        validate_layer(layer)?;
    }
    Ok(())
}

fn validate_layer(layer: &ThumbnailLayer) -> Result<(), String> {
    if layer.id.trim().is_empty() {
        return Err("Layer id must not be empty".to_string());
    }
    if !layer.opacity.is_finite() || !(0.0..=1.0).contains(&layer.opacity) {
        return Err(format!("Layer {} opacity out of range 0..1", layer.id));
    }
    if !layer.width.is_finite() || !layer.height.is_finite() || layer.width <= 0.0 || layer.height <= 0.0 {
        return Err(format!("Layer {} width/height must be positive", layer.id));
    }
    if let Some(src) = &layer.source {
        if src.contains("..") || src.contains('\0') {
            return Err(format!("Invalid layer source reference in {}", layer.id));
        }
    }
    Ok(())
}

/// Resolve a template + placeholders + optional BrandKit + aspect ratio + focal/facecam smart-crop into a concrete ThumbnailDocument.
pub fn resolve_template_to_document(
    tpl: &ThumbnailTemplate,
    project_id: &str,
    clip_id: Option<&str>,
    source_id: Option<&str>,
    source_asset_id: &str,
    source_timestamp_ms: u64,
    hook_text: &str,
    part_badge: Option<&str>,
    brand_kit: Option<&BrandKit>,
    variant_index: usize,
    aspect_ratio: &str,
    focal_rect: Option<&NormalizedRect>,
    facecam_rect: Option<&NormalizedRect>,
) -> ThumbnailDocument {
    let mut vars: HashMap<String, String> = HashMap::new();
    vars.insert("{HOOK}".to_string(), hook_text.to_string());
    vars.insert(
        "{PART}".to_string(),
        part_badge.unwrap_or("PART 1").to_string(),
    );

    let is_portrait = aspect_ratio.trim() != "16:9";
    let canvas = ThumbnailCanvas::for_aspect_ratio(aspect_ratio);
    let variety_mode = brand_kit
        .map(|b| b.mode.eq_ignore_ascii_case("variety"))
        .unwrap_or(false);

    let mut layers = Vec::with_capacity(tpl.layers.len() + 1);
    let mut source_layers = tpl.layers.clone();
    let has_facecam = source_layers
        .iter()
        .any(|l| l.layer_type == ThumbnailLayerType::FacecamCrop);
    if !has_facecam && facecam_rect.is_some() {
        let mut fc = ThumbnailLayer::base("facecam", ThumbnailLayerType::FacecamCrop);
        fc.source = Some("facecam_source".to_string());
        fc.crop_mode = Some("cover".to_string());
        fc.x = 0.62;
        fc.y = 0.06;
        fc.width = 0.34;
        fc.height = 0.68;
        fc.outline = true;
        fc.outline_color = Some(tpl.style.accent_color.clone());
        fc.outline_width = Some(0.008);
        fc.z_index = 2;
        source_layers.push(fc);
    }

    for mut layer in source_layers {
        if let Some(txt) = &layer.text {
            let mut resolved = txt.clone();
            for (k, v) in &vars {
                resolved = resolved.replace(k, v);
            }
            layer.text = Some(resolved);
        }

        // Apply smart crop focal point to background frame
        if layer.layer_type == ThumbnailLayerType::BackgroundFrame {
            layer.crop_rect = focal_rect.cloned();
            if variant_index % 3 == 1 {
                layer.contrast = 1.12;
                layer.saturation = 1.15;
            } else if variant_index % 3 == 2 {
                layer.contrast = 1.18;
                layer.brightness = -0.04;
            }
        }

        // Bind detected webcam ROI to FacecamCrop so real gamer face is preserved across 9:16 & 16:9
        if layer.layer_type == ThumbnailLayerType::FacecamCrop {
            layer.crop_rect = facecam_rect.cloned().or_else(|| {
                Some(NormalizedRect {
                    x: 0.02,
                    y: 0.58,
                    width: 0.28,
                    height: 0.38,
                })
            });
            layer.visible = true;
        }

        // Adapt composition for 9:16 Portrait Shorts vs 16:9 Landscape
        if is_portrait {
            match layer.layer_type {
                ThumbnailLayerType::FacecamCrop => {
                    if layer.id == "right_frame" {
                        layer.x = 0.0;
                        layer.y = 0.505;
                        layer.width = 1.0;
                        layer.height = 0.495;
                        layer.outline = false;
                    } else if variant_index % 2 == 0 {
                        // Top Camera Panel composition
                        layer.x = 0.08;
                        layer.y = 0.05;
                        layer.width = 0.84;
                        layer.height = 0.34;
                        layer.outline = true;
                        layer.outline_color = Some(tpl.style.accent_color.clone());
                        layer.outline_width = Some(0.008);
                    } else {
                        // Bottom-Right Floating Reaction Camera Panel
                        layer.x = 0.52;
                        layer.y = 0.54;
                        layer.width = 0.42;
                        layer.height = 0.28;
                        layer.outline = true;
                        layer.outline_color = Some("#FFFFFF".to_string());
                        layer.outline_width = Some(0.008);
                    }
                }
                ThumbnailLayerType::GameplayCrop => {
                    if layer.id == "left_frame" {
                        layer.x = 0.0;
                        layer.y = 0.0;
                        layer.width = 1.0;
                        layer.height = 0.495;
                        layer.outline = false;
                    }
                }
                ThumbnailLayerType::Shape => {
                    if layer.id == "divider" {
                        layer.x = 0.0;
                        layer.y = 0.495;
                        layer.width = 1.0;
                        layer.height = 0.008;
                    }
                }
                ThumbnailLayerType::GradientOverlay => {
                    // Alternate top vs bottom cinematic scrim for variety
                    if variant_index % 2 == 1 {
                        layer.x = 0.0;
                        layer.y = 0.0;
                        layer.width = 1.0;
                        layer.height = 0.42;
                    } else {
                        layer.x = 0.0;
                        layer.y = 0.56;
                        layer.width = 1.0;
                        layer.height = 0.44;
                    }
                }
                ThumbnailLayerType::Text => {
                    layer.x = 0.07;
                    layer.width = 0.86;
                    layer.height = 0.16;
                    layer.font_size = Some(0.056);
                    layer.align = Some("center".to_string());
                    layer.y = if variant_index % 2 == 1 { 0.13 } else { 0.69 };
                }
                ThumbnailLayerType::AccentText => {
                    layer.x = 0.24;
                    layer.width = 0.52;
                    layer.height = 0.06;
                    layer.font_size = Some(0.036);
                    layer.align = Some("center".to_string());
                    if layer.id == "left_label" {
                        layer.y = 0.40;
                    } else if layer.id == "right_label" {
                        layer.y = 0.86;
                    } else {
                        layer.y = if variant_index % 2 == 1 { 0.05 } else { 0.61 };
                    }
                }
                _ => {}
            }
        }

        // Apply BrandKit rules (Consistent vs Variety)
        if let Some(bk) = brand_kit {
            match layer.layer_type {
                ThumbnailLayerType::Text => {
                    layer.font_family = Some(bk.primary_font.clone());
                    if !variety_mode {
                        layer.color = Some(bk.primary_color.clone());
                    }
                    layer.outline_color = Some(bk.outline_color.clone());
                    layer.outline_width = Some(bk.outline_width);
                    layer.shadow_strength = Some(bk.shadow_strength);
                }
                ThumbnailLayerType::AccentText => {
                    layer.font_family = Some(bk.secondary_font.clone());
                    if !variety_mode {
                        layer.color = Some(bk.accent_color.clone());
                    }
                }
                ThumbnailLayerType::FacecamCrop => {
                    if !is_portrait && variety_mode && variant_index % 2 == 1 {
                        layer.x = (1.0 - layer.x - layer.width).clamp(0.02, 0.95);
                    }
                }
                _ => {}
            }
        }
        layers.push(layer);
    }

    // Also mirror text side in 16:9 landscape if facecam was flipped in variety mode
    if !is_portrait && variety_mode && variant_index % 2 == 1 {
        for layer in &mut layers {
            if matches!(
                layer.layer_type,
                ThumbnailLayerType::Text | ThumbnailLayerType::AccentText
            ) {
                layer.x = (1.0 - layer.x - layer.width).clamp(0.04, 0.92);
            }
        }
    }

    let mut style = tpl.style.clone();
    if let Some(bk) = brand_kit {
        if !variety_mode {
            style.accent_color = bk.accent_color.clone();
        }
        style.shadow_strength = bk.shadow_strength;
    }

    ThumbnailDocument {
        schema_version: THUMBNAIL_SCHEMA_VERSION,
        document_id: format!("thumbdoc_{}", Uuid::new_v4().simple()),
        project_id: project_id.to_string(),
        clip_id: clip_id.map(str::to_string),
        source_id: source_id.map(str::to_string),
        revision: 1,
        source_asset_id: source_asset_id.to_string(),
        source_timestamp_ms,
        canvas,
        layers,
        template_id: Some(tpl.id.clone()),
        template_version: Some(tpl.version),
        brand_kit_id: brand_kit.map(|b| b.id.clone()),
        style,
        similarity: None,
        is_active: false,
        user_edited: false,
        updated_at: Utc::now(),
    }
}

fn make_reaction_tpl(
    id: &str,
    name: &str,
    category: &str,
    pack: &str,
    desc: &str,
    accent: &str,
    text_color: &str,
    hook_placeholder: &str,
    badge: Option<&str>,
    face_right: bool,
) -> ThumbnailTemplate {
    let mut bg = ThumbnailLayer::base("bg", ThumbnailLayerType::BackgroundFrame);
    bg.source = Some("background_frame".to_string());
    bg.crop_mode = Some("cover".to_string());
    bg.z_index = 0;

    let mut grad = ThumbnailLayer::base("scrim", ThumbnailLayerType::GradientOverlay);
    grad.y = 0.50;
    grad.height = 0.50;
    grad.color = Some("#000000".to_string());
    grad.opacity = 0.65;
    grad.z_index = 1;

    let mut face = ThumbnailLayer::base("facecam", ThumbnailLayerType::FacecamCrop);
    face.source = Some("facecam_source".to_string());
    face.crop_mode = Some("cover".to_string());
    face.x = if face_right { 0.62 } else { 0.04 };
    face.y = 0.06;
    face.width = 0.34;
    face.height = 0.72;
    face.outline = false;
    face.shadow = false;
    face.z_index = 2;

    let mut headline = ThumbnailLayer::base("headline", ThumbnailLayerType::Text);
    headline.text = Some(hook_placeholder.to_string());
    headline.font_family = Some("Montserrat Black".to_string());
    headline.font_size = Some(0.11);
    headline.font_weight = Some("900".to_string());
    headline.color = Some(text_color.to_string());
    headline.uppercase = true;
    headline.outline = true;
    headline.outline_color = Some("#000000".to_string());
    headline.outline_width = Some(0.01);
    headline.shadow = true;
    headline.shadow_strength = Some(0.7);
    headline.x = if face_right { 0.05 } else { 0.42 };
    headline.y = 0.66;
    headline.width = 0.53;
    headline.height = 0.24;
    headline.align = Some(if face_right { "left" } else { "right" }.to_string());
    headline.z_index = 3;

    let mut layers = vec![bg, grad, face, headline];
    if let Some(b) = badge {
        let mut badge_layer = ThumbnailLayer::base("badge", ThumbnailLayerType::AccentText);
        badge_layer.text = Some(b.to_string());
        badge_layer.font_family = Some("Anton".to_string());
        badge_layer.font_size = Some(0.065);
        badge_layer.color = Some("#000000".to_string());
        badge_layer.bg_chip = true;
        badge_layer.bg_chip_color = Some(accent.to_string());
        badge_layer.uppercase = true;
        badge_layer.x = 0.05;
        badge_layer.y = 0.06;
        badge_layer.width = 0.22;
        badge_layer.height = 0.11;
        badge_layer.align = Some("center".to_string());
        badge_layer.z_index = 4;
        layers.push(badge_layer);
    }

    ThumbnailTemplate {
        id: id.to_string(),
        name: name.to_string(),
        category: category.to_string(),
        pack: pack.to_string(),
        description: desc.to_string(),
        version: THUMBNAIL_SCHEMA_VERSION,
        canvas: ThumbnailCanvas::default(),
        placeholders: HashMap::from([
            ("background_frame".into(), "gameplay".into()),
            ("facecam_source".into(), "facecam".into()),
            ("headline_text".into(), "{HOOK}".into()),
        ]),
        layers,
        style: ThumbnailStyle {
            accent_color: accent.to_string(),
            shadow_strength: 0.65,
            glow_strength: 0.0,
        },
    }
}

fn make_mystery_tpl(
    id: &str,
    name: &str,
    category: &str,
    pack: &str,
    desc: &str,
    accent: &str,
    hook_placeholder: &str,
    badge: Option<&str>,
) -> ThumbnailTemplate {
    let mut bg = ThumbnailLayer::base("bg", ThumbnailLayerType::BackgroundFrame);
    bg.source = Some("background_frame".to_string());
    bg.crop_mode = Some("cover".to_string());
    bg.contrast = 1.15;
    bg.brightness = -0.05;
    bg.z_index = 0;

    let mut glow = ThumbnailLayer::base("glow", ThumbnailLayerType::GlowOverlay);
    glow.color = Some(accent.to_string());
    glow.opacity = 0.35;
    glow.z_index = 1;

    let mut hbox = ThumbnailLayer::base("highlight", ThumbnailLayerType::HighlightBox);
    hbox.x = 0.52;
    hbox.y = 0.22;
    hbox.width = 0.32;
    hbox.height = 0.44;
    hbox.color = Some(accent.to_string());
    hbox.stroke_width = Some(0.006);
    hbox.shape_kind = Some("circle".to_string());
    hbox.visible = false;
    hbox.z_index = 2;

    let mut headline = ThumbnailLayer::base("headline", ThumbnailLayerType::Text);
    headline.text = Some(hook_placeholder.to_string());
    headline.font_family = Some("Poppins Black".to_string());
    headline.font_size = Some(0.11);
    headline.color = Some("#FFFFFF".to_string());
    headline.uppercase = true;
    headline.outline = true;
    headline.outline_color = Some("#000000".to_string());
    headline.outline_width = Some(0.01);
    headline.shadow = true;
    headline.x = 0.05;
    headline.y = 0.70;
    headline.width = 0.60;
    headline.height = 0.22;
    headline.align = Some("left".to_string());
    headline.z_index = 3;

    let mut layers = vec![bg, glow, hbox, headline];
    if let Some(b) = badge {
        let mut chip = ThumbnailLayer::base("badge", ThumbnailLayerType::AccentText);
        chip.text = Some(b.to_string());
        chip.font_family = Some("Montserrat ExtraBold".to_string());
        chip.font_size = Some(0.06);
        chip.color = Some("#FFFFFF".to_string());
        chip.bg_chip = true;
        chip.bg_chip_color = Some(accent.to_string());
        chip.x = 0.05;
        chip.y = 0.06;
        chip.width = 0.20;
        chip.height = 0.10;
        chip.align = Some("center".to_string());
        chip.z_index = 4;
        layers.push(chip);
    }

    ThumbnailTemplate {
        id: id.to_string(),
        name: name.to_string(),
        category: category.to_string(),
        pack: pack.to_string(),
        description: desc.to_string(),
        version: THUMBNAIL_SCHEMA_VERSION,
        canvas: ThumbnailCanvas::default(),
        placeholders: HashMap::from([("headline_text".into(), "{HOOK}".into())]),
        layers,
        style: ThumbnailStyle {
            accent_color: accent.to_string(),
            shadow_strength: 0.7,
            glow_strength: 0.5,
        },
    }
}

fn make_highlight_tpl(
    id: &str,
    name: &str,
    category: &str,
    pack: &str,
    desc: &str,
    accent: &str,
    hook_placeholder: &str,
    badge_text: &str,
) -> ThumbnailTemplate {
    let mut bg = ThumbnailLayer::base("bg", ThumbnailLayerType::BackgroundFrame);
    bg.source = Some("background_frame".to_string());
    bg.crop_mode = Some("cover".to_string());
    bg.z_index = 0;

    let mut hbox = ThumbnailLayer::base("highlight", ThumbnailLayerType::HighlightBox);
    hbox.x = 0.56;
    hbox.y = 0.25;
    hbox.width = 0.28;
    hbox.height = 0.36;
    hbox.color = Some(accent.to_string());
    hbox.stroke_width = Some(0.006);
    hbox.shape_kind = Some("rect".to_string());
    hbox.visible = false;
    hbox.z_index = 1;

    let mut arrow = ThumbnailLayer::base("arrow", ThumbnailLayerType::Arrow);
    arrow.x = 0.36;
    arrow.y = 0.32;
    arrow.width = 0.18;
    arrow.height = 0.14;
    arrow.color = Some("#EF4444".to_string());
    arrow.rotation = -12.0;
    arrow.visible = false;
    arrow.z_index = 2;

    let mut headline = ThumbnailLayer::base("headline", ThumbnailLayerType::Text);
    headline.text = Some(hook_placeholder.to_string());
    headline.font_family = Some("Montserrat Black".to_string());
    headline.font_size = Some(0.105);
    headline.color = Some("#FFFFFF".to_string());
    headline.uppercase = true;
    headline.outline = true;
    headline.outline_color = Some("#000000".to_string());
    headline.outline_width = Some(0.01);
    headline.x = 0.05;
    headline.y = 0.72;
    headline.width = 0.65;
    headline.height = 0.20;
    headline.align = Some("left".to_string());
    headline.z_index = 3;

    let mut badge = ThumbnailLayer::base("badge", ThumbnailLayerType::AccentText);
    badge.text = Some(badge_text.to_string());
    badge.font_family = Some("Anton".to_string());
    badge.font_size = Some(0.06);
    badge.color = Some("#000000".to_string());
    badge.bg_chip = true;
    badge.bg_chip_color = Some(accent.to_string());
    badge.x = 0.05;
    badge.y = 0.06;
    badge.width = 0.20;
    badge.height = 0.10;
    badge.align = Some("center".to_string());
    badge.z_index = 4;

    ThumbnailTemplate {
        id: id.to_string(),
        name: name.to_string(),
        category: category.to_string(),
        pack: pack.to_string(),
        description: desc.to_string(),
        version: THUMBNAIL_SCHEMA_VERSION,
        canvas: ThumbnailCanvas::default(),
        placeholders: HashMap::from([("headline_text".into(), "{HOOK}".into())]),
        layers: vec![bg, hbox, arrow, headline, badge],
        style: ThumbnailStyle {
            accent_color: accent.to_string(),
            shadow_strength: 0.6,
            glow_strength: 0.2,
        },
    }
}

fn make_story_tpl(
    id: &str,
    name: &str,
    category: &str,
    pack: &str,
    desc: &str,
    accent: &str,
    hook_placeholder: &str,
    badge: Option<&str>,
) -> ThumbnailTemplate {
    let mut bg = ThumbnailLayer::base("bg", ThumbnailLayerType::BackgroundFrame);
    bg.source = Some("background_frame".to_string());
    bg.crop_mode = Some("cover".to_string());
    bg.z_index = 0;

    let mut grad = ThumbnailLayer::base("scrim", ThumbnailLayerType::GradientOverlay);
    grad.y = 0.45;
    grad.height = 0.55;
    grad.color = Some("#0A0A0C".to_string());
    grad.opacity = 0.78;
    grad.z_index = 1;

    let mut headline = ThumbnailLayer::base("headline", ThumbnailLayerType::Text);
    headline.text = Some(hook_placeholder.to_string());
    headline.font_family = Some("Poppins ExtraBold".to_string());
    headline.font_size = Some(0.105);
    headline.color = Some("#FFFFFF".to_string());
    headline.uppercase = true;
    headline.outline = true;
    headline.outline_color = Some("#000000".to_string());
    headline.outline_width = Some(0.008);
    headline.shadow = true;
    headline.x = 0.06;
    headline.y = 0.70;
    headline.width = 0.88;
    headline.height = 0.22;
    headline.align = Some("center".to_string());
    headline.z_index = 2;

    let mut layers = vec![bg, grad, headline];
    if let Some(b) = badge {
        let mut chip = ThumbnailLayer::base("badge", ThumbnailLayerType::AccentText);
        chip.text = Some(b.to_string());
        chip.font_family = Some("Montserrat Bold".to_string());
        chip.font_size = Some(0.055);
        chip.color = Some("#FFFFFF".to_string());
        chip.bg_chip = true;
        chip.bg_chip_color = Some(accent.to_string());
        chip.x = 0.38;
        chip.y = 0.56;
        chip.width = 0.24;
        chip.height = 0.09;
        chip.align = Some("center".to_string());
        chip.z_index = 3;
        layers.push(chip);
    }

    ThumbnailTemplate {
        id: id.to_string(),
        name: name.to_string(),
        category: category.to_string(),
        pack: pack.to_string(),
        description: desc.to_string(),
        version: THUMBNAIL_SCHEMA_VERSION,
        canvas: ThumbnailCanvas::default(),
        placeholders: HashMap::from([("headline_text".into(), "{HOOK}".into())]),
        layers,
        style: ThumbnailStyle {
            accent_color: accent.to_string(),
            shadow_strength: 0.7,
            glow_strength: 0.0,
        },
    }
}

fn make_split_tpl(
    id: &str,
    name: &str,
    category: &str,
    pack: &str,
    desc: &str,
    accent: &str,
    left_label: &str,
    right_label: &str,
) -> ThumbnailTemplate {
    let mut left_bg = ThumbnailLayer::base("left_frame", ThumbnailLayerType::GameplayCrop);
    left_bg.source = Some("background_frame".to_string());
    left_bg.crop_mode = Some("cover".to_string());
    left_bg.x = 0.0;
    left_bg.y = 0.0;
    left_bg.width = 0.495;
    left_bg.height = 1.0;
    left_bg.saturation = 0.55;
    left_bg.z_index = 0;

    let mut right_bg = ThumbnailLayer::base("right_frame", ThumbnailLayerType::FacecamCrop);
    right_bg.source = Some("background_frame".to_string());
    right_bg.crop_mode = Some("cover".to_string());
    right_bg.x = 0.505;
    right_bg.y = 0.0;
    right_bg.width = 0.495;
    right_bg.height = 1.0;
    right_bg.contrast = 1.15;
    right_bg.z_index = 0;

    let mut divider = ThumbnailLayer::base("divider", ThumbnailLayerType::Shape);
    divider.x = 0.495;
    divider.y = 0.0;
    divider.width = 0.01;
    divider.height = 1.0;
    divider.color = Some("#FFFFFF".to_string());
    divider.shape_kind = Some("rect".to_string());
    divider.z_index = 2;

    let mut l_lbl = ThumbnailLayer::base("left_label", ThumbnailLayerType::AccentText);
    l_lbl.text = Some(left_label.to_string());
    l_lbl.font_family = Some("Montserrat Black".to_string());
    l_lbl.font_size = Some(0.075);
    l_lbl.color = Some("#FFFFFF".to_string());
    l_lbl.bg_chip = true;
    l_lbl.bg_chip_color = Some("#18181B".to_string());
    l_lbl.x = 0.06;
    l_lbl.y = 0.76;
    l_lbl.width = 0.36;
    l_lbl.height = 0.14;
    l_lbl.align = Some("center".to_string());
    l_lbl.z_index = 3;

    let mut r_lbl = ThumbnailLayer::base("right_label", ThumbnailLayerType::AccentText);
    r_lbl.text = Some(right_label.to_string());
    r_lbl.font_family = Some("Montserrat Black".to_string());
    r_lbl.font_size = Some(0.075);
    r_lbl.color = Some("#000000".to_string());
    r_lbl.bg_chip = true;
    r_lbl.bg_chip_color = Some(accent.to_string());
    r_lbl.x = 0.58;
    r_lbl.y = 0.76;
    r_lbl.width = 0.36;
    r_lbl.height = 0.14;
    r_lbl.align = Some("center".to_string());
    r_lbl.z_index = 3;

    ThumbnailTemplate {
        id: id.to_string(),
        name: name.to_string(),
        category: category.to_string(),
        pack: pack.to_string(),
        description: desc.to_string(),
        version: THUMBNAIL_SCHEMA_VERSION,
        canvas: ThumbnailCanvas::default(),
        placeholders: HashMap::from([("headline_text".into(), "{HOOK}".into())]),
        layers: vec![left_bg, right_bg, divider, l_lbl, r_lbl],
        style: ThumbnailStyle {
            accent_color: accent.to_string(),
            shadow_strength: 0.6,
            glow_strength: 0.0,
        },
    }
}

fn make_podcast_tpl(
    id: &str,
    name: &str,
    category: &str,
    pack: &str,
    desc: &str,
    accent: &str,
    hook_placeholder: &str,
    badge: Option<&str>,
) -> ThumbnailTemplate {
    let mut bg = ThumbnailLayer::base("bg", ThumbnailLayerType::BackgroundFrame);
    bg.source = Some("background_frame".to_string());
    bg.crop_mode = Some("cover".to_string());
    bg.z_index = 0;

    let mut scrim = ThumbnailLayer::base("scrim", ThumbnailLayerType::GradientOverlay);
    scrim.x = 0.0;
    scrim.y = 0.0;
    scrim.width = 0.62;
    scrim.height = 1.0;
    scrim.color = Some("#09090B".to_string());
    scrim.opacity = 0.80;
    scrim.z_index = 1;

    let mut headline = ThumbnailLayer::base("headline", ThumbnailLayerType::Text);
    headline.text = Some(hook_placeholder.to_string());
    headline.font_family = Some("Poppins ExtraBold".to_string());
    headline.font_size = Some(0.095);
    headline.color = Some("#FFFFFF".to_string());
    headline.shadow = true;
    headline.x = 0.06;
    headline.y = 0.28;
    headline.width = 0.50;
    headline.height = 0.45;
    headline.align = Some("left".to_string());
    headline.z_index = 2;

    let mut layers = vec![bg, scrim, headline];
    if let Some(b) = badge {
        let mut chip = ThumbnailLayer::base("badge", ThumbnailLayerType::AccentText);
        chip.text = Some(b.to_string());
        chip.font_family = Some("Montserrat Black".to_string());
        chip.font_size = Some(0.055);
        chip.color = Some("#000000".to_string());
        chip.bg_chip = true;
        chip.bg_chip_color = Some(accent.to_string());
        chip.x = 0.06;
        chip.y = 0.12;
        chip.width = 0.20;
        chip.height = 0.10;
        chip.align = Some("center".to_string());
        chip.z_index = 3;
        layers.push(chip);
    }

    ThumbnailTemplate {
        id: id.to_string(),
        name: name.to_string(),
        category: category.to_string(),
        pack: pack.to_string(),
        description: desc.to_string(),
        version: THUMBNAIL_SCHEMA_VERSION,
        canvas: ThumbnailCanvas::default(),
        placeholders: HashMap::from([("headline_text".into(), "{HOOK}".into())]),
        layers,
        style: ThumbnailStyle {
            accent_color: accent.to_string(),
            shadow_strength: 0.55,
            glow_strength: 0.0,
        },
    }
}

fn make_clean_tpl(
    id: &str,
    name: &str,
    category: &str,
    pack: &str,
    desc: &str,
    accent: &str,
    hook_placeholder: &str,
    badge: Option<&str>,
) -> ThumbnailTemplate {
    let mut bg = ThumbnailLayer::base("bg", ThumbnailLayerType::BackgroundFrame);
    bg.source = Some("background_frame".to_string());
    bg.crop_mode = Some("cover".to_string());
    bg.z_index = 0;

    let mut grad = ThumbnailLayer::base("scrim", ThumbnailLayerType::GradientOverlay);
    grad.y = 0.62;
    grad.height = 0.38;
    grad.color = Some("#000000".to_string());
    grad.opacity = 0.62;
    grad.z_index = 1;

    let mut headline = ThumbnailLayer::base("headline", ThumbnailLayerType::Text);
    headline.text = Some(hook_placeholder.to_string());
    headline.font_family = Some("Montserrat ExtraBold".to_string());
    headline.font_size = Some(0.09);
    headline.color = Some("#FFFFFF".to_string());
    headline.shadow = true;
    headline.x = 0.06;
    headline.y = 0.72;
    headline.width = 0.88;
    headline.height = 0.18;
    headline.align = Some("left".to_string());
    headline.z_index = 2;

    let mut layers = vec![bg, grad, headline];
    if let Some(b) = badge {
        let mut chip = ThumbnailLayer::base("badge", ThumbnailLayerType::AccentText);
        chip.text = Some(b.to_string());
        chip.font_family = Some("Poppins SemiBold".to_string());
        chip.font_size = Some(0.05);
        chip.color = Some("#FFFFFF".to_string());
        chip.bg_chip = true;
        chip.bg_chip_color = Some(accent.to_string());
        chip.x = 0.06;
        chip.y = 0.07;
        chip.width = 0.18;
        chip.height = 0.09;
        chip.align = Some("center".to_string());
        chip.z_index = 3;
        layers.push(chip);
    }

    ThumbnailTemplate {
        id: id.to_string(),
        name: name.to_string(),
        category: category.to_string(),
        pack: pack.to_string(),
        description: desc.to_string(),
        version: THUMBNAIL_SCHEMA_VERSION,
        canvas: ThumbnailCanvas::default(),
        placeholders: HashMap::from([("headline_text".into(), "{HOOK}".into())]),
        layers,
        style: ThumbnailStyle {
            accent_color: accent.to_string(),
            shadow_strength: 0.45,
            glow_strength: 0.0,
        },
    }
}
