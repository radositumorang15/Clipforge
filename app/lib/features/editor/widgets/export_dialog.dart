import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';

import '../../../core/models/clip.dart';
import '../../../core/network/api_client.dart';
import '../../../core/network/websocket_client.dart';
import '../../../core/platform/file_saver.dart';
import '../../../core/providers/clipforge_providers.dart';
import '../../../core/theme/cf_colors.dart';
import '../../../core/theme/cf_radius.dart';
import '../../../core/widgets/task_error_dialog.dart';

/// Varian hasil export.
enum ExportVariant {
  motion('motion', 'Dengan Motion AI', LucideIcons.sparkles, Color(0xFF8B5CF6),
      'Motion graphics, kamera dinamis & SFX dari AI Director, plus caption dan efek timeline.'),
  plain('plain', 'Video Biasa', LucideIcons.film, Color(0xFF22B866),
      'Tanpa motion graphics. Caption, hook, watermark dan efek timeline tetap ikut.');

  const ExportVariant(this.key, this.title, this.icon, this.color, this.desc);
  final String key;
  final String title;
  final IconData icon;
  final Color color;
  final String desc;
}

/// Dialog pilihan export. Mengembalikan varian yang dipilih (kosong = batal).
Future<Set<ExportVariant>> showExportChoiceDialog(
  BuildContext context, {
  required Clip clip,
  required List<(String, String)> summary,
  ExportVariant? preferred,
  String? resolution,
  ValueChanged<String>? onResolutionChanged,
}) async {
  var currentRes = resolution ?? '1080p';
  final hasMotion = clip.motionSpec != null &&
      ((clip.motionSpec!['beats'] as List?)?.isNotEmpty ?? false);
  final selected = <ExportVariant>{
    if (preferred == ExportVariant.plain)
      ExportVariant.plain
    else if (preferred == ExportVariant.motion && hasMotion)
      ExportVariant.motion
    else ...[
      if (hasMotion) ExportVariant.motion,
      ExportVariant.plain,
    ],
  };
  final res = await showDialog<Set<ExportVariant>>(
    context: context,
    builder: (ctx) => StatefulBuilder(
      builder: (c, setD) {
        Widget option(ExportVariant v, {String? disabledReason}) {
          final enabled = disabledReason == null;
          final on = selected.contains(v) && enabled;
          return Opacity(
            opacity: enabled ? 1 : 0.5,
            child: InkWell(
              borderRadius: CfRadius.bMd,
              onTap: enabled
                  ? () => setD(() => on ? selected.remove(v) : selected.add(v))
                  : null,
              child: AnimatedContainer(
                duration: const Duration(milliseconds: 150),
                margin: const EdgeInsets.only(bottom: 10),
                padding: const EdgeInsets.all(12),
                decoration: BoxDecoration(
                  color: on ? v.color.withValues(alpha: 0.12) : CfColors.surfaceRaised,
                  borderRadius: CfRadius.bMd,
                  border: Border.all(color: on ? v.color : CfColors.border, width: on ? 1.6 : 1),
                ),
                child: Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Container(
                      padding: const EdgeInsets.all(8),
                      decoration: BoxDecoration(
                        color: v.color.withValues(alpha: 0.18),
                        borderRadius: BorderRadius.circular(8),
                      ),
                      child: Icon(v.icon, size: 18, color: v.color),
                    ),
                    const SizedBox(width: 12),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(
                            v.title,
                            style: const TextStyle(
                              color: CfColors.textPrimary,
                              fontSize: 13.5,
                              fontWeight: FontWeight.bold,
                            ),
                          ),
                          const SizedBox(height: 3),
                          Text(
                            disabledReason ?? v.desc,
                            style: TextStyle(
                              color: enabled ? CfColors.textSecondary : Colors.orangeAccent,
                              fontSize: 11.5,
                            ),
                          ),
                        ],
                      ),
                    ),
                    Checkbox(
                      value: on,
                      activeColor: v.color,
                      onChanged: enabled
                          ? (val) => setD(() => val == true ? selected.add(v) : selected.remove(v))
                          : null,
                    ),
                  ],
                ),
              ),
            ),
          );
        }

        final count = selected.where((v) => hasMotion || v != ExportVariant.motion).length;
        return AlertDialog(
          backgroundColor: CfColors.surface,
          shape: RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(16),
            side: const BorderSide(color: CfColors.border),
          ),
          title: const Row(
            children: [
              Icon(LucideIcons.downloadCloud, color: Color(0xFF3B82F6), size: 20),
              SizedBox(width: 8),
              Text(
                'Export Video Klip',
                style: TextStyle(color: CfColors.textPrimary, fontSize: 16, fontWeight: FontWeight.bold),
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
                  const Text(
                    'Pilih hasil yang ingin diunduh. Pilih keduanya untuk mendapat 2 file sekaligus.',
                    style: TextStyle(color: CfColors.textSecondary, fontSize: 12.5),
                  ),
                  const SizedBox(height: 12),
                  option(
                    ExportVariant.motion,
                    disabledReason: hasMotion
                        ? null
                        : 'Belum ada motion plan. Generate AI Motion di halaman Review dulu.',
                  ),
                  option(ExportVariant.plain),
                  if (onResolutionChanged != null) ...[
                    const SizedBox(height: 6),
                    Row(
                      mainAxisAlignment: MainAxisAlignment.spaceBetween,
                      children: [
                        const Text(
                          'Resolusi Export',
                          style: TextStyle(
                            color: CfColors.textSecondary,
                            fontSize: 12,
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                        Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            for (final r in const ['720p', '1080p', '4K'])
                              Padding(
                                padding: const EdgeInsets.only(left: 6),
                                child: ChoiceChip(
                                  label: Text(r, style: const TextStyle(fontSize: 11.5)),
                                  selected: currentRes == r,
                                  visualDensity: VisualDensity.compact,
                                  selectedColor: CfColors.brand.withValues(alpha: 0.22),
                                  labelStyle: TextStyle(
                                    color: currentRes == r
                                        ? CfColors.brand
                                        : CfColors.textSecondary,
                                    fontWeight: FontWeight.w600,
                                  ),
                                  side: BorderSide(
                                    color: currentRes == r
                                        ? CfColors.brand
                                        : CfColors.border,
                                  ),
                                  onSelected: (_) {
                                    setD(() => currentRes = r);
                                    onResolutionChanged(r);
                                  },
                                ),
                              ),
                          ],
                        ),
                      ],
                    ),
                  ],
                  const Divider(color: CfColors.border, height: 18),
                  for (final (k, v) in summary)
                    Padding(
                      padding: const EdgeInsets.symmetric(vertical: 2.5),
                      child: Row(
                        mainAxisAlignment: MainAxisAlignment.spaceBetween,
                        children: [
                          Text(k, style: const TextStyle(color: CfColors.textTertiary, fontSize: 12)),
                          Flexible(
                            child: Text(
                              v,
                              textAlign: TextAlign.end,
                              overflow: TextOverflow.ellipsis,
                              style: const TextStyle(
                                color: CfColors.textPrimary,
                                fontSize: 12,
                                fontWeight: FontWeight.bold,
                              ),
                            ),
                          ),
                        ],
                      ),
                    ),
                ],
              ),
            ),
          ),
          actions: [
            TextButton(
              onPressed: () => Navigator.pop(ctx, <ExportVariant>{}),
              child: const Text('Batal', style: TextStyle(color: CfColors.textTertiary)),
            ),
            ElevatedButton.icon(
              style: ElevatedButton.styleFrom(
                backgroundColor: CfColors.brand,
                foregroundColor: CfColors.onAccent,
                shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(10)),
              ),
              icon: const Icon(LucideIcons.download, size: 15),
              label: Text(
                count == 2 ? 'Render 2 Video' : 'Render Video',
                style: const TextStyle(fontWeight: FontWeight.bold),
              ),
              onPressed: count == 0
                  ? null
                  : () => Navigator.pop(ctx, {
                        for (final v in ExportVariant.values)
                          if (selected.contains(v) && (hasMotion || v != ExportVariant.motion)) v,
                      }),
            ),
          ],
        );
      },
    ),
  );
  return res ?? <ExportVariant>{};
}

