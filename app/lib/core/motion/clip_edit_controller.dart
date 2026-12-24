import 'dart:async';
import 'dart:collection';

import 'package:flutter/foundation.dart';

import '../diagnostics/perf_trace.dart';

/// Snapshot lokal yang sudah dikonfirmasi server (atau seed dari load).
class ClipEditSnapshot {
  const ClipEditSnapshot({
    required this.clipId,
    required this.rev,
    this.motionRev = 0,
    this.editSpec,
    this.motionSpec,
    this.extra = const {},
  });

  final String clipId;
  /// = server `edit_rev`.
  final int rev;
  /// = server `motion_rev`.
  final int motionRev;
  final Map<String, dynamic>? editSpec;
  final Map<String, dynamic>? motionSpec;
  final Map<String, dynamic> extra;

  ClipEditSnapshot copyWith({
    int? rev,
    int? motionRev,
    Map<String, dynamic>? editSpec,
    Map<String, dynamic>? motionSpec,
    Map<String, dynamic>? extra,
  }) {
    return ClipEditSnapshot(
      clipId: clipId,
      rev: rev ?? this.rev,
      motionRev: motionRev ?? this.motionRev,
      editSpec: editSpec ?? this.editSpec,
      motionSpec: motionSpec ?? this.motionSpec,
      extra: extra ?? this.extra,
    );
  }
}

/// Hasil PUT dari lapisan network.
typedef ClipPutResult = ({
  bool ok,
  int? editRev,
  int? motionRev,
  bool conflict,
});

class _ClipPending {
  final Map<String, dynamic> payload = {};
  bool invalidate = false;
}

/// Satu PUT berjalan; antrean **per clipId**; rollback ke [_confirmed] **tanpa** requeue.
class ClipEditController {
  ClipEditController(
    this._put, {
    this.onFlushFailed,
    this.onFlushSucceeded,
    this.onMotionStale,
  });

  final Future<ClipPutResult> Function(
    String clipId,
    Map<String, dynamic> payload, {
    required bool invalidate,
  }) _put;

  final void Function(
    ClipEditSnapshot confirmed,
    Map<String, dynamic> failedPayload,
  )? onFlushFailed;

  final void Function(String clipId, Map<String, dynamic> payload)?
      onFlushSucceeded;

  /// Konflik `motion_rev`: jangan retry — muat ulang plan dari server.
  final void Function(String clipId)? onMotionStale;

  final Map<String, ClipEditSnapshot> _confirmed = {};
  final Map<String, _ClipPending> _pendingByClip = {};
  final ListQueue<String> _order = ListQueue<String>();

  Timer? _debounce;
  bool _flushing = false;
  Completer<bool>? _flushWaiters;
  bool _disposed = false;

  /// Notifier ringan untuk menampilkan status simpan (`Tersimpan` / `Menyimpan…`) di UI tanpa `setState` root.
  final ValueNotifier<bool> savingNotifier = ValueNotifier<bool>(false);

  void _syncSavingNotifier() {
    if (_disposed) return;
    final busy = hasPending;
    if (savingNotifier.value != busy) {
      savingNotifier.value = busy;
    }
  }

  /// Mirror edit_rev terakhir (global helper; prefer [revOf]).
  int rev = 0;

  bool get isFlushing => _flushing;

  bool get hasPending =>
      _pendingByClip.values.any((p) => p.payload.isNotEmpty) || _flushing;

  ClipEditSnapshot? confirmedOf(String clipId) => _confirmed[clipId];

  int revOf(String clipId) => _confirmed[clipId]?.rev ?? rev;

  int motionRevOf(String clipId) => _confirmed[clipId]?.motionRev ?? 0;

  bool hasPendingFor(String clipId) => _pendingByClip.containsKey(clipId);

  void seedConfirmed(ClipEditSnapshot snap) {
    _confirmed[clipIdSafe(snap)] = snap;
    if (snap.rev > rev) rev = snap.rev;
  }

