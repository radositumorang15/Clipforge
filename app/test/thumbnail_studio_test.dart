import 'package:clipforge_app/features/thumbnail_studio/models/thumbnail_models.dart';
import 'package:clipforge_app/features/thumbnail_studio/providers/thumbnail_studio_controller.dart';
import 'package:clipforge_app/features/thumbnail_studio/widgets/thumbnail_canvas_viewport.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('ThumbnailDocument round-trips JSON cleanly', () {
    const doc = ThumbnailDocument(
      documentId: 'doc_1',
      projectId: 'proj_1',
      sourceAssetId: 'frame_1',
      revision: 3,
      layers: [
        ThumbnailLayer(
          id: 'bg',
          type: ThumbnailLayerType.backgroundFrame,
          x: 0,
          y: 0,
          width: 1,
          height: 1,
        ),
        ThumbnailLayer(
          id: 'headline',
          type: ThumbnailLayerType.text,
          x: 0.05,
          y: 0.7,
          width: 0.6,
          height: 0.2,
          text: 'GILA BANGET',
          uppercase: true,
        ),
      ],
      updatedAt: '2026-11-28T00:00:00Z',
    );

    final decoded = ThumbnailDocument.fromJson(doc.toJson());
    expect(decoded.documentId, 'doc_1');
    expect(decoded.revision, 3);
    expect(decoded.layers.length, 2);
    expect(decoded.layers[1].text, 'GILA BANGET');
  });

  test('ThumbnailStudioController undo and redo group logical edits', () {
    final container = ProviderContainer();
    addTearDown(container.dispose);

    final ctl = container.read(thumbnailStudioProvider.notifier);
    const initial = ThumbnailDocument(
      documentId: 'doc_1',
      projectId: 'proj_1',
      sourceAssetId: 'frame_1',
      layers: [
        ThumbnailLayer(
          id: 'headline',
          type: ThumbnailLayerType.text,
          x: 0.1,
          y: 0.7,
          width: 0.5,
          height: 0.2,
          text: 'AWAL',
        ),
      ],
      updatedAt: '2026-11-28T00:00:00Z',
    );

    ctl.openDocumentForEditing(initial);
    expect(container.read(thumbnailStudioProvider).canUndo, isFalse);

    final after = initial.copyWith(
      layers: [initial.layers.first.copyWith(text: 'BARU')],
    );
    ctl.commitDocumentChange(initial, after);
    expect(container.read(thumbnailStudioProvider).canUndo, isTrue);
    expect(
      container.read(thumbnailStudioProvider).draftDocument?.layers.first.text,
      'BARU',
    );

    ctl.undo();
    expect(
      container.read(thumbnailStudioProvider).draftDocument?.layers.first.text,
      'AWAL',
    );
    expect(container.read(thumbnailStudioProvider).canRedo, isTrue);

    ctl.redo();
    expect(
      container.read(thumbnailStudioProvider).draftDocument?.layers.first.text,
      'BARU',
    );
  });

  testWidgets('ThumbnailCanvasViewport renders text layer and selection',
      (tester) async {
    const doc = ThumbnailDocument(
      documentId: 'doc_1',
      projectId: 'proj_1',
      sourceAssetId: 'frame_1',
      layers: [
        ThumbnailLayer(
          id: 'headline',
          type: ThumbnailLayerType.text,
          x: 0.1,
          y: 0.6,
          width: 0.7,
          height: 0.2,
          text: 'TEST HOOK',
        ),
      ],
      updatedAt: '2026-11-28T00:00:00Z',
    );

    String? selected;
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: SizedBox(
            width: 800,
            height: 450,
            child: ThumbnailCanvasViewport(
              document: doc,
              sourceImageUrl: '',
              selectedLayerId: 'headline',
              showSafeGuides: true,
              onSelectLayer: (id) => selected = id,
              onLiveUpdateLayer: (_) {},
              onCommitDocument: (_, _) {},
            ),
          ),
        ),
      ),
    );

    expect(find.text('TEST HOOK'), findsOneWidget);
    await tester.tap(find.text('TEST HOOK'));
    expect(selected, 'headline');
  });
}
