# PRD ClipForge AI Director v1.2

## Focused Additive Optimization for Multi-Category Video Clipping

  ---------------------------------------------------------------------
  Field                              Value
  ---------------------------------- ----------------------------------
  Product                            ClipForge

  Document ID                        PRD-CF-AID-1.2

  Version                            1.1

  Status                             Proposed implementation
                                     specification

  Date                               26 November 2026

  Primary validation hardware        Intel Core i5-10300H, NVIDIA GTX
                                     1650 Ti 4 GB, RAM 16 GB, SSD 512
                                     GB

  Secondary hardware                 Intel Core i9-12900, NVIDIA RTX
                                     3060 12 GB, RAM approximately 64
                                     GB

  Initial specialist profiles        Gaming, Podcast, Comedy

  Default rollout                    Feature flag OFF

  Change policy                      Additive-only,
                                     backward-compatible,
                                     approval-gated
  ---------------------------------------------------------------------

------------------------------------------------------------------------

# 1. Executive Summary

ClipForge already has a working Studio pipeline, category controls,
target clip count, target duration, video goals, custom instructions, AI
processing, and a Preview & Review workflow. This PRD does not authorize
rebuilding those systems.

The objective is narrower: improve how ClipForge discovers interesting
moments across different video types while preserving all existing
behavior that already works.

The reported gaming pipeline appears to rely heavily on audio peak
windows during initial candidate generation. This can miss visually
meaningful events that do not produce loud sound, such as a character
interaction, a hug, a silent reaction, or a visual reveal.

The new design adds three independent candidate sources:

1.  Audio-driven candidates.
2.  Visual-driven candidates.
3.  Transcript/context-driven candidates.

The system combines them into a candidate union. A candidate does not
need to be detected by all three sources. Category-aware scoring then
evaluates candidates using the user's selected category and video goal.

All 15 existing UI categories remain available. The initial specialist
profiles are Gaming, Podcast, and Comedy. Other categories use a
conservative General profile until they have validated evaluation data.

The implementation sequence is deliberately limited:

1.  Trace and audit the current pipeline.
2.  Run a visual feasibility spike using existing CLIP if it is
    genuinely present and usable; otherwise evaluate MobileViCLIP-Tiny
    in isolation.
3.  Add candidate union, event/clip duration separation, and
    per-candidate rejection reasons.
4.  Add quality-bounded adaptive candidate backfill.
5.  Add explicit full Auto Mode with field-level manual overrides.
6.  Protect visual and transcript candidates from audio-dominated
    shortlist starvation.
7.  Set a measured visual-analysis time budget for the GTX 1650 Ti.
8.  Validate Preview & Review, regression behavior, and the primary
    hardware.

WeMM-Video-2B, large model orchestration, a full hardware router, 15
specialized scoring profiles, and a broad rewrite are explicitly outside
the initial scope.

# 2. Non-Negotiable Engineering Rule

## 2.1 Do not replace code that already works

**The coding agent must not replace, rewrite, remove, rename, or
refactor existing code that is already functioning correctly.**

The purpose is to add capabilities around the existing ClipForge
implementation, not to replace the working application with a new
architecture.

The agent must preserve:

-   Existing AI Director behavior.
-   Existing candidate generation methods.
-   Existing scoring and ranking methods.
-   Existing FFmpeg filter graphs and render behavior.
-   Existing Whisper configuration.
-   Existing Ollama configuration.
-   Existing API contracts.
-   Existing database schemas and persisted data.
-   Existing project, clip, trim, caption, timeline, and export
    behavior.
-   Existing Preview & Review screens and player lifecycle.
-   Existing hardware detection and fallback code unless a narrowly
    scoped defect is proven.
-   Existing caches and cache semantics.
-   Existing user-facing controls, labels, defaults, and behavior.

A passing test suite is not permission to refactor unrelated code.

## 2.2 Additive-only implementation

Preferred changes:

-   New methods and helper functions.
-   New isolated modules.
-   New adapters around existing services.
-   New provider interfaces.
-   New feature flags.
-   New cache namespaces.
-   New diagnostic events.
-   New tests.
-   New optional UI elements.
-   New candidate metadata fields in a backward-compatible
    representation.

Do not duplicate a large existing subsystem merely to avoid a small
integration point. Duplication can create inconsistent behavior and
maintenance risk.

## 2.3 Narrow exception for a protected integration point

A new method must be called by the application to be useful. Therefore,
one minimal integration change may be necessary.

A small change to an existing dispatch point is permitted only when:

1.  The agent explains why a new adapter or registration cannot be used
    instead.
2.  The exact file, function, and lines to change are identified.
3.  The change is protected by a new feature flag.
4.  The flag defaults to OFF.
5.  The existing branch remains intact and remains the default.
6.  V2 failure falls back to the existing pipeline.
7.  Tests prove the old behavior remains unchanged when the flag is OFF.
8.  The user explicitly approves the proposed integration change before
    it is made.

If a change requires rewriting an existing method body, changing a
public contract, changing a database schema, or changing a stable FFmpeg
pipeline, the agent must STOP and request approval.

## 2.4 Feature flag

Proposed flag:

`CLIPFORGE_FLAG_AI_DIRECTOR_V2=false`

Rules:

-   Default value is `false`.
-   Missing, malformed, or unreadable value means `false`.
-   V2 must never silently enable itself after installation.
-   Turning the flag OFF restores the existing AI Director path.
-   Feature flag state must appear in diagnostics.
-   If the current flag system requires a daemon restart, document that
    limitation. Do not introduce risky hot reload in this scope.

# 3. Existing UI and Product Context

The existing Studio Pipeline screen already provides these controls.
Keep them.

  -----------------------------------------------------------------------
  Existing control        Current options or      Requirement
                          purpose                 
  ----------------------- ----------------------- -----------------------
  Bahasa Audio            Language selection,     Preserve
                          including Indonesian    

  Aspect Ratio            Includes 9:16 vertical  Preserve
                          shorts                  

  Mode Crop               Includes Blur Fill      Preserve

  Target Clip Count       1, 3, 5, 10, 15, 25, 50 Preserve
                          clips                   

  Target Clip Duration    Auto (AI), 15--30s,     Preserve
                          30--60s, 60--90s,       
                          90--180s                

  Kategori Konten         15 existing category    Preserve all 15
                          choices                 

  Video Goal              Viral/FYP, Best         Preserve
                          Highlights,             
                          Entertainment,          
                          Education               

  Target Audience         Optional free text      Preserve

  Custom Prompt AI        Optional special        Preserve
                          instructions            
  -----------------------------------------------------------------------

The existing Preview & Review workflow is also preserved. It remains the
user-facing quality-control stage between candidate generation and
finalization.

No redesign of the existing Studio form is required for this PRD.

When V2 is enabled, add one compact `Mode Pengaturan` control with
`Manual` and `Auto (AI)` choices. Keep `Manual` as the default. This is
an additive control, not a replacement for the existing settings. In
Auto Mode, the current preselected values in the form must be treated as
UI defaults, not proof that the user manually chose them. The system
must track whether a value was explicitly changed by the user.

# 4. Problem Statement and Evidence

## 4.1 Reported gaming-source audit

The following values were reported from a repository and database audit
supplied during product investigation. They are the working baseline for
Phase 0, not independently re-run measurements in this PRD.

  Item                                      Reported value
  ----------------------------------------- --------------------------------------------
  Source duration                           4,886.92 seconds, approximately 81 minutes
  Transcript                                Approximately 7,620 words
  Selected niche                            `gaming`
  Duration preset                           `90-180s`
  Target clip count                         50
  Video goal                                `viral`
  Custom prompt                             Empty
  Maximum initial audio-peak shortlist      80
  Candidates sent to Ollama                 62
  Clips created                             31
  Average resulting clip duration           Approximately 90.7 seconds
  Explicitly identified Hulk-related clip   1
  Reported Hulk clip range                  4,660.7s--4,751.4s

The reported implementation uses an audio event-peak strategy for the
`gaming` niche. The reported initial candidate records did not yet
contain populated `visual_epic`, `scene_motion`, or `audio_event`
signals.

The reported Ollama model was `qwen2.5:1.5b`. It evaluated text/context
for candidates supplied to it. It did not directly inspect all source
video frames in the described path.

