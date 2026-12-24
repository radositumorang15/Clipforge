import 'dart:async';
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:dio/dio.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:video_player/video_player.dart';

import '../models/clip.dart';
import '../models/clip_angle.dart';
import '../models/timeline_effects.dart';
import '../motion/flash_blur.dart';
import '../network/api_client.dart';
import '../theme/cf_colors.dart';
import '../theme/cf_radius.dart';
import '../theme/cf_track_colors.dart';

// =============================================================================
// Helper & model
// =============================================================================

enum _Track { video, media, audio, text, effect, caption }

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
    Map<String, dynamic>? data,
  }) : data = data ?? {};

  final String id;
  String label;
  int start;
  int end;

  /// Field tambahan per segmen (mis. efek: `filter`, `intensity`).
  final Map<String, dynamic> data;

  int get dur => end - start;

  _Seg clone() => _Seg(id: id, label: label, start: start, end: end, data: {...data});

  _Seg copyAs(String newId, {String? label, required int start, required int end}) =>
      _Seg(id: newId, label: label ?? this.label, start: start, end: end, data: {...data});

  Map<String, dynamic> toJson() => {
        ...data,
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
      data: {
        for (final en in j.entries)
          if (!const {'id', 'label', 'start_ms', 'end_ms'}.contains(en.key)) en.key: en.value,
      },
    );
  }
}

String _effectLabel(String filter, double intensity) =>
    '$filter ${(intensity * 100).round()}%';

/// Akses dari luar (panel Effects editor) ke segmen timeline.
class ClipTimelineController {
  _ClipTimelineState? _state;

  /// ID segmen yang sedang dipilih di timeline.
  final ValueNotifier<String?> selectedId = ValueNotifier<String?>(null);

  /// Tambah efek di posisi playhead (mengisi slot kosong berikutnya).
  void addEffect(String filter, {double intensity = 0.8, int durMs = 3000}) =>
      _state?._addEffect(filter, intensity, durMs);

  void updateEffect(String id, {String? filter, double? intensity}) =>
      _state?._updateEffect(id, filter: filter, intensity: intensity);

  /// Tambah media (B-roll/foto/stiker) di playhead, atau isi slot rekomendasi [intoSlotId].
  /// [data] berisi `file`, `kind`, `mode`, `thumb_url`, dll. Mengembalikan id segmen.
  String? addMedia(Map<String, dynamic> data,
          {required String label, int durMs = 3000, String? intoSlotId}) =>
      _state?._addMedia(data, label, durMs, intoSlotId);

  /// Tambah SFX di playhead (track Audio).
  /// [file] boleh path aset (`assets/sfx/…`) atau path absolut file lokal.
  String? addSfx({
    required String sfxId,
    required String label,
    required String file,
    int durMs = 500,
    double vol = 0.7,
  }) =>
      _state?._addSfx(
        sfxId: sfxId,
        label: label,
        file: file,
        durMs: durMs,
        vol: vol,
      );

  void updateMedia(String id, Map<String, dynamic> patch, {String? label}) =>
      _state?._updateMedia(id, patch, label);

  /// Ganti semua slot rekomendasi AI (segmen media tanpa file) dengan [slots]
  /// (`start_ms`, `end_ms` absolut + field slot). Slot yang menimpa media terisi dilewati.
  int setMediaSlots(List<Map<String, dynamic>> slots) =>
      _state?._setMediaSlots(slots) ?? 0;

  void removeSegment(String id) => _state?._removeById(id);

  /// Tempel segmen yang disalin di timeline (Ctrl+V) bila timeline sedang fokus.
  /// `false` = tidak ada yang ditempel, Ctrl+V boleh dipakai untuk hal lain.
  bool pasteSegments() {
    final s = _state;
    if (s == null || !s._focus.hasFocus) return false;
    return s._pasteSegments();
  }

  void select(String id) => _state?._selectById(id);

  /// Muat ulang segmen dari [Clip.editSpec] (mis. setelah reset klip ke asli).
  void reloadFromClip() => _state?._reloadFromClip();

  void dispose() => selectedId.dispose();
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
    this.group = const [],
    this.minDelta = 0,
    this.maxDelta = 0,
  });

  final _Seg seg;
  final int origStart;
  final int origEnd;
  final int lo; // batas kiri (akhir segmen tetangga sebelumnya)
  final int hi; // batas kanan (awal segmen tetangga berikutnya)
  final List<int> points;

  /// Geser grup (multi-select): (track, segmen, start awal, end awal) dan batas geser bersama.
  final List<(_Track, _Seg, int, int)> group;
  final int minDelta;
  final int maxDelta;
  double accum = 0;
  bool pushed = false;
}

// =============================================================================
// Widget
// =============================================================================

class TimelineFilmstrip {
  const TimelineFilmstrip({
    required this.image,
    required this.originMs,
    required this.intervalMs,
    required this.frameW,
    required this.frameH,
    required this.cols,
    required this.count,
  });

  final ui.Image image;
  final int originMs;
  final int intervalMs;
  final int frameW;
  final int frameH;
  final int cols;
  final int count;
}

class ClipTimeline extends StatefulWidget {
  const ClipTimeline({
    super.key,
    required this.clip,
    required this.currentPlaybackMs,
    required this.onSeek,
    required this.onTrim,
    this.videoController,
    this.playbackListenable,
    this.showTracks = true,
    this.existingClips = const [],
    this.onTrackTap,
    this.onAngleTap,
    this.onAnglesChanged,
    this.onFlashBlurChanged,
    this.onFlashBlurTap,
    this.onEditSpecChanged,
    this.onTrimDragStart,
    this.sourceDurationMs,
    this.controller,
    this.fitHeight = false,
    this.filmstrip,
  });

  final ClipTimelineController? controller;
  final TimelineFilmstrip? filmstrip;

  /// Tinggi track mengikuti tinggi yang tersedia (butuh parent dengan tinggi terbatas).
  final bool fitHeight;
  final Clip clip;
  final int currentPlaybackMs;
  final ValueChanged<int> onSeek;
  final Future<void> Function(int startMs, int endMs) onTrim;
  final VoidCallback? onTrimDragStart;
  final int? sourceDurationMs;
  final VideoPlayerController? videoController;

  /// Playhead eksternal (mis. Preview Bake) — jarum ikut tanpa rebuild penuh.
  /// Saat [videoController] sedang play (Live), listener ini diabaikan.
  final ValueListenable<int>? playbackListenable;
  final bool showTracks;
  final List<Clip> existingClips;

  /// 0: Format, 1: Audio, 2: Text, 3: Effects, 5: Captions
  final ValueChanged<int>? onTrackTap;

  /// Penanda segmen angle di track video diklik.
  final ValueChanged<ClipAngle>? onAngleTap;

  /// Grid/Angle digeser/dipanjangkan/dihapus di timeline.
  /// [live]=true saat drag; false saat lepas/hapus (commit).
  /// [suppressSplitRanges] = rentang absolut (ms) yang dihapus agar Grid AI tidak muncul lagi.
  final void Function(
    List<ClipAngle> angles, {
    required bool live,
    List<(int, int)> suppressSplitRanges,
  })? onAnglesChanged;

  /// Flash blur diubah di timeline (aktifkan saran / hapus momen).
  /// Argumen = `motion_spec` lengkap setelah patch.
  final ValueChanged<Map<String, dynamic>>? onFlashBlurChanged;

  /// Klik penanda Flash → buka dialog ganti jenis (at_ms relatif klip).
  final ValueChanged<int>? onFlashBlurTap;

  final ValueChanged<Map<String, dynamic>>? onEditSpecChanged;

  @override
  State<ClipTimeline> createState() => _ClipTimelineState();
}

