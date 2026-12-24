import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';

import '../theme/cf_colors.dart';
import '../theme/cf_radius.dart';
import '../theme/cf_space.dart';

/// Format milidetik menjadi `MM:SS.mmm` atau `HH:MM:SS.mmm`.
String formatRangeMs(int ms) {
  final clamped = math.max(0, ms);
  final h = clamped ~/ 3600000;
  final m = (clamped % 3600000) ~/ 60000;
  final s = (clamped % 60000) ~/ 1000;
  final millis = clamped % 1000;
  final mm = m.toString().padLeft(2, '0');
  final ss = s.toString().padLeft(2, '0');
  final mmm = millis.toString().padLeft(3, '0');
  return h > 0 ? '$h:$mm:$ss.$mmm' : '$mm:$ss.$mmm';
}

/// Format durasi singkat `MM:SS` atau `HH:MM:SS`.
String formatDurationShortMs(int ms) {
  final totalSec = math.max(0, (ms / 1000).round());
  final h = totalSec ~/ 3600;
  final m = (totalSec % 3600) ~/ 60;
  final s = totalSec % 60;
  final mm = m.toString().padLeft(2, '0');
  final ss = s.toString().padLeft(2, '0');
  return h > 0 ? '$h:$mm:$ss' : '$mm:$ss';
}

/// Parse string timestamp (`HH:MM:SS.mmm`, `MM:SS.mmm`, `MM:SS`, atau detik) ke ms.
/// Mengembalikan `null` jika format tidak valid.
int? parseRangeTimestampMs(String raw) {
  final text = raw.trim().replaceAll(',', '.');
  if (text.isEmpty) return null;

  final parts = text.split(':');
  if (parts.length > 3) return null;

  double? parseSeconds(String s) {
    final v = double.tryParse(s);
    if (v == null || v.isNaN || v.isInfinite || v < 0) return null;
    return v;
  }

  int? parseIntPart(String s) {
    final v = int.tryParse(s);
    if (v == null || v < 0) return null;
    return v;
  }

  if (parts.length == 1) {
    final sec = parseSeconds(parts[0]);
    return sec == null ? null : (sec * 1000).round();
  }

  if (parts.length == 2) {
    final mins = parseIntPart(parts[0]);
    final sec = parseSeconds(parts[1]);
    if (mins == null || sec == null || sec >= 60) return null;
    return mins * 60000 + (sec * 1000).round();
  }

  final hours = parseIntPart(parts[0]);
  final mins = parseIntPart(parts[1]);
  final sec = parseSeconds(parts[2]);
  if (hours == null || mins == null || mins >= 60 || sec == null || sec >= 60) {
    return null;
  }
  return hours * 3600000 + mins * 60000 + (sec * 1000).round();
}

/// Panel kontrol **Clip Range** untuk memperpanjang batas IN/OUT klip dari video sumber
/// (tombol cepat -1/-2 menit dan +1/+2 menit, serta input manual IN/OUT + Apply).
class ClipRangePanel extends StatefulWidget {
  const ClipRangePanel({
    super.key,
    required this.startMs,
    required this.endMs,
    required this.sourceDurationMs,
    required this.onApplyRange,
    this.onPreviewSeek,
    this.isSaving = false,
  });

  final int startMs;
  final int endMs;

  /// Durasi video sumber (ms). `0` berarti belum diketahui.
  final int sourceDurationMs;

  /// Dipanggil saat rentang valid diterapkan (tombol extend atau Apply).
  final Future<void> Function(int startMs, int endMs) onApplyRange;

  /// Opsional: seek preview ke timestamp batas yang baru diubah.
  final ValueChanged<int>? onPreviewSeek;

  final bool isSaving;

  @override
  State<ClipRangePanel> createState() => _ClipRangePanelState();
}

class _ClipRangePanelState extends State<ClipRangePanel> {
  late final TextEditingController _startCtl;
  late final TextEditingController _endCtl;
  String? _error;

  @override
  void initState() {
    super.initState();
    _startCtl = TextEditingController(text: formatRangeMs(widget.startMs));
    _endCtl = TextEditingController(text: formatRangeMs(widget.endMs));
  }

  @override
  void didUpdateWidget(covariant ClipRangePanel old) {
    super.didUpdateWidget(old);
    if (old.startMs != widget.startMs) {
      _startCtl.text = formatRangeMs(widget.startMs);
    }
    if (old.endMs != widget.endMs) {
      _endCtl.text = formatRangeMs(widget.endMs);
    }
    if (old.startMs != widget.startMs || old.endMs != widget.endMs) {
      _error = null;
    }
  }

  @override
  void dispose() {
    _startCtl.dispose();
    _endCtl.dispose();
    super.dispose();
  }

