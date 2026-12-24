// Session Studio yang survive navigasi (Editor/Review) — form + polling job di background.

import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../network/api_client.dart';
import 'clipforge_providers.dart';

/// Snapshot form + progres pipeline Studio (keepAlive).
@immutable
class StudioSession {
  const StudioSession({
    this.clipCount = 5,
    this.targetClipDuration = 'Auto (AI)',
    this.selectedNiche = 'Podcast & Talk',
    this.selectedEngine = 'v1',
    this.selectedVideoGoal = 'Viral / FYP',
    this.selectedLanguage = 'id (Indonesia)',
    this.selectedAspectRatio = '9:16 (Vertical Shorts)',
    this.selectedCropMode = 'Blur Fill',
    this.audience = '',
    this.customPrompt = '',
    this.inputModeIsUrl = true,
    this.urlText = '',
    this.localPathText = '',
    this.confirmRights = true,
    this.isProcessing = false,
    this.isCancelling = false,
    this.activeJobId,
    this.sourceId,
    this.stage = 'queued',
    this.progress = 0.0,
    this.stageLabel,
    this.statusMessage,
    this.logs = const [],
    this.pollTick = 0,
    this.completionTick = 0,
    this.completionOutcome,
  });

  final int clipCount;
  final String targetClipDuration;
  final String selectedNiche;
  final String selectedEngine;
  final String selectedVideoGoal;
  final String selectedLanguage;
  final String selectedAspectRatio;
  final String selectedCropMode;
  final String audience;
  final String customPrompt;
  final bool inputModeIsUrl;
  final String urlText;
  final String localPathText;
  final bool confirmRights;

  final bool isProcessing;
  final bool isCancelling;
  final String? activeJobId;
  /// Source milik job pipeline (boleh berbeda dari [activeSourceIdProvider]).
  final String? sourceId;
  final String stage;
  final double progress;
  final String? stageLabel;
  final String? statusMessage;
  final List<Map<String, dynamic>> logs;

  /// Naik tiap update poll — UI Studio listen & apply stage cards.
  final int pollTick;

  /// Naik tiap job selesai/gagal/batal — overlay global menampilkan notifikasi sekali.
  final int completionTick;

  /// `done` | `failed` | `cancelled`, atau null bila belum ada event.
  final String? completionOutcome;

  StudioSession copyWith({
    int? clipCount,
    String? targetClipDuration,
    String? selectedNiche,
    String? selectedEngine,
    String? selectedVideoGoal,
    String? selectedLanguage,
    String? selectedAspectRatio,
    String? selectedCropMode,
    String? audience,
    String? customPrompt,
    bool? inputModeIsUrl,
    String? urlText,
    String? localPathText,
    bool? confirmRights,
    bool? isProcessing,
    bool? isCancelling,
    Object? activeJobId = _unset,
    Object? sourceId = _unset,
    String? stage,
    double? progress,
    Object? stageLabel = _unset,
    Object? statusMessage = _unset,
    List<Map<String, dynamic>>? logs,
    int? pollTick,
    int? completionTick,
    Object? completionOutcome = _unset,
  }) {
    return StudioSession(
      clipCount: clipCount ?? this.clipCount,
      targetClipDuration: targetClipDuration ?? this.targetClipDuration,
      selectedNiche: selectedNiche ?? this.selectedNiche,
      selectedEngine: selectedEngine ?? this.selectedEngine,
      selectedVideoGoal: selectedVideoGoal ?? this.selectedVideoGoal,
      selectedLanguage: selectedLanguage ?? this.selectedLanguage,
      selectedAspectRatio: selectedAspectRatio ?? this.selectedAspectRatio,
      selectedCropMode: selectedCropMode ?? this.selectedCropMode,
      audience: audience ?? this.audience,
      customPrompt: customPrompt ?? this.customPrompt,
      inputModeIsUrl: inputModeIsUrl ?? this.inputModeIsUrl,
      urlText: urlText ?? this.urlText,
      localPathText: localPathText ?? this.localPathText,
      confirmRights: confirmRights ?? this.confirmRights,
      isProcessing: isProcessing ?? this.isProcessing,
      isCancelling: isCancelling ?? this.isCancelling,
      activeJobId: identical(activeJobId, _unset)
          ? this.activeJobId
          : activeJobId as String?,
      sourceId:
          identical(sourceId, _unset) ? this.sourceId : sourceId as String?,
      stage: stage ?? this.stage,
      progress: progress ?? this.progress,
      stageLabel: identical(stageLabel, _unset)
          ? this.stageLabel
          : stageLabel as String?,
      statusMessage: identical(statusMessage, _unset)
          ? this.statusMessage
          : statusMessage as String?,
      logs: logs ?? this.logs,
      pollTick: pollTick ?? this.pollTick,
      completionTick: completionTick ?? this.completionTick,
      completionOutcome: identical(completionOutcome, _unset)
          ? this.completionOutcome
          : completionOutcome as String?,
    );
  }

