# CLIPPER

## Product Requirements Document (PRD)

### Performance Optimization, Adaptive Hardware Detection, and Rendering Reliability

  ---------------------------------------------------------------------
  Document metadata                  Value
  ---------------------------------- ----------------------------------
  Product                            Clipper / ClipForge

  Document type                      Product Requirements Document

  Version                            1.3

  Status                             Proposed implementation baseline

  Primary platform                   Windows desktop

  Application stack                  Flutter, Rust, FFmpeg

  Primary optimization device        Intel Core i5-10300H, NVIDIA GTX
                                     1650 Ti 4 GB, RAM 16 GB, SSD 512
                                     GB

  Secondary validation device        Office PC with NVIDIA RTX 3060 12
                                     GB

  Main objective                     Improve responsiveness and
                                     reliability without removing or
                                     redesigning working features
  ---------------------------------------------------------------------

> **Version 1.2 update:** This revision retains the implementation
> examples, decision logic, Mermaid flowcharts, sample code patterns,
> testing procedures, and coding-agent execution gates from Version 1.1.
> It adds mandatory application-wide interaction feedback, truthful
> background-task status reporting, detailed FFmpeg bake progress, delay
> diagnosis, and user-facing error recovery. Code snippets are
> illustrative patterns, not drop-in replacements. Agents must adapt
> them to the actual repository, existing APIs, and state-management
> architecture.

------------------------------------------------------------------------

# 1. Executive Summary

Clipper is an existing desktop video editor built with Flutter, Rust,
and FFmpeg. The application already contains editing, timeline, preview,
effects, motion, compositing, and export functionality.

This project is an **incremental performance optimization**, not a
rewrite.

The optimization must focus on:

1.  Improving the responsiveness of timeline interactions and editing
    controls.
2.  Ensuring Live Preview and Motion Preview display the latest valid
    state.
3.  Preventing excessive backend writes and unnecessary FFmpeg
    rendering.
4.  Improving video-player and decoder lifecycle management.
5.  Reducing repeated work in Flutter and Rust rendering pipelines.
6.  Detecting hardware capabilities automatically.
7.  Selecting a suitable performance profile for low-, balanced-, and
    high-specification devices.
8.  Using hardware acceleration only when it is supported, tested, and
    beneficial.
9.  Preserving the behavior and quality of existing editing and export
    features.

The primary target is the personal laptop:

-   Intel Core i5-10300H, 4 cores / 8 threads.
-   NVIDIA GeForce GTX 1650 Ti Laptop GPU, 4 GB VRAM.
-   16 GB RAM.
-   512 GB SSD.

The office PC with an RTX 3060 12 GB may be used as a secondary
validation device. It must not determine the default configuration or
minimum requirements.

# 2. Product Context and Problem Statement

## 2.1 Existing application capabilities

The inspected code and previously supplied implementation excerpts show
the presence of:

-   Flutter-based editor interface.
-   Timeline and clip editing.
-   Timeline effect segments.
-   Live video preview.
-   Motion Preview.
-   Text and caption overlays.
-   Color effect presets and matrix-based preview filters.
-   Motion planning and scene preparation.
-   Face tracking and person-matte processing.
-   Behind-subject layers.
-   FFmpeg-based rendering and export.
-   Preview caching and temporary render output.

These capabilities are part of the existing product and must be
preserved.

## 2.2 Reported performance symptoms

The following symptoms have been reported during editing:

-   Changes to editing parameters sometimes take too long to appear in
    preview.
-   Preview may continue displaying an older result after a change.
-   Motion Preview may take a long time to refresh.
-   In some cases, preview does not appear to update.
-   Timeline interactions and editing controls may feel delayed.
-   Rendering and preview performance may vary between computers.

These symptoms must be investigated through profiling. Do not assume
that all of them are caused by GPU limitations.

## 2.3 Initial technical hypotheses

The following are investigation targets based on the code excerpts
previously supplied. They are not all confirmed root causes and must be
verified against the current repository.

  ---------------------------------------------------------------------
  Area                               Initial investigation target
  ---------------------------------- ----------------------------------
  Timeline synchronization           Whether drag and slider changes
                                     trigger excessive persistent save
                                     requests

  Save ordering                      Whether overlapping requests can
                                     return out of order or conflict
                                     through edit revision handling

  Motion Preview                     Whether preview URLs or cache keys
                                     allow an old result to remain
                                     visible

  Render state                       Whether exceptions can leave
                                     rendering flags or queues in an
                                     inconsistent state

  Video player                       Whether controller replacement and
                                     asynchronous disposal can overlap

  Effect processing                  Whether effect specifications and
                                     color matrices are recalculated
                                     unnecessarily

  Text overlay                       Whether playback notifications
                                     rebuild more UI than necessary

  Motion preparation                 Whether unchanged motion data is
                                     recalculated on every preview
                                     request

  Behind layers                      Whether unchanged person-matte
                                     ranges are processed repeatedly

  Learn Style                        Whether repeated FFmpeg process
                                     startup for frame extraction
                                     creates avoidable overhead

  Hardware acceleration              Whether the current FFmpeg
                                     pipeline uses compatible hardware
                                     encoders and decoders
  ---------------------------------------------------------------------

# 3. Goals and Non-Goals

## 3.1 Goals

-   Make simple editing interactions feel immediate.
-   Keep the editor responsive while saving changes in the background.
-   Ensure the newest valid preview is displayed.
-   Avoid unnecessary decoder initialization and FFmpeg rendering.
-   Reduce repeated computation and redundant cache misses.
-   Manage CPU, RAM, GPU, VRAM, and temporary storage responsibly.
-   Automatically select a suitable hardware and preview configuration.
-   Provide reliable fallbacks when hardware acceleration is
    unavailable.
-   Preserve existing project compatibility and final export behavior.
-   Establish measurable performance baselines and regression tests.

## 3.2 Non-goals

This project does not authorize:

-   Rewriting the entire Flutter application.
-   Replacing the existing Rust media engine.
-   Replacing the video-player library without a separate technical
    decision.
-   Removing existing editing features.
-   Redesigning the product UI.
-   Changing the project's editing semantics or data model
    unnecessarily.
-   Changing the visual character of existing effect presets.
-   Reducing final export quality to improve preview performance.
-   Making NVIDIA hardware mandatory.
-   Introducing speculative GPU processing without profiling and
    compatibility tests.

# 4. Mandatory Preservation Policy

> **CRITICAL: Existing working code must be preserved. Optimize its
> implementation; do not replace its established behavior.**

Coding agents must follow these rules:

1.  Preserve existing features, user interactions, visual behavior, and
    editing semantics.
2.  Preserve public function contracts unless a change is explicitly
    approved.
3.  Preserve the existing `edit_spec` structure and backward
    compatibility.
4.  Preserve timeline segment meanings, including start and end time
    semantics.
5.  Preserve effect IDs, preset names, intensity behavior, and matrix
    composition.
6.  Preserve motion-plan behavior, face-tracking behavior, and
    compositing order.
7.  Preserve project loading and saving compatibility.
8.  Preserve final export settings and output behavior.
9.  Preserve existing cache functionality when it is correct.
10. Make the smallest safe change that addresses a measured problem.

A function that is already correct and stable must not be rewritten
merely because another implementation appears more modern or elegant.

Before changing a module, inspect the complete function, its callers,
dependencies, state flow, and relevant tests.

If the current implementation is not fully understood, do not modify it.
Continue the audit first.

# 5. Target Architecture

The target architecture separates responsibilities that should not
trigger one another unnecessarily.

``` mermaid
flowchart TD
    A["Flutter Editor Interface"] --> B["Timeline Engine"]
    A --> C["Preview Engine"]
    A --> D["State and Persistence Engine"]
    A --> E["Hardware Profile Manager"]
    B --> F["Rust Media Engine"]
    C --> F
    D --> G["Project Storage / Backend"]
    E --> H["Hardware and FFmpeg Capability Results"]
    H --> F
    F --> I["Preview / Draft / Final Export"]
```

The architecture is a target responsibility model. Do not create all
these modules at once if the existing repository already provides
equivalent functionality. Reuse existing modules where possible.

## 5.1 Responsibility boundaries

  -----------------------------------------------------------------------
  Subsystem               Owns                    Must not unnecessarily
                                                  trigger
  ----------------------- ----------------------- -----------------------
  Timeline Engine         Track display,          Full project reload
                          playhead, drag,         
                          selection               

  Preview Engine          Playback, decoder,      Persistent save for
                          visible preview         every frame

  State/Persistence       Local edits, save       Full FFmpeg render for
                          queue, revision         simple local state
                          handling                

  Hardware Manager        Detection, tested       Project data mutation
                          capabilities, profiles  

  Rust Media Engine       Media processing and    Flutter widget rebuilds
                          render jobs             

  Cache Manager           Cache keys, reuse,      Changes to source
                          eviction                project data
  -----------------------------------------------------------------------

# 6. Implementation Phases

Each phase must be completed, tested, and reviewed before the next phase
is authorized.

## PHASE 0 --- Baseline Audit and Performance Profiling

**Priority:** P0\
**Change risk:** Low\
**Purpose:** Establish evidence before optimization.

### Requirements

Audit the following:

-   Flutter widget rebuild frequency.
-   Timeline update and notification frequency.
-   Persistent save request frequency and duration.
-   Video controller initialization and disposal.
-   Live Preview update latency.
-   Motion Preview render stages.
-   FFmpeg process duration and arguments.
-   Cache hit/miss behavior.
-   CPU, RAM, GPU, and VRAM usage.
-   Temporary file creation and cleanup.

### Instrumentation

Add lightweight performance logging where needed. Logging must not block
the UI or materially affect playback.

Suggested log format:

``` text
[PERF]
operation=motion_preview
request_id=...
clip_id=...
prepare_motion_ms=...
base_render_ms=...
behind_layer_ms=...
hook_close_ms=...
total_render_ms=...
cache_hit=...
success=true
```

Only log stages that actually exist in the current pipeline.

Additional metrics:

  Metric                        Purpose
  ----------------------------- ------------------------------------------
  UI frame time                 Measure Flutter UI smoothness
  Dropped frames                Measure playback stability
  Seek latency                  Measure scrubbing response
  Preview update latency        Measure time from edit to visible update
  Preview render duration       Measure FFmpeg rendering
  Decoder initialization time   Measure player startup
  Save request duration         Measure persistence
  Cache hit/miss                Measure cache effectiveness
  CPU usage                     Identify CPU bottlenecks
  RAM usage                     Identify memory pressure
  GPU usage                     Identify GPU activity
  VRAM usage                    Identify graphics-memory pressure

### Example: add stage timing without changing render behavior

Illustrative Rust pattern:

``` rust
use std::time::Instant;

let total_started = Instant::now();

let prepare_started = Instant::now();
let prepared = prepare_motion_render(/* existing arguments */).await?;
let prepare_ms = prepare_started.elapsed().as_millis();

let render_started = Instant::now();
let output = render_existing_pipeline(prepared).await?;
let render_ms = render_started.elapsed().as_millis();

tracing::info!(
    target: "clipforge::perf",
    prepare_ms,
    render_ms,
    total_ms = total_started.elapsed().as_millis(),
    "motion preview timing"
);
```

Adapt function names and tracing fields to the actual code. Do not add
duplicate work or change execution order merely to add logging.

### Flowchart: baseline measurement

``` mermaid
flowchart TD
    A["Start controlled test project"] --> B["Record device and application configuration"]
    B --> C["Perform one repeatable editing action"]
    C --> D["Measure UI, save, preview, render, and resource metrics"]
    D --> E{"Did the test complete?"}
    E -- "No" --> F["Record failure and environment"]
    E -- "Yes" --> G["Store baseline result"]
    F --> H["Investigate before optimization"]
    G --> I["Identify the largest measured bottleneck"]
    I --> J["Authorize one optimization phase"]
```

### Acceptance criteria

-   Baseline results are recorded before optimization.
-   Each render request can be correlated through a request ID.
-   The duration of relevant stages can be distinguished.
-   Logging does not create noticeable playback overhead.
-   No unrelated product behavior is changed in this phase.

------------------------------------------------------------------------

## PHASE 1 --- Timeline and State Synchronization

**Priority:** P0\
**Change risk:** Medium\
**Purpose:** Keep interactions responsive while preventing excessive
backend writes.

### 1.1 Separate live state from persistent state

The editor must distinguish:

-   **Live state:** temporary state used to update the UI and preview
    immediately.
-   **Persistent state:** committed state saved to the backend or
    project storage.

A drag or slider movement must not automatically trigger a full
persistent save for every intermediate value.

### 1.2 Required interaction flow

``` mermaid
flowchart TD
    A["User moves slider or drags a clip"] --> B["Update local editor state immediately"]
    B --> C["Refresh only affected UI / Live Preview"]
    C --> D["Merge latest value into pending patch"]
    D --> E["Reset debounce timer"]
    E --> F{"User still editing?"}
    F -- "Yes" --> B
    F -- "No, debounce elapsed" --> G["Send pending patch to serialized save queue"]
    G --> H{"Save succeeded?"}
    H -- "Yes" --> I["Update server revision and saved state"]
    H -- "No" --> J["Keep pending patch and expose save error"]
    I --> K{"More edits arrived during save?"}
    K -- "Yes" --> G
    K -- "No" --> L["Saved and synchronized"]
    J --> M["Retry safely or let user retry"]
```

### 1.3 Debounced and serialized save queue

Initial behavior:

1.  Update local state immediately.
2.  Update the relevant preview without waiting for the backend.
3.  Schedule a persistent save after approximately 300 ms without a new
    edit.
4.  When dragging ends, ensure the final value is committed.
5.  Serialize writes per clip or document where revision ordering
    requires it.
6.  Coalesce obsolete intermediate patches where safe.
7.  Ensure an older response cannot overwrite newer local state.
8.  Flush pending edits when changing clips or closing the editor, using
    the application's existing lifecycle conventions.

The debounce interval is configurable and must be validated through
testing.

### Example: illustrative Dart save coordinator

This is a design example, not a replacement for the current
`ClipTimeline`, `updateClipData`, Riverpod provider, or revision logic.
Adapt it to the actual ownership and API contracts.

``` dart
class EditSaveCoordinator {
  EditSaveCoordinator({
    required this.persist,
    required this.onSaved,
    required this.onError,
  });

  final Future<int> Function(Map<String, dynamic> patch) persist;
  final void Function(int newRevision) onSaved;
  final void Function(Object error) onError;

  final Map<String, dynamic> _pending = {};
  Timer? _debounce;
  bool _saving = false;
  bool _disposed = false;

  void updateLive(Map<String, dynamic> patch) {
    if (_disposed) return;

    // Latest value for the same key wins.
    _pending.addAll(patch);

    _debounce?.cancel();
    _debounce = Timer(
      const Duration(milliseconds: 300),
      flush,
    );
  }

  Future<void> flush() async {
    if (_disposed || _saving || _pending.isEmpty) return;

    _debounce?.cancel();
    _debounce = null;
    _saving = true;

    try {
      while (!_disposed && _pending.isNotEmpty) {
        final batch = Map<String, dynamic>.from(_pending);
        _pending.clear();

        // persist must use the latest valid revision inside the
        // repository/provider layer, not a stale captured revision.
        final newRevision = await persist(batch);
        onSaved(newRevision);
      }
    } catch (error) {
      // A production implementation must merge the failed batch
      // back with newer pending values so newer values take priority.
      onError(error);
    } finally {
      _saving = false;
    }
  }

  void dispose() {
    _disposed = true;
    _debounce?.cancel();
  }
}
```

**Important implementation note:** the example illustrates local
batching and one active save at a time. Before using it, the coding
agent must implement safe failed-batch recovery, revision retrieval,
disposal/flush policy, and error retry behavior using the actual
repository. Do not copy this snippet as a complete production save
system.

### 1.4 Revision and ordering safety

The implementation must prevent:

-   Overlapping writes using the same stale revision.
-   Older responses overwriting newer state.
-   Final drag values being lost.
-   Save queues remaining stuck after errors.
-   A project appearing saved when a pending change has not been
    committed.

Do not remove existing revision validation. Improve its sequencing.

### 1.5 Timeline repaint optimization

Inspect the existing timeline implementation before changing it.

Potential improvements:

-   Separate playhead notifications from track data notifications.
-   Avoid rebuilding all tracks when one clip changes.
-   Avoid rebuilding the ruler when only a clip property changes.
-   Use `CustomPainter` only for suitable drawing workloads.
-   Use `RepaintBoundary` only where profiling shows a benefit.
-   Keep drag hit testing and selection behavior unchanged.

### 1.6 Scrubbing

Separate visual playhead movement from expensive decoder seeking.

Initial targets:

-   Visual playhead: up to 60 FPS where practical.
-   Decoder seek while dragging: throttle to approximately 10--15
    requests per second as a starting point.
-   Precision seek: perform after drag completion.

These are initial tuning values, not universal requirements. Validate
them with the current video player and media engine.

### Example: conceptual scrub throttling

``` dart
void onPlayheadDragged(Duration requestedPosition) {
  // Always update the visual playhead immediately.
  updateLocalPlayhead(requestedPosition);

  // Schedule decoder seeking separately.
  scheduleLatestSeek(requestedPosition);
}

void onPlayheadDragEnd(Duration finalPosition) {
  cancelPendingSeekTimer();
  seekDecoderPrecisely(finalPosition);
}
```

The actual timer, cancellation, and player calls must follow the
existing player API. Do not add multiple independent seek timers.

### Acceptance criteria

-   The playhead and editing controls respond without waiting for
    persistent storage.
-   Persistent writes do not occur for every slider movement.
-   The final edit is always saved.
-   Save responses cannot roll back newer state.
-   Existing timeline interactions remain unchanged.
-   No data loss occurs when switching clips or closing the editor.

------------------------------------------------------------------------

## PHASE 2 --- Video Player and Preview Lifecycle

**Priority:** P0\
**Change risk:** Medium\
**Purpose:** Prevent stale preview, decoder overlap, and stuck loading
states.

### 2.1 Video controller lifecycle

Inspect the existing `MotionPreviewPlayer` and all related controller
owners.

Requirements:

-   Stop playback before replacing a controller.
-   Dispose the previous controller safely.
-   Await asynchronous disposal where supported and appropriate.
-   Prevent overlapping initialization from applying stale results.
-   Use a request generation ID or equivalent cancellation mechanism.
-   Dispose newly initialized controllers if their request has become
    obsolete.
-   Keep the current controller when only an overlay or visual parameter
    changes.
-   Avoid unnecessary decoder recreation.

Do not introduce a new controller abstraction if the existing code can
be safely improved.

