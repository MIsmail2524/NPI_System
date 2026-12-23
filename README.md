# RetailOS

Real-time, offline-first shop management for retailers who sell on cash, credit and installments.

- **Desktop** (Tauri): billing, customer ledgers, installments, recovery, cash book, inventory, attendance, reports, thermal/A4 printing.
- **Recovery app** (Flutter): field agents collect payments and take orders offline, with GPS proof and WhatsApp receipts.
- **Customer app** (Flutter/PWA): statements, schedules, order placement.
- **Backend** (Rust + PostgreSQL): multi-tenant API, sync, WhatsApp Cloud API notifications.

> Selling RetailOS to another shop? Start with the one-page overview in `docs/PITCH.md`.

## Status
Phases 0–8 and the growth features are built and tested. What is done, partial or not built yet: [`docs/FEATURE_STATUS.md`](docs/FEATURE_STATUS.md). Current state for developers: [`CONTEXT.md`](CONTEXT.md).

## Quick start (try it on this computer)
```bash
scripts/run.sh setup      # first time only
scripts/run.sh demo       # database + server + a demo shop with sample data
scripts/run.sh desktop    # opens the desktop app
```
Phone apps: `scripts/run.sh mobile` (agent app on an Android emulator, or a phone on the same Wi-Fi) and `scripts/run.sh customer chrome` (customer app in the browser). Stop everything with `scripts/run.sh stop`.

### Demo logins
Local testing only. The demo shop and these passwords exist only in your own development database, never on a live server.

| Role | Shop code | Phone | Password |
|---|---|---|---|
| Owner | `demo` | `03000000001` | `demo-password-123` |
| Cashier | `demo` | `03000000002` | `demo-password-123` |
| Recovery agent (mobile app) | `demo` | `03000000003` | `demo-password-123` |

The demo shop has 6 products, 5 customers (one on a weekly recovery schedule), opening stock, two bills and one agent payment, all made up. For a real shop use `scripts/run.sh create-shop CODE "Shop name" "Owner name" PHONE`, which asks for the owner's password.

## Docs
- **Going live: [`docs/DEPLOY.md`](docs/DEPLOY.md)**
- [Engineering rules](AGENTS.md)
- [Architecture](docs/ARCHITECTURE.md) · [Security](docs/SECURITY.md) · [Performance](docs/PERFORMANCE.md)
- [Features](docs/plan/FEATURES.md) · [Decisions](docs/decisions/) · [Research](docs/research/)

## Repository layout
```
crates/core      shared money/ledger/schedule rules (no I/O)
crates/server    Axum API + PostgreSQL migrations
crates/worker    background jobs (notifications, reminders)
apps/desktop     Tauri 2 + React desktop app
apps/mobile      Flutter recovery app (agents)
apps/customer    Flutter customer app (Android + web)
docs/            plans, decisions, research, architecture
```

## Setup (Ubuntu)
1. System packages: `sudo apt install build-essential pkg-config libssl-dev libwebkit2gtk-4.1-dev libxdo-dev libayatana-appindicator3-dev librsvg2-dev openjdk-21-jdk docker-compose-v2`
2. Rust: install via [rustup](https://rustup.rs), then `cargo install --locked cargo-deny cargo-audit sqlx-cli`
3. Node 24 + pnpm 9 (`npm i -g pnpm@9`)
4. Flutter stable (+ Android SDK for mobile builds)
5. `make setup` (creates `.env` from `.env.example`, installs app dependencies)
6. `make dev-up` (Postgres + S3 storage in Docker)
7. `make server` → open http://127.0.0.1:8080/v1/health
8. `make desktop` to run the desktop app
9. `make check` before pushing (same checks as CI)
