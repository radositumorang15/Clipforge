import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../../core/network/api_client.dart';
import '../../../core/network/websocket_client.dart';
import '../models/thumbnail_models.dart';

enum ThumbnailJobPhase {
  idle,
  loading,
  generating,
  generated,
  partial,
  failed,
  cancelled,
}

@immutable
class ThumbnailStudioState {
  const ThumbnailStudioState({
    this.projectId,
    this.jobId,
    this.phase = ThumbnailJobPhase.idle,
    this.stageLabel = '',
    this.completedUnits = 0,
    this.totalUnits = 0,
    this.candidates = const [],
    this.variants = const [],
    this.templates = const [],
    this.hookSuggestions = const [],
    this.warnings = const [],
    this.activeDocument,
    this.draftDocument,
    this.selectedLayerId,
    this.isDirty = false,
    this.isSaving = false,
    this.isExporting = false,
    this.lastSavedRevision = 0,
    this.undoStack = const [],
    this.redoStack = const [],
    this.brandKit = const BrandKit(),
    this.activeExportUrl,
    this.lastExport,
    this.errorMessage,
    this.selectedCategory = 'all',
    this.aspectRatio = '9:16',
  });

  final String? projectId;
  final String? jobId;
  final ThumbnailJobPhase phase;
  final String stageLabel;
  final int completedUnits;
  final int totalUnits;
  final List<CandidateFrame> candidates;
  final List<ThumbnailVariant> variants;
  final List<ThumbnailTemplate> templates;
  final List<HookSuggestionItem> hookSuggestions;
  final List<String> warnings;
  final ThumbnailDocument? activeDocument;
  final ThumbnailDocument? draftDocument;
  final String? selectedLayerId;
  final bool isDirty;
  final bool isSaving;
  final bool isExporting;
  final int lastSavedRevision;
  final List<ThumbnailDocument> undoStack;
  final List<ThumbnailDocument> redoStack;
  final BrandKit brandKit;
  final String? activeExportUrl;
  final ExportMetadata? lastExport;
  final String? errorMessage;
  final String selectedCategory;
  final String aspectRatio;

  bool get isBusy =>
      phase == ThumbnailJobPhase.loading || phase == ThumbnailJobPhase.generating;
  bool get canUndo => undoStack.isNotEmpty;
  bool get canRedo => redoStack.isNotEmpty;

  ThumbnailLayer? get selectedLayer {
    final doc = draftDocument;
    if (doc == null || selectedLayerId == null) return null;
    for (final l in doc.layers) {
      if (l.id == selectedLayerId) return l;
    }
    return null;
  }

  ThumbnailStudioState copyWith({
    String? projectId,
    String? jobId,
    ThumbnailJobPhase? phase,
    String? stageLabel,
    int? completedUnits,
    int? totalUnits,
    List<CandidateFrame>? candidates,
    List<ThumbnailVariant>? variants,
    List<ThumbnailTemplate>? templates,
    List<HookSuggestionItem>? hookSuggestions,
    List<String>? warnings,
    ThumbnailDocument? activeDocument,
    ThumbnailDocument? draftDocument,
    String? selectedLayerId,
    bool clearSelectedLayer = false,
    bool? isDirty,
    bool? isSaving,
    bool? isExporting,
    int? lastSavedRevision,
    List<ThumbnailDocument>? undoStack,
    List<ThumbnailDocument>? redoStack,
    BrandKit? brandKit,
    String? activeExportUrl,
    ExportMetadata? lastExport,
    String? errorMessage,
    bool clearError = false,
    String? selectedCategory,
    String? aspectRatio,
  }) =>
      ThumbnailStudioState(
        projectId: projectId ?? this.projectId,
        jobId: jobId ?? this.jobId,
        phase: phase ?? this.phase,
        stageLabel: stageLabel ?? this.stageLabel,
        completedUnits: completedUnits ?? this.completedUnits,
        totalUnits: totalUnits ?? this.totalUnits,
        candidates: candidates ?? this.candidates,
        variants: variants ?? this.variants,
        templates: templates ?? this.templates,
        hookSuggestions: hookSuggestions ?? this.hookSuggestions,
        warnings: warnings ?? this.warnings,
        activeDocument: activeDocument ?? this.activeDocument,
        draftDocument: draftDocument ?? this.draftDocument,
        selectedLayerId:
            clearSelectedLayer ? null : (selectedLayerId ?? this.selectedLayerId),
        isDirty: isDirty ?? this.isDirty,
        isSaving: isSaving ?? this.isSaving,
        isExporting: isExporting ?? this.isExporting,
        lastSavedRevision: lastSavedRevision ?? this.lastSavedRevision,
        undoStack: undoStack ?? this.undoStack,
        redoStack: redoStack ?? this.redoStack,
        brandKit: brandKit ?? this.brandKit,
        activeExportUrl: activeExportUrl ?? this.activeExportUrl,
        lastExport: lastExport ?? this.lastExport,
        errorMessage: clearError ? null : (errorMessage ?? this.errorMessage),
        selectedCategory: selectedCategory ?? this.selectedCategory,
        aspectRatio: aspectRatio ?? this.aspectRatio,
      );
}

