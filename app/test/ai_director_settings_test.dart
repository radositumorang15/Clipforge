import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:clipforge_app/features/settings/screens/ai_director_settings_panel.dart';
import 'package:clipforge_app/core/providers/clipforge_providers.dart';

void main() {
  testWidgets('AiDirectorSettingsPanel renders without API key and shows offline status', (tester) async {
    await tester.pumpWidget(
      ProviderScope(
        overrides: [
          aiStatusProvider.overrideWith((ref) async => {
                'cloud_enabled': false,
                'has_api_key': false,
                'key_last4': null,
                'billing_tier': 'free',
                'allow_paid_models': false,
                'consent_free_tier': false,
                'redact_pii': true,
                'warnings': ['Gemini API key belum diatur. Sistem berjalan dalam mode lokal/rule-based.'],
              }),
        ],
        child: const MaterialApp(
          home: Scaffold(
            body: SingleChildScrollView(
              child: AiDirectorSettingsPanel(),
            ),
          ),
        ),
      ),
    );

    await tester.pumpAndSettle();

    // Pastikan judul panel muncul
    expect(find.text('AI Creative Director (Gemini v3.0)'), findsOneWidget);

    // Status offline muncul saat tidak ada key
    expect(find.text('Lokal / Offline'), findsOneWidget);

    // Peringatan muncul
    expect(find.textContaining('Gemini API key belum diatur'), findsOneWidget);

    // Input key dan tombol ada
    expect(find.text('Simpan'), findsOneWidget);
    expect(find.text('Uji Koneksi'), findsOneWidget);

    // Switch PII ada
    expect(find.text('Redaksi Data Pribadi (PII)'), findsOneWidget);
  });

  testWidgets('AiDirectorSettingsPanel shows Cloud Aktif when key and consent are present', (tester) async {
    await tester.pumpWidget(
      ProviderScope(
        overrides: [
          aiStatusProvider.overrideWith((ref) async => {
                'cloud_enabled': true,
                'has_api_key': true,
                'key_last4': '...6A',
                'billing_tier': 'free',
                'allow_paid_models': false,
                'consent_free_tier': true,
                'redact_pii': true,
                'warnings': [],
              }),
        ],
        child: const MaterialApp(
          home: Scaffold(
            body: SingleChildScrollView(
              child: AiDirectorSettingsPanel(),
            ),
          ),
        ),
      ),
    );

    await tester.pumpAndSettle();

    // Status Cloud Aktif muncul
    expect(find.text('Cloud Aktif'), findsOneWidget);
    expect(find.textContaining('Tersimpan aman (...6A)'), findsOneWidget);
    expect(find.text('Persetujuan aktif (Cloud AI diizinkan)'), findsOneWidget);
  });
}
