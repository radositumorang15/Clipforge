import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';

import '../../../core/models/clip.dart';
import '../../../core/theme/cf_colors.dart';
import '../providers/thumbnail_studio_controller.dart';
import 'thumbnail_picker_dialog.dart';

/// Isolated top-bar action button for Thumbnail Studio inside EditorScreen.
/// Keeps EditorScreen video playback state completely isolated from Thumbnail Studio state.
class GenerateThumbnailAction extends ConsumerWidget {
  const GenerateThumbnailAction({
    super.key,
    required this.clip,
  });

  final Clip? clip;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final isBusy = ref.watch(
      thumbnailStudioProvider.select((s) => s.isBusy),
    );
    final enabled = clip != null && !isBusy;

    return Padding(
      padding: const EdgeInsets.only(top: 10, bottom: 10, right: 8),
      child: OutlinedButton.icon(
        style: OutlinedButton.styleFrom(
          foregroundColor: CfColors.textPrimary,
          side: const BorderSide(color: CfColors.border),
          padding: const EdgeInsets.symmetric(horizontal: 12),
          shape: RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(20),
          ),
        ),
        onPressed: !enabled
            ? null
            : () {
                final c = clip!;
                final specRatio = c.editSpec?['aspect_ratio'] as String?;
                final defaultRatio =
                    specRatio == '16:9' || c.cropMode == 'letterbox_16_9'
                        ? '16:9'
                        : '9:16';
                showDialog<void>(
                  context: context,
                  builder: (_) => ThumbnailPickerDialog(
                    projectId: c.sourceId,
                    sourceId: c.sourceId,
                    clipId: c.id,
                    startMs: c.startMs,
                    endMs: c.endMs,
                    initialAspectRatio: defaultRatio,
                  ),
                );
              },
        icon: isBusy
            ? const SizedBox(
                width: 14,
                height: 14,
                child: CircularProgressIndicator(strokeWidth: 2),
              )
            : const Icon(LucideIcons.imagePlus, size: 15),
        label: const Text(
          'Generate Thumbnail',
          style: TextStyle(fontSize: 12, fontWeight: FontWeight.w600),
        ),
      ),
    );
  }
}
