// Layar Editor 6-Tab Multi-Track ClipForge.
// Sesuai PRD Bagian 16, DESIGN.md §5.4, §4.8, §4.9 dan referensi UI.

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:lucide_icons/lucide_icons.dart';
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

class EditorScreen extends ConsumerStatefulWidget {
  const EditorScreen({
    super.key,
    this.initialClip,
    this.clipId,
  });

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

  // Tab aktif (0: Cut/Format, 1: Text, 2: Music, 3: Sticker/Overlay, 4: Filter/Effects, 5: Adjust/Captions)
  int _activeTabIndex = 1;
  bool _showToolPanel = true;

  // --- State Tab 0: Format & Crop ---
  String _selectedAspectRatio = '9:16';
  String _selectedCropMode = 'center'; // 'center', 'blur_fill', 'face'

  // --- State Tab 1: Text & Typography ---
  late TextEditingController _headlineController;
  bool _showHeadline = false; // Default false agar tidak menutupi video saat dibuka
  String _selectedFont = 'Geist';
  String _selectedWeight = 'Regular';
  int _selectedAlignIndex = 1; // Center
  int _selectedCaseIndex = 0; // Normal
  Color _selectedTextColor = Colors.white;

  // --- State Tab 2: Audio & Music ---
  bool _noiseReduction = true;
  bool _loudnessNormalization = true;
  double _volumeLevel = 1.0;

  // --- State Tab 3: Overlay & Watermark ---
  bool _showWatermark = true;
  String _watermarkText = '@ClipForge';
  bool _showTimerBar = true;

  // --- State Tab 4: Effects / Filter (7 Preset Sesuai PRD §16) ---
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

  void _initCaptionsFromClip(Clip clip, {bool force = false}) {
    if (_captionInitialized && !force) return;
    final editSpec = clip.editSpec ?? {};
    _showHeadline = editSpec['show_headline'] as bool? ?? false;
    final cap = editSpec['captions'] as Map<String, dynamic>? ?? {};
    _captionPreset = cap['preset'] as String? ?? 'futuristic';
    _captionActiveColor = cap['active_word_color'] as String? ?? '#FFE600';
    _captionPositionY = (cap['position_y'] as num?)?.toDouble() ?? 0.72;
    _captionUppercase = cap['uppercase'] as bool? ?? true;
    _captionAnimation = cap['animation'] as String? ?? 'pop';
    _captionFontSize = (cap['font_size'] as num?)?.toDouble() ?? 18.0;
    _captionInitialized = true;
  }

  Clip? _currentClip;

  @override
  void initState() {
    super.initState();
    _currentClip = widget.initialClip;
    _headlineController = TextEditingController(
      text: widget.initialClip?.hookHeadline ?? widget.initialClip?.title ?? 'Klip Keren',
    );
    if (widget.initialClip != null) {
      _initCaptionsFromClip(widget.initialClip!);
    }
  }

