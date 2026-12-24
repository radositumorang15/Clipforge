import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';

import '../../../core/theme/cf_colors.dart';
import '../../../core/theme/cf_radius.dart';
import '../models/thumbnail_models.dart';
import '../providers/thumbnail_studio_controller.dart';
import '../widgets/thumbnail_canvas_viewport.dart';

class ThumbnailEditorScreen extends ConsumerStatefulWidget {
  const ThumbnailEditorScreen({
    super.key,
    required this.projectId,
    required this.sourceId,
  });

  final String projectId;
  final String sourceId;

  @override
  ConsumerState<ThumbnailEditorScreen> createState() =>
      _ThumbnailEditorScreenState();
}

class _ThumbnailEditorScreenState extends ConsumerState<ThumbnailEditorScreen> {
  bool _showSafeGuides = true;
  int _rightTab = 0; // 0: Properties, 1: Templates, 2: Brand Kit
  final TextEditingController _textEditCtl = TextEditingController();
  String? _boundTextLayerId;

  static const _fonts = [
    'Montserrat Black',
    'Montserrat ExtraBold',
    'Montserrat',
    'Poppins Black',
    'Poppins ExtraBold',
    'Poppins SemiBold',
    'Anton',
    'Archivo Black',
  ];

  static const _colorSwatches = [
    '#FFFFFF',
    '#FFD400',
    '#EF4444',
    '#22C55E',
    '#3B82F6',
    '#A855F7',
    '#F97316',
    '#000000',
  ];

  @override
  void dispose() {
    _textEditCtl.dispose();
    super.dispose();
  }

  void _syncTextController(ThumbnailLayer? layer) {
    if (layer == null) {
      _boundTextLayerId = null;
      return;
    }
    if (_boundTextLayerId != layer.id || _textEditCtl.text != (layer.text ?? '')) {
      _boundTextLayerId = layer.id;
      _textEditCtl.text = layer.text ?? '';
    }
  }