final thumbnailStudioProvider =
    NotifierProvider<ThumbnailStudioController, ThumbnailStudioState>(
  ThumbnailStudioController.new,
);

class ThumbnailStudioController extends Notifier<ThumbnailStudioState> {
  StreamSubscription<WsEvent>? _wsSub;
  Timer? _pollTimer;
  Timer? _autosaveTimer;
  int _lastEventSeq = 0;
  int _requestCounter = 0;
  int _localEditEpoch = 0;

  @override
  ThumbnailStudioState build() {
    ref.onDispose(() {
      _wsSub?.cancel();
      _pollTimer?.cancel();
      _autosaveTimer?.cancel();
    });
    return const ThumbnailStudioState();
  }

  ApiClient get _api => ref.read(apiClientProvider);

  String resolveMediaUrl(String relativeOrAbs) {
    if (relativeOrAbs.startsWith('http://') ||
        relativeOrAbs.startsWith('https://')) {
      return relativeOrAbs;
    }
    final base = _api.baseUrl.replaceFirst(RegExp(r'/api/v1/?$'), '');
    if (relativeOrAbs.startsWith('/')) {
      return '$base$relativeOrAbs';
    }
    return '$base/$relativeOrAbs';
  }

  Future<void> loadProjectState(String projectId) async {
    try {
      final res = await _api.get<Map<String, dynamic>>(
        '/projects/$projectId/thumbnail',
      );
      final data = res.data ?? const {};
      final manifest = data['manifest'] as Map<String, dynamic>?;
      final activeJson = data['active_document'] as Map<String, dynamic>?;
      final activeDoc =
          activeJson != null ? ThumbnailDocument.fromJson(activeJson) : null;
      final kitJson = manifest?['brand_kit'] as Map<String, dynamic>?;
      state = state.copyWith(
        projectId: projectId,
        activeDocument: activeDoc,
        activeExportUrl: manifest?['active_export_url'] as String?,
        brandKit: kitJson != null ? BrandKit.fromJson(kitJson) : state.brandKit,
      );
    } catch (_) {
      // Non-fatal if project has no saved thumbnail yet.
      state = state.copyWith(projectId: projectId);
    }
  }

  Future<void> loadTemplates({String? projectId, String? category}) async {
    try {
      final res = await _api.get<Map<String, dynamic>>(
        '/thumbnail/templates',
        queryParameters: {
          'project_id': ?projectId,
          if (category != null && category != 'all') 'category': category,
        },
      );
      final list = (res.data?['templates'] as List<dynamic>? ?? [])
          .whereType<Map<String, dynamic>>()
          .map(ThumbnailTemplate.fromJson)
          .toList();
      state = state.copyWith(templates: list);
    } catch (_) {}
  }

  void setCategoryFilter(String category) {
    state = state.copyWith(selectedCategory: category);
  }

  void setAspectRatio(String ratio) {
    state = state.copyWith(aspectRatio: ratio);
  }