These findings suggest a candidate-recall limitation before LLM
evaluation. They do not prove the exact rejection point for every
missing Hulk moment.

## 4.2 Root causes that must be verified, not assumed

Phase 0 must determine:

1.  Whether the specific missed Hulk moment was absent from the initial
    audio peak list.
2.  Whether it was absent from candidate-window generation.
3.  Whether it was removed by overlap filtering.
4.  Whether it reached the LLM and was rejected there.
5.  Whether it passed scoring but was removed by incremental selection.
6.  Whether it was selected but lost during extraction or persistence.
7.  Whether the reported overlap threshold of `0.45` removed a distinct
    event.
8.  Whether the minimum gap of `5.0s` had any material effect.
9.  Whether an existing CLIP implementation or visual embedding path is
    present and actually called.
10. Whether transcript text contains relevant references to the event.

Do not change overlap thresholds, audio thresholds, or ranking weights
until the actual path of the missing event is known.

## 4.3 Product impact

The current approach can over-select events that are loud or
speech-dense and under-select events that are visually meaningful but
acoustically quiet.

Examples include a GTA character hugging another character, a character
appearing unexpectedly, a player silently reacting, a visual reveal, a
funny interaction with stable background audio, a valuable podcast
statement at normal volume, or a comedian pausing before a punchline.

The candidate generator must not equate loudness with interestingness.

# 5. Goals and Non-Goals

## 5.1 Goals

-   Increase candidate recall before final ranking.
-   Preserve audio-driven discovery.
-   Add independent visual-driven discovery.
-   Preserve transcript/context-driven discovery.
-   Combine independent candidate sources without requiring all sources
    to agree.
-   Separate event duration from output clip duration.
-   Record why each candidate was accepted, rejected, merged, or
    deduplicated.
-   Use the selected category and video goal when scoring.
-   Preserve all 15 existing UI categories.
-   Initially specialize Gaming, Podcast, and Comedy.
-   Use a General profile for categories without validated specialist
    profiles.
-   Add adaptive candidate backfill that respects a quality threshold.
-   Preserve existing clips and manual edits when the target count
    changes.
-   Keep Preview & Review intact.
-   Protect GTX 1650 Ti 4 GB from concurrent heavy GPU inference.
-   Make new operations observable, cancellable where appropriate, and
    testable.
-   Retain the old AI Director as the default and fallback.
-   Offer an explicit Auto Mode that can resolve supported settings
    without requiring the user to select each field.
-   Prevent audio candidates from monopolizing the shared shortlist.
-   Bound additional visual-analysis time using measurements from the
    primary GTX 1650 Ti hardware.

## 5.2 Non-goals for this release

Do not implement:

-   WeMM-Video-2B.
-   A large video-language model.
-   A new foundation model trained from scratch.
-   Fifteen fully specialized category pipelines.
-   A full hardware orchestration platform.
-   Mandatory RTX 3060 benchmarking.
-   A broad multi-module rewrite.
-   Replacement of the current AI Director.
-   Replacement of Whisper, Ollama, FFmpeg, or the existing video
    player.
-   Changes to export codec, output resolution, or frame-rate defaults.
-   Replacement of Preview & Review.
-   A rewrite of the existing UI form.
-   Automatic lowering of quality standards to reach a target clip
    count.

# 6. Category Behavior and Auto Mode

## 6.1 Preserve all 15 existing category choices

Do not remove, rename, merge, or reorder the visible choices without
separate approval.

1.  Podcast & Talk
2.  Podcast Keuangan
3.  Stand-up & Komedi
4.  Humor & Comedy
5.  Wawancara & Debat
6.  Kuliah & Webinar
7.  Tutorial & Tech
8.  Gaming & Stream
9.  Epic & Clutch Plays
10. Action & Highlight
11. Sepak Bola & Olahraga
12. Kartun & Anime
13. Konser & Musik
14. Vlog & Travel
15. Umum / Campuran

## 6.2 Initial specialist profile mapping

Only three specialist profiles are in the first implementation scope.

  UI category             Initial profile
  ----------------------- ------------------------------------------
  Gaming & Stream         Gaming
  Epic & Clutch Plays     Gaming, with goal-specific ranking
  Action & Highlight      Gaming, with action preference
  Podcast & Talk          Podcast
  Podcast Keuangan        Podcast, with finance-context preference
  Stand-up & Komedi       Comedy
  Humor & Comedy          Comedy
  Wawancara & Debat       General
  Kuliah & Webinar        General
  Tutorial & Tech         General
  Sepak Bola & Olahraga   General
  Kartun & Anime          General
  Konser & Musik          General
  Vlog & Travel           General
  Umum / Campuran         General

This mapping is an initial proposal. Phase 0 must inspect actual
category values and backend mapping before adding a resolver. Do not
silently change existing category semantics.

## 6.3 Multiple category selections

When multiple categories are selected:

-   Resolve each selected category to its applicable profile.
-   Preserve each selected category's intent.
-   Do not silently replace the user's selection with an inferred
    category.
-   Candidate generation may use the union of evidence sources.
-   Candidate scoring may evaluate a candidate against each selected
    profile.
-   Keep the profile and evidence responsible for each score in the
    diagnostic trace.
-   Avoid double-counting identical evidence.
-   If the current backend only supports one niche, introduce a new
    adapter that maps the current selection safely. Do not alter the
    existing contract without approval.

## 6.4 Explicit Auto/Manual mode

When V2 is enabled, provide an explicit top-level `Mode Pengaturan`
control:

-   `Manual`
-   `Auto (AI)`

`Manual` remains the default. When V2 is OFF, preserve the existing
application behavior exactly.

The current UI displays preselected values such as `Podcast & Talk`,
`Auto (AI)` duration, `Viral/FYP`, and a clip-count value. Those initial
values must not be treated as explicit user choices in Auto Mode. Track
the origin of each setting separately:

-   `default`: initialized by the existing UI.
-   `auto_resolved`: selected by Auto Mode.
-   `user_override`: explicitly changed by the user.

Do not infer manual intent from a non-empty state value alone.

## 6.5 Manual overrides always win

Auto Mode must support field-level overrides.

-   If the user changes a field while Auto Mode is active, mark only
    that field as `user_override`.
-   Keep all other fields under automatic resolution.
-   Show which values came from AI and which values the user overrode.
-   Provide a small action to return an overridden field to `Auto`.
-   A manual category choice must not force duration, crop mode, or
    other fields back to manual.
-   Once processing starts, do not silently change a resolved or
    manually overridden value.
-   If the user selects `Manual`, preserve the existing manual form
    behavior and existing defaults.

## 6.6 Full Auto Mode behavior

When the user explicitly selects `Auto (AI)`, Auto Mode may resolve the
following settings using source metadata, transcript/context, available
visual evidence, and the selected output destination where applicable:

1.  Content category and specialist profile.
2.  Video goal: Viral/FYP, Best Highlights, Entertainment, or Education.
3.  Target clip duration using the existing duration choices.
4.  Target clip count using quality-bounded adaptive count.
5.  Aspect ratio using existing supported ratios and available platform
    or source-orientation context.
6.  Crop mode using only crop modes already supported by the
    application.
7.  Audio language, but only if reliable detection is already supported
    by the current stack.
8.  Style template, but only from the application's existing template
    catalog if that catalog is verified during Phase 0.

Do not build a new template engine or invent crop modes as part of this
PRD. If no existing style-template catalog is available, keep the
current template/default behavior and report that template
auto-selection is not available in this release.

Auto Mode must not silently invent a target audience or custom prompt.
Those remain optional user inputs. A supplied custom prompt remains an
instruction and must be preserved.

### Adaptive target clip count in Auto Mode

In Auto Mode, clip count is determined by the number of candidates that
pass the active category, quality, duplicate, and resource checks.

-   The count is adaptive, not a promise to fill a fixed number.
-   The user may optionally set a maximum clip-count cap.
-   If no cap is set, use the existing UI maximum of 50 clips as the
    default safety cap unless a different cap is already configured and
    verified in the application.
-   Return only eligible clips within that cap and the configured
    resource/time limits.
-   Do not exceed the existing UI maximum without separate approval.
-   Never lower quality thresholds to increase the count.
-   Report the actual number produced and why additional candidates were
    not selected.
-   Preserve all existing clips and manual edits.

