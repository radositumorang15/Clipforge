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
class ClipStylePicker extends ConsumerWidget {
  const ClipStylePicker({
    super.key,
    this.enabled = true,
    this.onGamingTranscriptModeChanged,
  });

  final bool enabled;

  /// Dipanggil saat mode transcript Gaming diganti (Review: apply filter ke klip aktif).
  final ValueChanged<GamingTranscriptMode>? onGamingTranscriptModeChanged;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final stylesAsync = ref.watch(clipStylesProvider);
    final selected = ref.watch(selectedClipStyleProvider);
    final styles = stylesAsync.value ?? const <Map<String, dynamic>>[];
    final current = styles.where((s) => s['id'] == selected).firstOrNull;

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
        else
          Wrap(
            spacing: 6,
            runSpacing: 6,
            children: [
              for (final s in styles)
                _StyleChip(
                  style: s,
                  selected: s['id'] == selected,
                  onTap: enabled
                      ? () => ref
                          .read(selectedClipStyleProvider.notifier)
                          .select(s['id'] as String)
                      : null,
                  onDelete: enabled && s['source'] != 'builtin'
                      ? () => _confirmDelete(context, ref, s)
                      : null,
                ),
            ],
          ),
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
                                onGamingTranscriptModeChanged?.call(m);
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
    await deleteClipStyle(ref, style['id'] as String);
    if (ref.read(selectedClipStyleProvider) == style['id']) {
      ref.read(selectedClipStyleProvider.notifier).select('explainer');
    }
  }

  Future<void> _showLearnDialog(BuildContext context, WidgetRef ref) async {
    final learned = await showDialog<Map<String, dynamic>>(
      context: context,
      barrierDismissible: false,
      builder: (_) => const _LearnStyleDialog(),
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
    this.onTap,
    this.onDelete,
  });

  final Map<String, dynamic> style;
  final bool selected;
  final VoidCallback? onTap;
  final VoidCallback? onDelete;

  @override
  Widget build(BuildContext context) {
    final learned = style['source'] == 'learned';
    final color = selected ? CfColors.brand : CfColors.textSecondary;
    return Tooltip(
      message: (style['description'] as String?) ?? '',
      waitDuration: const Duration(milliseconds: 500),
      child: InkWell(
        borderRadius: CfRadius.bMd,
        onTap: onTap,
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
          decoration: BoxDecoration(
            color: selected
                ? CfColors.brand.withValues(alpha: 0.14)
                : CfColors.surfaceRaised,
            borderRadius: CfRadius.bMd,
            border: Border.all(
              color: selected ? CfColors.brand.withValues(alpha: 0.6) : CfColors.border,
            ),
          ),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              if (learned) ...[
                Icon(LucideIcons.sparkles, size: 11, color: color),
                const SizedBox(width: 4),
              ],
              Text(
                style['name']?.toString() ?? style['id'].toString(),
                style: TextStyle(
                  color: selected ? CfColors.textPrimary : CfColors.textSecondary,
                  fontSize: 11,
                  fontWeight: selected ? FontWeight.w700 : FontWeight.w500,
                ),
              ),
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

class _LearnStyleDialog extends ConsumerStatefulWidget {
  const _LearnStyleDialog();

  @override
  ConsumerState<_LearnStyleDialog> createState() => _LearnStyleDialogState();
}

class _LearnStyleDialogState extends ConsumerState<_LearnStyleDialog> {
  final _pathController = TextEditingController();
  final _nameController = TextEditingController();
  bool _busy = false;
  String? _error;

  @override
  void dispose() {
    _pathController.dispose();
    _nameController.dispose();
    super.dispose();
  }

  Future<void> _submit() async {
    final path = _pathController.text.trim().replaceAll('"', '');
    if (path.isEmpty) {
      setState(() => _error = 'Isi path video referensi.');
      return;
    }
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final style = await learnClipStyle(
        ref,
        path,
        name: _nameController.text.trim(),
      );
      if (mounted) Navigator.pop(context, style);
    } on ApiException catch (e) {
      if (mounted) setState(() => _error = e.message);
    } catch (e) {
      if (mounted) setState(() => _error = e.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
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
          Text('Pelajari Gaya dari Video', style: TextStyle(fontSize: 15)),
        ],
      ),
      content: SizedBox(
        width: 460,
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
              const LinearProgressIndicator(minHeight: 2),
              const SizedBox(height: 6),
              const Text(
                'Menganalisis video... biasanya 30–60 detik.',
                style: TextStyle(color: CfColors.textTertiary, fontSize: 11),
              ),
            ],
            if (_error != null) ...[
              const SizedBox(height: CfSpace.s3),
              Text(_error!, style: const TextStyle(color: CfColors.error, fontSize: 11.5)),
            ],
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: _busy ? null : () => Navigator.pop(context),
          child: const Text('Batal'),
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
