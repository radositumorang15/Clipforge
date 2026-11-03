// Sesi edit "local-first": perubahan langsung terlihat di UI, disimpan ke
// backend dengan debounce, tidak pernah dijatuhkan, dan bisa di-undo/redo.
import 'dart:async';
import 'dart:convert';

import 'package:flutter/foundation.dart';

import 'trim_math.dart';

enum SaveStatus { saved, pending, saving, error }

typedef PersistClip = Future<void> Function(
  ClipRange range,
  Map<String, dynamic> spec,
);

class _Snap {
  _Snap(this.range, this.spec);
  final ClipRange range;
  final Map<String, dynamic> spec;
  String get key => '${range.startMs}-${range.endMs}|${jsonEncode(spec)}';
}

Map<String, dynamic> _clone(Map<String, dynamic> m) =>
    jsonDecode(jsonEncode(m)) as Map<String, dynamic>;

class ClipEditSession extends ChangeNotifier {
  ClipEditSession({
    required ClipRange range,
    required Map<String, dynamic> spec,
    required this.persist,
    this.debounce = const Duration(milliseconds: 400),
    this.maxHistory = 100,
  })  : _range = range,
        _spec = _clone(spec),
        _committed = _Snap(range, _clone(spec)),
        _lastSavedKey = _Snap(range, _clone(spec)).key;

  final PersistClip persist;
  final Duration debounce;
  final int maxHistory;

  ClipRange _range;
  Map<String, dynamic> _spec;
  _Snap _committed;
  String _lastSavedKey;
  final List<_Snap> _undo = [];
  final List<_Snap> _redo = [];
  Timer? _timer;
  Future<void> _inflight = Future<void>.value();
  bool _disposed = false;

  final ValueNotifier<SaveStatus> status =
      ValueNotifier<SaveStatus>(SaveStatus.saved);
  Object? lastError;

  ClipRange get range => _range;
  Map<String, dynamic> get spec => _spec;
  bool get canUndo => _undo.isNotEmpty;
  bool get canRedo => _redo.isNotEmpty;

  /// Saat drag: UI mengikuti jari, tanpa riwayat dan tanpa simpan.
  void previewRange(ClipRange r) {
    if (r == _range) return;
    _range = r;
    notifyListeners();
  }

  /// Akhir gestur: masuk riwayat dan dijadwalkan simpan.
  void commitRange(ClipRange r) => _commit(r, _spec);

  void patchSpec(Map<String, dynamic> patch) =>
      _commit(_range, <String, dynamic>{..._spec, ...patch});

  void _commit(ClipRange r, Map<String, dynamic> s) {
    final next = _Snap(r, _clone(s));
    _range = next.range;
    _spec = next.spec;
    if (next.key == _committed.key) {
      notifyListeners();
      return;
    }
    _undo.add(_committed);
    if (_undo.length > maxHistory) _undo.removeAt(0);
    _redo.clear();
    _committed = next;
    _schedulePersist();
    notifyListeners();
  }

  void undo() {
    if (_undo.isEmpty) return;
    _redo.add(_committed);
    _committed = _undo.removeLast();
    _apply(_committed);
  }

  void redo() {
    if (_redo.isEmpty) return;
    _undo.add(_committed);
    _committed = _redo.removeLast();
    _apply(_committed);
  }

  void _apply(_Snap s) {
    _range = s.range;
    _spec = _clone(s.spec);
    _schedulePersist();
    notifyListeners();
  }

  void _setStatus(SaveStatus s) {
    if (!_disposed) status.value = s;
  }

  void _schedulePersist() {
    _setStatus(SaveStatus.pending);
    _timer?.cancel();
    _timer = Timer(debounce, () {
      flush();
    });
  }

  /// Simpan status terbaru sekarang. Panggilan beruntun diantrekan (tidak
  /// ada yang dijatuhkan). Panggil sebelum keluar layar atau export.
  Future<void> flush() {
    _timer?.cancel();
    _inflight = _inflight.then((_) => _saveLatest());
    return _inflight;
  }

  /// Ulangi simpan setelah error.
  Future<void> retry() => flush();

  Future<void> _saveLatest() async {
    final snap = _committed;
    final key = snap.key;
    if (key == _lastSavedKey) {
      _setStatus(SaveStatus.saved);
      return;
    }
    _setStatus(SaveStatus.saving);
    try {
      await persist(snap.range, snap.spec);
      _lastSavedKey = key;
      lastError = null;
      _setStatus(_committed.key == _lastSavedKey
          ? SaveStatus.saved
          : SaveStatus.pending);
    } catch (e) {
      lastError = e;
      _setStatus(SaveStatus.error);
    }
  }

  @override
  void dispose() {
    _disposed = true;
    _timer?.cancel();
    status.dispose();
    super.dispose();
  }
}

