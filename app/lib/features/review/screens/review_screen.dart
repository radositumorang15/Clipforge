// Layar Review ClipForge — layar utama untuk keputusan klip dalam 30 detik.
// Lihat DESIGN.md §5.2 dan PRD Bagian 12.

import 'dart:async';
import 'dart:convert';
import 'dart:io' show File;
import 'dart:ui' as ui;
import 'package:dio/dio.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';
import 'package:video_player/video_player.dart';
import '../../../core/models/caption.dart';
import '../../../core/models/clip.dart';
import '../../../core/models/clip_angle.dart';
import '../../../core/models/gaming_layout.dart';
import '../../../core/models/paragraph_overrides.dart';
import '../../../core/models/source.dart';
import '../../../core/models/transcript_word.dart';
import '../../../core/network/api_client.dart';
import '../../../core/providers/clipforge_providers.dart';
import '../../../core/providers/motion_text_providers.dart';
import '../../../core/responsive/adaptive_layout.dart';
import '../../../core/theme/cf_colors.dart';
import '../../../core/theme/cf_radius.dart';
import '../../../core/theme/cf_space.dart';
import '../../../core/theme/cf_track_colors.dart';
import '../../../core/widgets/cf_button.dart';
import '../../../core/widgets/capcut_caption_overlay.dart';
import '../../../core/widgets/clip_range_panel.dart';
import '../../../core/models/timeline_effects.dart';
import '../../../core/motion/clip_edit_controller.dart';
import '../../../core/widgets/motion_generation_progress.dart';
import '../../../core/widgets/motion_preview_player.dart';
import '../../../core/widgets/motion_beats_timeline_strip.dart';
import '../../../core/widgets/cf_thumbnail.dart';
import '../../../core/widgets/clip_card.dart';
import '../../../core/widgets/clip_style_picker.dart';
import '../../../core/widgets/clip_timeline.dart';
import '../../../core/widgets/preview_timeline_split.dart';
import '../../../core/widgets/score_bar.dart';
import '../../../core/widgets/score_bar_group.dart';
import '../../../core/widgets/task_error_dialog.dart';

class ReviewScreen extends ConsumerStatefulWidget {
  const ReviewScreen({super.key});

  @override
  ConsumerState<ReviewScreen> createState() => _ReviewScreenState();
}

class _ReviewScreenState extends ConsumerState<ReviewScreen> {
  int _currentIndex = 0;
  bool _isPlaying = false;
  VideoPlayerController? _videoController;
  String? _loadedClipId;
  String? _loadedSourceId;
  int _videoSetupGen = 0;
  bool _isPlayerLoading = false;
  bool _hasPlayerError = false;

  /// Posisi playback di luar setState: hanya widget yang memakainya yang dibangun ulang.
  final ValueNotifier<int> _playbackMs = ValueNotifier<int>(0);
  bool _showProjectsOverview = false;
  bool _isTrimming = false;
  String? _decisionInFlightClipId;
  ({Clip clip, int startMs, int endMs})? _queuedTrim;
  final Map<String, int> _trimSeqByClip = {};
  final Map<String, Clip> _trimOverrides = {};

  /// Override penuh setelah reset ke asli (sampai provider refresh / edit baru).
  final Map<String, Clip> _localClipOverrides = {};
  Clip? _boundsClip;
  final Map<String, Map<String, dynamic>> _motionPlanOverrides = {};
  final Map<String, String> _motionPreviewUrls = {};
  int _previewVersion = 0;

  /// Status preview motion per klip (sudah dicek ke server / basi / sedang dirender).
  final Set<String> _motionChecked = {};
  final Set<String> _motionStale = {};
  final Set<String> _motionRendering = {};
  final Set<String> _motionRenderQueued = {};
  Timer? _captionMotionTimer;
  Timer? _proxyRetryTimer;
  int _proxyRetryAttempt = 0;
  String? _proxyRetryClipId;

  /// True bila Live Edit memutar `clip_cuts` (sudah terpotong) — seek relatif 0.
  bool _videoIsClipNative = false;

  /// Batch apply gaya motion ke semua kandidat.
  bool _isBatchMotion = false;
  int _batchMotionDone = 0;
  int _batchMotionTotal = 0;

  /// Naik setiap pemutar Live Edit mulai play: pemutar Preview Motion ikut dijeda.
  final ValueNotifier<int> _pauseMotion = ValueNotifier<int>(0);

