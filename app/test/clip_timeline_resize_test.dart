import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:clipforge_app/core/models/clip.dart';
import 'package:clipforge_app/core/theme/cf_theme.dart';
import 'package:clipforge_app/core/widgets/clip_timeline.dart';

void main() {
  testWidgets('ClipTimeline fitHeight tahan diubah tingginya (pembatas diseret)', (tester) async {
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
    final height = ValueNotifier<double>(420);
    addTearDown(height.dispose);

    await tester.pumpWidget(MaterialApp(
      theme: buildCfTheme(),
      home: Scaffold(
        body: ValueListenableBuilder<double>(
          valueListenable: height,
          builder: (context, h, _) => Align(
            alignment: Alignment.topLeft,
            child: SizedBox(
              height: h,
              child: ClipTimeline(
                fitHeight: true,
                clip: clip,
                currentPlaybackMs: clip.startMs,
                onSeek: (_) {},
                onTrim: (_, _) async {},
              ),
            ),
          ),
        ),
      ),
    ));
    await tester.pump();

    for (final h in [380.0, 300.0, 240.0, 200.0, 160.0, 130.0, 110.0, 160.0, 260.0, 420.0]) {
      height.value = h;
      await tester.pump();
      expect(tester.takeException(), isNull, reason: 'tinggi $h');
    }
  });
}
