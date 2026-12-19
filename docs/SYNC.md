# Sync protocol and conflict rules

Decision record: `docs/decisions/ADR-0002-sync-strategy.md`. Implementation: `crates/server/src/sync.rs`. Tests: `crates/server/tests/sync_api.rs`.

## Authentication
All sync endpoints need `Authorization: Bearer <access token>` (see `docs/research/02-auth-and-sync.md`). The shop (tenant), user, role and device come from the token, never from the request body.

## Push — `POST /v1/sync/push`
```json
{ "mutations": [
  { "idempotency_key": "<uuid v7>", "occurred_at": "2027-01-15T10:00:00Z",
    "mutation": { "type": "payment", "data": { "payment_id": "<uuid>", "customer_id": "<uuid>", "amount": 150000 } } }
] }
```
- At most 500 mutations per request. Amounts are paisa (integers).
- Each mutation runs in its own savepoint, with deferred database checks forced at its end. One bad mutation never blocks the others.
- Response: one result per mutation, in order: `applied` (with `seq`), `duplicate` (key seen before; the original `seq`) or `rejected` (with `reason`). Clients drop `applied`/`duplicate` items from their outbox. They keep `rejected` items for the user to review, never silently.

| `type` | Roles | Effect |
|---|---|---|
| `customer_upsert` | owner, manager, cashier | Create or update profile fields (not the credit limit) |
| `payment` | all | Ledger payment. Agents' money goes to their own cash-in-hand account, staff's to the shop cash |
| `installment_sale` | owner, manager, cashier | Sale entry + plan + dues (shared core rules) |
| `installment_payment` | all | Payment linked to a plan |
| `bill` | owner, manager, cashier | Counter bill with lines; number must use the device's prefix (`D01-000123`); cashier discount ≤ 2% |
| `visit` | all | Recovery visit outcome, optional promise (date + amount), note, GPS in microdegrees |

Agents may only record payments, plan payments and visits for customers assigned to them.

## Pull — `GET /v1/sync/pull?since=<seq>&limit=<n>`
Returns changes with `seq > since` in order (max 1,000), plus `latest_seq` and `has_more`. Clients store the last applied `seq` and repeat while `has_more`.

Each change also carries:
- `customer_id`: the customer it concerns.
- `delta`: its effect on what that customer owes, in paisa, computed by the server with `retailos-core`. Mobile clients add these integers instead of re-implementing money rules.

Agents receive only changes about customers assigned to them.

The wire format is pinned by shared fixtures in `crates/core/tests/fixtures/`, checked by both `crates/core/tests/wire_contract.rs` and `apps/mobile/test/wire_test.dart`.

## Real-time — `GET /v1/stream` (WebSocket)
Server sends `{"latest_seq": N}` when the shop has new changes. The client then pulls. Hints may be dropped (slow client, reconnect), so clients also pull on reconnect and on a timer. Current implementation: in-process broadcast, which assumes **one API instance**. Use Postgres LISTEN/NOTIFY or Redis before scaling out.

## Conflict rules
| Data | Rule | Tested by |
|---|---|---|
| Ledger entries, payments, sales, plans, dues | Insert-only; idempotency key + entry id; corrections are reversals | `replayed_push_applies_once`, `chaotic_delivery_still_balances_exactly` |
| Customer profile | Last write wins, in server receive order; history in `changes` | `pushed_changes_reach_other_devices_in_order` |
| Credit limit, prices, discounts over limit | Not syncable; server-side endpoints with approval (Phase 3) | — |
| Another shop's records | Invisible; writes rejected by row-level security | `shops_never_see_or_touch_each_others_data` |

## Invariants
- Replaying any push any number of times gives the same server state.
- `seq` is gap-free and strictly increasing per shop (`tenant_counters` row lock).
- Ledger balance cache always equals the sum of postings (`balance_mismatches() == 0`).

## Known limits (next phases)
- When a customer is newly assigned to an agent, the agent receives the reassignment but not older history below its cursor. Until a fix lands, the agent app should do a full resync (`since=0`) after reassignment.
- WebSocket connections are not closed when the access token expires; clients reconnect with a fresh token on refresh.
