import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';
import '../models/clip.dart';
import '../theme/cf_colors.dart';
import '../theme/cf_radius.dart';

/// Strip linimasa visual untuk menampilkan beat-beat gerakan AI di atas linimasa.
class MotionBeatsTimelineStrip extends StatelessWidget {
  const MotionBeatsTimelineStrip({
    super.key,
    required this.clip,
    required this.currentPlaybackMs,
    required this.onSeek,
  });

  final Clip clip;
  final int currentPlaybackMs;
  final ValueChanged<int> onSeek;

  @override
  Widget build(BuildContext context) {
    final beats = (clip.motionSpec?['beats'] as List<dynamic>?) ?? [];
    if (beats.isEmpty) return const SizedBox.shrink();

    final relMs = (currentPlaybackMs - clip.startMs).clamp(0, clip.durationMs);

    return Container(
      height: 32,
      margin: const EdgeInsets.only(bottom: 6),
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
      decoration: BoxDecoration(
        color: CfColors.brand.withValues(alpha: 0.12),
        borderRadius: CfRadius.bSm,
        border: Border.all(color: CfColors.brand.withValues(alpha: 0.4)),
      ),
      child: Row(
        children: [
          const Icon(LucideIcons.sparkles, size: 13, color: CfColors.brand),
          const SizedBox(width: 6),
          const Text(
            'Beats Motion:',
            style: TextStyle(
              color: CfColors.brand,
              fontSize: 11,
              fontWeight: FontWeight.bold,
            ),
          ),
          const SizedBox(width: 8),
          Expanded(
            child: Row(
              children: beats.map((b) {
                final map = b as Map<String, dynamic>;
                final startMs = (map['start_ms'] as num?)?.toInt() ?? 0;
                final endMs = (map['end_ms'] as num?)?.toInt() ?? 3000;
                final dur = (endMs - startMs).clamp(500, 60000);
                final family = map['family']?.toString().replaceAll('_', ' ').toUpperCase();
                final cam = (map['camera'] ?? 'CAM_STATIC')
                    .toString()
                    .replaceAll('CAM_', '');
                final typo = (map['typography'] ?? '')
                    .toString()
                    .replaceAll('TYPO_', '');
                final label = family ?? '$cam · $typo';
                final isActive = relMs >= startMs && relMs <= endMs;

                final sfx = map['audio_sfx'] != null ? ' 🔊' : '';
                final hasPrims =
                    (map['primitives'] as List<dynamic>?)?.isNotEmpty == true
                        ? ' ✨'
                        : '';

                return Expanded(
                  flex: dur,
                  child: InkWell(
                    onTap: () => onSeek(clip.startMs + startMs),
                    child: Container(
                      margin: const EdgeInsets.symmetric(horizontal: 2),
                      padding: const EdgeInsets.symmetric(horizontal: 4),
                      alignment: Alignment.centerLeft,
                      decoration: BoxDecoration(
                        color: isActive
                            ? CfColors.brand
                            : CfColors.surfaceRaised,
                        borderRadius: BorderRadius.circular(4),
                      ),
                      child: Text(
                        '$label$sfx$hasPrims',
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(
                          color: isActive ? Colors.black : CfColors.textPrimary,
                          fontSize: 9,
                          fontWeight: FontWeight.bold,
                        ),
                      ),
                    ),
                  ),
                );
              }).toList(),
            ),
          ),
        ],
      ),
    );
  }
}

