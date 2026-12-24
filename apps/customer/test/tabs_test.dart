import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:material_ui/material_ui.dart';
import 'package:retailos_customer/src/api.dart';
import 'package:retailos_customer/src/screens.dart';
import 'package:retailos_customer/src/tabs.dart';

/// A fake shop server with one bill, one payment, two products and one
/// order on the way.
(CustomerApi, List<Map<String, Object?>>) fakeShop() {
  final placed = <Map<String, Object?>>[];
  final client = MockClient((req) async {
    final json = switch (req.url.path) {
      '/v1/customer/statement' => {
        'name': 'Ali Raza',
        'shop_name': 'Ali Hardware',
        'balance': 30000,
        'wholesale': true,
        'entries': <Object>[],
        'plans': <Object>[],
      },
      '/v1/customer/bills' => [
        {
          'id': 'b1',
          'number': 'D01-000002',
          'occurred_at': '2027-01-12T10:00:00Z',
          'total': 50000,
          'discount': 0,
          'paid_at_sale': 0,
          'on_account': 50000,
          'remaining': 30000,
          'lines': [
            {
              'description': 'Door hinge',
              'quantity': 2,
              'unit': 'pc',
              'unit_price': 25000,
              'amount': 50000,
            },
          ],
        },
      ],
      '/v1/customer/history' => [
        {
          'id': 'h1',
          'invoice_no': '5001',
          'sold_at': '2024-05-10T08:45:00Z',
          'net': 29000,
          'discount': 1000,
          'cash': 9000,
          'card': 0,
          'credit': 20000,
          'lines': [
            {
              'description': 'Wire 1.5 mm',
              'quantity_milli': 1500,
              'unit_price': 1000,
              'amount': 1500,
            },
          ],
        },
      ],
      '/v1/customer/payments' => [
        {
          'id': 'p1',
          'occurred_at': '2027-01-14T10:00:00Z',
          'amount': 120000,
          'method': 'bank',
          'received_by': 'Owner',
          'reversed': false,
        },
      ],
      '/v1/customer/products' => [
        {
          'id': 'h1',
          'code': '1001',
          'name': 'Door hinge',
          'category': 'Hardware',
          'unit': 'pc',
          'price': 12000,
          'in_stock': true,
        },
        {
          'id': 't1',
          'code': '1004',
          'name': 'Water tap',
          'category': 'Plumbing',
          'unit': 'pc',
          'price': 120000,
          'in_stock': false,
        },
      ],
      '/v1/customer/orders' when req.method == 'POST' => () {
        placed.add((jsonDecode(req.body) as Map).cast<String, Object?>());
        return {'order_id': 'o2', 'status': 'open'};
      }(),
      '/v1/customer/orders' => [
        {
          'id': 'o1',
          'number': 7,
          'status': 'dispatched',
          'status_note': 'Loader rickshaw, driver Aslam',
          'channel': 'website',
          'created_at': '2027-01-15T10:00:00Z',
          'lines': [
            {'description': 'Cement bag', 'quantity': 10, 'unit': 'bag'},
          ],
        },
      ],
      _ => null,
    };
    if (json == null) return http.Response('{}', 404);
    return http.Response(jsonEncode(json), req.method == 'POST' ? 201 : 200);
  });
  final tokens = MemoryTokenStore()..write('tok');
  return (CustomerApi('http://server', tokens, client: client), placed);
}

