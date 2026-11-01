// ThemeExtension untuk warna trek timeline dan sinyal skor.
import 'package:flutter/material.dart';

/// Warna trek di timeline editor (§3.4 DESIGN.md).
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

  final Color video, audio, text, effect, voice, caption, overlay;

  /// Nilai standar sesuai DESIGN.md §3.4.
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
