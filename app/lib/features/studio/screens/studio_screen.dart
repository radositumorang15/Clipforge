// Layar Studio & Eksekusi Pipeline Otomatis ClipForge.
// Lihat DESIGN.md §5.1, §5.3 dan PRD FR-28, FR-41, FR-42.

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';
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

  // --- State Konfirmasi & Parameter Dasar ---
  bool _confirmRights = true;
  String _selectedLanguage = 'id (Indonesia)';
  String _selectedAspectRatio = '9:16 (Vertical Shorts)';
  String _selectedCropMode = 'Blur Fill';

  // --- State Pre-Export Settings (Dipindahkan dari Editor ke Studio) ---
  int _clipCount = 5;
  String _targetClipDuration = 'Auto (AI)';
  String _selectedNiche = 'Action & Highlight';
  String _selectedVideoGoal = 'Viral / FYP';
  final TextEditingController _audienceController = TextEditingController();
  final TextEditingController _customPromptController = TextEditingController();

  static const List<int> _clipCountOptions = [1, 3, 5, 10, 15, 25, 50];
  static const List<Map<String, String>> _durationOptions = [
    {'id': 'Auto (AI)', 'sub': '30-45s'},
    {'id': '15-30s', 'sub': 'Shorts'},
    {'id': '30-60s', 'sub': 'Standard'},
    {'id': '60-90s', 'sub': 'In-depth'},
    {'id': '90-180s', 'sub': 'Long'},
  ];
  static const List<String> _nicheOptions = [
    'Humor & Comedy',
    'Epic & Clutch Plays',
    'Action & Highlight',
    'Podcast & Talk',
    'Tutorial & Tech',
  ];
  static const List<String> _goalOptions = [
    'Viral / FYP',
    'Best Highlights',
    'Entertainment',
    'Education',
  ];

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
    _audienceController.dispose();
    _customPromptController.dispose();
    super.dispose();
  }

  String _detectPlatform(String url) {
    final lower = url.toLowerCase();
    if (lower.contains('tiktok.com')) {
      return 'TikTok';
    }
    if (lower.contains('youtube.com') || lower.contains('youtu.be')) {
      return 'YouTube';
    }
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
            'aspect_ratio': _selectedAspectRatio.startsWith('9:16')
                ? '9:16'
                : _selectedAspectRatio.startsWith('1:1')
                    ? '1:1'
                    : '16:9',
            'crop_mode': _selectedCropMode.toLowerCase().replaceAll(' ', '_'),
            'clip_count': _clipCount,
            'target_duration': _targetClipDuration,
            'niche': _selectedNiche,
            'video_goal': _selectedVideoGoal,
            'target_audience': _audienceController.text.trim(),
            'custom_prompt': _customPromptController.text.trim(),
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
        _statusMessage =
            'Job terdaftar di antrean PostgreSQL (ID: ${jobId?.substring(0, 8) ?? ""})...';
        _ingestStatus = CfStatusType.running;
        _ingestProgress = 0.3;
      });

      if (jobId != null) {
        bool isJobFinished = false;
        int checkCount = 0;

        while (!isJobFinished && checkCount < 240) {
          checkCount++;
          await Future<void>.delayed(const Duration(seconds: 2));
          if (!mounted) return;

          try {
            final jobRes = await apiClient.get<Map<String, dynamic>>(
              '/jobs/$jobId',
            );
            final jobData = jobRes.data;
            final jobState = jobData?['state'] as String?;

            if (jobState == 'running') {
              setState(() {
                if (checkCount <= 8) {
                  _ingestStatus = CfStatusType.running;
                  _ingestProgress = (0.2 + (checkCount * 0.1)).clamp(0.2, 0.95);
                  _statusMessage =
                      'Sedang memproses video dan membuat proxy 1080p...';
                } else if (checkCount <= 25) {
                  _ingestStatus = CfStatusType.done;
                  _ingestProgress = 1.0;
                  _transcribeStatus = CfStatusType.running;
                  _transcribeProgress = ((checkCount - 8) * 0.05).clamp(
                    0.1,
                    0.95,
                  );
                  _statusMessage =
                      'Faster-Whisper sedang mentranskripsi audio & kata...';
                } else {
                  _ingestStatus = CfStatusType.done;
                  _transcribeStatus = CfStatusType.done;
                  _analyzeStatus = CfStatusType.running;
                  _analyzeProgress = ((checkCount - 25) * 0.03).clamp(
                    0.1,
                    0.95,
                  );
                  _statusMessage =
                      'Ollama Qwen 2.5 sedang mengevaluasi skor hook ($_selectedNiche · $_selectedVideoGoal)...';
                }
              });
            } else if (jobState == 'done') {
              isJobFinished = true;
              break;
            } else if (jobState == 'failed') {
              final lastErr =
                  jobData?['last_error'] ?? 'Job pemrosesan pipeline gagal';
              throw Exception('Job gagal: $lastErr');
            }
          } catch (pollingErr) {
            if (pollingErr is Exception &&
                pollingErr.toString().contains('gagal')) {
              rethrow;
            }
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
                style: const TextStyle(
                  color: Colors.black,
                  fontWeight: FontWeight.bold,
                ),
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
          setState(() {
            _isProcessing = false;
            _statusMessage =
                'AI masih menganalisis di server. Anda bisa memantau atau menyegarkan di Layar Review.';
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

  /// Menampilkan Modal Dialog Pre-Export Settings di halaman Studio
  void _showPreExportSettingsDialog() {
    showDialog<void>(
      context: context,
      builder: (ctx) => Dialog(
        backgroundColor: const Color(0xFF14161D),
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(18),
          side: const BorderSide(color: CfColors.border),
        ),
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 540, maxHeight: 680),
          child: StatefulBuilder(
            builder: (context, setModalState) {
              return Padding(
                padding: const EdgeInsets.all(22),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Row(
                      mainAxisAlignment: MainAxisAlignment.spaceBetween,
                      children: [
                        const Expanded(
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Text(
                                'Pre-Export Settings',
                                style: TextStyle(
                                  color: CfColors.textPrimary,
                                  fontSize: 18,
                                  fontWeight: FontWeight.bold,
                                ),
                              ),
                              SizedBox(height: 2),
                              Text(
                                'Configure target clips, duration, and AI preferences before rendering starts',
                                style: TextStyle(
                                  color: CfColors.textSecondary,
                                  fontSize: 12,
                                ),
                              ),
                            ],
                          ),
                        ),
                        IconButton(
                          icon: const Icon(
                            LucideIcons.x,
                            color: CfColors.textSecondary,
                          ),
                          onPressed: () => Navigator.pop(ctx),
                        ),
                      ],
                    ),
                    const SizedBox(height: 16),
                    Expanded(
                      child: SingleChildScrollView(
                        child: _buildPreExportFields(
                          onStateChanged: () {
                            setModalState(() {});
                            setState(() {});
                          },
                        ),
                      ),
                    ),
                    const SizedBox(height: 16),
                    SizedBox(
                      width: double.infinity,
                      height: 46,
                      child: ElevatedButton(
                        style: ElevatedButton.styleFrom(
                          backgroundColor: const Color(0xFF2563EB),
                          foregroundColor: Colors.white,
                          shape: RoundedRectangleBorder(
                            borderRadius: BorderRadius.circular(12),
                          ),
                        ),
                        onPressed: () {
                          Navigator.pop(ctx);
                          if (!_isProcessing) _startPipeline();
                        },
                        child: const Text(
                          'Start Export & Render →',
                          style: TextStyle(
                            fontSize: 14,
                            fontWeight: FontWeight.bold,
                          ),
                        ),
                      ),
                    ),
                  ],
                ),
              );
            },
          ),
        ),
      ),
    );
  }

  /// Komponen form Pre-Export Settings (Target Clip Count, Duration, Niche, Goal, Audience, Prompt)
  Widget _buildPreExportFields({required VoidCallback onStateChanged}) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        // 1. TARGET CLIP COUNT
        const Text(
          'TARGET CLIP COUNT',
          style: TextStyle(
            color: CfColors.textTertiary,
            fontSize: 11,
            fontWeight: FontWeight.bold,
            letterSpacing: 0.8,
          ),
        ),
        const SizedBox(height: 8),
        Wrap(
          spacing: 8,
          runSpacing: 8,
          children: _clipCountOptions.map((c) {
            final active = _clipCount == c;
            return ChoiceChip(
              label: Text('$c clips'),
              selected: active,
              selectedColor: const Color(0xFF2563EB),
              backgroundColor: CfColors.surfaceRaised,
              labelStyle: TextStyle(
                color: active ? Colors.white : CfColors.textPrimary,
                fontSize: 12,
                fontWeight: FontWeight.w600,
              ),
              onSelected: (_) {
                _clipCount = c;
                onStateChanged();
              },
            );
          }).toList(),
        ),
        const SizedBox(height: 16),

        // 2. TARGET CLIP DURATION
        const Text(
          'TARGET CLIP DURATION',
          style: TextStyle(
            color: CfColors.textTertiary,
            fontSize: 11,
            fontWeight: FontWeight.bold,
            letterSpacing: 0.8,
          ),
        ),
        const SizedBox(height: 8),
        Wrap(
          spacing: 8,
          runSpacing: 8,
          children: _durationOptions.map((d) {
            final active = _targetClipDuration == d['id'];
            return InkWell(
              onTap: () {
                _targetClipDuration = d['id']!;
                onStateChanged();
              },
              borderRadius: BorderRadius.circular(10),
              child: Container(
                padding: const EdgeInsets.symmetric(
                  horizontal: 14,
                  vertical: 9,
                ),
                decoration: BoxDecoration(
                  color: active
                      ? const Color(0xFF1E3A8A).withValues(alpha: 0.4)
                      : CfColors.surfaceRaised,
                  borderRadius: BorderRadius.circular(10),
                  border: Border.all(
                    color: active
                        ? const Color(0xFF3B82F6)
                        : CfColors.border,
                  ),
                ),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Text(
                      d['id']!,
                      style: const TextStyle(
                        color: CfColors.textPrimary,
                        fontSize: 12,
                        fontWeight: FontWeight.bold,
                      ),
                    ),
                    const SizedBox(height: 2),
                    Text(
                      '(${d['sub']})',
                      style: const TextStyle(
                        color: CfColors.textTertiary,
                        fontSize: 10,
                      ),
                    ),
                  ],
                ),
              ),
            );
          }).toList(),
        ),
        const SizedBox(height: 16),

        // 3. NICHE / TOPIC
        Row(
          mainAxisAlignment: MainAxisAlignment.spaceBetween,
          children: [
            const Text(
              'NICHE / TOPIC',
              style: TextStyle(
                color: CfColors.textTertiary,
                fontSize: 11,
                fontWeight: FontWeight.bold,
                letterSpacing: 0.8,
              ),
            ),
            TextButton(
              onPressed: () {
                _selectedNiche = 'Action & Highlight';
                onStateChanged();
              },
              child: const Text(
                'Reset',
                style: TextStyle(color: Color(0xFF22D3EE), fontSize: 11),
              ),
            ),
          ],
        ),
        Wrap(
          spacing: 8,
          runSpacing: 8,
          children: _nicheOptions.map((n) {
            final active = _selectedNiche == n;
            return ChoiceChip(
              label: Text(n),
              selected: active,
              selectedColor: const Color(0xFF2563EB),
              backgroundColor: CfColors.surfaceRaised,
              labelStyle: TextStyle(
                color: active ? Colors.white : CfColors.textPrimary,
                fontSize: 12,
                fontWeight: FontWeight.w500,
              ),
              onSelected: (_) {
                _selectedNiche = n;
                onStateChanged();
              },
            );
          }).toList(),
        ),
        const SizedBox(height: 16),

        // 4. VIDEO GOAL
        Row(
          mainAxisAlignment: MainAxisAlignment.spaceBetween,
          children: [
            const Text(
              'VIDEO GOAL',
              style: TextStyle(
                color: CfColors.textTertiary,
                fontSize: 11,
                fontWeight: FontWeight.bold,
                letterSpacing: 0.8,
              ),
            ),
            TextButton(
              onPressed: () {
                _selectedVideoGoal = 'Viral / FYP';
                onStateChanged();
              },
              child: const Text(
                'Reset',
                style: TextStyle(color: Color(0xFF22D3EE), fontSize: 11),
              ),
            ),
          ],
        ),
        Wrap(
          spacing: 8,
          runSpacing: 8,
          children: _goalOptions.map((g) {
            final active = _selectedVideoGoal == g;
            return ChoiceChip(
              label: Text(active ? '$g ✓' : g),
              selected: active,
              selectedColor: const Color(0xFF2563EB),
              backgroundColor: CfColors.surfaceRaised,
              labelStyle: TextStyle(
                color: active ? Colors.white : CfColors.textPrimary,
                fontSize: 12,
                fontWeight: FontWeight.w500,
              ),
              onSelected: (_) {
                _selectedVideoGoal = g;
                onStateChanged();
              },
            );
          }).toList(),
        ),
        const SizedBox(height: 16),

        // 5. TARGET AUDIENCE
        const Text(
          'TARGET AUDIENCE (Optional)',
          style: TextStyle(
            color: CfColors.textTertiary,
            fontSize: 11,
            fontWeight: FontWeight.bold,
          ),
        ),
        const SizedBox(height: 6),
        TextField(
          controller: _audienceController,
          style: const TextStyle(color: CfColors.textPrimary, fontSize: 13),
          decoration: InputDecoration(
            hintText: 'Type target audience (e.g. Gen Z Gamers, TikTok)',
            hintStyle: const TextStyle(
              color: CfColors.textTertiary,
              fontSize: 12,
            ),
            filled: true,
            fillColor: CfColors.surfaceRaised,
            border: OutlineInputBorder(
              borderRadius: CfRadius.bMd,
              borderSide: const BorderSide(color: CfColors.border),
            ),
          ),
        ),
        const SizedBox(height: 14),

        // 6. CUSTOM PROMPT AI
        const Text(
          'CUSTOM PROMPT AI (SPECIAL INSTRUCTIONS) (Optional)',
          style: TextStyle(
            color: CfColors.textTertiary,
            fontSize: 11,
            fontWeight: FontWeight.bold,
          ),
        ),
        const SizedBox(height: 6),
        TextField(
          controller: _customPromptController,
          maxLines: 2,
          style: const TextStyle(color: CfColors.textPrimary, fontSize: 13),
          decoration: InputDecoration(
            hintText: 'Instruksi khusus pemotongan & render AI...',
            hintStyle: const TextStyle(
              color: CfColors.textTertiary,
              fontSize: 12,
            ),
            filled: true,
            fillColor: CfColors.surfaceRaised,
            border: OutlineInputBorder(
              borderRadius: CfRadius.bMd,
              borderSide: const BorderSide(color: CfColors.border),
            ),
          ),
        ),
      ],
    );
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
            icon: const Icon(
              LucideIcons.slidersHorizontal,
              color: CfColors.brand,
              size: 20,
            ),
            tooltip: 'Pre-Export Settings',
            onPressed: _showPreExportSettingsDialog,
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
                        padding: const EdgeInsets.symmetric(
                          vertical: CfSpace.s2,
                        ),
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
                      onTap: () =>
                          setState(() => _inputMode = _InputMode.localFile),
                      child: Container(
                        padding: const EdgeInsets.symmetric(
                          vertical: CfSpace.s2,
                        ),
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
                          padding: const EdgeInsets.symmetric(
                            horizontal: 8,
                            vertical: 3,
                          ),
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
                        hintText:
                            'https://www.youtube.com/watch?v=... atau https://www.tiktok.com/@...',
                        hintStyle: const TextStyle(
                          color: CfColors.textTertiary,
                          fontSize: 12,
                        ),
                        prefixIcon: const Icon(
                          LucideIcons.globe,
                          color: CfColors.brand,
                          size: 18,
                        ),
                        suffixIcon: IconButton(
                          icon: const Icon(
                            LucideIcons.clipboard,
                            size: 16,
                            color: CfColors.textSecondary,
                          ),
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
                        hintStyle: const TextStyle(
                          color: CfColors.textTertiary,
                          fontSize: 12,
                        ),
                        prefixIcon: const Icon(
                          LucideIcons.film,
                          color: CfColors.brand,
                          size: 18,
                        ),
                        suffixIcon: IconButton(
                          icon: const Icon(
                            LucideIcons.clipboard,
                            size: 16,
                            color: CfColors.textSecondary,
                          ),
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
                  color: _confirmRights
                      ? CfColors.border
                      : CfColors.warning.withValues(alpha: 0.6),
                ),
              ),
              padding: const EdgeInsets.symmetric(
                horizontal: CfSpace.s3,
                vertical: CfSpace.s2,
              ),
              child: Row(
                children: [
                  Checkbox(
                    value: _confirmRights,
                    activeColor: CfColors.brand,
                    checkColor: Colors.black,
                    onChanged: (val) =>
                        setState(() => _confirmRights = val ?? false),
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

            // 4. Kartu Pre-Export Settings & Parameter Auto-Clipper AI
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
                    'Pre-Export Settings & Parameter AI',
                    style: TextStyle(
                      color: CfColors.textPrimary,
                      fontSize: 15,
                      fontWeight: FontWeight.bold,
                    ),
                  ),
                  const SizedBox(height: 2),
                  const Text(
                    'Configure target clips, duration, and AI preferences before rendering starts',
                    style: TextStyle(
                      color: CfColors.textSecondary,
                      fontSize: 12,
                    ),
                  ),
                  const SizedBox(height: CfSpace.s4),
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
                    [
                      '9:16 (Vertical Shorts)',
                      '1:1 (Square)',
                      '16:9 (Landscape)',
                    ],
                    (v) => setState(() => _selectedAspectRatio = v!),
                  ),
                  const SizedBox(height: CfSpace.s3),
                  _buildDropdownRow(
                    'Mode Crop',
                    _selectedCropMode,
                    ['Blur Fill', 'Center Crop', 'Face Tracking'],
                    (v) => setState(() => _selectedCropMode = v!),
                  ),
                  const Padding(
                    padding: EdgeInsets.symmetric(vertical: 14),
                    child: Divider(color: CfColors.border, height: 1),
                  ),
                  _buildPreExportFields(onStateChanged: () => setState(() {})),
                ],
              ),
            ),
            const SizedBox(height: CfSpace.s4),

            // 5. Tombol Mulai Eksekusi
            SizedBox(
              width: double.infinity,
              height: 46,
              child: ElevatedButton.icon(
                style: ElevatedButton.styleFrom(
                  backgroundColor: const Color(0xFF2563EB),
                  foregroundColor: Colors.white,
                  shape: RoundedRectangleBorder(
                    borderRadius: BorderRadius.circular(12),
                  ),
                ),
                onPressed: _isProcessing ? null : _startPipeline,
                icon: const Icon(LucideIcons.sparkles, size: 16),
                label: Text(
                  _isProcessing
                      ? 'Sedang Memproses AI...'
                      : 'Start Export & Render →',
                  style: const TextStyle(
                    fontSize: 14,
                    fontWeight: FontWeight.bold,
                  ),
                ),
              ),
            ),
            const SizedBox(height: CfSpace.s2),
            CfButton.secondary(
              label: 'Buka Modal Pre-Export Settings',
              icon: LucideIcons.slidersHorizontal,
              isFullWidth: true,
              onPressed: _isProcessing ? null : _showPreExportSettingsDialog,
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
              icon: const Icon(
                LucideIcons.chevronDown,
                size: 16,
                color: CfColors.textSecondary,
              ),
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

