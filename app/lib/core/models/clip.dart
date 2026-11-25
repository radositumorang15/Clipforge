// Model data Clip — merepresentasikan potongan klip kandidat dari video sumber.
// Lihat PRD untuk deskripsi lengkap entitas Clip.

/// Status alur kerja klip.
enum ClipStatus {
  candidate,
  approved,
  rejected,
  rendering,
  rendered,
  uploading,
  uploaded,
  failed;

  /// Membuat enum dari string JSON.
  static ClipStatus fromJson(String value) => switch (value) {
    'candidate' => ClipStatus.candidate,
    'approved' => ClipStatus.approved,
    'rejected' => ClipStatus.rejected,
    'rendering' => ClipStatus.rendering,
    'rendered' => ClipStatus.rendered,
    'uploading' => ClipStatus.uploading,
    'uploaded' => ClipStatus.uploaded,
    'failed' => ClipStatus.failed,
    _ => ClipStatus.candidate,
  };

  /// Konversi ke string untuk JSON.
  String toJson() => name;
}

/// Potongan klip kandidat yang dihasilkan dari analisis AI.
class Clip {
  const Clip({
    required this.id,
    required this.sourceId,
    required this.startMs,
    required this.endMs,
    required this.durationMs,
    this.compositeScore,
    this.hookScore,
    this.punchlineScore,
    this.climaxScore,
    this.standaloneScore,
    this.audioEventScore,
    this.visualScore,
    this.hookHeadline,
    this.reason,
    this.title,
    this.description,
    this.hashtags,
    required this.status,
    this.cropMode,
    this.editSpec,
    this.motionSpec,
    this.motionSchemaVersion,
    this.editRev = 0,
    this.motionRev = 0,
    this.renderPath,
    this.clipCutUrl,
    required this.createdAt,
  });

  /// Identifier unik (UUID).
  final String id;

  /// ID video sumber yang menghasilkan klip ini.
  final String sourceId;

  /// Titik awal klip dalam milidetik.
  final int startMs;

  /// Titik akhir klip dalam milidetik.
  final int endMs;

  /// Durasi klip dalam milidetik.
  final int durationMs;

  /// Skor komposit (0.0–1.0).
  final double? compositeScore;

  /// Skor hook (0.0–1.0).
  final double? hookScore;

  /// Skor punchline (0.0–1.0).
  final double? punchlineScore;

  /// Skor climax (0.0–1.0).
  final double? climaxScore;

  /// Skor standalone (0.0–1.0).
  final double? standaloneScore;

  /// Skor audio event / tawa-sorak (0.0–1.0).
  final double? audioEventScore;

  /// Skor visual (0.0–1.0).
  final double? visualScore;

  /// Judul hook pendek yang dihasilkan AI.
  final String? hookHeadline;

  /// Alasan satu kalimat mengapa klip ini terpilih.
  final String? reason;

  /// Judul klip (bisa diedit pengguna).
  final String? title;

  /// Deskripsi klip (bisa diedit pengguna).
  final String? description;

  /// Daftar hashtag (bisa diedit pengguna).
  final List<String>? hashtags;

  /// Status alur kerja klip.
  final ClipStatus status;

  /// Mode crop (misalnya "center", "speaker-track", dll.).
  final String? cropMode;

  /// Spesifikasi edit klip (format, audio, captions, effects, overlay) - PRD Bagian 16 & 17.
  final Map<String, dynamic>? editSpec;

  /// Spesifikasi motion AI (SemanticMotionPlan v2) - PRD v3.0 Bagian 8 & 11.
  final Map<String, dynamic>? motionSpec;

  /// Versi skema motion (misal 'motion_plan/2').
  final String? motionSchemaVersion;

  /// Rev `edit_spec` dari server (optimistic concurrency).
  final int editRev;

  /// Rev `motion_spec` dari server (optimistic concurrency).
  final int motionRev;

  /// Path absolut potongan MP4 di disk (dari pack import / render).
  final String? renderPath;