  Future<void> _showExportDialog() async {
    final doc = ref.read(thumbnailStudioProvider).draftDocument;
    final isPortrait = doc?.canvas.aspectRatio != '16:9';
    String format = 'jpg';
    String preset = isPortrait ? '1080x1920' : '1280x720';
    int customW = isPortrait ? 1080 : 1280;
    int customH = isPortrait ? 1920 : 720;
    int quality = 92;
    bool setAsActive = true;

    final confirmed = await showDialog<bool>(
      context: context,
      builder: (ctx) => StatefulBuilder(
        builder: (ctx, setDlg) => AlertDialog(
          backgroundColor: CfColors.surfaceHigh,
          title: const Text('Export Thumbnail'),
          content: SizedBox(
            width: 380,
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                const Text('Format', style: TextStyle(fontSize: 12)),
                const SizedBox(height: 6),
                SegmentedButton<String>(
                  segments: const [
                    ButtonSegment(value: 'jpg', label: Text('JPG')),
                    ButtonSegment(value: 'png', label: Text('PNG')),
                  ],
                  selected: {format},
                  onSelectionChanged: (s) => setDlg(() => format = s.first),
                ),
                const SizedBox(height: 14),
                const Text('Resolusi', style: TextStyle(fontSize: 12)),
                const SizedBox(height: 6),
                DropdownButtonFormField<String>(
                  initialValue: preset,
                  items: const [
                    DropdownMenuItem(value: '1080x1920', child: Text('1080 × 1920 (9:16 Shorts / TikTok)')),
                    DropdownMenuItem(value: '1280x720', child: Text('1280 × 720 (16:9 YouTube Standard)')),
                    DropdownMenuItem(value: '1920x1080', child: Text('1920 × 1080 (16:9 Full HD)')),
                    DropdownMenuItem(value: 'custom', child: Text('Custom')),
                  ],
                  onChanged: (v) {
                    if (v == null) return;
                    setDlg(() {
                      preset = v;
                      if (v == '1080x1920') {
                        customW = 1080;
                        customH = 1920;
                      } else if (v == '1280x720') {
                        customW = 1280;
                        customH = 720;
                      } else if (v == '1920x1080') {
                        customW = 1920;
                        customH = 1080;
                      }
                    });
                  },
                ),
                if (preset == 'custom') ...[
                  const SizedBox(height: 10),
                  Row(
                    children: [
                      Expanded(
                        child: TextFormField(
                          initialValue: '$customW',
                          keyboardType: TextInputType.number,
                          decoration: const InputDecoration(labelText: 'Width'),
                          onChanged: (v) =>
                              customW = int.tryParse(v)?.clamp(320, 3840) ?? 1280,
                        ),
                      ),
                      const SizedBox(width: 10),
                      Expanded(
                        child: TextFormField(
                          initialValue: '$customH',
                          keyboardType: TextInputType.number,
                          decoration: const InputDecoration(labelText: 'Height'),
                          onChanged: (v) =>
                              customH = int.tryParse(v)?.clamp(180, 2160) ?? 720,
                        ),
                      ),
                    ],
                  ),
                ],
                if (format == 'jpg') ...[
                  const SizedBox(height: 14),
                  Text('Kualitas JPG: $quality%',
                      style: const TextStyle(fontSize: 12)),
                  Slider(
                    value: quality.toDouble(),
                    min: 60,
                    max: 100,
                    divisions: 8,
                    onChanged: (v) => setDlg(() => quality = v.round()),
                  ),
                ],
                CheckboxListTile(
                  value: setAsActive,
                  contentPadding: EdgeInsets.zero,
                  title: const Text('Jadikan thumbnail aktif proyek',
                      style: TextStyle(fontSize: 12)),
                  onChanged: (v) => setDlg(() => setAsActive = v ?? true),
                ),
              ],
            ),
          ),
          actions: [
            TextButton(
              onPressed: () => Navigator.pop(ctx, false),
              child: const Text('Batal'),
            ),
            FilledButton(
              onPressed: () => Navigator.pop(ctx, true),
              child: const Text('Export'),
            ),
          ],
        ),
      ),
    );

    if (confirmed != true) return;
    final meta = await ref
        .read(thumbnailStudioProvider.notifier)
        .exportThumbnail(
          projectId: widget.projectId,
          format: format,
          width: customW,
          height: customH,
          quality: quality,
          setAsActive: setAsActive,
        );

    if (!mounted) return;
    if (meta != null) {
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          content: Text(
            'Export sukses (${meta.width}×${meta.height} ${meta.format.toUpperCase()}): ${meta.filePath}',
          ),
        ),
      );
    }
  }

  Future<void> _showSaveTemplateDialog() async {
    final nameCtl = TextEditingController();
    String category = 'gaming';
    final ok = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        backgroundColor: CfColors.surfaceHigh,
        title: const Text('Simpan sebagai Template Kustom'),
        content: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            TextField(
              controller: nameCtl,
              decoration: const InputDecoration(labelText: 'Nama Template'),
            ),
            const SizedBox(height: 12),
            DropdownButtonFormField<String>(
              initialValue: category,
              items: const [
                DropdownMenuItem(value: 'gaming', child: Text('Gaming')),
                DropdownMenuItem(value: 'storytelling', child: Text('Storytelling')),
                DropdownMenuItem(value: 'commentary', child: Text('Commentary')),
                DropdownMenuItem(value: 'podcast', child: Text('Podcast')),
                DropdownMenuItem(value: 'clean_pro', child: Text('Clean Pro')),
              ],
              onChanged: (v) => category = v ?? 'gaming',
              decoration: const InputDecoration(labelText: 'Kategori'),
            ),
          ],
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(ctx, false),
            child: const Text('Batal'),
          ),
          FilledButton(
            onPressed: () => Navigator.pop(ctx, true),
            child: const Text('Simpan'),
          ),
        ],
      ),
    );
    final savedName = nameCtl.text.trim();
    nameCtl.dispose();
    if (ok == true && savedName.isNotEmpty) {
      final saved = await ref
          .read(thumbnailStudioProvider.notifier)
          .saveAsCustomTemplate(widget.projectId, savedName, category);
      if (mounted && saved) {
        ScaffoldMessenger.of(context).showSnackBar(
          const SnackBar(content: Text('Template kustom disimpan.')),
        );
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final st = ref.watch(thumbnailStudioProvider);
    final ctl = ref.read(thumbnailStudioProvider.notifier);
    final doc = st.draftDocument;

    if (doc == null) {
      return Scaffold(
        backgroundColor: CfColors.bg,
        appBar: AppBar(title: const Text('Thumbnail Editor')),
        body: const Center(child: Text('Tidak ada dokumen thumbnail dipilih.')),
      );
    }

    final sel = st.selectedLayer;
    _syncTextController(sel);
    final sourceUrl = ctl.resolveMediaUrl(
      '/workspace/projects/${widget.projectId}/thumbnails/candidates/${doc.sourceAssetId}.jpg',
    );

    return Scaffold(
      backgroundColor: CfColors.bg,
      appBar: AppBar(
        backgroundColor: CfColors.surface,
        leading: IconButton(
          tooltip: 'Kembali ke Picker',
          icon: const Icon(LucideIcons.arrowLeft),
          onPressed: () => Navigator.of(context).pop(),
        ),
        title: Row(
          children: [
            const Text('Thumbnail Editor', style: TextStyle(fontSize: 15)),
            const SizedBox(width: 12),
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
              decoration: BoxDecoration(
                color: CfColors.surfaceRaised,
                borderRadius: BorderRadius.circular(12),
                border: Border.all(color: CfColors.border),
              ),
              child: Text(
                st.isSaving
                    ? 'Menyimpan...'
                    : (st.isDirty ? 'Belum disimpan' : 'Tersimpan v${st.lastSavedRevision}'),
                style: const TextStyle(fontSize: 11, color: CfColors.textSecondary),
              ),
            ),
          ],
        ),
        actions: [
          IconButton(
            tooltip: 'Undo',
            onPressed: st.canUndo ? ctl.undo : null,
            icon: const Icon(LucideIcons.undo2, size: 18),
          ),
          IconButton(
            tooltip: 'Redo',
            onPressed: st.canRedo ? ctl.redo : null,
            icon: const Icon(LucideIcons.redo2, size: 18),
          ),
          IconButton(
            tooltip: 'Safe Area Guides',
            onPressed: () => setState(() => _showSafeGuides = !_showSafeGuides),
            icon: Icon(
              LucideIcons.grid2x2,
              size: 18,
              color: _showSafeGuides ? CfColors.brand : CfColors.textSecondary,
            ),
          ),
          if (MediaQuery.sizeOf(context).width >= 1040) ...[
            TextButton.icon(
              onPressed: _showSaveTemplateDialog,
              icon: const Icon(LucideIcons.bookmarkPlus, size: 16),
              label: const Text('Save Template'),
            ),
            const SizedBox(width: 6),
            OutlinedButton.icon(
              onPressed: () async {
                final ok = await ctl.saveDocumentNow(setAsActive: true);
                if (context.mounted && ok) {
                  ScaffoldMessenger.of(context).showSnackBar(
                    const SnackBar(content: Text('Disimpan sebagai thumbnail aktif proyek.')),
                  );
                }
              },
              icon: const Icon(LucideIcons.save, size: 15),
              label: const Text('Save to Project'),
            ),
          ] else ...[
            IconButton(
              tooltip: 'Save Template',
              onPressed: _showSaveTemplateDialog,
              icon: const Icon(LucideIcons.bookmarkPlus, size: 18),
            ),
            IconButton(
              tooltip: 'Save to Project',
              onPressed: () async {
                final ok = await ctl.saveDocumentNow(setAsActive: true);
                if (context.mounted && ok) {
                  ScaffoldMessenger.of(context).showSnackBar(
                    const SnackBar(content: Text('Disimpan sebagai thumbnail aktif proyek.')),
                  );
                }
              },
              icon: const Icon(LucideIcons.save, size: 18),
            ),
          ],
          const SizedBox(width: 6),
          Padding(
            padding: const EdgeInsets.only(right: 12),
            child: FilledButton.icon(
              onPressed: st.isExporting ? null : _showExportDialog,
              icon: st.isExporting
                  ? const SizedBox(
                      width: 14,
                      height: 14,
                      child: CircularProgressIndicator(strokeWidth: 2),
                    )
                  : const Icon(LucideIcons.download, size: 15),
              label: Text(
                MediaQuery.sizeOf(context).width >= 1040 ? 'Export JPG/PNG' : 'Export',
              ),
            ),
          ),
        ],
      ),
      body: LayoutBuilder(
        builder: (context, constraints) {
          final showLeft = constraints.maxWidth >= 880;
          final leftW = (constraints.maxWidth * 0.20).clamp(180.0, 240.0);
          return Row(
        children: [
          // Left Layer Panel (auto-hide below 880dp for narrow/split windows)
          if (showLeft)
          Container(
            width: leftW,
            color: CfColors.surface,
            child: Column(
              children: [
                Padding(
                  padding: const EdgeInsets.all(10),
                  child: Row(
                    children: [
                      const Text(
                        'Layers',
                        style: TextStyle(fontWeight: FontWeight.w700, fontSize: 13),
                      ),
                      const Spacer(),
                      PopupMenuButton<ThumbnailLayerType>(
                        tooltip: 'Tambah Layer',
                        icon: const Icon(LucideIcons.plus, size: 18),
                        onSelected: (type) {
                          final id =
                              '${type.wire}_${DateTime.now().millisecondsSinceEpoch % 10000}';
                          ctl.addLayer(ThumbnailLayer(
                            id: id,
                            type: type,
                            x: 0.15,
                            y: 0.25,
                            width: type.isTextLike ? 0.50 : 0.25,
                            height: type.isTextLike ? 0.18 : 0.22,
                            zIndex: doc.layers.length + 1,
                            text: type.isTextLike ? 'TEKS BARU' : null,
                            fontFamily: type.isTextLike ? 'Montserrat Black' : null,
                            fontSize: type.isTextLike ? 0.09 : null,
                            color: type == ThumbnailLayerType.highlightBox
                                ? '#FFD400'
                                : '#FFFFFF',
                            outline: type.isTextLike,
                            outlineColor: '#000000',
                            shadow: type.isTextLike,
                          ));
                        },
                        itemBuilder: (_) => const [
                          PopupMenuItem(
                              value: ThumbnailLayerType.text,
                              child: Text('+ Headline Text')),
                          PopupMenuItem(
                              value: ThumbnailLayerType.accentText,
                              child: Text('+ Accent Badge')),
                          PopupMenuItem(
                              value: ThumbnailLayerType.highlightBox,
                              child: Text('+ Highlight Box')),
                          PopupMenuItem(
                              value: ThumbnailLayerType.arrow,
                              child: Text('+ Arrow')),
                          PopupMenuItem(
                              value: ThumbnailLayerType.shape,
                              child: Text('+ Shape')),
                        ],
                      ),
                    ],
                  ),
                ),
                const Divider(height: 1, color: CfColors.border),
                Expanded(
                  child: ListView(
                    children: ([...doc.layers]
                          ..sort((a, b) => b.zIndex.compareTo(a.zIndex)))
                        .map((layer) {
                      final isSel = layer.id == st.selectedLayerId;
                      return ListTile(
                        dense: true,
                        selected: isSel,
                        selectedTileColor: CfColors.surfaceRaised,
                        onTap: () => ctl.selectLayer(layer.id),
                        title: Text(
                          layer.text?.isNotEmpty == true
                              ? layer.text!
                              : layer.type.label,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: const TextStyle(fontSize: 12),
                        ),
                        subtitle: Text(
                          'z:${layer.zIndex}',
                          style: const TextStyle(fontSize: 10),
                        ),
                        trailing: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            IconButton(
                              icon: Icon(
                                layer.visible
                                    ? LucideIcons.eye
                                    : LucideIcons.eyeOff,
                                size: 14,
                              ),
                              onPressed: () => ctl.commitDocumentChange(
                                doc,
                                doc.copyWith(
                                  layers: doc.layers
                                      .map((l) => l.id == layer.id
                                          ? l.copyWith(visible: !l.visible)
                                          : l)
                                      .toList(),
                                ),
                              ),
                            ),
                            IconButton(
                              icon: Icon(
                                layer.locked
                                    ? LucideIcons.lock
                                    : LucideIcons.lockOpen,
                                size: 14,
                              ),
                              onPressed: () => ctl.commitDocumentChange(
                                doc,
                                doc.copyWith(
                                  layers: doc.layers
                                      .map((l) => l.id == layer.id
                                          ? l.copyWith(locked: !l.locked)
                                          : l)
                                      .toList(),
                                ),
                              ),
                            ),
                          ],
                        ),
                      );
                    }).toList(),
                  ),
                ),
              ],
            ),
          ),

          // Center Canvas + Similarity + Hook Suggestions
          Expanded(
            child: Column(
              children: [
                if (doc.similarity?.isWarning == true)
                  Container(
                    width: double.infinity,
                    padding:
                        const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
                    color: Colors.amber.shade900.withValues(alpha: 0.35),
                    child: Text(
                      'Peringatan Kemiripan (${doc.similarity!.score}%): ${doc.similarity!.suggestions.join(" • ")}',
                      style: const TextStyle(fontSize: 12, color: Colors.amberAccent),
                    ),
                  ),
                if (st.errorMessage != null)
                  Container(
                    width: double.infinity,
                    padding:
                        const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
                    color: Colors.red.withValues(alpha: 0.2),
                    child: Text(
                      st.errorMessage!,
                      style: const TextStyle(fontSize: 12, color: Colors.redAccent),
                    ),
                  ),
                Expanded(
                  child: Padding(
                    padding: const EdgeInsets.all(24),
                    child: RepaintBoundary(
                      child: ThumbnailCanvasViewport(
                        document: doc,
                        sourceImageUrl: sourceUrl,
                        selectedLayerId: st.selectedLayerId,
                        showSafeGuides: _showSafeGuides,
                        onSelectLayer: ctl.selectLayer,
                        onLiveUpdateLayer: ctl.updateLayerLive,
                        onCommitDocument: ctl.commitDocumentChange,
                      ),
                    ),
                  ),
                ),
                if (st.hookSuggestions.isNotEmpty)
                  Container(
                    height: 46,
                    padding: const EdgeInsets.symmetric(horizontal: 16),
                    decoration: const BoxDecoration(
                      color: CfColors.surface,
                      border: Border(top: BorderSide(color: CfColors.border)),
                    ),
                    child: Row(
                      children: [
                        const Text(
                          'AI Hooks:',
                          style: TextStyle(
                              fontSize: 11, fontWeight: FontWeight.w700),
                        ),
                        const SizedBox(width: 8),
                        Expanded(
                          child: ListView.separated(
                            scrollDirection: Axis.horizontal,
                            itemCount: st.hookSuggestions.length,
                            separatorBuilder: (_, _) => const SizedBox(width: 6),
                            itemBuilder: (_, i) {
                              final h = st.hookSuggestions[i];
                              return ActionChip(
                                label: Text(h.text,
                                    style: const TextStyle(fontSize: 11)),
                                onPressed: () {
                                  final target = sel?.type.isTextLike == true
                                      ? sel!
                                      : doc.layers
                                          .where((l) => l.type.isTextLike)
                                          .firstOrNull;
                                  if (target == null) return;
                                  ctl.selectLayer(target.id);
                                  ctl.commitDocumentChange(
                                    doc,
                                    doc.copyWith(
                                      layers: doc.layers
                                          .map((l) => l.id == target.id
                                              ? l.copyWith(text: h.text)
                                              : l)
                                          .toList(),
                                    ),
                                  );
                                },
                              );
                            },
                          ),
                        ),
                      ],
                    ),
                  ),
              ],
            ),
          ),

          // Right Properties / Templates / Brand Kit Panel
          Container(
            width: 320,
            color: CfColors.surface,
            child: Column(
              children: [
                Padding(
                  padding: const EdgeInsets.all(8),
                  child: SegmentedButton<int>(
                    segments: const [
                      ButtonSegment(value: 0, label: Text('Props')),
                      ButtonSegment(value: 1, label: Text('Templates')),
                      ButtonSegment(value: 2, label: Text('Brand Kit')),
                    ],
                    selected: {_rightTab},
                    onSelectionChanged: (s) =>
                        setState(() => _rightTab = s.first),
                  ),
                ),
                const Divider(height: 1, color: CfColors.border),
                Expanded(
                  child: switch (_rightTab) {
                    0 => _buildPropertiesTab(sel, doc, ctl),
                    1 => _buildTemplatesTab(st, ctl),
                    _ => _buildBrandKitTab(st, ctl),
                  },
                ),
              ],
            ),
          ),
        ],
      );
        },
      ),
    );
  }

  Widget _buildPropertiesTab(
    ThumbnailLayer? sel,
    ThumbnailDocument doc,
    ThumbnailStudioController ctl,
  ) {
    if (sel == null) {
      return const Center(
        child: Text(
          'Pilih layer di kanvas atau daftar layer',
          style: TextStyle(color: CfColors.textSecondary, fontSize: 12),
        ),
      );
    }

    return ListView(
      padding: const EdgeInsets.all(14),
      children: [
        Row(
          children: [
            Expanded(
              child: Text(
                sel.type.label,
                style:
                    const TextStyle(fontWeight: FontWeight.w700, fontSize: 13),
              ),
            ),
            IconButton(
              tooltip: 'Naikkan Z-Order',
              icon: const Icon(LucideIcons.arrowUp, size: 15),
              onPressed: () => ctl.reorderLayer(sel.id, 1),
            ),
            IconButton(
              tooltip: 'Turunkan Z-Order',
              icon: const Icon(LucideIcons.arrowDown, size: 15),
              onPressed: () => ctl.reorderLayer(sel.id, -1),
            ),
            IconButton(
              tooltip: 'Duplikat Layer',
              icon: const Icon(LucideIcons.copy, size: 15),
              onPressed: () => ctl.duplicateLayer(sel.id),
            ),
            IconButton(
              tooltip: 'Hapus Layer',
              icon: const Icon(LucideIcons.trash2, size: 15, color: Colors.redAccent),
              onPressed: () => ctl.deleteLayer(sel.id),
            ),
          ],
        ),
        const SizedBox(height: 8),

        if (sel.type == ThumbnailLayerType.facecamCrop) ...[
          const Divider(height: 20),
          const Text('Facecam Panel & Manual Crop ROI',
              style: TextStyle(fontSize: 12, fontWeight: FontWeight.w700)),
          SwitchListTile(
            dense: true,
            contentPadding: EdgeInsets.zero,
            title: const Text('Show Facecam', style: TextStyle(fontSize: 12)),
            value: sel.visible,
            onChanged: (v) =>
                ctl.updateSelectedLayerAndCommit((l) => l.copyWith(visible: v)),
          ),
          SwitchListTile(
            dense: true,
            contentPadding: EdgeInsets.zero,
            title: const Text('Facecam Border', style: TextStyle(fontSize: 12)),
            value: sel.outline,
            onChanged: (v) =>
                ctl.updateSelectedLayerAndCommit((l) => l.copyWith(outline: v)),
          ),
          SwitchListTile(
            dense: true,
            contentPadding: EdgeInsets.zero,
            title: const Text('Facecam Lock', style: TextStyle(fontSize: 12)),
            value: sel.locked,
            onChanged: (v) =>
                ctl.updateSelectedLayerAndCommit((l) => l.copyWith(locked: v)),
          ),
          Builder(builder: (_) {
            final roi = sel.cropRect ??
                const NormalizedRect(x: 0.02, y: 0.58, width: 0.28, height: 0.38);
            return Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text('Crop X (${(roi.x * 100).round()}%)',
                    style: const TextStyle(fontSize: 11)),
                Slider(
                  value: roi.x.clamp(0.0, 0.85),
                  min: 0.0,
                  max: 0.85,
                  onChanged: (v) => ctl.updateLayerLive(
                      sel.copyWith(cropRect: roi.copyWith(x: v))),
                  onChangeEnd: (v) => ctl.updateSelectedLayerAndCommit(
                      (l) => l.copyWith(cropRect: roi.copyWith(x: v))),
                ),
                Text('Crop Y (${(roi.y * 100).round()}%)',
                    style: const TextStyle(fontSize: 11)),
                Slider(
                  value: roi.y.clamp(0.0, 0.85),
                  min: 0.0,
                  max: 0.85,
                  onChanged: (v) => ctl.updateLayerLive(
                      sel.copyWith(cropRect: roi.copyWith(y: v))),
                  onChangeEnd: (v) => ctl.updateSelectedLayerAndCommit(
                      (l) => l.copyWith(cropRect: roi.copyWith(y: v))),
                ),
                Text('Crop Width (${(roi.width * 100).round()}%)',
                    style: const TextStyle(fontSize: 11)),
                Slider(
                  value: roi.width.clamp(0.10, 0.80),
                  min: 0.10,
                  max: 0.80,
                  onChanged: (v) => ctl.updateLayerLive(
                      sel.copyWith(cropRect: roi.copyWith(width: v))),
                  onChangeEnd: (v) => ctl.updateSelectedLayerAndCommit(
                      (l) => l.copyWith(cropRect: roi.copyWith(width: v))),
                ),
                Text('Crop Height (${(roi.height * 100).round()}%)',
                    style: const TextStyle(fontSize: 11)),
                Slider(
                  value: roi.height.clamp(0.10, 0.80),
                  min: 0.10,
                  max: 0.80,
                  onChanged: (v) => ctl.updateLayerLive(
                      sel.copyWith(cropRect: roi.copyWith(height: v))),
                  onChangeEnd: (v) => ctl.updateSelectedLayerAndCommit(
                      (l) => l.copyWith(cropRect: roi.copyWith(height: v))),
                ),
              ],
            );
          }),
        ],

        if (sel.type.isTextLike) ...[
          TextField(
            controller: _textEditCtl,
            maxLines: 2,
            decoration: const InputDecoration(
              labelText: 'Teks',
              border: OutlineInputBorder(),
            ),
            onChanged: (v) => ctl.updateLayerLive(sel.copyWith(text: v)),
            onEditingComplete: () =>
                ctl.updateSelectedLayerAndCommit((l) => l.copyWith(text: _textEditCtl.text)),
          ),
          const SizedBox(height: 12),
          DropdownButtonFormField<String>(
            initialValue: _fonts.contains(sel.fontFamily) ? sel.fontFamily : _fonts.first,
            decoration: const InputDecoration(labelText: 'Font'),
            items: _fonts
                .map((f) => DropdownMenuItem(value: f, child: Text(f)))
                .toList(),
            onChanged: (v) {
              if (v != null) {
                ctl.updateSelectedLayerAndCommit((l) => l.copyWith(fontFamily: v));
              }
            },
          ),
          const SizedBox(height: 10),
          Text('Ukuran Teks (${((sel.fontSize ?? 0.09) * 100).round()}%)',
              style: const TextStyle(fontSize: 12)),
          Slider(
            value: (sel.fontSize ?? 0.09).clamp(0.03, 0.25),
            min: 0.03,
            max: 0.25,
            onChanged: (v) => ctl.updateLayerLive(sel.copyWith(fontSize: v)),
            onChangeEnd: (v) =>
                ctl.updateSelectedLayerAndCommit((l) => l.copyWith(fontSize: v)),
          ),
          Wrap(
            spacing: 6,
            children: [
              ChoiceChip(
                label: const Text('Left'),
                selected: (sel.align ?? 'left') == 'left',
                onSelected: (_) =>
                    ctl.updateSelectedLayerAndCommit((l) => l.copyWith(align: 'left')),
              ),
              ChoiceChip(
                label: const Text('Center'),
                selected: sel.align == 'center',
                onSelected: (_) =>
                    ctl.updateSelectedLayerAndCommit((l) => l.copyWith(align: 'center')),
              ),
              ChoiceChip(
                label: const Text('Right'),
                selected: sel.align == 'right',
                onSelected: (_) =>
                    ctl.updateSelectedLayerAndCommit((l) => l.copyWith(align: 'right')),
              ),
            ],
          ),
          SwitchListTile(
            dense: true,
            contentPadding: EdgeInsets.zero,
            title: const Text('Uppercase', style: TextStyle(fontSize: 12)),
            value: sel.uppercase,
            onChanged: (v) =>
                ctl.updateSelectedLayerAndCommit((l) => l.copyWith(uppercase: v)),
          ),
          SwitchListTile(
            dense: true,
            contentPadding: EdgeInsets.zero,
            title: const Text('Outline', style: TextStyle(fontSize: 12)),
            value: sel.outline,
            onChanged: (v) =>
                ctl.updateSelectedLayerAndCommit((l) => l.copyWith(outline: v)),
          ),
          SwitchListTile(
            dense: true,
            contentPadding: EdgeInsets.zero,
            title: const Text('Shadow', style: TextStyle(fontSize: 12)),
            value: sel.shadow,
            onChanged: (v) =>
                ctl.updateSelectedLayerAndCommit((l) => l.copyWith(shadow: v)),
          ),
          SwitchListTile(
            dense: true,
            contentPadding: EdgeInsets.zero,
            title: const Text('Background Chip', style: TextStyle(fontSize: 12)),
            value: sel.bgChip,
            onChanged: (v) =>
                ctl.updateSelectedLayerAndCommit((l) => l.copyWith(bgChip: v)),
          ),
        ],

        const SizedBox(height: 8),
        const Text('Warna', style: TextStyle(fontSize: 12)),
        const SizedBox(height: 6),
        Wrap(
          spacing: 8,
          runSpacing: 8,
          children: _colorSwatches.map((hex) {
            final col = Color(int.parse('FF${hex.substring(1)}', radix: 16));
            return GestureDetector(
              onTap: () =>
                  ctl.updateSelectedLayerAndCommit((l) => l.copyWith(color: hex)),
              child: Container(
                width: 24,
                height: 24,
                decoration: BoxDecoration(
                  color: col,
                  shape: BoxShape.circle,
                  border: Border.all(
                    color: sel.color == hex ? Colors.cyanAccent : Colors.white30,
                    width: sel.color == hex ? 2.5 : 1,
                  ),
                ),
              ),
            );
          }).toList(),
        ),

        const SizedBox(height: 12),
        Theme(
          data: Theme.of(context).copyWith(dividerColor: Colors.transparent),
          child: ExpansionTile(
            tilePadding: EdgeInsets.zero,
            childrenPadding: const EdgeInsets.only(bottom: 8),
            title: const Text(
              'Penyesuaian Lanjutan',
              style: TextStyle(
                fontSize: 12,
                fontWeight: FontWeight.w600,
                color: CfColors.textSecondary,
              ),
            ),
            children: [
              Align(
                alignment: Alignment.centerLeft,
                child: Text('Opacity (${(sel.opacity * 100).round()}%)',
                    style: const TextStyle(fontSize: 12)),
              ),
              Slider(
                value: sel.opacity.clamp(0.0, 1.0),
                onChanged: (v) => ctl.updateLayerLive(sel.copyWith(opacity: v)),
                onChangeEnd: (v) =>
                    ctl.updateSelectedLayerAndCommit((l) => l.copyWith(opacity: v)),
              ),
              Align(
                alignment: Alignment.centerLeft,
                child: Text('Rotasi (${sel.rotation.round()}°)',
                    style: const TextStyle(fontSize: 12)),
              ),
              Slider(
                value: sel.rotation.clamp(-45.0, 45.0),
                min: -45,
                max: 45,
                onChanged: (v) => ctl.updateLayerLive(sel.copyWith(rotation: v)),
                onChangeEnd: (v) =>
                    ctl.updateSelectedLayerAndCommit((l) => l.copyWith(rotation: v)),
              ),
              Row(
                children: [
                  Expanded(
                    child: OutlinedButton.icon(
                      onPressed: () => ctl.updateSelectedLayerAndCommit(
                          (l) => l.copyWith(flipH: !l.flipH)),
                      icon: const Icon(LucideIcons.flipHorizontal2, size: 14),
                      label: const Text('Flip H', style: TextStyle(fontSize: 12)),
                    ),
                  ),
                  const SizedBox(width: 8),
                  Expanded(
                    child: OutlinedButton.icon(
                      onPressed: () => ctl.updateSelectedLayerAndCommit(
                          (l) => l.copyWith(flipV: !l.flipV)),
                      icon: const Icon(LucideIcons.flipVertical2, size: 14),
                      label: const Text('Flip V', style: TextStyle(fontSize: 12)),
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 12),
              Align(
                alignment: Alignment.centerLeft,
                child: Text('Blur (${sel.blur.toStringAsFixed(1)})',
                    style: const TextStyle(fontSize: 12)),
              ),
              Slider(
                value: sel.blur.clamp(0.0, 12.0),
                min: 0,
                max: 12,
                onChanged: (v) => ctl.updateLayerLive(sel.copyWith(blur: v)),
                onChangeEnd: (v) =>
                    ctl.updateSelectedLayerAndCommit((l) => l.copyWith(blur: v)),
              ),
              Align(
                alignment: Alignment.centerLeft,
                child: Text('Brightness (${sel.brightness.toStringAsFixed(2)})',
                    style: const TextStyle(fontSize: 12)),
              ),
              Slider(
                value: sel.brightness.clamp(-0.5, 0.5),
                min: -0.5,
                max: 0.5,
                onChanged: (v) => ctl.updateLayerLive(sel.copyWith(brightness: v)),
                onChangeEnd: (v) =>
                    ctl.updateSelectedLayerAndCommit((l) => l.copyWith(brightness: v)),
              ),
              Align(
                alignment: Alignment.centerLeft,
                child: Text('Contrast (${sel.contrast.toStringAsFixed(2)})',
                    style: const TextStyle(fontSize: 12)),
              ),
              Slider(
                value: sel.contrast.clamp(0.5, 1.8),
                min: 0.5,
                max: 1.8,
                onChanged: (v) => ctl.updateLayerLive(sel.copyWith(contrast: v)),
                onChangeEnd: (v) =>
                    ctl.updateSelectedLayerAndCommit((l) => l.copyWith(contrast: v)),
              ),
              Align(
                alignment: Alignment.centerLeft,
                child: Text('Saturation (${sel.saturation.toStringAsFixed(2)})',
                    style: const TextStyle(fontSize: 12)),
              ),
              Slider(
                value: sel.saturation.clamp(0.0, 2.0),
                min: 0.0,
                max: 2.0,
                onChanged: (v) => ctl.updateLayerLive(sel.copyWith(saturation: v)),
                onChangeEnd: (v) =>
                    ctl.updateSelectedLayerAndCommit((l) => l.copyWith(saturation: v)),
              ),
            ],
          ),
        ),
      ],
    );
  }

  Widget _buildTemplatesTab(
    ThumbnailStudioState st,
    ThumbnailStudioController ctl,
  ) {
    return GridView.builder(
      padding: const EdgeInsets.all(12),
      gridDelegate: const SliverGridDelegateWithFixedCrossAxisCount(
        crossAxisCount: 2,
        crossAxisSpacing: 8,
        mainAxisSpacing: 8,
        childAspectRatio: 1.25,
      ),
      itemCount: st.templates.length,
      itemBuilder: (_, i) {
        final tpl = st.templates[i];
        return InkWell(
          onTap: () => ctl.applyTemplateToDraft(tpl),
          borderRadius: CfRadius.bMd,
          child: Container(
            padding: const EdgeInsets.all(10),
            decoration: BoxDecoration(
              color: CfColors.surfaceRaised,
              borderRadius: CfRadius.bMd,
              border: Border.all(
                color: Colors.white.withValues(alpha: 0.08),
              ),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              mainAxisAlignment: MainAxisAlignment.spaceBetween,
              children: [
                Container(
                  height: 34,
                  width: double.infinity,
                  decoration: BoxDecoration(
                    borderRadius: BorderRadius.circular(6),
                    gradient: LinearGradient(
                      colors: [
                        const Color(0xFF2563EB).withValues(alpha: 0.25),
                        const Color(0xFF06B6D4).withValues(alpha: 0.14),
                      ],
                    ),
                    border: Border.all(
                      color: Colors.white.withValues(alpha: 0.06),
                    ),
                  ),
                  alignment: Alignment.centerLeft,
                  padding: const EdgeInsets.symmetric(horizontal: 8),
                  child: Text(
                    tpl.pack.toUpperCase(),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(
                      fontSize: 9,
                      fontWeight: FontWeight.w800,
                      letterSpacing: 0.8,
                      color: Color(0xFF38BDF8),
                    ),
                  ),
                ),
                Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      tpl.name,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: const TextStyle(
                        fontSize: 11.5,
                        fontWeight: FontWeight.w700,
                      ),
                    ),
                    const SizedBox(height: 2),
                    Text(
                      tpl.category,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: const TextStyle(
                        fontSize: 10,
                        color: CfColors.textSecondary,
                      ),
                    ),
                  ],
                ),
              ],
            ),
          ),
        );
      },
    );
  }

  Widget _buildBrandKitTab(
    ThumbnailStudioState st,
    ThumbnailStudioController ctl,
  ) {
    final kit = st.brandKit;
    return ListView(
      padding: const EdgeInsets.all(14),
      children: [
        const Text('Mode Brand Kit',
            style: TextStyle(fontSize: 12, fontWeight: FontWeight.w700)),
        const SizedBox(height: 8),
        SegmentedButton<String>(
          segments: const [
            ButtonSegment(value: 'consistent', label: Text('Consistent')),
            ButtonSegment(value: 'variety', label: Text('Variety')),
          ],
          selected: {kit.mode},
          onSelectionChanged: (s) {
            ctl.saveBrandKit(
              widget.projectId,
              BrandKit(
                id: kit.id,
                name: kit.name,
                mode: s.first,
                primaryFont: kit.primaryFont,
                secondaryFont: kit.secondaryFont,
                primaryColor: kit.primaryColor,
                accentColor: kit.accentColor,
                outlineColor: kit.outlineColor,
                outlineWidth: kit.outlineWidth,
                shadowStrength: kit.shadowStrength,
              ),
            );
          },
        ),
        const SizedBox(height: 14),
        DropdownButtonFormField<String>(
          initialValue: _fonts.contains(kit.primaryFont) ? kit.primaryFont : _fonts.first,
          decoration: const InputDecoration(labelText: 'Primary Font'),
          items: _fonts
              .map((f) => DropdownMenuItem(value: f, child: Text(f)))
              .toList(),
          onChanged: (v) {
            if (v == null) return;
            ctl.saveBrandKit(
              widget.projectId,
              BrandKit(
                id: kit.id,
                name: kit.name,
                mode: kit.mode,
                primaryFont: v,
                secondaryFont: kit.secondaryFont,
                primaryColor: kit.primaryColor,
                accentColor: kit.accentColor,
                outlineColor: kit.outlineColor,
                outlineWidth: kit.outlineWidth,
                shadowStrength: kit.shadowStrength,
              ),
            );
          },
        ),
        const SizedBox(height: 14),
        const Text('Accent Color', style: TextStyle(fontSize: 12)),
        const SizedBox(height: 6),
        Wrap(
          spacing: 8,
          runSpacing: 8,
          children: _colorSwatches.map((hex) {
            final col = Color(int.parse('FF${hex.substring(1)}', radix: 16));
            return GestureDetector(
              onTap: () => ctl.saveBrandKit(
                widget.projectId,
                BrandKit(
                  id: kit.id,
                  name: kit.name,
                  mode: kit.mode,
                  primaryFont: kit.primaryFont,
                  secondaryFont: kit.secondaryFont,
                  primaryColor: kit.primaryColor,
                  accentColor: hex,
                  outlineColor: kit.outlineColor,
                  outlineWidth: kit.outlineWidth,
                  shadowStrength: kit.shadowStrength,
                ),
              ),
              child: Container(
                width: 24,
                height: 24,
                decoration: BoxDecoration(
                  color: col,
                  shape: BoxShape.circle,
                  border: Border.all(
                    color: kit.accentColor == hex
                        ? Colors.cyanAccent
                        : Colors.white30,
                    width: kit.accentColor == hex ? 2.5 : 1,
                  ),
                ),
              ),
            );
          }).toList(),
        ),
      ],
    );
  }
}
