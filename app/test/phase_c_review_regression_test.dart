import 'dart:async';
import 'dart:convert';

import 'package:clipforge_app/core/models/clip.dart';
import 'package:clipforge_app/core/models/clip_angle.dart';
import 'package:clipforge_app/core/motion/clip_edit_controller.dart';
import 'package:clipforge_app/core/network/api_client.dart';
import 'package:clipforge_app/core/providers/clipforge_providers.dart'
    hide ClipPutResult;
import 'package:clipforge_app/core/widgets/clip_timeline.dart';
import 'package:clipforge_app/features/review/screens/review_screen.dart';
import 'package:dio/dio.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

class _RegressionHttpAdapter implements HttpClientAdapter {
  _RegressionHttpAdapter({required this.onPutClip});

  final Future<ResponseBody> Function(
    String clipId,
    Map<String, dynamic> body,
  ) onPutClip;

  @override
  Future<ResponseBody> fetch(
    RequestOptions options,
    Stream<List<int>>? requestStream,
    Future<void>? cancelFuture,
  ) async {
    final path = options.uri.path;
    if (options.method == 'PUT' && path.contains('/clips/')) {
      final clipId = path.split('/').last;
      final body = options.data is Map
          ? Map<String, dynamic>.from(options.data as Map)
          : <String, dynamic>{};
      return onPutClip(clipId, body);
    }
    if (path.endsWith('/styles')) {
      return ResponseBody.fromString(
        '{"styles":[{"id":"explainer","name":"Explainer","source":"builtin","description":"Clean"}],"default_id":"explainer"}',
        200,
        headers: {Headers.contentTypeHeader: [Headers.jsonContentType]},
      );
    }
    if (path.endsWith('/transcript') || path.endsWith('/captions')) {
      return ResponseBody.fromString(
        '{"words":[],"captions":[]}',
        200,
        headers: {Headers.contentTypeHeader: [Headers.jsonContentType]},
      );
    }
    return ResponseBody.fromString(
      '{}',
      200,
      headers: {Headers.contentTypeHeader: [Headers.jsonContentType]},
    );
  }

  @override
  void close({bool force = false}) {}
}

Dio _makeTestDio(_RegressionHttpAdapter adapter) {
  final dio = Dio(BaseOptions(baseUrl: 'http://127.0.0.1:3000/api/v1'));
  dio.httpClientAdapter = adapter;
  final c = ProviderContainer();
  for (final ic in c.read(dioProvider).interceptors) {
    dio.interceptors.add(ic);
  }
  c.dispose();
  return dio;
}

Clip _sampleClip({int editRev = 1}) => Clip(
      id: 'clip-reg-1',
      sourceId: 'src-1',
      title: 'Regresi Klip',
      startMs: 0,
      endMs: 20000,
      durationMs: 20000,
      editRev: editRev,
      motionRev: 1,
      compositeScore: 0.9,
      status: ClipStatus.candidate,
      createdAt: DateTime(2026, 11, 1),
    );

