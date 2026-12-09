import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:video_player/video_player.dart';

import '../models/gaming_composition.dart';
import '../network/api_client.dart';
import '../theme/cf_colors.dart';
import 'gaming_composition_track.dart';

typedef _MotionPresetMeta = ({
  String id,
  String label,
  String cat,
  String desc,
});

/// Bar ringkas 1 baris + Dialog perbandingan 9 Motion Template dengan preview 9:16.
class GamingCompositionPanel extends ConsumerStatefulWidget {
  const GamingCompositionPanel({
    super.key,
    required this.clipId,
    required this.playheadMs,
    this.isActiveOverride,
    this.onCompositionSynced,
  });

  final String clipId;
  final int playheadMs;
  final bool? isActiveOverride;
  final VoidCallback? onCompositionSynced;

  @override
  ConsumerState<GamingCompositionPanel> createState() =>
      _GamingCompositionPanelState();
}

class _GamingCompositionPanelState
    extends ConsumerState<GamingCompositionPanel> {
  static const List<_MotionPresetMeta> _motionPresets = [
    (
      id: 'dynamic_hybrid',
      label: 'Dynamic Hybrid',
      cat: 'AI Adaptive',
      desc: 'Gabungan Gameplay Focus, Reaction Punch, Clutch & Impact.',
    ),
    (
      id: 'reaction_punch',
      label: 'Reaction Punch',
      cat: 'Facecam Focus',
      desc: 'Facecam punch-in 1.25× + shake singkat saat reaksi.',
    ),
    (
      id: 'clutch_focus',
      label: 'Clutch Focus',
      cat: 'Gameplay Zoom',
      desc: 'Zoom progresif 1.15× ke aksi + PiP facecam kecil.',
    ),
    (
      id: 'facecam_spotlight',
      label: 'Facecam Spotlight',
      cat: 'Reaction Cam',
      desc: 'Facecam membesar ke tengah + gameplay blur latar.',
    ),
    (
      id: 'dynamic_split_switch',
      label: 'Dynamic Split',
      cat: 'Split Motion',
      desc: 'Masuk panel facecam bertahap + wipe/slide antar split.',
    ),
    (
      id: 'beat_sync_motion',
      label: 'Beat Sync',
      cat: 'Audio Reactive',
      desc: 'Pulse zoom 1.06× mengikuti beat dengan cooldown.',
    ),
    (
      id: 'cinematic_drift',
      label: 'Cinematic Drift',
      cat: 'Smooth Camera',
      desc: 'Slow pan & zoom halus 1.08× tanpa shake.',
    ),
    (
      id: 'kill_win_impact',
      label: 'Kill / Win Impact',
      cat: 'Impact Motion',
      desc: 'Quick zoom 1.18× + shake + flash klimaks.',
    ),
    (
      id: 'gaming_story_mode',
      label: 'Story Mode',
      cat: 'Storytelling',
      desc: 'Framing bertahap mengikuti narasi + panel konsisten.',
    ),
  ];

  GamingCompositionPlan? _plan;
  String _templateId = 'dynamic_hybrid';
  int _editRev = 0;
  bool _loading = false;
  bool _active = true;

  @override
  void initState() {
    super.initState();
    _load();
  }

  @override
  void didUpdateWidget(covariant GamingCompositionPanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.clipId != widget.clipId) {
      _plan = null;
      _load();
    }
  }

  Future<void> _load() async {
    setState(() => _loading = true);
    try {
      final api = ref.read(apiClientProvider);
      final res = await api.get<Map<String, dynamic>>(
        '/clips/${widget.clipId}/gaming-composition',
      );
      final data = res.data;
      if (!mounted || data == null) return;
      final rawPlan = data['plan'];
      setState(() {
        _editRev = (data['edit_rev'] as num?)?.toInt() ?? 0;
        _active = (data['active'] as bool?) ?? true;
        _plan = rawPlan is Map
            ? GamingCompositionPlan.fromJson(Map<String, dynamic>.from(rawPlan))
            : null;
        if (_plan?.templateId != null) {
          _templateId = _plan!.templateId!;
        }
      });
    } catch (_) {
    } finally {
      if (mounted) setState(() => _loading = false);
    }
  }

  Future<void> _openDialog() async {
    await _load();
    if (!mounted) return;
    await showDialog<void>(
      context: context,
      builder: (ctx) => _GamingCompositionDialog(
        clipId: widget.clipId,
        playheadMs: widget.playheadMs,
        initialPlan: _plan,
        initialTemplateId: _templateId,
        initialEditRev: _editRev,
        presets: _motionPresets,
        api: ref.read(apiClientProvider),
        onSavedAndBake: (plan, templateId, editRev) {
          if (!mounted) return;
          setState(() {
            _plan = plan;
            _templateId = templateId;
            _editRev = editRev;
            _active = true;
          });
          widget.onCompositionSynced?.call();
        },
      ),
    );
  }

  Future<void> _reactivateGme() async {
    final plan = _plan;
    if (plan == null) return;
    setState(() => _loading = true);
    try {
      final api = ref.read(apiClientProvider);
      final latest = await api.get<Map<String, dynamic>>(
        '/clips/${widget.clipId}/gaming-composition',
      );
      final latestRev = (latest.data?['edit_rev'] as num?)?.toInt() ?? _editRev;
      final res = await api.put<Map<String, dynamic>>(
        '/clips/${widget.clipId}/gaming-composition',
        data: {
          'plan': plan.toJson(),
          'expected_edit_rev': latestRev,
        },
      );
      final data = res.data;
      if (!mounted || data == null) return;
      setState(() {
        _editRev = (data['edit_rev'] as num?)?.toInt() ?? _editRev;
        _active = true;
      });
      widget.onCompositionSynced?.call();
    } catch (_) {
    } finally {
      if (mounted) setState(() => _loading = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final segCount = _plan?.segments.length ?? 0;
    final isActive = widget.isActiveOverride ?? _active;
    return Container(
      margin: const EdgeInsets.only(bottom: 4),
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 5),
      decoration: BoxDecoration(
        color: CfColors.surface,
        borderRadius: BorderRadius.circular(8),
        border: Border.all(
          color: (segCount > 0 && !isActive)
              ? Colors.amber.withValues(alpha: 0.45)
              : CfColors.brand.withValues(alpha: 0.35),
        ),
      ),
      child: Row(
        children: [
          const Icon(Icons.auto_awesome_mosaic_outlined,
              size: 14, color: CfColors.brand),
          const SizedBox(width: 6),
          const Text(
            'Gaming Motion Engine (9:16)',
            style: TextStyle(
              color: CfColors.textPrimary,
              fontSize: 11.5,
              fontWeight: FontWeight.w600,
            ),
          ),
          const SizedBox(width: 8),
          if (segCount > 0 && !isActive)
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
              decoration: BoxDecoration(
                color: Colors.amber.withValues(alpha: 0.16),
                borderRadius: BorderRadius.circular(6),
              ),
              child: const Text(
                'Kamera Live Aktif (GME Dijeda)',
                style: TextStyle(color: Colors.amberAccent, fontSize: 10.5),
              ),
            )
          else if (segCount > 0)
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
              decoration: BoxDecoration(
                color: CfColors.brand.withValues(alpha: 0.15),
                borderRadius: BorderRadius.circular(6),
              ),
              child: Text(
                '$segCount segmen · $_templateId',
                style: const TextStyle(color: CfColors.brand, fontSize: 10.5),
              ),
            ),
          const Spacer(),
          if (_loading)
            const Padding(
              padding: EdgeInsets.only(right: 8),
              child: SizedBox(
                width: 13,
                height: 13,
                child: CircularProgressIndicator(strokeWidth: 2),
              ),
            ),
          if (segCount > 0 && !isActive) ...[
            OutlinedButton.icon(
              onPressed: _loading ? null : _reactivateGme,
              icon: const Icon(Icons.refresh, size: 13),
              label: const Text('Pakai GME Lagi',
                  style: TextStyle(fontSize: 11)),
              style: OutlinedButton.styleFrom(
                visualDensity: VisualDensity.compact,
                padding:
                    const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
              ),
            ),
            const SizedBox(width: 6),
          ],
          FilledButton.tonalIcon(
            onPressed: _openDialog,
            icon: const Icon(Icons.tune, size: 14),
            label: Text(
              segCount > 0 ? 'Atur Komposisi 9:16' : 'Buat Komposisi 9:16',
              style: const TextStyle(fontSize: 11.5),
            ),
            style: FilledButton.styleFrom(
              visualDensity: VisualDensity.compact,
              padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
            ),
          ),
        ],
      ),
    );
  }
}

