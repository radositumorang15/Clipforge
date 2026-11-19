/// Sumber tunggal untuk preview live dan export/bake.
///
/// Bukan dua model terpisah: `motion_spec` (MotionPlan / beats / kamera / layer)
/// dan `edit_spec` (reframe/angle, captions, transcript overrides, media/grid,
/// text_layout, efek) selalu dikirim berpasangan ke `prepare_motion_render`.
/// Preview Flutter membaca pasangan yang sama dari [_currentClip].
///
/// Aturan sinkron:
/// 1. Setiap edit UI menulis ke field yang export juga baca (lihat tabel).
/// 2. Edit manual mengunci beat aktif (`locked: true`) agar Gemini tidak menimpa.
/// 3. Jangan menyimpan salinan paralel di state Riverpod untuk overlay per-frame.
class EditorSceneSource {
  const EditorSceneSource({
    required this.motionSpec,
    required this.editSpec,
  });

  final Map<String, dynamic>? motionSpec;
  final Map<String, dynamic>? editSpec;

  /// Payload PUT /clips/{id} — satu round-trip untuk kedua dokumen.
  Map<String, dynamic> toPersistPayload({String? hookHeadline}) => {
        'hook_headline': ?hookHeadline,
        'edit_spec': editSpec ?? const <String, dynamic>{},
        'motion_spec': ?motionSpec,
      };

  /// Field edit_spec yang dibaca export (pipeline + FFmpeg/ASS).
  static const exportEditKeys = <String>{
    'reframe', // angle / crop windows
    'captions', // transcript overrides + karaoke style
    'show_captions',
    'caption_style',
    'text_layout', // posisi teks motion
    'timeline_segments', // media/grid/behind + SFX
    'media_enabled',
    'aspect_ratio',
    'crop_mode',
    'resolution',
    'show_headline',
    'hook_template',
    'font',
    'watermark',
    'watermark_text',
    'timer_bar',
    'volume',
    'noise_reduction',
    'loudness_norm',
  };
}
