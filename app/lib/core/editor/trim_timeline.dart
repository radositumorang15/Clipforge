// Timeline trim ala CapCut: handle IN/OUT, playhead, zoom, snap ke kata,
// waveform. Satu GestureDetector menentukan target drag sejak awal gestur
// (tidak ada rebutan arena antar-gestur).
import 'dart:math' as math;

import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import 'trim_math.dart';

enum _Drag { none, start, end, scrub, pan, pinch }

class TrimTimeline extends StatefulWidget {
  const TrimTimeline({
    super.key,
    required this.range,
    required this.positionMs,
    required this.limits,
    this.words = const [],
    this.waveform,
    this.waveformHopMs = 500,
    this.otherClipEdgesMs = const [],
    this.fps = 30,
    this.resetKey,
    this.height = 96,
    this.onRangePreview,
    this.onRangeCommit,
    this.onSeek,
    this.onScrubStart,
    this.onScrubEnd,
  });

  /// Rentang klip saat ini (dari ClipEditSession.range, waktu sumber).
  final ClipRange range;

  /// Posisi playhead (ClipPlaybackController.positionMs).
  final ValueListenable<int> positionMs;
  final TrimLimits limits;
  final List<WordSpan> words;

  /// Amplitudo 0..1 per [waveformHopMs], indeks 0 = detik 0 SUMBER.
  /// Bisa diambil dari tabel source_signals (RMS) yang sudah ada.
  final List<double>? waveform;
  final int waveformHopMs;
  final List<int> otherClipEdgesMs;
  final int fps;

  /// Ganti nilai ini (mis. clip.id) agar zoom dipasang ulang ke klip baru.
  final Object? resetKey;
  final double height;

  /// Saat drag handle: UI mengikuti jari (tanpa simpan).
  final ValueChanged<ClipRange>? onRangePreview;

  /// Akhir gestur: simpan ke riwayat + jadwalkan persist.
  final ValueChanged<ClipRange>? onRangeCommit;

  /// Minta pemutar pindah ke ms ini (dipakai scrub dan pratinjau handle).
  final ValueChanged<int>? onSeek;
  final VoidCallback? onScrubStart;
  final VoidCallback? onScrubEnd;

  @override
  State<TrimTimeline> createState() => _TrimTimelineState();
}

class _TrimTimelineState extends State<TrimTimeline> {
  static const double _rulerH = 24;
  static const double _handleHit = 18;

  double _pxPerMs = 0.05;
  double _viewStartMs = 0;
  double _width = 0;
  bool _fitted = false;
  Object? _fittedKey;

  _Drag _drag = _Drag.none;
  int? _snapMs;
  ClipRange? _lastPreview;
  List<SnapPoint> _dragSnaps = const [];
  double _pinchBase = 0.05;

  double get _minPx => math.max(
        _width / math.max(widget.limits.sourceDurationMs, 1),
        1e-5,
      );
  static const double _maxPx = 1.5;

  double _xToMs(double x) => _viewStartMs + x / _pxPerMs;
  double _msToX(num ms) => (ms.toDouble() - _viewStartMs) * _pxPerMs;

  void _fit() {
    final dur = math.max(widget.range.durationMs, 1000);
    final span = dur * 1.8;
    _pxPerMs = _width / span;
    _viewStartMs = widget.range.startMs - (span - dur) / 2;
    _clampView();
    _fitted = true;
    _fittedKey = widget.resetKey;
  }

  void _clampView() {
    final visible = _width / _pxPerMs;
    final maxStart =
        math.max(-500.0, widget.limits.sourceDurationMs - visible + 500.0);
    _viewStartMs = math.min(math.max(_viewStartMs, -500.0), maxStart);
  }

  void _zoomAround(double fx, double newPx) {
    final px = math.min(math.max(newPx, _minPx), _maxPx);
    final msAt = _viewStartMs + fx / _pxPerMs;
    setState(() {
      _pxPerMs = px;
      _viewStartMs = msAt - fx / _pxPerMs;
      _clampView();
    });
  }

  int _snapThresholdMs() => clampInt((8 / _pxPerMs).round(), 30, 400);

  void _seekAtX(double x) {
    final ms = clampInt(
        _xToMs(x).round(), 0, math.max(widget.limits.sourceDurationMs, 0));
    widget.onSeek?.call(ms);
  }

