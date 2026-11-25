import 'package:clipforge_app/core/motion/clip_edit_controller.dart';
import 'package:clipforge_app/core/network/api_client.dart';
import 'package:clipforge_app/core/widgets/floating_progress_chip.dart';
import 'package:clipforge_app/core/widgets/motion_generation_progress.dart';
import 'package:dio/dio.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

class _FakeProgressDio extends DioMixin implements Dio {
  _FakeProgressDio(this.responder);
  final Map<String, dynamic> Function() responder;

  @override
  BaseOptions get options => BaseOptions(baseUrl: 'http://127.0.0.1:3000/api/v1');

  @override
  Future<Response<T>> get<T>(
    String path, {
    Object? data,
    Map<String, dynamic>? queryParameters,
    Options? options,
    CancelToken? cancelToken,
    ProgressCallback? onReceiveProgress,
  }) async {
    return Response<T>(
      requestOptions: RequestOptions(path: path),
      statusCode: 200,
      data: responder() as T,
    );
  }
}

void main() {
  group('Phase 1 Task Progress Transparency', () {
    testWidgets(
      'MotionGenerationProgress shows elapsed seconds without fake % during unmeasured AI stage',
      (tester) async {
        final fakeDio = _FakeProgressDio(() => {
              'clip_id': 'c1',
              'stage': 'director',
              'percent': 10.0,
              'detail': 'Menunggu AI Director…',
              'done': false,
            });

        await tester.pumpWidget(
          ProviderScope(
            overrides: [
              dioProvider.overrideWithValue(fakeDio),
            ],
            child: const MaterialApp(
              home: Scaffold(
                body: MotionGenerationProgress(clipId: 'c1'),
              ),
            ),
          ),
        );
        await tester.pump(const Duration(milliseconds: 50));

        // Indeterminate bar (value == null), tidak boleh memalsukan persentase naik sendiri.
        final indicator = tester.widget<LinearProgressIndicator>(
          find.byType(LinearProgressIndicator),
        );
        expect(indicator.value, isNull);
        expect(find.textContaining('%'), findsNothing);

        // Unmount bersih sebelum timer dispose.
        await tester.pumpWidget(const SizedBox.shrink());
      },
    );

    testWidgets(
      'MotionGenerationProgress displays real percentage during FFmpeg render stage',
      (tester) async {
        final fakeDio = _FakeProgressDio(() => {
              'clip_id': 'c1',
              'stage': 'render',
              'percent': 72.0,
              'detail': 'Render FFmpeg 79% (total 72%)',
              'done': false,
            });

        await tester.pumpWidget(
          ProviderScope(
            overrides: [
              dioProvider.overrideWithValue(fakeDio),
            ],
            child: const MaterialApp(
              home: Scaffold(
                body: MotionGenerationProgress(clipId: 'c1'),
              ),
            ),
          ),
        );
        await tester.pump(const Duration(milliseconds: 50));
        await tester.pump(const Duration(milliseconds: 350));

        expect(find.text('72%'), findsOneWidget);
        final indicator = tester.widget<LinearProgressIndicator>(
          find.byType(LinearProgressIndicator),
        );
        expect(indicator.value, isNotNull);

        await tester.pumpWidget(const SizedBox.shrink());
      },
    );

    testWidgets(
      'FloatingProgressChip supports indeterminate active state without fake %',
      (tester) async {
        await tester.pumpWidget(
          const MaterialApp(
            home: Scaffold(
              body: Stack(
                children: [
                  FloatingProgressChip(
                    visible: true,
                    title: 'Auto-Bake Preview',
                    detail: 'Menyiapkan FFmpeg — edit Live tetap jalan…',
                    percent: null,
                    phase: FloatingProgressPhase.running,
                  ),
                ],
              ),
            ),
          ),
        );

        expect(find.text('Auto-Bake Preview'), findsOneWidget);
        expect(find.text('…'), findsOneWidget);
        final indicator = tester.widget<LinearProgressIndicator>(
          find.byType(LinearProgressIndicator),
        );
        expect(indicator.value, isNull);
      },
    );
  });

  group('Phase 1 Review Save Serialization', () {
    test('ClipEditController recovers from 409 edit_rev conflict & preserves latest angle patch', () async {
      var attempt = 0;
      Map<String, dynamic>? lastPayload;
      final ctl = ClipEditController((clipId, payload, {required invalidate}) async {
        attempt++;
        lastPayload = payload;
        if (attempt == 1) {
          return (ok: false, editRev: 5, motionRev: 2, conflict: true);
        }
        return (ok: true, editRev: 6, motionRev: 2, conflict: false);
      });
      ctl.seedConfirmed(const ClipEditSnapshot(clipId: 'c1', rev: 3, motionRev: 2));

      ctl.enqueue('c1', {
        'edit_spec': {'reframe': [{'id': 'a1', 'zoom': 1.2}]}
      }, invalidate: false, debounceMs: 10);
      ctl.enqueue('c1', {
        'edit_spec': {'reframe': [{'id': 'a1', 'zoom': 1.5}]}
      }, invalidate: false, debounceMs: 10);

      final ok = await ctl.flushNow();
      expect(ok, isTrue);
      expect(attempt, 2);
      expect(ctl.revOf('c1'), 6);
      expect((lastPayload?['edit_spec'] as Map)['reframe'][0]['zoom'], 1.5);
      ctl.dispose();
    });
  });
}