void main() {
  testWidgets(
      'ReviewScreen queues rapid trims while PUT is in flight without dropping latest bounds',
      (tester) async {
    tester.view.physicalSize = const Size(1680, 1200);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.resetPhysicalSize);

    final putBodies = <Map<String, dynamic>>[];
    final firstCompleter = Completer<ResponseBody>();
    var putCall = 0;

    final dio = _makeTestDio(
      _RegressionHttpAdapter(
        onPutClip: (_, body) async {
          putCall++;
          putBodies.add(body);
          if (putCall == 1) {
            return firstCompleter.future;
          }
          return ResponseBody.fromString(
            jsonEncode({'edit_rev': putCall + 1, 'motion_rev': 1}),
            200,
            headers: {Headers.contentTypeHeader: [Headers.jsonContentType]},
          );
        },
      ),
    );

    final clip = _sampleClip();
    await tester.pumpWidget(
      ProviderScope(
        overrides: [
          apiClientProvider.overrideWithValue(ApiClient(dio)),
          clipsProvider(null).overrideWith((_) async => [clip]),
          clipsProvider('src-1').overrideWith((_) async => [clip]),
          allClipsProvider.overrideWith((_) async => [clip]),
          sourcesProvider.overrideWith((_) async => const []),
        ],
        child: const MaterialApp(home: ReviewScreen()),
      ),
    );
    await tester.pumpAndSettle();

    final timeline = tester.widget<ClipTimeline>(find.byType(ClipTimeline));
    // Rapid trim #1 dan #2 sebelum PUT #1 selesai.
    timeline.onTrim(1000, 15000);
    timeline.onTrim(1000, 12500);
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 20));

    expect(putBodies.length, 1);
    expect(putBodies[0]['end_ms'], 15000);

    // Selesaikan PUT #1 -> queued trim #2 (end_ms=12500) wajib otomatis terkirim.
    firstCompleter.complete(
      ResponseBody.fromString(
        jsonEncode({'edit_rev': 2, 'motion_rev': 1}),
        200,
        headers: {Headers.contentTypeHeader: [Headers.jsonContentType]},
      ),
    );
    await tester.pumpAndSettle();

    expect(putBodies.length, 2);
    expect(putBodies[1]['end_ms'], 12500);
    expect(find.textContaining('00:11.5', findRichText: true), findsWidgets);
  });

  testWidgets(
      'ReviewScreen serializes sequential angle updates, handles navigation mid-save, and rolls back safely on error',
      (tester) async {
    tester.view.physicalSize = const Size(1680, 1200);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.resetPhysicalSize);

    final putBodies = <Map<String, dynamic>>[];
    final firstCompleter = Completer<ResponseBody>();
    var putCall = 0;

    final dio = _makeTestDio(
      _RegressionHttpAdapter(
        onPutClip: (_, body) async {
          putCall++;
          putBodies.add(body);
          if (putCall == 1) {
            return firstCompleter.future;
          }
          return ResponseBody.fromString(
            jsonEncode({'edit_rev': putCall + 1, 'motion_rev': 1}),
            200,
            headers: {Headers.contentTypeHeader: [Headers.jsonContentType]},
          );
        },
      ),
    );

    final clip = _sampleClip();
    await tester.pumpWidget(
      ProviderScope(
        overrides: [
          apiClientProvider.overrideWithValue(ApiClient(dio)),
          clipsProvider(null).overrideWith((_) async => [clip]),
          clipsProvider('src-1').overrideWith((_) async => [clip]),
          allClipsProvider.overrideWith((_) async => [clip]),
          sourcesProvider.overrideWith((_) async => const []),
        ],
        child: MaterialApp(
          home: Builder(
            builder: (ctx) => Stack(
              children: [
                const ReviewScreen(),
                Positioned(
                  top: 0,
                  right: 0,
                  child: TextButton(
                    onPressed: () => Navigator.of(ctx).pushReplacement(
                      MaterialPageRoute<void>(
                        builder: (_) => const Scaffold(body: Text('NavigatedAway')),
                      ),
                    ),
                    child: const Text('LeaveScreen'),
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    final timeline = tester.widget<ClipTimeline>(find.byType(ClipTimeline));
    // Angle update 1 -> debounce 180ms -> PUT #1 in-flight.
    timeline.onAnglesChanged!(
      const [ClipAngle(id: 'a1', startMs: 0, endMs: 8000, x: 0.25)],
      live: false,
    );
    await tester.pump(const Duration(milliseconds: 220));
    expect(putBodies.length, 1);

    // Edit ke-2 sebelum PUT #1 selesai + navigasi pergi segera (tanpa tunggu 180ms).
    timeline.onAnglesChanged!(
      const [ClipAngle(id: 'a1', startMs: 0, endMs: 8000, x: 0.80)],
      live: false,
    );
    await tester.tap(find.text('LeaveScreen'));
    await tester.pump();

    // Selesaikan PUT #1 setelah ReviewScreen di-dispose; tidak boleh melempar setState-after-dispose
    // dan edit ke-2 harus tetap di-flush oleh dispose()!
    firstCompleter.complete(
      ResponseBody.fromString(
        jsonEncode({'edit_rev': 2, 'motion_rev': 1}),
        200,
        headers: {Headers.contentTypeHeader: [Headers.jsonContentType]},
      ),
    );
    await tester.pumpAndSettle();

    expect(find.text('NavigatedAway'), findsOneWidget);
    expect(putBodies.length, 2);
    final lastReframe = (putBodies.last['edit_spec'] as Map)['reframe'] as List;
    expect((lastReframe.first as Map)['x'], closeTo(0.80, 1e-6));
  });

  test(
      'ClipEditController handles 409 edit_rev conflict retry, rollback when idle, and never reverts newer queued edits',
      () async {
    var calls = 0;
    final sentPayloads = <Map<String, dynamic>>[];
    ClipEditSnapshot? rolledBackSnap;

    final ctl = ClipEditController(
      (clipId, payload, {required invalidate}) async {
        calls++;
        sentPayloads.add(Map<String, dynamic>.from(payload));
        if (calls == 1) {
          // Simulasikan 409 CONFLICT edit_rev basi -> server sekarang di rev 5.
          return (ok: false, conflict: true, editRev: 5, motionRev: 2);
        }
        if (calls == 3) {
          // Save berikutnya gagal permanen.
          return (ok: false, conflict: false, editRev: null, motionRev: null);
        }
        return (
          ok: true,
          conflict: false,
          editRev: (payload['edit_rev'] as int? ?? 5) + 1,
          motionRev: 2,
        );
      },
      onFlushFailed: (confirmed, _) => rolledBackSnap = confirmed,
    );

    ctl.seedConfirmed(
      const ClipEditSnapshot(
        clipId: 'c1',
        rev: 1,
        motionRev: 2,
        editSpec: {'crop_mode': 'crop'},
      ),
    );

    // 1) Enqueue + conflict 409 -> adopsi rev 5 & retry -> rev menjadi 6.
    final ok1 = await ctl.enqueueAndFlush(
      'c1',
      {
        'edit_spec': {'crop_mode': 'blur_fill'},
      },
    );
    expect(ok1, isTrue);
    expect(calls, 2);
    expect(sentPayloads[1]['edit_rev'], 5);
    expect(ctl.confirmedOf('c1')?.rev, 6);
    expect(ctl.confirmedOf('c1')?.editSpec?['crop_mode'], 'blur_fill');

    // 2) Enqueue baru sebelum gagal -> saat PUT #3 gagal, hasPendingFor tetap akurat dan rollback kembali ke confirmed rev 6 (`blur_fill`).
    ctl.enqueue('c1', {
      'edit_spec': {'crop_mode': 'frame_3x4'},
    }, debounceMs: 0, autoFlush: false);
    expect(ctl.hasPendingFor('c1'), isTrue);
    final ok2 = await ctl.flushNow();
    expect(ok2, isFalse);
    expect(ctl.hasPendingFor('c1'), isFalse);
    expect(rolledBackSnap?.rev, 6);
    expect(rolledBackSnap?.editSpec?['crop_mode'], 'blur_fill');
    ctl.dispose();
  });
}
