# Feature status

What the owner asked for, where it is built and which automated test proves it. "CI" means the test runs on every pull request (Rust with a real PostgreSQL, Flutter, desktop type check and build).

Status: **Done** = built and covered by tests; **Partial** = works, with the limit noted; **Not built** = listed in `CONTEXT.md` as future work.

## Shop core (desktop)
| Feature | Status | Where | Proof (test) |
|---|---|---|---|
| Billing / POS with barcode and name lookup, pack units (dozen, box) | Done | `BillForm.tsx`, `crates/client` | `client/tests/e2e.rs` catalog test; `server/tests/catalog_stock.rs` |
| Cash, card/bank and split payments; walk-in name and phone | Done | `posting.rs`, `sync.rs` | `catalog_stock.rs` |
| Customers, customer numbers, credit flag, credit limit | Done | `Customers.tsx` | `catalog_stock.rs` (limits) |
| Credit ledger (udhaar), statements, remaining balances | Done | `retailos-core` ledger, `store.rs` | `ledger_db.rs`, `client/tests/e2e.rs` |
| Cash book, expenses, day-end close with cash count | Done | `Operations.tsx` | `shop_ops.rs` |
| Installment plans: daily / weekly / 15-day / monthly | Done (server) | `schedule.rs` | `installments_db.rs`, core schedule tests. Desktop screen removed at the owner's request; credit sales go through New sale |
| Discounts in percent per item or on the whole bill | Done | `BillForm.tsx`, `billMath.ts` | `billMath.test.ts` |
| Sales list with amount still owed and Add payment | Done | `Sales.tsx`, client `sales()` | client store tests (oldest-first allocation) |
| Add recovery (quick payment entry) | Done | `AddRecovery.tsx` | payment rules: `sync_api.rs` |
| Returns, write-offs, approvals (discount limit, manager override) | Done | `sync.rs` | `shop_ops.rs`, `sync_api.rs` |
| Products, suppliers, purchases, supplier payments | Done | `Products.tsx`, `Purchases.tsx` | `catalog_stock.rs` |
| **Stock coming in and going out, full register** | Done | `Stock.tsx`, `GET /v1/stock/movements` | `growth.rs::stock_in_and_out_keep_a_full_register` |
| Stock in / out by place (Sargodha Dukan, Godam 1, Godam 2) | Partial | `Stock.tsx`, Settings | `growth.rs` (place recorded and filtered); stock balance per place not built yet |
| Reorder level and low-stock alert | Done | product form, `low_stock` message | same test |
| Thermal receipts (ESC/POS), reprint marked DUPLICATE | Partial | `receipt.rs` | core receipt tests. Urdu prints as `?` until bitmap printing |
| Reports: day report, owner dashboard, promises | Done | `Reports.tsx` | `shop_ops.rs` |
| **Dashboards: selling / not-selling products, top customers, debtors, inactive customers** | Done | `Insights.tsx`, `GET /v1/reports/insights` | `growth.rs::insights_campaigns_and_tasks` |
| Staff, roles, devices, lost-device revoke | Done | `Staff.tsx` | `saas.rs`, `auth_api.rs` |
| Attendance with fingerprint device | Not built | — | needs the device model |
| Candela import | Partial | `candela.rs` | `candela_import.rs`. Price levels and sales history wait for `00_all_columns.csv` |

## Recovery
| Feature | Status | Where | Proof |
|---|---|---|---|
| Agent app: route, balances, collect payment, promise to pay, offline | Done | `apps/mobile` | `apps/mobile/test/sync_test.dart` |
| GPS visit proof | Done | `location.dart` | `sync_test.dart` |
| **Daily / weekly / 15-day / monthly recovery schedule per credit customer** | Done | customer form, `PUT /v1/customers/{id}/recovery` | `growth.rs::recovery_schedule_reminders_and_summary`, core `recovery.rs` tests |
| **Today's collection list** (schedules + installments + promises) | Done | `Recovery.tsx`, mobile Today screen | same test, `sync_test.dart` |
| **Daily, weekly, monthly recovery report per agent** | Done | `Recovery.tsx`, `GET /v1/recovery/summary` | same test |
| Cash handover from agent to shop | Done | `Operations.tsx` | `shop_ops.rs` |
| Bluetooth receipt printing on the phone | Not built | — | needs the printer model |
| Photo proof of visit | Not built | — | needs object storage set up (hosting) |

