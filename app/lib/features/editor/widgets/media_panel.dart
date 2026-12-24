import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:cross_file/cross_file.dart';
import 'package:file_picker/file_picker.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';
import 'package:pasteboard/pasteboard.dart';
import 'package:video_player/video_player.dart';

import '../../../core/models/clip.dart';
import '../../../core/models/media_overlay.dart';
import '../../../core/providers/media_providers.dart';
import '../../../core/theme/cf_colors.dart';
import '../../../core/theme/cf_radius.dart';
import '../../../core/theme/cf_track_colors.dart';
import '../../../core/widgets/clip_timeline.dart';

const _videoExt = ['mp4', 'mov', 'm4v', 'webm', 'mkv', 'gif'];
const _imageExt = ['png', 'jpg', 'jpeg', 'webp', 'bmp'];

String _fmtSec(int ms) {
  final s = (ms / 1000).clamp(0, 359999);
  final m = s ~/ 60;
  final r = s - m * 60;
  return '${m.toString().padLeft(2, '0')}:${r.toStringAsFixed(1).padLeft(4, '0')}';
}

/// Aksi media bersama (dipakai panel Media, drag & drop, dan Ctrl+V di editor).
class MediaActions {
  MediaActions({
    required this.ref,
    required this.clip,
    required this.timeline,
    required this.mediaHost,
  });

  final WidgetRef ref;
  final Clip clip;
  final ClipTimelineController timeline;

  /// `http://127.0.0.1:3000` (tanpa `/api/v1`).
  final String mediaHost;

  List<TimelineMedia> get segments => TimelineMedia.fromEditSpec(clip.editSpec);

  TimelineMedia? get selectedSlot {
    final id = timeline.selectedId.value;
    return segments.where((m) => m.id == id && m.isSlot).firstOrNull;
  }

  /// Taruh media di timeline: isi slot AI yang dipilih, atau tambah di playhead.
  String? place(MediaItem item, {String? intoSlotId, bool fillSelected = true}) {
    final slot = intoSlotId != null
        ? segments.where((m) => m.id == intoSlotId).firstOrNull
        : fillSelected
            ? selectedSlot
            : null;
    final mode = slot?.data['mode'] as String? ?? (item.alpha ? 'sticker' : 'full');
    final visual = '${slot?.visual ?? ''} ${slot?.label ?? ''}'.toLowerCase();
    final behindRight = mode == 'behind' && visual.contains('right');
    final data = <String, dynamic>{
      'file': item.name,
      'kind': item.kind,
      'mode': mode,
      'look': slot?.look ?? 'none',
      'thumb_url': '$mediaHost${item.thumbUrl}',
      'url': '$mediaHost${item.url}',
      if (item.isVideo) 'src_in_ms': 0,
      if (mode == 'behind') ...{
        // Full-width editorial: tengah horizontal, zona belakang kepala.
        'x': behindRight ? 0.62 : 0.5,
        'y': 0.32,
        'scale': 1.0,
        'scale_y': 0.65,
        // 85%: 16:9 tidak terlalu digigit cover di atas blur BG (bisa dinaikkan/turunkan).
        'content_zoom': 0.85,
        'crop': 0.0,
        'luma_cutoff': 0.22,
        'blend': item.alpha ? 'alpha' : 'backdrop',
        'lock_aspect': false,
        'transition': 'fade',
      },
    };
    final dur = item.isVideo ? item.durationMs.clamp(1000, 4000) : 3000;
    return timeline.addMedia(data, label: item.name, durMs: dur, intoSlotId: slot?.id);
  }

  Future<List<MediaItem>> importPaths(List<String> paths) =>
      importClipMedia(ref, clip.id, paths);

  /// Upload isi file dari browser (web tidak punya path lokal yang bisa dibaca server).
  Future<List<MediaItem>> uploadFiles(List<XFile> files) async {
    final out = <MediaItem>[];
    for (final f in files) {
      final ext = f.name.split('.').last.toLowerCase();
      if (!_videoExt.contains(ext) && !_imageExt.contains(ext)) continue;
      final bytes = await f.readAsBytes();
      if (bytes.isEmpty) continue;
      out.add(await uploadClipMedia(ref, clip.id, bytes, f.name));
    }
    return out;
  }

  /// Item hasil drag & drop: path lokal di desktop, isi file di web.
  Future<List<MediaItem>> importDropped(List<XFile> files) {
    if (kIsWeb) return uploadFiles(files);
    final paths = files.map((f) => f.path).where((p) => p.isNotEmpty).toList();
    if (paths.isEmpty) return Future.value(const []);
    return importPaths(paths);
  }

  Future<List<MediaItem>> pickAndImport() async {
    final files = await FilePicker.pickFiles(
      dialogTitle: 'Impor video / foto untuk B-roll',
      type: FileType.custom,
      allowedExtensions: [..._videoExt, ..._imageExt],
    );
    if (files.isEmpty) return const [];
    // Web: path lokal kosong — upload isi file via XFile/blob.
    if (kIsWeb) return uploadFiles([for (final f in files) f.xFile]);
    final paths = files
        .map((f) => f.path)
        .whereType<String>()
        .where((p) => p.isNotEmpty)
        .toList();
    if (paths.isEmpty) return const [];
    return importPaths(paths);
  }

  /// File yang disalin di Explorer, atau gambar (screenshot / salin gambar dari browser).
  /// Di web hanya gambar clipboard (Clipboard API); path file lokal tidak tersedia.
  Future<List<MediaItem>> pasteFromClipboard() async {
    if (!kIsWeb) {
      try {
        final files = await Pasteboard.files();
        final usable = files.where((p) {
          final ext = p.split('.').last.toLowerCase();
          return _videoExt.contains(ext) || _imageExt.contains(ext);
        }).toList();
        if (usable.isNotEmpty) return importPaths(usable);
      } catch (_) {
        // lanjut ke gambar clipboard
      }
    }
    try {
      final bytes = await Pasteboard.image;
      if (bytes == null || bytes.isEmpty) return const [];
      final name = 'tempel_${DateTime.now().millisecondsSinceEpoch}.png';
      return [await uploadClipMedia(ref, clip.id, bytes, name)];
    } catch (_) {
      return const [];
    }
  }
}

// =============================================================================
// Layer preview Live Edit
// =============================================================================

const _greyMatrix = <double>[
  0.2126, 0.7152, 0.0722, 0, 0,
  0.2126, 0.7152, 0.0722, 0, 0,
  0.2126, 0.7152, 0.0722, 0, 0,
  0, 0, 0, 1, 0,
];
const _sepiaMatrix = <double>[
  0.393, 0.769, 0.189, 0, 0,
  0.349, 0.686, 0.168, 0, 0,
  0.272, 0.534, 0.131, 0, 0,
  0, 0, 0, 1, 0,
];

/// Overlay media di Live Edit: foto statis, video B-roll diputar sinkron playhead.
/// Screen-blend child ke layer di bawahnya (Live Edit Belakang tanpa person-matte).
class _ScreenBlend extends SingleChildRenderObjectWidget {
  const _ScreenBlend({required Widget child}) : super(child: child);

  @override
  RenderObject createRenderObject(BuildContext context) => _RenderScreenBlend();
}

class _RenderScreenBlend extends RenderProxyBox {
  @override
  void paint(PaintingContext context, Offset offset) {
    context.canvas.saveLayer(offset & size, Paint()..blendMode = BlendMode.screen);
    super.paint(context, offset);
    context.canvas.restore();
  }
}

/// Matriks warna Belakang, setara rantai FFmpeg per mode (`cutoff` dalam 0–255).
List<double>? _behindMatrix(String blend, double cutoff) {
  switch (blend) {
    case 'screen':
      // lutrgb titik hitam: (v - bp) * 255 / (255 - bp).
      final bp = cutoff.clamp(0.0, 200.0);
      final s = 255.0 / (255.0 - bp);
      final o = -bp * s;
      return <double>[
        s, 0, 0, 0, o,
        0, s, 0, 0, o,
        0, 0, s, 0, o,
        0, 0, 0, 1, 0,
      ];
    case 'luma':
      // eq contrast 1.85 brightness -0.20 → lum' = 1.85*lum - 159.8; alpha = (lum' - c) * 255 / range.
      final range = math.max(235.0 - cutoff, 50.0);
      final k = 255.0 / range;
      final a = 1.85 * k;
      return <double>[
        0, 0, 0, 0, 240,
        0, 0, 0, 0, 240,
        0, 0, 0, 0, 235,
        a * 0.299, a * 0.587, a * 0.114, 0, (-159.8 - cutoff) * k,
      ];
    case 'backdrop':
      // eq brightness -0.04 saturation 0.85; alpha = (lum - c) / 90 (smoothstep didekati linear).
      const s = 0.85;
      const r = 0.2126 * (1 - s), g = 0.7152 * (1 - s), b = 0.0722 * (1 - s);
      const o = -0.04 * 255;
      const k = 255.0 / 90.0;
      return <double>[
        r + s, g, b, 0, o,
        r, g + s, b, 0, o,
        r, g, b + s, 0, o,
        k * 0.299, k * 0.587, k * 0.114, 0, -cutoff * k,
      ];
    default:
      return null;
  }
}

