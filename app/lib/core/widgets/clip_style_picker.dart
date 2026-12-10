import 'dart:async';

import 'package:dio/dio.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';

import '../models/gaming_layout.dart';
import '../network/api_client.dart';
import '../providers/clipforge_providers.dart';
import '../theme/cf_colors.dart';
import '../theme/cf_radius.dart';
import '../theme/cf_space.dart';

/// Pilihan gaya klip untuk AI Motion Director + aksi "Pelajari gaya baru" dari video referensi.
class ClipStylePicker extends ConsumerStatefulWidget {
  const ClipStylePicker({
    super.key,
    this.enabled = true,
    this.onGamingTranscriptModeChanged,
  });

  final bool enabled;

  /// Dipanggil saat mode transcript Gaming diganti (Review: apply filter ke klip aktif).
  final ValueChanged<GamingTranscriptMode>? onGamingTranscriptModeChanged;

  @override
  ConsumerState<ClipStylePicker> createState() => _ClipStylePickerState();
}

class _ClipStylePickerState extends ConsumerState<ClipStylePicker> {
  String? _tabOverride;
  String? _lastSelectedId;

  static bool _isGamingEntry(Map<String, dynamic> s) {
    final id = s['id']?.toString();
    return isGamingStyleId(id) || (id?.contains('gaming') ?? false);
  }