### 2.2 Motion Preview latest-request-wins flow

``` mermaid
flowchart TD
    A["User changes motion parameter"] --> B["Increment preview generation ID"]
    B --> C["Capture immutable render inputs"]
    C --> D["Start or queue preview render"]
    D --> E["FFmpeg produces temporary output"]
    E --> F{"Render succeeded?"}
    F -- "No" --> G["Keep last valid preview and report error"]
    F -- "Yes" --> H{"Generation still current?"}
    H -- "No" --> I["Mark output stale and clean up when safe"]
    H -- "Yes" --> J["Publish unique preview output"]
    J --> K["Stop old playback safely"]
    K --> L["Dispose old controller"]
    L --> M["Initialize new preview controller"]
    M --> N{"Initialization still current?"}
    N -- "No" --> O["Dispose obsolete controller"]
    N -- "Yes" --> P["Display latest preview"]
```

### 2.3 Example: generation guard in Dart

Illustrative pattern:

``` dart
int _previewGeneration = 0;

Future<void> requestPreview(RenderInput input) async {
  final generation = ++_previewGeneration;

  setPreviewStateLoading();

  try {
    final result = await renderPreview(input);

    // An older render must never replace a newer request.
    if (!mounted || generation != _previewGeneration) {
      await cleanupStaleOutputIfSafe(result);
      return;
    }

    await replacePreviewController(result.outputPath);

    if (!mounted || generation != _previewGeneration) {
      return;
    }

    setPreviewStateReady(result.outputPath);
  } catch (error, stackTrace) {
    if (mounted && generation == _previewGeneration) {
      setPreviewStateError(error);
    }
    logPreviewFailure(error, stackTrace, generation);
  } finally {
    if (mounted && generation == _previewGeneration) {
      clearPreviewLoading();
    }
  }
}
```

Adapt `mounted`, controller ownership, output cleanup, and render
cancellation to the actual widget/provider architecture. Do not delete
an output file while a player or another render process is still using
it.

### 2.4 Preview identity and cache busting

Every successful new render must have an unambiguous identity.

Possible mechanisms:

-   Unique output path per render generation.
-   Versioned URL.
-   Existing revision or fingerprint incorporated into the preview
    identity.

Example:

``` text
motion-preview.mp4?v=101
motion-preview.mp4?v=102
motion-preview.mp4?v=103
```

Use proper URI handling. Do not append query parameters in a way that
corrupts an existing URL.

For local file playback, verify whether URL query parameters actually
affect caching. A unique output path or explicit player reload may be
more appropriate.

### 2.5 Render state recovery

Every asynchronous render path must clean up state safely.

Use `try`, `catch`, and `finally` where appropriate.

Ensure:

-   Rendering flags are always released.
-   Queue state is restored after errors.
-   Timeouts are handled.
-   Temporary files are cleaned up safely.
-   Errors are logged with request IDs.
-   The last valid preview remains usable if a new render fails.

### Acceptance criteria

-   A successful render updates the player to the latest output.
-   Stale asynchronous results cannot replace newer output.
-   Controller replacement does not create unmanaged duplicate
    controllers.
-   Rendering state cannot remain permanently locked after an exception.
-   Parameter-only changes do not unnecessarily recreate the video
    decoder.

------------------------------------------------------------------------

## PHASE 3 --- Timeline Effects and Live Compositing

**Priority:** P1\
**Change risk:** Medium\
**Purpose:** Reduce repeated calculations while preserving visual
output.

### 3.1 Effect parsing

Inspect:

``` dart
TimelineEffect.fromEditSpec()
TimelineEffect.activeAt()
```

The current `activeAt()` implementation parses, sorts, and filters
effect segments. If called repeatedly during playback, this may repeat
unnecessary work.

### Flowchart: parse once, query many times

``` mermaid
flowchart TD
    A["edit_spec changes"] --> B["Parse effect segments"]
    B --> C["Validate filter, interval, and intensity"]
    C --> D["Sort by start time"]
    D --> E["Store parsed immutable effect list"]
    E --> F["Playback time changes"]
    F --> G["Find active effects from cached list"]
    G --> H["Build or reuse combined visual state"]
    H --> I["Update effect layer"]
    I --> F
```

### Example: conceptual cached effect state

``` dart
class EffectStateCache {
  String? _fingerprint;
  List<TimelineEffect> _effects = const [];

  List<TimelineEffect> updateIfChanged(
    String fingerprint,
    Map<String, dynamic>? editSpec,
  ) {
    if (_fingerprint == fingerprint) {
      return _effects;
    }

    _effects = TimelineEffect.fromEditSpec(editSpec);
    _fingerprint = fingerprint;
    return _effects;
  }

  List<TimelineEffect> activeAt(int timeMs) {
    return _effects
        .where((effect) =>
            timeMs >= effect.startMs &&
            timeMs < effect.endMs)
        .toList(growable: false);
  }
}
```

This example still uses a linear scan. That is appropriate for small
effect lists. Use a more advanced interval lookup only if profiling
demonstrates that the number of effects makes the scan expensive.

Requirements:

-   Parse effect segments when the relevant edit specification changes.
-   Cache parsed segments using a reliable revision or fingerprint.
-   Recalculate only when the effect specification changes.
-   Preserve the existing inclusive/exclusive interval semantics:
    `startMs <= time < endMs`.
-   Preserve intensity clamping and legacy segment handling.

### 3.2 Color matrix cache

Inspect:

``` dart
effectMatrix()
combinedEffectMatrix()
```

Requirements:

-   Cache the combined matrix using an effect fingerprint.
-   Avoid recalculating the matrix on every playhead notification.
-   Reuse immutable results where practical.
-   Preserve matrix multiplication order.
-   Preserve all existing preset colors and visual behavior.
-   Invalidate the cache only when relevant effect inputs change.

### 3.3 TimelineEffectLayer

Inspect:

``` dart
TimelineEffectLayer
```

Requirements:

-   Preserve the existing video child and controller.
-   Avoid unnecessary filter work when no effect is active.
-   Avoid blur processing when blur is inactive.
-   Measure the cost of `ImageFiltered` and `ColorFiltered`.
-   Prevent unrelated editor widgets from rebuilding when effect values
    change.
-   Use `RepaintBoundary` only when measurements show a benefit.

Do not change the actual effect appearance as an incidental performance
optimization.

### 3.4 MotionTextLayer

Inspect playback-driven rebuilding and text activation logic.

Potential improvements:

-   Separate text drawing from selection and drag controls.
-   Avoid recalculating the entire element list when layout has not
    changed.
-   Cache active-element data when dependencies permit.
-   Keep animation timing and text hit testing accurate.
-   Avoid rebuilding unrelated editor panels on every playback
    notification.

### Acceptance criteria

-   Effect changes are visible in Live Preview.
-   Unchanged effect inputs do not trigger unnecessary matrix
    recalculation.
-   Video controller identity remains stable during parameter-only
    changes.
-   Existing effect output remains visually consistent.
-   Text timing, selection, and dragging remain correct.

------------------------------------------------------------------------

## PHASE 4 --- Rust Backend and Motion Rendering

**Priority:** P1\
**Change risk:** High\
**Purpose:** Reduce repeated preparation and rendering work.

### 4.1 Motion preparation cache

Inspect the actual implementation of `prepare_motion_render()` and its
dependencies.

Potential cache components:

  ---------------------------------------------------------------------
  Cache                              Required dependencies
  ---------------------------------- ----------------------------------
  Caption cache                      Caption source and revision

  Motion plan cache                  Motion specification and word
                                     correction

  Face-track cache                   Source video identity, model, and
                                     analyzed range

  Scene cache                        Motion plan and output dimensions

  Text-layout cache                  Text specification, face track,
                                     and layout inputs

  ASS cache                          Caption, style, layout, and
                                     relevant overlays
  ---------------------------------------------------------------------

Each cache must have a dependency-specific fingerprint.

Do not reuse a result if any relevant dependency has changed.

Do not use one broad cache key for unrelated stages.

### Flowchart: dependency-based cache

``` mermaid
flowchart TD
    A["Preview request"] --> B["Build input fingerprints"]
    B --> C{"Motion plan cache hit?"}
    C -- "Yes" --> D["Reuse motion plan"]
    C -- "No" --> E["Prepare motion plan"]
    E --> F["Store valid cache entry"]
    D --> G{"Face-track cache hit?"}
    F --> G
    G -- "Yes" --> H["Reuse face track"]
    G -- "No" --> I["Run face tracking"]
    I --> J["Store face-track result"]
    H --> K["Build or reuse dependent layout"]
    J --> K
    K --> L["Continue render pipeline"]
```

### 4.2 Base preview cache

Preserve the existing base preview cache if it is correct.

Improve:

-   Cache key correctness.
-   Cache hit/miss visibility.
-   Dependency-based invalidation.
-   Temporary output handling.
-   Cache cleanup.
-   Reuse of unchanged base video output.

A text-only change should not automatically force a full base-video
render if the existing architecture allows the text layer to be
processed separately.

### 4.3 Behind-subject layers and person matte

Inspect:

``` rust
apply_behind_layers()
request_person_matte()
```

Potential improvements:

-   Cache person-matte output by source, range, model, and relevant
    parameters.
-   Skip unchanged matte ranges.
-   Skip the entire stage when no behind-subject layer is active.
-   Keep compositing order unchanged.
-   Use bounded concurrency.
-   Start with conservative concurrency on low-resource hardware.
-   Increase concurrency only when benchmark evidence supports it.

Do not parallelize compositing stages if doing so changes layer order or
output.

### Flowchart: bounded matte processing

``` mermaid
flowchart TD
    A["Render request"] --> B{"Any behind-subject layer?"}
    B -- "No" --> C["Skip matte pipeline"]
    B -- "Yes" --> D["Build matte dependency keys"]
    D --> E{"Matte cache hit?"}
    E -- "Yes" --> F["Reuse matte"]
    E -- "No" --> G["Enter bounded matte job queue"]
    G --> H["Generate matte"]
    H --> I{"Generation succeeded?"}
    I -- "No" --> J["Return controlled render error or existing approved fallback"]
    I -- "Yes" --> K["Store matte cache"]
    F --> L["Composite in original layer order"]
    K --> L
    C --> M["Continue existing render pipeline"]
    L --> M
```

### 4.4 Hook and close footage

Inspect:

``` rust
prepend_hook_if_any()
append_close_footage_if_any()
```

Determine whether these stages trigger additional decoding or encoding.

Optimize unnecessary re-encoding only when stream compatibility,
timestamps, pixel format, codec parameters, and filter dependencies
permit it.

Do not replace a safe re-encode with stream copy without proving
compatibility.

### 4.5 Learn Style frame extraction

Inspect:

``` rust
learn_style_handler()
count_scene_cuts()
grab_frame()
```

The supplied excerpt shows a loop that awaits frame extraction
sequentially. This may launch multiple FFmpeg processes for one Learn
Style operation.

Potential improvement:

-   Extract multiple sample frames in one FFmpeg process.
-   Run scene-cut analysis concurrently with frame extraction where
    safe.
-   Limit concurrency.
-   Preserve the number and timing distribution of sampled frames.
-   Preserve image dimensions and JPEG quality unless a change is
    approved.

### Acceptance criteria

-   Unchanged preparation stages can reuse valid cache entries.
-   Cache invalidation is dependency-correct.
-   Behind-subject output order and visual result are preserved.
-   Rendering errors do not leave temporary files or stuck state.
-   Render-stage timings can be compared against baseline.
-   Existing motion output remains functionally equivalent.

------------------------------------------------------------------------

## PHASE 5 --- Automatic Hardware Detection

**Priority:** P0 for adaptive architecture\
**Change risk:** Medium to High\
**Purpose:** Select performance settings based on the actual computer.

### 5.1 Required detection data

Detect where supported:

  ---------------------------------------------------------------------
  Category                           Data
  ---------------------------------- ----------------------------------
  Operating system                   Windows, Linux, macOS

  CPU                                Model, physical/logical cores,
                                     supported features where relevant

  RAM                                Total and available memory

  GPU                                Name, vendor, integrated/dedicated
                                     type

  VRAM                               Dedicated memory where available

  FFmpeg                             Version and build configuration

  Encoders                           NVENC, QSV, AMF, software encoders

  Decoders                           Hardware and software decoders

  Filters                            Available GPU and CPU filters

  Storage                            Available space and relevant
                                     storage characteristics
  ---------------------------------------------------------------------

Hardware detection must be resilient.

If VRAM cannot be detected, return an unknown value and use a
conservative profile. Do not fail application startup.

### 5.2 Detection strategy

Use platform-appropriate mechanisms.

Possible implementation options:

-   Rust `sysinfo` or equivalent for CPU and memory information.
-   Windows GPU APIs or WMI for device information.
-   NVIDIA NVML where available for NVIDIA-specific telemetry.
-   FFmpeg capability inspection for encoders, decoders, filters, and
    hardware acceleration methods.
-   Small smoke tests to verify that a capability can actually
    initialize and process media.

Do not make `nvidia-smi` a required dependency.

### 5.3 Capability states

Do not represent a hardware feature as a single boolean based only on
its name appearing in FFmpeg output.

Use distinct states:

1.  Not detected.
2.  Listed by FFmpeg.
3.  Initialization succeeded.
4.  Smoke test succeeded.
5.  Disabled after runtime failure.

### 5.4 Hardware detection flowchart

``` mermaid
flowchart TD
    A["Application startup"] --> B["Detect OS, CPU, RAM, GPU, VRAM, storage"]
    B --> C["Locate FFmpeg executable"]
    C --> D{"FFmpeg available?"}
    D -- "No" --> E["Use supported software fallback or report setup error"]
    D -- "Yes" --> F["Inspect encoders, decoders, filters, hwaccels"]
    F --> G["Run bounded smoke tests for candidate capabilities"]
    G --> H["Record tested capability states"]
    H --> I["Calculate initial hardware profile"]
    I --> J["Apply conservative resource limits"]
    J --> K["Start editor"]
    K --> L["Monitor runtime performance"]
    L --> M{"Sustained resource pressure?"}
    M -- "Yes" --> N["Adapt preview quality or concurrency"]
    M -- "No" --> O["Keep current profile"]
    N --> L
    O --> L
```

### 5.5 Capability states example

Illustrative Rust data model:

``` rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapabilityStatus {
    NotDetected,
    Listed,
    InitializationSucceeded,
    SmokeTestPassed,
    RuntimeFailed,
}

#[derive(Debug, Clone)]
pub struct HardwareCapabilities {
    pub cpu_threads: usize,
    pub total_ram_bytes: u64,
    pub available_ram_bytes: Option<u64>,
    pub gpu_name: Option<String>,
    pub dedicated_vram_bytes: Option<u64>,
    pub h264_nvenc: CapabilityStatus,
    pub hevc_nvenc: CapabilityStatus,
    pub cuda_decode: CapabilityStatus,
    pub qsv_encode: CapabilityStatus,
    pub amf_encode: CapabilityStatus,
}
```

Adapt fields to actual platform detection. Do not claim that a
capability passed a smoke test when only its name was found in FFmpeg
output.

### 5.6 Performance profiles

Use three initial profiles. Thresholds must remain configurable and must
be validated on real devices.

#### LOW / EFFICIENT

Typical indicators:

-   Limited RAM.
-   Integrated graphics or low-capacity dedicated GPU.
-   No compatible hardware acceleration.
-   CPU or memory pressure during editing.

Initial behavior:

-   Draft preview around 480p--540p.
-   Target 24--30 FPS.
-   One active heavy decoder/render task by default.
-   Small cache limits.
-   Conservative background concurrency.
-   Software fallback where necessary.

#### BALANCED

Primary target:

-   16 GB RAM.
-   Dedicated GPU around 4 GB VRAM.
-   Mid-range mobile CPU.

Initial behavior:

-   Adaptive 540p--720p draft preview.
-   Target 30 FPS.
-   Conservative decoder concurrency.
-   Hardware decoding/encoding when tested and compatible.
-   Bounded cache and render concurrency.

This is the intended starting profile for the personal laptop with the
i5-10300H and GTX 1650 Ti 4 GB.

#### HIGH PERFORMANCE

Typical indicators:

-   Higher-capacity CPU.
-   32 GB RAM or more.
-   Dedicated GPU with approximately 8 GB VRAM or more.
-   Tested hardware media acceleration.

Initial behavior:

-   Adaptive 720p--1080p draft preview.
-   Target 30--60 FPS where the pipeline supports it.
-   Larger cache limits.
-   More concurrency only when benchmarks show a benefit.
-   GPU compositing only for compatible filters.

The office RTX 3060 12 GB PC may be used to validate this profile, but
it is not the primary optimization target.

### 5.7 Combined profile selection

Do not select a profile based on GPU name or VRAM alone.

Consider:

-   CPU capability.
-   Available RAM.
-   GPU and VRAM.
-   Decoder and encoder capability.
-   FFmpeg build.
-   Storage capacity.
-   Runtime performance measurements.

A powerful GPU paired with a constrained CPU or memory configuration
must not automatically receive the highest profile.

### 5.8 Example: conservative profile selection

Illustrative Rust-style pseudocode. The thresholds are initial product
configuration, not universal hardware classifications.

``` rust
fn choose_profile(hw: &HardwareCapabilities) -> PerformanceProfile {
    let ram_gb = hw.total_ram_bytes as f64 / 1_073_741_824.0;
    let vram_gb = hw
        .dedicated_vram_bytes
        .map(|bytes| bytes as f64 / 1_073_741_824.0);

    let has_tested_encoder = matches!(
        hw.h264_nvenc,
        CapabilityStatus::SmokeTestPassed
    ) || matches!(
        hw.qsv_encode,
        CapabilityStatus::SmokeTestPassed
    ) || matches!(
        hw.amf_encode,
        CapabilityStatus::SmokeTestPassed
    );

    if ram_gb < 8.0 || vram_gb.is_some_and(|v| v < 2.0) {
        return PerformanceProfile::Low;
    }

    if ram_gb >= 32.0
        && vram_gb.is_some_and(|v| v >= 8.0)
        && has_tested_encoder
    {
        return PerformanceProfile::High;
    }

    PerformanceProfile::Balanced
}
```

The real implementation must also consider CPU capability, available
memory, integrated versus dedicated graphics, unknown values, and
runtime benchmarks. Do not use this simplified example as the complete
production classifier.

### 5.9 Proposed module responsibilities

Reuse existing architecture if equivalent components already exist.

Potential responsibilities:

``` text
HardwareProfileManager
HardwareCapabilities
PerformanceProfile
PerformanceMonitor
AdaptiveQualityController
```

### Acceptance criteria