  Future<void> _generateTextFromSpokenWords(Clip? clip) async {
    if (clip == null) return;
    setState(() => _isGeneratingText = true);
    try {
      final res = await generateClipText(ref, clip.id);
      if (res != null) {
        final newHook = res['hook_headline'] as String? ?? res['title'] as String? ?? '';
        setState(() {
          _headlineController.text = newHook;
        });
        if (mounted) {
          ScaffoldMessenger.of(context).showSnackBar(
            SnackBar(
              content: Row(
                children: [
                  const Icon(LucideIcons.sparkles, color: CfColors.selection, size: 18),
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

  @override
  void dispose() {
    _videoController?.removeListener(_onVideoTick);
    _videoController?.dispose();
    _headlineController.dispose();
    super.dispose();
  }

  void _setupVideoForClip(Clip clip) {
    final baseUrl = ref.read(dioProvider).options.baseUrl;
    final mediaHost = baseUrl.replaceAll(RegExp(r'/api/v1/?$'), '');
    final previewUrl = '$mediaHost/workspace/proxies/${clip.sourceId}_preview.mp4';
    if (_loadedVideoUrl == previewUrl && _videoController != null) return;

    _loadedVideoUrl = previewUrl;
    _videoController?.removeListener(_onVideoTick);
    _videoController?.dispose();

    setState(() {
      _isPlayerLoading = true;
      _hasPlayerError = false;
      _isPlaying = false;
    });

    final controller = VideoPlayerController.networkUrl(Uri.parse(previewUrl));
    _videoController = controller;

    controller.initialize().then((_) {
      if (!mounted) return;
      controller.addListener(_onVideoTick);
      controller.seekTo(Duration(milliseconds: clip.startMs));
      setState(() {
        _isPlayerLoading = false;
        _hasPlayerError = false;
        _currentPlaybackMs = clip.startMs;
      });
    }).catchError((err) {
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

    final posMs = controller.value.position.inMilliseconds;
    if (posMs != _currentPlaybackMs) {
      setState(() {
        _currentPlaybackMs = posMs;
      });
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

  Future<void> _handleApplySettings() async {
    final clip = _currentClip;
    if (clip != null) {
      final currentCaptions = (clip.editSpec?['captions'] as Map<String, dynamic>?) ?? {};
      final mergedCaptions = Map<String, dynamic>.from(currentCaptions);
      mergedCaptions['preset'] = _captionPreset;
      mergedCaptions['active_word_color'] = _captionActiveColor;
      mergedCaptions['position_y'] = _captionPositionY;
      mergedCaptions['uppercase'] = _captionUppercase;
      mergedCaptions['animation'] = _captionAnimation;
      mergedCaptions['font_size'] = _captionFontSize;
      mergedCaptions['words_per_page'] = 3;

      final newEditSpec = {
        'aspect_ratio': _selectedAspectRatio,
        'crop_mode': _selectedCropMode,
        'font': _selectedFont,
        'weight': _selectedWeight,
        'align': _selectedAlignIndex,
        'case': _selectedCaseIndex,
        'show_headline': _showHeadline,
        'noise_reduction': _noiseReduction,
        'loudness_norm': _loudnessNormalization,
        'volume': _volumeLevel,
        'watermark': _showWatermark,
        'watermark_text': _watermarkText,
        'timer_bar': _showTimerBar,
        'filter': _selectedFilter,
        'filter_intensity': _filterIntensity,
        'show_captions': _showCaptions,
        'caption_style': _captionPreset,
        'captions': mergedCaptions,
      };

      await updateClipData(ref, clip.id, {
        'hook_headline': _headlineController.text,
        'edit_spec': newEditSpec,
      });

      _currentClip = clip.copyWith(
        hookHeadline: _headlineController.text,
        editSpec: newEditSpec,
      );

      // Update langsung spesifikasi captions agar ASS di-generate ulang
      final spec = CaptionEditSpec(
        preset: _captionPreset,
        activeWordColor: _captionActiveColor,
        positionY: _captionPositionY,
        uppercase: _captionUppercase,
        animation: _captionAnimation,
        wordsPerPage: 3,
      );
      await updateClipCaptionSettings(ref, clip.id, spec);
    }

    if (!mounted) return;
    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(
        content: Row(
          children: [
            const Icon(LucideIcons.checkCircle2, color: CfColors.brand, size: 18),
            const SizedBox(width: 8),
            Text('Pengaturan ${_getTabName(_activeTabIndex)} tersimpan ke database!'),
          ],
        ),
        backgroundColor: CfColors.surfaceHigh,
        duration: const Duration(seconds: 2),
      ),
    );
  }

  void _handleExport() {
    showDialog(
      context: context,
      builder: (ctx) => AlertDialog(
        backgroundColor: CfColors.surface,
        title: const Row(
          children: [
            Icon(LucideIcons.sparkles, color: CfColors.brand, size: 20),
            SizedBox(width: 8),
            Text('Ekspor Klip Video', style: TextStyle(color: CfColors.textPrimary, fontSize: 16)),
          ],
        ),
        content: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            const Text(
              'Video akan dirender dari file master beresolusi Full HD dengan konfigurasi editor:',
              style: TextStyle(color: CfColors.textSecondary, fontSize: 13),
            ),
            const SizedBox(height: 12),
            _infoRow('Resolusi', '1080x1920 (Shorts 9:16) · 60 FPS'),
            _infoRow('Crop Mode', _selectedCropMode),
            _infoRow('Preset Efek', _selectedFilter),
            _infoRow('Tipografi', '$_selectedFont ($_selectedWeight)'),
            _infoRow('Audio', _noiseReduction ? 'Noise Reduction + Loudnorm' : 'Normal'),
          ],
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(ctx),
            child: const Text('Batal', style: TextStyle(color: CfColors.textTertiary)),
          ),
          CfButton.primary(
            label: 'Mulai Ekspor Sekarang',
            icon: LucideIcons.downloadCloud,
            onPressed: () {
              Navigator.pop(ctx);
              ScaffoldMessenger.of(context).showSnackBar(
                const SnackBar(
                  content: Text('Job render berhasil dikirim ke backend GPU!'),
                  backgroundColor: CfColors.brand,
                ),
              );
            },
          ),
        ],
      ),
    );
  }

  Widget _infoRow(String label, String value) {
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 2),
      child: Row(
        mainAxisAlignment: MainAxisAlignment.spaceBetween,
        children: [
          Text(label, style: const TextStyle(color: CfColors.textTertiary, fontSize: 12)),
          Text(value, style: const TextStyle(color: CfColors.textPrimary, fontSize: 12, fontWeight: FontWeight.bold)),
        ],
      ),
    );
  }

  String _getTabName(int index) {
    switch (index) {
      case 0: return 'Cut / Format';
      case 1: return 'Typography';
      case 2: return 'Audio';
      case 3: return 'Sticker / Overlay';
      case 4: return 'Filter & Efek';
      case 5: return 'Captions';
      default: return 'Editor';
    }
  }

  @override
  Widget build(BuildContext context) {
    final activeId = ref.watch(activeSourceIdProvider);
    final clipsAsync = ref.watch(clipsProvider(activeId));
    final sourcesAsync = ref.watch(sourcesProvider);
    final clips = clipsAsync.value ?? [];
    final sources = sourcesAsync.value ?? [];

    Clip? activeClip = _currentClip;
    if (activeClip == null) {
      if (widget.clipId != null) {
        activeClip = clips.where((c) => c.id == widget.clipId).firstOrNull;
      }
      activeClip ??= clips.firstOrNull;
      if (activeClip != null && _currentClip == null) {
        _currentClip = activeClip;
        _headlineController.text = activeClip.hookHeadline ?? activeClip.title ?? 'Klip Keren';
        _initCaptionsFromClip(activeClip);
      }
    } else if (clips.isNotEmpty) {
      // Sync dengan data terbaru dari database
      final currentId = activeClip.id;
      final latest = clips.where((c) => c.id == currentId).firstOrNull;
      if (latest != null && latest.editSpec != _currentClip?.editSpec) {
        _currentClip = latest;
      }
    }

    if (activeClip != null && _loadedVideoUrl == null && !_isPlayerLoading && !_hasPlayerError) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) _setupVideoForClip(activeClip!);
      });
    }

    final activeSource = sources.where((s) => s.id == (activeClip?.sourceId ?? activeId)).firstOrNull ?? sources.firstOrNull;
    final titleText = activeClip?.title ?? activeSource?.fileName ?? 'Editor Video Multi-Track';
    final subtitleText = activeClip != null
        ? '${activeClip.durationLabel} · 1080x1920 (9:16)'
        : '1080x1920 · 60 FPS';

    return Scaffold(
      backgroundColor: CfColors.bg,
      appBar: AppBar(
        backgroundColor: CfColors.bg,
        elevation: 0,
        leading: IconButton(
          icon: const Icon(LucideIcons.chevronLeft, color: CfColors.textPrimary),
          tooltip: 'Kembali',
          onPressed: () => context.go('/review'),
        ),
        title: Column(
          children: [
            Text(
              titleText,
              style: const TextStyle(
                color: CfColors.textPrimary,
                fontSize: 14,
                fontWeight: FontWeight.w600,
              ),
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
            ),
            const SizedBox(height: 1),
            Text(
              subtitleText,
              style: const TextStyle(
                color: CfColors.textTertiary,
                fontSize: 10,
                fontFamily: 'GeistMono',
              ),
            ),
          ],
        ),
        actions: [
          IconButton(
            icon: const Icon(LucideIcons.settings, color: CfColors.textSecondary, size: 18),
            tooltip: 'Pengaturan Proyek',
            onPressed: () {},
          ),
          IconButton(
            icon: const Icon(LucideIcons.share, color: CfColors.brand, size: 18),
            tooltip: 'Ekspor Video',
            onPressed: _handleExport,
          ),
        ],
      ),
      body: SafeArea(
        child: AdaptiveLayout(
          compact: (ctx) => _buildCompactLayout(activeClip),
          expanded: (ctx) => _buildDesktopLayout(activeClip),
        ),
      ),
    );
  }

  Widget _buildCompactLayout(Clip? clip) {
    return Column(
      children: [
        // 1. Preview Video 9:16
        Expanded(
          flex: _showToolPanel ? 4 : 5,
          child: _buildVideoPreviewContainer(clip),
        ),

        // 2. Playback Control Bar
        _buildPlaybackControlBar(clip),

        // 3. Area Bawah: Multi-Track Timeline ATAU Tool Panel Sheet
        Expanded(
          flex: 5,
          child: _showToolPanel
              ? _buildActiveToolPanel(isDesktop: false)
              : _buildMultiTrackTimeline(clip),
        ),

        // 4. Bilah Tab Alat 6 Tab Bawah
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

  Widget _buildDesktopLayout(Clip? clip) {
    return Row(
      children: [
        // Tab alat vertikal kiri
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

        // Area Tengah: Preview Video + Timeline Multi-Track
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
                child: _buildMultiTrackTimeline(clip),
              ),
            ],
          ),
        ),

        // Inspektor Panel Alat Kanan (Desktop)
        Container(
          width: 340,
          color: CfColors.surface,
          child: _buildActiveToolPanel(isDesktop: true),
        ),
      ],
    );
  }

  Widget _buildVideoPreviewContainer(Clip? clip) {
    final controller = _videoController;

    return Center(
      child: AspectRatio(
        aspectRatio: _selectedAspectRatio == '1:1'
            ? 1.0
            : _selectedAspectRatio == '16:9'
                ? 16 / 9
                : 9 / 16,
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
                // 1. Lapisan Video Asli
                if (controller != null && controller.value.isInitialized)
                  FittedBox(
                    fit: BoxFit.cover,
                    child: SizedBox(
                      width: controller.value.size.width,
                      height: controller.value.size.height,
                      child: VideoPlayer(controller),
                    ),
                  )
                else if (_isPlayerLoading)
                  const Center(child: CircularProgressIndicator(color: CfColors.brand))
                else
                  const Center(
                    child: Icon(LucideIcons.film, size: 48, color: CfColors.textTertiary),
                  ),

                // 2. Filter Tint / Effect Preview
                if (_selectedFilter != 'Normal')
                  Container(
                    color: _getFilterColor(_selectedFilter).withValues(alpha: _filterIntensity * 0.25),
                  ),

                // 3. Overlay Watermark (Tab 3)
                if (_showWatermark)
                  Positioned(
                    top: 14,
                    right: 14,
                    child: Container(
                      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
                      decoration: BoxDecoration(
                        color: Colors.black.withValues(alpha: 0.6),
                        borderRadius: BorderRadius.circular(4),
                      ),
                      child: Text(
                        _watermarkText,
                        style: const TextStyle(
                          color: Colors.white,
                          fontSize: 10,
                          fontWeight: FontWeight.bold,
                        ),
                      ),
                    ),
                  ),

                // 4. Overlay Live Dynamic Karaoke Subtitle Animasi CapCut (Tab 5)
                if (_showCaptions && clip != null) () {
                  final transcriptAsync = ref.watch(clipTranscriptProvider(clip.id));
                  final rawWords = transcriptAsync.value ?? [];

                  final captionsAsync = ref.watch(clipCaptionsProvider(clip.id));
                  final overrides = captionsAsync.value?.editSpec.overrides ??
                      ((clip.editSpec?['captions']?['overrides'] as List<dynamic>?) ?? [])
                          .map((o) => CaptionOverride.fromJson(o as Map<String, dynamic>))
                          .toList();

                  final overrideMap = {
                    for (final o in overrides)
                      if (o.idx != null) o.idx!: o
                  };

                  final filteredWords = <TranscriptWord>[];
                  for (final w in rawWords) {
                    final o = overrideMap[w.idx];
                    if (o?.delete != true) {
                      filteredWords.add(TranscriptWord(
                        idx: w.idx,
                        startMs: w.startMs,
                        endMs: w.endMs,
                        word: o?.text ?? w.word,
                        interpolated: w.interpolated,
                      ));
                    }
                    for (final ins in overrides.where((ov) => ov.afterIdx == w.idx && ov.text != null && ov.text!.isNotEmpty)) {
                      final midMs = (w.startMs + w.endMs) ~/ 2;
                      filteredWords.add(TranscriptWord(
                        idx: -1,
                        startMs: midMs,
                        endMs: w.endMs,
                        word: ins.text!,
                        interpolated: true,
                      ));
                    }
                  }

                  final displayWords = filteredWords.isNotEmpty
                      ? filteredWords
                      : [
                          TranscriptWord(idx: 0, startMs: clip.startMs, endMs: clip.startMs + 600, word: 'EDIT'),
                          TranscriptWord(idx: 1, startMs: clip.startMs + 600, endMs: clip.startMs + 1200, word: 'SUBTITLE'),
                          TranscriptWord(idx: 2, startMs: clip.startMs + 1200, endMs: clip.startMs + 1800, word: 'CAPCUT'),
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

                // 5. Overlay Hook Headline (Tab 1) - Hanya tampil jika diaktifkan pengguna
                if (_showHeadline && _headlineController.text.trim().isNotEmpty)
                  Positioned(
                    bottom: 24,
                    left: 14,
                    right: 14,
                    child: Align(
                      alignment: _getTextAlignment(),
                      child: Container(
                        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
                        decoration: BoxDecoration(
                          color: Colors.black.withValues(alpha: 0.75),
                          borderRadius: CfRadius.bSm,
                          border: Border.all(color: CfColors.selection.withValues(alpha: 0.3)),
                        ),
                        child: Text(
                          _formatTextCase(_headlineController.text),
                          textAlign: _getTextAlign(),
                          style: TextStyle(
                            color: _selectedTextColor,
                            fontSize: 13,
                            fontWeight: _getFontWeight(),
                            fontFamily: _selectedFont,
                          ),
                        ),
                      ),
                    ),
                  ),

                // 6. Timer Bar Overlay
                if (_showTimerBar && clip != null)
                  Positioned(
                    bottom: 0,
                    left: 0,
                    right: 0,
                    child: LinearProgressIndicator(
                      value: _getClipProgress(clip),
                      backgroundColor: Colors.white.withValues(alpha: 0.2),
                      valueColor: const AlwaysStoppedAnimation<Color>(CfColors.selection),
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

  double _getClipProgress(Clip clip) {
    final cur = _currentPlaybackMs - clip.startMs;
    final dur = clip.durationMs;
    if (dur <= 0) return 0.0;
    return (cur / dur).clamp(0.0, 1.0);
  }

  Color _getFilterColor(String filter) {
    switch (filter) {
      case 'Dramatic': return Colors.blueGrey;
      case 'Detailing': return Colors.cyan;
      case 'Vibrant': return Colors.amber;
      case 'Teal & Orange': return Colors.teal;
      case 'Vintage': return Colors.brown;
      case 'Noir': return Colors.black;
      default: return Colors.transparent;
    }
  }

  Alignment _getTextAlignment() {
    switch (_selectedAlignIndex) {
      case 0: return Alignment.centerLeft;
      case 1: return Alignment.center;
      case 2: return Alignment.centerRight;
      default: return Alignment.center;
    }
  }

  TextAlign _getTextAlign() {
    switch (_selectedAlignIndex) {
      case 0: return TextAlign.left;
      case 1: return TextAlign.center;
      case 2: return TextAlign.right;
      default: return TextAlign.center;
    }
  }

  FontWeight _getFontWeight() {
    switch (_selectedWeight) {
      case 'Medium': return FontWeight.w500;
      case 'Bold': return FontWeight.bold;
      case 'Black': return FontWeight.w900;
      default: return FontWeight.normal;
    }
  }

  String _formatTextCase(String text) {
    switch (_selectedCaseIndex) {
      case 1: return text.toUpperCase();
      case 2: return text.toLowerCase();
      default: return text;
    }
  }

  Widget _buildPlaybackControlBar(Clip? clip) {
    final curSec = (_currentPlaybackMs / 1000).floor();
    final durSec = ((clip?.durationMs ?? 0) / 1000).floor();
    final timeStr = '${_formatDuration(curSec)} / ${_formatDuration(durSec)}';

    return Container(
      padding: const EdgeInsets.symmetric(horizontal: CfSpace.s3),
      height: 42,
      color: CfColors.bg,
      child: Row(
        children: [
          IconButton(
            icon: Icon(
              _isPlaying ? LucideIcons.pause : LucideIcons.play,
              color: CfColors.textPrimary,
              size: 18,
            ),
            tooltip: _isPlaying ? 'Jeda' : 'Putar',
            onPressed: _togglePlayPause,
          ),
          IconButton(
            icon: const Icon(LucideIcons.rotateCcw, color: CfColors.textSecondary, size: 16),
            tooltip: 'Ulang dari awal klip',
            onPressed: _replayClip,
          ),
          const SizedBox(width: 4),
          Text(
            timeStr,
            style: const TextStyle(
              color: CfColors.textPrimary,
              fontSize: 12,
              fontFamily: 'GeistMono',
            ),
          ),
          const Spacer(),
          IconButton(
            icon: const Icon(LucideIcons.undo2, color: CfColors.textSecondary, size: 16),
            tooltip: 'Undo',
            onPressed: () {},
          ),
          IconButton(
            icon: const Icon(LucideIcons.redo2, color: CfColors.textSecondary, size: 16),
            tooltip: 'Redo',
            onPressed: () {},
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
        return _buildTypographyPanel(isDesktop);
      case 2:
        return _buildAudioPanel(isDesktop);
      case 3:
        return _buildOverlayPanel(isDesktop);
      case 4:
        return _buildFilterPanel(isDesktop);
      case 5:
        return _buildCaptionsPanel(isDesktop);
      default:
        return _buildTypographyPanel(isDesktop);
    }
  }

  Widget _panelHeader(String title, {required bool isDesktop}) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: CfSpace.s4, vertical: CfSpace.s2),
      decoration: const BoxDecoration(
        border: Border(bottom: BorderSide(color: CfColors.border)),
      ),
      child: Row(
        mainAxisAlignment: MainAxisAlignment.spaceBetween,
        children: [
          IconButton(
            icon: const Icon(LucideIcons.x, color: CfColors.textPrimary, size: 20),
            tooltip: 'Tutup panel',
            onPressed: () => setState(() => _showToolPanel = false),
          ),
          Text(
            title,
            style: const TextStyle(
              color: CfColors.textPrimary,
              fontSize: 15,
              fontWeight: FontWeight.w600,
            ),
          ),
          IconButton(
            icon: const Icon(LucideIcons.check, color: CfColors.brand, size: 20),
            tooltip: 'Terapkan',
            onPressed: _handleApplySettings,
          ),
        ],
      ),
    );
  }

  // --- 0. Panel Format & Crop ---
  Widget _buildFormatPanel(bool isDesktop) {
    return Column(
      children: [
        _panelHeader('Format & Rasio', isDesktop: isDesktop),
        Expanded(
          child: ListView(
            padding: const EdgeInsets.all(CfSpace.s4),
            children: [
              const Text('Rasio Aspek Output', style: TextStyle(color: CfColors.textSecondary, fontSize: 13)),
              const SizedBox(height: 8),
              Row(
                children: [
                  _ratioChip('9:16 (Shorts)', '9:16'),
                  const SizedBox(width: 8),
                  _ratioChip('1:1 (Feed)', '1:1'),
                  const SizedBox(width: 8),
                  _ratioChip('16:9 (Landscape)', '16:9'),
                ],
              ),
              const SizedBox(height: 16),
              const Text('Mode Crop AI (PRD §16)', style: TextStyle(color: CfColors.textSecondary, fontSize: 13)),
              const SizedBox(height: 8),
              _cropModeTile('Center Crop', 'center', 'Potong tengah 9:16 standar'),
              _cropModeTile('Blur Fill', 'blur_fill', 'Latar blur penuh dengan video asli di tengah'),
              _cropModeTile('Ikuti Wajah AI', 'face', 'Kamera otomatis mengikuti wajah subjek'),
            ],
          ),
        ),
      ],
    );
  }

  Widget _ratioChip(String label, String value) {
    final isSelected = _selectedAspectRatio == value;
    return Expanded(
      child: InkWell(
        onTap: () => setState(() => _selectedAspectRatio = value),
        borderRadius: CfRadius.bSm,
        child: Container(
          padding: const EdgeInsets.symmetric(vertical: 8),
          decoration: BoxDecoration(
            color: isSelected ? CfColors.brand.withValues(alpha: 0.15) : CfColors.surfaceRaised,
            border: Border.all(color: isSelected ? CfColors.brand : CfColors.border),
            borderRadius: CfRadius.bSm,
          ),
          child: Center(
            child: Text(
              label,
              style: TextStyle(
                color: isSelected ? CfColors.brand : CfColors.textPrimary,
                fontSize: 11,
                fontWeight: isSelected ? FontWeight.bold : FontWeight.normal,
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _cropModeTile(String title, String mode, String desc) {
    final isSelected = _selectedCropMode == mode;
    return ListTile(
      dense: true,
      contentPadding: EdgeInsets.zero,
      leading: Icon(
        isSelected ? LucideIcons.checkCircle2 : LucideIcons.circle,
        color: isSelected ? CfColors.brand : CfColors.textTertiary,
        size: 18,
      ),
      title: Text(title, style: TextStyle(color: isSelected ? CfColors.brand : CfColors.textPrimary, fontSize: 13)),
      subtitle: Text(desc, style: const TextStyle(color: CfColors.textTertiary, fontSize: 11)),
      onTap: () => setState(() => _selectedCropMode = mode),
    );
  }

  // --- 1. Panel Typography (Hook Headline) ---
  Widget _buildTypographyPanel(bool isDesktop) {
    return Column(
      children: [
        _panelHeader('Typography', isDesktop: isDesktop),
        Expanded(
          child: ListView(
            padding: const EdgeInsets.all(CfSpace.s4),
            children: [
              SwitchListTile(
                contentPadding: EdgeInsets.zero,
                activeTrackColor: CfColors.brand,
                title: const Text(
                  'Tampilkan Headline di Video',
                  style: TextStyle(color: CfColors.textPrimary, fontSize: 13, fontWeight: FontWeight.bold),
                ),
                subtitle: const Text(
                  'Aktifkan banner teks hook di atas video (bisa disembunyikan)',
                  style: TextStyle(color: CfColors.textTertiary, fontSize: 11),
                ),
                value: _showHeadline,
                onChanged: (v) => setState(() => _showHeadline = v),
              ),
              const SizedBox(height: 12),
              const Text('Hook Headline Text', style: TextStyle(color: CfColors.textSecondary, fontSize: 13)),
              const SizedBox(height: 6),
              TextField(
                controller: _headlineController,
                decoration: const InputDecoration(
                  hintText: 'Tulis kalimat hook awal klip...',
                  prefixIcon: Icon(LucideIcons.type, size: 16),
                ),
                onChanged: (_) => setState(() {}),
              ),
              const SizedBox(height: 10),
              Row(
                children: [
                  Expanded(
                    child: CfButton.secondary(
                      label: _isGeneratingText
                          ? 'Menganalisis Suara Video...'
                          : '✨ Buat Hook Otomatis dari Ucapan (Ollama)',
                      icon: LucideIcons.sparkles,
                      onPressed: _isGeneratingText ? null : () => _generateTextFromSpokenWords(_currentClip),
                    ),
                  ),
                  if (_headlineController.text.isNotEmpty) ...[
                    const SizedBox(width: 8),
                    IconButton(
                      icon: const Icon(LucideIcons.trash2, color: Colors.redAccent, size: 18),
                      tooltip: 'Hapus Teks Headline',
                      onPressed: () => setState(() => _headlineController.clear()),
                    ),
                  ],
                ],
              ),
              const SizedBox(height: 14),

              // Font picker
              Row(
                children: [
                  const SizedBox(width: 50, child: Text('Text', style: TextStyle(color: CfColors.textSecondary, fontSize: 13))),
                  Expanded(
                    child: DropdownButtonFormField<String>(
                      initialValue: _selectedFont,
                      dropdownColor: CfColors.surfaceRaised,
                      decoration: const InputDecoration(contentPadding: EdgeInsets.symmetric(horizontal: 12)),
                      items: ['Geist', 'Inter', 'Roboto', 'Montserrat', 'Oswald']
                          .map((f) => DropdownMenuItem(value: f, child: Text(f, style: const TextStyle(fontSize: 13))))
                          .toList(),
                      onChanged: (v) => setState(() => _selectedFont = v ?? 'Geist'),
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 12),

              // Weight & Color
              Row(
                children: [
                  const SizedBox(width: 50),
                  Expanded(
                    child: DropdownButtonFormField<String>(
                      initialValue: _selectedWeight,
                      dropdownColor: CfColors.surfaceRaised,
                      decoration: const InputDecoration(contentPadding: EdgeInsets.symmetric(horizontal: 12)),
                      items: ['Regular', 'Medium', 'Bold', 'Black']
                          .map((w) => DropdownMenuItem(value: w, child: Text(w, style: const TextStyle(fontSize: 13))))
                          .toList(),
                      onChanged: (v) => setState(() => _selectedWeight = v ?? 'Regular'),
                    ),
                  ),
                  const SizedBox(width: 12),
                  // Swatch warna
                  InkWell(
                    onTap: () {
                      setState(() {
                        if (_selectedTextColor == Colors.white) {
                          _selectedTextColor = CfColors.selection; // Yellow
                        } else if (_selectedTextColor == CfColors.selection) {
                          _selectedTextColor = const Color(0xFF00F0FF); // Cyan
                        } else {
                          _selectedTextColor = Colors.white;
                        }
                      });
                    },
                    child: Container(
                      width: 42,
                      height: 42,
                      decoration: BoxDecoration(
                        color: _selectedTextColor,
                        borderRadius: CfRadius.bMd,
                        border: Border.all(color: CfColors.borderStrong),
                      ),
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 14),

              // Alignment
              Row(
                children: [
                  const SizedBox(width: 50, child: Text('Align', style: TextStyle(color: CfColors.textSecondary, fontSize: 13))),
                  Expanded(
                    child: Row(
                      children: [
                        _alignBtn(0, LucideIcons.alignLeft),
                        _alignBtn(1, LucideIcons.alignCenter),
                        _alignBtn(2, LucideIcons.alignRight),
                      ],
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 14),

              // Case
              Row(
                children: [
                  const SizedBox(width: 50, child: Text('Case', style: TextStyle(color: CfColors.textSecondary, fontSize: 13))),
                  Expanded(
                    child: Row(
                      children: [
                        _caseBtn(0, '-'),
                        _caseBtn(1, 'AG'),
                        _caseBtn(2, 'ag'),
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

  Widget _alignBtn(int index, IconData icon) {
    final isSelected = _selectedAlignIndex == index;
    return Expanded(
      child: GestureDetector(
        onTap: () => setState(() => _selectedAlignIndex = index),
        child: Container(
          margin: const EdgeInsets.symmetric(horizontal: 2),
          height: 36,
          decoration: BoxDecoration(
            color: isSelected ? CfColors.surfaceHigh : Colors.transparent,
            borderRadius: CfRadius.bSm,
          ),
          child: Icon(icon, size: 16, color: isSelected ? CfColors.textPrimary : CfColors.textSecondary),
        ),
      ),
    );
  }

  Widget _caseBtn(int index, String label) {
    final isSelected = _selectedCaseIndex == index;
    return Expanded(
      child: GestureDetector(
        onTap: () => setState(() => _selectedCaseIndex = index),
        child: Container(
          margin: const EdgeInsets.symmetric(horizontal: 2),
          height: 36,
          decoration: BoxDecoration(
            color: isSelected ? CfColors.surfaceHigh : Colors.transparent,
            borderRadius: CfRadius.bSm,
          ),
          child: Center(
            child: Text(
              label,
              style: TextStyle(
                color: isSelected ? CfColors.textPrimary : CfColors.textSecondary,
                fontSize: 12,
                fontWeight: isSelected ? FontWeight.bold : FontWeight.normal,
              ),
            ),
          ),
        ),
      ),
    );
  }

  // --- 2. Panel Audio & Music ---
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
                title: const Text('Reduksi Noise AI (afftdn)', style: TextStyle(color: CfColors.textPrimary, fontSize: 13)),
                subtitle: const Text('Menghilangkan desis dan kebisingan latar suara mic', style: TextStyle(color: CfColors.textTertiary, fontSize: 11)),
                value: _noiseReduction,
                onChanged: (v) => setState(() => _noiseReduction = v),
              ),
              const Divider(color: CfColors.border),
              SwitchListTile(
                contentPadding: EdgeInsets.zero,
                activeTrackColor: CfColors.brand,
                title: const Text('Normalisasi Loudness (loudnorm)', style: TextStyle(color: CfColors.textPrimary, fontSize: 13)),
                subtitle: const Text('Standarisasi volume ke -14 LUFS standar YouTube Shorts', style: TextStyle(color: CfColors.textTertiary, fontSize: 11)),
                value: _loudnessNormalization,
                onChanged: (v) => setState(() => _loudnessNormalization = v),
              ),
              const SizedBox(height: 16),
              Text('Volume Level (${(_volumeLevel * 100).toInt()}%)', style: const TextStyle(color: CfColors.textSecondary, fontSize: 13)),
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

  // --- 3. Panel Sticker & Overlay ---
  Widget _buildOverlayPanel(bool isDesktop) {
    return Column(
      children: [
        _panelHeader('Overlay & Watermark', isDesktop: isDesktop),
        Expanded(
          child: ListView(
            padding: const EdgeInsets.all(CfSpace.s4),
            children: [
              SwitchListTile(
                contentPadding: EdgeInsets.zero,
                activeTrackColor: CfColors.brand,
                title: const Text('Tampilkan Watermark Akun', style: TextStyle(color: CfColors.textPrimary, fontSize: 13)),
                value: _showWatermark,
                onChanged: (v) => setState(() => _showWatermark = v),
              ),
              if (_showWatermark)
                TextField(
                  decoration: const InputDecoration(
                    labelText: 'Teks Watermark Channel',
                    hintText: '@nama_channel',
                  ),
                  onChanged: (v) => setState(() => _watermarkText = v),
                ),
              const SizedBox(height: 14),
              const Divider(color: CfColors.border),
              SwitchListTile(
                contentPadding: EdgeInsets.zero,
                activeTrackColor: CfColors.brand,
                title: const Text('Dynamic Timer Bar', style: TextStyle(color: CfColors.textPrimary, fontSize: 13)),
                subtitle: const Text('Garis progress visual di bagian bawah video', style: TextStyle(color: CfColors.textTertiary, fontSize: 11)),
                value: _showTimerBar,
                onChanged: (v) => setState(() => _showTimerBar = v),
              ),
            ],
          ),
        ),
      ],
    );
  }

  // --- 4. Panel Filter & Effects (7 Preset Sesuai PRD §16) ---
  Widget _buildFilterPanel(bool isDesktop) {
    final filters = [
      'Normal', 'Dramatic', 'Detailing', 'Vibrant', 'Teal & Orange', 'Vintage', 'Noir'
    ];

    return Column(
      children: [
        _panelHeader('Preset Filter & Efek', isDesktop: isDesktop),
        Expanded(
          child: ListView(
            padding: const EdgeInsets.all(CfSpace.s4),
            children: [
              const Text('7 Preset Warna Sinematik (PRD §16):', style: TextStyle(color: CfColors.textSecondary, fontSize: 13)),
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
                    labelStyle: TextStyle(
                      color: isSelected ? CfColors.brand : CfColors.textPrimary,
                      fontWeight: isSelected ? FontWeight.bold : FontWeight.normal,
                    ),
                    onSelected: (_) => setState(() => _selectedFilter = f),
                  );
                }).toList(),
              ),
              const SizedBox(height: 16),
              Text('Intensitas Efek: ${(_filterIntensity * 100).toInt()}%', style: const TextStyle(color: CfColors.textSecondary, fontSize: 13)),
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
      case 'futuristic': return 'CapCut Pop';
      case 'bold_bounce': return 'Bold Bounce';
      case 'classic_clean': return 'Classic Clean';
      case 'highlight_box': return 'Highlight Box';
      case 'minimal_sub': return 'Minimal Sub';
      default: return preset;
    }
  }

  // --- 5. Panel Captions & Subtitles ---
  Widget _buildCaptionsPanel(bool isDesktop) {
    final colorOptions = [
      {'name': 'Kuning Neon', 'hex': '#FFE600', 'color': const Color(0xFFFFE600)},
      {'name': 'Cyan Listrik', 'hex': '#00F0FF', 'color': const Color(0xFF00F0FF)},
      {'name': 'Merah Membara', 'hex': '#FF3B30', 'color': const Color(0xFFFF3B30)},
      {'name': 'Hijau Stabilo', 'hex': '#00FF66', 'color': const Color(0xFF00FF66)},
      {'name': 'Putih Bersih', 'hex': '#FFFFFF', 'color': const Color(0xFFFFFFFF)},
    ];

    final presetOptions = [
      {'id': 'futuristic', 'name': 'Futuristic (CapCut Pop)', 'desc': 'Kuning neon, font tebal, animasi pop'},
      {'id': 'bold_bounce', 'name': 'Bold Bounce', 'desc': 'Cyan elektrik, bounce dinamis'},
      {'id': 'classic_clean', 'name': 'Classic Clean', 'desc': 'Putih bersih, bayangan halus'},
      {'id': 'highlight_box', 'name': 'Highlight Box', 'desc': 'Kotak latar kontras dengan border neon'},
      {'id': 'minimal_sub', 'name': 'Minimal Sub', 'desc': 'Subtitle minimalis bawah layar'},
    ];

    return Column(
      children: [
        _panelHeader('Gaya Auto-Captions (PRD §16.1)', isDesktop: isDesktop),
        Expanded(
          child: ListView(
            padding: const EdgeInsets.all(CfSpace.s4),
            children: [
              SwitchListTile(
                contentPadding: EdgeInsets.zero,
                activeTrackColor: CfColors.brand,
                title: const Text('Bakar Subtitle Otomatis', style: TextStyle(color: CfColors.textPrimary, fontSize: 13)),
                subtitle: const Text('Menampilkan animasi kata demi kata hasil transkripsi Whisper', style: TextStyle(color: CfColors.textTertiary, fontSize: 11)),
                value: _showCaptions,
                onChanged: (v) => setState(() => _showCaptions = v),
              ),
              const SizedBox(height: 12),
              const Text('Preset Animasi Kata CapCut:', style: TextStyle(color: CfColors.textSecondary, fontSize: 13, fontWeight: FontWeight.bold)),
              const SizedBox(height: 8),
              ...presetOptions.map((opt) {
                final isSelected = _captionPreset == opt['id'];
                return ListTile(
                  dense: true,
                  contentPadding: EdgeInsets.zero,
                  leading: Icon(
                    isSelected ? LucideIcons.checkCircle2 : LucideIcons.circle,
                    color: isSelected ? CfColors.brand : CfColors.textTertiary,
                    size: 18,
                  ),
                  title: Text(opt['name']!, style: TextStyle(color: isSelected ? CfColors.brand : CfColors.textPrimary, fontSize: 13, fontWeight: isSelected ? FontWeight.bold : FontWeight.normal)),
                  subtitle: Text(opt['desc']!, style: const TextStyle(color: CfColors.textTertiary, fontSize: 11)),
                  onTap: () {
                    setState(() {
                      _captionPreset = opt['id']!;
                      if (_captionPreset == 'bold_bounce') {
                        _captionActiveColor = '#00F0FF';
                      } else if (_captionPreset == 'highlight_box') {
                        _captionActiveColor = '#00FF66';
                      } else if (_captionPreset == 'classic_clean' || _captionPreset == 'minimal_sub') {
                        _captionActiveColor = '#FFFFFF';
                      } else {
                        _captionActiveColor = '#FFE600';
                      }
                    });
                  },
                );
              }),
              const SizedBox(height: 12),
              const Text(
                'Warna Sorotan Kata Aktif:',
                style: TextStyle(color: CfColors.textSecondary, fontSize: 12, fontWeight: FontWeight.w600),
              ),
              const SizedBox(height: 8),
              Row(
                mainAxisAlignment: MainAxisAlignment.spaceBetween,
                children: colorOptions.map((c) {
                  final isSelected = _captionActiveColor.toUpperCase() == c['hex'].toString().toUpperCase();
                  return GestureDetector(
                    onTap: () => setState(() => _captionActiveColor = c['hex'] as String),
                    child: Container(
                      width: 32,
                      height: 32,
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
                                  color: (c['color'] as Color).withValues(alpha: 0.6),
                                  blurRadius: 8,
                                ),
                              ]
                            : null,
                      ),
                      child: isSelected
                          ? const Icon(LucideIcons.check, size: 16, color: Colors.black)
                          : null,
                    ),
                  );
                }).toList(),
              ),
              const SizedBox(height: 14),
              Row(
                mainAxisAlignment: MainAxisAlignment.spaceBetween,
                children: [
                  const Text('Posisi Vertikal Layar (Y):', style: TextStyle(color: CfColors.textSecondary, fontSize: 12, fontWeight: FontWeight.w500)),
                  Text(
                    '${(_captionPositionY * 100).toInt()}% ${_captionPositionY == 0.72 ? '(Zona Aman)' : ''}',
                    style: const TextStyle(color: CfColors.selection, fontSize: 12, fontWeight: FontWeight.bold, fontFamily: 'GeistMono'),
                  ),
                ],
              ),
              Slider(
                value: _captionPositionY,
                min: 0.50,
                max: 0.90,
                divisions: 40,
                activeColor: CfColors.brand,
                inactiveColor: CfColors.surfaceRaised,
                onChanged: (v) => setState(() => _captionPositionY = double.parse(v.toStringAsFixed(2))),
              ),
              const SizedBox(height: 10),
              Row(
                children: [
                  Expanded(
                    child: SwitchListTile(
                      contentPadding: EdgeInsets.zero,
                      activeTrackColor: CfColors.brand,
                      title: const Text('ALL CAPS', style: TextStyle(color: CfColors.textPrimary, fontSize: 12, fontWeight: FontWeight.w600)),
                      value: _captionUppercase,
                      onChanged: (v) => setState(() => _captionUppercase = v),
                    ),
                  ),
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
                          value: _captionAnimation,
                          isExpanded: true,
                          dropdownColor: CfColors.surfaceHigh,
                          items: const [
                            DropdownMenuItem(value: 'pop', child: Text('Animasi: Pop', style: TextStyle(fontSize: 12))),
                            DropdownMenuItem(value: 'bounce', child: Text('Animasi: Bounce', style: TextStyle(fontSize: 12))),
                            DropdownMenuItem(value: 'fade', child: Text('Animasi: Fade', style: TextStyle(fontSize: 12))),
                            DropdownMenuItem(value: 'none', child: Text('Animasi: None', style: TextStyle(fontSize: 12))),
                          ],
                          onChanged: (v) {
                            if (v != null) setState(() => _captionAnimation = v);
                          },
                        ),
                      ),
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 6),
              Text('Ukuran Font Subtitle (${_captionFontSize.toInt()} pt)', style: const TextStyle(color: CfColors.textSecondary, fontSize: 13)),
              Slider(
                value: _captionFontSize,
                min: 14.0,
                max: 26.0,
                divisions: 6,
                activeColor: CfColors.brand,
                onChanged: (v) => setState(() => _captionFontSize = v),
              ),
              const SizedBox(height: 10),
              SizedBox(
                width: double.infinity,
                child: CfButton.primary(
                  label: 'Simpan Gaya Subtitle',
                  icon: LucideIcons.save,
                  onPressed: _handleApplySettings,
                ),
              ),
              const SizedBox(height: 16),
              const Divider(color: CfColors.border),
              const SizedBox(height: 8),
              Row(
                mainAxisAlignment: MainAxisAlignment.spaceBetween,
                children: [
                  const Text(
                    'Transkrip Ucapan Video',
                    style: TextStyle(
                      color: CfColors.textPrimary,
                      fontSize: 13,
                      fontWeight: FontWeight.bold,
                    ),
                  ),
                  if (_currentClip != null)
                    TextButton.icon(
                      style: TextButton.styleFrom(padding: EdgeInsets.zero),
                      onPressed: _isGeneratingText ? null : () => _generateTextFromSpokenWords(_currentClip),
                      icon: const Icon(LucideIcons.sparkles, size: 14, color: CfColors.brand),
                      label: Text(
                        _isGeneratingText ? 'Memproses...' : 'Buat Teks AI',
                        style: const TextStyle(fontSize: 12, color: CfColors.brand),
                      ),
                    ),
                ],
              ),
              const SizedBox(height: 8),
              if (_currentClip != null) () {
                final transcriptAsync = ref.watch(clipTranscriptProvider(_currentClip!.id));
                final words = transcriptAsync.value ?? [];
                final captionsAsync = ref.watch(clipCaptionsProvider(_currentClip!.id));
                final overrides = captionsAsync.value?.editSpec.overrides ??
                    ((_currentClip!.editSpec?['captions']?['overrides'] as List<dynamic>?) ?? [])
                        .map((o) => CaptionOverride.fromJson(o as Map<String, dynamic>))
                        .toList();
                final overrideMap = {
                  for (final o in overrides)
                    if (o.idx != null) o.idx!: o
                };

                if (transcriptAsync.isLoading) {
                  return const Center(
                    child: Padding(
                      padding: EdgeInsets.all(16),
                      child: CircularProgressIndicator(color: CfColors.brand),
                    ),
                  );
                }
                if (words.isEmpty) {
                  return const Text(
                    'Tidak ada transkrip kata untuk klip ini.',
                    style: TextStyle(color: CfColors.textTertiary, fontSize: 12),
                  );
                }
                return Container(
                  padding: const EdgeInsets.all(10),
                  decoration: BoxDecoration(
                    color: CfColors.surfaceRaised,
                    borderRadius: CfRadius.bSm,
                    border: Border.all(color: CfColors.border),
                  ),
                  child: Wrap(
                    spacing: 6,
                    runSpacing: 6,
                    children: words.map((w) {
                      final o = overrideMap[w.idx];
                      final isDeleted = o?.delete == true;
                      final isEdited = o?.text != null && o!.text != w.word;
                      final displayWord = o?.text ?? w.word;
                      final isCurrent = _currentPlaybackMs >= w.startMs && _currentPlaybackMs <= w.endMs;

                      return InkWell(
                        onTap: () {
                          _videoController?.seekTo(Duration(milliseconds: w.startMs));
                        },
                        borderRadius: BorderRadius.circular(4),
                        child: Container(
                          padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 3),
                          decoration: BoxDecoration(
                            color: isDeleted
                                ? Colors.red.withValues(alpha: 0.15)
                                : isCurrent
                                    ? CfColors.selection.withValues(alpha: 0.3)
                                    : isEdited
                                        ? Colors.amber.withValues(alpha: 0.15)
                                        : CfColors.surface,
                            borderRadius: BorderRadius.circular(4),
                            border: Border.all(
                              color: isDeleted
                                  ? Colors.red.shade700
                                  : isCurrent
                                      ? CfColors.selection
                                      : isEdited
                                          ? Colors.amber
                                          : CfColors.border,
                            ),
                          ),
                          child: Text(
                            displayWord,
                            style: TextStyle(
                              decoration: isDeleted ? TextDecoration.lineThrough : null,
                              color: isDeleted
                                  ? Colors.redAccent
                                  : isCurrent
                                      ? CfColors.selection
                                      : isEdited
                                          ? Colors.amberAccent
                                          : CfColors.textPrimary,
                              fontSize: 12,
                              fontWeight: isCurrent ? FontWeight.bold : FontWeight.normal,
                            ),
                          ),
                        ),
                      );
                    }).toList(),
                  ),
                );
              }(),
            ],
          ),
        ),
      ],
    );
  }

  // --- Multi-Track Timeline Terintegrasi Data Riil ala CapCut ---
  Widget _buildMultiTrackTimeline(Clip? clip) {
    final curSec = (_currentPlaybackMs / 1000).floor();
    final durSec = ((clip?.durationMs ?? 30000) / 1000).floor();
    final step = (durSec / 4).clamp(1, 60).round();

    return Container(
      color: CfColors.bg,
      child: ListView(
        padding: const EdgeInsets.symmetric(horizontal: CfSpace.s3, vertical: 8),
        children: [
          // 1. Ruler waktu dinamis
          SizedBox(
            height: 24,
            child: Row(
              mainAxisAlignment: MainAxisAlignment.spaceBetween,
              children: [
                Text('00:00', style: const TextStyle(color: CfColors.textTertiary, fontSize: 10, fontFamily: 'GeistMono')),
                Text(_formatDuration(step), style: const TextStyle(color: CfColors.textTertiary, fontSize: 10, fontFamily: 'GeistMono')),
                Container(
                  padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 1),
                  decoration: BoxDecoration(color: Colors.white, borderRadius: BorderRadius.circular(4)),
                  child: Text(
                    _formatDuration(curSec),
                    style: const TextStyle(color: Colors.black, fontSize: 10, fontWeight: FontWeight.bold, fontFamily: 'GeistMono'),
                  ),
                ),
                Text(_formatDuration(step * 3), style: const TextStyle(color: CfColors.textTertiary, fontSize: 10, fontFamily: 'GeistMono')),
                Text(_formatDuration(durSec), style: const TextStyle(color: CfColors.textTertiary, fontSize: 10, fontFamily: 'GeistMono')),
              ],
            ),
          ),
          const SizedBox(height: 6),

          // 2. Trek Video Utama (Kuning #F6C214) - Klik untuk buka Tab 0 Format & Cut
          InkWell(
            onTap: () => setState(() {
              _activeTabIndex = 0;
              _showToolPanel = true;
            }),
            borderRadius: BorderRadius.circular(8),
            child: AnimatedContainer(
              duration: const Duration(milliseconds: 150),
              height: 44,
              decoration: BoxDecoration(
                color: CfColors.surfaceRaised,
                borderRadius: BorderRadius.circular(8),
                border: Border.all(
                  color: _activeTabIndex == 0 ? Colors.white : CfColors.selection,
                  width: _activeTabIndex == 0 ? 2.5 : 1.5,
                ),
                boxShadow: _activeTabIndex == 0
                    ? [
                        BoxShadow(
                          color: CfColors.selection.withValues(alpha: 0.4),
                          blurRadius: 8,
                          spreadRadius: 1,
                        ),
                      ]
                    : null,
              ),
              child: Row(
                children: [
                  Container(
                    width: 14,
                    decoration: const BoxDecoration(
                      color: CfColors.selection,
                      borderRadius: BorderRadius.only(topLeft: Radius.circular(6), bottomLeft: Radius.circular(6)),
                    ),
                    child: const Center(child: Icon(LucideIcons.chevronLeft, size: 10, color: CfColors.onAccent)),
                  ),
                  Expanded(
                    child: Padding(
                      padding: const EdgeInsets.symmetric(horizontal: 8),
                      child: Row(
                        mainAxisAlignment: MainAxisAlignment.spaceBetween,
                        children: [
                          Row(
                            children: [
                              const Icon(LucideIcons.film, size: 13, color: CfColors.selection),
                              const SizedBox(width: 6),
                              Text(
                                clip?.title ?? 'Klip Video Utama',
                                style: const TextStyle(color: CfColors.textPrimary, fontSize: 11, fontWeight: FontWeight.bold),
                              ),
                            ],
                          ),
                          Row(
                            children: [
                              Text(
                                clip?.durationLabel ?? '30s',
                                style: const TextStyle(color: CfColors.textSecondary, fontSize: 10, fontFamily: 'GeistMono'),
                              ),
                              const SizedBox(width: 6),
                              const Icon(LucideIcons.scissors, size: 12, color: CfColors.selection),
                            ],
                          ),
                        ],
                      ),
                    ),
                  ),
                  Container(
                    width: 14,
                    decoration: const BoxDecoration(
                      color: CfColors.selection,
                      borderRadius: BorderRadius.only(topRight: Radius.circular(6), bottomRight: Radius.circular(6)),
                    ),
                    child: const Center(child: Icon(LucideIcons.chevronRight, size: 10, color: CfColors.onAccent)),
                  ),
                ],
              ),
            ),
          ),
          const SizedBox(height: 6),

          // 3. Trek Audio: Ungu #A27CF4 - Klik untuk buka Tab 2 Audio
          _TrackBlock(
            color: const Color(0xFFA27CF4),
            icon: LucideIcons.music,
            label: 'Audio Master',
            sublabel: clip?.durationLabel ?? '30s',
            isSelected: _activeTabIndex == 2,
            isActive: _volumeLevel > 0,
            onTap: () => setState(() {
              _activeTabIndex = 2;
              _showToolPanel = true;
            }),
            trailing: InkWell(
              onTap: () => setState(() => _volumeLevel = _volumeLevel > 0 ? 0.0 : 1.0),
              borderRadius: BorderRadius.circular(4),
              child: Padding(
                padding: const EdgeInsets.all(4),
                child: Icon(
                  _volumeLevel > 0 ? LucideIcons.volume2 : LucideIcons.volumeX,
                  size: 14,
                  color: Colors.white,
                ),
              ),
            ),
          ),
          const SizedBox(height: 6),

          // 4. Trek Teks (Hook Headline): Hijau #22B866 - Klik untuk buka Tab 1 Typography
          _TrackBlock(
            color: const Color(0xFF22B866),
            icon: LucideIcons.type,
            label: _headlineController.text.isNotEmpty ? _headlineController.text : 'Hook Headline',
            sublabel: _showHeadline ? 'Aktif' : 'Disembunyikan',
            isSelected: _activeTabIndex == 1,
            isActive: _showHeadline,
            onTap: () => setState(() {
              _activeTabIndex = 1;
              _showToolPanel = true;
            }),
            trailing: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                InkWell(
                  onTap: () => setState(() => _showHeadline = !_showHeadline),
                  borderRadius: BorderRadius.circular(4),
                  child: Padding(
                    padding: const EdgeInsets.all(4),
                    child: Icon(
                      _showHeadline ? LucideIcons.eye : LucideIcons.eyeOff,
                      size: 14,
                      color: Colors.white,
                    ),
                  ),
                ),
                if (_headlineController.text.isNotEmpty) ...[
                  const SizedBox(width: 4),
                  InkWell(
                    onTap: () => setState(() => _headlineController.clear()),
                    borderRadius: BorderRadius.circular(4),
                    child: const Padding(
                      padding: EdgeInsets.all(4),
                      child: Icon(LucideIcons.trash2, size: 14, color: Colors.white70),
                    ),
                  ),
                ],
              ],
            ),
          ),
          const SizedBox(height: 6),

          // 5. Trek Efek: Pink #F2456C - Klik untuk buka Tab 4 Filter
          _TrackBlock(
            color: const Color(0xFFF2456C),
            icon: LucideIcons.sparkles,
            label: 'Filter: $_selectedFilter',
            sublabel: '${(_filterIntensity * 100).toInt()}%',
            isSelected: _activeTabIndex == 4,
            isActive: _selectedFilter != 'Normal',
            onTap: () => setState(() {
              _activeTabIndex = 4;
              _showToolPanel = true;
            }),
            trailing: _selectedFilter != 'Normal'
                ? InkWell(
                    onTap: () => setState(() => _selectedFilter = 'Normal'),
                    borderRadius: BorderRadius.circular(4),
                    child: const Padding(
                      padding: EdgeInsets.all(4),
                      child: Icon(LucideIcons.x, size: 14, color: Colors.white),
                    ),
                  )
                : null,
          ),
          const SizedBox(height: 6),

          // 6. Trek Captions: Biru #169DDF - Klik untuk buka Tab 5 Captions
          _TrackBlock(
            color: const Color(0xFF169DDF),
            icon: LucideIcons.subtitles,
            label: 'Captions: ${_presetDisplayName(_captionPreset)}',
            sublabel: _showCaptions ? '${(_captionPositionY * 100).toInt()}% Y' : 'Off',
            isSelected: _activeTabIndex == 5,
            isActive: _showCaptions,
            onTap: () => setState(() {
              _activeTabIndex = 5;
              _showToolPanel = true;
            }),
            trailing: InkWell(
              onTap: () => setState(() => _showCaptions = !_showCaptions),
              borderRadius: BorderRadius.circular(4),
              child: Padding(
                padding: const EdgeInsets.all(4),
                child: Icon(
                  _showCaptions ? LucideIcons.eye : LucideIcons.eyeOff,
                  size: 14,
                  color: Colors.white,
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _TrackBlock extends StatelessWidget {
  const _TrackBlock({
    required this.color,
    required this.icon,
    required this.label,
    this.sublabel,
    required this.isSelected,
    required this.onTap,
    this.trailing,
    this.isActive = true,
  });

  final Color color;
  final IconData icon;
  final String label;
  final String? sublabel;
  final bool isSelected;
  final VoidCallback onTap;
  final Widget? trailing;
  final bool isActive;

  @override
  Widget build(BuildContext context) {
    return InkWell(
      onTap: onTap,
      borderRadius: BorderRadius.circular(6),
      child: AnimatedContainer(
        duration: const Duration(milliseconds: 150),
        height: 38,
        padding: const EdgeInsets.symmetric(horizontal: 10),
        decoration: BoxDecoration(
          color: isActive ? color.withValues(alpha: 0.9) : color.withValues(alpha: 0.35),
          borderRadius: BorderRadius.circular(6),
          border: Border.all(
            color: isSelected ? Colors.white : Colors.transparent,
            width: isSelected ? 2.0 : 1.0,
          ),
          boxShadow: isSelected
              ? [
                  BoxShadow(
                    color: color.withValues(alpha: 0.5),
                    blurRadius: 6,
                    spreadRadius: 1,
                  ),
                ]
              : null,
        ),
        child: Row(
          children: [
            Icon(icon, size: 14, color: CfColors.onAccent),
            const SizedBox(width: 8),
            Expanded(
              child: Row(
                children: [
                  Flexible(
                    child: Text(
                      label,
                      style: const TextStyle(
                        color: CfColors.onAccent,
                        fontSize: 11,
                        fontWeight: FontWeight.w600,
                      ),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                    ),
                  ),
                  if (sublabel != null) ...[
                    const SizedBox(width: 6),
                    Text(
                      '($sublabel)',
                      style: TextStyle(
                        color: CfColors.onAccent.withValues(alpha: 0.75),
                        fontSize: 10,
                        fontFamily: 'GeistMono',
                      ),
                    ),
                  ],
                ],
              ),
            ),
            if (trailing != null) ...[
              const SizedBox(width: 6),
              trailing!,
            ],
          ],
        ),
      ),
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

    return Container(
      height: 60 + bottomInset,
      padding: EdgeInsets.only(bottom: bottomInset),
      decoration: const BoxDecoration(
        color: CfColors.surface,
        border: Border(top: BorderSide(color: CfColors.border)),
      ),
      child: Row(
        children: [
          Expanded(child: _TabItem(icon: LucideIcons.scissors, label: 'Cut', isSelected: activeTabIndex == 0, onTap: () => onTabSelected(0))),
          Expanded(child: _TabItem(icon: LucideIcons.type, label: 'Text', isSelected: activeTabIndex == 1, onTap: () => onTabSelected(1))),
          Expanded(child: _TabItem(icon: LucideIcons.music, label: 'Music', isSelected: activeTabIndex == 2, onTap: () => onTabSelected(2))),
          Expanded(child: _TabItem(icon: LucideIcons.smile, label: 'Sticker', isSelected: activeTabIndex == 3, onTap: () => onTabSelected(3))),
          Expanded(child: _TabItem(icon: LucideIcons.palette, label: 'Filter', isSelected: activeTabIndex == 4, onTap: () => onTabSelected(4))),
          Expanded(child: _TabItem(icon: LucideIcons.subtitles, label: 'Captions', isSelected: activeTabIndex == 5, onTap: () => onTabSelected(5))),
        ],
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
    return ListView(
      padding: const EdgeInsets.symmetric(vertical: CfSpace.s3),
      children: [
        _TabItem(icon: LucideIcons.scissors, label: 'Cut', isSelected: activeTabIndex == 0, onTap: () => onTabSelected(0)),
        _TabItem(icon: LucideIcons.type, label: 'Text', isSelected: activeTabIndex == 1, onTap: () => onTabSelected(1)),
        _TabItem(icon: LucideIcons.music, label: 'Music', isSelected: activeTabIndex == 2, onTap: () => onTabSelected(2)),
        _TabItem(icon: LucideIcons.smile, label: 'Sticker', isSelected: activeTabIndex == 3, onTap: () => onTabSelected(3)),
        _TabItem(icon: LucideIcons.palette, label: 'Filter', isSelected: activeTabIndex == 4, onTap: () => onTabSelected(4)),
        _TabItem(icon: LucideIcons.subtitles, label: 'Captions', isSelected: activeTabIndex == 5, onTap: () => onTabSelected(5)),
      ],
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
    final color = isSelected ? CfColors.brand : CfColors.textSecondary;

    return InkWell(
      onTap: onTap,
      borderRadius: BorderRadius.circular(8),
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 4),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(icon, size: 18, color: color),
            const SizedBox(height: 2),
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
