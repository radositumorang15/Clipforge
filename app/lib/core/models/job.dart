// Model data Job — merepresentasikan tugas pemrosesan di pipeline.
// Lihat PRD untuk deskripsi lengkap entitas Job.

/// Tipe pekerjaan dalam pipeline.
enum JobType {
  ingest,
  transcribe,
  analyze,
  render,
  upload;

  /// Membuat enum dari string JSON.
  static JobType fromJson(String value) => switch (value) {
        'ingest' => JobType.ingest,
        'transcribe' => JobType.transcribe,
        'analyze' => JobType.analyze,
        'render' => JobType.render,
        'upload' => JobType.upload,
        _ => JobType.ingest,
      };

  /// Konversi ke string untuk JSON.
  String toJson() => name;

  /// Label yang mudah dibaca untuk ditampilkan ke pengguna.
  String get label => switch (this) {
        ingest => 'Ingest',
        transcribe => 'Transkripsi',
        analyze => 'Analisis',
        render => 'Render',
        upload => 'Upload',
      };
}

/// Status eksekusi job.
enum JobStatus {
  queued,
  running,
  done,
  failed;

  /// Membuat enum dari string JSON.
  static JobStatus fromJson(String value) => switch (value) {
        'queued' => JobStatus.queued,
        'running' => JobStatus.running,
        'done' => JobStatus.done,
        'failed' => JobStatus.failed,
        _ => JobStatus.queued,
      };

  /// Konversi ke string untuk JSON.
  String toJson() => name;
}

/// Tugas pemrosesan di pipeline ClipForge.
class Job {
  const Job({
    required this.id,
    required this.sourceId,
    this.clipId,
    required this.jobType,
    required this.status,
    this.progress = 0.0,
    this.errorMessage,
    this.currentStage,
    required this.createdAt,
    this.updatedAt,
  });

  /// Identifier unik (UUID).
  final String id;

  /// ID video sumber terkait.
  final String sourceId;

  /// ID klip terkait (opsional, hanya untuk render/upload).
  final String? clipId;

  /// Tipe pekerjaan.
  final JobType jobType;

  /// Status eksekusi.
  final JobStatus status;

  /// Progres 0.0 sampai 1.0.
  final double progress;

  /// Pesan error jika status failed.
  final String? errorMessage;

  /// Tahap saat ini (misalnya "extracting_audio", "running_whisper").
  final String? currentStage;

  /// Waktu pembuatan record.
  final DateTime createdAt;

  /// Waktu terakhir diperbarui.
  final DateTime? updatedAt;

  /// Membuat [Job] dari Map JSON.
  factory Job.fromJson(Map<String, dynamic> json) {
    return Job(
      id: json['id'] as String,
      sourceId: json['source_id'] as String,
      clipId: json['clip_id'] as String?,
      jobType: JobType.fromJson(json['job_type'] as String),
      status: JobStatus.fromJson(json['status'] as String),
      progress: (json['progress'] as num?)?.toDouble() ?? 0.0,
      errorMessage: json['error_message'] as String?,
      currentStage: json['current_stage'] as String?,
      createdAt: DateTime.parse(json['created_at'] as String),
      updatedAt: json['updated_at'] != null
          ? DateTime.parse(json['updated_at'] as String)
          : null,
    );
  }

  /// Konversi ke Map JSON.
  Map<String, dynamic> toJson() {
    return {
      'id': id,
      'source_id': sourceId,
      if (clipId != null) 'clip_id': clipId,
      'job_type': jobType.toJson(),
      'status': status.toJson(),
      'progress': progress,
      if (errorMessage != null) 'error_message': errorMessage,
      if (currentStage != null) 'current_stage': currentStage,
      'created_at': createdAt.toIso8601String(),
      if (updatedAt != null) 'updated_at': updatedAt!.toIso8601String(),
    };
  }

  /// Membuat salinan dengan field yang diperbarui.
  Job copyWith({
    String? id,
    String? sourceId,
    String? clipId,
    JobType? jobType,
    JobStatus? status,
    double? progress,
    String? errorMessage,
    String? currentStage,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) {
    return Job(
      id: id ?? this.id,
      sourceId: sourceId ?? this.sourceId,
      clipId: clipId ?? this.clipId,
      jobType: jobType ?? this.jobType,
      status: status ?? this.status,
      progress: progress ?? this.progress,
      errorMessage: errorMessage ?? this.errorMessage,
      currentStage: currentStage ?? this.currentStage,
      createdAt: createdAt ?? this.createdAt,
      updatedAt: updatedAt ?? this.updatedAt,
    );
  }

  /// Apakah job sedang berjalan.
  bool get isRunning => status == JobStatus.running;

  /// Apakah job sudah selesai (berhasil atau gagal).
  bool get isFinished =>
      status == JobStatus.done || status == JobStatus.failed;

  /// Apakah job gagal.
  bool get isFailed => status == JobStatus.failed;

  /// Progres dalam persen (0–100).
  int get progressPercent => (progress * 100).round().clamp(0, 100);

  @override
  bool operator ==(Object other) =>
      identical(this, other) || (other is Job && other.id == id);

  @override
  int get hashCode => id.hashCode;

  @override
  String toString() =>
      'Job($id, ${jobType.name}, ${status.name}, $progressPercent%)';
}