  /// Setelah PUT `/edit` (caption/override): selaraskan rev tanpa mengubah edit lokal.
  void adoptServerEditRev(String clipId, int? editRev, {int? motionRev}) {
    if (editRev == null && motionRev == null) return;
    final prev = _confirmed[clipId];
    final nextEdit = editRev ?? prev?.rev ?? rev;
    final nextMotion = motionRev ?? prev?.motionRev ?? 0;
    if (prev == null) {
      _confirmed[clipId] = ClipEditSnapshot(
        clipId: clipId,
        rev: nextEdit,
        motionRev: nextMotion,
      );
    } else {
      _confirmed[clipId] = prev.copyWith(
        rev: nextEdit > prev.rev ? nextEdit : prev.rev,
        motionRev: nextMotion > prev.motionRev ? nextMotion : prev.motionRev,
      );
    }
    if (nextEdit > rev) rev = nextEdit;
  }

  static String clipIdSafe(ClipEditSnapshot s) => s.clipId;

  void enqueue(
    String clipId,
    Map<String, dynamic> patch, {
    bool invalidate = false,
    int debounceMs = 600,
    bool autoFlush = true,
    @Deprecated('Rollback memakai confirmed') ClipEditSnapshot? localSnapshot,
  }) {
    if (_disposed) return;
    final cleaned = _sanitize(patch);
    final slot = _pendingByClip.putIfAbsent(clipId, _ClipPending.new);
    _mergeInto(slot.payload, cleaned);
    slot.invalidate = slot.invalidate || invalidate;
    if (!_order.contains(clipId)) _order.add(clipId);
    _syncSavingNotifier();

    _debounce?.cancel();
    if (debounceMs <= 0) {
      if (autoFlush) unawaited(flushNow());
      return;
    }
    _debounce = Timer(Duration(milliseconds: debounceMs), () {
      unawaited(flushNow());
    });
  }

  Future<bool> enqueueAndFlush(
    String clipId,
    Map<String, dynamic> patch, {
    bool invalidate = false,
    @Deprecated('Rollback memakai confirmed') ClipEditSnapshot? localSnapshot,
  }) {
    enqueue(
      clipId,
      patch,
      invalidate: invalidate,
      debounceMs: 0,
      autoFlush: false,
    );
    return flushNow();
  }

