import 'package:dio/dio.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../models/media_overlay.dart';
import '../network/api_client.dart';

ApiException _wrap(Object e) {
  if (e is DioException) {
    final err = e.error;
    if (err is ApiException) return err;
    return ApiException(message: e.message ?? e.toString(), originalError: e);
  }
  return ApiException(message: e.toString());
}

/// Library media satu klip, terbaru dulu.
final clipMediaProvider =
    FutureProvider.autoDispose.family<List<MediaItem>, String>((ref, clipId) async {
  final api = ref.watch(apiClientProvider);
  final res = await api.get<Map<String, dynamic>>('/clips/$clipId/media');
  final items = res.data?['items'] as List? ?? const [];
  return items
      .whereType<Map>()
      .map((m) => MediaItem.fromJson(Map<String, dynamic>.from(m)))
      .toList();
});

/// Status API key stok: `{pexels: bool, pixabay: bool}`.
final stockKeysProvider = FutureProvider.autoDispose<Map<String, bool>>((ref) async {
  final api = ref.watch(apiClientProvider);
  final res = await api.get<Map<String, dynamic>>('/stock/keys');
  return {
    'pexels': res.data?['pexels'] == true,
    'pixabay': res.data?['pixabay'] == true,
  };
});

/// Impor file lokal (file picker / drag & drop). Mengembalikan item yang berhasil.
Future<List<MediaItem>> importClipMedia(
    WidgetRef ref, String clipId, List<String> paths) async {
  final api = ref.read(apiClientProvider);
  try {
    final res = await api.post<Map<String, dynamic>>(
      '/clips/$clipId/media/import',
      data: {'paths': paths},
    );
    ref.invalidate(clipMediaProvider(clipId));
    return (res.data?['items'] as List? ?? const [])
        .whereType<Map>()
        .map((m) => MediaItem.fromJson(Map<String, dynamic>.from(m)))
        .toList();
  } catch (e) {
    throw _wrap(e);
  }
}

/// Upload byte mentah, mis. gambar dari clipboard / file picker web.
Future<MediaItem> uploadClipMedia(
    WidgetRef ref, String clipId, Uint8List bytes, String name) async {
  final api = ref.read(apiClientProvider);
  try {
    // Web: kirim Uint8List langsung (BrowserXHR buffer). Desktop: Stream + length.
    final res = await api.dio.post<Map<String, dynamic>>(
      '/clips/$clipId/media/upload',
      queryParameters: {'name': name},
      data: kIsWeb ? bytes : Stream<List<int>>.value(bytes),
      options: Options(
        contentType: 'application/octet-stream',
        headers: {if (!kIsWeb) Headers.contentLengthHeader: bytes.length},
      ),
    );
    ref.invalidate(clipMediaProvider(clipId));
    return MediaItem.fromJson(res.data?['item'] as Map<String, dynamic>? ?? {});
  } catch (e) {
    throw _wrap(e);
  }
}

Future<void> deleteClipMedia(WidgetRef ref, String clipId, String name) async {
  final api = ref.read(apiClientProvider);
  try {
    await api.delete<Map<String, dynamic>>(
        '/clips/$clipId/media/${Uri.encodeComponent(name)}');
    ref.invalidate(clipMediaProvider(clipId));
  } catch (e) {
    throw _wrap(e);
  }
}

/// Potong latar (rembg) menjadi stiker PNG transparan; [atS] = detik frame bila video.
Future<MediaItem> cutoutClipMedia(
    WidgetRef ref, String clipId, String name, {double? atS}) async {
  final api = ref.read(apiClientProvider);
  try {
    final res = await api.post<Map<String, dynamic>>(
      '/clips/$clipId/media/${Uri.encodeComponent(name)}/cutout',
      data: {'at_s': ?atS},
    );
    ref.invalidate(clipMediaProvider(clipId));
    return MediaItem.fromJson(res.data?['item'] as Map<String, dynamic>? ?? {});
  } catch (e) {
    throw _wrap(e);
  }
}

Future<List<StockResult>> searchStock(
    WidgetRef ref, String query, {String kind = 'video', int page = 1}) async {
  final api = ref.read(apiClientProvider);
  try {
    final res = await api.get<Map<String, dynamic>>(
      '/stock/search',
      queryParameters: {'q': query, 'kind': kind, 'page': page},
    );
    return (res.data?['results'] as List? ?? const [])
        .whereType<Map>()
        .map((m) => StockResult.fromJson(Map<String, dynamic>.from(m)))
        .toList();
  } catch (e) {
    throw _wrap(e);
  }
}

Future<MediaItem> downloadStock(
    WidgetRef ref, String clipId, StockResult r, {String? nameHint}) async {
  final api = ref.read(apiClientProvider);
  try {
    final res = await api.post<Map<String, dynamic>>(
      '/clips/$clipId/media/stock',
      data: {
        'download_url': r.downloadUrl,
        'kind': r.kind,
        'provider': r.provider,
        'id': r.id,
        'author': r.author,
        'page_url': r.pageUrl,
        'name_hint': ?nameHint,
      },
    );
    ref.invalidate(clipMediaProvider(clipId));
    return MediaItem.fromJson(res.data?['item'] as Map<String, dynamic>? ?? {});
  } catch (e) {
    throw _wrap(e);
  }
}

Future<void> saveStockKeys(WidgetRef ref, {String? pexels, String? pixabay}) async {
  final api = ref.read(apiClientProvider);
  try {
    await api.put<Map<String, dynamic>>('/stock/keys', data: {
      'pexels': ?pexels,
      'pixabay': ?pixabay,
    });
    ref.invalidate(stockKeysProvider);
  } catch (e) {
    throw _wrap(e);
  }
}

/// Slot aset kosong rekomendasi AI (ms absolut). Mengembalikan `(slots, engine)`.
Future<(List<Map<String, dynamic>>, String)> suggestBroll(
  WidgetRef ref,
  String clipId, {
  int variant = 0,
  String? styleId,
}) async {
  final api = ref.read(apiClientProvider);
  try {
    final res = await api.post<Map<String, dynamic>>(
      '/clips/$clipId/broll-suggest',
      data: {
        'variant': variant,
        if (styleId != null && styleId.isNotEmpty) 'style_id': styleId,
      },
    );
    final slots = (res.data?['slots'] as List? ?? const [])
        .whereType<Map>()
        .map((m) => Map<String, dynamic>.from(m))
        .toList();
    return (slots, res.data?['engine'] as String? ?? '');
  } catch (e) {
    throw _wrap(e);
  }
}
