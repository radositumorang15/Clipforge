// Layar Studio & Eksekusi Pipeline Otomatis ClipForge.
// Lihat DESIGN.md §5.1, §5.3 dan PRD FR-28, FR-41, FR-42.

import 'dart:async';

import 'package:file_picker/file_picker.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';
import '../../../core/network/api_client.dart';
import '../../../core/providers/clipforge_providers.dart';
import '../../../core/providers/studio_session_provider.dart';
import '../../../core/theme/cf_colors.dart';
import '../../../core/theme/cf_radius.dart';
import '../../../core/theme/cf_space.dart';
import '../../../core/widgets/cf_button.dart';
import '../../../core/widgets/cf_chip.dart';
import '../../../core/widgets/pipeline_card.dart';
import '../../../core/widgets/task_error_dialog.dart';

class StudioScreen extends ConsumerStatefulWidget {
  const StudioScreen({super.key});

  @override
  ConsumerState<StudioScreen> createState() => _StudioScreenState();
}

enum _InputMode { url, localFile }

class _StudioScreenState extends ConsumerState<StudioScreen> {
  _InputMode _inputMode = _InputMode.url;

  final TextEditingController _urlController = TextEditingController();
  final TextEditingController _localPathController = TextEditingController();

  // --- State Konfirmasi & Parameter Dasar ---
  bool _confirmRights = true;
  String _selectedLanguage = 'id (Indonesia)';
  String _selectedAspectRatio = '9:16 (Vertical Shorts)';
  String _selectedCropMode = 'Blur Fill';

  // --- State Pre-Export Settings (Dipindahkan dari Editor ke Studio) ---
  int _clipCount = 5;
  String _targetClipDuration = 'Auto (AI)';
  String _selectedNiche = 'Podcast & Talk';
  String _selectedEngine = 'v1';
  static const List<({String id, String label, String hint})> _engineOptions = [
    (id: 'v1', label: 'Standar (V1)', hint: 'Stabil, untuk semua kategori'),
    (
      id: 'v2',
      label: 'Director V2 (eksperimental)',
      hint: 'Khusus Gaming. Momen audio kuat lebih terjaga; hasil dibagi Rekomendasi & Cadangan',
    ),
  ];
  bool get _v2Applicable => _selectedNiche == 'Gaming & Stream';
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

  /// Kategori konten → menentukan cara membentuk jendela kandidat + bobot sinyal.
  static const List<({String label, String hint})> _nicheOptions = [
    (label: 'Podcast & Talk', hint: 'Batas kalimat transkrip + hook teks'),
    (label: 'Podcast Keuangan', hint: 'Seperti podcast; jaga angka/istilah'),
    (label: 'Stand-up & Komedi', hint: 'Dialog + tawa penonton'),
    (label: 'Humor & Comedy', hint: 'Punchline & tawa'),
    (label: 'Wawancara & Debat', hint: 'Kutipan kuat & adu argumen'),
    (label: 'Kuliah & Webinar', hint: 'Batas bab / langkah'),
    (label: 'Tutorial & Tech', hint: 'Penjelasan langkah demi langkah'),
    (label: 'Gaming & Stream', hint: 'Lonjakan audio & momen clutch'),
    (label: 'Epic & Clutch Plays', hint: 'Puncak energi & highlight'),
    (label: 'Action & Highlight', hint: 'Aksi cepat & gerakan kamera'),
    (label: 'Sepak Bola & Olahraga', hint: 'Peristiwa: gol/sorakan (±8s/6s)'),
    (label: 'Kartun & Anime', hint: 'Gerakan & potongan shot'),
    (label: 'Konser & Musik', hint: 'Reff lagu & sorakan'),
    (label: 'Vlog & Travel', hint: 'Estetika visual & kamera'),
    (label: 'Umum / Campuran', hint: 'Campuran sinyal ucapan + visual'),
  ];
  static const List<String> _goalOptions = [
    'Viral / FYP',
    'Best Highlights',
    'Entertainment',
    'Education',
  ];

  bool _isProcessing = false;
  String? _statusMessage;
  String? _activeJobId;
  List<Map<String, dynamic>> _jobLogs = [];
  bool _showTerminalLogs = false;
  final ScrollController _logScrollController = ScrollController();

  bool _isCancelling = false;

  /// Listener session keepAlive — ditutup di dispose (polling tetap di provider).
  ProviderSubscription<StudioSession>? _sessionSub;

