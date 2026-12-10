import 'dart:convert';

import 'package:web/web.dart' as web;

const _kStoragePrefix = 'clipforge_pref_';

/// Membaca daftar string tersimpan untuk [key] dari `localStorage`.
List<String> loadStringListPref(String key) {
  try {
    final raw = web.window.localStorage.getItem('$_kStoragePrefix$key');
    if (raw == null || raw.isEmpty) return const <String>[];
    final decoded = jsonDecode(raw);
    if (decoded is List) {
      return decoded.map((e) => e.toString()).toList();
    }
  } catch (_) {}
  return const <String>[];
}

/// Menyimpan daftar string untuk [key] ke `localStorage`.
void saveStringListPref(String key, List<String> values) {
  try {
    web.window.localStorage.setItem('$_kStoragePrefix$key', jsonEncode(values));
  } catch (_) {}
}
