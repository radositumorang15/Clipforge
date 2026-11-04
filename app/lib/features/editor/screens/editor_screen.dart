// ignore_for_file: unused_element_parameter, unused_field, prefer_final_fields
import 'dart:io';
import 'dart:ui';

import 'package:flutter/material.dart';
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
import '../../../core/widgets/motion_preview_player.dart';
import '../../../core/widgets/motion_beats_timeline_strip.dart';
import '../../../core/widgets/clip_timeline.dart';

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
  int _currentPlaybackMs = 0;
  String? _loadedVideoUrl;
  VideoPlayerController? _motionPreviewController;
  bool _showMotionPreview = false;
  bool _isMotionPreviewLoading = false;

  // Tab aktif (0: Format, 1: Audio, 2: Text, 3: Effects, 4: Overlay, 5: Captions)
  int _activeTabIndex = 0;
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

  // --- State Tab 4: Overlay & Brand Kit ---
  int _overlaySubTab = 0;
  bool _showWatermark = true;
  String _watermarkType = 'Text';
  late TextEditingController _watermarkController;
  String _watermarkText = '@username';
  int _watermarkOutlinePx = 1;
  bool _showTimerBar = true;
  bool _showIntroOutro = false;

  // --- State Tab 3: Effects / Filter (7 Preset Sesuai PRD §16) ---
  String _selectedFilter = 'Vibrant';
  double _filterIntensity = 0.8;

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
    _isHeadlineDirty = false;
    if (widget.initialClip != null) {
      _initEditSettingsFromClip(widget.initialClip!);
      _initCaptionsFromClip(widget.initialClip!);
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
    _selectedFilter = spec['filter'] as String? ?? 'Vibrant';
    _filterIntensity = (spec['filter_intensity'] as num?)?.toDouble() ?? 0.8;
    _showCaptions = spec['show_captions'] as bool? ?? true;
    _exportResolution = spec['resolution'] as String? ?? '1080p';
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
      'filter': _selectedFilter,
      'filter_intensity': _filterIntensity,
      'show_captions': _showCaptions,
      'caption_style': _captionPreset,
      'resolution': _exportResolution,
      'captions': mergedCaptions,
    };

    return clip.copyWith(
      hookHeadline: _headlineController.text,
      editSpec: liveEditSpec,
    );
  }

  @override
  void dispose() {
    _videoController?.removeListener(_onVideoTick);
    _videoController?.dispose();
    _motionPreviewController?.dispose();
    _headlineController.dispose();
    _watermarkController.dispose();
    super.dispose();
  }

  String? _motionPreviewUrl;

  Future<void> _toggleMotionPreview(Clip clip) async {
    if (_showMotionPreview) {
      setState(() => _showMotionPreview = false);
      return;
    }

    if (_motionPreviewUrl != null) {
      setState(() => _showMotionPreview = true);
      return;
    }

    setState(() => _isMotionPreviewLoading = true);
    final path = await renderMotionPreview(ref, clip.id);
    if (path == null || !mounted) {
      if (mounted) setState(() => _isMotionPreviewLoading = false);
      return;
    }

    final baseUrl = ref.read(dioProvider).options.baseUrl;
    final mediaHost = baseUrl.replaceFirst(RegExp(r'/api/v1/?$'), '');
    setState(() {
      _motionPreviewUrl =
          '$mediaHost$path?v=${DateTime.now().millisecondsSinceEpoch}';
      _showMotionPreview = true;
      _isMotionPreviewLoading = false;
    });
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

  void _setupVideoForClip(Clip clip) {
    final baseUrl = ref.read(dioProvider).options.baseUrl;
    final mediaHost = baseUrl.replaceAll(RegExp(r'/api/v1/?$'), '');
    final previewUrl =
        '$mediaHost/workspace/proxies/${clip.sourceId}_preview.mp4';
    if (_loadedVideoUrl == previewUrl &&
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

    final localFileCandidates = [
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

    final controller = foundLocalFile != null
        ? VideoPlayerController.file(foundLocalFile)
        : VideoPlayerController.networkUrl(Uri.parse(previewUrl));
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
            _currentPlaybackMs = clip.startMs;
          });
        })
        .catchError((err) {
          if (!mounted) return;
          setState(() {
            _isPlayerLoading = false;
            _hasPlayerError = true;
          });
        });
  }

  void _onVideoTick() {
    final controller = _videoController;
    final clip = _currentClip;
    if (controller == null || clip == null || !mounted) return;

    final isPlaying = controller.value.isPlaying;
    if (isPlaying != _isPlaying) {
      setState(() => _isPlaying = isPlaying);
    }

    final posMs = controller.value.position.inMilliseconds;
    if ((posMs - _currentPlaybackMs).abs() >= 25) {
      setState(() => _currentPlaybackMs = posMs);
    }

    if (controller.value.isPlaying && posMs >= clip.endMs) {
      controller.seekTo(Duration(milliseconds: clip.startMs));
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
      }
    }

    if (controller.value.isPlaying) {
      controller.pause();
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
    controller.seekTo(Duration(milliseconds: clip.startMs));
    controller.play();
    setState(() => _isPlaying = true);
  }

  /// Simpan semua perubahan ke backend dan invalidate provider agar ReviewScreen langsung sinkron
  Future<void> _handleApplySettings({bool showToast = true}) async {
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
          _currentPlaybackMs = startMs;
        });
        ref.invalidate(clipsProvider(ref.read(activeSourceIdProvider)));
        ref.invalidate(allClipsProvider);
        _setupVideoForClip(_currentClip!);
      }
    } finally {
      if (mounted) setState(() => _isTrimming = false);
    }
  }

  Future<void> _executeExportAndDownload(Clip clip) async {
    // 1. Simpan pengaturan terbaru
    await _handleApplySettings(showToast: false);
    if (!mounted) return;

    // 2. Tampilkan dialog proses render & download
    String progressTitle = 'Merender Video Full HD 1080p...';
    String progressSubtitle =
        'Engine FFmpeg sedang membakar subtitle karaoke, crop 9:16, dan filter sinematik...';
    double? downloadFraction;

    StateSetter? updateModalState;

    showDialog<void>(
      context: context,
      barrierDismissible: false,
      builder: (dlgContext) {
        return StatefulBuilder(
          builder: (context, setModalState) {
            updateModalState = setModalState;
            return PopScope(
              canPop: false,
              child: AlertDialog(
                backgroundColor: CfColors.surface,
                shape: RoundedRectangleBorder(
                  borderRadius: BorderRadius.circular(16),
                  side: const BorderSide(color: CfColors.border),
                ),
                content: Padding(
                  padding: const EdgeInsets.symmetric(vertical: 12),
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Container(
                        padding: const EdgeInsets.all(16),
                        decoration: BoxDecoration(
                          color: const Color(
                            0xFF2563EB,
                          ).withValues(alpha: 0.15),
                          shape: BoxShape.circle,
                        ),
                        child: const Icon(
                          LucideIcons.sparkles,
                          color: Color(0xFF3B82F6),
                          size: 32,
                        ),
                      ),
                      const SizedBox(height: 18),
                      Text(
                        progressTitle,
                        textAlign: TextAlign.center,
                        style: const TextStyle(
                          color: CfColors.textPrimary,
                          fontSize: 15,
                          fontWeight: FontWeight.bold,
                        ),
                      ),
                      const SizedBox(height: 8),
                      Text(
                        progressSubtitle,
                        textAlign: TextAlign.center,
                        style: const TextStyle(
                          color: CfColors.textSecondary,
                          fontSize: 12,
                        ),
                      ),
                      const SizedBox(height: 20),
                      if (downloadFraction != null) ...[
                        LinearProgressIndicator(
                          value: downloadFraction,
                          color: CfColors.brand,
                          backgroundColor: CfColors.surfaceRaised,
                          minHeight: 6,
                          borderRadius: BorderRadius.circular(4),
                        ),
                        const SizedBox(height: 6),
                        Text(
                          '${(downloadFraction! * 100).toInt()}%',
                          style: const TextStyle(
                            color: CfColors.brand,
                            fontSize: 11,
                            fontWeight: FontWeight.bold,
                            fontFamily: 'GeistMono',
                          ),
                        ),
                      ] else ...[
                        const SizedBox(
                          width: 28,
                          height: 28,
                          child: CircularProgressIndicator(
                            color: Color(0xFF3B82F6),
                            strokeWidth: 2.5,
                          ),
                        ),
                      ],
                    ],
                  ),
                ),
              ),
            );
          },
        );
      },
    );

    try {
      // 3. Panggil API Render
      final renderRes = await renderClipVideo(ref, clip.id);
      if (renderRes == null || !mounted) {
        if (mounted) Navigator.of(context, rootNavigator: true).pop();
        if (mounted) {
          ScaffoldMessenger.of(context).showSnackBar(
            const SnackBar(
              content: Text(
                'Gagal merender video. Periksa koneksi backend ClipForge.',
              ),
              backgroundColor: CfColors.error,
            ),
          );
        }
        return;
      }

      final downloadUrl =
          renderRes['download_url'] as String? ??
          '/media/renders/${clip.id}.mp4';
      final fileName =
          renderRes['file_name'] as String? ?? '${clip.title ?? "clip"}.mp4';

      // 4. Update status modal ke mengunduh
      updateModalState?.call(() {
        progressTitle = 'Mengunduh ke Folder Downloads...';
        progressSubtitle =
            'Menyimpan file MP4 1080p ke penyimpanan komputer lokal Anda...';
        downloadFraction = 0.0;
      });

      final savedPath = await downloadRenderedClip(
        ref,
        downloadUrl: downloadUrl,
        fileName: fileName,
        onProgress: (received, total) {
          if (total > 0) {
            updateModalState?.call(() {
              downloadFraction = (received / total).clamp(0.0, 1.0);
            });
          }
        },
      );

      // Tutup dialog progress
      if (mounted) Navigator.of(context, rootNavigator: true).pop();

      if (savedPath != null && mounted) {
        // Invalidate provider agar state clip berubah menjadi rendered
        ref.invalidate(clipsProvider);
        ref.invalidate(allClipsProvider);

        // 5. Tampilkan Dialog Sukses
        showDialog<void>(
          context: context,
          builder: (ctx) => AlertDialog(
            backgroundColor: CfColors.surface,
            shape: RoundedRectangleBorder(
              borderRadius: BorderRadius.circular(16),
              side: const BorderSide(color: CfColors.border),
            ),
            title: const Row(
              children: [
                Icon(
                  LucideIcons.checkCircle2,
                  color: Colors.greenAccent,
                  size: 22,
                ),
                SizedBox(width: 8),
                Text(
                  'Video Berhasil Diekspor!',
                  style: TextStyle(
                    color: CfColors.textPrimary,
                    fontSize: 16,
                    fontWeight: FontWeight.bold,
                  ),
                ),
              ],
            ),
            content: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                const Text(
                  'Klip video 1080p berhasil dirender dan otomatis diunduh ke komputer Anda:',
                  style: TextStyle(color: CfColors.textSecondary, fontSize: 13),
                ),
                const SizedBox(height: 12),
                Container(
                  width: double.infinity,
                  padding: const EdgeInsets.all(12),
                  decoration: BoxDecoration(
                    color: CfColors.surfaceRaised,
                    borderRadius: BorderRadius.circular(8),
                    border: Border.all(color: CfColors.border),
                  ),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Row(
                        children: [
                          const Icon(
                            LucideIcons.film,
                            size: 14,
                            color: CfColors.brand,
                          ),
                          const SizedBox(width: 6),
                          Expanded(
                            child: Text(
                              fileName,
                              style: const TextStyle(
                                color: CfColors.textPrimary,
                                fontWeight: FontWeight.bold,
                                fontSize: 13,
                              ),
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                            ),
                          ),
                        ],
                      ),
                      const SizedBox(height: 6),
                      Text(
                        savedPath,
                        style: const TextStyle(
                          color: CfColors.textTertiary,
                          fontSize: 11,
                          fontFamily: 'GeistMono',
                        ),
                        maxLines: 2,
                        overflow: TextOverflow.ellipsis,
                      ),
                    ],
                  ),
                ),
                const SizedBox(height: 12),
                Row(
                  children: [
                    Container(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 8,
                        vertical: 4,
                      ),
                      decoration: BoxDecoration(
                        color: Colors.greenAccent.withValues(alpha: 0.15),
                        borderRadius: BorderRadius.circular(4),
                      ),
                      child: const Text(
                        '1080×1920 (9:16) • 60 FPS',
                        style: TextStyle(
                          color: Colors.greenAccent,
                          fontSize: 11,
                          fontWeight: FontWeight.bold,
                        ),
                      ),
                    ),
                  ],
                ),
              ],
            ),
            actions: [
              TextButton.icon(
                icon: const Icon(LucideIcons.folderOpen, size: 14),
                label: const Text('Buka Folder'),
                style: TextButton.styleFrom(
                  foregroundColor: CfColors.textSecondary,
                ),
                onPressed: () {
                  if (Platform.isWindows) {
                    Process.run('explorer.exe', ['/select,', savedPath]);
                  }
                },
              ),
              ElevatedButton.icon(
                style: ElevatedButton.styleFrom(
                  backgroundColor: const Color(0xFF2563EB),
                  foregroundColor: Colors.white,
                  shape: RoundedRectangleBorder(
                    borderRadius: BorderRadius.circular(8),
                  ),
                ),
                icon: const Icon(LucideIcons.play, size: 14),
                label: const Text('Buka Video'),
                onPressed: () {
                  if (Platform.isWindows) {
                    Process.run('explorer.exe', [savedPath]);
                  }
                },
              ),
              TextButton(
                onPressed: () => Navigator.pop(ctx),
                child: const Text(
                  'Tutup',
                  style: TextStyle(color: CfColors.brand),
                ),
              ),
            ],
          ),
        );
      } else if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          const SnackBar(
            content: Text(
              'Render selesai tetapi gagal menyimpan ke folder Downloads.',
            ),
            backgroundColor: Colors.orangeAccent,
          ),
        );
      }
    } catch (e) {
      if (mounted) Navigator.of(context, rootNavigator: true).pop();
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text('Terjadi kesalahan saat render: $e'),
            backgroundColor: CfColors.error,
          ),
        );
      }
    }
  }

  void _handleExport() {
    showDialog<void>(
      context: context,
      builder: (ctx) => AlertDialog(
        backgroundColor: CfColors.surface,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(16),
          side: const BorderSide(color: CfColors.border),
        ),
        title: const Row(
          children: [
            Icon(LucideIcons.downloadCloud, color: Color(0xFF3B82F6), size: 20),
            SizedBox(width: 8),
            Text(
              'Export Video Klip',
              style: TextStyle(
                color: CfColors.textPrimary,
                fontSize: 16,
                fontWeight: FontWeight.bold,
              ),
            ),
          ],
        ),
        content: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            const Text(
              'Klip ini akan dirender menjadi file MP4 siap unggah sesuai pengaturan editor Anda:',
              style: TextStyle(color: CfColors.textSecondary, fontSize: 12.5),
            ),
            const SizedBox(height: 12),
            _exportSummaryRow(
              'Resolusi Output',
              '$_exportResolution (9:16) · 60 FPS',
            ),
            _exportSummaryRow('Format Kanvas', _selectedCropMode.toUpperCase()),
            _exportSummaryRow(
              'Template Hook',
              _hookTemplateDisplayName(_hookTemplate),
            ),
            _exportSummaryRow(
              'Gaya Captions',
              _presetDisplayName(_captionPreset),
            ),
            _exportSummaryRow(
              'Filter Warna',
              '$_selectedFilter (${(_filterIntensity * 100).round()}%)',
            ),
          ],
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(ctx),
            child: const Text(
              'Batal',
              style: TextStyle(color: CfColors.textTertiary),
            ),
          ),
          ElevatedButton.icon(
            style: ElevatedButton.styleFrom(
              backgroundColor: const Color(0xFF2563EB),
              foregroundColor: Colors.white,
              shape: RoundedRectangleBorder(
                borderRadius: BorderRadius.circular(10),
              ),
            ),
            icon: const Icon(LucideIcons.download, size: 15),
            label: Text(
              'Render MP4 ($_exportResolution)',
              style: const TextStyle(fontWeight: FontWeight.bold),
            ),
            onPressed: () {
              Navigator.pop(ctx);
              final clip = _liveSyncedClip ?? _currentClip;
              if (clip != null) {
                _executeExportAndDownload(clip);
              }
            },
          ),
        ],
      ),
    );
  }

  Widget _exportSummaryRow(String label, String value) {
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 3),
      child: Row(
        mainAxisAlignment: MainAxisAlignment.spaceBetween,
        children: [
          Text(
            label,
            style: const TextStyle(color: CfColors.textTertiary, fontSize: 12),
          ),
          Text(
            value,
            style: const TextStyle(
              color: CfColors.textPrimary,
              fontSize: 12,
              fontWeight: FontWeight.bold,
            ),
          ),
        ],
      ),
    );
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
      default:
        return 'Editor';
    }
  }

  @override
  Widget build(BuildContext context) {
    final activeId = ref.watch(activeSourceIdProvider);
    final clipsAsync = ref.watch(clipsProvider(activeId));
    final clips = clipsAsync.value ?? [];

    Clip? activeClip = _currentClip;
    if (activeClip == null) {
      if (widget.clipId != null) {
        activeClip = clips.where((c) => c.id == widget.clipId).firstOrNull;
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

    if (activeClip != null &&
        _loadedVideoUrl == null &&
        !_isPlayerLoading &&
        !_hasPlayerError) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) _setupVideoForClip(activeClip!);
      });
    }

    final liveClip = _liveSyncedClip ?? activeClip;

    return Scaffold(
      backgroundColor: CfColors.bg,
      appBar: AppBar(
        backgroundColor: CfColors.bg,
        elevation: 0,
        leading: Padding(
          padding: const EdgeInsets.all(8.0),
          child: InkWell(
            onTap: () async {
              await _handleApplySettings(showToast: false);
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
        child: AdaptiveLayout(
          compact: (ctx) => _buildCompactLayout(liveClip, clips),
          expanded: (ctx) => _buildDesktopLayout(liveClip, clips),
        ),
      ),
    );
  }

  Widget _buildCompactLayout(Clip? clip, List<Clip> allClips) {
    return Column(
      children: [
        Expanded(
          flex: _showToolPanel ? 4 : 5,
          child: _buildVideoPreviewContainer(clip),
        ),
        _buildPlaybackControlBar(clip),
        Expanded(
          flex: 5,
          child: _showToolPanel
              ? _buildActiveToolPanel(isDesktop: false)
              : _buildMultiTrackTimeline(clip, allClips),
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
          child: Column(
            children: [
              Expanded(
                flex: 5,
                child: Center(
                  child: AspectRatio(
                    aspectRatio: 9 / 16,
                    child: _buildVideoPreviewContainer(clip),
                  ),
                ),
              ),
              _buildPlaybackControlBar(clip),
              const Divider(height: 1, color: CfColors.border),
              Expanded(
                flex: 4,
                child: _buildMultiTrackTimeline(clip, allClips),
              ),
            ],
          ),
        ),
        Container(
          width: 360,
          color: CfColors.surface,
          child: _buildActiveToolPanel(isDesktop: true),
        ),
      ],
    );
  }

  Widget _buildVideoLayer(VideoPlayerController controller) {
    final videoWidget = FittedBox(
      fit: BoxFit.cover,
      child: SizedBox(
        width: controller.value.size.width,
        height: controller.value.size.height,
        child: VideoPlayer(controller),
      ),
    );

    switch (_selectedCropMode) {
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

  Widget _buildVideoPreviewContainer(Clip? clip) {
    if (_showMotionPreview && _motionPreviewUrl != null) {
      return Center(
        child: Stack(
          alignment: Alignment.center,
          children: [
            MotionPreviewPlayer(
              url: _motionPreviewUrl!,
              maxHeight: 520,
              onFullscreen: () =>
                  showMotionPreviewDialog(context, _motionPreviewUrl!),
            ),
            Positioned(
              top: 12,
              right: 12,
              child: ElevatedButton.icon(
                style: ElevatedButton.styleFrom(
                  backgroundColor: CfColors.brand,
                  foregroundColor: Colors.black,
                  padding: const EdgeInsets.symmetric(
                    horizontal: 10,
                    vertical: 6,
                  ),
                ),
                onPressed: () => setState(() => _showMotionPreview = false),
                icon: const Icon(LucideIcons.video, size: 14),
                label: const Text(
                  'Klip Asli',
                  style: TextStyle(fontSize: 10, fontWeight: FontWeight.bold),
                ),
              ),
            ),
          ],
        ),
      );
    }

    final controller = _videoController;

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
                  _buildVideoLayer(controller)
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

                // Filter Tint
                if (_selectedFilter != 'Normal')
                  IgnorePointer(
                    child: Container(
                      color: _getFilterColor(
                        _selectedFilter,
                      ).withValues(alpha: _filterIntensity * 0.25),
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

                if (clip?.motionSpec != null)
                  Positioned(
                    top: 12,
                    right: 12,
                    child: ElevatedButton.icon(
                      onPressed: _isMotionPreviewLoading
                          ? null
                          : () => _toggleMotionPreview(clip!),
                      icon: _isMotionPreviewLoading
                          ? const SizedBox(
                              width: 12,
                              height: 12,
                              child: CircularProgressIndicator(strokeWidth: 2),
                            )
                          : Icon(
                              _showMotionPreview
                                  ? LucideIcons.video
                                  : LucideIcons.sparkles,
                              size: 13,
                            ),
                      label: Text(
                        _showMotionPreview ? 'Klip Asli' : 'Preview Motion',
                        style: const TextStyle(fontSize: 10),
                      ),
                      style: ElevatedButton.styleFrom(
                        backgroundColor: CfColors.surfaceHigh,
                        foregroundColor: CfColors.textPrimary,
                        padding: const EdgeInsets.symmetric(
                          horizontal: 8,
                          vertical: 6,
                        ),
                      ),
                    ),
                  ),

                // Hook Headline Visual Banner
                if (_showHeadline && _headlineController.text.trim().isNotEmpty)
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
                if (_showCaptions && clip != null)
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

                    return Positioned(
                      top: (460 * _captionPositionY - 20).clamp(60.0, 410.0),
                      left: 12,
                      right: 12,
                      child: Center(
                        child: CapCutCaptionOverlay(
                          words: displayWords,
                          currentPlaybackMs: _currentPlaybackMs,
                          style: _captionPreset,
                          activeColorHex: _captionActiveColor,
                          fontFamily: _selectedFont,
                          isUppercase: _captionUppercase,
                          fontSize: _captionFontSize,
                          animationType: _captionAnimation,
                        ),
                      ),
                    );
                  }(),

                // Timer Bar di Atas Kanvas
                if (_showTimerBar && clip != null)
                  Positioned(
                    top: 0,
                    left: 0,
                    right: 0,
                    child: LinearProgressIndicator(
                      value: _getClipProgress(clip),
                      backgroundColor: Colors.white.withValues(alpha: 0.2),
                      valueColor: const AlwaysStoppedAnimation<Color>(
                        Color(0xFF3B82F6),
                      ),
                      minHeight: 3,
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

  double _getClipProgress(Clip clip) {
    final cur = _currentPlaybackMs - clip.startMs;
    final dur = clip.durationMs;
    if (dur <= 0) return 0.0;
    return (cur / dur).clamp(0.0, 1.0);
  }

  Color _getFilterColor(String filter) {
    switch (filter) {
      case 'Dramatic':
        return const Color(0xFF3B82F6);
      case 'Detailing':
        return const Color(0xFFF59E0B);
      case 'Vibrant':
        return const Color(0xFFEC4899);
      case 'Teal & Orange':
        return const Color(0xFF06B6D4);
      case 'Vintage':
        return const Color(0xFF8B5CF6);
      case 'Noir':
        return const Color(0xFF64748B);
      case 'Warm':
        return const Color(0xFFFF9800);
      case 'Cool':
        return const Color(0xFF2196F3);
      case 'Mono':
        return const Color(0xFF9E9E9E);
      default:
        return Colors.transparent;
    }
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
    final curSec = (_currentPlaybackMs / 1000).floor();
    final durSec = ((clip?.durationMs ?? 30000) / 1000).floor();
    final timeStr = '${_formatDuration(curSec)} / ${_formatDuration(durSec)}';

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
                Text(
                  timeStr,
                  style: const TextStyle(
                    color: CfColors.textPrimary,
                    fontSize: 11,
                    fontWeight: FontWeight.w600,
                    fontFamily: 'GeistMono',
                  ),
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

  Widget _buildAudioPanel(bool isDesktop) {
    return Column(
      children: [
        _panelHeader('Audio Enhancement', isDesktop: isDesktop),
        Expanded(
          child: ListView(
            padding: const EdgeInsets.all(CfSpace.s4),
            children: [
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
                onChanged: (v) => setState(() => _volumeLevel = v),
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

  Widget _buildFilterPanel(bool isDesktop) {
    final filters = [
      'Normal',
      'Dramatic',
      'Detailing',
      'Vibrant',
      'Teal & Orange',
      'Vintage',
      'Noir',
    ];

    return Column(
      children: [
        _panelHeader('Preset Filter & Efek', isDesktop: isDesktop),
        Expanded(
          child: ListView(
            padding: const EdgeInsets.all(CfSpace.s4),
            children: [
              const Text(
                '7 Preset Warna Sinematik (PRD §16):',
                style: TextStyle(color: CfColors.textSecondary, fontSize: 13),
              ),
              const SizedBox(height: 8),
              Wrap(
                spacing: 8,
                runSpacing: 8,
                children: filters.map((f) {
                  final isSelected = _selectedFilter == f;
                  return ChoiceChip(
                    label: Text(f),
                    selected: isSelected,
                    selectedColor: CfColors.brand.withValues(alpha: 0.2),
                    backgroundColor: CfColors.surfaceRaised,
                    onSelected: (_) => setState(() => _selectedFilter = f),
                  );
                }).toList(),
              ),
              const SizedBox(height: 16),
              Text(
                'Intensitas Efek: ${(_filterIntensity * 100).toInt()}%',
                style: const TextStyle(
                  color: CfColors.textSecondary,
                  fontSize: 13,
                ),
              ),
              Slider(
                value: _filterIntensity,
                min: 0.0,
                max: 1.0,
                divisions: 10,
                activeColor: CfColors.brand,
                onChanged: (v) => setState(() => _filterIntensity = v),
              ),
            ],
          ),
        ),
      ],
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

  Widget _buildMultiTrackTimeline(Clip? clip, List<Clip> allClips) {
    if (clip == null) return const SizedBox.shrink();
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (clip.motionSpec != null)
          MotionBeatsTimelineStrip(
            clip: clip,
            currentPlaybackMs: _currentPlaybackMs,
            onSeek: (ms) =>
                _videoController?.seekTo(Duration(milliseconds: ms)),
          ),
        ClipTimeline(
          clip: clip,
          existingClips: allClips,
          currentPlaybackMs: _currentPlaybackMs,
          videoController: _videoController,
          onTrackTap: (tabIdx) => setState(() {
            _activeTabIndex = tabIdx;
            _showToolPanel = true;
          }),
          onEditSpecChanged: (patch) {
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
              if (patch.containsKey('filter')) {
                _selectedFilter = patch['filter'] as String;
              }
              if (patch.containsKey('volume')) {
                _volumeLevel = (patch['volume'] as num).toDouble();
                _videoController?.setVolume(_volumeLevel);
              }
              final mergedSpec = {...?_currentClip?.editSpec, ...patch};
              _currentClip = _currentClip?.copyWith(editSpec: mergedSpec);
            });
          },
          onSeek: (value) =>
              _videoController?.seekTo(Duration(milliseconds: value)),
          onTrim: (startMs, endMs) => _handleTimelineTrim(clip, startMs, endMs),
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
