import 'package:clipforge_app/core/diagnostics/perf_trace.dart';
import 'package:clipforge_app/core/models/timeline_effects.dart';
import 'package:clipforge_app/core/motion/clip_edit_controller.dart';
import 'package:flutter_test/flutter_test.dart';

int _percentileUs(List<int> sorted, double p) {
  if (sorted.isEmpty) return 0;
  final idx = ((sorted.length - 1) * p).round().clamp(0, sorted.length - 1);
  return sorted[idx];
}

void main() {
  group('Phase 0 Baseline Benchmarks (Read-Only Behavior)', () {
    test('Baseline TimelineEffect.activeAt + combinedEffectMatrix @ 60fps (10s window)', () {
      PerfTrace.enabled = false;
      final editSpec = <String, dynamic>{
        'effects_enabled': true,
        'timeline_segments': {
          'effect': [
            for (var i = 0; i < 6; i++)
              {
                'id': 'fx_$i',
                'filter': switch (i % 4) {
                  0 => 'Vibrant',
                  1 => 'Dramatic',
                  2 => 'Teal & Orange',
                  _ => 'Warm',
                },
                'intensity': 0.85,
                'start_ms': i * 1500,
                'end_ms': (i + 1) * 1500 + 600,
              },
          ],
        },
      };

      // Warmup
      for (var t = 0; t < 120; t++) {
        final active = TimelineEffect.activeAt(editSpec, t * 16);
        combinedEffectMatrix(active);
      }

      const trials = 15;
      const ticksPerTrial = 600; // 10 detik @ 60fps
      final trialUs = <int>[];
      final perTickUs = <int>[];

      for (var run = 0; run < trials; run++) {
        final swTrial = Stopwatch()..start();
        for (var t = 0; t < ticksPerTrial; t++) {
          final ms = (t * 16) % 9500;
          final swTick = Stopwatch()..start();
          final active = TimelineEffect.activeAt(editSpec, ms);
          final matrix = combinedEffectMatrix(active);
          swTick.stop();
          perTickUs.add(swTick.elapsedMicroseconds);
          if (ms < 9000) {
            expect(matrix, isNotNull);
          }
        }
        swTrial.stop();
        trialUs.add(swTrial.elapsedMicroseconds);
      }

      trialUs.sort();
      perTickUs.sort();
      final trialP50Ms = _percentileUs(trialUs, 0.50) / 1000.0;
      final trialP95Ms = _percentileUs(trialUs, 0.95) / 1000.0;
      final tickP50Us = _percentileUs(perTickUs, 0.50);
      final tickP95Us = _percentileUs(perTickUs, 0.95);

      // ignore: avoid_print
      print(
        '[BASELINE_DART] TimelineEffect 600 ticks (6 segments): '
        'trial_p50=${trialP50Ms.toStringAsFixed(2)}ms '
        'trial_p95=${trialP95Ms.toStringAsFixed(2)}ms '
        'per_tick_p50=${tickP50Us}us per_tick_p95=${tickP95Us}us',
      );
      expect(trialUs.length, trials);
    });

    test('Baseline ClipEditController rapid enqueue + serial flush + PerfTrace latency', () async {
      PerfTrace.enabled = true;
      PerfTrace.reset();
      var putCount = 0;
      final ctl = ClipEditController((clipId, payload, {required invalidate}) async {
        putCount++;
        await Future<void>.delayed(const Duration(milliseconds: 5));
        return (
          ok: true,
          editRev: ((payload['edit_rev'] as int?) ?? 0) + 1,
          motionRev: 0,
          conflict: false,
        );
      });
      ctl.seedConfirmed(const ClipEditSnapshot(clipId: 'c1', rev: 1));

      final sw = Stopwatch()..start();
      for (var i = 0; i < 25; i++) {
        ctl.enqueue('c1', {'edit_spec': {'zoom': 1.0 + i * 0.01}}, debounceMs: 20);
      }
      await ctl.flushNow();
      sw.stop();

      final saveSamples = PerfTrace.samples.where((s) => s.operation == 'clip_save').toList();
      // ignore: avoid_print
      print(
        '[BASELINE_DART] ClipEditController 25 rapid edits -> puts=$putCount '
        'total_ms=${sw.elapsedMilliseconds} samples=${saveSamples.length}',
      );
      expect(putCount, 1);
      expect(ctl.revOf('c1'), 2);
      expect(saveSamples, isNotEmpty);
      ctl.dispose();
    });
  });
}

