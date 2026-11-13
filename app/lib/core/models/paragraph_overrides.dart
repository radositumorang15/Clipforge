import 'caption.dart';
import 'transcript_word.dart';

/// Override caption dari teks bebas: kata baru dijajarkan ke kata transkrip asli (edit distance
/// per kata) agar tiap kata tetap memakai waktu ucapannya. Kata tambahan menjadi sisipan supaya
/// kata-kata sesudahnya tidak bergeser ke slot waktu kata lain.
List<CaptionOverride> paragraphOverrides(
  List<TranscriptWord> words,
  String text,
) {
  final tokens = text
      .trim()
      .split(RegExp(r'\s+'))
      .where((s) => s.isNotEmpty)
      .toList();
  final n = words.length;
  final m = tokens.length;
  if (n == 0) return const [];

  final a = [for (final w in words) _norm(w.word)];
  final b = [for (final t in tokens) _norm(t)];

  // cost[i][j] = biaya menjajarkan words[i..] dengan tokens[j..]
  const indel = 2;
  final cost = List.generate(n + 1, (_) => List<int>.filled(m + 1, 0));
  for (var i = n; i >= 0; i--) {
    for (var j = m; j >= 0; j--) {
      if (i == n && j == m) continue;
      var best = 1 << 30;
      if (i < n && j < m) best = _subCost(a[i], b[j]) + cost[i + 1][j + 1];
      if (i < n) best = _min(best, indel + cost[i + 1][j]);
      if (j < m) best = _min(best, indel + cost[i][j + 1]);
      cost[i][j] = best;
    }
  }

  // matchOf[i] = token pengganti kata i (null = dihapus); inserts[i] = sisipan setelah kata i
  final matchOf = List<String?>.filled(n, null);
  final inserts = List.generate(n, (_) => <String>[]);
  final leading = <String>[];
  var i = 0, j = 0, lastKept = -1;
  while (i < n || j < m) {
    if (i < n && j < m && cost[i][j] == _subCost(a[i], b[j]) + cost[i + 1][j + 1]) {
      matchOf[i] = tokens[j];
      lastKept = i;
      i++;
      j++;
    } else if (i < n && cost[i][j] == indel + cost[i + 1][j]) {
      i++;
    } else {
      (lastKept < 0 ? leading : inserts[lastKept]).add(tokens[j]);
      j++;
    }
  }

  // Sisipan sebelum kata pertama yang dipertahankan digabung ke teks kata itu
  if (leading.isNotEmpty && lastKept >= 0) {
    final first = matchOf.indexWhere((t) => t != null);
    matchOf[first] = '${leading.join(' ')} ${matchOf[first]}';
  }

  final out = <CaptionOverride>[];
  for (var k = 0; k < n; k++) {
    final w = words[k];
    final t = matchOf[k];
    if (t == null) {
      out.add(CaptionOverride(idx: w.idx, delete: true));
      continue;
    }
    if (t != w.word) out.add(CaptionOverride(idx: w.idx, text: t));
    for (final ins in inserts[k]) {
      out.add(CaptionOverride(afterIdx: w.idx, text: ins));
    }
  }
  return out;
}

String _norm(String s) =>
    s.toLowerCase().replaceAll(RegExp(r'[^\p{L}\p{N}]', unicode: true), '');

/// 0 = kata sama (abaikan huruf besar & tanda baca), 1 = mirip (awalan sama), 2 = beda.
int _subCost(String x, String y) {
  if (x == y) return 0;
  var p = 0;
  while (p < x.length && p < y.length && x[p] == y[p]) {
    p++;
  }
  final shorter = x.length < y.length ? x.length : y.length;
  return p >= 3 || (shorter > 0 && p >= 2 && p * 2 >= shorter) ? 1 : 2;
}

int _min(int x, int y) => x < y ? x : y;