  Future<void> startGeneration({
    required String projectId,
    required String sourceId,
    String? clipId,
    int? startMs,
    int? endMs,
    String? aspectRatio,
    int candidateCount = 8,
    List<String> categories = const [],
    String frameStrategy = 'ai_ranked',
    int? manualTimestampMs,
    String? customHookText,
    String? seriesBadge,
    String hookLanguage = 'id',
  }) async {
    if (state.isBusy) return;

    final reqSeq = ++_requestCounter;
    _lastEventSeq = 0;
    _wsSub?.cancel();
    _pollTimer?.cancel();

    final effectiveRatio = aspectRatio ?? state.aspectRatio;
    state = state.copyWith(
      projectId: projectId,
      aspectRatio: effectiveRatio,
      phase: ThumbnailJobPhase.loading,
      stageLabel: 'Mengirim permintaan generate thumbnail...',
      completedUnits: 0,
      totalUnits: candidateCount,
      clearError: true,
      warnings: const [],
    );

    try {
      final res = await _api.post<Map<String, dynamic>>(
        '/thumbnail/jobs',
        data: {
          'project_id': projectId,
          'source_id': sourceId,
          'clip_id': ?clipId,
          if (startMs != null && endMs != null && endMs > startMs)
            'clip_range': {'start_ms': startMs, 'end_ms': endMs},
          'aspect_ratio': aspectRatio ?? state.aspectRatio,
          'candidate_count': candidateCount,
          'template_categories': categories,
          'frame_strategy': frameStrategy,
          'manual_timestamp_ms': ?manualTimestampMs,
          if (customHookText != null && customHookText.trim().isNotEmpty)
            'custom_hook_text': customHookText.trim(),
          if (seriesBadge != null && seriesBadge.trim().isNotEmpty)
            'series_badge': seriesBadge.trim(),
          'hook_language': hookLanguage,
          'request_id': 'req_$reqSeq',
        },
      );

      if (reqSeq != _requestCounter) return;
      final jobId = res.data?['job_id'] as String?;
      if (jobId == null || jobId.isEmpty) {
        throw Exception('Job ID kosong dari server');
      }

      state = state.copyWith(
        jobId: jobId,
        phase: ThumbnailJobPhase.generating,
        stageLabel: 'Menyiapkan frame kandidat...',
      );

      _subscribeJobEvents(jobId, reqSeq);
      _startPollingFallback(jobId, reqSeq);
    } catch (e) {
      if (reqSeq != _requestCounter) return;
      state = state.copyWith(
        phase: ThumbnailJobPhase.failed,
        errorMessage: 'Gagal memulai generate thumbnail: $e',
      );
    }
  }

  void _subscribeJobEvents(String jobId, int reqSeq) {
    final ws = ref.read(wsClientProvider);
    ws.connect();
    _wsSub = ws.events.listen((ev) {
      if (reqSeq != _requestCounter || state.jobId != jobId) return;
      if (ev.type != 'progress') return;
      final payload = ev.payload;
      if (payload['key'] != jobId) return;
      final seq = ev.eventSequence ?? 0;
      if (seq > 0 && seq <= _lastEventSeq) return;
      if (seq > 0) _lastEventSeq = seq;

      final data = payload['data'] as Map<String, dynamic>? ?? const {};
      final stage = data['stage'] as String? ?? '';
      final msg = data['message'] as String? ?? state.stageLabel;
      final done = data['done'] as bool? ?? false;
      final comp = (data['completed_units'] as num?)?.toInt() ?? state.completedUnits;
      final total = (data['total_units'] as num?)?.toInt() ?? state.totalUnits;

      state = state.copyWith(
        stageLabel: msg,
        completedUnits: comp,
        totalUnits: total,
      );

      if (done) {
        _pollTimer?.cancel();
        _wsSub?.cancel();
        if (stage == 'cancelled') {
          state = state.copyWith(phase: ThumbnailJobPhase.cancelled);
        } else {
          _fetchJobResults(jobId, reqSeq);
        }
      }
    });
  }