class _GamingCompositionDialog extends StatefulWidget {
  const _GamingCompositionDialog({
    required this.clipId,
    required this.playheadMs,
    required this.initialPlan,
    required this.initialTemplateId,
    required this.initialEditRev,
    required this.presets,
    required this.api,
    required this.onSavedAndBake,
  });

  final String clipId;
  final int playheadMs;
  final GamingCompositionPlan? initialPlan;
  final String initialTemplateId;
  final int initialEditRev;
  final List<_MotionPresetMeta> presets;
  final ApiClient api;
  final void Function(GamingCompositionPlan? plan, String templateId, int editRev)
      onSavedAndBake;

  @override
  State<_GamingCompositionDialog> createState() =>
      _GamingCompositionDialogState();
}

class _GamingCompositionDialogState extends State<_GamingCompositionDialog> {
  late GamingCompositionPlan? _plan = widget.initialPlan;
  late String _templateId = widget.presets.any((p) => p.id == widget.initialTemplateId)
      ? widget.initialTemplateId
      : widget.presets.first.id;
  late int _editRev = widget.initialEditRev;
  bool _busy = false;
  bool _dirty = false;
  bool _regionDirty = false;
  int _editRegionIdx = 0; // 0 = Facecam, 1 = Gameplay
  Rect _facecamRect = const Rect.fromLTWH(0.72, 0.62, 0.25, 0.32);
  Rect _gameplayRect = const Rect.fromLTWH(0.15, 0.10, 0.70, 0.80);
  String? _statusNote;
  VideoPlayerController? _previewCtl;
  bool _previewReady = false;

