# Phase 11 — Connected customers and the NPI website

Goal: customers see their bills, payments, orders and balance in the customer app and on the NPI Global Trading website; website orders and stock run through RetailOS.

## RetailOS server
- Customer API: `GET /v1/customer/bills` (items, paid at sale, still owed per bill), `GET /v1/customer/bills/{id}`, `GET /v1/customer/payments` (date, amount, cash / bank, who collected), `GET /v1/customer/products?q=` (name, price, in stock: no cost or exact stock).
- Integration keys per shop (owner creates and revokes in the desktop app; shown once; stored as a SHA-256 hash). The key allows only: `GET /v1/integration/products` (code, name, price, stock), `POST /v1/integration/orders` (customer by phone, lines by product code; idempotent on the website's order code), `GET /v1/integration/orders/{code}` (status).
- Website orders appear in RetailOS Orders with channel `website`, notify the shop on WhatsApp, and create or reuse the customer by phone.

## Customer app
Bills (with items and still owed), Payments, Orders, and ordering from the product list.

## Website (MIsmail2524/NPI)
- Orders are sent to RetailOS (retried until accepted); RetailOS cancellations and fulfilment come back.
- Stock (and optionally prices) come from RetailOS by SKU = RetailOS product code.
- "My shop account": the customer confirms their phone with the RetailOS WhatsApp code; the website then shows bills, payments, balance and orders. The RetailOS token is kept on the website server only, never in the browser.

## Security
- Integration key: separate from staff logins, limited scope, rate-limited, revocable, never logged.
- Phone ownership is proven by WhatsApp code before any account data is shown on the website.
- Attack tests: other shop's key, revoked key, wrong scopes, customer reading another customer's bill, oversized and duplicate website orders.

## Acceptance
All endpoints covered by integration tests including attacks; customer app widget tests; website tests (`npm test`) for the sync and account linking with a fake RetailOS.
