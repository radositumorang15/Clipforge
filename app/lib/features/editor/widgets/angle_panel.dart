import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';
import 'package:video_player/video_player.dart';

import '../../../core/models/clip.dart';
import '../../../core/models/clip_angle.dart';
import '../../../core/theme/cf_colors.dart';
import '../../../core/theme/cf_radius.dart';
import '../../../core/theme/cf_space.dart';

/// Tab Angle: pilih bagian video yang tampil per segmen (ala CapCut).
class AnglePanel extends StatelessWidget {
  const AnglePanel({
    super.key,
    required this.clip,
    required this.angles,
    required this.playbackMs,
    required this.controller,
    required this.cropMode,
    required this.header,
    required this.onChanged,
    required this.onSeek,
  });

  final Clip clip;
  final List<ClipAngle> angles;
  final ValueNotifier<int> playbackMs;
  final VideoPlayerController? controller;
  final String cropMode;
  final Widget header;
  final ValueChanged<List<ClipAngle>> onChanged;
  final ValueChanged<int> onSeek;

  static const double targetAspect = 9 / 16;

  bool get _isCrop => cropMode == 'auto_frame';

  /// Segmen yang diedit = yang aktif di playhead; dibuat di rentang kosong bila belum ada.
  (List<ClipAngle>, ClipAngle) _target() {
    final sel = ClipAngle.activeAt(angles, playbackMs.value);
    if (sel != null) return (angles, sel);
    final (s, e) = ClipAngle.gapAt(
      angles,
      playbackMs.value,
      clip.startMs,
      clip.endMs,
    );
    final created = ClipAngle(id: ClipAngle.newId(), startMs: s, endMs: e);
    return ([...angles, created], created);
  }

  void _update(ClipAngle Function(ClipAngle a) fn) {
    final (list, t) = _target();
    final next = fn(t);
    onChanged([
      for (final a in list) a.id == t.id ? next : a,
    ]);
  }

  void _splitOrAdd() {
    final ms = playbackMs.value;
    final cur = ClipAngle.activeAt(angles, ms);
    if (cur != null) {
      if (ms - cur.startMs < 300 || cur.endMs - ms < 300) return;
      final second = cur.copyWith(id: ClipAngle.newId(), startMs: ms);
      onChanged([
        for (final a in angles)
          if (a.id == cur.id) a.copyWith(endMs: ms) else a,
        second,
      ]);
      return;
    }
    final (s, e) = ClipAngle.gapAt(angles, ms, clip.startMs, clip.endMs);
    final start = ms - s < 300 ? s : ms;
    final created = ClipAngle(id: ClipAngle.newId(), startMs: start, endMs: e);
    onChanged([...angles, created]);
  }

  String _fmt(int ms) {
    final rel = (ms - clip.startMs).clamp(0, 1 << 31) / 1000;
    final m = rel ~/ 60;
    final s = rel - m * 60;
    return '${m.toString().padLeft(2, '0')}:${s.toStringAsFixed(1).padLeft(4, '0')}';
  }

