import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';

import '../../../core/theme/cf_colors.dart';
import '../../../core/theme/cf_radius.dart';
import '../models/thumbnail_models.dart';
import '../providers/thumbnail_studio_controller.dart';
import '../screens/thumbnail_editor_screen.dart';

class ThumbnailPickerDialog extends ConsumerStatefulWidget {
  const ThumbnailPickerDialog({
    super.key,
    required this.projectId,
    required this.sourceId,
    this.clipId,
    this.startMs,
    this.endMs,
    this.initialHookText,
    this.initialAspectRatio = '9:16',
  });

  final String projectId;
  final String sourceId;
  final String? clipId;
  final int? startMs;
  final int? endMs;
  final String? initialHookText;
  final String initialAspectRatio;

  @override
  ConsumerState<ThumbnailPickerDialog> createState() =>
      _ThumbnailPickerDialogState();
}

class _ThumbnailPickerDialogState extends ConsumerState<ThumbnailPickerDialog> {
  late final TextEditingController _hookCtl;
  late final TextEditingController _manualSecCtl;
  int _candidateCount = 8;

  static const _categories = [
    ('all', 'Semua'),
    ('gaming', 'Gaming'),
    ('storytelling', 'Storytelling'),
    ('commentary', 'Commentary'),
    ('podcast', 'Podcast'),
    ('clean_pro', 'Clean Pro'),
  ];

  @override
  void initState() {
    super.initState();
    _hookCtl = TextEditingController(text: widget.initialHookText ?? '');
    final midSec = ((widget.startMs ?? 0) + (widget.endMs ?? 10000)) ~/ 2000;
    _manualSecCtl = TextEditingController(text: midSec.toString());

    WidgetsBinding.instance.addPostFrameCallback((_) {
      final ctl = ref.read(thumbnailStudioProvider.notifier);
      ctl.setAspectRatio(widget.initialAspectRatio);
      ctl.loadProjectState(widget.projectId);
      ctl.loadTemplates(projectId: widget.projectId);
      if (ref.read(thumbnailStudioProvider).variants.isEmpty &&
          !ref.read(thumbnailStudioProvider).isBusy) {
        _triggerGenerate();
      }
    });
  }

  @override
  void dispose() {
    _hookCtl.dispose();
    _manualSecCtl.dispose();
    super.dispose();
  }

  void _triggerGenerate({String frameStrategy = 'ai_ranked', int? manualMs}) {
    final st = ref.read(thumbnailStudioProvider);
    final cats = st.selectedCategory == 'all'
        ? const <String>[]
        : [st.selectedCategory];
    ref.read(thumbnailStudioProvider.notifier).startGeneration(
          projectId: widget.projectId,
          sourceId: widget.sourceId,
          clipId: widget.clipId,
          startMs: widget.startMs,
          endMs: widget.endMs,
          candidateCount: _candidateCount,
          categories: cats,
          frameStrategy: frameStrategy,
          manualTimestampMs: manualMs,
          customHookText: _hookCtl.text,
        );
  }

