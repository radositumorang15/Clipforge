import 'package:flutter/material.dart';
import 'package:video_player/video_player.dart';

import 'mirror_video.dart';

/// Video sumber yang hanya menampilkan [window] (koordinat 0..1) dan memenuhi kotaknya.
/// Rasio [window] harus sama dengan rasio kotak agar tidak gepeng (lihat `ClipAngle.cropWindow`).
class AngleCropVideo extends StatelessWidget {
  const AngleCropVideo({
    super.key,
    required this.controller,
    required this.window,
    this.mirror = false,
  });

  final VideoPlayerController controller;
  final Rect window;

  /// `true` bila [controller] sudah tampil di tempat lain (lihat [MirrorVideo]).
  final bool mirror;

  @override
  Widget build(BuildContext context) {
    return LayoutBuilder(
      builder: (_, box) {
        final dw = box.maxWidth / window.width;
        final dh = box.maxHeight / window.height;
        return ClipRect(
          child: Stack(
            children: [
              Positioned(
                left: -window.left * dw,
                top: -window.top * dh,
                width: dw,
                height: dh,
                child: mirror
                    ? MirrorVideo(controller: controller)
                    : VideoPlayer(controller),
              ),
            ],
          ),
        );
      },
    );
  }
}

/// Perbesar [child] sebesar [zoom] dan geser agar [focus] (0..1) ke tengah, dibatasi tepi
/// (sama dengan kamera virtual render untuk mode blur/pad).
class CanvasZoomPan extends StatelessWidget {
  const CanvasZoomPan({
    super.key,
    required this.zoom,
    required this.focus,
    required this.child,
  });

  final double zoom;
  final Offset focus;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    if (zoom <= 1.001) return child;
    return LayoutBuilder(
      builder: (_, box) {
        final w = box.maxWidth;
        final h = box.maxHeight;
        final cw = w * zoom;
        final ch = h * zoom;
        return ClipRect(
          child: Stack(
            children: [
              Positioned(
                left: (w / 2 - focus.dx * cw).clamp(w - cw, 0.0),
                top: (h / 2 - focus.dy * ch).clamp(h - ch, 0.0),
                width: cw,
                height: ch,
                child: child,
              ),
            ],
          ),
        );
      },
    );
  }
}
