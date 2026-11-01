// Layar Studio & Eksekusi Pipeline Otomatis ClipForge.
// Lihat DESIGN.md §5.1, §5.3 dan PRD FR-28, FR-41, FR-42.

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:lucide_icons/lucide_icons.dart';
import '../../../core/network/api_client.dart';
import '../../../core/providers/clipforge_providers.dart';
import '../../../core/theme/cf_colors.dart';
import '../../../core/theme/cf_radius.dart';
import '../../../core/theme/cf_space.dart';
import '../../../core/widgets/cf_button.dart';
import '../../../core/widgets/cf_chip.dart';
import '../../../core/widgets/pipeline_card.dart';

class StudioScreen extends ConsumerStatefulWidget {
  const StudioScreen({super.key});

  @override
  ConsumerState<StudioScreen> createState() => _StudioScreenState();
}

enum _InputMode { url, localFile }

class _StudioScreenState extends ConsumerState<StudioScreen> {
  _InputMode _inputMode = _InputMode.url;

  final TextEditingController _urlController = TextEditingController(
    text: 'https://www.youtube.com/watch?v=dQw4w9WgXcQ',
  );
  final TextEditingController _localPathController = TextEditingController(
    text: r'D:\flutterproject\Clipforge\workspace\sample_video.mp4',
  );

  bool _confirmRights = true;
  String _selectedLanguage = 'id (Indonesia)';
  String _selectedAspectRatio = '9:16 (Vertical Shorts)';
  String _selectedCropMode = 'Blur Fill';
  int _clipCount = 8;

  bool _isProcessing = false;
  String? _statusMessage;

  // Status kartu tahapan pipeline
  CfStatusType _ingestStatus = CfStatusType.queued;
  double _ingestProgress = 0.0;

  CfStatusType _transcribeStatus = CfStatusType.queued;
  double _transcribeProgress = 0.0;

  CfStatusType _analyzeStatus = CfStatusType.queued;
  double _analyzeProgress = 0.0;

  CfStatusType _renderStatus = CfStatusType.queued;
  double _renderProgress = 0.0;

  @override
  void dispose() {
    _urlController.dispose();
    _localPathController.dispose();
    super.dispose();
  }

  String _detectPlatform(String url) {
    final lower = url.toLowerCase();
    if (lower.contains('tiktok.com')) return 'TikTok';
    if (lower.contains('youtube.com') || lower.contains('youtu.be')) return 'YouTube';
    return 'URL Web';
  }

  Future<void> _pasteFromClipboard() async {
    final data = await Clipboard.getData('text/plain');
    if (data?.text != null && data!.text!.isNotEmpty) {
      setState(() {
        if (_inputMode == _InputMode.url) {
          _urlController.text = data.text!.trim();
        } else {
          _localPathController.text = data.text!.trim();
        }
      });
    }
  }

