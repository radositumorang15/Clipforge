import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';

import '../models/cover_template_models.dart';

/// Resolusi logis 9:16. Export dengan pixelRatio = 3.0 => 1080x1920 tepat.
const Size kCoverLogicalSize = Size(360, 640);

Future<Uint8List?> exportCoverPng(
  GlobalKey boundaryKey, {
  double pixelRatio = 3.0,
}) async {
  final obj = boundaryKey.currentContext?.findRenderObject();
  if (obj is! RenderRepaintBoundary) return null;
  final img = await obj.toImage(pixelRatio: pixelRatio);
  try {
    final data = await img.toByteData(format: ui.ImageByteFormat.png);
    return data?.buffer.asUint8List();
  } finally {
    img.dispose();
  }
}

class CoverTemplateCanvas extends StatelessWidget {
  const CoverTemplateCanvas({
    super.key,
    required this.spec,
    this.interactive = true,
    this.onTransformChanged,
    this.exportBoundaryKey,
  });

  final CoverSpec spec;
  final bool interactive;
  final ValueChanged<CoverTransform>? onTransformChanged;
  final GlobalKey? exportBoundaryKey;

  @override
  Widget build(BuildContext context) {
    Widget board = SizedBox(
      width: kCoverLogicalSize.width,
      height: kCoverLogicalSize.height,
      child: ClipRect(
        child: ColoredBox(
          color: const Color(0xFF070709),
          child: _buildTemplate(),
        ),
      ),
    );

    if (exportBoundaryKey != null) {
      board = RepaintBoundary(key: exportBoundaryKey, child: board);
    }

    return AspectRatio(
      aspectRatio: 9 / 16,
      child: FittedBox(fit: BoxFit.contain, child: board),
    );
  }

  Widget _buildTemplate() {
    return switch (spec.template) {
      CoverTemplateId.editorial => _EditorialLayout(
          spec: spec,
          interactive: interactive,
          onTransformChanged: onTransformChanged,
        ),
      CoverTemplateId.beritaPutih => _BeritaPutihLayout(
          spec: spec,
          interactive: interactive,
          onTransformChanged: onTransformChanged,
        ),
      CoverTemplateId.kartuPop => _KartuPopLayout(
          spec: spec,
          interactive: interactive,
          onTransformChanged: onTransformChanged,
        ),
      CoverTemplateId.socialFeed => _SocialFeedLayout(
          spec: spec,
          interactive: interactive,
          onTransformChanged: onTransformChanged,
        ),
      CoverTemplateId.mediaViu => _MediaViuLayout(
          spec: spec,
          interactive: interactive,
          onTransformChanged: onTransformChanged,
        ),
      CoverTemplateId.split2Foto => _Split2FotoLayout(
          spec: spec,
          interactive: interactive,
          onTransformChanged: onTransformChanged,
        ),
    };
  }
}

class _DraggablePhoto extends StatelessWidget {
  const _DraggablePhoto({
    required this.image,
    required this.transform,
    required this.interactive,
    this.onTransformChanged,
  });

  final ImageProvider image;
  final CoverTransform transform;
  final bool interactive;
  final ValueChanged<CoverTransform>? onTransformChanged;

  @override
  Widget build(BuildContext context) {
    final child = Transform.translate(
      offset: Offset(
        transform.photoOffset.dx * kCoverLogicalSize.width,
        transform.photoOffset.dy * kCoverLogicalSize.height,
      ),
      child: Transform.scale(
        scale: transform.photoScale.clamp(0.85, 2.2),
        child: Image(
          image: image,
          fit: BoxFit.cover,
          width: double.infinity,
          height: double.infinity,
          filterQuality: FilterQuality.medium,
          errorBuilder: (_, _, _) => const ColoredBox(color: Color(0xFF14161D)),
        ),
      ),
    );

    if (!interactive || onTransformChanged == null) return child;
    return GestureDetector(
      behavior: HitTestBehavior.opaque,
      onPanUpdate: (d) {
        final next = Offset(
          (transform.photoOffset.dx + d.delta.dx / kCoverLogicalSize.width)
              .clamp(-0.35, 0.35),
          (transform.photoOffset.dy + d.delta.dy / kCoverLogicalSize.height)
              .clamp(-0.35, 0.35),
        );
        onTransformChanged!(transform.copyWith(photoOffset: next));
      },
      child: MouseRegion(cursor: SystemMouseCursors.grab, child: child),
    );
  }
}

