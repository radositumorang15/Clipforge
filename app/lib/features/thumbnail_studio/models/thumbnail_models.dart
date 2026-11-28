import 'package:flutter/foundation.dart';

@immutable
class ThumbnailCanvas {
  const ThumbnailCanvas({
    this.aspectRatio = '16:9',
    this.width = 1280,
    this.height = 720,
    this.safePadding = 0.04,
  });

  final String aspectRatio;
  final int width;
  final int height;
  final double safePadding;

  factory ThumbnailCanvas.fromJson(Map<String, dynamic> json) => ThumbnailCanvas(
        aspectRatio: json['aspect_ratio'] as String? ?? '16:9',
        width: (json['width'] as num?)?.toInt() ?? 1280,
        height: (json['height'] as num?)?.toInt() ?? 720,
        safePadding: (json['safe_padding'] as num?)?.toDouble() ?? 0.04,
      );

  Map<String, dynamic> toJson() => {
        'aspect_ratio': aspectRatio,
        'width': width,
        'height': height,
        'safe_padding': safePadding,
      };
}

enum ThumbnailLayerType {
  backgroundFrame('background_frame', 'Background'),
  facecamCrop('facecam_crop', 'Facecam'),
  gameplayCrop('gameplay_crop', 'Gameplay'),
  foregroundCutout('foreground_cutout', 'Cutout'),
  text('text', 'Headline'),
  accentText('accent_text', 'Badge / Accent'),
  shape('shape', 'Shape'),
  arrow('arrow', 'Arrow'),
  highlightBox('highlight_box', 'Highlight'),
  gradientOverlay('gradient_overlay', 'Gradient'),
  glowOverlay('glow_overlay', 'Glow'),
  logoBadge('logo_badge', 'Logo');

  const ThumbnailLayerType(this.wire, this.label);
  final String wire;
  final String label;

  static ThumbnailLayerType fromWire(String? raw) =>
      ThumbnailLayerType.values.firstWhere(
        (e) => e.wire == raw,
        orElse: () => ThumbnailLayerType.shape,
      );

  bool get isTextLike =>
      this == ThumbnailLayerType.text || this == ThumbnailLayerType.accentText;
}

@immutable
class NormalizedRect {
  const NormalizedRect({
    this.x = 0.0,
    this.y = 0.0,
    this.width = 0.28,
    this.height = 0.38,
  });

  final double x;
  final double y;
  final double width;
  final double height;

  NormalizedRect copyWith({
    double? x,
    double? y,
    double? width,
    double? height,
  }) =>
      NormalizedRect(
        x: x ?? this.x,
        y: y ?? this.y,
        width: width ?? this.width,
        height: height ?? this.height,
      );

  factory NormalizedRect.fromJson(Map<String, dynamic> json) => NormalizedRect(
        x: (json['x'] as num?)?.toDouble() ?? 0.0,
        y: (json['y'] as num?)?.toDouble() ?? 0.0,
        width: (json['width'] as num?)?.toDouble() ?? 0.28,
        height: (json['height'] as num?)?.toDouble() ?? 0.38,
      );

  Map<String, dynamic> toJson() => {
        'x': x,
        'y': y,
        'width': width,
        'height': height,
      };
}

@immutable
class ThumbnailLayer {
  const ThumbnailLayer({
    required this.id,
    required this.type,
    this.name,
    this.source,
    this.cropMode,
    this.cropRect,
    this.x = 0.0,
    this.y = 0.0,
    this.width = 1.0,
    this.height = 1.0,
    this.zIndex = 0,
    this.rotation = 0.0,
    this.opacity = 1.0,
    this.flipH = false,
    this.flipV = false,
    this.text,
    this.fontFamily,
    this.fontSize,
    this.fontWeight,
    this.color,
    this.align,
    this.uppercase = false,
    this.outline = false,
    this.outlineColor,
    this.outlineWidth,
    this.shadow = false,
    this.shadowColor,
    this.shadowStrength,
    this.glow = false,
    this.glowColor,
    this.glowStrength,
    this.blur = 0.0,
    this.brightness = 0.0,
    this.contrast = 1.0,
    this.saturation = 1.0,
    this.bgChip = false,
    this.bgChipColor,
    this.lineSpacing = 1.15,
    this.letterSpacing = 0.0,
    this.maxLineWidth,
    this.autoWrap = true,
    this.shapeKind,
    this.strokeWidth,
    this.locked = false,
    this.visible = true,
  });

