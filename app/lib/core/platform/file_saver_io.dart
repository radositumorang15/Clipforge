import 'dart:io';

import 'package:dio/dio.dart';

/// `true` bila file hasil unduhan bisa dibuka / ditunjukkan di file manager.
bool get canRevealSavedFiles => Platform.isWindows;

/// Unduh [url] ke folder tujuan (Downloads bila muat). Mengembalikan path file.
Future<String?> saveRemoteFile(
  Dio dio, {
  required String url,
  required String fileName,
  ProgressCallback? onProgress,
  String? preferNearPath,
}) async {
  final destDir = await _resolveDestDir(
    neededBytesHint: null,
    preferNearPath: preferNearPath,
  );
  final target = _uniquePath(destDir, fileName);
  try {
    await dio.download(url, target, onReceiveProgress: onProgress);
    return target;
  } on DioException catch (e) {
    final underlying = e.error;
    if (underlying is FileSystemException && _isDiskFull(underlying)) {
      final fallback = await _fallbackDir(
        preferNearPath: preferNearPath,
        exclude: destDir,
      );
      if (fallback != null) {
        final alt = _uniquePath(fallback, fileName);
        await dio.download(url, alt, onReceiveProgress: onProgress);
        return alt;
      }
      throw StateError(
        'Disk penuh di "$destDir". Bebaskan ruang lalu coba lagi.',
      );
    }
    rethrow;
  } on FileSystemException catch (e) {
    if (_isDiskFull(e)) {
      throw StateError(
        'Disk penuh di "$destDir". Bebaskan ruang lalu coba lagi.',
      );
    }
    rethrow;
  }
}

/// Cari file render lokal meski API memberi path relatif (`./workspace/...`).
String? resolveExistingLocalFile(String raw) {
  final sep = Platform.pathSeparator;
  final normalized = raw
      .replaceAll('/', sep)
      .replaceAll('\\', sep)
      .replaceFirst(RegExp(r'^\.[/\\]'), '');
  final candidates = <String>{
    raw,
    normalized,
    if (!File(normalized).isAbsolute) ...[
      '${Directory.current.path}$sep$normalized',
      '${Directory.current.parent.path}$sep$normalized',
      // Flutter desktop sering jalan dari `app/`; workspace ada di parent project.
      '${Directory.current.parent.path}${sep}workspace${sep}renders'
          '$sep${normalized.split(sep).last}',
      '${Directory.current.path}${sep}workspace${sep}renders'
          '$sep${normalized.split(sep).last}',
    ],
  };
  for (final c in candidates) {
    final f = File(c);
    if (f.existsSync()) return f.absolute.path;
  }
  return null;
}

/// Simpan bytes (mis. ZIP pack) ke folder Downloads.
Future<String?> saveBytesFile({
  required List<int> bytes,
  required String fileName,
  ProgressCallback? onProgress,
}) async {
  final size = bytes.length;
  final destDir = await _resolveDestDir(neededBytesHint: size);
  final target = _uniquePath(destDir, fileName);
  try {
    onProgress?.call(0, size);
    await File(target).writeAsBytes(bytes, flush: true);
    onProgress?.call(size, size);
    return target;
  } on FileSystemException catch (e) {
    if (_isDiskFull(e)) {
      final fallback = await _fallbackDir(exclude: destDir, neededBytes: size);
      if (fallback != null) {
        final alt = _uniquePath(fallback, fileName);
        await File(alt).writeAsBytes(bytes, flush: true);
        onProgress?.call(size, size);
        return alt;
      }
      throw StateError(
        'Disk penuh di "$destDir". Bebaskan ruang lalu coba lagi.',
      );
    }
    rethrow;
  }
}