class _FocusRingOverlay extends StatelessWidget {
  const _FocusRingOverlay({
    required this.transform,
    required this.color,
    required this.interactive,
    this.onTransformChanged,
  });

  final CoverTransform transform;
  final Color color;
  final bool interactive;
  final ValueChanged<CoverTransform>? onTransformChanged;

  @override
  Widget build(BuildContext context) {
    if (!transform.showFocusRing) return const SizedBox.shrink();
    final r = transform.ringRadius * kCoverLogicalSize.width;
    final left = transform.ringCenter.dx * kCoverLogicalSize.width - r;
    final top = transform.ringCenter.dy * kCoverLogicalSize.height - r;

    final ring = Container(
      width: r * 2,
      height: r * 2,
      decoration: BoxDecoration(
        shape: BoxShape.circle,
        border: Border.all(color: color.withValues(alpha: 0.9), width: 2.2),
        boxShadow: [
          BoxShadow(
            color: color.withValues(alpha: 0.35),
            blurRadius: 12,
          ),
        ],
      ),
    );

    return Positioned(
      left: left,
      top: top,
      child: (!interactive || onTransformChanged == null)
          ? ring
          : GestureDetector(
              onPanUpdate: (d) {
                final next = Offset(
                  (transform.ringCenter.dx +
                          d.delta.dx / kCoverLogicalSize.width)
                      .clamp(0.08, 0.92),
                  (transform.ringCenter.dy +
                          d.delta.dy / kCoverLogicalSize.height)
                      .clamp(0.08, 0.65),
                );
                onTransformChanged!(transform.copyWith(ringCenter: next));
              },
              child: MouseRegion(cursor: SystemMouseCursors.move, child: ring),
            ),
    );
  }
}

/// Otomatis menyorot 1 kata paling berdampak dengan warna aksen.
TextSpan _buildAccentHeadlineSpan({
  required String text,
  required TextStyle baseStyle,
  required Color accentColor,
  int? explicitIndex,
}) {
  final words = text.trim().split(RegExp(r'\s+')).where((w) => w.isNotEmpty).toList();
  if (words.isEmpty) return TextSpan(text: text, style: baseStyle);

  const stop = {
    'yang', 'dan', 'di', 'ke', 'dari', 'ini', 'itu', 'the', 'a', 'an', 'of', 'to', 'in',
  };
  var targetIdx = explicitIndex;
  if (targetIdx == null || targetIdx < 0 || targetIdx >= words.length) {
    targetIdx = words.length >= 2 ? 1 : 0;
    var bestScore = -1;
    for (var i = 0; i < words.length && i < 4; i++) {
      final clean = words[i].toLowerCase().replaceAll(RegExp(r'[^a-z0-9]'), '');
      if (clean.length < 3 || stop.contains(clean)) continue;
      final score = clean.length + (words[i].contains('!') ? 5 : 0);
      if (score > bestScore) {
        bestScore = score;
        targetIdx = i;
      }
    }
  }

  return TextSpan(
    style: baseStyle,
    children: [
      for (var i = 0; i < words.length; i++) ...[
        if (i > 0) const TextSpan(text: ' '),
        TextSpan(
          text: words[i],
          style: i == targetIdx ? baseStyle.copyWith(color: accentColor) : null,
        ),
      ],
    ],
  );
}

class _EditorialLayout extends StatelessWidget {
  const _EditorialLayout({
    required this.spec,
    required this.interactive,
    this.onTransformChanged,
  });

  final CoverSpec spec;
  final bool interactive;
  final ValueChanged<CoverTransform>? onTransformChanged;

