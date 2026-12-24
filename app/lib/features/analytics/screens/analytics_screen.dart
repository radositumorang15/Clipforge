// Layar Analytics Performa Klip YouTube Shorts & Feedback Loop.
// Disinkronkan dengan database PostgreSQL backend ClipForge.

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';
import '../../../core/models/clip.dart';
import '../../../core/providers/clipforge_providers.dart';
import '../../../core/theme/cf_colors.dart';
import '../../../core/theme/cf_radius.dart';
import '../../../core/theme/cf_space.dart';

class AnalyticsScreen extends ConsumerWidget {
  const AnalyticsScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final allClipsAsync = ref.watch(allClipsProvider);
    final sourcesAsync = ref.watch(sourcesProvider);
    final analyticsAsync = ref.watch(analyticsProvider);

    final clips = allClipsAsync.value ?? [];
    final sources = sourcesAsync.value ?? [];
    final analyticsData = analyticsAsync.value ?? {};

    final totalClips = analyticsData['total_clips'] ?? clips.length;
    final approvedClips = analyticsData['approved_clips'] ??
        clips.where((c) => c.status == ClipStatus.approved).length;
    final totalSources = analyticsData['total_sources'] ?? sources.length;
    final totalUploads = analyticsData['total_uploads'] ?? 0;

    return Scaffold(
      backgroundColor: CfColors.bg,
      appBar: AppBar(
        backgroundColor: CfColors.bg,
        elevation: 0,
        title: const Text(
          'Analytics & Metrik AI',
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
              ref.invalidate(allClipsProvider);
              ref.invalidate(sourcesProvider);
              ref.invalidate(analyticsProvider);
            },
          ),
        ],
      ),
      body: SafeArea(
        child: RefreshIndicator(
          color: CfColors.brand,
          backgroundColor: CfColors.surface,
          onRefresh: () async {
            ref.invalidate(allClipsProvider);
            ref.invalidate(sourcesProvider);
            ref.invalidate(analyticsProvider);
          },
          child: ListView(
            padding: const EdgeInsets.all(CfSpace.s4),
            children: [
              if (analyticsAsync.isLoading ||
                  allClipsAsync.isLoading ||
                  sourcesAsync.isLoading)
                const Padding(
                  padding: EdgeInsets.only(bottom: CfSpace.s3),
                  child: LinearProgressIndicator(
                    minHeight: 2,
                    color: CfColors.brand,
                    backgroundColor: CfColors.surfaceHigh,
                  ),
                ),
              if (analyticsAsync.hasError ||
                  allClipsAsync.hasError ||
                  sourcesAsync.hasError)
                Container(
                  margin: const EdgeInsets.only(bottom: CfSpace.s3),
                  padding: const EdgeInsets.symmetric(
                    horizontal: CfSpace.s3,
                    vertical: CfSpace.s2,
                  ),
                  decoration: BoxDecoration(
                    color: CfColors.error.withValues(alpha: 0.14),
                    borderRadius: CfRadius.bMd,
                    border: Border.all(
                      color: CfColors.error.withValues(alpha: 0.5),
                    ),
                  ),
                  child: Row(
                    children: [
                      const Icon(
                        LucideIcons.alertCircle,
                        size: 16,
                        color: CfColors.error,
                      ),
                      const SizedBox(width: CfSpace.s2),
                      const Expanded(
                        child: Text(
                          'Gagal memuat sebagian data analytics dari backend.',
                          style: TextStyle(
                            color: CfColors.textPrimary,
                            fontSize: 12,
                          ),
                        ),
                      ),
                      TextButton(
                        onPressed: () {
                          ref.invalidate(allClipsProvider);
                          ref.invalidate(sourcesProvider);
                          ref.invalidate(analyticsProvider);
                        },
                        child: const Text('Coba lagi'),
                      ),
                    ],
                  ),
                ),
              // Kartu Ringkasan Metrik Nyata dari Database
              Row(
                children: [
                  Expanded(
                    child: _MetricCard(
                      title: 'Total Klip AI',
                      value: '$totalClips',
                      changeText: 'dari $totalSources video sumber',
                      icon: LucideIcons.film,
                    ),
                  ),
                  const SizedBox(width: CfSpace.s3),
                  Expanded(
                    child: _MetricCard(
                      title: 'Klip Disetujui',
                      value: '$approvedClips',
                      changeText: 'siap untuk dirender/upload',
                      icon: LucideIcons.checkCircle2,
                    ),
                  ),
                ],
              ),
              const SizedBox(height: CfSpace.s3),
              _MetricCard(
                title: 'Status Upload YouTube',
                value: '$totalUploads Terunggah',
                changeText: 'Hubungkan YouTube di Pengaturan',
                icon: LucideIcons.video,
              ),
              const SizedBox(height: CfSpace.s5),

              // Card Rekomendasi Bobot Scoring (Feedback Loop Nyata)
              Container(
                decoration: BoxDecoration(
                  color: CfColors.surface,
                  borderRadius: CfRadius.bLg,
                  border: Border.all(color: CfColors.border),
                ),
                padding: const EdgeInsets.all(CfSpace.s4),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Row(
                      children: const [
                        Icon(LucideIcons.sparkles, size: 16, color: CfColors.brand),
                        SizedBox(width: CfSpace.s2),
                        Text(
                          'Feedback Loop & Model AI',
                          style: TextStyle(
                            color: CfColors.textPrimary,
                            fontSize: 14,
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                      ],
                    ),
                    const SizedBox(height: CfSpace.s2),
                    Text(
                      'Mesin inferensi Ollama Qwen dan Faster-Whisper aktif mengevaluasi retensi dan skor hook. Total $totalClips klip kandidat tersimpan di database PostgreSQL.',
                      style: const TextStyle(
                        color: CfColors.textSecondary,
                        fontSize: 12,
                      ),
                    ),
                  ],
                ),
              ),
              const SizedBox(height: CfSpace.s5),

              const Text(
                'Klip AI di Database PostgreSQL',
                style: TextStyle(
                  color: CfColors.textPrimary,
                  fontSize: 15,
                  fontWeight: FontWeight.w600,
                ),
              ),
              const SizedBox(height: CfSpace.s3),

              if (clips.isEmpty)
                Container(
                  padding: const EdgeInsets.all(CfSpace.s5),
                  decoration: BoxDecoration(
                    color: CfColors.surface,
                    borderRadius: CfRadius.bLg,
                    border: Border.all(color: CfColors.border),
                  ),
                  child: Center(
                    child: Column(
                      children: [
                        const Icon(LucideIcons.scissors, size: 32, color: CfColors.textTertiary),
                        const SizedBox(height: CfSpace.s2),
                        const Text(
                          'Belum Ada Klip Tersimpan',
                          style: TextStyle(color: CfColors.textPrimary, fontWeight: FontWeight.w600),
                        ),
                        const SizedBox(height: CfSpace.s1),
                        const Text(
                          'Impor video di Studio untuk mulai membuat klip Shorts AI.',
                          style: TextStyle(color: CfColors.textSecondary, fontSize: 12),
                          textAlign: TextAlign.center,
                        ),
                      ],
                    ),
                  ),
                )
              else
                for (final clip in clips) ...[
                  _ClipPerformanceTile(
                    clip: clip,
                    onTap: () {
                      ref.read(activeSourceIdProvider.notifier).setSourceId(clip.sourceId);
                      ref.read(selectedClipIdProvider.notifier).select(clip.id);
                      context.go('/review');
                    },
                  ),
                  const SizedBox(height: CfSpace.s2),
                ],
            ],
          ),
        ),
      ),
    );
  }
}

