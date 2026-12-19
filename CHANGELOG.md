# Changelog

All notable changes are documented here. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]
### Security
- Replaced unmaintained `chrono` with `time` (RUSTSEC-2026-0543); pinned patched `libsqlite3-sys` (RUSTSEC-2026-0459).

### Added
- Money core (`npi-core`): paisa money type with one rounding rule, pack units, double-entry ledger with reversals, posting rules, installment schedules with FIFO allocation and ageing (`docs/MONEY.md`).
- Database: tenant-scoped customers, products, ledger, balance cache, installment plans/dues/payments and audit log; row-level security on every table; append-only and balance checks enforced by PostgreSQL.
- Server: tenant transactions, idempotent ledger writes, installment sale/payment/status.
- Monorepo: Rust workspace (`npi-core`, `npi-server`, `npi-worker`, `npi-desktop`), Flutter recovery and customer apps.
- API `GET /v1/health` with database check; first migration (tenants + row-level security helpers).
- Local dev stack (Postgres 17, SeaweedFS S3), `.env.example`, Makefile.
- CI: Rust fmt/clippy/tests with Postgres, cargo-deny, cargo-audit, desktop typecheck/build/audit, Windows compile check, Flutter analyze/test, gitleaks; Dependabot.
- Project rules, research notes, proposed ADRs, feature catalogue, roadmap, architecture/security/performance drafts, handoff context file.
