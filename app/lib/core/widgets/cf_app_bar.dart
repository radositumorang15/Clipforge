// AppBar kustom ClipForge dengan gaya seragam.
// Lihat DESIGN.md §4.10 dan §3.1.

import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';
import '../theme/cf_colors.dart';

class CfAppBar extends StatelessWidget implements PreferredSizeWidget {
  const CfAppBar({
    super.key,
    required this.title,
    this.subtitle,
    this.leading,
    this.actions,
    this.showBackButton = true,
    this.onBack,
  });

  final String title;
  final String? subtitle;
  final Widget? leading;
  final List<Widget>? actions;
  final bool showBackButton;
  final VoidCallback? onBack;

  @override
  Size get preferredSize => const Size.fromHeight(56);

  @override
  Widget build(BuildContext context) {
    Widget? leadingWidget = leading;
    if (leadingWidget == null && showBackButton && Navigator.canPop(context)) {
      leadingWidget = IconButton(
        icon: const Icon(LucideIcons.chevronLeft, color: CfColors.textPrimary),
        tooltip: 'Kembali',
        onPressed: onBack ?? () => Navigator.maybePop(context),
      );
    }

    return AppBar(
      backgroundColor: CfColors.bg,
      elevation: 0,
      scrolledUnderElevation: 0,
      centerTitle: true,
      leading: leadingWidget,
      title: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          Text(
            title,
            style: const TextStyle(
              color: CfColors.textPrimary,
              fontSize: 16,
              fontWeight: FontWeight.w600,
            ),
          ),
          if (subtitle != null)
            Text(
              subtitle!,
              style: const TextStyle(
                color: CfColors.textTertiary,
                fontSize: 11,
              ),
            ),
        ],
      ),
      actions: actions,
      bottom: const PreferredSize(
        preferredSize: Size.fromHeight(1),
        child: Divider(color: CfColors.border, height: 1, thickness: 1),
      ),
    );
  }
}

