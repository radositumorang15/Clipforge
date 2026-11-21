// Layar Library / Beranda ClipForge sesuai DESIGN.md §5.1 dan referensi screenshot 1.

import 'package:file_picker/file_picker.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';
import '../../../core/models/clip.dart';
import '../../../core/models/source.dart';
import '../../../core/network/api_client.dart';
import '../../../core/platform/file_saver.dart';
import '../../../core/providers/clipforge_providers.dart';
import '../../../core/responsive/adaptive_layout.dart';
import '../../../core/theme/cf_colors.dart';
import '../../../core/theme/cf_radius.dart';
import '../../../core/theme/cf_space.dart';
import '../../../core/widgets/cf_button.dart';
import '../../../core/widgets/cf_search_field.dart';
import '../../../core/widgets/folder_card.dart';
import '../../../core/widgets/project_list_tile.dart';

class LibraryScreen extends StatelessWidget {
  const LibraryScreen({super.key});

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      backgroundColor: CfColors.bg,
      body: SafeArea(
        child: AdaptiveLayout(
          compact: (ctx) => const _LibraryCompactView(),
          expanded: (ctx) => const _LibraryDesktopView(),
        ),
      ),
    );
  }
}

/// Tampilan mobile (satu kolom vertikal) persis seperti referensi screenshot 1.
class _LibraryCompactView extends StatelessWidget {
  const _LibraryCompactView();

  @override
  Widget build(BuildContext context) {
    return ListView(
      padding: const EdgeInsets.symmetric(horizontal: CfSpace.s4, vertical: CfSpace.s3),
      children: [
        // 1. Sapaan header dan avatar
        const _GreetingHeader(),
        const SizedBox(height: CfSpace.s4),

        // 2. Banner gradien dengan kolom pencarian putih
        const _HomeBanner(),
        const SizedBox(height: CfSpace.s5),

        // 3. Baris aksi cepat bulat (Camera, AI model, Retouch, Caption, AutoCut)
        const _QuickActionsRow(),
        const SizedBox(height: CfSpace.s5),

        // 4. Bagian Folders (kartu horizontal)
        const _FoldersSection(),
        const SizedBox(height: CfSpace.s5),

        // 5. Bagian Projects (daftar proyek)
        const _ProjectsSection(),
      ],
    );
  }
}

