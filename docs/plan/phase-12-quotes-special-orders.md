# Phase 12 — Quotations and special orders

Asked by the owner on 2026-12-28 after the competitor review (`docs/research/09-competitor-review.md`, BisTrack).

## Scope
- **Quotations** (estimates) for contractors and builders: lines with item, quantity, unit, price per unit and discount; the server works out every line and the total in integer paisa; valid 1–90 days; steps open → accepted / declined → billed (with the bill number). Send on WhatsApp (`quotation_sent`). On the desktop, "Bill it" loads the quotation into New sale; the bill is saved through the normal offline sale, so cashier discount limits and the ledger rules apply unchanged.
- **Special orders**: item not in stock ordered for one customer; steps requested → ordered (supplier, expected date) → arrived → collected, or cancelled. WhatsApp to the customer when ordered and when it arrives. Goods come in through Purchases; any advance is taken with Receive payment on the customer's screen.

## Not in scope
- No ledger or stock effect from either. Quotations are not editable (a changed quote is a new one, "Copy as new").
- Online only (like orders and campaigns); the counter keeps selling offline.

## Acceptance criteria
- Totals computed on the server; bad discount, empty quote, validity outside 1–90 days refused.
- Create is idempotent on the client UUID; another shop's id gives 409 and changes nothing.
- Step rules enforced (409 on a wrong step); agents get 403.
- Shop B cannot list, step or send shop A's quotations or special orders (RLS).
- No journal entries are written by either.
- Tests: `crates/server/tests/quotes.rs`, unit tests in `routes/quotes.rs`, desktop vitest for helpers.
