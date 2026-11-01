// Titik masuk utama aplikasi ClipForge.
// Membaca token dari DESIGN.md dan mengaktifkan tema gelap serta router adaptif.

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'core/theme/cf_theme.dart';
import 'router.dart';

void main() {
  WidgetsFlutterBinding.ensureInitialized();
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
    );
  }
}
