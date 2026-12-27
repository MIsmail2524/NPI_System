# Changelog

All notable changes are documented here. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]
### Security
- Testing round (`docs/research/10-testing-round.md`): daily cap on customer sign-in codes; release builds refuse a non-HTTPS server address; website attack suite (10/10 blocked).

### Fixed
- Errors show the server's own words or plain words on the desktop and both phone apps (no more "server error 409: conflict"); an expired session no longer says "wrong password".
- Accessibility: 0 axe violations on all desktop screens in both themes and in Urdu (contrast, list roles, keyboard reach).

### Added
- Urdu names for customers and products (migration 19): optional `name_ur`, synced to every device, searched offline next to the English name (Ctrl+K too), shown by the language choice (English, Urdu or both) in lists, the sale screen and the customer header; set on new customers and products, and on existing customers with "Add Urdu name" (changes nothing else). Older apps that do not send it keep the saved name; an empty one clears it. The website and customer app product lists carry it.
- Language on the desktop: English, Urdu (right to left), or both together (English with Urdu under it), chosen on the sign-in card or in Display; menu, home, sign-in, New sale, customers, quotations, special orders and settings translated; Ctrl+K finds screens by Urdu words; a test fails if a menu screen has no Urdu name.
- Quotations and special orders (`docs/plan/phase-12-quotes-special-orders.md`, migration 18): quotations with server-computed totals, validity, steps, WhatsApp `quotation_sent`, print, copy as new, and "Bill it" into New sale at the quoted prices (marked billed with the bill number on save); special orders from asked for → ordered (supplier, expected date) → arrived → collected with WhatsApp `special_order_ordered` / `special_order_arrived`. Neither writes to the ledger or stock.
- From a review of other retail software (`docs/research/09-competitor-review.md`): Hold bill (up to 10 bills on hold per computer, resume swaps with the bill on screen), line and piece count above the cart, and "Remind on WhatsApp" on the customer screen (Urdu or English message with the balance, copied to paste from the shop's phone).
- Products, Staff and Settings: stock chips and sorting, profit and markup per unit with price-from-markup buttons, pack price, copy as new; staff role cards, password strength and easy password maker, device last seen; live receipt preview, ordered shop / godown list, discount slider and an unsaved-changes bar.
- Desktop screens: day end counts notes and coins (Rs 5000 down to Rs 1) with short / extra shown as you type; stock register sorts, searches, totals in and out, quick dates and "Repeat last" movement; WhatsApp message log with status filters, search, plain message names and "Retry all failed"; campaign ideas with a WhatsApp-style preview and live reach count; purchases pay-now shortcuts with the amount still owed; "Copy for Excel" on registers and logs.
- Opening scene in all three apps: a measuring-tape close-up, the camera flies into its centre, then a simple sign-in; wrench loaders and saved / order-sent bursts.
- Find anything (Ctrl+K) on desktop: screens, customers, products, sync; sortable tables, customer links and day jumps across reports, recovery, insights, orders and sales; recovery app Today with filters, sorting, swipe to collect or mark not home, and pull to sync.
- Pitch pack for other hardware shops (`docs/pitch/`).
- Candela import straight from the native export tables (categories, areas, item codes, current and shop prices, stock, customer receivables, supplier closings) and a read-only archive of old bills, viewable on the desktop (Sales list, customer screen) and in the customer app (Bills → Older bills).
- Connected customers and the shop website (`docs/plan/phase-11-connected-customers.md`): customer API for bills (items, still owed), payments and the product list; customer app with Account, Bills, Payments, Orders and Shop tabs; website integration keys (Settings → Website), website orders (`/v1/integration/*`) and status; the NPI website sends its orders, follows order steps and stock, and shows customers their shop account after a WhatsApp code.
- Order automation for a retail and wholesale hardware shop: order steps confirmed → on the way (vehicle and driver) → delivered, ready for pickup, cancelled with reason, each messaged to the customer on WhatsApp; "order received" message for every order; reminder to the shop about orders not confirmed in time; wholesale price tier per customer.

### Fixed
- Imported Candela records now get ids per shop, so two shops importing their exports can never collide.

### Security
- Round 3 attack tests for website keys, website orders and customer views (`crates/server/tests/connected.rs`, `docs/research/07-security-review.md`).

### Fixed
- Migration 13 now drops the old bill payment checks by their definition; Postgres had named them `bills_check2`/`bills_check3`, so dropping `bills_check` by name would have removed the discount check instead.

### Security
- Replaced unmaintained `chrono` with `time` (RUSTSEC-2026-0543); pinned patched `libsqlite3-sys` (RUSTSEC-2026-0459).

### Added
- HCI pass: dialogs keep and return keyboard focus, skip link, screen name in the window title, offline banner, grouped phone numbers, simpler New customer form, scanned line highlight, phone Collect payment at the bottom; WCAG AA contrast fixes; security round 2 tests (roles, agents, abuse, forged tokens).
- Visual refresh (brand colours, dark side menu, icon tiles, same theme on phones), RetailOS app icon, go-live checklist (`docs/DEPLOY.md`), server setup script, customer web app in releases, server address built into the desktop installer.
- Usability pass (docs/research/06-usability-tests.md): Light / Dark / Automatic colours and three text sizes on desktop and phone; per-item discount column always shown with a Rs / % switch inside each box, and the same for the whole-bill discount; quantity − / + buttons; money boxes that accept only valid amounts; errors next to their box; Undo after removing an item; unfinished bill kept through power cuts and crashes; confirmations before clearing a bill, closing the day, blocking a device or disabling staff; dialogs instead of browser pop-ups; crash screen with Try again; phone collect sheet warns about overpayment and its Save button names the amount and method.
- Sales flow from the owner's notes: discounts in percent per item or on the whole bill; customer bills save without a payment (on udhaar) and printing is optional (F10 save, Ctrl+P save and print); Sales list (F9) with what is still owed per bill and Add payment; Add recovery (F7) for quick entry of money customers paid; Installment sale removed from the menu. Stock in / out records the place (shop or godown names set in Settings, e.g. Sargodha Dukan, Godam 1, Godam 2) and the register filters by place; products can be filtered by category on Products, Stock in / out and Purchases. Cash & day end shows one job at a time. Recovery app: Today first with bottom navigation, remembered sign-in, collect sheet with quick amounts and cash or bank.
- Easier desktop app: grouped side menu filtered by role, Home screen with the daily jobs, function keys (F1 list, F2 sale, F3 customers, F4 products, F5 sync, F6 stock, F7 recovery, F8 day end, F9 report, F10 save and print), remembered sign-in, counter-style New sale (scan box with suggestions, change to give back, udhaar shown before saving), clearer customer screen with a receive-payment box; browser preview with made-up data for reviewing screens (`docs/plan/ux-redesign.md`).
- Growth features: stock in/out register (party, reference, running balance) and low-stock WhatsApp alerts; daily / weekly / 15-day / monthly recovery schedules with today's collection list (desktop and recovery app) and recovery summary per person and day; insights dashboard (best and non-selling products, low stock, stock value, top customers and debtors, inactive and new customers, sales by day); WhatsApp messages naming who collected a payment or placed an order, order-ready and day-close messages; automatic payment reminders; marketing campaigns to opted-in customers with STOP/START consent; follow-up tasks.
- Real-data adjustments (from the verified Candela export): product catalog synced to devices with barcode/item-code lookup and pack units; append-only stock ledger; suppliers, purchases and supplier payments; card/bank payments and split bills; walk-in buyer name and phone; customer numbers, second phone, credit flag; credit limits enforced for cashiers; Candela CSV importer (`retailos-server import-candela`).
- Phase 8: plans and limits, shop suspension, staff and device management, platform admin API.
- Phase 7: production compose (Caddy TLS, encrypted backups), release workflow, runbook, non-superuser parity test.
- Phases 5–6: WhatsApp notifications and orders; customer app with WhatsApp-code sign-in; owner dashboard.
- Auth (Phase 2): Argon2id login with lockout, devices with bill prefixes, rotating opaque tokens with reuse detection, roles, audit of logins; sync push/pull/stream.
- Desktop MVP (Phase 3): `retailos-client` offline store (SQLite + outbox + full-text customer search) and sync engine; Tauri commands; login, customers, statements, payments, billing and installment-sale screens; integer-only money parsing.
- Recovery app (Phase 4): Flutter offline store and sync, customer list, statement, payment collection, visit outcomes and promises; server `visit` mutation; server-computed balance effect and customer on every change; agents limited to assigned customers.
- Money core (`retailos-core`): paisa money type with one rounding rule, pack units, double-entry ledger with reversals, posting rules, installment schedules with FIFO allocation and ageing (`docs/MONEY.md`).
- Database: tenant-scoped customers, products, ledger, balance cache, installment plans/dues/payments and audit log; row-level security on every table; append-only and balance checks enforced by PostgreSQL.
- Server: tenant transactions, idempotent ledger writes, installment sale/payment/status.
- Monorepo: Rust workspace (`retailos-core`, `retailos-server`, `retailos-worker`, `retailos-desktop`), Flutter recovery and customer apps.
- API `GET /v1/health` with database check; first migration (tenants + row-level security helpers).
- Local dev stack (Postgres 17, SeaweedFS S3), `.env.example`, Makefile.
- CI: Rust fmt/clippy/tests with Postgres, cargo-deny, cargo-audit, desktop typecheck/build/audit, Windows compile check, Flutter analyze/test, gitleaks; Dependabot.
- Project rules, research notes, proposed ADRs, feature catalogue, roadmap, architecture/security/performance drafts, handoff context file.
