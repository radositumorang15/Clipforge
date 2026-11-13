import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:clipforge_app/core/models/clip.dart';
import 'package:clipforge_app/core/theme/cf_theme.dart';
import 'package:clipforge_app/core/widgets/clip_timeline.dart';

void main() {
  testWidgets('Q/W membuang bagian video, celah ditandai dan bisa dipulihkan', (tester) async {
    tester.view.physicalSize = const Size(1400, 900);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(() => tester.view.resetPhysicalSize());

    final clip = Clip(
      id: 'clip-1',
      sourceId: 'src-1',
      startMs: 14000,
      endMs: 54000,
      durationMs: 40000,
      status: ClipStatus.candidate,
      createdAt: DateTime(2026, 11, 1),
      title: 'Tes',
    );
    Map<String, dynamic>? spec;
    List<(int, int)> video() => [
          for (final s in (spec!['timeline_segments'] as Map)['video'] as List)
            ((s as Map)['start_ms'] as int, s['end_ms'] as int),
        ]..sort((a, b) => a.$1.compareTo(b.$1));

    await tester.pumpWidget(MaterialApp(
      theme: buildCfTheme(),
      home: Scaffold(
        body: SizedBox(
          height: 420,
          child: ClipTimeline(
            fitHeight: true,
            clip: clip,
            currentPlaybackMs: clip.startMs,
            onSeek: (_) {},
            onTrim: (_, _) async {},
            onEditSpecChanged: (p) => spec = p,
          ),
        ),
      ),
    ));
    await tester.pump();

    Future<void> seconds(int n) async {
      await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
      for (var i = 0; i < n.abs(); i++) {
        await tester.sendKeyEvent(n > 0 ? LogicalKeyboardKey.arrowRight : LogicalKeyboardKey.arrowLeft);
      }
      await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
      await tester.pump();
    }

    await tester.tap(find.text('Tes').first);
    await tester.pump();
    await seconds(10); // 24.0 dtk
    await tester.sendKeyEvent(LogicalKeyboardKey.keyS);
    await tester.pump();
    await seconds(5); // 29.0 dtk
    await tester.sendKeyEvent(LogicalKeyboardKey.keyQ);
    await tester.pump();

    expect(video(), [(14000, 24000), (29000, 54000)]);
    expect(find.text('−5.0s'), findsOneWidget);
    expect(find.textContaining('1 potongan'), findsOneWidget);

    await tester.tap(find.text('−5.0s'));
    await tester.pump();
    expect(video(), [(14000, 54000)]);
    expect(find.text('−5.0s'), findsNothing);

    await seconds(20); // 49.0 dtk
    await tester.sendKeyEvent(LogicalKeyboardKey.keyW);
    await tester.pump();
    expect(video(), [(14000, 49000)]);

    await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
    await tester.sendKeyEvent(LogicalKeyboardKey.keyZ);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
    await tester.pump();
    expect(video(), [(14000, 54000)]);
    expect(tester.takeException(), isNull);
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('Hapus video ikut membuang overlay di dalamnya; salin/tempel & multi-select', (tester) async {
    tester.view.physicalSize = const Size(1400, 900);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(() => tester.view.resetPhysicalSize());

    final clip = Clip(
      id: 'clip-2',
      sourceId: 'src-1',
      startMs: 14000,
      endMs: 54000,
      durationMs: 40000,
      status: ClipStatus.candidate,
      createdAt: DateTime(2026, 11, 1),
      title: 'Tes',
    );
    final ctl = ClipTimelineController();
    addTearDown(ctl.dispose);
    Map<String, dynamic>? spec;
    List<(int, int)> track(String name) => [
          for (final s in (spec!['timeline_segments'] as Map)[name] as List)
            ((s as Map)['start_ms'] as int, s['end_ms'] as int),
        ]..sort((a, b) => a.$1.compareTo(b.$1));

    await tester.pumpWidget(MaterialApp(
      theme: buildCfTheme(),
      home: Scaffold(
        body: SizedBox(
          height: 420,
          child: ClipTimeline(
            fitHeight: true,
            clip: clip,
            controller: ctl,
            currentPlaybackMs: clip.startMs,
            onSeek: (_) {},
            onTrim: (_, _) async {},
            onEditSpecChanged: (p) => spec = p,
          ),
        ),
      ),
    ));
    await tester.pump();

    Future<void> seconds(int n) async {
      await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
      for (var i = 0; i < n; i++) {
        await tester.sendKeyEvent(LogicalKeyboardKey.arrowRight);
      }
      await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
      await tester.pump();
    }

    Future<void> ctrl(LogicalKeyboardKey k) async {
      await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
      await tester.sendKeyEvent(k);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
      await tester.pump();
    }

    Finder byX(String text, int index) {
      final all = find.text(text).evaluate().toList()
        ..sort((a, b) => tester.getTopLeft(find.byWidget(a.widget)).dx
            .compareTo(tester.getTopLeft(find.byWidget(b.widget)).dx));
      return find.byWidget(all[index].widget);
    }

    await tester.tap(find.text('Tes').first);
    await tester.pump();
    await seconds(10); // 24 dtk
    await tester.sendKeyEvent(LogicalKeyboardKey.keyS);
    await seconds(2); // 26 dtk
    ctl.addEffect('Vibrant', durMs: 2000);
    await tester.pump();
    expect(track('effect'), [(26000, 28000)]);

    await seconds(4); // 30 dtk
    await tester.tap(byX('Tes', 1));
    await tester.sendKeyEvent(LogicalKeyboardKey.keyS);
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 500));
    await tester.tap(byX('Tes', 1)); // potongan 24–30 dtk
    await tester.sendKeyEvent(LogicalKeyboardKey.delete);
    await tester.pump();
    expect(track('video'), [(14000, 24000), (30000, 54000)]);
    expect(track('effect'), isEmpty, reason: 'efek di bagian yang dibuang ikut hilang');

    await ctrl(LogicalKeyboardKey.keyZ);
    expect(track('effect'), [(26000, 28000)]);

    await tester.pump(const Duration(milliseconds: 500));
    await tester.tap(find.text('Vibrant 80%'));
    await tester.pump(const Duration(milliseconds: 400));
    await ctrl(LogicalKeyboardKey.keyC);
    expect(find.textContaining('1 segmen disalin'), findsOneWidget);
    await seconds(10); // 40 dtk
    await ctrl(LogicalKeyboardKey.keyV);
    expect(track('effect'), [(26000, 28000), (40000, 42000)]);

    await tester.pump(const Duration(milliseconds: 500));
    await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
    await tester.tap(byX('Vibrant 80%', 0));
    await tester.pump(const Duration(milliseconds: 400));
    await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
    await tester.pump();
    expect(find.textContaining('Hapus 2'), findsOneWidget);
    await tester.sendKeyEvent(LogicalKeyboardKey.delete);
    await tester.pump();
    expect(track('effect'), isEmpty);

    expect(tester.takeException(), isNull);
    await tester.pump(const Duration(seconds: 1));
  });
}
