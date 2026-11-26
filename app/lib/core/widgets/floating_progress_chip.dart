import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';

import '../theme/cf_colors.dart';

enum FloatingProgressPhase { running, success, error }

/// Chip progres mengambang yang bisa digeser — acuan proses bake/motion/pipeline.
class FloatingProgressChip extends StatefulWidget {
  const FloatingProgressChip({
    super.key,
    required this.visible,
    required this.title,
    this.detail,
    this.percent,
    this.phase = FloatingProgressPhase.running,
    this.initialOffset = const Offset(16, 96),
    this.onDismiss,
    this.onOpen,
    this.openTooltip = 'Buka',
    this.onCancel,
    this.isCancelling = false,
    this.waitReason,
    this.queuePosition,
    this.etaSeconds,
    this.elapsedMs,
    this.stalled = false,
  });

  final bool visible;
  final String title;
  final String? detail;

  /// 0–100; null = indeterminate.
  final double? percent;
  final FloatingProgressPhase phase;
  final Offset initialOffset;
  final VoidCallback? onDismiss;

  /// Aksi sekunder (mis. buka Studio / Review) — tombol terpisah agar tidak bentrok drag.
  final VoidCallback? onOpen;
  final String openTooltip;
  final VoidCallback? onCancel;
  final bool isCancelling;
  final String? waitReason;
  final int? queuePosition;
  final int? etaSeconds;
  final int? elapsedMs;
  final bool stalled;

  @override
  State<FloatingProgressChip> createState() => _FloatingProgressChipState();
}

class _FloatingProgressChipState extends State<FloatingProgressChip> {
  late Offset _offset;
  Offset? _dragStart;
  Offset? _offsetAtDragStart;

  @override
  void initState() {
    super.initState();
    _offset = widget.initialOffset;
  }

  @override
  void didUpdateWidget(covariant FloatingProgressChip oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (!oldWidget.visible && widget.visible) {
      _offset = widget.initialOffset;
    }
  }

  Color get _accent {
    switch (widget.phase) {
      case FloatingProgressPhase.success:
        return const Color(0xFF22C55E);
      case FloatingProgressPhase.error:
        return CfColors.error;
      case FloatingProgressPhase.running:
        return const Color(0xFF3B82F6);
    }
  }

  IconData get _icon {
    switch (widget.phase) {
      case FloatingProgressPhase.success:
        return LucideIcons.check;
      case FloatingProgressPhase.error:
        return LucideIcons.circleAlert;
      case FloatingProgressPhase.running:
        return LucideIcons.loaderCircle;
    }
  }