  /// Antrean PUT terurut per clipId (menjaga edit_rev & mencegah write bertabrakan).
  late final ClipEditController _editCtl = ClipEditController(
    (clipId, payload, {required invalidate}) =>
        updateClipData(ref, clipId, payload, invalidate: invalidate),
    onMotionStale: (clipId) {
      if (!mounted) return;
      ref.invalidate(clipsProvider(ref.read(activeSourceIdProvider)));
      ref.invalidate(allClipsProvider);
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(
          content: Text('Motion plan di server lebih baru — memuat ulang…'),
          backgroundColor: CfColors.brand,
        ),
      );
    },
    onFlushFailed: (confirmed, _) {
      if (!mounted) return;
      final prev = _trimOverrides[confirmed.clipId];
      if (!_editCtl.hasPendingFor(confirmed.clipId) &&
          prev != null &&
          confirmed.editSpec != null) {
        setState(() {
          _trimOverrides[confirmed.clipId] = prev.copyWith(
            editSpec: confirmed.editSpec,
            editRev: confirmed.rev,
            motionRev: confirmed.motionRev,
          );
        });
      }
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          content: const Text('Gagal menyimpan perubahan timeline'),
          backgroundColor: CfColors.error,
          action: SnackBarAction(
            label: 'Rincian',
            textColor: Colors.white,
            onPressed: () {
              showTaskFailureDialog(
                context,
                report: TaskFailureReport.fromException(
                  whatFailed: 'Gagal Menyimpan Perubahan Timeline',
                  clipLabel: confirmed.clipId,
                  stage: 'Sinkronisasi Edit (PUT /clips)',
                  error:
                      'Konflik revisi atau koneksi saat menyimpan edit timeline',
                ),
              );
            },
          ),
        ),
      );
    },
    onFlushSucceeded: (clipId, _) {
      if (!mounted) return;
      final snap = _editCtl.confirmedOf(clipId);
      final prev = _trimOverrides[clipId];
      if (snap != null && prev != null) {
        _trimOverrides[clipId] = prev.copyWith(
          editRev: snap.rev,
          motionRev: snap.motionRev,
        );
      }
    },
  );

  void _seedEditConfirmed(Clip clip) {
    _editCtl.seedConfirmed(
      ClipEditSnapshot(
        clipId: clip.id,
        rev: clip.editRev,
        motionRev: clip.motionRev,
        editSpec: clip.editSpec == null
            ? null
            : Map<String, dynamic>.from(clip.editSpec!),
        motionSpec: clip.motionSpec == null
            ? null
            : Map<String, dynamic>.from(clip.motionSpec!),
      ),
    );
  }

  List<Clip> _candidates = const [];

  String get _mediaHost => ref
      .read(dioProvider)
      .options
      .baseUrl
      .replaceAll(RegExp(r'/api/v1/?$'), '');

  /// Gabungkan override lokal tanpa menimpa `captions` / data server yang lebih baru.
  Clip _resolveDisplayedClip(Clip rawClip) {
    var clip = _localClipOverrides[rawClip.id] ?? rawClip;
    final trim = _trimOverrides[rawClip.id];
    if (trim != null) {
      final mergedEdit = <String, dynamic>{
        ...?rawClip.editSpec,
        ...?trim.editSpec,
      };
      // Captions selalu dari server (raw) — override kata disimpan lewat /edit.
      final serverCaps = rawClip.editSpec?['captions'];
      if (serverCaps is Map<String, dynamic>) {
        mergedEdit['captions'] = Map<String, dynamic>.from(serverCaps);
      }
      final fromProvider = ref
          .read(clipCaptionsProvider(rawClip.id))
          .value
          ?.editSpec;
      if (fromProvider != null) {
        final caps = Map<String, dynamic>.from(
          (mergedEdit['captions'] as Map<String, dynamic>?) ?? {},
        );
        caps['overrides'] = fromProvider.overrides
            .map((o) => o.toJson())
            .toList();
        mergedEdit['captions'] = caps;
      }
      clip = clip.copyWith(
        startMs: trim.startMs,
        endMs: trim.endMs,
        durationMs: trim.durationMs,
        hookHeadline: trim.hookHeadline ?? clip.hookHeadline,
        editSpec: mergedEdit,
        editRev: trim.editRev,
        motionRev: trim.motionRev,
      );
    }
    if (_motionPlanOverrides.containsKey(clip.id)) {
      clip = clip.copyWith(motionSpec: _motionPlanOverrides[clip.id]);
    }
    return clip;
  }

  void _handleMotionPlanUpdated(
    String clipId,
    Map<String, dynamic> plan,
    String? previewPath,
  ) {
    setState(() {
      _previewVersion++;
      _localClipOverrides.remove(clipId);
      _motionPlanOverrides[clipId] = plan;
      _motionStale.remove(clipId);
      if (previewPath != null) {
        _motionPreviewUrls[clipId] =
            '$_mediaHost$previewPath?v=$_previewVersion';
      } else {
        _motionPreviewUrls.remove(clipId);
        _motionChecked.remove(clipId);
      }
    });
    ref.invalidate(clipsProvider(ref.read(activeSourceIdProvider)));
    ref.invalidate(allClipsProvider);
  }

  /// Terapkan gaya edit terpilih (mis. Gaming) ke semua kandidat secara berurutan.
  Future<void> _applyMotionStyleToAll() async {
    if (_isBatchMotion || _candidates.isEmpty) return;

    final styleId = ref.read(selectedClipStyleProvider);
    final styles = ref.read(clipStylesProvider).value ?? const [];
    final styleName =
        styles
            .where((s) => s['id'] == styleId)
            .map((s) => (s['name'] as String?) ?? styleId)
            .firstOrNull ??
        styleId;
    final gamingMode = isGamingStyleId(styleId)
        ? ref.read(selectedGamingTranscriptModeProvider)
        : null;

    final ok = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        backgroundColor: CfColors.surface,
        title: const Text('Terapkan gaya ke semua klip?'),
        content: Text(
          'Gaya "$styleName" akan digenerate untuk ${_candidates.length} klip '
          'secara berurutan. Proses ini bisa lama (AI per klip).',
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(ctx, false),
            child: const Text('Batal'),
          ),
          FilledButton(
            onPressed: () => Navigator.pop(ctx, true),
            child: const Text('Mulai'),
          ),
        ],
      ),
    );
    if (ok != true || !mounted) return;

    setState(() {
      _isBatchMotion = true;
      _batchMotionDone = 0;
      _batchMotionTotal = _candidates.length;
    });

    var success = 0;
    var failed = 0;
    String? lastError;

    for (var i = 0; i < _candidates.length; i++) {
      if (!mounted) break;
      final clip = _candidates[i];
      setState(() => _batchMotionDone = i);
      try {
        final res = await generateClipMotionPlan(
          ref,
          clip.id,
          styleId: styleId,
          gamingTranscriptMode: gamingMode,
        );
        if (res != null && res['plan'] is Map<String, dynamic>) {
          final plan = res['plan'] as Map<String, dynamic>;
          final previewPath = res['preview_url'] as String?;
          _handleMotionPlanUpdated(clip.id, plan, previewPath);
          success++;
        } else {
          failed++;
          lastError = 'Respons kosong untuk klip ${i + 1}';
        }
      } catch (e) {
        failed++;
        lastError = e is ApiException ? e.message : e.toString();
        debugPrint('Batch motion gagal untuk ${clip.id}: $e');
      }
    }

    if (!mounted) return;
    setState(() {
      _isBatchMotion = false;
      _batchMotionDone = _batchMotionTotal;
    });

    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(
        backgroundColor: failed == 0 ? CfColors.brand : CfColors.surfaceRaised,
        duration: const Duration(seconds: 5),
        content: Text(
          failed == 0
              ? 'Gaya "$styleName" diterapkan ke $success klip.'
              : 'Selesai: $success berhasil, $failed gagal'
                    '${lastError != null ? ' — $lastError' : ''}',
          style: TextStyle(
            color: failed == 0 ? Colors.black : CfColors.textPrimary,
          ),
        ),
      ),
    );
  }

  /// Sig override caption terakhir per klip — deteksi edit tanpa bergantung prev.value.
  final Map<String, String> _captionOverrideSig = {};

  /// Ambil preview motion yang sudah ada di server (tanpa merender).
  /// Jika cache basi (mis. setelah koreksi transkrip), bake ulang otomatis.
  Future<void> _checkMotionPreview(Clip clip) async {
    _motionChecked.add(clip.id);
    final urls = await fetchMotionPreview(ref, clip.id, cachedOnly: true);
    if (!mounted) return;
    setState(() {
      if (urls.preview != null) {
        _motionPreviewUrls[clip.id] = '$_mediaHost${urls.preview}';
      }
      urls.stale ? _motionStale.add(clip.id) : _motionStale.remove(clip.id);
    });
    if (urls.stale && clip.hasMotionPlan) {
      _captionMotionTimer?.cancel();
      _captionMotionTimer = Timer(const Duration(milliseconds: 400), () {
        if (mounted) _renderMotionPreview(clip, force: true);
      });
    }
  }

  Future<void> _renderMotionPreview(Clip clip, {bool force = false}) async {
    if (_motionRendering.contains(clip.id)) {
      _motionRenderQueued.add(clip.id);
      return;
    }
    setState(() => _motionRendering.add(clip.id));
    // Pastikan edit pending tersinkron ke DB sebelum backend merender preview motion.
    await _editCtl.flushNow();
    final urls = await fetchMotionPreview(ref, clip.id, force: force);
    if (!mounted) return;
    final again = _motionRenderQueued.remove(clip.id);
    setState(() {
      _motionRendering.remove(clip.id);
      if (urls.preview != null) {
        _motionPreviewUrls[clip.id] = '$_mediaHost${urls.preview}';
        if (!again) _motionStale.remove(clip.id);
      }
    });
    if (again) {
      _renderMotionPreview(clip, force: true);
      return;
    }
    if (urls.preview == null) {
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(
          backgroundColor: CfColors.surfaceRaised,
          content: Text(
            'Render preview motion gagal. Cek backend lalu coba lagi.',
            style: TextStyle(color: CfColors.textPrimary),
          ),
        ),
      );
    }
  }

  void _selectIndex(int i) {
    if (i < 0 || i >= _candidates.length) return;
    _videoController?.pause();
    if (_editCtl.hasPending) {
      unawaited(_editCtl.flushAll());
    }
    setState(() => _currentIndex = i);
    ref.read(selectedClipIdProvider.notifier).select(_candidates[i].id);
  }

  /// Seek ke posisi absolut klip (startMs-based). Clip-cuts memakai offset relatif 0.
  void _seekAbsolute(Clip clip, int absoluteMs) {
    final c = _videoController;
    if (c == null || !c.value.isInitialized) return;
    final ms = _videoIsClipNative
        ? (absoluteMs - clip.startMs).clamp(0, clip.durationMs)
        : absoluteMs;
    c.seekTo(Duration(milliseconds: ms));
  }

  void _replay(Clip clip) {
    final c = _videoController;
    if (c == null || !c.value.isInitialized) return;
    final start = _videoIsClipNative ? 0 : clip.startMs;
    c.seekTo(Duration(milliseconds: start)).then((_) => c.play());
  }

  /// Jika koreksi transkrip mengubah `captions.overrides` pada klip ber-motion, bake preview
  /// ulang di latar, versi lama tetap diputar sampai yang baru siap.
  void _scheduleCaptionMotionRebake(Clip clip, [List<CaptionOverride>? after]) {
    if (!mounted || !clip.hasMotionPlan) return;
    if (after != null) {
      final trim = _trimOverrides[clip.id];
      if (trim != null) {
        final caps = Map<String, dynamic>.from(
          (trim.editSpec?['captions'] as Map<String, dynamic>?) ?? {},
        );
        caps['overrides'] = after.map((e) => e.toJson()).toList();
        _trimOverrides[clip.id] = trim.copyWith(
          editSpec: {...?trim.editSpec, 'captions': caps},
        );
      }
    }
    setState(() => _motionStale.add(clip.id));
    ref.invalidate(motionTextLayoutProvider(clip.id));
    _captionMotionTimer?.cancel();
    _captionMotionTimer = Timer(const Duration(milliseconds: 800), () {
      if (mounted) _renderMotionPreview(clip, force: true);
    });
  }

  void _listenCaptionEdits(Clip clip) {
    ref.listen<Map<String, int>>(captionOverrideRevProvider, (prev, next) {
      if (!clip.hasMotionPlan) return;
      final beforeTick = prev?[clip.id] ?? 0;
      final afterTick = next[clip.id] ?? 0;
      if (afterTick <= beforeTick) return;
      _scheduleCaptionMotionRebake(clip);
    });
    ref.listen<AsyncValue<ClipCaptionsData?>>(clipCaptionsProvider(clip.id), (
      prev,
      next,
    ) {
      if (next.isLoading || !clip.hasMotionPlan) return;
      final after = next.value?.editSpec.overrides;
      if (after == null) return;
      final sig = jsonEncode(after.map((e) => e.toJson()).toList());
      final prevSig = _captionOverrideSig[clip.id];
      _captionOverrideSig[clip.id] = sig;
      // Cold start / data sama → jangan bake ganda.
      if (prevSig == null || prevSig == sig) return;
      _scheduleCaptionMotionRebake(clip, after);
    });
  }

  @override
  void initState() {
    super.initState();
    HardwareKeyboard.instance.addHandler(_onReviewKey);
  }

  /// Shortcut triage cepat di Review: ↑/↓ (atau K/J) pindah klip, Space play/pause, E buka Editor.
  bool _onReviewKey(KeyEvent e) {
    if (e is! KeyDownEvent) return false;
    if (!mounted || ModalRoute.of(context)?.isCurrent != true) return false;
    final ctx = FocusManager.instance.primaryFocus?.context;
    if (ctx != null &&
        (ctx.widget is EditableText ||
            ctx.findAncestorWidgetOfExactType<EditableText>() != null)) {
      return false;
    }
    if (HardwareKeyboard.instance.isControlPressed ||
        HardwareKeyboard.instance.isMetaPressed ||
        HardwareKeyboard.instance.isAltPressed) {
      return false;
    }
    if (_candidates.isEmpty) return false;
    final idx = _currentIndex.clamp(0, _candidates.length - 1);
    final cur = _resolveDisplayedClip(_candidates[idx]);
    if (e.logicalKey == LogicalKeyboardKey.arrowDown ||
        e.logicalKey == LogicalKeyboardKey.keyJ) {
      if (idx + 1 < _candidates.length) {
        _selectIndex(idx + 1);
        _setupVideoForClip(_candidates[idx + 1]);
      }
      return true;
    }
    if (e.logicalKey == LogicalKeyboardKey.arrowUp ||
        e.logicalKey == LogicalKeyboardKey.keyK) {
      if (idx > 0) {
        _selectIndex(idx - 1);
        _setupVideoForClip(_candidates[idx - 1]);
      }
      return true;
    }
    if (e.logicalKey == LogicalKeyboardKey.space) {
      _togglePlay(cur);
      return true;
    }
    if (e.logicalKey == LogicalKeyboardKey.keyE) {
      context.go('/editor?clipId=${cur.id}', extra: cur);
      return true;
    }
    return false;
  }

  @override
  void dispose() {
    HardwareKeyboard.instance.removeHandler(_onReviewKey);
    _captionMotionTimer?.cancel();
    _proxyRetryTimer?.cancel();
    unawaited(_editCtl.flushAll().whenComplete(_editCtl.dispose));
    _videoController?.dispose();
    _playbackMs.dispose();
    _pauseMotion.dispose();
    super.dispose();
  }

  /// Ubah path absolut di bawah `workspace/` → URL `/workspace/...`.
  String? _workspaceUrlFromAbs(String absPath, String mediaHost) {
    final norm = absPath.replaceAll('\\', '/');
    final idx = norm.toLowerCase().indexOf('/workspace/');
    if (idx >= 0) {
      return '$mediaHost${norm.substring(idx)}';
    }
    final rel = norm.replaceFirst(RegExp(r'^\./'), '');
    if (rel.startsWith('workspace/')) {
      return '$mediaHost/$rel';
    }
    return null;
  }

  void _scheduleProxyRetry(Clip clip) {
    if (_proxyRetryClipId != clip.id) {
      _proxyRetryClipId = clip.id;
      _proxyRetryAttempt = 0;
    }
    if (_proxyRetryAttempt >= 12) return; // ~60s @ 5s
    _proxyRetryTimer?.cancel();
    _proxyRetryTimer = Timer(const Duration(seconds: 5), () {
      if (!mounted) return;
      if (_loadedClipId != clip.id || !_hasPlayerError) return;
      _proxyRetryAttempt++;
      _setupVideoForClip(clip, forceReload: true);
    });
  }

  Future<void> _setupVideoForClip(Clip clip, {bool forceReload = false}) async {
    _boundsClip = clip;
    if (!forceReload && _loadedClipId == clip.id && _videoController != null) {
      return;
    }
    final gen = ++_videoSetupGen;
    _loadedClipId = clip.id;

    if (!mounted) return;
    setState(() {
      _isPlayerLoading = true;
      _hasPlayerError = false;
    });

    try {
      // Proxy penuh (bukan clip_cuts): boleh reuse controller antar-klip sumber sama.
      if (!forceReload &&
          !_videoIsClipNative &&
          _videoController != null &&
          _loadedSourceId == clip.sourceId &&
          _videoController!.value.isInitialized) {
        await _videoController!.pause();
        await _videoController!.seekTo(Duration(milliseconds: clip.startMs));
        if (!mounted || gen != _videoSetupGen) return;
        setState(() {
          _isPlaying = false;
          _isPlayerLoading = false;
        });
        _playbackMs.value = clip.startMs;
        return;
      }

      final oldController = _videoController;
      _videoController = null;
      if (oldController != null) {
        try {
          if (oldController.value.isInitialized &&
              oldController.value.isPlaying) {
            await oldController.pause();
          }
          await oldController.dispose();
        } catch (_) {}
      }
      if (!mounted || gen != _videoSetupGen) return;

      _loadedSourceId = clip.sourceId;
      final baseUrl = ref.read(dioProvider).options.baseUrl;
      final mediaHost = baseUrl.replaceAll(RegExp(r'/api/v1/?$'), '');
      final bust = kIsWeb
          ? '?v=${clip.id.hashCode.abs()}_${clip.motionSchemaVersion ?? 0}'
          : '';

      // Urutan: proxy lokal → proxy HTTP → clip_cuts → video sumber (downloads).
      final attempts =
          <({String label, File? file, String? url, bool clipNative})>[];

      if (!kIsWeb) {
        for (final path in [
          'workspace/proxies/${clip.sourceId}_preview.mp4',
          '../workspace/proxies/${clip.sourceId}_preview.mp4',
        ]) {
          attempts.add((
            label: 'local-proxy',
            file: File(path),
            url: null,
            clipNative: false,
          ));
        }
      }

      attempts.add((
        label: 'proxy',
        file: null,
        url: '$mediaHost/workspace/proxies/${clip.sourceId}_preview.mp4$bust',
        clipNative: false,
      ));

      // Prioritaskan file sumber penuh (downloads) sebelum clip_cuts agar preview di luar IN/OUT tetap jalan.
      final sources = ref.read(sourcesProvider).value ?? const <Source>[];
      Source? src;
      for (final s in sources) {
        if (s.id == clip.sourceId) {
          src = s;
          break;
        }
      }
      if (src != null && src.filePath.isNotEmpty) {
        if (!kIsWeb) {
          attempts.add((
            label: 'local-source',
            file: File(src.filePath),
            url: null,
            clipNative: false,
          ));
        }
        final srcUrl = _workspaceUrlFromAbs(src.filePath, mediaHost);
        if (srcUrl != null) {
          attempts.add((
            label: 'source',
            file: null,
            url: '$srcUrl$bust',
            clipNative: false,
          ));
        }
      }

      final cutRel = clip.clipCutUrl ??
          (clip.hasClipCut ? '/workspace/clip_cuts/${clip.id}.mp4' : null);
      if (!kIsWeb) {
        final localCut = clip.renderPath;
        if (localCut != null && localCut.isNotEmpty) {
          attempts.add((
            label: 'local-cut',
            file: File(localCut),
            url: null,
            clipNative: true,
          ));
        }
        // File lokal: aman di-skip bila tidak ada (existsSync).
        attempts.add((
          label: 'local-cut-rel',
          file: File('workspace/clip_cuts/${clip.id}.mp4'),
          url: null,
          clipNative: true,
        ));
        attempts.add((
          label: 'local-cut-rel-parent',
          file: File('../workspace/clip_cuts/${clip.id}.mp4'),
          url: null,
          clipNative: true,
        ));
      }
      // Network clip_cuts hanya bila API mengonfirmasi (hindari HTTP hang 404).
      if (cutRel != null) {
        attempts.add((
          label: 'clip-cut',
          file: null,
          url: cutRel.startsWith('http') ? cutRel : '$mediaHost$cutRel$bust',
          clipNative: true,
        ));
      }

      VideoPlayerController? newController;
      var usedClipNative = false;
      Object? lastError;

      for (final attempt in attempts) {
        if (!mounted || gen != _videoSetupGen) return;
        final file = attempt.file;
        if (file != null && !file.existsSync()) continue;
        final ctrl = file != null
            ? VideoPlayerController.file(file)
            : VideoPlayerController.networkUrl(Uri.parse(attempt.url!));
        try {
          await ctrl.initialize();
          if (!mounted || gen != _videoSetupGen) {
            try {
              await ctrl.dispose();
            } catch (_) {}
            return;
          }
          newController = ctrl;
          usedClipNative = attempt.clipNative;
          debugPrint('Live preview OK via ${attempt.label} for ${clip.id}');
          break;
        } catch (e) {
          lastError = e;
          if (ctrl.value.isInitialized) {
            try {
              await ctrl.dispose();
            } catch (_) {}
          } else {
            unawaited(ctrl.dispose().catchError((_) {}));
          }
          debugPrint('Live preview skip ${attempt.label}: $e');
        }
      }

      if (newController == null) {
        throw lastError ?? Exception('Tidak ada sumber video preview');
      }

      final seekMs = usedClipNative ? 0 : clip.startMs;
      await newController.seekTo(Duration(milliseconds: seekMs));
      await newController.setLooping(false);
      if (!mounted || gen != _videoSetupGen) {
        await newController.dispose();
        return;
      }

      newController.addListener(() {
        if (!mounted || _videoController != newController) return;
        final c = _boundsClip ?? clip;
        final pos = newController!.value.position;
        final start = Duration(
          milliseconds: _videoIsClipNative ? 0 : c.startMs,
        );
        final end = _videoIsClipNative
            ? Duration(milliseconds: c.durationMs)
            : Duration(milliseconds: c.endMs);

        if (pos >= end) {
          newController.seekTo(start);
        }

        if (newController.value.isPlaying != _isPlaying) {
          if (newController.value.isPlaying) _pauseMotion.value++;
          setState(() {
            _isPlaying = newController!.value.isPlaying;
          });
        }

        final displayMs = _videoIsClipNative
            ? c.startMs + pos.inMilliseconds
            : pos.inMilliseconds;
        if ((displayMs - _playbackMs.value).abs() > 15) {
          _playbackMs.value = displayMs;
        }
      });

      if (mounted && gen == _videoSetupGen) {
        setState(() {
          _videoController = newController;
          _videoIsClipNative = usedClipNative;
          _isPlayerLoading = false;
          _hasPlayerError = false;
          _isPlaying = false;
          _proxyRetryAttempt = 0;
        });
        _playbackMs.value = clip.startMs;
      }
    } catch (e) {
      debugPrint('Error loading clip video preview: $e');
      if (mounted && gen == _videoSetupGen) {
        setState(() {
          _isPlayerLoading = false;
          _hasPlayerError = true;
          _isPlaying = false;
          _videoIsClipNative = false;
        });
        _scheduleProxyRetry(clip);
      }
    }
  }

  void _togglePlay(Clip clip) {
    if (_videoController == null || !_videoController!.value.isInitialized) {
      setState(() => _isPlaying = !_isPlaying);
      return;
    }
    if (_videoController!.value.isPlaying) {
      _videoController!.pause();
      setState(() => _isPlaying = false);
    } else {
      final pos = _videoController!.value.position;
      final start = Duration(
        milliseconds: _videoIsClipNative ? 0 : clip.startMs,
      );
      final end = _videoIsClipNative
          ? Duration(milliseconds: clip.durationMs)
          : Duration(milliseconds: clip.endMs);
      if (pos < start || pos >= end) {
        _videoController!.seekTo(start).then((_) {
          _videoController!.play();
          setState(() => _isPlaying = true);
        });
      } else {
        _videoController!.play();
        setState(() => _isPlaying = true);
      }
    }
  }

  Future<void> _handleApprove(Clip currentClip, int totalClips) async {
    if (_decisionInFlightClipId == currentClip.id) return;
    setState(() => _decisionInFlightClipId = currentClip.id);
    final messenger = ScaffoldMessenger.of(context);
    try {
      await ref
          .read(apiClientProvider)
          .post<dynamic>('/clips/${currentClip.id}/approve');
      if (!mounted) return;
      ref.invalidate(clipsProvider(ref.read(activeSourceIdProvider)));
      ref.invalidate(allClipsProvider);
      ref.invalidate(scheduledClipsProvider);
      messenger.showSnackBar(
        SnackBar(
          backgroundColor: CfColors.surfaceRaised,
          content: Text(
            'Klip disetujui: ${currentClip.title ?? currentClip.hookHeadline ?? currentClip.id}',
            style: const TextStyle(color: CfColors.textPrimary),
          ),
          duration: const Duration(seconds: 3),
        ),
      );
      if (_currentIndex < totalClips - 1) _selectIndex(_currentIndex + 1);
    } catch (e) {
      if (!mounted) return;
      messenger.showSnackBar(
        SnackBar(
          backgroundColor: CfColors.error,
          content: Text(
            'Gagal menyetujui klip "${currentClip.title ?? currentClip.hookHeadline ?? currentClip.id}": '
            '${e.toString().replaceFirst(RegExp(r'^ApiException( \(\d+\))?: '), '')}',
          ),
          duration: const Duration(seconds: 4),
        ),
      );
    } finally {
      if (mounted && _decisionInFlightClipId == currentClip.id) {
        setState(() => _decisionInFlightClipId = null);
      }
    }
  }

  int _sourceDurationMsFor(Clip clip) {
    final sources = ref.read(sourcesProvider).value ?? const <Source>[];
    for (final s in sources) {
      if (s.id == clip.sourceId && s.durationSec != null && s.durationSec! > 0) {
        return (s.durationSec! * 1000).round();
      }
    }
    final c = _videoController;
    if (c != null && c.value.isInitialized && !_videoIsClipNative) {
      return c.value.duration.inMilliseconds;
    }
    return 0;
  }

  Map<String, dynamic>? _shiftMotionBeatsForTrim(
    Map<String, dynamic>? motionSpec,
    int oldStartMs,
    int newStartMs,
    int newEndMs,
  ) {
    if (motionSpec == null || oldStartMs == newStartMs) return motionSpec;
    final delta = oldStartMs - newStartMs;
    final newDur = (newEndMs - newStartMs).clamp(1000, 1 << 30);
    final next = Map<String, dynamic>.from(motionSpec);
    final rawBeats = next['beats'];
    if (rawBeats is List) {
      final shifted = <Map<String, dynamic>>[];
      for (final b in rawBeats) {
        if (b is! Map) continue;
        final m = Map<String, dynamic>.from(b);
        final bs = (m['start_ms'] as num?)?.toInt();
        final be = (m['end_ms'] as num?)?.toInt();
        if (bs != null && be != null) {
          final ns = (bs + delta).clamp(0, newDur);
          final ne = (be + delta).clamp(0, newDur);
          if (ne > ns) {
            m['start_ms'] = ns;
            m['end_ms'] = ne;
            shifted.add(m);
          }
        } else {
          shifted.add(m);
        }
      }
      next['beats'] = shifted;
    }
    return next;
  }

  Future<void> _handleTrim(Clip clip, {int? startMs, int? endMs}) async {
    final newStart = startMs ?? clip.startMs;
    final newEnd = endMs ?? clip.endMs;
    if (newEnd <= newStart || newEnd - newStart < 1000) return;
    if (_isTrimming) {
      _queuedTrim = (
        clip: _trimOverrides[clip.id] ?? clip,
        startMs: newStart,
        endMs: newEnd,
      );
      return;
    }
    final reqSeq = (_trimSeqByClip[clip.id] ?? 0) + 1;
    _trimSeqByClip[clip.id] = reqSeq;
    setState(() => _isTrimming = true);
    var queuedDispatched = false;
    try {
      // Flush edit pending sebelum trim agar batas tidak memakai edit_rev usang.
      await _editCtl.flushNow();
      final trim = await trimClipBoundaries(
        ref,
        clip.id,
        startMs: newStart,
        endMs: newEnd,
      );
      if (!mounted) return;
      if (_trimSeqByClip[clip.id] != reqSeq) return;
      if (trim.ok) {
        final baseClip = _trimOverrides[clip.id] ?? clip;
        final shiftedMotion = _shiftMotionBeatsForTrim(
          baseClip.motionSpec,
          baseClip.startMs,
          newStart,
          newEnd,
        );
        final updated = baseClip.copyWith(
          startMs: newStart,
          endMs: newEnd,
          durationMs: newEnd - newStart,
          motionSpec: shiftedMotion,
          editRev: trim.editRev ?? baseClip.editRev,
          motionRev: trim.motionRev ?? baseClip.motionRev,
        );
        _boundsClip = updated;
        _seedEditConfirmed(updated);
        setState(() {
          _trimOverrides[clip.id] = updated;
          if (updated.hasMotionPlan) _motionStale.add(clip.id);
        });
        _playbackMs.value = newStart;
        ref.invalidate(clipsProvider(ref.read(activeSourceIdProvider)));
        ref.invalidate(allClipsProvider);
        ref.invalidate(motionTextLayoutProvider(clip.id));
        ref.invalidate(clipCaptionsProvider(clip.id));
        _setupVideoForClip(updated);
        if (updated.hasMotionPlan) {
          unawaited(_renderMotionPreview(updated, force: true));
        }
      } else if (_queuedTrim == null) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: const Text('Gagal menyimpan perubahan durasi trim klip.'),
            backgroundColor: CfColors.error,
            action: SnackBarAction(
              label: 'Rincian',
              textColor: Colors.white,
              onPressed: () {
                showTaskFailureDialog(
                  context,
                  report: TaskFailureReport.fromException(
                    whatFailed: 'Gagal Menyimpan Trim Klip',
                    clipLabel: clip.title ?? clip.id,
                    stage: 'Trim Batas Klip',
                    error:
                        'Konflik revisi atau server gagal memperbarui rentang klip.',
                  ),
                );
              },
            ),
          ),
        );
      }
    } finally {
      final next = _queuedTrim;
      _queuedTrim = null;
      if (mounted) {
        setState(() => _isTrimming = false);
        if (next != null) {
          queuedDispatched = true;
          unawaited(
            _handleTrim(next.clip, startMs: next.startMs, endMs: next.endMs),
          );
        }
      }
      if (!mounted && !queuedDispatched) {
        // Nothing else to flush locally; _editCtl handles persistence in dispose.
      }
    }
  }

  Future<void> _handleTimelineSpecPatch(
    Clip clip,
    Map<String, dynamic> patch, {
    int debounceMs = 250,
  }) async {
    // Hanya kirim kunci patch — JSONB || di server menggabungkan tanpa
    // menimpa captions.overrides dari salinan lokal yang usang.
    // hook_headline = kolom klip, bukan isi edit_spec.
    final safePatch = Map<String, dynamic>.from(patch)
      ..remove('captions')
      ..remove('hook_headline');
    final mergedSpec = <String, dynamic>{...?clip.editSpec, ...safePatch};
    // Pertahankan captions dari server bila salinan lokal tidak punya overrides terbaru.
    final serverCaps = clip.editSpec?['captions'];
    if (serverCaps is Map<String, dynamic>) {
      mergedSpec['captions'] = Map<String, dynamic>.from(serverCaps);
    }
    final capsFromProvider = ref
        .read(clipCaptionsProvider(clip.id))
        .value
        ?.editSpec;
    if (capsFromProvider != null) {
      final caps = Map<String, dynamic>.from(
        (mergedSpec['captions'] as Map<String, dynamic>?) ?? {},
      );
      caps['overrides'] = capsFromProvider.overrides
          .map((o) => o.toJson())
          .toList();
      mergedSpec['captions'] = caps;
    }
    final newHook = patch['hook_headline'] as String? ?? clip.hookHeadline;
    final updated = clip.copyWith(hookHeadline: newHook, editSpec: mergedSpec);
    if (_editCtl.confirmedOf(clip.id) == null) {
      _seedEditConfirmed(clip);
    }
    setState(() {
      _localClipOverrides.remove(clip.id);
      _trimOverrides[clip.id] = updated;
    });
    // Salurkan via ClipEditController: terurut per clipId, coalesce drag, auto-retry 409 edit_rev.
    _editCtl.enqueue(
      clip.id,
      {
        if (patch.containsKey('hook_headline') && newHook != null)
          'hook_headline': newHook,
        if (safePatch.isNotEmpty) 'edit_spec': safePatch,
      },
      invalidate: false,
      debounceMs: debounceMs,
    );
  }

  /// Angle/Grid di timeline Review → `edit_spec.reframe`.
  void _handleAnglesChanged(
    Clip clip,
    List<ClipAngle> angles, {
    required bool live,
    List<(int, int)> suppressSplitRanges = const [],
  }) {
    final patch = <String, dynamic>{'reframe': ClipAngle.toEditSpec(angles)};
    final merged = <String, dynamic>{...?clip.editSpec, ...patch};
    final updated = clip.copyWith(editSpec: merged);
    if (_editCtl.confirmedOf(clip.id) == null) {
      _seedEditConfirmed(clip);
    }
    setState(() {
      _localClipOverrides.remove(clip.id);
      _trimOverrides[clip.id] = updated;
    });
    if (live) {
      return;
    }
    // Langsung salurkan ke _editCtl (debounce 180ms) agar flushNow/dispose ikut menyimpan edit angle terakhir.
    unawaited(_handleTimelineSpecPatch(updated, patch, debounceMs: 180));
    // suppressSplitRanges dipakai di Editor untuk buang Grid AI; di Review
    // cukup simpan reframe — outline AI hilang bila angle split menutupinya.
    if (suppressSplitRanges.isNotEmpty) {
      // no-op: marker AI tetap bisa di-seed ulang via drag di timeline
    }
  }

  Future<void> _handleAngleTap(Clip clip, ClipAngle angle) async {
    _seekAbsolute(clip, angle.startMs);
    final current = ClipAngle.fromEditSpec(
      _resolveDisplayedClip(clip).editSpec,
    );
    final merged = ClipAngle.mergeSplitMoments(
      current,
      clip.motionSpec,
      clip.startMs,
    );
    final known = merged.any((a) => a.id == angle.id);
    var list = known ? merged : [...merged, angle];
    var target = list.firstWhere((a) => a.id == angle.id, orElse: () => angle);
    if (!known) {
      _handleAnglesChanged(clip, list, live: false);
    }

    final result = await showDialog<ClipAngle>(
      context: context,
      builder: (ctx) => _ReviewAngleDialog(angle: target),
    );
    if (result == null || !mounted) return;
    final next = [for (final a in list) a.id == result.id ? result : a];
    _handleAnglesChanged(clip, next, live: false);
  }

  /// Setelah filter "Suara gamer saja": Live ikut drop_word_idxs, bake ulang Motion/export.
  void _handleGamingTranscriptApplied(
    Clip clip,
    Map<String, dynamic> editSpec,
  ) {
    final updated = clip.copyWith(editSpec: editSpec);
    setState(() {
      _trimOverrides[clip.id] = updated;
      if (clip.hasMotionPlan) _motionStale.add(clip.id);
    });
    if (clip.hasMotionPlan) {
      unawaited(_renderMotionPreview(updated));
    }
  }

  Future<void> _handleReject(Clip currentClip, int totalClips) async {
    if (_decisionInFlightClipId == currentClip.id) return;
    setState(() => _decisionInFlightClipId = currentClip.id);
    final messenger = ScaffoldMessenger.of(context);
    try {
      await ref
          .read(apiClientProvider)
          .post<dynamic>('/clips/${currentClip.id}/reject');
      if (!mounted) return;
      ref.invalidate(clipsProvider(ref.read(activeSourceIdProvider)));
      ref.invalidate(allClipsProvider);
      ref.invalidate(scheduledClipsProvider);
      messenger.showSnackBar(
        const SnackBar(
          backgroundColor: CfColors.surfaceRaised,
          content: Text(
            'Klip ditolak',
            style: TextStyle(color: CfColors.textSecondary),
          ),
          duration: Duration(seconds: 3),
        ),
      );
      if (_currentIndex < totalClips - 1) _selectIndex(_currentIndex + 1);
    } catch (e) {
      if (!mounted) return;
      messenger.showSnackBar(
        SnackBar(
          backgroundColor: CfColors.error,
          content: Text(
            'Gagal menolak klip "${currentClip.title ?? currentClip.hookHeadline ?? currentClip.id}": '
            '${e.toString().replaceFirst(RegExp(r'^ApiException( \(\d+\))?: '), '')}',
          ),
          duration: const Duration(seconds: 4),
        ),
      );
    } finally {
      if (mounted && _decisionInFlightClipId == currentClip.id) {
        setState(() => _decisionInFlightClipId = null);
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final activeId = ref.watch(activeSourceIdProvider);
    final sourcesAsync = ref.watch(sourcesProvider);
    final sources = sourcesAsync.value ?? [];

    if (_showProjectsOverview || (activeId == null && sources.isNotEmpty)) {
      final allClips = ref.watch(allClipsProvider).value ?? [];
      return _buildProjectsOverviewScaffold(
        context,
        sources: sources,
        allClips: allClips,
      );
    }

    final clipsAsync = ref.watch(clipsProvider(activeId));

    return clipsAsync.when(
      skipLoadingOnReload: true,
      skipLoadingOnRefresh: true,
      loading: () => const Scaffold(
        backgroundColor: CfColors.bg,
        body: Center(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              CircularProgressIndicator(color: CfColors.brand),
              SizedBox(height: CfSpace.s4),
              Text(
                'Memuat kandidat klip nyata dari database ClipForge...',
                style: TextStyle(color: CfColors.textSecondary, fontSize: 13),
              ),
            ],
          ),
        ),
      ),
      error: (err, stack) => _buildErrorScaffold(
        context,
        err.toString(),
        sources: sources,
        activeId: activeId,
      ),
      data: (realClips) {
        if (realClips.isEmpty) {
          return _buildEmptyStateScaffold(
            context,
            sources: sources,
            activeId: activeId,
          );
        }
        return _buildScaffold(
          context,
          realClips,
          sources: sources,
          activeId: activeId,
        );
      },
    );
  }

  Widget _buildErrorScaffold(
    BuildContext context,
    String errorMsg, {
    required List<Source> sources,
    required String? activeId,
  }) {
    return Scaffold(
      backgroundColor: CfColors.bg,
      appBar: AppBar(
        backgroundColor: CfColors.bg,
        elevation: 0,
        leading: IconButton(
          icon: const Icon(
            LucideIcons.chevronLeft,
            color: CfColors.textPrimary,
          ),
          tooltip: 'Kembali ke Daftar Proyek',
          onPressed: () {
            setState(() {
              _showProjectsOverview = true;
            });
          },
        ),
        title: const Text(
          'Layar Review',
          style: TextStyle(
            color: CfColors.textPrimary,
            fontSize: 16,
            fontWeight: FontWeight.w600,
          ),
        ),
      ),
      body: Center(
        child: Padding(
          padding: const EdgeInsets.all(CfSpace.s6),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              const Icon(
                LucideIcons.wifiOff,
                size: 48,
                color: CfColors.warning,
              ),
              const SizedBox(height: CfSpace.s4),
              const Text(
                'Gagal Menghubungkan ke Database',
                style: TextStyle(
                  color: CfColors.textPrimary,
                  fontSize: 16,
                  fontWeight: FontWeight.w600,
                ),
              ),
              const SizedBox(height: CfSpace.s2),
              Text(
                'Tidak dapat mengambil kandidat klip: $errorMsg.\nPastikan backend ClipForge menyala di port 3000.',
                textAlign: TextAlign.center,
                style: const TextStyle(
                  color: CfColors.textSecondary,
                  fontSize: 13,
                ),
              ),
              const SizedBox(height: CfSpace.s5),
              ElevatedButton.icon(
                style: ElevatedButton.styleFrom(
                  backgroundColor: CfColors.brand,
                  foregroundColor: Colors.black,
                  padding: const EdgeInsets.symmetric(
                    horizontal: CfSpace.s4,
                    vertical: CfSpace.s3,
                  ),
                ),
                icon: const Icon(LucideIcons.refreshCw, size: 16),
                label: const Text(
                  'Coba Lagi',
                  style: TextStyle(fontWeight: FontWeight.bold),
                ),
                onPressed: () {
                  ref.invalidate(sourcesProvider);
                  ref.invalidate(clipsProvider(activeId));
                  ref.invalidate(allClipsProvider);
                },
              ),
            ],
          ),
        ),
      ),
    );
  }

  Widget _buildEmptyStateScaffold(
    BuildContext context, {
    required List<Source> sources,
    required String? activeId,
    String? errorMessage,
  }) {
    Future<void> handleRefresh() async {
      ref.invalidate(sourcesProvider);
      ref.invalidate(clipsProvider(activeId));
      ref.invalidate(allClipsProvider);
    }

    final activeSource = sources.where((s) => s.id == activeId).firstOrNull;

    return Scaffold(
      backgroundColor: CfColors.bg,
      appBar: AppBar(
        backgroundColor: CfColors.bg,
        elevation: 0,
        leading: IconButton(
          icon: const Icon(
            LucideIcons.chevronLeft,
            color: CfColors.textPrimary,
          ),
          tooltip: 'Kembali',
          onPressed: () => context.go('/'),
        ),
        title: const Text(
          'Layar Review',
          style: TextStyle(
            color: CfColors.textPrimary,
            fontSize: 16,
            fontWeight: FontWeight.w600,
          ),
        ),
        actions: [
          IconButton(
            icon: const Icon(
              LucideIcons.layoutGrid,
              color: CfColors.brand,
              size: 20,
            ),
            tooltip: 'Lihat Semua Proyek / Batch Klip',
            onPressed: () {
              setState(() {
                _showProjectsOverview = true;
              });
            },
          ),
          if (sources.isNotEmpty)
            PopupMenuButton<String>(
              icon: const Icon(
                LucideIcons.film,
                color: CfColors.textSecondary,
                size: 20,
              ),
              tooltip: 'Pilih Video Sumber',
              onSelected: (id) {
                ref.read(activeSourceIdProvider.notifier).setSourceId(id);
                ref.read(selectedClipIdProvider.notifier).select(null);
                setState(() => _currentIndex = 0);
              },
              itemBuilder: (ctx) => sources.map((s) {
                final isSelected =
                    s.id == activeId ||
                    (activeId == null && s == sources.first);
                return PopupMenuItem(
                  value: s.id,
                  child: Row(
                    children: [
                      Icon(
                        isSelected
                            ? LucideIcons.checkCircle2
                            : LucideIcons.video,
                        size: 16,
                        color: isSelected
                            ? CfColors.brand
                            : CfColors.textSecondary,
                      ),
                      const SizedBox(width: 8),
                      Expanded(
                        child: Text(
                          '${s.fileName} (${s.status.name})',
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            color: isSelected
                                ? CfColors.brand
                                : CfColors.textPrimary,
                            fontSize: 13,
                          ),
                        ),
                      ),
                    ],
                  ),
                );
              }).toList(),
            ),
          IconButton(
            icon: const Icon(
              LucideIcons.refreshCw,
              color: CfColors.brand,
              size: 19,
            ),
            tooltip: 'Segarkan',
            onPressed: handleRefresh,
          ),
        ],
      ),
      body: SafeArea(
        child: Center(
          child: Padding(
            padding: const EdgeInsets.all(CfSpace.s6),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                Container(
                  padding: const EdgeInsets.all(CfSpace.s5),
                  decoration: BoxDecoration(
                    color: CfColors.surface,
                    shape: BoxShape.circle,
                    border: Border.all(color: CfColors.border),
                  ),
                  child: const Icon(
                    LucideIcons.scissors,
                    size: 40,
                    color: CfColors.brand,
                  ),
                ),
                const SizedBox(height: CfSpace.s4),
                Text(
                  errorMessage ??
                      (activeSource != null
                          ? 'Belum Ada Klip untuk "${activeSource.fileName}"'
                          : 'Belum Ada Klip di Database'),
                  textAlign: TextAlign.center,
                  style: const TextStyle(
                    color: CfColors.textPrimary,
                    fontSize: 16,
                    fontWeight: FontWeight.w600,
                  ),
                ),
                const SizedBox(height: CfSpace.s2),
                Text(
                  activeSource != null &&
                          activeSource.status.name == 'analyzing'
                      ? 'Video ini sedang diproses oleh AI di server backend. Silakan tunggu atau tekan tombol Segarkan.'
                      : 'Proses video Anda di Layar Studio untuk menghasilkan klip Shorts otomatis dengan AI.',
                  textAlign: TextAlign.center,
                  style: const TextStyle(
                    color: CfColors.textSecondary,
                    fontSize: 13,
                  ),
                ),
                const SizedBox(height: CfSpace.s5),
                Wrap(
                  alignment: WrapAlignment.center,
                  spacing: CfSpace.s3,
                  runSpacing: CfSpace.s3,
                  children: [
                    ElevatedButton.icon(
                      style: ElevatedButton.styleFrom(
                        backgroundColor: CfColors.brand,
                        foregroundColor: Colors.black,
                        padding: const EdgeInsets.symmetric(
                          horizontal: CfSpace.s4,
                          vertical: CfSpace.s3,
                        ),
                      ),
                      icon: const Icon(LucideIcons.sparkles, size: 18),
                      label: const Text(
                        'Buka Studio',
                        style: TextStyle(fontWeight: FontWeight.bold),
                      ),
                      onPressed: () => context.go('/studio'),
                    ),
                    OutlinedButton.icon(
                      style: OutlinedButton.styleFrom(
                        foregroundColor: CfColors.textPrimary,
                        side: const BorderSide(color: CfColors.border),
                        padding: const EdgeInsets.symmetric(
                          horizontal: CfSpace.s4,
                          vertical: CfSpace.s3,
                        ),
                      ),
                      icon: const Icon(LucideIcons.refreshCw, size: 16),
                      label: const Text('Segarkan'),
                      onPressed: handleRefresh,
                    ),
                  ],
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildScaffold(
    BuildContext context,
    List<Clip> candidates, {
    required List<Source> sources,
    required String? activeId,
  }) {
    _candidates = candidates;
    final wantedId = ref.watch(selectedClipIdProvider);
    final wantedIdx = wantedId == null
        ? -1
        : candidates.indexWhere((c) => c.id == wantedId);
    if (wantedIdx >= 0) {
      _currentIndex = wantedIdx;
    } else {
      if (_currentIndex >= candidates.length) _currentIndex = 0;
      final id = candidates[_currentIndex].id;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) ref.read(selectedClipIdProvider.notifier).select(id);
      });
    }
    final rawClip = candidates[_currentIndex];
    var clip = _resolveDisplayedClip(rawClip);

    if (clip.hasMotionPlan && !_motionChecked.contains(clip.id)) {
      final c = clip;
      _motionChecked.add(c.id);
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) _checkMotionPreview(c);
      });
    }
    _listenCaptionEdits(clip);
    final stage = _buildPreviewStage(clip);
    final transport = _buildTransport(clip, candidates.length);

    Future<void> handleRefresh() async {
      _motionChecked.clear();
      ref.invalidate(sourcesProvider);
      ref.invalidate(clipsProvider(activeId));
      ref.invalidate(allClipsProvider);
      try {
        await ref.read(clipsProvider(activeId).future);
      } catch (_) {}
    }

    final activeSource = sources
        .where(
          (s) => s.id == (clip.sourceId.isNotEmpty ? clip.sourceId : activeId),
        )
        .firstOrNull;

    if (_loadedClipId != clip.id) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) {
          _setupVideoForClip(clip);
        }
      });
    }

    return Scaffold(
      backgroundColor: CfColors.bg,
      appBar: AppBar(
        backgroundColor: CfColors.bg,
        elevation: 0,
        leading: IconButton(
          icon: const Icon(
            LucideIcons.chevronLeft,
            color: CfColors.textPrimary,
          ),
          tooltip: 'Kembali',
          onPressed: () => context.go('/'),
        ),
        title: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(
              'Klip ${_currentIndex + 1} dari ${candidates.length}',
              style: const TextStyle(
                color: CfColors.textPrimary,
                fontSize: 15,
                fontWeight: FontWeight.w600,
              ),
            ),
            Text(
              activeId == null
                  ? 'Semua Sumber · ${activeSource?.fileName ?? "Multi-Video"}'
                  : (activeSource?.fileName ??
                        'Sumber: ${clip.sourceId.length > 8 ? clip.sourceId.substring(0, 8) : clip.sourceId}'),
              style: const TextStyle(
                color: CfColors.brand,
                fontSize: 11,
                fontWeight: FontWeight.w500,
              ),
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
            ),
          ],
        ),
        actions: [
          if (sources.isNotEmpty)
            PopupMenuButton<String?>(
              icon: const Icon(
                LucideIcons.film,
                color: CfColors.textSecondary,
                size: 20,
              ),
              tooltip: 'Pilih Video Sumber',
              onSelected: (id) {
                ref.read(activeSourceIdProvider.notifier).setSourceId(id);
                ref.read(selectedClipIdProvider.notifier).select(null);
                setState(() => _currentIndex = 0);
              },
              itemBuilder: (ctx) => [
                PopupMenuItem<String?>(
                  value: null,
                  child: Row(
                    children: [
                      Icon(
                        activeId == null
                            ? LucideIcons.checkCircle2
                            : LucideIcons.layers,
                        size: 16,
                        color: activeId == null
                            ? CfColors.brand
                            : CfColors.textSecondary,
                      ),
                      const SizedBox(width: 8),
                      Text(
                        'Semua Video (${candidates.length} Klip)',
                        style: TextStyle(
                          color: activeId == null
                              ? CfColors.brand
                              : CfColors.textPrimary,
                          fontSize: 13,
                          fontWeight: activeId == null
                              ? FontWeight.bold
                              : FontWeight.normal,
                        ),
                      ),
                    ],
                  ),
                ),
                ...sources.map((s) {
                  final isSelected = s.id == activeId;
                  return PopupMenuItem<String?>(
                    value: s.id,
                    child: Row(
                      children: [
                        Icon(
                          isSelected
                              ? LucideIcons.checkCircle2
                              : LucideIcons.video,
                          size: 16,
                          color: isSelected
                              ? CfColors.brand
                              : CfColors.textSecondary,
                        ),
                        const SizedBox(width: 8),
                        Expanded(
                          child: Text(
                            '${s.fileName} (${s.status.name})',
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: TextStyle(
                              color: isSelected
                                  ? CfColors.brand
                                  : CfColors.textPrimary,
                              fontSize: 13,
                              fontWeight: isSelected
                                  ? FontWeight.bold
                                  : FontWeight.normal,
                            ),
                          ),
                        ),
                      ],
                    ),
                  );
                }),
              ],
            ),
          IconButton(
            icon: const Icon(
              LucideIcons.refreshCw,
              color: CfColors.brand,
              size: 19,
            ),
            tooltip: 'Segarkan Klip',
            onPressed: handleRefresh,
          ),
          IconButton(
            icon: const Icon(
              LucideIcons.rotateCcw,
              color: CfColors.textSecondary,
              size: 19,
            ),
            tooltip: 'Reset klip ke asli',
            onPressed: () => _confirmAndResetClip(clip),
          ),
          IconButton(
            icon: const Icon(
              LucideIcons.edit3,
              color: CfColors.textSecondary,
              size: 20,
            ),
            tooltip: 'Buka di Editor',
            onPressed: () => _openEditor(clip),
          ),
        ],
      ),
      body: SafeArea(
        child: AdaptiveLayout(
          compact: (ctx) => _ReviewCompactView(
            clip: clip,
            candidates: candidates,
            videoController: _videoController,
            playback: _playbackMs,
            stage: stage,
            transport: transport,
            sourceDurationMs: _sourceDurationMsFor(clip),
            isTrimming: _isTrimming,
            onRefresh: handleRefresh,
            onApprove: () => _handleApprove(clip, candidates.length),
            onReject: () => _handleReject(clip, candidates.length),
            onTrim: (s, e) => _handleTrim(clip, startMs: s, endMs: e),
            onSeek: (value) => _seekAbsolute(clip, value),
            onEditSpecChanged: (patch) => _handleTimelineSpecPatch(clip, patch),
            onAngleTap: (a) => _handleAngleTap(clip, a),
            onAnglesChanged:
                (angles, {required live, suppressSplitRanges = const []}) =>
                    _handleAnglesChanged(
                      clip,
                      angles,
                      live: live,
                      suppressSplitRanges: suppressSplitRanges,
                    ),
            onMotionPlanUpdated: (plan, previewPath) =>
                _handleMotionPlanUpdated(clip.id, plan, previewPath),
            onGamingTranscriptApplied: (spec) =>
                _handleGamingTranscriptApplied(clip, spec),
            onApplyStyleToAll: _applyMotionStyleToAll,
            isBatchMotion: _isBatchMotion,
            batchMotionDone: _batchMotionDone,
            batchMotionTotal: _batchMotionTotal,
          ),
          expanded: (ctx) => _ReviewDesktopView(
            clip: clip,
            candidates: candidates,
            selectedIndex: _currentIndex,
            videoController: _videoController,
            playback: _playbackMs,
            stage: stage,
            transport: transport,
            sourceDurationMs: _sourceDurationMsFor(clip),
            isTrimming: _isTrimming,
            onSelectCandidate: (i) {
              _selectIndex(i);
              _setupVideoForClip(candidates[i]);
            },
            onTrim: (s, e) => _handleTrim(clip, startMs: s, endMs: e),
            onSeek: (value) => _seekAbsolute(clip, value),
            onEditSpecChanged: (patch) => _handleTimelineSpecPatch(clip, patch),
            onAngleTap: (a) => _handleAngleTap(clip, a),
            onAnglesChanged:
                (angles, {required live, suppressSplitRanges = const []}) =>
                    _handleAnglesChanged(
                      clip,
                      angles,
                      live: live,
                      suppressSplitRanges: suppressSplitRanges,
                    ),
            onMotionPlanUpdated: (plan, previewPath) =>
                _handleMotionPlanUpdated(clip.id, plan, previewPath),
            onGamingTranscriptApplied: (spec) =>
                _handleGamingTranscriptApplied(clip, spec),
            onApplyStyleToAll: _applyMotionStyleToAll,
            isBatchMotion: _isBatchMotion,
            batchMotionDone: _batchMotionDone,
            batchMotionTotal: _batchMotionTotal,
          ),
        ),
      ),
    );
  }

  void _openEditor(Clip clip) {
    _videoController?.pause();
    _pauseMotion.value++;
    var open = _localClipOverrides[clip.id] ?? clip;
    final motionOverride = _motionPlanOverrides[clip.id];
    if (motionOverride != null) {
      open = open.copyWith(motionSpec: motionOverride);
    }
    ref.read(selectedClipIdProvider.notifier).select(open.id);
    context.go('/editor?clipId=${open.id}', extra: open);
  }

  /// Reset satu klip ke kondisi asli (hapus motion + edit_spec; rentang start/end tetap).
  Future<void> _confirmAndResetClip(Clip clip) async {
    _videoController?.pause();
    final ok = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        backgroundColor: CfColors.surface,
        shape: RoundedRectangleBorder(
          borderRadius: CfRadius.bLg,
          side: const BorderSide(color: CfColors.border),
        ),
        title: const Row(
          children: [
            Icon(LucideIcons.rotateCcw, color: CfColors.warning, size: 20),
            SizedBox(width: 8),
            Expanded(
              child: Text(
                'Reset klip ke asli?',
                style: TextStyle(
                  color: CfColors.textPrimary,
                  fontSize: 16,
                  fontWeight: FontWeight.w600,
                ),
              ),
            ),
          ],
        ),
        content: const Text(
          'Semua edit pada klip ini akan dihapus: motion plan, caption override, '
          'media overlay, audio/SFX, dan transform. Rentang start/end klip tetap. '
          'Tindakan ini tidak bisa dibatalkan.',
          style: TextStyle(
            color: CfColors.textSecondary,
            fontSize: 13,
            height: 1.4,
          ),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(ctx).pop(false),
            child: const Text(
              'Batal',
              style: TextStyle(color: CfColors.textSecondary),
            ),
          ),
          FilledButton(
            style: FilledButton.styleFrom(
              backgroundColor: CfColors.warning,
              foregroundColor: Colors.black,
            ),
            onPressed: () => Navigator.of(ctx).pop(true),
            child: const Text('Reset'),
          ),
        ],
      ),
    );
    if (ok != true || !mounted) return;

    final success = await resetClipToOriginal(ref, clip.id);
    if (!mounted) return;
    if (!success) {
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(
          backgroundColor: CfColors.surfaceRaised,
          content: Text(
            'Reset klip gagal. Cek backend lalu coba lagi.',
            style: TextStyle(color: CfColors.textPrimary),
          ),
        ),
      );
      return;
    }

    final cleared = clip.clearedToOriginal();
    setState(() {
      _previewVersion++;
      _motionPlanOverrides.remove(clip.id);
      _motionPreviewUrls.remove(clip.id);
      _motionChecked.remove(clip.id);
      _motionStale.remove(clip.id);
      _motionRendering.remove(clip.id);
      _motionRenderQueued.remove(clip.id);
      _trimOverrides.remove(clip.id);
      _localClipOverrides[clip.id] = cleared;
    });

    final activeId = ref.read(activeSourceIdProvider);
    if (activeId != null) {
      ref.invalidate(clipsProvider(activeId));
    }
    ref.invalidate(clipsProvider(null));
    await _setupVideoForClip(cleared, forceReload: true);
    if (!mounted) return;
    ScaffoldMessenger.of(context).showSnackBar(
      const SnackBar(
        backgroundColor: CfColors.surfaceRaised,
        content: Text(
          'Klip direset ke kondisi asli.',
          style: TextStyle(color: CfColors.textPrimary),
        ),
      ),
    );
  }

  /// Dua pratinjau berdampingan: Live Edit (proxy + overlay live) dan Preview Motion (hasil render).
  Widget _buildPreviewStage(Clip clip) {
    final motionUrl = _motionPreviewUrls[clip.id];
    final stale = _motionStale.contains(clip.id);
    final rendering = _motionRendering.contains(clip.id);

    final live = RepaintBoundary(
      child: FittedBox(
        fit: BoxFit.contain,
        child: SizedBox(
          width: 460 * 9 / 16,
          height: 460,
          child: ValueListenableBuilder<int>(
            valueListenable: _playbackMs,
            builder: (context, ms, _) => _VideoPreviewBox(
              clip: clip,
              isPlaying: _isPlaying,
              videoController: _videoController,
              isLoading: _isPlayerLoading,
              hasError: _hasPlayerError,
              currentPlaybackMs: ms,
              onPlayToggle: () => _togglePlay(clip),
              onRetryVideo: () => _setupVideoForClip(clip, forceReload: true),
              durationLabel: clip.durationLabel,
            ),
          ),
        ),
      ),
    );

    final Widget motion;
    if (motionUrl != null) {
      motion = MotionPreviewPlayer(
        key: ValueKey(motionUrl),
        url: motionUrl,
        maxHeight: double.infinity,
        onPlayStarted: () => _videoController?.pause(),
        pauseSignal: _pauseMotion,
        onFullscreen: () {
          _pauseMotion.value++;
          showMotionPreviewDialog(context, motionUrl);
        },
      );
    } else {
      motion = _MotionStagePlaceholder(
        hasPlan: clip.hasMotionPlan,
        checking: clip.hasMotionPlan && !_motionChecked.contains(clip.id),
        rendering: rendering,
        onRender: () => _renderMotionPreview(clip),
      );
    }

    return _ReviewPreviewStage(
      live: live,
      motion: motion,
      liveBadge: _isPlaying ? 'PLAY' : null,
      motionTrailing: [
        if (stale)
          const Tooltip(
            message: 'Motion plan sudah berubah sejak preview ini dirender.',
            child: _StageTag('Versi lama', Color(0xFFF59E0B)),
          ),
        if (clip.hasMotionPlan && (motionUrl != null || stale))
          _StageIconButton(
            icon: rendering ? null : LucideIcons.refreshCw,
            tooltip: 'Render ulang preview motion',
            onPressed: rendering ? null : () => _renderMotionPreview(clip),
          ),
      ],
    );
  }

  Widget _buildTransport(Clip clip, int total) {
    return ValueListenableBuilder<int>(
      valueListenable: _playbackMs,
      builder: (context, ms, _) => _ReviewTransportBar(
        clip: clip,
        index: _currentIndex,
        total: total,
        isPlaying: _isPlaying,
        currentMs: ms,
        onPlayToggle: () => _togglePlay(clip),
        onReplay: () => _replay(clip),
        onPrev: _currentIndex > 0
            ? () => _selectIndex(_currentIndex - 1)
            : null,
        onNext: _currentIndex < total - 1
            ? () => _selectIndex(_currentIndex + 1)
            : null,
        onReject: () => _handleReject(clip, total),
        onApprove: () => _handleApprove(clip, total),
        onReset: () => _confirmAndResetClip(clip),
        onOpenEditor: () => _openEditor(clip),
      ),
    );
  }

  Widget _buildProjectsOverviewScaffold(
    BuildContext context, {
    required List<Source> sources,
    required List<Clip> allClips,
  }) {
    final Map<String, List<Clip>> clipsBySource = {};
    for (final c in allClips) {
      clipsBySource.putIfAbsent(c.sourceId, () => []).add(c);
    }

    Future<void> handleRefresh() async {
      ref.invalidate(sourcesProvider);
      ref.invalidate(allClipsProvider);
      final activeId = ref.read(activeSourceIdProvider);
      if (activeId != null) {
        ref.invalidate(clipsProvider(activeId));
      }
    }

    return Scaffold(
      backgroundColor: CfColors.bg,
      appBar: AppBar(
        backgroundColor: CfColors.bg,
        elevation: 0,
        leading: IconButton(
          icon: const Icon(
            LucideIcons.chevronLeft,
            color: CfColors.textPrimary,
          ),
          tooltip: 'Kembali ke Beranda',
          onPressed: () => context.go('/'),
        ),
        title: Row(
          children: [
            const Icon(LucideIcons.layoutGrid, size: 18, color: CfColors.brand),
            const SizedBox(width: 8),
            const Text(
              'Proyek & Hasil Generate AI',
              style: TextStyle(
                color: CfColors.textPrimary,
                fontSize: 16,
                fontWeight: FontWeight.bold,
              ),
            ),
            const SizedBox(width: 12),
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 2),
              decoration: BoxDecoration(
                color: CfColors.surfaceRaised,
                borderRadius: CfRadius.bSm,
                border: Border.all(color: CfColors.border),
              ),
              child: Text(
                '${sources.length} Proyek • ${allClips.length} Klip',
                style: const TextStyle(
                  color: CfColors.textSecondary,
                  fontSize: 11,
                  fontFamily: 'monospace',
                ),
              ),
            ),
          ],
        ),
        actions: [
          IconButton(
            icon: const Icon(
              LucideIcons.refreshCw,
              size: 18,
              color: CfColors.brand,
            ),
            tooltip: 'Segarkan data',
            onPressed: handleRefresh,
          ),
          const SizedBox(width: 4),
          Padding(
            padding: const EdgeInsets.symmetric(vertical: 8, horizontal: 8),
            child: ElevatedButton.icon(
              style: ElevatedButton.styleFrom(
                backgroundColor: CfColors.brand,
                foregroundColor: Colors.black,
                padding: const EdgeInsets.symmetric(horizontal: 12),
                shape: RoundedRectangleBorder(borderRadius: CfRadius.bMd),
              ),
              icon: const Icon(LucideIcons.plus, size: 16),
              label: const Text(
                'Generate Baru',
                style: TextStyle(fontWeight: FontWeight.bold, fontSize: 13),
              ),
              onPressed: () => context.go('/studio'),
            ),
          ),
        ],
      ),
      body: sources.isEmpty
          ? Center(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Container(
                    padding: const EdgeInsets.all(CfSpace.s5),
                    decoration: BoxDecoration(
                      color: CfColors.surface,
                      shape: BoxShape.circle,
                      border: Border.all(color: CfColors.border),
                    ),
                    child: const Icon(
                      LucideIcons.video,
                      size: 36,
                      color: CfColors.brand,
                    ),
                  ),
                  const SizedBox(height: CfSpace.s4),
                  const Text(
                    'Belum Ada Proyek Video di Database',
                    style: TextStyle(
                      color: CfColors.textPrimary,
                      fontSize: 16,
                      fontWeight: FontWeight.bold,
                    ),
                  ),
                  const SizedBox(height: CfSpace.s2),
                  const Text(
                    'Mulai proses pemotongan video Shorts di Layar Studio.',
                    style: TextStyle(
                      color: CfColors.textSecondary,
                      fontSize: 13,
                    ),
                  ),
                  const SizedBox(height: CfSpace.s4),
                  ElevatedButton.icon(
                    style: ElevatedButton.styleFrom(
                      backgroundColor: CfColors.brand,
                      foregroundColor: Colors.black,
                    ),
                    icon: const Icon(LucideIcons.sparkles, size: 18),
                    label: const Text(
                      'Buka Studio',
                      style: TextStyle(fontWeight: FontWeight.bold),
                    ),
                    onPressed: () => context.go('/studio'),
                  ),
                ],
              ),
            )
          : ListView.builder(
              padding: const EdgeInsets.all(CfSpace.s5),
              itemCount: sources.length,
              itemBuilder: (context, index) {
                final source = sources[index];
                final projectClips = clipsBySource[source.id] ?? [];
                return _buildProjectGroupCard(context, source, projectClips);
              },
            ),
    );
  }

  Widget _buildProjectGroupCard(
    BuildContext context,
    Source source,
    List<Clip> projectClips,
  ) {
    final durStr = source.durationSec != null
        ? '${(source.durationSec! ~/ 60)}:${(source.durationSec! % 60).toInt().toString().padLeft(2, '0')}'
        : '-';
    final dateStr =
        '${source.createdAt.day.toString().padLeft(2, '0')}/${source.createdAt.month.toString().padLeft(2, '0')}/${source.createdAt.year} · ${source.createdAt.hour.toString().padLeft(2, '0')}:${source.createdAt.minute.toString().padLeft(2, '0')}';

    return Container(
      margin: const EdgeInsets.only(bottom: CfSpace.s4),
      decoration: BoxDecoration(
        color: CfColors.surface,
        borderRadius: CfRadius.bLg,
        border: Border.all(color: CfColors.border),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          // Header proyek
          Padding(
            padding: const EdgeInsets.all(CfSpace.s4),
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                // Thumbnail Video Sumber Nyata
                CfThumbnail(
                  sourceId: source.id,
                  width: 120,
                  height: 75,
                  fit: BoxFit.cover,
                  showPlayIcon: true,
                ),
                const SizedBox(width: CfSpace.s4),
                // Informasi Proyek
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Row(
                        children: [
                          Expanded(
                            child: Text(
                              source.fileName,
                              style: const TextStyle(
                                color: CfColors.textPrimary,
                                fontSize: 15,
                                fontWeight: FontWeight.bold,
                              ),
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                            ),
                          ),
                          Container(
                            padding: const EdgeInsets.symmetric(
                              horizontal: 8,
                              vertical: 3,
                            ),
                            decoration: BoxDecoration(
                              color: source.status.name == 'ready'
                                  ? CfColors.success.withValues(alpha: 0.15)
                                  : CfColors.brand.withValues(alpha: 0.15),
                              borderRadius: CfRadius.bSm,
                              border: Border.all(
                                color: source.status.name == 'ready'
                                    ? CfColors.success
                                    : CfColors.brand,
                              ),
                            ),
                            child: Text(
                              source.status.name.toUpperCase(),
                              style: TextStyle(
                                color: source.status.name == 'ready'
                                    ? CfColors.success
                                    : CfColors.brand,
                                fontSize: 10,
                                fontWeight: FontWeight.bold,
                              ),
                            ),
                          ),
                        ],
                      ),
                      const SizedBox(height: 6),
                      Wrap(
                        spacing: 12,
                        runSpacing: 4,
                        children: [
                          Row(
                            mainAxisSize: MainAxisSize.min,
                            children: [
                              const Icon(
                                LucideIcons.clock,
                                size: 12,
                                color: CfColors.textTertiary,
                              ),
                              const SizedBox(width: 4),
                              Text(
                                durStr,
                                style: const TextStyle(
                                  color: CfColors.textSecondary,
                                  fontSize: 12,
                                  fontFamily: 'monospace',
                                ),
                              ),
                            ],
                          ),
                          Row(
                            mainAxisSize: MainAxisSize.min,
                            children: [
                              const Icon(
                                LucideIcons.calendar,
                                size: 12,
                                color: CfColors.textTertiary,
                              ),
                              const SizedBox(width: 4),
                              Text(
                                dateStr,
                                style: const TextStyle(
                                  color: CfColors.textSecondary,
                                  fontSize: 12,
                                ),
                              ),
                            ],
                          ),
                          Row(
                            mainAxisSize: MainAxisSize.min,
                            children: [
                              const Icon(
                                LucideIcons.scissors,
                                size: 12,
                                color: CfColors.brand,
                              ),
                              const SizedBox(width: 4),
                              Text(
                                '${projectClips.length} Klip Dihasilkan',
                                style: const TextStyle(
                                  color: CfColors.brand,
                                  fontSize: 12,
                                  fontWeight: FontWeight.w600,
                                ),
                              ),
                            ],
                          ),
                        ],
                      ),
                    ],
                  ),
                ),
                const SizedBox(width: CfSpace.s3),
                // Tombol Buka Review Proyek
                ElevatedButton.icon(
                  style: ElevatedButton.styleFrom(
                    backgroundColor: CfColors.brand,
                    foregroundColor: Colors.black,
                    padding: const EdgeInsets.symmetric(
                      horizontal: 14,
                      vertical: 12,
                    ),
                    shape: RoundedRectangleBorder(borderRadius: CfRadius.bMd),
                  ),
                  icon: const Icon(LucideIcons.playCircle, size: 16),
                  label: Text(
                    projectClips.isEmpty
                        ? 'Lihat Proyek'
                        : 'Review ${projectClips.length} Klip →',
                    style: const TextStyle(
                      fontWeight: FontWeight.bold,
                      fontSize: 12,
                    ),
                  ),
                  onPressed: () {
                    ref
                        .read(activeSourceIdProvider.notifier)
                        .setSourceId(source.id);
                    ref.read(selectedClipIdProvider.notifier).select(null);
                    setState(() {
                      _showProjectsOverview = false;
                      _currentIndex = 0;
                    });
                  },
                ),
              ],
            ),
          ),

          // Strip Mini Gallery Klip yang dihasilkan
          if (projectClips.isNotEmpty) ...[
            const Divider(color: CfColors.border, height: 1),
            Container(
              padding: const EdgeInsets.fromLTRB(
                CfSpace.s4,
                CfSpace.s2,
                CfSpace.s4,
                CfSpace.s3,
              ),
              decoration: const BoxDecoration(
                color: CfColors.surfaceRaised,
                borderRadius: BorderRadius.only(
                  bottomLeft: Radius.circular(12),
                  bottomRight: Radius.circular(12),
                ),
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Row(
                    children: [
                      const Text(
                        'Hasil Pemotongan Klip AI:',
                        style: TextStyle(
                          color: CfColors.textTertiary,
                          fontSize: 11,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                      const Spacer(),
                      Text(
                        'Klik kartu klip untuk langsung review',
                        style: TextStyle(
                          color: CfColors.textTertiary.withValues(alpha: 0.7),
                          fontSize: 10,
                        ),
                      ),
                    ],
                  ),
                  const SizedBox(height: 8),
                  SizedBox(
                    height: 120,
                    child: ListView.separated(
                      scrollDirection: Axis.horizontal,
                      itemCount: projectClips.length,
                      separatorBuilder: (_, _) =>
                          const SizedBox(width: CfSpace.s3),
                      itemBuilder: (context, cIdx) {
                        final clip = projectClips[cIdx];
                        return InkWell(
                          onTap: () {
                            ref
                                .read(activeSourceIdProvider.notifier)
                                .setSourceId(source.id);
                            ref
                                .read(selectedClipIdProvider.notifier)
                                .select(clip.id);
                            setState(() {
                              _showProjectsOverview = false;
                              _currentIndex = cIdx;
                            });
                          },
                          borderRadius: CfRadius.bMd,
                          child: Container(
                            width: 130,
                            padding: const EdgeInsets.all(6),
                            decoration: BoxDecoration(
                              color: CfColors.surface,
                              borderRadius: CfRadius.bMd,
                              border: Border.all(color: CfColors.border),
                            ),
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                // Thumbnail Klip 9:16
                                Expanded(
                                  child: CfThumbnail(
                                    clipId: clip.id,
                                    sourceId: clip.sourceId,
                                    width: double.infinity,
                                    height: double.infinity,
                                    fit: BoxFit.cover,
                                    durationLabel: clip.durationLabel,
                                  ),
                                ),
                                const SizedBox(height: 6),
                                Text(
                                  clip.title ?? 'Klip #${cIdx + 1}',
                                  style: const TextStyle(
                                    color: CfColors.textPrimary,
                                    fontSize: 11,
                                    fontWeight: FontWeight.w600,
                                  ),
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                ),
                                const SizedBox(height: 2),
                                Row(
                                  mainAxisAlignment:
                                      MainAxisAlignment.spaceBetween,
                                  children: [
                                    Text(
                                      clip.timeRangeLabel,
                                      style: const TextStyle(
                                        color: CfColors.textTertiary,
                                        fontSize: 9,
                                        fontFamily: 'monospace',
                                      ),
                                    ),
                                    Container(
                                      padding: const EdgeInsets.symmetric(
                                        horizontal: 4,
                                        vertical: 1,
                                      ),
                                      decoration: BoxDecoration(
                                        color: CfColors.brand.withValues(
                                          alpha: 0.15,
                                        ),
                                        borderRadius: CfRadius.bXs,
                                      ),
                                      child: Text(
                                        '★ ${((clip.compositeScore ?? 0.0) * 100).toInt()}%',
                                        style: const TextStyle(
                                          color: CfColors.brand,
                                          fontSize: 9,
                                          fontWeight: FontWeight.bold,
                                        ),
                                      ),
                                    ),
                                  ],
                                ),
                              ],
                            ),
                          ),
                        );
                      },
                    ),
                  ),
                ],
              ),
            ),
          ],
        ],
      ),
    );
  }
}

