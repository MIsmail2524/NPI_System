# Architecture (draft)

```
 ┌──────────────┐   ┌──────────────┐   ┌──────────────┐
 │ Desktop      │   │ Recovery app │   │ Customer app │
 │ Tauri + React│   │ Flutter      │   │ Flutter/PWA  │
 │ SQLite(SQLCi)│   │ SQLite(SQLCi)│   │ (online-only │
 │ outbox       │   │ outbox       │   │  + cache)    │
 └──────┬───────┘   └──────┬───────┘   └──────┬───────┘
        │ HTTPS /v1 + WebSocket /v1/stream    │
        └──────────────┬──────────┬───────────┘
                ┌──────▼──────────▼──────┐
                │ API (Rust, Axum)       │── Caddy (TLS) ── Cloudflare
                │ auth · sync · domain   │
                └──┬──────────┬───────┬──┘
                   │          │       │
            ┌──────▼───┐ ┌────▼────┐ ┌▼─────────────────┐
            │PostgreSQL│ │ Worker  │ │ Object storage   │
            │ RLS, WAL │ │ outbox →│ │ (R2/B2, private) │
            │ backups  │ │ WhatsApp│ └──────────────────┘
            └──────────┘ │ FCM, SMS│
                         └─────────┘
```

## Monorepo layout (planned)
```
crates/core          shared money/ledger/schedule/sync types (no I/O)
crates/server        Axum API + SQLx + migrations
crates/worker        notification + scheduled jobs (may start inside server)
apps/desktop         Tauri 2 (src-tauri uses crates/core) + React/TS UI
apps/mobile          Flutter recovery app
apps/customer        Flutter customer app (Android + web)
packages/api-client  generated from OpenAPI (TS + Dart)
docs/                research, plan, decisions (ADRs), ARCHITECTURE, SECURITY, PERFORMANCE, SYNC
```

## Key flows
- **Bill / payment:** client writes to local DB + outbox in one transaction → prints receipt immediately → push → server validates, posts ledger entries idempotently, assigns `change_seq` → notifies other devices → worker sends WhatsApp receipt.
- **Agent collection:** credit the customer's receivable, debit the agent's cash-in-hand account. On handover at the shop: credit agent cash-in-hand, debit shop cash. Any difference is posted as a shortage/excess entry that needs approval.
- **Order (agent or customer):** order record → outbox event → WhatsApp template to the shop with all items, quantities and amounts → shows live on the desktop orders screen → converted to a bill when fulfilled.

## Data model principles
- Every table has `tenant_id`, `id` (UUIDv7), `created_at`, `created_by`, `device_id`, and `change_seq` for synced tables.
- `ledger_entries` is append-only (DB trigger blocks UPDATE/DELETE; app role has no such grants).
- Balances are kept in `account_balances`, updated in the same transaction as each posting and checked by a nightly full rebuild that must match exactly.