  @override
  Widget build(BuildContext context) {
    final stylesAsync = ref.watch(clipStylesProvider);
    final selected = ref.watch(selectedClipStyleProvider);
    final pinnedIds = ref.watch(pinnedPodcastStylesProvider);
    final styles = stylesAsync.value ?? const <Map<String, dynamic>>[];
    final current = styles.where((s) => s['id'] == selected).firstOrNull;
    final enabled = widget.enabled;

    if (_lastSelectedId != selected) {
      _lastSelectedId = selected;
      _tabOverride = isGamingStyleId(selected) ? 'gaming' : 'podcast';
    }
    final activeTab =
        _tabOverride ?? (isGamingStyleId(selected) ? 'gaming' : 'podcast');

    final gamingStyles = styles.where(_isGamingEntry).toList();
    final podcastStyles = styles.where((s) => !_isGamingEntry(s)).toList();
    final visibleStyles = activeTab == 'gaming' ? gamingStyles : podcastStyles;

    final pinnedIdSet = pinnedIds.toSet();
    final podcastById = <String, Map<String, dynamic>>{
      for (final s in podcastStyles)
        if (s['id'] != null) s['id'].toString(): s,
    };
    final pinnedPodcastStyles = <Map<String, dynamic>>[
      for (final id in pinnedIds)
        if (podcastById.containsKey(id)) podcastById[id]!,
    ];
    final unpinnedPodcastStyles = <Map<String, dynamic>>[
      for (final s in podcastStyles)
        if (!pinnedIdSet.contains(s['id']?.toString())) s,
    ];

    Widget buildChip(Map<String, dynamic> s, {required bool allowPin}) {
      final id = s['id']?.toString() ?? '';
      final isPinned = allowPin && pinnedIdSet.contains(id);
      return _StyleChip(
        style: s,
        selected: s['id'] == selected,
        pinned: isPinned,
        onTap: enabled
            ? () => ref
                .read(selectedClipStyleProvider.notifier)
                .select(id)
            : null,
        onTogglePin: allowPin && enabled
            ? () => ref.read(pinnedPodcastStylesProvider.notifier).toggle(id)
            : null,
        onDelete: enabled && s['source'] != 'builtin'
            ? () => _confirmDelete(context, ref, s)
            : null,
      );
    }

    Widget tabButton(String id, String label, IconData icon, int count) {
      final active = activeTab == id;
      return Expanded(
        child: InkWell(
          onTap: () => setState(() => _tabOverride = id),
          borderRadius: const BorderRadius.all(CfRadius.sm),
          child: AnimatedContainer(
            duration: const Duration(milliseconds: 140),
            padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 6),
            decoration: BoxDecoration(
              color: active
                  ? CfColors.brand.withValues(alpha: 0.16)
                  : Colors.transparent,
              borderRadius: const BorderRadius.all(CfRadius.sm),
              border: Border.all(
                color: active
                    ? CfColors.brand.withValues(alpha: 0.55)
                    : Colors.transparent,
              ),
            ),
            child: Row(
              mainAxisAlignment: MainAxisAlignment.center,
              mainAxisSize: MainAxisSize.min,
              children: [
                Icon(
                  icon,
                  size: 12,
                  color: active ? CfColors.brand : CfColors.textTertiary,
                ),
                const SizedBox(width: 5),
                Flexible(
                  child: Text(
                    '$label ($count)',
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(
                      color: active ? CfColors.textPrimary : CfColors.textSecondary,
                      fontSize: 11,
                      fontWeight: active ? FontWeight.w700 : FontWeight.w500,
                    ),
                  ),
                ),
              ],
            ),
          ),
        ),
      );
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Row(
          children: [
            const Icon(LucideIcons.palette, size: 13, color: CfColors.textSecondary),
            const SizedBox(width: 6),
            const Text(
              'Gaya Edit',
              maxLines: 1,
              style: TextStyle(
                color: CfColors.textSecondary,
                fontSize: 11,
                fontWeight: FontWeight.w600,
              ),
            ),
            const Spacer(),
            Flexible(
              flex: 4,
              child: TextButton.icon(
                style: TextButton.styleFrom(
                  foregroundColor: CfColors.brand,
                  padding: const EdgeInsets.symmetric(horizontal: 8),
                  minimumSize: const Size(0, 28),
                  textStyle: const TextStyle(fontSize: 11, fontWeight: FontWeight.w600),
                ),
                icon: const Icon(LucideIcons.wandSparkles, size: 13),
                label: const Text(
                  'Pelajari gaya baru',
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                ),
                onPressed: enabled ? () => _showLearnDialog(context, ref) : null,
              ),
            ),
          ],
        ),
        const SizedBox(height: CfSpace.s2),
        if (stylesAsync.isLoading && styles.isEmpty)
          const LinearProgressIndicator(minHeight: 2)
        else ...[
          Container(
            padding: const EdgeInsets.all(3),
            decoration: BoxDecoration(
              color: CfColors.surfaceRaised,
              borderRadius: const BorderRadius.all(CfRadius.md),
              border: Border.all(color: CfColors.border),
            ),
            child: Row(
              children: [
                tabButton('podcast', 'Podcast', LucideIcons.mic, podcastStyles.length),
                const SizedBox(width: 4),
                tabButton('gaming', 'Gaming', LucideIcons.gamepad2, gamingStyles.length),
              ],
            ),
          ),
          const SizedBox(height: CfSpace.s2),
          Container(
            width: double.infinity,
            padding: const EdgeInsets.all(8),
            decoration: BoxDecoration(
              color: CfColors.surfaceRaised.withValues(alpha: 0.55),
              borderRadius: const BorderRadius.all(CfRadius.md),
              border: Border.all(color: CfColors.border.withValues(alpha: 0.7)),
            ),
            child: visibleStyles.isEmpty
                ? const Text(
                    'Belum ada template di kategori ini.',
                    style: TextStyle(color: CfColors.textTertiary, fontSize: 11),
                  )
                : activeTab == 'podcast' && pinnedPodcastStyles.isNotEmpty
                    ? Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Row(
                            children: [
                              const Icon(
                                LucideIcons.pin,
                                size: 10,
                                color: CfColors.brand,
                              ),
                              const SizedBox(width: 4),
                              Text(
                                'Disematkan (${pinnedPodcastStyles.length})',
                                style: const TextStyle(
                                  color: CfColors.brand,
                                  fontSize: 10,
                                  fontWeight: FontWeight.w600,
                                ),
                              ),
                            ],
                          ),
                          const SizedBox(height: 6),
                          Wrap(
                            spacing: 6,
                            runSpacing: 6,
                            children: [
                              for (final s in pinnedPodcastStyles)
                                buildChip(s, allowPin: true),
                            ],
                          ),
                          if (unpinnedPodcastStyles.isNotEmpty) ...[
                            Padding(
                              padding: const EdgeInsets.symmetric(vertical: 8),
                              child: Divider(
                                height: 1,
                                thickness: 1,
                                color: CfColors.border.withValues(alpha: 0.55),
                              ),
                            ),
                            Wrap(
                              spacing: 6,
                              runSpacing: 6,
                              children: [
                                for (final s in unpinnedPodcastStyles)
                                  buildChip(s, allowPin: true),
                              ],
                            ),
                          ],
                        ],
                      )
                    : Wrap(
                        spacing: 6,
                        runSpacing: 6,
                        children: [
                          for (final s in visibleStyles)
                            buildChip(s, allowPin: activeTab == 'podcast'),
                        ],
                      ),
          ),
        ],
        if (current != null &&
            (current['description'] as String? ?? '').isNotEmpty) ...[
          const SizedBox(height: CfSpace.s2),
          Text(
            current['description'] as String,
            style: const TextStyle(color: CfColors.textTertiary, fontSize: 10.5),
          ),
        ],
        if (isGamingStyleId(selected)) ...[
          const SizedBox(height: CfSpace.s3),
          const Text(
            'Mode transcript',
            style: TextStyle(
              color: CfColors.textSecondary,
              fontSize: 11,
              fontWeight: FontWeight.w600,
            ),
          ),
          const SizedBox(height: 6),
          Builder(builder: (_) {
            final mode = ref.watch(selectedGamingTranscriptModeProvider);
            return Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Wrap(
                  spacing: 6,
                  runSpacing: 6,
                  children: [
                    for (final m in GamingTranscriptMode.values)
                      ChoiceChip(
                        label: Text(
                          m.label,
                          style: const TextStyle(fontSize: 11),
                        ),
                        selected: mode == m,
                        onSelected: enabled
                            ? (_) {
                                ref
                                    .read(selectedGamingTranscriptModeProvider
                                        .notifier)
                                    .select(m);
                                widget.onGamingTranscriptModeChanged?.call(m);
                              }
                            : null,
                        selectedColor: const Color(0xFF1E3A8A),
                        labelStyle: TextStyle(
                          color: mode == m
                              ? const Color(0xFF93C5FD)
                              : CfColors.textSecondary,
                        ),
                        backgroundColor: CfColors.surfaceRaised,
                        side: BorderSide(
                          color: mode == m
                              ? const Color(0xFF3B82F6)
                              : CfColors.border,
                        ),
                        visualDensity: VisualDensity.compact,
                      ),
                  ],
                ),
                const SizedBox(height: 4),
                Text(
                  mode.hint,
                  style: const TextStyle(
                    color: CfColors.textTertiary,
                    fontSize: 10.5,
                  ),
                ),
              ],
            );
          }),
        ],
      ],
    );
  }

  Future<void> _confirmDelete(
    BuildContext context,
    WidgetRef ref,
    Map<String, dynamic> style,
  ) async {
    final ok = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        backgroundColor: CfColors.surface,
        title: const Text('Hapus gaya?'),
        content: Text('Gaya "${style['name']}" akan dihapus permanen.'),
        actions: [
          TextButton(onPressed: () => Navigator.pop(ctx, false), child: const Text('Batal')),
          TextButton(
            onPressed: () => Navigator.pop(ctx, true),
            child: const Text('Hapus', style: TextStyle(color: CfColors.error)),
          ),
        ],
      ),
    );
    if (ok != true) return;
    final deletedId = style['id'] as String;
    await deleteClipStyle(ref, deletedId);
    ref.read(pinnedPodcastStylesProvider.notifier).unpin(deletedId);
    if (ref.read(selectedClipStyleProvider) == deletedId) {
      ref.read(selectedClipStyleProvider.notifier).select('explainer');
    }
  }

  Future<void> _showLearnDialog(BuildContext context, WidgetRef ref) async {
    final learned = await showDialog<Map<String, dynamic>>(
      context: context,
      barrierDismissible: false,
      builder: (_) => const LearnStyleDialog(),
    );
    if (learned == null || learned['id'] == null) return;
    ref.read(selectedClipStyleProvider.notifier).select(learned['id'] as String);
    if (context.mounted) {
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          content: Text('Gaya "${learned['name']}" dipelajari & dipilih.'),
          backgroundColor: CfColors.surfaceHigh,
        ),
      );
    }
  }
}

