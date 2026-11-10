import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:clipforge_app/core/models/clip.dart';
import 'package:clipforge_app/core/theme/cf_theme.dart';
import 'package:clipforge_app/core/widgets/clip_card.dart';

Clip _clip({Map<String, dynamic>? motion, ClipStatus status = ClipStatus.candidate}) => Clip(
      id: 'c1',
      sourceId: 's1',
      startMs: 9377000,
      endMs: 9423000,
      durationMs: 46000,
      status: status,
      motionSpec: motion,
      createdAt: DateTime(2026, 11, 10),
      hookHeadline: 'Judul',
    );

Future<void> _pump(WidgetTester tester, Clip clip) => tester.pumpWidget(
      ProviderScope(
        child: MaterialApp(
          theme: buildCfTheme(),
          home: Scaffold(body: SingleChildScrollView(child: ClipCard(clip: clip))),
        ),
      ),
    );

void main() {
  testWidgets('motion_spec kosong tidak diberi label MOTION', (tester) async {
    await _pump(tester, _clip(motion: const {}));
    expect(find.text('MOTION'), findsNothing);
    expect(find.text('Belum ada motion'), findsOneWidget);
    expect(find.text('2:36:17 – 2:37:03'), findsOneWidget);
  });

  testWidgets('klip dengan motion plan menampilkan template, beat, split, status', (tester) async {
    await _pump(
      tester,
      _clip(
        status: ClipStatus.rendered,
        motion: {
          'beats': [{}, {}, {}],
          'split_moments': [{}],
          'clip_style': {'name': 'Podcast Sorotan'},
        },
      ),
    );
    expect(find.text('MOTION'), findsOneWidget);
    expect(find.text('Podcast Sorotan · 3 beat'), findsOneWidget);
    expect(find.text('1 split'), findsOneWidget);
    expect(find.text('Sudah dirender'), findsOneWidget);
  });
}
