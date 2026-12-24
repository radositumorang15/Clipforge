import 'dart:math' as math;

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';

import '../../../core/models/motion_text_layout.dart';
import '../../../core/theme/cf_colors.dart';
import 'text_motion_curves.dart';

Color _hex(String? s, [Color fallback = Colors.white]) {
  final h = (s ?? '').replaceFirst('#', '');
  if (h.length != 6) return fallback;
  final v = int.tryParse(h, radix: 16);
  return v == null ? fallback : Color(0xFF000000 | v);
}

bool _italic(String font) => font.contains('Serif') || font.contains('Playfair');

/// Teks motion (caption lockup, judul hook, teks scene) di atas video Live Edit yang bisa
/// dipilih, digeser, dan diubah ukurannya seperti di CapCut. Hasil akhir tetap dirender libass.
///
/// Bila [chromeOnly] true (Live Edit memakai preview bakaran yang sama dengan Preview Motion),
/// teks tidak digambar ulang dengan font Flutter — hanya kotak/handle supaya tampilan = preview.
class MotionTextLayer extends StatefulWidget {
  const MotionTextLayer({
    super.key,
    required this.layout,
    required this.clipStartMs,
    required this.playbackMs,
    required this.overrides,
    required this.onChanged,
    required this.onReset,
    this.chromeOnly = false,
  });

  final MotionTextLayout layout;
  final int clipStartMs;
  final ValueListenable<int> playbackMs;

  /// Posisi yang sudah diatur pengguna (edit_spec.text_layout), menimpa posisi dari server.
  final Map<String, TextXform> overrides;
  final void Function(String key, TextXform xform) onChanged;
  final void Function(String key) onReset;

  /// true: sembunyikan font Flutter; teks sudah ada di video bakaran.
  final bool chromeOnly;

  @override
  State<MotionTextLayer> createState() => _MotionTextLayerState();
}

class _MotionTextLayerState extends State<MotionTextLayer> {
  String? _selected;
  String? _dragKey;
  TextXform? _drag;
  TextXform? _gestureStart;
  Offset _focalStart = Offset.zero;
  double _handleStartDist = 1;

  TextXform _xformOf(MotionTextElement e, CaptionPageLayout? page) {
    if (_dragKey == e.key && _drag != null) return _drag!;
    final o = widget.overrides[e.key];
    if (o != null) return o;
    if (page != null && !e.custom) {
      return TextXform(x: page.x, y: page.y, scale: e.scale);
    }
    return TextXform(x: e.x, y: e.y, scale: e.scale);
  }

  void _commit(String key) {
    final x = _drag;
    setState(() {
      _dragKey = null;
      _drag = null;
    });
    if (x != null) widget.onChanged(key, x);
  }

  TextXform _clamp(TextXform x) {
    var cx = x.x.clamp(0.04, 0.96);
    var cy = x.y.clamp(0.04, 0.96);
    // Magnetic center snap pada sumbu X & Y agar teks mudah presisi di tengah kanvas 9:16.
    if ((cx - 0.5).abs() < 0.015) cx = 0.5;
    if ((cy - 0.5).abs() < 0.015) cy = 0.5;
    return TextXform(
      x: cx,
      y: cy,
      scale: x.scale.clamp(0.3, 3.0),
    );
  }

  @override
  Widget build(BuildContext context) {
    if (widget.layout.elements.isEmpty && _dragKey == null) {
      return const SizedBox.shrink();
    }
    return RepaintBoundary(
      child: LayoutBuilder(
        builder: (context, box) {
          final size = box.biggest;
          return ValueListenableBuilder<int>(
            valueListenable: widget.playbackMs,
            builder: (context, ms, _) {
              final rel = ms - widget.clipStartMs;
              final active = <MotionTextElement>[
                for (final e in widget.layout.elements)
                  if (e.isActiveAt(rel) || e.key == _dragKey) e,
              ];
              if (active.isEmpty) return const SizedBox.shrink();
              MotionTextElement? selected;
              if (_selected != null) {
                for (final e in active) {
                  if (e.key == _selected) {
                    selected = e;
                    break;
                  }
                }
              }
              return Stack(
                clipBehavior: Clip.none,
                children: [
                  // Ketuk area kosong untuk melepas pilihan
                  if (_selected != null)
                    Positioned.fill(
                      child: GestureDetector(
                        behavior: HitTestBehavior.translucent,
                        onTap: () => setState(() => _selected = null),
                      ),
                    ),
                  for (final e in active) _element(e, rel, size),
                  if (selected != null) _toolbar(selected),
                ],
              );
            },
          );
        },
      ),
    );
  }

