import 'package:flutter/material.dart';

import '../theme/cf_colors.dart';

/// Asset splash ClipForge (logo horizontal di latar gelap).
const kClipForgeSplashAsset = 'assets/images/clipforge-splash.png';

/// Durasi minimum splash saat cold start / refresh agar logo sempat terbaca.
const kClipForgeSplashMinMs = 1100;

/// Menampilkan [kClipForgeSplashAsset] lalu fade ke [child] setelah aset siap
/// dan durasi minimum terpenuhi (setiap buka app / refresh).
class AppSplashGate extends StatefulWidget {
  const AppSplashGate({super.key, required this.child});

  final Widget? child;

  @override
  State<AppSplashGate> createState() => _AppSplashGateState();
}

class _AppSplashGateState extends State<AppSplashGate>
    with SingleTickerProviderStateMixin {
  late final AnimationController _fade;
  bool _showSplash = true;

  @override
  void initState() {
    super.initState();
    _fade = AnimationController(
      vsync: this,
      duration: const Duration(milliseconds: 320),
      value: 1,
    );
    WidgetsBinding.instance.addPostFrameCallback((_) => _boot());
  }

  Future<void> _boot() async {
    final minWait = Future<void>.delayed(
      const Duration(milliseconds: kClipForgeSplashMinMs),
    );
    try {
      await Future.wait([
        precacheImage(const AssetImage(kClipForgeSplashAsset), context),
        minWait,
      ]);
    } catch (_) {
      await minWait;
    }
    if (!mounted) return;
    await _fade.reverse();
    if (!mounted) return;
    setState(() => _showSplash = false);
  }

  @override
  void dispose() {
    _fade.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final app = widget.child ?? const SizedBox.shrink();
    if (!_showSplash) return app;

    return Stack(
      fit: StackFit.expand,
      children: [
        app,
        FadeTransition(
          opacity: _fade,
          child: const ClipForgeSplashView(),
        ),
      ],
    );
  }
}

/// Tampilan splash penuh layar (juga dipakai native web/Android/iOS).
class ClipForgeSplashView extends StatelessWidget {
  const ClipForgeSplashView({super.key});

  @override
  Widget build(BuildContext context) {
    return ColoredBox(
      color: CfColors.bg,
      child: LayoutBuilder(
        builder: (context, constraints) {
          // Logo ~setengah lebar layar agar tidak mendominasi splash.
          final maxW = (constraints.maxWidth * 0.5).clamp(120.0, 420.0);
          return Center(
            child: Image(
              image: const AssetImage(kClipForgeSplashAsset),
              width: maxW,
              fit: BoxFit.contain,
              filterQuality: FilterQuality.high,
            ),
          );
        },
      ),
    );
  }
}
