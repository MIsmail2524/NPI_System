# Research 07 — Security review and attack tests

Date: 2026-12-21. Scope: API server, desktop app (Tauri), recovery and customer apps (Android), deployment. Attacks were run only against a local test copy, never a live system. Every attack below has an automated test that must keep failing for the attacker (`crates/server/tests/attacks.rs` and the existing auth, tenant and role tests).

## Attacks tried and results
| # | Attack | Result before | Now | Proof |
|---|---|---|---|---|
| 1 | Password guessing on one account | Blocked after 5 tries (lockout) | same | `auth_api.rs::five_failures_lock_the_account` |
| 2 | **Password spraying** (one password, many accounts, one address) and deliberate lock-outs of staff | **Not limited per address** | 30 tries/min per address on sign-in, refresh, customer code and code sign-in; 429 "too many tries" | `attacks.rs::password_spraying…` |
| 3 | Faking the client address (`X-Forwarded-For`) to dodge the limit | — | Only the proxy's own (last) entry counts, and only when `RETAILOS_TRUST_PROXY=1` (API reachable only through Caddy) | same test |
| 4 | Finding valid accounts from error messages | Same error for every failure | same | `auth_api.rs::all_credential_failures_look_the_same` |
| 5 | Stolen refresh token reused | Whole login revoked | same | `auth_api.rs::reused_refresh_token…` |
| 6 | Lost / stolen device | Owner blocks it; sessions end | same | `auth_api.rs`, `saas.rs` |
| 7 | Shop A reads or writes shop B (ledger, plans, devices) | Blocked by row-level security | same | `sync_api.rs`, `installments_db.rs`, `prod_roles.rs` |
| 8 | **Reusing another shop's record ids** to overwrite their customers or products | Database refuses; item rejected | confirmed | `attacks.rs::reusing_another_shops_ids…` |
| 9 | Another shop's records through newer endpoints (recovery plan, tasks, stock register) | Not found / empty | confirmed | `attacks.rs::another_shops_records…` |
| 10 | Cashier or agent calling manager/owner actions; customer token on staff APIs | 403 | same | `saas.rs`, `shop_ops.rs`, `customer_api.rs` |
| 11 | **Absurd amounts** (Rs 92 quadrillion, negative, zero, overflowing quantities) | Negative/zero/overflow refused; **no upper limit on a valid-looking huge amount** | Ceiling Rs 1,000,000,000 per payment or bill (core rule, server and apps) | `attacks.rs::absurd_amounts…`, core test |
| 12 | SQL injection in text and filters | All queries parameterised | confirmed; text stored as plain text | `attacks.rs::injection_text…` |
| 13 | Malformed JSON, unknown actions, 3 MB body | 4xx; 413 above 2 MB | confirmed | `attacks.rs::malformed_and_oversized…` |
| 14 | Forged WhatsApp webhook | HMAC signature required | same | `notifications` webhook tests |
| 15 | Admin API token guessing | Constant-time compare; disabled without a 32+ char token | same | `saas.rs` |
| 16 | Replay of a payment or bill | Idempotency key: recorded once | same | `sync_api.rs`, `installments_db.rs` |
| 17 | Script injection (XSS) in names shown on screens | React escapes text; no raw HTML anywhere; strict CSP in the desktop window | same | code review |
| 18 | **Desktop app used to reach other endpoints** (`../`, `%2e%2e`, `\`, full URLs) | `..` blocked | Also encoded paths, backslashes and full URLs blocked | code review |
| 19 | **Copying an agent phone's data by USB / cloud backup** | Android backup allowed by default | Backup and device transfer disabled in both apps | manifest |
| 20 | Plain-HTTP traffic from phones | Release builds HTTPS-only (Android default) | same; plain HTTP only in debug builds | manifest |
| 21 | Secrets in the public repository | gitleaks on every push; `.env`, keys and dumps ignored | same | CI "Secret scan" |
| 22 | Vulnerable dependencies | cargo-deny, cargo-audit, pnpm audit on every push | same | CI |

## Round 2 (full recheck)
| Check | Result | Proof |
|---|---|---|
| Every API handler has a permission check (scripted audit of all handlers) | Pass: the few without a role check are sign-in, health, the WhatsApp webhook (signature), customer endpoints (customer sign-in) or check per record inside sync | code audit |
| Cashier / agent / manager on 12 manager-or-owner actions (insights, dashboard, campaigns, reminders, recovery plans, shop settings, stock register, tasks, staff, devices, WhatsApp recipients) | All refused (403); owner allowed | `attacks_roles.rs::each_role_only_reaches_its_own_screens` |
| Agent reading or paying another agent's customer, or forcing `agent_id` in the URL | Refused / ignored | `attacks_roles.rs::agents_only_see_their_own_customers` |
| Abusive inputs: impossible date ranges, 100,000-day reports, bad dates and ids, template injection, 11 parameters, 501-character parameters, 999,999-day audiences, 301-character tasks, bad settings (hour 25, 200 % discount, 21 places, long names) | All refused with 400 | `attacks_roles.rs::abusive_inputs_are_refused` |
| Forged tokens: empty, garbage, one character changed, wrong scheme, missing "Bearer", doubled | All 401 | `attacks_roles.rs::forged_tokens_are_refused` |
| Logs never contain passwords, codes or tokens; internal errors never reach the caller | Pass | code audit |
| Desktop menu and function keys only open screens the role may use; unknown roles see Home only | Pass | `apps/desktop/src/nav.test.ts` |
| All 17 desktop screens at Extra large text, dark: no clipping, no sideways scroll, no buttons under 32 px, every box labelled | Pass | scripted check in the browser preview |
| Text contrast on all screens, light and dark (WCAG AA 4.5:1) | 3 failures found and fixed (green "Synced"/"Clear" 4.25, dark-mode "Advance" badge 3.37, some initials circles 2.99); now 4.7–9.7 | scripted check |

## Round 3 (connected customers and the website, 2026-12-23)
| Attack | Result | Proof |
|---|---|---|
| Website key used on staff, customer, sync and key-management endpoints | 401 everywhere | `connected.rs::website_keys_cannot_be_abused` |
| Staff or customer tokens, `rtl_`, guessed keys on website endpoints | 401 | same |
| Cashier creating or listing keys; shop B revoking shop A's key | 403 / 404 | same |
| Shop B's key reading shop A's products or website orders, or ordering shop A's product codes | Empty / refused | same |
| Website order with SQL in the reference, 41-character reference, bad phone, no lines, 0 / negative / 9 billion quantity, unknown code, 101 lines, 201-character name | 400, nothing written | same |
| Resending the same website order (network retry) | One order; the same number returned | `connected.rs::website_orders_arrive_once…` |
| Website order with an existing customer's phone and another name | Order goes to that customer; their details are never changed | `website_keys_cannot_be_abused` |
| Revoked key | 401 at once | same |
| A customer reading another customer's bills or payments; staff token on customer endpoints | Empty / 401 | `connected.rs::customers_only_see_their_own_records` |
| `%`, `_`, quotes and 101-character searches on the customer product list | Plain text, 400 when too long | same |
| Cost price or exact stock in customer views | Not included | `customers_see_bills_with_items…` |
| Impossible order steps (delivered → dispatched), unknown steps, 301-character notes | 409 / 400 | `dispatch_note_reaches_the_customer` |
| Website: customer RetailOS session in the browser or stored in clear | Never sent; AES-256-GCM at rest | NPI `test/retailos.test.js` |
| Website: account data without proving the phone | Needs the WhatsApp code; wrong codes refused and rate-limited | same |
| Website: RetailOS over plain HTTP to another machine | Connection disabled | same |
| Website: vulnerable dependencies (body-parser, multer, qs, ip-address) | Updated; `npm audit` 0, checked in CI | NPI CI |

Known limit: every website visitor's code request reaches RetailOS from the website server's address, so RetailOS's per-address limit (30 per minute) is shared by all website customers. The website adds its own per-visitor limits (5 code requests and 10 wrong codes per 15 minutes).

## Known remaining risks (owner decisions)
- **Local databases are not encrypted** (desktop SQLite, phone SQLite). Mitigation now: Windows user accounts and BitLocker on shop computers; phone screen lock; backups disabled. Full fix: SQLCipher with a key in the OS keystore (planned, `CONTEXT.md`).
- **Desktop auto-update signing** needs the updater key (`docs/RUNBOOK.md` section 6); until then install updates by hand from the GitHub release.
- **DDoS**: put Cloudflare (free) in front of the server (`docs/DEPLOY.md`).
- **Demo shop**: `scripts/run.sh demo` only creates the demo shop on a local development server; never run demo commands on the live server.
