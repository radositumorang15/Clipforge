// Providers Riverpod untuk sinkronisasi state data nyata antara backend dan frontend.

import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import '../models/caption.dart';
import '../models/clip.dart';
import '../models/source.dart';
import '../network/api_client.dart';

/// Notifier untuk ID sumber video yang sedang aktif diproses di Studio.
class ActiveSourceIdNotifier extends Notifier<String?> {
  @override
  String? build() => null;

  void setSourceId(String? id) {
    state = id;
  }
}

final activeSourceIdProvider =
    NotifierProvider<ActiveSourceIdNotifier, String?>(ActiveSourceIdNotifier.new);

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

/// Provider kandidat klip nyata berdasarkan source_id.
/// Jika source_id null atau 'all', mengambil seluruh klip dari seluruh sumber di database PostgreSQL.
final clipsProvider =
    FutureProvider.autoDispose.family<List<Clip>, String?>((ref, sourceId) async {
  final api = ref.watch(apiClientProvider);

  try {
    if (sourceId == null || sourceId == 'all') {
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
final analyticsProvider = FutureProvider.autoDispose<Map<String, dynamic>>((ref) async {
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
final backendSettingsProvider = FutureProvider.autoDispose<Map<String, dynamic>>((ref) async {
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
final scheduledClipsProvider = FutureProvider.autoDispose<List<Clip>>((ref) async {
  try {
    final allClips = await ref.watch(allClipsProvider.future);
    if (allClips.isNotEmpty) {
      return allClips
          .where((c) =>
              c.status == ClipStatus.approved ||
              c.status == ClipStatus.rendered ||
              c.status == ClipStatus.candidate)
          .toList();
    }
    final clips = await ref.watch(clipsProvider(null).future);
    return clips
        .where((c) =>
            c.status == ClipStatus.approved ||
            c.status == ClipStatus.rendered ||
            c.status == ClipStatus.candidate)
        .toList();
  } catch (_) {
    return [];
  }
});

/// Provider pemeriksaan kesehatan sistem nyata (Doctor Check).
final systemHealthProvider = FutureProvider.autoDispose<Map<String, dynamic>>((ref) async {
  final api = ref.watch(apiClientProvider);
  try {
    final healthRes = await api.get<Map<String, dynamic>>('/health');
    return healthRes.data ?? {'status': 'healthy'};
  } catch (e) {
    return {'status': 'offline', 'error': e.toString()};
  }
});

/// Provider data auto caption untuk sebuah klip (FR-62, FR-63, FR-67)
final clipCaptionsProvider =
    FutureProvider.autoDispose.family<ClipCaptionsData?, String>((ref, clipId) async {
  final api = ref.watch(apiClientProvider);
  try {
    final res = await api.get<Map<String, dynamic>>('/clips/$clipId/captions');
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
