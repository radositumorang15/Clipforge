/// Layout mode Gaming (facecam + gameplay) di `edit_spec.gaming_layout`.
///
/// Mirip grid TikTok gaming: satu sumber dipotong dua angle (face + game),
/// disusun vertikal/horizontal dengan rasio yang bisa digeser.
class GamingLayout {
  const GamingLayout({
    this.faceFrac = 0.38,
    this.position = GamingFacePosition.top,
    this.gapPx = 2,
    this.borderColor = 0xFF3B82F6,
    this.swap = false,
    this.transcriptMode = GamingTranscriptMode.gamerOnly,
    this.dropWordIdxs = const [],
  });

  /// Fraksi kanvas untuk panel face (0.22–0.55). Sisanya = gameplay.
  final double faceFrac;

  /// Posisi panel face relatif gameplay.
  final GamingFacePosition position;

  /// Celah antar panel (piksel kanvas preview; diekspor proporsional).
  final double gapPx;

  /// Warna garis pemisah (ARGB).
  final int borderColor;

  /// Tukar isi face ↔ game (angle panel 0/1).
  final bool swap;

  /// Sumber caption/transcript: hanya suara gamer, atau termasuk dialog game.
  final GamingTranscriptMode transcriptMode;

  /// Indeks kata Whisper yang di-drop saat [transcriptMode] = gamerOnly.
  final List<int> dropWordIdxs;

  static const double minFaceFrac = 0.22;
  static const double maxFaceFrac = 0.55;

  double get clampedFaceFrac =>
      faceFrac.clamp(minFaceFrac, maxFaceFrac).toDouble();

  double get gameFrac => 1.0 - clampedFaceFrac;

  bool get horizontal =>
      position == GamingFacePosition.left ||
      position == GamingFacePosition.right;

  /// Indeks panel face di Column/Row (0 = pertama).
  int get faceIndex {
    switch (position) {
      case GamingFacePosition.top:
      case GamingFacePosition.left:
        return swap ? 1 : 0;
      case GamingFacePosition.bottom:
      case GamingFacePosition.right:
        return swap ? 0 : 1;
    }
  }

  /// Aspek target crop untuk panel face / game (lebar/tinggi sel).
  double panelAspect(int panelIndex) {
    final isFace = panelIndex == 0;
    final frac = isFace ? clampedFaceFrac : gameFrac;
    if (horizontal) {
      // Sel vertikal penuh, lebar = frac → aspek = (9/16)*frac / 1
      return (9 / 16) * frac;
    }
    // Sel lebar penuh, tinggi = frac → aspek = 1 / ((16/9)*frac) = (9/16)/frac
    return (9 / 16) / frac;
  }

  GamingLayout copyWith({
    double? faceFrac,
    GamingFacePosition? position,
    double? gapPx,
    int? borderColor,
    bool? swap,
    GamingTranscriptMode? transcriptMode,
    List<int>? dropWordIdxs,
  }) =>
      GamingLayout(
        faceFrac: (faceFrac ?? this.faceFrac)
            .clamp(minFaceFrac, maxFaceFrac)
            .toDouble(),
        position: position ?? this.position,
        gapPx: (gapPx ?? this.gapPx).clamp(0.0, 12.0).toDouble(),
        borderColor: borderColor ?? this.borderColor,
        swap: swap ?? this.swap,
        transcriptMode: transcriptMode ?? this.transcriptMode,
        dropWordIdxs: dropWordIdxs ?? this.dropWordIdxs,
      );

  Map<String, dynamic> toJson() => {
        'face_frac': double.parse(clampedFaceFrac.toStringAsFixed(3)),
        'position': position.key,
        'gap_px': gapPx.round(),
        'border_color':
            '#${borderColor.toRadixString(16).padLeft(8, '0').substring(2)}',
        'swap': swap,
        'transcript_mode': transcriptMode.key,
        if (transcriptMode == GamingTranscriptMode.gamerOnly &&
            dropWordIdxs.isNotEmpty)
          'drop_word_idxs': dropWordIdxs,
      };

  static GamingLayout defaults() => const GamingLayout();

  /// Indeks kata Whisper yang dibuang saat mode gamer_only aktif.
  static Set<int> dropIdxSet(Map<String, dynamic>? editSpec) {
    final g = GamingLayout.fromEditSpec(editSpec);
    if (g.transcriptMode != GamingTranscriptMode.gamerOnly) {
      return const {};
    }
    return g.dropWordIdxs.toSet();
  }

  static GamingLayout fromEditSpec(Map<String, dynamic>? spec) {
    final raw = spec?['gaming_layout'];
    if (raw is! Map) return defaults();
    final m = Map<String, dynamic>.from(raw);
    final frac = (m['face_frac'] as num?)?.toDouble() ?? 0.38;
    final gap = (m['gap_px'] as num?)?.toDouble() ?? 2;
    final swap = m['swap'] == true;
    final pos = GamingFacePosition.parse(m['position'] as String?);
    var color = 0xFF3B82F6;
    final hex = m['border_color'] as String?;
    if (hex != null && hex.startsWith('#') && hex.length >= 7) {
      final parsed = int.tryParse(hex.substring(1), radix: 16);
      if (parsed != null) {
        color = hex.length >= 9 ? parsed : (0xFF000000 | parsed);
      }
    }
    final dropRaw = m['drop_word_idxs'];
    final drop = dropRaw is List
        ? dropRaw
            .map((e) => (e as num?)?.toInt())
            .whereType<int>()
            .toList()
        : const <int>[];
    return GamingLayout(
      faceFrac: frac,
      position: pos,
      gapPx: gap,
      borderColor: color,
      swap: swap,
      transcriptMode: GamingTranscriptMode.parse(m['transcript_mode'] as String?),
      dropWordIdxs: drop,
    );
  }
}

/// Mode caption/transcript untuk klip Gaming.
enum GamingTranscriptMode {
  /// Hanya ucapan streamer/gamer (facecam mic) — dialog NPC/game diabaikan.
  gamerOnly,

  /// Sertakan juga suara/dialog dari dalam game.
  withGame;

  String get key => switch (this) {
        gamerOnly => 'gamer_only',
        withGame => 'with_game',
      };

  String get label => switch (this) {
        gamerOnly => 'Suara gamer saja',
        withGame => 'Gamer + suara game',
      };

  String get hint => switch (this) {
        gamerOnly =>
          'Subtitle & teks motion hanya dari ucapan gamer/streamer. '
              'Mode ini memicu filter AI lalu memperbarui Live, Motion, dan export.',
        withGame =>
          'Subtitle & teks motion ikut dialog/announcer dari dalam game.',
      };

  static GamingTranscriptMode parse(String? s) => switch (s) {
        'with_game' || 'game' || 'both' => withGame,
        _ => gamerOnly,
      };
}

enum GamingFacePosition {
  top,
  bottom,
  left,
  right;

  String get key => name;

  String get label => switch (this) {
        top => 'Face atas',
        bottom => 'Face bawah',
        left => 'Face kiri',
        right => 'Face kanan',
      };

  static GamingFacePosition parse(String? s) => switch (s) {
        'bottom' => bottom,
        'left' => left,
        'right' => right,
        _ => top,
      };
}