  /// Rincian aktivitas tahap aktif dari backend (mis. "Mengunduh video 42% · 3.2 MB/s · sisa 0:41").
  String? _stageDetail;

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
  void initState() {
    super.initState();
    // Hydrate form dari session keepAlive (survive navigasi Editor).
    final session = ref.read(studioSessionProvider);
    _hydrateFromSession(session);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      // Listener progres background — jalan meski sempat unmount.
      _sessionSub?.close();
      _sessionSub = ref.listenManual<StudioSession>(studioSessionProvider, (
        prev,
        next,
      ) {
        if (!mounted) return;
        if (prev?.pollTick == next.pollTick &&
            prev?.isProcessing == next.isProcessing &&
            prev?.activeJobId == next.activeJobId &&
            prev?.stage == next.stage) {
          return;
        }
        _applySessionSnapshot(next);
        if (next.stage == 'failed' && prev?.stage != 'failed') {
          _showStudioFailureReport(
            error:
                next.statusMessage ??
                next.stageLabel ??
                'Pipeline Studio gagal.',
            stage: _failedStageName(),
          );
        }
        // Notifikasi selesai ditangani StudioJobOverlayHost (global) —
        // agar tetap muncul saat user di Review/Editor.
      });
      // Bila session sudah memproses, cukup apply; else cek backend.
      final s = ref.read(studioSessionProvider);
      if (s.isProcessing && s.activeJobId != null) {
        _applySessionSnapshot(s);
      } else {
        _checkForActiveJob();
      }
    });
  }

  @override
  void deactivate() {
    // Persist form sebelum unmount (ref masih valid di sini).
    try {
      _persistFormToSession();
    } catch (_) {}
    super.deactivate();
  }

  @override
  void dispose() {
    // Jangan hentikan polling — itu milik studioSessionProvider (survive navigasi).
    _sessionSub?.close();
    _sessionSub = null;
    _urlController.dispose();
    _localPathController.dispose();
    _audienceController.dispose();
    _customPromptController.dispose();
    _logScrollController.dispose();
    super.dispose();
  }

  void _hydrateFromSession(StudioSession s) {
    _clipCount = s.clipCount;
    _targetClipDuration = s.targetClipDuration;
    _selectedNiche = s.selectedNiche;
    _selectedEngine = s.selectedEngine;
    _selectedVideoGoal = s.selectedVideoGoal;
    _selectedLanguage = s.selectedLanguage;
    _selectedAspectRatio = s.selectedAspectRatio;
    _selectedCropMode = s.selectedCropMode;
    _confirmRights = s.confirmRights;
    _inputMode = s.inputModeIsUrl ? _InputMode.url : _InputMode.localFile;
    if (s.urlText.isNotEmpty) _urlController.text = s.urlText;
    if (s.localPathText.isNotEmpty) {
      _localPathController.text = s.localPathText;
    }
    if (s.audience.isNotEmpty) _audienceController.text = s.audience;
    if (s.customPrompt.isNotEmpty) {
      _customPromptController.text = s.customPrompt;
    }
    _isProcessing = s.isProcessing;
    _isCancelling = s.isCancelling;
    _activeJobId = s.activeJobId;
    _jobLogs = List<Map<String, dynamic>>.from(s.logs);
    _statusMessage = s.statusMessage;
    if (s.isProcessing || s.stage == 'done' || s.stage == 'failed') {
      _updateStageUI(s.stage, s.progress, s.stageLabel);
    }
  }

  void _persistFormToSession() {
    ref
        .read(studioSessionProvider.notifier)
        .persistForm(
          clipCount: _clipCount,
          targetClipDuration: _targetClipDuration,
          selectedNiche: _selectedNiche,
          selectedEngine: _selectedEngine,
          selectedVideoGoal: _selectedVideoGoal,
          selectedLanguage: _selectedLanguage,
          selectedAspectRatio: _selectedAspectRatio,
          selectedCropMode: _selectedCropMode,
          audience: _audienceController.text.trim(),
          customPrompt: _customPromptController.text.trim(),
          inputModeIsUrl: _inputMode == _InputMode.url,
          urlText: _urlController.text.trim(),
          localPathText: _localPathController.text.trim(),
          confirmRights: _confirmRights,
        );
  }

  void _applySessionSnapshot(StudioSession s) {
    setState(() {
      _clipCount = s.clipCount;
      if (s.targetClipDuration.isNotEmpty) {
        _targetClipDuration = s.targetClipDuration;
      }
      if (s.selectedNiche.isNotEmpty) {
        _selectedNiche = _resolveNicheLabel(s.selectedNiche);
      }
      if (s.selectedVideoGoal.isNotEmpty) {
        _selectedVideoGoal = s.selectedVideoGoal;
      }
      _isProcessing = s.isProcessing;
      _isCancelling = s.isCancelling;
      _activeJobId = s.activeJobId;
      if (s.logs.isNotEmpty) {
        _jobLogs = List<Map<String, dynamic>>.from(s.logs);
      }
      _updateStageUI(s.stage, s.progress, s.stageLabel ?? s.statusMessage);
    });
    _scrollToBottomLogs();
  }

  /// Samakan label Studio dengan id snake_case dari backend (`podcast_talk`, dll).
  static String _resolveNicheLabel(String raw) {
    final exact = _nicheOptions
        .where((n) => n.label == raw)
        .map((n) => n.label);
    if (exact.isNotEmpty) return exact.first;
    final key = raw.trim().toLowerCase().replaceAll(RegExp(r'[\s&]+'), '_');
    const map = {
      'podcast_talk': 'Podcast & Talk',
      'podcast_finance': 'Podcast Keuangan',
      'standup': 'Stand-up & Komedi',
      'stand_up': 'Stand-up & Komedi',
      'humor': 'Humor & Comedy',
      'humor_comedy': 'Humor & Comedy',
      'interview_debate': 'Wawancara & Debat',
      'lecture': 'Kuliah & Webinar',
      'tutorial_tech': 'Tutorial & Tech',
      'gaming': 'Gaming & Stream',
      'epic_clutch': 'Epic & Clutch Plays',
      'epic_clutch_plays': 'Epic & Clutch Plays',
      'action_highlight': 'Action & Highlight',
      'sports': 'Sepak Bola & Olahraga',
      'cartoon': 'Kartun & Anime',
      'concert': 'Konser & Musik',
      'vlog': 'Vlog & Travel',
      'general': 'Umum / Campuran',
    };
    return map[key] ??
        _nicheOptions
            .where(
              (n) => key.contains(
                n.label.split(RegExp(r'[\s&/]+')).first.toLowerCase(),
              ),
            )
            .map((n) => n.label)
            .firstOrNull ??
        raw;
  }

  void _scrollToBottomLogs() {
    if (!_logScrollController.hasClients) return;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (_logScrollController.hasClients) {
        _logScrollController.animateTo(
          _logScrollController.position.maxScrollExtent,
          duration: const Duration(milliseconds: 200),
          curve: Curves.easeOut,
        );
      }
    });
  }

  /// Rentang progres keseluruhan backend per kartu (ingest 0-50%, transkripsi 50-70%, analisis 70-100%).
  static const Map<String, (double, double)> _stageRanges = {
    'ingest': (0.0, 0.5),
    'transcribe': (0.5, 0.7),
    'analyze': (0.7, 1.0),
  };

  double _localProgress(String stage, double overall) {
    final r = _stageRanges[stage];
    if (r == null) return overall.clamp(0.0, 1.0);
    return ((overall - r.$1) / (r.$2 - r.$1)).clamp(0.0, 1.0);
  }

  void _setCards(List<CfStatusType> s, List<double> p) {
    _ingestStatus = s[0];
    _transcribeStatus = s[1];
    _analyzeStatus = s[2];
    _renderStatus = s[3];
    _ingestProgress = p[0];
    _transcribeProgress = p[1];
    _analyzeProgress = p[2];
    _renderProgress = p[3];
  }

  /// Memperbarui visualisasi kartu 4 tahap pipeline berdasarkan stage & progress backend
  void _updateStageUI(String stage, double progress, String? stageLabel) {
    const d = CfStatusType.done;
    const q = CfStatusType.queued;
    const r = CfStatusType.running;
    switch (stage) {
      case 'transcribe':
        _setCards(
          [d, r, q, q],
          [1, _localProgress('transcribe', progress), 0, 0],
        );
        _stageDetail = stageLabel;
        break;
      case 'analyze':
      case 'scoring':
        _setCards([d, d, r, q], [1, 1, _localProgress('analyze', progress), 0]);
        _stageDetail = stageLabel;
        break;
      case 'render':
        _setCards([d, d, d, r], [1, 1, 1, progress.clamp(0.0, 1.0)]);
        _stageDetail = stageLabel;
        break;
      case 'done':
        _setCards([d, d, d, d], [1, 1, 1, 1]);
        _stageDetail = null;
        break;
      case 'failed':
      case 'cancelled':
        final mark = stage == 'failed'
            ? CfStatusType.failed
            : CfStatusType.cancelled;
        if (_renderStatus == r) {
          _renderStatus = mark;
        } else if (_analyzeStatus == r) {
          _analyzeStatus = mark;
        } else if (_transcribeStatus == r) {
          _transcribeStatus = mark;
        } else {
          _ingestStatus = mark;
        }
        _stageDetail = null;
        break;
      default:
        _setCards([r, q, q, q], [_localProgress('ingest', progress), 0, 0, 0]);
        _stageDetail = stageLabel;
    }
    if (stageLabel != null && stageLabel.isNotEmpty) {
      _statusMessage = stageLabel;
    }
  }

  /// Memeriksa ke backend apakah ada background job yang sedang berjalan.
  /// Polling & form persist di [studioSessionProvider] agar survive navigasi.
  Future<void> _checkForActiveJob() async {
    try {
      await ref.read(studioSessionProvider.notifier).restoreActiveJob();
      if (!mounted) return;
      final s = ref.read(studioSessionProvider);
      if (s.isProcessing || s.activeJobId != null) {
        _applySessionSnapshot(s);
        // Sync controller teks dari options yang sudah di-apply ke session.
        if (s.audience.isNotEmpty) _audienceController.text = s.audience;
        if (s.customPrompt.isNotEmpty) {
          _customPromptController.text = s.customPrompt;
        }
        if (s.selectedLanguage.isNotEmpty) {
          _selectedLanguage = s.selectedLanguage;
        }
        if (s.selectedAspectRatio.isNotEmpty) {
          _selectedAspectRatio = s.selectedAspectRatio;
        }
        if (s.selectedCropMode.isNotEmpty) {
          _selectedCropMode = s.selectedCropMode;
        }
      }
    } catch (_) {
      // Abaikan bila backend belum merespons saat inisialisasi awal
    }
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

    _persistFormToSession();
    final initialLogs = [
      {
        'timestamp': DateTime.now().toIso8601String(),
        'stage': 'INGEST',
        'message': 'Mendaftarkan job ke backend ClipForge...',
      },
    ];
    setState(() {
      _isProcessing = true;
      _isCancelling = false;
      _shownFailureSignature = null;
      _statusMessage = 'Menghubungi backend ClipForge...';
      _stageDetail = null;
      _setCards(
        [
          CfStatusType.running,
          CfStatusType.queued,
          CfStatusType.queued,
          CfStatusType.queued,
        ],
        [0, 0, 0, 0],
      );
      _jobLogs = initialLogs;
    });
    ref
        .read(studioSessionProvider.notifier)
        .markProcessing(
          jobId: null,
          statusMessage: 'Menghubungi backend ClipForge...',
          logs: initialLogs,
        );

    try {
      final apiClient = ref.read(apiClientProvider);

      final response = await apiClient.post(
        '/sources',
        data: {
          'path': targetPath,
          'options': {
            'language': _selectedLanguage.toLowerCase().contains('auto')
                ? 'auto'
                : (_selectedLanguage.startsWith('id') ? 'id' : 'en'),
            'aspect_ratio': _selectedAspectRatio.startsWith('9:16')
                ? '9:16'
                : _selectedAspectRatio.startsWith('1:1')
                ? '1:1'
                : '16:9',
            'crop_mode': _selectedCropMode.toLowerCase().replaceAll(' ', '_'),
            // Hanya kirim target_clip_count: clip_count adalah alias serde yang sama;
            // mengirim keduanya memicu 422 (duplicate field).
            'target_clip_count': _clipCount,
            'target_duration': _targetClipDuration,
            'niche': _selectedNiche,
            'selection_engine': (_selectedEngine == 'v2' && _v2Applicable) ? 'v2' : 'v1',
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

      // sourceId disimpan di studioSession saja — jangan timpa proyek yang
      // sedang diedit di Review/Editor. User adopt via "Buka Review".

      if (jobId != null) {
        final currentJobId = jobId;
        final queuedLogs = [
          ..._jobLogs,
          {
            'timestamp': DateTime.now().toIso8601String(),
            'stage': 'QUEUE',
            'message':
                'Job berhasil didaftarkan di antrean PostgreSQL (ID: $currentJobId). Memulai pemantauan...',
          },
        ];
        setState(() {
          _activeJobId = currentJobId;
          _statusMessage =
              'Job terdaftar di antrean PostgreSQL (ID: ${currentJobId.length >= 8 ? currentJobId.substring(0, 8) : currentJobId})...';
          _jobLogs = queuedLogs;
        });
        _scrollToBottomLogs();
        ref
            .read(studioSessionProvider.notifier)
            .markProcessing(
              jobId: currentJobId,
              sourceId: sourceId,
              statusMessage: _statusMessage,
              logs: queuedLogs,
              stage: 'ingest',
              progress: 0.05,
            );
        // Poll di provider — tetap hidup meski pindah ke Editor.
        unawaited(
          ref.read(studioSessionProvider.notifier).watchJob(currentJobId),
        );
      }
    } catch (e) {
      final errText = e is ApiException ? e.message : e.toString();
      setState(() {
        _isProcessing = false;
        _activeJobId = null;
        _ingestStatus = CfStatusType.failed;
        _transcribeStatus = CfStatusType.queued;
        _analyzeStatus = CfStatusType.queued;
        _statusMessage = 'Error: $errText';
        _jobLogs.add({
          'timestamp': DateTime.now().toIso8601String(),
          'stage': 'ERROR',
          'message': 'Gagal memulai pipeline: $errText',
        });
      });
      _showStudioFailureReport(error: e, stage: 'Ingest / Mulai Pipeline');
      ref
          .read(studioSessionProvider.notifier)
          .markIdle(
            stage: 'failed',
            progress: 0,
            stageLabel: errText,
            statusMessage: 'Error: $errText',
            logs: _jobLogs,
            emitCompletion: true,
          );
      _scrollToBottomLogs();
    }
  }

  String? _shownFailureSignature;
  bool _failureDialogOpen = false;

  String _failedStageName() {
    if (_renderStatus == CfStatusType.failed) return 'Render Klip';
    if (_analyzeStatus == CfStatusType.failed) return 'Analisis & Scoring AI';
    if (_transcribeStatus == CfStatusType.failed) return 'Transkrip Audio';
    return 'Ingest / Download Media';
  }

  void _showStudioFailureReport({
    required Object error,
    required String stage,
  }) {
    if (!mounted || _failureDialogOpen) return;
    final itemLabel = _inputMode == _InputMode.url
        ? (_urlController.text.trim().isNotEmpty
              ? _urlController.text.trim()
              : 'URL Studio')
        : (_localPathController.text.trim().isNotEmpty
              ? _localPathController.text.trim()
              : 'Video Lokal Studio');
    final sig = '$itemLabel|$error';
    if (_shownFailureSignature == sig) return;
    _shownFailureSignature = sig;
    _failureDialogOpen = true;
    unawaited(
      showTaskFailureDialog(
        context,
        report: TaskFailureReport.fromException(
          whatFailed: 'Proses Pipeline Studio Gagal',
          clipLabel: itemLabel,
          stage: stage,
          error: error,
          previousPreviewSafe: false,
        ),
        onRetry: _isProcessing ? null : _startPipeline,
      ).whenComplete(() {
        _failureDialogOpen = false;
      }),
    );
  }

  /// ScaffoldMessenger berada di root, jadi snackbar Studio harus ditutup sebelum pindah layar.
  void _openReview() {
    ScaffoldMessenger.of(context).hideCurrentSnackBar();
    // Pastikan Review membuka source job ini (bukan proyek lain yang sedang diedit).
    final sid = ref.read(studioSessionProvider).sourceId;
    if (sid != null) {
      ref.read(activeSourceIdProvider.notifier).setSourceId(sid);
    }
    context.go('/review');
  }

  /// Batalkan job aktif: backend menghentikan yt-dlp / FFmpeg / Whisper yang sedang berjalan.
  Future<void> _cancelJob() async {
    final jobId = _activeJobId;
    if (jobId == null || _isCancelling) return;
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        backgroundColor: CfColors.surface,
        title: const Text(
          'Batalkan proses?',
          style: TextStyle(color: CfColors.textPrimary),
        ),
        content: const Text(
          'Unduhan, transkripsi, dan analisis yang sedang berjalan akan dihentikan. '
          'Bagian unduhan yang sudah selesai disimpan, jadi memulai ulang tautan yang sama akan melanjutkannya.',
          style: TextStyle(color: CfColors.textSecondary, fontSize: 13),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(ctx, false),
            child: const Text('Lanjutkan proses'),
          ),
          FilledButton(
            style: FilledButton.styleFrom(backgroundColor: CfColors.error),
            onPressed: () => Navigator.pop(ctx, true),
            child: const Text('Ya, batalkan'),
          ),
        ],
      ),
    );
    if (confirmed != true || !mounted) return;

    setState(() {
      _isCancelling = true;
      _statusMessage = 'Menghentikan proses...';
    });
    try {
      await ref.read(studioSessionProvider.notifier).cancelActiveJob();
      // Polling di provider akan melihat state 'cancelled' dan merapikan UI.
    } catch (e) {
      if (!mounted) return;
      final msg = e is ApiException ? e.message : e.toString();
      setState(() {
        _isCancelling = false;
        _statusMessage = 'Gagal membatalkan: $msg';
      });
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          backgroundColor: CfColors.error,
          content: Text('Gagal membatalkan: $msg'),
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
                            _persistFormToSession();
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
  Widget _buildPreExportFields({
    required VoidCallback onStateChanged,
    bool enabled = true,
  }) {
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
                color: active
                    ? Colors.white
                    : (enabled ? CfColors.textPrimary : CfColors.textTertiary),
                fontSize: 12,
                fontWeight: FontWeight.w600,
              ),
              onSelected: enabled
                  ? (_) {
                      _clipCount = c;
                      onStateChanged();
                    }
                  : null,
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
              onTap: enabled
                  ? () {
                      _targetClipDuration = d['id']!;
                      onStateChanged();
                    }
                  : null,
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
                    color: active ? const Color(0xFF3B82F6) : CfColors.border,
                  ),
                ),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Text(
                      d['id']!,
                      style: TextStyle(
                        color: enabled
                            ? CfColors.textPrimary
                            : CfColors.textTertiary,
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

        // 3. NICHE / TOPIC — menentukan cara membentuk jendela kandidat + bobot sinyal
        Row(
          mainAxisAlignment: MainAxisAlignment.spaceBetween,
          children: [
            const Text(
              'KATEGORI KONTEN',
              style: TextStyle(
                color: CfColors.textTertiary,
                fontSize: 11,
                fontWeight: FontWeight.bold,
                letterSpacing: 0.8,
              ),
            ),
            TextButton(
              onPressed: enabled
                  ? () {
                      _selectedNiche = 'Podcast & Talk';
                      onStateChanged();
                    }
                  : null,
              child: Text(
                'Reset',
                style: TextStyle(
                  color: enabled
                      ? const Color(0xFF22D3EE)
                      : CfColors.textTertiary,
                  fontSize: 11,
                ),
              ),
            ),
          ],
        ),
        const SizedBox(height: 4),
        Text(
          _nicheOptions
                  .where((n) => n.label == _selectedNiche)
                  .map((n) => n.hint)
                  .firstOrNull ??
              'Pilih kategori agar algoritma memakai sinyal yang tepat',
          style: TextStyle(
            color: enabled ? CfColors.textSecondary : CfColors.textTertiary,
            fontSize: 11,
            height: 1.35,
          ),
        ),
        const SizedBox(height: 8),
        Wrap(
          spacing: 8,
          runSpacing: 8,
          children: _nicheOptions.map((n) {
            final active = _selectedNiche == n.label;
            return ChoiceChip(
              label: Text(n.label),
              selected: active,
              selectedColor: const Color(0xFF2563EB),
              backgroundColor: CfColors.surfaceRaised,
              labelStyle: TextStyle(
                color: active
                    ? Colors.white
                    : (enabled ? CfColors.textPrimary : CfColors.textTertiary),
                fontSize: 12,
                fontWeight: FontWeight.w500,
              ),
              onSelected: enabled
                  ? (_) {
                      _selectedNiche = n.label;
                      onStateChanged();
                    }
                  : null,
            );
          }).toList(),
        ),
        const SizedBox(height: 16),
        const Text(
          'ENGINE SELEKSI',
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
          children: _engineOptions.map((e) {
            final active = _selectedEngine == e.id;
            return ChoiceChip(
              label: Text(e.label),
              selected: active,
              selectedColor: const Color(0xFF2563EB),
              backgroundColor: CfColors.surfaceRaised,
              labelStyle: TextStyle(
                color: active
                    ? Colors.white
                    : (enabled ? CfColors.textPrimary : CfColors.textTertiary),
                fontSize: 12,
                fontWeight: FontWeight.w500,
              ),
              onSelected: enabled
                  ? (_) {
                      _selectedEngine = e.id;
                      onStateChanged();
                    }
                  : null,
            );
          }).toList(),
        ),
        const SizedBox(height: 4),
        Text(
          _selectedEngine == 'v2' && !_v2Applicable
              ? 'V2 hanya aktif untuk Gaming & Stream. Kategori lain otomatis memakai V1.'
              : _engineOptions.firstWhere((e) => e.id == _selectedEngine).hint,
          style: TextStyle(
            color: enabled ? CfColors.textSecondary : CfColors.textTertiary,
            fontSize: 11,
            height: 1.35,
          ),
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
              onPressed: enabled
                  ? () {
                      _selectedVideoGoal = 'Viral / FYP';
                      onStateChanged();
                    }
                  : null,
              child: Text(
                'Reset',
                style: TextStyle(
                  color: enabled
                      ? const Color(0xFF22D3EE)
                      : CfColors.textTertiary,
                  fontSize: 11,
                ),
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
                color: active
                    ? Colors.white
                    : (enabled ? CfColors.textPrimary : CfColors.textTertiary),
                fontSize: 12,
                fontWeight: FontWeight.w500,
              ),
              onSelected: enabled
                  ? (_) {
                      _selectedVideoGoal = g;
                      onStateChanged();
                    }
                  : null,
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
          readOnly: !enabled,
          style: TextStyle(
            color: enabled ? CfColors.textPrimary : CfColors.textSecondary,
            fontSize: 13,
          ),
          decoration: InputDecoration(
            hintText: 'Type target audience (e.g. Gen Z Gamers, TikTok)',
            hintStyle: const TextStyle(
              color: CfColors.textTertiary,
              fontSize: 12,
            ),
            filled: true,
            fillColor: enabled
                ? CfColors.surfaceRaised
                : CfColors.surfaceRaised.withValues(alpha: 0.5),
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
          readOnly: !enabled,
          maxLines: 2,
          style: TextStyle(
            color: enabled ? CfColors.textPrimary : CfColors.textSecondary,
            fontSize: 13,
          ),
          decoration: InputDecoration(
            hintText: 'Instruksi khusus pemotongan & render AI...',
            hintStyle: const TextStyle(
              color: CfColors.textTertiary,
              fontSize: 12,
            ),
            filled: true,
            fillColor: enabled
                ? CfColors.surfaceRaised
                : CfColors.surfaceRaised.withValues(alpha: 0.5),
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

    return Stack(
      fit: StackFit.expand,
      children: [
        Scaffold(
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
                // Banner Peringatan & Kunci Input saat Pipeline Sedang Berjalan
                if (_isProcessing) ...[
                  Container(
                    margin: const EdgeInsets.only(bottom: CfSpace.s4),
                    padding: const EdgeInsets.all(CfSpace.s3),
                    decoration: BoxDecoration(
                      color: const Color(0xFFF59E0B).withValues(alpha: 0.12),
                      borderRadius: CfRadius.bLg,
                      border: Border.all(
                        color: const Color(0xFFF59E0B).withValues(alpha: 0.6),
                        width: 1.5,
                      ),
                    ),
                    child: Row(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Container(
                          padding: const EdgeInsets.all(8),
                          decoration: BoxDecoration(
                            color: const Color(
                              0xFFF59E0B,
                            ).withValues(alpha: 0.2),
                            shape: BoxShape.circle,
                          ),
                          child: const Icon(
                            LucideIcons.lock,
                            color: Color(0xFFF59E0B),
                            size: 18,
                          ),
                        ),
                        const SizedBox(width: CfSpace.s3),
                        Expanded(
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Row(
                                children: [
                                  const Text(
                                    'Pipeline Sedang Berjalan',
                                    style: TextStyle(
                                      color: Color(0xFFF59E0B),
                                      fontSize: 13,
                                      fontWeight: FontWeight.bold,
                                    ),
                                  ),
                                  if (_activeJobId != null) ...[
                                    const SizedBox(width: 8),
                                    Container(
                                      padding: const EdgeInsets.symmetric(
                                        horizontal: 6,
                                        vertical: 2,
                                      ),
                                      decoration: BoxDecoration(
                                        color: Colors.black.withValues(
                                          alpha: 0.35,
                                        ),
                                        borderRadius: CfRadius.bPill,
                                      ),
                                      child: Text(
                                        'Job: ${_activeJobId!.length >= 8 ? _activeJobId!.substring(0, 8) : _activeJobId}',
                                        style: const TextStyle(
                                          color: Color(0xFFFCD34D),
                                          fontSize: 10,
                                          fontFamily: 'monospace',
                                          fontWeight: FontWeight.w600,
                                        ),
                                      ),
                                    ),
                                  ],
                                ],
                              ),
                              const SizedBox(height: 3),
                              const Text(
                                'Form input dikunci agar tautan aktif dan parameter AI tidak tertimpa sampai proses selesai. Pantau progres tahapan dan terminal log di bawah, atau batalkan kapan saja.',
                                style: TextStyle(
                                  color: CfColors.textSecondary,
                                  fontSize: 11.5,
                                  height: 1.3,
                                ),
                              ),
                            ],
                          ),
                        ),
                        if (_activeJobId != null)
                          TextButton.icon(
                            onPressed: _isCancelling ? null : _cancelJob,
                            style: TextButton.styleFrom(
                              foregroundColor: CfColors.error,
                            ),
                            icon: const Icon(LucideIcons.squareX, size: 14),
                            label: Text(
                              _isCancelling ? 'Menghentikan...' : 'Batalkan',
                            ),
                          ),
                      ],
                    ),
                  ),
                ],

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
                          onTap: _isProcessing
                              ? null
                              : () =>
                                    setState(() => _inputMode = _InputMode.url),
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
                          onTap: _isProcessing
                              ? null
                              : () => setState(
                                  () => _inputMode = _InputMode.localFile,
                                ),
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
                          readOnly: _isProcessing,
                          style: TextStyle(
                            color: _isProcessing
                                ? CfColors.textSecondary
                                : CfColors.textPrimary,
                            fontSize: 13,
                            fontFamily: 'monospace',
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
                              onPressed: _isProcessing
                                  ? null
                                  : _pasteFromClipboard,
                            ),
                            filled: true,
                            fillColor: _isProcessing
                                ? CfColors.surfaceRaised.withValues(alpha: 0.5)
                                : CfColors.surfaceRaised,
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
                          readOnly: _isProcessing,
                          style: TextStyle(
                            color: _isProcessing
                                ? CfColors.textSecondary
                                : CfColors.textPrimary,
                            fontSize: 13,
                            fontFamily: 'monospace',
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
                            suffixIcon: Row(
                              mainAxisSize: MainAxisSize.min,
                              children: [
                                IconButton(
                                  icon: const Icon(
                                    LucideIcons.folderOpen,
                                    size: 16,
                                    color: CfColors.brand,
                                  ),
                                  tooltip: 'Pilih file video lokal',
                                  onPressed: _isProcessing
                                      ? null
                                      : () async {
                                          final picked = await FilePicker.pickFiles(
                                            type: FileType.video,
                                          );
                                          final path = picked.isNotEmpty ? picked.first.path : null;
                                          if (path != null && path.isNotEmpty && mounted) {
                                            setState(() => _localPathController.text = path);
                                          }
                                        },
                                ),
                                IconButton(
                                  icon: const Icon(
                                    LucideIcons.clipboard,
                                    size: 16,
                                    color: CfColors.textSecondary,
                                  ),
                                  tooltip: 'Tempel path',
                                  onPressed: _isProcessing
                                      ? null
                                      : _pasteFromClipboard,
                                ),
                              ],
                            ),
                            filled: true,
                            fillColor: _isProcessing
                                ? CfColors.surfaceRaised.withValues(alpha: 0.5)
                                : CfColors.surfaceRaised,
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
                        onChanged: _isProcessing
                            ? null
                            : (val) =>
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
                        enabled: !_isProcessing,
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
                        enabled: !_isProcessing,
                      ),
                      const SizedBox(height: CfSpace.s3),
                      const Text(
                        'MODE LAYOUT DEFAULT',
                        style: TextStyle(
                          color: CfColors.textTertiary,
                          fontSize: 11,
                          fontWeight: FontWeight.bold,
                          letterSpacing: 0.8,
                        ),
                      ),
                      const SizedBox(height: 8),
                      Row(
                        children: [
                          for (final item in const [
                            (
                              id: 'Blur Fill',
                              title: 'Blur Fill',
                              sub: 'Video utuh + latar blur',
                              icon: Icons.blur_on_rounded,
                            ),
                            (
                              id: 'Center Crop',
                              title: 'Center Crop',
                              sub: 'Penuh 9:16 di tengah',
                              icon: Icons.crop_portrait_rounded,
                            ),
                            (
                              id: 'Face Tracking',
                              title: 'Ikuti Pembicara',
                              sub: 'Auto-frame ke wajah aktif',
                              icon: Icons.face_retouching_natural_rounded,
                            ),
                          ])
                            Expanded(
                              child: Padding(
                                padding: EdgeInsets.only(
                                  right: item.id == 'Face Tracking' ? 0 : 8,
                                ),
                                child: InkWell(
                                  onTap: _isProcessing
                                      ? null
                                      : () {
                                          setState(() => _selectedCropMode = item.id);
                                          _persistFormToSession();
                                        },
                                  borderRadius: CfRadius.bMd,
                                  child: AnimatedContainer(
                                    duration: const Duration(milliseconds: 140),
                                    padding: const EdgeInsets.all(10),
                                    decoration: BoxDecoration(
                                      color: _selectedCropMode == item.id
                                          ? const Color(0xFF2563EB).withValues(alpha: 0.14)
                                          : CfColors.surfaceRaised,
                                      borderRadius: CfRadius.bMd,
                                      border: Border.all(
                                        color: _selectedCropMode == item.id
                                            ? const Color(0xFF3B82F6)
                                            : Colors.white.withValues(alpha: 0.07),
                                      ),
                                    ),
                                    child: Column(
                                      crossAxisAlignment: CrossAxisAlignment.start,
                                      children: [
                                        Icon(
                                          item.icon,
                                          size: 16,
                                          color: _selectedCropMode == item.id
                                              ? const Color(0xFF60A5FA)
                                              : CfColors.textSecondary,
                                        ),
                                        const SizedBox(height: 6),
                                        Text(
                                          item.title,
                                          maxLines: 1,
                                          overflow: TextOverflow.ellipsis,
                                          style: TextStyle(
                                            fontSize: 12,
                                            fontWeight: FontWeight.w700,
                                            color: _selectedCropMode == item.id
                                                ? Colors.white
                                                : CfColors.textPrimary,
                                          ),
                                        ),
                                        const SizedBox(height: 2),
                                        Text(
                                          item.sub,
                                          maxLines: 1,
                                          overflow: TextOverflow.ellipsis,
                                          style: const TextStyle(
                                            fontSize: 10,
                                            color: CfColors.textTertiary,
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
                      const Padding(
                        padding: EdgeInsets.symmetric(vertical: 14),
                        child: Divider(color: CfColors.border, height: 1),
                      ),
                      _buildPreExportFields(
                        onStateChanged: () {
                          setState(() {});
                          _persistFormToSession();
                        },
                        enabled: !_isProcessing,
                      ),
                    ],
                  ),
                ),
                const SizedBox(height: CfSpace.s4),

                // 5. Tombol Mulai Eksekusi
                if (_isProcessing) ...[
                  _buildCancelButton(),
                ] else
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
                  onPressed: _isProcessing
                      ? null
                      : _showPreExportSettingsDialog,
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
                for (final (stage, status, progress) in [
                  (PipelineStage.ingest, _ingestStatus, _ingestProgress),
                  (
                    PipelineStage.transcribe,
                    _transcribeStatus,
                    _transcribeProgress,
                  ),
                  (PipelineStage.analyze, _analyzeStatus, _analyzeProgress),
                  (PipelineStage.render, _renderStatus, _renderProgress),
                ]) ...[
                  PipelineCard(
                    stage: stage,
                    status: status,
                    progress: progress,
                    detail: status == CfStatusType.running
                        ? _stageDetail
                        : null,
                    errorMessage: status == CfStatusType.failed
                        ? _statusMessage
                        : null,
                    onCancel:
                        status == CfStatusType.running &&
                            _activeJobId != null &&
                            !_isCancelling
                        ? _cancelJob
                        : null,
                  ),
                  if (stage != PipelineStage.render)
                    const SizedBox(height: CfSpace.s3),
                ],
                const SizedBox(height: CfSpace.s4),

                // 7. Live Terminal & Backend Logs
                _buildTerminalLogConsole(),
                const SizedBox(height: CfSpace.s5),

                CfButton.secondary(
                  label: 'Buka Hasil di Layar Review',
                  icon: LucideIcons.checkSquare,
                  isFullWidth: true,
                  onPressed: _openReview,
                ),
              ],
            ),
          ),
        ),
        // Chip pipeline dipindah ke StudioJobOverlayHost (global) agar
        // tetap terlihat di Review/Editor saat download berjalan.
      ],
    );
  }

  Widget _buildTerminalLogConsole() {
    return Container(
      decoration: BoxDecoration(
        color: const Color(0xFF0D1117),
        borderRadius: CfRadius.bLg,
        border: Border.all(color: CfColors.border),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Container(
            padding: const EdgeInsets.symmetric(
              horizontal: CfSpace.s3,
              vertical: CfSpace.s2,
            ),
            decoration: BoxDecoration(
              color: const Color(0xFF161B22),
              borderRadius: const BorderRadius.vertical(
                top: Radius.circular(12),
              ),
              border: Border(
                bottom: BorderSide(
                  color: CfColors.border.withValues(alpha: 0.5),
                ),
              ),
            ),
            child: Row(
              children: [
                const Icon(
                  LucideIcons.terminal,
                  size: 16,
                  color: CfColors.brand,
                ),
                const SizedBox(width: 8),
                const Text(
                  'Live Backend & Pipeline Logs',
                  style: TextStyle(
                    color: CfColors.textPrimary,
                    fontSize: 12,
                    fontWeight: FontWeight.bold,
                  ),
                ),
                const SizedBox(width: 8),
                if (_isProcessing)
                  Container(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 6,
                      vertical: 2,
                    ),
                    decoration: BoxDecoration(
                      color: CfColors.brand.withValues(alpha: 0.15),
                      borderRadius: CfRadius.bPill,
                      border: Border.all(
                        color: CfColors.brand.withValues(alpha: 0.5),
                      ),
                    ),
                    child: const Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        SizedBox(
                          width: 6,
                          height: 6,
                          child: CircularProgressIndicator(
                            strokeWidth: 1.5,
                            color: CfColors.brand,
                          ),
                        ),
                        SizedBox(width: 5),
                        Text(
                          'LIVE',
                          style: TextStyle(
                            color: CfColors.brand,
                            fontSize: 9,
                            fontWeight: FontWeight.bold,
                          ),
                        ),
                      ],
                    ),
                  ),
                const Spacer(),
                Container(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 6,
                    vertical: 2,
                  ),
                  decoration: BoxDecoration(
                    color: Colors.white.withValues(alpha: 0.05),
                    borderRadius: CfRadius.bPill,
                  ),
                  child: Text(
                    '${_jobLogs.length} entri',
                    style: const TextStyle(
                      color: CfColors.textTertiary,
                      fontSize: 10,
                    ),
                  ),
                ),
                const SizedBox(width: 6),
                IconButton(
                  icon: Icon(
                    _showTerminalLogs
                        ? LucideIcons.chevronUp
                        : LucideIcons.chevronDown,
                    size: 16,
                    color: CfColors.textSecondary,
                  ),
                  tooltip: _showTerminalLogs
                      ? 'Sembunyikan Log'
                      : 'Tampilkan Log',
                  onPressed: () =>
                      setState(() => _showTerminalLogs = !_showTerminalLogs),
                  visualDensity: VisualDensity.compact,
                  padding: EdgeInsets.zero,
                  constraints: const BoxConstraints(),
                ),
              ],
            ),
          ),
          if (_showTerminalLogs)
            Container(
              height: 190,
              padding: const EdgeInsets.all(CfSpace.s3),
              child: _jobLogs.isEmpty
                  ? Center(
                      child: Text(
                        _isProcessing
                            ? 'Menunggu entri log pertama dari pipeline worker...'
                            : 'Belum ada log aktif. Mulai pipeline untuk melihat eksekusi real-time.',
                        style: const TextStyle(
                          color: CfColors.textTertiary,
                          fontSize: 11,
                          fontFamily: 'monospace',
                        ),
                      ),
                    )
                  : ListView.builder(
                      controller: _logScrollController,
                      itemCount: _jobLogs.length,
                      itemBuilder: (ctx, idx) {
                        final entry = _jobLogs[idx];
                        final ts = entry['timestamp'] as String? ?? '';
                        final timeOnly = ts.length >= 19
                            ? ts.substring(11, 19)
                            : ts;
                        final stage = (entry['stage'] as String? ?? 'info')
                            .toUpperCase();
                        final msg = entry['message'] as String? ?? '';

                        Color stageColor = CfColors.brand;
                        if (stage.contains('ERROR') || stage.contains('FAIL')) {
                          stageColor = CfColors.error;
                        } else if (stage.contains('TRANSCRIBE')) {
                          stageColor = const Color(0xFFA855F7);
                        } else if (stage.contains('ANALYZE')) {
                          stageColor = const Color(0xFF38BDF8);
                        } else if (stage.contains('RENDER')) {
                          stageColor = const Color(0xFFF59E0B);
                        }

                        return Padding(
                          padding: const EdgeInsets.only(bottom: 6),
                          child: Row(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              if (timeOnly.isNotEmpty) ...[
                                Text(
                                  '[$timeOnly]',
                                  style: const TextStyle(
                                    color: Color(0xFF6B7280),
                                    fontSize: 11,
                                    fontFamily: 'monospace',
                                  ),
                                ),
                                const SizedBox(width: 6),
                              ],
                              Container(
                                padding: const EdgeInsets.symmetric(
                                  horizontal: 4,
                                  vertical: 1,
                                ),
                                decoration: BoxDecoration(
                                  color: stageColor.withValues(alpha: 0.15),
                                  borderRadius: BorderRadius.circular(4),
                                ),
                                child: Text(
                                  stage,
                                  style: TextStyle(
                                    color: stageColor,
                                    fontSize: 9.5,
                                    fontWeight: FontWeight.bold,
                                    fontFamily: 'monospace',
                                  ),
                                ),
                              ),
                              const SizedBox(width: 8),
                              Expanded(
                                child: SelectableText(
                                  msg,
                                  style: const TextStyle(
                                    color: Color(0xFFE5E7EB),
                                    fontSize: 11.5,
                                    fontFamily: 'monospace',
                                    height: 1.3,
                                  ),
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
    );
  }

  Widget _buildCancelButton() {
    final canCancel = _activeJobId != null && !_isCancelling;
    return SizedBox(
      width: double.infinity,
      height: 46,
      child: OutlinedButton.icon(
        style: OutlinedButton.styleFrom(
          foregroundColor: CfColors.error,
          side: BorderSide(
            color: CfColors.error.withValues(alpha: canCancel ? 0.8 : 0.3),
          ),
          shape: RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(12),
          ),
        ),
        onPressed: canCancel ? _cancelJob : null,
        icon: _isCancelling
            ? const SizedBox(
                width: 14,
                height: 14,
                child: CircularProgressIndicator(
                  strokeWidth: 2,
                  color: CfColors.error,
                ),
              )
            : const Icon(LucideIcons.squareX, size: 16),
        label: Text(
          _isCancelling ? 'Menghentikan proses...' : 'Batalkan Proses',
          style: const TextStyle(fontSize: 14, fontWeight: FontWeight.bold),
        ),
      ),
    );
  }

  Widget _buildDropdownRow(
    String label,
    String value,
    List<String> options,
    ValueChanged<String?> onChanged, {
    bool enabled = true,
  }) {
    return Row(
      mainAxisAlignment: MainAxisAlignment.spaceBetween,
      children: [
        Text(
          label,
          style: TextStyle(
            color: enabled ? CfColors.textSecondary : CfColors.textTertiary,
            fontSize: 13,
          ),
        ),
        Container(
          height: 38,
          padding: const EdgeInsets.symmetric(horizontal: CfSpace.s3),
          decoration: BoxDecoration(
            color: enabled
                ? CfColors.surfaceRaised
                : CfColors.surfaceRaised.withValues(alpha: 0.5),
            borderRadius: CfRadius.bMd,
          ),
          child: DropdownButtonHideUnderline(
            child: DropdownButton<String>(
              value: value,
              dropdownColor: CfColors.surfaceRaised,
              style: TextStyle(
                color: enabled ? CfColors.textPrimary : CfColors.textSecondary,
                fontSize: 13,
              ),
              icon: Icon(
                LucideIcons.chevronDown,
                size: 16,
                color: enabled ? CfColors.textSecondary : CfColors.textTertiary,
              ),
              items: options
                  .map((e) => DropdownMenuItem(value: e, child: Text(e)))
                  .toList(),
              onChanged: enabled ? onChanged : null,
            ),
          ),
        ),
      ],
    );
  }
}
