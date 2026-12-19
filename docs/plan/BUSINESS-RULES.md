# Business rules (defaults)

Owner instruction (2026-12-19): use standard Pakistani retail practice as the default; change later if needed.
Every item marked ⚙ is a **per-tenant setting**, so other shops can choose differently.

## Sales types
- Cash, credit (udhaar), partial payment, and installment (qist), all in one billing screen.
- System is product-agnostic (first tenant sells hardware).

## Products, units, quantities
- Every product has a **base unit** (e.g. piece). Quantities are stored as **whole numbers of the base unit** (no fractions).
- Products can have extra **pack units** with a conversion factor: `Dozen = 12`, `Box = 24`, `Carton = N` ⚙ per product.
- Billing can sell in any unit: "2 dozen + 5 pieces" → stored as 29 pieces; the receipt shows what the cashier entered.
- A pack unit may have its own price (dozen price is often lower than 12 × piece price). If no pack price is set, it is factor × base price.
- Stock is always counted in the base unit; reports can show both ("3 dz 4 pc").
- Fractional units (kg, feet) are **not** supported for now. The model keeps a `decimals` field on units, fixed at 0, so they can be added later without a migration.

## Prices
- Two price levels: **Retail** (default) and **Wholesale** ⚙. A customer can be assigned a level.
- Optional per-customer special price for a product.
- Cost price is tracked for profit reports (weighted average cost).

## Credit (udhaar)
- Each customer has a credit limit ⚙ (0 = no limit). Going over it **warns**. Saving the bill anyway needs **manager/owner approval**.
- Payments without a plan are applied to the oldest unpaid bill first (FIFO), and the customer statement shows a running balance.

## Installments (qist)
- Installment price = cash price + markup ⚙ (percent or fixed amount, shown openly on the agreement).
- **Advance (down payment)** at sale ⚙ (default required, minimum % configurable).
- Frequencies: daily, weekly, 15-day, monthly. Fixed amount per installment; the last installment absorbs any rounding.
- Agents can collect **any amount**. Partial payments fill the current due first. Extra money goes to the next dues, so the plan shortens and is never rebuilt behind the scenes.
- **No late fees** by default ⚙ (off; can be enabled per tenant).
- Guarantor and CNIC fields exist but are **optional** ⚙.
- Overdue ageing buckets: 1–7, 8–15, 16–30, 31–60, 60+ days.
- On default: **reschedule** (new plan, old one closed by reversal) or **write-off**. Both need owner approval. If the item is taken back, it is recorded as a return.

## Recovery
- Customers are assigned to agents by **area/route**, with per-customer override.
- An agent sees **only their assigned customers**.
- Visit outcomes: paid, partial, promise-to-pay (date + amount), not home, refused, shifted.
- Agent's cash-in-hand is reconciled at **handover**. Shortages need owner approval to settle.

## Discounts and approvals
- Cashier can give a discount up to a limit ⚙ (default 2% of bill). Above that, manager/owner approval (push notification on the owner's phone, or PIN on the spot).
- Bill cancellation, returns, reversals, write-offs and credit-limit overrides always need approval and are audit-logged.

## Tax
- GST/sales tax **off** by default ⚙ (rate configurable, tax-inclusive or exclusive pricing).
- FBR POS integration: later, optional module.

## Language and printing
- UI in **English and Urdu** (toggle per user). Receipts in Urdu, English, or both ⚙.
- Default printer: **80 mm thermal**. 58 mm and A4 are also supported.
- Agents' Bluetooth printers are optional (Phase 4+). Otherwise the WhatsApp receipt is the proof.

## Staff and attendance
- Any number of staff, agents, counters and branches. Branches go live in a later phase.
- Attendance: manual/PIN check-in at first. **Fingerprint device integration later** (device model to be chosen). Built as a pluggable adapter.

## Platform
- Desktop requires **Windows 10/11 (64-bit)**. Multiple billing counters can run at the same time.
- Android 8+ for the recovery app.

## Notifications
- Recipients are configurable **per event type** (order placed, payment received, approval needed, day-end summary): shop number, owner, specific staff, customer ⚙.

## SaaS (later)
- Any retail shop, not only hardware. Monthly subscription per branch, with a user limit per plan (to be finalised in Phase 8).

## Candela migration (owner decisions, 2026-12-20)
- Sales with impossible dates (in the future, e.g. year 2120) are **skipped** and listed in the import report.
- Walk-in buyers from old sales (about 5,900 names) are **not** turned into customers. They stay in the read-only sales history only.
