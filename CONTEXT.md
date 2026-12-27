# CONTEXT — handoff file

> Keep this file current. Anyone (human or LLM) picking up the project should be able to continue from here alone.
> Read order: `AGENTS.md` → this file → `docs/plan/ROADMAP.md` → latest `docs/plan/phase-*.md`.

## Current state (2026-12-28)
- **Merged to `main`:** #1 Phase 0, #2 Phase 1, #10 Phase 2, #11 Phase 3, #13 Phase 3 part 2, #12 Phase 4, #14 Phase 5, #15 Phase 6, #16 Phase 7, #17 Phase 8, #18 real-data adjustments, #19 growth features, #30 connected customers + website, #31 Candela native import, #32 pitch pack, #33 find anything, #34 recovery app Today, #35–#36 tool animations and opening scene, #37 desktop screens (day-end note count, stock register, message log, campaign preview, purchases pay-now), #38 Products / Staff / Settings interactions, #49 hold bill + cart count + WhatsApp reminder copy, #50 quotations and special orders (migration 18), #51 language setting (English / Urdu / both), #52 Urdu names for customers and products (migration 19, client schema v3), #53 testing round (`docs/research/10-testing-round.md`). Website NPI #8: attack suite.
- **Desktop UI helpers:** `apps/desktop/src/table.tsx` (`useSort`, `CustomerLink`, `openDay`, `toTsv` / `CopyTable` "Copy for Excel", `rangeFor` quick dates), `cash.ts` (note counter), `pricing.ts` (markup on cost, price from markup, integer paisa), `timeAgo` in `table.tsx`, `Palette.tsx` (Ctrl+K), `ToolMotion.tsx` (opening scene, wrench loader). Screens are checked in the browser preview: launch config `desktop-ui` (mock data in `src/preview.ts`; add mocks there when a screen calls a new path).
- **Language:** `apps/desktop/src/i18n.tsx` (`t()`, `<L>`, `<Name>`, Urdu dictionary `UR`); a vitest fails if a menu screen lacks Urdu. Phone apps are still English only.
- **Website:** the NPI storefront and owner dashboard live in the separate repo `MIsmail2524/NPI` (merged #1–#7) and talk to this server with an integration key.
- **Feature checklist with tests:** `docs/FEATURE_STATUS.md` (what is done, partial, not built, and which test proves each).
- **Growth features (#19):** stock in/out register (`stock_move` mutation, `GET /v1/stock/movements`), recovery schedules (`PUT /v1/customers/{id}/recovery`, `GET /v1/recovery/today`, `/v1/recovery/summary`), insights (`/v1/reports/insights`), payment reminders (worker job + `POST /v1/reminders/run`), campaigns (`/v1/campaigns`, opted-in only, STOP/START via webhook), tasks (`/v1/tasks`), WhatsApp templates `payment_collected`, `order_ready`, `day_closed`, `low_stock`, `payment_reminder` (`docs/WHATSAPP.md`). Desktop screens: Stock in/out, Recovery, Insights, Reminders & marketing. Mobile: Today screen. Migration 14.
- **Real data:** the owner's earlier project (`RetailOS-*/`, git-ignored, never commit) documents the verified Candela export (490 tables; 824 customers, 6,269 products, 90k sales, 149 suppliers). Findings and design changes: `docs/research/03-real-data-candela.md`. The importer is `crates/server/src/candela.rs`.
- **Lesson:** Postgres names multi-column CHECK constraints `table_check`, `table_check1`, …; never drop them by guessed name (see migration 13).
- **What exists now:** server (Rust/Axum/Postgres, RLS on every table, append-only money and stock ledgers), shared core rules, offline client crate, Tauri desktop, Flutter recovery and customer apps, WhatsApp worker, deployment (Docker, Caddy, backups), release workflow.
- **Not built yet:**
  - Urdu bitmap receipts (non-ASCII prints as `?`).
  - Attendance with fingerprint device; Bluetooth printing and photo proof in the recovery app.
  - Multi-branch stock.
  - FBR integration.
  - Subscription billing.
  - SMS fallback; push notifications.
  - SQLCipher encryption of the desktop database; OS keyring for tokens (needs a key-storage decision; the only open item from the testing round).
  - Desktop auto-update (needs signing keys).
  - Recovery schedule fields are not stored in the desktop's offline database; the schedule panel is online-only.
- **Dependabot PRs #3–#9:** untouched; review separately.

## BLOCKERS
1. **Faulty RAM.** `cargo check`/`clippy` now usually work locally; full test builds and linking still crash. 13 kernel-logged crashes in the first 47 minutes after the 10:54 reboot; rustc hangs and crashes on every build; even `cargo clean` + rebuild fails 5/5 times. Local development is impossible until the memory is fixed (memtest86+, remove/reseat the SODIMM on the ThinkPad T14 Gen 1). CI is the only trustworthy build.

## Toolchain status
- Installed: Rust 1.100.1 (rustup, `~/.cargo`), pnpm 9, Flutter stable (`~/development/flutter`), Android SDK (`~/Android/Sdk`: platform-tools, platform 36, build-tools 36.1.0, licences accepted), JDK 21 (use `JAVA_HOME=/usr/lib/jvm/java-21-openjdk-amd64`; system default is 25), docker-compose-v2. System apt packages for Tauri installed.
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
| 2026-12-24 | NPI website dashboard made non-technical and white-label (MIsmail2524/NPI#2): Look & brand (name, logo, colour with auto text contrast, product word, optional pages), Connect RetailOS page (tested before save, key sealed with AES-256-GCM using `data/secret.key`), admin search, getting-started checklist. One-page sales overview in `docs/PITCH.md` | docs/PITCH.md |
| 2026-12-23 | Candela native tables mapped from the owner's `00_all_columns.csv` (git-ignored): categories, areas, items, current prices, shop prices, stock, receivables, supplier closings, and old bills into a read-only archive (`legacy_sales`, migration 17; `/v1/history/sales`, `/v1/customers/{id}/history`, `/v1/customer/history`). Import ids are per shop now | docs/research/03-real-data-candela.md |
| 2026-12-23 | Phase 11 connected customers: customer bills/payments/products API; website integration keys (`integration_keys`, SHA-256 hash, shown once, owner only, max 5 live) acting as role `Website` (may only add new customers and place orders through `apply_batch`); website orders idempotent on the website's code (`integration_orders`); order steps open → confirmed → dispatched → delivered / fulfilled / cancelled with WhatsApp to the customer; `order_pending` reminder (worker, `order_reminder_hours`); `customers.price_tier`; migration 16. Bill "still owed" logic moved to `retailos_core::allocation` | docs/plan/phase-11-connected-customers.md |
| 2026-12-23 | NPI website (`MIsmail2524/NPI`, local `/home/ismail-sheikh/Desktop/NPI/repo`) connects via `server/retailos.js`: order push with retries, status and stock sync by SKU, customer account link with encrypted server-side token. Env in `.env.example` | NPI README |
| 2026-12-19 | Rules moved to `AGENTS.md` (neutral for any assistant); `CLAUDE.md` imports it | AGENTS.md |
| 2026-12-19 | Commits only under owner's name, no tool attribution, small incremental pushes | AGENTS.md |
| 2026-12-19 | ADR-0001 (Rust) and ADR-0002 (custom sync) accepted | docs/decisions |
| 2026-12-19 | Business defaults set (Pakistani retail standard) | docs/plan/BUSINESS-RULES.md |
| 2026-12-19 | Quantities: integer base units + pack units (dozen etc.) | BUSINESS-RULES.md |
| 2026-12-19 | Dev S3 = SeaweedFS (MinIO community images discontinued) | docker-compose.yml |
| 2026-12-19 | Shared crate named `retailos-core` (plain `core` clashes with Rust std) | crates/core |
| 2026-12-19 | Dates: `time` crate everywhere (chrono unmaintained, sqlx has no jiff support) | Cargo.toml |
| 2026-12-19 | API always runs tenant work as role `retailos_app` via `SET LOCAL ROLE`, so RLS applies regardless of connection user | crates/server/src/db.rs |
| 2026-12-19 | CI is the source of truth while the dev machine is unstable | CONTEXT.md |
| 2026-12-19 | Opaque server-side tokens instead of JWT (instant revoke for lost phones / fired agents) | docs/research/02-auth-and-sync.md |
| 2026-12-19 | Offline client logic lives in `crates/client` (no Tauri dependency) so CI can test it end-to-end; Tauri is a thin command layer | crates/client |
| 2026-12-19 | Server sends each change's balance effect (`delta`) so the Flutter app needs no money rules | docs/SYNC.md |
| 2026-12-19 | rusqlite pinned to 0.41 so it shares patched libsqlite3-sys 0.39 with sqlx (one `links = sqlite3` allowed) | crates/client/Cargo.toml |
| 2026-12-21 | HCI audit (docs/research/08-hci-audit.md): focus-trapped dialogs, skip link, offline banner, grouped phones, progressive disclosure on New customer, phone Collect payment in thumb zone; contrast WCAG AA verified by script | docs/research/08-hci-audit.md |
| 2026-12-21 | Security rounds 1–2 done (per-address sign-in limit, Rs 1,000,000,000 ceiling, Android backups off, desktop path filter); attack tests in crates/server/tests/attacks*.rs; review in docs/research/07-security-review.md | docs/research/07-security-review.md |
| 2026-12-21 | Go-live checklist in docs/DEPLOY.md; `deploy/setup.sh <domain>` creates prod.env and starts the server; release tag builds installer (server address from repo variable RETAILOS_API_URL), named APKs and customer web zip (served at /app) | docs/DEPLOY.md |
| 2026-12-20 | Usability pass: shared inputs in `apps/desktop/src/fields.tsx`, messages in `toast.tsx`, appearance in `appearance.ts`; preview `?fail=1` makes saves fail to test recovery; tests as three users written up | docs/research/06-usability-tests.md |
| 2026-12-20 | Owner's sales notes: % discounts (item or bill, summed into the bill discount, rounded half away from zero); customer bills default to udhaar; Sales list shows per-bill "still owed" by applying payments to the oldest bills first (display only); stock places recorded per movement (`stock_movements.location`, `tenant_settings.stock_locations`), stock balances are still shop-wide | docs/plan/ux-redesign.md |
| 2026-12-20 | Usability redesign: slice 1 (shell, Home, keys, sale, customers) done; next: other screens, recovery app, Urdu. Preview screens with `.claude/launch.json` (`desktop-ui`) or `VITE_PREVIEW=1 vite build` | docs/plan/ux-redesign.md |
| 2026-12-20 | Product renamed to **RetailOS** everywhere: crates `retailos-*`, env vars `RETAILOS_*`, DB roles `retailos_app`/`retailos_owner`, app ids `com.retailos.*`. Dev databases must be recreated (`docker compose down -v`). GitHub repo still named `NPI_System` | README.md |
| 2026-12-20 | `scripts/run.sh` runs everything locally; `scripts/run.sh demo` creates the demo shop (logins in README) | scripts/ |
| 2026-12-20 | Candela import: skip impossible-dated sales; walk-in buyers stay in history only | BUSINESS-RULES.md |
| 2026-12-20 | Photo storage: Cloudflare R2 recommended (S3-compatible, no egress fees) | docs/research/04-object-storage.md |
| 2026-12-20 | Android SDK installed (platform 36, build-tools 36.1.0); `flutter doctor` clean | this file |
| 2026-12-19 | Login resolves the shop via SECURITY DEFINER functions; tenants/devices/sessions are RLS-enabled but not FORCE'd so those functions can run before a tenant context exists | migration 4 |

## Next step
0. Owner: submit WhatsApp templates `quotation_sent`, `special_order_ordered`, `special_order_arrived` in Meta. Still open from `docs/research/09-competitor-review.md`: cashier shift report, barcode labels, cost method (average or FIFO).
1. Owner: dry-run the Candela import on the real export (`retailos-server import-candela <shop> D:\CandelaExport\csv`), check totals against Candela's receivables / payables reports, then `--commit`.
2. Owner: submit the new WhatsApp templates in Meta (list in `docs/WHATSAPP.md`).
3. Next features: Urdu bitmap receipts, attendance device, Bluetooth printing in the recovery app.
