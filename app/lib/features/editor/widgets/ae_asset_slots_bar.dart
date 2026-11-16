import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';

import '../../../core/models/clip.dart';
import '../../../core/models/media_overlay.dart';
import '../../../core/theme/cf_colors.dart';
import '../../../core/theme/cf_radius.dart';

/// Strip saran aset untuk mode Motion: slot kosong + prompt generate dari transkrip.
class AeAssetSlotsBar extends StatelessWidget {
  const AeAssetSlotsBar({
    super.key,
    required this.clip,
    required this.currentPlaybackMs,
    required this.onSeek,
    required this.onOpenMediaTab,
    required this.onSuggest,
    this.suggesting = false,
    this.selectedSlotId,
    this.onSelectSlot,
  });

  final Clip clip;
  final int currentPlaybackMs;
  final ValueChanged<int> onSeek;
  final VoidCallback onOpenMediaTab;
  final VoidCallback onSuggest;
  final bool suggesting;
  final String? selectedSlotId;
  final ValueChanged<TimelineMedia>? onSelectSlot;

  @override
  Widget build(BuildContext context) {
    final slots = TimelineMedia.fromEditSpec(clip.editSpec)
        .where((m) => m.isSlot)
        .toList();
    final styleName = clip.motionStyleName ?? 'Motion';
    final selected = slots.where((s) => s.id == selectedSlotId).firstOrNull
        ?? slots.where((s) {
          final rel = currentPlaybackMs - clip.startMs;
          final a = s.startMs - clip.startMs;
          final b = s.endMs - clip.startMs;
          return rel >= a && rel < b;
        }).firstOrNull;

    return Container(
      margin: const EdgeInsets.only(bottom: 6),
      padding: const EdgeInsets.fromLTRB(8, 6, 8, 6),
      decoration: BoxDecoration(
        color: const Color(0xFF0F766E).withValues(alpha: 0.14),
        borderRadius: CfRadius.bSm,
        border: Border.all(color: const Color(0xFF14B8A6).withValues(alpha: 0.45)),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              const Icon(LucideIcons.sparkles, size: 13, color: Color(0xFF2DD4BF)),
              const SizedBox(width: 6),
              Expanded(
                child: Text(
                  slots.isEmpty
                      ? 'Saran aset AI · $styleName'
                      : '${slots.length} slot kosong · $styleName',
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(
                    color: Color(0xFF5EEAD4),
                    fontSize: 11,
                    fontWeight: FontWeight.w700,
                  ),
                ),
              ),
              TextButton.icon(
                onPressed: suggesting ? null : onSuggest,
                icon: suggesting
                    ? const SizedBox(
                        width: 12,
                        height: 12,
                        child: CircularProgressIndicator(strokeWidth: 1.5),
                      )
                    : const Icon(LucideIcons.wandSparkles, size: 13),
                label: Text(
                  slots.isEmpty ? 'Sarankan + prompt' : 'Sarankan ulang',
                  style: const TextStyle(fontSize: 10.5, fontWeight: FontWeight.w600),
                ),
                style: TextButton.styleFrom(
                  foregroundColor: const Color(0xFF5EEAD4),
                  padding: const EdgeInsets.symmetric(horizontal: 8),
                  minimumSize: const Size(0, 28),
                  tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                ),
              ),
              TextButton(
                onPressed: onOpenMediaTab,
                style: TextButton.styleFrom(
                  foregroundColor: CfColors.textPrimary,
                  padding: const EdgeInsets.symmetric(horizontal: 8),
                  minimumSize: const Size(0, 28),
                  tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                ),
                child: const Text(
                  'Tab Media',
                  style: TextStyle(fontSize: 10.5, fontWeight: FontWeight.w600),
                ),
              ),
            ],
          ),
          if (slots.isEmpty)
            const Padding(
              padding: EdgeInsets.only(top: 4, bottom: 2),
              child: Text(
                'Tekan “Sarankan + prompt”: AI siapkan slot + 2 jenis prompt (Biasa / Belakang 3D). Isi di tab Media → mode Belakang → ↺ Preview.',
                style: TextStyle(color: CfColors.textSecondary, fontSize: 10.5),
              ),
            )
          else ...[
            SizedBox(
              height: 28,
              child: ListView.separated(
                scrollDirection: Axis.horizontal,
                itemCount: slots.length,
                separatorBuilder: (_, _) => const SizedBox(width: 6),
                itemBuilder: (_, i) {
                  final s = slots[i];
                  final rel = currentPlaybackMs - clip.startMs;
                  final localStart = s.startMs - clip.startMs;
                  final localEnd = s.endMs - clip.startMs;
                  final active = selected?.id == s.id ||
                      (rel >= localStart && rel < localEnd);
                  final kind =
                      s.assetKind.isNotEmpty ? s.assetKind.toUpperCase() : 'SLOT';
                  final label = s.visual.isNotEmpty
                      ? s.visual
                      : (s.queryEn.isNotEmpty ? s.queryEn : kind);
                  return InkWell(
                    onTap: () {
                      onSeek(s.startMs);
                      onSelectSlot?.call(s);
                      onOpenMediaTab();
                    },
                    borderRadius: BorderRadius.circular(6),
                    child: Container(
                      constraints: const BoxConstraints(maxWidth: 220),
                      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
                      decoration: BoxDecoration(
                        color: active
                            ? const Color(0xFF14B8A6)
                            : CfColors.surfaceRaised,
                        borderRadius: BorderRadius.circular(6),
                        border: Border.all(
                          color: active
                              ? const Color(0xFF14B8A6)
                              : CfColors.border,
                        ),
                      ),
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          Text(
                            kind,
                            style: TextStyle(
                              color: active ? Colors.black : const Color(0xFF2DD4BF),
                              fontSize: 9,
                              fontWeight: FontWeight.w800,
                            ),
                          ),
                          const SizedBox(width: 6),
                          Flexible(
                            child: Text(
                              label,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: TextStyle(
                                color: active ? Colors.black : CfColors.textPrimary,
                                fontSize: 10,
                                fontWeight: FontWeight.w600,
                              ),
                            ),
                          ),
                        ],
                      ),
                    ),
                  );
                },
              ),
            ),
            if (selected != null) ...[
              const SizedBox(height: 6),
              _PromptCard(slot: selected),
            ],
          ],
        ],
      ),
    );
  }
}

