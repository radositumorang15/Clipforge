import 'caption.dart';
import 'transcript_word.dart';

/// Satu teks di video (hook, judul, label). Disimpan di edit_spec['text_overlays'].
/// Posisi x/y = titik tengah teks, nilai 0..1 relatif terhadap kanvas 9:16.
/// size = ukuran font pada kanvas referensi lebar 360px (diskalakan otomatis).
class TextOverlay {
  const TextOverlay({
    required this.id,
    required this.text,
    required this.startMs,
    required this.endMs,
    this.x = 0.5,
    this.y = 0.45,
    this.size = 18,
    this.color = '',
    this.template = 'plain',
    this.anim = 'pop',
    this.font = 'Geist',
  });

  final String id;
  final String text;
  final int startMs;
  final int endMs;
  final double x;
  final double y;
  final double size;

  /// Hex '#RRGGBB'. Kosong = warna bawaan template.
  final String color;

  /// plain | blocky_fill | classy | classy_2 | netflix | news | meme_style | meme_barat
  final String template;

  /// none | pop | fade | slide_up
  final String anim;
  final String font;

  bool isVisibleAt(int ms) => ms >= startMs && ms < endMs;

  TextOverlay copyWith({
    String? id,
    String? text,
    int? startMs,
    int? endMs,
    double? x,
    double? y,
    double? size,
    String? color,
    String? template,
    String? anim,
    String? font,
  }) =>
      TextOverlay(
        id: id ?? this.id,
        text: text ?? this.text,
        startMs: startMs ?? this.startMs,
        endMs: endMs ?? this.endMs,
        x: x ?? this.x,
        y: y ?? this.y,
        size: size ?? this.size,
        color: color ?? this.color,
        template: template ?? this.template,
        anim: anim ?? this.anim,
        font: font ?? this.font,
      );

  Map<String, dynamic> toJson() => {
        'id': id,
        'text': text,
        'start_ms': startMs,
        'end_ms': endMs,
        'x': x,
        'y': y,
        'size': size,
        'color': color,
        'template': template,
        'anim': anim,
        'font': font,
      };

  factory TextOverlay.fromJson(Map<String, dynamic> j) {
    final s = (j['start_ms'] as num?)?.toInt() ?? 0;
    var e = (j['end_ms'] as num?)?.toInt() ?? s + 3000;
    if (e <= s) e = s + 500;
    return TextOverlay(
      id: j['id'] as String? ?? 'text_${DateTime.now().microsecondsSinceEpoch}',
      text: j['text'] as String? ?? '',
      startMs: s,
      endMs: e,
      x: (j['x'] as num?)?.toDouble() ?? 0.5,
      y: (j['y'] as num?)?.toDouble() ?? 0.45,
      size: (j['size'] as num?)?.toDouble() ?? 18,
      color: j['color'] as String? ?? '',
      template: j['template'] as String? ?? 'plain',
      anim: j['anim'] as String? ?? 'pop',
      font: j['font'] as String? ?? 'Geist',
    );
  }

  static List<TextOverlay> parse(Map<String, dynamic>? spec) {
    final raw = spec?['text_overlays'];
    if (raw is! List) return const [];
    final out = raw
        .whereType<Map>()
        .map((m) => TextOverlay.fromJson(Map<String, dynamic>.from(m)))
        .toList();
    out.sort((a, b) => a.startMs.compareTo(b.startMs));
    return out;
  }

  static List<Map<String, dynamic>> encode(List<TextOverlay> l) =>
      l.map((e) => e.toJson()).toList();
}

/// Cek apakah sebuah track timeline ('effect', 'caption', ...) aktif pada waktu [ms].
/// Jika timeline belum pernah diedit -> dianggap aktif sepanjang klip.
class TimelineSpec {
  static bool activeAt(Map<String, dynamic>? spec, String track, int ms) {
    final tl = spec?['timeline_segments'];
    if (tl is! Map) return true;
    final raw = tl[track];
    if (raw is! List) return true;
    for (final m in raw) {
      if (m is! Map) continue;
      final s = (m['start_ms'] as num?)?.toInt() ?? 0;
      final e = (m['end_ms'] as num?)?.toInt() ?? 0;
      if (ms >= s && ms < e) return true;
    }
    return false;
  }
}

/// Menerapkan override kata (hapus / ganti / sisip) -> daftar kata final untuk preview.
List<TranscriptWord> composeCaptionWords(
  List<TranscriptWord> raw,
  List<CaptionOverride> overrides, {
  required int fallbackStartMs,
  List<String> fallback = const ['PREVIEW', 'SUBTITLE', 'CAPCUT'],
}) {
  final map = <int, CaptionOverride>{};
  final insertsByAfter = <int, List<CaptionOverride>>{};
  for (final o in overrides) {
    if (o.idx != null) map[o.idx!] = o;
    if (o.afterIdx != null && o.text != null && o.text!.isNotEmpty) {
      (insertsByAfter[o.afterIdx!] ??= []).add(o);
    }
  }
  final out = <TranscriptWord>[];
  for (final w in raw) {
    final o = map[w.idx];
    if (o?.delete != true) {
      out.add(
        TranscriptWord(
          idx: w.idx,
          startMs: w.startMs,
          endMs: w.endMs,
          word: o?.text ?? w.word,
          interpolated: w.interpolated,
        ),
      );
    }
    final inserts = insertsByAfter[w.idx];
    if (inserts != null) {
      for (final ins in inserts) {
        out.add(
          TranscriptWord(
            idx: -1,
            startMs: (w.startMs + w.endMs) ~/ 2,
            endMs: w.endMs,
            word: ins.text!,
            interpolated: true,
          ),
        );
      }
    }
  }
  if (out.isNotEmpty) return out;
  return [
    for (var i = 0; i < fallback.length; i++)
      TranscriptWord(
        idx: i,
        startMs: fallbackStartMs + i * 600,
        endMs: fallbackStartMs + (i + 1) * 600,
        word: fallback[i],
      ),
  ];
}

