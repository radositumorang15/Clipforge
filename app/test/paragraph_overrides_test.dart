import 'package:clipforge_app/core/models/caption.dart';
import 'package:clipforge_app/core/models/paragraph_overrides.dart';
import 'package:clipforge_app/core/models/transcript_word.dart';
import 'package:flutter_test/flutter_test.dart';

List<TranscriptWord> _words(String text) {
  final parts = text.split(' ');
  return [
    for (var i = 0; i < parts.length; i++)
      TranscriptWord(idx: 100 + i, startMs: i * 300, endMs: i * 300 + 250, word: parts[i]),
  ];
}

/// Teks yang ditampilkan per idx setelah override diterapkan (sisipan ditandai `+`).
Map<int, String> _shown(List<TranscriptWord> words, List<CaptionOverride> ovs) {
  final out = <int, String>{};
  for (final w in words) {
    final o = ovs.where((o) => o.idx == w.idx).firstOrNull;
    if (o?.delete == true) continue;
    out[w.idx] = [
      o?.text ?? w.word,
      for (final ins in ovs.where((o) => o.afterIdx == w.idx)) '+${ins.text}',
    ].join(' ');
  }
  return out;
}

void main() {
  test('kata tambahan menjadi sisipan, kata sesudahnya tetap di waktunya', () {
    final words = _words('ceritanya di end In fact dokter titan? Salah satunya akhirnya');
    final ovs = paragraphOverrides(
      words,
      'ceritanya the end. In fact, di Attack on Titan? Salah satunya akhirnya',
    );
    final shown = _shown(words, ovs);
    expect(shown[101], 'the');
    expect(shown[102], 'end.');
    expect(shown[104], 'fact,');
    expect(shown[105], 'di +Attack +on');
    expect(shown[106], 'Titan?');
    expect(shown[107], 'Salah');
    expect(shown[109], 'akhirnya', reason: 'tidak bergeser ke slot lain');
  });

  test('kata dihapus tidak menggeser kata sesudahnya', () {
    final words = _words('Oh gue tau Naif banget');
    final ovs = paragraphOverrides(words, 'Oh, Naif banget.');
    final shown = _shown(words, ovs);
    expect(shown[100], 'Oh,');
    expect(shown.containsKey(101), isFalse);
    expect(shown.containsKey(102), isFalse);
    expect(shown[103], 'Naif');
    expect(shown[104], 'banget.');
  });

  test('teks tidak berubah menghasilkan tanpa override; sisipan di awal digabung', () {
    final words = _words('halo semua');
    expect(paragraphOverrides(words, 'halo semua'), isEmpty);
    final shown = _shown(words, paragraphOverrides(words, 'nah halo semua'));
    expect(shown[100], 'nah halo');
    expect(shown[101], 'semua');
  });
}