  void _startPollingFallback(String jobId, int reqSeq) {
    _pollTimer = Timer.periodic(const Duration(milliseconds: 900), (_) async {
      if (reqSeq != _requestCounter || state.jobId != jobId) {
        _pollTimer?.cancel();
        return;
      }
      try {
        final res = await _api.get<Map<String, dynamic>>('/thumbnail/jobs/$jobId');
        final data = res.data ?? const {};
        final seq = (data['event_sequence'] as num?)?.toInt() ?? 0;
        if (seq > _lastEventSeq) {
          _lastEventSeq = seq;
          state = state.copyWith(
            stageLabel: data['message'] as String? ?? state.stageLabel,
            completedUnits: (data['completed_units'] as num?)?.toInt() ?? 0,
            totalUnits: (data['total_units'] as num?)?.toInt() ?? state.totalUnits,
          );
        }
        final stage = data['stage'] as String? ?? '';
        if (stage == 'completed' ||
            stage == 'partial' ||
            stage == 'failed' ||
            stage == 'cancelled') {
          _pollTimer?.cancel();
          _wsSub?.cancel();
          if (stage == 'cancelled') {
            state = state.copyWith(phase: ThumbnailJobPhase.cancelled);
          } else if (stage == 'failed') {
            final err = data['error'] as Map<String, dynamic>?;
            state = state.copyWith(
              phase: ThumbnailJobPhase.failed,
              errorMessage: err?['message'] as String? ??
                  data['message'] as String? ??
                  'Generate thumbnail gagal',
            );
          } else {
            await _fetchJobResults(jobId, reqSeq);
          }
        }
      } catch (_) {}
    });
  }

  Future<void> _fetchJobResults(String jobId, int reqSeq) async {
    try {
      final res = await _api.get<Map<String, dynamic>>(
        '/thumbnail/jobs/$jobId/results',
      );
      if (reqSeq != _requestCounter || state.jobId != jobId) return;
      final data = res.data ?? const {};
      final candidates = (data['candidates'] as List<dynamic>? ?? [])
          .whereType<Map<String, dynamic>>()
          .map(CandidateFrame.fromJson)
          .toList();
      final variants = (data['variants'] as List<dynamic>? ?? [])
          .whereType<Map<String, dynamic>>()
          .map(ThumbnailVariant.fromJson)
          .toList();
      final hooks = (data['hook_suggestions'] as List<dynamic>? ?? [])
          .whereType<Map<String, dynamic>>()
          .map(HookSuggestionItem.fromJson)
          .toList();
      final warnings = (data['warnings'] as List<dynamic>? ?? [])
          .map((e) => e.toString())
          .toList();
      final stage = data['stage'] as String? ?? 'completed';

      state = state.copyWith(
        phase: stage == 'partial'
            ? ThumbnailJobPhase.partial
            : (variants.isEmpty
                ? ThumbnailJobPhase.failed
                : ThumbnailJobPhase.generated),
        candidates: candidates,
        variants: variants,
        hookSuggestions: hooks,
        warnings: warnings,
        errorMessage: variants.isEmpty
            ? (warnings.isNotEmpty
                ? warnings.first
                : 'Tidak ada variasi thumbnail yang berhasil dirender.')
            : null,
      );
    } catch (e) {
      if (reqSeq != _requestCounter) return;
      state = state.copyWith(
        phase: ThumbnailJobPhase.failed,
        errorMessage: 'Gagal mengambil hasil thumbnail: $e',
      );
    }
  }

  Future<void> cancelGeneration() async {
    final jobId = state.jobId;
    if (jobId == null) return;
    _requestCounter++;
    _wsSub?.cancel();
    _pollTimer?.cancel();
    try {
      await _api.post<Map<String, dynamic>>('/thumbnail/jobs/$jobId/cancel');
    } catch (_) {}
    state = state.copyWith(
      phase: ThumbnailJobPhase.cancelled,
      stageLabel: 'Dibatalkan oleh pengguna',
    );
  }

