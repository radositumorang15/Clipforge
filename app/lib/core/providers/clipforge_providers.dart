// Providers Riverpod untuk sinkronisasi state data nyata antara backend dan frontend.

import 'package:dio/dio.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import '../models/caption.dart';
import '../models/clip.dart';
import '../models/gaming_layout.dart';
import '../models/source.dart';
import '../models/transcript_word.dart';
import '../network/api_client.dart';
import '../platform/file_saver.dart';
import '../platform/local_prefs.dart';
import 'media_providers.dart';
import 'motion_text_providers.dart';

/// Tick per clip_id setelah reset ke asli — Editor/Review clear state lokal.
class ClipResetTicksNotifier extends Notifier<Map<String, int>> {
  @override
  Map<String, int> build() => const {};

  void bump(String clipId) {
    final next = (state[clipId] ?? 0) + 1;
    state = {...state, clipId: next};
  }

  int of(String clipId) => state[clipId] ?? 0;
}

final clipResetTicksProvider =
    NotifierProvider<ClipResetTicksNotifier, Map<String, int>>(
      ClipResetTicksNotifier.new,
    );

/// Tick per clip_id setelah override transkrip/kata berubah — Review & Editor wajib sync motion.
final captionOverrideRevProvider =
    NotifierProvider<ClipResetTicksNotifier, Map<String, int>>(
      ClipResetTicksNotifier.new,
    );

/// Tick rev setelah PUT `/edit` / jalur server yang mengubah edit_spec —
/// Editor mengadopsi ke ClipEditController lewat listen.
class ClipServerRevTick {
  const ClipServerRevTick({
    required this.clipId,
    this.editRev,
    this.motionRev,
    required this.seq,
  });
  final String clipId;
  final int? editRev;
  final int? motionRev;
  final int seq;
}

class ClipServerRevNotifier extends Notifier<ClipServerRevTick?> {
  int _seq = 0;
  @override
  ClipServerRevTick? build() => null;

  void publish(String clipId, {int? editRev, int? motionRev}) {
    if (editRev == null && motionRev == null) return;
    _seq++;
    state = ClipServerRevTick(
      clipId: clipId,
      editRev: editRev,
      motionRev: motionRev,
      seq: _seq,
    );
  }
}

final clipServerRevProvider =
    NotifierProvider<ClipServerRevNotifier, ClipServerRevTick?>(
  ClipServerRevNotifier.new,
);

void _publishEditRev(WidgetRef ref, String clipId, int? editRev) {
  ref.read(clipServerRevProvider.notifier).publish(clipId, editRev: editRev);
}

/// Notifier untuk ID sumber video yang sedang aktif diproses di Studio.
class ActiveSourceIdNotifier extends Notifier<String?> {
  @override
  String? build() => null;

  void setSourceId(String? id) {
    state = id;
  }
}

final activeSourceIdProvider =
    NotifierProvider<ActiveSourceIdNotifier, String?>(
      ActiveSourceIdNotifier.new,
    );

/// Klip yang sedang dipilih; dibagi Review ↔ Editor agar pilihan tidak lompat.
class SelectedClipIdNotifier extends Notifier<String?> {
  @override
  String? build() => null;

  void select(String? id) {
    if (state != id) state = id;
  }
}

final selectedClipIdProvider =
    NotifierProvider<SelectedClipIdNotifier, String?>(
      SelectedClipIdNotifier.new,
    );

/// Provider daftar video sumber (sources) nyata dari database PostgreSQL.
final sourcesProvider = FutureProvider.autoDispose<List<Source>>((ref) async {
  final api = ref.watch(apiClientProvider);
  try {
    final res = await api.get<List<dynamic>>('/sources');
    if (res.data == null) return [];
    return res.data!
        .map((item) => Source.fromJson(item as Map<String, dynamic>))
        .toList();
  } catch (e) {
    debugPrint('Error fetching sources: $e');
    return [];
  }
});

Future<bool> updateSourceOptions(
  WidgetRef ref,
  String sourceId,
  Map<String, dynamic> options,
) async {
  try {
    await ref
        .read(apiClientProvider)
        .put('/sources/$sourceId/options', data: options);
    ref.invalidate(sourcesProvider);
    ref.invalidate(activeSourceIdProvider);
    return true;
  } catch (e) {
    debugPrint('Error updating source options $sourceId: $e');
    return false;
  }
}

/// Hasil permintaan perubahan target jumlah klip / generasi inkremental.
class GenerateClipsResult {
  const GenerateClipsResult({
    required this.sourceId,
    required this.status,
    required this.existingCount,
    required this.targetCount,
    required this.requestedDelta,
    this.jobId,
    this.batchId,
    this.message,
    this.alreadyRunning = false,
  });

  final String sourceId;
  final String status;
  final int existingCount;
  final int targetCount;
  final int requestedDelta;
  final String? jobId;
  final String? batchId;
  final String? message;
  final bool alreadyRunning;
}

/// Ubah target jumlah klip proyek dan antrekan generasi inkremental bila target > klip saat ini.
Future<GenerateClipsResult> generateSourceClips(
  WidgetRef ref,
  String sourceId, {
  required int targetCount,
  String mode = 'append',
}) async {
  try {
    final res = await ref.read(apiClientProvider).post<Map<String, dynamic>>(
          '/sources/$sourceId/generate-clips',
          data: {'target_count': targetCount, 'mode': mode},
        );
    final data = res.data ?? const <String, dynamic>{};
    ref.invalidate(sourcesProvider);
    return GenerateClipsResult(
      sourceId: (data['source_id'] ?? sourceId).toString(),
      status: (data['status'] ?? 'queued').toString(),
      existingCount: (data['existing_count'] as num?)?.toInt() ?? 0,
      targetCount: (data['target_count'] as num?)?.toInt() ?? targetCount,
      requestedDelta: (data['requested_delta'] as num?)?.toInt() ?? 0,
      jobId: data['job_id']?.toString(),
      batchId: data['batch_id']?.toString(),
      message: data['message']?.toString(),
      alreadyRunning: data['already_running'] == true,
    );
  } on DioException catch (e) {
    final err = e.error;
    throw err is ApiException
        ? err
        : ApiException(message: e.message ?? e.toString(), originalError: e);
  }
}

/// Provider kandidat klip nyata berdasarkan source_id.
/// Jika source_id null atau 'all', mengambil seluruh klip dari seluruh sumber di database PostgreSQL.
/// Hapus proyek (source) dari database + artefak footage di workspace lokal.
/// Ditolak server (400) bila proyek masih diproses.
Future<void> deleteSource(WidgetRef ref, String sourceId) async {
  try {
    await ref.read(apiClientProvider).delete<Map<String, dynamic>>('/sources/$sourceId');
  } on DioException catch (e) {
    final err = e.error;
    throw err is ApiException
        ? err
        : ApiException(message: e.message ?? e.toString(), originalError: e);
  }
  if (ref.read(activeSourceIdProvider) == sourceId) {
    ref.read(activeSourceIdProvider.notifier).setSourceId(null);
  }
  ref.invalidate(sourcesProvider);
  ref.invalidate(allClipsProvider);
  ref.invalidate(clipsProvider);
}

