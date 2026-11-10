import 'dart:math' as math;
import 'dart:ui';

/// Angle kamera manual satu segmen klip (`edit_spec.reframe`).
///
/// [x]/[y] = pusat pandangan di frame sumber (0..1), [zoom] >= 1 memperbesar
/// dari jendela 9:16 penuh. Waktu dalam ms absolut sumber (seperti track timeline).
/// Di luar segmen, render memakai reframe otomatis (ikuti wajah).
class ClipAngle {
  const ClipAngle({
    required this.id,
    required this.startMs,
    required this.endMs,
    this.x = 0.5,
    this.y = 0.5,
    this.zoom = 1.0,
  });

  final String id;
  final int startMs;
  final int endMs;
  final double x;
  final double y;
  final double zoom;

  static const double maxZoom = 3.0;

  ClipAngle copyWith({
    int? startMs,
    int? endMs,
    double? x,
    double? y,
    double? zoom,
    String? id,
  }) => ClipAngle(
    id: id ?? this.id,
    startMs: startMs ?? this.startMs,
    endMs: endMs ?? this.endMs,
    x: (x ?? this.x).clamp(0.0, 1.0).toDouble(),
    y: (y ?? this.y).clamp(0.0, 1.0).toDouble(),
    zoom: (zoom ?? this.zoom).clamp(1.0, maxZoom).toDouble(),
  );

  bool contains(int ms) => ms >= startMs && ms < endMs;

  Map<String, dynamic> toJson() => {
    'id': id,
    'start_ms': startMs,
    'end_ms': endMs,
    'x': double.parse(x.toStringAsFixed(4)),
    'y': double.parse(y.toStringAsFixed(4)),
    'zoom': double.parse(zoom.toStringAsFixed(3)),
  };

  static ClipAngle? fromJson(Map<String, dynamic> j) {
    final s = (j['start_ms'] as num?)?.toInt();
    final e = (j['end_ms'] as num?)?.toInt();
    if (s == null || e == null || e <= s) return null;
    return ClipAngle(
      id: j['id'] as String? ?? 'angle_$s',
      startMs: s,
      endMs: e,
    ).copyWith(
      x: (j['x'] as num?)?.toDouble(),
      y: (j['y'] as num?)?.toDouble(),
      zoom: (j['zoom'] as num?)?.toDouble(),
    );
  }

  static List<ClipAngle> fromEditSpec(Map<String, dynamic>? spec) {
    final raw = spec?['reframe'];
    if (raw is! List) return const [];
    final out = [
      for (final r in raw)
        if (r is Map) ?fromJson(Map<String, dynamic>.from(r)),
    ]..sort((a, b) => a.startMs.compareTo(b.startMs));
    return out;
  }

  static List<Map<String, dynamic>> toEditSpec(List<ClipAngle> angles) =>
      [for (final a in angles) a.toJson()];

  static ClipAngle? activeAt(List<ClipAngle> angles, int ms) {
    for (final a in angles) {
      if (a.contains(ms)) return a;
    }
    return null;
  }

  /// Jendela sumber (0..1) yang tampil di frame target saat mode crop.
  /// Sama dengan perhitungan render: jendela 9:16 penuh diperkecil [zoom], berpusat di (x, y), tetap di dalam frame.
  Rect cropWindow({required double srcAspect, required double targetAspect}) {
    final (winW, winH) = srcAspect > targetAspect
        ? (targetAspect / srcAspect, 1.0)
        : (1.0, srcAspect / targetAspect);
    final w = winW / zoom;
    final h = winH / zoom;
    final left = (x - w / 2).clamp(0.0, math.max(0.0, 1 - w)).toDouble();
    final top = (y - h / 2).clamp(0.0, math.max(0.0, 1 - h)).toDouble();
    return Rect.fromLTWH(left, top, w, h);
  }

  /// Titik fokus zoom di kanvas untuk mode non-crop (video utuh di tengah, blur/pad).
  Offset canvasFocus({
    required double srcAspect,
    required double targetAspect,
    bool square = false,
  }) {
    if (square) {
      final (bw, bh) = srcAspect >= 1 ? (1.0, 1 / srcAspect) : (srcAspect, 1.0);
      return Offset(0.5 + (x - 0.5) * bw, 0.5 + (y - 0.5) * bh * targetAspect);
    }
    if (srcAspect > targetAspect) {
      return Offset(x, 0.5 + (y - 0.5) * targetAspect / srcAspect);
    }
    return Offset(0.5 + (x - 0.5) * srcAspect / targetAspect, y);
  }

  /// Rentang kosong (tanpa angle) yang memuat [ms], dibatasi klip.
  static (int, int) gapAt(
    List<ClipAngle> angles,
    int ms,
    int clipStart,
    int clipEnd,
  ) {
    var s = clipStart;
    var e = clipEnd;
    for (final a in angles) {
      if (a.endMs <= ms) s = math.max(s, a.endMs);
      if (a.startMs > ms) e = math.min(e, a.startMs);
    }
    return (s, e);
  }

  static String newId() => 'angle_${DateTime.now().microsecondsSinceEpoch}';
}
