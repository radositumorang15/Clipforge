// Klien WebSocket untuk menerima event real-time dari backend ClipForge.
// Endpoint diturunkan dari API_BASE_URL: http->ws, https->wss, path /ws
// di origin yang sama. Fallback desktop lokal: ws://127.0.0.1:3000/ws
// Event yang didukung: job.progress, job.done, job.failed

import 'dart:async';
import 'dart:convert';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:web_socket_channel/web_socket_channel.dart';

import 'api_client.dart';

/// Event WebSocket yang diterima dari backend.
class WsEvent {
  const WsEvent({
    required this.type,
    required this.payload,
    this.eventSequence,
  });

  /// Tipe event, misalnya "job.progress", "job.done", "job.failed".
  final String type;

  /// Data mentah dari server.
  final Map<String, dynamic> payload;
  final int? eventSequence;

  /// Membuat WsEvent dari pesan JSON mentah.
  factory WsEvent.fromJson(Map<String, dynamic> json) {
    return WsEvent(
      type: json['type'] as String? ?? 'unknown',
      payload: json['payload'] as Map<String, dynamic>? ?? json,
      eventSequence: (json['event_sequence'] as num?)?.toInt(),
    );
  }

  @override
  String toString() => 'WsEvent($type, $payload)';
}

/// Status koneksi WebSocket.
enum WsConnectionState {
  disconnected,
  connecting,
  connected,
  reconnecting,
}

/// Klien WebSocket dengan logika reconnect otomatis.
/// Turunkan URL WebSocket dari base URL API (mis.
/// https://host/api/v1 -> wss://host/ws). Bila base URL tidak valid,
/// fallback ke daemon lokal seperti perilaku lama.
String resolveWsUrl() {
  final uri = Uri.tryParse(resolveApiBaseUrl());
  if (uri == null || uri.host.isEmpty) {
    return 'ws://127.0.0.1:3000/ws';
  }
  final scheme = uri.scheme == 'https' ? 'wss' : 'ws';
  return Uri(
    scheme: scheme,
    host: uri.host,
    port: uri.hasPort ? uri.port : null,
    path: '/ws',
  ).toString();
}

class WsClient {
  WsClient({
    String? url,
    this.maxReconnectAttempts = 10,
    this.initialReconnectDelay = const Duration(seconds: 1),
    this.maxReconnectDelay = const Duration(seconds: 30),
  }) : url = url ?? resolveWsUrl();

  final String url;
  final int maxReconnectAttempts;
  final Duration initialReconnectDelay;
  final Duration maxReconnectDelay;

  WebSocketChannel? _channel;
  StreamSubscription<dynamic>? _subscription;
  Timer? _reconnectTimer;
  int _reconnectAttempts = 0;

  // ── Stream controller untuk event dan status ──────────────────────────────

  final _eventController = StreamController<WsEvent>.broadcast();
  final _stateController =
      StreamController<WsConnectionState>.broadcast();

  /// Stream event dari server.
  Stream<WsEvent> get events => _eventController.stream;

  /// Stream perubahan status koneksi.
  Stream<WsConnectionState> get connectionState => _stateController.stream;

  WsConnectionState _currentState = WsConnectionState.disconnected;

  /// Status koneksi saat ini.
  WsConnectionState get currentState => _currentState;

  // ── Koneksi ────────────────────────────────────────────────────────────────

  /// Memulai koneksi WebSocket. Aman dipanggil berulang kali.
  void connect() {
    if (_currentState == WsConnectionState.connected ||
        _currentState == WsConnectionState.connecting) {
      return;
    }

    _setConnectionState(WsConnectionState.connecting);
    _doConnect();
  }

  void _doConnect() {
    try {
      _channel = WebSocketChannel.connect(Uri.parse(url));

      _subscription = _channel!.stream.listen(
        _onMessage,
        onError: _onError,
        onDone: _onDone,
      );

      _setConnectionState(WsConnectionState.connected);
      _reconnectAttempts = 0;
    } catch (e) {
      _scheduleReconnect();
    }
  }

  /// Menutup koneksi dan menghentikan reconnect otomatis.
  void disconnect() {
    _reconnectTimer?.cancel();
    _reconnectTimer = null;
    _reconnectAttempts = 0;
    _subscription?.cancel();
    _channel?.sink.close();
    _channel = null;
    _setConnectionState(WsConnectionState.disconnected);
  }

  /// Mengirim pesan JSON ke server.
  void send(Map<String, dynamic> message) {
    if (_currentState != WsConnectionState.connected) return;
    _channel?.sink.add(jsonEncode(message));
  }

  /// Membebaskan semua resource. Panggil saat dispose.
  void dispose() {
    disconnect();
    _eventController.close();
    _stateController.close();
  }

  // ── Handler internal ───────────────────────────────────────────────────────

  void _onMessage(dynamic raw) {
    try {
      final data = jsonDecode(raw as String) as Map<String, dynamic>;
      _eventController.add(WsEvent.fromJson(data));
    } catch (_) {
      // Abaikan pesan yang tidak bisa di-parse.
    }
  }

  void _onError(Object error) {
    _scheduleReconnect();
  }

  void _onDone() {
    if (_currentState != WsConnectionState.disconnected) {
      _scheduleReconnect();
    }
  }

  void _scheduleReconnect() {
    _subscription?.cancel();
    _channel = null;

    if (_reconnectAttempts >= maxReconnectAttempts) {
      _setConnectionState(WsConnectionState.disconnected);
      return;
    }

    _setConnectionState(WsConnectionState.reconnecting);

    // Exponential backoff dengan batas maksimal.
    final delay = Duration(
      milliseconds: (initialReconnectDelay.inMilliseconds *
              (1 << _reconnectAttempts))
          .clamp(0, maxReconnectDelay.inMilliseconds),
    );

    _reconnectAttempts++;

    _reconnectTimer?.cancel();
    _reconnectTimer = Timer(delay, _doConnect);
  }

  void _setConnectionState(WsConnectionState state) {
    if (_currentState == state) return;
    _currentState = state;
    _stateController.add(state);
  }
}

// ── Riverpod providers ───────────────────────────────────────────────────────

/// Provider tunggal untuk klien WebSocket.
final wsClientProvider = Provider<WsClient>((ref) {
  final client = WsClient();
  client.connect();
  ref.onDispose(() => client.dispose());
  return client;
});

/// Stream provider untuk event WebSocket.
final wsEventsProvider = StreamProvider<WsEvent>((ref) {
  final client = ref.watch(wsClientProvider);
  return client.events;
});

/// Stream provider untuk status koneksi WebSocket.
final wsConnectionStateProvider = StreamProvider<WsConnectionState>((ref) {
  final client = ref.watch(wsClientProvider);
  return client.connectionState;
});
