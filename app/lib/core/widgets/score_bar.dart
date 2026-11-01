// Widget bar skor untuk sinyal scoring kandidat klip.
// Lihat DESIGN.md §4.6 dan §3.5.

import 'package:flutter/material.dart';
import '../theme/cf_colors.dart';
import '../theme/cf_radius.dart';
import '../theme/cf_space.dart';
import '../theme/cf_track_colors.dart';

/// Data representasi sinyal skor untuk [ScoreBar].
class ScoreBarData {
  const ScoreBarData({
    required this.signal,
    required this.score,
    this.customLabel,
  });

  final ScoreSignal signal;
  final double score; // 0.0 sampai 1.0
  final String? customLabel;

  String get label => customLabel ?? signal.label;
  Color get color => signal.color;
}

/// Bar skor horizontal individual.
class ScoreBar extends StatelessWidget {
  const ScoreBar({
    super.key,
    required this.score,
    required this.label,
    required this.color,
    this.showLabel = true,
    this.showValue = true,
  });

  final double score; // Rentang 0.0 - 1.0
  final String label;
  final Color color;
  final bool showLabel;
  final bool showValue;

  @override
  Widget build(BuildContext context) {
    final clampedScore = score.clamp(0.0, 1.0);
    final valueText = clampedScore.toStringAsFixed(2);
    final theme = Theme.of(context);

    return Semantics(
      label: '$label $valueText dari 1',
      child: Row(
        children: [
          if (showLabel) ...[
            SizedBox(
              width: 72,
              child: Text(
                label,
                style: theme.textTheme.bodySmall?.copyWith(
                  color: CfColors.textSecondary,
                  fontSize: 11,
                ),
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
              ),
            ),
            const SizedBox(width: CfSpace.s2),
          ],
          Expanded(
            child: ClipRRect(
              borderRadius: CfRadius.bPill,
              child: Container(
                height: 4,
                color: CfColors.surfaceHigh,
                alignment: Alignment.centerLeft,
                child: FractionallySizedBox(
                  widthFactor: clampedScore,
                  child: Container(
                    decoration: BoxDecoration(
                      color: color,
                      borderRadius: CfRadius.bPill,
                    ),
                  ),
                ),
              ),
            ),
          ),
          if (showValue) ...[
            const SizedBox(width: CfSpace.s2),
            SizedBox(
              width: 32,
              child: Text(
                valueText,
                textAlign: TextAlign.end,
                style: theme.textTheme.bodySmall?.copyWith(
                  color: CfColors.textTertiary,
                  fontFamily: 'GeistMono',
                  fontSize: 11,
                ),
              ),
            ),
          ],
        ],
      ),
    );
  }
}

