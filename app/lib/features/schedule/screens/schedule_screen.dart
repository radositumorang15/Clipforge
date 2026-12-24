// Layar Jadwal & Antrean Upload YouTube Shorts / TikTok.
// Lihat DESIGN.md §5.5 dan PRD Bagian 17.

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';
import '../../../core/models/clip.dart';
import '../../../core/providers/clipforge_providers.dart';
import '../../../core/theme/cf_colors.dart';
import '../../../core/theme/cf_radius.dart';
import '../../../core/theme/cf_space.dart';
import '../../../core/widgets/cf_chip.dart';

class ScheduleScreen extends ConsumerStatefulWidget {
  const ScheduleScreen({super.key});

  @override
  ConsumerState<ScheduleScreen> createState() => _ScheduleScreenState();
}

class _ScheduleScreenState extends ConsumerState<ScheduleScreen> {
  int _selectedFilterIndex = 0;

  final _filters = ['Semua', 'Antre', 'Disetujui', 'Selesai'];

  CfStatusType _mapStatus(ClipStatus status) {
    switch (status) {
      case ClipStatus.rendered:
      case ClipStatus.uploaded:
        return CfStatusType.done;
      case ClipStatus.approved:
      case ClipStatus.rendering:
      case ClipStatus.uploading:
        return CfStatusType.running;
      case ClipStatus.candidate:
        return CfStatusType.queued;
      case ClipStatus.rejected:
      case ClipStatus.failed:
        return CfStatusType.failed;
    }
  }

  @override
  Widget build(BuildContext context) {
    final scheduledClipsAsync = ref.watch(scheduledClipsProvider);

    return Scaffold(
      backgroundColor: CfColors.bg,
      appBar: AppBar(
        backgroundColor: CfColors.bg,
        elevation: 0,
        title: const Text(
          'Jadwal & Antrean Upload',
          style: TextStyle(
            color: CfColors.textPrimary,
            fontSize: 16,
            fontWeight: FontWeight.w600,
          ),
        ),
        actions: [
          IconButton(
            icon: const Icon(LucideIcons.refreshCw, color: CfColors.textSecondary, size: 18),
            tooltip: 'Segarkan',
            onPressed: () => ref.invalidate(scheduledClipsProvider),
          ),
        ],
      ),
      body: SafeArea(
        child: scheduledClipsAsync.when(
          loading: () => const Center(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                CircularProgressIndicator(color: CfColors.brand),
                SizedBox(height: CfSpace.s3),
                Text(
                  'Memuat antrean klip dari backend...',
                  style: TextStyle(color: CfColors.textSecondary, fontSize: 13),
                ),
              ],
            ),
          ),
          error: (err, _) => Center(
            child: Padding(
              padding: const EdgeInsets.all(CfSpace.s4),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  const Icon(LucideIcons.alertCircle, color: CfColors.error, size: 28),
                  const SizedBox(height: CfSpace.s2),
                  Text(
                    'Gagal memuat jadwal: $err',
                    textAlign: TextAlign.center,
                    style: const TextStyle(color: CfColors.error, fontSize: 13),
                  ),
                  const SizedBox(height: CfSpace.s3),
                  ElevatedButton.icon(
                    onPressed: () => ref.invalidate(scheduledClipsProvider),
                    icon: const Icon(LucideIcons.refreshCw, size: 14),
                    label: const Text('Coba lagi'),
                  ),
                ],
              ),
            ),
          ),
          data: (clips) {
            final filteredClips = clips.where((c) {
              if (_selectedFilterIndex == 1) return c.status == ClipStatus.candidate;
              if (_selectedFilterIndex == 2) return c.status == ClipStatus.approved;
              if (_selectedFilterIndex == 3) {
                return c.status == ClipStatus.rendered ||
                    c.status == ClipStatus.uploaded;
              }
              return true;
            }).toList();

            return ListView(
              padding: const EdgeInsets.all(CfSpace.s4),
              children: [
                // Filter chip status
                SizedBox(
                  height: 34,
                  child: ListView.separated(
                    scrollDirection: Axis.horizontal,
                    itemCount: _filters.length,
                    separatorBuilder: (_, index) => const SizedBox(width: CfSpace.s2),
                    itemBuilder: (ctx, i) => CfChip(
                      label: _filters[i],
                      isActive: _selectedFilterIndex == i,
                      onTap: () => setState(() => _selectedFilterIndex = i),
                    ),
                  ),
                ),
                const SizedBox(height: CfSpace.s4),

                if (filteredClips.isEmpty)
                  Container(
                    padding: const EdgeInsets.all(CfSpace.s6),
                    decoration: BoxDecoration(
                      color: CfColors.surface,
                      borderRadius: CfRadius.bLg,
                      border: Border.all(color: CfColors.border),
                    ),
                    child: Column(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        const Icon(LucideIcons.calendarClock, size: 40, color: CfColors.textTertiary),
                        const SizedBox(height: CfSpace.s3),
                        const Text(
                          'Belum Ada Klip Terjadwal',
                          style: TextStyle(
                            color: CfColors.textPrimary,
                            fontWeight: FontWeight.w600,
                            fontSize: 15,
                          ),
                        ),
                        const SizedBox(height: CfSpace.s2),
                        const Text(
                          'Setujui (Approve) kandidat klip di Layar Review untuk menambahkannya ke antrean upload YouTube Shorts.',
                          textAlign: TextAlign.center,
                          style: TextStyle(color: CfColors.textSecondary, fontSize: 12),
                        ),
                        const SizedBox(height: CfSpace.s4),
                        ElevatedButton.icon(
                          onPressed: () => context.go('/review'),
                          icon: const Icon(LucideIcons.checkCircle, size: 16),
                          label: const Text('Buka Layar Review'),
                          style: ElevatedButton.styleFrom(
                            backgroundColor: CfColors.brand,
                            foregroundColor: Colors.black,
                          ),
                        ),
                      ],
                    ),
                  )
                else
                  for (final clip in filteredClips) ...[
                    _ClipUploadCard(
                      clip: clip,
                      statusType: _mapStatus(clip.status),
                    ),
                    const SizedBox(height: CfSpace.s3),
                  ],
              ],
            );
          },
        ),
      ),
      floatingActionButton: FloatingActionButton.extended(
        backgroundColor: CfColors.brand,
        foregroundColor: Colors.black,
        icon: const Icon(LucideIcons.plus, size: 18),
        label: const Text('Jadwalkan Klip Baru', style: TextStyle(fontWeight: FontWeight.w600)),
        onPressed: () => context.go('/review'),
      ),
    );
  }
}

