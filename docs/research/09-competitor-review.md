# 09 — Other retail software: what users praise and complain about

Date: 2026-12-27. Method: published user reviews (Capterra, G2, Shopify App Store, TechRepublic, NerdWallet, Techjockey), vendor documentation and app store listings. No trial accounts were created; hands-on trials of Loyverse, Square and Odoo need sign-ups the owner should make (see "Next" below).

## Products looked at

| Product | Who it is for | Users praise | Users complain about |
|---|---|---|---|
| Square POS / Square for Retail | Small shops, cards | Easy, daily sales analytics, cheap start | Card fees and hardware cost; outgrown by bigger catalogues |
| Lightspeed Retail | Large catalogues, many branches | Inventory depth, variants, barcode labels, support | Price, no free plan; average cost instead of FIFO; weak COGS link to accounts; slowdowns |
| Shopify POS | Shops already selling online | Online and shop stock in step; "quick sale" for items not in the list | Slow, "9–10 taps for a basic sale"; cart item count removed (checkout errors); long carts would not scroll; saved carts removed; shift/session reports removed; card readers and printers disconnect; surprise subscription charges |
| Loyverse | Free small-shop POS | Works offline and syncs later; fast selling | Offline limited in scope; occasional bugs; slow support |
| Odoo POS | Budget, technical owners | Cheap, POS + stock + accounts in one | Needs setup help; few built-in reports; laggy with many SKUs |
| Vyapar (India) | Small shop billing | Billing, stock and tax in one, affordable | WhatsApp invoices sent blank; slow for a busy counter; no salesman-wise sales |
| Khatabook / OkCredit (India), Udhaar Book / Easy Khata (Pakistan) | Udhaar ledgers | One-tap reminders, Urdu/Hindi, free backup, works offline | Reminders not always delivered; ads and paid tiers; login trouble on some apps |
| Epicor BisTrack | Hardware and building supply | Quotes, special orders (order → PO → receive → invoice), contractor price rules, field sales on mobile | Vendor material only; enterprise price |
| Candela RMS (Pakistan) | Retail chains | Barcode, any hardware, Excel export | Almost no public reviews; Windows-only desktop |

## Lessons for RetailOS

1. **Speed at the counter beats features** (Shopify, Vyapar). We already have the scan-first sale, F-keys and F10 save. Keep counting taps for a basic sale: scan → F10 is two steps.
2. **Never hide the item count** (Shopify 1-star review). Added: "3 lines · 27 pieces" above the cart.
3. **Serve the next customer while one is still choosing** (Square/Loyverse open tickets; Shopify users lost saved carts). Added: **Hold bill**, up to 10 bills on hold per computer, shown as chips above the sale with the customer and first item; resuming swaps with the bill on screen so nothing is lost.
4. **Udhaar reminders are the reason people install khata apps** (Khatabook, OkCredit, Udhaar Book). We send automatic reminders through the official WhatsApp Cloud API; added a manual **Remind on WhatsApp** on the customer screen: Urdu or English text with the balance, copied for the shop to paste from its own phone (no unofficial sending).
5. **Offline must cover the whole sale** (Loyverse praised, others not). Already offline-first; keep it.
6. **Reports must be exportable** (Odoo, Shopify). "Copy for Excel" now on registers and logs; extend to all reports.
7. **No surprise charges, clear price** (Shopify, Square fee complaints). For the pitch: flat monthly price, no card-fee cut, no paid add-ons.
8. **Hardware that stays connected** (Shopify). We print direct ESC/POS with a retry queue; keep printer status visible.
9. **Inventory cost method matters to owners** (Lightspeed). Document our cost method in `BUSINESS-RULES.md` before reports show profit by cost.

## Needs the owner's decision (money / data model, not built)

- **Quotations / estimates** for contractors and builders (BisTrack): a priced quote printed or sent on WhatsApp, later turned into a bill. New record type, no ledger effect until billed.
- **Special orders**: customer orders an item not in stock → purchase from supplier → customer told when it arrives (BisTrack's five steps). Builds on our orders and purchases.
- **Sales by cashier and shift report** (Vyapar and Shopify complaints): who sold what in a shift; opening cash per shift as well as per day.
- **Barcode label printing** for items without a maker's barcode (Lightspeed praised).
- **Cost method** for profit reports: weighted average (simple, what Lightspeed does) or FIFO (more exact, owners asked for it).

## Next

- Owner: create free trial accounts for Loyverse and Square (and Odoo's demo) so the counter flow can be timed side by side with RetailOS.
- Plan the decisions above in `docs/plan/` once chosen.

## Sources

- https://www.capterra.com/p/170272/Square-for-Retail/reviews/
- https://www.techrepublic.com/article/square-pos-review/
- https://www.nerdwallet.com/reviews/small-business/lightspeed-retail-pos
- https://www.capterra.com/p/120491/Lightspeed-Retail/reviews/
- https://fitsmallbusiness.com/lightspeed-retail-review/
- https://apps.shopify.com/shopify-pos/reviews?ratings%5B%5D=1
- https://www.capterra.com/p/205337/Shopify-POS/reviews/
- https://www.capterra.com/p/150632/Loyverse-POS/reviews
- https://www.mobiletransaction.org/loyverse-review/
- https://www.merchantmaverick.com/review/odoo/
- https://g2.com/products/odoo-point-of-sale/reviews
- https://www.capterra.com/p/180579/Vyapar/reviews/
- https://www.g2.com/products/vyapar/reviews
- https://www.g2.com/products/khatabook/reviews
- https://okcredit.in/en/
- https://www.techjockey.com/reviews/okcredit
- https://apps.apple.com/us/app/udhaarbook/id1542333203
- https://kr-asia.com/bazaar-launches-digital-ledger-app-easy-khata-100000-merchants-sign-on-in-less-than-two-months
- https://www.epicor.com/en-us/solutions/industries/building-supply/pro-dealers/
- https://ondemand.epicor.com/courseResources/r2036_Special%20Order%20Items%20Overview%20Transcript_1.pdf
- https://slashdot.org/software/comparison/Candela-RMS-vs-XStak/