/// Tampilan HP (Compact) satu kolom vertikal.
class _ReviewCompactView extends StatelessWidget {
  const _ReviewCompactView({
    required this.clip,
    this.candidates = const [],
    this.videoController,
    required this.playback,
    required this.stage,
    required this.transport,
    this.sourceDurationMs = 0,
    this.isTrimming = false,
    required this.onRefresh,
    required this.onApprove,
    required this.onReject,
    required this.onTrim,
    this.onSeek,
    this.onEditSpecChanged,
    this.onAngleTap,
    this.onAnglesChanged,
    this.onMotionPlanUpdated,
    this.onGamingTranscriptApplied,
    this.onApplyStyleToAll,
    this.isBatchMotion = false,
    this.batchMotionDone = 0,
    this.batchMotionTotal = 0,
  });

  final Clip clip;
  final List<Clip> candidates;
  final VideoPlayerController? videoController;
  final ValueListenable<int> playback;
  final Widget stage;
  final Widget transport;
  final int sourceDurationMs;
  final bool isTrimming;
  final Future<void> Function() onRefresh;
  final VoidCallback onApprove;
  final VoidCallback onReject;
  final Future<void> Function(int startMs, int endMs) onTrim;
  final ValueChanged<int>? onSeek;
  final ValueChanged<Map<String, dynamic>>? onEditSpecChanged;
  final ValueChanged<ClipAngle>? onAngleTap;
  final void Function(
    List<ClipAngle> angles, {
    required bool live,
    List<(int, int)> suppressSplitRanges,
  })?
  onAnglesChanged;
  final void Function(Map<String, dynamic> plan, String? previewPath)?
  onMotionPlanUpdated;
  final ValueChanged<Map<String, dynamic>>? onGamingTranscriptApplied;
  final VoidCallback? onApplyStyleToAll;
  final bool isBatchMotion;
  final int batchMotionDone;
  final int batchMotionTotal;

  @override
  Widget build(BuildContext context) {
    final signals = [
      ScoreBarData(signal: ScoreSignal.hook, score: clip.hookScore ?? 0.0),
      ScoreBarData(
        signal: ScoreSignal.punchline,
        score: clip.punchlineScore ?? 0.0,
      ),
      ScoreBarData(signal: ScoreSignal.climax, score: clip.climaxScore ?? 0.0),
      ScoreBarData(
        signal: ScoreSignal.standalone,
        score: clip.standaloneScore ?? 0.0,
      ),
      ScoreBarData(
        signal: ScoreSignal.audioEvent,
        score: clip.audioEventScore ?? 0.0,
      ),
      ScoreBarData(signal: ScoreSignal.visual, score: clip.visualScore ?? 0.0),
    ];

    return PreviewTimelineSplit(
      id: 'review_compact',
      initialFraction: 0.45,
      minTop: 200,
      minBottom: 140,
      top: Padding(
        padding: const EdgeInsets.fromLTRB(
          CfSpace.s3,
          CfSpace.s2,
          CfSpace.s3,
          0,
        ),
        child: stage,
      ),
      middle: transport,
      bottom: RefreshIndicator(
            onRefresh: onRefresh,
            color: CfColors.brand,
            backgroundColor: CfColors.surface,
            child: ListView(
              physics: const AlwaysScrollableScrollPhysics(),
              padding: const EdgeInsets.symmetric(horizontal: CfSpace.s4),
              children: [
                if (clip.hasMotionPlan) ...[
                  Padding(
                    padding: const EdgeInsets.symmetric(horizontal: 4),
                    child: ValueListenableBuilder<int>(
                      valueListenable: playback,
                      builder: (context, ms, _) => MotionBeatsTimelineStrip(
                        clip: clip,
                        currentPlaybackMs: ms,
                        onSeek: onSeek ?? (_) {},
                      ),
                    ),
                  ),
                  const SizedBox(height: CfSpace.s2),
                ],

                // 3. Timeline CapCut Multi-Track (tersinkron ke playbackListenable; klik segmen tidak keluar layar Review)
                ClipTimeline(
                  clip: clip,
                  currentPlaybackMs: playback.value,
                  playbackListenable: playback,
                  videoController: videoController,
                  sourceDurationMs: sourceDurationMs,
                  existingClips: candidates,
                  onSeek: onSeek ?? (_) {},
                  onTrim: onTrim,
                  onEditSpecChanged: onEditSpecChanged,
                  onAngleTap: onAngleTap,
                  onAnglesChanged: onAnglesChanged,
                ),
                const SizedBox(height: CfSpace.s4),

                _InspectorSection(
                  id: 'clip_range',
                  icon: LucideIcons.moveHorizontal,
                  title: 'Clip Range',
                  badge: formatDurationShortMs(clip.endMs - clip.startMs),
                  badgeColor: CfColors.brand,
                  child: ClipRangePanel(
                    startMs: clip.startMs,
                    endMs: clip.endMs,
                    sourceDurationMs: sourceDurationMs,
                    isSaving: isTrimming,
                    onPreviewSeek: onSeek,
                    onApplyRange: onTrim,
                  ),
                ),
                const SizedBox(height: CfSpace.s4),

                // Skor dan Alasan AI
                _InspectorSection(
                  id: 'scores',
                  icon: LucideIcons.gauge,
                  title: 'Skor AI',
                  badge: (clip.compositeScore ?? 0.0).toStringAsFixed(2),
                  badgeColor: CfColors.brand,
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      if (clip.reason != null && clip.reason!.isNotEmpty) ...[
                        Text(
                          clip.reason!,
                          style: const TextStyle(color: CfColors.textSecondary, fontSize: 12),
                        ),
                        const SizedBox(height: CfSpace.s3),
                      ],
                      ScoreBarGroup(signals: signals, compact: true),
                    ],
                  ),
                ),
                const SizedBox(height: CfSpace.s4),

                // 5. Metadata (Hook Headline, Judul, Deskripsi)
                _ClipMetadataEditorCard(clip: clip, compact: true),
                const SizedBox(height: CfSpace.s4),

                // AI Motion Director & Co-Pilot (PRD v3.0 §11 & §12.2)
                _ClipMotionDirectorCard(
                  clip: clip,
                  onMotionPlanUpdated: onMotionPlanUpdated,
                  onGamingTranscriptApplied: onGamingTranscriptApplied,
                  onApplyStyleToAll: onApplyStyleToAll,
                  candidateCount: candidates.length,
                  isBatchMotion: isBatchMotion,
                  batchMotionDone: batchMotionDone,
                  batchMotionTotal: batchMotionTotal,
                ),
                const SizedBox(height: CfSpace.s4),

                // 6. Pengaturan Gaya Caption Auto-CapCut (PRD §16.1)
                _ClipCaptionSettingsCard(clip: clip),
                const SizedBox(height: CfSpace.s4),

                // 7. Transkrip Kata-Kata Whisper & Generator Teks AI
                _ActiveWordListenable(
                  playback: playback,
                  builder: (ms) => _ClipTranscriptCard(
                    clip: clip,
                    currentPlaybackMs: ms,
                    onSeekWord: onSeek,
                    onMotionPlanUpdated: onMotionPlanUpdated,
                    onEditSpecChanged: onEditSpecChanged,
                  ),
                ),
                const SizedBox(height: CfSpace.s5),
              ],
            ),
          ),
        );
  }
}

/// Tampilan Desktop (3 panel: Daftar kandidat di kiri, Preview & Trim di tengah, Inspektor di kanan).
class _ReviewDesktopView extends StatelessWidget {
  const _ReviewDesktopView({
    required this.clip,
    required this.candidates,
    required this.selectedIndex,
    this.videoController,
    required this.playback,
    required this.stage,
    required this.transport,
    this.sourceDurationMs = 0,
    this.isTrimming = false,
    required this.onSelectCandidate,
    required this.onTrim,
    this.onSeek,
    this.onEditSpecChanged,
    this.onAngleTap,
    this.onAnglesChanged,
    this.onMotionPlanUpdated,
    this.onGamingTranscriptApplied,
    this.onApplyStyleToAll,
    this.isBatchMotion = false,
    this.batchMotionDone = 0,
    this.batchMotionTotal = 0,
  });

  final Clip clip;
  final List<Clip> candidates;
  final int selectedIndex;
  final VideoPlayerController? videoController;
  final ValueListenable<int> playback;
  final Widget stage;
  final Widget transport;
  final int sourceDurationMs;
  final bool isTrimming;
  final ValueChanged<int> onSelectCandidate;
  final Future<void> Function(int startMs, int endMs) onTrim;
  final ValueChanged<int>? onSeek;
  final ValueChanged<Map<String, dynamic>>? onEditSpecChanged;
  final ValueChanged<ClipAngle>? onAngleTap;
  final void Function(
    List<ClipAngle> angles, {
    required bool live,
    List<(int, int)> suppressSplitRanges,
  })?
  onAnglesChanged;
  final void Function(Map<String, dynamic> plan, String? previewPath)?
  onMotionPlanUpdated;
  final ValueChanged<Map<String, dynamic>>? onGamingTranscriptApplied;
  final VoidCallback? onApplyStyleToAll;
  final bool isBatchMotion;
  final int batchMotionDone;
  final int batchMotionTotal;

  @override
  Widget build(BuildContext context) {
    final clip = this.clip;
    final signals = [
      ScoreBarData(signal: ScoreSignal.hook, score: clip.hookScore ?? 0.0),
      ScoreBarData(
        signal: ScoreSignal.punchline,
        score: clip.punchlineScore ?? 0.0,
      ),
      ScoreBarData(signal: ScoreSignal.climax, score: clip.climaxScore ?? 0.0),
      ScoreBarData(
        signal: ScoreSignal.standalone,
        score: clip.standaloneScore ?? 0.0,
      ),
      ScoreBarData(
        signal: ScoreSignal.audioEvent,
        score: clip.audioEventScore ?? 0.0,
      ),
      ScoreBarData(signal: ScoreSignal.visual, score: clip.visualScore ?? 0.0),
    ];

    final width = MediaQuery.sizeOf(context).width;
    final narrow = width < 1280;
    return Row(
      children: [
        // Panel Kiri: Daftar Kandidat
        SizedBox(
          width: narrow ? 272 : 320,
          child: Container(
            decoration: const BoxDecoration(
              border: Border(right: BorderSide(color: CfColors.border)),
            ),
            child: Column(
              children: [
                Container(
                  padding: const EdgeInsets.symmetric(
                    horizontal: CfSpace.s3,
                    vertical: CfSpace.s2,
                  ),
                  decoration: const BoxDecoration(
                    border: Border(bottom: BorderSide(color: CfColors.border)),
                    color: CfColors.surfaceRaised,
                  ),
                  child: Row(
                    children: [
                      const Icon(
                        LucideIcons.clapperboard,
                        size: 14,
                        color: CfColors.brand,
                      ),
                      const SizedBox(width: 6),
                      const Expanded(
                        child: Text(
                          'Kandidat Klip AI',
                          style: TextStyle(
                            color: CfColors.textPrimary,
                            fontSize: 12,
                            fontWeight: FontWeight.bold,
                          ),
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                        ),
                      ),
                      Container(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 6,
                          vertical: 2,
                        ),
                        decoration: BoxDecoration(
                          color: CfColors.brand.withValues(alpha: 0.15),
                          borderRadius: CfRadius.bXs,
                        ),
                        child: Text(
                          '${candidates.length} Klip',
                          style: const TextStyle(
                            color: CfColors.brand,
                            fontSize: 10,
                            fontWeight: FontWeight.bold,
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
                Expanded(
                  child: ListView.separated(
                    padding: const EdgeInsets.all(CfSpace.s3),
                    itemCount: candidates.length,
                    separatorBuilder: (_, index) =>
                        const SizedBox(height: CfSpace.s2),
                    itemBuilder: (ctx, i) => ClipCard(
                      key: ValueKey(candidates[i].id),
                      clip: candidates[i],
                      number: i + 1,
                      isSelected: i == selectedIndex,
                      onTap: () => onSelectCandidate(i),
                    ),
                  ),
                ),
              ],
            ),
          ),
        ),

        // Panel Tengah: 2 preview + transport + timeline (pembatas bisa diseret)
        Expanded(
          child: PreviewTimelineSplit(
            id: 'review',
            initialFraction: 0.36,
            minTop: 240,
            minBottom: 130,
            top: Padding(
              padding: const EdgeInsets.fromLTRB(
                CfSpace.s4,
                CfSpace.s3,
                CfSpace.s4,
                0,
              ),
              child: stage,
            ),
            middle: transport,
            bottom: Padding(
              padding: const EdgeInsets.fromLTRB(
                CfSpace.s2,
                0,
                CfSpace.s2,
                CfSpace.s2,
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  if (clip.hasMotionPlan)
                    ValueListenableBuilder<int>(
                      valueListenable: playback,
                      builder: (context, ms, _) => MotionBeatsTimelineStrip(
                        clip: clip,
                        currentPlaybackMs: ms,
                        onSeek: onSeek ?? (_) {},
                      ),
                    ),
                  Expanded(
                    child: ClipTimeline(
                      fitHeight: true,
                      clip: clip,
                      currentPlaybackMs: playback.value,
                      playbackListenable: playback,
                      videoController: videoController,
                      sourceDurationMs: sourceDurationMs,
                      existingClips: candidates,
                      onSeek: onSeek ?? (_) {},
                      onTrim: onTrim,
                      onEditSpecChanged: onEditSpecChanged,
                      onAngleTap: onAngleTap,
                      onAnglesChanged: onAnglesChanged,
                    ),
                  ),
                ],
              ),
            ),
          ),
        ),

        // Panel Kanan: Inspektor Metadata & Sinyal Skor
        SizedBox(
          width: narrow ? 320 : 360,
          child: Container(
            decoration: const BoxDecoration(
              border: Border(left: BorderSide(color: CfColors.border)),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Container(
                  padding: const EdgeInsets.symmetric(
                    horizontal: CfSpace.s3,
                    vertical: CfSpace.s2,
                  ),
                  decoration: const BoxDecoration(
                    border: Border(bottom: BorderSide(color: CfColors.border)),
                    color: CfColors.surfaceRaised,
                  ),
                  child: Row(
                    children: [
                      const Icon(
                        LucideIcons.slidersHorizontal,
                        size: 14,
                        color: CfColors.brand,
                      ),
                      const SizedBox(width: 6),
                      const Expanded(
                        child: Text(
                          'Inspektor',
                          style: TextStyle(
                            color: CfColors.textPrimary,
                            fontSize: 12,
                            fontWeight: FontWeight.bold,
                          ),
                        ),
                      ),
                      Container(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 6,
                          vertical: 2,
                        ),
                        decoration: BoxDecoration(
                          color: CfColors.brand.withValues(alpha: 0.15),
                          borderRadius: CfRadius.bXs,
                        ),
                        child: Text(
                          'Klip #${selectedIndex + 1}',
                          style: const TextStyle(
                            color: CfColors.brand,
                            fontSize: 10,
                            fontWeight: FontWeight.bold,
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
                Expanded(
                  child: ListView(
                    padding: const EdgeInsets.all(CfSpace.s3),
                    children: [
                      _ClipMetadataEditorCard(clip: clip),
                      const SizedBox(height: CfSpace.s3),
                      _InspectorSection(
                        id: 'clip_range',
                        icon: LucideIcons.moveHorizontal,
                        title: 'Clip Range',
                        badge: formatDurationShortMs(clip.endMs - clip.startMs),
                        badgeColor: CfColors.brand,
                        child: ClipRangePanel(
                          startMs: clip.startMs,
                          endMs: clip.endMs,
                          sourceDurationMs: sourceDurationMs,
                          isSaving: isTrimming,
                          onPreviewSeek: onSeek,
                          onApplyRange: onTrim,
                        ),
                      ),
                      const SizedBox(height: CfSpace.s3),
                      _ClipMotionDirectorCard(
                        clip: clip,
                        onMotionPlanUpdated: onMotionPlanUpdated,
                        onGamingTranscriptApplied: onGamingTranscriptApplied,
                        onApplyStyleToAll: onApplyStyleToAll,
                        candidateCount: candidates.length,
                        isBatchMotion: isBatchMotion,
                        batchMotionDone: batchMotionDone,
                        batchMotionTotal: batchMotionTotal,
                      ),
                      const SizedBox(height: CfSpace.s3),
                      _ClipCaptionSettingsCard(clip: clip),
                      const SizedBox(height: CfSpace.s3),
                      _ActiveWordListenable(
                        playback: playback,
                        builder: (ms) => _ClipTranscriptCard(
                          clip: clip,
                          currentPlaybackMs: ms,
                          onSeekWord: onSeek,
                          onMotionPlanUpdated: onMotionPlanUpdated,
                          onEditSpecChanged: onEditSpecChanged,
                        ),
                      ),
                      const SizedBox(height: CfSpace.s3),
                      _InspectorSection(
                        id: 'scores',
                        icon: LucideIcons.gauge,
                        title: 'Skor AI',
                        badge: (clip.compositeScore ?? 0.0).toStringAsFixed(2),
                        badgeColor: CfColors.brand,
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.stretch,
                          children: [
                            if (clip.reason != null &&
                                clip.reason!.isNotEmpty) ...[
                              Text(
                                clip.reason!,
                                style: const TextStyle(
                                  color: CfColors.textSecondary,
                                  fontSize: 11.5,
                                ),
                              ),
                              const SizedBox(height: CfSpace.s3),
                            ],
                            ScoreBarGroup(signals: signals, compact: false),
                          ],
                        ),
                      ),
                    ],
                  ),
                ),
              ],
            ),
          ),
        ),
      ],
    );
  }
}

/// Membangun ulang anak berat (mis. transkrip) maksimal ~8x/detik saat playback, langsung saat seek.
class _ActiveWordListenable extends StatefulWidget {
  const _ActiveWordListenable({required this.playback, required this.builder});

  final ValueListenable<int> playback;
  final Widget Function(int ms) builder;

  @override
  State<_ActiveWordListenable> createState() => _ActiveWordListenableState();
}

class _ActiveWordListenableState extends State<_ActiveWordListenable> {
  late int _ms = widget.playback.value;

  @override
  void initState() {
    super.initState();
    widget.playback.addListener(_onChange);
  }

  @override
  void didUpdateWidget(covariant _ActiveWordListenable old) {
    super.didUpdateWidget(old);
    if (old.playback != widget.playback) {
      old.playback.removeListener(_onChange);
      widget.playback.addListener(_onChange);
    }
  }

  @override
  void dispose() {
    widget.playback.removeListener(_onChange);
    super.dispose();
  }

  void _onChange() {
    final v = widget.playback.value;
    final d = (v - _ms).abs();
    if (d >= 120) setState(() => _ms = v);
  }

  @override
  Widget build(BuildContext context) => widget.builder(_ms);
}

/// Dialog sederhana atur kamera angle di Review (X / Y / Zoom / Split).
class _ReviewAngleDialog extends StatefulWidget {
  const _ReviewAngleDialog({required this.angle});

  final ClipAngle angle;

  @override
  State<_ReviewAngleDialog> createState() => _ReviewAngleDialogState();
}

class _ReviewAngleDialogState extends State<_ReviewAngleDialog> {
  late ClipAngle _a;

  @override
  void initState() {
    super.initState();
    _a = widget.angle;
  }

  Widget _slider({
    required String label,
    required double value,
    required double min,
    required double max,
    required ValueChanged<double> onChanged,
  }) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          children: [
            Text(
              label,
              style: const TextStyle(
                color: CfColors.textSecondary,
                fontSize: 12,
                fontWeight: FontWeight.w600,
              ),
            ),
            const Spacer(),
            Text(
              value.toStringAsFixed(2),
              style: const TextStyle(
                color: CfColors.textPrimary,
                fontSize: 12,
                fontFamily: 'monospace',
              ),
            ),
          ],
        ),
        Slider(
          value: value.clamp(min, max),
          min: min,
          max: max,
          onChanged: (v) => setState(() => onChanged(v)),
        ),
      ],
    );
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      backgroundColor: CfColors.surface,
      shape: RoundedRectangleBorder(
        borderRadius: CfRadius.bLg,
        side: const BorderSide(color: CfColors.border),
      ),
      title: Row(
        children: [
          Icon(
            _a.split ? LucideIcons.layoutGrid : LucideIcons.video,
            color: CfColors.brand,
            size: 18,
          ),
          const SizedBox(width: 8),
          Text(
            _a.split ? 'Atur Grid kamera' : 'Atur Angle kamera',
            style: const TextStyle(
              color: CfColors.textPrimary,
              fontSize: 16,
              fontWeight: FontWeight.w600,
            ),
          ),
        ],
      ),
      content: SizedBox(
        width: 340,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            SwitchListTile(
              contentPadding: EdgeInsets.zero,
              title: const Text(
                'Split atas–bawah',
                style: TextStyle(color: CfColors.textPrimary, fontSize: 13),
              ),
              value: _a.split,
              activeThumbColor: CfColors.brand,
              onChanged: (v) => setState(() => _a = _a.copyWith(split: v)),
            ),
            _slider(
              label: _a.split ? 'X atas' : 'X (pan)',
              value: _a.x,
              min: 0,
              max: 1,
              onChanged: (v) => _a = _a.copyWith(x: v),
            ),
            _slider(
              label: _a.split ? 'Y atas' : 'Y (tilt)',
              value: _a.y,
              min: 0,
              max: 1,
              onChanged: (v) => _a = _a.copyWith(y: v),
            ),
            _slider(
              label: _a.split ? 'Zoom atas' : 'Zoom',
              value: _a.zoom,
              min: 1,
              max: ClipAngle.maxZoom,
              onChanged: (v) => _a = _a.copyWith(zoom: v),
            ),
            if (_a.split) ...[
              const Divider(color: CfColors.border),
              _slider(
                label: 'X bawah',
                value: _a.x2,
                min: 0,
                max: 1,
                onChanged: (v) => _a = _a.copyWith(x2: v),
              ),
              _slider(
                label: 'Y bawah',
                value: _a.y2,
                min: 0,
                max: 1,
                onChanged: (v) => _a = _a.copyWith(y2: v),
              ),
              _slider(
                label: 'Zoom bawah',
                value: _a.zoom2,
                min: 1,
                max: ClipAngle.maxZoom,
                onChanged: (v) => _a = _a.copyWith(zoom2: v),
              ),
            ],
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text(
            'Batal',
            style: TextStyle(color: CfColors.textSecondary),
          ),
        ),
        FilledButton(
          style: FilledButton.styleFrom(backgroundColor: CfColors.brand),
          onPressed: () => Navigator.of(context).pop(_a),
          child: const Text('Simpan', style: TextStyle(color: Colors.black)),
        ),
      ],
    );
  }
}

/// Editor Judul & Metadata Klip (Hook Headline, Judul, Deskripsi) dengan controller persisten (PRD §5.2).
/// Bingkai seragam kartu Inspektor: header (ikon, judul, badge) yang bisa dilipat + isi.
/// Status buka/tutup diingat per [id] selama aplikasi berjalan.
class _InspectorSection extends StatefulWidget {
  const _InspectorSection({
    required this.id,
    required this.icon,
    required this.title,
    required this.child,
    this.badge,
    this.badgeColor = CfColors.textSecondary,
    this.highlight = false,
  });

