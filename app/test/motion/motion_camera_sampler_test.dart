import 'package:clipforge_app/core/motion/motion_camera_sampler.dart';
import 'package:clipforge_app/core/motion/motion_edit_commands.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  group('MotionCameraSampler', () {
    final spec = {
      'beats': [
        {
          'beat_id': 'b1',
          'start_ms': 1000,
          'end_ms': 3000,
          'custom': {
            'video': {
              'scale_from': 1.0,
              'scale_to': 1.4,
              'dur_ms': 500,
              'ease': 'linear',
            },
          },
        },
      ],
    };

    test('identity di luar plan', () {
      final s = MotionCameraSampler(null).sampleAt(0);
      expect(s.zoom, 1.0);
    });

    test('zoom interpolates scale_from → scale_to (waktu relatif klip)', () {
      final sampler = MotionCameraSampler(spec);
      final atStart = sampler.sampleAt(1000);
      expect(atStart.zoom, closeTo(1.0, 0.02));
      final atEndEase = sampler.sampleAt(1500);
      expect(atEndEase.zoom, closeTo(1.4, 0.05));
      final midHold = sampler.sampleAt(2000);
      expect(midHold.zoom, greaterThan(1.35));
    });

    test('waktu relatif memilih beat yang benar (bukan absolut sumber)', () {
      // Dua beat: wide di awal, punch di detik ke-2 (relatif klip).
      final sampler = MotionCameraSampler({
        'beats': [
          {
            'beat_id': 'wide',
            'start_ms': 0,
            'end_ms': 2000,
            'custom': {
              'video': {
                'scale_from': 1.0,
                'scale_to': 1.0,
                'dur_ms': 200,
                'ease': 'linear',
              },
            },
          },
          {
            'beat_id': 'punch',
            'start_ms': 2000,
            'end_ms': 5000,
            'custom': {
              'video': {
                'scale_from': 1.35,
                'scale_to': 1.46,
                'dur_ms': 300,
                'ease': 'linear',
              },
            },
          },
        ],
      });
      // Playhead absolut 46200, clip.startMs=44000 → rel=2200 → beat punch.
      expect(sampler.sampleAt(2200).zoom, greaterThan(1.34));
      // Salah: pakai absolut 46200 → di luar semua beat → nearest = punch di u=1
      // atau wide; yang penting rel 500 (masih wide) harus ~1.0
      expect(sampler.sampleAt(500).zoom, closeTo(1.0, 0.02));
    });
  });

  group('MotionEditCommandStack + lockBeatAt', () {
    test('undo/redo snapshot', () {
      final stack = MotionEditCommandStack();
      final a = MotionEditSnapshot(
        label: 'a',
        editSpec: {'x': 1},
      );
      final b = MotionEditSnapshot(
        label: 'b',
        editSpec: {'x': 2},
      );
      stack.pushBefore(a);
      final undone = stack.undo(b);
      expect(undone?.editSpec?['x'], 1);
      final redone = stack.redo(undone!);
      expect(redone?.editSpec?['x'], 2);
    });

    test('lockBeatAt sets locked + overlays', () {
      final plan = {
        'beats': [
          {'beat_id': 'b1', 'start_ms': 0, 'end_ms': 2000},
          {'beat_id': 'b2', 'start_ms': 2000, 'end_ms': 4000},
        ],
      };
      final next = writeTextLayoutToMotionPlan(
        motionSpec: plan,
        absoluteMs: 500,
        key: 'hook',
        x: 0.5,
        y: 0.2,
        scale: 1.1,
      )!;
      final b1 = (next['beats'] as List).first as Map;
      expect(b1['locked'], true);
      expect((b1['editor_overlays'] as Map)['hook']['x'], 0.5);
      final b2 = (next['beats'] as List)[1] as Map;
      expect(b2['locked'], isNot(true));
    });
  });
}
