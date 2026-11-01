// Model data Auto-Caption gaya CapCut (PRD Section 16.1, FR-62, FR-63, FR-64, FR-65, FR-66)
// Seluruh pengelompokan dan waktu dihitung oleh backend Rust.

class CaptionWord {
  const CaptionWord({
    required this.idx,
    required this.startS,
    required this.endS,
    required this.text,
    this.interpolated = false,
  });

  final int idx;
  final double startS;
  final double endS;
  final String text;
  final bool interpolated;

  factory CaptionWord.fromJson(Map<String, dynamic> json) {
    return CaptionWord(
      idx: (json['idx'] as num?)?.toInt() ?? 0,
      startS: (json['start_s'] as num?)?.toDouble() ?? 0.0,
      endS: (json['end_s'] as num?)?.toDouble() ?? 0.0,
      text: (json['text'] ?? json['word'] ?? '') as String,
      interpolated: json['interpolated'] as bool? ?? false,
    );
  }

  Map<String, dynamic> toJson() => {
        'idx': idx,
        'start_s': startS,
        'end_s': endS,
        'text': text,
        'interpolated': interpolated,
      };
}

class CaptionPage {
  const CaptionPage({
    required this.id,
    required this.startS,
    required this.endS,
    required this.words,
    required this.text,
  });

  final int id;
  final double startS;
  final double endS;
  final List<CaptionWord> words;
  final String text;

  factory CaptionPage.fromJson(Map<String, dynamic> json) {
    final rawWords = json['words'] as List<dynamic>? ?? [];
    return CaptionPage(
      id: (json['id'] as num?)?.toInt() ?? 0,
      startS: (json['start_s'] as num?)?.toDouble() ?? 0.0,
      endS: (json['end_s'] as num?)?.toDouble() ?? 0.0,
      words: rawWords
          .map((w) => CaptionWord.fromJson(w as Map<String, dynamic>))
          .toList(),
      text: (json['text'] ?? '') as String,
    );
  }

  Map<String, dynamic> toJson() => {
        'id': id,
        'start_s': startS,
        'end_s': endS,
        'words': words.map((w) => w.toJson()).toList(),
        'text': text,
      };
}

class CaptionFontSpec {
  const CaptionFontSpec({
    this.family = 'Montserrat',
    this.weight = 800,
    this.sizePx = 88,
  });

  final String family;
  final int weight;
  final int sizePx;

  factory CaptionFontSpec.fromJson(Map<String, dynamic> json) {
    return CaptionFontSpec(
      family: json['family'] as String? ?? 'Montserrat',
      weight: (json['weight'] as num?)?.toInt() ?? 800,
      sizePx: (json['size_px'] as num?)?.toInt() ?? 88,
    );
  }

  Map<String, dynamic> toJson() => {
        'family': family,
        'weight': weight,
        'size_px': sizePx,
      };
}

class CaptionColorsSpec {
  const CaptionColorsSpec({
    this.text = '#FFFFFF',
    this.active = '#FFE600',
    this.outline = '#000000',
    this.shadow = '#00000099',
  });

  final String text;
  final String active;
  final String outline;
  final String shadow;

  factory CaptionColorsSpec.fromJson(Map<String, dynamic> json) {
    return CaptionColorsSpec(
      text: json['text'] as String? ?? '#FFFFFF',
      active: json['active'] as String? ?? '#FFE600',
      outline: json['outline'] as String? ?? '#000000',
      shadow: json['shadow'] as String? ?? '#00000099',
    );
  }

  Map<String, dynamic> toJson() => {
        'text': text,
        'active': active,
        'outline': outline,
        'shadow': shadow,
      };
}

class CaptionPositionSpec {
  const CaptionPositionSpec({
    this.align = 'bottom_center',
    this.y = 0.72,
    this.marginXPx = 60,
  });

  final String align;
  final double y;
  final int marginXPx;

  factory CaptionPositionSpec.fromJson(Map<String, dynamic> json) {
    return CaptionPositionSpec(
      align: json['align'] as String? ?? 'bottom_center',
      y: (json['y'] as num?)?.toDouble() ?? 0.72,
      marginXPx: (json['margin_x_px'] as num?)?.toInt() ?? 60,
    );
  }

  Map<String, dynamic> toJson() => {
        'align': align,
        'y': y,
        'margin_x_px': marginXPx,
      };
}

class CaptionAnimationSpec {
  const CaptionAnimationSpec({
    this.animType = 'pop',
    this.scale = 1.12,
  });

  final String animType;
  final double scale;

  factory CaptionAnimationSpec.fromJson(Map<String, dynamic> json) {
    return CaptionAnimationSpec(
      animType: (json['type'] ?? json['anim_type'] ?? 'pop') as String,
      scale: (json['scale'] as num?)?.toDouble() ?? 1.12,
    );
  }

  Map<String, dynamic> toJson() => {
        'type': animType,
        'scale': scale,
      };
}

class CaptionPresetSpec {
  const CaptionPresetSpec({
    this.font = const CaptionFontSpec(),
    this.colors = const CaptionColorsSpec(),
    this.outlinePx = 6,
    this.shadowPx = 2,
    this.position = const CaptionPositionSpec(),
    this.animation = const CaptionAnimationSpec(),
    this.uppercase = true,
  });

  final CaptionFontSpec font;
  final CaptionColorsSpec colors;
  final int outlinePx;
  final int shadowPx;
  final CaptionPositionSpec position;
  final CaptionAnimationSpec animation;
  final bool uppercase;

