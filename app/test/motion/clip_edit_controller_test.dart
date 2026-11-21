import 'dart:async';

import 'package:clipforge_app/core/motion/clip_edit_controller.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('PUT gagal → rollback confirmed, patch dibuang (bukan requeue)', () async {
    ClipEditSnapshot? rolled;
    final ctl = ClipEditController(
      (id, payload, {required invalidate}) async =>
          (ok: false, editRev: null, motionRev: null, conflict: false),
      onFlushFailed: (confirmed, _) => rolled = confirmed,
    );
    ctl.seedConfirmed(
      const ClipEditSnapshot(
        clipId: 'a',
        rev: 3,
        motionRev: 1,
        editSpec: {'reframe': 'old'},
      ),
    );
    final ok = await ctl.enqueueAndFlush('a', {
      'edit_spec': {'reframe': 'new'},
    });
    expect(ok, isFalse);
    expect(rolled?.editSpec?['reframe'], 'old');
    expect(rolled?.rev, 3);
    expect(ctl.hasPending, isFalse);
  });

  test('409 CONFLICT edit_spec → seed rev server, retry sekali, sukses', () async {
    var calls = 0;
    final ctl = ClipEditController((id, payload, {required invalidate}) async {
      calls++;
      if (calls == 1) {
        expect(payload['edit_rev'], 1);
        return (ok: false, editRev: 5, motionRev: 0, conflict: true);
      }
      expect(payload['edit_rev'], 5);
      return (ok: true, editRev: 6, motionRev: 0, conflict: false);
    });
    ctl.seedConfirmed(
      const ClipEditSnapshot(
        clipId: 'a',
        rev: 1,
        editSpec: {'reframe': 'x'},
      ),
    );
    final ok = await ctl.enqueueAndFlush('a', {
      'edit_spec': {'reframe': 'y'},
    });
    expect(ok, isTrue);
    expect(calls, 2);
    expect(ctl.confirmedOf('a')?.rev, 6);
    expect(ctl.confirmedOf('a')?.editSpec?['reframe'], 'y');
  });

  test('409 CONFLICT motion_rev basi → tidak retry, onMotionStale', () async {
    var calls = 0;
    var stale = false;
    ClipEditSnapshot? rolled;
    final ctl = ClipEditController(
      (id, payload, {required invalidate}) async {
        calls++;
        return (ok: false, editRev: 2, motionRev: 9, conflict: true);
      },
      onFlushFailed: (c, _) => rolled = c,
      onMotionStale: (_) => stale = true,
    );
    ctl.seedConfirmed(
      const ClipEditSnapshot(
        clipId: 'a',
        rev: 1,
        motionRev: 3,
        motionSpec: {'beats': 'old'},
      ),
    );
    final ok = await ctl.enqueueAndFlush('a', {
      'motion_spec': {'beats': 'stale-local'},
      'edit_spec': {'reframe': []},
    });
    expect(ok, isFalse);
    expect(calls, 1);
    expect(stale, isTrue);
    expect(rolled?.motionSpec?['beats'], 'old');
    expect(ctl.motionRevOf('a'), 9);
  });

  test('409 CONFLICT edit_rev basi + motion_rev cocok → retry sekali', () async {
    var calls = 0;
    var stale = false;
    final ctl = ClipEditController(
      (id, payload, {required invalidate}) async {
        calls++;
        if (calls == 1) {
          expect(payload['edit_rev'], 1);
          expect(payload['motion_rev'], 3);
          // Server: hanya edit_rev naik (autosave media); motion_rev sama.
          return (ok: false, editRev: 5, motionRev: 3, conflict: true);
        }
        expect(payload['edit_rev'], 5);
        expect(payload['motion_rev'], 3);
        return (ok: true, editRev: 6, motionRev: 4, conflict: false);
      },
      onMotionStale: (_) => stale = true,
    );
    ctl.seedConfirmed(
      const ClipEditSnapshot(
        clipId: 'a',
        rev: 1,
        motionRev: 3,
        motionSpec: {'beats': 'local'},
      ),
    );
    final ok = await ctl.enqueueAndFlush('a', {
      'motion_spec': {'beats': 'local', 'framing': 'letterbox_16x9'},
      'edit_spec': {'crop_mode': 'blur_bg'},
    });
    expect(ok, isTrue);
    expect(calls, 2);
    expect(stale, isFalse);
    expect(ctl.confirmedOf('a')?.rev, 6);
    expect(ctl.confirmedOf('a')?.motionRev, 4);
  });

  test('adoptServerEditRev setelah caption tidak membuat angle 409', () async {
    final seenRevs = <int>[];
    final ctl = ClipEditController((id, payload, {required invalidate}) async {
      seenRevs.add(payload['edit_rev'] as int);
      return (
        ok: true,
        editRev: (payload['edit_rev'] as int) + 1,
        motionRev: 0,
        conflict: false,
      );
    });
    ctl.seedConfirmed(const ClipEditSnapshot(clipId: 'a', rev: 2));
    // Caption /edit di server tidak naikkan rev — tapi kalau naik, adopt.
    ctl.adoptServerEditRev('a', 2);
    await ctl.enqueueAndFlush('a', {
      'edit_spec': {'reframe': []},
    });
    expect(seenRevs, [2]);
    expect(ctl.revOf('a'), 3);
  });

  test('dua enqueue saat flush berjalan → keduanya terkirim berurutan', () async {
    final puts = <Map<String, dynamic>>[];
    final gate = Completer<void>();
    final ctl = ClipEditController((id, payload, {required invalidate}) async {
      puts.add({'id': id, ...payload});
      if (puts.length == 1) await gate.future;
      return (ok: true, editRev: puts.length, motionRev: 0, conflict: false);
    });
    ctl.seedConfirmed(const ClipEditSnapshot(clipId: 'a', rev: 0));

    final first = ctl.enqueueAndFlush('a', {
      'edit_spec': {'n': 1},
    });
    await Future<void>.delayed(Duration.zero);
    ctl.enqueue('a', {
      'edit_spec': {'n': 2},
    }, debounceMs: 0);
    gate.complete();
    expect(await first, isTrue);
    await ctl.flushAll();
    expect(puts.length, 2);
    expect(puts[0]['edit_spec']['n'], 1);
    expect(puts[1]['edit_spec']['n'], 2);
  });

  test('dispose tidak membuang pending — flushAll mengirim sisa', () async {
    final puts = <String>[];
    final ctl = ClipEditController((id, payload, {required invalidate}) async {
      puts.add(id);
      return (ok: true, editRev: 1, motionRev: 0, conflict: false);
    });
    ctl.enqueue('a', {
      'edit_spec': {'x': 1},
    }, debounceMs: 60_000);
    ctl.dispose();
    expect(ctl.hasPending, isTrue);
    expect(await ctl.flushAll(), isTrue);
    expect(puts, ['a']);
  });

  test('dua klip berbeda → patch tidak tercampur', () async {
    final puts = <Map<String, dynamic>>[];
    final ctl = ClipEditController((id, payload, {required invalidate}) async {
      puts.add({'id': id, 'edit_spec': payload['edit_spec']});
      return (ok: true, editRev: 1, motionRev: 0, conflict: false);
    });
    ctl.enqueue('a', {
      'edit_spec': {'only': 'A'},
    }, debounceMs: 0);
    ctl.enqueue('b', {
      'edit_spec': {'only': 'B'},
    }, debounceMs: 0);
    await ctl.flushAll();
    expect(puts.length, 2);
    final byId = {for (final p in puts) p['id'] as String: p['edit_spec']};
    expect(byId['a']['only'], 'A');
    expect(byId['b']['only'], 'B');
  });

  test('motion_spec menyertakan motion_rev dari confirmed', () async {
    Map<String, dynamic>? seen;
    final ctl = ClipEditController((id, payload, {required invalidate}) async {
      seen = payload;
      return (ok: true, editRev: 2, motionRev: 5, conflict: false);
    });
    ctl.seedConfirmed(
      const ClipEditSnapshot(clipId: 'a', rev: 1, motionRev: 4),
    );
    await ctl.enqueueAndFlush('a', {
      'motion_spec': {'beats': []},
    });
    expect(seen?['motion_rev'], 4);
    expect(ctl.confirmedOf('a')?.motionRev, 5);
  });
}