  static const _unset = Object();
}

class StudioSessionNotifier extends Notifier<StudioSession> {
  int _pollGeneration = 0;
  bool _restoreStarted = false;

  @override
  StudioSession build() {
    // Jangan autoDispose — polling & form tetap hidup saat pindah ke Editor.
    ref.keepAlive();
    Future.microtask(_ensureRestore);
    return const StudioSession();
  }

  void _ensureRestore() {
    if (_restoreStarted) return;
    _restoreStarted = true;
    unawaited(restoreActiveJob());
  }

  /// Simpan form Studio agar tidak reset saat navigasi.
  void persistForm({
    int? clipCount,
    String? targetClipDuration,
    String? selectedNiche,
    String? selectedEngine,
    String? selectedVideoGoal,
    String? selectedLanguage,
    String? selectedAspectRatio,
    String? selectedCropMode,
    String? audience,
    String? customPrompt,
    bool? inputModeIsUrl,
    String? urlText,
    String? localPathText,
    bool? confirmRights,
  }) {
    state = state.copyWith(
      clipCount: clipCount,
      targetClipDuration: targetClipDuration,
      selectedNiche: selectedNiche,
      selectedEngine: selectedEngine,
      selectedVideoGoal: selectedVideoGoal,
      selectedLanguage: selectedLanguage,
      selectedAspectRatio: selectedAspectRatio,
      selectedCropMode: selectedCropMode,
      audience: audience,
      customPrompt: customPrompt,
      inputModeIsUrl: inputModeIsUrl,
      urlText: urlText,
      localPathText: localPathText,
      confirmRights: confirmRights,
    );
  }

  void applyOptionsMap(Map<String, dynamic>? options) {
    if (options == null || options.isEmpty) return;
    final count = (options['clip_count'] as num?)?.toInt() ??
        (options['target_clip_count'] as num?)?.toInt();
    final dur = options['target_duration'] as String? ??
        options['duration_preset'] as String?;
    final niche = options['niche'] as String?;
    final goal = options['video_goal'] as String?;
    final lang = options['language'] as String?;
    final ar = options['aspect_ratio'] as String?;
    final crop = options['crop_mode'] as String?;
    final aud = options['target_audience'] as String?;
    final pr = options['custom_prompt'] as String?;

    String? languageLabel;
    if (lang != null) {
      languageLabel = lang == 'id'
          ? 'id (Indonesia)'
          : (lang == 'auto' ? 'Auto-detect' : 'en (English)');
    }
    String? aspectLabel;
    if (ar != null) {
      aspectLabel = ar == '9:16'
          ? '9:16 (Vertical Shorts)'
          : ar == '1:1'
              ? '1:1 (Square)'
              : '16:9 (Landscape)';
    }
    String? cropLabel;
    if (crop != null) {
      cropLabel = crop == 'blur_fill'
          ? 'Blur Fill'
          : crop == 'center_crop'
              ? 'Center Crop'
              : 'Face Tracking';
    }

    // Niche dari backend bisa snake_case — simpan apa adanya; UI resolve label.
    state = state.copyWith(
      clipCount: count,
      targetClipDuration: dur,
      selectedNiche: niche,
      selectedVideoGoal: goal,
      selectedLanguage: languageLabel,
      selectedAspectRatio: aspectLabel,
      selectedCropMode: cropLabel,
      audience: aud,
      customPrompt: pr,
    );
  }

  void markProcessing({
    required String? jobId,
    String? sourceId,
    String? statusMessage,
    List<Map<String, dynamic>>? logs,
    String stage = 'ingest',
    double progress = 0.02,
    String? stageLabel,
  }) {
    state = state.copyWith(
      isProcessing: true,
      isCancelling: false,
      activeJobId: jobId,
      sourceId: sourceId,
      statusMessage: statusMessage,
      logs: logs,
      stage: stage,
      progress: progress,
      stageLabel: stageLabel ?? statusMessage,
      pollTick: state.pollTick + 1,
    );
  }

