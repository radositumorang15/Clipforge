import 'dart:io';
import 'dart:math' as math;

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';
import '../network/api_client.dart';
import '../theme/cf_colors.dart';
import '../theme/cf_radius.dart';

/// Cache in-memory ringan path lokal terverifikasi asinkron agar build() tidak pernah memanggil existsSync().
final Map<String, File> _resolvedThumbCache = {};

/// Widget Thumbnail cerdas untuk Klip dan Proyek Video ClipForge.
/// Membaca cache lokal workspace/thumbnails/ secara asinkron (non-blocking) atau mengunduh via API /thumbnail.
class CfThumbnail extends ConsumerStatefulWidget {
  const CfThumbnail({
    super.key,
    this.clipId,
    this.sourceId,
    this.width = 54,
    this.height = 96,
    this.borderRadius,
    this.durationLabel,
    this.showPlayIcon = true,
    this.fit = BoxFit.cover,
    this.isMotion = false,
  }) : assert(clipId != null || sourceId != null, 'Harus menyediakan clipId atau sourceId');

  final String? clipId;
  final String? sourceId;
  final double width;
  final double height;
  final BorderRadius? borderRadius;
  final String? durationLabel;
  final bool showPlayIcon;
  final BoxFit fit;
  final bool isMotion;

  @override
  ConsumerState<CfThumbnail> createState() => _CfThumbnailState();
}

class _CfThumbnailState extends ConsumerState<CfThumbnail> {
  File? _localFile;
  bool _probed = false;

  String get _cacheKey =>
      widget.clipId != null ? 'clip:${widget.clipId}' : 'src:${widget.sourceId}';

  @override
  void initState() {
    super.initState();
    _probeLocalAsync();
  }

