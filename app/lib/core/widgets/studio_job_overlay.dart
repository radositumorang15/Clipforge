// Chip progres + notifikasi pipeline Studio di semua layar (Review/Editor/dll).

import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../router.dart';
import '../network/websocket_client.dart';
import '../providers/clipforge_providers.dart';
import '../providers/studio_session_provider.dart';
import '../theme/cf_colors.dart';
import 'floating_progress_chip.dart';

/// Apakah EditorScreen sedang terpasang (menghindari duplikasi chip bake).
final editorLocalChipVisibleProvider =
    NotifierProvider<EditorLocalChipVisibleNotifier, bool>(
  EditorLocalChipVisibleNotifier.new,
);

class EditorLocalChipVisibleNotifier extends Notifier<bool> {
  @override
  bool build() => false;

  void setVisible(bool v) => state = v;
}

/// Key ScaffoldMessenger root — snack job selesai tetap tampil di Review/Editor.
final rootScaffoldMessengerKey = GlobalKey<ScaffoldMessengerState>();

/// User menutup chip sementara job masih jalan (tidak membatalkan job).
final studioJobChipDismissedProvider =
    NotifierProvider<StudioJobChipDismissedNotifier, bool>(
  StudioJobChipDismissedNotifier.new,
);

class StudioJobChipDismissedNotifier extends Notifier<bool> {
  @override
  bool build() => false;

  void dismiss() => state = true;

  void reset() => state = false;
}

/// Membungkus app: tampilkan chip pipeline global + snack selesai.
class StudioJobOverlayHost extends ConsumerStatefulWidget {
  const StudioJobOverlayHost({super.key, required this.child});

  final Widget child;

  @override
  ConsumerState<StudioJobOverlayHost> createState() =>
      _StudioJobOverlayHostState();
}

class _StudioJobOverlayHostState extends ConsumerState<StudioJobOverlayHost> {
  int _seenCompletionTick = 0;
  Timer? _successHide;
  bool _showSuccessChip = false;
  bool _inEditor = false;

  void _onRouteChanged() {
    final nowInEditor = appRouter.routeInformationProvider.value.uri.path
        .startsWith('/editor');
    if (nowInEditor != _inEditor && mounted) {
      setState(() => _inEditor = nowInEditor);
    }
  }

  @override
  void initState() {
    super.initState();
    _inEditor = appRouter.routeInformationProvider.value.uri.path
        .startsWith('/editor');
    appRouter.routeInformationProvider.addListener(_onRouteChanged);
    // Eager restore job aktif tanpa harus buka Studio dulu.
    WidgetsBinding.instance.addPostFrameCallback((_) {
      ref.read(studioSessionProvider);
    });
  }

  @override
  void dispose() {
    appRouter.routeInformationProvider.removeListener(_onRouteChanged);
    _successHide?.cancel();
    super.dispose();
  }

  String _titleFor(StudioSession s) {
    switch (s.stage) {
      case 'transcribe':
        return 'Studio · Transcribe';
      case 'analyze':
      case 'scoring':
        return 'Studio · Analyze';
      case 'render':
        return 'Studio · Generate Clips';
      case 'done':
        return 'Studio · Selesai';
      case 'failed':
        return 'Studio · Gagal';
      case 'cancelled':
        return 'Studio · Dibatalkan';
      case 'ingest':
      case 'queued':
      default:
        return 'Studio · Download / Ingest';
    }
  }

  FloatingProgressPhase _phaseFor(StudioSession s) {
    if (s.isProcessing) return FloatingProgressPhase.running;
    if (s.stage == 'done' || s.completionOutcome == 'done') {
      return FloatingProgressPhase.success;
    }
    if (s.stage == 'failed' || s.completionOutcome == 'failed') {
      return FloatingProgressPhase.error;
    }
    return FloatingProgressPhase.running;
  }

  void _openStudio() {
    appRouter.go('/studio');
  }

  void _openJobInReview(StudioSession s) {
    ref.read(studioSessionProvider.notifier).adoptJobSourceAsActive();
    appRouter.go('/review');
  }

  void _handleCompletion(StudioSession s) {
    final outcome = s.completionOutcome;
    if (outcome == null) return;

    if (outcome == 'done') {
      setState(() => _showSuccessChip = true);
      _successHide?.cancel();
      _successHide = Timer(const Duration(seconds: 8), () {
        if (mounted) setState(() => _showSuccessChip = false);
      });
    }

    final messenger = rootScaffoldMessengerKey.currentState;
    if (messenger == null) return;

    if (outcome == 'done') {
      messenger.showSnackBar(
        SnackBar(
          backgroundColor: CfColors.brand,
          duration: const Duration(seconds: 8),
          content: Text(
            s.statusMessage ??
                'Pipeline selesai — kandidat klip siap. Buka proyek baru atau tetap di layar ini.',
            style: const TextStyle(color: Colors.black, fontWeight: FontWeight.bold),
          ),
          action: SnackBarAction(
            label: 'Buka Review',
            textColor: Colors.black,
            onPressed: () => _openJobInReview(s),
          ),
        ),
      );
    } else if (outcome == 'failed') {
      messenger.showSnackBar(
        SnackBar(
          backgroundColor: CfColors.error,
          duration: const Duration(seconds: 6),
          content: Text(
            s.statusMessage ?? 'Pipeline Studio gagal.',
            style: const TextStyle(color: CfColors.textPrimary),
          ),
          action: SnackBarAction(
            label: 'Ke Studio',
            textColor: CfColors.textPrimary,
            onPressed: _openStudio,
          ),
        ),
      );
    } else if (outcome == 'cancelled') {
      messenger.showSnackBar(
        const SnackBar(
          backgroundColor: CfColors.surfaceRaised,
          duration: Duration(seconds: 4),
          content: Text(
            'Pipeline Studio dibatalkan.',
            style: TextStyle(color: CfColors.textPrimary),
          ),
        ),
      );
    }
  }

