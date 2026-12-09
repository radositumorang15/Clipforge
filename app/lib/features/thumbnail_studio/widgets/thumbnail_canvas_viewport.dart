import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/material.dart';

import '../models/thumbnail_models.dart';

/// Isolated 16:9 interactive canvas for ThumbnailEditorScreen (PRD §35.4).
/// Pointer drag/resize updates local draft immediately and commits one undoable
/// command on gesture completion.
class ThumbnailCanvasViewport extends StatefulWidget {
  const ThumbnailCanvasViewport({
    super.key,
    required this.document,
    required this.sourceImageUrl,
    required this.selectedLayerId,
    required this.showSafeGuides,
    required this.onSelectLayer,
    required this.onLiveUpdateLayer,
    required this.onCommitDocument,
  });

  final ThumbnailDocument document;
  final String sourceImageUrl;
  final String? selectedLayerId;
  final bool showSafeGuides;
  final ValueChanged<String?> onSelectLayer;
  final ValueChanged<ThumbnailLayer> onLiveUpdateLayer;
  final void Function(ThumbnailDocument before, ThumbnailDocument after)
      onCommitDocument;

  @override
  State<ThumbnailCanvasViewport> createState() =>
      _ThumbnailCanvasViewportState();
}

class _ThumbnailCanvasViewportState extends State<ThumbnailCanvasViewport> {
  ThumbnailDocument? _gestureStartDoc;
  bool _snapCenterX = false;
  bool _snapCenterY = false;

  Color _parseColor(String? hex, {Color fallback = Colors.white}) {
    if (hex == null || hex.isEmpty) return fallback;
    final clean = hex.replaceFirst('#', '');
    if (clean.length == 6) {
      final val = int.tryParse('FF$clean', radix: 16);
      if (val != null) return Color(val);
    }
    return fallback;
  }

  @override
  Widget build(BuildContext context) {
    final sorted = [...widget.document.layers]
      ..sort((a, b) => a.zIndex.compareTo(b.zIndex));

    return RepaintBoundary(
      child: Center(
        child: AspectRatio(
          aspectRatio: widget.document.canvas.width /
              widget.document.canvas.height.clamp(1, 4000),
          child: LayoutBuilder(
            builder: (ctx, constraints) {
              final w = constraints.maxWidth;
              final h = constraints.maxHeight;
              return Container(
                decoration: BoxDecoration(
                  color: Colors.black,
                  border: Border.all(color: Colors.white24),
                  boxShadow: const [
                    BoxShadow(
                      color: Colors.black54,
                      blurRadius: 24,
                      offset: Offset(0, 10),
                    ),
                  ],
                ),
                clipBehavior: Clip.antiAlias,
                child: Stack(
                  fit: StackFit.expand,
                  children: [
                    // Base source image fallback
                    if (widget.sourceImageUrl.isNotEmpty)
                      Image(
                        image: ResizeImage(
                          NetworkImage(widget.sourceImageUrl),
                          width: 720,
                        ),
                        fit: BoxFit.cover,
                        errorBuilder: (_, _, _) => const ColoredBox(
                          color: Color(0xFF141418),
                        ),
                      )
                    else
                      const ColoredBox(color: Color(0xFF141418)),
                    for (final layer in sorted)
                      if (layer.visible) _buildLayerWidget(layer, w, h),
                    if (widget.showSafeGuides) _buildSafeGuides(w, h),
                    if (_snapCenterX)
                      Positioned(
                        left: w / 2,
                        top: 0,
                        bottom: 0,
                        child: Container(width: 1, color: Colors.cyanAccent),
                      ),
                    if (_snapCenterY)
                      Positioned(
                        top: h / 2,
                        left: 0,
                        right: 0,
                        child: Container(height: 1, color: Colors.cyanAccent),
                      ),
                  ],
                ),
              );
            },
          ),
        ),
      ),
    );
  }

