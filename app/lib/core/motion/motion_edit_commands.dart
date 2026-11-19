import 'dart:convert';

/// Snapshot ringan untuk undo/redo edit motion + edit_spec di Editor.
class MotionEditSnapshot {
  const MotionEditSnapshot({
    required this.label,
    this.editSpec,
    this.motionSpec,
  });

  final String label;
  final Map<String, dynamic>? editSpec;
  final Map<String, dynamic>? motionSpec;

  MotionEditSnapshot copyDeep() => MotionEditSnapshot(
        label: label,
        editSpec: editSpec == null
            ? null
            : Map<String, dynamic>.from(
                jsonDecode(jsonEncode(editSpec)) as Map,
              ),
        motionSpec: motionSpec == null
            ? null
            : Map<String, dynamic>.from(
                jsonDecode(jsonEncode(motionSpec)) as Map,
              ),
      );
}

/// Command stack sederhana (snapshot), kapasitas terbatas.
class MotionEditCommandStack {
  MotionEditCommandStack({this.capacity = 40});

  final int capacity;
  final List<MotionEditSnapshot> _undo = [];
  final List<MotionEditSnapshot> _redo = [];

  bool get canUndo => _undo.isNotEmpty;
  bool get canRedo => _redo.isNotEmpty;

  void clear() {
    _undo.clear();
    _redo.clear();
  }

  /// Panggil **sebelum** mutasi: menyimpan [before].
  void pushBefore(MotionEditSnapshot before) {
    _undo.add(before.copyDeep());
    while (_undo.length > capacity) {
      _undo.removeAt(0);
    }
    _redo.clear();
  }

  MotionEditSnapshot? undo(MotionEditSnapshot current) {
    if (_undo.isEmpty) return null;
    _redo.add(current.copyDeep());
    return _undo.removeLast();
  }

  MotionEditSnapshot? redo(MotionEditSnapshot current) {
    if (_redo.isEmpty) return null;
    _undo.add(current.copyDeep());
    return _redo.removeLast();
  }
}

/// Tandai beat aktif di [absoluteMs] sebagai `locked: true` agar Gemini tidak menimpa.
Map<String, dynamic>? lockBeatAt(
  Map<String, dynamic>? motionSpec,
  int absoluteMs, {
  void Function(Map<String, dynamic> beat)? mutate,
}) {
  if (motionSpec == null) return null;
  final plan = Map<String, dynamic>.from(
    jsonDecode(jsonEncode(motionSpec)) as Map,
  );
  final beats = plan['beats'];
  if (beats is! List) return plan;
  final next = <dynamic>[];
  for (final b in beats) {
    if (b is! Map) {
      next.add(b);
      continue;
    }
    final m = Map<String, dynamic>.from(b);
    final start = (m['start_ms'] as num?)?.toInt() ?? 0;
    final end = (m['end_ms'] as num?)?.toInt() ?? start;
    if (absoluteMs >= start && absoluteMs < end) {
      m['locked'] = true;
      mutate?.call(m);
    }
    next.add(m);
  }
  plan['beats'] = next;
  return plan;
}

/// Tulis posisi teks ke beat aktif (custom layers / content) + kunci beat.
Map<String, dynamic>? writeTextLayoutToMotionPlan({
  required Map<String, dynamic>? motionSpec,
  required int absoluteMs,
  required String key,
  required double x,
  required double y,
  required double scale,
}) {
  return lockBeatAt(motionSpec, absoluteMs, mutate: (beat) {
    final overlays = Map<String, dynamic>.from(
      beat['editor_overlays'] as Map? ?? const {},
    );
    overlays[key] = {'x': x, 'y': y, 'scale': scale};
    beat['editor_overlays'] = overlays;
  });
}
