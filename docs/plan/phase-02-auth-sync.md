# Phase 2 — Auth, devices, sync engine

Status: **In progress** (approved by owner with phases 0–3) · Branch: `feature/auth-sync`

## Slices
1. Users + Argon2id + DB lockout; devices with bill prefixes; opaque access/refresh tokens with rotation and reuse detection; `POST /v1/auth/login`, `/v1/auth/refresh`, `/v1/auth/logout`.
2. Auth extractor + role checks (owner, manager, cashier, agent); audit log entries for logins and sensitive actions.
3. Sync: `changes` log with per-tenant seq; `POST /v1/sync/push` (customer upsert, payment, installment sale, installment payment); `GET /v1/sync/pull`; `GET /v1/stream` (WebSocket hints).
4. `docs/SYNC.md` completed; tests.

## Acceptance criteria
- [ ] Wrong password, unknown user and locked user are indistinguishable to the client; 5 failures lock the account.
- [ ] Refresh rotation works; reusing an old refresh token revokes the family.
- [ ] Revoked device / expired token → 401. Wrong role → 403.
- [ ] Push replayed any number of times = same state; mutations from another tenant impossible.
- [ ] Randomised test: shuffled + duplicated pushes from several devices end with identical balances.
- [ ] 1,000 changes pushed and pulled in < 3 s (CI timing test).
- [ ] CI green.