/// Tampilan desktop (dua kolom: banner & aksi di kiri, folder & proyek di kanan).
class _LibraryDesktopView extends StatelessWidget {
  const _LibraryDesktopView();

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.all(CfSpace.s6),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          // Kolom Kiri: Sapaan, Banner, Aksi Cepat
          SizedBox(
            width: 420,
            child: ListView(
              children: const [
                _GreetingHeader(),
                SizedBox(height: CfSpace.s5),
                _HomeBanner(),
                SizedBox(height: CfSpace.s6),
                _QuickActionsRow(),
              ],
            ),
          ),
          const SizedBox(width: CfSpace.s8),
          // Kolom Kanan: Folders & Projects
          Expanded(
            child: ListView(
              children: const [
                _FoldersSection(),
                SizedBox(height: CfSpace.s6),
                _ProjectsSection(),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

/// Header sapaan: Avatar, Good morning / nama pengguna, ikon notifikasi.
class _GreetingHeader extends StatelessWidget {
  const _GreetingHeader();

  @override
  Widget build(BuildContext context) {
    return Row(
      children: [
        // Avatar pengguna
        Container(
          width: 38,
          height: 38,
          decoration: BoxDecoration(
            shape: BoxShape.circle,
            color: CfColors.surfaceRaised,
            border: Border.all(color: CfColors.border),
          ),
          child: const Center(
            child: Icon(
              LucideIcons.user,
              size: 20,
              color: CfColors.brand,
            ),
          ),
        ),
        const SizedBox(width: CfSpace.s3),
        const Expanded(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(
                'Good morning,',
                style: TextStyle(
                  color: CfColors.textTertiary,
                  fontSize: 11,
                ),
              ),
              Text(
                'Creator',
                style: TextStyle(
                  color: CfColors.textPrimary,
                  fontSize: 14,
                  fontWeight: FontWeight.w600,
                ),
              ),
            ],
          ),
        ),
        // Ikon lonceng notifikasi
        IconButton(
          icon: const Icon(LucideIcons.bell, color: CfColors.textPrimary, size: 20),
          tooltip: 'Notifikasi',
          onPressed: () {},
        ),
      ],
    );
  }
}

/// Banner gradien beranda dengan teks dan search field putih (DESIGN.md §3.6).
class _HomeBanner extends StatelessWidget {
  const _HomeBanner();

  @override
  Widget build(BuildContext context) {
    return Container(
      decoration: BoxDecoration(
        borderRadius: CfRadius.bXl,
        gradient: const LinearGradient(
          begin: Alignment.topLeft,
          end: Alignment.bottomRight,
          colors: [
            Color(0xFF0F9183),
            Color(0xFFA27CF4),
            Color(0xFFF2456C),
          ],
        ),
      ),
      child: Container(
        // Lapisan gelap 35% agar kontras teks terjaga
        decoration: BoxDecoration(
          borderRadius: CfRadius.bXl,
          color: Colors.black.withValues(alpha: 0.35),
        ),
        padding: const EdgeInsets.all(CfSpace.s5),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            const Text(
              'Create your amazing\nvideo today!',
              style: TextStyle(
                color: Colors.white,
                fontSize: 22,
                fontWeight: FontWeight.bold,
                height: 1.2,
              ),
            ),
            const SizedBox(height: CfSpace.s4),
            // Kolom cari putih persis screenshot
            const CfSearchField(
              isBannerStyle: true,
              hintText: 'Search project or template...',
            ),
          ],
        ),
      ),
    );
  }
}

/// Baris aksi cepat bulat: Camera, AI model, Retouch, Caption, AutoCut.
class _QuickActionsRow extends StatelessWidget {
  const _QuickActionsRow();

  @override
  Widget build(BuildContext context) {
    return Row(
      mainAxisAlignment: MainAxisAlignment.spaceBetween,
      children: [
        CfActionButton(
          icon: LucideIcons.camera,
          label: 'Camera',
          onTap: () {},
        ),
        CfActionButton(
          icon: LucideIcons.sparkles,
          label: 'AI model',
          onTap: () => context.go('/studio'),
        ),
        CfActionButton(
          icon: LucideIcons.wand2,
          label: 'Retouch',
          onTap: () {},
        ),
        CfActionButton(
          icon: LucideIcons.subtitles,
          label: 'Caption',
          onTap: () => context.go('/editor'),
        ),
        CfActionButton(
          icon: LucideIcons.scissors,
          label: 'AutoCut',
          onTap: () => context.go('/review'),
        ),
      ],
    );
  }
}

/// Bagian folder proyek yang dihitung secara dinamis dari database PostgreSQL.
class _FoldersSection extends ConsumerWidget {
  const _FoldersSection();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final allClipsAsync = ref.watch(allClipsProvider);
    final clips = allClipsAsync.value ?? [];

