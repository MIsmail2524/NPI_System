// HTTP client for the RetailOS API. The access token lives in memory; the refresh
// token is handed to [TokenStore] (Android Keystore in the app).

import 'dart:convert';

import 'package:http/http.dart' as http;

import 'wire.dart';

class ApiException implements Exception {
  ApiException(this.status, this.code);

  final int status;
  final String code;

  /// Retrying later may succeed (server trouble). Network failures surface
  /// as other exception types and are always transient.
  bool get transient => status >= 500;

  @override
  String toString() => 'Server error $status ($code)';
}

class NotLoggedIn implements Exception {
  @override
  String toString() => 'Please log in again.';
}

abstract class TokenStore {
  Future<String?> readRefreshToken();
  Future<void> writeRefreshToken(String? token);
}

class MemoryTokenStore implements TokenStore {
  String? _token;
  @override
  Future<String?> readRefreshToken() async => _token;
  @override
  Future<void> writeRefreshToken(String? token) async => _token = token;
}

class SessionInfo {
  SessionInfo(this.userName, this.role, this.billPrefix);
  final String userName;
  final String role;
  final String billPrefix;
}

class Api {
  Api(this.baseUrl, this.tokens, {http.Client? client})
    : _http = client ?? http.Client();

  final String baseUrl;
  final TokenStore tokens;
  final http.Client _http;
  String? _access;

  bool get hasAccessToken => _access != null;

  Uri _uri(String path) => Uri.parse('$baseUrl$path');

  Future<Map<String, Object?>> _decode(http.Response r) async {
    final body = r.body.isEmpty ? <String, Object?>{} : jsonDecode(r.body);
    if (r.statusCode >= 400) {
      final code = body is Map
          ? (body['error'] as String? ?? 'unknown')
          : 'unknown';
      throw ApiException(r.statusCode, code);
    }
    return (body as Map).cast<String, Object?>();
  }

  Future<SessionInfo> _takeTokens(Map<String, Object?> body) async {
    _access = body['access_token'] as String;
    await tokens.writeRefreshToken(body['refresh_token'] as String);
    final user = (body['user'] as Map).cast<String, Object?>();
    final device = (body['device'] as Map).cast<String, Object?>();
    return SessionInfo(
      user['name'] as String,
      user['role'] as String,
      device['bill_prefix'] as String,
    );
  }

  Future<SessionInfo> login({
    required String shopCode,
    required String phone,
    required String password,
    required String deviceId,
    required String deviceName,
  }) async {
    final r = await _http.post(
      _uri('/v1/auth/login'),
      headers: {'content-type': 'application/json'},
      body: jsonEncode({
        'shop_code': shopCode,
        'phone': phone,
        'password': password,
        'device_id': deviceId,
        'device_name': deviceName,
      }),
    );
    return _takeTokens(await _decode(r));
  }

  /// Get a fresh access token from the stored refresh token.
  Future<void> refresh() async {
    final token = await tokens.readRefreshToken();
    if (token == null) throw NotLoggedIn();
    final r = await _http.post(
      _uri('/v1/auth/refresh'),
      headers: {'content-type': 'application/json'},
      body: jsonEncode({'refresh_token': token}),
    );
    if (r.statusCode == 401) {
      _access = null;
      await tokens.writeRefreshToken(null);
      throw NotLoggedIn();
    }
    await _takeTokens(await _decode(r));
  }

  Future<void> logout() async {
    try {
      if (_access != null) {
        await _http.post(
          _uri('/v1/auth/logout'),
          headers: {'authorization': 'Bearer $_access'},
        );
      }
    } finally {
      _access = null;
      await tokens.writeRefreshToken(null);
    }
  }

  Future<Map<String, Object?>> _authed(
    Future<http.Response> Function(Map<String, String> headers) send,
  ) async {
    if (_access == null) await refresh();
    var r = await send({
      'authorization': 'Bearer $_access',
      'content-type': 'application/json',
    });
    if (r.statusCode == 401) {
      await refresh();
      r = await send({
        'authorization': 'Bearer $_access',
        'content-type': 'application/json',
      });
    }
    return _decode(r);
  }

  Future<Map<String, Object?>> getMap(String path) async =>
      _authed((h) => _http.get(_uri(path), headers: h));

  Future<List<Object?>> getList(String path) async {
    if (_access == null) await refresh();
    var r = await _http.get(
      _uri(path),
      headers: {'authorization': 'Bearer $_access'},
    );
    if (r.statusCode == 401) {
      await refresh();
      r = await _http.get(
        _uri(path),
        headers: {'authorization': 'Bearer $_access'},
      );
    }
    if (r.statusCode >= 400) {
      await _decode(r);
    }
    return jsonDecode(r.body) as List<Object?>;
  }

  Future<List<PushResult>> push(List<Map<String, Object?>> items) async {
    final body = await _authed(
      (h) => _http.post(
        _uri('/v1/sync/push'),
        headers: h,
        body: jsonEncode({'mutations': items}),
      ),
    );
    return (body['results'] as List)
        .map((r) => PushResult.fromJson((r as Map).cast<String, Object?>()))
        .toList();
  }

  Future<({List<Change> changes, bool hasMore})> pull(int since) async {
    final body = await _authed(
      (h) => _http.get(_uri('/v1/sync/pull?since=$since'), headers: h),
    );
    final changes = (body['changes'] as List)
        .map((c) => Change.fromJson((c as Map).cast<String, Object?>()))
        .toList();
    return (changes: changes, hasMore: body['has_more'] as bool);
  }
}
