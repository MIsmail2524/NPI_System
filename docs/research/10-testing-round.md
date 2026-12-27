# 10 — Whole-system testing round (heuristic, accessibility, attack)

Date: 2026-12-28. Scope: website (NPI), server, desktop, recovery app, customer app.

## Methods
- **Heuristic evaluation** (Nielsen's 10) of every desktop screen and the phone apps' error paths.
- **Automated accessibility**: axe-core 4.10 (WCAG 2.0/2.1 A + AA) on all 19 desktop screens, dark and light themes, English and Urdu; colour transitions switched off so colours are measured settled.
- **Task walk-throughs** in the browser preview: sale (scan → F10), hold and resume a bill, bill a quotation, special order steps, Urdu names (add, search), language switching.
- **Attacks on the website** (`NPI/test/attacks.test.js`, now in `npm test`): SQL injection, other customers' orders, owner takeover by mass assignment, prototype pollution, path traversal, quantity / price tampering, oversized and malformed bodies, login enumeration, cookie flags, stored HTML.
- **Server attacks** already in CI (`tests/attacks*.rs`, `connected.rs`, `quotes.rs`, `urdu_names.rs`): forged tokens, roles, tenant isolation, replay, website keys; reviewed sign-in code limits.
- **Phone apps**: Android manifest (backups, cleartext), token storage, release build settings.
- **Dependencies**: `npm audit` (website 0), `cargo deny` + `cargo audit` in CI, `pnpm audit` in CI.

## Found and fixed
| # | Where | Problem | Fix |
|---|---|---|---|
| 1 | Desktop, all screens | Errors showed raw codes ("server error 409: conflict") because the client dropped the server's message; 18 screens printed raw error text | Client keeps the server's words; every screen uses plain-word errors; tests |
| 2 | Desktop | An expired session said "Wrong shop code, phone or password" | Says "You have been signed out… nothing you saved is lost" |
| 3 | Recovery and customer apps | Same raw "Server error 409 (conflict)" | Server's words or plain words per status; tests |
| 4 | Server | Customer sign-in codes had no daily cap (about 1,400 guesses a day possible over time) | At most 10 codes a day (50 guesses); test |
| 5 | Release workflow | Server address pasted into shell lines and not checked; a missing variable could ship an app with no or an HTTP address | Passed through the environment; release fails unless it is `https://` |
| 6 | Desktop | Key hints in the side menu below 4.5:1 contrast | Full colour; active item brighter |
| 7 | Desktop | Staff screen style broke the customer initials circles (dark on dark) | Own class name |
| 8 | Desktop | Green "sent / active / clear" pills below 4.5:1 in light theme | Text mixed toward the page colour |
| 9 | Desktop | Customer list used listbox roles wrongly (screen readers) | Plain list with `aria-current` |
| 10 | Desktop | Scrollable receipt preview not reachable by keyboard | Focusable |
| 11 | Dependencies | `field-offset` 0.3.7 was yanked | 0.3.8 |

## Checked and sound
- Website: CSP without inline scripts, HSTS in production, CSRF token + same-origin, scrypt passwords, lockout, session rotation, HttpOnly SameSite cookies, escaping by construction in templates, safe `next` redirect, uploads served inert, orders scoped to their owner, server-side prices.
- Desktop: Tauri `core:default` only, strict CSP, network only through allow-listed API paths, no direct webview network.
- Phone apps: tokens in the secure keystore, backups off, cleartext blocked in release.
- Server: internal errors say only "internal error"; tenant RLS on every table, including quotations, special orders and Urdu names.

## Result after fixes
- axe: 0 violations on all 19 screens × 2 themes, and in Urdu.
- Website attacks: 10 / 10 blocked. Server, desktop and phone test suites green in CI.

## Not done (needs the owner)
- Hands-on penetration test of the live servers once the domains exist (TLS settings, Caddy, rate limits behind the real proxy).
- Testing with real shop staff on their own computers and phones.
