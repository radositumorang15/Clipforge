import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/widgets.dart';

/// Kurva gerak teks hasil ukur video referensi podcast (30 fps, 1024x576).
///
/// Entry naik 500 ms:
///  dy = riseLines*lineH*(1-p)^2
///  dx = -dy*(9/74)
///  blur = blurLines*lineH*(1-p)
///  opacity = p
class TextEnterRise {
  static const int durationMs = 500;
  static const double riseLines = 1.6;
  static const double blurLines = 0.11;
  static const double dxRatio = 9 / 74;

  static ({double dx, double dy, double sigma, double opacity}) at(
    double localMs,
    double lineHeight,
  ) {
    final p = (localMs / durationMs).clamp(0.0, 1.0);
    final q = (1 - p) * (1 - p);
    final dy = riseLines * lineHeight * q;
    return (
      dx: -dy * dxRatio,
      dy: dy,
      sigma: blurLines * lineHeight * (1 - p),
      opacity: p,
    );
  }
}

/// Exit: blur naik, lalu geser (keyframe terukur @ lebar 1024).
class TextExit {
  static const blurKeys = <(int, double)>[
    (0, 0),
    (67, 1),
    (233, 2),
    (567, 3),
    (633, 5),
    (667, 8),
    (733, 10),
  ];

  /// Setelah +733 ms dari awal exit.
  static const pushKeys = <(int, double)>[
    (0, 0),
    (67, -4),
    (133, -11),
    (200, -22),
    (267, -41),
    (333, -52),
    (400, -58),
    (533, -66),
    (667, -71),
    (1067, -79),
    (1267, -82),
  ];

  static const int pushDelayMs = 733;
  static const int totalMs = 1267;

  static double _lerp(List<(int, double)> k, double t) {
    if (t <= k.first.$1) return k.first.$2;
    for (var i = 1; i < k.length; i++) {
      if (t <= k[i].$1) {
        final a = k[i - 1], b = k[i];
        final u = (t - a.$1) / (b.$1 - a.$1);
        return a.$2 + (b.$2 - a.$2) * u;
      }
    }
    return k.last.$2;
  }

  static ({double sigma, double dx}) at(double msSinceExit, double frameWidth) {
    final s = frameWidth / 1024.0;
    final sigma = _lerp(blurKeys, msSinceExit) * s;
    final dx = _lerp(pushKeys, msSinceExit - pushDelayMs) * s;
    return (sigma: sigma, dx: dx);
  }
}

class MotionText extends StatelessWidget {
  const MotionText({
    super.key,
    required this.child,
    required this.sigma,
    required this.dx,
    required this.dy,
    required this.opacity,
  });

  final Widget child;
  final double sigma, dx, dy, opacity;

  @override
  Widget build(BuildContext context) {
    Widget w = child;
    final s = sigma.isFinite ? sigma.clamp(0.0, 64.0) : 0.0;
    if (s > 0.15) {
      w = ImageFiltered(
        imageFilter: ui.ImageFilter.blur(
          sigmaX: s,
          sigmaY: s,
          tileMode: TileMode.decal,
        ),
        child: w,
      );
    }
    return Opacity(
      opacity: opacity.clamp(0.0, 1.0),
      child: Transform.translate(offset: Offset(dx, dy), child: w),
    );
  }
}

/// Vignette simetris (podcast) atau kanan saja (Poins).
LinearGradient vignetteGradient({
  double edge = 0.5,
  double start = 0.28,
  double ramp = 0.22,
  double power = 1.3,
  bool rightOnly = false,
  double rightStart = 0.65,
  double rightWidth = 0.35,
  int steps = 32,
}) {
  final colors = <Color>[];
  final stops = <double>[];
  for (var i = 0; i <= steps; i++) {
    final x = i / steps;
    double u;
    if (rightOnly) {
      u = ((x - rightStart) / rightWidth).clamp(0.0, 1.0);
    } else {
      u = ((x - 0.5).abs() - start) / ramp;
      u = u.clamp(0.0, 1.0);
    }
    final a = edge * math.pow(u, power);
    colors.add(Color.fromRGBO(0, 0, 0, a.toDouble()));
    stops.add(x);
  }
  return LinearGradient(
    begin: Alignment.centerLeft,
    end: Alignment.centerRight,
    colors: colors,
    stops: stops,
  );
}
