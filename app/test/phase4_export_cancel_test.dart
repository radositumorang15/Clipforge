import 'dart:async';

import 'package:clipforge_app/core/models/clip.dart';
import 'package:clipforge_app/core/network/api_client.dart';
import 'package:clipforge_app/features/editor/widgets/export_dialog.dart';
import 'package:dio/dio.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

class _HangingExportDio extends DioMixin implements Dio {
  bool cancelCalled = false;
  final Completer<void> _renderGate = Completer<void>();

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
      data: {'stage': 'render', 'percent': 35.0, 'done': false} as T,
    );
  }

  @override
  Future<Response<T>> post<T>(
    String path, {
    Object? data,
    Map<String, dynamic>? queryParameters,
    Options? options,
    CancelToken? cancelToken,
    ProgressCallback? onSendProgress,
    ProgressCallback? onReceiveProgress,
  }) async {
    if (path.endsWith('/render/cancel')) {
      cancelCalled = true;
      if (!_renderGate.isCompleted) _renderGate.complete();
      return Response<T>(
        requestOptions: RequestOptions(path: path),
        statusCode: 200,
        data: {'status': 'cancelled'} as T,
      );
    }
    await _renderGate.future;
    throw DioException(
      requestOptions: RequestOptions(path: path),
      response: Response(
        requestOptions: RequestOptions(path: path),
        statusCode: 409,
      ),
    );
  }
}

void main() {
  testWidgets('ExportProgressDialog exposes Batalkan button and settles cleanly on cancel', (tester) async {
    final dio = _HangingExportDio();
    final clip = Clip(
      id: 'c1',
      sourceId: 's1',
      startMs: 0,
      endMs: 10000,
      durationMs: 10000,
      status: ClipStatus.candidate,
      createdAt: DateTime(2026, 11, 1),
    );

    await tester.pumpWidget(
      ProviderScope(
        overrides: [dioProvider.overrideWithValue(dio)],
        child: MaterialApp(
          home: Builder(
            builder: (ctx) => Scaffold(
              body: ElevatedButton(
                onPressed: () => runExportJobs(
                  ctx,
                  clip: clip,
                  variants: {ExportVariant.plain},
                ),
                child: const Text('Start'),
              ),
            ),
          ),
        ),
      ),
    );

    await tester.tap(find.text('Start'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 50));

    expect(find.text('Batalkan'), findsOneWidget);
    await tester.tap(find.text('Batalkan'));
    await tester.pumpAndSettle();

    expect(dio.cancelCalled, isTrue);
    expect(find.text('Export dibatalkan'), findsOneWidget);
    expect(find.text('Dibatalkan'), findsOneWidget);
  });
}

