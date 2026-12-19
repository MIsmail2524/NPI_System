# Money rules

Implemented in `crates/core` (`money.rs`, `ledger.rs`, `posting.rs`, `schedule.rs`). This file and those modules must stay in sync.

## Representation
- All amounts are `Paisa` (signed 64-bit integer, 1 rupee = 100 paisa). No floating point anywhere in money code (`clippy::float_arithmetic` is denied).
- All arithmetic is checked. Overflow is an error, never a wrap.

## Rounding (the only rounding rule)
- Percentages are basis points (`Bps`, 100 bps = 1%).
- `amount × bps / 10_000`, rounded **half away from zero** to the nearest paisa.
  - 10% of 15 paisa = 1.5 → 2; 10% of −15 = −1.5 → −2; 10% of 14 = 1.4 → 1.
- Splitting an amount into N parts (installments): every part gets `floor(total / N)`, and the **last** part absorbs the remainder, so the parts always sum exactly to the total.

## Ledger
- Double-entry: each journal entry has ≥ 2 postings, every posting amount > 0, debits = credits. Unbalanced entries cannot be constructed.
- Append-only: corrections are reversal entries (sides flipped, `reverses` points at the original). A reversal cannot itself be reversed.
- Balance sign: debit +, credit −. Customer receivable > 0 means the customer owes the shop.

## Posting rules
| Event | Debit | Credit |
|---|---|---|
| Sale | Cash (paid now), Customer receivable (unpaid), Discount allowed | Sales (gross), Installment markup, Tax payable |
| Customer payment | Cash or Agent cash | Customer receivable |
| Agent handover | Cash (counted), Cash shortage (approved) | Agent cash (expected) |
| Sales return | Sales returns | Cash (refund) or Customer receivable |
| Write-off (approved) | Bad debt | Customer receivable |
| Opening balance (import) | Customer receivable | Sales |

## Installments
- Installment price = cash price + markup (percent or fixed). Financed = installment price − advance (must be > 0).
- Frequencies: daily (+1 day), weekly (+7), fortnightly (+15), monthly (same day of month as the first due, clamped to month end).
- Payments of any amount go to the oldest unpaid due first (FIFO). Money beyond the plan total is `excess` (customer credit), never dropped.
- Overdue = unpaid amount of dues dated before the reference day. Ageing buckets: current, 1–7, 8–15, 16–30, 31–60, 60+ days.
