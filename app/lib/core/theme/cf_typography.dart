// Sistem tipografi ClipForge menggunakan font Geist.
// Lihat DESIGN.md §3.7.

import 'package:flutter/material.dart';
import 'package:google_fonts/google_fonts.dart';

import 'cf_colors.dart';

/// Gaya teks standar ClipForge berdasarkan Geist.
abstract final class CfTypography {
  /// Membuat TextTheme lengkap dengan warna default [CfColors.textPrimary].
  static TextTheme textTheme() {
    // Basis dari GoogleFonts, lalu override per gaya.
    final base = GoogleFonts.notoSansTextTheme(
      const TextTheme(),
    );

    return base.copyWith(
      // display: 32/40 w600 — banner beranda, judul layar kosong
      displayLarge: _geist(32, 40, FontWeight.w600),
      // headline: 24/32 w600 — judul layar
      headlineLarge: _geist(24, 32, FontWeight.w600),
      // title: 18/24 w600 — judul panel dan kartu
      titleLarge: _geist(18, 24, FontWeight.w600),
      // body: 14/20 w400 — teks isi, transkrip
      bodyMedium: _geist(14, 20, FontWeight.w400),
      // body-strong: 14/20 w600 — penekanan dalam teks
      bodyLarge: _geist(14, 20, FontWeight.w600),
      // label: 12/16 w500 — label tombol, chip, tab
      labelMedium: _geist(12, 16, FontWeight.w500),
      // caption: 11/14 w400 — keterangan, metadata
      bodySmall: _geist(11, 14, FontWeight.w400),
      // labelSmall dipakai untuk timecode — lihat [timecode] di bawah
      labelSmall: _geistMono(13, 16, FontWeight.w500),
    );
  }

  // ── Gaya individual untuk akses langsung ──────────────────────────────────

  /// 32/40 w600 — banner beranda, judul layar kosong.
  static TextStyle get display => _geist(32, 40, FontWeight.w600);

  /// 24/32 w600 — judul layar.
  static TextStyle get headline => _geist(24, 32, FontWeight.w600);

  /// 18/24 w600 — judul panel dan kartu.
  static TextStyle get title => _geist(18, 24, FontWeight.w600);

  /// 14/20 w400 — teks isi, transkrip.
  static TextStyle get body => _geist(14, 20, FontWeight.w400);

  /// 14/20 w600 — penekanan dalam teks.
  static TextStyle get bodyStrong => _geist(14, 20, FontWeight.w600);

  /// 12/16 w500 — label tombol, chip, tab.
  static TextStyle get label => _geist(12, 16, FontWeight.w500);

  /// 11/14 w400 — keterangan, metadata.
  static TextStyle get caption => _geist(11, 14, FontWeight.w400);

  /// 13/16 w500 Geist Mono, angka tabular — waktu dan durasi klip.
  static TextStyle get timecode => _geistMono(13, 16, FontWeight.w500);

  // ── Pembantu internal ─────────────────────────────────────────────────────

  static TextStyle _geist(
    double size,
    double height,
    FontWeight weight,
  ) =>
      GoogleFonts.notoSans(
        fontSize: size,
        height: height / size,
        fontWeight: weight,
        color: CfColors.textPrimary,
      );

  static TextStyle _geistMono(
    double size,
    double height,
    FontWeight weight,
  ) =>
      GoogleFonts.notoSansMono(
        fontSize: size,
        height: height / size,
        fontWeight: weight,
        color: CfColors.textPrimary,
        fontFeatures: const [FontFeature.tabularFigures()],
      );
}
