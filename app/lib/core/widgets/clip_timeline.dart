import 'dart:async';
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:video_player/video_player.dart';

import '../models/clip.dart';
import '../theme/cf_colors.dart';
import '../theme/cf_radius.dart';
import '../theme/cf_track_colors.dart';

// =============================================================================
// Helper & model
// =============================================================================

enum _Track { video, audio, text, effect, caption }

enum _DragMode { move, left, right }

int _ci(int v, int lo, int hi) => v < lo ? lo : (v > hi ? hi : v);
double _cd(double v, double lo, double hi) => v < lo ? lo : (v > hi ? hi : v);

String _fmt(int ms) {
  final t = _ci((ms / 1000).floor(), 0, 359999);
  final h = t ~/ 3600;
  final m = (t % 3600) ~/ 60;
  final s = t % 60;
  final mm = m.toString().padLeft(2, '0');
  final ss = s.toString().padLeft(2, '0');
  return h > 0 ? '$h:$mm:$ss' : '$mm:$ss';
}

/// Segmen pada timeline. Semua waktu = milidetik ABSOLUT video sumber.
class _Seg {
  _Seg({
    required this.id,
    required this.label,
    required this.start,
    required this.end,
  });

  final String id;
  String label;
  int start;
  int end;

  int get dur => end - start;

  _Seg clone() => _Seg(id: id, label: label, start: start, end: end);

  Map<String, dynamic> toJson() => {
        'id': id,
        'label': label,
        'start_ms': start,
        'end_ms': end,
      };

  factory _Seg.fromJson(Map<String, dynamic> j) {
    final s = math.max(0, (j['start_ms'] as num?)?.toInt() ?? 0);
    var e = (j['end_ms'] as num?)?.toInt() ?? s + 5000;
    if (e <= s) e = s + 500;
    return _Seg(
      id: j['id'] as String? ?? 'seg_${DateTime.now().microsecondsSinceEpoch}',
      label: j['label'] as String? ?? 'Segmen',
      start: s,
      end: e,
    );
  }
}

class _Hit {
  _Hit(this.track, this.seg);
  final _Track track;
  final _Seg seg;
}

class _Snap {
  _Snap(this.data, this.selectedId);
  final Map<_Track, List<_Seg>> data;
  final String? selectedId;
}

/// Sesi drag aktif: semua hitungan dari posisi awal + total gerakan (anti drift).
class _Drag {
  _Drag({
    required this.seg,
    required this.origStart,
    required this.origEnd,
    required this.lo,
    required this.hi,
    required this.points,
  });

  final _Seg seg;
  final int origStart;
  final int origEnd;
  final int lo; // batas kiri (akhir segmen tetangga sebelumnya)
  final int hi; // batas kanan (awal segmen tetangga berikutnya)
  final List<int> points;
  double accum = 0;
  bool pushed = false;
}

// =============================================================================
// Widget
// =============================================================================

class ClipTimeline extends StatefulWidget {
  const ClipTimeline({
    super.key,
    required this.clip,
    required this.currentPlaybackMs,
    required this.onSeek,
    required this.onTrim,
    this.videoController,
    this.showTracks = true,
    this.existingClips = const [],
    this.onTrackTap,
    this.onEditSpecChanged,
  });

  final Clip clip;
  final int currentPlaybackMs;
  final ValueChanged<int> onSeek;
  final Future<void> Function(int startMs, int endMs) onTrim;
  final VideoPlayerController? videoController;
  final bool showTracks;
  final List<Clip> existingClips;

  /// 0: Format, 1: Audio, 2: Text, 3: Effects, 5: Captions
  final ValueChanged<int>? onTrackTap;
  final ValueChanged<Map<String, dynamic>>? onEditSpecChanged;

  @override
  State<ClipTimeline> createState() => _ClipTimelineState();
}

class _ClipTimelineState extends State<ClipTimeline> {
  // --- konstanta layout ---
  static const double _pad = 24.0;
  static const double _rulerH = 26.0;
  static const double _minPps = 6.0;
  static const double _maxPps = 240.0;
  static const double _snapPx = 8.0;
  static const int _minDur = 500;
  static const int _gapTolMs = 140;

  double _topOf(_Track t) => switch (t) {
        _Track.video => 30.0,
        _Track.audio => 84.0,
        _Track.text => 124.0,
        _Track.effect => 164.0,
        _Track.caption => 204.0,
      };
  double _heightOf(_Track t) => t == _Track.video ? 48.0 : 34.0;
  double get _contentH => widget.showTracks ? 248.0 : 84.0;

  // --- controller & state ---
  final ScrollController _scroll = ScrollController();
  final FocusNode _focus = FocusNode();
  final ValueNotifier<int> _playhead = ValueNotifier<int>(0);
  final ValueNotifier<int?> _snapGuide = ValueNotifier<int?>(null);

  final Map<_Track, List<_Seg>> _segs = {
    for (final t in _Track.values) t: <_Seg>[],
  };
  final List<_Snap> _undoStack = [];
  final List<_Snap> _redoStack = [];

  double _pps = 45.0;
  double _viewportW = 600.0;
  String? _selectedId;

  bool _scrubbing = false;
  bool _dragging = false;
  bool _committing = false;
  int _ignoreTickUntil = 0;
  int _lastSeekEmit = 0;
  int _idSeq = 0;
  Timer? _commitTimer;
  _Drag? _drag;

  bool _audioMuted = false;
  bool _textVisible = true;
  bool _effectEnabled = true;
  bool _captionVisible = true;

  // ---------------------------------------------------------------------------
  // Getter dasar
  // ---------------------------------------------------------------------------

  int get _srcDur {
    final c = widget.videoController;
    return (c != null && c.value.isInitialized)
        ? c.value.duration.inMilliseconds
        : 0;
  }

  int get _totalMs {
    final s = _srcDur;
    return s > 0
        ? math.max(s, widget.clip.endMs)
        : widget.clip.endMs + 5000;
  }

  int get _activeStart {
    final v = _segs[_Track.video]!;
    return v.isEmpty ? widget.clip.startMs : v.map((e) => e.start).reduce(math.min);
  }

  int get _activeEnd {
    final v = _segs[_Track.video]!;
    return v.isEmpty ? widget.clip.endMs : v.map((e) => e.end).reduce(math.max);
  }

  double _xOf(int ms) => _pad + ms / 1000.0 * _pps;
  int _msAt(double x) => _ci(((x - _pad) / _pps * 1000).round(), 0, _totalMs);

  String get _clipTitle =>
      widget.clip.title ?? widget.clip.hookHeadline ?? 'Klip Video';

  String get _hookLabel {
    final h = widget.clip.hookHeadline;
    return (h != null && h.trim().isNotEmpty) ? h : 'Hook Headline';
  }

  String get _filterLabel {
    final f = widget.clip.editSpec?['filter'] as String? ?? 'Vibrant';
    final i = (((widget.clip.editSpec?['filter_intensity'] as num?)
                    ?.toDouble() ??
                0.8) *
            100)
        .round();
    return 'Filter: $f ($i%)';
  }

  String get _captionLabel {
    final cap =
        widget.clip.editSpec?['captions'] as Map<String, dynamic>? ?? {};
    final p = cap['preset'] as String? ??
        widget.clip.editSpec?['caption_style'] as String? ??
        'futuristic';
    return 'Captions: ${p.toUpperCase()}';
  }

  String _defaultLabel(_Track t) => switch (t) {
        _Track.video => _clipTitle,
        _Track.audio => 'SFX / BGM',
        _Track.text => 'Teks Hook Baru',
        _Track.effect => _filterLabel,
        _Track.caption => _captionLabel,
      };

