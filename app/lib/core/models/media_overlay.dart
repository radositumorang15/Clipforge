import 'package:flutter/material.dart';

/// File media di library klip (`workspace/media/{clip_id}/`).
class MediaItem {
  const MediaItem({
    required this.name,
    required this.kind,
    required this.url,
    required this.thumbUrl,
    this.durationMs = 0,
    this.width = 0,
    this.height = 0,
    this.alpha = false,
    this.source,
  });

  final String name;

  /// `video` | `image`.
  final String kind;

  /// Path relatif host, mis. `/workspace/media/{clip}/x.mp4`.
  final String url;
  final String thumbUrl;
  final int durationMs;
  final int width;
  final int height;

  /// PNG/WebP yang bisa transparan (hasil potong latar).
  final bool alpha;
  final Map<String, dynamic>? source;

  bool get isVideo => kind == 'video';
  String get provider => source?['provider'] as String? ?? '';

  factory MediaItem.fromJson(Map<String, dynamic> j) => MediaItem(
        name: j['name'] as String? ?? '',
        kind: j['kind'] as String? ?? 'image',
        url: j['url'] as String? ?? '',
        thumbUrl: j['thumb_url'] as String? ?? '',
        durationMs: (j['duration_ms'] as num?)?.toInt() ?? 0,
        width: (j['width'] as num?)?.toInt() ?? 0,
        height: (j['height'] as num?)?.toInt() ?? 0,
        alpha: j['alpha'] as bool? ?? false,
        source: j['source'] is Map ? Map<String, dynamic>.from(j['source'] as Map) : null,
      );
}

/// Segmen track Media di timeline (`edit_spec.timeline_segments.media`, ms absolut sumber).
/// Segmen tanpa `file` = slot rekomendasi AI yang belum diisi.
class TimelineMedia {
  const TimelineMedia({
    required this.id,
    required this.label,
    required this.startMs,
    required this.endMs,
    required this.data,
  });

  final String id;
  final String label;
  final int startMs;
  final int endMs;
  final Map<String, dynamic> data;

  String get file => data['file'] as String? ?? '';
  bool get isSlot => file.isEmpty;
  bool get isVideo => data['kind'] == 'video';
  String get mode => data['mode'] as String? ?? 'full';
  String get bg => data['bg'] as String? ?? 'black';
  String get look => data['look'] as String? ?? 'none';
  String get transition =>
      data['transition'] as String? ?? (mode == 'full' ? 'flash' : 'zoom');
  double get x => (data['x'] as num?)?.toDouble() ?? 0.5;
  double get y => (data['y'] as num?)?.toDouble() ?? (mode == 'pip' ? 0.3 : 0.5);
  double get scale =>
      (data['scale'] as num?)?.toDouble() ?? kMediaModes[mode]?.defaultScale ?? 1.0;
  String? get thumbUrl => data['thumb_url'] as String?;
  String? get url => data['url'] as String?;
  String get visual => data['visual'] as String? ?? '';
  String get queryEn => data['query_en'] as String? ?? '';
  String get queryLocal => data['query_local'] as String? ?? '';
  String get reason => data['reason'] as String? ?? '';
  String get spoken => data['spoken'] as String? ?? '';
  int get durMs => endMs - startMs;

  static List<TimelineMedia> fromEditSpec(Map<String, dynamic>? spec) {
    final raw = (spec?['timeline_segments'] as Map?)?['media'];
    if (raw is! List) return const [];
    final out = <TimelineMedia>[];
    for (final m in raw.whereType<Map>()) {
      final j = Map<String, dynamic>.from(m);
      final s = (j['start_ms'] as num?)?.toInt() ?? 0;
      final e = (j['end_ms'] as num?)?.toInt() ?? s;
      if (e <= s) continue;
      out.add(TimelineMedia(
        id: j['id'] as String? ?? '',
        label: j['label'] as String? ?? '',
        startMs: s,
        endMs: e,
        data: j,
      ));
    }
    out.sort((a, b) => a.startMs.compareTo(b.startMs));
    return out;
  }

  /// Media yang tampil pada waktu [ms] (absolut), slot diabaikan.
  static TimelineMedia? activeAt(List<TimelineMedia> list, int ms) {
    for (final m in list) {
      if (!m.isSlot && ms >= m.startMs && ms < m.endMs) return m;
    }
    return null;
  }
}

class MediaModeInfo {
  const MediaModeInfo(this.label, this.icon, this.hint, this.defaultScale);
  final String label;
  final IconData icon;
  final String hint;
  final double defaultScale;
}

const kMediaModes = <String, MediaModeInfo>{
  'full': MediaModeInfo('Full', Icons.fullscreen, 'Menutupi pembicara sepenuh layar', 1.0),
  'card': MediaModeInfo('Kartu', Icons.crop_portrait, 'Dimuat di tengah di atas latar polos', 0.86),
  'pip': MediaModeInfo('PiP', Icons.picture_in_picture_alt, 'Jendela kecil, pembicara tetap terlihat', 0.46),
  'sticker': MediaModeInfo('Stiker', Icons.emoji_emotions_outlined, 'PNG tanpa latar di atas pembicara', 0.55),
};

const kMediaBgs = {'black': 'Hitam', 'white': 'Putih', 'blur': 'Blur', 'none': 'Tanpa'};
const kMediaLooks = {'none': 'Asli', 'bw': 'Hitam-putih', 'vintage': 'Vintage'};
const kMediaTransitions = {'flash': 'Flash', 'zoom': 'Zoom', 'fade': 'Fade', 'none': 'Potong'};

/// Hasil pencarian stok Pexels/Pixabay.
class StockResult {
  const StockResult({
    required this.provider,
    required this.id,
    required this.kind,
    required this.thumb,
    required this.downloadUrl,
    this.width = 0,
    this.height = 0,
    this.durationMs = 0,
    this.author,
    this.pageUrl,
  });

  final String provider;
  final String id;
  final String kind;
  final String thumb;
  final String downloadUrl;
  final int width;
  final int height;
  final int durationMs;
  final String? author;
  final String? pageUrl;

  factory StockResult.fromJson(Map<String, dynamic> j) => StockResult(
        provider: j['provider'] as String? ?? '',
        id: j['id'] as String? ?? '',
        kind: j['kind'] as String? ?? 'video',
        thumb: j['thumb'] as String? ?? '',
        downloadUrl: j['download_url'] as String? ?? '',
        width: (j['width'] as num?)?.toInt() ?? 0,
        height: (j['height'] as num?)?.toInt() ?? 0,
        durationMs: (j['duration_ms'] as num?)?.toInt() ?? 0,
        author: j['author'] as String?,
        pageUrl: j['page_url'] as String?,
      );
}
