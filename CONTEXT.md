# CONTEXT — handoff file

> Keep this file current. Anyone (human or LLM) picking up the project should be able to continue from here alone.
> Read order: `AGENTS.md` → this file → `docs/plan/ROADMAP.md` → latest `docs/plan/phase-*.md`.

## Current state (2026-12-19)
- **Repo:** github.com/MIsmail2524/NPI_System (private). `main` = planning docs only.
- **PR #1 `feature/foundations` (Phase 0):** workspace, API health endpoint, first migration, dev stack, desktop + Flutter shells, CI, Makefile, docs. Fixes after first CI run: chrono → time (RUSTSEC-2026-0543 unmaintained), test-helper lint, gitleaks permissions.
- **PR #2 `feature/money-core` (Phase 1, stacked on #1):**
  - `crates/core`: `Paisa`/`Bps` (checked, half-away-from-zero rounding), pack units + mixed quantities, double-entry `JournalEntry` (balanced by construction, reversals), posting rules (sale, payment, agent handover with shortage, return, write-off, opening balance), installment terms/schedules/FIFO allocation/ageing. Rules in `docs/MONEY.md`.
  - Migration 2: users, customers, products, product_units, journal_entries, postings, account_balances (trigger-maintained, SECURITY DEFINER, app read-only), installment_plans/dues (dues must sum to financed, checked at commit), audit_log. FORCE RLS everywhere; append-only triggers (UPDATE/DELETE/TRUNCATE) on ledger/dues/audit; entries must balance at commit; postings only with their own new entry (`created_xact`).
  - `crates/server`: `db::begin_tenant` (SET LOCAL ROLE npi_app + app.tenant_id), `ledger::insert_entry` (idempotent; reused key with different entry is refused), balance + mismatch checks.
  - Tests: `crates/server/tests/ledger_db.rs` (isolation, append-only, balance cache, idempotency, reversals, savepoints).
- **Verification model:** the dev laptop has faulty RAM (see blockers), so **CI on GitHub is the source of truth**. Code is written locally and verified only by CI.
- **Phase 1 still to do:** installment plan persistence API + tests, CHANGELOG/ARCHITECTURE updates, merge #1 then #2.
- **Phases 2–3:** not started.

## BLOCKERS
1. **Faulty RAM (confirmed by repeated evidence).** 25+ random crashes (SIGSEGV/SIGILL/SIGBUS, malloc corruption) in rustc, cargo, LLVM, Dart, python after the 08:33 reboot; kernel shows no disk errors; temps normal. Reboot did not help. Owner must run memtest86+ and remove/reseat the SODIMM (ThinkPad T14 Gen 1: 8 GB soldered + 1 slot). Until fixed, do not trust any local build or test result; locally built `cargo-deny`/`cargo-audit` binaries may be miscompiled.
2. **Docker** daemon is stopped and its content store had a corrupted layer. Fix: `sudo systemctl enable --now docker.socket docker` (after clearing the ingest dir, see earlier instructions in git history of this file).
3. **Android SDK licences** not accepted — owner must run `flutter doctor --android-licenses`.

## Toolchain status
- Installed: Rust 1.100.1 (rustup, `~/.cargo`), pnpm 9, Flutter stable (`~/development/flutter`), Android cmdline-tools (`~/Android/Sdk`, no packages yet), JDK 21 (use `JAVA_HOME=/usr/lib/jvm/java-21-openjdk-amd64`; system default is 25), docker-compose-v2. System apt packages for Tauri installed.
- Shell sessions started before the docker group change need `sg docker -c "..."`.

## Deferred
- Fingerprint device model (attendance uses manual/PIN until then).
- Hosting provider and budget.

## Owner answers (2026-12-19)
- Sells on **both** credit (udhaar) and installments (qist). Shop sells hardware, but the system must stay product-agnostic.
- Candela data available as **both CSV and SQL**.
- Installment details (fixed amounts, late fees, guarantors): standard defaults — fixed schedule, any-amount collection, no late fees, guarantor/CNIC optional.
- Shop will have a separate WhatsApp number; **notification recipients must be configurable per tenant** (shop, owner, others, per event type).
- Hosting: decide later.
- Attendance: **fingerprint device** (model to confirm).
- Units: whole-number quantities, with pack units such as dozen/box (conversion factor). Everything else: **use standard Pakistani retail defaults** → recorded in `docs/plan/BUSINESS-RULES.md` (each is a per-tenant setting).

## Decisions log (short)
| Date | Decision | Where |
|---|---|---|
| 2026-12-19 | Rules moved to `AGENTS.md` (neutral for any assistant); `CLAUDE.md` imports it | AGENTS.md |
| 2026-12-19 | Commits only under owner's name, no tool attribution, small incremental pushes | AGENTS.md |
| 2026-12-19 | ADR-0001 (Rust) and ADR-0002 (custom sync) accepted | docs/decisions |
| 2026-12-19 | Business defaults set (Pakistani retail standard) | docs/plan/BUSINESS-RULES.md |
| 2026-12-19 | Quantities: integer base units + pack units (dozen etc.) | BUSINESS-RULES.md |
| 2026-12-19 | Dev S3 = SeaweedFS (MinIO community images discontinued) | docker-compose.yml |
| 2026-12-19 | Shared crate named `npi-core` (plain `core` clashes with Rust std) | crates/core |
| 2026-12-19 | Dates: `time` crate everywhere (chrono unmaintained, sqlx has no jiff support) | Cargo.toml |
| 2026-12-19 | API always runs tenant work as role `npi_app` via `SET LOCAL ROLE`, so RLS applies regardless of connection user | crates/server/src/db.rs |
| 2026-12-19 | CI is the source of truth while the dev machine is unstable | CONTEXT.md |

## Next step
1. Get PR #1 green → merge to `main`; retarget PR #2 to `main`, get green → merge.
2. Finish Phase 1 (installment plan persistence + tests), then Phase 2 (auth, devices, sync engine) per `docs/plan/ROADMAP.md`.
3. Owner: fix RAM, start Docker, accept Android licences.
