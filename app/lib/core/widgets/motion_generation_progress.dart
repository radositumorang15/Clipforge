import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../providers/clipforge_providers.dart';
import '../theme/cf_colors.dart';
import '../theme/cf_radius.dart';

/// Panel progres generate motion yang mengikuti tahapan nyata di backend
/// (polling `GET /clips/{id}/motion/progress`) serta mendukung pembatalan & guard event stale.
class MotionGenerationProgress extends ConsumerStatefulWidget {
  const MotionGenerationProgress({
    super.key,
    required this.clipId,
    this.prefixStage,
    this.taskId,
    this.onCancel,
    this.isCancelling = false,
  });

  final String clipId;

  /// Label tahap lokal sebelum request motion dimulai (mis. generate teks dulu).
  final String? prefixStage;

  /// ID task client-side opsional untuk menyaring event dari run lama.
  final String? taskId;

  /// Callback saat pengguna meminta pembatalan AI Motion.
  final VoidCallback? onCancel;

  /// True sementara permintaan pembatalan sedang dikirim.
  final bool isCancelling;

  @override
  ConsumerState<MotionGenerationProgress> createState() =>
      _MotionGenerationProgressState();
}

class _Step {
  const _Step(this.key, this.label, this.icon, this.from, this.to);
  final String key;
  final String label;
  final IconData icon;
  final double from;
  final double to;
}

const _steps = [
  _Step('transcript', 'Membaca transkrip', Icons.subject_rounded, 0, 8),
  _Step('director', 'AI Director merancang motion', Icons.auto_awesome, 8, 45),
  _Step('timing', 'Sinkron beat dengan kata', Icons.timer_outlined, 45, 50),
  _Step('layers', 'Menyusun layer, ikon & transisi', Icons.layers_outlined, 50, 55),
  _Step('save', 'Menyimpan motion plan', Icons.save_outlined, 55, 58),
  _Step('prepare', 'Analisis wajah & siapkan render', Icons.face_retouching_natural, 58, 65),
  _Step('render', 'Render preview', Icons.movie_filter_outlined, 65, 98),
  _Step('finalizing', 'Menyelesaikan & memvalidasi hasil', Icons.verified_outlined, 98, 100),
];

