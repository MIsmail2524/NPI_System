# Changelog

All notable changes are documented here. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]
### Added
- Monorepo: Rust workspace (`npi-core`, `npi-server`, `npi-worker`, `npi-desktop`), Flutter recovery and customer apps.
- API `GET /v1/health` with database check; first migration (tenants + row-level security helpers).
- Local dev stack (Postgres 17, SeaweedFS S3), `.env.example`, Makefile.
- CI: Rust fmt/clippy/tests with Postgres, cargo-deny, cargo-audit, desktop typecheck/build/audit, Windows compile check, Flutter analyze/test, gitleaks; Dependabot.
- Project rules, research notes, proposed ADRs, feature catalogue, roadmap, architecture/security/performance drafts, handoff context file.