/// Jalankan render + unduh untuk tiap varian sambil menampilkan progres nyata dari backend.
Future<void> runExportJobs(
  BuildContext context, {
  required Clip clip,
  required Set<ExportVariant> variants,
}) {
  return showDialog<void>(
    context: context,
    barrierDismissible: false,
    builder: (_) => _ExportProgressDialog(clip: clip, variants: variants.toList()),
  );
}

enum _JobState { waiting, rendering, downloading, done, cancelled, failed }

class _Job {
  _Job(this.variant);
  final ExportVariant variant;
  _JobState state = _JobState.waiting;
  double renderPct = 0;
  double downloadFrac = 0;
  String stage = 'waiting';
  String? phase;
  int? etaSeconds;
  int? queuePosition;
  bool stalled = false;
  String? waitReason;
  String? savedPath;
  String? fileName;
  String? playUrl;
  String? error;
  TaskFailureReport? failureReport;

  double get overall => switch (state) {
        _JobState.waiting => 0,
        _JobState.rendering => renderPct / 100 * 0.9,
        _JobState.downloading => 0.9 + downloadFrac * 0.1,
        _JobState.done || _JobState.cancelled || _JobState.failed => 1,
      };
}

class _ExportProgressDialog extends ConsumerStatefulWidget {
  const _ExportProgressDialog({required this.clip, required this.variants});

