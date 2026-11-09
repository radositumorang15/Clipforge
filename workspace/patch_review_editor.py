import re

# 1. Patch ReviewScreen
with open(r'app/lib/features/review/screens/review_screen.dart', 'r', encoding='utf-8') as f:
    review_code = f.read()

# Add _boundsClip
target_bounds = '''  bool _isTrimming = false;
  final Map<String, Clip> _trimOverrides = {};'''

replace_bounds = '''  bool _isTrimming = false;
  final Map<String, Clip> _trimOverrides = {};
  Clip? _boundsClip;'''

assert target_bounds in review_code, 'Target bounds not found'
review_code = review_code.replace(target_bounds, replace_bounds, 1)

# In _setupVideoForClip, set _boundsClip = clip; before early return
target_setup = '''  Future<void> _setupVideoForClip(Clip clip, {bool forceReload = false}) async {
    if (!forceReload && _loadedClipId == clip.id && _videoController != null) {
      return;
    }'''

replace_setup = '''  Future<void> _setupVideoForClip(Clip clip, {bool forceReload = false}) async {
    _boundsClip = clip;
    if (!forceReload && _loadedClipId == clip.id && _videoController != null) {
      return;
    }'''

assert target_setup in review_code, 'Target setup not found'
review_code = review_code.replace(target_setup, replace_setup, 1)

# In listener, use final c = _boundsClip ?? clip;
target_listener = '''        final pos = newController.value.position;
        final start = Duration(milliseconds: clip.startMs);
        final end = Duration(milliseconds: clip.endMs);'''

replace_listener = '''        final c = _boundsClip ?? clip;
        final pos = newController.value.position;
        final start = Duration(milliseconds: c.startMs);
        final end = Duration(milliseconds: c.endMs);'''

assert target_listener in review_code, 'Target listener not found'
review_code = review_code.replace(target_listener, replace_listener, 1)

# In _handleTrim, set _boundsClip = updated;
target_trim = '''        final updated = clip.copyWith(
          startMs: newStart,
          endMs: newEnd,
          durationMs: newEnd - newStart,
        );
        setState(() {'''

replace_trim = '''        final updated = clip.copyWith(
          startMs: newStart,
          endMs: newEnd,
          durationMs: newEnd - newStart,
        );
        _boundsClip = updated;
        setState(() {'''

assert target_trim in review_code, 'Target trim not found'
review_code = review_code.replace(target_trim, replace_trim, 1)

# In build, add skipLoadingOnReload: true, skipLoadingOnRefresh: true,
target_when = '''    return clipsAsync.when(
      loading: () => const Scaffold('''

replace_when = '''    return clipsAsync.when(
      skipLoadingOnReload: true,
      skipLoadingOnRefresh: true,
      loading: () => const Scaffold('''

assert target_when in review_code, 'Target when not found'
review_code = review_code.replace(target_when, replace_when, 1)

with open(r'app/lib/features/review/screens/review_screen.dart', 'w', encoding='utf-8') as f:
    f.write(review_code)

print('ReviewScreen patched successfully')

# 2. Patch EditorScreen
with open(r'app/lib/features/editor/screens/editor_screen.dart', 'r', encoding='utf-8') as f:
    editor_code = f.read()

target_editor_setup = '''    if (_loadedVideoUrl == previewUrl &&
        _loadedClipId == clip.id &&
        _loadedStartMs == clip.startMs &&
        _loadedEndMs == clip.endMs &&
        _videoController != null) {
      return;
    }'''

replace_editor_setup = '''    if (_loadedVideoUrl == previewUrl &&
        _loadedClipId == clip.id &&
        _videoController != null) {
      final pos = _videoController!.value.position.inMilliseconds;
      if (pos < clip.startMs || pos >= clip.endMs) {
        _videoController!.seekTo(Duration(milliseconds: clip.startMs));
      }
      return;
    }'''

assert target_editor_setup in editor_code, 'Target editor setup not found'
editor_code = editor_code.replace(target_editor_setup, replace_editor_setup, 1)

# In _onVideoTick, add _isPlaying = controller.value.isPlaying
target_tick = '''  void _onVideoTick() {
    final controller = _videoController;
    final clip = _currentClip;
    if (controller == null || clip == null || !mounted) return;

    final posMs = controller.value.position.inMilliseconds;'''

replace_tick = '''  void _onVideoTick() {
    final controller = _videoController;
    final clip = _currentClip;
    if (controller == null || clip == null || !mounted) return;

    final isPlaying = controller.value.isPlaying;
    if (isPlaying != _isPlaying) {
      setState(() => _isPlaying = isPlaying);
    }

    final posMs = controller.value.position.inMilliseconds;'''

assert target_tick in editor_code, 'Target tick not found'
editor_code = editor_code.replace(target_tick, replace_tick, 1)

with open(r'app/lib/features/editor/screens/editor_screen.dart', 'w', encoding='utf-8') as f:
    f.write(editor_code)

print('EditorScreen patched successfully')

