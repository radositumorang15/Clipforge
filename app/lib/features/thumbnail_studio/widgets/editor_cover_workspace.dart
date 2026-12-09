import 'dart:io';

import 'package:flutter/material.dart';

import '../../../core/models/clip.dart';
import '../../../core/theme/cf_colors.dart';
import '../../../core/theme/cf_radius.dart';
import '../models/cover_template_models.dart';
import 'cover_template_canvas.dart';
import 'cover_template_picker.dart';

/// Mode Cover 9:16 terintegrasi langsung di dalam EditorScreen (tanpa pindah halaman).
class EditorCoverWorkspace extends StatefulWidget {
  const EditorCoverWorkspace({
    super.key,
    required this.clip,
    required this.apiBaseUrl,
    required this.onClose,
  });

  final Clip clip;
  final String apiBaseUrl;
  final VoidCallback onClose;

  @override
  State<EditorCoverWorkspace> createState() => _EditorCoverWorkspaceState();
}

class _EditorCoverWorkspaceState extends State<EditorCoverWorkspace> {
  final GlobalKey _exportKey = GlobalKey();
  late final TextEditingController _headlineCtl;
  late final TextEditingController _channelCtl;
  late final TextEditingController _tagCtl;

  CoverTemplateId _template = CoverTemplateId.editorial;
  CoverTransform _transform = CoverTransform.identity;
  bool _darkCard = false;
  bool _exporting = false;
  bool _attachedToIntro = false;

  @override
  void initState() {
    super.initState();
    final initialTitle = (widget.clip.title?.trim().isNotEmpty == true)
        ? widget.clip.title!.trim()
        : 'Momen terbaik hari ini!';
    _headlineCtl = TextEditingController(text: initialTitle);
    _channelCtl = TextEditingController(text: 'CLIPFORGE');
    _tagCtl = TextEditingController(text: 'HIGHLIGHT');
  }

  @override
  void dispose() {
    _headlineCtl.dispose();
    _channelCtl.dispose();
    _tagCtl.dispose();
    super.dispose();
  }

  ImageProvider get _thumbProvider {
    final base = widget.apiBaseUrl.replaceAll(RegExp(r'/$'), '');
    return ResizeImage(
      NetworkImage('$base/clips/${widget.clip.id}/thumbnail'),
      width: 720,
    );
  }

  CoverSpec get _spec => CoverSpec(
        template: _template,
        headline: _headlineCtl.text.trim().isEmpty
            ? 'Judul Cover'
            : _headlineCtl.text.trim(),
        primaryImage: _thumbProvider,
        channelName: _channelCtl.text.trim().isEmpty
            ? 'CLIPFORGE'
            : _channelCtl.text.trim(),
        channelHandle:
            '@${_channelCtl.text.trim().toLowerCase().replaceAll(RegExp(r'[^a-z0-9_]'), '')}',
        categoryTag: _tagCtl.text.trim().isEmpty
            ? 'HIGHLIGHT'
            : _tagCtl.text.trim(),
        darkCardVariant: _darkCard,
        transform: _transform,
      );

