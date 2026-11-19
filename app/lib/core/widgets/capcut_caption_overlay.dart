// Widget Overlay Animasi Subtitle Kata per Kata ala CapCut / Alex Hormozi (PRD §16.1, FR-62, FR-67).
// Menampilkan transkrip ucapan video dengan animasi karaoke glow, pop bounce, dan 14 visual style presets.

import 'package:flutter/material.dart';
import '../models/transcript_word.dart';

class CapCutCaptionOverlay extends StatelessWidget {
  const CapCutCaptionOverlay({
    super.key,
    required this.words,
    required this.currentPlaybackMs,
    this.style = 'futuristic',
    this.activeColor,
    this.activeColorHex,
    this.fontFamily = 'Montserrat',
    this.isUppercase = true,
    this.fontSize = 16.0,
    this.animationType = 'pop',
  });

  final List<TranscriptWord> words;
  final int currentPlaybackMs;
  final String style;
  final Color? activeColor;
  final String? activeColorHex;
  final String fontFamily;
  final bool isUppercase;
  final double fontSize;
  final String animationType;

  static Color parseHex(String? hexStr, Color fallback) {
    if (hexStr == null || hexStr.isEmpty) return fallback;
    final clean = hexStr.replaceAll('#', '').trim();
    if (clean.length == 6) {
      final val = int.tryParse('FF$clean', radix: 16);
      if (val != null) return Color(val);
    } else if (clean.length == 8) {
      final val = int.tryParse(clean, radix: 16);
      if (val != null) return Color(val);
    }
    return fallback;
  }

  /// Binary search pada kata terurut by startMs (O(log n) per frame).
  static int activeWordIndex(List<TranscriptWord> words, int ms) {
    if (words.isEmpty) return 0;
    if (ms < words.first.startMs) return 0;
    if (ms > words.last.endMs) return words.length - 1;
    var lo = 0;
    var hi = words.length - 1;
    while (lo <= hi) {
      final mid = (lo + hi) >> 1;
      final w = words[mid];
      if (ms < w.startMs) {
        hi = mid - 1;
      } else if (ms > w.endMs) {
        lo = mid + 1;
      } else {
        return mid;
      }
    }
    return lo.clamp(0, words.length - 1);
  }