  // ---------------------------------------------------------------------------
  // Lifecycle
  // ---------------------------------------------------------------------------

  @override
  void initState() {
    super.initState();
    _syncFlags();
    _loadSegments();
    _playhead.value = _initialPlayhead();
    widget.videoController?.addListener(_onTick);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _jumpTo(_xOf(_playhead.value) - _viewportW * 0.25);
    });
  }

  int _initialPlayhead() {
    final p = widget.currentPlaybackMs;
    if (p >= widget.clip.startMs && p <= widget.clip.endMs) return p;
    return widget.clip.startMs;
  }

  @override
  void dispose() {
    _commitTimer?.cancel();
    widget.videoController?.removeListener(_onTick);
    _scroll.dispose();
    _focus.dispose();
    _playhead.dispose();
    _snapGuide.dispose();
    super.dispose();
  }

  @override
  void didUpdateWidget(covariant ClipTimeline old) {
    super.didUpdateWidget(old);

    if (old.videoController != widget.videoController) {
      old.videoController?.removeListener(_onTick);
      widget.videoController?.addListener(_onTick);
    }

    if (old.clip.id != widget.clip.id) {
      _undoStack.clear();
      _redoStack.clear();
      _commitTimer?.cancel();
      _syncFlags();
      _loadSegments();
      _playhead.value = _initialPlayhead();
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) _jumpTo(_xOf(_playhead.value) - _viewportW * 0.25);
      });
      return;
    }

    // Perubahan rentang dari luar (mis. Trim Awal/Akhir di dialog kata)
    final c = widget.clip;
    if ((c.startMs != old.clip.startMs || c.endMs != old.clip.endMs) &&
        !_dragging &&
        !_committing &&
        _commitTimer?.isActive != true &&
        (c.startMs != _activeStart || c.endMs != _activeEnd)) {
      final id = _newId('video');
      _segs[_Track.video] = [
        _Seg(id: id, label: _clipTitle, start: c.startMs, end: c.endMs),
      ];
      _selectedId = id;
      _playhead.value = _ci(_playhead.value, c.startMs, c.endMs);
    }

    if (!_scrubbing &&
        !_dragging &&
        old.currentPlaybackMs != widget.currentPlaybackMs &&
        DateTime.now().millisecondsSinceEpoch >= _ignoreTickUntil) {
      final ms = widget.currentPlaybackMs;
      if ((ms - _playhead.value).abs() >= 12) _playhead.value = ms;
    }
  }

  // ---------------------------------------------------------------------------
  // Data
  // ---------------------------------------------------------------------------

  String _newId(String prefix) =>
      '${prefix}_${DateTime.now().microsecondsSinceEpoch}_${_idSeq++}';

  void _syncFlags() {
    final spec = widget.clip.editSpec ?? {};
    _audioMuted = ((spec['volume'] as num?)?.toDouble() ?? 1.0) <= 0.0;
    _textVisible = spec['show_headline'] as bool? ?? true;
    _effectEnabled = (spec['filter'] as String? ?? 'Vibrant') != 'Normal';
    _captionVisible = spec['show_captions'] as bool? ?? true;
  }

  void _loadSegments() {
    final saved = widget.clip.editSpec?['timeline_segments'];
    if (saved is Map) {
      for (final t in _Track.values) {
        final raw = saved[t.name];
        _segs[t] = raw is List
            ? raw
                .whereType<Map>()
                .map((m) => _Seg.fromJson(Map<String, dynamic>.from(m)))
                .toList()
            : <_Seg>[];
      }
      if (_segs[_Track.video]!.isNotEmpty) {
        _sortAll();
        _selectedId = _segs[_Track.video]!.first.id;
        return;
      }
    }
    _loadDefaults();
  }

  void _loadDefaults() {
    final s = widget.clip.startMs;
    final e = math.max(widget.clip.endMs, s + _minDur * 2);
    _Seg mk(String p, String label) =>
        _Seg(id: '${p}_0', label: label, start: s, end: e);

    _segs[_Track.video] = [mk('video', _clipTitle)];
    _segs[_Track.audio] = [mk('audio', 'Audio Master')];
    _segs[_Track.text] = _textVisible ? [mk('text', _hookLabel)] : [];
    _segs[_Track.effect] = _effectEnabled ? [mk('effect', _filterLabel)] : [];
    _segs[_Track.caption] =
        _captionVisible ? [mk('caption', _captionLabel)] : [];
    _selectedId = 'video_0';
  }

  void _sortAll() {
    for (final l in _segs.values) {
      l.sort((a, b) => a.start.compareTo(b.start));
    }
  }

  _Hit? _selected() {
    for (final t in _Track.values) {
      for (final s in _segs[t]!) {
        if (s.id == _selectedId) return _Hit(t, s);
      }
    }
    return null;
  }

  bool _trackOn(_Track t) => switch (t) {
        _Track.video => true,
        _Track.audio => !_audioMuted,
        _Track.text => _textVisible,
        _Track.effect => _effectEnabled,
        _Track.caption => _captionVisible,
      };

  void _toggleTrack(_Track t) {
    setState(() {
      switch (t) {
        case _Track.audio:
          _audioMuted = !_audioMuted;
        case _Track.text:
          _textVisible = !_textVisible;
        case _Track.effect:
          _effectEnabled = !_effectEnabled;
        case _Track.caption:
          _captionVisible = !_captionVisible;
        case _Track.video:
          break;
      }
    });
    _emitSync();
  }

  // ---------------------------------------------------------------------------
  // Undo / Redo
  // ---------------------------------------------------------------------------

  _Snap _takeSnap() => _Snap({
        for (final e in _segs.entries) e.key: e.value.map((s) => s.clone()).toList(),
      }, _selectedId);

  void _push() {
    _undoStack.add(_takeSnap());
    if (_undoStack.length > 40) _undoStack.removeAt(0);
    _redoStack.clear();
  }

  void _restore(_Snap s) {
    for (final t in _Track.values) {
      _segs[t] = s.data[t]!.map((e) => e.clone()).toList();
    }
    _selectedId = s.selectedId;
  }

  void _undo() {
    if (_undoStack.isEmpty) return;
    _redoStack.add(_takeSnap());
    setState(() => _restore(_undoStack.removeLast()));
    _afterChange(video: true);
  }

  void _redo() {
    if (_redoStack.isEmpty) return;
    _undoStack.add(_takeSnap());
    setState(() => _restore(_redoStack.removeLast()));
    _afterChange(video: true);
  }

  // ---------------------------------------------------------------------------
  // Sinkronisasi ke parent
  // ---------------------------------------------------------------------------

  void _afterChange({bool video = false}) {
    _sortAll();
    _emitSync();
    if (video) _scheduleCommit();
  }

  void _emitSync() {
    final cb = widget.onEditSpecChanged;
    if (cb == null) return;
    final texts = _segs[_Track.text]!;
    final patch = <String, dynamic>{
      'timeline_segments': {
        for (final t in _Track.values)
          t.name: _segs[t]!.map((e) => e.toJson()).toList(),
      },
      'show_headline': _textVisible && texts.isNotEmpty,
      'show_captions': _captionVisible && _segs[_Track.caption]!.isNotEmpty,
      'volume': (_audioMuted || _segs[_Track.audio]!.isEmpty) ? 0.0 : 1.0,
    };
    if (texts.isNotEmpty) patch['hook_headline'] = texts.first.label;
    if (!_effectEnabled || _segs[_Track.effect]!.isEmpty) {
      patch['filter'] = 'Normal';
    }
    cb(patch);
  }

  void _scheduleCommit() {
    _commitTimer?.cancel();
    _commitTimer = Timer(const Duration(milliseconds: 150), _commitVideoBounds);
  }

  Future<void> _commitVideoBounds() async {
    if (!mounted) return;
    final v = _segs[_Track.video]!;
    if (v.isEmpty) return;
    final s = _activeStart;
    final e = _activeEnd;
    if (e - s < 1000) return;
    if (s == widget.clip.startMs && e == widget.clip.endMs) return;
    _committing = true;
    try {
      await widget.onTrim(s, e);
    } finally {
      _committing = false;
    }
  }

  // ---------------------------------------------------------------------------
  // Playhead, seek, scroll, zoom
  // ---------------------------------------------------------------------------

  void _onTick() {
    final c = widget.videoController;
    if (c == null || !c.value.isInitialized || _scrubbing || _dragging) return;
    if (DateTime.now().millisecondsSinceEpoch < _ignoreTickUntil) return;

    final pos = c.value.position.inMilliseconds;
    final v = _segs[_Track.video]!;

    // Lewati celah antar segmen video & loop di akhir
    if (c.value.isPlaying && v.isNotEmpty) {
      final sorted = [...v]..sort((a, b) => a.start.compareTo(b.start));
      final inside =
          sorted.any((s) => pos >= s.start - _gapTolMs && pos < s.end);
      if (!inside) {
        final next = sorted.where((s) => s.start > pos).firstOrNull;
        final target = (next ?? sorted.first).start;
        c.seekTo(Duration(milliseconds: target));
        _ignoreTickUntil = DateTime.now().millisecondsSinceEpoch + 120;
        _playhead.value = target;
        _follow(target);
        return;
      }
    }

    if ((pos - _playhead.value).abs() >= 12) {
      _playhead.value = pos;
      if (c.value.isPlaying) _follow(pos);
    }
  }

  void _seek(int ms, {bool force = false}) {
    final t = _ci(ms, 0, _totalMs);
    _playhead.value = t;
    final now = DateTime.now().millisecondsSinceEpoch;
    _ignoreTickUntil = now + 150;
    if (force || now - _lastSeekEmit >= 40) {
      _lastSeekEmit = now;
      widget.onSeek(t);
    }
  }

  void _jumpTo(double offset) {
    if (!_scroll.hasClients) return;
    _scroll.jumpTo(_cd(offset, 0.0, _scroll.position.maxScrollExtent));
  }

  /// Auto-follow saat play: hanya menggeser bila playhead keluar viewport.
  void _follow(int ms) {
    if (!_scroll.hasClients) return;
    final vx = _xOf(ms) - _scroll.offset;
    if (vx < 24 || vx > _viewportW - 48) {
      _jumpTo(_xOf(ms) - _viewportW * 0.25);
    }
  }

  void _zoomTo(double next, {int? anchorMs}) {
    final pps = _cd(next, _minPps, _maxPps);
    final anchor = anchorMs ?? _playhead.value;
    final vx = _scroll.hasClients
        ? _xOf(anchor) - _scroll.offset
        : _viewportW / 2;
    setState(() => _pps = pps);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _jumpTo(_xOf(anchor) - vx);
    });
  }

  void _fitClip() {
    final spanSec = math.max((_activeEnd - _activeStart) / 1000.0, 2.0);
    final pps = _cd(_viewportW * 0.8 / spanSec, _minPps, _maxPps);
    setState(() => _pps = pps);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _jumpTo(_xOf(_activeStart) - _viewportW * 0.1);
    });
  }

  void _beginScrub() {
    _scrubbing = true;
    final c = widget.videoController;
    if (c != null && c.value.isInitialized && c.value.isPlaying) c.pause();
  }

  void _scrubTo(double contentX) {
    _seek(_msAt(contentX));
    if (_scroll.hasClients) {
      final vx = contentX - _scroll.offset;
      if (vx < 30) {
        _jumpTo(_scroll.offset - 14);
      } else if (vx > _viewportW - 30) {
        _jumpTo(_scroll.offset + 14);
      }
    }
  }

  void _endScrub() {
    _scrubbing = false;
    _seek(_playhead.value, force: true);
  }

  // ---------------------------------------------------------------------------
  // Snap
  // ---------------------------------------------------------------------------

  int get _snapThresholdMs => (_snapPx / _pps * 1000).round();

  List<int> _collectSnapPoints(String excludeId) {
    final pts = <int>[0, _totalMs, _playhead.value];
    for (final l in _segs.values) {
      for (final s in l) {
        if (s.id == excludeId) continue;
        pts
          ..add(s.start)
          ..add(s.end);
      }
    }
    return pts;
  }

  int _snapEdge(int v, List<int> pts) {
    final thr = _snapThresholdMs;
    int? best;
    int bd = thr + 1;
    for (final p in pts) {
      final d = (v - p).abs();
      if (d < bd) {
        bd = d;
        best = p;
      }
    }
    _snapGuide.value = best;
    return best ?? v;
  }

  int _snapMove(int start, int dur, List<int> pts) {
    final thr = _snapThresholdMs;
    int bd = thr + 1;
    int result = start;
    int? guide;
    for (final p in pts) {
      final d1 = (start - p).abs();
      if (d1 < bd) {
        bd = d1;
        result = p;
        guide = p;
      }
      final d2 = (start + dur - p).abs();
      if (d2 < bd) {
        bd = d2;
        result = p - dur;
        guide = p;
      }
    }
    _snapGuide.value = guide;
    return result;
  }

  // ---------------------------------------------------------------------------
  // Drag (move / trim)
  // ---------------------------------------------------------------------------

  void _dragStart(_Track t, _Seg seg) {
    _dragging = true;
    _selectedId = seg.id;
    int lo = 0;
    int hi = _totalMs;
    for (final o in _segs[t]!) {
      if (o.id == seg.id) continue;
      if (o.end <= seg.start) lo = math.max(lo, o.end);
      if (o.start >= seg.end) hi = math.min(hi, o.start);
    }
    _drag = _Drag(
      seg: seg,
      origStart: seg.start,
      origEnd: seg.end,
      lo: lo,
      hi: hi,
      points: _collectSnapPoints(seg.id),
    );
    setState(() {});
  }

  void _dragUpdate(_Track t, double dx, _DragMode mode) {
    final d = _drag;
    if (d == null) return;
    if (!d.pushed) {
      // simpan undo SEBELUM perubahan pertama
      _undoStack.add(_takeSnapWith(d));
      if (_undoStack.length > 40) _undoStack.removeAt(0);
      _redoStack.clear();
      d.pushed = true;
    }
    d.accum += dx;
    final deltaMs = (d.accum / _pps * 1000).round();
    final seg = d.seg;

    setState(() {
      switch (mode) {
        case _DragMode.move:
          final dur = d.origEnd - d.origStart;
          var s = _snapMove(d.origStart + deltaMs, dur, d.points);
          s = _ci(s, d.lo, math.max(d.lo, d.hi - dur)); // clamp SETELAH snap
          seg.start = s;
          seg.end = s + dur;
        case _DragMode.left:
          var s = _snapEdge(d.origStart + deltaMs, d.points);
          s = _ci(s, d.lo, d.origEnd - _minDur); // clamp SETELAH snap
          seg.start = s;
        case _DragMode.right:
          var e = _snapEdge(d.origEnd + deltaMs, d.points);
          e = _ci(e, d.origStart + _minDur, d.hi); // clamp SETELAH snap
          seg.end = e;
      }
    });

    if (t == _Track.video) {
      _seek(mode == _DragMode.right ? seg.end : seg.start);
    }
    _scrollIfNearEdge(mode == _DragMode.right ? seg.end : seg.start);
  }

  /// Snapshot "sebelum drag": pakai nilai awal segmen yang di-drag.
  _Snap _takeSnapWith(_Drag d) {
    final snap = _takeSnap();
    for (final l in snap.data.values) {
      for (final s in l) {
        if (s.id == d.seg.id) {
          s.start = d.origStart;
          s.end = d.origEnd;
        }
      }
    }
    return snap;
  }

  void _scrollIfNearEdge(int ms) {
    if (!_scroll.hasClients) return;
    final vx = _xOf(ms) - _scroll.offset;
    if (vx < 20) {
      _jumpTo(_scroll.offset - 10);
    } else if (vx > _viewportW - 20) {
      _jumpTo(_scroll.offset + 10);
    }
  }

  void _dragEnd(_Track t) {
    final d = _drag;
    _drag = null;
    _dragging = false;
    _snapGuide.value = null;
    if (d != null && d.pushed) {
      setState(() {});
      _afterChange(video: t == _Track.video);
      if (t == _Track.video) _seek(_playhead.value, force: true);
    } else {
      setState(() {});
    }
  }

  // ---------------------------------------------------------------------------
  // Operasi: add / split / delete / duplicate / edit
  // ---------------------------------------------------------------------------

  int? _freeSlot(_Track t, int from, int dur) {
    var cand = _ci(from, 0, _totalMs);
    final list = [..._segs[t]!]..sort((a, b) => a.start.compareTo(b.start));
    for (final s in list) {
      if (cand + dur <= s.start) break;
      if (s.end > cand) cand = s.end;
    }
    if (cand + _minDur > _totalMs) return null;
    return cand;
  }

  void _add(_Track t, {String? label, int durMs = 6000}) {
    final start = _freeSlot(t, _playhead.value, durMs);
    if (start == null) return;
    final end = math.min(start + durMs, _totalMs);
    _push();
    final seg = _Seg(
      id: _newId(t.name),
      label: label ?? _defaultLabel(t),
      start: start,
      end: end,
    );
    setState(() {
      _segs[t]!.add(seg);
      _selectedId = seg.id;
      switch (t) {
        case _Track.audio:
          _audioMuted = false;
        case _Track.text:
          _textVisible = true;
        case _Track.effect:
          _effectEnabled = true;
        case _Track.caption:
          _captionVisible = true;
        case _Track.video:
          break;
      }
    });
    _afterChange(video: t == _Track.video);
  }

  void _split() {
    final t = _playhead.value;
    bool crosses(_Seg s) => t > s.start + _minDur && t < s.end - _minDur;

    final sel = _selected();
    final targets = <_Hit>[];
    if (sel != null && crosses(sel.seg)) {
      targets.add(sel);
    } else {
      for (final tr in _Track.values) {
        for (final s in _segs[tr]!) {
          if (crosses(s)) targets.add(_Hit(tr, s));
        }
      }
    }
    if (targets.isEmpty) return;

    _push();
    setState(() {
      for (final h in targets) {
        final oldEnd = h.seg.end;
        h.seg.end = t;
        final right = _Seg(
          id: _newId(h.track.name),
          label: h.seg.label,
          start: t,
          end: oldEnd,
        );
        _segs[h.track]!.add(right);
        if (h.track == _Track.video || sel?.seg.id == h.seg.id) {
          _selectedId = right.id;
        }
      }
    });
    _afterChange(video: targets.any((h) => h.track == _Track.video));
  }

  void _deleteSelected() {
    final sel = _selected();
    if (sel == null) return;
    _push();
    setState(() {
      final list = _segs[sel.track]!;
      final idx = list.indexWhere((s) => s.id == sel.seg.id);
      list.removeAt(idx);
      _selectedId = list.isEmpty
          ? null
          : list[_ci(idx, 0, list.length - 1)].id;
    });
    _afterChange(video: sel.track == _Track.video);
  }

  void _duplicateSelected() {
    final sel = _selected();
    if (sel == null) return;
    final start = _freeSlot(sel.track, sel.seg.end, sel.seg.dur);
    if (start == null) return;
    _push();
    final seg = _Seg(
      id: _newId(sel.track.name),
      label: '${sel.seg.label} (salinan)',
      start: start,
      end: math.min(start + sel.seg.dur, _totalMs),
    );
    setState(() {
      _segs[sel.track]!.add(seg);
      _selectedId = seg.id;
    });
    _afterChange(video: sel.track == _Track.video);
  }

  Future<void> _showAddDialog(_Track t) async {
    final ctrl = TextEditingController(text: _defaultLabel(t));
    double sec = 6.0;
    await showDialog<void>(
      context: context,
      builder: (ctx) => StatefulBuilder(
        builder: (c, setD) => AlertDialog(
          backgroundColor: CfColors.surface,
          shape: RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(14),
            side: const BorderSide(color: CfColors.border),
          ),
          title: Text(
            'Tambah ${t.name.toUpperCase()} di ${_fmt(_playhead.value)}',
            style: const TextStyle(
              color: CfColors.textPrimary,
              fontSize: 15,
              fontWeight: FontWeight.bold,
            ),
          ),
          content: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              TextField(
                controller: ctrl,
                autofocus: true,
                style: const TextStyle(color: Colors.white, fontSize: 13),
                decoration: const InputDecoration(labelText: 'Label / isi teks'),
              ),
              const SizedBox(height: 14),
              Text(
                'Durasi: ${sec.toStringAsFixed(0)} detik',
                style: const TextStyle(
                  color: CfColors.textSecondary,
                  fontSize: 12,
                ),
              ),
              Slider(
                value: sec,
                min: 1,
                max: 30,
                divisions: 29,
                activeColor: CfColors.brand,
                onChanged: (v) => setD(() => sec = v),
              ),
            ],
          ),
          actions: [
            TextButton(
              onPressed: () => Navigator.pop(ctx),
              child: const Text('Batal'),
            ),
            ElevatedButton(
              style: ElevatedButton.styleFrom(
                backgroundColor: const Color(0xFF2563EB),
                foregroundColor: Colors.white,
              ),
              onPressed: () {
                final v = ctrl.text.trim();
                Navigator.pop(ctx);
                _add(
                  t,
                  label: v.isNotEmpty ? v : null,
                  durMs: (sec * 1000).round(),
                );
              },
              child: const Text('Tambahkan'),
            ),
          ],
        ),
      ),
    );
  }

  Future<void> _showEditDialog(_Track t, _Seg seg) async {
    final ctrl = TextEditingController(text: seg.label);
    await showDialog<void>(
      context: context,
      builder: (ctx) => AlertDialog(
        backgroundColor: CfColors.surface,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(14),
          side: const BorderSide(color: CfColors.border),
        ),
        title: const Text(
          'Edit Komponen Timeline',
          style: TextStyle(
            color: CfColors.textPrimary,
            fontSize: 15,
            fontWeight: FontWeight.bold,
          ),
        ),
        content: TextField(
          controller: ctrl,
          autofocus: true,
          style: const TextStyle(color: Colors.white, fontSize: 13),
          decoration: const InputDecoration(labelText: 'Teks / Nama Segmen'),
          onSubmitted: (_) => Navigator.pop(ctx, true),
        ),
        actions: [
          TextButton(
            onPressed: () {
              Navigator.pop(ctx);
              setState(() => _selectedId = seg.id);
              _deleteSelected();
            },
            child: const Text(
              'Hapus',
              style: TextStyle(color: Colors.redAccent),
            ),
          ),
          ElevatedButton(
            style: ElevatedButton.styleFrom(
              backgroundColor: const Color(0xFF2563EB),
              foregroundColor: Colors.white,
            ),
            onPressed: () {
              final v = ctrl.text.trim();
              Navigator.pop(ctx);
              if (v.isNotEmpty && v != seg.label) {
                _push();
                setState(() => seg.label = v);
                _afterChange();
              }
            },
            child: const Text('Simpan'),
          ),
        ],
      ),
    );
  }

  // ---------------------------------------------------------------------------
  // Keyboard & mouse wheel
  // ---------------------------------------------------------------------------

  KeyEventResult _onKey(FocusNode node, KeyEvent e) {
    if (e is! KeyDownEvent && e is! KeyRepeatEvent) return KeyEventResult.ignored;
    final hw = HardwareKeyboard.instance;
    final ctrl = hw.isControlPressed || hw.isMetaPressed;
    final k = e.logicalKey;

    if (k == LogicalKeyboardKey.delete || k == LogicalKeyboardKey.backspace) {
      _deleteSelected();
      return KeyEventResult.handled;
    }
    if (ctrl && k == LogicalKeyboardKey.keyZ) {
      hw.isShiftPressed ? _redo() : _undo();
      return KeyEventResult.handled;
    }
    if (ctrl && k == LogicalKeyboardKey.keyY) {
      _redo();
      return KeyEventResult.handled;
    }
    if (ctrl && k == LogicalKeyboardKey.keyD) {
      _duplicateSelected();
      return KeyEventResult.handled;
    }
    if (!ctrl && k == LogicalKeyboardKey.keyS) {
      _split();
      return KeyEventResult.handled;
    }
    if (k == LogicalKeyboardKey.space) {
      final c = widget.videoController;
      if (c != null && c.value.isInitialized) {
        if (c.value.isPlaying) {
          c.pause();
        } else {
          final pos = c.value.position.inMilliseconds;
          if (pos < _activeStart - _gapTolMs || pos >= _activeEnd) {
            c.seekTo(Duration(milliseconds: _activeStart));
          }
          c.play();
        }
      }
      return KeyEventResult.handled;
    }
    if (k == LogicalKeyboardKey.arrowLeft || k == LogicalKeyboardKey.arrowRight) {
      final step = hw.isShiftPressed ? 1000 : 33;
      final dir = k == LogicalKeyboardKey.arrowLeft ? -1 : 1;
      _seek(_playhead.value + dir * step, force: true);
      _follow(_playhead.value);
      return KeyEventResult.handled;
    }
    if (k == LogicalKeyboardKey.home) {
      _seek(_activeStart, force: true);
      _follow(_activeStart);
      return KeyEventResult.handled;
    }
    if (k == LogicalKeyboardKey.end) {
      _seek(_activeEnd, force: true);
      _follow(_activeEnd);
      return KeyEventResult.handled;
    }
    return KeyEventResult.ignored;
  }

  void _onPointerSignal(PointerSignalEvent e) {
    if (e is! PointerScrollEvent) return;
    GestureBinding.instance.pointerSignalResolver.register(e, (ev) {
      final s = ev as PointerScrollEvent;
      if (HardwareKeyboard.instance.isControlPressed) {
        _zoomTo(_pps * (s.scrollDelta.dy > 0 ? 0.88 : 1.14));
      } else if (_scroll.hasClients) {
        final d = s.scrollDelta.dx.abs() > s.scrollDelta.dy.abs()
            ? s.scrollDelta.dx
            : s.scrollDelta.dy;
        _jumpTo(_scroll.offset + d);
      }
    });
  }

  // ---------------------------------------------------------------------------
  // UI
  // ---------------------------------------------------------------------------

  @override
  Widget build(BuildContext context) {
    return Focus(
      focusNode: _focus,
      onKeyEvent: _onKey,
      child: ExcludeSemantics(
        child: Material(
          color: Colors.transparent,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              _buildToolbar(),
              SizedBox(height: _contentH, child: _buildCanvas()),
            ],
          ),
        ),
      ),
    );
  }

  Widget _buildToolbar() {
    final span = _activeEnd - _activeStart;
    return SizedBox(
      height: 36,
      child: SingleChildScrollView(
        scrollDirection: Axis.horizontal,
        padding: const EdgeInsets.symmetric(horizontal: 6),
        child: Row(
          children: [
            InkWell(
              onTap: () {
                _seek(_activeStart, force: true);
                _jumpTo(_xOf(_activeStart) - _viewportW * 0.25);
              },
              borderRadius: BorderRadius.circular(6),
              child: Container(
                padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
                decoration: BoxDecoration(
                  color: CfColors.selection.withValues(alpha: 0.16),
                  borderRadius: BorderRadius.circular(6),
                  border: Border.all(
                    color: CfColors.selection.withValues(alpha: 0.6),
                  ),
                ),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    const Icon(
                      Icons.bookmark_rounded,
                      size: 12,
                      color: CfColors.selection,
                    ),
                    const SizedBox(width: 4),
                    Text(
                      'IN ${_fmt(_activeStart)} - OUT ${_fmt(_activeEnd)} (${(span / 1000).round()}s)',
                      style: const TextStyle(
                        color: CfColors.selection,
                        fontSize: 10,
                        fontWeight: FontWeight.w700,
                        fontFamily: 'GeistMono',
                      ),
                    ),
                  ],
                ),
              ),
            ),
            const SizedBox(width: 6),
            _chip(Icons.content_cut, 'Split', CfColors.selection, _split),
            const SizedBox(width: 6),
            _chip(
              Icons.delete_forever_rounded,
              'Hapus',
              Colors.redAccent,
              _selectedId != null ? _deleteSelected : null,
              bg: Colors.red.withValues(alpha: 0.16),
              border: Colors.redAccent.withValues(alpha: 0.5),
            ),
            const SizedBox(width: 6),
            _chip(
              Icons.copy_rounded,
              'Duplikat',
              Colors.cyanAccent,
              _selectedId != null ? _duplicateSelected : null,
            ),
            const SizedBox(width: 8),
            Container(width: 1, height: 18, color: CfColors.border),
            const SizedBox(width: 8),
            _chip(Icons.add, 'Teks', const Color(0xFF22B866),
                () => _showAddDialog(_Track.text)),
            const SizedBox(width: 5),
            _chip(Icons.add, 'Audio', const Color(0xFFA27CF4),
                () => _showAddDialog(_Track.audio)),
            const SizedBox(width: 5),
            _chip(Icons.add, 'Efek', const Color(0xFFF2456C),
                () => _showAddDialog(_Track.effect)),
            const SizedBox(width: 5),
            _chip(Icons.add, 'Caption', const Color(0xFF169DDF),
                () => _add(_Track.caption)),
            const SizedBox(width: 5),
            _chip(Icons.add, 'Video', CfColors.selection,
                () => _add(_Track.video, durMs: 10000)),
            const SizedBox(width: 8),
            Container(width: 1, height: 18, color: CfColors.border),
            const SizedBox(width: 4),
            IconButton(
              icon: const Icon(Icons.undo, size: 15),
              constraints: const BoxConstraints(),
              padding: const EdgeInsets.all(4),
              tooltip: 'Undo (Ctrl+Z)',
              onPressed: _undoStack.isNotEmpty ? _undo : null,
            ),
            IconButton(
              icon: const Icon(Icons.redo, size: 15),
              constraints: const BoxConstraints(),
              padding: const EdgeInsets.all(4),
              tooltip: 'Redo (Ctrl+Y)',
              onPressed: _redoStack.isNotEmpty ? _redo : null,
            ),
            TextButton(
              onPressed: _fitClip,
              style: TextButton.styleFrom(
                padding: const EdgeInsets.symmetric(horizontal: 6),
                minimumSize: const Size(36, 24),
              ),
              child: const Text(
                'Fokus Klip',
                style: TextStyle(
                  fontSize: 10.5,
                  color: CfColors.brand,
                  fontWeight: FontWeight.bold,
                ),
              ),
            ),
            IconButton(
              icon: const Icon(Icons.remove, size: 14),
              constraints: const BoxConstraints(),
              padding: const EdgeInsets.symmetric(horizontal: 4),
              onPressed: () => _zoomTo(_pps * 0.8),
            ),
            SizedBox(
              width: 90,
              child: SliderTheme(
                data: SliderTheme.of(context).copyWith(
                  trackHeight: 2,
                  thumbShape: const RoundSliderThumbShape(
                    enabledThumbRadius: 6,
                  ),
                  overlayShape: SliderComponentShape.noOverlay,
                ),
                child: Slider(
                  value: _cd(_pps, _minPps, _maxPps),
                  min: _minPps,
                  max: _maxPps,
                  activeColor: CfColors.brand,
                  onChanged: (v) => _zoomTo(v),
                ),
              ),
            ),
            IconButton(
              icon: const Icon(Icons.add, size: 14),
              constraints: const BoxConstraints(),
              padding: const EdgeInsets.symmetric(horizontal: 4),
              onPressed: () => _zoomTo(_pps * 1.25),
            ),
          ],
        ),
      ),
    );
  }

  Widget _chip(
    IconData icon,
    String label,
    Color iconColor,
    VoidCallback? onTap, {
    Color? bg,
    Color? border,
  }) {
    return InkWell(
      onTap: onTap,
      borderRadius: BorderRadius.circular(6),
      child: Opacity(
        opacity: onTap != null ? 1.0 : 0.35,
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 4),
          decoration: BoxDecoration(
            color: bg ?? CfColors.surfaceHigh,
            borderRadius: BorderRadius.circular(6),
            border: Border.all(color: border ?? CfColors.border),
          ),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              Icon(icon, size: 12, color: iconColor),
              const SizedBox(width: 3),
              Text(
                label,
                style: const TextStyle(
                  color: CfColors.textPrimary,
                  fontSize: 10.5,
                  fontWeight: FontWeight.w600,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }

  Widget _buildCanvas() {
    return LayoutBuilder(
      builder: (context, constraints) {
        _viewportW = constraints.maxWidth;
        final contentW =
            _pad + _totalMs / 1000.0 * _pps + _viewportW * 0.5;
        final tracks = widget.showTracks ? _Track.values : [_Track.video];
        final others = <int>[];
        for (final c in widget.existingClips) {
          if (c.id == widget.clip.id) continue;
          others
            ..add(c.startMs)
            ..add(c.endMs);
        }

        return Listener(
          onPointerDown: (_) => _focus.requestFocus(),
          onPointerSignal: _onPointerSignal,
          child: ScrollConfiguration(
            behavior: ScrollConfiguration.of(context).copyWith(
              dragDevices: {
                PointerDeviceKind.touch,
                PointerDeviceKind.mouse,
                PointerDeviceKind.trackpad,
              },
            ),
            child: SingleChildScrollView(
              controller: _scroll,
              scrollDirection: Axis.horizontal,
              physics: const ClampingScrollPhysics(),
              child: SizedBox(
                width: contentW,
                height: _contentH,
                child: Stack(
                  children: [
                    // Latar: klik area kosong = batalkan pilihan
                    Positioned.fill(
                      child: GestureDetector(
                        behavior: HitTestBehavior.opaque,
                        onTapDown: (_) {
                          if (_selectedId != null) {
                            setState(() => _selectedId = null);
                          }
                        },
                      ),
                    ),

                    // Penggaris (hanya menggambar tick yang terlihat)
                    Positioned.fill(
                      child: IgnorePointer(
                        child: AnimatedBuilder(
                          animation: _scroll,
                          builder: (context, _) {
                            final off = _scroll.hasClients ? _scroll.offset : 0.0;
                            return CustomPaint(
                              painter: _RulerPainter(
                                totalMs: _totalMs,
                                pps: _pps,
                                pad: _pad,
                                rulerH: _rulerH,
                                viewStart: off,
                                viewEnd: off + _viewportW,
                              ),
                            );
                          },
                        ),
                      ),
                    ),

                    // Area aktif IN/OUT + klip lain
                    Positioned.fill(
                      child: IgnorePointer(
                        child: CustomPaint(
                          painter: _ShadePainter(
                            activeStart: _activeStart,
                            activeEnd: _activeEnd,
                            pps: _pps,
                            pad: _pad,
                            rulerH: _rulerH,
                            others: others,
                          ),
                        ),
                      ),
                    ),

                    // Track
                    for (final t in tracks) ...[
                      if (_segs[t]!.isEmpty)
                        _emptySlot(t)
                      else
                        ..._orderedSegs(t).map((s) => _segWidget(t, s)),
                    ],

                    // Ruler: tap / drag untuk scrub
                    Positioned(
                      left: 0,
                      right: 0,
                      top: 0,
                      height: _rulerH,
                      child: GestureDetector(
                        behavior: HitTestBehavior.opaque,
                        onTapDown: (d) => _seek(_msAt(d.localPosition.dx), force: true),
                        onHorizontalDragStart: (d) {
                          _beginScrub();
                          _scrubTo(d.localPosition.dx);
                        },
                        onHorizontalDragUpdate: (d) => _scrubTo(d.localPosition.dx),
                        onHorizontalDragEnd: (_) => _endScrub(),
                        onHorizontalDragCancel: _endScrub,
                      ),
                    ),

                    // Garis snap
                    Positioned.fill(
                      child: IgnorePointer(
                        child: ValueListenableBuilder<int?>(
                          valueListenable: _snapGuide,
                          builder: (context, ms, _) {
                            if (ms == null) return const SizedBox.shrink();
                            return Stack(
                              children: [
                                Positioned(
                                  left: _xOf(ms) - 0.5,
                                  top: _rulerH,
                                  bottom: 0,
                                  width: 1,
                                  child: const ColoredBox(
                                    color: CfColors.selection,
                                  ),
                                ),
                              ],
                            );
                          },
                        ),
                      ),
                    ),

                    // Playhead
                    Positioned.fill(
                      child: IgnorePointer(
                        child: ValueListenableBuilder<int>(
                          valueListenable: _playhead,
                          builder: (context, ms, _) {
                            final x = _xOf(ms);
                            return Stack(
                              children: [
                                Positioned(
                                  left: x - 1,
                                  top: 0,
                                  bottom: 0,
                                  width: 2,
                                  child: const ColoredBox(color: Colors.white),
                                ),
                                Positioned(
                                  left: x - 25,
                                  top: 3,
                                  width: 50,
                                  height: 18,
                                  child: Container(
                                    alignment: Alignment.center,
                                    decoration: BoxDecoration(
                                      color: Colors.white,
                                      borderRadius: BorderRadius.circular(4),
                                    ),
                                    child: Text(
                                      _fmt(ms),
                                      style: const TextStyle(
                                        color: Colors.black,
                                        fontSize: 10,
                                        fontWeight: FontWeight.w800,
                                        fontFamily: 'GeistMono',
                                      ),
                                    ),
                                  ),
                                ),
                              ],
                            );
                          },
                        ),
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ),
        );
      },
    );
  }

  List<_Seg> _orderedSegs(_Track t) {
    final l = [..._segs[t]!];
    l.sort((a, b) =>
        (a.id == _selectedId ? 1 : 0) - (b.id == _selectedId ? 1 : 0));
    return l;
  }

  Widget _emptySlot(_Track t) {
    final prompt = switch (t) {
      _Track.video => '+ Tambah klip video di playhead',
      _Track.audio => '+ Tambah audio / BGM di playhead',
      _Track.text => '+ Tambah teks / hook di playhead',
      _Track.effect => '+ Tambah efek filter di playhead',
      _Track.caption => '+ Tambah auto-captions di playhead',
    };
    return Positioned(
      left: _xOf(_activeStart),
      top: _topOf(t),
      width: math.max((_activeEnd - _activeStart) / 1000.0 * _pps, 200.0),
      height: _heightOf(t),
      child: InkWell(
        onTap: () => (t == _Track.text || t == _Track.audio || t == _Track.effect)
            ? _showAddDialog(t)
            : _add(t, durMs: t == _Track.video ? 10000 : 6000),
        borderRadius: BorderRadius.all(CfRadius.sm),
        child: Container(
          decoration: BoxDecoration(
            color: Colors.white.withValues(alpha: 0.04),
            borderRadius: BorderRadius.all(CfRadius.sm),
            border: Border.all(color: Colors.white24),
          ),
          child: Center(
            child: Text(
              prompt,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: const TextStyle(
                color: CfColors.textTertiary,
                fontSize: 10.5,
                fontWeight: FontWeight.w600,
              ),
            ),
          ),
        ),
      ),
    );
  }

  Color _trackColor(_Track t) => switch (t) {
        _Track.video => CfColors.surfaceHigh,
        _Track.audio => CfTrackColors.standard.audio,
        _Track.text => CfTrackColors.standard.text,
        _Track.effect => CfTrackColors.standard.effect,
        _Track.caption => CfTrackColors.standard.caption,
      };

  IconData _trackIcon(_Track t) => switch (t) {
        _Track.video => Icons.movie_creation_outlined,
        _Track.audio => Icons.music_note,
        _Track.text => Icons.text_fields,
        _Track.effect => Icons.auto_fix_high,
        _Track.caption => Icons.closed_caption_outlined,
      };

  IconData? _trailingIcon(_Track t) {
    final on = _trackOn(t);
    return switch (t) {
      _Track.video => null,
      _Track.audio => on ? Icons.volume_up : Icons.volume_off,
      _ => on ? Icons.visibility_outlined : Icons.visibility_off_outlined,
    };
  }

  int? _tabOf(_Track t) => switch (t) {
        _Track.video => 0,
        _Track.audio => 1,
        _Track.text => 2,
        _Track.effect => 3,
        _Track.caption => 5,
      };

  Widget _segWidget(_Track t, _Seg seg) {
    final sel = seg.id == _selectedId;
    final isVideo = t == _Track.video;
    final on = _trackOn(t);
    final w = math.max(seg.dur / 1000.0 * _pps, 24.0);
    final hw = math.min(14.0, w / 3);
    final base = _trackColor(t);
    final textColor = isVideo ? Colors.white : CfColors.onAccent;
    final trailing = _trailingIcon(t);

    return Positioned(
      key: ValueKey(seg.id),
      left: _xOf(seg.start),
      top: _topOf(t),
      width: w,
      height: _heightOf(t),
      child: Stack(
        children: [
          Positioned.fill(
            child: MouseRegion(
              cursor: SystemMouseCursors.click,
              child: GestureDetector(
                behavior: HitTestBehavior.opaque,
                onTapDown: (_) {
                  _focus.requestFocus();
                  if (_selectedId != seg.id) {
                    setState(() => _selectedId = seg.id);
                  }
                },
                onTap: () {
                  final tab = _tabOf(t);
                  if (tab != null) widget.onTrackTap?.call(tab);
                },
                onDoubleTap: () => _showEditDialog(t, seg),
                onHorizontalDragStart: (_) => _dragStart(t, seg),
                onHorizontalDragUpdate: (d) =>
                    _dragUpdate(t, d.delta.dx, _DragMode.move),
                onHorizontalDragEnd: (_) => _dragEnd(t),
                onHorizontalDragCancel: () => _dragEnd(t),
                child: Container(
                  clipBehavior: ui.Clip.antiAlias,
                  decoration: BoxDecoration(
                    color: on ? base : base.withValues(alpha: 0.35),
                    borderRadius: BorderRadius.all(CfRadius.sm),
                    border: Border.all(
                      color: sel
                          ? CfColors.selection
                          : (isVideo ? Colors.white54 : Colors.white24),
                      width: sel ? 2.0 : 1.0,
                    ),
                  ),
                  child: Stack(
                    children: [
                      if (isVideo)
                        const Positioned.fill(
                          child: IgnorePointer(
                            child: CustomPaint(painter: _FilmPainter()),
                          ),
                        ),
                      if (w >= 44)
                        Padding(
                          padding: EdgeInsets.symmetric(
                            horizontal: sel ? hw + 4 : 8,
                          ),
                          child: Row(
                            children: [
                              if (w > 70) ...[
                                Icon(
                                  _trackIcon(t),
                                  size: 13,
                                  color: isVideo
                                      ? CfColors.selection
                                      : textColor,
                                ),
                                const SizedBox(width: 5),
                              ],
                              Expanded(
                                child: isVideo
                                    ? Column(
                                        mainAxisAlignment:
                                            MainAxisAlignment.center,
                                        crossAxisAlignment:
                                            CrossAxisAlignment.start,
                                        children: [
                                          Text(
                                            seg.label,
                                            maxLines: 1,
                                            overflow: TextOverflow.ellipsis,
                                            style: TextStyle(
                                              color: textColor,
                                              fontSize: 11,
                                              fontWeight: FontWeight.w700,
                                              shadows: const [
                                                Shadow(
                                                  blurRadius: 3,
                                                  color: Colors.black,
                                                ),
                                              ],
                                            ),
                                          ),
                                          Text(
                                            '${_fmt(seg.start)} – ${_fmt(seg.end)} · ${(seg.dur / 1000).round()}s',
                                            maxLines: 1,
                                            overflow: TextOverflow.ellipsis,
                                            style: const TextStyle(
                                              color: CfColors.selection,
                                              fontSize: 9,
                                              fontWeight: FontWeight.bold,
                                              fontFamily: 'GeistMono',
                                              shadows: [
                                                Shadow(
                                                  blurRadius: 3,
                                                  color: Colors.black,
                                                ),
                                              ],
                                            ),
                                          ),
                                        ],
                                      )
                                    : Text(
                                        seg.label,
                                        maxLines: 1,
                                        overflow: TextOverflow.ellipsis,
                                        style: TextStyle(
                                          color: textColor,
                                          fontSize: 11,
                                          fontWeight: FontWeight.w700,
                                        ),
                                      ),
                              ),
                              if (sel && w > 150)
                                GestureDetector(
                                  onTap: () => _showEditDialog(t, seg),
                                  child: Padding(
                                    padding: const EdgeInsets.symmetric(
                                      horizontal: 3,
                                    ),
                                    child: Icon(
                                      Icons.edit_outlined,
                                      size: 13,
                                      color: textColor,
                                    ),
                                  ),
                                ),
                              if (trailing != null && w > 130)
                                GestureDetector(
                                  onTap: () => _toggleTrack(t),
                                  child: Padding(
                                    padding: const EdgeInsets.symmetric(
                                      horizontal: 3,
                                    ),
                                    child: Icon(
                                      trailing,
                                      size: 13,
                                      color: textColor,
                                    ),
                                  ),
                                ),
                              if (sel && w > 90)
                                GestureDetector(
                                  onTap: _deleteSelected,
                                  child: Container(
                                    margin: const EdgeInsets.only(left: 3),
                                    padding: const EdgeInsets.all(2),
                                    decoration: BoxDecoration(
                                      color: Colors.black.withValues(alpha: 0.4),
                                      shape: BoxShape.circle,
                                    ),
                                    child: const Icon(
                                      Icons.close,
                                      size: 11,
                                      color: Colors.white,
                                    ),
                                  ),
                                ),
                            ],
                          ),
                        ),
                    ],
                  ),
                ),
              ),
            ),
          ),
          if (sel) _handle(t, seg, left: true, w: hw),
          if (sel) _handle(t, seg, left: false, w: hw),
        ],
      ),
    );
  }

  Widget _handle(_Track t, _Seg seg, {required bool left, required double w}) {
    return Positioned(
      left: left ? 0 : null,
      right: left ? null : 0,
      top: 0,
      bottom: 0,
      width: w,
      child: MouseRegion(
        cursor: SystemMouseCursors.resizeLeftRight,
        child: GestureDetector(
          behavior: HitTestBehavior.opaque,
          onHorizontalDragStart: (_) => _dragStart(t, seg),
          onHorizontalDragUpdate: (d) => _dragUpdate(
            t,
            d.delta.dx,
            left ? _DragMode.left : _DragMode.right,
          ),
          onHorizontalDragEnd: (_) => _dragEnd(t),
          onHorizontalDragCancel: () => _dragEnd(t),
          child: Container(
            decoration: BoxDecoration(
              color: CfColors.selection,
              borderRadius: BorderRadius.horizontal(
                left: left ? const Radius.circular(5) : Radius.zero,
                right: left ? Radius.zero : const Radius.circular(5),
              ),
            ),
            child: Center(
              child: Container(
                width: 2,
                height: 14,
                decoration: BoxDecoration(
                  color: Colors.black87,
                  borderRadius: BorderRadius.circular(1),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

// =============================================================================
// Painters
// =============================================================================

class _RulerPainter extends CustomPainter {
  const _RulerPainter({
    required this.totalMs,
    required this.pps,
    required this.pad,
    required this.rulerH,
    required this.viewStart,
    required this.viewEnd,
  });

  final int totalMs;
  final double pps;
  final double pad;
  final double rulerH;
  final double viewStart;
  final double viewEnd;

  int _niceStep() {
    for (final s in const [1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 1800]) {
      if (s * pps >= 80) return s;
    }
    return 3600;
  }

  @override
  void paint(Canvas canvas, Size size) {
    final step = _niceStep();
    final stepPx = step * pps;
    final totalSec = totalMs / 1000.0;

    final major = Paint()
      ..color = CfColors.borderStrong
      ..strokeWidth = 1;
    final minor = Paint()
      ..color = CfColors.borderStrong.withValues(alpha: 0.55)
      ..strokeWidth = 1;
    final grid = Paint()
      ..color = CfColors.border.withValues(alpha: 0.22)
      ..strokeWidth = 1;

    canvas.drawLine(
      Offset(0, rulerH),
      Offset(size.width, rulerH),
      Paint()..color = CfColors.border,
    );

    final first = math.max(0, ((viewStart - pad) / stepPx).floor() - 1);
    final last = math.min(
      (totalSec / step).ceil(),
      ((viewEnd - pad) / stepPx).ceil() + 1,
    );

    for (var i = first; i <= last; i++) {
      final x = pad + i * stepPx;
      canvas.drawLine(Offset(x, rulerH - 9), Offset(x, rulerH), major);
      canvas.drawLine(Offset(x, rulerH), Offset(x, size.height), grid);

      for (var j = 1; j < 4; j++) {
        final mx = x + stepPx * j / 4;
        if (mx > pad + totalSec * pps) break;
        canvas.drawLine(Offset(mx, rulerH - 4), Offset(mx, rulerH), minor);
      }

      final tp = TextPainter(
        text: TextSpan(
          text: _fmt(i * step * 1000),
          style: const TextStyle(
            color: CfColors.textTertiary,
            fontSize: 10,
            fontFamily: 'GeistMono',
          ),
        ),
        textDirection: TextDirection.ltr,
      )..layout();
      tp.paint(canvas, Offset(x + 3, 3));
    }
  }

  @override
  bool shouldRepaint(covariant _RulerPainter o) =>
      totalMs != o.totalMs ||
      pps != o.pps ||
      viewStart != o.viewStart ||
      viewEnd != o.viewEnd;
}

class _ShadePainter extends CustomPainter {
  const _ShadePainter({
    required this.activeStart,
    required this.activeEnd,
    required this.pps,
    required this.pad,
    required this.rulerH,
    required this.others,
  });

  final int activeStart;
  final int activeEnd;
  final double pps;
  final double pad;
  final double rulerH;
  final List<int> others; // [start0,end0,start1,end1,...]

  @override
  void paint(Canvas canvas, Size size) {
    final sx = pad + activeStart / 1000.0 * pps;
    final ex = pad + activeEnd / 1000.0 * pps;
    final dim = Paint()..color = Colors.black.withValues(alpha: 0.28);

    canvas.drawRect(Rect.fromLTRB(0, rulerH, sx, size.height), dim);
    canvas.drawRect(Rect.fromLTRB(ex, rulerH, size.width, size.height), dim);
    canvas.drawRect(
      Rect.fromLTRB(sx, rulerH - 3, ex, rulerH),
      Paint()..color = CfColors.selection,
    );

    for (var i = 0; i + 1 < others.length; i += 2) {
      final a = pad + others[i] / 1000.0 * pps;
      final b = pad + others[i + 1] / 1000.0 * pps;
      canvas.drawRect(
        Rect.fromLTRB(a, rulerH - 3, b, rulerH),
        Paint()..color = CfColors.brand.withValues(alpha: 0.5),
      );
    }

    final line = Paint()
      ..color = CfColors.selection.withValues(alpha: 0.8)
      ..strokeWidth = 1.2;
    canvas.drawLine(Offset(sx, rulerH), Offset(sx, size.height), line);
    canvas.drawLine(Offset(ex, rulerH), Offset(ex, size.height), line);
  }

  @override
  bool shouldRepaint(covariant _ShadePainter o) =>
      activeStart != o.activeStart ||
      activeEnd != o.activeEnd ||
      pps != o.pps ||
      !listEquals(others, o.others);
}

class _FilmPainter extends CustomPainter {
  const _FilmPainter();

  @override
  void paint(Canvas canvas, Size size) {
    final p = Paint()
      ..color = Colors.white.withValues(alpha: 0.07)
      ..strokeWidth = 1.5;
    for (double x = 40; x < size.width; x += 40) {
      canvas.drawLine(Offset(x, 0), Offset(x, size.height), p);
    }
  }

  @override
  bool shouldRepaint(covariant _FilmPainter old) => false;
}
