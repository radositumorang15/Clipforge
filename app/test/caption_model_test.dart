import 'package:flutter_test/flutter_test.dart';
import 'package:clipforge_app/core/models/caption.dart';

void main() {
  group('Caption Models Test', () {
    test('CaptionWord and CaptionPage parse correctly from JSON', () {
      final json = {
        'id': 1,
        'start_s': 0.32,
        'end_s': 1.45,
        'text': 'INI CARA KAYA',
        'words': [
          {'idx': 10, 'start_s': 0.32, 'end_s': 0.60, 'text': 'INI', 'interpolated': false},
          {'idx': 11, 'start_s': 0.61, 'end_s': 0.95, 'text': 'CARA', 'interpolated': false},
          {'idx': 12, 'start_s': 0.96, 'end_s': 1.45, 'text': 'KAYA', 'interpolated': true},
        ],
      };

      final page = CaptionPage.fromJson(json);
      expect(page.id, 1);
      expect(page.startS, 0.32);
      expect(page.endS, 1.45);
      expect(page.text, 'INI CARA KAYA');
      expect(page.words.length, 3);
      expect(page.words[0].text, 'INI');
      expect(page.words[2].interpolated, isTrue);
    });

    test('CaptionEditSpec serializes and deserializes overrides', () {
      final spec = CaptionEditSpec(
        preset: 'futuristic',
        activeWordColor: '#FFE600',
        wordsPerPage: 3,
        positionY: 0.72,
        uppercase: true,
        animation: 'pop',
        overrides: [
          const CaptionOverride(idx: 120, text: 'investasi'),
          const CaptionOverride(idx: 121, delete: true),
        ],
      );

      final json = spec.toJson();
      expect(json['preset'], 'futuristic');
      expect(json['active_word_color'], '#FFE600');
      expect(json['words_per_page'], 3);
      expect(json['position_y'], 0.72);
      expect(json['uppercase'], isTrue);
      expect(json['animation'], 'pop');
      expect((json['overrides'] as List).length, 2);

      final parsed = CaptionEditSpec.fromJson(json);
      expect(parsed.preset, 'futuristic');
      expect(parsed.overrides.length, 2);
      expect(parsed.overrides[0].text, 'investasi');
      expect(parsed.overrides[1].delete, isTrue);
    });

    test('ClipCaptionsData parses full backend response', () {
      final json = {
        'clip_id': '0192e4a8-6b99-7000-8000-000000000001',
        'preset': {
          'font': {'family': 'Montserrat', 'weight': 800, 'size_px': 88},
          'colors': {'text': '#FFFFFF', 'active': '#FFE600', 'outline': '#000000', 'shadow': '#00000099'},
          'outline_px': 6,
          'shadow_px': 2,
          'position': {'align': 'bottom_center', 'y': 0.72, 'margin_x_px': 60},
          'animation': {'type': 'pop', 'scale': 1.12},
          'uppercase': true,
        },
        'edit_spec': {
          'preset': 'futuristic',
          'active_word_color': '#FFE600',
          'words_per_page': 3,
          'position_y': 0.72,
          'uppercase': true,
          'animation': 'pop',
          'overrides': [],
        },
        'pages': [
          {
            'id': 1,
            'start_s': 0.0,
            'end_s': 1.5,
            'text': 'HALO SEMUA',
            'words': [
              {'idx': 0, 'start_s': 0.0, 'end_s': 0.7, 'text': 'HALO', 'interpolated': false},
              {'idx': 1, 'start_s': 0.8, 'end_s': 1.5, 'text': 'SEMUA', 'interpolated': false},
            ],
          }
        ],
      };

      final data = ClipCaptionsData.fromJson(json);
      expect(data.clipId, '0192e4a8-6b99-7000-8000-000000000001');
      expect(data.preset.font.family, 'Montserrat');
      expect(data.preset.colors.active, '#FFE600');
      expect(data.pages.length, 1);
      expect(data.pages[0].words.length, 2);
    });
  });
}