  Widget _toolbar(MotionTextElement e) {
    final custom = widget.overrides.containsKey(e.key) || e.custom;
    return Positioned(
      left: 6,
      right: 6,
      bottom: 6,
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
        decoration: BoxDecoration(
          color: Colors.black.withValues(alpha: 0.72),
          borderRadius: BorderRadius.circular(6),
        ),
        child: Row(
          children: [
            const Icon(LucideIcons.move, size: 12, color: Colors.white70),
            const SizedBox(width: 6),
            Expanded(
              child: Text(
                widget.chromeOnly
                    ? '${e.kind == 'caption' ? 'Semua caption' : e.label} · geser kotak (preview ikut setelah lepas)'
                    : '${e.kind == 'caption' ? 'Semua caption' : e.label} · geser / tarik sudut',
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: const TextStyle(color: Colors.white, fontSize: 10),
              ),
            ),
            if (custom)
              InkWell(
                onTap: () {
                  widget.onReset(e.key);
                  setState(() => _selected = null);
                },
                child: const Padding(
                  padding: EdgeInsets.symmetric(horizontal: 4, vertical: 2),
                  child: Text(
                    'Reset',
                    style: TextStyle(
                      color: CfColors.brand,
                      fontSize: 10,
                      fontWeight: FontWeight.w700,
                    ),
                  ),
                ),
              ),
          ],
        ),
      ),
    );
  }

  Widget _element(MotionTextElement e, int rel, Size size) {
    final pages = e.kind == 'caption' ? e.pagesAt(rel) : const <CaptionPageLayout>[];
    final page = pages.isEmpty ? null : pages.last;
    final x = _xformOf(e, page);
    final k = size.width / widget.layout.width * x.scale;
    final center = Offset(x.x * size.width, x.y * size.height);
    final selected = _selected == e.key;
    final calm = ((e.style['reveal_scale'] as num?)?.toDouble() ?? 1.0) <= 0.05;
    final raw = switch (e.kind) {
      'caption' => pages.isEmpty
          ? const SizedBox.shrink()
          : (calm
              ? Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    for (final p in pages)
                      _calmCaption(e, p, k, rel, size.width),
                  ],
                )
              : _caption(e, page!, k, rel)),
      'hook' => _hook(e, k),
      _ => _scene(e, k),
    };
    // chromeOnly: video sudah memuat teks bakaran. Tetap bisa digeser —
    // hit-target + bingkai terlihat; bayangan teks hanya saat drag.
    final dragging = _dragKey == e.key;
    final content = widget.chromeOnly
        ? Opacity(
            // 0.0 kadang tidak menerima hit-test; 0.02 cukup tak terlihat.
            opacity: dragging ? 0.78 : 0.02,
            child: raw,
          )
        : raw;
    final borderColor = selected || dragging
        ? CfColors.brand
        : widget.chromeOnly
            ? const Color(0xFF2DD4BF).withValues(alpha: 0.85)
            : Colors.white.withValues(alpha: 0.0);

    return Positioned(
      left: center.dx,
      top: center.dy,
      child: FractionalTranslation(
        translation: const Offset(-0.5, -0.5),
        child: MouseRegion(
          cursor: SystemMouseCursors.move,
          child: GestureDetector(
            behavior: HitTestBehavior.opaque,
            onTap: () => setState(() => _selected = e.key),
            onScaleStart: (d) {
              _focalStart = d.focalPoint;
              _gestureStart = x;
              setState(() {
                _selected = e.key;
                _dragKey = e.key;
                _drag = x;
              });
            },
            onScaleUpdate: (d) {
              final s = _gestureStart;
              if (s == null) return;
              final delta = d.focalPoint - _focalStart;
              setState(() {
                _drag = _clamp(TextXform(
                  x: s.x + delta.dx / size.width,
                  y: s.y + delta.dy / size.height,
                  scale: s.scale * d.scale,
                ));
              });
            },
            onScaleEnd: (_) => _commit(e.key),
            child: Stack(
              clipBehavior: Clip.none,
              children: [
                Container(
                  padding: EdgeInsets.all(widget.chromeOnly ? 6 : 3),
                  decoration: BoxDecoration(
                    color: widget.chromeOnly && (selected || dragging)
                        ? Colors.black.withValues(alpha: 0.18)
                        : null,
                    border: Border.all(
                      color: borderColor,
                      width: selected || dragging || widget.chromeOnly ? 1.6 : 1.2,
                    ),
                    borderRadius: BorderRadius.circular(4),
                  ),
                  child: content,
                ),
                if (widget.chromeOnly)
                  Positioned(
                    left: -2,
                    top: -2,
                    child: Container(
                      padding: const EdgeInsets.all(3),
                      decoration: BoxDecoration(
                        color: selected || dragging
                            ? CfColors.brand
                            : const Color(0xFF0F766E),
                        borderRadius: BorderRadius.circular(4),
                      ),
                      child: const Icon(
                        LucideIcons.move,
                        size: 10,
                        color: Colors.white,
                      ),
                    ),
                  ),
                if (selected || widget.chromeOnly)
                  Positioned(
                    right: -7,
                    bottom: -7,
                    child: _resizeHandle(e, x, center),
                  ),
              ],
            ),
          ),
        ),
      ),
    );
  }

  /// Tarik sudut menjauh/mendekat pusat teks untuk memperbesar/memperkecil.
  Widget _resizeHandle(MotionTextElement e, TextXform x, Offset center) {
    Offset local(Offset global) {
      final rb = context.findRenderObject() as RenderBox?;
      return rb?.globalToLocal(global) ?? global;
    }

    return MouseRegion(
      cursor: SystemMouseCursors.resizeDownRight,
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onPanStart: (d) {
          _gestureStart = x;
          _handleStartDist = math.max(8, (local(d.globalPosition) - center).distance);
          setState(() {
            _dragKey = e.key;
            _drag = x;
          });
        },
        onPanUpdate: (d) {
          final s = _gestureStart;
          if (s == null) return;
          final dist = (local(d.globalPosition) - center).distance;
          setState(() {
            _drag = _clamp(TextXform(x: s.x, y: s.y, scale: s.scale * dist / _handleStartDist));
          });
        },
        onPanEnd: (_) => _commit(e.key),
        child: SizedBox(
          width: 32,
          height: 32,
          child: Center(
            child: Container(
              width: 14,
              height: 14,
              decoration: BoxDecoration(
                color: Colors.white,
                shape: BoxShape.circle,
                border: Border.all(color: CfColors.brand, width: 2),
              ),
            ),
          ),
        ),
      ),
    );
  }

  TextStyle _style(String font, double size, Color color, {bool shadow = true}) => TextStyle(
        fontFamily: font,
        fontSize: size,
        color: color,
        height: 1.05,
        fontStyle: _italic(font) ? FontStyle.italic : FontStyle.normal,
        shadows: shadow
            ? [Shadow(color: Colors.black.withValues(alpha: 0.55), blurRadius: size * 0.12)]
            : null,
      );

  /// Kata pendukung yang muncul saat diucapkan; kata yang belum diucapkan transparan agar
  /// tata letak tidak bergeser (sama dengan reveal per kata di render ASS).
  Widget _words(
    List<RevealWord> ws,
    String fallback,
    TextStyle style,
    int rel, {
    bool breakAfterFirst = false,
    TextAlign? align,
  }) {
    if (ws.isEmpty) {
      return Text(
        breakAfterFirst ? fallback.replaceFirst(' ', '\n') : fallback,
        textAlign: align,
        style: style,
      );
    }
    const hidden = TextStyle(color: Colors.transparent, shadows: []);
    return Text.rich(
      TextSpan(
        children: [
          for (var i = 0; i < ws.length; i++)
            TextSpan(
              text: '${i == 0 ? '' : (breakAfterFirst && i == 1 ? '\n' : ' ')}${ws[i].text}',
              style: rel >= ws[i].ms ? null : hidden,
            ),
        ],
      ),
      textAlign: align,
      style: style,
    );
  }

  /// Caption Podcast Calm: kurva naik kuadrat + exit blur/geser (hasil ukur referensi).
  Widget _calmCaption(
    MotionTextElement e,
    CaptionPageLayout p,
    double k,
    int rel,
    double frameW,
  ) {
    final st = e.style;
    final emphEm = (st['emph_em'] as num?)?.toDouble() ?? 90;
    final lineH = emphEm * k;
    final local = (rel - p.startMs).toDouble();
    final enter = TextEnterRise.at(local, lineH);

    // Exit: mulai ~1s sebelum end (atau page berikutnya).
    // clamp(lo, hi) melempar bila lo > hi (halaman caption sangat pendek).
    final next = e.pages.where((o) => o.startMs > p.startMs).firstOrNull;
    final exitAt = () {
      if (next == null) return p.endMs;
      final lo = p.startMs + TextEnterRise.durationMs;
      final hi = p.endMs;
      if (lo >= hi) return hi;
      return (next.startMs - TextExit.totalMs).clamp(lo, hi);
    }();
    double dx = enter.dx;
    double dy = enter.dy;
    double sigma = enter.sigma;
    double opacity = enter.opacity;
    if (rel >= exitAt && next != null) {
      final ex = TextExit.at((rel - exitAt).toDouble(), frameW);
      final pushLeft = (st['align'] as String?) != 'left';
      dx = pushLeft ? ex.dx : -ex.dx;
      dy = 0;
      sigma = ex.sigma;
      opacity = 1.0;
      final fadeStart = p.endMs - 130;
      if (rel >= fadeStart) {
        opacity = (1.0 - (rel - fadeStart) / 130.0).clamp(0.0, 1.0);
      }
    }

    return Padding(
      padding: EdgeInsets.only(bottom: lineH * 0.08),
      child: MotionText(
        sigma: sigma,
        dx: dx,
        dy: dy,
        opacity: opacity,
        child: _caption(e, p, k, rel),
      ),
    );
  }

  Widget _caption(MotionTextElement e, CaptionPageLayout p, double k, int rel) {
    final emphShown = p.emphMs == null || rel >= p.emphMs!;
    final st = e.style;
    final emphFont = st['emph_font'] as String? ?? 'Poppins ExtraBold';
    final supFont = st['support_font'] as String? ?? 'Poppins SemiBold';
    final emphEm = (st['emph_em'] as num?)?.toDouble() ?? 90;
    final supEm = (st['support_em'] as num?)?.toDouble() ?? 35;
    final white = _hex(st['color'] as String?);
    final emphColor = _hex(st['emph_color'] as String?);
    final accent = _hex(st['accent_color'] as String?, CfColors.brand);
    final sup = _style(supFont, supEm * k, white);

    if (p.variant == 3) {
      final rs = emphEm * ((st['box_scale'] as num?)?.toDouble() ?? 0.8) * k;
      final cap = rs * 0.7;
      final label = (st['accent_label'] as String?)?.trim().toUpperCase() ?? '';
      final boxed = Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          if (label.isNotEmpty) ...[
            Container(
              color: accent,
              padding: EdgeInsets.symmetric(horizontal: cap * 0.16, vertical: cap * 0.05),
              child: Text(label, style: _style(supFont, cap * 0.42, Colors.white, shadow: false)),
            ),
            SizedBox(height: cap * 0.16),
          ],
          Container(
            color: accent,
            padding: EdgeInsets.symmetric(horizontal: cap * 0.3, vertical: cap * 0.02),
            child: Text(p.emph, style: _style(emphFont, rs, Colors.white, shadow: false)),
          ),
        ],
      );
      return Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          Row(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.end,
            children: [
              if (p.pre.isNotEmpty) ...[
                Padding(
                  padding: EdgeInsets.only(bottom: cap * 0.02),
                  child: _words(p.preWords, p.pre, _style(emphFont, rs, Colors.white), rel),
                ),
                SizedBox(width: cap * 0.22),
              ],
              Opacity(opacity: emphShown ? 1 : 0, child: boxed),
            ],
          ),
          if (p.post.isNotEmpty) _words(p.postWords, p.post, sup, rel),
        ],
      );
    }

    final (font, color, em) = switch (p.accent) {
      'serif' => (
          st['accent_font'] as String? ?? emphFont,
          accent,
          (st['accent_em'] as num?)?.toDouble() ?? emphEm,
        ),
      'color' => (emphFont, accent, emphEm),
      _ => (emphFont, emphColor, emphEm),
    };
    final emph = Opacity(
      opacity: emphShown ? 1 : 0,
      child: Text(p.emph, style: _style(font, em * k, color)),
    );
    final behind = st['caption_behind'] == true;
    final Widget stack;
    if (p.variant == 1) {
      // Stacked (Poins): pre di atas, kata kunci besar, post di bawah — tuck ke kiri sedikit.
      final tuck = behind ? emphEm * k * 0.08 : 0.0;
      stack = Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment:
            behind ? CrossAxisAlignment.end : CrossAxisAlignment.center,
        children: [
          if (p.pre.isNotEmpty)
            Transform.translate(
              offset: Offset(-tuck, 0),
              child: _words(p.preWords, p.pre, sup, rel),
            ),
          emph,
          if (p.post.isNotEmpty)
            Transform.translate(
              offset: Offset(tuck * 0.4, 0),
              child: _words(p.postWords, p.post, sup, rel),
            ),
        ],
      );
    } else {
      stack = Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          if (p.pre.isNotEmpty) ...[
            _words(p.preWords, p.pre, sup, rel,
                breakAfterFirst: true, align: TextAlign.right),
            SizedBox(width: supEm * k * 0.22),
          ],
          emph,
          if (p.post.isNotEmpty) ...[
            SizedBox(width: supEm * k * 0.22),
            _words(p.postWords, p.post, sup, rel, breakAfterFirst: true),
          ],
        ],
      );
    }
    // Live ≈ caption_behind: sisi kiri teks pudar (seolah tertutup bahu pembicara).
    if (!behind || widget.chromeOnly) return stack;
    return ShaderMask(
      blendMode: BlendMode.dstIn,
      shaderCallback: (rect) => const LinearGradient(
        begin: Alignment.centerLeft,
        end: Alignment.centerRight,
        colors: [
          Color(0x00FFFFFF),
          Color(0x99FFFFFF),
          Color(0xFFFFFFFF),
          Color(0xFFFFFFFF),
        ],
        stops: [0.0, 0.14, 0.32, 1.0],
      ).createShader(rect),
      child: stack,
    );
  }

  Widget _hook(MotionTextElement e, double k) {
    final size = e.em * k;
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: [
        for (final l in e.lines)
          Container(
            margin: EdgeInsets.only(bottom: size * 0.12),
            padding: EdgeInsets.symmetric(horizontal: size * 0.2, vertical: size * 0.04),
            color: _hex(e.boxColor, Colors.black),
            child: Text(l, style: _style(e.font, size, _hex(e.color), shadow: false)),
          ),
      ],
    );
  }

  Widget _scene(MotionTextElement e, double k) => Text(
        e.lines.join('\n'),
        textAlign: TextAlign.center,
        style: _style(e.font, e.em * k, _hex(e.color)),
      );
}