  final String id;
  final IconData icon;
  final String title;
  final String? badge;
  final Color badgeColor;
  final bool highlight;
  final Widget child;

  @override
  State<_InspectorSection> createState() => _InspectorSectionState();
}

class _InspectorSectionState extends State<_InspectorSection> {
  static final Map<String, bool> _open = {};

  bool get _isOpen => _open[widget.id] ?? true;

  @override
  Widget build(BuildContext context) {
    final accent = widget.highlight ? CfColors.brand : CfColors.textSecondary;
    return Container(
      decoration: BoxDecoration(
        color: CfColors.surface,
        borderRadius: CfRadius.bLg,
        border: Border.all(
          color: widget.highlight
              ? CfColors.brand.withValues(alpha: 0.35)
              : CfColors.border,
        ),
      ),
      clipBehavior: ui.Clip.antiAlias,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          InkWell(
            onTap: () => setState(() => _open[widget.id] = !_isOpen),
            child: Padding(
              padding: const EdgeInsets.fromLTRB(
                CfSpace.s3,
                10,
                CfSpace.s2,
                10,
              ),
              child: Row(
                children: [
                  Container(
                    width: 26,
                    height: 26,
                    alignment: Alignment.center,
                    decoration: BoxDecoration(
                      color: accent.withValues(alpha: 0.12),
                      borderRadius: CfRadius.bSm,
                    ),
                    child: Icon(widget.icon, size: 14, color: accent),
                  ),
                  const SizedBox(width: 10),
                  Expanded(
                    child: Text(
                      widget.title,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: const TextStyle(
                        color: CfColors.textPrimary,
                        fontSize: 13,
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                  ),
                  if (widget.badge != null) ...[
                    const SizedBox(width: 6),
                    ConstrainedBox(
                      constraints: const BoxConstraints(maxWidth: 110),
                      child: Container(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 6,
                          vertical: 2,
                        ),
                        decoration: BoxDecoration(
                          color: widget.badgeColor.withValues(alpha: 0.12),
                          borderRadius: CfRadius.bXs,
                          border: Border.all(
                            color: widget.badgeColor.withValues(alpha: 0.35),
                          ),
                        ),
                        child: Text(
                          widget.badge!,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            color: widget.badgeColor,
                            fontSize: 10,
                            fontWeight: FontWeight.w700,
                          ),
                        ),
                      ),
                    ),
                  ],
                  const SizedBox(width: 2),
                  AnimatedRotation(
                    turns: _isOpen ? 0 : -0.25,
                    duration: const Duration(milliseconds: 150),
                    child: const Icon(
                      LucideIcons.chevronDown,
                      size: 16,
                      color: CfColors.textTertiary,
                    ),
                  ),
                ],
              ),
            ),
          ),
          AnimatedSize(
            duration: const Duration(milliseconds: 180),
            curve: Curves.easeOutCubic,
            alignment: Alignment.topCenter,
            child: _isOpen
                ? Padding(
                    padding: const EdgeInsets.fromLTRB(
                      CfSpace.s3,
                      0,
                      CfSpace.s3,
                      CfSpace.s3,
                    ),
                    child: widget.child,
                  )
                : const SizedBox(width: double.infinity),
          ),
        ],
      ),
    );
  }
}

class _ClipMetadataEditorCard extends ConsumerStatefulWidget {
  const _ClipMetadataEditorCard({required this.clip, this.compact = false});

  final Clip clip;
  final bool compact;

  @override
  ConsumerState<_ClipMetadataEditorCard> createState() =>
      _ClipMetadataEditorCardState();
}

class _ClipMetadataEditorCardState
    extends ConsumerState<_ClipMetadataEditorCard> {
  late TextEditingController _headlineController;
  late TextEditingController _titleController;
  late TextEditingController _descController;
  bool _isSaving = false;
  bool _isDirty = false;

  @override
  void initState() {
    super.initState();
    _headlineController = TextEditingController(
      text: widget.clip.hookHeadline ?? '',
    );
    _titleController = TextEditingController(text: widget.clip.title ?? '');
    _descController = TextEditingController(
      text: widget.clip.description ?? '',
    );
  }

  @override
  void didUpdateWidget(covariant _ClipMetadataEditorCard oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.clip.id != widget.clip.id) {
      _headlineController.text = widget.clip.hookHeadline ?? '';
      _titleController.text = widget.clip.title ?? '';
      _descController.text = widget.clip.description ?? '';
      _isDirty = false;
    } else if (!_isDirty) {
      if (widget.clip.hookHeadline != null &&
          widget.clip.hookHeadline != _headlineController.text) {
        _headlineController.text = widget.clip.hookHeadline!;
      }
      if (widget.clip.title != null &&
          widget.clip.title != _titleController.text) {
        _titleController.text = widget.clip.title!;
      }
      if (widget.clip.description != null &&
          widget.clip.description != _descController.text) {
        _descController.text = widget.clip.description!;
      }
    }
  }

  @override
  void dispose() {
    _headlineController.dispose();
    _titleController.dispose();
    _descController.dispose();
    super.dispose();
  }

  Future<void> _handleSave() async {
    setState(() => _isSaving = true);
    try {
      final put = await updateClipData(ref, widget.clip.id, {
        'hook_headline': _headlineController.text.trim(),
        'title': _titleController.text.trim(),
        'description': _descController.text.trim(),
      });
      final ok = put.ok;
      if (mounted) {
        if (ok) {
          setState(() => _isDirty = false);
          ScaffoldMessenger.of(context).showSnackBar(
            const SnackBar(
              content: Row(
                children: [
                  Icon(
                    LucideIcons.checkCircle2,
                    color: Colors.greenAccent,
                    size: 18,
                  ),
                  SizedBox(width: 8),
                  Text('Judul & metadata klip berhasil disimpan!'),
                ],
              ),
              backgroundColor: CfColors.surfaceHigh,
              duration: Duration(seconds: 2),
            ),
          );
        } else {
          ScaffoldMessenger.of(context).showSnackBar(
            const SnackBar(
              content: Text('Gagal menyimpan metadata klip.'),
              backgroundColor: CfColors.error,
            ),
          );
        }
      }
    } finally {
      if (mounted) setState(() => _isSaving = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    return _InspectorSection(
      id: 'meta',
      icon: LucideIcons.edit3,
      title: 'Judul & Label',
      badge: _isDirty ? 'Belum disimpan' : null,
      badgeColor: Colors.amber,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          const SizedBox(height: CfSpace.s1),
          // Hook Headline
          TextField(
            controller: _headlineController,
            onChanged: (_) => setState(() => _isDirty = true),
            style: const TextStyle(color: Colors.white, fontSize: 13),
            decoration: InputDecoration(
              isDense: true,
              labelText: 'Hook headline (teks pembuka)',
              hintText: 'Teks hook pembuka klip...',
              suffixIcon: _headlineController.text.isNotEmpty
                  ? IconButton(
                      icon: const Icon(LucideIcons.x, size: 16),
                      onPressed: () {
                        _headlineController.clear();
                        setState(() => _isDirty = true);
                      },
                    )
                  : null,
            ),
          ),
          const SizedBox(height: CfSpace.s3),

          // Judul Video
          TextField(
            controller: _titleController,
            onChanged: (_) => setState(() => _isDirty = true),
            style: const TextStyle(color: Colors.white, fontSize: 13),
            decoration: InputDecoration(
              isDense: true,
              labelText: 'Judul video',
              hintText: 'Judul klip...',
              suffixIcon: _titleController.text.isNotEmpty
                  ? IconButton(
                      icon: const Icon(LucideIcons.x, size: 16),
                      onPressed: () {
                        _titleController.clear();
                        setState(() => _isDirty = true);
                      },
                    )
                  : null,
            ),
          ),
          if (!widget.compact) ...[
            const SizedBox(height: CfSpace.s3),
            // Deskripsi Video
            TextField(
              controller: _descController,
              onChanged: (_) => setState(() => _isDirty = true),
              minLines: 2,
              maxLines: 4,
              style: const TextStyle(color: Colors.white, fontSize: 13),
              decoration: InputDecoration(
                isDense: true,
                labelText: 'Deskripsi',
                hintText: 'Deskripsi klip...',
                suffixIcon: _descController.text.isNotEmpty
                    ? IconButton(
                        icon: const Icon(LucideIcons.x, size: 16),
                        onPressed: () {
                          _descController.clear();
                          setState(() => _isDirty = true);
                        },
                      )
                    : null,
              ),
            ),
          ],
          const SizedBox(height: CfSpace.s3),

          CfButton.primary(
            label: _isSaving ? 'Menyimpan...' : 'Simpan',
            icon: LucideIcons.save,
            onPressed: _isSaving || !_isDirty ? null : _handleSave,
          ),
        ],
      ),
    );
  }
}

