// Widget Overlay Animasi Subtitle Kata per Kata ala CapCut / Alex Hormozi (PRD §16.1, FR-62, FR-67).
// Menampilkan transkrip ucapan video dengan animasi karaoke glow, pop bounce, dan style presets.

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

  @override
  Widget build(BuildContext context) {
    if (words.isEmpty) return const SizedBox.shrink();

    // 1. Cari kata yang sedang aktif pada milidetik saat ini
    TranscriptWord? activeWord = words.where(
      (w) => currentPlaybackMs >= w.startMs && currentPlaybackMs <= w.endMs,
    ).firstOrNull;

    int currentIdx;
    if (activeWord != null) {
      currentIdx = words.indexOf(activeWord);
    } else {
      // Jika video sedang dijeda (pause) atau di antara jeda kalimat, cari kata terdekat
      if (currentPlaybackMs < words.first.startMs) {
        currentIdx = 0;
      } else if (currentPlaybackMs > words.last.endMs) {
        currentIdx = words.length - 1;
      } else {
        final nextWord = words.where((w) => w.startMs >= currentPlaybackMs).firstOrNull;
        if (nextWord != null) {
          currentIdx = words.indexOf(nextWord);
        } else {
          currentIdx = 0;
        }
      }
    }

    // Tentukan jendela 3 kata yang ditampilkan sekaligus di layar (sesuai grouping PRD §16.1 max_words: 3)
    final startIdx = (currentIdx - 1).clamp(0, words.length);
    final endIdx = (currentIdx + 2).clamp(0, words.length);
    final visibleWords = words.sublist(startIdx, endIdx);

    // Tentukan warna aktif berdasarkan parameter atau preset PRD §16.1
    Color resolvedActiveColor;
    if (activeColor != null) {
      resolvedActiveColor = activeColor!;
    } else if (activeColorHex != null && activeColorHex!.isNotEmpty) {
      resolvedActiveColor = parseHex(activeColorHex, const Color(0xFFFFE600));
    } else {
      switch (style.toLowerCase()) {
        case 'bold_bounce':
          resolvedActiveColor = const Color(0xFF00F0FF); // Electric Cyan
          break;
        case 'highlight_box':
          resolvedActiveColor = const Color(0xFF00FF66); // Neon Green
          break;
        case 'classic_clean':
        case 'minimal_sub':
          resolvedActiveColor = const Color(0xFFFFFFFF); // Pure White
          break;
        case 'futuristic':
        default:
          resolvedActiveColor = const Color(0xFFFFE600); // Neon Yellow
          break;
      }
    }

    final isHighlightBox = style.toLowerCase() == 'highlight_box';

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
          final isCurrent = activeWord != null && wordItem.idx == activeWord.idx;
          return _CapCutWordTile(
            word: isUppercase ? wordItem.word.toUpperCase() : wordItem.word,
            isCurrent: isCurrent,
            activeColor: resolvedActiveColor,
            fontFamily: fontFamily,
            baseFontSize: fontSize,
            animationType: animationType,
          );
        }).toList(),
      ),
    );
  }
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
  });

  final String word;
  final bool isCurrent;
  final Color activeColor;
  final String fontFamily;
  final double baseFontSize;
  final String animationType;

  @override
  Widget build(BuildContext context) {
    double targetScale = 1.0;
    if (isCurrent) {
      if (animationType == 'none') {
        targetScale = 1.0;
      } else if (animationType == 'fade') {
        targetScale = 1.05;
      } else {
        targetScale = 1.20; // pop / bounce
      }
    }

    final currentFontWeight = isCurrent ? FontWeight.w900 : FontWeight.w800;

    return AnimatedScale(
      scale: targetScale,
      duration: const Duration(milliseconds: 120),
      curve: Curves.easeOutBack,
      child: Stack(
        alignment: Alignment.center,
        children: [
          // Lapisan 1: Text Stroke Hitam Pekat (Outline CapCut agar selalu kontras di latar video apa pun)
          Text(
            word,
            textAlign: TextAlign.center,
            style: TextStyle(
              fontSize: baseFontSize,
              fontFamily: fontFamily,
              fontWeight: currentFontWeight,
              foreground: Paint()
                ..style = PaintingStyle.stroke
                ..strokeWidth = isCurrent ? 4.0 : 3.0
                ..strokeCap = StrokeCap.round
                ..strokeJoin = StrokeJoin.round
                ..color = Colors.black,
            ),
          ),

          // Lapisan 2: Text Fill Berwarna (Kuning/Cyan cerah saat terucap, Putih saat netral)
          Text(
            word,
            textAlign: TextAlign.center,
            style: TextStyle(
              fontSize: baseFontSize,
              fontFamily: fontFamily,
              fontWeight: currentFontWeight,
              color: isCurrent ? activeColor : Colors.white,
              shadows: isCurrent
                  ? [
                      Shadow(
                        color: activeColor.withValues(alpha: 0.8),
                        blurRadius: 8,
                      ),
                      Shadow(
                        color: Colors.black.withValues(alpha: 0.7),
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
