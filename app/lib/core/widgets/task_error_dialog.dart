import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';
import '../network/api_client.dart';
import '../theme/cf_colors.dart';

/// Struktur pesan kegagalan 7-bagian sesuai PRD §13.7:
/// 1) apa yang gagal, 2) klip mana, 3) tahap apa, 4) alasan singkat,
/// 5) apakah data/preview lama tetap aman, 6) aksi lanjut (Coba Lagi / Fallback CPU),
/// 7) detail teknis + correlation ID opsional yang bisa disalin.
class TaskFailureReport {
  const TaskFailureReport({
    required this.whatFailed,
    required this.clipLabel,
    required this.stage,
    required this.reason,
    required this.safeStateNote,
    required this.nextActionHint,
    this.correlationId,
    this.technicalDetails,
  });

  final String whatFailed;
  final String clipLabel;
  final String stage;
  final String reason;
  final String safeStateNote;
  final String nextActionHint;
  final String? correlationId;
  final String? technicalDetails;

  /// Bangun laporan dari exception apa pun (`ApiException`, `String`, dll.) dengan
  /// mapping error & correlation ID yang konsisten di seluruh layar.
  factory TaskFailureReport.fromException({
    required String whatFailed,
    required String clipLabel,
    required String stage,
    required Object error,
    String? correlationId,
    bool previousPreviewSafe = true,
  }) {
    final cid = correlationId ??
        (error is ApiException ? error.requestId : null) ??
        kClipforgeSessionId;
    final rawMsg = error is ApiException
        ? error.message
        : error.toString().replaceFirst(RegExp(r'^Exception:\s*'), '');
    final statusSuffix = error is ApiException && error.statusCode != null
        ? ' [HTTP ${error.statusCode}${error.code != null ? ' ${error.code}' : ''}]'
        : '';
    return TaskFailureReport.fromError(
      whatFailed: whatFailed,
      clipLabel: clipLabel,
      stage: stage,
      rawError: '$rawMsg$statusSuffix',
      correlationId: cid,
      previousPreviewSafe: previousPreviewSafe,
    );
  }

  /// Bangun pesan terklasifikasi dari error mentah & konteks tahap.
  factory TaskFailureReport.fromError({
    required String whatFailed,
    required String clipLabel,
    required String stage,
    String? rawError,
    String? correlationId,
    bool previousPreviewSafe = true,
  }) {
    final lower = (rawError ?? '').toLowerCase();
    final isGpu = lower.contains('nvenc') ||
        lower.contains('qsv') ||
        lower.contains('amf') ||
        lower.contains('cuda') ||
        lower.contains('vram');
    final isDisk = lower.contains('disk') ||
        lower.contains('no space') ||
        lower.contains('enospc') ||
        lower.contains('penuh');
    final isConflict = lower.contains('conflict') || lower.contains('409');
    final isTimeout = lower.contains('timeout') || lower.contains('timed out');
    final isNet = lower.contains('connection') ||
        lower.contains('koneksi') ||
        lower.contains('socket') ||
        lower.contains('offline') ||
        lower.contains('503');

    final reason = isDisk
        ? 'Ruang penyimpanan tidak cukup saat menulis hasil render.'
        : isGpu
            ? 'Encoder GPU mengalami kendala sesi atau memori video (VRAM).'
            : isConflict
                ? 'Terjadi konflik versi edit atau status task saat menyimpan perubahan.'
                : isTimeout
                    ? 'Proses melebihi batas waktu atau antrean sedang padat.'
                    : isNet
                        ? 'Koneksi ke layanan backend terputus sementara.'
                        : 'Encoder atau pipeline mengalami error pada tahap ini.';

    final nextActionHint = isDisk
        ? 'Kosongkan sebagian ruang disk (atau bersihkan cache preview di Pengaturan) lalu coba lagi.'
        : isGpu
            ? 'Coba lagi; sistem akan otomatis mengalihkan ke mode CPU software fallback yang lebih stabil.'
            : isConflict
                ? 'Muat ulang status terbaru lalu ulangi aksi Anda.'
                : 'Klik Coba Lagi atau gunakan mode Profil Low di Pengaturan bila beban CPU/GPU tinggi.';

    final safeStateNote = previousPreviewSafe
        ? 'Data edit dan preview valid sebelumnya tetap tersimpan aman.'
        : 'File edit Anda di database tetap aman; file hasil gagal tidak disimpan separuh.';

    final cid = correlationId ?? kClipforgeSessionId;
    final trimmed = rawError?.trim() ?? '';
    final details = trimmed.isNotEmpty
        ? '$trimmed\nID Korelasi: $cid'
        : 'ID Korelasi: $cid';

    return TaskFailureReport(
      whatFailed: whatFailed,
      clipLabel: clipLabel,
      stage: stage,
      reason: reason,
      safeStateNote: safeStateNote,
      nextActionHint: nextActionHint,
      correlationId: cid,
      technicalDetails: details,
    );
  }
}

/// Tampilkan dialog rincian kegagalan 7-bagian + opsi Coba Lagi / Fallback CPU.
Future<void> showTaskFailureDialog(
  BuildContext context, {
  required TaskFailureReport report,
  VoidCallback? onRetry,
  VoidCallback? onUseCpuFallback,
}) {
  return showDialog<void>(
    context: context,
    builder: (ctx) => _TaskFailureDialog(
      report: report,
      onRetry: onRetry,
      onUseCpuFallback: onUseCpuFallback,
    ),
  );
}

