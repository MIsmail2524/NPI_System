# Research 00 — Product scope and technology stack

Date: 2026-12-19 · Status: draft for owner review

Items marked **[verify]** must be re-checked against official docs at the start of the phase that uses them, because pricing and APIs change often.

## 1. What Candela-class software does (baseline)
Retail POS/ERP used widely in Pakistan: billing, inventory, purchases, suppliers, customer credit, multi-branch, reports, barcode, thermal printing. Typical weak points we can beat:
- Desktop-only or LAN-bound; remote access is bolted on.
- No real field-recovery workflow (agents still use registers/diaries).
- No real-time owner view on the phone.
- Dated UI, weak Urdu support, manual backups.

**Our differentiators:** offline-first desktop + recovery app with live sync, WhatsApp receipts and orders, an installment/recovery engine with schedules and promise-to-pay tracking, an owner dashboard on the phone, and automatic encrypted cloud backup.

## 2. Backend language: Rust vs Go

| Criterion | Rust (Axum + SQLx) | Go (chi/echo + pgx/sqlc) |
|---|---|---|
| Correctness for money | Strong types, `enum`s with exhaustive `match`, no nulls; SQLx checks queries at compile time | Good; sqlc gives typed queries, but nil/zero-value pitfalls |
| Code reuse with desktop | **Tauri backend is Rust**, so a shared `core` crate (money, ledger rules, sync, validation) runs on both server and desktop | None; logic is duplicated in Go and the desktop side |
| Code reuse with mobile | Possible via `flutter_rust_bridge` (optional, later) | None |
| Performance / memory | Excellent; tiny containers | Excellent |
| Dev speed / compile time | Slower compiles, steeper learning curve | Faster to write and compile |
| Hiring / maintainers | Smaller pool in Pakistan | Larger pool |

**Recommendation: Rust.** The deciding factor is one audited implementation of money and ledger rules shared by the server and the desktop app. Duplicating financial logic across languages is the most likely source of balance mismatches. See ADR-0001.

## 3. Sync approach
Options:
1. **Custom outbox + delta sync** (in `AGENTS.md`). Ledger entries are immutable inserts, so they never conflict. Only mutable master data (customer profile, product price) needs a rule. We use field-level last-writer-wins plus an audit trail, and money-affecting fields such as credit limit and price need server authority or approval.
2. **PowerSync** (Postgres → SQLite, Flutter + JS SDKs, self-hostable). Saves months of work. The licence (FSL for the self-hosted edition) needs checking before we sell SaaS. **[verify]**
3. **ElectricSQL**: rewritten in 2024–25 as read-path sync only, so writes still need our own API. **[verify]**

**Recommendation:** custom sync. The append-only ledger already does most of the work, it adds no third-party licence risk to a product we will sell, and we control idempotency end to end. Re-evaluate PowerSync only if Phase 2 slips badly.

Real-time: server pushes change notifications over WebSocket (`/v1/stream`). Clients then pull deltas by a per-tenant monotonic `change_seq` cursor. Postgres `LISTEN/NOTIFY` fans out at first; Redis pub/sub replaces it when we run more than one API instance.

## 4. WhatsApp
- Use only the official WhatsApp Business **Cloud API** (Meta-hosted). Each tenant needs a verified Meta Business account + phone number. We can onboard shops through Embedded Signup as a Tech Provider later. **[verify]**
- Business-initiated messages (order confirmation, payment receipt, due reminder) need **pre-approved templates**. Meta bills per template message by category (utility / marketing / authentication) and by country. Utility messages sent inside an open 24-hour customer-service window are free. **[verify current PKR rates]**
- Fallback when WhatsApp fails: SMS via a local gateway (owner's choice) or in-app push.
- Order notification flow: order is committed → outbox event → worker sends a template to the shop's WhatsApp (and to the customer). Delivery status comes back by webhook and is stored.

## 5. Hosting (start small, scale later)
- **Phase 1–6 (own shop + first few tenants):** one VPS (Hetzner/DigitalOcean, ~USD 10–25/mo) running Docker Compose with API, Postgres, Caddy for TLS, and a worker. Nightly encrypted `pg_dump` + WAL archiving (pgBackRest) to object storage. Latency from Pakistan to EU is ~120–160 ms. That is acceptable because the clients are offline-first and the UI never waits on the network.
- **Object storage:** Cloudflare R2 (S3-compatible, no egress fees) or Backblaze B2.
- **Later (more than ~50 tenants):** managed Postgres with point-in-time recovery, two API instances behind a load balancer, Redis, and a Gulf or Mumbai region if latency matters. **[verify regions/costs]**
- **Domain + Cloudflare** in front for DDoS protection and caching of static assets.

## 6. Pakistan-specific requirements
- **FBR POS integration:** Tier-1 retailers must send each sale to FBR in real time and print the FBR invoice number + QR code. Not needed for a small shop at first, but required if we sell to bigger shops. Make it an optional per-tenant module. **[verify current rules]**
- **Installments (qist):** common in electronics/furniture/bike trade. They need guarantors, CNIC copies, an advance payment, schedules, and default tracking. Late fees must be optional and configurable because many shops avoid them for religious reasons.
- **Urdu printing:** most thermal printers have no Urdu font, so we shape the text (HarfBuzz) and send it as a raster bitmap.
- **Low-end Android:** recovery app must run on 2–3 GB RAM phones with Android 8+, small APK, battery-friendly GPS.
- **Power cuts:** desktop must survive sudden shutdown. SQLite WAL mode, every write in a transaction, outbox persisted before acknowledging.

## 7. Data import from the current system
The owner has existing data (current system: Candela). Need to know the export format (Excel/CSV export, or direct SQL Server `.bak`). Plan: a one-time import tool that maps customers, opening balances, products and open installments, produces a dry-run reconciliation report (totals must match to the paisa), then commits. **[needs owner input]**

## 8. Open questions for the owner
Listed in `CONTEXT.md` → "Open questions".
