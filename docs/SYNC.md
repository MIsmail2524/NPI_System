# Sync protocol and conflict rules

Status: skeleton (Phase 0). Filled in during Phase 2. Decision record: `docs/decisions/ADR-0002-sync-strategy.md`.

## Protocol
- `POST /v1/sync/push`: batch of client mutations `{ idempotency_key, entity, op, payload, client_time, device_id }`.
- `GET /v1/sync/pull?since=<change_seq>`: ordered changes after the cursor.
- `WS /v1/stream`: server sends `{ "latest_seq": N }` hints only.

## Conflict rules (to be tested in Phase 2)
| Data | Rule |
|---|---|
| Ledger entries, payments, bills, orders, stock movements | Insert-only. No conflicts; corrections are reversals |
| Customer / product master data | Field-level last-writer-wins by server receive time; history in audit log |
| Credit limit, price, discount over limit | Server authority; offline edits become approval requests |
| Negative stock after sync | Accepted, flagged for review |

## Invariants (property-tested)
- Replaying any push batch any number of times yields the same server state.
- After all devices sync, every device's balances equal the server's.
