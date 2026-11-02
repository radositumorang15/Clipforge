import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';
import '../../../core/models/pre_export_settings.dart';
import '../../../core/providers/clipforge_providers.dart';
import '../../../core/theme/cf_colors.dart';
import '../../../core/theme/cf_radius.dart';
import '../../../core/theme/cf_space.dart';
import '../../../core/widgets/cf_button.dart';

class PreExportScreen extends ConsumerStatefulWidget {
  const PreExportScreen({super.key, this.sourceId});

  final String? sourceId;

  @override
  ConsumerState<PreExportScreen> createState() => _PreExportScreenState();
}

class _PreExportScreenState extends ConsumerState<PreExportScreen> {
  final _audience = TextEditingController();
  final _prompt = TextEditingController();
  int _count = 10;
  ClipDurationPreset _duration = ClipDurationPreset.auto;
  String _niche = 'general';
  String _goal = 'viral';
  String _ratio = '9:16';
  String _background = 'blur';
  String _layout = 'auto_frame';
  String _resolution = '1080p';
  bool _saving = false;

  @override
  void dispose() {
    _audience.dispose();
    _prompt.dispose();
    super.dispose();
  }

  Future<void> _save() async {
    final sourceId = widget.sourceId ?? ref.read(activeSourceIdProvider);
    if (sourceId == null) {
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(content: Text('Pilih sumber video terlebih dahulu.')),
      );
      return;
    }
    setState(() => _saving = true);
    final ok = await updateSourceOptions(
      ref,
      sourceId,
      PreExportSettings(
        targetClipCount: _count,
        durationPreset: _duration,
        niche: _niche,
        videoGoal: _goal,
        targetAudience: _audience.text.trim(),
        customPrompt: _prompt.text.trim(),
        aspectRatio: _ratio,
        backgroundMode: _background,
        layout: _layout,
        exportResolution: _resolution,
      ).toJson(),
    );
    if (!mounted) return;
    setState(() => _saving = false);
    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(
        content: Text(
          ok ? 'Pre-Export Settings tersimpan.' : 'Gagal menyimpan pengaturan.',
        ),
        backgroundColor: ok ? CfColors.success : CfColors.error,
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(
        title: const Text('Pre-Export Settings'),
        leading: IconButton(
          icon: const Icon(LucideIcons.x),
          onPressed: () => context.pop(),
        ),
      ),
      body: SafeArea(
        child: ListView(
          padding: const EdgeInsets.all(CfSpace.s4),
          children: [
            const Text(
              'Atur target klip, durasi, format, dan preferensi AI sebelum render dimulai.',
              style: TextStyle(color: CfColors.textSecondary),
            ),
            const SizedBox(height: CfSpace.s4),
            _section(
              'Target Clip Count',
              Wrap(
                spacing: CfSpace.s2,
                runSpacing: CfSpace.s2,
                children: [1, 3, 5, 10, 15, 25, 50]
                    .map(
                      (value) => ChoiceChip(
                        label: Text('$value klip'),
                        selected: _count == value,
                        onSelected: (_) => setState(() => _count = value),
                      ),
                    )
                    .toList(),
              ),
            ),
            _section(
              'Target Clip Duration',
              Wrap(
                spacing: CfSpace.s2,
                runSpacing: CfSpace.s2,
                children: ClipDurationPreset.values
                    .map(
                      (value) => ChoiceChip(
                        label: Text(value.label),
                        selected: _duration == value,
                        onSelected: (_) => setState(() => _duration = value),
                      ),
                    )
                    .toList(),
              ),
            ),
            _section(
              'Niche / Topic',
              _dropdown(_niche, {
                'general': 'General',
                'humor': 'Humor & Comedy',
                'gaming': 'Gaming',
                'education': 'Education',
                'business': 'Business',
                'lifestyle': 'Lifestyle',
              }, (value) => setState(() => _niche = value)),
            ),
            _section(
              'Video Goal',
              _dropdown(_goal, {
                'viral': 'Viral / FYP',
                'highlights': 'Best Highlights',
                'entertainment': 'Entertainment',
                'educational': 'Educational',
              }, (value) => setState(() => _goal = value)),
            ),
            _section(
              'Output Format',
              Column(
                children: [
                  _dropdown(_ratio, {
                    '9:16': '9:16 Vertical',
                    '1:1': '1:1 Square in 9:16 frame',
                    '16:9': '16:9 Landscape',
                  }, (value) => setState(() => _ratio = value)),
                  const SizedBox(height: CfSpace.s2),
                  _dropdown(_background, {
                    'blur': 'Blur BG',
                    'white': 'White BG',
                    'black': 'Black BG',
                    'none': 'No background',
                  }, (value) => setState(() => _background = value)),
                  const SizedBox(height: CfSpace.s2),
                  _dropdown(_layout, {
                    'auto_frame': 'Auto-Frame (AI crop)',
                    'gaming': 'Gaming (facecam + game)',
                    'standard': 'Standard',
                  }, (value) => setState(() => _layout = value)),
                  const SizedBox(height: CfSpace.s2),
                  _dropdown(_resolution, {
                    '720p': '720p',
                    '1080p': '1080p',
                    '1440p': '1440p',
                  }, (value) => setState(() => _resolution = value)),
                ],
              ),
            ),
            _section(
              'Target Audience',
              TextField(
                controller: _audience,
                decoration: const InputDecoration(
                  hintText: 'Contoh: Gen Z gamers, TikTok Indonesia',
                ),
                maxLines: 2,
              ),
            ),
            _section(
              'Custom Prompt AI',
              TextField(
                controller: _prompt,
                decoration: const InputDecoration(
                  hintText:
                      'Instruksi khusus untuk pemilihan dan headline klip',
                ),
                maxLines: 4,
              ),
            ),
            const SizedBox(height: CfSpace.s3),
            CfButton.primary(
              label: 'Simpan Pre-Export Settings',
              icon: LucideIcons.save,
              isLoading: _saving,
              isFullWidth: true,
              onPressed: _saving ? null : _save,
            ),
          ],
        ),
      ),
    );
  }

  Widget _section(String title, Widget child) => Container(
    margin: const EdgeInsets.only(bottom: CfSpace.s3),
    padding: const EdgeInsets.all(CfSpace.s3),
    decoration: BoxDecoration(
      color: CfColors.surface,
      borderRadius: CfRadius.bLg,
      border: Border.all(color: CfColors.border),
    ),
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(
          title,
          style: const TextStyle(
            color: CfColors.textSecondary,
            fontWeight: FontWeight.w700,
          ),
        ),
        const SizedBox(height: CfSpace.s2),
        child,
      ],
    ),
  );

  Widget _dropdown(
    String value,
    Map<String, String> options,
    ValueChanged<String> onChanged,
  ) => DropdownButtonFormField<String>(
    initialValue: value,
    items: options.entries
        .map(
          (entry) =>
              DropdownMenuItem(value: entry.key, child: Text(entry.value)),
        )
        .toList(),
    onChanged: (value) {
      if (value != null) onChanged(value);
    },
  );
}
