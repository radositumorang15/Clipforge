import 'dart:async';
import 'package:flutter_test/flutter_test.dart';
import 'package:clipforge_app/core/editor/clip_edit_session.dart';
import 'package:clipforge_app/core/editor/trim_math.dart';

void main() {
  const limits = TrimLimits(sourceDurationMs: 600000);

  group('applyTrim', () {
    test('IN tidak boleh melewati OUT - durasi minimal', () {
      final r = applyTrim(
        current: const ClipRange(10000, 40000),
        edge: TrimEdge.start,
        targetMs: 39500,
        limits: limits,
      );
      expect(r.range, const ClipRange(39000, 40000));
    });

    test('IN tidak boleh negatif', () {
      final r = applyTrim(
        current: const ClipRange(10000, 40000),
        edge: TrimEdge.start,
        targetMs: -500,
        limits: limits,
      );
      expect(r.range.startMs, 0);
    });

    test('durasi maksimal dihormati saat menarik IN ke kiri', () {
      final r = applyTrim(
        current: const ClipRange(100000, 250000),
        edge: TrimEdge.start,
        targetMs: 0,
        limits: limits,
      );
      expect(r.range, const ClipRange(70000, 250000));
    });

    test('OUT tidak boleh melewati akhir sumber', () {
      final r = applyTrim(
        current: const ClipRange(590000, 599000),
        edge: TrimEdge.end,
        targetMs: 700000,
        limits: limits,
      );
      expect(r.range.endMs, 600000);
    });

    test('snap ke batas kata dalam ambang, tidak snap di luar ambang', () {
      final points = buildSnapPoints(const [
        WordSpan(12000, 12400, 'halo'),
        WordSpan(15000, 15300, 'dunia.'),
      ]);
      final near = applyTrim(
        current: const ClipRange(10000, 40000),
        edge: TrimEdge.start,
        targetMs: 12050,
        limits: limits,
        sortedSnaps: points,
        snapThresholdMs: 120,
      );
      expect(near.range.startMs, 12000);
      expect(near.snap?.ms, 12000);

      final far = applyTrim(
        current: const ClipRange(10000, 40000),
        edge: TrimEdge.start,
        targetMs: 13500,
        limits: limits,
        sortedSnaps: points,
        snapThresholdMs: 120,
      );
      expect(far.range.startMs, 13500);
      expect(far.snap, isNull);
    });

    test('move mempertahankan durasi dan berhenti di batas sumber', () {
      final r = applyTrim(
        current: const ClipRange(10000, 40000),
        edge: TrimEdge.move,
        targetMs: 590000,
        limits: limits,
      );
      expect(r.range, const ClipRange(570000, 600000));
    });

    test('kuantisasi frame 30 fps tanpa snap', () {
      final r = applyTrim(
        current: const ClipRange(10000, 40000),
        edge: TrimEdge.start,
        targetMs: 10020,
        limits: limits,
        fps: 30,
      );
      expect(r.range.startMs, 10033);
    });
  });

  group('ClipEditSession', () {
    test('commit beruntun digabung menjadi satu simpan terakhir', () async {
      final saved = <ClipRange>[];
      final s = ClipEditSession(
        range: const ClipRange(0, 10000),
        spec: const {},
        persist: (r, spec) async => saved.add(r),
        debounce: const Duration(milliseconds: 20),
      );
      s.commitRange(const ClipRange(100, 10000));
      s.commitRange(const ClipRange(200, 10000));
      s.commitRange(const ClipRange(300, 10000));
      await s.flush();
      expect(saved, [const ClipRange(300, 10000)]);
      s.dispose();
    });

    test('perubahan saat simpan berjalan tidak dijatuhkan', () async {
      final saved = <ClipRange>[];
      final gate = Completer<void>();
      var first = true;
      final s = ClipEditSession(
        range: const ClipRange(0, 10000),
        spec: const {},
        persist: (r, spec) async {
          saved.add(r);
          if (first) {
            first = false;
            await gate.future;
          }
        },
        debounce: const Duration(milliseconds: 5),
      );
      s.commitRange(const ClipRange(100, 10000));
      final f1 = s.flush();
      await Future<void>.delayed(Duration.zero);
      s.commitRange(const ClipRange(200, 10000));
      final f2 = s.flush();
      gate.complete();
      await Future.wait([f1, f2]);
      expect(saved, [const ClipRange(100, 10000), const ClipRange(200, 10000)]);
      s.dispose();
    });

    test('undo dan redo memulihkan rentang', () {
      final s = ClipEditSession(
        range: const ClipRange(0, 10000),
        spec: const {},
        persist: (r, spec) async {},
      );
      s.commitRange(const ClipRange(100, 10000));
      s.commitRange(const ClipRange(200, 10000));
      s.undo();
      expect(s.range, const ClipRange(100, 10000));
      s.undo();
      expect(s.range, const ClipRange(0, 10000));
      s.redo();
      expect(s.range, const ClipRange(100, 10000));
      s.dispose();
    });

    test('patchSpec ikut riwayat undo', () {
      final s = ClipEditSession(
        range: const ClipRange(0, 10000),
        spec: const {'filter': 'Normal'},
        persist: (r, spec) async {},
      );
      s.patchSpec({'filter': 'Vibrant'});
      expect(s.spec['filter'], 'Vibrant');
      s.undo();
      expect(s.spec['filter'], 'Normal');
      s.dispose();
    });
  });
}

