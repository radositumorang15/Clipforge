import 'package:clipforge_app/core/models/gaming_composition.dart';
import 'package:clipforge_app/core/widgets/gaming_composition_track.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  testWidgets('GamingCompositionTrack edits layout, locks, splits, and supports Undo/Redo',
      (tester) async {
    var plan = const GamingCompositionPlan(
      schemaVersion: 1,
      templateId: 'gaming_dynamic_pro',
      segments: [
        CompositionSegment(
          id: 's1',
          startMs: 0,
          endMs: 4000,
          layout: CompositionLayout.classicGrid,
          origin: SegmentOrigin.ai,
          confidence: 0.88,
        ),
      ],
    );

    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: StatefulBuilder(
            builder: (context, setState) {
              return GamingCompositionTrack(
                plan: plan,
                playheadMs: 2000,
                onPlanChanged: (next) => setState(() => plan = next),
              );
            },
          ),
        ),
      ),
    );

    expect(find.text('AI 88%'), findsOneWidget);
    expect(find.text('Classic Grid'), findsOneWidget);

    // Select segment s1 and lock it.
    await tester.tap(find.byKey(const Key('gme_seg_s1')));
    await tester.pump();
    await tester.tap(find.byKey(const Key('gme_lock_btn')));
    await tester.pump();
    expect(plan.segments.first.locked, isTrue);

    // Split segment s1 at playhead 2000ms.
    await tester.tap(find.byKey(const Key('gme_split_btn')));
    await tester.pump();
    expect(plan.segments.length, 2);
    expect(plan.segments[0].endMs, 2000);
    expect(plan.segments[1].startMs, 2000);
    expect(plan.segments[0].origin, SegmentOrigin.manual);

    // Undo restores 1 segment.
    await tester.tap(find.byKey(const Key('gme_undo_btn')));
    await tester.pump();
    expect(plan.segments.length, 1);

    // Redo re-applies split.
    await tester.tap(find.byKey(const Key('gme_redo_btn')));
    await tester.pump();
    expect(plan.segments.length, 2);
  });
}