  final String id;
  final ThumbnailLayerType type;
  final String? name;
  final String? source;
  final String? cropMode;
  final NormalizedRect? cropRect;
  final double x;
  final double y;
  final double width;
  final double height;
  final int zIndex;
  final double rotation;
  final double opacity;
  final bool flipH;
  final bool flipV;
  final String? text;
  final String? fontFamily;
  final double? fontSize;
  final String? fontWeight;
  final String? color;
  final String? align;
  final bool uppercase;
  final bool outline;
  final String? outlineColor;
  final double? outlineWidth;
  final bool shadow;
  final String? shadowColor;
  final double? shadowStrength;
  final bool glow;
  final String? glowColor;
  final double? glowStrength;
  final double blur;
  final double brightness;
  final double contrast;
  final double saturation;
  final bool bgChip;
  final String? bgChipColor;
  final double lineSpacing;
  final double letterSpacing;
  final double? maxLineWidth;
  final bool autoWrap;
  final String? shapeKind;
  final double? strokeWidth;
  final bool locked;
  final bool visible;

  ThumbnailLayer copyWith({
    String? id,
    ThumbnailLayerType? type,
    String? name,
    String? source,
    String? cropMode,
    NormalizedRect? cropRect,
    double? x,
    double? y,
    double? width,
    double? height,
    int? zIndex,
    double? rotation,
    double? opacity,
    bool? flipH,
    bool? flipV,
    String? text,
    String? fontFamily,
    double? fontSize,
    String? fontWeight,
    String? color,
    String? align,
    bool? uppercase,
    bool? outline,
    String? outlineColor,
    double? outlineWidth,
    bool? shadow,
    String? shadowColor,
    double? shadowStrength,
    bool? glow,
    String? glowColor,
    double? glowStrength,
    double? blur,
    double? brightness,
    double? contrast,
    double? saturation,
    bool? bgChip,
    String? bgChipColor,
    double? lineSpacing,
    double? letterSpacing,
    double? maxLineWidth,
    bool? autoWrap,
    String? shapeKind,
    double? strokeWidth,
    bool? locked,
    bool? visible,
  }) =>
      ThumbnailLayer(
        id: id ?? this.id,
        type: type ?? this.type,
        name: name ?? this.name,
        source: source ?? this.source,
        cropMode: cropMode ?? this.cropMode,
        cropRect: cropRect ?? this.cropRect,
        x: x ?? this.x,
        y: y ?? this.y,
        width: width ?? this.width,
        height: height ?? this.height,
        zIndex: zIndex ?? this.zIndex,
        rotation: rotation ?? this.rotation,
        opacity: opacity ?? this.opacity,
        flipH: flipH ?? this.flipH,
        flipV: flipV ?? this.flipV,
        text: text ?? this.text,
        fontFamily: fontFamily ?? this.fontFamily,
        fontSize: fontSize ?? this.fontSize,
        fontWeight: fontWeight ?? this.fontWeight,
        color: color ?? this.color,
        align: align ?? this.align,
        uppercase: uppercase ?? this.uppercase,
        outline: outline ?? this.outline,
        outlineColor: outlineColor ?? this.outlineColor,
        outlineWidth: outlineWidth ?? this.outlineWidth,
        shadow: shadow ?? this.shadow,
        shadowColor: shadowColor ?? this.shadowColor,
        shadowStrength: shadowStrength ?? this.shadowStrength,
        glow: glow ?? this.glow,
        glowColor: glowColor ?? this.glowColor,
        glowStrength: glowStrength ?? this.glowStrength,
        blur: blur ?? this.blur,
        brightness: brightness ?? this.brightness,
        contrast: contrast ?? this.contrast,
        saturation: saturation ?? this.saturation,
        bgChip: bgChip ?? this.bgChip,
        bgChipColor: bgChipColor ?? this.bgChipColor,
        lineSpacing: lineSpacing ?? this.lineSpacing,
        letterSpacing: letterSpacing ?? this.letterSpacing,
        maxLineWidth: maxLineWidth ?? this.maxLineWidth,
        autoWrap: autoWrap ?? this.autoWrap,
        shapeKind: shapeKind ?? this.shapeKind,
        strokeWidth: strokeWidth ?? this.strokeWidth,
        locked: locked ?? this.locked,
        visible: visible ?? this.visible,
      );