  void _onPointerSignal(PointerSignalEvent e) {
    if (e is! PointerScrollEvent) return;
    GestureBinding.instance.pointerSignalResolver.register(e, (_) {
      if (HardwareKeyboard.instance.isControlPressed) {
        final factor = math.exp(-e.scrollDelta.dy / 300);
        _zoomAround(e.localPosition.dx, _pxPerMs * factor);
      } else {
        final dx =
            e.scrollDelta.dx != 0 ? e.scrollDelta.dx : e.scrollDelta.dy;
        setState(() {
          _viewStartMs += dx / _pxPerMs;
          _clampView();
        });
      }
    });
  }

  void _onScaleStart(ScaleStartDetails d) {
    final p = d.localFocalPoint;
    _lastPreview = null;
    _snapMs = null;
    if (d.pointerCount >= 2) {
      _drag = _Drag.pinch;
      _pinchBase = _pxPerMs;
      return;
    }
    if (p.dy <= _rulerH) {
      _drag = _Drag.scrub;
      widget.onScrubStart?.call();
      _seekAtX(p.dx);
      return;
    }
    final ds = (p.dx - _msToX(widget.range.startMs)).abs();
    final de = (p.dx - _msToX(widget.range.endMs)).abs();
    if (math.min(ds, de) <= _handleHit) {
      _drag = ds <= de ? _Drag.start : _Drag.end;
      _dragSnaps = buildSnapPoints(
        widget.words,
        playheadMs: widget.positionMs.value,
        otherClipEdgesMs: widget.otherClipEdgesMs,
      );
    } else {
      _drag = _Drag.pan;
    }
    setState(() {});
  }

  void _onScaleUpdate(ScaleUpdateDetails d) {
    if (d.pointerCount >= 2) {
      if (_drag != _Drag.pinch) {
        _drag = _Drag.pinch;
        _pinchBase = d.scale == 0 ? _pxPerMs : _pxPerMs / d.scale;
      }
      _zoomAround(d.localFocalPoint.dx, _pinchBase * d.scale);
      return;
    }
    switch (_drag) {
      case _Drag.start:
      case _Drag.end:
        final edge = _drag == _Drag.start ? TrimEdge.start : TrimEdge.end;
        final res = applyTrim(
          current: widget.range,
          edge: edge,
          targetMs: _xToMs(d.localFocalPoint.dx).round(),
          limits: widget.limits,
          sortedSnaps: _dragSnaps,
          snapThresholdMs: _snapThresholdMs(),
          fps: widget.fps,
        );
        _snapMs = res.snap?.ms;
        if (res.range != widget.range) {
          _lastPreview = res.range;
          widget.onRangePreview?.call(res.range);
        }
        // Pratinjau mengikuti handle (seperti CapCut).
        widget.onSeek?.call(edge == TrimEdge.start
            ? res.range.startMs
            : math.max(res.range.startMs, res.range.endMs - 1));
        setState(() {});
      case _Drag.scrub:
        _seekAtX(d.localFocalPoint.dx);
      case _Drag.pan:
        setState(() {
          _viewStartMs -= d.focalPointDelta.dx / _pxPerMs;
          _clampView();
        });
      case _Drag.pinch:
      case _Drag.none:
        break;
    }
  }

  void _onScaleEnd(ScaleEndDetails d) {
    if (_drag == _Drag.start || _drag == _Drag.end) {
      final r = _lastPreview;
      if (r != null) widget.onRangeCommit?.call(r);
    }
    if (_drag == _Drag.scrub) widget.onScrubEnd?.call();
    _lastPreview = null;
    _snapMs = null;
    _drag = _Drag.none;
    setState(() {});
  }

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      height: widget.height,
      child: LayoutBuilder(builder: (context, box) {
        _width = box.maxWidth;
        if (!_fitted || _fittedKey != widget.resetKey) _fit();
        final activeEdge = _drag == _Drag.start
            ? TrimEdge.start
            : (_drag == _Drag.end ? TrimEdge.end : null);
        return Listener(
          onPointerSignal: _onPointerSignal,
          child: GestureDetector(
            behavior: HitTestBehavior.opaque,
            onTapUp: (d) => _seekAtX(d.localPosition.dx),
            onScaleStart: _onScaleStart,
            onScaleUpdate: _onScaleUpdate,
            onScaleEnd: _onScaleEnd,
            child: ClipRRect(
              borderRadius: BorderRadius.circular(8),
              child: RepaintBoundary(
                child: CustomPaint(
                  size: Size.infinite,
                  painter: _TimelinePainter(
                    range: widget.range,
                    positionMs: widget.positionMs,
                    pxPerMs: _pxPerMs,
                    viewStartMs: _viewStartMs,
                    words: widget.words,
                    waveform: widget.waveform,
                    hopMs: widget.waveformHopMs,
                    snapMs: _snapMs,
                    activeEdge: activeEdge,
                  ),
                ),
              ),
            ),
          ),
        );
      }),
    );
  }
}