class _TaskFailureDialog extends StatefulWidget {
  const _TaskFailureDialog({
    required this.report,
    this.onRetry,
    this.onUseCpuFallback,
  });

  final TaskFailureReport report;
  final VoidCallback? onRetry;
  final VoidCallback? onUseCpuFallback;

  @override
  State<_TaskFailureDialog> createState() => _TaskFailureDialogState();
}

class _TaskFailureDialogState extends State<_TaskFailureDialog> {
  bool _showDetails = false;

  @override
  Widget build(BuildContext context) {
    final r = widget.report;
    return AlertDialog(
      backgroundColor: CfColors.surface,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(14),
        side: const BorderSide(color: CfColors.border),
      ),
      title: Row(
        children: [
          const Icon(LucideIcons.alertTriangle, color: CfColors.error, size: 20),
          const SizedBox(width: 8),
          Expanded(
            child: Text(
              r.whatFailed,
              style: const TextStyle(
                color: CfColors.textPrimary,
                fontSize: 15,
                fontWeight: FontWeight.w700,
              ),
            ),
          ),
        ],
      ),
      content: SizedBox(
        width: 440,
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
            _row('Klip / Item', r.clipLabel),
            _row('Tahap', r.stage),
            _row('Penyebab', r.reason),
            if (r.correlationId != null) _row('ID Korelasi', r.correlationId!),
            const SizedBox(height: 8),
            Container(
              padding: const EdgeInsets.all(10),
              decoration: BoxDecoration(
                color: CfColors.surfaceRaised,
                borderRadius: BorderRadius.circular(8),
                border: Border.all(color: CfColors.border),
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    r.safeStateNote,
                    style: const TextStyle(
                      color: Colors.greenAccent,
                      fontSize: 12,
                      fontWeight: FontWeight.w500,
                    ),
                  ),
                  const SizedBox(height: 4),
                  Text(
                    r.nextActionHint,
                    style: const TextStyle(
                      color: CfColors.textSecondary,
                      fontSize: 12,
                    ),
                  ),
                ],
              ),
            ),
            if (r.technicalDetails != null) ...[
              const SizedBox(height: 8),
              InkWell(
                onTap: () => setState(() => _showDetails = !_showDetails),
                child: Padding(
                  padding: const EdgeInsets.symmetric(vertical: 4),
                  child: Row(
                    children: [
                      Icon(
                        _showDetails
                            ? LucideIcons.chevronDown
                            : LucideIcons.chevronRight,
                        size: 14,
                        color: CfColors.textTertiary,
                      ),
                      const SizedBox(width: 4),
                      const Text(
                        'Detail Teknis',
                        style: TextStyle(
                          color: CfColors.textTertiary,
                          fontSize: 11.5,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                    ],
                  ),
                ),
              ),
              if (_showDetails)
                Container(
                  width: double.infinity,
                  padding: const EdgeInsets.all(8),
                  decoration: BoxDecoration(
                    color: CfColors.bg,
                    borderRadius: BorderRadius.circular(6),
                  ),
                  child: SelectableText(
                    r.technicalDetails!,
                    style: const TextStyle(
                      color: CfColors.textSecondary,
                      fontSize: 11,
                      fontFamily: 'monospace',
                    ),
                  ),
                ),
            ],
          ],
        ),
        ),
      ),
      actions: [
        if (r.technicalDetails != null)
          TextButton.icon(
            icon: const Icon(LucideIcons.copy, size: 13),
            label: const Text('Salin Detail'),
            onPressed: () {
              Clipboard.setData(ClipboardData(
                text: '${r.whatFailed} | ${r.clipLabel} | ${r.stage}\n'
                    '${r.reason}\n${r.technicalDetails}',
              ));
            },
          ),
        if (widget.onUseCpuFallback != null)
          TextButton(
            onPressed: () {
              Navigator.pop(context);
              widget.onUseCpuFallback!();
            },
            child: const Text('Gunakan Mode CPU (Low)'),
          ),
        if (widget.onRetry != null)
          ElevatedButton(
            style: ElevatedButton.styleFrom(
              backgroundColor: CfColors.brand,
              foregroundColor: CfColors.onAccent,
            ),
            onPressed: () {
              Navigator.pop(context);
              widget.onRetry!();
            },
            child: const Text('Coba Lagi'),
          ),
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: const Text('Tutup', style: TextStyle(color: CfColors.textTertiary)),
        ),
      ],
    );
  }

  Widget _row(String label, String value) {
    return Padding(
      padding: const EdgeInsets.only(bottom: 4),
      child: Text.rich(
        TextSpan(
          style: const TextStyle(fontSize: 12.5, color: CfColors.textSecondary),
          children: [
            TextSpan(
              text: '$label: ',
              style: const TextStyle(
                color: CfColors.textTertiary,
                fontWeight: FontWeight.w600,
              ),
            ),
            TextSpan(text: value, style: const TextStyle(color: CfColors.textPrimary)),
          ],
        ),
      ),
    );
  }
}
