# Phase 3 — Desktop MVP

Status: **In progress** (approved by owner with phases 0–3) · Branch: `feature/desktop-mvp`

## Goal
The shop can run day-to-day credit and installment work from the desktop app, keep working offline, and see the same numbers as the server.

## Architecture
- **Tauri (Rust) side owns data**: local SQLite database (encrypted with SQLCipher in a later hardening step, Phase 7), outbox of pending mutations, sync loop (push → pull) against `/v1/sync/*`, tokens kept in the OS keyring (Phase 7; memory-only in this phase).
- **Balances shown offline are computed with `retailos-core`**, the same rules as the server, from the local copy of pulled + pending changes. Server data wins after sync.
- **React UI** talks only to Tauri commands. It never calls the network directly. Strict CSP (`connect-src` limited to IPC).

## Slices
1. Tauri core: local store (customers, entries, plans, outbox, sync cursor), sync engine, login/logout commands. Unit tests with a fake server.
2. Screens: login, customer list + search + add/edit, customer statement (running balance), receive payment, installment sale (preview schedule before saving), sync status indicator (online / pending N / last synced).
3. Keyboard-first: every screen usable without a mouse; visible focus; Urdu/English labels prepared (i18n table).
4. Printing (thermal ESC/POS + A4), cash book, day-end closing, returns and approvals, Candela import: **next slices of this phase**, after 1–3 are verified.

## Acceptance criteria (slices 1–3)
- [ ] Payments and customers recorded offline appear on the server after reconnecting, exactly once.
- [ ] Customer statement on desktop equals the server ledger for the same customer.
- [ ] Customer search < 100 ms over 100k local customers (benchmark test).
- [ ] UI typecheck/build clean; Rust tests green in CI.
