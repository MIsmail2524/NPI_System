# WhatsApp notifications (official Cloud API)

Implementation: `crates/server/src/notify.rs` (outbox, sender, webhook), `crates/worker` (sender loop). Unofficial WhatsApp libraries are forbidden (`AGENTS.md`).

## One-time setup per Meta account (owner action)
1. Create a Meta Business account and verify the business.
2. In Meta for Developers, create an app of type *Business* and add the **WhatsApp** product.
3. Add the shop's dedicated WhatsApp number. Copy its **Phone number ID**.
4. Create a **System user** with a **permanent access token** (permissions `whatsapp_business_messaging`, `whatsapp_business_management`).
5. Submit the message templates below for approval (category **Utility**, language English; add Urdu versions later).
6. Webhook: callback URL `https://<api-domain>/v1/webhooks/whatsapp`, verify token = `RETAILOS_WHATSAPP_VERIFY_TOKEN`, subscribe to the `messages` field.

## Server configuration (environment, never in git)
| Variable | Used by | Purpose |
|---|---|---|
| `RETAILOS_WHATSAPP_TOKEN` | worker | Permanent system-user access token |
| `RETAILOS_WHATSAPP_API_URL` | worker | Default `https://graph.facebook.com/v23.0` (check Meta's current version before going live) |
| `RETAILOS_WHATSAPP_VERIFY_TOKEN` | API | Any random string; also entered in Meta's webhook settings |
| `RETAILOS_WHATSAPP_APP_SECRET` | API | App secret; verifies `X-Hub-Signature-256` on webhook calls |

Per shop, in the app: owner sets the **phone number ID** (`PUT /v1/settings/whatsapp`) and who receives which event (`PUT /v1/notification-recipients`).

## Templates (names and parameter order are fixed by the code)
| Template | Sent when | To | Body parameters |
|---|---|---|---|
| `order_placed` | An order is placed (agent, staff or customer) | Recipients for `order_placed` | {{1}} order number, {{2}} customer name, {{3}} items, {{4}} placed by ("Ali (agent)" or "customer app") |
| `order_received` | Any order is placed (agent, counter, customer app, website) | The customer's phone | {{1}} customer name, {{2}} order number, {{3}} items |
| `order_confirmed` | Staff confirm the order | The customer's phone | {{1}} customer name, {{2}} order number |
| `order_dispatched` | Staff send the order out | The customer's phone | {{1}} customer name, {{2}} order number, {{3}} vehicle and driver (or "-") |
| `order_delivered` | Staff mark it delivered | The customer's phone | {{1}} customer name, {{2}} order number |
| `order_cancelled` | Staff cancel it | The customer's phone | {{1}} customer name, {{2}} order number, {{3}} reason (or "-") |
| `order_ready` | Staff mark an order ready for pickup | The customer's phone | {{1}} customer name, {{2}} order number |
| `order_pending` | An order is still not confirmed after the shop's `order_reminder_hours` (default 2; once per order) | Recipients for `order_pending` | {{1}} order number, {{2}} customer name, {{3}} hours waiting |
| `payment_receipt` | A payment or installment payment is recorded | The customer's phone | {{1}} customer name, {{2}} amount received, {{3}} balance after payment |
| `payment_collected` | Same payment | Recipients for `payment_received` | {{1}} customer name, {{2}} amount, {{3}} balance after, {{4}} collected by, {{5}} `cash` or `bank` |
| `day_closed` | Day close is recorded | Recipients for `day_closed` | {{1}} business date, {{2}} counted cash, {{3}} difference, {{4}} closed by |
| `low_stock` | A sale or stock-out takes an item down to its reorder level | Recipients for `low_stock` | {{1}} item, {{2}} stock left, {{3}} reorder level |
| `payment_reminder` | Due day of a recovery schedule or installment, then every 3rd day unpaid | The customer's phone | {{1}} customer name, {{2}} amount due, {{3}} due date, {{4}} total balance |
| `quotation_sent` | Staff press "Send on WhatsApp" on a quotation (once per number) | The quotation's phone | {{1}} name, {{2}} quotation number, {{3}} total, {{4}} valid until |
| `special_order_ordered` | A special order is ordered from the supplier | The customer's phone | {{1}} name, {{2}} item, {{3}} special order number, {{4}} expected date (or "-") |
| `special_order_arrived` | A special order arrives at the shop | The customer's phone | {{1}} name, {{2}} item, {{3}} special order number |
| `login_code` | Customer app sign-in (Phase 6) | The customer | {{1}} one-time code |
| *(campaign templates)* | Owner/manager sends a campaign | Customers who agreed to marketing | Free; `{name}` in a parameter becomes the customer's name |

Suggested texts:
- `order_placed`: "New order #{{1}} from {{2}}: {{3}} (via {{4}})."
- `payment_receipt`: "Dear {{1}}, we received {{2}}. Your balance is now {{3}}. Thank you."
- `order_received`: "Dear {{1}}, we received your order #{{2}}: {{3}}. We will confirm it soon."
- `order_confirmed`: "Dear {{1}}, your order #{{2}} is confirmed and being packed."
- `order_dispatched`: "Dear {{1}}, your order #{{2}} is on the way ({{3}})."
- `order_delivered`: "Dear {{1}}, your order #{{2}} has been delivered. Thank you!"
- `order_cancelled`: "Dear {{1}}, your order #{{2}} was cancelled ({{3}}). Please call us if this is a mistake."
- `order_ready`: "Dear {{1}}, your order #{{2}} is ready for pickup."
- `order_pending`: "Order #{{1}} from {{2}} has waited {{3}} hours without confirmation."
- `payment_collected`: "{{4}} collected {{2}} ({{5}}) from {{1}}. Balance now {{3}}."
- `day_closed`: "Day {{1}} closed by {{4}}. Cash counted {{2}}, difference {{3}}."
- `low_stock`: "Low stock: {{1}} has {{2}} left (reorder at {{3}})."
- `quotation_sent`: "Dear {{1}}, here is quotation Q-{{2}} from us: total {{3}}, prices valid until {{4}}. Reply or call to confirm."
- `special_order_ordered`: "Dear {{1}}, we have ordered {{2}} for you (special order #{{3}}). Expected: {{4}}."
- `special_order_arrived`: "Dear {{1}}, your {{2}} has arrived (special order #{{3}}). Please collect it from the shop."
- `payment_reminder`: "Dear {{1}}, {{2}} is due on {{3}}. Your total balance is {{4}}. Reply STOP to stop offers (reminders continue)."
- `login_code` (Authentication category): "{{1}} is your verification code."
- Marketing examples (category **Marketing**): `new_arrival` "Dear {{1}}, {{2}} — visit us!", `offer` "Dear {{1}}, {{2}}". Each campaign template needs its own Meta approval.

## Sending to a group
The official Cloud API sends to individual numbers. Groups are not a supported destination for template messages, so "send to the shop group" is done by adding each person's number as a recipient for that event (Settings → WhatsApp). Any number of recipients per event is allowed.

## Reminders and marketing
- **Payment reminders** (utility): on/off and the hour are shop settings (`payment_reminders`, `reminder_hour`). The worker checks every 10 minutes; one reminder per customer per day at most (message id derived from customer and date). `POST /v1/reminders/run` sends today's now.
- **Campaigns** (marketing): `POST /v1/campaigns` with an audience (`all`, `area`, `category`, `inactive` for N days). Only customers with `marketing_opt_in` and a phone are included; `dry_run` counts them first. At most 5,000 recipients per campaign.
- **Consent**: set on the customer (desktop) or by the customer replying `STOP` / `START` (also `band` / `بند`) to the shop's number; the webhook needs the `messages` field subscribed.

## Behaviour
- Messages are queued in the same database transaction as the order or payment: no event without its message, and a retried event never queues a second one (unique per event, recipient and template).
- The worker sends due messages. Network errors, HTTP 429 and 5xx are retried after 1 min, 5 min, 30 min, 2 h and 12 h, then marked failed. Other errors (invalid number, unapproved template) fail immediately.
- Failed messages are listed at `GET /v1/notifications` and can be resent (`POST /v1/notifications/{id}/retry`).
- Delivery receipts (`sent → delivered → read`, or `failed`) arrive on the webhook; statuses never move backwards.
- At-least-once: if the worker dies after Meta accepted a message but before recording it, that message is sent once more on restart.

## Costs
Meta charges per template message by category and country; utility messages inside an open 24-hour customer service window are free. Check current Pakistan rates in Meta's pricing page before launch.

## Not built
- SMS fallback (needs a local SMS gateway account; the `Sender` trait is where it plugs in).
- Push notifications (needs a Firebase project).
