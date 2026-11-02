// Konfigurasi GoRouter untuk seluruh navigasi ClipForge.

import 'package:flutter/material.dart';
import 'package:go_router/go_router.dart';
import 'app_shell.dart';
import 'core/models/clip.dart';
import 'features/analytics/screens/analytics_screen.dart';
import 'features/editor/screens/editor_screen.dart';
import 'features/export/screens/pre_export_screen.dart';
import 'features/library/screens/library_screen.dart';
import 'features/review/screens/review_screen.dart';
import 'features/schedule/screens/schedule_screen.dart';
import 'features/settings/screens/settings_screen.dart';
import 'features/studio/screens/studio_screen.dart';

final GlobalKey<NavigatorState> _rootNavigatorKey = GlobalKey<NavigatorState>();
final GlobalKey<NavigatorState> _shellNavigatorKey =
    GlobalKey<NavigatorState>();

final appRouter = GoRouter(
  navigatorKey: _rootNavigatorKey,
  initialLocation: '/',
  routes: [
    // Shell Route untuk rute-rute utama dengan navigasi bilah bawah / sidebar
    ShellRoute(
      navigatorKey: _shellNavigatorKey,
      builder: (context, state, child) {
        return AppShell(child: child);
      },
      routes: [
        GoRoute(
          path: '/',
          pageBuilder: (context, state) =>
              const NoTransitionPage(child: LibraryScreen()),
        ),
        GoRoute(
          path: '/studio',
          pageBuilder: (context, state) =>
              const NoTransitionPage(child: StudioScreen()),
        ),
        GoRoute(
          path: '/schedule',
          pageBuilder: (context, state) =>
              const NoTransitionPage(child: ScheduleScreen()),
        ),
        GoRoute(
          path: '/analytics',
          pageBuilder: (context, state) =>
              const NoTransitionPage(child: AnalyticsScreen()),
        ),
        GoRoute(
          path: '/settings',
          pageBuilder: (context, state) =>
              const NoTransitionPage(child: SettingsScreen()),
        ),
      ],
    ),

    // Rute Layar Penuh (Review dan Multi-Track Editor yang membutuhkan kontrol layout penuh)
    GoRoute(
      parentNavigatorKey: _rootNavigatorKey,
      path: '/review',
      builder: (context, state) => const ReviewScreen(),
    ),
    GoRoute(
      parentNavigatorKey: _rootNavigatorKey,
      path: '/editor',
      builder: (context, state) {
        final clip = state.extra is Clip ? state.extra as Clip : null;
        final clipId = state.uri.queryParameters['clipId'] ?? clip?.id;
        return EditorScreen(initialClip: clip, clipId: clipId);
      },
    ),
    GoRoute(
      parentNavigatorKey: _rootNavigatorKey,
      path: '/pre-export',
      builder: (context, state) =>
          PreExportScreen(sourceId: state.uri.queryParameters['sourceId']),
    ),
  ],
);
