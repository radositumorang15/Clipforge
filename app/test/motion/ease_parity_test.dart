import 'package:clipforge_app/core/motion/ease.dart';
import 'package:flutter_test/flutter_test.dart';

/// Harus sama dengan `ease_value_golden_parity_with_dart` di
/// `crates/media/src/transform.rs`.
void main() {
  const us = [0.0, 0.25, 0.5, 0.75, 1.0];

  void check(MotionEase ease, List<double> expected) {
    for (var i = 0; i < us.length; i++) {
      expect(
        easeValue(ease, us[i]),
        closeTo(expected[i], 1e-9),
        reason: '$ease u=${us[i]}',
      );
    }
  }

  test('parity Linear', () {
    check(MotionEase.linear, [0.0, 0.25, 0.5, 0.75, 1.0]);
  });
  test('parity OutCubic', () {
    check(MotionEase.outCubic, [0.0, 0.578125, 0.875, 0.984375, 1.0]);
  });
  test('parity InCubic', () {
    check(MotionEase.inCubic, [0.0, 0.015625, 0.125, 0.421875, 1.0]);
  });
  test('parity InOutSine', () {
    check(MotionEase.inOutSine, [
      0.0,
      0.1464466094067262,
      0.5,
      0.8535533905932737,
      1.0,
    ]);
  });
  test('parity OutBack', () {
    check(MotionEase.outBack, [0.0, 0.8174096875, 1.0876975, 1.0641365625, 1.0]);
  });
  test('parity OutExpo', () {
    check(MotionEase.outExpo, [
      0.0,
      0.8232233047033631,
      0.96875,
      0.99447572827198,
      0.9990234375,
    ]);
  });
  test('parity Spring', () {
    check(MotionEase.spring, [
      0.0,
      1.2646959177854336,
      0.9419571408393528,
      1.0089998517056675,
      1.0,
    ]);
  });
}
