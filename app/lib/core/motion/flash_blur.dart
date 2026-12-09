/// Template + sampler transisi flash-blur (parity Rust `FlashBlurMoment`).
library;

/// Template yang bisa dipilih di editor.
enum FlashBlurTemplate {
  flashBlur,
  portraitFlash,
  flashBlurV2,
}

extension FlashBlurTemplateX on FlashBlurTemplate {
  String get id => switch (this) {
        FlashBlurTemplate.flashBlur => 'flash_blur',
        FlashBlurTemplate.portraitFlash => 'portrait_flash',
        FlashBlurTemplate.flashBlurV2 => 'flash_blur_v2',
      };

  String get label => switch (this) {
        FlashBlurTemplate.flashBlur => 'Flash Blur',
        FlashBlurTemplate.portraitFlash => 'Kilatan Potret',
        FlashBlurTemplate.flashBlurV2 => 'Flash Blur V2 (Smooth)',
      };

  String get hint => switch (this) {
        FlashBlurTemplate.flashBlur => 'Kilatan putih + blur singkat di cut',
        FlashBlurTemplate.portraitFlash => 'Kilatan hangat lembut (potret)',
        FlashBlurTemplate.flashBlurV2 =>
          'Defocus lensa halus + kilatan lembut ala sinematik',
      };

  Map<String, dynamic> momentAt(int atMs, {bool enabled = true}) {
    switch (this) {
      case FlashBlurTemplate.flashBlur:
        return {
          'at_ms': atMs,
          'lead_ms': 100,
          'hold_ms': 60,
          'tail_ms': 120,
          'zoom': 0.08,
          'blur': 12.0,
          'kind': id,
          'enabled': enabled,
        };
      case FlashBlurTemplate.portraitFlash:
        return {
          'at_ms': atMs,
          'lead_ms': 80,
          'hold_ms': 50,
          'tail_ms': 100,
          'zoom': 0.06,
          'blur': 10.0,
          'kind': id,
          'enabled': enabled,
        };
      case FlashBlurTemplate.flashBlurV2:
        return {
          'at_ms': atMs,
          'lead_ms': 80,
          'hold_ms': 40,
          'tail_ms': 100,
          'zoom': 0.05,
          'blur': 10.0,
          'kind': id,
          'enabled': enabled,
        };
    }
  }

