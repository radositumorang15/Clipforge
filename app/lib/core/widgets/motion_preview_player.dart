import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';
import 'package:video_player/video_player.dart';

import '../theme/cf_colors.dart';
import '../theme/cf_radius.dart';

/// Pemutar untuk file preview motion (sudah berupa klip jadi: waktu mulai 0,
/// caption/hook sudah dibakar di video). Jangan tumpuk overlay live di atasnya.
class MotionPreviewPlayer extends StatefulWidget {
  const MotionPreviewPlayer({
    super.key,
    required this.url,
    this.autoPlay = true,
    this.loop = true,
    this.maxHeight = 520,
    this.onFullscreen,
    this.onPositionChanged,
  });

  /// URL lengkap, mis. `http://127.0.0.1:3000/workspace/previews/{id}_preview.mp4?v=123`
  /// Ganti nilai ?v= setiap preview dirender ulang agar tidak memakai cache lama.
  final String url;
  final bool autoPlay;
  final bool loop;
  final double maxHeight;
  final VoidCallback? onFullscreen;
  final ValueChanged<Duration>? onPositionChanged;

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
    _load(); // jangan setState di sini; _loading sudah true
  }

  @override
  void didUpdateWidget(covariant MotionPreviewPlayer old) {
    super.didUpdateWidget(old);
    if (old.url != widget.url) {
      final prev = _c;
      setState(() {
        _c = null;
        _loading = true;
        _error = null;
      });
      prev?.dispose();
      _load();
    }
  }

  @override
  void dispose() {
    _gen++;
    _c?.dispose();
    super.dispose();
  }

  Future<void> _load() async {
    final gen = ++_gen;
    final c = VideoPlayerController.networkUrl(Uri.parse(widget.url));
    try {
      await c.initialize();
      if (!mounted || gen != _gen) {
        await c.dispose();
        return;
      }
      await c.setLooping(widget.loop);
      c.addListener(() {
        if (!mounted || _c != c) return;
        widget.onPositionChanged?.call(c.value.position);
      });
      if (widget.autoPlay) await c.play(); // <- bagian yang sebelumnya hilang
      if (!mounted || gen != _gen) {
        await c.dispose();
        return;
      }
      setState(() {
        _c = c;
        _loading = false;
        _error = null;
      });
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
                const Icon(LucideIcons.alertCircle,
                    color: CfColors.warning, size: 32),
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
                child: VideoPlayer(c),
              ),
              ValueListenableBuilder<VideoPlayerValue>(
                valueListenable: c,
                builder: (context, v, _) => v.isPlaying
                    ? const SizedBox.shrink()
                    : Center(
                        child: GestureDetector(
                          onTap: _togglePlay,
                          child: Container(
                            width: 56,
                            height: 56,
                            decoration: BoxDecoration(
                              color: Colors.black.withValues(alpha: 0.65),
                              shape: BoxShape.circle,
                              border:
                                  Border.all(color: Colors.white24, width: 2),
                            ),
                            child: const Icon(LucideIcons.play,
                                color: Colors.white, size: 26),
                          ),
                        ),
                      ),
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
            allowScrubbing: true,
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
                          constraints: const BoxConstraints(minWidth: 26, minHeight: 26),
                          color: Colors.white,
                          icon: Icon(v.isPlaying ? LucideIcons.pause : LucideIcons.play),
                          onPressed: _togglePlay,
                        ),
                        Text(
                          isCompact
                              ? _fmt(v.position)
                              : '${_fmt(v.position)} / ${_fmt(v.duration)}',
                          style: const TextStyle(
                            color: Colors.white,
                            fontSize: 10,
                            fontFamily: 'GeistMono',
                          ),
                        ),
                        if (!isCompact) ...[
                          const SizedBox(width: 4),
                          IconButton(
                            iconSize: 15,
                            visualDensity: VisualDensity.compact,
                            padding: const EdgeInsets.all(4),
                            constraints: const BoxConstraints(minWidth: 24, minHeight: 24),
                            color: Colors.white,
                            tooltip: 'Suara',
                            icon: Icon(v.volume > 0 ? Icons.volume_up : Icons.volume_off),
                            onPressed: () => c.setVolume(v.volume > 0 ? 0 : 1),
                          ),
                          IconButton(
                            iconSize: 15,
                            visualDensity: VisualDensity.compact,
                            padding: const EdgeInsets.all(4),
                            constraints: const BoxConstraints(minWidth: 24, minHeight: 24),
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
                            constraints: const BoxConstraints(minWidth: 24, minHeight: 24),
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