/// Dialog untuk menyisipkan kata baru ke dalam subtitle (PRD FR-65: after_idx).
Future<void> _showAddWordDialog(
  BuildContext context,
  WidgetRef ref,
  Clip clip,
  List<TranscriptWord> words, {
  int? defaultAfterIdx,
}) async {
  final textController = TextEditingController();
  int selectedAfterIdx =
      defaultAfterIdx ?? (words.isNotEmpty ? words.last.idx : 0);
  bool isSaving = false;

  await showDialog<void>(
    context: context,
    builder: (dialogCtx) => StatefulBuilder(
      builder: (context, setDialogState) {
        return AlertDialog(
          backgroundColor: CfColors.surface,
          shape: RoundedRectangleBorder(
            borderRadius: CfRadius.bLg,
            side: const BorderSide(color: CfColors.border),
          ),
          title: Row(
            children: [
              const Icon(
                LucideIcons.plusCircle,
                color: CfColors.brand,
                size: 20,
              ),
              const SizedBox(width: 8),
              const Expanded(
                child: Text(
                  'Sisipkan Kata Baru ke Subtitle',
                  style: TextStyle(
                    color: CfColors.textPrimary,
                    fontSize: 16,
                    fontWeight: FontWeight.w600,
                  ),
                ),
              ),
              IconButton(
                icon: const Icon(
                  LucideIcons.x,
                  size: 18,
                  color: CfColors.textSecondary,
                ),
                onPressed: () => Navigator.of(dialogCtx).pop(),
              ),
            ],
          ),
          content: SingleChildScrollView(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                const Text(
                  'Kata Baru yang Disisipkan:',
                  style: TextStyle(color: CfColors.textSecondary, fontSize: 12),
                ),
                const SizedBox(height: 6),
                TextField(
                  controller: textController,
                  autofocus: true,
                  style: const TextStyle(color: Colors.white, fontSize: 14),
                  decoration: InputDecoration(
                    hintText: 'Ketik kata baru...',
                    filled: true,
                    fillColor: CfColors.surfaceRaised,
                    border: OutlineInputBorder(
                      borderRadius: CfRadius.bSm,
                      borderSide: const BorderSide(color: CfColors.border),
                    ),
                  ),
                ),
                const SizedBox(height: CfSpace.s3),
                if (words.isNotEmpty) ...[
                  const Text(
                    'Sisipkan Setelah Kata:',
                    style: TextStyle(
                      color: CfColors.textSecondary,
                      fontSize: 12,
                    ),
                  ),
                  const SizedBox(height: 6),
                  Container(
                    padding: const EdgeInsets.symmetric(horizontal: 10),
                    decoration: BoxDecoration(
                      color: CfColors.surfaceRaised,
                      borderRadius: CfRadius.bSm,
                      border: Border.all(color: CfColors.border),
                    ),
                    child: DropdownButtonHideUnderline(
                      child: DropdownButton<int>(
                        value: selectedAfterIdx,
                        isExpanded: true,
                        dropdownColor: CfColors.surfaceHigh,
                        items: words.map((w) {
                          return DropdownMenuItem<int>(
                            value: w.idx,
                            child: Text(
                              'Setelah #${w.idx}: "${w.word}" (${(w.startMs / 1000).toStringAsFixed(1)}s)',
                              style: const TextStyle(
                                color: CfColors.textPrimary,
                                fontSize: 12,
                              ),
                            ),
                          );
                        }).toList(),
                        onChanged: (val) {
                          if (val != null) {
                            setDialogState(() => selectedAfterIdx = val);
                          }
                        },
                      ),
                    ),
                  ),
                ],
                const SizedBox(height: CfSpace.s4),
                SizedBox(
                  width: double.infinity,
                  child: CfButton.primary(
                    label: isSaving
                        ? 'Menyisipkan...'
                        : 'Tambahkan Kata ke Subtitle',
                    icon: LucideIcons.plus,
                    onPressed: isSaving
                        ? null
                        : () async {
                            final newWord = textController.text.trim();
                            if (newWord.isEmpty) return;
                            setDialogState(() => isSaving = true);
                            await updateClipWordOverride(
                              ref,
                              clip.id,
                              CaptionOverride(
                                afterIdx: selectedAfterIdx,
                                text: newWord,
                              ),
                            );
                            if (context.mounted) {
                              Navigator.of(dialogCtx).pop();
                              ScaffoldMessenger.of(context).showSnackBar(
                                SnackBar(
                                  content: Text(
                                    'Kata "$newWord" berhasil disisipkan!',
                                  ),
                                ),
                              );
                            }
                          },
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

/// Dialog interaktif untuk koreksi kata, sembunyikan kata, dan atur batas klip (PRD FR-46, FR-65, FR-66).
Future<void> _showWordEditDialog(
  BuildContext context,
  WidgetRef ref,
  Clip clip,
  TranscriptWord word, {
  bool isDeleted = false,
  String? overriddenText,
  ValueChanged<int>? onSeekWord,
  List<TranscriptWord>? allWords,
}) async {
  final textController = TextEditingController(
    text: overriddenText ?? word.word,
  );
  bool isSaving = false;

  await showDialog<void>(
    context: context,
    builder: (dialogCtx) => StatefulBuilder(
      builder: (context, setDialogState) {
        return AlertDialog(
          backgroundColor: CfColors.surface,
          shape: RoundedRectangleBorder(
            borderRadius: CfRadius.bLg,
            side: const BorderSide(color: CfColors.border),
          ),
          title: Row(
            children: [
              const Icon(LucideIcons.type, color: CfColors.brand, size: 20),
              const SizedBox(width: 8),
              Expanded(
                child: Text(
                  'Koreksi & Atur Kata #${word.idx}',
                  style: const TextStyle(
                    color: CfColors.textPrimary,
                    fontSize: 16,
                    fontWeight: FontWeight.w600,
                  ),
                ),
              ),
              IconButton(
                icon: const Icon(
                  LucideIcons.x,
                  size: 18,
                  color: CfColors.textSecondary,
                ),
                onPressed: () => Navigator.of(dialogCtx).pop(),
              ),
            ],
          ),
          content: SingleChildScrollView(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                // Info Waktu & Status Interpolasi (FR-66)
                Container(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 10,
                    vertical: 8,
                  ),
                  decoration: BoxDecoration(
                    color: CfColors.surfaceRaised,
                    borderRadius: CfRadius.bSm,
                    border: Border.all(color: CfColors.border),
                  ),
                  child: Row(
                    children: [
                      const Icon(
                        LucideIcons.clock,
                        size: 14,
                        color: CfColors.textSecondary,
                      ),
                      const SizedBox(width: 6),
                      Text(
                        'Waktu: ${(word.startMs / 1000).toStringAsFixed(2)}s - ${(word.endMs / 1000).toStringAsFixed(2)}s',
                        style: const TextStyle(
                          color: CfColors.textSecondary,
                          fontSize: 12,
                          fontFamily: 'monospace',
                        ),
                      ),
                      const Spacer(),
                      if (word.interpolated)
                        Container(
                          padding: const EdgeInsets.symmetric(
                            horizontal: 6,
                            vertical: 2,
                          ),
                          decoration: BoxDecoration(
                            color: Colors.amber.withValues(alpha: 0.2),
                            borderRadius: BorderRadius.circular(4),
                            border: Border.all(color: Colors.amber.shade700),
                          ),
                          child: const Text(
                            '⚠️ Interpolasi',
                            style: TextStyle(
                              color: Colors.amber,
                              fontSize: 10,
                              fontWeight: FontWeight.bold,
                            ),
                          ),
                        ),
                    ],
                  ),
                ),
                if (word.interpolated) ...[
                  const SizedBox(height: 8),
                  const Text(
                    'Catatan: Waktu kata ini diperkirakan otomatis karena jeda hening (FR-66). Anda dapat mengoreksi teks atau menyesuaikan batas potongan klip.',
                    style: TextStyle(
                      color: CfColors.textTertiary,
                      fontSize: 11,
                    ),
                  ),
                ],
                const SizedBox(height: CfSpace.s4),

                // Edit Teks Kata (FR-65)
                const Text(
                  'Teks Kata (Subtitle):',
                  style: TextStyle(
                    color: CfColors.textPrimary,
                    fontSize: 13,
                    fontWeight: FontWeight.w500,
                  ),
                ),
                const SizedBox(height: 6),
                TextField(
                  controller: textController,
                  style: const TextStyle(color: Colors.white, fontSize: 14),
                  decoration: InputDecoration(
                    hintText: 'Masukkan perbaikan kata...',
                    filled: true,
                    fillColor: CfColors.surfaceRaised,
                    border: OutlineInputBorder(
                      borderRadius: CfRadius.bSm,
                      borderSide: const BorderSide(color: CfColors.border),
                    ),
                  ),
                ),
                const SizedBox(height: CfSpace.s3),
                SizedBox(
                  width: double.infinity,
                  child: CfButton.primary(
                    label: isSaving ? 'Menyimpan...' : 'Simpan Koreksi Kata',
                    icon: LucideIcons.check,
                    onPressed: isSaving
                        ? null
                        : () async {
                            final newText = textController.text.trim();
                            if (newText.isEmpty) return;
                            setDialogState(() => isSaving = true);
                            await updateClipWordOverride(
                              ref,
                              clip.id,
                              CaptionOverride(idx: word.idx, text: newText),
                            );
                            if (context.mounted) {
                              Navigator.of(dialogCtx).pop();
                              ScaffoldMessenger.of(context).showSnackBar(
                                SnackBar(
                                  content: Text(
                                    'Kata #${word.idx} diperbaiki menjadi "$newText"',
                                  ),
                                ),
                              );
                            }
                          },
                  ),
                ),
                const SizedBox(height: CfSpace.s3),

                // Tombol Hapus / Sembunyikan Kata (FR-65)
                SizedBox(
                  width: double.infinity,
                  child: CfButton.secondary(
                    label: isDeleted
                        ? 'Tampilkan Kembali Kata Ini'
                        : 'Sembunyikan Kata dari Subtitle',
                    icon: isDeleted ? LucideIcons.eye : LucideIcons.eyeOff,
                    onPressed: isSaving
                        ? null
                        : () async {
                            setDialogState(() => isSaving = true);
                            await updateClipWordOverride(
                              ref,
                              clip.id,
                              CaptionOverride(
                                idx: word.idx,
                                delete: !isDeleted,
                              ),
                            );
                            if (context.mounted) {
                              Navigator.of(dialogCtx).pop();
                              ScaffoldMessenger.of(context).showSnackBar(
                                SnackBar(
                                  content: Text(
                                    isDeleted
                                        ? 'Kata #${word.idx} ditampilkan kembali'
                                        : 'Kata #${word.idx} disembunyikan dari subtitle',
                                  ),
                                ),
                              );
                            }
                          },
                  ),
                ),
                const SizedBox(height: CfSpace.s3),

                // Tombol Sisipkan Kata Baru Setelah Ini (FR-65)
                SizedBox(
                  width: double.infinity,
                  child: OutlinedButton.icon(
                    style: OutlinedButton.styleFrom(
                      foregroundColor: CfColors.brand,
                      side: const BorderSide(color: CfColors.brand),
                      padding: const EdgeInsets.symmetric(vertical: 10),
                    ),
                    icon: const Icon(LucideIcons.plus, size: 14),
                    label: const Text(
                      'Sisipkan Kata Baru Setelah Ini',
                      style: TextStyle(fontSize: 12),
                    ),
                    onPressed: () {
                      Navigator.of(dialogCtx).pop();
                      _showAddWordDialog(
                        context,
                        ref,
                        clip,
                        allWords ?? [word],
                        defaultAfterIdx: word.idx,
                      );
                    },
                  ),
                ),
                const SizedBox(height: CfSpace.s4),
                const Divider(color: CfColors.border),
                const SizedBox(height: CfSpace.s3),

                // Batas Klip (Trim In / Trim Out - FR-46)
                const Text(
                  'Atur Batas Potongan Klip (FR-46):',
                  style: TextStyle(
                    color: CfColors.textPrimary,
                    fontSize: 13,
                    fontWeight: FontWeight.w500,
                  ),
                ),
                const SizedBox(height: 6),
                Row(
                  children: [
                    Expanded(
                      child: OutlinedButton.icon(
                        style: OutlinedButton.styleFrom(
                          foregroundColor: CfColors.brand,
                          side: const BorderSide(color: CfColors.brand),
                          padding: const EdgeInsets.symmetric(vertical: 10),
                        ),
                        icon: const Icon(LucideIcons.arrowLeftToLine, size: 14),
                        label: const Text(
                          'Trim Awal',
                          style: TextStyle(fontSize: 12),
                        ),
                        onPressed: () async {
                          await trimClipBoundaries(
                            ref,
                            clip.id,
                            startMs: word.startMs,
                          );
                          onSeekWord?.call(word.startMs);
                          if (context.mounted) {
                            Navigator.of(dialogCtx).pop();
                            ScaffoldMessenger.of(context).showSnackBar(
                              SnackBar(
                                content: Text(
                                  'Batas awal klip disetel ke ${(word.startMs / 1000).toStringAsFixed(2)}s',
                                ),
                              ),
                            );
                          }
                        },
                      ),
                    ),
                    const SizedBox(width: 8),
                    Expanded(
                      child: OutlinedButton.icon(
                        style: OutlinedButton.styleFrom(
                          foregroundColor: CfColors.brand,
                          side: const BorderSide(color: CfColors.brand),
                          padding: const EdgeInsets.symmetric(vertical: 10),
                        ),
                        icon: const Icon(
                          LucideIcons.arrowRightToLine,
                          size: 14,
                        ),
                        label: const Text(
                          'Trim Akhir',
                          style: TextStyle(fontSize: 12),
                        ),
                        onPressed: () async {
                          await trimClipBoundaries(
                            ref,
                            clip.id,
                            endMs: word.endMs,
                          );
                          if (context.mounted) {
                            Navigator.of(dialogCtx).pop();
                            ScaffoldMessenger.of(context).showSnackBar(
                              SnackBar(
                                content: Text(
                                  'Batas akhir klip disetel ke ${(word.endMs / 1000).toStringAsFixed(2)}s',
                                ),
                              ),
                            );
                          }
                        },
                      ),
                    ),
                  ],
                ),
                const SizedBox(height: 8),
                SizedBox(
                  width: double.infinity,
                  child: TextButton.icon(
                    icon: const Icon(
                      LucideIcons.play,
                      size: 14,
                      color: CfColors.selection,
                    ),
                    label: const Text(
                      'Putar Video dari Detik Ini',
                      style: TextStyle(color: CfColors.selection, fontSize: 12),
                    ),
                    onPressed: () {
                      onSeekWord?.call(word.startMs);
                      Navigator.of(dialogCtx).pop();
                    },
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

/// Card AI Creative Director & Motion Co-Pilot (PRD v3.0 §11 & §12.2).
class _ClipMotionDirectorCard extends ConsumerStatefulWidget {
  const _ClipMotionDirectorCard({
    required this.clip,
    this.onMotionPlanUpdated,
    this.onGamingTranscriptApplied,
    this.onApplyStyleToAll,
    this.candidateCount = 0,
    this.isBatchMotion = false,
    this.batchMotionDone = 0,
    this.batchMotionTotal = 0,
  });

  final Clip clip;
  final void Function(Map<String, dynamic> plan, String? previewPath)?
  onMotionPlanUpdated;

  /// Setelah filter transcript gaming: update Live + bake ulang Preview Motion.
  final void Function(Map<String, dynamic> editSpec)? onGamingTranscriptApplied;

  /// Satu klik: generate gaya terpilih untuk semua kandidat.
  final VoidCallback? onApplyStyleToAll;
  final int candidateCount;
  final bool isBatchMotion;
  final int batchMotionDone;
  final int batchMotionTotal;

  @override
  ConsumerState<_ClipMotionDirectorCard> createState() =>
      _ClipMotionDirectorCardState();
}

class _ClipMotionDirectorCardState
    extends ConsumerState<_ClipMotionDirectorCard> {
  bool _isGenerating = false;
  bool _isCancellingMotion = false;
  bool _isRevising = false;
  bool _isFilteringTranscript = false;
  String? _selectedBeatId;
  Map<String, dynamic>? _generatedPlan;
  String? _activeMotionTaskId;
  CancelToken? _motionCancelToken;
  final TextEditingController _reviseController = TextEditingController();

  @override
  void dispose() {
    _motionCancelToken?.cancel('disposed');
    _reviseController.dispose();
    super.dispose();
  }

  Future<void> _handleCancelMotion() async {
    if (!_isGenerating || _isCancellingMotion) return;
    final tid = _activeMotionTaskId;
    setState(() => _isCancellingMotion = true);
    await cancelClipMotionPlan(ref, widget.clip.id, taskId: tid);
    _motionCancelToken?.cancel('user_cancelled');
  }

  @override
  void didUpdateWidget(covariant _ClipMotionDirectorCard oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.clip.id != widget.clip.id) {
      _generatedPlan = null;
      _selectedBeatId = null;
    }
  }

  Future<void> _handleGamingTranscriptMode(GamingTranscriptMode mode) async {
    if (_isFilteringTranscript || _isGenerating) return;
    setState(() => _isFilteringTranscript = true);
    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(
        content: Text(
          mode == GamingTranscriptMode.gamerOnly
              ? 'Memfilter dialog in-game dari caption…'
              : 'Mengaktifkan caption gamer + suara game…',
        ),
        duration: const Duration(seconds: 2),
        backgroundColor: CfColors.surfaceHigh,
      ),
    );
    try {
      final res = await applyGamingTranscriptFilter(ref, widget.clip.id, mode);
      if (!mounted) return;
      if (res == null) {
        ScaffoldMessenger.of(context).showSnackBar(
          const SnackBar(
            content: Text('Gagal memfilter transcript gaming.'),
            backgroundColor: CfColors.error,
          ),
        );
        return;
      }
      final drop =
          (res['drop_word_idxs'] as List?)
              ?.map((e) => (e as num?)?.toInt())
              .whereType<int>()
              .toList() ??
          const <int>[];
      final gl = GamingLayout.fromEditSpec(widget.clip.editSpec).copyWith(
        transcriptMode: mode,
        dropWordIdxs: mode == GamingTranscriptMode.gamerOnly ? drop : const [],
      );
      final spec = {
        ...?widget.clip.editSpec,
        'crop_mode': 'gaming',
        'gaming_layout': gl.toJson(),
      };
      widget.onGamingTranscriptApplied?.call(spec);
      final n = (res['dropped'] as num?)?.toInt() ?? drop.length;
      final partial = res['partial'] == true;
      final engine = res['engine']?.toString() ?? '';
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          content: Text(
            mode == GamingTranscriptMode.gamerOnly
                ? (partial
                      ? 'Mode gamer saja disimpan, filter AI belum selesai — coba lagi.'
                      : (n > 0
                            ? 'Dialog game dibuang ($n kata, $engine). Live + Motion diperbarui.'
                            : 'Tidak ada dialog game terdeteksi ($engine).'))
                : 'Caption menampilkan gamer + suara game.',
          ),
          duration: const Duration(seconds: 3),
          backgroundColor: partial ? CfColors.error : CfColors.brand,
        ),
      );
    } finally {
      if (mounted) setState(() => _isFilteringTranscript = false);
    }
  }

  Future<void> _handleGenerateMotion() async {
    final tid = newClientTaskId('motion_${widget.clip.id}');
    final token = CancelToken();
    setState(() {
      _isGenerating = true;
      _isCancellingMotion = false;
      _activeMotionTaskId = tid;
      _motionCancelToken = token;
    });
    try {
      final res = await generateClipMotionPlan(
        ref,
        widget.clip.id,
        taskId: tid,
        cancelToken: token,
      );
      if (token.isCancelled || _isCancellingMotion) return;
      if (mounted) {
        if (res != null && res['plan'] != null) {
          final plan = res['plan'] as Map<String, dynamic>;
          setState(() => _generatedPlan = plan);
          final previewPath = res['preview_url'] as String?;
          widget.onMotionPlanUpdated?.call(plan, previewPath);
          final engine = plan['director_engine'] ?? 'Gemini AI';
          final tier = plan['director_tier'] ?? 'cloud_primary';
          final beats = (plan['beats'] as List<dynamic>?)?.length ?? 0;
          final theme = (plan['canvas_theme'] ?? 'Clean Studio')
              .toString()
              .replaceAll('THEME_', '')
              .replaceAll('_', ' ');

          final tierPrefix = tier == 'cloud_primary'
              ? '$engine'
              : tier == 'cloud_fallback'
              ? 'Fallback $engine'
              : tier == 'local'
              ? 'Lokal $engine'
              : 'Rule-based';

          ScaffoldMessenger.of(context).showSnackBar(
            SnackBar(
              content: Row(
                children: [
                  const Icon(
                    LucideIcons.sparkles,
                    color: Colors.greenAccent,
                    size: 18,
                  ),
                  const SizedBox(width: 8),
                  Expanded(
                    child: Text(
                      'Motion plan dibuat ($tierPrefix): $beats beat, tema $theme.',
                    ),
                  ),
                ],
              ),
              backgroundColor: CfColors.surfaceHigh,
              duration: const Duration(seconds: 4),
            ),
          );
        } else {
          await showTaskFailureDialog(
            context,
            report: TaskFailureReport.fromException(
              whatFailed: 'Generate AI Motion Gagal',
              clipLabel: widget.clip.title ?? widget.clip.id,
              stage: 'AI Motion Director',
              error: 'Respons kosong dari server saat merancang motion.',
            ),
            onRetry: _handleGenerateMotion,
          );
        }
      }
    } catch (e) {
      if (!mounted) return;
      if ((e is ApiException && e.isCancelled) || _isCancellingMotion) {
        ScaffoldMessenger.of(context).showSnackBar(
          const SnackBar(
            content: Text(
              'Generate AI Motion dibatalkan. Hasil sebelumnya dipertahankan.',
            ),
            backgroundColor: CfColors.surfaceHigh,
            duration: Duration(seconds: 3),
          ),
        );
      } else {
        await showTaskFailureDialog(
          context,
          report: TaskFailureReport.fromException(
            whatFailed: 'Generate AI Motion Gagal',
            clipLabel: widget.clip.title ?? widget.clip.id,
            stage: 'AI Motion Director',
            error: e,
          ),
          onRetry: _handleGenerateMotion,
        );
      }
    } finally {
      if (mounted) {
        setState(() {
          _isGenerating = false;
          _isCancellingMotion = false;
        });
      }
    }
  }

  Future<void> _handleReviseBeat(String beatId) async {
    final text = _reviseController.text.trim();
    if (text.isEmpty) return;

    setState(() => _isRevising = true);
    try {
      final res = await reviseClipBeat(ref, widget.clip.id, beatId, text);
      if (mounted) {
        if (res != null) {
          _reviseController.clear();
          final previewPath = res['preview_url'] as String?;
          final plan = (res['plan'] is Map)
              ? (res['plan'] as Map<String, dynamic>)
              : (_generatedPlan ?? widget.clip.motionSpec);
          if (plan != null) {
            setState(() => _generatedPlan = plan);
            widget.onMotionPlanUpdated?.call(plan, previewPath);
          }
          if (!mounted) return;
          ScaffoldMessenger.of(context).showSnackBar(
            SnackBar(
              content: Text('Beat $beatId berhasil direvisi: "$text"'),
              backgroundColor: CfColors.surfaceHigh,
            ),
          );
        } else {
          ScaffoldMessenger.of(context).showSnackBar(
            const SnackBar(
              content: Text('Gagal merevisi beat. Silakan coba lagi.'),
              backgroundColor: CfColors.error,
            ),
          );
        }
      }
    } finally {
      if (mounted) setState(() => _isRevising = false);
    }
  }

  Future<void> _handleSaveBeatAsTemplate(Map<String, dynamic> beatMap) async {
    final beatId = beatMap['beat_id'] ?? 'beat';
    final family =
        beatMap['family']?.toString() ??
        beatMap['camera']?.toString() ??
        'portrait_broll_duotone';
    final name = 'Template $family ($beatId)';
    final signature = '${family}_${DateTime.now().millisecondsSinceEpoch}';

    try {
      final client = ref.read(apiClientProvider);
      await client.post(
        '/api/v1/motion/templates',
        data: {
          'name': name,
          'signature': signature,
          'family': family,
          'status': 'saved',
          'slots': beatMap['slots'] ?? {},
          'custom': beatMap['custom'] ?? {},
          'axes': beatMap['axes'] ?? {},
        },
      );
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text('🎉 Berhasil menyimpan $name ke Library Template!'),
            backgroundColor: CfColors.brand,
          ),
        );
      }
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text('Gagal menyimpan template: $e'),
            backgroundColor: CfColors.error,
          ),
        );
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final motion = _generatedPlan ?? widget.clip.motionSpec;
    final hasPlan = motion != null && motion['beats'] is List;
    final beats = hasPlan ? (motion['beats'] as List<dynamic>) : <dynamic>[];
    final theme = motion?['canvas_theme']?.toString() ?? 'THEME_CLEAN_STUDIO';
    final engine = motion?['director_engine']?.toString() ?? 'Gemini';
    final tier = motion?['director_tier']?.toString() ?? 'cloud_primary';

    final badgeLabel = tier == 'cloud_primary'
        ? engine
        : tier == 'cloud_fallback'
        ? 'Fallback: $engine'
        : tier == 'local'
        ? 'Lokal: $engine'
        : 'Rule-based';

    final badgeColor = tier == 'cloud_primary'
        ? CfColors.brand
        : tier == 'cloud_fallback'
        ? Colors.cyanAccent
        : tier == 'local'
        ? Colors.orangeAccent
        : CfColors.textSecondary;

    return _InspectorSection(
      id: 'motion',
      icon: LucideIcons.clapperboard,
      title: 'AI Motion Director',
      badge: hasPlan ? badgeLabel : null,
      badgeColor: badgeColor,
      highlight: hasPlan,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (!hasPlan) ...[
            const Text(
              'Rancang tema kanvas, framing kamera, gaya subtitle, dan SFX per beat dengan AI.',
              style: TextStyle(color: CfColors.textSecondary, fontSize: 11),
            ),
            const SizedBox(height: CfSpace.s3),
            ClipStylePicker(
              enabled:
                  !_isGenerating &&
                  !_isFilteringTranscript &&
                  !widget.isBatchMotion,
              onGamingTranscriptModeChanged: _handleGamingTranscriptMode,
            ),
            if (widget.onApplyStyleToAll != null &&
                widget.candidateCount > 1) ...[
              const SizedBox(height: CfSpace.s2),
              SizedBox(
                width: double.infinity,
                child: OutlinedButton.icon(
                  style: OutlinedButton.styleFrom(
                    foregroundColor: CfColors.brand,
                    side: const BorderSide(color: CfColors.brand),
                    padding: const EdgeInsets.symmetric(vertical: 10),
                    shape: RoundedRectangleBorder(borderRadius: CfRadius.bMd),
                  ),
                  icon: widget.isBatchMotion
                      ? const SizedBox(
                          width: 14,
                          height: 14,
                          child: CircularProgressIndicator(strokeWidth: 2),
                        )
                      : const Icon(LucideIcons.layers, size: 15),
                  label: Text(
                    widget.isBatchMotion
                        ? 'Menerapkan ke semua… ${widget.batchMotionDone + 1}/${widget.batchMotionTotal}'
                        : 'Terapkan gaya ke semua (${widget.candidateCount} klip)',
                    style: const TextStyle(
                      fontWeight: FontWeight.bold,
                      fontSize: 12,
                    ),
                  ),
                  onPressed:
                      (_isGenerating ||
                          _isFilteringTranscript ||
                          widget.isBatchMotion)
                      ? null
                      : widget.onApplyStyleToAll,
                ),
              ),
            ],
            const SizedBox(height: CfSpace.s3),
            SizedBox(
              width: double.infinity,
              child: ElevatedButton.icon(
                style: ElevatedButton.styleFrom(
                  backgroundColor: CfColors.brand,
                  foregroundColor: Colors.black,
                  padding: const EdgeInsets.symmetric(vertical: 10),
                  shape: RoundedRectangleBorder(borderRadius: CfRadius.bMd),
                ),
                icon: _isGenerating
                    ? const SizedBox(
                        width: 14,
                        height: 14,
                        child: CircularProgressIndicator(
                          strokeWidth: 2,
                          color: Colors.black,
                        ),
                      )
                    : const Icon(LucideIcons.sparkles, size: 15),
                label: Text(
                  _isGenerating
                      ? 'Merancang motion dengan AI...'
                      : 'Generate AI Motion',
                  style: const TextStyle(
                    fontWeight: FontWeight.bold,
                    fontSize: 12,
                  ),
                ),
                onPressed: (_isGenerating || widget.isBatchMotion)
                    ? null
                    : _handleGenerateMotion,
              ),
            ),
            if (_isGenerating) ...[
              const SizedBox(height: CfSpace.s3),
              MotionGenerationProgress(
                clipId: widget.clip.id,
                taskId: _activeMotionTaskId,
                onCancel: _handleCancelMotion,
                isCancelling: _isCancellingMotion,
              ),
            ],
          ] else ...[
            Container(
              padding: const EdgeInsets.all(CfSpace.s3),
              decoration: BoxDecoration(
                color: CfColors.surfaceRaised,
                borderRadius: CfRadius.bMd,
                border: Border.all(color: CfColors.border),
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Row(
                    children: [
                      const Icon(
                        LucideIcons.palette,
                        size: 13,
                        color: CfColors.brand,
                      ),
                      const SizedBox(width: 6),
                      Expanded(
                        child: Text(
                          theme.replaceAll('THEME_', '').replaceAll('_', ' '),
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: const TextStyle(
                            color: CfColors.textPrimary,
                            fontSize: 12,
                            fontWeight: FontWeight.bold,
                          ),
                        ),
                      ),
                      const SizedBox(width: 6),
                      Text(
                        '${beats.length} beat',
                        style: const TextStyle(
                          color: CfColors.textSecondary,
                          fontSize: 11,
                          fontFamily: 'monospace',
                        ),
                      ),
                    ],
                  ),
                  const SizedBox(height: 8),
                  Wrap(
                    spacing: 6,
                    runSpacing: 4,
                    children: beats.map((b) {
                      final bMap = b as Map<String, dynamic>;
                      final bId = bMap['beat_id'] ?? 'beat';
                      final displayName = motionBeatLabel(bMap);
                      final isSelected = _selectedBeatId == bId;

                      return InkWell(
                        onTap: () {
                          setState(() {
                            _selectedBeatId = isSelected ? null : bId;
                          });
                        },
                        child: Container(
                          padding: const EdgeInsets.symmetric(
                            horizontal: 6,
                            vertical: 3,
                          ),
                          decoration: BoxDecoration(
                            color: isSelected
                                ? CfColors.brand.withValues(alpha: 0.25)
                                : CfColors.surface,
                            borderRadius: BorderRadius.circular(4),
                            border: Border.all(
                              color: isSelected
                                  ? CfColors.brand
                                  : CfColors.border,
                            ),
                          ),
                          child: Text(
                            '$bId · $displayName',
                            style: TextStyle(
                              color: isSelected
                                  ? CfColors.brand
                                  : CfColors.textSecondary,
                              fontSize: 10,
                              fontWeight: isSelected
                                  ? FontWeight.bold
                                  : FontWeight.normal,
                            ),
                          ),
                        ),
                      );
                    }).toList(),
                  ),
                  if (_selectedBeatId != null) ...[
                    const SizedBox(height: 8),
                    Builder(
                      builder: (context) {
                        final selectedBeatMap = beats
                            .cast<Map<String, dynamic>?>()
                            .firstWhere(
                              (b) => b?['beat_id'] == _selectedBeatId,
                              orElse: () => null,
                            );
                        if (selectedBeatMap == null) {
                          return const SizedBox.shrink();
                        }

                        final why = selectedBeatMap['why']?.toString();
                        final repairs =
                            (selectedBeatMap['repairs_applied']
                                as List<dynamic>?) ??
                            [];

                        return Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            if (why != null && why.isNotEmpty) ...[
                              Container(
                                width: double.infinity,
                                padding: const EdgeInsets.all(6),
                                margin: const EdgeInsets.only(bottom: 6),
                                decoration: BoxDecoration(
                                  color: CfColors.surface,
                                  borderRadius: BorderRadius.circular(4),
                                  border: Border.all(color: CfColors.border),
                                ),
                                child: Text(
                                  'Konsep: $why',
                                  style: const TextStyle(
                                    color: CfColors.textSecondary,
                                    fontSize: 10,
                                    fontStyle: FontStyle.italic,
                                  ),
                                ),
                              ),
                            ],
                            if (repairs.isNotEmpty) ...[
                              Padding(
                                padding: const EdgeInsets.only(bottom: 6),
                                child: Wrap(
                                  spacing: 4,
                                  runSpacing: 2,
                                  children: repairs
                                      .map(
                                        (r) => Container(
                                          padding: const EdgeInsets.symmetric(
                                            horizontal: 4,
                                            vertical: 2,
                                          ),
                                          decoration: BoxDecoration(
                                            color: CfColors.brand.withValues(
                                              alpha: 0.15,
                                            ),
                                            borderRadius: BorderRadius.circular(
                                              3,
                                            ),
                                          ),
                                          child: Text(
                                            '$r',
                                            style: const TextStyle(
                                              color: CfColors.brand,
                                              fontSize: 9,
                                            ),
                                          ),
                                        ),
                                      )
                                      .toList(),
                                ),
                              ),
                            ],
                            SizedBox(
                              width: double.infinity,
                              child: OutlinedButton.icon(
                                icon: const Icon(
                                  LucideIcons.bookmarkPlus,
                                  size: 12,
                                ),
                                label: const Text(
                                  'Simpan Beat ke Library Template',
                                  style: TextStyle(fontSize: 10),
                                ),
                                style: OutlinedButton.styleFrom(
                                  padding: const EdgeInsets.symmetric(
                                    horizontal: 6,
                                    vertical: 6,
                                  ),
                                  side: const BorderSide(
                                    color: CfColors.border,
                                  ),
                                ),
                                onPressed: () =>
                                    _handleSaveBeatAsTemplate(selectedBeatMap),
                              ),
                            ),
                            const SizedBox(height: 6),
                          ],
                        );
                      },
                    ),
                    Row(
                      children: [
                        Expanded(
                          child: TextField(
                            controller: _reviseController,
                            style: const TextStyle(
                              color: CfColors.textPrimary,
                              fontSize: 11,
                            ),
                            decoration: InputDecoration(
                              hintText: 'Instruksi revisi $_selectedBeatId...',
                              hintStyle: const TextStyle(
                                color: CfColors.textTertiary,
                                fontSize: 11,
                              ),
                              isDense: true,
                              contentPadding: const EdgeInsets.symmetric(
                                horizontal: 8,
                                vertical: 6,
                              ),
                              filled: true,
                              fillColor: CfColors.surface,
                              border: OutlineInputBorder(
                                borderRadius: BorderRadius.circular(4),
                                borderSide: const BorderSide(
                                  color: CfColors.border,
                                ),
                              ),
                            ),
                          ),
                        ),
                        const SizedBox(width: 6),
                        ElevatedButton(
                          style: ElevatedButton.styleFrom(
                            backgroundColor: CfColors.brand,
                            foregroundColor: Colors.black,
                            padding: const EdgeInsets.symmetric(
                              horizontal: 8,
                              vertical: 8,
                            ),
                            minimumSize: Size.zero,
                          ),
                          onPressed: _isRevising
                              ? null
                              : () => _handleReviseBeat(_selectedBeatId!),
                          child: _isRevising
                              ? const SizedBox(
                                  width: 12,
                                  height: 12,
                                  child: CircularProgressIndicator(
                                    strokeWidth: 2,
                                  ),
                                )
                              : const Text(
                                  'Revisi',
                                  style: TextStyle(
                                    fontSize: 11,
                                    fontWeight: FontWeight.bold,
                                  ),
                                ),
                        ),
                      ],
                    ),
                  ],
                ],
              ),
            ),
            const SizedBox(height: CfSpace.s2),
            const Row(
              children: [
                Icon(LucideIcons.info, size: 12, color: CfColors.textTertiary),
                SizedBox(width: 6),
                Expanded(
                  child: Text(
                    'Hasil motion diputar di pane Preview Motion. Pilih beat untuk merevisinya.',
                    style: TextStyle(
                      color: CfColors.textTertiary,
                      fontSize: 10.5,
                    ),
                  ),
                ),
              ],
            ),
            const SizedBox(height: CfSpace.s3),
            ClipStylePicker(
              enabled:
                  !_isGenerating &&
                  !_isFilteringTranscript &&
                  !widget.isBatchMotion,
              onGamingTranscriptModeChanged: _handleGamingTranscriptMode,
            ),
            if (widget.onApplyStyleToAll != null &&
                widget.candidateCount > 1) ...[
              const SizedBox(height: CfSpace.s2),
              SizedBox(
                width: double.infinity,
                child: OutlinedButton.icon(
                  style: OutlinedButton.styleFrom(
                    foregroundColor: CfColors.brand,
                    side: const BorderSide(color: CfColors.brand),
                    padding: const EdgeInsets.symmetric(vertical: 10),
                    shape: RoundedRectangleBorder(borderRadius: CfRadius.bMd),
                  ),
                  icon: widget.isBatchMotion
                      ? const SizedBox(
                          width: 14,
                          height: 14,
                          child: CircularProgressIndicator(strokeWidth: 2),
                        )
                      : const Icon(LucideIcons.layers, size: 15),
                  label: Text(
                    widget.isBatchMotion
                        ? 'Menerapkan ke semua… ${widget.batchMotionDone + 1}/${widget.batchMotionTotal}'
                        : 'Terapkan gaya ke semua (${widget.candidateCount} klip)',
                    style: const TextStyle(
                      fontWeight: FontWeight.bold,
                      fontSize: 12,
                    ),
                  ),
                  onPressed:
                      (_isGenerating ||
                          _isFilteringTranscript ||
                          widget.isBatchMotion)
                      ? null
                      : widget.onApplyStyleToAll,
                ),
              ),
            ],
            const SizedBox(height: CfSpace.s3),
            CfButton.secondary(
              label: _isGenerating ? 'Memperbarui...' : 'Generate Ulang',
              icon: LucideIcons.refreshCw,
              onPressed: (_isGenerating || widget.isBatchMotion)
                  ? null
                  : _handleGenerateMotion,
            ),
            if (_isGenerating) ...[
              const SizedBox(height: CfSpace.s3),
              MotionGenerationProgress(
                clipId: widget.clip.id,
                taskId: _activeMotionTaskId,
                onCancel: _handleCancelMotion,
                isCancelling: _isCancellingMotion,
              ),
            ],
          ],
        ],
      ),
    );
  }
}

/// Pengaturan Gaya Caption Auto-CapCut di Inspektor Klip (PRD §16.1)
class _ClipCaptionSettingsCard extends ConsumerStatefulWidget {
  const _ClipCaptionSettingsCard({required this.clip});

  final Clip clip;

  @override
  ConsumerState<_ClipCaptionSettingsCard> createState() =>
      _ClipCaptionSettingsCardState();
}

class _ClipCaptionSettingsCardState
    extends ConsumerState<_ClipCaptionSettingsCard> {
  late String _preset;
  late String _activeColor;
  late double _positionY;
  late bool _uppercase;
  late String _animation;
  late int _wordsPerPage;
  bool _isSaving = false;

  @override
  void initState() {
    super.initState();
    _initFromClip();
  }

  void _initFromClip() {
    final cap =
        widget.clip.editSpec?['captions'] as Map<String, dynamic>? ?? {};
    _preset = cap['preset'] as String? ?? 'futuristic';
    _activeColor = cap['active_word_color'] as String? ?? '#FFE600';
    _positionY = (cap['position_y'] as num?)?.toDouble() ?? 0.72;
    _uppercase = cap['uppercase'] as bool? ?? true;
    _animation = cap['animation'] as String? ?? 'pop';
    _wordsPerPage = (cap['words_per_page'] as num?)?.toInt() ?? 3;
  }

  void _notifyPreviewChanged() {
    ref
        .read(activeCaptionPreviewProvider.notifier)
        .setSpec(
          widget.clip.id,
          CaptionEditSpec(
            preset: _preset,
            activeWordColor: _activeColor,
            positionY: _positionY,
            uppercase: _uppercase,
            animation: _animation,
            wordsPerPage: _wordsPerPage,
          ),
        );
  }

  @override
  void didUpdateWidget(covariant _ClipCaptionSettingsCard oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.clip.id != widget.clip.id ||
        oldWidget.clip.editSpec != widget.clip.editSpec) {
      _initFromClip();
    }
  }

  Future<void> _handleSave() async {
    setState(() => _isSaving = true);
    try {
      final spec = CaptionEditSpec(
        preset: _preset,
        activeWordColor: _activeColor,
        positionY: _positionY,
        uppercase: _uppercase,
        animation: _animation,
        wordsPerPage: _wordsPerPage,
      );
      final cap = await updateClipCaptionSettings(ref, widget.clip.id, spec);
      final ok = cap.ok;
      if (ok) {
        // Pertahankan spec di provider preview agar UI tidak revert/berkedip ke default
        ref
            .read(activeCaptionPreviewProvider.notifier)
            .setSpec(widget.clip.id, spec);
      }
      if (mounted) {
        if (ok) {
          ScaffoldMessenger.of(context).showSnackBar(
            const SnackBar(
              content: Row(
                children: [
                  Icon(
                    LucideIcons.checkCircle2,
                    color: Colors.greenAccent,
                    size: 18,
                  ),
                  SizedBox(width: 8),
                  Text('Gaya subtitle CapCut berhasil disimpan ke klip!'),
                ],
              ),
              backgroundColor: CfColors.surfaceHigh,
              duration: Duration(seconds: 2),
            ),
          );
        } else {
          ScaffoldMessenger.of(context).showSnackBar(
            const SnackBar(
              content: Text('Gagal menyimpan pengaturan subtitle.'),
              backgroundColor: CfColors.error,
            ),
          );
        }
      }
    } finally {
      if (mounted) setState(() => _isSaving = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final colorOptions = [
      {
        'name': 'Kuning Neon',
        'hex': '#FFE600',
        'color': const Color(0xFFFFE600),
      },
      {
        'name': 'Cyan Listrik',
        'hex': '#00F0FF',
        'color': const Color(0xFF00F0FF),
      },
      {
        'name': 'Merah Membara',
        'hex': '#FF3B30',
        'color': const Color(0xFFFF3B30),
      },
      {
        'name': 'Hijau Stabilo',
        'hex': '#00FF66',
        'color': const Color(0xFF00FF66),
      },
      {
        'name': 'Putih Bersih',
        'hex': '#FFFFFF',
        'color': const Color(0xFFFFFFFF),
      },
    ];

    final presetOptions = [
      {'id': 'mozi_opus', 'name': 'Mozi Opus'},
      {'id': 'burn_text', 'name': 'Burn Text'},
      {'id': 'dramatic_bangers', 'name': 'Dramatic Bangers'},
      {'id': 'golden_words', 'name': 'Golden Words'},
      {'id': 'artistic', 'name': 'Artistic'},
      {'id': 'fill_block', 'name': 'Fill Block'},
      {'id': 'popping', 'name': 'Popping'},
      {'id': 'futuristic', 'name': 'Futuristic (CapCut Pop)'},
      {'id': 'classical', 'name': 'Classical'},
      {'id': 'classical_v2', 'name': 'Classical V2'},
      {'id': 'rapid_modern', 'name': 'Rapid Modern'},
      {'id': 'virality', 'name': 'Virality'},
      {'id': 'movie', 'name': 'Movie'},
      {'id': 'oldy', 'name': 'Oldy'},
      {'id': 'bold_bounce', 'name': 'Bold Bounce'},
      {'id': 'classic_clean', 'name': 'Classic Clean'},
      {'id': 'highlight_box', 'name': 'Highlight Box'},
      {'id': 'minimal_sub', 'name': 'Minimal Sub'},
    ];
    final currentPreset = presetOptions.any((opt) => opt['id'] == _preset)
        ? _preset
        : 'futuristic';

    return _InspectorSection(
      id: 'captions',
      icon: LucideIcons.subtitles,
      title: 'Gaya Subtitle',
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          // 1. Preset Gaya Subtitle
          const Text(
            'Preset',
            style: TextStyle(
              color: CfColors.textSecondary,
              fontSize: 12,
              fontWeight: FontWeight.w500,
            ),
          ),
          const SizedBox(height: 6),
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 10),
            decoration: BoxDecoration(
              color: CfColors.surfaceRaised,
              borderRadius: CfRadius.bSm,
              border: Border.all(color: CfColors.border),
            ),
            child: DropdownButtonHideUnderline(
              child: DropdownButton<String>(
                value: currentPreset,
                isExpanded: true,
                dropdownColor: CfColors.surfaceHigh,
                items: presetOptions.map((opt) {
                  return DropdownMenuItem<String>(
                    value: opt['id'],
                    child: Text(
                      opt['name']!,
                      style: const TextStyle(
                        color: CfColors.textPrimary,
                        fontSize: 13,
                      ),
                    ),
                  );
                }).toList(),
                onChanged: (val) {
                  if (val != null) {
                    setState(() {
                      _preset = val;
                      if (val == 'bold_bounce') {
                        _activeColor = '#00F0FF';
                      } else if (val == 'highlight_box') {
                        _activeColor = '#00FF66';
                      } else if (val == 'classic_clean' ||
                          val == 'minimal_sub') {
                        _activeColor = '#FFFFFF';
                      } else {
                        _activeColor = '#FFE600';
                      }
                    });
                    _notifyPreviewChanged();
                  }
                },
              ),
            ),
          ),
          const SizedBox(height: CfSpace.s3),

          // 2. Warna Kata Aktif (Active Word Color)
          const Text(
            'Warna kata aktif',
            style: TextStyle(
              color: CfColors.textSecondary,
              fontSize: 12,
              fontWeight: FontWeight.w500,
            ),
          ),
          const SizedBox(height: 8),
          Wrap(
            spacing: 10,
            runSpacing: 8,
            children: colorOptions.map((c) {
              final isSelected =
                  _activeColor.toUpperCase() ==
                  c['hex'].toString().toUpperCase();
              return GestureDetector(
                onTap: () {
                  setState(() => _activeColor = c['hex'] as String);
                  _notifyPreviewChanged();
                },
                child: Container(
                  width: 28,
                  height: 28,
                  decoration: BoxDecoration(
                    color: c['color'] as Color,
                    shape: BoxShape.circle,
                    border: Border.all(
                      color: isSelected ? Colors.white : Colors.transparent,
                      width: 2.5,
                    ),
                    boxShadow: isSelected
                        ? [
                            BoxShadow(
                              color: (c['color'] as Color).withValues(
                                alpha: 0.6,
                              ),
                              blurRadius: 8,
                            ),
                          ]
                        : null,
                  ),
                  child: isSelected
                      ? const Icon(
                          LucideIcons.check,
                          size: 16,
                          color: Colors.black,
                        )
                      : null,
                ),
              );
            }).toList(),
          ),
          const SizedBox(height: CfSpace.s4),

          // 3. Posisi Vertikal Y (Zona Aman Shorts 0.72)
          Row(
            children: [
              const Expanded(
                child: Text(
                  'Posisi vertikal',
                  style: TextStyle(
                    color: CfColors.textSecondary,
                    fontSize: 12,
                    fontWeight: FontWeight.w500,
                  ),
                ),
              ),
              Text(
                '${(_positionY * 100).toInt()}%${_positionY == 0.72 ? ' · zona aman' : ''}',
                style: const TextStyle(
                  color: CfColors.selection,
                  fontSize: 12,
                  fontWeight: FontWeight.bold,
                  fontFamily: 'monospace',
                ),
              ),
            ],
          ),
          Slider(
            value: _positionY,
            min: 0.50,
            max: 0.90,
            divisions: 40,
            activeColor: CfColors.brand,
            inactiveColor: CfColors.surfaceRaised,
            onChanged: (val) {
              setState(() => _positionY = double.parse(val.toStringAsFixed(2)));
              _notifyPreviewChanged();
            },
          ),
          const SizedBox(height: CfSpace.s2),

          // 4. Huruf Besar & Animasi
          Row(
            children: [
              Expanded(
                child: Row(
                  children: [
                    Switch(
                      value: _uppercase,
                      activeTrackColor: CfColors.brand,
                      onChanged: (val) {
                        setState(() => _uppercase = val);
                        _notifyPreviewChanged();
                      },
                    ),
                    const Expanded(
                      child: Text(
                        'ALL CAPS',
                        style: TextStyle(
                          color: CfColors.textPrimary,
                          fontSize: 12,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                    ),
                  ],
                ),
              ),
              const SizedBox(width: 8),
              Expanded(
                child: Container(
                  padding: const EdgeInsets.symmetric(horizontal: 8),
                  decoration: BoxDecoration(
                    color: CfColors.surfaceRaised,
                    borderRadius: CfRadius.bSm,
                    border: Border.all(color: CfColors.border),
                  ),
                  child: DropdownButtonHideUnderline(
                    child: DropdownButton<String>(
                      value: _animation,
                      isExpanded: true,
                      dropdownColor: CfColors.surfaceHigh,
                      items: const [
                        DropdownMenuItem(
                          value: 'pop',
                          child: Text(
                            'Animasi Pop',
                            style: TextStyle(fontSize: 12),
                          ),
                        ),
                        DropdownMenuItem(
                          value: 'bounce',
                          child: Text(
                            'Animasi Bounce',
                            style: TextStyle(fontSize: 12),
                          ),
                        ),
                        DropdownMenuItem(
                          value: 'fade',
                          child: Text(
                            'Animasi Fade',
                            style: TextStyle(fontSize: 12),
                          ),
                        ),
                        DropdownMenuItem(
                          value: 'none',
                          child: Text(
                            'Tanpa animasi',
                            style: TextStyle(fontSize: 12),
                          ),
                        ),
                      ],
                      onChanged: (val) {
                        if (val != null) {
                          setState(() => _animation = val);
                          _notifyPreviewChanged();
                        }
                      },
                    ),
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: CfSpace.s4),

          Row(
            children: [
              Expanded(
                child: CfButton.primary(
                  label: _isSaving ? 'Menyimpan...' : 'Simpan Gaya',
                  icon: LucideIcons.save,
                  onPressed: _isSaving ? null : _handleSave,
                ),
              ),
              const SizedBox(width: CfSpace.s2),
              Tooltip(
                message: 'Atur subtitle lengkap di Editor',
                child: OutlinedButton(
                  style: OutlinedButton.styleFrom(
                    foregroundColor: CfColors.textSecondary,
                    side: const BorderSide(color: CfColors.border),
                    padding: const EdgeInsets.all(12),
                    minimumSize: const Size(44, 44),
                  ),
                  onPressed: () {
                    ref
                        .read(selectedClipIdProvider.notifier)
                        .select(widget.clip.id);
                    context.go(
                      '/editor?clipId=${widget.clip.id}',
                      extra: widget.clip,
                    );
                  },
                  child: const Icon(LucideIcons.sliders, size: 16),
                ),
              ),
            ],
          ),
        ],
      ),
    );
  }
}

/// Card transkrip ucapan kata demi kata dari Whisper AI dengan mode Editor Bebas & Editor Chip (PRD §16.1 & FR-65).
class _ClipTranscriptCard extends ConsumerStatefulWidget {
  const _ClipTranscriptCard({
    required this.clip,
    required this.currentPlaybackMs,
    this.onSeekWord,
    this.onMotionPlanUpdated,
    this.onEditSpecChanged,
  });

  final Clip clip;
  final int currentPlaybackMs;
  final ValueChanged<int>? onSeekWord;
  final void Function(Map<String, dynamic> plan, String? previewPath)?
  onMotionPlanUpdated;
  final ValueChanged<Map<String, dynamic>>? onEditSpecChanged;

  @override
  ConsumerState<_ClipTranscriptCard> createState() =>
      _ClipTranscriptCardState();
}

class _ClipTranscriptCardState extends ConsumerState<_ClipTranscriptCard> {
  bool _isGenerating = false;
  bool _isGeneratingText = false;
  bool _isCancellingMotion = false;
  String? _activeMotionTaskId;
  CancelToken? _motionCancelToken;
  bool _isParagraphMode = false;
  final TextEditingController _paragraphController = TextEditingController();
  bool _isApplyingParagraph = false;

  @override
  void dispose() {
    _motionCancelToken?.cancel('disposed');
    _paragraphController.dispose();
    super.dispose();
  }

  Future<void> _handleCancelMotion() async {
    if (!_isGenerating || _isCancellingMotion) return;
    final tid = _activeMotionTaskId;
    setState(() => _isCancellingMotion = true);
    await cancelClipMotionPlan(ref, widget.clip.id, taskId: tid);
    _motionCancelToken?.cancel('user_cancelled');
  }

  String _buildFullText(
    List<TranscriptWord> words,
    List<CaptionOverride> overrides,
  ) {
    final overrideMap = {
      for (final o in overrides)
        if (o.idx != null) o.idx!: o,
    };
    final buffer = StringBuffer();
    for (int i = 0; i < words.length; i++) {
      final w = words[i];
      final o = overrideMap[w.idx];
      if (o?.delete == true) continue;
      final text = o?.text ?? w.word;
      if (buffer.isNotEmpty) buffer.write(' ');
      buffer.write(text);

      // Kata sisipan
      for (final ins in overrides.where(
        (ov) => ov.afterIdx == w.idx && ov.text != null && ov.text!.isNotEmpty,
      )) {
        buffer.write(' ');
        buffer.write(ins.text);
      }
    }
    return buffer.toString();
  }

  Future<void> _applyParagraphEdits(List<TranscriptWord> origWords) async {
    setState(() => _isApplyingParagraph = true);
    try {
      final newOverrides = paragraphOverrides(
        origWords,
        _paragraphController.text,
      );
      await applyAllWordOverrides(ref, widget.clip.id, newOverrides);
      if (mounted) {
        setState(() => _isParagraphMode = false);
        ScaffoldMessenger.of(context).showSnackBar(
          const SnackBar(
            content: Row(
              children: [
                Icon(
                  LucideIcons.checkCircle2,
                  color: Colors.greenAccent,
                  size: 18,
                ),
                SizedBox(width: 8),
                Text('Teks transkrip berhasil disinkronkan ke subtitle video!'),
              ],
            ),
            backgroundColor: CfColors.surfaceHigh,
          ),
        );
      }
    } finally {
      if (mounted) setState(() => _isApplyingParagraph = false);
    }
  }

  Future<void> _handleGenerateTextAndMotion() async {
    final tid = newClientTaskId('motion_txt_${widget.clip.id}');
    final token = CancelToken();
    setState(() {
      _isGenerating = true;
      _isGeneratingText = true;
      _isCancellingMotion = false;
      _activeMotionTaskId = tid;
      _motionCancelToken = token;
    });
    try {
      // 1. Generate Teks Judul & Hook Headline
      final textRes = await generateClipText(
        ref,
        widget.clip.id,
        cancelToken: token,
      );
      if (token.isCancelled || _isCancellingMotion) return;
      if (mounted) setState(() => _isGeneratingText = false);

      final newHook =
          textRes?['hook_headline'] as String? ?? textRes?['title'] as String?;
      if (newHook != null && newHook.trim().isNotEmpty && mounted) {
        // Segera tampilkan penanda HOOK di timeline (jangan tunggu refresh provider).
        widget.onEditSpecChanged?.call({'hook_headline': newHook.trim()});
      }

      // 2. Generate Semantic Motion Plan (Framing Kamera 1.22x, Tipografi Kinetic Slam, Foley SFX, Primitif Rive)
      final motionRes = await generateClipMotionPlan(
        ref,
        widget.clip.id,
        taskId: tid,
        cancelToken: token,
      );
      if (token.isCancelled || _isCancellingMotion) return;

      if (mounted) {
        if (textRes != null || motionRes != null) {
          final plan = motionRes?['plan'] as Map<String, dynamic>?;
          final previewPath = motionRes?['preview_url'] as String?;
          if (plan != null) {
            widget.onMotionPlanUpdated?.call(plan, previewPath);
          }
          final tier =
              textRes?['director_tier'] ??
              plan?['director_tier'] ??
              'cloud_primary';
          final engine =
              textRes?['director_engine'] ??
              plan?['director_engine'] ??
              'Gemini AI';
          final beats = (plan?['beats'] as List<dynamic>?)?.length ?? 0;

          final tierPrefix = tier == 'cloud_primary'
              ? '$engine'
              : tier == 'cloud_fallback'
              ? 'Fallback $engine'
              : tier == 'local'
              ? 'Lokal $engine'
              : 'Rule-based';

          ScaffoldMessenger.of(context).showSnackBar(
            SnackBar(
              content: Row(
                children: [
                  const Icon(
                    LucideIcons.sparkles,
                    color: Colors.greenAccent,
                    size: 18,
                  ),
                  const SizedBox(width: 8),
                  Expanded(
                    child: Text(
                      'Teks & motion AI dibuat ($tierPrefix): $beats beat.',
                    ),
                  ),
                ],
              ),
              backgroundColor: CfColors.surfaceHigh,
              duration: const Duration(seconds: 4),
            ),
          );
        } else {
          await showTaskFailureDialog(
            context,
            report: TaskFailureReport.fromException(
              whatFailed: 'Generate Teks & Motion AI Gagal',
              clipLabel: widget.clip.title ?? widget.clip.id,
              stage: 'AI Text & Motion Director',
              error: 'Server tidak mengembalikan hasil teks atau motion.',
            ),
            onRetry: _handleGenerateTextAndMotion,
          );
        }
      }
    } catch (e) {
      if (mounted) {
        if ((e is ApiException && e.isCancelled) || _isCancellingMotion) {
          ScaffoldMessenger.of(context).showSnackBar(
            const SnackBar(
              content: Text('Pembuatan teks & motion AI dibatalkan.'),
              backgroundColor: CfColors.surfaceHigh,
              duration: Duration(seconds: 3),
            ),
          );
        } else {
          await showTaskFailureDialog(
            context,
            report: TaskFailureReport.fromException(
              whatFailed: 'Generate Teks & Motion AI Gagal',
              clipLabel: widget.clip.title ?? widget.clip.id,
              stage: _isGeneratingText
                  ? 'Generate Judul & Hook AI'
                  : 'AI Motion Director',
              error: e,
            ),
            onRetry: _handleGenerateTextAndMotion,
          );
        }
      }
    } finally {
      if (mounted) {
        setState(() {
          _isGenerating = false;
          _isGeneratingText = false;
          _isCancellingMotion = false;
        });
      }
    }
  }

  bool _isFixingTypos = false;

  String _fmtMs(int ms) {
    final s = ms ~/ 1000;
    return '${(s ~/ 60).toString().padLeft(2, '0')}:${(s % 60).toString().padLeft(2, '0')}';
  }

  /// Kelompokkan kata per kalimat/jeda agar transkrip terbaca seperti paragraf bertimestamp.
  List<List<TranscriptWord>> _segments(List<TranscriptWord> words) {
    final out = <List<TranscriptWord>>[];
    var cur = <TranscriptWord>[];
    for (final w in words) {
      final gap = cur.isEmpty ? 0 : w.startMs - cur.last.endMs;
      if (cur.isNotEmpty && (gap > 700 || cur.length >= 16)) {
        out.add(cur);
        cur = <TranscriptWord>[];
      }
      cur.add(w);
      if (cur.length >= 4 && RegExp(r'[.?!]$').hasMatch(w.word.trim())) {
        out.add(cur);
        cur = <TranscriptWord>[];
      }
    }
    if (cur.isNotEmpty) out.add(cur);
    return out;
  }

  Future<void> _removeInsertedWord(int afterIdx, String text) async {
    final currentRes = await ref
        .read(apiClientProvider)
        .get<Map<String, dynamic>>('/clips/${widget.clip.id}/edit');
    final currentEdit =
        currentRes.data?['edit_spec'] as Map<String, dynamic>? ?? {};
    final currentCaptions =
        currentEdit['captions'] as Map<String, dynamic>? ?? {};
    final rawOverrides = (currentCaptions['overrides'] as List<dynamic>? ?? [])
        .map((ov) => CaptionOverride.fromJson(ov as Map<String, dynamic>))
        .toList();
    rawOverrides.removeWhere(
      (ov) => ov.afterIdx == afterIdx && ov.text == text,
    );
    await applyAllWordOverrides(ref, widget.clip.id, rawOverrides);
  }

  Future<void> _runTypoFix(
    String engine,
    List<TranscriptWord> words,
    Map<int, CaptionOverride> overrideMap,
  ) async {
    final shown = <int, String>{
      for (final w in words)
        if (overrideMap[w.idx]?.delete != true)
          w.idx: overrideMap[w.idx]?.text ?? w.word,
    };
    if (shown.isEmpty) return;
    setState(() => _isFixingTypos = true);
    final messenger = ScaffoldMessenger.of(context);
    try {
      final res = await fetchTypoFixes(
        ref,
        widget.clip.id,
        engine: engine,
        words: shown,
      );
      if (!mounted) return;
      if (res.fixes.isEmpty) {
        messenger.showSnackBar(
          SnackBar(
            content: Text('Tidak ada typo ditemukan (${res.engine}).'),
            backgroundColor: CfColors.surfaceHigh,
          ),
        );
        return;
      }
      final startOf = {for (final w in words) w.idx: w.startMs};
      final chosen = await showDialog<Map<int, String>>(
        context: context,
        builder: (_) => _TypoReviewDialog(
          fixes: res.fixes,
          engine: res.engine,
          startOf: startOf,
          fmtMs: _fmtMs,
        ),
      );
      if (chosen == null || chosen.isEmpty || !mounted) return;
      final ok = await applyTypoFixes(ref, widget.clip.id, chosen);
      messenger.showSnackBar(
        SnackBar(
          content: Text(
            ok
                ? '${chosen.length} kata diperbaiki & disinkronkan ke subtitle.'
                : 'Gagal menyimpan perbaikan typo.',
          ),
          backgroundColor: ok ? CfColors.surfaceHigh : CfColors.error,
        ),
      );
    } catch (e) {
      if (!mounted) return;
      final msg = e is DioException
          ? ((e.response?.data as Map?)?['error']?.toString() ?? e.message)
          : e.toString();
      messenger.showSnackBar(
        SnackBar(
          content: Text('Perbaikan typo gagal: $msg'),
          backgroundColor: CfColors.error,
        ),
      );
    } finally {
      if (mounted) setState(() => _isFixingTypos = false);
    }
  }

  Widget _modeTab({
    required String label,
    required IconData icon,
    required bool active,
    required VoidCallback onTap,
  }) {
    return InkWell(
      onTap: onTap,
      borderRadius: BorderRadius.circular(5),
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 5),
        decoration: BoxDecoration(
          color: active
              ? CfColors.brand.withValues(alpha: 0.18)
              : Colors.transparent,
          borderRadius: BorderRadius.circular(5),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(
              icon,
              size: 12,
              color: active ? CfColors.brand : CfColors.textTertiary,
            ),
            const SizedBox(width: 5),
            Text(
              label,
              style: TextStyle(
                fontSize: 11,
                fontWeight: FontWeight.w600,
                color: active ? CfColors.brand : CfColors.textSecondary,
              ),
            ),
          ],
        ),
      ),
    );
  }

  Widget _statPill(String text, Color color) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
      decoration: BoxDecoration(
        color: color.withValues(alpha: 0.12),
        borderRadius: CfRadius.bPill,
      ),
      child: Text(
        text,
        style: TextStyle(
          color: color,
          fontSize: 10,
          fontWeight: FontWeight.w600,
        ),
      ),
    );
  }

  Widget _legendDot(Color color, String label) {
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        Container(
          width: 8,
          height: 8,
          decoration: BoxDecoration(
            color: color.withValues(alpha: 0.35),
            border: Border.all(color: color),
            borderRadius: BorderRadius.circular(2),
          ),
        ),
        const SizedBox(width: 4),
        Text(
          label,
          style: const TextStyle(color: CfColors.textTertiary, fontSize: 10),
        ),
      ],
    );
  }

  Widget _buildTypoButton(
    List<TranscriptWord> words,
    Map<int, CaptionOverride> overrideMap,
  ) {
    return PopupMenuButton<String>(
      enabled: !_isFixingTypos && words.isNotEmpty,
      tooltip: 'Perbaiki kata typo dengan AI',
      color: CfColors.surfaceHigh,
      onSelected: (engine) => _runTypoFix(engine, words, overrideMap),
      itemBuilder: (_) => const [
        PopupMenuItem(
          value: 'gemini',
          child: ListTile(
            dense: true,
            contentPadding: EdgeInsets.zero,
            leading: Icon(LucideIcons.cloud, size: 16, color: CfColors.info),
            title: Text('Gemini (cloud)', style: TextStyle(fontSize: 12)),
            subtitle: Text(
              'Paling akurat · fallback ke Qwen bila gagal',
              style: TextStyle(fontSize: 10),
            ),
          ),
        ),
        PopupMenuItem(
          value: 'qwen',
          child: ListTile(
            dense: true,
            contentPadding: EdgeInsets.zero,
            leading: Icon(LucideIcons.cpu, size: 16, color: CfColors.success),
            title: Text('Qwen lokal (Ollama)', style: TextStyle(fontSize: 12)),
            subtitle: Text(
              'Offline & privat · kurang akurat, cek usulannya',
              style: TextStyle(fontSize: 10),
            ),
          ),
        ),
      ],
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
        decoration: BoxDecoration(
          color: CfColors.brand.withValues(alpha: 0.12),
          borderRadius: BorderRadius.circular(6),
          border: Border.all(color: CfColors.brand.withValues(alpha: 0.6)),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            if (_isFixingTypos)
              const SizedBox(
                width: 12,
                height: 12,
                child: CircularProgressIndicator(
                  strokeWidth: 1.6,
                  color: CfColors.brand,
                ),
              )
            else
              const Icon(LucideIcons.wand2, size: 12, color: CfColors.brand),
            const SizedBox(width: 6),
            Text(
              _isFixingTypos ? 'Memeriksa typo…' : 'Perbaiki Typo AI',
              style: const TextStyle(
                color: CfColors.brand,
                fontSize: 11,
                fontWeight: FontWeight.w600,
              ),
            ),
            if (!_isFixingTypos) ...[
              const SizedBox(width: 2),
              const Icon(
                LucideIcons.chevronDown,
                size: 12,
                color: CfColors.brand,
              ),
            ],
          ],
        ),
      ),
    );
  }

  Widget _buildWordView(
    List<TranscriptWord> words,
    List<CaptionOverride> overrides,
    Map<int, CaptionOverride> overrideMap,
  ) {
    final segments = _segments(words);
    return Container(
      constraints: const BoxConstraints(maxHeight: 280),
      decoration: BoxDecoration(
        color: CfColors.surfaceRaised,
        borderRadius: CfRadius.bSm,
        border: Border.all(color: CfColors.border),
      ),
      child: Scrollbar(
        child: SingleChildScrollView(
          padding: const EdgeInsets.fromLTRB(10, 8, 10, 8),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              for (final seg in segments)
                Padding(
                  padding: const EdgeInsets.symmetric(vertical: 3),
                  child: Row(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      InkWell(
                        onTap: widget.onSeekWord == null
                            ? null
                            : () => widget.onSeekWord!(seg.first.startMs),
                        borderRadius: BorderRadius.circular(4),
                        child: Padding(
                          padding: const EdgeInsets.fromLTRB(2, 4, 6, 4),
                          child: Text(
                            _fmtMs(seg.first.startMs),
                            style: TextStyle(
                              color:
                                  widget.currentPlaybackMs >=
                                          seg.first.startMs &&
                                      widget.currentPlaybackMs <= seg.last.endMs
                                  ? CfColors.selection
                                  : CfColors.textTertiary,
                              fontSize: 10,
                              fontFamily: 'monospace',
                            ),
                          ),
                        ),
                      ),
                      Expanded(
                        child: Wrap(
                          spacing: 2,
                          runSpacing: 2,
                          children: [
                            for (final w in seg) ...[
                              _TranscriptWordToken(
                                text: overrideMap[w.idx]?.text ?? w.word,
                                deleted: overrideMap[w.idx]?.delete == true,
                                edited:
                                    overrideMap[w.idx]?.text != null &&
                                    overrideMap[w.idx]!.text != w.word,
                                current:
                                    widget.currentPlaybackMs >= w.startMs &&
                                    widget.currentPlaybackMs <= w.endMs,
                                interpolated: w.interpolated,
                                onTap: () => _showWordEditDialog(
                                  context,
                                  ref,
                                  widget.clip,
                                  w,
                                  isDeleted: overrideMap[w.idx]?.delete == true,
                                  overriddenText: overrideMap[w.idx]?.text,
                                  onSeekWord: widget.onSeekWord,
                                  allWords: words,
                                ),
                                onToggleDelete: () => updateClipWordOverride(
                                  ref,
                                  widget.clip.id,
                                  CaptionOverride(
                                    idx: w.idx,
                                    delete: overrideMap[w.idx]?.delete != true,
                                  ),
                                ),
                              ),
                              for (final ins in overrides.where(
                                (ov) =>
                                    ov.afterIdx == w.idx &&
                                    ov.text != null &&
                                    ov.text!.isNotEmpty,
                              ))
                                _TranscriptWordToken(
                                  text: ins.text!,
                                  inserted: true,
                                  onToggleDelete: () =>
                                      _removeInsertedWord(w.idx, ins.text!),
                                ),
                            ],
                          ],
                        ),
                      ),
                    ],
                  ),
                ),
            ],
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final transcriptAsync = ref.watch(clipTranscriptProvider(widget.clip.id));
    final words = transcriptAsync.value ?? [];

    final captionsAsync = ref.watch(clipCaptionsProvider(widget.clip.id));
    final overrides = captionsAsync.value?.editSpec.overrides ?? [];
    final overrideMap = {
      for (final o in overrides)
        if (o.idx != null) o.idx!: o,
    };
    final wordIdx = {for (final w in words) w.idx: w.word};
    final editedCount = overrides
        .where(
          (o) =>
              o.idx != null &&
              o.delete != true &&
              o.text != null &&
              o.text != wordIdx[o.idx],
        )
        .length;
    final deletedCount = overrides.where((o) => o.delete == true).length;
    final insertedCount = overrides.where((o) => o.afterIdx != null).length;

    return _InspectorSection(
      id: 'transcript',
      icon: LucideIcons.mic,
      title: 'Transkrip',
      badge: '${words.length} kata',
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Wrap(
            alignment: WrapAlignment.spaceBetween,
            crossAxisAlignment: WrapCrossAlignment.center,
            spacing: 8,
            runSpacing: 8,
            children: [
              Wrap(
                spacing: 4,
                runSpacing: 4,
                children: [
                  if (editedCount > 0)
                    _statPill('$editedCount diedit', Colors.amber),
                  if (deletedCount > 0)
                    _statPill('$deletedCount dihapus', CfColors.error),
                  if (insertedCount > 0)
                    _statPill('$insertedCount sisipan', CfColors.success),
                ],
              ),
              Container(
                padding: const EdgeInsets.all(2),
                decoration: BoxDecoration(
                  color: CfColors.surfaceRaised,
                  borderRadius: BorderRadius.circular(7),
                  border: Border.all(color: CfColors.border),
                ),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    _modeTab(
                      label: 'Kata',
                      icon: LucideIcons.tag,
                      active: !_isParagraphMode,
                      onTap: () => setState(() => _isParagraphMode = false),
                    ),
                    _modeTab(
                      label: 'Teks Bebas',
                      icon: LucideIcons.fileText,
                      active: _isParagraphMode,
                      onTap: () {
                        _paragraphController.text = _buildFullText(
                          words,
                          overrides,
                        );
                        setState(() => _isParagraphMode = true);
                      },
                    ),
                  ],
                ),
              ),
            ],
          ),
          const SizedBox(height: CfSpace.s3),
          if (!_isParagraphMode) ...[
            Wrap(
              spacing: 6,
              runSpacing: 6,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                _buildTypoButton(words, overrideMap),
                TextButton.icon(
                  style: TextButton.styleFrom(
                    foregroundColor: CfColors.textSecondary,
                    padding: const EdgeInsets.symmetric(
                      horizontal: 8,
                      vertical: 6,
                    ),
                    minimumSize: Size.zero,
                  ),
                  icon: const Icon(LucideIcons.plus, size: 12),
                  label: const Text('Sisipkan', style: TextStyle(fontSize: 11)),
                  onPressed: words.isEmpty
                      ? null
                      : () => _showAddWordDialog(
                          context,
                          ref,
                          widget.clip,
                          words,
                        ),
                ),
                if (overrides.isNotEmpty)
                  TextButton.icon(
                    style: TextButton.styleFrom(
                      foregroundColor: Colors.redAccent,
                      padding: const EdgeInsets.symmetric(
                        horizontal: 8,
                        vertical: 6,
                      ),
                      minimumSize: Size.zero,
                    ),
                    icon: const Icon(LucideIcons.rotateCcw, size: 12),
                    label: const Text(
                      'Pulihkan Asli',
                      style: TextStyle(fontSize: 11),
                    ),
                    onPressed: () async {
                      await resetClipWordOverrides(ref, widget.clip.id);
                      if (context.mounted) {
                        ScaffoldMessenger.of(context).showSnackBar(
                          const SnackBar(
                            content: Text(
                              'Semua kata dikembalikan ke transkrip asli.',
                            ),
                          ),
                        );
                      }
                    },
                  ),
              ],
            ),
            const SizedBox(height: CfSpace.s2),
          ],

          if (transcriptAsync.isLoading)
            const Center(
              child: Padding(
                padding: EdgeInsets.all(12.0),
                child: SizedBox(
                  width: 20,
                  height: 20,
                  child: CircularProgressIndicator(
                    strokeWidth: 2,
                    color: CfColors.brand,
                  ),
                ),
              ),
            )
          else if (words.isEmpty)
            const Text(
              'Tidak ada ucapan Whisper di rentang klip ini. '
              'Video gaming sering minim dialog — klip dipilih dari peak audio, bukan teks.',
              style: TextStyle(color: CfColors.textTertiary, fontSize: 12),
            )
          else if (_isParagraphMode) ...[
            const Text(
              'Ketik, hapus, atau edit teks seperti dokumen biasa, lalu terapkan ke subtitle.',
              style: TextStyle(color: CfColors.textTertiary, fontSize: 11),
            ),
            const SizedBox(height: CfSpace.s2),
            TextField(
              controller: _paragraphController,
              minLines: 5,
              maxLines: 10,
              style: const TextStyle(
                color: Colors.white,
                fontSize: 13,
                height: 1.5,
              ),
              decoration: InputDecoration(
                filled: true,
                fillColor: CfColors.surfaceRaised,
                hintText: 'Edit teks transkrip di sini...',
                border: OutlineInputBorder(
                  borderRadius: CfRadius.bSm,
                  borderSide: const BorderSide(color: CfColors.border),
                ),
              ),
            ),
            const SizedBox(height: CfSpace.s3),
            Row(
              children: [
                Expanded(
                  child: CfButton.primary(
                    label: _isApplyingParagraph
                        ? 'Menerapkan...'
                        : 'Terapkan Teks ke Subtitle',
                    icon: LucideIcons.check,
                    onPressed: _isApplyingParagraph
                        ? null
                        : () => _applyParagraphEdits(words),
                  ),
                ),
                const SizedBox(width: 8),
                CfButton.secondary(
                  label: 'Batal',
                  icon: LucideIcons.x,
                  onPressed: () => setState(() => _isParagraphMode = false),
                ),
              ],
            ),
          ] else ...[
            _buildWordView(words, overrides, overrideMap),
            const SizedBox(height: 6),
            Wrap(
              spacing: 10,
              runSpacing: 4,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                const Text(
                  'Klik kata untuk edit · arahkan kursor lalu ✕ untuk hapus · klik waktu untuk lompat',
                  style: TextStyle(color: CfColors.textTertiary, fontSize: 10),
                ),
                _legendDot(Colors.amber, 'diedit'),
                _legendDot(CfColors.error, 'dihapus'),
                _legendDot(CfColors.success, 'sisipan'),
                _legendDot(Colors.orange, 'estimasi waktu'),
              ],
            ),
          ],
          const SizedBox(height: CfSpace.s3),
          SizedBox(
            width: double.infinity,
            child: CfButton.primary(
              label: _isGenerating
                  ? 'Merancang teks & motion...'
                  : 'Buat Teks & Motion AI',
              icon: LucideIcons.sparkles,
              onPressed: _isGenerating ? null : _handleGenerateTextAndMotion,
            ),
          ),
          if (_isGenerating) ...[
            const SizedBox(height: CfSpace.s3),
            MotionGenerationProgress(
              clipId: widget.clip.id,
              taskId: _activeMotionTaskId,
              onCancel: _handleCancelMotion,
              isCancelling: _isCancellingMotion,
              prefixStage: _isGeneratingText
                  ? 'Membuat judul & hook dengan AI'
                  : null,
            ),
          ],
        ],
      ),
    );
  }
}

