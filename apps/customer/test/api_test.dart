import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:retailos_customer/src/api.dart';
import 'package:retailos_customer/src/money.dart';

void main() {
  test('sign in, statement, order and sign out', () async {
    final orders = <Map<String, Object?>>[];
    final client = MockClient((req) async {
      final path = req.url.path;
      if (path == '/v1/customer/code') return http.Response('', 202);
      if (path == '/v1/customer/login') {
        final body = jsonDecode(req.body) as Map;
        if (body['code'] != '123456') {
          return http.Response(
            jsonEncode({'error': 'invalid_credentials'}),
            401,
          );
        }
        return http.Response(
          jsonEncode({'access_token': 'tok', 'name': 'Ali Raza'}),
          200,
        );
      }
      if (req.headers['authorization'] != 'Bearer tok') {
        return http.Response(jsonEncode({'error': 'unauthorized'}), 401);
      }
      if (path == '/v1/customer/statement') {
        return http.Response(
          jsonEncode({
            'name': 'Ali Raza',
            'shop_name': 'Ali Hardware',
            'balance': 106000,
            'entries': [
              {
                'id': 'e1',
                'kind': 'sale',
                'occurred_at': '2026-01-01',
                'amount': 6000,
              },
            ],
            'plans': [
              {
                'plan_id': 'p1',
                'frequency': 'monthly',
                'installments': 4,
                'financed': 100000,
                'paid': 0,
                'outstanding': 100000,
                'overdue': 50000,
                'next_due': {'seq': 1, 'date': '2026-01-31', 'amount': 25000},
              },
            ],
          }),
          200,
        );
      }
      if (path == '/v1/customer/orders' && req.method == 'POST') {
        orders.add((jsonDecode(req.body) as Map).cast<String, Object?>());
        return http.Response(jsonEncode({'status': 'open'}), 201);
      }
      if (path == '/v1/customer/logout') return http.Response('', 204);
      return http.Response('{}', 404);
    });
    final api = CustomerApi(
      'http://server',
      MemoryTokenStore(),
      client: client,
    );

    await api.requestCode('shop-a', '03007778889');
    await expectLater(
      api.signIn('shop-a', '03007778889', '000000'),
      throwsA(isA<ApiException>()),
    );
    expect(await api.signedIn, isFalse);
    expect(await api.signIn('shop-a', '03007778889', '123456'), 'Ali Raza');

    final s = await api.statement();
    expect(formatPaisa(s.balance), 'Rs 1,060.00');
    expect(s.plans.single.nextDue!.amount, 25000);
    expect(s.entries.single.kind, 'sale');

    await api.placeOrder([OrderItem('Padlock', 3, 'pc')], orderId: 'o1');
    expect(orders.single['order_id'], 'o1');
    expect((orders.single['lines'] as List).single['quantity'], 3);

    await api.signOut();
    expect(await api.signedIn, isFalse);
  });
}