  final Clip clip;
  final List<ExportVariant> variants;

  @override
  ConsumerState<_ExportProgressDialog> createState() => _ExportProgressDialogState();
}

class _ExportProgressDialogState extends ConsumerState<_ExportProgressDialog> {
  late final List<_Job> _jobs = widget.variants.map(_Job.new).toList();
  final Stopwatch _clock = Stopwatch()..start();
  Timer? _poll;
  Timer? _uiTick;
  StreamSubscription<WsEvent>? _wsSub;
  int _lastWsSeq = 0;
  bool _finished = false;
  bool _cancelling = false;
  bool _cancelled = false;

  @override
  void initState() {
    super.initState();
    _uiTick = Timer.periodic(const Duration(seconds: 1), (_) {
      if (mounted && !_finished) setState(() {});
    });
    _subscribeWs();
    _run();
  }

  void _applyProgressPayload(_Job j, Map<String, dynamic> data) {
    final pct = (data['percent'] as num?)?.toDouble();
    final st = data['stage']?.toString();
    final ph = data['phase']?.toString();
    final eta = (data['eta_s'] as num?)?.toInt();
    final qPos = (data['queue_position'] as num?)?.toInt();
    final isStalled = data['stalled'] == true || ph == 'stalled';
    final reason = data['wait_reason']?.toString();
    if (st != null && st.isNotEmpty) j.stage = st;
    if (ph != null && ph.isNotEmpty) j.phase = ph;
    j.etaSeconds = eta;
    j.queuePosition = qPos;
    j.stalled = isStalled;
    j.waitReason = reason;
    if (pct == null) {
      if (mounted) setState(() {});
      return;
    }
    if (data['done'] == true && pct >= 100 && j.renderPct < 5) return;
    setState(() => j.renderPct = pct.clamp(j.renderPct, 99));
  }

  void _subscribeWs() {
    final ws = ref.read(wsClientProvider);
    ws.connect();
    _wsSub = ws.events.listen((ev) {
      if (!mounted || ev.type != 'progress') return;
      final seq = ev.eventSequence ?? 0;
      if (seq > 0 && _lastWsSeq > 0 && seq <= _lastWsSeq) return;
      final key = ev.payload['key']?.toString();
      final rawData = ev.payload['data'];
      if (key == null || rawData is! Map) return;
      final data = Map<String, dynamic>.from(rawData);
      for (final j in _jobs) {
        if (j.state != _JobState.rendering) continue;
        final expectedKey = 'render:${j.variant.key}:${widget.clip.id}';
        if (key != expectedKey) continue;
        if (seq > _lastWsSeq) _lastWsSeq = seq;
        _applyProgressPayload(j, data);
      }
    });
  }