  Future<bool> flushNow() async {
    if (_disposed && !_flushing && _order.isEmpty) return true;
    _debounce?.cancel();
    _debounce = null;

    if (_flushing) {
      final w = _flushWaiters;
      final inFlightOk = w != null ? await w.future : true;
      if (_order.isNotEmpty && !_disposed) {
        return flushNow();
      }
      return inFlightOk;
    }

    if (_order.isEmpty) return true;

    final clipId = _order.removeFirst();
    final slot = _pendingByClip.remove(clipId);
    if (slot == null || slot.payload.isEmpty) {
      return flushNow();
    }

    final payload = Map<String, dynamic>.from(slot.payload);
    final confirmed = _confirmed[clipId];
    payload['edit_rev'] = confirmed?.rev ?? revOf(clipId);
    if (payload.containsKey('motion_spec')) {
      payload['motion_rev'] = confirmed?.motionRev ?? motionRevOf(clipId);
    }
    final invalidate = slot.invalidate;

    _flushing = true;
    final waiters = Completer<bool>();
    _flushWaiters = waiters;

    var ok = false;
    final saveSw = Stopwatch()..start();
    var hadConflict = false;
    try {
      var result = await _put(clipId, payload, invalidate: invalidate);
      final hasMotion = payload.containsKey('motion_spec');
      var handled = false;
      // 409: seed rev server. Retry aman bila motion_rev klien masih cocok
      // (hanya edit_rev basi — mis. autosave media). motion_rev basi → no retry
      // (hindari menimpa plan regenerate).
      if (!result.ok && result.conflict) {
        hadConflict = true;
        final clientMotionRev = hasMotion
            ? (payload['motion_rev'] as int? ??
                confirmed?.motionRev ??
                motionRevOf(clipId))
            : null;
        adoptServerEditRev(
          clipId,
          result.editRev,
          motionRev: result.motionRev,
        );
        final motionRevOk = !hasMotion ||
            result.motionRev == null ||
            result.motionRev == clientMotionRev;
        if (hasMotion && !motionRevOk) {
          debugPrint(
            'ClipEditController: CONFLICT motion_rev clip=$clipId — no retry',
          );
          final snap = _confirmed[clipId] ??
              confirmed ??
              ClipEditSnapshot(clipId: clipId, rev: revOf(clipId));
          onFlushFailed?.call(snap, payload);
          onMotionStale?.call(clipId);
          handled = true;
          ok = false;
        } else {
          debugPrint(
            'ClipEditController: CONFLICT clip=$clipId — seed rev & retry'
            '${hasMotion ? ' (motion_rev ok)' : ''}',
          );
          payload['edit_rev'] = revOf(clipId);
          if (hasMotion) {
            payload['motion_rev'] = motionRevOf(clipId);
          }
          result = await _put(clipId, payload, invalidate: invalidate);
        }
      }
      if (!handled) {
        ok = result.ok;
        if (ok) {
          final base = _confirmed[clipId] ?? confirmed;
          final nextEdit = result.editRev ?? ((base?.rev ?? rev) + 1);
          final nextMotion = result.motionRev ??
              (hasMotion
                  ? (base?.motionRev ?? 0) + 1
                  : (base?.motionRev ?? 0));
          rev = nextEdit;
          _confirmed[clipId] = ClipEditSnapshot(
            clipId: clipId,
            rev: nextEdit,
            motionRev: nextMotion,
            editSpec: _mergeEditSpecs(base?.editSpec, payload['edit_spec']),
            motionSpec: payload['motion_spec'] is Map
                ? Map<String, dynamic>.from(payload['motion_spec'] as Map)
                : base?.motionSpec,
            extra: {
              ...?base?.extra,
              if (payload.containsKey('hook_headline'))
                'hook_headline': payload['hook_headline'],
            },
          );
          onFlushSucceeded?.call(clipId, payload);
        } else {
          debugPrint('ClipEditController: PUT gagal clip=$clipId — buang patch');
          final snap = _confirmed[clipId] ??
              confirmed ??
              ClipEditSnapshot(clipId: clipId, rev: revOf(clipId));
          onFlushFailed?.call(snap, payload);
        }
      }
    } catch (e, st) {
      debugPrint('ClipEditController: exception clip=$clipId: $e\n$st');
      ok = false;
      final snap = _confirmed[clipId] ??
          confirmed ??
          ClipEditSnapshot(clipId: clipId, rev: revOf(clipId));
      onFlushFailed?.call(snap, payload);
    } finally {
      saveSw.stop();
      PerfTrace.record(
        'clip_save',
        saveSw.elapsedMicroseconds,
        detail: 'clip_id=$clipId ok=$ok conflict=$hadConflict',
      );
      _flushing = false;
      _syncSavingNotifier();
      waiters.complete(ok);
      if (identical(_flushWaiters, waiters)) _flushWaiters = null;
    }

    if (ok && _order.isNotEmpty && !_disposed) {
      return flushNow();
    }
    return ok;
  }

  Future<bool> flushAll() async {
    _debounce?.cancel();
    _debounce = null;
    var allOk = true;
    while (_order.isNotEmpty || _flushing) {
      final ok = await flushNow();
      if (!ok) {
        allOk = false;
        if (!_flushing) break;
      }
    }
    return allOk;
  }

  void dispose() {
    _debounce?.cancel();
    _debounce = null;
    _disposed = true;
    savingNotifier.dispose();
  }

  static Map<String, dynamic>? _mergeEditSpecs(
    Map<String, dynamic>? prev,
    Object? patch,
  ) {
    if (patch is! Map) return prev;
    final out = Map<String, dynamic>.from(prev ?? {});
    out.addAll(Map<String, dynamic>.from(patch));
    return out;
  }

  static Map<String, dynamic> _sanitize(Map<String, dynamic> patch) {
    final out = Map<String, dynamic>.from(patch);
    final edit = out['edit_spec'];
    if (edit is Map) {
      final e = Map<String, dynamic>.from(edit);
      e.remove('captions');
      out['edit_spec'] = e;
    }
    return out;
  }

  static void _mergeInto(Map<String, dynamic> target, Map<String, dynamic> src) {
    for (final e in src.entries) {
      final k = e.key;
      final v = e.value;
      if (k == 'edit_spec' && v is Map && target[k] is Map) {
        final merged = Map<String, dynamic>.from(target[k] as Map);
        for (final ee in Map<String, dynamic>.from(v).entries) {
          merged[ee.key] = ee.value;
        }
        target[k] = merged;
      } else {
        target[k] = v;
      }
    }
  }
}
