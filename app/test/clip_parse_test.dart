import 'dart:convert';
import 'package:flutter_test/flutter_test.dart';
import 'package:clipforge_app/core/models/clip.dart';

void main() {
  test('Clip.fromJson parses backend clips correctly', () {
    const rawJson = '''
    {
      "id": "94693c1f-7dba-4fd5-bb26-b0fdcaeabb6e",
      "source_id": "6739ff19-2c8b-4702-a526-2db25e23ca53",
      "start_s": 10.0,
      "end_s": 42.0,
      "score": 0.7684999704360962,
      "features": {
        "audio_energy": 0.8199999928474426,
        "audio_event": 0.6499999761581421,
        "scene_motion": 0.699999988079071,
        "text_hook": 0.8199999928474426,
        "visual_epic": 0.7799999713897705
      },
      "reason": "Hook kuat dan kalimat padat",
      "state": "candidate",
      "title": "Klip Keren #1"
    }
    ''';

    final map = jsonDecode(rawJson) as Map<String, dynamic>;
    final clip = Clip.fromJson(map);

    expect(clip.id, '94693c1f-7dba-4fd5-bb26-b0fdcaeabb6e');
    expect(clip.sourceId, '6739ff19-2c8b-4702-a526-2db25e23ca53');
    expect(clip.startMs, 10000);
    expect(clip.endMs, 42000);
    expect(clip.durationMs, 32000);
    expect(clip.compositeScore, closeTo(0.768, 0.001));
    expect(clip.hookScore, closeTo(0.82, 0.01));
    expect(clip.status, ClipStatus.candidate);
    expect(clip.title, 'Klip Keren #1');
  });
}