const Color _gold = Color(0xFFFFC107);

void _paintText(Canvas c, String s, Offset o,
    {double size = 10, Color color = const Color(0x99FFFFFF)}) {
  final tp = TextPainter(
    text: TextSpan(
      text: s,
      style: TextStyle(fontSize: size, color: color, fontWeight: FontWeight.w600),
    ),
    textDirection: TextDirection.ltr,
  )..layout();
  tp.paint(c, o);
}

String _fmt(int ms, int stepMs) {
  final totalSec = ms ~/ 1000;
  final h = totalSec ~/ 3600;
  final m = (totalSec % 3600) ~/ 60;
  final s = totalSec % 60;
  String two(int v) => v.toString().padLeft(2, '0');
  final base = h > 0 ? '$h:${two(m)}:${two(s)}' : '${two(m)}:${two(s)}';
  if (stepMs < 1000) {
    final tenth = (ms % 1000) ~/ 100;
    return '$base.$tenth';
  }
  return base;
}

class _TimelinePainter extends CustomPainter {
  _TimelinePainter({
    required this.range,
    required this.positionMs,
    required this.pxPerMs,
    required this.viewStartMs,
    required this.words,
    required this.waveform,
    required this.hopMs,
    required this.snapMs,
    required this.activeEdge,
  }) : super(repaint: positionMs); // hanya playhead yang memicu repaint

  final ClipRange range;
  final ValueListenable<int> positionMs;
  final double pxPerMs;
  final double viewStartMs;
  final List<WordSpan> words;
  final List<double>? waveform;
  final int hopMs;
  final int? snapMs;
  final TrimEdge? activeEdge;

  static const double rulerH = 24;

  double _x(num ms) => (ms.toDouble() - viewStartMs) * pxPerMs;

  @override
  void paint(Canvas canvas, Size size) {
    canvas.drawRect(Offset.zero & size, Paint()..color = const Color(0xFF14161C));
    _ruler(canvas, size);
    _waveform(canvas, size);
    _words(canvas, size);
    _range(canvas, size);
    _snap(canvas, size);
    _playhead(canvas, size);
  }

  void _ruler(Canvas c, Size s) {
    const steps = [
      100, 250, 500, 1000, 2000, 5000, 10000, 15000, 30000, 60000, 120000,
      300000, 600000, 1800000
    ];
    var step = steps.last;
    for (final st in steps) {
      if (st * pxPerMs >= 64) {
        step = st;
        break;
      }
    }
    final first = (viewStartMs / step).floor() * step;
    final lastMs = viewStartMs + s.width / pxPerMs;
    final tick = Paint()
      ..color = const Color(0x33FFFFFF)
      ..strokeWidth = 1;
    for (var ms = first; ms <= lastMs; ms += step) {
      if (ms < 0) continue;
      final x = _x(ms);
      c.drawLine(Offset(x, rulerH - 6), Offset(x, rulerH), tick);
      _paintText(c, _fmt(ms, step), Offset(x + 3, 4));
    }
  }

  void _waveform(Canvas c, Size s) {
    final wf = waveform;
    if (wf == null || wf.isEmpty) return;
    final top = rulerH + 4;
    final bottom = s.height - 6;
    final mid = (top + bottom) / 2;
    final amp = (bottom - top) / 2;
    final p = Paint()
      ..color = const Color(0x6638BDF8)
      ..strokeWidth = 1.5;
    const stepPx = 2.0;
    final k = math.max(1, math.min(64, (stepPx / pxPerMs / hopMs).ceil()));
    for (var x = 0.0; x < s.width; x += stepPx) {
      final ms = viewStartMs + x / pxPerMs;
      if (ms < 0) continue;
      final i = ms ~/ hopMs;
      if (i >= wf.length) break;
      var v = 0.0;
      for (var j = 0; j < k && i + j < wf.length; j++) {
        if (wf[i + j] > v) v = wf[i + j];
      }
      final a = math.min(1.0, math.max(0.0, v)) * amp;
      c.drawLine(Offset(x, mid - a), Offset(x, mid + a), p);
    }
  }

