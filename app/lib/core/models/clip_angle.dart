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
    this.split = false,
    this.x2 = 0.7,
    this.y2 = 0.45,
    this.zoom2 = 1.6,
  });

  final String id;
  final int startMs;
  final int endMs;
  final double x;
  final double y;
  final double zoom;

  /// Layout split atas-bawah: panel atas = [x]/[y]/[zoom], panel bawah = [x2]/[y2]/[zoom2].
  final bool split;
  final double x2;
  final double y2;
  final double zoom2;

  static const double maxZoom = 3.0;

  ClipAngle copyWith({
    int? startMs,
    int? endMs,
    double? x,
    double? y,
    double? zoom,
    String? id,
    bool? split,
    double? x2,
    double? y2,
    double? zoom2,
  }) => ClipAngle(
    id: id ?? this.id,
    startMs: startMs ?? this.startMs,
    endMs: endMs ?? this.endMs,
    x: (x ?? this.x).clamp(0.0, 1.0).toDouble(),
    y: (y ?? this.y).clamp(0.0, 1.0).toDouble(),
    zoom: (zoom ?? this.zoom).clamp(1.0, maxZoom).toDouble(),
    split: split ?? this.split,
    x2: (x2 ?? this.x2).clamp(0.0, 1.0).toDouble(),
    y2: (y2 ?? this.y2).clamp(0.0, 1.0).toDouble(),
    zoom2: (zoom2 ?? this.zoom2).clamp(1.0, maxZoom).toDouble(),
  );

  /// Pandangan satu panel (0 = atas/tunggal, 1 = bawah) sebagai angle tunggal.
  ClipAngle panel(int i) =>
      i == 0 ? this : ClipAngle(id: id, startMs: startMs, endMs: endMs, x: x2, y: y2, zoom: zoom2);

  /// Ubah pandangan satu panel.
  ClipAngle withPanel(int i, ClipAngle Function(ClipAngle v) fn) {
    final v = fn(panel(i));
    return i == 0
        ? copyWith(x: v.x, y: v.y, zoom: v.zoom)
        : copyWith(x2: v.x, y2: v.y, zoom2: v.zoom);
  }

  bool contains(int ms) => ms >= startMs && ms < endMs;

  Map<String, dynamic> toJson() => {
    'id': id,
    'start_ms': startMs,
    'end_ms': endMs,
    'x': double.parse(x.toStringAsFixed(4)),
    'y': double.parse(y.toStringAsFixed(4)),
    'zoom': double.parse(zoom.toStringAsFixed(3)),
    if (split) ...{
      'layout': 'split',
      'x2': double.parse(x2.toStringAsFixed(4)),
      'y2': double.parse(y2.toStringAsFixed(4)),
      'zoom2': double.parse(zoom2.toStringAsFixed(3)),
    },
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
      split: j['layout'] == 'split',
      x2: (j['x2'] as num?)?.toDouble(),
      y2: (j['y2'] as num?)?.toDouble(),
      zoom2: (j['zoom2'] as num?)?.toDouble(),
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

  static const int minLengthMs = 300;
  static const int defaultLengthMs = 5000;

  /// Segmen baru sepanjang [lengthMs] mulai di playhead, di dalam rentang kosongnya.
  /// Null bila rentang kosong terlalu sempit.
  static ClipAngle? newAt(
    List<ClipAngle> angles,
    int ms,
    int clipStart,
    int clipEnd, {
    int lengthMs = defaultLengthMs,
  }) {
    final (gs, ge) = gapAt(angles, ms, clipStart, clipEnd);
    if (ge - gs < minLengthMs) return null;
    var start = ms - gs < minLengthMs ? gs : ms;
    if (ge - start < minLengthMs) start = math.max(gs, ge - lengthMs);
    return ClipAngle(
      id: newId(),
      startMs: start,
      endMs: math.min(ge, start + lengthMs),
    );
  }

  /// Batas geser segmen [a]: akhir tetangga sebelumnya .. awal tetangga sesudahnya.
  static (int, int) rangeBounds(
    List<ClipAngle> angles,
    ClipAngle a,
    int clipStart,
    int clipEnd,
  ) {
    var lo = clipStart;
    var hi = clipEnd;
    for (final o in angles) {
      if (o.id == a.id) continue;
      if (o.endMs <= a.startMs) lo = math.max(lo, o.endMs);
      if (o.startMs >= a.endMs) hi = math.min(hi, o.startMs);
    }
    return (lo, hi);
  }

  /// Ganti rentang segmen [id], dijepit agar tidak menabrak tetangga dan minimal [minLengthMs].
  static List<ClipAngle> withRange(
    List<ClipAngle> angles,
    String id,
    int startMs,
    int endMs,
    int clipStart,
    int clipEnd,
  ) {
    return [
      for (final a in angles)
        if (a.id != id)
          a
        else
          () {
            final (lo, hi) = rangeBounds(angles, a, clipStart, clipEnd);
            final s = startMs.clamp(lo, hi - minLengthMs);
            final e = endMs.clamp(s + minLengthMs, hi);
            return a.copyWith(startMs: s, endMs: e);
          }(),
    ];
  }

  /// Momen split-screen dari motion plan AI (ms relatif klip) sebagai ms absolut sumber.
  static List<(int, int)> splitMoments(
    Map<String, dynamic>? motionSpec,
    int clipStartMs,
  ) {
    final raw = motionSpec?['split_moments'];
    if (raw is! List) return const [];
    return [
      for (final m in raw)
        if (m is Map && m['start_ms'] is num && m['end_ms'] is num)
          (
            clipStartMs + (m['start_ms'] as num).toInt(),
            clipStartMs + (m['end_ms'] as num).toInt(),
          ),
    ];
  }

  /// True bila gaya/template klip mengaktifkan split-screen / grid AI.
  static bool templateHasGrid(Map<String, dynamic>? motionSpec) {
    if (motionSpec == null) return false;
    if (splitMoments(motionSpec, 0).isNotEmpty) return true;
    // Letterbox menyimpan grid sementara di _saved_* (jangan hilangkan penanda).
    final saved = motionSpec['_saved_split_moments'];
    if (saved is List && saved.isNotEmpty) return true;
    if (motionSpec['_saved_split_screen'] == true) return true;
    final style = motionSpec['clip_style'];
    final camera = style is Map ? style['camera'] : null;
    if (camera is Map && camera['split_screen'] == true) return true;
    // Cadangan: id/nama gaya grid (jika split_screen pernah terhapus salah).
    final id = (style is Map ? style['id'] : null)?.toString().toLowerCase() ?? '';
    final name =
        (style is Map ? style['name'] : null)?.toString().toLowerCase() ?? '';
    return id.contains('grid') ||
        name.contains('grid') ||
        id.contains('sorotan') ||
        id.startsWith('social_visuals') ||
        id == 'clipper_hook_oranye' ||
        id == 'premium_podcast';
  }

  /// Gabungkan momen split AI ke daftar angle: buat/upgrade jadi [split]=true
  /// supaya bisa diedit di tab Angle & terlihat di timeline.
  static List<ClipAngle> mergeSplitMoments(
    List<ClipAngle> existing,
    Map<String, dynamic>? motionSpec,
    int clipStartMs,
  ) {
    final moments = splitMoments(motionSpec, clipStartMs);
    if (moments.isEmpty) return existing;
    final out = List<ClipAngle>.from(existing);
    var changed = false;
    for (final (s, e) in moments) {
      if (e - s < minLengthMs) continue;
      final overlapIdx = <int>[];
      for (var i = 0; i < out.length; i++) {
        final a = out[i];
        if (a.startMs < e && a.endMs > s) overlapIdx.add(i);
      }
      if (overlapIdx.length == 1) {
        final a = out[overlapIdx.first];
        if (!a.split) {
          out[overlapIdx.first] = a.copyWith(
            split: true,
            x: 0.30,
            y: 0.42,
            zoom: math.max(a.zoom, 1.6),
            x2: 0.70,
            y2: 0.45,
            zoom2: math.max(a.zoom2, 1.6),
          );
          changed = true;
        }
        continue;
      }
      if (overlapIdx.isNotEmpty) continue;
      // Sudah ada angle split yang men overlapping ≥50%? lewati.
      final covered = out.any((a) {
        if (!a.split) return false;
        final o = math.min(a.endMs, e) - math.max(a.startMs, s);
        return o > (e - s) * 0.5;
      });
      if (covered) continue;
      out.add(ClipAngle(
        id: newId(),
        startMs: s,
        endMs: e,
        split: true,
        x: 0.30,
        y: 0.42,
        zoom: 1.6,
        x2: 0.70,
        y2: 0.45,
        zoom2: 1.6,
      ));
      changed = true;
    }
    if (!changed) return existing;
    out.sort((a, b) => a.startMs.compareTo(b.startMs));
    return out;
  }

  static String newId() => 'angle_${DateTime.now().microsecondsSinceEpoch}';
}