  Future<void> _confirmAndUseVariant(ThumbnailVariant variant) async {
    final st = ref.read(thumbnailStudioProvider);
    if (st.activeDocument != null &&
        st.activeDocument!.documentId != variant.document.documentId) {
      final ok = await showDialog<bool>(
        context: context,
        builder: (ctx) => AlertDialog(
          backgroundColor: CfColors.surfaceHigh,
          title: const Text('Ganti Thumbnail Aktif?'),
          content: const Text(
            'Proyek ini sudah memiliki thumbnail aktif. Ganti dengan variasi yang dipilih?',
          ),
          actions: [
            TextButton(
              onPressed: () => Navigator.pop(ctx, false),
              child: const Text('Batal'),
            ),
            FilledButton(
              onPressed: () => Navigator.pop(ctx, true),
              child: const Text('Ganti'),
            ),
          ],
        ),
      );
      if (ok != true) return;
    }

    final saved = await ref
        .read(thumbnailStudioProvider.notifier)
        .useVariantAsActive(variant);
    if (!mounted) return;
    if (saved) {
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(content: Text('Thumbnail aktif proyek berhasil diperbarui.')),
      );
      Navigator.of(context).pop(true);
    }
  }

  void _openInEditor(ThumbnailVariant variant) {
    ref
        .read(thumbnailStudioProvider.notifier)
        .openDocumentForEditing(variant.document);
    Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (_) => ThumbnailEditorScreen(
          projectId: widget.projectId,
          sourceId: widget.sourceId,
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final st = ref.watch(thumbnailStudioProvider);
    final ctl = ref.read(thumbnailStudioProvider.notifier);

    final filteredVariants = st.selectedCategory == 'all'
        ? st.variants
        : st.variants
            .where((v) => v.category == st.selectedCategory)
            .toList();

    return Dialog(
      backgroundColor: CfColors.surface,
      insetPadding: const EdgeInsets.all(24),
      shape: RoundedRectangleBorder(
        borderRadius: CfRadius.bLg,
        side: const BorderSide(color: CfColors.border),
      ),
      child: SizedBox(
        width: 1120,
        height: 760,
        child: Column(
          children: [
            // Header
            Padding(
              padding: const EdgeInsets.fromLTRB(20, 16, 16, 12),
              child: Row(
                children: [
                  const Icon(LucideIcons.sparkles, color: CfColors.brand, size: 20),
                  const SizedBox(width: 10),
                  const Text(
                    'Thumbnail Studio — Picker',
                    style: TextStyle(
                      color: CfColors.textPrimary,
                      fontSize: 16,
                      fontWeight: FontWeight.w700,
                    ),
                  ),
                  const SizedBox(width: 16),
                  SegmentedButton<String>(
                    segments: const [
                      ButtonSegment(value: '9:16', label: Text('9:16 Shorts')),
                      ButtonSegment(value: '16:9', label: Text('16:9 YouTube')),
                    ],
                    selected: {st.aspectRatio},
                    onSelectionChanged: st.isBusy
                        ? null
                        : (s) {
                            ctl.setAspectRatio(s.first);
                            _triggerGenerate();
                          },
                  ),
                  const Spacer(),
                  if (st.activeDocument != null)
                    TextButton.icon(
                      onPressed: () {
                        ctl.openDocumentForEditing(st.activeDocument!);
                        Navigator.of(context).push(
                          MaterialPageRoute<void>(
                            builder: (_) => ThumbnailEditorScreen(
                              projectId: widget.projectId,
                              sourceId: widget.sourceId,
                            ),
                          ),
                        );
                      },
                      icon: const Icon(LucideIcons.pencil, size: 15),
                      label: const Text('Edit Active'),
                    ),
                  const SizedBox(width: 8),
                  IconButton(
                    onPressed: () => Navigator.of(context).pop(),
                    icon: const Icon(LucideIcons.x, size: 18),
                  ),
                ],
              ),
            ),
            const Divider(height: 1, color: CfColors.border),

            // Controls & Category Filter
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 20, vertical: 12),
              child: Row(
                children: [
                  Expanded(
                    child: SingleChildScrollView(
                      scrollDirection: Axis.horizontal,
                      child: Row(
                        children: _categories.map((cat) {
                          final selected = st.selectedCategory == cat.$1;
                          return Padding(
                            padding: const EdgeInsets.only(right: 8),
                            child: ChoiceChip(
                              label: Text(cat.$2),
                              selected: selected,
                              onSelected: (_) => ctl.setCategoryFilter(cat.$1),
                            ),
                          );
                        }).toList(),
                      ),
                    ),
                  ),
                  const SizedBox(width: 12),
                  SizedBox(
                    width: 220,
                    height: 36,
                    child: TextField(
                      controller: _hookCtl,
                      style: const TextStyle(fontSize: 12),
                      decoration: const InputDecoration(
                        hintText: 'Teks hook kustom (opsional)',
                        isDense: true,
                        contentPadding:
                            EdgeInsets.symmetric(horizontal: 10, vertical: 8),
                        border: OutlineInputBorder(),
                      ),
                    ),
                  ),
                  const SizedBox(width: 8),
                  OutlinedButton.icon(
                    onPressed: st.isBusy
                        ? null
                        : () {
                            _candidateCount = (_candidateCount + 4).clamp(4, 12);
                            _triggerGenerate();
                          },
                    icon: const Icon(LucideIcons.plus, size: 14),
                    label: const Text('Generate More'),
                  ),
                  const SizedBox(width: 8),
                  FilledButton.icon(
                    onPressed: st.isBusy ? null : () => _triggerGenerate(),
                    icon: const Icon(LucideIcons.refreshCw, size: 14),
                    label: const Text('Regenerate'),
                  ),
                ],
              ),
            ),

            // Job Progress / Error / Partial Banner
            if (st.isBusy)
              Container(
                margin: const EdgeInsets.symmetric(horizontal: 20, vertical: 4),
                padding: const EdgeInsets.all(12),
                decoration: BoxDecoration(
                  color: CfColors.surfaceRaised,
                  borderRadius: CfRadius.bMd,
                  border: Border.all(color: CfColors.border),
                ),
                child: Row(
                  children: [
                    const SizedBox(
                      width: 18,
                      height: 18,
                      child: CircularProgressIndicator(strokeWidth: 2),
                    ),
                    const SizedBox(width: 12),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(
                            st.stageLabel,
                            style: const TextStyle(
                              color: CfColors.textPrimary,
                              fontSize: 12,
                              fontWeight: FontWeight.w600,
                            ),
                          ),
                          const SizedBox(height: 4),
                          LinearProgressIndicator(
                            value: st.totalUnits > 0
                                ? (st.completedUnits / st.totalUnits)
                                    .clamp(0.0, 1.0)
                                : null,
                          ),
                        ],
                      ),
                    ),
                    const SizedBox(width: 12),
                    TextButton(
                      onPressed: ctl.cancelGeneration,
                      child: const Text('Cancel'),
                    ),
                  ],
                ),
              ),

            if (st.errorMessage != null)
              Container(
                margin: const EdgeInsets.symmetric(horizontal: 20, vertical: 4),
                padding: const EdgeInsets.all(12),
                decoration: BoxDecoration(
                  color: Colors.red.withValues(alpha: 0.12),
                  borderRadius: CfRadius.bMd,
                  border: Border.all(color: Colors.redAccent.withValues(alpha: 0.5)),
                ),
                child: Row(
                  children: [
                    const Icon(LucideIcons.triangleAlert,
                        color: Colors.redAccent, size: 18),
                    const SizedBox(width: 10),
                    Expanded(
                      child: Text(
                        st.errorMessage!,
                        style: const TextStyle(fontSize: 12, color: Colors.white),
                      ),
                    ),
                    SizedBox(
                      width: 90,
                      height: 32,
                      child: TextField(
                        controller: _manualSecCtl,
                        keyboardType: TextInputType.number,
                        style: const TextStyle(fontSize: 12),
                        decoration: const InputDecoration(
                          suffixText: 's',
                          isDense: true,
                          contentPadding:
                              EdgeInsets.symmetric(horizontal: 8, vertical: 6),
                          border: OutlineInputBorder(),
                        ),
                      ),
                    ),
                    const SizedBox(width: 8),
                    OutlinedButton(
                      onPressed: () {
                        final sec = int.tryParse(_manualSecCtl.text) ?? 5;
                        _triggerGenerate(
                          frameStrategy: 'manual',
                          manualMs: sec * 1000,
                        );
                      },
                      child: const Text('Pakai Frame Manual'),
                    ),
                    const SizedBox(width: 8),
                    FilledButton(
                      onPressed: () => _triggerGenerate(),
                      child: const Text('Retry'),
                    ),
                  ],
                ),
              ),

            // Candidate Variants Grid
            Expanded(
              child: filteredVariants.isEmpty && !st.isBusy
                  ? Center(
                      child: Column(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          const Icon(LucideIcons.image,
                              size: 42, color: CfColors.textSecondary),
                          const SizedBox(height: 10),
                          const Text(
                            'Belum ada variasi thumbnail untuk filter ini.',
                            style: TextStyle(color: CfColors.textSecondary),
                          ),
                          const SizedBox(height: 12),
                          FilledButton(
                            onPressed: () => _triggerGenerate(),
                            child: const Text('Generate Thumbnail'),
                          ),
                        ],
                      ),
                    )
                  : GridView.builder(
                      padding: const EdgeInsets.all(20),
                      gridDelegate:
                          SliverGridDelegateWithFixedCrossAxisCount(
                        crossAxisCount: st.aspectRatio == '16:9' ? 3 : 4,
                        crossAxisSpacing: 14,
                        mainAxisSpacing: 14,
                        childAspectRatio:
                            st.aspectRatio == '16:9' ? 1.28 : 0.58,
                      ),
                      itemCount: filteredVariants.length,
                      itemBuilder: (ctx, idx) {
                        final v = filteredVariants[idx];
                        return _ThumbnailCandidateCard(
                          variant: v,
                          imageUrl: ctl.resolveMediaUrl(v.previewUrl),
                          onEdit: () => _openInEditor(v),
                          onUse: () => _confirmAndUseVariant(v),
                        );
                      },
                    ),
            ),
          ],
        ),
      ),
    );
  }
}