The existing manual count choices (1, 3, 5, 10, 15, 25, 50) remain
available in Manual Mode.

### Auto Mode resolution and preview

Before processing, show a concise summary of the resolved category,
goal, duration, count policy, aspect ratio, crop mode, language, and
template when available. The user may override individual fields before
starting. Do not require the user to open or configure every field.

The Auto Mode resolver must be deterministic for the same input,
configuration, model revision, and source metadata, except where a
provider explicitly documents nondeterministic behavior.

Auto Mode is hidden or unavailable while
`CLIPFORGE_FLAG_AI_DIRECTOR_V2=false`.

# 7. Category-Aware Interestingness

## 7.1 Gaming profile

Gaming evaluates:

-   Character interactions.
-   Unexpected encounters.
-   Hugs, handshakes, and other interactions.
-   Funny situations.
-   Player reactions.
-   Clutch plays.
-   Wins and losses.
-   Near misses.
-   Fights and chases.
-   Visual reveals.
-   Explosions and action events.
-   Story progression.
-   Audio reactions and speech context.

Rules:

-   Low motion must not automatically reject a candidate.
-   Normal-volume speech must not automatically reject a candidate.
-   A scene cut is not proof of an interesting event.
-   A loud event is not automatically more interesting than a meaningful
    interaction.
-   Gaming must remain usable when speech is absent or Whisper has no
    transcript.

## 7.2 Podcast profile

Podcast evaluates:

-   Complete statements.
-   Strong opinions.
-   Useful insights.
-   Personal stories.
-   Question-answer exchanges.
-   Clear explanations.
-   Topic transitions.
-   Surprising claims.
-   Financial warnings or lessons when the finance category is selected.
-   Context before and after the statement.

Rules:

-   Transcript and semantic context are primary evidence.
-   Audio loudness is supporting evidence, not a hard gate.
-   Do not clip a sentence so tightly that its meaning is lost.
-   High speech density is not automatically interesting.
-   Preserve speaker context where available.

## 7.3 Comedy profile

Comedy evaluates:

-   Setup.
-   Punchline.
-   Pause and timing.
-   Audience laughter.
-   Speaker reaction.
-   Unexpected statements.
-   Callback.
-   Visual gag.
-   Complete joke structure.

Rules:

-   Do not select only the loudest laughter.
-   Preserve setup context where needed.
-   Avoid cutting immediately before the punchline.
-   Avoid cutting the reaction that completes the joke.
-   Consider transcript and audio timing together when available.

## 7.4 General profile

All other categories use General until a specialist profile has been
validated.

General combines available audio, transcript, visual, temporal
continuity, video goal, novelty, and context completeness evidence.

Missing evidence must be marked unavailable, not fabricated. Normalize
remaining score weights over available evidence.

# 8. Candidate Generation: Independent Sources and Candidate Union

## 8.1 Required architecture

The new system must support three independent candidate sources:

1.  Audio-driven.
2.  Visual-driven.
3.  Transcript/context-driven.

Each source can propose a candidate without requiring agreement from the
other sources.

``` mermaid
flowchart TD
    A[Source video] --> B[Existing media probe and analysis]
    B --> C[Existing audio peak candidate source]
    B --> D[New visual candidate source]
    B --> E[Existing transcript and context candidate source]
    C --> F[Candidate union]
    D --> F
    E --> F
    F --> G[Normalize timestamps and evidence]
    G --> H[Merge near-identical proposals]
    H --> I[Category-aware scoring]
    I --> J[Diversity and quality selection]
    J --> K[Event boundary refinement]
    K --> L[Output clip window construction]
    L --> M[Existing Preview and Review]
    M --> N[Existing finalization and persistence]
```

## 8.2 Audio candidate source

Preserve existing audio analysis and audio-peak candidate generation.

Do not remove or replace RMS analysis, peak thresholds, event-window
construction, or existing audio-related scoring.

Phase 0 may reveal a specific defect. Any change to existing thresholds
requires evidence, a proposed diff, regression tests, and approval.

The new candidate union must accept existing audio candidates in a
backward-compatible way.

## 8.3 Visual candidate source

The visual source is the main new capability.

First inspect whether the repository already contains CLIP, a compatible
visual embedding model, or a visual analysis path.

The agent must establish:

-   Dependency and version.
-   Model name and checkpoint.
-   Model initialization location.
-   Whether weights are available locally.
-   Whether the model runs on CPU or GPU.
-   Whether video frames are actually passed to it.
-   Whether its output affects candidate generation or only later
    scoring.
-   Whether any current code path calls it in the real pipeline.
-   Peak RAM and VRAM.
-   Measured latency on the primary hardware.

Do not claim CLIP is integrated merely because a dependency exists in a
manifest.

### Visual feasibility order

1.  Reuse existing CLIP if present, compatible, and usable.
2.  If no usable visual embedding path exists, evaluate
    MobileViCLIP-Tiny in an isolated environment.
3.  Do not evaluate MobileViCLIP-Small in the initial implementation
    unless Tiny fails a documented requirement and the owner approves.
4.  Do not add WeMM-Video-2B in this scope.

### Visual sampling behavior

-   Sample frames or short windows across the source.
-   Use temporal windows so events can be localized.
-   Increase sampling around promising regions.
-   Cache sampled frames and embeddings in a new V2 namespace.
-   Avoid decoding the entire video repeatedly.
-   Do not rely on one global video embedding to determine precise event
    timestamps.
-   Do not assume a single frame can prove a multi-frame interaction.
-   Use overlapping windows where needed to reduce boundary misses.
-   Preserve original source timestamps.

The visual candidate source may evaluate event concepts such as two
characters hugging, a character approaching another, a surprising
appearance, a player reaction, a chase, a fight, a celebration, a visual
gag, or a reveal.

Event labels must include confidence and evidence. Low-confidence
hypotheses must not be presented as confirmed facts.

## 8.4 Transcript/context candidate source

Preserve existing Whisper output and transcript-based candidate logic.

The new adapter may add topic spans, complete statement spans,
question-answer spans, joke setup/punchline spans, keyword/entity
matches from custom prompts, and context windows around relevant
statements.

Do not change the existing Whisper model or configuration in this scope.

If transcript data is missing, visual and audio candidates must still be
eligible.

## 8.5 Candidate union

Each candidate must preserve its origin.

Proposed evidence source values:

-   `audio`
-   `visual`
-   `transcript`
-   `audio_visual`
-   `audio_transcript`
-   `visual_transcript`
-   `multimodal`

The union stage must:

-   Normalize timestamps.
-   Validate start and end values.
-   Keep source evidence.
-   Merge only candidates representing the same or substantially
    overlapping event.
-   Preserve separate event identities when two distinct events occur
    close together.
-   Record which proposals were merged.
-   Record why a proposal was removed.
-   Avoid using output clip duration as the only overlap criterion.

Do not apply a universal overlap rule without testing it against labeled
examples.

## 8.6 Source-aware shortlist quotas

The previous audit reported that `orchestrator.rs` uses a shortlist
capacity similar to:

`k1 = (clip_count * 4).clamp(20, 80)`

Phase 0 must verify the exact implementation, call path, and whether
this limit is still active. Do not change the V1 path.

In V2, candidates from different sources must not compete in one
audio-dominated ranking pass before they receive a fair opportunity to
reach the shared shortlist and later evaluation stages.

Requirements:

1.  Maintain source-aware queues for audio, visual, and transcript
    candidates.
2.  Normalize or calibrate scores within each source before comparing
    candidates. Do not compare raw RMS percentiles, visual similarities,
    and transcript scores as if they were the same scale.
3.  Reserve a configurable minimum number or share of shortlist slots
    for each enabled source that has candidates above its own
    source-specific quality floor.
4.  Apply a configurable maximum share so one source cannot consume the
    entire shortlist while other sources have eligible candidates.
5.  Make the allocation profile-aware. Gaming, Podcast, Comedy, and
    General may require different source allocations.
6.  Reallocate unused slots when a source has too few eligible
    candidates.
7.  Deduplicate after source-aware allocation while preserving all
    evidence provenance. A candidate supported by multiple sources
    should retain all source labels without consuming duplicate slots.
8.  Continue to the existing downstream evaluation/ranking path through
    the approved additive adapter.
