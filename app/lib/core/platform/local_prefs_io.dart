import 'dart:convert';
import 'dart:io';

File _prefsFile() {
  final sep = Platform.pathSeparator;
  final base = Platform.isWindows
      ? (Platform.environment['APPDATA'] ??
          Platform.environment['USERPROFILE'] ??
          Directory.systemTemp.path)
      : (Platform.environment['XDG_CONFIG_HOME'] ??
          Platform.environment['HOME'] ??
          Directory.systemTemp.path);
  final dirName = Platform.isWindows ? 'ClipForge' : '.clipforge';
  return File('$base$sep$dirName${sep}prefs.json');
}

Map<String, dynamic> _readAll() {
  try {
    final file = _prefsFile();
    if (!file.existsSync()) return <String, dynamic>{};
    final decoded = jsonDecode(file.readAsStringSync());
    if (decoded is Map<String, dynamic>) return decoded;
  } catch (_) {
    // Abaikan error IO/JSON korup agar UI tetap aman.
  }
  return <String, dynamic>{};
}

void _writeAll(Map<String, dynamic> data) {
  try {
    final file = _prefsFile();
    if (!file.parent.existsSync()) {
      file.parent.createSync(recursive: true);
    }
    file.writeAsStringSync(jsonEncode(data), flush: true);
  } catch (_) {
    // Abaikan error IO (mis. lingkungan test/sandbox read-only).
  }
}

/// Membaca daftar string tersimpan untuk [key]. Mengembalikan list kosong bila belum ada.
List<String> loadStringListPref(String key) {
  final raw = _readAll()[key];
  if (raw is List) {
    return raw.map((e) => e.toString()).toList();
  }
  return const <String>[];
}

/// Menyimpan daftar string untuk [key] secara persisten.
void saveStringListPref(String key, List<String> values) {
  final all = _readAll();
  all[key] = values;
  _writeAll(all);
}
