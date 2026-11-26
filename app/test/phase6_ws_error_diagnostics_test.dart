import 'package:clipforge_app/core/providers/clipforge_providers.dart';
import 'package:clipforge_app/core/widgets/floating_progress_chip.dart';
import 'package:clipforge_app/core/widgets/task_error_dialog.dart';
import 'package:clipforge_app/features/settings/screens/settings_screen.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  group('ActiveBakeTask monotonic event_sequence guard (§14.10)', () {
    test('rejects stale lower sequence events and accepts newer sequences', () {
      final container = ProviderContainer();
      addTearDown(container.dispose);

      final notifier = container.read(activeBakeTaskProvider.notifier);
      notifier.start(
        taskKey: 'clip-1',
        clipId: 'clip-1',
        title: 'Bake Preview',
        detail: 'Preparing',
      );

      final applied5 = notifier.applyProgressPayload(
        'clip-1',
        {'stage': 'render', 'percent': 45.0, 'detail': 'Encoding frames'},
        eventSequence: 5,
      );
      expect(applied5, isTrue);
      expect(container.read(activeBakeTaskProvider)?.percent, 45.0);
      expect(container.read(activeBakeTaskProvider)?.eventSequence, 5);

      // Out-of-order / stale WS or HTTP response must be ignored.
      final appliedStale3 = notifier.applyProgressPayload(
        'clip-1',
        {'stage': 'render', 'percent': 12.0, 'detail': 'Old poll'},
        eventSequence: 3,
      );
      expect(appliedStale3, isFalse);
      expect(container.read(activeBakeTaskProvider)?.percent, 45.0);
      expect(container.read(activeBakeTaskProvider)?.detail, 'Encoding frames');

      final applied8 = notifier.applyProgressPayload(
        'clip-1',
        {
          'stage': 'done',
          'percent': 100.0,
          'done': true,
          'detail': 'Ready',
        },
        eventSequence: 8,
      );
      expect(applied8, isTrue);
      expect(container.read(activeBakeTaskProvider)?.done, isTrue);
      expect(container.read(activeBakeTaskProvider)?.percent, 100.0);
      expect(container.read(activeBakeTaskProvider)?.eventSequence, 8);
    });

    test('parses eta_s, stalled, and waiting_for_resource metadata', () {
      final container = ProviderContainer();
      addTearDown(container.dispose);

      final notifier = container.read(activeBakeTaskProvider.notifier);
      notifier.start(
        taskKey: 'clip-2',
        clipId: 'clip-2',
        title: 'Bake Preview',
      );
      notifier.applyProgressPayload(
        'clip-2',
        {
          'stage': 'waiting',
          'phase': 'stalled',
          'percent': 40.0,
          'eta_s': 18,
          'stalled': true,
          'queue_position': 2,
          'wait_reason': 'Menunggu slot encoder FFmpeg',
        },
        eventSequence: 10,
      );
      final task = container.read(activeBakeTaskProvider);
      expect(task?.etaSeconds, 18);
      expect(task?.stalled, isTrue);
      expect(task?.queuePosition, 2);
      expect(task?.waitReason, 'Menunggu slot encoder FFmpeg');
    });
  });

  testWidgets(
    'FloatingProgressChip displays queue/wait reason and triggers onCancel (§14.11)',
    (tester) async {
      var cancelled = false;

      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: Stack(
              children: [
                FloatingProgressChip(
                  visible: true,
                  title: 'Auto-Bake Preview',
                  detail: 'Encoding matte...',
                  percent: 38,
                  queuePosition: 2,
                  waitReason: 'person-matte',
                  onCancel: () => cancelled = true,
                ),
              ],
            ),
          ),
        ),
      );

      expect(find.text('Auto-Bake Preview'), findsOneWidget);
      expect(find.textContaining('Antre #2 · person-matte'), findsOneWidget);

      await tester.tap(find.byKey(const Key('floating_chip_cancel_btn')));
      await tester.pump();
      expect(cancelled, isTrue);
    },
  );

  testWidgets(
    'showTaskFailureDialog renders all 7 failure parts and actions (§13.7)',
    (tester) async {
      var retried = false;
      var cpuFallback = false;
      final report = TaskFailureReport.fromError(
        whatFailed: 'Gagal export Motion',
        clipLabel: 'Clip Intro #1',
        stage: 'encode',
        rawError: 'h264_nvenc out of VRAM',
        previousPreviewSafe: true,
      );

      await tester.pumpWidget(
        MaterialApp(
          home: Builder(
            builder: (context) => Scaffold(
              body: ElevatedButton(
                onPressed: () => showTaskFailureDialog(
                  context,
                  report: report,
                  onRetry: () => retried = true,
                  onUseCpuFallback: () => cpuFallback = true,
                ),
                child: const Text('Open Error'),
              ),
            ),
          ),
        ),
      );

      await tester.tap(find.text('Open Error'));
      await tester.pumpAndSettle();

      expect(find.text('Gagal export Motion'), findsOneWidget);
      expect(find.textContaining('Clip Intro #1'), findsOneWidget);
      expect(find.textContaining('encode'), findsOneWidget);
      expect(find.textContaining('VRAM'), findsOneWidget);
      expect(
        find.textContaining('preview valid sebelumnya tetap tersimpan aman'),
        findsOneWidget,
      );
      expect(find.text('Detail Teknis'), findsOneWidget);
      expect(find.text('Gunakan Mode CPU (Low)'), findsOneWidget);
      expect(find.text('Coba Lagi'), findsOneWidget);

      await tester.tap(find.text('Detail Teknis'));
      await tester.pump();
      expect(find.textContaining('h264_nvenc out of VRAM'), findsOneWidget);

      await tester.tap(find.text('Coba Lagi'));
      await tester.pumpAndSettle();
      expect(retried, isTrue);
      expect(cpuFallback, isFalse);
    },
  );

  testWidgets(
    'SettingsScreen shows resource pressure telemetry and diagnostics trigger (§24.5)',
    (tester) async {
      await tester.pumpWidget(
        ProviderScope(
          overrides: [
            backendSettingsProvider.overrideWith((_) async => {}),
            systemHealthProvider.overrideWith(
              (_) async => {
                'status': 'healthy',
                'version': '0.1.0',
                'hardware': {
                  'profile': 'balanced',
                  'effective_profile': 'low',
                  'override': 'auto',
                  'cpu_threads': 8,
                  'ram_mb': 16384,
                  'vram_mb': 4096,
                  'gpu_name': 'NVIDIA GeForce GTX 1650 Ti',
                  'max_concurrent_ffmpeg': 2,
                  'nvenc': 'available',
                  'qsv': 'unavailable',
                  'amf': 'unavailable',
                },
                'resource_pressure': {
                  'pressure': 'high',
                  'ram_total_mb': 16384,
                  'ram_available_mb': 1420,
                  'ram_used_pct': 91,
                  'disk_free_mb': 20480,
                  'active_interactive_jobs': 1,
                },
                'storage': {
                  'previews_bytes': 10485760,
                  'mattes_bytes': 5242880,
                },
              },
            ),
          ],
          child: const MaterialApp(home: SettingsScreen()),
        ),
      );
      await tester.pumpAndSettle();

      await tester.scrollUntilVisible(
        find.text('Diagnostik Sistem & Paket Dukungan'),
        300,
        scrollable: find.byType(Scrollable).first,
      );

      expect(find.text('Tekanan Resource: HIGH'), findsOneWidget);
      expect(find.textContaining('RAM bebas: 1420 MB'), findsOneWidget);
      expect(find.text('Diagnostik Sistem & Paket Dukungan'), findsOneWidget);
    },
  );
}

