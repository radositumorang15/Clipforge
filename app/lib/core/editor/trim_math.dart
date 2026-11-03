// Logika murni (tanpa Flutter) untuk trim ala CapCut.
// Semua waktu dalam milidetik pada WAKTU SUMBER (bukan waktu relatif klip).
import 'dart:math' as math;

class ClipRange {
  const ClipRange(this.startMs, this.endMs);
  final int startMs;
  final int endMs;

  int get durationMs => endMs - startMs;
  bool contains(int ms) => ms >= startMs && ms < endMs;
  ClipRange copyWith({int? startMs, int? endMs}) =>
      ClipRange(startMs ?? this.startMs, endMs ?? this.endMs);

  @override
  bool operator ==(Object other) =>
      other is ClipRange && other.startMs == startMs && other.endMs == endMs;
  @override
  int get hashCode => Object.hash(startMs, endMs);
  @override
  String toString() => 'ClipRange($startMs..$endMs)';
}

class TrimLimits {
  const TrimLimits({
    required this.sourceDurationMs,
    this.minClipMs = 1000,
    this.maxClipMs = 180000,
  });
  final int sourceDurationMs;
  final int minClipMs;
  final int maxClipMs;
}

enum TrimEdge { start, end, move }

enum SnapKind { wordStart, wordEnd, sentenceEnd, playhead, otherClip }

class SnapPoint {
  const SnapPoint(this.ms, this.kind);
  final int ms;
  final SnapKind kind;
}

class TrimResult {
  const TrimResult(this.range, [this.snap]);
  final ClipRange range;
  final SnapPoint? snap;
}

/// Kata berwaktu (waktu sumber) untuk titik tempel dan tampilan di timeline.
class WordSpan {
  const WordSpan(this.startMs, this.endMs, this.text);
  final int startMs;
  final int endMs;
  final String text;
  bool get endsSentence =>
      text.endsWith('.') || text.endsWith('?') || text.endsWith('!');
}

int clampInt(int v, int lo, int hi) => v < lo ? lo : (v > hi ? hi : v);

/// Titik tempel terdekat dalam [thresholdMs]. [sorted] harus terurut menurut ms.
SnapPoint? nearestSnap(int ms, List<SnapPoint> sorted, int thresholdMs) {
  if (sorted.isEmpty) return null;
  var lo = 0;
  var hi = sorted.length;
  while (lo < hi) {
    final mid = (lo + hi) >> 1;
    if (sorted[mid].ms < ms) {
      lo = mid + 1;
    } else {
      hi = mid;
    }
  }
  SnapPoint? best;
  var bestDist = thresholdMs + 1;
  for (final i in [lo - 1, lo]) {
    if (i < 0 || i >= sorted.length) continue;
    final d = (sorted[i].ms - ms).abs();
    if (d < bestDist) {
      best = sorted[i];
      bestDist = d;
    }
  }
  return bestDist <= thresholdMs ? best : null;
}

/// Titik tempel dari kata, playhead, dan tepi klip lain. Hasil terurut.
List<SnapPoint> buildSnapPoints(
  Iterable<WordSpan> words, {
  int? playheadMs,
  Iterable<int> otherClipEdgesMs = const [],
}) {
  final out = <SnapPoint>[];
  for (final w in words) {
    out.add(SnapPoint(w.startMs, SnapKind.wordStart));
    out.add(SnapPoint(
        w.endMs, w.endsSentence ? SnapKind.sentenceEnd : SnapKind.wordEnd));
  }
  if (playheadMs != null) out.add(SnapPoint(playheadMs, SnapKind.playhead));
  for (final e in otherClipEdgesMs) {
    out.add(SnapPoint(e, SnapKind.otherClip));
  }
  out.sort((a, b) => a.ms.compareTo(b.ms));
  return out;
}

/// Batas kata/kalimat berikutnya (untuk Shift+panah). Null bila tidak ada.
int? neighborSnapMs(int ms, List<SnapPoint> sorted, {required bool forward}) {
  if (forward) {
    for (final p in sorted) {
      if (p.ms > ms) return p.ms;
    }
    return null;
  }
  for (var i = sorted.length - 1; i >= 0; i--) {
    if (sorted[i].ms < ms) return sorted[i].ms;
  }
  return null;
}

/// Terapkan trim dengan snap, kuantisasi frame, dan batas (min/max/sumber).
/// - start: [targetMs] = posisi baru titik IN
/// - end:   [targetMs] = posisi baru titik OUT
/// - move:  [targetMs] = posisi baru titik IN (durasi tetap)
TrimResult applyTrim({
  required ClipRange current,
  required TrimEdge edge,
  required int targetMs,
  required TrimLimits limits,
  List<SnapPoint> sortedSnaps = const [],
  int snapThresholdMs = 120,
  bool snap = true,
  int? fps,
}) {
  var t = targetMs;
  SnapPoint? hit;

  if (snap && sortedSnaps.isNotEmpty) {
    if (edge == TrimEdge.move) {
      final dur = current.durationMs;
      final a = nearestSnap(t, sortedSnaps, snapThresholdMs);
      final b = nearestSnap(t + dur, sortedSnaps, snapThresholdMs);
      if (a != null &&
          (b == null || (a.ms - t).abs() <= (b.ms - (t + dur)).abs())) {
        hit = a;
        t = a.ms;
      } else if (b != null) {
        hit = b;
        t = b.ms - dur;
      }
    } else {
      hit = nearestSnap(t, sortedSnaps, snapThresholdMs);
      if (hit != null) t = hit.ms;
    }
  }

  if (hit == null && fps != null && fps > 0) {
    final frame = 1000 / fps;
    t = ((t / frame).round() * frame).round();
  }

  if (edge == TrimEdge.start) {
    final lo = math.max(0, current.endMs - limits.maxClipMs);
    final hi = current.endMs - limits.minClipMs;
    if (hi < lo) return TrimResult(current);
    return TrimResult(ClipRange(clampInt(t, lo, hi), current.endMs), hit);
  }

  if (edge == TrimEdge.end) {
    final lo = current.startMs + limits.minClipMs;
    final hi =
        math.min(limits.sourceDurationMs, current.startMs + limits.maxClipMs);
    if (hi < lo) return TrimResult(current);
    return TrimResult(ClipRange(current.startMs, clampInt(t, lo, hi)), hit);
  }

  // move
  final dur = current.durationMs;
  final hi = limits.sourceDurationMs - dur;
  if (hi < 0) return TrimResult(current);
  final s = clampInt(t, 0, hi);
  return TrimResult(ClipRange(s, s + dur), hit);
}