  @override
  void dispose() {
    _wsSub?.cancel();
    _poll?.cancel();
    _uiTick?.cancel();
    super.dispose();
  }

  Future<void> _cancelExport() async {
    if (_finished || _cancelling) return;
    setState(() {
      _cancelling = true;
      _cancelled = true;
    });
    await cancelClipRender(ref, widget.clip.id);
  }

  Future<void> _run() async {
    final clipLabel = widget.clip.title ?? widget.clip.id;
    for (final job in _jobs) {
      if (!mounted || _cancelled) {
        if (mounted && job.state == _JobState.waiting) {
          setState(() => job.state = _JobState.cancelled);
        }
        continue;
      }
      setState(() {
        job.state = _JobState.rendering;
        job.stage = 'prepare';
        job.error = null;
        job.failureReport = null;
      });
      _poll?.cancel();
      _poll = Timer.periodic(const Duration(milliseconds: 500), (_) async {
        final p = await fetchRenderProgress(ref, widget.clip.id, job.variant.key);
        if (!mounted || p == null || job.state != _JobState.rendering) return;
        final seq = (p['event_sequence'] as num?)?.toInt() ?? 0;
        if (seq > 0 && _lastWsSeq > 0 && seq < _lastWsSeq) return;
        if (seq > _lastWsSeq) _lastWsSeq = seq;
        _applyProgressPayload(job, p);
      });

      final res = await renderClipVideo(ref, widget.clip.id, variant: job.variant.key);
      _poll?.cancel();
      if (!mounted) return;
      if (_cancelled) {
        setState(() => job.state = _JobState.cancelled);
        continue;
      }
      if (res == null) {
        final report = TaskFailureReport.fromError(
          whatFailed: 'Gagal export ${job.variant.title}',
          clipLabel: clipLabel,
          stage: job.stage,
          rawError: 'Render backend mengembalikan respons gagal pada tahap ${job.stage}.',
          previousPreviewSafe: true,
        );
        setState(() {
          job.state = _JobState.failed;
          job.failureReport = report;
          job.error = '${report.reason} Data klip & export sebelumnya tetap aman.';
        });
        continue;
      }

      final url = res['download_url'] as String? ?? '/media/renders/${widget.clip.id}.mp4';
      job.fileName = res['file_name'] as String? ?? '${widget.clip.title ?? "clip"}_${job.variant.key}.mp4';
      final localPath = res['render_path'] as String?;
      job.playUrl = resolveMediaUrl(ref.read(dioProvider).options.baseUrl, url);
      setState(() {
        job.renderPct = 100;
        job.stage = 'downloading';
        job.state = _JobState.downloading;
      });
      final result = await downloadRenderedClip(
        ref,
        downloadUrl: url,
        fileName: job.fileName!,
        localRenderPath: localPath,
        onProgress: (r, t) {
          if (t > 0 && mounted) setState(() => job.downloadFrac = (r / t).clamp(0.0, 1.0));
        },
      );
      if (!mounted) return;
      final saveErr = result.error?.isNotEmpty == true
          ? result.error!
          : (kIsWeb
              ? 'Render selesai tetapi browser gagal mengunduh. Coba lagi atau buka lewat Putar.'
              : 'Render selesai tetapi gagal menyimpan ke folder Downloads.');
      setState(() {
        job.savedPath = result.path;
        job.state = result.path != null ? _JobState.done : _JobState.failed;
        if (result.path == null) {
          final report = TaskFailureReport.fromError(
            whatFailed: 'Gagal menyimpan file ${job.variant.title}',
            clipLabel: clipLabel,
            stage: 'save_download',
            rawError: saveErr,
            previousPreviewSafe: true,
          );
          job.failureReport = report;
          job.error = saveErr;
        }
      });
    }
    ref.invalidate(clipsProvider);
    ref.invalidate(allClipsProvider);
    if (mounted) setState(() => _finished = true);
    // Desktop: langsung buka Explorer di file yang baru tersimpan.
    if (canRevealSavedFiles) {
      for (final j in _jobs) {
        if (j.savedPath != null) {
          revealSavedFile(j.savedPath!);
          break;
        }
      }
    }
  }