/// Unduh project pack ZIP plug-and-play (video + potongan + edit + media) ke Downloads.
/// Stream ke disk (video bisa besar) — jangan muat seluruh ZIP di RAM.
Future<String> exportSourcePack(WidgetRef ref, Source src) async {
  final dio = ref.read(dioProvider);
  final stem = src.fileName
      .replaceAll(RegExp(r'[^A-Za-z0-9_\-]'), '_')
      .replaceAll(RegExp(r'_+'), '_')
      .replaceAll(RegExp(r'^_+|_+$'), '');
  final safe = stem.isEmpty
      ? src.id
      : (stem.length > 48 ? stem.substring(0, 48) : stem);
  final name = 'clipforge_$safe.zip';
  try {
    final saved = await saveRemoteFile(
      dio,
      url: '/sources/${src.id}/pack',
      fileName: name,
    );
    if (saved == null || saved.isEmpty) {
      throw ApiException(message: 'Gagal menyimpan ZIP');
    }
    return saved;
  } on DioException catch (e) {
    final err = e.error;
    throw err is ApiException
        ? err
        : ApiException(message: e.message ?? e.toString(), originalError: e);
  }
}

/// Hasil impor project pack.
class ProjectPackImportResult {
  const ProjectPackImportResult({
    required this.sourceId,
    required this.clipCount,
  });
  final String sourceId;
  final int clipCount;
}

/// Impor proyek dari ZIP pack (v2: video + potongan klip sudah di dalam ZIP).
/// [videoPath] opsional — hanya untuk pack lama (v1) tanpa video.
Future<ProjectPackImportResult> importProjectPack(
  WidgetRef ref, {
  required String zipPath,
  String? videoPath,
}) async {
  final api = ref.read(apiClientProvider);
  try {
    final body = <String, dynamic>{'zip_path': zipPath};
    if (videoPath != null && videoPath.isNotEmpty) {
      body['video_path'] = videoPath;
    }
    final res = await api.post<Map<String, dynamic>>(
      '/packs/import',
      data: body,
      options: Options(
        receiveTimeout: const Duration(hours: 2),
        sendTimeout: const Duration(minutes: 5),
      ),
    );
    final id = res.data?['source_id']?.toString();
    if (id == null || id.isEmpty) {
      throw ApiException(message: 'Import berhasil tetapi source_id kosong');
    }
    final clipCount = (res.data?['clip_count'] as num?)?.toInt() ?? 0;
    if (clipCount <= 0) {
      throw ApiException(
        message:
            'ZIP terimpor tanpa potongan klip. Export ulang dari Home → Download sebagai ZIP.',
      );
    }
    ref.invalidate(sourcesProvider);
    ref.invalidate(allClipsProvider);
    ref.invalidate(clipsProvider);
    ref.invalidate(clipsProvider(id));
    // Pastikan provider klip sudah terisi sebelum buka Review.
    final loaded = await ref.read(clipsProvider(id).future);
    if (loaded.isEmpty) {
      throw ApiException(
        message:
            'Klip belum muncul di database setelah impor ($clipCount di ZIP). Coba Upload ZIP lagi.',
      );
    }
    return ProjectPackImportResult(sourceId: id, clipCount: loaded.length);
  } on DioException catch (e) {
    final err = e.error;
    throw err is ApiException
        ? err
        : ApiException(message: e.message ?? e.toString(), originalError: e);
  }
}

final clipsProvider = FutureProvider.autoDispose.family<List<Clip>, String?>((
  ref,
  sourceId,
) async {
  final api = ref.watch(apiClientProvider);

  try {
    if (sourceId == null || sourceId == 'all' || sourceId.isEmpty) {
      final res = await api.get<List<dynamic>>('/clips');
      if (res.data == null) return [];
      return res.data!
          .map((item) => Clip.fromJson(item as Map<String, dynamic>))
          .toList();
    }

    final res = await api.get<List<dynamic>>('/sources/$sourceId/clips');
    if (res.data == null) return [];
    return res.data!
        .map((item) => Clip.fromJson(item as Map<String, dynamic>))
        .toList();
  } catch (e) {
    debugPrint('Error fetching clips for sourceId=$sourceId: $e');
    return [];
  }
});

/// Provider seluruh klip nyata di database.
final allClipsProvider = FutureProvider.autoDispose<List<Clip>>((ref) async {
  final api = ref.watch(apiClientProvider);
  try {
    final res = await api.get<List<dynamic>>('/clips');
    if (res.data == null) return [];
    return res.data!
        .map((item) => Clip.fromJson(item as Map<String, dynamic>))
        .toList();
  } catch (e) {
    debugPrint('Error fetching all clips: $e');
    return [];
  }
});

/// Provider statistik analytics nyata dari database.
final analyticsProvider = FutureProvider.autoDispose<Map<String, dynamic>>((
  ref,
) async {
  final api = ref.watch(apiClientProvider);
  try {
    final res = await api.get<Map<String, dynamic>>('/analytics');
    return res.data ?? {};
  } catch (e) {
    debugPrint('Error fetching analytics: $e');
    return {};
  }
});

/// Provider konfigurasi backend nyata.
final backendSettingsProvider =
    FutureProvider.autoDispose<Map<String, dynamic>>((ref) async {
      final api = ref.watch(apiClientProvider);
      try {
        final res = await api.get<Map<String, dynamic>>('/settings');
        return res.data ?? {};
      } catch (e) {
        debugPrint('Error fetching settings: $e');
        return {};
      }
    });

/// Provider klip yang disetujui atau siap diupload untuk antrean Jadwal Upload.
final scheduledClipsProvider = FutureProvider.autoDispose<List<Clip>>((
  ref,
) async {
  try {
    final allClips = await ref.watch(allClipsProvider.future);
    if (allClips.isNotEmpty) {
      return allClips
          .where(
            (c) =>
                c.status == ClipStatus.approved ||
                c.status == ClipStatus.rendered ||
                c.status == ClipStatus.candidate,
          )
          .toList();
    }
    final clips = await ref.watch(clipsProvider(null).future);
    return clips
        .where(
          (c) =>
              c.status == ClipStatus.approved ||
              c.status == ClipStatus.rendered ||
              c.status == ClipStatus.candidate,
        )
        .toList();
  } catch (_) {
    return [];
  }
});

/// Provider pemeriksaan kesehatan sistem nyata (Doctor Check).
final systemHealthProvider = FutureProvider.autoDispose<Map<String, dynamic>>((
  ref,
) async {
  final api = ref.watch(apiClientProvider);
  try {
    final healthRes = await api.get<Map<String, dynamic>>('/health');
    return healthRes.data ?? {'status': 'healthy'};
  } catch (e) {
    return {'status': 'offline', 'error': e.toString()};
  }
});

/// Ubah profil performa hardware backend (`auto`, `low`, `balanced`, `high`).
Future<Map<String, dynamic>?> setPerformanceProfile(
  WidgetRef ref,
  String profile,
) async {
  final api = ref.read(apiClientProvider);
  try {
    final res = await api.put<Map<String, dynamic>>(
      '/settings/profile',
      data: {'profile': profile},
    );
    ref.invalidate(systemHealthProvider);
    return res.data;
  } catch (e) {
    debugPrint('Error updating performance profile $profile: $e');
    return null;
  }
}

/// Provider status kesehatan backend daemon.
final daemonHealthProvider = FutureProvider.autoDispose<Map<String, dynamic>>((
  ref,
) async {
  final api = ref.watch(apiClientProvider);
  try {
    final healthRes = await api.get<Map<String, dynamic>>('/health');
    return healthRes.data ?? {'status': 'healthy'};
  } catch (e) {
    return {'status': 'offline', 'error': e.toString()};
  }
});

