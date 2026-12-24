// ignore_for_file: unused_element_parameter, unused_field, prefer_final_fields
import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:audioplayers/audioplayers.dart';
import 'package:desktop_drop/desktop_drop.dart';
import 'package:file_picker/file_picker.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';
import 'package:video_player/video_player.dart';
import '../../../core/network/api_client.dart';
import '../../../core/network/websocket_client.dart';
import '../../../core/models/caption.dart';
import '../../../core/models/clip.dart';
import '../../../core/models/source.dart' as cf_src;
import '../../../core/models/transcript_word.dart';
import '../../../core/providers/clipforge_providers.dart';
import '../../../core/responsive/adaptive_layout.dart';
import '../../../core/theme/cf_colors.dart';
import '../../../core/theme/cf_radius.dart';
import '../../../core/theme/cf_space.dart';
import '../../../core/widgets/cf_button.dart';
import '../../../core/widgets/capcut_caption_overlay.dart';
import '../../../core/widgets/clip_range_panel.dart';
import '../../../core/widgets/floating_progress_chip.dart';
import '../../../core/widgets/task_error_dialog.dart';
import '../../../core/models/timeline_effects.dart';
import '../widgets/export_dialog.dart';
import '../../../core/widgets/motion_preview_player.dart';
import '../../../core/widgets/motion_beats_timeline_strip.dart';
import '../../../core/widgets/clip_timeline.dart';
import '../../../core/widgets/preview_timeline_split.dart';
import '../../../core/models/media_overlay.dart';
import '../../../core/models/motion_text_layout.dart';
import '../../../core/providers/motion_text_providers.dart';
import '../widgets/media_panel.dart';
import '../widgets/ae_asset_slots_bar.dart';
import '../widgets/motion_text_layer.dart';
import '../widgets/text_motion_curves.dart';
import '../../../core/models/clip_angle.dart';
import '../../../core/models/gaming_layout.dart';
import '../../../core/widgets/gaming_composition_panel.dart';
import '../../../core/motion/clip_edit_controller.dart';
import '../../../core/motion/editor_scene_source.dart';
import '../../../core/motion/flash_blur.dart';
import '../../../core/motion/motion_camera_sampler.dart';
import '../../../core/motion/motion_edit_commands.dart';
import '../../thumbnail_studio/widgets/editor_cover_workspace.dart';
import '../../../core/widgets/angle_framed_video.dart';
import '../../../core/widgets/mirror_video.dart';
import '../widgets/angle_panel.dart';
import '../widgets/gaming_split_view.dart';
import '../../../core/providers/media_providers.dart';
import '../../thumbnail_studio/widgets/generate_thumbnail_button.dart';

class EditorScreen extends ConsumerStatefulWidget {
  const EditorScreen({super.key, this.initialClip, this.clipId});

  final Clip? initialClip;
  final String? clipId;

  @override
  ConsumerState<EditorScreen> createState() => _EditorScreenState();
}

class _EditorScreenState extends ConsumerState<EditorScreen> {
  VideoPlayerController? _videoController;
  bool _isPlaying = false;
  bool _isPlayerLoading = false;
  bool _hasPlayerError = false;

  /// Posisi playback di luar setState: hanya widget yang memakainya yang dibangun ulang.
  final ValueNotifier<int> _playbackMs = ValueNotifier<int>(0);
  String? _loadedVideoUrl;
  bool _isMotionPreviewLoading = false;
  bool _isMotionPreviewRendering = false;
  String? _motionPreviewError;

  // Tab aktif (0: Format, 1: Audio, 2: Text, 3: Effects, 4: Overlay, 5: Captions, 6: Media)
  int _activeTabIndex = 0;

  /// File sedang ditarik dari Explorer di atas editor.
  final ValueNotifier<bool> _dragOverNotifier = ValueNotifier<bool>(false);
  bool _coverMode = false;
  bool _showToolPanel = false;
  bool _showSafeZone = false;

  // --- State Top Bar & Export ---
  String _exportResolution = '1080p';

  // --- State Tab 0: Format & Crop (Grid 2 Kolom) ---
  String _selectedAspectRatio = '9:16';

  /// Default motion = Auto-Frame; Blur BG hanya jika user / edit_spec memilih.
  String _selectedCropMode = 'auto_frame';
  GamingLayout _gamingLayout = GamingLayout.defaults();

  // --- State Tab 2: Text & Typography (Template Hook Visual) ---
  late TextEditingController _headlineController;
  bool _showHeadline = true;
  String _hookTemplate = 'classy';
  String _selectedFont = 'Montserrat';
  String _selectedWeight = 'Regular';
  int _selectedAlignIndex = 1;
  int _selectedCaseIndex = 0;
  Color _selectedTextColor = Colors.white;

  // --- State Tab 1: Audio & Music ---
  bool _noiseReduction = true;
  bool _loudnessNormalization = true;
  double _volumeLevel = 1.0;
  List<_SfxItem>? _sfxCatalog;
  String _sfxQuery = '';
  String? _sfxAddingId;

  // --- State Tab 4: Overlay & Brand Kit ---
  int _overlaySubTab = 0;
  bool _showWatermark = true;
  String _watermarkType = 'Text';
  late TextEditingController _watermarkController;
  String _watermarkText = '@username';
  int _watermarkOutlinePx = 1;

  /// Watermark gambar: file apa saja di library media klip (PNG/WebP/JPG).
  static const String _kWmExampleAsset =
      'assets/images/watermark_motionklip.png';
  static const String _kWmExampleFileName = 'watermark_motionklip.png';
  static const String _kWmSegId = '__wm_embed';
  String? _watermarkFile;
  String? _watermarkLabel;
  String? _watermarkUrl;

  /// Posisi & ukuran PNG (0..1 untuk x/y pusat; scale = fraksi lebar kanvas).
  double _watermarkX = 0.5;
  double _watermarkY = 0.5;
  double _watermarkScale = 1.0;

  /// Offset ms relatif awal klip: kapan watermark mulai tampil.
  int _watermarkStartMs = 0;

  /// Offset ms relatif akhir tampilan; diabaikan bila [_watermarkUntilEnd].
  int _watermarkEndMs = 0;
  bool _watermarkUntilEnd = true;
  bool _watermarkSyncing = false;

  /// Setelah bake watermark/close selesai, pindah ke pane Preview Motion.
  bool _showBakeAfterNextRefresh = false;

  /// Debounce simpan X/Y/scale tanpa memicu bake berat tiap geser slider.
  Timer? _wmXformSave;
  bool _showTimerBar = true;
  bool _showIntroOutro = false;

  /// Close footage (outro) — disisipkan setelah video habis (tidak memotong isi).
  static const String _kCloseSegId = '__close_footage';
  static const String _kCloseExamplePath = 'workspace/outro_example.mov';
  bool _closeFootageEnabled = false;
  String? _closeFootageFile;
  String? _closeFootageLabel;
  int _closeFootageDurationMs = 0;
  bool _closeFootageSyncing = false;

  /// Hook depan (intro) — footage manual di depan, atau cold-open dari potongan sumber.
  static const String _kHookSegId = '__hook_footage';
  bool _hookFootageEnabled = false;
  String? _hookFootageFile;
  String? _hookFootageLabel;
  int _hookFootageDurationMs = 0;
  bool _hookFootageSyncing = false;
  bool _coldOpenEnabled = false;
  int _coldOpenStartMs = 0;
  int _coldOpenEndMs = 0;
  String? _coldOpenText;
  bool _suggestingHook = false;

  /// Chip progres mengambang (bake / watermark / close / angle / motion).
  String? _workChipTitle;
  String? _workChipDetail;
  double? _workChipPercent;
  FloatingProgressPhase _workChipPhase = FloatingProgressPhase.running;
  Timer? _workChipPoll;
  Timer? _workChipHide;
  StreamSubscription<WsEvent>? _wsWorkSub;
  int _lastWorkWsSeq = 0;
  int? _workChipQueuePos;
  String? _workChipWaitReason;
  int? _workChipEtaSeconds;
  bool _workChipStalled = false;
  final Stopwatch _workChipWatch = Stopwatch();
  double? _lastServerWorkPct;
  int _lastWorkAdvanceSec = 0;

  // --- State Tab 3: Effects (segmen di track Efek timeline, tidak pernah otomatis) ---
  final ClipTimelineController _timelineCtl = ClipTimelineController();
  double _newEffectSec = 3.0;

  // --- State Tab 5: Captions Animasi CapCut (PRD §16.1) ---
  bool _showCaptions = true;
  String _captionPreset = 'futuristic';
  String _captionActiveColor = '#FFE600';
  double _captionPositionY = 0.72;
  bool _captionUppercase = true;
  String _captionAnimation = 'pop';
  double _captionFontSize = 18.0;
  bool _isGeneratingText = false;
  bool _captionInitialized = false;
  bool _isHeadlineDirty = false;
  bool _isTrimming = false;
  bool _isExportOpening = false;
  bool _hookTemplateListMode = false;
  ({Clip clip, int startMs, int endMs})? _queuedTrim;
  final Map<String, int> _trimSeqByClip = {};
  int? _pendingTrimStartMs;
  int? _pendingTrimEndMs;
  String? _loadedClipId;
  String? _loadedSourceId;
  int? _loadedStartMs;
  int? _loadedEndMs;

  Clip? _currentClip;

  /// Tick reset terakhir yang sudah diterapkan ke state lokal Editor.
  int _appliedResetTick = 0;

  /// Mix SFX timeline ke Live Edit (satu preview proxy; Bake opsional).
  final _LiveSfxMixer _liveSfx = _LiveSfxMixer();

  /// Undo/redo edit_spec + motion_spec (snapshot).
  final MotionEditCommandStack _editUndo = MotionEditCommandStack();

  /// `false` = Live (proxy + layer, 1 decoder). `true` = Bake (hanya MP4 bake).
  /// Tidak pernah mount keduanya bersamaan.
  bool _previewBakeMode = false;

  @override
  void initState() {
    super.initState();
    _currentClip = widget.initialClip;
    _headlineController = TextEditingController(
      text:
          widget.initialClip?.hookHeadline ??
          widget.initialClip?.title ??
          'Klip Keren',
    );
    _watermarkController = TextEditingController(text: _watermarkText);
    HardwareKeyboard.instance.addHandler(_onPasteKey);
    _isHeadlineDirty = false;
    if (widget.initialClip != null) {
      _initEditSettingsFromClip(widget.initialClip!);
      _initCaptionsFromClip(widget.initialClip!);
      _syncAnglesLive(widget.initialClip);
    }
  }

  void _initCaptionsFromClip(Clip clip, {bool force = false}) {
    if (_captionInitialized && !force) return;
    final editSpec = clip.editSpec ?? {};
    _showHeadline = editSpec['show_headline'] as bool? ?? true;
    final cap = editSpec['captions'] as Map<String, dynamic>? ?? {};
    _captionPreset = cap['preset'] as String? ?? 'futuristic';
    _captionActiveColor = cap['active_word_color'] as String? ?? '#FFE600';
    _captionPositionY = (cap['position_y'] as num?)?.toDouble() ?? 0.72;
    _captionUppercase = cap['uppercase'] as bool? ?? true;
    _captionAnimation = cap['animation'] as String? ?? 'pop';
    _captionFontSize = (cap['font_size'] as num?)?.toDouble() ?? 18.0;
    _captionInitialized = true;
  }

  /// Format awal dari motion plan — jangan default ke Blur BG.
  String _cropModeFromMotion(Clip clip) {
    final style = clip.motionSpec?['clip_style'];
    final styleMap = style is Map ? Map<String, dynamic>.from(style) : null;
    final styleId = styleMap?['id'] as String? ??
        clip.editSpec?['style_id'] as String?;
    if (isGamingStyleId(styleId)) return 'gaming';
    final cam = styleMap?['camera'];
    final framing = cam is Map ? cam['framing'] as String? : null;
    return switch (framing) {
      'blur_fill' => 'blur_bg',
      'letterbox' => 'black_bg',
      'frame_3x4' => 'square',
      'crop' => 'auto_frame',
      _ => clip.hasMotionPlan ? 'auto_frame' : 'blur_bg',
    };
  }

  void _initEditSettingsFromClip(Clip clip) {
    final spec = clip.editSpec ?? {};
    _selectedAspectRatio = spec['aspect_ratio'] as String? ?? '9:16';
    final rawCrop = spec['crop_mode'] as String?;
    if (rawCrop == null || rawCrop.isEmpty) {
      _selectedCropMode = _cropModeFromMotion(clip);
    } else {
      _selectedCropMode = rawCrop == 'center'
          ? 'auto_frame'
          : rawCrop == 'blur_fill'
          ? 'blur_bg'
          : rawCrop;
    }
    _hookTemplate = spec['hook_template'] as String? ?? 'classy';
    _selectedFont = spec['font'] as String? ?? 'Geist';
    _selectedWeight = spec['weight'] as String? ?? 'Regular';
    _selectedAlignIndex = (spec['align'] as num?)?.toInt() ?? 1;
    _selectedCaseIndex = (spec['case'] as num?)?.toInt() ?? 0;
    _showHeadline = spec['show_headline'] as bool? ?? true;
    _noiseReduction = spec['noise_reduction'] as bool? ?? true;
    _loudnessNormalization = spec['loudness_norm'] as bool? ?? true;
    _volumeLevel = (spec['volume'] as num?)?.toDouble() ?? 1.0;
    _watermarkType = spec['watermark_type'] as String? ?? 'Text';
    _watermarkText = spec['watermark_text'] as String? ?? '@username';
    _watermarkController.text = _watermarkText;
    _watermarkOutlinePx = (spec['watermark_outline'] as num?)?.toInt() ?? 1;
    final emb = spec['watermark_embed'];
    if (emb is Map && emb.isNotEmpty) {
      _watermarkStartMs = (emb['start_ms'] as num?)?.toInt() ?? 0;
      _watermarkUntilEnd = emb['until_end'] != false;
      _watermarkEndMs = (emb['end_ms'] as num?)?.toInt() ?? 0;
      _watermarkFile = emb['file'] as String?;
      _watermarkLabel = emb['label'] as String? ?? _watermarkFile;
      _watermarkX = ((emb['x'] as num?)?.toDouble() ?? 0.5).clamp(0.0, 1.0);
      _watermarkY = ((emb['y'] as num?)?.toDouble() ?? 0.5).clamp(0.0, 1.0);
      _watermarkScale = ((emb['scale'] as num?)?.toDouble() ?? 1.0).clamp(
        0.08,
        1.5,
      );
      final u = emb['url'] as String?;
      _watermarkUrl = (u != null && u.isNotEmpty)
          ? (u.startsWith('http') ? u : '$_mediaHost$u')
          : (_watermarkFile != null
                ? '$_mediaHost/workspace/media/${clip.id}/$_watermarkFile'
                : null);
    } else {
      // Juga pulihkan dari segmen timeline __wm_* bila embed kosong tapi media masih ada.
      final tlMedia = (spec['timeline_segments'] as Map?)?['media'];
      Map? wmSeg;
      if (tlMedia is List) {
        for (final m in tlMedia.whereType<Map>()) {
          final id = m['id']?.toString() ?? '';
          if (id.startsWith('__wm_') &&
              (m['file']?.toString() ?? '').isNotEmpty) {
            wmSeg = m;
            break;
          }
        }
      }
      if (wmSeg != null) {
        _watermarkFile = wmSeg['file'] as String?;
        _watermarkLabel = wmSeg['label'] as String? ?? _watermarkFile;
        _watermarkX = ((wmSeg['x'] as num?)?.toDouble() ?? 0.5).clamp(0.0, 1.0);
        _watermarkY = ((wmSeg['y'] as num?)?.toDouble() ?? 0.5).clamp(0.0, 1.0);
        _watermarkScale = ((wmSeg['scale'] as num?)?.toDouble() ?? 1.0).clamp(
          0.08,
          1.5,
        );
        _watermarkStartMs =
            ((wmSeg['start_ms'] as num?)?.toInt() ?? clip.startMs) -
            clip.startMs;
        _watermarkEndMs =
            ((wmSeg['end_ms'] as num?)?.toInt() ?? clip.endMs) - clip.startMs;
        _watermarkUntilEnd = true;
        final u = wmSeg['url'] as String?;
        _watermarkUrl = (u != null && u.isNotEmpty)
            ? (u.startsWith('http') ? u : '$_mediaHost$u')
            : (_watermarkFile != null
                  ? '$_mediaHost/workspace/media/${clip.id}/$_watermarkFile'
                  : null);
      } else {
        _watermarkStartMs = 0;
        _watermarkUntilEnd = true;
        _watermarkEndMs = 0;
        _watermarkFile = null;
        _watermarkLabel = null;
        _watermarkUrl = null;
        _watermarkX = 0.5;
        _watermarkY = 0.5;
        _watermarkScale = 1.0;
      }
    }
    // Jangan default true saat embed/timeline kosong (sisa hapus watermark).
    _showWatermark =
        spec['watermark'] as bool? ??
        (_watermarkFile != null && _watermarkFile!.isNotEmpty);
    _showTimerBar = spec['timer_bar'] as bool? ?? true;
    final close = spec['close_footage'];
    if (close is Map) {
      _closeFootageEnabled = close['enabled'] == true;
      _closeFootageFile = close['file'] as String?;
      _closeFootageLabel = close['label'] as String?;
      _closeFootageDurationMs = (close['duration_ms'] as num?)?.toInt() ?? 0;
    } else {
      _closeFootageEnabled = false;
      _closeFootageFile = null;
      _closeFootageLabel = null;
      _closeFootageDurationMs = 0;
    }
    final hook = spec['hook_footage'];
    if (hook is Map) {
      _hookFootageEnabled = hook['enabled'] == true;
      _hookFootageFile = hook['file'] as String?;
      _hookFootageLabel = hook['label'] as String?;
      _hookFootageDurationMs = (hook['duration_ms'] as num?)?.toInt() ?? 0;
    } else {
      _hookFootageEnabled = false;
      _hookFootageFile = null;
      _hookFootageLabel = null;
      _hookFootageDurationMs = 0;
    }
    final cold = spec['cold_open'];
    if (cold is Map) {
      _coldOpenEnabled = cold['enabled'] == true;
      _coldOpenStartMs = (cold['start_ms'] as num?)?.toInt() ?? 0;
      _coldOpenEndMs = (cold['end_ms'] as num?)?.toInt() ?? 0;
      _coldOpenText = cold['text'] as String?;
    } else {
      _coldOpenEnabled = false;
      _coldOpenStartMs = 0;
      _coldOpenEndMs = 0;
      _coldOpenText = null;
    }
    _showIntroOutro =
        _closeFootageEnabled || _hookFootageEnabled || _coldOpenEnabled;
    _showCaptions = spec['show_captions'] as bool? ?? true;
    _exportResolution = spec['resolution'] as String? ?? '1080p';
    _editorMode = spec['editor_mode'] as String?;
    _gamingLayout = GamingLayout.fromEditSpec(spec);
    _syncAnglesLive(clip);
  }

  /// Terapkan klip yang sudah di-reset: hapus motion preview, media/efek lokal, panel ke default.
  void _applyLocalClipReset(Clip base) {
    final cleared = base.clearedToOriginal();
    _motionRefreshTimer?.cancel();
    _motionRefreshing = false;
    _motionRefreshQueued = false;
    setState(() {
      _currentClip = cleared;
      _motionPreviewUrl = null;
      _motionBaseUrl = null;
      _motionPreviewClipId = null;
      _motionPreviewError = null;
      _motionPreviewStale = false;
      _isMotionPreviewLoading = false;
      _isMotionPreviewRendering = false;
      _angleDirty = false;
      _editorMode = null;
      _mediaStructureFingerprint = null;
      _mediaBakeFingerprint = null;
      _aeSelectedSlotId = null;
      _aeSlotsAutoForClip = null;
      _aeSlotsVariant = 0;
      _aeSlotsSuggesting = false;
      _captionInitialized = false;
    });
    ref.invalidate(clipMediaProvider(cleared.id));
    ref.invalidate(motionTextLayoutProvider(cleared.id));
    _seedEditConfirmed(cleared);
    _initEditSettingsFromClip(cleared);
    _initCaptionsFromClip(cleared, force: true);
    _syncAnglesLive(cleared);
    _setupVideoForClip(cleared, forceReload: true);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _timelineCtl.reloadFromClip();
    });
  }

  Future<void> _confirmAndResetClip() async {
    final clip = _currentClip;
    if (clip == null) return;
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
          'media overlay, efek, audio/SFX, dan transform. Rentang start/end klip tetap.',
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

    _appliedResetTick = ref.read(clipResetTicksProvider.notifier).of(clip.id);
    _applyLocalClipReset(clip);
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

  /// Gabungkan gaya caption lokal dengan override kata terbaru dari provider
  /// agar PUT edit_spec tidak menimpa koreksi transkrip di server.
  Map<String, dynamic> _captionsJsonForSave(Clip clip) {
    final currentCaptions =
        (clip.editSpec?['captions'] as Map<String, dynamic>?) ?? {};
    final merged = Map<String, dynamic>.from(currentCaptions)
      ..['preset'] = _captionPreset
      ..['active_word_color'] = _captionActiveColor
      ..['position_y'] = _captionPositionY
      ..['uppercase'] = _captionUppercase
      ..['animation'] = _captionAnimation
      ..['font_size'] = _captionFontSize
      ..['words_per_page'] = 3;
    final latest = ref.read(clipCaptionsProvider(clip.id)).value?.editSpec;
    if (latest != null) {
      merged['overrides'] = latest.overrides.map((o) => o.toJson()).toList();
    }
    return merged;
  }

  /// Membuat objek Clip dengan editSpec live dari state Editor saat ini
  /// agar ClipTimeline dan ReviewScreen selalu menerima state terbaru.
  /// Bake/export membaca `timeline_segments.media`, bukan field UI — harus sama
  /// dengan state watermark Editor.
  bool get _imageWatermarkActive =>
      _showWatermark &&
      _isImageWatermark &&
      _watermarkFile != null &&
      _watermarkFile!.isNotEmpty;

  /// Embed untuk disimpan: `{}` saat off agar tidak menghidupkan lagi di timeline.
  Map<String, dynamic> _watermarkEmbedForSave(Clip clip) =>
      _imageWatermarkActive ? _watermarkEmbedJson(clip) : <String, dynamic>{};

  /// Samakan segmen `__wm_*` di timeline dengan state UI (sumber kebenaran bake).
  Map<String, dynamic> _timelineWithSyncedWatermark(
    Map<String, dynamic>? rawTl,
    Clip clip,
  ) {
    final tl = Map<String, dynamic>.from(rawTl ?? const {});
    final media = List<Map<String, dynamic>>.from(
      ((tl['media'] as List?) ?? const []).whereType<Map>().map(
        (m) => Map<String, dynamic>.from(m),
      ),
    );
    media.removeWhere((m) => (m['id'] as String?)?.startsWith('__wm_') == true);

    if (_imageWatermarkActive) {
      final file = _watermarkFile!;
      final emb = _watermarkEmbedJson(clip);
      final startAbs = clip.startMs + (emb['start_ms'] as num).toInt();
      final endAbs = clip.startMs + (emb['end_ms'] as num).toInt();
      media.add({
        'id': _kWmSegId,
        'label': _watermarkLabel ?? file,
        'start_ms': startAbs,
        'end_ms': endAbs,
        'file': file,
        'kind': 'image',
        'mode': 'sticker',
        'look': 'none',
        'transition': 'none',
        'x': _watermarkX,
        'y': _watermarkY,
        'scale': _watermarkScale.clamp(0.08, 1.5),
        'blend': 'alpha',
        'opacity': 1.0,
        'lock_aspect': true,
        'brand': 'watermark',
        if (_watermarkUrl != null) 'url': _watermarkUrl,
        if (_watermarkUrl != null) 'thumb_url': _watermarkUrl,
      });
      tl['media'] = media;
      return tl;
    }

    tl['media'] = media;
    return tl;
  }

  Clip? get _liveSyncedClip {
    final clip = _currentClip;
    if (clip == null) return null;
    final mergedCaptions = _captionsJsonForSave(clip);
    final rawTl = clip.editSpec?['timeline_segments'];
    final syncedTl = _timelineWithSyncedWatermark(
      rawTl is Map ? Map<String, dynamic>.from(rawTl) : null,
      clip,
    );

    // Hook/Close mandiri: state UI menang. Jangan paksa timeline_only di sini.
    final coPrev = clip.editSpec?['cold_open'];

    final liveEditSpec = {
      ...?clip.editSpec,
      'aspect_ratio': _selectedAspectRatio,
      'crop_mode': _selectedCropMode,
      // Bersihkan sisa Black/Blur BG supaya bake tidak letterbox hitam.
      'background_mode': _selectedCropMode == 'blur_bg'
          ? 'blur_fill'
          : _selectedCropMode,
      if (_selectedCropMode == 'gaming')
        'gaming_layout': _gamingLayout.toJson(),
      'hook_template': _hookTemplate,
      'font': _selectedFont,
      'weight': _selectedWeight,
      'align': _selectedAlignIndex,
      'case': _selectedCaseIndex,
      'show_headline': _showHeadline,
      'noise_reduction': _noiseReduction,
      'loudness_norm': _loudnessNormalization,
      'volume': _volumeLevel,
      'watermark': _showWatermark,
      'watermark_type': _watermarkType,
      'watermark_text': _watermarkText,
      'watermark_outline': _watermarkOutlinePx,
      'watermark_embed': _watermarkEmbedForSave(clip),
      // Bake/export: timeline selalu ikut state UI (hindari WM lama tersisa).
      'timeline_segments': syncedTl,
      if (_imageWatermarkActive) 'media_enabled': true,
      'timer_bar': _showTimerBar,
      // Jangan timpa membabi buta — pertahankan timeline_only / field dari patch timeline.
      'hook_footage': {
        if (clip.editSpec?['hook_footage'] is Map)
          ...Map<String, dynamic>.from(clip.editSpec!['hook_footage'] as Map),
        'enabled': _hookFootageEnabled,
        if (_hookFootageFile != null) 'file': _hookFootageFile,
        if (_hookFootageLabel != null) 'label': _hookFootageLabel,
        'duration_ms': _hookFootageDurationMs,
      },
      // Mirror Close: Hook/cold_open mandiri — enabled ikut toggle Overlay.
      'cold_open': {
        if (coPrev is Map) ...Map<String, dynamic>.from(coPrev),
        'enabled': _coldOpenEnabled,
        // User mengaktifkan Hook depan → buang penanda timeline_only.
        if (_coldOpenEnabled) 'timeline_only': false,
        'start_ms': _coldOpenStartMs,
        'end_ms': _coldOpenEndMs,
        if (_coldOpenText != null) 'text': _coldOpenText,
      },
      'close_footage': {
        'enabled': _closeFootageEnabled,
        if (_closeFootageFile != null) 'file': _closeFootageFile,
        if (_closeFootageLabel != null) 'label': _closeFootageLabel,
        'duration_ms': _closeFootageDurationMs,
      },
      'filter': 'Normal',
      'show_captions': _showCaptions,
      'caption_style': _captionPreset,
      'resolution': _exportResolution,
      'captions': mergedCaptions,
      'editor_mode': ?_editorMode,
    };

    return clip.copyWith(
      hookHeadline: _headlineController.text,
      editSpec: liveEditSpec,
    );
  }

  String get _mediaHost => ref
      .read(dioProvider)
      .options
      .baseUrl
      .replaceFirst(RegExp(r'/api/v1/?$'), '');

  MediaActions? get _mediaActions {
    final c = _currentClip;
    if (c == null) return null;
    return MediaActions(
      ref: ref,
      clip: c,
      timeline: _timelineCtl,
      mediaHost: _mediaHost,
    );
  }

  /// Shortcut NLE global: Space/K play-pause, J/L/←/→ scrub, Ctrl+Z/Y undo-redo, Ctrl+S simpan, Ctrl+V tempel.
  bool _onPasteKey(KeyEvent e) {
    if (e is! KeyDownEvent) return false;
    if (!mounted || ModalRoute.of(context)?.isCurrent != true) return false;
    // Guard fokus EditableText WAJIB di paling atas agar Ctrl+Z / Space / panah tidak mengganggu ketikan user.
    final ctx = FocusManager.instance.primaryFocus?.context;
    final inTextField = ctx != null &&
        (ctx.widget is EditableText ||
            ctx.findAncestorWidgetOfExactType<EditableText>() != null);
    if (inTextField) return false;

    final kb = HardwareKeyboard.instance;
    if (kb.isControlPressed || kb.isMetaPressed) {
      if (e.logicalKey == LogicalKeyboardKey.keyZ) {
        if (kb.isShiftPressed) {
          _redoEdit();
        } else {
          _undoEdit();
        }
        return true;
      }
      if (e.logicalKey == LogicalKeyboardKey.keyY) {
        _redoEdit();
        return true;
      }
      if (e.logicalKey == LogicalKeyboardKey.keyS) {
        unawaited(_editCtl.flushAll());
        ScaffoldMessenger.of(context).showSnackBar(
          const SnackBar(
            content: Text('Semua perubahan disimpan'),
            duration: Duration(milliseconds: 1200),
          ),
        );
        return true;
      }
      if (e.logicalKey == LogicalKeyboardKey.keyV) {
        if (_timelineCtl.pasteSegments()) return true;
        final a = _mediaActions;
        if (a == null) return false;
        _addMediaFrom(a.pasteFromClipboard, emptyMessage: null);
        return true;
      }
      return false;
    }

    if (e.logicalKey == LogicalKeyboardKey.space ||
        e.logicalKey == LogicalKeyboardKey.keyK) {
      _togglePlayPause();
      return true;
    }
    if (e.logicalKey == LogicalKeyboardKey.arrowLeft ||
        e.logicalKey == LogicalKeyboardKey.keyJ) {
      final step = kb.isShiftPressed ? 100 : 1000;
      final minMs = _currentClip?.startMs ?? 0;
      final nextMs = math.max(minMs, _playbackMs.value - step);
      _playbackMs.value = nextMs;
      if (!_previewBakeMode) {
        _videoController?.seekTo(Duration(milliseconds: nextMs));
      }
      return true;
    }
    if (e.logicalKey == LogicalKeyboardKey.arrowRight ||
        e.logicalKey == LogicalKeyboardKey.keyL) {
      final step = kb.isShiftPressed ? 100 : 1000;
      final maxMs = _currentClip?.endMs ?? (_playbackMs.value + step);
      final nextMs = math.min(maxMs, _playbackMs.value + step);
      _playbackMs.value = nextMs;
      if (!_previewBakeMode) {
        _videoController?.seekTo(Duration(milliseconds: nextMs));
      }
      return true;
    }
    return false;
  }

  Future<void> _addMediaFrom(
    Future<List<MediaItem>> Function() load, {
    String? emptyMessage,
  }) async {
    final messenger = ScaffoldMessenger.of(context);
    try {
      final items = await load();
      if (!mounted) return;
      if (items.isEmpty) {
        if (emptyMessage != null) {
          messenger.showSnackBar(SnackBar(content: Text(emptyMessage)));
        }
        return;
      }
      setState(() {
        _activeTabIndex = 6;
        _showToolPanel = true;
      });
      final a = _mediaActions;
      var placed = 0;
      for (final (i, it) in items.indexed) {
        if (a?.place(it, fillSelected: i == 0) != null) placed++;
      }
      messenger.showSnackBar(
        SnackBar(
          backgroundColor: CfColors.surfaceHigh,
          content: Text(
            placed == items.length
                ? '${items.length} media ditaruh di track Media.'
                : '${items.length} media masuk library; $placed muat di timeline.',
          ),
        ),
      );
    } catch (e) {
      messenger.showSnackBar(
        SnackBar(
          backgroundColor: Colors.red.shade800,
          content: Text(
            e.toString().replaceFirst(
              RegExp(r'^ApiException( \(\d+\))?: '),
              '',
            ),
          ),
        ),
      );
    }
  }

  Timer? _textLayoutSave;

  /// Debounce autosave media/timeline agar tidak race dengan invalidate provider.
  Timer? _mediaPersistTimer;

  /// Satu antrean PUT — confirmed = state terakhir yang sukses / di-seed dari server.
  late final ClipEditController _editCtl = ClipEditController(
    (clipId, payload, {required invalidate}) =>
        updateClipData(ref, clipId, payload, invalidate: invalidate),
    onMotionStale: (clipId) {
      unawaited(_reloadClipAfterMotionConflict(clipId));
    },
    onFlushFailed: (confirmed, _) {
      if (!mounted) return;
      final c = _currentClip;
      if (c == null || c.id != confirmed.clipId) return;
      // Rollback ke confirmed — jangan pakai null (sentinel copyWith menghapus field).
      setState(() {
        _currentClip = c.copyWith(
          editSpec:
              confirmed.editSpec ?? c.editSpec ?? const <String, dynamic>{},
          motionSpec:
              confirmed.motionSpec ?? c.motionSpec ?? const <String, dynamic>{},
          editRev: confirmed.rev,
          motionRev: confirmed.motionRev,
        );
        _syncAnglesLive(_currentClip);
      });
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(
          content: Text('Simpan gagal — perubahan lokal dibatalkan.'),
          backgroundColor: CfColors.error,
        ),
      );
    },
    onFlushSucceeded: (clipId, payload) {
      if (!mounted) return;
      final c = _currentClip;
      if (c != null && c.id == clipId) {
        final snap = _editCtl.confirmedOf(clipId);
        final next = c.copyWith(
          editRev: snap?.rev ?? c.editRev,
          motionRev: snap?.motionRev ?? c.motionRev,
        );
        _currentClip = next;
        _seedEditConfirmed(next);
      }
      final edit = payload['edit_spec'];
      final touchesText =
          payload.containsKey('motion_spec') ||
          payload.containsKey('hook_headline') ||
          (edit is Map &&
              (edit.containsKey('text_layout') ||
                  edit.containsKey('editor_overlays') ||
                  edit.containsKey('reframe')));
      if (touchesText) {
        ref.invalidate(motionTextLayoutProvider(clipId));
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

  /// Setelah PUT `/edit` (caption/override): jaga `_confirmed.rev` & clip.editRev.
  void _adoptEditRev(String clipId, int? editRev, {int? motionRev}) {
    if (editRev == null && motionRev == null) return;
    _editCtl.adoptServerEditRev(clipId, editRev, motionRev: motionRev);
    final c = _currentClip;
    if (c != null && c.id == clipId) {
      _currentClip = c.copyWith(
        editRev: editRev ?? c.editRev,
        motionRev: motionRev ?? c.motionRev,
      );
    }
  }

  /// Konflik motion_rev: muat ulang klip dari server agar plan regenerate tidak tertimpa.
  Future<void> _reloadClipAfterMotionConflict(String clipId) async {
    if (!mounted) return;
    ref.invalidate(clipsProvider);
    ref.invalidate(allClipsProvider);
    try {
      final list = await ref.read(allClipsProvider.future);
      final fresh = list.where((c) => c.id == clipId).firstOrNull;
      if (fresh == null || !mounted) return;
      setState(() {
        _currentClip = fresh;
        _syncAnglesLive(fresh);
      });
      _seedEditConfirmed(fresh);
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(
          content: Text(
            'Motion plan di server lebih baru — editor dimuat ulang.',
          ),
          backgroundColor: CfColors.brand,
        ),
      );
    } catch (e) {
      debugPrint('reload after motion conflict: $e');
    }
  }

  static const int _rangeTab = 8;
  static const int _angleTab = 7;

  int _sourceDurationMsFor(Clip clip) {
    final sources = ref.read(sourcesProvider).value ?? const <cf_src.Source>[];
    for (final s in sources) {
      if (s.id == clip.sourceId && s.durationSec != null && s.durationSec! > 0) {
        return (s.durationSec! * 1000).round();
      }
    }
    final c = _videoController;
    if (c != null && c.value.isInitialized) {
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
    final newDur = math.max(1000, newEndMs - newStartMs);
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
  static const int _mediaTab = 6;
  Timer? _angleSave;
  double _angleGestureZoom = 1.0;
  bool _aeSlotsSuggesting = false;
  int _aeSlotsVariant = 0;
  String? _aeSlotsAutoForClip;
  String? _aeSelectedSlotId;

  /// Angle live di luar setState: seret/zoom hanya membangun ulang lapisan video & hint.
  final ValueNotifier<List<ClipAngle>> _anglesLive =
      ValueNotifier<List<ClipAngle>>(const []);

  /// Panel split yang sedang diedit (0 = atas, 1 = bawah).
  int _angleEditPanel = 0;

  /// Angle dikunci dari klik timeline (Hook/Grid) — AnglePanel edit id ini, bukan playhead.
  String? _angleEditId;

  bool get _isAngleTab => _activeTabIndex == _angleTab && _showToolPanel;

  /// Angle sudah diubah tetapi video motion belum dirender ulang: Live Edit menampilkan
  /// klip asli yang di-frame sesuai angle sampai render latar selesai.
  bool _angleDirty = false;

  /// Dipakai agar Preview Motion selalu memuat ulang setelah render angle (mtime Windows kadang sama).
  int _motionPreviewGen = 0;

  /// Monotonic guard untuk mencegah hasil fetch/render preview lama menimpa yang terbaru.
  int _motionPreviewReqId = 0;

  /// Monotonic guard untuk inisialisasi controller Live Edit (_setupVideoForClip).
  int _videoSetupGen = 0;

  List<ClipAngle> get _angles => _anglesLive.value.isNotEmpty
      ? _anglesLive.value
      : ClipAngle.fromEditSpec(_currentClip?.editSpec);

  void _syncAnglesLive([Clip? clip]) {
    _anglesLive.value = ClipAngle.fromEditSpec(
      (clip ?? _currentClip)?.editSpec,
    );
  }

  /// Template dengan split_moments / split_screen → seed angle grid yang bisa diedit.
  String? _seededGridForClipId;

  /// Sudah terapkan aturan letterbox 16:9 (rasio tetap, motion tetap) untuk klip ini.
  String? _letterboxRulesForClipId;

  /// Aturan semua motion + Blur/White/Black/Square:
  /// rasio letterbox 16:9 (+blur/pad), tanpa split; zoom/teks/AE tetap.
  void _ensureLetterboxMotionRules(Clip clip, {bool persist = true}) {
    if (!clip.hasMotionPlan || !_isLetterboxFormat) return;
    if (_letterboxRulesForClipId == clip.id) return;
    _letterboxRulesForClipId = clip.id;

    final framing = _framingForCropMode(_selectedCropMode);
    final raw = clip.motionSpec;
    if (raw == null) return;

    final adapted = _adaptMotionForLetterbox16x9(
      Map<String, dynamic>.from(raw),
      framing: framing,
      clearSplit: true,
    );
    final curAngles = _angles;
    final cleaned = curAngles.any((a) => a.split)
        ? [for (final a in curAngles) a.split ? a.copyWith(split: false) : a]
        : curAngles;
    if (!identical(cleaned, curAngles)) {
      _anglesLive.value = List<ClipAngle>.from(cleaned);
    }

    final spec = {
      ...?clip.editSpec,
      'crop_mode': _selectedCropMode,
      'background_mode': _selectedCropMode == 'blur_bg'
          ? 'blur_fill'
          : _selectedCropMode,
      if (cleaned.isNotEmpty) 'reframe': ClipAngle.toEditSpec(cleaned),
    };
    final updated = clip.copyWith(editSpec: spec, motionSpec: adapted);
    _currentClip = updated;
    if (!persist) return;
    // CONFLICT edit_rev saja → ClipEditController retry (motion_rev cocok).
    _editCtl.enqueue(
      clip.id,
      {'edit_spec': spec, 'motion_spec': adapted},
      invalidate: false,
      debounceMs: 400,
    );
  }

  void _ensureTemplateGridAngles(Clip clip) {
    if (!clip.hasMotionPlan) return;
    // Blur/White/Black/Square = video 16:9 asli + motion — jangan seed split facecam.
    if (_isLetterboxFormat) {
      _seededGridForClipId = clip.id;
      return;
    }
    if (_seededGridForClipId == clip.id) return;
    if (!ClipAngle.templateHasGrid(clip.motionSpec)) {
      _seededGridForClipId = clip.id;
      return;
    }
    final before = ClipAngle.fromEditSpec(clip.editSpec);
    final after = ClipAngle.mergeSplitMoments(
      before,
      clip.motionSpec,
      clip.startMs,
    );
    _seededGridForClipId = clip.id;
    if (after.length == before.length) {
      var same = true;
      for (var i = 0; i < before.length; i++) {
        if (before[i].split != after[i].split || before[i].id != after[i].id) {
          same = false;
          break;
        }
      }
      if (same) {
        _syncAnglesLive(clip);
        return;
      }
    }
    _setAngles(after, live: false);
  }

  bool get _templateHasGrid =>
      ClipAngle.templateHasGrid(_currentClip?.motionSpec);

  /// Format kanvas Live/export: pilihan tab Format menang, termasuk setelah motion generate.
  String get _effectiveCropMode => _selectedCropMode;

  /// Blur/White/Black/Square = 16:9 (atau 1:1) di kanvas 9:16 — tanpa split facecam+game.
  bool get _isLetterboxFormat => const {
    'blur_bg',
    'white_bg',
    'black_bg',
    'square',
  }.contains(_effectiveCropMode);

  /// Framing motion_spec yang selaras dengan [cropMode] (agar bake/export tidak menimpa).
  static String? _framingForCropMode(String cropMode) => switch (cropMode) {
    'blur_bg' => 'blur_fill',
    'auto_frame' => 'crop',
    'black_bg' => 'letterbox',
    'white_bg' => 'letterbox',
    'square' => 'frame_3x4',
    _ => null,
  };

  /// Ganti Video Format (boleh setelah motion).
  /// Blur/White/Black/Square = video 16:9 asli + motion (tanpa split facecam).
  Future<void> _setCropMode(String id) async {
    if (id == 'gaming') {
      await _activateGamingMode();
      return;
    }
    final clip = _currentClip;
    setState(() => _selectedCropMode = id);
    if (clip == null) return;

    final letterbox = const {
      'blur_bg',
      'white_bg',
      'black_bg',
      'square',
    }.contains(id);

    // Hapus hanya split facecam — zoom/teks/AE motion tetap.
    if (letterbox) {
      final cur = _angles;
      if (cur.any((a) => a.split)) {
        _anglesLive.value = [
          for (final a in cur) a.split ? a.copyWith(split: false) : a,
        ];
      }
    }

    final framing = _framingForCropMode(id);
    Map<String, dynamic>? nextMotion;
    final rawMotion = clip.motionSpec;
    if (rawMotion != null && (framing != null || letterbox)) {
      // Letterbox: nonaktifkan split (simpan dulu). Auto-Frame/dll: HANYA framing —
      // jangan hapus split_moments (itu yang membuat penanda GRID hilang).
      nextMotion = letterbox
          ? _adaptMotionForLetterbox16x9(
              Map<String, dynamic>.from(rawMotion),
              framing: framing,
              clearSplit: true,
            )
          : _restoreMotionGridAfterLetterbox(
              Map<String, dynamic>.from(rawMotion),
              framing: framing,
            );
      if (letterbox) {
        _letterboxRulesForClipId = clip.id;
      } else {
        _letterboxRulesForClipId = null;
        // Izinkan seed ulang angle split setelah kembali dari letterbox.
        _seededGridForClipId = null;
      }
    } else if (!letterbox) {
      _letterboxRulesForClipId = null;
    }

    final spec = {
      ...?clip.editSpec,
      'crop_mode': id,
      'background_mode': id == 'blur_bg' ? 'blur_fill' : id,
      if (letterbox && _angles.isNotEmpty)
        'reframe': ClipAngle.toEditSpec(_angles),
    };
    final updated = clip.copyWith(editSpec: spec, motionSpec: nextMotion);
    _currentClip = updated;
    if (!letterbox && nextMotion != null) {
      _ensureTemplateGridAngles(updated);
    }
    _markBakeStale();
    setState(() {
      _motionPreviewUrl = null;
      _motionBaseUrl = null;
      _motionPreviewStale = true;
      // Live dulu: 16:9 + blur + zoom/teks motion langsung terlihat.
      if (letterbox) _previewBakeMode = false;
    });

    // Drain autosave (zoom/media) dulu — lalu edit_spec (retryable), baru framing
    // motion. Bundel keduanya + edit_rev basi = "Simpan gagal" tanpa retry.
    await _editCtl.flushNow();
    final okEdit = await _editCtl.enqueueAndFlush(clip.id, {
      'edit_spec': spec,
    }, invalidate: false);
    if (!okEdit || !mounted) return;
    if (nextMotion != null) {
      await _editCtl.enqueueAndFlush(clip.id, {
        'motion_spec': nextMotion,
      }, invalidate: false);
    }
    if (!mounted) return;

    if (letterbox && mounted) {
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          content: Text(
            id == 'blur_bg'
                ? 'Blur BG: rasio 16:9 + blur. Zoom, teks, dan AE motion tetap aktif.'
                : 'Letterbox 16:9: rasio diperbaiki, motion tetap.',
          ),
          duration: const Duration(seconds: 3),
          backgroundColor: CfColors.brand,
        ),
      );
    }

    if (!_isMotionMode(updated)) return;
    _markBakeStale();
  }

  /// Letterbox 16:9: ganti framing; opsional nonaktifkan split (disimpan di `_saved_*`).
  Map<String, dynamic> _adaptMotionForLetterbox16x9(
    Map<String, dynamic> motion, {
    String? framing,
    bool clearSplit = true,
  }) {
    final out = Map<String, dynamic>.from(motion);

    final styleRaw = out['clip_style'];
    final style = styleRaw is Map
        ? Map<String, dynamic>.from(styleRaw)
        : <String, dynamic>{};
    final cameraRaw = style['camera'];
    final camera = cameraRaw is Map
        ? Map<String, dynamic>.from(cameraRaw)
        : <String, dynamic>{};
    if (framing != null) camera['framing'] = framing;

    if (clearSplit) {
      final curMoments = out['split_moments'];
      if (curMoments is List && curMoments.isNotEmpty) {
        out['_saved_split_moments'] = curMoments;
      }
      if (camera['split_screen'] == true) {
        out['_saved_split_screen'] = true;
      }
      out['split_moments'] = <dynamic>[];
      camera['split_screen'] = false;
    }

    style['camera'] = camera;
    out['clip_style'] = style;
    // Jangan ubah beats[].camera / keyframes — zoom motion tetap jalan di atas letterbox.
    return out;
  }

  /// Kembali ke Auto-Frame/Gaming crop: pulihkan grid yang disimpan saat letterbox.
  Map<String, dynamic> _restoreMotionGridAfterLetterbox(
    Map<String, dynamic> motion, {
    String? framing,
  }) {
    final out = Map<String, dynamic>.from(motion);
    final savedMoments = out.remove('_saved_split_moments');
    if (savedMoments is List && savedMoments.isNotEmpty) {
      out['split_moments'] = savedMoments;
    }
    final savedSplit = out.remove('_saved_split_screen');

    final styleRaw = out['clip_style'];
    final style = styleRaw is Map
        ? Map<String, dynamic>.from(styleRaw)
        : <String, dynamic>{};
    final cameraRaw = style['camera'];
    final camera = cameraRaw is Map
        ? Map<String, dynamic>.from(cameraRaw)
        : <String, dynamic>{};
    if (framing != null) camera['framing'] = framing;
    if (savedSplit == true || ClipAngle.templateHasGrid(out)) {
      camera['split_screen'] = true;
    }
    style['camera'] = camera;
    out['clip_style'] = style;
    return out;
  }

  bool get _isGamingMode => _effectiveCropMode == 'gaming';

  bool get _isImageWatermark =>
      _watermarkType == 'Image / Logo' || _watermarkType == 'Logo + Text';

  Map<String, dynamic> _watermarkEmbedJson(Clip clip) {
    final dur = (clip.endMs - clip.startMs).clamp(1, 1 << 30);
    // Selalu sisakan ≥0.5s jendela tampil (Mulai=akhir klip → watermark tidak pernah muncul).
    final maxStart = math.max(0, dur - 500);
    final start = _watermarkStartMs.clamp(0, maxStart);
    final end = _watermarkUntilEnd
        ? dur
        : _watermarkEndMs.clamp(start + 500, dur);
    return {
      if (_watermarkFile != null) 'file': _watermarkFile,
      if (_watermarkLabel != null) 'label': _watermarkLabel,
      if (_watermarkUrl != null) 'url': _watermarkUrl,
      'x': _watermarkX,
      'y': _watermarkY,
      'scale': _watermarkScale,
      'start_ms': start,
      'end_ms': end,
      'until_end': _watermarkUntilEnd,
    };
  }

  bool get _isOverlayTab => _activeTabIndex == 4;

  bool _watermarkInTimelineRange(Clip clip, int absMs) {
    final rel = absMs - clip.startMs;
    final emb = _watermarkEmbedJson(clip);
    final a = (emb['start_ms'] as num).toInt();
    final b = (emb['end_ms'] as num).toInt();
    return b > a && rel >= a && rel < b;
  }

  bool _watermarkVisibleAt(
    Clip clip,
    int absMs, {
    bool forPreviewEdit = false,
  }) {
    if (!_showWatermark ||
        !_isImageWatermark ||
        _watermarkFile == null ||
        _watermarkFile!.isEmpty) {
      return false;
    }
    // Tab Overlay: selalu tampilkan agar X/Y/scale bisa diatur tanpa scrub timeline.
    if (forPreviewEdit || _isOverlayTab) return true;
    return _watermarkInTimelineRange(clip, absMs);
  }

  /// Hanya di Live: Preview Motion sudah bake watermark lewat FFmpeg — overlay
  /// Flutter di atasnya = dobel (satu dari video, satu dari UI).
  bool get _showFlutterWatermarkOverlay =>
      _imageWatermarkActive && !_previewBakeMode;

  Widget _buildWatermarkImage({BoxFit fit = BoxFit.cover}) {
    final url = _watermarkUrl;
    if (url != null && url.isNotEmpty) {
      return Image.network(
        url,
        fit: fit,
        filterQuality: FilterQuality.medium,
        errorBuilder: (_, _, _) => _watermarkFile == _kWmExampleFileName
            ? Image.asset(_kWmExampleAsset, fit: fit)
            : const ColoredBox(color: Colors.black26),
      );
    }
    if (_watermarkFile == _kWmExampleFileName) {
      return Image.asset(_kWmExampleAsset, fit: fit);
    }
    return const ColoredBox(color: Colors.black26);
  }

  /// Layer watermark PNG dengan posisi X/Y + skala (semua preview).
  Widget _buildWatermarkOverlayLayer(Clip clip) {
    return ValueListenableBuilder<int>(
      valueListenable: _playbackMs,
      builder: (_, ms, _) {
        final editing = _isOverlayTab;
        final inRange = _watermarkInTimelineRange(clip, ms);
        if (!_watermarkVisibleAt(clip, ms) && !editing) {
          return const SizedBox.shrink();
        }
        if (!inRange && !editing) return const SizedBox.shrink();
        return LayoutBuilder(
          builder: (context, c) {
            if (c.maxWidth <= 0 || c.maxHeight <= 0) {
              return const SizedBox.shrink();
            }
            final scale = _watermarkScale.clamp(0.08, 1.5);
            // Jangan clamp ke ukuran kanvas: scale 100% + clamp
            // membuat left/top selalu 0 sehingga X/Y “mati”.
            final w = math.max(8.0, c.maxWidth * scale);
            final h = math.max(8.0, w * (16 / 9));
            // Pusat di (X,Y); biarkan sebagian keluar kanvas agar slider responsif.
            final left = (c.maxWidth * _watermarkX - w / 2)
                .clamp(-w * 0.85, c.maxWidth - w * 0.15)
                .toDouble();
            final top = (c.maxHeight * _watermarkY - h / 2)
                .clamp(-h * 0.85, c.maxHeight - h * 0.15)
                .toDouble();
            final outside = !inRange && editing;
            return Stack(
              clipBehavior: ui.Clip.none,
              children: [
                Positioned(
                  left: left,
                  top: top,
                  width: w,
                  height: h,
                  child: Opacity(
                    opacity: outside ? 0.45 : 1,
                    child: _buildWatermarkImage(fit: BoxFit.contain),
                  ),
                ),
                if (outside)
                  Positioned(
                    left: 8,
                    bottom: 8,
                    child: Container(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 8,
                        vertical: 4,
                      ),
                      decoration: BoxDecoration(
                        color: Colors.black54,
                        borderRadius: BorderRadius.circular(6),
                      ),
                      child: Text(
                        'Watermark mulai ${_fmtWmSec(_watermarkStartMs)} — di luar playhead',
                        style: const TextStyle(
                          color: Colors.white70,
                          fontSize: 10,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                    ),
                  ),
              ],
            );
          },
        );
      },
    );
  }

  void _onWatermarkXformLive({double? x, double? y, double? scale}) {
    setState(() {
      if (x != null) _watermarkX = x.clamp(0.0, 1.0);
      if (y != null) _watermarkY = y.clamp(0.0, 1.0);
      if (scale != null) _watermarkScale = scale.clamp(0.08, 1.5);
      _motionPreviewStale = true;
    });
    // Edit X/Y di Live (bukan Motion) supaya tidak dobel dengan watermark bake.
    _preferLiveForGamingEdit();
    // Simpan diam-diam — jangan bake / chip tiap tick slider.
    _wmXformSave?.cancel();
    _wmXformSave = Timer(const Duration(milliseconds: 450), () {
      unawaited(_persistWatermarkXformOnly());
    });
  }

  Future<void> _commitWatermarkXform() async {
    _wmXformSave?.cancel();
    await _persistWatermarkXformOnly();
    await _editCtl.flushNow();
  }

  /// Update X/Y/scale ke edit_spec + segmen timeline tanpa bake ulang.
  Future<void> _persistWatermarkXformOnly() async {
    final clip = _currentClip;
    if (clip == null || !_imageWatermarkActive) return;
    final spec = Map<String, dynamic>.from(clip.editSpec ?? {});
    spec['watermark_embed'] = _watermarkEmbedForSave(clip);
    spec['watermark'] = _showWatermark;
    spec['watermark_type'] = _watermarkType;
    spec['timeline_segments'] = _timelineWithSyncedWatermark(
      spec['timeline_segments'] is Map
          ? Map<String, dynamic>.from(spec['timeline_segments'] as Map)
          : null,
      clip,
    );
    spec['media_enabled'] = true;
    if (!mounted) return;
    setState(() {
      _currentClip = clip.copyWith(editSpec: spec);
      _motionPreviewStale = true;
    });
    final patch = Map<String, dynamic>.from(spec)..remove('captions');
    _editCtl.enqueue(
      clip.id,
      {'edit_spec': patch},
      invalidate: false,
      debounceMs: 450,
    );
  }

  /// Sync watermark PNG (file bebas) ke timeline untuk Live + bake/export.
  Future<void> _syncWatermarkEmbed({bool toast = false}) async {
    final clip = _currentClip;
    if (clip == null || _watermarkSyncing) return;
    _watermarkSyncing = true;
    // Batalkan autosave media/xform yang bisa menimpa timeline dengan WM lama.
    _mediaPersistTimer?.cancel();
    _wmXformSave?.cancel();
    _beginWorkChip(
      'Watermark',
      detail: _imageWatermarkActive
          ? 'Menyisipkan PNG ke Live…'
          : 'Melepas watermark…',
      percent: 10,
      pollServer: false,
    );
    try {
      final spec = Map<String, dynamic>.from(clip.editSpec ?? {});
      final file = _watermarkFile;
      spec['timeline_segments'] = _timelineWithSyncedWatermark(
        spec['timeline_segments'] is Map
            ? Map<String, dynamic>.from(spec['timeline_segments'] as Map)
            : null,
        clip,
      );
      spec['watermark'] = _showWatermark;
      spec['watermark_type'] = _watermarkType;
      spec['watermark_text'] = _watermarkText;
      spec['watermark_outline'] = _watermarkOutlinePx;
      spec['watermark_embed'] = _watermarkEmbedForSave(clip);
      if (_imageWatermarkActive) {
        spec['media_enabled'] = true;
      }

      if (!mounted) return;
      setState(() {
        _currentClip = clip.copyWith(editSpec: spec);
        _motionPreviewStale = true;
      });
      final wmPatch = Map<String, dynamic>.from(spec)..remove('captions');
      // invalidate:false — hindari clipsProvider stale yang mengembalikan WM lama.
      await _editCtl.enqueueAndFlush(clip.id, {
        'edit_spec': wmPatch,
      }, invalidate: false);
      // Paksa timeline buang/ganti segmen WM (hindari skip reload “lokal lebih kaya”).
      _timelineCtl.reloadFromClip();

      // Pastikan playhead di dalam rentang watermark agar overlay Live terlihat.
      if (_imageWatermarkActive && file != null) {
        final emb = _watermarkEmbedJson(clip);
        final a = clip.startMs + (emb['start_ms'] as num).toInt();
        final b = clip.startMs + (emb['end_ms'] as num).toInt();
        final cur = _playbackMs.value;
        if (cur < a || cur >= b) {
          final peek = (a + 200).clamp(a, math.max(a, b - 1)).toInt();
          _playbackMs.value = peek;
          final vc = _videoController;
          if (vc != null && vc.value.isInitialized) {
            unawaited(vc.seekTo(Duration(milliseconds: peek)));
          }
        }
      }

      _markBakeStale();
      _preferLiveForGamingEdit();
      _endWorkChip(
        success: true,
        detail: _imageWatermarkActive
            ? 'Watermark di Live (ikut export)'
            : 'Watermark dilepas',
      );
      if (toast && mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text(
              _imageWatermarkActive && file != null
                  ? 'Watermark "$file" di Live — ikut export.'
                  : 'Watermark gambar dilepas dari timeline.',
            ),
            backgroundColor: CfColors.brand,
          ),
        );
      }
    } catch (e) {
      _endWorkChip(success: false, detail: 'Gagal sync watermark');
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text('Gagal sync watermark: $e'),
            backgroundColor: CfColors.error,
          ),
        );
      }
    } finally {
      _watermarkSyncing = false;
    }
  }

  Future<void> _setWatermarkFromMediaItem(MediaItem it) async {
    final clip = _currentClip;
    if (clip == null) return;
    final url = it.url.isNotEmpty
        ? (it.url.startsWith('http') ? it.url : '$_mediaHost${it.url}')
        : '$_mediaHost/workspace/media/${clip.id}/${it.name}';
    setState(() {
      _showWatermark = true;
      if (_watermarkType == 'Text') _watermarkType = 'Image / Logo';
      _watermarkFile = it.name;
      _watermarkLabel = it.name;
      _watermarkUrl = url;
    });
    await _syncWatermarkEmbed(toast: true);
  }

  Future<void> _pickWatermarkImage() async {
    final clip = _currentClip;
    if (clip == null) return;
    final files = await FilePicker.pickFiles(
      dialogTitle: 'Pilih gambar watermark (PNG / WebP / JPG)',
      type: FileType.custom,
      allowedExtensions: const ['png', 'webp', 'jpg', 'jpeg'],
    );
    if (files.isEmpty) return;
    final paths = files
        .map((f) => f.path)
        .whereType<String>()
        .where((p) => p.isNotEmpty)
        .toList();
    try {
      if (paths.isNotEmpty) {
        final items = await importClipMedia(ref, clip.id, paths);
        if (items.isEmpty) throw Exception('Impor gagal');
        await _setWatermarkFromMediaItem(items.first);
        return;
      }
      for (final f in files) {
        final bytes = await f.xFile.readAsBytes();
        if (bytes.isEmpty) continue;
        final item = await uploadClipMedia(ref, clip.id, bytes, f.name);
        await _setWatermarkFromMediaItem(item);
        return;
      }
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text('Gagal impor watermark: $e'),
            backgroundColor: CfColors.error,
          ),
        );
      }
    }
  }

  Future<void> _useWatermarkExample() async {
    final clip = _currentClip;
    if (clip == null) return;
    try {
      final bytes = (await rootBundle.load(
        _kWmExampleAsset,
      )).buffer.asUint8List();
      final item = await uploadClipMedia(
        ref,
        clip.id,
        bytes,
        _kWmExampleFileName,
      );
      await _setWatermarkFromMediaItem(item);
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text('Gagal muat contoh watermark: $e'),
            backgroundColor: CfColors.error,
          ),
        );
      }
    }
  }

  Map<String, dynamic> _closeFootageJson() => {
    'enabled': _closeFootageEnabled,
    if (_closeFootageFile != null) 'file': _closeFootageFile,
    if (_closeFootageLabel != null) 'label': _closeFootageLabel,
    'duration_ms': _closeFootageDurationMs,
  };

  Map<String, dynamic> _hookFootageJson() => {
    if (_currentClip?.editSpec?['hook_footage'] is Map)
      ...Map<String, dynamic>.from(
        _currentClip!.editSpec!['hook_footage'] as Map,
      ),
    'enabled': _hookFootageEnabled,
    if (_hookFootageFile != null) 'file': _hookFootageFile,
    if (_hookFootageLabel != null) 'label': _hookFootageLabel,
    'duration_ms': _hookFootageDurationMs,
  };

  /// Mirror `_closeFootageJson`: Hook/cold_open mandiri, state UI menang.
  Map<String, dynamic> _coldOpenJson() {
    final prev = _currentClip?.editSpec?['cold_open'];
    return {
      if (prev is Map) ...Map<String, dynamic>.from(prev),
      'enabled': _coldOpenEnabled,
      if (_coldOpenEnabled) 'timeline_only': false,
      'start_ms': _coldOpenStartMs,
      'end_ms': _coldOpenEndMs,
      if (_coldOpenText != null) 'text': _coldOpenText,
    };
  }

  /// Pasang / lepas close footage setelah video habis (append di bake/export).
  Future<void> _syncCloseFootage({bool toast = false}) async {
    final clip = _currentClip;
    if (clip == null || _closeFootageSyncing) return;
    _closeFootageSyncing = true;
    _beginWorkChip(
      'Close footage',
      detail: _closeFootageEnabled
          ? 'Menyisipkan outro setelah video…'
          : 'Melepas close footage…',
      percent: 12,
      pollServer: false,
    );
    try {
      final spec = Map<String, dynamic>.from(clip.editSpec ?? {});
      final tl = Map<String, dynamic>.from(
        spec['timeline_segments'] as Map? ?? {},
      );
      final media = List<Map<String, dynamic>>.from(
        ((tl['media'] as List?) ?? const []).whereType<Map>().map(
          (m) => Map<String, dynamic>.from(m),
        ),
      );
      media.removeWhere((m) => (m['id'] as String?) == _kCloseSegId);

      if (_closeFootageEnabled &&
          _closeFootageFile != null &&
          _closeFootageFile!.isNotEmpty) {
        // Sisipkan SETELAH klip habis — jangan timpa/potong detik terakhir video.
        final dur =
            (_closeFootageDurationMs > 0 ? _closeFootageDurationMs : 5000)
                .clamp(500, 120000);
        final startAbs = clip.endMs;
        final endAbs = clip.endMs + dur;
        final closeFile = _closeFootageFile!;
        final closeUrl = '$_mediaHost/workspace/media/${clip.id}/$closeFile';
        media.add({
          'id': _kCloseSegId,
          'label': _closeFootageLabel ?? 'Close footage',
          'start_ms': startAbs,
          'end_ms': endAbs,
          'file': closeFile,
          'kind': 'video',
          'mode': 'full',
          'look': 'none',
          'transition': 'fade',
          'bg': 'black',
          'src_in_ms': 0,
          'x': 0.5,
          'y': 0.5,
          'scale': 1.0,
          'brand': 'close_footage',
          'url': closeUrl,
          'thumb_url': closeUrl,
        });
        // Tetap media_enabled untuk watermark/B-roll; close di-append di pipeline.
        spec['media_enabled'] = true;
      }

      tl['media'] = media;
      spec['timeline_segments'] = tl;
      spec['close_footage'] = _closeFootageJson();

      if (!mounted) return;
      setState(() {
        _currentClip = clip.copyWith(editSpec: spec);
        _showIntroOutro =
            _closeFootageEnabled || _hookFootageEnabled || _coldOpenEnabled;
        _motionPreviewStale = true;
      });
      final closePatch = Map<String, dynamic>.from(spec)..remove('captions');
      await _editCtl.enqueueAndFlush(clip.id, {
        'edit_spec': closePatch,
      }, invalidate: false);
      // Loncat ke detik terakhir isi klip (sebelum outro) — isi video utuh.
      if (_closeFootageEnabled && _closeFootageFile != null) {
        final peek = (clip.endMs - 200).clamp(clip.startMs, clip.endMs);
        _playbackMs.value = peek;
        final vc = _videoController;
        if (vc != null && vc.value.isInitialized) {
          unawaited(vc.seekTo(Duration(milliseconds: peek)));
        }
      }
      _timelineCtl.reloadFromClip();
      _markBakeStale();
      _preferLiveForGamingEdit();
      _endWorkChip(
        success: true,
        detail: _closeFootageEnabled && _closeFootageFile != null
            ? 'Close di Live (ikut export)'
            : 'Close footage dilepas',
      );
      if (toast && mounted) {
        final durSec =
            ((_closeFootageDurationMs > 0 ? _closeFootageDurationMs : 5000)
                .clamp(500, 120000) /
            1000);
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text(
              _closeFootageEnabled && _closeFootageFile != null
                  ? 'Close footage ${durSec.toStringAsFixed(1)}s setelah video (Live = export).'
                  : 'Close footage dilepas.',
            ),
            backgroundColor: CfColors.brand,
          ),
        );
      }
    } catch (e) {
      _endWorkChip(success: false, detail: 'Gagal sync close footage');
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text('Gagal sync close footage: $e'),
            backgroundColor: CfColors.error,
          ),
        );
      }
    } finally {
      _closeFootageSyncing = false;
    }
  }

  Future<void> _importCloseFootagePaths(List<String> paths) async {
    final clip = _currentClip;
    if (clip == null || paths.isEmpty) return;
    try {
      final items = await importClipMedia(ref, clip.id, paths);
      if (!mounted) return;
      if (items.isEmpty) {
        ScaffoldMessenger.of(context).showSnackBar(
          const SnackBar(
            content: Text('Gagal impor video close footage.'),
            backgroundColor: CfColors.error,
          ),
        );
        return;
      }
      final it = items.first;
      setState(() {
        _closeFootageEnabled = true;
        _closeFootageFile = it.name;
        _closeFootageLabel = it.name;
        _closeFootageDurationMs = it.durationMs > 0 ? it.durationMs : 5000;
        _showIntroOutro = true;
      });
      await _syncCloseFootage(toast: true);
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text(
              e.toString().replaceFirst(
                RegExp(r'^ApiException( \(\d+\))?: '),
                '',
              ),
            ),
            backgroundColor: CfColors.error,
          ),
        );
      }
    }
  }

  Future<void> _pickCloseFootage() async {
    final files = await FilePicker.pickFiles(
      dialogTitle: 'Pilih video close footage / outro',
      type: FileType.custom,
      allowedExtensions: const ['mp4', 'mov', 'm4v', 'webm', 'mkv'],
    );
    if (files.isEmpty) return;
    final paths = files
        .map((f) => f.path)
        .whereType<String>()
        .where((p) => p.isNotEmpty)
        .toList();
    if (paths.isEmpty) {
      // Web: upload bytes
      final out = <String>[];
      for (final f in files) {
        final bytes = await f.xFile.readAsBytes();
        if (bytes.isEmpty) continue;
        final clip = _currentClip;
        if (clip == null) return;
        final item = await uploadClipMedia(ref, clip.id, bytes, f.name);
        setState(() {
          _closeFootageEnabled = true;
          _closeFootageFile = item.name;
          _closeFootageLabel = item.name;
          _closeFootageDurationMs = item.durationMs > 0
              ? item.durationMs
              : 5000;
          _showIntroOutro = true;
        });
        await _syncCloseFootage(toast: true);
        return;
      }
      if (out.isEmpty && mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          const SnackBar(content: Text('Tidak ada file video yang dipilih.')),
        );
      }
      return;
    }
    await _importCloseFootagePaths(paths);
  }

  Future<void> _importCloseFootageExample() async {
    if (!File(_kCloseExamplePath).existsSync()) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          const SnackBar(
            content: Text('File contoh tidak ditemukan. Pilih video manual.'),
            backgroundColor: CfColors.error,
          ),
        );
      }
      await _pickCloseFootage();
      return;
    }
    await _importCloseFootagePaths([_kCloseExamplePath]);
  }

  /// Pasang / lepas hook footage di depan video (prepend di bake/export).
  Future<void> _syncHookFootage({bool toast = false}) async {
    final clip = _currentClip;
    if (clip == null || _hookFootageSyncing) return;
    _hookFootageSyncing = true;
    _beginWorkChip(
      'Hook depan',
      detail: _hookFootageEnabled
          ? 'Menyisipkan footage di depan…'
          : 'Melepas hook footage…',
      percent: 12,
      pollServer: false,
    );
    try {
      final spec = Map<String, dynamic>.from(clip.editSpec ?? {});
      final tl = Map<String, dynamic>.from(
        spec['timeline_segments'] as Map? ?? {},
      );
      final media = List<Map<String, dynamic>>.from(
        ((tl['media'] as List?) ?? const []).whereType<Map>().map(
          (m) => Map<String, dynamic>.from(m),
        ),
      );
      media.removeWhere((m) => (m['id'] as String?) == _kHookSegId);

      if (_hookFootageEnabled &&
          _hookFootageFile != null &&
          _hookFootageFile!.isNotEmpty) {
        final dur = (_hookFootageDurationMs > 0 ? _hookFootageDurationMs : 3000)
            .clamp(500, 12000);
        // Segmen marker di timeline (tidak di-overlay di dalam klip — brand hook_footage).
        final startAbs = clip.startMs - dur;
        final endAbs = clip.startMs;
        final hookFile = _hookFootageFile!;
        final hookUrl = '$_mediaHost/workspace/media/${clip.id}/$hookFile';
        media.add({
          'id': _kHookSegId,
          'label': _hookFootageLabel ?? 'Hook depan',
          'start_ms': startAbs,
          'end_ms': endAbs,
          'file': hookFile,
          'kind': 'video',
          'mode': 'full',
          'look': 'none',
          'transition': 'flash_blur',
          'bg': 'black',
          'src_in_ms': 0,
          'x': 0.5,
          'y': 0.5,
          'scale': 1.0,
          'brand': 'hook_footage',
          'url': hookUrl,
          'thumb_url': hookUrl,
        });
        spec['media_enabled'] = true;
      }

      tl['media'] = media;
      spec['timeline_segments'] = tl;
      spec['hook_footage'] = _hookFootageJson();
      spec['cold_open'] = _coldOpenJson();

      if (!mounted) return;
      setState(() {
        _currentClip = clip.copyWith(editSpec: spec);
        _showIntroOutro =
            _hookFootageEnabled || _closeFootageEnabled || _coldOpenEnabled;
        _motionPreviewStale = true;
      });
      final patch = Map<String, dynamic>.from(spec)..remove('captions');
      await _editCtl.enqueueAndFlush(clip.id, {
        'edit_spec': patch,
      }, invalidate: false);
      // Mirror Close (peek sebelum outro): loncat ke awal blok Hook di depan IN.
      final hookOn =
          (_hookFootageEnabled && _hookFootageFile != null) || _coldOpenEnabled;
      if (hookOn) {
        final dur = (_hookFootageEnabled && _hookFootageFile != null)
            ? (_hookFootageDurationMs > 0 ? _hookFootageDurationMs : 3000)
                  .clamp(500, 12000)
            : (_coldOpenEndMs > _coldOpenStartMs
                      ? _coldOpenEndMs - _coldOpenStartMs
                      : 2500)
                  .clamp(1500, 4000);
        final hookStart = math.max(0, clip.startMs - dur);
        _playbackMs.value = hookStart;
        final seekSrc = _coldOpenEnabled ? _coldOpenStartMs : clip.startMs;
        final vc = _videoController;
        if (vc != null && vc.value.isInitialized) {
          unawaited(vc.seekTo(Duration(milliseconds: seekSrc)));
        }
      }
      _timelineCtl.reloadFromClip();
      _markBakeStale();
      _preferLiveForGamingEdit();
      _endWorkChip(
        success: true,
        detail: hookOn
            ? 'Hook depan aktif (bake prepend, seperti Close append)'
            : 'Hook footage dilepas',
      );
      if (toast && mounted) {
        final durSec =
            ((_hookFootageDurationMs > 0 ? _hookFootageDurationMs : 3000).clamp(
              500,
              12000,
            ) /
            1000);
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text(
              _hookFootageEnabled && _hookFootageFile != null
                  ? 'Hook depan ${durSec.toStringAsFixed(1)}s sebelum isi (Live = export).'
                  : 'Hook footage dilepas.',
            ),
            backgroundColor: CfColors.brand,
          ),
        );
      }
    } catch (e) {
      _endWorkChip(success: false, detail: 'Gagal sync hook depan');
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text('Gagal sync hook depan: $e'),
            backgroundColor: CfColors.error,
          ),
        );
      }
    } finally {
      _hookFootageSyncing = false;
    }
  }

  Future<void> _importHookFootagePaths(List<String> paths) async {
    final clip = _currentClip;
    if (clip == null || paths.isEmpty) return;
    try {
      final items = await importClipMedia(ref, clip.id, paths);
      if (!mounted) return;
      if (items.isEmpty) {
        ScaffoldMessenger.of(context).showSnackBar(
          const SnackBar(
            content: Text('Gagal impor video hook depan.'),
            backgroundColor: CfColors.error,
          ),
        );
        return;
      }
      final it = items.first;
      setState(() {
        _hookFootageEnabled = true;
        _hookFootageFile = it.name;
        _hookFootageLabel = it.name;
        _hookFootageDurationMs = it.durationMs > 0 ? it.durationMs : 3000;
        // Footage eksternal menang; cold-open sumber dimatikan.
        _coldOpenEnabled = false;
        _showIntroOutro = true;
      });
      await _syncHookFootage(toast: true);
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text(
              e.toString().replaceFirst(
                RegExp(r'^ApiException( \(\d+\))?: '),
                '',
              ),
            ),
            backgroundColor: CfColors.error,
          ),
        );
      }
    }
  }

  Future<void> _pickHookFootage() async {
    final files = await FilePicker.pickFiles(
      dialogTitle: 'Pilih video hook depan / cold open visual',
      type: FileType.custom,
      allowedExtensions: const ['mp4', 'mov', 'm4v', 'webm', 'mkv'],
    );
    if (files.isEmpty) return;
    final paths = files
        .map((f) => f.path)
        .whereType<String>()
        .where((p) => p.isNotEmpty)
        .toList();
    if (paths.isEmpty) {
      for (final f in files) {
        final bytes = await f.xFile.readAsBytes();
        if (bytes.isEmpty) continue;
        final clip = _currentClip;
        if (clip == null) return;
        final item = await uploadClipMedia(ref, clip.id, bytes, f.name);
        setState(() {
          _hookFootageEnabled = true;
          _hookFootageFile = item.name;
          _hookFootageLabel = item.name;
          _hookFootageDurationMs = item.durationMs > 0 ? item.durationMs : 3000;
          _coldOpenEnabled = false;
          _showIntroOutro = true;
        });
        await _syncHookFootage(toast: true);
        return;
      }
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          const SnackBar(content: Text('Tidak ada file video yang dipilih.')),
        );
      }
      return;
    }
    await _importHookFootagePaths(paths);
  }

  Future<void> _removeActiveHookFootage() async {
    setState(() {
      _hookFootageEnabled = false;
      _hookFootageFile = null;
      _hookFootageLabel = null;
      _hookFootageDurationMs = 0;
      _showIntroOutro = _closeFootageEnabled || _coldOpenEnabled;
    });
    await _syncHookFootage(toast: true);
  }

  /// Terapkan kandidat saran hook: headline + cold_open + flash_blur di junction.
  Future<void> _applyHookCandidate(Map<String, dynamic> cand) async {
    final clip = _currentClip;
    if (clip == null) return;
    final startMs = (cand['start_ms'] as num?)?.toInt() ?? 0;
    final endMs = (cand['end_ms'] as num?)?.toInt() ?? 0;
    final headline = (cand['headline'] as String?)?.trim();
    final text = (cand['text'] as String?)?.trim();
    if (endMs <= startMs) return;

    final durMs = (endMs - startMs).clamp(1500, 3500);
    final clampedEnd = startMs + durMs;

    setState(() {
      if (headline != null && headline.isNotEmpty) {
        _headlineController.text = headline;
        _isHeadlineDirty = true;
      }
      _coldOpenEnabled = true;
      _coldOpenStartMs = startMs;
      _coldOpenEndMs = clampedEnd;
      _coldOpenText = text;
      // Cold-open dari sumber: matikan footage eksternal agar tidak bentrok.
      _hookFootageEnabled = false;
      _showIntroOutro = true;
    });

    final spec = Map<String, dynamic>.from(clip.editSpec ?? {});
    spec['cold_open'] = _coldOpenJson();
    spec['hook_footage'] = _hookFootageJson();

    var motion = Map<String, dynamic>.from(clip.motionSpec ?? {});
    final moments = List<Map<String, dynamic>>.from(
      ((motion['flash_blur_moments'] as List?) ?? const [])
          .whereType<Map>()
          .map((m) => Map<String, dynamic>.from(m)),
    );
    moments.removeWhere((m) => m['brand'] == 'hook_cold_open');
    moments.add({
      ...FlashBlurTemplate.flashBlur.momentAt(0, enabled: true),
      'brand': 'hook_cold_open',
    });
    motion['flash_blur_moments'] = moments;

    final updated = clip.copyWith(
      hookHeadline: _headlineController.text,
      editSpec: spec,
      motionSpec: motion,
    );
    setState(() {
      _currentClip = updated;
      _motionPreviewStale = true;
    });

    final editPatch = Map<String, dynamic>.from(spec)..remove('captions');
    await _editCtl.enqueueAndFlush(clip.id, {
      'hook_headline': _headlineController.text,
      'edit_spec': editPatch,
      'motion_spec': motion,
    }, invalidate: false);
    await _syncHookFootage(toast: false);
    // Loncat ke blok Hook di depan IN (mirror Close → loncat ke akhir sebelum outro).
    final hookStart = math.max(0, clip.startMs - durMs);
    _playbackMs.value = hookStart;
    final vc = _videoController;
    if (vc != null && vc.value.isInitialized) {
      unawaited(vc.seekTo(Duration(milliseconds: startMs)));
    }
    _timelineCtl.reloadFromClip();
    _markBakeStale();
    if (mounted) {
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          content: Text(
            'Hook depan diterapkan: "${_headlineController.text}" '
            '(${(durMs / 1000).toStringAsFixed(1)}s sebelum isi + flash_blur)',
          ),
          backgroundColor: CfColors.brand,
        ),
      );
    }
  }

  Future<void> _clearColdOpen({bool toast = false}) async {
    final clip = _currentClip;
    if (clip == null) return;
    setState(() {
      _coldOpenEnabled = false;
      _coldOpenStartMs = 0;
      _coldOpenEndMs = 0;
      _coldOpenText = null;
      _showIntroOutro = _hookFootageEnabled || _closeFootageEnabled;
    });
    final spec = Map<String, dynamic>.from(clip.editSpec ?? {});
    spec['cold_open'] = _coldOpenJson();
    var motion = Map<String, dynamic>.from(clip.motionSpec ?? {});
    final moments = List<Map<String, dynamic>>.from(
      ((motion['flash_blur_moments'] as List?) ?? const [])
          .whereType<Map>()
          .map((m) => Map<String, dynamic>.from(m)),
    );
    moments.removeWhere((m) => m['brand'] == 'hook_cold_open');
    motion['flash_blur_moments'] = moments;
    setState(() {
      _currentClip = clip.copyWith(editSpec: spec, motionSpec: motion);
      _motionPreviewStale = true;
    });
    final editPatch = Map<String, dynamic>.from(spec)..remove('captions');
    await _editCtl.enqueueAndFlush(clip.id, {
      'edit_spec': editPatch,
      'motion_spec': motion,
    }, invalidate: false);
    _markBakeStale();
    if (toast && mounted) {
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(
          content: Text('Cold open dilepas.'),
          backgroundColor: CfColors.brand,
        ),
      );
    }
  }

  Future<void> _showSuggestHookDialog() async {
    final clip = _currentClip;
    if (clip == null || _suggestingHook) return;
    setState(() => _suggestingHook = true);
    _beginWorkChip(
      'Saran hook',
      detail: 'Menyaring kandidat dari transkrip…',
      percent: 20,
      pollServer: false,
    );
    try {
      final res = await suggestHookCandidates(ref, clip.id);
      _endWorkChip(success: true, detail: 'Kandidat siap');
      if (!mounted) return;
      final cands = ((res?['candidates'] as List?) ?? const [])
          .whereType<Map>()
          .map((m) => Map<String, dynamic>.from(m))
          .toList();
      if (cands.isEmpty) {
        ScaffoldMessenger.of(context).showSnackBar(
          const SnackBar(
            content: Text('Tidak ada kandidat hook dari transkrip ini.'),
            backgroundColor: CfColors.error,
          ),
        );
        return;
      }
      final engine = res?['engine'] as String? ?? 'rules';
      await showDialog<void>(
        context: context,
        builder: (ctx) {
          return AlertDialog(
            backgroundColor: CfColors.surfaceRaised,
            title: const Text(
              'Saran hook depan',
              style: TextStyle(color: CfColors.textPrimary, fontSize: 16),
            ),
            content: SizedBox(
              width: 420,
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    'AI mengusulkan, Anda memilih. Engine: $engine',
                    style: const TextStyle(
                      color: CfColors.textTertiary,
                      fontSize: 11,
                    ),
                  ),
                  const SizedBox(height: 12),
                  for (var i = 0; i < cands.length; i++) ...[
                    if (i > 0) const SizedBox(height: 8),
                    _hookCandidateTile(cands[i], () {
                      Navigator.of(ctx).pop();
                      unawaited(_applyHookCandidate(cands[i]));
                    }),
                  ],
                ],
              ),
            ),
            actions: [
              TextButton(
                onPressed: () => Navigator.of(ctx).pop(),
                child: const Text('Batal'),
              ),
            ],
          );
        },
      );
    } catch (e) {
      _endWorkChip(success: false, detail: 'Gagal saran hook');
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text(
              e.toString().replaceFirst(
                RegExp(r'^ApiException( \(\d+\))?: '),
                '',
              ),
            ),
            backgroundColor: CfColors.error,
          ),
        );
      }
    } finally {
      if (mounted) setState(() => _suggestingHook = false);
    }
  }

  Widget _hookCandidateTile(Map<String, dynamic> c, VoidCallback onPick) {
    final score = (c['score'] as num?)?.toInt() ?? 0;
    final headline = c['headline'] as String? ?? '';
    final text = c['text'] as String? ?? '';
    final reasons = ((c['reasons'] as List?) ?? const [])
        .map((e) => e.toString())
        .where((s) => s.isNotEmpty)
        .take(3)
        .join(' · ');
    final dur = (c['duration_s'] as num?)?.toDouble() ?? 0;
    return Material(
      color: CfColors.surface,
      borderRadius: BorderRadius.circular(10),
      child: InkWell(
        onTap: onPick,
        borderRadius: BorderRadius.circular(10),
        child: Padding(
          padding: const EdgeInsets.all(12),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                children: [
                  Expanded(
                    child: Text(
                      headline.isNotEmpty ? headline : text,
                      style: const TextStyle(
                        color: CfColors.textPrimary,
                        fontSize: 13,
                        fontWeight: FontWeight.w700,
                      ),
                    ),
                  ),
                  Container(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 8,
                      vertical: 2,
                    ),
                    decoration: BoxDecoration(
                      color: const Color(0xFF2563EB).withValues(alpha: 0.15),
                      borderRadius: BorderRadius.circular(999),
                    ),
                    child: Text(
                      '$score',
                      style: const TextStyle(
                        color: Color(0xFF60A5FA),
                        fontSize: 11,
                        fontWeight: FontWeight.w700,
                        fontFamily: 'monospace',
                      ),
                    ),
                  ),
                ],
              ),
              if (headline.isNotEmpty && text.isNotEmpty) ...[
                const SizedBox(height: 4),
                Text(
                  text,
                  maxLines: 2,
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(
                    color: CfColors.textSecondary,
                    fontSize: 11,
                    height: 1.3,
                  ),
                ),
              ],
              const SizedBox(height: 4),
              Text(
                [
                  if (dur > 0) '${dur.toStringAsFixed(1)}s',
                  if (reasons.isNotEmpty) reasons,
                ].join(' · '),
                style: const TextStyle(
                  color: CfColors.textTertiary,
                  fontSize: 10,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }

  void _setGamingLayout(GamingLayout next, {bool live = false}) {
    final clip = _currentClip;
    if (clip == null) return;
    final modeChanged = next.transcriptMode != _gamingLayout.transcriptMode;
    _gamingLayout = next;
    final spec = {
      ...?clip.editSpec,
      'crop_mode': 'gaming',
      'gaming_layout': next.toJson(),
      if (!live) 'gaming_composition_active': false,
    };
    _currentClip = clip.copyWith(editSpec: spec);
    _preferLiveForGamingEdit();
    if (!live) _markBakeStale();
    if (live) {
      setState(() {});
      return;
    }
    setState(() {});
    _editCtl.enqueue(clip.id, {'edit_spec': spec}, debounceMs: 400);
    if (modeChanged) {
      unawaited(_applyGamingTranscriptMode(next.transcriptMode));
    } else {
      _markBakeStale();
    }
  }

  /// Jalankan filter AI agar caption/teks motion ikut mode gamer_only / with_game.
  Future<void> _applyGamingTranscriptMode(GamingTranscriptMode mode) async {
    final clip = _currentClip;
    if (clip == null) return;
    if (mounted) {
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
    }
    final res = await applyGamingTranscriptFilter(ref, clip.id, mode);
    if (!mounted) return;
    _adoptEditRev(clip.id, (res?['edit_rev'] as num?)?.toInt());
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
    final next = _gamingLayout.copyWith(
      transcriptMode: mode,
      dropWordIdxs: mode == GamingTranscriptMode.gamerOnly ? drop : const [],
    );
    _gamingLayout = next;
    final spec = {
      ...?_currentClip?.editSpec,
      'crop_mode': 'gaming',
      'gaming_layout': next.toJson(),
    };
    setState(() {
      _currentClip = _currentClip?.copyWith(editSpec: spec);
    });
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
                          : 'Tidak ada dialog game terdeteksi — caption dari suara gamer ($engine).'))
              : 'Caption menampilkan gamer + suara game. Live + Motion diperbarui.',
        ),
        duration: const Duration(seconds: 3),
        backgroundColor: partial ? CfColors.error : CfColors.brand,
      ),
    );
    // Live ikut layout; bake usang sampai tombol Motion (cek final).
    _preferLiveForGamingEdit();
    _markBakeStale();
  }

  /// Aktifkan Gaming: layout facecam+game + seed angle split full-klip.
  /// Membersihkan sisa Black/Blur BG (`background_mode`, framing letterbox) agar
  /// bake tidak letterbox hitam sementara Live sudah split.
  Future<void> _activateGamingMode({bool reseedsAngles = false}) async {
    final clip = _currentClip;
    setState(() => _selectedCropMode = 'gaming');
    if (clip == null) return;
    _gamingLayout = GamingLayout.fromEditSpec(clip.editSpec);
    if (clip.editSpec?['gaming_layout'] == null) {
      _gamingLayout = GamingLayout.defaults();
    }
    final existing = List<ClipAngle>.from(_angles);
    final dur = clip.endMs - clip.startMs;
    final hasCoveringSplit = existing.any(
      (a) =>
          a.split &&
          a.startMs <= clip.startMs + 200 &&
          a.endMs >= clip.endMs - 200 &&
          (a.endMs - a.startMs) >= dur * 0.85,
    );
    if (!hasCoveringSplit || reseedsAngles) {
      final seeded = ClipAngle(
        id: ClipAngle.newId(),
        startMs: clip.startMs,
        endMs: clip.endMs,
        split: true,
        // Face: close-up atas tubuh
        x: 0.50,
        y: 0.36,
        zoom: 1.90,
        // Game: lebih lebar
        x2: 0.50,
        y2: 0.55,
        zoom2: 1.12,
      );
      // Hapus split lama yang overlapping penuh agar tidak dobel.
      final kept = existing
          .where(
            (a) =>
                !(a.split &&
                    a.startMs < seeded.endMs &&
                    a.endMs > seeded.startMs &&
                    (a.endMs - a.startMs) > dur * 0.5),
          )
          .toList();
      _setAngles([seeded, ...kept], live: false);
    }

    // Pulihkan split_moments + framing crop setelah letterbox Black/Blur BG.
    final rawMotion = clip.motionSpec;
    final restored = rawMotion == null
        ? null
        : _restoreMotionGridAfterLetterbox(
            Map<String, dynamic>.from(rawMotion),
            framing: 'crop',
          );
    _letterboxRulesForClipId = null;
    _seededGridForClipId = null;

    // Jangan sentuh Hook/cold_open — mandiri seperti Close/outro.
    final spec = {
      ...?_currentClip?.editSpec,
      'crop_mode': 'gaming',
      'background_mode': 'gaming',
      'gaming_layout': _gamingLayout.toJson(),
      'reframe': ClipAngle.toEditSpec(_angles),
    };
    _currentClip = clip.copyWith(
      editSpec: spec,
      motionSpec: restored ?? clip.motionSpec,
    );
    _preferLiveForGamingEdit();
    setState(() {
      _activeTabIndex = _angleTab;
      _showToolPanel = true;
      _angleEditPanel = 0;
    });
    await _editCtl.flushNow();
    final okEdit = await _editCtl.enqueueAndFlush(clip.id, {
      'edit_spec': spec,
    }, invalidate: false);
    if (!okEdit || !mounted) return;
    if (restored != null) {
      await _editCtl.enqueueAndFlush(clip.id, {
        'motion_spec': restored,
      }, invalidate: false);
    }
    if (!mounted) return;
    _markBakeStale();
  }

  /// Buang `split_moments` yang overlap rentang absolut [ranges] (agar label Grid AI hilang).
  static Map<String, dynamic> _stripOverlappingSplitMoments(
    Map<String, dynamic> motion,
    List<(int, int)> ranges,
    int clipStartMs,
  ) {
    final raw = motion['split_moments'];
    if (raw is! List || ranges.isEmpty) return motion;
    bool overlaps(int s, int e) {
      for (final (rs, re) in ranges) {
        final o = math.min(e, re) - math.max(s, rs);
        if (o > (e - s) * 0.3) return true;
      }
      return false;
    }

    motion['split_moments'] = [
      for (final m in raw)
        if (m is Map && m['start_ms'] is num && m['end_ms'] is num)
          if (!overlaps(
            clipStartMs + (m['start_ms'] as num).toInt(),
            clipStartMs + (m['end_ms'] as num).toInt(),
          ))
            m,
    ];
    return motion;
  }

  /// [live] true: hanya perbarui preview live (tanpa setState penuh / tanpa bake).
  /// [live] false: commit edit_spec.reframe + kunci beat + debounce simpan.
  /// [suppressSplitRanges] rentang absolut yang dihapus → buang split_moments agar label Grid AI tidak muncul lagi.
  void _setAngles(
    List<ClipAngle> angles, {
    bool live = false,
    List<(int, int)> suppressSplitRanges = const [],
  }) {
    final clip = _currentClip;
    if (clip == null) return;
    // Gaming / Grid: angle Hook harus `layout: split` agar bake = Live
    // (Live selalu menggambar split di mode gaming meski reframe belum split).
    if (_isGamingMode) {
      angles = [
        for (final a in angles)
          if (!a.split &&
              (a.id.startsWith('angle_hook_') ||
                  (a.endMs - a.startMs <= 6000 &&
                      a.startMs <= clip.startMs + 50)))
            a.copyWith(
              split: true,
              x: a.x == 0.5 ? 0.30 : a.x,
              y: a.y == 0.5 ? 0.42 : a.y,
              zoom: math.max(a.zoom, 1.6),
              zoom2: math.max(a.zoom2, 1.6),
            )
          else
            a,
      ];
    }
    if (!live) {
      _pushEditUndo('angle');
      final manual = angles
          .where((a) => !a.id.startsWith('gme_'))
          .toList(growable: false);
      if (manual.isNotEmpty) {
        angles = [
          for (final a in angles)
            if (!a.id.startsWith('gme_') ||
                !manual.any((m) => m.startMs < a.endMs && m.endMs > a.startMs))
              a,
        ];
      }
    }
    final spec = {
      ...?clip.editSpec,
      'reframe': ClipAngle.toEditSpec(angles),
      if (!live) 'gaming_composition_active': false,
    };
    // Angle → edit_spec.reframe + kunci beat (waktu relatif klip).
    Map<String, dynamic>? motion = live
        ? clip.motionSpec
        : lockBeatAt(clip.motionSpec, _playbackMs.value - clip.startMs);
    if (!live) {
      final prev = ClipAngle.fromEditSpec(clip.editSpec);
      final removed = <(int, int)>[
        for (final p in prev)
          if (p.split && !angles.any((a) => a.id == p.id)) (p.startMs, p.endMs),
        ...suppressSplitRanges,
      ];
      if (removed.isNotEmpty && motion != null) {
        motion = _stripOverlappingSplitMoments(
          Map<String, dynamic>.from(motion),
          removed,
          clip.startMs,
        );
      }
    }
    _currentClip = clip.copyWith(editSpec: spec, motionSpec: motion);
    _anglesLive.value = List<ClipAngle>.from(angles);
    if (_isGamingMode) _preferLiveForGamingEdit();
    if (!live) _markBakeStale();
    if (!_angleDirty || !live) {
      setState(() => _angleDirty = true);
    }
    if (live) {
      // Seret/zoom/slider: tunda commit agar 60 fps tidak memukul API & setState.
      _angleSave?.cancel();
      _angleSave = Timer(const Duration(milliseconds: 280), () {
        if (mounted) _setAngles(_anglesLive.value, live: false);
      });
      return;
    }
    _angleSave?.cancel();
    _angleSave = Timer(const Duration(milliseconds: 160), () async {
      final c = _currentClip;
      if (c == null) return;
      // Antrean tunggal — hindari race PUT yang menimpa JSONB.
      _editCtl.enqueue(
        c.id,
        EditorSceneSource(
          motionSpec: c.motionSpec,
          editSpec: c.editSpec,
        ).toPersistPayload(),
        invalidate: false,
        debounceMs: 500,
      );
      if (mounted && _angleDirty) {
        setState(() => _angleDirty = false);
      }
      if (_isGamingMode) _preferLiveForGamingEdit();
      _markBakeStale();
    });
  }

  /// Ubah angle di playhead; bila playhead belum punya angle, buat/belah segmen.
  /// Playhead di blok Hook (sebelum IN) tetap mengedit angle pembuka — tidak stuck.
  void _editAngleAtPlayhead(
    ClipAngle Function(ClipAngle a) fn, {
    bool live = false,
  }) {
    final clip = _currentClip;
    if (clip == null) return;
    final ensured = ClipAngle.ensureEditable(
      _angles,
      _playbackMs.value,
      clip.startMs,
      clip.endMs,
    );
    if (ensured == null) return;
    final (list, target) = ensured;
    final next = fn(target);
    _setAngles([
      for (final a in list) a.id == target.id ? next : a,
    ], live: live);
  }

  /// Lapisan gestur di Live Edit saat tab Angle: seret = geser angle, scroll/cubit = zoom.
  Widget _buildAngleGestureLayer(VideoPlayerController controller) {
    return LayoutBuilder(
      builder: (_, box) {
        final w = box.maxWidth;
        final h = box.maxHeight;

        // Saat split, gestur mengubah panel yang disentuh (atas/bawah).
        void editView(
          ClipAngle Function(ClipAngle v, bool split) fn, {
          bool live = true,
        }) {
          _editAngleAtPlayhead(
            (a) => a.split
                ? a.withPanel(_angleEditPanel, (v) => fn(v, true))
                : fn(a, false),
            live: live,
          );
        }

        void pickPanel(Offset local) {
          final a = _liveAngleAt(_angles, _playbackMs.value);
          if (a == null || !a.split) return;
          final g = _gamingLayout;
          final faceFirst = g.faceIndex == 0;
          int visualSlot;
          if (g.horizontal) {
            final cut = faceFirst
                ? w * g.clampedFaceFrac
                : w * (1 - g.clampedFaceFrac);
            visualSlot = local.dx < cut ? 0 : 1;
          } else {
            final cut = faceFirst
                ? h * g.clampedFaceFrac
                : h * (1 - g.clampedFaceFrac);
            visualSlot = local.dy < cut ? 0 : 1;
          }
          // Slot visual 0 = panel pertama di layar → angle face atau game.
          final angleIdx = faceFirst ? visualSlot : (visualSlot == 0 ? 1 : 0);
          if (angleIdx != _angleEditPanel) {
            setState(() => _angleEditPanel = angleIdx);
          }
        }

        void pan(Offset d) {
          editView((v, split) {
            if (split || _effectiveCropMode == 'auto_frame' || _isGamingMode) {
              final isFace = _angleEditPanel == 0;
              final targetAspect = split || _isGamingMode
                  ? _gamingLayout.panelAspect(isFace ? 0 : 1)
                  : 9 / 16;
              final panelH = (split || _isGamingMode)
                  ? h *
                        (isFace
                            ? _gamingLayout.clampedFaceFrac
                            : _gamingLayout.gameFrac)
                  : h;
              final panelW =
                  (split || _isGamingMode) && _gamingLayout.horizontal
                  ? w *
                        (isFace
                            ? _gamingLayout.clampedFaceFrac
                            : _gamingLayout.gameFrac)
                  : w;
              final win = v.cropWindow(
                srcAspect: controller.value.aspectRatio,
                targetAspect: targetAspect,
              );
              return v.copyWith(
                x: v.x - d.dx / panelW * win.width,
                y: v.y - d.dy / panelH * win.height,
              );
            }
            return v.copyWith(
              x: v.x - d.dx / w / v.zoom,
              y: v.y - d.dy / h / v.zoom,
            );
          });
        }

        return Listener(
          onPointerSignal: (e) {
            if (e is PointerScrollEvent) {
              pickPanel(e.localPosition);
              editView(
                (v, _) =>
                    v.copyWith(zoom: v.zoom * (1 - e.scrollDelta.dy * 0.0015)),
              );
            }
          },
          child: GestureDetector(
            behavior: HitTestBehavior.opaque,
            onScaleStart: (d) {
              pickPanel(d.localFocalPoint);
              final a = _liveAngleAt(_angles, _playbackMs.value);
              _angleGestureZoom = a == null
                  ? 1.0
                  : (a.split ? a.panel(_angleEditPanel) : a).zoom;
            },
            onScaleUpdate: (d) {
              if ((d.scale - 1).abs() > 0.01) {
                editView(
                  (v, _) => v.copyWith(zoom: _angleGestureZoom * d.scale),
                );
              }
              if (d.focalPointDelta != Offset.zero) pan(d.focalPointDelta);
            },
            onScaleEnd: (_) => editView((v, _) => v, live: false),
            child: ListenableBuilder(
              listenable: Listenable.merge([_playbackMs, _anglesLive]),
              builder: (_, _) {
                final ms = _playbackMs.value;
                final a = _liveAngleAt(_angles, ms);
                final split = a != null && a.split;
                final hint = Container(
                  decoration: BoxDecoration(
                    border: Border.all(
                      color: a == null
                          ? Colors.white38
                          : split
                          ? Colors.transparent
                          : CfColors.brand,
                      width: 2,
                    ),
                  ),
                  alignment: Alignment.bottomCenter,
                  padding: const EdgeInsets.only(bottom: 10),
                  child: Container(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 8,
                      vertical: 4,
                    ),
                    decoration: BoxDecoration(
                      color: Colors.black.withValues(alpha: 0.6),
                      borderRadius: BorderRadius.circular(12),
                    ),
                    child: Text(
                      a == null
                          ? 'Angle otomatis · seret untuk atur'
                          : a.id.startsWith('angle_hook_')
                          ? 'Hook · panel ${_angleEditPanel == 0 ? 'atas' : 'bawah'} · seret = geser · scroll = zoom ${a.panel(_angleEditPanel).zoom.toStringAsFixed(1)}×'
                          : split
                          ? 'Panel ${_angleEditPanel == 0 ? 'atas' : 'bawah'} · seret = geser · scroll = zoom ${a.panel(_angleEditPanel).zoom.toStringAsFixed(1)}×'
                          : 'Seret = geser · scroll = zoom ${a.zoom.toStringAsFixed(1)}×',
                      style: const TextStyle(
                        color: Colors.white,
                        fontSize: 10,
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                  ),
                );
                if (!split) return hint;
                return Stack(
                  fit: StackFit.expand,
                  children: [
                    Column(
                      children: [
                        for (var i = 0; i < 2; i++)
                          Expanded(
                            child: Container(
                              decoration: BoxDecoration(
                                border: Border.all(
                                  color: i == _angleEditPanel
                                      ? kAnglePanelColors[i]
                                      : Colors.white24,
                                  width: i == _angleEditPanel ? 2 : 1,
                                ),
                              ),
                              alignment: Alignment.topLeft,
                              padding: const EdgeInsets.all(6),
                              child: Container(
                                padding: const EdgeInsets.symmetric(
                                  horizontal: 6,
                                  vertical: 2,
                                ),
                                decoration: BoxDecoration(
                                  color: kAnglePanelColors[i].withValues(
                                    alpha: i == _angleEditPanel ? 0.9 : 0.4,
                                  ),
                                  borderRadius: BorderRadius.circular(8),
                                ),
                                child: Text(
                                  i == 0 ? 'Atas' : 'Bawah',
                                  style: const TextStyle(
                                    color: Colors.white,
                                    fontSize: 10,
                                    fontWeight: FontWeight.w700,
                                  ),
                                ),
                              ),
                            ),
                          ),
                      ],
                    ),
                    hint,
                  ],
                );
              },
            ),
          ),
        );
      },
    );
  }

  /// 'motion' | 'plain'; null = otomatis (motion bila klip punya motion plan).
  String? _editorMode;

  bool _isMotionMode(Clip? clip) =>
      (clip?.hasMotionPlan ?? false) && _editorMode != 'plain';

  void _setEditorMode(String mode) {
    if (_editorMode == mode) return;
    setState(() => _editorMode = mode);
    final synced = _liveSyncedClip;
    if (synced != null) {
      _editCtl.enqueue(synced.id, {
        'edit_spec': synced.editSpec,
      }, debounceMs: 300);
      // Aktifkan Motion + format letterbox → terapkan aturan rasio ke semua gaya.
      if (mode == 'motion' && _isLetterboxFormat && synced.hasMotionPlan) {
        _letterboxRulesForClipId = null;
        _ensureLetterboxMotionRules(synced);
      }
    }
  }

  Widget _buildModeSwitch(Clip? clip) {
    final hasMotion = (clip?.hasMotionPlan ?? false);
    final motion = _isMotionMode(clip);
    Widget seg(
      String mode,
      String label,
      IconData icon,
      bool active, {
      String? disabledTip,
    }) {
      final enabled = disabledTip == null;
      final color = active
          ? Colors.white
          : enabled
          ? CfColors.textSecondary
          : CfColors.textTertiary;
      return Tooltip(
        message:
            disabledTip ??
            (mode == 'motion'
                ? 'Proxy + layer motion live; Bake opsional untuk cek FFmpeg'
                : 'Edit biasa: caption karaoke & hook, satu preview'),
        child: InkWell(
          onTap: enabled ? () => _setEditorMode(mode) : null,
          borderRadius: BorderRadius.circular(16),
          child: AnimatedContainer(
            duration: const Duration(milliseconds: 160),
            padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 6),
            decoration: BoxDecoration(
              color: active
                  ? (mode == 'motion'
                        ? const Color(0xFF8B5CF6)
                        : const Color(0xFF22B866))
                  : Colors.transparent,
              borderRadius: BorderRadius.circular(16),
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                Icon(icon, size: 14, color: color),
                const SizedBox(width: 6),
                Text(
                  label,
                  style: TextStyle(
                    color: color,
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

    return Container(
      padding: const EdgeInsets.all(3),
      decoration: BoxDecoration(
        color: CfColors.surfaceRaised,
        borderRadius: BorderRadius.circular(20),
        border: Border.all(color: CfColors.border),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          seg(
            'motion',
            'Motion',
            LucideIcons.sparkles,
            motion,
            disabledTip: hasMotion
                ? null
                : 'Belum ada motion plan. Generate AI Motion di halaman Review dulu.',
          ),
          seg('plain', 'Tanpa Motion', LucideIcons.film, !motion),
        ],
      ),
    );
  }

  /// Simpan posisi teks motion ke edit_spec + kunci beat di motion_spec (`null` = reset).
  void _setTextXform(String key, TextXform? xform) {
    final clip = _currentClip;
    if (clip == null) return;
    _pushEditUndo('text_layout');
    final spec = {...?clip.editSpec};
    final tl = Map<String, dynamic>.from(
      spec['text_layout'] as Map? ?? const {},
    );
    if (xform == null) {
      tl.remove(key);
    } else {
      tl[key] = xform.toJson();
    }
    spec['text_layout'] = tl;
    final relMs = _playbackMs.value - clip.startMs;
    Map<String, dynamic>? motion = clip.motionSpec;
    if (xform != null) {
      motion = writeTextLayoutToMotionPlan(
        motionSpec: motion,
        absoluteMs: relMs,
        key: key,
        x: xform.x,
        y: xform.y,
        scale: xform.scale,
      );
    } else {
      motion = lockBeatAt(motion, relMs);
    }
    setState(
      () => _currentClip = clip.copyWith(editSpec: spec, motionSpec: motion),
    );
    // Geser/scale teks: ke Live supaya handle + font Flutter langsung terlihat.
    _preferLiveForGamingEdit();
    _textLayoutSave?.cancel();
    _textLayoutSave = Timer(const Duration(milliseconds: 500), () async {
      final synced = _liveSyncedClip;
      if (synced == null) return;
      final ok = await _editCtl.enqueueAndFlush(synced.id, {
        'edit_spec': synced.editSpec,
        if (synced.motionSpec != null) 'motion_spec': synced.motionSpec,
      }, invalidate: false);
      if (!ok || !mounted) return;
      // onFlushSucceeded sudah invalidate text-layout.
      _markBakeStale();
    });
  }

  MotionEditSnapshot _currentEditSnapshot([String label = '']) =>
      MotionEditSnapshot(
        label: label,
        editSpec: _currentClip?.editSpec,
        motionSpec: _currentClip?.motionSpec,
      );

  void _pushEditUndo(String label) {
    _editUndo.pushBefore(_currentEditSnapshot(label));
  }

  void _applyEditSnapshot(MotionEditSnapshot snap) {
    final clip = _currentClip;
    if (clip == null) return;
    setState(() {
      _currentClip = clip.copyWith(
        editSpec: snap.editSpec,
        motionSpec: snap.motionSpec,
      );
      _syncAnglesLive(_currentClip);
    });
    _markBakeStale();
    _editCtl.enqueue(clip.id, {
      'edit_spec': snap.editSpec,
      if (snap.motionSpec != null) 'motion_spec': snap.motionSpec,
    }, debounceMs: 200);
  }

  void _undoEdit() {
    final prev = _editUndo.undo(_currentEditSnapshot('undo'));
    if (prev != null) {
      _applyEditSnapshot(prev);
      if (mounted) {
        ScaffoldMessenger.of(context)
          ..hideCurrentSnackBar()
          ..showSnackBar(
            const SnackBar(
              content: Text('Undo diterapkan'),
              duration: Duration(milliseconds: 1100),
            ),
          );
      }
    }
  }

  void _redoEdit() {
    final next = _editUndo.redo(_currentEditSnapshot('redo'));
    if (next != null) {
      _applyEditSnapshot(next);
      if (mounted) {
        ScaffoldMessenger.of(context)
          ..hideCurrentSnackBar()
          ..showSnackBar(
            const SnackBar(
              content: Text('Redo diterapkan'),
              duration: Duration(milliseconds: 1100),
            ),
          );
      }
    }
  }

  /// Lapisan teks motion yang bisa digeser & diubah ukurannya di Live Edit.
  /// [chromeOnly] true: video sudah memuat teks bakaran — hanya kotak/handle edit.
  Widget _buildMotionTextLayer(
    Clip clip,
    MotionTextLayout? layout, {
    bool chromeOnly = false,
  }) {
    if (layout == null || layout.isEmpty) return const SizedBox.shrink();
    return MotionTextLayer(
      layout: layout,
      clipStartMs: clip.startMs,
      playbackMs: _playbackMs,
      overrides: TextXform.parse(clip.editSpec),
      onChanged: _setTextXform,
      onReset: (key) => _setTextXform(key, null),
      chromeOnly: chromeOnly,
    );
  }

  @override
  void dispose() {
    _textLayoutSave?.cancel();
    _mediaPersistTimer?.cancel();
    _angleSave?.cancel();
    // Habiskan antrean dulu — jangan buang pending di dispose controller.
    unawaited(_editCtl.flushAll().whenComplete(_editCtl.dispose));
    HardwareKeyboard.instance.removeHandler(_onPasteKey);
    _videoController?.removeListener(_onVideoTick);
    _videoController?.dispose();
    _headlineController.dispose();
    _watermarkController.dispose();
    _playbackMs.dispose();
    _anglesLive.dispose();
    _timelineCtl.dispose();
    _motionRefreshTimer?.cancel();
    _wmXformSave?.cancel();
    _workChipPoll?.cancel();
    _workChipHide?.cancel();
    _wsWorkSub?.cancel();
    _liveSfx.dispose();
    super.dispose();
  }

  String? _motionPreviewUrl;

  /// Video motion tanpa teks (kamera, efek, B-roll) untuk latar Live Edit mode Motion.
  String? _motionBaseUrl;

  /// Klip yang preview motion-nya sudah dicek/dimuat (cek cache hanya sekali per klip).
  String? _motionPreviewClipId;

  /// Timer bake idle (bukan auto-bake tiap edit). Reset tiap [_markBakeStale].
  Timer? _motionRefreshTimer;
  int _idleBakeGen = 0;
  static const int _idleBakeDelayMs = 9000;

  /// Sidik jari struktur media (file/mode/blend/waktu) — kunci beat + debounce cepat.
  String? _mediaStructureFingerprint;

  /// Sidik jari bake Preview: struktur + bingkai AE (zoom/crop/ukuran). Bukan X/Y.
  String? _mediaBakeFingerprint;

  /// Render ulang Preview Motion di latar (preview lama tetap tampil).
  bool _motionRefreshing = false;
  bool _motionRefreshQueued = false;

  /// Preview yang tampil dibuat dari pengaturan lama (sedang/akan diperbarui).
  bool _motionPreviewStale = false;

  /// True saat dialog layar penuh terbuka — pane kecil jadi placeholder
  /// agar satu VideoPlayerController tidak di-mount dua kali.
  bool _fullPreviewOpen = false;

  /// Buka preview layar penuh (Live / Tanpa Motion / Bake Motion).
  Future<void> _openFullPreview(Clip? clip) async {
    if (!mounted) return;
    final bake =
        _isMotionMode(clip) &&
        _previewBakeMode &&
        _motionPreviewUrl != null &&
        !_isMotionPreviewLoading &&
        !_isMotionPreviewRendering;
    if (bake) {
      await showMotionPreviewDialog(context, _motionPreviewUrl!);
      return;
    }
    // Live / plain: pindahkan preview ke dialog (satu decoder).
    setState(() => _fullPreviewOpen = true);
    await showGeneralDialog<void>(
      context: context,
      barrierDismissible: true,
      barrierLabel: 'Tutup preview',
      barrierColor: Colors.black.withValues(alpha: 0.92),
      transitionDuration: const Duration(milliseconds: 180),
      pageBuilder: (ctx, _, _) {
        return SafeArea(
          child: Material(
            color: Colors.transparent,
            child: Stack(
              fit: StackFit.expand,
              children: [
                Center(
                  child: Padding(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 16,
                      vertical: 28,
                    ),
                    child: AspectRatio(
                      aspectRatio: 9 / 16,
                      child: _buildVideoPreviewContainer(clip),
                    ),
                  ),
                ),
                Positioned(
                  top: 8,
                  right: 8,
                  child: IconButton(
                    tooltip: 'Tutup',
                    style: IconButton.styleFrom(
                      backgroundColor: Colors.black54,
                      foregroundColor: Colors.white,
                    ),
                    icon: const Icon(LucideIcons.x),
                    onPressed: () => Navigator.of(ctx).pop(),
                  ),
                ),
                Positioned(
                  top: 12,
                  left: 16,
                  child: Text(
                    _isMotionMode(clip)
                        ? 'Preview Live · layar penuh'
                        : 'Preview · layar penuh',
                    style: const TextStyle(
                      color: Colors.white70,
                      fontSize: 12,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                ),
              ],
            ),
          ),
        );
      },
    );
    if (mounted) setState(() => _fullPreviewOpen = false);
  }

  Widget _fullPreviewButton(Clip? clip) {
    return IconButton(
      tooltip: 'Buka preview layar penuh',
      iconSize: 15,
      visualDensity: VisualDensity.compact,
      padding: EdgeInsets.zero,
      constraints: const BoxConstraints(minWidth: 26, minHeight: 22),
      color: CfColors.textSecondary,
      onPressed: () => _openFullPreview(clip),
      icon: const Icon(LucideIcons.maximize2),
    );
  }

  /// Tombol Refresh Motion: simpan pengaturan lalu bake ulang Preview Motion sekarang.
  Future<void> _refreshMotionPreview() async {
    final clip = _currentClip;
    if (clip == null || !_isMotionMode(clip)) return;
    if (_isMotionPreviewLoading ||
        _isMotionPreviewRendering ||
        _motionRefreshing) {
      return;
    }
    _motionRefreshTimer?.cancel();
    _markBakeStale();
    final proxy = _videoController;
    if (proxy != null && proxy.value.isInitialized && proxy.value.isPlaying) {
      await proxy.pause();
    }
    if (!mounted) return;
    setState(() {
      _previewBakeMode = true;
      _isPlaying = false;
      _motionPreviewUrl = null;
      _motionBaseUrl = null;
    });
    await _loadMotionPreview(clip, render: true, background: false);
  }

  /// Edit gaming/angle: tampilkan Live segera agar clip ikut berubah, bake di latar.
  void _preferLiveForGamingEdit() {
    if (!_previewBakeMode || !mounted) return;
    setState(() => _previewBakeMode = false);
    _syncLiveProxyVolume();
  }

  void _markBakeStale() {
    if (mounted &&
        !_motionPreviewStale &&
        (_motionPreviewUrl != null || _isMotionMode(_currentClip))) {
      setState(() => _motionPreviewStale = true);
    }
    // Bake menyusul di latar setelah idle — tidak memblokir Live.
    _armIdleBake();
  }

  /// Setelah 9 detik tanpa edit: bake FFmpeg di latar (tetap di Live).
  /// Edit baru: batalkan FFmpeg idle (bukan bake tombol — itu sering "Bake gagal").
  void _armIdleBake() {
    _motionRefreshTimer?.cancel();
    _motionRefreshTimer = null;
    final clip = _currentClip;
    // Hanya batalkan idle bake. Bake foreground (tombol Bake) jangan di-cancel
    // oleh edit kecil / markBakeStale — itu yang memunculkan "Bake gagal".
    if (clip != null && _motionRefreshing && !_isMotionPreviewRendering) {
      unawaited(cancelMotionPreview(ref, clip.id));
      _motionRefreshQueued = false;
    }
    if (!_isMotionMode(clip)) return;
    final gen = ++_idleBakeGen;
    _motionRefreshTimer = Timer(
      const Duration(milliseconds: _idleBakeDelayMs),
      () {
        if (!mounted || gen != _idleBakeGen) return;
        unawaited(_runIdleBake(gen));
      },
    );
  }

  Future<void> _runIdleBake(int gen) async {
    if (!mounted || gen != _idleBakeGen) return;
    final c = _currentClip;
    if (c == null || !_isMotionMode(c)) return;
    if (_isMotionPreviewRendering || _motionRefreshing) {
      // Bake lain masih jalan — setelah selesai, stale akan meng-arm ulang.
      return;
    }
    // Jangan pindah ke pane Bake; Live tetap sumber edit.
    _preferLiveForGamingEdit();
    _showBakeAfterNextRefresh = false;
    await _loadMotionPreview(c, render: true, background: true);
  }

  bool get _workChipVisible => _workChipTitle != null;

  void _subscribeWorkWs(String? clipId) {
    _wsWorkSub?.cancel();
    _wsWorkSub = null;
    if (clipId == null) return;
    final ws = ref.read(wsClientProvider);
    ws.connect();
    _wsWorkSub = ws.events.listen((ev) {
      if (!mounted || ev.type != 'progress') return;
      final key = ev.payload['key']?.toString();
      final raw = ev.payload['data'];
      if (key == null || raw is! Map) return;
      if (key != clipId && key != 'motion:$clipId') return;
      _applyServerWorkPayload(
        key,
        Map<String, dynamic>.from(raw),
        eventSequence: ev.eventSequence,
      );
    });
  }

  void _applyServerWorkPayload(
    String key,
    Map<String, dynamic> res, {
    int? eventSequence,
  }) {
    final seq = eventSequence ?? (res['event_sequence'] as num?)?.toInt() ?? 0;
    if (seq > 0 && _lastWorkWsSeq > 0 && seq < _lastWorkWsSeq) {
      return;
    }
    if (seq > _lastWorkWsSeq) {
      _lastWorkWsSeq = seq;
    }
    ref
        .read(activeBakeTaskProvider.notifier)
        .applyProgressPayload(key, res, eventSequence: seq > 0 ? seq : null);
    if (!mounted || _workChipTitle == null) return;
    if (_workChipPhase != FloatingProgressPhase.running) return;
    if (res['done'] == true) return;
    final stage = res['stage'] as String?;
    if (stage == null || stage == 'idle') return;

    final serverPct = (res['percent'] as num?)?.toDouble();
    final serverPhase = res['phase'] as String?;
    final serverDetail = res['detail'] as String? ?? stage;
    final qPos = (res['queue_position'] as num?)?.toInt();
    final rawWait = res['wait_reason'] as String?;
    final lowerDetail = serverDetail.toLowerCase();
    final waitHint =
        rawWait ??
        (lowerDetail.contains('matte') || lowerDetail.contains('person')
            ? 'person-matte'
            : (lowerDetail.contains('cpu') || lowerDetail.contains('libx264')
                  ? 'CPU fallback'
                  : null));

    final elapsedSec = _workChipWatch.elapsed.inSeconds;
    final elapsedStr =
        '${elapsedSec ~/ 60}:${(elapsedSec % 60).toString().padLeft(2, '0')}';
    final eta = (res['eta_s'] as num?)?.toInt();
    final serverStalled = res['stalled'] == true || serverPhase == 'stalled';

    setState(() {
      _workChipQueuePos = qPos;
      _workChipWaitReason = waitHint;
      _workChipEtaSeconds = eta;
      if (serverPct != null) {
        if (_lastServerWorkPct == null ||
            serverPct > _lastServerWorkPct! + 0.1) {
          _lastServerWorkPct = serverPct;
          _lastWorkAdvanceSec = elapsedSec;
        }
        _workChipPercent = serverPct.clamp(0, 99);
        final stalled =
            serverStalled || (elapsedSec - _lastWorkAdvanceSec >= 15);
        _workChipStalled = stalled;
        final baseDetail = serverDetail.trim().isNotEmpty
            ? serverDetail
            : (serverPhase ?? 'Bake berjalan');
        _workChipDetail = stalled
            ? '$baseDetail · lambat/menunggu ($elapsedStr)'
            : '$baseDetail · $elapsedStr';
      } else {
        _workChipStalled = serverStalled;
      }
    });
  }

  Future<void> _cancelActiveBake() async {
    final clipId = _currentClip?.id ?? _motionPreviewClipId;
    if (clipId == null) return;
    _workChipPoll?.cancel();
    _wsWorkSub?.cancel();
    _wsWorkSub = null;
    await cancelMotionPreview(ref, clipId);
    ref
        .read(activeBakeTaskProvider.notifier)
        .finish(
          success: false,
          cancelled: true,
          detail: 'Dibatalkan oleh pengguna',
        );
    if (!mounted) return;
    setState(() {
      _workChipPhase = FloatingProgressPhase.error;
      _workChipDetail = 'Bake dibatalkan — edit Live tetap aktif';
      _workChipWaitReason = null;
      _workChipQueuePos = null;
    });
    _workChipHide?.cancel();
    _workChipHide = Timer(const Duration(seconds: 2), () {
      if (!mounted) return;
      _dismissWorkChip();
    });
  }

  void _beginWorkChip(
    String title, {
    String? detail,
    double? percent,

    /// true hanya untuk bake FFmpeg (WS push + fallback HTTP poll 450ms).
    bool pollServer = true,
  }) {
    _workChipHide?.cancel();
    _workChipPoll?.cancel();
    _wsWorkSub?.cancel();
    _wsWorkSub = null;
    _lastWorkWsSeq = 0;
    _workChipQueuePos = null;
    _workChipWaitReason = null;
    _workChipEtaSeconds = null;
    _workChipStalled = false;
    _lastServerWorkPct = null;
    _lastWorkAdvanceSec = 0;
    _workChipWatch
      ..reset()
      ..start();
    final clipId = _currentClip?.id ?? _motionPreviewClipId;
    if (pollServer && clipId != null) {
      ref
          .read(activeBakeTaskProvider.notifier)
          .start(taskKey: clipId, clipId: clipId, title: title, detail: detail);
      _subscribeWorkWs(clipId);
    }
    if (!mounted) return;
    setState(() {
      _workChipTitle = title;
      _workChipDetail = detail;
      _workChipPercent = percent;
      _workChipPhase = FloatingProgressPhase.running;
    });
    if (!pollServer) return;
    _workChipPoll = Timer.periodic(const Duration(milliseconds: 1200), (_) {
      unawaited(_pollWorkChip());
    });
  }

  Future<void> _pollWorkChip() async {
    if (!mounted || _workChipTitle == null) return;
    if (_workChipPhase != FloatingProgressPhase.running) return;
    // Hanya poll server saat bake FFmpeg benar-benar jalan (bukan tiap edit).
    final baking = _isMotionPreviewRendering || _motionRefreshing;
    final clipId = _currentClip?.id ?? _motionPreviewClipId;
    double? serverPct;
    String? serverDetail;
    String? serverPhase;
    int? serverEta;
    bool serverStalled = false;
    if (baking && clipId != null) {
      final res = await fetchMotionProgress(ref, clipId);
      if (res != null && res['done'] != true) {
        final seq = (res['event_sequence'] as num?)?.toInt() ?? 0;
        if (seq > 0 && _lastWorkWsSeq > 0 && seq < _lastWorkWsSeq) {
          return;
        }
        if (seq > _lastWorkWsSeq) _lastWorkWsSeq = seq;
        ref
            .read(activeBakeTaskProvider.notifier)
            .applyProgressPayload(
              clipId,
              res,
              eventSequence: seq > 0 ? seq : null,
            );
        final stage = res['stage'] as String?;
        // Abaikan 'idle' — jangan tampilkan persentase palsu sebelum FFmpeg melapor.
        if (stage != null && stage != 'idle') {
          serverPct = (res['percent'] as num?)?.toDouble();
          serverPhase = res['phase'] as String?;
          serverDetail = res['detail'] as String? ?? stage;
          serverEta = (res['eta_s'] as num?)?.toInt();
          serverStalled = res['stalled'] == true || serverPhase == 'stalled';
        }
      }
    }
    if (!mounted) return;
    final elapsedSec = _workChipWatch.elapsed.inSeconds;
    final elapsedStr =
        '${elapsedSec ~/ 60}:${(elapsedSec % 60).toString().padLeft(2, '0')}';
    setState(() {
      _workChipEtaSeconds = serverEta ?? _workChipEtaSeconds;
      if (serverPct != null) {
        if (_lastServerWorkPct == null ||
            serverPct > _lastServerWorkPct! + 0.1) {
          _lastServerWorkPct = serverPct;
          _lastWorkAdvanceSec = elapsedSec;
        }
        _workChipPercent = serverPct.clamp(0, 99);
        final stalled =
            serverStalled || (elapsedSec - _lastWorkAdvanceSec >= 15);
        _workChipStalled = stalled;
        final baseDetail =
            (serverDetail != null && serverDetail.trim().isNotEmpty)
            ? serverDetail
            : (serverPhase ?? 'Bake berjalan');
        _workChipDetail = stalled
            ? '$baseDetail · lambat/menunggu ($elapsedStr)'
            : '$baseDetail · $elapsedStr';
      } else {
        // Tanpa telemetri terukur, biarkan indeterminate (null) — jangan buat kurva palsu.
        _workChipPercent = null;
        _workChipStalled = serverStalled;
        _workChipDetail = baking
            ? 'Menyiapkan / menunggu FFmpeg… · $elapsedStr'
            : 'Menyimpan perubahan… · $elapsedStr';
      }
    });
  }

  void _endWorkChip({
    bool success = true,
    String? detail,
    bool cancelled = false,
    String? rawError,
  }) {
    _workChipPoll?.cancel();
    _workChipPoll = null;
    _wsWorkSub?.cancel();
    _wsWorkSub = null;
    ref
        .read(activeBakeTaskProvider.notifier)
        .finish(
          success: success,
          cancelled: cancelled,
          detail: detail,
          technicalError: rawError,
        );
    if (!mounted || _workChipTitle == null) return;
    setState(() {
      _workChipPhase = success
          ? FloatingProgressPhase.success
          : FloatingProgressPhase.error;
      _workChipPercent = success ? 100 : (_workChipPercent ?? 0);
      _workChipWaitReason = null;
      _workChipQueuePos = null;
      _workChipDetail =
          detail ??
          (success ? 'Berhasil diterapkan ke preview' : 'Gagal — coba lagi');
    });
    _workChipHide?.cancel();
    _workChipHide = Timer(const Duration(seconds: 2), () {
      if (!mounted) return;
      setState(() {
        _workChipTitle = null;
        _workChipDetail = null;
        _workChipPercent = null;
        _workChipWaitReason = null;
        _workChipQueuePos = null;
        _workChipPhase = FloatingProgressPhase.running;
      });
    });
  }

  void _dismissWorkChip() {
    _workChipPoll?.cancel();
    _workChipHide?.cancel();
    _wsWorkSub?.cancel();
    _wsWorkSub = null;
    ref.read(activeBakeTaskProvider.notifier).clear();
    if (!mounted) return;
    setState(() {
      _workChipTitle = null;
      _workChipDetail = null;
      _workChipPercent = null;
      _workChipWaitReason = null;
      _workChipQueuePos = null;
      _workChipPhase = FloatingProgressPhase.running;
    });
  }

  /// [render] false: hanya pakai preview yang sudah ada (instan); bila sudah basi tetap
  /// ditampilkan lalu diperbarui otomatis di latar.
  /// [render] true: simpan pengaturan editor dulu, lalu render bila preview tidak cocok lagi.
  /// [background] true: preview lama tetap diputar selama render (otomatis bila sudah ada preview).
  /// Returns `true` bila server membatalkan render (bukan gagal FFmpeg).
  Future<bool> _loadMotionPreview(
    Clip clip, {
    bool render = false,
    bool background = false,

    /// Angle/range/zoom: edit_spec sudah disimpan; lewati update caption + invalidate provider.
    bool skipHeavyApply = false,
  }) async {
    final reqId = ++_motionPreviewReqId;
    background =
        background ||
        (render &&
            _motionPreviewUrl != null &&
            _motionPreviewClipId == clip.id);
    if (background) {
      if (_motionRefreshing) {
        _motionRefreshQueued = true;
        return false;
      }
      setState(() => _motionRefreshing = true);
    } else {
      setState(() {
        _motionPreviewError = null;
        _isMotionPreviewLoading = true;
        _isMotionPreviewRendering = render;
      });
    }
    if (render) {
      _beginWorkChip(
        background
            ? 'Auto-Bake Preview'
            : (skipHeavyApply ? 'Update Bake' : 'Bake Preview'),
        detail: background
            ? 'Menyiapkan FFmpeg — edit Live tetap jalan…'
            : (skipHeavyApply
                  ? 'Menyiapkan Angle / layout → FFmpeg…'
                  : 'Menyiapkan Watermark, footage, teks → FFmpeg…'),
        percent: null,
        pollServer: true,
      );
    }
    _motionPreviewClipId = clip.id;
    try {
      if (render) {
        // Pastikan antrean autosave terkirim sebelum FFmpeg membaca DB.
        if (!skipHeavyApply) {
          await _handleApplySettings(showToast: false, refreshMotion: false);
        } else {
          final editWithoutCaptions = Map<String, dynamic>.from(
            clip.editSpec ?? {},
          )..remove('captions');
          _editCtl.enqueue(
            clip.id,
            {'edit_spec': editWithoutCaptions},
            invalidate: false,
            debounceMs: 0,
          );
        }
        await _editCtl.flushNow();
        if (!mounted ||
            reqId != _motionPreviewReqId ||
            _motionPreviewClipId != clip.id) {
          return false;
        }
      }
      final urls = await fetchMotionPreview(
        ref,
        clip.id,
        cachedOnly: !render,
        force: render && !skipHeavyApply,
      );
      if (!mounted) return urls.cancelled;
      if (reqId != _motionPreviewReqId || _motionPreviewClipId != clip.id) {
        return urls.cancelled;
      }
      if (render) ref.invalidate(motionTextLayoutProvider(clip.id));

      // Cancel karena edit baru ≠ gagal bake. Pertahankan preview valid terakhir saat gagal.
      final failed = render && urls.preview == null && !urls.cancelled;
      setState(() {
        final base = urls.base;
        final baseUrl = base == null ? null : '$_mediaHost$base';
        if (baseUrl != null || !failed) {
          // Paksa reload video dasar bila path sama tetapi file diganti (mtime Windows).
          if (render && baseUrl != null) {
            _motionPreviewGen++;
            _motionBaseUrl =
                '$baseUrl${baseUrl.contains('?') ? '&' : '?'}g=$_motionPreviewGen';
          } else {
            _motionBaseUrl = baseUrl;
          }
        }
        final path = urls.preview;
        if (path != null) {
          // path dari API sudah punya ?v=; tambah g= untuk paksa reload player (web+desktop).
          final url = '$_mediaHost$path';
          if (render) {
            _motionPreviewGen++;
            _motionPreviewUrl =
                '$url${url.contains('?') ? '&' : '?'}g=$_motionPreviewGen';
          } else {
            final bare = url.replaceAll(RegExp(r'[&?]g=\d+'), '');
            final cur = _motionPreviewUrl?.replaceAll(RegExp(r'[&?]g=\d+'), '');
            if (bare != cur) {
              _motionPreviewGen++;
              _motionPreviewUrl =
                  '$bare${bare.contains('?') ? '&' : '?'}g=$_motionPreviewGen';
            }
          }
          _motionPreviewStale = urls.stale;
        } else if (failed && !background) {
          _motionPreviewError = 'Render preview motion gagal. Coba lagi.';
        }
        _isMotionPreviewLoading = false;
        _isMotionPreviewRendering = false;
        _motionRefreshing = false;
        // Render ini sudah memuat angle terbaru bila tidak ada perubahan baru yang menunggu.
        if (render &&
            !failed &&
            !_motionRefreshQueued &&
            !(_angleSave?.isActive ?? false) &&
            !(_motionRefreshTimer?.isActive ?? false)) {
          _angleDirty = false;
        }
        // Watermark/close: setelah bake sukses, tampilkan pane Preview Motion.
        if (render &&
            !failed &&
            _showBakeAfterNextRefresh &&
            !_motionRefreshQueued) {
          _showBakeAfterNextRefresh = false;
          _previewBakeMode = true;
          _motionPreviewStale = false;
        } else if (failed) {
          _showBakeAfterNextRefresh = false;
        }
      });
      if (render) {
        _endWorkChip(
          success: !failed && !urls.cancelled,
          cancelled: urls.cancelled,
          detail: urls.cancelled
              ? 'Bake dibatalkan'
              : (failed
                    ? 'Bake Preview Motion gagal'
                    : (urls.stale
                          ? 'Preview diperbarui (masih menyesuaikan cache)'
                          : 'Preview Motion siap')),
          rawError: failed
              ? 'Preview render mengembalikan status gagal.'
              : null,
        );
      }
      if (failed && mounted && !urls.cancelled) {
        final report = TaskFailureReport.fromError(
          whatFailed: 'Gagal memperbarui Preview Motion',
          clipLabel: clip.title ?? clip.id,
          stage: 'preview_bake',
          rawError: background
              ? 'Render preview motion gagal pada background bake.'
              : 'Render preview motion gagal pada foreground bake.',
          previousPreviewSafe: _motionPreviewUrl != null,
        );
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text(
              _motionPreviewUrl != null
                  ? 'Gagal memperbarui Preview Motion; preview sebelumnya tetap aman.'
                  : 'Gagal merender Preview Motion. Klik Rincian untuk solusi.',
            ),
            backgroundColor: CfColors.error,
            action: SnackBarAction(
              label: 'Rincian',
              textColor: Colors.white,
              onPressed: () {
                if (!mounted) return;
                showTaskFailureDialog(
                  context,
                  report: report,
                  onRetry: () => _loadMotionPreview(
                    clip,
                    render: true,
                    background: background,
                  ),
                  onUseCpuFallback: () async {
                    await setPerformanceProfile(ref, 'low');
                  },
                );
              },
            ),
          ),
        );
      }
      if (urls.cancelled) {
        // Bake dibatalkan — tetap stale; idle timer akan mencoba lagi.
        if (mounted && !_motionPreviewStale) {
          setState(() => _motionPreviewStale = true);
        }
      }
      if (background && _motionRefreshQueued) {
        // Edit baru saat idle-bake: batalkan hasil lama, arm ulang setelah idle.
        _motionRefreshQueued = false;
        _markBakeStale();
      } else if (!render && urls.stale) {
        _markBakeStale();
      }
      if (mounted) _syncLiveProxyVolume();
      return urls.cancelled;
    } catch (e, st) {
      debugPrint('Error in _loadMotionPreview(${clip.id}): $e\n$st');
      if (mounted && reqId == _motionPreviewReqId) {
        setState(() {
          if (render && !background) {
            _motionPreviewError = 'Gagal memuat Preview Motion: $e';
          }
        });
        if (render) {
          _endWorkChip(success: false, detail: 'Bake Preview Motion gagal');
        }
      }
      return false;
    } finally {
      // Pastikan flag render/loading selalu dilepas bahkan bila dibatalkan atau exception.
      if (mounted && reqId == _motionPreviewReqId) {
        if (_isMotionPreviewLoading ||
            _isMotionPreviewRendering ||
            _motionRefreshing) {
          setState(() {
            _isMotionPreviewLoading = false;
            _isMotionPreviewRendering = false;
            _motionRefreshing = false;
          });
        }
      } else {
        _isMotionPreviewLoading = false;
        _isMotionPreviewRendering = false;
        _motionRefreshing = false;
      }
    }
  }

  Future<void> _generateTextFromSpokenWords(Clip? clip) async {
    if (clip == null) return;
    setState(() => _isGeneratingText = true);
    try {
      final res = await generateClipText(ref, clip.id);
      if (res != null) {
        final newHook =
            res['hook_headline'] as String? ?? res['title'] as String? ?? '';
        setState(() {
          _headlineController.text = newHook;
          _isHeadlineDirty = true;
        });
        if (mounted) {
          ScaffoldMessenger.of(context).showSnackBar(
            SnackBar(
              content: Row(
                children: [
                  const Icon(
                    LucideIcons.sparkles,
                    color: CfColors.selection,
                    size: 18,
                  ),
                  const SizedBox(width: 8),
                  Expanded(
                    child: Text('Teks AI dibuat dari ucapan: "$newHook"'),
                  ),
                ],
              ),
              backgroundColor: CfColors.surfaceHigh,
              duration: const Duration(seconds: 4),
            ),
          );
        }
      }
    } finally {
      if (mounted) setState(() => _isGeneratingText = false);
    }
  }

  Future<void> _setupVideoForClip(Clip clip, {bool forceReload = false}) async {
    final baseUrl = ref.read(dioProvider).options.baseUrl;
    final mediaHost = baseUrl.replaceAll(RegExp(r'/api/v1/?$'), '');
    // Web: cache-bust proxy agar browser tidak menahan frame/audio lama.
    final bust = kIsWeb
        ? '?v=${clip.id.hashCode.abs()}_${clip.motionSchemaVersion ?? 0}'
        : '';
    final previewUrl =
        '$mediaHost/workspace/proxies/${clip.sourceId}_preview.mp4$bust';
    if (!forceReload &&
        _loadedSourceId == clip.sourceId &&
        _videoController != null &&
        _videoController!.value.isInitialized) {
      _loadedClipId = clip.id;
      _loadedStartMs = clip.startMs;
      _loadedEndMs = clip.endMs;
      final pos = _videoController!.value.position.inMilliseconds;
      if (pos < clip.startMs || pos >= clip.endMs) {
        _videoController!.seekTo(Duration(milliseconds: clip.startMs));
      }
      return;
    }

    final gen = ++_videoSetupGen;
    _loadedVideoUrl = previewUrl;
    _loadedClipId = clip.id;
    _loadedSourceId = clip.sourceId;
    _loadedStartMs = clip.startMs;
    _loadedEndMs = clip.endMs;

    final old = _videoController;
    _videoController = null;
    old?.removeListener(_onVideoTick);
    if (old != null) {
      try {
        if (old.value.isInitialized && old.value.isPlaying) {
          await old.pause();
        }
        await old.dispose();
      } catch (_) {}
    }
    if (!mounted || gen != _videoSetupGen) return;

    setState(() {
      _isPlayerLoading = true;
      _hasPlayerError = false;
      _isPlaying = false;
    });

    final mixOpts = VideoPlayerOptions(mixWithOthers: true);
    final attempts = <({String label, File? file, String? url})>[];
    if (!kIsWeb) {
      for (final path in [
        'workspace/proxies/${clip.sourceId}_preview.mp4',
        '../workspace/proxies/${clip.sourceId}_preview.mp4',
      ]) {
        attempts.add((label: 'local-proxy', file: File(path), url: null));
      }
    }
    attempts.add((label: 'proxy', file: null, url: previewUrl));

    // Fallback ke potongan klip hasil pack import (`workspace/clip_cuts/{clip.id}.mp4`).
    if (!kIsWeb) {
      for (final cutPath in [
        'workspace/clip_cuts/${clip.id}.mp4',
        '../workspace/clip_cuts/${clip.id}.mp4',
      ]) {
        attempts.add((label: 'local-cut', file: File(cutPath), url: null));
      }
    }
    attempts.add((
      label: 'clip-cut',
      file: null,
      url: '$mediaHost/workspace/clip_cuts/${clip.id}.mp4$bust',
    ));

    // Fallback ke file sumber di downloads/ jika proxy belum tersedia.
    final sources = ref.read(sourcesProvider).value ?? const <cf_src.Source>[];
    cf_src.Source? src;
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
        ));
      }
      final norm = src.filePath.replaceAll('\\', '/');
      final idx = norm.toLowerCase().indexOf('/workspace/');
      final rel = norm.replaceFirst(RegExp(r'^\./'), '');
      final srcUrl = idx >= 0
          ? '$mediaHost${norm.substring(idx)}'
          : (rel.startsWith('workspace/') ? '$mediaHost/$rel' : null);
      if (srcUrl != null) {
        attempts.add((label: 'source', file: null, url: '$srcUrl$bust'));
      }
    }

    VideoPlayerController? controller;
    for (final attempt in attempts) {
      if (!mounted || gen != _videoSetupGen) return;
      final file = attempt.file;
      if (file != null && !file.existsSync()) continue;
      final candidate = file != null
          ? VideoPlayerController.file(file, videoPlayerOptions: mixOpts)
          : VideoPlayerController.networkUrl(
              Uri.parse(attempt.url!),
              videoPlayerOptions: mixOpts,
            );
      try {
        await candidate.initialize();
        if (!mounted || gen != _videoSetupGen) {
          try {
            await candidate.dispose();
          } catch (_) {}
          return;
        }
        controller = candidate;
        break;
      } catch (e) {
        if (candidate.value.isInitialized) {
          try {
            await candidate.dispose();
          } catch (_) {}
        } else {
          unawaited(candidate.dispose().catchError((_) {}));
        }
        debugPrint('Editor live preview skip ${attempt.label}: $e');
      }
    }

    if (!mounted || gen != _videoSetupGen) return;
    if (controller == null) {
      setState(() {
        _isPlayerLoading = false;
        _hasPlayerError = true;
      });
      return;
    }

    _videoController = controller;
    controller.addListener(_onVideoTick);
    await controller.seekTo(Duration(milliseconds: clip.startMs));
    if (!mounted || gen != _videoSetupGen) return;
    setState(() {
      _isPlayerLoading = false;
      _hasPlayerError = false;
    });
    _playbackMs.value = clip.startMs;
  }

  /// Saat Preview Motion (bake) aktif, audio dari file bake — jangan mix SFX proxy.
  bool get _previewCarriesAudio =>
      _previewBakeMode && _motionPreviewUrl != null;

  void _syncLiveProxyVolume() {
    final c = _videoController;
    if (c == null || !c.value.isInitialized) return;
    final vol = _volumeLevel.clamp(0.0, 1.0);
    if ((c.value.volume - vol).abs() > 0.001) {
      c.setVolume(vol);
    }
  }

  void _onVideoTick() {
    final controller = _videoController;
    final clip = _currentClip;
    if (controller == null || clip == null || !mounted) return;

    final isPlaying = controller.value.isPlaying;
    if (isPlaying != _isPlaying) {
      setState(() => _isPlaying = isPlaying);
      if (!isPlaying) _liveSfx.resetPass();
      _syncLiveProxyVolume();
    }

    final posMs = controller.value.position.inMilliseconds;
    if ((posMs - _playbackMs.value).abs() >= 15) {
      _playbackMs.value = posMs;
    }

    // Jangan ever mix SFX eksternal saat Preview membawa audio (hindari chase).
    if (_previewCarriesAudio) {
      _syncLiveProxyVolume();
      if (_liveSfx.hasActive) _liveSfx.resetPass();
    } else {
      final muted = _volumeLevel <= 0.001;
      _liveSfx.tick(
        posMs,
        _LiveSfxMixer.cuesFromEditSpec(clip.editSpec),
        playing: isPlaying && !muted,
      );
    }

    if (controller.value.isPlaying && posMs >= clip.endMs) {
      controller.seekTo(Duration(milliseconds: clip.startMs));
      _liveSfx.resetPass();
    }
  }

  void _togglePlayPause() {
    // Mode Bake: proxy tidak di-mount; playhead dikontrol lewat followPlaying.
    if (_previewBakeMode && _isMotionMode(_currentClip)) {
      final clip = _currentClip!;
      var ms = _playbackMs.value;
      if (ms < clip.startMs || ms >= clip.endMs) {
        ms = clip.startMs;
        _playbackMs.value = ms;
      }
      setState(() => _isPlaying = !_isPlaying);
      return;
    }

    final controller = _videoController;
    if (controller == null || !controller.value.isInitialized) return;

    final clip = _currentClip;
    if (clip != null) {
      final posMs = controller.value.position.inMilliseconds;
      if (posMs < clip.startMs || posMs >= clip.endMs) {
        controller.seekTo(Duration(milliseconds: clip.startMs));
        _liveSfx.resetPass();
      }
    }

    if (controller.value.isPlaying) {
      controller.pause();
      _liveSfx.resetPass();
      setState(() => _isPlaying = false);
    } else {
      controller.play();
      setState(() => _isPlaying = true);
    }
  }

  void _replayClip() {
    final controller = _videoController;
    final clip = _currentClip;
    if (controller == null || clip == null) return;
    _liveSfx.resetPass();
    controller.seekTo(Duration(milliseconds: clip.startMs));
    controller.play();
    setState(() => _isPlaying = true);
  }

  /// Simpan semua perubahan ke backend dan invalidate provider agar ReviewScreen langsung sinkron
  Future<bool> _handleApplySettings({
    bool showToast = true,

    /// Default false: simpan tidak memicu FFmpeg. Bake hanya lewat tombol Motion.
    bool refreshMotion = false,
  }) async {
    if (refreshMotion) {
      _markBakeStale();
      _preferLiveForGamingEdit();
    }
    final synced = _liveSyncedClip;
    if (synced != null) {
      // Kosongkan antrean dulu (zoom/media/letterbox) agar edit_rev tidak basi.
      final drained = await _editCtl.flushNow();
      if (!drained) {
        if (mounted && showToast) {
          ScaffoldMessenger.of(context).showSnackBar(
            const SnackBar(
              backgroundColor: CfColors.error,
              content: Text('Gagal menyinkronkan perubahan tertunda ke backend.'),
            ),
          );
        }
        return false;
      }

      // Jangan kirim `captions` lewat PUT /clips (JSONB || menimpa seluruh objek
      // dan bisa menghapus overrides kata). Gaya caption → endpoint /edit.
      // Jangan bundel motion_spec di sini: path khusus (teks/lock/format) yang
      // menulis motion; bundel → 409 tanpa retry saat edit_rev race (Simpan gagal).
      final editWithoutCaptions = Map<String, dynamic>.from(
        synced.editSpec ?? {},
      )..remove('captions');
      final ok = await _editCtl.enqueueAndFlush(synced.id, {
        'hook_headline': _headlineController.text,
        'edit_spec': editWithoutCaptions,
      }, invalidate: false);
      if (!ok) {
        // Rollback sudah di onFlushFailed; jangan lanjut caption PUT.
        return false;
      }

      _currentClip = synced;

      final capData = ref.read(clipCaptionsProvider(synced.id)).value ??
          await ref.read(clipCaptionsProvider(synced.id).future);
      final latestOverrides =
          capData?.editSpec.overrides ?? const <CaptionOverride>[];
      final spec = CaptionEditSpec(
        preset: _captionPreset,
        activeWordColor: _captionActiveColor,
        positionY: _captionPositionY,
        uppercase: _captionUppercase,
        animation: _captionAnimation,
        wordsPerPage: 3,
        overrides: latestOverrides,
      );
      final cap = await updateClipCaptionSettings(ref, synced.id, spec);
      if (!cap.ok) {
        ref.invalidate(clipCaptionsProvider(synced.id));
        if (mounted) {
          ScaffoldMessenger.of(context).showSnackBar(
            const SnackBar(
              backgroundColor: CfColors.error,
              content: Text(
                'Gagal menyimpan pengaturan caption ke backend. Coba simpan ulang.',
              ),
              duration: Duration(seconds: 4),
            ),
          );
        }
        return false;
      }
      _adoptEditRev(synced.id, cap.editRev);

      // Update live preview provider & invalidate daftar klip agar ReviewScreen langsung sinkron
      ref.read(activeCaptionPreviewProvider.notifier).setSpec(synced.id, spec);
      ref.invalidate(clipsProvider(ref.read(activeSourceIdProvider)));
      ref.invalidate(allClipsProvider);
      ref.invalidate(clipCaptionsProvider(synced.id));
    }

    if (!mounted || !showToast) return true;
    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(
        content: Row(
          children: [
            const Icon(
              LucideIcons.checkCircle2,
              color: CfColors.brand,
              size: 18,
            ),
            const SizedBox(width: 8),
            Expanded(
              child: Text(
                'Pengaturan ${_getTabName(_activeTabIndex)} tersimpan & disinkronkan ke Review!',
              ),
            ),
          ],
        ),
        backgroundColor: CfColors.surfaceHigh,
        duration: const Duration(seconds: 2),
      ),
    );
    return true;
  }

  Future<void> _handleTimelineTrim(Clip clip, int startMs, int endMs) async {
    if (endMs <= startMs || endMs - startMs < 1000) return;
    if (_isTrimming) {
      _queuedTrim = (
        clip: _currentClip ?? clip,
        startMs: startMs,
        endMs: endMs,
      );
      return;
    }
    final reqSeq = (_trimSeqByClip[clip.id] ?? 0) + 1;
    _trimSeqByClip[clip.id] = reqSeq;
    setState(() => _isTrimming = true);
    var queuedDispatched = false;
    try {
      await _editCtl.flushNow();
      final trim = await trimClipBoundaries(
        ref,
        clip.id,
        startMs: startMs,
        endMs: endMs,
      );
      if (!mounted) return;
      if ((_trimSeqByClip[clip.id] ?? 0) != reqSeq) {
        return;
      }
      if (trim.ok) {
        _adoptEditRev(clip.id, trim.editRev, motionRev: trim.motionRev);
        final shiftedMotion = _shiftMotionBeatsForTrim(
          clip.motionSpec,
          clip.startMs,
          startMs,
          endMs,
        );
        final updatedClip = clip.copyWith(
          startMs: startMs,
          endMs: endMs,
          durationMs: endMs - startMs,
          motionSpec: shiftedMotion,
          editRev: trim.editRev ?? clip.editRev,
          motionRev: trim.motionRev ?? clip.motionRev,
        );
        setState(() {
          _pendingTrimStartMs = startMs;
          _pendingTrimEndMs = endMs;
          _currentClip = updatedClip;
          if (_previewBakeMode) {
            _previewBakeMode = false;
          }
        });
        _syncLiveProxyVolume();
        _playbackMs.value = startMs;
        ref.invalidate(clipsProvider(ref.read(activeSourceIdProvider)));
        ref.invalidate(allClipsProvider);
        ref.invalidate(motionTextLayoutProvider(clip.id));
        ref.invalidate(clipCaptionsProvider(clip.id));
        _setupVideoForClip(updatedClip);
        if (updatedClip.hasMotionPlan || _motionPreviewUrl != null) {
          _markBakeStale();
        }
      } else {
        ScaffoldMessenger.of(context).showSnackBar(
          const SnackBar(
            backgroundColor: CfColors.error,
            content: Text(
              'Gagal menyimpan batas trim ke backend. Batas sebelumnya dipertahankan.',
            ),
            duration: Duration(seconds: 4),
          ),
        );
      }
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            backgroundColor: CfColors.error,
            content: Text('Gagal memotong batas klip: $e'),
            duration: const Duration(seconds: 4),
          ),
        );
      }
    } finally {
      if (mounted) setState(() => _isTrimming = false);
      final next = _queuedTrim;
      if (mounted && next != null) {
        _queuedTrim = null;
        queuedDispatched = true;
        unawaited(_handleTimelineTrim(next.clip, next.startMs, next.endMs));
      } else if (!queuedDispatched) {
        _queuedTrim = null;
      }
    }
  }

  Future<void> _handleExport() async {
    if (_isExportOpening) return;
    final previewClip = _liveSyncedClip ?? _currentClip;
    if (previewClip == null) return;
    setState(() => _isExportOpening = true);
    try {
      final effects = TimelineEffect.fromEditSpec(previewClip.editSpec);
      final variants = await showExportChoiceDialog(
        context,
        clip: previewClip,
        preferred: _isMotionMode(previewClip)
            ? ExportVariant.motion
            : ExportVariant.plain,
        resolution: _exportResolution,
        onResolutionChanged: (val) {
          if (mounted) setState(() => _exportResolution = val);
        },
        summary: [
          ('Rasio Aspek', _selectedAspectRatio),
          ('Format Kanvas', _selectedCropMode.toUpperCase()),
          ('Template Hook', _hookTemplateDisplayName(_hookTemplate)),
          (
            'Gaya Captions',
            _showCaptions ? _presetDisplayName(_captionPreset) : 'Mati',
          ),
          (
            'Efek Timeline',
            effects.isEmpty ? 'Tidak ada' : '${effects.length} segmen',
          ),
        ],
      );
      if (variants.isEmpty || !mounted) return;
      // Persist dulu (timeline WM ikut UI), lalu export pakai clip yang sudah tersinkron.
      final saved = await _handleApplySettings(
        showToast: false,
        refreshMotion: false,
      );
      if (!saved || !mounted) {
        if (mounted) {
          ScaffoldMessenger.of(context).showSnackBar(
            const SnackBar(
              backgroundColor: CfColors.error,
              content: Text(
                'Export dibatalkan karena gagal menyimpan perubahan ke backend.',
              ),
              duration: Duration(seconds: 4),
            ),
          );
        }
        return;
      }
      final clip = _liveSyncedClip ?? _currentClip ?? previewClip;
      await runExportJobs(context, clip: clip, variants: variants);
    } finally {
      if (mounted) setState(() => _isExportOpening = false);
    }
  }

  String _getTabName(int index) {
    switch (index) {
      case 0:
        return 'Format';
      case 1:
        return 'Audio';
      case 2:
        return 'Text';
      case 3:
        return 'Effects';
      case 4:
        return 'Overlay';
      case 5:
        return 'Captions';
      case 6:
        return 'Media';
      case _angleTab:
        return 'Angle';
      case _rangeTab:
        return 'Range';
      default:
        return 'Editor';
    }
  }

  @override
  Widget build(BuildContext context) {
    final activeId = ref.watch(activeSourceIdProvider);
    final clipsAsync = ref.watch(clipsProvider(activeId));
    final clips = clipsAsync.value ?? [];
    final resetTicks = ref.watch(clipResetTicksProvider);

    // Word override / typo / gaming / caption dari provider → sync edit_rev.
    ref.listen<ClipServerRevTick?>(clipServerRevProvider, (prev, next) {
      if (next == null) return;
      if (prev?.seq == next.seq) return;
      _adoptEditRev(next.clipId, next.editRev, motionRev: next.motionRev);
    });

    Clip? activeClip = _currentClip;
    if (activeClip == null) {
      final wanted = widget.clipId ?? ref.read(selectedClipIdProvider);
      if (wanted != null) {
        activeClip = clips.where((c) => c.id == wanted).firstOrNull;
      }
      activeClip ??= clips.firstOrNull;
      if (activeClip != null && _currentClip == null) {
        _currentClip = activeClip;
        _seedEditConfirmed(activeClip);
        _headlineController.text =
            activeClip.hookHeadline ?? activeClip.title ?? 'Klip Keren';
        _initEditSettingsFromClip(activeClip);
        _initCaptionsFromClip(activeClip);
      }
    } else if (!activeClip.hasMotionPlan) {
      final fresh = clips.where((c) => c.id == activeClip!.id).firstOrNull;
      if (fresh != null && fresh.hasMotionPlan) {
        final synced = activeClip.copyWith(
          motionSpec: fresh.motionSpec,
          motionRev: fresh.motionRev,
        );
        _currentClip = synced;
        activeClip = synced;
        _initEditSettingsFromClip(synced);
      }
    }

    // Reset dari Review (atau layar lain): clear state lokal Editor agar media/motion hilang.
    final resetId = activeClip?.id ?? _currentClip?.id ?? widget.clipId;
    if (resetId != null) {
      final tick = resetTicks[resetId] ?? 0;
      if (tick > _appliedResetTick) {
        _appliedResetTick = tick;
        final fresh =
            clips.where((c) => c.id == resetId).firstOrNull ??
            (_currentClip ?? activeClip)?.clearedToOriginal();
        if (fresh != null) {
          final cleared = fresh.clearedToOriginal();
          WidgetsBinding.instance.addPostFrameCallback((_) {
            if (mounted) _applyLocalClipReset(cleared);
          });
          activeClip = cleared;
        }
      }
    }

    if (activeClip != null &&
        _loadedVideoUrl == null &&
        !_isPlayerLoading &&
        !_hasPlayerError) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) _setupVideoForClip(activeClip!);
      });
    }

    if (activeClip != null &&
        activeClip.hasMotionPlan &&
        _motionPreviewClipId != activeClip.id) {
      final clip = activeClip;
      _motionPreviewClipId = clip.id;
      _motionPreviewUrl = null;
      _motionBaseUrl = null;
      _motionPreviewError = null;
      _motionPreviewStale = true;
      _angleDirty = false;
      _seededGridForClipId = null;
      _letterboxRulesForClipId = null;
      _previewBakeMode = false;
      _editUndo.clear();
      WidgetsBinding.instance.addPostFrameCallback((_) async {
        if (!mounted) return;
        // Letterbox (Blur/White/Black/Square) hanya jika user/edit_spec memilih —
        // jangan auto-apply Blur BG saat buka Motion.
        final c = _currentClip ?? clip;
        if (_isLetterboxFormat) {
          _ensureLetterboxMotionRules(c);
        }
        _ensureTemplateGridAngles(c);
        // Prefetch cache bake (sama Preview Motion di Review) — tetap di Live
        // agar kamera/layer/media bisa diedit; chip Motion = cek bake final.
        await _loadMotionPreview(
          _currentClip ?? c,
          render: false,
          background: true,
        );
      });
    }

    // Koreksi transkrip → Live ikut provider; bake ulang Preview Motion (teks ASS + lockup).
    final listenClip = activeClip ?? _currentClip;
    if (listenClip != null && listenClip.hasMotionPlan) {
      ref.listen<Map<String, int>>(captionOverrideRevProvider, (prev, next) {
        final beforeTick = prev?[listenClip.id] ?? 0;
        final afterTick = next[listenClip.id] ?? 0;
        if (afterTick <= beforeTick) return;
        ref.invalidate(motionTextLayoutProvider(listenClip.id));
        _markBakeStale();
      });
      ref.listen<
        AsyncValue<ClipCaptionsData?>
      >(clipCaptionsProvider(listenClip.id), (prev, next) {
        if (next.isLoading) return;
        final after = next.value?.editSpec.overrides;
        if (after == null) return;
        final before = prev?.value?.editSpec.overrides;
        String sig(List<CaptionOverride> o) =>
            jsonEncode(o.map((e) => e.toJson()).toList());
        // Cold start: simpan sig, jangan bake.
        if (before == null && prev == null) return;
        if (before != null && sig(before) == sig(after)) return;
        // Sinkronkan override ke _currentClip agar bake berikutnya tidak menimpa.
        final c = _currentClip;
        if (c != null && c.id == listenClip.id) {
          final caps = Map<String, dynamic>.from(
            (c.editSpec?['captions'] as Map<String, dynamic>?) ?? {},
          );
          caps['overrides'] = after.map((o) => o.toJson()).toList();
          _currentClip = c.copyWith(
            editSpec: {...?c.editSpec, 'captions': caps},
          );
        }
        ref.invalidate(motionTextLayoutProvider(listenClip.id));
        _markBakeStale();
      });
    }

    if (activeClip != null &&
        ref.read(selectedClipIdProvider) != activeClip.id) {
      final id = activeClip.id;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) ref.read(selectedClipIdProvider.notifier).select(id);
      });
    }

    final liveClip = _liveSyncedClip ?? activeClip;

    return Scaffold(
      backgroundColor: CfColors.bg,
      appBar: AppBar(
        backgroundColor: CfColors.bg,
        elevation: 0,
        centerTitle: true,
        title: FittedBox(
          fit: BoxFit.scaleDown,
          child: _buildModeSwitch(liveClip),
        ),
        leading: Padding(
          padding: const EdgeInsets.all(8.0),
          child: InkWell(
            onTap: () async {
              await _handleApplySettings(
                showToast: false,
                refreshMotion: false,
              );
              if (context.mounted) context.go('/review');
            },
            borderRadius: BorderRadius.circular(20),
            child: Container(
              decoration: BoxDecoration(
                color: CfColors.surfaceRaised,
                shape: BoxShape.circle,
                border: Border.all(color: CfColors.border),
              ),
              child: const Icon(
                LucideIcons.x,
                color: CfColors.textPrimary,
                size: 18,
              ),
            ),
          ),
        ),
        actions: [
          if (_isMotionMode(liveClip))
            IconButton(
              tooltip: _motionPreviewStale
                  ? 'Refresh Motion (perubahan belum di-bake)'
                  : 'Refresh Motion',
              onPressed:
                  (_isMotionPreviewLoading ||
                      _isMotionPreviewRendering ||
                      _motionRefreshing)
                  ? null
                  : _refreshMotionPreview,
              icon:
                  (_isMotionPreviewLoading ||
                      _isMotionPreviewRendering ||
                      _motionRefreshing)
                  ? const SizedBox(
                      width: 18,
                      height: 18,
                      child: CircularProgressIndicator(strokeWidth: 2),
                    )
                  : Icon(
                      LucideIcons.refreshCw,
                      color: _motionPreviewStale
                          ? const Color(0xFFF59E0B)
                          : CfColors.textPrimary,
                      size: 18,
                    ),
            ),
          IconButton(
            tooltip: 'Reset klip ke asli',
            onPressed: _currentClip == null ? null : _confirmAndResetClip,
            icon: const Icon(
              LucideIcons.rotateCcw,
              color: CfColors.warning,
              size: 18,
            ),
          ),
          Container(
            margin: const EdgeInsets.symmetric(vertical: 10),
            padding: const EdgeInsets.symmetric(horizontal: 12),
            decoration: BoxDecoration(
              color: CfColors.surfaceRaised,
              borderRadius: BorderRadius.circular(20),
              border: Border.all(color: CfColors.border),
            ),
            child: DropdownButtonHideUnderline(
              child: DropdownButton<String>(
                value: _exportResolution,
                dropdownColor: CfColors.surfaceHigh,
                icon: const Padding(
                  padding: EdgeInsets.only(left: 4),
                  child: Icon(
                    LucideIcons.chevronDown,
                    size: 14,
                    color: CfColors.textPrimary,
                  ),
                ),
                style: const TextStyle(
                  color: CfColors.textPrimary,
                  fontSize: 12,
                  fontWeight: FontWeight.w600,
                ),
                items: ['720p', '1080p', '4K']
                    .map(
                      (res) => DropdownMenuItem(value: res, child: Text(res)),
                    )
                    .toList(),
                onChanged: (val) {
                  if (val != null) setState(() => _exportResolution = val);
                },
              ),
            ),
          ),
          const SizedBox(width: 8),
          if (_currentClip != null && MediaQuery.sizeOf(context).width >= 600)
            Padding(
              padding: const EdgeInsets.symmetric(vertical: 10),
              child: Container(
                padding: const EdgeInsets.all(2),
                decoration: BoxDecoration(
                  color: CfColors.surfaceRaised,
                  borderRadius: BorderRadius.circular(18),
                  border: Border.all(
                    color: Colors.white.withValues(alpha: 0.08),
                  ),
                ),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    for (final item in const [
                      (cover: false, label: 'Pratinjau'),
                      (cover: true, label: 'Cover'),
                    ])
                      InkWell(
                        onTap: () => setState(() => _coverMode = item.cover),
                        borderRadius: BorderRadius.circular(16),
                        child: AnimatedContainer(
                          duration: const Duration(milliseconds: 140),
                          padding: const EdgeInsets.symmetric(
                            horizontal: 11,
                            vertical: 4,
                          ),
                          decoration: BoxDecoration(
                            color: _coverMode == item.cover
                                ? Colors.white.withValues(alpha: 0.14)
                                : Colors.transparent,
                            borderRadius: BorderRadius.circular(16),
                          ),
                          child: Text(
                            item.label,
                            style: TextStyle(
                              fontSize: 11.5,
                              fontWeight: _coverMode == item.cover
                                  ? FontWeight.w700
                                  : FontWeight.w500,
                              color: _coverMode == item.cover
                                  ? Colors.white
                                  : CfColors.textSecondary,
                            ),
                          ),
                        ),
                      ),
                  ],
                ),
              ),
            ),
          if (MediaQuery.sizeOf(context).width >= 600) ...[
            const SizedBox(width: 6),
            GenerateThumbnailAction(clip: _currentClip),
          ],
          Padding(
            padding: const EdgeInsets.only(top: 10, bottom: 10, right: 12),
            child: ElevatedButton(
              style: ElevatedButton.styleFrom(
                backgroundColor: const Color(0xFF2563EB),
                foregroundColor: Colors.white,
                elevation: 0,
                padding: const EdgeInsets.symmetric(horizontal: 18),
                shape: RoundedRectangleBorder(
                  borderRadius: BorderRadius.circular(20),
                ),
              ),
              onPressed: _isExportOpening ? null : _handleExport,
              child: const Text(
                'Export',
                style: TextStyle(fontSize: 12, fontWeight: FontWeight.bold),
              ),
            ),
          ),
        ],
      ),
      body: SafeArea(
        child: DropTarget(
          onDragEntered: (_) => _dragOverNotifier.value = true,
          onDragExited: (_) => _dragOverNotifier.value = false,
          onDragDone: (d) {
            _dragOverNotifier.value = false;
            final a = _mediaActions;
            if (a == null || d.files.isEmpty) return;
            _addMediaFrom(
              () => a.importDropped(d.files),
              emptyMessage:
                  'Format tidak didukung. Pakai video (mp4/mov/webm) atau foto (png/jpg/webp).',
            );
          },
          child: Stack(
            children: [
              Positioned.fill(
                child: _coverMode && liveClip != null
                    ? EditorCoverWorkspace(
                        clip: liveClip,
                        apiBaseUrl: ref.read(dioProvider).options.baseUrl,
                        onClose: () => setState(() => _coverMode = false),
                      )
                    : AdaptiveLayout(
                        compact: (ctx) => _buildCompactLayout(liveClip, clips),
                        expanded: (ctx) => _buildDesktopLayout(liveClip, clips),
                      ),
              ),
              Positioned.fill(
                child: ValueListenableBuilder<bool>(
                  valueListenable: _dragOverNotifier,
                  builder: (_, isDragOver, _) {
                    if (!isDragOver) return const SizedBox.shrink();
                    return IgnorePointer(
                      child: Container(
                        margin: const EdgeInsets.all(8),
                        decoration: BoxDecoration(
                          color: Colors.black.withValues(alpha: 0.55),
                          borderRadius: CfRadius.bMd,
                          border: Border.all(color: CfColors.brand, width: 2),
                        ),
                        child: const Center(
                          child: Column(
                            mainAxisSize: MainAxisSize.min,
                            children: [
                              Icon(
                                LucideIcons.imagePlus,
                                size: 40,
                                color: CfColors.brand,
                              ),
                              SizedBox(height: 10),
                              Text(
                                'Lepas untuk menaruh video / foto di playhead',
                                style: TextStyle(
                                  color: Colors.white,
                                  fontSize: 15,
                                  fontWeight: FontWeight.w600,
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
              if (_workChipVisible)
                FloatingProgressChip(
                  visible: true,
                  title: _workChipTitle ?? '',
                  detail: _workChipDetail,
                  percent: _workChipPercent,
                  phase: _workChipPhase,
                  waitReason: _workChipWaitReason,
                  queuePosition: _workChipQueuePos,
                  etaSeconds: _workChipEtaSeconds,
                  stalled: _workChipStalled,
                  onCancel:
                      _workChipPhase == FloatingProgressPhase.running &&
                          (_currentClip?.id ?? _motionPreviewClipId) != null
                      ? _cancelActiveBake
                      : null,
                  initialOffset: const Offset(16, 72),
                  onDismiss: _dismissWorkChip,
                ),
            ],
          ),
        ),
      ),
    );
  }

  Widget _buildCompactLayout(Clip? clip, List<Clip> allClips) {
    return Column(
      children: [
        Expanded(
          child: PreviewTimelineSplit(
            id: 'editor_compact',
            initialFraction: 0.5,
            minTop: 180,
            minBottom: 160,
            top: _buildPreviewArea(clip),
            middle: _buildPlaybackControlBar(clip),
            // Timeline tetap terpasang saat panel alat terbuka: aksi panel (taruh media,
            // isi slot) berjalan lewat controller timeline.
            bottom: IndexedStack(
              index: _showToolPanel ? 1 : 0,
              sizing: StackFit.expand,
              children: [
                _buildMultiTrackTimeline(clip, allClips),
                _showToolPanel
                    ? _buildActiveToolPanel(isDesktop: false)
                    : const SizedBox.shrink(),
              ],
            ),
          ),
        ),
        _EditorToolTabs(
          activeTabIndex: _activeTabIndex,
          onTabSelected: (index) {
            setState(() {
              _activeTabIndex = index;
              _showToolPanel = true;
            });
          },
        ),
      ],
    );
  }

  Widget _buildDesktopLayout(Clip? clip, List<Clip> allClips) {
    final panelW = (MediaQuery.sizeOf(context).width * 0.28).clamp(280.0, 360.0);
    return Row(
      children: [
        Container(
          width: 72,
          color: CfColors.surface,
          child: _EditorToolTabsVertical(
            activeTabIndex: _activeTabIndex,
            onTabSelected: (index) {
              setState(() {
                _activeTabIndex = index;
                _showToolPanel = true;
              });
            },
          ),
        ),
        Expanded(
          child: PreviewTimelineSplit(
            id: 'editor',
            initialFraction: 0.46,
            minTop: 260,
            minBottom: 150,
            top: _buildPreviewArea(clip),
            middle: _buildPlaybackControlBar(clip),
            bottom: _buildMultiTrackTimeline(clip, allClips),
          ),
        ),
        AnimatedContainer(
          duration: const Duration(milliseconds: 180),
          width: _showToolPanel ? panelW : 0,
          color: CfColors.surface,
          child: _showToolPanel
              ? OverflowBox(
                  alignment: Alignment.centerLeft,
                  minWidth: panelW,
                  maxWidth: panelW,
                  child: _buildActiveToolPanel(isDesktop: true),
                )
              : null,
        ),
      ],
    );
  }

  /// Angle aktif di Live: Hook mandiri (sebelum IN / sumber Hook) terpisah dari clip utama.
  ClipAngle? _liveAngleAt(List<ClipAngle> angles, int ms) {
    final id = _angleEditId;
    if (id != null) {
      final locked = angles.where((a) => a.id == id).firstOrNull;
      if (locked != null) {
        // Saat mengedit Hook: selalu pakai angle Hook (video di sumber cold_open).
        if (locked.id.startsWith('angle_hook_')) return locked;
        if (locked.contains(ms)) return locked;
      }
    }
    final clip = _currentClip;
    final hook = angles
        .where((a) => a.id.startsWith('angle_hook_'))
        .firstOrNull;
    if (clip != null && hook != null) {
      final win = ClipAngle.resolveHookWindow(
        clip.editSpec,
        clip.startMs,
        clip.endMs,
      );
      // Playhead di blok Hook / sumber Hook → Grid Hook, bukan clip utama.
      if (ms < clip.startMs ||
          (ms >= hook.startMs && ms < hook.endMs) ||
          (win.prepend &&
              ms >= win.srcStartMs &&
              ms < win.srcEndMs &&
              _angleEditId == hook.id)) {
        return hook;
      }
    }
    final hit = ClipAngle.activeAt(angles, ms);
    if (hit != null && !hit.id.startsWith('angle_hook_')) return hit;
    if (hit != null && clip != null && ms >= clip.startMs) {
      // angle_hook lama yang masih di detik pembuka: abaikan untuk clip utama
      // bila Hook prepend aktif (sudah punya blok sendiri).
      final win = ClipAngle.resolveHookWindow(
        clip.editSpec,
        clip.startMs,
        clip.endMs,
      );
      if (win.prepend && hit.id.startsWith('angle_hook_')) {
        return ClipAngle.activeAt(
          angles.where((a) => !a.id.startsWith('angle_hook_')).toList(),
          ms,
        );
      }
    }
    return hit;
  }

  /// Video Live Edit dengan angle manual pada [ms] (sama seperti hasil render).
  Widget _buildVideoLayer(VideoPlayerController controller, int ms) {
    return ValueListenableBuilder<List<ClipAngle>>(
      valueListenable: _anglesLive,
      builder: (_, angles, _) {
        // Fallback ke edit_spec bila live list masih kosong (baru buka klip).
        final list = angles.isNotEmpty
            ? angles
            : ClipAngle.fromEditSpec(_currentClip?.editSpec);
        final angle = _liveAngleAt(list, ms);
        if (angle == null) {
          if (_isGamingMode) {
            final clip = _currentClip;
            // Detik pembuka gaming → Hook split (bukan "Angle otomatis" generik).
            final win = clip == null
                ? null
                : ClipAngle.resolveHookWindow(
                    clip.editSpec,
                    clip.startMs,
                    clip.endMs,
                  );
            // Fallback Grid Hook hanya saat playhead di blok/sumber Hook —
            // jangan ambil alih detik pembuka clip utama.
            final editingHook = _angleEditId?.startsWith('angle_hook_') == true;
            if (clip != null &&
                win != null &&
                (editingHook ||
                    ms < clip.startMs ||
                    (ms >= win.startMs && ms < win.endMs))) {
              final (aStart, aEnd) = win.angleRange(clip.startMs, clip.endMs);
              final hookFallback = ClipAngle(
                id: 'angle_hook_${clip.startMs}',
                startMs: aStart,
                endMs: aEnd,
                split: true,
                x: 0.30,
                y: 0.42,
                zoom: 1.6,
                x2: 0.70,
                y2: 0.45,
                zoom2: 1.6,
              );
              return GamingSplitView(
                controller: controller,
                angle: hookFallback,
                layout: _gamingLayout,
                editPanel: _angleEditPanel,
                onFaceFracChanged: (f) => _setGamingLayout(
                  _gamingLayout.copyWith(faceFrac: f),
                  live: true,
                ),
                onFaceFracCommit: (f) =>
                    _setGamingLayout(_gamingLayout.copyWith(faceFrac: f)),
              );
            }
            // Belum ada angle: tampilkan grid gaming default lalu user bisa atur.
            final fallback = ClipAngle(
              id: 'gaming_preview',
              startMs: 0,
              endMs: 1,
              split: true,
              x: 0.5,
              y: 0.36,
              zoom: 1.9,
              x2: 0.5,
              y2: 0.55,
              zoom2: 1.12,
            );
            return GamingSplitView(
              controller: controller,
              angle: fallback,
              layout: _gamingLayout,
              editPanel: _angleEditPanel,
              onFaceFracChanged: (f) => _setGamingLayout(
                _gamingLayout.copyWith(faceFrac: f),
                live: true,
              ),
              onFaceFracCommit: (f) =>
                  _setGamingLayout(_gamingLayout.copyWith(faceFrac: f)),
            );
          }
          return _buildVideoLayerBase(controller);
        }
        // Blur/White/Black/Square = framing klip biasa 16:9 (+blur/pad), tanpa angle zoom.
        if (_isLetterboxFormat) {
          return _buildVideoLayerBase(controller);
        }
        final srcAspect = controller.value.aspectRatio;
        if (_isGamingMode || angle.split) {
          final splitAngle = angle.split
              ? angle
              : angle.copyWith(
                  split: true,
                  x2: angle.x,
                  y2: angle.y,
                  zoom2: angle.zoom,
                );
          return GamingSplitView(
            controller: controller,
            angle: splitAngle,
            layout: _gamingLayout,
            editPanel: _angleEditPanel,
            onFaceFracChanged: (f) => _setGamingLayout(
              _gamingLayout.copyWith(faceFrac: f),
              live: true,
            ),
            onFaceFracCommit: (f) =>
                _setGamingLayout(_gamingLayout.copyWith(faceFrac: f)),
          );
        }
        if (_effectiveCropMode == 'auto_frame' ||
            !const [
              'blur_bg',
              'white_bg',
              'black_bg',
              'square',
              'gaming',
            ].contains(_effectiveCropMode)) {
          return AngleCropVideo(
            controller: controller,
            window: angle.cropWindow(
              srcAspect: srcAspect,
              targetAspect: 9 / 16,
            ),
          );
        }
        return CanvasZoomPan(
          zoom: angle.zoom,
          focus: angle.canvasFocus(
            srcAspect: srcAspect,
            targetAspect: 9 / 16,
            square:
                _effectiveCropMode == 'square' ||
                _effectiveCropMode == 'gaming',
          ),
          child: _buildVideoLayerBase(controller),
        );
      },
    );
  }

  Widget _buildVideoLayerBase(VideoPlayerController controller) {
    // Satu VideoPlayer per controller. Duplikat instance/widget yang sama
    // di tree → assertion `_elements.contains(element)` (terutama Flutter web).
    Widget cover({Key? key}) => RepaintBoundary(
      child: FittedBox(
        key: key,
        fit: BoxFit.cover,
        child: SizedBox(
          width: controller.value.size.width,
          height: controller.value.size.height,
          child: VideoPlayer(controller),
        ),
      ),
    );
    Widget letterbox({required Color bg, required double aspect}) => ColoredBox(
      color: bg,
      child: Center(
        child: AspectRatio(aspectRatio: aspect, child: cover()),
      ),
    );

    switch (_effectiveCropMode) {
      case 'blur_bg' when kIsWeb:
        // Web: <video> tidak bisa di-blur Flutter — thumbnail + lencana perkiraan.
        final clipId = _currentClip?.id;
        return Stack(
          fit: StackFit.expand,
          children: [
            const ColoredBox(color: Colors.black),
            if (clipId != null)
              RepaintBoundary(
                child: ImageFiltered(
                  imageFilter: ui.ImageFilter.blur(sigmaX: 8, sigmaY: 8),
                  child: Image.network(
                    '$_mediaHost/api/v1/clips/$clipId/thumbnail',
                    fit: BoxFit.cover,
                    cacheWidth: 320,
                    errorBuilder: (_, _, _) => const SizedBox.shrink(),
                  ),
                ),
              ),
            Container(color: Colors.black.withValues(alpha: 0.35)),
            Center(
              child: AspectRatio(aspectRatio: 16 / 9, child: cover()),
            ),
            const Positioned(
              left: 6,
              bottom: 6,
              child: _ApproxBadge(label: 'blur ≈'),
            ),
          ],
        );
      case 'blur_bg':
        // Desktop: MirrorVideo di latar (bukan VideoPlayer kedua), cover = decoder utama.
        // Sigma kecil + RepaintBoundary. Export FFmpeg lebih tajam → lencana.
        return Stack(
          fit: StackFit.expand,
          children: [
            RepaintBoundary(
              child: ImageFiltered(
                imageFilter: ui.ImageFilter.blur(sigmaX: 6, sigmaY: 6),
                child: FittedBox(
                  fit: BoxFit.cover,
                  child: SizedBox(
                    width: controller.value.size.width,
                    height: controller.value.size.height,
                    child: MirrorVideo(controller: controller),
                  ),
                ),
              ),
            ),
            Container(color: Colors.black.withValues(alpha: 0.35)),
            Center(
              child: AspectRatio(aspectRatio: 16 / 9, child: cover()),
            ),
            const Positioned(
              left: 6,
              bottom: 6,
              child: _ApproxBadge(label: 'blur ≈'),
            ),
          ],
        );
      case 'white_bg':
        return letterbox(bg: Colors.white, aspect: 16 / 9);
      case 'black_bg':
        return letterbox(bg: Colors.black, aspect: 16 / 9);
      case 'square':
        return letterbox(bg: Colors.black, aspect: 1.0);
      case 'gaming':
        // Fallback bila belum ada angle split — grid facecam+game.
        return GamingSplitView(
          controller: controller,
          angle: ClipAngle(
            id: 'gaming_base',
            startMs: 0,
            endMs: 1,
            split: true,
            x: 0.5,
            y: 0.36,
            zoom: 1.9,
            x2: 0.5,
            y2: 0.55,
            zoom2: 1.12,
          ),
          layout: _gamingLayout,
          editPanel: _angleEditPanel,
        );
      case 'auto_frame':
      default:
        return cover();
    }
  }

  /// Satu pane, satu decoder: toggle Live | Bake (tidak mount keduanya).
  Widget _buildPreviewArea(Clip? clip) {
    final motion = _isMotionMode(clip);
    final bake = motion && _previewBakeMode;
    // Live = edit utama (perkiraan). Bake = draft FFmpeg (jalur sama export).
    // Jangan klaim "sama dengan export" sebelum tes paritas lulus.
    final label = !motion
        ? 'Preview · Tanpa Motion'
        : bake
        ? (_motionPreviewStale ? 'Preview Final · perlu render ulang' : 'Preview Final')
        : (_motionPreviewStale ? 'Edit Cepat · render menyusul…' : 'Edit Cepat');
    final trailing = Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        ValueListenableBuilder<bool>(
          valueListenable: _editCtl.savingNotifier,
          builder: (_, saving, _) => Tooltip(
            message: saving ? 'Menyimpan perubahan ke backend…' : 'Semua perubahan tersimpan',
            child: Container(
              margin: const EdgeInsets.only(right: 4),
              padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
              decoration: BoxDecoration(
                color: (saving ? CfColors.warning : CfColors.brand).withValues(alpha: 0.12),
                borderRadius: BorderRadius.circular(10),
                border: Border.all(
                  color: (saving ? CfColors.warning : CfColors.brand).withValues(alpha: 0.35),
                ),
              ),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Icon(
                    saving ? LucideIcons.loader2 : LucideIcons.check,
                    size: 10,
                    color: saving ? CfColors.warning : CfColors.brand,
                  ),
                  const SizedBox(width: 3),
                  Text(
                    saving ? 'Menyimpan…' : 'Tersimpan',
                    style: TextStyle(
                      fontSize: 9.5,
                      fontWeight: FontWeight.w600,
                      color: saving ? CfColors.warning : CfColors.brand,
                    ),
                  ),
                ],
              ),
            ),
          ),
        ),
        if (clip != null) ...[
          IconButton(
            tooltip: _showSafeZone
                ? 'Sembunyikan Safe Zone 9:16'
                : 'Tampilkan Safe Zone 9:16 (TikTok/Reels)',
            iconSize: 13,
            visualDensity: VisualDensity.compact,
            padding: EdgeInsets.zero,
            constraints: const BoxConstraints(minWidth: 22, minHeight: 22),
            color: _showSafeZone ? CfColors.brand : CfColors.textSecondary,
            onPressed: () => setState(() => _showSafeZone = !_showSafeZone),
            icon: const Icon(LucideIcons.scan),
          ),
          IconButton(
            tooltip: 'Urungkan (Ctrl+Z)',
            iconSize: 13,
            visualDensity: VisualDensity.compact,
            padding: EdgeInsets.zero,
            constraints: const BoxConstraints(minWidth: 22, minHeight: 22),
            color: _editUndo.canUndo ? CfColors.textPrimary : CfColors.textTertiary,
            onPressed: _editUndo.canUndo ? _undoEdit : null,
            icon: const Icon(LucideIcons.undo2),
          ),
          IconButton(
            tooltip: 'Ulangi (Ctrl+Y)',
            iconSize: 13,
            visualDensity: VisualDensity.compact,
            padding: EdgeInsets.zero,
            constraints: const BoxConstraints(minWidth: 22, minHeight: 22),
            color: _editUndo.canRedo ? CfColors.textPrimary : CfColors.textTertiary,
            onPressed: _editUndo.canRedo ? _redoEdit : null,
            icon: const Icon(LucideIcons.redo2),
          ),
        ],
        if (motion && clip != null) ...[
          _previewModeChip(
            label: 'Edit Cepat',
            selected: !_previewBakeMode,
            onTap: () => _setPreviewBakeMode(false),
          ),
          const SizedBox(width: 4),
          _previewModeChip(
            label: _motionPreviewStale ? 'Final!' : 'Final',
            selected: _previewBakeMode,
            accent: _motionPreviewStale,
            onTap: () =>
                _setPreviewBakeMode(true, clip: clip, allowStale: false),
          ),
          const SizedBox(width: 2),
          IconButton(
            tooltip: _motionPreviewStale
                ? 'Render ulang Preview Final'
                : 'Segarkan Preview Final',
            iconSize: 14,
            visualDensity: VisualDensity.compact,
            padding: EdgeInsets.zero,
            constraints: const BoxConstraints(minWidth: 26, minHeight: 22),
            color: _motionPreviewStale
                ? CfColors.warning
                : CfColors.textSecondary,
            onPressed:
                (_isMotionPreviewLoading ||
                    _isMotionPreviewRendering ||
                    _motionRefreshing)
                ? null
                : _refreshMotionPreview,
            icon:
                (_isMotionPreviewLoading ||
                    _isMotionPreviewRendering ||
                    _motionRefreshing)
                ? const SizedBox(
                    width: 12,
                    height: 12,
                    child: CircularProgressIndicator(strokeWidth: 1.6),
                  )
                : const Icon(LucideIcons.refreshCw),
          ),
          const SizedBox(width: 2),
        ],
        _fullPreviewButton(clip),
      ],
    );
    return Padding(
      padding: const EdgeInsets.all(6),
      child: _buildPreviewPane(
        label: label,
        icon: bake
            ? LucideIcons.flame
            : (motion ? LucideIcons.sparkles : LucideIcons.video),
        trailing: trailing,
        // Satu anak saja: Live = proxy+layer; Bake = MP4 bake (proxy di-pause & tidak di-mount).
        // Saat full preview Live terbuka, pane kecil jadi placeholder (hindari 2× VideoPlayer).
        child: _fullPreviewOpen && !(bake && clip != null)
            ? Container(
                decoration: BoxDecoration(
                  color: CfColors.surfaceRaised,
                  borderRadius: CfRadius.bMd,
                  border: Border.all(color: CfColors.border),
                ),
                child: const Center(
                  child: Text(
                    'Preview di layar penuh…',
                    style: TextStyle(
                      color: CfColors.textSecondary,
                      fontSize: 11,
                    ),
                  ),
                ),
              )
            : bake && clip != null
            ? _buildBakePreviewBody(clip)
            : _buildVideoPreviewContainer(clip),
      ),
    );
  }

  Widget _previewModeChip({
    required String label,
    required bool selected,
    required VoidCallback onTap,
    bool accent = false,
  }) {
    final color = selected
        ? (accent ? const Color(0xFFF59E0B) : CfColors.brand)
        : CfColors.textSecondary;
    return Material(
      color: selected ? color.withValues(alpha: 0.2) : Colors.transparent,
      borderRadius: BorderRadius.circular(10),
      child: InkWell(
        onTap: onTap,
        borderRadius: BorderRadius.circular(10),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
          child: Text(
            label,
            style: TextStyle(
              fontSize: 11,
              fontWeight: FontWeight.w700,
              color: color,
            ),
          ),
        ),
      ),
    );
  }

  /// Ganti mode: pastikan hanya satu decoder aktif.
  /// [allowStale] true: pakai bake cache meski basi (sama seperti Review “Versi lama”).
  Future<void> _setPreviewBakeMode(
    bool bake, {
    Clip? clip,
    bool allowStale = false,
  }) async {
    if (bake == _previewBakeMode &&
        !(bake &&
            _motionPreviewStale &&
            !allowStale &&
            _motionPreviewUrl != null)) {
      // Sudah bake + URL ada (+ boleh stale): tidak perlu kerja ulang.
      if (bake && _previewBakeMode && _motionPreviewUrl != null) return;
    }
    if (!bake) {
      setState(() => _previewBakeMode = false);
      // Proxy kembali ke tree; pulihkan volume + seek ke playhead bake.
      final c = _videoController;
      if (c != null && c.value.isInitialized) {
        await c.seekTo(Duration(milliseconds: _playbackMs.value));
      }
      _syncLiveProxyVolume();
      return;
    }
    final c = clip ?? _currentClip;
    if (c == null) return;
    // Pause proxy sebelum unmount agar tidak ada dua A/V.
    final proxy = _videoController;
    if (proxy != null && proxy.value.isInitialized && proxy.value.isPlaying) {
      await proxy.pause();
      if (mounted) setState(() => _isPlaying = false);
    }
    setState(() => _previewBakeMode = true);
    final needRender =
        _motionPreviewUrl == null || (_motionPreviewStale && !allowStale);
    if (needRender) {
      // Idle bake sedang jalan → batalkan dulu agar tidak race epoch/lock.
      if (_motionRefreshing) {
        await cancelMotionPreview(ref, c.id);
        _motionRefreshing = false;
        _motionRefreshQueued = false;
      }
      var cancelled = await _loadMotionPreview(
        c,
        render: true,
        background: false,
      );
      // Cancel (bukan error FFmpeg): coba sekali lagi.
      if (mounted && _motionPreviewUrl == null && cancelled) {
        cancelled = await _loadMotionPreview(
          c,
          render: true,
          background: false,
        );
      }
      if (!mounted) return;
      if (_motionPreviewUrl == null && !cancelled) {
        setState(() => _previewBakeMode = false);
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text(_motionPreviewError ?? 'Bake gagal.'),
            backgroundColor: CfColors.error,
          ),
        );
      } else if (_motionPreviewUrl == null && cancelled) {
        // Masih cancel setelah retry — kembali Live; idle akan coba lagi.
        setState(() => _previewBakeMode = false);
      }
    }
  }

  /// Hanya player bake — proxy tidak di-mount (satu decoder).
  Widget _buildBakePreviewBody(Clip clip) {
    final url = _motionPreviewUrl;
    final activeBake = ref.watch(activeBakeTaskProvider);
    final isBaking = _isMotionPreviewLoading || _isMotionPreviewRendering;
    if (isBaking && url == null) {
      final statusText = activeBake?.stalled == true
          ? 'Bake lambat / menunggu respons FFmpeg…'
          : (activeBake?.detail ?? 'Menyiapkan & merender bake FFmpeg…');
      return Container(
        decoration: BoxDecoration(
          color: CfColors.surfaceRaised,
          borderRadius: CfRadius.bMd,
          border: Border.all(color: CfColors.border),
        ),
        padding: const EdgeInsets.all(16),
        child: Center(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              const CircularProgressIndicator(color: CfColors.brand),
              const SizedBox(height: 10),
              Text(
                statusText,
                textAlign: TextAlign.center,
                maxLines: 2,
                overflow: TextOverflow.ellipsis,
                style: const TextStyle(color: CfColors.textSecondary, fontSize: 11),
              ),
              if (activeBake?.canCancel == true) ...[
                const SizedBox(height: 8),
                TextButton.icon(
                  onPressed: _cancelActiveBake,
                  icon: const Icon(LucideIcons.square, size: 12, color: CfColors.error),
                  label: const Text('Batalkan', style: TextStyle(color: CfColors.error, fontSize: 11)),
                ),
              ],
            ],
          ),
        ),
      );
    }
    if (url == null) {
      return Container(
        decoration: BoxDecoration(
          color: CfColors.surfaceRaised,
          borderRadius: CfRadius.bMd,
          border: Border.all(color: CfColors.border),
        ),
        padding: const EdgeInsets.all(16),
        child: Center(
          child: TextButton.icon(
            onPressed: () => _setPreviewBakeMode(true, clip: clip),
            icon: const Icon(LucideIcons.flame, size: 14),
            label: const Text('Render Bake'),
          ),
        ),
      );
    }
    // File yang sama dengan Preview Motion di Review: satu decoder bake.
    // Follow playhead editor agar timeline/seek sinkron; audio dari bake.
    // chromeOnly: teks sudah di video bake — hanya kotak/handle tata letak.
    final textLayout = ref.watch(motionTextLayoutProvider(clip.id)).value;
    return Stack(
      fit: StackFit.expand,
      children: [
        MotionPreviewPlayer(
          key: ValueKey('bake-$url'),
          url: url,
          autoPlay: false,
          maxHeight: double.infinity,
          followPositionMs: _playbackMs,
          followOffsetMs: clip.startMs,
          followPlaying: _isPlaying,
          followKeepAudio: true,
          onFollowTogglePlay: _togglePlayPause,
          onPositionChanged: (d) {
            final abs = clip.startMs + d.inMilliseconds;
            if ((abs - _playbackMs.value).abs() >= 15) {
              _playbackMs.value = abs;
            }
          },
          onFullscreen: () => _openFullPreview(clip),
        ),
        if (isBaking)
          Positioned(
            left: 8,
            top: 8,
            right: 8,
            child: Container(
              padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
              decoration: BoxDecoration(
                color: Colors.black.withValues(alpha: 0.78),
                borderRadius: BorderRadius.circular(8),
                border: Border.all(color: CfColors.warning.withValues(alpha: 0.6)),
              ),
              child: Row(
                children: [
                  const SizedBox(
                    width: 12,
                    height: 12,
                    child: CircularProgressIndicator(strokeWidth: 2, color: CfColors.brand),
                  ),
                  const SizedBox(width: 8),
                  Expanded(
                    child: Text(
                      'Versi lama · ${activeBake?.detail ?? 'merender bake baru…'}',
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: const TextStyle(color: CfColors.textPrimary, fontSize: 10.5),
                    ),
                  ),
                  if (activeBake?.canCancel == true)
                    TextButton(
                      style: TextButton.styleFrom(
                        minimumSize: Size.zero,
                        padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
                        tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                      ),
                      onPressed: _cancelActiveBake,
                      child: const Text('Batal', style: TextStyle(color: CfColors.error, fontSize: 10.5)),
                    ),
                ],
              ),
            ),
          ),
        // Bake sudah memuat right_shadow / side_vignette di FFmpeg; overlay Live-only di bawah.
        // (Bake: skip agar tidak dobel.)
        if (textLayout != null && !textLayout.isEmpty)
          Positioned.fill(
            child: IgnorePointer(
              ignoring: _isAngleTab,
              child: _buildMotionTextLayer(clip, textLayout, chromeOnly: true),
            ),
          ),
        // Watermark/close: overlay Flutter saat bake basi agar X/Y/scale langsung terlihat.
        if (_showFlutterWatermarkOverlay)
          Positioned.fill(
            child: IgnorePointer(child: _buildWatermarkOverlayLayer(clip)),
          ),
        // Penanda GRID juga di Bake (Live punya overlay yang sama).
        _buildGridMarkerOverlay(clip),
        _buildFlashBlurMarkerOverlay(clip),
      ],
    );
  }

  /// Gradasi gelap sisi kanan dari `clip_style.grade.right_shadow` (Poins).
  /// Teks motion digambar di atas overlay ini agar tetap terang.
  /// Skip bila video motion-base sudah bake (grade termasuk right_shadow).
  /// Hormati `right_shadow_fade_ms`: opacity naik 0→1 di awal klip (relatif start clip).
  /// Blur BG / letterbox 16:9: shadow hanya di bingkai video (bukan pita blur atas-bawah).
  Widget _buildRightShadowOverlay(Clip? clip) {
    if (_motionBaseUrl != null && _motionBaseUrl!.isNotEmpty) {
      return const SizedBox.shrink();
    }
    final raw = clip?.motionSpec?['clip_style'];
    final grade = raw is Map ? raw['grade'] : null;
    final strength =
        ((grade is Map ? grade['right_shadow'] : null) as num?)
            ?.toDouble()
            .clamp(0.0, 1.0) ??
        0.0;
    if (strength < 0.01) return const SizedBox.shrink();
    final fadeMs =
        ((grade is Map ? grade['right_shadow_fade_ms'] : null) as num?)
            ?.toInt()
            .clamp(0, 2500) ??
        0;
    final clipStartMs = clip?.startMs ?? 0;
    final letterbox16x9 = const {
      'blur_bg',
      'white_bg',
      'black_bg',
    }.contains(_effectiveCropMode);
    Widget buildShadowBox(double s) {
      if (s < 0.01) return const SizedBox.shrink();
      return LayoutBuilder(
        builder: (context, box) {
          final w = box.maxWidth;
          final h = box.maxHeight;
          if (!w.isFinite || !h.isFinite || w <= 0 || h <= 0) {
            return const SizedBox.shrink();
          }
          final band = w * 0.32;
          final gradient = DecoratedBox(
            decoration: BoxDecoration(
              gradient: LinearGradient(
                begin: Alignment.centerLeft,
                end: Alignment.centerRight,
                colors: [
                  Colors.black.withValues(alpha: 0.0),
                  Colors.black.withValues(alpha: (0.22 * s).clamp(0.0, 1.0)),
                  Colors.black.withValues(alpha: (0.42 * s).clamp(0.0, 1.0)),
                  Colors.black.withValues(alpha: (0.62 * s).clamp(0.0, 1.0)),
                  Colors.black.withValues(alpha: (0.78 * s).clamp(0.0, 1.0)),
                ],
                stops: const [0.0, 0.25, 0.50, 0.75, 1.0],
              ),
            ),
          );
          if (!letterbox16x9) {
            return Align(
              alignment: Alignment.centerRight,
              child: SizedBox(width: band, height: h, child: gradient),
            );
          }
          // Kanvas 9:16 → bingkai video 16:9 di tengah.
          final frameH = (w * 9 / 16).clamp(1.0, h);
          final top = ((h - frameH) / 2).clamp(0.0, h);
          return Stack(
            children: [
              Positioned(
                left: w - band,
                top: top,
                width: band,
                height: frameH,
                child: gradient,
              ),
            ],
          );
        },
      );
    }

    // Jika fadeMs == 0, shadow statis — jangan rebuild 60fps dari _playbackMs.
    return Positioned.fill(
      child: IgnorePointer(
        child: fadeMs <= 0
            ? buildShadowBox((strength * 0.85).clamp(0.0, 0.92))
            : ValueListenableBuilder<int>(
                valueListenable: _playbackMs,
                builder: (_, ms, _) {
                  final local = (ms - clipStartMs).clamp(0, 1 << 30);
                  final fade = (local / fadeMs).clamp(0.0, 1.0);
                  // Samakan bake geq: mulai ~68% lebar, soft ramp (hindari banding).
                  final s = (strength * 0.85 * fade).clamp(0.0, 0.92);
                  return buildShadowBox(s);
                },
              ),
      ),
    );
  }

  /// Shadow dari atas (`grade.top_shadow`) — fade-in di pembuka teks.
  Widget _buildTopShadowOverlay(Clip? clip) {
    if (_motionBaseUrl != null && _motionBaseUrl!.isNotEmpty) {
      return const SizedBox.shrink();
    }
    final raw = clip?.motionSpec?['clip_style'];
    final grade = raw is Map ? raw['grade'] : null;
    final strength =
        ((grade is Map ? grade['top_shadow'] : null) as num?)?.toDouble().clamp(
          0.0,
          1.0,
        ) ??
        0.0;
    if (strength < 0.01) return const SizedBox.shrink();
    final fadeMs =
        ((grade is Map ? grade['top_shadow_fade_ms'] : null) as num?)
            ?.toInt()
            .clamp(0, 2500) ??
        0;
    final clipStartMs = clip?.startMs ?? 0;
    return Positioned.fill(
      child: IgnorePointer(
        child: ValueListenableBuilder<int>(
          valueListenable: _playbackMs,
          builder: (_, ms, _) {
            final local = (ms - clipStartMs).clamp(0, 1 << 30);
            final fade = fadeMs <= 0 ? 1.0 : (local / fadeMs).clamp(0.0, 1.0);
            final s = strength * fade;
            if (s < 0.01) return const SizedBox.shrink();
            return LayoutBuilder(
              builder: (context, box) {
                final h = box.maxHeight;
                if (!h.isFinite || h <= 0) return const SizedBox.shrink();
                // ~22% tinggi dari atas (mirip geq bake).
                final band = h * 0.22;
                return Align(
                  alignment: Alignment.topCenter,
                  child: SizedBox(
                    width: double.infinity,
                    height: band,
                    child: DecoratedBox(
                      decoration: BoxDecoration(
                        gradient: LinearGradient(
                          begin: Alignment.topCenter,
                          end: Alignment.bottomCenter,
                          colors: [
                            Colors.black.withValues(alpha: 0.92 * s),
                            Colors.black.withValues(alpha: 0.55 * s),
                            Colors.black.withValues(alpha: 0.18 * s),
                            Colors.black.withValues(alpha: 0.0),
                          ],
                          stops: const [0.0, 0.35, 0.7, 1.0],
                        ),
                      ),
                    ),
                  ),
                );
              },
            );
          },
        ),
      ),
    );
  }

  /// Panel gelap sisi caption — timing asymmetric (ukur ref):
  /// kiri: teks dulu → shadow lag 380ms + wipe 1000ms; kanan: shadow lead 220ms + wipe 900ms.
  Widget _buildTextSideShadowOverlay(Clip? clip, MotionTextLayout? textLayout) {
    if (_motionBaseUrl != null && _motionBaseUrl!.isNotEmpty) {
      return const SizedBox.shrink();
    }
    final raw = clip?.motionSpec?['clip_style'];
    final grade = raw is Map ? raw['grade'] : null;
    final strength =
        ((grade is Map ? grade['text_side_shadow'] : null) as num?)
            ?.toDouble()
            .clamp(0.0, 1.0) ??
        0.0;
    if (strength < 0.01) return const SizedBox.shrink();
    final ty = raw is Map ? raw['typography'] : null;
    final align =
        ((ty is Map ? ty['align'] : null) as String?)?.toLowerCase() ?? 'auto';
    final faceCx = textLayout?.faceCx;
    final defaultRight = switch (align) {
      'right' => true,
      'left' => false,
      'auto' when faceCx != null && faceCx <= 0.48 => true,
      'auto' when faceCx != null && faceCx >= 0.52 => false,
      'center' => null,
      _ => false,
    };
    if (defaultRight == null && align == 'center') {
      return const SizedBox.shrink();
    }
    final clipStart = clip?.startMs ?? 0;
    final pages =
        textLayout?.elements
            .where((e) => e.kind == 'caption')
            .expand((e) => e.pages)
            .where((p) => p.startMs >= 4500) // opening pakai top_shadow
            .toList() ??
        const <CaptionPageLayout>[];

    Widget panel(bool onRight, double amp, double w, double h) {
      if (amp < 0.01) return const SizedBox.shrink();
      final band = w * 0.42 * amp;
      final a = strength * amp;
      return Align(
        alignment: onRight ? Alignment.centerRight : Alignment.centerLeft,
        child: SizedBox(
          width: band,
          height: h,
          child: DecoratedBox(
            decoration: BoxDecoration(
              gradient: LinearGradient(
                begin: onRight ? Alignment.centerRight : Alignment.centerLeft,
                end: onRight ? Alignment.centerLeft : Alignment.centerRight,
                colors: [
                  Colors.black.withValues(alpha: (0.92 * a).clamp(0.0, 1.0)),
                  Colors.black.withValues(alpha: (0.58 * a).clamp(0.0, 1.0)),
                  Colors.black.withValues(alpha: (0.22 * a).clamp(0.0, 1.0)),
                  Colors.black.withValues(alpha: 0.0),
                ],
                stops: const [0.0, 0.35, 0.7, 1.0],
              ),
            ),
          ),
        ),
      );
    }

    return Positioned.fill(
      child: IgnorePointer(
        child: ValueListenableBuilder<int>(
          valueListenable: _playbackMs,
          builder: (context, ms, _) {
            final rel = ms - clipStart;
            var ampL = 0.0;
            var ampR = 0.0;
            for (final p in pages) {
              final onRight = p.x >= 0.5
                  ? true
                  : p.x <= 0.4
                  ? false
                  : (defaultRight ?? false);
              // Kiri: teks dulu (+220). Kanan: shadow dulu (-320).
              final start = onRight ? p.startMs - 220 : p.startMs + 380;
              final wipe = onRight ? 900.0 : 1000.0;
              final end = p.endMs;
              if (rel < start || rel > end) continue;
              final into = ((rel - start) / wipe).clamp(0.0, 1.0);
              final out = rel > end - 400
                  ? ((end - rel) / 400.0).clamp(0.0, 1.0)
                  : 1.0;
              final a = into * out;
              if (onRight) {
                ampR = math.max(ampR, a);
              } else {
                ampL = math.max(ampL, a);
              }
            }
            if (pages.isEmpty) {
              if (defaultRight == true) {
                ampR = 1.0;
              } else {
                ampL = 1.0;
              }
            }
            if (ampL < 0.01 && ampR < 0.01) return const SizedBox.shrink();
            return LayoutBuilder(
              builder: (context, box) {
                final w = box.maxWidth;
                final h = box.maxHeight;
                if (!w.isFinite || !h.isFinite || w <= 0 || h <= 0) {
                  return const SizedBox.shrink();
                }
                return Stack(
                  fit: StackFit.expand,
                  children: [panel(false, ampL, w, h), panel(true, ampR, w, h)],
                );
              },
            );
          },
        ),
      ),
    );
  }

  /// Vignette kiri–kanan simetris dari `clip_style.grade.side_vignette`.
  /// Rampa mulai ~22% dari tiap tepi; skip bila bake motion-base sudah memuat grade.
  Widget _buildSideVignetteOverlay(Clip? clip) {
    if (_motionBaseUrl != null && _motionBaseUrl!.isNotEmpty) {
      return const SizedBox.shrink();
    }
    final raw = clip?.motionSpec?['clip_style'];
    final grade = raw is Map ? raw['grade'] : null;
    final strength =
        ((grade is Map ? grade['side_vignette'] : null) as num?)
            ?.toDouble()
            .clamp(0.0, 1.0) ??
        0.0;
    if (strength < 0.01) return const SizedBox.shrink();
    return Positioned.fill(
      child: IgnorePointer(
        child: LayoutBuilder(
          builder: (context, box) {
            final w = box.maxWidth;
            if (!w.isFinite || w <= 0) return const SizedBox.shrink();
            // Rumus terukur: 1 - edge*clip((|x-0.5|-0.28)/0.22,0,1)^1.3
            return DecoratedBox(
              decoration: BoxDecoration(
                gradient: vignetteGradient(edge: strength),
              ),
            );
          },
        ),
      ),
    );
  }

  /// Badge GRID di pojok preview (Live & Bake) — tap → tab Angle.
  Widget _buildGridMarkerOverlay(Clip? clip) {
    final timelineMedia = TimelineMedia.fromEditSpec(clip?.editSpec);
    return Positioned(
      top: 8,
      left: 8,
      child: ValueListenableBuilder<int>(
        valueListenable: _playbackMs,
        builder: (_, ms, _) {
          final angle = _liveAngleAt(_angles, ms);
          final gridMedia = TimelineMedia.activeAt(timelineMedia, ms);
          final aiSplit = ClipAngle.splitMoments(
            clip?.motionSpec,
            clip?.startMs ?? 0,
          ).any((m) => ms >= m.$1 && ms < m.$2);
          final label = gridMedia?.mode == 'grid'
              ? 'GRID · B-roll'
              : (angle?.split == true
                    ? 'GRID · Split angle'
                    : (aiSplit || _templateHasGrid ? 'GRID · Template' : null));
          if (label == null) return const SizedBox.shrink();
          return Material(
            color: const Color(0xE6F59E0B),
            borderRadius: BorderRadius.circular(4),
            child: InkWell(
              onTap: () => setState(() {
                _activeTabIndex = _angleTab;
                _showToolPanel = true;
                _angleEditPanel = 0;
              }),
              borderRadius: BorderRadius.circular(4),
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 3),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    const Icon(
                      Icons.grid_view_rounded,
                      size: 11,
                      color: Colors.black87,
                    ),
                    const SizedBox(width: 4),
                    Text(
                      label,
                      style: const TextStyle(
                        color: Colors.black87,
                        fontSize: 10,
                        fontWeight: FontWeight.w800,
                      ),
                    ),
                  ],
                ),
              ),
            ),
          );
        },
      ),
    );
  }

  /// Kilatan + blur Live (≈ flash_blur bake). IgnorePointer agar drag teks tetap.
  Widget _buildFlashBlurLiveOverlay(Clip? clip) {
    if (clip == null || !_isMotionMode(clip)) {
      return const SizedBox.shrink();
    }
    final sampler = FlashBlurSampler(clip.motionSpec);
    return Positioned.fill(
      child: IgnorePointer(
        child: ValueListenableBuilder<int>(
          valueListenable: _playbackMs,
          builder: (_, ms, _) {
            final s = sampler.sampleAt(ms - clip.startMs);
            if (!s.isActive) return const SizedBox.shrink();
            final color = s.portrait ? const Color(0xFFFFE8D0) : Colors.white;
            Widget layer = ColoredBox(
              color: color.withValues(alpha: s.flash.clamp(0.0, 0.85)),
            );
            if (s.blurSigma > 0.5) {
              layer = ImageFiltered(
                imageFilter: ui.ImageFilter.blur(
                  sigmaX: s.blurSigma * 0.35,
                  sigmaY: s.blurSigma * 0.35,
                ),
                child: layer,
              );
            }
            return layer;
          },
        ),
      ),
    );
  }

  /// Badge FLASH seperti GRID — tap = pilih template / toggle di playhead.
  Widget _buildFlashBlurMarkerOverlay(Clip? clip) {
    if (clip == null || !_isMotionMode(clip)) {
      return const SizedBox.shrink();
    }
    return Positioned(
      top: 8,
      right: 8,
      child: ValueListenableBuilder<int>(
        valueListenable: _playbackMs,
        builder: (_, ms, _) {
          final rel = ms - clip.startMs;
          final moments = FlashBlurMomentView.fromMotionSpec(clip.motionSpec);
          FlashBlurMomentView? near;
          for (final m in moments) {
            if ((rel - m.atMs).abs() <= 400) {
              near = m;
              break;
            }
          }
          // Chip hanya saat playhead dekat momen; saran/aktif dikelola di timeline.
          final hit = near;
          if (hit == null) return const SizedBox.shrink();
          final label = hit.enabled
              ? 'FLASH · ${hit.template.label}'
              : 'FLASH AI · saran';
          return Material(
            color: hit.enabled
                ? const Color(0xE6A78BFA)
                : const Color(0xE64B5563),
            borderRadius: BorderRadius.circular(4),
            child: InkWell(
              onTap: () => _showFlashBlurGenerator(clip, atMs: hit.atMs),
              borderRadius: BorderRadius.circular(4),
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 3),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    const Icon(
                      Icons.flash_on_rounded,
                      size: 11,
                      color: Colors.white,
                    ),
                    const SizedBox(width: 4),
                    Text(
                      label,
                      style: const TextStyle(
                        color: Colors.white,
                        fontSize: 10,
                        fontWeight: FontWeight.w800,
                      ),
                    ),
                  ],
                ),
              ),
            ),
          );
        },
      ),
    );
  }

  Future<void> _showFlashBlurGenerator(Clip clip, {int? atMs}) async {
    final rel = (atMs ?? (_playbackMs.value - clip.startMs)).clamp(
      0,
      clip.durationMs,
    );
    final moments = FlashBlurMomentView.fromMotionSpec(clip.motionSpec);
    FlashBlurMomentView? near;
    for (final m in moments) {
      if ((m.atMs - rel).abs() <= 120) {
        near = m;
        break;
      }
    }
    // Fallback: momen terdekat playhead (chip overlay).
    if (near == null && atMs == null) {
      for (final m in moments) {
        if ((m.atMs - rel).abs() <= 400) {
          near = m;
          break;
        }
      }
    }
    if (!mounted) return;
    final targetMs = near?.atMs ?? rel;
    final choice = await showModalBottomSheet<String>(
      context: context,
      backgroundColor: CfColors.surfaceHigh,
      builder: (ctx) {
        return SafeArea(
          child: Padding(
            padding: const EdgeInsets.fromLTRB(16, 12, 16, 20),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                const Text(
                  'Jenis Flash',
                  style: TextStyle(
                    color: CfColors.textPrimary,
                    fontWeight: FontWeight.w800,
                    fontSize: 15,
                  ),
                ),
                const SizedBox(height: 4),
                Text(
                  near == null
                      ? 'Tambah di ${(rel / 1000).toStringAsFixed(1)}s'
                      : 'Momen ${(near.atMs / 1000).toStringAsFixed(1)}s — '
                            '${near.enabled ? 'aktif' : 'saran AI'}'
                            '${near.enabled ? ' · ${near.template.label}' : ''}',
                  style: const TextStyle(
                    color: CfColors.textSecondary,
                    fontSize: 12,
                  ),
                ),
                const SizedBox(height: 12),
                for (final t in FlashBlurTemplate.values)
                  ListTile(
                    dense: true,
                    selected: near?.template == t,
                    selectedTileColor: const Color(0x22A78BFA),
                    leading: Icon(
                      t == FlashBlurTemplate.portraitFlash
                          ? Icons.wb_sunny_outlined
                          : Icons.flash_on_rounded,
                      color: const Color(0xFFA78BFA),
                      size: 18,
                    ),
                    title: Text(
                      t.label,
                      style: const TextStyle(color: CfColors.textPrimary),
                    ),
                    subtitle: Text(
                      t.hint,
                      style: const TextStyle(
                        color: CfColors.textSecondary,
                        fontSize: 11,
                      ),
                    ),
                    trailing: near?.template == t
                        ? const Icon(
                            Icons.check_rounded,
                            size: 18,
                            color: Color(0xFFA78BFA),
                          )
                        : null,
                    onTap: () => Navigator.pop(ctx, t.id),
                  ),
                if (near != null) ...[
                  ListTile(
                    dense: true,
                    leading: Icon(
                      near.enabled
                          ? Icons.visibility_off_outlined
                          : Icons.visibility_outlined,
                      color: CfColors.textSecondary,
                      size: 18,
                    ),
                    title: Text(
                      near.enabled
                          ? 'Nonaktifkan (jadi saran)'
                          : 'Aktifkan tanpa ganti jenis',
                      style: const TextStyle(color: CfColors.textPrimary),
                    ),
                    onTap: () => Navigator.pop(ctx, 'toggle'),
                  ),
                  ListTile(
                    dense: true,
                    leading: const Icon(
                      Icons.delete_outline,
                      color: Colors.redAccent,
                      size: 18,
                    ),
                    title: const Text(
                      'Hapus Flash',
                      style: TextStyle(color: Colors.redAccent),
                    ),
                    onTap: () => Navigator.pop(ctx, 'delete'),
                  ),
                ],
              ],
            ),
          ),
        );
      },
    );
    if (choice == null || !mounted) return;
    final raw = Map<String, dynamic>.from(clip.motionSpec ?? {});
    Map<String, dynamic> next;
    if (choice == 'toggle') {
      next = toggleFlashBlurAt(raw, targetMs);
    } else if (choice == 'delete') {
      next = removeFlashBlurAt(raw, targetMs);
    } else {
      final tpl =
          FlashBlurTemplateX.tryParse(choice) ?? FlashBlurTemplate.flashBlur;
      // Pilih jenis = acc + ganti template.
      next = upsertFlashBlurMoment(raw, tpl, targetMs, enabled: true);
    }
    final updated = clip.copyWith(motionSpec: next);
    setState(() => _currentClip = updated);
    _markBakeStale();
    await _editCtl.enqueueAndFlush(clip.id, {
      'motion_spec': next,
    }, invalidate: false);
  }

  Widget _buildPreviewPane({
    required String label,
    required IconData icon,
    required Widget child,
    Widget? trailing,
  }) {
    return Column(
      children: [
        SizedBox(
          height: 22,
          child: Row(
            children: [
              Icon(icon, size: 13, color: CfColors.textSecondary),
              const SizedBox(width: 4),
              Expanded(
                child: Text(
                  label,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(
                    color: CfColors.textSecondary,
                    fontSize: 11,
                    fontWeight: FontWeight.w600,
                  ),
                ),
              ),
              if (trailing != null) ...[const SizedBox(width: 2), trailing],
            ],
          ),
        ),
        const SizedBox(height: 4),
        Expanded(
          child: Center(
            child: AspectRatio(aspectRatio: 9 / 16, child: child),
          ),
        ),
      ],
    );
  }

  Widget _buildVideoPreviewContainer(Clip? clip) {
    final controller = _videoController;
    final textLayout = clip == null || !_isMotionMode(clip)
        ? null
        : ref.watch(motionTextLayoutProvider(clip.id)).value;
    final hasLockupCaption =
        textLayout?.elements.any((e) => e.kind == 'caption') ?? false;
    final hasMotionHook =
        textLayout?.elements.any((e) => e.kind == 'hook') ?? false;
    // Satu decoder: proxy + layer Flutter. Kamera dari motion_spec via Matrix4.
    const liveUsesBakedText = false;
    final mediaEnabled =
        _currentClip?.editSpec?['media_enabled'] as bool? ?? true;
    final timelineMedia = TimelineMedia.fromEditSpec(_currentClip?.editSpec);
    // Letterbox: tetap sample zoom motion, diterapkan di atas video 16:9 + blur.
    final cameraSampler = _isMotionMode(clip)
        ? MotionCameraSampler(clip?.motionSpec)
        : null;

    Widget wrapSpeaker(Widget video) {
      // Selalu GridSpeakerFrame (struktur tetap) — jangan mount/unmount di sekitar
      // HtmlElementView video web (assertion `_elements.contains`).
      return ValueListenableBuilder<int>(
        valueListenable: _playbackMs,
        builder: (_, ms, child) {
          final m = TimelineMedia.activeAt(timelineMedia, ms);
          final grid = m != null && m.mode == 'grid' && !liveUsesBakedText;
          return GridSpeakerFrame(media: grid ? m : null, child: child!);
        },
        child: video,
      );
    }

    final flashSampler = _isMotionMode(clip)
        ? FlashBlurSampler(clip?.motionSpec)
        : null;

    Widget wrapCamera(Widget video) {
      if (cameraSampler == null) return video;
      final clipStart = clip?.startMs ?? 0;
      return ValueListenableBuilder<int>(
        valueListenable: _playbackMs,
        builder: (_, ms, child) {
          final angle = _liveAngleAt(_angles, ms);
          // Saat edit angle manual, framing angle menang; selain itu kamera MotionPlan.
          if (angle != null && (_isAngleTab || _angleDirty)) {
            return child!;
          }
          // Beat times di motion_spec = relatif awal klip (sama strip Beats Motion).
          final cam = cameraSampler.sampleAt(ms - clipStart);
          final fb = flashSampler?.sampleAt(ms - clipStart);
          final zoom = (cam.zoom + (fb?.zoomDelta ?? 0)).clamp(1.0, 2.5);
          Widget out = child!;
          if (cam.tiltRad.abs() > 0.001) {
            out = Transform.rotate(angle: cam.tiltRad, child: out);
          }
          if (zoom <= 1.001 && cam.focusX == 0.5 && cam.focusY == 0.5) {
            return out;
          }
          return CanvasZoomPan(zoom: zoom, focus: cam.focus, child: out);
        },
        child: video,
      );
    }

    return Center(
      child: AspectRatio(
        aspectRatio: 9 / 16,
        child: Container(
          decoration: BoxDecoration(
            color: CfColors.surfaceRaised,
            borderRadius: CfRadius.bMd,
            border: Border.all(color: CfColors.border),
          ),
          child: ClipRRect(
            borderRadius: CfRadius.bMd,
            child: Stack(
              fit: StackFit.expand,
              children: [
                if (controller != null && controller.value.isInitialized)
                  wrapSpeaker(
                    wrapCamera(
                      ValueListenableBuilder<int>(
                        valueListenable: _playbackMs,
                        builder: (_, ms, _) => TimelineEffectLayer(
                          active: TimelineEffect.activeAt(
                            _currentClip?.editSpec,
                            ms,
                          ),
                          child: _buildVideoLayer(controller, ms),
                        ),
                      ),
                    ),
                  )
                else if (_isPlayerLoading)
                  const Center(
                    child: CircularProgressIndicator(color: CfColors.brand),
                  )
                else
                  const Center(
                    child: Icon(
                      LucideIcons.film,
                      size: 48,
                      color: CfColors.textTertiary,
                    ),
                  ),

                // Media live di atas proxy (semua mode).
                if (mediaEnabled)
                  Positioned.fill(
                    child: IgnorePointer(
                      child: ValueListenableBuilder<int>(
                        valueListenable: _playbackMs,
                        builder: (_, ms, _) {
                          final m = TimelineMedia.activeAt(timelineMedia, ms);
                          if (m == null) return const SizedBox.shrink();
                          return MediaLiveLayer(
                            // Key stabil per file agar geser/zoom/crop tidak dispose & reload VideoPlayerController.
                            key: ValueKey('${m.id}_${m.file}_${m.mode}'),
                            media: m,
                            mediaHost: _mediaHost,
                            clipId: clip?.id ?? _currentClip?.id,
                            followPositionMs: _playbackMs,
                            followPlaying: _isPlaying,
                            assetBaked: false,
                          );
                        },
                      ),
                    ),
                  ),

                // Lencana elemen yang hanya perkiraan di Live (bukan FFmpeg).
                Positioned(
                  top: 8,
                  right: 8,
                  child: ValueListenableBuilder<int>(
                    valueListenable: _playbackMs,
                    builder: (_, ms, _) {
                      final m = TimelineMedia.activeAt(timelineMedia, ms);
                      final behind = m?.mode == 'behind';
                      final rawStyle = clip?.motionSpec?['clip_style'];
                      final typo = rawStyle is Map
                          ? rawStyle['typography']
                          : null;
                      final captionBehind =
                          typo is Map && typo['caption_behind'] == true;
                      final tl = _currentClip?.editSpec?['timeline_segments'];
                      final audio = tl is Map ? tl['audio'] : null;
                      final hasSfx = audio is List && audio.isNotEmpty;
                      if (!behind && !captionBehind && !hasSfx) {
                        return const SizedBox.shrink();
                      }
                      return Column(
                        crossAxisAlignment: CrossAxisAlignment.end,
                        children: [
                          if (behind || captionBehind)
                            const _ApproxBadge(label: 'behind ≈'),
                          if ((behind || captionBehind) && hasSfx)
                            const SizedBox(height: 4),
                          if (hasSfx) const _ApproxBadge(label: 'sfx ≈'),
                        ],
                      );
                    },
                  ),
                ),

                // Shadow kanan Poins / vignette kiri-kanan (di bawah teks motion).
                _buildRightShadowOverlay(clip),
                _buildTopShadowOverlay(clip),
                _buildTextSideShadowOverlay(clip, textLayout),
                _buildSideVignetteOverlay(clip),

                // Penanda GRID/Split saat playhead di momen template atau angle split / B-roll grid.
                _buildGridMarkerOverlay(clip),
                // Flash-blur Live ≈ bake (kilatan + blur singkat).
                _buildFlashBlurLiveOverlay(clip),
                _buildFlashBlurMarkerOverlay(clip),

                // Watermark teks (sudut) dan/atau embed PNG MotionKlip (timeline).
                if (_showWatermark &&
                    (_watermarkType == 'Text' ||
                        _watermarkType == 'Logo + Text') &&
                    _watermarkText.trim().isNotEmpty)
                  Positioned(
                    top: 14,
                    left: 14,
                    child: Stack(
                      children: [
                        if (_watermarkOutlinePx > 0)
                          Text(
                            _watermarkText,
                            style: TextStyle(
                              fontSize: 11,
                              fontWeight: FontWeight.bold,
                              foreground: Paint()
                                ..style = PaintingStyle.stroke
                                ..strokeWidth = _watermarkOutlinePx.toDouble()
                                ..color = Colors.black,
                            ),
                          ),
                        Text(
                          _watermarkText,
                          style: const TextStyle(
                            color: Colors.white,
                            fontSize: 11,
                            fontWeight: FontWeight.bold,
                          ),
                        ),
                      ],
                    ),
                  ),
                if (clip != null && _showFlutterWatermarkOverlay)
                  Positioned.fill(
                    child: IgnorePointer(
                      child: _buildWatermarkOverlayLayer(clip),
                    ),
                  ),

                // Hook Headline Visual Banner
                if (!liveUsesBakedText &&
                    _showHeadline &&
                    !hasMotionHook &&
                    _headlineController.text.trim().isNotEmpty)
                  Positioned(
                    top: 42,
                    left: 14,
                    right: 14,
                    child: Align(
                      alignment: _getTextAlignment(),
                      child: _buildHookBannerOverlay(_headlineController.text),
                    ),
                  ),

                // Dynamic Karaoke Subtitle Animasi CapCut (Sinkron dengan CaptionOverride dari ReviewScreen!)
                if (!liveUsesBakedText &&
                    _showCaptions &&
                    clip != null &&
                    !hasLockupCaption)
                  () {
                    final transcriptAsync = ref.watch(
                      clipTranscriptProvider(clip.id),
                    );
                    final rawWords = transcriptAsync.value ?? [];
                    final captionsAsync = ref.watch(
                      clipCaptionsProvider(clip.id),
                    );
                    final overrides =
                        captionsAsync.value?.editSpec.overrides ??
                        ((clip.editSpec?['captions']?['overrides']
                                    as List<dynamic>?) ??
                                [])
                            .map(
                              (o) => CaptionOverride.fromJson(
                                o as Map<String, dynamic>,
                              ),
                            )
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
                      for (final ins in overrides.where(
                        (ov) =>
                            ov.afterIdx == w.idx &&
                            ov.text != null &&
                            ov.text!.isNotEmpty,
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
                              word: 'sering banget',
                            ),
                            TranscriptWord(
                              idx: 1,
                              startMs: clip.startMs + 600,
                              endMs: clip.startMs + 1200,
                              word: 'dengar istilah',
                            ),
                            TranscriptWord(
                              idx: 2,
                              startMs: clip.startMs + 1200,
                              endMs: clip.startMs + 1800,
                              word: 'clipper',
                            ),
                          ];

                    final overlay = RepaintBoundary(
                      child: ValueListenableBuilder<int>(
                        valueListenable: _playbackMs,
                        builder: (context, ms, _) => CapCutCaptionOverlay(
                          words: displayWords,
                          currentPlaybackMs: ms,
                          style: _captionPreset,
                          activeColorHex: _captionActiveColor,
                          fontFamily: _selectedFont,
                          isUppercase: _captionUppercase,
                          fontSize: _captionFontSize,
                          animationType: _captionAnimation,
                        ),
                      ),
                    );
                    // Ukuran caption dirancang untuk kanvas setinggi 460 px.
                    return Positioned.fill(
                      child: LayoutBuilder(
                        builder: (context, box) {
                          final h = box.maxHeight;
                          final w = box.maxWidth;
                          if (!w.isFinite || !h.isFinite || w <= 0 || h <= 0) {
                            return const SizedBox.shrink();
                          }
                          final k = h / 460;
                          final s = k.clamp(0.6, 2.5);
                          final topLo = 60.0 * k;
                          final topHi = math.max(topLo, h - 50 * k);
                          final captionW = math.max(0.0, (w - 24) / s);
                          return Stack(
                            children: [
                              Positioned(
                                top: (h * _captionPositionY - 20 * k).clamp(
                                  topLo,
                                  topHi,
                                ),
                                left: 0,
                                right: 0,
                                child: Center(
                                  child: Transform.scale(
                                    scale: s,
                                    alignment: Alignment.topCenter,
                                    child: SizedBox(
                                      width: captionW,
                                      child: Center(child: overlay),
                                    ),
                                  ),
                                ),
                              ),
                            ],
                          );
                        },
                      ),
                    );
                  }(),

                // Timer Bar di Atas Kanvas
                if (_showTimerBar && clip != null)
                  Positioned(
                    top: 0,
                    left: 0,
                    right: 0,
                    child: ValueListenableBuilder<int>(
                      valueListenable: _playbackMs,
                      builder: (context, ms, _) => LinearProgressIndicator(
                        value: _getClipProgress(clip, ms),
                        backgroundColor: Colors.white.withValues(alpha: 0.2),
                        valueColor: const AlwaysStoppedAnimation<Color>(
                          Color(0xFF3B82F6),
                        ),
                        minHeight: 3,
                      ),
                    ),
                  ),

                // Teks motion digambar Flutter (parity export lewat text-layout + edit_spec).
                if (clip != null && textLayout != null)
                  Positioned.fill(
                    child: IgnorePointer(
                      ignoring: _isAngleTab,
                      child: _buildMotionTextLayer(
                        clip,
                        textLayout,
                        chromeOnly: false,
                      ),
                    ),
                  ),

                if (_isAngleTab &&
                    controller != null &&
                    controller.value.isInitialized)
                  Positioned.fill(child: _buildAngleGestureLayer(controller)),

                if (_showSafeZone)
                  Positioned.fill(
                    child: IgnorePointer(
                      child: LayoutBuilder(
                        builder: (context, c) {
                          final h = c.maxHeight;
                          final w = c.maxWidth;
                          final topH = h * 0.11;
                          final botH = h * 0.22;
                          final rightW = w * 0.17;
                          final danger = Colors.redAccent.withValues(alpha: 0.16);
                          final guide = CfColors.brand.withValues(alpha: 0.55);
                          return Stack(
                            children: [
                              Positioned(
                                top: 0,
                                left: 0,
                                right: 0,
                                height: topH,
                                child: ColoredBox(color: danger),
                              ),
                              Positioned(
                                bottom: 0,
                                left: 0,
                                right: 0,
                                height: botH,
                                child: ColoredBox(color: danger),
                              ),
                              Positioned(
                                top: topH,
                                bottom: botH,
                                right: 0,
                                width: rightW,
                                child: ColoredBox(color: danger),
                              ),
                              Positioned(
                                top: topH,
                                bottom: botH,
                                left: w * 0.05,
                                right: rightW,
                                child: Container(
                                  decoration: BoxDecoration(
                                    border: Border.all(color: guide, width: 1),
                                  ),
                                  child: Align(
                                    alignment: Alignment.topLeft,
                                    child: Container(
                                      padding: const EdgeInsets.symmetric(
                                        horizontal: 5,
                                        vertical: 2,
                                      ),
                                      color: Colors.black54,
                                      child: const Text(
                                        'SAFE ZONE 9:16',
                                        style: TextStyle(
                                          color: CfColors.brand,
                                          fontSize: 8.5,
                                          fontWeight: FontWeight.w700,
                                          letterSpacing: 0.5,
                                        ),
                                      ),
                                    ),
                                  ),
                                ),
                              ),
                            ],
                          );
                        },
                      ),
                    ),
                  ),
              ],
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildHookBannerOverlay(String rawText) {
    final text = _formatTextCase(rawText);
    switch (_hookTemplate) {
      case 'blocky_fill':
        return Container(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
          decoration: BoxDecoration(
            color: const Color(0xFFD4FF00),
            borderRadius: BorderRadius.circular(4),
          ),
          child: Text(
            text.toUpperCase(),
            textAlign: _getTextAlign(),
            style: TextStyle(
              color: Colors.black,
              fontSize: 13,
              fontWeight: FontWeight.w900,
              fontFamily: _selectedFont,
            ),
          ),
        );
      case 'classy':
        return Text(
          text,
          textAlign: _getTextAlign(),
          style: TextStyle(
            color: const Color(0xFF22C55E),
            fontSize: 14,
            fontWeight: FontWeight.w800,
            fontFamily: _selectedFont,
            shadows: const [Shadow(blurRadius: 8, color: Colors.black)],
          ),
        );
      case 'classy_2':
      case 'meme_style':
        return Container(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
          decoration: BoxDecoration(
            color: const Color(0xFF22C55E),
            borderRadius: BorderRadius.circular(4),
          ),
          child: Text(
            text.toUpperCase(),
            textAlign: _getTextAlign(),
            style: TextStyle(
              color: Colors.black,
              fontSize: 13,
              fontWeight: FontWeight.w900,
              fontFamily: _selectedFont,
            ),
          ),
        );
      case 'netflix':
      case 'news':
        final barColor = _hookTemplate == 'netflix'
            ? const Color(0xFFE50914)
            : const Color(0xFF22C55E);
        return Container(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 5),
          decoration: BoxDecoration(
            color: Colors.black.withValues(alpha: 0.78),
            borderRadius: BorderRadius.circular(4),
          ),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              Container(width: 4, height: 16, color: barColor),
              const SizedBox(width: 8),
              Flexible(
                child: Text(
                  text,
                  textAlign: _getTextAlign(),
                  style: TextStyle(
                    color: Colors.white,
                    fontSize: 13,
                    fontWeight: FontWeight.bold,
                    fontFamily: _selectedFont,
                  ),
                ),
              ),
            ],
          ),
        );
      case 'meme_barat':
      default:
        return Text(
          text.toUpperCase(),
          textAlign: _getTextAlign(),
          style: TextStyle(
            color: const Color(0xFF22C55E),
            fontSize: 14,
            fontWeight: FontWeight.w900,
            fontFamily: _selectedFont,
            shadows: const [Shadow(blurRadius: 4, color: Colors.black)],
          ),
        );
    }
  }

  double _getClipProgress(Clip clip, int playbackMs) {
    final cur = playbackMs - clip.startMs;
    final dur = clip.durationMs;
    if (dur <= 0) return 0.0;
    return (cur / dur).clamp(0.0, 1.0);
  }

  Alignment _getTextAlignment() {
    switch (_selectedAlignIndex) {
      case 0:
        return Alignment.centerLeft;
      case 1:
        return Alignment.center;
      case 2:
        return Alignment.centerRight;
      default:
        return Alignment.center;
    }
  }

  TextAlign _getTextAlign() {
    switch (_selectedAlignIndex) {
      case 0:
        return TextAlign.left;
      case 1:
        return TextAlign.center;
      case 2:
        return TextAlign.right;
      default:
        return TextAlign.center;
    }
  }

  String _formatTextCase(String text) {
    switch (_selectedCaseIndex) {
      case 1:
        return text.toUpperCase();
      case 2:
        return text.toLowerCase();
      default:
        return text;
    }
  }

  Widget _buildPlaybackControlBar(Clip? clip) {
    final durSec = ((clip?.durationMs ?? 30000) / 1000).floor();

    return Container(
      padding: const EdgeInsets.symmetric(horizontal: CfSpace.s3),
      height: 46,
      color: CfColors.bg,
      child: Row(
        children: [
          InkWell(
            onTap: _togglePlayPause,
            borderRadius: BorderRadius.circular(20),
            child: Container(
              width: 34,
              height: 34,
              decoration: BoxDecoration(
                color: CfColors.surfaceRaised,
                shape: BoxShape.circle,
                border: Border.all(color: CfColors.border),
              ),
              child: Icon(
                _isPlaying ? LucideIcons.pause : LucideIcons.play,
                color: CfColors.textPrimary,
                size: 16,
              ),
            ),
          ),
          const SizedBox(width: 8),
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 5),
            decoration: BoxDecoration(
              color: CfColors.surfaceRaised,
              borderRadius: BorderRadius.circular(16),
              border: Border.all(color: CfColors.border),
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                const Icon(
                  LucideIcons.clock,
                  size: 12,
                  color: Color(0xFF3B82F6),
                ),
                const SizedBox(width: 5),
                ValueListenableBuilder<int>(
                  valueListenable: _playbackMs,
                  builder: (context, ms, _) {
                    // Waktu relatif awal klip (bukan posisi absolut video sumber)
                    final curSec = ((ms - (clip?.startMs ?? 0)) / 1000)
                        .floor()
                        .clamp(0, durSec);
                    return Text(
                      '${_formatDuration(curSec)} / ${_formatDuration(durSec)}',
                      style: const TextStyle(
                        color: CfColors.textPrimary,
                        fontSize: 11,
                        fontWeight: FontWeight.w600,
                        fontFamily: 'monospace',
                      ),
                    );
                  },
                ),
              ],
            ),
          ),
          const SizedBox(width: 8),
          Expanded(
            child: Row(
              children: [
                const Icon(
                  LucideIcons.circle,
                  size: 7,
                  color: Color(0xFF3B82F6),
                ),
                const SizedBox(width: 5),
                Expanded(
                  child: Text(
                    '${_presetDisplayName(_captionPreset)} • ${_hookTemplateDisplayName(_hookTemplate)}',
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(
                      color: CfColors.textSecondary,
                      fontSize: 12,
                      fontWeight: FontWeight.w500,
                    ),
                  ),
                ),
              ],
            ),
          ),
          IconButton(
            icon: const Icon(
              LucideIcons.rotateCcw,
              color: CfColors.textSecondary,
              size: 16,
            ),
            tooltip: 'Ulang dari awal klip',
            onPressed: _replayClip,
          ),
          IconButton(
            icon: const Icon(
              LucideIcons.maximize2,
              color: CfColors.textSecondary,
              size: 16,
            ),
            tooltip: 'Buka preview layar penuh',
            onPressed: () => _openFullPreview(clip),
          ),
        ],
      ),
    );
  }

  String _formatDuration(int totalSeconds) {
    final m = totalSeconds ~/ 60;
    final s = totalSeconds % 60;
    return '${m.toString().padLeft(2, '0')}:${s.toString().padLeft(2, '0')}';
  }

  Widget _buildActiveToolPanel({required bool isDesktop}) {
    switch (_activeTabIndex) {
      case 0:
        return _buildFormatPanel(isDesktop);
      case 1:
        return _buildAudioPanel(isDesktop);
      case 2:
        return _buildTypographyPanel(isDesktop);
      case 3:
        return _buildFilterPanel(isDesktop);
      case 4:
        return _buildOverlayPanel(isDesktop);
      case 5:
        return _buildCaptionsPanel(isDesktop);
      case 6:
        final clip = _currentClip;
        if (clip == null) return _buildFormatPanel(isDesktop);
        return MediaPanel(
          clip: clip,
          timeline: _timelineCtl,
          mediaHost: _mediaHost,
          header: _panelHeader(
            clip.usesAssetSlots
                ? 'Slot aset AE (isi video Anda)'
                : 'Media & B-roll',
            isDesktop: isDesktop,
          ),
          onSeek: (ms) => _videoController?.seekTo(Duration(milliseconds: ms)),
        );
      case _angleTab:
        final clip = _currentClip;
        if (clip == null) return _buildFormatPanel(isDesktop);
        return ValueListenableBuilder<List<ClipAngle>>(
          valueListenable: _anglesLive,
          builder: (_, angles, _) => AnglePanel(
            clip: clip,
            angles: angles,
            playbackMs: _playbackMs,
            controller: _videoController,
            cropMode: _effectiveCropMode,
            header: _panelHeader('Angle Kamera', isDesktop: isDesktop),
            editPanel: _angleEditPanel,
            onEditPanel: (i) => setState(() => _angleEditPanel = i),
            editAngleId: _angleEditId,
            onClearEditAngleId: () => setState(() => _angleEditId = null),
            onChanged: (a) {
              if (a.isEmpty) _angleEditId = null;
              _setAngles(a);
            },
            onLiveChanged: (a) => _setAngles(a, live: true),
            onSeek: (ms) {
              final hook = _angles
                  .where((a) => a.id.startsWith('angle_hook_'))
                  .firstOrNull;
              final win = ClipAngle.resolveHookWindow(
                clip.editSpec,
                clip.startMs,
                clip.endMs,
              );
              // Seek ke blok Hook (sebelum IN) → kunci Grid Hook + video ke sumber.
              if (hook != null &&
                  win.prepend &&
                  ms >= hook.startMs &&
                  ms < hook.endMs) {
                setState(() => _angleEditId = hook.id);
                _playbackMs.value = ms;
                final off = (ms - hook.startMs).clamp(0, win.durationMs);
                _videoController?.seekTo(
                  Duration(milliseconds: win.srcStartMs + off),
                );
                return;
              }
              _videoController?.seekTo(Duration(milliseconds: ms));
              _playbackMs.value = ms;
            },
          ),
        );
      case _rangeTab:
        return _buildRangePanel(isDesktop);
      default:
        return _buildFormatPanel(isDesktop);
    }
  }

  Widget _buildRangePanel(bool isDesktop) {
    final clip = _currentClip;
    if (clip == null) return _buildFormatPanel(isDesktop);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        _panelHeader('Clip Range', isDesktop: isDesktop),
        Expanded(
          child: SingleChildScrollView(
            padding: const EdgeInsets.all(CfSpace.s4),
            child: ClipRangePanel(
              startMs: clip.startMs,
              endMs: clip.endMs,
              sourceDurationMs: _sourceDurationMsFor(clip),
              isSaving: _isTrimming,
              onPreviewSeek: (ms) {
                if (_previewBakeMode) {
                  setState(() => _previewBakeMode = false);
                  _syncLiveProxyVolume();
                }
                _playbackMs.value = ms;
                _videoController?.seekTo(Duration(milliseconds: ms));
              },
              onApplyRange: (s, e) => _handleTimelineTrim(clip, s, e),
            ),
          ),
        ),
      ],
    );
  }

  Widget _panelHeader(String title, {required bool isDesktop}) {
    return Container(
      padding: const EdgeInsets.symmetric(
        horizontal: CfSpace.s4,
        vertical: CfSpace.s2,
      ),
      decoration: const BoxDecoration(
        border: Border(bottom: BorderSide(color: CfColors.border)),
      ),
      child: Row(
        children: [
          IconButton(
            icon: const Icon(
              LucideIcons.x,
              color: CfColors.textPrimary,
              size: 20,
            ),
            tooltip: 'Tutup panel',
            onPressed: () => setState(() => _showToolPanel = false),
          ),
          Expanded(
            child: Text(
              title,
              textAlign: TextAlign.center,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: const TextStyle(
                color: CfColors.textPrimary,
                fontSize: 15,
                fontWeight: FontWeight.w600,
              ),
            ),
          ),
          IconButton(
            icon: const Icon(
              LucideIcons.check,
              color: CfColors.brand,
              size: 20,
            ),
            tooltip: 'Terapkan',
            onPressed: _handleApplySettings,
          ),
        ],
      ),
    );
  }

  Widget _buildFormatPanel(bool isDesktop) {
    final formats = [
      {
        'id': 'auto_frame',
        'title': 'Auto-Frame',
        'sub': 'AI Crop (9:16)',
        'icon': LucideIcons.smartphone,
      },
      {
        'id': 'gaming',
        'title': 'Gaming',
        'sub': 'Facecam + Game (9:16)',
        'icon': LucideIcons.gamepad2,
      },
      {
        'id': 'square',
        'title': '1:1',
        'sub': 'Kotak di kanvas 9:16',
        'icon': LucideIcons.square,
      },
      {
        'id': 'blur_bg',
        'title': 'Blur BG',
        'sub': '16:9 + latar blur',
        'icon': LucideIcons.sparkles,
      },
      {
        'id': 'white_bg',
        'title': 'White BG',
        'sub': '16:9 + latar putih',
        'icon': LucideIcons.square,
      },
      {
        'id': 'black_bg',
        'title': 'Black BG',
        'sub': '16:9 + latar hitam',
        'icon': LucideIcons.square,
      },
    ];

    return Column(
      children: [
        _panelHeader('Video Format', isDesktop: isDesktop),
        Expanded(
          child: ListView(
            padding: const EdgeInsets.all(CfSpace.s4),
            children: [
              GridView.builder(
                shrinkWrap: true,
                physics: const NeverScrollableScrollPhysics(),
                itemCount: formats.length,
                gridDelegate: const SliverGridDelegateWithFixedCrossAxisCount(
                  crossAxisCount: 2,
                  mainAxisSpacing: 10,
                  crossAxisSpacing: 10,
                  childAspectRatio: 1.55,
                ),
                itemBuilder: (ctx, i) {
                  final item = formats[i];
                  final isSelected = _selectedCropMode == item['id'];
                  return InkWell(
                    onTap: () => _setCropMode(item['id'] as String),
                    borderRadius: BorderRadius.circular(12),
                    child: Container(
                      padding: const EdgeInsets.all(12),
                      decoration: BoxDecoration(
                        color: isSelected
                            ? const Color(0xFF1E3A8A).withValues(alpha: 0.35)
                            : CfColors.surfaceRaised,
                        borderRadius: BorderRadius.circular(12),
                        border: Border.all(
                          color: isSelected
                              ? const Color(0xFF3B82F6)
                              : CfColors.border,
                          width: isSelected ? 1.8 : 1.0,
                        ),
                      ),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        mainAxisAlignment: MainAxisAlignment.spaceBetween,
                        children: [
                          Row(
                            mainAxisAlignment: MainAxisAlignment.spaceBetween,
                            children: [
                              Container(
                                padding: const EdgeInsets.all(6),
                                decoration: BoxDecoration(
                                  color: isSelected
                                      ? const Color(
                                          0xFF3B82F6,
                                        ).withValues(alpha: 0.2)
                                      : CfColors.surface,
                                  borderRadius: BorderRadius.circular(8),
                                ),
                                child: Icon(
                                  item['icon'] as IconData,
                                  size: 16,
                                  color: isSelected
                                      ? const Color(0xFF3B82F6)
                                      : CfColors.textSecondary,
                                ),
                              ),
                              Container(
                                width: 18,
                                height: 18,
                                decoration: BoxDecoration(
                                  shape: BoxShape.circle,
                                  color: isSelected
                                      ? const Color(0xFF3B82F6)
                                      : Colors.transparent,
                                  border: Border.all(
                                    color: isSelected
                                        ? const Color(0xFF3B82F6)
                                        : CfColors.textTertiary,
                                    width: 1.5,
                                  ),
                                ),
                                child: isSelected
                                    ? const Icon(
                                        LucideIcons.check,
                                        size: 11,
                                        color: Colors.white,
                                      )
                                    : null,
                              ),
                            ],
                          ),
                          Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Text(
                                item['title'] as String,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: const TextStyle(
                                  color: CfColors.textPrimary,
                                  fontSize: 13,
                                  fontWeight: FontWeight.bold,
                                ),
                              ),
                              const SizedBox(height: 2),
                              Text(
                                item['sub'] as String,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: TextStyle(
                                  color: isSelected
                                      ? const Color(0xFF60A5FA)
                                      : CfColors.textTertiary,
                                  fontSize: 11,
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
              if (_selectedCropMode == 'gaming') ...[
                const SizedBox(height: 18),
                _buildGamingCustomizeSection(),
              ],
            ],
          ),
        ),
      ],
    );
  }

  Widget _buildGamingCustomizeSection() {
    final g = _gamingLayout;
    Widget posChip(GamingFacePosition p) {
      final on = g.position == p;
      return ChoiceChip(
        label: Text(p.label, style: const TextStyle(fontSize: 11)),
        selected: on,
        onSelected: (_) => _setGamingLayout(g.copyWith(position: p)),
        selectedColor: const Color(0xFF1E3A8A),
        labelStyle: TextStyle(
          color: on ? const Color(0xFF93C5FD) : CfColors.textSecondary,
        ),
        backgroundColor: CfColors.surfaceRaised,
        side: BorderSide(color: on ? const Color(0xFF3B82F6) : CfColors.border),
        visualDensity: VisualDensity.compact,
      );
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const Text(
          'Customize Gaming',
          style: TextStyle(
            color: CfColors.textPrimary,
            fontSize: 13,
            fontWeight: FontWeight.w700,
          ),
        ),
        const SizedBox(height: 4),
        const Text(
          'Face cam + gameplay dari satu video. Geser garis di preview, '
          'atur angle tiap panel di tab Angle (seret / scroll zoom).',
          style: TextStyle(
            color: CfColors.textTertiary,
            fontSize: 11,
            height: 1.35,
          ),
        ),
        const SizedBox(height: 12),
        Text(
          'Posisi face cam',
          style: TextStyle(color: CfColors.textSecondary, fontSize: 11),
        ),
        const SizedBox(height: 6),
        Wrap(
          spacing: 6,
          runSpacing: 6,
          children: GamingFacePosition.values.map(posChip).toList(),
        ),
        const SizedBox(height: 14),
        Row(
          children: [
            Expanded(
              child: Text(
                'Ukuran face ${(g.clampedFaceFrac * 100).round()}%',
                style: const TextStyle(
                  color: CfColors.textSecondary,
                  fontSize: 11,
                ),
              ),
            ),
            TextButton(
              onPressed: () => _setGamingLayout(g.copyWith(faceFrac: 0.38)),
              child: const Text('Reset 38%', style: TextStyle(fontSize: 11)),
            ),
          ],
        ),
        Slider(
          value: g.clampedFaceFrac,
          min: GamingLayout.minFaceFrac,
          max: GamingLayout.maxFaceFrac,
          divisions: 33,
          activeColor: const Color(0xFF3B82F6),
          onChanged: (v) =>
              _setGamingLayout(g.copyWith(faceFrac: v), live: true),
          onChangeEnd: (v) => _setGamingLayout(g.copyWith(faceFrac: v)),
        ),
        const SizedBox(height: 4),
        Row(
          children: [
            Expanded(
              child: Text(
                'Celah ${g.gapPx.round()} px',
                style: const TextStyle(
                  color: CfColors.textSecondary,
                  fontSize: 11,
                ),
              ),
            ),
          ],
        ),
        Slider(
          value: g.gapPx.clamp(0, 12),
          min: 0,
          max: 12,
          divisions: 12,
          activeColor: const Color(0xFF3B82F6),
          onChanged: (v) => _setGamingLayout(g.copyWith(gapPx: v), live: true),
          onChangeEnd: (v) => _setGamingLayout(g.copyWith(gapPx: v)),
        ),
        const SizedBox(height: 8),
        const Text(
          'Mode transcript',
          style: TextStyle(color: CfColors.textSecondary, fontSize: 11),
        ),
        const SizedBox(height: 6),
        Wrap(
          spacing: 6,
          runSpacing: 6,
          children: [
            for (final m in GamingTranscriptMode.values)
              ChoiceChip(
                label: Text(m.label, style: const TextStyle(fontSize: 11)),
                selected: g.transcriptMode == m,
                // Selalu jalankan filter (meski mode sama) agar klip lama ikut dibersihkan.
                onSelected: (_) {
                  final next = g.copyWith(transcriptMode: m);
                  _gamingLayout = next;
                  final clip = _currentClip;
                  if (clip == null) return;
                  final spec = {
                    ...?clip.editSpec,
                    'crop_mode': 'gaming',
                    'gaming_layout': next.toJson(),
                  };
                  setState(() {
                    _currentClip = clip.copyWith(editSpec: spec);
                  });
                  _editCtl.enqueue(clip.id, {
                    'edit_spec': spec,
                  }, debounceMs: 200);
                  unawaited(_applyGamingTranscriptMode(m));
                },
                selectedColor: const Color(0xFF1E3A8A),
                labelStyle: TextStyle(
                  color: g.transcriptMode == m
                      ? const Color(0xFF93C5FD)
                      : CfColors.textSecondary,
                ),
                backgroundColor: CfColors.surfaceRaised,
                side: BorderSide(
                  color: g.transcriptMode == m
                      ? const Color(0xFF3B82F6)
                      : CfColors.border,
                ),
                visualDensity: VisualDensity.compact,
              ),
          ],
        ),
        const SizedBox(height: 4),
        Text(
          g.transcriptMode.hint,
          style: const TextStyle(color: CfColors.textTertiary, fontSize: 10.5),
        ),
        const SizedBox(height: 8),
        SwitchListTile(
          contentPadding: EdgeInsets.zero,
          dense: true,
          activeTrackColor: const Color(0xFF3B82F6),
          title: const Text(
            'Tukar face ↔ game',
            style: TextStyle(color: CfColors.textPrimary, fontSize: 12.5),
          ),
          subtitle: const Text(
            'Pindahkan isi panel tanpa mengubah posisi layout',
            style: TextStyle(color: CfColors.textTertiary, fontSize: 10.5),
          ),
          value: g.swap,
          onChanged: (v) => _setGamingLayout(g.copyWith(swap: v)),
        ),
        const SizedBox(height: 8),
        Wrap(
          spacing: 6,
          runSpacing: 6,
          children: [
            _gamingPresetChip('Close face', () {
              _editAngleAtPlayhead(
                (a) => a.copyWith(split: true, zoom: 2.2, y: 0.32),
              );
            }),
            _gamingPresetChip('Wide game', () {
              _editAngleAtPlayhead(
                (a) => a.copyWith(split: true, zoom2: 1.05, y2: 0.5),
              );
            }),
            _gamingPresetChip('Face 30%', () {
              _setGamingLayout(g.copyWith(faceFrac: 0.30));
            }),
            _gamingPresetChip('Face 45%', () {
              _setGamingLayout(g.copyWith(faceFrac: 0.45));
            }),
            _gamingPresetChip('Buka tab Angle', () {
              setState(() {
                _activeTabIndex = _angleTab;
                _showToolPanel = true;
              });
            }),
          ],
        ),
        const SizedBox(height: 10),
        OutlinedButton.icon(
          onPressed: () => unawaited(_activateGamingMode(reseedsAngles: true)),
          icon: const Icon(LucideIcons.refreshCw, size: 14),
          label: const Text(
            'Reset angle Gaming (full klip)',
            style: TextStyle(fontSize: 12),
          ),
          style: OutlinedButton.styleFrom(
            foregroundColor: CfColors.textPrimary,
            side: const BorderSide(color: CfColors.border),
          ),
        ),
      ],
    );
  }

  Widget _gamingPresetChip(String label, VoidCallback onTap) {
    return ActionChip(
      label: Text(label, style: const TextStyle(fontSize: 11)),
      onPressed: onTap,
      backgroundColor: CfColors.surfaceRaised,
      side: const BorderSide(color: CfColors.border),
      visualDensity: VisualDensity.compact,
    );
  }

  String _hookTemplateDisplayName(String id) {
    switch (id) {
      case 'blocky_fill':
        return 'Blocky Fill';
      case 'classy':
        return 'Classy';
      case 'classy_2':
        return 'Classy 2';
      case 'netflix':
        return 'Netflix';
      case 'meme_style':
        return 'Meme Style';
      case 'news':
        return 'News';
      case 'meme_barat':
        return 'Meme Barat';
      default:
        return 'Classy';
    }
  }

  Widget _buildTypographyPanel(bool isDesktop) {
    final templates = [
      {
        'id': 'blocky_fill',
        'name': 'Blocky Fill',
        'badge': 'BLOCKY',
        'type': 'yellow_fill',
      },
      {
        'id': 'classy',
        'name': 'Classy',
        'badge': 'CLASSY',
        'type': 'green_text',
      },
      {
        'id': 'classy_2',
        'name': 'Classy 2',
        'badge': 'CLASSY 2',
        'type': 'green_fill',
      },
      {
        'id': 'netflix',
        'name': 'Netflix',
        'badge': 'NETFLIX',
        'type': 'red_bar',
      },
      {
        'id': 'meme_style',
        'name': 'Meme Style',
        'badge': 'MEME',
        'type': 'green_fill',
      },
      {'id': 'news', 'name': 'News', 'badge': 'NEWS', 'type': 'green_bar'},
      {
        'id': 'meme_barat',
        'name': 'Meme Barat',
        'badge': 'MEME BARAT',
        'type': 'green_text',
      },
    ];

    return Column(
      children: [
        _panelHeader('Typography & Hook', isDesktop: isDesktop),
        Expanded(
          child: ListView(
            padding: const EdgeInsets.all(CfSpace.s4),
            children: [
              Row(
                children: [
                  Container(
                    padding: const EdgeInsets.all(8),
                    decoration: BoxDecoration(
                      color: const Color(0xFF1E3A8A).withValues(alpha: 0.35),
                      shape: BoxShape.circle,
                    ),
                    child: const Icon(
                      LucideIcons.flame,
                      size: 16,
                      color: Color(0xFF3B82F6),
                    ),
                  ),
                  const SizedBox(width: 10),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        const Text(
                          'Template Hook Visual',
                          style: TextStyle(
                            color: CfColors.textPrimary,
                            fontSize: 14,
                            fontWeight: FontWeight.bold,
                          ),
                        ),
                        Text(
                          'Dipilih: ${_hookTemplateDisplayName(_hookTemplate)}',
                          style: const TextStyle(
                            color: Color(0xFF3B82F6),
                            fontSize: 11,
                            fontWeight: FontWeight.w500,
                          ),
                        ),
                      ],
                    ),
                  ),
                  OutlinedButton.icon(
                    style: OutlinedButton.styleFrom(
                      foregroundColor: CfColors.textPrimary,
                      side: const BorderSide(color: CfColors.border),
                      padding: const EdgeInsets.symmetric(
                        horizontal: 10,
                        vertical: 6,
                      ),
                    ),
                    onPressed: () => setState(
                      () => _hookTemplateListMode = !_hookTemplateListMode,
                    ),
                    icon: Icon(
                      _hookTemplateListMode
                          ? LucideIcons.layoutGrid
                          : LucideIcons.rows3,
                      size: 13,
                    ),
                    label: Text(
                      _hookTemplateListMode ? 'Grid' : 'Baris',
                      style: const TextStyle(fontSize: 11),
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 12),
              GridView.builder(
                shrinkWrap: true,
                physics: const NeverScrollableScrollPhysics(),
                itemCount: templates.length,
                gridDelegate: SliverGridDelegateWithFixedCrossAxisCount(
                  crossAxisCount: _hookTemplateListMode ? 1 : 3,
                  mainAxisSpacing: 8,
                  crossAxisSpacing: 8,
                  childAspectRatio: _hookTemplateListMode ? 3.2 : 1.25,
                ),
                itemBuilder: (ctx, i) {
                  final t = templates[i];
                  final isSelected = _hookTemplate == t['id'];
                  return InkWell(
                    onTap: () => setState(() {
                      _hookTemplate = t['id']!;
                      _showHeadline = true;
                    }),
                    borderRadius: BorderRadius.circular(10),
                    child: Stack(
                      children: [
                        Container(
                          width: double.infinity,
                          padding: const EdgeInsets.all(8),
                          decoration: BoxDecoration(
                            color: isSelected
                                ? const Color(
                                    0xFF1E3A8A,
                                  ).withValues(alpha: 0.35)
                                : CfColors.surfaceRaised,
                            borderRadius: BorderRadius.circular(10),
                            border: Border.all(
                              color: isSelected
                                  ? const Color(0xFF3B82F6)
                                  : CfColors.border,
                              width: isSelected ? 1.8 : 1.0,
                            ),
                          ),
                          child: Column(
                            mainAxisAlignment: MainAxisAlignment.center,
                            children: [
                              _buildHookCardBadge(t['badge']!, t['type']!),
                              const SizedBox(height: 8),
                              Text(
                                t['name']!,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: TextStyle(
                                  color: isSelected
                                      ? const Color(0xFF60A5FA)
                                      : CfColors.textPrimary,
                                  fontSize: 11,
                                  fontWeight: FontWeight.w600,
                                ),
                              ),
                            ],
                          ),
                        ),
                        if (isSelected)
                          Positioned(
                            top: 5,
                            right: 5,
                            child: Container(
                              width: 16,
                              height: 16,
                              decoration: const BoxDecoration(
                                color: Color(0xFF3B82F6),
                                shape: BoxShape.circle,
                              ),
                              child: const Icon(
                                LucideIcons.check,
                                size: 10,
                                color: Colors.white,
                              ),
                            ),
                          ),
                      ],
                    ),
                  );
                },
              ),
              const SizedBox(height: 16),
              const Divider(color: CfColors.border),
              SwitchListTile(
                contentPadding: EdgeInsets.zero,
                activeTrackColor: CfColors.brand,
                title: const Text(
                  'Hook (Headline)',
                  style: TextStyle(
                    color: CfColors.textPrimary,
                    fontSize: 13,
                    fontWeight: FontWeight.bold,
                  ),
                ),
                subtitle: const Text(
                  'Tampilkan banner teks hook di atas video',
                  style: TextStyle(color: CfColors.textTertiary, fontSize: 11),
                ),
                value: _showHeadline,
                onChanged: (v) => setState(() => _showHeadline = v),
              ),
              const SizedBox(height: 8),
              TextField(
                controller: _headlineController,
                decoration: const InputDecoration(
                  hintText: 'Tulis kalimat hook awal klip...',
                  prefixIcon: Icon(LucideIcons.type, size: 16),
                ),
                onChanged: (_) => setState(() => _isHeadlineDirty = true),
              ),
              const SizedBox(height: 10),
              CfButton.secondary(
                label: _isGeneratingText
                    ? 'Menganalisis Suara Video...'
                    : '✨ Buat Hook Otomatis dari Ucapan (Ollama)',
                icon: LucideIcons.sparkles,
                onPressed: _isGeneratingText
                    ? null
                    : () => _generateTextFromSpokenWords(_currentClip),
              ),
            ],
          ),
        ),
      ],
    );
  }

  Widget _buildHookCardBadge(String label, String type) {
    switch (type) {
      case 'yellow_fill':
        return Container(
          padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
          decoration: BoxDecoration(
            color: const Color(0xFFD4FF00),
            borderRadius: BorderRadius.circular(3),
          ),
          child: Text(
            label,
            style: const TextStyle(
              color: Colors.black,
              fontSize: 9,
              fontWeight: FontWeight.w900,
            ),
          ),
        );
      case 'green_fill':
        return Container(
          padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
          decoration: BoxDecoration(
            color: const Color(0xFF22C55E),
            borderRadius: BorderRadius.circular(3),
          ),
          child: Text(
            label,
            style: const TextStyle(
              color: Colors.black,
              fontSize: 9,
              fontWeight: FontWeight.w900,
            ),
          ),
        );
      case 'red_bar':
      case 'green_bar':
        return Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Container(
              width: 3,
              height: 11,
              color: type == 'red_bar'
                  ? const Color(0xFFE50914)
                  : const Color(0xFF22C55E),
            ),
            const SizedBox(width: 4),
            Text(
              label,
              style: const TextStyle(
                color: Colors.white,
                fontSize: 10,
                fontWeight: FontWeight.w900,
              ),
            ),
          ],
        );
      case 'green_text':
      default:
        return Text(
          label,
          style: const TextStyle(
            color: Color(0xFF22C55E),
            fontSize: 10,
            fontWeight: FontWeight.w900,
          ),
        );
    }
  }

  Future<void> _ensureSfxCatalog() async {
    if (_sfxCatalog != null) return;
    try {
      final raw = await rootBundle.loadString('assets/asset_manifest.json');
      final json = await compute(_parseSfxCatalog, raw);
      if (mounted) setState(() => _sfxCatalog = json);
    } catch (_) {
      if (mounted) {
        setState(
          () => _sfxCatalog = const [
            _SfxItem(
              'whoosh_fast',
              'Whoosh cepat',
              'assets/sfx/whoosh_fast.wav',
              320,
            ),
            _SfxItem(
              'whoosh_soft',
              'Whoosh lembut',
              'assets/sfx/whoosh_soft.wav',
              420,
            ),
            _SfxItem('pop_bubble', 'Pop', 'assets/sfx/pop_bubble.wav', 140),
            _SfxItem(
              'ding_success',
              'Ding',
              'assets/sfx/ding_success.wav',
              550,
            ),
            _SfxItem('mouse_click', 'Klik', 'assets/sfx/mouse_click.wav', 80),
            _SfxItem(
              'bass_drop_punch',
              'Bass drop',
              'assets/sfx/bass_drop_punch.wav',
              500,
            ),
          ],
        );
      }
    }
  }

  void _addSfxToTimeline(_SfxItem sfx) {
    setState(() => _sfxAddingId = sfx.id);
    final id = _timelineCtl.addSfx(
      sfxId: sfx.id,
      label: sfx.label,
      file: sfx.file,
      durMs: math.max(sfx.durationMs, 600),
    );
    if (!mounted) return;
    setState(() => _sfxAddingId = null);
    if (id != null) {
      _markBakeStale();
      // Jangan one-shot saat Preview sudah membawa audio (hindari tabrakan dual play).
      if (!_previewCarriesAudio) {
        unawaited(_liveSfx.playFile(sfx.file, vol: 0.9));
      }
    }
    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(
        content: Text(
          id == null
              ? 'Gagal menambah SFX — pastikan timeline terbuka'
              : 'SFX “${sfx.label}” ditambah di Live.',
        ),
        duration: const Duration(seconds: 2),
        backgroundColor: id == null ? CfColors.error : CfColors.brand,
      ),
    );
  }

  /// Salin audio lokal ke folder media klip agar path stabil untuk Live + FFmpeg.
  Future<String?> _copyAudioIntoClipMedia(String clipId, String srcPath) async {
    final src = File(srcPath);
    if (!src.existsSync()) return null;
    final ext = srcPath.split('.').last.toLowerCase();
    final stem = src.uri.pathSegments.isNotEmpty
        ? src.uri.pathSegments.last.replaceAll(RegExp(r'\.[^.]+$'), '')
        : 'audio';
    final safe = stem
        .toLowerCase()
        .replaceAll(RegExp(r'[^a-z0-9\-]+'), '_')
        .replaceAll(RegExp(r'^_+|_+$'), '');
    final name =
        '${safe.isEmpty ? 'audio' : safe}_${DateTime.now().millisecondsSinceEpoch}.$ext';
    // Utamakan workspace daemon (repo root), bukan app/workspace.
    for (final root in [
      Directory('../workspace/media/$clipId'),
      Directory('../../workspace/media/$clipId'),
      Directory('workspace/media/$clipId'),
    ]) {
      try {
        await root.create(recursive: true);
        final dest = File('${root.path}${Platform.pathSeparator}$name');
        await src.copy(dest.path);
        final abs = dest.absolute.path;
        debugPrint('Audio copied to $abs');
        return abs;
      } catch (e) {
        debugPrint('copy audio fail ${root.path}: $e');
      }
    }
    return src.absolute.path;
  }

  Future<int> _probeAudioDurationMs(String path) async {
    try {
      final r = await Process.run('ffprobe', [
        '-v',
        'error',
        '-show_entries',
        'format=duration',
        '-of',
        'default=noprint_wrappers=1:nokey=1',
        path,
      ]);
      if (r.exitCode == 0) {
        final s = double.tryParse('${r.stdout}'.trim());
        if (s != null && s > 0) return (s * 1000).round();
      }
    } catch (_) {}
    try {
      final p = AudioPlayer();
      await p.setSourceDeviceFile(path);
      final d = await p.getDuration();
      await p.dispose();
      if (d != null && d.inMilliseconds > 0) return d.inMilliseconds;
    } catch (_) {}
    return 2000;
  }

  Future<void> _pickAudioFromFile() async {
    final clip = _currentClip;
    if (clip == null) return;
    if (kIsWeb) {
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(
          content: Text('Impor audio dari file belum didukung di web.'),
          backgroundColor: CfColors.surfaceRaised,
        ),
      );
      return;
    }

    setState(() => _sfxAddingId = '__file__');
    try {
      final files = await FilePicker.pickFiles(
        dialogTitle: 'Pilih file audio (wav / mp3 / m4a…)',
        type: FileType.custom,
        allowedExtensions: const ['wav', 'mp3', 'm4a', 'aac', 'ogg', 'flac'],
      );
      if (files.isEmpty) return;

      var added = 0;
      for (final f in files) {
        final path = f.path;
        if (path == null || path.isEmpty) continue;
        final copied = await _copyAudioIntoClipMedia(clip.id, path);
        if (copied == null) continue;
        final dur = await _probeAudioDurationMs(copied);
        final label = f.name.isNotEmpty ? f.name : 'Audio file';
        final id = _timelineCtl.addSfx(
          sfxId: 'file_${DateTime.now().microsecondsSinceEpoch}',
          label: label,
          file: copied,
          durMs: dur.clamp(600, 120000),
          vol: 1.0,
        );
        if (id != null) {
          added++;
          if (!_previewCarriesAudio) {
            unawaited(_liveSfx.playFile(copied, vol: 0.9));
          }
        }
      }
      if (!mounted) return;
      if (added > 0) _markBakeStale();
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          content: Text(
            added == 0
                ? 'Tidak ada audio yang ditambahkan'
                : '$added file audio ditambah di playhead (track Audio).',
          ),
          backgroundColor: added == 0 ? CfColors.error : CfColors.brand,
          duration: const Duration(seconds: 2),
        ),
      );
    } finally {
      if (mounted) setState(() => _sfxAddingId = null);
    }
  }

  Widget _buildAudioPanel(bool isDesktop) {
    _ensureSfxCatalog();
    final q = _sfxQuery.trim().toLowerCase();
    final catalog = _sfxCatalog;
    final filtered = catalog == null
        ? const <_SfxItem>[]
        : (q.isEmpty
              ? catalog
              : catalog
                    .where(
                      (s) =>
                          s.id.contains(q) ||
                          s.label.toLowerCase().contains(q) ||
                          s.aliases.any((a) => a.contains(q)),
                    )
                    .toList());
    final pickingFile = _sfxAddingId == '__file__';

    return Column(
      children: [
        _panelHeader('Audio & SFX', isDesktop: isDesktop),
        Expanded(
          child: ListView(
            padding: const EdgeInsets.all(CfSpace.s4),
            children: [
              const Text(
                'Tambah SFX',
                style: TextStyle(
                  color: CfColors.textPrimary,
                  fontSize: 13,
                  fontWeight: FontWeight.w700,
                ),
              ),
              const SizedBox(height: 4),
              const Text(
                'Pilih suara bawaan atau ambil dari file lokal, lalu ditempel di playhead '
                '(track SFX / BGM). Live Edit + Preview/Export ikut membakar audio ini.',
                style: TextStyle(color: CfColors.textTertiary, fontSize: 11),
              ),
              const SizedBox(height: 10),
              SizedBox(
                width: double.infinity,
                child: OutlinedButton.icon(
                  onPressed: pickingFile ? null : _pickAudioFromFile,
                  icon: pickingFile
                      ? const SizedBox(
                          width: 14,
                          height: 14,
                          child: CircularProgressIndicator(strokeWidth: 2),
                        )
                      : const Icon(LucideIcons.folderOpen, size: 16),
                  label: Text(pickingFile ? 'Memilih…' : 'Ambil dari file'),
                  style: OutlinedButton.styleFrom(
                    foregroundColor: CfColors.textPrimary,
                    side: const BorderSide(color: CfColors.border),
                    padding: const EdgeInsets.symmetric(vertical: 12),
                  ),
                ),
              ),
              const SizedBox(height: 12),
              TextField(
                style: const TextStyle(
                  color: CfColors.textPrimary,
                  fontSize: 13,
                ),
                decoration: InputDecoration(
                  hintText: 'Cari whoosh, click, ding…',
                  hintStyle: const TextStyle(
                    color: CfColors.textTertiary,
                    fontSize: 12,
                  ),
                  isDense: true,
                  prefixIcon: const Icon(
                    LucideIcons.search,
                    size: 16,
                    color: CfColors.textTertiary,
                  ),
                  filled: true,
                  fillColor: CfColors.surfaceRaised,
                  border: OutlineInputBorder(
                    borderRadius: BorderRadius.circular(10),
                    borderSide: const BorderSide(color: CfColors.border),
                  ),
                  enabledBorder: OutlineInputBorder(
                    borderRadius: BorderRadius.circular(10),
                    borderSide: const BorderSide(color: CfColors.border),
                  ),
                ),
                onChanged: (v) => setState(() => _sfxQuery = v),
              ),
              const SizedBox(height: 10),
              if (catalog == null)
                const Padding(
                  padding: EdgeInsets.symmetric(vertical: 16),
                  child: Center(
                    child: CircularProgressIndicator(strokeWidth: 2),
                  ),
                )
              else if (filtered.isEmpty)
                const Text(
                  'Tidak ada SFX yang cocok.',
                  style: TextStyle(color: CfColors.textTertiary, fontSize: 12),
                )
              else
                ...filtered.map((sfx) {
                  final busy = _sfxAddingId == sfx.id;
                  return Padding(
                    padding: const EdgeInsets.only(bottom: 6),
                    child: Material(
                      color: CfColors.surfaceRaised,
                      borderRadius: BorderRadius.circular(10),
                      child: ListTile(
                        dense: true,
                        contentPadding: const EdgeInsets.symmetric(
                          horizontal: 10,
                          vertical: 2,
                        ),
                        leading: CircleAvatar(
                          radius: 16,
                          backgroundColor: CfColors.brand.withValues(
                            alpha: 0.18,
                          ),
                          child: const Icon(
                            LucideIcons.volume2,
                            size: 14,
                            color: CfColors.brand,
                          ),
                        ),
                        title: Text(
                          sfx.label,
                          style: const TextStyle(
                            color: CfColors.textPrimary,
                            fontSize: 12.5,
                          ),
                        ),
                        subtitle: Text(
                          '${sfx.id} · ${sfx.durationMs} ms',
                          style: const TextStyle(
                            color: CfColors.textTertiary,
                            fontSize: 10.5,
                          ),
                        ),
                        trailing: TextButton(
                          onPressed: busy ? null : () => _addSfxToTimeline(sfx),
                          child: Text(busy ? '…' : 'Tambah'),
                        ),
                        onTap: busy ? null : () => _addSfxToTimeline(sfx),
                      ),
                    ),
                  );
                }),
              const SizedBox(height: 8),
              Container(
                padding: const EdgeInsets.all(10),
                decoration: BoxDecoration(
                  color: CfColors.surfaceRaised,
                  borderRadius: BorderRadius.circular(10),
                  border: Border.all(color: CfColors.border),
                ),
                child: const Text(
                  'Ambil dari file mendukung wav/mp3/m4a/aac/ogg/flac. File disalin '
                  'ke folder media klip agar Live Edit & Preview/Export bisa memutarnya. '
                  'Library di bawah adalah SFX bawaan ClipForge.',
                  style: TextStyle(
                    color: CfColors.textTertiary,
                    fontSize: 10.5,
                    height: 1.35,
                  ),
                ),
              ),
              const SizedBox(height: 16),
              const Divider(color: CfColors.border),
              SwitchListTile(
                contentPadding: EdgeInsets.zero,
                activeTrackColor: CfColors.brand,
                title: const Text(
                  'Reduksi Noise AI (afftdn)',
                  style: TextStyle(color: CfColors.textPrimary, fontSize: 13),
                ),
                value: _noiseReduction,
                onChanged: (v) => setState(() => _noiseReduction = v),
              ),
              const Divider(color: CfColors.border),
              SwitchListTile(
                contentPadding: EdgeInsets.zero,
                activeTrackColor: CfColors.brand,
                title: const Text(
                  'Normalisasi Loudness (loudnorm)',
                  style: TextStyle(color: CfColors.textPrimary, fontSize: 13),
                ),
                value: _loudnessNormalization,
                onChanged: (v) => setState(() => _loudnessNormalization = v),
              ),
              const SizedBox(height: 16),
              Text(
                'Volume Level (${(_volumeLevel * 100).toInt()}%)',
                style: const TextStyle(
                  color: CfColors.textSecondary,
                  fontSize: 13,
                ),
              ),
              Slider(
                value: _volumeLevel,
                min: 0.0,
                max: 1.5,
                divisions: 15,
                activeColor: CfColors.brand,
                onChanged: (v) {
                  setState(() => _volumeLevel = v);
                  _syncLiveProxyVolume();
                },
              ),
            ],
          ),
        ),
      ],
    );
  }

  String _fmtWmSec(int ms) {
    final s = (ms / 1000).floor().clamp(0, 99999);
    final m = s ~/ 60;
    final r = s % 60;
    return '${m.toString().padLeft(2, '0')}:${r.toString().padLeft(2, '0')}';
  }

  Widget _wmSliderRow({
    required String label,
    required double value,
    required double min,
    required double max,
    required String display,
    required ValueChanged<double> onChanged,
    required VoidCallback onCommit,
  }) {
    return Row(
      children: [
        SizedBox(
          width: 52,
          child: Text(
            label,
            style: const TextStyle(color: CfColors.textSecondary, fontSize: 11),
          ),
        ),
        Expanded(
          child: Slider(
            value: value.clamp(min, max),
            min: min,
            max: max,
            activeColor: const Color(0xFF3B82F6),
            label: display,
            onChanged: onChanged,
            onChangeEnd: (_) => onCommit(),
          ),
        ),
        SizedBox(
          width: 44,
          child: Text(
            display,
            textAlign: TextAlign.right,
            style: const TextStyle(
              color: CfColors.textPrimary,
              fontSize: 11,
              fontWeight: FontWeight.w600,
              fontFamily: 'monospace',
            ),
          ),
        ),
      ],
    );
  }

  Future<void> _removeActiveImageWatermark() async {
    setState(() {
      _watermarkFile = null;
      _watermarkLabel = null;
      _watermarkUrl = null;
      _watermarkStartMs = 0;
      _watermarkUntilEnd = true;
      // Tetap Image/Logo agar UI “Belum ada gambar”; matikan tampilan.
      _showWatermark = false;
    });
    // _syncWatermarkEmbed sudah strip __wm_ + jadwalkan bake Preview Motion.
    await _syncWatermarkEmbed(toast: true);
  }

  Future<void> _removeActiveTextWatermark() async {
    setState(() {
      if (_watermarkType == 'Logo + Text') {
        _watermarkType = 'Image / Logo';
      } else {
        _showWatermark = false;
      }
      _watermarkText = '@username';
      _watermarkController.text = _watermarkText;
    });
    final clip = _currentClip;
    if (clip != null) {
      final spec = Map<String, dynamic>.from(clip.editSpec ?? {});
      spec['watermark'] = _showWatermark;
      spec['watermark_type'] = _watermarkType;
      spec['watermark_text'] = _watermarkText;
      setState(() => _currentClip = clip.copyWith(editSpec: spec));
      await _editCtl.enqueueAndFlush(clip.id, {
        'edit_spec': {
          'watermark': _showWatermark,
          'watermark_type': _watermarkType,
          'watermark_text': _watermarkText,
        },
      }, invalidate: false);
    }
  }

  Future<void> _removeActiveTimerBar() async {
    setState(() => _showTimerBar = false);
    final clip = _currentClip;
    if (clip == null) return;
    final spec = Map<String, dynamic>.from(clip.editSpec ?? {});
    spec['timer_bar'] = false;
    setState(() => _currentClip = clip.copyWith(editSpec: spec));
    await _editCtl.enqueueAndFlush(clip.id, {
      'edit_spec': {'timer_bar': false},
    }, invalidate: false);
  }

  Future<void> _removeActiveCloseFootage() async {
    setState(() {
      _closeFootageEnabled = false;
      _closeFootageFile = null;
      _closeFootageLabel = null;
      _closeFootageDurationMs = 0;
      _showIntroOutro = _hookFootageEnabled || _coldOpenEnabled;
    });
    await _syncCloseFootage(toast: true);
  }

  Widget _buildActiveOverlaysSection(Clip? clip) {
    final items =
        <
          ({
            String id,
            IconData icon,
            String title,
            String detail,
            Color accent,
            Future<void> Function() onRemove,
            VoidCallback? onSelect,
          })
        >[];

    final hasImageWm = _imageWatermarkActive;
    if (hasImageWm) {
      items.add((
        id: 'wm_image',
        icon: LucideIcons.stamp,
        title: 'Watermark gambar',
        detail:
            '${_watermarkLabel ?? _watermarkFile} · ${_fmtWmSec(_watermarkStartMs)}→${_watermarkUntilEnd ? 'akhir' : _fmtWmSec(_watermarkEndMs)} · X ${(_watermarkX * 100).round()}% Y ${(_watermarkY * 100).round()}%',
        accent: const Color(0xFF0D9488),
        onRemove: _removeActiveImageWatermark,
        onSelect: () => setState(() => _overlaySubTab = 0),
      ));
    }

    // Segmen __wm_* di timeline yang tidak cocok UI (sisa bake lama) — tampilkan agar bisa dihapus.
    final tlMedia = (clip?.editSpec?['timeline_segments'] as Map?)?['media'];
    if (tlMedia is List) {
      for (final raw in tlMedia.whereType<Map>()) {
        final id = raw['id']?.toString() ?? '';
        if (!id.startsWith('__wm_')) continue;
        final file = raw['file']?.toString() ?? '';
        if (file.isEmpty) continue;
        if (hasImageWm && file == _watermarkFile) continue;
        items.add((
          id: 'wm_orphan_$id',
          icon: LucideIcons.stamp,
          title: 'Watermark (timeline)',
          detail:
              '$file · sisa di bake/export — hapus agar Preview Motion bersih',
          accent: const Color(0xFFDC2626),
          onRemove: _removeActiveImageWatermark,
          onSelect: () => setState(() => _overlaySubTab = 0),
        ));
      }
    }

    final hasTextWm =
        _showWatermark &&
        (_watermarkType == 'Text' || _watermarkType == 'Logo + Text') &&
        _watermarkText.trim().isNotEmpty;
    if (hasTextWm) {
      items.add((
        id: 'wm_text',
        icon: LucideIcons.type,
        title: 'Watermark teks',
        detail: _watermarkText.trim(),
        accent: const Color(0xFF2563EB),
        onRemove: _removeActiveTextWatermark,
        onSelect: () => setState(() => _overlaySubTab = 0),
      ));
    }

    if (_showTimerBar) {
      items.add((
        id: 'timer',
        icon: LucideIcons.timer,
        title: 'Timer bar',
        detail: 'Progress bar di atas preview',
        accent: const Color(0xFFF59E0B),
        onRemove: _removeActiveTimerBar,
        onSelect: () => setState(() => _overlaySubTab = 1),
      ));
    }

    if (_hookFootageEnabled &&
        _hookFootageFile != null &&
        _hookFootageFile!.isNotEmpty) {
      items.add((
        id: 'hook',
        icon: LucideIcons.zap,
        title: 'Hook depan',
        detail:
            '${_hookFootageLabel ?? _hookFootageFile} · ${_fmtWmSec(_hookFootageDurationMs > 0 ? _hookFootageDurationMs : 3000)} sebelum isi',
        accent: const Color(0xFFEA580C),
        onRemove: _removeActiveHookFootage,
        onSelect: () => setState(() => _overlaySubTab = 2),
      ));
    } else if (_coldOpenEnabled) {
      final dur = (_coldOpenEndMs - _coldOpenStartMs).clamp(0, 12000);
      items.add((
        id: 'cold_open',
        icon: LucideIcons.zap,
        title: 'Cold open',
        detail:
            '${_coldOpenText ?? _headlineController.text} · ${_fmtWmSec(dur)}',
        accent: const Color(0xFFEA580C),
        onRemove: () => _clearColdOpen(toast: true),
        onSelect: () => setState(() => _overlaySubTab = 2),
      ));
    }

    if (_closeFootageEnabled &&
        _closeFootageFile != null &&
        _closeFootageFile!.isNotEmpty) {
      items.add((
        id: 'close',
        icon: LucideIcons.film,
        title: 'Close footage',
        detail:
            '${_closeFootageLabel ?? _closeFootageFile} · ${_fmtWmSec(_closeFootageDurationMs > 0 ? _closeFootageDurationMs : 5000)} setelah video habis',
        accent: const Color(0xFF4F46E5),
        onRemove: _removeActiveCloseFootage,
        onSelect: () => setState(() => _overlaySubTab = 2),
      ));
    }

    return Container(
      padding: const EdgeInsets.all(12),
      decoration: BoxDecoration(
        color: CfColors.surfaceRaised,
        borderRadius: BorderRadius.circular(12),
        border: Border.all(color: CfColors.border),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              const Icon(
                LucideIcons.layers,
                size: 14,
                color: CfColors.textSecondary,
              ),
              const SizedBox(width: 6),
              const Expanded(
                child: Text(
                  'Overlay aktif di video',
                  style: TextStyle(
                    color: CfColors.textPrimary,
                    fontSize: 13,
                    fontWeight: FontWeight.w700,
                  ),
                ),
              ),
              Text(
                '${items.length}',
                style: const TextStyle(
                  color: CfColors.textTertiary,
                  fontSize: 11,
                  fontWeight: FontWeight.w700,
                  fontFamily: 'monospace',
                ),
              ),
            ],
          ),
          const SizedBox(height: 8),
          if (items.isEmpty)
            const Text(
              'Belum ada overlay. Sisipkan watermark, timer, hook depan, atau close footage di bawah.',
              style: TextStyle(
                color: CfColors.textTertiary,
                fontSize: 11,
                height: 1.35,
              ),
            )
          else
            for (var i = 0; i < items.length; i++) ...[
              if (i > 0) const SizedBox(height: 6),
              Material(
                color: CfColors.surface,
                borderRadius: BorderRadius.circular(10),
                child: InkWell(
                  onTap: items[i].onSelect,
                  borderRadius: BorderRadius.circular(10),
                  child: Padding(
                    padding: const EdgeInsets.fromLTRB(10, 8, 4, 8),
                    child: Row(
                      children: [
                        Container(
                          width: 28,
                          height: 28,
                          decoration: BoxDecoration(
                            color: items[i].accent.withValues(alpha: 0.18),
                            borderRadius: BorderRadius.circular(8),
                          ),
                          child: Icon(
                            items[i].icon,
                            size: 14,
                            color: items[i].accent,
                          ),
                        ),
                        const SizedBox(width: 8),
                        Expanded(
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Text(
                                items[i].title,
                                style: const TextStyle(
                                  color: CfColors.textPrimary,
                                  fontSize: 12,
                                  fontWeight: FontWeight.w700,
                                ),
                              ),
                              const SizedBox(height: 2),
                              Text(
                                items[i].detail,
                                maxLines: 2,
                                overflow: TextOverflow.ellipsis,
                                style: const TextStyle(
                                  color: CfColors.textTertiary,
                                  fontSize: 10,
                                  height: 1.3,
                                ),
                              ),
                            ],
                          ),
                        ),
                        IconButton(
                          tooltip: 'Hapus dari video',
                          iconSize: 16,
                          visualDensity: VisualDensity.compact,
                          onPressed: () => unawaited(items[i].onRemove()),
                          icon: const Icon(
                            LucideIcons.trash2,
                            color: Color(0xFFF87171),
                          ),
                        ),
                      ],
                    ),
                  ),
                ),
              ),
            ],
        ],
      ),
    );
  }

  Widget _buildOverlayPanel(bool isDesktop) {
    final subTabs = ['Watermark', 'Timer Bar', 'Intro / Outro'];
    final wmTypes = ['Text', 'Image / Logo', 'Logo + Text'];
    final clip = _currentClip;
    final clipDur = ((clip?.endMs ?? 30000) - (clip?.startMs ?? 0)).clamp(
      1000,
      1 << 30,
    );

    return Column(
      children: [
        _panelHeader('Overlay & Brand Kit', isDesktop: isDesktop),
        Expanded(
          child: ListView(
            padding: const EdgeInsets.all(CfSpace.s4),
            children: [
              _buildActiveOverlaysSection(clip),
              const SizedBox(height: 12),
              Row(
                children: List.generate(subTabs.length, (i) {
                  final active = _overlaySubTab == i;
                  return Expanded(
                    child: Padding(
                      padding: EdgeInsets.only(right: i < 2 ? 6 : 0),
                      child: InkWell(
                        onTap: () => setState(() => _overlaySubTab = i),
                        borderRadius: BorderRadius.circular(18),
                        child: Container(
                          padding: const EdgeInsets.symmetric(vertical: 8),
                          decoration: BoxDecoration(
                            color: active
                                ? const Color(0xFF2563EB)
                                : CfColors.surfaceRaised,
                            borderRadius: BorderRadius.circular(18),
                            border: Border.all(
                              color: active
                                  ? const Color(0xFF3B82F6)
                                  : CfColors.border,
                            ),
                          ),
                          child: Center(
                            child: Text(
                              subTabs[i],
                              style: TextStyle(
                                color: active
                                    ? Colors.white
                                    : CfColors.textSecondary,
                                fontSize: 11,
                                fontWeight: FontWeight.w600,
                              ),
                            ),
                          ),
                        ),
                      ),
                    ),
                  );
                }),
              ),
              const SizedBox(height: 16),
              if (_overlaySubTab == 0)
                Container(
                  padding: const EdgeInsets.all(14),
                  decoration: BoxDecoration(
                    color: CfColors.surfaceRaised,
                    borderRadius: BorderRadius.circular(12),
                    border: Border.all(color: CfColors.border),
                  ),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Row(
                        mainAxisAlignment: MainAxisAlignment.spaceBetween,
                        children: [
                          const Text(
                            'Brand Kit & Watermark',
                            style: TextStyle(
                              color: CfColors.textPrimary,
                              fontSize: 14,
                              fontWeight: FontWeight.bold,
                            ),
                          ),
                          Switch(
                            value: _showWatermark,
                            activeTrackColor: const Color(0xFF2563EB),
                            onChanged: (v) {
                              setState(() => _showWatermark = v);
                              if (_isImageWatermark) {
                                unawaited(_syncWatermarkEmbed(toast: true));
                              }
                            },
                          ),
                        ],
                      ),
                      const SizedBox(height: 10),
                      const Text(
                        'Watermark Type',
                        style: TextStyle(
                          color: CfColors.textSecondary,
                          fontSize: 12,
                        ),
                      ),
                      const SizedBox(height: 6),
                      Row(
                        children: wmTypes.map((t) {
                          final selected = _watermarkType == t;
                          return Expanded(
                            child: Padding(
                              padding: const EdgeInsets.symmetric(
                                horizontal: 2,
                              ),
                              child: InkWell(
                                onTap: () {
                                  setState(() => _watermarkType = t);
                                  unawaited(_syncWatermarkEmbed());
                                },
                                borderRadius: BorderRadius.circular(8),
                                child: Container(
                                  padding: const EdgeInsets.symmetric(
                                    vertical: 7,
                                  ),
                                  decoration: BoxDecoration(
                                    color: selected
                                        ? CfColors.surfaceHigh
                                        : CfColors.surface,
                                    borderRadius: BorderRadius.circular(8),
                                    border: Border.all(
                                      color: selected
                                          ? const Color(0xFF3B82F6)
                                          : CfColors.border,
                                    ),
                                  ),
                                  child: Center(
                                    child: Text(
                                      t,
                                      textAlign: TextAlign.center,
                                      style: TextStyle(
                                        color: selected
                                            ? Colors.white
                                            : CfColors.textSecondary,
                                        fontSize: 10,
                                        fontWeight: FontWeight.w600,
                                      ),
                                    ),
                                  ),
                                ),
                              ),
                            ),
                          );
                        }).toList(),
                      ),
                      if (_isImageWatermark) ...[
                        const SizedBox(height: 14),
                        const Text(
                          'Gambar watermark (PNG / WebP / JPG apa saja)',
                          style: TextStyle(
                            color: CfColors.textSecondary,
                            fontSize: 12,
                          ),
                        ),
                        const SizedBox(height: 6),
                        if (_watermarkFile != null) ...[
                          ClipRRect(
                            borderRadius: BorderRadius.circular(8),
                            child: AspectRatio(
                              aspectRatio: 9 / 16,
                              child: ColoredBox(
                                color: Colors.black,
                                child: _buildWatermarkImage(
                                  fit: BoxFit.contain,
                                ),
                              ),
                            ),
                          ),
                          const SizedBox(height: 6),
                          Text(
                            _watermarkLabel ?? _watermarkFile!,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: const TextStyle(
                              color: CfColors.textTertiary,
                              fontSize: 11,
                            ),
                          ),
                          const SizedBox(height: 8),
                        ] else
                          Padding(
                            padding: const EdgeInsets.only(bottom: 8),
                            child: Text(
                              'Belum ada gambar — pilih file atau contoh MotionKlip.',
                              style: TextStyle(
                                color: CfColors.textTertiary.withValues(
                                  alpha: 0.9,
                                ),
                                fontSize: 11,
                              ),
                            ),
                          ),
                        Row(
                          children: [
                            Expanded(
                              child: OutlinedButton.icon(
                                onPressed: _watermarkSyncing
                                    ? null
                                    : () => unawaited(_pickWatermarkImage()),
                                icon: const Icon(
                                  LucideIcons.imagePlus,
                                  size: 14,
                                ),
                                label: const Text(
                                  'Pilih PNG',
                                  style: TextStyle(fontSize: 12),
                                ),
                              ),
                            ),
                            const SizedBox(width: 8),
                            Expanded(
                              child: OutlinedButton.icon(
                                onPressed: _watermarkSyncing
                                    ? null
                                    : () => unawaited(_useWatermarkExample()),
                                icon: const Icon(
                                  LucideIcons.sparkles,
                                  size: 14,
                                ),
                                label: const Text(
                                  'Contoh',
                                  style: TextStyle(fontSize: 12),
                                ),
                              ),
                            ),
                          ],
                        ),
                        if (_watermarkFile != null) ...[
                          const SizedBox(height: 14),
                          const Text(
                            'Ukuran & posisi',
                            style: TextStyle(
                              color: CfColors.textPrimary,
                              fontSize: 13,
                              fontWeight: FontWeight.w700,
                            ),
                          ),
                          const SizedBox(height: 4),
                          Text(
                            'Scale ${(_watermarkScale * 100).round()}% · '
                            'X ${(_watermarkX * 100).round()}% · '
                            'Y ${(_watermarkY * 100).round()}%',
                            style: const TextStyle(
                              color: CfColors.textTertiary,
                              fontSize: 11,
                            ),
                          ),
                          const SizedBox(height: 6),
                          _wmSliderRow(
                            label: 'Scale',
                            value: _watermarkScale,
                            min: 0.08,
                            max: 1.5,
                            display: '${(_watermarkScale * 100).round()}%',
                            onChanged: (v) => _onWatermarkXformLive(scale: v),
                            onCommit: _commitWatermarkXform,
                          ),
                          _wmSliderRow(
                            label: 'X',
                            value: _watermarkX,
                            min: 0,
                            max: 1,
                            display: '${(_watermarkX * 100).round()}%',
                            onChanged: (v) => _onWatermarkXformLive(x: v),
                            onCommit: _commitWatermarkXform,
                          ),
                          _wmSliderRow(
                            label: 'Y',
                            value: _watermarkY,
                            min: 0,
                            max: 1,
                            display: '${(_watermarkY * 100).round()}%',
                            onChanged: (v) => _onWatermarkXformLive(y: v),
                            onCommit: _commitWatermarkXform,
                          ),
                          Align(
                            alignment: Alignment.centerRight,
                            child: TextButton(
                              onPressed: () {
                                _onWatermarkXformLive(
                                  x: 0.5,
                                  y: 0.5,
                                  scale: 1.0,
                                );
                                unawaited(_commitWatermarkXform());
                              },
                              child: const Text(
                                'Reset posisi',
                                style: TextStyle(fontSize: 11),
                              ),
                            ),
                          ),
                        ],
                        const SizedBox(height: 12),
                        const Text(
                          'Timeline tampil',
                          style: TextStyle(
                            color: CfColors.textPrimary,
                            fontSize: 13,
                            fontWeight: FontWeight.w700,
                          ),
                        ),
                        const SizedBox(height: 4),
                        Text(
                          'Mulai ${_fmtWmSec(_watermarkStartMs)}'
                          '${_watermarkUntilEnd ? ' → akhir klip' : ' → ${_fmtWmSec(_watermarkEndMs.clamp(_watermarkStartMs + 500, clipDur))}'}',
                          style: const TextStyle(
                            color: CfColors.textTertiary,
                            fontSize: 11,
                          ),
                        ),
                        if (_watermarkStartMs > 0)
                          Padding(
                            padding: const EdgeInsets.only(top: 4),
                            child: Text(
                              'Playhead di ${_fmtWmSec((_playbackMs.value - (clip?.startMs ?? 0)).clamp(0, clipDur))} — watermark baru terlihat setelah ${_fmtWmSec(_watermarkStartMs)}. Set Mulai ke 00:00 agar langsung muncul.',
                              style: const TextStyle(
                                color: Color(0xFFF59E0B),
                                fontSize: 10,
                                height: 1.3,
                              ),
                            ),
                          ),
                        const SizedBox(height: 8),
                        Row(
                          children: [
                            const SizedBox(
                              width: 52,
                              child: Text(
                                'Mulai',
                                style: TextStyle(
                                  color: CfColors.textSecondary,
                                  fontSize: 11,
                                ),
                              ),
                            ),
                            Expanded(
                              child: Slider(
                                value: _watermarkStartMs
                                    .clamp(0, math.max(0, clipDur - 500))
                                    .toDouble(),
                                min: 0,
                                max: math.max(1, clipDur - 500).toDouble(),
                                divisions: math.max(
                                  1,
                                  (clipDur / 1000).round(),
                                ),
                                activeColor: const Color(0xFF3B82F6),
                                label: _fmtWmSec(_watermarkStartMs),
                                onChanged: (v) => setState(() {
                                  _watermarkStartMs = v.round();
                                  if (!_watermarkUntilEnd &&
                                      _watermarkEndMs <
                                          _watermarkStartMs + 500) {
                                    _watermarkEndMs = (_watermarkStartMs + 1000)
                                        .clamp(0, clipDur);
                                  }
                                }),
                                onChangeEnd: (_) =>
                                    unawaited(_syncWatermarkEmbed()),
                              ),
                            ),
                            SizedBox(
                              width: 44,
                              child: Text(
                                _fmtWmSec(_watermarkStartMs),
                                textAlign: TextAlign.right,
                                style: const TextStyle(
                                  color: CfColors.textPrimary,
                                  fontSize: 11,
                                  fontWeight: FontWeight.w600,
                                  fontFamily: 'monospace',
                                ),
                              ),
                            ),
                          ],
                        ),
                        Align(
                          alignment: Alignment.centerRight,
                          child: TextButton(
                            onPressed: () {
                              setState(() => _watermarkStartMs = 0);
                              unawaited(_syncWatermarkEmbed());
                            },
                            child: const Text(
                              'Mulai dari 00:00',
                              style: TextStyle(fontSize: 11),
                            ),
                          ),
                        ),
                        SwitchListTile(
                          contentPadding: EdgeInsets.zero,
                          dense: true,
                          activeTrackColor: const Color(0xFF2563EB),
                          title: const Text(
                            'Sampai akhir video',
                            style: TextStyle(
                              color: CfColors.textPrimary,
                              fontSize: 12,
                            ),
                          ),
                          subtitle: const Text(
                            'Nonaktifkan untuk pilih menit/detik selesai',
                            style: TextStyle(
                              color: CfColors.textTertiary,
                              fontSize: 10,
                            ),
                          ),
                          value: _watermarkUntilEnd,
                          onChanged: (v) {
                            setState(() {
                              _watermarkUntilEnd = v;
                              if (!v && _watermarkEndMs <= _watermarkStartMs) {
                                _watermarkEndMs = clipDur;
                              }
                            });
                            unawaited(_syncWatermarkEmbed());
                          },
                        ),
                        if (!_watermarkUntilEnd)
                          Row(
                            children: [
                              const SizedBox(
                                width: 52,
                                child: Text(
                                  'Selesai',
                                  style: TextStyle(
                                    color: CfColors.textSecondary,
                                    fontSize: 11,
                                  ),
                                ),
                              ),
                              Expanded(
                                child: Slider(
                                  value: _watermarkEndMs
                                      .clamp(_watermarkStartMs + 100, clipDur)
                                      .toDouble(),
                                  min: (_watermarkStartMs + 100).toDouble(),
                                  max: clipDur.toDouble(),
                                  divisions: math.max(
                                    1,
                                    (clipDur / 1000).round(),
                                  ),
                                  activeColor: const Color(0xFF3B82F6),
                                  label: _fmtWmSec(_watermarkEndMs),
                                  onChanged: (v) => setState(
                                    () => _watermarkEndMs = v.round(),
                                  ),
                                  onChangeEnd: (_) =>
                                      unawaited(_syncWatermarkEmbed()),
                                ),
                              ),
                              SizedBox(
                                width: 44,
                                child: Text(
                                  _fmtWmSec(_watermarkEndMs),
                                  textAlign: TextAlign.right,
                                  style: const TextStyle(
                                    color: CfColors.textPrimary,
                                    fontSize: 11,
                                    fontWeight: FontWeight.w600,
                                    fontFamily: 'monospace',
                                  ),
                                ),
                              ),
                            ],
                          ),
                        const SizedBox(height: 8),
                        SizedBox(
                          width: double.infinity,
                          child: ElevatedButton.icon(
                            style: ElevatedButton.styleFrom(
                              backgroundColor: const Color(0xFF2563EB),
                              foregroundColor: Colors.white,
                              padding: const EdgeInsets.symmetric(vertical: 10),
                            ),
                            onPressed:
                                _watermarkSyncing || _watermarkFile == null
                                ? null
                                : () => unawaited(
                                    _syncWatermarkEmbed(toast: true),
                                  ),
                            icon: _watermarkSyncing
                                ? const SizedBox(
                                    width: 14,
                                    height: 14,
                                    child: CircularProgressIndicator(
                                      strokeWidth: 2,
                                      color: Colors.white,
                                    ),
                                  )
                                : const Icon(LucideIcons.stamp, size: 14),
                            label: Text(
                              _watermarkSyncing
                                  ? 'Menyisipkan…'
                                  : 'Sisipkan ke video (Live + export)',
                              style: const TextStyle(
                                fontSize: 12,
                                fontWeight: FontWeight.w700,
                              ),
                            ),
                          ),
                        ),
                      ],
                      if (_watermarkType == 'Text' ||
                          _watermarkType == 'Logo + Text') ...[
                        const SizedBox(height: 12),
                        const Text(
                          'Watermark Text',
                          style: TextStyle(
                            color: CfColors.textSecondary,
                            fontSize: 12,
                          ),
                        ),
                        const SizedBox(height: 6),
                        TextField(
                          controller: _watermarkController,
                          decoration: const InputDecoration(
                            hintText: '@username',
                          ),
                          onChanged: (v) => setState(() => _watermarkText = v),
                        ),
                        const SizedBox(height: 12),
                        Row(
                          mainAxisAlignment: MainAxisAlignment.spaceBetween,
                          children: [
                            const Text(
                              'Outline Thickness',
                              style: TextStyle(
                                color: CfColors.textSecondary,
                                fontSize: 12,
                              ),
                            ),
                            Row(
                              children: [
                                IconButton(
                                  icon: const Icon(LucideIcons.minus, size: 14),
                                  onPressed: () => setState(
                                    () => _watermarkOutlinePx =
                                        (_watermarkOutlinePx - 1).clamp(0, 6),
                                  ),
                                ),
                                Text(
                                  '${_watermarkOutlinePx}px',
                                  style: const TextStyle(
                                    color: CfColors.textPrimary,
                                    fontWeight: FontWeight.bold,
                                    fontSize: 12,
                                  ),
                                ),
                                IconButton(
                                  icon: const Icon(LucideIcons.plus, size: 14),
                                  onPressed: () => setState(
                                    () => _watermarkOutlinePx =
                                        (_watermarkOutlinePx + 1).clamp(0, 6),
                                  ),
                                ),
                              ],
                            ),
                          ],
                        ),
                      ],
                    ],
                  ),
                )
              else if (_overlaySubTab == 1)
                SwitchListTile(
                  contentPadding: EdgeInsets.zero,
                  activeTrackColor: const Color(0xFF2563EB),
                  title: const Text(
                    'Tampilkan Progress Timer Bar',
                    style: TextStyle(color: CfColors.textPrimary, fontSize: 13),
                  ),
                  subtitle: const Text(
                    'Garis durasi tipis di bagian atas kanvas video',
                    style: TextStyle(
                      color: CfColors.textTertiary,
                      fontSize: 11,
                    ),
                  ),
                  value: _showTimerBar,
                  onChanged: (v) => setState(() => _showTimerBar = v),
                )
              else
                Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Container(
                      padding: const EdgeInsets.all(14),
                      decoration: BoxDecoration(
                        color: CfColors.surfaceRaised,
                        borderRadius: BorderRadius.circular(12),
                        border: Border.all(color: CfColors.border),
                      ),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Row(
                            children: [
                              const Expanded(
                                child: Text(
                                  'Hook depan',
                                  style: TextStyle(
                                    color: CfColors.textPrimary,
                                    fontSize: 14,
                                    fontWeight: FontWeight.bold,
                                  ),
                                ),
                              ),
                              Switch(
                                value: _hookFootageEnabled || _coldOpenEnabled,
                                activeTrackColor: const Color(0xFFEA580C),
                                onChanged: (v) {
                                  if (v) {
                                    if (_hookFootageFile != null) {
                                      setState(() {
                                        _hookFootageEnabled = true;
                                        _showIntroOutro = true;
                                      });
                                      unawaited(_syncHookFootage(toast: true));
                                    } else if (_coldOpenEnabled) {
                                      // sudah aktif
                                    } else {
                                      unawaited(_showSuggestHookDialog());
                                    }
                                  } else {
                                    unawaited(() async {
                                      if (_coldOpenEnabled) {
                                        await _clearColdOpen(toast: false);
                                      }
                                      if (_hookFootageEnabled) {
                                        setState(() {
                                          _hookFootageEnabled = false;
                                          _hookFootageFile = null;
                                          _hookFootageLabel = null;
                                          _hookFootageDurationMs = 0;
                                        });
                                        await _syncHookFootage(toast: true);
                                      }
                                    }());
                                  }
                                },
                              ),
                            ],
                          ),
                          const SizedBox(height: 6),
                          const Text(
                            'Hybrid: AI mengusulkan teks cold-open, Anda memilih. '
                            'Footage visual diisi manual (slot di depan).',
                            style: TextStyle(
                              color: CfColors.textTertiary,
                              fontSize: 11,
                              height: 1.35,
                            ),
                          ),
                          const SizedBox(height: 12),
                          if (_coldOpenEnabled) ...[
                            Container(
                              width: double.infinity,
                              padding: const EdgeInsets.all(10),
                              decoration: BoxDecoration(
                                color: CfColors.surface,
                                borderRadius: BorderRadius.circular(8),
                                border: Border.all(color: CfColors.border),
                              ),
                              child: Row(
                                children: [
                                  const Icon(
                                    LucideIcons.zap,
                                    size: 16,
                                    color: Color(0xFFEA580C),
                                  ),
                                  const SizedBox(width: 8),
                                  Expanded(
                                    child: Column(
                                      crossAxisAlignment:
                                          CrossAxisAlignment.start,
                                      children: [
                                        Text(
                                          _headlineController.text.isNotEmpty
                                              ? _headlineController.text
                                              : (_coldOpenText ?? 'Cold open'),
                                          maxLines: 2,
                                          overflow: TextOverflow.ellipsis,
                                          style: const TextStyle(
                                            color: CfColors.textPrimary,
                                            fontSize: 12,
                                            fontWeight: FontWeight.w600,
                                          ),
                                        ),
                                        Text(
                                          'Cold open ${_fmtWmSec((_coldOpenEndMs - _coldOpenStartMs).clamp(0, 12000))} dari sumber + flash_blur',
                                          style: const TextStyle(
                                            color: CfColors.textTertiary,
                                            fontSize: 10,
                                          ),
                                        ),
                                      ],
                                    ),
                                  ),
                                  IconButton(
                                    tooltip: 'Lepas cold open',
                                    iconSize: 16,
                                    onPressed: () =>
                                        unawaited(_clearColdOpen(toast: true)),
                                    icon: const Icon(
                                      LucideIcons.trash2,
                                      color: CfColors.textSecondary,
                                    ),
                                  ),
                                ],
                              ),
                            ),
                            const SizedBox(height: 10),
                          ],
                          if (_hookFootageFile != null) ...[
                            Container(
                              width: double.infinity,
                              padding: const EdgeInsets.all(10),
                              decoration: BoxDecoration(
                                color: CfColors.surface,
                                borderRadius: BorderRadius.circular(8),
                                border: Border.all(color: CfColors.border),
                              ),
                              child: Row(
                                children: [
                                  const Icon(
                                    LucideIcons.clapperboard,
                                    size: 16,
                                    color: Color(0xFFEA580C),
                                  ),
                                  const SizedBox(width: 8),
                                  Expanded(
                                    child: Column(
                                      crossAxisAlignment:
                                          CrossAxisAlignment.start,
                                      children: [
                                        Text(
                                          _hookFootageLabel ??
                                              _hookFootageFile!,
                                          maxLines: 1,
                                          overflow: TextOverflow.ellipsis,
                                          style: const TextStyle(
                                            color: CfColors.textPrimary,
                                            fontSize: 12,
                                            fontWeight: FontWeight.w600,
                                          ),
                                        ),
                                        Text(
                                          _hookFootageDurationMs > 0
                                              ? 'Durasi ${_fmtWmSec(_hookFootageDurationMs)} · di depan isi'
                                              : 'Dipasang di depan isi',
                                          style: const TextStyle(
                                            color: CfColors.textTertiary,
                                            fontSize: 10,
                                          ),
                                        ),
                                      ],
                                    ),
                                  ),
                                  IconButton(
                                    tooltip: 'Lepas',
                                    iconSize: 16,
                                    onPressed: _hookFootageSyncing
                                        ? null
                                        : () => unawaited(
                                            _removeActiveHookFootage(),
                                          ),
                                    icon: const Icon(
                                      LucideIcons.trash2,
                                      color: CfColors.textSecondary,
                                    ),
                                  ),
                                ],
                              ),
                            ),
                            const SizedBox(height: 10),
                          ],
                          Row(
                            children: [
                              Expanded(
                                child: OutlinedButton.icon(
                                  onPressed: _suggestingHook
                                      ? null
                                      : () =>
                                            unawaited(_showSuggestHookDialog()),
                                  icon: _suggestingHook
                                      ? const SizedBox(
                                          width: 14,
                                          height: 14,
                                          child: CircularProgressIndicator(
                                            strokeWidth: 2,
                                          ),
                                        )
                                      : const Icon(
                                          LucideIcons.sparkles,
                                          size: 14,
                                        ),
                                  label: const Text(
                                    'Saran hook',
                                    style: TextStyle(fontSize: 12),
                                  ),
                                ),
                              ),
                              const SizedBox(width: 8),
                              Expanded(
                                child: OutlinedButton.icon(
                                  onPressed: _hookFootageSyncing
                                      ? null
                                      : () => unawaited(_pickHookFootage()),
                                  icon: const Icon(
                                    LucideIcons.folderOpen,
                                    size: 14,
                                  ),
                                  label: const Text(
                                    'Pilih footage',
                                    style: TextStyle(fontSize: 12),
                                  ),
                                ),
                              ),
                            ],
                          ),
                          if (_hookFootageFile != null) ...[
                            const SizedBox(height: 10),
                            SizedBox(
                              width: double.infinity,
                              child: ElevatedButton.icon(
                                style: ElevatedButton.styleFrom(
                                  backgroundColor: const Color(0xFFEA580C),
                                  foregroundColor: Colors.white,
                                  padding: const EdgeInsets.symmetric(
                                    vertical: 10,
                                  ),
                                ),
                                onPressed: _hookFootageSyncing
                                    ? null
                                    : () {
                                        setState(
                                          () => _hookFootageEnabled = true,
                                        );
                                        unawaited(
                                          _syncHookFootage(toast: true),
                                        );
                                      },
                                icon: const Icon(
                                  LucideIcons.circlePlay,
                                  size: 14,
                                ),
                                label: Text(
                                  _hookFootageSyncing
                                      ? 'Memasang…'
                                      : 'Sisipkan di depan video',
                                  style: const TextStyle(
                                    fontSize: 12,
                                    fontWeight: FontWeight.w700,
                                  ),
                                ),
                              ),
                            ),
                          ],
                        ],
                      ),
                    ),
                    const SizedBox(height: 12),
                    Container(
                      padding: const EdgeInsets.all(14),
                      decoration: BoxDecoration(
                        color: CfColors.surfaceRaised,
                        borderRadius: BorderRadius.circular(12),
                        border: Border.all(color: CfColors.border),
                      ),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Row(
                            children: [
                              const Expanded(
                                child: Text(
                                  'Close footage (outro)',
                                  style: TextStyle(
                                    color: CfColors.textPrimary,
                                    fontSize: 14,
                                    fontWeight: FontWeight.bold,
                                  ),
                                ),
                              ),
                              Switch(
                                value: _closeFootageEnabled,
                                activeTrackColor: const Color(0xFF2563EB),
                                onChanged: (v) {
                                  setState(() {
                                    _closeFootageEnabled = v;
                                    _showIntroOutro =
                                        v ||
                                        _hookFootageEnabled ||
                                        _coldOpenEnabled;
                                  });
                                  unawaited(_syncCloseFootage(toast: true));
                                },
                              ),
                            ],
                          ),
                          const SizedBox(height: 6),
                          const Text(
                            'Video apa saja (MP4/MOV/…) full-screen di akhir klip. '
                            'Live + bake/export. Tombol Contoh hanya shortcut file GTAVI.',
                            style: TextStyle(
                              color: CfColors.textTertiary,
                              fontSize: 11,
                              height: 1.35,
                            ),
                          ),
                          const SizedBox(height: 12),
                          if (_closeFootageFile != null) ...[
                            Container(
                              width: double.infinity,
                              padding: const EdgeInsets.all(10),
                              decoration: BoxDecoration(
                                color: CfColors.surface,
                                borderRadius: BorderRadius.circular(8),
                                border: Border.all(color: CfColors.border),
                              ),
                              child: Row(
                                children: [
                                  const Icon(
                                    LucideIcons.film,
                                    size: 16,
                                    color: Color(0xFF3B82F6),
                                  ),
                                  const SizedBox(width: 8),
                                  Expanded(
                                    child: Column(
                                      crossAxisAlignment:
                                          CrossAxisAlignment.start,
                                      children: [
                                        Text(
                                          _closeFootageLabel ??
                                              _closeFootageFile!,
                                          maxLines: 1,
                                          overflow: TextOverflow.ellipsis,
                                          style: const TextStyle(
                                            color: CfColors.textPrimary,
                                            fontSize: 12,
                                            fontWeight: FontWeight.w600,
                                          ),
                                        ),
                                        Text(
                                          _closeFootageDurationMs > 0
                                              ? 'Durasi ${_fmtWmSec(_closeFootageDurationMs)} · dipasang di akhir klip'
                                              : 'Dipasang di akhir klip',
                                          style: const TextStyle(
                                            color: CfColors.textTertiary,
                                            fontSize: 10,
                                          ),
                                        ),
                                      ],
                                    ),
                                  ),
                                  IconButton(
                                    tooltip: 'Lepas',
                                    iconSize: 16,
                                    onPressed: _closeFootageSyncing
                                        ? null
                                        : () {
                                            setState(() {
                                              _closeFootageEnabled = false;
                                              _closeFootageFile = null;
                                              _closeFootageLabel = null;
                                              _closeFootageDurationMs = 0;
                                              _showIntroOutro =
                                                  _hookFootageEnabled ||
                                                  _coldOpenEnabled;
                                            });
                                            unawaited(
                                              _syncCloseFootage(toast: true),
                                            );
                                          },
                                    icon: const Icon(
                                      LucideIcons.trash2,
                                      color: CfColors.textSecondary,
                                    ),
                                  ),
                                ],
                              ),
                            ),
                            const SizedBox(height: 10),
                          ],
                          Row(
                            children: [
                              Expanded(
                                child: OutlinedButton.icon(
                                  onPressed: _closeFootageSyncing
                                      ? null
                                      : () => unawaited(_pickCloseFootage()),
                                  icon: const Icon(
                                    LucideIcons.folderOpen,
                                    size: 14,
                                  ),
                                  label: const Text(
                                    'Pilih video',
                                    style: TextStyle(fontSize: 12),
                                  ),
                                ),
                              ),
                              const SizedBox(width: 8),
                              Expanded(
                                child: OutlinedButton.icon(
                                  onPressed: _closeFootageSyncing
                                      ? null
                                      : () => unawaited(
                                          _importCloseFootageExample(),
                                        ),
                                  icon: const Icon(
                                    LucideIcons.sparkles,
                                    size: 14,
                                  ),
                                  label: const Text(
                                    'Contoh GTAVI',
                                    style: TextStyle(fontSize: 12),
                                  ),
                                ),
                              ),
                            ],
                          ),
                          const SizedBox(height: 10),
                          SizedBox(
                            width: double.infinity,
                            child: ElevatedButton.icon(
                              style: ElevatedButton.styleFrom(
                                backgroundColor: const Color(0xFF2563EB),
                                foregroundColor: Colors.white,
                                padding: const EdgeInsets.symmetric(
                                  vertical: 10,
                                ),
                              ),
                              onPressed:
                                  _closeFootageSyncing ||
                                      _closeFootageFile == null
                                  ? null
                                  : () {
                                      setState(
                                        () => _closeFootageEnabled = true,
                                      );
                                      unawaited(_syncCloseFootage(toast: true));
                                    },
                              icon: _closeFootageSyncing
                                  ? const SizedBox(
                                      width: 14,
                                      height: 14,
                                      child: CircularProgressIndicator(
                                        strokeWidth: 2,
                                        color: Colors.white,
                                      ),
                                    )
                                  : const Icon(
                                      LucideIcons.circlePlay,
                                      size: 14,
                                    ),
                              label: Text(
                                _closeFootageSyncing
                                    ? 'Memasang…'
                                    : 'Sisipkan setelah video habis',
                                style: const TextStyle(
                                  fontSize: 12,
                                  fontWeight: FontWeight.w700,
                                ),
                              ),
                            ),
                          ),
                        ],
                      ),
                    ),
                  ],
                ),
            ],
          ),
        ),
      ],
    );
  }

  String _fmtMs(int ms) {
    final s = (ms / 1000).floor();
    final frac = ((ms % 1000) / 100).floor();
    return '${(s ~/ 60).toString().padLeft(2, '0')}:${(s % 60).toString().padLeft(2, '0')}.$frac';
  }

  Widget _buildFilterPanel(bool isDesktop) {
    final spec = _currentClip?.editSpec;
    final effects = TimelineEffect.fromEditSpec(
      spec == null ? null : {...spec, 'effects_enabled': true},
    );
    final clipStart = _currentClip?.startMs ?? 0;

    return Column(
      children: [
        _panelHeader('Efek Timeline', isDesktop: isDesktop),
        Expanded(
          child: ListView(
            padding: const EdgeInsets.all(CfSpace.s4),
            children: [
              ValueListenableBuilder<int>(
                valueListenable: _playbackMs,
                builder: (_, ms, _) => Text(
                  'Efek tidak diterapkan otomatis. Pilih preset untuk menaruhnya '
                  'di playhead (${_fmtMs(ms < clipStart ? 0 : ms - clipStart)}), lalu atur '
                  'panjangnya dengan menyeret ujung segmen di track Efek.',
                  style: const TextStyle(
                    color: CfColors.textSecondary,
                    fontSize: 12,
                  ),
                ),
              ),
              const SizedBox(height: 10),
              Row(
                children: [
                  Text(
                    'Durasi awal: ${_newEffectSec.toStringAsFixed(1)} dtk',
                    style: const TextStyle(
                      color: CfColors.textTertiary,
                      fontSize: 11.5,
                    ),
                  ),
                  Expanded(
                    child: Slider(
                      value: _newEffectSec,
                      min: 0.5,
                      max: 10,
                      divisions: 19,
                      activeColor: CfColors.brand,
                      onChanged: (v) => setState(() => _newEffectSec = v),
                    ),
                  ),
                ],
              ),
              GridView.count(
                crossAxisCount: isDesktop ? 3 : 3,
                shrinkWrap: true,
                physics: const NeverScrollableScrollPhysics(),
                mainAxisSpacing: 8,
                crossAxisSpacing: 8,
                childAspectRatio: 1.35,
                children: [
                  for (final p in kEffectPresets)
                    Tooltip(
                      message: '${p.hint} — klik untuk tambah di playhead',
                      child: InkWell(
                        borderRadius: CfRadius.bMd,
                        onTap: () => _timelineCtl.addEffect(
                          p.id,
                          durMs: (_newEffectSec * 1000).round(),
                        ),
                        child: Container(
                          decoration: BoxDecoration(
                            borderRadius: CfRadius.bMd,
                            border: Border.all(
                              color: p.color.withValues(alpha: 0.5),
                            ),
                            gradient: LinearGradient(
                              begin: Alignment.topLeft,
                              end: Alignment.bottomRight,
                              colors: [
                                p.color.withValues(alpha: 0.28),
                                CfColors.surfaceRaised,
                              ],
                            ),
                          ),
                          child: Column(
                            mainAxisAlignment: MainAxisAlignment.center,
                            children: [
                              Icon(p.icon, size: 18, color: p.color),
                              const SizedBox(height: 4),
                              Text(
                                p.id,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: const TextStyle(
                                  color: CfColors.textPrimary,
                                  fontSize: 11,
                                  fontWeight: FontWeight.w600,
                                ),
                              ),
                              const Icon(
                                Icons.add,
                                size: 12,
                                color: CfColors.textTertiary,
                              ),
                            ],
                          ),
                        ),
                      ),
                    ),
                ],
              ),
              const SizedBox(height: 18),
              Text(
                'Efek di timeline (${effects.length})',
                style: const TextStyle(
                  color: CfColors.textPrimary,
                  fontSize: 13,
                  fontWeight: FontWeight.bold,
                ),
              ),
              const SizedBox(height: 8),
              if (effects.isEmpty)
                Container(
                  padding: const EdgeInsets.all(14),
                  decoration: BoxDecoration(
                    borderRadius: CfRadius.bMd,
                    border: Border.all(color: CfColors.border),
                  ),
                  child: const Text(
                    'Belum ada efek. Video dirender tanpa filter.',
                    style: TextStyle(
                      color: CfColors.textTertiary,
                      fontSize: 12,
                    ),
                  ),
                ),
              ValueListenableBuilder<String?>(
                valueListenable: _timelineCtl.selectedId,
                builder: (_, selId, _) => Column(
                  children: [
                    for (final fx in effects)
                      _effectCard(fx, fx.id == selId, clipStart),
                  ],
                ),
              ),
            ],
          ),
        ),
      ],
    );
  }

  Widget _effectCard(TimelineEffect fx, bool selected, int clipStart) {
    final p = effectPreset(fx.filter);
    return AnimatedContainer(
      duration: const Duration(milliseconds: 160),
      margin: const EdgeInsets.only(bottom: 8),
      decoration: BoxDecoration(
        color: selected
            ? p.color.withValues(alpha: 0.12)
            : CfColors.surfaceRaised,
        borderRadius: CfRadius.bMd,
        border: Border.all(
          color: selected ? p.color : CfColors.border,
          width: selected ? 1.5 : 1,
        ),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          InkWell(
            borderRadius: CfRadius.bMd,
            onTap: () => _timelineCtl.select(fx.id),
            child: Padding(
              padding: const EdgeInsets.fromLTRB(10, 8, 4, 8),
              child: Row(
                children: [
                  Icon(p.icon, size: 16, color: p.color),
                  const SizedBox(width: 8),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          '${fx.filter} · ${(fx.intensity * 100).round()}%',
                          style: const TextStyle(
                            color: CfColors.textPrimary,
                            fontSize: 12,
                            fontWeight: FontWeight.w700,
                          ),
                        ),
                        Text(
                          '${_fmtMs(fx.startMs - clipStart)} – ${_fmtMs(fx.endMs - clipStart)}'
                          '  (${((fx.endMs - fx.startMs) / 1000).toStringAsFixed(1)} dtk)',
                          style: const TextStyle(
                            color: CfColors.textTertiary,
                            fontSize: 10.5,
                            fontFamily: 'monospace',
                          ),
                        ),
                      ],
                    ),
                  ),
                  IconButton(
                    tooltip: 'Hapus efek',
                    icon: const Icon(
                      Icons.delete_outline,
                      size: 17,
                      color: Colors.redAccent,
                    ),
                    onPressed: () => _timelineCtl.removeSegment(fx.id),
                  ),
                ],
              ),
            ),
          ),
          if (selected)
            Padding(
              padding: const EdgeInsets.fromLTRB(10, 0, 10, 8),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Wrap(
                    spacing: 5,
                    runSpacing: 5,
                    children: [
                      for (final o in kEffectPresets)
                        ChoiceChip(
                          visualDensity: VisualDensity.compact,
                          label: Text(
                            o.id,
                            style: const TextStyle(fontSize: 10.5),
                          ),
                          selected: o.id == fx.filter,
                          selectedColor: o.color.withValues(alpha: 0.25),
                          backgroundColor: CfColors.surface,
                          onSelected: (_) =>
                              _timelineCtl.updateEffect(fx.id, filter: o.id),
                        ),
                    ],
                  ),
                  Row(
                    children: [
                      const Text(
                        'Intensitas',
                        style: TextStyle(
                          color: CfColors.textSecondary,
                          fontSize: 11,
                        ),
                      ),
                      Expanded(
                        child: Slider(
                          value: fx.intensity.clamp(0.1, 1.0),
                          min: 0.1,
                          max: 1,
                          activeColor: p.color,
                          onChanged: (v) => _timelineCtl.updateEffect(
                            fx.id,
                            intensity: (v * 100).round() / 100,
                          ),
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

  String _presetDisplayName(String preset) {
    switch (preset) {
      case 'mozi_opus':
        return 'Mozi Opus';
      case 'burn_text':
        return 'Burn Text';
      case 'dramatic_bangers':
        return 'Dramatic Bangers';
      case 'golden_words':
        return 'Golden Words';
      case 'artistic':
        return 'Artistic';
      case 'fill_block':
        return 'Fill Block';
      case 'popping':
        return 'Popping';
      case 'futuristic':
        return 'Futuristic';
      case 'classical':
        return 'Classical';
      case 'classical_v2':
        return 'Classical V2';
      case 'rapid_modern':
        return 'Rapid Modern';
      case 'virality':
        return 'Virality';
      case 'movie':
        return 'Movie';
      case 'oldy':
        return 'Oldy';
      default:
        return 'Futuristic';
    }
  }

  Widget _buildCaptionsPanel(bool isDesktop) {
    final visualPresets = [
      {
        'id': 'mozi_opus',
        'name': 'Mozi Opus',
        'sample': 'MULAI INI',
        'color': const Color(0xFF22C55E),
      },
      {
        'id': 'burn_text',
        'name': 'Burn Text',
        'sample': 'CEPAT',
        'color': const Color(0xFF22C55E),
      },
      {
        'id': 'dramatic_bangers',
        'name': 'Dramatic Bange...',
        'sample': 'BANGERS',
        'color': const Color(0xFFFACC15),
      },
      {
        'id': 'golden_words',
        'name': 'Golden Words',
        'sample': 'GOLDEN',
        'color': const Color(0xFFEAB308),
      },
      {
        'id': 'artistic',
        'name': 'Artistic',
        'sample': 'ARTISTIC',
        'color': const Color(0xFFF97316),
      },
      {
        'id': 'fill_block',
        'name': 'Fill Block',
        'sample': 'FILL BLOCK',
        'color': Colors.white,
        'box': true,
      },
      {
        'id': 'popping',
        'name': 'Popping',
        'sample': 'POPPING',
        'color': const Color(0xFF22C55E),
      },
      {
        'id': 'futuristic',
        'name': 'Futuristic',
        'sample': 'FUTURE',
        'color': const Color(0xFF38BDF8),
      },
      {
        'id': 'classical',
        'name': 'Classical',
        'sample': 'Classical',
        'color': const Color(0xFF22C55E),
      },
      {
        'id': 'classical_v2',
        'name': 'Classical V2',
        'sample': 'Classy V2',
        'color': Colors.white,
      },
      {
        'id': 'rapid_modern',
        'name': 'Rapid Modern',
        'sample': 'CEPAT',
        'color': const Color(0xFF22C55E),
      },
      {
        'id': 'virality',
        'name': 'Virality',
        'sample': 'CEPAT',
        'color': Colors.white,
      },
      {
        'id': 'movie',
        'name': 'Movie',
        'sample': 'Movie',
        'color': const Color(0xFFFACC15),
      },
      {'id': 'oldy', 'name': 'Oldy', 'sample': 'Oldy', 'color': Colors.white70},
    ];

    return Column(
      children: [
        _panelHeader('Gaya Auto-Captions (PRD §16.1)', isDesktop: isDesktop),
        Expanded(
          child: ListView(
            padding: const EdgeInsets.all(CfSpace.s4),
            children: [
              GridView.builder(
                shrinkWrap: true,
                physics: const NeverScrollableScrollPhysics(),
                itemCount: visualPresets.length,
                gridDelegate: const SliverGridDelegateWithFixedCrossAxisCount(
                  crossAxisCount: 3,
                  mainAxisSpacing: 8,
                  crossAxisSpacing: 8,
                  childAspectRatio: 1.22,
                ),
                itemBuilder: (ctx, i) {
                  final p = visualPresets[i];
                  final isSelected = _captionPreset == p['id'];
                  final isBox = p['box'] == true;
                  return InkWell(
                    onTap: () => setState(() {
                      _captionPreset = p['id'] as String;
                      _showCaptions = true;
                    }),
                    borderRadius: BorderRadius.circular(10),
                    child: Stack(
                      children: [
                        Container(
                          width: double.infinity,
                          padding: const EdgeInsets.all(8),
                          decoration: BoxDecoration(
                            color: isSelected
                                ? const Color(
                                    0xFF1E3A8A,
                                  ).withValues(alpha: 0.35)
                                : CfColors.surfaceRaised,
                            borderRadius: BorderRadius.circular(10),
                            border: Border.all(
                              color: isSelected
                                  ? const Color(0xFF3B82F6)
                                  : CfColors.border,
                              width: isSelected ? 1.8 : 1.0,
                            ),
                          ),
                          child: Column(
                            mainAxisAlignment: MainAxisAlignment.center,
                            children: [
                              Container(
                                padding: isBox
                                    ? const EdgeInsets.symmetric(
                                        horizontal: 5,
                                        vertical: 2,
                                      )
                                    : EdgeInsets.zero,
                                decoration: isBox
                                    ? BoxDecoration(
                                        color: Colors.white,
                                        borderRadius: BorderRadius.circular(3),
                                      )
                                    : null,
                                child: Text(
                                  p['sample'] as String,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: TextStyle(
                                    color: isBox
                                        ? Colors.black
                                        : (p['color'] as Color),
                                    fontSize: 10,
                                    fontWeight: FontWeight.w900,
                                  ),
                                ),
                              ),
                              const SizedBox(height: 8),
                              Text(
                                p['name'] as String,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: TextStyle(
                                  color: isSelected
                                      ? const Color(0xFF60A5FA)
                                      : CfColors.textPrimary,
                                  fontSize: 11,
                                  fontWeight: FontWeight.w500,
                                ),
                              ),
                            ],
                          ),
                        ),
                        if (isSelected)
                          Positioned(
                            top: 5,
                            right: 5,
                            child: Container(
                              width: 16,
                              height: 16,
                              decoration: const BoxDecoration(
                                color: Color(0xFF3B82F6),
                                shape: BoxShape.circle,
                              ),
                              child: const Icon(
                                LucideIcons.check,
                                size: 10,
                                color: Colors.white,
                              ),
                            ),
                          ),
                      ],
                    ),
                  );
                },
              ),
              const SizedBox(height: 16),
              SwitchListTile(
                contentPadding: EdgeInsets.zero,
                activeTrackColor: CfColors.brand,
                title: const Text(
                  'Bakar Subtitle Otomatis',
                  style: TextStyle(color: CfColors.textPrimary, fontSize: 13),
                ),
                value: _showCaptions,
                onChanged: (v) => setState(() => _showCaptions = v),
              ),
              const SizedBox(height: 8),
              SizedBox(
                width: double.infinity,
                child: CfButton.primary(
                  label: 'Simpan Gaya Subtitle',
                  icon: LucideIcons.save,
                  onPressed: _handleApplySettings,
                ),
              ),
            ],
          ),
        ),
      ],
    );
  }

  void _openMediaTab() {
    setState(() {
      _activeTabIndex = _mediaTab;
      _showToolPanel = true;
    });
  }

  Future<void> _suggestAeAssetSlots(Clip clip) async {
    if (_aeSlotsSuggesting) return;
    setState(() => _aeSlotsSuggesting = true);
    try {
      final (slots, _) = await suggestBroll(
        ref,
        clip.id,
        variant: _aeSlotsVariant,
        styleId: clip.motionStyleId,
      );
      _aeSlotsVariant++;
      final added = _timelineCtl.setMediaSlots([
        for (final s in slots)
          {
            ...s,
            'asset_kind': s['asset_kind'] ?? s['kind'],
            'label':
                'AI · ${(s['asset_kind'] ?? s['kind'] ?? 'SLOT').toString().toUpperCase()} · ${s['visual'] ?? s['query_en'] ?? 'Aset'}',
          },
      ]);
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text(
              added == 0
                  ? 'Tidak ada slot baru (momen sudah terisi). Buka tab Media untuk mengisi.'
                  : '$added slot kosong siap diisi. Buka tab Media atau klik slot di atas.',
            ),
          ),
        );
      }
      _openMediaTab();
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text(e.toString()),
            backgroundColor: CfColors.error,
          ),
        );
      }
    } finally {
      if (mounted) setState(() => _aeSlotsSuggesting = false);
    }
  }

  void _ensureAeAssetSlots(Clip clip) {
    if (!_isMotionMode(clip)) return;
    if (_aeSlotsAutoForClip == clip.id) return;
    _aeSlotsAutoForClip = clip.id;
    // Auto-saran sekali bila belum ada slot (AE atau motion biasa).
    if (clip.emptyAssetSlots.isNotEmpty) return;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _suggestAeAssetSlots(clip);
    });
  }

  Widget _buildMultiTrackTimeline(Clip? clip, List<Clip> allClips) {
    if (clip == null) return const SizedBox.shrink();
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (_isMotionMode(clip))
          ValueListenableBuilder<int>(
            valueListenable: _playbackMs,
            builder: (context, ms, _) => MotionBeatsTimelineStrip(
              clip: clip,
              currentPlaybackMs: ms,
              onSeek: (ms) {
                _playbackMs.value = ms;
                if (!_previewBakeMode) {
                  _videoController?.seekTo(Duration(milliseconds: ms));
                }
              },
            ),
          ),
        if (_isMotionMode(clip)) ...[
          Builder(
            builder: (_) {
              _ensureAeAssetSlots(_currentClip ?? clip);
              return const SizedBox.shrink();
            },
          ),
          ValueListenableBuilder<int>(
            valueListenable: _playbackMs,
            builder: (context, ms, _) => AeAssetSlotsBar(
              clip: _currentClip ?? clip,
              currentPlaybackMs: ms,
              suggesting: _aeSlotsSuggesting,
              selectedSlotId: _aeSelectedSlotId,
              onSeek: (ms) {
                _playbackMs.value = ms;
                if (!_previewBakeMode) {
                  _videoController?.seekTo(Duration(milliseconds: ms));
                }
              },
              onOpenMediaTab: _openMediaTab,
              onSuggest: () => _suggestAeAssetSlots(_currentClip ?? clip),
              onSelectSlot: (s) => setState(() => _aeSelectedSlotId = s.id),
            ),
          ),
        ],
        if (_selectedCropMode == 'gaming' ||
            isGamingStyleId(ref.watch(selectedClipStyleProvider)))
          GamingCompositionPanel(
            clipId: clip.id,
            playheadMs: _playbackMs.value,
            isActiveOverride:
                (_currentClip?.editSpec?['gaming_composition_active'] as bool?),
            onCompositionSynced: () async {
              _markBakeStale();
              await _reloadClipAfterMotionConflict(clip.id);
              if (!mounted) return;
              final fresh = _currentClip;
              if (fresh != null) {
                setState(() {
                  _previewBakeMode = true;
                  _anglesLive.value = ClipAngle.fromEditSpec(fresh.editSpec);
                });
                await _loadMotionPreview(fresh, render: true, background: false);
              }
            },
          ),
        Expanded(
          child: ClipTimeline(
            fitHeight: true,
            controller: _timelineCtl,
            clip: clip,
            existingClips: allClips,
            currentPlaybackMs: _playbackMs.value,
            playbackListenable: _playbackMs,
            videoController: _videoController,
            onTrackTap: (tabIdx) => setState(() {
              _activeTabIndex = tabIdx;
              _showToolPanel = true;
              if (tabIdx != _angleTab) _angleEditId = null;
            }),
            onAngleTap: (a) {
              final c = _currentClip ?? clip;
              // Hook / angle dari timeline: pastikan [a] ada di daftar (jangan
              // tertimpa Grid full-klip atau merge split AI).
              var list = List<ClipAngle>.from(_angles);
              final idx = list.indexWhere((x) => x.id == a.id);
              if (idx < 0) {
                list = [...list, a]
                  ..sort((x, y) => x.startMs.compareTo(y.startMs));
                _setAngles(list, live: false);
              } else {
                final cur = list[idx];
                if (cur.startMs != a.startMs ||
                    cur.endMs != a.endMs ||
                    cur.x != a.x ||
                    cur.y != a.y ||
                    cur.zoom != a.zoom ||
                    cur.split != a.split) {
                  list[idx] = a;
                  _setAngles(list, live: false);
                } else if (!a.id.startsWith('angle_hook_')) {
                  // Marker Grid AI → pastikan angle split tersimpan agar bisa diedit.
                  final merged = ClipAngle.mergeSplitMoments(
                    list,
                    c.motionSpec,
                    c.startMs,
                  );
                  if (merged.length != list.length ||
                      (a.split &&
                          ClipAngle.activeAt(list, a.startMs)?.split != true)) {
                    _setAngles(merged, live: false);
                  }
                }
              }
              setState(() {
                _activeTabIndex = _angleTab;
                _showToolPanel = true;
                _angleEditPanel = 0;
                // Kunci edit ke angle yang diklik (Hook tetap Hook meski playhead bergerak).
                _angleEditId = a.id;
              });
              // Hook mandiri: playhead di blok sebelum IN, video ke sumber Hook.
              // Clip utama: playhead = video = start angle.
              if (a.id.startsWith('angle_hook_')) {
                final win = ClipAngle.resolveHookWindow(
                  c.editSpec,
                  c.startMs,
                  c.endMs,
                );
                _playbackMs.value = a.startMs;
                _videoController?.seekTo(
                  Duration(milliseconds: win.srcStartMs),
                );
              } else {
                _videoController?.seekTo(Duration(milliseconds: a.startMs));
                _playbackMs.value = a.startMs;
              }
            },
            onAnglesChanged:
                (angles, {required live, suppressSplitRanges = const []}) {
                  // Seret/panjang/hapus Grid di timeline → path simpan angle yang sama.
                  _setAngles(
                    angles,
                    live: live,
                    suppressSplitRanges: suppressSplitRanges,
                  );
                  if (!live && mounted && suppressSplitRanges.isEmpty) {
                    setState(() {
                      _activeTabIndex = _angleTab;
                      _showToolPanel = true;
                      _angleEditPanel = 0;
                    });
                  }
                },
            onFlashBlurChanged: (nextMotion) async {
              final c = _currentClip ?? clip;
              final updated = c.copyWith(motionSpec: nextMotion);
              setState(() => _currentClip = updated);
              _markBakeStale();
              await _editCtl.enqueueAndFlush(c.id, {
                'motion_spec': nextMotion,
              }, invalidate: false);
            },
            onFlashBlurTap: (atMs) {
              final c = _currentClip ?? clip;
              _showFlashBlurGenerator(c, atMs: atMs);
            },
            onEditSpecChanged: (patch) {
              final mediaChanged =
                  patch.containsKey('timeline_segments') ||
                  patch.containsKey('media_enabled');
              setState(() {
                if (patch.containsKey('show_headline')) {
                  _showHeadline = patch['show_headline'] as bool;
                }
                if (patch.containsKey('hook_headline')) {
                  _headlineController.text = patch['hook_headline'] as String;
                }
                if (patch.containsKey('show_captions')) {
                  _showCaptions = patch['show_captions'] as bool;
                }
                if (patch.containsKey('volume')) {
                  _volumeLevel = (patch['volume'] as num).toDouble();
                  _syncLiveProxyVolume();
                }
                // Sinkron state lokal — jangan biarkan liveEditSpec menimpa
                // cold_open/hook dari patch timeline (enabled:false, timeline_only).
                if (patch['cold_open'] is Map) {
                  final co = patch['cold_open'] as Map;
                  _coldOpenEnabled = co['enabled'] == true;
                  if (co['start_ms'] is num) {
                    _coldOpenStartMs = (co['start_ms'] as num).toInt();
                  }
                  if (co['end_ms'] is num) {
                    _coldOpenEndMs = (co['end_ms'] as num).toInt();
                  }
                  if (co.containsKey('text')) {
                    _coldOpenText = co['text'] as String?;
                  }
                }
                if (patch['hook_footage'] is Map) {
                  final hf = patch['hook_footage'] as Map;
                  _hookFootageEnabled = hf['enabled'] == true;
                  if (hf['file'] != null) {
                    _hookFootageFile = hf['file'] as String?;
                  }
                  if (hf['duration_ms'] is num) {
                    _hookFootageDurationMs = (hf['duration_ms'] as num).toInt();
                  }
                  if (hf.containsKey('label')) {
                    _hookFootageLabel = hf['label'] as String?;
                  }
                }
                _showIntroOutro =
                    _closeFootageEnabled ||
                    _hookFootageEnabled ||
                    _coldOpenEnabled;
                // Selalu merge ke edit_spec lokal (pertahankan media/SFX/efek).
                final mergedSpec = {...?_currentClip?.editSpec, ...patch};
                _currentClip = _currentClip?.copyWith(editSpec: mergedSpec);
              });
              // cold_open/hook berubah → bake lama (prepend mentah) harus invalid.
              if (patch.containsKey('cold_open') ||
                  patch.containsKey('hook_footage')) {
                _markBakeStale();
              }
              // Media/B-roll: simpan edit_spec saja (jangan kirim motion_spec +
              // invalidate tiap tick — itu yang membuat segmen media hilang).
              if (mediaChanged) {
                final c = _currentClip;
                if (c != null) {
                  final media = TimelineMedia.fromEditSpec(c.editSpec);
                  final audio = c.editSpec?['timeline_segments'];
                  final audioList = audio is Map ? audio['audio'] : null;
                  final audioFp = audioList is List
                      ? audioList
                            .whereType<Map>()
                            .map(
                              (m) =>
                                  '${m['id']}|${m['file']}|${m['sfx_id']}|${m['start_ms']}|${m['end_ms']}|${m['vol']}',
                            )
                            .join(';')
                      : '';
                  // Struktur: file/mode/blend/waktu — kunci beat, bukan geser X/Y.
                  final structureFp = media
                      .map(
                        (m) =>
                            '${m.id}|${m.file}|${m.mode}|${m.blend}|${m.startMs}|${m.endMs}',
                      )
                      .join(';');
                  // Bingkai AE (Zoom klip / crop / Lebar-Tinggi / X-Y) → idle bake Preview.
                  final lookFp = media
                      .map(
                        (m) =>
                            '${m.id}|cz:${m.contentZoom.toStringAsFixed(2)}'
                            '|c:${m.crop.toStringAsFixed(2)}'
                            '|cy:${m.cropY.toStringAsFixed(2)}'
                            '|s:${m.scale.toStringAsFixed(2)}'
                            '|sy:${m.scaleY.toStringAsFixed(2)}'
                            '|x:${m.x.toStringAsFixed(2)}'
                            '|y:${m.y.toStringAsFixed(2)}',
                      )
                      .join(';');
                  final bakeFp = '$structureFp|$lookFp#a:$audioFp';
                  final structural =
                      structureFp != (_mediaStructureFingerprint ?? '');
                  final bakeChanged = bakeFp != _mediaBakeFingerprint;
                  _mediaStructureFingerprint = structureFp;
                  _mediaBakeFingerprint = bakeFp;

                  // Kunci beat hanya saat struktur media berubah (file/mode), bukan X/Y/zoom.
                  if (structural && c.hasMotionPlan) {
                    final rel = _playbackMs.value - c.startMs;
                    final locked = lockBeatAt(c.motionSpec, rel);
                    if (locked != null) {
                      _currentClip = c.copyWith(motionSpec: locked);
                    }
                  }

                  _mediaPersistTimer?.cancel();
                  _mediaPersistTimer = Timer(
                    Duration(milliseconds: structural ? 200 : 450),
                    () async {
                      final latest = _currentClip;
                      if (latest == null || !mounted) return;
                      _editCtl.enqueue(
                        latest.id,
                        {'edit_spec': latest.editSpec},
                        invalidate: false,
                        debounceMs: structural ? 200 : 450,
                      );
                      // Zoom/crop/ukuran: ikut antrian idle bake (9 dtk), sama file/mode.
                      if (bakeChanged) _markBakeStale();
                    },
                  );
                }
              }
            },
            sourceDurationMs: _sourceDurationMsFor(clip),
            onTrimDragStart: () {
              if (_previewBakeMode && mounted) {
                setState(() => _previewBakeMode = false);
                _syncLiveProxyVolume();
              }
            },
            onSeek: (value) {
              if (_previewBakeMode &&
                  (value < clip.startMs || value > clip.endMs)) {
                setState(() => _previewBakeMode = false);
                _syncLiveProxyVolume();
              }
              _playbackMs.value = value;
              if (!_previewBakeMode) {
                _videoController?.seekTo(Duration(milliseconds: value));
              }
            },
            onTrim: (startMs, endMs) =>
                _handleTimelineTrim(clip, startMs, endMs),
          ),
        ),
      ],
    );
  }
}

class _EditorToolTabs extends StatelessWidget {
  const _EditorToolTabs({
    required this.activeTabIndex,
    required this.onTabSelected,
  });

  final int activeTabIndex;
  final ValueChanged<int> onTabSelected;

  @override
  Widget build(BuildContext context) {
    final bottomInset = MediaQuery.paddingOf(context).bottom;
    final items = [
      {'icon': LucideIcons.crop, 'label': 'Format'},
      {'icon': LucideIcons.music, 'label': 'Audio'},
      {'icon': LucideIcons.type, 'label': 'Text'},
      {'icon': LucideIcons.sparkles, 'label': 'Effects'},
      {'icon': LucideIcons.layers, 'label': 'Overlay'},
      {'icon': LucideIcons.subtitles, 'label': 'Captions'},
      {'icon': LucideIcons.imagePlus, 'label': 'Media'},
      {'icon': LucideIcons.scanFace, 'label': 'Angle'},
      {'icon': LucideIcons.moveHorizontal, 'label': 'Range'},
    ];

    return Container(
      height: 64 + bottomInset,
      padding: EdgeInsets.only(bottom: bottomInset),
      decoration: const BoxDecoration(
        color: CfColors.surface,
        border: Border(top: BorderSide(color: CfColors.border)),
      ),
      child: LayoutBuilder(
        builder: (context, constraints) {
          if (constraints.maxWidth < items.length * 64) {
            return ListView.separated(
              scrollDirection: Axis.horizontal,
              padding: const EdgeInsets.symmetric(horizontal: 6),
              itemCount: items.length,
              separatorBuilder: (_, _) => const SizedBox(width: 2),
              itemBuilder: (_, i) => SizedBox(
                width: 64,
                child: _TabItem(
                  icon: items[i]['icon'] as IconData,
                  label: items[i]['label'] as String,
                  isSelected: activeTabIndex == i,
                  onTap: () => onTabSelected(i),
                ),
              ),
            );
          }
          return Row(
            children: List.generate(items.length, (i) {
              return Expanded(
                child: _TabItem(
                  icon: items[i]['icon'] as IconData,
                  label: items[i]['label'] as String,
                  isSelected: activeTabIndex == i,
                  onTap: () => onTabSelected(i),
                ),
              );
            }),
          );
        },
      ),
    );
  }
}

class _EditorToolTabsVertical extends StatelessWidget {
  const _EditorToolTabsVertical({
    required this.activeTabIndex,
    required this.onTabSelected,
  });

  final int activeTabIndex;
  final ValueChanged<int> onTabSelected;

  @override
  Widget build(BuildContext context) {
    final items = [
      {'icon': LucideIcons.crop, 'label': 'Format'},
      {'icon': LucideIcons.music, 'label': 'Audio'},
      {'icon': LucideIcons.type, 'label': 'Text'},
      {'icon': LucideIcons.sparkles, 'label': 'Effects'},
      {'icon': LucideIcons.layers, 'label': 'Overlay'},
      {'icon': LucideIcons.subtitles, 'label': 'Captions'},
      {'icon': LucideIcons.imagePlus, 'label': 'Media'},
      {'icon': LucideIcons.scanFace, 'label': 'Angle'},
      {'icon': LucideIcons.moveHorizontal, 'label': 'Range'},
    ];

    return ListView.builder(
      padding: const EdgeInsets.symmetric(vertical: CfSpace.s3),
      itemCount: items.length,
      itemBuilder: (ctx, i) => _TabItem(
        icon: items[i]['icon'] as IconData,
        label: items[i]['label'] as String,
        isSelected: activeTabIndex == i,
        onTap: () => onTabSelected(i),
      ),
    );
  }
}

class _TabItem extends StatelessWidget {
  const _TabItem({
    required this.icon,
    required this.label,
    required this.isSelected,
    required this.onTap,
  });

  final IconData icon;
  final String label;
  final bool isSelected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final color = isSelected ? const Color(0xFF3B82F6) : CfColors.textSecondary;

    return InkWell(
      onTap: onTap,
      borderRadius: BorderRadius.circular(8),
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 3),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(icon, size: 18, color: color),
            const SizedBox(height: 3),
            Text(
              label,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: TextStyle(
                color: color,
                fontSize: 10,
                fontWeight: isSelected ? FontWeight.w600 : FontWeight.w400,
              ),
            ),
          ],
        ),
      ),
    );
  }
}

class _SfxItem {
  const _SfxItem(
    this.id,
    this.label,
    this.file,
    this.durationMs, [
    this.aliases = const [],
  ]);
  final String id;
  final String label;
  final String file;
  final int durationMs;
  final List<String> aliases;
}

class _LiveSfxCue {
  const _LiveSfxCue({
    required this.id,
    required this.startMs,
    required this.endMs,
    required this.file,
    required this.vol,
  });
  final String id;
  final int startMs;
  final int endMs;
  final String file;
  final double vol;
}

/// Putar one-shot SFX saat playhead Live Edit masuk rentang segmen audio.
class _LiveSfxMixer {
  final Set<String> _fired = {};
  final List<AudioPlayer> _active = [];
  final List<Process> _ffplays = [];
  int _lastMs = -1;

  bool get hasActive => _active.isNotEmpty || _ffplays.isNotEmpty;

  static List<_LiveSfxCue> cuesFromEditSpec(Map<String, dynamic>? editSpec) {
    final tl = editSpec?['timeline_segments'];
    if (tl is! Map) return const [];
    final audio = tl['audio'];
    if (audio is! List) return const [];
    final out = <_LiveSfxCue>[];
    for (final raw in audio) {
      if (raw is! Map) continue;
      final m = Map<String, dynamic>.from(raw);
      final file = (m['file'] as String?)?.trim() ?? '';
      final sfxId = (m['sfx_id'] as String?)?.trim() ?? '';
      if (file.isEmpty && sfxId.isEmpty) continue;
      final start = (m['start_ms'] as num?)?.toInt();
      if (start == null) continue;
      final endRaw = (m['end_ms'] as num?)?.toInt() ?? (start + 500);
      // Jendela trigger min 600ms: blok visual SFX pendek lebih lebar dari durasi file.
      final end = endRaw > start + 600 ? endRaw : start + 600;
      final id = (m['id'] as String?)?.trim().isNotEmpty == true
          ? m['id'] as String
          : '$sfxId@$start';
      final resolved = file.isNotEmpty ? file : 'assets/sfx/$sfxId.wav';
      out.add(
        _LiveSfxCue(
          id: id,
          startMs: start,
          endMs: end,
          file: resolved,
          vol: ((m['vol'] as num?)?.toDouble() ?? 0.7).clamp(0.2, 1.0),
        ),
      );
    }
    return out;
  }

  void resetPass() {
    _fired.clear();
    _lastMs = -1;
    for (final p in _ffplays) {
      try {
        p.kill();
      } catch (_) {}
    }
    _ffplays.clear();
  }

  void tick(int ms, List<_LiveSfxCue> cues, {required bool playing}) {
    if (!playing) {
      resetPass();
      return;
    }
    if (_lastMs >= 0 && ms + 120 < _lastMs) {
      _fired.clear(); // seek mundur → boleh trigger ulang
    }
    _lastMs = ms;
    for (final c in cues) {
      if (_fired.contains(c.id)) continue;
      // Fire begitu playhead berada di dalam rentang segmen (termasuk start di tengah blok).
      if (ms >= c.startMs && ms < c.endMs) {
        _fired.add(c.id);
        unawaited(playFile(c.file, vol: c.vol));
      }
    }
  }

  Future<void> playFile(String file, {double vol = 0.85}) async {
    final player = AudioPlayer();
    _active.add(player);
    void retainUntilDone() {
      player.onPlayerComplete.listen((_) async {
        await player.dispose();
        _active.remove(player);
      });
    }

    try {
      await player.setReleaseMode(ReleaseMode.release);
      await player.setVolume(vol.clamp(0.05, 1.0));

      final assetKey = file.startsWith('assets/') ? file : 'assets/$file';
      final assetRel = assetKey.substring('assets/'.length);

      // Windows: file lokal → ffplay dulu (campur bersih dengan video_player).
      if (!kIsWeb) {
        final direct = File(file);
        if (direct.existsSync()) {
          final absPath = direct.absolute.path;
          final volPct = (vol.clamp(0.0, 1.0) * 100).round().clamp(1, 100);
          debugPrint('LiveSfx ffplay $absPath vol=$volPct');
          try {
            final proc = await Process.start('ffplay', [
              '-nodisp',
              '-autoexit',
              '-loglevel',
              'quiet',
              '-volume',
              '$volPct',
              absPath,
            ]);
            _ffplays.add(proc);
            proc.exitCode.then((_) => _ffplays.remove(proc));
            await player.dispose();
            _active.remove(player);
            return;
          } catch (e) {
            debugPrint('LiveSfx ffplay fail: $e');
          }
          try {
            await player.play(DeviceFileSource(absPath));
            retainUntilDone();
            return;
          } catch (e) {
            debugPrint('LiveSfx DeviceFileSource fail: $e');
          }
        }
        final roots = <String>[
          file,
          'D:/flutterproject/Clipforge/app/$assetKey',
          'D:/flutterproject/Clipforge/assets/$assetRel',
          'D:/flutterproject/Clipforge/$assetKey',
          assetKey,
          '../$assetKey',
          '../../$assetKey',
        ];
        try {
          final dir = File(Platform.resolvedExecutable).parent.path;
          roots.addAll([
            '$dir/data/flutter_assets/$assetKey',
            '$dir/$assetKey',
            '$dir/../$assetKey',
            '$dir/../../$assetKey',
            '$dir/../../../app/$assetKey',
            '$dir/../../../assets/$assetRel',
          ]);
        } catch (_) {}
        for (final p in roots) {
          final f = File(p.replaceAll('/', Platform.pathSeparator));
          if (!f.existsSync()) continue;
          debugPrint('LiveSfx play file ${f.path}');
          await player.play(DeviceFileSource(f.path));
          retainUntilDone();
          return;
        }
      }

      try {
        await player.play(AssetSource(assetRel));
        debugPrint('LiveSfx play asset $assetRel');
        retainUntilDone();
        return;
      } catch (e) {
        debugPrint('LiveSfx AssetSource miss $assetRel: $e');
      }

      debugPrint('LiveSfx: gagal putar $file');
      await player.dispose();
      _active.remove(player);
    } catch (e) {
      debugPrint('LiveSfx play error: $e');
      await player.dispose();
      _active.remove(player);
    }
  }

  void dispose() {
    resetPass();
    for (final p in List<AudioPlayer>.from(_active)) {
      p.dispose();
    }
    _active.clear();
  }
}

/// Lencana elemen Live yang hanya perkiraan dibanding export FFmpeg (§13.9).
class _ApproxBadge extends StatelessWidget {
  const _ApproxBadge({required this.label});

  final String label;

  @override
  Widget build(BuildContext context) {
    return IgnorePointer(
      child: DecoratedBox(
        decoration: BoxDecoration(
          color: Colors.black.withValues(alpha: 0.55),
          borderRadius: BorderRadius.circular(4),
          border: Border.all(
            color: const Color(0xFFF59E0B).withValues(alpha: 0.7),
          ),
        ),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 2),
          child: Text(
            label,
            style: const TextStyle(
              color: Color(0xFFFBBF24),
              fontSize: 9,
              fontWeight: FontWeight.w700,
              letterSpacing: 0.2,
            ),
          ),
        ),
      ),
    );
  }
}

List<_SfxItem> _parseSfxCatalog(String raw) {
  final map = (const JsonDecoder().convert(raw) as Map).cast<String, dynamic>();
  final list = map['sfx'];
  if (list is! List) return const [];
  final out = <_SfxItem>[];
  final seen = <String>{};
  for (final e in list.whereType<Map>()) {
    final id = (e['id'] as String?)?.trim() ?? '';
    final file = (e['file'] as String?)?.trim() ?? '';
    if (id.isEmpty || file.isEmpty || !seen.add(id)) continue;
    final aliases =
        (e['aliases'] as List?)?.whereType<String>().toList() ?? const [];
    final label = id
        .split('_')
        .map((w) => w.isEmpty ? w : '${w[0].toUpperCase()}${w.substring(1)}')
        .join(' ');
    out.add(
      _SfxItem(
        id,
        label,
        file,
        (e['duration_ms'] as num?)?.toInt() ?? 400,
        aliases.map((a) => a.toLowerCase()).toList(),
      ),
    );
  }
  return out;
}
