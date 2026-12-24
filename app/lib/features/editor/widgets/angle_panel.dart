import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';
import 'package:video_player/video_player.dart';

import '../../../core/models/clip.dart';
import '../../../core/models/clip_angle.dart';
import '../../../core/theme/cf_colors.dart';
import '../../../core/theme/cf_radius.dart';
import '../../../core/theme/cf_space.dart';
import '../../../core/widgets/mirror_video.dart';

/// Warna kotak panel di peta mini & Live Edit: atas / bawah.
const kAnglePanelColors = [CfColors.brand, Color(0xFFF59E0B)];

/// Tab Angle: pilih bagian video yang tampil per segmen (ala CapCut), termasuk
/// angle tiap panel saat split-screen atas-bawah.
class AnglePanel extends StatelessWidget {
  const AnglePanel({
    super.key,
    required this.clip,
    required this.angles,
    required this.playbackMs,
    required this.controller,
    required this.cropMode,
    required this.header,
    required this.editPanel,
    required this.onEditPanel,
    required this.onChanged,
    this.onLiveChanged,
    required this.onSeek,
    this.editAngleId,
    this.onClearEditAngleId,
  });

  final Clip clip;
  final List<ClipAngle> angles;
  final ValueNotifier<int> playbackMs;
  final VideoPlayerController? controller;
  final String cropMode;
  final Widget header;

  /// Panel split yang sedang diedit (0 = atas, 1 = bawah).
  final int editPanel;
  final ValueChanged<int> onEditPanel;

  /// Perubahan final (tombol, lepas slider/seret): disimpan + Preview Motion diperbarui.
  final ValueChanged<List<ClipAngle>> onChanged;

  /// Perubahan sementara saat seret/slider (opsional): hanya Live Edit, tanpa setState penuh.
  final ValueChanged<List<ClipAngle>>? onLiveChanged;
  final ValueChanged<int> onSeek;

  /// Id angle yang dikunci dari klik timeline (Hook/Grid) — jangan ikut playhead.
  final String? editAngleId;
  final VoidCallback? onClearEditAngleId;

  static const double targetAspect = 9 / 16;
  static const double panelAspect = targetAspect * 2;

  bool get _isCrop => cropMode == 'auto_frame';

  List<(int, int)> get _splitMoments =>
      ClipAngle.splitMoments(clip.motionSpec, clip.startMs);

  (int, int)? _splitMomentAt(int ms) {
    for (final m in _splitMoments) {
      if (ms >= m.$1 && ms < m.$2) return m;
    }
    return null;
  }

  /// Segmen yang diedit = id terkunci dari timeline, else aktif di playhead.
  (List<ClipAngle>, ClipAngle)? _target() {
    final id = editAngleId;
    if (id != null) {
      final hit = angles.where((a) => a.id == id).firstOrNull;
      if (hit != null) return (angles, hit);
    }
    return ClipAngle.ensureEditable(
      angles,
      playbackMs.value,
      clip.startMs,
      clip.endMs,
    );
  }

  /// Hanya untuk tampilan — jangan belah/buat angle di build.
  ClipAngle? _activeForUi(int ms) {
    final id = editAngleId;
    if (id != null) {
      final locked = angles.where((a) => a.id == id).firstOrNull;
      if (locked != null) return locked;
    }
    final hook =
        angles.where((a) => a.id.startsWith('angle_hook_')).firstOrNull;
    // Playhead di blok Hook (sebelum IN) → prioritaskan Hook.
    // Grid di detik pembuka clip utama tetap milik clip utama.
    if (hook != null &&
        (ms < clip.startMs ||
            (ms >= hook.startMs && ms < hook.endMs))) {
      return hook;
    }
    final hit = ClipAngle.activeAt(angles, ms);
    if (hit != null && !hit.id.startsWith('angle_hook_')) return hit;
    if (ms < clip.startMs) return hook;
    return hit?.id.startsWith('angle_hook_') == true ? null : hit;
  }

  void _emit(List<ClipAngle> next, {required bool live}) {
    if (live && onLiveChanged != null) {
      onLiveChanged!(next);
    } else {
      onChanged(next);
    }
  }

  void _update(ClipAngle Function(ClipAngle a) fn, {bool live = false}) {
    final target = _target();
    if (target == null) return;
    final (list, t) = target;
    final next = fn(t);
    _emit([for (final a in list) a.id == t.id ? next : a], live: live);
  }

