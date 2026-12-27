// Customer app API (`/v1/customer/*`). The session token is kept by a
// [TokenStore] (Android Keystore in the app, memory in tests).

import 'dart:convert';

import 'package:http/http.dart' as http;
import 'package:uuid/uuid.dart';

class ApiException implements Exception {
  ApiException(this.status, this.code, [this.message]);
  final int status;
  final String code;

  /// What the server said, in words.
  final String? message;
  @override
  String toString() => code == 'invalid_credentials'
      ? 'That code is not right or has expired.'
      : status == 401
      ? 'Please sign in again.'
      : plainError(status, code, message);
}

/// The server's own words ("conflict: an order that is delivered cannot
/// become cancelled" → "An order that is delivered cannot become
/// cancelled"), or plain words for the status when it gave none.
String plainError(int status, String code, String? message) {
  var m = (message ?? '').trim();
  m = m.replaceFirst(
    RegExp(r'^(invalid request|conflict):\s*', caseSensitive: false),
    '',
  );
  if (status >= 500 || m == 'internal error') {
    return 'The shop\'s server has a problem. Try again in a minute.';
  }
  if (status == 429) {
    return 'Too many tries. Wait a minute and try again.';
  }
  if (status == 403 && m.isEmpty) {
    return 'You are not allowed to do this.';
  }
  if (status == 404 && (m.isEmpty || m == 'not found')) {
    return 'Not found. It may have been removed.';
  }
  if (m.isEmpty) {
    return 'Something went wrong ($status). Please try again.';
  }
  return m[0].toUpperCase() + m.substring(1);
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
  Statement(
    this.name,
    this.shopName,
    this.balance,
    this.entries,
    this.plans, {
    this.wholesale = false,
  });
  final String name;
  final String shopName;
  final int balance;
  final List<Entry> entries;
  final List<Plan> plans;

  /// Trade customer: prices shown are wholesale prices.
  final bool wholesale;

  factory Statement.fromJson(Map<String, Object?> j) => Statement(
    wholesale: j['wholesale'] as bool? ?? false,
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
  OrderItem(this.description, this.quantity, this.unit, {this.productId});
  final String description;
  final int quantity;
  final String unit;

  /// Set when ordered from the shop's product list.
  final String? productId;
  Map<String, Object?> toJson() => {
    'product_id': productId,
    'description': description,
    'quantity': quantity,
    'unit': unit,
  };
}

class OrderLineView {
  OrderLineView(this.description, this.quantity, this.unit);
  final String description;
  final int quantity;
  final String unit;
}

class MyOrder {
  MyOrder(
    this.number,
    this.status,
    this.createdAt, {
    this.statusNote,
    this.channel = 'customer',
    this.lines = const [],
  });
  final int number;

  /// open, confirmed, dispatched, delivered, fulfilled or cancelled.
  final String status;
  final String createdAt;

  /// Vehicle and driver when on the way, the reason when cancelled.
  final String? statusNote;
  final String channel;
  final List<OrderLineView> lines;

  factory MyOrder.fromJson(Map<String, Object?> o) => MyOrder(
    o['number'] as int,
    o['status'] as String,
    o['created_at'] as String,
    statusNote: o['status_note'] as String?,
    channel: o['channel'] as String? ?? 'customer',
    lines: [
      for (final l in (o['lines'] as List?) ?? const [])
        OrderLineView(
          (l as Map)['description'] as String,
          l['quantity'] as int,
          l['unit'] as String,
        ),
    ],
  );
}

class BillLine {
  BillLine(
    this.description,
    this.quantity,
    this.unit,
    this.unitPrice,
    this.amount,
  );
  final String description;

  /// "2", or "1.5" on old Candela bills.
  final String quantity;
  final String unit;
  final int unitPrice;
  final int amount;
}

class Bill {
  Bill({
    required this.number,
    required this.date,
    required this.total,
    required this.discount,
    required this.paidAtSale,
    required this.onAccount,
    required this.remaining,
    required this.lines,
    this.old = false,
  });

  /// From the shop's old system: shown for reference only.
  final bool old;
  final String number;
  final String date;
  final int total;
  final int discount;
  final int paidAtSale;
  final int onAccount;

  /// Of [onAccount], what later payments have not yet covered.
  final int remaining;
  final List<BillLine> lines;

  factory Bill.fromJson(Map<String, Object?> b) => Bill(
    number: b['number'] as String,
    date: b['occurred_at'] as String,
    total: b['total'] as int,
    discount: b['discount'] as int,
    paidAtSale: b['paid_at_sale'] as int,
    onAccount: b['on_account'] as int,
    remaining: b['remaining'] as int,
    lines: [
      for (final l in b['lines'] as List)
        BillLine(
          (l as Map)['description'] as String,
          '${l['quantity'] as int}',
          l['unit'] as String,
          l['unit_price'] as int,
          l['amount'] as int,
        ),
    ],
  );
}

/// 12000 → "12", 1500 → "1.5".
String milliText(int milli) {
  if (milli % 1000 == 0) return '${milli ~/ 1000}';
  var text = (milli / 1000).toStringAsFixed(3);
  while (text.endsWith('0')) {
    text = text.substring(0, text.length - 1);
  }
  return text;
}

class Payment {
  Payment(this.date, this.amount, this.method, this.receivedBy, this.reversed);
  final String date;
  final int amount;

  /// `cash` or `bank`.
  final String method;
  final String? receivedBy;

  /// Cancelled by the shop afterwards.
  final bool reversed;
}

class ShopProduct {
  ShopProduct(
    this.id,
    this.code,
    this.name,
    this.category,
    this.unit,
    this.price,
    this.inStock,
  );
  final String id;
  final String? code;
  final String name;
  final String? category;
  final String unit;
  final int price;
  final bool inStock;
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
        body is Map ? body['message'] as String? : null,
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

  Future<List<Object?>> _list(String path) async =>
      await _decode(await _http.get(_u(path), headers: await _auth())) as List;

  Future<List<MyOrder>> orders() async => [
    for (final o in await _list('/v1/customer/orders'))
      MyOrder.fromJson((o as Map).cast<String, Object?>()),
  ];

  /// Newest first, with items and what is still owed on each.
  Future<List<Bill>> bills({bool unpaidOnly = false}) async => [
    for (final b in await _list(
      '/v1/customer/bills${unpaidOnly ? '?unpaid=true' : ''}',
    ))
      Bill.fromJson((b as Map).cast<String, Object?>()),
  ];

  Future<List<Payment>> payments() async => [
    for (final p in await _list('/v1/customer/payments'))
      Payment(
        (p as Map)['occurred_at'] as String,
        p['amount'] as int,
        p['method'] as String,
        p['received_by'] as String?,
        p['reversed'] as bool,
      ),
  ];

  /// Bills from the shop's old system (Candela), newest first. View only:
  /// what is owed is already in the balance.
  Future<List<Bill>> oldBills() async => [
    for (final b in await _list('/v1/customer/history'))
      Bill(
        number: ((b as Map)['invoice_no'] as String?) ?? '—',
        date: b['sold_at'] as String,
        total: b['net'] as int,
        discount: b['discount'] as int,
        paidAtSale: (b['cash'] as int) + (b['card'] as int),
        onAccount: b['credit'] as int,
        remaining: 0,
        old: true,
        lines: [
          for (final l in b['lines'] as List)
            BillLine(
              (l as Map)['description'] as String,
              milliText(l['quantity_milli'] as int),
              'pc',
              l['unit_price'] as int,
              l['amount'] as int,
            ),
        ],
      ),
  ];

  /// The shop's products at this customer's prices.
  Future<List<ShopProduct>> products({String query = ''}) async => [
    for (final p in await _list(
      '/v1/customer/products?q=${Uri.encodeQueryComponent(query.trim())}',
    ))
      ShopProduct(
        (p as Map)['id'] as String,
        p['code'] as String?,
        p['name'] as String,
        p['category'] as String?,
        p['unit'] as String,
        p['price'] as int,
        p['in_stock'] as bool,
      ),
  ];
}
