# ADR-0002: Sync strategy — custom outbox + cursor-based delta sync

- Status: **Accepted** (2026-12-19, owner approved standard defaults)
- Date: 2026-12-19

## Decision
- Clients write locally first (SQLite + SQLCipher), in the same transaction as an `outbox` row.
- A push worker sends outbox batches to `POST /v1/sync/push`. Each mutation carries an idempotency key, and the server stores processed keys, so replaying a batch is a no-op.
- The server assigns every accepted change a per-tenant monotonic `change_seq`. Clients call `GET /v1/sync/pull?since=<seq>` and apply changes in order.
- A WebSocket `/v1/stream` only says "new changes up to seq N". Data always flows through pull, which keeps one code path.
- Conflicts:
  - Ledger, payments, bills, orders: insert-only, so no conflicts. Reversals are new entries.
  - Master data (customer, product): field-level last-writer-wins by server receive time, with the full history in the audit log.
  - Money-sensitive fields (credit limit, price, discount above the role's limit): server authority. Offline edits are queued as *requests* that need approval.
  - Stock: movements are insert-only. Negative stock is allowed offline but flagged on the server for review.

## Alternatives
PowerSync (licence and vendor dependency for a product we resell) and ElectricSQL (read-path only). Reconsider PowerSync if custom sync takes longer than 1.5× its estimate.
