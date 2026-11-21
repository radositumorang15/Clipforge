import 'dart:async';
import 'dart:js_interop';
import 'dart:typed_data';

import 'package:dio/dio.dart';
import 'package:web/web.dart' as web;

/// Browser tidak memberi akses ke file manager.
bool get canRevealSavedFiles => false;

/// Unduh [url] lewat XHR (agar progres terlihat), lalu serahkan ke browser
/// sebagai download bernama [fileName]. Mengembalikan nama file.
Future<String?> saveRemoteFile(
  Dio dio, {
  required String url,
  required String fileName,
  ProgressCallback? onProgress,
  String? preferNearPath,
}) async {
  // preferNearPath diabaikan di web (tidak ada akses filesystem lokal).
  final res = await dio.get<List<int>>(
    url,
    options: Options(
      responseType: ResponseType.bytes,
      headers: {'Accept': '*/*'},
    ),
    onReceiveProgress: onProgress,
  );
  final data = res.data;
  if (data == null || data.isEmpty) return null;
  final bytes = data is Uint8List ? data : Uint8List.fromList(data);

  final blob = web.Blob(
    <JSAny>[bytes.toJS].toJS,
    web.BlobPropertyBag(type: _mimeOf(fileName)),
  );
  final objectUrl = web.URL.createObjectURL(blob);
  final anchor = web.HTMLAnchorElement()
    ..href = objectUrl
    ..download = fileName
    ..style.display = 'none';
  web.document.body?.append(anchor);
  anchor.click();
  anchor.remove();
  // Beri waktu browser mulai menyalin blob sebelum URL-nya dilepas.
  Timer(const Duration(minutes: 1), () => web.URL.revokeObjectURL(objectUrl));
  return fileName;
}

/// Simpan bytes sebagai unduhan browser.
Future<String?> saveBytesFile({
  required List<int> bytes,
  required String fileName,
  ProgressCallback? onProgress,
}) async {
  final data = bytes is Uint8List ? bytes : Uint8List.fromList(bytes);
  onProgress?.call(0, data.length);
  final blob = web.Blob(
    <JSAny>[data.toJS].toJS,
    web.BlobPropertyBag(type: _mimeOf(fileName)),
  );
  final objectUrl = web.URL.createObjectURL(blob);
  final anchor = web.HTMLAnchorElement()
    ..href = objectUrl
    ..download = fileName
    ..style.display = 'none';
  web.document.body?.append(anchor);
  anchor.click();
  anchor.remove();
  Timer(const Duration(minutes: 1), () => web.URL.revokeObjectURL(objectUrl));
  onProgress?.call(data.length, data.length);
  return fileName;
}

/// Web tidak bisa menyalin file lokal dari path render server.
Future<String?> saveLocalFile({
  required String sourcePath,
  required String fileName,
  ProgressCallback? onProgress,
}) async =>
    null;

void revealSavedFile(String path) {}

void openSavedFile(String path) {}

/// Buka URL di tab baru.
void openExternalUrl(String url) {
  web.window.open(url, '_blank');
}

String _mimeOf(String name) {
  final n = name.toLowerCase();
  if (n.endsWith('.mp4') || n.endsWith('.m4v')) return 'video/mp4';
  if (n.endsWith('.webm')) return 'video/webm';
  if (n.endsWith('.mov')) return 'video/quicktime';
  if (n.endsWith('.zip')) return 'application/zip';
  return 'application/octet-stream';
}
