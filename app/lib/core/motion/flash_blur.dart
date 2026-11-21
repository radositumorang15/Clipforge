/// Template + sampler transisi flash-blur (parity Rust `FlashBlurMoment`).
library;

/// Template yang bisa dipilih di editor.
enum FlashBlurTemplate {
  flashBlur,
  portraitFlash,
}

extension FlashBlurTemplateX on FlashBlurTemplate {
  String get id => switch (this) {
        FlashBlurTemplate.flashBlur => 'flash_blur',
        FlashBlurTemplate.portraitFlash => 'portrait_flash',
      };

  String get label => switch (this) {
        FlashBlurTemplate.flashBlur => 'Flash Blur',
        FlashBlurTemplate.portraitFlash => 'Kilatan Potret',
      };

  String get hint => switch (this) {
        FlashBlurTemplate.flashBlur => 'Kilatan putih + blur singkat di cut',
        FlashBlurTemplate.portraitFlash => 'Kilatan hangat lembut (potret)',
      };

  Map<String, dynamic> momentAt(int atMs) {
    switch (this) {
      case FlashBlurTemplate.flashBlur:
        return {
          'at_ms': atMs,
          'lead_ms': 100,
          'hold_ms': 60,
          'tail_ms': 120,
          'zoom': 0.12,
          'blur': 14.0,
          'kind': id,
          'enabled': true,
        };
      case FlashBlurTemplate.portraitFlash:
        return {
          'at_ms': atMs,
          'lead_ms': 80,
          'hold_ms': 50,
          'tail_ms': 100,
          'zoom': 0.08,
          'blur': 10.0,
          'kind': id,
          'enabled': true,
        };
    }
  }

  static FlashBlurTemplate? tryParse(String? raw) {
    final s = (raw ?? '').toLowerCase();
    if (s == 'portrait_flash' || s.contains('portrait')) {
      return FlashBlurTemplate.portraitFlash;
    }
    if (s == 'flash_blur' || s.contains('flash')) {
      return FlashBlurTemplate.flashBlur;
    }
    return null;
  }
}

class FlashBlurMomentView {
  const FlashBlurMomentView({
    required this.atMs,
    required this.leadMs,
    required this.holdMs,
    required this.tailMs,
    required this.zoom,
    required this.blur,
    required this.kind,
    required this.enabled,
  });

  final int atMs;
  final int leadMs;
  final int holdMs;
  final int tailMs;
  final double zoom;
  final double blur;
  final String kind;
  final bool enabled;

  int get totalMs => leadMs + holdMs + tailMs;

  FlashBlurTemplate get template =>
      FlashBlurTemplateX.tryParse(kind) ?? FlashBlurTemplate.flashBlur;

  static List<FlashBlurMomentView> fromMotionSpec(Map<String, dynamic>? spec) {
    final raw = spec?['flash_blur_moments'];
    if (raw is! List) return const [];
    return [
      for (final m in raw)
        if (m is Map)
          FlashBlurMomentView(
            atMs: (m['at_ms'] as num?)?.toInt() ?? 0,
            leadMs: (m['lead_ms'] as num?)?.toInt() ?? 100,
            holdMs: (m['hold_ms'] as num?)?.toInt() ?? 60,
            tailMs: (m['tail_ms'] as num?)?.toInt() ?? 120,
            zoom: (m['zoom'] as num?)?.toDouble() ?? 0.12,
            blur: (m['blur'] as num?)?.toDouble() ?? 14.0,
            kind: m['kind']?.toString() ?? 'flash_blur',
            enabled: m['enabled'] != false,
          ),
    ];
  }

  Map<String, dynamic> toJson() => {
        'at_ms': atMs,
        'lead_ms': leadMs,
        'hold_ms': holdMs,
        'tail_ms': tailMs,
        'zoom': zoom,
        'blur': blur,
        'kind': kind,
        'enabled': enabled,
      };
}

/// Intensitas overlay Live (0..1) + zoom bump opsional di sekitar [relMs].
class FlashBlurSample {
  const FlashBlurSample({
    this.flash = 0.0,
    this.blurSigma = 0.0,
    this.zoomDelta = 0.0,
    this.portrait = false,
    this.active,
  });

  final double flash;
  final double blurSigma;
  final double zoomDelta;
  final bool portrait;
  final FlashBlurMomentView? active;

  static const none = FlashBlurSample();

  bool get isActive => flash > 0.01 || blurSigma > 0.5;
}

class FlashBlurSampler {
  FlashBlurSampler(this.motionSpec);

  final Map<String, dynamic>? motionSpec;

  List<FlashBlurMomentView> get moments =>
      FlashBlurMomentView.fromMotionSpec(motionSpec);

