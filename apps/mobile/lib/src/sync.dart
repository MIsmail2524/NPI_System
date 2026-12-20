// Offline-first operations for the recovery app: every action writes to the
// local store first; [Recovery.sync] pushes the outbox and pulls changes.

import 'package:uuid/uuid.dart';

import 'api.dart';
import 'location.dart';
import 'store.dart';
import 'wire.dart';

const maxPush = 500;
const _uuid = Uuid();

class SyncReport {
  SyncReport(this.pushed, this.rejected, this.pulled);
  final int pushed;
  final int rejected;
  final int pulled;
}

class Recovery {
  Recovery(this.store, this.api, {DateTime Function()? clock, Locator? locator})
    : _now = clock ?? DateTime.now,
      locator = locator ?? NoLocator();

  final Store store;
  final Api api;
  final DateTime Function() _now;
  final Locator locator;

  Future<String> deviceId() async {
    final existing = await store.getMeta('device_id');
    if (existing != null) return existing;
    final id = _uuid.v7();
    await store.setMeta('device_id', id);
    return id;
  }

  Future<SessionInfo> login(
    String shopCode,
    String phone,
    String password,
  ) async => api.login(
    shopCode: shopCode,
    phone: phone,
    password: password,
    deviceId: await deviceId(),
    deviceName: 'Recovery phone',
  );

  /// Collect money from a customer. Works offline.
  Future<String> collectPayment(
    String customerId,
    int amountPaisa, {
    bool bank = false,
  }) async {
    if (amountPaisa <= 0) {
      throw ArgumentError('amount must be greater than zero');
    }
    final paymentId = _uuid.v7();
    await store.record(
      item: pushItem(
        idempotencyKey: _uuid.v7(),
        occurredAt: _now(),
        type: 'payment',
        data: paymentData(
          paymentId: paymentId,
          customerId: customerId,
          amount: amountPaisa,
          bank: bank,
        ),
      ),
      recordId: paymentId,
      customerId: customerId,
      delta: -amountPaisa,
    );
    return paymentId;
  }

  /// Record what happened at a visit. Works offline.
  Future<String> recordVisit(
    String customerId,
    VisitOutcome outcome, {
    DateTime? promiseDate,
    int? promiseAmount,
    String? note,
  }) async {
    if (outcome == VisitOutcome.promise && promiseDate == null) {
      throw ArgumentError('a promise needs a date');
    }
    if (promiseAmount != null && promiseAmount <= 0) {
      throw ArgumentError('promised amount must be greater than zero');
    }
    final visitId = _uuid.v7();
    final position = await locator.current();
    await store.record(
      item: pushItem(
        idempotencyKey: _uuid.v7(),
        occurredAt: _now(),
        type: 'visit',
        data: visitData(
          visitId: visitId,
          customerId: customerId,
          outcome: outcome,
          promiseDate: promiseDate,
          promiseAmount: promiseAmount,
          note: note?.trim().isEmpty ?? true ? null : note!.trim(),
          latitudeE6: position?.latitudeE6,
          longitudeE6: position?.longitudeE6,
          accuracyM: position?.accuracyM,
        ),
      ),
      recordId: visitId,
      customerId: customerId,
      delta: 0,
    );
    return visitId;
  }

  /// Owner dashboard (owners and managers, online only).
  Future<Map<String, Object?>> dashboard() =>
      api.getMap('/v1/reports/dashboard');

  /// Who to collect from today: credit schedules, installment dues and
  /// promises (online only). Agents get their own customers.
  Future<List<Map<String, Object?>>> today() async {
    final list = await api.getList('/v1/recovery/today');
    return list.map((p) => (p as Map).cast<String, Object?>()).toList();
  }

  /// Promises from the shop's report (online only).
  Future<List<Map<String, Object?>>> promises() async {
    final list = await api.getList('/v1/reports/promises');
    return list.map((p) => (p as Map).cast<String, Object?>()).toList();
  }

  /// Push everything queued, then pull until up to date. Safe to repeat;
  /// an interrupted sync resumes where it stopped.
  Future<SyncReport> sync() async {
    var pushed = 0, rejected = 0, pulled = 0;
    while (true) {
      final batch = await store.pending(maxPush);
      if (batch.isEmpty) break;
      final before = await store.pendingCount();
      final results = await api.push(batch);
      pushed += batch.length;
      rejected += results.where((r) => r.status == ItemStatus.rejected).length;
      await store.applyPushResults(results);
      if (await store.pendingCount() >= before) {
        throw StateError('server did not acknowledge pushed changes');
      }
    }
    while (true) {
      final page = await api.pull(await store.cursor());
      pulled += page.changes.length;
      await store.applyChanges(page.changes);
      if (!page.hasMore) break;
    }
    return SyncReport(pushed, rejected, pulled);
  }
}