  Future<CandidateFrame?> extractManualFrame({
    required String projectId,
    required String sourceId,
    required int timestampMs,
  }) async {
    try {
      final res = await _api.post<Map<String, dynamic>>(
        '/thumbnail/frames/manual',
        data: {
          'project_id': projectId,
          'source_id': sourceId,
          'timestamp_ms': timestampMs,
        },
      );
      if (res.data == null) return null;
      final frame = CandidateFrame.fromJson(res.data!);
      state = state.copyWith(candidates: [frame, ...state.candidates]);
      return frame;
    } catch (e) {
      state = state.copyWith(errorMessage: 'Gagal ekstrak frame manual: $e');
      return null;
    }
  }

  Future<void> fetchHookSuggestions({
    String? title,
    String? transcript,
    String? category,
    String language = 'id',
  }) async {
    try {
      final res = await _api.post<Map<String, dynamic>>(
        '/thumbnail/hooks',
        data: {
          'title': ?title,
          'transcript': ?transcript,
          'category': ?category,
          'language': language,
        },
      );
      final hooks = (res.data?['hooks'] as List<dynamic>? ?? [])
          .whereType<Map<String, dynamic>>()
          .map(HookSuggestionItem.fromJson)
          .toList();
      state = state.copyWith(hookSuggestions: hooks);
    } catch (_) {}
  }

  // ── Editor Draft / Undo-Redo / Debounced Autosave ───────────────────────────

  void openDocumentForEditing(ThumbnailDocument doc) {
    final firstEditable = doc.layers
        .where((l) => l.type.isTextLike || l.type == ThumbnailLayerType.facecamCrop)
        .firstOrNull;
    state = state.copyWith(
      draftDocument: doc,
      selectedLayerId: firstEditable?.id ?? doc.layers.firstOrNull?.id,
      isDirty: false,
      lastSavedRevision: doc.revision,
      undoStack: const [],
      redoStack: const [],
      clearError: true,
    );
  }

  void selectLayer(String? layerId) {
    state = state.copyWith(
      selectedLayerId: layerId,
      clearSelectedLayer: layerId == null,
    );
  }

  /// Immediate local canvas update during pointer drag/resize (no API call, no undo spam).
  void updateLayerLive(ThumbnailLayer updated) {
    final doc = state.draftDocument;
    if (doc == null) return;
    final layers = doc.layers.map((l) => l.id == updated.id ? updated : l).toList();
    _localEditEpoch++;
    state = state.copyWith(
      draftDocument: doc.copyWith(layers: layers, userEdited: true),
      isDirty: true,
    );
  }

  /// Commit one logical undo command at gesture completion / property change, and schedule autosave.
  void commitDocumentChange(ThumbnailDocument beforeDoc, ThumbnailDocument afterDoc) {
    final nextUndo = [...state.undoStack, beforeDoc];
    if (nextUndo.length > 40) nextUndo.removeAt(0);
    _localEditEpoch++;
    state = state.copyWith(
      draftDocument: afterDoc.copyWith(userEdited: true),
      undoStack: nextUndo,
      redoStack: const [],
      isDirty: true,
    );
    _scheduleAutosave();
  }

  void updateSelectedLayerAndCommit(ThumbnailLayer Function(ThumbnailLayer) transform) {
    final doc = state.draftDocument;
    final sel = state.selectedLayer;
    if (doc == null || sel == null) return;
    final updated = transform(sel);
    final after = doc.copyWith(
      layers: doc.layers.map((l) => l.id == updated.id ? updated : l).toList(),
      userEdited: true,
    );
    commitDocumentChange(doc, after);
  }

  void addLayer(ThumbnailLayer layer) {
    final doc = state.draftDocument;
    if (doc == null) return;
    final after = doc.copyWith(
      layers: [...doc.layers, layer],
      userEdited: true,
    );
    state = state.copyWith(selectedLayerId: layer.id);
    commitDocumentChange(doc, after);
  }

  void duplicateLayer(String layerId) {
    final doc = state.draftDocument;
    if (doc == null) return;
    final orig = doc.layers.where((l) => l.id == layerId).firstOrNull;
    if (orig == null) return;
    final copy = orig.copyWith(
      id: '${orig.id}_copy_${DateTime.now().millisecondsSinceEpoch % 10000}',
      x: (orig.x + 0.03).clamp(0.0, 0.9),
      y: (orig.y + 0.03).clamp(0.0, 0.9),
      zIndex: orig.zIndex + 1,
    );
    addLayer(copy);
  }

