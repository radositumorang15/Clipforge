import 'dart:math' as math;
import 'dart:ui' show ImageFilter;

import 'package:flutter/material.dart';

/// Preset efek track Efek timeline. Nama harus sama dengan `TimedEffect::filter_chain` di Rust.
class EffectPreset {
  const EffectPreset(this.id, this.color, this.icon, this.hint);
  final String id;
  final Color color;
  final IconData icon;
  final String hint;
}

const kEffectPresets = <EffectPreset>[
  EffectPreset('Vibrant', Color(0xFFEC4899), Icons.palette_outlined, 'Warna lebih hidup'),
  EffectPreset('Dramatic', Color(0xFF3B82F6), Icons.contrast, 'Kontras tinggi, gelap'),
  EffectPreset('Detailing', Color(0xFFF59E0B), Icons.details, 'Tajamkan detail'),
  EffectPreset('Teal & Orange', Color(0xFF06B6D4), Icons.movie_filter_outlined, 'Look sinematik'),
  EffectPreset('Vintage', Color(0xFF8B5CF6), Icons.camera_roll_outlined, 'Pudar hangat retro'),
  EffectPreset('Noir', Color(0xFF64748B), Icons.filter_b_and_w, 'Hitam putih'),
  EffectPreset('Warm', Color(0xFFFF9800), Icons.wb_sunny_outlined, 'Nuansa hangat'),
  EffectPreset('Cool', Color(0xFF2196F3), Icons.ac_unit, 'Nuansa dingin'),
  EffectPreset('Blur', Color(0xFF94A3B8), Icons.blur_on, 'Kaburkan (transisi/sensor)'),
];

EffectPreset effectPreset(String id) => kEffectPresets.firstWhere(
      (p) => p.id.toLowerCase() == id.toLowerCase(),
      orElse: () => kEffectPresets.first,
    );

/// Satu segmen efek pada timeline (ms absolut video sumber).
class TimelineEffect {
  const TimelineEffect({
    required this.id,
    required this.filter,
    required this.intensity,
    required this.startMs,
    required this.endMs,
  });

  final String id;
  final String filter;
  final double intensity;
  final int startMs;
  final int endMs;

  /// Segmen tanpa `filter` adalah segmen otomatis versi lama → diabaikan.
  static List<TimelineEffect> fromEditSpec(Map<String, dynamic>? spec) {
    final tl = spec?['timeline_segments'];
    if (tl is! Map || spec?['effects_enabled'] == false) return const [];
    final raw = tl['effect'];
    if (raw is! List) return const [];
    final out = <TimelineEffect>[];
    for (final m in raw.whereType<Map>()) {
      final f = m['filter'];
      if (f is! String || f.isEmpty || f == 'Normal') continue;
      final s = (m['start_ms'] as num?)?.toInt();
      final e = (m['end_ms'] as num?)?.toInt();
      if (s == null || e == null || e <= s) continue;
      out.add(TimelineEffect(
        id: m['id'] as String? ?? 'effect_$s',
        filter: f,
        intensity: ((m['intensity'] as num?)?.toDouble() ?? 0.8).clamp(0.0, 1.0),
        startMs: s,
        endMs: e,
      ));
    }
    out.sort((a, b) => a.startMs.compareTo(b.startMs));
    return out;
  }

  static List<TimelineEffect> activeAt(Map<String, dynamic>? spec, int ms) =>
      fromEditSpec(spec).where((e) => ms >= e.startMs && ms < e.endMs).toList();
}

// --- Preview: perkiraan visual efek FFmpeg dengan ColorFilter matrix ---

List<double> _identity() => [
      1, 0, 0, 0, 0, //
      0, 1, 0, 0, 0,
      0, 0, 1, 0, 0,
      0, 0, 0, 1, 0,
    ];

/// Komposisi matrix warna 4x5: hasil = terapkan [b] lalu [a].
List<double> _mul(List<double> a, List<double> b) {
  final r = List<double>.filled(20, 0);
  for (var row = 0; row < 4; row++) {
    for (var col = 0; col < 5; col++) {
      var v = col == 4 ? a[row * 5 + 4] : 0.0;
      for (var k = 0; k < 4; k++) {
        v += a[row * 5 + k] * b[k * 5 + col];
      }
      r[row * 5 + col] = v;
    }
  }
  return r;
}

List<double> _saturation(double s) {
  const lr = 0.2126, lg = 0.7152, lb = 0.0722;
  final sr = (1 - s) * lr, sg = (1 - s) * lg, sb = (1 - s) * lb;
  return [
    sr + s, sg, sb, 0, 0, //
    sr, sg + s, sb, 0, 0,
    sr, sg, sb + s, 0, 0,
    0, 0, 0, 1, 0,
  ];
}

List<double> _contrast(double c, [double brightness = 0]) {
  final t = 128 * (1 - c) + brightness * 255;
  return [
    c, 0, 0, 0, t, //
    0, c, 0, 0, t,
    0, 0, c, 0, t,
    0, 0, 0, 1, 0,
  ];
}

List<double> _tint(double r, double g, double b) => [
      1, 0, 0, 0, r * 255, //
      0, 1, 0, 0, g * 255,
      0, 0, 1, 0, b * 255,
      0, 0, 0, 1, 0,
    ];

List<double> effectMatrix(TimelineEffect fx) {
  final i = fx.intensity;
  switch (fx.filter.toLowerCase()) {
    case 'vibrant':
      return _mul(_saturation(1 + 0.6 * i), _contrast(1 + 0.08 * i));
    case 'dramatic':
      return _mul(_saturation(1 - 0.15 * i), _contrast(1 + 0.35 * i, -0.04 * i));
    case 'detailing':
      return _contrast(1 + 0.1 * i);
    case 'teal & orange':
      return _mul(_tint(0.04 * i, 0, -0.03 * i), _saturation(1 + 0.15 * i));
    case 'vintage':
      return _mul(_tint(0.08 * i, 0.03 * i, -0.08 * i),
          _mul(_saturation(1 - 0.35 * i), _contrast(1 - 0.1 * i)));
    case 'noir':
      return _mul(_saturation(1 - i), _contrast(1 + 0.25 * i));
    case 'warm':
      return _tint(0.1 * i, 0.02 * i, -0.1 * i);
    case 'cool':
      return _tint(-0.08 * i, 0, 0.1 * i);
    default:
      return _identity();
  }
}

/// Matrix gabungan semua efek aktif (identitas bila tidak ada).
List<double> combinedEffectMatrix(List<TimelineEffect> active) {
  var m = _identity();
  for (final fx in active) {
    m = _mul(effectMatrix(fx), m);
  }
  return m;
}

double combinedBlurSigma(List<TimelineEffect> active) => active
    .where((e) => e.filter.toLowerCase() == 'blur')
    .fold(0.0, (s, e) => math.max(s, 12.0 * e.intensity));

/// Bungkus preview video dengan efek timeline yang aktif. Struktur widget selalu sama
/// agar pemutar video di dalamnya tidak dibangun ulang saat efek berganti.
class TimelineEffectLayer extends StatelessWidget {
  const TimelineEffectLayer({super.key, required this.active, required this.child});

  final List<TimelineEffect> active;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final sigma = combinedBlurSigma(active);
    return ImageFiltered(
      imageFilter: ImageFilter.blur(sigmaX: sigma, sigmaY: sigma),
      enabled: sigma > 0,
      child: ColorFiltered(
        colorFilter: ColorFilter.matrix(combinedEffectMatrix(active)),
        child: child,
      ),
    );
  }
}
