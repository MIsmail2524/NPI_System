# Phase 4 — Recovery app (field agents)

Status: **In progress** (owner: "continue with phase 3, 4 using CI") · Branch: `feature/recovery-app`

## Goal
Agents work a day of field recovery on a low-end Android phone with no signal for hours: see their customers and what each owes, collect payments, record visit outcomes and promises, and sync when signal returns — never losing or duplicating a payment.

## Design
- **No money maths in Dart.** The server adds `delta` (effect on what the customer owes, from `retailos-core`) to every pulled change. The app only adds integers. Payments it records itself have delta = −amount.
- Local SQLite (`sqflite`), the same shape as the desktop store: customers (with balance), events, outbox, meta (cursor, tokens).
- Same sync protocol as desktop (`docs/SYNC.md`): push outbox in batches, pull from cursor. Agents only receive their assigned customers (server-enforced).
- Refresh token kept in Android Keystore via `flutter_secure_storage`; access token in memory.
- New mutation `visit`: outcome (`paid`, `partial`, `promise`, `not_home`, `refused`, `shifted`), optional promise date + amount, note, GPS (lat/lng/accuracy). Stored append-only on the server (`visits`).

## Slices
1. Server: `delta` on changes; `visit` mutation + `visits` table; tests.
2. Flutter: models + wire format, money formatting/parsing (integers only), local store, sync engine; unit tests with an in-memory database and a fake HTTP server.
3. Flutter screens: login, my customers (search, sorted by amount owed), customer detail (statement), collect payment, record visit/promise; offline indicator.
4. Later in this phase: GPS capture (needs runtime permission), photo proof, Bluetooth printing, desktop screen for agent cash handover, broken-promise list.

## Acceptance criteria (slices 1–3)
- [ ] A payment recorded offline is pushed exactly once after any number of retries.
- [ ] App balance for a customer equals the server ledger after sync (contract test on the wire format).
- [ ] Agent sees only assigned customers; cannot record visits for others (server test).
- [ ] `flutter analyze` and `flutter test` green in CI.
