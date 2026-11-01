// Grup bar skor untuk menampilkan beberapa sinyal kandidat klip.
// Lihat DESIGN.md §4.6.

import 'package:flutter/material.dart';
import '../theme/cf_colors.dart';
import '../theme/cf_space.dart';
import 'score_bar.dart';

/// Komponen kelompok sinyal skor klip dengan opsi ringkas (top 3) dan detail.
class ScoreBarGroup extends StatefulWidget {
  const ScoreBarGroup({
    super.key,
    required this.signals,
    this.compact = false,
  });

  final List<ScoreBarData> signals;
  final bool compact;

  @override
  State<ScoreBarGroup> createState() => _ScoreBarGroupState();
}

class _ScoreBarGroupState extends State<ScoreBarGroup> {
  bool _isExpanded = false;

  @override
  Widget build(BuildContext context) {
    if (widget.signals.isEmpty) return const SizedBox.shrink();

    // Urutkan sinyal berdasarkan skor tertinggi
    final sorted = List<ScoreBarData>.from(widget.signals)
      ..sort((a, b) => b.score.compareTo(a.score));

    final visibleSignals = (widget.compact && !_isExpanded)
        ? sorted.take(3).toList()
        : sorted;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      mainAxisSize: MainAxisSize.min,
      children: [
        for (var i = 0; i < visibleSignals.length; i++) ...[
          if (i > 0) const SizedBox(height: CfSpace.s1),
          ScoreBar(
            score: visibleSignals[i].score,
            label: visibleSignals[i].label,
            color: visibleSignals[i].color,
          ),
        ],
        if (widget.compact && sorted.length > 3) ...[
          const SizedBox(height: CfSpace.s1),
          InkWell(
            onTap: () => setState(() => _isExpanded = !_isExpanded),
            borderRadius: BorderRadius.circular(4),
            child: Padding(
              padding: const EdgeInsets.symmetric(vertical: 2, horizontal: 4),
              child: Text(
                _isExpanded ? 'Tutup detail' : 'Lihat ${sorted.length - 3} sinyal lain',
                style: const TextStyle(
                  color: CfColors.brand,
                  fontSize: 11,
                  fontWeight: FontWeight.w500,
                ),
              ),
            ),
          ),
        ],
      ],
    );
  }
}

