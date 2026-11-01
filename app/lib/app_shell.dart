// Shell aplikasi utama yang membungkus navigasi adaptif (BottomNav di mobile, Sidebar di desktop).
// Lihat DESIGN.md §4.10 dan §6.

import 'package:flutter/material.dart';
import 'package:go_router/go_router.dart';
import 'core/responsive/adaptive_layout.dart';
import 'core/theme/cf_colors.dart';
import 'core/widgets/cf_bottom_nav.dart';
import 'core/widgets/cf_sidebar.dart';

class AppShell extends StatelessWidget {
  const AppShell({
    super.key,
    required this.child,
  });

  final Widget child;

  int _calculateSelectedIndex(BuildContext context) {
    final location = GoRouterState.of(context).uri.path;
    if (location.startsWith('/studio')) return 1;
    if (location.startsWith('/schedule')) return 2;
    if (location.startsWith('/analytics')) return 3;
    if (location.startsWith('/settings')) return 4;
    return 0; // / atau /library
  }

  void _onItemTapped(int index, BuildContext context) {
    switch (index) {
      case 0:
        context.go('/');
        break;
      case 1:
        context.go('/studio');
        break;
      case 2:
        context.go('/schedule');
        break;
      case 3:
        context.go('/analytics');
        break;
      case 4:
        context.go('/settings');
        break;
    }
  }

  @override
  Widget build(BuildContext context) {
    final selectedIndex = _calculateSelectedIndex(context);

    return Scaffold(
      backgroundColor: CfColors.bg,
      body: AdaptiveLayout(
        // Mobile (Compact): Layar di atas + BottomNav di bawah
        compact: (ctx) => Column(
          children: [
            Expanded(child: child),
            CfBottomNav(
              currentIndex: selectedIndex,
              onTap: (i) => _onItemTapped(i, context),
              onCenterAddTap: () => context.go('/studio'),
            ),
          ],
        ),
        // Tablet (Medium): Rail navigasi samping 80dp
        medium: (ctx) => Row(
          children: [
            CfSidebar(
              currentIndex: selectedIndex,
              isRail: true,
              onTap: (i) => _onItemTapped(i, context),
            ),
            Expanded(child: child),
          ],
        ),
        // Desktop (Expanded / Large): Sidebar penuh 240dp
        expanded: (ctx) => Row(
          children: [
            CfSidebar(
              currentIndex: selectedIndex,
              isRail: false,
              onTap: (i) => _onItemTapped(i, context),
            ),
            Expanded(child: child),
          ],
        ),
      ),
    );
  }
}

