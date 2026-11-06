import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../providers/clipforge_providers.dart';
import '../theme/cf_colors.dart';
import '../theme/cf_radius.dart';

/// Panel progres generate motion yang mengikuti tahapan nyata di backend
/// (polling `GET /clips/{id}/motion/progress`).
class MotionGenerationProgress extends ConsumerStatefulWidget {
  const MotionGenerationProgress({
    super.key,
    required this.clipId,
    this.prefixStage,
  });

  final String clipId;

  /// Label tahap lokal sebelum request motion dimulai (mis. generate teks dulu).
  final String? prefixStage;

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
];

class _MotionGenerationProgressState
    extends ConsumerState<MotionGenerationProgress> {
  Timer? _poll;
  final Stopwatch _total = Stopwatch()..start();
  final Stopwatch _inStage = Stopwatch()..start();
  bool _inFlight = false;
  bool _sawActive = false;
  String _stage = 'transcript';
  String? _detail;
  String? _error;
  double _serverPercent = 0;

  @override
  void initState() {
    super.initState();
    _poll = Timer.periodic(const Duration(milliseconds: 400), (_) => _tick());
    _tick();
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
      final stage = res['stage'] as String? ?? 'idle';
      final done = res['done'] == true;
      // Sisa status selesai dari generate sebelumnya diabaikan sampai run baru terlihat
      if (stage == 'idle' || (done && !_sawActive)) return;
      if (!done) _sawActive = true;
      if (stage != _stage) {
        _stage = stage;
        _inStage
          ..reset()
          ..start();
      }
      _detail = res['detail'] as String?;
      _error = stage == 'error' ? (res['error'] as String? ?? _detail) : null;
      _serverPercent = (res['percent'] as num?)?.toDouble() ?? _serverPercent;
    });
  }

  int get _stepIndex => _steps.indexWhere((s) => s.key == _stage);

  /// Persen tampilan: angka nyata dari server, ditambah perkiraan halus di dalam
  /// tahap yang tidak punya progres terukur (mis. menunggu jawaban AI).
  double get _displayPercent {
    if (_stage == 'done') return 100;
    final i = _stepIndex;
    if (i < 0) return _serverPercent;
    final step = _steps[i];
    if (step.key == 'render') return math.max(_serverPercent, step.from);
    final tau = step.key == 'director' ? 18.0 : 4.0;
    final t = _inStage.elapsedMilliseconds / 1000.0;
    final est = step.from + (step.to - step.from) * 0.92 * (1 - math.exp(-t / tau));
    return math.max(_serverPercent, est);
  }

  String _fmtElapsed() {
    final s = _total.elapsed.inSeconds;
    return '${s ~/ 60}:${(s % 60).toString().padLeft(2, '0')}';
  }

  @override
  Widget build(BuildContext context) {
    final failed = _error != null;
    final pct = _displayPercent;
    final idx = _stage == 'done' ? _steps.length : _stepIndex;
    final current = idx >= 0 && idx < _steps.length ? _steps[idx] : null;
    final accent = failed ? CfColors.error : CfColors.brand;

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
              Icon(failed ? Icons.error_outline : (current?.icon ?? Icons.check_circle),
                  size: 16, color: accent),
              const SizedBox(width: 8),
              Expanded(
                child: Text(
                  failed
                      ? 'Generate motion gagal'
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
              TweenAnimationBuilder<double>(
                tween: Tween(end: pct),
                duration: const Duration(milliseconds: 450),
                builder: (_, v, _) => Text(
                  '${v.round()}%',
                  style: TextStyle(
                    color: accent,
                    fontSize: 12,
                    fontWeight: FontWeight.w800,
                    fontFamily: 'GeistMono',
                  ),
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
            ],
          ),
          const SizedBox(height: 8),
          ClipRRect(
            borderRadius: BorderRadius.circular(3),
            child: TweenAnimationBuilder<double>(
              tween: Tween(end: pct / 100),
              duration: const Duration(milliseconds: 450),
              curve: Curves.easeOut,
              builder: (_, v, _) => LinearProgressIndicator(
                value: v,
                minHeight: 5,
                backgroundColor: CfColors.border,
                valueColor: AlwaysStoppedAnimation(accent),
              ),
            ),
          ),
          if (failed || _detail != null) ...[
            const SizedBox(height: 6),
            Text(
              failed ? _error! : _detail!,
              maxLines: failed ? 4 : 1,
              overflow: TextOverflow.ellipsis,
              style: TextStyle(
                color: failed ? CfColors.error : CfColors.textSecondary,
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
