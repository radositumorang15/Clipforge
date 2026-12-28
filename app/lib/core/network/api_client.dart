// Klien HTTP menggunakan Dio untuk berkomunikasi dengan backend ClipForge.
// Endpoint dasar: http://<host_ip>:3000/api/v1

import 'package:dio/dio.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

/// Menentukan base URL backend ClipForge.
///
/// Secara default menggunakan `http://127.0.0.1:3000/api/v1`.
/// Untuk pengujian di Android fisik via kabel USB, jalankan perintah:
/// `adb reverse tcp:3000 tcp:3000`
///
/// Jika menggunakan Cloudflare Tunnel (tanpa kabel):
/// Ubah URL default ini menjadi URL publik tunnel Anda, misalnya:
/// `https://xxxx.trycloudflare.com/api/v1`
/// Base URL backend aktif (dipakai juga menurunkan URL WebSocket).
String resolveApiBaseUrl() => _resolveBaseUrl();

String _resolveBaseUrl() {
  const envUrl = String.fromEnvironment('API_BASE_URL');
  if (envUrl.isNotEmpty) {
    return envUrl;
  }

  // Jika berjalan di Windows / Desktop lokal (PC yang sama dengan backend),
  // selalu gunakan koneksi langsung ke 127.0.0.1:3000 tanpa melewati internet/tunnel
  if (!kIsWeb &&
      (defaultTargetPlatform == TargetPlatform.windows ||
       defaultTargetPlatform == TargetPlatform.linux ||
       defaultTargetPlatform == TargetPlatform.macOS)) {
    return 'http://127.0.0.1:3000/api/v1';
  }

  // Untuk Android fisik via Cloudflare Tunnel (disinkronkan otomatis oleh start-tunnel.ps1)
  return const String.fromEnvironment(
    'REMOTE_API_URL',
    defaultValue: 'http://127.0.0.1:3000/api/v1',
  );
}

/// Provider Dio tunggal untuk seluruh aplikasi.
final dioProvider = Provider<Dio>((ref) {
  final dio = Dio(
    BaseOptions(
      baseUrl: _resolveBaseUrl(),
      connectTimeout: const Duration(seconds: 30),
      receiveTimeout: const Duration(hours: 2),
      sendTimeout: const Duration(minutes: 45),
      headers: {
        'Content-Type': 'application/json',
        'Accept': 'application/json',
      },
    ),
  );

  // Interceptor korelasi sesi/request & penanganan error.
  dio.interceptors.add(_CorrelationAndErrorInterceptor());

  return dio;
});

/// Provider turunan yang menyediakan [ApiClient] siap pakai.
final apiClientProvider = Provider<ApiClient>((ref) {
  return ApiClient(ref.watch(dioProvider));
});

/// Pembungkus Dio dengan metode bantuan untuk endpoint ClipForge.
class ApiClient {
  const ApiClient(this._dio);

  final Dio _dio;

  Dio get dio => _dio;
  String get baseUrl => _dio.options.baseUrl;

  /// GET request.
  Future<Response<T>> get<T>(
    String path, {
    Map<String, dynamic>? queryParameters,
    Options? options,
    CancelToken? cancelToken,
  }) =>
      _dio.get<T>(
        path,
        queryParameters: queryParameters,
        options: options,
        cancelToken: cancelToken,
      );

  /// POST request.
  Future<Response<T>> post<T>(
    String path, {
    Object? data,
    Map<String, dynamic>? queryParameters,
    Options? options,
    CancelToken? cancelToken,
  }) =>
      _dio.post<T>(
        path,
        data: data,
        queryParameters: queryParameters,
        options: options,
        cancelToken: cancelToken,
      );

  /// PUT request.
  Future<Response<T>> put<T>(
    String path, {
    Object? data,
    Map<String, dynamic>? queryParameters,
    CancelToken? cancelToken,
  }) =>
      _dio.put<T>(
        path,
        data: data,
        queryParameters: queryParameters,
        cancelToken: cancelToken,
      );

  /// PATCH request.
  Future<Response<T>> patch<T>(
    String path, {
    Object? data,
    Map<String, dynamic>? queryParameters,
    CancelToken? cancelToken,
  }) =>
      _dio.patch<T>(
        path,
        data: data,
        queryParameters: queryParameters,
        cancelToken: cancelToken,
      );

