// Titik masuk utama aplikasi ClipForge.
// Membaca token dari DESIGN.md dan mengaktifkan tema gelap serta router adaptif.

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'core/theme/cf_theme.dart';
import 'core/widgets/app_splash.dart';
import 'core/widgets/studio_job_overlay.dart';
import 'router.dart';

import 'dart:io';
import 'package:flutter/foundation.dart';
import 'package:video_player_win/video_player_win_plugin.dart';

void main() {
  WidgetsFlutterBinding.ensureInitialized();
  if (!kIsWeb && Platform.isWindows) {
    WindowsVideoPlayer.registerWith();
  }
  runApp(
    const ProviderScope(
      child: ClipForgeApp(),
    ),
  );
}

class ClipForgeApp extends StatelessWidget {
  const ClipForgeApp({super.key});

  @override
  Widget build(BuildContext context) {
    return MaterialApp.router(
      title: 'ClipForge',
      debugShowCheckedModeBanner: false,
      theme: buildCfTheme(),
      routerConfig: appRouter,
      scaffoldMessengerKey: rootScaffoldMessengerKey,
      builder: (context, child) => AppSplashGate(
        child: StudioJobOverlayHost(
          child: child ?? const SizedBox.shrink(),
        ),
      ),
    );
  }
}