  void deleteLayer(String layerId) {
    final doc = state.draftDocument;
    if (doc == null) return;
    final after = doc.copyWith(
      layers: doc.layers.where((l) => l.id != layerId).toList(),
      userEdited: true,
    );
    state = state.copyWith(clearSelectedLayer: state.selectedLayerId == layerId);
    commitDocumentChange(doc, after);
  }

  void reorderLayer(String layerId, int delta) {
    final doc = state.draftDocument;
    if (doc == null) return;
    final layers = doc.layers.map((l) {
      if (l.id == layerId) return l.copyWith(zIndex: l.zIndex + delta);
      return l;
    }).toList();
    commitDocumentChange(doc, doc.copyWith(layers: layers, userEdited: true));
  }

  void applyTemplateToDraft(ThumbnailTemplate tpl) {
    final doc = state.draftDocument;
    if (doc == null) return;
    final currentHook = doc.layers
        .where((l) => l.type == ThumbnailLayerType.text)
        .firstOrNull
        ?.text;

    final resolvedLayers = tpl.layers.map((l) {
      if (l.type == ThumbnailLayerType.text &&
          currentHook != null &&
          currentHook.isNotEmpty &&
          (l.text?.contains('{HOOK}') ?? false)) {
        return l.copyWith(text: currentHook);
      }
      return l;
    }).toList();

    final after = doc.copyWith(
      layers: resolvedLayers,
      templateId: tpl.id,
      style: tpl.style,
      userEdited: true,
    );
    commitDocumentChange(doc, after);
  }

  void undo() {
    if (!state.canUndo || state.draftDocument == null) return;
    final prev = state.undoStack.last;
    final nextUndo = state.undoStack.sublist(0, state.undoStack.length - 1);
    final nextRedo = [...state.redoStack, state.draftDocument!];
    _localEditEpoch++;
    state = state.copyWith(
      draftDocument: prev,
      undoStack: nextUndo,
      redoStack: nextRedo,
      isDirty: true,
    );
    _scheduleAutosave();
  }

  void redo() {
    if (!state.canRedo || state.draftDocument == null) return;
    final next = state.redoStack.last;
    final nextRedo = state.redoStack.sublist(0, state.redoStack.length - 1);
    final nextUndo = [...state.undoStack, state.draftDocument!];
    _localEditEpoch++;
    state = state.copyWith(
      draftDocument: next,
      undoStack: nextUndo,
      redoStack: nextRedo,
      isDirty: true,
    );
    _scheduleAutosave();
  }

  void _scheduleAutosave() {
    _autosaveTimer?.cancel();
    _autosaveTimer = Timer(const Duration(milliseconds: 750), () {
      saveDocumentNow(setAsActive: false);
    });
  }

  Future<bool> saveDocumentNow({bool setAsActive = false}) async {
    final doc = state.draftDocument;
    if (doc == null) return false;

    final epochAtStart = _localEditEpoch;
    final expectedRev = state.lastSavedRevision > 0 ? state.lastSavedRevision : doc.revision;
    state = state.copyWith(isSaving: true, clearError: true);

    try {
      final res = await _api.put<Map<String, dynamic>>(
        '/projects/${doc.projectId}/thumbnail',
        data: {
          'document': doc.toJson(),
          'expected_revision': expectedRev,
          'set_as_active': setAsActive,
        },
      );
      final data = res.data ?? const {};
      final saved = ThumbnailDocument.fromJson(
          data['document'] as Map<String, dynamic>);
      final sim = data['similarity'] is Map<String, dynamic>
          ? SimilarityReport.fromJson(data['similarity'] as Map<String, dynamic>)
          : saved.similarity;

      // Never mark a newer local draft as clean if user edited while save was in-flight!
      final stillClean = _localEditEpoch == epochAtStart;
      state = state.copyWith(
        isSaving: false,
        lastSavedRevision: saved.revision,
        isDirty: stillClean ? false : state.isDirty,
        activeDocument: setAsActive ? saved : state.activeDocument,
        draftDocument: stillClean
            ? saved
            : state.draftDocument?.copyWith(
                revision: saved.revision,
                similarity: sim,
              ),
      );
      return true;
    } catch (e) {
      state = state.copyWith(
        isSaving: false,
        errorMessage: 'Gagal menyimpan thumbnail: $e',
      );
      return false;
    }
  }

