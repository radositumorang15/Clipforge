import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:clipforge_app/core/widgets/clip_range_panel.dart';

void main() {
  test('formatRangeMs and parseRangeTimestampMs round-trip', () {
    expect(formatRangeMs(30000), '00:30.000');
    expect(formatRangeMs(70500), '01:10.500');
    expect(formatRangeMs(3661250), '1:01:01.250');

    expect(parseRangeTimestampMs('00:10.000'), 10000);
    expect(parseRangeTimestampMs('01:10.000'), 70000);
    expect(parseRangeTimestampMs('1:01:01.250'), 3661250);
    expect(parseRangeTimestampMs('01:30'), 90000);
    expect(parseRangeTimestampMs('15.5'), 15500);
    expect(parseRangeTimestampMs('invalid'), isNull);
    expect(parseRangeTimestampMs('01:65'), isNull);
  });

  testWidgets('ClipRangePanel extends start/end and validates bounds',
      (tester) async {
    int? appliedStart;
    int? appliedEnd;

    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: SingleChildScrollView(
            child: ClipRangePanel(
              startMs: 30000,
              endMs: 50000,
              sourceDurationMs: 180000,
              onApplyRange: (s, e) async {
                appliedStart = s;
                appliedEnd = e;
              },
            ),
          ),
        ),
      ),
    );

    // -1 menit from 30s clamps to 0
    await tester.tap(find.text('−1 menit'));
    await tester.pumpAndSettle();
    expect(appliedStart, 0);
    expect(appliedEnd, 50000);

    // +1 menit from 50s -> 110s
    await tester.tap(find.text('+1 menit'));
    await tester.pumpAndSettle();
    expect(appliedStart, 30000);
    expect(appliedEnd, 110000);

    // Manual input exceeding source duration shows validation error
    final fields = find.byType(TextField);
    await tester.enterText(fields.at(0), '00:10.000');
    await tester.enterText(fields.at(1), '05:00.000');
    await tester.tap(find.text('Apply'));
    await tester.pumpAndSettle();
    expect(find.textContaining('End tidak boleh melebihi'), findsOneWidget);
  });
}