  @override
  Widget build(BuildContext context) {
    if (words.isEmpty) return const SizedBox.shrink();

    final currentIdx = activeWordIndex(words, currentPlaybackMs);
    final activeWord = words[currentIdx];
    final inRange = currentPlaybackMs >= activeWord.startMs &&
        currentPlaybackMs <= activeWord.endMs;

    // Tentukan jendela 3 kata yang ditampilkan sekaligus di layar (PRD §16.1 max_words: 3)
    final startIdx = (currentIdx - 1).clamp(0, words.length);
    final endIdx = (currentIdx + 2).clamp(0, words.length);
    final visibleWords = words.sublist(startIdx, endIdx);

    // 2. Resolusi gaya berdasarkan 14 preset visual ClipForge
    final normalizedStyle = style.toLowerCase().trim();
    final presetConfig = _resolvePresetConfig(normalizedStyle);

    Color resolvedActiveColor;
    if (activeColor != null) {
      resolvedActiveColor = activeColor!;
    } else if (activeColorHex != null && activeColorHex!.isNotEmpty) {
      resolvedActiveColor = parseHex(activeColorHex, presetConfig.defaultActiveColor);
    } else {
      resolvedActiveColor = presetConfig.defaultActiveColor;
    }

    final isHighlightBox = normalizedStyle == 'highlight_box' || normalizedStyle == 'netflix';

    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
      decoration: isHighlightBox
          ? BoxDecoration(
              color: Colors.black.withValues(alpha: 0.8),
              borderRadius: BorderRadius.circular(8),
              border: Border.all(
                color: resolvedActiveColor.withValues(alpha: 0.6),
                width: 1.5,
              ),
            )
          : null,
      child: Wrap(
        alignment: WrapAlignment.center,
        crossAxisAlignment: WrapCrossAlignment.center,
        spacing: 6,
        runSpacing: 4,
        children: visibleWords.map((wordItem) {
          final isCurrent = inRange && wordItem.idx == activeWord.idx;
          return _CapCutWordTile(
            word: isUppercase ? wordItem.word.toUpperCase() : wordItem.word,
            isCurrent: isCurrent,
            activeColor: resolvedActiveColor,
            fontFamily: fontFamily,
            baseFontSize: fontSize,
            animationType: animationType,
            presetConfig: presetConfig,
          );
        }).toList(),
      ),
    );
  }

  static _CaptionPresetConfig _resolvePresetConfig(String s) {
    switch (s) {
      case 'mozi_opus':
        return const _CaptionPresetConfig(
          defaultActiveColor: Color(0xFF22C55E),
          isBoxFill: false,
          strokeWidth: 4.0,
          scaleBoost: 1.25,
          fontStyle: FontStyle.normal,
          letterSpacing: 0.0,
          glowRadius: 10.0,
        );
      case 'burn_text':
        return const _CaptionPresetConfig(
          defaultActiveColor: Color(0xFF22C55E),
          isBoxFill: false,
          strokeWidth: 4.5,
          scaleBoost: 1.22,
          fontStyle: FontStyle.italic,
          letterSpacing: 0.5,
          glowRadius: 12.0,
        );
      case 'dramatic_bangers':
      case 'bold_bounce':
        return const _CaptionPresetConfig(
          defaultActiveColor: Color(0xFFFACC15),
          isBoxFill: false,
          strokeWidth: 4.2,
          scaleBoost: 1.28,
          fontStyle: FontStyle.normal,
          letterSpacing: 1.0,
          glowRadius: 8.0,
        );
      case 'golden_words':
        return const _CaptionPresetConfig(
          defaultActiveColor: Color(0xFFEAB308),
          isBoxFill: false,
          strokeWidth: 3.5,
          scaleBoost: 1.18,
          fontStyle: FontStyle.normal,
          letterSpacing: 0.8,
          glowRadius: 8.0,
        );
      case 'artistic':
        return const _CaptionPresetConfig(
          defaultActiveColor: Color(0xFFF97316),
          isBoxFill: false,
          strokeWidth: 3.5,
          scaleBoost: 1.20,
          fontStyle: FontStyle.normal,
          letterSpacing: 0.5,
          glowRadius: 9.0,
        );
      case 'fill_block':
        return const _CaptionPresetConfig(
          defaultActiveColor: Colors.black,
          isBoxFill: true,
          boxBgColor: Colors.white,
          strokeWidth: 0.0,
          scaleBoost: 1.20,
          fontStyle: FontStyle.normal,
          letterSpacing: 0.5,
          glowRadius: 0.0,
        );
      case 'popping':
        return const _CaptionPresetConfig(
          defaultActiveColor: Color(0xFF22C55E),
          isBoxFill: false,
          strokeWidth: 4.0,
          scaleBoost: 1.30,
          fontStyle: FontStyle.normal,
          letterSpacing: 0.2,
          glowRadius: 8.0,
        );
      case 'futuristic':
        return const _CaptionPresetConfig(
          defaultActiveColor: Color(0xFF38BDF8),
          isBoxFill: false,
          strokeWidth: 3.8,
          scaleBoost: 1.20,
          fontStyle: FontStyle.normal,
          letterSpacing: 0.6,
          glowRadius: 14.0,
        );
      case 'classical':
      case 'classic_clean':
        return const _CaptionPresetConfig(
          defaultActiveColor: Color(0xFF22C55E),
          isBoxFill: false,
          strokeWidth: 3.2,
          scaleBoost: 1.15,
          fontStyle: FontStyle.normal,
          letterSpacing: 0.4,
          glowRadius: 6.0,
        );
      case 'classical_v2':
      case 'minimal_sub':
        return const _CaptionPresetConfig(
          defaultActiveColor: Colors.white,
          isBoxFill: false,
          strokeWidth: 3.0,
          scaleBoost: 1.12,
          fontStyle: FontStyle.normal,
          letterSpacing: 0.2,
          glowRadius: 4.0,
        );
      case 'rapid_modern':
        return const _CaptionPresetConfig(
          defaultActiveColor: Color(0xFF22C55E),
          isBoxFill: false,
          strokeWidth: 3.8,
          scaleBoost: 1.18,
          fontStyle: FontStyle.normal,
          letterSpacing: -0.3,
          glowRadius: 7.0,
        );
      case 'virality':
        return const _CaptionPresetConfig(
          defaultActiveColor: Colors.white,
          isBoxFill: false,
          strokeWidth: 4.0,
          scaleBoost: 1.25,
          fontStyle: FontStyle.normal,
          letterSpacing: 0.5,
          glowRadius: 10.0,
        );
      case 'movie':
        return const _CaptionPresetConfig(
          defaultActiveColor: Color(0xFFFACC15),
          isBoxFill: false,
          strokeWidth: 2.8,
          scaleBoost: 1.10,
          fontStyle: FontStyle.normal,
          letterSpacing: 0.8,
          glowRadius: 4.0,
        );
      case 'oldy':
        return const _CaptionPresetConfig(
          defaultActiveColor: Color(0xFFE5E7EB),
          isBoxFill: false,
          strokeWidth: 3.0,
          scaleBoost: 1.10,
          fontStyle: FontStyle.normal,
          letterSpacing: 0.6,
          glowRadius: 5.0,
        );
      default:
        return const _CaptionPresetConfig(
          defaultActiveColor: Color(0xFF38BDF8),
          isBoxFill: false,
          strokeWidth: 3.8,
          scaleBoost: 1.20,
          fontStyle: FontStyle.normal,
          letterSpacing: 0.4,
          glowRadius: 10.0,
        );
    }
  }
}

