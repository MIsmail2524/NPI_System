# Plan — usability redesign

Research: `docs/research/05-usability.md`.

## Slice 1 — desktop shell (this change)
- Side menu with six groups (Sell, Customers, Stock, Money, Reports, Shop settings) plus Home, filtered by role.
- Home screen: big buttons for the daily jobs with their keys; today's figures for owners and managers.
- Function keys (F1 help, F2–F9 tasks) and an on-screen list of keys (F1).
- One status area: online/offline, waiting to sync, last sync; user and log out in one menu.
- Login remembers the shop code and phone on this computer; the cursor starts in the password box.
- Browser preview with made-up data (development only) so screens can be reviewed and screenshotted without the desktop build.

Acceptance: every daily task reachable in one key or click; cashier sees only cashier tasks; keyboard-only navigation works; typecheck, tests and build pass.

## Slice 2 — screens
- New sale: scanner-first layout, big total, Enter to pay, F10 to save and print, clear cash/bank/udhaar split.
- One message style (toast) for every save and error; confirmations only for irreversible actions.
- Customers: search first, statement and "Receive payment" on the same screen.
- Consistent page header with one primary action on every screen.

## Slice 3 — recovery app
- Today list as the first screen, large tap targets, one-tap call/WhatsApp, collect in two taps, works with one hand.

## Slice 4 — Urdu
- Urdu labels (RTL) switchable per user.
