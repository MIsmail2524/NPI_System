# NPI System — Engineering Rules

> Read this file first, then `CONTEXT.md` (current state + next step), then `docs/plan/ROADMAP.md`.
> These rules apply to any developer or AI assistant working in this repo.

## Product
A hosted, real-time, multi-tenant system for retail shops that sell on cash, credit (udhaar) and installments (qist):
1. **Desktop app** (shop core): billing/POS, customers, credit ledger, cash book, remaining balances, installment plans with daily / weekly / 15-day / monthly schedules, recovery, attendance, reminders, inventory, purchases, suppliers, expenses, returns, day-end closing, reports, thermal + A4 printing.
2. **Recovery app** (mobile, for field agents): assigned route, customer bills and balances, collect payment, record promise-to-pay, place orders, photo + GPS visit proof, Bluetooth receipt printing, full offline operation, cash handover to shop.
3. **Customer app** (Android + PWA): statement, installment schedule, payment history, place orders.
4. **Backend**: one versioned API, real-time sync, WhatsApp notifications (official WhatsApp Business Cloud API only), push notifications, object storage for images.

Used first by the owner's own shop, then sold to other shops (SaaS, multi-tenant). Urdu + English (RTL), Pakistan context (PKR, power cuts, weak internet, low-end Android phones).

## Non-negotiable priorities (in this order)
1. Financial correctness 2. Security 3. Speed 4. Scalability 5. Usability 6. Features

## Mandatory engineering rules
- **Money**: integer paisa (`i64`/`bigint`) only, never floats. Rounding rules written down in one place and tested.
- **Ledger** is APPEND-ONLY, double-entry. Corrections are reversal entries, never UPDATE/DELETE. Balances are derived (materialized views/caches rebuilt from the ledger and verifiable).
- **Idempotency**: every payment/order/bill write carries a client-generated idempotency key (UUIDv7). Retries must never double-record.
- **IDs**: UUIDv7 generated on the client so offline records have stable IDs. Human-readable bill numbers are per-device ranges (`D01-000123`) so they never collide offline.
- **Offline-first**: desktop and mobile use an encrypted local DB (SQLite + SQLCipher), an outbox queue, and delta sync. Conflict rules live in `docs/SYNC.md` and are tested.
- **Multi-tenant**: `tenant_id` on every row, enforced by PostgreSQL row-level security. Tests must prove tenant A can never read or write tenant B.
- **Security**: Argon2id, short-lived access tokens + rotating refresh tokens bound to a registered device, RBAC (owner, manager, cashier, recovery agent, customer), approval for discounts/deletions/reversals, immutable audit log, TLS everywhere, encryption at rest, input validation at the API edge, rate limiting, no secrets in code (`.env` + `.env.example`), dependency scanning, signed desktop/mobile updates. See `docs/SECURITY.md`.
- **Images**: object storage (S3-compatible) only, never in the DB. Presigned uploads, client-side compression, server-side validation/thumbnail/hash, private buckets with signed URLs, separate encrypted bucket for sensitive documents (CNIC etc.).
- **Printing**: direct ESC/POS for thermal printers, Urdu rendered as a bitmap via proper text shaping, A4 PDF invoices, print queue with retry, reprints marked DUPLICATE and logged.
- **WhatsApp**: official Cloud API only, pre-approved templates, never unofficial libraries (account bans + legal risk).
- **Data**: never commit real customer data, secrets, or database dumps. Use generated fake data for tests and demos.
- **Time**: store UTC (`timestamptz`); display in the tenant's timezone (default `Asia/Karachi`). Business day boundaries are per tenant.

## Technology
Final choices are recorded as ADRs in `docs/decisions/`. Any deviation needs a new ADR first.
- Backend: Rust (Axum + SQLx) — see ADR-0001. PostgreSQL 17, Redis (optional until needed).
- Desktop: Tauri 2 + TypeScript (React) UI.
- Mobile (recovery) + customer app: Flutter.
- Monorepo. API: OpenAPI-documented, versioned (`/v1`). Migrations versioned and reversible.

## Working method (follow every time)
1. **RESEARCH**: before each phase, check current docs/best practice and write a short note in `docs/research/`.
2. **PLAN**: write the phase plan in `docs/plan/` with acceptance criteria. Wait for the owner's approval before coding a new phase.
3. **BUILD** in small vertical slices. One feature per branch: `feature/<name>`.
4. **TEST**: write tests with the code (unit, integration, end-to-end for money flows). Run the full suite, linters, type checks and security scans.
5. **DEBUG**: find the root cause, fix it, re-run everything. Never delete or weaken a test to make it pass. Never hide errors.
6. **COMMIT**: small conventional commits (`feat:`, `fix:`, `test:`, `docs:`, `chore:`), push the branch, open a PR with summary, test results and risks. Merge to `main` only when all checks pass.
7. **REPORT**: after each phase: what was built, what was tested, known issues, next phase.
8. Keep `CHANGELOG.md`, `README.md`, `docs/ARCHITECTURE.md` and **`CONTEXT.md`** up to date. Update `CONTEXT.md` at the end of every working session so another developer or LLM can continue.

## Git identity and attribution
- All commits are authored as the repo owner (`MIsmail2524`). No AI co-author trailers, no "generated by" lines, no tool mentions in commits, PRs, code comments or docs.
- Commit and push in small increments as work progresses, not in one large dump.

## Quality gates (a phase is not "done" until all pass)
- All tests green; coverage on ledger/sync/auth code near 100%.
- No linter or type errors; no high/critical dependency vulnerabilities.
- Performance targets met (`docs/PERFORMANCE.md`).
- Accessibility and keyboard-only usability checked for desktop screens.
- Security checklist for the phase completed (`docs/SECURITY.md`).

## Stop and ask the owner when
- A decision affects money logic, security, data model, costs, or licensing.
- Requirements are ambiguous.
- The same error persists after 3 different fix attempts (explain what was tried).
- Credentials, accounts or paid services are needed.