  @override
  Widget build(BuildContext context) {
    final t = spec.transform;
    return Stack(
      fit: StackFit.expand,
      children: [
        _DraggablePhoto(
          image: spec.primaryImage,
          transform: t,
          interactive: interactive,
          onTransformChanged: onTransformChanged,
        ),
        const IgnorePointer(
          child: DecoratedBox(
            decoration: BoxDecoration(
              gradient: LinearGradient(
                begin: Alignment.topCenter,
                end: Alignment.bottomCenter,
                stops: [0.0, 0.42, 0.72, 1.0],
                colors: [
                  Color(0x55000000),
                  Color(0x00000000),
                  Color(0xD8050507),
                  Color(0xFA050507),
                ],
              ),
            ),
          ),
        ),
        Positioned(
          left: 24 + t.cardOffset.dx * kCoverLogicalSize.width,
          right: 24 - t.cardOffset.dx * kCoverLogicalSize.width,
          bottom: 52 - t.cardOffset.dy * kCoverLogicalSize.height,
          child: _DraggableCardBox(
            transform: t,
            interactive: interactive,
            onTransformChanged: onTransformChanged,
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              mainAxisSize: MainAxisSize.min,
              children: [
                Container(
                  width: 36,
                  height: 3.5,
                  decoration: BoxDecoration(
                    color: spec.effectiveAccent,
                    borderRadius: BorderRadius.circular(2),
                  ),
                ),
                const SizedBox(height: 12),
                Text(
                  spec.headline,
                  maxLines: 3,
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(
                    fontFamily: 'Poppins',
                    fontSize: 25,
                    fontWeight: FontWeight.w800,
                    height: 1.14,
                    letterSpacing: -0.6,
                    color: Colors.white,
                  ),
                ),
                const SizedBox(height: 10),
                Text(
                  spec.channelName.toUpperCase(),
                  style: TextStyle(
                    fontFamily: 'Montserrat',
                    fontSize: 10,
                    fontWeight: FontWeight.w700,
                    letterSpacing: 1.8,
                    color: Colors.white.withValues(alpha: 0.58),
                  ),
                ),
              ],
            ),
          ),
        ),
      ],
    );
  }
}

class _BeritaPutihLayout extends StatelessWidget {
  const _BeritaPutihLayout({
    required this.spec,
    required this.interactive,
    this.onTransformChanged,
  });

  final CoverSpec spec;
  final bool interactive;
  final ValueChanged<CoverTransform>? onTransformChanged;

  @override
  Widget build(BuildContext context) {
    final t = spec.transform;
    return Stack(
      fit: StackFit.expand,
      children: [
        Positioned(
          top: 0,
          left: 0,
          right: 0,
          height: kCoverLogicalSize.height * 0.62,
          child: _DraggablePhoto(
            image: spec.primaryImage,
            transform: t,
            interactive: interactive,
            onTransformChanged: onTransformChanged,
          ),
        ),
        Positioned(
          top: 0,
          left: 0,
          right: 0,
          height: 84,
          child: IgnorePointer(
            child: DecoratedBox(
              decoration: BoxDecoration(
                gradient: LinearGradient(
                  begin: Alignment.topCenter,
                  end: Alignment.bottomCenter,
                  colors: [
                    Colors.black.withValues(alpha: 0.65),
                    Colors.transparent,
                  ],
                ),
              ),
            ),
          ),
        ),
        Positioned(
          top: 18,
          left: 0,
          right: 0,
          child: Center(
            child: Text(
              spec.channelName.toUpperCase(),
              style: TextStyle(
                fontFamily: 'Montserrat',
                fontSize: 10,
                fontWeight: FontWeight.w800,
                letterSpacing: 1.4,
                color: spec.effectiveAccent,
              ),
            ),
          ),
        ),
        _FocusRingOverlay(
          transform: t,
          color: const Color(0xFF4ADE80),
          interactive: interactive,
          onTransformChanged: onTransformChanged,
        ),
        Positioned(
          left: 0,
          right: 0,
          bottom: 0,
          height: kCoverLogicalSize.height * 0.42,
          child: Container(
            padding: const EdgeInsets.fromLTRB(26, 28, 26, 24),
            decoration: const BoxDecoration(
              color: Color(0xFFFAFAFA),
              borderRadius: BorderRadius.vertical(top: Radius.circular(18)),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  spec.headline,
                  maxLines: 3,
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(
                    fontFamily: 'Poppins',
                    fontSize: 25,
                    fontWeight: FontWeight.w800,
                    height: 1.15,
                    letterSpacing: -0.6,
                    color: Color(0xFF111113),
                  ),
                ),
                const Spacer(),
                Row(
                  children: [
                    Container(
                      width: 18,
                      height: 3,
                      decoration: BoxDecoration(
                        color: spec.effectiveAccent,
                        borderRadius: BorderRadius.circular(2),
                      ),
                    ),
                    const SizedBox(width: 8),
                    Text(
                      spec.channelName.toUpperCase(),
                      style: TextStyle(
                        fontFamily: 'Montserrat',
                        fontSize: 10.5,
                        fontWeight: FontWeight.w800,
                        letterSpacing: 1.2,
                        color: const Color(0xFF111113).withValues(alpha: 0.55),
                      ),
                    ),
                  ],
                ),
              ],
            ),
          ),
        ),
      ],
    );
  }
}