  static FlashBlurTemplate? tryParse(String? raw) {
    final s = (raw ?? '').toLowerCase();
    if (s == 'flash_blur_v2' || s.contains('v2')) {
      return FlashBlurTemplate.flashBlurV2;
    }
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
            zoom: (m['zoom'] as num?)?.toDouble() ?? 0.08,
            blur: (m['blur'] as num?)?.toDouble() ?? 12.0,
            kind: m['kind']?.toString() ?? 'flash_blur',
            enabled: m['enabled'] == true,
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

  late final List<FlashBlurMomentView> moments =
      FlashBlurMomentView.fromMotionSpec(motionSpec);

  late final List<FlashBlurMomentView> _enabledMoments =
      moments.where((m) => m.enabled).toList(growable: false);

  FlashBlurSample sampleAt(int clipRelativeMs) {
    final list = _enabledMoments;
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
    final leadHalf = (m.leadMs ~/ 2).clamp(1, 500);
    final lead0 = m.atMs - leadHalf;
    final hold0 = m.atMs;
    final hold1 = m.atMs + m.holdMs;
    final tail1 = hold1 + m.tailMs;
    final peakFlash = switch (m.template) {
      FlashBlurTemplate.flashBlurV2 => 0.42,
      FlashBlurTemplate.portraitFlash => 0.72,
      FlashBlurTemplate.flashBlur => 0.65,
    };

    double k;
    if (t < hold0) {
      final u = ((t - lead0) / leadHalf).clamp(0.0, 1.0);
      k = u * u;
    } else if (t <= hold1) {
      k = 1.0;
    } else {
      final u = ((tail1 - t) / m.tailMs.clamp(1, 500)).clamp(0.0, 1.0);
      k = u * u * (3.0 - 2.0 * u);
    }

    return FlashBlurSample(
      flash: (peakFlash * k).clamp(0.0, 1.0),
      blurSigma: (m.blur * k).clamp(0.0, 24.0),
      zoomDelta: (m.zoom * k).clamp(0.0, 0.18),
      portrait: m.template == FlashBlurTemplate.portraitFlash,
      active: m,
    );
  }
}

/// Selaraskan / bersihkan `enter_transition` beat di sekitar [atMs].
void _syncBeatTransition(
  Map<String, dynamic> out,
  int atMs, {
  required bool enabled,
  FlashBlurTemplate? template,
  int? totalMs,
}) {
  final beats = out['beats'];
  if (beats is! List) return;
  for (var i = 0; i < beats.length; i++) {
    final b = beats[i];
    if (b is! Map) continue;
    final start = (b['start_ms'] as num?)?.toInt() ?? -1;
    if ((start - atMs).abs() >= 80) continue;
    final bm = Map<String, dynamic>.from(b);
    if (enabled && template != null) {
      final dur = ((totalMs ?? 280) / 1000.0).clamp(0.12, 0.45);
      bm['enter_transition'] = {
        'type': template == FlashBlurTemplate.portraitFlash
            ? 'PORTRAIT_FLASH'
            : 'FLASH_BLUR',
        'duration': dur,
        'sfx': 'whoosh_soft',
      };
    } else {
      final et = bm['enter_transition'];
      if (et is Map) {
        final t = (et['type'] ?? et['transition_type'] ?? '')
            .toString()
            .toUpperCase();
        if (t.contains('FLASH')) {
          bm.remove('enter_transition');
        }
      }
    }
    beats[i] = bm;
    break;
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
  final moment = template.momentAt(atMs, enabled: enabled);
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
  _syncBeatTransition(
    out,
    atMs,
    enabled: enabled,
    template: template,
    totalMs: (moment['lead_ms'] as int) +
        (moment['hold_ms'] as int) +
        (moment['tail_ms'] as int),
  );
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
  final nowOn = list[idx]['enabled'] != true;
  list[idx]['enabled'] = nowOn;
  out['flash_blur_moments'] = list;
  final tpl = FlashBlurTemplateX.tryParse(list[idx]['kind']?.toString()) ??
      FlashBlurTemplate.flashBlur;
  final total = ((list[idx]['lead_ms'] as num?)?.toInt() ?? 100) +
      ((list[idx]['hold_ms'] as num?)?.toInt() ?? 60) +
      ((list[idx]['tail_ms'] as num?)?.toInt() ?? 120);
  _syncBeatTransition(
    out,
    (list[idx]['at_ms'] as num?)?.toInt() ?? atMs,
    enabled: nowOn,
    template: tpl,
    totalMs: total,
  );
  return out;
}

/// Aktifkan saran Flash AI (enabled=true + enter_transition).
Map<String, dynamic> enableFlashBlurAt(
  Map<String, dynamic> motionSpec,
  int atMs,
) {
  final moments = FlashBlurMomentView.fromMotionSpec(motionSpec);
  FlashBlurMomentView? hit;
  for (final m in moments) {
    if ((m.atMs - atMs).abs() < 120) {
      hit = m;
      break;
    }
  }
  if (hit == null) {
    return upsertFlashBlurMoment(
      motionSpec,
      FlashBlurTemplate.flashBlur,
      atMs,
      enabled: true,
    );
  }
  if (hit.enabled) return motionSpec;
  return upsertFlashBlurMoment(
    motionSpec,
    hit.template,
    hit.atMs,
    enabled: true,
  );
}

/// Hapus momen flash di [atMs] (dan bersihkan enter_transition FLASH).
Map<String, dynamic> removeFlashBlurAt(
  Map<String, dynamic> motionSpec,
  int atMs,
) {
  final out = Map<String, dynamic>.from(motionSpec);
  final list = List<Map<String, dynamic>>.from(
    ((out['flash_blur_moments'] as List?) ?? const [])
        .whereType<Map>()
        .map((m) => Map<String, dynamic>.from(m)),
  );
  list.removeWhere(
    (m) => (((m['at_ms'] as num?)?.toInt() ?? -99999) - atMs).abs() < 120,
  );
  out['flash_blur_moments'] = list;
  _syncBeatTransition(out, atMs, enabled: false);
  return out;
}
