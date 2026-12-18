# CONTEXT — handoff file

> Keep this file current. Anyone (human or LLM) picking up the project should be able to continue from here alone.
> Read order: `AGENTS.md` → this file → `docs/plan/ROADMAP.md` → latest `docs/plan/phase-*.md`.

## Current state (2026-12-19, end of session)
- **Phase:** Phase 0 (Foundations) **in progress** on branch `feature/foundations` (pushed). Phases 0–3 approved by owner.
- **Repo:** github.com/MIsmail2524/NPI_System (private). `main` = planning docs only.
- **Done in Phase 0 so far:**
  - Cargo workspace (`Cargo.toml`): `crates/core` (`npi-core`), `crates/server` (`npi-server`, Axum, `GET /v1/health` with DB check), `crates/worker` (stub), `apps/desktop/src-tauri` (`npi-desktop`).
  - First reversible migration `crates/server/migrations/20261219000001_foundations.*.sql`: `npi_app` role, `app_current_tenant()` helper, `tenants` table with FORCE RLS.
  - `docker-compose.yml`: Postgres 17 + SeaweedFS (S3) — MinIO dropped because its community images are no longer published. `.env.example` documents all variables.
  - Desktop: Tauri 2 + React/TS, strict CSP, opener plugin removed, shows `npi_core::VERSION`. Frontend `pnpm build` passes.
- **Not done yet in Phase 0:** Flutter apps (`apps/mobile`, `apps/customer`), CI workflows, Makefile/justfile, `docs/SYNC.md`, README setup section, health endpoint integration test, cargo-deny/cargo-audit/sqlx-cli installs.

## BLOCKERS (must fix before continuing)
1. **Machine instability — suspected faulty RAM.** Kernel log shows random segfaults in rustc, LLVM, libgcc and python since 00:37 on 2026-12-19, across different cores; temps normal. Builds fail on random crates and left corrupted `.rmeta` files. Run memtest86+ / reseat or remove the SODIMM (ThinkPad T14 Gen 1: 8 GB soldered + 1 slot). After fixing, run `cargo clean` before building.
2. **Docker content store corrupted** for one Postgres layer (`sha256:70b1bfee…`), likely the same root cause. Fix: stop docker, delete `/var/lib/docker/containerd/daemon/io.containerd.content.v1.content/ingest`, start docker (needs sudo).
3. **Android SDK licences** not accepted — owner must run `flutter doctor --android-licenses` themselves.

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

## Next step
1. Owner fixes blockers above.
2. `cargo clean && cargo build --workspace`, then `docker compose up -d --wait` and verify `/v1/health`.
3. Finish Phase 0 remaining items (Flutter apps, CI, Makefile, docs), open PR, merge when green.
4. Phase 1: money core in `crates/core` (Paisa type, double-entry ledger, reversals, installment schedules, payment allocation, pack units) + schema/RLS; see `docs/plan/BUSINESS-RULES.md`.