9.  Record each candidate's source allocation, source-local score,
    normalized score, and reason for inclusion or exclusion.

Do not hard-code a permanent percentage split before the labeled dataset
exists. Phase 1 and Phase 2 must establish an initial configuration,
measure source starvation, and calibrate profile-specific minimums and
maximums.

At minimum, automated tests must prove that:

-   An eligible visual candidate can reach the shared shortlist even
    when its raw score is lower than an audio candidate's raw score.
-   An eligible transcript candidate can reach the shared shortlist even
    when audio candidates are numerous.
-   Audio candidates still receive a fair share and are not suppressed.
-   A source with no eligible candidates does not waste reserved slots.
-   Duplicate proposals from multiple sources are merged without losing
    provenance.
-   V2 OFF continues to use the existing shortlist behavior unchanged.

The quota mechanism must be implemented as a new selector or adapter
where possible. If it requires rewriting the existing `orchestrator.rs`
method body, stop and request explicit approval.

# 9. Event Duration and Output Clip Duration

These are separate concepts and must remain separate in the data model
and processing logic.

## 9.1 Event duration

Event duration is the time span of the meaningful event itself.

Examples, not fixed rules:

-   A hug may last 6--10 seconds.
-   A punchline may last 2--5 seconds.
-   A clutch sequence may last 12 seconds.
-   A useful podcast statement may last 25 seconds.

## 9.2 Output clip duration

Output clip duration is controlled by the user's existing target
duration setting:

-   Auto (AI).
-   15--30s.
-   30--60s.
-   60--90s.
-   90--180s.

The system must first locate the event, then construct a context window
around it.

Example:

``` text
Detected event:
  125.0s - 133.0s

Selected output duration:
  30-60 seconds

Possible output clip:
  108.0s - 148.0s
```

Final boundaries must respect source limits, the selected duration
preset, event completeness, and existing trim rules.

Do not force every event to occupy the full selected duration if that
would add irrelevant content. If the current output contract requires a
duration range, preserve that contract and explain any limitation before
changing it.

## 9.3 Boundary refinement

Boundary refinement must be a new optional method.

It may use event start/end estimates, speech sentence boundaries, audio
pauses, visual transitions, and context before/after the event.

It must not rewrite the existing FFmpeg extraction path. Refined
boundaries are passed to the existing extraction and Preview & Review
systems.

# 10. Per-Candidate Decision Trace

Every V2 candidate must have a diagnostic trace. This is internal
diagnostic data; it does not need to expose every technical detail in
the normal UI.

Required fields:

-   Candidate ID and source ID.
-   Start/end timestamp.
-   Event start/end timestamp, if available.
-   Proposed output start/end timestamp, if available.
-   Category profile and video goal.
-   Evidence sources.
-   Audio evidence values, if available.
-   Visual similarity/confidence, if available.
-   Transcript evidence, if available.
-   Score components and final score.
-   Confidence.
-   Duplicate/merge relationship.
-   Decision and rejection reason.
-   Model/provider identifier.
-   Processing duration.
-   Feature flag state.
-   Correlation/request ID.

Decision values:

-   `proposed`
-   `accepted_for_scoring`
-   `merged`
-   `selected`
-   `rejected`
-   `deferred`
-   `failed`

Rejection reason codes:

-   `invalid_timestamp`
-   `insufficient_context`
-   `below_quality_threshold`
-   `duplicate_event`
-   `overlap_same_event`
-   `duration_constraint`
-   `category_mismatch`
-   `low_confidence`
-   `source_media_unavailable`
-   `provider_failed`
-   `resource_unavailable`
-   `manual_user_rejection`

Do not use a generic `not_interesting` reason when a more precise reason
is available.

A candidate removed by overlap filtering must record the candidate it
overlapped and the exact overlap calculation.

# 11. Adaptive Candidate Backfill

## 11.1 Purpose

The target clip count is a user request, not a guarantee that the system
must lower quality to reach the number.

If the user requests 50 clips and only 31 candidates pass the quality
threshold, the system may search for more candidates. It must not
automatically weaken the threshold.

## 11.2 Required behavior

1.  Generate the initial candidate pool.
2.  Score and select valid candidates.
3.  Compare the valid count with the target.
4.  If below target, request additional candidates from available source
    regions.
5.  Avoid reprocessing evaluated windows where cache results are valid.
6.  Deduplicate against selected candidates and existing project clips.
7.  Re-score additional candidates using the same quality policy.
8.  Stop when the target is reached, no new eligible candidates remain,
    a configured resource/time limit is reached, or the user cancels.
9.  Report the actual count and why the target was not reached.

## 11.3 Quality guard

The system must not lower the minimum score automatically, remove
category relevance requirements, accept known duplicates to fill the
target, create invalid clips, change the selected duration preset, or
delete previous clips.

If the requested count cannot be reached, report the actual result, for
example:

``` text
Target: 50 clips
Created: 37 clips
Reason: No additional candidates passed the current quality and duplicate checks.
```

Use the app's localization conventions for the actual message.

## 11.4 Incremental generation

If the user already has 25 clips and changes the target to 50:

-   Keep the existing 25 clips.
-   Generate up to 25 additional valid clips.
-   Do not regenerate the existing 25.
-   Do not overwrite their trims, captions, timeline positions, or
    review decisions.
-   Deduplicate against the existing 25.
-   Record the new batch separately.
-   If only 9 additional candidates pass, add 9 and report 34 total.
-   Never delete existing clips automatically when the target count is
    reduced.

Use existing incremental generation functionality if it already
satisfies these requirements. Do not build a duplicate generator.

# 12. Model and Runtime Strategy

## 12.1 Existing models and services

The following components have been reported in the current project.
Phase 0 must verify the actual code and runtime path.

  -----------------------------------------------------------------------
  Component               Reported use            Requirement
  ----------------------- ----------------------- -----------------------
  Whisper                 Speech transcription    Preserve configuration

  Ollama `qwen2.5:1.5b`   Text/context candidate  Preserve configuration
                          evaluation              

  Existing CLIP           Presence and use        Audit before reuse
                          unverified              

  FFmpeg                  Media processing and    Preserve existing
                          extraction              pipeline

  Audio RMS/peak analysis Candidate discovery     Preserve as one
                                                  independent source
  -----------------------------------------------------------------------

Do not assume CLIP is present or used. Verify it in the repository and
runtime.

## 12.2 MobileViCLIP-Tiny

MobileViCLIP-Tiny is an optional feasibility candidate, not a mandatory
production dependency.

Use it only if:

-   Existing CLIP is absent or insufficient for visual candidate
    generation.
-   Code and model-weight licenses are checked.
-   Runtime can be isolated from the current Python Sidecar.
-   Windows or WSL2 compatibility is demonstrated.
-   Memory use is safe on the primary hardware.
-   Candidate recall benefit is measured on labeled examples.
-   Provider failure cannot destabilize the existing pipeline.

The first experiment should be a small visual retrieval spike, not a
full integration.

Do not install incompatible dependencies into the existing Python
Sidecar.

## 12.3 Explicitly deferred model

WeMM-Video-2B is out of scope for this version. Do not download,
install, load, or integrate it as part of this PRD.

## 12.4 Model promotion rule

No model may be promoted to production simply because it is available,
has a small parameter count, has a published benchmark, runs on RTX
3060, or looks promising on one video.

Promotion requires measured compatibility, quality benefit, resource
use, and regression safety on the primary target hardware.

# 13. Hardware Guard for GTX 1650 Ti 4 GB

## 13.1 Primary hardware

-   Intel Core i5-10300H.
-   NVIDIA GTX 1650 Ti Laptop GPU.
-   4 GB VRAM.
-   16 GB RAM.
-   512 GB SSD.
-   Windows.

This is the primary acceptance target.

## 13.2 Simple guard, not a full hardware router

The initial scope requires a small, predictable resource guard, not a
complete hardware orchestration platform.

Rules:

1.  Permit only one new heavy GPU inference task at a time.
2.  Read available VRAM before visual inference when the runtime exposes
    it.
3.  Reserve memory for Windows display, video playback, encoder use, and
    other applications.
4.  Do not start inference when available memory is below the configured
    safe threshold.
5.  Do not run new visual inference concurrently with another known
    heavy GPU model unless a measured safe configuration has been
    approved.