/// Crop video pembicara ke sel Grid (lawan B-roll). Dipakai di Live Edit.
class GridSpeakerFrame extends StatelessWidget {
  const GridSpeakerFrame({super.key, this.media, required this.child});

  /// Null / non-grid → speaker full-bleed. Pohon widget selalu sama agar
  /// HtmlElementView (video web) tidak di-reparent → hindari `_elements.contains`.
  final TimelineMedia? media;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final m = media;
    final active = m != null && m.mode == 'grid';
    return LayoutBuilder(builder: (context, c) {
      final g = active
          ? GridLayout.resolve(
              canvasW: c.maxWidth,
              canvasH: c.maxHeight,
              layout: m.bg,
              brollFrac: m.scale.clamp(0.35, 0.65),
            )
          : GridLayout(
              layout: 'full',
              brollFrac: 0,
              speakerLeft: 0,
              speakerTop: 0,
              speakerW: c.maxWidth,
              speakerH: c.maxHeight,
              brollLeft: 0,
              brollTop: 0,
              brollW: 0,
              brollH: 0,
              horizontal: true,
            );
      return Stack(
        fit: StackFit.expand,
        children: [
          // Slot tetap (hitam saat grid, transparan saat full) agar urutan sibling stabil.
          ColoredBox(color: active ? Colors.black : Colors.transparent),
          Positioned(
            left: g.speakerLeft,
            top: g.speakerTop,
            width: g.speakerW,
            height: g.speakerH,
            child: ClipRect(
              child: FittedBox(
                fit: BoxFit.cover,
                clipBehavior: ui.Clip.hardEdge,
                child: SizedBox(
                  width: c.maxWidth,
                  height: c.maxHeight,
                  child: child,
                ),
              ),
            ),
          ),
        ],
      );
    });
  }
}

class MediaLiveLayer extends StatefulWidget {
  const MediaLiveLayer({
    super.key,
    required this.media,
    this.followPositionMs,
    this.followPlaying = false,
    this.mediaHost,
    this.clipId,
    this.assetBaked = false,
  });

  final TimelineMedia media;
  final ValueListenable<int>? followPositionMs;
  final bool followPlaying;

  /// Video latar sudah berisi aset ini (Preview ber-person-matte): Belakang cukup gambar bingkai.
  final bool assetBaked;

  /// Host API tanpa `/api/v1` — dipakai menormalkan URL relatif di web.
  final String? mediaHost;

  /// Untuk fallback URL dari `file` → `/workspace/media/{clipId}/{file}`.
  final String? clipId;

  @override
  State<MediaLiveLayer> createState() => _MediaLiveLayerState();
}

class _MediaLiveLayerState extends State<MediaLiveLayer> {
  VideoPlayerController? _vc;
  bool _loading = false;
  String? _error;
  int _gen = 0;
  DateTime _lastSeek = DateTime.fromMillisecondsSinceEpoch(0);

  TimelineMedia get media => widget.media;

  String? _abs(String? url) {
    if (url == null || url.isEmpty) return url;
    if (url.startsWith('http://') ||
        url.startsWith('https://') ||
        url.startsWith('blob:') ||
        url.startsWith('data:')) {
      return url;
    }
    final host = widget.mediaHost;
    if (host == null || host.isEmpty) return url;
    if (url.startsWith('/')) return '$host$url';
    return '$host/$url';
  }

  String? _resolvedMediaUrl() =>
      media.resolveUrl(widget.mediaHost, widget.clipId);

  @override
  void initState() {
    super.initState();
    widget.followPositionMs?.addListener(_sync);
    if (media.isVideo) _loadVideo();
  }

  @override
  void didUpdateWidget(covariant MediaLiveLayer old) {
    super.didUpdateWidget(old);
    if (old.followPositionMs != widget.followPositionMs) {
      old.followPositionMs?.removeListener(_sync);
      widget.followPositionMs?.addListener(_sync);
    }
    final urlChanged = old.media.url != media.url ||
        old.media.file != media.file ||
        old.media.isVideo != media.isVideo ||
        old.mediaHost != widget.mediaHost ||
        old.clipId != widget.clipId;
    if (urlChanged) {
      _disposeVideo();
      if (media.isVideo) _loadVideo();
    } else if (old.followPlaying != widget.followPlaying) {
      _syncPlaying();
    }
  }

  @override
  void dispose() {
    widget.followPositionMs?.removeListener(_sync);
    _disposeVideo();
    super.dispose();
  }

  void _disposeVideo() {
    _gen++;
    final c = _vc;
    _vc = null;
    c?.dispose();
  }

  Future<void> _loadVideo() async {
    final url = _resolvedMediaUrl();
    if (url == null || url.isEmpty) {
      // Jangan tutup proxy speaker dengan error opaque — biarkan layer di bawah terlihat.
      setState(() => _error = 'missing_url');
      return;
    }
    final gen = ++_gen;
    setState(() {
      _loading = true;
      _error = null;
    });
    // Web HTML <video> butuh URL absolut + autoplay muted.
    final c = VideoPlayerController.networkUrl(Uri.parse(url));
    try {
      await c.initialize();
      if (!mounted || gen != _gen) {
        await c.dispose();
        return;
      }
      await c.setVolume(0);
      await c.setLooping(true);
      setState(() {
        _vc = c;
        _loading = false;
      });
      _sync();
      _syncPlaying();
    } catch (e) {
      await c.dispose();
      if (mounted && gen == _gen) {
        setState(() {
          _loading = false;
          _error = e.toString();
        });
      }
    }
  }

  void _sync() {
    final c = _vc;
    if (c == null || !c.value.isInitialized) return;
    final leader = widget.followPositionMs?.value ?? media.startMs;
    final local = (leader - media.startMs + media.srcInMs).clamp(0, 1 << 30);
    final dur = c.value.duration.inMilliseconds;
    final target = dur > 0 ? local.clamp(0, dur) : local;
    final drift = c.value.position.inMilliseconds - target;
    final playing = widget.followPlaying;
    if (!playing) {
      if (drift.abs() > 80) {
        _lastSeek = DateTime.now();
        c.seekTo(Duration(milliseconds: target));
      }
      if (c.value.isPlaying) c.pause();
      return;
    }
    if (DateTime.now().difference(_lastSeek) < const Duration(milliseconds: 400)) {
      return;
    }
    if (drift.abs() > 280) {
      _lastSeek = DateTime.now();
      c.seekTo(Duration(milliseconds: target));
    }
    if (!c.value.isPlaying) c.play();
  }

  void _syncPlaying() {
    final c = _vc;
    if (c == null || !c.value.isInitialized) return;
    if (widget.followPlaying) {
      _sync();
      c.play();
    } else {
      c.pause();
      _sync();
    }
  }

  Widget _look(Widget child) {
    if (media.look == 'bw') {
      return ColorFiltered(colorFilter: const ColorFilter.matrix(_greyMatrix), child: child);
    }
    if (media.look == 'vintage') {
      return ColorFiltered(colorFilter: const ColorFilter.matrix(_sepiaMatrix), child: child);
    }
    return child;
  }

