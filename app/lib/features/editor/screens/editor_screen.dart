// ignore_for_file: unused_element_parameter, unused_field, prefer_final_fields
import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:math' as math;
import 'dart:ui';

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
import '../../../core/models/caption.dart';
import '../../../core/models/clip.dart';
import '../../../core/models/transcript_word.dart';
import '../../../core/providers/clipforge_providers.dart';
import '../../../core/responsive/adaptive_layout.dart';
import '../../../core/theme/cf_colors.dart';
import '../../../core/theme/cf_radius.dart';
import '../../../core/theme/cf_space.dart';
import '../../../core/widgets/cf_button.dart';
import '../../../core/widgets/capcut_caption_overlay.dart';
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
import '../../../core/models/clip_angle.dart';
import '../../../core/widgets/angle_framed_video.dart';
import '../widgets/angle_panel.dart';
import '../../../core/providers/media_providers.dart';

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
  bool _dragOver = false;
  bool _showToolPanel = true;

  // --- State Top Bar & Export ---
  String _exportResolution = '1080p';

  // --- State Tab 0: Format & Crop (Grid 2 Kolom) ---
  String _selectedAspectRatio = '9:16';
  String _selectedCropMode = 'blur_bg';

  // --- State Tab 2: Text & Typography (Template Hook Visual) ---
  late TextEditingController _headlineController;
  bool _showHeadline = true;
  String _hookTemplate = 'classy';
  String _selectedFont = 'Geist';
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
  bool _showTimerBar = true;
  bool _showIntroOutro = false;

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
  int? _pendingTrimStartMs;
  int? _pendingTrimEndMs;
  String? _loadedClipId;
  int? _loadedStartMs;
  int? _loadedEndMs;

  Clip? _currentClip;

  /// Tick reset terakhir yang sudah diterapkan ke state lokal Editor.
  int _appliedResetTick = 0;

  /// Mix SFX timeline ke Live Edit (Preview Motion sudah di-bake FFmpeg).
  final _LiveSfxMixer _liveSfx = _LiveSfxMixer();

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

  void _initEditSettingsFromClip(Clip clip) {
    final spec = clip.editSpec ?? {};
    _selectedAspectRatio = spec['aspect_ratio'] as String? ?? '9:16';
    final rawCrop = spec['crop_mode'] as String? ?? 'blur_bg';
    _selectedCropMode = rawCrop == 'center'
        ? 'auto_frame'
        : rawCrop == 'blur_fill'
        ? 'blur_bg'
        : rawCrop;
    _hookTemplate = spec['hook_template'] as String? ?? 'classy';
    _selectedFont = spec['font'] as String? ?? 'Geist';
    _selectedWeight = spec['weight'] as String? ?? 'Regular';
    _selectedAlignIndex = (spec['align'] as num?)?.toInt() ?? 1;
    _selectedCaseIndex = (spec['case'] as num?)?.toInt() ?? 0;
    _showHeadline = spec['show_headline'] as bool? ?? true;
    _noiseReduction = spec['noise_reduction'] as bool? ?? true;
    _loudnessNormalization = spec['loudness_norm'] as bool? ?? true;
    _volumeLevel = (spec['volume'] as num?)?.toDouble() ?? 1.0;
    _showWatermark = spec['watermark'] as bool? ?? true;
    _watermarkText = spec['watermark_text'] as String? ?? '@username';
    _watermarkController.text = _watermarkText;
    _watermarkOutlinePx = (spec['watermark_outline'] as num?)?.toInt() ?? 1;
    _showTimerBar = spec['timer_bar'] as bool? ?? true;
    _showCaptions = spec['show_captions'] as bool? ?? true;
    _exportResolution = spec['resolution'] as String? ?? '1080p';
    _editorMode = spec['editor_mode'] as String?;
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
      _mediaBakeFingerprint = null;
      _aeSelectedSlotId = null;
      _aeSlotsAutoForClip = null;
      _aeSlotsVariant = 0;
      _aeSlotsSuggesting = false;
      _captionInitialized = false;
    });
    ref.invalidate(clipMediaProvider(cleared.id));
    ref.invalidate(motionTextLayoutProvider(cleared.id));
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
          style: TextStyle(color: CfColors.textSecondary, fontSize: 13, height: 1.4),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(ctx).pop(false),
            child: const Text('Batal', style: TextStyle(color: CfColors.textSecondary)),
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
      ScaffoldMessenger.of(context).showSnackBar(const SnackBar(
        backgroundColor: CfColors.surfaceRaised,
        content: Text(
          'Reset klip gagal. Cek backend lalu coba lagi.',
          style: TextStyle(color: CfColors.textPrimary),
        ),
      ));
      return;
    }

    _appliedResetTick = ref.read(clipResetTicksProvider.notifier).of(clip.id);
    _applyLocalClipReset(clip);
    if (!mounted) return;
    ScaffoldMessenger.of(context).showSnackBar(const SnackBar(
      backgroundColor: CfColors.surfaceRaised,
      content: Text(
        'Klip direset ke kondisi asli.',
        style: TextStyle(color: CfColors.textPrimary),
      ),
    ));
  }

  /// Membuat objek Clip dengan editSpec live dari state Editor saat ini
  /// agar ClipTimeline dan ReviewScreen selalu menerima state terbaru.
  Clip? get _liveSyncedClip {
    final clip = _currentClip;
    if (clip == null) return null;
    final currentCaptions =
        (clip.editSpec?['captions'] as Map<String, dynamic>?) ?? {};
    final mergedCaptions = Map<String, dynamic>.from(currentCaptions)
      ..['preset'] = _captionPreset
      ..['active_word_color'] = _captionActiveColor
      ..['position_y'] = _captionPositionY
      ..['uppercase'] = _captionUppercase
      ..['animation'] = _captionAnimation
      ..['font_size'] = _captionFontSize
      ..['words_per_page'] = 3;

    final liveEditSpec = {
      ...?clip.editSpec,
      'aspect_ratio': _selectedAspectRatio,
      'crop_mode': _selectedCropMode,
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
      'timer_bar': _showTimerBar,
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

  /// Ctrl+V di luar kolom teks: tempel gambar / file yang disalin ke timeline.
  bool _onPasteKey(KeyEvent e) {
    if (e is! KeyDownEvent || e.logicalKey != LogicalKeyboardKey.keyV) return false;
    if (!HardwareKeyboard.instance.isControlPressed) return false;
    if (!mounted || ModalRoute.of(context)?.isCurrent != true) return false;
    final ctx = FocusManager.instance.primaryFocus?.context;
    if (ctx != null &&
        (ctx.widget is EditableText ||
            ctx.findAncestorWidgetOfExactType<EditableText>() != null)) {
      return false;
    }
    if (_timelineCtl.pasteSegments()) return true;
    final a = _mediaActions;
    if (a == null) return false;
    _addMediaFrom(a.pasteFromClipboard, emptyMessage: null);
    return true;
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
      messenger.showSnackBar(SnackBar(
        backgroundColor: CfColors.surfaceHigh,
        content: Text(placed == items.length
            ? '${items.length} media ditaruh di track Media.'
            : '${items.length} media masuk library; $placed muat di timeline.'),
      ));
    } catch (e) {
      messenger.showSnackBar(SnackBar(
        backgroundColor: Colors.red.shade800,
        content: Text(e.toString().replaceFirst(RegExp(r'^ApiException( \(\d+\))?: '), '')),
      ));
    }
  }

  Timer? _textLayoutSave;

  static const int _angleTab = 7;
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

  bool get _isAngleTab => _activeTabIndex == _angleTab && _showToolPanel;

  /// Angle sudah diubah tetapi video motion belum dirender ulang: Live Edit menampilkan
  /// klip asli yang di-frame sesuai angle sampai render latar selesai.
  bool _angleDirty = false;

  /// Dipakai agar Preview Motion selalu memuat ulang setelah render angle (mtime Windows kadang sama).
  int _motionPreviewGen = 0;

  List<ClipAngle> get _angles => _anglesLive.value.isNotEmpty
      ? _anglesLive.value
      : ClipAngle.fromEditSpec(_currentClip?.editSpec);

  void _syncAnglesLive([Clip? clip]) {
    _anglesLive.value = ClipAngle.fromEditSpec((clip ?? _currentClip)?.editSpec);
  }

  /// Format kanvas yang benar-benar dipakai render: framing gaya klip menang atas tab Format.
  String get _effectiveCropMode {
    final motion = _currentClip?.motionSpec;
    final style = motion?['clip_style'];
    final camera = style is Map ? style['camera'] : null;
    final framing = camera is Map ? camera['framing'] : null;
    switch (framing) {
      case 'crop':
      case 'frame_3x4':
        return 'auto_frame';
      case 'letterbox':
        return 'black_bg';
      case 'blur_fill':
        return 'blur_bg';
    }
    final beats = motion?['beats'];
    if (beats is List &&
        beats.isNotEmpty &&
        beats.first is Map &&
        (beats.first as Map)['camera'] == 'CAM_PUNCH_IN_SPEAKER') {
      return 'auto_frame';
    }
    return _selectedCropMode;
  }

  /// [live] true: hanya perbarui Live Edit (tanpa setState penuh / tanpa render preview).
  /// [live] false: commit ke edit_spec + debounce simpan ringan & Preview Motion.
  void _setAngles(List<ClipAngle> angles, {bool live = false}) {
    final clip = _currentClip;
    if (clip == null) return;
    final spec = {...?clip.editSpec, 'reframe': ClipAngle.toEditSpec(angles)};
    _currentClip = clip.copyWith(editSpec: spec);
    _anglesLive.value = List<ClipAngle>.from(angles);
    if (!_angleDirty) {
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
    // Simpan edit_spec saja (tanpa invalidate caption/clips) lalu render preview di latar.
    _angleSave = Timer(const Duration(milliseconds: 160), () async {
      final c = _currentClip;
      if (c == null) return;
      await updateClipData(ref, c.id, {'edit_spec': c.editSpec});
      if (mounted) {
        _scheduleMotionRefresh(delayMs: 250, angleOnly: true);
      }
    });
  }

  /// Ubah angle di playhead; bila playhead belum punya angle, buat segmen di rentang kosongnya.
  void _editAngleAtPlayhead(
    ClipAngle Function(ClipAngle a) fn, {
    bool live = false,
  }) {
    final clip = _currentClip;
    if (clip == null) return;
    final angles = _angles;
    final ms = _playbackMs.value;
    var target = ClipAngle.activeAt(angles, ms);
    var list = angles;
    if (target == null) {
      target = ClipAngle.newAt(angles, ms, clip.startMs, clip.endMs);
      if (target == null) return;
      list = [...angles, target];
    }
    final next = fn(target);
    _setAngles(
      [for (final a in list) a.id == target.id ? next : a],
      live: live,
    );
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
          final a = ClipAngle.activeAt(_angles, _playbackMs.value);
          if (a == null || !a.split) return;
          final i = local.dy < h / 2 ? 0 : 1;
          if (i != _angleEditPanel) setState(() => _angleEditPanel = i);
        }

        void pan(Offset d) {
          editView((v, split) {
            if (split || _effectiveCropMode == 'auto_frame') {
              final win = v.cropWindow(
                srcAspect: controller.value.aspectRatio,
                targetAspect: split ? AnglePanel.panelAspect : 9 / 16,
              );
              return v.copyWith(
                x: v.x - d.dx / w * win.width,
                y: v.y - d.dy / (split ? h / 2 : h) * win.height,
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
              final a = ClipAngle.activeAt(_angles, _playbackMs.value);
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
                final a = ClipAngle.activeAt(_angles, ms);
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
      updateClipData(ref, synced.id, {'edit_spec': synced.editSpec});
    }
  }

  Widget _buildModeSwitch(Clip? clip) {
    final hasMotion = (clip?.hasMotionPlan ?? false);
    final motion = _isMotionMode(clip);
    Widget seg(String mode, String label, IconData icon, bool active,
        {String? disabledTip}) {
      final enabled = disabledTip == null;
      final color = active
          ? Colors.white
          : enabled
              ? CfColors.textSecondary
              : CfColors.textTertiary;
      return Tooltip(
        message: disabledTip ??
            (mode == 'motion'
                ? 'Edit teks motion (geser & ubah ukuran) + preview hasil render motion'
                : 'Edit biasa: caption karaoke & hook, satu preview besar'),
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
          seg('motion', 'Motion', LucideIcons.sparkles, motion,
              disabledTip: hasMotion
                  ? null
                  : 'Belum ada motion plan. Generate AI Motion di halaman Review dulu.'),
          seg('plain', 'Tanpa Motion', LucideIcons.film, !motion),
        ],
      ),
    );
  }

  /// Simpan posisi teks motion hasil geser/resize ke edit_spec.text_layout (`null` = kembali otomatis).
  void _setTextXform(String key, TextXform? xform) {
    final clip = _currentClip;
    if (clip == null) return;
    final spec = {...?clip.editSpec};
    final tl = Map<String, dynamic>.from(spec['text_layout'] as Map? ?? const {});
    if (xform == null) {
      tl.remove(key);
    } else {
      tl[key] = xform.toJson();
    }
    spec['text_layout'] = tl;
    setState(() => _currentClip = clip.copyWith(editSpec: spec));
    _textLayoutSave?.cancel();
    _textLayoutSave = Timer(const Duration(milliseconds: 500), () async {
      final synced = _liveSyncedClip;
      if (synced == null) return;
      await updateClipData(ref, synced.id, {'edit_spec': synced.editSpec});
      if (!mounted) return;
      ref.invalidate(motionTextLayoutProvider(synced.id));
      _scheduleMotionRefresh();
    });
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
    _angleSave?.cancel();
    HardwareKeyboard.instance.removeHandler(_onPasteKey);
    _videoController?.removeListener(_onVideoTick);
    _videoController?.dispose();
    _headlineController.dispose();
    _watermarkController.dispose();
    _playbackMs.dispose();
    _anglesLive.dispose();
    _timelineCtl.dispose();
    _motionRefreshTimer?.cancel();
    _liveSfx.dispose();
    super.dispose();
  }

  String? _motionPreviewUrl;

  /// Video motion tanpa teks (kamera, efek, B-roll) untuk latar Live Edit mode Motion.
  String? _motionBaseUrl;

  /// Klip yang preview motion-nya sudah dicek/dimuat (cek cache hanya sekali per klip).
  String? _motionPreviewClipId;

  Timer? _motionRefreshTimer;
  /// Sidik jari media yang memaksa bake ulang (file/mode/blend), bukan hanya X/Y.
  String? _mediaBakeFingerprint;

  /// Render ulang Preview Motion di latar (preview lama tetap tampil).
  bool _motionRefreshing = false;
  bool _motionRefreshQueued = false;

  /// Preview yang tampil dibuat dari pengaturan lama (sedang/akan diperbarui).
  bool _motionPreviewStale = false;

  /// Perubahan di Live Edit ikut ke Preview Motion: render ulang otomatis sesaat setelah edit terakhir.
  /// [angleOnly] true: jangan jalankan `_handleApplySettings` penuh (invalidate caption/clips bikin UI lag).
  void _scheduleMotionRefresh({int delayMs = 1200, bool angleOnly = false}) {
    final clip = _currentClip;
    if (clip == null || !_isMotionMode(clip)) return;
    if (_motionPreviewUrl != null && !_motionPreviewStale && mounted) {
      setState(() => _motionPreviewStale = true);
    }
    _motionRefreshTimer?.cancel();
    _motionRefreshTimer = Timer(Duration(milliseconds: delayMs), () {
      final c = _currentClip;
      if (mounted && c != null) {
        _loadMotionPreview(
          c,
          render: true,
          background: true,
          skipHeavyApply: angleOnly,
        );
      }
    });
  }

  /// [render] false: hanya pakai preview yang sudah ada (instan); bila sudah basi tetap
  /// ditampilkan lalu diperbarui otomatis di latar.
  /// [render] true: simpan pengaturan editor dulu, lalu render bila preview tidak cocok lagi.
  /// [background] true: preview lama tetap diputar selama render (otomatis bila sudah ada preview).
  Future<void> _loadMotionPreview(
    Clip clip, {
    bool render = false,
    bool background = false,
    /// Angle/range/zoom: edit_spec sudah disimpan; lewati update caption + invalidate provider.
    bool skipHeavyApply = false,
  }) async {
    background = background ||
        (render && _motionPreviewUrl != null && _motionPreviewClipId == clip.id);
    if (background) {
      if (_motionRefreshing) {
        _motionRefreshQueued = true;
        return;
      }
      setState(() => _motionRefreshing = true);
    } else {
      setState(() {
        _motionPreviewError = null;
        _isMotionPreviewLoading = true;
        _isMotionPreviewRendering = render;
      });
    }
    _motionPreviewClipId = clip.id;
    if (render && !skipHeavyApply) {
      await _handleApplySettings(showToast: false, refreshMotion: false);
    } else if (render && skipHeavyApply) {
      // Pastikan server punya edit_spec terbaru tanpa memukul provider caption/clips.
      await updateClipData(ref, clip.id, {'edit_spec': clip.editSpec});
    }
    final urls = await fetchMotionPreview(ref, clip.id, cachedOnly: !render);
    if (!mounted) return;
    if (_motionPreviewClipId != clip.id) {
      _motionRefreshing = false;
      return;
    }
    if (render) ref.invalidate(motionTextLayoutProvider(clip.id));

    final failed = render && urls.preview == null;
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
        final url = '$_mediaHost$path';
        if (render) {
          _motionPreviewGen++;
          _motionPreviewUrl =
              '$url${url.contains('?') ? '&' : '?'}g=$_motionPreviewGen';
        } else if (url != _motionPreviewUrl?.replaceAll(RegExp(r'[&?]g=\d+'), '')) {
          _motionPreviewUrl = url;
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
    });
    if (failed && background && mounted) {
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(
          content: Text(
            'Gagal memperbarui Preview Motion; menampilkan versi sebelumnya.',
          ),
          backgroundColor: CfColors.error,
        ),
      );
    }
    if (background && _motionRefreshQueued) {
      _motionRefreshQueued = false;
      // Sudah ada edit lebih baru saat render berjalan: segera render lagi.
      _scheduleMotionRefresh(delayMs: 150, angleOnly: skipHeavyApply);
    } else if (!render && urls.stale) {
      _scheduleMotionRefresh();
    }
    if (mounted) _syncLiveProxyVolume();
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

  void _setupVideoForClip(Clip clip, {bool forceReload = false}) {
    final baseUrl = ref.read(dioProvider).options.baseUrl;
    final mediaHost = baseUrl.replaceAll(RegExp(r'/api/v1/?$'), '');
    final previewUrl =
        '$mediaHost/workspace/proxies/${clip.sourceId}_preview.mp4';
    if (!forceReload &&
        _loadedVideoUrl == previewUrl &&
        _loadedClipId == clip.id &&
        _videoController != null) {
      final pos = _videoController!.value.position.inMilliseconds;
      if (pos < clip.startMs || pos >= clip.endMs) {
        _videoController!.seekTo(Duration(milliseconds: clip.startMs));
      }
      return;
    }

    _loadedVideoUrl = previewUrl;
    _loadedClipId = clip.id;
    _loadedStartMs = clip.startMs;
    _loadedEndMs = clip.endMs;
    _videoController?.removeListener(_onVideoTick);
    _videoController?.dispose();

    setState(() {
      _isPlayerLoading = true;
      _hasPlayerError = false;
      _isPlaying = false;
    });

    final localFileCandidates = kIsWeb
        ? const <File>[]
        : [
      File('workspace/proxies/${clip.sourceId}_preview.mp4'),
      File('../workspace/proxies/${clip.sourceId}_preview.mp4'),
      File(
        'D:/flutter_project/Clipforge/workspace/proxies/${clip.sourceId}_preview.mp4',
      ),
    ];
    File? foundLocalFile;
    for (final f in localFileCandidates) {
      if (f.existsSync()) {
        foundLocalFile = f;
        break;
      }
    }

    final mixOpts = VideoPlayerOptions(mixWithOthers: true);
    final controller = foundLocalFile != null
        ? VideoPlayerController.file(foundLocalFile, videoPlayerOptions: mixOpts)
        : VideoPlayerController.networkUrl(
            Uri.parse(previewUrl),
            videoPlayerOptions: mixOpts,
          );
    _videoController = controller;

    controller
        .initialize()
        .then((_) {
          if (!mounted) return;
          controller.addListener(_onVideoTick);
          controller.seekTo(Duration(milliseconds: clip.startMs));
          setState(() {
            _isPlayerLoading = false;
            _hasPlayerError = false;
          });
          _playbackMs.value = clip.startMs;
        })
        .catchError((err) {
          if (!mounted) return;
          setState(() {
            _isPlayerLoading = false;
            _hasPlayerError = true;
          });
        });
  }

  /// Audio hanya dari Preview Motion (bake). Live selalu mute saat preview ada.
  bool get _previewCarriesAudio =>
      _motionPreviewUrl != null && !_isMotionPreviewRendering;

  void _syncLiveProxyVolume() {
    final c = _videoController;
    if (c == null || !c.value.isInitialized) return;
    // Preview Motion = satu-satunya sumber suara → Live 0.
    final vol = _previewCarriesAudio ? 0.0 : _volumeLevel.clamp(0.0, 1.0);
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
  Future<void> _handleApplySettings({
    bool showToast = true,
    bool refreshMotion = true,
  }) async {
    if (refreshMotion) _scheduleMotionRefresh();
    final synced = _liveSyncedClip;
    if (synced != null) {
      await updateClipData(ref, synced.id, {
        'hook_headline': _headlineController.text,
        'edit_spec': synced.editSpec,
      });

      _currentClip = synced;

      final spec = CaptionEditSpec(
        preset: _captionPreset,
        activeWordColor: _captionActiveColor,
        positionY: _captionPositionY,
        uppercase: _captionUppercase,
        animation: _captionAnimation,
        wordsPerPage: 3,
      );
      await updateClipCaptionSettings(ref, synced.id, spec);

      // Update live preview provider & invalidate daftar klip agar ReviewScreen langsung sinkron
      ref.read(activeCaptionPreviewProvider.notifier).setSpec(synced.id, spec);
      ref.invalidate(clipsProvider(ref.read(activeSourceIdProvider)));
      ref.invalidate(allClipsProvider);
      ref.invalidate(clipCaptionsProvider(synced.id));
    }

    if (!mounted || !showToast) return;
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
  }

  Future<void> _handleTimelineTrim(Clip clip, int startMs, int endMs) async {
    if (endMs <= startMs || endMs - startMs < 1000) return;
    if (_isTrimming) return;
    setState(() => _isTrimming = true);
    try {
      final ok = await trimClipBoundaries(
        ref,
        clip.id,
        startMs: startMs,
        endMs: endMs,
      );
      if (!mounted) return;
      if (ok) {
        setState(() {
          _pendingTrimStartMs = startMs;
          _pendingTrimEndMs = endMs;
          _currentClip = clip.copyWith(
            startMs: startMs,
            endMs: endMs,
            durationMs: endMs - startMs,
          );
        });
        _playbackMs.value = startMs;
        ref.invalidate(clipsProvider(ref.read(activeSourceIdProvider)));
        ref.invalidate(allClipsProvider);
        _setupVideoForClip(_currentClip!);
      }
    } finally {
      if (mounted) setState(() => _isTrimming = false);
    }
  }

  Future<void> _handleExport() async {
    final clip = _liveSyncedClip ?? _currentClip;
    if (clip == null) return;
    final effects = TimelineEffect.fromEditSpec(clip.editSpec);
    final variants = await showExportChoiceDialog(
      context,
      clip: clip,
      preferred: _isMotionMode(clip) ? ExportVariant.motion : ExportVariant.plain,
      summary: [
        ('Resolusi Output', '$_exportResolution · 9:16'),
        ('Format Kanvas', _selectedCropMode.toUpperCase()),
        ('Template Hook', _hookTemplateDisplayName(_hookTemplate)),
        ('Gaya Captions', _showCaptions ? _presetDisplayName(_captionPreset) : 'Mati'),
        ('Efek Timeline', effects.isEmpty ? 'Tidak ada' : '${effects.length} segmen'),
      ],
    );
    if (variants.isEmpty || !mounted) return;
    await _handleApplySettings(showToast: false, refreshMotion: false);
    if (!mounted) return;
    await runExportJobs(context, clip: clip, variants: variants);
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

    Clip? activeClip = _currentClip;
    if (activeClip == null) {
      final wanted = widget.clipId ?? ref.read(selectedClipIdProvider);
      if (wanted != null) {
        activeClip = clips.where((c) => c.id == wanted).firstOrNull;
      }
      activeClip ??= clips.firstOrNull;
      if (activeClip != null && _currentClip == null) {
        _currentClip = activeClip;
        _headlineController.text =
            activeClip.hookHeadline ?? activeClip.title ?? 'Klip Keren';
        _initEditSettingsFromClip(activeClip);
        _initCaptionsFromClip(activeClip);
      }
    }

    // Reset dari Review (atau layar lain): clear state lokal Editor agar media/motion hilang.
    final resetId = activeClip?.id ?? _currentClip?.id ?? widget.clipId;
    if (resetId != null) {
      final tick = resetTicks[resetId] ?? 0;
      if (tick > _appliedResetTick) {
        _appliedResetTick = tick;
        final fresh = clips.where((c) => c.id == resetId).firstOrNull ??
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
      _motionPreviewStale = false;
      _angleDirty = false;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) _loadMotionPreview(clip);
      });
    }

    if (activeClip != null && ref.read(selectedClipIdProvider) != activeClip.id) {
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
              onPressed: _handleExport,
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
          onDragEntered: (_) => setState(() => _dragOver = true),
          onDragExited: (_) => setState(() => _dragOver = false),
          onDragDone: (d) {
            setState(() => _dragOver = false);
            final a = _mediaActions;
            if (a == null || d.files.isEmpty) return;
            _addMediaFrom(
              () => a.importDropped(d.files),
              emptyMessage: 'Format tidak didukung. Pakai video (mp4/mov/webm) atau foto (png/jpg/webp).',
            );
          },
          child: Stack(
            children: [
              Positioned.fill(
                child: AdaptiveLayout(
                  compact: (ctx) => _buildCompactLayout(liveClip, clips),
                  expanded: (ctx) => _buildDesktopLayout(liveClip, clips),
                ),
              ),
              if (_dragOver)
                Positioned.fill(
                  child: IgnorePointer(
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
                            Icon(LucideIcons.imagePlus, size: 40, color: CfColors.brand),
                            SizedBox(height: 10),
                            Text(
                              'Lepas untuk menaruh video / foto di playhead',
                              style: TextStyle(color: Colors.white, fontSize: 15, fontWeight: FontWeight.w600),
                            ),
                          ],
                        ),
                      ),
                    ),
                  ),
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
          width: _showToolPanel ? 360 : 0,
          color: CfColors.surface,
          child: _showToolPanel
              ? OverflowBox(
                  alignment: Alignment.centerLeft,
                  minWidth: 360,
                  maxWidth: 360,
                  child: _buildActiveToolPanel(isDesktop: true),
                )
              : null,
        ),
      ],
    );
  }

  /// Video Live Edit dengan angle manual pada [ms] (sama seperti hasil render).
  Widget _buildVideoLayer(VideoPlayerController controller, int ms) {
    return ValueListenableBuilder<List<ClipAngle>>(
      valueListenable: _anglesLive,
      builder: (_, angles, _) {
        final angle = ClipAngle.activeAt(angles, ms);
        if (angle == null) return _buildVideoLayerBase(controller);
        final srcAspect = controller.value.aspectRatio;
        if (angle.split) {
          return Column(
            children: [
              for (var i = 0; i < 2; i++)
                Expanded(
                  child: AngleCropVideo(
                    // Kunci stabil per panel agar MirrorVideo web tidak dibuat ulang tiap seret.
                    key: ValueKey('angle-panel-$i'),
                    controller: controller,
                    mirror: i == 1,
                    window: angle.panel(i).cropWindow(
                      srcAspect: srcAspect,
                      targetAspect: AnglePanel.panelAspect,
                    ),
                  ),
                ),
            ],
          );
        }
        if (_effectiveCropMode == 'auto_frame' ||
            !const ['blur_bg', 'white_bg', 'black_bg', 'square', 'gaming']
                .contains(_effectiveCropMode)) {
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
            square: _effectiveCropMode == 'square' ||
                _effectiveCropMode == 'gaming',
          ),
          child: _buildVideoLayerBase(controller),
        );
      },
    );
  }

  Widget _buildVideoLayerBase(VideoPlayerController controller) {
    final videoWidget = FittedBox(
      fit: BoxFit.cover,
      child: SizedBox(
        width: controller.value.size.width,
        height: controller.value.size.height,
        child: VideoPlayer(controller),
      ),
    );

    switch (_effectiveCropMode) {
      case 'blur_bg' when kIsWeb:
        // Elemen <video> di web tidak bisa di-blur Flutter, jadi latar pakai thumbnail klip.
        final clipId = _currentClip?.id;
        return Stack(
          fit: StackFit.expand,
          children: [
            const ColoredBox(color: Colors.black),
            if (clipId != null)
              ImageFiltered(
                imageFilter: ImageFilter.blur(sigmaX: 18, sigmaY: 18),
                child: Image.network(
                  '$_mediaHost/api/v1/clips/$clipId/thumbnail',
                  fit: BoxFit.cover,
                  errorBuilder: (_, _, _) => const SizedBox.shrink(),
                ),
              ),
            Container(color: Colors.black.withValues(alpha: 0.35)),
            Center(
              child: AspectRatio(
                aspectRatio: 16 / 9,
                child: VideoPlayer(controller),
              ),
            ),
          ],
        );
      case 'blur_bg':
        return Stack(
          fit: StackFit.expand,
          children: [
            videoWidget,
            BackdropFilter(
              filter: ImageFilter.blur(sigmaX: 18, sigmaY: 18),
              child: Container(color: Colors.black.withValues(alpha: 0.35)),
            ),
            Center(
              child: AspectRatio(
                aspectRatio: 16 / 9,
                child: VideoPlayer(controller),
              ),
            ),
          ],
        );
      case 'white_bg':
        return ColoredBox(
          color: Colors.white,
          child: Center(
            child: AspectRatio(
              aspectRatio: 16 / 9,
              child: VideoPlayer(controller),
            ),
          ),
        );
      case 'black_bg':
        return ColoredBox(
          color: Colors.black,
          child: Center(
            child: AspectRatio(
              aspectRatio: 16 / 9,
              child: VideoPlayer(controller),
            ),
          ),
        );
      case 'square':
        return ColoredBox(
          color: Colors.black,
          child: Center(
            child: AspectRatio(aspectRatio: 1.0, child: videoWidget),
          ),
        );
      case 'gaming':
        return Column(
          children: [
            Expanded(flex: 2, child: SizedBox.expand(child: videoWidget)),
            const Divider(height: 2, thickness: 2, color: Color(0xFF3B82F6)),
            Expanded(flex: 3, child: SizedBox.expand(child: videoWidget)),
          ],
        );
      case 'auto_frame':
      default:
        return videoWidget;
    }
  }

  /// Live Edit (klip asli + overlay) dan Preview Motion (hasil render) berdampingan.
  Widget _buildPreviewArea(Clip? clip) {
    final motion = _isMotionMode(clip);
    final live = _buildPreviewPane(
      label: motion ? 'Live Edit · Motion' : 'Live Edit · Tanpa Motion',
      icon: LucideIcons.video,
      child: _buildVideoPreviewContainer(clip),
    );
    if (clip == null || !motion) {
      return Padding(padding: const EdgeInsets.all(6), child: live);
    }
    return Padding(
      padding: const EdgeInsets.all(6),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Expanded(child: live),
          const SizedBox(width: 12),
          Expanded(
            child: _buildPreviewPane(
              label: _motionRefreshing
                  ? 'Preview Motion · memperbarui…'
                  : _motionPreviewStale
                  ? 'Preview Motion · versi lama'
                  : 'Preview Motion',
              icon: LucideIcons.sparkles,
              trailing: _motionRefreshing
                  ? const Padding(
                      padding: EdgeInsets.all(4),
                      child: SizedBox(
                        width: 12,
                        height: 12,
                        child: CircularProgressIndicator(
                          strokeWidth: 1.6,
                          color: CfColors.brand,
                        ),
                      ),
                    )
                  : IconButton(
                      tooltip: 'Simpan pengaturan & perbarui preview',
                      iconSize: 13,
                      visualDensity: VisualDensity.compact,
                      padding: EdgeInsets.zero,
                      constraints:
                          const BoxConstraints(minWidth: 22, minHeight: 22),
                      color: CfColors.textSecondary,
                      onPressed: _isMotionPreviewLoading
                          ? null
                          : () => _loadMotionPreview(clip, render: true),
                      icon: const Icon(LucideIcons.refreshCw),
                    ),
              child: _buildMotionPreviewBody(clip),
            ),
          ),
        ],
      ),
    );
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

  Widget _buildMotionPreviewBody(Clip clip) {
    final url = _motionPreviewUrl;
    if (url != null && !_isMotionPreviewRendering) {
      // Ikut playhead Live Edit agar frame Belakang/person-matte terlihat di detik yang sama.
      return MotionPreviewPlayer(
        key: ValueKey(url),
        url: url,
        autoPlay: false,
        maxHeight: double.infinity,
        followPositionMs: _playbackMs,
        followOffsetMs: clip.startMs,
        followPlaying: _isPlaying,
        // Audio hanya di Preview Motion. Live mute. Speed tetap 1.0x (no chase).
        followKeepAudio: true,
        onFollowTogglePlay: _togglePlayPause,
        onFullscreen: () => showMotionPreviewDialog(context, url),
      );
    }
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
          children: _isMotionPreviewLoading
              ? [
                  const CircularProgressIndicator(color: CfColors.brand),
                  const SizedBox(height: 12),
                  Text(
                    _isMotionPreviewRendering
                        ? 'Merender preview motion...\nKlip panjang bisa 1–2 menit.'
                        : 'Memuat preview motion...',
                    textAlign: TextAlign.center,
                    style: const TextStyle(
                      color: CfColors.textSecondary,
                      fontSize: 11,
                    ),
                  ),
                ]
              : [
                  const Icon(
                    LucideIcons.sparkles,
                    size: 28,
                    color: CfColors.textTertiary,
                  ),
                  const SizedBox(height: 10),
                  Text(
                    _motionPreviewError ??
                        'Belum ada preview motion untuk pengaturan klip ini.',
                    textAlign: TextAlign.center,
                    style: const TextStyle(
                      color: CfColors.textSecondary,
                      fontSize: 11,
                    ),
                  ),
                  const SizedBox(height: 12),
                  ElevatedButton.icon(
                    onPressed: () => _loadMotionPreview(clip, render: true),
                    icon: const Icon(LucideIcons.play, size: 13),
                    label: const Text(
                      'Render Preview',
                      style: TextStyle(fontSize: 11),
                    ),
                    style: ElevatedButton.styleFrom(
                      backgroundColor: CfColors.brand,
                      foregroundColor: CfColors.onAccent,
                    ),
                  ),
                ],
        ),
      ),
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
    // Live Edit = video Preview Motion yang sama (font/teks bakaran libass),
    // supaya yang diedit terlihat identik dengan preview sebenarnya.
    // Klip asli hanya saat tab Angle + angle kotor (butuh framing live).
    final preferLiveAngleSource = _angleDirty && _isAngleTab;
    final motionBase = _motionBaseUrl;
    final motionPreview = _motionPreviewUrl;
    // Belakang/Grid: Live pakai video dasar bersih + overlay Flutter (seperti CapCut),
    // supaya layout instan. Preview kanan tetap hasil bake.
    final mediaEnabled =
        _currentClip?.editSpec?['media_enabled'] as bool? ?? true;
    final timelineMedia = TimelineMedia.fromEditSpec(_currentClip?.editSpec);
    final hasBehindLive = mediaEnabled &&
        timelineMedia.any((m) => m.mode == 'behind' && m.file.isNotEmpty);
    final hasGridLive = mediaEnabled &&
        timelineMedia.any((m) => m.mode == 'grid' && m.file.isNotEmpty);
    String? liveMotionUrl;
    if (clip != null && _isMotionMode(clip) && !preferLiveAngleSource) {
      // Belakang/Grid: video bersih agar overlay live bisa digeser instan.
      // Lainnya: preview bakaran supaya teks/caption sama dengan panel kanan.
      liveMotionUrl = (hasBehindLive || hasGridLive)
          ? motionBase
          : (motionPreview ?? motionBase);
    }
    // Preview penuh: teks/caption sudah dibakar → overlay live hanya chrome edit.
    final liveUsesBakedText = liveMotionUrl != null &&
        motionPreview != null &&
        identical(liveMotionUrl, motionPreview);

    Widget wrapSpeaker(Widget video) {
      return ValueListenableBuilder<int>(
        valueListenable: _playbackMs,
        builder: (_, ms, child) {
          final m = TimelineMedia.activeAt(timelineMedia, ms);
          if (m == null || m.mode != 'grid' || liveUsesBakedText) {
            return child!;
          }
          return GridSpeakerFrame(media: m, child: child!);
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
                // Mode Motion: video motion (sama sumber dengan Preview kanan).
                if (liveMotionUrl != null)
                  wrapSpeaker(
                    MotionPreviewPlayer(
                      key: ValueKey(liveMotionUrl),
                      url: liveMotionUrl,
                      bare: true,
                      autoPlay: false,
                      followPositionMs: _playbackMs,
                      followOffsetMs: clip!.startMs,
                      followPlaying: _isPlaying,
                    ),
                  )
                else if (controller != null && controller.value.isInitialized)
                  wrapSpeaker(
                    ValueListenableBuilder<int>(
                      valueListenable: _playbackMs,
                      builder: (_, ms, _) => TimelineEffectLayer(
                        active: TimelineEffect.activeAt(
                            _currentClip?.editSpec, ms),
                        child: _buildVideoLayer(controller, ms),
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

                // Media live: behind/grid selalu overlay (feedback posisi).
                // Mode lain disembunyikan di atas preview bakaran agar tidak double.
                if (mediaEnabled)
                  Positioned.fill(
                    child: IgnorePointer(
                      child: ValueListenableBuilder<int>(
                        valueListenable: _playbackMs,
                        builder: (_, ms, _) {
                          final m = TimelineMedia.activeAt(timelineMedia, ms);
                          if (m == null) return const SizedBox.shrink();
                          if (liveUsesBakedText &&
                              m.mode != 'behind' &&
                              m.mode != 'grid') {
                            return const SizedBox.shrink();
                          }
                          return MediaLiveLayer(
                            key: ValueKey('${m.id}_${m.file}_${m.mode}'),
                            media: m,
                            mediaHost: _mediaHost,
                            followPositionMs: _playbackMs,
                            followPlaying: _isPlaying,
                            // Belakang/Grid: overlay live di atas video bersih.
                            assetBaked: liveUsesBakedText &&
                                ((m.mode == 'behind' && !hasBehindLive) ||
                                    (m.mode == 'grid' && !hasGridLive)),
                          );
                        },
                      ),
                    ),
                  ),

                // Watermark dengan Outline Stroke
                if (_showWatermark && _watermarkText.trim().isNotEmpty)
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

                    final filteredWords = <TranscriptWord>[];
                    for (final w in rawWords) {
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

                    final overlay = ValueListenableBuilder<int>(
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
                    );
                    // Ukuran caption dirancang untuk kanvas setinggi 460 px.
                    return Positioned.fill(
                      child: LayoutBuilder(
                        builder: (context, box) {
                          final h = box.maxHeight;
                          final k = h / 460;
                          final s = k.clamp(0.6, 2.5);
                          return Stack(
                            children: [
                              Positioned(
                                top: (h * _captionPositionY - 20 * k)
                                    .clamp(60.0 * k, h - 50 * k),
                                left: 0,
                                right: 0,
                                child: Center(
                                  child: Transform.scale(
                                    scale: s,
                                    alignment: Alignment.topCenter,
                                    child: SizedBox(
                                      width: (box.maxWidth - 24) / s,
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

                // Teks motion: geser & ubah ukuran. Bila video = preview bakaran,
                // hanya chrome (kotak/handle) agar font tetap sama dengan Preview.
                if (clip != null && textLayout != null)
                  Positioned.fill(
                    child: IgnorePointer(
                      ignoring: _isAngleTab,
                      child: _buildMotionTextLayer(
                        clip,
                        textLayout,
                        chromeOnly: liveUsesBakedText,
                      ),
                    ),
                  ),

                if (_isAngleTab &&
                    controller != null &&
                    controller.value.isInitialized)
                  Positioned.fill(child: _buildAngleGestureLayer(controller)),

                if (clip != null && _isMotionMode(clip) && _angleDirty)
                  Positioned(
                    top: 8,
                    right: 8,
                    child: Container(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 8,
                        vertical: 4,
                      ),
                      decoration: BoxDecoration(
                        color: Colors.black.withValues(alpha: 0.6),
                        borderRadius: BorderRadius.circular(12),
                      ),
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          const SizedBox(
                            width: 10,
                            height: 10,
                            child: CircularProgressIndicator(
                              strokeWidth: 1.5,
                              color: Colors.white,
                            ),
                          ),
                          const SizedBox(width: 6),
                          Text(
                            _motionRefreshing
                                ? 'Angle baru · merender motion…'
                                : 'Angle baru · motion segera diperbarui',
                            style: const TextStyle(
                              color: Colors.white,
                              fontSize: 10,
                              fontWeight: FontWeight.w600,
                            ),
                          ),
                        ],
                      ),
                    ),
                  ),

                if (clip != null &&
                    _isMotionMode(clip) &&
                    liveMotionUrl == null &&
                    !_isMotionPreviewLoading)
                  Positioned(
                    top: 8,
                    right: 8,
                    child: Tooltip(
                      message:
                          'Live Edit masih memakai klip asli. Render ulang Preview Motion '
                          'untuk memakai video motion (kamera, efek, B-roll) di sini.',
                      child: InkWell(
                        onTap: () => _loadMotionPreview(clip, render: true),
                        borderRadius: BorderRadius.circular(12),
                        child: Container(
                          padding: const EdgeInsets.symmetric(
                            horizontal: 8,
                            vertical: 4,
                          ),
                          decoration: BoxDecoration(
                            color: Colors.black.withValues(alpha: 0.6),
                            borderRadius: BorderRadius.circular(12),
                          ),
                          child: const Row(
                            mainAxisSize: MainAxisSize.min,
                            children: [
                              Icon(
                                LucideIcons.refreshCw,
                                size: 11,
                                color: Colors.white,
                              ),
                              SizedBox(width: 4),
                              Text(
                                'Klip asli · muat video motion',
                                style: TextStyle(
                                  color: Colors.white,
                                  fontSize: 10,
                                  fontWeight: FontWeight.w600,
                                ),
                              ),
                            ],
                          ),
                        ),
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
                    final curSec = ((ms - (clip?.startMs ?? 0)) / 1000).floor().clamp(0, durSec);
                    return Text(
                      '${_formatDuration(curSec)} / ${_formatDuration(durSec)}',
                      style: const TextStyle(
                        color: CfColors.textPrimary,
                        fontSize: 11,
                        fontWeight: FontWeight.w600,
                        fontFamily: 'GeistMono',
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
            onChanged: _setAngles,
            onLiveChanged: (a) => _setAngles(a, live: true),
            onSeek: (ms) {
              _videoController?.seekTo(Duration(milliseconds: ms));
              _playbackMs.value = ms;
            },
          ),
        );
      default:
        return _buildFormatPanel(isDesktop);
    }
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
        'sub': 'Square (9:16)',
        'icon': LucideIcons.square,
      },
      {
        'id': 'blur_bg',
        'title': 'Blur BG',
        'sub': 'Blur BG (9:16)',
        'icon': LucideIcons.sparkles,
      },
      {
        'id': 'white_bg',
        'title': 'White BG',
        'sub': 'White BG (9:16)',
        'icon': LucideIcons.square,
      },
      {
        'id': 'black_bg',
        'title': 'Black BG',
        'sub': 'Black BG (9:16)',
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
                    onTap: () => setState(
                      () => _selectedCropMode = item['id'] as String,
                    ),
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
            ],
          ),
        ),
      ],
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
                    onPressed: () {},
                    icon: const Icon(LucideIcons.rows3, size: 13),
                    label: const Text('Baris', style: TextStyle(fontSize: 11)),
                  ),
                ],
              ),
              const SizedBox(height: 12),
              GridView.builder(
                shrinkWrap: true,
                physics: const NeverScrollableScrollPhysics(),
                itemCount: templates.length,
                gridDelegate: const SliverGridDelegateWithFixedCrossAxisCount(
                  crossAxisCount: 3,
                  mainAxisSpacing: 8,
                  crossAxisSpacing: 8,
                  childAspectRatio: 1.25,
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
        setState(() => _sfxCatalog = const [
              _SfxItem('whoosh_fast', 'Whoosh cepat', 'assets/sfx/whoosh_fast.wav', 320),
              _SfxItem('whoosh_soft', 'Whoosh lembut', 'assets/sfx/whoosh_soft.wav', 420),
              _SfxItem('pop_bubble', 'Pop', 'assets/sfx/pop_bubble.wav', 140),
              _SfxItem('ding_success', 'Ding', 'assets/sfx/ding_success.wav', 550),
              _SfxItem('mouse_click', 'Klik', 'assets/sfx/mouse_click.wav', 80),
              _SfxItem('bass_drop_punch', 'Bass drop', 'assets/sfx/bass_drop_punch.wav', 500),
            ]);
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
    // Setelah SFX masuk timeline, pastikan Preview Motion ikut di-render ulang.
    if (id != null) {
      _scheduleMotionRefresh(delayMs: 700);
      // Uji bunyi segera agar jelas audioplayers + aset OK.
      unawaited(_liveSfx.playFile(sfx.file, vol: 0.9));
    }
    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(
        content: Text(
          id == null
              ? 'Gagal menambah SFX — pastikan timeline terbuka'
              : 'SFX “${sfx.label}” ditambah — tunggu Preview Motion selesai render, lalu putar.',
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
      Directory('D:/flutter_project/Clipforge/workspace/media/$clipId'),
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
      ScaffoldMessenger.of(context).showSnackBar(const SnackBar(
        content: Text('Impor audio dari file belum didukung di web.'),
        backgroundColor: CfColors.surfaceRaised,
      ));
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
          unawaited(_liveSfx.playFile(copied, vol: 0.9));
        }
      }
      if (!mounted) return;
      if (added > 0) {
        _scheduleMotionRefresh(delayMs: 700);
      }
      ScaffoldMessenger.of(context).showSnackBar(SnackBar(
        content: Text(
          added == 0
              ? 'Tidak ada audio yang ditambahkan'
              : '$added file audio ditambah di playhead (track Audio).',
        ),
        backgroundColor: added == 0 ? CfColors.error : CfColors.brand,
        duration: const Duration(seconds: 2),
      ));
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
                .where((s) =>
                    s.id.contains(q) ||
                    s.label.toLowerCase().contains(q) ||
                    s.aliases.any((a) => a.contains(q)))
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
                style: const TextStyle(color: CfColors.textPrimary, fontSize: 13),
                decoration: InputDecoration(
                  hintText: 'Cari whoosh, click, ding…',
                  hintStyle: const TextStyle(color: CfColors.textTertiary, fontSize: 12),
                  isDense: true,
                  prefixIcon: const Icon(LucideIcons.search, size: 16, color: CfColors.textTertiary),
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
                  child: Center(child: CircularProgressIndicator(strokeWidth: 2)),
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
                        contentPadding: const EdgeInsets.symmetric(horizontal: 10, vertical: 2),
                        leading: CircleAvatar(
                          radius: 16,
                          backgroundColor: CfColors.brand.withValues(alpha: 0.18),
                          child: const Icon(LucideIcons.volume2, size: 14, color: CfColors.brand),
                        ),
                        title: Text(
                          sfx.label,
                          style: const TextStyle(color: CfColors.textPrimary, fontSize: 12.5),
                        ),
                        subtitle: Text(
                          '${sfx.id} · ${sfx.durationMs} ms',
                          style: const TextStyle(color: CfColors.textTertiary, fontSize: 10.5),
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
                  style: TextStyle(color: CfColors.textTertiary, fontSize: 10.5, height: 1.35),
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

  Widget _buildOverlayPanel(bool isDesktop) {
    final subTabs = ['Watermark', 'Timer Bar', 'Intro / Outro'];
    final wmTypes = ['Text', 'Image / Logo', 'Logo + Text'];

    return Column(
      children: [
        _panelHeader('Overlay & Brand Kit', isDesktop: isDesktop),
        Expanded(
          child: ListView(
            padding: const EdgeInsets.all(CfSpace.s4),
            children: [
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
                            onChanged: (v) =>
                                setState(() => _showWatermark = v),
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
                                onTap: () => setState(() => _watermarkType = t),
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
                SwitchListTile(
                  contentPadding: EdgeInsets.zero,
                  activeTrackColor: const Color(0xFF2563EB),
                  title: const Text(
                    'Aktifkan Bumper Intro / Outro',
                    style: TextStyle(color: CfColors.textPrimary, fontSize: 13),
                  ),
                  value: _showIntroOutro,
                  onChanged: (v) => setState(() => _showIntroOutro = v),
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
                  style: const TextStyle(color: CfColors.textSecondary, fontSize: 12),
                ),
              ),
              const SizedBox(height: 10),
              Row(
                children: [
                  Text(
                    'Durasi awal: ${_newEffectSec.toStringAsFixed(1)} dtk',
                    style: const TextStyle(color: CfColors.textTertiary, fontSize: 11.5),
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
                            border: Border.all(color: p.color.withValues(alpha: 0.5)),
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
                              const Icon(Icons.add, size: 12, color: CfColors.textTertiary),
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
                    style: TextStyle(color: CfColors.textTertiary, fontSize: 12),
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
        color: selected ? p.color.withValues(alpha: 0.12) : CfColors.surfaceRaised,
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
                            fontFamily: 'GeistMono',
                          ),
                        ),
                      ],
                    ),
                  ),
                  IconButton(
                    tooltip: 'Hapus efek',
                    icon: const Icon(Icons.delete_outline, size: 17, color: Colors.redAccent),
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
                          label: Text(o.id, style: const TextStyle(fontSize: 10.5)),
                          selected: o.id == fx.filter,
                          selectedColor: o.color.withValues(alpha: 0.25),
                          backgroundColor: CfColors.surface,
                          onSelected: (_) => _timelineCtl.updateEffect(fx.id, filter: o.id),
                        ),
                    ],
                  ),
                  Row(
                    children: [
                      const Text(
                        'Intensitas',
                        style: TextStyle(color: CfColors.textSecondary, fontSize: 11),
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
              onSeek: (ms) =>
                  _videoController?.seekTo(Duration(milliseconds: ms)),
            ),
          ),
        if (_isMotionMode(clip)) ...[
          Builder(builder: (_) {
            _ensureAeAssetSlots(_currentClip ?? clip);
            return const SizedBox.shrink();
          }),
          ValueListenableBuilder<int>(
            valueListenable: _playbackMs,
            builder: (context, ms, _) => AeAssetSlotsBar(
              clip: _currentClip ?? clip,
              currentPlaybackMs: ms,
              suggesting: _aeSlotsSuggesting,
              selectedSlotId: _aeSelectedSlotId,
              onSeek: (ms) =>
                  _videoController?.seekTo(Duration(milliseconds: ms)),
              onOpenMediaTab: _openMediaTab,
              onSuggest: () => _suggestAeAssetSlots(_currentClip ?? clip),
              onSelectSlot: (s) => setState(() => _aeSelectedSlotId = s.id),
            ),
          ),
        ],
        Expanded(
          child: ClipTimeline(
            fitHeight: true,
            controller: _timelineCtl,
            clip: clip,
            existingClips: allClips,
            currentPlaybackMs: _playbackMs.value,
            videoController: _videoController,
            onTrackTap: (tabIdx) => setState(() {
              _activeTabIndex = tabIdx;
              _showToolPanel = true;
            }),
            onAngleTap: (a) {
              setState(() {
                _activeTabIndex = _angleTab;
                _showToolPanel = true;
                _angleEditPanel = 0;
              });
              _videoController?.seekTo(Duration(milliseconds: a.startMs));
              _playbackMs.value = a.startMs;
            },
            onEditSpecChanged: (patch) {
              final mediaChanged = patch.containsKey('timeline_segments') ||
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
                final mergedSpec = {...?_currentClip?.editSpec, ...patch};
                _currentClip = _currentClip?.copyWith(editSpec: mergedSpec);
              });
              // Media/B-roll berubah → simpan. Live Edit sudah ikut X/Y instan.
              // Preview Motion (bake+matte) hanya di-render bila file/mode/blend berubah,
              // atau setelah lama idle untuk transform (posisi/opacity) — seperti CapCut.
              if (mediaChanged) {
                final c = _currentClip;
                if (c != null) {
                  updateClipData(ref, c.id, {'edit_spec': c.editSpec});
                  final media = TimelineMedia.fromEditSpec(c.editSpec);
                  final hasBehind =
                      media.any((m) => m.mode == 'behind' && m.file.isNotEmpty);
                  final audio = c.editSpec?['timeline_segments'];
                  final audioList = audio is Map ? audio['audio'] : null;
                  final audioFp = audioList is List
                      ? audioList
                          .whereType<Map>()
                          .map((m) =>
                              '${m['id']}|${m['file']}|${m['sfx_id']}|${m['start_ms']}|${m['end_ms']}|${m['vol']}')
                          .join(';')
                      : '';
                  final mediaFp = media
                      .map((m) =>
                          '${m.id}|${m.file}|${m.mode}|${m.blend}|${m.startMs}|${m.endMs}')
                      .join(';');
                  final bakeFp = '$mediaFp#a:$audioFp';
                  final prevFp = _mediaBakeFingerprint;
                  final bakeChanged = bakeFp != prevFp;
                  final prevAudio = prevFp?.contains('#a:') == true
                      ? prevFp!.split('#a:').last
                      : '';
                  final audioChanged = audioFp != prevAudio;
                  _mediaBakeFingerprint = bakeFp;
                  if (bakeChanged) {
                    // SFX/audio berubah → render cepat agar Preview punya bunyi.
                    _scheduleMotionRefresh(
                      delayMs: audioChanged
                          ? 700
                          : (hasBehind ? 1600 : 900),
                    );
                  } else if (hasBehind) {
                    // Hanya geser X/Y/opacity: Live sudah akurat; Preview bake belakangan.
                    _scheduleMotionRefresh(delayMs: 5000);
                  } else {
                    _scheduleMotionRefresh(delayMs: 900);
                  }
                }
              }
            },
            onSeek: (value) =>
                _videoController?.seekTo(Duration(milliseconds: value)),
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
    ];

    return Container(
      height: 64 + bottomInset,
      padding: EdgeInsets.only(bottom: bottomInset),
      decoration: const BoxDecoration(
        color: CfColors.surface,
        border: Border(top: BorderSide(color: CfColors.border)),
      ),
      child: Row(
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
  const _SfxItem(this.id, this.label, this.file, this.durationMs, [this.aliases = const []]);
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
      final resolved = file.isNotEmpty
          ? file
          : 'assets/sfx/$sfxId.wav';
      out.add(_LiveSfxCue(
        id: id,
        startMs: start,
        endMs: end,
        file: resolved,
        vol: ((m['vol'] as num?)?.toDouble() ?? 0.7).clamp(0.2, 1.0),
      ));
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
            final proc = await Process.start(
              'ffplay',
              [
                '-nodisp',
                '-autoexit',
                '-loglevel',
                'quiet',
                '-volume',
                '$volPct',
                absPath,
              ],
            );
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
          'D:/flutter_project/Clipforge/app/$assetKey',
          'D:/flutter_project/Clipforge/assets/$assetRel',
          'D:/flutter_project/Clipforge/$assetKey',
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
    final aliases = (e['aliases'] as List?)?.whereType<String>().toList() ?? const [];
    final label = id
        .split('_')
        .map((w) => w.isEmpty ? w : '${w[0].toUpperCase()}${w.substring(1)}')
        .join(' ');
    out.add(_SfxItem(
      id,
      label,
      file,
      (e['duration_ms'] as num?)?.toInt() ?? 400,
      aliases.map((a) => a.toLowerCase()).toList(),
    ));
  }
  return out;
}