  void markIdle({
    String stage = 'done',
    double progress = 1.0,
    String? stageLabel,
    String? statusMessage,
    List<Map<String, dynamic>>? logs,
    bool emitCompletion = false,
  }) {
    final outcome = stage == 'done' || stage == 'failed' || stage == 'cancelled'
        ? stage
        : null;
    state = state.copyWith(
      isProcessing: false,
      isCancelling: false,
      activeJobId: null,
      stage: stage,
      progress: progress,
      stageLabel: stageLabel,
      statusMessage: statusMessage,
      logs: logs,
      pollTick: state.pollTick + 1,
      completionTick: emitCompletion && outcome != null
          ? state.completionTick + 1
          : null,
      completionOutcome: emitCompletion ? outcome : null,
    );
  }

  /// Pindahkan fokusatan Review/Editor ke source hasil job (opsional, dari notifikasi).
  void adoptJobSourceAsActive() {
    final sid = state.sourceId;
    if (sid == null) return;
    ref.read(activeSourceIdProvider.notifier).setSourceId(sid);
    ref.invalidate(clipsProvider(sid));
    ref.invalidate(sourcesProvider);
  }

  void setCancelling(bool v) {
    state = state.copyWith(isCancelling: v);
  }

  List<Map<String, dynamic>> _parseLogs(dynamic raw) {
    final list = raw is List ? raw : const [];
    return list.map((e) {
      if (e is Map<String, dynamic>) return e;
      if (e is Map) return Map<String, dynamic>.from(e);
      return <String, dynamic>{'message': e.toString()};
    }).toList();
  }

  /// Pulihkan job aktif dari backend (juga dipanggil saat app buka Studio).
  Future<void> restoreActiveJob() async {
    try {
      final api = ref.read(apiClientProvider);
      final res = await api.get<Map<String, dynamic>>('/jobs/active');
      final data = res.data;
      if (data == null || data['has_active'] != true) {
        // Tidak ada job aktif — tetap pertahankan form yang sudah di-persist.
        return;
      }

      final jobId = (data['job_id'] ?? data['id']) as String?;
      final sourceId = data['source_id'] as String?;
      final stage = data['stage'] as String? ?? 'queued';
      final progress = (data['progress'] as num?)?.toDouble() ?? 0.0;
      final stageLabel = data['stage_label'] as String? ??
          'Pipeline sedang berjalan di background server...';
      final options = data['options'] is Map
          ? Map<String, dynamic>.from(data['options'] as Map)
          : null;
      final logs = _parseLogs(data['logs']);

      applyOptionsMap(options);

      // Jangan paksa activeSourceId — user mungkin sedang edit proyek lain di Review/Editor.

      if (jobId == null) return;

      state = state.copyWith(
        isProcessing: true,
        activeJobId: jobId,
        sourceId: sourceId,
        stage: stage,
        progress: progress,
        stageLabel: stageLabel,
        statusMessage: stageLabel,
        logs: logs,
        pollTick: state.pollTick + 1,
      );

      unawaited(watchJob(jobId));
    } catch (e) {
      debugPrint('studio restoreActiveJob: $e');
    }
  }