  void _setRange(ClipAngle a, int startMs, int endMs) {
    // Hook mandiri: jepit ke blok Hook sebelum IN, bukan ke IN–OUT clip utama.
    var lo = clip.startMs;
    var hi = clip.endMs;
    if (a.id.startsWith('angle_hook_')) {
      final win = ClipAngle.resolveHookWindow(
        clip.editSpec,
        clip.startMs,
        clip.endMs,
      );
      if (win.prepend) {
        lo = win.startMs;
        hi = win.endMs;
      }
    }
    onChanged(
      ClipAngle.withRange(
        angles,
        a.id,
        startMs,
        endMs,
        lo,
        hi,
      ),
    );
  }

  /// Ubah pandangan panel yang sedang diedit (atau angle tunggal).
  void _updateView(ClipAngle Function(ClipAngle v) fn, {bool live = false}) =>
      _update((a) => a.withPanel(a.split ? editPanel : 0, fn), live: live);

  /// Buat angle split di momen split AI (dibatasi rentang kosong di playhead) untuk direvisi.
  void _reviseSplitMoment((int, int) m, {required bool split}) {
    final ms = playbackMs.value;
    final (gs, ge) = ClipAngle.gapAt(angles, ms, clip.startMs, clip.endMs);
    final created = ClipAngle(
      id: ClipAngle.newId(),
      startMs: math.max(gs, m.$1),
      endMs: math.min(ge, m.$2),
      x: split ? 0.3 : 0.5,
      y: split ? 0.42 : 0.5,
      zoom: split ? 1.6 : 1.0,
      split: split,
      x2: 0.7,
      y2: 0.42,
      zoom2: 1.6,
    );
    if (created.endMs - created.startMs < 100) return;
    onEditPanel(0);
    onChanged([...angles, created]);
  }

  void _splitOrAdd() {
    final ms = playbackMs.value < clip.startMs
        ? clip.startMs
        : playbackMs.value;
    final cur = ClipAngle.activeAt(angles, ms) ?? _activeForUi(playbackMs.value);
    if (cur != null) {
      final cut = ms.clamp(cur.startMs + 300, cur.endMs - 300);
      if (cut <= cur.startMs || cut >= cur.endMs) {
        // Di Hook / ujung segmen: jangan potong — biarkan _target mengedit.
        return;
      }
      final second = cur.copyWith(id: ClipAngle.newId(), startMs: cut);
      onChanged([
        for (final a in angles)
          if (a.id == cur.id) a.copyWith(endMs: cut) else a,
        second,
      ]);
      return;
    }
    final ensured = ClipAngle.ensureEditable(
      angles,
      ms,
      clip.startMs,
      clip.endMs,
    );
    if (ensured != null) onChanged(ensured.$1);
  }

  String _fmt(int ms, {int? originMs}) {
    final origin = originMs ?? clip.startMs;
    final rel = (ms - origin) / 1000.0;
    final sign = rel < 0 ? '-' : '';
    final abs = rel.abs();
    final m = abs ~/ 60;
    final s = abs - m * 60;
    return '$sign${m.toString().padLeft(2, '0')}:${s.toStringAsFixed(1).padLeft(4, '0')}';
  }

