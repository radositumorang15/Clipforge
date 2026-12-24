import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';
import 'package:video_player/video_player.dart';

import '../diagnostics/perf_trace.dart';

import '../theme/cf_colors.dart';
import '../theme/cf_radius.dart';

/// Pemutar untuk file preview motion (sudah berupa klip jadi: waktu mulai 0,
/// caption/hook sudah dibakar di video). Jangan tumpuk overlay live di atasnya.
class MotionPreviewPlayer extends StatefulWidget {
  const MotionPreviewPlayer({
    super.key,
    required this.url,
    this.autoPlay = false,
    this.loop = true,
    this.maxHeight = 520,
    this.onFullscreen,
    this.onPositionChanged,
    this.followPositionMs,
    this.followOffsetMs = 0,
    this.followPlaying,
    this.onFollowTogglePlay,
    this.followKeepAudio = false,
    this.bare = false,
    this.onPlayStarted,
    this.pauseSignal,
  });

  /// Dipanggil saat pemutar ini mulai play (mis. untuk menjeda pemutar lain).
  final VoidCallback? onPlayStarted;

  /// Setiap kali berubah, pemutar ini dijeda.
  final Listenable? pauseSignal;

  /// Hanya gambar video (cover), tanpa kontrol/bingkai: untuk latar Live Edit.
  final bool bare;

  /// URL lengkap, mis. `http://127.0.0.1:3000/workspace/previews/{id}_preview.mp4?v=123`
  /// Ganti nilai ?v= setiap preview dirender ulang agar tidak memakai cache lama.
  final String url;
  final bool autoPlay;
  final bool loop;
  final double maxHeight;
  final VoidCallback? onFullscreen;
  final ValueChanged<Duration>? onPositionChanged;

  /// Mode ikut: posisi absolut pemutar utama (ms). Preview dimute, diseek
  /// ke `followPositionMs - followOffsetMs`, dan play/pause mengikuti
  /// [followPlaying] supaya frame yang tampil selalu sama dengan Live Edit.
  final ValueListenable<int>? followPositionMs;
  final int followOffsetMs;
  final bool? followPlaying;

  /// Tombol play di preview mengendalikan pemutar utama saat mode ikut.
  final VoidCallback? onFollowTogglePlay;

  /// true: tetap keluarkan audio saat mode ikut (SFX/dialog bake). Live proxy
  /// harus di-mute agar tidak dobel. Default false = mute (hindari dobel).
  final bool followKeepAudio;

  bool get _following => followPositionMs != null;

  @override
  State<MotionPreviewPlayer> createState() => _MotionPreviewPlayerState();
}

class _MotionPreviewPlayerState extends State<MotionPreviewPlayer> {
  VideoPlayerController? _c;
  bool _loading = true;
  String? _error;
  int _gen = 0;

  @override
  void initState() {
    super.initState();
    widget.followPositionMs?.addListener(_syncToLeader);
    widget.pauseSignal?.addListener(_pause);
    _load(); // jangan setState di sini; _loading sudah true
  }

  bool _wasPlaying = false;

  void _pause() {
    final c = _c;
    if (c != null && c.value.isPlaying) c.pause();
  }

  /// Saat play, selisih kecil dikejar dengan kecepatan putar; selisih besar diseek.
  /// Mode follow (Preview = Live) memakai ambang lebih ketat agar scrub tidak tertinggal.
  static const int _driftDeadbandMs = 50;
  static const int _driftSeekMs = 180;
  static const int _driftWhilePausedMs = 40;
  static const Duration _seekSettle = Duration(milliseconds: 280);
  /// Mode audio bake (Preview = sumber suara): JANGAN ubah speed, JANGAN
  /// micro-seek — itu yang terdengar "kejar-kejaran". Hanya koreksi drift besar.
  static const int _keepAudioSeekMs = 320;
  static const Duration _keepAudioSettle = Duration(milliseconds: 420);

  double _speed = 1.0;
  DateTime _lastSeek = DateTime.fromMillisecondsSinceEpoch(0);

  void _setSpeed(VideoPlayerController c, double speed) {
    if (_speed == speed) return;
    _speed = speed;
    c.setPlaybackSpeed(speed);
  }

