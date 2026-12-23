// Local SQLite store for the recovery app. Same shape and rules as the
// desktop store (crates/client/src/store.rs): every local write and its
// outbox row are committed in one transaction.

import 'dart:convert';

import 'package:sqflite/sqflite.dart';

import 'wire.dart';

class CustomerRow {
  CustomerRow(this.id, this.name, this.phone, this.area, this.balance);

  final String id;
  final String name;
  final String? phone;
  final String? area;

  /// Paisa the customer owes.
  final int balance;
}

class StatementLine {
  StatementLine(this.id, this.kind, this.occurredAt, this.delta, this.synced);

  final String id;
  final String kind;
  final String occurredAt;
  final int delta;
  final bool synced;
}

class Store {
  Store._(this.db);

  final Database db;

  static const _schema = [
    'CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL)',
    '''CREATE TABLE IF NOT EXISTS customers (
         id TEXT PRIMARY KEY, name TEXT NOT NULL, phone TEXT, area TEXT,
         balance INTEGER NOT NULL DEFAULT 0)''',
    '''CREATE TABLE IF NOT EXISTS events (
         id TEXT PRIMARY KEY, kind TEXT NOT NULL, customer_id TEXT,
         delta INTEGER NOT NULL, occurred_at TEXT NOT NULL, seq INTEGER)''',
    'CREATE INDEX IF NOT EXISTS events_customer ON events (customer_id, occurred_at)',
    '''CREATE TABLE IF NOT EXISTS outbox (
         n INTEGER PRIMARY KEY AUTOINCREMENT, idempotency_key TEXT NOT NULL UNIQUE,
         item TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'pending', reason TEXT)''',
  ];

  /// [singleInstance] false gives a fresh database per call (tests use it
  /// with an in-memory path; sqflite otherwise shares one instance per path).
  static Future<Store> open(
    DatabaseFactory factory,
    String path, {
    bool singleInstance = true,
  }) async {
    final db = await factory.openDatabase(
      path,
      options: OpenDatabaseOptions(
        singleInstance: singleInstance,
        version: 1,
        onCreate: (db, _) async {
          for (final sql in _schema) {
            await db.execute(sql);
          }
        },
      ),
    );
    return Store._(db);
  }

  Future<void> close() => db.close();

  // ---------------------------------------------------------------- meta

  Future<String?> getMeta(String key) async {
    final rows = await db.query('meta', where: 'key = ?', whereArgs: [key]);
    return rows.isEmpty ? null : rows.first['value'] as String;
  }

  Future<void> setMeta(String key, String value, [DatabaseExecutor? ex]) =>
      (ex ?? db).insert('meta', {
        'key': key,
        'value': value,
      }, conflictAlgorithm: ConflictAlgorithm.replace);

  Future<int> cursor() async =>
      int.tryParse(await getMeta('sync_cursor') ?? '') ?? 0;

  // ---------------------------------------------------------------- reads

  Future<List<CustomerRow>> customers({String query = ''}) async {
    final q = query.trim().toLowerCase();
    final rows = q.isEmpty
        ? await db.query('customers', orderBy: 'balance DESC, name')
        : await db.query(
            'customers',
            where: 'lower(name) LIKE ? OR phone LIKE ? OR lower(area) LIKE ?',
            whereArgs: ['%$q%', '%$q%', '%$q%'],
            orderBy: 'balance DESC, name',
          );
    return rows
        .map(
          (r) => CustomerRow(
            r['id'] as String,
            r['name'] as String,
            r['phone'] as String?,
            r['area'] as String?,
            r['balance'] as int,
          ),
        )
        .toList();
  }

  Future<CustomerRow?> customer(String id) async {
    final rows = await db.query('customers', where: 'id = ?', whereArgs: [id]);
    if (rows.isEmpty) return null;
    final r = rows.first;
    return CustomerRow(
      r['id'] as String,
      r['name'] as String,
      r['phone'] as String?,
      r['area'] as String?,
      r['balance'] as int,
    );
  }

  Future<List<StatementLine>> statement(String customerId) async {
    final rows = await db.query(
      'events',
      where: 'customer_id = ?',
      whereArgs: [customerId],
      orderBy: 'occurred_at, seq',
    );
    return rows
        .map(
          (r) => StatementLine(
            r['id'] as String,
            r['kind'] as String,
            r['occurred_at'] as String,
            r['delta'] as int,
            r['seq'] != null,
          ),
        )
        .toList();
  }

  /// Payments and visits per customer since [sinceIso] (UTC): what the agent
  /// already did today. Amounts in paisa.
  Future<Map<String, ({int paid, bool visited})>> activitySince(
    String sinceIso,
  ) async {
    final rows = await db.rawQuery(
      "SELECT customer_id, kind, delta FROM events "
      "WHERE occurred_at >= ? AND kind IN ('payment', 'visit') AND customer_id IS NOT NULL",
      [sinceIso],
    );
    final out = <String, ({int paid, bool visited})>{};
    for (final r in rows) {
      final id = r['customer_id'] as String;
      final prev = out[id] ?? (paid: 0, visited: false);
      out[id] = r['kind'] == 'payment'
          ? (paid: prev.paid - (r['delta'] as int), visited: true)
          : (paid: prev.paid, visited: true);
    }
    return out;
  }

  Future<int> pendingCount() async =>
      Sqflite.firstIntValue(
        await db.rawQuery(
          "SELECT count(*) FROM outbox WHERE status = 'pending'",
        ),
      ) ??
      0;