  /// URL relatif potongan klip, mis. `/workspace/clip_cuts/{id}.mp4`.
  final String? clipCutUrl;

  /// Waktu pembuatan record.
  final DateTime createdAt;

  /// True jika ada file potongan klip siap diputar (tanpa menunggu proxy sumber).
  bool get hasClipCut =>
      (clipCutUrl != null && clipCutUrl!.isNotEmpty) ||
      (renderPath != null && renderPath!.isNotEmpty);

  /// Membuat [Clip] dari Map JSON.
  factory Clip.fromJson(Map<String, dynamic> json) {
    final startS = (json['start_s'] as num?)?.toDouble();
    final endS = (json['end_s'] as num?)?.toDouble();

    final startMs =
        json['start_ms'] as int? ??
        (startS != null ? (startS * 1000).toInt() : 0);
    final endMs =
        json['end_ms'] as int? ?? (endS != null ? (endS * 1000).toInt() : 0);
    final durationMs = json['duration_ms'] as int? ?? (endMs - startMs);

    final scoreVal = (json['score'] ?? json['composite_score'] as num?)
        ?.toDouble();

    Map<String, dynamic>? features;
    if (json['features'] is Map<String, dynamic>) {
      features = json['features'] as Map<String, dynamic>;
    }
    final signals = features?['signals'] is Map<String, dynamic>
        ? features!['signals'] as Map<String, dynamic>
        : features;
    final extra = features?['extra'] is Map<String, dynamic>
        ? features!['extra'] as Map<String, dynamic>
        : null;

    return Clip(
      id: (json['id'] ?? '') as String,
      sourceId: (json['source_id'] ?? '') as String,
      startMs: startMs,
      endMs: endMs,
      durationMs: durationMs > 0 ? durationMs : 30000,
      compositeScore: scoreVal,
      hookScore: (signals?['text_hook'] ?? json['hook_score'] as num?)
          ?.toDouble(),
      punchlineScore:
          (signals?['punchline'] ?? json['punchline_score'] as num?)
              ?.toDouble(),
      climaxScore:
          (signals?['energy_spike'] ??
                  signals?['climax'] ??
                  json['climax_score'] as num?)
              ?.toDouble(),
      standaloneScore:
          (signals?['speech_density'] ??
                  signals?['standalone'] ??
                  json['standalone_score'] as num?)
              ?.toDouble(),
      audioEventScore:
          (signals?['audio_event'] ?? json['audio_event_score'] as num?)
              ?.toDouble(),
      visualScore: (signals?['visual_epic'] ??
              signals?['scene_motion'] ??
              json['visual_score'] as num?)
          ?.toDouble(),
      hookHeadline:
          (json['hook_headline'] ??
                  features?['hook_headline'] ??
                  extra?['hook_headline'] ??
                  json['title'])
              as String? ??
          'Kandidat Klip Potensial',
      reason: json['reason'] as String?,
      title: json['title'] as String?,
      description: json['description'] as String?,
      hashtags: () {
        final raw = json['hashtags'];
        if (raw is List) {
          return raw.map((e) => e.toString()).toList();
        }
        if (raw is String && raw.startsWith('{') && raw.endsWith('}')) {
          return raw
              .substring(1, raw.length - 1)
              .split(',')
              .map((e) => e.trim().replaceAll('"', ''))
              .where((e) => e.isNotEmpty)
              .toList();
        }
        return null;
      }(),
      status: ClipStatus.fromJson(
        (json['state'] ?? json['status'] ?? 'candidate').toString(),
      ),
      cropMode: json['crop_mode'] as String?,
      editSpec: json['edit_spec'] is Map
          ? (json['edit_spec'] as Map).cast<String, dynamic>()
          : null,
      motionSpec: json['motion_spec'] is Map
          ? (json['motion_spec'] as Map).cast<String, dynamic>()
          : null,
      motionSchemaVersion: json['motion_schema_version'] as String?,
      editRev: (json['edit_rev'] as num?)?.toInt() ?? 0,
      motionRev: (json['motion_rev'] as num?)?.toInt() ?? 0,
      renderPath: json['render_path'] as String?,
      clipCutUrl: json['clip_cut_url'] as String? ??
          (json['render_path'] != null
              ? '/workspace/clip_cuts/${json['id']}.mp4'
              : null),
      createdAt: json['created_at'] != null
          ? DateTime.tryParse(json['created_at'].toString()) ?? DateTime.now()
          : DateTime.now(),
    );
  }