  void _syncToLeader() {
    final c = _c;
    final source = widget.followPositionMs;
    if (c == null || source == null || !c.value.isInitialized) return;
    final duration = c.value.duration.inMilliseconds;
    if (duration <= 0) return;
    final target = (source.value - widget.followOffsetMs).clamp(0, duration);
    final drift = c.value.position.inMilliseconds - target;
    final keepAudio = widget.followKeepAudio;
    final seekMs = keepAudio ? _keepAudioSeekMs : _driftSeekMs;
    final settle = keepAudio ? _keepAudioSettle : _seekSettle;
    final settling = DateTime.now().difference(_lastSeek) < settle;

    if (drift.abs() > seekMs) {
      if (settling) return;
      _lastSeek = DateTime.now();
      _setSpeed(c, 1.0);
      c.seekTo(Duration(milliseconds: target));
      return;
    }
    if (!c.value.isPlaying) {
      _setSpeed(c, 1.0);
      if (!settling && drift.abs() > _driftWhilePausedMs) {
        _lastSeek = DateTime.now();
        c.seekTo(Duration(milliseconds: target));
      }
      return;
    }
    if (keepAudio) {
      // Tetap 1.0x tanpa koreksi kecil — audio Preview mulus, Live sudah mute.
      _setSpeed(c, 1.0);
      return;
    }
    if (settling) return;
    if (drift.abs() > _driftDeadbandMs) {
      _setSpeed(c, drift > 0 ? 0.92 : 1.08);
    } else {
      _setSpeed(c, 1.0);
    }
  }

  void _syncPlaying() {
    final c = _c;
    final playing = widget.followPlaying;
    if (c == null || playing == null) return;
    if (playing && !c.value.isPlaying) {
      _syncToLeader();
      c.play();
    } else if (!playing && c.value.isPlaying) {
      c.pause();
      _syncToLeader();
    }
  }

  @override
  void didUpdateWidget(covariant MotionPreviewPlayer old) {
    super.didUpdateWidget(old);
    if (old.followPositionMs != widget.followPositionMs) {
      old.followPositionMs?.removeListener(_syncToLeader);
      widget.followPositionMs?.addListener(_syncToLeader);
    }
    if (old.pauseSignal != widget.pauseSignal) {
      old.pauseSignal?.removeListener(_pause);
      widget.pauseSignal?.addListener(_pause);
    }
    if (old.followPlaying != widget.followPlaying ||
        old.followOffsetMs != widget.followOffsetMs) {
      _syncPlaying();
      _syncToLeader();
    }
    if (old.followKeepAudio != widget.followKeepAudio) {
      final c = _c;
      if (c != null && c.value.isInitialized) {
        final vol = (widget._following && !widget.followKeepAudio) ? 0.0 : 1.0;
        c.setVolume(vol);
        if (widget.followKeepAudio) _setSpeed(c, 1.0);
      }
      _syncToLeader();
    }
    if (old.url != widget.url) {
      final prev = _c;
      final token = ++_gen;
      setState(() {
        _c = null;
        _loading = true;
        _error = null;
      });
      _swapAndLoad(prev, token);
    }
  }

  Future<void> _swapAndLoad(VideoPlayerController? prev, int token) async {
    if (prev != null) {
      try {
        if (prev.value.isInitialized && prev.value.isPlaying) {
          await prev.pause();
        }
        await prev.dispose();
      } catch (_) {}
    }
    if (!mounted || token != _gen) return;
    await _load(expectedGen: token);
  }

  @override
  void dispose() {
    widget.followPositionMs?.removeListener(_syncToLeader);
    widget.pauseSignal?.removeListener(_pause);
    _gen++;
    final prev = _c;
    _c = null;
    if (prev != null) {
      unawaited(prev.pause().catchError((_) {}).whenComplete(() => prev.dispose()));
    }
    super.dispose();
  }

  Future<void> _load({int? expectedGen}) async {
    final gen = expectedGen ?? ++_gen;
    if (!mounted || gen != _gen) return;
    final sw = Stopwatch()..start();
    final c = VideoPlayerController.networkUrl(Uri.parse(widget.url));
    try {
      await c.initialize();
      PerfTrace.record(
        'motion_player_init',
        sw.elapsedMicroseconds,
        detail: 'gen=$gen stale=${!mounted || gen != _gen}',
      );
      if (!mounted || gen != _gen) {
        await c.dispose();
        return;
      }
      await c.setLooping(widget.loop && !widget._following);
      // Ikut Live tanpa keepAudio → selalu mute (cegah tabrakan audio dual preview / web).
      if (widget._following && !widget.followKeepAudio) {
        await c.setVolume(0);
      } else if (widget.followKeepAudio || !widget._following) {
        await c.setVolume(1);
      } else {
        await c.setVolume(0);
      }
      c.addListener(() {
        if (!mounted || _c != c) return;
        widget.onPositionChanged?.call(c.value.position);
        final playing = c.value.isPlaying;
        // Jangan pause leader saat follower ikut play (mode sync).
        if (playing && !_wasPlaying && !widget._following) {
          widget.onPlayStarted?.call();
        }
        _wasPlaying = playing;
      });
      if (widget.autoPlay && !widget._following) await c.play();
      if (!mounted || gen != _gen) {
        await c.dispose();
        return;
      }
      _speed = 1.0;
      setState(() {
        _c = c;
        _loading = false;
        _error = null;
      });
      if (widget._following) {
        _syncToLeader();
        _syncPlaying();
      }
    } catch (e) {
      await c.dispose();
      if (mounted && gen == _gen) {
        setState(() {
          _loading = false;
          _error = e.toString();
        });
      }
    }
  }

