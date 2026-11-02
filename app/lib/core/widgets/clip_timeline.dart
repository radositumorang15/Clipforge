import 'dart:math' as math;
import 'dart:ui' as ui;
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:video_player/video_player.dart';
import '../models/clip.dart';
import '../theme/cf_colors.dart';
import '../theme/cf_radius.dart';
import '../theme/cf_track_colors.dart';

class _ClipSegment {
  final String id;
  String label;
  int startMs; // Waktu relatif terhadap timeline (0 .. timelineDurationMs)
  int endMs;

  _ClipSegment({
    required this.id,
    required this.label,
    required this.startMs,
    required this.endMs,
  });

  int get durationMs => (endMs - startMs).clamp(0, 36000000);

  _ClipSegment copy({String? newId, int? startOffsetMs}) => _ClipSegment(
        id: newId ?? id,
        label: label,
        startMs: startOffsetMs ?? startMs,
        endMs: startOffsetMs != null ? startOffsetMs + durationMs : endMs,
      );

  Map<String, dynamic> toJson() => {
        'id': id,
        'label': label,
        'start_ms': startMs,
        'end_ms': endMs,
      };

  factory _ClipSegment.fromJson(Map<String, dynamic> json) => _ClipSegment(
        id: json['id'] as String? ?? 'seg_${DateTime.now().microsecondsSinceEpoch}',
        label: json['label'] as String? ?? 'Segmen',
        startMs: (json['start_ms'] as num?)?.toInt() ?? 0,
        endMs: (json['end_ms'] as num?)?.toInt() ?? 5000,
      );
}

class _TimelineSnapshot {
  final List<_ClipSegment> video;
  final List<_ClipSegment> audio;
  final List<_ClipSegment> text;
  final List<_ClipSegment> effect;
  final List<_ClipSegment> caption;
  final String? selectedId;

  _TimelineSnapshot({
    required this.video,
    required this.audio,
    required this.text,
    required this.effect,
    required this.caption,
    required this.selectedId,
  });
}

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

  /// Callback saat baris track diklik (0: Format, 1: Audio, 2: Text, 3: Effects, 5: Captions)
  final ValueChanged<int>? onTrackTap;

  /// Callback sinkronisasi real-time ke EditorScreen & ReviewScreen saat komponen ditambah/dihapus
  final ValueChanged<Map<String, dynamic>>? onEditSpecChanged;

  @override
  State<ClipTimeline> createState() => _ClipTimelineState();
}

class _ClipTimelineState extends State<ClipTimeline> {
  static const double _minScale = 12.0;
  static const double _maxScale = 140.0;
  static const int _snapMs = 180;
  static const int _minClipDurationMs = 500;

  late final ScrollController _scrollController;
  final FocusNode _keyboardFocusNode = FocusNode();
  final ValueNotifier<int> _localPlayheadMs = ValueNotifier<int>(0);

  double _pixelsPerSecond = 45.0;
  int _lastSeekEmitEpochMs = 0;
  int _lastKnownSourceDurationMs = 0;

  bool _isUserScrubbing = false;
  bool _isProgrammaticScroll = false;
  String? _selectedSegmentId = 'video_0';

  List<_ClipSegment> _videoSegments = [];
  List<_ClipSegment> _audioSegments = [];
  List<_ClipSegment> _textSegments = [];
  List<_ClipSegment> _effectSegments = [];
  List<_ClipSegment> _captionSegments = [];

  final List<_TimelineSnapshot> _undoStack = [];
  final List<_TimelineSnapshot> _redoStack = [];

  bool _audioMuted = false;
  bool _textVisible = true;
  bool _effectEnabled = true;
  bool _captionVisible = true;

  int get _sourceVideoDurationMs {
    final c = widget.videoController;
    if (c != null && c.value.isInitialized) {
      return c.value.duration.inMilliseconds;
    }
    return 0;
  }

  int get _timelineDurationMs {
    final srcDur = _sourceVideoDurationMs;
    final clipMaxEnd = math.max(widget.clip.endMs, 10000);
    if (srcDur > 0) {
      if (widget.clip.endMs > srcDur + 1000) {
        return srcDur;
      }
      return math.max(srcDur, clipMaxEnd);
    }
    return clipMaxEnd + 5000;
  }

  int get _baseOffsetMs {
    final srcDur = _sourceVideoDurationMs;
    if (srcDur > 0 && widget.clip.endMs > srcDur + 1000) {
      return widget.clip.startMs;
    }
    return 0;
  }

  int _toTimelineMs(int rawMs) {
    final offset = _baseOffsetMs;
    final adjusted = rawMs >= offset && offset > 0 ? rawMs - offset : rawMs;
    return adjusted.clamp(0, _timelineDurationMs);
  }

  int _fromTimelineMs(int timelineMs) {
    return (timelineMs + _baseOffsetMs).clamp(
      0,
      math.max(_timelineDurationMs + _baseOffsetMs, widget.clip.endMs),
    );
  }

  int get _activeStartMs => _videoSegments.isNotEmpty
      ? _videoSegments.map((s) => s.startMs).reduce(math.min)
      : _toTimelineMs(widget.clip.startMs);

  int get _activeEndMs => _videoSegments.isNotEmpty
      ? _videoSegments.map((s) => s.endMs).reduce(math.max)
      : _toTimelineMs(widget.clip.endMs);

  String get _clipTitle =>
      widget.clip.title ?? widget.clip.hookHeadline ?? 'Klip Video';

  String get _hookLabel {
    final h = widget.clip.hookHeadline;
    if (h != null && h.trim().isNotEmpty) return h;
    return 'Hook Headline';
  }

  String get _filterLabel {
    final f = widget.clip.editSpec?['filter'] as String? ?? 'Vibrant';
    final intensity =
        (((widget.clip.editSpec?['filter_intensity'] as num?)?.toDouble() ??
                    0.8) *
                100)
            .round();
    return 'Filter: $f ($intensity%)';
  }

  String get _captionLabel {
    final cap =
        widget.clip.editSpec?['captions'] as Map<String, dynamic>? ?? {};
    final preset =
        cap['preset'] as String? ??
        widget.clip.editSpec?['caption_style'] as String? ??
        'futuristic';
    return 'Captions: ${preset.toUpperCase()}';
  }

  List<List<int>> get _existingClipRanges {
    return widget.existingClips
        .where((clip) => clip.id != widget.clip.id)
        .map((clip) => [_toTimelineMs(clip.startMs), _toTimelineMs(clip.endMs)])
        .where((range) => range[1] > range[0])
        .toList(growable: false);
  }

