// Token desain ClipForge — satu-satunya sumber warna, spasi, radius, dan gerak.
// Dilarang menulis Color(0x...) di luar file ini dan extensions.dart.
import 'package:flutter/material.dart';

/// Palet warna ClipForge (tema gelap saja untuk MVP).
abstract final class CfColors {
  // --- Netral (permukaan dan teks) ---
  static const bg = Color(0xFF0C0C0C);
  static const surface = Color(0xFF141414);
  static const surfaceRaised = Color(0xFF1E1E1E);
  static const surfaceHigh = Color(0xFF292929);
  static const fillChip = Color(0xFF313131);
  static const border = Color(0xFF2A2A2A);
  static const borderStrong = Color(0xFF6E6E6E);
  static const textPrimary = Color(0xFFF5F5F5);
  static const textSecondary = Color(0xFFA3A3A3);
  static const textTertiary = Color(0xFF8A8A8A);
  static const textDisabled = Color(0xFF5A5A5A);
  static const onAccent = Color(0xFF0C0C0C);
  static const scrim = Color(0x99000000); // hitam 60%

  // --- Aksen ---
  static const brand = Color(0xFF2FD3B7);
  static const brandPressed = Color(0xFF26B59C);
  static const brandContainer = Color(0xFF0F3B34);
  static const selection = Color(0xFFF6C214);

  // --- Semantik ---
  static const success = Color(0xFF22B866);
  static const warning = Color(0xFFF6C214);
  static const error = Color(0xFFFF5C5C);
  static const info = Color(0xFF169DDF);

  // --- Trek timeline ---
  static const trackVideo = Color(0xFFF6C214);
  static const trackAudio = Color(0xFFA27CF4);
  static const trackText = Color(0xFF22B866);
  static const trackEffect = Color(0xFFF2456C);
  static const trackVoice = Color(0xFF169DDF);
  static const trackCaption = Color(0xFF2FD3B7);
  static const trackOverlay = Color(0xFFE08A3C);
}

/// Spasi berbasis grid 4 dp.
abstract final class CfSpace {
  static const s1 = 4.0;
  static const s2 = 8.0;
  static const s3 = 12.0;
  static const s4 = 16.0;
  static const s5 = 20.0;
  static const s6 = 24.0;
  static const s7 = 32.0;
  static const s8 = 40.0;
  static const s9 = 48.0;
  static const s10 = 64.0;
}

/// Radius sudut.
abstract final class CfRadius {
  static const xs = Radius.circular(6);
  static const sm = Radius.circular(8);
  static const md = Radius.circular(12);
  static const lg = Radius.circular(16);
  static const xl = Radius.circular(24);
  static const pill = Radius.circular(999);
}

/// Durasi dan kurva animasi.
abstract final class CfMotion {
  static const fast = Duration(milliseconds: 120);
  static const base = Duration(milliseconds: 200);
  static const slow = Duration(milliseconds: 320);
  static const curveIn = Curves.easeOutCubic;
  static const curveOut = Curves.easeInCubic;
}
