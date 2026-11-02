// Bilah navigasi bawah untuk mode Compact (HP).
// Lihat DESIGN.md §4.10 dan referensi screenshot.

import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';
import '../theme/cf_colors.dart';
import '../theme/cf_space.dart';

class CfBottomNav extends StatelessWidget {
  const CfBottomNav({
    super.key,
    required this.currentIndex,
    required this.onTap,
    required this.onCenterAddTap,
  });

  final int currentIndex;
  final ValueChanged<int> onTap;
  final VoidCallback onCenterAddTap;

  @override
  Widget build(BuildContext context) {
    final bottomPadding = MediaQuery.paddingOf(context).bottom;

    return Container(
      decoration: const BoxDecoration(
        color: CfColors.bg,
        border: Border(
          top: BorderSide(color: CfColors.border, width: 1),
        ),
      ),
      padding: EdgeInsets.only(bottom: bottomPadding),
      height: 64 + bottomPadding,
      child: Row(
        mainAxisAlignment: MainAxisAlignment.spaceAround,
        children: [
          _NavItem(
            icon: LucideIcons.home,
            label: 'Home',
            isSelected: currentIndex == 0,
            onTap: () => onTap(0),
          ),
          _NavItem(
            icon: LucideIcons.clapperboard,
            label: 'Studio',
            isSelected: currentIndex == 1,
            onTap: () => onTap(1),
          ),
          // Tombol Tambah (+) tengah persis seperti referensi screenshot
          Semantics(
            button: true,
            label: 'Buat proyek baru',
            child: GestureDetector(
              onTap: onCenterAddTap,
              child: Container(
                width: 44,
                height: 44,
                decoration: const BoxDecoration(
                  color: CfColors.textPrimary, // Putih
                  shape: BoxShape.circle,
                ),
                child: const Center(
                  child: Icon(
                    LucideIcons.plus,
                    size: 24,
                    color: CfColors.bg, // Gelap
                  ),
                ),
              ),
            ),
          ),
          _NavItem(
            icon: LucideIcons.calendar,
            label: 'Jadwal',
            isSelected: currentIndex == 2,
            onTap: () => onTap(2),
          ),
          _NavItem(
            icon: LucideIcons.settings,
            label: 'Pengaturan',
            isSelected: currentIndex == 3,
            onTap: () => onTap(3),
          ),
        ],
      ),
    );
  }
}

class _NavItem extends StatelessWidget {
  const _NavItem({
    required this.icon,
    required this.label,
    required this.isSelected,
    required this.onTap,
  });

  final IconData icon;
  final String label;
  final bool isSelected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final color = isSelected ? CfColors.textPrimary : CfColors.textSecondary;

    return InkWell(
      onTap: onTap,
      borderRadius: BorderRadius.circular(8),
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: CfSpace.s3, vertical: 4),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(icon, size: 22, color: color),
            const SizedBox(height: 3),
            Text(
              label,
              style: TextStyle(
                color: color,
                fontSize: 10,
                fontWeight: isSelected ? FontWeight.w600 : FontWeight.w400,
              ),
            ),
            const SizedBox(height: 2),
            // Indikator brand dot saat aktif
            Container(
              width: 4,
              height: 4,
              decoration: BoxDecoration(
                color: isSelected ? CfColors.brand : Colors.transparent,
                shape: BoxShape.circle,
              ),
            ),
          ],
        ),
      ),
    );
  }
}