void main() {
  test('old quantities read plainly', () {
    expect(milliText(12000), '12');
    expect(milliText(1500), '1.5');
    expect(milliText(250), '0.25');
  });

  test('dates read like 15 Jan 2027', () {
    expect(shortDate('2027-01-15T10:00:00Z'), '15 Jan 2027');
    expect(shortDate('2027-12-01'), '1 Dec 2027');
    expect(shortDate('bad'), 'bad');
  });

  testWidgets('bills, payments and an order on the way', (tester) async {
    final (api, _) = fakeShop();
    await tester.pumpWidget(MaterialApp(home: HomeScreen(api: api)));
    await tester.pumpAndSettle();
    expect(find.text('You owe'), findsOneWidget);
    expect(find.text('Rs 300.00'), findsOneWidget);

    await tester.tap(find.text('Bills').last);
    await tester.pumpAndSettle();
    expect(find.text('Bill D01-000002'), findsOneWidget);
    expect(find.text('Owed Rs 300.00'), findsOneWidget);
    await tester.tap(find.text('Bill D01-000002'));
    await tester.pumpAndSettle();
    expect(find.text('2 pc  Door hinge'), findsOneWidget);

    // Search filters the bills on the phone.
    await tester.enterText(
      find.widgetWithText(TextField, 'Find a bill or item'),
      'zzz',
    );
    await tester.pumpAndSettle();
    expect(find.text('Bill D01-000002'), findsNothing);
    await tester.enterText(
      find.widgetWithText(TextField, 'Find a bill or item'),
      'hinge',
    );
    await tester.pumpAndSettle();
    expect(find.text('Bill D01-000002'), findsOneWidget);
    await tester.enterText(
      find.widgetWithText(TextField, 'Find a bill or item'),
      '',
    );
    await tester.pumpAndSettle();

    await tester.ensureVisible(find.text('Older bills'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Older bills'));
    await tester.pumpAndSettle();
    expect(find.text('Bill 5001'), findsOneWidget);
    expect(find.textContaining('Owed'), findsNothing);
    await tester.tap(find.text('Bill 5001'));
    await tester.pumpAndSettle();
    expect(find.text('1.5 pc  Wire 1.5 mm'), findsOneWidget);

    await tester.tap(find.text('Payments').last);
    await tester.pumpAndSettle();
    expect(find.text('Rs 1,200.00'), findsOneWidget);
    expect(find.textContaining('Bank / mobile account'), findsOneWidget);

    await tester.tap(find.text('Orders').last);
    await tester.pumpAndSettle();
    expect(find.text('Order #7'), findsOneWidget);
    expect(find.textContaining('from the website'), findsOneWidget);
    // Status in words at the top and as the current step.
    expect(find.text('On the way'), findsNWidgets(2));
    expect(
      find.byWidgetPredicate(
        (w) => w is OrderProgress && w.status == 'dispatched',
      ),
      findsOneWidget,
    );
    expect(find.text('Loader rickshaw, driver Aslam'), findsOneWidget);
  });

  testWidgets('order from the shop list', (tester) async {
    final (api, placed) = fakeShop();
    await tester.pumpWidget(MaterialApp(home: HomeScreen(api: api)));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Shop').last);
    await tester.pumpAndSettle();
    expect(find.text('Your wholesale prices are shown.'), findsOneWidget);
    expect(find.textContaining('out of stock'), findsOneWidget);

    await tester.tap(find.text('Add').first);
    await tester.pumpAndSettle();
    await tester.tap(find.byTooltip('One more'));
    await tester.pumpAndSettle();
    expect(find.textContaining('Review order: 2 item(s)'), findsOneWidget);
    await tester.tap(find.textContaining('Review order'));
    await tester.pumpAndSettle();
    expect(find.text('2 pc  Door hinge'), findsOneWidget);
    await tester.tap(find.text('Send order'));
    await tester.pumpAndSettle();

    expect(placed, hasLength(1));
    final line = (placed.single['lines'] as List).single as Map;
    expect(line['product_id'], 'h1');
    expect(line['quantity'], 2);
    // The snackbar explains what happens next; a short burst confirms it.
    expect(
      find.textContaining('WhatsApp message when it is confirmed'),
      findsOneWidget,
    );
    expect(find.text('Order sent'), findsOneWidget);
    await tester.pump(const Duration(milliseconds: 1200));
    expect(find.text('Order sent'), findsNothing);
    expect(find.textContaining('Review order'), findsNothing);
  });

  testWidgets('order steps at double text size do not overflow', (
    tester,
  ) async {
    await tester.pumpWidget(
      const MaterialApp(
        home: MediaQuery(
          data: MediaQueryData(textScaler: TextScaler.linear(2)),
          child: Scaffold(body: OrderProgress(status: 'confirmed')),
        ),
      ),
    );
    expect(tester.takeException(), isNull);
  });
}
