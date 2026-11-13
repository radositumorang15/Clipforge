import 'dart:io';

import 'package:dio/dio.dart';

/// `true` bila file hasil unduhan bisa dibuka / ditunjukkan di file manager.
bool get canRevealSavedFiles => Platform.isWindows;

/// Unduh [url] ke folder Downloads pengguna. Mengembalikan path file tersimpan.
Future<String?> saveRemoteFile(
  Dio dio, {
  required String url,
  required String fileName,
  ProgressCallback? onProgress,
}) async {
  String? downloadsDir;
  final home = Platform.isWindows
      ? Platform.environment['USERPROFILE']
      : Platform.environment['HOME'];
  if (home != null) {
    final d = Directory('$home${Platform.pathSeparator}Downloads');
    if (d.existsSync()) downloadsDir = d.path;
  }
  downloadsDir ??= Directory.current.path;

  final dot = fileName.lastIndexOf('.');
  final base = dot > 0 ? fileName.substring(0, dot) : fileName;
  final ext = dot > 0 ? fileName.substring(dot) : '';
  var target = '$downloadsDir${Platform.pathSeparator}$fileName';
  var counter = 1;
  while (File(target).existsSync()) {
    target = '$downloadsDir${Platform.pathSeparator}${base}_$counter$ext';
    counter++;
  }

  await dio.download(url, target, onReceiveProgress: onProgress);
  return target;
}

/// Tampilkan file di Explorer (file terpilih).
void revealSavedFile(String path) {
  if (Platform.isWindows) Process.run('explorer.exe', ['/select,', path]);
}

/// Buka file dengan aplikasi bawaan.
void openSavedFile(String path) {
  if (Platform.isWindows) Process.run('explorer.exe', [path]);
}

/// Buka URL di browser bawaan.
void openExternalUrl(String url) {
  if (Platform.isWindows) {
    Process.run('rundll32', ['url.dll,FileProtocolHandler', url]);
  } else if (Platform.isMacOS) {
    Process.run('open', [url]);
  } else if (Platform.isLinux) {
    Process.run('xdg-open', [url]);
  }
}
