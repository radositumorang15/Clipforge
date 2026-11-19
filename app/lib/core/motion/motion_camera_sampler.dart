import 'dart:math' as math;
import 'dart:ui' show Offset;

import 'ease.dart';

/// Satu sampel kamera pada waktu relatif awal klip (sama basis dengan
/// `beats[].start_ms` / `end_ms` di motion_spec dan strip Beats Motion).
class CameraSample {
  const CameraSample({
    this.zoom = 1.0,
    this.focusX = 0.5,
    this.focusY = 0.5,
    this.tiltRad = 0.0,
  });

  final double zoom;
  /// Fokus 0..1 di ruang sumber (tengah = 0.5).
  final double focusX;
  final double focusY;
  final double tiltRad;

  Offset get focus => Offset(focusX, focusY);

  static const identity = CameraSample();
}

/// Sampler kamera dari `motion_spec` mentah (map JSON).
/// Pendekatan ringan terhadap `build_camera_path` di Rust: scale_from→scale_to + keyframe.
/// Face-track reframe tetap di sisi export; preview memakai fokus 0.5 atau offset keyframe.
class MotionCameraSampler {
  MotionCameraSampler(this.motionSpec);

  final Map<String, dynamic>? motionSpec;

  /// [clipRelativeMs] = playhead − `clip.startMs` (bukan posisi file absolut).
  CameraSample sampleAt(int clipRelativeMs) {
    final beats = motionSpec?['beats'];
    if (beats is! List || beats.isEmpty) return CameraSample.identity;
    final rel = clipRelativeMs < 0 ? 0 : clipRelativeMs;

    Map<String, dynamic>? active;
    for (final b in beats) {
      if (b is! Map) continue;
      final m = Map<String, dynamic>.from(b);
      final start = (m['start_ms'] as num?)?.toInt() ?? 0;
      final end = (m['end_ms'] as num?)?.toInt() ?? start;
      if (rel >= start && rel < end) {
        active = m;
        break;
      }
    }
    active ??= _nearestBeat(beats, rel);
    if (active == null) return CameraSample.identity;

    final t = rel / 1000.0;
    final bs = ((active['start_ms'] as num?)?.toDouble() ?? 0) / 1000.0;
    final be = ((active['end_ms'] as num?)?.toDouble() ?? bs) / 1000.0;

    final custom = active['custom'];
    final video = custom is Map ? custom['video'] : null;
    final vt = video is Map ? Map<String, dynamic>.from(video) : const <String, dynamic>{};

    final scaleFrom = (vt['scale_from'] as num?)?.toDouble() ?? 1.0;
    final scaleTo = (vt['scale_to'] as num?)?.toDouble() ?? scaleFrom;
    final durMs = (vt['dur_ms'] as num?)?.toInt() ??
        ((be - bs) * 1000).round().clamp(100, 2000);
    final ease = MotionEase.parse(vt['ease'] ?? active['ease']);
    final tiltDeg = (vt['tilt_deg'] as num?)?.toDouble() ?? 0.0;

    final kfs = active['camera_keyframes'];
    if (kfs is List && kfs.isNotEmpty) {
      return _sampleKeyframes(
        kfs: kfs,
        t: t,
        beatStart: bs,
        beatEnd: be,
        scaleFrom: scaleFrom.clamp(1.0, 2.5),
        tiltDeg: tiltDeg,
      );
    }

    final durS = (durMs / 1000.0).clamp(0.1, (be - bs).clamp(0.1, 30.0));
    final u = ((t - bs) / durS).clamp(0.0, 1.0);
    var zoom = lerpEase(scaleFrom, scaleTo, ease, u).clamp(1.0, 2.5);
    // Ken Burns pelan di sisa beat (parity Rust).
    if (t > bs + durS && be - (bs + durS) > 0.6) {
      final u2 = ((t - (bs + durS)) / (be - (bs + durS))).clamp(0.0, 1.0);
      zoom = lerpEase(zoom, (zoom * 1.035).clamp(1.0, 2.5), MotionEase.linear, u2);
    }

    var tilt = 0.0;
    if (tiltDeg.abs() >= 0.3) {
      final td = durS.clamp(0.15, 0.8);
      final ut = ((t - bs) / td).clamp(0.0, 1.0);
      tilt = lerpEase(0.0, tiltDeg * math.pi / 180.0, ease, ut);
      if (t >= be - 0.001) tilt = 0.0;
    }

    return CameraSample(zoom: zoom, tiltRad: tilt);
  }

  Map<String, dynamic>? _nearestBeat(List beats, int ms) {
    Map<String, dynamic>? best;
    var bestDist = 1 << 30;
    for (final b in beats) {
      if (b is! Map) continue;
      final m = Map<String, dynamic>.from(b);
      final start = (m['start_ms'] as num?)?.toInt() ?? 0;
      final end = (m['end_ms'] as num?)?.toInt() ?? start;
      final dist = ms < start ? start - ms : (ms >= end ? ms - end : 0);
      if (dist < bestDist) {
        bestDist = dist;
        best = m;
      }
    }
    return best;
  }

  CameraSample _sampleKeyframes({
    required List kfs,
    required double t,
    required double beatStart,
    required double beatEnd,
    required double scaleFrom,
    required double tiltDeg,
  }) {
    final points = <({double t, double z, double x, double y})>[];
    for (final k in kfs) {
      if (k is! Map) continue;
      final kt = (k['t'] as num?)?.toDouble();
      if (kt == null || !kt.isFinite) continue;
      if (kt < beatStart - 0.25 || kt > beatEnd + 0.05) continue;
      points.add((
        t: kt.clamp(beatStart, beatEnd),
        z: ((k['zoom'] as num?)?.toDouble() ?? scaleFrom).clamp(1.0, 2.5),
        x: ((k['x'] as num?)?.toDouble() ?? 0.0).clamp(-0.5, 0.5),
        y: ((k['y'] as num?)?.toDouble() ?? 0.0).clamp(-0.5, 0.5),
      ));
    }
    points.sort((a, b) => a.t.compareTo(b.t));
    if (points.isEmpty) {
      return CameraSample(zoom: scaleFrom);
    }

    var pz = scaleFrom;
    var px = 0.0;
    var py = 0.0;
    var pt = beatStart;
    if (t <= beatStart) {
      return CameraSample(
        zoom: scaleFrom,
        focusX: 0.5,
        focusY: 0.5,
      );
    }

    for (final p in points) {
      final target = p.t;
      final dur = (target - pt).clamp(0.2, 0.9);
      final ts = (target - dur).clamp(pt, target);
      final tb = target.clamp(ts + 0.05, beatEnd);
      if (t < ts) {
        return CameraSample(
          zoom: pz,
          focusX: 0.5 + px,
          focusY: 0.5 + py,
        );
      }
      if (t < tb) {
        final u = ((t - ts) / (tb - ts)).clamp(0.0, 1.0);
        final e = easeValue(MotionEase.inOutSine, u);
        return CameraSample(
          zoom: pz + (p.z - pz) * e,
          focusX: 0.5 + px + (p.x - px) * e,
          focusY: 0.5 + py + (p.y - py) * e,
          tiltRad: tiltDeg.abs() >= 0.3 ? tiltDeg * math.pi / 180.0 * e : 0.0,
        );
      }
      pz = p.z;
      px = p.x;
      py = p.y;
      pt = tb;
    }

    return CameraSample(
      zoom: pz,
      focusX: 0.5 + px,
      focusY: 0.5 + py,
    );
  }
}
