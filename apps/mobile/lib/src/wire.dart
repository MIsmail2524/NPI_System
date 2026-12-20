// Sync wire format. Must match `crates/core/src/sync.rs` (see docs/SYNC.md);
// test/wire_test.dart checks it against fixtures in the Rust format.

/// RFC 3339 UTC timestamp, as the server expects.
String rfc3339(DateTime t) =>
    '${t.toUtc().toIso8601String().split('.').first}Z';

Map<String, Object?> pushItem({
  required String idempotencyKey,
  required DateTime occurredAt,
  required String type,
  required Map<String, Object?> data,
}) => {
  'idempotency_key': idempotencyKey,
  'occurred_at': rfc3339(occurredAt),
  'mutation': {'type': type, 'data': data},
};

/// A payment; `bank` marks card, bank transfer, JazzCash or Easypaisa
/// (left out for cash, which is the default on the server).
Map<String, Object?> paymentData({
  required String paymentId,
  required String customerId,
  required int amount,
  bool bank = false,
}) => {
  'payment_id': paymentId,
  'customer_id': customerId,
  'amount': amount,
  if (bank) 'method': 'bank',
};

enum VisitOutcome { paid, partial, promise, notHome, refused, shifted }

String visitOutcomeName(VisitOutcome o) => switch (o) {
  VisitOutcome.paid => 'paid',
  VisitOutcome.partial => 'partial',
  VisitOutcome.promise => 'promise',
  VisitOutcome.notHome => 'not_home',
  VisitOutcome.refused => 'refused',
  VisitOutcome.shifted => 'shifted',
};

Map<String, Object?> visitData({
  required String visitId,
  required String customerId,
  required VisitOutcome outcome,
  DateTime? promiseDate,
  int? promiseAmount,
  String? note,
  int? latitudeE6,
  int? longitudeE6,
  int? accuracyM,
}) => {
  'visit_id': visitId,
  'customer_id': customerId,
  'outcome': visitOutcomeName(outcome),
  'promise_date': promiseDate == null
      ? null
      : '${promiseDate.year.toString().padLeft(4, '0')}-'
            '${promiseDate.month.toString().padLeft(2, '0')}-'
            '${promiseDate.day.toString().padLeft(2, '0')}',
  'promise_amount': promiseAmount,
  'note': note,
  'latitude_e6': latitudeE6,
  'longitude_e6': longitudeE6,
  'accuracy_m': accuracyM,
};

/// One change from `GET /v1/sync/pull`.
class Change {
  Change({
    required this.seq,
    required this.entity,
    required this.entityId,
    required this.payload,
    required this.createdAt,
    required this.delta,
    required this.customerId,
  });

  final int seq;
  final String entity;
  final String entityId;
  final Map<String, Object?> payload;
  final String createdAt;

  /// Effect on what the customer owes, computed by the server.
  final int delta;

  /// Customer the change concerns, set by the server.
  final String? customerId;

  String get type => payload['type'] as String;
  Map<String, Object?> get data =>
      (payload['data'] as Map).cast<String, Object?>();

  factory Change.fromJson(Map<String, Object?> json) => Change(
    seq: json['seq'] as int,
    entity: json['entity'] as String,
    entityId: json['entity_id'] as String,
    payload: (json['payload'] as Map).cast<String, Object?>(),
    createdAt: json['created_at'] as String,
    delta: (json['delta'] as int?) ?? 0,
    customerId: json['customer_id'] as String?,
  );
}

enum ItemStatus { applied, duplicate, rejected }

class PushResult {
  PushResult(this.idempotencyKey, this.status, this.reason);

  final String idempotencyKey;
  final ItemStatus status;
  final String? reason;

  factory PushResult.fromJson(Map<String, Object?> json) => PushResult(
    json['idempotency_key'] as String,
    ItemStatus.values.byName(json['status'] as String),
    json['reason'] as String?,
  );
}
