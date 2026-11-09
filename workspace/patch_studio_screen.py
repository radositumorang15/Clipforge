import re

with open(r'app/lib/features/studio/screens/studio_screen.dart', 'r', encoding='utf-8') as f:
    code = f.read()

# 1. Update _checkForActiveJob
old_check = '''        final jobId = data['job_id'] as String?;
        final sourceId = data['source_id'] as String?;'''

new_check = '''        final jobId = (data['job_id'] ?? data['id']) as String?;
        final sourceId = data['source_id'] as String?;'''

assert old_check in code, 'Could not find jobId assignment in _checkForActiveJob'
code = code.replace(old_check, new_check, 1)

old_source_block = '''        if (sourceId != null) {
          ref.read(activeSourceIdProvider.notifier).setSourceId(sourceId);
        }'''

new_source_block = '''        if (sourceId != null) {
          ref.read(activeSourceIdProvider.notifier).setSourceId(sourceId);

          // Jika klip sudah tersedia di backend untuk source ini, jangan tahan UI dalam loading
          try {
            final clipsRes = await apiClient.get<dynamic>('/sources/$sourceId/clips');
            if (clipsRes.data is List && (clipsRes.data as List).isNotEmpty) {
              setState(() {
                _isProcessing = false;
                _activeJobId = null;
                _updateStageUI('done', 1.0, 'Pipeline Selesai! Kandidat klip siap direview.');
              });
              return;
            }
          } catch (_) {}
        }'''

assert old_source_block in code, 'Could not find sourceId block in _checkForActiveJob'
code = code.replace(old_source_block, new_source_block, 1)

# 2. Update _pollJob
poll_target = '''        if (sourceId != null) {
          ref.read(activeSourceIdProvider.notifier).setSourceId(sourceId);
        }

        if (jobState == 'running' || jobState == 'queued') {'''

poll_replace = '''        if (sourceId != null) {
          ref.read(activeSourceIdProvider.notifier).setSourceId(sourceId);

          // Jika backend sudah menghasilkan klip untuk source ini, selesaikan polling
          if (jobState == 'running' || jobState == 'queued') {
            try {
              final clipsRes = await apiClient.get<dynamic>('/sources/$sourceId/clips');
              if (clipsRes.data is List && (clipsRes.data as List).isNotEmpty) {
                isJobFinished = true;
                setState(() {
                  _jobLogs = logs;
                  _updateStageUI('done', 1.0, 'Pipeline Berhasil! Kandidat klip siap direview.');
                  _isProcessing = false;
                  _activeJobId = null;
                });
                _scrollToBottomLogs();
                break;
              }
            } catch (_) {}
          }
        }

        if (jobState == 'running' || jobState == 'queued') {'''

assert poll_target in code, 'Could not find poll_target in _pollJob'
code = code.replace(poll_target, poll_replace, 1)

with open(r'app/lib/features/studio/screens/studio_screen.dart', 'w', encoding='utf-8') as f:
    f.write(code)

print('app/lib/features/studio/screens/studio_screen.dart patched successfully')

