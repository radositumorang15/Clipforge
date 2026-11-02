// Komponen tombol ClipForge sesuai DESIGN.md §4.1.

import 'package:flutter/material.dart';
import '../theme/cf_colors.dart';
import '../theme/cf_radius.dart';
import '../theme/cf_space.dart';

enum CfButtonVariant { primary, secondary, text, destructive }

/// Tombol standar ClipForge dengan varian primer, sekunder, teks, dan destruktif.
class CfButton extends StatelessWidget {
  const CfButton({
    super.key,
    required this.label,
    required this.onPressed,
    this.variant = CfButtonVariant.primary,
    this.icon,
    this.isLoading = false,
    this.isFullWidth = false,
    this.semanticLabel,
  });

  const CfButton.primary({
    super.key,
    required this.label,
    required this.onPressed,
    this.icon,
    this.isLoading = false,
    this.isFullWidth = false,
    this.semanticLabel,
  }) : variant = CfButtonVariant.primary;

  const CfButton.secondary({
    super.key,
    required this.label,
    required this.onPressed,
    this.icon,
    this.isLoading = false,
    this.isFullWidth = false,
    this.semanticLabel,
  }) : variant = CfButtonVariant.secondary;

  const CfButton.destructive({
    super.key,
    required this.label,
    required this.onPressed,
    this.icon,
    this.isLoading = false,
    this.isFullWidth = false,
    this.semanticLabel,
  }) : variant = CfButtonVariant.destructive;

  const CfButton.text({
    super.key,
    required this.label,
    required this.onPressed,
    this.icon,
    this.isLoading = false,
    this.isFullWidth = false,
    this.semanticLabel,
  }) : variant = CfButtonVariant.text;

  final String label;
  final VoidCallback? onPressed;
  final CfButtonVariant variant;
  final IconData? icon;
  final bool isLoading;
  final bool isFullWidth;
  final String? semanticLabel;

  @override
  Widget build(BuildContext context) {
    Color bgColor;
    Color fgColor;
    BorderSide borderSide = BorderSide.none;

    switch (variant) {
      case CfButtonVariant.primary:
        bgColor = CfColors.brand;
        fgColor = CfColors.onAccent;
        break;
      case CfButtonVariant.secondary:
        bgColor = CfColors.surfaceHigh;
        fgColor = CfColors.textPrimary;
        break;
      case CfButtonVariant.destructive:
        bgColor = CfColors.error.withValues(alpha: 0.16);
        fgColor = CfColors.error;
        break;
      case CfButtonVariant.text:
        bgColor = Colors.transparent;
        fgColor = CfColors.brand;
        break;
    }

    final isInteractive = onPressed != null && !isLoading;

    Widget content = Row(
      mainAxisSize: isFullWidth ? MainAxisSize.max : MainAxisSize.min,
      mainAxisAlignment: MainAxisAlignment.center,
      children: [
        if (isLoading) ...[
          SizedBox(
            width: 16,
            height: 16,
            child: CircularProgressIndicator(
              strokeWidth: 2,
              valueColor: AlwaysStoppedAnimation<Color>(fgColor),
            ),
          ),
          const SizedBox(width: CfSpace.s2),
        ] else if (icon != null) ...[
          Icon(icon, size: 18, color: fgColor),
          const SizedBox(width: CfSpace.s2),
        ],
        Flexible(
          child: Text(
            label,
            maxLines: 2,
            overflow: TextOverflow.ellipsis,
            textAlign: TextAlign.center,
            style: TextStyle(
              color: fgColor,
              fontSize: 14,
              fontWeight: FontWeight.w600,
            ),
          ),
        ),
      ],
    );

    return Semantics(
      button: true,
      label: semanticLabel ?? label,
      enabled: isInteractive,
      child: ConstrainedBox(
        constraints: BoxConstraints(
          minHeight: 48, // Memenuhi touch target HP (DESIGN.md §3.8)
          minWidth: isFullWidth ? double.infinity : 64,
        ),
        child: Material(
          color: isInteractive ? bgColor : CfColors.surfaceHigh,
          shape: RoundedRectangleBorder(
            borderRadius: CfRadius.bMd,
            side: borderSide,
          ),
          child: InkWell(
            onTap: isInteractive ? onPressed : null,
            borderRadius: CfRadius.bMd,
            child: Padding(
              padding: const EdgeInsets.symmetric(
                horizontal: CfSpace.s5,
                vertical: CfSpace.s3,
              ),
              child: content,
            ),
          ),
        ),
      ),
    );
  }
}

/// Ikon aksi cepat bulat dengan label di bawahnya (DESIGN.md §4.1).
/// Seperti di referensi screenshot: Camera, AI model, Retouch, Caption, AutoCut.
class CfActionButton extends StatelessWidget {
  const CfActionButton({
    super.key,
    required this.icon,
    required this.label,
    required this.onTap,
    this.semanticLabel,
  });

  final IconData icon;
  final String label;
  final VoidCallback onTap;
  final String? semanticLabel;

  @override
  Widget build(BuildContext context) {
    return Semantics(
      button: true,
      label: semanticLabel ?? label,
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          Material(
            color: CfColors.fillChip,
            shape: const CircleBorder(),
            child: InkWell(
              onTap: onTap,
              customBorder: const CircleBorder(),
              child: SizedBox(
                width: 52,
                height: 52,
                child: Center(
                  child: Icon(icon, size: 22, color: CfColors.textPrimary),
                ),
              ),
            ),
          ),
          const SizedBox(height: CfSpace.s2),
          Text(
            label,
            style: const TextStyle(
              color: CfColors.textSecondary,
              fontSize: 11,
              fontWeight: FontWeight.w500,
            ),
            textAlign: TextAlign.center,
          ),
        ],
      ),
    );
  }
}
