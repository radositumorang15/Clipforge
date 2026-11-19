import 'package:clipforge_app/core/models/transcript_word.dart';
import 'package:clipforge_app/core/widgets/capcut_caption_overlay.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('activeWordIndex binary search', () {
    final words = [
      for (var i = 0; i < 20; i++)
        TranscriptWord(
          idx: i,
          startMs: i * 100,
          endMs: i * 100 + 90,
          word: 'w$i',
        ),
    ];
    expect(CapCutCaptionOverlay.activeWordIndex(words, 0), 0);
    expect(CapCutCaptionOverlay.activeWordIndex(words, 250), 2);
    expect(CapCutCaptionOverlay.activeWordIndex(words, 2500), 19);
    expect(CapCutCaptionOverlay.activeWordIndex(words, -10), 0);
  });
}
