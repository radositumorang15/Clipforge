// Panel Pengaturan AI Creative Director (Gemini Cloud + Fallback Lokal) - PRD v3.0 §12.1

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';
import '../../../core/providers/clipforge_providers.dart';
import '../../../core/theme/cf_colors.dart';
import '../../../core/theme/cf_radius.dart';
import '../../../core/theme/cf_space.dart';

class AiDirectorSettingsPanel extends ConsumerStatefulWidget {
  const AiDirectorSettingsPanel({super.key});

  @override
  ConsumerState<AiDirectorSettingsPanel> createState() =>
      _AiDirectorSettingsPanelState();
}

class _AiDirectorSettingsPanelState
    extends ConsumerState<AiDirectorSettingsPanel> {
  final _keyController = TextEditingController();
  bool _obscureKey = true;
  bool _isSavingKey = false;
  bool _isTestingKey = false;
  String? _testMessage;
  bool? _testSuccess;

  @override
  void dispose() {
    _keyController.dispose();
    super.dispose();
  }

  Future<void> _handleSaveKey() async {
    setState(() => _isSavingKey = true);
    final success = await saveGeminiApiKey(ref, _keyController.text);
    if (mounted) {
      setState(() => _isSavingKey = false);
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          content: Text(
            success
                ? 'API key berhasil disimpan ke OS Keyring dengan aman'
                : 'Gagal menyimpan API key',
          ),
          backgroundColor: success ? CfColors.surfaceHigh : CfColors.error,
        ),
      );
    }
  }

  Future<void> _handleTestConnection() async {
    setState(() {
      _isTestingKey = true;
      _testMessage = null;
      _testSuccess = null;
    });

    final res = await testGeminiConnection(ref);
    if (mounted) {
      setState(() {
        _isTestingKey = false;
        if (res != null && res['status'] == 'connected') {
          _testSuccess = true;
          _testMessage =
              'Koneksi berhasil! Mesin: ${res['director_engine']} (${res['director_tier']})';
        } else {
          _testSuccess = false;
          _testMessage = res?['error'] ?? 'Koneksi gagal. Periksa API key atau koneksi internet.';
        }
      });
    }
  }

  void _showConsentDialog(BuildContext context, Map<String, dynamic> status) {
    showDialog(
      context: context,
      builder: (ctx) => AlertDialog(
        backgroundColor: CfColors.surfaceRaised,
        shape: const RoundedRectangleBorder(
          borderRadius: CfRadius.bLg,
        ),
        title: const Row(
          children: [
            Icon(LucideIcons.shieldAlert, color: CfColors.warning, size: 22),
            SizedBox(width: 8),
            Text('Persetujuan Privasi Cloud AI', style: TextStyle(color: CfColors.textPrimary, fontSize: 16)),
          ],
        ),
        content: const SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(
                'Ketentuan Google Gemini Developer API (Paket Gratis):',
                style: TextStyle(fontWeight: FontWeight.bold, color: CfColors.textPrimary, fontSize: 13),
              ),
              SizedBox(height: 8),
              Text(
                '• Data teks transkrip ucapan dan brief klip dapat digunakan Google untuk perbaikan kualitas model.\n'
                '• File video asli, audio mentah, dan data pribadi TIDAK PERNAH dikirim ke cloud (100% diproses lokal di PC Anda).\n'
                '• Jika tidak setuju, sistem akan otomatis tetap berjalan offline 100% menggunakan model lokal Qwen dan Rule-Based.',
                style: TextStyle(color: CfColors.textSecondary, fontSize: 12, height: 1.4),
              ),
            ],
          ),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(ctx),
            child: const Text('Batal', style: TextStyle(color: CfColors.textTertiary)),
          ),
          ElevatedButton(
            style: ElevatedButton.styleFrom(backgroundColor: CfColors.brand),
            onPressed: () async {
              Navigator.pop(ctx);
              await updateAiSettings(ref, {
                'billing_tier': status['billing_tier'] ?? 'free',
                'allow_paid_models': status['allow_paid_models'] ?? false,
                'redact_pii': status['redact_pii'] ?? true,
                'consent_free_tier': true,
              });
            },
            child: const Text('Saya Setuju & Aktifkan Cloud AI', style: TextStyle(color: CfColors.onAccent)),
          ),
        ],
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final aiAsync = ref.watch(aiStatusProvider);
    final status = aiAsync.value ?? {};

    final hasApiKey = status['has_api_key'] == true;
    final keyLast4 = status['key_last4'] as String?;
    final cloudEnabled = status['cloud_enabled'] == true;
    final billingTier = (status['billing_tier'] as String?) ?? 'free';
    final allowPaid = status['allow_paid_models'] == true;
    final consentFree = status['consent_free_tier'] == true;
    final redactPii = status['redact_pii'] ?? true;
    final warnings = (status['warnings'] as List<dynamic>?)?.map((e) => e.toString()).toList() ?? [];

    return Material(
      color: CfColors.surfaceRaised,
      borderRadius: CfRadius.bLg,
      child: Container(
        padding: const EdgeInsets.all(CfSpace.s4),
        decoration: BoxDecoration(
          borderRadius: CfRadius.bLg,
          border: Border.all(color: CfColors.border),
        ),
        child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          // Header
          Row(
            children: [
              const Icon(LucideIcons.sparkles, color: CfColors.brand, size: 20),
              const SizedBox(width: 8),
              const Expanded(
                child: Text(
                  'AI Creative Director (Gemini v3.0)',
                  style: TextStyle(
                    color: CfColors.textPrimary,
                    fontSize: 15,
                    fontWeight: FontWeight.bold,
                  ),
                ),
              ),
              Container(
                padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
                decoration: BoxDecoration(
                  color: cloudEnabled ? Colors.green.withValues(alpha: 0.15) : Colors.orange.withValues(alpha: 0.15),
                  borderRadius: CfRadius.bPill,
                  border: Border.all(
                    color: cloudEnabled ? Colors.greenAccent : Colors.orangeAccent,
                    width: 0.5,
                  ),
                ),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Icon(
                      cloudEnabled ? LucideIcons.cloud : LucideIcons.laptop,
                      color: cloudEnabled ? Colors.greenAccent : Colors.orangeAccent,
                      size: 13,
                    ),
                    const SizedBox(width: 4),
                    Text(
                      cloudEnabled ? 'Cloud Aktif' : 'Lokal / Offline',
                      style: TextStyle(
                        color: cloudEnabled ? Colors.greenAccent : Colors.orangeAccent,
                        fontSize: 11,
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                  ],
                ),
              ),
            ],
          ),
          const SizedBox(height: CfSpace.s3),

          // Peringatan jika ada
          if (warnings.isNotEmpty)
            Container(
              margin: const EdgeInsets.only(bottom: CfSpace.s3),
              padding: const EdgeInsets.all(CfSpace.s3),
              decoration: BoxDecoration(
                color: Colors.amber.withValues(alpha: 0.1),
                borderRadius: CfRadius.bMd,
                border: Border.all(color: Colors.amber.withValues(alpha: 0.3)),
              ),
              child: Row(
                children: [
                  const Icon(LucideIcons.alertCircle, color: Colors.amber, size: 18),
                  const SizedBox(width: 8),
                  Expanded(
                    child: Text(
                      warnings.first,
                      style: const TextStyle(color: Colors.amber, fontSize: 12),
                    ),
                  ),
                ],
              ),
            ),

          // Input API Key
          const Text(
            'Google Gemini API Key (Aman di OS Keyring):',
            style: TextStyle(color: CfColors.textSecondary, fontSize: 12, fontWeight: FontWeight.w500),
          ),
          const SizedBox(height: 6),
          Row(
            children: [
              Expanded(
                child: TextField(
                  controller: _keyController,
                  obscureText: _obscureKey,
                  style: const TextStyle(color: CfColors.textPrimary, fontSize: 13),
                  decoration: InputDecoration(
                    hintText: hasApiKey
                        ? 'Tersimpan aman ($keyLast4)'
                        : 'Masukkan kunci Gemini API Anda...',
                    hintStyle: const TextStyle(color: CfColors.textTertiary, fontSize: 12),
                    filled: true,
                    fillColor: CfColors.surface,
                    contentPadding: const EdgeInsets.symmetric(horizontal: 12, vertical: 10),
                    border: const OutlineInputBorder(
                      borderRadius: CfRadius.bMd,
                      borderSide: BorderSide(color: CfColors.border),
                    ),
                    enabledBorder: const OutlineInputBorder(
                      borderRadius: CfRadius.bMd,
                      borderSide: BorderSide(color: CfColors.border),
                    ),
                    suffixIcon: IconButton(
                      icon: Icon(
                        _obscureKey ? LucideIcons.eyeOff : LucideIcons.eye,
                        color: CfColors.textTertiary,
                        size: 16,
                      ),
                      onPressed: () => setState(() => _obscureKey = !_obscureKey),
                    ),
                  ),
                ),
              ),
              const SizedBox(width: 8),
              ElevatedButton.icon(
                style: ElevatedButton.styleFrom(
                  backgroundColor: CfColors.brand,
                  padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 12),
                  shape: const RoundedRectangleBorder(borderRadius: CfRadius.bMd),
                ),
                onPressed: _isSavingKey ? null : _handleSaveKey,
                icon: const Icon(LucideIcons.save, size: 15, color: CfColors.onAccent),
                label: Text(
                  _isSavingKey ? '...' : 'Simpan',
                  style: const TextStyle(color: CfColors.onAccent, fontWeight: FontWeight.bold, fontSize: 12),
                ),
              ),
              const SizedBox(width: 6),
              OutlinedButton.icon(
                style: OutlinedButton.styleFrom(
                  padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 12),
                  shape: const RoundedRectangleBorder(borderRadius: CfRadius.bMd),
                  side: const BorderSide(color: CfColors.border),
                ),
                onPressed: (_isTestingKey || !hasApiKey) ? null : _handleTestConnection,
                icon: const Icon(LucideIcons.playCircle, size: 15, color: CfColors.brand),
                label: Text(
                  _isTestingKey ? 'Menguji...' : 'Uji Koneksi',
                  style: const TextStyle(color: CfColors.textPrimary, fontSize: 12),
                ),
              ),
            ],
          ),

          // Pesan Hasil Uji Koneksi
          if (_testMessage != null) ...[
            const SizedBox(height: 8),
            Container(
              padding: const EdgeInsets.all(8),
              decoration: BoxDecoration(
                color: _testSuccess == true
                    ? Colors.green.withValues(alpha: 0.1)
                    : Colors.red.withValues(alpha: 0.1),
                borderRadius: CfRadius.bSm,
                border: Border.all(
                  color: _testSuccess == true ? Colors.greenAccent : Colors.redAccent,
                  width: 0.5,
                ),
              ),
              child: Text(
                _testMessage!,
                style: TextStyle(
                  color: _testSuccess == true ? Colors.greenAccent : Colors.redAccent,
                  fontSize: 11,
                ),
              ),
            ),
          ],

          const SizedBox(height: CfSpace.s4),
          const Divider(color: CfColors.border, height: 1),
          const SizedBox(height: CfSpace.s3),

          // Pengaturan Paket & Privasi
          Row(
            children: [
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    const Text('Paket Akun AI:', style: TextStyle(color: CfColors.textPrimary, fontSize: 13, fontWeight: FontWeight.w600)),
                    Text(
                      billingTier == 'free' ? 'Paket Gratis (Free Tier)' : 'Paket Berbayar (Pay-As-You-Go)',
                      style: const TextStyle(color: CfColors.textTertiary, fontSize: 11),
                    ),
                  ],
                ),
              ),
              DropdownButton<String>(
                value: billingTier,
                dropdownColor: CfColors.surfaceRaised,
                style: const TextStyle(color: CfColors.textPrimary, fontSize: 12),
                items: const [
                  DropdownMenuItem(value: 'free', child: Text('Gratis (Free Tier)')),
                  DropdownMenuItem(value: 'paid', child: Text('Berbayar (Pay-As-You-Go)')),
                ],
                onChanged: (val) {
                  if (val != null) {
                    updateAiSettings(ref, {
                      'billing_tier': val,
                      'allow_paid_models': allowPaid,
                      'redact_pii': redactPii,
                      'consent_free_tier': consentFree,
                    });
                  }
                },
              ),
            ],
          ),

          // Persetujuan Privasi (khusus free tier)
          if (billingTier == 'free') ...[
            const SizedBox(height: 8),
            Row(
              children: [
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      const Text('Persetujuan Privasi Google AI:', style: TextStyle(color: CfColors.textPrimary, fontSize: 12)),
                      Text(
                        consentFree ? 'Persetujuan aktif (Cloud AI diizinkan)' : 'Belum disetujui (Cloud AI nonaktif)',
                        style: TextStyle(color: consentFree ? Colors.greenAccent : Colors.orangeAccent, fontSize: 11),
                      ),
                    ],
                  ),
                ),
                TextButton(
                  onPressed: () => _showConsentDialog(context, status),
                  child: Text(
                    consentFree ? 'Lihat Persetujuan' : 'Beri Persetujuan',
                    style: const TextStyle(color: CfColors.brand, fontSize: 12),
                  ),
                ),
              ],
            ),
          ],

          const SizedBox(height: 8),
          // Saklar Redaksi PII
          SwitchListTile(
            contentPadding: EdgeInsets.zero,
            dense: true,
            title: const Text('Redaksi Data Pribadi (PII)', style: TextStyle(color: CfColors.textPrimary, fontSize: 12)),
            subtitle: const Text('Samarkan nomor telepon, rekening, dan email sebelum dikirim ke AI', style: TextStyle(color: CfColors.textTertiary, fontSize: 11)),
            value: redactPii,
            activeThumbColor: CfColors.brand,
            onChanged: (val) {
              updateAiSettings(ref, {
                'billing_tier': billingTier,
                'allow_paid_models': allowPaid,
                'redact_pii': val,
                'consent_free_tier': consentFree,
              });
            },
          ),

          // Saklar Model Berbayar
          SwitchListTile(
            contentPadding: EdgeInsets.zero,
            dense: true,
            title: const Text('Izinkan Model Berbayar (Tier Premium)', style: TextStyle(color: CfColors.textPrimary, fontSize: 12)),
            subtitle: const Text('Hanya aktif bila akun Google AI Anda telah dipasang kartu kredit', style: TextStyle(color: CfColors.textTertiary, fontSize: 11)),
            value: allowPaid,
            activeThumbColor: CfColors.brand,
            onChanged: billingTier == 'paid'
                ? (val) {
                    updateAiSettings(ref, {
                      'billing_tier': billingTier,
                      'allow_paid_models': val,
                      'redact_pii': redactPii,
                      'consent_free_tier': consentFree,
                    });
                  }
                : null,
          ),

          const SizedBox(height: CfSpace.s3),
          const Divider(color: CfColors.border, height: 1),
          const SizedBox(height: CfSpace.s3),

          // Rantai Fallback & Model Aktif
          const Text('Rantai Fallback Cerdas (Otomatis):', style: TextStyle(color: CfColors.textPrimary, fontSize: 12, fontWeight: FontWeight.bold)),
          const SizedBox(height: 6),
          const Text(
            '• Sutradara Utama: Cloud Primary ➔ Cloud Fallback ➔ Lite / Gemma ➔ Qwen Lokal ➔ Rule-Based\n'
            '• Sutradara Cepat: Cloud Fast ➔ Cloud Fallback ➔ Qwen Lokal ➔ Rule-Based',
            style: TextStyle(color: CfColors.textTertiary, fontSize: 11, height: 1.4),
          ),
        ],
      ),
      ),
    );
  }
}
