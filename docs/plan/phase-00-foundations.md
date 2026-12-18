# Phase 0 — Foundations

Status: **Planned, awaiting owner go-ahead** · Branch: `feature/foundations` · Estimate: ~1 week

## Goal
An empty but fully wired monorepo: every app builds, CI enforces the quality gates from day one, and a local dev stack starts with one command.

## Prerequisite (blocker)
Dev machine has **~7 GB free disk** (97% full). Toolchains + build caches need roughly:
Rust toolchain ~1.5 GB, Rust `target/` dirs 3–6 GB, Flutter SDK ~2.5 GB, Android SDK + emulator image 6–10 GB, Docker images (Postgres, MinIO) ~1 GB.
→ **Free at least 25–30 GB** before starting, or use an external/secondary disk for SDKs and build output.

## Tasks
1. **Toolchains** (user-level installs, no system changes beyond packages Tauri needs): rustup (stable) + clippy/rustfmt, `cargo-deny`, `cargo-audit`, `sqlx-cli`; pnpm; Flutter stable; Android SDK command-line tools; Tauri Linux deps (`webkit2gtk-4.1`, etc.).
2. **Monorepo scaffold**
   - Cargo workspace: `crates/core`, `crates/server` (Axum hello + `/v1/health`), `crates/worker` stub.
   - `apps/desktop`: Tauri 2 + React + TypeScript + Vite, depends on `crates/core`.
   - `apps/mobile` and `apps/customer`: Flutter projects (Android + web for customer).
   - `packages/api-client`: placeholder for generated OpenAPI clients.
3. **Dev stack**: `docker-compose.yml` with PostgreSQL 17 and MinIO (S3-compatible). `.env.example` with every variable documented; `.env` git-ignored.
4. **Database tooling**: SQLx migrations folder, a first reversible migration (tenants table + RLS helper function), `make db-reset`.
5. **CI (GitHub Actions)**: Rust fmt/clippy (`-D warnings`)/test, `cargo deny` + `cargo audit`; desktop lint + typecheck + test; Flutter analyze + test; gitleaks secret scan; Dependabot config. Build-only jobs for Tauri Windows target.
6. **Conventions**: `Makefile`/`justfile` with `setup`, `dev`, `test`, `lint`, `check`; EditorConfig; conventional-commit check; PR template with test results + risks + security checklist.
7. **Docs**: README setup section, `docs/SYNC.md` skeleton, ARCHITECTURE updated to the real layout, CONTEXT + CHANGELOG updated.

## Acceptance criteria
- [ ] `make setup && make check` passes on a clean clone (Linux).
- [ ] `docker compose up` starts Postgres + MinIO; `cargo run -p server` serves `GET /v1/health` → `200 {"status":"ok"}` with DB connectivity check.
- [ ] Tauri desktop window opens in dev mode and shows the app version from `crates/core`.
- [ ] Both Flutter apps build an Android debug APK; customer app builds for web.
- [ ] CI is green on the PR; a deliberately added fake secret is caught by gitleaks (then removed).
- [ ] No high/critical findings from `cargo deny`/`cargo audit`/`pnpm audit`.
- [ ] README setup ≤ 10 steps.

## Out of scope
Any business logic (money, ledger, customers) — that starts in Phase 1.

## Risks
- Low disk space (see prerequisite).
- Windows desktop build must be verified in CI (Windows runner) since development is on Linux.
