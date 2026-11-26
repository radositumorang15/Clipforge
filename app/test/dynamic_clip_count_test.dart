import 'package:clipforge_app/core/models/source.dart';
import 'package:clipforge_app/core/network/api_client.dart';
import 'package:clipforge_app/core/providers/clipforge_providers.dart';
import 'package:clipforge_app/core/providers/studio_session_provider.dart';
import 'package:clipforge_app/core/widgets/project_list_tile.dart';
import 'package:clipforge_app/features/library/screens/library_screen.dart';
import 'package:dio/dio.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

class _FakeDynamicClipDio extends DioMixin implements Dio {
  _FakeDynamicClipDio({required this.onPost});

  final Future<Response<dynamic>> Function(String path, dynamic data) onPost;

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
    if (path == '/jobs/active') {
      return Response<T>(
        requestOptions: RequestOptions(path: path),
        statusCode: 200,
        data: {'has_active': false} as T,
      );
    }
    if (path.startsWith('/jobs/')) {
      return Response<T>(
        requestOptions: RequestOptions(path: path),
        statusCode: 200,
        data: {
          'id': 'job-inc-1',
          'job_id': 'job-inc-1',
          'kind': 'analyze',
          'state': 'running',
          'stage': 'analyze',
          'progress': 0.35,
          'stage_label': 'Mencari +25 klip tambahan...',
          'source_id': 'src-1',
          'logs': const [],
        } as T,
      );
    }
    return Response<T>(
      requestOptions: RequestOptions(path: path),
      statusCode: 200,
      data: const [] as T,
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
    final res = await onPost(path, data);
    return Response<T>(
      requestOptions: RequestOptions(path: path),
      statusCode: res.statusCode ?? 200,
      data: res.data as T,
    );
  }
}

void main() {
  group('Dynamic Clip Count & Incremental Generation', () {
    test('Source.fromJson parses generated_count, target_clip_count, and latest_batch', () {
      final src = Source.fromJson({
        'id': 'src-1',
        'path': 'D:/videos/podcast.mp4',
        'status': 'ready',
        'duration_s': 1800.0,
        'generated_count': 25,
        'target_clip_count': 25,
        'latest_batch': {
          'id': 'b1',
          'status': 'partial',
          'reason': 'Sisa durasi hanya cukup 18 klip.',
        },
        'created_at': '2026-11-26T00:00:00Z',
      });

      expect(src.generatedCount, 25);
      expect(src.targetClipCount, 25);
      expect(src.latestBatch?['status'], 'partial');
      expect(src.latestBatch?['reason'], contains('18 klip'));
    });

    testWidgets('ProjectListTile 3-dot menu exposes Ubah jumlah klip option', (tester) async {
      var tapped = false;
      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: ProjectListTile(
              title: 'podcast.mp4',
              dateText: '26/11/2026',
              fileSizeText: '1800s · 25 klip · READY',
              onAdjustClipCount: () => tapped = true,
            ),
          ),
        ),
      );

      await tester.tap(find.byType(PopupMenuButton<String>));
      await tester.pumpAndSettle();

      expect(find.text('Ubah jumlah klip'), findsOneWidget);
      await tester.tap(find.text('Ubah jumlah klip'));
      await tester.pumpAndSettle();
      expect(tapped, isTrue);
    });

    testWidgets('LibraryScreen dialog adjusts target 25 -> 50 and triggers incremental job', (tester) async {
      tester.view.physicalSize = const Size(1280, 900);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.reset);

      String? postedPath;
      Map<String, dynamic>? postedBody;

      final fakeDio = _FakeDynamicClipDio(
        onPost: (path, data) async {
          postedPath = path;
          postedBody = Map<String, dynamic>.from(data as Map);
          return Response(
            requestOptions: RequestOptions(path: path),
            statusCode: 202,
            data: {
              'source_id': 'src-1',
              'job_id': 'job-inc-1',
              'batch_id': 'batch-2',
              'status': 'queued',
              'existing_count': 25,
              'target_count': 50,
              'requested_delta': 25,
            },
          );
        },
      );

      final src = Source(
        id: 'src-1',
        filePath: 'D:/videos/podcast.mp4',
        fileName: 'podcast.mp4',
        status: SourceStatus.ready,
        durationSec: 1800,
        generatedCount: 25,
        targetClipCount: 25,
        createdAt: DateTime(2026, 11, 26),
      );

      late ProviderContainer container;
      await tester.pumpWidget(
        ProviderScope(
          overrides: [
            dioProvider.overrideWithValue(fakeDio),
            sourcesProvider.overrideWith((ref) async => [src]),
            allClipsProvider.overrideWith((ref) async => const []),
          ],
          child: Consumer(
            builder: (context, ref, _) {
              container = ProviderScope.containerOf(context);
              return const MaterialApp(home: LibraryScreen());
            },
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('podcast.mp4'), findsOneWidget);
      expect(find.textContaining('25 klip'), findsOneWidget);

      await tester.tap(find.byType(PopupMenuButton<String>));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Ubah jumlah klip'));
      await tester.pumpAndSettle();

      expect(find.text('Ubah Jumlah Klip'), findsOneWidget);
      expect(find.text('25 klip'), findsWidgets);

      // Pilih target lebih rendah dulu -> pastikan peringatan tidak hapus otomatis muncul
      await tester.tap(find.widgetWithText(ChoiceChip, '10'));
      await tester.pump();
      expect(find.text('15 klip'), findsOneWidget); // Kelebihan dari target
      expect(find.textContaining('TIDAK dihapus otomatis'), findsOneWidget);

      // Naikkan target menjadi 50
      await tester.tap(find.widgetWithText(ChoiceChip, '50'));
      await tester.pump();
      expect(find.text('+25 klip'), findsOneWidget);
      expect(find.text('Tambah +25 Klip'), findsOneWidget);

      await tester.tap(find.text('Tambah +25 Klip'));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));

      expect(postedPath, '/sources/src-1/generate-clips');
      expect(postedBody, {'target_count': 50, 'mode': 'append'});

      final session = container.read(studioSessionProvider);
      expect(session.isProcessing, isTrue);
      expect(session.activeJobId, 'job-inc-1');
      expect(session.sourceId, 'src-1');

      container.read(studioSessionProvider.notifier).stopWatching();
      await tester.pump(const Duration(seconds: 2));
      await tester.pumpWidget(const SizedBox.shrink());
      await tester.pump();
    });
  });
}
