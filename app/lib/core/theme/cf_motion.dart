// Token gerak (durasi dan kurva animasi).
// Lihat DESIGN.md §3.9.

import 'package:flutter/animation.dart';

/// Token gerak — durasi dan kurva standar untuk animasi.
abstract final class CfMotion {
  // ── Durasi ─────────────────────────────────────────────────────────────────

  /// Hover, tekan, toggle.
  static const fast = Duration(milliseconds: 120);

  /// Buka tutup panel, pergantian tab.
  static const base = Duration(milliseconds: 200);

  /// Sheet, transisi layar, kartu masuk.
  static const slow = Duration(milliseconds: 320);

  // ── Kurva ──────────────────────────────────────────────────────────────────

  /// Kurva untuk elemen yang masuk ke layar.
  static const curveEnter = Curves.easeOutCubic;

  /// Kurva untuk elemen yang keluar dari layar.
  static const curveExit = Curves.easeInCubic;
}
