// Layar Pengaturan & Kesehatan Sistem (System Health / Doctor).
// Disinkronkan langsung dengan konfigurasi nyata backend ClipForge.

import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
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
    final services = health['services'] as Map<String, dynamic>?;
    final isHealthLoading = healthAsync.isLoading && !healthAsync.hasValue;

    (IconData, CfStatusType, String) resolveServiceState(
      String key, {
      required String onlineSubtitle,
      required String offlineSubtitle,
    }) {
      if (isHealthLoading) {
        return (LucideIcons.loader, CfStatusType.queued, 'Memeriksa status...');
      }
      if (!isApiOnline) {
        return (
          LucideIcons.alertCircle,
          CfStatusType.failed,
          'Tidak dapat diperiksa (Backend API offline)',
        );
      }
      final entry = services?[key] as Map<String, dynamic>?;
      if (entry == null) {
        return (
          LucideIcons.helpCircle,
          CfStatusType.warning,
          '$onlineSubtitle · status belum tersedia',
        );
      }
      final ok = entry['ok'] == true;
      return ok
          ? (LucideIcons.checkCircle, CfStatusType.done, onlineSubtitle)
          : (LucideIcons.alertCircle, CfStatusType.failed, offlineSubtitle);
    }

    final pgState = resolveServiceState(
      'postgres',
      onlineSubtitle: 'Database clipforge aktif',
      offlineSubtitle: 'Database PostgreSQL tidak merespons',
    );
    final ollamaState = resolveServiceState(
      'ollama',
      onlineSubtitle: 'Model $ollamaModel aktif di $ollamaUrl',
      offlineSubtitle: 'Ollama tidak merespons di $ollamaUrl',
    );
    final sidecarState = resolveServiceState(
      'sidecar',
      onlineSubtitle: 'Transkripsi audio aktif di $sidecarUrl',
      offlineSubtitle: 'Python ML Sidecar tidak merespons di $sidecarUrl',
    );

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
              ref.invalidate(aiStatusProvider);
              ref.invalidate(aiUsageProvider);
            },
          ),
        ],
      ),
      body: SafeArea(
        child: Center(
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 960),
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
                          onPressed: () {
                            ScaffoldMessenger.of(context).showSnackBar(
                              const SnackBar(
                                backgroundColor: CfColors.surfaceHigh,
                                content: Text(
                                  'OAuth YouTube Shorts memerlukan konfigurasi YouTube Client ID pada backend.',
                                ),
                                duration: Duration(seconds: 3),
                              ),
                            );
                          },
                          child: const Text('Hubungkan', style: TextStyle(color: CfColors.brand)),
                        ),
                ),
                _SettingsTile(
                  icon: LucideIcons.video,
                  title: 'TikTok Account',
                  subtitle: 'Belum terhubung',
                  trailing: TextButton(
                    onPressed: () {
                      ScaffoldMessenger.of(context).showSnackBar(
                        const SnackBar(
                          backgroundColor: CfColors.surfaceHigh,
                          content: Text(
                            'Integrasi unggah langsung TikTok segera hadir; gunakan Export MP4 9:16 di Editor.',
                          ),
                          duration: Duration(seconds: 3),
                        ),
                      );
                    },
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

            // 2b. Profil Performa & Akselerasi Hardware (PRD Phase 5)
            _HardwareProfileSection(health: health, ref: ref),
            const SizedBox(height: CfSpace.s4),

            // 3. Status Kesehatan Sistem (Doctor Check)
            _SettingsGroup(
              title: 'Kesehatan Sistem Backend (Doctor)',
              children: [
                _SettingsTile(
                  icon: isApiOnline ? LucideIcons.checkCircle : LucideIcons.alertCircle,
                  iconColor: isApiOnline ? CfColors.brand : CfColors.error,
                  title: 'Backend API ClipForge',
                  subtitle: isApiOnline
                      ? 'Online (v$apiVersion) di port 3000'
                      : 'Offline atau tidak terhubung',
                  trailing: CfChip.status(
                    statusType: isApiOnline ? CfStatusType.done : CfStatusType.failed,
                  ),
                ),
                _SettingsTile(
                  icon: pgState.$1,
                  iconColor: pgState.$2 == CfStatusType.failed ? CfColors.error : CfColors.brand,
                  title: 'PostgreSQL Database',
                  subtitle: pgState.$3,
                  trailing: CfChip.status(statusType: pgState.$2),
                ),
                _SettingsTile(
                  icon: ollamaState.$1,
                  iconColor: ollamaState.$2 == CfStatusType.failed ? CfColors.error : CfColors.brand,
                  title: 'Ollama Engine',
                  subtitle: ollamaState.$3,
                  trailing: CfChip.status(statusType: ollamaState.$2),
                ),
                _SettingsTile(
                  icon: sidecarState.$1,
                  iconColor: sidecarState.$2 == CfStatusType.failed ? CfColors.error : CfColors.brand,
                  title: 'Python ML Sidecar',
                  subtitle: sidecarState.$3,
                  trailing: CfChip.status(statusType: sidecarState.$2),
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
                  title: 'Tema Gelap (Dark Studio)',
                  subtitle: 'Latar gelap #0C0C0C dengan aksen teal #2FD3B7',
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
    this.iconColor,
  });

  final IconData icon;
  final String title;
  final String subtitle;
  final Widget? trailing;
  final Color? iconColor;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: CfSpace.s2),
      child: Row(
        children: [
          Icon(icon, size: 20, color: iconColor ?? CfColors.brand),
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

class _HardwareProfileSection extends StatefulWidget {
  const _HardwareProfileSection({
    required this.health,
    required this.ref,
  });

  final Map<String, dynamic> health;
  final WidgetRef ref;

  @override
  State<_HardwareProfileSection> createState() => _HardwareProfileSectionState();
}

class _HardwareProfileSectionState extends State<_HardwareProfileSection> {
  String? _updatingProfile;
  bool _openingDiagnostics = false;

  Future<void> _selectProfile(String value, String label) async {
    if (_updatingProfile != null) return;
    setState(() => _updatingProfile = value);
    final messenger = ScaffoldMessenger.of(context);
    try {
      final res = await setPerformanceProfile(widget.ref, value);
      if (!mounted) return;
      if (res != null) {
        messenger.showSnackBar(
          SnackBar(
            backgroundColor: CfColors.surfaceHigh,
            content: Text('Profil hardware diubah ke $label.'),
            duration: const Duration(seconds: 2),
          ),
        );
      } else {
        messenger.showSnackBar(
          const SnackBar(
            backgroundColor: CfColors.error,
            content: Text('Gagal mengubah profil performa di backend.'),
            duration: Duration(seconds: 4),
          ),
        );
      }
    } finally {
      if (mounted) setState(() => _updatingProfile = null);
    }
  }

  @override
  Widget build(BuildContext context) {
    final health = widget.health;
    final hw = (health['hardware'] as Map<String, dynamic>?) ?? const {};
    final storage = (health['storage'] as Map<String, dynamic>?) ?? const {};
    final pressure =
        (health['resource_pressure'] as Map<String, dynamic>?) ?? const {};
    final pressureLevel =
        (pressure['pressure'] ?? pressure['level'])?.toString() ?? 'normal';
    final freeRamMb =
        ((pressure['ram_available_mb'] ?? pressure['free_ram_mb']) as num?)
                ?.toInt() ??
            0;
    final freeDiskMb =
        ((pressure['disk_free_mb'] ?? pressure['free_disk_mb']) as num?)
                ?.toInt() ??
            0;
    final cpuPct = (pressure['cpu_used_pct'] as num?)?.toInt();
    final vramUsedMb = (pressure['vram_used_mb'] as num?)?.toInt() ?? 0;
    final vramTotalSnapMb = (pressure['vram_total_mb'] as num?)?.toInt() ?? 0;
    final activeFfmpeg =
        (pressure['active_ffmpeg_processes'] as num?)?.toInt() ?? 0;
    final queueDepth = (pressure['queue_depth'] as num?)?.toInt() ?? 0;
    final detected = hw['profile']?.toString() ?? 'balanced';
    final effective = hw['effective_profile']?.toString() ?? detected;
    final overrideVal = hw['override']?.toString() ?? 'auto';
    final gpuName = hw['gpu_name']?.toString() ?? 'Terdeteksi otomatis / CPU';
    final cpuThreads = hw['cpu_threads']?.toString() ?? '-';
    final ramMb = (hw['ram_mb'] as num?)?.toInt() ?? 0;
    final vramMb = (hw['vram_mb'] as num?)?.toInt() ?? 0;
    final maxJobs = hw['max_concurrent_ffmpeg']?.toString() ?? '-';
    final nvenc = hw['nvenc']?.toString() ?? 'unknown';
    final qsv = hw['qsv']?.toString() ?? 'unknown';
    final amf = hw['amf']?.toString() ?? 'unknown';
    final previewsMb = (((storage['previews_bytes'] as num?)?.toDouble() ?? 0) / (1024 * 1024)).toStringAsFixed(0);
    final mattesMb = (((storage['mattes_bytes'] as num?)?.toDouble() ?? 0) / (1024 * 1024)).toStringAsFixed(0);

    const choices = <(String, String)>[
      ('auto', 'Auto'),
      ('low', 'Low (Hemat)'),
      ('balanced', 'Balanced'),
      ('high', 'High'),
    ];

    return _SettingsGroup(
      title: 'Profil Performa & Akselerasi Hardware',
      children: [
        _SettingsTile(
          icon: LucideIcons.cpu,
          title: 'Profil Aktif: ${effective.toUpperCase()}',
          subtitle: 'Terdeteksi: $detected · CPU $cpuThreads thread · '
              'RAM ${ramMb > 0 ? '${(ramMb / 1024).toStringAsFixed(1)} GB' : '-'} · '
              'Batas FFmpeg: $maxJobs job',
        ),
        _SettingsTile(
          icon: LucideIcons.activity,
          title: 'Tekanan Resource: ${pressureLevel.toUpperCase()}',
          subtitle: freeRamMb > 0 || freeDiskMb > 0
              ? 'RAM bebas: $freeRamMb MB · Disk bebas: ${(freeDiskMb / 1024).toStringAsFixed(1)} GB'
                  '${cpuPct != null ? ' · CPU $cpuPct%' : ''}'
                  '${vramTotalSnapMb > 0 ? ' · VRAM $vramUsedMb/$vramTotalSnapMb MB' : ''}'
                  '${activeFfmpeg > 0 || queueDepth > 0 ? ' · FFmpeg aktif: $activeFfmpeg (antre $queueDepth)' : ''}'
              : 'Pemantauan CPU, RAM, VRAM & disk aktif di background',
        ),
        _SettingsTile(
          icon: LucideIcons.monitor,
          title: gpuName,
          subtitle: 'VRAM ${vramMb > 0 ? '$vramMb MB' : 'Auto'} · '
              'NVENC: $nvenc · QSV: $qsv · AMF: $amf',
        ),
        _SettingsTile(
          icon: LucideIcons.database,
          title: 'Cache Sementara Disk (Terikat LRU)',
          subtitle: 'Previews: $previewsMb MB · Mattes: $mattesMb MB (media sumber aman)',
        ),
        const SizedBox(height: CfSpace.s2),
        Wrap(
          spacing: 8,
          runSpacing: 6,
          children: [
            for (final (value, label) in choices)
              ChoiceChip(
                avatar: _updatingProfile == value
                    ? const SizedBox(
                        width: 12,
                        height: 12,
                        child: CircularProgressIndicator(strokeWidth: 2, color: CfColors.brand),
                      )
                    : null,
                label: Text(label, style: const TextStyle(fontSize: 11.5)),
                selected: overrideVal == value,
                selectedColor: CfColors.brand.withValues(alpha: 0.25),
                side: BorderSide(
                  color: overrideVal == value ? CfColors.brand : CfColors.border,
                ),
                onSelected: _updatingProfile == null
                    ? (_) => _selectProfile(value, label)
                    : null,
              ),
          ],
        ),
        const SizedBox(height: CfSpace.s3),
        Align(
          alignment: Alignment.centerLeft,
          child: OutlinedButton.icon(
            icon: _openingDiagnostics
                ? const SizedBox(
                    width: 14,
                    height: 14,
                    child: CircularProgressIndicator(strokeWidth: 2, color: CfColors.brand),
                  )
                : const Icon(LucideIcons.fileCode, size: 14),
            label: Text(
              _openingDiagnostics
                  ? 'Mengambil paket diagnostik…'
                  : 'Diagnostik Sistem & Paket Dukungan',
            ),
            style: OutlinedButton.styleFrom(
              foregroundColor: CfColors.textPrimary,
              side: const BorderSide(color: CfColors.border),
            ),
            onPressed: _openingDiagnostics
                ? null
                : () => _openDiagnosticsDialog(context, widget.ref),
          ),
        ),
      ],
    );
  }

  Future<void> _openDiagnosticsDialog(BuildContext context, WidgetRef ref) async {
    if (_openingDiagnostics) return;
    setState(() => _openingDiagnostics = true);
    Map<String, dynamic>? bundle;
    try {
      bundle = await fetchDiagnosticBundle(ref);
    } finally {
      if (mounted) setState(() => _openingDiagnostics = false);
    }
    if (!context.mounted) return;
    if (bundle == null) {
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(
          content: Text('Gagal mengambil paket diagnostik dari backend daemon.'),
          backgroundColor: CfColors.error,
        ),
      );
      return;
    }
    final pretty = const JsonEncoder.withIndent('  ').convert(bundle);
    await showDialog<void>(
      context: context,
      builder: (ctx) => AlertDialog(
        backgroundColor: CfColors.surface,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(14),
          side: const BorderSide(color: CfColors.border),
        ),
        title: const Text(
          'Paket Diagnostik Sistem (Ter-redaksi)',
          style: TextStyle(color: CfColors.textPrimary, fontSize: 15, fontWeight: FontWeight.w700),
        ),
        content: SizedBox(
          width: 540,
          height: 360,
          child: Container(
            padding: const EdgeInsets.all(10),
            decoration: BoxDecoration(
              color: CfColors.bg,
              borderRadius: BorderRadius.circular(8),
              border: Border.all(color: CfColors.border),
            ),
            child: SingleChildScrollView(
              child: SelectableText(
                pretty,
                style: const TextStyle(
                  color: CfColors.textSecondary,
                  fontSize: 11,
                  fontFamily: 'monospace',
                ),
              ),
            ),
          ),
        ),
        actions: [
          TextButton.icon(
            icon: const Icon(LucideIcons.copy, size: 14),
            label: const Text('Salin JSON'),
            onPressed: () async {
              await Clipboard.setData(ClipboardData(text: pretty));
              if (ctx.mounted) {
                ScaffoldMessenger.of(context).showSnackBar(
                  const SnackBar(content: Text('Paket diagnostik disalin ke clipboard')),
                );
              }
            },
          ),
          TextButton(
            onPressed: () => Navigator.pop(ctx),
            child: const Text('Tutup'),
          ),
        ],
      ),
    );
  }
}
