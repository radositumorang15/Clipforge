// Komponen chip dan tag status untuk ClipForge.
// Lihat DESIGN.md §4.2.

import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';
import '../theme/cf_colors.dart';
import '../theme/cf_radius.dart';
import '../theme/cf_space.dart';

/// Jenis tag status semantik.
enum CfStatusType {
  done(
    label: 'Selesai',
    color: CfColors.success,
    icon: LucideIcons.checkCircle2,
  ),
  failed(
    label: 'Gagal',
    color: CfColors.error,
    icon: LucideIcons.alertCircle,
  ),
  queued(
    label: 'Antre',
    color: CfColors.info,
    icon: LucideIcons.clock,
  ),
  running(
    label: 'Memproses',
    color: CfColors.brand,
    icon: LucideIcons.loader2,
  ),
  warning(
    label: 'Peringatan',
    color: CfColors.warning,
    icon: LucideIcons.alertTriangle,
  ),
  cancelled(
    label: 'Dibatalkan',
    color: CfColors.textTertiary,
    icon: LucideIcons.ban,
  );

  const CfStatusType({
    required this.label,
    required this.color,
    required this.icon,
  });

  final String label;
  final Color color;
  final IconData icon;
}

/// Chip tombol filter atau tag status.
class CfChip extends StatelessWidget {
  const CfChip({
    super.key,
    required this.label,
    this.isActive = false,
    this.icon,
    this.onTap,
  }) : statusType = null;

  CfChip.status({
    super.key,
    required this.statusType,
    String? customLabel,
    this.onTap,
  })  : label = customLabel ?? (statusType?.label ?? ''),
        isActive = false,
        icon = statusType?.icon;

  final String label;
  final bool isActive;
  final IconData? icon;
  final VoidCallback? onTap;
  final CfStatusType? statusType;

  @override
  Widget build(BuildContext context) {
    // Tag status semantik (16% opacity background)
    if (statusType != null) {
      final color = statusType!.color;
      return Material(
        color: color.withValues(alpha: 0.16),
        borderRadius: CfRadius.bPill,
        child: InkWell(
          onTap: onTap,
          borderRadius: CfRadius.bPill,
          child: Container(
            height: 32,
            padding: const EdgeInsets.symmetric(horizontal: CfSpace.s3),
            alignment: Alignment.center,
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                Icon(icon, size: 14, color: color),
                const SizedBox(width: CfSpace.s1),
                Text(
                  label,
                  style: TextStyle(
                    color: color,
                    fontSize: 12,
                    fontWeight: FontWeight.w600,
                  ),
                ),
              ],
            ),
          ),
        ),
      );
    }

    // Chip filter aktif/tidak aktif biasa
    final bgColor = isActive ? CfColors.brandContainer : CfColors.fillChip;
    final textColor = isActive ? CfColors.brand : CfColors.textSecondary;
    final iconColor = isActive ? CfColors.brand : CfColors.textSecondary;

    return Material(
      color: bgColor,
      borderRadius: CfRadius.bPill,
      child: InkWell(
        onTap: onTap,
        borderRadius: CfRadius.bPill,
        child: Container(
          height: 32,
          padding: const EdgeInsets.symmetric(horizontal: CfSpace.s4),
          alignment: Alignment.center,
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              if (icon != null) ...[
                Icon(icon, size: 14, color: iconColor),
                const SizedBox(width: CfSpace.s1),
              ],
              Text(
                label,
                style: TextStyle(
                  color: textColor,
                  fontSize: 12,
                  fontWeight: isActive ? FontWeight.w600 : FontWeight.w500,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
