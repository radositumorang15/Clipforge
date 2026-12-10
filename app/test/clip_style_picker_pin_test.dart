import 'package:clipforge_app/core/providers/clipforge_providers.dart';
import 'package:clipforge_app/core/widgets/clip_style_picker.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';

void main() {
  final sampleStyles = <Map<String, dynamic>>[
    {
      'id': 'explainer',
      'name': 'Explainer',
      'source': 'builtin',
      'description': 'Gaya explainer',
    },
    {
      'id': 'premium_podcast',
      'name': 'Premium Podcast',
      'source': 'builtin',
      'description': 'Gaya podcast premium',
    },
    {
      'id': 'malaka_editorial',
      'name': 'Malaka Editorial 4:3 + Yellow Flash',
      'source': 'builtin',
      'description': 'Gaya Malaka',
    },
    {
      'id': 'gaming_split',
      'name': 'Gaming Split',
      'source': 'builtin',
      'description': 'Gaya gaming',
    },
  ];

  Widget buildHarness({List<String> initialPinned = const []}) {
    return ProviderScope(
      overrides: [
        clipStylesProvider.overrideWith((ref) async => sampleStyles),
        pinnedPodcastStylesProvider.overrideWith(
          () => PinnedPodcastStylesNotifier(
            initial: initialPinned,
            persist: false,
          ),
        ),
      ],
      child: const MaterialApp(
        home: Scaffold(
          body: SizedBox(
            width: 340,
            child: SingleChildScrollView(
              child: ClipStylePicker(),
            ),
          ),
        ),
      ),
    );
  }

  testWidgets('pinning a podcast style moves it to the top section', (
    tester,
  ) async {
    await tester.pumpWidget(buildHarness());
    await tester.pumpAndSettle();

    // Awalnya belum ada bagian Disematkan.
    expect(find.textContaining('Disematkan'), findsNothing);

    // Cari tombol pin pada chip ketiga ("Malaka Editorial 4:3 + Yellow Flash").
    final malakaPin = find.descendant(
      of: find.ancestor(
        of: find.text('Malaka Editorial 4:3 + Yellow Flash'),
        matching: find.byType(Row),
      ).first,
      matching: find.byIcon(LucideIcons.pin),
    );
    expect(malakaPin, findsOneWidget);

    await tester.tap(malakaPin);
    await tester.pumpAndSettle();

    // Header Disematkan muncul.
    expect(find.text('Disematkan (1)'), findsOneWidget);

    // Posisi vertikal Malaka Editorial sekarang di atas Explainer.
    final malakaY =
        tester.getTopLeft(find.text('Malaka Editorial 4:3 + Yellow Flash')).dy;
    final explainerY = tester.getTopLeft(find.text('Explainer')).dy;
    expect(malakaY, lessThan(explainerY));

    // Lepas sematan kembali menghilangkan header Disematkan.
    await tester.tap(malakaPin);
    await tester.pumpAndSettle();
    expect(find.textContaining('Disematkan'), findsNothing);
  });

  testWidgets('gaming tab does not show pin icons', (tester) async {
    await tester.pumpWidget(buildHarness(initialPinned: ['malaka_editorial']));
    await tester.pumpAndSettle();

    expect(find.text('Disematkan (1)'), findsOneWidget);

    // Pindah ke tab Gaming.
    await tester.tap(find.textContaining('Gaming ('));
    await tester.pumpAndSettle();

    expect(find.text('Gaming Split'), findsOneWidget);
    expect(find.byIcon(LucideIcons.pin), findsNothing);
  });
}