  /// DELETE request.
  Future<Response<T>> delete<T>(
    String path, {
    Object? data,
    Map<String, dynamic>? queryParameters,
    CancelToken? cancelToken,
  }) =>
      _dio.delete<T>(
        path,
        data: data,
        queryParameters: queryParameters,
        cancelToken: cancelToken,
      );
}

// â”€â”€ Interceptor penanganan error â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€

/// ID sesi aplikasi stabil untuk korelasi log UI <-> Backend <-> FFmpeg (PRD §24.1).
final String kClipforgeSessionId =
    'cf_${DateTime.now().millisecondsSinceEpoch.toRadixString(36)}';

int _reqCounter = 0;

/// Interceptor penambah korelasi `X-Session-Id` & `X-Request-Id` serta pembungkus error.
class _CorrelationAndErrorInterceptor extends Interceptor {
  @override
  void onRequest(RequestOptions options, RequestInterceptorHandler handler) {
    _reqCounter++;
    options.headers.putIfAbsent('X-Session-Id', () => kClipforgeSessionId);
    options.headers.putIfAbsent(
      'X-Request-Id',
      () => '$kClipforgeSessionId-$_reqCounter',
    );
    handler.next(options);
  }

  @override
  void onError(DioException err, ErrorInterceptorHandler handler) {
    // Bungkus error Dio menjadi ApiException yang lebih informatif.
    final statusCode = err.response?.statusCode;
    final data = err.response?.data;
    final requestId = err.requestOptions.headers['X-Request-Id']?.toString();

    String? code;
    if (err.type == DioExceptionType.cancel) {
      code = 'CANCELLED';
    } else if (data is Map<String, dynamic>) {
      final errObj = data['error'];
      if (errObj is Map<String, dynamic> && errObj['code'] != null) {
        code = errObj['code'].toString();
      } else if (data['code'] != null) {
        code = data['code'].toString();
      }
    }

    String message;
    if (err.type == DioExceptionType.cancel) {
      message = 'Permintaan dibatalkan oleh pengguna.';
    } else if (data is Map<String, dynamic> && data.containsKey('message') && data['message'] != null) {
      message = data['message'].toString();
    } else if (data is Map<String, dynamic> && data.containsKey('error') && data['error'] != null) {
      final errObj = data['error'];
      if (errObj is Map<String, dynamic> && errObj.containsKey('message')) {
        message = errObj['message']?.toString() ?? errObj.toString();
      } else {
        message = errObj.toString();
      }
    } else if (err.type == DioExceptionType.connectionTimeout ||
        err.type == DioExceptionType.connectionError) {
      message = 'Koneksi ke backend ClipForge gagal (Port 3000). Pastikan backend aktif.';
    } else if (err.type == DioExceptionType.receiveTimeout ||
        err.type == DioExceptionType.sendTimeout) {
      message = 'Waktu permintaan ke backend habis (Timeout).';
    } else {
      message = err.message ?? 'Terjadi kesalahan komunikasi dengan server ClipForge.';
    }

    final apiError = ApiException(
      statusCode: statusCode,
      code: code,
      requestId: requestId,
      message: message,
      originalError: err,
    );

    handler.reject(
      DioException(
        requestOptions: err.requestOptions,
        response: err.response,
        type: err.type,
        error: apiError,
      ),
    );
  }
}

/// Exception khusus API ClipForge.
class ApiException implements Exception {
  const ApiException({
    this.statusCode,
    this.code,
    this.requestId,
    required this.message,
    this.originalError,
  });

  final int? statusCode;
  final String? code;
  final String? requestId;
  final String message;
  final DioException? originalError;

  /// Apakah dibatalkan oleh client atau server (`409 CANCELLED` / `DioExceptionType.cancel`).
  bool get isCancelled =>
      originalError?.type == DioExceptionType.cancel || code == 'CANCELLED';

  /// Apakah error ini karena tidak ada koneksi ke server.
  bool get isConnectionError =>
      originalError?.type == DioExceptionType.connectionTimeout ||
      originalError?.type == DioExceptionType.connectionError;

  /// Apakah error ini karena timeout.
  bool get isTimeout =>
      originalError?.type == DioExceptionType.receiveTimeout ||
      originalError?.type == DioExceptionType.sendTimeout;

  @override
  String toString() {
    if (statusCode != null) {
      return 'ApiException ($statusCode): $message';
    }
    return 'ApiException: $message';
  }
}