  factory ThumbnailLayer.fromJson(Map<String, dynamic> json) => ThumbnailLayer(
        id: json['id'] as String? ?? 'layer',
        type: ThumbnailLayerType.fromWire(json['type'] as String?),
        name: json['name'] as String?,
        source: json['source'] as String?,
        cropMode: json['crop_mode'] as String?,
        cropRect: json['crop_rect'] is Map<String, dynamic>
            ? NormalizedRect.fromJson(json['crop_rect'] as Map<String, dynamic>)
            : null,
        x: (json['x'] as num?)?.toDouble() ?? 0.0,
        y: (json['y'] as num?)?.toDouble() ?? 0.0,
        width: (json['width'] as num?)?.toDouble() ?? 1.0,
        height: (json['height'] as num?)?.toDouble() ?? 1.0,
        zIndex: (json['z_index'] as num?)?.toInt() ?? 0,
        rotation: (json['rotation'] as num?)?.toDouble() ?? 0.0,
        opacity: (json['opacity'] as num?)?.toDouble() ?? 1.0,
        flipH: json['flip_h'] as bool? ?? false,
        flipV: json['flip_v'] as bool? ?? false,
        text: json['text'] as String?,
        fontFamily: json['font_family'] as String?,
        fontSize: (json['font_size'] as num?)?.toDouble(),
        fontWeight: json['font_weight'] as String?,
        color: json['color'] as String?,
        align: json['align'] as String?,
        uppercase: json['uppercase'] as bool? ?? false,
        outline: json['outline'] as bool? ?? false,
        outlineColor: json['outline_color'] as String?,
        outlineWidth: (json['outline_width'] as num?)?.toDouble(),
        shadow: json['shadow'] as bool? ?? false,
        shadowColor: json['shadow_color'] as String?,
        shadowStrength: (json['shadow_strength'] as num?)?.toDouble(),
        glow: json['glow'] as bool? ?? false,
        glowColor: json['glow_color'] as String?,
        glowStrength: (json['glow_strength'] as num?)?.toDouble(),
        blur: (json['blur'] as num?)?.toDouble() ?? 0.0,
        brightness: (json['brightness'] as num?)?.toDouble() ?? 0.0,
        contrast: (json['contrast'] as num?)?.toDouble() ?? 1.0,
        saturation: (json['saturation'] as num?)?.toDouble() ?? 1.0,
        bgChip: json['bg_chip'] as bool? ?? false,
        bgChipColor: json['bg_chip_color'] as String?,
        lineSpacing: (json['line_spacing'] as num?)?.toDouble() ?? 1.15,
        letterSpacing: (json['letter_spacing'] as num?)?.toDouble() ?? 0.0,
        maxLineWidth: (json['max_line_width'] as num?)?.toDouble(),
        autoWrap: json['auto_wrap'] as bool? ?? true,
        shapeKind: json['shape_kind'] as String?,
        strokeWidth: (json['stroke_width'] as num?)?.toDouble(),
        locked: json['locked'] as bool? ?? false,
        visible: json['visible'] as bool? ?? true,
      );