-   Application starts even when GPU detection is unavailable.
-   Hardware capabilities are detected without requiring NVIDIA
    hardware.
-   Hardware acceleration is smoke-tested before use.
-   A suitable profile is selected automatically.
-   The user can override the automatic profile.
-   Unknown hardware values result in conservative behavior.
-   Profile selection is logged for diagnostics.

------------------------------------------------------------------------

## PHASE 6 --- FFmpeg Hardware Acceleration

**Priority:** P1\
**Change risk:** High\
**Purpose:** Use compatible hardware media processing without causing
CPU/GPU transfer overhead or output regressions.

### 6.1 Encoder selection flowchart

``` mermaid
flowchart TD
    A["Render job requests encoder"] --> B{"Preferred encoder passed smoke test?"}
    B -- "Yes" --> C["Check codec, pixel format, resolution, and quality compatibility"]
    B -- "No" --> D["Try next compatible tested encoder"]
    C --> E{"Configuration supported?"}
    E -- "Yes" --> F["Run hardware encode"]
    E -- "No" --> D
    D --> G{"Another tested encoder available?"}
    G -- "Yes" --> C
    G -- "No" --> H["Use compatible software encoder"]
    F --> I{"Encoding succeeded?"}
    I -- "Yes" --> J["Validate output and publish"]
    I -- "No" --> K["Record failure and retry safe fallback"]
    K --> H
    H --> L{"Software encoding succeeded?"}
    L -- "Yes" --> J
    L -- "No" --> M["Return controlled render error"]
```

### 6.2 Encoder selection

Use a capability-based selection strategy.

Potential encoder families:

-   NVIDIA NVENC.
-   Intel Quick Sync Video.
-   AMD AMF.
-   Software encoders such as libx264.

The final choice must consider codec, pixel format, resolution, bit
depth, quality settings, driver support, and measured performance.

Do not assume NVENC is always faster for every filter-heavy pipeline.

### 6.3 Example: H.264 NVENC smoke test

Run this on the target computer only after confirming that the installed
FFmpeg build exposes `h264_nvenc`.

``` powershell
$test = Join-Path $env:TEMP "clipper_nvenc_test.mp4"

ffmpeg -hide_banner -y `
  -f lavfi -i "testsrc2=size=1280x720:rate=30" `
  -t 5 -an `
  -c:v h264_nvenc `
  -preset p3 `
  -pix_fmt yuv420p `
  $test

Write-Host "Exit code: $LASTEXITCODE"
```

A successful test confirms that this specific encoding operation works.
It does not prove that every production filter graph or codec
configuration will work.

### 6.4 Example: software fallback

Illustrative fallback command:

``` powershell
ffmpeg -hide_banner -y `
  -i "input.mp4" `
  -c:v libx264 `
  -preset veryfast `
  -crf 23 `
  -c:a copy `
  "output_fallback.mp4"
```

This is a test example, not a replacement for the application's existing
export settings. Preserve the user's current resolution, frame rate,
audio handling, quality, and container requirements when implementing
fallback.

### 6.5 Decoder selection

Test compatible hardware decoders.

Potential options:

-   NVIDIA NVDEC/CUDA paths.
-   Intel Quick Sync.
-   AMD or platform-specific hardware decoding.
-   Software decoding fallback.

Do not assume that `-hwaccel cuda` alone proves that the decoder is
operational.

### 6.6 GPU filter compatibility

Inspect the actual `filter_complex` graph before moving filters to the
GPU.

Potential issues:

-   Some filters require CPU frames.
-   Some filters do not have equivalent GPU implementations.
-   Frame transfer between CPU and GPU can reduce performance.
-   Subtitle rendering and some compositing operations may remain
    CPU-based.
-   A mixed pipeline can incur additional synchronization and
    memory-transfer costs.

Only move a filter to GPU when the complete pipeline benefits.

### 6.7 Separate draft preview and final export

  Parameter    Draft Preview             Final Export
  ------------ ------------------------- ----------------------------------
  Resolution   Adaptive                  Project/user setting
  Frame rate   Adaptive preview target   User/project setting
  Encoder      Compatible fast path      User setting or tested best path
  Quality      Responsiveness-oriented   Final quality
  Cache        Preview cache             Existing export behavior
  Priority     Fast feedback             Output correctness and quality

Never reduce final export quality simply because the device is assigned
a Low or Balanced profile.

### 6.8 Fallback behavior

If a hardware encoder or decoder fails:

1.  Record the failure reason.
2.  Mark the capability as unavailable for the current runtime session
    where appropriate.
3.  Retry with a compatible fallback.
4.  Preserve the user's export settings where possible.
5.  Report the selected fallback in diagnostics.
6.  Avoid corrupt or partially published output.

### Acceptance criteria

-   Hardware acceleration is used only after a successful test.
-   CPU fallback works.
-   Mixed CPU/GPU pipelines are measured.
-   Final export remains correct.
-   Hardware acceleration failures do not crash the editor.

------------------------------------------------------------------------

## PHASE 7 --- Proxy, Thumbnail, and Cache Management

**Priority:** P1\
**Change risk:** Medium\
**Purpose:** Reduce repeated decoding and improve editing
responsiveness.

### 7.1 Proxy video flowchart

``` mermaid
flowchart TD
    A["User imports or opens source video"] --> B["Read source metadata"]
    B --> C["Estimate decode and preview cost"]
    C --> D{"Proxy recommended by profile and media?"}
    D -- "No" --> E["Use source media for preview"]
    D -- "Yes" --> F["Check proxy cache and source fingerprint"]
    F --> G{"Valid proxy exists?"}
    G -- "Yes" --> H["Use existing proxy"]
    G -- "No" --> I["Generate proxy in background"]
    I --> J{"Proxy generation succeeded?"}
    J -- "Yes" --> H
    J -- "No" --> K["Use supported source-decoding fallback"]
    H --> L["Edit using proxy mapping"]
    E --> L
    K --> L
    L --> M["Final export resolves original source"]
```

### 7.2 Proxy video

Use proxy media for source videos that are expensive to decode.

Initial proxy guidance:

  Profile    Suggested proxy range
  ---------- -----------------------
  Low        480p--540p
  Balanced   540p--720p
  High       720p--1080p

Requirements:

-   Proxy remains separate from the original media.
-   Proxy-to-source mapping is reliable.
-   Proxy can be regenerated.
-   Source changes invalidate the related proxy.
-   Final export uses original source media unless the existing product
    explicitly supports another approved workflow.
-   Proxy generation must not unnecessarily block unrelated editing
    tasks.

### 7.3 Thumbnail and waveform cache

Cache where appropriate:

-   Video thumbnails.
-   Scrubbing frames.
-   Audio waveforms.
-   Reusable preview frames.

Do not regenerate thumbnails when the user only zooms the timeline or
changes panel layout.

### 7.4 Cache invalidation flowchart

``` mermaid
flowchart TD
    A["Media or edit input changes"] --> B["Calculate relevant dependency fingerprint"]
    B --> C{"Fingerprint matches cached entry?"}
    C -- "Yes" --> D["Reuse cached result"]
    C -- "No" --> E["Invalidate only dependent entries"]
    E --> F["Generate required output"]
    F --> G{"Output valid?"}
    G -- "No" --> H["Keep previous valid entry if safe; report failure"]
    G -- "Yes" --> I["Publish new cache entry atomically"]
    I --> J["Apply cache size policy"]
    J --> K["Evict only unused eligible entries"]
```

### 7.5 Cache management

Implement or improve:

-   Configurable cache size.
-   LRU eviction where appropriate.
-   Dependency fingerprints.
-   Safe cleanup.
-   Temporary file cleanup.
-   Cache versioning.
-   Protection for files currently in use.

Do not delete active decoder or render inputs.

### Acceptance criteria

-   Cache entries are reused when valid.
-   Stale cache entries are invalidated.
-   Cache size is bounded.
-   Active files are not deleted.
-   Project behavior remains unchanged when cache is cleared.

------------------------------------------------------------------------

## PHASE 8 --- Benchmark, Regression, and Release Validation

**Priority:** P0\
**Change risk:** Low to Medium\
**Purpose:** Prove that performance improved without breaking existing
functionality.

### 8.1 Standard test projects

Create repeatable test projects covering:

1.  1080p H.264 source.
2.  4K H.264 source.
3.  HEVC source.
4.  Portrait 9:16 source.
5.  Multiple caption layers.
6.  Multiple timeline effects.
7.  Blur effect.
8.  Face tracking.
9.  Behind-subject layer.
10. Multiple timeline tracks and segments.

Use the same source files, project settings, and test steps before and
after each optimization.

### 8.2 Performance test procedure

``` mermaid
flowchart TD
    A["Checkout known baseline commit"] --> B["Build with documented environment"]
    B --> C["Run standard test project"]
    C --> D["Record metrics and output files"]
    D --> E["Checkout optimized candidate"]
    E --> F["Build with same environment"]
    F --> G["Run identical test project and actions"]
    G --> H["Record metrics and output files"]
    H --> I["Compare performance and visual correctness"]
    I --> J{"No regression and measurable improvement?"}
    J -- "Yes" --> K["Approve phase"]
    J -- "No" --> L["Investigate, revise, or rollback"]
```

### 8.3 Initial performance targets

These are engineering targets, not guaranteed results. Establish the
baseline first.

  ---------------------------------------------------------------------
  Metric                             Initial target
  ---------------------------------- ----------------------------------
  Simple local parameter update      Visible within approximately 100
                                     ms where no render is required

  UI frame budget                    16.7 ms for a 60 FPS target

  30 FPS playback frame budget       33.3 ms

  Scrubbing                          No excessive decoder seek requests

  Persistent save                    No unbounded request backlog

  Preview refresh                    Latest successful render is
                                     displayed

  Render recovery                    Errors do not leave rendering
                                     state locked

  Memory usage                       No unbounded growth during a
                                     standard editing session

  Final export                       Existing output behavior and
                                     quality preserved

  Draft render                       Measurable improvement against
                                     baseline
  ---------------------------------------------------------------------

For FFmpeg-dependent preview, actual duration depends on source length,
resolution, filters, and motion complexity. Do not promise
millisecond-level completion for a full video render.

A preliminary target is at least 20% improvement in measured
draft-render duration on a test case where profiling identifies an
optimizable bottleneck. If this is not achieved, report the evidence and
remaining bottleneck rather than forcing an unsafe change.

### 8.4 Regression testing

Every phase must verify:

-   Existing project opens correctly.
-   Existing edit specifications remain compatible.
-   Timeline operations still work.
-   Effects retain their visual behavior.
-   Motion Preview remains correct.
-   Text and caption timing remains correct.
-   Face tracking and behind-subject compositing remain correct.
-   Save and reload preserve edits.
-   Final export remains correct.
-   Failure and fallback scenarios are handled.

### 8.5 Definition of Done

The optimization project is complete when:

-   Existing functionality is preserved.
-   Timeline changes do not flood the backend with save requests.
-   The final edit is reliably persisted.
-   Live Preview updates promptly.
-   Motion Preview displays the newest successful result.
-   Video controller lifecycle is safe.
-   Render state recovers from errors.
-   Repeated effect calculations are reduced.
-   Motion preparation and matte work reuse valid cache entries.
-   Hardware detection works with and without NVIDIA GPUs.
-   Low, Balanced, and High profiles work as intended.
-   Hardware acceleration has a tested fallback.
-   Cache and temporary storage are bounded.
-   Flutter and Rust checks pass.
-   Performance benchmarks and regression results are documented.

# 7. Coding Agent Execution Rules

The following rules are mandatory for every coding agent working on this
project.

## 7.1 Repository inspection before coding

Before modifying code:

1.  Inspect the complete target file.
2.  Inspect relevant functions called by the target.
3.  Inspect all important callers and dependencies.
4.  Identify state ownership and data flow.
5.  Identify existing tests.
6.  Reproduce or measure the issue where possible.
7.  Explain the root cause with source evidence.
8.  List the exact files proposed for modification.
9.  Explain the regression risks.
10. Wait for authorization if the change exceeds the currently approved
    phase.

Never modify code based only on a partial snippet or an assumed
architecture.

## 7.2 Minimal patch policy

-   Make the smallest safe change.
-   Do not rewrite entire files unnecessarily.
-   Do not replace working modules without evidence.
-   Do not change public interfaces without justification.
-   Do not add dependencies without approval and a clear need.
-   Do not modify unrelated code.
-   Do not combine multiple unrelated optimizations into one patch.
-   Preserve existing naming and conventions where practical.

## 7.3 Phase authorization

Work only on the phase currently authorized by the user.

After completing a phase:

1.  Summarize findings.
2.  List modified files.
3.  Explain each change.
4.  Identify preserved behavior.
5.  Run relevant tests.
6.  Report benchmark results.
7.  Report remaining risks.
8.  Recommend the next phase.
9.  Stop and wait for approval.

Do not automatically continue to the next phase.

## 7.4 Performance rules

Separate:

-   Local UI updates.
-   Persistent backend saves.
-   Video decoding.
-   Live Preview compositing.
-   Draft rendering.
-   Final export.

Simple parameter changes must not trigger unnecessary full FFmpeg
rendering.

Do not recreate a video decoder when only an overlay, color effect, text
property, or timeline position changes.

Do not write persistent data on every slider movement.

Use serialized and debounced saves where appropriate, while guaranteeing
that the final edit is committed.

## 7.5 Cache correctness

-   Every cache must have a clear dependency definition.
-   Use stable fingerprints or revisions.
-   Invalidate only affected components.
-   Never reuse stale preview output.
-   Do not use a broad cache key for unrelated rendering stages.
-   Keep cache cleanup safe for active processes.

## 7.6 Hardware rules

-   Detect hardware rather than hardcoding one device.
-   Do not require NVIDIA hardware.
-   Test FFmpeg capabilities before selecting them.
-   Use smoke tests for encoder and decoder initialization.
-   Keep CPU fallback available.
-   Use conservative resource limits on unknown devices.
-   Do not assume higher VRAM automatically means higher performance.
-   Do not automatically change final export quality.
-   Do not assume every FFmpeg filter can run on GPU.

## 7.7 Async and resource-safety rules

Prevent:

-   Stale asynchronous results.
-   Duplicate unmanaged controllers.
-   Unbounded render queues.
-   Unbounded cache growth.
-   Temporary-file accumulation.
-   Out-of-order save responses.
-   Stuck loading states.
-   Stuck rendering flags.
-   Resource leaks after cancellation or exceptions.

Use structured cleanup and error reporting.

## 7.8 Required testing

For each patch, run relevant checks.

Flutter changes:

-   `flutter analyze`
-   Relevant unit/widget tests.
-   Windows build where practical.
-   Manual playback and editing regression tests.

Rust changes:

-   `cargo fmt --check`
-   Relevant `cargo test` commands.
-   `cargo check` for the affected workspace/package.
-   Windows build or integration test where practical.

FFmpeg changes:

-   Encoder/decoder smoke tests.
-   Representative media tests.
-   Failure and fallback tests.
-   Output playback and metadata validation.

Do not report a test as successful if it was not run.

## 7.9 Required completion report

Every phase completion report must contain:

### A. Audit findings

-   Observed problem.
-   Source-code evidence.
-   Measured impact or reason for investigation.

### B. Implementation

-   Files modified.
-   Functions modified.
-   Exact behavior changed.
-   Existing behavior deliberately preserved.

### C. Test results

-   Flutter analysis and tests.
-   Rust checks and tests.
-   Build results.
-   FFmpeg smoke tests where relevant.
-   Before/after benchmark.

### D. Regression assessment

-   Existing features verified.
-   Features not yet tested.
-   Known limitations.
-   Remaining risks.

### E. Next step

-   Recommended next phase.
-   Explicitly state that no further phase was started without
    authorization.

# 8. Example of a Proper Coding-Agent Task

The following is an example of how to assign a single task. Do not ask
the agent to implement the entire PRD in one prompt.

``` text
TASK: Implement Phase 1 - Timeline and State Synchronization.

Scope:
- Inspect the existing ClipTimeline update flow.
- Inspect _scheduleMediaSync(), _afterChange(), _emitSync(),
  and the parent updateClipData() callback.
- Confirm whether slider/drag changes trigger excessive backend writes.
- Preserve the existing edit_spec schema and timeline behavior.

Before coding:
1. Read the complete relevant files.
2. Trace all callers and state ownership.
3. Explain the confirmed bottleneck.
4. List files that need modification.
5. Propose the smallest safe patch.
6. Identify save revision and data-loss risks.

Implementation:
- Keep local UI updates immediate.
- Add debounced persistence where justified.
- Serialize writes where revision ordering requires it.
- Ensure the final drag value is committed.
- Prevent old save responses from overwriting newer state.
- Do not change unrelated timeline features.

Do not:
- Rewrite ClipTimeline.
- Replace Riverpod or the current state architecture.
- Change edit_spec.
- Change timeline calculations or visual behavior.
- Modify Motion Preview or FFmpeg in this task.
- Add dependencies without approval.

Validation:
- Test slider drag.
- Test repeated edits.
- Test switching clips during pending save.
- Test save failure and retry.
- Test reopening the project.
- Confirm no edit is lost.
- Run Flutter analysis and relevant tests.

Report:
- Root cause.
- Files and functions changed.
- Existing behavior preserved.
- Test results.
- Before/after request counts and latency.
- Remaining risks.

Stop after Phase 1. Wait for approval before Phase 2.
```

# 9. Suggested Hardware Test Matrix

  -----------------------------------------------------------------------
  Device                  Expected profile        Purpose
  ----------------------- ----------------------- -----------------------
  Integrated GPU, 8 GB    Low                     Validate conservative
  RAM                                             fallback

  GTX 1650 Ti 4 GB, 16 GB Balanced                Primary target
  RAM                                             

  RTX 3060 12 GB, 32 GB   High if benchmark       Secondary validation
  RAM                     supports it             

  Dedicated GPU without   Based on combined       Validate software
  compatible encoder      resources               fallback

  Unknown GPU/VRAM        Conservative profile    Validate detection
                                                  resilience
  -----------------------------------------------------------------------

The profile is an expected result, not a hardcoded rule. The final
selection must consider CPU, available RAM, GPU, VRAM, FFmpeg
capabilities, and measured performance.

# 10. Initial Diagnostic Commands for the Primary Laptop

Run these commands on the personal laptop, not only on the office PC.

## 10.1 Check GPU

``` powershell
nvidia-smi
```

## 10.2 Check FFmpeg encoders

``` powershell
ffmpeg -hide_banner -encoders | findstr /i "nvenc qsv amf"
```

## 10.3 Check NVIDIA hardware decoders

``` powershell
ffmpeg -hide_banner -decoders | findstr /i "cuvid"
```