  /// Konversi ke Map JSON.
  Map<String, dynamic> toJson() {
    return {
      'id': id,
      'source_id': sourceId,
      'start_ms': startMs,
      'end_ms': endMs,
      'duration_ms': durationMs,
      if (compositeScore != null) 'composite_score': compositeScore,
      if (hookScore != null) 'hook_score': hookScore,
      if (punchlineScore != null) 'punchline_score': punchlineScore,
      if (climaxScore != null) 'climax_score': climaxScore,
      if (standaloneScore != null) 'standalone_score': standaloneScore,
      if (audioEventScore != null) 'audio_event_score': audioEventScore,
      if (visualScore != null) 'visual_score': visualScore,
      if (hookHeadline != null) 'hook_headline': hookHeadline,
      if (reason != null) 'reason': reason,
      if (title != null) 'title': title,
      if (description != null) 'description': description,
      if (hashtags != null) 'hashtags': hashtags,
      'status': status.toJson(),
      if (cropMode != null) 'crop_mode': cropMode,
      if (editSpec != null) 'edit_spec': editSpec,
      if (motionSpec != null) 'motion_spec': motionSpec,
      if (motionSchemaVersion != null) 'motion_schema_version': motionSchemaVersion,
      'edit_rev': editRev,
      'motion_rev': motionRev,
      if (renderPath != null) 'render_path': renderPath,
      if (clipCutUrl != null) 'clip_cut_url': clipCutUrl,
      'created_at': createdAt.toIso8601String(),
    };
  }

  /// Membuat salinan dengan field yang diperbarui.
  /// Sentinel agar [copyWith] bisa mengosongkan field nullable (`null` ≠ "tidak diubah").
  static const Object _unset = Object();

  Clip copyWith({
    String? id,
    String? sourceId,
    int? startMs,
    int? endMs,
    int? durationMs,
    double? compositeScore,
    double? hookScore,
    double? punchlineScore,
    double? climaxScore,
    double? standaloneScore,
    double? audioEventScore,
    double? visualScore,
    String? hookHeadline,
    String? reason,
    String? title,
    String? description,
    List<String>? hashtags,
    ClipStatus? status,
    String? cropMode,
    Object? editSpec = _unset,
    Object? motionSpec = _unset,
    Object? motionSchemaVersion = _unset,
    int? editRev,
    int? motionRev,
    Object? renderPath = _unset,
    Object? clipCutUrl = _unset,
    DateTime? createdAt,
  }) {
    return Clip(
      id: id ?? this.id,
      sourceId: sourceId ?? this.sourceId,
      startMs: startMs ?? this.startMs,
      endMs: endMs ?? this.endMs,
      durationMs: durationMs ?? this.durationMs,
      compositeScore: compositeScore ?? this.compositeScore,
      hookScore: hookScore ?? this.hookScore,
      punchlineScore: punchlineScore ?? this.punchlineScore,
      climaxScore: climaxScore ?? this.climaxScore,
      standaloneScore: standaloneScore ?? this.standaloneScore,
      audioEventScore: audioEventScore ?? this.audioEventScore,
      visualScore: visualScore ?? this.visualScore,
      hookHeadline: hookHeadline ?? this.hookHeadline,
      reason: reason ?? this.reason,
      title: title ?? this.title,
      description: description ?? this.description,
      hashtags: hashtags ?? this.hashtags,
      status: status ?? this.status,
      cropMode: cropMode ?? this.cropMode,
      editSpec: identical(editSpec, _unset)
          ? this.editSpec
          : editSpec as Map<String, dynamic>?,
      motionSpec: identical(motionSpec, _unset)
          ? this.motionSpec
          : motionSpec as Map<String, dynamic>?,
      motionSchemaVersion: identical(motionSchemaVersion, _unset)
          ? this.motionSchemaVersion
          : motionSchemaVersion as String?,
      editRev: editRev ?? this.editRev,
      motionRev: motionRev ?? this.motionRev,
      renderPath: identical(renderPath, _unset)
          ? this.renderPath
          : renderPath as String?,
      clipCutUrl: identical(clipCutUrl, _unset)
          ? this.clipCutUrl
          : clipCutUrl as String?,
      createdAt: createdAt ?? this.createdAt,
    );
  }

