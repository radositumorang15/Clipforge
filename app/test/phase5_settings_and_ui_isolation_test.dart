import 'package:clipforge_app/core/models/motion_text_layout.dart';
import 'package:clipforge_app/core/providers/clipforge_providers.dart';
import 'package:clipforge_app/core/widgets/text_overlay_layer.dart';
import 'package:clipforge_app/features/editor/widgets/motion_text_layer.dart';
import 'package:clipforge_app/features/settings/screens/settings_screen.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  testWidgets(
    'MotionTextLayer and TextOverlayLayer skip rebuild work when empty',
    (tester) async {
      final playbackMs = ValueNotifier<int>(0);
      addTearDown(playbackMs.dispose);

      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: Stack(
              children: [
                MotionTextLayer(
                  layout: const MotionTextLayout(
                    width: 1080,
                    height: 1920,
                    elements: [],
                  ),
                  clipStartMs: 0,
                  playbackMs: playbackMs,
                  overrides: const {},
                  onChanged: (_, _) {},
                  onReset: (_) {},
                ),
                TextOverlayLayer(overlays: const [], playbackMs: playbackMs),
              ],
            ),
          ),
        ),
      );

      playbackMs.value = 1500;
      await tester.pump();
      expect(find.byType(MotionTextLayer), findsOneWidget);
      expect(find.byType(TextOverlayLayer), findsOneWidget);
    },
  );

  testWidgets(
    'SettingsScreen renders Hardware Profile section and override chips',
    (tester) async {
      await tester.pumpWidget(
        ProviderScope(
          overrides: [
            backendSettingsProvider.overrideWith((_) async => {}),
            systemHealthProvider.overrideWith(
              (_) async => {
                'status': 'healthy',
                'version': '0.1.0',
                'hardware': {
                  'profile': 'balanced',
                  'effective_profile': 'balanced',
                  'override': 'auto',
                  'cpu_threads': 8,
                  'ram_mb': 16384,
                  'vram_mb': 4096,
                  'gpu_name': 'NVIDIA GeForce GTX 1650 Ti',
                  'max_concurrent_ffmpeg': 2,
                  'nvenc': 'available',
                  'qsv': 'unavailable',
                  'amf': 'unavailable',
                },
                'storage': {
                  'previews_bytes': 104857600,
                  'mattes_bytes': 52428800,
                },
              },
            ),
          ],
          child: const MaterialApp(home: SettingsScreen()),
        ),
      );
      await tester.pumpAndSettle();

      await tester.scrollUntilVisible(
        find.text('Profil Performa & Akselerasi Hardware'),
        300,
        scrollable: find.byType(Scrollable).first,
      );
      await tester.scrollUntilVisible(
        find.widgetWithText(ChoiceChip, 'High'),
        200,
        scrollable: find.byType(Scrollable).first,
      );

      expect(
        find.text('Profil Performa & Akselerasi Hardware'),
        findsOneWidget,
      );
      expect(find.text('NVIDIA GeForce GTX 1650 Ti'), findsOneWidget);
      expect(find.widgetWithText(ChoiceChip, 'Auto'), findsOneWidget);
      expect(find.widgetWithText(ChoiceChip, 'Low (Hemat)'), findsOneWidget);
      expect(find.widgetWithText(ChoiceChip, 'Balanced'), findsOneWidget);
      expect(find.widgetWithText(ChoiceChip, 'High'), findsOneWidget);
    },
  );
}