/// Provider transkrip kata-kata nyata dari video berdasarkan clip_id.
final clipTranscriptProvider = FutureProvider.autoDispose
    .family<List<TranscriptWord>, String>((ref, clipId) async {
      final api = ref.watch(apiClientProvider);
      try {
        final res = await api.get<Map<String, dynamic>>(
          '/clips/$clipId/transcript',
        );
        final rawWords = res.data?['words'] as List<dynamic>? ?? [];
        return rawWords
            .map((w) => TranscriptWord.fromJson(w as Map<String, dynamic>))
            .toList();
      } catch (e) {
        debugPrint('Error fetching transcript for clip $clipId: $e');
        return [];
      }
    });

/// Notifier state lokal untuk preview real-time pengaturan caption sebelum/sesudah disimpan
class ActiveCaptionPreviewNotifier
    extends Notifier<Map<String, CaptionEditSpec>> {
  @override
  Map<String, CaptionEditSpec> build() => {};

  void setSpec(String clipId, CaptionEditSpec? spec) {
    if (spec == null) {
      final copy = Map<String, CaptionEditSpec>.from(state);
      copy.remove(clipId);
      state = copy;
    } else {
      state = {...state, clipId: spec};
    }
  }
}

final activeCaptionPreviewProvider =
    NotifierProvider<
      ActiveCaptionPreviewNotifier,
      Map<String, CaptionEditSpec>
    >(ActiveCaptionPreviewNotifier.new);

/// Provider data auto caption untuk sebuah klip (FR-62, FR-63, FR-67)
final clipCaptionsProvider = FutureProvider.autoDispose
    .family<ClipCaptionsData?, String>((ref, clipId) async {
      final api = ref.watch(apiClientProvider);
      try {
        final res = await api.get<Map<String, dynamic>>(
          '/clips/$clipId/captions',
        );
        if (res.data == null) return null;
        return ClipCaptionsData.fromJson(res.data!);
      } catch (e) {
        debugPrint('Error fetching captions for clip $clipId: $e');
        return null;
      }
    });

/// Provider daftar preset gaya caption
final stylePresetsProvider =
    FutureProvider.autoDispose<List<Map<String, dynamic>>>((ref) async {
      final api = ref.watch(apiClientProvider);
      try {
        final res = await api.get<List<dynamic>>('/style-presets?kind=caption');
        if (res.data == null) return [];
        return res.data!.cast<Map<String, dynamic>>();
      } catch (e) {
        debugPrint('Error fetching style presets: $e');
        return [];
      }
    });

/// Meminta backend Ollama AI untuk generate metadata (judul, hook, deskripsi, hashtags)
/// secara otomatis berdasarkan ucapan kata-kata nyata dari transkrip video.
/// Provider status AI Director (Gemini Cloud + Fallback Lokal) dari backend
final aiStatusProvider = FutureProvider.autoDispose<Map<String, dynamic>>((ref) async {
  final api = ref.watch(apiClientProvider);
  try {
    final res = await api.get<Map<String, dynamic>>('/ai/status');
    return res.data ?? {};
  } catch (e) {
    debugPrint('Error fetching AI status: $e');
    return {};
  }
});

/// Provider riwayat penggunaan token AI dari backend
final aiUsageProvider = FutureProvider.autoDispose<Map<String, dynamic>>((ref) async {
  final api = ref.watch(apiClientProvider);
  try {
    final res = await api.get<Map<String, dynamic>>('/ai/usage');
    return res.data ?? {};
  } catch (e) {
    debugPrint('Error fetching AI usage: $e');
    return {};
  }
});

/// Simpan Gemini API Key ke OS Keyring backend
Future<bool> saveGeminiApiKey(WidgetRef ref, String key) async {
  final api = ref.read(apiClientProvider);
  try {
    await api.put('/ai/gemini/key', data: {'api_key': key});
    ref.invalidate(aiStatusProvider);
    return true;
  } catch (e) {
    debugPrint('Error saving Gemini API key: $e');
    return false;
  }
}

/// Update pengaturan AI (billing_tier, consent, allow_paid, redact_pii)
Future<bool> updateAiSettings(WidgetRef ref, Map<String, dynamic> settings) async {
  final api = ref.read(apiClientProvider);
  try {
    await api.put('/ai/settings', data: settings);
    ref.invalidate(aiStatusProvider);
    return true;
  } catch (e) {
    debugPrint('Error updating AI settings: $e');
    return false;
  }
}

/// Uji koneksi Gemini API
Future<Map<String, dynamic>?> testGeminiConnection(WidgetRef ref) async {
  final api = ref.read(apiClientProvider);
  try {
    final res = await api.post<Map<String, dynamic>>('/ai/gemini/test');
    ref.invalidate(aiStatusProvider);
    return res.data;
  } catch (e) {
    debugPrint('Error testing Gemini connection: $e');
    return null;
  }
}

/// Saran Hook depan: 3 kandidat cold-open dari transkrip (aturan + polish AI).
Future<Map<String, dynamic>?> suggestHookCandidates(
  WidgetRef ref,
  String clipId,
) async {
  final api = ref.read(apiClientProvider);
  try {
    final res = await api.post<Map<String, dynamic>>(
      '/clips/$clipId/hook/suggest',
    );
    return res.data;
  } catch (e) {
    debugPrint('Error suggest hook for $clipId: $e');
    rethrow;
  }
}

int _clientTaskSeq = 0;

/// Membuat ID task unik client-side agar endpoint progres & cancel terikat ke satu eksekusi.
String newClientTaskId(String prefix) {
  _clientTaskSeq++;
  return '${prefix}_${DateTime.now().microsecondsSinceEpoch.toRadixString(36)}_$_clientTaskSeq';
}

/// Meminta AI Director (Gemini Cloud / Fallback Lokal) untuk generate teks hook & judul (PRD v3.0)
Future<Map<String, dynamic>?> generateClipText(
  WidgetRef ref,
  String clipId, {
  CancelToken? cancelToken,
}) async {
  final api = ref.read(apiClientProvider);
  try {
    final res = await api.post<Map<String, dynamic>>(
      '/clips/$clipId/text/generate',
      cancelToken: cancelToken,
    );
    ref.invalidate(clipsProvider);
    ref.invalidate(allClipsProvider);
    return res.data;
  } catch (e) {
    if (cancelToken?.isCancelled == true ||
        (e is DioException && e.type == DioExceptionType.cancel) ||
        (e is ApiException && e.isCancelled)) {
      throw const ApiException(
        statusCode: 409,
        code: 'CANCELLED',
        message: 'Pembuatan teks AI dibatalkan.',
      );
    }
    debugPrint('v3 text generate fallback to legacy endpoint: $e');
    try {
      final fallbackRes = await api.post<Map<String, dynamic>>(
        '/clips/$clipId/generate-text',
        cancelToken: cancelToken,
      );
      ref.invalidate(clipsProvider);
      ref.invalidate(allClipsProvider);
      return fallbackRes.data;
    } catch (err) {
      if (cancelToken?.isCancelled == true ||
          (err is DioException && err.type == DioExceptionType.cancel) ||
          (err is ApiException && err.isCancelled)) {
        throw const ApiException(
          statusCode: 409,
          code: 'CANCELLED',
          message: 'Pembuatan teks AI dibatalkan.',
        );
      }
      debugPrint('Error generating clip text for clip $clipId: $err');
      return null;
    }
  }
}

/// Daftar gaya klip (bawaan + hasil belajar dari video referensi).
final clipStylesProvider =
    FutureProvider.autoDispose<List<Map<String, dynamic>>>((ref) async {
      final api = ref.watch(apiClientProvider);
      try {
        final res = await api.get<Map<String, dynamic>>('/styles');
        final list = res.data?['styles'] as List<dynamic>? ?? [];
        return list.cast<Map<String, dynamic>>();
      } catch (e) {
        debugPrint('Error fetching clip styles: $e');
        return [];
      }
    });

