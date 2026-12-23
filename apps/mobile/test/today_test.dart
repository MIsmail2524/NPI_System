import 'package:flutter_test/flutter_test.dart';
import 'package:retailos_recovery/src/screens.dart';
import 'package:retailos_recovery/src/store.dart';
import 'package:sqflite_common_ffi/sqflite_ffi.dart';

Map<String, Object?> due(String id, int amount, int late, String? area) => {
  'customer_id': id,
  'name': id,
  'amount_due': amount,
  'days_late': late,
  'area': area,
  'reason': 'schedule',
  'balance': amount,
};

void main() {
  final rows = [
    due('a', 1000, 0, 'Saddar'),
    due('b', 5000, 3, 'Gulshan'),
    due('c', 3000, 7, null),
  ];

  test('most due first, done ones last', () {
    final done = {'b': (paid: 5000, visited: true)};
    final order = arrangeToday(rows, done, TodayFilter.all, TodaySort.amount);
    expect(order.map((r) => r['customer_id']), ['c', 'a', 'b']);
  });

  test('filters: late and not done', () {
    final done = {'c': (paid: 0, visited: true)};
    expect(
      arrangeToday(
        rows,
        done,
        TodayFilter.late,
        TodaySort.late,
      ).map((r) => r['customer_id']),
      ['b', 'c'],
    );
    expect(
      arrangeToday(
        rows,
        done,
        TodayFilter.notDone,
        TodaySort.amount,
      ).map((r) => r['customer_id']),
      ['b', 'a'],
    );
  });

  test('by area, customers without an area last', () {
    expect(
      arrangeToday(
        rows,
        const {},
        TodayFilter.all,
        TodaySort.area,
      ).map((r) => r['customer_id']),
      ['b', 'a', 'c'],
    );
  });

  test("today's payments and visits per customer", () async {
    sqfliteFfiInit();
    final store = await Store.open(
      databaseFactoryFfi,
      inMemoryDatabasePath,
      singleInstance: false,
    );
    await store.db.insert('customers', {
      'id': 'a',
      'name': 'A',
      'balance': 5000,
    });
    Future<void> event(String id, String kind, int delta, String at) =>
        store.db.insert('events', {
          'id': id,
          'kind': kind,
          'customer_id': 'a',
          'delta': delta,
          'occurred_at': at,
        });
    await event('1', 'payment', -2000, '2027-01-15T06:00:00Z');
    await event('2', 'payment', -500, '2027-01-15T09:00:00Z');
    await event('3', 'visit', 0, '2027-01-15T09:30:00Z');
    await event('4', 'payment', -9999, '2027-01-14T09:00:00Z'); // yesterday
    await event('5', 'bill', 7000, '2027-01-15T10:00:00Z'); // not a collection
    final done = await store.activitySince('2027-01-15T00:00:00Z');
    expect(done['a'], (paid: 2500, visited: true));
    await store.close();
  });
}
