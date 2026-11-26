import 'package:clipforge_app/core/models/clip.dart';
import 'package:clipforge_app/core/network/api_client.dart';
import 'package:clipforge_app/core/providers/clipforge_providers.dart';
import 'package:clipforge_app/core/widgets/task_error_dialog.dart';
import 'package:clipforge_app/features/review/screens/review_screen.dart';
import 'package:clipforge_app/features/studio/screens/studio_screen.dart';
import 'package:dio/dio.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

class _FailureAdapter implements HttpClientAdapter {
  _FailureAdapter({this.onPost});

  final Future<ResponseBody> Function(RequestOptions options)? onPost;

  @override
  Future<ResponseBody> fetch(
    RequestOptions options,
    Stream<List<int>>? requestStream,
    Future<void>? cancelFuture,
  ) async {
    final p = options.uri.path;
    if (options.method == 'POST' && onPost != null) {
      return onPost!(options);
    }
    if (p.endsWith('/styles')) {
      return ResponseBody.fromString(
        '{"styles":[{"id":"explainer","name":"Explainer","source":"builtin","description":"Clean explainer"}],"default_id":"explainer"}',
        200,
        headers: {Headers.contentTypeHeader: [Headers.jsonContentType]},
      );
    }
    if (p.endsWith('/jobs/active')) {
      return ResponseBody.fromString(
        '{"active":null}',
        200,
        headers: {Headers.contentTypeHeader: [Headers.jsonContentType]},
      );
    }
    if (p.endsWith('/transcript') || p.endsWith('/captions')) {
      return ResponseBody.fromString(
        '{"words":[],"captions":[]}',
        200,
        headers: {Headers.contentTypeHeader: [Headers.jsonContentType]},
      );
    }
    if (p.endsWith('/motion/progress')) {
      return ResponseBody.fromString(
        '{"stage":"idle","percent":0,"done":false}',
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

Dio _makeFailureDio(_FailureAdapter adapter) {
  final base = Dio(BaseOptions(baseUrl: 'http://127.0.0.1:3000/api/v1'));
  base.httpClientAdapter = adapter;
  final providerContainer = ProviderContainer();
  final templateDio = providerContainer.read(dioProvider);
  for (final ic in templateDio.interceptors) {
    base.interceptors.add(ic);
  }
  providerContainer.dispose();
  return base;
}

void main() {
  testWidgets(
      'TaskFailureReport.fromException maps correlation ID, stage, reason, and safe note consistently',
      (tester) async {
    const err = ApiException(
      statusCode: 500,
      code: 'INTERNAL_ERROR',
      requestId: 'cf_req_777',
      message: 'h264_nvenc session overflow on GTX 1650 Ti',
    );
    final report = TaskFailureReport.fromException(
      whatFailed: 'Generate AI Motion Gagal',
      clipLabel: 'Klip Test 1',
      stage: 'AI Motion Director',
      error: err,
    );

    expect(report.correlationId, 'cf_req_777');
    expect(report.reason, contains('VRAM'));
    expect(report.technicalDetails, contains('cf_req_777'));

    await tester.pumpWidget(
      MaterialApp(
        home: Builder(
          builder: (ctx) => Scaffold(
            body: ElevatedButton(
              onPressed: () => showTaskFailureDialog(ctx, report: report),
              child: const Text('ShowErr'),
            ),
          ),
        ),
      ),
    );
    await tester.tap(find.text('ShowErr'));
    await tester.pumpAndSettle();

    expect(find.text('Generate AI Motion Gagal'), findsOneWidget);
    expect(find.textContaining('cf_req_777'), findsWidgets);
    expect(find.textContaining('Salin Detail'), findsOneWidget);
  });

  testWidgets('StudioScreen displays TaskFailureReport dialog when ingest fails',
      (tester) async {
    tester.view.physicalSize = const Size(1440, 960);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.resetPhysicalSize);

    final dio = _makeFailureDio(
      _FailureAdapter(
        onPost: (opts) async {
          if (opts.uri.path.endsWith('/sources')) {
            return ResponseBody.fromString(
              '{"error":{"code":"INTERNAL_ERROR","message":"disk full / ENOSPC saat ingest"}}',
              500,
              headers: {Headers.contentTypeHeader: [Headers.jsonContentType]},
            );
          }
          return ResponseBody.fromString('{}', 200);
        },
      ),
    );

    await tester.pumpWidget(
      ProviderScope(
        overrides: [apiClientProvider.overrideWithValue(ApiClient(dio))],
        child: const MaterialApp(home: StudioScreen()),
      ),
    );
    await tester.pumpAndSettle();

    final startBtn = find.text('Start Export & Render →');
    await tester.scrollUntilVisible(
      startBtn,
      300,
      scrollable: find.byType(Scrollable).first,
    );
    expect(startBtn, findsOneWidget);
    await tester.tap(startBtn);
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 200));
    expect(find.text('Proses Pipeline Studio Gagal'), findsOneWidget);
    expect(find.textContaining('Ruang penyimpanan tidak cukup'), findsOneWidget);
    expect(find.textContaining('ID Korelasi: cf_'), findsWidgets);
  });

  testWidgets(
      'ReviewScreen displays TaskFailureReport dialog with correlation ID when AI Motion fails',
      (tester) async {
    tester.view.physicalSize = const Size(1680, 1800);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.resetPhysicalSize);

    final dio = _makeFailureDio(
      _FailureAdapter(
        onPost: (opts) async {
          if (opts.uri.path.contains('/motion/plan')) {
            return ResponseBody.fromString(
              '{"error":{"code":"INTERNAL_ERROR","message":"NVENC timeout saat preview motion"}}',
              500,
              headers: {Headers.contentTypeHeader: [Headers.jsonContentType]},
            );
          }
          return ResponseBody.fromString('{}', 200);
        },
      ),
    );

    final clip = Clip(
      id: 'clip-fail-1',
      sourceId: 'src-1',
      title: 'Klip Gagal Motion',
      startMs: 0,
      endMs: 12000,
      durationMs: 12000,
      compositeScore: 0.9,
      status: ClipStatus.candidate,
      createdAt: DateTime(2026, 11, 1),
    );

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

    final genBtn = find.text('Generate AI Motion');
    expect(genBtn, findsOneWidget);
    await tester.ensureVisible(genBtn);
    await tester.pumpAndSettle();
    await tester.tap(genBtn);
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 300));
    await tester.pump(const Duration(milliseconds: 300));

    expect(find.text('Generate AI Motion Gagal'), findsOneWidget);
    expect(find.textContaining('ID Korelasi: cf_'), findsWidgets);
    expect(find.text('Coba Lagi'), findsOneWidget);
  });
}