/// Salin file lokal (hasil render di mesin yang sama) ke folder tujuan.
Future<String?> saveLocalFile({
  required String sourcePath,
  required String fileName,
  ProgressCallback? onProgress,
}) async {
  final resolved = resolveExistingLocalFile(sourcePath) ?? sourcePath;
  final src = File(resolved);
  if (!src.existsSync()) {
    throw StateError('File render tidak ditemukan: $sourcePath');
  }
  final size = src.lengthSync();
  final destDir = await _resolveDestDir(
    neededBytesHint: size,
    preferNearPath: sourcePath,
  );
  final target = _uniquePath(destDir, fileName);
  try {
    onProgress?.call(0, size);
    await src.copy(target);
    onProgress?.call(size, size);
    return target;
  } on FileSystemException catch (e) {
    if (_isDiskFull(e)) {
      final fallback = await _fallbackDir(
        preferNearPath: sourcePath,
        exclude: destDir,
        neededBytes: size,
      );
      if (fallback != null) {
        final alt = _uniquePath(fallback, fileName);
        await src.copy(alt);
        onProgress?.call(size, size);
        return alt;
      }
      final free = await _freeBytes(destDir);
      final needMb = (size / (1024 * 1024)).ceil();
      final freeMb = free == null
          ? '?'
          : (free / (1024 * 1024)).floor().toString();
      throw StateError(
        'Disk penuh: butuh ~$needMb MB, tersisa ~$freeMb MB di "$destDir".',
      );
    }
    rethrow;
  }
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

String _downloadsDir() {
  final home = Platform.isWindows
      ? Platform.environment['USERPROFILE']
      : Platform.environment['HOME'];
  if (home != null) {
    final d = Directory('$home${Platform.pathSeparator}Downloads');
    if (d.existsSync()) return d.path;
  }
  return Directory.current.path;
}

Future<String> _resolveDestDir({
  required int? neededBytesHint,
  String? preferNearPath,
}) async {
  final downloads = _downloadsDir();
  if (neededBytesHint == null) return downloads;
  final free = await _freeBytes(downloads);
  // Sisakan ~50 MB headroom agar copy tidak mepet.
  if (free == null || free > neededBytesHint + 50 * 1024 * 1024) {
    return downloads;
  }
  final fallback = await _fallbackDir(
    preferNearPath: preferNearPath,
    exclude: downloads,
    neededBytes: neededBytesHint,
  );
  return fallback ?? downloads;
}

Future<String?> _fallbackDir({
  String? preferNearPath,
  String? exclude,
  int? neededBytes,
}) async {
  final candidates = <String>[];
  if (preferNearPath != null && preferNearPath.isNotEmpty) {
    candidates.add(File(preferNearPath).parent.path);
  }
  // Folder Export di drive kerja (sering D: di setup ClipForge).
  final workExports = Directory(
    '${Directory.current.path}${Platform.pathSeparator}exports',
  );
  if (!workExports.existsSync()) {
    try {
      workExports.createSync(recursive: true);
    } catch (_) {}
  }
  if (workExports.existsSync()) candidates.add(workExports.path);

  for (final dir in candidates) {
    if (exclude != null && _samePath(dir, exclude)) continue;
    if (neededBytes != null) {
      final free = await _freeBytes(dir);
      if (free != null && free <= neededBytes + 50 * 1024 * 1024) continue;
    }
    return dir;
  }
  return null;
}

String _uniquePath(String dir, String fileName) {
  final dot = fileName.lastIndexOf('.');
  final base = dot > 0 ? fileName.substring(0, dot) : fileName;
  final ext = dot > 0 ? fileName.substring(dot) : '';
  var target = '$dir${Platform.pathSeparator}$fileName';
  var counter = 1;
  while (File(target).existsSync()) {
    target = '$dir${Platform.pathSeparator}${base}_$counter$ext';
    counter++;
  }
  return target;
}

bool _isDiskFull(FileSystemException e) {
  final code = e.osError?.errorCode;
  // Windows: ERROR_HANDLE_DISK_FULL=39, ERROR_DISK_FULL=112
  // POSIX: ENOSPC=28
  return code == 39 || code == 112 || code == 28;
}

bool _samePath(String a, String b) {
  String norm(String p) =>
      p.replaceAll('/', Platform.pathSeparator).toLowerCase().trim();
  return norm(a) == norm(b);
}

Future<int?> _freeBytes(String path) async {
  try {
    if (Platform.isWindows) {
      final root = _windowsDriveRoot(path);
      if (root == null) return null;
      final letter = root[0];
      final r = await Process.run('powershell', [
        '-NoProfile',
        '-Command',
        '(Get-PSDrive -Name $letter).Free',
      ]);
      if (r.exitCode != 0) return null;
      return int.tryParse(r.stdout.toString().trim());
    }
    // Linux/macOS: `df -k` → available KB on that mount.
    final r = await Process.run('df', ['-k', path]);
    if (r.exitCode != 0) return null;
    final lines = r.stdout.toString().trim().split('\n');
    if (lines.length < 2) return null;
    final parts = lines.last.trim().split(RegExp(r'\s+'));
    if (parts.length < 4) return null;
    final availKb = int.tryParse(parts[3]);
    return availKb == null ? null : availKb * 1024;
  } catch (_) {
    return null;
  }
}

String? _windowsDriveRoot(String path) {
  if (path.length >= 2 && path[1] == ':') {
    return '${path[0]}:\\';
  }
  return null;
}
