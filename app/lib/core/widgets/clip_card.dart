// Kartu kandidat klip untuk daftar review dan preview.
// Lihat DESIGN.md §4.5 dan PRD Bagian 12.

import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';
import '../models/clip.dart';
import '../theme/cf_colors.dart';
import '../theme/cf_radius.dart';
import '../theme/cf_space.dart';
import '../theme/cf_track_colors.dart';
import 'score_bar.dart';
import 'cf_thumbnail.dart';
import 'score_bar_group.dart';

/// Hook generik dari pipeline audiovisual lama — jangan ditampilkan sebagai judul kartu.
const _kGenericHooks = {
  'WAJIB LIHAT!',
  'WAJIB LIHAT',
  'JANGAN SKIP!',
  'JANGAN SKIP',
  'WAJIB NONTON!',
  'WAJIB NONTON',
  'JANGAN SKIP INI!',
  'MUST WATCH',
  "DON'T SKIP",
};

String _displayHeadline(Clip clip) {
  final hook = clip.hookHeadline?.trim();
  if (hook != null &&
      hook.isNotEmpty &&
      !_kGenericHooks.contains(hook.toUpperCase())) {
    return hook;
  }
  final title = clip.title?.trim();
  if (title != null && title.isNotEmpty) return title;
  return 'Kandidat klip';
}

class ClipCard extends StatelessWidget {
  const ClipCard({
    super.key,
    required this.clip,
    this.isSelected = false,
    this.onTap,
    this.onApprove,
    this.onReject,
    this.number,
  });

  final Clip clip;
  final bool isSelected;
  final VoidCallback? onTap;
  final VoidCallback? onApprove;
  final VoidCallback? onReject;

  /// Nomor urut klip di daftar (1-based), tampil sebagai badge di thumbnail.
  final int? number;

  Widget _numberBadge(int n) => Container(
        constraints: const BoxConstraints(minWidth: 24),
        height: 24,
        padding: const EdgeInsets.symmetric(horizontal: 6),
        alignment: Alignment.center,
        decoration: BoxDecoration(
          color: isSelected ? CfColors.brand : CfColors.surfaceHigh,
          borderRadius: CfRadius.bPill,
          border: Border.all(color: isSelected ? CfColors.brand : CfColors.border, width: 1.5),
          boxShadow: const [BoxShadow(color: Colors.black54, blurRadius: 4)],
        ),
        child: Text(
          '$n',
          style: TextStyle(
            color: isSelected ? Colors.black : CfColors.textPrimary,
            fontSize: 12,
            fontWeight: FontWeight.w800,
            fontFamily: 'monospace',
          ),
        ),
      );

  @override
  Widget build(BuildContext context) {
    // Bangun data sinyal skor dari model Clip
    final signals = [
      ScoreBarData(
        signal: ScoreSignal.hook,
        score: clip.hookScore ?? 0.0,
      ),
      ScoreBarData(
        signal: ScoreSignal.punchline,
        score: clip.punchlineScore ?? 0.0,
      ),
      ScoreBarData(
        signal: ScoreSignal.climax,
        score: clip.climaxScore ?? 0.0,
      ),
      ScoreBarData(
        signal: ScoreSignal.standalone,
        score: clip.standaloneScore ?? 0.0,
      ),
      ScoreBarData(
        signal: ScoreSignal.audioEvent,
        score: clip.audioEventScore ?? 0.0,
      ),
      ScoreBarData(
        signal: ScoreSignal.visual,
        score: clip.visualScore ?? 0.0,
      ),
    ];

    return Material(
      color: isSelected ? CfColors.surfaceRaised : CfColors.surface,
      borderRadius: CfRadius.bLg,
      child: InkWell(
        onTap: onTap,
        borderRadius: CfRadius.bLg,
        child: Container(
          decoration: BoxDecoration(
            borderRadius: CfRadius.bLg,
            border: Border.all(
              color: isSelected ? CfColors.brand : CfColors.border,
              width: isSelected ? 2 : 1,
            ),
          ),
          padding: const EdgeInsets.all(CfSpace.s4),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  // Thumbnail snapshot nyata 9:16 dari video
                  Stack(
                    clipBehavior: ui.Clip.none,
                    children: [
                      CfThumbnail(
                        clipId: clip.id,
                        sourceId: clip.sourceId,
                        width: 58,
                        height: 100,
                        durationLabel: clip.durationLabel,
                        isMotion: clip.hasMotionPlan,
                      ),
                      if (number != null)
                        Positioned(left: -6, top: -6, child: _numberBadge(number!)),
                    ],
                  ),
                  const SizedBox(width: CfSpace.s3),
                  // Informasi utama klip
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Row(
                          mainAxisAlignment: MainAxisAlignment.spaceBetween,
                          children: [
                            // Rentang waktu
                            Expanded(
                              child: Text(
                                clip.timeRangeLabel,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: const TextStyle(
                                  color: CfColors.textSecondary,
                                  fontSize: 11,
                                  fontFamily: 'monospace',
                                ),
                              ),
                            ),
                            const SizedBox(width: 4),
                            // Badge skor total
                            Container(
                              padding: const EdgeInsets.symmetric(
                                horizontal: CfSpace.s2,
                                vertical: 2,
                              ),
                              decoration: BoxDecoration(
                                color: CfColors.brandContainer,
                                borderRadius: CfRadius.bPill,
                              ),
                              child: Row(
                                mainAxisSize: MainAxisSize.min,
                                children: [
                                  const Icon(
                                    LucideIcons.sparkles,
                                    size: 11,
                                    color: CfColors.brand,
                                  ),
                                  const SizedBox(width: 3),
                                  Text(
                                    (clip.compositeScore ?? 0.0).toStringAsFixed(2),
                                    style: const TextStyle(
                                      color: CfColors.brand,
                                      fontSize: 12,
                                      fontWeight: FontWeight.bold,
                                      fontFamily: 'monospace',
                                    ),
                                  ),
                                ],
                              ),
                            ),
                            if (onApprove != null || onReject != null) ...[
                              const SizedBox(width: 4),
                              if (onApprove != null)
                                Tooltip(
                                  message: 'Setujui klip (A)',
                                  child: InkWell(
                                    onTap: onApprove,
                                    borderRadius: BorderRadius.circular(12),
                                    child: const Padding(
                                      padding: EdgeInsets.all(3),
                                      child: Icon(
                                        LucideIcons.check,
                                        size: 13,
                                        color: CfColors.brand,
                                      ),
                                    ),
                                  ),
                                ),
                              if (onReject != null)
                                Tooltip(
                                  message: 'Tolak klip (X)',
                                  child: InkWell(
                                    onTap: onReject,
                                    borderRadius: BorderRadius.circular(12),
                                    child: const Padding(
                                      padding: EdgeInsets.all(3),
                                      child: Icon(
                                        LucideIcons.x,
                                        size: 13,
                                        color: CfColors.error,
                                      ),
                                    ),
                                  ),
                                ),
                            ],
                          ],
                        ),
                        const SizedBox(height: CfSpace.s1),
                        // Hook headline — skip frasa generik massal (mis. WAJIB LIHAT!).
                        Text(
                          _displayHeadline(clip),
                          style: const TextStyle(
                            color: CfColors.textPrimary,
                            fontSize: 14,
                            fontWeight: FontWeight.w600,
                          ),
                          maxLines: 2,
                          overflow: TextOverflow.ellipsis,
                        ),
                        const SizedBox(height: CfSpace.s1),
                        // Alasan skor satu kalimat
                        if (clip.reason != null && clip.reason!.isNotEmpty)
                          Text(
                            clip.reason!,
                            style: const TextStyle(
                              color: CfColors.textTertiary,
                              fontSize: 11,
                            ),
                            maxLines: 2,
                            overflow: TextOverflow.ellipsis,
                          ),
                      ],
                    ),
                  ),
                ],
              ),
              const SizedBox(height: CfSpace.s2),
              _ClipInfoChips(clip: clip),
              const SizedBox(height: CfSpace.s3),
              // Bar sinyal skor (top 3 di mode kartu)
              ScoreBarGroup(signals: signals, compact: true),
            ],
          ),
        ),
      ),
    );
  }
}