  Future<bool> useVariantAsActive(ThumbnailVariant variant) async {
    openDocumentForEditing(variant.document);
    return saveDocumentNow(setAsActive: true);
  }

  Future<void> saveBrandKit(String projectId, BrandKit kit) async {
    try {
      final res = await _api.put<Map<String, dynamic>>(
        '/projects/$projectId/thumbnail/brand-kit',
        data: kit.toJson(),
      );
      if (res.data != null) {
        state = state.copyWith(brandKit: BrandKit.fromJson(res.data!));
      }
    } catch (e) {
      state = state.copyWith(errorMessage: 'Gagal simpan Brand Kit: $e');
    }
  }

  Future<bool> saveAsCustomTemplate(
      String projectId, String name, String category) async {
    final doc = state.draftDocument;
    if (doc == null) return false;
    final tpl = ThumbnailTemplate(
      id: 'custom_${DateTime.now().millisecondsSinceEpoch}',
      name: name,
      category: category,
      pack: 'custom',
      description: 'Template kustom dari Thumbnail Editor',
      canvas: doc.canvas,
      layers: doc.layers,
      style: doc.style,
    );
    try {
      final res = await _api.post<Map<String, dynamic>>(
        '/thumbnail/templates',
        data: {'project_id': projectId, 'template': tpl.toJson()},
      );
      if (res.data != null) {
        final saved = ThumbnailTemplate.fromJson(res.data!);
        state = state.copyWith(templates: [...state.templates, saved]);
      }
      return true;
    } catch (e) {
      state = state.copyWith(errorMessage: 'Gagal simpan template: $e');
      return false;
    }
  }

  Future<ExportMetadata?> exportThumbnail({
    required String projectId,
    required String format,
    required int width,
    required int height,
    int quality = 92,
    bool setAsActive = true,
  }) async {
    final doc = state.draftDocument;
    if (doc == null) return null;
    _autosaveTimer?.cancel();
    state = state.copyWith(isExporting: true, clearError: true);

    Future<ExportMetadata?> attempt(int expectedRev) async {
      final res = await _api.post<Map<String, dynamic>>(
        '/thumbnail/exports',
        data: {
          'project_id': projectId,
          'document': doc.toJson(),
          'expected_revision': expectedRev,
          'format': format,
          'width': width,
          'height': height,
          'quality': quality,
          'set_as_active': setAsActive,
        },
      );
      final metaJson = res.data?['metadata'] as Map<String, dynamic>?;
      final meta = metaJson != null ? ExportMetadata.fromJson(metaJson) : null;
      final nextRev = expectedRev + 1;
      state = state.copyWith(
        isExporting: false,
        lastExport: meta,
        lastSavedRevision: nextRev,
        draftDocument: state.draftDocument?.copyWith(revision: nextRev),
        activeExportUrl: setAsActive ? meta?.downloadUrl : state.activeExportUrl,
        isDirty: false,
      );
      return meta;
    }

    final initialRev =
        state.lastSavedRevision > 0 ? state.lastSavedRevision : doc.revision;
    try {
      return await attempt(initialRev);
    } catch (e) {
      final match = RegExp(r'current\s+(\d+)').firstMatch(e.toString());
      if (match != null) {
        final currentRev = int.tryParse(match.group(1) ?? '');
        if (currentRev != null && currentRev != initialRev) {
          try {
            return await attempt(currentRev);
          } catch (retryErr) {
            state = state.copyWith(
              isExporting: false,
              errorMessage: 'Gagal export thumbnail: $retryErr',
            );
            return null;
          }
        }
      }
      state = state.copyWith(
        isExporting: false,
        errorMessage: 'Gagal export thumbnail: $e',
      );
      return null;
    }
  }
}
