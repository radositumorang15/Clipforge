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
}
