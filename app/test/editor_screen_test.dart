// Widget test untuk EditorScreen sesuai PRD Bagian 14 dan DESIGN.md §5.4.

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:clipforge_app/core/models/clip.dart';
import 'package:clipforge_app/core/providers/clipforge_providers.dart';
import 'package:clipforge_app/core/theme/cf_theme.dart';
import 'package:clipforge_app/features/editor/screens/editor_screen.dart';

void main() {
  testWidgets('EditorScreen memuat preview, panel typography, dan tab multi-track',
      (WidgetTester tester) async {
    tester.view.physicalSize = const Size(400, 850);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(() => tester.view.resetPhysicalSize());

    final mockClip = Clip(
      id: 'clip-1',
      sourceId: 'src-1',
      startMs: 14000,
      endMs: 54000,
      durationMs: 40000,
      status: ClipStatus.candidate,
      createdAt: DateTime(2026, 11, 1),
      title: 'Daily life as a content cre...',
    );

    await tester.pumpWidget(
      ProviderScope(
        overrides: [
          clipsProvider(null).overrideWith((ref) => Future.value([mockClip])),
          clipsProvider('src-1').overrideWith((ref) => Future.value([mockClip])),
          sourcesProvider.overrideWith((ref) => Future.value([])),
          clipCaptionsProvider('clip-1').overrideWith((ref) => Future.value(null)),
        ],
        child: MaterialApp(
          theme: buildCfTheme(),
          home: const EditorScreen(),
        ),
      ),
    );
    await tester.pumpAndSettle();

    // Pastikan tombol Export dan resolusi muncul di Top Bar
    expect(find.text('Export'), findsOneWidget);
    expect(find.text('1080p'), findsOneWidget);

    // Toggle mode editor; klip tanpa motion plan otomatis di mode Tanpa Motion
    expect(find.text('Motion'), findsOneWidget);
    expect(find.text('Tanpa Motion'), findsOneWidget);
    // Tanpa motion plan: satu pane Live (bukan dual bake).
    expect(find.textContaining('Preview · Tanpa Motion'), findsOneWidget);

    // Pastikan bilah tab memiliki 6 tab editor utama sesuai PRD
    expect(find.text('Format'), findsWidgets);
    expect(find.text('Audio'), findsWidgets);
    expect(find.text('Text'), findsWidgets);
    expect(find.text('Effects'), findsWidgets);
    expect(find.text('Overlay'), findsWidgets);
    expect(find.text('Captions'), findsWidgets);

    // Buka tab Text (Typography & Hook)
    await tester.tap(find.text('Text').first);
    await tester.pumpAndSettle();

    // Pastikan panel Typography terbuka dengan Template Hook Visual
    expect(find.text('Typography & Hook'), findsOneWidget);
    expect(find.text('Template Hook Visual'), findsOneWidget);
  });
}
