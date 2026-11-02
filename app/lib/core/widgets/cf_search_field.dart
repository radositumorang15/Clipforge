// Kolom input pencarian ClipForge.
// Lihat DESIGN.md §4.3 dan referensi screenshot beranda.

import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';
import '../theme/cf_colors.dart';
import '../theme/cf_radius.dart';
import '../theme/cf_space.dart';

/// Field pencarian dengan varian banner (latar terang) atau normal (latar gelap surfaceRaised).
class CfSearchField extends StatelessWidget {
  const CfSearchField({
    super.key,
    this.controller,
    this.hintText = 'Search project or template...',
    this.isBannerStyle = false,
    this.onChanged,
    this.onSubmitted,
  });

  final TextEditingController? controller;
  final String hintText;
  final bool isBannerStyle;
  final ValueChanged<String>? onChanged;
  final ValueChanged<String>? onSubmitted;

  @override
  Widget build(BuildContext context) {
    if (isBannerStyle) {
      // Varian putih di banner beranda persis referensi screenshot
      return Container(
        height: 44,
        decoration: BoxDecoration(
          color: Colors.white,
          borderRadius: CfRadius.bPill,
          boxShadow: [
            BoxShadow(
              color: Colors.black.withValues(alpha: 0.15),
              blurRadius: 8,
              offset: const Offset(0, 2),
            ),
          ],
        ),
        padding: const EdgeInsets.symmetric(horizontal: CfSpace.s4),
        child: Row(
          children: [
            const Icon(
              LucideIcons.search,
              size: 18,
              color: Color(0xFF6B7280),
            ),
            const SizedBox(width: CfSpace.s3),
            Expanded(
              child: TextField(
                controller: controller,
                onChanged: onChanged,
                onSubmitted: onSubmitted,
                style: const TextStyle(
                  color: Color(0xFF111827),
                  fontSize: 14,
                ),
                decoration: InputDecoration(
                  hintText: hintText,
                  hintStyle: const TextStyle(
                    color: Color(0xFF9CA3AF),
                    fontSize: 13,
                  ),
                  border: InputBorder.none,
                  enabledBorder: InputBorder.none,
                  focusedBorder: InputBorder.none,
                  isDense: true,
                  contentPadding: EdgeInsets.zero,
                  filled: false,
                ),
              ),
            ),
          ],
        ),
      );
    }

    // Varian standar gelap
    return TextField(
      controller: controller,
      onChanged: onChanged,
      onSubmitted: onSubmitted,
      style: const TextStyle(color: CfColors.textPrimary, fontSize: 14),
      decoration: InputDecoration(
        hintText: hintText,
        prefixIcon: const Icon(
          LucideIcons.search,
          size: 18,
          color: CfColors.textTertiary,
        ),
        filled: true,
        fillColor: CfColors.surfaceRaised,
        contentPadding: const EdgeInsets.symmetric(
          horizontal: CfSpace.s4,
          vertical: CfSpace.s3,
        ),
        border: const OutlineInputBorder(
          borderRadius: CfRadius.bMd,
          borderSide: BorderSide.none,
        ),
        focusedBorder: const OutlineInputBorder(
          borderRadius: CfRadius.bMd,
          borderSide: BorderSide(color: CfColors.brand, width: 2),
        ),
      ),
    );
  }
}