  Future<void> _startPipeline() async {
    if (!_confirmRights) {
      if (!mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(
          backgroundColor: CfColors.warning,
          content: Text(
            'Harap centang konfirmasi hak cipta video (Wajib PRD FR-28)',
            style: TextStyle(color: Colors.black, fontWeight: FontWeight.bold),
          ),
        ),
      );
      return;
    }

    final targetPath = _inputMode == _InputMode.url
        ? _urlController.text.trim()
        : _localPathController.text.trim();

    if (targetPath.isEmpty) {
      if (!mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(
          backgroundColor: CfColors.error,
          content: Text(
            'Tautan atau path file video tidak boleh kosong',
            style: TextStyle(color: CfColors.textPrimary),
          ),
        ),
      );
      return;
    }

    setState(() {
      _isProcessing = true;
      _statusMessage = 'Menghubungi backend ClipForge...';
      _ingestStatus = CfStatusType.running;
      _ingestProgress = 0.25;
      _transcribeStatus = CfStatusType.queued;
      _analyzeStatus = CfStatusType.queued;
      _renderStatus = CfStatusType.queued;
    });

    try {
      final apiClient = ref.read(apiClientProvider);

      final response = await apiClient.post(
        '/sources',
        data: {
          'path': targetPath,
          'options': {
            'language': _selectedLanguage.startsWith('id') ? 'id' : 'en',
            'aspect_ratio': _selectedAspectRatio.startsWith('9:16') ? '9:16' : '1:1',
            'crop_mode': _selectedCropMode.toLowerCase().replaceAll(' ', '_'),
            'clip_count': _clipCount,
            'platform': _detectPlatform(targetPath).toLowerCase(),
          },
        },
      );

      final data = response.data;
      String? sourceId;
      String? jobId;
      if (data is Map<String, dynamic>) {
        sourceId = data['source_id'] as String?;
        jobId = data['job_id'] as String?;
      }

      if (sourceId != null) {
        ref.read(activeSourceIdProvider.notifier).setSourceId(sourceId);
      }

      setState(() {
        _statusMessage = 'Job terdaftar di antrean PostgreSQL (ID: ${jobId?.substring(0, 8) ?? ""})...';
        _ingestStatus = CfStatusType.running;
        _ingestProgress = 0.3;
      });

      // Polling status job nyata dari backend
      if (jobId != null) {
        bool isJobFinished = false;
        int checkCount = 0;

        // Berikan waktu polling hingga ~8 menit (240 x 2s)
        while (!isJobFinished && checkCount < 240) {
          checkCount++;
          await Future<void>.delayed(const Duration(seconds: 2));
          if (!mounted) return;

          try {
            final jobRes = await apiClient.get<Map<String, dynamic>>('/jobs/$jobId');
            final jobData = jobRes.data;
            final jobState = jobData?['state'] as String?;

            if (jobState == 'running') {
              setState(() {
                if (checkCount <= 8) {
                  _ingestStatus = CfStatusType.running;
                  _ingestProgress = (0.2 + (checkCount * 0.1)).clamp(0.2, 0.95);
                  _statusMessage = 'Sedang memproses video dan membuat proxy 360p...';
                } else if (checkCount <= 25) {
                  _ingestStatus = CfStatusType.done;
                  _ingestProgress = 1.0;
                  _transcribeStatus = CfStatusType.running;
                  _transcribeProgress = ((checkCount - 8) * 0.05).clamp(0.1, 0.95);
                  _statusMessage = 'Faster-Whisper sedang mentranskripsi audio & kata...';
                } else {
                  _ingestStatus = CfStatusType.done;
                  _transcribeStatus = CfStatusType.done;
                  _analyzeStatus = CfStatusType.running;
                  _analyzeProgress = ((checkCount - 25) * 0.03).clamp(0.1, 0.95);
                  _statusMessage = 'Ollama Qwen 2.5 sedang mengevaluasi skor hook & klimaks...';
                }
              });
            } else if (jobState == 'done') {
              isJobFinished = true;
              break;
            } else if (jobState == 'failed') {
              final lastErr = jobData?['last_error'] ?? 'Job pemrosesan pipeline gagal';
              throw Exception(lastErr);
            }
          } catch (pollingErr) {
            if (pollingErr is Exception && pollingErr.toString().contains('gagal')) {
              rethrow;
            }
            // Lanjut ke polling berikutnya jika transient network error
          }
        }

        if (!mounted) return;

        if (isJobFinished) {
          setState(() {
            _ingestStatus = CfStatusType.done;
            _ingestProgress = 1.0;
            _transcribeStatus = CfStatusType.done;
            _transcribeProgress = 1.0;
            _analyzeStatus = CfStatusType.done;
            _analyzeProgress = 1.0;
            _renderStatus = CfStatusType.done;
            _renderProgress = 1.0;
            _isProcessing = false;
            _statusMessage = 'Pipeline Berhasil! Kandidat klip siap direview.';
          });

          // Segarkan provider daftar sumber & klip agar data nyata langsung muncul
          ref.invalidate(sourcesProvider);
          if (sourceId != null) {
            ref.invalidate(clipsProvider(sourceId));
          }

          if (!mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
            SnackBar(
              backgroundColor: CfColors.brand,
              content: Text(
                '$_clipCount kandidat klip berhasil dibuat! Buka Layar Review.',
                style: const TextStyle(color: Colors.black, fontWeight: FontWeight.bold),
              ),
              action: SnackBarAction(
                label: 'Buka Review',
                textColor: Colors.black,
                onPressed: () => context.go('/review'),
              ),
              duration: const Duration(seconds: 6),
            ),
          );
        } else {
          // Timeout atau background
          setState(() {
            _isProcessing = false;
            _statusMessage = 'AI masih menganalisis di server. Anda bisa memantau atau menyegarkan di Layar Review.';
          });
          ref.invalidate(sourcesProvider);
          if (sourceId != null) {
            ref.invalidate(clipsProvider(sourceId));
          }
          if (!mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
            SnackBar(
              backgroundColor: CfColors.surfaceRaised,
              content: const Text(
                'Video sedang diproses AI di latar belakang. Silakan buka Layar Review.',
                style: TextStyle(color: CfColors.textPrimary),
              ),
              action: SnackBarAction(
                label: 'Buka Review',
                textColor: CfColors.brand,
                onPressed: () => context.go('/review'),
              ),
              duration: const Duration(seconds: 6),
            ),
          );
        }
      }
    } catch (e) {
      final errText = e is ApiException ? e.message : e.toString();
      setState(() {
        _isProcessing = false;
        _ingestStatus = CfStatusType.failed;
        _transcribeStatus = CfStatusType.queued;
        _analyzeStatus = CfStatusType.queued;
        _statusMessage = 'Error: $errText';
      });

      if (!mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          backgroundColor: CfColors.error,
          content: Text(
            'Gagal memulai pipeline: $errText',
            style: const TextStyle(color: CfColors.textPrimary),
          ),
          duration: const Duration(seconds: 6),
        ),
      );
    }
  }

  @override
  Widget build(BuildContext context) {
    final currentUrl = _urlController.text.trim();
    final platformName = _detectPlatform(currentUrl);

    return Scaffold(
      backgroundColor: CfColors.bg,
      appBar: AppBar(
        backgroundColor: CfColors.bg,
        elevation: 0,
        title: const Text(
          'Studio Pipeline (Auto-Clipper)',
          style: TextStyle(
            color: CfColors.textPrimary,
            fontSize: 16,
            fontWeight: FontWeight.w600,
          ),
        ),
        actions: [
          IconButton(
            icon: const Icon(LucideIcons.listFilter, color: CfColors.textSecondary, size: 20),
            tooltip: 'Riwayat Job',
            onPressed: () {},
          ),
        ],
      ),
      body: SafeArea(
        child: ListView(
          padding: const EdgeInsets.all(CfSpace.s4),
          children: [
            // 1. Selector Mode Input: Tempel Tautan Online vs File Lokal
            Container(
              decoration: BoxDecoration(
                color: CfColors.surface,
                borderRadius: CfRadius.bLg,
                border: Border.all(color: CfColors.border),
              ),
              padding: const EdgeInsets.all(CfSpace.s3),
              child: Row(
                children: [
                  Expanded(
                    child: GestureDetector(
                      onTap: () => setState(() => _inputMode = _InputMode.url),
                      child: Container(
                        padding: const EdgeInsets.symmetric(vertical: CfSpace.s2),
                        decoration: BoxDecoration(
                          color: _inputMode == _InputMode.url
                              ? CfColors.brand.withValues(alpha: 0.15)
                              : Colors.transparent,
                          borderRadius: CfRadius.bMd,
                          border: Border.all(
                            color: _inputMode == _InputMode.url
                                ? CfColors.brand
                                : Colors.transparent,
                          ),
                        ),
                        child: Row(
                          mainAxisAlignment: MainAxisAlignment.center,
                          children: [
                            Icon(
                              LucideIcons.link,
                              size: 16,
                              color: _inputMode == _InputMode.url
                                  ? CfColors.brand
                                  : CfColors.textSecondary,
                            ),
                            const SizedBox(width: CfSpace.s2),
                            Text(
                              'Tempel Link (YouTube/TikTok)',
                              style: TextStyle(
                                color: _inputMode == _InputMode.url
                                    ? CfColors.brand
                                    : CfColors.textSecondary,
                                fontSize: 12,
                                fontWeight: FontWeight.w600,
                              ),
                            ),
                          ],
                        ),
                      ),
                    ),
                  ),
                  const SizedBox(width: CfSpace.s2),
                  Expanded(
                    child: GestureDetector(
                      onTap: () => setState(() => _inputMode = _InputMode.localFile),
                      child: Container(
                        padding: const EdgeInsets.symmetric(vertical: CfSpace.s2),
                        decoration: BoxDecoration(
                          color: _inputMode == _InputMode.localFile
                              ? CfColors.brand.withValues(alpha: 0.15)
                              : Colors.transparent,
                          borderRadius: CfRadius.bMd,
                          border: Border.all(
                            color: _inputMode == _InputMode.localFile
                                ? CfColors.brand
                                : Colors.transparent,
                          ),
                        ),
                        child: Row(
                          mainAxisAlignment: MainAxisAlignment.center,
                          children: [
                            Icon(
                              LucideIcons.hardDrive,
                              size: 16,
                              color: _inputMode == _InputMode.localFile
                                  ? CfColors.brand
                                  : CfColors.textSecondary,
                            ),
                            const SizedBox(width: CfSpace.s2),
                            Text(
                              'Berkas File Lokal',
                              style: TextStyle(
                                color: _inputMode == _InputMode.localFile
                                    ? CfColors.brand
                                    : CfColors.textSecondary,
                                fontSize: 12,
                                fontWeight: FontWeight.w600,
                              ),
                            ),
                          ],
                        ),
                      ),
                    ),
                  ),
                ],
              ),
            ),
            const SizedBox(height: CfSpace.s3),

            // 2. Kolom Input Sesuai Mode Terpilih
            if (_inputMode == _InputMode.url) ...[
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
                          'Tautan Video YouTube / TikTok (PRD FR-41)',
                          style: TextStyle(
                            color: CfColors.textPrimary,
                            fontSize: 13,
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                        Container(
                          padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
                          decoration: BoxDecoration(
                            color: platformName == 'YouTube'
                                ? Colors.red.withValues(alpha: 0.2)
                                : platformName == 'TikTok'
                                    ? Colors.cyan.withValues(alpha: 0.2)
                                    : CfColors.surfaceRaised,
                            borderRadius: CfRadius.bPill,
                          ),
                          child: Text(
                            platformName,
                            style: TextStyle(
                              color: platformName == 'YouTube'
                                  ? Colors.redAccent
                                  : platformName == 'TikTok'
                                      ? Colors.cyanAccent
                                      : CfColors.textSecondary,
                              fontSize: 10,
                              fontWeight: FontWeight.bold,
                            ),
                          ),
                        ),
                      ],
                    ),
                    const SizedBox(height: CfSpace.s3),
                    TextField(
                      controller: _urlController,
                      style: const TextStyle(
                        color: CfColors.textPrimary,
                        fontSize: 13,
                        fontFamily: 'GeistMono',
                      ),
                      decoration: InputDecoration(
                        hintText: 'https://www.youtube.com/watch?v=... atau https://www.tiktok.com/@...',
                        hintStyle: const TextStyle(color: CfColors.textTertiary, fontSize: 12),
                        prefixIcon: const Icon(LucideIcons.globe, color: CfColors.brand, size: 18),
                        suffixIcon: IconButton(
                          icon: const Icon(LucideIcons.clipboard, size: 16, color: CfColors.textSecondary),
                          tooltip: 'Tempel dari Clipboard',
                          onPressed: _pasteFromClipboard,
                        ),
                        filled: true,
                        fillColor: CfColors.surfaceRaised,
                        border: OutlineInputBorder(
                          borderRadius: CfRadius.bMd,
                          borderSide: BorderSide.none,
                        ),
                      ),
                      onChanged: (val) => setState(() {}),
                    ),
                    const SizedBox(height: CfSpace.s2),
                    const Text(
                      'Mendukung YouTube video panjang, Shorts, dan video publik TikTok.',
                      style: TextStyle(color: CfColors.textTertiary, fontSize: 11),
                    ),
                    const SizedBox(height: CfSpace.s2),
                    // Quick suggestion chips
                    Wrap(
                      spacing: CfSpace.s2,
                      children: [
                        ActionChip(
                          backgroundColor: CfColors.surfaceRaised,
                          label: const Text('Contoh YouTube', style: TextStyle(color: CfColors.textSecondary, fontSize: 10)),
                          onPressed: () {
                            setState(() {
                              _urlController.text = 'https://www.youtube.com/watch?v=dQw4w9WgXcQ';
                            });
                          },
                        ),
                        ActionChip(
                          backgroundColor: CfColors.surfaceRaised,
                          label: const Text('Contoh TikTok', style: TextStyle(color: CfColors.textSecondary, fontSize: 10)),
                          onPressed: () {
                            setState(() {
                              _urlController.text = 'https://www.tiktok.com/@creator/video/71829103849102';
                            });
                          },
                        ),
                      ],
                    ),
                  ],
                ),
              ),
            ] else ...[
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
                    const Text(
                      'Path Berkas File Video Lokal (MP4 / MKV / MOV)',
                      style: TextStyle(
                        color: CfColors.textPrimary,
                        fontSize: 13,
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                    const SizedBox(height: CfSpace.s3),
                    TextField(
                      controller: _localPathController,
                      style: const TextStyle(
                        color: CfColors.textPrimary,
                        fontSize: 13,
                        fontFamily: 'GeistMono',
                      ),
                      decoration: InputDecoration(
                        hintText: r'D:\Videos\podcast_interview.mp4',
                        hintStyle: const TextStyle(color: CfColors.textTertiary, fontSize: 12),
                        prefixIcon: const Icon(LucideIcons.film, color: CfColors.brand, size: 18),
                        suffixIcon: IconButton(
                          icon: const Icon(LucideIcons.clipboard, size: 16, color: CfColors.textSecondary),
                          tooltip: 'Tempel path',
                          onPressed: _pasteFromClipboard,
                        ),
                        filled: true,
                        fillColor: CfColors.surfaceRaised,
                        border: OutlineInputBorder(
                          borderRadius: CfRadius.bMd,
                          borderSide: BorderSide.none,
                        ),
                      ),
                    ),
                  ],
                ),
              ),
            ],
            const SizedBox(height: CfSpace.s3),

            // 3. Checkbox Konfirmasi Hak Cipta Video (PRD FR-28)
            Container(
              decoration: BoxDecoration(
                color: CfColors.surface,
                borderRadius: CfRadius.bLg,
                border: Border.all(
                  color: _confirmRights ? CfColors.border : CfColors.warning.withValues(alpha: 0.6),
                ),
              ),
              padding: const EdgeInsets.symmetric(horizontal: CfSpace.s3, vertical: CfSpace.s2),
              child: Row(
                children: [
                  Checkbox(
                    value: _confirmRights,
                    activeColor: CfColors.brand,
                    checkColor: Colors.black,
                    onChanged: (val) => setState(() => _confirmRights = val ?? false),
                  ),
                  const Expanded(
                    child: Text(
                      'Saya mengonfirmasi memiliki hak resmi atas video ini (PRD FR-28).',
                      style: TextStyle(
                        color: CfColors.textPrimary,
                        fontSize: 12,
                        fontWeight: FontWeight.w500,
                      ),
                    ),
                  ),
                ],
              ),
            ),
            const SizedBox(height: CfSpace.s4),

            // 4. Formulir Parameter Pemotongan AI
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
                  const Text(
                    'Parameter Auto-Clipper AI',
                    style: TextStyle(
                      color: CfColors.textPrimary,
                      fontSize: 14,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                  const SizedBox(height: CfSpace.s3),
                  _buildDropdownRow(
                    'Bahasa Audio',
                    _selectedLanguage,
                    ['id (Indonesia)', 'en (English)', 'Auto-detect'],
                    (v) => setState(() => _selectedLanguage = v!),
                  ),
                  const SizedBox(height: CfSpace.s3),
                  _buildDropdownRow(
                    'Aspek Rasio',
                    _selectedAspectRatio,
                    ['9:16 (Vertical Shorts)', '1:1 (Square)', '16:9 (Landscape)'],
                    (v) => setState(() => _selectedAspectRatio = v!),
                  ),
                  const SizedBox(height: CfSpace.s3),
                  _buildDropdownRow(
                    'Mode Crop',
                    _selectedCropMode,
                    ['Blur Fill', 'Center Crop', 'Face Tracking'],
                    (v) => setState(() => _selectedCropMode = v!),
                  ),
                  const SizedBox(height: CfSpace.s3),
                  Row(
                    mainAxisAlignment: MainAxisAlignment.spaceBetween,
                    children: [
                      const Text(
                        'Target Jumlah Klip',
                        style: TextStyle(color: CfColors.textSecondary, fontSize: 13),
                      ),
                      Row(
                        children: [
                          IconButton(
                            icon: const Icon(LucideIcons.minusCircle, size: 18, color: CfColors.textSecondary),
                            onPressed: _clipCount > 3 ? () => setState(() => _clipCount--) : null,
                          ),
                          Text(
                            '$_clipCount',
                            style: const TextStyle(
                              color: CfColors.textPrimary,
                              fontSize: 14,
                              fontWeight: FontWeight.bold,
                              fontFamily: 'GeistMono',
                            ),
                          ),
                          IconButton(
                            icon: const Icon(LucideIcons.plusCircle, size: 18, color: CfColors.brand),
                            onPressed: _clipCount < 15 ? () => setState(() => _clipCount++) : null,
                          ),
                        ],
                      ),
                    ],
                  ),
                ],
              ),
            ),
            const SizedBox(height: CfSpace.s4),

            // 5. Tombol Mulai Eksekusi
            CfButton.primary(
              label: _isProcessing ? 'Sedang Memproses AI...' : 'Mulai Analisis AI Sekarang',
              icon: LucideIcons.sparkles,
              isLoading: _isProcessing,
              isFullWidth: true,
              onPressed: _isProcessing ? null : _startPipeline,
            ),
            if (_statusMessage != null) ...[
              const SizedBox(height: CfSpace.s2),
              Center(
                child: Text(
                  _statusMessage!,
                  style: const TextStyle(
                    color: CfColors.brand,
                    fontSize: 12,
                    fontWeight: FontWeight.w500,
                  ),
                  textAlign: TextAlign.center,
                ),
              ),
            ],
            const SizedBox(height: CfSpace.s5),

            // 6. Empat Kartu Tahap Pipeline (FR-43)
            const Text(
              'Tahapan Pipeline (FR-43)',
              style: TextStyle(
                color: CfColors.textPrimary,
                fontSize: 14,
                fontWeight: FontWeight.w600,
              ),
            ),
            const SizedBox(height: CfSpace.s3),
            PipelineCard(
              stage: PipelineStage.ingest,
              status: _ingestStatus,
              progress: _ingestProgress,
            ),
            const SizedBox(height: CfSpace.s3),
            PipelineCard(
              stage: PipelineStage.transcribe,
              status: _transcribeStatus,
              progress: _transcribeProgress,
            ),
            const SizedBox(height: CfSpace.s3),
            PipelineCard(
              stage: PipelineStage.analyze,
              status: _analyzeStatus,
              progress: _analyzeProgress,
            ),
            const SizedBox(height: CfSpace.s3),
            PipelineCard(
              stage: PipelineStage.render,
              status: _renderStatus,
              progress: _renderProgress,
            ),
            const SizedBox(height: CfSpace.s5),

            // Tombol ke layar Review
            CfButton.secondary(
              label: 'Buka Hasil di Layar Review',
              icon: LucideIcons.checkSquare,
              isFullWidth: true,
              onPressed: () => context.go('/review'),
            ),
          ],
        ),
      ),
    );
  }

  Widget _buildDropdownRow(
    String label,
    String value,
    List<String> options,
    ValueChanged<String?> onChanged,
  ) {
    return Row(
      mainAxisAlignment: MainAxisAlignment.spaceBetween,
      children: [
        Text(
          label,
          style: const TextStyle(color: CfColors.textSecondary, fontSize: 13),
        ),
        Container(
          height: 38,
          padding: const EdgeInsets.symmetric(horizontal: CfSpace.s3),
          decoration: BoxDecoration(
            color: CfColors.surfaceRaised,
            borderRadius: CfRadius.bMd,
          ),
          child: DropdownButtonHideUnderline(
            child: DropdownButton<String>(
              value: value,
              dropdownColor: CfColors.surfaceRaised,
              style: const TextStyle(color: CfColors.textPrimary, fontSize: 13),
              icon: const Icon(LucideIcons.chevronDown, size: 16, color: CfColors.textSecondary),
              items: options
                  .map((e) => DropdownMenuItem(value: e, child: Text(e)))
                  .toList(),
              onChanged: onChanged,
            ),
          ),
        ),
      ],
    );
  }
}