  @override
  void didUpdateWidget(covariant CfThumbnail oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.clipId != widget.clipId || oldWidget.sourceId != widget.sourceId) {
      _probed = false;
      _localFile = null;
      _probeLocalAsync();
    }
  }

  Future<void> _probeLocalAsync() async {
    if (kIsWeb || _probed) return;
    _probed = true;
    final key = _cacheKey;
    final cached = _resolvedThumbCache[key];
    if (cached != null) {
      if (mounted) setState(() => _localFile = cached);
      return;
    }
    final isClip = widget.clipId != null;
    final fileName = isClip ? '${widget.clipId}.jpg' : 'source_${widget.sourceId}.jpg';
    final localCandidates = [
      File('workspace/thumbnails/$fileName'),
      File('../workspace/thumbnails/$fileName'),
      File('D:/flutterproject/Clipforge/workspace/thumbnails/$fileName'),
    ];
    for (final f in localCandidates) {
      if (await f.exists()) {
        if (_resolvedThumbCache.length >= 256) {
          _resolvedThumbCache.remove(_resolvedThumbCache.keys.first);
        }
        _resolvedThumbCache[key] = f;
        if (mounted && _cacheKey == key) {
          setState(() => _localFile = f);
        }
        return;
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final br = widget.borderRadius ?? CfRadius.bMd;
    final isClip = widget.clipId != null;

    Widget imageWidget;
    if (_localFile != null) {
      imageWidget = Image.file(
        _localFile!,
        fit: widget.fit,
        width: widget.width,
        height: widget.height,
        errorBuilder: (ctx, err, stack) => _buildPlaceholder(),
      );
    } else {
      final baseUrl = ref.watch(dioProvider).options.baseUrl;
      final mediaHost = baseUrl.replaceAll(RegExp(r'/api/v1/?$'), '');
      final thumbUrl = isClip
          ? '$mediaHost/api/v1/clips/${widget.clipId}/thumbnail'
          : '$mediaHost/api/v1/sources/${widget.sourceId}/thumbnail';

      final dpr = MediaQuery.maybeDevicePixelRatioOf(context) ?? 1;
      imageWidget = Image.network(
        thumbUrl,
        fit: widget.fit,
        width: widget.width,
        height: widget.height,
        // Sisi terpanjang x2 supaya thumbnail 16:9 tetap tajam saat di-cover ke kotak 9:16.
        cacheWidth: widget.width.isFinite && widget.height.isFinite
            ? (math.max(widget.width, widget.height) * dpr * 2).round()
            : null,
        loadingBuilder: (ctx, child, progress) {
          if (progress == null) return child;
          return _buildLoading();
        },
        errorBuilder: (ctx, err, stack) => _buildPlaceholder(),
      );
    }

    return ClipRRect(
      borderRadius: br,
      child: Container(
        width: widget.width,
        height: widget.height,
        decoration: BoxDecoration(
          color: CfColors.surfaceRaised,
          borderRadius: br,
          border: Border.all(color: CfColors.border, width: 1),
        ),
        child: Stack(
          fit: StackFit.expand,
          children: [
            imageWidget,
            // Gradient overlay lembut untuk kontras teks
            Container(
              decoration: BoxDecoration(
                gradient: LinearGradient(
                  begin: Alignment.topCenter,
                  end: Alignment.bottomCenter,
                  colors: [
                    Colors.black.withValues(alpha: 0.1),
                    Colors.black.withValues(alpha: 0.4),
                  ],
                ),
              ),
            ),
            // Ikon play di tengah
            if (widget.showPlayIcon)
              Center(
                child: Container(
                  padding: const EdgeInsets.all(4),
                  decoration: BoxDecoration(
                    color: Colors.black.withValues(alpha: 0.5),
                    shape: BoxShape.circle,
                  ),
                  child: const Icon(
                    LucideIcons.play,
                    size: 14,
                    color: Colors.white,
                  ),
                ),
              ),
            // Badge durasi di pojok bawah
            if (widget.durationLabel != null)
              Positioned(
                bottom: 4,
                left: 4,
                right: 4,
                child: Container(
                  padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 1.5),
                  decoration: BoxDecoration(
                    color: Colors.black.withValues(alpha: 0.75),
                    borderRadius: CfRadius.bXs,
                  ),
                  child: Text(
                    widget.durationLabel!,
                    textAlign: TextAlign.center,
                    style: const TextStyle(
                      color: CfColors.textPrimary,
                      fontSize: 9,
                      fontWeight: FontWeight.w600,
                      fontFamily: 'GeistMono',
                    ),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                  ),
                ),
              ),
            // Badge Motion di pojok atas
            if (widget.isMotion)
              Positioned(
                top: 4,
                left: 4,
                child: Container(
                  padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 1.5),
                  decoration: BoxDecoration(
                    color: Colors.black.withValues(alpha: 0.85),
                    borderRadius: CfRadius.bXs,
                    border: Border.all(
                      color: Colors.cyanAccent.withValues(alpha: 0.8),
                      width: 0.8,
                    ),
                  ),
                  child: const Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Icon(
                        LucideIcons.clapperboard,
                        size: 8,
                        color: Colors.cyanAccent,
                      ),
                      SizedBox(width: 2),
                      Text(
                        'MOTION',
                        style: TextStyle(
                          color: Colors.cyanAccent,
                          fontSize: 8,
                          fontWeight: FontWeight.bold,
                          fontFamily: 'GeistMono',
                        ),
                      ),
                    ],
                  ),
                ),
              ),
          ],
        ),
      ),
    );
  }

  Widget _buildPlaceholder() {
    return Container(
      color: CfColors.surfaceRaised,
      child: Center(
        child: Icon(
          widget.clipId != null ? LucideIcons.film : LucideIcons.video,
          size: 20,
          color: CfColors.textTertiary,
        ),
      ),
    );
  }

  Widget _buildLoading() {
    return Container(
      color: CfColors.surfaceRaised,
      child: const Center(
        child: SizedBox(
          width: 14,
          height: 14,
          child: CircularProgressIndicator(
            strokeWidth: 2,
            color: CfColors.brand,
          ),
        ),
      ),
    );
  }
}

