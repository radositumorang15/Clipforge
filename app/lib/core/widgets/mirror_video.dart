import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:video_player/video_player.dart';

/// Tampilan tambahan dari [controller] yang sudah tampil di tempat lain
/// (panel split kedua, mini-map angle).
///
/// Di web satu controller = satu elemen `<video>` yang hanya bisa tampil di satu
/// tempat, jadi tampilan tambahan memakai controller bisu sendiri yang mengikuti
/// posisi, status putar, dan kecepatan controller utama.
class MirrorVideo extends StatefulWidget {
  const MirrorVideo({super.key, required this.controller});

  final VideoPlayerController controller;

  @override
  State<MirrorVideo> createState() => _MirrorVideoState();
}

class _MirrorVideoState extends State<MirrorVideo> {
  VideoPlayerController? _mirror;
  DateTime _lastSeek = DateTime.fromMillisecondsSinceEpoch(0);
  Timer? _trailing;

  @override
  void initState() {
    super.initState();
    if (kIsWeb) _attach();
  }

  @override
  void didUpdateWidget(covariant MirrorVideo old) {
    super.didUpdateWidget(old);
    if (kIsWeb && old.controller != widget.controller) {
      _detach(old.controller);
      _attach();
    }
  }

  @override
  void dispose() {
    if (kIsWeb) _detach(widget.controller);
    super.dispose();
  }

  void _attach() {
    final src = widget.controller;
    final m = VideoPlayerController.networkUrl(Uri.parse(src.dataSource));
    _mirror = m;
    m.initialize().then((_) async {
      if (!mounted || _mirror != m) return;
      await m.setVolume(0);
      src.addListener(_sync);
      _sync();
      setState(() {});
    }).catchError((Object _) {});
  }

  void _detach(VideoPlayerController src) {
    src.removeListener(_sync);
    _trailing?.cancel();
    _mirror?.dispose();
    _mirror = null;
  }

  void _sync() {
    final m = _mirror;
    if (m == null || !m.value.isInitialized) return;
    final s = widget.controller.value;
    if (m.value.playbackSpeed != s.playbackSpeed) m.setPlaybackSpeed(s.playbackSpeed);
    final drift = (s.position - m.value.position).inMilliseconds.abs();
    final now = DateTime.now();
    final canSeek = now.difference(_lastSeek).inMilliseconds > 400;
    if (!canSeek && drift > 40) {
      _trailing?.cancel();
      _trailing = Timer(const Duration(milliseconds: 450), _sync);
    }
    if (s.isPlaying) {
      if (!m.value.isPlaying) m.play();
      if (drift > 300 && canSeek) {
        _lastSeek = now;
        m.seekTo(s.position);
      }
    } else {
      if (m.value.isPlaying) m.pause();
      if (drift > 40 && canSeek) {
        _lastSeek = now;
        m.seekTo(s.position);
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    if (!kIsWeb) return VideoPlayer(widget.controller);
    final m = _mirror;
    if (m == null || !m.value.isInitialized) {
      return const ColoredBox(color: Colors.black);
    }
    return VideoPlayer(m);
  }
}
