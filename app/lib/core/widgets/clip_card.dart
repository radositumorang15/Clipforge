// Kartu kandidat klip untuk daftar review dan preview.
// Lihat DESIGN.md §4.5 dan PRD Bagian 12.

import 'package:flutter/material.dart';
import 'package:lucide_icons/lucide_icons.dart';
import '../models/clip.dart';
import '../theme/cf_colors.dart';
import '../theme/cf_radius.dart';
import '../theme/cf_space.dart';
import '../theme/cf_track_colors.dart';
import 'score_bar.dart';
import 'score_bar_group.dart';

class ClipCard extends StatelessWidget {
  const ClipCard({
    super.key,
    required this.clip,
    this.isSelected = false,
    this.onTap,
    this.onApprove,
    this.onReject,
  });

  final Clip clip;
  final bool isSelected;
  final VoidCallback? onTap;
  final VoidCallback? onApprove;
  final VoidCallback? onReject;

  @override
  Widget build(BuildContext context) {
    // Bangun data sinyal skor dari model Clip
    final signals = [
      ScoreBarData(
        signal: ScoreSignal.hook,
        score: clip.hookScore ?? 0.0,
      ),
      ScoreBarData(
        signal: ScoreSignal.punchline,
        score: clip.punchlineScore ?? 0.0,
      ),
      ScoreBarData(
        signal: ScoreSignal.climax,
        score: clip.climaxScore ?? 0.0,
      ),
      ScoreBarData(
        signal: ScoreSignal.standalone,
        score: clip.standaloneScore ?? 0.0,
      ),
      ScoreBarData(
        signal: ScoreSignal.audioEvent,
        score: clip.audioEventScore ?? 0.0,
      ),
      ScoreBarData(
        signal: ScoreSignal.visual,
        score: clip.visualScore ?? 0.0,
      ),
    ];

    return Material(
      color: isSelected ? CfColors.surfaceRaised : CfColors.surface,
      borderRadius: CfRadius.bLg,
      child: InkWell(
        onTap: onTap,
        borderRadius: CfRadius.bLg,
        child: Container(
          decoration: BoxDecoration(
            borderRadius: CfRadius.bLg,
            border: Border.all(
              color: isSelected ? CfColors.brand : CfColors.border,
              width: isSelected ? 2 : 1,
            ),
          ),
          padding: const EdgeInsets.all(CfSpace.s4),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  // Placeholder thumbnail 9:16
                  Container(
                    width: 54,
                    height: 96,
                    decoration: BoxDecoration(
                      color: CfColors.surfaceRaised,
                      borderRadius: CfRadius.bMd,
                      border: Border.all(color: CfColors.border),
                    ),
                    child: Stack(
                      alignment: Alignment.center,
                      children: [
                        const Icon(
                          LucideIcons.play,
                          size: 20,
                          color: CfColors.textTertiary,
                        ),
                        Positioned(
                          bottom: 4,
                          child: Container(
                            padding: const EdgeInsets.symmetric(
                              horizontal: 4,
                              vertical: 1,
                            ),
                            decoration: BoxDecoration(
                              color: Colors.black.withValues(alpha: 0.7),
                              borderRadius: CfRadius.bXs,
                            ),
                            child: Text(
                              clip.durationLabel,
                              style: const TextStyle(
                                color: CfColors.textPrimary,
                                fontSize: 9,
                                fontFamily: 'GeistMono',
                              ),
                            ),
                          ),
                        ),
                      ],
                    ),
                  ),
                  const SizedBox(width: CfSpace.s3),
                  // Informasi utama klip
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Row(
                          mainAxisAlignment: MainAxisAlignment.spaceBetween,
                          children: [
                            // Rentang waktu
                            Text(
                              clip.timeRangeLabel,
                              style: const TextStyle(
                                color: CfColors.textSecondary,
                                fontSize: 12,
                                fontFamily: 'GeistMono',
                              ),
                            ),
                            // Badge skor total
                            Container(
                              padding: const EdgeInsets.symmetric(
                                horizontal: CfSpace.s2,
                                vertical: 2,
                              ),
                              decoration: BoxDecoration(
                                color: CfColors.brandContainer,
                                borderRadius: CfRadius.bPill,
                              ),
                              child: Row(
                                mainAxisSize: MainAxisSize.min,
                                children: [
                                  const Icon(
                                    LucideIcons.sparkles,
                                    size: 11,
                                    color: CfColors.brand,
                                  ),
                                  const SizedBox(width: 3),
                                  Text(
                                    (clip.compositeScore ?? 0.0).toStringAsFixed(2),
                                    style: const TextStyle(
                                      color: CfColors.brand,
                                      fontSize: 12,
                                      fontWeight: FontWeight.bold,
                                      fontFamily: 'GeistMono',
                                    ),
                                  ),
                                ],
                              ),
                            ),
                          ],
                        ),
                        const SizedBox(height: CfSpace.s1),
                        // Hook headline
                        Text(
                          (clip.hookHeadline != null && clip.hookHeadline!.isNotEmpty)
                              ? clip.hookHeadline!
                              : (clip.title ?? 'Kandidat klip'),
                          style: const TextStyle(
                            color: CfColors.textPrimary,
                            fontSize: 14,
                            fontWeight: FontWeight.w600,
                          ),
                          maxLines: 2,
                          overflow: TextOverflow.ellipsis,
                        ),
                        const SizedBox(height: CfSpace.s1),
                        // Alasan skor satu kalimat
                        if (clip.reason != null && clip.reason!.isNotEmpty)
                          Text(
                            clip.reason!,
                            style: const TextStyle(
                              color: CfColors.textTertiary,
                              fontSize: 11,
                            ),
                            maxLines: 2,
                            overflow: TextOverflow.ellipsis,
                          ),
                      ],
                    ),
                  ),
                ],
              ),
              const SizedBox(height: CfSpace.s3),
              // Bar sinyal skor (top 3 di mode kartu)
              ScoreBarGroup(signals: signals, compact: true),
            ],
          ),
        ),
      ),
    );
  }
}