## 10.4 Check hardware acceleration methods

``` powershell
ffmpeg -hide_banner -hwaccels
```

## 10.5 Check CUDA-related filters

``` powershell
ffmpeg -hide_banner -filters | findstr /i "cuda"
```

## 10.6 Test H.264 NVENC

``` powershell
$test = Join-Path $env:TEMP "clipper_nvenc_test.mp4"

ffmpeg -hide_banner -y `
  -f lavfi -i "testsrc2=size=1280x720:rate=30" `
  -t 5 -an `
  -c:v h264_nvenc `
  -preset p3 `
  -pix_fmt yuv420p `
  $test

Write-Host "Exit code: $LASTEXITCODE"
```

## 10.7 Test CUDA decoding

Replace the sample path with a real video file:

``` powershell
ffmpeg -hide_banner `
  -hwaccel cuda `
  -hwaccel_output_format cuda `
  -i "D:\Video\sample.mp4" `
  -an -f null NUL
```

A successful capability listing is not sufficient. The actual smoke test
must succeed before the capability is enabled in the application.

# 11. Project Execution Checklist

Use this checklist to track delivery. A checked item means the work has
been implemented and verified, not merely discussed.

-   [ ] Phase 0 --- Baseline Audit and Performance Profiling
-   [ ] Phase 1 --- Timeline and State Synchronization
-   [ ] Phase 2 --- Video Player and Preview Lifecycle
-   [ ] Phase 3 --- Timeline Effects and Live Compositing
-   [ ] Phase 4 --- Rust Backend and Motion Rendering
-   [ ] Phase 5 --- Automatic Hardware Detection
-   [ ] Phase 6 --- FFmpeg Hardware Acceleration
-   [ ] Phase 7 --- Proxy, Thumbnail, and Cache Management
-   [ ] Phase 8 --- Benchmark, Regression, and Release Validation

# 12. Final Engineering Principle

Clipper must be optimized incrementally.

The project must preserve existing functionality, editing semantics,
data compatibility, and final export behavior.

The coding agent must identify the actual bottleneck before changing
code, make the smallest safe patch, test the result, and report what was
preserved.

**The objective is not to make Clipper fast on one powerful computer.
The objective is to make Clipper responsive and reliable across
different hardware configurations through measured, adaptive, and
maintainable optimization.**

# 13. Global UI Responsiveness and Interaction Feedback

**Priority:** P0\
**Applies to:** Every actionable component, user-triggered operation,
keyboard shortcut, and background task that affects the user's work.\
**Purpose:** Make the editor responsive and ensure users always know
whether an action is accepted, running, waiting, completed, failed, or
cancelled.

> **MANDATORY:** No user-triggered operation may fail silently. Every
> actionable component must acknowledge input, show its current state,
> and communicate the outcome. Every long-running background task must
> explain what it is doing and why it is taking time when the cause can
> be determined.

## 13.1 Application-wide coverage

The coding agent must audit the actual application and create an
inventory of every actionable component. The following list is a minimum
scope, not a complete substitute for repository inspection.

  --------------------------------------------------------------------------------
  Component / interaction   Required behavior
  ------------------------- ------------------------------------------------------
  Buttons and icon buttons  Immediate press feedback, busy state,
                            duplicate-trigger protection, success/error result

  Dropdowns and menus       Immediate open/selection response, selected state,
                            action failure feedback

  Sliders and numeric       Immediate local value update, validation, save/preview
  fields                    status where applicable

  Toggles and checkboxes    Immediate visual response; if persistence fails,
                            explain failure and reconcile the displayed state

  Timeline clips and tracks Immediate selection/drag feedback, pending-save
                            status, conflict/error feedback

  Play, pause, stop, seek   Immediate control-state response, seek/playback
                            failure feedback

  Import media              Per-file and overall progress, current stage,
                            completion/failure details

  Export and render         Progress when measurable, current stage, elapsed time,
                            cancellation, completion/failure

  Bake and preview          Explicit
  generation                queue/running/waiting/preparing/rendering/finalizing
                            states, progress, elapsed time and reason for delays

  Motion Preview            Loading state, stage, generation identity,
                            latest-result confirmation, retryable error

  AI operations             Request/processing state, timeout, failure reason,
                            retry where safe

  Effects and filters       Immediate parameter response, preview-refresh state,
                            render error

  Text/caption editing      Immediate local edit, save status, validation and
                            persistence errors

  Project open/save         Loading/saving state, completion state, recoverable
                            error

  Delete/rename/duplicate   Immediate acknowledgement, confirmation for
                            destructive actions, result notice

  Dialogs and panels        Immediate open/close response; asynchronous panel data
                            has its own loading/error state

  Keyboard shortcuts        Same feedback and safeguards as the equivalent UI
                            action

  Drag-and-drop             Drag target feedback, acceptance/rejection, import and
                            processing status

  Background tasks          Persistent task status visible without blocking the
                            editor
  --------------------------------------------------------------------------------

A component that only changes local UI state may not need a spinner. It
must still respond immediately and display the changed state. Loading
indicators are required when the operation actually takes time or waits
for asynchronous work.

## 13.2 Standard interaction state model

All asynchronous operations must expose a state model equivalent to this
table. Existing state-management architecture may be reused.

  ----------------------------------------------------------------------
  State                 Meaning               Required feedback
  --------------------- --------------------- --------------------------
  Idle                  No operation is       Normal component state
                        active                

  Hover / Focus         Pointer or keyboard   Visible focus/hover
                        focus                 treatment

  Pressed               User activated the    Immediate
                        control               pressed/ripple/selection
                                              response

  Queued                Accepted but waiting  "Menunggu antrean" and
                        for a worker/resource queue position if
                                              available

  Preparing             Inputs, metadata, or  Stage label and
                        render graph are      indeterminate progress if
                        being prepared        no measurable percentage
                                              exists

  Running               Work is actively      Spinner or measurable
                        executing             progress

  Waiting for resource  Waiting for decoder,  Name the resource when
                        GPU, CPU slot, file   known; do not label it
                        lock, or another      Idle
                        dependency            

  Progress              Backend reports       Progress bar and stage;
                        measurable progress   percentage only when
                                              grounded in measurements

  Finalizing            Encoding, flushing,   "Menyelesaikan hasil..."
                        validating, or        
                        publishing output     

  Success               Operation completed   Confirmation and updated
                        and output is usable  UI

  Warning               Operation completed   Explain the limitation and
                        with a limitation     its impact

  Error                 Operation failed      Clear reason, affected
                                              item, and recovery action

  Cancelled             User/system cancelled Cancellation confirmation;
                        operation             do not show success

  Disabled              Action cannot         Disabled appearance and
                        currently run         reason where useful
  ----------------------------------------------------------------------

Do not display a fake percentage. If the backend cannot calculate
reliable progress, show an indeterminate spinner with the current stage
and elapsed time.

## 13.3 Universal interaction flowchart

``` mermaid
flowchart TD
    A["User activates component or shortcut"] --> B["Validate action and current state"]
    B --> C{"Action allowed?"}
    C -- "No" --> D["Show validation or disabled reason"]
    C -- "Yes" --> E["Acknowledge input immediately"]
    E --> F["Update local UI state"]
    F --> G{"Requires asynchronous work?"}
    G -- "No" --> H["Complete local interaction"]
    G -- "Yes" --> I["Set task and component state"]
    I --> J["Run work asynchronously"]
    J --> K["Receive progress / stage events"]
    K --> L{"Task terminal state?"}
    L -- "No" --> K
    L -- "Success" --> M["Update UI and confirm success"]
    L -- "Warning" --> N["Show limitation and consequence"]
    L -- "Failure" --> O["Show reason and recovery action"]
    L -- "Cancelled" --> P["Confirm cancellation"]
    H --> Q["Return control to normal state"]
    M --> Q
    N --> Q
    O --> Q
    P --> Q
```

## 13.4 Immediate responsiveness requirements

1.  Acknowledge user input before waiting for disk, network, FFmpeg, AI,
    or other expensive work.
2.  Update local state immediately when safe.
3.  Run expensive work asynchronously. Never block Flutter's UI isolate.
4.  Keep unrelated editor controls interactive while a background
    operation runs.
5.  Disable only the control or conflicting operation that must not be
    triggered again.
6.  Provide cancellation for long-running work where cancellation is
    safe.
7.  Prevent duplicate submissions, duplicate exports, and duplicate bake
    jobs unless parallel jobs are explicitly supported.
8.  Do not report success until the operation actually succeeds.
9.  Do not silently revert a control after a failed save. Explain the
    failure and reconcile local/server state.
10. Make error information available after transient snackbars
    disappear, through a task panel or notification history.

Initial targets:

-   Local press/selection feedback: within one rendered UI frame where
    practical.
-   Simple local value update: target approximately 100 ms or less,
    where no render is required.
-   UI must not freeze while FFmpeg or Rust background work executes.
-   Loading state must appear promptly after an asynchronous action is
    accepted.
-   A long-running task must remain discoverable even when its
    initiating panel is closed.

These are targets for measurement, not guarantees for all hardware or
workloads.

## 13.5 Component feedback patterns

### A. Button that starts an asynchronous operation

Expected sequence:

``` text
Idle
  -> Pressed
  -> Loading ("Membuat preview...")
  -> Success ("Preview diperbarui")
  OR Error ("Preview gagal dibuat: ...")
```

Requirements:

-   Disable repeated activation of the same non-parallel operation.
-   Keep the button's layout stable while its label/spinner changes.
-   Restore the control after success, failure, or cancellation.
-   If the operation can be retried, provide a retry action.
-   If the operation is cancellable, expose a cancel action.

### B. Slider or numeric parameter

Expected sequence:

``` text
User changes value
  -> Update local value immediately
  -> Update cheap Live Preview path if applicable
  -> Mark persistence as pending
  -> Debounce and save
  -> Show saved / save failed
  -> Schedule expensive preview bake only when required
```

Do not run a full FFmpeg bake for every pointer movement if the current
architecture can provide a lightweight live preview. If a bake is
necessary, coalesce obsolete requests and ensure only the newest valid
result is published.

### C. Toggle or checkbox

-   Reflect the new local value immediately if optimistic updates are
    safe.
-   If persistence fails, show the error and either restore the last
    confirmed value or mark the value as unsaved.
-   Never leave the control displaying a value that the application
    silently failed to persist.

### D. Timeline drag and scrub

-   Show the dragged/selected state immediately.
-   Keep playhead movement visually responsive.
-   Throttle expensive decoder seeks while dragging.
-   Perform the final precise seek after drag completion.
-   Show save-pending state separately from preview-render state.
-   Do not make the entire timeline disabled because one background bake
    is running.

### E. Panels and asynchronous content

Opening a panel must feel immediate. If its content requires a request
or render, show a local loading placeholder inside that panel. Failure
in one panel must not blank or lock the whole editor.

## 13.6 Loading, progress, and error presentation rules

-   Use inline indicators for component-specific work.
-   Use a persistent task panel or task list for long-running jobs.
-   Use a short toast/snackbar for concise success or failure
    acknowledgement.
-   Keep detailed error information in a persistent detail view or log
    panel.
-   Display a progress bar only when progress data is meaningful.
-   Use an indeterminate spinner for unknown-duration stages.
-   Display elapsed time for long-running jobs.
-   Display estimated remaining time only when a reliable estimate
    exists.
-   Explain whether the task is queued, actively processing, waiting for
    a resource, or finalizing.
-   Do not use "Idle" to describe a task that is queued, waiting, or
    running.
-   Never leave a loading indicator spinning forever without a timeout,
    heartbeat, failure state, or explicit explanation.

## 13.7 Error message contract

Every user-visible error should answer as many of these questions as the
application can determine:

1.  **What failed?** Example: "Bake Motion gagal."
2.  **Which item was affected?** Example: clip name or task ID.
3.  **At what stage?** Example: "FFmpeg encode" or "Membuat person
    matte."
4.  **Why did it fail?** Human-readable reason where known.
5.  **What remains safe?** Example: "Preview terakhir tetap tersedia."
6.  **What can the user do?** Retry, cancel, select software fallback,
    free disk space, or inspect details.
7.  **Where can details be found?** Task details/log reference.

Do not show raw stack traces, command secrets, or internal paths as the
only user-facing explanation. Preserve technical detail in diagnostic
logs.

Example:

``` text
Bake gagal
Clip: Podcast Intro
Tahap: FFmpeg encoding
Penyebab: Encoder NVENC gagal diinisialisasi.
Dampak: Preview baru tidak dibuat. Preview terakhir tetap tersedia.
Tindakan: Coba ulang dengan encoder CPU.
[Detail] [Coba Lagi]
```

Only show a cause if it is supported by an actual error or diagnostic
result. If the cause is unknown, say "Penyebab belum dapat dipastikan"
and provide diagnostic details rather than guessing.

------------------------------------------------------------------------

# 14. Background Task and Bake Status Transparency

**Priority:** P0\
**Purpose:** Make long-running tasks understandable and distinguish slow
work from stuck work.

The screenshot supplied for this PRD shows a task card labelled **"Bake
Idle"** with a 66% indicator, while its detail line says **"Bake FFmpeg
80%"**. This is ambiguous: the user cannot tell whether the task is
idle, actively processing, queued, or stuck. The percentages may refer
to different stages, but the current presentation does not explain that
distinction.

This is a UI/observability defect to investigate. The screenshot alone
does not prove the underlying FFmpeg job is stuck or establish its
actual cause.

## 14.1 Replace ambiguous task labels with explicit lifecycle states

Use explicit states such as:

  -----------------------------------------------------------------------
  Internal task state     Suggested user-facing   Meaning
                          label                   
  ----------------------- ----------------------- -----------------------
  Created                 Menyiapkan bake         Task has been created

  Queued                  Menunggu antrean        Waiting for a worker
                                                  slot

  WaitingForResource      Menunggu resource       Waiting for a known
                                                  resource or dependency

  Preparing               Menyiapkan data         Building inputs/filter
                                                  graph/cache keys

  Rendering               Bake berjalan           FFmpeg or media
                                                  processing is active

  Encoding                Encoding video          Encoder is processing
                                                  frames

  Finalizing              Menyelesaikan hasil     Flushing, muxing,
                                                  validating, or
                                                  publishing output

  Completed               Bake selesai            Output is ready

  Failed                  Bake gagal              Operation failed

  Cancelled               Bake dibatalkan         Operation was cancelled

  Stalled                 Proses tidak            No meaningful
                          menunjukkan progres     progress/heartbeat
                                                  within a defined
                                                  threshold; requires
                                                  investigation
  -----------------------------------------------------------------------

**Do not use "Idle" as a progress state.** Idle should mean that no task
is active. If a task is waiting, label it as queued or waiting. If
FFmpeg is running, label it as rendering or encoding.

## 14.2 Required task information

Every long-running bake/render task should expose:

  -----------------------------------------------------------------------
  Field                   Required                Notes
  ----------------------- ----------------------- -----------------------
  Task ID                 Yes                     Stable identifier for
                                                  logs and UI

  Task name               Yes                     e.g. Bake Motion, Bake
                                                  Preview, Export

  Target clip/project     When applicable         Identify affected
                                                  content

  Lifecycle state         Yes                     Queued, preparing,
                                                  rendering, finalizing,
                                                  etc.

  Current stage           Yes                     Human-readable
                                                  operation

  Overall progress        When measurable         Must be calculated from
                                                  stage weights or
                                                  reliable overall
                                                  progress

  Stage progress          When measurable         e.g. FFmpeg encode 80%

  Elapsed time            Yes for long jobs       Monotonic elapsed
                                                  duration

  Estimated remaining     Only when reliable      Must not invent a
  time                                            countdown

  Queue position          When queued             Position and/or number
                                                  of jobs ahead

  Wait reason             When waiting            Worker slot, file lock,
                                                  resource pressure,
                                                  etc., if known

  Last heartbeat          Internal required       Detect stalled workers

  Error code/details      On failure              Safe user summary plus
                                                  technical detail

  Cancel capability       Yes/No                  Reflect actual backend
                                                  support
  -----------------------------------------------------------------------

## 14.3 Task status flowchart

``` mermaid
stateDiagram-v2
    [*] --> Created
    Created --> Queued
    Queued --> Preparing
    Queued --> WaitingForResource
    WaitingForResource --> Preparing
    Preparing --> Rendering
    Rendering --> Encoding
    Encoding --> Rendering: Next render stage
    Rendering --> Finalizing
    Encoding --> Finalizing
    Finalizing --> Completed
    Created --> Cancelled
    Queued --> Cancelled
    Preparing --> Cancelled
    Rendering --> Cancelled
    Encoding --> Cancelled
    Finalizing --> Failed
    Created --> Failed
    Queued --> Failed
    Preparing --> Failed
    Rendering --> Failed
    Encoding --> Failed
    Rendering --> Stalled
    Encoding --> Stalled
    Stalled --> Rendering: Heartbeat/progress resumes
    Stalled --> Failed: Timeout or process exit
    Stalled --> Cancelled
    Completed --> [*]
    Failed --> [*]
    Cancelled --> [*]
```

The actual state machine must prohibit invalid transitions and must
treat terminal states as immutable for that task ID.

## 14.4 Bake progress flowchart

``` mermaid
flowchart TD
    A["User triggers Bake"] --> B["Create task ID and immutable input revision"]
    B --> C["Show task immediately in task panel"]
    C --> D{"Worker slot available?"}
    D -- "No" --> E["State = Queued / Waiting"]
    E --> F["Show queue position and wait reason if known"]
    F --> D
    D -- "Yes" --> G["State = Preparing"]
    G --> H["Prepare inputs, filters, cache, temp output"]
    H --> I{"Preparation successful?"}
    I -- "No" --> X["State = Failed; explain stage and reason"]
    I -- "Yes" --> J["State = Rendering / Encoding"]
    J --> K["Read FFmpeg progress and process heartbeat"]
    K --> L{"Progress or heartbeat received?"}
    L -- "No" --> M["Check process status and stall threshold"]
    M --> N{"Process alive and expected to be working?"}
    N -- "Yes" --> O["Show no measurable progress; do not invent percent"]
    O --> K
    N -- "No" --> X
    L -- "Yes" --> P["Update stage progress and elapsed time"]
    P --> Q{"FFmpeg process succeeded?"}
    Q -- "No" --> X
    Q -- "Yes" --> R["State = Finalizing"]
    R --> S["Validate output and publish atomically"]
    S --> T{"Output valid?"}
    T -- "No" --> X
    T -- "Yes" --> U["State = Completed; show output"]
```

## 14.5 Progress calculation rules

Progress values must have a defined meaning.

