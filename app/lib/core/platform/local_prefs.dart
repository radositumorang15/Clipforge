// Penyimpanan preferensi ringan lintas platform (tanpa dependensi eksternal).
// Desktop/Mobile: JSON file di direktori konfigurasi pengguna.
// Web: window.localStorage.

export 'local_prefs_io.dart'
    if (dart.library.js_interop) 'local_prefs_web.dart';