  Widget _content(BoxFit fit) {
    if (media.isVideo) {
      final c = _vc;
      if (_loading) {
        return const ColoredBox(
          color: Colors.black87,
          child: Center(
            child: SizedBox(
              width: 22,
              height: 22,
              child: CircularProgressIndicator(strokeWidth: 2, color: Colors.white54),
            ),
          ),
        );
      }
      if (c != null && c.value.isInitialized) {
        return _look(
          FittedBox(
            fit: fit,
            clipBehavior: ui.Clip.hardEdge,
            child: SizedBox(
              width: c.value.size.width,
              height: c.value.size.height,
              child: VideoPlayer(c),
            ),
          ),
        );
      }
      // Fallback thumb bila video gagal load / belum siap (umum di web saat CORS/range).
      final thumb = _abs(media.thumbUrl);
      if (thumb != null && thumb.isNotEmpty && _error == null) {
        return _look(Image.network(thumb, fit: fit, cacheWidth: 540, gaplessPlayback: true));
      }
      if (_error == 'missing_url') {
        return const SizedBox.shrink();
      }
      return ColoredBox(
        color: const Color(0xFF1A1A1A),
        child: Center(
          child: Text(
            _error ?? 'Video B-roll',
            textAlign: TextAlign.center,
            style: const TextStyle(color: Colors.white54, fontSize: 10),
          ),
        ),
      );
    }

    final src = _resolvedMediaUrl() ?? _abs(media.thumbUrl);
    if (src == null || src.isEmpty) {
      return const SizedBox.shrink();
    }
    return _look(
      Image.network(
        src,
        fit: fit,
        cacheWidth: 720,
        gaplessPlayback: true,
        errorBuilder: (_, _, _) => ColoredBox(
          color: const Color(0xFF1A1A1A),
          child: Center(
            child: Text(
              media.file.isNotEmpty ? media.file : 'Media',
              style: const TextStyle(color: Colors.white54, fontSize: 10),
            ),
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    // Tanpa URL/file yang bisa di-resolve: jangan tutup proxy speaker.
    final resolved = _resolvedMediaUrl();
    if ((resolved == null || resolved.isEmpty) &&
        (_abs(media.thumbUrl) == null || _abs(media.thumbUrl)!.isEmpty)) {
      return const SizedBox.shrink();
    }

    final badge = Positioned(
      right: 6,
      bottom: 6,
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
        decoration: BoxDecoration(
          color: Colors.black54,
          borderRadius: BorderRadius.circular(4),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(
              media.isVideo ? Icons.videocam : Icons.image,
              size: 10,
              color: Colors.white,
            ),
            const SizedBox(width: 3),
            Text(
              media.mode.toUpperCase(),
              style: const TextStyle(color: Colors.white, fontSize: 9),
            ),
          ],
        ),
      ),
    );

    return LayoutBuilder(builder: (context, c) {
      final w = c.maxWidth;
      final h = c.maxHeight;
      switch (media.mode) {
        case 'full':
          return Stack(fit: StackFit.expand, children: [_content(BoxFit.cover), badge]);
        case 'card':
          final bg = switch (media.bg) {
            'white' => const ColoredBox(color: Colors.white),
            'blur' => ImageFiltered(
                imageFilter: ui.ImageFilter.blur(sigmaX: 14, sigmaY: 14),
                child: ColorFiltered(
                  colorFilter: const ColorFilter.mode(Colors.black38, BlendMode.darken),
                  child: _content(BoxFit.cover),
                ),
              ),
            'none' => const SizedBox.shrink(),
            _ => const ColoredBox(color: Colors.black),
          };
          final bw = w * media.scale;
          final bh = h * 0.8;
          return Stack(fit: StackFit.expand, children: [
            bg,
            Positioned(
              left: (w - bw) / 2,
              top: (h * media.y - bh / 2).clamp(0.0, h - bh),
              width: bw,
              height: bh,
              child: _content(BoxFit.contain),
            ),
            badge,
          ]);
        case 'grid':
          // Split: B-roll di satu sel; clip pembicara di sel lain (di-crop di editor_screen).
          final g = GridLayout.resolve(
            canvasW: w,
            canvasH: h,
            layout: media.bg,
            brollFrac: media.scale.clamp(0.35, 0.65),
          );
          if (widget.assetBaked) {
            return Stack(fit: StackFit.expand, children: [badge]);
          }
          return Stack(
            fit: StackFit.expand,
            children: [
              // Tutup area B-roll agar video penuh di bawah tidak tembus.
              Positioned(
                left: g.brollLeft,
                top: g.brollTop,
                width: g.brollW,
                height: g.brollH,
                child: const ColoredBox(color: Colors.black),
              ),
              Positioned(
                left: g.brollLeft,
                top: g.brollTop,
                width: g.brollW,
                height: g.brollH,
                child: _content(BoxFit.cover),
              ),
              // Garis pemisah tipis.
              if (g.horizontal)
                Positioned(
                  left: g.layout == 'left' ? g.brollW : g.speakerW,
                  top: 0,
                  width: (w - g.speakerW - g.brollW).clamp(1.0, 3.0),
                  height: h,
                  child: const ColoredBox(color: Color(0x33FFFFFF)),
                )
              else
                Positioned(
                  left: 0,
                  top: g.layout == 'top' ? g.brollH : g.speakerH,
                  width: w,
                  height: (h - g.speakerH - g.brollH).clamp(1.0, 3.0),
                  child: const ColoredBox(color: Color(0x33FFFFFF)),
                ),
              badge,
            ],
          );
        case 'behind':
          // Live fleksibel: tanpa oval statis. Screen + ambang luma + fade bawah.
          // Potongan rambut/jidat akurat hanya di Preview/Export (person-matte solid).
          final layout = BehindLayout.resolve(
            canvasW: w,
            canvasH: h,
            boxWFrac: media.scale,
            boxHFrac: media.scaleY,
            cropFrac: media.crop,
            cropYFrac: media.cropY,
            contentZoom: media.contentZoom,
            cx: media.x,
            cy: media.y,
          );
          final bw = layout.boxW;
          final bh = layout.boxH;
          final frame = Positioned(
            left: layout.left,
            top: layout.top,
            width: bw,
            height: bh,
            child: IgnorePointer(
              child: DecoratedBox(
                decoration: BoxDecoration(
                  border: Border.all(
                    color: const Color(0xFF7CFFB2).withValues(alpha: widget.assetBaked ? 0.55 : 0.22),
                    width: 1,
                  ),
                ),
              ),
            ),
          );
          if (widget.assetBaked) {
            return Stack(fit: StackFit.expand, children: [frame, badge]);
          }
          final fullW = media.scale >= 0.95;
          final blend = media.blend;
          final cutoff = media.lumaCutoff * 255.0;
          // Zoom klip / crop — parity FFmpeg BehindTransform:
          // cover ke (box × zoom), lalu crop/pad ke bingkai (bukan Transform
          // setelah cover: itu tidak menambah area 16:9 saat zoom-out).
          final zx = layout.cropZoomX;
          final zy = layout.cropZoomY;
          final focus = Alignment(
            (media.x * 2 - 1).clamp(-1.0, 1.0),
            (media.y * 2 - 1).clamp(-1.0, 1.0),
          );
          Widget blended;
          if ((zx - 1.0).abs() < 0.001 && (zy - 1.0).abs() < 0.001) {
            blended = _content(BoxFit.cover);
          } else {
            final coverW = bw * zx;
            final coverH = bh * zy;
            blended = ClipRect(
              child: OverflowBox(
                alignment: focus,
                minWidth: coverW,
                maxWidth: coverW,
                minHeight: coverH,
                maxHeight: coverH,
                child: SizedBox(
                  width: coverW,
                  height: coverH,
                  child: _content(BoxFit.cover),
                ),
              ),
            );
          }
          final matrix = _behindMatrix(blend, cutoff);
          if (matrix != null) {
            blended = ColorFiltered(colorFilter: ColorFilter.matrix(matrix), child: blended);
          }
          final backdrop = blend == 'backdrop';
          if (backdrop) {
            final sigma = (w / 1080.0 * 1.6).clamp(0.5, 4.0);
            blended = ImageFiltered(
              imageFilter: ui.ImageFilter.blur(sigmaX: sigma, sigmaY: sigma),
              child: blended,
            );
          }
          if (!fullW) {
            blended = ShaderMask(
              blendMode: BlendMode.dstIn,
              shaderCallback: (rect) => LinearGradient(
                begin: Alignment.centerLeft,
                end: Alignment.centerRight,
                colors: const [
                  Colors.transparent,
                  Colors.white,
                  Colors.white,
                  Colors.transparent,
                ],
                stops: const [0.0, 0.08, 0.92, 1.0],
              ).createShader(rect),
              child: blended,
            );
          }
          // Fade bawah ≈ pow(1-Y/H, 1.6) di FFmpeg.
          blended = ShaderMask(
            blendMode: BlendMode.dstIn,
            shaderCallback: (rect) => LinearGradient(
              begin: Alignment.topCenter,
              end: Alignment.bottomCenter,
              colors: const [
                Colors.white,
                Color(0x80FFFFFF),
                Color(0x26FFFFFF),
                Colors.transparent,
              ],
              stops: const [0.0, 0.35, 0.70, 1.0],
            ).createShader(rect),
            child: blended,
          );
          // Latar di Live tanpa person-matte: sedikit lebih tembus agar muka tetap terlihat.
          final opacity = media.opacity * (backdrop ? 0.75 : 1.0);
          if (opacity < 0.999) blended = Opacity(opacity: opacity, child: blended);
          // Screen harus paling luar agar blend ke video di bawah, bukan ke layer transparan.
          if (blend == 'screen') blended = _ScreenBlend(child: blended);
          return Stack(
            fit: StackFit.expand,
            children: [
              Positioned(
                left: layout.left,
                top: layout.top,
                width: bw,
                height: bh,
                child: blended,
              ),
              frame,
              badge,
            ],
          );
        default:
          final bw = w * media.scale;
          final bh = media.mode == 'sticker' ? h * 0.62 : h * 0.8;
          return Stack(children: [
            Positioned(
              left: w * media.x - bw / 2,
              top: h * media.y - bh / 2,
              width: bw,
              height: bh,
              child: Center(
                child: Container(
                  decoration: media.mode == 'pip'
                      ? BoxDecoration(border: Border.all(color: Colors.white, width: 2.5))
                      : null,
                  child: _content(BoxFit.contain),
                ),
              ),
            ),
            badge,
          ]);
      }
    });
  }
}

// =============================================================================
// Panel Media
// =============================================================================

class MediaPanel extends ConsumerStatefulWidget {
  const MediaPanel({
    super.key,
    required this.clip,
    required this.timeline,
    required this.mediaHost,
    required this.header,
    required this.onSeek,
  });

  final Clip clip;
  final ClipTimelineController timeline;
  final String mediaHost;
  final Widget header;
  final ValueChanged<int> onSeek;

  @override
  ConsumerState<MediaPanel> createState() => _MediaPanelState();
}

class _MediaPanelState extends ConsumerState<MediaPanel> {
  bool _busy = false;
  String? _busyLabel;
  bool _suggesting = false;
  String? _engine;
  int _variant = 0;
  final _pexelsCtl = TextEditingController();
  final _pixabayCtl = TextEditingController();

  MediaActions get _actions => MediaActions(
        ref: ref,
        clip: widget.clip,
        timeline: widget.timeline,
        mediaHost: widget.mediaHost,
      );

  @override
  void dispose() {
    _pexelsCtl.dispose();
    _pixabayCtl.dispose();
    super.dispose();
  }

  void _toast(String msg, {bool error = false}) {
    if (!mounted) return;
    ScaffoldMessenger.of(context).showSnackBar(SnackBar(
      content: Text(msg),
      backgroundColor: error ? Colors.red.shade800 : CfColors.surfaceHigh,
      duration: Duration(seconds: error ? 5 : 3),
    ));
  }

  Future<T?> _run<T>(String label, Future<T> Function() job) async {
    if (_busy) return null;
    setState(() {
      _busy = true;
      _busyLabel = label;
    });
    try {
      return await job();
    } catch (e) {
      _toast(e.toString().replaceFirst(RegExp(r'^ApiException( \(\d+\))?: '), ''), error: true);
      return null;
    } finally {
      if (mounted) {
        setState(() {
          _busy = false;
          _busyLabel = null;
        });
      }
    }
  }

  /// Taruh media dan beri tahu bila gagal (tidak ada celah kosong di rentang klip).
  String? _place(MediaItem item, {String? intoSlotId, bool fillSelected = true}) {
    final id = _actions.place(item, intoSlotId: intoSlotId, fillSelected: fillSelected);
    if (id == null) {
      _toast(
        'Track Media penuh di rentang klip ini. Hapus / perpendek media lain, '
        'atau pilih slot untuk diganti.',
        error: true,
      );
    }
    return id;
  }

  void _placeAll(List<MediaItem> items) {
    var placed = 0;
    for (final (i, it) in items.indexed) {
      if (_actions.place(it, fillSelected: i == 0) == null) break;
      placed++;
    }
    if (placed == items.length) {
      _toast(placed == 1
          ? '${items.first.name} ditaruh di timeline.'
          : '$placed media ditaruh di timeline.');
    } else {
      _toast(
        '$placed dari ${items.length} media ditaruh; sisanya ada di Library '
        '(track Media penuh di rentang klip).',
        error: placed == 0,
      );
    }
  }

  Future<void> _import() async {
    final items = await _run('Mengimpor...', _actions.pickAndImport);
    if (items != null && items.isNotEmpty) _placeAll(items);
  }

  Future<void> _paste() async {
    final items = await _run('Menempel...', _actions.pasteFromClipboard);
    if (items == null) return;
    if (items.isEmpty) {
      _toast('Clipboard tidak berisi gambar atau file video/foto.');
      return;
    }
    _placeAll(items);
  }

  Future<void> _suggest() async {
    setState(() => _suggesting = true);
    try {
      final style = widget.clip.motionSpec?['clip_style'];
      final styleId = style is Map ? style['id'] as String? : null;
      final (slots, engine) = await suggestBroll(
        ref,
        widget.clip.id,
        variant: _variant,
        styleId: styleId,
      );
      _variant++;
      final added = widget.timeline.setMediaSlots([
        for (final s in slots)
          {
            ...s,
            'asset_kind': s['asset_kind'] ?? s['kind'],
            'label':
                'AI · ${(s['asset_kind'] ?? s['kind'] ?? 'SLOT').toString().toUpperCase()} · ${s['visual'] ?? s['query_en'] ?? 'Aset'}',
          },
      ]);
      setState(() => _engine = engine);
      _toast(added == 0
          ? 'Tidak ada slot baru (semua momen sudah terisi media).'
          : '$added slot kosong ditaruh di track Media. Generate aset sesuai saran, lalu isi slot.');
    } catch (e) {
      _toast(e.toString().replaceFirst(RegExp(r'^ApiException( \(\d+\))?: '), ''), error: true);
    } finally {
      if (mounted) setState(() => _suggesting = false);
    }
  }

  Future<void> _searchStock({TimelineMedia? slot}) async {
    final item = await showDialog<MediaItem>(
      context: context,
      builder: (_) => _StockDialog(
        clipId: widget.clip.id,
        initialQuery: slot?.queryEn.isNotEmpty == true ? slot!.queryEn : (slot?.visual ?? ''),
        hint: slot?.visual,
      ),
    );
    if (item == null) return;
    _place(item, intoSlotId: slot?.id);
  }

  Future<void> _cutout(MediaItem item, {TimelineMedia? replaceIn}) async {
    final out = await _run(
      'Memotong latar (pertama kali mengunduh model ~170 MB)...',
      () => cutoutClipMedia(ref, widget.clip.id, item.name),
    );
    if (out == null) return;
    if (replaceIn != null) {
      widget.timeline.updateMedia(
        replaceIn.id,
        {
          'file': out.name,
          'kind': 'image',
          'mode': 'sticker',
          'thumb_url': '${widget.mediaHost}${out.thumbUrl}',
          'url': '${widget.mediaHost}${out.url}',
        },
        label: out.name,
      );
    }
    _toast('Stiker ${out.name} dibuat.');
  }

  Future<void> _delete(MediaItem item) async {
    final used = _actions.segments.any((m) => m.file == item.name);
    if (used) {
      _toast('Media masih dipakai di timeline. Hapus segmennya dulu.', error: true);
      return;
    }
    await _run('Menghapus...', () => deleteClipMedia(ref, widget.clip.id, item.name));
  }

  @override
  Widget build(BuildContext context) {
    final library = ref.watch(clipMediaProvider(widget.clip.id));
    final segments = TimelineMedia.fromEditSpec(widget.clip.editSpec);
    final slots = segments.where((m) => m.isSlot).toList();
    final items = library.value ?? const <MediaItem>[];

    return Column(
      children: [
        widget.header,
        if (_busy)
          LinearProgressIndicator(
            minHeight: 2,
            color: CfTrackColors.standard.overlay,
            backgroundColor: CfColors.surface,
          ),
        Expanded(
          child: ValueListenableBuilder<String?>(
            valueListenable: widget.timeline.selectedId,
            builder: (context, selId, _) {
              final selected = segments.where((m) => m.id == selId).firstOrNull;
              return ListView(
                padding: const EdgeInsets.all(14),
                children: [
                  _importBox(),
                  const SizedBox(height: 14),
                  _aiSection(slots, selected),
                  if (selected != null && !selected.isSlot) ...[
                    const SizedBox(height: 14),
                    _selectedEditor(selected, items),
                  ],
                  const SizedBox(height: 14),
                  _sectionTitle(
                    'Library klip (${items.length})',
                    trailing: library.isLoading
                        ? const SizedBox(
                            width: 12, height: 12, child: CircularProgressIndicator(strokeWidth: 1.5))
                        : null,
                  ),
                  const SizedBox(height: 6),
                  if (selected?.isSlot == true)
                    _hintBox('Slot "${selected!.visual}" dipilih: klik media di bawah untuk mengisinya.'),
                  if (items.isEmpty && !library.isLoading)
                    _hintBox('Belum ada media. Impor, tarik file ke editor, atau tekan Ctrl+V.')
                  else
                    _libraryGrid(items, selected),
                  const SizedBox(height: 14),
                  _stockKeysSection(),
                ],
              );
            },
          ),
        ),
      ],
    );
  }

  Widget _sectionTitle(String t, {Widget? trailing}) => Row(
        children: [
          Expanded(
            child: Text(
              t,
              style: const TextStyle(
                color: CfColors.textPrimary,
                fontSize: 13,
                fontWeight: FontWeight.bold,
              ),
            ),
          ),
          ?trailing,
        ],
      );

  Widget _hintBox(String t) => Container(
        width: double.infinity,
        margin: const EdgeInsets.only(bottom: 8),
        padding: const EdgeInsets.all(10),
        decoration: BoxDecoration(
          borderRadius: CfRadius.bMd,
          border: Border.all(color: CfColors.border),
        ),
        child: Text(t, style: const TextStyle(color: CfColors.textTertiary, fontSize: 11.5)),
      );

  Widget _importBox() {
    final accent = CfTrackColors.standard.overlay;
    return Container(
      padding: const EdgeInsets.all(12),
      decoration: BoxDecoration(
        borderRadius: CfRadius.bMd,
        border: Border.all(color: accent.withValues(alpha: 0.5)),
        color: accent.withValues(alpha: 0.06),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(children: [
            Icon(LucideIcons.imagePlus, size: 16, color: accent),
            const SizedBox(width: 8),
            const Expanded(
              child: Text(
                'Video / foto baru',
                style: TextStyle(color: CfColors.textPrimary, fontSize: 13, fontWeight: FontWeight.w600),
              ),
            ),
            if (_busyLabel != null)
              Flexible(
                child: Text(
                  _busyLabel!,
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(color: CfColors.textTertiary, fontSize: 10.5),
                ),
              ),
          ]),
          const SizedBox(height: 4),
          const Text(
            'Tarik & lepas file dari Explorer ke editor atau tekan Ctrl+V (gambar/file yang disalin) '
            'untuk langsung menaruhnya di playhead.',
            style: TextStyle(color: CfColors.textSecondary, fontSize: 11),
          ),
          const SizedBox(height: 10),
          Row(children: [
            Expanded(
              child: OutlinedButton.icon(
                onPressed: _busy ? null : _import,
                icon: const Icon(LucideIcons.folderOpen, size: 14),
                label: const Text('Impor file', style: TextStyle(fontSize: 12)),
              ),
            ),
            const SizedBox(width: 8),
            Expanded(
              child: OutlinedButton.icon(
                onPressed: _busy ? null : _paste,
                icon: const Icon(LucideIcons.clipboardPaste, size: 14),
                label: const Text('Tempel', style: TextStyle(fontSize: 12)),
              ),
            ),
            const SizedBox(width: 8),
            Expanded(
              child: OutlinedButton.icon(
                onPressed: _busy ? null : () => _searchStock(),
                icon: const Icon(LucideIcons.search, size: 14),
                label: const Text('Stok', style: TextStyle(fontSize: 12)),
              ),
            ),
          ]),
        ],
      ),
    );
  }

  Widget _aiSection(List<TimelineMedia> slots, TimelineMedia? selected) {
    final clipStart = widget.clip.startMs;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        _sectionTitle(
          'Slot aset kosong (AI)',
          trailing: _engine == null
              ? null
              : Text(_engine!, style: const TextStyle(color: CfColors.textTertiary, fontSize: 10)),
        ),
        const SizedBox(height: 4),
        const Text(
          'AI baca transkrip → slot kosong + prompt generate. Salin prompt, buat aset, lalu isi slot di sini atau di timeline (track B-roll).',
          style: TextStyle(color: CfColors.textTertiary, fontSize: 11),
        ),
        const SizedBox(height: 6),
        SizedBox(
          width: double.infinity,
          child: ElevatedButton.icon(
            onPressed: _suggesting ? null : _suggest,
            style: ElevatedButton.styleFrom(
              backgroundColor: CfColors.brand,
              foregroundColor: CfColors.onAccent,
            ),
            icon: _suggesting
                ? const SizedBox(
                    width: 14, height: 14, child: CircularProgressIndicator(strokeWidth: 2))
                : const Icon(LucideIcons.sparkles, size: 15),
            label: Text(
              _suggesting
                  ? 'AI membaca transkrip...'
                  : slots.isEmpty
                      ? 'Sarankan aset dari transkrip'
                      : 'Sarankan ulang',
              style: const TextStyle(fontSize: 12, fontWeight: FontWeight.w600),
            ),
          ),
        ),
        const SizedBox(height: 8),
        for (final s in slots) _slotCard(s, s.id == selected?.id, clipStart),
      ],
    );
  }

  Widget _slotCard(TimelineMedia s, bool selected, int clipStart) {
    final accent = CfTrackColors.standard.overlay;
    final mode = kMediaModes[s.mode];
    return Container(
      margin: const EdgeInsets.only(bottom: 8),
      decoration: BoxDecoration(
        color: selected ? accent.withValues(alpha: 0.12) : CfColors.surfaceRaised,
        borderRadius: CfRadius.bMd,
        border: Border.all(color: selected ? accent : CfColors.border, width: selected ? 1.5 : 1),
      ),
      child: InkWell(
        borderRadius: CfRadius.bMd,
        onTap: () {
          widget.timeline.select(s.id);
          widget.onSeek(s.startMs);
        },
        child: Padding(
          padding: const EdgeInsets.fromLTRB(10, 8, 6, 6),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(children: [
                Icon(mode?.icon ?? Icons.movie, size: 14, color: accent),
                const SizedBox(width: 6),
                if (s.assetKind.isNotEmpty) ...[
                  Container(
                    padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1),
                    decoration: BoxDecoration(
                      color: accent.withValues(alpha: 0.2),
                      borderRadius: BorderRadius.circular(4),
                    ),
                    child: Text(
                      s.assetKind.toUpperCase(),
                      style: TextStyle(color: accent, fontSize: 9, fontWeight: FontWeight.w700),
                    ),
                  ),
                  const SizedBox(width: 6),
                ],
                Expanded(
                  child: Text(
                    s.visual.isNotEmpty ? s.visual : s.queryEn,
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(color: CfColors.textPrimary, fontSize: 12, fontWeight: FontWeight.w600),
                  ),
                ),
                Text(
                  _fmtSec(s.startMs - clipStart),
                  style: const TextStyle(color: CfColors.textTertiary, fontSize: 10, fontFamily: 'monospace'),
                ),
              ]),
              if (s.spoken.isNotEmpty)
                Padding(
                  padding: const EdgeInsets.only(top: 4),
                  child: Text(
                    '"${s.spoken}"',
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(color: CfColors.textSecondary, fontSize: 11, fontStyle: FontStyle.italic),
                  ),
                ),
              if (s.generateHint.isNotEmpty)
                Padding(
                  padding: const EdgeInsets.only(top: 4),
                  child: Text(
                    'Generate: ${s.generateHint}',
                    maxLines: selected ? 4 : 2,
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(color: CfColors.textSecondary, fontSize: 10.5),
                  ),
                ),
              if (s.reason.isNotEmpty && selected)
                Padding(
                  padding: const EdgeInsets.only(top: 4),
                  child: Text(s.reason, style: const TextStyle(color: CfColors.textTertiary, fontSize: 10.5)),
                ),
              const SizedBox(height: 6),
              Wrap(spacing: 6, runSpacing: 4, crossAxisAlignment: WrapCrossAlignment.center, children: [
                _miniButton(LucideIcons.search, 'Cari stok', () => _searchStock(slot: s)),
                _miniButton(LucideIcons.mousePointerClick, 'Pakai library', () {
                  widget.timeline.select(s.id);
                  _toast('Klik media di Library untuk mengisi slot ini.');
                }),
                _miniButton(LucideIcons.clipboardPaste, 'Tempel', () async {
                  widget.timeline.select(s.id);
                  await _paste();
                }),
                if (s.queryEn.isNotEmpty)
                  Text('🔎 ${s.queryEn}', style: const TextStyle(color: CfColors.textTertiary, fontSize: 10)),
                IconButton(
                  tooltip: 'Hapus slot',
                  visualDensity: VisualDensity.compact,
                  icon: const Icon(Icons.close, size: 15, color: CfColors.textTertiary),
                  onPressed: () => widget.timeline.removeSegment(s.id),
                ),
              ]),
            ],
          ),
        ),
      ),
    );
  }

  Widget _miniButton(IconData icon, String label, VoidCallback onTap) => InkWell(
        borderRadius: BorderRadius.circular(6),
        onTap: _busy ? null : onTap,
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
          decoration: BoxDecoration(
            borderRadius: BorderRadius.circular(6),
            border: Border.all(color: CfColors.border),
          ),
          child: Row(mainAxisSize: MainAxisSize.min, children: [
            Icon(icon, size: 12, color: CfColors.textSecondary),
            const SizedBox(width: 4),
            Text(label, style: const TextStyle(color: CfColors.textSecondary, fontSize: 10.5)),
          ]),
        ),
      );

  Widget _chips<T>(String title, Map<T, String> options, T value, ValueChanged<T> onPick) => Padding(
        padding: const EdgeInsets.only(top: 8),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(title, style: const TextStyle(color: CfColors.textSecondary, fontSize: 11)),
            const SizedBox(height: 4),
            Wrap(spacing: 5, runSpacing: 5, children: [
              for (final e in options.entries)
                ChoiceChip(
                  visualDensity: VisualDensity.compact,
                  label: Text(e.value, style: const TextStyle(fontSize: 10.5)),
                  selected: e.key == value,
                  selectedColor: CfTrackColors.standard.overlay.withValues(alpha: 0.3),
                  backgroundColor: CfColors.surface,
                  // Hanya saat dipilih (true): hindari onSelected(false) mengembalikan nilai lama.
                  onSelected: (sel) {
                    if (sel) onPick(e.key);
                  },
                ),
            ]),
          ],
        ),
      );

  Widget _slider(String label, double value, double min, double max, ValueChanged<double> onChanged) => Row(
        children: [
          SizedBox(
            width: 64,
            child: Text(label, style: const TextStyle(color: CfColors.textSecondary, fontSize: 11)),
          ),
          Expanded(
            child: Slider(
              value: value.clamp(min, max),
              min: min,
              max: max,
              activeColor: CfTrackColors.standard.overlay,
              onChanged: (v) => onChanged((v * 100).round() / 100),
            ),
          ),
          SizedBox(
            width: 34,
            child: Text('${(value * 100).round()}%',
                style: const TextStyle(color: CfColors.textTertiary, fontSize: 10, fontFamily: 'monospace')),
          ),
        ],
      );

  /// Belakang: sekali saja perbaikan default buruk (Y terlalu atas / di dahi).
  final Set<String> _behindNudged = {};

  Widget _selectedEditor(TimelineMedia m, List<MediaItem> items) {
    final accent = CfTrackColors.standard.overlay;
    final item = items.where((i) => i.name == m.file).firstOrNull;
    void set(Map<String, dynamic> patch) => widget.timeline.updateMedia(m.id, patch);
    if (m.mode == 'behind' && m.file.isNotEmpty) {
      // Segmen lama di dahi (Y terlalu atas) → sekali naik ke zona kepala.
      final badY = m.y < 0.20;
      final key = '${m.id}_behind_y';
      if (badY && _behindNudged.add(key)) {
        WidgetsBinding.instance.addPostFrameCallback((_) {
          if (!mounted) return;
          set({'y': 0.32});
        });
      }
    }
    return Container(
      padding: const EdgeInsets.all(10),
      decoration: BoxDecoration(
        color: accent.withValues(alpha: 0.08),
        borderRadius: CfRadius.bMd,
        border: Border.all(color: accent, width: 1.5),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(children: [
            ClipRRect(
              borderRadius: BorderRadius.circular(4),
              child: SizedBox(
                width: 40,
                height: 56,
                child: m.thumbUrl == null
                    ? const ColoredBox(color: Colors.black26)
                    : Image.network(
                        m.thumbUrl!.startsWith('http')
                            ? m.thumbUrl!
                            : '${widget.mediaHost}${m.thumbUrl}',
                        fit: BoxFit.cover,
                        errorBuilder: (_, _, _) =>
                            const ColoredBox(color: Colors.black26),
                      ),
              ),
            ),
            const SizedBox(width: 10),
            Expanded(
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Text(m.file,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(color: CfColors.textPrimary, fontSize: 12, fontWeight: FontWeight.w700)),
                Text(
                  '${_fmtSec(m.startMs - widget.clip.startMs)} · ${(m.durMs / 1000).toStringAsFixed(1)} dtk'
                  '${m.isVideo ? ' · video (tanpa suara)' : ''}',
                  style: const TextStyle(color: CfColors.textTertiary, fontSize: 10.5),
                ),
                if (m.visual.isNotEmpty)
                  Text('Slot AI: ${m.visual}',
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: const TextStyle(color: CfColors.textTertiary, fontSize: 10.5)),
              ]),
            ),
            IconButton(
              tooltip: 'Hapus dari timeline',
              icon: const Icon(Icons.delete_outline, size: 17, color: Colors.redAccent),
              onPressed: () => widget.timeline.removeSegment(m.id),
            ),
          ]),
          _chips<String>(
            'Tampilan',
            {for (final e in kMediaModes.entries) e.key: e.value.label},
            m.mode,
            (v) {
              final patch = <String, dynamic>{
                'mode': v,
                'scale': kMediaModes[v]!.defaultScale,
              };
              // Belakang kepala: besar, samping, Y zona kepala (bukan dahi/tengah).
              if (v == 'behind') {
                // Default editorial: full-width, zona belakang kepala, pivot pusat.
                patch['x'] = 0.5;
                patch['y'] = 0.32;
                patch['scale'] = 1.0;
                patch['scale_y'] = 0.65;
                patch['content_zoom'] = 0.85;
                patch['crop'] = 0.0;
                patch['crop_y'] = 0.0;
                patch['luma_cutoff'] = 0.22;
                patch['blend'] = 'backdrop';
                patch['lock_aspect'] = false;
                patch['transition'] = 'fade';
              } else if (v == 'grid') {
                patch['bg'] = 'right';
                patch['scale'] = 0.5;
                patch['transition'] = 'fade';
                patch['x'] = 0.5;
                patch['y'] = 0.5;
              }
              set(patch);
            },
          ),
          Padding(
            padding: const EdgeInsets.only(top: 2),
            child: Text(kMediaModes[m.mode]?.hint ?? '',
                style: const TextStyle(color: CfColors.textTertiary, fontSize: 10.5)),
          ),
          if (m.mode == 'behind') ...[
            _chips<String>('Blend', kBehindBlends, m.blend, (v) => set({'blend': v})),
            Padding(
              padding: const EdgeInsets.only(top: 2),
              child: Text(kBehindBlendHints[m.blend] ?? '',
                  style: const TextStyle(color: CfColors.textTertiary, fontSize: 10.5)),
            ),
          ],
          if (m.mode == 'grid')
            _chips<String>('Posisi B-roll', kGridLayouts, m.bg, (v) => set({'bg': v})),
          if (m.mode == 'card') _chips<String>('Latar', kMediaBgs, m.bg, (v) => set({'bg': v})),
          _chips<String>('Warna', kMediaLooks, m.look, (v) => set({'look': v})),
          _chips<String>(
            'Transisi masuk',
            kMediaTransitions,
            m.transition,
            (v) => set({'transition': v}),
          ),
          if (m.mode != 'full') ...[
            const SizedBox(height: 6),
            if (m.mode == 'grid') ...[
              _slider(
                'Lebar sel B-roll',
                m.scale.clamp(0.35, 0.65),
                0.35,
                0.65,
                (v) => set({'scale': v}),
              ),
            ] else if (m.mode == 'behind') ...[
              Row(
                children: [
                  Expanded(
                    child: Text(
                      'Bingkai (pivot pusat)',
                      style: TextStyle(color: CfColors.textSecondary, fontSize: 11),
                    ),
                  ),
                  IconButton(
                    tooltip: m.lockAspect ? 'Rasio terkunci' : 'Kunci rasio',
                    visualDensity: VisualDensity.compact,
                    padding: EdgeInsets.zero,
                    constraints: const BoxConstraints(minWidth: 32, minHeight: 32),
                    onPressed: () {
                      final lock = !m.lockAspect;
                      final patch = <String, dynamic>{'lock_aspect': lock};
                      if (lock) {
                        const canvasW = 1080.0;
                        const canvasH = 1920.0;
                        final ratio = m.scale > 0.01 ? m.scaleY / m.scale : 0.65;
                        patch['scale_y'] = BehindLayout.lockedHeightFrac(
                          boxWFrac: m.scale.clamp(0.15, 1.0),
                          canvasW: canvasW,
                          canvasH: canvasH,
                          srcW: item?.width ?? 0,
                          srcH: item?.height ?? 0,
                          fallbackHFrac: (m.scale * ratio).clamp(0.10, 1.0),
                        );
                      }
                      set(patch);
                    },
                    icon: Icon(
                      m.lockAspect ? Icons.lock : Icons.lock_open,
                      size: 16,
                      color: m.lockAspect
                          ? CfTrackColors.standard.overlay
                          : CfColors.textTertiary,
                    ),
                  ),
                ],
              ),
              _slider(
                'Lebar',
                m.scale.clamp(0.15, 1.0),
                0.15,
                1.0,
                (v) {
                  final patch = <String, dynamic>{'scale': v};
                  if (m.lockAspect) {
                    const canvasW = 1080.0;
                    const canvasH = 1920.0;
                    final ratio = m.scale > 0.01 ? m.scaleY / m.scale : 0.65;
                    patch['scale_y'] = BehindLayout.lockedHeightFrac(
                      boxWFrac: v,
                      canvasW: canvasW,
                      canvasH: canvasH,
                      srcW: item?.width ?? 0,
                      srcH: item?.height ?? 0,
                      fallbackHFrac: (v * ratio).clamp(0.10, 1.0),
                    );
                  }
                  set(patch);
                },
              ),
              _slider(
                'Tinggi',
                m.scaleY.clamp(0.10, 1.0),
                0.10,
                1.0,
                (v) {
                  final patch = <String, dynamic>{'scale_y': v};
                  if (m.lockAspect) {
                    const canvasW = 1080.0;
                    const canvasH = 1920.0;
                    final ratio = m.scaleY > 0.01 ? m.scale / m.scaleY : 1.0;
                    patch['scale'] = BehindLayout.lockedWidthFrac(
                      boxHFrac: v,
                      canvasW: canvasW,
                      canvasH: canvasH,
                      srcW: item?.width ?? 0,
                      srcH: item?.height ?? 0,
                      fallbackWFrac: (v * ratio).clamp(0.15, 1.0),
                    );
                  }
                  set(patch);
                },
              ),
              _slider(
                'Zoom klip',
                m.contentZoom.clamp(0.50, 2.00),
                0.50,
                2.00,
                (v) => set({'content_zoom': v}),
              ),
              const Padding(
                padding: EdgeInsets.only(bottom: 4),
                child: Text(
                  '100% = isi penuh bingkai (cover). Turunkan bila klip 16:9 terlalu zoom di atas blur BG.',
                  style: TextStyle(color: CfColors.textTertiary, fontSize: 10),
                ),
              ),
              _slider(
                'Crop lebar',
                m.crop,
                0,
                0.40,
                (v) => set({'crop': v}),
              ),
              _slider(
                'Crop tinggi',
                m.cropY,
                0,
                0.40,
                (v) => set({'crop_y': v}),
              ),
              _slider(
                'Opacity',
                m.opacity,
                0.10,
                1.0,
                (v) => set({'opacity': v}),
              ),
              if (m.blend == 'screen' || m.blend == 'luma' || m.blend == 'backdrop')
                _slider(
                  m.blend == 'screen' ? 'Titik Hitam' : 'Ambang Luma',
                  m.lumaCutoff,
                  0,
                  0.60,
                  (v) => set({'luma_cutoff': v}),
                ),
            ] else
              _slider(
                'Ukuran',
                m.scale.clamp(0.15, 1.0),
                0.15,
                1.0,
                (v) => set({'scale': v}),
              ),
            if (m.mode != 'card' && m.mode != 'grid') ...[
              _slider('Posisi X', m.x, 0, 1, (v) => set({'x': v})),
              _slider('Posisi Y', m.y, 0, 1, (v) => set({'y': v})),
            ],
            if (m.mode == 'behind') ...[
              if (m.scale >= 0.95 || m.contentZoom != 1.0)
                Padding(
                  padding: const EdgeInsets.only(bottom: 4),
                  child: Text(
                    m.scale >= 0.95 && (m.contentZoom - 1.0).abs() < 0.01
                        ? 'Lebar 100% + Zoom 100%: X hampir tidak menggeser. '
                            'Turunkan Zoom klip (mis. 70–85%) agar 16:9 lebih utuh, '
                            'atau kecilkan Lebar agar Posisi X menggerakkan bingkai.'
                        : 'X/Y menggeser bingkai di kanvas dan fokus isi dalam Zoom klip.',
                    style: const TextStyle(
                        color: CfColors.textTertiary, fontSize: 10),
                  ),
                ),
              const Padding(
                padding: EdgeInsets.only(top: 4),
                child: Text(
                  'Kertas terang berteks gelap → pakai Luma atau cutout (Alpha); Screen terbaik untuk aset latar hitam. '
                  'Rambut gelap ditutup morph closing di Preview/Export.',
                  style: TextStyle(color: CfColors.textTertiary, fontSize: 10.5),
                ),
              ),
            ],
            if (m.mode == 'grid')
              const Padding(
                padding: EdgeInsets.only(top: 4),
                child: Text(
                  'Clip asli mengisi sel lawan B-roll. Preview/Export memakai bakaran split yang sama.',
                  style: TextStyle(color: CfColors.textTertiary, fontSize: 10.5),
                ),
              ),
          ],
          if (item != null && !item.alpha)
            Align(
              alignment: Alignment.centerLeft,
              child: TextButton.icon(
                onPressed: _busy ? null : () => _cutout(item, replaceIn: m),
                icon: const Icon(LucideIcons.scissors, size: 14),
                label: const Text('Potong latar → jadikan stiker', style: TextStyle(fontSize: 11.5)),
              ),
            ),
        ],
      ),
    );
  }

  Widget _libraryGrid(List<MediaItem> items, TimelineMedia? selected) {
    final accent = CfTrackColors.standard.overlay;
    final usedFiles = TimelineMedia.fromEditSpec(widget.clip.editSpec)
        .map((m) => m.file)
        .toSet();
    return GridView.builder(
      shrinkWrap: true,
      physics: const NeverScrollableScrollPhysics(),
      itemCount: items.length,
      gridDelegate: const SliverGridDelegateWithMaxCrossAxisExtent(
        maxCrossAxisExtent: 120,
        mainAxisSpacing: 6,
        crossAxisSpacing: 6,
        childAspectRatio: 0.62,
      ),
      itemBuilder: (context, i) {
        final it = items[i];
        final used = usedFiles.contains(it.name);
        return Tooltip(
          message: selected?.isSlot == true ? 'Isi slot "${selected!.visual}"' : 'Taruh di playhead',
          child: InkWell(
            borderRadius: CfRadius.bMd,
            onTap: () => _place(it, intoSlotId: selected?.isSlot == true ? selected!.id : null),
            onSecondaryTapDown: (d) => _itemMenu(it, d.globalPosition),
            onLongPress: () => _itemMenu(it, null),
            child: Container(
              decoration: BoxDecoration(
                borderRadius: CfRadius.bMd,
                border: Border.all(color: used ? accent : CfColors.border),
                color: it.alpha ? const Color(0xFF2A2A2A) : Colors.black,
              ),
              clipBehavior: ui.Clip.antiAlias,
              child: Stack(fit: StackFit.expand, children: [
                Image.network(
                  '${widget.mediaHost}${it.thumbUrl}',
                  fit: it.alpha ? BoxFit.contain : BoxFit.cover,
                  cacheWidth: 240,
                  gaplessPlayback: true,
                  errorBuilder: (_, _, _) =>
                      const Icon(Icons.broken_image_outlined, color: CfColors.textTertiary),
                ),
                Positioned(
                  left: 4,
                  top: 4,
                  child: _badge(it.isVideo
                      ? '▶ ${(it.durationMs / 1000).toStringAsFixed(1)}s'
                      : it.alpha
                          ? 'Stiker'
                          : 'Foto'),
                ),
                if (it.provider == 'pexels' || it.provider == 'pixabay')
                  Positioned(right: 4, top: 4, child: _badge(it.provider)),
                Positioned(
                  right: 0,
                  bottom: 0,
                  child: PopupMenuButton<String>(
                    tooltip: 'Opsi',
                    iconSize: 16,
                    padding: EdgeInsets.zero,
                    icon: const Icon(Icons.more_vert, color: Colors.white, size: 16),
                    color: CfColors.surfaceHigh,
                    onSelected: (v) => _onItemAction(it, v),
                    itemBuilder: (_) => _itemMenuItems(it),
                  ),
                ),
              ]),
            ),
          ),
        );
      },
    );
  }

  Widget _badge(String t) => Container(
        padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 1),
        decoration: BoxDecoration(color: Colors.black.withValues(alpha: 0.6), borderRadius: BorderRadius.circular(3)),
        child: Text(t, style: const TextStyle(color: Colors.white, fontSize: 9, fontWeight: FontWeight.w600)),
      );

  List<PopupMenuEntry<String>> _itemMenuItems(MediaItem it) => [
        const PopupMenuItem(value: 'place', height: 32, child: Text('Taruh di playhead', style: TextStyle(fontSize: 12))),
        if (!it.alpha)
          const PopupMenuItem(value: 'cutout', height: 32, child: Text('Potong latar → stiker', style: TextStyle(fontSize: 12))),
        const PopupMenuItem(
            value: 'delete', height: 32, child: Text('Hapus dari library', style: TextStyle(fontSize: 12, color: Colors.redAccent))),
      ];

  Future<void> _itemMenu(MediaItem it, Offset? global) async {
    final box = context.findRenderObject() as RenderBox?;
    final pos = global ?? box?.localToGlobal(Offset.zero) ?? Offset.zero;
    final v = await showMenu<String>(
      context: context,
      position: RelativeRect.fromLTRB(pos.dx, pos.dy, pos.dx + 1, pos.dy + 1),
      color: CfColors.surfaceHigh,
      items: _itemMenuItems(it),
    );
    if (v != null) _onItemAction(it, v);
  }

  void _onItemAction(MediaItem it, String v) {
    switch (v) {
      case 'place':
        _place(it, fillSelected: false);
      case 'cutout':
        _cutout(it);
      case 'delete':
        _delete(it);
    }
  }

  Widget _stockKeysSection() {
    final keys = ref.watch(stockKeysProvider).value;
    final hasAny = keys != null && keys.values.any((v) => v);
    return Theme(
      data: Theme.of(context).copyWith(dividerColor: Colors.transparent),
      child: ExpansionTile(
        tilePadding: EdgeInsets.zero,
        initiallyExpanded: keys != null && !hasAny,
        title: Text(
          hasAny
              ? 'Stok aktif: ${keys.entries.where((e) => e.value).map((e) => e.key).join(' + ')}'
              : 'API key stok (Pexels / Pixabay, gratis)',
          style: const TextStyle(color: CfColors.textSecondary, fontSize: 12),
        ),
        children: [
          const Text(
            'Daftar gratis di pexels.com/api dan pixabay.com/api/docs, lalu tempel key-nya. '
            'Key disimpan di Windows Credential Manager, tidak ikut ke git.',
            style: TextStyle(color: CfColors.textTertiary, fontSize: 11),
          ),
          const SizedBox(height: 8),
          TextField(
            controller: _pexelsCtl,
            obscureText: true,
            style: const TextStyle(fontSize: 12, color: CfColors.textPrimary),
            decoration: InputDecoration(
              isDense: true,
              labelText: keys?['pexels'] == true ? 'Pexels (tersimpan, isi untuk ganti)' : 'Pexels API key',
            ),
          ),
          const SizedBox(height: 8),
          TextField(
            controller: _pixabayCtl,
            obscureText: true,
            style: const TextStyle(fontSize: 12, color: CfColors.textPrimary),
            decoration: InputDecoration(
              isDense: true,
              labelText: keys?['pixabay'] == true ? 'Pixabay (tersimpan, isi untuk ganti)' : 'Pixabay API key',
            ),
          ),
          const SizedBox(height: 8),
          Align(
            alignment: Alignment.centerRight,
            child: TextButton(
              onPressed: () async {
                final px = _pexelsCtl.text.trim();
                final pb = _pixabayCtl.text.trim();
                if (px.isEmpty && pb.isEmpty) return;
                final ok = await _run('Menyimpan key...', () async {
                  await saveStockKeys(ref,
                      pexels: px.isEmpty ? null : px, pixabay: pb.isEmpty ? null : pb);
                  return true;
                });
                if (ok == true) {
                  _pexelsCtl.clear();
                  _pixabayCtl.clear();
                  _toast('Key stok disimpan.');
                }
              },
              child: const Text('Simpan key'),
            ),
          ),
        ],
      ),
    );
  }
}

