# WhatsApp notifications (official Cloud API)

Implementation: `crates/server/src/notify.rs` (outbox, sender, webhook), `crates/worker` (sender loop). Unofficial WhatsApp libraries are forbidden (`AGENTS.md`).

## One-time setup per Meta account (owner action)
1. Create a Meta Business account and verify the business.
2. In Meta for Developers, create an app of type *Business* and add the **WhatsApp** product.
3. Add the shop's dedicated WhatsApp number. Copy its **Phone number ID**.
4. Create a **System user** with a **permanent access token** (permissions `whatsapp_business_messaging`, `whatsapp_business_management`).
5. Submit the message templates below for approval (category **Utility**, language English; add Urdu versions later).
6. Webhook: callback URL `https://<api-domain>/v1/webhooks/whatsapp`, verify token = `NPI_WHATSAPP_VERIFY_TOKEN`, subscribe to the `messages` field.

## Server configuration (environment, never in git)
| Variable | Used by | Purpose |
|---|---|---|
| `NPI_WHATSAPP_TOKEN` | worker | Permanent system-user access token |
| `NPI_WHATSAPP_API_URL` | worker | Default `https://graph.facebook.com/v23.0` (check Meta's current version before going live) |
| `NPI_WHATSAPP_VERIFY_TOKEN` | API | Any random string; also entered in Meta's webhook settings |
| `NPI_WHATSAPP_APP_SECRET` | API | App secret; verifies `X-Hub-Signature-256` on webhook calls |

Per shop, in the app: owner sets the **phone number ID** (`PUT /v1/settings/whatsapp`) and who receives which event (`PUT /v1/notification-recipients`).

## Templates (names and parameter order are fixed by the code)
| Template | Sent when | To | Body parameters |
|---|---|---|---|
| `order_placed` | An order is placed (agent, staff or customer) | Recipients for `order_placed` | {{1}} order number, {{2}} customer name, {{3}} items, {{4}} channel (agent/staff/customer) |
| `payment_receipt` | A payment or installment payment is recorded | The customer's phone **and** recipients for `payment_received` | {{1}} customer name, {{2}} amount received, {{3}} balance after payment |
| `login_code` | Customer app sign-in (Phase 6) | The customer | {{1}} one-time code |

Suggested texts:
- `order_placed`: "New order #{{1}} from {{2}}: {{3}} (via {{4}})."
- `payment_receipt`: "Dear {{1}}, we received {{2}}. Your balance is now {{3}}. Thank you."
- `login_code` (Authentication category): "{{1}} is your verification code."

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
