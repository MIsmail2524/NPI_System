# Phase 1 — Money core + data model

Status: **Complete — pending merge** (approved by owner with phases 0–3) · Branch: `feature/money-core`

## Goal
One audited implementation of money, ledger, posting rules, quantities and installment schedules in `crates/core`, plus the PostgreSQL schema that stores them with tenant isolation.

## Slices
1. `crates/core` (no I/O) — **done in this branch**: `Paisa`/`Bps` with checked arithmetic and the rounding rule; pack units and mixed quantities; balanced, append-only journal entries with reversals; posting rules per business event; installment terms, schedules, FIFO allocation, overdue/ageing. Rules documented in `docs/MONEY.md`.
2. Database schema — **done**: tenants, users (stub), customers, products + pack units, journal entries + postings (append-only trigger, no UPDATE/DELETE grants), account balances cache, installment plans + dues, idempotency keys, audit log. RLS on every table.
3. Installment persistence — **done**: `crates/server/src/installments.rs` writes the sale entry, plan and dues in one transaction; payments link to a plan through append-only `plan_payments`; status uses the core rules.
4. Tests: property tests for ledger/schedule invariants (done in core); SQL tests proving cross-tenant reads/writes fail and UPDATE/DELETE on ledger tables fail; nightly balance rebuild check equals cache.

## Acceptance criteria
- [x] Property tests: ledger always nets to zero; reversals restore zero; schedules sum exactly; allocation conserves money.
- [x] Edge cases: month-end and leap-year schedules, overpayment, partial payments, overflow.
- [x] RLS suite: tenant A cannot select/insert/update rows of tenant B on every table.
- [x] Ledger tables reject UPDATE and DELETE (trigger + grants).
- [x] CI green.
