// Token warna untuk seluruh aplikasi ClipForge.
// Semua warna UI harus diambil dari kelas ini — dilarang menulis Color(0x...)
// di luar file token. Lihat DESIGN.md §3.1–3.3.

import 'package:flutter/material.dart';

/// Token warna netral, aksen, dan semantik ClipForge.
abstract final class CfColors {
  // ── Netral (permukaan & teks) ──────────────────────────────────────────────

  /// Latar aplikasi, area di balik timeline dan bilah navigasi.
  static const bg = Color(0xFF0C0C0C);

  /// Kartu, panel, sheet, area timeline.
  static const surface = Color(0xFF141414);

  /// Field input, kartu di dalam panel, baris terpilih.
  static const surfaceRaised = Color(0xFF1E1E1E);

  /// Tombol sekunder, chip, tab aktif, menu.
  static const surfaceHigh = Color(0xFF292929);

  /// Latar ikon aksi bulat, chip tidak aktif.
  static const fillChip = Color(0xFF313131);

  /// Garis pemisah dan bingkai kartu (dekoratif).
  static const border = Color(0xFF2A2A2A);

  /// Bingkai kontrol yang tidak punya isian (kontras 3:1).
  static const borderStrong = Color(0xFF6E6E6E);

  /// Judul dan teks utama (kontras 16,9:1 di surface).
  static const textPrimary = Color(0xFFF5F5F5);

  /// Teks pendukung, label (7,3:1).
  static const textSecondary = Color(0xFFA3A3A3);

  /// Placeholder, keterangan kecil (5,3:1).
  static const textTertiary = Color(0xFF8A8A8A);

  /// Hanya untuk elemen nonaktif.
  static const textDisabled = Color(0xFF5A5A5A);

  /// Teks dan ikon di atas warna aksen terang — BUKAN putih.
  static const onAccent = Color(0xFF0C0C0C);

  /// Latar di balik dialog dan sheet modal (hitam 60%).
  static const scrim = Color(0x99000000);

  // ── Aksen ──────────────────────────────────────────────────────────────────

  /// Aksi utama, tombol primer, fokus, progres, skor total.
  static const brand = Color(0xFF2FD3B7);

  /// Tombol primer saat ditekan.
  static const brandPressed = Color(0xFF26B59C);

  /// Latar lembut untuk status aktif atau terpilih bernuansa brand.
  static const brandContainer = Color(0xFF0F3B34);

  /// Seleksi klip, handle trim, kata terpilih di transkrip.
  static const selection = Color(0xFFF6C214);

  // ── Semantik (status) ─────────────────────────────────────────────────────

  /// Job selesai, upload berhasil, pengecekan lulus.
  static const success = Color(0xFF22B866);

  /// Peringatan, VRAM mepet, pengecekan dengan catatan.
  static const warning = Color(0xFFF6C214);

  /// Job gagal, validasi gagal, pengecekan gagal.
  static const error = Color(0xFFFF5C5C);

  /// Informasi netral, tautan, tips.
  static const info = Color(0xFF169DDF);
}