  @override
  void initState() {
    super.initState();
    _syncTrackFlagsFromEditSpec();
    _initFullTimelineSegments();
    final initialMs = widget.currentPlaybackMs > 0
        ? _toTimelineMs(widget.currentPlaybackMs)
        : _toTimelineMs(widget.clip.startMs);
    _localPlayheadMs.value = initialMs;

    _scrollController = ScrollController()..addListener(_onUserScroll);
    widget.videoController?.addListener(_onVideoTick);

    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _syncScrollToTime(_activeStartMs);
    });
  }

  void _syncTrackFlagsFromEditSpec() {
    final spec = widget.clip.editSpec ?? {};
    final vol = (spec['volume'] as num?)?.toDouble() ?? 1.0;
    _audioMuted = vol <= 0.0;
    _textVisible = spec['show_headline'] as bool? ?? true;
    final filter = spec['filter'] as String? ?? 'Vibrant';
    _effectEnabled = filter != 'Normal';
    _captionVisible = spec['show_captions'] as bool? ?? true;
  }

  void _saveUndoSnapshot() {
    _undoStack.add(
      _TimelineSnapshot(
        video: _videoSegments.map((e) => e.copy()).toList(),
        audio: _audioSegments.map((e) => e.copy()).toList(),
        text: _textSegments.map((e) => e.copy()).toList(),
        effect: _effectSegments.map((e) => e.copy()).toList(),
        caption: _captionSegments.map((e) => e.copy()).toList(),
        selectedId: _selectedSegmentId,
      ),
    );
    if (_undoStack.length > 25) _undoStack.removeAt(0);
    _redoStack.clear();
  }

  void _undo() {
    if (_undoStack.isEmpty) return;
    _redoStack.add(
      _TimelineSnapshot(
        video: _videoSegments.map((e) => e.copy()).toList(),
        audio: _audioSegments.map((e) => e.copy()).toList(),
        text: _textSegments.map((e) => e.copy()).toList(),
        effect: _effectSegments.map((e) => e.copy()).toList(),
        caption: _captionSegments.map((e) => e.copy()).toList(),
        selectedId: _selectedSegmentId,
      ),
    );
    final snap = _undoStack.removeLast();
    setState(() {
      _videoSegments = snap.video;
      _audioSegments = snap.audio;
      _textSegments = snap.text;
      _effectSegments = snap.effect;
      _captionSegments = snap.caption;
      _selectedSegmentId = snap.selectedId;
    });
    _emitTimelineSync();
    _commitVideoTrimBounds();
  }

  void _redo() {
    if (_redoStack.isEmpty) return;
    _undoStack.add(
      _TimelineSnapshot(
        video: _videoSegments.map((e) => e.copy()).toList(),
        audio: _audioSegments.map((e) => e.copy()).toList(),
        text: _textSegments.map((e) => e.copy()).toList(),
        effect: _effectSegments.map((e) => e.copy()).toList(),
        caption: _captionSegments.map((e) => e.copy()).toList(),
        selectedId: _selectedSegmentId,
      ),
    );
    final snap = _redoStack.removeLast();
    setState(() {
      _videoSegments = snap.video;
      _audioSegments = snap.audio;
      _textSegments = snap.text;
      _effectSegments = snap.effect;
      _captionSegments = snap.caption;
      _selectedSegmentId = snap.selectedId;
    });
    _emitTimelineSync();
    _commitVideoTrimBounds();
  }

  /// Memuat segmen dari edit_spec['timeline_segments'] jika sudah pernah diedit,
  /// atau membuat segmen default sesuai rentang clip.startMs .. clip.endMs.
  void _initFullTimelineSegments() {
    final savedTimeline =
        widget.clip.editSpec?['timeline_segments'] as Map<String, dynamic>?;
    if (savedTimeline != null) {
      List<_ClipSegment> parseList(String key) {
        final raw = savedTimeline[key] as List<dynamic>?;
        if (raw == null) return [];
        return raw
            .whereType<Map<String, dynamic>>()
            .map(_ClipSegment.fromJson)
            .toList();
      }

      _videoSegments = parseList('video');
      _audioSegments = parseList('audio');
      _textSegments = parseList('text');
      _effectSegments = parseList('effect');
      _captionSegments = parseList('caption');
      if (_videoSegments.isNotEmpty) {
        _selectedSegmentId = _videoSegments.first.id;
        return;
      }
    }

    final totalDuration = _timelineDurationMs;
    var segStart = _toTimelineMs(widget.clip.startMs);
    var segEnd = _toTimelineMs(widget.clip.endMs);
    if (segEnd <= segStart) {
      segStart = 0;
      segEnd = totalDuration;
    } else {
      segStart = segStart.clamp(
        0,
        math.max(0, totalDuration - _minClipDurationMs),
      );
      segEnd = segEnd.clamp(segStart + _minClipDurationMs, totalDuration);
    }

    _videoSegments = [
      _ClipSegment(
        id: 'video_0',
        label: _clipTitle,
        startMs: segStart,
        endMs: segEnd,
      ),
    ];
    _audioSegments = [
      _ClipSegment(
        id: 'audio_0',
        label: 'Audio Master',
        startMs: segStart,
        endMs: segEnd,
      ),
    ];
    _textSegments = _textVisible
        ? [
            _ClipSegment(
              id: 'text_0',
              label: _hookLabel,
              startMs: segStart,
              endMs: segEnd,
            ),
          ]
        : [];
    _effectSegments = _effectEnabled
        ? [
            _ClipSegment(
              id: 'effect_0',
              label: _filterLabel,
              startMs: segStart,
              endMs: segEnd,
            ),
          ]
        : [];
    _captionSegments = _captionVisible
        ? [
            _ClipSegment(
              id: 'caption_0',
              label: _captionLabel,
              startMs: segStart,
              endMs: segEnd,
            ),
          ]
        : [];
    _selectedSegmentId = 'video_0';
  }

  /// Mengirim perubahan segmen timeline ke parent (EditorScreen / ReviewScreen)
  /// agar tampilan video preview dan database selalu sinkron.
  void _emitTimelineSync() {
    final serialized = {
      'video': _videoSegments.map((e) => e.toJson()).toList(),
      'audio': _audioSegments.map((e) => e.toJson()).toList(),
      'text': _textSegments.map((e) => e.toJson()).toList(),
      'effect': _effectSegments.map((e) => e.toJson()).toList(),
      'caption': _captionSegments.map((e) => e.toJson()).toList(),
    };

    final patch = <String, dynamic>{
      'timeline_segments': serialized,
      'show_headline': _textVisible && _textSegments.isNotEmpty,
      'show_captions': _captionVisible && _captionSegments.isNotEmpty,
      'volume': (_audioMuted || _audioSegments.isEmpty) ? 0.0 : 1.0,
    };

    if (_textSegments.isNotEmpty) {
      patch['hook_headline'] = _textSegments.first.label;
    }
    if (!_effectEnabled || _effectSegments.isEmpty) {
      patch['filter'] = 'Normal';
    }

    widget.onEditSpecChanged?.call(patch);
  }

  @override
  void dispose() {
    widget.videoController?.removeListener(_onVideoTick);
    _scrollController
      ..removeListener(_onUserScroll)
      ..dispose();
    _keyboardFocusNode.dispose();
    _localPlayheadMs.dispose();
    super.dispose();
  }

  @override
  void didUpdateWidget(covariant ClipTimeline oldWidget) {
    super.didUpdateWidget(oldWidget);

    if (oldWidget.videoController != widget.videoController) {
      oldWidget.videoController?.removeListener(_onVideoTick);
      widget.videoController?.addListener(_onVideoTick);
    }

    if (oldWidget.clip.id != widget.clip.id) {
      _undoStack.clear();
      _redoStack.clear();
      _syncTrackFlagsFromEditSpec();
      _initFullTimelineSegments();
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) _syncScrollToTime(_activeStartMs);
      });
      return;
    }

    if (!_isUserScrubbing &&
        oldWidget.currentPlaybackMs != widget.currentPlaybackMs) {
      final localMs = _toTimelineMs(widget.currentPlaybackMs);
      _localPlayheadMs.value = localMs;
      _syncScrollToTime(localMs);
    }
  }

  void _onVideoTick() {
    final c = widget.videoController;
    if (c == null || !c.value.isInitialized || _isUserScrubbing) return;

    final realDur = c.value.duration.inMilliseconds;
    if (realDur > 1000 && realDur != _lastKnownSourceDurationMs) {
      _lastKnownSourceDurationMs = realDur;
      if (_undoStack.isEmpty &&
          widget.clip.editSpec?['timeline_segments'] == null) {
        WidgetsBinding.instance.addPostFrameCallback((_) {
          if (mounted) {
            setState(_initFullTimelineSegments);
            _syncScrollToTime(_activeStartMs);
          }
        });
      }
    }

    final posMs = _toTimelineMs(c.value.position.inMilliseconds);

    if (c.value.isPlaying && _videoSegments.length > 1) {
      final sorted = List<_ClipSegment>.from(_videoSegments)
        ..sort((a, b) => a.startMs.compareTo(b.startMs));
      final inAnySegment = sorted.any(
        (s) => posMs >= s.startMs && posMs <= s.endMs,
      );
      if (!inAnySegment) {
        final nextSeg = sorted.where((s) => s.startMs > posMs).firstOrNull;
        final jumpTarget = nextSeg != null
            ? nextSeg.startMs
            : sorted.first.startMs;
        c.seekTo(Duration(milliseconds: _fromTimelineMs(jumpTarget)));
        return;
      }
    }

    if ((posMs - _localPlayheadMs.value).abs() >= 16) {
      _localPlayheadMs.value = posMs;
      _syncScrollToTime(posMs);
    }
  }

  void _throttledSeek(int timelineMs) {
    _localPlayheadMs.value = timelineMs;
    final now = DateTime.now().millisecondsSinceEpoch;
    if (now - _lastSeekEmitEpochMs >= 36) {
      _lastSeekEmitEpochMs = now;
      widget.onSeek(_fromTimelineMs(timelineMs));
    }
  }

  void _syncScrollToTime(int localMs) {
    if (!_scrollController.hasClients || _isUserScrubbing) return;
    final maxExtent = _scrollController.position.maxScrollExtent;
    final targetOffset = (localMs / 1000.0 * _pixelsPerSecond).clamp(
      0.0,
      maxExtent,
    );

    if ((_scrollController.offset - targetOffset).abs() > 0.5) {
      _isProgrammaticScroll = true;
      _scrollController.jumpTo(targetOffset);
      _isProgrammaticScroll = false;
    }
  }

  void _onUserScroll() {
    if (!_scrollController.hasClients ||
        _isProgrammaticScroll ||
        !_isUserScrubbing) {
      return;
    }
    final localMs = (_scrollController.offset / _pixelsPerSecond * 1000)
        .round()
        .clamp(0, _timelineDurationMs);

    _throttledSeek(localMs);
  }

  int _snap(int value, {String? ignoreSegmentId}) {
    final points = <int>[
      0,
      _localPlayheadMs.value,
      _toTimelineMs(widget.clip.startMs),
      _toTimelineMs(widget.clip.endMs),
      _timelineDurationMs,
    ];
    for (final list in [
      _videoSegments,
      _audioSegments,
      _textSegments,
      _effectSegments,
      _captionSegments,
    ]) {
      for (final seg in list) {
        if (seg.id != ignoreSegmentId) {
          points.add(seg.startMs);
          points.add(seg.endMs);
        }
      }
    }
    for (final point in points) {
      if ((value - point).abs() <= _snapMs) return point;
    }
    return value;
  }

  // ===========================================================================
  // FITUR CAPCUT: BEBAS TAMBAH, DUPLIKAT, EDIT, SPLIT, & HAPUS KOMPONEN APAPUN
  // ===========================================================================

  /// Menambahkan komponen baru secara bebas di posisi Playhead saat ini
  void _addSegmentAtPlayhead({
    required String type,
    String? customLabel,
    int defaultDurationMs = 6000,
  }) {
    _saveUndoSnapshot();
    final playhead = _localPlayheadMs.value.clamp(
      0,
      math.max(0, _timelineDurationMs - 1000),
    ).toInt();
    final end = (playhead + defaultDurationMs).clamp(
      playhead + _minClipDurationMs,
      _timelineDurationMs,
    ).toInt();
    final id = '${type}_${DateTime.now().microsecondsSinceEpoch}';

    setState(() {
      switch (type) {
        case 'video':
          final seg = _ClipSegment(
            id: id,
            label: customLabel ?? _clipTitle,
            startMs: playhead,
            endMs: end,
          );
          _videoSegments.add(seg);
          _selectedSegmentId = id;
          break;
        case 'audio':
          _audioMuted = false;
          final seg = _ClipSegment(
            id: id,
            label: customLabel ?? 'Audio / SFX Baru',
            startMs: playhead,
            endMs: end,
          );
          _audioSegments.add(seg);
          _selectedSegmentId = id;
          break;
        case 'text':
          _textVisible = true;
          final seg = _ClipSegment(
            id: id,
            label: customLabel ?? 'Teks Hook Baru',
            startMs: playhead,
            endMs: end,
          );
          _textSegments.add(seg);
          _selectedSegmentId = id;
          break;
        case 'effect':
          _effectEnabled = true;
          final seg = _ClipSegment(
            id: id,
            label: customLabel ?? _filterLabel,
            startMs: playhead,
            endMs: end,
          );
          _effectSegments.add(seg);
          _selectedSegmentId = id;
          break;
        case 'caption':
          _captionVisible = true;
          final seg = _ClipSegment(
            id: id,
            label: customLabel ?? _captionLabel,
            startMs: playhead,
            endMs: end,
          );
          _captionSegments.add(seg);
          _selectedSegmentId = id;
          break;
      }
    });

    _emitTimelineSync();
    if (type == 'video') _commitVideoTrimBounds();
  }

  /// Dialog tambah komponen kustom (Teks Hook, Audio/SFX, atau Efek Filter)
  Future<void> _showAddComponentDialog(String type) async {
    final textCtrl = TextEditingController(
      text: type == 'text'
          ? 'Teks Hook Keren!'
          : type == 'audio'
              ? 'SFX Whoosh / BGM'
              : type == 'effect'
                  ? 'Filter: Vibrant (80%)'
                  : type == 'caption'
                      ? _captionLabel
                      : _clipTitle,
    );
    double durationSec = 6.0;

    await showDialog<void>(
      context: context,
      builder: (ctx) => StatefulBuilder(
        builder: (context, setDialogState) => AlertDialog(
          backgroundColor: CfColors.surface,
          shape: RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(14),
            side: const BorderSide(color: CfColors.border),
          ),
          title: Text(
            'Tambah ${type.toUpperCase()} di Playhead (${_formatTimeMs(_fromTimelineMs(_localPlayheadMs.value))})',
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
              const Text(
                'Label / Isi Teks Komponen:',
                style: TextStyle(color: CfColors.textSecondary, fontSize: 12),
              ),
              const SizedBox(height: 6),
              TextField(
                controller: textCtrl,
                autofocus: true,
                style: const TextStyle(color: Colors.white, fontSize: 13),
                decoration: const InputDecoration(
                  hintText: 'Ketik nama atau isi teks...',
                ),
              ),
              const SizedBox(height: 14),
              Text(
                'Durasi Komponen: ${durationSec.toStringAsFixed(0)} detik',
                style: const TextStyle(
                  color: CfColors.textSecondary,
                  fontSize: 12,
                ),
              ),
              Slider(
                value: durationSec,
                min: 1.0,
                max: 30.0,
                divisions: 29,
                activeColor: CfColors.brand,
                onChanged: (v) => setDialogState(() => durationSec = v),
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
                final val = textCtrl.text.trim();
                Navigator.pop(ctx);
                _addSegmentAtPlayhead(
                  type: type,
                  customLabel: val.isNotEmpty ? val : null,
                  defaultDurationMs: (durationSec * 1000).round(),
                );
              },
              child: const Text('Tambahkan ke Timeline'),
            ),
          ],
        ),
      ),
    );
  }

  /// Edit / Ubah Nama segmen yang sedang dipilih (Double-tap atau klik tombol Edit)
  Future<void> _editSegmentDialog(_ClipSegment seg) async {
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
          decoration: const InputDecoration(
            labelText: 'Teks / Nama Segmen',
          ),
        ),
        actions: [
          TextButton(
            onPressed: () {
              Navigator.pop(ctx);
              _selectedSegmentId = seg.id;
              _deleteSelectedSegment();
            },
            child: const Text(
              'Hapus Segmen Ini',
              style: TextStyle(color: Colors.redAccent),
            ),
          ),
          ElevatedButton(
            style: ElevatedButton.styleFrom(
              backgroundColor: const Color(0xFF2563EB),
              foregroundColor: Colors.white,
            ),
            onPressed: () {
              final nextText = ctrl.text.trim();
              if (nextText.isNotEmpty) {
                _saveUndoSnapshot();
                setState(() => seg.label = nextText);
                _emitTimelineSync();
              }
              Navigator.pop(ctx);
            },
            child: const Text('Simpan'),
          ),
        ],
      ),
    );
  }

  /// Duplikat segmen yang sedang dipilih tepat setelah akhir segmen tersebut
  void _duplicateSelectedSegment() {
    if (_selectedSegmentId == null) return;
    for (final list in [
      _videoSegments,
      _audioSegments,
      _textSegments,
      _effectSegments,
      _captionSegments,
    ]) {
      final idx = list.indexWhere((s) => s.id == _selectedSegmentId);
      if (idx != -1) {
        _saveUndoSnapshot();
        final orig = list[idx];
        final prefix = orig.id.split('_').first;
        final newId = '${prefix}_${DateTime.now().microsecondsSinceEpoch}';
        final newStart = orig.endMs.clamp(
          0,
          math.max(0, _timelineDurationMs - _minClipDurationMs),
        ).toInt();
        final newEnd = (newStart + orig.durationMs).clamp(
          newStart + _minClipDurationMs,
          _timelineDurationMs,
        ).toInt();
        setState(() {
          list.insert(
            idx + 1,
            _ClipSegment(
              id: newId,
              label: '${orig.label} (Copy)',
              startMs: newStart,
              endMs: newEnd,
            ),
          );
          _selectedSegmentId = newId;
        });
        _emitTimelineSync();
        if (list == _videoSegments) _commitVideoTrimBounds();
        return;
      }
    }
  }

  /// Memotong (Split) segmen yang dipilih atau yang dilewati Playhead
  void _splitAtPlayhead() {
    final splitMs = _localPlayheadMs.value;
    final allLists = <List<_ClipSegment>>[
      _videoSegments,
      _audioSegments,
      _textSegments,
      _effectSegments,
      _captionSegments,
    ];

    // 1. Prioritaskan memotong segmen yang sedang dipilih pengguna
    for (final list in allLists) {
      final index = list.indexWhere((s) => s.id == _selectedSegmentId);
      if (index != -1) {
        final seg = list[index];
        if (splitMs > seg.startMs + _minClipDurationMs &&
            splitMs < seg.endMs - _minClipDurationMs) {
          _saveUndoSnapshot();
          _performSplitOnList(list, index, splitMs, selectNew: true);
          _emitTimelineSync();
          return;
        }
      }
    }

    // 2. Jika tidak ada yang cocok, potong semua segmen yang melintasi garis Playhead
    bool anySplit = false;
    for (final list in allLists) {
      final idx = list.indexWhere(
        (s) =>
            splitMs > s.startMs + _minClipDurationMs &&
            splitMs < s.endMs - _minClipDurationMs,
      );
      if (idx != -1) {
        if (!anySplit) {
          _saveUndoSnapshot();
          anySplit = true;
        }
        _performSplitOnList(
          list,
          idx,
          splitMs,
          selectNew: list == _videoSegments,
        );
      }
    }
    if (anySplit) _emitTimelineSync();
  }

  void _performSplitOnList(
    List<_ClipSegment> list,
    int index,
    int splitMs, {
    bool selectNew = false,
  }) {
    final seg = list[index];
    final originalEnd = seg.endMs;
    final prefix = seg.id.split('_').first;
    final newId =
        '${prefix}_${DateTime.now().microsecondsSinceEpoch}_${index + 1}';
    final baseTitle = seg.label.replaceAll(RegExp(r'\s*\(Part \d+\)$'), '');

    setState(() {
      seg.endMs = splitMs;
      seg.label = '$baseTitle (Part ${index + 1})';
      list.insert(
        index + 1,
        _ClipSegment(
          id: newId,
          label: '$baseTitle (Part ${index + 2})',
          startMs: splitMs,
          endMs: originalEnd,
        ),
      );
      if (selectNew) _selectedSegmentId = newId;
    });
  }

  /// Menghapus BEBAS segmen APAPUN yang sedang dipilih tanpa batasan jumlah!
  void _deleteSelectedSegment() {
    if (_selectedSegmentId == null) return;
    _saveUndoSnapshot();

    setState(() {
      _videoSegments.removeWhere((s) => s.id == _selectedSegmentId);
      _audioSegments.removeWhere((s) => s.id == _selectedSegmentId);
      _textSegments.removeWhere((s) => s.id == _selectedSegmentId);
      _effectSegments.removeWhere((s) => s.id == _selectedSegmentId);
      _captionSegments.removeWhere((s) => s.id == _selectedSegmentId);

      // Pilih segmen lain yang masih tersisa secara otomatis
      final remaining = [
        ..._videoSegments,
        ..._textSegments,
        ..._audioSegments,
        ..._effectSegments,
        ..._captionSegments,
      ];
      _selectedSegmentId = remaining.isNotEmpty ? remaining.first.id : null;
    });

    _emitTimelineSync();
    if (_videoSegments.isNotEmpty) {
      _commitVideoTrimBounds();
    }
  }

  void _commitVideoTrimBounds() {
    if (_videoSegments.isEmpty) return;
    final minStart = _videoSegments
        .map((s) => s.startMs)
        .reduce(math.min)
        .clamp(0, _timelineDurationMs)
        .toInt();
    final maxEnd = _videoSegments
        .map((s) => s.endMs)
        .reduce(math.max)
        .clamp(0, _timelineDurationMs)
        .toInt();

    final outStart = _fromTimelineMs(minStart);
    final outEnd = _fromTimelineMs(maxEnd);
    if (outEnd - outStart >= 1000) {
      widget.onTrim(outStart, outEnd);
    }
  }

  @override
  Widget build(BuildContext context) {
    final timelineWidth = math.max(
      _timelineDurationMs / 1000.0 * _pixelsPerSecond,
      120.0,
    );
    final totalHeight = widget.showTracks ? 332.0 : 104.0;
    final dbStartDisp = _fromTimelineMs(_activeStartMs);
    final dbEndDisp = _fromTimelineMs(_activeEndMs);
    final clipDurSec = ((dbEndDisp - dbStartDisp) / 1000).round();

    return Focus(
      focusNode: _keyboardFocusNode,
      onKeyEvent: (node, event) {
        if (event is KeyDownEvent) {
          if (event.logicalKey == LogicalKeyboardKey.delete ||
              event.logicalKey == LogicalKeyboardKey.backspace) {
            _deleteSelectedSegment();
            return KeyEventResult.handled;
          }
        }
        return KeyEventResult.ignored;
      },
      child: ExcludeSemantics(
        child: Material(
          color: Colors.transparent,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              // 1. Header Toolbar CapCut (Scrollable Horizontal agar bebas overflow & memuat tombol + Tambah Bebas)
              SizedBox(
                height: 34,
                child: SingleChildScrollView(
                  scrollDirection: Axis.horizontal,
                  padding: const EdgeInsets.symmetric(horizontal: 6),
                  child: Row(
                    children: [
                      // Badge IN - OUT Klip
                      InkWell(
                        onTap: () {
                          final targetLocal = _activeStartMs;
                          _localPlayheadMs.value = targetLocal;
                          _syncScrollToTime(targetLocal);
                          widget.onSeek(_fromTimelineMs(targetLocal));
                        },
                        borderRadius: BorderRadius.circular(6),
                        child: Container(
                          padding: const EdgeInsets.symmetric(
                            horizontal: 8,
                            vertical: 4,
                          ),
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
                                'IN ${_formatTimeMs(dbStartDisp)} - OUT ${_formatTimeMs(dbEndDisp)} (${clipDurSec}s)',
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

                      // Tombol Split
                      _toolbarActionChip(
                        icon: Icons.content_cut,
                        label: 'Split',
                        iconColor: CfColors.selection,
                        onTap: _splitAtPlayhead,
                      ),
                      const SizedBox(width: 6),

                      // Tombol Hapus Bebas (Aktif untuk SEMUA komponen yang dipilih!)
                      _toolbarActionChip(
                        icon: Icons.delete_forever_rounded,
                        label: 'Hapus',
                        iconColor: Colors.redAccent,
                        bgColor: Colors.red.withValues(alpha: 0.16),
                        borderColor: Colors.redAccent.withValues(alpha: 0.5),
                        onTap: _selectedSegmentId != null
                            ? _deleteSelectedSegment
                            : null,
                      ),
                      const SizedBox(width: 6),

                      // Tombol Duplikat
                      _toolbarActionChip(
                        icon: Icons.copy_rounded,
                        label: 'Duplikat',
                        iconColor: Colors.cyanAccent,
                        onTap: _selectedSegmentId != null
                            ? _duplicateSelectedSegment
                            : null,
                      ),
                      const SizedBox(width: 8),
                      Container(width: 1, height: 18, color: CfColors.border),
                      const SizedBox(width: 8),

                      // Deretan Tombol "+ Tambah Bebas" ala CapCut
                      _toolbarActionChip(
                        icon: Icons.add,
                        label: 'Teks',
                        iconColor: const Color(0xFF22B866),
                        onTap: () => _showAddComponentDialog('text'),
                      ),
                      const SizedBox(width: 5),
                      _toolbarActionChip(
                        icon: Icons.add,
                        label: 'Audio',
                        iconColor: const Color(0xFFA27CF4),
                        onTap: () => _showAddComponentDialog('audio'),
                      ),
                      const SizedBox(width: 5),
                      _toolbarActionChip(
                        icon: Icons.add,
                        label: 'Efek',
                        iconColor: const Color(0xFFF2456C),
                        onTap: () => _showAddComponentDialog('effect'),
                      ),
                      const SizedBox(width: 5),
                      _toolbarActionChip(
                        icon: Icons.add,
                        label: 'Caption',
                        iconColor: const Color(0xFF169DDF),
                        onTap: () => _addSegmentAtPlayhead(type: 'caption'),
                      ),
                      const SizedBox(width: 5),
                      _toolbarActionChip(
                        icon: Icons.add,
                        label: 'Video',
                        iconColor: CfColors.selection,
                        onTap: () => _addSegmentAtPlayhead(
                          type: 'video',
                          defaultDurationMs: 10000,
                        ),
                      ),
                      const SizedBox(width: 8),
                      Container(width: 1, height: 18, color: CfColors.border),
                      const SizedBox(width: 6),

                      // Undo & Redo
                      IconButton(
                        icon: const Icon(Icons.undo, size: 15),
                        constraints: const BoxConstraints(),
                        padding: const EdgeInsets.all(4),
                        tooltip: 'Undo',
                        onPressed: _undoStack.isNotEmpty ? _undo : null,
                      ),
                      IconButton(
                        icon: const Icon(Icons.redo, size: 15),
                        constraints: const BoxConstraints(),
                        padding: const EdgeInsets.all(4),
                        tooltip: 'Redo',
                        onPressed: _redoStack.isNotEmpty ? _redo : null,
                      ),
                      TextButton(
                        onPressed: () {
                          final box = context.findRenderObject() as RenderBox?;
                          final width = (box?.size.width ?? 600) * 0.65;
                          final clipSpanSec = math.max(
                            (_activeEndMs - _activeStartMs) / 1000.0,
                            5.0,
                          );
                          setState(
                            () => _pixelsPerSecond = (width / clipSpanSec)
                                .clamp(_minScale, _maxScale),
                          );
                          WidgetsBinding.instance.addPostFrameCallback((_) {
                            _syncScrollToTime(_activeStartMs);
                          });
                        },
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
                        onPressed: () => setState(
                          () => _pixelsPerSecond = (_pixelsPerSecond - 8).clamp(
                            _minScale,
                            _maxScale,
                          ),
                        ),
                      ),
                      IconButton(
                        icon: const Icon(Icons.add, size: 14),
                        constraints: const BoxConstraints(),
                        padding: const EdgeInsets.symmetric(horizontal: 4),
                        onPressed: () => setState(
                          () => _pixelsPerSecond = (_pixelsPerSecond + 8).clamp(
                            _minScale,
                            _maxScale,
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
              ),

              // 2. Kanvas Utama Timeline CapCut
              SizedBox(
                height: totalHeight,
                child: LayoutBuilder(
                  builder: (context, constraints) {
                    final sidePadding = constraints.maxWidth / 2;
                    final contentWidth = timelineWidth + sidePadding * 2;
                    final playheadX = constraints.maxWidth / 2;

                    return Listener(
                      onPointerDown: (_) {
                        _keyboardFocusNode.requestFocus();
                        _isUserScrubbing = true;
                        if (widget.videoController?.value.isPlaying == true) {
                          widget.videoController?.pause();
                        }
                      },
                      onPointerUp: (_) => _isUserScrubbing = false,
                      onPointerCancel: (_) => _isUserScrubbing = false,
                      onPointerSignal: (event) {
                        if (event is PointerScrollEvent &&
                            _scrollController.hasClients) {
                          _isUserScrubbing = true;
                          final newOffset =
                              (_scrollController.offset + event.scrollDelta.dy)
                                  .clamp(
                            0.0,
                            _scrollController.position.maxScrollExtent,
                          );
                          _scrollController.jumpTo(newOffset);
                          _onUserScroll();
                          _isUserScrubbing = false;
                        }
                      },
                      child: Stack(
                        children: [
                          ScrollConfiguration(
                            behavior: ScrollConfiguration.of(context).copyWith(
                              dragDevices: {
                                PointerDeviceKind.touch,
                                PointerDeviceKind.mouse,
                                PointerDeviceKind.trackpad,
                              },
                            ),
                            child: NotificationListener<ScrollNotification>(
                              onNotification: (notification) {
                                if (notification is ScrollStartNotification &&
                                    notification.dragDetails != null) {
                                  _isUserScrubbing = true;
                                } else if (notification
                                    is ScrollEndNotification) {
                                  _isUserScrubbing = false;
                                }
                                return false;
                              },
                              child: SingleChildScrollView(
                                controller: _scrollController,
                                scrollDirection: Axis.horizontal,
                                physics: const ClampingScrollPhysics(),
                                child: RepaintBoundary(
                                  child: SizedBox(
                                    width: contentWidth,
                                    height: totalHeight,
                                    child: Stack(
                                      children: [
                                        // A. Penggaris Waktu
                                        Positioned.fill(
                                          child: CustomPaint(
                                            painter: _CapCutRulerPainter(
                                              durationMs: _timelineDurationMs,
                                              pixelsPerSecond: _pixelsPerSecond,
                                              timelineOffset: sidePadding,
                                              activeStartMs: _activeStartMs,
                                              activeEndMs: _activeEndMs,
                                              displayOffsetMs: _baseOffsetMs,
                                              existingClipRanges:
                                                  _existingClipRanges,
                                            ),
                                          ),
                                        ),

                                        // B. Baris Filmstrip Video
                                        _buildFilmstripSegmentsRow(
                                          sidePadding: sidePadding,
                                          timelineWidth: timelineWidth,
                                        ),

                                        // C. Kelima Baris Track Multi-Klip (Dilengkapi Slot Tambah Saat Kosong)
                                        if (widget.showTracks) ...[
                                          // Track 1: Video Utama
                                          _buildSegmentTrackRow(
                                            top: 84,
                                            height: 40,
                                            trackType: 'video',
                                            emptyPrompt:
                                                '+ Klik untuk tambah Klip Video di Playhead',
                                            segments: _videoSegments,
                                            sidePadding: sidePadding,
                                            trackColor: CfColors.surfaceHigh,
                                            borderColor: CfColors.selection,
                                            textColor: Colors.white,
                                            leadingIcon:
                                                Icons.movie_creation_outlined,
                                            isPrimaryVideoTrack: true,
                                            tabIndexOnTap: 0,
                                            onChanged: () {
                                              _emitTimelineSync();
                                              _commitVideoTrimBounds();
                                            },
                                          ),

                                          // Track 2: Audio Master / BGM
                                          _buildSegmentTrackRow(
                                            top: 132,
                                            height: 36,
                                            trackType: 'audio',
                                            emptyPrompt:
                                                '+ Klik untuk tambah Audio / BGM di Playhead',
                                            segments: _audioSegments,
                                            sidePadding: sidePadding,
                                            trackColor: _audioMuted
                                                ? CfTrackColors.standard.audio
                                                    .withValues(alpha: 0.35)
                                                : CfTrackColors.standard.audio,
                                            borderColor: Colors.white24,
                                            textColor: CfColors.onAccent,
                                            leadingIcon: Icons.music_note,
                                            trailingIcon: _audioMuted
                                                ? Icons.volume_off
                                                : Icons.volume_up,
                                            tabIndexOnTap: 1,
                                            onTrailingTap: () {
                                              setState(
                                                () =>
                                                    _audioMuted = !_audioMuted,
                                              );
                                              _emitTimelineSync();
                                            },
                                            onChanged: _emitTimelineSync,
                                          ),

                                          // Track 3: Hook Headline / Teks
                                          _buildSegmentTrackRow(
                                            top: 176,
                                            height: 36,
                                            trackType: 'text',
                                            emptyPrompt:
                                                '+ Klik untuk tambah Teks / Hook di Playhead',
                                            segments: _textSegments,
                                            sidePadding: sidePadding,
                                            trackColor: _textVisible
                                                ? CfTrackColors.standard.text
                                                : CfTrackColors.standard.text
                                                    .withValues(alpha: 0.35),
                                            borderColor: Colors.white,
                                            textColor: CfColors.onAccent,
                                            leadingIcon: Icons.text_fields,
                                            trailingIcon: _textVisible
                                                ? Icons.visibility_outlined
                                                : Icons.visibility_off_outlined,
                                            tabIndexOnTap: 2,
                                            onTrailingTap: () {
                                              setState(
                                                () => _textVisible =
                                                    !_textVisible,
                                              );
                                              _emitTimelineSync();
                                            },
                                            onChanged: _emitTimelineSync,
                                          ),

                                          // Track 4: Filter & Efek
                                          _buildSegmentTrackRow(
                                            top: 220,
                                            height: 36,
                                            trackType: 'effect',
                                            emptyPrompt:
                                                '+ Klik untuk tambah Efek Filter di Playhead',
                                            segments: _effectSegments,
                                            sidePadding: sidePadding,
                                            trackColor: _effectEnabled
                                                ? CfTrackColors.standard.effect
                                                : CfTrackColors.standard.effect
                                                    .withValues(alpha: 0.35),
                                            borderColor: Colors.white24,
                                            textColor: CfColors.onAccent,
                                            leadingIcon: Icons.auto_fix_high,
                                            trailingIcon: _effectEnabled
                                                ? Icons.visibility_outlined
                                                : Icons.visibility_off_outlined,
                                            tabIndexOnTap: 3,
                                            onTrailingTap: () {
                                              setState(
                                                () => _effectEnabled =
                                                    !_effectEnabled,
                                              );
                                              _emitTimelineSync();
                                            },
                                            onChanged: _emitTimelineSync,
                                          ),

                                          // Track 5: Captions CapCut
                                          _buildSegmentTrackRow(
                                            top: 264,
                                            height: 36,
                                            trackType: 'caption',
                                            emptyPrompt:
                                                '+ Klik untuk tambah Auto-Captions di Playhead',
                                            segments: _captionSegments,
                                            sidePadding: sidePadding,
                                            trackColor: _captionVisible
                                                ? CfTrackColors.standard.caption
                                                : CfTrackColors.standard.caption
                                                    .withValues(alpha: 0.35),
                                            borderColor: Colors.white24,
                                            textColor: CfColors.onAccent,
                                            leadingIcon:
                                                Icons.closed_caption_outlined,
                                            trailingIcon: _captionVisible
                                                ? Icons.visibility_outlined
                                                : Icons.visibility_off_outlined,
                                            tabIndexOnTap: 5,
                                            onTrailingTap: () {
                                              setState(
                                                () => _captionVisible =
                                                    !_captionVisible,
                                              );
                                              _emitTimelineSync();
                                            },
                                            onChanged: _emitTimelineSync,
                                          ),
                                        ],
                                      ],
                                    ),
                                  ),
                                ),
                              ),
                            ),
                          ),

                          // D. Garis Playhead Tengah Statis
                          Positioned(
                            left: playheadX - 1,
                            top: 0,
                            bottom: 0,
                            child: IgnorePointer(
                              child: Container(width: 2, color: Colors.white),
                            ),
                          ),
                          Positioned(
                            left: playheadX - 9,
                            top: 6,
                            child: IgnorePointer(
                              child: Container(
                                width: 18,
                                height: 46,
                                decoration: BoxDecoration(
                                  color: CfColors.selection.withValues(
                                    alpha: 0.88,
                                  ),
                                  borderRadius: BorderRadius.circular(4),
                                ),
                                child: Center(
                                  child: Container(
                                    width: 2,
                                    height: 34,
                                    color: Colors.black87,
                                  ),
                                ),
                              ),
                            ),
                          ),
                          Positioned(
                            left: playheadX - 24,
                            top: 56,
                            child: IgnorePointer(
                              child: ValueListenableBuilder<int>(
                                valueListenable: _localPlayheadMs,
                                builder: (context, currentLocalMs, _) {
                                  return Container(
                                    width: 48,
                                    height: 18,
                                    alignment: Alignment.center,
                                    decoration: BoxDecoration(
                                      color: Colors.white,
                                      borderRadius: BorderRadius.circular(4),
                                    ),
                                    child: Text(
                                      _formatTimeMs(
                                        _fromTimelineMs(currentLocalMs),
                                      ),
                                      style: const TextStyle(
                                        color: Colors.black,
                                        fontSize: 10,
                                        fontWeight: FontWeight.w800,
                                        fontFamily: 'GeistMono',
                                      ),
                                    ),
                                  );
                                },
                              ),
                            ),
                          ),
                        ],
                      ),
                    );
                  },
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }

  Widget _toolbarActionChip({
    required IconData icon,
    required String label,
    required Color iconColor,
    Color? bgColor,
    Color? borderColor,
    VoidCallback? onTap,
  }) {
    final enabled = onTap != null;
    return InkWell(
      onTap: onTap,
      borderRadius: BorderRadius.circular(6),
      child: Opacity(
        opacity: enabled ? 1.0 : 0.35,
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 4),
          decoration: BoxDecoration(
            color: bgColor ?? CfColors.surfaceHigh,
            borderRadius: BorderRadius.circular(6),
            border: Border.all(color: borderColor ?? CfColors.border),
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

  Widget _buildFilmstripSegmentsRow({
    required double sidePadding,
    required double timelineWidth,
  }) {
    final controller = widget.videoController;
    final hasVideo = controller != null && controller.value.isInitialized;

    return Stack(
      children: [
        Positioned(
          left: sidePadding,
          top: 6,
          width: timelineWidth,
          height: 46,
          child: Container(
            decoration: BoxDecoration(
              color: const Color(0xFF121215),
              borderRadius: BorderRadius.all(CfRadius.sm),
              border: Border.all(color: Colors.white12),
            ),
          ),
        ),
        ..._videoSegments.map((seg) {
          final isSelected = seg.id == _selectedSegmentId;
          final leftPx = sidePadding + seg.startMs / 1000.0 * _pixelsPerSecond;
          final widthPx = math.max(
            seg.durationMs / 1000.0 * _pixelsPerSecond,
            28.0,
          );
          final int markerCount = math.min((widthPx / 54).ceil(), 12);

          return Positioned(
            left: leftPx,
            top: 6,
            width: widthPx,
            height: 46,
            child: GestureDetector(
              behavior: HitTestBehavior.opaque,
              onTap: () {
                _keyboardFocusNode.requestFocus();
                setState(() => _selectedSegmentId = seg.id);
                widget.onTrackTap?.call(0);
              },
              onDoubleTap: () => _editSegmentDialog(seg),
              onHorizontalDragStart: (_) {
                _isUserScrubbing = true;
                _saveUndoSnapshot();
                setState(() => _selectedSegmentId = seg.id);
              },
              onHorizontalDragUpdate: (details) {
                final deltaMs = (details.delta.dx / _pixelsPerSecond * 1000)
                    .round();
                final dur = seg.durationMs;
                final newStart = _snap(
                  (seg.startMs + deltaMs).clamp(0, _timelineDurationMs - dur).toInt(),
                  ignoreSegmentId: seg.id,
                );
                setState(() {
                  seg.startMs = newStart;
                  seg.endMs = newStart + dur;
                });
                _throttledSeek(newStart);
              },
              onHorizontalDragEnd: (_) {
                _isUserScrubbing = false;
                _emitTimelineSync();
                _commitVideoTrimBounds();
              },
              child: Container(
                decoration: BoxDecoration(
                  color: const Color(0xFF18181B),
                  borderRadius: BorderRadius.all(CfRadius.sm),
                  border: Border.all(
                    color: isSelected ? CfColors.selection : Colors.white54,
                    width: isSelected ? 2.2 : 1.2,
                  ),
                ),
                clipBehavior: ui.Clip.antiAlias,
                child: Stack(
                  fit: StackFit.expand,
                  children: [
                    if (hasVideo)
                      IgnorePointer(
                        child: FittedBox(
                          fit: BoxFit.cover,
                          clipBehavior: ui.Clip.hardEdge,
                          child: SizedBox(
                            width: controller.value.size.width,
                            height: controller.value.size.height,
                            child: VideoPlayer(controller),
                          ),
                        ),
                      ),
                    Row(
                      children: List.generate(
                        markerCount,
                        (_) => Expanded(
                          child: Container(
                            decoration: BoxDecoration(
                              border: Border(
                                right: BorderSide(
                                  color: Colors.black.withValues(alpha: 0.45),
                                  width: 1.5,
                                ),
                              ),
                            ),
                          ),
                        ),
                      ),
                    ),
                    Positioned(
                      left: 16,
                      bottom: 2,
                      child: Container(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 4,
                          vertical: 1,
                        ),
                        decoration: BoxDecoration(
                          color: Colors.black.withValues(alpha: 0.72),
                          borderRadius: BorderRadius.circular(3),
                        ),
                        child: Text(
                          'IN ${_formatTimeMs(_fromTimelineMs(seg.startMs))}',
                          style: const TextStyle(
                            color: CfColors.selection,
                            fontSize: 8,
                            fontWeight: FontWeight.bold,
                            fontFamily: 'GeistMono',
                          ),
                        ),
                      ),
                    ),
                  ],
                ),
              ),
            ),
          );
        }),
      ],
    );
  }

  Widget _buildSegmentTrackRow({
    required double top,
    required double height,
    required String trackType,
    required String emptyPrompt,
    required List<_ClipSegment> segments,
    required double sidePadding,
    required Color trackColor,
    required Color borderColor,
    required Color textColor,
    required IconData leadingIcon,
    IconData? trailingIcon,
    VoidCallback? onTrailingTap,
    bool isPrimaryVideoTrack = false,
    int? tabIndexOnTap,
    VoidCallback? onChanged,
  }) {
    // Jika semua segmen pada track ini telah dihapus, tampilkan tombol "+ Tambah" di jalur track
    if (segments.isEmpty) {
      final slotStartPx =
          sidePadding + (_activeStartMs / 1000.0 * _pixelsPerSecond);
      final slotWidthPx = math.max(
        (_activeEndMs - _activeStartMs) / 1000.0 * _pixelsPerSecond,
        180.0,
      );
      return Positioned(
        left: slotStartPx,
        top: top,
        width: slotWidthPx,
        height: height,
        child: InkWell(
          onTap: () => trackType == 'text' ||
                  trackType == 'audio' ||
                  trackType == 'effect'
              ? _showAddComponentDialog(trackType)
              : _addSegmentAtPlayhead(type: trackType),
          borderRadius: BorderRadius.all(CfRadius.sm),
          child: Container(
            decoration: BoxDecoration(
              color: Colors.white.withValues(alpha: 0.04),
              borderRadius: BorderRadius.all(CfRadius.sm),
              border: Border.all(
                color: Colors.white24,
                style: BorderStyle.solid,
              ),
            ),
            child: Center(
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Icon(leadingIcon, size: 13, color: CfColors.textTertiary),
                  const SizedBox(width: 6),
                  Flexible(
                    child: Text(
                      emptyPrompt,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: const TextStyle(
                        color: CfColors.textTertiary,
                        fontSize: 10.5,
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                  ),
                ],
              ),
            ),
          ),
        ),
      );
    }

    return Stack(
      children: segments.map((seg) {
        final isSelected = seg.id == _selectedSegmentId;
        final leftPx = sidePadding + seg.startMs / 1000.0 * _pixelsPerSecond;
        final widthPx = math.max(
          seg.durationMs / 1000.0 * _pixelsPerSecond,
          36.0,
        );

        return Positioned(
          left: leftPx,
          top: top,
          width: widthPx,
          height: height,
          child: GestureDetector(
            behavior: HitTestBehavior.opaque,
            onTap: () {
              _keyboardFocusNode.requestFocus();
              setState(() => _selectedSegmentId = seg.id);
              if (tabIndexOnTap != null) {
                widget.onTrackTap?.call(tabIndexOnTap);
              }
            },
            onDoubleTap: () => _editSegmentDialog(seg),
            onHorizontalDragStart: (_) {
              _isUserScrubbing = true;
              _saveUndoSnapshot();
              setState(() => _selectedSegmentId = seg.id);
            },
            onHorizontalDragUpdate: (details) {
              final deltaMs = (details.delta.dx / _pixelsPerSecond * 1000)
                  .round();
              final duration = seg.durationMs;
              final newStart = _snap(
                (seg.startMs + deltaMs).clamp(
                  0,
                  _timelineDurationMs - duration,
                ).toInt(),
                ignoreSegmentId: seg.id,
              );
              setState(() {
                seg.startMs = newStart;
                seg.endMs = newStart + duration;
              });
              if (isPrimaryVideoTrack) _throttledSeek(newStart);
            },
            onHorizontalDragEnd: (_) {
              _isUserScrubbing = false;
              onChanged?.call();
            },
            child: Container(
              decoration: BoxDecoration(
                color: trackColor,
                borderRadius: BorderRadius.all(CfRadius.sm),
                border: Border.all(
                  color: isSelected ? CfColors.selection : borderColor,
                  width: isSelected ? 2.0 : 1.0,
                ),
              ),
              child: Stack(
                children: [
                  Padding(
                    padding: EdgeInsets.symmetric(
                      horizontal: isSelected ? 18.0 : 10.0,
                    ),
                    child: Center(
                      child: Row(
                        children: [
                          Icon(
                            leadingIcon,
                            size: 13,
                            color: isPrimaryVideoTrack
                                ? CfColors.selection
                                : textColor,
                          ),
                          const SizedBox(width: 5),
                          Expanded(
                            child: Text(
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
                          // Tombol Edit Cepat (Pensil)
                          if (isSelected && widthPx > 95)
                            GestureDetector(
                              onTap: () => _editSegmentDialog(seg),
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
                          // Tombol Visibility / Mute
                          if (trailingIcon != null && widthPx > 115)
                            GestureDetector(
                              onTap: onTrailingTap,
                              child: Padding(
                                padding: const EdgeInsets.symmetric(
                                  horizontal: 3,
                                ),
                                child: Icon(
                                  trailingIcon,
                                  size: 13,
                                  color: textColor,
                                ),
                              ),
                            ),
                          // Tombol Hapus Langsung (X) pada Segmen Apapun!
                          if (widthPx > 65)
                            GestureDetector(
                              onTap: () {
                                _selectedSegmentId = seg.id;
                                _deleteSelectedSegment();
                              },
                              child: Container(
                                margin: const EdgeInsets.only(left: 3),
                                padding: const EdgeInsets.all(2),
                                decoration: BoxDecoration(
                                  color: Colors.black.withValues(alpha: 0.35),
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
                  ),

                  // Handle Trim Kiri (<)
                  if (isSelected)
                    Positioned(
                      left: 0,
                      top: 0,
                      bottom: 0,
                      width: 14,
                      child: GestureDetector(
                        behavior: HitTestBehavior.opaque,
                        onHorizontalDragStart: (_) {
                          _isUserScrubbing = true;
                          _saveUndoSnapshot();
                        },
                        onHorizontalDragUpdate: (details) {
                          final deltaMs =
                              (details.delta.dx / _pixelsPerSecond * 1000)
                                  .round();
                          final newStart = _snap(
                            (seg.startMs + deltaMs).clamp(
                              0,
                              seg.endMs - _minClipDurationMs,
                            ).toInt(),
                            ignoreSegmentId: seg.id,
                          );
                          setState(() => seg.startMs = newStart);
                          if (isPrimaryVideoTrack) _throttledSeek(newStart);
                        },
                        onHorizontalDragEnd: (_) {
                          _isUserScrubbing = false;
                          onChanged?.call();
                        },
                        child: Container(
                          decoration: const BoxDecoration(
                            color: CfColors.selection,
                            borderRadius: BorderRadius.horizontal(
                              left: Radius.circular(5),
                            ),
                          ),
                          child: const Icon(
                            Icons.chevron_left,
                            size: 12,
                            color: CfColors.onAccent,
                          ),
                        ),
                      ),
                    ),

                  // Handle Trim Kanan (>)
                  if (isSelected)
                    Positioned(
                      right: 0,
                      top: 0,
                      bottom: 0,
                      width: 14,
                      child: GestureDetector(
                        behavior: HitTestBehavior.opaque,
                        onHorizontalDragStart: (_) {
                          _isUserScrubbing = true;
                          _saveUndoSnapshot();
                        },
                        onHorizontalDragUpdate: (details) {
                          final deltaMs =
                              (details.delta.dx / _pixelsPerSecond * 1000)
                                  .round();
                          final newEnd = _snap(
                            (seg.endMs + deltaMs).clamp(
                              seg.startMs + _minClipDurationMs,
                              _timelineDurationMs,
                            ).toInt(),
                            ignoreSegmentId: seg.id,
                          );
                          setState(() => seg.endMs = newEnd);
                          if (isPrimaryVideoTrack) _throttledSeek(newEnd);
                        },
                        onHorizontalDragEnd: (_) {
                          _isUserScrubbing = false;
                          onChanged?.call();
                        },
                        child: Container(
                          decoration: const BoxDecoration(
                            color: CfColors.selection,
                            borderRadius: BorderRadius.horizontal(
                              right: Radius.circular(5),
                            ),
                          ),
                          child: const Icon(
                            Icons.chevron_right,
                            size: 12,
                            color: CfColors.onAccent,
                          ),
                        ),
                      ),
                    ),
                ],
              ),
            ),
          ),
        );
      }).toList(),
    );
  }

  String _formatTimeMs(int milliseconds) {
    final totalSeconds = (milliseconds / 1000).floor().clamp(0, 360000);
    final minutes = (totalSeconds ~/ 60).toString().padLeft(2, '0');
    final remainder = (totalSeconds % 60).toString().padLeft(2, '0');
    return '$minutes:$remainder';
  }
}

class _CapCutRulerPainter extends CustomPainter {
  const _CapCutRulerPainter({
    required this.durationMs,
    required this.pixelsPerSecond,
    required this.timelineOffset,
    required this.activeStartMs,
    required this.activeEndMs,
    this.displayOffsetMs = 0,
    required this.existingClipRanges,
  });

  final int durationMs;
  final double pixelsPerSecond;
  final double timelineOffset;
  final int activeStartMs;
  final int activeEndMs;
  final int displayOffsetMs;
  final List<List<int>> existingClipRanges;

  @override
  void paint(Canvas canvas, Size size) {
    final tickPaint = Paint()..color = CfColors.borderStrong;
    final subtleGridPaint = Paint()
      ..color = CfColors.border.withValues(alpha: 0.22);
    final activeStartX =
        timelineOffset + activeStartMs / 1000.0 * pixelsPerSecond;
    final activeEndX = timelineOffset + activeEndMs / 1000.0 * pixelsPerSecond;

    canvas.drawRect(
      Rect.fromLTRB(timelineOffset, 54, activeStartX, size.height),
      Paint()..color = Colors.black.withValues(alpha: 0.28),
    );
    canvas.drawRect(
      Rect.fromLTRB(activeEndX, 54, timelineOffset + size.width, size.height),
      Paint()..color = Colors.black.withValues(alpha: 0.28),
    );
    canvas.drawRect(
      Rect.fromLTRB(activeStartX, 54, activeEndX, size.height),
      Paint()
        ..color = CfColors.selection.withValues(alpha: 0.16)
        ..style = PaintingStyle.fill,
    );

    final boundaryPaint = Paint()
      ..color = CfColors.selection
      ..strokeWidth = 1.5;
    canvas.drawLine(
      Offset(activeStartX, 0),
      Offset(activeStartX, size.height),
      boundaryPaint,
    );
    canvas.drawLine(
      Offset(activeEndX, 0),
      Offset(activeEndX, size.height),
      boundaryPaint,
    );

    final otherClipPaint = Paint()
      ..color = CfColors.brand.withValues(alpha: 0.45)
      ..strokeWidth = 2;
    for (final range in existingClipRanges) {
      final startX = timelineOffset + range[0] / 1000.0 * pixelsPerSecond;
      final endX = timelineOffset + range[1] / 1000.0 * pixelsPerSecond;
      canvas.drawLine(Offset(startX, 54), Offset(startX, 78), otherClipPaint);
      canvas.drawLine(Offset(endX, 54), Offset(endX, 78), otherClipPaint);
    }

    final int totalSecs = (durationMs / 1000).ceil();
    final int labelStep = pixelsPerSecond < 20
        ? 15
        : (pixelsPerSecond < 35 ? 10 : (pixelsPerSecond < 60 ? 5 : 2));

    for (var second = 0; second <= totalSecs; second++) {
      final x = timelineOffset + second * pixelsPerSecond;
      canvas.drawLine(Offset(x, 78), Offset(x, size.height), subtleGridPaint);

      if (second % labelStep == 0 || second == totalSecs) {
        canvas.drawLine(Offset(x, 56), Offset(x, 62), tickPaint);
        final displaySec = second + (displayOffsetMs ~/ 1000);
        final text = TextPainter(
          text: TextSpan(
            text: _formatTime(displaySec),
            style: const TextStyle(
              color: CfColors.textTertiary,
              fontSize: 10,
              fontFamily: 'GeistMono',
            ),
          ),
          textDirection: TextDirection.ltr,
        )..layout();
        text.paint(canvas, Offset(x - (text.width / 2), 62));
      }
    }
  }

  String _formatTime(int seconds) {
    final minutes = (seconds ~/ 60).toString().padLeft(2, '0');
    final remainder = (seconds % 60).toString().padLeft(2, '0');
    return '$minutes:$remainder';
  }

  @override
  bool shouldRepaint(covariant _CapCutRulerPainter oldDelegate) =>
      durationMs != oldDelegate.durationMs ||
      pixelsPerSecond != oldDelegate.pixelsPerSecond ||
      timelineOffset != oldDelegate.timelineOffset ||
      activeStartMs != oldDelegate.activeStartMs ||
      activeEndMs != oldDelegate.activeEndMs ||
      existingClipRanges != oldDelegate.existingClipRanges;
}
