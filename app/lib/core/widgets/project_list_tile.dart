// Baris item proyek (Projects list tile) persis seperti referensi screenshot.
// Lihat DESIGN.md §4.5 dan §2.

import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';
import '../theme/cf_colors.dart';
import '../theme/cf_radius.dart';
import '../theme/cf_space.dart';
import 'cf_thumbnail.dart';

class ProjectListTile extends StatelessWidget {
  const ProjectListTile({
    super.key,
    required this.title,
    required this.dateText,
    required this.fileSizeText,
    this.sourceId,
    this.thumbnailUrl,
    this.onTap,
    this.onMenuTap,
    this.onAdjustClipCount,
    this.onExportPack,
    this.onDelete,
  });

  final String title;
  final String dateText;
  final String fileSizeText;
  final String? sourceId;
  final String? thumbnailUrl;
  final VoidCallback? onTap;
  final VoidCallback? onMenuTap;

  /// Bila diisi, menu titik tiga menampilkan "Ubah jumlah klip".
  final VoidCallback? onAdjustClipCount;

  /// Unduh ZIP config proyek (edit + media + transkrip, tanpa video).
  final VoidCallback? onExportPack;

  /// Bila diisi, menu titik tiga menampilkan "Hapus proyek".
  final VoidCallback? onDelete;

  @override
  Widget build(BuildContext context) {
    return Material(
      color: Colors.transparent,
      child: InkWell(
        onTap: onTap,
        borderRadius: CfRadius.bMd,
        child: Padding(
          padding: const EdgeInsets.symmetric(
            vertical: CfSpace.s2,
            horizontal: CfSpace.s1,
          ),
          child: Row(
            children: [
              // Thumbnail 64x64 nyata dari video
              sourceId != null
                  ? CfThumbnail(
                      sourceId: sourceId,
                      width: 64,
                      height: 64,
                      showPlayIcon: false,
                    )
                  : Container(
                      width: 64,
                      height: 64,
                      decoration: BoxDecoration(
                        color: CfColors.surfaceRaised,
                        borderRadius: CfRadius.bMd,
                        border: Border.all(color: CfColors.border),
                      ),
                      child: const Center(
                        child: Icon(
                          LucideIcons.film,
                          size: 24,
                          color: CfColors.textTertiary,
                        ),
                      ),
                    ),
              const SizedBox(width: CfSpace.s3),
              // Judul dan metadata
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      title,
                      style: const TextStyle(
                        color: CfColors.textPrimary,
                        fontSize: 14,
                        fontWeight: FontWeight.w600,
                      ),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                    ),
                    const SizedBox(height: 4),
                    Text(
                      dateText,
                      style: const TextStyle(
                        color: CfColors.textTertiary,
                        fontSize: 12,
                      ),
                    ),
                    const SizedBox(height: 2),
                    Text(
                      fileSizeText,
                      style: const TextStyle(
                        color: CfColors.textTertiary,
                        fontSize: 11,
                        fontFamily: 'GeistMono',
                      ),
                    ),
                  ],
                ),
              ),
              // Menu titik tiga (more vertical)
              if (onAdjustClipCount != null ||
                  onExportPack != null ||
                  onDelete != null)
                PopupMenuButton<String>(
                  tooltip: 'Opsi proyek',
                  color: CfColors.surfaceHigh,
                  icon: const Icon(
                    LucideIcons.moreVertical,
                    size: 18,
                    color: CfColors.textSecondary,
                  ),
                  onSelected: (v) {
                    if (v == 'clip_count') onAdjustClipCount?.call();
                    if (v == 'export') onExportPack?.call();
                    if (v == 'delete') onDelete?.call();
                  },
                  itemBuilder: (_) => [
                    if (onAdjustClipCount != null)
                      const PopupMenuItem(
                        value: 'clip_count',
                        height: 36,
                        child: Row(
                          children: [
                            Icon(LucideIcons.layers, size: 15, color: CfColors.brand),
                            SizedBox(width: 10),
                            Expanded(
                              child: Text(
                                'Ubah jumlah klip',
                                overflow: TextOverflow.ellipsis,
                                style: TextStyle(fontSize: 13, color: CfColors.textPrimary),
                              ),
                            ),
                          ],
                        ),
                      ),
                    if (onExportPack != null)
                      const PopupMenuItem(
                        value: 'export',
                        height: 36,
                        child: Row(
                          children: [
                            Icon(LucideIcons.download, size: 15, color: CfColors.brand),
                            SizedBox(width: 10),
                            Expanded(
                              child: Text(
                                'Download sebagai ZIP',
                                overflow: TextOverflow.ellipsis,
                                style: TextStyle(fontSize: 13, color: CfColors.textPrimary),
                              ),
                            ),
                          ],
                        ),
                      ),
                    if (onDelete != null)
                      const PopupMenuItem(
                        value: 'delete',
                        height: 36,
                        child: Row(
                          children: [
                            Icon(LucideIcons.trash2, size: 15, color: Colors.redAccent),
                            SizedBox(width: 10),
                            Expanded(
                              child: Text(
                                'Hapus proyek',
                                overflow: TextOverflow.ellipsis,
                                style: TextStyle(fontSize: 13, color: Colors.redAccent),
                              ),
                            ),
                          ],
                        ),
                      ),
                  ],
                )
              else
                IconButton(
                  icon: const Icon(
                    LucideIcons.moreVertical,
                    size: 18,
                    color: CfColors.textSecondary,
                  ),
                  tooltip: 'Opsi proyek',
                  onPressed: onMenuTap,
                ),
            ],
          ),
        ),
      ),
    );
  }
}