6.  Preserve existing Whisper and Ollama settings.
7.  Do not kill unrelated applications to free VRAM.
8.  If GPU resources are unavailable, defer the task or use an approved
    CPU fallback.
9.  If no safe fallback exists, skip the optional visual provider and
    use the existing pipeline.
10. Report the reason for waiting or skipping.

A conservative initial reserve may be configured around the greater of 1
GB or 25% of total VRAM. This is a starting guardrail, not a measured
guarantee. Tune it from GTX 1650 Ti measurements.

## 13.3 Resource wait states

The task system should distinguish:

-   `WaitingForGpuSlot`
-   `WaitingForVram`
-   `WaitingForCpu`
-   `WaitingForDisk`
-   `ProviderUnavailable`

The UI must explain the wait reason and elapsed time. Do not display
fabricated percentage progress while waiting.

## 13.4 Visual-analysis time budget

V2 must not perform unbounded dense visual sampling, especially on the
81-minute gaming source.

The time budget applies to the additional V2 visual-analysis work. It
must not change the runtime behavior of the existing V1 pipeline.

### Phase 1 measurement

On the primary GTX 1650 Ti 4 GB machine, measure:

-   Source duration.
-   Total V1 processing time for a comparable run.
-   V2 visual sampling time.
-   V2 visual inference time.
-   Total additional V2 wall-clock time.
-   Sampling density and number of frames/windows processed.
-   Peak VRAM and RAM.
-   CPU utilization.
-   UI responsiveness.
-   Cold-start and warm-cache behavior where relevant.

Use representative short, medium, and long sources, including the
approximately 81-minute gaming source when available, plus Podcast and
Comedy samples.

Calculate the measured visual-analysis ratio:

`R = visual_analysis_wall_time / source_video_duration`

Record P50 and P95 by profile and sampling configuration. Do not invent
a multiplier before these measurements exist.

After measurement, define a documented profile-aware multiplier
`alpha_profile` and an absolute safety cap:

`visual_budget = min(absolute_cap, alpha_profile * source_duration)`

The multiplier and absolute cap are configuration values backed by the
GTX 1650 Ti benchmark. They must not be copied from RTX 3060 results.

### Sampling behavior under time pressure

Use a two-level strategy:

1.  Coarse coverage across the full source using uniform temporal
    sampling, so visually meaningful low-audio events are not excluded
    solely because they have no audio peak.
2.  Fine sampling around promising windows identified by any available
    source: audio, transcript, visual novelty, or prior visual evidence.

When the budget approaches its limit:

-   Stop increasing dense sampling across low-priority regions.
-   Preserve the coarse coverage already allocated across the entire
    source.
-   Prioritize fine sampling using evidence from all available sources,
    not audio peaks alone.
-   Do not discard visual candidates already found.
-   Finish the current safe operation and stop the optional visual
    worker cleanly when the hard budget is reached.
-   Continue with valid audio/transcript candidates and the existing
    pipeline.
-   Tell the user that visual analysis was time-capped and report the
    actual completed coverage.

Do not fabricate progress or ETA. A time-capped partial result must not
be reported as a complete visual scan.

### Acceptance gate

The Phase 1 gate cannot pass until it reports:

-   The measured P50/P95 ratio.
-   The selected `alpha_profile` values.
-   The absolute cap.
-   The expected analysis budget for the 81-minute source.
-   The observed runtime on GTX 1650 Ti.
-   The fallback behavior when the cap is reached.

If the measured budget is not practical on the primary hardware, reduce
sampling density or restrict fine sampling. Do not hide the delay, block
the UI, or claim the feature is ready.

## 13.5 Secondary RTX 3060

RTX 3060 12 GB testing is optional and useful for comparison. It is not
a release gate. Results from RTX 3060 must not be presented as proof
that GTX 1650 Ti is safe or fast enough.

# 14. Preview & Review: Preserve Existing Workflow

Preview & Review is a permanent part of the product flow and must remain
intact.

AI Director finds and recommends candidates. Preview & Review gives the
user control. Finalization saves approved results.

``` mermaid
flowchart TD
    A[Select source and existing settings] --> B[AI analysis]
    B --> C[Candidate generation and ranking]
    C --> D[Preview candidate]
    D --> E[Review screen]
    E --> F{User decision}
    F -->|Approve| G[Keep candidate]
    F -->|Reject| H[Record rejection]
    F -->|Adjust trim| I[Preserve manual boundaries]
    I --> E
    H --> J[Continue review]
    G --> J
    J --> K{More candidates needed?}
    K -->|Yes| L[Adaptive backfill]
    L --> D
    K -->|No| M[Finalize approved clips]
```

## 14.1 Required invariants

-   Existing Preview & Review screens remain.
-   Existing video player implementation remains.
-   Existing controller lifecycle protections remain.
-   Preview must not require final export for every candidate
    navigation.
-   Keep the last valid preview visible while a new preview loads, where
    the current player architecture supports it.
-   A failed new preview must not destroy the previous valid preview.
-   Candidate backfill must not remove a candidate currently being
    reviewed.
-   A user's accepted/rejected decision must persist.
-   Manual trim changes must be preserved.
-   New candidates must be added without replacing existing reviewed
    candidates.
-   Existing project clips and edits must remain intact.
-   The user can return to Studio without losing valid review state.

## 14.2 Preview loading and failure indicators

Every triggered operation must provide clear feedback.

States:

-   Idle.
-   Loading.
-   Ready.
-   Waiting.
-   Failed.
-   Cancelled.

For slow operations, show current stage, elapsed time, a truthful ETA
only when measurable, reason for waiting, and a clear retry/fallback
action where appropriate.

Do not use a fake progress curve.

# 15. UI and Interaction Requirements

Preserve the current UI layout and controls. New UI is optional and must
be additive.

-   All existing controls must work with V2 OFF and ON.
-   No control may silently change its meaning.
-   An optional expandable V2 diagnostics section may show analysis
    mode, resolved profile, candidate counts by source, visual provider
    status, hardware wait reason, selected count, and top rejection
    reasons.
-   Do not expose internal stack traces in normal user-facing messages.
-   Disable duplicate submission while the same job is starting.
-   Do not block the Flutter UI isolate with media analysis.
-   Keep interactive editing higher priority than background analysis.
-   Avoid unnecessary full-screen rebuilds.
-   Preserve current player and timeline state during background tasks.
-   Use existing progress/event infrastructure where possible.

# 16. Cache and Data Integrity

## 16.1 New cache namespace

V2 caches must not overwrite or reinterpret existing V1 cache entries.

Follow actual repository workspace conventions. Proposed directory:

`workspace/analysis_v2/`

## 16.2 Cache key inputs

Where applicable, include:

-   Source media fingerprint.
-   Source duration and media metadata.
-   Frame/window timestamp.
-   Content profile.
-   Video goal.
-   Sampling configuration.
-   Model identifier and revision.
-   Preprocessing version.
-   Scoring version.

## 16.3 Cache rules

-   Do not reuse a result when model or preprocessing version differs.
-   Cache failures must not crash the existing pipeline.
-   Do not delete original media.
-   Do not delete final exports.
-   Do not delete existing user clips.
-   Do not silently invalidate V1 caches.
-   Cache cleanup must follow existing storage protections.

# 17. Progress, Cancellation, and Error Handling

New V2 work must expose real task stages.

Suggested stages:

-   `Queued`
-   `Preparing`
-   `AudioCandidates`
-   `TranscriptCandidates`
-   `VisualSampling`
-   `VisualCandidates`
-   `CandidateUnion`
-   `Scoring`
-   `DiversitySelection`
-   `BoundaryRefinement`
-   `AdaptiveBackfill`
-   `PreviewReady`
-   `Finalizing`
-   `Completed`
-   `Failed`
-   `Cancelled`
-   `WaitingForResource`

Use existing project conventions where possible.

Requirements:

-   Use existing task/event infrastructure if suitable.
-   Do not create a second global task system.
-   Use real progress data.
-   Show elapsed time.
-   Show ETA only if supported by measured stage duration.
-   Distinguish slow from stalled.
-   Support cancellation of new V2 tasks.
-   Do not cancel unrelated exports or jobs.
-   On V2 provider failure, fall back to the existing pipeline when
    safe.
