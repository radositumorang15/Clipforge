/// Versioned Gaming Composition Plan model & non-destructive timeline operations
/// for the ClipForge Gaming Motion Engine (PRD v1.0, Phase 6).
///
/// Completely separated from `ClipStyle` and `ClipAngle`.
library;

enum CompositionLayout {
  originalFit('original_fit', 'Original Fit'),
  classicGrid('classic_grid', 'Classic Grid'),
  gameplayFocus('gameplay_focus', 'Gameplay Focus'),
  facecamFocus('facecam_focus', 'Facecam Focus'),
  facecamPip('facecam_pip', 'Facecam PiP'),
  asymmetricSplit('asymmetric_split', 'Asymmetric Split'),
  tripleZone('triple_zone', 'Triple Zone'),
  clutchFocus('clutch_focus', 'Clutch Focus');

  const CompositionLayout(this.key, this.label);
  final String key;
  final String label;

  static CompositionLayout fromKey(String? raw) {
    for (final v in values) {
      if (v.key == raw) {
        return v;
      }
    }
    return CompositionLayout.originalFit;
  }
}

enum SegmentOrigin {
  ai('ai'),
  manual('manual');

  const SegmentOrigin(this.key);
  final String key;

  static SegmentOrigin fromKey(String? raw) =>
      raw == 'manual' ? SegmentOrigin.manual : SegmentOrigin.ai;
}

class CompositionSegment {
  const CompositionSegment({
    required this.id,
    required this.startMs,
    required this.endMs,
    required this.layout,
    this.origin = SegmentOrigin.ai,
    this.confidence = 0.0,
    this.locked = false,
    this.enabled = true,
    this.revision = 1,
    this.evidence = const [],
    this.warnings = const [],
    this.raw = const {},
  });

  final String id;
  final int startMs;
  final int endMs;
  final CompositionLayout layout;
  final SegmentOrigin origin;
  final double confidence;
  final bool locked;
  final bool enabled;
  final int revision;
  final List<String> evidence;
  final List<String> warnings;
  final Map<String, dynamic> raw;

  int get durationMs => endMs - startMs;

  CompositionSegment copyWith({
    String? id,
    int? startMs,
    int? endMs,
    CompositionLayout? layout,
    SegmentOrigin? origin,
    double? confidence,
    bool? locked,
    bool? enabled,
    int? revision,
    List<String>? evidence,
    List<String>? warnings,
  }) =>
      CompositionSegment(
        id: id ?? this.id,
        startMs: startMs ?? this.startMs,
        endMs: endMs ?? this.endMs,
        layout: layout ?? this.layout,
        origin: origin ?? this.origin,
        confidence: confidence ?? this.confidence,
        locked: locked ?? this.locked,
        enabled: enabled ?? this.enabled,
        revision: revision ?? this.revision,
        evidence: evidence ?? this.evidence,
        warnings: warnings ?? this.warnings,
        raw: raw,
      );

  factory CompositionSegment.fromJson(Map<String, dynamic> json) {
    return CompositionSegment(
      id: json['id'] as String? ?? 'seg',
      startMs: (json['start_ms'] as num?)?.toInt() ?? 0,
      endMs: (json['end_ms'] as num?)?.toInt() ?? 1000,
      layout: CompositionLayout.fromKey(json['layout'] as String?),
      origin: SegmentOrigin.fromKey(json['origin'] as String?),
      confidence: (json['confidence'] as num?)?.toDouble() ?? 0.0,
      locked: json['locked'] as bool? ?? false,
      enabled: json['enabled'] as bool? ?? true,
      revision: (json['revision'] as num?)?.toInt() ?? 1,
      evidence: (json['evidence'] as List<dynamic>?)
              ?.map((e) => e.toString())
              .toList() ??
          const [],
      warnings: (json['warnings'] as List<dynamic>?)
              ?.map((e) => e.toString())
              .toList() ??
          const [],
      raw: Map<String, dynamic>.from(json),
    );
  }

  Map<String, dynamic> toJson() => {
        ...raw,
        'id': id,
        'start_ms': startMs,
        'end_ms': endMs,
        'layout': layout.key,
        'origin': origin.key,
        'confidence': confidence,
        'locked': locked,
        'enabled': enabled,
        'revision': revision,
        'evidence': evidence,
        'warnings': warnings,
      };
}

class GamingCompositionPlan {
  const GamingCompositionPlan({
    this.schemaVersion = 1,
    this.templateId,
    this.segments = const [],
    this.raw = const {},
  });