class SelectedClipStyleNotifier extends Notifier<String> {
  @override
  String build() => 'explainer';

  void select(String id) => state = id;
}

/// Gaya yang dipakai saat generate motion plan.
final selectedClipStyleProvider =
    NotifierProvider<SelectedClipStyleNotifier, String>(
      SelectedClipStyleNotifier.new,
    );

const _kPinnedPodcastStylesKey = 'pinned_podcast_styles';

/// Daftar ID gaya Podcast yang disematkan (pinned) agar selalu tampil paling atas.
class PinnedPodcastStylesNotifier extends Notifier<List<String>> {
  PinnedPodcastStylesNotifier({this.initial, this.persist = true});

  final List<String>? initial;
  final bool persist;

  @override
  List<String> build() {
    if (initial != null) return List<String>.unmodifiable(initial!);
    return List<String>.unmodifiable(
      loadStringListPref(_kPinnedPodcastStylesKey),
    );
  }

  bool isPinned(String id) => state.contains(id);

  void toggle(String id) {
    final next = List<String>.from(state);
    if (next.contains(id)) {
      next.remove(id);
    } else {
      next.add(id);
    }
    state = List<String>.unmodifiable(next);
    if (persist) saveStringListPref(_kPinnedPodcastStylesKey, next);
  }

  void unpin(String id) {
    if (!state.contains(id)) return;
    final next = state.where((e) => e != id).toList();
    state = List<String>.unmodifiable(next);
    if (persist) saveStringListPref(_kPinnedPodcastStylesKey, next);
  }
}

/// Provider daftar ID gaya Podcast yang disematkan (tersimpan lokal).
final pinnedPodcastStylesProvider =
    NotifierProvider<PinnedPodcastStylesNotifier, List<String>>(
      PinnedPodcastStylesNotifier.new,
    );

/// Mode transcript Gaming: suara gamer saja vs gamer + suara game.
class SelectedGamingTranscriptModeNotifier
    extends Notifier<GamingTranscriptMode> {
  @override
  GamingTranscriptMode build() => GamingTranscriptMode.gamerOnly;

  void select(GamingTranscriptMode mode) => state = mode;
}

final selectedGamingTranscriptModeProvider = NotifierProvider<
    SelectedGamingTranscriptModeNotifier, GamingTranscriptMode>(
  SelectedGamingTranscriptModeNotifier.new,
);

/// Filter caption Gaming: `gamer_only` drop dialog in-game; `with_game` tampilkan semua.
Future<Map<String, dynamic>?> applyGamingTranscriptFilter(
  WidgetRef ref,
  String clipId,
  GamingTranscriptMode mode,
) async {
  final api = ref.read(apiClientProvider);
  try {
    final res = await api.post<Map<String, dynamic>>(
      '/clips/$clipId/gaming/transcript-filter',
      data: {'transcript_mode': mode.key},
    );
    _publishEditRev(ref, clipId, (res.data?['edit_rev'] as num?)?.toInt());
    ref.invalidate(clipCaptionsProvider(clipId));
    ref.invalidate(motionTextLayoutProvider(clipId));
    ref.invalidate(clipsProvider);
    ref.invalidate(allClipsProvider);
    return res.data;
  } catch (e) {
    debugPrint('Error applying gaming transcript filter for $clipId: $e');
    return null;
  }
}

/// Gemini mempelajari gaya edit dari video referensi lokal lalu menyimpannya sebagai gaya baru.
/// Melempar [ApiException] berisi pesan dari backend bila gagal (atau `isCancelled == true` bila dibatalkan).
Future<Map<String, dynamic>> learnClipStyle(
  WidgetRef ref,
  String path, {
  String? name,
  String? taskId,
  CancelToken? cancelToken,
}) async {
  final api = ref.read(apiClientProvider);
  try {
    final res = await api.post<Map<String, dynamic>>(
      '/styles/learn',
      data: {
        'path': path,
        if (name != null && name.isNotEmpty) 'name': name,
        if (taskId != null && taskId.isNotEmpty) 'task_id': taskId,
      },
      cancelToken: cancelToken,
    );
    ref.invalidate(clipStylesProvider);
    return res.data?['style'] as Map<String, dynamic>? ?? {};
  } on DioException catch (e) {
    final err = e.error;
    if (err is ApiException) throw err;
    throw ApiException(
      statusCode: e.response?.statusCode,
      code: e.type == DioExceptionType.cancel ? 'CANCELLED' : null,
      requestId: e.requestOptions.headers['X-Request-Id']?.toString(),
      message: e.message ?? e.toString(),
      originalError: e,
    );
  }
}

/// Membatalkan proses Learn Style yang sedang berjalan atau menunggu di backend.
Future<void> cancelLearnClipStyle(WidgetRef ref, String taskId) async {
  final api = ref.read(apiClientProvider);
  try {
    await api.post('/styles/learn/$taskId/cancel');
  } catch (e) {
    debugPrint('cancelLearnClipStyle $taskId: $e');
  }
}

/// Status progres task umum per `taskId` (`GET /tasks/{taskId}/progress`).
Future<Map<String, dynamic>?> fetchTaskProgress(
  WidgetRef ref,
  String taskId,
) async {
  final api = ref.read(apiClientProvider);
  try {
    final res = await api.get<Map<String, dynamic>>(
      '/tasks/$taskId/progress',
    );
    return res.data;
  } catch (_) {
    return null;
  }
}

Future<bool> deleteClipStyle(WidgetRef ref, String id) async {
  try {
    await ref.read(apiClientProvider).delete('/styles/$id');
    ref.invalidate(clipStylesProvider);
    return true;
  } catch (e) {
    debugPrint('Error deleting clip style $id: $e');
    return false;
  }
}

/// Meminta AI Creative Director untuk generate SemanticMotionPlan v2 (PRD v3.0 §11 & §12.2)
bool isGamingStyleId(String? id) =>
    id == 'gaming' || (id?.startsWith('gaming_') ?? false);

Future<Map<String, dynamic>?> generateClipMotionPlan(
  WidgetRef ref,
  String clipId, {
  String? conceptId,
  String? styleId,
  GamingTranscriptMode? gamingTranscriptMode,
  String? taskId,
  CancelToken? cancelToken,
}) async {
  final api = ref.read(apiClientProvider);
  final sid = styleId ?? ref.read(selectedClipStyleProvider);
  final gamingMode = gamingTranscriptMode ??
      (isGamingStyleId(sid)
          ? ref.read(selectedGamingTranscriptModeProvider)
          : null);
  try {
    final res = await api.post<Map<String, dynamic>>(
      '/clips/$clipId/motion/plan',
      data: {
        'concept_id': conceptId,
        'style_id': sid,
        if (gamingMode != null) 'gaming_transcript_mode': gamingMode.key,
        if (taskId != null && taskId.isNotEmpty) 'task_id': taskId,
        // Selalu minta model baru — jangan reuse response cache director.
        'force_refresh': true,
      },
      options: Options(receiveTimeout: const Duration(hours: 3)),
      cancelToken: cancelToken,
    );
    ref.invalidate(clipsProvider);
    ref.invalidate(allClipsProvider);
    return res.data;
  } catch (e) {
    debugPrint('Error generating motion plan for clip $clipId: $e');
    // Propagasi pesan API agar UI tidak menyalahkan token/koneksi secara generik.
    if (e is DioException) {
      final apiErr = e.error;
      if (apiErr is ApiException) {
        throw apiErr;
      }
      throw ApiException(
        statusCode: e.response?.statusCode,
        code: e.type == DioExceptionType.cancel ? 'CANCELLED' : null,
        requestId: e.requestOptions.headers['X-Request-Id']?.toString(),
        message: e.message ?? 'Gagal generate motion plan',
        originalError: e,
      );
    }
    if (e is ApiException) rethrow;
    throw ApiException(message: e.toString());
  }
}