  Map<String, dynamic> toJson() => {
        'id': id,
        'type': type.wire,
        if (name != null) 'name': name,
        if (source != null) 'source': source,
        if (cropMode != null) 'crop_mode': cropMode,
        if (cropRect != null) 'crop_rect': cropRect!.toJson(),
        'x': x,
        'y': y,
        'width': width,
        'height': height,
        'z_index': zIndex,
        'rotation': rotation,
        'opacity': opacity,
        'flip_h': flipH,
        'flip_v': flipV,
        if (text != null) 'text': text,
        if (fontFamily != null) 'font_family': fontFamily,
        if (fontSize != null) 'font_size': fontSize,
        if (fontWeight != null) 'font_weight': fontWeight,
        if (color != null) 'color': color,
        if (align != null) 'align': align,
        'uppercase': uppercase,
        'outline': outline,
        if (outlineColor != null) 'outline_color': outlineColor,
        if (outlineWidth != null) 'outline_width': outlineWidth,
        'shadow': shadow,
        if (shadowColor != null) 'shadow_color': shadowColor,
        if (shadowStrength != null) 'shadow_strength': shadowStrength,
        'glow': glow,
        if (glowColor != null) 'glow_color': glowColor,
        if (glowStrength != null) 'glow_strength': glowStrength,
        'blur': blur,
        'brightness': brightness,
        'contrast': contrast,
        'saturation': saturation,
        'bg_chip': bgChip,
        if (bgChipColor != null) 'bg_chip_color': bgChipColor,
        'line_spacing': lineSpacing,
        'letter_spacing': letterSpacing,
        if (maxLineWidth != null) 'max_line_width': maxLineWidth,
        'auto_wrap': autoWrap,
        if (shapeKind != null) 'shape_kind': shapeKind,
        if (strokeWidth != null) 'stroke_width': strokeWidth,
        'locked': locked,
        'visible': visible,
      };
}

@immutable
class ThumbnailStyle {
  const ThumbnailStyle({
    this.accentColor = '#FFD400',
    this.shadowStrength = 0.6,
    this.glowStrength = 0.0,
  });

  final String accentColor;
  final double shadowStrength;
  final double glowStrength;

  factory ThumbnailStyle.fromJson(Map<String, dynamic> json) => ThumbnailStyle(
        accentColor: json['accent_color'] as String? ?? '#FFD400',
        shadowStrength: (json['shadow_strength'] as num?)?.toDouble() ?? 0.6,
        glowStrength: (json['glow_strength'] as num?)?.toDouble() ?? 0.0,
      );

  Map<String, dynamic> toJson() => {
        'accent_color': accentColor,
        'shadow_strength': shadowStrength,
        'glow_strength': glowStrength,
      };
}

@immutable
class SimilarityReport {
  const SimilarityReport({
    this.score = 0,
    this.severity = 'low',
    this.reasons = const [],
    this.suggestions = const [],
    this.comparedCount = 0,
  });

  final int score;
  final String severity;
  final List<String> reasons;
  final List<String> suggestions;
  final int comparedCount;

  bool get isWarning => severity == 'high' || severity == 'very_high';

  factory SimilarityReport.fromJson(Map<String, dynamic> json) =>
      SimilarityReport(
        score: (json['score'] as num?)?.toInt() ?? 0,
        severity: json['severity'] as String? ?? 'low',
        reasons: (json['reasons'] as List<dynamic>? ?? [])
            .map((e) => e.toString())
            .toList(),
        suggestions: (json['suggestions'] as List<dynamic>? ?? [])
            .map((e) => e.toString())
            .toList(),
        comparedCount: (json['compared_count'] as num?)?.toInt() ?? 0,
      );

  Map<String, dynamic> toJson() => {
        'score': score,
        'severity': severity,
        'reasons': reasons,
        'suggestions': suggestions,
        'compared_count': comparedCount,
      };
}

@immutable
class ThumbnailDocument {
  const ThumbnailDocument({
    this.schemaVersion = 1,
    required this.documentId,
    required this.projectId,
    this.clipId,
    this.sourceId,
    this.revision = 1,
    required this.sourceAssetId,
    this.sourceTimestampMs = 0,
    this.canvas = const ThumbnailCanvas(),
    required this.layers,
    this.templateId,
    this.templateVersion,
    this.brandKitId,
    this.style = const ThumbnailStyle(),
    this.similarity,
    this.isActive = false,
    this.userEdited = false,
    required this.updatedAt,
  });

