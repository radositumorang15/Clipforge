import 'package:flutter/material.dart';

import '../models/gaming_composition.dart';
import '../theme/cf_colors.dart';

/// Dedicated Composition Track widget for Gaming Motion Engine (PRD §9, Phase 6).
///
/// Displays AI vs Manual segments, lock state, HUD occlusion warnings, and
/// supports layout switching, split, delete, lock/unlock, and Undo/Redo.
class GamingCompositionTrack extends StatefulWidget {
  const GamingCompositionTrack({
    super.key,
    required this.plan,
    required this.playheadMs,
    required this.onPlanChanged,
  });

  final GamingCompositionPlan plan;
  final int playheadMs;
  final ValueChanged<GamingCompositionPlan> onPlanChanged;

  @override
  State<GamingCompositionTrack> createState() => _GamingCompositionTrackState();
}

class _GamingCompositionTrackState extends State<GamingCompositionTrack> {
  final GamingCompositionHistory _history = GamingCompositionHistory();
  String? _selectedId;

  CompositionSegment? get _selected {
    if (_selectedId == null) return null;
    for (final s in widget.plan.segments) {
      if (s.id == _selectedId) return s;
    }
    return null;
  }

  void _apply(GamingCompositionPlan next) {
    _history.record(widget.plan);
    widget.onPlanChanged(next);
  }

  @override
  Widget build(BuildContext context) {
    final segs = widget.plan.segments;
    final selected = _selected;

    return Container(
      padding: const EdgeInsets.all(10),
      decoration: BoxDecoration(
        color: CfColors.surface,
        borderRadius: BorderRadius.circular(10),
        border: Border.all(color: Colors.white12),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        mainAxisSize: MainAxisSize.min,
        children: [
          Row(
            children: [
              const Icon(Icons.layers_outlined, size: 15, color: CfColors.brand),
              const SizedBox(width: 6),
              const Text(
                'Composition Track (9:16)',
                style: TextStyle(
                  color: CfColors.textPrimary,
                  fontSize: 12,
                  fontWeight: FontWeight.w600,
                ),
              ),
              const Spacer(),
              IconButton(
                key: const Key('gme_undo_btn'),
                tooltip: 'Undo',
                icon: const Icon(Icons.undo, size: 16),
                onPressed: _history.canUndo
                    ? () {
                        final prev = _history.undo(widget.plan);
                        if (prev != null) widget.onPlanChanged(prev);
                      }
                    : null,
              ),
              IconButton(
                key: const Key('gme_redo_btn'),
                tooltip: 'Redo',
                icon: const Icon(Icons.redo, size: 16),
                onPressed: _history.canRedo
                    ? () {
                        final next = _history.redo(widget.plan);
                        if (next != null) widget.onPlanChanged(next);
                      }
                    : null,
              ),
            ],
          ),
          const SizedBox(height: 8),
          SizedBox(
            height: 44,
            child: ListView.separated(
              scrollDirection: Axis.horizontal,
              itemCount: segs.length,
              separatorBuilder: (_, _) => const SizedBox(width: 6),
              itemBuilder: (ctx, i) {
                final seg = segs[i];
                final isSelected = seg.id == _selectedId;
                final isManual = seg.origin == SegmentOrigin.manual;
                final baseColor = isManual ? Colors.teal : Colors.indigo;

                return GestureDetector(
                  key: Key('gme_seg_${seg.id}'),
                  onTap: () => setState(() => _selectedId = seg.id),
                  child: Container(
                    padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
                    decoration: BoxDecoration(
                      color: seg.enabled
                          ? baseColor.withValues(alpha: isSelected ? 0.35 : 0.2)
                          : Colors.white10,
                      borderRadius: BorderRadius.circular(8),
                      border: Border.all(
                        color: isSelected ? CfColors.brand : Colors.white24,
                        width: isSelected ? 1.5 : 1,
                      ),
                    ),
                    child: Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Text(
                          isManual ? 'MANUAL' : 'AI ${(seg.confidence * 100).round()}%',
                          style: TextStyle(
                            color: isManual ? Colors.tealAccent : Colors.amberAccent,
                            fontSize: 9.5,
                            fontWeight: FontWeight.w700,
                          ),
                        ),
                        const SizedBox(width: 6),
                        Text(
                          seg.layout.label,
                          style: const TextStyle(
                            color: CfColors.textPrimary,
                            fontSize: 11,
                          ),
                        ),
                        if (seg.locked) ...[
                          const SizedBox(width: 4),
                          const Icon(Icons.lock, size: 12, color: Colors.amberAccent),
                        ],
                        if (seg.warnings.isNotEmpty) ...[
                          const SizedBox(width: 4),
                          const Icon(Icons.warning_amber_rounded,
                              size: 13, color: Colors.orangeAccent),
                        ],
                      ],
                    ),
                  ),
                );
              },
            ),
          ),
          if (selected != null) ...[
            const SizedBox(height: 8),
            Wrap(
              spacing: 6,
              runSpacing: 6,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                DropdownButton<CompositionLayout>(
                  key: const Key('gme_layout_dropdown'),
                  value: selected.layout,
                  dropdownColor: CfColors.surface,
                  style: const TextStyle(color: CfColors.textPrimary, fontSize: 11.5),
                  onChanged: (val) {
                    if (val != null) {
                      _apply(widget.plan.replaceLayout(selected.id, val));
                    }
                  },
                  items: [
                    for (final l in CompositionLayout.values)
                      DropdownMenuItem(value: l, child: Text(l.label)),
                  ],
                ),
                TextButton.icon(
                  key: const Key('gme_lock_btn'),
                  icon: Icon(selected.locked ? Icons.lock : Icons.lock_open, size: 14),
                  label: Text(selected.locked ? 'Unlock' : 'Lock'),
                  onPressed: () => _apply(widget.plan.toggleLock(selected.id)),
                ),
                TextButton.icon(
                  key: const Key('gme_split_btn'),
                  icon: const Icon(Icons.content_cut, size: 14),
                  label: const Text('Split'),
                  onPressed: widget.playheadMs > selected.startMs &&
                          widget.playheadMs < selected.endMs
                      ? () => _apply(widget.plan.splitSegment(
                            selected.id,
                            widget.playheadMs,
                            '${selected.id}_split_${widget.playheadMs}',
                          ))
                      : null,
                ),
                TextButton.icon(
                  key: const Key('gme_delete_btn'),
                  icon: const Icon(Icons.delete_outline, size: 14),
                  label: const Text('Hapus'),
                  onPressed: () {
                    setState(() => _selectedId = null);
                    _apply(widget.plan.deleteSegment(selected.id));
                  },
                ),
              ],
            ),
          ],
        ],
      ),
    );
  }
}
