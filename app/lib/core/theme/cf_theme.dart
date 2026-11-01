// ThemeData utama aplikasi ClipForge (dark-only).
// Menggabungkan semua token dari cf_colors, cf_radius, cf_track_colors, cf_typography.
// Lihat DESIGN.md §8.3.

import 'package:flutter/material.dart';

import 'cf_colors.dart';
import 'cf_radius.dart';
import 'cf_track_colors.dart';
import 'cf_typography.dart';

/// Membangun [ThemeData] gelap untuk ClipForge.
ThemeData buildCfTheme() {
  // ── ColorScheme ────────────────────────────────────────────────────────────
  const scheme = ColorScheme(
    brightness: Brightness.dark,
    primary: CfColors.brand,
    onPrimary: CfColors.onAccent,
    secondary: CfColors.selection,
    onSecondary: CfColors.onAccent,
    error: CfColors.error,
    onError: CfColors.onAccent,
    surface: CfColors.surface,
    onSurface: CfColors.textPrimary,
    surfaceContainerLowest: CfColors.bg,
    surfaceContainer: CfColors.surfaceRaised,
    surfaceContainerHighest: CfColors.surfaceHigh,
    outline: CfColors.borderStrong,
    outlineVariant: CfColors.border,
  );

  final textTheme = CfTypography.textTheme();

  return ThemeData(
    useMaterial3: true,
    brightness: Brightness.dark,
    colorScheme: scheme,
    scaffoldBackgroundColor: CfColors.bg,
    textTheme: textTheme,

    // ── ThemeExtension ─────────────────────────────────────────────────────
    extensions: const <ThemeExtension>[
      CfTrackColors.standard,
    ],

    // ── Divider ────────────────────────────────────────────────────────────
    dividerTheme: const DividerThemeData(
      color: CfColors.border,
      thickness: 1,
      space: 1,
    ),

    // ── Card ───────────────────────────────────────────────────────────────
    cardTheme: const CardThemeData(
      color: CfColors.surface,
      elevation: 0,
      margin: EdgeInsets.zero,
      shape: RoundedRectangleBorder(
        borderRadius: CfRadius.bLg,
      ),
    ),

    // ── Input ──────────────────────────────────────────────────────────────
    inputDecorationTheme: InputDecorationTheme(
      filled: true,
      fillColor: CfColors.surfaceRaised,
      contentPadding: const EdgeInsets.symmetric(horizontal: 16, vertical: 14),
      border: const OutlineInputBorder(
        borderRadius: CfRadius.bMd,
        borderSide: BorderSide.none,
      ),
      enabledBorder: const OutlineInputBorder(
        borderRadius: CfRadius.bMd,
        borderSide: BorderSide.none,
      ),
      focusedBorder: const OutlineInputBorder(
        borderRadius: CfRadius.bMd,
        borderSide: BorderSide(color: CfColors.brand, width: 2),
      ),
      errorBorder: const OutlineInputBorder(
        borderRadius: CfRadius.bMd,
        borderSide: BorderSide(color: CfColors.error, width: 1),
      ),
      focusedErrorBorder: const OutlineInputBorder(
        borderRadius: CfRadius.bMd,
        borderSide: BorderSide(color: CfColors.error, width: 2),
      ),
      hintStyle: textTheme.bodyMedium?.copyWith(color: CfColors.textTertiary),
      labelStyle: textTheme.bodyMedium?.copyWith(color: CfColors.textSecondary),
      errorStyle: textTheme.bodySmall?.copyWith(color: CfColors.error),
    ),

    // ── FilledButton (primer) ──────────────────────────────────────────────
    filledButtonTheme: FilledButtonThemeData(
      style: FilledButton.styleFrom(
        backgroundColor: CfColors.brand,
        foregroundColor: CfColors.onAccent,
        disabledBackgroundColor: CfColors.surfaceHigh,
        disabledForegroundColor: CfColors.textDisabled,
        minimumSize: const Size(64, 48),
        padding: const EdgeInsets.symmetric(horizontal: 24, vertical: 12),
        textStyle: CfTypography.label,
        shape: const RoundedRectangleBorder(
          borderRadius: CfRadius.bMd,
        ),
      ),
    ),

    // ── OutlinedButton (sekunder) ──────────────────────────────────────────
    outlinedButtonTheme: OutlinedButtonThemeData(
      style: OutlinedButton.styleFrom(
        foregroundColor: CfColors.textPrimary,
        backgroundColor: CfColors.surfaceHigh,
        disabledForegroundColor: CfColors.textDisabled,
        minimumSize: const Size(64, 48),
        padding: const EdgeInsets.symmetric(horizontal: 24, vertical: 12),
        textStyle: CfTypography.label,
        shape: const RoundedRectangleBorder(
          borderRadius: CfRadius.bMd,
        ),
        side: BorderSide.none,
      ),
    ),

    // ── TextButton (tersier) ───────────────────────────────────────────────
    textButtonTheme: TextButtonThemeData(
      style: TextButton.styleFrom(
        foregroundColor: CfColors.brand,
        minimumSize: const Size(64, 48),
        padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 12),
        textStyle: CfTypography.label,
        shape: const RoundedRectangleBorder(
          borderRadius: CfRadius.bMd,
        ),
      ),
    ),

    // ── IconButton ─────────────────────────────────────────────────────────
    iconButtonTheme: IconButtonThemeData(
      style: IconButton.styleFrom(
        foregroundColor: CfColors.textPrimary,
        minimumSize: const Size(48, 48),
      ),
    ),

    // ── Chip ───────────────────────────────────────────────────────────────
    chipTheme: ChipThemeData(
      backgroundColor: CfColors.fillChip,
      selectedColor: CfColors.brandContainer,
      labelStyle: CfTypography.label,
      secondaryLabelStyle:
          CfTypography.label.copyWith(color: CfColors.brand),
      side: BorderSide.none,
      shape: const RoundedRectangleBorder(
        borderRadius: CfRadius.bPill,
      ),
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
    ),

    // ── AppBar ─────────────────────────────────────────────────────────────
    appBarTheme: AppBarTheme(
      backgroundColor: CfColors.bg,
      surfaceTintColor: Colors.transparent,
      elevation: 0,
      titleTextStyle: CfTypography.title,
      iconTheme: const IconThemeData(
        color: CfColors.textPrimary,
        size: 24,
      ),
    ),

    // ── BottomNav ──────────────────────────────────────────────────────────
    bottomNavigationBarTheme: const BottomNavigationBarThemeData(
      backgroundColor: CfColors.surface,
      selectedItemColor: CfColors.textPrimary,
      unselectedItemColor: CfColors.textSecondary,
      type: BottomNavigationBarType.fixed,
      elevation: 0,
    ),

    // ── NavigationRail ─────────────────────────────────────────────────────
    navigationRailTheme: const NavigationRailThemeData(
      backgroundColor: CfColors.surface,
      selectedIconTheme: IconThemeData(color: CfColors.brand, size: 24),
      unselectedIconTheme:
          IconThemeData(color: CfColors.textSecondary, size: 24),
      indicatorColor: CfColors.brandContainer,
    ),

    // ── Dialog & BottomSheet ───────────────────────────────────────────────
    dialogTheme: const DialogThemeData(
      backgroundColor: CfColors.surfaceRaised,
      shape: RoundedRectangleBorder(borderRadius: CfRadius.bXl),
      elevation: 0,
    ),
    bottomSheetTheme: const BottomSheetThemeData(
      backgroundColor: CfColors.surfaceRaised,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.vertical(top: CfRadius.xl),
      ),
      elevation: 0,
    ),

    // ── Snackbar ───────────────────────────────────────────────────────────
    snackBarTheme: SnackBarThemeData(
      backgroundColor: CfColors.surfaceHigh,
      contentTextStyle:
          CfTypography.body.copyWith(color: CfColors.textPrimary),
      shape: const RoundedRectangleBorder(borderRadius: CfRadius.bMd),
      behavior: SnackBarBehavior.floating,
    ),

    // ── Tooltip ────────────────────────────────────────────────────────────
    tooltipTheme: TooltipThemeData(
      decoration: BoxDecoration(
        color: CfColors.surfaceHigh,
        borderRadius: CfRadius.bSm,
      ),
      textStyle: CfTypography.caption.copyWith(color: CfColors.textPrimary),
    ),

    // ── Switch ─────────────────────────────────────────────────────────────
    switchTheme: SwitchThemeData(
      thumbColor: WidgetStateProperty.resolveWith((states) {
        if (states.contains(WidgetState.selected)) {
          return CfColors.onAccent;
        }
        return CfColors.textSecondary;
      }),
      trackColor: WidgetStateProperty.resolveWith((states) {
        if (states.contains(WidgetState.selected)) {
          return CfColors.brand;
        }
        return CfColors.surfaceHigh;
      }),
    ),

    // ── Slider ─────────────────────────────────────────────────────────────
    sliderTheme: const SliderThemeData(
      activeTrackColor: CfColors.brand,
      inactiveTrackColor: CfColors.surfaceHigh,
      thumbColor: CfColors.textPrimary,
    ),

    // ── ProgressIndicator ──────────────────────────────────────────────────
    progressIndicatorTheme: const ProgressIndicatorThemeData(
      color: CfColors.brand,
      linearTrackColor: CfColors.surfaceHigh,
      circularTrackColor: CfColors.surfaceHigh,
    ),
  );
}