class _CaptionPresetConfig {
  const _CaptionPresetConfig({
    required this.defaultActiveColor,
    required this.isBoxFill,
    this.boxBgColor,
    required this.strokeWidth,
    required this.scaleBoost,
    required this.fontStyle,
    required this.letterSpacing,
    required this.glowRadius,
  });

  final Color defaultActiveColor;
  final bool isBoxFill;
  final Color? boxBgColor;
  final double strokeWidth;
  final double scaleBoost;
  final FontStyle fontStyle;
  final double letterSpacing;
  final double glowRadius;
}

/// Satu kata individual dengan animasi pembesaran (pop/bounce), text stroke outline, dan glowing highlight.
class _CapCutWordTile extends StatelessWidget {
  const _CapCutWordTile({
    required this.word,
    required this.isCurrent,
    required this.activeColor,
    required this.fontFamily,
    required this.baseFontSize,
    required this.animationType,
    required this.presetConfig,
  });

  final String word;
  final bool isCurrent;
  final Color activeColor;
  final String fontFamily;
  final double baseFontSize;
  final String animationType;
  final _CaptionPresetConfig presetConfig;

  @override
  Widget build(BuildContext context) {
    double targetScale = 1.0;
    if (isCurrent) {
      if (animationType == 'none') {
        targetScale = 1.0;
      } else if (animationType == 'fade') {
        targetScale = 1.05;
      } else {
        targetScale = presetConfig.scaleBoost; // pop / bounce
      }
    }

    final currentFontWeight = isCurrent ? FontWeight.w900 : FontWeight.w800;

    // Jika mode fill_block aktif pada kata saat ini: tampilkan box putih berlatar belakang
    if (isCurrent && presetConfig.isBoxFill) {
      return AnimatedScale(
        scale: targetScale,
        duration: const Duration(milliseconds: 120),
        curve: Curves.easeOutBack,
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
          decoration: BoxDecoration(
            color: presetConfig.boxBgColor ?? Colors.white,
            borderRadius: BorderRadius.circular(4),
            boxShadow: [
              BoxShadow(
                color: Colors.black.withValues(alpha: 0.4),
                blurRadius: 4,
                offset: const Offset(1, 2),
              ),
            ],
          ),
          child: Text(
            word,
            textAlign: TextAlign.center,
            style: TextStyle(
              fontSize: baseFontSize,
              fontFamily: fontFamily,
              fontWeight: FontWeight.w900,
              fontStyle: presetConfig.fontStyle,
              letterSpacing: presetConfig.letterSpacing,
              color: Colors.black,
            ),
          ),
        ),
      );
    }

    final hasStroke = presetConfig.strokeWidth > 0;
    final strokeW = isCurrent ? presetConfig.strokeWidth : (presetConfig.strokeWidth * 0.75).clamp(2.0, 4.0);

    return AnimatedScale(
      scale: targetScale,
      duration: const Duration(milliseconds: 120),
      curve: Curves.easeOutBack,
      child: Stack(
        alignment: Alignment.center,
        children: [
          // Lapisan 1: Text Stroke Hitam Pekat
          if (hasStroke)
            Text(
              word,
              textAlign: TextAlign.center,
              style: TextStyle(
                fontSize: baseFontSize,
                fontFamily: fontFamily,
                fontWeight: currentFontWeight,
                fontStyle: presetConfig.fontStyle,
                letterSpacing: presetConfig.letterSpacing,
                foreground: Paint()
                  ..style = PaintingStyle.stroke
                  ..strokeWidth = strokeW
                  ..strokeCap = StrokeCap.round
                  ..strokeJoin = StrokeJoin.round
                  ..color = Colors.black,
              ),
            ),

          // Lapisan 2: Text Fill Berwarna dengan Glowing Shadow sesuai preset
          Text(
            word,
            textAlign: TextAlign.center,
            style: TextStyle(
              fontSize: baseFontSize,
              fontFamily: fontFamily,
              fontWeight: currentFontWeight,
              fontStyle: presetConfig.fontStyle,
              letterSpacing: presetConfig.letterSpacing,
              color: isCurrent ? activeColor : Colors.white,
              shadows: isCurrent
                  ? [
                      if (presetConfig.glowRadius > 0)
                        Shadow(
                          color: activeColor.withValues(alpha: 0.85),
                          blurRadius: presetConfig.glowRadius,
                        ),
                      Shadow(
                        color: Colors.black.withValues(alpha: 0.75),
                        blurRadius: 4,
                        offset: const Offset(1, 2),
                      ),
                    ]
                  : [
                      Shadow(
                        color: Colors.black.withValues(alpha: 0.7),
                        blurRadius: 3,
                        offset: const Offset(1, 1),
                      ),
                    ],
            ),
          ),
        ],
      ),
    );
  }
}