class _KartuPopLayout extends StatelessWidget {
  const _KartuPopLayout({
    required this.spec,
    required this.interactive,
    this.onTransformChanged,
  });

  final CoverSpec spec;
  final bool interactive;
  final ValueChanged<CoverTransform>? onTransformChanged;

  @override
  Widget build(BuildContext context) {
    final t = spec.transform;
    final dark = spec.darkCardVariant;
    final cardBg = dark ? const Color(0xFF7F1D1D) : Colors.white;
    final textCol = dark ? Colors.white : const Color(0xFF121216);
    final accent = dark ? const Color(0xFFFDE047) : spec.effectiveAccent;

    return Stack(
      fit: StackFit.expand,
      children: [
        Positioned(
          top: 0,
          left: 0,
          right: 0,
          height: kCoverLogicalSize.height * 0.68,
          child: _DraggablePhoto(
            image: spec.primaryImage,
            transform: t,
            interactive: interactive,
            onTransformChanged: onTransformChanged,
          ),
        ),
        const IgnorePointer(
          child: DecoratedBox(
            decoration: BoxDecoration(
              gradient: LinearGradient(
                begin: Alignment.topCenter,
                end: Alignment.bottomCenter,
                stops: [0.0, 0.45, 0.68, 1.0],
                colors: [
                  Color(0x40000000),
                  Color(0x00000000),
                  Color(0xFF070709),
                  Color(0xFF070709),
                ],
              ),
            ),
          ),
        ),
        _FocusRingOverlay(
          transform: t,
          color: const Color(0xFF4ADE80),
          interactive: interactive,
          onTransformChanged: onTransformChanged,
        ),
        Positioned(
          left: 20 + t.cardOffset.dx * kCoverLogicalSize.width,
          right: 20 - t.cardOffset.dx * kCoverLogicalSize.width,
          bottom: 58 - t.cardOffset.dy * kCoverLogicalSize.height,
          child: _DraggableCardBox(
            transform: t,
            interactive: interactive,
            onTransformChanged: onTransformChanged,
            child: Container(
              padding: const EdgeInsets.fromLTRB(22, 22, 22, 24),
              decoration: BoxDecoration(
                color: cardBg,
                borderRadius: BorderRadius.circular(18),
                border: Border.all(
                  color: dark
                      ? Colors.white.withValues(alpha: 0.14)
                      : Colors.black.withValues(alpha: 0.06),
                  width: 1,
                ),
                boxShadow: [
                  BoxShadow(
                    color: Colors.black.withValues(alpha: 0.45),
                    blurRadius: 24,
                    offset: const Offset(0, 10),
                  ),
                ],
              ),
              child: RichText(
                maxLines: 3,
                overflow: TextOverflow.ellipsis,
                text: _buildAccentHeadlineSpan(
                  text: spec.headline,
                  baseStyle: TextStyle(
                    fontFamily: 'Poppins',
                    fontSize: 22.5,
                    fontWeight: FontWeight.w800,
                    height: 1.18,
                    letterSpacing: -0.5,
                    color: textCol,
                  ),
                  accentColor: accent,
                  explicitIndex: spec.highlightWordIndex,
                ),
              ),
            ),
          ),
        ),
        Positioned(
          left: 0,
          right: 0,
          bottom: 24,
          child: Center(
            child: Text(
              spec.channelName.toUpperCase(),
              style: TextStyle(
                fontFamily: 'Montserrat',
                fontSize: 9.5,
                fontWeight: FontWeight.w700,
                letterSpacing: 1.8,
                color: Colors.white.withValues(alpha: 0.45),
              ),
            ),
          ),
        ),
      ],
    );
  }
}

class _SocialFeedLayout extends StatelessWidget {
  const _SocialFeedLayout({
    required this.spec,
    required this.interactive,
    this.onTransformChanged,
  });

  final CoverSpec spec;
  final bool interactive;
  final ValueChanged<CoverTransform>? onTransformChanged;