    final candidateCount = clips.where((c) => c.status == ClipStatus.candidate).length;
    final approvedCount = clips.where((c) => c.status == ClipStatus.approved).length;
    final renderedCount = clips.where((c) => c.status == ClipStatus.rendered).length;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Row(
          mainAxisAlignment: MainAxisAlignment.spaceBetween,
          children: [
            const Text(
              'Folders',
              style: TextStyle(
                color: CfColors.textPrimary,
                fontSize: 16,
                fontWeight: FontWeight.w600,
              ),
            ),
            InkWell(
              onTap: () {
                ref.read(activeSourceIdProvider.notifier).setSourceId(null);
                context.go('/review');
              },
              child: const Text(
                'Lihat semua klip',
                style: TextStyle(
                  color: CfColors.brand,
                  fontSize: 12,
                  fontWeight: FontWeight.w500,
                ),
              ),
            ),
          ],
        ),
        const SizedBox(height: CfSpace.s3),
        SizedBox(
          height: 136,
          child: ListView(
            scrollDirection: Axis.horizontal,
            children: [
              FolderCard(
                name: 'Kandidat AI',
                itemCount: candidateCount,
                onTap: () {
                  ref.read(activeSourceIdProvider.notifier).setSourceId(null);
                  context.go('/review');
                },
              ),
              const SizedBox(width: CfSpace.s3),
              FolderCard(
                name: 'Disetujui',
                itemCount: approvedCount,
                onTap: () => context.go('/schedule'),
              ),
              const SizedBox(width: CfSpace.s3),
              FolderCard(
                name: 'Siap Upload',
                itemCount: renderedCount,
                onTap: () => context.go('/schedule'),
              ),
            ],
          ),
        ),
      ],
    );
  }
}