/// Ringkasan status klip: motion (template & jumlah beat), split-screen, B-roll, status.
class _ClipInfoChips extends StatelessWidget {
  const _ClipInfoChips({required this.clip});

  final Clip clip;

  static const _motionColor = Color(0xFF8B5CF6);

  @override
  Widget build(BuildContext context) {
    final chips = <Widget>[
      if (clip.hasMotionPlan)
        _chip(
          LucideIcons.sparkles,
          [
            clip.motionStyleName ?? 'Motion',
            '${clip.motionBeatCount} beat',
          ].join(' · '),
          _motionColor,
          filled: true,
          tooltip: 'Motion AI sudah dibuat. Buka di Editor mode Motion.',
        )
      else
        _chip(
          LucideIcons.sparkles,
          'Belum ada motion',
          CfColors.textTertiary,
          tooltip: 'Generate AI Motion untuk klip ini di panel kanan.',
        ),
      if (clip.splitCount > 0)
        _chip(
          LucideIcons.rows2,
          '${clip.splitCount} split',
          const Color(0xFF38BDF8),
          tooltip: 'Momen split-screen dua pembicara',
        ),
      if (clip.mediaCount > 0)
        _chip(
          LucideIcons.imagePlus,
          '${clip.mediaCount} B-roll',
          const Color(0xFFF59E0B),
          tooltip: 'Segmen di track Media',
        ),
      ?_statusChip(),
    ];
    return Wrap(spacing: 6, runSpacing: 6, children: chips);
  }

  Widget? _statusChip() {
    return switch (clip.status) {
      ClipStatus.approved =>
        _chip(LucideIcons.check, 'Disetujui', const Color(0xFF22B866)),
      ClipStatus.rejected =>
        _chip(LucideIcons.x, 'Ditolak', const Color(0xFFEF4444)),
      ClipStatus.rendering =>
        _chip(LucideIcons.loader, 'Merender', const Color(0xFF38BDF8)),
      ClipStatus.rendered =>
        _chip(LucideIcons.film, 'Sudah dirender', const Color(0xFF22B866)),
      ClipStatus.uploading =>
        _chip(LucideIcons.upload, 'Mengunggah', const Color(0xFF38BDF8)),
      ClipStatus.uploaded =>
        _chip(LucideIcons.cloudUpload, 'Terunggah', const Color(0xFF22B866)),
      ClipStatus.failed =>
        _chip(LucideIcons.triangleAlert, 'Gagal', const Color(0xFFEF4444)),
      ClipStatus.candidate => null,
    };
  }

  Widget _chip(
    IconData icon,
    String label,
    Color color, {
    bool filled = false,
    String? tooltip,
  }) {
    final chip = Container(
      padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 3),
      decoration: BoxDecoration(
        color: color.withValues(alpha: filled ? 0.18 : 0.08),
        borderRadius: CfRadius.bPill,
        border: Border.all(color: color.withValues(alpha: filled ? 0.7 : 0.35)),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(icon, size: 11, color: color),
          const SizedBox(width: 4),
          Text(
            label,
            style: TextStyle(
              color: color,
              fontSize: 10.5,
              fontWeight: FontWeight.w600,
            ),
          ),
        ],
      ),
    );
    return tooltip == null ? chip : Tooltip(message: tooltip, child: chip);
  }
}
