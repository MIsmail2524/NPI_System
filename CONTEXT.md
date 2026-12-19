# CONTEXT — handoff file

> Keep this file current. Anyone (human or LLM) picking up the project should be able to continue from here alone.
> Read order: `AGENTS.md` → this file → `docs/plan/ROADMAP.md` → latest `docs/plan/phase-*.md`.

## Current state (2026-12-19, 11:45)
- **Repo:** github.com/MIsmail2524/NPI_System (private).
- **Merged to `main`:** PR #1 (Phase 0 foundations), PR #2 (Phase 1 money core + ledger DB). Both green on all 7 CI checks.
- **Open: PR #10 `feature/auth-sync` (Phase 2)** — Argon2id login with DB lockout (5 fails → 15 min), devices with bill prefixes (D01…), opaque access (15 min) / refresh (30 days, rotating, reuse revokes family) tokens stored as SHA-256, `AuthUser` extractor + roles, audit log of logins; sync push (savepoint per item, receipts for idempotency, deferred checks per item), pull (cursor), WebSocket hints (in-process broadcast; single instance). Migrations 4–5. Tests: `tests/auth_api.rs` (11), `tests/sync_api.rs` (9, incl. chaos + 1,000-change timing). Docs: `docs/research/02-auth-and-sync.md`, `docs/SYNC.md`.
  - Local verification of Phase 2 **not possible** (machine crashing); waiting on CI.
- **Phase 3 (desktop MVP):** plan written (`docs/plan/phase-03-desktop-mvp.md`), no code yet.
- **Dependabot PRs #3–#9:** opened automatically (major bumps: actions/checkout 7, setup-node 7, gitleaks-action 3, pnpm/action-setup 6, typescript 7, cupertino_icons 2). Not reviewed or merged — each needs its CI run and a changelog check.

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
| 2026-12-19 | Login resolves the shop via SECURITY DEFINER functions; tenants/devices/sessions are RLS-enabled but not FORCE'd so those functions can run before a tenant context exists | migration 4 |

## Next step
1. PR #10 green → merge.
2. Phase 3 slice 1: Tauri local store + outbox + sync engine (see plan). Needs a working build machine — Tauri crates are where local compiles hang.
3. Known gap before Phase 4: agents pull the whole shop's change log; filter to assigned customers.