/// Prompt cutaway / B-roll biasa (penuh layar atau kartu).
String buildNormalGeneratePrompt(TimelineMedia slot) {
  if (slot.generateHint.isNotEmpty &&
      !slot.generateHint.toLowerCase().contains('behind') &&
      !slot.generateHint.toLowerCase().contains('talking-head') &&
      !slot.generateHint.toLowerCase().contains('newspaper clipping')) {
    return slot.generateHint;
  }
  final subject = slot.visual.isNotEmpty
      ? slot.visual
      : (slot.spoken.isNotEmpty ? slot.spoken : 'key spoken idea');
  return '3D motion graphics of $subject, macro close-up, shallow depth of field, soft directional light, '
      'subtle camera tilt and smooth zoom-in, crisp editorial style, vertical 9:16, 4k, 60fps.';
}

/// Prompt khusus layer belakang kepala (Premiere L2 / CapCut style).
String buildBehindGeneratePrompt(TimelineMedia slot) {
  final hint = slot.generateHint.trim();
  final low = hint.toLowerCase();
  if (hint.length >= 120 &&
      (low.contains('newspaper') ||
          low.contains('parallax') ||
          low.contains('halftone') ||
          low.contains('candlestick') ||
          low.contains('behind'))) {
    return hint;
  }

  final subject = slot.visual.isNotEmpty
      ? slot.visual
      : (slot.spoken.isNotEmpty ? slot.spoken : 'key spoken idea');
  final spokenBit = slot.spoken.isNotEmpty ? ' Spoken context: "${slot.spoken}".' : '';
  final numberBits = RegExp(r'(\d+[.,]?\d*\s*%?)')
      .allMatches(slot.spoken.isNotEmpty ? slot.spoken : subject)
      .map((m) => m.group(0)!.trim())
      .where((s) => s.isNotEmpty)
      .take(3)
      .toList();
  final pct = numberBits.isNotEmpty
      ? numberBits.map((n) => n.contains('%') ? n : '$n%').join(', ')
      : '0.56%, 12%, 3x';

  return '3D motion graphics background of monochrome black and white financial newspaper clippings, '
      'floating percentage numbers like "$pct", and minimalist candlestick charts arranged in a 3D parallax space. '
      'Subject motif: $subject.$spokenBit '
      'Subtle halftone dot texture, shallow depth of field with soft bokeh blur, low-key dark moody lighting, '
      'slow smooth camera pan and subtle tilt, dark background overlay aesthetic for compositing behind a talking head '
      '(black void / Screen-blend friendly), soft fade edges, vertical 9:16, 4k, 60fps.';
}

class _PromptCard extends StatefulWidget {
  const _PromptCard({required this.slot});

  final TimelineMedia slot;

  @override
  State<_PromptCard> createState() => _PromptCardState();
}

class _PromptCardState extends State<_PromptCard> {
  /// false = biasa, true = belakang
  late bool _behind;
  /// Prompt panjang dilipat default supaya timeline tidak overflow.
  bool _expanded = false;

  @override
  void initState() {
    super.initState();
    _behind = widget.slot.mode == 'behind' ||
        widget.slot.assetKind == 'chart' ||
        widget.slot.assetKind == 'number' ||
        widget.slot.assetKind == 'clock';
  }

