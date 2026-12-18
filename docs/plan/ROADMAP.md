# Roadmap — phases

Each phase gets its own detailed plan file (`docs/plan/phase-XX-*.md`) with acceptance criteria. **No phase starts coding without owner approval.** Estimates assume one developer with AI assistance and are rough.

## Phase 0 — Foundations (≈1 week)
Monorepo skeleton (`crates/core`, `crates/server`, `apps/desktop`, `apps/mobile`, `apps/customer`), toolchains, CI (fmt, clippy, tests, `cargo audit`, `cargo deny`, gitleaks), Docker Compose dev stack (Postgres, MinIO), `.env.example`, ADRs approved, architecture/security/performance docs.
**Done when:** CI is green on an empty-but-wired project; `docker compose up` gives a working dev stack; README explains setup in under 10 steps.

## Phase 1 — Money core + data model (≈2 weeks)
`Paisa` type, double-entry ledger, accounts (cash, customer receivable, sales, supplier payable, agent cash-in-hand), reversals, installment schedule generator (daily/weekly/15-day/monthly, holidays/skip-days rule), balance derivation, PostgreSQL schema + RLS + migrations, tenant isolation tests.
**Done when:** property-based tests prove ledger always balances; schedule generator handles edge cases (month-end, leap year, partial payments, overpayment); RLS test suite proves cross-tenant access is impossible.

## Phase 2 — Auth, devices, sync engine (≈2–3 weeks)
Tenants, users, roles, Argon2id, device registration, access/refresh tokens, rate limiting, audit log; sync push/pull + WebSocket notify; idempotency store; conflict rules (`docs/SYNC.md`).
**Done when:** chaos tests (random disconnects, duplicate pushes, out-of-order delivery, two devices offline) end with identical balances on server and all clients; 1,000 changes sync in < 3 s.

## Phase 3 — Desktop MVP (≈4 weeks)
Tauri app: login, customers, products, billing (cash/credit/installment), customer ledger + statement, cash book, day-end closing, expenses, returns, thermal + A4 printing (English + Urdu), approvals, offline mode. Candela data import tool.
**Done when:** owner can run a real day of shop work in parallel with Candela and day-end totals match; bill < 200 ms; search < 100 ms on 100k customers; keyboard-only flow for billing.

## Phase 4 — Recovery app (≈3 weeks)
Flutter app for agents: route/due list, customer statement, collect payment, visit outcomes, promise-to-pay, GPS/photo proof, place order, offline, cash handover flow; desktop screens for assigning routes and reviewing collections.
**Done when:** a full week of field recovery in airplane-mode-then-sync cycles produces zero duplicate or lost payments; handover reconciliation matches to the paisa.

## Phase 5 — Notifications (≈1.5 weeks)
WhatsApp Cloud API integration (templates: payment receipt, order placed, due reminder, OTP), delivery webhooks, retry/outbox worker, SMS fallback option, push notifications (FCM), scheduled reminders.
**Done when:** every order/payment produces exactly one message even under retries; failed sends are visible and retryable from the desktop.

## Phase 6 — Customer app + owner dashboard (≈3 weeks)
Customer login (OTP), statement, schedule, catalogue + order placement, order status; owner live dashboard (mobile).
**Done when:** a customer order reaches the shop desktop in < 3 s and WhatsApp in < 10 s; customer can only ever see their own data (tested).

## Phase 7 — Production hardening + launch for own shop (≈2 weeks)
Hosting setup, TLS, backups with tested restore, monitoring/alerts (uptime, errors, slow queries), signed auto-updates for desktop, Play Store internal release, security review + dependency scan, load test, runbook. Go-live and decommission Candela after a parallel-run period.

## Phase 8 — SaaS readiness (≈3 weeks)
Tenant self-onboarding, subscription plans + billing, super-admin console, white-label, per-tenant WhatsApp onboarding, terms/privacy policy, support tooling. Then: attendance hardware, payroll, multi-branch, FBR module, online payments (P2/P3 features) as separate small phases.

## Rough total to own-shop go-live: ~4–5 months. SaaS-ready: ~5–6 months.