class _ClipTimelineState extends State<ClipTimeline>
    with SingleTickerProviderStateMixin {
  // --- konstanta layout ---
  static const double _pad = 24.0;
  static const double _rulerH = 26.0;
  static const double _minPps = 6.0;
  static const double _maxPps = 320.0;
  static const double _snapPx = 8.0;
  static const int _minDur = 500;
  static const int _gapTolMs = 140;
  static const double _edgeZone = 48.0;
  /// Posisi playhead (fraksi lebar viewport) saat auto-follow ala CapCut.
  static const double _followAnchor = 0.4;
  static const List<double> _trackScales = [0.75, 1.0, 1.4];

  List<_Track> get _visibleTracks =>
      widget.showTracks ? _Track.values : const [_Track.video];

  double get _trackGap => 6.0 * _trackScale;
  static double _baseHeightOf(_Track t) => t == _Track.video ? 48.0 : 34.0;
  double _heightOf(_Track t) => _baseHeightOf(t) * _trackScale;
  double _topOf(_Track t) {
    var y = _rulerH + 4;
    for (final tr in _visibleTracks) {
      if (tr == t) return y;
      y += _heightOf(tr) + _trackGap;
    }
    return y;
  }

  double get _contentH {
    final last = _visibleTracks.last;
    return _topOf(last) + _heightOf(last) + 10;
  }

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

  /// Seleksi tambahan (Ctrl/Shift+klik, Ctrl+A); [_selectedId] tetap segmen utama.
  final Set<String> _multi = {};

  /// Segmen hasil Ctrl+C / Ctrl+X; statis agar tetap ada saat pindah klip.
  static List<(_Track, _Seg)> _clipboard = const [];

  bool _scrubbing = false;
  bool _dragging = false;

  /// Preview lokal saat seret marker Grid/Angle (agar 60fps tanpa menunggu parent).
  List<ClipAngle>? _anglePreview;
  String? _angleDragId;
  String? _selectedAngleId;
  /// Flash AI / Flash aktif yang dipilih (at_ms relatif klip).
  int? _selectedFlashAtMs;
  _DragMode? _angleDragMode;
  int _angleDragOrigStart = 0;
  int _angleDragOrigEnd = 0;
  double _angleDragAccum = 0;
  bool _angleDragMoved = false;
  bool _committing = false;
  int _ignoreTickUntil = 0;
  int _lastSeekEmit = 0;
  int _idSeq = 0;
  Timer? _commitTimer;
  /// Throttle sync ke parent saat geser slider media (hindari rebuild Live Edit tiap tick).
  Timer? _effectEditTimer;
  Timer? _mediaSyncTimer;
  _Drag? _drag;

  bool _audioMuted = false;
  bool _textVisible = true;
  bool _effectEnabled = true;
  bool _captionVisible = true;
  bool _mediaEnabled = true;

  // --- playback halus (interpolasi antar laporan posisi video_player) ---
  late final Ticker _ticker;
  int _anchorPos = 0;
  final Stopwatch _sinceAnchor = Stopwatch();

  // --- preferensi pengguna ---
  bool _snapOn = true;
  bool _effectEditing = false;
  bool _followOn = true;
  double _trackScale = 1.0;

  // --- interaksi ---
  bool _pointerDown = false;
  int _userScrollUntil = 0;
  Timer? _edgeTimer;
  double _edgeVelocity = 0;
  _Track? _dragTrack;
  _DragMode? _dragMode;
  final Map<int, Offset> _touches = {};
  double? _pinchStartDist;
  double _pinchStartPps = 0;

  // ---------------------------------------------------------------------------
  // Getter dasar
  // ---------------------------------------------------------------------------

  int get _srcDur {
    final c = widget.videoController;
    final playerDur = (c != null && c.value.isInitialized)
        ? c.value.duration.inMilliseconds
        : 0;
    return math.max(playerDur, widget.sourceDurationMs ?? 0);
  }

  int get _totalMs {
    final s = _srcDur;
    var mediaMax = 0;
    for (final seg in _segs[_Track.media] ?? const <_Seg>[]) {
      mediaMax = math.max(mediaMax, seg.end);
    }
    final base = s > 0
        ? math.max(s, widget.clip.endMs)
        : widget.clip.endMs + 5000;
    // Close footage duduk setelah OUT — perlu ruang timeline di kanan klip.
    return math.max(base, mediaMax);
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

  /// True bila hook AI/manual sudah ada (bukan placeholder generik).
  bool get _hasRealHook {
    final h = widget.clip.hookHeadline?.trim() ?? '';
    if (h.isEmpty) return false;
    const generic = {
      'WAJIB LIHAT!',
      'WAJIB LIHAT',
      'JANGAN SKIP!',
      'JANGAN SKIP',
      'WAJIB NONTON!',
      'WAJIB NONTON',
      'JANGAN SKIP INI!',
      'HOOK HEADLINE',
      'MUST WATCH',
      "DON'T SKIP",
    };
    return !generic.contains(h.toUpperCase());
  }

  /// Judul bermakna dipakai sebagai label Hook bila headline kosong.
  String get _hookDisplayName {
    if (_hasRealHook) return _hookLabel;
    final t = widget.clip.title?.trim() ?? '';
    if (t.isNotEmpty) return t;
    return 'Hook depan';
  }

  /// Blok Hook mandiri di depan IN — mirror Close di belakang OUT.
  /// Hanya Hook yang benar-benar digenerate/aktif (bukan headline kosong,
  /// bukan timeline_only, bukan sisa segmen lokal).
  bool get _shouldShowHookBlock {
    final spec = widget.clip.editSpec ?? {};
    final hf = spec['hook_footage'];
    if (hf is Map &&
        hf['enabled'] == true &&
        ((hf['file'] as String?)?.trim().isNotEmpty ?? false)) {
      return true;
    }
    final co = spec['cold_open'];
    if (co is Map &&
        co['enabled'] == true &&
        co['timeline_only'] != true) {
      final a = (co['start_ms'] as num?)?.toInt() ?? 0;
      final b = (co['end_ms'] as num?)?.toInt() ?? 0;
      return b > a;
    }
    return false;
  }

  ClipAngle? get _hookAngle => _anglesDisplayed()
      .where((a) => a.id.startsWith('angle_hook_'))
      .firstOrNull;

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
        _Track.media => 'B-roll',
        _Track.audio => 'SFX / BGM',
        _Track.text => 'Teks Hook Baru',
        _Track.effect => 'Efek',
        _Track.caption => _captionLabel,
      };

  // ---------------------------------------------------------------------------
  // Lifecycle
  // ---------------------------------------------------------------------------

  final ValueNotifier<int> _dragTick = ValueNotifier<int>(0);
  final ValueNotifier<int> _scrollBucket = ValueNotifier<int>(0);
  final Set<_Track> _lockedTracks = {};
  String? _lastTapSegId;
  int _lastTapEpochMs = 0;
  int _lastAngleEmitMs = 0;

  // Cross-clip LRU cache filmstrip (maks 10 klip) agar pindah klip A <-> B instan tanpa HTTP reload.
  static final Map<String, TimelineFilmstrip> _filmstripCache = {};
  static const int _maxFilmstripCache = 10;

  TimelineFilmstrip? _ownedFilmstrip;
  String? _filmstripClipId;

  TimelineFilmstrip? get _activeFilmstrip => widget.filmstrip ?? _ownedFilmstrip;

  void _onScrollForCulling() {
    if (!_scroll.hasClients || _viewportW <= 0) return;
    final bucket = (_scroll.offset / (_viewportW * 0.45)).floor();
    if (bucket != _scrollBucket.value) {
      _scrollBucket.value = bucket;
    }
  }

  Future<void> _loadFilmstripForClip(String clipId) async {
    if (widget.filmstrip != null) return;
    if (_filmstripClipId == clipId && _ownedFilmstrip != null) return;
    _filmstripClipId = clipId;
    final cached = _filmstripCache.remove(clipId);
    if (cached != null) {
      // Touch LRU order & pakai langsung tanpa re-download/re-decode.
      _filmstripCache[clipId] = cached;
      if (mounted) setState(() => _ownedFilmstrip = cached);
      return;
    }
    try {
      final dio = ProviderScope.containerOf(context, listen: false).read(dioProvider);
      final resp = await dio.get<Map<String, dynamic>>('/clips/$clipId/filmstrip');
      final data = resp.data;
      if (!mounted || data == null || _filmstripClipId != clipId) return;
      final relUrl = data['url'] as String?;
      if (relUrl == null || relUrl.isEmpty) return;
      final mediaHost = dio.options.baseUrl.replaceAll(RegExp(r'/api/v1/?$'), '');
      final fullUrl = relUrl.startsWith('http') ? relUrl : '$mediaHost$relUrl';
      final imgResp = await dio.get<List<int>>(
        fullUrl,
        options: Options(responseType: ResponseType.bytes),
      );
      final bytes = imgResp.data;
      if (!mounted || bytes == null || _filmstripClipId != clipId) return;
      final codec = await ui.instantiateImageCodec(Uint8List.fromList(bytes));
      final frame = await codec.getNextFrame();
      codec.dispose();
      if (!mounted || _filmstripClipId != clipId) {
        frame.image.dispose();
        return;
      }
      final strip = TimelineFilmstrip(
        image: frame.image,
        originMs: (data['origin_ms'] as num?)?.toInt() ?? 0,
        intervalMs: math.max(1, (data['interval_ms'] as num?)?.toInt() ?? 1000),
        frameW: math.max(1, (data['frame_w'] as num?)?.toInt() ?? 128),
        frameH: math.max(1, (data['frame_h'] as num?)?.toInt() ?? 72),
        cols: math.max(1, (data['cols'] as num?)?.toInt() ?? 10),
        count: math.max(0, (data['count'] as num?)?.toInt() ?? 0),
      );
      _filmstripCache[clipId] = strip;
      while (_filmstripCache.length > _maxFilmstripCache) {
        final oldestKey = _filmstripCache.keys.first;
        final evicted = _filmstripCache.remove(oldestKey);
        if (evicted != null && evicted != _ownedFilmstrip) {
          evicted.image.dispose();
        }
      }
      setState(() => _ownedFilmstrip = strip);
    } catch (_) {
      // Fallback ke garis tipis jika filmstrip belum tersedia.
    }
  }

  @override
  void initState() {
    super.initState();
    _syncFlags();
    _loadSegments();
    _playhead.value = _initialPlayhead();
    _ticker = createTicker(_onFrame);
    widget.controller?._state = this;
    widget.videoController?.addListener(_onTick);
    widget.playbackListenable?.addListener(_onExternalPlayback);
    _scroll.addListener(_onScrollForCulling);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) {
        _jumpTo(_xOf(_playhead.value) - _viewportW * 0.25);
        _loadFilmstripForClip(widget.clip.id);
      }
    });
  }

  /// Awal timeline: Hook di depan IN bila Hook aktif (mirror Close di belakang OUT).
  int get _timelineIntroStartMs {
    if (!_shouldShowHookBlock) return widget.clip.startMs;
    final hook = (_segs[_Track.media] ?? const <_Seg>[])
        .where(_isHookFootageSeg)
        .firstOrNull;
    if (hook != null && hook.start < widget.clip.startMs) return hook.start;
    return widget.clip.startMs;
  }

  int _initialPlayhead() {
    final p = widget.currentPlaybackMs;
    final intro = _timelineIntroStartMs;
    final close = (_segs[_Track.media] ?? const <_Seg>[])
        .where(_isCloseFootageSeg)
        .firstOrNull;
    final outroEnd = close?.end ?? widget.clip.endMs;
    if (p >= intro && p <= outroEnd) return p;
    return intro;
  }

  @override
  void dispose() {
    _commitTimer?.cancel();
    _mediaSyncTimer?.cancel();
    _effectEditTimer?.cancel();
    _edgeTimer?.cancel();
    _ticker.dispose();
    if (widget.controller?._state == this) widget.controller?._state = null;
    widget.videoController?.removeListener(_onTick);
    widget.playbackListenable?.removeListener(_onExternalPlayback);
    _scroll.removeListener(_onScrollForCulling);
    _scroll.dispose();
    _focus.dispose();
    _playhead.dispose();
    _snapGuide.dispose();
    _dragTick.dispose();
    _scrollBucket.dispose();
    _ownedFilmstrip = null;
    super.dispose();
  }

  @override
  void didUpdateWidget(covariant ClipTimeline old) {
    super.didUpdateWidget(old);

    if (old.controller != widget.controller) {
      if (old.controller?._state == this) old.controller?._state = null;
      widget.controller?._state = this;
    }

    if (old.videoController != widget.videoController) {
      old.videoController?.removeListener(_onTick);
      widget.videoController?.addListener(_onTick);
    }
    if (old.playbackListenable != widget.playbackListenable) {
      old.playbackListenable?.removeListener(_onExternalPlayback);
      widget.playbackListenable?.addListener(_onExternalPlayback);
    }

    if (old.clip.id != widget.clip.id) {
      _undoStack.clear();
      _redoStack.clear();
      _ownedFilmstrip = null;
      _filmstripClipId = null;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) _loadFilmstripForClip(widget.clip.id);
      });
      _commitTimer?.cancel();
      _anglePreview = null;
      _angleDragId = null;
      _angleDragMode = null;
      _syncFlags();
      _loadSegments();
      _playhead.value = _initialPlayhead();
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) _jumpTo(_xOf(_playhead.value) - _viewportW * 0.25);
      });
      return;
    }

    // Reframe dari luar (Angle panel) — jangan timpa saat sedang seret Grid di timeline.
    if (_angleDragId == null) {
      final oldFp = ClipAngle.fromEditSpec(old.clip.editSpec)
          .map((a) => '${a.id}:${a.startMs}:${a.endMs}')
          .join('|');
      final newFp = ClipAngle.fromEditSpec(widget.clip.editSpec)
          .map((a) => '${a.id}:${a.startMs}:${a.endMs}')
          .join('|');
      if (oldFp != newFp) _anglePreview = null;
    }

    // Reset / sync eksternal: edit_spec timeline berubah dari luar (bukan commit lokal).
    // Abaikan echo dari [_emitSync] agar SFX/media yang baru ditambah tidak di-reload
    // ulang di frame yang sama (bisa tampak "tidak muncul").
    final fpChanged = _timelineEditFingerprint(old.clip) !=
        _timelineEditFingerprint(widget.clip);
    // Perbaikan desync: lokal kosong media tapi edit_spec punya slot/media
    // (fingerprint sama karena wipe lokal tidak mengubah widget.clip).
    final incomingMediaCount = () {
      final tl = widget.clip.editSpec?['timeline_segments'];
      if (tl is! Map) return 0;
      final v = tl['media'];
      return v is List ? v.length : 0;
    }();
    final localMediaEmpty = (_segs[_Track.media]?.isEmpty ?? true);
    final mediaDesync = localMediaEmpty && incomingMediaCount > 0;
    if (!_syncingOut &&
        !_dragging &&
        !_committing &&
        _commitTimer?.isActive != true &&
        _mediaSyncTimer?.isActive != true &&
        (fpChanged || mediaDesync)) {
      // Jangan timpa lokal yang lebih kaya (media/SFX) dengan echo provider kosong.
      if (!mediaDesync && _incomingTimelineWeakerThanLocal(widget.clip)) {
        return;
      }
      _undoStack.clear();
      _redoStack.clear();
      _syncFlags();
      _loadSegments();
      setState(() {});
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

    // Headline berubah → update label track teks saja.
    // Blok Media Hook hanya bila Hook benar-benar aktif (mirror Close).
    final oldHook = old.clip.hookHeadline?.trim() ?? '';
    final newHook = widget.clip.hookHeadline?.trim() ?? '';
    if (oldHook != newHook && newHook.isNotEmpty) {
      final texts = _segs[_Track.text];
      if (texts != null && texts.isNotEmpty) {
        texts.first.label = newHook;
      } else if (_textVisible) {
        _segs[_Track.text] = [
          _Seg(
            id: _newId('text'),
            label: newHook,
            start: widget.clip.startMs,
            end: widget.clip.endMs,
          ),
        ];
      }
      if (_shouldShowHookBlock) {
        _ensureBrandOverlaysFromEditSpec();
      } else {
        (_segs[_Track.media] ?? []).removeWhere(_isHookFootageSeg);
      }
      if (mounted) setState(() {});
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
    _effectEnabled = spec['effects_enabled'] as bool? ?? true;
    _captionVisible = spec['show_captions'] as bool? ?? true;
    _mediaEnabled = spec['media_enabled'] as bool? ?? true;
  }

  /// Sidik jari ringkas agar reset/edit eksternal memicu reload segmen.
  static String _timelineEditFingerprint(Clip clip) {
    final spec = clip.editSpec;
    if (spec == null || spec.isEmpty) {
      return 'empty|m:${clip.hasMotionPlan}';
    }
    final tl = spec['timeline_segments'];
    if (tl is! Map) {
      return 'notl|m:${clip.hasMotionPlan}|e:${spec['effects_enabled']}|me:${spec['media_enabled']}';
    }
    int count(String k) {
      final v = tl[k];
      return v is List ? v.length : 0;
    }
    final emb = spec['watermark_embed'];
    final wmKey = emb is Map
        ? '${emb['file']}|${emb['start_ms']}|${emb['end_ms']}|'
            '${emb['x']}|${emb['y']}|${emb['scale']}|${spec['watermark']}'
        : '${spec['watermark']}';
    final cf = spec['close_footage'];
    final cfKey = cf is Map
        ? '${cf['enabled']}|${cf['file']}|${cf['duration_ms']}'
        : '$cf';
    final hf = spec['hook_footage'];
    final hfKey = hf is Map
        ? '${hf['enabled']}|${hf['file']}|${hf['duration_ms']}'
        : '$hf';
    final co = spec['cold_open'];
    final coKey = co is Map
        ? '${co['enabled']}|${co['start_ms']}|${co['end_ms']}'
        : '$co';
    final hookHead = clip.hookHeadline?.trim() ?? '';
    return 'v${count('video')}|m${count('media')}|a${count('audio')}|'
        't${count('text')}|e${count('effect')}|c${count('caption')}|'
        'en:${spec['effects_enabled']}|me:${spec['media_enabled']}|'
        'mot:${clip.hasMotionPlan}|wm:$wmKey|cf:$cfKey|hf:$hfKey|co:$coKey|'
        'hh:$hookHead';
  }

  static bool _isWatermarkSeg(_Seg s) => s.id.startsWith('__wm_');
  static bool _isCloseFootageSeg(_Seg s) => s.id.startsWith('__close_');
  static bool _isHookFootageSeg(_Seg s) => s.id.startsWith('__hook_');

  /// Pastikan watermark / close / hook footage dari edit_spec muncul sebagai segmen track Media.
  void _ensureBrandOverlaysFromEditSpec() {
    final spec = widget.clip.editSpec ?? {};
    final media = _segs[_Track.media]!;
    final clipStart = widget.clip.startMs;
    final clipEnd = math.max(widget.clip.endMs, clipStart + _minDur * 2);
    final clipDur = (clipEnd - clipStart).clamp(1, 1 << 30);

    final emb = spec['watermark_embed'];
    final wmType = (spec['watermark_type'] as String? ?? '').toLowerCase();
    final wmOn = spec['watermark'] != false;
    final isImageWm =
        wmType.contains('image') || wmType.contains('logo');
    final embFile = emb is Map ? (emb['file'] as String?)?.trim() ?? '' : '';
    if (wmOn && isImageWm && emb is Map && embFile.isNotEmpty) {
      final file = embFile;
      final startRel =
          ((emb['start_ms'] as num?)?.toInt() ?? 0).clamp(0, clipDur);
      final endRel = ((emb['end_ms'] as num?)?.toInt() ?? clipDur)
          .clamp(startRel + 100, clipDur);
      final startAbs = clipStart + startRel;
      final endAbs = clipStart + endRel;
      final labelRaw = (emb['label'] as String?)?.trim();
      final label = 'WM · ${labelRaw?.isNotEmpty == true ? labelRaw : file}';
      final data = <String, dynamic>{
        'file': file,
        'kind': 'image',
        'mode': 'sticker',
        'look': 'none',
        'transition': 'none',
        'x': (emb['x'] as num?)?.toDouble() ?? 0.5,
        'y': (emb['y'] as num?)?.toDouble() ?? 0.5,
        'scale': (emb['scale'] as num?)?.toDouble() ?? 1.0,
        'blend': 'alpha',
        'opacity': 1.0,
        'lock_aspect': true,
        'brand': 'watermark',
        if (emb['url'] != null) 'url': emb['url'],
        if (emb['url'] != null) 'thumb_url': emb['url'],
      };
      final idx = media.indexWhere(_isWatermarkSeg);
      if (idx >= 0) {
        final s = media[idx];
        s
          ..start = startAbs
          ..end = endAbs
          ..label = label;
        s.data
          ..clear()
          ..addAll(data);
      } else {
        media.add(
          _Seg(
            id: '__wm_embed',
            label: label,
            start: startAbs,
            end: endAbs,
            data: data,
          ),
        );
      }
    } else {
      media.removeWhere(_isWatermarkSeg);
    }

    final cf = spec['close_footage'];
    if (cf is Map && cf['enabled'] == true) {
      final file = (cf['file'] as String?)?.trim() ?? '';
      if (file.isNotEmpty) {
        // Setelah OUT klip — tidak menimpa detik terakhir isi video.
        final durMs =
            ((cf['duration_ms'] as num?)?.toInt() ?? 5000).clamp(500, 120000);
        final startAbs = clipEnd;
        final endAbs = clipEnd + durMs;
        final labelRaw = (cf['label'] as String?)?.trim();
        final label =
            'Close · ${labelRaw?.isNotEmpty == true ? labelRaw : file}';
        final data = <String, dynamic>{
          'file': file,
          'kind': 'video',
          'mode': 'full',
          'look': 'none',
          'transition': 'fade',
          'bg': 'black',
          'src_in_ms': 0,
          'x': 0.5,
          'y': 0.5,
          'scale': 1.0,
          'brand': 'close_footage',
        };
        final idx = media.indexWhere(_isCloseFootageSeg);
        if (idx >= 0) {
          final s = media[idx];
          s
            ..start = startAbs
            ..end = endAbs
            ..label = label;
          s.data
            ..clear()
            ..addAll(data);
        } else {
          media.add(
            _Seg(
              id: '__close_footage',
              label: label,
              start: startAbs,
              end: endAbs,
              data: data,
            ),
          );
        }
      }
    } else {
      media.removeWhere(_isCloseFootageSeg);
    }

    // Hook footage di depan IN (mirror Close di belakang OUT).
    _ensureHookFootageSeg(media, clipStart, clipEnd);
  }

  /// Blok Hook di track Media — mandiri seperti Close:
  /// duduk SEBELUM IN, bebas diatur, bake prepend saat enabled.
  void _ensureHookFootageSeg(
    List<_Seg> media,
    int clipStart,
    int clipEnd,
  ) {
    final spec = widget.clip.editSpec ?? {};
    final hf = spec['hook_footage'];
    final co = spec['cold_open'];

    String? file;
    String label;
    int durMs;
    final data = <String, dynamic>{
      'kind': 'video',
      'mode': 'full',
      'look': 'none',
      'transition': 'flash_blur',
      'bg': 'black',
      'src_in_ms': 0,
      'x': 0.5,
      'y': 0.5,
      'scale': 1.0,
      'brand': 'hook_footage',
    };
    if (hf is Map &&
        hf['enabled'] == true &&
        ((hf['file'] as String?)?.trim().isNotEmpty ?? false)) {
      file = (hf['file'] as String).trim();
      durMs = ((hf['duration_ms'] as num?)?.toInt() ?? 3000).clamp(500, 12000);
      final labelRaw = (hf['label'] as String?)?.trim();
      label = labelRaw?.isNotEmpty == true ? labelRaw! : file;
      data
        ..['file'] = file
        ..['src_in_ms'] = 0;
      final url = hf['url'] as String?;
      if (url != null) {
        data['url'] = url;
        data['thumb_url'] = hf['thumb_url'] ?? url;
      }
    } else if (co is Map &&
        co['enabled'] == true &&
        co['timeline_only'] != true) {
      // Cold open mandiri: potongan sumber (bisa dari tengah) → blok sebelum IN.
      final srcStart = (co['start_ms'] as num?)?.toInt() ?? clipStart;
      final srcEnd = (co['end_ms'] as num?)?.toInt() ?? (srcStart + 2500);
      if (srcEnd <= srcStart) {
        media.removeWhere(_isHookFootageSeg);
        return;
      }
      durMs = (srcEnd - srcStart).clamp(1500, 4000);
      final text = (co['text'] as String?)?.trim();
      label = text?.isNotEmpty == true ? text! : _hookDisplayName;
      data
        ..['cold_open'] = true
        ..['timeline_only'] = false
        ..['src_start_ms'] = srcStart
        ..['src_end_ms'] = srcStart + durMs
        ..remove('file');
    } else {
      // Tidak ada Hook digenerate → jangan tampilkan blok pink palsu.
      media.removeWhere(_isHookFootageSeg);
      return;
    }

    final fullLabel = 'Hook · $label';

    if (durMs < 500) {
      media.removeWhere(_isHookFootageSeg);
      return;
    }

    // Mirror Close: Hook SEBELUM IN (Close SETELAH OUT).
    final endAbs = clipStart;
    final startAbs = math.max(0, clipStart - durMs);
    // Jangan timpa src_* cold_open — itu rentang sumber yang di-prepend bake.
    final idx = media.indexWhere(_isHookFootageSeg);
    if (idx >= 0) {
      final s = media[idx];
      s
        ..start = startAbs
        ..end = endAbs
        ..label = fullLabel;
      s.data
        ..clear()
        ..addAll(data);
    } else {
      media.add(
        _Seg(
          id: '__hook_footage',
          label: fullLabel,
          start: startAbs,
          end: endAbs,
          data: Map<String, dynamic>.from(data),
        ),
      );
    }
    if (!_mediaEnabled) _mediaEnabled = true;
  }

  /// True bila [clip] masuk punya lebih sedikit media/audio terisi daripada state lokal
  /// (biasanya echo autosave / invalidate provider) — jangan hapus kerja pengguna.
  bool _incomingTimelineWeakerThanLocal(Clip clip) {
    final tl = clip.editSpec?['timeline_segments'];
    int incomingCount(String k) {
      if (tl is! Map) return 0;
      final v = tl[k];
      return v is List ? v.length : 0;
    }
    int filledIncomingMedia() {
      if (tl is! Map) return 0;
      final v = tl['media'];
      if (v is! List) return 0;
      return v.whereType<Map>().where((m) {
        final f = m['file']?.toString() ?? '';
        return f.isNotEmpty;
      }).length;
    }
    final localMedia = _segs[_Track.media] ?? const <_Seg>[];
    final localFilled =
        localMedia.where((s) => (s.data['file'] as String? ?? '').isNotEmpty).length;
    final localAudio = _segs[_Track.audio]?.length ?? 0;

    // Watermark dilepas/diganti di parent: wajib reload, jangan anggap lokal “lebih kaya”.
    final localWm = localMedia.any(_isWatermarkSeg);
    String? incomingWmFile() {
      if (tl is! Map) return null;
      final v = tl['media'];
      if (v is! List) return null;
      for (final m in v.whereType<Map>()) {
        final id = m['id']?.toString() ?? '';
        if (!id.startsWith('__wm_')) continue;
        final f = m['file']?.toString() ?? '';
        if (f.isNotEmpty) return f;
      }
      return null;
    }
    final inWmFile = incomingWmFile();
    if (localWm && inWmFile == null) return false;
    if (localWm && inWmFile != null) {
      final localFile = localMedia
          .where(_isWatermarkSeg)
          .map((s) => s.data['file']?.toString() ?? '')
          .firstWhere((f) => f.isNotEmpty, orElse: () => '');
      if (localFile.isNotEmpty && localFile != inWmFile) return false;
    }
    // Parent clear watermark_embed / watermark:false → paksa reload meski count sama.
    final emb = clip.editSpec?['watermark_embed'];
    final embFile = emb is Map ? (emb['file']?.toString() ?? '') : '';
    final wmFlag = clip.editSpec?['watermark'];
    if (localWm && (wmFlag == false || (emb is Map && embFile.isEmpty))) {
      return false;
    }

    final localClose = localMedia.any(_isCloseFootageSeg);
    bool incomingClose() {
      if (tl is! Map) return false;
      final v = tl['media'];
      if (v is! List) return false;
      return v.whereType<Map>().any((m) {
        final id = m['id']?.toString() ?? '';
        return id.startsWith('__close_');
      });
    }
    if (localClose && !incomingClose()) return false;

    final localHook = localMedia.any(_isHookFootageSeg);
    bool incomingHookSeg() {
      if (tl is! Map) return false;
      final v = tl['media'];
      if (v is! List) return false;
      return v.whereType<Map>().any((m) {
        final id = m['id']?.toString() ?? '';
        return id.startsWith('__hook_');
      });
    }
    bool incomingHookEnabled() {
      final hf = clip.editSpec?['hook_footage'];
      if (hf is Map &&
          hf['enabled'] == true &&
          ((hf['file'] as String?)?.trim().isNotEmpty ?? false)) {
        return true;
      }
      final co = clip.editSpec?['cold_open'];
      if (co is Map &&
          co['enabled'] == true &&
          co['timeline_only'] != true) {
        final a = (co['start_ms'] as num?)?.toInt() ?? 0;
        final b = (co['end_ms'] as num?)?.toInt() ?? 0;
        return b > a;
      }
      return false;
    }
    // Mirror Close: Hook mati di edit_spec → paksa reload agar blok pink lokal hilang.
    if (localHook && !incomingHookEnabled()) return false;
    // Hook aktif tapi segmen belum ke parent → jangan reload yang menghapus.
    if (localHook && incomingHookEnabled() && !incomingHookSeg()) return true;

    if (localFilled > filledIncomingMedia()) return true;
    if (localMedia.length > incomingCount('media') && localMedia.isNotEmpty) {
      return true;
    }
    // Audio master selalu ada; bandingkan SFX ekstra (>1).
    if (localAudio > incomingCount('audio') && localAudio > 1) return true;
    return false;
  }

  void _reloadFromClip() {
    if (!mounted) return;
    _undoStack.clear();
    _redoStack.clear();
    _commitTimer?.cancel();
    _syncFlags();
    _loadSegments();
    setState(() {});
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
      // Segmen efek otomatis versi lama (tanpa preset) tidak diterapkan lagi
      _segs[_Track.effect]!.removeWhere((s) => s.data['filter'] is! String);
      // Video/audio master wajib ada — JANGAN _loadDefaults() di sini:
      // itu menghapus slot media/SFX yang sudah ada di edit_spec.
      final s = widget.clip.startMs;
      final e = math.max(widget.clip.endMs, s + _minDur * 2);
      if (_segs[_Track.video]!.isEmpty) {
        _segs[_Track.video] = [
          _Seg(id: _newId('video'), label: _clipTitle, start: s, end: e),
        ];
      }
      if (_segs[_Track.audio]!.isEmpty) {
        _segs[_Track.audio] = [
          _Seg(id: _newId('audio'), label: 'Audio Master', start: s, end: e),
        ];
      }
      _ensureBrandOverlaysFromEditSpec();
      _sortAll();
      _selectedId = _segs[_Track.video]!.first.id;
      return;
    }
    _loadDefaults();
    _ensureBrandOverlaysFromEditSpec();
    _sortAll();
  }

  void _loadDefaults() {
    final s = widget.clip.startMs;
    final e = math.max(widget.clip.endMs, s + _minDur * 2);
    _Seg mk(String p, String label) =>
        _Seg(id: '${p}_0', label: label, start: s, end: e);

    _segs[_Track.video] = [mk('video', _clipTitle)];
    _segs[_Track.audio] = [mk('audio', 'Audio Master')];
    _segs[_Track.text] = _textVisible ? [mk('text', _hookLabel)] : [];
    // Efek tidak pernah otomatis: ditambahkan sendiri oleh pengguna
    _segs[_Track.effect] = [];
    _segs[_Track.media] = [];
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

  bool _isSel(String id) => id == _selectedId || _multi.contains(id);

  /// Semua segmen terpilih (utama + tambahan).
  List<_Hit> _selectedHits() => [
        for (final t in _Track.values)
          for (final s in _segs[t]!)
            if (_isSel(s.id)) _Hit(t, s),
      ];

  void _selectOnly(String? id) {
    _multi.clear();
    _selectedId = id;
    if (id != null) {
      _selectedAngleId = null; // media vs Grid: satu fokus Hapus
      _selectedFlashAtMs = null;
    }
  }

  /// Ctrl/Shift+klik: tambah atau lepas [id] dari seleksi.
  void _toggleSel(String id) {
    setState(() {
      if (_isSel(id)) {
        if (id == _selectedId) {
          _selectedId = _multi.isEmpty ? null : _multi.first;
          _multi.remove(_selectedId);
        } else {
          _multi.remove(id);
        }
      } else {
        if (_selectedId != null) _multi.add(_selectedId!);
        _selectedId = id;
      }
    });
  }

  void _selectAll() {
    setState(() {
      _multi
        ..clear()
        ..addAll([
          for (final t in _visibleTracks)
            for (final s in _segs[t]!) s.id,
        ]);
      _selectedId ??= _multi.isEmpty ? null : _multi.first;
      _multi.remove(_selectedId);
    });
  }

  /// Total durasi yang benar-benar diputar/diexport (celah antar segmen video dilewati).
  int get _keptMs {
    final v = [..._segs[_Track.video]!]..sort((a, b) => a.start.compareTo(b.start));
    var total = 0;
    var end = -1;
    for (final s in v) {
      final from = math.max(s.start, end);
      if (s.end > from) total += s.end - from;
      end = math.max(end, s.end);
    }
    return total;
  }

  /// Celah antar segmen video (bagian yang dibuang): (segmen kiri, segmen kanan).
  List<(_Seg, _Seg)> get _videoGaps {
    final v = [..._segs[_Track.video]!]..sort((a, b) => a.start.compareTo(b.start));
    return [
      for (var i = 0; i + 1 < v.length; i++)
        if (v[i + 1].start - v[i].end > _gapTolMs) (v[i], v[i + 1]),
    ];
  }

  /// Ripple: overlay (media/teks/efek) yang hanya berada di bagian video yang dibuang
  /// tidak akan pernah tampil, jadi ikut dihapus.
  void _dropOrphanOverlays(List<(int, int)> removed) {
    final video = _segs[_Track.video]!;
    if (removed.isEmpty || video.isEmpty) return;
    bool overlaps(int s, int e, int a, int b) => s < b && e > a;
    for (final t in const [_Track.media, _Track.text, _Track.effect]) {
      _segs[t]!.removeWhere((o) {
        // Hook/Close/WM duduk di luar IN–OUT — jangan ikut dibuang.
        if (t == _Track.media &&
            (_isHookFootageSeg(o) ||
                _isCloseFootageSeg(o) ||
                _isWatermarkSeg(o))) {
          return false;
        }
        return removed.any((r) => overlaps(o.start, o.end, r.$1, r.$2)) &&
            !video.any((v) => overlaps(o.start, o.end, v.start, v.end));
      });
    }
  }

  bool _trackOn(_Track t) => switch (t) {
        _Track.video => true,
        _Track.media => _mediaEnabled,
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
        case _Track.media:
          _mediaEnabled = !_mediaEnabled;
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
    _selectOnly(s.selectedId);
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

  /// True saat [_emitSync] baru mengirim patch ke parent — cegah reload echo.
  bool _syncingOut = false;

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
      // Hanya toggle mata track — jangan `&& segments.isNotEmpty`.
      // Segmen caption kosong sering terjadi (lockup motion pakai transkrip Whisper,
      // bukan blok timeline); kalau digabung, export kehilangan seluruh transcript
      // sementara Preview Motion tetap menampilkannya (with_captions: true).
      'show_captions': _captionVisible,
      // Hanya mute track Audio yang men-zero volume — jangan senyapkan dialog
      // hanya karena belum ada segmen SFX.
      'volume': _audioMuted ? 0.0 : 1.0,
    };
    if (texts.isNotEmpty) patch['hook_headline'] = texts.first.label;
    patch['effects_enabled'] = _effectEnabled;
    patch['media_enabled'] = _mediaEnabled;
    // Filter global lama dinonaktifkan: efek hanya dari segmen track Efek
    patch['filter'] = 'Normal';
    // Durasi Hook / Close dari segmen brand → edit_spec.
    // Tanpa Hook aktif: buang segmen pink palsu agar tidak ikut tersimpan.
    final mediaList = _segs[_Track.media] ?? <_Seg>[];
    if (!_shouldShowHookBlock) {
      mediaList.removeWhere(_isHookFootageSeg);
      final tlMap = patch['timeline_segments'];
      if (tlMap is Map) {
        final raw = tlMap['media'];
        if (raw is List) {
          tlMap['media'] = raw.where((e) {
            if (e is! Map) return true;
            final id = e['id']?.toString() ?? '';
            return !id.startsWith('__hook_');
          }).toList();
        }
      }
    }
    final mediaSegs = mediaList;
    final hookSeg = mediaSegs.where(_isHookFootageSeg).firstOrNull;
    if (hookSeg != null && _shouldShowHookBlock) {
      final file = (hookSeg.data['file'] as String?)?.trim() ?? '';
      if (file.isNotEmpty) {
        patch['hook_footage'] = {
          'enabled': true,
          'file': file,
          if (hookSeg.data['label'] != null) 'label': hookSeg.data['label'],
          'duration_ms': hookSeg.dur.clamp(500, 12000),
          if (hookSeg.data['url'] != null) 'url': hookSeg.data['url'],
          if (hookSeg.data['thumb_url'] != null)
            'thumb_url': hookSeg.data['thumb_url'],
        };
      } else {
        // Cold open mandiri (mirror Close) — pertahankan enabled dari edit_spec.
        final srcStart = (hookSeg.data['src_start_ms'] as num?)?.toInt() ??
            widget.clip.startMs;
        final existingCo = widget.clip.editSpec?['cold_open'];
        final enabled = existingCo is Map
            ? existingCo['enabled'] == true &&
                existingCo['timeline_only'] != true
            : hookSeg.data['cold_open'] == true;
        final text = existingCo is Map
            ? (existingCo['text'] as String?) ?? _hookLabel
            : _hookLabel;
        patch['cold_open'] = {
          'enabled': enabled,
          'timeline_only': false,
          'start_ms': srcStart,
          'end_ms': srcStart + hookSeg.dur.clamp(1500, 4000),
          'text': text,
        };
        patch['hook_footage'] = {'enabled': false, 'duration_ms': 0};
      }
    }
    final closeSeg = mediaSegs.where(_isCloseFootageSeg).firstOrNull;
    if (closeSeg != null) {
      final file = (closeSeg.data['file'] as String?)?.trim() ?? '';
      if (file.isNotEmpty) {
        patch['close_footage'] = {
          'enabled': true,
          'file': file,
          'label': closeSeg.label,
          'duration_ms': closeSeg.dur.clamp(500, 120000),
        };
      }
    }
    _syncingOut = true;
    cb(patch);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      _syncingOut = false;
    });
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

  /// Preview Bake / sumber eksternal: gerakkan jarum saat proxy Live tidak play.
  void _onExternalPlayback() {
    if (!mounted || _scrubbing || _dragging) return;
    if (DateTime.now().millisecondsSinceEpoch < _ignoreTickUntil) return;
    final c = widget.videoController;
    // Live: jarum dari videoController + ticker — jangan dobel.
    if (c != null && c.value.isInitialized && c.value.isPlaying) return;
    final src = widget.playbackListenable;
    if (src == null) return;
    final ms = src.value;
    final cur = _playhead.value;
    if ((ms - cur).abs() < 12) return;
    _playhead.value = ms;
    _follow(ms, smooth: true);
  }

  void _onTick() {
    final c = widget.videoController;
    if (c == null || !c.value.isInitialized || _scrubbing || _dragging) return;
    if (DateTime.now().millisecondsSinceEpoch < _ignoreTickUntil) return;

    final pos = c.value.position.inMilliseconds;
    final playing = c.value.isPlaying;
    final v = _segs[_Track.video]!;

    // Titik acuan interpolasi: ticker memperkirakan posisi di antara laporan video_player
    _anchorPos = pos;
    _sinceAnchor
      ..reset()
      ..start();
    if (playing && !_ticker.isActive) {
      _ticker.start();
    } else if (!playing && _ticker.isActive) {
      _ticker.stop();
    }

    // Lewati celah antar segmen video & loop di akhir
    if (playing && v.isNotEmpty) {
      final sorted = [...v]..sort((a, b) => a.start.compareTo(b.start));
      final inside =
          sorted.any((s) => pos >= s.start - _gapTolMs && pos < s.end);
      if (!inside) {
        final next = sorted.where((s) => s.start > pos).firstOrNull;
        final target = (next ?? sorted.first).start;
        c.seekTo(Duration(milliseconds: target));
        _ignoreTickUntil = DateTime.now().millisecondsSinceEpoch + 120;
        _anchorPos = target;
        _playhead.value = target;
        _follow(target);
        return;
      }
    }

    if (!playing && (pos - _playhead.value).abs() >= 12) {
      _playhead.value = pos;
    }
  }

  /// Dipanggil tiap frame selama video diputar: playhead bergerak mulus 60fps.
  void _onFrame(Duration _) {
    final c = widget.videoController;
    if (c == null || !c.value.isInitialized || !c.value.isPlaying) return;
    if (_scrubbing || _dragging) return;
    if (DateTime.now().millisecondsSinceEpoch < _ignoreTickUntil) return;

    final speed = c.value.playbackSpeed;
    final est = _anchorPos + (_sinceAnchor.elapsedMilliseconds * speed).round();
    // Jangan mendahului laporan terakhir terlalu jauh (video bisa buffering)
    var ms = math.min(est, _anchorPos + 400);
    final cur = _playhead.value;
    // Koreksi mundur kecil ditahan agar playhead tidak bergetar
    if (ms < cur && cur - ms < 250) ms = cur;
    if (ms != cur) _playhead.value = ms;
    _follow(ms, smooth: true);
  }

  void _seek(int ms, {bool force = false}) {
    final t = _ci(ms, 0, _totalMs);
    _playhead.value = t;
    final now = DateTime.now().millisecondsSinceEpoch;
    _ignoreTickUntil = now + 150;
    if (force || now - _lastSeekEmit >= 66) {
      _lastSeekEmit = now;
      widget.onSeek(t);
    }
  }

  void _jumpTo(double offset) {
    if (!_scroll.hasClients) return;
    _scroll.jumpTo(_cd(offset, 0.0, _scroll.position.maxScrollExtent));
  }

  bool get _userInteracting =>
      _pointerDown || DateTime.now().millisecondsSinceEpoch < _userScrollUntil;

  /// Auto-follow. Mode follow (ala CapCut): playhead terkunci di ~40% layar dan
  /// konten bergulir mulus di bawahnya. Tanpa follow: geser per halaman saat keluar layar.
  void _follow(int ms, {bool smooth = false}) {
    if (!_scroll.hasClients || _userInteracting) return;
    final x = _xOf(ms);
    final vx = x - _scroll.offset;
    if (smooth && _followOn) {
      final anchorX = _viewportW * _followAnchor;
      if (vx > anchorX || vx < 0) _jumpTo(x - anchorX);
      return;
    }
    if (vx < 24 || vx > _viewportW - 48) {
      _jumpTo(x - _viewportW * 0.25);
    }
  }

  /// Zoom dengan titik jangkar tetap di posisi layar yang sama (kursor/pinch/playhead).
  void _zoomTo(double next, {int? anchorMs}) {
    final pps = _cd(next, _minPps, _maxPps);
    if ((pps - _pps).abs() < 0.001) return;
    final anchor = anchorMs ?? _playhead.value;
    final vx = _scroll.hasClients
        ? _xOf(anchor) - _scroll.offset
        : _viewportW / 2;
    setState(() => _pps = pps);
    final target = math.max(0.0, _xOf(anchor) - vx);
    // Koreksi offset sebelum layout berikutnya agar tidak ada frame "loncat"
    if (_scroll.hasClients) _scroll.position.correctPixels(target);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _jumpTo(target);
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

  /// Snap aktif bila diaktifkan di toolbar dan Alt tidak ditahan.
  bool get _snapActive => _snapOn && !HardwareKeyboard.instance.isAltPressed;

  List<int> _collectSnapPoints(Set<String> excludeIds) {
    final pts = <int>[0, _totalMs, _playhead.value];
    for (final l in _segs.values) {
      for (final s in l) {
        if (excludeIds.contains(s.id)) continue;
        pts
          ..add(s.start)
          ..add(s.end);
      }
    }
    // Snap ke batas klip lain di video sumber yang sama.
    for (final c in widget.existingClips) {
      if (c.id == widget.clip.id) continue;
      pts
        ..add(c.startMs)
        ..add(c.endMs);
    }
    // Snap ke batas beat Motion AI bila tersedia.
    final beats = widget.clip.motionSpec?['beats'];
    if (beats is List) {
      final origin = widget.clip.startMs;
      for (final b in beats) {
        if (b is! Map) continue;
        final s = (b['start_s'] as num?)?.toDouble();
        final e = (b['end_s'] as num?)?.toDouble();
        if (s != null) pts.add(origin + (s * 1000).round());
        if (e != null) pts.add(origin + (e * 1000).round());
      }
    }
    return pts;
  }

  int _snapEdge(int v, List<int> pts) {
    if (!_snapActive) {
      _snapGuide.value = null;
      return v;
    }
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
    if (!_snapActive) {
      _snapGuide.value = null;
      return start;
    }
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

  void _dragStart(_Track t, _Seg seg, _DragMode mode) {
    _dragging = true;
    _dragTrack = t;
    _dragMode = mode;
    if (_lockedTracks.contains(t)) return;
    if (t == _Track.video &&
        (mode == _DragMode.left || mode == _DragMode.right)) {
      widget.onTrimDragStart?.call();
    }
    final groupMove = mode == _DragMode.move && _isSel(seg.id) && _multi.isNotEmpty;
    if (groupMove) {
      if (_selectedId != seg.id) {
        _multi
          ..add(_selectedId!)
          ..remove(seg.id);
        _selectedId = seg.id;
      }
    } else {
      _selectOnly(seg.id);
    }
    final c = widget.videoController;
    if (c != null && c.value.isInitialized && c.value.isPlaying) c.pause();

    (int, int) bounds(_Track tr, _Seg s, Set<String> skip) {
      var lo = 0;
      var hi = _totalMs;
      for (final o in _segs[tr]!) {
        if (skip.contains(o.id)) continue;
        if (o.end <= s.start) lo = math.max(lo, o.end);
        if (o.start >= s.end) hi = math.min(hi, o.start);
      }
      return (lo, hi);
    }

    if (groupMove) {
      final hits = _selectedHits();
      final ids = {for (final h in hits) h.seg.id};
      var minD = -_totalMs;
      var maxD = _totalMs;
      for (final h in hits) {
        final (lo, hi) = bounds(h.track, h.seg, ids);
        minD = math.max(minD, lo - h.seg.start);
        maxD = math.min(maxD, hi - h.seg.end);
      }
      _drag = _Drag(
        seg: seg,
        origStart: seg.start,
        origEnd: seg.end,
        lo: 0,
        hi: _totalMs,
        points: _collectSnapPoints(ids),
        group: [for (final h in hits) (h.track, h.seg, h.seg.start, h.seg.end)],
        minDelta: math.min(0, minD),
        maxDelta: math.max(0, maxD),
      );
    } else {
      final (lo, hi) = bounds(t, seg, {seg.id});
      _drag = _Drag(
        seg: seg,
        origStart: seg.start,
        origEnd: seg.end,
        lo: lo,
        hi: hi,
        points: _collectSnapPoints({seg.id}),
      );
    }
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

    // Mutate segment directly and notify only the track layer (zero outer rebuild).
    switch (mode) {
      case _DragMode.move when d.group.isNotEmpty:
        final dur = d.origEnd - d.origStart;
        final s = _snapMove(d.origStart + deltaMs, dur, d.points);
        final delta = _ci(s - d.origStart, d.minDelta, d.maxDelta);
        for (final (_, g, gs, ge) in d.group) {
          g.start = gs + delta;
          g.end = ge + delta;
        }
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
    _dragTick.value++;

    if (t == _Track.video) {
      _seek(mode == _DragMode.right ? seg.end : seg.start);
    }
    _updateEdgeScroll(mode == _DragMode.right ? seg.end : seg.start);
  }

  /// Auto-scroll saat tepi segmen didekatkan ke tepi layar; tetap berjalan walau pointer diam.
  void _updateEdgeScroll(int ms) {
    if (!_scroll.hasClients) return;
    final vx = _xOf(ms) - _scroll.offset;
    if (vx < _edgeZone) {
      _edgeVelocity = -18 * (1 - _cd(vx, 0, _edgeZone) / _edgeZone) - 2;
    } else if (vx > _viewportW - _edgeZone) {
      _edgeVelocity = 18 * (1 - _cd(_viewportW - vx, 0, _edgeZone) / _edgeZone) + 2;
    } else {
      _edgeVelocity = 0;
    }
    if (_edgeVelocity != 0 && _edgeTimer == null) {
      _edgeTimer = Timer.periodic(const Duration(milliseconds: 16), (_) {
        final t = _dragTrack;
        final m = _dragMode;
        if (_drag == null || t == null || m == null || _edgeVelocity == 0 || !_scroll.hasClients) {
          _stopEdgeScroll();
          return;
        }
        final before = _scroll.offset;
        _jumpTo(before + _edgeVelocity);
        final moved = _scroll.offset - before;
        if (moved == 0) {
          _stopEdgeScroll();
          return;
        }
        // Segmen ikut bergeser sejauh konten bergulir
        _dragUpdate(t, moved, m);
      });
    }
  }

  void _stopEdgeScroll() {
    _edgeTimer?.cancel();
    _edgeTimer = null;
    _edgeVelocity = 0;
  }

  /// Snapshot "sebelum drag": pakai nilai awal segmen yang di-drag.
  _Snap _takeSnapWith(_Drag d) {
    final snap = _takeSnap();
    final orig = {
      d.seg.id: (d.origStart, d.origEnd),
      for (final (_, g, gs, ge) in d.group) g.id: (gs, ge),
    };
    for (final l in snap.data.values) {
      for (final s in l) {
        final o = orig[s.id];
        if (o != null) {
          s.start = o.$1;
          s.end = o.$2;
        }
      }
    }
    return snap;
  }

  void _dragEnd(_Track t) {
    final d = _drag;
    _drag = null;
    _dragging = false;
    _dragTrack = null;
    _dragMode = null;
    _stopEdgeScroll();
    _snapGuide.value = null;
    if (d != null && d.pushed) {
      setState(() {});
      _afterChange(
        video: t == _Track.video || d.group.any((g) => g.$1 == _Track.video),
      );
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
    // Track audio hampir selalu punya "Audio Master" full-span — freeSlot selalu
    // gagal. SFX/BGM boleh overlap di playhead (sama seperti [_addSfx]).
    final int? start;
    final int end;
    if (t == _Track.audio) {
      final dur = durMs.clamp(_minDur, 30000);
      start = _ci(_playhead.value, _activeStart, math.max(_activeEnd - dur, _activeStart));
      end = math.min(start + dur, _totalMs);
    } else {
      start = _freeSlot(t, _playhead.value, durMs);
      if (start == null) return;
      end = math.min(start + durMs, _totalMs);
    }
    _push();
    final seg = _Seg(
      id: _newId(t.name),
      label: label ?? _defaultLabel(t),
      start: start,
      end: end,
    );
    setState(() {
      _segs[t]!.add(seg);
      _selectOnly(seg.id);
      switch (t) {
        case _Track.audio:
          _audioMuted = false;
        case _Track.text:
          _textVisible = true;
        case _Track.effect:
          _effectEnabled = true;
        case _Track.caption:
          _captionVisible = true;
        case _Track.media:
          _mediaEnabled = true;
        case _Track.video:
          break;
      }
    });
    _afterChange(video: t == _Track.video);
  }

  String? _addSfx({
    required String sfxId,
    required String label,
    required String file,
    int durMs = 500,
    double vol = 0.7,
  }) {
    // Min 600ms agar blok timeline & trigger Live Edit tidak terlalu sempit.
    final dur = durMs.clamp(600, 8000);
    // SFX boleh overlap — taruh di playhead tanpa cari slot kosong.
    final start = _ci(_playhead.value, _activeStart, math.max(_activeEnd - dur, _activeStart));
    final end = math.min(start + dur, _totalMs);
    _push();
    final seg = _Seg(
      id: _newId('sfx'),
      label: label,
      start: start,
      end: end,
      data: {
        'kind': 'sfx',
        'sfx_id': sfxId,
        'file': file,
        'vol': vol.clamp(0.05, 1.0),
      },
    );
    setState(() {
      _segs[_Track.audio]!.add(seg);
      _audioMuted = false;
      _selectOnly(seg.id);
    });
    _afterChange();
    return seg.id;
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
        final right = h.seg.copyAs(_newId(h.track.name), start: t, end: oldEnd);
        _segs[h.track]!.add(right);
        if (h.track == _Track.video || sel?.seg.id == h.seg.id) {
          _selectOnly(right.id);
        }
      }
    });
    _afterChange(video: targets.any((h) => h.track == _Track.video));
  }

  void _deleteSelected() {
    // Prioritas: hapus Flash yang dipilih (saran / aktif).
    if (_selectedFlashAtMs != null && widget.onFlashBlurChanged != null) {
      _deleteSelectedFlash();
      return;
    }
    // Lalu Grid/Angle yang dipilih (label hilang hanya untuk yang ini).
    if (_selectedAngleId != null && widget.onAnglesChanged != null) {
      _deleteSelectedAngle();
      return;
    }
    final sel = _selected();
    final hits = _selectedHits();
    if (sel == null || hits.isEmpty) return;
    _push();
    final removedVideo = [
      for (final h in hits)
        if (h.track == _Track.video) (h.seg.start, h.seg.end),
    ];
    setState(() {
      final list = _segs[sel.track]!;
      final idx = list.indexWhere((s) => s.id == sel.seg.id);
      for (final h in hits) {
        _segs[h.track]!.removeWhere((s) => s.id == h.seg.id);
      }
      _dropOrphanOverlays(removedVideo);
      _selectOnly(list.isEmpty ? null : list[_ci(idx, 0, list.length - 1)].id);
    });
    _afterChange(video: removedVideo.isNotEmpty);
  }

  void _selectAngle(String? id) {
    setState(() {
      _selectedAngleId = id;
      if (id != null) {
        _selectedFlashAtMs = null;
        _selectOnly(null); // jangan campur dengan seleksi media
      }
    });
  }

  void _selectFlash(int? atMs) {
    setState(() {
      _selectedFlashAtMs = atMs;
      if (atMs != null) {
        _selectedAngleId = null;
        _selectOnly(null);
      }
    });
  }

  void _deleteSelectedFlash() {
    final at = _selectedFlashAtMs;
    if (at == null || widget.onFlashBlurChanged == null) return;
    final raw = Map<String, dynamic>.from(widget.clip.motionSpec ?? {});
    final next = removeFlashBlurAt(raw, at);
    setState(() => _selectedFlashAtMs = null);
    widget.onFlashBlurChanged!(next);
  }

  void _activateSelectedFlash() {
    final at = _selectedFlashAtMs;
    if (at == null || widget.onFlashBlurChanged == null) return;
    final raw = Map<String, dynamic>.from(widget.clip.motionSpec ?? {});
    final next = enableFlashBlurAt(raw, at);
    widget.onFlashBlurChanged!(next);
  }

  Future<void> _showFlashMenu(FlashBlurMomentView m, Offset global) async {
    _selectFlash(m.atMs);
    final choice = await showMenu<String>(
      context: context,
      position: RelativeRect.fromLTRB(global.dx, global.dy, global.dx, global.dy),
      color: CfColors.surfaceHigh,
      items: [
        if (!m.enabled)
          const PopupMenuItem(
            value: 'enable',
            child: Row(
              children: [
                Icon(Icons.flash_on_rounded, size: 16, color: CfColors.textSecondary),
                SizedBox(width: 8),
                Text('Aktifkan Flash', style: TextStyle(color: CfColors.textPrimary)),
              ],
            ),
          ),
        if (m.enabled)
          const PopupMenuItem(
            value: 'disable',
            child: Row(
              children: [
                Icon(Icons.flash_off_rounded, size: 16, color: CfColors.textSecondary),
                SizedBox(width: 8),
                Text('Nonaktifkan (jadi saran)', style: TextStyle(color: CfColors.textPrimary)),
              ],
            ),
          ),
        const PopupMenuItem(
          value: 'delete',
          child: Row(
            children: [
              Icon(Icons.delete_outline, size: 16, color: Colors.redAccent),
              SizedBox(width: 8),
              Text('Hapus Flash', style: TextStyle(color: Colors.redAccent)),
            ],
          ),
        ),
      ],
    );
    if (choice == null || widget.onFlashBlurChanged == null) return;
    final raw = Map<String, dynamic>.from(widget.clip.motionSpec ?? {});
    if (choice == 'enable') {
      widget.onFlashBlurChanged!(enableFlashBlurAt(raw, m.atMs));
    } else if (choice == 'disable') {
      widget.onFlashBlurChanged!(toggleFlashBlurAt(raw, m.atMs));
    } else if (choice == 'delete') {
      setState(() => _selectedFlashAtMs = null);
      widget.onFlashBlurChanged!(removeFlashBlurAt(raw, m.atMs));
    }
  }

  void _deleteSelectedAngle() {
    final id = _selectedAngleId;
    if (id == null || widget.onAnglesChanged == null) return;
    final list = _anglesDisplayed();
    final target = list.where((a) => a.id == id).firstOrNull;
    // Grid AI outline (belum di edit_spec) tetap bisa dihapus via id seed.
    ClipAngle? seed;
    if (target == null && id.startsWith('ai_split_')) {
      final parts = id.replaceFirst('ai_split_', '').split('_');
      if (parts.length >= 2) {
        final s = int.tryParse(parts[0]);
        final e = int.tryParse(parts[1]);
        if (s != null && e != null && e > s) {
          seed = ClipAngle(id: id, startMs: s, endMs: e, split: true);
        }
      }
    }
    final hit = target ?? seed;
    if (hit == null) {
      setState(() => _selectedAngleId = null);
      return;
    }
    final next = [for (final a in list) if (a.id != hit.id) a];
    setState(() {
      _selectedAngleId = null;
      _anglePreview = next;
    });
    widget.onAnglesChanged!(
      next,
      live: false,
      suppressSplitRanges: [(hit.startMs, hit.endMs)],
    );
  }

  Future<void> _showAngleMenu(ClipAngle a, Offset global) async {
    _selectAngle(a.id);
    final choice = await showMenu<String>(
      context: context,
      position: RelativeRect.fromLTRB(global.dx, global.dy, global.dx, global.dy),
      color: CfColors.surfaceHigh,
      items: [
        PopupMenuItem(
          value: 'edit',
          child: Row(
            children: [
              const Icon(Icons.edit_outlined, size: 16, color: CfColors.textSecondary),
              const SizedBox(width: 8),
              Text(a.split ? 'Edit Grid' : 'Edit Angle',
                  style: const TextStyle(color: CfColors.textPrimary)),
            ],
          ),
        ),
        const PopupMenuItem(
          value: 'delete',
          child: Row(
            children: [
              Icon(Icons.delete_outline, size: 16, color: Colors.redAccent),
              SizedBox(width: 8),
              Text('Hapus', style: TextStyle(color: Colors.redAccent)),
            ],
          ),
        ),
      ],
    );
    if (!mounted || choice == null) return;
    if (choice == 'edit') {
      widget.onAngleTap?.call(a);
    } else if (choice == 'delete') {
      _selectedAngleId = a.id;
      _deleteSelectedAngle();
    }
  }

  /// Q / W ala CapCut: buang bagian segmen di kiri / kanan playhead.
  /// Target: segmen terpilih yang dilewati playhead, selain itu segmen video di playhead.
  void _trimAtPlayhead({required bool left}) {
    final t = _playhead.value;
    bool ok(_Seg s) => left
        ? t > s.start && s.end - t >= _minDur
        : t < s.end && t - s.start >= _minDur;
    final sel = _selected();
    _Hit? target = sel != null && ok(sel.seg) ? sel : null;
    target ??= _segs[_Track.video]!
        .where(ok)
        .map((s) => _Hit(_Track.video, s))
        .firstOrNull;
    if (target == null) return;
    final seg = target.seg;
    final isVideo = target.track == _Track.video;
    _push();
    setState(() {
      final removed = left ? (seg.start, t) : (t, seg.end);
      if (left) {
        seg.start = t;
      } else {
        seg.end = t;
      }
      if (isVideo) _dropOrphanOverlays([removed]);
      _selectOnly(seg.id);
    });
    _afterChange(video: isVideo);
    _seek(t, force: true);
  }

  /// Pulihkan bagian video yang dibuang: gabungkan dua segmen di sekitar celah.
  void _restoreGap(_Seg leftSeg, _Seg rightSeg) {
    _push();
    setState(() {
      leftSeg.end = rightSeg.end;
      _segs[_Track.video]!.removeWhere((s) => s.id == rightSeg.id);
      _selectOnly(leftSeg.id);
    });
    _afterChange(video: true);
  }

  void _toast(String msg) {
    ScaffoldMessenger.maybeOf(context)
      ?..hideCurrentSnackBar()
      ..showSnackBar(SnackBar(content: Text(msg), duration: const Duration(seconds: 2)));
  }

  /// Ctrl+C: salin segmen terpilih (track video tidak ikut: isinya ditentukan rentang sumber).
  bool _copySelected() {
    final hits = _selectedHits().where((h) => h.track != _Track.video).toList();    if (hits.isEmpty) return false;
    _clipboard = [for (final h in hits) (h.track, h.seg.clone())];
    _toast('${hits.length} segmen disalin. Ctrl+V untuk menempel di playhead.');
    return true;
  }

  void _cutSelected() {
    if (!_copySelected()) return;
    final keep = _selectedHits().where((h) => h.track == _Track.video).map((h) => h.seg.id).toSet();
    setState(() {
      _multi.removeWhere(keep.contains);
      if (keep.contains(_selectedId)) {
        _selectedId = _multi.isEmpty ? null : _multi.first;
        _multi.remove(_selectedId);
      }
    });
    _deleteSelected();
  }

  /// Ctrl+V: tempel isi clipboard di playhead (jarak antar segmen dipertahankan).
  bool _pasteSegments() {
    final clip = _clipboard;
    if (clip.isEmpty) return false;
    final base = clip.map((c) => c.$2.start).reduce(math.min);
    final placed = <String>[];
    _push();
    setState(() {
      for (final (track, src) in clip) {
        final want = _playhead.value + (src.start - base);
        final start = _freeSlot(track, want, src.dur);
        if (start == null) continue;
        final seg = src.copyAs(
          _newId(track.name),
          start: start,
          end: math.min(start + src.dur, _totalMs),
        );
        _segs[track]!.add(seg);
        placed.add(seg.id);
      }
      if (placed.isNotEmpty) {
        _selectedId = placed.last;
        _multi
          ..clear()
          ..addAll(placed.take(placed.length - 1));
      }
    });
    if (placed.isEmpty) {
      _undoStack.removeLast();
      _toast('Tidak ada ruang kosong di playhead untuk menempel.');
      return true;
    }
    _afterChange();
    return true;
  }

  void _duplicateSelected() {
    final sel = _selected();
    if (sel == null) return;
    final start = _freeSlot(sel.track, sel.seg.end, sel.seg.dur);
    if (start == null) return;
    _push();
    final seg = sel.seg.copyAs(
      _newId(sel.track.name),
      label: sel.track == _Track.effect ? sel.seg.label : '${sel.seg.label} (salinan)',
      start: start,
      end: math.min(start + sel.seg.dur, _totalMs),
    );
    setState(() {
      _segs[sel.track]!.add(seg);
      _selectOnly(seg.id);
    });
    _afterChange(video: sel.track == _Track.video);
  }

  // --- API controller ---

  void _addEffect(String filter, double intensity, int durMs) {
    final start = _freeSlot(_Track.effect, _playhead.value, math.min(durMs, 1000));
    if (start == null) return;
    // Pakai durasi penuh bila muat sebelum segmen efek berikutnya
    final next = _segs[_Track.effect]!
        .where((s) => s.start >= start)
        .map((s) => s.start)
        .fold<int?>(null, (a, b) => a == null ? b : math.min(a, b));
    final end = math.min(math.min(start + durMs, next ?? _totalMs), _totalMs);
    if (end - start < _minDur) return;
    _push();
    final seg = _Seg(
      id: _newId('effect'),
      label: _effectLabel(filter, intensity),
      start: start,
      end: end,
      data: {'filter': filter, 'intensity': intensity},
    );
    setState(() {
      _segs[_Track.effect]!.add(seg);
      _selectOnly(seg.id);
      _effectEnabled = true;
    });
    _afterChange();
  }

  void _updateEffect(String id, {String? filter, double? intensity}) {
    final seg = _segs[_Track.effect]!.where((s) => s.id == id).firstOrNull;
    if (seg == null) return;
    final f = filter ?? seg.data['filter'] as String? ?? 'Vibrant';
    final i = intensity ?? (seg.data['intensity'] as num?)?.toDouble() ?? 0.8;
    if (f == seg.data['filter'] && i == seg.data['intensity']) return;
    // Geser slider berturut-turut = satu langkah undo
    if (!_effectEditing) {
      _push();
      _effectEditing = true;
      Timer(const Duration(milliseconds: 600), () => _effectEditing = false);
    }
    setState(() {
      seg.data['filter'] = f;
      seg.data['intensity'] = i;
      seg.label = _effectLabel(f, i);
    });
    _afterChange();
  }

  /// Celah kosong di track media, di dalam rentang klip: mulai dari playhead, lalu dari awal klip.
  (int, int)? _mediaRange(int durMs) {
    final lo = _activeStart, hi = _activeEnd;
    final list = [..._segs[_Track.media]!]..sort((a, b) => a.start.compareTo(b.start));
    (int, int)? gapFrom(int from) {
      var cand = _ci(from, lo, hi);
      for (final s in list) {
        if (s.end <= cand) continue;
        if (s.start >= cand + _minDur) break;
        cand = math.max(cand, s.end);
      }
      if (cand + _minDur > hi) return null;
      final next = list.where((s) => s.start >= cand).map((s) => s.start).fold<int>(hi, math.min);
      final end = math.min(math.min(cand + durMs, next), hi);
      return end - cand >= _minDur ? (cand, end) : null;
    }

    final ph = _playhead.value;
    return gapFrom(ph >= hi - _minDur ? lo : ph) ?? gapFrom(lo);
  }

  String? _addMedia(
      Map<String, dynamic> data, String label, int durMs, String? intoSlotId) {
    final list = _segs[_Track.media]!;
    final slot = intoSlotId == null
        ? null
        : list.where((s) => s.id == intoSlotId).firstOrNull;
    _push();
    if (slot != null) {
      setState(() {
        final keep = {
          for (final k in const [
            'visual',
            'query_en',
            'query_local',
            'reason',
            'spoken',
            'asset_kind',
            'generate_hint',
          ])
            if (slot.data[k] != null) k: slot.data[k],
        };
        slot.data
          ..clear()
          ..addAll(keep)
          ..addAll(data);
        slot.label = label;
        _selectOnly(slot.id);
        _mediaEnabled = true;
      });
      _afterChange();
      return slot.id;
    }
    final range = _mediaRange(durMs);
    if (range == null) {
      _undoStack.removeLast();
      return null;
    }
    final (start, end) = range;
    final seg = _Seg(
      id: _newId('media'),
      label: label,
      start: start,
      end: end,
      data: {...data},
    );
    setState(() {
      list.add(seg);
      _selectOnly(seg.id);
      _mediaEnabled = true;
    });
    _afterChange();
    return seg.id;
  }

  void _updateMedia(String id, Map<String, dynamic> patch, String? label) {
    final seg = _segs[_Track.media]!.where((s) => s.id == id).firstOrNull;
    if (seg == null) return;
    if (patch.entries.every((e) => seg.data[e.key] == e.value) &&
        (label == null || label == seg.label)) {
      return;
    }
    // Geser slider berturut-turut = satu langkah undo
    if (!_effectEditing) {
      _push();
      _effectEditing = true;
      _effectEditTimer?.cancel();
      _effectEditTimer = Timer(const Duration(milliseconds: 600), () {
        if (!mounted) return;
        _effectEditing = false;
        // Pastikan nilai terakhir slider tersinkron ke Live Edit / parent.
        _flushMediaSync();
      });
    }
    setState(() {
      seg.data.addAll(patch);
      if (label != null) seg.label = label;
    });
    // Jangan emit tiap tick pointer — throttle agar Live Edit tetap responsif.
    _scheduleMediaSync();
  }

  void _scheduleMediaSync() {
    // Leading + trailing singkat: Live Edit mengikuti X/Y seperti CapCut (~60fps).
    if (_mediaSyncTimer?.isActive ?? false) {
      _mediaSyncTimer?.cancel();
      _mediaSyncTimer = Timer(const Duration(milliseconds: 16), () {
        if (mounted) _afterChange();
      });
      return;
    }
    _afterChange();
    _mediaSyncTimer = Timer(const Duration(milliseconds: 16), () {});
  }

  void _flushMediaSync() {
    _mediaSyncTimer?.cancel();
    _mediaSyncTimer = null;
    if (mounted) _afterChange();
  }

  int _setMediaSlots(List<Map<String, dynamic>> slots) {
    _push();
    final list = _segs[_Track.media]!;
    var added = 0;
    setState(() {
      list.removeWhere((s) => (s.data['file'] as String? ?? '').isEmpty);
      for (final raw in slots) {
        final seg = _Seg.fromJson({
          ...raw,
          'id': _newId('slot'),
          'label': raw['label'] ?? raw['visual'] ?? 'B-roll',
          'file': '',
        });
        final clash = list.any((s) => s.start < seg.end && seg.start < s.end);
        if (clash) continue;
        list.add(seg);
        added++;
      }
      _mediaEnabled = true;
    });
    _afterChange();
    return added;
  }

  void _removeById(String id) {
    if (_selected()?.seg.id != id) setState(() => _selectOnly(id));
    _deleteSelected();
  }

  void _selectById(String id) {
    final hit = _Track.values
        .expand((t) => _segs[t]!.map((s) => _Hit(t, s)))
        .where((h) => h.seg.id == id)
        .firstOrNull;
    if (hit == null) return;
    setState(() => _selectOnly(id));
    _seek(hit.seg.start, force: true);
    final vx = _xOf(hit.seg.start) - (_scroll.hasClients ? _scroll.offset : 0);
    if (vx < 0 || vx > _viewportW - 60) _jumpTo(_xOf(hit.seg.start) - _viewportW * 0.25);
  }

  Future<void> _showEffectDialog({_Seg? editing}) async {
    var filter = editing?.data['filter'] as String? ?? kEffectPresets.first.id;
    var intensity = (editing?.data['intensity'] as num?)?.toDouble() ?? 0.8;
    var sec = 3.0;
    final ok = await showDialog<bool>(
      context: context,
      builder: (ctx) => StatefulBuilder(
        builder: (c, setD) => AlertDialog(
          backgroundColor: CfColors.surface,
          shape: RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(14),
            side: const BorderSide(color: CfColors.border),
          ),
          title: Text(
            editing == null ? 'Tambah Efek di ${_fmt(_playhead.value)}' : 'Edit Efek',
            style: const TextStyle(
              color: CfColors.textPrimary,
              fontSize: 15,
              fontWeight: FontWeight.bold,
            ),
          ),
          content: SizedBox(
            width: 360,
            child: SingleChildScrollView(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                Wrap(
                  spacing: 6,
                  runSpacing: 6,
                  children: [
                    for (final p in kEffectPresets)
                      ChoiceChip(
                        avatar: Icon(p.icon, size: 14, color: p.color),
                        label: Text(p.id, style: const TextStyle(fontSize: 11.5)),
                        tooltip: p.hint,
                        selected: filter == p.id,
                        selectedColor: p.color.withValues(alpha: 0.25),
                        backgroundColor: CfColors.surfaceRaised,
                        onSelected: (_) => setD(() => filter = p.id),
                      ),
                  ],
                ),
                const SizedBox(height: 14),
                Text(
                  'Intensitas: ${(intensity * 100).round()}%',
                  style: const TextStyle(color: CfColors.textSecondary, fontSize: 12),
                ),
                Slider(
                  value: intensity,
                  min: 0.1,
                  max: 1,
                  divisions: 9,
                  activeColor: effectPreset(filter).color,
                  onChanged: (v) => setD(() => intensity = v),
                ),
                if (editing == null) ...[
                  Text(
                    'Durasi: ${sec.toStringAsFixed(1)} detik',
                    style: const TextStyle(color: CfColors.textSecondary, fontSize: 12),
                  ),
                  Slider(
                    value: sec,
                    min: 0.5,
                    max: 15,
                    divisions: 29,
                    activeColor: CfColors.brand,
                    onChanged: (v) => setD(() => sec = v),
                  ),
                ],
                ],
              ),
            ),
          ),
          actions: [
            if (editing != null)
              TextButton(
                onPressed: () {
                  Navigator.pop(ctx);
                  _removeById(editing.id);
                },
                child: const Text('Hapus', style: TextStyle(color: Colors.redAccent)),
              ),
            TextButton(
              onPressed: () => Navigator.pop(ctx),
              child: const Text('Batal'),
            ),
            ElevatedButton(
              style: ElevatedButton.styleFrom(
                backgroundColor: const Color(0xFF2563EB),
                foregroundColor: Colors.white,
              ),
              onPressed: () => Navigator.pop(ctx, true),
              child: Text(editing == null ? 'Tambahkan' : 'Simpan'),
            ),
          ],
        ),
      ),
    );
    if (ok != true || !mounted) return;
    if (editing == null) {
      _addEffect(filter, intensity, (sec * 1000).round());
    } else {
      _effectEditing = false;
      _updateEffect(editing.id, filter: filter, intensity: intensity);
    }
  }

  Future<void> _showAddDialog(_Track t) async {
    if (t == _Track.effect) return _showEffectDialog();
    // Audio: buka tab SFX di editor — segmen tanpa file tidak terdengar di Preview/Export.
    if (t == _Track.audio) {
      widget.onTrackTap?.call(1);
      return;
    }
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
          content: SingleChildScrollView(
            child: Column(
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
    ctrl.dispose();
  }

  Future<void> _showEditDialog(_Track t, _Seg seg) async {
    if (t == _Track.effect) return _showEffectDialog(editing: seg);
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
        content: SingleChildScrollView(
          child: TextField(
            controller: ctrl,
            autofocus: true,
            style: const TextStyle(color: Colors.white, fontSize: 13),
            decoration: const InputDecoration(labelText: 'Teks / Nama Segmen'),
            onSubmitted: (_) => Navigator.pop(ctx, true),
          ),
        ),
        actions: [
          TextButton(
            onPressed: () {
              Navigator.pop(ctx);
              setState(() => _selectOnly(seg.id));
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
    ctrl.dispose();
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
    if (ctrl && k == LogicalKeyboardKey.keyC) {
      _copySelected();
      return KeyEventResult.handled;
    }
    if (ctrl && k == LogicalKeyboardKey.keyX) {
      _cutSelected();
      return KeyEventResult.handled;
    }
    if (ctrl && k == LogicalKeyboardKey.keyV) {
      return _pasteSegments() ? KeyEventResult.handled : KeyEventResult.ignored;
    }
    if (ctrl && k == LogicalKeyboardKey.keyA) {
      _selectAll();
      return KeyEventResult.handled;
    }
    if (!ctrl && k == LogicalKeyboardKey.keyQ) {
      _trimAtPlayhead(left: true);
      return KeyEventResult.handled;
    }
    if (!ctrl && k == LogicalKeyboardKey.keyW) {
      _trimAtPlayhead(left: false);
      return KeyEventResult.handled;
    }
    if (k == LogicalKeyboardKey.escape && (_selectedId != null || _multi.isNotEmpty)) {
      setState(() => _selectOnly(null));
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
    if (k == LogicalKeyboardKey.equal || k == LogicalKeyboardKey.numpadAdd) {
      _zoomTo(_pps * 1.25);
      return KeyEventResult.handled;
    }
    if (k == LogicalKeyboardKey.minus || k == LogicalKeyboardKey.numpadSubtract) {
      _zoomTo(_pps * 0.8);
      return KeyEventResult.handled;
    }
    if (!ctrl && k == LogicalKeyboardKey.keyN) {
      setState(() => _snapOn = !_snapOn);
      return KeyEventResult.handled;
    }
    if (!ctrl && k == LogicalKeyboardKey.keyF) {
      _fitClip();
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
      // Mulai dari Hook intro bila ada (mirror Close di End).
      final intro = _timelineIntroStartMs;
      final src = (_segs[_Track.media] ?? const <_Seg>[])
          .where(_isHookFootageSeg)
          .map((s) => (s.data['src_start_ms'] as num?)?.toInt())
          .firstOrNull;
      _seek(src ?? intro, force: true);
      _follow(intro);
      return KeyEventResult.handled;
    }
    if (k == LogicalKeyboardKey.end) {
      final close = (_segs[_Track.media] ?? const <_Seg>[])
          .where(_isCloseFootageSeg)
          .firstOrNull;
      final end = close?.end ?? _activeEnd;
      _seek(close != null ? _activeEnd : end, force: true);
      _follow(end);
      return KeyEventResult.handled;
    }
    return KeyEventResult.ignored;
  }

  int _msAtViewport(double viewportX) =>
      _msAt(viewportX + (_scroll.hasClients ? _scroll.offset : 0.0));

  void _onPointerSignal(PointerSignalEvent e) {
    if (e is PointerScaleEvent) {
      _zoomTo(_pps * e.scale, anchorMs: _msAtViewport(e.localPosition.dx));
      return;
    }
    if (e is! PointerScrollEvent) return;
    GestureBinding.instance.pointerSignalResolver.register(e, (ev) {
      final s = ev as PointerScrollEvent;
      final hw = HardwareKeyboard.instance;
      if (hw.isControlPressed || hw.isMetaPressed) {
        // Zoom halus proporsional terhadap besar scroll, berjangkar di kursor
        final factor = math.exp(-s.scrollDelta.dy * 0.0018);
        _zoomTo(_pps * factor, anchorMs: _msAtViewport(s.localPosition.dx));
      } else if (_scroll.hasClients) {
        final d = s.scrollDelta.dx.abs() > s.scrollDelta.dy.abs()
            ? s.scrollDelta.dx
            : s.scrollDelta.dy;
        _userScrollUntil = DateTime.now().millisecondsSinceEpoch + 1200;
        _jumpTo(_scroll.offset + d);
      }
    });
  }

  // Pinch zoom trackpad (PointerPanZoom) dan layar sentuh (dua jari)
  void _onPanZoomStart(PointerPanZoomStartEvent e) => _pinchStartPps = _pps;

  void _onPanZoomUpdate(PointerPanZoomUpdateEvent e) {
    if ((e.scale - 1).abs() > 0.01) {
      _zoomTo(_pinchStartPps * e.scale, anchorMs: _msAtViewport(e.localPosition.dx));
    }
  }

  void _onPointerDown(PointerDownEvent e) {
    _focus.requestFocus();
    _pointerDown = true;
    if (e.kind == PointerDeviceKind.touch) {
      _touches[e.pointer] = e.localPosition;
      if (_touches.length == 2) {
        final p = _touches.values.toList();
        _pinchStartDist = (p[0] - p[1]).distance;
        _pinchStartPps = _pps;
      }
    }
  }

  void _onPointerMove(PointerMoveEvent e) {
    if (!_touches.containsKey(e.pointer)) return;
    _touches[e.pointer] = e.localPosition;
    final start = _pinchStartDist;
    if (_touches.length == 2 && start != null && start > 10) {
      final p = _touches.values.toList();
      final mid = (p[0].dx + p[1].dx) / 2;
      _zoomTo(_pinchStartPps * (p[0] - p[1]).distance / start, anchorMs: _msAtViewport(mid));
    }
  }

  void _onPointerUp(PointerEvent e) {
    _touches.remove(e.pointer);
    if (_touches.length < 2) _pinchStartDist = null;
    if (_touches.isEmpty) {
      _pointerDown = false;
      _userScrollUntil = DateTime.now().millisecondsSinceEpoch + 800;
    }
  }

  // ---------------------------------------------------------------------------
  // UI
  // ---------------------------------------------------------------------------

  @override
  Widget build(BuildContext context) {
    final ctl = widget.controller;
    if (ctl != null && ctl.selectedId.value != _selectedId) {
      final id = _selectedId;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) ctl.selectedId.value = id;
      });
    }
    return Focus(
      focusNode: _focus,
      onKeyEvent: _onKey,
      child: ExcludeSemantics(
        child: Material(
          color: Colors.transparent,
          child: widget.fitHeight
              ? LayoutBuilder(builder: _buildFitted)
              : Column(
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

  static const double _toolbarH = 36.0;

  Widget _buildFitted(BuildContext context, BoxConstraints box) {
    final maxH = box.maxHeight;
    if (!box.hasBoundedHeight || !maxH.isFinite || maxH <= _toolbarH) {
      return SizedBox(
        height: maxH.isFinite ? maxH.clamp(0, _toolbarH) : _toolbarH,
        child: _buildToolbar(),
      );
    }
    final avail = maxH - _toolbarH;
    final unit = _visibleTracks.fold<double>(
      0,
      (s, t) => s + _baseHeightOf(t) + 6.0,
    );
    _trackScale = ((avail - _rulerH - 14) / unit).clamp(0.6, 2.6);
    final h = _contentH;
    final canvas = SizedBox(height: h, child: _buildCanvas());
    return Column(
      children: [
        _buildToolbar(),
        Expanded(
          // Struktur pohon harus tetap saat tinggi berubah (pembatas diseret): kanvas yang
          // dipasang ulang membuat _scroll sempat menempel di dua scroll view.
          child: SingleChildScrollView(
            physics: h <= avail ? const NeverScrollableScrollPhysics() : null,
            child: canvas,
          ),
        ),
      ],
    );
  }

  Widget _buildToolbar() {
    final span = _keptMs;
    final cuts = _videoGaps.length;
    final selCount = _selectedHits().length;
    return SizedBox(
      height: _toolbarH,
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
                      'IN ${_fmt(_activeStart)} - OUT ${_fmt(_activeEnd)} (${(span / 1000).round()}s'
                      '${cuts > 0 ? ' · $cuts potongan' : ''})',
                      style: const TextStyle(
                        color: CfColors.selection,
                        fontSize: 10,
                        fontWeight: FontWeight.w700,
                        fontFamily: 'monospace',
                      ),
                    ),
                  ],
                ),
              ),
            ),
            const SizedBox(width: 6),
            _chip(Icons.content_cut, 'Split', CfColors.selection, _split),
            const SizedBox(width: 6),
            Tooltip(
              message: 'Buang bagian kiri playhead (Q)',
              child: _chip(Icons.first_page_rounded, 'Q', CfColors.selection,
                  () => _trimAtPlayhead(left: true)),
            ),
            const SizedBox(width: 4),
            Tooltip(
              message: 'Buang bagian kanan playhead (W)',
              child: _chip(Icons.last_page_rounded, 'W', CfColors.selection,
                  () => _trimAtPlayhead(left: false)),
            ),
            const SizedBox(width: 6),
            _chip(
              Icons.delete_forever_rounded,
              selCount > 1
                  ? 'Hapus $selCount'
                  : (_selectedFlashAtMs != null
                      ? 'Hapus Flash'
                      : (_selectedAngleId != null ? 'Hapus Grid' : 'Hapus')),
              Colors.redAccent,
              (_selectedId != null ||
                      _selectedAngleId != null ||
                      _selectedFlashAtMs != null)
                  ? _deleteSelected
                  : null,
              bg: Colors.red.withValues(alpha: 0.16),
              border: Colors.redAccent.withValues(alpha: 0.5),
            ),
            if (_selectedFlashAtMs != null &&
                widget.onFlashBlurChanged != null &&
                FlashBlurMomentView.fromMotionSpec(widget.clip.motionSpec)
                    .any((m) =>
                        m.atMs == _selectedFlashAtMs && !m.enabled)) ...[
              const SizedBox(width: 6),
              _chip(
                Icons.flash_on_rounded,
                'Aktifkan Flash',
                const Color(0xFFA78BFA),
                _activateSelectedFlash,
                bg: const Color(0xFFA78BFA).withValues(alpha: 0.16),
                border: const Color(0xFFA78BFA).withValues(alpha: 0.5),
              ),
            ],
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
            if (widget.onAnglesChanged != null) ...[
              const SizedBox(width: 5),
              _chip(
                Icons.videocam_outlined,
                'Angle',
                CfColors.brand,
                _addAngleAtPlayhead,
                bg: CfColors.brand.withValues(alpha: 0.16),
                border: CfColors.brand.withValues(alpha: 0.55),
              ),
            ],
            const SizedBox(width: 5),
            _chip(Icons.add, 'Media', CfTrackColors.standard.overlay, () {
              // Buka tab Media — slot AI / B-roll diisi dari panel, bukan dialog kosong.
              widget.onTrackTap?.call(6);
            }),
            const SizedBox(width: 5),
            _chip(Icons.add, 'Audio', const Color(0xFFA27CF4), () {
              // Buka tab Audio & SFX di editor (file nyata), bukan label kosong.
              widget.onTrackTap?.call(1);
            }),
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
            const SizedBox(width: 4),
            Container(width: 1, height: 18, color: CfColors.border),
            const SizedBox(width: 4),
            _toggle(
              _snapOn ? Icons.link_rounded : Icons.link_off_rounded,
              _snapOn,
              'Magnet/snap ${_snapOn ? "ON" : "OFF"} (N, tahan Alt untuk lepas sementara)',
              () => setState(() => _snapOn = !_snapOn),
            ),
            _toggle(
              Icons.center_focus_strong_outlined,
              _followOn,
              'Ikuti playhead saat play ${_followOn ? "ON" : "OFF"}',
              () => setState(() => _followOn = !_followOn),
            ),
            if (!widget.fitHeight)
              _toggle(
                Icons.height_rounded,
                _trackScale != 1.0,
                'Tinggi track: ${_trackScaleLabel()} (klik untuk ganti)',
                () => setState(() {
                  final i = _trackScales.indexOf(_trackScale);
                  _trackScale = _trackScales[(i + 1) % _trackScales.length];
                }),
                label: _trackScaleLabel(),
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
                  value: math.log(_cd(_pps, _minPps, _maxPps)),
                  min: math.log(_minPps),
                  max: math.log(_maxPps),
                  activeColor: CfColors.brand,
                  onChanged: (v) => _zoomTo(math.exp(v)),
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

  String _trackScaleLabel() => switch (_trackScales.indexOf(_trackScale)) {
        0 => 'S',
        2 => 'L',
        _ => 'M',
      };

  Widget _toggle(IconData icon, bool on, String tip, VoidCallback onTap,
      {String? label}) {
    return Tooltip(
      message: tip,
      child: InkWell(
        onTap: onTap,
        borderRadius: BorderRadius.circular(6),
        child: AnimatedContainer(
          duration: const Duration(milliseconds: 140),
          margin: const EdgeInsets.symmetric(horizontal: 2),
          padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 4),
          decoration: BoxDecoration(
            color: on
                ? CfColors.brand.withValues(alpha: 0.18)
                : Colors.transparent,
            borderRadius: BorderRadius.circular(6),
            border: Border.all(
              color: on
                  ? CfColors.brand.withValues(alpha: 0.6)
                  : CfColors.border,
            ),
          ),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              Icon(icon,
                  size: 13,
                  color: on ? CfColors.brand : CfColors.textSecondary),
              if (label != null) ...[
                const SizedBox(width: 3),
                Text(
                  label,
                  style: TextStyle(
                    fontSize: 10,
                    fontWeight: FontWeight.w700,
                    color: on ? CfColors.brand : CfColors.textSecondary,
                  ),
                ),
              ],
            ],
          ),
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

  bool _isTrackOn(_Track t) => switch (t) {
        _Track.audio => !_audioMuted,
        _Track.text => _textVisible,
        _Track.effect => _effectEnabled,
        _Track.caption => _captionVisible,
        _Track.media => _mediaEnabled,
        _Track.video => true,
      };

  IconData _trackHeaderIcon(_Track t) => switch (t) {
        _Track.video => Icons.movie_outlined,
        _Track.media => Icons.image_outlined,
        _Track.audio => Icons.volume_up_rounded,
        _Track.text => Icons.title_rounded,
        _Track.effect => Icons.auto_awesome,
        _Track.caption => Icons.subtitles_outlined,
      };

  Widget _buildTrackHeaderRail() {
    return Container(
      width: 66,
      height: _contentH,
      decoration: const BoxDecoration(
        color: CfColors.surface,
        border: Border(right: BorderSide(color: CfColors.border)),
      ),
      child: Stack(
        children: [
          Positioned(
            top: 0,
            left: 0,
            right: 0,
            height: _rulerH,
            child: Container(
              alignment: Alignment.center,
              decoration: const BoxDecoration(
                border: Border(bottom: BorderSide(color: CfColors.border)),
              ),
              child: const Text(
                'TRACK',
                style: TextStyle(
                  color: CfColors.textTertiary,
                  fontSize: 8.5,
                  fontWeight: FontWeight.w700,
                  letterSpacing: 0.6,
                ),
              ),
            ),
          ),
          for (final t in _visibleTracks)
            Positioned(
              top: _topOf(t),
              left: 0,
              right: 0,
              height: _heightOf(t),
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: 4),
                child: Row(
                  mainAxisAlignment: MainAxisAlignment.spaceBetween,
                  children: [
                    Icon(
                      _trackHeaderIcon(t),
                      size: 12,
                      color: _isTrackOn(t)
                          ? CfColors.textSecondary
                          : CfColors.textTertiary.withValues(alpha: 0.45),
                    ),
                    Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        if (t != _Track.video)
                          Tooltip(
                            message: _isTrackOn(t)
                                ? (t == _Track.audio ? 'Bisukan Audio' : 'Sembunyikan Track')
                                : (t == _Track.audio ? 'Aktifkan Audio' : 'Tampilkan Track'),
                            child: InkWell(
                              onTap: () => _toggleTrack(t),
                              borderRadius: BorderRadius.circular(4),
                              child: Padding(
                                padding: const EdgeInsets.all(2),
                                child: Icon(
                                  t == _Track.audio
                                      ? (_audioMuted ? Icons.volume_off_rounded : Icons.volume_up_rounded)
                                      : (_isTrackOn(t) ? Icons.visibility_outlined : Icons.visibility_off_outlined),
                                  size: 11,
                                  color: _isTrackOn(t)
                                      ? CfColors.textSecondary
                                      : CfColors.error,
                                ),
                              ),
                            ),
                          ),
                        Tooltip(
                          message: _lockedTracks.contains(t)
                              ? 'Buka kunci track'
                              : 'Kunci track (cegah geser tak sengaja)',
                          child: InkWell(
                            onTap: () => setState(() {
                              if (!_lockedTracks.remove(t)) {
                                _lockedTracks.add(t);
                              }
                            }),
                            borderRadius: BorderRadius.circular(4),
                            child: Padding(
                              padding: const EdgeInsets.all(2),
                              child: Icon(
                                _lockedTracks.contains(t)
                                    ? Icons.lock_rounded
                                    : Icons.lock_open_rounded,
                                size: 11,
                                color: _lockedTracks.contains(t)
                                    ? CfColors.warning
                                    : CfColors.textTertiary,
                              ),
                            ),
                          ),
                        ),
                      ],
                    ),
                  ],
                ),
              ),
            ),
        ],
      ),
    );
  }

  Widget _buildCanvas() {
    return LayoutBuilder(
      builder: (context, constraints) {
        final showHeaderRail = constraints.maxWidth >= 460;
        final railW = showHeaderRail ? 66.0 : 0.0;
        _viewportW = math.max(120.0, constraints.maxWidth - railW);
        final contentW =
            _pad + _totalMs / 1000.0 * _pps + _viewportW * 0.5;
        final others = <int>[];
        for (final c in widget.existingClips) {
          if (c.id == widget.clip.id) continue;
          others
            ..add(c.startMs)
            ..add(c.endMs);
        }

        final scrollable = Listener(
          onPointerDown: _onPointerDown,
          onPointerMove: _onPointerMove,
          onPointerUp: _onPointerUp,
          onPointerCancel: _onPointerUp,
          onPointerSignal: _onPointerSignal,
          onPointerPanZoomStart: _onPanZoomStart,
          onPointerPanZoomUpdate: _onPanZoomUpdate,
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
                    // Latar: tap area kosong = batalkan pilihan + pindahkan playhead
                    Positioned.fill(
                      child: GestureDetector(
                        behavior: HitTestBehavior.opaque,
                        onTapUp: (d) {
                          if (_selectedId != null) {
                            setState(() => _selectOnly(null));
                          }
                          _seek(_msAt(d.localPosition.dx), force: true);
                        },
                      ),
                    ),

                    // Penggaris (hanya menggambar tick yang terlihat)
                    Positioned.fill(
                      child: IgnorePointer(
                        child: RepaintBoundary(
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
                    ),

                    // Area aktif IN/OUT + klip lain
                    Positioned.fill(
                      child: IgnorePointer(
                        child: RepaintBoundary(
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
                    ),

                    // Track (rebuild hanya saat drag atau scroll melewati setengah viewport — segmen tak pernah hilang!)
                    Positioned.fill(
                      child: AnimatedBuilder(
                        animation: Listenable.merge([_dragTick, _scrollBucket]),
                        builder: (context, _) => Stack(
                          children: [
                            for (final t in _visibleTracks) ...[
                              if (_segs[t]!.isEmpty)
                                _emptySlot(t)
                              else
                                ..._orderedSegs(t).map((s) => _segWidget(t, s)),
                            ],
                          ],
                        ),
                      ),
                    ),
                    // Hook di depan (selalu digambar di atas track Media) + Grid di bawahnya.
                    ..._hookFrontBlocks(),
                    ..._angleMarkers(),
                    ..._flashBlurMarkers(),
                    if (_visibleTracks.contains(_Track.video)) ..._gapMarkers(),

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
                        child: RepaintBoundary(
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
                                          fontFamily: 'monospace',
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
                    ),
                  ],
                ),
              ),
            ),
          ),
        );
        if (!showHeaderRail) return scrollable;
        return Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            _buildTrackHeaderRail(),
            Expanded(child: scrollable),
          ],
        );
      },
    );
  }

  List<_Seg> _orderedSegs(_Track t) {
    var l = [..._segs[t]!];
    // Hook hanya lewat _hookFrontBlocks saat aktif — jangan lukis segmen
    // __hook_* sebagai blok Media biasa (itu yang bikin pink palsu).
    if (t == _Track.media) {
      l = l.where((s) => !_isHookFootageSeg(s)).toList();
    }
    // Viewport culling: hanya build segmen yang terlihat di viewport (+ margin 2 detik).
    if (_scroll.hasClients && _viewportW > 0 && _pps > 0) {
      final off = _scroll.offset;
      final viewStartMs = ((off - _pad) / _pps * 1000).floor() - 2000;
      final viewEndMs = ((off + _viewportW - _pad) / _pps * 1000).ceil() + 2000;
      final dragId = _drag?.seg.id;
      l = l
          .where((s) =>
              s.id == dragId ||
              s.id == _selectedId ||
              (s.end >= viewStartMs && s.start <= viewEndMs))
          .toList();
    }
    // Audio Master di belakang, SFX (punya file/sfx_id) di atas; selected paling atas.
    int rank(_Seg s) {
      final sfx = t == _Track.audio &&
          ((s.data['sfx_id'] as String?)?.isNotEmpty == true ||
              (s.data['file'] as String?)?.isNotEmpty == true);
      var r = sfx ? 1 : 0;
      if (s.id == _selectedId || _multi.contains(s.id)) r += 2;
      return r;
    }
    l.sort((a, b) => rank(a) - rank(b));
    return l;
  }

  List<ClipAngle> _anglesDisplayed() =>
      _anglePreview ?? ClipAngle.fromEditSpec(widget.clip.editSpec);

  /// Pastikan [seed] ada di daftar (Grid AI outline → angle nyata).
  (List<ClipAngle>, ClipAngle) _ensureAngleInList(ClipAngle seed) {
    var list = List<ClipAngle>.from(_anglesDisplayed());
    final hit = list.where((a) => a.id == seed.id).firstOrNull;
    if (hit != null) return (list, hit);
    list = ClipAngle.mergeSplitMoments(
      list,
      widget.clip.motionSpec,
      widget.clip.startMs,
    );
    final merged = ClipAngle.activeAt(list, seed.startMs) ??
        list.where((a) => a.split && a.startMs == seed.startMs).firstOrNull;
    if (merged != null) return (list, merged);
    list = [...list, seed];
    return (list, seed);
  }

  void _angleDragStart(ClipAngle seed, _DragMode mode) {
    final (list, a) = _ensureAngleInList(seed);
    _anglePreview = list;
    _angleDragId = a.id;
    _angleDragMode = mode;
    _angleDragOrigStart = a.startMs;
    _angleDragOrigEnd = a.endMs;
    _angleDragAccum = 0;
    _angleDragMoved = false;
    final c = widget.videoController;
    if (c != null && c.value.isInitialized && c.value.isPlaying) c.pause();
    setState(() {});
  }

  void _angleDragUpdate(double dx) {
    final id = _angleDragId;
    final mode = _angleDragMode;
    final base = _anglePreview;
    if (id == null || mode == null || base == null) return;
    _angleDragAccum += dx;
    final deltaMs = (_angleDragAccum / _pps * 1000).round();
    final lo = _activeStart;
    final hi = _activeEnd;
    var s = _angleDragOrigStart;
    var e = _angleDragOrigEnd;
    final dur = e - s;
    switch (mode) {
      case _DragMode.move:
        s = _ci(_angleDragOrigStart + deltaMs, lo, math.max(lo, hi - dur));
        e = s + dur;
      case _DragMode.left:
        s = _ci(_angleDragOrigStart + deltaMs, lo, e - ClipAngle.minLengthMs);
      case _DragMode.right:
        e = _ci(_angleDragOrigEnd + deltaMs, s + ClipAngle.minLengthMs, hi);
    }
    final next = ClipAngle.withRange(base, id, s, e, lo, hi);
    _angleDragMoved = true;
    setState(() => _anglePreview = next);
    final now = DateTime.now().millisecondsSinceEpoch;
    if (now - _lastAngleEmitMs >= 33) {
      _lastAngleEmitMs = now;
      widget.onAnglesChanged?.call(
        next,
        live: true,
        suppressSplitRanges: const [],
      );
    }
  }

  void _angleDragEnd() {
    final list = _anglePreview;
    final moved = _angleDragMoved;
    _angleDragId = null;
    _angleDragMode = null;
    _angleDragAccum = 0;
    _angleDragMoved = false;
    if (list == null) return;
    if (moved) {
      widget.onAnglesChanged?.call(
        list,
        live: false,
        suppressSplitRanges: const [],
      );
    }
    // Biarkan preview sampai parent sync edit_spec (hindari flicker).
    setState(() {});
  }

  /// Tambah segmen angle baru di playhead (5 dtk / gap kosong).
  void _addAngleAtPlayhead() {
    if (widget.onAnglesChanged == null) return;
    final angles = _anglesDisplayed();
    final created = ClipAngle.newAt(
      angles,
      _playhead.value,
      _activeStart,
      _activeEnd,
    );
    if (created == null) {
      _toast('Tidak ada ruang kosong di playhead untuk Angle.');
      return;
    }
    final next = [...angles, created]
      ..sort((a, b) => a.startMs.compareTo(b.startMs));
    setState(() {
      _anglePreview = next;
      _selectedAngleId = created.id;
    });
    widget.onAnglesChanged!(
      next,
      live: false,
      suppressSplitRanges: const [],
    );
    widget.onAngleTap?.call(created);
    _toast('Angle ditambah · klik untuk atur kamera');
  }

  /// Klik / seed blok Hook → Grid/Angle milik Hook saja (mirror Close).
  /// Tidak menempati / mencaplok detik pembuka clip utama.
  /// [silent] true = hanya sync reframe (auto-seed), tanpa seek / buka panel.
  void _openAngleForHookSeg(_Seg seg, {bool silent = false}) {
    if (widget.onAnglesChanged == null && widget.onAngleTap == null) {
      if (!silent) widget.onTrackTap?.call(6);
      return;
    }
    final clipStart = _activeStart;
    final clipEnd = _activeEnd;
    final win = ClipAngle.resolveHookWindow(
      widget.clip.editSpec,
      clipStart,
      clipEnd,
      preferredDurMs: seg.dur > 0 ? seg.dur : null,
    );
    final (aStart, aEnd) = win.angleRange(clipStart, clipEnd);
    if (aEnd - aStart < ClipAngle.minLengthMs) {
      if (!silent) _toast('Rentang Hook terlalu pendek untuk Angle.');
      return;
    }

    final hookId = 'angle_hook_$clipStart';
    final before = _anglesDisplayed();
    final prev = before
        .where((a) => a.id == hookId || a.id.startsWith('angle_hook_'))
        .firstOrNull;
    // Warisi setelan Grid Hook sebelumnya; default gaming = split.
    final inheritSplit = prev?.split == true ||
        widget.clip.editSpec?['crop_mode'] == 'gaming';

    // Hook mandiri: jangan carve angle clip utama — hanya ganti angle_hook_*.
    var list = before
        .where((a) => !a.id.startsWith('angle_hook_'))
        .toList();

    final target = ClipAngle(
      id: hookId,
      startMs: aStart,
      endMs: aEnd,
      x: prev?.x ??
          (inheritSplit ? 0.30 : (seg.data['x'] as num?)?.toDouble() ?? 0.5),
      y: prev?.y ??
          (inheritSplit ? 0.42 : (seg.data['y'] as num?)?.toDouble() ?? 0.5),
      zoom: (prev?.zoom ??
              (inheritSplit
                  ? 1.6
                  : ((seg.data['scale'] as num?)?.toDouble() ?? 1.2)))
          .clamp(1.0, ClipAngle.maxZoom),
      split: inheritSplit || (prev?.split ?? false),
      x2: prev?.x2 ?? 0.70,
      y2: prev?.y2 ?? 0.45,
      zoom2: prev?.zoom2 ?? 1.6,
    );
    list = [...list, target]..sort((a, b) => a.startMs.compareTo(b.startMs));

    setState(() {
      _anglePreview = list;
      if (!silent) _selectedAngleId = target.id;
    });
    widget.onAnglesChanged?.call(
      list,
      live: false,
      suppressSplitRanges: const [],
    );
    if (silent) return;
    // Viewport ke blok Hook; onAngleTap: playhead di Hook, video ke sumber.
    _jumpTo(_xOf(win.startMs) - _viewportW * 0.08);
    widget.onAngleTap?.call(target);
  }

  /// True bila angle ini milik blok Hook mandiri — jangan tempel di footage utama.
  bool _isHookWindowAngle(ClipAngle a) {
    if (a.id.startsWith('angle_hook_')) return true;
    // Hook prepend aktif: hanya angle_hook_* yang milik Hook.
    // Grid di detik pembuka clip utama = milik clip utama (bukan Hook).
    if (_shouldShowHookBlock) return false;
    final hs = _activeStart;
    final he = hs + _hookDurMs;
    if (a.startMs > hs + 120) return false;
    final overlap = math.min(a.endMs, he) - math.max(a.startMs, hs);
    if (overlap <= 0) return false;
    if (a.split && (a.endMs - a.startMs) <= 5500) return true;
    return false;
  }

  int get _hookDurMs {
    final existing = _hookAngle;
    if (existing != null) {
      return (existing.endMs - existing.startMs).clamp(1500, 5000);
    }
    return 2500;
  }

  /// Blok Hook mandiri di depan IN (mirror Close) — klik = pilih + seek ke sumber Hook.
  /// Tanpa segmen Hook yang digenerate: jangan gambar stub pink.
  List<Widget> _hookFrontBlocks() {
    if (!_shouldShowHookBlock) return const [];
    final seg = (_segs[_Track.media] ?? const <_Seg>[])
        .where(_isHookFootageSeg)
        .firstOrNull;
    if (seg == null) return const [];
    final s = seg.start;
    final e = seg.end;
    final w = math.max((e - s) / 1000.0 * _pps, 56.0);
    final top = _topOf(_Track.media);
    final h = _heightOf(_Track.media);
    final selected = _isSel(seg.id);
    final label = seg.label;

    return [
      Positioned(
        key: const ValueKey('hook_front_block'),
        left: _xOf(s),
        top: top,
        width: w,
        height: h,
        child: Material(
          color: Colors.transparent,
          child: InkWell(
            onTap: () {
              setState(() => _selectOnly(seg.id));
              // Seek ke sumber Hook (cold_open) atau ke awal blok.
              final src = (seg.data['src_start_ms'] as num?)?.toInt() ??
                  widget.clip.startMs;
              _seek(src, force: true);
              _jumpTo(_xOf(seg.start) - _viewportW * 0.08);
            },
            borderRadius: BorderRadius.all(CfRadius.sm),
            child: Container(
              decoration: BoxDecoration(
                color: const Color(0xFFE11D48)
                    .withValues(alpha: selected ? 1.0 : 0.92),
                borderRadius: BorderRadius.all(CfRadius.sm),
                border: Border.all(
                  color: selected ? CfColors.selection : const Color(0xFFFB7185),
                  width: selected ? 2 : 1.2,
                ),
              ),
              padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 4),
              alignment: Alignment.centerLeft,
              child: Row(
                children: [
                  const Icon(
                    Icons.local_fire_department,
                    size: 12,
                    color: Colors.black87,
                  ),
                  const SizedBox(width: 4),
                  Flexible(
                    child: Text(
                      label,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: const TextStyle(
                        color: Colors.black87,
                        fontSize: 10.5,
                        fontWeight: FontWeight.w800,
                        height: 1.1,
                      ),
                    ),
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    ];
  }

  /// Blok Grid/Angle di dasar track video: klik = edit; seret / handle = geser & panjangkan.
  List<Widget> _angleMarkers() {
    if (widget.onAngleTap == null && widget.onAnglesChanged == null) {
      return const [];
    }
    final angles = _anglesDisplayed();
    final h = math.min(18.0, _heightOf(_Track.video) * 0.4);
    final top = _topOf(_Track.video) + _heightOf(_Track.video) - h - 2;
    final hw = math.min(8.0, h * 0.55);
    final seenAngleKeys = <String>{};
    final markers = <Widget>[
      for (var ai = 0; ai < angles.length; ai++)
        if (!_isHookWindowAngle(angles[ai]))
        () {
          final a = angles[ai];
          // Jendela Hook digambar di _hookFrontBlocks — bukan di footage utama.
          final w = math.max((a.endMs - a.startMs) / 1000.0 * _pps, 14.0);
          final color = a.split ? const Color(0xFFF59E0B) : CfColors.brand;
          final selected =
              _angleDragId == a.id || _selectedAngleId == a.id;
          var key = 'angle_${a.id}';
          if (!seenAngleKeys.add(key)) key = 'angle_${a.id}_$ai';
          return Positioned(
            key: ValueKey(key),
            left: _xOf(a.startMs),
            top: top,
            width: w,
            height: h,
            child: Tooltip(
              message:
                  '${a.split ? 'GRID' : 'Angle'} · '
                  '${_fmt(a.startMs - _activeStart)} – ${_fmt(a.endMs - _activeStart)}\n'
                  'Seret = geser · tepi = panjangkan · klik = pilih · kanan = Hapus',
              child: Stack(
                children: [
                  Positioned.fill(
                    child: MouseRegion(
                      cursor: SystemMouseCursors.grab,
                      child: GestureDetector(
                        behavior: HitTestBehavior.opaque,
                        onTap: () {
                          // Hanya angle_hook_* yang dialihkan ke blok Hook.
                          // Grid clip utama di dekat IN tetap milik clip utama.
                          if (_isHookWindowAngle(a)) {
                            final hook = (_segs[_Track.media] ?? const <_Seg>[])
                                .where(_isHookFootageSeg)
                                .firstOrNull;
                            if (hook != null) {
                              setState(() => _selectOnly(hook.id));
                              _openAngleForHookSeg(hook);
                              return;
                            }
                          }
                          _selectAngle(a.id);
                          widget.onAngleTap?.call(a);
                        },
                        onSecondaryTapDown: (d) =>
                            _showAngleMenu(a, d.globalPosition),
                        onHorizontalDragStart: widget.onAnglesChanged == null
                            ? null
                            : (_) {
                                _selectAngle(a.id);
                                _angleDragStart(a, _DragMode.move);
                              },
                        onHorizontalDragUpdate: widget.onAnglesChanged == null
                            ? null
                            : (d) => _angleDragUpdate(d.delta.dx),
                        onHorizontalDragEnd: widget.onAnglesChanged == null
                            ? null
                            : (_) => _angleDragEnd(),
                        onHorizontalDragCancel: widget.onAnglesChanged == null
                            ? null
                            : _angleDragEnd,
                        child: Container(
                          padding: EdgeInsets.symmetric(horizontal: hw + 2),
                          decoration: BoxDecoration(
                            color: color.withValues(alpha: selected ? 1.0 : 0.88),
                            borderRadius: BorderRadius.circular(3),
                            border: Border.all(
                              color: selected
                                  ? Colors.white
                                  : Colors.black45,
                              width: selected ? 1.5 : 1,
                            ),
                          ),
                          child: w < 44
                              ? null
                              : Row(
                                  children: [
                                    Icon(
                                      a.split
                                          ? Icons.grid_view_rounded
                                          : Icons.videocam_outlined,
                                      size: h - 5,
                                      color: Colors.black87,
                                    ),
                                    const SizedBox(width: 3),
                                    Flexible(
                                      child: Text(
                                        a.split ? 'Grid' : 'Angle',
                                        maxLines: 1,
                                        overflow: TextOverflow.clip,
                                        style: TextStyle(
                                          color: Colors.black87,
                                          fontSize: h - 6,
                                          fontWeight: FontWeight.w700,
                                          height: 1,
                                        ),
                                      ),
                                    ),
                                  ],
                                ),
                        ),
                      ),
                    ),
                  ),
                  if (widget.onAnglesChanged != null) ...[
                    _angleResizeHandle(a, left: true, w: hw, h: h),
                    _angleResizeHandle(a, left: false, w: hw, h: h),
                  ],
                ],
              ),
            ),
          );
        }(),
    ];
    // Outline Grid AI yang belum punya angle — drag pertama men-seed angle.
    final ai = ClipAngle.splitMoments(
      widget.clip.motionSpec,
      widget.clip.startMs,
    );
    final seenAi = <String>{};
    for (var i = 0; i < ai.length; i++) {
      final (s, e) = ai[i];
      // Outline di jendela Hook → milik blok Hook depan.
      if (s <= _activeStart + 120 && (e - s) <= 5500) {
        continue;
      }
      final covered = angles.any((a) =>
          a.split &&
          !a.id.startsWith('angle_hook_') &&
          a.startMs < e &&
          a.endMs > s &&
          (math.min(a.endMs, e) - math.max(a.startMs, s)) > (e - s) * 0.4);
      if (covered) continue;
      final w = math.max((e - s) / 1000.0 * _pps, 14.0);
      var aiKey = 'ai_split_${s}_$e';
      if (!seenAi.add(aiKey)) aiKey = 'ai_split_${s}_${e}_$i';
      // Id stabil dari rentang AI agar drag tidak membuat id baru tiap rebuild.
      final seed = ClipAngle(
        id: 'ai_split_${s}_$e',
        startMs: s,
        endMs: e,
        split: true,
        x: 0.30,
        y: 0.42,
        zoom: 1.6,
        x2: 0.70,
        y2: 0.45,
        zoom2: 1.6,
      );
      markers.add(Positioned(
        key: ValueKey(aiKey),
        left: _xOf(s),
        top: top,
        width: w,
        height: h,
        child: Tooltip(
          message:
              'GRID template AI · ${_fmt(s - _activeStart)} – ${_fmt(e - _activeStart)}\n'
              'Seret untuk mengaktifkan & atur rentang',
          child: Stack(
            children: [
              Positioned.fill(
                child: MouseRegion(
                  cursor: SystemMouseCursors.grab,
                  child: GestureDetector(
                    behavior: HitTestBehavior.opaque,
                    onTap: () {
                      _selectAngle(seed.id);
                      final seeded = ClipAngle.mergeSplitMoments(
                        angles,
                        widget.clip.motionSpec,
                        widget.clip.startMs,
                      );
                      final hit = ClipAngle.activeAt(seeded, s) ??
                          (seeded.isNotEmpty ? seeded.first : null);
                      if (hit != null) widget.onAngleTap?.call(hit);
                    },
                    onSecondaryTapDown: (d) =>
                        _showAngleMenu(seed, d.globalPosition),
                    onHorizontalDragStart: widget.onAnglesChanged == null
                        ? null
                        : (_) {
                            _selectAngle(seed.id);
                            _angleDragStart(seed, _DragMode.move);
                          },
                    onHorizontalDragUpdate: widget.onAnglesChanged == null
                        ? null
                        : (d) => _angleDragUpdate(d.delta.dx),
                    onHorizontalDragEnd: widget.onAnglesChanged == null
                        ? null
                        : (_) => _angleDragEnd(),
                    onHorizontalDragCancel: widget.onAnglesChanged == null
                        ? null
                        : _angleDragEnd,
                    child: Container(
                      padding: EdgeInsets.symmetric(horizontal: hw + 2),
                      decoration: BoxDecoration(
                        color: _selectedAngleId == seed.id
                            ? const Color(0x66F59E0B)
                            : const Color(0x33F59E0B),
                        borderRadius: BorderRadius.circular(3),
                        border: Border.all(
                          color: const Color(0xFFF59E0B),
                          width: _selectedAngleId == seed.id ? 2 : 1.2,
                        ),
                      ),
                      child: w < 40
                          ? null
                          : Row(
                              children: [
                                Icon(Icons.grid_view_rounded,
                                    size: h - 5,
                                    color: const Color(0xFFF59E0B)),
                                const SizedBox(width: 3),
                                Flexible(
                                  child: Text(
                                    'Grid AI',
                                    maxLines: 1,
                                    overflow: TextOverflow.clip,
                                    style: TextStyle(
                                      color: const Color(0xFFF59E0B),
                                      fontSize: h - 6,
                                      fontWeight: FontWeight.w700,
                                      height: 1,
                                    ),
                                  ),
                                ),
                              ],
                            ),
                    ),
                  ),
                ),
              ),
              if (widget.onAnglesChanged != null) ...[
                _angleResizeHandle(seed, left: true, w: hw, h: h),
                _angleResizeHandle(seed, left: false, w: hw, h: h),
              ],
            ],
          ),
        ),
      ));
    }
    return markers;
  }

  /// Penanda Flash di atas track video — outline = saran AI, solid = aktif.
  List<Widget> _flashBlurMarkers() {
    if (widget.onFlashBlurChanged == null) return const [];
    final moments = FlashBlurMomentView.fromMotionSpec(widget.clip.motionSpec);
    if (moments.isEmpty) return const [];
    final h = math.min(16.0, _heightOf(_Track.video) * 0.35);
    final top = _topOf(_Track.video) + 2;
    const color = Color(0xFFA78BFA);
    final out = <Widget>[];
    for (var i = 0; i < moments.length; i++) {
      final m = moments[i];
      final absStart = widget.clip.startMs + m.atMs - (m.leadMs ~/ 2);
      final absEnd = widget.clip.startMs + m.atMs + m.holdMs + m.tailMs;
      final w = math.max((absEnd - absStart) / 1000.0 * _pps, 16.0);
      final selected = _selectedFlashAtMs == m.atMs;
      final label = m.enabled ? 'Flash' : 'Flash AI';
      out.add(Positioned(
        key: ValueKey('flash_${m.atMs}_$i'),
        left: _xOf(absStart),
        top: top,
        width: w,
        height: h,
        child: Tooltip(
          message: m.enabled
              ? 'FLASH aktif · ${_fmt(m.atMs)}\nKlik = ganti jenis · kanan = nonaktif/hapus'
              : 'FLASH saran AI · ${_fmt(m.atMs)}\nKlik = pilih jenis & aktifkan · Hapus = buang saran',
          child: MouseRegion(
            cursor: SystemMouseCursors.click,
            child: GestureDetector(
              behavior: HitTestBehavior.opaque,
              onTap: () {
                _selectFlash(m.atMs);
                final abs = widget.clip.startMs + m.atMs;
                widget.onSeek(abs);
                if (widget.onFlashBlurTap != null) {
                  widget.onFlashBlurTap!(m.atMs);
                } else if (!m.enabled) {
                  _activateSelectedFlash();
                }
              },
              onSecondaryTapDown: (d) => _showFlashMenu(m, d.globalPosition),
              child: Container(
                padding: const EdgeInsets.symmetric(horizontal: 4),
                decoration: BoxDecoration(
                  color: m.enabled
                      ? color.withValues(alpha: selected ? 1.0 : 0.88)
                      : (selected ? const Color(0x66A78BFA) : const Color(0x33A78BFA)),
                  borderRadius: BorderRadius.circular(3),
                  border: Border.all(
                    color: m.enabled
                        ? (selected ? Colors.white : Colors.black45)
                        : color,
                    width: selected ? 1.5 : (m.enabled ? 1 : 1.2),
                  ),
                ),
                child: w < 36
                    ? null
                    : Row(
                        children: [
                          Icon(
                            Icons.flash_on_rounded,
                            size: h - 4,
                            color: m.enabled ? Colors.black87 : color,
                          ),
                          const SizedBox(width: 2),
                          Flexible(
                            child: Text(
                              label,
                              maxLines: 1,
                              overflow: TextOverflow.clip,
                              style: TextStyle(
                                color: m.enabled ? Colors.black87 : color,
                                fontSize: h - 5,
                                fontWeight: FontWeight.w700,
                                height: 1,
                              ),
                            ),
                          ),
                        ],
                      ),
              ),
            ),
          ),
        ),
      ));
    }
    return out;
  }

  Widget _angleResizeHandle(
    ClipAngle a, {
    required bool left,
    required double w,
    required double h,
  }) {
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
          onHorizontalDragStart: (_) =>
              _angleDragStart(a, left ? _DragMode.left : _DragMode.right),
          onHorizontalDragUpdate: (d) => _angleDragUpdate(d.delta.dx),
          onHorizontalDragEnd: (_) => _angleDragEnd(),
          onHorizontalDragCancel: _angleDragEnd,
          child: Container(
            decoration: BoxDecoration(
              color: Colors.black.withValues(alpha: 0.35),
              borderRadius: BorderRadius.horizontal(
                left: left ? const Radius.circular(3) : Radius.zero,
                right: left ? Radius.zero : const Radius.circular(3),
              ),
            ),
            child: Center(
              child: Container(
                width: 2,
                height: math.max(8.0, h - 6),
                decoration: BoxDecoration(
                  color: Colors.white70,
                  borderRadius: BorderRadius.circular(1),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }

  /// Bagian video yang dibuang (celah antar segmen): dilewati saat play & export; klik = pulihkan.
  List<Widget> _gapMarkers() {
    final top = _topOf(_Track.video);
    final h = _heightOf(_Track.video);
    return [
      for (final (l, r) in _videoGaps)
        () {
          final w = math.max((r.start - l.end) / 1000.0 * _pps, 12.0);
          final secs = ((r.start - l.end) / 1000).toStringAsFixed(1);
          return Positioned(
            key: ValueKey('gap_${l.id}_${r.id}'),
            left: _xOf(l.end),
            top: top,
            width: w,
            height: h,
            child: Tooltip(
              message: 'Bagian $secs dtk ini dibuang: dilewati saat play & tidak ikut export.\n'
                  'Klik untuk memulihkan.',
              child: MouseRegion(
                cursor: SystemMouseCursors.click,
                child: GestureDetector(
                  behavior: HitTestBehavior.opaque,
                  onTap: () => _restoreGap(l, r),
                  child: CustomPaint(
                    painter: _HatchPainter(),
                    child: w < 44
                        ? const SizedBox.expand()
                        : Center(
                            child: FittedBox(
                              child: Padding(
                                padding: const EdgeInsets.symmetric(horizontal: 4),
                                child: Row(
                                  mainAxisSize: MainAxisSize.min,
                                  children: [
                                    const Icon(Icons.content_cut, size: 12, color: Colors.white70),
                                    const SizedBox(width: 3),
                                    Text(
                                      '−${secs}s',
                                      style: const TextStyle(
                                        color: Colors.white70,
                                        fontSize: 10,
                                        fontWeight: FontWeight.w700,
                                        fontFamily: 'monospace',
                                      ),
                                    ),
                                  ],
                                ),
                              ),
                            ),
                          ),
                  ),
                ),
              ),
            ),
          );
        }(),
    ];
  }

  Widget _emptySlot(_Track t) {
    final prompt = switch (t) {
      _Track.video => '+ Tambah klip video di playhead',
      _Track.media =>
          '+ Track klip/aset · klik buka tab Media, atau “Sarankan + prompt” di bar atas',
      _Track.audio => '+ Tambah audio / BGM di playhead',
      _Track.text => '+ Tambah teks / hook di playhead',
      _Track.effect => '+ Tambah efek filter di playhead',
      _Track.caption => '+ Tambah auto-captions di playhead',
    };
    return Positioned(
      key: ValueKey('empty_${t.name}'),
      left: _xOf(_activeStart),
      top: _topOf(t),
      width: math.max((_activeEnd - _activeStart) / 1000.0 * _pps, 200.0),
      height: _heightOf(t),
      child: InkWell(
        onTap: () => t == _Track.media
            ? widget.onTrackTap?.call(6)
            : (t == _Track.text || t == _Track.audio || t == _Track.effect)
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
        _Track.media => CfTrackColors.standard.overlay,
        _Track.audio => CfTrackColors.standard.audio,
        _Track.text => CfTrackColors.standard.text,
        _Track.effect => CfTrackColors.standard.effect,
        _Track.caption => CfTrackColors.standard.caption,
      };

  IconData _trackIcon(_Track t) => switch (t) {
        _Track.video => Icons.movie_creation_outlined,
        _Track.media => Icons.perm_media_outlined,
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
        _Track.media => 6,
        _Track.audio => 1,
        _Track.text => 2,
        _Track.effect => 3,
        _Track.caption => 5,
      };

  static const _precisePointers = {
    PointerDeviceKind.mouse,
    PointerDeviceKind.trackpad,
    PointerDeviceKind.stylus,
    PointerDeviceKind.invertedStylus,
  };

  Future<void> _showSegMenu(_Track t, _Seg seg, Offset global) async {
    _focus.requestFocus();
    if (!_isSel(seg.id)) setState(() => _selectOnly(seg.id));
    final count = _selectedHits().length;
    final overlay =
        Overlay.of(context).context.findRenderObject() as RenderBox?;
    if (overlay == null) return;
    final ph = _playhead.value;
    final canSplit = ph > seg.start + _minDur && ph < seg.end - _minDur;
    final trailing = _trailingIcon(t);

    PopupMenuItem<String> item(String v, IconData icon, String label,
            {bool enabled = true, Color? color}) =>
        PopupMenuItem<String>(
          value: v,
          enabled: enabled,
          height: 34,
          child: Row(
            children: [
              Icon(icon, size: 15, color: color ?? CfColors.textSecondary),
              const SizedBox(width: 10),
              Text(label, style: TextStyle(fontSize: 12, color: color)),
            ],
          ),
        );

    final v = await showMenu<String>(
      context: context,
      position: RelativeRect.fromRect(
        global & const Size(1, 1),
        Offset.zero & overlay.size,
      ),
      color: CfColors.surfaceHigh,
      items: [
        item('split', Icons.content_cut, 'Split di playhead (S)',
            enabled: canSplit),
        item('dup', Icons.copy_rounded, 'Duplikat (Ctrl+D)'),
        item('copy', Icons.content_copy_rounded, 'Salin (Ctrl+C)',
            enabled: t != _Track.video || count > 1),
        item('paste', Icons.content_paste_rounded, 'Tempel di playhead (Ctrl+V)',
            enabled: _clipboard.isNotEmpty),
        item('trimL', Icons.first_page_rounded, 'Buang kiri playhead (Q)',
            enabled: ph > seg.start && seg.end - ph >= _minDur),
        item('trimR', Icons.last_page_rounded, 'Buang kanan playhead (W)',
            enabled: ph < seg.end && ph - seg.start >= _minDur),
        item('edit', Icons.edit_outlined, 'Edit label / durasi'),
        item('jump', Icons.my_location, 'Pindah playhead ke awal'),
        if (trailing != null)
          item('toggle', trailing,
              _trackOn(t) ? 'Sembunyikan / mute track' : 'Tampilkan track'),
        item('del', Icons.delete_outline,
            count > 1 ? 'Hapus $count segmen (Del)' : 'Hapus (Del)',
            color: Colors.redAccent),
      ],
    );
    if (!mounted || v == null) return;
    switch (v) {
      case 'split':
        _split();
      case 'dup':
        _duplicateSelected();
      case 'copy':
        _copySelected();
      case 'paste':
        _pasteSegments();
      case 'trimL':
        _trimAtPlayhead(left: true);
      case 'trimR':
        _trimAtPlayhead(left: false);
      case 'edit':
        _showEditDialog(t, seg);
      case 'jump':
        _seek(seg.start, force: true);
      case 'toggle':
        _toggleTrack(t);
      case 'del':
        _deleteSelected();
    }
  }

  Widget _segWidget(_Track t, _Seg seg) {
    final sel = _isSel(seg.id);
    final isVideo = t == _Track.video;
    final on = _trackOn(t);
    final isSfx = t == _Track.audio &&
        ((seg.data['sfx_id'] as String?)?.isNotEmpty == true ||
            (seg.data['file'] as String?)?.isNotEmpty == true);
    final isAudioMaster = t == _Track.audio && !isSfx;
    final isWm = t == _Track.media && _isWatermarkSeg(seg);
    final isClose = t == _Track.media && _isCloseFootageSeg(seg);
    final isHook = t == _Track.media && _isHookFootageSeg(seg);
    // SFX pendek (80–500 ms) tetap terlihat; Audio Master full-span di belakang.
    final w = math.max(seg.dur / 1000.0 * _pps, isSfx ? 36.0 : 24.0);
    final hw = _cd(w / 4, 10.0, 18.0);
    final fxFilter = seg.data['filter'];
    final isSlot = t == _Track.media &&
        (seg.data['file'] as String? ?? '').isEmpty &&
        !isHook &&
        !isWm &&
        !isClose;
    final thumb = t == _Track.media ? seg.data['thumb_url'] as String? : null;
    final base = t == _Track.effect && fxFilter is String
        ? effectPreset(fxFilter).color
        : isWm
            ? const Color(0xFF0D9488)
            : isClose
                ? const Color(0xFF4F46E5)
                : isHook
                    ? (_hookAngle?.split == true ||
                            widget.clip.editSpec?['crop_mode'] == 'gaming'
                        ? const Color(0xFFF59E0B) // Grid milik Hook
                        : const Color(0xFFE11D48))
                    : isSlot
                        ? _trackColor(t).withValues(alpha: 0.22)
                        : isSfx
                            ? const Color(0xFFC4B5FD)
                            : isAudioMaster
                                ? _trackColor(t).withValues(alpha: 0.45)
                                : _trackColor(t);
    final textColor = isVideo || thumb != null || isWm || isClose || isHook
        ? Colors.white
        : isSlot
            ? CfTrackColors.standard.overlay
            : CfColors.onAccent;
    final hookIsGrid = isHook &&
        (_hookAngle?.split == true ||
            widget.clip.editSpec?['crop_mode'] == 'gaming');
    final segIcon = isWm
        ? Icons.branding_watermark_outlined
        : isClose
            ? Icons.movie_filter_outlined
            : isHook
                ? (hookIsGrid
                    ? Icons.grid_view_rounded
                    : Icons.local_fire_department)
                : _trackIcon(t);
    final displayLabel = isWm && !seg.label.toUpperCase().startsWith('WM')
        ? 'WM · ${seg.label}'
        : isClose && !seg.label.toLowerCase().startsWith('close')
            ? 'Close · ${seg.label}'
            : isHook && !seg.label.toLowerCase().startsWith('hook')
                ? (hookIsGrid ? 'Hook · Grid · ${seg.label}' : 'Hook · ${seg.label}')
                : seg.label;
    final trailing = _trailingIcon(t);
    final trackH = _heightOf(t);
    // SFX di setengah atas track agar tidak tertutup Audio Master.
    final topPad = isSfx ? 2.0 : 0.0;
    final segH = isSfx ? math.max(trackH * 0.55, 16.0) : trackH;

    return Positioned(
      // Prefiks track: id bisa bentrok antar track di Stack yang sama.
      key: ValueKey('${t.name}_${seg.id}'),
      left: _xOf(seg.start),
      top: _topOf(t) + topPad,
      width: w,
      height: segH,
      child: Stack(
        children: [
          Positioned.fill(
            child: MouseRegion(
              cursor: SystemMouseCursors.click,
              child: GestureDetector(
                behavior: HitTestBehavior.opaque,
                onTapDown: (_) {
                  _focus.requestFocus();
                  final kb = HardwareKeyboard.instance;
                  if (kb.isShiftPressed || kb.isControlPressed || kb.isMetaPressed) {
                    _toggleSel(seg.id);
                  } else if (!_isSel(seg.id)) {
                    setState(() => _selectOnly(seg.id));
                  }
                },
                onTap: () {
                  final kb = HardwareKeyboard.instance;
                  if (kb.isShiftPressed || kb.isControlPressed || kb.isMetaPressed) return;
                  final now = DateTime.now().millisecondsSinceEpoch;
                  final isDouble = _lastTapSegId == seg.id && (now - _lastTapEpochMs) <= 320;
                  _lastTapSegId = seg.id;
                  _lastTapEpochMs = now;
                  if (isDouble) {
                    _lastTapSegId = null;
                    _showEditDialog(t, seg);
                    return;
                  }
                  if (_multi.isNotEmpty) setState(() => _selectOnly(seg.id));
                  if (isHook) {
                    _openAngleForHookSeg(seg);
                    return;
                  }
                  final tab = _tabOf(t);
                  if (tab != null) widget.onTrackTap?.call(tab);
                },
                onSecondaryTapDown: (d) =>
                    _showSegMenu(t, seg, d.globalPosition),
                onLongPressStart: (d) =>
                    _showSegMenu(t, seg, d.globalPosition),
                child: GestureDetector(
                behavior: HitTestBehavior.opaque,
                // Sentuhan pada segmen yang belum dipilih = gulir timeline
                supportedDevices: sel ? null : _precisePointers,
                onHorizontalDragStart: (_) =>
                    _dragStart(t, seg, _DragMode.move),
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
                          : isWm
                              ? const Color(0xFF5EEAD4)
                              : isClose
                                  ? const Color(0xFFA5B4FC)
                                  : isHook
                                      ? (hookIsGrid
                                          ? const Color(0xFFFBBF24)
                                          : const Color(0xFFFB7185))
                                      : isSlot
                                          ? CfTrackColors.standard.overlay
                                          : (isVideo
                                              ? Colors.white54
                                              : Colors.white24),
                      width: sel ? 2.0 : 1.0,
                    ),
                  ),
                  child: Stack(
                    children: [
                      if (isVideo)
                        Positioned.fill(
                          child: IgnorePointer(
                            child: RepaintBoundary(
                              child: AnimatedBuilder(
                                animation: _scroll,
                                builder: (context, _) {
                                  final off = _scroll.hasClients ? _scroll.offset : 0.0;
                                  return CustomPaint(
                                    painter: _FilmstripPainter(
                                      strip: _activeFilmstrip,
                                      segStartMs: seg.start,
                                      pps: _pps,
                                      segLeftPx: _xOf(seg.start),
                                      viewStartPx: off,
                                      viewEndPx: off + _viewportW,
                                    ),
                                  );
                                },
                              ),
                            ),
                          ),
                        ),
                      if (t == _Track.audio && !isSfx)
                        Positioned.fill(
                          child: IgnorePointer(
                            child: RepaintBoundary(
                              child: AnimatedBuilder(
                                animation: _scroll,
                                builder: (context, _) {
                                  final off = _scroll.hasClients ? _scroll.offset : 0.0;
                                  return CustomPaint(
                                    painter: _WaveformPainter(
                                      seed: seg.id.hashCode,
                                      color: Colors.white.withValues(alpha: 0.24),
                                      segLeftPx: _xOf(seg.start),
                                      viewStartPx: off,
                                      viewEndPx: off + _viewportW,
                                    ),
                                  );
                                },
                              ),
                            ),
                          ),
                        ),
                      if (thumb != null && thumb.isNotEmpty)
                        Positioned.fill(
                          child: IgnorePointer(
                            child: Image.network(
                              thumb,
                              fit: BoxFit.cover,
                              repeat: ImageRepeat.repeatX,
                              opacity: const AlwaysStoppedAnimation(0.5),
                              cacheHeight: 96,
                              gaplessPlayback: true,
                              errorBuilder: (_, _, _) => const SizedBox.shrink(),
                            ),
                          ),
                        ),
                      if (!isVideo && w >= 44)
                        Padding(
                          padding: EdgeInsets.symmetric(
                            horizontal: sel ? hw + 4 : 8,
                          ),
                          child: Row(
                            children: [
                              if (w > 70) ...[
                                Icon(
                                  segIcon,
                                  size: 13,
                                  color: isVideo
                                      ? CfColors.selection
                                      : textColor,
                                ),
                                const SizedBox(width: 5),
                              ],
                              Expanded(
                                child: isVideo
                                    ? ClipRect(
                                      child: OverflowBox(
                                      alignment: Alignment.centerLeft,
                                      maxHeight: double.infinity,
                                      child: Column(
                                        mainAxisSize: MainAxisSize.min,
                                        crossAxisAlignment:
                                            CrossAxisAlignment.start,
                                        children: [
                                          Text(
                                            displayLabel,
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
                                              fontFamily: 'monospace',
                                              shadows: [
                                                Shadow(
                                                  blurRadius: 3,
                                                  color: Colors.black,
                                                ),
                                              ],
                                            ),
                                          ),
                                        ],
                                      ),
                                      ),
                                    )
                                    : Text(
                                        displayLabel,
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
          ),
          // Grid milik Hook — bar di bawah blok Hook (bukan di footage video utama).
          if (isHook && hookIsGrid)
            Positioned(
              left: 2,
              right: 2,
              bottom: 2,
              height: 13,
              child: IgnorePointer(
                child: Container(
                  padding: const EdgeInsets.symmetric(horizontal: 4),
                  decoration: BoxDecoration(
                    color: const Color(0xFFF59E0B),
                    borderRadius: BorderRadius.circular(3),
                  ),
                  child: const Row(
                    children: [
                      Icon(Icons.grid_view_rounded, size: 10, color: Colors.black87),
                      SizedBox(width: 3),
                      Flexible(
                        child: Text(
                          'Grid',
                          maxLines: 1,
                          overflow: TextOverflow.clip,
                          style: TextStyle(
                            color: Colors.black87,
                            fontSize: 9,
                            fontWeight: FontWeight.w800,
                            height: 1.1,
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ),
          if (sel || w >= 38) _handle(t, seg, left: true, w: sel ? hw : 8.0),
          if (sel || w >= 38) _handle(t, seg, left: false, w: sel ? hw : 8.0),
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
          onHorizontalDragStart: (_) => _dragStart(
            t,
            seg,
            left ? _DragMode.left : _DragMode.right,
          ),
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

class _HatchPainter extends CustomPainter {
  @override
  void paint(Canvas canvas, Size size) {
    final r = RRect.fromRectAndRadius(Offset.zero & size, CfRadius.sm);
    canvas.drawRRect(r, Paint()..color = Colors.black.withValues(alpha: 0.45));
    canvas.save();
    canvas.clipRRect(r);
    final line = Paint()
      ..color = Colors.redAccent.withValues(alpha: 0.35)
      ..strokeWidth = 1.5;
    for (var x = -size.height; x < size.width; x += 8) {
      canvas.drawLine(Offset(x, size.height), Offset(x + size.height, 0), line);
    }
    canvas.restore();
    canvas.drawRRect(
      r.deflate(0.5),
      Paint()
        ..style = PaintingStyle.stroke
        ..color = Colors.redAccent.withValues(alpha: 0.6),
    );
  }

  @override
  bool shouldRepaint(covariant _HatchPainter oldDelegate) => false;
}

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

      final tp = _RulerTextCache.of(i * step);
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

class _RulerTextCache {
  static final Map<int, TextPainter> _cache = {};

  static TextPainter of(int sec) {
    final existing = _cache[sec];
    if (existing != null) return existing;
    if (_cache.length >= 1000) _cache.clear();
    final tp = TextPainter(
      text: TextSpan(
        text: _fmt(sec * 1000),
        style: const TextStyle(
          color: CfColors.textTertiary,
          fontSize: 10,
          fontFamily: 'monospace',
        ),
      ),
      textDirection: TextDirection.ltr,
    )..layout();
    _cache[sec] = tp;
    return tp;
  }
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

class _FilmstripPainter extends CustomPainter {
  const _FilmstripPainter({
    required this.strip,
    required this.segStartMs,
    required this.pps,
    required this.segLeftPx,
    required this.viewStartPx,
    required this.viewEndPx,
  });

  final TimelineFilmstrip? strip;
  final int segStartMs;
  final double pps;
  final double segLeftPx;
  final double viewStartPx;
  final double viewEndPx;

  @override
  void paint(Canvas canvas, Size size) {
    final s = strip;
    if (s == null || s.count <= 0 || size.height <= 0) {
      final p = Paint()
        ..color = Colors.white.withValues(alpha: 0.08)
        ..strokeWidth = 1.0;
      final sprocket = Paint()..color = Colors.white.withValues(alpha: 0.10);
      for (double x = 0; x < size.width; x += 48) {
        if (x > 0) canvas.drawLine(Offset(x, 0), Offset(x, size.height), p);
        canvas.drawRect(Rect.fromLTWH(x + 8, 2, 6, 2), sprocket);
        canvas.drawRect(Rect.fromLTWH(x + 28, 2, 6, 2), sprocket);
        canvas.drawRect(Rect.fromLTWH(x + 8, size.height - 4, 6, 2), sprocket);
        canvas.drawRect(Rect.fromLTWH(x + 28, size.height - 4, 6, 2), sprocket);
      }
      return;
    }

    final slotW = size.height * (s.frameW / s.frameH);
    if (slotW <= 1) return;

    final localVisStart = (viewStartPx - segLeftPx).clamp(0.0, size.width);
    final localVisEnd = (viewEndPx - segLeftPx).clamp(0.0, size.width);
    if (localVisEnd <= localVisStart) return;

    final firstSlot = (localVisStart / slotW).floor();
    final lastSlot = (localVisEnd / slotW).ceil();

    final paint = Paint()..filterQuality = FilterQuality.low;
    final divider = Paint()
      ..color = Colors.black.withValues(alpha: 0.35)
      ..strokeWidth = 1.0;

    for (var k = firstSlot; k < lastSlot; k++) {
      final x = k * slotW;
      if (x >= size.width) break;

      final centerMs = segStartMs + (((x + slotW * 0.5) / pps) * 1000.0).round();
      final idx = ((centerMs - s.originMs) / s.intervalMs)
          .floor()
          .clamp(0, s.count - 1);

      final col = idx % s.cols;
      final row = idx ~/ s.cols;
      final src = Rect.fromLTWH(
        (col * s.frameW).toDouble(),
        (row * s.frameH).toDouble(),
        s.frameW.toDouble(),
        s.frameH.toDouble(),
      );
      final dst = Rect.fromLTWH(x, 0, slotW + 0.5, size.height);

      canvas.drawImageRect(s.image, src, dst, paint);
      canvas.drawLine(Offset(x, 0), Offset(x, size.height), divider);
    }

    canvas.drawRect(
      Offset.zero & size,
      Paint()..color = Colors.black.withValues(alpha: 0.20),
    );
  }

  @override
  bool shouldRepaint(covariant _FilmstripPainter old) =>
      strip != old.strip ||
      segStartMs != old.segStartMs ||
      pps != old.pps ||
      segLeftPx != old.segLeftPx ||
      viewStartPx != old.viewStartPx ||
      viewEndPx != old.viewEndPx;
}

class _WaveformPainter extends CustomPainter {
  const _WaveformPainter({
    required this.seed,
    required this.color,
    this.segLeftPx = 0.0,
    this.viewStartPx = 0.0,
    this.viewEndPx = 1e9,
  });

  final int seed;
  final Color color;
  final double segLeftPx;
  final double viewStartPx;
  final double viewEndPx;

  @override
  void paint(Canvas canvas, Size size) {
    final p = Paint()
      ..color = color
      ..strokeCap = StrokeCap.round
      ..strokeWidth = 2.0;
    final midY = size.height * 0.5;
    final maxAmp = (size.height * 0.36).clamp(4.0, 18.0);
    const step = 4.5;
    final visLeft = math.max(4.0, viewStartPx - segLeftPx - 16.0);
    final visRight = math.min(size.width - 4.0, viewEndPx - segLeftPx + 16.0);
    if (visLeft >= visRight) return;
    final firstIdx = math.max(0, ((visLeft - 4.0) / step).floor());
    var i = firstIdx;
    for (double x = 4.0 + firstIdx * step; x < visRight; x += step) {
      final v = (((seed ^ (i * 2654435761)) & 0xFF) / 255.0);
      final amp = (0.22 + 0.78 * (v * 0.65 + 0.35 * math.sin(i * 0.45).abs())) * maxAmp;
      canvas.drawLine(Offset(x, midY - amp), Offset(x, midY + amp), p);
      i++;
    }
  }

  @override
  bool shouldRepaint(covariant _WaveformPainter old) =>
      old.seed != seed ||
      old.color != color ||
      old.segLeftPx != segLeftPx ||
      old.viewStartPx != viewStartPx ||
      old.viewEndPx != viewEndPx;
}