/// Membatalkan proses Generate AI Motion (LLM, DB save pre-commit, dan FFmpeg preview).
Future<void> cancelClipMotionPlan(
  WidgetRef ref,
  String clipId, {
  String? taskId,
}) async {
  final api = ref.read(apiClientProvider);
  try {
    await api.post('/clips/$clipId/motion/plan/cancel');
    if (taskId != null && taskId.isNotEmpty) {
      await api.post('/tasks/$taskId/cancel');
    }
  } catch (e) {
    debugPrint('cancelClipMotionPlan $clipId: $e');
  }
}

/// Status tahapan generate motion yang sedang berjalan di backend.
Future<Map<String, dynamic>?> fetchMotionProgress(
  WidgetRef ref,
  String clipId,
) async {
  final api = ref.read(apiClientProvider);
  try {
    final res = await api.get<Map<String, dynamic>>(
      '/clips/$clipId/motion/progress',
    );
    return res.data;
  } catch (_) {
    return null;
  }
}

/// URL relatif preview motion. Preview yang masih cocok dengan klip dipakai ulang tanpa render.
/// [cachedOnly]: null bila belum ada preview yang cocok (tidak merender).
/// [force]: render ulang walau preview yang cocok sudah ada.
Future<String?> renderMotionPreview(
  WidgetRef ref,
  String clipId, {
  bool force = false,
  bool cachedOnly = false,
}) async {
  final urls = await fetchMotionPreview(
    ref,
    clipId,
    force: force,
    cachedOnly: cachedOnly,
  );
  return urls.stale ? null : urls.preview?.split('?').first;
}

/// Seperti [renderMotionPreview], ditambah `base`: video motion tanpa teks
/// (latar Live Edit mode Motion). `base` bisa ada walau `preview` sudah basi
/// karena teks digeser. Dengan [cachedOnly], preview lama yang sudah tidak cocok
/// tetap dikembalikan dengan `stale: true`. `preview` sudah memuat `?v=` versi file.
Future<
    ({
      String? preview,
      String? base,
      bool cached,
      bool stale,
      bool cancelled,
    })> fetchMotionPreview(
  WidgetRef ref,
  String clipId, {
  bool force = false,
  bool cachedOnly = false,
}) async {
  final api = ref.read(apiClientProvider);
  try {
    final res = await api.post<Map<String, dynamic>>(
      '/clips/$clipId/preview-render',
      data: {
        'with_captions': true,
        'force': force,
        'cached_only': cachedOnly,
      },
    );
    final data = res.data;
    final status = data?['status'];
    if (status == 'cancelled') {
      return (
        preview: null,
        base: data?['base_url'] as String?,
        cached: false,
        stale: true,
        cancelled: true,
      );
    }
    final path = data?['preview_url'] as String?;
    final version = data?['preview_version']?.toString();
    final preview = path == null || (status != 'ready' && status != 'stale')
        ? null
        : version == null
        ? path
        : '$path?v=$version';
    return (
      preview: preview,
      base: data?['base_url'] as String?,
      cached: data?['cached'] == true,
      stale: status == 'stale',
      cancelled: false,
    );
  } catch (e) {
    debugPrint('Error rendering motion preview for clip $clipId: $e');
    return (
      preview: null,
      base: null,
      cached: false,
      stale: false,
      cancelled: false,
    );
  }
}

/// Hentikan preview FFmpeg yang menunggu / berjalan (idle bake lama).
Future<void> cancelMotionPreview(WidgetRef ref, String clipId) async {
  final api = ref.read(apiClientProvider);
  try {
    await api.post('/clips/$clipId/preview-render/cancel');
  } catch (e) {
    debugPrint('cancelMotionPreview $clipId: $e');
  }
}

/// Menyarankan konsep kreatif visual (PRD v3.0 §11)
Future<List<Map<String, dynamic>>?> suggestClipMotionConcepts(
  WidgetRef ref,
  String clipId,
) async {
  final api = ref.read(apiClientProvider);
  try {
    final res = await api.post<Map<String, dynamic>>(
      '/clips/$clipId/motion/concepts',
    );
    final list = res.data?['concepts'] as List<dynamic>?;
    return list?.cast<Map<String, dynamic>>();
  } catch (e) {
    debugPrint('Error suggesting concepts for clip $clipId: $e');
    return null;
  }
}

/// Merevisi beat tertentu pada motion plan (PRD v3.0 §11 & §12.2)
Future<Map<String, dynamic>?> reviseClipBeat(
  WidgetRef ref,
  String clipId,
  String beatId,
  String instruction,
) async {
  final api = ref.read(apiClientProvider);
  try {
    final res = await api.post<Map<String, dynamic>>(
      '/clips/$clipId/motion/beats/$beatId/revise',
      data: {'instruction': instruction},
    );
    ref.invalidate(clipsProvider);
    ref.invalidate(allClipsProvider);
    return res.data;
  } catch (e) {
    debugPrint('Error revising beat $beatId: $e');
    return null;
  }
}

/// Update data klip (judul, deskripsi, edit_spec, status, hook_headline, start_ms, end_ms) ke backend PostgreSQL.
///
/// [invalidate] false = autosave frekuensi tinggi (media X/Y): jangan rebuild daftar klip
/// supaya timeline tidak me-reload dan menghapus segmen lokal.
/// Hasil PUT /clips — [conflict] true bila `error.code == CONFLICT` (bukan CANCELLED).
typedef ClipPutResult = ({
  bool ok,
  int? editRev,
  int? motionRev,
  bool conflict,
});

ClipPutResult _clipPutFail({
  int? editRev,
  int? motionRev,
  bool conflict = false,
}) =>
    (ok: false, editRev: editRev, motionRev: motionRev, conflict: conflict);

ClipPutResult _parseClipPutError(Object e) {
  if (e is DioException) {
    final data = e.response?.data;
    if (data is Map) {
      final err = data['error'];
      final code = err is Map ? err['code']?.toString() : null;
      // 409 dipakai Conflict dan Cancelled — bedakan lewat code.
      if (code == 'CONFLICT') {
        return _clipPutFail(
          conflict: true,
          editRev: (data['edit_rev'] as num?)?.toInt(),
          motionRev: (data['motion_rev'] as num?)?.toInt(),
        );
      }
    }
    final wrapped = e.error;
    if (wrapped is ApiException && wrapped.statusCode == 409) {
      final data = e.response?.data;
      if (data is Map) {
        final err = data['error'];
        final code = err is Map ? err['code']?.toString() : null;
        if (code == 'CONFLICT') {
          return _clipPutFail(
            conflict: true,
            editRev: (data['edit_rev'] as num?)?.toInt(),
            motionRev: (data['motion_rev'] as num?)?.toInt(),
          );
        }
      }
    }
  }
  return _clipPutFail();
}