  String _elapsed() {
    final s = _clock.elapsed.inSeconds;
    return '${s ~/ 60}:${(s % 60).toString().padLeft(2, '0')}';
  }

  @override
  Widget build(BuildContext context) {
    final ok = _jobs.where((j) => j.state == _JobState.done).length;
    return PopScope(
      canPop: _finished,
      child: AlertDialog(
        backgroundColor: CfColors.surface,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(16),
          side: const BorderSide(color: CfColors.border),
        ),
        title: Row(
          children: [
            Icon(
              _finished
                  ? (ok == _jobs.length ? LucideIcons.checkCircle2 : LucideIcons.alertTriangle)
                  : LucideIcons.loader,
              color: _finished
                  ? (ok == _jobs.length ? Colors.greenAccent : Colors.orangeAccent)
                  : const Color(0xFF3B82F6),
              size: 20,
            ),
            const SizedBox(width: 8),
            Expanded(
              child: Text(
                _finished
                    ? (_cancelled
                        ? 'Export dibatalkan'
                        : (ok == _jobs.length ? 'Export selesai!' : 'Export selesai sebagian'))
                    : 'Mengekspor ${_jobs.length} video...',
                style: const TextStyle(
                  color: CfColors.textPrimary,
                  fontSize: 16,
                  fontWeight: FontWeight.bold,
                ),
              ),
            ),
            Text(
              _elapsed(),
              style: const TextStyle(color: CfColors.textTertiary, fontSize: 11, fontFamily: 'monospace'),
            ),
          ],
        ),
        content: SizedBox(
          width: 440,
          child: SingleChildScrollView(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [for (final j in _jobs) _jobTile(j)],
            ),
          ),
        ),
        actions: [
          if (!_finished)
            TextButton(
              onPressed: _cancelling ? null : _cancelExport,
              child: Text(
                _cancelling ? 'Membatalkan...' : 'Batalkan',
                style: TextStyle(color: _cancelling ? CfColors.textTertiary : CfColors.error),
              ),
            ),
          if (_finished && ok > 0 && canRevealSavedFiles)
            TextButton.icon(
              icon: const Icon(LucideIcons.folderOpen, size: 14),
              label: const Text('Buka Folder'),
              style: TextButton.styleFrom(foregroundColor: CfColors.textSecondary),
              onPressed: () {
                try {
                  revealSavedFile(_jobs.firstWhere((j) => j.savedPath != null).savedPath!);
                } catch (e) {
                  ScaffoldMessenger.of(context).showSnackBar(
                    SnackBar(
                      backgroundColor: CfColors.error,
                      content: Text('Gagal membuka folder hasil ekspor: $e'),
                    ),
                  );
                }
              },
            ),
          TextButton(
            onPressed: _finished ? () => Navigator.pop(context) : null,
            child: Text(
              _finished ? 'Tutup' : 'Sedang memproses...',
              style: TextStyle(color: _finished ? CfColors.brand : CfColors.textTertiary),
            ),
          ),
        ],
      ),
    );
  }

  Widget _jobTile(_Job j) {
    final v = j.variant;
    final phaseKey = j.phase ?? j.stage;
    final phaseLabel = switch (phaseKey) {
      'queued' => 'Menunggu antrean',
      'waiting_for_resource' || 'waiting' => 'Menunggu resource',
      'preparing' || 'prepare' => 'Menyiapkan',
      'encoding' => 'Encoding video',
      'compositing' => 'Person-matte',
      'finalizing' => 'Menyelesaikan hasil',
      'stalled' => 'Lambat/Menunggu',
      _ => 'Merender',
    };
    final queuePrefix = j.queuePosition != null ? ' #${j.queuePosition}' : '';
    final etaSuffix = (j.etaSeconds != null && j.etaSeconds! > 0)
        ? ' · ETA ~${j.etaSeconds}s'
        : '';
    final showReason = j.waitReason != null &&
        j.waitReason!.isNotEmpty &&
        (j.stalled ||
            phaseKey == 'waiting_for_resource' ||
            phaseKey == 'waiting');
    final reasonSuffix = showReason ? ' (${j.waitReason})' : '';
    final (status, color) = switch (j.state) {
      _JobState.waiting => ('Menunggu antrean', CfColors.textTertiary),
      _JobState.rendering => (
          '$phaseLabel$queuePrefix ${j.renderPct.round()}%$etaSuffix$reasonSuffix',
          j.stalled ? Colors.orangeAccent : v.color,
        ),
      _JobState.downloading => ('Mengunduh ${(j.downloadFrac * 100).round()}%', v.color),
      _JobState.done => ('Tersimpan', Colors.greenAccent),
      _JobState.cancelled => ('Dibatalkan', Colors.orangeAccent),
      _JobState.failed => (j.error ?? 'Gagal', CfColors.error),
    };
    return Container(
      margin: const EdgeInsets.only(bottom: 10),
      padding: const EdgeInsets.all(12),
      decoration: BoxDecoration(
        color: CfColors.surfaceRaised,
        borderRadius: CfRadius.bMd,
        border: Border.all(
          color: j.state == _JobState.rendering || j.state == _JobState.downloading
              ? v.color.withValues(alpha: 0.6)
              : CfColors.border,
        ),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Icon(v.icon, size: 16, color: v.color),
              const SizedBox(width: 8),
              Expanded(
                child: Text(
                  v.title,
                  style: const TextStyle(color: CfColors.textPrimary, fontSize: 13, fontWeight: FontWeight.bold),
                ),
              ),
              if (j.state == _JobState.done &&
                  (canRevealSavedFiles ? j.savedPath != null : j.playUrl != null))
                TextButton.icon(
                  style: TextButton.styleFrom(
                    visualDensity: VisualDensity.compact,
                    foregroundColor: v.color,
                  ),
                  icon: const Icon(LucideIcons.play, size: 13),
                  label: const Text('Putar', style: TextStyle(fontSize: 11.5)),
                  onPressed: () {
                    try {
                      if (canRevealSavedFiles) {
                        openSavedFile(j.savedPath!);
                      } else {
                        openExternalUrl(j.playUrl!);
                      }
                    } catch (e) {
                      ScaffoldMessenger.of(context).showSnackBar(
                        SnackBar(
                          backgroundColor: CfColors.error,
                          content: Text('Gagal memutar file ekspor: $e'),
                        ),
                      );
                    }
                  },
                ),
            ],
          ),
          const SizedBox(height: 8),
          ClipRRect(
            borderRadius: BorderRadius.circular(3),
            child: TweenAnimationBuilder<double>(
              tween: Tween(end: j.overall),
              duration: const Duration(milliseconds: 400),
              builder: (_, val, _) => LinearProgressIndicator(
                value: j.state == _JobState.waiting ? 0 : val,
                minHeight: 5,
                backgroundColor: CfColors.border,
                valueColor: AlwaysStoppedAnimation(
                  j.state == _JobState.failed ? CfColors.error : v.color,
                ),
              ),
            ),
          ),
          const SizedBox(height: 6),
          Row(
            children: [
              Expanded(
                child: Text(
                  j.state == _JobState.done
                      ? (kIsWeb ? 'Diunduh browser: ${j.savedPath ?? ''}' : (j.savedPath ?? ''))
                      : status,
                  maxLines: 2,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    color: j.state == _JobState.done ? CfColors.textTertiary : color,
                    fontSize: 11,
                    fontFamily: j.state == _JobState.done ? 'monospace' : null,
                  ),
                ),
              ),
              if (j.state == _JobState.failed && j.failureReport != null)
                TextButton(
                  style: TextButton.styleFrom(
                    visualDensity: VisualDensity.compact,
                    foregroundColor: CfColors.error,
                    padding: const EdgeInsets.symmetric(horizontal: 6),
                  ),
                  onPressed: () {
                    showTaskFailureDialog(
                      context,
                      report: j.failureReport!,
                      onUseCpuFallback: () async {
                        await setPerformanceProfile(ref, 'low');
                      },
                    );
                  },
                  child: const Text('Rincian', style: TextStyle(fontSize: 11)),
                ),
            ],
          ),
        ],
      ),
    );
  }
}
