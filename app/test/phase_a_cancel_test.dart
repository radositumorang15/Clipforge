import 'dart:async';

import 'package:clipforge_app/core/network/api_client.dart';
import 'package:clipforge_app/core/widgets/clip_style_picker.dart';
import 'package:clipforge_app/core/widgets/motion_generation_progress.dart';
import 'package:dio/dio.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

class _PhaseAFakeAdapter implements HttpClientAdapter {
  _PhaseAFakeAdapter({
    required this.onLearnPost,
    required this.progressResponses,
    required this.onCancel,
  });

  final Future<ResponseBody> Function(RequestOptions options) onLearnPost;
  final List<Map<String, dynamic>> progressResponses;
  final void Function(String path) onCancel;
  int _progressIdx = 0;

  @override
  Future<ResponseBody> fetch(
    RequestOptions options,
    Stream<List<int>>? requestStream,
    Future<void>? cancelFuture,
  ) async {
    final uriPath = options.uri.path;
    if (uriPath.endsWith('/motion/progress') || uriPath.endsWith('/progress')) {
      final idx =
          _progressIdx < progressResponses.length ? _progressIdx++ : progressResponses.length - 1;
      return ResponseBody.fromString(
        _encodeJson(progressResponses[idx]),
        200,
        headers: {Headers.contentTypeHeader: [Headers.jsonContentType]},
      );
    }
    if (uriPath.endsWith('/cancel')) {
      onCancel(uriPath);
      return ResponseBody.fromString(
        '{"status":"cancelled"}',
        200,
        headers: {Headers.contentTypeHeader: [Headers.jsonContentType]},
      );
    }
    if (uriPath.endsWith('/styles/learn')) {
      return onLearnPost(options);
    }
    return ResponseBody.fromString(
      '{}',
      200,
      headers: {Headers.contentTypeHeader: [Headers.jsonContentType]},
    );
  }

  String _encodeJson(Map<String, dynamic> map) {
    final buf = StringBuffer('{');
    var first = true;
    map.forEach((k, v) {
      if (!first) buf.write(',');
      first = false;
      buf.write('"$k":');
      if (v is String) {
        buf.write('"${v.replaceAll('"', '\\"')}"');
      } else {
        buf.write('$v');
      }
    });
    buf.write('}');
    return buf.toString();
  }

  @override
  void close({bool force = false}) {}
}

void main() {
  testWidgets(
      'MotionGenerationProgress shows Batalkan button, handles cancelled state, and ignores stale events',
      (tester) async {
    final dio = Dio(BaseOptions(baseUrl: 'http://127.0.0.1:3000/api/v1'));
    dio.httpClientAdapter = _PhaseAFakeAdapter(
      onLearnPost: (_) async => ResponseBody.fromString('{}', 200),
      onCancel: (_) {},
      progressResponses: [
        {
          'task_id': 'task-1',
          'stage': 'director',
          'percent': 25.0,
          'event_sequence': 10,
          'done': false,
        },
        {
          'task_id': 'task-1',
          'stage': 'cancelled',
          'percent': 25.0,
          'event_sequence': 12,
          'done': true,
        },
        // Stale lower-seq and post-cancel done event must be ignored.
        {
          'task_id': 'task-1',
          'stage': 'done',
          'percent': 100.0,
          'event_sequence': 11,
          'done': true,
        },
        {
          'task_id': 'task-1',
          'stage': 'done',
          'percent': 100.0,
          'event_sequence': 99,
          'done': true,
        },
      ],
    );

    var cancelledClicked = false;
    await tester.pumpWidget(
      ProviderScope(
        overrides: [apiClientProvider.overrideWithValue(ApiClient(dio))],
        child: MaterialApp(
          home: Scaffold(
            body: MotionGenerationProgress(
              clipId: 'clip-a',
              taskId: 'task-1',
              onCancel: () => cancelledClicked = true,
            ),
          ),
        ),
      ),
    );
    await tester.pump();
    expect(find.text('Batalkan'), findsOneWidget);
    await tester.tap(find.text('Batalkan'));
    expect(cancelledClicked, isTrue);

    await tester.pump(const Duration(milliseconds: 450));
    expect(find.text('Generate motion dibatalkan'), findsOneWidget);

    await tester.pump(const Duration(milliseconds: 900));
    // Must stay cancelled despite stale/late done events.
    expect(find.text('Generate motion dibatalkan'), findsOneWidget);
  });

  testWidgets(
      'LearnStyleDialog keeps Batalkan enabled while running, calls cancel endpoint, and does not return fake style',
      (tester) async {
    final dio = Dio(BaseOptions(baseUrl: 'http://127.0.0.1:3000/api/v1'));
    final cancelPaths = <String>[];
    final completer = Completer<ResponseBody>();
    dio.httpClientAdapter = _PhaseAFakeAdapter(
      onLearnPost: (_) => completer.future,
      onCancel: cancelPaths.add,
      progressResponses: [
        {
          'stage': 'extract_frames',
          'detail': 'Mengekstrak frame contoh…',
          'percent': 30.0,
          'event_sequence': 1,
          'done': false,
        },
      ],
    );

    Map<String, dynamic>? dialogResult = {'sentinel': true};
    await tester.pumpWidget(
      ProviderScope(
        overrides: [apiClientProvider.overrideWithValue(ApiClient(dio))],
        child: MaterialApp(
          home: Builder(
            builder: (ctx) => Scaffold(
              body: ElevatedButton(
                onPressed: () async {
                  dialogResult = await showDialog<Map<String, dynamic>>(
                    context: ctx,
                    barrierDismissible: false,
                    builder: (_) => const LearnStyleDialog(),
                  );
                },
                child: const Text('OpenLearn'),
              ),
            ),
          ),
        ),
      ),
    );

    await tester.tap(find.text('OpenLearn'));
    await tester.pumpAndSettle();

    await tester.enterText(
      find.byType(TextField).first,
      r'C:\videos\ref.mp4',
    );
    await tester.tap(find.text('Pelajari'));
    await tester.pump();

    // While running, Batalkan must be enabled!
    expect(find.text('Batalkan'), findsOneWidget);
    await tester.tap(find.text('Batalkan'));
    await tester.pump(const Duration(milliseconds: 50));

    // Complete request after cancel with 409 CANCELLED.
    if (!completer.isCompleted) {
      completer.complete(
        ResponseBody.fromString(
          '{"error":{"code":"CANCELLED","message":"Dibatalkan"}}',
          409,
          headers: {Headers.contentTypeHeader: [Headers.jsonContentType]},
        ),
      );
    }
    await tester.pump(const Duration(milliseconds: 50));

    expect(
      cancelPaths.any((p) => p.contains('/styles/learn/') && p.endsWith('/cancel')),
      isTrue,
    );
    expect(find.textContaining('dibatalkan'), findsWidgets);
    expect(find.text('Tutup'), findsOneWidget);
    await tester.tap(find.text('Tutup'));
    await tester.pumpAndSettle();
    expect(dialogResult, isNull);
  });

  test('ApiException.isCancelled handles 409 CANCELLED and Dio CancelToken', () {
    final cancelled = DioException(
      requestOptions: RequestOptions(path: '/x'),
      type: DioExceptionType.cancel,
    );
    final apiErr = ApiException(
      statusCode: 409,
      code: 'CANCELLED',
      message: 'dibatalkan',
      originalError: cancelled,
    );
    expect(apiErr.isCancelled, isTrue);
  });
}
