// Satu-satunya pemilik VideoPlayerController untuk Review dan Editor.
// Memperbaiki: loop memakai rentang usang, seek menumpuk, controller dibuat
// ulang tiap trim, dan playhead tersendat (position hanya update berkala).
import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/foundation.dart';
import 'package:video_player/video_player.dart';

import 'trim_math.dart';

typedef VideoControllerFactory = VideoPlayerController Function();

class ClipPlaybackController extends ChangeNotifier {
  VideoPlayerController? _video;
  String? _sourceKey;
  ClipRange _range = const ClipRange(0, 0);
  bool _loading = false;
  Object? _error;
  bool _disposed = false;
  int _loadToken = 0;

  /// Posisi playhead (waktu sumber, ms). Dengarkan ini untuk playhead,
  /// caption, dan timer bar. JANGAN setState seluruh layar dari sini.
  final ValueNotifier<int> positionMs = ValueNotifier<int>(0);

  Timer? _timer;
  bool _lastPlaying = false;
  int _lastReportedMs = -1;
  int _anchorMs = 0;
  final Stopwatch _clock = Stopwatch();

  bool _seeking = false;
  int? _pendingSeekMs;
  bool _scrubbing = false;
  bool _resumeAfterScrub = false;

  VideoPlayerController? get video => _video;
  ClipRange get range => _range;
  bool get isLoading => _loading;
  Object? get error => _error;
  bool get isReady => _video?.value.isInitialized ?? false;
  bool get isPlaying => _video?.value.isPlaying ?? false;
  int get durationMs => _video?.value.duration.inMilliseconds ?? 0;

  /// Muat sumber HANYA bila [sourceKey] berubah (atau [force]). Pindah klip
  /// pada sumber yang sama tidak memanggil ini lagi.
  Future<void> loadSource(
    String sourceKey,
    VideoControllerFactory create, {
    bool force = false,
  }) async {
    if (!force && sourceKey == _sourceKey && _video != null) return;
    final token = ++_loadToken;
    _loading = true;
    _error = null;
    notifyListeners();

    final next = create();
    try {
      await next.initialize();
      await next.setLooping(false);
    } catch (e) {
      await next.dispose();
      if (!_disposed && token == _loadToken) {
        _loading = false;
        _error = e;
        notifyListeners();
      }
      return;
    }
    if (_disposed || token != _loadToken) {
      await next.dispose();
      return;
    }

    final old = _video;
    old?.removeListener(_onVideoValue);
    _video = next;
    _sourceKey = sourceKey;
    next.addListener(_onVideoValue);
    _loading = false;
    notifyListeners();
    await old?.dispose();
    await seekMs(_range.startMs);
  }

  /// Ubah rentang loop. Dibaca langsung oleh timer, tidak ada closure usang.
  /// Tidak membuat ulang controller dan tidak memaksa seek kecuali diminta.
  void setRange(ClipRange r, {bool seekToStart = false}) {
    _range = r;
    if (seekToStart) {
      seekMs(r.startMs);
    }
    notifyListeners();
  }

  Future<void> play() async {
    final v = _video;
    if (v == null || !v.value.isInitialized) return;
    final p = positionMs.value;
    if (p < _range.startMs || p >= _range.endMs) {
      await seekMs(_range.startMs);
    }
    await v.play();
  }

  Future<void> pause() async {
    await _video?.pause();
  }

  Future<void> toggle() => isPlaying ? pause() : play();

  /// Tombol "ulang dari awal klip": seek lalu putar (bukan toggle).
  Future<void> replay() async {
    await seekMs(_range.startMs);
    await _video?.play();
  }

  Future<void> setVolume(double v) async {
    await _video?.setVolume(v);
  }

  /// Seek "yang terakhir menang": banyak panggilan beruntun saat drag
  /// digabung menjadi satu seek aktif + satu yang tertunda.
  Future<void> seekMs(int ms) async {
    final maxMs = durationMs > 0 ? durationMs : math.max(ms, 0);
    final target = clampInt(ms, 0, maxMs);
    positionMs.value = target; // playhead langsung pindah (optimistis)

    final v = _video;
    if (v == null || !v.value.isInitialized) return;

    _pendingSeekMs = target;
    if (_seeking) return;
    _seeking = true;
    try {
      while (_pendingSeekMs != null) {
        final t = _pendingSeekMs!;
        _pendingSeekMs = null;
        await _video?.seekTo(Duration(milliseconds: t));
        _lastReportedMs = -1;
        _resetAnchor(t);
      }
    } finally {
      _seeking = false;
    }
  }

  Future<void> stepMs(int deltaMs) => seekMs(positionMs.value + deltaMs);

  void beginScrub() {
    _scrubbing = true;
    _resumeAfterScrub = isPlaying;
    if (_resumeAfterScrub) {
      _video?.pause();
    }
  }

  Future<void> endScrub() async {
    _scrubbing = false;
    if (_resumeAfterScrub) {
      _resumeAfterScrub = false;
      await play();
    }
  }

  // --- internal ---------------------------------------------------------

  void _onVideoValue() {
    final v = _video;
    if (v == null || _disposed) return;
    final playing = v.value.isPlaying;
    if (playing != _lastPlaying) {
      _lastPlaying = playing;
      _resetAnchor(v.value.position.inMilliseconds);
      _syncTicker();
      notifyListeners();
    }
    if (v.value.hasError && _error == null) {
      _error = v.value.errorDescription ?? 'Gagal memutar video';
      notifyListeners();
    }
  }

  void _syncTicker() {
    if (_lastPlaying) {
      _timer ??=
          Timer.periodic(const Duration(milliseconds: 16), (_) => _tick());
    } else {
      _timer?.cancel();
      _timer = null;
      _clock.stop();
    }
  }

  void _resetAnchor(int ms) {
    _anchorMs = ms;
    _clock
      ..reset()
      ..stop();
    if (_lastPlaying) _clock.start();
  }

  void _tick() {
    final v = _video;
    if (v == null || !v.value.isInitialized || _disposed) return;

    final reported = v.value.position.inMilliseconds;
    if (reported != _lastReportedMs) {
      _lastReportedMs = reported;
      _resetAnchor(reported);
    }

    // Interpolasi di antara laporan posisi plugin supaya playhead mulus.
    final extra = v.value.isBuffering
        ? 0
        : math.min((_clock.elapsedMilliseconds * v.value.playbackSpeed).round(),
            700);
    final pos = math.max(0, _anchorMs + extra);

    if (_seeking || _scrubbing) return;

    // Loop membaca _range SAAT INI, bukan nilai yang ditangkap saat setup.
    if (_range.endMs > _range.startMs && pos >= _range.endMs) {
      seekMs(_range.startMs);
      return;
    }
    positionMs.value = pos;
  }

  @override
  void dispose() {
    _disposed = true;
    _timer?.cancel();
    _video?.removeListener(_onVideoValue);
    _video?.dispose();
    positionMs.dispose();
    super.dispose();
  }
}

