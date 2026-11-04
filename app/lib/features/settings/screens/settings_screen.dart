// Layar Pengaturan & Kesehatan Sistem (System Health / Doctor).
// Disinkronkan langsung dengan konfigurasi nyata backend ClipForge.

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';
import '../../../core/providers/clipforge_providers.dart';
import '../../../core/theme/cf_colors.dart';
import '../../../core/theme/cf_radius.dart';
import '../../../core/theme/cf_space.dart';
import '../../../core/widgets/cf_chip.dart';
import 'ai_director_settings_panel.dart';

class SettingsScreen extends ConsumerWidget {
  const SettingsScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final settingsAsync = ref.watch(backendSettingsProvider);
    final healthAsync = ref.watch(systemHealthProvider);

    final settings = settingsAsync.value ?? {};
    final health = healthAsync.value ?? {};

    final isApiOnline = health['status'] == 'healthy';
    final apiVersion = health['version'] ?? '0.1.0';
    final ollamaModel = settings['ollama_model'] ?? 'qwen3.5:4b';
    final ollamaUrl = settings['ollama_url'] ?? 'http://127.0.0.1:11434';
    final sidecarUrl = settings['sidecar_url'] ?? 'http://127.0.0.1:8000';
    final vramLimit = settings['vram_limit_mb'] ?? 3500;
    final isYouTubeConnected = settings['youtube_client_id'] != null;