  /// Klip tanpa motion plan / edit_spec (media, efek, angle, caption override).
  Clip clearedToOriginal() => copyWith(
        editSpec: const <String, dynamic>{},
        motionSpec: const <String, dynamic>{},
        motionSchemaVersion: 'motion_plan/1',
      );

  /// Klip punya motion plan sungguhan (bukan `motion_spec` kosong `{}`).
  bool get hasMotionPlan => motionBeatCount > 0;

  int get motionBeatCount => (motionSpec?['beats'] as List?)?.length ?? 0;

  /// Nama template motion, mis. "Podcast Sorotan".
  String? get motionStyleName {
    final style = motionSpec?['clip_style'];
    final name = style is Map ? style['name'] as String? : null;
    return name ?? motionSpec?['style_pack_id'] as String?;
  }

  /// ID gaya motion, mis. `ae_finance_monitor`.
  String? get motionStyleId {
    final style = motionSpec?['clip_style'];
    return style is Map ? style['id'] as String? : null;
  }

  /// Template AE: slot media dikosongkan; user isi aset sendiri.
  bool get usesAssetSlots {
    final style = motionSpec?['clip_style'];
    if (style is! Map) return false;
    final g = style['graphics'];
    return g is Map && g['asset_slots'] == true;
  }

  /// Slot media kosong (belum ada file) dari edit_spec.
  List<Map<String, dynamic>> get emptyAssetSlots {
    final tl = editSpec?['timeline_segments'];
    if (tl is! Map) return const [];
    final media = tl['media'];
    if (media is! List) return const [];
    return media
        .whereType<Map>()
        .map((m) => Map<String, dynamic>.from(m))
        .where((m) => (m['file'] as String? ?? '').isEmpty)
        .toList();
  }

  /// Jumlah momen split-screen di motion plan.
  int get splitCount => (motionSpec?['split_moments'] as List?)?.length ?? 0;

  /// Jumlah segmen di track Media (B-roll, foto, stiker).
  int get mediaCount {
    final tl = editSpec?['timeline_segments'];
    return tl is Map ? (tl['media'] as List?)?.length ?? 0 : 0;
  }

  /// Format durasi yang mudah dibaca, misalnya "00:14".
  String get durationLabel {
    final totalSeconds = durationMs ~/ 1000;
    final minutes = totalSeconds ~/ 60;
    final seconds = totalSeconds % 60;
    return '${minutes.toString().padLeft(2, '0')}:${seconds.toString().padLeft(2, '0')}';
  }

  /// Format rentang waktu, misalnya "00:14 – 01:08" atau "2:36:17 – 2:37:03".
  String get timeRangeLabel {
    final withHours = endMs >= 3600000;
    String formatMs(int ms) {
      final totalSec = ms ~/ 1000;
      final h = totalSec ~/ 3600;
      final m = withHours ? (totalSec % 3600) ~/ 60 : totalSec ~/ 60;
      final s = totalSec % 60;
      final mmss =
          '${m.toString().padLeft(2, '0')}:${s.toString().padLeft(2, '0')}';
      return withHours ? '$h:$mmss' : mmss;
    }

    return '${formatMs(startMs)} – ${formatMs(endMs)}';
  }

  @override
  bool operator ==(Object other) =>
      identical(this, other) || (other is Clip && other.id == id);

  @override
  int get hashCode => id.hashCode;

  @override
  String toString() => 'Clip($id, ${status.name}, $durationLabel)';
}