  final int schemaVersion;
  final String? templateId;
  final List<CompositionSegment> segments;
  final Map<String, dynamic> raw;

  factory GamingCompositionPlan.fromJson(Map<String, dynamic> json) {
    final segs = (json['segments'] as List<dynamic>?)
            ?.whereType<Map>()
            .map((e) => CompositionSegment.fromJson(Map<String, dynamic>.from(e)))
            .toList() ??
        const [];
    return GamingCompositionPlan(
      schemaVersion: (json['schema_version'] as num?)?.toInt() ?? 1,
      templateId: json['template_id'] as String?,
      segments: segs,
      raw: Map<String, dynamic>.from(json),
    );
  }

  Map<String, dynamic> toJson() => {
        ...raw,
        'schema_version': schemaVersion,
        if (templateId != null) 'template_id': templateId,
        'canvas': {
          'aspect_ratio': '9:16',
          'width': 1080,
          'height': 1920,
          'locked': true,
        },
        'segments': segments.map((s) => s.toJson()).toList(),
      };

  GamingCompositionPlan replaceLayout(String id, CompositionLayout layout) {
    return GamingCompositionPlan(
      schemaVersion: schemaVersion,
      templateId: templateId,
      raw: raw,
      segments: [
        for (final s in segments)
          if (s.id == id)
            CompositionSegment(
              id: s.id,
              startMs: s.startMs,
              endMs: s.endMs,
              layout: layout,
              origin: SegmentOrigin.manual,
              confidence: s.confidence,
              locked: s.locked,
              enabled: s.enabled,
              revision: s.revision + 1,
              evidence: s.evidence,
              warnings: s.warnings,
              raw: Map<String, dynamic>.from(s.raw)..['layers'] = const [],
            )
          else
            s,
      ],
    );
  }

  GamingCompositionPlan toggleLock(String id) {
    return GamingCompositionPlan(
      schemaVersion: schemaVersion,
      templateId: templateId,
      raw: raw,
      segments: [
        for (final s in segments)
          if (s.id == id) s.copyWith(locked: !s.locked) else s,
      ],
    );
  }

  GamingCompositionPlan toggleEnabled(String id) {
    return GamingCompositionPlan(
      schemaVersion: schemaVersion,
      templateId: templateId,
      raw: raw,
      segments: [
        for (final s in segments)
          if (s.id == id)
            s.copyWith(
              enabled: !s.enabled,
              origin: SegmentOrigin.manual,
              revision: s.revision + 1,
            )
          else
            s,
      ],
    );
  }

  GamingCompositionPlan splitSegment(String id, int splitMs, String newId) {
    final out = <CompositionSegment>[];
    for (final s in segments) {
      if (s.id == id && splitMs > s.startMs && splitMs < s.endMs) {
        out.add(s.copyWith(
          endMs: splitMs,
          origin: SegmentOrigin.manual,
          revision: s.revision + 1,
        ));
        out.add(s.copyWith(
          id: newId,
          startMs: splitMs,
          origin: SegmentOrigin.manual,
          revision: s.revision + 1,
        ));
      } else {
        out.add(s);
      }
    }
    return GamingCompositionPlan(
      schemaVersion: schemaVersion,
      templateId: templateId,
      raw: raw,
      segments: out,
    );
  }

  GamingCompositionPlan deleteSegment(String id) {
    return GamingCompositionPlan(
      schemaVersion: schemaVersion,
      templateId: templateId,
      raw: raw,
      segments: segments.where((s) => s.id != id).toList(),
    );
  }
}

/// Undo/Redo history stack for non-destructive Composition Track edits.
class GamingCompositionHistory {
  GamingCompositionHistory({this.capacity = 40});

  final int capacity;
  final List<GamingCompositionPlan> _undo = [];
  final List<GamingCompositionPlan> _redo = [];

  bool get canUndo => _undo.isNotEmpty;
  bool get canRedo => _redo.isNotEmpty;

  void record(GamingCompositionPlan before) {
    _redo.clear();
    _undo.add(before);
    while (_undo.length > capacity) {
      _undo.removeAt(0);
    }
  }

  GamingCompositionPlan? undo(GamingCompositionPlan current) {
    if (_undo.isEmpty) return null;
    _redo.add(current);
    return _undo.removeLast();
  }

  GamingCompositionPlan? redo(GamingCompositionPlan current) {
    if (_redo.isEmpty) return null;
    _undo.add(current);
    return _redo.removeLast();
  }
}
