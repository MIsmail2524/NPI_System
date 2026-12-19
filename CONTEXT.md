# CONTEXT — handoff file

> Keep this file current. Anyone (human or LLM) picking up the project should be able to continue from here alone.
> Read order: `AGENTS.md` → this file → `docs/plan/ROADMAP.md` → latest `docs/plan/phase-*.md`.

## Current state (2026-12-19, afternoon)
- **Repo:** github.com/MIsmail2524/NPI_System (private).
- **Merged to `main`:** #1 Phase 0, #2 Phase 1, #10 Phase 2 (all 7 CI checks green; 86 Rust tests).
- **Open PR #11 `feature/desktop-mvp` (Phase 3)** — draft:
  - `crates/core/src/sync.rs`: wire types shared by server and clients; `bill` and `visit` mutations; `receivable_delta()`.
  - Server: bills + bill lines (migration 6), device-prefixed bill numbers, cashier 2% discount limit, agents limited to assigned customers (push and pull), `customer_id` + `delta` on every change.
  - `crates/client` (`npi-client`): SQLite store (FTS5 search, balances, events, outbox, cursor), API client with refresh, `Client` facade, sync engine. Tests: end-to-end against an in-process server on Postgres (`tests/e2e.rs`), 100k-customer search benchmark (`tests/search_perf.rs`).
  - Desktop (Tauri): commands over `npi-client`, background sync every 20 s; React screens: login, customers + statement + receive payment, new bill (Ctrl+Enter), installment sale with schedule preview (amounts computed in Rust). Vitest money tests.
  - Not yet: printing, cash book/day-end, returns/approvals UI, Candela import, Urdu labels, SQLCipher, OS keyring for tokens.
- **Open PR #12 `feature/recovery-app` (Phase 4, stacked on #11)** — draft:
  - Server: `visit` mutation + `visits` table (migration 7).
  - Flutter `apps/mobile`: `lib/src/{money,wire,store,api,sync,secure_tokens,screens}.dart`; tests: money, wire contract (shared fixtures), sync engine against a fake server, widget smoke test.
  - Not yet: GPS capture, photo proof, Bluetooth printing, desktop agent-handover screen, broken-promise list, orders (with WhatsApp in Phase 5).
- **Dependabot PRs #3–#9:** untouched; need review (major version bumps).

## BLOCKERS
1. **Faulty RAM — getting worse.** 13 kernel-logged crashes in the first 47 minutes after the 10:54 reboot; rustc hangs and crashes on every build; even `cargo clean` + rebuild fails 5/5 times. Local development is impossible until the memory is fixed (memtest86+, remove/reseat the SODIMM on the ThinkPad T14 Gen 1). CI is the only trustworthy build.
2. **Android SDK licences** not accepted — owner must run `flutter doctor --android-licenses`.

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
| 2026-12-19 | Opaque server-side tokens instead of JWT (instant revoke for lost phones / fired agents) | docs/research/02-auth-and-sync.md |
| 2026-12-19 | Offline client logic lives in `crates/client` (no Tauri dependency) so CI can test it end-to-end; Tauri is a thin command layer | crates/client |
| 2026-12-19 | Server sends each change's balance effect (`delta`) so the Flutter app needs no money rules | docs/SYNC.md |
| 2026-12-19 | rusqlite pinned to 0.41 so it shares patched libsqlite3-sys 0.39 with sqlx (one `links = sqlite3` allowed) | crates/client/Cargo.toml |
| 2026-12-19 | Login resolves the shop via SECURITY DEFINER functions; tenants/devices/sessions are RLS-enabled but not FORCE'd so those functions can run before a tenant context exists | migration 4 |

## Next step
1. Get #11 green → merge; retarget #12 to `main` → green → merge.
2. Phase 3 remaining slices (printing, day-end, approvals, Candela import) and Phase 4 remaining slices (GPS, handover screen, promises list).
3. Phase 5: WhatsApp Cloud API notifications + orders.
