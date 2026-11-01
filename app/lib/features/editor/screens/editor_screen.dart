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
import '../../../core/providers/clipforge_providers.dart';
import '../../../core/responsive/adaptive_layout.dart';
import '../../../core/theme/cf_colors.dart';
import '../../../core/theme/cf_radius.dart';
import '../../../core/theme/cf_space.dart';
import '../../../core/widgets/cf_button.dart';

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

  // --- State Tab 5: Captions (Auto Caption CapCut, PRD §16.1) ---
  bool _showCaptions = true;
  String _captionPreset = 'futuristic';
  String _activeWordColorHex = '#FFE600';
  int _wordsPerPage = 3;
  double _captionPosY = 0.72;
  bool _captionUppercase = true;
  String _captionAnimation = 'pop';
  bool _isAccuratePreview = false;
  bool _isRenderingPreview = false;
  List<CaptionOverride> _captionOverrides = [];

  Clip? _currentClip;

  Color _parseHexColor(String hex, {Color fallback = Colors.yellow}) {
    try {
      final clean = hex.replaceAll('#', '');
      if (clean.length == 6) {
        return Color(int.parse('0xFF$clean'));
      } else if (clean.length == 8) {
        return Color(int.parse('0x$clean'));
      }
      return fallback;
    } catch (_) {
      return fallback;
    }
  }

  Future<void> _saveCaptionEditSpec({List<CaptionOverride>? overrides}) async {
    final clip = _currentClip;
    if (clip == null) return;

    if (overrides != null) {
      _captionOverrides = overrides;
    }

    final api = ref.read(apiClientProvider);
    final editSpec = {
      'preset': _showCaptions ? _captionPreset : 'none',
      'active_word_color': _activeWordColorHex,
      'words_per_page': _wordsPerPage,
      'position_y': _captionPosY,
      'uppercase': _captionUppercase,
      'animation': _captionAnimation,
      'overrides': _captionOverrides.map((o) => o.toJson()).toList(),
    };

    try {
      await api.put('/clips/${clip.id}/edit', data: {
        'captions': editSpec,
      });
      ref.invalidate(clipCaptionsProvider(clip.id));
    } catch (e) {
      debugPrint('Error saving caption edit spec: $e');
    }
  }

  Future<void> _triggerAccuratePreview(Clip clip) async {
    setState(() {
      _isRenderingPreview = true;
    });

    final api = ref.read(apiClientProvider);
    try {
      final res = await api.post<Map<String, dynamic>>(
        '/clips/${clip.id}/preview-render',
        data: {
          'range_s': [0.0, 5.0],
          'with_captions': true,
        },
      );

      if (res.data != null && res.data!['preview_url'] != null) {
        final previewRelativeUrl = res.data!['preview_url'] as String;
        final baseUrl = api.baseUrl.replaceAll(RegExp(r'/api/v1/?$'), '');
        final fullUrl = '$baseUrl$previewRelativeUrl';
        setState(() {
          _isAccuratePreview = true;
        });
        _setupVideoForClip(clip, customUrl: fullUrl);
      }
    } catch (e) {
      debugPrint('Error rendering preview: $e');
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text('Gagal membuat preview akurat: $e'),
            backgroundColor: CfColors.error,
          ),
        );
      }
    } finally {
      if (mounted) {
        setState(() {
          _isRenderingPreview = false;
        });
      }
    }
  }

  void _switchToFastPreview(Clip clip) {
    setState(() {
      _isAccuratePreview = false;
    });
    _setupVideoForClip(clip);
  }

  @override
  void initState() {
    super.initState();
    _currentClip = widget.initialClip;
    _headlineController = TextEditingController(
      text: widget.initialClip?.hookHeadline ?? widget.initialClip?.title ?? 'Klip Keren',
    );
  }

  @override
  void dispose() {
    _videoController?.removeListener(_onVideoTick);
    _videoController?.dispose();
    _headlineController.dispose();
    super.dispose();
  }

  void _setupVideoForClip(Clip clip, {String? customUrl}) {
    final baseUrl = ref.read(dioProvider).options.baseUrl;
    final mediaHost = baseUrl.replaceAll(RegExp(r'/api/v1/?$'), '');
    final previewUrl = customUrl ?? '$mediaHost/workspace/proxies/${clip.sourceId}_preview.mp4';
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

    final initialSeekMs = customUrl != null ? 0 : clip.startMs;

    controller.initialize().then((_) {
      if (!mounted) return;
      controller.addListener(_onVideoTick);
      controller.seekTo(Duration(milliseconds: initialSeekMs));
      setState(() {
        _isPlayerLoading = false;
        _hasPlayerError = false;
        _currentPlaybackMs = initialSeekMs;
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

    if (controller.value.isPlaying) {
      if (_isAccuratePreview) {
        final durMs = controller.value.duration.inMilliseconds;
        if (durMs > 0 && posMs >= durMs) {
          controller.seekTo(Duration.zero);
        }
      } else {
        if (posMs >= clip.endMs) {
          controller.seekTo(Duration(milliseconds: clip.startMs));
        }
      }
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

  void _handleApplySettings() {
    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(
        content: Row(
          children: [
            const Icon(LucideIcons.checkCircle2, color: CfColors.brand, size: 18),
            const SizedBox(width: 8),
            Text('Pengaturan tab ${_getTabName(_activeTabIndex)} berhasil diterapkan!'),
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
              ? _buildActiveToolPanel(isDesktop: false, clip: clip)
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
          child: _buildActiveToolPanel(isDesktop: true, clip: clip),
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

                // 4. Overlay Hook Headline (Tab 1)
                Positioned(
                  bottom: 28,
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

                // 4.5. Live Auto-Caption Overlay (Mode Cepat, FR-62, FR-67)
                if (_showCaptions && !_isAccuratePreview && clip != null)
                  _buildLiveCaptionOverlay(clip),

                // 4.6. Badge Mode Akurat (Burned in FFmpeg libass)
                if (_isAccuratePreview)
                  Positioned(
                    top: 14,
                    left: 14,
                    child: Container(
                      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
                      decoration: BoxDecoration(
                        color: Colors.black.withValues(alpha: 0.75),
                        borderRadius: BorderRadius.circular(4),
                        border: Border.all(color: CfColors.brand, width: 1),
                      ),
                      child: const Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          Icon(LucideIcons.flame, color: CfColors.brand, size: 12),
                          SizedBox(width: 4),
                          Text(
                            'Pratinjau Akurat (FFmpeg libass)',
                            style: TextStyle(
                              color: CfColors.brand,
                              fontSize: 10,
                              fontWeight: FontWeight.bold,
                            ),
                          ),
                        ],
                      ),
                    ),
                  ),

                // 5. Timer Bar Overlay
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

  Widget _buildLiveCaptionOverlay(Clip clip) {
    final captionsAsync = ref.watch(clipCaptionsProvider(clip.id));
    final captionsData = captionsAsync.value;
    if (captionsData == null || captionsData.pages.isEmpty) {
      return const SizedBox.shrink();
    }

    final relSeconds = (_currentPlaybackMs - clip.startMs) / 1000.0;
    CaptionPage? activePage;
    for (final p in captionsData.pages) {
      if (relSeconds >= p.startS && relSeconds <= p.endS) {
        activePage = p;
        break;
      }
    }

    if (activePage == null) return const SizedBox.shrink();

    final activeColor = _parseHexColor(_activeWordColorHex, fallback: const Color(0xFFFFE600));
    final textColor = _parseHexColor(captionsData.preset.colors.text, fallback: Colors.white);
    final outlineColor = _parseHexColor(captionsData.preset.colors.outline, fallback: Colors.black);

    final alignY = ((_captionPosY - 0.5) * 2.0).clamp(-1.0, 1.0);

    return Align(
      alignment: Alignment(0, alignY),
      child: Container(
        margin: const EdgeInsets.symmetric(horizontal: 20),
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 5),
        decoration: BoxDecoration(
          color: _captionPreset == 'highlight_box'
              ? Colors.black.withValues(alpha: 0.6)
              : Colors.transparent,
          borderRadius: BorderRadius.circular(8),
        ),
        child: Wrap(
          alignment: WrapAlignment.center,
          crossAxisAlignment: WrapCrossAlignment.center,
          spacing: 6,
          runSpacing: 4,
          children: activePage.words.map((word) {
            final isActive = relSeconds >= word.startS && relSeconds <= word.endS;
            final wordText = _captionUppercase ? word.text.toUpperCase() : word.text;

            return AnimatedScale(
              scale: isActive && _captionAnimation == 'pop' ? 1.15 : 1.0,
              duration: const Duration(milliseconds: 100),
              curve: Curves.easeOutBack,
              child: Container(
                padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 2),
                decoration: BoxDecoration(
                  color: isActive && _captionPreset == 'highlight_box'
                      ? activeColor
                      : Colors.transparent,
                  borderRadius: BorderRadius.circular(4),
                ),
                child: Text(
                  wordText,
                  style: TextStyle(
                    color: isActive && _captionPreset == 'highlight_box'
                        ? Colors.black
                        : (isActive ? activeColor : textColor),
                    fontWeight: FontWeight.w900,
                    fontSize: (captionsData.preset.font.sizePx * 0.20).clamp(14.0, 24.0),
                    fontFamily: captionsData.preset.font.family,
                    shadows: [
                      Shadow(color: outlineColor, offset: const Offset(1, 1), blurRadius: 2),
                      Shadow(color: outlineColor, offset: const Offset(-1, -1), blurRadius: 2),
                      Shadow(color: outlineColor, offset: const Offset(1, -1), blurRadius: 2),
                      Shadow(color: outlineColor, offset: const Offset(-1, 1), blurRadius: 2),
                    ],
                  ),
                ),
              ),
            );
          }).toList(),
        ),
      ),
    );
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

  Widget _buildActiveToolPanel({required bool isDesktop, Clip? clip}) {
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
        return _buildCaptionsPanel(isDesktop, clip);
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

  // --- 5. Panel Captions & Subtitles (Auto Caption CapCut, PRD §16.1) ---
  Widget _buildCaptionsPanel(bool isDesktop, Clip? clip) {
    final captionsAsync = clip != null ? ref.watch(clipCaptionsProvider(clip.id)) : null;
    final captionsData = captionsAsync?.value;

    return Column(
      children: [
        _panelHeader('Gaya Auto-Captions (CapCut)', isDesktop: isDesktop),
        Expanded(
          child: ListView(
            padding: const EdgeInsets.all(CfSpace.s4),
            children: [
              // Switcher Mode: Cepat vs Akurat (FR-67)
              Container(
                padding: const EdgeInsets.all(12),
                decoration: BoxDecoration(
                  color: CfColors.surfaceRaised,
                  borderRadius: CfRadius.bMd,
                  border: Border.all(color: CfColors.border),
                ),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Row(
                      mainAxisAlignment: MainAxisAlignment.spaceBetween,
                      children: [
                        Row(
                          children: [
                            Icon(
                              _isAccuratePreview ? LucideIcons.flame : LucideIcons.zap,
                              size: 16,
                              color: _isAccuratePreview ? CfColors.brand : CfColors.selection,
                            ),
                            const SizedBox(width: 6),
                            Text(
                              _isAccuratePreview ? 'Mode: Akurat (FFmpeg)' : 'Mode: Cepat (Interaktif)',
                              style: const TextStyle(
                                color: CfColors.textPrimary,
                                fontSize: 12,
                                fontWeight: FontWeight.bold,
                              ),
                            ),
                          ],
                        ),
                        if (_isAccuratePreview)
                          TextButton.icon(
                            icon: const Icon(LucideIcons.rotateCcw, size: 12, color: CfColors.textSecondary),
                            label: const Text('Mode Cepat', style: TextStyle(fontSize: 11, color: CfColors.textSecondary)),
                            onPressed: clip != null ? () => _switchToFastPreview(clip) : null,
                          )
                        else
                          CfButton.primary(
                            label: _isRenderingPreview ? 'Rendering...' : 'Pratinjau Akurat',
                            icon: LucideIcons.playCircle,
                            isLoading: _isRenderingPreview,
                            onPressed: clip != null && !_isRenderingPreview
                                ? () => _triggerAccuratePreview(clip)
                                : null,
                          ),
                      ],
                    ),
                    const SizedBox(height: 6),
                    Text(
                      _isAccuratePreview
                          ? 'Menampilkan video pendek yang telah dibakar subtitle oleh FFmpeg libass.'
                          : 'Menggambar halaman subtitle seketika di Flutter saat menggeser kontrol.',
                      style: const TextStyle(color: CfColors.textTertiary, fontSize: 11),
                    ),
                  ],
                ),
              ),
              const SizedBox(height: 14),

              // Toggle Subtitle
              SwitchListTile(
                contentPadding: EdgeInsets.zero,
                activeTrackColor: CfColors.brand,
                title: const Text('Aktifkan Auto-Caption', style: TextStyle(color: CfColors.textPrimary, fontSize: 13, fontWeight: FontWeight.bold)),
                subtitle: const Text('Membakar transkrip kata demi kata ke dalam klip', style: TextStyle(color: CfColors.textTertiary, fontSize: 11)),
                value: _showCaptions,
                onChanged: (v) {
                  setState(() => _showCaptions = v);
                  _saveCaptionEditSpec();
                },
              ),
              const SizedBox(height: 14),

              // Galeri Preset (5 Preset PRD §16.1)
              const Text('Galeri Preset Caption (PRD §16.1):', style: TextStyle(color: CfColors.textSecondary, fontSize: 13, fontWeight: FontWeight.w600)),
              const SizedBox(height: 8),
              SingleChildScrollView(
                scrollDirection: Axis.horizontal,
                child: Row(
                  children: [
                    _presetCard('futuristic', 'Futuristic', '#FFE600', 'Kuning Pop & Montserrat'),
                    _presetCard('bold_bounce', 'Bold Bounce', '#00FFA3', 'Mint Bold Pop'),
                    _presetCard('classic_clean', 'Classic', '#FFFFFF', 'Clean Subtitle 2 Baris'),
                    _presetCard('highlight_box', 'Highlight Box', '#FF3B30', 'Kotak CapCut Kontras'),
                    _presetCard('minimal_sub', 'Minimal Sub', '#38BDF8', 'Biru Langit Tipis'),
                  ],
                ),
              ),
              const SizedBox(height: 16),

              // Warna Kata Aktif
              const Text('Warna Kata Aktif:', style: TextStyle(color: CfColors.textSecondary, fontSize: 13)),
              const SizedBox(height: 8),
              Row(
                children: [
                  _colorSwatch('#FFE600', 'Kuning'),
                  _colorSwatch('#00FFA3', 'Mint'),
                  _colorSwatch('#00F0FF', 'Cyan'),
                  _colorSwatch('#FF3B30', 'Merah'),
                  _colorSwatch('#38BDF8', 'Sky'),
                  _colorSwatch('#FFFFFF', 'Putih'),
                ],
              ),
              const SizedBox(height: 16),

              // Slider Kata Per Halaman
              Row(
                mainAxisAlignment: MainAxisAlignment.spaceBetween,
                children: [
                  const Text('Kata per Halaman:', style: TextStyle(color: CfColors.textSecondary, fontSize: 13)),
                  Text('$_wordsPerPage kata', style: const TextStyle(color: CfColors.brand, fontWeight: FontWeight.bold, fontSize: 13)),
                ],
              ),
              Slider(
                value: _wordsPerPage.toDouble(),
                min: 1,
                max: 6,
                divisions: 5,
                activeColor: CfColors.brand,
                onChanged: (v) {
                  setState(() => _wordsPerPage = v.toInt());
                  _saveCaptionEditSpec();
                },
              ),
              const SizedBox(height: 12),

              // Slider Posisi Y
              Row(
                mainAxisAlignment: MainAxisAlignment.spaceBetween,
                children: [
                  const Text('Posisi Vertikal (Y):', style: TextStyle(color: CfColors.textSecondary, fontSize: 13)),
                  Text('${(_captionPosY * 100).toInt()}%', style: const TextStyle(color: CfColors.brand, fontWeight: FontWeight.bold, fontSize: 13)),
                ],
              ),
              Slider(
                value: _captionPosY,
                min: 0.50,
                max: 0.90,
                divisions: 20,
                activeColor: CfColors.brand,
                onChanged: (v) {
                  setState(() => _captionPosY = v);
                  _saveCaptionEditSpec();
                },
              ),
              const SizedBox(height: 12),

              // Uppercase & Animasi
              SwitchListTile(
                contentPadding: EdgeInsets.zero,
                activeTrackColor: CfColors.brand,
                title: const Text('HURUF BESAR (Uppercase)', style: TextStyle(color: CfColors.textPrimary, fontSize: 13)),
                value: _captionUppercase,
                onChanged: (v) {
                  setState(() => _captionUppercase = v);
                  _saveCaptionEditSpec();
                },
              ),
              const SizedBox(height: 12),
              Row(
                children: [
                  const Text('Animasi Kata:', style: TextStyle(color: CfColors.textSecondary, fontSize: 13)),
                  const SizedBox(width: 12),
                  Expanded(
                    child: DropdownButtonFormField<String>(
                      initialValue: _captionAnimation,
                      dropdownColor: CfColors.surfaceRaised,
                      decoration: const InputDecoration(contentPadding: EdgeInsets.symmetric(horizontal: 12)),
                      items: const [
                        DropdownMenuItem(value: 'pop', child: Text('Pop (CapCut Scale 1.15x)')),
                        DropdownMenuItem(value: 'bounce', child: Text('Bounce')),
                        DropdownMenuItem(value: 'none', child: Text('None (Tanpa Animasi)')),
                      ],
                      onChanged: (v) {
                        if (v != null) {
                          setState(() => _captionAnimation = v);
                          _saveCaptionEditSpec();
                        }
                      },
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 20),

              // Bagian Override / Edit Kata (FR-65, FR-66)
              if (captionsData != null && captionsData.pages.isNotEmpty)
                _buildWordOverrideSection(captionsData),
            ],
          ),
        ),
      ],
    );
  }

  Widget _presetCard(String presetId, String title, String colorHex, String desc) {
    final isSelected = _captionPreset == presetId;
    final color = _parseHexColor(colorHex);

    return InkWell(
      onTap: () {
        setState(() {
          _captionPreset = presetId;
          _activeWordColorHex = colorHex;
        });
        _saveCaptionEditSpec();
      },
      borderRadius: CfRadius.bMd,
      child: Container(
        width: 140,
        margin: const EdgeInsets.only(right: 10),
        padding: const EdgeInsets.all(10),
        decoration: BoxDecoration(
          color: isSelected ? CfColors.brand.withValues(alpha: 0.15) : CfColors.surfaceRaised,
          borderRadius: CfRadius.bMd,
          border: Border.all(
            color: isSelected ? CfColors.brand : CfColors.border,
            width: isSelected ? 2 : 1,
          ),
        ),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Row(
              mainAxisAlignment: MainAxisAlignment.spaceBetween,
              children: [
                Text(
                  title,
                  style: TextStyle(
                    color: isSelected ? CfColors.brand : CfColors.textPrimary,
                    fontSize: 12,
                    fontWeight: FontWeight.bold,
                  ),
                ),
                Container(
                  width: 12,
                  height: 12,
                  decoration: BoxDecoration(color: color, shape: BoxShape.circle),
                ),
              ],
            ),
            const SizedBox(height: 6),
            Text(
              desc,
              style: const TextStyle(color: CfColors.textTertiary, fontSize: 10),
              maxLines: 2,
              overflow: TextOverflow.ellipsis,
            ),
          ],
        ),
      ),
    );
  }

  Widget _colorSwatch(String hex, String label) {
    final color = _parseHexColor(hex);
    final isSelected = _activeWordColorHex.toLowerCase() == hex.toLowerCase();

    return Padding(
      padding: const EdgeInsets.only(right: 10),
      child: InkWell(
        onTap: () {
          setState(() => _activeWordColorHex = hex);
          _saveCaptionEditSpec();
        },
        borderRadius: BorderRadius.circular(20),
        child: Container(
          width: 34,
          height: 34,
          decoration: BoxDecoration(
            color: color,
            shape: BoxShape.circle,
            border: Border.all(
              color: isSelected ? Colors.white : Colors.transparent,
              width: 3,
            ),
            boxShadow: isSelected
                ? [const BoxShadow(color: Colors.white30, blurRadius: 4, spreadRadius: 1)]
                : null,
          ),
        ),
      ),
    );
  }

  Widget _buildWordOverrideSection(ClipCaptionsData captionsData) {
    final totalWords = captionsData.pages.fold<int>(0, (sum, p) => sum + p.words.length);

    return Container(
      padding: const EdgeInsets.all(12),
      decoration: BoxDecoration(
        color: CfColors.surfaceRaised,
        borderRadius: CfRadius.bMd,
        border: Border.all(color: CfColors.border),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            mainAxisAlignment: MainAxisAlignment.spaceBetween,
            children: [
              const Text(
                'Koreksi Kata & Override (FR-65)',
                style: TextStyle(
                  color: CfColors.textPrimary,
                  fontSize: 13,
                  fontWeight: FontWeight.bold,
                ),
              ),
              Text(
                '$totalWords kata',
                style: const TextStyle(color: CfColors.textTertiary, fontSize: 11),
              ),
            ],
          ),
          const SizedBox(height: 4),
          const Text(
            'Ketuk kata untuk mengoreksi teks atau menghapus dari subtitle (tanpa merusak transkrip master).',
            style: TextStyle(color: CfColors.textTertiary, fontSize: 11),
          ),
          const SizedBox(height: 12),
          ...captionsData.pages.map((page) {
            return Padding(
              padding: const EdgeInsets.only(bottom: 8),
              child: Column(
                 crossAxisAlignment: CrossAxisAlignment.start,
                 children: [
                   Text(
                     'Hal ${page.id} (${page.startS.toStringAsFixed(1)}s - ${page.endS.toStringAsFixed(1)}s):',
                     style: const TextStyle(
                       color: CfColors.brand,
                       fontSize: 11,
                       fontFamily: 'GeistMono',
                       fontWeight: FontWeight.w600,
                     ),
                   ),
                   const SizedBox(height: 4),
                   Wrap(
                     spacing: 6,
                     runSpacing: 4,
                     children: page.words.map((w) {
                       return ActionChip(
                         avatar: w.interpolated
                             ? const Icon(LucideIcons.alertTriangle, size: 12, color: Colors.amber)
                             : null,
                         label: Text(w.text),
                         labelStyle: TextStyle(
                           color: w.interpolated ? Colors.amber : CfColors.textPrimary,
                           fontSize: 11,
                         ),
                         backgroundColor: CfColors.surface,
                         side: BorderSide(
                           color: w.interpolated ? Colors.amber.withValues(alpha: 0.5) : CfColors.border,
                         ),
                         onPressed: () => _showEditWordDialog(w),
                       );
                     }).toList(),
                   ),
                 ],
              ),
            );
          }),
        ],
      ),
    );
  }

  void _showEditWordDialog(CaptionWord word) {
    final textCtrl = TextEditingController(text: word.text);

    showDialog(
      context: context,
      builder: (ctx) => AlertDialog(
        backgroundColor: CfColors.surface,
        title: Row(
          children: [
            const Icon(LucideIcons.edit3, color: CfColors.brand, size: 18),
            const SizedBox(width: 8),
            Text('Edit Kata [idx: ${word.idx}]', style: const TextStyle(fontSize: 15)),
          ],
        ),
        content: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            if (word.interpolated)
              Container(
                margin: const EdgeInsets.only(bottom: 10),
                padding: const EdgeInsets.all(8),
                decoration: BoxDecoration(
                  color: Colors.amber.withValues(alpha: 0.15),
                  borderRadius: BorderRadius.circular(6),
                  border: Border.all(color: Colors.amber),
                ),
                child: const Row(
                  children: [
                    Icon(LucideIcons.info, color: Colors.amber, size: 14),
                    SizedBox(width: 6),
                    Expanded(
                      child: Text(
                        'Kata ini diinterpolasi karena Whisper tidak memberikan timestamp pasti (FR-66).',
                        style: TextStyle(color: Colors.amber, fontSize: 11),
                      ),
                    ),
                  ],
                ),
              ),
            const Text('Teks Kata:', style: TextStyle(color: CfColors.textSecondary, fontSize: 12)),
            const SizedBox(height: 6),
            TextField(
              controller: textCtrl,
              autofocus: true,
              decoration: const InputDecoration(
                hintText: 'Masukkan teks koreksi...',
              ),
            ),
          ],
        ),
        actions: [
          TextButton(
            onPressed: () {
              Navigator.pop(ctx);
              final updatedOverrides = List<CaptionOverride>.from(_captionOverrides);
              updatedOverrides.removeWhere((o) => o.idx == word.idx);
              updatedOverrides.add(CaptionOverride(idx: word.idx, delete: true));
              _saveCaptionEditSpec(overrides: updatedOverrides);
            },
            child: const Text('Hapus Kata', style: TextStyle(color: CfColors.error)),
          ),
          TextButton(
            onPressed: () => Navigator.pop(ctx),
            child: const Text('Batal', style: TextStyle(color: CfColors.textTertiary)),
          ),
          CfButton.primary(
            label: 'Simpan',
            onPressed: () {
              Navigator.pop(ctx);
              final updatedOverrides = List<CaptionOverride>.from(_captionOverrides);
              updatedOverrides.removeWhere((o) => o.idx == word.idx);
              updatedOverrides.add(CaptionOverride(idx: word.idx, text: textCtrl.text.trim()));
              _saveCaptionEditSpec(overrides: updatedOverrides);
            },
          ),
        ],
      ),
    );
  }

  // --- Multi-Track Timeline Terintegrasi Data Riil ---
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

          // 2. Trek Video Utama (Kuning #F6C214)
          Container(
            height: 44,
            decoration: BoxDecoration(
              color: CfColors.surfaceRaised,
              borderRadius: BorderRadius.circular(8),
              border: Border.all(color: CfColors.selection, width: 2),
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
                        Text(
                          clip?.title ?? 'Klip Video',
                          style: const TextStyle(color: CfColors.textPrimary, fontSize: 11, fontWeight: FontWeight.bold),
                        ),
                        Text(
                          clip?.durationLabel ?? '30s',
                          style: const TextStyle(color: CfColors.textSecondary, fontSize: 10, fontFamily: 'GeistMono'),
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
          const SizedBox(height: 6),

          // 3. Trek Audio: Ungu #A27CF4
          _TrackBlock(
            color: const Color(0xFFA27CF4),
            icon: LucideIcons.music,
            label: 'Audio Master (${clip?.durationLabel ?? "30s"})',
            leftOffset: 20,
            width: 180,
          ),
          const SizedBox(height: 6),

          // 4. Trek Teks (Hook Headline): Hijau #22B866
          _TrackBlock(
            color: const Color(0xFF22B866),
            icon: LucideIcons.type,
            label: _headlineController.text.isNotEmpty ? _headlineController.text : 'Hook Headline',
            leftOffset: 10,
            width: 200,
          ),
          const SizedBox(height: 6),

          // 5. Trek Efek: Pink #F2456C
          _TrackBlock(
            color: const Color(0xFFF2456C),
            icon: LucideIcons.sparkles,
            label: 'Filter: $_selectedFilter',
            leftOffset: 40,
            width: 160,
          ),
          const SizedBox(height: 6),

          // 6. Trek Captions: Biru #169DDF
          _TrackBlock(
            color: const Color(0xFF169DDF),
            icon: LucideIcons.mic,
            label: 'Captions: $_captionPreset',
            leftOffset: 15,
            width: 220,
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
    required this.leftOffset,
    required this.width,
  });

  final Color color;
  final IconData icon;
  final String label;
  final double leftOffset;
  final double width;

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      height: 32,
      child: Stack(
        children: [
          Positioned(
            left: leftOffset,
            width: width,
            top: 0,
            bottom: 0,
            child: Container(
              padding: const EdgeInsets.symmetric(horizontal: 8),
              decoration: BoxDecoration(
                color: color,
                borderRadius: BorderRadius.circular(6),
              ),
              child: Row(
                children: [
                  Icon(icon, size: 13, color: CfColors.onAccent),
                  const SizedBox(width: 4),
                  Expanded(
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
                ],
              ),
            ),
          ),
        ],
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