  @override
  void didUpdateWidget(covariant _PromptCard old) {
    super.didUpdateWidget(old);
    if (old.slot.id != widget.slot.id) {
      _behind = widget.slot.mode == 'behind' ||
          widget.slot.assetKind == 'chart' ||
          widget.slot.assetKind == 'number' ||
          widget.slot.assetKind == 'clock';
      _expanded = false;
    }
  }

  void _copy(String prompt) {
    Clipboard.setData(ClipboardData(text: prompt));
    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(
        content: Text(
          _behind
              ? 'Prompt Belakang disalin — mode Belakang + ↺ Preview'
              : 'Prompt Biasa disalin',
        ),
        duration: const Duration(seconds: 2),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final slot = widget.slot;
    final prompt =
        _behind ? buildBehindGeneratePrompt(slot) : buildNormalGeneratePrompt(slot);
    final spoken = slot.spoken;
    final kindLabel = _behind ? 'Belakang' : 'Biasa';

    return Container(
      padding: const EdgeInsets.fromLTRB(8, 4, 6, 4),
      decoration: BoxDecoration(
        color: CfColors.surfaceRaised,
        borderRadius: BorderRadius.circular(8),
        border: Border.all(color: CfColors.border),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        mainAxisSize: MainAxisSize.min,
        children: [
          InkWell(
            onTap: () => setState(() => _expanded = !_expanded),
            borderRadius: BorderRadius.circular(4),
            child: Row(
              children: [
                Icon(
                  _expanded ? LucideIcons.chevronDown : LucideIcons.chevronRight,
                  size: 14,
                  color: const Color(0xFF2DD4BF),
                ),
                const SizedBox(width: 4),
                const Icon(LucideIcons.clipboardCopy, size: 12, color: Color(0xFF2DD4BF)),
                const SizedBox(width: 6),
                Expanded(
                  child: Text(
                    _expanded
                        ? 'Prompt generate'
                        : 'Prompt · $kindLabel · ketuk untuk buka',
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(
                      color: Color(0xFF5EEAD4),
                      fontSize: 10,
                      fontWeight: FontWeight.w700,
                    ),
                  ),
                ),
                InkWell(
                  onTap: () => _copy(prompt),
                  borderRadius: BorderRadius.circular(4),
                  child: const Padding(
                    padding: EdgeInsets.symmetric(horizontal: 6, vertical: 2),
                    child: Text(
                      'Salin',
                      style: TextStyle(
                        color: CfColors.textPrimary,
                        fontSize: 10.5,
                        fontWeight: FontWeight.w700,
                      ),
                    ),
                  ),
                ),
              ],
            ),
          ),
          if (!_expanded)
            Padding(
              padding: const EdgeInsets.only(left: 18, top: 2),
              child: Text(
                prompt,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: const TextStyle(color: CfColors.textTertiary, fontSize: 10),
              ),
            )
          else ...[
            const SizedBox(height: 6),
            Row(
              children: [
                _PromptKindChip(
                  label: 'Generate biasa',
                  selected: !_behind,
                  onTap: () => setState(() => _behind = false),
                ),
                const SizedBox(width: 6),
                _PromptKindChip(
                  label: 'Generate belakang',
                  selected: _behind,
                  onTap: () => setState(() => _behind = true),
                ),
              ],
            ),
            const SizedBox(height: 6),
            ConstrainedBox(
              constraints: const BoxConstraints(maxHeight: 96),
              child: SingleChildScrollView(
                child: Text(
                  prompt,
                  style: const TextStyle(
                    color: CfColors.textPrimary,
                    fontSize: 11,
                    height: 1.35,
                  ),
                ),
              ),
            ),
            if (_behind) ...[
              const SizedBox(height: 4),
              const Text(
                'Tab Media → Belakang → ↺ Preview (L1 pembicara · L2 3D · L3 matte).',
                maxLines: 2,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(color: CfColors.textTertiary, fontSize: 10, height: 1.3),
              ),
            ],
            if (spoken.isNotEmpty) ...[
              const SizedBox(height: 2),
              Text(
                'Saat bilang: “$spoken”',
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: const TextStyle(
                  color: CfColors.textTertiary,
                  fontSize: 10,
                  fontStyle: FontStyle.italic,
                ),
              ),
            ],
          ],
        ],
      ),
    );
  }
}

class _PromptKindChip extends StatelessWidget {
  const _PromptKindChip({
    required this.label,
    required this.selected,
    required this.onTap,
  });

  final String label;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return InkWell(
      onTap: onTap,
      borderRadius: BorderRadius.circular(6),
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
        decoration: BoxDecoration(
          color: selected ? const Color(0xFF14B8A6) : CfColors.surface,
          borderRadius: BorderRadius.circular(6),
          border: Border.all(
            color: selected ? const Color(0xFF14B8A6) : CfColors.border,
          ),
        ),
        child: Text(
          label,
          style: TextStyle(
            color: selected ? Colors.black : CfColors.textSecondary,
            fontSize: 10,
            fontWeight: FontWeight.w700,
          ),
        ),
      ),
    );
  }
}
