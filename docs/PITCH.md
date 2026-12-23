# RetailOS — one page for shop owners

**For:** hardware, sanitary, electrical, paint, building-material, crockery, electronics and similar shops that sell over the counter, on udhaar (credit) and on qist (installments), retail and wholesale.

## The problem it solves
- Udhaar written in registers; nobody knows exactly who owes what.
- Recovery agents collect cash with no proof, and money goes missing between the field and the shop.
- Stock in the shop and godowns does not match the books.
- Customers call to ask "how much do I owe?" and "where is my order?"
- Power cuts and weak internet stop the counter.

## What the shop gets
| Part | Who uses it | What it does |
|---|---|---|
| **Counter app** (Windows) | Owner, manager, cashier | Fast billing with barcode and F-keys, cash / bank / udhaar / installments, discounts in Rs or %, receipts, sales list with what is still owed per bill, stock in / out by place (shop, godowns), purchases and suppliers, day closing, reports, WhatsApp settings. Works without internet and syncs later. |
| **Recovery app** (Android) | Field agents | Today's list of who to visit, collect cash or bank payment, promise-to-pay, take orders, works offline; every rupee is tied to the agent who took it. |
| **Customer app** (Android + web) | The shop's customers | Balance, every bill with its items and what is still owed, payments, installment schedule, order from the shop's list (wholesale prices for trade customers), order progress. Sign-in with a WhatsApp code. |
| **Online shop** | Anyone | The shop's own website with its name, logo and colour; orders go straight to the counter app; customers see their shop account after a WhatsApp code; stock follows the shop. |
| **WhatsApp automation** | Automatic | Order received / confirmed / on the way / delivered, payment receipts, payment reminders on due dates, alerts to the owner (new order, unconfirmed order, low stock, day closed, who collected what), offers to customers who agreed. Official WhatsApp Business API only. |

## Why owners can trust it
- **Money is never lost or doubled:** every rupee is recorded once (double-entry ledger, append-only, no deleting), retries never record twice, and balances can always be rebuilt and checked.
- **Each shop's data is sealed off** from every other shop by the database itself, and tested.
- **Staff see only their job:** cashier, manager, agent and owner each have their own screens and limits; discounts above a limit need a manager; a lost phone is blocked from the owner's screen.
- **Moving from Candela:** customers, products, prices, stock, balances and old bills are brought over, checked to the paisa before anything is saved.
- **Easy for everyone:** plain words, big buttons, keyboard shortcuts at the counter, light and dark modes, large text option, Undo after mistakes, nothing lost in a power cut.

## Plans
Starter, Standard and Pro differ by the number of devices and staff accounts (set per shop). Hosting, backups and updates are included; WhatsApp message fees are charged by Meta at cost.

## Getting started
1. We create the shop and the owner's login.
2. Import from Candela (or start fresh) and check the totals together.
3. Install the counter app, give agents the recovery app, share the customer app link.
4. Optional: connect the shop's website in two minutes (Settings → Website).
