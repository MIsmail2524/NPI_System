// Store + sync engine against an in-memory fake of the server protocol.
import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:retailos_recovery/src/api.dart';
import 'package:retailos_recovery/src/location.dart';
import 'package:retailos_recovery/src/store.dart';
import 'package:retailos_recovery/src/sync.dart';
import 'package:retailos_recovery/src/wire.dart';
import 'package:sqflite_common_ffi/sqflite_ffi.dart';

const customerId = '0190f8a4-0000-7000-8000-0000000000c1';
const otherCustomer = '0190f8a4-0000-7000-8000-0000000000c2';

/// Minimal fake server: idempotent push, ordered pull, rejects payments to
/// customers not assigned to the agent, can simulate being offline.
class FakeServer {
  final changes = <Map<String, Object?>>[];
  final seenKeys = <String>{};
  int pushCalls = 0;
  bool offline = false;
  bool expireAccessOnce = false;

  void addChange(
    String type,
    Map<String, Object?> data, {
    int delta = 0,
    String? customer,
  }) {
    changes.add({
      'seq': changes.length + 1,
      'entity': type,
      'entity_id':
          data['payment_id'] ??
          data['visit_id'] ??
          data['plan_id'] ??
          data['id'],
      'op': 'insert',
      'payload': {'type': type, 'data': data},
      'device_id': null,
      'created_at': '2027-01-15T09:00:00Z',
      'delta': delta,
      'customer_id': customer ?? data['customer_id'] ?? data['id'],
    });
  }

  MockClient client() => MockClient((req) async {
    if (offline) throw http.ClientException('no network');
    final path = req.url.path;
    if (path == '/v1/auth/login' || path == '/v1/auth/refresh') {
      return http.Response(
        jsonEncode({
          'access_token': 'access',
          'refresh_token': 'refresh',
          'user': {'id': 'u', 'name': 'Agent', 'role': 'agent'},
          'device': {'id': 'd', 'bill_prefix': 'D03'},
        }),
        200,
      );
    }
    if (expireAccessOnce) {
      expireAccessOnce = false;
      return http.Response(jsonEncode({'error': 'unauthorized'}), 401);
    }
    if (path == '/v1/sync/push') {
      pushCalls++;
      final items = (jsonDecode(req.body) as Map)['mutations'] as List;
      final results = <Map<String, Object?>>[];
      for (final raw in items) {
        final item = (raw as Map).cast<String, Object?>();
        final key = item['idempotency_key'] as String;
        final mutation = (item['mutation'] as Map).cast<String, Object?>();
        final data = (mutation['data'] as Map).cast<String, Object?>();
        if (seenKeys.contains(key)) {
          results.add({'idempotency_key': key, 'status': 'duplicate'});
        } else if (data['customer_id'] != customerId) {
          results.add({
            'idempotency_key': key,
            'status': 'rejected',
            'reason': 'customer is not assigned to this agent',
          });
        } else {
          seenKeys.add(key);
          final type = mutation['type'] as String;
          addChange(
            type,
            data,
            delta: type == 'payment' ? -(data['amount'] as int) : 0,
          );
          results.add({
            'idempotency_key': key,
            'status': 'applied',
            'seq': changes.length,
          });
        }
      }
      return http.Response(
        jsonEncode({'results': results, 'latest_seq': changes.length}),
        200,
      );
    }
    if (path == '/v1/recovery/today') {
      return http.Response(
        jsonEncode([
          {
            'customer_id': customerId,
            'name': 'Ali Raza',
            'phone': null,
            'area': 'Saddar',
            'agent_id': null,
            'balance': 500000,
            'reason': 'schedule',
            'amount_due': 100000,
            'due_date': '2027-01-22',
            'days_late': 2,
          },
        ]),
        200,
      );
    }
    if (path == '/v1/reports/promises') {
      return http.Response(
        jsonEncode([
          {
            'visit_id': 'v1',
            'customer_id': customerId,
            'customer_name': 'Ali Raza',
            'promise_date': '2027-01-22',
            'promise_amount': 1000,
            'paid_since': 0,
            'status': 'upcoming',
          },
        ]),
        200,
      );
    }
    if (path == '/v1/sync/pull') {
      final since = int.parse(req.url.queryParameters['since'] ?? '0');
      final page = changes.where((c) => (c['seq'] as int) > since).toList();
      return http.Response(
        jsonEncode({
          'changes': page,
          'latest_seq': changes.length,
          'has_more': false,
        }),
        200,
      );
    }
    return http.Response('{}', 404);
  });
}

class FakeLocator implements Locator {
  @override
  Future<Position6?> current() async => Position6(24860734, 67001137, 12);
}