class _ClipUploadCard extends StatelessWidget {
  const _ClipUploadCard({
    required this.clip,
    required this.statusType,
  });

  final Clip clip;
  final CfStatusType statusType;

  @override
  Widget build(BuildContext context) {
    final clipIdTag = clip.id.length > 6 ? clip.id.substring(0, 6) : clip.id;
    final title = clip.title ?? clip.hookHeadline ?? 'Klip Shorts #$clipIdTag';
    final durationSec = (clip.durationMs / 1000).toStringAsFixed(1);

    return InkWell(
      onTap: () => context.go('/editor?clipId=${clip.id}', extra: clip),
      borderRadius: CfRadius.bLg,
      child: Container(
        decoration: BoxDecoration(
          color: CfColors.surface,
          borderRadius: CfRadius.bLg,
          border: Border.all(color: CfColors.border),
        ),
        padding: const EdgeInsets.all(CfSpace.s4),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          // Thumbnail 9:16
          Container(
            width: 48,
            height: 72,
            decoration: BoxDecoration(
              color: CfColors.surfaceRaised,
              borderRadius: CfRadius.bMd,
            ),
            child: Center(
              child: Column(
                mainAxisAlignment: MainAxisAlignment.center,
                children: [
                  const Icon(LucideIcons.film, size: 18, color: CfColors.textSecondary),
                  const SizedBox(height: 4),
                  Text(
                    '${durationSec}s',
                    style: const TextStyle(color: CfColors.textTertiary, fontSize: 10),
                  ),
                ],
              ),
            ),
          ),
          const SizedBox(width: CfSpace.s3),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  mainAxisAlignment: MainAxisAlignment.spaceBetween,
                  children: [
                    Container(
                      padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
                      decoration: BoxDecoration(
                        color: CfColors.surfaceRaised,
                        borderRadius: CfRadius.bXs,
                      ),
                      child: const Text(
                        'YouTube Shorts',
                        style: TextStyle(
                          color: CfColors.brand,
                          fontSize: 10,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                    ),
                    CfChip.status(statusType: statusType),
                  ],
                ),
                const SizedBox(height: CfSpace.s2),
                Text(
                  title,
                  style: const TextStyle(
                    color: CfColors.textPrimary,
                    fontSize: 13,
                    fontWeight: FontWeight.w600,
                  ),
                  maxLines: 2,
                  overflow: TextOverflow.ellipsis,
                ),
                const SizedBox(height: CfSpace.s2),
                Row(
                  children: [
                    const Icon(LucideIcons.calendar, size: 12, color: CfColors.textTertiary),
                    const SizedBox(width: 4),
                    Text(
                      'Durasi: ${durationSec}s',
                      style: const TextStyle(
                        color: CfColors.textTertiary,
                        fontSize: 11,
                      ),
                    ),
                    if (clip.compositeScore != null) ...[
                      const SizedBox(width: CfSpace.s3),
                      const Icon(LucideIcons.sparkles, size: 12, color: CfColors.brand),
                      const SizedBox(width: 4),
                      Text(
                        'Skor: ${(clip.compositeScore! * 100).toInt()}%',
                        style: const TextStyle(
                          color: CfColors.brand,
                          fontSize: 11,
                          fontWeight: FontWeight.w500,
                        ),
                      ),
                    ],
                  ],
                ),
              ],
            ),
          ),
        ],
      ),
      ),
    );
  }
}
