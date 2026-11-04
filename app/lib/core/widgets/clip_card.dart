// Kartu kandidat klip untuk daftar review dan preview.
// Lihat DESIGN.md §4.5 dan PRD Bagian 12.

import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';
import '../models/clip.dart';
import '../theme/cf_colors.dart';
import '../theme/cf_radius.dart';
import '../theme/cf_space.dart';
import '../theme/cf_track_colors.dart';
import 'score_bar.dart';
import 'cf_thumbnail.dart';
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
                  // Thumbnail snapshot nyata 9:16 dari video
                  CfThumbnail(
                    clipId: clip.id,
                    sourceId: clip.sourceId,
                    width: 58,
                    height: 100,
                    durationLabel: clip.durationLabel,
                    isMotion: clip.motionSpec != null,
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
                            Expanded(
                              child: Text(
                                clip.timeRangeLabel,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: const TextStyle(
                                  color: CfColors.textSecondary,
                                  fontSize: 11,
                                  fontFamily: 'GeistMono',
                                ),
                              ),
                            ),
                            const SizedBox(width: 4),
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
