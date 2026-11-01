// Token radius sudut untuk komponen UI.
// Lihat DESIGN.md §3.8.

import 'package:flutter/material.dart';

/// Token radius sudut — tersedia dalam bentuk [Radius] dan [BorderRadius].
abstract final class CfRadius {
  // ── Radius.circular ────────────────────────────────────────────────────────

  /// Handle trim, tag kecil.
  static const xs = Radius.circular(6);

  /// Blok trek, chip persegi.
  static const sm = Radius.circular(8);

  /// Field, tombol, kartu kecil.
  static const md = Radius.circular(12);

  /// Kartu, panel.
  static const lg = Radius.circular(16);

  /// Sheet, banner.
  static const xl = Radius.circular(24);

  /// Chip, tombol aksi bulat, tombol tambah.
  static const pill = Radius.circular(999);

  // ── BorderRadius.all (pintasan untuk shape) ────────────────────────────────

  /// Handle trim, tag kecil.
  static const bXs = BorderRadius.all(xs);

  /// Blok trek, chip persegi.
  static const bSm = BorderRadius.all(sm);

  /// Field, tombol, kartu kecil.
  static const bMd = BorderRadius.all(md);

  /// Kartu, panel.
  static const bLg = BorderRadius.all(lg);

  /// Sheet, banner.
  static const bXl = BorderRadius.all(xl);

  /// Chip, tombol aksi bulat, tombol tambah.
  static const bPill = BorderRadius.all(pill);
}
