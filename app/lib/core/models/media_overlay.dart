import 'dart:math' as math;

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
  /// Card: latar; Grid: posisi B-roll (`left`/`right`/`top`/`bottom`).
  String get bg {
    final raw = data['bg'] as String? ?? (mode == 'grid' ? 'right' : 'black');
    if (mode == 'grid') {
      return kGridLayouts.containsKey(raw) ? raw : 'right';
    }
    return raw;
  }
  String get look => data['look'] as String? ?? 'none';
  String get transition =>
      data['transition'] as String? ?? (mode == 'full' ? 'flash' : 'zoom');
  double get x =>
      (data['x'] as num?)?.toDouble() ?? (mode == 'behind' ? 0.5 : 0.5);
  double get y => (data['y'] as num?)?.toDouble() ??
      (mode == 'behind' ? 0.32 : (mode == 'pip' ? 0.3 : 0.5));
  /// Grid: fraksi kanvas untuk sel B-roll (0.35–0.65). Mode lain: lebar elemen.
  double get scale =>
      (data['scale'] as num?)?.toDouble() ?? kMediaModes[mode]?.defaultScale ?? 1.0;
  /// Tinggi elemen (fraksi tinggi kanvas). Belakang default 65% (full-width backdrop).
  double get scaleY {
    final raw = (data['scale_y'] as num?)?.toDouble();
    if (raw != null) return raw.clamp(0.10, 1.0);
    if (mode == 'behind') return 0.65;
    return 0.8;
  }
  /// Crop lebar (horizontal) tengah sumber 0..0.4 → zoom isi (rumus sama dengan FFmpeg).
  double get crop => ((data['crop'] as num?)?.toDouble() ?? 0.0).clamp(0.0, 0.40);
  /// Crop tinggi (vertikal) 0..0.4 — independen dari crop lebar (default 0).
  double get cropY => ((data['crop_y'] as num?)?.toDouble() ?? 0.0).clamp(0.0, 0.40);
  /// Zoom isi klip dalam bingkai Belakang/AE: 1.0 = cover (default), <1 zoom out
  /// (16:9 lebih utuh di atas blur BG), >1 zoom in tambahan. Rentang 0.50–2.00.
  double get contentZoom =>
      ((data['content_zoom'] as num?)?.toDouble() ?? 1.0).clamp(0.50, 2.00);
  /// Ambang Belakang 0–0.60 (default 0.22 ≈ 55/255): titik hitam untuk `screen`, cutoff alpha untuk `luma`.
  double get lumaCutoff =>
      ((data['luma_cutoff'] as num?)?.toDouble() ?? 0.22).clamp(0.0, 0.60);
  bool get lockAspect => data['lock_aspect'] == true;

  /// Kepekatan aset Belakang 0.10–1.0 (default 0.92), sama dengan `MediaOverlay.opacity` di Rust.
  double get opacity => ((data['opacity'] as num?)?.toDouble() ?? 0.92).clamp(0.10, 1.0);

  /// Mode blend Belakang: `backdrop` | `screen` | `luma` | `alpha` | `normal` (tanpa nilai: `screen`).
  String get blend {
    final b = data['blend'] as String?;
    return kBehindBlends.containsKey(b) ? b! : 'screen';
  }
  String? get thumbUrl => data['thumb_url'] as String?;
  String? get url => data['url'] as String?;
  String get visual => data['visual'] as String? ?? '';
  String get queryEn => data['query_en'] as String? ?? '';
  String get queryLocal => data['query_local'] as String? ?? '';
  String get reason => data['reason'] as String? ?? '';
  String get spoken => data['spoken'] as String? ?? '';
  /// chart | clock | ui | badge | number | broll — saran jenis aset untuk slot kosong.
  String get assetKind =>
      data['asset_kind'] as String? ?? data['slot_kind'] as String? ?? '';
  String get generateHint => data['generate_hint'] as String? ?? '';
  /// Offset ms di dalam file video sumber (untuk sync B-roll).
  int get srcInMs => (data['src_in_ms'] as num?)?.toInt() ?? 0;
  int get durMs => endMs - startMs;

  /// URL absolut untuk Live layer: `url` bila ada, else `/workspace/media/{clipId}/{file}`.
  String? resolveUrl(String? mediaHost, String? clipId) {
    String abs(String raw) {
      final u = raw.trim();
      if (u.isEmpty) return u;
      if (u.startsWith('http://') ||
          u.startsWith('https://') ||
          u.startsWith('blob:') ||
          u.startsWith('data:')) {
        return u;
      }
      final host = mediaHost?.trim() ?? '';
      if (host.isEmpty) return u;
      return u.startsWith('/') ? '$host$u' : '$host/$u';
    }

    final direct = url?.trim() ?? '';
    if (direct.isNotEmpty) return abs(direct);

    final f = file.trim();
    if (f.isEmpty) return null;
    final id = clipId?.trim() ?? '';
    final host = mediaHost?.trim() ?? '';
    if (id.isEmpty || host.isEmpty) return null;
    return '$host/workspace/media/$id/$f';
  }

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
  /// Segmen watermark embed (`__wm_*`) dilewati agar layer Live khusus yang menggambarnya.
  /// Close footage (`__close_*`) di-append setelah bake — jangan overlay di Live (memotong isi).
  static TimelineMedia? activeAt(List<TimelineMedia> list, int ms) {
    for (final m in list) {
      if (m.id.startsWith('__wm_') || m.id.startsWith('__close_')) continue;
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
  'grid': MediaModeInfo(
    'Grid',
    Icons.grid_view_rounded,
    'Split dengan clip asli: B-roll di satu sel, pembicara di sel lain (kiri/kanan/atas/bawah).',
    0.5,
  ),
  'behind': MediaModeInfo(
    'Belakang',
    Icons.layers_outlined,
    'Latar editorial di belakang kepala. Pilih Blend sesuai aset; Preview/Export pakai person-matte solid.',
    1.0,
  ),
};

/// Posisi sel B-roll dalam mode Grid (`TimelineMedia.bg`).
const kGridLayouts = <String, String>{
  'right': 'B-roll kanan',
  'left': 'B-roll kiri',
  'bottom': 'B-roll bawah',
  'top': 'B-roll atas',
};

/// Mode blend Belakang — nama sama dengan `MediaOverlay.blend` di Rust.
const kBehindBlends = <String, String>{
  'backdrop': 'Latar',
  'screen': 'Screen',
  'luma': 'Luma',
  'alpha': 'Alpha',
  'normal': 'Normal',
};

/// Penjelasan singkat per mode blend Belakang.
const kBehindBlendHints = <String, String>{
  'backdrop':
      'Gelap tembus seperti luma, warna asli aset tetap; orang di-tracing di depan. '
      'Ambang Luma naik = lebih banyak yang tembus. Potongan orang terlihat di Preview.',
  'screen': 'Hitam tembus tanpa threshold, terang menyala. Cocok untuk aset latar hitam.',
  'luma': 'Alpha dari kecerahan; kertas abu dihancurkan, sisakan teks/angka terang.',
  'alpha': 'Pakai transparansi asli PNG/WebM (aset sudah di-cutout).',
  'normal': 'Ditampilkan apa adanya, hanya fade bawah/samping.',
};

/// Layout Belakang — rumus sama dengan `BehindTransform::resolve` di Rust/FFmpeg.
class BehindLayout {
  const BehindLayout({
    required this.boxW,
    required this.boxH,
    required this.cropZoomX,
    required this.cropZoomY,
    required this.left,
    required this.top,
  });

  final double boxW;
  final double boxH;
  /// 1.0 = tanpa crop; >1 = zoom horizontal (Crop lebar).
  final double cropZoomX;
  /// 1.0 = tanpa crop; >1 = zoom vertikal (Crop tinggi).
  final double cropZoomY;
  final double left;
  final double top;

  /// Kompat: zoom seragam bila X/Y sama.
  double get cropZoom => (cropZoomX + cropZoomY) / 2;

  /// [boxWFrac]/[boxHFrac] = slider Lebar/Tinggi; [cx]/[cy] = pusat aset 0..1.
  factory BehindLayout.resolve({
    required double canvasW,
    required double canvasH,
    required double boxWFrac,
    required double boxHFrac,
    required double cropFrac,
    double? cropYFrac,
    double contentZoom = 1.0,
    required double cx,
    required double cy,
  }) {
    final bw = (canvasW * boxWFrac.clamp(0.15, 1.0)).clamp(16.0, canvasW);
    final bh = (canvasH * boxHFrac.clamp(0.10, 1.0)).clamp(16.0, canvasH);
    final z = contentZoom.clamp(0.50, 2.00);
    final zx = (1.0 / (1.0 - cropFrac.clamp(0.0, 0.40))) * z;
    final zy = (1.0 / (1.0 - (cropYFrac ?? cropFrac).clamp(0.0, 0.40))) * z;
    final halfW = bw / 2;
    final halfH = bh / 2;
    final safeCx = (canvasW * cx).clamp(halfW, math.max(canvasW - halfW, halfW));
    final safeCy = (canvasH * cy).clamp(halfH, math.max(canvasH - halfH, halfH));
    return BehindLayout(
      boxW: bw,
      boxH: bh,
      cropZoomX: zx,
      cropZoomY: zy,
      left: safeCx - halfW,
      top: safeCy - halfH,
    );
  }

  /// Tinggi fraksi saat kunci rasio: ikuti aspek sumber, atau rasio bingkai saat ini.
  static double lockedHeightFrac({
    required double boxWFrac,
    required double canvasW,
    required double canvasH,
    int srcW = 0,
    int srcH = 0,
    double fallbackHFrac = 0.65,
  }) {
    if (canvasH <= 0) return fallbackHFrac;
    if (srcW > 0 && srcH > 0) {
      final boxWPx = canvasW * boxWFrac;
      return ((boxWPx * srcH / srcW) / canvasH).clamp(0.10, 1.0);
    }
    return fallbackHFrac.clamp(0.10, 1.0);
  }

  /// Lebar fraksi saat kunci rasio dari tinggi.
  static double lockedWidthFrac({
    required double boxHFrac,
    required double canvasW,
    required double canvasH,
    int srcW = 0,
    int srcH = 0,
    double fallbackWFrac = 1.0,
  }) {
    if (canvasW <= 0) return fallbackWFrac;
    if (srcW > 0 && srcH > 0) {
      final boxHPx = canvasH * boxHFrac;
      return ((boxHPx * srcW / srcH) / canvasW).clamp(0.15, 1.0);
    }
    return fallbackWFrac.clamp(0.15, 1.0);
  }
}

/// Layout mode Grid: dua sel (pembicara + B-roll), 50/50 default.
class GridLayout {
  const GridLayout({
    required this.layout,
    required this.brollFrac,
    required this.speakerLeft,
    required this.speakerTop,
    required this.brollLeft,
    required this.brollTop,
    required this.speakerW,
    required this.speakerH,
    required this.brollW,
    required this.brollH,
    required this.horizontal,
  });

  /// `left` | `right` | `top` | `bottom` — posisi sel B-roll.
  final String layout;
  final double brollFrac;
  final double speakerLeft;
  final double speakerTop;
  final double brollLeft;
  final double brollTop;
  final double speakerW;
  final double speakerH;
  final double brollW;
  final double brollH;
  final bool horizontal;

  factory GridLayout.resolve({
    required double canvasW,
    required double canvasH,
    required String layout,
    double brollFrac = 0.5,
  }) {
    final frac = brollFrac.clamp(0.35, 0.65);
    final side = kGridLayouts.containsKey(layout) ? layout : 'right';
    final gap = (canvasW * 0.004).clamp(1.0, 3.0);
    switch (side) {
      case 'left':
        final bw = canvasW * frac;
        final sw = canvasW - bw - gap;
        return GridLayout(
          layout: side,
          brollFrac: frac,
          brollLeft: 0,
          brollTop: 0,
          brollW: bw,
          brollH: canvasH,
          speakerLeft: bw + gap,
          speakerTop: 0,
          speakerW: sw,
          speakerH: canvasH,
          horizontal: true,
        );
      case 'top':
        final bh = canvasH * frac;
        final sh = canvasH - bh - gap;
        return GridLayout(
          layout: side,
          brollFrac: frac,
          brollLeft: 0,
          brollTop: 0,
          brollW: canvasW,
          brollH: bh,
          speakerLeft: 0,
          speakerTop: bh + gap,
          speakerW: canvasW,
          speakerH: sh,
          horizontal: false,
        );
      case 'bottom':
        final bh = canvasH * frac;
        final sh = canvasH - bh - gap;
        return GridLayout(
          layout: side,
          brollFrac: frac,
          speakerLeft: 0,
          speakerTop: 0,
          speakerW: canvasW,
          speakerH: sh,
          brollLeft: 0,
          brollTop: sh + gap,
          brollW: canvasW,
          brollH: bh,
          horizontal: false,
        );
      case 'right':
      default:
        final bw = canvasW * frac;
        final sw = canvasW - bw - gap;
        return GridLayout(
          layout: side,
          brollFrac: frac,
          speakerLeft: 0,
          speakerTop: 0,
          speakerW: sw,
          speakerH: canvasH,
          brollLeft: sw + gap,
          brollTop: 0,
          brollW: bw,
          brollH: canvasH,
          horizontal: true,
        );
    }
  }
}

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