  @override
  Widget build(BuildContext context) {
    final session = ref.watch(studioSessionProvider);
    final dismissed = ref.watch(studioJobChipDismissedProvider);

    ref.listen<AsyncValue<WsEvent>>(wsEventsProvider, (_, next) {
      next.whenData((ev) {
        if (ev.type != 'progress') return;
        final key = ev.payload['key']?.toString();
        final raw = ev.payload['data'];
        if (key == null || raw is! Map) return;
        ref.read(activeBakeTaskProvider.notifier).applyProgressPayload(
              key,
              Map<String, dynamic>.from(raw),
              eventSequence: ev.eventSequence,
            );
      });
    });

    ref.listen<StudioSession>(studioSessionProvider, (prev, next) {
      if (prev?.isProcessing == true && next.isProcessing == true) {
        // Job baru / masih jalan — pastikan chip muncul lagi.
        if (prev?.activeJobId != next.activeJobId) {
          ref.read(studioJobChipDismissedProvider.notifier).reset();
        }
      }
      if (prev?.isProcessing != true && next.isProcessing == true) {
        ref.read(studioJobChipDismissedProvider.notifier).reset();
        setState(() => _showSuccessChip = false);
      }
      if (next.completionTick > _seenCompletionTick) {
        _seenCompletionTick = next.completionTick;
        _handleCompletion(next);
      }
    });

    final showRunning = session.isProcessing && !dismissed;
    final showChip = showRunning || _showSuccessChip;

    final double? percent = session.isProcessing
        ? (session.progress * 100).clamp(0, 99).toDouble()
        : (_showSuccessChip ? 100.0 : null);

    final activeBake = ref.watch(activeBakeTaskProvider);

    return Stack(
      fit: StackFit.expand,
      children: [
        widget.child,
        FloatingProgressChip(
          visible: showChip,
          title: _titleFor(session),
          detail: session.isCancelling
              ? 'Membatalkan proses…'
              : (session.stageLabel ?? session.statusMessage),
          percent: percent,
          phase: _phaseFor(session),
          initialOffset: const Offset(16, 88),
          openTooltip: session.isProcessing ? 'Buka Studio' : 'Buka Review',
          onOpen: session.isProcessing
              ? _openStudio
              : () => _openJobInReview(session),
          onCancel: session.isProcessing
              ? () => unawaited(
                    ref.read(studioSessionProvider.notifier).cancelActiveJob(),
                  )
              : null,
          isCancelling: session.isCancelling,
          onDismiss: () {
            if (session.isProcessing) {
              ref.read(studioJobChipDismissedProvider.notifier).dismiss();
            } else {
              _successHide?.cancel();
              setState(() => _showSuccessChip = false);
            }
          },
        ),
        if (activeBake != null &&
            !_inEditor &&
            (activeBake.isActive || activeBake.failed || activeBake.cancelled))
          FloatingProgressChip(
            visible: true,
            title: activeBake.title,
            detail: activeBake.detail ?? activeBake.phase ?? activeBake.stage,
            percent: activeBake.percent?.clamp(0, 99),
            phase: activeBake.failed
                ? FloatingProgressPhase.error
                : (activeBake.cancelled
                    ? FloatingProgressPhase.error
                    : (activeBake.done
                        ? FloatingProgressPhase.success
                        : FloatingProgressPhase.running)),
            waitReason: activeBake.waitReason,
            queuePosition: activeBake.queuePosition,
            etaSeconds: activeBake.etaSeconds,
            elapsedMs: activeBake.elapsedMs,
            stalled: activeBake.stalled,
            initialOffset: const Offset(16, 152),
            openTooltip: 'Buka Editor',
            onOpen: () => appRouter.go('/editor?clipId=${activeBake.clipId}'),
            onCancel: activeBake.isActive && activeBake.canCancel
                ? () {
                    unawaited(cancelMotionPreview(ref, activeBake.clipId));
                    ref.read(activeBakeTaskProvider.notifier).finish(
                          success: false,
                          cancelled: true,
                          detail: 'Dibatalkan oleh pengguna',
                        );
                  }
                : null,
            onDismiss: () =>
                ref.read(activeBakeTaskProvider.notifier).clear(),
          ),
      ],
    );
  }
}