-   **Stage progress:** progress within the current stage, such as
    FFmpeg encoding.
-   **Overall progress:** weighted progress across all known stages.
-   **Queue position:** not a percentage.
-   **Elapsed time:** time since task execution began, with queue wait
    optionally reported separately.
-   **ETA:** estimated remaining time derived from observed progress and
    a stable workload estimate.

Example task display:

``` text
Bake Motion                         [Cancel]
Status: Encoding video
Overall: 66%
Current stage: FFmpeg encode 80%
Elapsed: 00:42
Estimated remaining: 00:18
Detail: Processing frames for the preview output.
```

This example illustrates the intended distinction between overall
progress and stage progress. The numbers are illustrative and must come
from actual task telemetry.

If stage weights are known, overall progress can be calculated:

``` text
overall_progress =
    completed_stage_weights
    + current_stage_weight * current_stage_progress
```

Weights must be based on measured or configured stage expectations, not
guessed arbitrarily. If weights are not reliable, show stage progress
only and label it clearly.

Do not average unrelated percentages. For example, do not display "66%"
beside "FFmpeg 80%" without identifying one as overall and the other as
current-stage progress.

## 14.6 Detecting a slow or stalled bake

A task taking a long time is not automatically stuck. The system must
distinguish:

-   **Queued:** no worker is available yet.
-   **Waiting:** a resource or dependency is unavailable.
-   **Slow but active:** FFmpeg process is alive and progress/heartbeat
    continues, even if progress increments slowly.
-   **No measurable progress:** FFmpeg is active but does not expose a
    meaningful percentage for the current operation.
-   **Stalled:** no progress or heartbeat within a configured threshold
    and the process is not demonstrably making expected progress.
-   **Failed:** process exited with an error or output validation
    failed.

Use multiple signals:

1.  Process existence and exit status.
2.  FFmpeg progress events, where available.
3.  Last progress timestamp.
4.  Last heartbeat timestamp from the task worker.
5.  Stage-specific expected behavior.
6.  CPU/GPU activity only as supporting diagnostics, not proof of
    progress.
7.  Output file size or timestamp only as supporting diagnostics, not
    sole proof.
8.  Timeout policy appropriate to the operation and media size.

A quiet FFmpeg filter stage may not produce frequent progress events. Do
not mark it stalled solely because the percentage has not changed for a
short interval.

## 14.7 Explaining why a bake is taking a long time

When a task exceeds a configurable duration or expected stage time, show
a contextual explanation based on actual telemetry.

  ---------------------------------------------------------------------
  Detected condition                 Suggested user-facing explanation
  ---------------------------------- ----------------------------------
  Queue is occupied                  "Bake menunggu antrean. Ada 2
                                     pekerjaan di depan."

  Waiting for decoder                "Menunggu decoder video tersedia."

  Preparing a complex filter graph   "Menyiapkan rangkaian efek dan
                                     compositing."

  Software encoding selected         "Encoding menggunakan CPU karena
                                     encoder GPU tidak tersedia atau
                                     gagal diuji."

  GPU encoder active                 "Encoding menggunakan NVIDIA
                                     NVENC."

  Face tracking active               "Menganalisis pergerakan wajah
                                     pada rentang video."

  Person matte active                "Membuat mask subjek untuk layer
                                     di belakang objek."

  Cache miss                         "Data preview belum tersedia di
                                     cache, sehingga perlu diproses
                                     ulang."

  Source is high resolution          "Memproses sumber video beresolusi
                                     tinggi."

  Disk space low                     "Ruang penyimpanan sementara
                                     hampir habis."

  FFmpeg still active, no reliable   "FFmpeg masih bekerja pada tahap
  percentage                         ini. Persentase belum dapat
                                     dihitung."

  No heartbeat / process             "Proses tidak memberikan respons.
  unresponsive                       Sistem sedang memeriksa apakah
                                     pekerjaan masih berjalan."

  Cause unknown                      "Proses lebih lama dari biasanya.
                                     Penyebab belum dapat dipastikan;
                                     lihat detail diagnostik."
  ---------------------------------------------------------------------

Only show a reason if the application has evidence for it. Never tell
the user "GPU penuh", "CPU overload", or "disk lambat" based only on
elapsed time.

## 14.8 Long-running task notification thresholds

Implement configurable thresholds per operation class, not one universal
timeout.

At minimum:

-   Show elapsed time for long-running tasks.
-   After a configurable warning threshold, show "Proses lebih lama dari
    biasanya" with the current stage.
-   If progress is still advancing, classify as slow but active, not
    stalled.
-   If progress is unavailable but heartbeat/process status is healthy,
    explain that the stage has no measurable percentage.
-   If heartbeat is absent beyond a stage-specific threshold, enter a
    diagnostic/stalled-check state.
-   If a hard timeout is reached, terminate or recover only according to
    a safe cancellation policy and report the result.

Thresholds must be configurable and tuned from real baseline
measurements. Do not hardcode a short timeout that could kill legitimate
4K or complex motion renders.

## 14.9 FFmpeg progress reporting

Where supported by the installed FFmpeg version and process integration,
use FFmpeg's machine-readable progress output rather than parsing
human-oriented console text.

Illustrative command pattern:

``` powershell
ffmpeg -hide_banner -nostats `
  -progress pipe:1 `
  -i "input.mp4" `
  -c:v h264_nvenc `
  -pix_fmt yuv420p `
  "output.mp4"
```

The Rust process manager should:

1.  Read progress output asynchronously.
2.  Parse key/value records such as `out_time_us`, `out_time_ms`,
    `speed`, and `progress`.
3.  Derive stage progress only when the relevant duration is known and
    the output timestamps are meaningful.
4.  Emit heartbeat events even when percentage does not change, if the
    process is confirmed alive.
5.  Capture stderr separately for diagnostics.
6.  Continue draining stdout and stderr to avoid pipe deadlocks.
7.  Check process exit status.
8.  Validate the output before publishing it.
9.  Support cancellation and child-process cleanup.
10. Avoid blocking the Tokio runtime with synchronous reads.

FFmpeg's `out_time_*` values describe media time processed, not
necessarily wall-clock completion percentage for every filter graph.
Complex filters, variable frame rate, multi-input graphs, unknown
durations, and final muxing can make percentage or ETA inaccurate. In
those cases, display stage and elapsed time, not a fabricated
percentage.

### Illustrative Rust progress parsing pattern

``` rust
fn parse_progress_value(line: &str) -> Option<(&str, &str)> {
    let (key, value) = line.trim().split_once('=')?;
    Some((key, value))
}

// Integration requirements for the actual Tokio process runner:
// - Read stdout progress asynchronously.
// - Read stderr concurrently.
// - Accumulate key/value fields until a `progress=continue` or
//   `progress=end` record is received.
// - Convert known timestamps to stage progress only when duration
//   and filter-graph semantics make that calculation valid.
// - Emit TaskProgress events to the existing task/event channel.
// - Always inspect child exit status and validate output.
```

This is a parsing illustration, not a complete process manager. The
coding agent must inspect the existing FFmpeg command builder and task
system before implementing it.

## 14.10 Task event contract between Rust and Flutter

Use the existing IPC/event mechanism if one already exists. Do not
introduce a second competing task system.

A task event should carry a stable schema equivalent to:

``` json
{
  "task_id": "bake_123",
  "task_type": "motion_bake",
  "target_id": "clip_456",
  "state": "encoding",
  "stage": "ffmpeg_encode",
  "stage_label": "Encoding video",
  "overall_progress": 0.66,
  "stage_progress": 0.80,
  "elapsed_ms": 42000,
  "eta_ms": 18000,
  "queue_position": null,
  "wait_reason": null,
  "message": "Processing preview frames",
  "error_code": null,
  "error_message": null,
  "can_cancel": true,
  "event_sequence": 17
}
```

All values are illustrative. The production schema must define optional
fields, units, monotonic sequence/version semantics, serialization
compatibility, and terminal-state behavior.

Requirements:

-   `task_id` remains stable for the task lifecycle.
-   Events for one task are ordered or carry a monotonic sequence
    number.
-   Flutter ignores stale events.
-   Unknown optional fields do not crash older clients.
-   Terminal states cannot be overwritten by delayed progress events.
-   A task must not be reported completed before output validation and
    publication succeed.
-   Sensitive file paths and internal command arguments must not be
    exposed in ordinary UI.

## 14.11 Example task card for the supplied Bake UI

The existing task card can retain its compact visual style, but its
state must become explicit.

**Running example:**

``` text
Bake Motion                       [Cancel]
Encoding video                         66%
Overall progress                    66%
FFmpeg encode                       80%
Elapsed                              00:42
Estimated remaining                  00:18
Processing preview frames...
```

**Queued example:**

``` text
Bake Motion
Menunggu antrean
Posisi antrean: 2
Pekerjaan aktif sedang menggunakan worker render.
Elapsed waiting: 00:12
```

**Slow but active example:**

``` text
Bake Motion
Masih memproses
Tahap: Person Matte
Elapsed: 02:14
Progres tahap belum dapat dihitung.
Worker masih aktif. Preview terakhir tetap dapat digunakan.
```

**Stalled-check example:**

``` text
Bake Motion
Memeriksa proses yang tidak merespons
Tidak ada heartbeat selama 00:30.
Sistem sedang memeriksa proses FFmpeg.
[Detail]
```

**Failure example:**

``` text
Bake gagal
Tahap: FFmpeg encoding
Penyebab: Encoder NVENC gagal diinisialisasi.
Preview terakhir tetap tersedia.
[Coba dengan CPU] [Detail]
```

These are content examples. The actual status, duration, percentages,
and cause must come from task telemetry.

## 14.12 Acceptance criteria for task transparency

-   No active task is labelled "Idle".
-   Queue waiting is distinguishable from active processing.
-   Overall progress and stage progress are clearly labelled.
-   Percentages are grounded in real progress data.
-   Elapsed time is visible for long tasks.
-   ETA is hidden when unreliable.
-   The user can identify the current stage.
-   Slow-but-active tasks are not incorrectly reported as stalled.
-   Stalled tasks are detected using heartbeat/process evidence and
    stage-specific thresholds.
-   Failure messages explain the failed stage and known cause.
-   The last valid preview remains available after a failed new bake.
-   Cancel actions reflect actual backend cancellation support.
-   Task events cannot regress due to out-of-order updates.
-   Closing the initiating panel does not erase task visibility.

------------------------------------------------------------------------

# 15. Required QA Matrix for UI Feedback and Background Tasks

Every phase that changes UI, asynchronous work, rendering, or
persistence must include relevant tests from this matrix.

  ---------------------------------------------------------------------
  Test case                          Expected result
  ---------------------------------- ----------------------------------
  Click a normal button              Immediate press response

  Trigger a slow action              Loading indicator appears promptly

  Click the same action repeatedly   Duplicate job prevented or
                                     explicitly supported

  Operation succeeds                 Success state shown; control
                                     returns to normal

  Operation fails                    Error shown with actionable
                                     recovery

  Operation is cancelled             Cancelled state shown; not
                                     reported as success

  Backend never responds             Timeout/heartbeat policy exposes a
                                     visible state

  Panel closes during task           Task continues or cancels
                                     according to policy; status
                                     remains discoverable

  Slider changes rapidly             UI remains responsive; updates are
                                     coalesced safely

  Save fails                         Unsaved state is visible; no
                                     silent data loss

  Bake waits for worker              Shows queued/waiting, not Idle

  FFmpeg is actively encoding        Shows encoding stage and
                                     measurable progress if valid

  FFmpeg has no measurable progress  Shows stage and elapsed time
                                     without fake percentage

  FFmpeg exits with error            Shows failure stage and safe error
                                     explanation

  FFmpeg succeeds but output invalid Task fails validation; output is
                                     not published as successful

  Older task event arrives late      UI ignores stale event

  GPU encoder fails                  Safe CPU fallback offered or
                                     applied according to policy

  Application closes during task     Existing lifecycle policy handles
                                     cancellation/recovery and avoids
                                     orphaned processes
  ---------------------------------------------------------------------

## 15.1 Required completion report additions

For every relevant phase, the coding agent must additionally report:

-   Number and categories of actionable components audited.
-   Components given loading/progress/error feedback.
-   Components intentionally left without a spinner and why.
-   Long-running task states implemented.
-   FFmpeg progress source and limitations.
-   How queue wait, active work, slow work, stalled work, and failure
    are distinguished.
-   Tests for duplicate triggers, cancellation, timeout, and
    out-of-order events.
-   Screenshot or recording of representative success, loading, waiting,
    and failure states.

# 16. Final Engineering Principle

Clipper must be optimized incrementally.

The project must preserve existing functionality, editing semantics,
data compatibility, and final export behavior.

Every user-triggered action must be responsive and observable. Every
long-running task must explain its actual state. A slow operation must
not appear idle, a failed operation must not disappear silently, and a
percentage must never imply progress that the backend cannot prove.

The coding agent must identify the actual bottleneck before changing
code, make the smallest safe patch, test the result, and report what was
preserved.

**The objective is not only to make Clipper fast. The objective is to
make Clipper responsive, reliable, transparent, and predictable across
different hardware configurations.**

# 17. Mandatory Repository-Wide Discovery and Evidence Gate

**Priority:** P0\
**Gate type:** Mandatory before code modification\
**Purpose:** Require the coding agent to understand the real repository
and its existing architecture before proposing or applying changes.

> **NON-NEGOTIABLE RULE:** The coding agent must not begin optimization
> by editing the first file that appears slow. It must first inspect the
> repository, trace the complete execution path, identify ownership and
> dependencies, establish a baseline, and present evidence. A code
> excerpt, filename, previous conversation, or assumption is not a
> substitute for inspecting the current source.

## 17.1 Evidence hierarchy

Use this evidence order:

1.  Current repository source code and configuration.
2.  Reproducible runtime behavior and logs from the current build.
3.  Automated test results and benchmark output.
4.  Existing architecture documentation that matches the current code.
5.  User-provided screenshots, recordings, and diagnostic outputs.
6.  Prior discussion and supplied snippets, treated as clues to verify.
7.  General engineering assumptions, clearly labelled as hypotheses.

When evidence conflicts, investigate the conflict. Do not silently
select the explanation that is easiest to implement.

Every finding must be labelled as one of:

-   **Verified:** directly confirmed by source, runtime evidence, or a
    reproducible test.
-   **Observed:** visible in a screenshot, recording, or user report,
    but not yet traced to a root cause.
-   **Hypothesis:** plausible explanation that still needs verification.
-   **Unknown:** insufficient evidence is available.
-   **Not applicable:** the current repository does not contain the
    relevant capability.

Do not present a hypothesis as a root cause.

## 17.2 Repository safety before inspection

Before running commands or modifying files:

1.  Confirm the repository root.
2.  Record the current branch and commit.
3.  Run `git status --short`.
4.  Identify uncommitted user changes.
5.  Do not discard, reset, clean, overwrite, or reformat unrelated user
    work.
6.  Do not change branches without authorization.
7.  Do not upgrade dependencies as part of an audit.
8.  Do not run destructive cleanup commands.
9.  Record the current build configuration and toolchain versions.
10. If the working tree contains uncommitted changes, preserve them and
    clearly separate them from the optimization patch.

Suggested Windows PowerShell inspection commands:

``` powershell
Get-Location
git status --short
git branch --show-current
git rev-parse HEAD
git log -5 --oneline
Get-ChildItem -Force
```

These commands are examples. Adapt them if the repository uses a
different source-control system or workspace structure.

## 17.3 Repository inventory

The agent must inventory the entire relevant repository, not only the
files named in the earlier discussion.

At minimum, inspect:

-   Flutter application entry points.
-   Screens and editor panels.
-   Widgets and custom painters.
-   State-management providers/controllers/notifiers.
-   Models and serialization.
-   Timeline and clip manipulation.
-   Preview and player components.
-   Motion and effects modules.
-   Media import and export.
-   Rust workspace and crates.
-   Flutter-to-Rust integration mechanism.
-   FFmpeg command construction and process management.
-   Background task queue and event transport.
-   Cache and temporary-file management.
-   Project persistence and migration.
-   Tests, fixtures, scripts, build configuration, and CI.
-   Logging and crash reporting.
-   Platform-specific Windows code.

Do not assume the integration mechanism is FFI, a local HTTP API, a
subprocess, or a plugin. Determine the actual mechanism from the source.

Suggested discovery commands:

``` powershell
# Flutter / Dart files
Get-ChildItem -Recurse -File -Include *.dart

# Rust files
Get-ChildItem -Recurse -File -Include *.rs

# Project and build configuration
Get-ChildItem -Recurse -File -Include pubspec.yaml,Cargo.toml,Cargo.lock,build.rs,*.yaml,*.yml

# Search important operations
rg -n "FFmpeg|ffmpeg|Process\.start|Command::new|spawn\(|Future|Stream|notifyListeners|setState|ref\.watch|ref\.read" .
```

The agent must avoid scanning generated build directories unnecessarily.
Exclude directories such as build outputs, target outputs, caches, and
vendor folders unless they are specifically relevant.

## 17.4 Required architecture maps

Before implementation, create the following maps using actual source
references.

### A. Application module map

For every important module, record:

  Field                 Required information
  --------------------- ---------------------------------------------
  Module/file           Exact repository path
  Responsibility        What the module actually owns
  Public entry points   Functions, classes, commands, routes
  Dependencies          Important upstream/downstream modules
  State ownership       Which layer owns mutable state
  Async behavior        Futures, streams, tasks, workers, processes
  Tests                 Existing tests and coverage gaps
  Risk                  Low, medium, high, or critical
  Evidence              Source location or test/log reference

### B. User-action-to-output flow map

Trace at least these operations end to end:

1.  User changes a timeline parameter.
2.  User moves the playhead.
3.  User applies or changes an effect.
4.  User changes text or caption.
5.  User requests Live Preview.
6.  User requests Motion Preview.
7.  User starts Bake.
8.  User starts final Export.
9.  User imports media.
10. User saves or reopens a project.
11. User cancels a long-running task.
12. User encounters a render or save failure.

For each action, map:

``` text
UI control
  -> event handler
  -> state owner/provider/controller
  -> validation and local state update
  -> application service
  -> Flutter/Rust bridge (actual implementation)
  -> Rust task or media function
  -> FFmpeg command/process (if applicable)
  -> progress/error event transport
  -> Flutter status update
  -> output validation/publication
  -> player/UI refresh