class _MotionGenerationProgressState
    extends ConsumerState<MotionGenerationProgress> {
  Timer? _poll;
  final Stopwatch _total = Stopwatch()..start();
  final Stopwatch _inStage = Stopwatch()..start();
  bool _inFlight = false;
  bool _sawActive = false;
  String _stage = 'transcript';
  String? _phase;
  String? _detail;
  String? _waitReason;
  String? _error;
  double _serverPercent = 0;
  int? _etaSeconds;
  int? _queuePosition;
  bool _stalled = false;
  int _lastEventSeq = 0;
  bool _terminalCancelled = false;

  @override
  void initState() {
    super.initState();
    _poll = Timer.periodic(const Duration(milliseconds: 400), (_) => _tick());
    _tick();
  }

  @override
  void didUpdateWidget(covariant MotionGenerationProgress oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.taskId != widget.taskId) {
      _sawActive = false;
      _stage = 'transcript';
      _phase = null;
      _detail = null;
      _waitReason = null;
      _error = null;
      _serverPercent = 0;
      _etaSeconds = null;
      _queuePosition = null;
      _stalled = false;
      _lastEventSeq = 0;
      _terminalCancelled = false;
    }
  }

  @override
  void dispose() {
    _poll?.cancel();
    super.dispose();
  }

  Future<void> _tick() async {
    if (_inFlight) {
      if (mounted) setState(() {});
      return;
    }
    _inFlight = true;
    final res = await fetchMotionProgress(ref, widget.clipId);
    _inFlight = false;
    if (!mounted) return;
    setState(() {
      if (res == null) return;
      final incomingTid = res['task_id']?.toString();
      if (widget.taskId != null &&
          incomingTid != null &&
          incomingTid.isNotEmpty &&
          incomingTid != widget.taskId &&
          incomingTid != widget.clipId) {
        return;
      }
      final seq = (res['event_sequence'] as num?)?.toInt() ?? 0;
      if (seq > 0 && _lastEventSeq > 0 && seq < _lastEventSeq) {
        return;
      }
      final stage = res['stage'] as String? ?? 'idle';
      final done = res['done'] == true;
      // Abaikan event stale setelah terminal cancelled untuk task yang sama.
      if (_terminalCancelled && stage != 'cancelled') return;
      // Sisa status selesai dari generate sebelumnya diabaikan sampai run baru terlihat
      if (stage == 'idle' || (done && !_sawActive && stage != 'cancelled')) return;
      if (!done) _sawActive = true;
      if (seq > _lastEventSeq) _lastEventSeq = seq;
      if (stage == 'cancelled') {
        _terminalCancelled = true;
      }
      if (stage != _stage) {
        _stage = stage;
        _inStage
          ..reset()
          ..start();
      }
      _phase = res['phase']?.toString();
      _detail = res['detail'] as String?;
      _waitReason = res['wait_reason']?.toString();
      _etaSeconds = (res['eta_s'] as num?)?.toInt();
      _queuePosition = (res['queue_position'] as num?)?.toInt();
      _stalled = res['stalled'] == true || _phase == 'stalled';
      _error = stage == 'error' ? (res['error'] as String? ?? _detail) : null;
      _serverPercent = (res['percent'] as num?)?.toDouble() ?? _serverPercent;
    });
  }

  int get _stepIndex => _steps.indexWhere((s) => s.key == _stage);

  /// Persen tampilan HANYA dari telemetri nyata server (tanpa kurva estimasi palsu).
  /// Mengembalikan `null` bila tahap sedang menunggu proses yang progresnya belum terukur.
  double? get _displayPercent {
    if (_stage == 'done') return 100;
    if (_stage == 'cancelled' || _stage == 'error') {
      return _serverPercent > 0 ? _serverPercent : 0;
    }
    if (_stage == 'finalizing' ||
        _stage == 'render' ||
        _stage == 'prepare' ||
        _stage == 'layers' ||
        _stage == 'save') {
      return _serverPercent > 0 ? _serverPercent.clamp(0, 99) : null;
    }
    return null;
  }

  String _fmtElapsed() {
    final s = _total.elapsed.inSeconds;
    return '${s ~/ 60}:${(s % 60).toString().padLeft(2, '0')}';
  }

  @override
  Widget build(BuildContext context) {
    final failed = _error != null;
    final cancelled = _stage == 'cancelled';
    final finished = _stage == 'done' || failed || cancelled;
    final waiting = _stage == 'waiting' ||
        _stage == 'waiting_for_resource' ||
        _phase == 'waiting_for_resource';
    final pct = _displayPercent;
    final idx = _stage == 'done' ? _steps.length : _stepIndex;
    final current = idx >= 0 && idx < _steps.length ? _steps[idx] : null;
    final accent = failed
        ? CfColors.error
        : (cancelled || _stalled)
            ? Colors.orangeAccent
            : CfColors.brand;
    final pctLabel = pct != null ? '${pct.round()}%' : '${_inStage.elapsed.inSeconds}s';

    return AnimatedContainer(
      duration: const Duration(milliseconds: 200),
      padding: const EdgeInsets.all(12),
      decoration: BoxDecoration(
        color: CfColors.surfaceRaised,
        borderRadius: CfRadius.bMd,
        border: Border.all(color: accent.withValues(alpha: 0.45)),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        mainAxisSize: MainAxisSize.min,
        children: [
          Row(
            children: [
              Icon(
                  failed
                      ? Icons.error_outline
                      : cancelled
                          ? Icons.cancel_outlined
                          : (current?.icon ?? Icons.check_circle),
                  size: 16,
                  color: accent),
              const SizedBox(width: 8),
              Expanded(
                child: Text(
                  failed
                      ? 'Generate motion gagal'
                      : cancelled
                          ? 'Generate motion dibatalkan'
                          : _stalled
                              ? 'Proses lambat / menunggu respons'
                              : waiting
                                  ? (_queuePosition != null
                                      ? 'Menunggu antrean #$_queuePosition'
                                      : 'Menunggu resource tersedia')
                                  : widget.prefixStage ?? current?.label ?? 'Menyelesaikan...',
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(
                    color: CfColors.textPrimary,
                    fontSize: 12,
                    fontWeight: FontWeight.w700,
                  ),
                ),
              ),
              Text(
                pctLabel,
                style: TextStyle(
                  color: accent,
                  fontSize: 12,
                  fontWeight: FontWeight.w800,
                  fontFamily: 'GeistMono',
                ),
              ),
              const SizedBox(width: 8),
              Text(
                _fmtElapsed(),
                style: const TextStyle(
                  color: CfColors.textTertiary,
                  fontSize: 10.5,
                  fontFamily: 'GeistMono',
                ),
              ),
              if (!finished && widget.onCancel != null) ...[
                const SizedBox(width: 8),
                TextButton(
                  style: TextButton.styleFrom(
                    minimumSize: const Size(0, 24),
                    padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 2),
                    tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                  ),
                  onPressed: widget.isCancelling ? null : widget.onCancel,
                  child: Text(
                    widget.isCancelling ? 'Membatalkan...' : 'Batalkan',
                    style: TextStyle(
                      color: widget.isCancelling
                          ? CfColors.textTertiary
                          : CfColors.error,
                      fontSize: 11,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                ),
              ],
            ],
          ),
          const SizedBox(height: 8),
          ClipRRect(
            borderRadius: BorderRadius.circular(3),
            child: pct == null
                ? LinearProgressIndicator(
                    value: null,
                    minHeight: 5,
                    backgroundColor: CfColors.border,
                    valueColor: AlwaysStoppedAnimation(accent),
                  )
                : TweenAnimationBuilder<double>(
                    tween: Tween(end: pct / 100),
                    duration: const Duration(milliseconds: 300),
                    curve: Curves.easeOut,
                    builder: (_, v, _) => LinearProgressIndicator(
                      value: v,
                      minHeight: 5,
                      backgroundColor: CfColors.border,
                      valueColor: AlwaysStoppedAnimation(accent),
                    ),
                  ),
          ),
          if (failed || _detail != null || _waitReason != null || _etaSeconds != null) ...[
            const SizedBox(height: 6),
            Text(
              failed
                  ? _error!
                  : [
                      if (_detail != null && _detail!.trim().isNotEmpty) _detail!,
                      if ((waiting || _stalled) &&
                          _waitReason != null &&
                          _waitReason!.trim().isNotEmpty)
                        _waitReason!,
                      if (!finished && _etaSeconds != null && _etaSeconds! > 0)
                        'ETA ~${_etaSeconds}s',
                    ].join(' · '),
              maxLines: failed ? 4 : 2,
              overflow: TextOverflow.ellipsis,
              style: TextStyle(
                color: failed
                    ? CfColors.error
                    : (_stalled ? Colors.orangeAccent : CfColors.textSecondary),
                fontSize: 10.5,
              ),
            ),
          ],
          const SizedBox(height: 10),
          for (var i = 0; i < _steps.length; i++)
            _stepRow(_steps[i], i < idx, i == idx && !failed, failed && i == idx),
        ],
      ),
    );
  }

  Widget _stepRow(_Step s, bool done, bool active, bool failedHere) {
    final color = failedHere
        ? CfColors.error
        : done
            ? CfColors.success
            : active
                ? CfColors.brand
                : CfColors.textTertiary;
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 2.5),
      child: Row(
        children: [
          SizedBox(
            width: 14,
            height: 14,
            child: active
                ? CircularProgressIndicator(strokeWidth: 1.8, color: color)
                : Icon(
                    failedHere
                        ? Icons.close_rounded
                        : done
                            ? Icons.check_circle_rounded
                            : Icons.radio_button_unchecked,
                    size: 14,
                    color: color,
                  ),
          ),
          const SizedBox(width: 8),
          Expanded(
            child: Text(
              s.label,
              style: TextStyle(
                color: active || done ? CfColors.textPrimary : CfColors.textTertiary,
                fontSize: 11,
                fontWeight: active ? FontWeight.w700 : FontWeight.w500,
              ),
            ),
          ),
          if (active && s.key == 'director')
            Text(
              '${_inStage.elapsed.inSeconds}s',
              style: const TextStyle(
                color: CfColors.textTertiary,
                fontSize: 10,
                fontFamily: 'GeistMono',
              ),
            ),
        ],
      ),
    );
  }
}
