import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../theme/cf_colors.dart';

/// Preview di atas, timeline di bawah, dengan pembatas yang bisa diseret ala CapCut / Premiere.
/// Tinggi bagian bawah diingat per [id] selama aplikasi berjalan.
class PreviewTimelineSplit extends StatefulWidget {
  const PreviewTimelineSplit({
    super.key,
    required this.id,
    required this.top,
    required this.bottom,
    this.middle,
    this.initialFraction = 0.42,
    this.minTop = 200,
    this.minBottom = 120,
  });

  final String id;
  final Widget top;

  /// Bilah di antara preview dan pembatas (mis. kontrol play).
  final Widget? middle;
  final Widget bottom;

  /// Porsi awal tinggi bagian bawah.
  final double initialFraction;
  final double minTop;
  final double minBottom;

  @override
  State<PreviewTimelineSplit> createState() => _PreviewTimelineSplitState();
}

class _PreviewTimelineSplitState extends State<PreviewTimelineSplit> {
  static final Map<String, double> _fractions = {};

  bool _hover = false;
  bool _dragging = false;

  double get _fraction => _fractions[widget.id] ?? widget.initialFraction;

  @override
  Widget build(BuildContext context) {
    return LayoutBuilder(
      builder: (context, box) {
        final total = box.maxHeight;
        final maxBottom = math.max(widget.minBottom, total - widget.minTop);
        final bottomH = (total * _fraction).clamp(widget.minBottom, maxBottom).toDouble();
        return Column(
          children: [
            Expanded(child: widget.top),
            ?widget.middle,
            _handle(total),
            SizedBox(height: bottomH, child: widget.bottom),
          ],
        );
      },
    );
  }

  Widget _handle(double total) {
    final active = _hover || _dragging;
    return MouseRegion(
      cursor: SystemMouseCursors.resizeRow,
      onEnter: (_) => setState(() => _hover = true),
      onExit: (_) => setState(() => _hover = false),
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onVerticalDragStart: (_) => setState(() => _dragging = true),
        onVerticalDragUpdate: (d) => setState(() {
          _fractions[widget.id] = (_fraction - d.delta.dy / total).clamp(0.1, 0.85);
        }),
        onVerticalDragEnd: (_) => setState(() => _dragging = false),
        onDoubleTap: () => setState(() => _fractions.remove(widget.id)),
        child: Tooltip(
          message: 'Seret untuk mengatur tinggi preview / timeline (klik 2x: reset)',
          waitDuration: const Duration(milliseconds: 700),
          child: SizedBox(
            height: 12,
            child: Stack(
              alignment: Alignment.center,
              children: [
                Container(
                  height: active ? 2 : 1,
                  color: active ? CfColors.brand.withValues(alpha: 0.7) : CfColors.border,
                ),
                AnimatedContainer(
                  duration: const Duration(milliseconds: 120),
                  width: active ? 56 : 40,
                  height: 4,
                  decoration: BoxDecoration(
                    color: active ? CfColors.brand : CfColors.textTertiary,
                    borderRadius: BorderRadius.circular(2),
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