```

This is a conceptual trace template. Remove or adapt stages that do not
exist in the actual application. Never invent missing layers.

### C. State ownership map

Identify:

-   Source of truth for project data.
-   Source of truth for transient UI state.
-   Source of truth for task state.
-   Source of truth for preview identity.
-   Source of truth for hardware profile.
-   State persisted to disk.
-   State reconstructed at startup.
-   State derived from other state.

Highlight duplicate state, stale snapshots, circular updates, and
unclear ownership.

### D. Dependency and invalidation map

For every cached or derived result, document:

-   Input dependencies.
-   Fingerprint or revision strategy.
-   Invalidation trigger.
-   Whether it is safe to reuse across sessions.
-   Whether it depends on hardware or encoder settings.
-   Whether it is safe to delete while a task is active.

### E. Process and resource map

Document every process the application can start:

-   FFmpeg.
-   FFprobe.
-   AI/model processes.
-   Helper executables.
-   Worker processes.
-   Other subprocesses.

For each process, identify its owner, lifecycle, concurrency limit,
cancellation mechanism, stdout/stderr handling, timeout, and cleanup
behavior.

## 17.5 Mandatory code-reading protocol

For each proposed change, the coding agent must:

1.  Read the complete target file.
2.  Read the complete target function or class.
3.  Read every directly called function that affects behavior.
4.  Search all callers and references.
5.  Inspect related models and serialization.
6.  Inspect state ownership and lifecycle.
7.  Inspect relevant tests.
8.  Inspect the error and cancellation paths.
9.  Identify backward-compatibility requirements.
10. Record exact source locations supporting the diagnosis.

A search result or short snippet is only a pointer. It is not sufficient
evidence for changing a function whose behavior depends on surrounding
code.

## 17.6 Required audit deliverables

Before code changes, the agent must produce:

``` text
docs/performance/
  00_repository_inventory.md
  01_architecture_map.md
  02_user_action_flows.md
  03_state_and_data_ownership.md
  04_ffmpeg_and_process_lifecycle.md
  05_cache_dependency_map.md
  06_performance_baseline.md
  07_risk_register.md
  08_optimization_candidates.md
```

If the repository has a different documentation convention, use its
existing location and naming style. Do not create duplicate
documentation systems.

Each document must distinguish verified facts from hypotheses and
unknowns.

## 17.7 Repository discovery flowchart

``` mermaid
flowchart TD
    A["Open current repository"] --> B["Check branch, commit, and working tree"]
    B --> C["Inventory files, packages, crates, and build tools"]
    C --> D["Map Flutter application modules"]
    D --> E["Map Rust workspace and integration bridge"]
    E --> F["Trace FFmpeg commands and child processes"]
    F --> G["Trace user actions end to end"]
    G --> H["Map state ownership and cache dependencies"]
    H --> I["Inspect tests and runtime evidence"]
    I --> J["Create architecture and risk documents"]
    J --> K{"Are critical flows understood?"}
    K -- "No" --> L["Investigate unknown dependencies"]
    L --> G
    K -- "Yes" --> M["Present audit findings and candidate patches"]
    M --> N{"User authorizes next phase?"}
    N -- "No" --> O["Stop without code changes"]
    N -- "Yes" --> P["Begin only the approved phase"]
```

## 17.8 Audit exit criteria

The audit is not complete until:

-   Relevant source files and modules are inventoried.
-   The actual Flutter/Rust integration mechanism is known.
-   Critical user-action flows are traced.
-   FFmpeg process ownership is known.
-   Task state and progress transport are understood.
-   Cache dependencies are documented.
-   Existing tests and build commands are known.
-   Baseline metrics are reproducible or limitations are documented.
-   Risky areas are identified.
-   Proposed changes are linked to evidence.
-   Unknowns are explicitly listed.
-   No source code has been changed during the discovery-only gate
    unless the user explicitly authorizes an audit instrumentation
    patch.

------------------------------------------------------------------------

# 18. Requirements Traceability and Priority System

Every implementation requirement must have a stable identifier. The
coding agent must reference these identifiers in implementation plans,
pull requests, test reports, and completion reports.

## 18.1 Priority definitions

  -----------------------------------------------------------------------
  Priority                Meaning                 Delivery rule
  ----------------------- ----------------------- -----------------------
  P0                      Critical for            Must be resolved before
                          correctness, data       the affected phase can
                          safety, core            be approved
                          responsiveness, or      
                          release stability       

  P1                      Important optimization  Implement after
                          or reliability          dependencies and P0
                          improvement             requirements

  P2                      Useful improvement with Implement when
                          lower immediate risk    justified by evidence
                                                  and available scope

  P3                      Optional enhancement    Must not distract from
                                                  core reliability
  -----------------------------------------------------------------------

## 18.2 Requirement categories

  Prefix   Category
  -------- ------------------------------------------
  AUD      Repository audit and evidence
  UI       Interaction and UI responsiveness
  STATE    State synchronization and persistence
  PREV     Live Preview and Motion Preview
  TASK     Background task lifecycle and progress
  REND     Rendering and FFmpeg
  HW       Hardware detection and acceleration
  RES      Resource management
  CACHE    Cache, proxy, and temporary files
  MEDIA    Media compatibility and output quality
  SAFE     Cancellation, recovery, and data safety
  DIAG     Logging and diagnostics
  TEST     Testing and benchmark
  REL      Release, feature flags, and rollback
  DOC      Documentation and coding-agent reporting

## 18.3 Minimum traceability table

The following requirements are mandatory. The coding agent must expand
the table with repository-specific requirements after the audit.

  ----------------------------------------------------------------------------
  ID                Requirement          Priority          Verification
  ----------------- -------------------- ----------------- -------------------
  AUD-001           Inspect repository   P0                Audit report
                    and working-tree                       
                    state before editing                   

  AUD-002           Trace critical user  P0                Flow maps
                    actions end to end                     

  AUD-003           Distinguish verified P0                Evidence-labelled
                    facts and hypotheses                   audit

  UI-001            Every actionable     P0                UI tests
                    control responds                       
                    immediately                            

  UI-002            Every asynchronous   P0                Interaction tests
                    action exposes its                     
                    state                                  

  STATE-001         Local edits are not  P0                Timeline/save tests
                    blocked by                             
                    persistence                            

  STATE-002         Older save results   P0                Race-condition
                    cannot overwrite                       tests
                    newer edits                            

  PREV-001          Only the latest      P0                Generation tests
                    valid preview can be                   
                    published                              

  PREV-002          Last valid preview   P0                Failure test
                    remains available on                   
                    failure                                

  TASK-001          Task lifecycle is    P0                Task-state tests
                    explicit and                           
                    observable                             

  TASK-002          No fake progress     P0                Progress validation
                    percentages                            

  TASK-003          Queue, wait, active, P0                State-transition
                    slow, stalled, and                     tests
                    failed states are                      
                    distinct                               

  REND-001          FFmpeg processes are P0                Process lifecycle
                    owned, monitored,                      tests
                    and cleaned up                         

  REND-002          Output is validated  P0                Corrupt-output test
                    before publication                     

  HW-001            Hardware             P0                Smoke tests
                    capabilities are                       
                    tested before                          
                    activation                             

  HW-002            Software fallback    P0                Fallback test
                    remains available                      

  RES-001           Resource pressure    P1                Resource simulation
                    can reduce                             
                    preview/background                     
                    load safely                            

  RES-002           UI and interactive   P0                Stress test
                    editing are                            
                    protected from                         
                    background                             
                    saturation                             

  CACHE-001         Cache keys include   P0                Invalidation tests
                    all relevant                           
                    dependencies                           

  MEDIA-001         Existing final       P0                Output regression
                    export behavior is                     
                    preserved                              

  MEDIA-002         Supported media      P0                Compatibility
                    types are tested                       matrix

  SAFE-001          Cancellation does    P0                Cancellation test
                    not corrupt project                    
                    or output                              

  SAFE-002          Temporary outputs    P0                Atomic publication
                    cannot be mistaken                     test
                    for completed                          
                    outputs                                

  DIAG-001          Tasks expose         P1                Log inspection
                    correlated, bounded                    
                    diagnostic logs                        

  TEST-001          Before/after         P0                Benchmark report
                    performance is                         
                    measured                               
                    consistently                           

  REL-001           Risky optimizations  P1                Feature-flag test
                    can be disabled or                     
                    rolled back                            

  DOC-001           Each phase has an    P0                Review checklist
                    evidence-based                         
                    completion report                      
  ----------------------------------------------------------------------------

------------------------------------------------------------------------

# 19. Resource Management Engine

**Priority:** P0 for architecture and safety; P1 for adaptive
optimization\
**Purpose:** Prevent background rendering, preview, decoding, or AI
tasks from overwhelming the computer.

The application must adapt to the actual device and current workload. A
device's static hardware profile is only the starting point. Runtime
resource pressure must also be considered.

## 19.1 Resource signals

Collect only signals that are available and useful on the current
platform.

  -----------------------------------------------------------------------
  Resource                Measurements            Limitations
  ----------------------- ----------------------- -----------------------
  CPU                     Overall usage, logical  Sampling can be noisy;
                          cores, process usage if usage alone does not
                          available               prove a bottleneck

  RAM                     Total, available,       Memory pressure is more
                          process working set     useful than total RAM
                                                  alone

  GPU                     Utilization, engine     Windows WDDM exposes
                          activity where          multiple GPU engines;
                          available               one percentage may be
                                                  misleading

  VRAM                    Dedicated and shared    Values may be
                          GPU memory where        unavailable or
                          available               approximate

  Disk                    Free space, read/write  Avoid expensive
                          latency where           continuous disk
                          measurable              benchmarks

  FFmpeg                  Active process count,   FFmpeg speed does not
                          encoder, decoder,       always predict final
                          speed, progress         completion time

  Thermal                 Temperature, clock      Do not assume a sensor
                          throttling, power       is available on every
                          limits where exposed    laptop

  Queue                   Pending jobs and job    Queue delay must be
                          priorities              separated from
                                                  processing time
  -----------------------------------------------------------------------

If a metric cannot be collected, represent it as unknown. Never
substitute a guessed value.

## 19.2 Resource monitoring policy

-   Use lightweight sampling.
-   Make sampling intervals configurable.
-   Do not poll hardware so frequently that monitoring itself becomes a
    performance problem.
-   Use a slower interval for ordinary telemetry and event-driven
    updates for task state where possible.
-   Keep telemetry collection off the Flutter UI isolate.
-   Do not require `nvidia-smi` to run the application.
-   Do not require an NVIDIA GPU.
-   Do not treat GPU utilization as a universal measure of video
    pipeline health.
-   Avoid exposing a misleading single "performance score" without
    explaining its basis.

A reasonable starting point is a resource sample every few seconds, with
task events delivered more frequently when actual progress changes. Tune
this from profiling.

## 19.3 Adaptive actions

The Resource Manager may adjust:

-   Draft preview resolution.
-   Draft preview frame rate.
-   Preview render concurrency.
-   Background proxy-generation concurrency.
-   Thumbnail/waveform generation concurrency.
-   AI analysis concurrency.
-   Cache memory budget.
-   Whether to defer low-priority background work.

It must not silently change:

-   Final export resolution.
-   Final export frame rate.
-   User-selected final quality.
-   Source media.
-   Project timeline semantics.
-   Color management or output color space.

If a final export cannot safely proceed because resources are
constrained, explain the condition and allow the user to continue,
pause, or cancel according to the existing product workflow.

## 19.4 Resource pressure levels

Use configurable thresholds and hysteresis. Do not switch profiles every
time a single sample crosses a threshold.

  -----------------------------------------------------------------------
  Level                   Meaning                 Candidate behavior
  ----------------------- ----------------------- -----------------------
  Normal                  Resources are within    Maintain current
                          comfortable operating   preview settings
                          range                   

  Elevated                Sustained pressure is   Reduce low-priority
                          detected                background concurrency

  High                    Sustained pressure      Reduce draft preview
                          threatens               quality or defer
                          responsiveness          nonessential tasks

  Critical                Risk of memory          Stop starting new
                          exhaustion, device      background work;
                          instability, or         protect current project
                          insufficient disk space and show an explanation
  -----------------------------------------------------------------------

The thresholds must be established through target-device tests. Do not
hardcode universal CPU or VRAM percentages as proof of danger.

## 19.5 Hysteresis and recovery

To prevent oscillation:

1.  Require multiple consecutive samples before entering a more
    constrained state.
2.  Use a separate recovery threshold lower than the entry threshold.
3.  Require a stable recovery period before restoring quality.
4.  Restore one level at a time.
5.  Do not repeatedly restart a render because the profile changed.
6.  Do not downgrade an active final export automatically.
7.  Explain significant quality changes to the user.
8.  Keep manual profile override available.

## 19.6 Workload priority and scheduling

The actual scheduler must preserve user intent and avoid starving tasks.

Suggested priority classes:

1.  **Critical UI work:** local interaction, state updates, input
    handling.
2.  **Active playback and decoder work:** keep the current preview
    usable.
3.  **Interactive preview refresh:** the latest user-requested preview.
4.  **Explicit user-requested export/bake:** important user work with
    clear progress and cancellation.
5.  **Import and media preparation:** user-requested but potentially
    deferrable.
6.  **Proxy, thumbnail, waveform, and cache warming:** background work.
7.  **Speculative or prefetch work:** lowest priority.

This is a starting policy. The agent must inspect existing task
semantics and ensure that an explicitly requested export is not
indefinitely starved by repeated preview requests.

### Task coalescing rules

-   Coalesce obsolete preview requests when a newer request supersedes
    them.
-   Do not coalesce unrelated export jobs.
-   Do not silently cancel a user-requested final export.
-   Deduplicate proxy generation only when source fingerprint and
    settings match.
-   Do not allow unbounded queues.
-   Preserve task order where output dependencies require it.
-   Expose queue position or waiting reason when known.

## 19.7 Primary-device resource policy

Primary target:

-   Intel Core i5-10300H.
-   NVIDIA GTX 1650 Ti Laptop GPU with 4 GB dedicated VRAM.
-   16 GB RAM.
-   512 GB SSD.

Starting policy, subject to measurement:

-   Prefer a conservative number of simultaneous heavy media jobs.
-   Keep interactive preview and UI responsiveness ahead of cache
    warming.
-   Avoid holding multiple full-resolution decoded frame sets in memory
    without evidence of benefit.
-   Bound GPU and CPU concurrency.
-   Keep enough free disk space for source, cache, temporary output, and
    final output.
-   Adapt preview quality before compromising project correctness.
-   Do not assume the GPU can hold every source and intermediate frame
    in VRAM.

The office RTX 3060 system is a secondary validation target only.

## 19.8 Resource-management flowchart

``` mermaid
flowchart TD
    A["Collect available resource signals"] --> B["Validate sample freshness"]
    B --> C["Evaluate sustained resource pressure"]
    C --> D{"Pressure level"}
    D -- "Normal" --> E["Maintain current profile"]
    D -- "Elevated" --> F["Reduce low-priority background concurrency"]
    D -- "High" --> G["Defer nonessential work and adapt draft preview"]
    D -- "Critical" --> H["Stop starting nonessential jobs and protect project state"]
    E --> I["Apply hysteresis and cooldown"]
    F --> I
    G --> I
    H --> I
    I --> J["Publish status and reason when user-visible behavior changes"]
    J --> K["Monitor recovery"]
    K --> A
```

## 19.9 Acceptance criteria

-   Unknown metrics do not crash startup or cause false classification.
-   Resource monitoring does not materially reduce UI performance.
-   Background work cannot grow without bound.
-   Resource pressure does not corrupt project state.
-   Preview quality can adapt without changing final export settings.
-   Manual override is respected.
-   Recovery uses hysteresis.
-   The application explains meaningful automatic changes.

------------------------------------------------------------------------

# 20. Performance Budgets and Measurement Definitions

**Priority:** P0\
**Purpose:** Replace subjective "feels faster" claims with repeatable
measurements.

## 20.1 Measurement principles

Every benchmark must record:

-   Device and OS.
-   CPU/GPU/RAM/VRAM.
-   FFmpeg version and build configuration.
-   Application commit and build mode.
-   Source media fingerprint and metadata.
-   Project complexity.
-   Selected performance profile.
-   Encoder/decoder actually used.
-   Cache state: cold or warm.
-   Number of background tasks.
-   Power mode where known.
-   Test duration and repetitions.

Do not compare a warm-cache optimized run with a cold-cache baseline and
claim a performance improvement without disclosing the difference.

## 20.2 Measurement terminology

  -----------------------------------------------------------------------
  Metric                              Definition
  ----------------------------------- -----------------------------------
  Input-to-feedback latency           Time from user input to visible
                                      acknowledgement

  Input-to-preview latency            Time from edit to the corresponding
                                      visible preview

  Seek latency                        Time from seek request to the first
                                      correct displayed frame

  Save latency                        Time from persistence request to
                                      confirmed commit

  Queue wait                          Time from task acceptance to actual
                                      worker start

  Processing duration                 Time from worker start to
                                      processing completion

  Finalization duration               Time spent validating and
                                      publishing output

  End-to-end task duration            Queue wait + preparation +
                                      processing + finalization

  UI frame time                       Time spent building/rasterizing a
                                      UI frame

  Dropped-frame ratio                 Dropped playback frames divided by
                                      expected frames

  Cache hit rate                      Valid cache hits divided by
                                      eligible lookups

  Memory high-water mark              Peak memory observed during a
                                      defined test

  P50/P95/P99                         Median and tail latency percentiles
  -----------------------------------------------------------------------

## 20.3 Initial performance targets

These targets are starting goals and must be validated against the
current baseline and supported hardware.

  -----------------------------------------------------------------------
  Interaction / operation             Initial target
  ----------------------------------- -----------------------------------
  Button/selection acknowledgement    Within one rendered frame where
                                      practical

  Simple local parameter update       P95 approximately 100 ms or less

  Timeline visual drag response       No waiting for disk or backend
                                      persistence

  UI 60 FPS frame budget              16.7 ms per frame

  UI 30 FPS frame budget              33.3 ms per frame

  Visual playhead update              Immediate local update

  Decoder seek during drag            Throttled and coalesced

  Final precise seek                  Issued after drag completion

  Simple non-FFmpeg preview change    Target approximately 500 ms or less
                                      where feasible

  Persistent save                     Asynchronous; no UI blocking

  Long bake                           No fixed universal duration;
                                      visible task state and real
                                      progress

  Background task queue               Bounded; no unbounded accumulation

  Memory usage                        No unbounded growth during soak
                                      test

  Final export                        Existing output correctness and
                                      user settings preserved
  -----------------------------------------------------------------------

A full FFmpeg bake cannot be assigned one universal time target. Its
duration depends on source length, resolution, codec, filters, frame
rate, and hardware.

## 20.4 Statistical acceptance

For each representative benchmark:

-   Run repeated trials.
-   Record P50 and P95.
-   Record cold-cache and warm-cache separately.
-   Record the number of dropped frames during playback tests.
-   Compare output correctness.
-   Report regressions even if another metric improves.
-   Do not hide outliers by reporting only the fastest run.

A candidate optimization should demonstrate a measurable improvement in
the bottleneck it targets. If the improvement is within measurement
noise, do not claim success.

## 20.5 Performance budget decision flow

``` mermaid
flowchart TD
    A["Select repeatable benchmark"] --> B["Run baseline multiple times"]
    B --> C["Record P50, P95, resources, and correctness"]
    C --> D["Apply one isolated optimization"]
    D --> E["Run identical benchmark conditions"]
    E --> F["Compare latency and resource use"]
    F --> G{"Improvement exceeds measurement noise?"}
    G -- "No" --> H["Do not claim performance gain; investigate or revert"]
    G -- "Yes" --> I{"Any correctness or stability regression?"}
    I -- "Yes" --> J["Reject or revise optimization"]
    I -- "No" --> K["Record verified improvement"]