  /// Mulai / lanjutkan polling job di background (tidak tergantung StudioScreen).
  Future<void> watchJob(String jobId) async {
    final generation = ++_pollGeneration;
    final api = ref.read(apiClientProvider);
    var failures = 0;

    bool alive() => generation == _pollGeneration;

    // Hindari dua loop untuk job yang sama.
    if (state.activeJobId == jobId && state.isProcessing && generation > 1) {
      // generation baru sudah menandai loop lama berhenti.
    }

    state = state.copyWith(
      isProcessing: true,
      activeJobId: jobId,
    );

    while (alive()) {
      final waitMs = failures == 0 ? 1000 : (1000 * (1 << failures.clamp(0, 3)));
      await Future<void>.delayed(Duration(milliseconds: waitMs));
      if (!alive()) return;

      Map<String, dynamic>? jobData;
      try {
        jobData = (await api.get<Map<String, dynamic>>('/jobs/$jobId')).data;
        failures = 0;
      } catch (e) {
        final isNotFound = e.toString().contains('404');
        if (isNotFound && alive()) {
          state = state.copyWith(
            isProcessing: false,
            stage: 'failed',
            statusMessage: 'Job tidak lagi ditemukan di backend.',
            pollTick: state.pollTick + 1,
          );
          return;
        }
        failures++;
        if (failures == 3 && alive()) {
          state = state.copyWith(
            statusMessage: 'Koneksi ke backend terputus, mencoba lagi...',
            pollTick: state.pollTick + 1,
          );
        }
        if (failures >= 10 && alive()) {
          state = state.copyWith(
            isProcessing: false,
            stage: 'failed',
            statusMessage: 'Backend tidak merespons. Silakan cek koneksi daemon.',
            pollTick: state.pollTick + 1,
          );
          return;
        }
        continue;
      }
      if (jobData == null || !alive()) continue;

      final jobState = jobData['state'] as String?;
      final stage = jobData['stage'] as String? ?? 'running';
      final progress = (jobData['progress'] as num?)?.toDouble() ?? 0.0;
      final stageLabel = jobData['stage_label'] as String?;
      final sourceId = jobData['source_id'] as String?;
      final logs = _parseLogs(jobData['logs']);
      final options = jobData['options'] is Map
          ? Map<String, dynamic>.from(jobData['options'] as Map)
          : null;
      if (options != null && state.pollTick == 0) applyOptionsMap(options);

      // Simpan sourceId job di session saja — jangan timpa activeSourceId
      // agar Review/Editor tidak loncat ke proyek yang sedang di-download.

      switch (jobState) {
        case 'running':
        case 'queued':
          state = state.copyWith(
            isProcessing: true,
            activeJobId: jobId,
            sourceId: sourceId,
            stage: jobState == 'queued' ? 'ingest' : stage,
            progress: progress,
            stageLabel: jobState == 'queued'
                ? 'Menunggu giliran di antrean...'
                : stageLabel,
            statusMessage: jobState == 'queued'
                ? 'Menunggu giliran di antrean...'
                : stageLabel,
            logs: logs,
            pollTick: state.pollTick + 1,
          );
          continue;
        case 'done':
          String? doneMsg;
          for (final entry in logs.reversed) {
            if (entry['stage'] == 'done') {
              final msg = entry['message']?.toString().trim();
              if (msg != null && msg.isNotEmpty) {
                doneMsg = msg;
                break;
              }
            }
          }
          final finalLabel = doneMsg ??
              (stageLabel != null && stageLabel.isNotEmpty && stageLabel != 'Selesai'
                  ? stageLabel
                  : 'Pipeline Berhasil! Kandidat klip siap direview.');
          state = state.copyWith(
            isProcessing: false,
            isCancelling: false,
            activeJobId: null,
            sourceId: sourceId,
            stage: 'done',
            progress: 1.0,
            stageLabel: finalLabel,
            statusMessage: finalLabel,
            logs: logs,
            pollTick: state.pollTick + 1,
            completionTick: state.completionTick + 1,
            completionOutcome: 'done',
          );
          ref.invalidate(sourcesProvider);
          ref.invalidate(allClipsProvider);
          final sid = sourceId ?? state.sourceId;
          if (sid != null) ref.invalidate(clipsProvider(sid));
          return;
        case 'cancelled':
          state = state.copyWith(
            isProcessing: false,
            isCancelling: false,
            activeJobId: null,
            stage: 'cancelled',
            progress: progress,
            stageLabel: 'Proses dibatalkan.',
            statusMessage: 'Proses dibatalkan.',
            logs: logs,
            pollTick: state.pollTick + 1,
            completionTick: state.completionTick + 1,
            completionOutcome: 'cancelled',
          );
          return;
        case 'failed':
          final lastErr =
              jobData['last_error'] ?? 'Job pemrosesan pipeline gagal';
          state = state.copyWith(
            isProcessing: false,
            isCancelling: false,
            activeJobId: null,
            stage: 'failed',
            progress: progress,
            stageLabel: 'Job gagal: $lastErr',
            statusMessage: 'Job gagal: $lastErr',
            logs: logs,
            pollTick: state.pollTick + 1,
            completionTick: state.completionTick + 1,
            completionOutcome: 'failed',
          );
          return;
      }
    }
  }

  /// Hentikan polling (hanya saat user batalkan / mulai job baru).
  void stopWatching() {
    _pollGeneration++;
  }

  Future<void> cancelActiveJob() async {
    final jobId = state.activeJobId;
    if (jobId == null || state.isCancelling) return;
    state = state.copyWith(
      isCancelling: true,
      statusMessage: 'Menghentikan proses...',
      pollTick: state.pollTick + 1,
    );
    try {
      await ref.read(apiClientProvider).post<dynamic>('/jobs/$jobId/cancel');
    } catch (e) {
      state = state.copyWith(
        isCancelling: false,
        statusMessage: 'Gagal membatalkan: $e',
        pollTick: state.pollTick + 1,
      );
      rethrow;
    }
  }
}

final studioSessionProvider =
    NotifierProvider<StudioSessionNotifier, StudioSession>(
  StudioSessionNotifier.new,
);