  FlashBlurSample sampleAt(int clipRelativeMs) {
    final list = moments.where((m) => m.enabled).toList();
    if (list.isEmpty) return FlashBlurSample.none;
    FlashBlurMomentView? best;
    var bestDist = 1 << 30;
    for (final m in list) {
      final start = m.atMs - (m.leadMs ~/ 2);
      final end = m.atMs + m.holdMs + m.tailMs;
      if (clipRelativeMs < start || clipRelativeMs > end) continue;
      final dist = (clipRelativeMs - m.atMs).abs();
      if (dist < bestDist) {
        bestDist = dist;
        best = m;
      }
    }
    if (best == null) return FlashBlurSample.none;

    final m = best;
    final t = clipRelativeMs;
    final lead0 = m.atMs - (m.leadMs ~/ 2);
    final hold0 = m.atMs;
    final hold1 = m.atMs + m.holdMs;
    final tail1 = hold1 + m.tailMs;

    double flash;
    double blur;
    double zoom;
    if (t < hold0) {
      final u = ((t - lead0) / m.leadMs.clamp(1, 500)).clamp(0.0, 1.0);
      flash = u * 0.55;
      blur = u * m.blur;
      zoom = u * m.zoom;
    } else if (t <= hold1) {
      flash = m.template == FlashBlurTemplate.portraitFlash ? 0.72 : 0.9;
      blur = m.blur;
      zoom = m.zoom;
    } else {
      final u = ((tail1 - t) / m.tailMs.clamp(1, 500)).clamp(0.0, 1.0);
      flash = u * 0.45;
      blur = u * m.blur * 0.7;
      zoom = u * m.zoom * 0.5;
    }

    return FlashBlurSample(
      flash: flash.clamp(0.0, 1.0),
      blurSigma: blur.clamp(0.0, 24.0),
      zoomDelta: zoom.clamp(0.0, 0.25),
      portrait: m.template == FlashBlurTemplate.portraitFlash,
      active: m,
    );
  }
}

/// Sisip / ganti momen di [atMs] (±80 ms = update).
Map<String, dynamic> upsertFlashBlurMoment(
  Map<String, dynamic> motionSpec,
  FlashBlurTemplate template,
  int atMs, {
  bool enabled = true,
}) {
  final out = Map<String, dynamic>.from(motionSpec);
  final list = List<Map<String, dynamic>>.from(
    ((out['flash_blur_moments'] as List?) ?? const [])
        .whereType<Map>()
        .map((m) => Map<String, dynamic>.from(m)),
  );
  final idx = list.indexWhere(
    (m) => (((m['at_ms'] as num?)?.toInt() ?? -99999) - atMs).abs() < 80,
  );
  final moment = template.momentAt(atMs)..['enabled'] = enabled;
  if (idx >= 0) {
    list[idx] = moment;
  } else {
    list.add(moment);
    list.sort(
      (a, b) =>
          ((a['at_ms'] as num?)?.toInt() ?? 0).compareTo((b['at_ms'] as num?)?.toInt() ?? 0),
    );
  }
  out['flash_blur_moments'] = list;

  // Selaraskan enter_transition beat terdekat (agar bake ASS ikut).
  final beats = out['beats'];
  if (beats is List) {
    for (var i = 0; i < beats.length; i++) {
      final b = beats[i];
      if (b is! Map) continue;
      final start = (b['start_ms'] as num?)?.toInt() ?? -1;
      if ((start - atMs).abs() >= 80) continue;
      final bm = Map<String, dynamic>.from(b);
      if (enabled) {
        final totalMs = (moment['lead_ms'] as int) +
            (moment['hold_ms'] as int) +
            (moment['tail_ms'] as int);
        bm['enter_transition'] = {
          'type': template == FlashBlurTemplate.portraitFlash
              ? 'PORTRAIT_FLASH'
              : 'FLASH_BLUR',
          'duration': (totalMs / 1000.0).clamp(0.12, 0.45),
          'sfx': 'whoosh_soft',
        };
      }
      beats[i] = bm;
      break;
    }
  }
  return out;
}

Map<String, dynamic> toggleFlashBlurAt(
  Map<String, dynamic> motionSpec,
  int atMs,
) {
  final out = Map<String, dynamic>.from(motionSpec);
  final list = List<Map<String, dynamic>>.from(
    ((out['flash_blur_moments'] as List?) ?? const [])
        .whereType<Map>()
        .map((m) => Map<String, dynamic>.from(m)),
  );
  final idx = list.indexWhere(
    (m) => (((m['at_ms'] as num?)?.toInt() ?? -99999) - atMs).abs() < 120,
  );
  if (idx < 0) return out;
  list[idx]['enabled'] = list[idx]['enabled'] != false ? false : true;
  out['flash_blur_moments'] = list;
  return out;
}
