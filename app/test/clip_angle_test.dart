import 'package:clipforge_app/core/models/clip_angle.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('cropWindow 16:9 -> 9:16 mengikuti x, zoom, dan tepi frame', () {
    const full = ClipAngle(id: 'a', startMs: 0, endMs: 1000);
    final w = full.cropWindow(srcAspect: 16 / 9, targetAspect: 9 / 16);
    expect(w.width, closeTo(0.3164, 1e-3));
    expect(w.height, 1.0);
    expect(w.left, closeTo((1 - w.width) / 2, 1e-6));

    final right = full.copyWith(x: 0.98, zoom: 2);
    final r = right.cropWindow(srcAspect: 16 / 9, targetAspect: 9 / 16);
    expect(r.width, closeTo(0.1582, 1e-3));
    expect(r.right, closeTo(1.0, 1e-6), reason: 'tidak keluar frame');
    expect(r.height, 0.5);
  });

  test('fromEditSpec mengurutkan, gapAt mencari rentang kosong', () {
    final angles = ClipAngle.fromEditSpec({
      'reframe': [
        {'id': 'b', 'start_ms': 5000, 'end_ms': 8000, 'x': 0.2, 'zoom': 9},
        {'id': 'a', 'start_ms': 1000, 'end_ms': 3000},
        {'id': 'bad', 'start_ms': 4000, 'end_ms': 4000},
      ],
    });
    expect(angles.map((a) => a.id), ['a', 'b']);
    expect(angles[1].zoom, ClipAngle.maxZoom);
    expect(ClipAngle.activeAt(angles, 6000)?.id, 'b');
    expect(ClipAngle.gapAt(angles, 4000, 0, 10000), (3000, 5000));
    expect(ClipAngle.gapAt(angles, 9000, 0, 10000), (8000, 10000));
  });

  test('newAt membuat segmen 5 dtk di playhead, withRange tidak menabrak tetangga', () {
    const b = ClipAngle(id: 'b', startMs: 8000, endMs: 9000);
    final created = ClipAngle.newAt([b], 2000, 0, 20000)!;
    expect((created.startMs, created.endMs), (2000, 7000));
    final nearB = ClipAngle.newAt([b], 6000, 0, 20000)!;
    expect((nearB.startMs, nearB.endMs), (6000, 8000));
    final tail = ClipAngle.newAt([b], 19900, 0, 20000)!;
    expect((tail.startMs, tail.endMs), (15000, 20000));

    final list = [created, b];
    final grown = ClipAngle.withRange(list, created.id, 1000, 12000, 0, 20000);
    expect((grown[0].startMs, grown[0].endMs), (1000, 8000));
    final flipped = ClipAngle.withRange(list, created.id, 5000, 4000, 0, 20000);
    expect(flipped[0].endMs - flipped[0].startMs, ClipAngle.minLengthMs);
  });

  test('angle split: panel bawah terpisah, round-trip edit_spec, jendela panel', () {
    const base = ClipAngle(id: 's', startMs: 4000, endMs: 7000);
    final a = base
        .copyWith(split: true, x: 0.3, zoom: 2)
        .withPanel(1, (v) => v.copyWith(x: 0.8, y: 0.4, zoom: 2));
    expect(a.panel(0).x, 0.3);
    expect((a.panel(1).x, a.panel(1).y, a.panel(1).zoom), (0.8, 0.4, 2.0));

    final back = ClipAngle.fromEditSpec({
      'reframe': ClipAngle.toEditSpec([a]),
    }).single;
    expect(back.split, isTrue);
    expect((back.x2, back.y2, back.zoom2), (0.8, 0.4, 2.0));

    // Sama dengan crop backend 608:540 untuk sumber 1920x1080, panel 1080x960.
    final win = back.panel(1).cropWindow(srcAspect: 16 / 9, targetAspect: 9 / 16 * 2);
    expect(win.height, closeTo(0.5, 1e-6));
    expect(win.width * 1920, closeTo(607.5, 0.5));
  });

  test('templateHasGrid: split_moments, split_screen, _saved_*, nama gaya', () {
    expect(ClipAngle.templateHasGrid(null), isFalse);
    expect(
      ClipAngle.templateHasGrid({
        'split_moments': [
          {'start_ms': 0, 'end_ms': 1000},
        ],
      }),
      isTrue,
    );
    expect(
      ClipAngle.templateHasGrid({
        'clip_style': {
          'camera': {'split_screen': true},
        },
      }),
      isTrue,
    );
    expect(
      ClipAngle.templateHasGrid({
        '_saved_split_screen': true,
        'clip_style': {
          'camera': {'split_screen': false},
        },
      }),
      isTrue,
    );
    expect(
      ClipAngle.templateHasGrid({
        'clip_style': {
          'id': 'podcast_kinetik_grid',
          'name': 'Podcast Kinetik Grid',
          'camera': {'split_screen': false},
        },
      }),
      isTrue,
    );
  });
}