/// Satu kata transkrip: teks polos, warna menandai status; tombol ✕ muncul saat hover.
class _TranscriptWordToken extends StatefulWidget {
  const _TranscriptWordToken({
    required this.text,
    this.deleted = false,
    this.edited = false,
    this.current = false,
    this.interpolated = false,
    this.inserted = false,
    this.onTap,
    this.onToggleDelete,
  });

  final String text;
  final bool deleted;
  final bool edited;
  final bool current;
  final bool interpolated;
  final bool inserted;
  final VoidCallback? onTap;
  final VoidCallback? onToggleDelete;

  @override
  State<_TranscriptWordToken> createState() => _TranscriptWordTokenState();
}

class _TranscriptWordTokenState extends State<_TranscriptWordToken> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final Color? tone = widget.deleted
        ? CfColors.error
        : widget.inserted
        ? CfColors.success
        : widget.edited
        ? Colors.amber
        : null;
    final bg = widget.current
        ? CfColors.selection.withValues(alpha: 0.28)
        : tone != null
        ? tone.withValues(alpha: 0.14)
        : _hover
        ? CfColors.surfaceHigh
        : Colors.transparent;
    final fg = widget.current
        ? CfColors.selection
        : tone ?? CfColors.textPrimary;
    final showAction =
        widget.onToggleDelete != null && (_hover || widget.deleted);

    return MouseRegion(
      onEnter: (_) => setState(() => _hover = true),
      onExit: (_) => setState(() => _hover = false),
      child: GestureDetector(
        onTap: widget.onTap,
        child: AnimatedContainer(
          duration: const Duration(milliseconds: 120),
          padding: EdgeInsets.only(
            left: 4,
            right: showAction ? 2 : 4,
            top: 2,
            bottom: 2,
          ),
          decoration: BoxDecoration(
            color: bg,
            borderRadius: BorderRadius.circular(4),
            border: widget.interpolated && tone == null
                ? const Border(
                    bottom: BorderSide(color: Colors.orange, width: 1.2),
                  )
                : null,
          ),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              if (widget.inserted)
                Padding(
                  padding: const EdgeInsets.only(right: 2),
                  child: Icon(LucideIcons.plus, size: 10, color: fg),
                ),
              Text(
                widget.text,
                style: TextStyle(
                  color: fg,
                  fontSize: 13,
                  height: 1.35,
                  fontWeight: widget.current || tone != null
                      ? FontWeight.w600
                      : FontWeight.normal,
                  decoration: widget.deleted
                      ? TextDecoration.lineThrough
                      : null,
                  decorationColor: CfColors.error,
                ),
              ),
              if (showAction)
                InkWell(
                  onTap: widget.onToggleDelete,
                  borderRadius: BorderRadius.circular(8),
                  child: Padding(
                    padding: const EdgeInsets.only(left: 2),
                    child: Icon(
                      widget.deleted ? LucideIcons.undo2 : LucideIcons.x,
                      size: 11,
                      color: widget.deleted
                          ? CfColors.success
                          : CfColors.textTertiary,
                    ),
                  ),
                ),
            ],
          ),
        ),
      ),
    );
  }
}

/// Tinjau usulan typo dari AI; hanya yang dicentang yang diterapkan (teks pengganti bisa diubah).
class _TypoReviewDialog extends StatefulWidget {
  const _TypoReviewDialog({
    required this.fixes,
    required this.engine,
    required this.startOf,
    required this.fmtMs,
  });

  final List<TypoFix> fixes;
  final String engine;
  final Map<int, int> startOf;
  final String Function(int ms) fmtMs;

  @override
  State<_TypoReviewDialog> createState() => _TypoReviewDialogState();
}

class _TypoReviewDialogState extends State<_TypoReviewDialog> {
  late final Set<int> _checked = {for (final f in widget.fixes) f.idx};
  late final Map<int, TextEditingController> _ctrls = {
    for (final f in widget.fixes) f.idx: TextEditingController(text: f.to),
  };

  @override
  void dispose() {
    for (final c in _ctrls.values) {
      c.dispose();
    }
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final local =
        widget.engine.contains('qwen') || widget.engine.startsWith('ollama');
    return AlertDialog(
      backgroundColor: CfColors.surface,
      titlePadding: const EdgeInsets.fromLTRB(20, 18, 20, 4),
      title: Row(
        children: [
          const Icon(LucideIcons.wand2, size: 18, color: CfColors.brand),
          const SizedBox(width: 8),
          const Expanded(
            child: Text(
              'Usulan Perbaikan Typo',
              style: TextStyle(fontSize: 15, fontWeight: FontWeight.w600),
            ),
          ),
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
            decoration: BoxDecoration(
              color: (local ? CfColors.success : CfColors.info).withValues(
                alpha: 0.15,
              ),
              borderRadius: CfRadius.bPill,
            ),
            child: Text(
              widget.engine,
              style: TextStyle(
                fontSize: 10,
                color: local ? CfColors.success : CfColors.info,
                fontWeight: FontWeight.w600,
              ),
            ),
          ),
        ],
      ),
      content: SizedBox(
        width: 520,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(
              'Centang perbaikan yang ingin diterapkan. Teks pengganti boleh diubah.',
              style: const TextStyle(
                color: CfColors.textTertiary,
                fontSize: 11,
              ),
            ),
            const SizedBox(height: 10),
            Flexible(
              child: ListView.separated(
                shrinkWrap: true,
                itemCount: widget.fixes.length,
                separatorBuilder: (_, _) =>
                    const Divider(height: 1, color: CfColors.border),
                itemBuilder: (_, i) {
                  final f = widget.fixes[i];
                  final on = _checked.contains(f.idx);
                  final at = widget.startOf[f.idx];
                  return Padding(
                    padding: const EdgeInsets.symmetric(vertical: 6),
                    child: Row(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Checkbox(
                          value: on,
                          visualDensity: VisualDensity.compact,
                          activeColor: CfColors.brand,
                          onChanged: (v) => setState(
                            () => v == true
                                ? _checked.add(f.idx)
                                : _checked.remove(f.idx),
                          ),
                        ),
                        Expanded(
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Row(
                                children: [
                                  if (at != null) ...[
                                    Text(
                                      widget.fmtMs(at),
                                      style: const TextStyle(
                                        color: CfColors.textTertiary,
                                        fontSize: 10,
                                        fontFamily: 'monospace',
                                      ),
                                    ),
                                    const SizedBox(width: 8),
                                  ],
                                  Flexible(
                                    child: Text(
                                      f.from,
                                      overflow: TextOverflow.ellipsis,
                                      style: const TextStyle(
                                        color: CfColors.error,
                                        fontSize: 13,
                                        decoration: TextDecoration.lineThrough,
                                        decorationColor: CfColors.error,
                                      ),
                                    ),
                                  ),
                                  const Padding(
                                    padding: EdgeInsets.symmetric(
                                      horizontal: 8,
                                    ),
                                    child: Icon(
                                      LucideIcons.arrowRight,
                                      size: 13,
                                      color: CfColors.textTertiary,
                                    ),
                                  ),
                                  Expanded(
                                    child: TextField(
                                      controller: _ctrls[f.idx],
                                      enabled: on,
                                      style: const TextStyle(
                                        color: CfColors.success,
                                        fontSize: 13,
                                        fontWeight: FontWeight.w600,
                                      ),
                                      decoration: const InputDecoration(
                                        isDense: true,
                                        contentPadding: EdgeInsets.symmetric(
                                          horizontal: 8,
                                          vertical: 6,
                                        ),
                                        border: OutlineInputBorder(),
                                      ),
                                    ),
                                  ),
                                ],
                              ),
                              if (f.reason.isNotEmpty)
                                Padding(
                                  padding: const EdgeInsets.only(top: 3),
                                  child: Text(
                                    f.reason,
                                    style: const TextStyle(
                                      color: CfColors.textTertiary,
                                      fontSize: 10,
                                    ),
                                  ),
                                ),
                            ],
                          ),
                        ),
                      ],
                    ),
                  );
                },
              ),
            ),
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => setState(
            () => _checked.length == widget.fixes.length
                ? _checked.clear()
                : _checked.addAll(widget.fixes.map((f) => f.idx)),
          ),
          child: Text(
            _checked.length == widget.fixes.length
                ? 'Hapus centang'
                : 'Centang semua',
          ),
        ),
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: const Text('Batal'),
        ),
        FilledButton.icon(
          onPressed: _checked.isEmpty
              ? null
              : () => Navigator.pop(context, {
                  for (final idx in _checked)
                    if (_ctrls[idx]!.text.trim().isNotEmpty)
                      idx: _ctrls[idx]!.text.trim(),
                }),
          icon: const Icon(LucideIcons.check, size: 14),
          label: Text('Terapkan ${_checked.length}'),
        ),
      ],
    );
  }
}

/// Kotak Video Preview berasio 9:16 dengan pemutar video asli dan subtitle live karaoke.
class _VideoPreviewBox extends ConsumerStatefulWidget {
  const _VideoPreviewBox({
    required this.clip,
    required this.isPlaying,
    this.videoController,
    this.isLoading = false,
    this.hasError = false,
    this.currentPlaybackMs = 0,
    required this.onPlayToggle,
    this.onRetryVideo,
    required this.durationLabel,
  });

  final Clip clip;
  final bool isPlaying;
  final VideoPlayerController? videoController;
  final bool isLoading;
  final bool hasError;
  final int currentPlaybackMs;
  final VoidCallback onPlayToggle;
  final VoidCallback? onRetryVideo;
  final String durationLabel;

  @override
  ConsumerState<_VideoPreviewBox> createState() => _VideoPreviewBoxState();
}

class _VideoPreviewBoxState extends ConsumerState<_VideoPreviewBox> {
  Clip get clip => widget.clip;
  bool get isPlaying => widget.isPlaying;
  VideoPlayerController? get videoController => widget.videoController;
  bool get isLoading => widget.isLoading;
  bool get hasError => widget.hasError;
  int get currentPlaybackMs => widget.currentPlaybackMs;
  VoidCallback get onPlayToggle => widget.onPlayToggle;
  VoidCallback? get onRetryVideo => widget.onRetryVideo;
  String get durationLabel => widget.durationLabel;