  String? _validate(int start, int end) {
    if (start < 0) return 'Start tidak boleh kurang dari 0.';
    if (widget.sourceDurationMs > 0 && end > widget.sourceDurationMs) {
      return 'End tidak boleh melebihi durasi video sumber (${formatRangeMs(widget.sourceDurationMs)}).';
    }
    if (end <= start) return 'End harus lebih besar daripada Start.';
    if (end - start < 1000) return 'Durasi minimum klip 1 detik.';
    return null;
  }

  Future<void> _submitRange(int start, int end, {int? previewTargetMs}) async {
    final err = _validate(start, end);
    if (err != null) {
      setState(() => _error = err);
      return;
    }
    setState(() => _error = null);
    if (previewTargetMs != null) {
      widget.onPreviewSeek?.call(previewTargetMs);
    }
    await widget.onApplyRange(start, end);
  }

  Future<void> _applyManual() async {
    final s = parseRangeTimestampMs(_startCtl.text);
    final e = parseRangeTimestampMs(_endCtl.text);
    if (s == null || e == null) {
      setState(
        () => _error = 'Format waktu tidak valid. Gunakan MM:SS.mmm (mis. 00:10.000).',
      );
      return;
    }
    await _submitRange(s, e, previewTargetMs: s != widget.startMs ? s : e);
  }

  Future<void> _extendStart(int deltaMs) async {
    final nextStart = math.max(0, widget.startMs - deltaMs);
    if (nextStart == widget.startMs) return;
    _startCtl.text = formatRangeMs(nextStart);
    await _submitRange(nextStart, widget.endMs, previewTargetMs: nextStart);
  }

  Future<void> _extendEnd(int deltaMs) async {
    final maxEnd = widget.sourceDurationMs > 0
        ? widget.sourceDurationMs
        : widget.endMs + deltaMs;
    final nextEnd = math.min(maxEnd, widget.endMs + deltaMs);
    if (nextEnd == widget.endMs) return;
    _endCtl.text = formatRangeMs(nextEnd);
    await _submitRange(widget.startMs, nextEnd, previewTargetMs: nextEnd);
  }