  void _words(Canvas c, Size s) {
    if (words.isEmpty || 300 * pxPerMs < 5) return;
    final p = Paint()..strokeWidth = 1;
    for (final w in words) {
      final xs = _x(w.startMs);
      final xe = _x(w.endMs);
      if (xe < 0 || xs > s.width) continue;
      p.color = w.endsSentence ? const Color(0xAAFFC107) : const Color(0x44FFFFFF);
      final len = w.endsSentence ? 14.0 : 8.0;
      c.drawLine(Offset(xe, s.height - 2), Offset(xe, s.height - 2 - len), p);
      if ((w.endMs - w.startMs) * pxPerMs > 26) {
        _paintText(c, w.text, Offset(xs + 2, s.height - 17),
            size: 9, color: const Color(0x88FFFFFF));
      }
    }
  }

  void _range(Canvas c, Size s) {
    final xs = _x(range.startMs);
    final xe = _x(range.endMs);
    final dim = Paint()..color = const Color(0x99000000);
    if (xs > 0) {
      c.drawRect(Rect.fromLTRB(0, rulerH, math.min(xs, s.width), s.height), dim);
    }
    if (xe < s.width) {
      c.drawRect(Rect.fromLTRB(math.max(xe, 0), rulerH, s.width, s.height), dim);
    }
    final border = Paint()
      ..color = _gold
      ..style = PaintingStyle.stroke
      ..strokeWidth = 2;
    c.drawRect(Rect.fromLTRB(xs, rulerH + 1, xe, s.height - 1), border);

    if (xs > -12 && xs < s.width + 12) {
      _handle(c, xs, true, activeEdge == TrimEdge.start, s.height);
    }
    if (xe > -12 && xe < s.width + 12) {
      _handle(c, xe, false, activeEdge == TrimEdge.end, s.height);
    }

    final label = '${(range.durationMs / 1000).toStringAsFixed(1)}s';
    final cx = (math.max(xs, 0) + math.min(xe, s.width)) / 2;
    if (xe - xs > 60) {
      final r = RRect.fromRectAndRadius(
        Rect.fromCenter(center: Offset(cx, rulerH + 12), width: 46, height: 16),
        const Radius.circular(8),
      );
      c.drawRRect(r, Paint()..color = const Color(0xCC000000));
      _paintText(c, label, Offset(cx - 14, rulerH + 5),
          size: 10, color: _gold);
    }
  }

  void _handle(Canvas c, double x, bool isStart, bool active, double h) {
    const w = 10.0;
    final rect = isStart
        ? Rect.fromLTRB(x - w, rulerH + 1, x, h - 1)
        : Rect.fromLTRB(x, rulerH + 1, x + w, h - 1);
    final rr = RRect.fromRectAndCorners(
      rect,
      topLeft: isStart ? const Radius.circular(4) : Radius.zero,
      bottomLeft: isStart ? const Radius.circular(4) : Radius.zero,
      topRight: isStart ? Radius.zero : const Radius.circular(4),
      bottomRight: isStart ? Radius.zero : const Radius.circular(4),
    );
    c.drawRRect(rr, Paint()..color = active ? const Color(0xFFFFE082) : _gold);
    final grip = Paint()
      ..color = const Color(0xFF3A2E00)
      ..strokeWidth = 1.5;
    final cx = rect.center.dx;
    final cy = rect.center.dy;
    c.drawLine(Offset(cx - 1.5, cy - 8), Offset(cx - 1.5, cy + 8), grip);
    c.drawLine(Offset(cx + 1.5, cy - 8), Offset(cx + 1.5, cy + 8), grip);
  }

  void _snap(Canvas c, Size s) {
    final sm = snapMs;
    if (sm == null) return;
    final x = _x(sm);
    c.drawLine(
      Offset(x, rulerH),
      Offset(x, s.height),
      Paint()
        ..color = const Color(0xFF2DD4BF)
        ..strokeWidth = 1.5,
    );
  }

  void _playhead(Canvas c, Size s) {
    final x = _x(positionMs.value);
    if (x < -6 || x > s.width + 6) return;
    final line = Paint()
      ..color = Colors.white
      ..strokeWidth = 2;
    c.drawLine(Offset(x, 0), Offset(x, s.height), line);
    final tri = Path()
      ..moveTo(x - 5, 0)
      ..lineTo(x + 5, 0)
      ..lineTo(x, 8)
      ..close();
    c.drawPath(tri, Paint()..color = Colors.white);
  }

  @override
  bool shouldRepaint(covariant _TimelinePainter old) =>
      old.range != range ||
      old.pxPerMs != pxPerMs ||
      old.viewStartMs != viewStartMs ||
      old.snapMs != snapMs ||
      old.activeEdge != activeEdge ||
      old.waveform != waveform ||
      old.words != words;
}