  void _togglePlay() {
    final leaderToggle = widget.onFollowTogglePlay;
    if (widget._following && leaderToggle != null) {
      leaderToggle();
      return;
    }
    final c = _c;
    if (c == null) return;
    c.value.isPlaying ? c.pause() : c.play();
  }

  Widget _frame(Widget child) => ConstrainedBox(
    constraints: BoxConstraints(maxHeight: widget.maxHeight),
    child: AspectRatio(
      aspectRatio: 9 / 16,
      child: Container(
        decoration: BoxDecoration(
          color: Colors.black,
          borderRadius: CfRadius.bLg,
          border: Border.all(color: CfColors.border),
        ),
        child: child,
      ),
    ),
  );

  @override
  Widget build(BuildContext context) {
    if (widget.bare) {
      final c = _c;
      if (_loading || _error != null || c == null) {
        return const ColoredBox(color: Colors.black);
      }
      return RepaintBoundary(
        child: FittedBox(
          fit: BoxFit.cover,
          clipBehavior: Clip.hardEdge,
          child: SizedBox(
            width: c.value.size.width,
            height: c.value.size.height,
            child: VideoPlayer(c),
          ),
        ),
      );
    }
    if (_loading) {
      return _frame(
        const Center(child: CircularProgressIndicator(color: CfColors.brand)),
      );
    }
    final c = _c;
    if (_error != null || c == null) {
      return _frame(
        Padding(
          padding: const EdgeInsets.all(16),
          child: Center(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                const Icon(
                  LucideIcons.alertCircle,
                  color: CfColors.warning,
                  size: 32,
                ),
                const SizedBox(height: 8),
                Text(
                  'Preview motion tidak bisa diputar.\n${_error ?? ''}',
                  textAlign: TextAlign.center,
                  maxLines: 4,
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(
                    color: CfColors.textSecondary,
                    fontSize: 11,
                  ),
                ),
                TextButton.icon(
                  onPressed: () {
                    setState(() {
                      _loading = true;
                      _error = null;
                    });
                    _load();
                  },
                  icon: const Icon(LucideIcons.rotateCcw, size: 14),
                  label: const Text('Coba lagi'),
                ),
              ],
            ),
          ),
        ),
      );
    }

    final ar = c.value.aspectRatio > 0 ? c.value.aspectRatio : 9 / 16;
    return ConstrainedBox(
      constraints: BoxConstraints(maxHeight: widget.maxHeight),
      child: AspectRatio(
        aspectRatio: ar, // rasio asli file -> tidak gepeng
        child: ClipRRect(
          borderRadius: CfRadius.bLg,
          child: Stack(
            fit: StackFit.expand,
            children: [
              const ColoredBox(color: Colors.black),
              GestureDetector(
                behavior: HitTestBehavior.opaque,
                onTap: _togglePlay,
                child: RepaintBoundary(
                  child: FittedBox(
                    fit: BoxFit.cover,
                    clipBehavior: Clip.hardEdge,
                    child: SizedBox(
                      width: c.value.size.width > 0 ? c.value.size.width : 9,
                      height: c.value.size.height > 0 ? c.value.size.height : 16,
                      child: VideoPlayer(c),
                    ),
                  ),
                ),
              ),
              ValueListenableBuilder<VideoPlayerValue>(
                valueListenable: c,
                builder: (context, v, _) {
                  final playing = widget.followPlaying ?? v.isPlaying;
                  if (playing) return const SizedBox.shrink();
                  return Center(
                    child: GestureDetector(
                      onTap: _togglePlay,
                      child: Container(
                        width: 56,
                        height: 56,
                        decoration: BoxDecoration(
                          color: Colors.black.withValues(alpha: 0.65),
                          shape: BoxShape.circle,
                          border: Border.all(
                            color: Colors.white24,
                            width: 2,
                          ),
                        ),
                        child: const Icon(
                          LucideIcons.play,
                          color: Colors.white,
                          size: 26,
                        ),
                      ),
                    ),
                  );
                },
              ),
              Positioned(left: 0, right: 0, bottom: 0, child: _controls(c)),
            ],
          ),
        ),
      ),
    );
  }

  String _fmt(Duration d) {
    final s = d.inSeconds;
    return '${(s ~/ 60).toString().padLeft(2, '0')}:${(s % 60).toString().padLeft(2, '0')}';
  }

  Widget _controls(VideoPlayerController c) {
    return Container(
      decoration: BoxDecoration(
        gradient: LinearGradient(
          begin: Alignment.bottomCenter,
          end: Alignment.topCenter,
          colors: [Colors.black.withValues(alpha: 0.75), Colors.transparent],
        ),
      ),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          VideoProgressIndicator(
            c,
            allowScrubbing: !widget._following,
            padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
            colors: const VideoProgressColors(
              playedColor: CfColors.brand,
              bufferedColor: Colors.white24,
              backgroundColor: Colors.white12,
            ),
          ),
          ValueListenableBuilder<VideoPlayerValue>(
            valueListenable: c,
            builder: (context, v, _) {
              final isCompact = widget.maxHeight <= 260;
              return SizedBox(
                width: double.infinity,
                child: FittedBox(
                  fit: BoxFit.scaleDown,
                  child: Padding(
                    padding: const EdgeInsets.symmetric(horizontal: 4),
                    child: Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        IconButton(
                          iconSize: 16,
                          visualDensity: VisualDensity.compact,
                          padding: const EdgeInsets.all(4),
                          constraints: const BoxConstraints(
                            minWidth: 26,
                            minHeight: 26,
                          ),
                          color: Colors.white,
                          icon: Icon(
                            (widget.followPlaying ?? v.isPlaying)
                                ? LucideIcons.pause
                                : LucideIcons.play,
                          ),
                          onPressed: _togglePlay,
                        ),
                        Text(
                          isCompact
                              ? _fmt(v.position)
                              : '${_fmt(v.position)} / ${_fmt(v.duration)}',
                          style: const TextStyle(
                            color: Colors.white,
                            fontSize: 10,
                            fontFamily: 'monospace',
                          ),
                        ),
                        if (!isCompact && !widget._following) ...[
                          const SizedBox(width: 4),
                          IconButton(
                            iconSize: 15,
                            visualDensity: VisualDensity.compact,
                            padding: const EdgeInsets.all(4),
                            constraints: const BoxConstraints(
                              minWidth: 24,
                              minHeight: 24,
                            ),
                            color: Colors.white,
                            tooltip: 'Suara',
                            icon: Icon(
                              v.volume > 0 ? Icons.volume_up : Icons.volume_off,
                            ),
                            onPressed: () => c.setVolume(v.volume > 0 ? 0 : 1),
                          ),
                          IconButton(
                            iconSize: 15,
                            visualDensity: VisualDensity.compact,
                            padding: const EdgeInsets.all(4),
                            constraints: const BoxConstraints(
                              minWidth: 24,
                              minHeight: 24,
                            ),
                            color: Colors.white,
                            tooltip: 'Ulang dari awal',
                            icon: const Icon(LucideIcons.rotateCcw),
                            onPressed: () {
                              c.seekTo(Duration.zero);
                              c.play();
                            },
                          ),
                        ],
                        if (widget.onFullscreen != null)
                          IconButton(
                            iconSize: 15,
                            visualDensity: VisualDensity.compact,
                            padding: const EdgeInsets.all(4),
                            constraints: const BoxConstraints(
                              minWidth: 24,
                              minHeight: 24,
                            ),
                            color: Colors.white,
                            tooltip: 'Layar besar',
                            icon: const Icon(Icons.fullscreen),
                            onPressed: widget.onFullscreen,
                          ),
                      ],
                    ),
                  ),
                ),
              );
            },
          ),
        ],
      ),
    );
  }
}

/// Dialog layar besar untuk menonton preview motion.
Future<void> showMotionPreviewDialog(BuildContext context, String url) {
  return showDialog<void>(
    context: context,
    builder: (ctx) => Dialog(
      backgroundColor: Colors.black,
      insetPadding: const EdgeInsets.all(24),
      child: Stack(
        children: [
          Padding(
            padding: const EdgeInsets.all(8),
            child: Center(
              child: MotionPreviewPlayer(
                url: url,
                maxHeight: MediaQuery.sizeOf(ctx).height * 0.82,
              ),
            ),
          ),
          Positioned(
            top: 4,
            right: 4,
            child: IconButton(
              icon: const Icon(LucideIcons.x, color: Colors.white),
              onPressed: () => Navigator.of(ctx).pop(),
            ),
          ),
        ],
      ),
    ),
  );
}