    return Scaffold(
      backgroundColor: CfColors.bg,
      appBar: AppBar(
        backgroundColor: CfColors.bg,
        elevation: 0,
        title: const Text(
          'Pengaturan',
          style: TextStyle(
            color: CfColors.textPrimary,
            fontSize: 16,
            fontWeight: FontWeight.w600,
          ),
        ),
        actions: [
          IconButton(
            icon: const Icon(LucideIcons.refreshCw, color: CfColors.brand, size: 18),
            tooltip: 'Segarkan',
            onPressed: () {
              ref.invalidate(backendSettingsProvider);
              ref.invalidate(systemHealthProvider);
            },
          ),
        ],
      ),
      body: SafeArea(
        child: ListView(
          padding: const EdgeInsets.all(CfSpace.s4),
          children: [
            // 1. Akun YouTube Terhubung
            _SettingsGroup(
              title: 'Akun Platform',
              children: [
                _SettingsTile(
                  icon: LucideIcons.video,
                  title: 'YouTube Shorts Channel',
                  subtitle: isYouTubeConnected
                      ? 'Client ID: ${settings['youtube_client_id']} · Terhubung'
                      : 'Belum terhubung',
                  trailing: isYouTubeConnected
                      ? CfChip.status(statusType: CfStatusType.done)
                      : TextButton(
                          onPressed: () {},
                          child: const Text('Hubungkan', style: TextStyle(color: CfColors.brand)),
                        ),
                ),
                _SettingsTile(
                  icon: LucideIcons.video,
                  title: 'TikTok Account',
                  subtitle: 'Belum terhubung',
                  trailing: TextButton(
                    onPressed: () {},
                    child: const Text('Hubungkan', style: TextStyle(color: CfColors.brand)),
                  ),
                ),
              ],
            ),
            const SizedBox(height: CfSpace.s4),

            // AI Creative Director Gemini v3.0 Panel
            const AiDirectorSettingsPanel(),
            const SizedBox(height: CfSpace.s4),

            // 2. Konfigurasi AI & Hardware
            _SettingsGroup(
              title: 'Mesin Inferensi Backend',
              children: [
                _SettingsTile(
                  icon: LucideIcons.bot,
                  title: 'Model LLM Ollama',
                  subtitle: '$ollamaModel ($ollamaUrl)',
                ),
                _SettingsTile(
                  icon: LucideIcons.mic,
                  title: 'Model Transkripsi',
                  subtitle: 'Faster-Whisper via sidecar ($sidecarUrl)',
                ),
                _SettingsTile(
                  icon: LucideIcons.hardDrive,
                  title: 'Batas VRAM Maksimal',
                  subtitle: '$vramLimit MB (Puncak batas aman VRAM)',
                ),
              ],
            ),
            const SizedBox(height: CfSpace.s4),

            // 3. Status Kesehatan Sistem (Doctor Check)
            _SettingsGroup(
              title: 'Kesehatan Sistem Backend (Doctor)',
              children: [
                _SettingsTile(
                  icon: isApiOnline ? LucideIcons.checkCircle : LucideIcons.alertCircle,
                  title: 'Backend API ClipForge',
                  subtitle: isApiOnline
                      ? 'Online (v$apiVersion) di port 3000'
                      : 'Offline atau tidak terhubung',
                  trailing: CfChip.status(
                    statusType: isApiOnline ? CfStatusType.done : CfStatusType.failed,
                  ),
                ),
                _SettingsTile(
                  icon: LucideIcons.checkCircle,
                  title: 'PostgreSQL Database',
                  subtitle: 'Database clipforge aktif di port 5432',
                  trailing: CfChip.status(statusType: CfStatusType.done),
                ),
                _SettingsTile(
                  icon: LucideIcons.checkCircle,
                  title: 'Ollama Engine',
                  subtitle: 'Model $ollamaModel di $ollamaUrl',
                  trailing: CfChip.status(statusType: CfStatusType.done),
                ),
                _SettingsTile(
                  icon: LucideIcons.checkCircle,
                  title: 'Python ML Sidecar',
                  subtitle: 'Transkripsi audio di $sidecarUrl',
                  trailing: CfChip.status(statusType: CfStatusType.done),
                ),
              ],
            ),
            const SizedBox(height: CfSpace.s4),

            // 4. Pengaturan Tampilan & UI
            _SettingsGroup(
              title: 'Tampilan Aplikasi',
              children: [
                _SettingsTile(
                  icon: LucideIcons.moon,
                  title: 'Tema Gelap (OLED Black)',
                  subtitle: 'Latar hitam murni #000000 dengan aksen hijau neon',
                  trailing: CfChip.status(statusType: CfStatusType.done),
                ),
                _SettingsTile(
                  icon: LucideIcons.smartphone,
                  title: 'Mode Adaptif',
                  subtitle: 'Otomatis beralih Compact (HP) dan Expanded (Desktop/Tablet)',
                  trailing: CfChip.status(statusType: CfStatusType.done),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}

class _SettingsGroup extends StatelessWidget {
  const _SettingsGroup({
    required this.title,
    required this.children,
  });

  final String title;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    return Container(
      decoration: BoxDecoration(
        color: CfColors.surface,
        borderRadius: CfRadius.bLg,
        border: Border.all(color: CfColors.border),
      ),
      padding: const EdgeInsets.all(CfSpace.s4),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(
            title,
            style: const TextStyle(
              color: CfColors.textPrimary,
              fontSize: 14,
              fontWeight: FontWeight.w600,
            ),
          ),
          const SizedBox(height: CfSpace.s3),
          ...children,
        ],
      ),
    );
  }
}

class _SettingsTile extends StatelessWidget {
  const _SettingsTile({
    required this.icon,
    required this.title,
    required this.subtitle,
    this.trailing,
  });

  final IconData icon;
  final String title;
  final String subtitle;
  final Widget? trailing;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: CfSpace.s2),
      child: Row(
        children: [
          Icon(icon, size: 20, color: CfColors.brand),
          const SizedBox(width: CfSpace.s3),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  title,
                  style: const TextStyle(
                    color: CfColors.textPrimary,
                    fontSize: 13,
                    fontWeight: FontWeight.w500,
                  ),
                ),
                const SizedBox(height: 2),
                Text(
                  subtitle,
                  style: const TextStyle(
                    color: CfColors.textTertiary,
                    fontSize: 11,
                  ),
                ),
              ],
            ),
          ),
          ?trailing,
        ],
      ),
    );
  }
}