  @override
  Widget build(BuildContext context) {
    return Column(
      children: [
        header,
        Expanded(
          child: ValueListenableBuilder<int>(
            valueListenable: playbackMs,
            builder: (context, ms, _) {
              final active = ClipAngle.activeAt(angles, ms);
              return ListView(
                padding: const EdgeInsets.all(CfSpace.s4),
                children: [
                  const Text(
                    'Geser video langsung di Live Edit untuk memilih bagian yang tampil, '
                    'scroll / cubit untuk zoom. Tiap segmen bisa punya angle sendiri; '
                    'bagian tanpa angle tetap otomatis mengikuti wajah.',
                    style: TextStyle(
                      color: CfColors.textTertiary,
                      fontSize: 11,
                      height: 1.4,
                    ),
                  ),
                  if (!_isCrop) ...[
                    const SizedBox(height: 8),
                    _note(
                      'Format Kanvas saat ini menampilkan video utuh, jadi angle hanya bekerja '
                      'lewat zoom. Pilih Auto Frame di tab Format untuk crop 9:16 penuh.',
                    ),
                  ],
                  const SizedBox(height: CfSpace.s3),
                  _miniMap(active),
                  const SizedBox(height: CfSpace.s3),
                  Row(
                    children: [
                      Expanded(
                        child: FilledButton.icon(
                          style: FilledButton.styleFrom(
                            backgroundColor: CfColors.brand,
                            foregroundColor: CfColors.onAccent,
                            padding: const EdgeInsets.symmetric(vertical: 10),
                          ),
                          onPressed: _splitOrAdd,
                          icon: const Icon(LucideIcons.scissors, size: 14),
                          label: Text(
                            ClipAngle.activeAt(angles, ms) == null
                                ? 'Angle baru di playhead'
                                : 'Potong angle di playhead',
                            style: const TextStyle(fontSize: 12),
                          ),
                        ),
                      ),
                    ],
                  ),
                  const SizedBox(height: CfSpace.s4),
                  _sectionTitle(
                    active == null
                        ? 'Atur angle (membuat segmen di playhead)'
                        : 'Angle ${_fmt(active.startMs)} – ${_fmt(active.endMs)}',
                  ),
                  const SizedBox(height: 8),
                  Wrap(
                    spacing: 6,
                    runSpacing: 6,
                    children: [
                      _preset('Kiri', LucideIcons.panelLeft, () {
                        _update((a) => a.copyWith(x: 0.25));
                      }),
                      _preset('Tengah', LucideIcons.alignCenter, () {
                        _update((a) => a.copyWith(x: 0.5, y: 0.5));
                      }),
                      _preset('Kanan', LucideIcons.panelRight, () {
                        _update((a) => a.copyWith(x: 0.75));
                      }),
                      _preset('Close-up', LucideIcons.zoomIn, () {
                        _update((a) => a.copyWith(zoom: 1.6, y: 0.4));
                      }),
                      _preset('Lebar', LucideIcons.zoomOut, () {
                        _update((a) => a.copyWith(zoom: 1.0));
                      }),
                    ],
                  ),
                  const SizedBox(height: 8),
                  _slider(
                    'Zoom',
                    '${(active?.zoom ?? 1).toStringAsFixed(2)}×',
                    active?.zoom ?? 1,
                    1,
                    ClipAngle.maxZoom,
                    (v) => _update((a) => a.copyWith(zoom: v)),
                  ),
                  _slider(
                    'Geser kiri ↔ kanan',
                    '${((active?.x ?? .5) * 100).round()}%',
                    active?.x ?? .5,
                    0,
                    1,
                    (v) => _update((a) => a.copyWith(x: v)),
                  ),
                  _slider(
                    'Geser atas ↕ bawah',
                    '${((active?.y ?? .5) * 100).round()}%',
                    active?.y ?? .5,
                    0,
                    1,
                    (v) => _update((a) => a.copyWith(y: v)),
                  ),
                  const SizedBox(height: CfSpace.s3),
                  Row(
                    children: [
                      Expanded(
                        child: _sectionTitle('Segmen angle (${angles.length})'),
                      ),
                      if (angles.isNotEmpty)
                        TextButton.icon(
                          style: TextButton.styleFrom(
                            foregroundColor: Colors.redAccent,
                            padding: const EdgeInsets.symmetric(horizontal: 6),
                            minimumSize: Size.zero,
                          ),
                          onPressed: () => onChanged(const []),
                          icon: const Icon(LucideIcons.rotateCcw, size: 12),
                          label: const Text(
                            'Kembali otomatis',
                            style: TextStyle(fontSize: 11),
                          ),
                        ),
                    ],
                  ),
                  const SizedBox(height: 6),
                  if (angles.isEmpty)
                    const Text(
                      'Belum ada. Seluruh klip memakai angle otomatis (ikuti wajah).',
                      style: TextStyle(
                        color: CfColors.textTertiary,
                        fontSize: 11,
                      ),
                    )
                  else
                    for (final a in angles) _segmentRow(a, ms),
                ],
              );
            },
          ),
        ),
      ],
    );
  }

  Widget _note(String text) => Container(
    padding: const EdgeInsets.all(8),
    decoration: BoxDecoration(
      color: CfColors.warning.withValues(alpha: 0.1),
      borderRadius: CfRadius.bSm,
      border: Border.all(color: CfColors.warning.withValues(alpha: 0.4)),
    ),
    child: Text(
      text,
      style: const TextStyle(color: CfColors.warning, fontSize: 11),
    ),
  );

  Widget _sectionTitle(String t) => Text(
    t,
    style: const TextStyle(
      color: CfColors.textPrimary,
      fontSize: 12,
      fontWeight: FontWeight.w600,
    ),
  );

  Widget _preset(String label, IconData icon, VoidCallback onTap) {
    return ActionChip(
      onPressed: onTap,
      backgroundColor: CfColors.surfaceRaised,
      side: const BorderSide(color: CfColors.border),
      avatar: Icon(icon, size: 13, color: CfColors.textSecondary),
      label: Text(
        label,
        style: const TextStyle(fontSize: 11, color: CfColors.textPrimary),
      ),
      visualDensity: VisualDensity.compact,
    );
  }

  Widget _slider(
    String label,
    String value,
    double v,
    double min,
    double max,
    ValueChanged<double> onChanged,
  ) {
    return Row(
      children: [
        SizedBox(
          width: 118,
          child: Text(
            label,
            style: const TextStyle(color: CfColors.textSecondary, fontSize: 11),
          ),
        ),
        Expanded(
          child: Slider(
            value: v.clamp(min, max),
            min: min,
            max: max,
            activeColor: CfColors.brand,
            onChanged: onChanged,
          ),
        ),
        SizedBox(
          width: 40,
          child: Text(
            value,
            textAlign: TextAlign.right,
            style: const TextStyle(
              color: CfColors.textPrimary,
              fontSize: 11,
              fontFamily: 'GeistMono',
            ),
          ),
        ),
      ],
    );
  }

