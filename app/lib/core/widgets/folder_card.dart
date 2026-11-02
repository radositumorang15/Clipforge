// Kartu folder dengan aksen brand (mint/teal) persis seperti referensi screenshot.
// Lihat DESIGN.md §4.5 dan §2.

import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';
import '../theme/cf_colors.dart';
import '../theme/cf_radius.dart';
import '../theme/cf_space.dart';

class FolderCard extends StatelessWidget {
  const FolderCard({
    super.key,
    required this.name,
    required this.itemCount,
    this.onTap,
  });

  final String name;
  final int itemCount;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    return InkWell(
      onTap: onTap,
      borderRadius: CfRadius.bLg,
      child: Container(
        width: 140,
        padding: const EdgeInsets.all(CfSpace.s3),
        decoration: BoxDecoration(
          color: CfColors.surface,
          borderRadius: CfRadius.bLg,
          border: Border.all(color: CfColors.border),
        ),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          mainAxisSize: MainAxisSize.min,
          children: [
            // Ikon folder warna aksen brand (mint/teal #2FD3B7) persis screenshot
            Container(
              width: double.infinity,
              height: 54,
              decoration: BoxDecoration(
                color: CfColors.brand,
                borderRadius: CfRadius.bMd,
              ),
              child: Stack(
                children: [
                  // Tab tab kecil di atas kiri folder
                  Positioned(
                    top: 6,
                    left: 8,
                    child: Container(
                      width: 24,
                      height: 5,
                      decoration: BoxDecoration(
                        color: Colors.white.withValues(alpha: 0.3),
                        borderRadius: BorderRadius.circular(2),
                      ),
                    ),
                  ),
                  const Center(
                    child: Icon(
                      LucideIcons.folder,
                      color: CfColors.onAccent,
                      size: 28,
                    ),
                  ),
                ],
              ),
            ),
            const SizedBox(height: CfSpace.s2),
            Text(
              name,
              style: const TextStyle(
                color: CfColors.textPrimary,
                fontSize: 13,
                fontWeight: FontWeight.w600,
              ),
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
            ),
            const SizedBox(height: 2),
            Text(
              '$itemCount items',
              style: const TextStyle(
                color: CfColors.textTertiary,
                fontSize: 11,
              ),
            ),
          ],
        ),
      ),
    );
  }
}