  factory CaptionPresetSpec.fromJson(Map<String, dynamic> json) {
    return CaptionPresetSpec(
      font: json['font'] != null
          ? CaptionFontSpec.fromJson(json['font'] as Map<String, dynamic>)
          : const CaptionFontSpec(),
      colors: json['colors'] != null
          ? CaptionColorsSpec.fromJson(json['colors'] as Map<String, dynamic>)
          : const CaptionColorsSpec(),
      outlinePx: (json['outline_px'] as num?)?.toInt() ?? 6,
      shadowPx: (json['shadow_px'] as num?)?.toInt() ?? 2,
      position: json['position'] != null
          ? CaptionPositionSpec.fromJson(json['position'] as Map<String, dynamic>)
          : const CaptionPositionSpec(),
      animation: json['animation'] != null
          ? CaptionAnimationSpec.fromJson(json['animation'] as Map<String, dynamic>)
          : const CaptionAnimationSpec(),
      uppercase: json['uppercase'] as bool? ?? true,
    );
  }

  Map<String, dynamic> toJson() => {
        'font': font.toJson(),
        'colors': colors.toJson(),
        'outline_px': outlinePx,
        'shadow_px': shadowPx,
        'position': position.toJson(),
        'animation': animation.toJson(),
        'uppercase': uppercase,
      };
}

class CaptionOverride {
  const CaptionOverride({
    this.idx,
    this.text,
    this.delete,
    this.afterIdx,
  });

  final int? idx;
  final String? text;
  final bool? delete;
  final int? afterIdx;

  factory CaptionOverride.fromJson(Map<String, dynamic> json) {
    return CaptionOverride(
      idx: (json['idx'] as num?)?.toInt(),
      text: json['text'] as String?,
      delete: json['delete'] as bool?,
      afterIdx: (json['after_idx'] as num?)?.toInt(),
    );
  }

  Map<String, dynamic> toJson() {
    final map = <String, dynamic>{};
    if (idx != null) map['idx'] = idx;
    if (text != null) map['text'] = text;
    if (delete != null) map['delete'] = delete;
    if (afterIdx != null) map['after_idx'] = afterIdx;
    return map;
  }
}

class CaptionEditSpec {
  const CaptionEditSpec({
    this.preset,
    this.activeWordColor,
    this.wordsPerPage,
    this.positionY,
    this.uppercase,
    this.animation,
    this.overrides = const [],
  });

  final String? preset;
  final String? activeWordColor;
  final int? wordsPerPage;
  final double? positionY;
  final bool? uppercase;
  final String? animation;
  final List<CaptionOverride> overrides;

  CaptionEditSpec copyWith({
    String? preset,
    String? activeWordColor,
    int? wordsPerPage,
    double? positionY,
    bool? uppercase,
    String? animation,
    List<CaptionOverride>? overrides,
  }) {
    return CaptionEditSpec(
      preset: preset ?? this.preset,
      activeWordColor: activeWordColor ?? this.activeWordColor,
      wordsPerPage: wordsPerPage ?? this.wordsPerPage,
      positionY: positionY ?? this.positionY,
      uppercase: uppercase ?? this.uppercase,
      animation: animation ?? this.animation,
      overrides: overrides ?? this.overrides,
    );
  }

  factory CaptionEditSpec.fromJson(Map<String, dynamic> json) {
    final rawOverrides = json['overrides'] as List<dynamic>? ?? [];
    return CaptionEditSpec(
      preset: json['preset'] as String?,
      activeWordColor: json['active_word_color'] as String?,
      wordsPerPage: (json['words_per_page'] as num?)?.toInt(),
      positionY: (json['position_y'] as num?)?.toDouble(),
      uppercase: json['uppercase'] as bool?,
      animation: json['animation'] as String?,
      overrides: rawOverrides
          .map((o) => CaptionOverride.fromJson(o as Map<String, dynamic>))
          .toList(),
    );
  }

  Map<String, dynamic> toJson() {
    final map = <String, dynamic>{};
    if (preset != null) map['preset'] = preset;
    if (activeWordColor != null) map['active_word_color'] = activeWordColor;
    if (wordsPerPage != null) map['words_per_page'] = wordsPerPage;
    if (positionY != null) map['position_y'] = positionY;
    if (uppercase != null) map['uppercase'] = uppercase;
    if (animation != null) map['animation'] = animation;
    map['overrides'] = overrides.map((o) => o.toJson()).toList();
    return map;
  }
}

class ClipCaptionsData {
  const ClipCaptionsData({
    required this.clipId,
    required this.preset,
    required this.editSpec,
    required this.pages,
  });

  final String clipId;
  final CaptionPresetSpec preset;
  final CaptionEditSpec editSpec;
  final List<CaptionPage> pages;

  factory ClipCaptionsData.fromJson(Map<String, dynamic> json) {
    final rawPages = json['pages'] as List<dynamic>? ?? [];
    return ClipCaptionsData(
      clipId: (json['clip_id'] ?? '') as String,
      preset: json['preset'] != null
          ? CaptionPresetSpec.fromJson(json['preset'] as Map<String, dynamic>)
          : const CaptionPresetSpec(),
      editSpec: json['edit_spec'] != null
          ? CaptionEditSpec.fromJson(json['edit_spec'] as Map<String, dynamic>)
          : const CaptionEditSpec(),
      pages: rawPages
          .map((p) => CaptionPage.fromJson(p as Map<String, dynamic>))
          .toList(),
    );
  }
}

