// Contract test: the same fixtures are checked by
// crates/core/tests/wire_contract.rs on the Rust side.
import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:retailos_recovery/src/wire.dart';

dynamic fixture(String name) => jsonDecode(
  File('../../crates/core/tests/fixtures/$name').readAsStringSync(),
);

void main() {
  test('Dart builders produce exactly the Rust push format', () {
    final expected = fixture('push_items.json') as List;
    final built = [
      pushItem(
        idempotencyKey: '0190f8a4-0000-7000-8000-000000000001',
        occurredAt: DateTime.utc(2027, 1, 15, 10, 30),
        type: 'payment',
        data: paymentData(
          paymentId: '0190f8a4-0000-7000-8000-000000000002',
          customerId: '0190f8a4-0000-7000-8000-0000000000c1',
          amount: 150050,
        ),
      ),
      pushItem(
        idempotencyKey: '0190f8a4-0000-7000-8000-000000000003',
        occurredAt: DateTime.utc(2027, 1, 15, 10, 31),
        type: 'visit',
        data: visitData(
          visitId: '0190f8a4-0000-7000-8000-000000000004',
          customerId: '0190f8a4-0000-7000-8000-0000000000c1',
          outcome: VisitOutcome.promise,
          promiseDate: DateTime(2027, 1, 22),
          promiseAmount: 500000,
          note: 'Will pay after salary',
        ),
      ),
    ];
    expect(jsonDecode(jsonEncode(built)), expected);
  });

  test('parses the Rust pull format', () {
    final json = (fixture('pull_response.json') as Map).cast<String, Object?>();
    final changes = (json['changes'] as List)
        .map((c) => Change.fromJson((c as Map).cast<String, Object?>()))
        .toList();
    expect(changes.map((c) => c.seq), [41, 42, 43]);
    expect(changes.map((c) => c.delta), [0, 5000000, -500000]);
    expect(
      changes.every(
        (c) => c.customerId == '0190f8a4-0000-7000-8000-0000000000c1',
      ),
      isTrue,
    );
    expect(changes[0].type, 'customer_upsert');
    expect(changes[0].data['name'], 'Ali Raza');
  });

  test('rfc3339 drops milliseconds and is UTC', () {
    expect(
      rfc3339(DateTime.utc(2027, 1, 2, 3, 4, 5, 678)),
      '2027-01-02T03:04:05Z',
    );
  });
}
