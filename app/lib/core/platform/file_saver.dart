// Simpan / buka file hasil export secara lintas platform.
// Desktop: tulis ke folder Downloads dan buka lewat Explorer.
// Web: unduh lewat browser (Blob + <a download>) dan buka URL di tab baru.

export 'file_saver_io.dart' if (dart.library.js_interop) 'file_saver_web.dart';
