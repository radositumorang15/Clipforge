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

    // Pastikan judul proyek dan resolusi muncul
    expect(find.text('Daily life as a content cre...'), findsWidgets);
    expect(find.textContaining('1080x1920'), findsOneWidget);
    // Pastikan panel Typography terbuka dengan opsi font Geist
    expect(find.text('Typography'), findsOneWidget);
    expect(find.text('Geist'), findsOneWidget);
    // Pastikan bilah tab memiliki tab Cut dan Music
    expect(find.text('Cut'), findsOneWidget);
    expect(find.text('Music'), findsOneWidget);
    expect(find.text('Sticker'), findsOneWidget);
  });
}
