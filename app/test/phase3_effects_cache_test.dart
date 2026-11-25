import 'package:clipforge_app/core/models/timeline_effects.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  group('Phase 3 Cached Effect Parsing & Color Matrix Parity', () {
    test('EffectStateCache respects startMs <= ms < endMs and invalidates on in-place editSpec mutation', () {
      final effectsList = <Map<String, dynamic>>[
        {
          'id': 'e2',
          'filter': 'Dramatic',
          'intensity': 0.5,
          'start_ms': 3000,
          'end_ms': 5000,
        },
        {
          'id': 'e1',
          'filter': 'Vibrant',
          'intensity': 0.8,
          'start_ms': 1000,
          'end_ms': 3000,
        },
      ];
      final spec = <String, dynamic>{
        'effects_enabled': true,
        'timeline_segments': {'effect': effectsList},
      };

      expect(TimelineEffect.activeAt(spec, 999), isEmpty);
      expect(TimelineEffect.activeAt(spec, 1000).map((e) => e.id), ['e1']);
      expect(TimelineEffect.activeAt(spec, 2999).map((e) => e.id), ['e1']);
      expect(TimelineEffect.activeAt(spec, 3000).map((e) => e.id), ['e2']);
      expect(TimelineEffect.activeAt(spec, 5000), isEmpty);

      // Mutasi in-place list yang sama -> fingerprint harus mendeteksi perubahan.
      effectsList[1]['intensity'] = 0.25;
      final updated = TimelineEffect.activeAt(spec, 1500);
      expect(updated.single.intensity, closeTo(0.25, 1e-6));

      // effects_enabled=false -> kosong.
      spec['effects_enabled'] = false;
      expect(TimelineEffect.activeAt(spec, 1500), isEmpty);
    });

    test('combinedEffectMatrix returns identical matrix across repeated cached calls & presets', () {
      final fxList = [
        for (final name in [
          'Vibrant',
          'Dramatic',
          'Detailing',
          'Teal & Orange',
          'Vintage',
          'Noir',
          'Warm',
          'Cool',
          'Blur',
        ])
          TimelineEffect(
            id: name,
            filter: name,
            intensity: 0.75,
            startMs: 0,
            endMs: 5000,
          ),
      ];

      final m1 = combinedEffectMatrix(fxList);
      final m2 = combinedEffectMatrix(fxList);
      expect(identical(m1, m2), isTrue);
      expect(m1.length, 20);
      expect(combinedBlurSigma(fxList), closeTo(9.0, 1e-6));
    });

    testWidgets('TimelineEffectLayer preserves child state when toggling active effects', (tester) async {
      final key = GlobalKey();
      await tester.pumpWidget(
        MaterialApp(
          home: TimelineEffectLayer(
            active: const [],
            child: SizedBox(key: key),
          ),
        ),
      );
      final ctx1 = key.currentContext;

      await tester.pumpWidget(
        MaterialApp(
          home: TimelineEffectLayer(
            active: const [
              TimelineEffect(
                id: 'v1',
                filter: 'Vibrant',
                intensity: 0.9,
                startMs: 0,
                endMs: 2000,
              ),
            ],
            child: SizedBox(key: key),
          ),
        ),
      );
      expect(key.currentContext, same(ctx1));
    });
  });
}