  Widget _buildMotionCanvas(
    BuildContext context, {
    required String? family,
    required Map<String, dynamic>? activeBeat,
    required String canvasTheme,
    required Color themeColor,
    required double cameraScale,
    required List<TranscriptWord> displayWords,
  }) {
    final beatItems = _extractBeatItems(activeBeat, clip);
    final headlineText =
        (activeBeat?['content']?['headline'] as List<dynamic>?)?.join(' ') ??
        clip.hookHeadline ??
        clip.title ??
        'INVESTASI COMPOUNDING';

    // A. Interlude Studio Canvas (interlude_icon_row / vignette_title_card)
    if (family == 'interlude_icon_row' || family == 'vignette_title_card') {
      return _StudioInterludeCanvas(
        canvasTheme: canvasTheme,
        themeColor: themeColor,
        headline: headlineText,
        items: beatItems,
        isTitleCard: family == 'vignette_title_card',
      );
    }

    // B. Split-Screen Pill Cascade (badge_pills)
    if (family == 'badge_pills') {
      return _SplitScreenCanvas(
        canvasTheme: canvasTheme,
        themeColor: themeColor,
        videoController: videoController!,
        items: beatItems,
      );
    }

    // C. Blur Quote Canvas (quote_serif_over_blur)
    if (family == 'quote_serif_over_blur') {
      final quoteText = displayWords.map((w) => w.word).join(' ');
      return _BlurQuoteCanvas(
        videoController: videoController!,
        quoteText: quoteText.isNotEmpty ? quoteText : headlineText,
        themeColor: themeColor,
      );
    }

    // D. Normal Video Player dengan Dynamic Camera Zoom (portrait_broll_duotone, hand_circle_emphasis, icon_hero_zoom, etc.)
    return AnimatedScale(
      scale: cameraScale,
      duration: const Duration(milliseconds: 260),
      curve: Curves.easeOutCubic,
      child: FittedBox(
        fit: BoxFit.cover,
        child: SizedBox(
          width: videoController!.value.size.width > 0
              ? videoController!.value.size.width
              : 360,
          height: videoController!.value.size.height > 0
              ? videoController!.value.size.height
              : 640,
          child: VideoPlayer(videoController!),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final transcriptAsync = ref.watch(clipTranscriptProvider(clip.id));
    final rawWords = transcriptAsync.value ?? [];

    final livePreview = ref.watch(
      activeCaptionPreviewProvider.select((m) => m[clip.id]),
    );
    final captionsAsync = ref.watch(clipCaptionsProvider(clip.id));
    final captionsData = captionsAsync.value;

    final positionY =
        livePreview?.positionY ??
        captionsData?.editSpec.positionY ??
        (clip.editSpec?['captions']?['position_y'] as num?)?.toDouble() ??
        0.72;
    final presetStyle =
        livePreview?.preset ??
        captionsData?.editSpec.preset ??
        clip.editSpec?['captions']?['preset'] as String? ??
        'futuristic';
    final activeColorHex =
        livePreview?.activeWordColor ??
        captionsData?.editSpec.activeWordColor ??
        clip.editSpec?['captions']?['active_word_color'] as String? ??
        '#FFE600';
    final isUppercase =
        livePreview?.uppercase ??
        captionsData?.editSpec.uppercase ??
        clip.editSpec?['captions']?['uppercase'] as bool? ??
        true;
    final animType =
        livePreview?.animation ??
        captionsData?.editSpec.animation ??
        clip.editSpec?['captions']?['animation'] as String? ??
        'pop';

    // Terapkan override kata (PRD FR-65)
    final overrides =
        captionsData?.editSpec.overrides ??
        ((clip.editSpec?['captions']?['overrides'] as List<dynamic>?) ?? [])
            .map((o) => CaptionOverride.fromJson(o as Map<String, dynamic>))
            .toList();
    final overrideMap = {
      for (final o in overrides)
        if (o.idx != null) o.idx!: o,
    };

    final gamingDrop = GamingLayout.dropIdxSet(clip.editSpec);
    final filteredWords = <TranscriptWord>[];
    for (final w in rawWords) {
      if (gamingDrop.contains(w.idx)) continue;
      final o = overrideMap[w.idx];
      if (o?.delete != true) {
        filteredWords.add(
          TranscriptWord(
            idx: w.idx,
            startMs: w.startMs,
            endMs: w.endMs,
            word: o?.text ?? w.word,
            interpolated: w.interpolated,
          ),
        );
      }

      // Cek apakah ada sisipan kata setelah kata ini (PRD FR-65: after_idx)
      for (final ins in overrides.where(
        (ov) => ov.afterIdx == w.idx && ov.text != null && ov.text!.isNotEmpty,
      )) {
        final midMs = (w.startMs + w.endMs) ~/ 2;
        filteredWords.add(
          TranscriptWord(
            idx: -1,
            startMs: midMs,
            endMs: w.endMs,
            word: ins.text!,
            interpolated: true,
          ),
        );
      }
    }

    final displayWords = filteredWords.isNotEmpty
        ? filteredWords
        : [
            TranscriptWord(
              idx: 0,
              startMs: clip.startMs,
              endMs: clip.startMs + 600,
              word: 'PREVIEW',
            ),
            TranscriptWord(
              idx: 1,
              startMs: clip.startMs + 600,
              endMs: clip.startMs + 1200,
              word: 'SUBTITLE',
            ),
            TranscriptWord(
              idx: 2,
              startMs: clip.startMs + 1200,
              endMs: clip.startMs + 1800,
              word: 'CAPCUT',
            ),
          ];
    final fontSize =
        (clip.editSpec?['captions']?['font_size'] as num?)?.toDouble() ?? 16.0;

    final durationSec = (clip.durationMs / 1000).toStringAsFixed(0);
    final isInitialized =
        videoController != null && videoController!.value.isInitialized;

    // --- Live Reactive Motion Plan (§12.2) ---
    final relMs = (currentPlaybackMs - clip.startMs).clamp(0, clip.durationMs);
    final beats = (clip.motionSpec?['beats'] as List<dynamic>?) ?? [];
    Map<String, dynamic>? activeBeat;
    for (final b in beats) {
      final map = b as Map<String, dynamic>;
      final s = (map['start_ms'] as num?)?.toInt() ?? 0;
      final e = (map['end_ms'] as num?)?.toInt() ?? 0;
      if (relMs >= s && relMs <= e) {
        activeBeat = map;
        break;
      }
    }

    final family = activeBeat?['family']?.toString();
    final customScale = (activeBeat?['custom']?['video']?['scale_to'] as num?)
        ?.toDouble();
    final cameraType = activeBeat?['camera']?.toString() ?? 'CAM_STATIC_FULL';
    final cameraScale =
        customScale ??
        (family == 'portrait_broll_duotone'
            ? 1.25
            : family == 'icon_hero_zoom'
            ? 1.18
            : family == 'hand_circle_emphasis'
            ? 1.15
            : family == 'badge_pills'
            ? 1.12
            : family == 'duotone_flash_hit'
            ? 1.10
            : (cameraType == 'CAM_PUNCH_IN_SPEAKER'
                  ? 1.25
                  : (cameraType == 'CAM_PAN_DOCUMENT' ? 1.12 : 1.0)));

    final beatTypo = activeBeat?['typography']?.toString() ?? '';
    final effectivePreset = beatTypo == 'TYPO_KINETIC_SLAM'
        ? 'popping'
        : beatTypo == 'TYPO_HIGHLIGHT_BOX'
        ? 'highlight_box'
        : beatTypo == 'TYPO_STICKER_WORD'
        ? 'bold_bounce'
        : presetStyle;

    final canvasTheme =
        clip.motionSpec?['canvas_theme']?.toString() ?? 'THEME_CLEAN_STUDIO';
    final themeColor = switch (canvasTheme) {
      'THEME_NEON_CYBER' => const Color(0xFF00E5FF),
      'THEME_PAPER_DOC' => const Color(0xFFD4A373),
      'THEME_WARM_EDITORIAL' => const Color(0xFFEA580C),
      'THEME_MINIMAL_DARK' => const Color(0xFFFACC15),
      _ => CfColors.brand,
    };

    return AspectRatio(
      aspectRatio: 9 / 16,
      child: Container(
        constraints: const BoxConstraints(maxHeight: 460),
        decoration: BoxDecoration(
          color: Colors.black,
          borderRadius: CfRadius.bLg,
          border: Border.all(
            color: isPlaying ? themeColor : CfColors.border,
            width: isPlaying ? 2 : 1,
          ),
          boxShadow: isPlaying && canvasTheme == 'THEME_NEON_CYBER'
              ? [
                  BoxShadow(
                    color: const Color(0xFF00E5FF).withValues(alpha: 0.35),
                    blurRadius: 18,
                    spreadRadius: 2,
                  ),
                ]
              : null,
        ),
        child: ClipRRect(
          borderRadius: CfRadius.bLg,
          child: Stack(
            alignment: Alignment.center,
            children: [
              // 1. Tampilan Visual Multi-Canvas (Generative Studio Canvases v4 / v4.1)
              if (isInitialized)
                Positioned.fill(
                  child: GestureDetector(
                    onTap: onPlayToggle,
                    behavior: HitTestBehavior.opaque,
                    child: _buildMotionCanvas(
                      context,
                      family: family,
                      activeBeat: activeBeat,
                      canvasTheme: canvasTheme,
                      themeColor: themeColor,
                      cameraScale: cameraScale,
                      displayWords: displayWords,
                    ),
                  ),
                )
              else if (isLoading)
                Positioned.fill(
                  child: Container(
                    color: const Color(0xFF161922),
                    child: const Center(
                      child: Column(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          CircularProgressIndicator(color: CfColors.brand),
                          SizedBox(height: CfSpace.s3),
                          Text(
                            'Menyiapkan preview video proxy 1080p...',
                            style: TextStyle(
                              color: CfColors.textSecondary,
                              fontSize: 12,
                            ),
                          ),
                        ],
                      ),
                    ),
                  ),
                )
              else
                Positioned.fill(
                  child: Container(
                    color: CfColors.surfaceRaised,
                    padding: const EdgeInsets.all(CfSpace.s4),
                    child: Center(
                      child: Column(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          Icon(
                            hasError
                                ? LucideIcons.alertCircle
                                : LucideIcons.video,
                            size: 44,
                            color: hasError
                                ? CfColors.warning
                                : CfColors.textTertiary,
                          ),
                          const SizedBox(height: CfSpace.s2),
                          Text(
                            hasError
                                ? 'Pratinjau video proxy belum siap'
                                : (clip.title ?? 'Kandidat Klip AI'),
                            textAlign: TextAlign.center,
                            style: const TextStyle(
                              color: CfColors.textSecondary,
                              fontSize: 12,
                              fontWeight: FontWeight.w500,
                            ),
                          ),
                          if (hasError && onRetryVideo != null) ...[
                            const SizedBox(height: CfSpace.s3),
                            TextButton.icon(
                              onPressed: onRetryVideo,
                              icon: const Icon(
                                LucideIcons.refreshCw,
                                size: 14,
                                color: CfColors.brand,
                              ),
                              label: const Text(
                                'Muat Ulang Video',
                                style: TextStyle(
                                  color: CfColors.brand,
                                  fontSize: 12,
                                ),
                              ),
                            ),
                          ],
                        ],
                      ),
                    ),
                  ),
                ),

              // Efek dari track Efek timeline yang aktif di posisi playback
              if (TimelineEffect.activeAt(
                    clip.editSpec,
                    widget.currentPlaybackMs,
                  )
                  case final fx when fx.isNotEmpty)
                Positioned.fill(
                  child: IgnorePointer(
                    child: ClipRect(
                      child: BackdropFilter(
                        filter: ui.ImageFilter.compose(
                          outer: ui.ImageFilter.blur(
                            sigmaX: combinedBlurSigma(fx) + 0.001,
                            sigmaY: combinedBlurSigma(fx) + 0.001,
                          ),
                          inner: ColorFilter.matrix(combinedEffectMatrix(fx)),
                        ),
                        child: const SizedBox.expand(),
                      ),
                    ),
                  ),
                ),

              // Watermark
              if (clip.editSpec?['show_watermark'] != false)
                Positioned(
                  top: 12,
                  right: 12,
                  child: Text(
                    clip.editSpec?['watermark_text'] as String? ?? '@username',
                    style: const TextStyle(
                      color: Colors.white70,
                      fontSize: 11,
                      fontWeight: FontWeight.bold,
                      shadows: [Shadow(color: Colors.black, blurRadius: 4)],
                    ),
                  ),
                ),

              // Hook Headline
              if (clip.hookHeadline != null &&
                  clip.hookHeadline!.isNotEmpty &&
                  clip.editSpec?['show_headline'] != false)
                Positioned(
                  top: 36,
                  left: 12,
                  right: 12,
                  child: Center(
                    child: Container(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 10,
                        vertical: 4,
                      ),
                      decoration: BoxDecoration(
                        color: Colors.black.withValues(alpha: 0.6),
                        borderRadius: BorderRadius.circular(4),
                      ),
                      child: Text(
                        clip.hookHeadline!,
                        textAlign: TextAlign.center,
                        style: const TextStyle(
                          color: Color(0xFF22C55E),
                          fontSize: 12,
                          fontWeight: FontWeight.bold,
                        ),
                      ),
                    ),
                  ),
                ),

              // 2. Badge resolusi dan durasi di sudut atas
              Positioned(
                top: 12,
                left: 12,
                child: Container(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 8,
                    vertical: 3,
                  ),
                  decoration: BoxDecoration(
                    color: Colors.black.withValues(alpha: 0.7),
                    borderRadius: CfRadius.bXs,
                  ),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      const Icon(
                        LucideIcons.video,
                        size: 12,
                        color: CfColors.brand,
                      ),
                      const SizedBox(width: 4),
                      Text(
                        '1080p Proxy · ${durationSec}s',
                        style: const TextStyle(
                          color: Colors.white,
                          fontSize: 10,
                          fontWeight: FontWeight.bold,
                        ),
                      ),
                    ],
                  ),
                ),
              ),

              // 3. Tombol Play di tengah saat pause
              if (!isPlaying)
                GestureDetector(
                  onTap: onPlayToggle,
                  child: Container(
                    width: 56,
                    height: 56,
                    decoration: BoxDecoration(
                      color: Colors.black.withValues(alpha: 0.65),
                      shape: BoxShape.circle,
                      border: Border.all(color: Colors.white24, width: 2),
                    ),
                    child: const Icon(
                      LucideIcons.play,
                      color: Colors.white,
                      size: 26,
                    ),
                  ),
                ),

              // 4. Subtitle overlay animasi CapCut (Tersinkronisasi per-beat gerakan AI)
              if (family != 'interlude_icon_row' &&
                  family != 'vignette_title_card' &&
                  family != 'quote_serif_over_blur')
                Positioned(
                  top: (460 * positionY - 20).clamp(60.0, 410.0).toDouble(),
                  left: 12,
                  right: 12,
                  child: Center(
                    child: CapCutCaptionOverlay(
                      words: displayWords,
                      currentPlaybackMs: currentPlaybackMs,
                      style: effectivePreset,
                      activeColorHex: activeColorHex,
                      isUppercase: isUppercase,
                      animationType: animType,
                      fontSize: fontSize,
                    ),
                  ),
                ),

              // 5. Layer Primitif Grafis Skia DSL & Mikro-Animasi Rive Live (PRD v3.0 §8.1)
              if (activeBeat != null)
                _MotionLivePrimitivesLayer(
                  activeBeat: activeBeat,
                  themeColor: themeColor,
                  captionY: (460 * positionY - 20)
                      .clamp(60.0, 410.0)
                      .toDouble(),
                ),

              // 6. Indikator Live Beat Gerakan AI & SFX
              if (activeBeat != null)
                Positioned(
                  top: 36,
                  left: 12,
                  child: Container(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 6,
                      vertical: 3,
                    ),
                    decoration: BoxDecoration(
                      color: Colors.black.withValues(alpha: 0.8),
                      borderRadius: BorderRadius.circular(4),
                      border: Border.all(
                        color: themeColor.withValues(alpha: 0.6),
                      ),
                    ),
                    child: Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Icon(LucideIcons.sparkles, size: 10, color: themeColor),
                        const SizedBox(width: 4),
                        Text(
                          '${activeBeat['beat_id'] ?? 'BEAT'}: ${motionBeatLabel(activeBeat)}',
                          style: TextStyle(
                            color: themeColor,
                            fontSize: 9,
                            fontWeight: FontWeight.bold,
                            fontFamily: 'monospace',
                          ),
                        ),
                      ],
                    ),
                  ),
                ),
            ],
          ),
        ),
      ),
    );
  }
}

/// Layer live rendering untuk primitif grafis Skia DSL & mikro-animasi Rive (PRD v3.0 §8.1)
class _MotionLivePrimitivesLayer extends StatelessWidget {
  const _MotionLivePrimitivesLayer({
    required this.activeBeat,
    required this.themeColor,
    required this.captionY,
  });

  final Map<String, dynamic> activeBeat;
  final Color themeColor;
  final double captionY;

  @override
  Widget build(BuildContext context) {
    final primitives = (activeBeat['primitives'] as List<dynamic>?) ?? [];
    final sfx = activeBeat['audio_sfx']?.toString();

    bool hasArrow = false;
    bool hasFire = false;
    bool hasSubscribe = false;
    bool hasLike = false;
    bool hasConfetti = false;
    bool hasUnderline = false;
    bool hasCircle = false;

    for (final p in primitives) {
      if (p is Map<String, dynamic>) {
        final asset = p['asset_file']?.toString() ?? '';
        final op = p['op']?.toString() ?? '';
        if (asset.contains('arrow')) hasArrow = true;
        if (asset.contains('fire')) hasFire = true;
        if (asset.contains('subscribe')) hasSubscribe = true;
        if (asset.contains('like')) hasLike = true;
        if (asset.contains('confetti')) hasConfetti = true;
        if (op == 'draw_underline') hasUnderline = true;
        if (op == 'draw_circle') hasCircle = true;
      }
    }

    final family = activeBeat['family']?.toString();
    if (family == 'icon_hero_zoom') {
      hasFire = true;
    } else if (family == 'hand_circle_emphasis') {
      hasCircle = true;
      hasUnderline = true;
    } else if (family == 'badge_pills') {
      hasArrow = true;
    } else if (family == 'duotone_flash_hit') {
      hasConfetti = true;
    } else if (family == 'vignette_title_card') {
      hasSubscribe = true;
    }

    return Stack(
      children: [
        // 0. Generative Family Floating Headline Badge (hanya untuk mode non-canvas)
        if (family != null &&
            family != 'interlude_icon_row' &&
            family != 'vignette_title_card' &&
            family != 'badge_pills' &&
            family != 'quote_serif_over_blur')
          Positioned(
            top: 70,
            left: 20,
            right: 20,
            child: Center(
              child: TweenAnimationBuilder<double>(
                tween: Tween(begin: 0.0, end: 1.0),
                duration: const Duration(milliseconds: 350),
                curve: Curves.easeOutBack,
                builder: (context, val, child) {
                  return Transform.scale(
                    scale: 0.85 + 0.15 * val,
                    child: Opacity(
                      opacity: val.clamp(0.0, 1.0),
                      child: Container(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 12,
                          vertical: 6,
                        ),
                        decoration: BoxDecoration(
                          color: Colors.black.withValues(alpha: 0.85),
                          borderRadius: BorderRadius.circular(16),
                          border: Border.all(color: themeColor, width: 1.5),
                          boxShadow: [
                            BoxShadow(
                              color: themeColor.withValues(alpha: 0.45),
                              blurRadius: 10,
                              spreadRadius: 1,
                            ),
                          ],
                        ),
                        child: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            Image.asset(
                              family == 'icon_hero_zoom'
                                  ? 'assets/motion_icons/png/chart_growth.png'
                                  : family == 'badge_pills'
                                  ? 'assets/stickers/png/badge_pill_red.png'
                                  : family == 'hand_circle_emphasis'
                                  ? 'assets/stickers/png/hand_drawn_red_oval.png'
                                  : family == 'duotone_flash_hit'
                                  ? 'assets/motion_icons/png/fire_effort.png'
                                  : family == 'interlude_icon_row'
                                  ? 'assets/motion_icons/png/target_bullseye.png'
                                  : 'assets/motion_icons/png/lightbulb_idea.png',
                              width: 18,
                              height: 18,
                              fit: BoxFit.contain,
                              errorBuilder: (context, error, stackTrace) =>
                                  const Icon(
                                    LucideIcons.sparkles,
                                    size: 14,
                                    color: Colors.amber,
                                  ),
                            ),
                            const SizedBox(width: 6),
                            Flexible(
                              child: Text(
                                family == 'icon_hero_zoom'
                                    ? 'FORMULA COMPOUND'
                                    : family == 'badge_pills'
                                    ? 'STRATEGI INVESTASI'
                                    : family == 'hand_circle_emphasis'
                                    ? 'FAKTA KUNCI'
                                    : family == 'quote_serif_over_blur'
                                    ? 'PRINSIP PENTING'
                                    : family == 'duotone_flash_hit'
                                    ? 'PERHATIKAN INI!'
                                    : family == 'interlude_icon_row'
                                    ? 'LANGKAH UTAMA'
                                    : family.replaceAll('_', ' ').toUpperCase(),
                                style: TextStyle(
                                  color: themeColor,
                                  fontSize: 10,
                                  fontWeight: FontWeight.w900,
                                  letterSpacing: 0.6,
                                  fontFamily: 'monospace',
                                ),
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                              ),
                            ),
                          ],
                        ),
                      ),
                    ),
                  );
                },
              ),
            ),
          ),
        // 1. Arrow Bounce (Menunjuk ke teks hook di atas subtitle)
        if (hasArrow)
          Positioned(
            top: (captionY - 42).clamp(40.0, 380.0),
            left: 0,
            right: 0,
            child: Center(
              child: TweenAnimationBuilder<double>(
                tween: Tween(begin: 0.0, end: 1.0),
                duration: const Duration(milliseconds: 400),
                builder: (context, val, child) {
                  return Transform.translate(
                    offset: Offset(0, -6 * (1.0 - (val * 2 - 1).abs())),
                    child: Container(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 8,
                        vertical: 3,
                      ),
                      decoration: BoxDecoration(
                        color: themeColor,
                        borderRadius: BorderRadius.circular(12),
                        boxShadow: [
                          BoxShadow(
                            color: themeColor.withValues(alpha: 0.5),
                            blurRadius: 8,
                          ),
                        ],
                      ),
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          Image.asset(
                            'assets/stickers/png/sketch_arrow_curved.png',
                            width: 16,
                            height: 16,
                            fit: BoxFit.contain,
                            errorBuilder: (context, error, stackTrace) =>
                                const Icon(
                                  LucideIcons.arrowDown,
                                  size: 14,
                                  color: Colors.black,
                                ),
                          ),
                          const SizedBox(width: 4),
                          const Text(
                            'LOOK!',
                            style: TextStyle(
                              color: Colors.black,
                              fontSize: 9,
                              fontWeight: FontWeight.w900,
                              fontFamily: 'monospace',
                            ),
                          ),
                        ],
                      ),
                    ),
                  );
                },
              ),
            ),
          ),

        // 2. Fire Emoji Badge
        if (hasFire)
          Positioned(
            top: 50,
            right: 14,
            child: TweenAnimationBuilder<double>(
              tween: Tween(begin: 0.8, end: 1.15),
              duration: const Duration(milliseconds: 350),
              curve: Curves.elasticOut,
              builder: (context, scale, child) {
                return Transform.scale(
                  scale: scale,
                  child: Container(
                    padding: const EdgeInsets.all(5),
                    decoration: BoxDecoration(
                      gradient: const RadialGradient(
                        colors: [Color(0xFFFF5722), Color(0xFFFF9800)],
                      ),
                      shape: BoxShape.circle,
                      boxShadow: [
                        BoxShadow(
                          color: Colors.orange.withValues(alpha: 0.6),
                          blurRadius: 10,
                        ),
                      ],
                    ),
                    child: Image.asset(
                      'assets/motion_icons/png/fire_effort.png',
                      width: 22,
                      height: 22,
                      fit: BoxFit.contain,
                      errorBuilder: (context, error, stackTrace) =>
                          const Text('🔥', style: TextStyle(fontSize: 16)),
                    ),
                  ),
                );
              },
            ),
          ),

        // 3. Like Counter Reaction
        if (hasLike)
          Positioned(
            top: 50,
            right: 14,
            child: Container(
              padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
              decoration: BoxDecoration(
                color: Colors.black.withValues(alpha: 0.8),
                borderRadius: BorderRadius.circular(16),
                border: Border.all(
                  color: Colors.redAccent.withValues(alpha: 0.6),
                ),
              ),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Image.asset(
                    'assets/motion_icons/png/deal_handshake.png',
                    width: 14,
                    height: 14,
                    fit: BoxFit.contain,
                    errorBuilder: (context, error, stackTrace) => const Icon(
                      LucideIcons.heart,
                      size: 12,
                      color: Colors.redAccent,
                    ),
                  ),
                  const SizedBox(width: 4),
                  const Text(
                    '+1.2K',
                    style: TextStyle(
                      color: Colors.white,
                      fontSize: 10,
                      fontWeight: FontWeight.bold,
                    ),
                  ),
                ],
              ),
            ),
          ),

        // 4. Underline Accent (Skia draw_underline)
        if (hasUnderline)
          Positioned(
            top: (captionY + 38).clamp(80.0, 440.0),
            left: 36,
            right: 36,
            child: Center(
              child: Image.asset(
                'assets/stickers/png/underline_brush_red.png',
                width: 140,
                height: 12,
                fit: BoxFit.fill,
                errorBuilder: (context, error, stackTrace) => Container(
                  height: 3,
                  width: 140,
                  decoration: BoxDecoration(
                    gradient: LinearGradient(
                      colors: [
                        Colors.transparent,
                        themeColor,
                        themeColor,
                        Colors.transparent,
                      ],
                    ),
                    borderRadius: BorderRadius.circular(2),
                    boxShadow: [
                      BoxShadow(
                        color: themeColor.withValues(alpha: 0.6),
                        blurRadius: 4,
                      ),
                    ],
                  ),
                ),
              ),
            ),
          ),

        // 5. Hand-Drawn Sketch Oval (PRD v4.1 hand_circle_emphasis)
        if (hasCircle)
          Positioned(
            top: (captionY - 20).clamp(40.0, 390.0),
            left: 20,
            right: 20,
            height: 90,
            child: IgnorePointer(
              child: Image.asset(
                'assets/stickers/png/hand_drawn_red_oval.png',
                fit: BoxFit.contain,
                errorBuilder: (context, error, stackTrace) => CustomPaint(
                  painter: _HandDrawnSketchOvalPainter(
                    color: const Color(0xFFE11D2E),
                  ),
                ),
              ),
            ),
          ),

        // 6. Confetti Burst Particles
        if (hasConfetti)
          Positioned.fill(
            child: IgnorePointer(
              child: CustomPaint(
                painter: _ConfettiParticlesPainter(color: themeColor),
              ),
            ),
          ),

        // 7. Subscribe Pill (CTA outro)
        if (hasSubscribe)
          Positioned(
            bottom: 24,
            left: 0,
            right: 0,
            child: Center(
              child: Container(
                padding: const EdgeInsets.symmetric(
                  horizontal: 14,
                  vertical: 6,
                ),
                decoration: BoxDecoration(
                  color: const Color(0xFFE11D48),
                  borderRadius: BorderRadius.circular(20),
                  boxShadow: [
                    BoxShadow(
                      color: const Color(0xFFE11D48).withValues(alpha: 0.5),
                      blurRadius: 10,
                    ),
                  ],
                ),
                child: const Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Icon(LucideIcons.bellRing, size: 12, color: Colors.white),
                    SizedBox(width: 6),
                    Text(
                      'SUBSCRIBE',
                      style: TextStyle(
                        color: Colors.white,
                        fontSize: 10,
                        fontWeight: FontWeight.bold,
                        letterSpacing: 0.5,
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ),

        // 9. SFX Audio Foley Pill Indicator
        if (sfx != null && sfx.isNotEmpty)
          Positioned(
            top: 36,
            right: 12,
            child: Container(
              padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 3),
              decoration: BoxDecoration(
                color: Colors.black.withValues(alpha: 0.8),
                borderRadius: BorderRadius.circular(4),
                border: Border.all(color: themeColor.withValues(alpha: 0.6)),
              ),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Icon(LucideIcons.volume2, size: 10, color: themeColor),
                  const SizedBox(width: 4),
                  Text(
                    sfx.replaceAll('SFX_', ''),
                    style: TextStyle(
                      color: themeColor,
                      fontSize: 8,
                      fontWeight: FontWeight.bold,
                      fontFamily: 'monospace',
                    ),
                  ),
                ],
              ),
            ),
          ),
      ],
    );
  }
}

class _ConfettiParticlesPainter extends CustomPainter {
  _ConfettiParticlesPainter({required this.color});
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final colors = [
      color,
      const Color(0xFFFF007F),
      const Color(0xFF00E5FF),
      const Color(0xFFFFD700),
      const Color(0xFF00FF66),
    ];
    final paint = Paint()..style = PaintingStyle.fill;

    final particles = [
      Offset(size.width * 0.2, size.height * 0.25),
      Offset(size.width * 0.35, size.height * 0.18),
      Offset(size.width * 0.65, size.height * 0.22),
      Offset(size.width * 0.8, size.height * 0.3),
      Offset(size.width * 0.15, size.height * 0.6),
      Offset(size.width * 0.85, size.height * 0.55),
      Offset(size.width * 0.3, size.height * 0.7),
      Offset(size.width * 0.7, size.height * 0.68),
    ];

    for (int i = 0; i < particles.length; i++) {
      paint.color = colors[i % colors.length];
      canvas.drawCircle(particles[i], (i % 2 == 0) ? 4.0 : 3.0, paint);
    }
  }

  @override
  bool shouldRepaint(covariant CustomPainter oldDelegate) => false;
}

/// Bar kontrol waktu dan tombol play/pause.
/// Panggung preview Review: Live Edit dan Preview Motion berdampingan, masing-masing dengan header.
class _ReviewPreviewStage extends StatelessWidget {
  const _ReviewPreviewStage({
    required this.live,
    required this.motion,
    this.liveBadge,
    this.motionTrailing = const [],
  });

  final Widget live;
  final Widget motion;
  final String? liveBadge;
  final List<Widget> motionTrailing;

  @override
  Widget build(BuildContext context) {
    return Row(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Expanded(
          child: _pane(
            icon: LucideIcons.scissors,
            title: 'Live Edit',
            subtitle: 'Proxy + overlay langsung',
            trailing: [
              if (liveBadge != null) _StageTag(liveBadge!, CfColors.brand),
            ],
            child: live,
          ),
        ),
        const SizedBox(width: CfSpace.s3),
        Expanded(
          child: _pane(
            icon: LucideIcons.sparkles,
            title: 'Preview Motion',
            subtitle: 'Hasil render',
            trailing: motionTrailing,
            child: motion,
          ),
        ),
      ],
    );
  }

  Widget _pane({
    required IconData icon,
    required String title,
    required String subtitle,
    required List<Widget> trailing,
    required Widget child,
  }) {
    return Container(
      decoration: BoxDecoration(
        color: const Color(0xFF0B0D12),
        borderRadius: CfRadius.bLg,
        border: Border.all(color: CfColors.border),
      ),
      child: Column(
        children: [
          SizedBox(
            height: 32,
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: CfSpace.s3),
              child: Row(
                children: [
                  Icon(icon, size: 13, color: CfColors.textSecondary),
                  const SizedBox(width: 6),
                  Expanded(
                    child: Text.rich(
                      TextSpan(
                        children: [
                          TextSpan(
                            text: title,
                            style: const TextStyle(
                              color: CfColors.textPrimary,
                              fontSize: 12,
                              fontWeight: FontWeight.w600,
                            ),
                          ),
                          TextSpan(
                            text: '  $subtitle',
                            style: const TextStyle(
                              color: CfColors.textTertiary,
                              fontSize: 10.5,
                            ),
                          ),
                        ],
                      ),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                    ),
                  ),
                  for (final w in trailing) ...[const SizedBox(width: 4), w],
                ],
              ),
            ),
          ),
          const Divider(height: 1, color: CfColors.border),
          Expanded(
            child: Padding(
              padding: const EdgeInsets.all(CfSpace.s2),
              child: Center(
                child: AspectRatio(aspectRatio: 9 / 16, child: child),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _StageTag extends StatelessWidget {
  const _StageTag(this.label, this.color);

  final String label;
  final Color color;

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
      decoration: BoxDecoration(
        color: color.withValues(alpha: 0.15),
        borderRadius: CfRadius.bXs,
        border: Border.all(color: color.withValues(alpha: 0.5)),
      ),
      child: Text(
        label,
        style: TextStyle(
          color: color,
          fontSize: 9.5,
          fontWeight: FontWeight.w700,
        ),
      ),
    );
  }
}

class _StageIconButton extends StatelessWidget {
  const _StageIconButton({
    required this.icon,
    required this.tooltip,
    this.onPressed,
  });

  /// null = sedang memproses (spinner).
  final IconData? icon;
  final String tooltip;
  final VoidCallback? onPressed;

  @override
  Widget build(BuildContext context) {
    return IconButton(
      tooltip: tooltip,
      onPressed: onPressed,
      iconSize: 14,
      visualDensity: VisualDensity.compact,
      padding: EdgeInsets.zero,
      constraints: const BoxConstraints(minWidth: 26, minHeight: 26),
      color: CfColors.textSecondary,
      icon: icon == null
          ? const SizedBox(
              width: 12,
              height: 12,
              child: CircularProgressIndicator(
                strokeWidth: 1.6,
                color: CfColors.brand,
              ),
            )
          : Icon(icon),
    );
  }
}

/// Isi pane Preview Motion saat belum ada file preview.
class _MotionStagePlaceholder extends StatelessWidget {
  const _MotionStagePlaceholder({
    required this.hasPlan,
    required this.checking,
    required this.rendering,
    required this.onRender,
  });

  final bool hasPlan;
  final bool checking;
  final bool rendering;
  final VoidCallback onRender;

  @override
  Widget build(BuildContext context) {
    final Widget body;
    if (checking || rendering) {
      body = Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          const SizedBox(
            width: 26,
            height: 26,
            child: CircularProgressIndicator(
              strokeWidth: 2.4,
              color: CfColors.brand,
            ),
          ),
          const SizedBox(height: CfSpace.s3),
          Text(
            rendering ? 'Merender preview motion...' : 'Memeriksa preview...',
            textAlign: TextAlign.center,
            style: const TextStyle(color: CfColors.textSecondary, fontSize: 11),
          ),
        ],
      );
    } else if (!hasPlan) {
      body = const Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(LucideIcons.sparkles, size: 28, color: CfColors.textTertiary),
          SizedBox(height: CfSpace.s2),
          Text(
            'Belum ada motion.\nGenerate AI Motion di panel kanan.',
            textAlign: TextAlign.center,
            style: TextStyle(color: CfColors.textTertiary, fontSize: 11),
          ),
        ],
      );
    } else {
      body = Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          const Icon(LucideIcons.film, size: 28, color: CfColors.textTertiary),
          const SizedBox(height: CfSpace.s2),
          const Text(
            'Preview motion belum dirender.',
            textAlign: TextAlign.center,
            style: TextStyle(color: CfColors.textSecondary, fontSize: 11),
          ),
          const SizedBox(height: CfSpace.s3),
          FilledButton.icon(
            style: FilledButton.styleFrom(
              backgroundColor: CfColors.brand,
              foregroundColor: Colors.black,
              visualDensity: VisualDensity.compact,
              textStyle: const TextStyle(
                fontSize: 12,
                fontWeight: FontWeight.w700,
              ),
            ),
            onPressed: onRender,
            icon: const Icon(LucideIcons.play, size: 14),
            label: const Text('Render Preview'),
          ),
        ],
      );
    }
    return DecoratedBox(
      decoration: BoxDecoration(
        color: Colors.black,
        borderRadius: CfRadius.bLg,
        border: Border.all(color: CfColors.border),
      ),
      child: Center(
        child: FittedBox(
          fit: BoxFit.scaleDown,
          child: Padding(
            padding: const EdgeInsets.all(CfSpace.s3),
            child: body,
          ),
        ),
      ),
    );
  }
}