  final Map<String, String> _previewUrlCache = {};
  final Map<String, GamingCompositionPlan> _planCache = {};

  @override
  void initState() {
    super.initState();
    _syncRegionsFromPlan(_plan);
    // Langsung render preview saat dialog dibuka agar user langsung lihat hasilnya.
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) {
        if (_plan != null) {
          _renderDialogPreview(cacheForTemplate: _templateId);
        } else {
          _selectPresetAndPreview(_templateId);
        }
      }
    });
  }

  void _syncRegionsFromPlan(GamingCompositionPlan? plan) {
    final sa = plan?.raw['source_analysis'];
    if (sa is! Map) return;
    Rect? parseRect(dynamic raw) {
      if (raw is! Map) return null;
      final x = (raw['x'] as num?)?.toDouble();
      final y = (raw['y'] as num?)?.toDouble();
      final w = (raw['width'] as num?)?.toDouble();
      final h = (raw['height'] as num?)?.toDouble();
      if (x == null || y == null || w == null || h == null) return null;
      final cw = w.clamp(0.08, 1.0);
      final ch = h.clamp(0.08, 1.0);
      return Rect.fromLTWH(
        x.clamp(0.0, 1.0 - cw),
        y.clamp(0.0, 1.0 - ch),
        cw,
        ch,
      );
    }

    final fc = parseRect(sa['facecam_region']);
    final gp = parseRect(sa['gameplay_region']);
    if (fc != null) _facecamRect = fc;
    if (gp != null) _gameplayRect = gp;
  }

  Map<String, dynamic> _buildSourceAnalysisPayload() {
    final prevSa = _plan?.raw['source_analysis'];
    final sourceId =
        (prevSa is Map ? prevSa['source_id'] as String? : null) ?? widget.clipId;
    return {
      if (prevSa is Map) ...Map<String, dynamic>.from(prevSa),
      'source_id': sourceId,
      'facecam_region': {
        'x': double.parse(_facecamRect.left.toStringAsFixed(4)),
        'y': double.parse(_facecamRect.top.toStringAsFixed(4)),
        'width': double.parse(_facecamRect.width.toStringAsFixed(4)),
        'height': double.parse(_facecamRect.height.toStringAsFixed(4)),
        'confidence': 1.0,
        'source': 'manual',
      },
      'gameplay_region': {
        'x': double.parse(_gameplayRect.left.toStringAsFixed(4)),
        'y': double.parse(_gameplayRect.top.toStringAsFixed(4)),
        'width': double.parse(_gameplayRect.width.toStringAsFixed(4)),
        'height': double.parse(_gameplayRect.height.toStringAsFixed(4)),
        'confidence': 1.0,
        'source': 'manual',
      },
    };
  }

  GamingCompositionPlan _applyRegionsToPlan(GamingCompositionPlan plan) {
    final sa = _buildSourceAnalysisPayload();
    final updatedRaw = Map<String, dynamic>.from(plan.raw)
      ..['source_analysis'] = sa;
    final updatedSegs = [
      for (final seg in plan.segments)
        CompositionSegment(
          id: seg.id,
          startMs: seg.startMs,
          endMs: seg.endMs,
          layout: seg.layout,
          origin: seg.origin,
          confidence: seg.confidence,
          locked: seg.locked,
          enabled: seg.enabled,
          revision: seg.revision + 1,
          evidence: seg.evidence,
          warnings: seg.warnings,
          raw: Map<String, dynamic>.from(seg.raw)
            ..['layers'] = [
              for (final layer in (seg.raw['layers'] as List? ?? const []))
                if (layer is Map)
                  Map<String, dynamic>.from(layer)
                    ..['crop_rect'] = layer['source_region'] == 'facecam'
                        ? sa['facecam_region']
                        : (layer['source_region'] == 'gameplay'
                              ? sa['gameplay_region']
                              : layer['crop_rect']),
            ],
        ),
    ];
    return GamingCompositionPlan(
      schemaVersion: plan.schemaVersion,
      templateId: plan.templateId,
      segments: updatedSegs,
      raw: updatedRaw,
    );
  }

  @override
  void dispose() {
    _previewCtl?.dispose();
    super.dispose();
  }

  void _selectPresetOnly(String presetId) {
    setState(() {
      _templateId = presetId;
      _statusNote =
          'Preset "$presetId" dipilih. Klik "Apply & Preview" untuk menerapkan & merender preview 9:16.';
    });
  }

  Future<void> _selectPresetAndPreview(
    String presetId, {
    bool force = false,
  }) async {
    setState(() {
      _templateId = presetId;
      _busy = true;
      _statusNote = 'Menyiapkan motion "$presetId"...';
    });

    try {
      if (!force) {
        final cachedUrl = _previewUrlCache[presetId];
        final cachedPlan = _planCache[presetId];
        if (cachedUrl != null && cachedPlan != null) {
          setState(() {
            _plan = cachedPlan;
            _dirty = true;
            _statusNote = 'Memuat preview "$presetId" dari cache sesi...';
          });
          await _playPreviewUrl(cachedUrl);
          return;
        }
      }

      final res = await widget.api.post<Map<String, dynamic>>(
        '/clips/${widget.clipId}/gaming-composition/plan',
        data: {
          'template_id': presetId,
          'motion_template_id': presetId,
          if (_regionDirty || _plan?.raw['source_analysis'] != null)
            'source_analysis': _buildSourceAnalysisPayload(),
        },
      );
      final data = res.data;
      if (!mounted || data == null) return;
      final rawPlan = data['plan'];
      if (rawPlan is Map) {
        final parsed =
            GamingCompositionPlan.fromJson(Map<String, dynamic>.from(rawPlan));
        _planCache[presetId] = parsed;
        if (!_regionDirty) _syncRegionsFromPlan(parsed);
        setState(() {
          _editRev = (data['edit_rev'] as num?)?.toInt() ?? _editRev;
          _plan = parsed;
          _dirty = false;
          _regionDirty = false;
          _statusNote =
              'Plan "$presetId" (${parsed.segments.length} segmen). Merender preview 9:16...';
        });
      }
      await _renderDialogPreview(cacheForTemplate: presetId, force: force);
    } catch (e) {
      if (mounted) setState(() => _statusNote = 'Gagal memuat "$presetId": $e');
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<bool> _persistDraftToBackend() async {
    final plan = _plan;
    if (plan == null) return false;
    try {
      final res = await widget.api.put<Map<String, dynamic>>(
        '/clips/${widget.clipId}/gaming-composition',
        data: {
          'plan': plan.toJson(),
          'expected_edit_rev': _editRev,
        },
      );
      final data = res.data;
      if (data != null && mounted) {
        setState(() {
          _editRev = (data['edit_rev'] as num?)?.toInt() ?? _editRev;
          _dirty = false;
        });
      }
      return true;
    } catch (e) {
      if (e.toString().contains('409')) {
        final latest = await widget.api.get<Map<String, dynamic>>(
          '/clips/${widget.clipId}/gaming-composition',
        );
        final latestRev = (latest.data?['edit_rev'] as num?)?.toInt();
        final res = await widget.api.put<Map<String, dynamic>>(
          '/clips/${widget.clipId}/gaming-composition',
          data: {
            'plan': plan.toJson(),
            'expected_edit_rev': ?latestRev,
          },
        );
        final data = res.data;
        if (data != null && mounted) {
          setState(() {
            _editRev =
                (data['edit_rev'] as num?)?.toInt() ?? (latestRev ?? _editRev);
            _dirty = false;
          });
        }
        return true;
      }
      rethrow;
    }
  }

  Future<void> _applyAndPreview() async {
    final activeTpl = _plan?.templateId;
    if (_plan == null || activeTpl != _templateId) {
      await _selectPresetAndPreview(_templateId, force: true);
      return;
    }
    if (_regionDirty && _plan != null) {
      _plan = _applyRegionsToPlan(_plan!);
      _dirty = true;
    }
    setState(() {
      _busy = true;
      _statusNote = 'Menyimpan perubahan & merender ulang preview 9:16...';
    });
    try {
      await _persistDraftToBackend();
      _regionDirty = false;
      await _renderDialogPreview(cacheForTemplate: _templateId, force: true);
    } catch (e) {
      if (mounted) setState(() => _statusNote = 'Apply & Preview gagal: $e');
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _renderDialogPreview({
    String? cacheForTemplate,
    bool force = false,
  }) async {
    final res = await widget.api.post<Map<String, dynamic>>(
      '/clips/${widget.clipId}/gaming-composition/preview',
      data: {'high_quality': false, 'force': force},
    );
    final data = res.data;
    if (!mounted || data == null) return;
    final relUrl = data['preview_url'] as String?;
    if (relUrl == null || relUrl.isEmpty) return;

    final origin = Uri.parse(widget.api.dio.options.baseUrl).origin;
    final fullUrl =
        '$origin$relUrl?t=${DateTime.now().millisecondsSinceEpoch}';
    if (cacheForTemplate != null) {
      _previewUrlCache[cacheForTemplate] = fullUrl;
    }
    await _playPreviewUrl(fullUrl, dimsLabel: '${data['width']}×${data['height']}');
  }

  Future<void> _playPreviewUrl(String fullUrl, {String dimsLabel = '540×960'}) async {
    final old = _previewCtl;
    final nextCtl = VideoPlayerController.networkUrl(Uri.parse(fullUrl));
    await nextCtl.initialize();
    await nextCtl.setLooping(true);
    await nextCtl.play();
    if (!mounted) {
      await nextCtl.dispose();
      return;
    }
    setState(() {
      _previewCtl = nextCtl;
      _previewReady = true;
      _statusNote =
          'Preview $_templateId ($dimsLabel) siap. Pilih template lain untuk membandingkan, atau klik Simpan & Bake.';
    });
    await old?.dispose();
  }

  Future<void> _saveAndBakeMain() async {
    setState(() {
      _busy = true;
      _statusNote = 'Menyimpan & memulai Bake ke preview utama...';
    });
    try {
      final activeTpl = _plan?.templateId;
      if (_plan == null || activeTpl != _templateId) {
        final res = await widget.api.post<Map<String, dynamic>>(
          '/clips/${widget.clipId}/gaming-composition/plan',
          data: {
            'template_id': _templateId,
            'motion_template_id': _templateId,
            if (_regionDirty || _plan?.raw['source_analysis'] != null)
              'source_analysis': _buildSourceAnalysisPayload(),
          },
        );
        final data = res.data;
        if (data != null) {
          final rawPlan = data['plan'];
          if (rawPlan is Map) {
            _plan = GamingCompositionPlan.fromJson(
                Map<String, dynamic>.from(rawPlan));
          }
          _editRev = (data['edit_rev'] as num?)?.toInt() ?? _editRev;
          _dirty = false;
          _regionDirty = false;
        }
      } else if (_regionDirty || _dirty) {
        if (_regionDirty && _plan != null) {
          _plan = _applyRegionsToPlan(_plan!);
        }
        await _persistDraftToBackend();
        _regionDirty = false;
      }
      if (!mounted) return;
      widget.onSavedAndBake(_plan, _templateId, _editRev);
      Navigator.of(context).pop();
    } catch (e) {
      if (mounted) {
        setState(() {
          _busy = false;
          _statusNote = 'Gagal menyimpan: $e';
        });
      }
    }
  }

  Widget _buildMiniAngleEditor() {
    final activeRect = _editRegionIdx == 0 ? _facecamRect : _gameplayRect;
    final baseW = _editRegionIdx == 0 ? 0.55 : 1.0;
    final zoom = (baseW / activeRect.width).clamp(1.0, 3.5);
    final thumbUrl =
        '${widget.api.dio.options.baseUrl}/clips/${widget.clipId}/thumbnail';

    void moveActive(Offset delta, Size boxSize) {
      if (boxSize.width <= 0 || boxSize.height <= 0) return;
      final r = _editRegionIdx == 0 ? _facecamRect : _gameplayRect;
      final nx = (r.left + delta.dx / boxSize.width).clamp(0.0, 1.0 - r.width);
      final ny = (r.top + delta.dy / boxSize.height).clamp(0.0, 1.0 - r.height);
      setState(() {
        final next = Rect.fromLTWH(nx, ny, r.width, r.height);
        if (_editRegionIdx == 0) {
          _facecamRect = next;
        } else {
          _gameplayRect = next;
        }
        _regionDirty = true;
        _dirty = true;
      });
    }

    void zoomActive(double nextZoom) {
      final r = _editRegionIdx == 0 ? _facecamRect : _gameplayRect;
      final aspect = r.width / r.height.clamp(0.08, 1.0);
      final nw = (baseW / nextZoom).clamp(0.10, 1.0);
      final nh = (nw / aspect).clamp(0.10, 1.0);
      final cx = r.center.dx;
      final cy = r.center.dy;
      setState(() {
        final next = Rect.fromLTWH(
          (cx - nw / 2).clamp(0.0, 1.0 - nw),
          (cy - nh / 2).clamp(0.0, 1.0 - nh),
          nw,
          nh,
        );
        if (_editRegionIdx == 0) {
          _facecamRect = next;
        } else {
          _gameplayRect = next;
        }
        _regionDirty = true;
        _dirty = true;
      });
    }

    Widget regionBox(Rect r, String label, Color color, bool selected) {
      return Positioned.fill(
        child: LayoutBuilder(
          builder: (_, box) => Stack(
            children: [
              Positioned(
                left: r.left * box.maxWidth,
                top: r.top * box.maxHeight,
                width: r.width * box.maxWidth,
                height: r.height * box.maxHeight,
                child: IgnorePointer(
                  child: Container(
                    decoration: BoxDecoration(
                      border: Border.all(
                        color: color,
                        width: selected ? 2 : 1.2,
                      ),
                      color: color.withValues(alpha: selected ? 0.14 : 0.05),
                    ),
                    alignment: Alignment.topLeft,
                    child: Container(
                      color: color,
                      padding: const EdgeInsets.symmetric(
                          horizontal: 4, vertical: 1),
                      child: Text(
                        label,
                        style: const TextStyle(
                          color: Colors.black,
                          fontSize: 8.5,
                          fontWeight: FontWeight.w700,
                        ),
                      ),
                    ),
                  ),
                ),
              ),
            ],
          ),
        ),
      );
    }

    return Container(
      padding: const EdgeInsets.all(10),
      decoration: BoxDecoration(
        color: Colors.white.withValues(alpha: 0.03),
        borderRadius: BorderRadius.circular(10),
        border: Border.all(color: Colors.white12),
      ),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          SizedBox(
            width: 200,
            child: AspectRatio(
              aspectRatio: 16 / 9,
              child: LayoutBuilder(
                builder: (_, box) => GestureDetector(
                  onTapDown: (d) {
                    final nx = d.localPosition.dx / box.maxWidth;
                    final ny = d.localPosition.dy / box.maxHeight;
                    final pt = Offset(nx, ny);
                    if (_facecamRect.contains(pt)) {
                      setState(() => _editRegionIdx = 0);
                    } else if (_gameplayRect.contains(pt)) {
                      setState(() => _editRegionIdx = 1);
                    }
                  },
                  onPanUpdate: (d) =>
                      moveActive(d.delta, Size(box.maxWidth, box.maxHeight)),
                  child: ClipRRect(
                    borderRadius: BorderRadius.circular(6),
                    child: Stack(
                      fit: StackFit.expand,
                      children: [
                        Image.network(
                          thumbUrl,
                          fit: BoxFit.cover,
                          cacheWidth: 480,
                          gaplessPlayback: true,
                          errorBuilder: (_, _, _) =>
                              const ColoredBox(color: Colors.black54),
                        ),
                        regionBox(
                          _gameplayRect,
                          'gameplay',
                          Colors.amberAccent,
                          _editRegionIdx == 1,
                        ),
                        regionBox(
                          _facecamRect,
                          'facecam',
                          Colors.tealAccent,
                          _editRegionIdx == 0,
                        ),
                      ],
                    ),
                  ),
                ),
              ),
            ),
          ),
          const SizedBox(width: 12),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              mainAxisSize: MainAxisSize.min,
              children: [
                const Text(
                  'Editor Mini Angle (seret kotak di thumbnail):',
                  style: TextStyle(
                    color: CfColors.textPrimary,
                    fontSize: 11.5,
                    fontWeight: FontWeight.w600,
                  ),
                ),
                const SizedBox(height: 6),
                Wrap(
                  spacing: 6,
                  children: [
                    ChoiceChip(
                      label: const Text('Facecam', style: TextStyle(fontSize: 11)),
                      selected: _editRegionIdx == 0,
                      onSelected: (_) => setState(() => _editRegionIdx = 0),
                      visualDensity: VisualDensity.compact,
                    ),
                    ChoiceChip(
                      label: const Text('Gameplay', style: TextStyle(fontSize: 11)),
                      selected: _editRegionIdx == 1,
                      onSelected: (_) => setState(() => _editRegionIdx = 1),
                      visualDensity: VisualDensity.compact,
                    ),
                  ],
                ),
                const SizedBox(height: 4),
                Row(
                  children: [
                    Text(
                      'Zoom ${zoom.toStringAsFixed(2)}×',
                      style: const TextStyle(
                        color: CfColors.textSecondary,
                        fontSize: 11,
                      ),
                    ),
                    Expanded(
                      child: Slider(
                        value: zoom,
                        min: 1.0,
                        max: 3.5,
                        onChanged: _busy ? null : zoomActive,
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

  @override
  Widget build(BuildContext context) {
    final ctl = _previewCtl;
    return Dialog(
      backgroundColor: CfColors.surface,
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(14)),
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 980, maxHeight: 620),
        child: Padding(
          padding: const EdgeInsets.all(16),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Row(
                children: [
                  const Icon(Icons.auto_awesome_mosaic_outlined,
                      size: 18, color: CfColors.brand),
                  const SizedBox(width: 8),
                  const Text(
                    'Gaming Motion Studio — Bandingkan & Pilih Motion 9:16',
                    style: TextStyle(
                      color: CfColors.textPrimary,
                      fontSize: 15,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                  const Spacer(),
                  if (_busy)
                    const Padding(
                      padding: EdgeInsets.only(right: 10),
                      child: SizedBox(
                        width: 16,
                        height: 16,
                        child: CircularProgressIndicator(strokeWidth: 2),
                      ),
                    ),
                  IconButton(
                    icon: const Icon(Icons.close, size: 18),
                    onPressed: _busy ? null : () => Navigator.of(context).pop(),
                  ),
                ],
              ),
              const SizedBox(height: 10),
              Flexible(
                child: Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    // Kiri: 9 Kartu Preset Motion + Track Komposisi.
                    Expanded(
                      flex: 3,
                      child: SingleChildScrollView(
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            const Text(
                              'Pilih Motion Preset (klik lalu tekan Apply):',
                              style: TextStyle(
                                color: CfColors.textSecondary,
                                fontSize: 11.5,
                                fontWeight: FontWeight.w600,
                              ),
                            ),
                            const SizedBox(height: 8),
                            Wrap(
                              spacing: 8,
                              runSpacing: 8,
                              children: [
                                for (final p in widget.presets)
                                  InkWell(
                                    onTap: _busy
                                        ? null
                                        : () => _selectPresetOnly(p.id),
                                    borderRadius: BorderRadius.circular(10),
                                    child: Container(
                                      width: 212,
                                      padding: const EdgeInsets.all(9),
                                      decoration: BoxDecoration(
                                        color: p.id == _templateId
                                            ? CfColors.brand.withValues(alpha: 0.14)
                                            : Colors.white.withValues(alpha: 0.03),
                                        borderRadius: BorderRadius.circular(10),
                                        border: Border.all(
                                          color: p.id == _templateId
                                              ? CfColors.brand
                                              : Colors.white12,
                                          width: p.id == _templateId ? 1.5 : 1,
                                        ),
                                      ),
                                      child: Column(
                                        crossAxisAlignment: CrossAxisAlignment.start,
                                        children: [
                                          Row(
                                            children: [
                                              Expanded(
                                                child: Text(
                                                  p.label,
                                                  style: const TextStyle(
                                                    color: CfColors.textPrimary,
                                                    fontSize: 12,
                                                    fontWeight: FontWeight.w600,
                                                  ),
                                                ),
                                              ),
                                              if (p.id == _templateId)
                                                const Icon(Icons.check_circle,
                                                    size: 13, color: Colors.tealAccent),
                                            ],
                                          ),
                                          const SizedBox(height: 2),
                                          Text(
                                            p.cat,
                                            style: const TextStyle(
                                              color: CfColors.brand,
                                              fontSize: 10,
                                              fontWeight: FontWeight.w600,
                                            ),
                                          ),
                                          const SizedBox(height: 3),
                                          Text(
                                            p.desc,
                                            maxLines: 2,
                                            overflow: TextOverflow.ellipsis,
                                            style: const TextStyle(
                                              color: CfColors.textSecondary,
                                              fontSize: 10,
                                            ),
                                          ),
                                        ],
                                      ),
                                    ),
                                  ),
                              ],
                            ),
                            if (_statusNote != null) ...[
                              const SizedBox(height: 10),
                              Text(
                                _statusNote!,
                                style: const TextStyle(
                                    color: CfColors.textSecondary,
                                    fontSize: 11.5),
                              ),
                            ],
                            const SizedBox(height: 10),
                            _buildMiniAngleEditor(),
                            const SizedBox(height: 10),
                            if (_plan != null)
                              GamingCompositionTrack(
                                plan: _plan!,
                                playheadMs: widget.playheadMs,
                                onPlanChanged: (next) {
                                  setState(() {
                                    _plan = next;
                                    _dirty = true;
                                    _statusNote =
                                        'Segmen diubah. Klik "Apply & Preview" untuk melihat hasil, atau "Simpan & Bake".';
                                  });
                                },
                              ),
                            const SizedBox(height: 8),
                            FilledButton.tonalIcon(
                              onPressed: _busy ? null : _applyAndPreview,
                              icon: const Icon(Icons.play_arrow, size: 16),
                              label: const Text('Apply & Preview'),
                            ),
                          ],
                        ),
                      ),
                    ),
                    const SizedBox(width: 16),
                    // Kanan: preview player 9:16 + progressbar scrub di dalam dialog.
                    SizedBox(
                      width: 230,
                      child: Column(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          AspectRatio(
                            aspectRatio: 9 / 16,
                            child: Container(
                              decoration: BoxDecoration(
                                color: Colors.black,
                                borderRadius: BorderRadius.circular(10),
                                border: Border.all(color: Colors.white24),
                              ),
                              clipBehavior: Clip.antiAlias,
                              child: _previewReady && ctl != null
                                  ? Stack(
                                      fit: StackFit.expand,
                                      children: [
                                        GestureDetector(
                                          onTap: () {
                                            if (ctl.value.isPlaying) {
                                              ctl.pause();
                                            } else {
                                              ctl.play();
                                            }
                                          },
                                          child: VideoPlayer(ctl),
                                        ),
                                        if (_busy)
                                          Container(
                                            color: Colors.black45,
                                            child: const Center(
                                              child: CircularProgressIndicator(
                                                  strokeWidth: 2),
                                            ),
                                          ),
                                      ],
                                    )
                                  : Center(
                                      child: Padding(
                                        padding: const EdgeInsets.all(12),
                                        child: _busy
                                            ? const CircularProgressIndicator(
                                                strokeWidth: 2)
                                            : const Text(
                                                'Memuat preview 9:16...',
                                                textAlign: TextAlign.center,
                                                style: TextStyle(
                                                    color: Colors.white54,
                                                    fontSize: 11),
                                              ),
                                      ),
                                    ),
                            ),
                          ),
                          if (_previewReady && ctl != null) ...[
                            const SizedBox(height: 6),
                            _PreviewProgressBar(controller: ctl),
                          ],
                        ],
                      ),
                    ),
                  ],
                ),
              ),
              const SizedBox(height: 12),
              Row(
                mainAxisAlignment: MainAxisAlignment.end,
                children: [
                  TextButton(
                    onPressed: _busy ? null : () => Navigator.of(context).pop(),
                    child: const Text('Batal'),
                  ),
                  const SizedBox(width: 8),
                  FilledButton.icon(
                    onPressed:
                        (_busy || _plan == null) ? null : _saveAndBakeMain,
                    icon: const Icon(Icons.check, size: 16),
                    label: const Text('Simpan & Bake ke Preview Utama'),
                  ),
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _PreviewProgressBar extends StatefulWidget {
  final VideoPlayerController controller;
  const _PreviewProgressBar({required this.controller});

  @override
  State<_PreviewProgressBar> createState() => _PreviewProgressBarState();
}

class _PreviewProgressBarState extends State<_PreviewProgressBar> {
  double? _dragMs;

  static String _fmt(Duration d) {
    final totalSec = d.inSeconds.clamp(0, 359999);
    final m = (totalSec ~/ 60).toString().padLeft(2, '0');
    final s = (totalSec % 60).toString().padLeft(2, '0');
    return '$m:$s';
  }

  void _cycleSpeed(double current) {
    final next = current < 1.4 ? 1.5 : (current < 1.9 ? 2.0 : 1.0);
    widget.controller.setPlaybackSpeed(next);
  }

  @override
  Widget build(BuildContext context) {
    return ValueListenableBuilder<VideoPlayerValue>(
      valueListenable: widget.controller,
      builder: (context, val, _) {
        final durMs = val.duration.inMilliseconds.toDouble();
        final posMs = val.position.inMilliseconds.toDouble();
        final maxMs = durMs > 0 ? durMs : 1.0;
        final currentMs = (_dragMs ?? posMs).clamp(0.0, maxMs);
        final speed = val.playbackSpeed;

        return Container(
          padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
          decoration: BoxDecoration(
            color: const Color(0xFF151923),
            borderRadius: BorderRadius.circular(8),
            border: Border.all(color: Colors.white12),
          ),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              SliderTheme(
                data: SliderTheme.of(context).copyWith(
                  trackHeight: 3,
                  thumbShape:
                      const RoundSliderThumbShape(enabledThumbRadius: 6),
                  overlayShape:
                      const RoundSliderOverlayShape(overlayRadius: 11),
                ),
                child: Slider(
                  min: 0,
                  max: maxMs,
                  value: currentMs,
                  activeColor: Colors.tealAccent,
                  inactiveColor: Colors.white24,
                  onChanged: durMs <= 0
                      ? null
                      : (v) {
                          setState(() => _dragMs = v);
                        },
                  onChangeEnd: durMs <= 0
                      ? null
                      : (v) async {
                          await widget.controller
                              .seekTo(Duration(milliseconds: v.round()));
                          if (mounted) setState(() => _dragMs = null);
                        },
                ),
              ),
              Row(
                children: [
                  InkWell(
                    borderRadius: BorderRadius.circular(6),
                    onTap: () {
                      if (val.isPlaying) {
                        widget.controller.pause();
                      } else {
                        widget.controller.play();
                      }
                    },
                    child: Padding(
                      padding: const EdgeInsets.all(2),
                      child: Icon(
                        val.isPlaying ? Icons.pause : Icons.play_arrow,
                        size: 16,
                        color: Colors.white,
                      ),
                    ),
                  ),
                  const SizedBox(width: 4),
                  Text(
                    '${_fmt(Duration(milliseconds: currentMs.round()))} / ${_fmt(val.duration)}',
                    style: const TextStyle(
                      color: Colors.white70,
                      fontSize: 10,
                      fontFeatures: [FontFeature.tabularFigures()],
                    ),
                  ),
                  const Spacer(),
                  InkWell(
                    borderRadius: BorderRadius.circular(6),
                    onTap: () => _cycleSpeed(speed),
                    child: Container(
                      padding: const EdgeInsets.symmetric(
                          horizontal: 6, vertical: 2),
                      decoration: BoxDecoration(
                        color: speed > 1.0
                            ? Colors.tealAccent.withValues(alpha: 0.18)
                            : Colors.white10,
                        borderRadius: BorderRadius.circular(5),
                      ),
                      child: Text(
                        speed == speed.roundToDouble()
                            ? '${speed.toInt()}x'
                            : '${speed.toStringAsFixed(1)}x',
                        style: TextStyle(
                          color: speed > 1.0
                              ? Colors.tealAccent
                              : Colors.white70,
                          fontSize: 10,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                    ),
                  ),
                ],
              ),
            ],
          ),
        );
      },
    );
  }
}