class _StyleChip extends StatelessWidget {
  const _StyleChip({
    required this.style,
    required this.selected,
    this.pinned = false,
    this.onTap,
    this.onTogglePin,
    this.onDelete,
  });

  final Map<String, dynamic> style;
  final bool selected;
  final bool pinned;
  final VoidCallback? onTap;
  final VoidCallback? onTogglePin;
  final VoidCallback? onDelete;

  @override
  Widget build(BuildContext context) {
    final learned = style['source'] == 'learned';
    final color = selected ? CfColors.brand : CfColors.textSecondary;
    final pinColor = pinned
        ? CfColors.brand
        : CfColors.textTertiary.withValues(alpha: 0.7);
    return Tooltip(
      message: (style['description'] as String?) ?? '',
      waitDuration: const Duration(milliseconds: 500),
      child: InkWell(
        borderRadius: CfRadius.bMd,
        onTap: onTap,
        onSecondaryTap: onTogglePin,
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
          decoration: BoxDecoration(
            color: selected
                ? CfColors.brand.withValues(alpha: 0.14)
                : CfColors.surfaceRaised,
            borderRadius: CfRadius.bMd,
            border: Border.all(
              color: selected
                  ? CfColors.brand.withValues(alpha: 0.6)
                  : pinned
                      ? CfColors.brand.withValues(alpha: 0.28)
                      : CfColors.border,
            ),
          ),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              if (learned) ...[
                Icon(LucideIcons.sparkles, size: 11, color: color),
                const SizedBox(width: 4),
              ],
              Flexible(
                child: Text(
                  style['name']?.toString() ?? style['id'].toString(),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    color: selected ? CfColors.textPrimary : CfColors.textSecondary,
                    fontSize: 11,
                    fontWeight: selected ? FontWeight.w700 : FontWeight.w500,
                  ),
                ),
              ),
              if (onTogglePin != null) ...[
                const SizedBox(width: 5),
                Tooltip(
                  message: pinned ? 'Lepas sematan' : 'Sematkan ke atas',
                  waitDuration: const Duration(milliseconds: 350),
                  child: InkWell(
                    borderRadius: CfRadius.bSm,
                    onTap: onTogglePin,
                    child: Padding(
                      padding: const EdgeInsets.all(2),
                      child: Icon(
                        LucideIcons.pin,
                        size: 11,
                        color: pinColor,
                      ),
                    ),
                  ),
                ),
              ],
              if (onDelete != null) ...[
                const SizedBox(width: 4),
                InkWell(
                  onTap: onDelete,
                  child: Icon(LucideIcons.x, size: 11, color: color),
                ),
              ],
            ],
          ),
        ),
      ),
    );
  }
}