## WhatsApp
| Feature | Status | Where | Proof |
|---|---|---|---|
| Official Cloud API only, queued with the event, retries, delivery receipts | Done | `notify.rs`, worker | `notifications.rs` |
| **Payment collected → customer receipt + shop numbers told who collected and how** | Done | `payment_messages` | `notifications.rs::payments_send_a_receipt_to_the_customer_and_the_owner` |
| **Order placed → shop numbers get order, customer name and who placed it** | Done | `place_order` | `notifications.rs::agent_order_reaches_the_shop_on_whatsapp` |
| Recipients configurable per event (any number of numbers) | Done | `Messages.tsx` | `notifications.rs` |
| WhatsApp **group** as destination | Not possible | — | the official API sends to numbers; add each person's number instead (`docs/WHATSAPP.md`) |
| Order ready, day closed, low stock messages | Done | | `notifications.rs`, `growth.rs` |
| **Payment reminders** (due day, then every 3rd day) | Done | worker, `Marketing.tsx` | `growth.rs` (idempotent per customer/day) |
| **Marketing campaigns** (new products, offers) to opted-in customers | Done | `Marketing.tsx`, `POST /v1/campaigns` | `growth.rs::insights_campaigns_and_tasks` |
| STOP / START consent replies | Done | webhook | unit test `consent_keywords` |
| Follow-up tasks for staff | Done | `Marketing.tsx` | `growth.rs` |

## Customer app
| Feature | Status | Proof |
|---|---|---|
| WhatsApp-code sign-in, statement, installment schedule, payment history | Done | `customer_api.rs`, `apps/customer/test` |
| Bills with items and what is still owed on each; payments with cash / bank and who received them | Done | `connected.rs::customers_see_bills…`, `apps/customer/test/tabs_test.dart` |
| Order from the shop's product list (wholesale prices for trade customers), or write items not listed | Done | same |
| Order progress Received → Confirmed → On the way → Delivered with driver note | Done | `connected.rs::dispatch_note_reaches_the_customer`, `tabs_test.dart` |

## Orders and automation (retail + wholesale hardware)
| Feature | Status | Proof |
|---|---|---|
| Order steps: new → confirmed → on the way (vehicle, driver) → delivered, or ready for pickup, or cancelled with reason | Done (desktop Orders) | `connected.rs`, `apps/desktop/src/orders.test.ts` |
| WhatsApp to the customer at every step, and "order received" when any order is placed | Done | `connected.rs`, `notifications.rs` |
| Reminder to the shop when an order is not confirmed after N hours (Settings) | Done (worker) | `connected.rs::unconfirmed_orders_remind_the_shop_once` |
| Payment receipts and payment-due reminders | Done (earlier) | `notifications.rs`, `growth.rs` |
| Wholesale (trade) customers see wholesale prices | Done (customer app, website orders use retail) | `connected.rs` |

## Moving from Candela
| Feature | Status | Proof |
|---|---|---|
| Customers, suppliers, products, categories, areas, barcodes, prices, stock, opening balances from the native export | Done (dry run first) | `candela_import.rs`, `candela_native.rs` |
| Old bills (2000 → today) viewable, never re-posted | Done | `candela_native.rs`, `money.test.ts`, `tabs_test.dart` |

## Shop website (MIsmail2524/NPI)
| Feature | Status | Proof |
|---|---|---|
| Website keys (owner creates / stops them in Settings → Website) | Done | `connected.rs::website_keys_cannot_be_abused` |
| Website orders arrive in Orders (channel "website"), once, with retries; new phone numbers become customers | Done | `connected.rs`, NPI `test/retailos.test.js` |
| Order steps and stock (optionally prices) flow back to the website by SKU = product code | Done | NPI `test/retailos.test.js` |
| "Shop account & bills" page after WhatsApp code | Done | same |

## Platform
| Feature | Status | Proof |
|---|---|---|
| Multi-tenant with row-level security (shop A never sees shop B) | Done | `sync_api.rs`, `prod_roles.rs` |
| Plans, limits, suspension, admin API | Done | `saas.rs` |
| Offline-first desktop and phone, idempotent sync | Done | `client/tests/e2e.rs`, `sync_test.dart` |
| Production deployment (Docker, TLS, backups) | Done, not deployed | `deploy/`, `docs/RUNBOOK.md` |
| Encrypted local database (SQLCipher), OS keyring | Not built | |
| Signed auto-update | Not built | needs signing keys |
| SMS fallback, push notifications, FBR | Not built | needs accounts |