Future<ClipPutResult> updateClipData(
  WidgetRef ref,
  String clipId,
  Map<String, dynamic> payload, {
  bool invalidate = true,
}) async {
  final api = ref.read(apiClientProvider);
  try {
    // Lindungi captions.overrides: PUT /clips memakai JSONB || per kunci top-level.
    final data = Map<String, dynamic>.from(payload);
    final edit = data['edit_spec'];
    if (edit is Map) {
      data['edit_spec'] = Map<String, dynamic>.from(edit)..remove('captions');
    }
    final res = await api.put<Map<String, dynamic>>('/clips/$clipId', data: data);
    final body = res.data;
    final editRev = (body?['edit_rev'] as num?)?.toInt();
    final motionRev = (body?['motion_rev'] as num?)?.toInt();
    ref.read(clipServerRevProvider.notifier).publish(
          clipId,
          editRev: editRev,
          motionRev: motionRev,
        );
    if (invalidate) {
      ref.invalidate(clipsProvider);
      ref.invalidate(allClipsProvider);
    }
    return (
      ok: true,
      editRev: editRev,
      motionRev: motionRev,
      conflict: false,
    );
  } catch (e) {
    debugPrint('Error updating clip $clipId: $e');
    return _parseClipPutError(e);
  }
}

/// Update pengaturan caption klip. Mengembalikan [editRev] server (biasanya tidak naik
/// untuk captions-only — lihat handler `/edit`).
Future<({bool ok, int? editRev})> updateClipCaptionSettings(
  WidgetRef ref,
  String clipId,
  CaptionEditSpec captionsSpec,
) async {
  final api = ref.read(apiClientProvider);
  try {
    final res = await api.put<Map<String, dynamic>>(
      '/clips/$clipId/edit',
      data: {'captions': captionsSpec.toJson()},
    );
    final editRev = (res.data?['edit_rev'] as num?)?.toInt();
    _publishEditRev(ref, clipId, editRev);
    ref.invalidate(clipCaptionsProvider(clipId));
    ref.invalidate(clipTranscriptProvider(clipId));
    ref.invalidate(clipsProvider);
    ref.invalidate(allClipsProvider);
    return (ok: true, editRev: editRev);
  } catch (e) {
    debugPrint('Error updating caption settings for clip $clipId: $e');
    return (ok: false, editRev: null);
  }
}

/// Simpan override kata per kata (ubah teks / sembunyikan kata / sisipkan kata) ke `edit_spec.captions.overrides` (PRD FR-65)
Future<({bool ok, int? editRev})> updateClipWordOverride(
  WidgetRef ref,
  String clipId,
  CaptionOverride newOverride,
) async {
  final api = ref.read(apiClientProvider);
  try {
    // 1. Ambil edit_spec saat ini
    final currentRes = await api.get<Map<String, dynamic>>(
      '/clips/$clipId/edit',
    );
    final currentEdit =
        currentRes.data?['edit_spec'] as Map<String, dynamic>? ?? {};
    final currentCaptions =
        currentEdit['captions'] as Map<String, dynamic>? ?? {};
    final rawOverrides = (currentCaptions['overrides'] as List<dynamic>? ?? [])
        .map((o) => CaptionOverride.fromJson(o as Map<String, dynamic>))
        .toList();

    // Hapus override lama untuk idx yang sama jika ada
    if (newOverride.idx != null) {
      rawOverrides.removeWhere((o) => o.idx == newOverride.idx);
    } else if (newOverride.afterIdx != null) {
      rawOverrides.removeWhere(
        (o) => o.afterIdx == newOverride.afterIdx && o.text == newOverride.text,
      );
    }

    // Tambahkan jika bukan reset (restore)
    if (newOverride.delete == true ||
        (newOverride.text != null && newOverride.text!.isNotEmpty) ||
        newOverride.afterIdx != null) {
      rawOverrides.add(newOverride);
    }

    final updatedCaptions = Map<String, dynamic>.from(currentCaptions);
    updatedCaptions['overrides'] = rawOverrides.map((o) => o.toJson()).toList();

    final res = await api.put<Map<String, dynamic>>(
      '/clips/$clipId/edit',
      data: {
        'captions': updatedCaptions,
        'clear_overrides': rawOverrides.isEmpty,
      },
    );

    final editRev = (res.data?['edit_rev'] as num?)?.toInt();
    _publishEditRev(ref, clipId, editRev);
    ref.read(captionOverrideRevProvider.notifier).bump(clipId);
    ref.invalidate(clipCaptionsProvider(clipId));
    ref.invalidate(clipTranscriptProvider(clipId));
    ref.invalidate(motionTextLayoutProvider(clipId));
    ref.invalidate(clipsProvider);
    ref.invalidate(allClipsProvider);
    return (ok: true, editRev: editRev);
  } catch (e) {
    debugPrint('Error updating word override for clip $clipId: $e');
    return (ok: false, editRev: null);
  }
}

/// Reset satu klip ke kondisi asli: hapus motion plan + edit_spec (media/caption/timeline).
/// Rentang start/end klip tetap. Preview motion cache ikut dibersihkan di server.
Future<bool> resetClipToOriginal(WidgetRef ref, String clipId) async {
  final api = ref.read(apiClientProvider);
  try {
    await api.post('/clips/$clipId/reset');
    ref.read(clipResetTicksProvider.notifier).bump(clipId);
    ref.invalidate(clipCaptionsProvider(clipId));
    ref.invalidate(clipTranscriptProvider(clipId));
    ref.invalidate(clipMediaProvider(clipId));
    ref.invalidate(motionTextLayoutProvider(clipId));
    ref.invalidate(clipsProvider);
    ref.invalidate(allClipsProvider);
    return true;
  } catch (e) {
    debugPrint('Error resetting clip $clipId: $e');
    return false;
  }
}

/// Reset seluruh override kata kembali ke transkrip asli Whisper (PRD FR-65).
Future<({bool ok, int? editRev})> resetClipWordOverrides(
  WidgetRef ref,
  String clipId,
) async {
  final api = ref.read(apiClientProvider);
  try {
    final currentRes = await api.get<Map<String, dynamic>>(
      '/clips/$clipId/edit',
    );
    final currentEdit =
        currentRes.data?['edit_spec'] as Map<String, dynamic>? ?? {};
    final currentCaptions =
        currentEdit['captions'] as Map<String, dynamic>? ?? {};

    final updatedCaptions = Map<String, dynamic>.from(currentCaptions);
    updatedCaptions['overrides'] = [];

    final res = await api.put<Map<String, dynamic>>(
      '/clips/$clipId/edit',
      data: {'captions': updatedCaptions, 'clear_overrides': true},
    );

    final editRev = (res.data?['edit_rev'] as num?)?.toInt();
    _publishEditRev(ref, clipId, editRev);
    ref.read(captionOverrideRevProvider.notifier).bump(clipId);
    ref.invalidate(clipCaptionsProvider(clipId));
    ref.invalidate(clipTranscriptProvider(clipId));
    ref.invalidate(motionTextLayoutProvider(clipId));
    ref.invalidate(clipsProvider);
    ref.invalidate(allClipsProvider);
    return (ok: true, editRev: editRev);
  } catch (e) {
    debugPrint('Error resetting word overrides for clip $clipId: $e');
    return (ok: false, editRev: null);
  }
}

/// Terapkan sekumpulan override kata sekaligus (untuk mode Full Text Paragraph Editor).
Future<({bool ok, int? editRev})> applyAllWordOverrides(
  WidgetRef ref,
  String clipId,
  List<CaptionOverride> overrides,
) async {
  final api = ref.read(apiClientProvider);
  try {
    final currentRes = await api.get<Map<String, dynamic>>(
      '/clips/$clipId/edit',
    );
    final currentEdit =
        currentRes.data?['edit_spec'] as Map<String, dynamic>? ?? {};
    final currentCaptions =
        currentEdit['captions'] as Map<String, dynamic>? ?? {};

    final updatedCaptions = Map<String, dynamic>.from(currentCaptions);
    updatedCaptions['overrides'] = overrides.map((o) => o.toJson()).toList();

    final res = await api.put<Map<String, dynamic>>(
      '/clips/$clipId/edit',
      data: {
        'captions': updatedCaptions,
        'clear_overrides': overrides.isEmpty,
      },
    );

    final editRev = (res.data?['edit_rev'] as num?)?.toInt();
    _publishEditRev(ref, clipId, editRev);
    ref.read(captionOverrideRevProvider.notifier).bump(clipId);
    ref.invalidate(clipCaptionsProvider(clipId));
    ref.invalidate(clipTranscriptProvider(clipId));
    ref.invalidate(motionTextLayoutProvider(clipId));
    ref.invalidate(clipsProvider);
    ref.invalidate(allClipsProvider);
    return (ok: true, editRev: editRev);
  } catch (e) {
    debugPrint('Error applying word overrides for clip $clipId: $e');
    return (ok: false, editRev: null);
  }
}

