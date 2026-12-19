// Customer app API (`/v1/customer/*`). The session token is kept by a
// [TokenStore] (Android Keystore in the app, memory in tests).

import 'dart:convert';

import 'package:http/http.dart' as http;
import 'package:uuid/uuid.dart';

class ApiException implements Exception {
  ApiException(this.status, this.code);
  final int status;
  final String code;
  @override
  String toString() => code == 'invalid_credentials'
      ? 'That code is not right or has expired.'
      : 'Server error $status ($code)';
}

abstract class TokenStore {
  Future<String?> read();
  Future<void> write(String? token);
}

class MemoryTokenStore implements TokenStore {
  String? _t;
  @override
  Future<String?> read() async => _t;
  @override
  Future<void> write(String? token) async => _t = token;
}

class Due {
  Due(this.date, this.amount);
  final String date;
  final int amount;
}

class Plan {
  Plan(
    this.financed,
    this.paid,
    this.outstanding,
    this.overdue,
    this.nextDue,
    this.frequency,
  );
  final int financed;
  final int paid;
  final int outstanding;
  final int overdue;
  final Due? nextDue;
  final String frequency;
}

class Entry {
  Entry(this.kind, this.date, this.amount);
  final String kind;
  final String date;
  final int amount;
}

class Statement {
  Statement(this.name, this.shopName, this.balance, this.entries, this.plans);
  final String name;
  final String shopName;
  final int balance;
  final List<Entry> entries;
  final List<Plan> plans;

  factory Statement.fromJson(Map<String, Object?> j) => Statement(
    j['name'] as String,
    j['shop_name'] as String,
    j['balance'] as int,
    [
      for (final e in j['entries'] as List)
        Entry(
          (e as Map)['kind'] as String,
          e['occurred_at'] as String,
          e['amount'] as int,
        ),
    ],
    [
      for (final p in j['plans'] as List)
        Plan(
          (p as Map)['financed'] as int,
          p['paid'] as int,
          p['outstanding'] as int,
          p['overdue'] as int,
          p['next_due'] == null
              ? null
              : Due(
                  (p['next_due'] as Map)['date'] as String,
                  p['next_due']['amount'] as int,
                ),
          p['frequency'] as String,
        ),
    ],
  );
}

class OrderItem {
  OrderItem(this.description, this.quantity, this.unit);
  final String description;
  final int quantity;
  final String unit;
  Map<String, Object?> toJson() => {
    'product_id': null,
    'description': description,
    'quantity': quantity,
    'unit': unit,
  };
}

class MyOrder {
  MyOrder(this.number, this.status, this.createdAt);
  final int number;
  final String status;
  final String createdAt;
}

class CustomerApi {
  CustomerApi(this.baseUrl, this.tokens, {http.Client? client})
    : _http = client ?? http.Client();

  final String baseUrl;
  final TokenStore tokens;
  final http.Client _http;
  static const _uuid = Uuid();

  Uri _u(String path) => Uri.parse('$baseUrl$path');

  Future<Object?> _decode(http.Response r) async {
    final body = r.body.isEmpty ? null : jsonDecode(r.body);
    if (r.statusCode == 401) await tokens.write(null);
    if (r.statusCode >= 400) {
      throw ApiException(
        r.statusCode,
        body is Map ? (body['error'] as String? ?? 'unknown') : 'unknown',
      );
    }
    return body;
  }

  Future<Map<String, String>> _auth() async {
    final t = await tokens.read();
    if (t == null) throw ApiException(401, 'unauthorized');
    return {'authorization': 'Bearer $t', 'content-type': 'application/json'};
  }

  Future<bool> get signedIn async => await tokens.read() != null;

  /// Ask the shop to send a sign-in code on WhatsApp.
  Future<void> requestCode(String shopCode, String phone) async {
    await _decode(
      await _http.post(
        _u('/v1/customer/code'),
        headers: {'content-type': 'application/json'},
        body: jsonEncode({'shop_code': shopCode, 'phone': phone}),
      ),
    );
  }

  Future<String> signIn(String shopCode, String phone, String code) async {
    final body = await _decode(
      await _http.post(
        _u('/v1/customer/login'),
        headers: {'content-type': 'application/json'},
        body: jsonEncode({'shop_code': shopCode, 'phone': phone, 'code': code}),
      ),
    ) as Map;
    await tokens.write(body['access_token'] as String);
    return body['name'] as String;
  }

  Future<void> signOut() async {
    try {
      await _http.post(_u('/v1/customer/logout'), headers: await _auth());
    } finally {
      await tokens.write(null);
    }
  }

  Future<Statement> statement() async {
    final body = await _decode(
      await _http.get(_u('/v1/customer/statement'), headers: await _auth()),
    ) as Map;
    return Statement.fromJson(body.cast<String, Object?>());
  }

  /// Place an order. Safe to retry: the id is generated once per order.
  Future<void> placeOrder(
    List<OrderItem> items, {
    String? note,
    String? orderId,
  }) async {
    await _decode(
      await _http.post(
        _u('/v1/customer/orders'),
        headers: await _auth(),
        body: jsonEncode({
          'order_id': orderId ?? _uuid.v7(),
          'note': note,
          'lines': [for (final i in items) i.toJson()],
        }),
      ),
    );
  }

  Future<List<MyOrder>> orders() async {
    final body = await _decode(
      await _http.get(_u('/v1/customer/orders'), headers: await _auth()),
    ) as List;
    return [
      for (final o in body)
        MyOrder(
          (o as Map)['number'] as int,
          o['status'] as String,
          o['created_at'] as String,
        ),
    ];
  }
}