class _MetricCard extends StatelessWidget {
  const _MetricCard({
    required this.title,
    required this.value,
    required this.changeText,
    required this.icon,
  });

  final String title;
  final String value;
  final String changeText;
  final IconData icon;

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
          Row(
            mainAxisAlignment: MainAxisAlignment.spaceBetween,
            children: [
              Text(
                title,
                style: const TextStyle(
                  color: CfColors.textSecondary,
                  fontSize: 12,
                ),
              ),
              Icon(icon, size: 16, color: CfColors.brand),
            ],
          ),
          const SizedBox(height: CfSpace.s2),
          Text(
            value,
            style: const TextStyle(
              color: CfColors.textPrimary,
              fontSize: 20,
              fontWeight: FontWeight.bold,
              fontFamily: 'monospace',
            ),
          ),
          const SizedBox(height: 2),
          Text(
            changeText,
            style: const TextStyle(
              color: CfColors.brand,
              fontSize: 11,
            ),
          ),
        ],
      ),
    );
  }
}

class _ClipPerformanceTile extends StatelessWidget {
  const _ClipPerformanceTile({
    required this.clip,
    required this.onTap,
  });

  final Clip clip;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final shortId = clip.id.length > 8 ? clip.id.substring(0, 8) : clip.id;
    final title = clip.title ?? clip.hookHeadline ?? 'Klip #$shortId';
    final scoreStr = (clip.compositeScore ?? 0.0).toStringAsFixed(2);
    final statusStr = clip.status.name.toUpperCase();

    return InkWell(
      onTap: onTap,
      borderRadius: CfRadius.bMd,
      child: Container(
        padding: const EdgeInsets.all(CfSpace.s3),
        decoration: BoxDecoration(
          color: CfColors.surface,
          borderRadius: CfRadius.bMd,
          border: Border.all(color: CfColors.border),
        ),
        child: Row(
          children: [
            Container(
              width: 40,
              height: 40,
              decoration: BoxDecoration(
                color: CfColors.surfaceRaised,
                borderRadius: CfRadius.bSm,
              ),
              child: const Center(
                child: Icon(LucideIcons.play, size: 16, color: CfColors.brand),
              ),
            ),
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
                      fontWeight: FontWeight.w600,
                    ),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                  ),
                  const SizedBox(height: 2),
                  Text(
                    'Skor AI: $scoreStr · $statusStr · ${clip.durationLabel}',
                    style: const TextStyle(
                      color: CfColors.textTertiary,
                      fontSize: 11,
                      fontFamily: 'monospace',
                    ),
                  ),
                ],
              ),
            ),
            const Icon(LucideIcons.chevronRight, size: 16, color: CfColors.textTertiary),
          ],
        ),
      ),
    );
  }
}

