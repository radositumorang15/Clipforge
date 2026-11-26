import 'dart:convert';

import 'package:clipforge_app/core/models/clip.dart';
import 'package:clipforge_app/core/network/api_client.dart';
import 'package:clipforge_app/core/providers/clipforge_providers.dart';
import 'package:clipforge_app/core/theme/cf_theme.dart';
import 'package:clipforge_app/core/widgets/clip_style_picker.dart';
import 'package:clipforge_app/core/widgets/floating_progress_chip.dart';
import 'package:clipforge_app/core/widgets/motion_generation_progress.dart';
import 'package:clipforge_app/features/analytics/screens/analytics_screen.dart';
import 'package:clipforge_app/features/editor/widgets/export_dialog.dart';
import 'package:clipforge_app/features/review/screens/review_screen.dart';
import 'package:clipforge_app/features/schedule/screens/schedule_screen.dart';
import 'package:clipforge_app/features/settings/screens/settings_screen.dart';
import 'package:dio/dio.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

class _MockAdapter implements HttpClientAdapter {
  _MockAdapter({this.onPost, this.progressResponses = const []});

  final Future<ResponseBody> Function(RequestOptions options)? onPost;
  final List<Map<String, dynamic>> progressResponses;
  int _idx = 0;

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
    if (p.endsWith('/motion/progress') || p.endsWith('/progress')) {
      final data = progressResponses.isEmpty
          ? <String, dynamic>{'stage': 'idle', 'percent': 0, 'done': false}
          : progressResponses[_idx < progressResponses.length ? _idx++ : progressResponses.length - 1];
      return ResponseBody.fromString(
        jsonEncode(data),
        200,
        headers: {Headers.contentTypeHeader: [Headers.jsonContentType]},
      );
    }
    if (p.endsWith('/styles')) {
      return ResponseBody.fromString(
        '{"styles":[{"id":"explainer","name":"Explainer","source":"builtin","description":"Clean"}],"default_id":"explainer"}',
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
    return ResponseBody.fromString(
      '{}',
      200,
      headers: {Headers.contentTypeHeader: [Headers.jsonContentType]},
    );
  }

  @override
  void close({bool force = false}) {}
}

Clip _sampleClip({
  String id = 'clip-ui-1',
  ClipStatus status = ClipStatus.candidate,
  String title = 'Test Clip',
}) {
  return Clip(
    id: id,
    sourceId: 'src-1',
    startMs: 5000,
    endMs: 35000,
    durationMs: 30000,
    status: status,
    createdAt: DateTime(2026, 11, 1),
    compositeScore: 0.85,
    title: title,
    hookHeadline: 'Hook',
  );
}

void main() {
  testWidgets(
    'ReviewScreen renders desktop viewport (1440x960) without transport bar overflow and surfaces approve failure cleanly',
    (tester) async {
      tester.view.physicalSize = const Size(1440, 960);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(() => tester.view.resetPhysicalSize());

      final adapter = _MockAdapter(
        onPost: (opts) async {
          if (opts.uri.path.endsWith('/approve')) {
            return ResponseBody.fromString(
              '{"error":"Database connection lost"}',
              500,
              headers: {Headers.contentTypeHeader: [Headers.jsonContentType]},
            );
          }
          return ResponseBody.fromString('{}', 200);
        },
      );
      final dio = Dio(BaseOptions(baseUrl: 'http://127.0.0.1:3000/api/v1'))
        ..httpClientAdapter = adapter;
      final api = ApiClient(dio);
      final clip = _sampleClip();

      await tester.pumpWidget(
        ProviderScope(
          overrides: [
            apiClientProvider.overrideWithValue(api),
            clipsProvider(null).overrideWith((_) async => [clip]),
            clipsProvider('src-1').overrideWith((_) async => [clip]),
            allClipsProvider.overrideWith((_) async => [clip]),
            sourcesProvider.overrideWith((_) async => []),
          ],
          child: MaterialApp(
            theme: buildCfTheme(),
            home: const ReviewScreen(),
          ),
        ),
      );
      await tester.pumpAndSettle();

      // Tidak ada exception overflow pada ukuran desktop 1440x960
      // (panel transport otomatis beralih ke ikon ber-tooltip di lebar 744 px).
      expect(tester.takeException(), isNull);
      expect(find.byTooltip('Approve'), findsOneWidget);

      await tester.tap(find.byTooltip('Approve'));
      await tester.pumpAndSettle();

      expect(find.textContaining('Gagal menyetujui klip'), findsOneWidget);
      expect(find.text('Urungkan'), findsNothing);
    },
  );

  testWidgets(
    'SettingsScreen reports real backend service status and never hardcodes Done for failing services',
    (tester) async {
      await tester.pumpWidget(
        ProviderScope(
          overrides: [
            backendSettingsProvider.overrideWith((_) async => {}),
            systemHealthProvider.overrideWith(
              (_) async => {
                'status': 'healthy',
                'version': '0.1.0',
                'services': {
                  'postgres': {'ok': false},
                  'ollama': {'ok': true},
                  'sidecar': {'ok': false},
                },
                'hardware': {
                  'profile': 'balanced',
                  'effective_profile': 'balanced',
                  'override': 'auto',
                },
                'storage': {'previews_bytes': 0, 'mattes_bytes': 0},
              },
            ),
          ],
          child: MaterialApp(theme: buildCfTheme(), home: const SettingsScreen()),
        ),
      );
      await tester.pumpAndSettle();

      await tester.scrollUntilVisible(
        find.text('Python ML Sidecar'),
        250,
        scrollable: find.byType(Scrollable).first,
      );

      expect(find.text('Database PostgreSQL tidak merespons'), findsOneWidget);
      expect(find.textContaining('Ollama engine', findRichText: false), findsNothing);
      expect(find.textContaining('aktif di http://127.0.0.1:11434'), findsOneWidget);
      expect(
        find.text('Python ML Sidecar tidak merespons di http://127.0.0.1:8000'),
        findsOneWidget,
      );
      expect(find.text('Gagal'), findsNWidgets(2));
    },
  );

  testWidgets(
    'FloatingProgressChip shows elapsed time, queue position, wait reason, ETA, and cancelling indicator',
    (tester) async {
      var cancelTapped = false;
      await tester.pumpWidget(
        MaterialApp(
          theme: buildCfTheme(),
          home: Scaffold(
            body: Stack(
              children: [
                FloatingProgressChip(
                  visible: true,
                  title: 'Bake Motion',
                  detail: 'Menunggu encoder',
                  percent: 42,
                  elapsedMs: 65000,
                  etaSeconds: 18,
                  queuePosition: 2,
                  waitReason: 'Slot FFmpeg penuh',
                  stalled: false,
                  onCancel: () => cancelTapped = true,
                  isCancelling: true,
                ),
              ],
            ),
          ),
        ),
      );

      expect(find.textContaining('1:05'), findsOneWidget);
      expect(find.textContaining('Antre #2'), findsOneWidget);
      expect(find.textContaining('Slot FFmpeg penuh'), findsOneWidget);
      expect(find.textContaining('ETA ~18s'), findsOneWidget);

      await tester.tap(find.byKey(const Key('floating_chip_cancel_btn')));
      expect(cancelTapped, isFalse);
    },
  );

  testWidgets(
    'MotionGenerationProgress shows waiting_for_resource queue info, ETA, stalled state, and finalizing step',
    (tester) async {
      final adapter = _MockAdapter(
        progressResponses: [
          {
            'task_id': 't-1',
            'event_sequence': 1,
            'stage': 'finalizing',
            'phase': 'stalled',
            'detail': 'Memvalidasi output MP4',
            'wait_reason': 'Menunggu respons FFmpeg',
            'queue_position': 3,
            'eta_s': 9,
            'stalled': true,
            'percent': 98,
            'done': false,
          },
        ],
      );
      final dio = Dio(BaseOptions(baseUrl: 'http://127.0.0.1:3000/api/v1'))
        ..httpClientAdapter = adapter;
      final api = ApiClient(dio);

      await tester.pumpWidget(
        ProviderScope(
          overrides: [apiClientProvider.overrideWithValue(api)],
          child: MaterialApp(
            theme: buildCfTheme(),
            home: const Scaffold(
              body: MotionGenerationProgress(
                clipId: 'clip-prog-1',
                taskId: 't-1',
              ),
            ),
          ),
        ),
      );
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 50));

      expect(find.text('Proses lambat / menunggu respons'), findsOneWidget);
      expect(find.text('Menyelesaikan & memvalidasi hasil'), findsOneWidget);
      expect(find.textContaining('Menunggu respons FFmpeg'), findsOneWidget);
      expect(find.textContaining('ETA ~9s'), findsOneWidget);
    },
  );

  testWidgets(
    'AnalyticsScreen shows error banner with retry instead of silent zeros on provider failure',
    (tester) async {
      await tester.pumpWidget(
        ProviderScope(
          overrides: [
            analyticsProvider.overrideWith((_) => Future.error('Backend offline')),
            allClipsProvider.overrideWith((_) async => []),
            sourcesProvider.overrideWith((_) async => []),
          ],
          child: MaterialApp(theme: buildCfTheme(), home: const AnalyticsScreen()),
        ),
      );
      await tester.pumpAndSettle();

      expect(
        find.text('Gagal memuat sebagian data analytics dari backend.'),
        findsOneWidget,
      );
      expect(find.text('Coba lagi'), findsOneWidget);
    },
  );

  testWidgets(
    'ScheduleScreen includes uploaded clips in Selesai filter and offers retry button on error',
    (tester) async {
      final uploadedClip = _sampleClip(
        id: 'clip-up-1',
        status: ClipStatus.uploaded,
        title: 'Klip Sudah Terunggah',
      );
      await tester.pumpWidget(
        ProviderScope(
          overrides: [
            scheduledClipsProvider.overrideWith((_) async => [uploadedClip]),
          ],
          child: MaterialApp(theme: buildCfTheme(), home: const ScheduleScreen()),
        ),
      );
      await tester.pumpAndSettle();

      await tester.tap(find.text('Selesai').first);
      await tester.pumpAndSettle();
      expect(find.text('Klip Sudah Terunggah'), findsOneWidget);

      await tester.pumpWidget(
        ProviderScope(
          key: const ValueKey('schedule-error-scope'),
          overrides: [
            scheduledClipsProvider.overrideWith((_) => Future.error('Timeout')),
          ],
          child: MaterialApp(theme: buildCfTheme(), home: const ScheduleScreen()),
        ),
      );
      await tester.pumpAndSettle();
      expect(find.text('Coba lagi'), findsOneWidget);
    },
  );

  testWidgets(
    'showExportChoiceDialog and LearnStyleDialog scroll without vertical overflow on compact height (500x400)',
    (tester) async {
      tester.view.physicalSize = const Size(500, 400);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(() => tester.view.resetPhysicalSize());

      final clip = _sampleClip();
      await tester.pumpWidget(
        ProviderScope(
          child: MaterialApp(
            theme: buildCfTheme(),
            home: Builder(
              builder: (ctx) => Scaffold(
                body: Column(
                  children: [
                    ElevatedButton(
                      onPressed: () => showExportChoiceDialog(
                        ctx,
                        clip: clip,
                        preferred: ExportVariant.plain,
                        summary: const [
                          ('Resolusi', '1080p · 9:16'),
                          ('Format', 'AUTO_FRAME'),
                          ('Captions', 'Bold Yellow'),
                        ],
                      ),
                      child: const Text('OpenExport'),
                    ),
                    ElevatedButton(
                      onPressed: () => showDialog<void>(
                        context: ctx,
                        builder: (_) => const LearnStyleDialog(),
                      ),
                      child: const Text('OpenLearn'),
                    ),
                  ],
                ),
              ),
            ),
          ),
        ),
      );

      await tester.tap(find.text('OpenExport'));
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      await tester.tap(find.text('Batal'));
      await tester.pumpAndSettle();

      await tester.tap(find.text('OpenLearn'));
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
    },
  );
}