  /// Seluruh frame sumber + kotak bagian yang tampil; kotak bisa diseret.
  Widget _miniMap(ClipAngle? active) {
    final c = controller;
    if (c == null || !c.value.isInitialized) return const SizedBox.shrink();
    final srcAspect = c.value.aspectRatio;
    final angle =
        active ?? const ClipAngle(id: '_', startMs: 0, endMs: 1);
    final win = _isCrop
        ? angle.cropWindow(srcAspect: srcAspect, targetAspect: targetAspect)
        : null;
    return AspectRatio(
      aspectRatio: srcAspect,
      child: LayoutBuilder(
        builder: (_, box) {
          final w = box.maxWidth;
          final h = box.maxHeight;
          return GestureDetector(
            onPanUpdate: (d) => _update(
              (a) => a.copyWith(x: a.x + d.delta.dx / w, y: a.y + d.delta.dy / h),
            ),
            onTapDown: (d) => _update(
              (a) => a.copyWith(
                x: d.localPosition.dx / w,
                y: d.localPosition.dy / h,
              ),
            ),
            child: ClipRRect(
              borderRadius: CfRadius.bSm,
              child: Stack(
                fit: StackFit.expand,
                children: [
                  VideoPlayer(c),
                  if (win != null) ...[
                    // Gelapkan bagian yang tidak tampil
                    CustomPaint(painter: _DimOutside(win)),
                    Positioned(
                      left: win.left * w,
                      top: win.top * h,
                      width: win.width * w,
                      height: win.height * h,
                      child: Container(
                        decoration: BoxDecoration(
                          border: Border.all(
                            color: active == null
                                ? Colors.white54
                                : CfColors.brand,
                            width: 2,
                          ),
                        ),
                      ),
                    ),
                  ] else
                    Positioned(
                      left: angle.x * w - 6,
                      top: angle.y * h - 6,
                      child: Container(
                        width: 12,
                        height: 12,
                        decoration: BoxDecoration(
                          shape: BoxShape.circle,
                          border: Border.all(color: CfColors.brand, width: 2),
                        ),
                      ),
                    ),
                  Positioned(
                    left: 6,
                    bottom: 6,
                    child: Container(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 6,
                        vertical: 2,
                      ),
                      color: Colors.black54,
                      child: Text(
                        active == null
                            ? 'Otomatis · seret untuk atur'
                            : 'Seret kotak untuk pindah angle',
                        style: const TextStyle(
                          color: Colors.white,
                          fontSize: 9,
                        ),
                      ),
                    ),
                  ),
                ],
              ),
            ),
          );
        },
      ),
    );
  }

  Widget _segmentRow(ClipAngle a, int ms) {
    final selected = a.contains(ms);
    return Padding(
      padding: const EdgeInsets.only(bottom: 6),
      child: InkWell(
        borderRadius: CfRadius.bSm,
        onTap: () => onSeek(a.startMs),
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
          decoration: BoxDecoration(
            color: selected
                ? CfColors.brand.withValues(alpha: 0.12)
                : CfColors.surfaceRaised,
            borderRadius: CfRadius.bSm,
            border: Border.all(
              color: selected ? CfColors.brand : CfColors.border,
            ),
          ),
          child: Row(
            children: [
              Icon(
                LucideIcons.video,
                size: 13,
                color: selected ? CfColors.selection : CfColors.textTertiary,
              ),
              const SizedBox(width: 8),
              Text(
                '${_fmt(a.startMs)} – ${_fmt(a.endMs)}',
                style: const TextStyle(
                  color: CfColors.textPrimary,
                  fontSize: 11,
                  fontFamily: 'GeistMono',
                ),
              ),
              const SizedBox(width: 8),
              Expanded(
                child: Text(
                  '${a.zoom.toStringAsFixed(1)}× · ${_side(a.x)}',
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(
                    color: CfColors.textTertiary,
                    fontSize: 11,
                  ),
                ),
              ),
              InkWell(
                borderRadius: BorderRadius.circular(10),
                onTap: () => onChanged(
                  [for (final x in angles) if (x.id != a.id) x],
                ),
                child: const Padding(
                  padding: EdgeInsets.all(3),
                  child: Icon(
                    LucideIcons.trash2,
                    size: 13,
                    color: CfColors.textTertiary,
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }

  String _side(double x) => x < 0.4
      ? 'kiri'
      : x > 0.6
      ? 'kanan'
      : 'tengah';
}

class _DimOutside extends CustomPainter {
  _DimOutside(this.win);
  final Rect win;

  @override
  void paint(Canvas canvas, Size size) {
    final full = Offset.zero & size;
    final hole = Rect.fromLTWH(
      win.left * size.width,
      win.top * size.height,
      win.width * size.width,
      win.height * size.height,
    );
    canvas.drawPath(
      Path.combine(
        PathOperation.difference,
        Path()..addRect(full),
        Path()..addRect(hole),
      ),
      Paint()..color = Colors.black.withValues(alpha: 0.55),
    );
  }

  @override
  bool shouldRepaint(_DimOutside old) => old.win != win;
}
