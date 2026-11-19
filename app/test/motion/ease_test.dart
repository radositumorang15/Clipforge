import 'package:clipforge_app/core/motion/ease.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('easeValue OutCubic endpoints', () {
    expect(easeValue(MotionEase.outCubic, 0), 0);
    expect(easeValue(MotionEase.outCubic, 1), 1);
  });

  test('easeValue Linear mid', () {
    expect(easeValue(MotionEase.linear, 0.5), closeTo(0.5, 1e-9));
  });

  test('easeValue InOutSine mid ≈ 0.5', () {
    expect(easeValue(MotionEase.inOutSine, 0.5), closeTo(0.5, 1e-9));
  });

  test('MotionEase.parse aliases', () {
    expect(MotionEase.parse('out_cubic'), MotionEase.outCubic);
    expect(MotionEase.parse('InOutSine'), MotionEase.inOutSine);
    expect(MotionEase.parse(null), MotionEase.outCubic);
  });

  test('lerpEase', () {
    expect(lerpEase(1.0, 2.0, MotionEase.linear, 0.5), closeTo(1.5, 1e-9));
  });
}
