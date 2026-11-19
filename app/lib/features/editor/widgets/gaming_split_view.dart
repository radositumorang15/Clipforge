import 'package:flutter/material.dart';
import 'package:video_player/video_player.dart';

import '../../../core/models/clip_angle.dart';
import '../../../core/models/gaming_layout.dart';
import '../../../core/theme/cf_colors.dart';
import '../../../core/widgets/angle_framed_video.dart';

/// Live preview Gaming: dua crop angle (face + game) + divider yang bisa digeser.
class GamingSplitView extends StatelessWidget {
  const GamingSplitView({
    super.key,
    required this.controller,
    required this.angle,
    required this.layout,
    this.editPanel = 0,
    this.onFaceFracChanged,
    this.onFaceFracCommit,
    this.showLabels = true,
  });

  final VideoPlayerController controller;
  final ClipAngle angle;
  final GamingLayout layout;
  final int editPanel;
  final ValueChanged<double>? onFaceFracChanged;
  final ValueChanged<double>? onFaceFracCommit;
  final bool showLabels;

  @override
  Widget build(BuildContext context) {
    final srcAspect = controller.value.aspectRatio;
    if (srcAspect <= 0) {
      return const ColoredBox(color: Colors.black);
    }

    final faceFirst = layout.faceIndex == 0;

    Widget panel(int angleIndex, {required bool isFace}) {
      final view = angle.panel(angleIndex);
      final targetAspect = layout.panelAspect(isFace ? 0 : 1);
      return Stack(
        fit: StackFit.expand,
        children: [
          AngleCropVideo(
            key: ValueKey('gaming-panel-$angleIndex'),
            controller: controller,
            mirror: angleIndex == 1,
            window: view.cropWindow(
              srcAspect: srcAspect,
              targetAspect: targetAspect,
            ),
          ),
          if (showLabels)
            Positioned(
              top: 6,
              left: 6,
              child: _chip(
                isFace ? 'FACE' : 'GAME',
                editPanel == angleIndex ? CfColors.brand : Colors.white54,
              ),
            ),
          if (editPanel == angleIndex)
            IgnorePointer(
              child: Container(
                decoration: BoxDecoration(
                  border: Border.all(color: CfColors.brand, width: 2),
                ),
              ),
            ),
        ],
      );
    }

    // angle 0 = face crop, angle 1 = game crop; urutan visual mengikuti position/swap.
    final first = faceFirst
        ? panel(0, isFace: true)
        : panel(1, isFace: false);
    final second = faceFirst
        ? panel(1, isFace: false)
        : panel(0, isFace: true);

    final faceFlex = (layout.clampedFaceFrac * 1000).round().clamp(220, 550);
    final gameFlex = 1000 - faceFlex;
    final firstFlex = faceFirst ? faceFlex : gameFlex;
    final secondFlex = faceFirst ? gameFlex : faceFlex;
    final border = Color(layout.borderColor);

    return LayoutBuilder(builder: (context, box) {
      final gap = layout.gapPx.clamp(0.0, 12.0);
      final children = <Widget>[
        Expanded(flex: firstFlex, child: first),
        _DividerHandle(
          horizontal: layout.horizontal,
          color: border,
          thickness: gap < 1 ? 2 : gap,
          onDrag: onFaceFracChanged == null
              ? null
              : (delta) {
                  final size =
                      layout.horizontal ? box.maxWidth : box.maxHeight;
                  if (size <= 0) return;
                  final sign = faceFirst ? 1.0 : -1.0;
                  onFaceFracChanged!(
                    layout.clampedFaceFrac + sign * delta / size,
                  );
                },
          onDragEnd: onFaceFracCommit == null
              ? null
              : () => onFaceFracCommit!(layout.clampedFaceFrac),
        ),
        Expanded(flex: secondFlex, child: second),
      ];

      return ColoredBox(
        color: Colors.black,
        child: layout.horizontal
            ? Row(children: children)
            : Column(children: children),
      );
    });
  }

  Widget _chip(String text, Color color) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
      decoration: BoxDecoration(
        color: Colors.black.withValues(alpha: 0.65),
        borderRadius: BorderRadius.circular(4),
        border: Border.all(color: color.withValues(alpha: 0.9)),
      ),
      child: Text(
        text,
        style: TextStyle(
          color: color,
          fontSize: 9,
          fontWeight: FontWeight.w800,
          letterSpacing: 0.4,
        ),
      ),
    );
  }
}

class _DividerHandle extends StatelessWidget {
  const _DividerHandle({
    required this.horizontal,
    required this.color,
    required this.thickness,
    this.onDrag,
    this.onDragEnd,
  });

  final bool horizontal;
  final Color color;
  final double thickness;
  final ValueChanged<double>? onDrag;
  final VoidCallback? onDragEnd;

  @override
  Widget build(BuildContext context) {
    final t = thickness.clamp(2.0, 12.0);
    final hit = horizontal
        ? SizedBox(
            width: 14,
            child: Center(child: Container(width: t, color: color)),
          )
        : SizedBox(
            height: 14,
            child: Center(child: Container(height: t, color: color)),
          );

    if (onDrag == null) return hit;

    return GestureDetector(
      behavior: HitTestBehavior.opaque,
      onHorizontalDragUpdate: horizontal ? (d) => onDrag!(d.delta.dx) : null,
      onVerticalDragUpdate: horizontal ? null : (d) => onDrag!(d.delta.dy),
      onHorizontalDragEnd: horizontal ? (_) => onDragEnd?.call() : null,
      onVerticalDragEnd: horizontal ? null : (_) => onDragEnd?.call(),
      child: MouseRegion(
        cursor: horizontal
            ? SystemMouseCursors.resizeColumn
            : SystemMouseCursors.resizeRow,
        child: hit,
      ),
    );
  }
}
