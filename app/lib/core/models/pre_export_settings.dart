enum ClipDurationPreset {
  auto,
  short,
  standard,
  inDepth,
  long;

  String get wireName => switch (this) {
    ClipDurationPreset.auto => 'auto',
    ClipDurationPreset.short => '15_30',
    ClipDurationPreset.standard => '30_60',
    ClipDurationPreset.inDepth => '60_90',
    ClipDurationPreset.long => '90_plus',
  };

  String get label => switch (this) {
    ClipDurationPreset.auto => 'Auto (30–45s)',
    ClipDurationPreset.short => '15–30s',
    ClipDurationPreset.standard => '30–60s',
    ClipDurationPreset.inDepth => '60–90s',
    ClipDurationPreset.long => '90s+',
  };
}

class PreExportSettings {
  const PreExportSettings({
    this.targetClipCount = 10,
    this.durationPreset = ClipDurationPreset.auto,
    this.niche = 'general',
    this.videoGoal = 'viral',
    this.targetAudience = '',
    this.customPrompt = '',
    this.aspectRatio = '9:16',
    this.backgroundMode = 'blur',
    this.layout = 'auto_frame',
    this.exportResolution = '1080p',
  });

  final int targetClipCount;
  final ClipDurationPreset durationPreset;
  final String niche;
  final String videoGoal;
  final String targetAudience;
  final String customPrompt;
  final String aspectRatio;
  final String backgroundMode;
  final String layout;
  final String exportResolution;

  Map<String, dynamic> toJson() => {
    'target_clip_count': targetClipCount,
    'duration_preset': durationPreset.wireName,
    'niche': niche,
    'video_goal': videoGoal,
    'target_audience': targetAudience,
    'custom_prompt': customPrompt,
    'aspect_ratio': aspectRatio,
    'background_mode': backgroundMode,
    'layout': layout,
    'export_resolution': exportResolution,
  };

  factory PreExportSettings.fromJson(Map<String, dynamic> json) {
    final preset = json['duration_preset'] as String?;
    return PreExportSettings(
      targetClipCount: ((json['target_clip_count'] as num?)?.toInt() ?? 10)
          .clamp(1, 50),
      durationPreset: ClipDurationPreset.values.firstWhere(
        (value) => value.wireName == preset,
        orElse: () => ClipDurationPreset.auto,
      ),
      niche: json['niche'] as String? ?? 'general',
      videoGoal: json['video_goal'] as String? ?? 'viral',
      targetAudience: json['target_audience'] as String? ?? '',
      customPrompt: json['custom_prompt'] as String? ?? '',
      aspectRatio: json['aspect_ratio'] as String? ?? '9:16',
      backgroundMode: json['background_mode'] as String? ?? 'blur',
      layout: json['layout'] as String? ?? 'auto_frame',
      exportResolution: json['export_resolution'] as String? ?? '1080p',
    );
  }
}