class _ThumbnailCandidateCard extends StatelessWidget {
  const _ThumbnailCandidateCard({
    required this.variant,
    required this.imageUrl,
    required this.onEdit,
    required this.onUse,
  });

  final ThumbnailVariant variant;
  final String imageUrl;
  final VoidCallback onEdit;
  final VoidCallback onUse;

  String _formatTs(int ms) {
    final s = ms ~/ 1000;
    final m = s ~/ 60;
    final rem = s % 60;
    return '${m.toString().padLeft(2, '0')}:${rem.toString().padLeft(2, '0')}';
  }

  @override
  Widget build(BuildContext context) {
    final sim = variant.similarity;
    return Container(
      decoration: BoxDecoration(
        color: CfColors.surfaceRaised,
        borderRadius: CfRadius.bMd,
        border: Border.all(
          color: sim.isWarning
              ? Colors.amber.withValues(alpha: 0.7)
              : CfColors.border,
        ),
      ),
      clipBehavior: Clip.antiAlias,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Expanded(
            child: Stack(
              fit: StackFit.expand,
              children: [
                Image.network(
                  imageUrl,
                  fit: BoxFit.cover,
                  cacheWidth: 480,
                  gaplessPlayback: true,
                  errorBuilder: (_, _, _) => const Center(
                    child: Icon(LucideIcons.imageOff, color: CfColors.textSecondary),
                  ),
                ),
                Positioned(
                  top: 8,
                  left: 8,
                  child: Container(
                    padding:
                        const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
                    decoration: BoxDecoration(
                      color: Colors.black.withValues(alpha: 0.72),
                      borderRadius: BorderRadius.circular(12),
                    ),
                    child: Text(
                      'Score ${variant.variationScore.round()}',
                      style: const TextStyle(
                        color: Colors.white,
                        fontSize: 11,
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                  ),
                ),
                Positioned(
                  top: 8,
                  right: 8,
                  child: Container(
                    padding:
                        const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
                    decoration: BoxDecoration(
                      color: Colors.black.withValues(alpha: 0.72),
                      borderRadius: BorderRadius.circular(12),
                    ),
                    child: Text(
                      _formatTs(variant.sourceTimestampMs),
                      style: const TextStyle(color: Colors.white70, fontSize: 11),
                    ),
                  ),
                ),
                if (sim.isWarning)
                  Positioned(
                    bottom: 8,
                    left: 8,
                    right: 8,
                    child: Tooltip(
                      message: [
                        ...sim.reasons,
                        ...sim.suggestions,
                      ].join('\n'),
                      child: Container(
                        padding: const EdgeInsets.symmetric(
                            horizontal: 8, vertical: 4),
                        decoration: BoxDecoration(
                          color: Colors.amber.shade900.withValues(alpha: 0.9),
                          borderRadius: BorderRadius.circular(6),
                        ),
                        child: Text(
                          'Mirip ${sim.score}% — ${sim.suggestions.firstOrNull ?? "Ubah variasi"}',
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: const TextStyle(
                            color: Colors.white,
                            fontSize: 10,
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                      ),
                    ),
                  ),
              ],
            ),
          ),
          Padding(
            padding: const EdgeInsets.all(10),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  variant.templateName,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(
                    color: CfColors.textPrimary,
                    fontSize: 12,
                    fontWeight: FontWeight.w700,
                  ),
                ),
                const SizedBox(height: 2),
                Text(
                  variant.hookText,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(
                    color: CfColors.textSecondary,
                    fontSize: 11,
                  ),
                ),
                const SizedBox(height: 8),
                Row(
                  children: [
                    Expanded(
                      child: OutlinedButton(
                        onPressed: onEdit,
                        style: OutlinedButton.styleFrom(
                          padding: const EdgeInsets.symmetric(vertical: 6),
                        ),
                        child: const Text('Edit', style: TextStyle(fontSize: 12)),
                      ),
                    ),
                    const SizedBox(width: 8),
                    Expanded(
                      child: FilledButton(
                        onPressed: onUse,
                        style: FilledButton.styleFrom(
                          padding: const EdgeInsets.symmetric(vertical: 6),
                        ),
                        child: const Text('Use', style: TextStyle(fontSize: 12)),
                      ),
                    ),
                  ],
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}