/// Dialog untuk mempelajari gaya edit baru dari video referensi, dengan progres nyata & cancel.
class LearnStyleDialog extends ConsumerStatefulWidget {
  const LearnStyleDialog({super.key});

  @override
  ConsumerState<LearnStyleDialog> createState() => _LearnStyleDialogState();
}

class _LearnStyleDialogState extends ConsumerState<LearnStyleDialog> {
  final _pathController = TextEditingController();
  final _nameController = TextEditingController();
  bool _busy = false;
  bool _cancelling = false;
  bool _cancelled = false;
  String? _error;
  String? _taskId;
  CancelToken? _cancelToken;
  Timer? _poll;
  String _stageLabel = 'Menganalisis video... biasanya 30–60 detik.';
  double? _percent;
  int _lastEventSeq = 0;

  @override
  void dispose() {
    _poll?.cancel();
    _cancelToken?.cancel('dialog_disposed');
    final tid = _taskId;
    if (_busy && tid != null) {
      unawaited(cancelLearnClipStyle(ref, tid));
    }
    _pathController.dispose();
    _nameController.dispose();
    super.dispose();
  }

  Future<void> _pollProgress() async {
    final tid = _taskId;
    if (tid == null || !_busy) return;
    final res = await fetchTaskProgress(ref, tid);
    if (!mounted || res == null) return;
    final seq = (res['event_sequence'] as num?)?.toInt() ?? 0;
    if (seq > 0 && _lastEventSeq > 0 && seq < _lastEventSeq) return;
    if (seq > _lastEventSeq) _lastEventSeq = seq;
    final stage = res['stage']?.toString() ?? '';
    if (_cancelled && stage != 'cancelled') return;
    setState(() {
      _stageLabel = res['detail']?.toString() ??
          res['label']?.toString() ??
          _stageLabel;
      final pct = (res['percent'] as num?)?.toDouble();
      if (pct != null && pct > 0) _percent = pct.clamp(0, 100);
      if (stage == 'cancelled') {
        _cancelled = true;
      }
    });
  }

  Future<void> _cancelRunning() async {
    if (!_busy || _cancelling) return;
    final tid = _taskId;
    setState(() {
      _cancelling = true;
      _stageLabel = 'Membatalkan analisis gaya & menghentikan FFmpeg…';
    });
    if (tid != null) {
      await cancelLearnClipStyle(ref, tid);
    }
    _cancelToken?.cancel('user_cancelled');
  }

