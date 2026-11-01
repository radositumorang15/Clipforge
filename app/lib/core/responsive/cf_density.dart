// Pembantu kepadatan (density) untuk perbedaan ukuran kontrol HP vs desktop.
// Lihat DESIGN.md §3.8 dan §6 butir 6.

import 'package:flutter/widgets.dart';

import 'adaptive_layout.dart';

/// Menyediakan ukuran kontrol dan spasi berdasarkan kelas ukuran jendela.
///
/// Desktop memakai kontrol 40 dp dan ikon lebih kecil.
/// HP memakai kontrol 48 dp sesuai pedoman target sentuh.
abstract final class CfDensity {
  // ── Tinggi kontrol ─────────────────────────────────────────────────────────

  /// Tinggi tombol dan field input: 48 dp (HP) atau 40 dp (desktop).
  static double controlHeight(BuildContext context) =>
      _isDesktop(context) ? 40.0 : 48.0;

  /// Tinggi blok trek timeline: 40 dp (HP) atau 32 dp (desktop).
  static double trackHeight(BuildContext context) =>
      _isDesktop(context) ? 32.0 : 40.0;

  // ── Ukuran ikon ────────────────────────────────────────────────────────────

  /// Ukuran ikon utama: 24 dp (HP) atau 20 dp (desktop).
  static double iconSize(BuildContext context) =>
      _isDesktop(context) ? 20.0 : 24.0;

  /// Ukuran ikon besar untuk tombol aksi cepat: 32 dp di semua platform.
  static const double iconSizeLarge = 32.0;

  // ── Spasi ──────────────────────────────────────────────────────────────────

  /// Spasi antar elemen: 8 dp (desktop) atau 12 dp (HP).
  static double spacingTight(BuildContext context) =>
      _isDesktop(context) ? 8.0 : 12.0;

  /// Spasi standar: 12 dp (desktop) atau 16 dp (HP).
  static double spacingNormal(BuildContext context) =>
      _isDesktop(context) ? 12.0 : 16.0;

  // ── Target sentuh minimal ──────────────────────────────────────────────────

  /// Target sentuh minimal: 48 dp (HP) atau 36 dp (desktop).
  static double minTouchTarget(BuildContext context) =>
      _isDesktop(context) ? 36.0 : 48.0;

  // ── Internal ───────────────────────────────────────────────────────────────

  static bool _isDesktop(BuildContext context) {
    final width = MediaQuery.sizeOf(context).width;
    return windowClassOf(width).isDesktop;
  }
}