// =============================================================================
// Dialog cari stok
// =============================================================================

class _StockDialog extends ConsumerStatefulWidget {
  const _StockDialog({required this.clipId, required this.initialQuery, this.hint});

  final String clipId;
  final String initialQuery;
  final String? hint;

  @override
  ConsumerState<_StockDialog> createState() => _StockDialogState();
}

class _StockDialogState extends ConsumerState<_StockDialog> {
  late final TextEditingController _q = TextEditingController(text: widget.initialQuery);
  String _kind = 'video';
  bool _loading = false;
  String? _error;
  String? _downloading;
  List<StockResult> _results = const [];

  @override
  void initState() {
    super.initState();
    if (widget.initialQuery.trim().isNotEmpty) _search();
  }

  @override
  void dispose() {
    _q.dispose();
    super.dispose();
  }

  Future<void> _search() async {
    final q = _q.text.trim();
    if (q.isEmpty) return;
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      final r = await searchStock(ref, q, kind: _kind);
      if (mounted) setState(() => _results = r);
    } catch (e) {
      if (mounted) setState(() => _error = e.toString().replaceFirst(RegExp(r'^ApiException( \(\d+\))?: '), ''));
    } finally {
      if (mounted) setState(() => _loading = false);
    }
  }

  Future<void> _pick(StockResult r) async {
    setState(() => _downloading = r.id);
    try {
      final hint = _q.text.trim().split(RegExp(r'\s+')).take(3).join('_');
      final item = await downloadStock(ref, widget.clipId, r, nameHint: hint);
      if (mounted) Navigator.pop(context, item);
    } catch (e) {
      if (mounted) {
        setState(() {
          _downloading = null;
          _error = e.toString().replaceFirst(RegExp(r'^ApiException( \(\d+\))?: '), '');
        });
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final size = MediaQuery.sizeOf(context);
    return Dialog(
      backgroundColor: CfColors.surface,
      insetPadding: const EdgeInsets.all(24),
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(14),
        side: const BorderSide(color: CfColors.border),
      ),
      child: SizedBox(
        width: math.min(880, size.width - 48),
        height: math.min(680, size.height - 48),
        child: Padding(
          padding: const EdgeInsets.all(16),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(children: [
                const Text('Cari stok Pexels & Pixabay',
                    style: TextStyle(color: CfColors.textPrimary, fontSize: 15, fontWeight: FontWeight.bold)),
                const Spacer(),
                IconButton(onPressed: () => Navigator.pop(context), icon: const Icon(Icons.close, size: 18)),
              ]),
              if (widget.hint != null && widget.hint!.isNotEmpty)
                Text('Visual yang dicari: ${widget.hint}',
                    style: const TextStyle(color: CfColors.textTertiary, fontSize: 11.5)),
              const SizedBox(height: 10),
              Row(children: [
                Expanded(
                  child: TextField(
                    controller: _q,
                    autofocus: widget.initialQuery.isEmpty,
                    onSubmitted: (_) => _search(),
                    style: const TextStyle(fontSize: 13, color: CfColors.textPrimary),
                    decoration: const InputDecoration(
                      isDense: true,
                      prefixIcon: Icon(Icons.search, size: 18),
                      hintText: 'Kata kunci (bahasa Inggris paling banyak hasil)',
                    ),
                  ),
                ),
                const SizedBox(width: 10),
                SegmentedButton<String>(
                  segments: const [
                    ButtonSegment(value: 'video', label: Text('Video', style: TextStyle(fontSize: 12))),
                    ButtonSegment(value: 'photo', label: Text('Foto', style: TextStyle(fontSize: 12))),
                  ],
                  selected: {_kind},
                  onSelectionChanged: (s) {
                    setState(() => _kind = s.first);
                    _search();
                  },
                ),
              ]),
              const SizedBox(height: 10),
              if (_error != null)
                Padding(
                  padding: const EdgeInsets.only(bottom: 8),
                  child: Text(_error!, style: const TextStyle(color: Colors.redAccent, fontSize: 12)),
                ),
              Expanded(
                child: _loading
                    ? const Center(child: CircularProgressIndicator(color: CfColors.brand))
                    : _results.isEmpty
                        ? const Center(
                            child: Text('Belum ada hasil.',
                                style: TextStyle(color: CfColors.textTertiary, fontSize: 12)))
                        : GridView.builder(
                            itemCount: _results.length,
                            gridDelegate: const SliverGridDelegateWithMaxCrossAxisExtent(
                              maxCrossAxisExtent: 150,
                              mainAxisSpacing: 8,
                              crossAxisSpacing: 8,
                              childAspectRatio: 0.6,
                            ),
                            itemBuilder: (_, i) => _tile(_results[i]),
                          ),
              ),
              const SizedBox(height: 6),
              const Text(
                'Video dari Pexels/Pixabay gratis dipakai komersial; mencantumkan kredit tidak wajib tapi dianjurkan.',
                style: TextStyle(color: CfColors.textTertiary, fontSize: 10.5),
              ),
            ],
          ),
        ),
      ),
    );
  }

  Widget _tile(StockResult r) {
    final busy = _downloading == r.id;
    return InkWell(
      borderRadius: CfRadius.bMd,
      onTap: _downloading == null ? () => _pick(r) : null,
      child: Container(
        clipBehavior: ui.Clip.antiAlias,
        decoration: BoxDecoration(
          color: Colors.black,
          borderRadius: CfRadius.bMd,
          border: Border.all(color: busy ? CfTrackColors.standard.overlay : CfColors.border),
        ),
        child: Stack(fit: StackFit.expand, children: [
          Image.network(r.thumb, fit: BoxFit.cover,
              errorBuilder: (_, _, _) => const Icon(Icons.broken_image_outlined, color: CfColors.textTertiary)),
          Positioned(
            left: 4,
            top: 4,
            child: Container(
              padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 1),
              color: Colors.black54,
              child: Text(
                '${r.provider}${r.kind == 'video' ? ' · ${(r.durationMs / 1000).round()}s' : ''}',
                style: const TextStyle(color: Colors.white, fontSize: 9),
              ),
            ),
          ),
          Positioned(
            left: 4,
            bottom: 4,
            right: 4,
            child: Text(
              '${r.width}×${r.height}${r.author != null ? ' · ${r.author}' : ''}',
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: const TextStyle(color: Colors.white, fontSize: 9, shadows: [Shadow(blurRadius: 3)]),
            ),
          ),
          if (busy)
            const ColoredBox(
              color: Colors.black54,
              child: Center(child: CircularProgressIndicator(strokeWidth: 2)),
            ),
        ]),
      ),
    );
  }
}
