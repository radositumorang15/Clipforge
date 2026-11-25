import 'dart:collection';
import 'package:flutter/foundation.dart';

/// Ringkasan sampel performa non-blocking untuk Stage Phase 0 & diagnostik runtime.
/// Aktif otomatis di `kDebugMode` atau bila `--dart-define=CLIPFORGE_PERF=true`.
class PerfSample {
  const PerfSample({
    required this.operation,
    required this.elapsedUs,
    this.detail,
    required this.timestampMs,
  });

  final String operation;
  final int elapsedUs;
  final String? detail;
  final int timestampMs;

  double get elapsedMs => elapsedUs / 1000.0;
}

class PerfTrace {
  static const bool _defineEnabled = bool.fromEnvironment('CLIPFORGE_PERF');
  static bool enabled = kDebugMode || _defineEnabled;
  static bool logToConsole = false;

  static const int _maxSamples = 256;
  static final ListQueue<PerfSample> _samples = ListQueue<PerfSample>(_maxSamples);

  static int effectEvalCount = 0;
  static int effectEvalTotalUs = 0;

  static List<PerfSample> get samples => List.unmodifiable(_samples);

  static void record(String operation, int elapsedUs, {String? detail}) {
    if (!enabled) return;
    if (_samples.length >= _maxSamples) {
      _samples.removeFirst();
    }
    final sample = PerfSample(
      operation: operation,
      elapsedUs: elapsedUs,
      detail: detail,
      timestampMs: DateTime.now().millisecondsSinceEpoch,
    );
    _samples.addLast(sample);
    if (logToConsole) {
      debugPrint(
        '[PERF] op=$operation elapsed_ms=${sample.elapsedMs.toStringAsFixed(2)}'
        '${detail != null ? ' $detail' : ''}',
      );
    }
  }

  static void recordEffectEval(int elapsedUs) {
    if (!enabled) return;
    effectEvalCount++;
    effectEvalTotalUs += elapsedUs;
    if (effectEvalCount % 60 == 0) {
      record(
        'effect_eval_batch_60',
        effectEvalTotalUs,
        detail: 'calls=$effectEvalCount',
      );
      effectEvalTotalUs = 0;
    }
  }

  static void reset() {
    _samples.clear();
    effectEvalCount = 0;
    effectEvalTotalUs = 0;
  }
}

