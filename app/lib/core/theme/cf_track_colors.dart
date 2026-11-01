// ThemeExtension untuk warna trek timeline dan pemetaan sinyal skor.
// Lihat DESIGN.md §3.4 dan §3.5.

import 'package:flutter/material.dart';
import 'cf_colors.dart';

/// Warna trek timeline — diakses lewat `Theme.of(context).extension<CfTrackColors>()`.
@immutable
class CfTrackColors extends ThemeExtension<CfTrackColors> {
  const CfTrackColors({
    required this.video,
    required this.audio,
    required this.text,
    required this.effect,
    required this.voice,
    required this.caption,
    required this.overlay,
  });

  /// Klip video utama (bingkai kuning).
  final Color video;

  /// Musik dan efek suara.
  final Color audio;

  /// Hook headline dan teks.
  final Color text;

  /// Filter dan preset warna.
  final Color effect;

  /// Voice over dan audio enhancement.
  final Color voice;

  /// Caption per kata.
  final Color caption;

  /// Watermark, timer bar, intro dan outro.
  final Color overlay;

  /// Nilai bawaan sesuai DESIGN.md §3.4.
  static const standard = CfTrackColors(
    video: Color(0xFFF6C214),
    audio: Color(0xFFA27CF4),
    text: Color(0xFF22B866),
    effect: Color(0xFFF2456C),
    voice: Color(0xFF169DDF),
    caption: Color(0xFF2FD3B7),
    overlay: Color(0xFFE08A3C),
  );

  @override
  CfTrackColors copyWith({
    Color? video,
    Color? audio,
    Color? text,
    Color? effect,
    Color? voice,
    Color? caption,
    Color? overlay,
  }) =>
      CfTrackColors(
        video: video ?? this.video,
        audio: audio ?? this.audio,
        text: text ?? this.text,
        effect: effect ?? this.effect,
        voice: voice ?? this.voice,
        caption: caption ?? this.caption,
        overlay: overlay ?? this.overlay,
      );

  @override
  CfTrackColors lerp(CfTrackColors? other, double t) {
    if (other == null) return this;
    return CfTrackColors(
      video: Color.lerp(video, other.video, t)!,
      audio: Color.lerp(audio, other.audio, t)!,
      text: Color.lerp(text, other.text, t)!,
      effect: Color.lerp(effect, other.effect, t)!,
      voice: Color.lerp(voice, other.voice, t)!,
      caption: Color.lerp(caption, other.caption, t)!,
      overlay: Color.lerp(overlay, other.overlay, t)!,
    );
  }
}

/// Pemetaan sinyal skor ke warna sesuai DESIGN.md §3.5.
/// Setiap sinyal memakai warna yang sudah ada di CfColors atau CfTrackColors,
/// tidak ada hex baru.
enum ScoreSignal {
  /// Skor total — memakai brand (#2FD3B7).
  totalScore,

  /// Hook — memakai selection (#F6C214).
  hook,

  /// Punchline — memakai track-effect (#F2456C).
  punchline,

  /// Climax — memakai track-audio (#A27CF4).
  climax,

  /// Standalone — memakai track-voice (#169DDF).
  standalone,

  /// Event audio (tawa, sorak) — memakai track-text (#22B866).
  audioEvent,

  /// Visual — memakai track-overlay (#E08A3C).
  visual;

  /// Mengembalikan warna yang sesuai untuk sinyal ini.
  Color get color => switch (this) {
        totalScore => CfColors.brand,
        hook => CfColors.selection,
        punchline => CfTrackColors.standard.effect,
        climax => CfTrackColors.standard.audio,
        standalone => CfTrackColors.standard.voice,
        audioEvent => CfTrackColors.standard.text,
        visual => CfTrackColors.standard.overlay,
      };

  /// Label yang bisa ditampilkan ke pengguna.
  String get label => switch (this) {
        totalScore => 'Total',
        hook => 'Hook',
        punchline => 'Punchline',
        climax => 'Climax',
        standalone => 'Standalone',
        audioEvent => 'Audio Event',
        visual => 'Visual',
      };
}
