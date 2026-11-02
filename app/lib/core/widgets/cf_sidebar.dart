// Bilah navigasi samping (Rail 80dp dan Sidebar 240dp) untuk Desktop & Tablet.
// Lihat DESIGN.md §4.10.

import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';
import '../theme/cf_colors.dart';
import '../theme/cf_radius.dart';
import '../theme/cf_space.dart';

class CfSidebar extends StatelessWidget {
  const CfSidebar({
    super.key,
    required this.currentIndex,
    required this.onTap,
    this.isRail = false,
  });

  final int currentIndex;
  final ValueChanged<int> onTap;
  final bool isRail;

  @override
  Widget build(BuildContext context) {
    final width = isRail ? 80.0 : 240.0;

    return Container(
      width: width,
      decoration: const BoxDecoration(
        color: CfColors.surface,
        border: Border(
          right: BorderSide(color: CfColors.border, width: 1),
        ),
      ),
      child: Column(
        children: [
          // Header Logo ClipForge
          Padding(
            padding: const EdgeInsets.all(CfSpace.s4),
            child: Row(
              children: [
                Container(
                  width: 36,
                  height: 36,
                  decoration: BoxDecoration(
                    color: CfColors.brandContainer,
                    borderRadius: CfRadius.bMd,
                  ),
                  child: const Center(
                    child: Icon(
                      LucideIcons.scissors,
                      size: 20,
                      color: CfColors.brand,
                    ),
                  ),
                ),
                if (!isRail) ...[
                  const SizedBox(width: CfSpace.s3),
                  const Text(
                    'ClipForge',
                    style: TextStyle(
                      color: CfColors.textPrimary,
                      fontSize: 16,
                      fontWeight: FontWeight.bold,
                      letterSpacing: -0.5,
                    ),
                  ),
                ],
              ],
            ),
          ),
          const Divider(),
          // Item navigasi
          Expanded(
            child: ListView(
              padding: const EdgeInsets.symmetric(
                vertical: CfSpace.s3,
                horizontal: CfSpace.s2,
              ),
              children: [
                _SidebarItem(
                  icon: LucideIcons.home,
                  label: 'Home',
                  isSelected: currentIndex == 0,
                  isRail: isRail,
                  onTap: () => onTap(0),
                ),
                _SidebarItem(
                  icon: LucideIcons.clapperboard,
                  label: 'Studio & Review',
                  isSelected: currentIndex == 1,
                  isRail: isRail,
                  onTap: () => onTap(1),
                ),
                _SidebarItem(
                  icon: LucideIcons.calendar,
                  label: 'Jadwal Upload',
                  isSelected: currentIndex == 2,
                  isRail: isRail,
                  onTap: () => onTap(2),
                ),
                _SidebarItem(
                  icon: LucideIcons.barChart2,
                  label: 'Analytics',
                  isSelected: currentIndex == 3,
                  isRail: isRail,
                  onTap: () => onTap(3),
                ),
                _SidebarItem(
                  icon: LucideIcons.settings,
                  label: 'Pengaturan',
                  isSelected: currentIndex == 4,
                  isRail: isRail,
                  onTap: () => onTap(4),
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

class _SidebarItem extends StatelessWidget {
  const _SidebarItem({
    required this.icon,
    required this.label,
    required this.isSelected,
    required this.isRail,
    required this.onTap,
  });

  final IconData icon;
  final String label;
  final bool isSelected;
  final bool isRail;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final bgColor = isSelected ? CfColors.surfaceHigh : Colors.transparent;
    final fgColor = isSelected ? CfColors.textPrimary : CfColors.textSecondary;
    final iconColor = isSelected ? CfColors.brand : CfColors.textSecondary;

    if (isRail) {
      return Padding(
        padding: const EdgeInsets.symmetric(vertical: 4),
        child: InkWell(
          onTap: onTap,
          borderRadius: CfRadius.bMd,
          child: Container(
            padding: const EdgeInsets.symmetric(vertical: 10),
            decoration: BoxDecoration(
              color: bgColor,
              borderRadius: CfRadius.bMd,
            ),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                Icon(icon, size: 20, color: iconColor),
                const SizedBox(height: 4),
                Text(
                  label,
                  style: TextStyle(
                    color: fgColor,
                    fontSize: 10,
                    fontWeight: isSelected ? FontWeight.w600 : FontWeight.w400,
                  ),
                  textAlign: TextAlign.center,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                ),
              ],
            ),
          ),
        ),
      );
    }

    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 2),
      child: Material(
        color: bgColor,
        borderRadius: CfRadius.bMd,
        child: InkWell(
          onTap: onTap,
          borderRadius: CfRadius.bMd,
          child: Container(
            height: 44,
            padding: const EdgeInsets.symmetric(horizontal: CfSpace.s3),
            child: Row(
              children: [
                Icon(icon, size: 18, color: iconColor),
                const SizedBox(width: CfSpace.s3),
                Expanded(
                  child: Text(
                    label,
                    style: TextStyle(
                      color: fgColor,
                      fontSize: 13,
                      fontWeight: isSelected ? FontWeight.w600 : FontWeight.w400,
                    ),
                  ),
                ),
                if (isSelected)
                  Container(
                    width: 3,
                    height: 16,
                    decoration: BoxDecoration(
                      color: CfColors.brand,
                      borderRadius: CfRadius.bPill,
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