  @override
  Widget build(BuildContext context) {
    final t = spec.transform;
    return Container(
      color: const Color(0xFF0A0A0D),
      padding: const EdgeInsets.fromLTRB(20, 46, 20, 32),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Container(
                width: 36,
                height: 36,
                decoration: BoxDecoration(
                  shape: BoxShape.circle,
                  gradient: LinearGradient(
                    colors: [
                      spec.effectiveAccent,
                      spec.effectiveAccent.withValues(alpha: 0.55),
                    ],
                  ),
                ),
                alignment: Alignment.center,
                child: Text(
                  spec.channelName.isNotEmpty
                      ? spec.channelName[0].toUpperCase()
                      : 'C',
                  style: const TextStyle(
                    color: Colors.white,
                    fontWeight: FontWeight.w800,
                    fontSize: 15,
                  ),
                ),
              ),
              const SizedBox(width: 10),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Row(
                      children: [
                        Flexible(
                          child: Text(
                            spec.channelName,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: const TextStyle(
                              color: Colors.white,
                              fontSize: 13.5,
                              fontWeight: FontWeight.w700,
                            ),
                          ),
                        ),
                        const SizedBox(width: 4),
                        Icon(
                          Icons.verified_rounded,
                          size: 14,
                          color: spec.effectiveAccent,
                        ),
                      ],
                    ),
                    Text(
                      spec.channelHandle,
                      style: TextStyle(
                        color: Colors.white.withValues(alpha: 0.48),
                        fontSize: 11,
                      ),
                    ),
                  ],
                ),
              ),
            ],
          ),
          const SizedBox(height: 16),
          Text(
            spec.headline,
            maxLines: 3,
            overflow: TextOverflow.ellipsis,
            style: const TextStyle(
              fontFamily: 'Poppins',
              fontSize: 21,
              fontWeight: FontWeight.w700,
              height: 1.24,
              letterSpacing: -0.4,
              color: Colors.white,
            ),
          ),
          const SizedBox(height: 18),
          Expanded(
            child: Container(
              clipBehavior: Clip.antiAlias,
              decoration: BoxDecoration(
                borderRadius: BorderRadius.circular(18),
                border: Border.all(
                  color: Colors.white.withValues(alpha: 0.12),
                  width: 1,
                ),
              ),
              child: _DraggablePhoto(
                image: spec.primaryImage,
                transform: t,
                interactive: interactive,
                onTransformChanged: onTransformChanged,
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _MediaViuLayout extends StatelessWidget {
  const _MediaViuLayout({
    required this.spec,
    required this.interactive,
    this.onTransformChanged,
  });

  final CoverSpec spec;
  final bool interactive;
  final ValueChanged<CoverTransform>? onTransformChanged;

  @override
  Widget build(BuildContext context) {
    final t = spec.transform;
    final accent = spec.effectiveAccent;
    return Stack(
      fit: StackFit.expand,
      children: [
        _DraggablePhoto(
          image: spec.primaryImage,
          transform: t,
          interactive: interactive,
          onTransformChanged: onTransformChanged,
        ),
        IgnorePointer(
          child: DecoratedBox(
            decoration: BoxDecoration(
              gradient: LinearGradient(
                begin: Alignment.topCenter,
                end: Alignment.bottomCenter,
                stops: const [0.0, 0.35, 0.72, 1.0],
                colors: [
                  Colors.black.withValues(alpha: 0.35),
                  Colors.transparent,
                  accent.withValues(alpha: 0.78),
                  const Color(0xFF140705),
                ],
              ),
            ),
          ),
        ),
        Positioned(
          left: 22 + t.cardOffset.dx * kCoverLogicalSize.width,
          right: 22 - t.cardOffset.dx * kCoverLogicalSize.width,
          bottom: 42 - t.cardOffset.dy * kCoverLogicalSize.height,
          child: _DraggableCardBox(
            transform: t,
            interactive: interactive,
            onTransformChanged: onTransformChanged,
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              mainAxisSize: MainAxisSize.min,
              children: [
                Container(
                  padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
                  decoration: BoxDecoration(
                    color: Colors.white,
                    borderRadius: BorderRadius.circular(6),
                  ),
                  child: Text(
                    spec.categoryTag.toUpperCase(),
                    style: TextStyle(
                      fontFamily: 'Montserrat',
                      fontSize: 9.5,
                      fontWeight: FontWeight.w900,
                      letterSpacing: 1.2,
                      color: accent,
                    ),
                  ),
                ),
                const SizedBox(height: 12),
                Text(
                  spec.headline.toUpperCase(),
                  maxLines: 3,
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(
                    fontFamily: 'Montserrat',
                    fontSize: 27,
                    fontWeight: FontWeight.w900,
                    height: 1.08,
                    letterSpacing: -0.8,
                    color: Colors.white,
                  ),
                ),
              ],
            ),
          ),
        ),
      ],
    );
  }
}

class _Split2FotoLayout extends StatelessWidget {
  const _Split2FotoLayout({
    required this.spec,
    required this.interactive,
    this.onTransformChanged,
  });

  final CoverSpec spec;
  final bool interactive;
  final ValueChanged<CoverTransform>? onTransformChanged;

  @override
  Widget build(BuildContext context) {
    final t = spec.transform;
    final second = spec.secondaryImage ?? spec.primaryImage;
    return Stack(
      fit: StackFit.expand,
      children: [
        Column(
          children: [
            Expanded(
              child: _DraggablePhoto(
                image: spec.primaryImage,
                transform: t,
                interactive: interactive,
                onTransformChanged: onTransformChanged,
              ),
            ),
            Container(height: 3, color: const Color(0xFF09090B)),
            Expanded(
              child: Image(
                image: second,
                fit: BoxFit.cover,
                width: double.infinity,
                height: double.infinity,
                filterQuality: FilterQuality.medium,
                errorBuilder: (_, _, _) =>
                    const ColoredBox(color: Color(0xFF14161D)),
              ),
            ),
          ],
        ),
        const IgnorePointer(
          child: DecoratedBox(
            decoration: BoxDecoration(
              gradient: LinearGradient(
                begin: Alignment.topCenter,
                end: Alignment.bottomCenter,
                stops: [0.34, 0.50, 0.66],
                colors: [
                  Color(0x00000000),
                  Color(0xA6000000),
                  Color(0x00000000),
                ],
              ),
            ),
          ),
        ),
        Align(
          alignment: Alignment(
            t.cardOffset.dx * 2,
            t.cardOffset.dy * 2,
          ),
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 20),
            child: _DraggableCardBox(
              transform: t,
              interactive: interactive,
              onTransformChanged: onTransformChanged,
              child: Container(
                width: double.infinity,
                padding:
                    const EdgeInsets.symmetric(horizontal: 20, vertical: 16),
                decoration: BoxDecoration(
                  color: const Color(0xF2101115),
                  borderRadius: BorderRadius.circular(14),
                  border: Border.all(
                    color: spec.effectiveAccent.withValues(alpha: 0.75),
                    width: 1.4,
                  ),
                  boxShadow: [
                    BoxShadow(
                      color: Colors.black.withValues(alpha: 0.55),
                      blurRadius: 20,
                    ),
                  ],
                ),
                child: RichText(
                  textAlign: TextAlign.center,
                  maxLines: 2,
                  overflow: TextOverflow.ellipsis,
                  text: _buildAccentHeadlineSpan(
                    text: spec.headline,
                    baseStyle: const TextStyle(
                      fontFamily: 'Poppins',
                      fontSize: 20,
                      fontWeight: FontWeight.w800,
                      height: 1.18,
                      letterSpacing: -0.4,
                      color: Colors.white,
                    ),
                    accentColor: spec.effectiveAccent,
                    explicitIndex: spec.highlightWordIndex,
                  ),
                ),
              ),
            ),
          ),
        ),
      ],
    );
  }
}

class _DraggableCardBox extends StatelessWidget {
  const _DraggableCardBox({
    required this.transform,
    required this.interactive,
    required this.child,
    this.onTransformChanged,
  });

  final CoverTransform transform;
  final bool interactive;
  final Widget child;
  final ValueChanged<CoverTransform>? onTransformChanged;

  @override
  Widget build(BuildContext context) {
    if (!interactive || onTransformChanged == null) return child;
    return GestureDetector(
      behavior: HitTestBehavior.translucent,
      onPanUpdate: (d) {
        final next = Offset(
          (transform.cardOffset.dx + d.delta.dx / kCoverLogicalSize.width)
              .clamp(-0.25, 0.25),
          (transform.cardOffset.dy + d.delta.dy / kCoverLogicalSize.height)
              .clamp(-0.35, 0.35),
        );
        onTransformChanged!(transform.copyWith(cardOffset: next));
      },
      child: MouseRegion(cursor: SystemMouseCursors.move, child: child),
    );
  }
}
