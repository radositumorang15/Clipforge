import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../models/motion_text_layout.dart';
import '../network/api_client.dart';

/// Teks motion klip beserta posisi efektifnya (otomatis / hasil geser pengguna yang sudah tersimpan).
final motionTextLayoutProvider = FutureProvider.autoDispose
    .family<MotionTextLayout, String>((ref, clipId) async {
  final api = ref.watch(apiClientProvider);
  final res = await api.get<Map<String, dynamic>>('/clips/$clipId/text-layout');
  return MotionTextLayout.fromJson(res.data ?? const {});
});
