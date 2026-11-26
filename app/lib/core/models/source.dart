// Model data Source — merepresentasikan video sumber yang diimpor.
// Lihat PRD untuk deskripsi lengkap entitas Source.

/// Status proses ingest video sumber.
enum SourceStatus {
  pending,
  ingesting,
  ready,
  failed;

  /// Membuat enum dari string JSON.
  static SourceStatus fromJson(String value) => switch (value) {
        'pending' => SourceStatus.pending,
        'ingesting' => SourceStatus.ingesting,
        'ready' => SourceStatus.ready,
        'failed' => SourceStatus.failed,
        _ => SourceStatus.pending,
      };

  /// Konversi ke string untuk JSON.
  String toJson() => name;
}

/// Video sumber yang diimpor ke dalam proyek.
class Source {
  const Source({
    required this.id,
    required this.filePath,
    required this.fileName,
    required this.status,
    this.durationSec,
    this.resolutionWidth,
    this.resolutionHeight,
    this.language,
    this.generatedCount = 0,
    this.targetClipCount,
    this.latestBatch,
    required this.createdAt,
    this.updatedAt,
  });

  /// Identifier unik (UUID).
  final String id;

  /// Path lengkap ke file video di disk.
  final String filePath;

  /// Nama file (termasuk ekstensi).
  final String fileName;

  /// Status proses ingest.
  final SourceStatus status;

  /// Durasi video dalam detik.
  final double? durationSec;

  /// Lebar resolusi video (piksel).
  final int? resolutionWidth;

  /// Tinggi resolusi video (piksel).
  final int? resolutionHeight;

  /// Kode bahasa ucapan (misalnya "id", "en").
  final String? language;

  /// Jumlah klip yang sudah tersedia di project saat ini.
  final int generatedCount;

  /// Target jumlah klip yang tersimpan di options proyek.
  final int? targetClipCount;

  /// Informasi batch generasi terakhir (status, reason, generated_count, dll).
  final Map<String, dynamic>? latestBatch;

  /// Waktu pembuatan record.
  final DateTime createdAt;

  /// Waktu terakhir diperbarui.
  final DateTime? updatedAt;

  /// Membuat [Source] dari Map JSON.
  factory Source.fromJson(Map<String, dynamic> json) {
    final fullPath = (json['path'] ?? json['file_path'] ?? '') as String;
    final splitParts = fullPath.split(RegExp(r'[/\\]'));
    final name = (json['file_name'] ?? (splitParts.isNotEmpty ? splitParts.last : '')) as String;
    final statusStr = (json['status'] ?? 'pending') as String;
    final duration = (json['duration_s'] ?? json['duration_sec'] as num?)?.toDouble();
    final genCount = ((json['generated_count'] ?? json['clip_count']) as num?)?.toInt() ?? 0;
    final opts = json['options'] is Map
        ? Map<String, dynamic>.from(json['options'] as Map)
        : null;
    final targetCount = (json['target_clip_count'] as num?)?.toInt() ??
        (opts?['target_clip_count'] as num?)?.toInt() ??
        (opts?['clip_count'] as num?)?.toInt();
    final batch = json['latest_batch'] is Map
        ? Map<String, dynamic>.from(json['latest_batch'] as Map)
        : null;

    return Source(
      id: (json['id'] ?? '') as String,
      filePath: fullPath,
      fileName: name.isNotEmpty ? name : 'Video Sumber',
      status: SourceStatus.fromJson(statusStr),
      durationSec: duration,
      resolutionWidth: json['resolution_width'] as int?,
      resolutionHeight: json['resolution_height'] as int?,
      language: json['language'] as String?,
      generatedCount: genCount,
      targetClipCount: targetCount,
      latestBatch: batch,
      createdAt: json['created_at'] != null
          ? DateTime.tryParse(json['created_at'].toString()) ?? DateTime.now()
          : DateTime.now(),
      updatedAt: json['updated_at'] != null
          ? DateTime.tryParse(json['updated_at'].toString())
          : null,
    );
  }

  /// Konversi ke Map JSON.
  Map<String, dynamic> toJson() {
    return {
      'id': id,
      'file_path': filePath,
      'file_name': fileName,
      'status': status.toJson(),
      if (durationSec != null) 'duration_sec': durationSec,
      if (resolutionWidth != null) 'resolution_width': resolutionWidth,
      if (resolutionHeight != null) 'resolution_height': resolutionHeight,
      if (language != null) 'language': language,
      'generated_count': generatedCount,
      if (targetClipCount != null) 'target_clip_count': targetClipCount,
      if (latestBatch != null) 'latest_batch': latestBatch,
      'created_at': createdAt.toIso8601String(),
      if (updatedAt != null) 'updated_at': updatedAt!.toIso8601String(),
    };
  }

  /// Membuat salinan dengan field yang diperbarui.
  Source copyWith({
    String? id,
    String? filePath,
    String? fileName,
    SourceStatus? status,
    double? durationSec,
    int? resolutionWidth,
    int? resolutionHeight,
    String? language,
    int? generatedCount,
    int? targetClipCount,
    Map<String, dynamic>? latestBatch,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) {
    return Source(
      id: id ?? this.id,
      filePath: filePath ?? this.filePath,
      fileName: fileName ?? this.fileName,
      status: status ?? this.status,
      durationSec: durationSec ?? this.durationSec,
      resolutionWidth: resolutionWidth ?? this.resolutionWidth,
      resolutionHeight: resolutionHeight ?? this.resolutionHeight,
      language: language ?? this.language,
      generatedCount: generatedCount ?? this.generatedCount,
      targetClipCount: targetClipCount ?? this.targetClipCount,
      latestBatch: latestBatch ?? this.latestBatch,
      createdAt: createdAt ?? this.createdAt,
      updatedAt: updatedAt ?? this.updatedAt,
    );
  }

  /// Label resolusi yang mudah dibaca, misalnya "1920×1080".
  String? get resolutionLabel {
    if (resolutionWidth != null && resolutionHeight != null) {
      return '$resolutionWidth×$resolutionHeight';
    }
    return null;
  }

  @override
  bool operator ==(Object other) =>
      identical(this, other) || (other is Source && other.id == id);

  @override
  int get hashCode => id.hashCode;

  @override
  String toString() => 'Source($id, $fileName, ${status.name})';
}