Future<(Recovery, FakeServer)> setup({Locator? locator}) async {
  sqfliteFfiInit();
  final store = await Store.open(
    databaseFactoryFfi,
    inMemoryDatabasePath,
    singleInstance: false,
  );
  final server = FakeServer();
  // Shop has already assigned one customer who owes Rs 5,000.
  server.addChange('customer_upsert', {
    'id': customerId,
    'name': 'Ali Raza',
    'phone': '0321',
    'area': 'Saddar',
  });
  server.addChange('installment_sale', {
    'plan_id': 'p1',
    'customer_id': customerId,
  }, delta: 500000);
  final api = Api('http://server', MemoryTokenStore(), client: server.client());
  final app = Recovery(
    store,
    api,
    clock: () => DateTime.utc(2027, 1, 15, 12),
    locator: locator,
  );
  await app.login('shop-a', '03000000003', 'secret');
  return (app, server);
}

void main() {
  test('first sync brings assigned customers and balances', () async {
    final (app, _) = await setup();
    final report = await app.sync();
    expect(report.pulled, 2);
    final c = (await app.store.customer(customerId))!;
    expect(c.name, 'Ali Raza');
    expect(c.balance, 500000);
  });

  test('offline payments sync exactly once, even after failures', () async {
    final (app, server) = await setup();
    await app.sync();
    server.offline = true;
    await app.collectPayment(customerId, 150050);
    await app.recordVisit(
      customerId,
      VisitOutcome.promise,
      promiseDate: DateTime(2027, 1, 22),
      promiseAmount: 100000,
    );
    expect((await app.store.customer(customerId))!.balance, 349950);
    expect(await app.store.pendingCount(), 2);
    await expectLater(app.sync(), throwsA(isA<http.ClientException>()));
    expect(await app.store.pendingCount(), 2);

    server.offline = false;
    await app.sync();
    await app.sync();
    expect(server.seenKeys.length, 2);
    expect(await app.store.pendingCount(), 0);
    // Balance is unchanged by the round trip (no double counting).
    expect((await app.store.customer(customerId))!.balance, 349950);
    final lines = await app.store.statement(customerId);
    expect(lines.map((l) => l.kind), ['installment_sale', 'payment', 'visit']);
    expect(lines.every((l) => l.synced), isTrue);
  });

  test('rejected payment is undone locally and listed', () async {
    final (app, server) = await setup();
    await app.sync();
    // A customer the server will refuse for this agent.
    server.addChange('customer_upsert', {'id': otherCustomer, 'name': 'Other'});
    await app.sync();
    await app.collectPayment(otherCustomer, 1000);
    expect((await app.store.customer(otherCustomer))!.balance, -1000);
    final report = await app.sync();
    expect(report.rejected, 1);
    expect((await app.store.customer(otherCustomer))!.balance, 0);
    final rejected = await app.store.rejected();
    expect(rejected.single.kind, 'payment');
    expect(rejected.single.reason, contains('not assigned'));
  });

  test('expired access token is refreshed transparently', () async {
    final (app, server) = await setup();
    server.expireAccessOnce = true;
    final report = await app.sync();
    expect(report.pulled, 2);
  });

  test('invalid actions are refused before queueing', () async {
    final (app, _) = await setup();
    await app.sync();
    await expectLater(app.collectPayment(customerId, 0), throwsArgumentError);
    await expectLater(
      app.recordVisit(customerId, VisitOutcome.promise),
      throwsArgumentError,
    );
    await expectLater(app.collectPayment('unknown', 100), throwsStateError);
    expect(await app.store.pendingCount(), 0);
  });

  test('visits carry GPS when available, never block without it', () async {
    final (app, server) = await setup(locator: FakeLocator());
    await app.sync();
    final pushed = <Map<String, Object?>>[];
    await app.recordVisit(customerId, VisitOutcome.notHome);
    pushed.addAll(await app.store.pending(10));
    final data = (pushed.single['mutation'] as Map)['data'] as Map;
    expect(data['latitude_e6'], 24860734);
    expect(data['longitude_e6'], 67001137);
    expect(data['accuracy_m'], 12);

    final (plain, _) = await setup();
    await plain.sync();
    await plain.recordVisit(customerId, VisitOutcome.refused);
    final item = (await plain.store.pending(10)).single;
    expect(((item['mutation'] as Map)['data'] as Map)['latitude_e6'], isNull);
  });

  test('promises come from the server report', () async {
    final (app, _) = await setup();
    final list = await app.promises();
    expect(list.single['status'], 'upcoming');
  });

  test("today's recovery list comes from the server", () async {
    final (app, _) = await setup();
    final list = await app.today();
    expect(list.single['reason'], 'schedule');
    expect(list.single['amount_due'], 100000);
  });

  test('microdegree conversion rejects impossible positions', () {
    final p = toPosition6(24.860734, 67.001137, 12.4)!;
    expect(p.latitudeE6, 24860734);
    expect(p.longitudeE6, 67001137);
    expect(p.accuracyM, 12);
    expect(toPosition6(95, 0, 1), isNull);
  });
}
