// Tes widget smoke test untuk memverifikasi ClipForgeApp memuat dengan benar.
// Sesuai PRD Bagian 14 dan AGENTS.md rules.

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:clipforge_app/core/providers/clipforge_providers.dart';
import 'package:clipforge_app/main.dart';

void main() {
  testWidgets('ClipForgeApp smoke test memuat halaman Library tanpa crash',
      (WidgetTester tester) async {
    await tester.pumpWidget(
      ProviderScope(
        overrides: [
          allClipsProvider.overrideWith((ref) => Future.value([])),
          sourcesProvider.overrideWith((ref) => Future.value([])),
        ],
        child: const ClipForgeApp(),
      ),
    );
    await tester.pump(const Duration(milliseconds: 1200));
    await tester.pumpAndSettle();

    // Pastikan teks banner beranda muncul
    expect(find.textContaining('Create your amazing'), findsOneWidget);
    // Pastikan navigasi Folders muncul
    expect(find.text('Folders'), findsOneWidget);
    // Pastikan navigasi Projects muncul
    expect(find.text('Projects'), findsOneWidget);
  });
}