  final int schemaVersion;
  final String documentId;
  final String projectId;
  final String? clipId;
  final String? sourceId;
  final int revision;
  final String sourceAssetId;
  final int sourceTimestampMs;
  final ThumbnailCanvas canvas;
  final List<ThumbnailLayer> layers;
  final String? templateId;
  final int? templateVersion;
  final String? brandKitId;
  final ThumbnailStyle style;
  final SimilarityReport? similarity;
  final bool isActive;
  final bool userEdited;
  final String updatedAt;

  ThumbnailDocument copyWith({
    int? revision,
    String? sourceAssetId,
    int? sourceTimestampMs,
    ThumbnailCanvas? canvas,
    List<ThumbnailLayer>? layers,
    String? templateId,
    String? brandKitId,
    ThumbnailStyle? style,
    SimilarityReport? similarity,
    bool? isActive,
    bool? userEdited,
    String? updatedAt,
  }) =>
      ThumbnailDocument(
        schemaVersion: schemaVersion,
        documentId: documentId,
        projectId: projectId,
        clipId: clipId,
        sourceId: sourceId,
        revision: revision ?? this.revision,
        sourceAssetId: sourceAssetId ?? this.sourceAssetId,
        sourceTimestampMs: sourceTimestampMs ?? this.sourceTimestampMs,
        canvas: canvas ?? this.canvas,
        layers: layers ?? this.layers,
        templateId: templateId ?? this.templateId,
        templateVersion: templateVersion,
        brandKitId: brandKitId ?? this.brandKitId,
        style: style ?? this.style,
        similarity: similarity ?? this.similarity,
        isActive: isActive ?? this.isActive,
        userEdited: userEdited ?? this.userEdited,
        updatedAt: updatedAt ?? this.updatedAt,
      );

  factory ThumbnailDocument.fromJson(Map<String, dynamic> json) =>
      ThumbnailDocument(
        schemaVersion: (json['schema_version'] as num?)?.toInt() ?? 1,
        documentId: json['document_id'] as String? ?? '',
        projectId: json['project_id'] as String? ?? '',
        clipId: json['clip_id'] as String?,
        sourceId: json['source_id'] as String?,
        revision: (json['revision'] as num?)?.toInt() ?? 1,
        sourceAssetId: json['source_asset_id'] as String? ?? '',
        sourceTimestampMs: (json['source_timestamp_ms'] as num?)?.toInt() ?? 0,
        canvas: json['canvas'] is Map<String, dynamic>
            ? ThumbnailCanvas.fromJson(json['canvas'] as Map<String, dynamic>)
            : const ThumbnailCanvas(),
        layers: (json['layers'] as List<dynamic>? ?? [])
            .whereType<Map<String, dynamic>>()
            .map(ThumbnailLayer.fromJson)
            .toList(),
        templateId: json['template_id'] as String?,
        templateVersion: (json['template_version'] as num?)?.toInt(),
        brandKitId: json['brand_kit_id'] as String?,
        style: json['style'] is Map<String, dynamic>
            ? ThumbnailStyle.fromJson(json['style'] as Map<String, dynamic>)
            : const ThumbnailStyle(),
        similarity: json['similarity'] is Map<String, dynamic>
            ? SimilarityReport.fromJson(
                json['similarity'] as Map<String, dynamic>)
            : null,
        isActive: json['is_active'] as bool? ?? false,
        userEdited: json['user_edited'] as bool? ?? false,
        updatedAt: json['updated_at'] as String? ?? '',
      );

  Map<String, dynamic> toJson() => {
        'schema_version': schemaVersion,
        'document_id': documentId,
        'project_id': projectId,
        if (clipId != null) 'clip_id': clipId,
        if (sourceId != null) 'source_id': sourceId,
        'revision': revision,
        'source_asset_id': sourceAssetId,
        'source_timestamp_ms': sourceTimestampMs,
        'canvas': canvas.toJson(),
        'layers': layers.map((l) => l.toJson()).toList(),
        if (templateId != null) 'template_id': templateId,
        if (templateVersion != null) 'template_version': templateVersion,
        if (brandKitId != null) 'brand_kit_id': brandKitId,
        'style': style.toJson(),
        if (similarity != null) 'similarity': similarity!.toJson(),
        'is_active': isActive,
        'user_edited': userEdited,
        'updated_at': updatedAt,
      };
}

