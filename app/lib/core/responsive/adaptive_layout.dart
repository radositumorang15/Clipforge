// Widget layout adaptif berdasarkan kelas ukuran jendela ala Material 3.
// Lihat DESIGN.md §6.

import 'package:flutter/widgets.dart';

/// Kelas ukuran jendela sesuai Material 3 Design.
enum WindowClass {
  /// < 600 dp — HP.
  compact,

  /// 600–839 dp — tablet, jendela desktop sempit.
  medium,

  /// 840–1199 dp — laptop.
  expanded,

  /// ≥ 1200 dp — monitor.
  large,
}

/// Menentukan [WindowClass] berdasarkan lebar layar.
WindowClass windowClassOf(double width) {
  if (width < 600) return WindowClass.compact;
  if (width < 840) return WindowClass.medium;
  if (width < 1200) return WindowClass.expanded;
  return WindowClass.large;
}

/// Extension untuk akses cepat ke properti [WindowClass].
extension WindowClassX on WindowClass {
  /// Apakah kelas ukuran ini termasuk mobile (compact).
  bool get isMobile => this == WindowClass.compact;

  /// Apakah kelas ukuran ini termasuk desktop (expanded atau large).
  bool get isDesktop =>
      this == WindowClass.expanded || this == WindowClass.large;
}

/// Widget layout adaptif yang memilih builder berdasarkan lebar jendela.
///
/// [compact] wajib diisi. Kelas yang lebih besar akan fallback ke kelas
/// terdekat di bawahnya jika builder-nya null.
///
/// ```dart
/// AdaptiveLayout(
///   compact: (ctx) => MobileView(),
///   expanded: (ctx) => DesktopView(),
/// )
/// ```
class AdaptiveLayout extends StatelessWidget {
  const AdaptiveLayout({
    super.key,
    required this.compact,
    this.medium,
    this.expanded,
    this.large,
  });

  /// Builder untuk layar compact (< 600 dp). Wajib.
  final WidgetBuilder compact;

  /// Builder untuk layar medium (600–839 dp). Fallback ke [compact].
  final WidgetBuilder? medium;

  /// Builder untuk layar expanded (840–1199 dp). Fallback ke [medium].
  final WidgetBuilder? expanded;

  /// Builder untuk layar large (≥ 1200 dp). Fallback ke [expanded].
  final WidgetBuilder? large;

  @override
  Widget build(BuildContext context) {
    final width = MediaQuery.sizeOf(context).width;
    final windowClass = windowClassOf(width);

    final builder = switch (windowClass) {
      WindowClass.compact => compact,
      WindowClass.medium => medium ?? compact,
      WindowClass.expanded => expanded ?? medium ?? compact,
      WindowClass.large => large ?? expanded ?? medium ?? compact,
    };

    return builder(context);
  }
}
