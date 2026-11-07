// Kartu status tahap pipeline (Ingest, Transkripsi, Analisis Hook, Render).
// Lihat DESIGN.md §4.7 dan §5.3.

import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';
import '../theme/cf_colors.dart';
import '../theme/cf_radius.dart';
import '../theme/cf_space.dart';
import 'cf_chip.dart';

enum PipelineStage {
  ingest(label: 'Ingest & Validasi', model: 'FFmpeg 7.1'),
  transcribe(label: 'Transkripsi Kata', model: 'faster-whisper medium'),
  analyze(label: 'Analisis Hook & Scoring', model: 'Ollama qwen2.5:7b'),
  render(label: 'Rendering & Subtitles', model: 'FFmpeg NVENC 1080×1920');

  const PipelineStage({required this.label, required this.model});
  final String label;
  final String model;
}

class PipelineCard extends StatelessWidget {
  const PipelineCard({
    super.key,
    required this.stage,
    required this.status,
    this.progress = 0.0,
    this.errorMessage,
    this.detail,
    this.onRetry,
    this.onCancel,
  });

  final PipelineStage stage;
  final CfStatusType status;
  final double progress; // 0.0 sampai 1.0
  final String? errorMessage;

  /// Rincian aktivitas saat berjalan, mis. kecepatan unduh dan sisa waktu.
  final String? detail;
  final VoidCallback? onRetry;
  final VoidCallback? onCancel;

  @override
  Widget build(BuildContext context) {
    final isFailed = status == CfStatusType.failed;
    final isRunning = status == CfStatusType.running;

    return Container(
      decoration: BoxDecoration(
        color: CfColors.surface,
        borderRadius: CfRadius.bLg,
        border: Border.all(
          color: isFailed
              ? CfColors.error.withValues(alpha: 0.5)
              : CfColors.border,
          width: 1,
        ),
      ),
      padding: const EdgeInsets.all(CfSpace.s4),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      stage.label,
                      style: const TextStyle(
                        color: CfColors.textPrimary,
                        fontSize: 14,
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                    const SizedBox(height: 2),
                    Text(
                      'Model: ${stage.model}',
                      style: const TextStyle(
                        color: CfColors.textTertiary,
                        fontSize: 11,
                      ),
                    ),
                  ],
                ),
              ),
              CfChip.status(statusType: status),
            ],
          ),
          if (isRunning) ...[
            const SizedBox(height: CfSpace.s3),
            ClipRRect(
              borderRadius: CfRadius.bPill,
              child: TweenAnimationBuilder<double>(
                tween: Tween(end: progress),
                duration: const Duration(milliseconds: 600),
                curve: Curves.easeOut,
                builder: (_, v, _) => LinearProgressIndicator(
                  value: progress > 0 ? v : null,
                  minHeight: 6,
                  backgroundColor: CfColors.surfaceHigh,
                  valueColor: const AlwaysStoppedAnimation<Color>(CfColors.brand),
                ),
              ),
            ),
            if (detail != null && detail!.isNotEmpty) ...[
              const SizedBox(height: CfSpace.s2),
              Text(
                detail!,
                maxLines: 2,
                overflow: TextOverflow.ellipsis,
                style: const TextStyle(
                  color: CfColors.textSecondary,
                  fontSize: 11,
                  fontFamily: 'GeistMono',
                ),
              ),
            ],
            const SizedBox(height: CfSpace.s2),
            Row(
              mainAxisAlignment: MainAxisAlignment.spaceBetween,
              children: [
                Text(
                  '${(progress * 100).toInt()}% selesai',
                  style: const TextStyle(
                    color: CfColors.textSecondary,
                    fontSize: 11,
                    fontFamily: 'GeistMono',
                  ),
                ),
                if (onCancel != null)
                  InkWell(
                    onTap: onCancel,
                    child: const Text(
                      'Batal',
                      style: TextStyle(
                        color: CfColors.error,
                        fontSize: 11,
                        fontWeight: FontWeight.w500,
                      ),
                    ),
                  ),
              ],
            ),
          ],
          if (isFailed && errorMessage != null) ...[
            const SizedBox(height: CfSpace.s3),
            Container(
              padding: const EdgeInsets.all(CfSpace.s2),
              decoration: BoxDecoration(
                color: CfColors.error.withValues(alpha: 0.1),
                borderRadius: CfRadius.bSm,
              ),
              child: Row(
                children: [
                  const Icon(
                    LucideIcons.alertTriangle,
                    size: 14,
                    color: CfColors.error,
                  ),
                  const SizedBox(width: CfSpace.s2),
                  Expanded(
                    child: Text(
                      errorMessage!,
                      style: const TextStyle(
                        color: CfColors.error,
                        fontSize: 12,
                      ),
                    ),
                  ),
                  if (onRetry != null)
                    TextButton(
                      onPressed: onRetry,
                      style: TextButton.styleFrom(
                        padding: const EdgeInsets.symmetric(horizontal: 8),
                        minimumSize: const Size(40, 28),
                      ),
                      child: const Text(
                        'Coba lagi',
                        style: TextStyle(
                          color: CfColors.brand,
                          fontSize: 12,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                    ),
                ],
              ),
            ),
          ],
        ],
      ),
    );
  }
}