```

------------------------------------------------------------------------

# 21. Media Compatibility and Visual Quality Preservation

**Priority:** P0\
**Purpose:** Ensure performance improvements do not change editing
meaning, corrupt media, desynchronize audio/video, or reduce final
output quality.

## 21.1 Capability inventory before testing

The agent must first inspect which media formats, codecs, containers,
bit depths, frame rates, and filters are currently supported.

Do not claim support for a format merely because FFmpeg can decode it.
The application must also handle metadata, timeline time bases, preview,
export, and audio correctly.

Create a repository-specific support matrix.

## 21.2 Minimum test dimensions

Where supported by the current product, test representative media
across:

-   H.264/AVC.
-   HEVC/H.265.
-   AV1 if the current build and product support it.
-   MP4, MOV, MKV, and other existing supported containers.
-   720p, 1080p, and 4K.
-   Landscape and portrait.
-   Common frame rates and high-frame-rate sources.
-   Constant and variable frame rate.
-   Sources with and without audio.
-   Multiple audio tracks where supported.
-   Rotation metadata.
-   Different pixel formats and bit depths supported by the application.
-   Alpha/transparency where supported.
-   Very short clips and long-form clips.
-   Corrupt or incomplete media.
-   Media with unusual timestamps or time bases.

The matrix must reflect actual product support. Unsupported formats
should be clearly documented, not silently introduced as new
requirements.

## 21.3 Audio/video synchronization

Validate:

-   Audio start time.
-   Audio end time.
-   Video duration.
-   Timestamp continuity.
-   Seek synchronization.
-   Playback synchronization.
-   Export synchronization.
-   Behavior when clips are trimmed or moved.
-   Behavior when frame rates differ.

Use representative test files with known timing. Record any existing
tolerance and preserve it unless a separate approved correction is made.

## 21.4 Visual regression strategy

Use the appropriate comparison for the operation:

-   Exact frame hash for deterministic, lossless, identical-pipeline
    cases.
-   Pixel comparison for deterministic effects where expected.
-   PSNR/SSIM or another justified perceptual metric for lossy output
    comparisons.
-   Human visual review for complex compositing, text, motion, and color
    grading.
-   Metadata comparison for resolution, frame rate, codec, duration,
    audio tracks, and color properties.

Do not use one image metric as the sole proof of visual equivalence.

## 21.5 Required output validation

Before a rendered file is marked successful:

1.  Confirm FFmpeg exited successfully.
2.  Confirm the output exists.
3.  Confirm output size is plausible and nonzero.
4.  Run metadata validation using the existing media inspection path
    where available.
5.  Confirm duration and stream presence.
6.  Confirm expected audio/video streams.
7.  Confirm the file can be opened or decoded.
8.  Check for truncated output where feasible.
9.  Publish only after validation passes.
10. Retain the last known-good output until the new output is accepted.

## 21.6 Final export preservation

-   Do not silently change codec, profile, bitrate, CRF, resolution,
    frame rate, pixel format, audio codec, sample rate, or channel
    layout.
-   Do not substitute a lower-quality encoder setting to make a
    benchmark faster.
-   Do not alter color space, transfer characteristics, primaries, or
    range without explicit approval.
-   Do not remove audio streams.
-   Do not change timeline frame/time semantics.
-   Do not change the order of compositing layers.
-   Do not change effect intensity or matrix composition as an
    incidental optimization.

If a new hardware path produces different output, compare it against the
existing baseline and document the difference. A faster path is not
automatically an acceptable path.

## 21.7 Media quality acceptance criteria

-   Existing supported media still imports.
-   Timeline duration and clip positions remain correct.
-   Audio remains synchronized.
-   Effects and overlays retain expected visual behavior.
-   Final export settings remain unchanged unless approved.
-   Output metadata is valid.
-   Failed output is never published as completed.
-   A hardware fallback does not silently change user-selected output
    quality.

------------------------------------------------------------------------

# 22. Cancellation, Crash Recovery, and Data Integrity

**Priority:** P0\
**Purpose:** Make long-running operations safe when cancelled,
interrupted, or terminated unexpectedly.

## 22.1 Cancellation contract

Every cancellable task must define:

-   When cancellation is accepted.
-   What work can stop immediately.
-   What work must finish a safe critical section.
-   How child processes are terminated.
-   How temporary files are cleaned.
-   Whether partial output is retained for diagnostics.
-   What state is reported to the user.
-   Whether retry is safe.

Do not show "Cancelled" until the task has actually stopped or reached a
safe cancellation boundary.

## 22.2 Task cancellation flowchart

``` mermaid
flowchart TD
    A["User requests cancellation"] --> B["Mark cancellation requested"]
    B --> C["Stop scheduling new subtasks"]
    C --> D["Signal active worker/process"]
    D --> E{"Worker stopped safely?"}
    E -- "No" --> F["Continue monitoring and enforce safe timeout policy"]
    F --> E
    E -- "Yes" --> G["Close handles and release resources"]
    G --> H["Remove or quarantine temporary output"]
    H --> I["Preserve project and last valid preview"]
    I --> J["Set terminal state = Cancelled"]
    J --> K["Notify user"]
```

## 22.3 FFmpeg child-process lifecycle

Inspect the actual Rust process manager and Windows process semantics.

Requirements:

-   Retain ownership of the child process handle.
-   Drain stdout and stderr concurrently.
-   Avoid pipe deadlocks.
-   Send termination signals using the supported platform mechanism.
-   Ensure child processes do not become orphaned.
-   Use a Windows Job Object or equivalent process-tree management if
    required by the actual process structure.
-   Wait for process termination where safe.
-   Release handles and temporary resources.
-   Record exit code and termination reason.
-   Distinguish user cancellation from process failure.

Do not assume killing only the parent process always terminates every
child process.

## 22.4 Atomic output publication

Use a temporary output path for incomplete work.

Conceptual flow:

``` text
output.final.mp4
output.partial.<task-id>.mp4
```

1.  Render to a task-specific temporary path.
2.  Validate the completed temporary output.
3.  Ensure no conflicting active task owns the final path.
4.  Atomically rename/move into the final location where the filesystem
    supports it.
5.  Only then mark the task complete.
6.  Retain or quarantine failed partial output according to a cleanup
    policy.

Do not delete or replace a valid final output before the new output has
passed validation.

## 22.5 Project save integrity

Inspect the current project persistence architecture before adding
recovery mechanisms.

Requirements:

-   Preserve existing save/revision semantics.
-   Avoid concurrent writes with stale revisions.
-   Do not report a save as complete before durable persistence is
    confirmed.
-   Preserve pending edits on transient failure.
-   Do not silently overwrite a newer project state.
-   Keep project format backward compatibility.
-   If autosave/recovery files already exist, improve them rather than
    creating a competing mechanism.
-   If no recovery mechanism exists, propose it as a separate design
    with explicit approval before changing the project format.

## 22.6 Application restart behavior

After an unexpected shutdown:

-   Detect incomplete task metadata where supported.
-   Do not assume a previous FFmpeg process is still alive.
-   Do not automatically publish partial outputs.
-   Offer safe retry or cleanup for eligible tasks.
-   Reconcile project save state using the existing revision strategy.
-   Preserve user source media.
-   Avoid deleting files whose ownership is uncertain.

Do not automatically resume a non-idempotent task unless its inputs,
output ownership, and retry safety are proven.

## 22.7 Failure classification

Classify failures into useful categories:

-   User cancellation.
-   Invalid input.
-   Missing source media.
-   Unsupported codec/format.
-   Encoder/decoder initialization.
-   FFmpeg process failure.
-   Out-of-memory/resource exhaustion.
-   Insufficient disk space.
-   Permission/access error.
-   File lock/conflict.
-   Timeout.
-   Internal application error.
-   Unknown failure.

Map technical failures to safe user-facing messages and keep diagnostic
details in logs.

## 22.8 Acceptance criteria

-   Cancellation has a truthful terminal state.
-   No orphaned FFmpeg processes remain after supported cancellation
    paths.
-   Last valid output remains intact.
-   Partial output is not marked successful.
-   Project edits are not lost due to a failed save.
-   Restart recovery does not overwrite user data.
-   Failure messages distinguish cancellation from errors.

------------------------------------------------------------------------

# 23. Feature Flags, Safe Rollout, and Rollback

**Priority:** P1\
**Purpose:** Isolate risky optimizations so they can be disabled without
undoing unrelated improvements.

## 23.1 Feature flag rules

Feature flags may be used for changes such as:

-   New adaptive preview controller.
-   Hardware decoder path.
-   NVENC/QSV/AMF selection.
-   New cache strategy.
-   Parallel rendering.
-   New proxy generation path.
-   New task progress transport.
-   Resource-pressure adaptation.

Reuse the application's existing configuration system if one exists.

Do not introduce a second feature-flag system without justification.

## 23.2 Flag requirements

Each flag must define:

-   Stable identifier.
-   Default value.
-   Scope: user, device, project, or session.
-   Compatibility behavior when missing.
-   Whether changing it requires restart.
-   Diagnostic logging.
-   Rollback behavior.
-   Test coverage.
-   Removal criteria after stable rollout.

Do not expose experimental flags to ordinary users unless product design
requires it.

## 23.3 Example feature configuration

Illustrative configuration only:

``` yaml
performance:
  adaptive_preview: true
  hardware_decode: auto
  hardware_encode: auto
  parallel_preview_jobs: false
  new_cache_pipeline: false
  task_progress_v2: true
```

The actual configuration format must match the existing application. Do
not add this YAML file if the application uses a different settings
model.

## 23.4 Rollback flowchart

``` mermaid
flowchart TD
    A["Optimization enabled"] --> B["Monitor errors and performance"]
    B --> C{"Regression detected?"}
    C -- "No" --> D["Continue validation"]
    C -- "Yes" --> E["Disable affected feature flag"]
    E --> F["Use known-good existing path"]
    F --> G["Preserve project and user settings"]
    G --> H["Capture diagnostics"]
    H --> I["Fix in isolated patch"]
    I --> J["Repeat full regression tests"]
```

## 23.5 Rollback criteria

Rollback or disable a feature when it causes:

-   Project corruption or data loss.
-   Preview output becoming stale.
-   Incorrect final export.
-   Crash or unbounded memory growth.
-   Persistent UI freezes.
-   Unsupported media regressions.
-   Unrecoverable process leaks.
-   Significant P95 regression without a compensating benefit.
-   Hardware-specific failures not safely handled by fallback.

A rollback must not revert unrelated user changes or unrelated
successful optimizations.

------------------------------------------------------------------------

# 24. Diagnostics, Logging, and Supportability

**Priority:** P1\
**Purpose:** Make performance and failure causes diagnosable without
exposing sensitive user data or overwhelming storage.

## 24.1 Correlation identifiers

Use stable identifiers where appropriate:

-   `session_id`
-   `project_id` or privacy-safe project reference
-   `clip_id`
-   `task_id`
-   `request_id`
-   `preview_generation`
-   `render_revision`

A task's Flutter UI, Rust worker, FFmpeg process, and output validation
logs should be correlatable.

Do not log sensitive media contents.

## 24.2 Structured event fields

Where available, record:

-   Timestamp.
-   Severity.
-   Component.
-   Operation.
-   Task/request ID.
-   Stage.
-   Duration.
-   Resource profile.
-   Cache hit/miss.
-   Encoder/decoder.
-   Process exit code.
-   Error category.
-   Retry/fallback selection.

## 24.3 Logging levels

  -----------------------------------------------------------------------
  Level                               Usage
  ----------------------------------- -----------------------------------
  ERROR                               Operation failed or data integrity
                                      is at risk

  WARN                                Fallback, timeout warning, resource
                                      pressure, or degraded behavior

  INFO                                Task lifecycle, profile selection,
                                      successful export

  DEBUG                               Detailed state transitions and
                                      dependency decisions

  TRACE                               High-volume diagnostics used only
                                      during targeted investigation
  -----------------------------------------------------------------------

Do not enable high-volume TRACE logging permanently in production.

## 24.4 Log storage and privacy

-   Use bounded log files.
-   Rotate logs.
-   Enforce retention limits.
-   Avoid logging API keys, access tokens, credentials, or private
    prompt content.
-   Avoid exposing full user media paths in ordinary UI.
-   Redact sensitive command arguments where necessary.
-   Make diagnostic bundle export opt-in.
-   Tell the user what the diagnostic bundle contains.
-   Do not upload diagnostics automatically unless the product
    explicitly supports and authorizes it.

## 24.5 Diagnostic center requirements

The application should provide a developer/support view or exportable
report showing:

-   App version and build.
-   OS and device summary.
-   Selected hardware profile.
-   Tested media capabilities.
-   Active tasks.
-   Current and recent task outcomes.
-   FFmpeg version.
-   Encoder/decoder selected for a job.
-   Last failure and diagnostic reference.
-   Resource pressure warnings.
-   Cache statistics where available.

Do not turn the diagnostic center into a requirement for a large UI
redesign. Reuse existing settings/about/log surfaces where appropriate.

## 24.6 Acceptance criteria

-   A failed task can be traced from Flutter to Rust and FFmpeg.
-   Logs are bounded and rotated.
-   Sensitive data is redacted.
-   Fallback decisions are visible in diagnostics.
-   User-facing errors remain understandable.
-   Diagnostic collection does not materially slow the editor.

------------------------------------------------------------------------

# 25. Security and File-System Safety

**Priority:** P0\
**Purpose:** Ensure performance work does not introduce command
injection, unsafe path handling, accidental deletion, or exposure of
private media data.

## 25.1 FFmpeg command construction

-   Prefer argument arrays over shell command concatenation.
-   Do not interpolate user-controlled text into a shell command.
-   Validate paths and media options.
-   Handle Unicode and spaces in Windows paths.
-   Avoid logging secrets or private user content.
-   Preserve the application's existing quoting and escaping rules only
    after verifying them.
-   Do not execute commands assembled from untrusted project metadata
    without validation.

## 25.2 Temporary paths

-   Use task-specific temporary directories or unique names.
-   Avoid collisions between simultaneous jobs.
-   Track file ownership.
-   Do not delete files outside the application's managed temporary
    area.
-   Do not follow untrusted paths for cleanup without validation.
-   Protect source files from overwrite.
-   Clean abandoned temporary files only after checking that no active
    process owns them.

## 25.3 Resource and process permissions

-   Do not require administrator privileges for ordinary editing unless
    an existing platform requirement makes it unavoidable.
-   Do not disable antivirus or Windows security features as an
    optimization workaround.
-   Do not change GPU driver settings automatically.
-   Do not modify global FFmpeg installation or PATH without user
    authorization.
-   Do not terminate unrelated user processes to free resources.

## 25.4 Acceptance criteria

-   User media is never overwritten by a preview task.
-   Temporary cleanup is constrained to owned files.
-   FFmpeg arguments are safely constructed.
-   No unnecessary elevation is introduced.
-   Diagnostics do not expose private media content or credentials.

------------------------------------------------------------------------

# 26. Testing Strategy and Quality Gates

**Priority:** P0\
**Purpose:** Ensure every optimization is correct, reproducible, and
safe.

## 26.1 Test pyramid

### Unit tests

Use for:

-   Effect matrix composition.
-   Timeline segment interval behavior.
-   Cache fingerprint construction.
-   Progress parsing.
-   Task state transitions.
-   Profile selection.
-   Resource hysteresis.
-   Error classification.
-   Revision ordering.
-   Serialization compatibility.

### Integration tests

Use for:

-   Flutter state to Rust bridge.
-   Rust task manager to FFmpeg.
-   FFmpeg progress events to Flutter.
-   Preview generation to player replacement.
-   Save queue to persistent storage.
-   Cancellation and child-process cleanup.
-   Cache reuse and invalidation.
-   Hardware fallback.

### End-to-end tests

Use for:

-   Import, edit, preview, save, reopen, export.
-   Effect editing and playback.
-   Motion Preview and Bake.
-   Text/caption timing.
-   Face tracking and behind-subject compositing.
-   Failure, retry, cancellation, and recovery.

### Performance tests

Use for:

-   UI frame time.
-   Timeline interaction latency.
-   Scrubbing.
-   Preview refresh.
-   Bake duration.
-   Export duration.
-   Resource utilization.
-   Cache effectiveness.
-   Memory growth over time.

### Soak tests

Run representative editing sessions long enough to reveal:

-   Memory leaks.
-   Decoder leaks.
-   FFmpeg process leaks.
-   Cache growth.
-   Stale task notifications.
-   UI degradation.
-   Resource pressure oscillation.

Choose a test duration that is practical for the CI or manual
environment and document it. A short test must not be represented as a
long-duration soak test.

## 26.2 Required device matrix

  -----------------------------------------------------------------------
  Device class            Example                 Validation goal
  ----------------------- ----------------------- -----------------------
  Low                     Integrated GPU, 8 GB    Safe fallback and
                          RAM                     conservative profile

  Primary                 GTX 1650 Ti 4 GB, 16 GB Main performance and
                          RAM, i5-10300H          stability target

  High                    RTX 3060 12 GB or       Adaptive high-resource
                          equivalent              behavior

  GPU unavailable         CPU-only or unsupported Software path
                          GPU                     

  Unknown capabilities    Incomplete detection    Conservative safe
                                                  startup
  -----------------------------------------------------------------------

The profile must be selected from measured capabilities, not the device
label alone.

## 26.3 Failure injection tests

Where practical, simulate:

-   FFmpeg executable missing.
-   Encoder initialization failure.
-   Decoder initialization failure.
-   Source file deleted during task.
-   Disk full or insufficient space.
-   File permission denied.
-   Process killed unexpectedly.
-   Invalid/corrupt output.
-   Delayed or missing progress event.
-   Out-of-order task event.
-   Save failure.
-   Project revision conflict.
-   Application closing during render.
-   Resource pressure during background work.

Do not use destructive failure injection on user data. Use disposable
test projects and files.

## 26.4 Required automated checks

Run only checks supported by the actual repository, and report commands
exactly.

Flutter/Dart examples:

``` powershell
flutter analyze
flutter test
```

Rust examples:

``` powershell
cargo fmt --check
cargo check
cargo test
```

Additional integration/build commands must be discovered from the
repository's scripts and CI configuration. Do not assume the workspace
root or package layout.

## 26.5 Regression gate

A phase cannot be approved if:

-   A required test fails.
-   A critical existing feature was not tested and the risk is not
    explicitly accepted.
-   The output differs unexpectedly.
-   Project data is corrupted.
-   A background process leaks.
-   A task remains permanently loading.
-   The latest preview can be replaced by a stale result.
-   An unmeasured performance claim is presented as fact.

## 26.6 Before/after benchmark report template

``` text
Phase:
Requirement IDs:
Commit before:
Commit after:
Device:
OS:
Build mode:
FFmpeg version:
Source media:
Project complexity:
Cache condition:
Encoder/decoder:

Metric                    Baseline     Candidate     Change
UI P95:
Seek P95:
Preview P50:
Preview P95:
Bake duration:
Export duration:
Peak RAM:
Peak VRAM:
Dropped-frame ratio:
Cache hit rate:

Correctness:
- Video:
- Audio:
- Timeline:
- Effects:
- Project save/reopen:

Regression:
Known limitations:
Conclusion:
```

------------------------------------------------------------------------

# 27. Expanded Implementation Roadmap and Phase Gates

The existing v1.2 phases remain the foundation. The following execution
sequence clarifies dependencies and adds the missing reliability and
resource work.

## Stage -1 --- Repository Discovery (new mandatory gate)

**No optimization code changes.**

Deliver architecture maps, repository inventory, data/state ownership,
process lifecycle, dependency graph, risk register, and unknowns.

**Exit gate:** user reviews audit and authorizes Phase 0.

## Phase 0 --- Baseline and Instrumentation

Establish reproducible measurements and add minimal nonblocking
instrumentation where approved.

**Exit gate:** baseline can identify the cost of relevant stages and
reproduce the reported symptoms.

## Phase 1 --- UI and State Responsiveness

Improve local state updates, save queues, component feedback, and
interaction latency.

**Exit gate:** no lost edits, no stale save rollback, no excessive
persistent writes, all relevant controls provide feedback.

## Phase 2 --- Preview and Player Reliability

Improve preview generation identity, player lifecycle, cancellation,
latest-request-wins behavior, and failure recovery.

**Exit gate:** newest valid preview is shown; previous valid preview
survives failure.

## Phase 3 --- Flutter Rendering and Component Isolation

Reduce unnecessary rebuilds and expensive repainting only where
measured.

**Exit gate:** relevant UI performance improves without
visual/interaction regression.

## Phase 4 --- Rust and FFmpeg Pipeline

Optimize measured render stages, preparation, matte, compositing, and
process lifecycle.

**Exit gate:** cache correctness, task lifecycle, output validation, and
benchmark evidence pass.

## Phase 5 --- Hardware and Resource Management

Detect hardware, classify tested capabilities, monitor runtime resource
pressure, and adapt preview/background work.

**Exit gate:** primary device and fallback device behave safely; manual
override works.

## Phase 6 --- Hardware Acceleration

Enable only tested hardware decoder/encoder/filter paths and maintain
software fallback.

**Exit gate:** media compatibility and output quality tests pass.

## Phase 7 --- Proxy, Thumbnail, and Cache

Improve media reuse and background preparation.

**Exit gate:** cache invalidation is correct, storage bounded, source
media protected.

## Phase 8 --- Reliability, Quality Assurance, and Release

Complete crash recovery, cancellation, visual regression, soak tests,
rollback, documentation, and release validation.

**Exit gate:** definition of done and release checklist pass.

### Phase dependency flowchart

``` mermaid
flowchart TD
    A["Stage -1: Repository Discovery"] --> B["Phase 0: Baseline"]
    B --> C["Phase 1: UI and State"]
    C --> D["Phase 2: Preview Reliability"]
    D --> E["Phase 3: Flutter Rendering"]
    E --> F["Phase 4: Rust / FFmpeg"]
    F --> G["Phase 5: Hardware / Resource Manager"]
    G --> H["Phase 6: Hardware Acceleration"]
    H --> I["Phase 7: Proxy / Cache"]
    I --> J["Phase 8: Reliability / QA / Release"]
    J --> K["Release candidate"]
```

Some tasks may be investigated in parallel, but implementation
dependencies and phase approval gates must be respected. Do not
parallelize code changes across shared files without explicit
coordination.

------------------------------------------------------------------------

# 28. Coding Agent Operating Protocol

**Priority:** P0\
**Purpose:** Make the agent behave like a careful senior engineer who
investigates first, changes minimally, and proves the result.

## 28.1 Required role

The agent must operate as a cross-stack performance engineer with
working knowledge of:

-   Flutter rendering and state management.
-   Dart asynchronous programming.
-   Rust ownership, async runtime, process management, and error
    handling.
-   FFmpeg encoding, decoding, filters, timestamps, and progress
    reporting.
-   Windows desktop process and GPU behavior.
-   Video media formats and quality validation.
-   Performance profiling, benchmarking, and regression testing.

The agent must not pretend to know a module it has not inspected.

## 28.2 Required execution loop

For every issue:

1.  Understand the symptom.
2.  Reproduce it where possible.
3.  Inspect source and callers.
4.  Map the full execution path.
5.  Identify the bottleneck with evidence.
6.  State verified facts, hypotheses, and unknowns.
7.  Propose the smallest patch.
8.  Identify risks and affected requirements.
9.  Wait for authorization if required by the current phase.
10. Implement only the approved scope.
11. Run targeted tests.
12. Run broader regression checks where relevant.
13. Measure before and after.
14. Review the diff for unrelated changes.
15. Report preserved behavior and remaining risks.
16. Stop at the phase gate.

## 28.3 Change classification

Before editing, classify each proposed change:

  -----------------------------------------------------------------------
  Class                   Description             Approval rule
  ----------------------- ----------------------- -----------------------
  A: Instrumentation      Logs/metrics without    Allowed only in
                          intended behavior       approved
                          change                  audit/measurement scope

  B: Local optimization   Internal implementation Must be tied to
                          change preserving       evidence and phase
                          contracts               

  C: Behavior/state       Changes UI state,       Requires explicit
  change                  scheduling, fallback,   impact analysis
                          or lifecycle            

  D: Contract/data change Changes public APIs,    Requires explicit
                          IPC, serialization,     approval and migration
                          project schema          plan

  E: Architectural        Replaces a subsystem or Not allowed under this
  replacement             core dependency         PRD without separate
                                                  approval
  -----------------------------------------------------------------------

## 28.4 Minimal-diff rules

-   Do not rewrite entire files when a targeted patch is sufficient.
-   Do not rename public APIs for style.
-   Do not reformat unrelated files.
-   Do not change project data schemas casually.
-   Do not replace a working library merely because another is popular.
-   Do not add a dependency without a demonstrated need.
-   Do not combine unrelated fixes in one patch.
-   Do not delete existing fallback code until the new path is proven
    and approved.
-   Do not silently change default behavior.
-   Do not modify user data or sample media.
-   Do not claim tests passed if they were not run.

## 28.5 Coding agent decision protocol

Before each code change, provide:

``` text
ISSUE:
OBSERVED SYMPTOM:
REPRODUCTION:
VERIFIED ROOT CAUSE:
EVIDENCE / SOURCE LOCATIONS:
HYPOTHESES:
UNKNOWN INFORMATION:
AFFECTED MODULES:
PROPOSED MINIMAL PATCH:
REQUIREMENT IDS:
EXISTING BEHAVIOR TO PRESERVE:
REGRESSION RISKS:
TEST PLAN:
ROLLBACK PLAN:
```

If the root cause is not verified, the agent must say so and propose an
investigation step rather than inventing a fix.

## 28.6 Parallel-agent rules

If multiple agents are used:

-   Assign non-overlapping modules or read-only research tasks.
-   Define one integration owner.
-   Prevent simultaneous edits to shared files.
-   Require each agent to report source references and tests.
-   Do not merge code solely because each individual agent reports
    success.
-   Run integration tests after merging.
-   Ensure all agents follow the same preservation policy.
-   Do not allow parallel agents to invent competing architecture
    designs without reconciliation.

## 28.7 Mandatory stop conditions

The agent must stop and request clarification/approval when:

-   The requested change requires a project schema migration.
-   A public API or IPC contract must change.
-   A working subsystem must be replaced.
-   Existing behavior cannot be preserved.
-   Tests reveal data loss or output regression.
-   The actual root cause differs materially from the plan.
-   A new dependency or system-level installation is required.
-   A change affects security, user media, or global system settings.
-   The current repository state is ambiguous or contains conflicting
    uncommitted work.

------------------------------------------------------------------------

# 29. Master Prompt for the Coding Agent

Use this prompt when assigning the PRD to a coding agent. It is
intentionally strict so the agent does not jump directly into code
modifications.

``` text
You are the senior performance engineering agent responsible for
optimizing the existing Clipper desktop video editor.

READ THE COMPLETE PRD v1.3 BEFORE TAKING ACTION.

PROJECT STACK:
- Flutter / Dart desktop application
- Rust media/backend components
- FFmpeg-based media processing
- Primary target: Intel Core i5-10300H, NVIDIA GTX 1650 Ti 4 GB,
  16 GB RAM, 512 GB SSD
- Secondary validation device: office PC with RTX 3060 12 GB

PRIMARY OBJECTIVE:
Improve application responsiveness, preview reliability, rendering
efficiency, resource management, and error transparency without
rewriting the application or breaking any existing working feature.

NON-NEGOTIABLE PRESERVATION RULES:
1. Do not rewrite the application.
2. Do not replace working modules without verified evidence.
3. Do not change project schemas or public contracts without approval.
4. Do not change final export quality or settings silently.
5. Do not remove existing fallback paths prematurely.
6. Do not optimize based only on assumptions or partial code snippets.
7. Do not modify unrelated files.
8. Preserve user changes and inspect git status before editing.
9. Do not claim a test passed unless it was actually run.
10. Do not start the next phase without authorization.

MANDATORY FIRST TASK: REPOSITORY DISCOVERY ONLY.

Do not modify source code during this first task.

Inspect the entire relevant repository:
- Flutter screens, widgets, state providers/controllers, and event handlers.
- Timeline, clip, effect, caption, overlay, and media modules.
- Preview players and controller lifecycle.
- Motion Preview and Bake workflow.
- Rust workspace, crates, and public functions.
- Actual Flutter-to-Rust integration mechanism.
- FFmpeg command construction and process lifecycle.
- Background task queue and progress event transport.
- Cache, proxy, thumbnail, and temporary-file handling.
- Project save/load and serialization.
- Hardware detection and platform-specific code.
- Tests, fixtures, scripts, build configuration, and CI.

Trace critical user actions from UI to final output. Map state ownership,
async operations, process ownership, cache dependencies, and error paths.

For every finding, classify it as:
- Verified
- Observed
- Hypothesis
- Unknown
- Not applicable

Never describe a hypothesis as a verified root cause.

Create an audit report containing:
1. Repository inventory.
2. Architecture and module map.
3. User-action execution-flow diagrams.
4. State and data ownership map.
5. FFmpeg process and task lifecycle.
6. Cache dependency/invalidation map.
7. Existing test and build commands.
8. Baseline performance plan.
9. Risk register.
10. Prioritized optimization candidates.
11. Exact source locations supporting each finding.
12. Unknowns and questions requiring approval.

For every optimization candidate, explain:
- Current behavior.
- Confirmed bottleneck or unverified hypothesis.
- Evidence.
- Expected benefit.
- Exact files/functions likely affected.
- Existing behavior that must remain unchanged.
- Risk and rollback.
- Tests required.

Do not implement anything yet.

After the audit, present the findings and stop. Wait for approval
before beginning Phase 0.

FOR ALL LATER PHASES:
Work on one approved phase at a time. Make the smallest safe patch.
After implementation, run targeted tests, regression tests, and
before/after benchmarks where applicable. Report modified files,
preserved behavior, failures, performance results, limitations,
and rollback status. Then stop and wait for approval.

The goal is a responsive, stable, observable editor across different
hardware configurations, not a rewrite and not a benchmark achieved
by sacrificing output quality or existing functionality.
```

------------------------------------------------------------------------

# 30. Required Phase Completion Report

Every phase must finish with this report. A short "done" message is not
acceptable.

``` text
CLIPPER PERFORMANCE OPTIMIZATION REPORT

Phase:
Date:
Branch:
Commit before:
Commit after:
Requirement IDs addressed:

1. AUDIT FINDINGS
- User-visible symptom:
- Reproduction steps:
- Verified root cause:
- Evidence/source locations:
- Hypotheses not yet verified:

2. IMPLEMENTATION
- Files modified:
- Functions/classes modified:
- New functions/classes:
- Dependencies added/changed:
- Feature flags:
- Data/API/IPC contract changes:

3. PRESERVED BEHAVIOR
- Existing features preserved:
- Project schema compatibility:
- Final export behavior:
- Fallback paths:
- UI interaction semantics:

4. TEST RESULTS
- Flutter analyze:
- Flutter tests:
- Rust formatting:
- Rust checks:
- Rust tests:
- FFmpeg smoke tests:
- Integration tests:
- Manual tests:
- Tests not run and why:

5. PERFORMANCE RESULTS
- Device:
- Build mode:
- Baseline:
- Candidate:
- P50/P95:
- CPU/RAM/GPU/VRAM:
- Cache state:
- Encoder/decoder:
- Measurement limitations:

6. QUALITY AND REGRESSION
- Video output:
- Audio synchronization:
- Timeline:
- Effects/compositing:
- Save/reopen:
- Failure/cancellation:
- Known regressions:

7. RESOURCE AND TASK SAFETY
- Background task cleanup:
- FFmpeg child process cleanup:
- Temporary file handling:
- Memory/cache behavior:
- Error visibility:

8. RISK AND ROLLBACK
- Remaining risks:
- Feature flag:
- Rollback steps:
- Known limitations:

9. CONCLUSION
- Requirement IDs passed:
- Requirement IDs pending:
- Evidence of improvement:
- Next recommended phase:

STOP. Do not start the next phase without approval.
```

------------------------------------------------------------------------

# 31. Global Definition of Done

The optimization project is not complete merely because the application
builds.

It is complete only when all applicable requirements below have been
verified.

## 31.1 Repository and engineering

-   [ ] Relevant repository was inspected.
-   [ ] Architecture and execution flows are documented.
-   [ ] Actual Flutter/Rust bridge is understood.
-   [ ] FFmpeg process ownership is understood.
-   [ ] Existing behavior and contracts are documented.
-   [ ] Changes are minimal and evidence-based.
-   [ ] No unrelated user changes were overwritten.

## 31.2 UI and state

-   [ ] Actionable components respond immediately.
-   [ ] Asynchronous actions expose loading/progress.
-   [ ] Failures are visible and actionable.
-   [ ] Timeline state updates do not block on persistence.
-   [ ] Save ordering is safe.
-   [ ] No silent data loss.
-   [ ] No unnecessary full-widget rebuilds where measured.

## 31.3 Preview and rendering

-   [ ] Latest valid preview is always selected.
-   [ ] Stale results cannot replace newer results.
-   [ ] Player lifecycle is safe.
-   [ ] Bake states are explicit.
-   [ ] Progress values are truthful.
-   [ ] Slow work is distinguished from stalled work.
-   [ ] Last valid preview survives a failed new render.
-   [ ] FFmpeg processes are cleaned up safely.

## 31.4 Hardware and resources

-   [ ] Hardware detection is resilient.
-   [ ] Unknown hardware values are handled safely.
-   [ ] Encoder/decoder capabilities are tested.
-   [ ] CPU fallback works.
-   [ ] Runtime resource pressure is monitored appropriately.
-   [ ] Background work is bounded.
-   [ ] UI/playback receive appropriate priority.
-   [ ] Adaptive preview does not silently alter final export.

## 31.5 Media quality and data safety

-   [ ] Supported codecs and containers are tested.
-   [ ] Audio/video synchronization is checked.
-   [ ] Timeline and effect semantics are preserved.
-   [ ] Final export settings remain correct.
-   [ ] Output validation occurs before publication.
-   [ ] Temporary output cannot overwrite source media.
-   [ ] Cancellation and crash recovery are tested.
-   [ ] Project save/reopen compatibility is verified.

## 31.6 Diagnostics and release

-   [ ] Logs are correlated and bounded.
-   [ ] Sensitive information is protected.
-   [ ] Feature flags and rollback are tested where applicable.
-   [ ] P50/P95 benchmark results are documented.
-   [ ] Regression and soak tests pass.
-   [ ] All known limitations are documented.
-   [ ] Release checklist is approved.

------------------------------------------------------------------------

# 32. Final Engineering Rules

1.  **Understand before changing.** No source edit before the relevant
    code path is understood.
2.  **Measure before optimizing.** No performance claim without a
    reproducible measurement.
3.  **Preserve before replacing.** Existing working code is the baseline
    to protect.
4.  **Patch narrowly.** One focused change per task wherever practical.
5.  **Keep UI responsive.** Heavy work must not block the Flutter UI
    isolate.
6.  **Make background work observable.** Users must know what is
    happening and why it is delayed when the reason is known.
7.  **Use truthful progress.** Never invent percentages or ETAs.
8.  **Protect the latest valid output.** A failed preview must not
    destroy the last usable preview.
9.  **Protect project data.** No optimization may silently lose edits or
    overwrite source media.
10. **Adapt to hardware.** Detect and test capabilities; never hardcode
    one GPU.
11. **Keep fallbacks.** A failed hardware path must not make the editor
    unusable.
12. **Preserve export quality.** Draft preview optimizations must not
    silently degrade final output.
13. **Test the whole path.** Flutter, Rust, FFmpeg, player, storage, and
    UI must be validated together.
14. **Stop at phase gates.** Do not let an agent expand scope without
    approval.
15. **Report honestly.** Distinguish verified results, hypotheses,
    untested areas, and limitations.

**Final objective:** Make Clipper feel responsive and predictable during
editing, provide reliable and current previews, use
CPU/GPU/RAM/VRAM/storage efficiently, communicate long-running work
honestly, and preserve the application's existing features, project
compatibility, and final output quality across different hardware
configurations.