  Future<void> _submit() async {
    final path = _pathController.text.trim().replaceAll('"', '');
    if (path.isEmpty) {
      setState(() => _error = 'Isi path video referensi.');
      return;
    }
    final tid = newClientTaskId('learn_style');
    final token = CancelToken();
    _poll?.cancel();
    setState(() {
      _busy = true;
      _cancelling = false;
      _cancelled = false;
      _error = null;
      _taskId = tid;
      _cancelToken = token;
      _percent = null;
      _lastEventSeq = 0;
      _stageLabel = 'Memulai analisis video referensi…';
    });
    _poll = Timer.periodic(const Duration(milliseconds: 400), (_) => _pollProgress());
    try {
      final style = await learnClipStyle(
        ref,
        path,
        name: _nameController.text.trim(),
        taskId: tid,
        cancelToken: token,
      );
      if (_cancelled || token.isCancelled) return;
      if (mounted) Navigator.pop(context, style);
    } on ApiException catch (e) {
      if (!mounted) return;
      if (e.isCancelled || _cancelling) {
        setState(() {
          _cancelled = true;
          _stageLabel = 'Pelajari gaya dibatalkan. Gaya sebelumnya tetap aman.';
        });
      } else {
        setState(() => _error = e.message);
      }
    } catch (e) {
      if (!mounted) return;
      if (_cancelling || token.isCancelled) {
        setState(() {
          _cancelled = true;
          _stageLabel = 'Pelajari gaya dibatalkan. Gaya sebelumnya tetap aman.';
        });
      } else {
        setState(() => _error = e.toString());
      }
    } finally {
      _poll?.cancel();
      if (mounted) {
        setState(() {
          _busy = false;
          _cancelling = false;
        });
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      backgroundColor: CfColors.surface,
      title: const Row(
        children: [
          Icon(LucideIcons.wandSparkles, size: 18, color: CfColors.brand),
          SizedBox(width: 8),
          Expanded(
            child: Text(
              'Pelajari Gaya dari Video',
              overflow: TextOverflow.ellipsis,
              style: TextStyle(fontSize: 15),
            ),
          ),
        ],
      ),
      content: SizedBox(
        width: 460,
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
            const Text(
              'Gemini melihat beberapa frame dan ritme potongan video contoh, lalu menyimpan '
              'gaya editnya (kamera, caption, grafis, color grade) supaya bisa dipakai di klip lain.',
              style: TextStyle(color: CfColors.textSecondary, fontSize: 11.5),
            ),
            const SizedBox(height: CfSpace.s4),
            TextField(
              controller: _pathController,
              enabled: !_busy,
              autofocus: true,
              decoration: const InputDecoration(
                labelText: 'Path video referensi',
                hintText: r'C:\Users\...\Downloads\contoh.mp4',
                isDense: true,
              ),
              onSubmitted: (_) => _submit(),
            ),
            const SizedBox(height: CfSpace.s3),
            TextField(
              controller: _nameController,
              enabled: !_busy,
              decoration: const InputDecoration(
                labelText: 'Nama gaya (opsional)',
                isDense: true,
              ),
              onSubmitted: (_) => _submit(),
            ),
            if (_busy) ...[
              const SizedBox(height: CfSpace.s4),
              LinearProgressIndicator(
                minHeight: 3,
                value: _percent != null ? (_percent! / 100.0) : null,
              ),
              const SizedBox(height: 6),
              Text(
                _percent != null ? '$_stageLabel (${_percent!.round()}%)' : _stageLabel,
                style: const TextStyle(color: CfColors.textTertiary, fontSize: 11),
              ),
            ],
            if (!_busy && _cancelled) ...[
              const SizedBox(height: CfSpace.s3),
              Text(
                _stageLabel,
                style: const TextStyle(color: Colors.orangeAccent, fontSize: 11.5),
              ),
            ],
            if (_error != null) ...[
              const SizedBox(height: CfSpace.s3),
              Text(_error!, style: const TextStyle(color: CfColors.error, fontSize: 11.5)),
            ],
            ],
          ),
        ),
      ),
      actions: [
        TextButton(
          onPressed: _busy
              ? (_cancelling ? null : _cancelRunning)
              : () => Navigator.pop(context),
          child: Text(
            _busy
                ? (_cancelling ? 'Membatalkan...' : 'Batalkan')
                : 'Tutup',
            style: TextStyle(
              color: _busy && !_cancelling ? CfColors.error : null,
            ),
          ),
        ),
        ElevatedButton(
          style: ElevatedButton.styleFrom(
            backgroundColor: CfColors.brand,
            foregroundColor: Colors.black,
          ),
          onPressed: _busy ? null : _submit,
          child: const Text('Pelajari'),
        ),
      ],
    );
  }
}