  @override
  Widget build(BuildContext context) {
    // Selalu Positioned agar Stack induk tidak mengecil ke 0×0
    // (SizedBox.shrink non-positioned membuat Positioned.fill sibling collapse).
    if (!widget.visible) {
      return const Positioned(
        left: 0,
        top: 0,
        width: 0,
        height: 0,
        child: SizedBox.shrink(),
      );
    }

    final size = MediaQuery.sizeOf(context);
    final pct = widget.percent?.clamp(0, 100);
    final label = pct != null ? '${pct.round()}%' : '…';

    final maxLeft = math.max(8.0, size.width - 268);
    final maxTop = math.max(8.0, size.height - 88);
    return Positioned(
      left: _offset.dx.clamp(8.0, maxLeft),
      top: _offset.dy.clamp(8.0, maxTop),
      child: Material(
        color: Colors.transparent,
        elevation: 10,
        borderRadius: BorderRadius.circular(14),
        child: GestureDetector(
          onPanStart: (d) {
            _dragStart = d.globalPosition;
            _offsetAtDragStart = _offset;
          },
          onPanUpdate: (d) {
            final start = _dragStart;
            final base = _offsetAtDragStart;
            if (start == null || base == null) return;
            setState(() {
              _offset = Offset(
                base.dx + (d.globalPosition.dx - start.dx),
                base.dy + (d.globalPosition.dy - start.dy),
              );
            });
          },
          onPanEnd: (_) {
            _dragStart = null;
            _offsetAtDragStart = null;
          },
          child: Container(
            width: 252,
            padding: const EdgeInsets.fromLTRB(12, 10, 8, 10),
            decoration: BoxDecoration(
              color: const Color(0xF00F172A),
              borderRadius: BorderRadius.circular(14),
              border: Border.all(color: _accent.withValues(alpha: 0.55)),
              boxShadow: [
                BoxShadow(
                  color: Colors.black.withValues(alpha: 0.45),
                  blurRadius: 16,
                  offset: const Offset(0, 6),
                ),
              ],
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              mainAxisSize: MainAxisSize.min,
              children: [
                Row(
                  children: [
                    Icon(LucideIcons.gripVertical,
                        size: 14, color: CfColors.textTertiary),
                    const SizedBox(width: 4),
                    Icon(_icon, size: 15, color: _accent),
                    const SizedBox(width: 6),
                    Expanded(
                      child: Text(
                        widget.title,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: const TextStyle(
                          color: CfColors.textPrimary,
                          fontSize: 12,
                          fontWeight: FontWeight.w700,
                        ),
                      ),
                    ),
                    Container(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 7,
                        vertical: 2,
                      ),
                      decoration: BoxDecoration(
                        color: _accent.withValues(alpha: 0.18),
                        borderRadius: BorderRadius.circular(8),
                      ),
                      child: Text(
                        label,
                        style: TextStyle(
                          color: _accent,
                          fontSize: 11,
                          fontWeight: FontWeight.w800,
                          fontFamily: 'GeistMono',
                        ),
                      ),
                    ),
                    // Tanpa Tooltip: chip bisa dipasang di MaterialApp.builder
                    // (di luar Overlay Navigator) — Tooltip memicu "No Overlay widget found".
                    if (widget.onOpen != null)
                      Semantics(
                        button: true,
                        label: widget.openTooltip,
                        child: IconButton(
                          iconSize: 14,
                          visualDensity: VisualDensity.compact,
                          padding: EdgeInsets.zero,
                          constraints: const BoxConstraints(
                            minWidth: 28,
                            minHeight: 28,
                          ),
                          onPressed: widget.onOpen,
                          icon: Icon(
                            LucideIcons.externalLink,
                            color: _accent,
                          ),
                        ),
                      ),
                    if (widget.phase == FloatingProgressPhase.running &&
                        widget.onCancel != null)
                      Semantics(
                        button: true,
                        label: widget.isCancelling
                            ? 'Membatalkan proses'
                            : 'Batalkan proses',
                        child: IconButton(
                          key: const Key('floating_chip_cancel_btn'),
                          icon: widget.isCancelling
                              ? const SizedBox(
                                  width: 12,
                                  height: 12,
                                  child: CircularProgressIndicator(
                                    strokeWidth: 1.8,
                                    color: CfColors.textTertiary,
                                  ),
                                )
                              : const Icon(
                                  LucideIcons.square,
                                  size: 12,
                                  color: CfColors.error,
                                ),
                          onPressed: widget.isCancelling ? null : widget.onCancel,
                          visualDensity: VisualDensity.compact,
                          padding: EdgeInsets.zero,
                          constraints: const BoxConstraints(
                            minWidth: 26,
                            minHeight: 26,
                          ),
                        ),
                      ),
                    if (widget.onDismiss != null ||
                        widget.phase != FloatingProgressPhase.running)
                      Semantics(
                        button: true,
                        label: 'Tutup',
                        child: IconButton(
                          iconSize: 14,
                          visualDensity: VisualDensity.compact,
                          padding: EdgeInsets.zero,
                          constraints: const BoxConstraints(
                            minWidth: 28,
                            minHeight: 28,
                          ),
                          onPressed: widget.onDismiss,
                          icon: const Icon(
                            LucideIcons.x,
                            color: CfColors.textTertiary,
                          ),
                        ),
                      ),
                  ],
                ),
                if (widget.phase == FloatingProgressPhase.running &&
                    (widget.stalled ||
                        widget.queuePosition != null ||
                        widget.etaSeconds != null ||
                        (widget.elapsedMs != null && widget.elapsedMs! > 0) ||
                        (widget.waitReason != null &&
                            widget.waitReason!.isNotEmpty))) ...[
                  const SizedBox(height: 4),
                  Text(
                    [
                      if (widget.stalled) 'Lambat/Menunggu',
                      if (widget.queuePosition != null)
                        'Antre #${widget.queuePosition}',
                      if (widget.waitReason != null &&
                          widget.waitReason!.isNotEmpty)
                        widget.waitReason!,
                      if (widget.elapsedMs != null && widget.elapsedMs! > 0)
                        '${(widget.elapsedMs! / 1000).floor() ~/ 60}:${((widget.elapsedMs! / 1000).floor() % 60).toString().padLeft(2, '0')}',
                      if (widget.etaSeconds != null && widget.etaSeconds! > 0)
                        'ETA ~${widget.etaSeconds}s',
                    ].join(' · '),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(
                      color: CfColors.warning,
                      fontSize: 10.5,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                ],
                if (widget.detail != null && widget.detail!.trim().isNotEmpty) ...[
                  const SizedBox(height: 4),
                  Text(
                    widget.detail!,
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(
                      color: CfColors.textSecondary,
                      fontSize: 11,
                      height: 1.3,
                    ),
                  ),
                ],
                const SizedBox(height: 8),
                ClipRRect(
                  borderRadius: BorderRadius.circular(4),
                  child: LinearProgressIndicator(
                    value: pct == null
                        ? null
                        : (pct / 100).clamp(0.0, 1.0),
                    minHeight: 4,
                    backgroundColor: CfColors.surfaceHigh,
                    color: _accent,
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
