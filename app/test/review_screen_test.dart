// Widget test untuk ReviewScreen sesuai PRD Bagian 14 dan AGENTS.md rules.

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:clipforge_app/core/models/clip.dart';
import 'package:clipforge_app/core/providers/clipforge_providers.dart';
import 'package:clipforge_app/core/theme/cf_theme.dart';
import 'package:clipforge_app/features/review/screens/review_screen.dart';

void main() {
  testWidgets('ReviewScreen memuat klip kandidat, preview, skor, dan tombol aksi',
      (WidgetTester tester) async {
    // Jalankan pada ukuran Compact (HP: 400 x 850)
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
      compositeScore: 0.88,
      hookScore: 0.92,
      punchlineScore: 0.85,
      climaxScore: 0.80,
      standaloneScore: 0.82,
      audioEventScore: 0.70,
      visualScore: 0.90,
      title: 'Cara Cepat Belajar Coding',
      hookHeadline: 'Tips 30 Detik',
    );

    await tester.pumpWidget(
      ProviderScope(
        overrides: [
          clipsProvider(null).overrideWith((ref) => Future.value([mockClip])),
          clipsProvider('src-1').overrideWith((ref) => Future.value([mockClip])),
          sourcesProvider.overrideWith((ref) => Future.value([])),
        ],
        child: MaterialApp(
          theme: buildCfTheme(),
          home: const ReviewScreen(),
        ),
      ),
    );
    await tester.pumpAndSettle();

    // Pastikan app bar memuat nomor klip
    expect(find.textContaining('Klip 1 dari'), findsOneWidget);
    // Pastikan tombol Tolak dan Approve tersedia
    expect(find.text('Tolak'), findsOneWidget);
    expect(find.text('Approve'), findsOneWidget);
    // Pastikan kontrol waktu muncul
    expect(find.text('00:14 / 00:54'), findsOneWidget);
  });
}
