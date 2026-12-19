import 'package:flutter_secure_storage/flutter_secure_storage.dart';

import 'api.dart';

class SecureTokenStore implements TokenStore {
  static const _key = 'customer_token';
  final _s = const FlutterSecureStorage();
  @override
  Future<String?> read() => _s.read(key: _key);
  @override
  Future<void> write(String? token) =>
      token == null ? _s.delete(key: _key) : _s.write(key: _key, value: token);
}