-   Preserve last valid candidate and preview state.
-   Tell the user when V2 was skipped and the old pipeline was used.

# 18. Phase 0: Mandatory Repository and Event Trace

Phase 0 is a hard gate. It must finish before source-code changes.

## 18.1 No-code-change rule

During Phase 0:

-   Do not edit source files.
-   Do not change configuration.
-   Do not change thresholds.
-   Do not install packages.
-   Do not download model weights.
-   Do not migrate the database.
-   Do not regenerate clips.
-   Do not delete caches.

Read-only inspection and non-destructive diagnostics are allowed.

## 18.2 Repository audit

Identify actual file paths and symbols for:

-   AI Director entry point.
-   Gaming niche resolver.
-   Audio RMS and peak detection.
-   Candidate-window construction.
-   Candidate shortlist selection.
-   Overlap filtering.
-   Transcript candidate generation.
-   CLIP or visual model dependencies and call sites.
-   Ollama request and response parsing.
-   Scoring and ranking.
-   Incremental clip selection.
-   Clip extraction.
-   Preview generation.
-   Review persistence.
-   Task progress and cancellation.
-   Hardware profile and GPU resource information.
-   Existing tests and test commands.

Do not invent file paths or method names.

## 18.3 Locate and trace the specific Red Hulk hug event

Known source reference from the prior audit:

-   Source ID: `e44eae63-9821-4897-a8de-6ff868e2757b`
-   Reported source duration: `4886.92` seconds, approximately 81
    minutes.
-   Event description: GTA gameplay scene in which Red Hulk hugs another
    character.
-   Exact hug event interval: `NOT YET VERIFIED`.

Do not invent or assume the timestamp.

The previously reported selected Hulk-related clip range
`4660.7s–4751.4s` is not confirmed to be the missed hug event. Do not
use it as the ground-truth timestamp unless the actual video frames
confirm that it contains the hug.

### Timestamp discovery order

1.  Resolve the source ID through the existing local database and
    identify the original media path.
2.  Inspect source metadata, clip records, generated candidate records,
    transcript spans, pipeline logs, and prior analysis artifacts for
    references to Red Hulk or the interaction.
3.  Check whether the interaction appears in any existing selected or
    rejected candidate window.
4.  If metadata and logs do not identify it, perform read-only visual
    inspection of the source. Use coarse uniform temporal sampling or
    contact sheets across the full source duration. Do not restrict the
    search to audio peaks or transcript keywords.
5.  Inspect promising intervals at higher temporal resolution.
6.  Record the confirmed event start and end timestamps, the evidence
    used to locate them, and any remaining uncertainty.
7.  If more than one similar interaction exists, list the intervals and
    ask the owner to identify the intended event.

Read-only frame extraction and temporary contact-sheet generation are
allowed during Phase 0 if they do not modify source media, project data,
or production caches. Do not regenerate clips or alter the application.

If the local database or original media cannot be accessed, mark the
timestamp as `BLOCKED`, state exactly what is inaccessible, and ask the
owner for the original source file or an approximate time range. Do not
silently substitute the previously selected clip range.

### Trace the confirmed event

After the event interval is confirmed, trace it through every stage:

1.  Source timestamp and event interval.
2.  Audio RMS and local peak values.
3.  Whether an audio peak window was created.
4.  Whether the event overlaps an existing audio candidate.
5.  Whether a transcript span exists.
6.  Whether visual frames or embeddings were generated.
7.  Whether a candidate record was created.
8.  Whether it entered the source-specific shortlist.
9.  Whether it entered the shared shortlist.
10. Whether overlap filtering removed it.
11. Whether the LLM received it.
12. LLM decision and reason, if available.
13. Scoring result and source-specific score.
14. Whether incremental selection removed it.
15. Whether extraction was attempted.
16. Whether a final clip was persisted.

Use the existing trace table below and add the confirmed event interval
to every relevant record.

## 18.4 Verify the overlap hypothesis

Do not assume `0.45` is the cause.

For each candidate near the missed event:

-   Record start/end timestamps.
-   Calculate the exact overlap ratio using the actual implementation's
    formula.
-   Record the candidate that caused rejection.
-   Determine whether the candidates represent the same event or
    different events.
-   Compare the result using a diagnostic-only simulation.
-   Do not change production thresholds during Phase 0.

Evaluate the `5.0s` minimum gap against actual event timestamps too.

## 18.5 Verify CLIP

Search the actual repository and runtime for:

-   CLIP packages.
-   Model initialization.
-   Model checkpoint paths.
-   Frame preprocessing.
-   Image embedding calls.
-   Text embedding calls.
-   Similarity scoring.
-   Actual caller in the generation path.

Classify the result:

-   Present and used for candidate generation.
-   Present but used only for scoring.
-   Present but not called.
-   Dependency present but weights unavailable.
-   Not present.

## 18.6 Phase 0 deliverable

Create:

`docs/performance/AI_DIRECTOR_V2_PHASE0_AUDIT.md`

It must contain repository map, existing pipeline sequence, exact source
paths and method names, Hulk event trace, candidate counts at each
stage, confirmed Red Hulk event interval or explicit `BLOCKED` status,
timestamp discovery evidence, overlap calculations, current shortlist
capacity and scoring path, CLIP presence/use finding, source-specific
candidate counts, existing tests and baseline, GTX 1650 Ti constraints,
proposed additive integration point, protected files, changes requiring
approval, and a go/no-go recommendation for Phase 1.

Stop after the report. Wait for owner approval.

# 19. Implementation Phases

Do not implement all phases in one coding-agent run. Each phase has a
review gate.

## Phase 0: Trace and audit

-   Read-only repository and database inspection.
-   Resolve source ID `e44eae63-9821-4897-a8de-6ff868e2757b`.
-   Locate and confirm the Red Hulk hug interval. If the source is
    inaccessible, report `BLOCKED` and request the required media
    access.
-   Trace the confirmed interval through every current pipeline stage.
-   Verify the reported `k1` shortlist limit and audio-dominated
    scoring.
-   Verify CLIP presence/use and the overlap/min-gap hypotheses.
-   Record baseline and protected integration points.
-   No source-code or configuration changes.

Exit gate: owner approves the audit, event interval, and integration
proposal.

## Phase 1: Visual feasibility and time-budget spike

-   Reuse existing CLIP if verified usable.
-   Otherwise test MobileViCLIP-Tiny in an isolated environment.
-   Do not alter the existing Python Sidecar.
-   Use representative gaming, podcast, and comedy sources, including
    the 81-minute source when accessible.
-   Measure candidate recall, latency, RAM, VRAM, CPU, UI
    responsiveness, and additional wall-clock time.
-   Derive the GTX 1650 Ti visual-analysis multiplier and absolute cap.
-   Test coarse full-source coverage and fine sampling around promising
    regions.
-   Do not integrate into production yet.

Exit gate: evidence that the visual source adds useful candidates and
the measured time/resource budget is acceptable on the primary hardware.

## Phase 2: Candidate union and source-aware shortlist

-   Add a new candidate representation or adapter.
-   Connect existing audio candidates.
-   Connect transcript/context candidates.
-   Connect the approved visual candidate source.
-   Preserve evidence provenance.
-   Add timestamp normalization.
-   Add safe merge/deduplication.
-   Add rejection reasons.
-   Separate event duration from output clip duration.
-   Add profile-aware source quotas and source-score normalization.
-   Prove visual and transcript candidates cannot be starved by audio
    volume or raw-score scale.
-   Preserve existing selection and extraction methods unless a
    separately approved integration is required.

Exit gate: tests prove independent sources can produce candidates,
eligible candidates from each source reach the shared shortlist, and old
behavior remains unchanged with V2 OFF.

## Phase 3: Adaptive backfill

-   Add a new planner or adapter around existing incremental generation.
-   Search additional eligible windows.
-   Reuse valid cached results.
-   Deduplicate against existing clips.
-   Maintain the same quality threshold.
-   Stop safely when no valid candidates remain.
-   Preserve previous clips and manual edits.

Exit gate: 25-to-50 test passes without modifying the original 25 clips.

## Phase 4: Category resolver and full Auto Mode