@immutable
class ThumbnailTemplate {
  const ThumbnailTemplate({
    required this.id,
    required this.name,
    required this.category,
    required this.pack,
    required this.description,
    this.version = 1,
    this.canvas = const ThumbnailCanvas(),
    required this.layers,
    this.style = const ThumbnailStyle(),
  });

  final String id;
  final String name;
  final String category;
  final String pack;
  final String description;
  final int version;
  final ThumbnailCanvas canvas;
  final List<ThumbnailLayer> layers;
  final ThumbnailStyle style;

  factory ThumbnailTemplate.fromJson(Map<String, dynamic> json) =>
      ThumbnailTemplate(
        id: json['id'] as String? ?? '',
        name: json['name'] as String? ?? '',
        category: json['category'] as String? ?? 'gaming',
        pack: json['pack'] as String? ?? 'gaming_viral',
        description: json['description'] as String? ?? '',
        version: (json['version'] as num?)?.toInt() ?? 1,
        canvas: json['canvas'] is Map<String, dynamic>
            ? ThumbnailCanvas.fromJson(json['canvas'] as Map<String, dynamic>)
            : const ThumbnailCanvas(),
        layers: (json['layers'] as List<dynamic>? ?? [])
            .whereType<Map<String, dynamic>>()
            .map(ThumbnailLayer.fromJson)
            .toList(),
        style: json['style'] is Map<String, dynamic>
            ? ThumbnailStyle.fromJson(json['style'] as Map<String, dynamic>)
            : const ThumbnailStyle(),
      );

  Map<String, dynamic> toJson() => {
        'id': id,
        'name': name,
        'category': category,
        'pack': pack,
        'description': description,
        'version': version,
        'canvas': canvas.toJson(),
        'layers': layers.map((l) => l.toJson()).toList(),
        'style': style.toJson(),
      };
}

@immutable
class BrandKit {
  const BrandKit({
    this.id = 'default',
    this.name = 'Default Brand Kit',
    this.mode = 'consistent',
    this.primaryFont = 'Montserrat Black',
    this.secondaryFont = 'Poppins ExtraBold',
    this.primaryColor = '#FFFFFF',
    this.accentColor = '#FFD400',
    this.outlineColor = '#000000',
    this.outlineWidth = 0.008,
    this.shadowStrength = 0.65,
  });

  final String id;
  final String name;
  final String mode;
  final String primaryFont;
  final String secondaryFont;
  final String primaryColor;
  final String accentColor;
  final String outlineColor;
  final double outlineWidth;
  final double shadowStrength;

  factory BrandKit.fromJson(Map<String, dynamic> json) => BrandKit(
        id: json['id'] as String? ?? 'default',
        name: json['name'] as String? ?? 'Default Brand Kit',
        mode: json['mode'] as String? ?? 'consistent',
        primaryFont: json['primary_font'] as String? ?? 'Montserrat Black',
        secondaryFont: json['secondary_font'] as String? ?? 'Poppins ExtraBold',
        primaryColor: json['primary_color'] as String? ?? '#FFFFFF',
        accentColor: json['accent_color'] as String? ?? '#FFD400',
        outlineColor: json['outline_color'] as String? ?? '#000000',
        outlineWidth: (json['outline_width'] as num?)?.toDouble() ?? 0.008,
        shadowStrength: (json['shadow_strength'] as num?)?.toDouble() ?? 0.65,
      );

  Map<String, dynamic> toJson() => {
        'id': id,
        'name': name,
        'mode': mode,
        'primary_font': primaryFont,
        'secondary_font': secondaryFont,
        'primary_color': primaryColor,
        'accent_color': accentColor,
        'outline_color': outlineColor,
        'outline_width': outlineWidth,
        'shadow_strength': shadowStrength,
      };
}

