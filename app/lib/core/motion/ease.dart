import 'dart:math' as math;

/// Easing yang sama dengan `ease_value` di `crates/media/src/transform.rs`.
/// Preview Flutter dan export FFmpeg harus memakai tabel ini.
enum MotionEase {
  linear,
  outCubic,
  inCubic,
  inOutSine,
  outBack,
  outExpo,
  spring;

  static MotionEase parse(Object? raw) {
    final s = (raw ?? '').toString().toLowerCase().replaceAll('_', '');
    switch (s) {
      case 'linear':
        return MotionEase.linear;
      case 'incubic':
        return MotionEase.inCubic;
      case 'inoutsine':
        return MotionEase.inOutSine;
      case 'outback':
        return MotionEase.outBack;
      case 'outexpo':
        return MotionEase.outExpo;
      case 'spring':
        return MotionEase.spring;
      case 'outcubic':
      default:
        return MotionEase.outCubic;
    }
  }
}

/// `u` di [0, 1] → nilai easing (parity Rust `ease_value`).
double easeValue(MotionEase ease, double u) {
  final t = u.clamp(0.0, 1.0);
  switch (ease) {
    case MotionEase.linear:
      return t;
    case MotionEase.outCubic:
      return 1.0 - math.pow(1.0 - t, 3).toDouble();
    case MotionEase.inCubic:
      return math.pow(t, 3).toDouble();
    case MotionEase.inOutSine:
      return 0.5 * (1.0 - math.cos(math.pi * t));
    case MotionEase.outBack:
      return 1.0 +
          2.70158 * math.pow(t - 1.0, 3).toDouble() +
          1.70158 * math.pow(t - 1.0, 2).toDouble();
    case MotionEase.outExpo:
      // Samakan dengan Rust (tanpa clamp khusus di u=1).
      return 1.0 - math.pow(2.0, -10.0 * t).toDouble();
    case MotionEase.spring:
      return 1.0 -
          math.cos(t * 4.5 * math.pi) * math.exp(-t * 5.0);
  }
}

double lerpEase(double a, double b, MotionEase ease, double u) =>
    a + (b - a) * easeValue(ease, u);
