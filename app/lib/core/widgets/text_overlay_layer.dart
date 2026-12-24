import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';

import '../models/text_overlay.dart';

Color parseHexColor(String hex, [Color fallback = Colors.white]) {
  var h = hex.replaceAll('#', '').trim();
  if (h.length == 6) h = 'FF$h';
  final v = int.tryParse(h, radix: 16);
  return v == null ? fallback : Color(v);
}

/// Isi visual satu teks sesuai template. [scale] = lebar kanvas / 360.
Widget buildOverlayContent(TextOverlay o, double scale) {
  final fs = o.size * scale;
  final hasColor = o.color.isNotEmpty;
  final custom = hasColor ? parseHexColor(o.color) : null;
  final shadows = [Shadow(blurRadius: 6 * scale, color: Colors.black)];

  TextStyle style(Color c, {FontWeight w = FontWeight.w800, bool shadow = true}) =>
      TextStyle(
        color: c,
        fontSize: fs,
        fontWeight: w,
        fontFamily: o.font,
        height: 1.15,
        shadows: shadow ? shadows : null,
      );

  Widget filled(Color fill) => Container(
        padding: EdgeInsets.symmetric(horizontal: 10 * scale, vertical: 4 * scale),
        decoration: BoxDecoration(
          color: fill,
          borderRadius: BorderRadius.circular(4 * scale),
        ),
        child: Text(
          o.text.toUpperCase(),
          textAlign: TextAlign.center,
          style: style(Colors.black, w: FontWeight.w900, shadow: false),
        ),
      );

  switch (o.template) {
    case 'blocky_fill':
      return filled(custom ?? const Color(0xFFD4FF00));
    case 'classy_2':
    case 'meme_style':
      return filled(custom ?? const Color(0xFF22C55E));
    case 'netflix':
    case 'news':
      final bar = custom ??
          (o.template == 'netflix'
              ? const Color(0xFFE50914)
              : const Color(0xFF22C55E));
      return Container(
        padding: EdgeInsets.symmetric(horizontal: 10 * scale, vertical: 5 * scale),
        decoration: BoxDecoration(
          color: Colors.black.withValues(alpha: 0.78),
          borderRadius: BorderRadius.circular(4 * scale),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Container(width: 4 * scale, height: fs * 1.2, color: bar),
            SizedBox(width: 8 * scale),
            Flexible(
              child: Text(
                o.text,
                textAlign: TextAlign.center,
                style: style(Colors.white, w: FontWeight.bold, shadow: false),
              ),
            ),
          ],
        ),
      );
    case 'meme_barat':
      return Text(
        o.text.toUpperCase(),
        textAlign: TextAlign.center,
        style: style(custom ?? const Color(0xFF22C55E), w: FontWeight.w900),
      );
    case 'classy':
      return Text(
        o.text,
        textAlign: TextAlign.center,
        style: style(custom ?? const Color(0xFF22C55E)),
      );
    default:
      return Text(
        o.text,
        textAlign: TextAlign.center,
        style: style(custom ?? Colors.white),
      );
  }
}

Widget _animate(TextOverlay o, int ms, Widget child) {
  final t = ((ms - o.startMs) / 280.0).clamp(0.0, 1.0).toDouble();
  switch (o.anim) {
    case 'fade':
      return Opacity(opacity: t, child: child);
    case 'pop':
      final s = 0.7 + 0.3 * Curves.easeOutBack.transform(t);
      return Opacity(
        opacity: t,
        child: Transform.scale(scale: s, child: child),
      );
    case 'slide_up':
      return Opacity(
        opacity: t,
        child: Transform.translate(
          offset: Offset(0, (1 - Curves.easeOut.transform(t)) * 16),
          child: child,
        ),
      );
    default:
      return child;
  }
}

class _CenterDelegate extends SingleChildLayoutDelegate {
  _CenterDelegate(this.cx, this.cy);
  final double cx;
  final double cy;

  @override
  BoxConstraints getConstraintsForChild(BoxConstraints c) =>
      BoxConstraints(maxWidth: c.maxWidth * 0.92);

  @override
  Offset getPositionForChild(Size size, Size child) {
    final dx = (cx - child.width / 2).clamp(0.0, (size.width - child.width).clamp(0.0, size.width)).toDouble();
    final dy = (cy - child.height / 2).clamp(0.0, (size.height - child.height).clamp(0.0, size.height)).toDouble();
    return Offset(dx, dy);
  }

  @override
  bool shouldRelayout(covariant _CenterDelegate old) =>
      cx != old.cx || cy != old.cy;
}

/// Layer teks. Posisi playback lewat [playbackMs] sehingga hanya layer ini
/// yang rebuild tiap tick (bukan seluruh layar).
class TextOverlayLayer extends StatefulWidget {
  const TextOverlayLayer({
    super.key,
    required this.overlays,
    required this.playbackMs,
    this.selectedId,
    this.editable = false,
    this.onSelect,
    this.onChanged,
    this.onDoubleTap,
  });