  String _fmtAngle(ClipAngle a) {
    if (a.id.startsWith('angle_hook_')) {
      final win = ClipAngle.resolveHookWindow(
        clip.editSpec,
        clip.startMs,
        clip.endMs,
      );
      final origin = win.prepend ? win.startMs : clip.startMs;
      return 'Hook ${_fmt(a.startMs, originMs: origin)} – ${_fmt(a.endMs, originMs: origin)}';
    }
    return '${_fmt(a.startMs)} – ${_fmt(a.endMs)}';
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
              final active = _activeForUi(ms);
              final aiSplit = active == null ? _splitMomentAt(ms) : null;
              final panelIdx = active?.split == true ? editPanel : 0;
              final view = active?.panel(panelIdx);
              return ListView(
                padding: const EdgeInsets.all(CfSpace.s4),
                children: [
                  const Text(
                    'Geser video langsung di Live Edit untuk memilih bagian yang tampil, '
                    'scroll / cubit untuk zoom. Tiap segmen bisa punya angle sendiri, termasuk '
                    'angle tiap panel saat split-screen; bagian tanpa angle tetap otomatis.',
                    style: TextStyle(
                      color: CfColors.textTertiary,
                      fontSize: 11,
                      height: 1.4,
                    ),
                  ),
                  if (!_isCrop) ...[
                    const SizedBox(height: 8),
                    _note(
                      'Format kanvas klip ini menampilkan video utuh, jadi angle tunggal hanya '
                      'bekerja lewat zoom. Split atas-bawah tetap bisa diatur penuh.',
                    ),
                  ],
                  if (aiSplit != null) ...[
                    const SizedBox(height: CfSpace.s3),
                    _aiSplitCard(aiSplit),
                  ],
                  const SizedBox(height: CfSpace.s3),
                  RepaintBoundary(child: _miniMap(active, panelIdx)),
                  const SizedBox(height: CfSpace.s3),
                  FilledButton.icon(
                    style: FilledButton.styleFrom(
                      backgroundColor: CfColors.brand,
                      foregroundColor: CfColors.onAccent,
                      padding: const EdgeInsets.symmetric(vertical: 10),
                    ),
                    onPressed: _splitOrAdd,
                    icon: const Icon(LucideIcons.scissors, size: 14),
                    label: Text(
                      active == null
                          ? 'Angle baru di playhead'
                          : 'Potong angle di playhead',
                      style: const TextStyle(fontSize: 12),
                    ),
                  ),
                  const SizedBox(height: CfSpace.s4),
                  _sectionTitle(
                    active == null
                        ? 'Atur angle (membuat segmen 5 dtk di playhead)'
                        : active.id.startsWith('angle_hook_')
                            ? _fmtAngle(active)
                            : 'Angle ${_fmt(active.startMs)} – ${_fmt(active.endMs)}',
                  ),
                  if (active != null) ...[
                    const SizedBox(height: 8),
                    _rangeEditor(active, ms),
                  ],
                  const SizedBox(height: 8),
                  _layoutToggle(active),
                  if (active?.split == true) ...[
                    const SizedBox(height: 8),
                    _panelToggle(),
                  ],
                  const SizedBox(height: 8),
                  Wrap(
                    spacing: 6,
                    runSpacing: 6,
                    children: [
                      _preset('Kiri', LucideIcons.panelLeft, () {
                        _updateView((v) => v.copyWith(x: 0.25));
                      }),
                      _preset('Tengah', LucideIcons.alignCenter, () {
                        _updateView((v) => v.copyWith(x: 0.5, y: 0.5));
                      }),
                      _preset('Kanan', LucideIcons.panelRight, () {
                        _updateView((v) => v.copyWith(x: 0.75));
                      }),
                      _preset('Close-up', LucideIcons.zoomIn, () {
                        _updateView((v) => v.copyWith(zoom: 1.8, y: 0.4));
                      }),
                      _preset('Lebar', LucideIcons.zoomOut, () {
                        _updateView((v) => v.copyWith(zoom: 1.0));
                      }),
                    ],
                  ),
                  const SizedBox(height: 8),
                  _slider(
                    'Zoom',
                    '${(view?.zoom ?? 1).toStringAsFixed(2)}×',
                    view?.zoom ?? 1,
                    1,
                    ClipAngle.maxZoom,
                    (v) => _updateView((a) => a.copyWith(zoom: v), live: true),
                    onEnd: (v) => _updateView((a) => a.copyWith(zoom: v)),
                  ),
                  _slider(
                    'Geser kiri ↔ kanan',
                    '${((view?.x ?? .5) * 100).round()}%',
                    view?.x ?? .5,
                    0,
                    1,
                    (v) => _updateView((a) => a.copyWith(x: v), live: true),
                    onEnd: (v) => _updateView((a) => a.copyWith(x: v)),
                  ),
                  _slider(
                    'Geser atas ↕ bawah',
                    '${((view?.y ?? .5) * 100).round()}%',
                    view?.y ?? .5,
                    0,
                    1,
                    (v) => _updateView((a) => a.copyWith(y: v), live: true),
                    onEnd: (v) => _updateView((a) => a.copyWith(y: v)),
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
                          onPressed: () {
                            onClearEditAngleId?.call();
                            onChanged(const []);
                          },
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
                      'Belum ada. Seluruh klip memakai angle otomatis (ikuti wajah & split AI).',
                      style: TextStyle(
                        color: CfColors.textTertiary,
                        fontSize: 11,
                      ),
                    )
                  else
                    for (final a in angles) _segmentRow(a, ms),
                  if (_splitMoments.isNotEmpty) ...[
                    const SizedBox(height: CfSpace.s3),
                    _sectionTitle('Momen grid / split-screen AI'),
                    const SizedBox(height: 6),
                    Align(
                      alignment: Alignment.centerLeft,
                      child: TextButton.icon(
                        onPressed: () {
                          final merged = ClipAngle.mergeSplitMoments(
                            angles,
                            clip.motionSpec,
                            clip.startMs,
                          );
                          onChanged(merged);
                          if (merged.isNotEmpty) onSeek(merged.first.startMs);
                        },
                        icon: const Icon(LucideIcons.grid2x2, size: 14),
                        label: const Text(
                          'Aktifkan semua sebagai angle grid',
                          style: TextStyle(fontSize: 11.5),
                        ),
                      ),
                    ),
                    const SizedBox(height: 4),
                    Wrap(
                      spacing: 6,
                      runSpacing: 6,
                      children: [
                        for (final m in _splitMoments)
                          ActionChip(
                            onPressed: () {
                              onSeek(m.$1);
                              // Pastikan ada angle split di rentang ini agar bisa diedit.
                              final merged = ClipAngle.mergeSplitMoments(
                                angles,
                                clip.motionSpec,
                                clip.startMs,
                              );
                              final hit = ClipAngle.activeAt(merged, m.$1);
                              if (hit == null || !hit.split) {
                                onChanged(merged);
                              } else if (merged.length != angles.length) {
                                onChanged(merged);
                              }
                              onEditPanel(0);
                            },
                            backgroundColor: const Color(0x22F59E0B),
                            side: const BorderSide(color: Color(0xFFF59E0B)),
                            avatar: const Icon(
                              LucideIcons.rows2,
                              size: 12,
                              color: Color(0xFFF59E0B),
                            ),
                            label: Text(
                              '${_fmt(m.$1)} – ${_fmt(m.$2)}',
                              style: const TextStyle(
                                fontSize: 10,
                                fontFamily: 'monospace',
                                color: CfColors.textPrimary,
                              ),
                            ),
                            visualDensity: VisualDensity.compact,
                          ),
                      ],
                    ),
                  ],
                ],
              );
            },
          ),
        ),
      ],
    );
  }

  /// Rentang segmen dalam detik (relatif awal klip / blok Hook).
  Widget _rangeEditor(ClipAngle a, int ms) {
    final isHook = a.id.startsWith('angle_hook_');
    final win = isHook
        ? ClipAngle.resolveHookWindow(
            clip.editSpec,
            clip.startMs,
            clip.endMs,
          )
        : null;
    // Hook prepend: relatif ke awal blok Hook; clip utama: relatif IN.
    final rel = (isHook && win != null && win.prepend)
        ? win.startMs
        : clip.startMs;
    return Container(
      padding: const EdgeInsets.all(8),
      decoration: BoxDecoration(
        color: CfColors.surfaceRaised,
        borderRadius: CfRadius.bSm,
        border: Border.all(color: CfColors.border),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          if (isHook)
            const Padding(
              padding: EdgeInsets.only(bottom: 6),
              child: Text(
                'Grid Hook mandiri (sebelum IN) — tidak menyatu dengan clip utama.',
                style: TextStyle(
                  color: Color(0xFFE11D48),
                  fontSize: 10.5,
                  fontWeight: FontWeight.w600,
                ),
              ),
            ),
          Row(
            children: [
              Expanded(
                child: _TimeField(
                  label: 'Mulai',
                  relMs: a.startMs - rel,
                  onSubmit: (v) => _setRange(a, rel + v, a.endMs),
                  onPlayhead: () => _setRange(a, ms, a.endMs),
                ),
              ),
              const SizedBox(width: 8),
              Expanded(
                child: _TimeField(
                  label: 'Selesai',
                  relMs: a.endMs - rel,
                  onSubmit: (v) => _setRange(a, a.startMs, rel + v),
                  onPlayhead: () => _setRange(a, a.startMs, ms),
                ),
              ),
            ],
          ),
          const SizedBox(height: 6),
          Text(
            'Durasi ${((a.endMs - a.startMs) / 1000).toStringAsFixed(1)} dtk · '
            'ketik detik (28.5 atau 0:28.5) lalu Enter; ikon ⌖ = ambil posisi playhead.',
            style: const TextStyle(color: CfColors.textTertiary, fontSize: 10),
          ),
        ],
      ),
    );
  }

  Widget _aiSplitCard((int, int) m) {
    return Container(
      padding: const EdgeInsets.all(10),
      decoration: BoxDecoration(
        color: kAnglePanelColors[1].withValues(alpha: 0.1),
        borderRadius: CfRadius.bSm,
        border: Border.all(color: kAnglePanelColors[1].withValues(alpha: 0.5)),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Icon(LucideIcons.rows2, size: 14, color: kAnglePanelColors[1]),
              const SizedBox(width: 6),
              Expanded(
                child: Text(
                  'Split-screen AI ${_fmt(m.$1)} – ${_fmt(m.$2)}',
                  style: const TextStyle(
                    color: CfColors.textPrimary,
                    fontSize: 12,
                    fontWeight: FontWeight.w600,
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: 4),
          const Text(
            'Revisi angle panel atas & bawah, atau ganti momen ini jadi satu angle.',
            style: TextStyle(color: CfColors.textSecondary, fontSize: 11),
          ),
          const SizedBox(height: 8),
          Wrap(
            spacing: 6,
            runSpacing: 6,
            children: [
              FilledButton.tonalIcon(
                onPressed: () => _reviseSplitMoment(m, split: true),
                icon: const Icon(LucideIcons.rows2, size: 13),
                label: const Text(
                  'Atur angle panel',
                  style: TextStyle(fontSize: 11),
                ),
              ),
              OutlinedButton.icon(
                onPressed: () => _reviseSplitMoment(m, split: false),
                icon: const Icon(LucideIcons.square, size: 13),
                label: const Text(
                  'Jadikan satu angle',
                  style: TextStyle(fontSize: 11),
                ),
              ),
            ],
          ),
        ],
      ),
    );
  }

  Widget _layoutToggle(ClipAngle? active) {
    final split = active?.split ?? false;
    Widget opt(String label, IconData icon, bool on, VoidCallback onTap) {
      return Expanded(
        child: InkWell(
          onTap: onTap,
          borderRadius: BorderRadius.circular(6),
          child: Container(
            padding: const EdgeInsets.symmetric(vertical: 7),
            decoration: BoxDecoration(
              color: on
                  ? CfColors.brand.withValues(alpha: 0.18)
                  : Colors.transparent,
              borderRadius: BorderRadius.circular(6),
            ),
            child: Row(
              mainAxisAlignment: MainAxisAlignment.center,
              children: [
                Icon(
                  icon,
                  size: 13,
                  color: on ? CfColors.brand : CfColors.textTertiary,
                ),
                const SizedBox(width: 6),
                Text(
                  label,
                  style: TextStyle(
                    fontSize: 11,
                    fontWeight: FontWeight.w600,
                    color: on ? CfColors.brand : CfColors.textSecondary,
                  ),
                ),
              ],
            ),
          ),
        ),
      );
    }

    return Container(
      padding: const EdgeInsets.all(2),
      decoration: BoxDecoration(
        color: CfColors.surfaceRaised,
        borderRadius: BorderRadius.circular(8),
        border: Border.all(color: CfColors.border),
      ),
      child: Row(
        children: [
          opt('Satu angle', LucideIcons.square, !split, () {
            if (split) _update((a) => a.copyWith(split: false));
          }),
          opt('Split atas-bawah', LucideIcons.rows2, split, () {
            if (!split) {
              onEditPanel(0);
              _update(
                (a) => a.copyWith(
                  split: true,
                  x: 0.3,
                  y: 0.42,
                  zoom: math.max(a.zoom, 1.6),
                ),
              );
            }
          }),
        ],
      ),
    );
  }

  Widget _panelToggle() {
    return Row(
      children: [
        for (final i in [0, 1]) ...[
          if (i == 1) const SizedBox(width: 6),
          Expanded(
            child: OutlinedButton(
              style: OutlinedButton.styleFrom(
                backgroundColor: editPanel == i
                    ? kAnglePanelColors[i].withValues(alpha: 0.15)
                    : null,
                side: BorderSide(
                  color: editPanel == i
                      ? kAnglePanelColors[i]
                      : CfColors.border,
                ),
                padding: const EdgeInsets.symmetric(vertical: 6),
              ),
              onPressed: () => onEditPanel(i),
              child: Text(
                i == 0 ? 'Panel atas' : 'Panel bawah',
                style: TextStyle(
                  fontSize: 11,
                  color: editPanel == i
                      ? kAnglePanelColors[i]
                      : CfColors.textSecondary,
                  fontWeight: FontWeight.w600,
                ),
              ),
            ),
          ),
        ],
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
    ValueChanged<double> onChanged, {
    ValueChanged<double>? onEnd,
  }) {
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
            onChangeEnd: onEnd,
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
              fontFamily: 'monospace',
            ),
          ),
        ),
      ],
    );
  }

  /// Seluruh frame sumber + kotak bagian yang tampil (dua kotak saat split); kotak bisa diseret.
  Widget _miniMap(ClipAngle? active, int panelIdx) {
    final c = controller;
    if (c == null || !c.value.isInitialized) return const SizedBox.shrink();
    final srcAspect = c.value.aspectRatio;
    final angle = active ?? const ClipAngle(id: '_', startMs: 0, endMs: 1);
    final split = angle.split;
    final wins = <Rect>[
      if (split)
        for (final i in [0, 1])
          angle
              .panel(i)
              .cropWindow(srcAspect: srcAspect, targetAspect: panelAspect)
      else if (_isCrop)
        angle.cropWindow(srcAspect: srcAspect, targetAspect: targetAspect),
    ];
    return AspectRatio(
      aspectRatio: srcAspect,
      child: LayoutBuilder(
        builder: (_, box) {
          final w = box.maxWidth;
          final h = box.maxHeight;
          return GestureDetector(
            onPanUpdate: (d) => _updateView(
              (v) => v.copyWith(x: v.x + d.delta.dx / w, y: v.y + d.delta.dy / h),
              live: true,
            ),
            onPanEnd: (_) => _updateView((v) => v),
            onTapDown: (d) => _updateView(
              (v) => v.copyWith(
                x: d.localPosition.dx / w,
                y: d.localPosition.dy / h,
              ),
            ),
            child: ClipRRect(
              borderRadius: CfRadius.bSm,
              child: Stack(
                fit: StackFit.expand,
                children: [
                  MirrorVideo(controller: c),
                  if (wins.isNotEmpty) ...[
                    CustomPaint(painter: _DimOutside(wins)),
                    for (var i = 0; i < wins.length; i++)
                      Positioned(
                        left: wins[i].left * w,
                        top: wins[i].top * h,
                        width: wins[i].width * w,
                        height: wins[i].height * h,
                        child: Container(
                          decoration: BoxDecoration(
                            border: Border.all(
                              color: active == null
                                  ? Colors.white54
                                  : kAnglePanelColors[split ? i : 0]
                                        .withValues(
                                          alpha: !split || i == panelIdx
                                              ? 1
                                              : 0.45,
                                        ),
                              width: !split || i == panelIdx ? 2 : 1,
                            ),
                          ),
                          alignment: Alignment.topLeft,
                          child: split
                              ? Container(
                                  color: kAnglePanelColors[i],
                                  padding: const EdgeInsets.symmetric(
                                    horizontal: 3,
                                  ),
                                  child: Text(
                                    i == 0 ? 'atas' : 'bawah',
                                    style: const TextStyle(
                                      fontSize: 8,
                                      color: Colors.black,
                                      fontWeight: FontWeight.w700,
                                    ),
                                  ),
                                )
                              : null,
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
                            : split
                            ? 'Seret untuk pindah panel ${panelIdx == 0 ? 'atas' : 'bawah'}'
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
                a.split ? LucideIcons.rows2 : LucideIcons.video,
                size: 13,
                color: selected ? CfColors.selection : CfColors.textTertiary,
              ),
              const SizedBox(width: 8),
              Text(
                _fmtAngle(a),
                style: const TextStyle(
                  color: CfColors.textPrimary,
                  fontSize: 11,
                  fontFamily: 'monospace',
                ),
              ),
              const SizedBox(width: 8),
              Expanded(
                child: Text(
                  a.split
                      ? 'split · ${_side(a.x)} / ${_side(a.x2)}'
                      : '${a.zoom.toStringAsFixed(1)}× · ${_side(a.x)}',
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(
                    color: CfColors.textTertiary,
                    fontSize: 11,
                  ),
                ),
              ),
              InkWell(
                borderRadius: BorderRadius.circular(10),
                onTap: () => onChanged([
                  for (final x in angles)
                    if (x.id != a.id) x,
                ]),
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

/// Kolom waktu (detik relatif klip) yang tetap bisa diketik walau panel dibangun ulang tiap frame.
class _TimeField extends StatefulWidget {
  const _TimeField({
    required this.label,
    required this.relMs,
    required this.onSubmit,
    required this.onPlayhead,
  });

  final String label;
  final int relMs;
  final ValueChanged<int> onSubmit;
  final VoidCallback onPlayhead;

  @override
  State<_TimeField> createState() => _TimeFieldState();
}

class _TimeFieldState extends State<_TimeField> {
  late final _ctl = TextEditingController(text: _format(widget.relMs));
  final _focus = FocusNode();

  static String _format(int ms) {
    final s = ms / 1000;
    final m = s ~/ 60;
    return m > 0
        ? '$m:${(s - m * 60).toStringAsFixed(1).padLeft(4, '0')}'
        : s.toStringAsFixed(1);
  }

  /// "28.5", "28,5", "0:28.5" -> ms.
  static int? _parse(String raw) {
    final t = raw.trim().replaceAll(',', '.');
    if (t.isEmpty) return null;
    final parts = t.split(':');
    double total = 0;
    for (final p in parts) {
      final v = double.tryParse(p);
      if (v == null || v < 0) return null;
      total = total * 60 + v;
    }
    return (total * 1000).round();
  }

  @override
  void initState() {
    super.initState();
    _focus.addListener(() {
      if (!_focus.hasFocus) _submit();
    });
  }

  @override
  void didUpdateWidget(_TimeField old) {
    super.didUpdateWidget(old);
    if (!_focus.hasFocus && old.relMs != widget.relMs) {
      _ctl.text = _format(widget.relMs);
    }
  }

  void _submit() {
    final v = _parse(_ctl.text);
    if (v == null || v == widget.relMs) {
      _ctl.text = _format(widget.relMs);
      return;
    }
    widget.onSubmit(v);
  }

  @override
  void dispose() {
    _ctl.dispose();
    _focus.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return Row(
      children: [
        Expanded(
          child: TextField(
            controller: _ctl,
            focusNode: _focus,
            onSubmitted: (_) => _submit(),
            style: const TextStyle(
              color: CfColors.textPrimary,
              fontSize: 12,
              fontFamily: 'monospace',
            ),
            decoration: InputDecoration(
              labelText: widget.label,
              labelStyle: const TextStyle(fontSize: 11),
              suffixText: 'dtk',
              isDense: true,
              contentPadding: const EdgeInsets.symmetric(
                horizontal: 8,
                vertical: 8,
              ),
              border: const OutlineInputBorder(),
            ),
          ),
        ),
        Tooltip(
          message: '${widget.label} = posisi playhead',
          child: IconButton(
            visualDensity: VisualDensity.compact,
            iconSize: 15,
            onPressed: widget.onPlayhead,
            icon: const Icon(LucideIcons.crosshair, color: CfColors.brand),
          ),
        ),
      ],
    );
  }
}

class _DimOutside extends CustomPainter {
  _DimOutside(this.wins);
  final List<Rect> wins;

  @override
  void paint(Canvas canvas, Size size) {
    var path = Path()..addRect(Offset.zero & size);
    for (final win in wins) {
      path = Path.combine(
        PathOperation.difference,
        path,
        Path()
          ..addRect(
            Rect.fromLTWH(
              win.left * size.width,
              win.top * size.height,
              win.width * size.width,
              win.height * size.height,
            ),
          ),
      );
    }
    canvas.drawPath(path, Paint()..color = Colors.black.withValues(alpha: 0.55));
  }

  @override
  bool shouldRepaint(_DimOutside old) => old.wins != wins;
}
