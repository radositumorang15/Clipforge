/// Teks motion klip (caption lockup, judul hook, teks scene) dan posisinya di kanvas render.
/// Posisi x/y = titik tengah 0..1, waktu dalam ms relatif awal klip. Sumber: `/clips/{id}/text-layout`.
class MotionTextLayout {
  const MotionTextLayout({
    required this.width,
    required this.height,
    required this.elements,
    this.faceFloor,
    this.faceCx,
  });

  final int width;
  final int height;
  final double? faceFloor;

  /// Median wajah sumber (0..1). Caption Live di sisi lawan agar tidak menutupi muka.
  final double? faceCx;
  final List<MotionTextElement> elements;

  bool get isEmpty => elements.isEmpty;

  factory MotionTextLayout.fromJson(Map<String, dynamic> j) => MotionTextLayout(
        width: (j['width'] as num?)?.toInt() ?? 1080,
        height: (j['height'] as num?)?.toInt() ?? 1920,
        faceFloor: (j['face_floor'] as num?)?.toDouble(),
        faceCx: (j['face_cx'] as num?)?.toDouble(),
        elements: (j['elements'] as List? ?? const [])
            .whereType<Map>()
            .map((m) => MotionTextElement.fromJson(Map<String, dynamic>.from(m)))
            .toList(),
      );
}

/// Posisi teks yang diatur pengguna; disimpan di `edit_spec.text_layout[key]`.
class TextXform {
  const TextXform({required this.x, required this.y, this.scale = 1.0});

  final double x;
  final double y;
  final double scale;

  Map<String, dynamic> toJson() => {'x': x, 'y': y, 'scale': scale};

  static TextXform? fromJson(Object? raw) {
    if (raw is! Map) return null;
    final x = raw['x'], y = raw['y'], s = raw['scale'];
    if (x is! num || y is! num) return null;
    return TextXform(
      x: x.toDouble(),
      y: y.toDouble(),
      scale: s is num ? s.toDouble() : 1.0,
    );
  }

  static Map<String, TextXform> parse(Map<String, dynamic>? editSpec) {
    final raw = editSpec?['text_layout'];
    if (raw is! Map) return const {};
    return {
      for (final e in raw.entries) e.key.toString(): ?TextXform.fromJson(e.value),
    };
  }
}

/// Satu kata caption dan waktu mulai ucapannya (ms relatif klip).
class RevealWord {
  const RevealWord(this.text, this.ms);

  final String text;
  final int ms;

  static List<RevealWord> parseList(Object? raw) => [
        for (final m in (raw as List? ?? const []).whereType<Map>())
          RevealWord(m['text'] as String? ?? '', (m['ms'] as num?)?.toInt() ?? 0),
      ];
}

class CaptionPageLayout {
  const CaptionPageLayout({
    required this.startMs,
    required this.endMs,
    required this.pre,
    required this.emph,
    required this.post,
    required this.variant,
    required this.x,
    required this.y,
    this.accent,
    this.preWords = const [],
    this.postWords = const [],
    this.emphMs,
  });

  final int startMs;
  final int endMs;
  final String pre;
  final String emph;
  final String post;

  /// Kata pendukung per kata untuk reveal saat diucapkan; kosong = tampil sekaligus.
  final List<RevealWord> preWords;
  final List<RevealWord> postWords;
  final int? emphMs;

  /// serif | box | color
  final String? accent;

  /// 0 = mendatar, 1 = bertingkat, 2 = tiga ukuran, 3 = baris berkotak aksen.
  final int variant;
  final double x;
  final double y;

  factory CaptionPageLayout.fromJson(Map<String, dynamic> j) => CaptionPageLayout(
        startMs: (j['start_ms'] as num?)?.toInt() ?? 0,
        endMs: (j['end_ms'] as num?)?.toInt() ?? 0,
        pre: j['pre'] as String? ?? '',
        emph: j['emph'] as String? ?? '',
        post: j['post'] as String? ?? '',
        accent: j['accent'] as String?,
        variant: (j['variant'] as num?)?.toInt() ?? 0,
        x: (j['x'] as num?)?.toDouble() ?? 0.5,
        y: (j['y'] as num?)?.toDouble() ?? 0.5,
        preWords: RevealWord.parseList(j['pre_words']),
        postWords: RevealWord.parseList(j['post_words']),
        emphMs: (j['emph_ms'] as num?)?.toInt(),
      );
}

class MotionTextElement {
  const MotionTextElement({
    required this.key,
    required this.kind,
    required this.label,
    required this.x,
    required this.y,
    required this.scale,
    required this.custom,
    this.startMs = 0,
    this.endMs = 0,
    this.lines = const [],
    this.font = '',
    this.em = 40,
    this.color = '#FFFFFF',
    this.boxColor,
    this.pages = const [],
    this.style = const {},
  });

  final String key;

  /// caption | hook | scene
  final String kind;
  final String label;
  final double x;
  final double y;
  final double scale;
  final bool custom;
  final int startMs;
  final int endMs;
  final List<String> lines;
  final String font;

  /// Ukuran em font (px kanvas render).
  final double em;
  final String color;
  final String? boxColor;
  final List<CaptionPageLayout> pages;
  final Map<String, dynamic> style;

  /// Halaman caption / rentang tampil yang aktif pada [ms] relatif klip.
  CaptionPageLayout? pageAt(int ms) {
    for (final p in pages) {
      if (ms >= p.startMs && ms < p.endMs) return p;
    }
    return null;
  }

  /// Semua halaman aktif (bisa overlap saat exit/enter calm).
  List<CaptionPageLayout> pagesAt(int ms) => [
        for (final p in pages)
          if (ms >= p.startMs && ms < p.endMs) p,
      ];

  bool isActiveAt(int ms) =>
      kind == 'caption' ? pagesAt(ms).isNotEmpty : ms >= startMs && ms < endMs;

  factory MotionTextElement.fromJson(Map<String, dynamic> j) => MotionTextElement(
        key: j['key'] as String? ?? '',
        kind: j['kind'] as String? ?? 'scene',
        label: j['label'] as String? ?? '',
        x: (j['x'] as num?)?.toDouble() ?? 0.5,
        y: (j['y'] as num?)?.toDouble() ?? 0.5,
        scale: (j['scale'] as num?)?.toDouble() ?? 1.0,
        custom: j['custom'] == true,
        startMs: (j['start_ms'] as num?)?.toInt() ?? 0,
        endMs: (j['end_ms'] as num?)?.toInt() ?? 0,
        lines: (j['lines'] as List? ?? const []).map((e) => e.toString()).toList(),
        font: j['font'] as String? ?? '',
        em: (j['em'] as num?)?.toDouble() ?? 40,
        color: j['color'] as String? ?? '#FFFFFF',
        boxColor: j['box_color'] as String?,
        pages: (j['pages'] as List? ?? const [])
            .whereType<Map>()
            .map((m) => CaptionPageLayout.fromJson(Map<String, dynamic>.from(m)))
            .toList(),
        style: Map<String, dynamic>.from(j['style'] as Map? ?? const {}),
      );
}
