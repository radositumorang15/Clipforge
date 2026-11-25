import 'dart:async';

import 'package:clipforge_app/core/editor/clip_playback_controller.dart';
import 'package:clipforge_app/core/editor/trim_math.dart';
import 'package:clipforge_app/core/widgets/motion_preview_player.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:video_player/video_player.dart';
// ignore: depend_on_referenced_packages
import 'package:video_player_platform_interface/video_player_platform_interface.dart';

class _RecordingVideoPlatform extends VideoPlayerPlatform {
  final List<String> events = [];
  final Map<int, Completer<void>> initCompleters = {};
  final Set<int> manualCompleteIds;
  int _nextId = 1;

  _RecordingVideoPlatform({this.manualCompleteIds = const {}});

  @override
  Future<void> init() async {}

  @override
  Future<int?> create(DataSource dataSource) async {
    final id = _nextId++;
    events.add('create:$id:${dataSource.uri}');
    final c = Completer<void>();
    initCompleters[id] = c;
    if (!manualCompleteIds.contains(id)) {
      c.complete();
    }
    return id;
  }

  @override
  Future<void> dispose(int textureId) async {
    events.add('dispose:$textureId');
  }

  @override
  Future<void> setLooping(int textureId, bool looping) async {}

  @override
  Future<void> play(int textureId) async {}

  @override
  Future<void> pause(int textureId) async {
    events.add('pause:$textureId');
  }

  @override
  Future<void> setVolume(int textureId, double volume) async {}

  @override
  Future<void> seekTo(int textureId, Duration position) async {
    events.add('seek:$textureId:${position.inMilliseconds}');
  }

  @override
  Future<void> setPlaybackSpeed(int textureId, double speed) async {}

  @override
  Future<Duration> getPosition(int textureId) async => Duration.zero;

  @override
  Widget buildView(int textureId) => const SizedBox.shrink();

  @override
  Stream<VideoEvent> videoEventsFor(int textureId) {
    final ctrl = StreamController<VideoEvent>.broadcast();
    final c = initCompleters[textureId];
    if (c != null) {
      c.future.then((_) {
        if (!ctrl.isClosed) {
          ctrl.add(
            VideoEvent(
              eventType: VideoEventType.initialized,
              duration: const Duration(seconds: 30),
              size: const Size(720, 1280),
            ),
          );
        }
      });
    }
    return ctrl.stream;
  }
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  group('Phase 2 Video Controller Lifecycle & Latest-Request-Wins', () {
    test('ClipPlaybackController discards slower stale initialization and disposes it safely', () async {
      final originalPlatform = VideoPlayerPlatform.instance;
      final fakePlatform = _RecordingVideoPlatform(manualCompleteIds: const {1});
      VideoPlayerPlatform.instance = fakePlatform;
      addTearDown(() => VideoPlayerPlatform.instance = originalPlatform);

      final ctl = ClipPlaybackController();
      ctl.setRange(const ClipRange(1000, 10000));

      final f1 = ctl.loadSource(
        'source_a',
        () => VideoPlayerController.networkUrl(Uri.parse('http://127.0.0.1:3000/a.mp4')),
      );
      await Future<void>.delayed(const Duration(milliseconds: 20));

      final f2 = ctl.loadSource(
        'source_b',
        () => VideoPlayerController.networkUrl(Uri.parse('http://127.0.0.1:3000/b.mp4')),
      );
      await f2;

      expect(ctl.isReady, isTrue);
      expect(ctl.video?.dataSource, contains('b.mp4'));

      fakePlatform.initCompleters[1]!.complete();
      await f1;

      expect(ctl.video?.dataSource, contains('b.mp4'));
      expect(fakePlatform.events, contains('dispose:1'));

      ctl.dispose();
      await Future<void>.delayed(const Duration(milliseconds: 20));
      expect(fakePlatform.events, contains('dispose:2'));
    });

    testWidgets(
      'MotionPreviewPlayer awaits previous controller dispose before loading new URL',
      (tester) async {
        final originalPlatform = VideoPlayerPlatform.instance;
        final fakePlatform = _RecordingVideoPlatform();
        VideoPlayerPlatform.instance = fakePlatform;
        addTearDown(() => VideoPlayerPlatform.instance = originalPlatform);

        final urlNotifier = ValueNotifier<String>(
          'http://127.0.0.1:3000/media/previews/clip1.mp4?v=1',
        );
        addTearDown(urlNotifier.dispose);

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: ValueListenableBuilder<String>(
                valueListenable: urlNotifier,
                builder: (_, u, _) => MotionPreviewPlayer(url: u),
              ),
            ),
          ),
        );
        await tester.pump();
        await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
        await tester.pump();

        urlNotifier.value = 'http://127.0.0.1:3000/media/previews/clip1.mp4?v=2';
        await tester.pump();
        await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
        await tester.pump();

        final dispose1Idx = fakePlatform.events.indexOf('dispose:1');
        final create2Idx =
            fakePlatform.events.indexWhere((e) => e.startsWith('create:2:'));
        expect(dispose1Idx, greaterThan(-1), reason: 'events=${fakePlatform.events}');
        expect(create2Idx, greaterThan(dispose1Idx), reason: 'events=${fakePlatform.events}');

        await tester.pumpWidget(const SizedBox.shrink());
        await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
        expect(fakePlatform.events, contains('dispose:2'));
      },
    );

    testWidgets(
      'MotionPreviewPlayer discards slow stale init on rapid URL replacement without overwriting latest URL',
      (tester) async {
        final originalPlatform = VideoPlayerPlatform.instance;
        final fakePlatform = _RecordingVideoPlatform(manualCompleteIds: const {1});
        VideoPlayerPlatform.instance = fakePlatform;
        addTearDown(() => VideoPlayerPlatform.instance = originalPlatform);

        final urlNotifier = ValueNotifier<String>(
          'http://127.0.0.1:3000/media/previews/clip1.mp4?v=1',
        );
        addTearDown(urlNotifier.dispose);

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: ValueListenableBuilder<String>(
                valueListenable: urlNotifier,
                builder: (_, u, _) => MotionPreviewPlayer(url: u),
              ),
            ),
          ),
        );
        await tester.pump();

        // Update ke URL baru sebelum URL #1 selesai initialize.
        urlNotifier.value = 'http://127.0.0.1:3000/media/previews/clip1.mp4?v=2';
        await tester.pump();
        await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
        await tester.pump();

        // Selesaikan init #1 belakangan -> #1 harus di-dispose dan #2 tetap aktif.
        fakePlatform.initCompleters[1]!.complete();
        await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
        await tester.pump();

        expect(fakePlatform.events, contains('dispose:1'));
        expect(
          fakePlatform.events.any((e) => e.startsWith('create:2:') && e.contains('v=2')),
          isTrue,
        );

        await tester.pumpWidget(const SizedBox.shrink());
        await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
        expect(fakePlatform.events, contains('dispose:2'));
      },
    );
  });
}
