import 'package:clipforge_app/core/models/motion_text_layout.dart';
import 'package:clipforge_app/features/editor/widgets/motion_text_layer.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

MotionTextLayout _layout() => MotionTextLayout.fromJson({
      'width': 1080,
      'height': 1920,
      'elements': [
        {
          'key': 'caption',
          'kind': 'caption',
          'label': 'Caption',
          'x': 0.5,
          'y': 0.6,
          'scale': 1.0,
          'custom': false,
          'pages': [
            {
              'start_ms': 0,
              'end_ms': 2000,
              'pre': 'PERNAH',
              'emph': 'MALU!',
              'post': '',
              'accent': 'box',
              'variant': 3,
              'x': 0.5,
              'y': 0.6,
            },
          ],
          'style': {
            'emph_font': 'Poppins ExtraBold',
            'emph_em': 100,
            'support_font': 'Poppins SemiBold',
            'support_em': 40,
            'accent_color': '#E5262B',
            'accent_label': 'Sorotan',
          },
        },
        {
          'key': 'hook',
          'kind': 'hook',
          'label': 'Judul hook',
          'x': 0.5,
          'y': 0.3,
          'scale': 1.0,
          'custom': false,
          'start_ms': 5000,
          'end_ms': 7000,
          'lines': ['JUDUL'],
          'font': 'Anton',
          'em': 60,
        },
      ],
    });

void main() {
  testWidgets('drag caption commits a new centre, inactive hook hidden', (tester) async {
    final playback = ValueNotifier<int>(10500);
    final changes = <String, TextXform>{};
    await tester.pumpWidget(MaterialApp(
      home: Center(
        child: SizedBox(
          width: 270,
          height: 480,
          child: MotionTextLayer(
            layout: _layout(),
            clipStartMs: 10000,
            playbackMs: playback,
            overrides: const {},
            onChanged: (k, x) => changes[k] = x,
            onReset: (_) {},
          ),
        ),
      ),
    ));

    expect(find.text('MALU!'), findsOneWidget);
    expect(find.text('SOROTAN'), findsOneWidget);
    expect(find.text('JUDUL'), findsNothing);

    await tester.drag(find.text('MALU!'), const Offset(0, -96));
    await tester.pumpAndSettle();
    final c = changes['caption'];
    expect(c, isNotNull);
    expect(c!.x, closeTo(0.5, 0.02));
    expect(c.y, lessThan(0.6));
    expect(c.scale, 1.0);

    playback.value = 15500;
    await tester.pump();
    expect(find.text('JUDUL'), findsOneWidget);
  });

  test('text_layout parse keeps valid entries only', () {
    final m = TextXform.parse({
      'text_layout': {
        'caption': {'x': 0.4, 'y': 0.7, 'scale': 1.2},
        'bad': {'x': 'kiri'},
      },
    });
    expect(m.keys, ['caption']);
    expect(m['caption']!.scale, 1.2);
  });
}