@immutable
class CandidateFrame {
  const CandidateFrame({
    required this.frameId,
    required this.timestampMs,
    required this.previewUrl,
    this.totalScore = 0.0,
    this.faceScore = 0.0,
    this.readabilityScore = 0.0,
  });

  final String frameId;
  final int timestampMs;
  final String previewUrl;
  final double totalScore;
  final double faceScore;
  final double readabilityScore;

  factory CandidateFrame.fromJson(Map<String, dynamic> json) => CandidateFrame(
        frameId: json['frame_id'] as String? ?? '',
        timestampMs: (json['timestamp_ms'] as num?)?.toInt() ?? 0,
        previewUrl: json['preview_url'] as String? ?? '',
        totalScore: (json['total_score'] as num?)?.toDouble() ?? 0.0,
        faceScore: (json['face_score'] as num?)?.toDouble() ?? 0.0,
        readabilityScore: (json['readability_score'] as num?)?.toDouble() ?? 0.0,
      );
}

@immutable
class ThumbnailVariant {
  const ThumbnailVariant({
    required this.variantId,
    required this.document,
    required this.previewUrl,
    required this.templateId,
    required this.templateName,
    required this.category,
    required this.pack,
    required this.hookText,
    required this.sourceTimestampMs,
    required this.variationScore,
    required this.similarity,
  });

  final String variantId;
  final ThumbnailDocument document;
  final String previewUrl;
  final String templateId;
  final String templateName;
  final String category;
  final String pack;
  final String hookText;
  final int sourceTimestampMs;
  final double variationScore;
  final SimilarityReport similarity;

  factory ThumbnailVariant.fromJson(Map<String, dynamic> json) =>
      ThumbnailVariant(
        variantId: json['variant_id'] as String? ?? '',
        document: ThumbnailDocument.fromJson(
            json['document'] as Map<String, dynamic>),
        previewUrl: json['preview_url'] as String? ?? '',
        templateId: json['template_id'] as String? ?? '',
        templateName: json['template_name'] as String? ?? '',
        category: json['category'] as String? ?? '',
        pack: json['pack'] as String? ?? '',
        hookText: json['hook_text'] as String? ?? '',
        sourceTimestampMs: (json['source_timestamp_ms'] as num?)?.toInt() ?? 0,
        variationScore: (json['variation_score'] as num?)?.toDouble() ?? 0.0,
        similarity: json['similarity'] is Map<String, dynamic>
            ? SimilarityReport.fromJson(
                json['similarity'] as Map<String, dynamic>)
            : const SimilarityReport(),
      );
}

@immutable
class HookSuggestionItem {
  const HookSuggestionItem({
    required this.hookType,
    required this.text,
    required this.rationale,
  });

  final String hookType;
  final String text;
  final String rationale;

  factory HookSuggestionItem.fromJson(Map<String, dynamic> json) =>
      HookSuggestionItem(
        hookType: json['hook_type'] as String? ?? '',
        text: json['text'] as String? ?? '',
        rationale: json['rationale'] as String? ?? '',
      );
}

@immutable
class ExportMetadata {
  const ExportMetadata({
    required this.exportId,
    required this.format,
    required this.width,
    required this.height,
    required this.filePath,
    required this.downloadUrl,
    required this.fileSizeBytes,
  });

  final String exportId;
  final String format;
  final int width;
  final int height;
  final String filePath;
  final String downloadUrl;
  final int fileSizeBytes;

  factory ExportMetadata.fromJson(Map<String, dynamic> json) => ExportMetadata(
        exportId: json['export_id'] as String? ?? '',
        format: json['format'] as String? ?? 'jpg',
        width: (json['width'] as num?)?.toInt() ?? 1280,
        height: (json['height'] as num?)?.toInt() ?? 720,
        filePath: json['file_path'] as String? ?? '',
        downloadUrl: json['download_url'] as String? ?? '',
        fileSizeBytes: (json['file_size_bytes'] as num?)?.toInt() ?? 0,
      );
}