  Future<void> _saveCoverPng() async {
    if (_exporting) return;
    setState(() => _exporting = true);
    try {
      final bytes = await exportCoverPng(_exportKey, pixelRatio: 3.0);
      if (bytes == null) {
        if (mounted) {
          ScaffoldMessenger.of(context).showSnackBar(
            const SnackBar(content: Text('Gagal merender cover PNG.')),
          );
        }
        return;
      }
      final dir = Directory('${Directory.systemTemp.path}/clipforge_covers');
      if (!dir.existsSync()) dir.createSync(recursive: true);
      final outPath =
          '${dir.path}/${widget.clip.id}_${_template.id}_cover.png';
      await File(outPath).writeAsBytes(bytes, flush: true);
      if (mounted) {
        setState(() => _attachedToIntro = true);
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text('Cover 1080×1920 tersimpan: $outPath'),
          ),
        );
      }
    } finally {
      if (mounted) setState(() => _exporting = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final spec = _spec;
    return LayoutBuilder(
      builder: (context, box) {
        final wide = box.maxWidth >= 820;
        final preview = Column(
          children: [
            Expanded(
              child: Padding(
                padding: const EdgeInsets.all(16),
                child: Center(
                  child: CoverTemplateCanvas(
                    spec: spec,
                    interactive: true,
                    exportBoundaryKey: _exportKey,
                    onTransformChanged: (t) => setState(() => _transform = t),
                  ),
                ),
              ),
            ),
            Padding(
              padding: const EdgeInsets.only(bottom: 6),
              child: Text(
                'Klik & geser foto, kartu teks, atau lingkaran fokus langsung di kanvas',
                style: TextStyle(
                  color: Colors.white.withValues(alpha: 0.45),
                  fontSize: 11,
                ),
              ),
            ),
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 10),
              decoration: const BoxDecoration(
                color: CfColors.surface,
                border: Border(top: BorderSide(color: CfColors.border)),
              ),
              child: Wrap(
                spacing: 8,
                runSpacing: 8,
                alignment: WrapAlignment.center,
                children: [
                  OutlinedButton.icon(
                    onPressed: () =>
                        setState(() => _transform = CoverTransform.identity),
                    icon: const Icon(Icons.restart_alt_rounded, size: 15),
                    label: const Text('Reset Tata Letak',
                        style: TextStyle(fontSize: 12)),
                  ),
                  FilterChip(
                    selected: _transform.showFocusRing,
                    label: const Text('Focus Ring',
                        style: TextStyle(fontSize: 12)),
                    onSelected: (v) => setState(
                      () => _transform = _transform.copyWith(showFocusRing: v),
                    ),
                  ),
                  if (_template == CoverTemplateId.kartuPop)
                    FilterChip(
                      selected: _darkCard,
                      label: const Text('Kartu Gelap',
                          style: TextStyle(fontSize: 12)),
                      onSelected: (v) => setState(() => _darkCard = v),
                    ),
                  FilledButton.icon(
                    onPressed: _exporting ? null : _saveCoverPng,
                    icon: _exporting
                        ? const SizedBox(
                            width: 14,
                            height: 14,
                            child: CircularProgressIndicator(strokeWidth: 2),
                          )
                        : const Icon(Icons.download_rounded, size: 15),
                    label: const Text('Simpan Cover (1080×1920)',
                        style: TextStyle(fontSize: 12)),
                  ),
                ],
              ),
            ),
          ],
        );

        final inspector = Container(
          width: wide ? 340 : double.infinity,
          decoration: BoxDecoration(
            color: CfColors.surface,
            border: wide
                ? const Border(left: BorderSide(color: CfColors.border))
                : const Border(top: BorderSide(color: CfColors.border)),
          ),
          child: ListView(
            padding: const EdgeInsets.all(14),
            children: [
              CoverTemplatePickerGrid(
                spec: spec,
                isAttachedToIntro: _attachedToIntro,
                onSelectTemplate: (tpl) => setState(() => _template = tpl),
              ),
              const SizedBox(height: 16),
              const Text(
                'Teks Headline',
                style: TextStyle(
                  fontSize: 12,
                  fontWeight: FontWeight.w700,
                  color: CfColors.textPrimary,
                ),
              ),
              const SizedBox(height: 6),
              TextField(
                controller: _headlineCtl,
                maxLines: 2,
                style: const TextStyle(fontSize: 13),
                decoration: InputDecoration(
                  isDense: true,
                  filled: true,
                  fillColor: CfColors.surfaceRaised,
                  border: OutlineInputBorder(
                    borderRadius: CfRadius.bMd,
                    borderSide: const BorderSide(color: CfColors.border),
                  ),
                ),
                onChanged: (_) => setState(() {}),
              ),
              const SizedBox(height: 12),
              Row(
                children: [
                  Expanded(
                    child: TextField(
                      controller: _channelCtl,
                      style: const TextStyle(fontSize: 12),
                      decoration: const InputDecoration(
                        labelText: 'Channel',
                        isDense: true,
                      ),
                      onChanged: (_) => setState(() {}),
                    ),
                  ),
                  const SizedBox(width: 8),
                  Expanded(
                    child: TextField(
                      controller: _tagCtl,
                      style: const TextStyle(fontSize: 12),
                      decoration: const InputDecoration(
                        labelText: 'Tag Kategori',
                        isDense: true,
                      ),
                      onChanged: (_) => setState(() {}),
                    ),
                  ),
                ],
              ),
            ],
          ),
        );

        if (wide) {
          return Row(
            children: [
              Expanded(child: preview),
              inspector,
            ],
          );
        }
        return Column(
          children: [
            Expanded(flex: 3, child: preview),
            Expanded(flex: 2, child: inspector),
          ],
        );
      },
    );
  }
}