/// Usulan perbaikan typo satu kata transkrip dari AI.
class TypoFix {
  const TypoFix({
    required this.idx,
    required this.from,
    required this.to,
    this.reason = '',
  });

  final int idx;
  final String from;
  final String to;
  final String reason;

  factory TypoFix.fromJson(Map<String, dynamic> json) => TypoFix(
    idx: (json['idx'] as num).toInt(),
    from: json['from'] as String? ?? '',
    to: json['to'] as String? ?? '',
    reason: json['reason'] as String? ?? '',
  );
}

/// Minta usulan typo ke AI. [engine]: `gemini` (cloud, fallback Qwen) atau `qwen` (lokal).
/// [words]: pasangan idx → teks kata yang sedang tampil (sudah termasuk override).
Future<({List<TypoFix> fixes, String engine})> fetchTypoFixes(
  WidgetRef ref,
  String clipId, {
  required String engine,
  required Map<int, String> words,
}) async {
  final api = ref.read(apiClientProvider);
  final res = await api.post<Map<String, dynamic>>(
    '/clips/$clipId/transcript/fix-typos',
    data: {
      'engine': engine,
      'words': [
        for (final e in words.entries) {'idx': e.key, 'word': e.value},
      ],
    },
  );
  final data = res.data ?? const {};
  final fixes = (data['fixes'] as List<dynamic>? ?? [])
      .map((f) => TypoFix.fromJson(f as Map<String, dynamic>))
      .toList();
  return (fixes: fixes, engine: data['engine'] as String? ?? engine);
}

/// Terapkan teks pengganti per idx sebagai override, mempertahankan override lain.
Future<bool> applyTypoFixes(
  WidgetRef ref,
  String clipId,
  Map<int, String> replacements,
) async {
  if (replacements.isEmpty) return true;
  final api = ref.read(apiClientProvider);
  try {
    final currentRes = await api.get<Map<String, dynamic>>(
      '/clips/$clipId/edit',
    );
    final currentEdit =
        currentRes.data?['edit_spec'] as Map<String, dynamic>? ?? {};
    final currentCaptions =
        currentEdit['captions'] as Map<String, dynamic>? ?? {};
    final overrides = (currentCaptions['overrides'] as List<dynamic>? ?? [])
        .map((o) => CaptionOverride.fromJson(o as Map<String, dynamic>))
        .where((o) => o.idx == null || !replacements.containsKey(o.idx))
        .toList();
    for (final e in replacements.entries) {
      overrides.add(CaptionOverride(idx: e.key, text: e.value));
    }
    final put = await applyAllWordOverrides(ref, clipId, overrides);
    return put.ok;
  } catch (e) {
    debugPrint('Error applying typo fixes for clip $clipId: $e');
    return false;
  }
}

/// Mengatur batas awal (trim in) atau batas akhir (trim out) dari kata tertentu (PRD FR-46).
Future<({bool ok, int? editRev, int? motionRev})> trimClipBoundaries(
  WidgetRef ref,
  String clipId, {
  int? startMs,
  int? endMs,
}) async {
  final api = ref.read(apiClientProvider);
  try {
    final payload = <String, dynamic>{};
    if (startMs != null) payload['start_ms'] = startMs;
    if (endMs != null) payload['end_ms'] = endMs;

    final res =
        await api.put<Map<String, dynamic>>('/clips/$clipId', data: payload);
    final editRev = (res.data?['edit_rev'] as num?)?.toInt();
    final motionRev = (res.data?['motion_rev'] as num?)?.toInt();
    ref.read(clipServerRevProvider.notifier).publish(
          clipId,
          editRev: editRev,
          motionRev: motionRev,
        );
    ref.invalidate(clipsProvider);
    ref.invalidate(allClipsProvider);
    ref.invalidate(clipTranscriptProvider(clipId));
    ref.invalidate(clipCaptionsProvider(clipId));
    return (ok: true, editRev: editRev, motionRev: motionRev);
  } catch (e) {
    debugPrint('Error trimming clip $clipId: $e');
    return (ok: false, editRev: null, motionRev: null);
  }
}


/// Merender klip menjadi file MP4 1080p final dengan subtitle dan crop (PRD Ã‚Â§5.3 & FR-12)
/// Render final. [variant]: `motion` (dengan motion graphics AI) atau `plain` (video biasa).
Future<Map<String, dynamic>?> renderClipVideo(
  WidgetRef ref,
  String clipId, {
  String variant = 'motion',
}) async {
  final api = ref.read(apiClientProvider);
  try {
    final res = await api.post<Map<String, dynamic>>(
      '/clips/$clipId/render',
      data: {'variant': variant},
      options: Options(receiveTimeout: const Duration(minutes: 60)),
    );
    return res.data;
  } catch (e) {
    debugPrint('Error rendering clip $clipId ($variant): $e');
    return null;
  }
}

/// Batalkan render export aktif untuk klip ini.
Future<bool> cancelClipRender(WidgetRef ref, String clipId) async {
  final api = ref.read(apiClientProvider);
  try {
    await api.post('/clips/$clipId/render/cancel');
    return true;
  } catch (e) {
    debugPrint('Error cancelling clip render $clipId: $e');
    return false;
  }
}

/// Progres render final yang sedang berjalan (`stage`, `percent`).
Future<Map<String, dynamic>?> fetchRenderProgress(
  WidgetRef ref,
  String clipId,
  String variant,
) async {
  final api = ref.read(apiClientProvider);
  try {
    final res = await api.get<Map<String, dynamic>>(
      '/clips/$clipId/render/progress',
      queryParameters: {'variant': variant},
    );
    return res.data;
  } catch (_) {
    return null;
  }
}

/// Mengunduh / menyalin video hasil render ke Downloads (desktop) atau browser
/// (web). [localRenderPath] dipakai di desktop bila file sudah ada di mesin yang
/// sama (hindari unduh HTTP ~ratusan MB). Mengembalikan path + pesan error.
Future<({String? path, String? error})> downloadRenderedClip(
  WidgetRef ref, {
  required String downloadUrl,
  required String fileName,
  String? localRenderPath,
  void Function(int received, int total)? onProgress,
}) async {
  try {
    var safeName = fileName.replaceAll(RegExp(r'[\\/:*?"<>|]'), '_');
    if (!safeName.toLowerCase().endsWith('.mp4')) safeName += '.mp4';

    // Desktop + path lokal: salin file (cepat). Path relatif dari daemon
    // di-resolve; bila tidak ketemu → unduh HTTP (bukan gagal keras).
    String? preferNear = localRenderPath;
    if (!kIsWeb &&
        localRenderPath != null &&
        localRenderPath.isNotEmpty) {
      try {
        final saved = await saveLocalFile(
          sourcePath: localRenderPath,
          fileName: safeName,
          onProgress: onProgress,
        );
        if (saved != null) return (path: saved, error: null);
      } catch (e) {
        final diskFull = e is StateError &&
            (e.message.contains('Disk penuh') || e.message.contains('penuh'));
        if (diskFull) rethrow;
        debugPrint('Local render copy skipped, fallback HTTP: $e');
        preferNear = null;
      }
    }

    final dio = ref.read(dioProvider);
    var url = resolveMediaUrl(dio.options.baseUrl, downloadUrl);
    // Bust cache browser (web) agar unduhan tidak mendapat file lama.
    if (!url.contains('?')) {
      url = '$url?v=${DateTime.now().millisecondsSinceEpoch}';
    } else if (!url.contains('v=')) {
      url = '$url&v=${DateTime.now().millisecondsSinceEpoch}';
    }
    final saved = await saveRemoteFile(
      dio,
      url: url,
      fileName: safeName,
      onProgress: onProgress,
      preferNearPath: preferNear,
    );
    return (path: saved, error: null);
  } catch (e) {
    debugPrint('Error downloading rendered clip: $e');
    final msg = e is StateError
        ? e.message
        : e.toString().replaceFirst(RegExp(r'^Exception:\s*'), '');
    return (path: null, error: msg);
  }
}