  @override
  Widget build(BuildContext context) {
    final durMs = math.max(0, widget.endMs - widget.startMs);
    final canExtendStart = !widget.isSaving && widget.startMs > 0;
    final canExtendEnd = !widget.isSaving &&
        (widget.sourceDurationMs <= 0 || widget.endMs < widget.sourceDurationMs);

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const Text(
          'Atur batas awal dan akhir klip dari video sumber.',
          style: TextStyle(color: CfColors.textSecondary, fontSize: 11.5),
        ),
        const SizedBox(height: CfSpace.s3),

        // IN / START & OUT / END input
        Row(
          children: [
            Expanded(
              child: _RangeField(
                label: 'IN / START',
                hint: 'Awal klip',
                controller: _startCtl,
                enabled: !widget.isSaving,
                onSubmitted: (_) => _applyManual(),
              ),
            ),
            const SizedBox(width: CfSpace.s2),
            Expanded(
              child: _RangeField(
                label: 'OUT / END',
                hint: 'Akhir klip',
                controller: _endCtl,
                enabled: !widget.isSaving,
                onSubmitted: (_) => _applyManual(),
              ),
            ),
          ],
        ),
        const SizedBox(height: CfSpace.s2),

        Row(
          children: [
            Expanded(
              child: Container(
                padding: const EdgeInsets.symmetric(
                  horizontal: CfSpace.s3,
                  vertical: CfSpace.s2,
                ),
                decoration: BoxDecoration(
                  color: CfColors.surfaceRaised,
                  borderRadius: CfRadius.bSm,
                  border: Border.all(color: CfColors.border),
                ),
                child: Row(
                  mainAxisAlignment: MainAxisAlignment.spaceBetween,
                  children: [
                    const Expanded(
                      child: Text(
                        'Durasi klip',
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(
                          color: CfColors.textSecondary,
                          fontSize: 11,
                        ),
                      ),
                    ),
                    const SizedBox(width: 6),
                    Text(
                      formatDurationShortMs(durMs),
                      style: const TextStyle(
                        color: CfColors.textPrimary,
                        fontSize: 12.5,
                        fontWeight: FontWeight.bold,
                        fontFeatures: [FontFeature.tabularFigures()],
                      ),
                    ),
                  ],
                ),
              ),
            ),
            const SizedBox(width: CfSpace.s2),
            FilledButton.icon(
              onPressed: widget.isSaving ? null : _applyManual,
              style: FilledButton.styleFrom(
                backgroundColor: CfColors.brand,
                foregroundColor: Colors.black,
                padding: const EdgeInsets.symmetric(
                  horizontal: CfSpace.s3,
                  vertical: CfSpace.s2 + 2,
                ),
              ),
              icon: widget.isSaving
                  ? const SizedBox(
                      width: 14,
                      height: 14,
                      child: CircularProgressIndicator(
                        strokeWidth: 2,
                        color: Colors.black,
                      ),
                    )
                  : const Icon(LucideIcons.check, size: 14),
              label: const Text(
                'Apply',
                style: TextStyle(fontSize: 12, fontWeight: FontWeight.bold),
              ),
            ),
          ],
        ),

        if (widget.sourceDurationMs > 0) ...[
          const SizedBox(height: CfSpace.s1),
          Text(
            'Durasi sumber: ${formatRangeMs(widget.sourceDurationMs)}',
            style: const TextStyle(color: CfColors.textTertiary, fontSize: 10.5),
          ),
        ],

        if (_error != null) ...[
          const SizedBox(height: CfSpace.s2),
          Container(
            padding: const EdgeInsets.all(CfSpace.s2),
            decoration: BoxDecoration(
              color: CfColors.error.withValues(alpha: 0.12),
              borderRadius: CfRadius.bSm,
              border: Border.all(color: CfColors.error.withValues(alpha: 0.4)),
            ),
            child: Text(
              _error!,
              style: const TextStyle(color: CfColors.error, fontSize: 11),
            ),
          ),
        ],

        const SizedBox(height: CfSpace.s3),
        const Text(
          'Perluas batas awal',
          style: TextStyle(
            color: CfColors.textSecondary,
            fontSize: 11,
            fontWeight: FontWeight.w600,
          ),
        ),
        const SizedBox(height: CfSpace.s1),
        Row(
          children: [
            Expanded(
              child: OutlinedButton(
                onPressed: canExtendStart ? () => _extendStart(5000) : null,
                child: const Text('−5d', style: TextStyle(fontSize: 11.5)),
              ),
            ),
            const SizedBox(width: CfSpace.s2),
            Expanded(
              child: OutlinedButton(
                onPressed: canExtendStart ? () => _extendStart(15000) : null,
                child: const Text('−15d', style: TextStyle(fontSize: 11.5)),
              ),
            ),
            const SizedBox(width: CfSpace.s2),
            Expanded(
              child: OutlinedButton(
                onPressed: canExtendStart ? () => _extendStart(60000) : null,
                child: const Text('−1 menit', style: TextStyle(fontSize: 11.5)),
              ),
            ),
          ],
        ),

        const SizedBox(height: CfSpace.s2),
        const Text(
          'Perluas batas akhir',
          style: TextStyle(
            color: CfColors.textSecondary,
            fontSize: 11,
            fontWeight: FontWeight.w600,
          ),
        ),
        const SizedBox(height: CfSpace.s1),
        Row(
          children: [
            Expanded(
              child: OutlinedButton(
                onPressed: canExtendEnd ? () => _extendEnd(5000) : null,
                child: const Text('+5d', style: TextStyle(fontSize: 11.5)),
              ),
            ),
            const SizedBox(width: CfSpace.s2),
            Expanded(
              child: OutlinedButton(
                onPressed: canExtendEnd ? () => _extendEnd(15000) : null,
                child: const Text('+15d', style: TextStyle(fontSize: 11.5)),
              ),
            ),
            const SizedBox(width: CfSpace.s2),
            Expanded(
              child: OutlinedButton(
                onPressed: canExtendEnd ? () => _extendEnd(60000) : null,
                child: const Text('+1 menit', style: TextStyle(fontSize: 11.5)),
              ),
            ),
          ],
        ),
      ],
    );
  }
}

class _RangeField extends StatelessWidget {
  const _RangeField({
    required this.label,
    required this.hint,
    required this.controller,
    required this.enabled,
    required this.onSubmitted,
  });

  final String label;
  final String hint;
  final TextEditingController controller;
  final bool enabled;
  final ValueChanged<String> onSubmitted;

  @override
  Widget build(BuildContext context) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(
          label,
          style: const TextStyle(
            color: CfColors.textSecondary,
            fontSize: 10.5,
            fontWeight: FontWeight.bold,
          ),
        ),
        const SizedBox(height: 4),
        TextField(
          controller: controller,
          enabled: enabled,
          onSubmitted: onSubmitted,
          style: const TextStyle(
            color: CfColors.textPrimary,
            fontSize: 13,
            fontWeight: FontWeight.w600,
            fontFeatures: [FontFeature.tabularFigures()],
          ),
          decoration: InputDecoration(
            isDense: true,
            helperText: hint,
            helperStyle: const TextStyle(
              color: CfColors.textTertiary,
              fontSize: 10,
            ),
            contentPadding: const EdgeInsets.symmetric(
              horizontal: CfSpace.s2 + 2,
              vertical: CfSpace.s2,
            ),
            filled: true,
            fillColor: CfColors.surfaceRaised,
            border: OutlineInputBorder(
              borderRadius: CfRadius.bSm,
              borderSide: const BorderSide(color: CfColors.border),
            ),
            enabledBorder: OutlineInputBorder(
              borderRadius: CfRadius.bSm,
              borderSide: const BorderSide(color: CfColors.border),
            ),
          ),
        ),
      ],
    );
  }
}