  Widget _buildSafeGuides(double w, double h) {
    final pad = widget.document.canvas.safePadding;
    return Positioned(
      left: w * pad,
      top: h * pad,
      right: w * pad,
      bottom: h * pad,
      child: IgnorePointer(
        child: Container(
          decoration: BoxDecoration(
            border: Border.all(
              color: Colors.cyanAccent.withValues(alpha: 0.45),
              width: 1,
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildLayerWidget(ThumbnailLayer layer, double cw, double ch) {
    final left = layer.x * cw;
    final top = layer.y * ch;
    final width = (layer.width * cw).clamp(16.0, cw * 2);
    final height = (layer.height * ch).clamp(16.0, ch * 2);
    final isSelected = layer.id == widget.selectedLayerId;

    Widget content = _renderLayerContent(layer, width, height, ch);

    if (layer.blur > 0.2) {
      content = ImageFiltered(
        imageFilter: ui.ImageFilter.blur(
          sigmaX: layer.blur,
          sigmaY: layer.blur,
        ),
        child: content,
      );
    }

    if (layer.flipH || layer.flipV) {
      content = Transform(
        alignment: Alignment.center,
        transform: Matrix4.diagonal3Values(
          layer.flipH ? -1.0 : 1.0,
          layer.flipV ? -1.0 : 1.0,
          1.0,
        ),
        child: content,
      );
    }

    if (layer.rotation.abs() > 0.1) {
      content = Transform.rotate(
        angle: layer.rotation * math.pi / 180.0,
        child: content,
      );
    }

    content = Opacity(
      opacity: layer.opacity.clamp(0.0, 1.0),
      child: content,
    );

    return Positioned(
      left: left,
      top: top,
      width: width,
      height: height,
      child: GestureDetector(
        onTap: () => widget.onSelectLayer(layer.id),
        onPanStart: layer.locked
            ? null
            : (_) {
                widget.onSelectLayer(layer.id);
                _gestureStartDoc = widget.document;
              },
        onPanUpdate: layer.locked
            ? null
            : (details) {
                var nx = (layer.x + details.delta.dx / cw).clamp(-0.5, 0.95);
                var ny = (layer.y + details.delta.dy / ch).clamp(-0.5, 0.95);
                final cx = nx + layer.width / 2;
                final cy = ny + layer.height / 2;
                final snapX = (cx - 0.5).abs() < 0.015;
                final snapY = (cy - 0.5).abs() < 0.015;
                if (snapX) nx = 0.5 - layer.width / 2;
                if (snapY) ny = 0.5 - layer.height / 2;
                setState(() {
                  _snapCenterX = snapX;
                  _snapCenterY = snapY;
                });
                widget.onLiveUpdateLayer(layer.copyWith(x: nx, y: ny));
              },
        onPanEnd: layer.locked
            ? null
            : (_) {
                setState(() {
                  _snapCenterX = false;
                  _snapCenterY = false;
                });
                if (_gestureStartDoc != null) {
                  widget.onCommitDocument(_gestureStartDoc!, widget.document);
                  _gestureStartDoc = null;
                }
              },
        child: Stack(
          clipBehavior: Clip.none,
          children: [
            Positioned.fill(child: content),
            if (isSelected)
              Positioned.fill(
                child: IgnorePointer(
                  child: Container(
                    decoration: BoxDecoration(
                      border: Border.all(color: Colors.cyanAccent, width: 2),
                    ),
                  ),
                ),
              ),
            if (isSelected && !layer.locked)
              Positioned(
                right: -6,
                bottom: -6,
                child: GestureDetector(
                  onPanStart: (_) {
                    _gestureStartDoc = widget.document;
                  },
                  onPanUpdate: (d) {
                    final nw = (layer.width + d.delta.dx / cw).clamp(0.05, 1.5);
                    final nh =
                        (layer.height + d.delta.dy / ch).clamp(0.05, 1.5);
                    widget.onLiveUpdateLayer(
                        layer.copyWith(width: nw, height: nh));
                  },
                  onPanEnd: (_) {
                    if (_gestureStartDoc != null) {
                      widget.onCommitDocument(
                          _gestureStartDoc!, widget.document);
                      _gestureStartDoc = null;
                    }
                  },
                  child: Container(
                    width: 14,
                    height: 14,
                    decoration: BoxDecoration(
                      color: Colors.cyanAccent,
                      borderRadius: BorderRadius.circular(3),
                      border: Border.all(color: Colors.black, width: 1.5),
                    ),
                  ),
                ),
              ),
          ],
        ),
      ),
    );
  }

  Widget _renderLayerContent(
    ThumbnailLayer layer,
    double w,
    double h,
    double canvasH,
  ) {
    switch (layer.type) {
      case ThumbnailLayerType.backgroundFrame:
        return ColorFiltered(
          colorFilter: ColorFilter.matrix(_colorMatrix(
            brightness: layer.brightness,
            contrast: layer.contrast,
            saturation: layer.saturation,
          )),
          child: widget.sourceImageUrl.isNotEmpty
              ? Image.network(
                  widget.sourceImageUrl,
                  fit: BoxFit.cover,
                  cacheWidth: 720,
                  gaplessPlayback: true,
                  errorBuilder: (_, _, _) =>
                      const ColoredBox(color: Colors.black26),
                )
              : const ColoredBox(color: Colors.black26),
        );

      case ThumbnailLayerType.facecamCrop:
        final roi = layer.cropRect ??
            const NormalizedRect(x: 0.02, y: 0.58, width: 0.28, height: 0.38);
        final rw = roi.width.clamp(0.08, 1.0);
        final rh = roi.height.clamp(0.08, 1.0);
        final rx = roi.x.clamp(0.0, 1.0 - rw);
        final ry = roi.y.clamp(0.0, 1.0 - rh);
        return Container(
          decoration: BoxDecoration(
            borderRadius: BorderRadius.circular(12),
            border: layer.outline
                ? Border.all(
                    color: _parseColor(layer.outlineColor),
                    width: ((layer.outlineWidth ?? 0.008) * w).clamp(2.0, 6.0),
                  )
                : null,
            boxShadow: layer.shadow
                ? const [
                    BoxShadow(
                      color: Colors.black87,
                      blurRadius: 14,
                      offset: Offset(0, 6),
                    ),
                  ]
                : null,
          ),
          clipBehavior: Clip.antiAlias,
          child: widget.sourceImageUrl.isNotEmpty
              ? LayoutBuilder(
                  builder: (_, box) {
                    final fullW = box.maxWidth / rw;
                    final fullH = box.maxHeight / rh;
                    return ClipRect(
                      child: OverflowBox(
                        alignment: Alignment.topLeft,
                        minWidth: fullW,
                        maxWidth: fullW,
                        minHeight: fullH,
                        maxHeight: fullH,
                        child: Transform.translate(
                          offset: Offset(-rx * fullW, -ry * fullH),
                          child: Image.network(
                            widget.sourceImageUrl,
                            width: fullW,
                            height: fullH,
                            fit: BoxFit.fill,
                            cacheWidth: 720,
                            gaplessPlayback: true,
                            errorBuilder: (_, _, _) =>
                                const ColoredBox(color: Colors.black38),
                          ),
                        ),
                      ),
                    );
                  },
                )
              : const ColoredBox(color: Colors.black38),
        );

      case ThumbnailLayerType.gameplayCrop:
      case ThumbnailLayerType.foregroundCutout:
        return const SizedBox.shrink();

      case ThumbnailLayerType.gradientOverlay:
        final topAnchor = layer.y < 0.25;
        final col = _parseColor(layer.color, fallback: Colors.black);
        return Container(
          decoration: BoxDecoration(
            gradient: LinearGradient(
              begin: topAnchor ? Alignment.topCenter : Alignment.bottomCenter,
              end: topAnchor ? Alignment.bottomCenter : Alignment.topCenter,
              colors: [
                col.withValues(alpha: 0.85),
                col.withValues(alpha: 0.35),
                Colors.transparent,
              ],
            ),
          ),
        );

      case ThumbnailLayerType.glowOverlay:
        return Container(
          decoration: BoxDecoration(
            gradient: RadialGradient(
              radius: 0.95,
              colors: [
                Colors.transparent,
                _parseColor(layer.color, fallback: Colors.black)
                    .withValues(alpha: 0.55),
              ],
            ),
          ),
        );

      case ThumbnailLayerType.shape:
      case ThumbnailLayerType.logoBadge:
        return Container(
          decoration: BoxDecoration(
            color: _parseColor(layer.color, fallback: Colors.blue),
            borderRadius: BorderRadius.circular(
                layer.shapeKind == 'circle' ? 999 : 6),
          ),
        );

      case ThumbnailLayerType.highlightBox:
        return Container(
          decoration: BoxDecoration(
            borderRadius: BorderRadius.circular(
                layer.shapeKind == 'circle' ? 999 : 6),
            border: Border.all(
              color: _parseColor(layer.color, fallback: Colors.amber),
              width: ((layer.strokeWidth ?? 0.01) * canvasH).clamp(2.0, 12.0),
            ),
          ),
        );

      case ThumbnailLayerType.arrow:
        return FittedBox(
          child: Icon(
            Icons.arrow_forward_rounded,
            color: _parseColor(layer.color, fallback: Colors.redAccent),
          ),
        );

      case ThumbnailLayerType.text:
      case ThumbnailLayerType.accentText:
        final raw = layer.text ?? '';
        final display = layer.uppercase ? raw.toUpperCase() : raw;
        final fontPx = ((layer.fontSize ?? 0.09) * canvasH).clamp(10.0, 140.0);
        final align = switch (layer.align) {
          'center' => TextAlign.center,
          'right' => TextAlign.right,
          _ => TextAlign.left,
        };
        final style = TextStyle(
          fontFamily: layer.fontFamily ?? 'Montserrat Black',
          fontSize: fontPx,
          fontWeight: FontWeight.w900,
          color: _parseColor(layer.color, fallback: Colors.white),
          height: layer.lineSpacing,
          letterSpacing: layer.letterSpacing,
          shadows: layer.shadow
              ? const [
                  Shadow(
                    color: Colors.black,
                    blurRadius: 8,
                    offset: Offset(2, 3),
                  )
                ]
              : null,
        );

        Widget txt = Text(
          display,
          textAlign: align,
          style: style,
        );

        if (layer.outline) {
          txt = Stack(
            alignment: Alignment.center,
            children: [
              Text(
                display,
                textAlign: align,
                style: style.copyWith(
                  foreground: Paint()
                    ..style = PaintingStyle.stroke
                    ..strokeWidth = 4
                    ..color =
                        _parseColor(layer.outlineColor, fallback: Colors.black),
                ),
              ),
              txt,
            ],
          );
        }

        if (layer.bgChip) {
          txt = Container(
            padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
            decoration: BoxDecoration(
              color: _parseColor(layer.bgChipColor, fallback: Colors.amber),
              borderRadius: BorderRadius.circular(8),
            ),
            child: txt,
          );
        }

        return Align(
          alignment: switch (layer.align) {
            'center' => Alignment.center,
            'right' => Alignment.centerRight,
            _ => Alignment.centerLeft,
          },
          child: txt,
        );
    }
  }

  List<double> _colorMatrix({
    required double brightness,
    required double contrast,
    required double saturation,
  }) {
    final b = brightness * 255.0;
    final c = contrast;
    final t = (1.0 - c) * 128.0 + b;
    final s = saturation;
    final sr = (1 - s) * 0.3086;
    final sg = (1 - s) * 0.6094;
    final sb = (1 - s) * 0.0820;
    return [
      c * (sr + s), c * sg, c * sb, 0, t,
      c * sr, c * (sg + s), c * sb, 0, t,
      c * sr, c * sg, c * (sb + s), 0, t,
      0, 0, 0, 1, 0,
    ];
  }
}
