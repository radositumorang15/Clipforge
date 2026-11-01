// Model untuk representasi kata transkrip dengan timestamp.
// Sesuai PRD §8 (tabel transcript_words) dan FR-04, FR-66.

class TranscriptWord {
  const TranscriptWord({
    required this.idx,
    required this.startMs,
    required this.endMs,
    required this.word,
    this.interpolated = false,
  });

  final int idx;
  final int startMs;
  final int endMs;
  final String word;
  final bool interpolated;

  factory TranscriptWord.fromJson(Map<String, dynamic> json) {
    return TranscriptWord(
      idx: (json['idx'] as num?)?.toInt() ?? 0,
      startMs: (json['start_ms'] as num?)?.toInt() ?? 
               (((json['start_s'] as num?)?.toDouble() ?? 0.0) * 1000).toInt(),
      endMs: (json['end_ms'] as num?)?.toInt() ?? 
             (((json['end_s'] as num?)?.toDouble() ?? 0.0) * 1000).toInt(),
      word: (json['word'] ?? json['text'] ?? '') as String,
      interpolated: json['interpolated'] as bool? ?? false,
    );
  }

  Map<String, dynamic> toJson() => {
    'idx': idx,
    'start_ms': startMs,
    'end_ms': endMs,
    'word': word,
    'interpolated': interpolated,
  };
}