-   Add Gaming, Podcast, and Comedy profiles.
-   Map all other categories to General.
-   Preserve all 15 categories.
-   Add explicit `Manual` and `Auto (AI)` modes.
-   Track default, auto-resolved, and user-override values separately.
-   Allow Auto Mode to resolve category, goal, duration, adaptive clip
    count, aspect ratio, existing crop mode, supported audio language,
    and an existing style template when available.
-   Keep manual field overrides in control.
-   Do not create a new template engine or new crop modes.
-   Keep old behavior when V2 is OFF.

Exit gate: full Auto Mode, field-level override, adaptive count, and
manual behavior tests pass.

## Phase 5: Preview, Review, and hardware validation

-   Verify candidate preview.
-   Verify accept/reject.
-   Verify manual trim preservation.
-   Verify backfill while reviewing.
-   Verify cancellation and failure messages.
-   Verify GTX 1650 Ti resource guard and visual time cap.
-   Verify V2 fallback to the old pipeline.
-   RTX 3060 comparison is optional.

Exit gate: owner approves release after primary hardware validation.

# 20. Testing Strategy

## 20.1 Golden examples

Create a small labeled dataset from videos the user owns or has
permission to process.

Initial groups:

-   Gaming.
-   Podcast.
-   Comedy.

The gaming set must include the Red Hulk interaction if the source and
timestamp are available.

For each labeled event, record source ID, event type, start/end
timestamp, relevant context range, category, video goal, reviewer notes,
and whether the event should be selected, retained as a candidate, or
rejected.

Where practical, use two reviewers and record disagreements. Do not
treat subjective labels as absolute truth.

## 20.2 Metrics

Measure before and after:

-   Candidate Recall@K.
-   Number of labeled events entering the candidate pool.
-   Number of candidates rejected at each stage.
-   Precision among reviewed final selections.
-   Duplicate rate.
-   Category relevance.
-   Temporal boundary quality.
-   Clip completeness.
-   Peak VRAM.
-   Peak RAM.
-   CPU usage.
-   Visual inference latency.
-   UI responsiveness during background analysis.
-   Backfill yield.

Do not set a fixed recall or IoU acceptance number before the baseline
dataset exists. First measure the baseline, then propose targets for
owner approval.

## 20.3 Required tests

### Unit tests

-   Candidate timestamp validation.
-   Candidate source provenance.
-   Candidate union.
-   Same-event merge.
-   Distinct-event preservation.
-   Overlap calculations.
-   Rejection reason recording.
-   Category resolution.
-   Manual override.
-   Event/output duration separation.
-   Adaptive backfill stop conditions.
-   Quality threshold preservation.
-   Hardware guard behavior.
-   Visual-analysis time-budget calculation and stop behavior.
-   Source-aware quota allocation and source-score normalization.
-   No-starvation guarantees for eligible visual/transcript candidates.
-   Auto Mode default-versus-explicit-user-choice tracking.
-   Field-level manual override and reset-to-Auto behavior.
-   Adaptive clip count under a quality threshold.
-   Crop-mode and template resolution using existing supported options.

### Integration tests

-   Existing audio candidates enter the union.
-   Transcript candidates enter the union.
-   Visual candidates enter the union.
-   One source can propose a candidate without the others.
-   V2 disabled uses the existing pipeline.
-   V2 provider failure falls back safely.
-   Candidate trace is available to diagnostics.
-   Eligible candidates from each active source reach the shared
    shortlist under the configured source quotas.
-   Visual analysis stops safely at its measured budget and retains
    coarse full-source coverage.
-   Existing Preview & Review can consume V2 candidates through the
    approved adapter.

### Regression tests

-   Existing category selections remain unchanged.
-   Existing duration presets remain unchanged.
-   Existing aspect ratio and crop behavior remain unchanged.
-   Existing custom prompt behavior remains unchanged when V2 is OFF.
-   Existing export behavior remains unchanged.
-   Existing clip records remain intact.
-   Existing trim/caption/timeline edits remain intact.
-   Existing player lifecycle tests continue to pass.

### Incremental generation tests

Scenario:

1.  Generate 25 clips.
2.  Review and manually trim several clips.
3.  Change target count to 50.
4.  Request additional clips.
5.  Verify original 25 clip IDs remain.
6.  Verify original trim and review decisions remain.
7.  Verify no duplicate candidate is added.
8.  Verify only additional valid candidates are generated.
9.  Verify an honest partial result if fewer than 25 new candidates pass
    quality checks.

### Hardware tests

On GTX 1650 Ti 4 GB:

-   Confirm only one new heavy GPU inference task runs at a time.
-   Confirm the configured VRAM reserve is respected.
-   Confirm the visual provider is deferred or skipped under pressure.
-   Confirm the editor remains responsive.
-   Confirm no out-of-memory crash occurs in the defined test.
-   Confirm CPU fallback behavior if supported.
-   Confirm the old pipeline still works if the visual provider is
    unavailable.

RTX 3060 testing is optional and must be reported separately.

# 21. Acceptance Criteria

The release is not complete until applicable criteria have evidence.

## 21.1 Compatibility and preservation

-   Existing AI Director code remains intact except for explicitly
    approved minimal integration points.
-   V2 is OFF by default.
-   Old behavior remains the default when V2 is OFF.
-   Existing API and database contracts are unchanged unless separately
    approved.
-   Existing FFmpeg and export behavior is unchanged.
-   Existing Preview & Review remains available.
-   No existing clip or manual edit is lost.

## 21.2 Candidate quality and shortlist fairness

-   Audio, visual, and transcript sources can independently propose
    candidates.
-   Candidate union retains source provenance.
-   A low-motion visual event is not automatically rejected.
-   The Red Hulk example is traced to a confirmed interval or explicitly
    marked `BLOCKED` with the reason.
-   Rejection reasons are available for each evaluated candidate.
-   Distinct nearby events are not removed solely because they are close
    in time.
-   Category scoring uses the selected category and goal.
-   Eligible visual and transcript candidates cannot be completely
    starved by audio candidates in the V2 shortlist.
-   Audio candidates retain a fair allocation.
-   Quality thresholds are not lowered to force target count.

## 21.3 Full Auto Mode

-   Auto Mode is an explicit user choice, not inferred from preselected
    UI defaults.
-   Manual remains the default mode.
-   Auto Mode can resolve category, goal, duration, adaptive clip count,
    supported aspect ratio, existing crop mode, supported audio
    language, and an existing style template when available.
-   A user override affects only that field.
-   Each overridden field can be returned to Auto.
-   All 15 existing category choices remain available in Manual Mode.
-   Auto Mode does not create new crop modes or a new template engine.
-   Auto count returns only eligible candidates and reports the actual
    count.

## 21.4 Hardware and time safety

-   GTX 1650 Ti is the primary validation device.
-   New heavy GPU inference is serialized.
-   Insufficient VRAM results in safe wait, skip, or approved fallback.
-   Existing Whisper and Ollama configuration is preserved.
-   Optional visual inference failure does not crash the old pipeline.
-   Phase 1 records P50/P95 visual-analysis ratios and the selected
    profile-specific multiplier and absolute cap.
-   The 81-minute source completes within the benchmark-derived budget,
    or the visual scan stops safely and reports partial coverage.
-   Coarse visual coverage is distributed across the full source and is
    not limited to audio-peak regions.

## 21.5 User experience

-   Existing settings remain functional.
-   Preview & Review remains the review stage.
-   Progress is truthful.
-   Loading, waiting, failure, time-cap, and cancellation states are
    visible.
-   Incremental generation preserves previous clips and manual edits.

# 22. Rollback

Rollback must be simple and non-destructive.

1.  Turn `CLIPFORGE_FLAG_AI_DIRECTOR_V2` OFF.
2.  Use the existing AI Director path.
3.  Preserve V2 diagnostic data for investigation unless the user
    requests cleanup.
4.  Do not delete source media, existing clips, exports, or V1 caches.
5.  Do not run a destructive migration.
6.  Do not uninstall existing dependencies.
7.  If the optional visual worker fails, disable that provider
    independently where supported.
8.  Record the error and correlation ID.

If rollback requires a database migration or destructive cleanup, the
implementation has violated this PRD and must stop for review.

# 23. Coding Agent Operating Rules

## 23.1 Before every phase