  Future<List<({String kind, String reason})>> rejected() async {
    final rows = await db.query(
      'outbox',
      where: "status = 'rejected'",
      orderBy: 'n',
    );
    return rows.map((r) {
      final item = jsonDecode(r['item'] as String) as Map<String, Object?>;
      final kind = (item['mutation'] as Map)['type'] as String;
      return (kind: kind, reason: (r['reason'] as String?) ?? '');
    }).toList();
  }

  // ---------------------------------------------------------------- writes

  Future<bool> _insertEvent(
    DatabaseExecutor tx, {
    required String id,
    required String kind,
    required String? customerId,
    required int delta,
    required String occurredAt,
    int? seq,
  }) async {
    final inserted = await tx.rawInsert(
      'INSERT OR IGNORE INTO events (id, kind, customer_id, delta, occurred_at, seq) '
      'VALUES (?, ?, ?, ?, ?, ?)',
      [id, kind, customerId, delta, occurredAt, seq],
    );
    if (inserted == 0) {
      if (seq != null) {
        await tx.rawUpdate(
          'UPDATE events SET seq = ? WHERE id = ? AND seq IS NULL',
          [seq, id],
        );
      }
      return false;
    }
    if (customerId != null && delta != 0) {
      await tx.rawUpdate(
        'UPDATE customers SET balance = balance + ? WHERE id = ?',
        [delta, customerId],
      );
    }
    return true;
  }

  /// Record a payment or visit locally and queue it, atomically.
  /// [delta] is −amount for payments and 0 for visits.
  Future<void> record({
    required Map<String, Object?> item,
    required String recordId,
    required String customerId,
    required int delta,
  }) async {
    await db.transaction((tx) async {
      final known = await tx.query(
        'customers',
        where: 'id = ?',
        whereArgs: [customerId],
      );
      if (known.isEmpty) throw StateError('unknown customer');
      final mutation = item['mutation'] as Map;
      await _insertEvent(
        tx,
        id: recordId,
        kind: mutation['type'] as String,
        customerId: customerId,
        delta: delta,
        occurredAt: item['occurred_at'] as String,
      );
      await tx.insert('outbox', {
        'idempotency_key': item['idempotency_key'],
        'item': jsonEncode(item),
      });
    });
  }

  Future<List<Map<String, Object?>>> pending(int limit) async {
    final rows = await db.query(
      'outbox',
      where: "status = 'pending'",
      orderBy: 'n',
      limit: limit,
    );
    return rows
        .map(
          (r) =>
              (jsonDecode(r['item'] as String) as Map).cast<String, Object?>(),
        )
        .toList();
  }

  /// Apply the server's verdict for each pushed item.
  Future<void> applyPushResults(List<PushResult> results) async {
    await db.transaction((tx) async {
      for (final r in results) {
        if (r.status == ItemStatus.rejected) {
          final rows = await tx.query(
            'outbox',
            where: 'idempotency_key = ?',
            whereArgs: [r.idempotencyKey],
          );
          if (rows.isNotEmpty) {
            final item = jsonDecode(rows.first['item'] as String) as Map;
            final data = ((item['mutation'] as Map)['data'] as Map);
            final id = (data['payment_id'] ?? data['visit_id']) as String?;
            if (id != null) await _removeLocalEvent(tx, id);
          }
          await tx.update(
            'outbox',
            {'status': 'rejected', 'reason': r.reason ?? ''},
            where: 'idempotency_key = ?',
            whereArgs: [r.idempotencyKey],
          );
        } else {
          await tx.delete(
            'outbox',
            where: 'idempotency_key = ?',
            whereArgs: [r.idempotencyKey],
          );
        }
      }
    });
  }

  Future<void> _removeLocalEvent(DatabaseExecutor tx, String id) async {
    final rows = await tx.query(
      'events',
      where: 'id = ? AND seq IS NULL',
      whereArgs: [id],
    );
    if (rows.isEmpty) return;
    final e = rows.first;
    final customer = e['customer_id'] as String?;
    if (customer != null) {
      await tx.rawUpdate(
        'UPDATE customers SET balance = balance - ? WHERE id = ?',
        [e['delta'], customer],
      );
    }
    await tx.delete('events', where: 'id = ?', whereArgs: [id]);
  }

  /// Apply pulled changes in order and advance the cursor, atomically.
  Future<void> applyChanges(List<Change> changes) async {
    await db.transaction((tx) async {
      var cursor =
          int.tryParse(
            (await tx.query(
                      'meta',
                      where: 'key = ?',
                      whereArgs: ['sync_cursor'],
                    )).firstOrNull?['value']
                    as String? ??
                '',
          ) ??
          0;
      for (final c in changes) {
        if (c.seq <= cursor) continue;
        if (c.type == 'customer_upsert') {
          final d = c.data;
          await tx.rawInsert(
            'INSERT INTO customers (id, name, phone, area) VALUES (?, ?, ?, ?) '
            'ON CONFLICT (id) DO UPDATE SET name = excluded.name, '
            'phone = excluded.phone, area = excluded.area',
            [d['id'], d['name'], d['phone'], d['area']],
          );
        } else {
          await _insertEvent(
            tx,
            id: c.entityId,
            kind: c.type,
            customerId: c.customerId,
            delta: c.delta,
            occurredAt: c.createdAt,
            seq: c.seq,
          );
        }
        cursor = c.seq;
      }
      await setMeta('sync_cursor', '$cursor', tx);
    });
  }
}