/// URL absolut untuk path media server (`/media/...`, `/api/v1/...`).
String resolveMediaUrl(String apiBaseUrl, String path) {
  if (path.startsWith('http')) return path;
  return '${apiBaseUrl.replaceAll(RegExp(r'/api/v1/?$'), '')}$path';
}

/// Status global task background/bake aktif yang terlihat meski pengguna berpindah layar (§14.12),
/// dengan perlindungan monotonic `event_sequence` agar event stale WebSocket/polling ditolak (§14.10).
class ActiveBakeTask {
  const ActiveBakeTask({
    required this.taskKey,
    required this.clipId,
    required this.title,
    this.stage = 'idle',
    this.phase,
    this.detail,
    this.percent,
    this.queuePosition,
    this.waitReason,
    this.etaSeconds,
    this.elapsedMs,
    this.stalled = false,
    this.canCancel = true,
    this.done = false,
    this.failed = false,
    this.cancelled = false,
    this.eventSequence = 0,
    this.technicalError,
  });

  final String taskKey;
  final String clipId;
  final String title;
  final String stage;
  final String? phase;
  final String? detail;
  final double? percent;
  final int? queuePosition;
  final String? waitReason;
  final int? etaSeconds;
  final int? elapsedMs;
  final bool stalled;
  final bool canCancel;
  final bool done;
  final bool failed;
  final bool cancelled;
  final int eventSequence;
  final String? technicalError;

  bool get isActive => !done;

  ActiveBakeTask copyWith({
    String? title,
    String? stage,
    String? phase,
    String? detail,
    double? percent,
    bool clearPercent = false,
    int? queuePosition,
    String? waitReason,
    int? etaSeconds,
    bool clearEta = false,
    int? elapsedMs,
    bool? stalled,
    bool? canCancel,
    bool? done,
    bool? failed,
    bool? cancelled,
    int? eventSequence,
    String? technicalError,
  }) {
    return ActiveBakeTask(
      taskKey: taskKey,
      clipId: clipId,
      title: title ?? this.title,
      stage: stage ?? this.stage,
      phase: phase ?? this.phase,
      detail: detail ?? this.detail,
      percent: clearPercent ? null : (percent ?? this.percent),
      queuePosition: queuePosition ?? this.queuePosition,
      waitReason: waitReason ?? this.waitReason,
      etaSeconds: clearEta ? null : (etaSeconds ?? this.etaSeconds),
      elapsedMs: elapsedMs ?? this.elapsedMs,
      stalled: stalled ?? this.stalled,
      canCancel: canCancel ?? this.canCancel,
      done: done ?? this.done,
      failed: failed ?? this.failed,
      cancelled: cancelled ?? this.cancelled,
      eventSequence: eventSequence ?? this.eventSequence,
      technicalError: technicalError ?? this.technicalError,
    );
  }
}

class ActiveBakeTaskNotifier extends Notifier<ActiveBakeTask?> {
  @override
  ActiveBakeTask? build() => null;

  void start({
    required String taskKey,
    required String clipId,
    required String title,
    String? detail,
  }) {
    state = ActiveBakeTask(
      taskKey: taskKey,
      clipId: clipId,
      title: title,
      stage: 'preparing',
      detail: detail,
      eventSequence: state?.eventSequence ?? 0,
    );
  }

  /// Terapkan pembaruan progres dari `/ws` atau HTTP polling dengan pengecekan
  /// `event_sequence` monotonik (`seq > lastSeq` saat task sama).
  bool applyProgressPayload(
    String key,
    Map<String, dynamic> data, {
    int? eventSequence,
  }) {
    final cur = state;
    if (cur == null) return false;
    if (cur.taskKey != key && key != cur.clipId) return false;

    final incomingSeq =
        eventSequence ?? (data['event_sequence'] as num?)?.toInt() ?? 0;
    if (incomingSeq > 0 && cur.eventSequence > 0 && incomingSeq < cur.eventSequence) {
      return false;
    }

    final stage = data['stage']?.toString() ?? cur.stage;
    if (stage == 'idle' && cur.done) return false;
    final done = data['done'] == true ||
        stage == 'done' ||
        stage == 'error' ||
        stage == 'cancelled';
    final pct = (data['percent'] as num?)?.toDouble();
    final eta = (data['eta_s'] as num?)?.toInt();
    final elapsed = (data['elapsed_ms'] as num?)?.toInt();
    final phase = data['phase']?.toString();
    final isStalled = data['stalled'] == true || phase == 'stalled';

    state = cur.copyWith(
      stage: stage,
      phase: phase,
      detail: data['detail']?.toString(),
      percent: stage == 'idle' ? null : pct,
      clearPercent: stage == 'idle',
      queuePosition: (data['queue_position'] as num?)?.toInt(),
      waitReason: data['wait_reason']?.toString(),
      etaSeconds: eta,
      clearEta: eta == null && stage == 'idle',
      elapsedMs: elapsed,
      stalled: isStalled,
      canCancel: data['can_cancel'] as bool? ?? cur.canCancel,
      done: done,
      failed: stage == 'error',
      cancelled: stage == 'cancelled',
      eventSequence: incomingSeq > cur.eventSequence ? incomingSeq : cur.eventSequence,
      technicalError: data['error']?.toString(),
    );
    return true;
  }

  void finish({
    required bool success,
    bool cancelled = false,
    String? detail,
    String? technicalError,
  }) {
    final cur = state;
    if (cur == null) return;
    state = cur.copyWith(
      stage: cancelled ? 'cancelled' : (success ? 'done' : 'error'),
      percent: success ? 100 : cur.percent,
      detail: detail ?? cur.detail,
      done: true,
      failed: !success && !cancelled,
      cancelled: cancelled,
      technicalError: technicalError,
    );
  }

  void clear() {
    state = null;
  }
}

final activeBakeTaskProvider =
    NotifierProvider<ActiveBakeTaskNotifier, ActiveBakeTask?>(
  ActiveBakeTaskNotifier.new,
);

/// Ambil paket diagnostik ter-redaksi dari daemon (`GET /api/v1/diagnostics/bundle`, §24.5).
Future<Map<String, dynamic>?> fetchDiagnosticBundle(WidgetRef ref) async {
  final api = ref.read(apiClientProvider);
  try {
    final res = await api.get<Map<String, dynamic>>('/diagnostics/bundle');
    return res.data;
  } catch (e) {
    debugPrint('Error fetching diagnostics bundle: $e');
    return null;
  }
}