-   Read this entire PRD.
-   Read the Phase 0 audit.
-   Inspect current Git status.
-   Inspect current branch and recent commits.
-   Identify user changes in the working tree.
-   Never overwrite uncommitted user work.
-   List exact files planned for modification.
-   Explain why each file must change.
-   Identify protected existing functions.
-   Identify tests to run.

## 23.2 During implementation

-   Implement only the approved phase.
-   Add new methods and files where possible.
-   Keep changes small and reviewable.
-   Do not perform unrelated cleanup.
-   Do not reformat entire files.
-   Do not rename public symbols.
-   Do not alter stable behavior to make a test easier.
-   Do not weaken or delete tests.
-   Do not silently add dependencies.
-   Do not download model weights without approval.
-   Do not change existing model settings.
-   Do not change database schema without approval.
-   Do not change public API contracts without approval.
-   Do not change FFmpeg filter graphs without approval.
-   Stop if a required change conflicts with the additive-only rule.

## 23.3 After implementation

Run:

1.  Formatting checks relevant to changed files.
2.  Static analysis relevant to changed files.
3.  New unit tests.
4.  Existing targeted tests.
5.  Relevant integration tests.
6.  Full regression suite where feasible.
7.  Feature-flag-OFF tests.
8.  Failure/fallback tests.
9.  Hardware tests when running on the primary device.

Report actual commands and actual results. Never claim a test passed if
it was not run.

## 23.4 Required phase report

For each phase, report phase name, files added, files modified, existing
methods touched, reason each existing method was touched, feature flag
behavior, tests run, tests passed/failed, hardware used, performance
measurements, known limitations, rollback procedure, and whether owner
approval is required for the next phase.

Stop and wait for approval after each phase.

# 24. Coding Agent Prompt

Use the following prompt with the coding agent.

``` text
You are working on the existing ClipForge repository.

Read the complete document:
docs/performance/PRD_Clipper_AI_Director_v1.2_Focused_Additive_Optimization.md

MOST IMPORTANT RULE:
DO NOT REPLACE, REWRITE, REMOVE, RENAME, OR REFACTOR CODE THAT IS ALREADY WORKING WELL.

This is an additive-only optimization task.

The goal is to improve how ClipForge discovers interesting moments across
video categories while preserving the existing application, pipeline,
UI, Preview & Review, export behavior, and user data.

PROTECTED BEHAVIOR:
- Existing AI Director.
- Existing audio peak analysis.
- Existing Whisper configuration.
- Existing Ollama configuration.
- Existing FFmpeg filters and extraction pipeline.
- Existing API contracts.
- Existing database schema.
- Existing UI controls and defaults.
- Existing Preview & Review.
- Existing clip, trim, caption, timeline, and export data.
- Existing hardware detection and fallback behavior.

ALLOWED:
- New methods.
- New helper functions.
- New isolated modules.
- New adapters.
- New tests.
- New diagnostic traces.
- New cache namespace.
- New optional provider.
- Minimal feature-flagged integration point, only after explicit approval.

FEATURE FLAG:
CLIPFORGE_FLAG_AI_DIRECTOR_V2=false

The default must remain OFF.
If the flag is missing or invalid, use the existing pipeline.
If V2 fails, use the existing pipeline when safe.

IMPLEMENTATION ORDER:
1. Phase 0: read-only repository/database audit and locate the exact
   Red Hulk hug event in source
   e44eae63-9821-4897-a8de-6ff868e2757b.
2. Phase 1: visual feasibility spike using existing CLIP only if
   verified; otherwise evaluate MobileViCLIP-Tiny in isolation.
   Measure and define the GTX 1650 Ti visual-analysis time budget.
3. Phase 2: candidate union from independent audio, visual, and
   transcript sources, with per-candidate rejection reasons, separate
   event/output duration, and source-aware shortlist quotas.
4. Phase 3: quality-bounded adaptive backfill.
5. Phase 4: Gaming, Podcast, and Comedy profiles; General for other
   categories; explicit full Auto Mode with field-level manual overrides.
6. Phase 5: Preview & Review, hardware, time-cap, fallback, and
   regression validation.

Do not implement WeMM-Video-2B.
Do not create 15 specialized profiles.
Do not create a full hardware router.
Do not replace Preview & Review.
Do not force the requested clip count by lowering quality.
Do not create a new template engine or new crop modes.

PHASE 0 - READ ONLY:
- Do not edit source code.
- Do not install dependencies.
- Do not download model weights.
- Do not change configuration or thresholds.
- Resolve source ID e44eae63-9821-4897-a8de-6ff868e2757b and locate
  the original media path through the existing local database.
- Find the actual Red Hulk hug interval. The exact timestamp is
  currently NOT VERIFIED.
- Do not assume that the previously reported selected clip range
  4660.7s-4751.4s is the hug event. Confirm it from video frames.
- Inspect source metadata, existing clips/candidates, transcript,
  pipeline logs, and analysis artifacts.
- If needed, use read-only uniform temporal sampling/contact sheets
  across the full source. Do not search only audio peaks.
- If the source is inaccessible, report BLOCKED and ask the owner for
  the source file or approximate interval. Never invent a timestamp.
- Trace the confirmed event through audio, visual, transcript,
  candidate generation, source shortlist, shared shortlist, overlap
  filtering, LLM evaluation, ranking, incremental selection,
  extraction, and persistence.
- Record actual signal values and candidate counts at every stage.
- Verify whether CLIP exists and whether the real pipeline calls it.
- Verify whether overlap ratio 0.45 actually removed a distinct event.
- Verify whether the 5-second minimum gap is relevant.
- Verify the reported k1=(clip_count*4).clamp(20,80) shortlist
  capacity and audio-dominated scoring in the real code.
- Identify the smallest additive integration point.
- List protected files and functions.
- Produce:
  docs/performance/AI_DIRECTOR_V2_PHASE0_AUDIT.md

STOP after Phase 0 and wait for owner approval.

PHASE 1:
- Test the visual provider in isolation.
- Benchmark representative short, medium, and long videos on the
  GTX 1650 Ti, including the 81-minute source when accessible.
- Measure P50/P95 visual-analysis wall-time ratio, RAM, VRAM, CPU,
  and UI responsiveness.
- Derive the profile-specific time multiplier and absolute cap from
  measurements. Do not invent a multiplier in advance.
- Prove coarse coverage across the full source and safe fine sampling
  around promising regions.

If implementation requires changing an existing method body, public API,
database schema, FFmpeg filter graph, Whisper configuration, or Ollama
configuration, STOP and explain the exact reason. Do not proceed
without explicit approval.

Implement one approved phase at a time.
After each phase, run tests and report exact commands, results, files
changed, and remaining risks.
Never claim tests passed unless they were actually executed.
```

# 25. Final Product Decision

ClipForge will keep the existing Studio controls and all 15 category
choices.

The initial specialist intelligence will focus on Gaming, Podcast, and
Comedy. Other categories will use General until they have enough labeled
evaluation data.

The candidate system will combine independent audio, visual, and
transcript sources. Source-aware shortlist quotas will prevent visual
and transcript candidates from being eliminated merely because audio
candidates have higher raw scores or greater volume.

The system will separate event duration from output clip duration,
record candidate rejection reasons, and use adaptive backfill without
lowering quality.

Auto Mode will be an explicit setting. It can automatically resolve
supported category, goal, duration, clip count, aspect ratio, crop mode,
language, and existing style-template choices. Manual overrides always
win field by field. The current preselected UI values will not be
mistaken for deliberate manual choices.

Visual analysis will have a measured time budget based on GTX 1650 Ti
benchmarks. Coarse visual coverage must span the full source; fine
sampling can then prioritize promising windows. If the budget is
reached, V2 stops safely and reports partial visual coverage rather than
running without a bound.

The visual model path will be tested in this order:

1.  Existing CLIP, only if verified and usable.
2.  MobileViCLIP-Tiny, only as an isolated feasibility experiment.
3.  No large video-language model in this scope.

The primary hardware remains GTX 1650 Ti 4 GB. The first hardware
safeguard is simple: one new heavy GPU inference task at a time,
preserve a VRAM reserve, and safely defer or skip optional inference
when resources are insufficient.

Preview & Review remains unchanged as the user's quality-control
workflow.

**Governing rule: do not replace code that already works well. Add the
smallest safe capability around it, prove the benefit with tests and
measured evidence, and keep the existing pipeline available as the
default and fallback.**