/// Bilah transport ala NLE: navigasi klip, play / ulang, timecode relatif klip, dan aksi keputusan.
class _ReviewTransportBar extends StatelessWidget {
  const _ReviewTransportBar({
    required this.clip,
    required this.index,
    required this.total,
    required this.isPlaying,
    required this.currentMs,
    required this.onPlayToggle,
    required this.onReplay,
    required this.onPrev,
    required this.onNext,
    required this.onReject,
    required this.onApprove,
    required this.onReset,
    required this.onOpenEditor,
  });

  final Clip clip;
  final int index;
  final int total;
  final bool isPlaying;
  final int currentMs;
  final VoidCallback onPlayToggle;
  final VoidCallback onReplay;
  final VoidCallback? onPrev;
  final VoidCallback? onNext;
  final VoidCallback onReject;
  final VoidCallback onApprove;
  final VoidCallback onReset;
  final VoidCallback onOpenEditor;

  static String _fmt(int ms) {
    final cs = (ms.clamp(0, 1 << 30) ~/ 100) % 10;
    final s = ms ~/ 1000;
    return '${(s ~/ 60).toString().padLeft(2, '0')}:${(s % 60).toString().padLeft(2, '0')}.$cs';
  }

  Widget _icon(
    IconData icon,
    String tip,
    VoidCallback? onTap, {
    Color? color,
    double size = 18,
  }) => IconButton(
    tooltip: tip,
    onPressed: onTap,
    iconSize: size,
    visualDensity: VisualDensity.compact,
    color: color ?? CfColors.textPrimary,
    disabledColor: CfColors.textTertiary.withValues(alpha: 0.5),
    icon: Icon(icon),
  );

  @override
  Widget build(BuildContext context) {
    final dur = clip.endMs - clip.startMs;
    final rel = (currentMs - clip.startMs).clamp(0, dur);

    final nav = Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        _icon(LucideIcons.chevronLeft, 'Klip sebelumnya', onPrev),
        Container(
          padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
          decoration: BoxDecoration(
            color: CfColors.surfaceRaised,
            borderRadius: CfRadius.bPill,
            border: Border.all(color: CfColors.border),
          ),
          child: Text(
            '#${index + 1} / $total',
            style: const TextStyle(
              color: CfColors.textPrimary,
              fontSize: 11.5,
              fontWeight: FontWeight.w700,
              fontFamily: 'monospace',
            ),
          ),
        ),
        _icon(LucideIcons.chevronRight, 'Klip berikutnya', onNext),
      ],
    );

    final playback = Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        _icon(LucideIcons.skipBack, 'Ulang dari awal klip', onReplay, size: 16),
        Material(
          color: isPlaying ? CfColors.brand : CfColors.surfaceHigh,
          shape: const CircleBorder(),
          child: InkWell(
            customBorder: const CircleBorder(),
            onTap: onPlayToggle,
            child: SizedBox(
              width: 34,
              height: 34,
              child: Icon(
                isPlaying ? LucideIcons.pause : LucideIcons.play,
                size: 16,
                color: isPlaying ? Colors.black : CfColors.textPrimary,
              ),
            ),
          ),
        ),
        const SizedBox(width: 10),
        Text.rich(
          TextSpan(
            children: [
              TextSpan(
                text: _fmt(rel),
                style: const TextStyle(color: CfColors.textPrimary),
              ),
              TextSpan(
                text: ' / ${_fmt(dur)}',
                style: const TextStyle(color: CfColors.textTertiary),
              ),
            ],
          ),
          style: const TextStyle(fontSize: 12.5, fontFamily: 'monospace'),
        ),
      ],
    );

    return Container(
      padding: const EdgeInsets.symmetric(horizontal: CfSpace.s2, vertical: 4),
      decoration: const BoxDecoration(
        color: CfColors.surface,
        border: Border(
          top: BorderSide(color: CfColors.border),
          bottom: BorderSide(color: CfColors.border),
        ),
      ),
      child: LayoutBuilder(
        builder: (context, box) {
          final wide = box.maxWidth >= 960;
          final actions = Row(
            mainAxisSize: MainAxisSize.min,
            children: wide
                ? [
                    _ActionChipButton(
                      label: 'Tolak',
                      icon: LucideIcons.x,
                      color: CfColors.error,
                      onTap: onReject,
                    ),
                    const SizedBox(width: 6),
                    _ActionChipButton(
                      label: 'Approve',
                      icon: LucideIcons.check,
                      color: CfColors.brand,
                      filled: true,
                      onTap: onApprove,
                    ),
                    const SizedBox(width: 6),
                    _ActionChipButton(
                      label: 'Reset',
                      icon: LucideIcons.rotateCcw,
                      color: CfColors.warning,
                      onTap: onReset,
                    ),
                    const SizedBox(width: 6),
                    _ActionChipButton(
                      label: 'Editor',
                      icon: LucideIcons.edit3,
                      color: CfColors.textPrimary,
                      onTap: onOpenEditor,
                    ),
                  ]
                : [
                    _icon(
                      LucideIcons.x,
                      'Tolak',
                      onReject,
                      color: CfColors.error,
                    ),
                    _icon(
                      LucideIcons.check,
                      'Approve',
                      onApprove,
                      color: CfColors.brand,
                    ),
                    _icon(
                      LucideIcons.rotateCcw,
                      'Reset klip ke asli',
                      onReset,
                      color: CfColors.warning,
                    ),
                    _icon(LucideIcons.edit3, 'Buka di Editor', onOpenEditor),
                  ],
          );
          if (box.maxWidth < 520) {
            return Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                Row(
                  children: [
                    Flexible(
                      child: FittedBox(
                        fit: BoxFit.scaleDown,
                        alignment: Alignment.centerLeft,
                        child: nav,
                      ),
                    ),
                    const SizedBox(width: 4),
                    actions,
                  ],
                ),
                FittedBox(fit: BoxFit.scaleDown, child: playback),
              ],
            );
          }
          return Row(
            children: [
              nav,
              const SizedBox(width: CfSpace.s2),
              Flexible(
                child: FittedBox(
                  fit: BoxFit.scaleDown,
                  alignment: Alignment.centerLeft,
                  child: playback,
                ),
              ),
              const SizedBox(width: CfSpace.s2),
              actions,
            ],
          );
        },
      ),
    );
  }
}

class _ActionChipButton extends StatelessWidget {
  const _ActionChipButton({
    required this.label,
    required this.icon,
    required this.color,
    required this.onTap,
    this.filled = false,
  });

  final String label;
  final IconData icon;
  final Color color;
  final VoidCallback onTap;
  final bool filled;

  @override
  Widget build(BuildContext context) {
    final fg = filled ? Colors.black : color;
    return Material(
      color: filled ? color : Colors.transparent,
      shape: RoundedRectangleBorder(
        borderRadius: CfRadius.bMd,
        side: BorderSide(color: filled ? color : color.withValues(alpha: 0.45)),
      ),
      child: InkWell(
        borderRadius: CfRadius.bMd,
        onTap: onTap,
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              Icon(icon, size: 14, color: fg),
              const SizedBox(width: 5),
              Text(
                label,
                style: TextStyle(
                  color: fg,
                  fontSize: 12,
                  fontWeight: FontWeight.w700,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

// ==========================================
// Generative Studio Canvases & Visual Primitives (v4 / v4.1)
// ==========================================

List<String> _extractBeatItems(Map<String, dynamic>? beat, Clip clip) {
  if (beat != null) {
    // 1. Prioritaskan micro_items jika ada icon eksplisit dari Motion Director
    final microItems = beat['micro_items'] as List<dynamic>?;
    if (microItems != null && microItems.isNotEmpty) {
      final list = <String>[];
      for (final m in microItems) {
        if (m is Map<String, dynamic>) {
          final label = (m['label'] ?? m['id'] ?? '').toString();
          final icon = (m['icon'] ?? '').toString();
          if (icon.isNotEmpty && label.isNotEmpty) {
            list.add('$icon:$label');
          } else if (label.isNotEmpty) {
            list.add(label);
          }
        } else if (m != null) {
          list.add(m.toString());
        }
      }
      if (list.isNotEmpty) return list;
    }

    // 2. Custom layers
    final customLayers = beat['custom']?['layers'] as List<dynamic>?;
    if (customLayers != null) {
      for (final l in customLayers) {
        if (l is Map<String, dynamic> && l['items'] is List) {
          final items = (l['items'] as List).map((e) => e.toString()).toList();
          if (items.isNotEmpty) return items;
        }
      }
    }
    final headline = beat['content']?['headline'] as List<dynamic>?;
    if (headline != null && headline.isNotEmpty) {
      final words = headline.map((e) => e.toString().toUpperCase()).toList();
      if (words.length >= 3) {
        return [words[0], words[1], words[2]];
      } else if (words.length == 2) {
        return [words[0], words[1], 'TOTAL HASIL'];
      } else {
        return [words[0], 'STRATEGI', 'HASIL'];
      }
    }
  }
  return ['MODAL AWAL', 'RETURN 12%', '1 MILIAR'];
}

class _StudioVignetteBackground extends StatelessWidget {
  const _StudioVignetteBackground({required this.canvasTheme});
  final String canvasTheme;

  @override
  Widget build(BuildContext context) {
    final isDark =
        canvasTheme == 'THEME_MINIMAL_DARK' ||
        canvasTheme == 'THEME_NEON_CYBER';
    return Container(
      decoration: BoxDecoration(
        gradient: RadialGradient(
          center: Alignment.center,
          radius: 0.95,
          colors: isDark
              ? [const Color(0xFF1E293B), const Color(0xFF0F172A)]
              : [const Color(0xFFF8F9FA), const Color(0xFFCBD5E1)],
        ),
      ),
    );
  }
}

String _resolveMotionIconAsset(String text, {String? explicitIconId}) {
  const validIcons = {
    'brain_mindset',
    'chart_drop',
    'chart_growth',
    'check_verified',
    'clock_time',
    'coffee_energy',
    'cross_wrong',
    'deal_handshake',
    'dumbbell_gym',
    'fire_effort',
    'gamepad_play',
    'house',
    'laptop_work',
    'lightbulb_idea',
    'medical_health',
    'money_stack',
    'reading',
    'sleeping',
    'smartphone_scroll',
    'storefront_shop',
    'target_bullseye',
    'trophy_winner',
    'university',
    'warning_alert',
  };

  // 1. Jika ada icon ID eksplisit dari micro_items (misal "deal_handshake", "chart_growth", dll)
  if (explicitIconId != null && explicitIconId.isNotEmpty) {
    final cleanId = explicitIconId.toLowerCase().replaceAll(
      RegExp(r'[^a-z0-9_]'),
      '',
    );
    if (validIcons.contains(cleanId)) {
      return 'assets/motion_icons/png/$cleanId.png';
    }
  }

  // 2. Jika text mengandung format 'icon_id:label'
  if (text.contains(':')) {
    final split = text.split(':');
    final candId = split[0].toLowerCase().replaceAll(RegExp(r'[^a-z0-9_]'), '');
    if (validIcons.contains(candId)) {
      return 'assets/motion_icons/png/$candId.png';
    }
  }

  // 3. Resolusi cerdas berdasarkan kata kunci (Keuangan, Compound, Edukasi, Aktivitas)
  final clean = text.toLowerCase().replaceAll(RegExp(r'[^a-z0-9_]'), '');

  // Finansial & Investasi
  if (clean.contains('uang') ||
      clean.contains('cuan') ||
      clean.contains('modal') ||
      clean.contains('duit') ||
      clean.contains('gaji') ||
      clean.contains('profit') ||
      clean.contains('cash') ||
      clean.contains('rupiah') ||
      clean.contains('miliar') ||
      clean.contains('juta') ||
      clean.contains('ribu') ||
      clean.contains('tabung') ||
      clean.contains('deposito') ||
      clean.contains('biaya') ||
      clean.contains('nominal')) {
    return 'assets/motion_icons/png/money_stack.png';
  }
  if (clean.contains('saham') ||
      clean.contains('invest') ||
      clean.contains('growth') ||
      clean.contains('omset') ||
      clean.contains('bullish') ||
      clean.contains('grafik') ||
      clean.contains('chart') ||
      clean.contains('return') ||
      clean.contains('compound') ||
      clean.contains('bunga') ||
      clean.contains('majemuk') ||
      clean.contains('tambah') ||
      clean.contains('pangkat') ||
      clean.contains('rumus') ||
      clean.contains('formula') ||
      clean.contains('hasil') ||
      clean.contains('untung') ||
      clean.contains('persen') ||
      clean.contains('naik') ||
      clean.contains('lonjak')) {
    return 'assets/motion_icons/png/chart_growth.png';
  }
  if (clean.contains('rugi') ||
      clean.contains('turun') ||
      clean.contains('anjlok') ||
      clean.contains('loss') ||
      clean.contains('bangkrut') ||
      clean.contains('minus')) {
    return 'assets/motion_icons/png/chart_drop.png';
  }
  if (clean.contains('dagang') ||
      clean.contains('bisnis') ||
      clean.contains('deal') ||
      clean.contains('jual') ||
      clean.contains('nego') ||
      clean.contains('usaha') ||
      clean.contains('partner') ||
      clean.contains('handshake') ||
      clean.contains('kontrak') ||
      clean.contains('rekan')) {
    return 'assets/motion_icons/png/deal_handshake.png';
  }
  if (clean.contains('sukses') ||
      clean.contains('menang') ||
      clean.contains('juara') ||
      clean.contains('goal') ||
      clean.contains('piala') ||
      clean.contains('prestasi') ||
      clean.contains('kaya') ||
      clean.contains('capai')) {
    return 'assets/motion_icons/png/trophy_winner.png';
  }
  if (clean.contains('target') ||
      clean.contains('tujuan') ||
      clean.contains('visi') ||
      clean.contains('sasaran') ||
      clean.contains('bullseye') ||
      clean.contains('fokus') ||
      clean.contains('poin') ||
      clean.contains('langkah') ||
      clean.contains('step')) {
    return 'assets/motion_icons/png/target_bullseye.png';
  }
  if (clean.contains('ide') ||
      clean.contains('solusi') ||
      clean.contains('kreatif') ||
      clean.contains('inovasi') ||
      clean.contains('insight') ||
      clean.contains('tips') ||
      clean.contains('trik') ||
      clean.contains('strategi') ||
      clean.contains('cara')) {
    return 'assets/motion_icons/png/lightbulb_idea.png';
  }
  if (clean.contains('mindset') ||
      clean.contains('otak') ||
      clean.contains('logika') ||
      clean.contains('mental') ||
      clean.contains('pikir') ||
      clean.contains('cerdas') ||
      clean.contains('filosofi') ||
      clean.contains('paham')) {
    return 'assets/motion_icons/png/brain_mindset.png';
  }
  if (clean.contains('kuliah') ||
      clean.contains('kampus') ||
      clean.contains('sekolah') ||
      clean.contains('univ') ||
      clean.contains('akademik')) {
    return 'assets/motion_icons/png/university.png';
  }
  if (clean.contains('pulang') ||
      clean.contains('rumah') ||
      clean.contains('home') ||
      clean.contains('kos') ||
      clean.contains('kamar')) {
    return 'assets/motion_icons/png/house.png';
  }
  if (clean.contains('belajar') ||
      clean.contains('buku') ||
      clean.contains('baca') ||
      clean.contains('study') ||
      clean.contains('ilmu') ||
      clean.contains('edukasi')) {
    return 'assets/motion_icons/png/reading.png';
  }
  if (clean.contains('turu') ||
      clean.contains('tidur') ||
      clean.contains('istirahat') ||
      clean.contains('rebahan') ||
      clean.contains('sleep')) {
    return 'assets/motion_icons/png/sleeping.png';
  }
  if (clean.contains('waktu') ||
      clean.contains('jam') ||
      clean.contains('durasi') ||
      clean.contains('time') ||
      clean.contains('deadline') ||
      clean.contains('tahun') ||
      clean.contains('bulan') ||
      clean.contains('hari') ||
      clean.contains('lama')) {
    return 'assets/motion_icons/png/clock_time.png';
  }
  if (clean.contains('kerja') ||
      clean.contains('coding') ||
      clean.contains('kantor') ||
      clean.contains('remote') ||
      clean.contains('laptop') ||
      clean.contains('work')) {
    return 'assets/motion_icons/png/laptop_work.png';
  }
  if (clean.contains('effort') ||
      clean.contains('semangat') ||
      clean.contains('api') ||
      clean.contains('hustle') ||
      clean.contains('disiplin') ||
      clean.contains('konsisten')) {
    return 'assets/motion_icons/png/fire_effort.png';
  }
  if (clean.contains('benar') ||
      clean.contains('valid') ||
      clean.contains('oke') ||
      clean.contains('done') ||
      clean.contains('centang') ||
      clean.contains('setuju') ||
      clean.contains('terbukti') ||
      clean.contains('fakta')) {
    return 'assets/motion_icons/png/check_verified.png';
  }
  if (clean.contains('bahaya') ||
      clean.contains('awas') ||
      clean.contains('risiko') ||
      clean.contains('masalah') ||
      clean.contains('error') ||
      clean.contains('warning')) {
    return 'assets/motion_icons/png/warning_alert.png';
  }
  if (clean.contains('salah') ||
      clean.contains('jangan') ||
      clean.contains('gagal') ||
      clean.contains('stop') ||
      clean.contains('tolak') ||
      clean.contains('bukan')) {
    return 'assets/motion_icons/png/cross_wrong.png';
  }

  // DEFAULT FALLBACK: selalu kembalikan ikon motion yang relevan dan ada di disk
  return 'assets/motion_icons/png/chart_growth.png';
}

class _StudioInterludeCanvas extends StatelessWidget {
  const _StudioInterludeCanvas({
    required this.canvasTheme,
    required this.themeColor,
    required this.headline,
    required this.items,
    this.isTitleCard = false,
  });

  final String canvasTheme;
  final Color themeColor;
  final String headline;
  final List<String> items;
  final bool isTitleCard;

  @override
  Widget build(BuildContext context) {
    final isDark =
        canvasTheme == 'THEME_MINIMAL_DARK' ||
        canvasTheme == 'THEME_NEON_CYBER';
    final cardBg = isDark ? const Color(0xFF1E2433) : Colors.white;
    final textColor = isDark ? Colors.white : const Color(0xFF0F172A);

    return Stack(
      children: [
        Positioned.fill(
          child: _StudioVignetteBackground(canvasTheme: canvasTheme),
        ),
        Center(
          child: Container(
            width: 232,
            margin: const EdgeInsets.symmetric(horizontal: 14),
            padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 18),
            decoration: BoxDecoration(
              color: cardBg,
              borderRadius: BorderRadius.circular(16),
              border: Border.all(
                color: isDark ? Colors.white12 : const Color(0xFFE2E8F0),
                width: 1.5,
              ),
              boxShadow: [
                BoxShadow(
                  color: Colors.black.withValues(alpha: isDark ? 0.35 : 0.08),
                  blurRadius: 18,
                  offset: const Offset(0, 8),
                ),
              ],
            ),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                Container(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 10,
                    vertical: 4,
                  ),
                  decoration: BoxDecoration(
                    color: const Color(0xFFE11D2E),
                    borderRadius: BorderRadius.circular(12),
                  ),
                  child: Text(
                    isTitleCard ? 'KUNCI SUKSES' : 'RINGKASAN POIN',
                    style: const TextStyle(
                      color: Colors.white,
                      fontSize: 9,
                      fontWeight: FontWeight.w900,
                      fontFamily: 'monospace',
                      letterSpacing: 0.8,
                    ),
                  ),
                ),
                const SizedBox(height: 12),
                Text(
                  headline.toUpperCase(),
                  textAlign: TextAlign.center,
                  maxLines: 2,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    color: textColor,
                    fontSize: 14,
                    fontWeight: FontWeight.w900,
                    letterSpacing: -0.2,
                    height: 1.25,
                  ),
                ),
                const SizedBox(height: 14),
                if (!isTitleCard) ...[
                  ...items.take(4).map((it) {
                    final parts = it.contains(':') ? it.split(':') : <String>[];
                    final explicitIcon = parts.length > 1 ? parts[0] : null;
                    final rawText = parts.length > 1
                        ? parts.sublist(1).join(':')
                        : it;
                    final cleanText = rawText
                        .replaceAll(RegExp(r'^\d+\s*\|\s*'), '')
                        .replaceAll(RegExp(r'^[^\w]+'), '')
                        .trim();
                    final iconAsset = _resolveMotionIconAsset(
                      cleanText,
                      explicitIconId: explicitIcon,
                    );
                    return Container(
                      margin: const EdgeInsets.only(bottom: 8),
                      padding: const EdgeInsets.symmetric(
                        horizontal: 10,
                        vertical: 7,
                      ),
                      decoration: BoxDecoration(
                        color: isDark
                            ? const Color(0xFF283144)
                            : const Color(0xFFF1F5F9),
                        borderRadius: BorderRadius.circular(10),
                        border: Border.all(
                          color: isDark
                              ? Colors.white10
                              : const Color(0xFFE2E8F0),
                        ),
                      ),
                      child: Row(
                        children: [
                          Image.asset(
                            iconAsset,
                            width: 26,
                            height: 26,
                            fit: BoxFit.contain,
                            errorBuilder: (context, error, stackTrace) =>
                                Container(
                                  width: 8,
                                  height: 8,
                                  decoration: const BoxDecoration(
                                    color: Color(0xFFE11D2E),
                                    shape: BoxShape.circle,
                                  ),
                                ),
                          ),
                          const SizedBox(width: 8),
                          Expanded(
                            child: Text(
                              cleanText,
                              style: TextStyle(
                                color: textColor,
                                fontSize: 10.5,
                                fontWeight: FontWeight.bold,
                                fontFamily: 'monospace',
                              ),
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                            ),
                          ),
                        ],
                      ),
                    );
                  }),
                ] else ...[
                  Text(
                    'Prinsip ini terbukti menghasilkan dampak eksponensial dalam jangka panjang.',
                    textAlign: TextAlign.center,
                    style: TextStyle(
                      color: isDark ? Colors.white70 : const Color(0xFF475569),
                      fontSize: 11,
                      height: 1.35,
                    ),
                  ),
                ],
              ],
            ),
          ),
        ),
      ],
    );
  }
}

class _SplitScreenCanvas extends StatelessWidget {
  const _SplitScreenCanvas({
    required this.canvasTheme,
    required this.themeColor,
    required this.videoController,
    required this.items,
  });

  final String canvasTheme;
  final Color themeColor;
  final VideoPlayerController videoController;
  final List<String> items;

  @override
  Widget build(BuildContext context) {
    return Stack(
      children: [
        Positioned.fill(
          child: _StudioVignetteBackground(canvasTheme: canvasTheme),
        ),
        // Frame Kartu Video di sebelah Kiri
        Positioned(
          left: 10,
          top: 65,
          bottom: 65,
          width: 136,
          child: Container(
            decoration: BoxDecoration(
              borderRadius: BorderRadius.circular(12),
              border: Border.all(color: Colors.white, width: 2),
              boxShadow: [
                BoxShadow(
                  color: Colors.black.withValues(alpha: 0.25),
                  blurRadius: 12,
                  offset: const Offset(0, 4),
                ),
              ],
            ),
            child: ClipRRect(
              borderRadius: BorderRadius.circular(10),
              child: FittedBox(
                fit: BoxFit.cover,
                child: SizedBox(
                  width: videoController.value.size.width > 0
                      ? videoController.value.size.width
                      : 360,
                  height: videoController.value.size.height > 0
                      ? videoController.value.size.height
                      : 640,
                  child: VideoPlayer(videoController),
                ),
              ),
            ),
          ),
        ),
        // Panah Merah Menunjuk ke Kartu Video (Stiker Sketsa)
        Positioned(
          left: 130,
          top: 210,
          child: TweenAnimationBuilder<double>(
            tween: Tween(begin: 0.0, end: 1.0),
            duration: const Duration(milliseconds: 350),
            builder: (context, val, child) {
              return Transform.translate(
                offset: Offset(4 * (1.0 - (val * 2 - 1).abs()), 0),
                child: Image.asset(
                  'assets/stickers/png/sketch_arrow_curved.png',
                  width: 32,
                  height: 32,
                  fit: BoxFit.contain,
                  errorBuilder: (context, error, stackTrace) => const Icon(
                    LucideIcons.arrowLeft,
                    color: Color(0xFFE11D2E),
                    size: 20,
                  ),
                ),
              );
            },
          ),
        ),
        // Kolom 3 Kartu Pill Cascading di Kanan
        Positioned(
          right: 8,
          top: 80,
          bottom: 80,
          width: 106,
          child: Column(
            mainAxisAlignment: MainAxisAlignment.spaceEvenly,
            children: items.take(3).map((it) {
              final parts = it.contains(':') ? it.split(':') : <String>[];
              final explicitIcon = parts.length > 1 ? parts[0] : null;
              final rawText = parts.length > 1
                  ? parts.sublist(1).join(':')
                  : it;
              final cleanText = rawText
                  .replaceAll(RegExp(r'^[^\w]+'), '')
                  .trim();
              final iconAsset = _resolveMotionIconAsset(
                cleanText,
                explicitIconId: explicitIcon,
              );
              return Container(
                width: double.infinity,
                padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 7),
                decoration: BoxDecoration(
                  color: Colors.white,
                  borderRadius: BorderRadius.circular(10),
                  border: Border.all(
                    color: const Color(0xFFE11D2E),
                    width: 1.5,
                  ),
                  boxShadow: [
                    BoxShadow(
                      color: Colors.black.withValues(alpha: 0.12),
                      blurRadius: 8,
                      offset: const Offset(0, 3),
                    ),
                  ],
                ),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Image.asset(
                      iconAsset,
                      width: 24,
                      height: 24,
                      fit: BoxFit.contain,
                      errorBuilder: (context, error, stackTrace) =>
                          const SizedBox.shrink(),
                    ),
                    const SizedBox(height: 3),
                    Container(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 5,
                        vertical: 2,
                      ),
                      decoration: BoxDecoration(
                        color: const Color(0xFFE11D2E),
                        borderRadius: BorderRadius.circular(6),
                      ),
                      child: const Text(
                        'POIN',
                        style: TextStyle(
                          color: Colors.white,
                          fontSize: 7.5,
                          fontWeight: FontWeight.w900,
                          fontFamily: 'monospace',
                        ),
                      ),
                    ),
                    const SizedBox(height: 4),
                    Text(
                      cleanText,
                      textAlign: TextAlign.center,
                      maxLines: 2,
                      overflow: TextOverflow.ellipsis,
                      style: const TextStyle(
                        color: Color(0xFF0F172A),
                        fontSize: 9.5,
                        fontWeight: FontWeight.w900,
                        fontFamily: 'monospace',
                        height: 1.15,
                      ),
                    ),
                  ],
                ),
              );
            }).toList(),
          ),
        ),
      ],
    );
  }
}

class _BlurQuoteCanvas extends StatelessWidget {
  const _BlurQuoteCanvas({
    required this.videoController,
    required this.quoteText,
    required this.themeColor,
  });

  final VideoPlayerController videoController;
  final String quoteText;
  final Color themeColor;

  @override
  Widget build(BuildContext context) {
    return Stack(
      children: [
        // Video di background dengan heavy blur 16px
        Positioned.fill(
          child: ImageFiltered(
            imageFilter: ui.ImageFilter.blur(sigmaX: 16.0, sigmaY: 16.0),
            child: FittedBox(
              fit: BoxFit.cover,
              child: SizedBox(
                width: videoController.value.size.width > 0
                    ? videoController.value.size.width
                    : 360,
                height: videoController.value.size.height > 0
                    ? videoController.value.size.height
                    : 640,
                child: VideoPlayer(videoController),
              ),
            ),
          ),
        ),
        // Translucent dark tint
        Positioned.fill(
          child: Container(color: Colors.black.withValues(alpha: 0.35)),
        ),
        // Center Floating Editorial Quote Card
        Center(
          child: Container(
            width: 232,
            margin: const EdgeInsets.symmetric(horizontal: 14),
            padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 20),
            decoration: BoxDecoration(
              color: Colors.white,
              borderRadius: BorderRadius.circular(16),
              border: Border.all(color: const Color(0xFFE11D2E), width: 1.5),
              boxShadow: [
                BoxShadow(
                  color: Colors.black.withValues(alpha: 0.25),
                  blurRadius: 20,
                  offset: const Offset(0, 8),
                ),
              ],
            ),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                Container(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 10,
                    vertical: 3,
                  ),
                  decoration: BoxDecoration(
                    color: const Color(0xFFE11D2E),
                    borderRadius: BorderRadius.circular(10),
                  ),
                  child: const Text(
                    '“ PRINSIP PENTING ”',
                    style: TextStyle(
                      color: Colors.white,
                      fontSize: 9,
                      fontWeight: FontWeight.w900,
                      fontFamily: 'monospace',
                      letterSpacing: 0.6,
                    ),
                  ),
                ),
                const SizedBox(height: 12),
                Text(
                  '“ $quoteText ”',
                  textAlign: TextAlign.center,
                  maxLines: 4,
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(
                    fontFamily: 'Georgia',
                    fontStyle: FontStyle.italic,
                    fontSize: 13,
                    fontWeight: FontWeight.w700,
                    color: Color(0xFF0F172A),
                    height: 1.35,
                  ),
                ),
                const SizedBox(height: 10),
                const Text(
                  '— KUNCI INVESTASI',
                  style: TextStyle(
                    fontFamily: 'monospace',
                    fontSize: 8.5,
                    fontWeight: FontWeight.bold,
                    color: Color(0xFF64748B),
                  ),
                ),
              ],
            ),
          ),
        ),
      ],
    );
  }
}

class _HandDrawnSketchOvalPainter extends CustomPainter {
  const _HandDrawnSketchOvalPainter({required this.color});
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = 2.8
      ..strokeCap = StrokeCap.round;

    final rect1 = Rect.fromCenter(
      center: Offset(size.width / 2, size.height / 2),
      width: size.width * 0.88,
      height: size.height * 0.72,
    );
    canvas.drawOval(rect1, paint);

    final paint2 = Paint()
      ..color = color.withValues(alpha: 0.7)
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.8
      ..strokeCap = StrokeCap.round;
    final rect2 = Rect.fromCenter(
      center: Offset(size.width / 2 + 1.5, size.height / 2 - 1.0),
      width: size.width * 0.90,
      height: size.height * 0.75,
    );
    canvas.drawOval(rect2, paint2);
  }

  @override
  bool shouldRepaint(covariant CustomPainter oldDelegate) => false;
}