  final List<TextOverlay> overlays;
  final ValueListenable<int> playbackMs;
  final String? selectedId;
  final bool editable;
  final ValueChanged<String?>? onSelect;
  final ValueChanged<TextOverlay>? onChanged;
  final ValueChanged<TextOverlay>? onDoubleTap;

  @override
  State<TextOverlayLayer> createState() => _TextOverlayLayerState();
}

class _TextOverlayLayerState extends State<TextOverlayLayer> {
  TextOverlay? _live;
  bool _snapGuide = false;

  @override
  Widget build(BuildContext context) {
    if (widget.overlays.isEmpty && _live == null) {
      return const SizedBox.shrink();
    }
    return RepaintBoundary(
      child: LayoutBuilder(
        builder: (context, c) {
          final w = c.maxWidth;
          final h = c.maxHeight;
          final scale = w / 360.0;
          return ValueListenableBuilder<int>(
            valueListenable: widget.playbackMs,
            builder: (context, ms, _) {
              final items = <TextOverlay>[
                for (final o in widget.overlays)
                  if ((_live?.id == o.id ? _live! : o).isVisibleAt(ms) &&
                      (_live?.id == o.id ? _live! : o).text.trim().isNotEmpty)
                    (_live?.id == o.id ? _live! : o),
              ];
              if (items.isEmpty && !_snapGuide) {
                return const SizedBox.shrink();
              }
              return Stack(
                fit: StackFit.expand,
                clipBehavior: Clip.none,
                children: [
                  if (_snapGuide)
                    Positioned(
                      left: w / 2 - 0.5,
                      top: 0,
                      bottom: 0,
                      width: 1,
                      child: const IgnorePointer(
                        child: ColoredBox(color: Color(0xFFFFE600)),
                      ),
                    ),
                  for (final o in items) _item(o, w, h, scale, ms),
                ],
              );
            },
          );
        },
      ),
    );
  }

  Widget _item(TextOverlay o, double w, double h, double scale, int ms) {
    final sel = widget.editable && o.id == widget.selectedId;
    Widget content = _animate(o, ms, buildOverlayContent(o, scale));

    if (sel) {
      content = Stack(
        clipBehavior: Clip.none,
        children: [
          Container(
            padding: const EdgeInsets.all(3),
            decoration: BoxDecoration(
              border: Border.all(color: const Color(0xFFFFE600), width: 1.2),
            ),
            child: content,
          ),
          Positioned(
            right: -9,
            bottom: -9,
            child: GestureDetector(
              behavior: HitTestBehavior.opaque,
              onPanStart: (_) => _live = o,
              onPanUpdate: (d) {
                final cur = _live ?? o;
                final next = (cur.size + d.delta.dx / scale * 0.5)
                    .clamp(8.0, 64.0)
                    .toDouble();
                setState(() => _live = cur.copyWith(size: next));
              },
              onPanEnd: (_) => _commit(),
              child: SizedBox(
                width: 32,
                height: 32,
                child: Center(
                  child: Container(
                    width: 18,
                    height: 18,
                    decoration: const BoxDecoration(
                      color: Color(0xFFFFE600),
                      shape: BoxShape.circle,
                    ),
                    child: const Icon(Icons.open_in_full, size: 10, color: Colors.black),
                  ),
                ),
              ),
            ),
          ),
        ],
      );
    }

    if (widget.editable) {
      content = GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTap: () => widget.onSelect?.call(o.id),
        onDoubleTap: () => widget.onDoubleTap?.call(o),
        onPanStart: (_) {
          widget.onSelect?.call(o.id);
          _live = o;
        },
        onPanUpdate: (d) {
          final cur = _live ?? o;
          var nx = (cur.x + d.delta.dx / w).clamp(0.04, 0.96).toDouble();
          final ny = (cur.y + d.delta.dy / h).clamp(0.03, 0.97).toDouble();
          final snap = (nx - 0.5).abs() < 0.015;
          if (snap) nx = 0.5;
          setState(() {
            _live = cur.copyWith(x: nx, y: ny);
            _snapGuide = snap;
          });
        },
        onPanEnd: (_) => _commit(),
        onPanCancel: _commit,
        child: content,
      );
    } else {
      content = IgnorePointer(child: content);
    }

    return Positioned.fill(
      child: CustomSingleChildLayout(
        delegate: _CenterDelegate(o.x * w, o.y * h),
        child: content,
      ),
    );
  }

  void _commit() {
    final l = _live;
    setState(() {
      _live = null;
      _snapGuide = false;
    });
    if (l != null) widget.onChanged?.call(l);
  }
}

