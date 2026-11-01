// Layar Review ClipForge — layar utama untuk keputusan klip dalam 30 detik.
// Lihat DESIGN.md §5.2 dan PRD Bagian 12.

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:lucide_icons/lucide_icons.dart';
import 'package:video_player/video_player.dart';
import '../../../core/models/clip.dart';
import '../../../core/models/source.dart';
import '../../../core/network/api_client.dart';
import '../../../core/providers/clipforge_providers.dart';
import '../../../core/responsive/adaptive_layout.dart';
import '../../../core/theme/cf_colors.dart';
import '../../../core/theme/cf_radius.dart';
import '../../../core/theme/cf_space.dart';
import '../../../core/theme/cf_track_colors.dart';
import '../../../core/widgets/cf_button.dart';
import '../../../core/widgets/clip_card.dart';
import '../../../core/widgets/score_bar.dart';
import '../../../core/widgets/score_bar_group.dart';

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
  bool _isPlayerLoading = false;
  bool _hasPlayerError = false;
  int _currentPlaybackMs = 0;

  @override
  void dispose() {
    _videoController?.dispose();
    super.dispose();
  }

  Future<void> _setupVideoForClip(Clip clip, {bool forceReload = false}) async {
    if (!forceReload && _loadedClipId == clip.id && _videoController != null) {
      return;
    }
    _loadedClipId = clip.id;

    if (!mounted) return;
    setState(() {
      _isPlayerLoading = true;
      _hasPlayerError = false;
    });

    try {
      // Jika source_id sama dan controller sudah terinisialisasi, cukup seek ke startMs
      if (!forceReload &&
          _videoController != null &&
          _loadedSourceId == clip.sourceId &&
          _videoController!.value.isInitialized) {
        await _videoController!.pause();
        await _videoController!.seekTo(Duration(milliseconds: clip.startMs));
        if (mounted) {
          setState(() {
            _isPlaying = false;
            _isPlayerLoading = false;
            _currentPlaybackMs = clip.startMs;
          });
        }
        return;
      }

      // Dispose controller lama jika berganti sumber video
      final oldController = _videoController;
      _videoController = null;
      await oldController?.dispose();

      _loadedSourceId = clip.sourceId;
      final baseUrl = ref.read(dioProvider).options.baseUrl;
      final mediaHost = baseUrl.replaceAll(RegExp(r'/api/v1/?$'), '');
      final videoUrl = '$mediaHost/workspace/proxies/${clip.sourceId}_preview.mp4';

      final newController = VideoPlayerController.networkUrl(
        Uri.parse(videoUrl),
      );

      await newController.initialize();
      await newController.seekTo(Duration(milliseconds: clip.startMs));
      await newController.setLooping(false);

      newController.addListener(() {
        if (!mounted || _videoController != newController) return;
        final pos = newController.value.position;
        final start = Duration(milliseconds: clip.startMs);
        final end = Duration(milliseconds: clip.endMs);

        // Ulang otomatis (looping) hanya di dalam rentang klip [startMs .. endMs]
        if (pos >= end) {
          newController.seekTo(start);
        }

        if (newController.value.isPlaying != _isPlaying) {
          setState(() {
            _isPlaying = newController.value.isPlaying;
          });
        }

        if ((pos.inMilliseconds - _currentPlaybackMs).abs() > 250) {
          setState(() {
            _currentPlaybackMs = pos.inMilliseconds;
          });
        }
      });

      if (mounted) {
        setState(() {
          _videoController = newController;
          _isPlayerLoading = false;
          _hasPlayerError = false;
          _isPlaying = false;
          _currentPlaybackMs = clip.startMs;
        });
      }
    } catch (e) {
      debugPrint('Error loading clip video preview: $e');
      if (mounted) {
        setState(() {
          _isPlayerLoading = false;
          _hasPlayerError = true;
          _isPlaying = false;
        });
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
      final start = Duration(milliseconds: clip.startMs);
      final end = Duration(milliseconds: clip.endMs);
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

  void _handleApprove(Clip currentClip, int totalClips) {
    ref.read(apiClientProvider).post<dynamic>('/clips/${currentClip.id}/approve').then((_) {}, onError: (_) {});

    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(
        backgroundColor: CfColors.surfaceRaised,
        content: Text(
          'Klip disetujui: ${currentClip.title ?? currentClip.hookHeadline ?? ""}',
          style: const TextStyle(color: CfColors.textPrimary),
        ),
        action: SnackBarAction(
          label: 'Urungkan',
          textColor: CfColors.brand,
          onPressed: () {},
        ),
        duration: const Duration(seconds: 4),
      ),
    );
    if (_currentIndex < totalClips - 1) {
      setState(() => _currentIndex++);
    }
  }

  void _handleReject(Clip currentClip, int totalClips) {
    ref.read(apiClientProvider).post<dynamic>('/clips/${currentClip.id}/reject').then((_) {}, onError: (_) {});

    ScaffoldMessenger.of(context).showSnackBar(
      const SnackBar(
        backgroundColor: CfColors.surfaceRaised,
        content: Text(
          'Klip ditolak',
          style: TextStyle(color: CfColors.textSecondary),
        ),
        duration: Duration(seconds: 4),
      ),
    );
    if (_currentIndex < totalClips - 1) {
      setState(() => _currentIndex++);
    }
  }

  @override
  Widget build(BuildContext context) {
    final activeId = ref.watch(activeSourceIdProvider);
    final clipsAsync = ref.watch(clipsProvider(activeId));
    final sourcesAsync = ref.watch(sourcesProvider);
    final sources = sourcesAsync.value ?? [];

    return clipsAsync.when(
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
          icon: const Icon(LucideIcons.chevronLeft, color: CfColors.textPrimary),
          tooltip: 'Kembali',
          onPressed: () => context.go('/'),
        ),
        title: const Text(
          'Layar Review',
          style: TextStyle(color: CfColors.textPrimary, fontSize: 16, fontWeight: FontWeight.w600),
        ),
      ),
      body: Center(
        child: Padding(
          padding: const EdgeInsets.all(CfSpace.s6),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              const Icon(LucideIcons.wifiOff, size: 48, color: CfColors.warning),
              const SizedBox(height: CfSpace.s4),
              const Text(
                'Gagal Menghubungkan ke Database',
                style: TextStyle(color: CfColors.textPrimary, fontSize: 16, fontWeight: FontWeight.w600),
              ),
              const SizedBox(height: CfSpace.s2),
              Text(
                'Tidak dapat mengambil kandidat klip: $errorMsg.\nPastikan backend ClipForge menyala di port 3000.',
                textAlign: TextAlign.center,
                style: const TextStyle(color: CfColors.textSecondary, fontSize: 13),
              ),
              const SizedBox(height: CfSpace.s5),
              ElevatedButton.icon(
                style: ElevatedButton.styleFrom(
                  backgroundColor: CfColors.brand,
                  foregroundColor: Colors.black,
                  padding: const EdgeInsets.symmetric(horizontal: CfSpace.s4, vertical: CfSpace.s3),
                ),
                icon: const Icon(LucideIcons.refreshCw, size: 16),
                label: const Text('Coba Lagi', style: TextStyle(fontWeight: FontWeight.bold)),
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
          icon: const Icon(LucideIcons.chevronLeft, color: CfColors.textPrimary),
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
          if (sources.isNotEmpty)
            PopupMenuButton<String>(
              icon: const Icon(LucideIcons.film, color: CfColors.textSecondary, size: 20),
              tooltip: 'Pilih Video Sumber',
              onSelected: (id) {
                ref.read(activeSourceIdProvider.notifier).setSourceId(id);
                setState(() => _currentIndex = 0);
              },
              itemBuilder: (ctx) => sources.map((s) {
                final isSelected = s.id == activeId || (activeId == null && s == sources.first);
                return PopupMenuItem(
                  value: s.id,
                  child: Row(
                    children: [
                      Icon(
                        isSelected ? LucideIcons.checkCircle2 : LucideIcons.video,
                        size: 16,
                        color: isSelected ? CfColors.brand : CfColors.textSecondary,
                      ),
                      const SizedBox(width: 8),
                      Expanded(
                        child: Text(
                          '${s.fileName} (${s.status.name})',
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            color: isSelected ? CfColors.brand : CfColors.textPrimary,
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
            icon: const Icon(LucideIcons.refreshCw, color: CfColors.brand, size: 19),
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
                  child: const Icon(LucideIcons.scissors, size: 40, color: CfColors.brand),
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
                  activeSource != null && activeSource.status.name == 'analyzing'
                      ? 'Video ini sedang diproses oleh AI di server backend. Silakan tunggu atau tekan tombol Segarkan.'
                      : 'Proses video Anda di Layar Studio untuk menghasilkan klip Shorts otomatis dengan AI.',
                  textAlign: TextAlign.center,
                  style: const TextStyle(color: CfColors.textSecondary, fontSize: 13),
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
                        padding: const EdgeInsets.symmetric(horizontal: CfSpace.s4, vertical: CfSpace.s3),
                      ),
                      icon: const Icon(LucideIcons.sparkles, size: 18),
                      label: const Text('Buka Studio', style: TextStyle(fontWeight: FontWeight.bold)),
                      onPressed: () => context.go('/studio'),
                    ),
                    OutlinedButton.icon(
                      style: OutlinedButton.styleFrom(
                        foregroundColor: CfColors.textPrimary,
                        side: const BorderSide(color: CfColors.border),
                        padding: const EdgeInsets.symmetric(horizontal: CfSpace.s4, vertical: CfSpace.s3),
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
    if (_currentIndex >= candidates.length) {
      _currentIndex = 0;
    }
    final clip = candidates[_currentIndex];

    Future<void> handleRefresh() async {
      ref.invalidate(sourcesProvider);
      ref.invalidate(clipsProvider(activeId));
      ref.invalidate(allClipsProvider);
      try {
        await ref.read(clipsProvider(activeId).future);
      } catch (_) {}
    }

    final activeSource = sources.where((s) => s.id == (clip.sourceId.isNotEmpty ? clip.sourceId : activeId)).firstOrNull;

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
          icon: const Icon(LucideIcons.chevronLeft, color: CfColors.textPrimary),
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
              icon: const Icon(LucideIcons.film, color: CfColors.textSecondary, size: 20),
              tooltip: 'Pilih Video Sumber',
              onSelected: (id) {
                ref.read(activeSourceIdProvider.notifier).setSourceId(id);
                setState(() => _currentIndex = 0);
              },
              itemBuilder: (ctx) => [
                PopupMenuItem<String?>(
                  value: null,
                  child: Row(
                    children: [
                      Icon(
                        activeId == null ? LucideIcons.checkCircle2 : LucideIcons.layers,
                        size: 16,
                        color: activeId == null ? CfColors.brand : CfColors.textSecondary,
                      ),
                      const SizedBox(width: 8),
                      Text(
                        'Semua Video (${candidates.length} Klip)',
                        style: TextStyle(
                          color: activeId == null ? CfColors.brand : CfColors.textPrimary,
                          fontSize: 13,
                          fontWeight: activeId == null ? FontWeight.bold : FontWeight.normal,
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
                          isSelected ? LucideIcons.checkCircle2 : LucideIcons.video,
                          size: 16,
                          color: isSelected ? CfColors.brand : CfColors.textSecondary,
                        ),
                        const SizedBox(width: 8),
                        Expanded(
                          child: Text(
                            '${s.fileName} (${s.status.name})',
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: TextStyle(
                              color: isSelected ? CfColors.brand : CfColors.textPrimary,
                              fontSize: 13,
                              fontWeight: isSelected ? FontWeight.bold : FontWeight.normal,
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
            icon: const Icon(LucideIcons.refreshCw, color: CfColors.brand, size: 19),
            tooltip: 'Segarkan Klip',
            onPressed: handleRefresh,
          ),
          IconButton(
            icon: const Icon(LucideIcons.edit3, color: CfColors.textSecondary, size: 20),
            tooltip: 'Buka di Editor 6-Tab',
            onPressed: () => context.go('/editor?clipId=${clip.id}', extra: clip),
          ),
        ],
      ),
      body: SafeArea(
        child: AdaptiveLayout(
          compact: (ctx) => _ReviewCompactView(
            clip: clip,
            isPlaying: _isPlaying,
            videoController: _videoController,
            isPlayerLoading: _isPlayerLoading,
            hasPlayerError: _hasPlayerError,
            currentPlaybackMs: _currentPlaybackMs,
            onRefresh: handleRefresh,
            onPlayToggle: () => _togglePlay(clip),
            onRetryVideo: () => _setupVideoForClip(clip, forceReload: true),
            onApprove: () => _handleApprove(clip, candidates.length),
            onReject: () => _handleReject(clip, candidates.length),
          ),
          expanded: (ctx) => _ReviewDesktopView(
            candidates: candidates,
            selectedIndex: _currentIndex,
            isPlaying: _isPlaying,
            videoController: _videoController,
            isPlayerLoading: _isPlayerLoading,
            hasPlayerError: _hasPlayerError,
            currentPlaybackMs: _currentPlaybackMs,
            onRefresh: handleRefresh,
            onSelectCandidate: (i) {
              setState(() => _currentIndex = i);
              _setupVideoForClip(candidates[i]);
            },
            onPlayToggle: () => _togglePlay(clip),
            onRetryVideo: () => _setupVideoForClip(clip, forceReload: true),
            onApprove: () => _handleApprove(clip, candidates.length),
            onReject: () => _handleReject(clip, candidates.length),
          ),
        ),
      ),
    );
  }
}

/// Tampilan HP (Compact) satu kolom vertikal.
class _ReviewCompactView extends StatelessWidget {
  const _ReviewCompactView({
    required this.clip,
    required this.isPlaying,
    this.videoController,
    this.isPlayerLoading = false,
    this.hasPlayerError = false,
    this.currentPlaybackMs = 0,
    required this.onRefresh,
    required this.onPlayToggle,
    this.onRetryVideo,
    required this.onApprove,
    required this.onReject,
  });

  final Clip clip;
  final bool isPlaying;
  final VideoPlayerController? videoController;
  final bool isPlayerLoading;
  final bool hasPlayerError;
  final int currentPlaybackMs;
  final Future<void> Function() onRefresh;
  final VoidCallback onPlayToggle;
  final VoidCallback? onRetryVideo;
  final VoidCallback onApprove;
  final VoidCallback onReject;

  @override
  Widget build(BuildContext context) {
    final signals = [
      ScoreBarData(signal: ScoreSignal.hook, score: clip.hookScore ?? 0.0),
      ScoreBarData(signal: ScoreSignal.punchline, score: clip.punchlineScore ?? 0.0),
      ScoreBarData(signal: ScoreSignal.climax, score: clip.climaxScore ?? 0.0),
      ScoreBarData(signal: ScoreSignal.standalone, score: clip.standaloneScore ?? 0.0),
      ScoreBarData(signal: ScoreSignal.audioEvent, score: clip.audioEventScore ?? 0.0),
      ScoreBarData(signal: ScoreSignal.visual, score: clip.visualScore ?? 0.0),
    ];

    return Column(
      children: [
        Expanded(
          child: RefreshIndicator(
            onRefresh: onRefresh,
            color: CfColors.brand,
            backgroundColor: CfColors.surface,
            child: ListView(
              physics: const AlwaysScrollableScrollPhysics(),
              padding: const EdgeInsets.symmetric(horizontal: CfSpace.s4),
              children: [
                // 1. Video Preview 9:16
                Center(
                  child: _VideoPreviewBox(
                    clip: clip,
                    isPlaying: isPlaying,
                    videoController: videoController,
                    isLoading: isPlayerLoading,
                    hasError: hasPlayerError,
                    onPlayToggle: onPlayToggle,
                    onRetryVideo: onRetryVideo,
                    durationLabel: clip.durationLabel,
                  ),
                ),
                const SizedBox(height: CfSpace.s3),

                // 2. Kontrol waktu dan playhead
                _TimecodePlaybackBar(
                  clip: clip,
                  isPlaying: isPlaying,
                  currentMs: currentPlaybackMs,
                  onPlayToggle: onPlayToggle,
                ),
                const SizedBox(height: CfSpace.s2),

                // 3. Mini Timeline Trim dengan handle kuning
                _MiniTrimTimeline(
                  clip: clip,
                  currentPlaybackMs: currentPlaybackMs,
                ),
                const SizedBox(height: CfSpace.s4),

                // 4. Skor dan Alasan AI
                Container(
                  decoration: BoxDecoration(
                    color: CfColors.surface,
                    borderRadius: CfRadius.bLg,
                    border: Border.all(color: CfColors.border),
                  ),
                  padding: const EdgeInsets.all(CfSpace.s4),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Row(
                        mainAxisAlignment: MainAxisAlignment.spaceBetween,
                        children: [
                          const Text(
                            'Skor Komposit AI',
                            style: TextStyle(
                              color: CfColors.textPrimary,
                              fontSize: 14,
                              fontWeight: FontWeight.w600,
                            ),
                          ),
                          Container(
                            padding: const EdgeInsets.symmetric(
                              horizontal: CfSpace.s2,
                              vertical: 2,
                            ),
                            decoration: BoxDecoration(
                              color: CfColors.brandContainer,
                              borderRadius: CfRadius.bPill,
                            ),
                            child: Text(
                              (clip.compositeScore ?? 0.0).toStringAsFixed(2),
                              style: const TextStyle(
                                color: CfColors.brand,
                                fontSize: 13,
                                fontWeight: FontWeight.bold,
                                fontFamily: 'GeistMono',
                              ),
                            ),
                          ),
                        ],
                      ),
                      const SizedBox(height: CfSpace.s2),
                      if (clip.reason != null)
                        Text(
                          clip.reason!,
                          style: const TextStyle(
                            color: CfColors.textSecondary,
                            fontSize: 12,
                          ),
                        ),
                      const SizedBox(height: CfSpace.s3),
                      ScoreBarGroup(signals: signals, compact: true),
                    ],
                  ),
                ),
                const SizedBox(height: CfSpace.s4),

                // 5. Metadata (Hook Headline & Judul)
                TextField(
                  controller: TextEditingController(text: clip.hookHeadline),
                  decoration: const InputDecoration(
                    labelText: 'Hook Headline (Overlay Awal)',
                  ),
                ),
                const SizedBox(height: CfSpace.s3),
                TextField(
                  controller: TextEditingController(text: clip.title),
                  decoration: const InputDecoration(
                    labelText: 'Judul YouTube Shorts',
                  ),
                ),
                const SizedBox(height: CfSpace.s5),
              ],
            ),
          ),
        ),

        // 6. Bilah Tombol Aksi Bawah: Tolak & Approve (DESIGN.md §5.2)
        Container(
          padding: const EdgeInsets.all(CfSpace.s4),
          decoration: const BoxDecoration(
            color: CfColors.surface,
            border: Border(top: BorderSide(color: CfColors.border)),
          ),
          child: Row(
            children: [
              Expanded(
                child: CfButton.destructive(
                  label: 'Tolak',
                  icon: LucideIcons.x,
                  onPressed: onReject,
                ),
              ),
              const SizedBox(width: CfSpace.s3),
              Expanded(
                child: CfButton.primary(
                  label: 'Approve',
                  icon: LucideIcons.check,
                  onPressed: onApprove,
                ),
              ),
            ],
          ),
        ),
      ],
    );
  }
}

/// Tampilan Desktop (3 panel: Daftar kandidat di kiri, Preview & Trim di tengah, Inspektor di kanan).
class _ReviewDesktopView extends StatelessWidget {
  const _ReviewDesktopView({
    required this.candidates,
    required this.selectedIndex,
    required this.isPlaying,
    this.videoController,
    this.isPlayerLoading = false,
    this.hasPlayerError = false,
    this.currentPlaybackMs = 0,
    required this.onRefresh,
    required this.onSelectCandidate,
    required this.onPlayToggle,
    this.onRetryVideo,
    required this.onApprove,
    required this.onReject,
  });

  final List<Clip> candidates;
  final int selectedIndex;
  final bool isPlaying;
  final VideoPlayerController? videoController;
  final bool isPlayerLoading;
  final bool hasPlayerError;
  final int currentPlaybackMs;
  final Future<void> Function() onRefresh;
  final ValueChanged<int> onSelectCandidate;
  final VoidCallback onPlayToggle;
  final VoidCallback? onRetryVideo;
  final VoidCallback onApprove;
  final VoidCallback onReject;

  @override
  Widget build(BuildContext context) {
    final clip = candidates[selectedIndex];
    final signals = [
      ScoreBarData(signal: ScoreSignal.hook, score: clip.hookScore ?? 0.0),
      ScoreBarData(signal: ScoreSignal.punchline, score: clip.punchlineScore ?? 0.0),
      ScoreBarData(signal: ScoreSignal.climax, score: clip.climaxScore ?? 0.0),
      ScoreBarData(signal: ScoreSignal.standalone, score: clip.standaloneScore ?? 0.0),
      ScoreBarData(signal: ScoreSignal.audioEvent, score: clip.audioEventScore ?? 0.0),
      ScoreBarData(signal: ScoreSignal.visual, score: clip.visualScore ?? 0.0),
    ];

    return Row(
      children: [
        // Panel Kiri: Daftar Kandidat (lebar 320dp)
        SizedBox(
          width: 320,
          child: Container(
            decoration: const BoxDecoration(
              border: Border(right: BorderSide(color: CfColors.border)),
            ),
            child: ListView.separated(
              padding: const EdgeInsets.all(CfSpace.s3),
              itemCount: candidates.length,
              separatorBuilder: (_, index) => const SizedBox(height: CfSpace.s2),
              itemBuilder: (ctx, i) => ClipCard(
                clip: candidates[i],
                isSelected: i == selectedIndex,
                onTap: () => onSelectCandidate(i),
              ),
            ),
          ),
        ),

        // Panel Tengah: Preview 9:16 + Timeline
        Expanded(
          child: Padding(
            padding: const EdgeInsets.all(CfSpace.s4),
            child: Column(
              children: [
                Expanded(
                  child: Center(
                    child: _VideoPreviewBox(
                      clip: clip,
                      isPlaying: isPlaying,
                      videoController: videoController,
                      isLoading: isPlayerLoading,
                      hasError: hasPlayerError,
                      onPlayToggle: onPlayToggle,
                      onRetryVideo: onRetryVideo,
                      durationLabel: clip.durationLabel,
                    ),
                  ),
                ),
                const SizedBox(height: CfSpace.s3),
                _TimecodePlaybackBar(
                  clip: clip,
                  isPlaying: isPlaying,
                  currentMs: currentPlaybackMs,
                  onPlayToggle: onPlayToggle,
                ),
                const SizedBox(height: CfSpace.s3),
                _MiniTrimTimeline(
                  clip: clip,
                  currentPlaybackMs: currentPlaybackMs,
                ),
                const SizedBox(height: CfSpace.s4),
                // Tombol Aksi
                Wrap(
                  alignment: WrapAlignment.center,
                  spacing: CfSpace.s3,
                  runSpacing: CfSpace.s2,
                  children: [
                    CfButton.destructive(
                      label: 'Tolak (R)',
                      icon: LucideIcons.x,
                      onPressed: onReject,
                    ),
                    CfButton.primary(
                      label: 'Approve (A)',
                      icon: LucideIcons.check,
                      onPressed: onApprove,
                    ),
                    CfButton.secondary(
                      label: 'Mulai Render',
                      icon: LucideIcons.sparkles,
                      onPressed: () => context.go('/editor?clipId=${clip.id}', extra: clip),
                    ),
                  ],
                ),
              ],
            ),
          ),
        ),

        // Panel Kanan: Inspektor Metadata & Sinyal Skor
        SizedBox(
          width: 340,
          child: Container(
            decoration: const BoxDecoration(
              border: Border(left: BorderSide(color: CfColors.border)),
            ),
            padding: const EdgeInsets.all(CfSpace.s4),
            child: ListView(
              children: [
                const Text(
                  'Inspektor Klip',
                  style: TextStyle(
                    color: CfColors.textPrimary,
                    fontSize: 16,
                    fontWeight: FontWeight.w600,
                  ),
                ),
                const SizedBox(height: CfSpace.s4),
                TextField(
                  controller: TextEditingController(text: clip.hookHeadline),
                  decoration: const InputDecoration(labelText: 'Hook Headline'),
                ),
                const SizedBox(height: CfSpace.s3),
                TextField(
                  controller: TextEditingController(text: clip.title),
                  decoration: const InputDecoration(labelText: 'Judul Video'),
                ),
                const SizedBox(height: CfSpace.s3),
                TextField(
                  controller: TextEditingController(text: clip.description),
                  maxLines: 3,
                  decoration: const InputDecoration(labelText: 'Deskripsi'),
                ),
                const SizedBox(height: CfSpace.s5),
                const Text(
                  'Rincian Skor Sinyal AI',
                  style: TextStyle(
                    color: CfColors.textPrimary,
                    fontSize: 14,
                    fontWeight: FontWeight.w600,
                  ),
                ),
                const SizedBox(height: CfSpace.s3),
                ScoreBarGroup(signals: signals, compact: false),
              ],
            ),
          ),
        ),
      ],
    );
  }
}

/// Kotak Video Preview berasio 9:16 dengan pemutar video asli.
class _VideoPreviewBox extends StatelessWidget {
  const _VideoPreviewBox({
    required this.clip,
    required this.isPlaying,
    this.videoController,
    this.isLoading = false,
    this.hasError = false,
    required this.onPlayToggle,
    this.onRetryVideo,
    required this.durationLabel,
  });

  final Clip clip;
  final bool isPlaying;
  final VideoPlayerController? videoController;
  final bool isLoading;
  final bool hasError;
  final VoidCallback onPlayToggle;
  final VoidCallback? onRetryVideo;
  final String durationLabel;

  @override
  Widget build(BuildContext context) {
    final subtitleText = clip.hookHeadline ?? clip.title ?? 'Pratinjau Klip AI';
    final durationSec = (clip.durationMs / 1000).toStringAsFixed(0);
    final isInitialized = videoController != null && videoController!.value.isInitialized;

    return AspectRatio(
      aspectRatio: 9 / 16,
      child: Container(
        constraints: const BoxConstraints(maxHeight: 460),
        decoration: BoxDecoration(
          color: Colors.black,
          borderRadius: CfRadius.bLg,
          border: Border.all(
            color: isPlaying ? CfColors.brand : CfColors.border,
            width: isPlaying ? 2 : 1,
          ),
        ),
        child: ClipRRect(
          borderRadius: CfRadius.bLg,
          child: Stack(
            alignment: Alignment.center,
            children: [
              // 1. Tampilan Video Player Nyata atau Status Pemuatan
              if (isInitialized)
                Positioned.fill(
                  child: GestureDetector(
                    onTap: onPlayToggle,
                    child: FittedBox(
                      fit: BoxFit.cover,
                      child: SizedBox(
                        width: videoController!.value.size.width > 0 ? videoController!.value.size.width : 360,
                        height: videoController!.value.size.height > 0 ? videoController!.value.size.height : 640,
                        child: VideoPlayer(videoController!),
                      ),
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
                            'Menyiapkan proxy video 360p...',
                            style: TextStyle(color: CfColors.textSecondary, fontSize: 12),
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
                            hasError ? LucideIcons.alertCircle : LucideIcons.video,
                            size: 44,
                            color: hasError ? CfColors.warning : CfColors.textTertiary,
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
                              icon: const Icon(LucideIcons.refreshCw, size: 14, color: CfColors.brand),
                              label: const Text(
                                'Muat Ulang Video',
                                style: TextStyle(color: CfColors.brand, fontSize: 12),
                              ),
                            ),
                          ],
                        ],
                      ),
                    ),
                  ),
                ),

              // 2. Badge resolusi dan durasi di sudut atas
              Positioned(
                top: 12,
                left: 12,
                child: Container(
                  padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
                  decoration: BoxDecoration(
                    color: Colors.black.withValues(alpha: 0.7),
                    borderRadius: CfRadius.bXs,
                  ),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      const Icon(LucideIcons.video, size: 12, color: CfColors.brand),
                      const SizedBox(width: 4),
                      Text(
                        '360p Proxy · ${durationSec}s',
                        style: const TextStyle(color: Colors.white, fontSize: 10, fontWeight: FontWeight.bold),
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

              // 4. Subtitle overlay dinamis di bawah preview
              Positioned(
                bottom: 24,
                left: 16,
                right: 16,
                child: Container(
                  padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
                  decoration: BoxDecoration(
                    color: Colors.black.withValues(alpha: 0.8),
                    borderRadius: CfRadius.bSm,
                  ),
                  child: Text(
                    subtitleText,
                    textAlign: TextAlign.center,
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(
                      color: Colors.white,
                      fontSize: 12,
                      fontWeight: FontWeight.w600,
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
}

/// Bar kontrol waktu dan tombol play/pause.
class _TimecodePlaybackBar extends StatelessWidget {
  const _TimecodePlaybackBar({
    required this.clip,
    required this.isPlaying,
    this.currentMs = 0,
    required this.onPlayToggle,
  });

  final Clip clip;
  final bool isPlaying;
  final int currentMs;
  final VoidCallback onPlayToggle;

  static String _formatMs(int ms) {
    final totalSec = ms ~/ 1000;
    final m = totalSec ~/ 60;
    final s = totalSec % 60;
    return '${m.toString().padLeft(2, '0')}:${s.toString().padLeft(2, '0')}';
  }

  @override
  Widget build(BuildContext context) {
    final pos = currentMs >= clip.startMs ? currentMs : clip.startMs;
    final startStr = _formatMs(pos);
    final endStr = _formatMs(clip.endMs);
    final timecode = '$startStr / $endStr';

    return Row(
      children: [
        IconButton(
          icon: Icon(
            isPlaying ? LucideIcons.pause : LucideIcons.play,
            color: isPlaying ? CfColors.brand : CfColors.textPrimary,
            size: 20,
          ),
          onPressed: onPlayToggle,
        ),
        const SizedBox(width: CfSpace.s2),
        Text(
          timecode,
          style: const TextStyle(
            color: CfColors.textPrimary,
            fontSize: 13,
            fontFamily: 'GeistMono',
          ),
        ),
        const Spacer(),
        IconButton(
          icon: const Icon(LucideIcons.rotateCcw, color: CfColors.textSecondary, size: 18),
          tooltip: 'Ulang dari awal klip',
          onPressed: onPlayToggle,
        ),
      ],
    );
  }
}

/// Mini timeline trim dengan handle kuning selection (#F6C214) sesuai referensi screenshot.
class _MiniTrimTimeline extends StatelessWidget {
  const _MiniTrimTimeline({
    this.clip,
    this.currentPlaybackMs = 0,
  });

  final Clip? clip;
  final int currentPlaybackMs;

  @override
  Widget build(BuildContext context) {
    double playheadFraction = 0.0;
    if (clip != null && clip!.durationMs > 0) {
      final posInClip = (currentPlaybackMs - clip!.startMs).clamp(0, clip!.durationMs);
      playheadFraction = posInClip / clip!.durationMs;
    }

    return Container(
      height: 60,
      decoration: BoxDecoration(
        color: CfColors.surfaceRaised,
        borderRadius: CfRadius.bMd,
        border: Border.all(color: CfColors.border),
      ),
      child: LayoutBuilder(
        builder: (context, constraints) {
          final totalWidth = constraints.maxWidth;
          const trimLeft = 20.0;
          const trimRight = 40.0;
          final activeWidth = (totalWidth - trimLeft - trimRight).clamp(10.0, totalWidth);
          final playheadX = trimLeft + (playheadFraction * activeWidth);

          return Stack(
            children: [
              // Strip frame thumbnail video
              Positioned.fill(
                child: Row(
                  children: List.generate(
                    8,
                    (index) => Expanded(
                      child: Container(
                        margin: const EdgeInsets.symmetric(horizontal: 1),
                        color: CfColors.surfaceHigh,
                      ),
                    ),
                  ),
                ),
              ),
              // Area klip terpilih (bingkai kuning selection #F6C214)
              Positioned(
                left: trimLeft,
                right: trimRight,
                top: 0,
                bottom: 0,
                child: Container(
                  decoration: BoxDecoration(
                    border: Border.all(color: CfColors.selection, width: 2),
                    borderRadius: CfRadius.bSm,
                  ),
                ),
              ),
              // Handle trim kiri (<)
              Positioned(
                left: trimLeft,
                top: 0,
                bottom: 0,
                child: Container(
                  width: 14,
                  decoration: const BoxDecoration(
                    color: CfColors.selection,
                    borderRadius: BorderRadius.only(
                      topLeft: Radius.circular(6),
                      bottomLeft: Radius.circular(6),
                    ),
                  ),
                  child: const Center(
                    child: Icon(
                      LucideIcons.chevronLeft,
                      size: 12,
                      color: CfColors.onAccent,
                    ),
                  ),
                ),
              ),
              // Handle trim kanan (>)
              Positioned(
                right: trimRight,
                top: 0,
                bottom: 0,
                child: Container(
                  width: 14,
                  decoration: const BoxDecoration(
                    color: CfColors.selection,
                    borderRadius: BorderRadius.only(
                      topRight: Radius.circular(6),
                      bottomRight: Radius.circular(6),
                    ),
                  ),
                  child: const Center(
                    child: Icon(
                      LucideIcons.chevronRight,
                      size: 12,
                      color: CfColors.onAccent,
                    ),
                  ),
                ),
              ),
              // Playhead putih dengan indikator dinamis
              Positioned(
                left: playheadX,
                top: 0,
                bottom: 0,
                child: Container(
                  width: 2,
                  color: Colors.white,
                ),
              ),
            ],
          );
        },
      ),
    );
  }
}