/// Bagian daftar proyek yang disinkronkan langsung dengan backend PostgreSQL.
class _ProjectsSection extends ConsumerWidget {
  const _ProjectsSection();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final sourcesAsync = ref.watch(sourcesProvider);

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Row(
          mainAxisAlignment: MainAxisAlignment.spaceBetween,
          children: [
            const Text(
              'Projects',
              style: TextStyle(
                color: CfColors.textPrimary,
                fontSize: 16,
                fontWeight: FontWeight.w600,
              ),
            ),
            Row(
              children: [
                TextButton.icon(
                  onPressed: () => _importProjectPack(context, ref),
                  icon: const Icon(LucideIcons.upload, size: 14, color: CfColors.brand),
                  label: const Text(
                    'Upload ZIP',
                    style: TextStyle(
                      color: CfColors.brand,
                      fontSize: 12,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                  style: TextButton.styleFrom(
                    padding: const EdgeInsets.symmetric(horizontal: 8),
                    minimumSize: Size.zero,
                    tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                  ),
                ),
                const SizedBox(width: 4),
                InkWell(
                  onTap: () {
                    ref.read(activeSourceIdProvider.notifier).setSourceId(null);
                    context.go('/review');
                  },
                  child: const Text(
                    'Lihat Per Proyek →',
                    style: TextStyle(
                      color: CfColors.brand,
                      fontSize: 12,
                      fontWeight: FontWeight.w500,
                    ),
                  ),
                ),
                const SizedBox(width: 8),
                IconButton(
                  icon: const Icon(LucideIcons.refreshCw, size: 16, color: CfColors.textSecondary),
                  tooltip: 'Muat ulang data',
                  onPressed: () => ref.invalidate(sourcesProvider),
                ),
              ],
            ),
          ],
        ),
        const SizedBox(height: CfSpace.s2),
        sourcesAsync.when(
          loading: () => Column(
            children: const [
              ProjectListTile(
                title: 'Menghubungkan ke database ClipForge...',
                dateText: 'Memuat...',
                fileSizeText: 'Sinkronisasi...',
              ),
            ],
          ),
          error: (err, stack) => Container(
            padding: const EdgeInsets.all(CfSpace.s4),
            decoration: BoxDecoration(
              color: CfColors.surface,
              borderRadius: CfRadius.bLg,
              border: Border.all(color: CfColors.border),
            ),
            child: Row(
              children: [
                const Icon(LucideIcons.wifiOff, size: 20, color: CfColors.warning),
                const SizedBox(width: CfSpace.s3),
                Expanded(
                  child: Text(
                    'Backend belum terhubung. Menampilkan data lokal.',
                    style: const TextStyle(color: CfColors.textSecondary, fontSize: 12),
                  ),
                ),
              ],
            ),
          ),
          data: (sources) {
            if (sources.isEmpty) {
              return Container(
                padding: const EdgeInsets.all(CfSpace.s5),
                decoration: BoxDecoration(
                  color: CfColors.surface,
                  borderRadius: CfRadius.bLg,
                  border: Border.all(color: CfColors.border),
                ),
                child: Column(
                  children: [
                    const Icon(LucideIcons.clapperboard, size: 32, color: CfColors.textTertiary),
                    const SizedBox(height: CfSpace.s3),
                    const Text(
                      'Belum Ada Proyek Video',
                      style: TextStyle(
                        color: CfColors.textPrimary,
                        fontSize: 14,
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                    const SizedBox(height: CfSpace.s1),
                    const Text(
                      'Tempel tautan YouTube/TikTok atau impor file lokal di Studio untuk membuat Shorts AI pertama.',
                      style: TextStyle(color: CfColors.textSecondary, fontSize: 12),
                      textAlign: TextAlign.center,
                    ),
                    const SizedBox(height: CfSpace.s4),
                    CfButton.primary(
                      label: 'Mulai di Studio',
                      icon: LucideIcons.plus,
                      onPressed: () => context.go('/studio'),
                    ),
                  ],
                ),
              );
            }

            return Column(
              children: sources.map((src) {
                final dateStr = '${src.createdAt.day}/${src.createdAt.month}/${src.createdAt.year} · ${src.createdAt.hour}:${src.createdAt.minute.toString().padLeft(2, '0')}';
                final durStr = src.durationSec != null
                    ? '${src.durationSec!.toStringAsFixed(0)}s · ${src.status.name.toUpperCase()}'
                    : src.status.name.toUpperCase();

                return ProjectListTile(
                  title: src.fileName,
                  dateText: dateStr,
                  fileSizeText: durStr,
                  sourceId: src.id,
                  onTap: () {
                    ref.read(activeSourceIdProvider.notifier).setSourceId(src.id);
                    context.go('/review');
                  },
                  onExportPack: () => _exportProjectPack(context, ref, src),
                  onDelete: () => _confirmDeleteProject(context, ref, src),
                );
              }).toList(),
            );
          },
        ),
      ],
    );
  }
}

Future<void> _exportProjectPack(
  BuildContext context,
  WidgetRef ref,
  Source src,
) async {
  final messenger = ScaffoldMessenger.of(context);
  messenger.showSnackBar(
    SnackBar(
      backgroundColor: CfColors.surfaceHigh,
      content: Text('Menyiapkan ZIP untuk "${src.fileName}"…'),
      duration: const Duration(seconds: 2),
    ),
  );
  try {
    final path = await exportSourcePack(ref, src);
    if (!context.mounted) return;
    messenger.hideCurrentSnackBar();
    messenger.showSnackBar(
      SnackBar(
        backgroundColor: CfColors.surfaceHigh,
        content: Text('ZIP tersimpan: $path'),
        action: canRevealSavedFiles
            ? SnackBarAction(
                label: 'Buka folder',
                textColor: CfColors.brand,
                onPressed: () => revealSavedFile(path),
              )
            : null,
      ),
    );
  } catch (e) {
    if (!context.mounted) return;
    messenger.hideCurrentSnackBar();
    messenger.showSnackBar(
      SnackBar(
        backgroundColor: Colors.red.shade800,
        content: Text(_friendlyError(e)),
      ),
    );
  }
}

Future<void> _importProjectPack(BuildContext context, WidgetRef ref) async {
  final messenger = ScaffoldMessenger.of(context);

  final zipPick = await FilePicker.pickFiles(
    type: FileType.custom,
    allowedExtensions: const ['zip'],
    dialogTitle: 'Pilih ClipForge project pack (.zip)',
  );
  if (zipPick.isEmpty) return;
  final zipPath = zipPick.first.path;
  if (zipPath == null || zipPath.isEmpty) return;

  final videoPick = await FilePicker.pickFiles(
    type: FileType.custom,
    allowedExtensions: const ['mp4', 'mov', 'mkv', 'webm', 'm4v'],
    dialogTitle: 'Pilih video sumber untuk pack ini',
  );
  if (videoPick.isEmpty) return;
  final videoPath = videoPick.first.path;
  if (videoPath == null || videoPath.isEmpty) return;

  if (!context.mounted) return;
  showDialog<void>(
    context: context,
    barrierDismissible: false,
    builder: (ctx) => const AlertDialog(
      backgroundColor: CfColors.surface,
      content: Row(
        children: [
          SizedBox(
            width: 22,
            height: 22,
            child: CircularProgressIndicator(strokeWidth: 2),
          ),
          SizedBox(width: 16),
          Expanded(
            child: Text(
              'Mengimpor ZIP + video…',
              style: TextStyle(color: CfColors.textPrimary, fontSize: 13),
            ),
          ),
        ],
      ),
    ),
  );

  try {
    final sourceId = await importProjectPack(
      ref,
      zipPath: zipPath,
      videoPath: videoPath,
    );
    if (!context.mounted) return;
    Navigator.of(context, rootNavigator: true).pop();
    ref.read(activeSourceIdProvider.notifier).setSourceId(sourceId);
    messenger.showSnackBar(
      const SnackBar(
        backgroundColor: CfColors.surfaceHigh,
        content: Text('Proyek diimpor. Membuka Review…'),
      ),
    );
    context.go('/review');
  } catch (e) {
    if (!context.mounted) return;
    Navigator.of(context, rootNavigator: true).pop();
    messenger.showSnackBar(
      SnackBar(
        backgroundColor: Colors.red.shade800,
        content: Text(_friendlyError(e)),
      ),
    );
  }
}

String _friendlyError(Object e) {
  if (e is ApiException) return e.message;
  return e.toString().replaceFirst(
    RegExp(r'^(ApiException( \(\d+\))?: )?(Validation error: )?'),
    '',
  );
}

Future<void> _confirmDeleteProject(
  BuildContext context,
  WidgetRef ref,
  Source src,
) async {
  final ok = await showDialog<bool>(
    context: context,
    builder: (ctx) => AlertDialog(
      backgroundColor: CfColors.surface,
      title: const Text(
        'Hapus proyek?',
        style: TextStyle(color: CfColors.textPrimary, fontSize: 16),
      ),
      content: Text(
        '"${src.fileName}" beserta semua klip, transkrip, dan pengaturan editnya akan '
        'dihapus dari database. Tindakan ini tidak bisa dibatalkan.\n\n'
        'File video asli dan hasil render di disk tidak ikut dihapus.',
        style: const TextStyle(color: CfColors.textSecondary, fontSize: 13),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(ctx, false),
          child: const Text('Batal'),
        ),
        FilledButton.icon(
          style: FilledButton.styleFrom(backgroundColor: Colors.red.shade700),
          onPressed: () => Navigator.pop(ctx, true),
          icon: const Icon(LucideIcons.trash2, size: 15),
          label: const Text('Hapus'),
        ),
      ],
    ),
  );
  if (ok != true || !context.mounted) return;
  final messenger = ScaffoldMessenger.of(context);
  try {
    await deleteSource(ref, src.id);
    messenger.showSnackBar(
      SnackBar(
        backgroundColor: CfColors.surfaceHigh,
        content: Text('Proyek "${src.fileName}" dihapus.'),
      ),
    );
  } catch (e) {
    messenger.showSnackBar(
      SnackBar(
        backgroundColor: Colors.red.shade800,
        content: Text(
          e.toString().replaceFirst(
            RegExp(r'^(ApiException( \(\d+\))?: )?(Validation error: )?'),
            '',
          ),
        ),
      ),
    );
  }
}
