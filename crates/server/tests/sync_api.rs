//! Sync push/pull: ordering, idempotency, roles, isolation, chaos, timing.
#![allow(clippy::unwrap_used)]

mod common;

use std::time::Instant;

use axum::Router;
use axum::http::{Method, StatusCode};
use common::*;
use retailos_core::ledger::Account;
use retailos_server::ledger::{balance, balance_mismatches};
use retailos_server::sync::{PullResponse, PushResponse};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

fn item(mutation_type: &str, data: Value) -> Value {
    json!({
        "idempotency_key": Uuid::now_v7(),
        "occurred_at": "2027-01-15T10:00:00Z",
        "mutation": { "type": mutation_type, "data": data },
    })
}

fn customer(id: Uuid, name: &str) -> Value {
    item(
        "customer_upsert",
        json!({ "id": id, "name": name, "phone": "03111234567", "area": "Saddar" }),
    )
}

fn assigned_customer(id: Uuid, name: &str, agent: Uuid) -> Value {
    item(
        "customer_upsert",
        json!({ "id": id, "name": name, "phone": "03111234567", "area": "Saddar", "assigned_agent_id": agent }),
    )
}

fn payment(customer: Uuid, amount: i64) -> Value {
    item(
        "payment",
        json!({ "payment_id": Uuid::now_v7(), "customer_id": customer, "amount": amount }),
    )
}

async fn push(app: &Router, token: &str, items: &[Value]) -> PushResponse {
    let (status, body) = call(
        app,
        Method::POST,
        "/v1/sync/push",
        Some(token),
        Some(json!({ "mutations": items })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    serde_json::from_value(body).unwrap()
}

async fn pull(app: &Router, token: &str, since: i64) -> PullResponse {
    let (status, body) = call(
        app,
        Method::GET,
        &format!("/v1/sync/pull?since={since}"),
        Some(token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    serde_json::from_value(body).unwrap()
}

fn statuses(r: &PushResponse) -> Vec<String> {
    r.results
        .iter()
        .map(|x| {
            serde_json::to_value(x.status)
                .unwrap()
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect()
}

async fn receivable(db: &PgPool, tenant: Uuid, customer: Uuid) -> i64 {
    let mut tx = retailos_server::db::begin_tenant(db, tenant).await.unwrap();
    balance(&mut tx, tenant, Account::CustomerReceivable(customer))
        .await
        .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn pushed_changes_reach_other_devices_in_order(db: PgPool) {
    shop(&db, "shop-a").await;
    let (app, _) = router(db);
    let cashier = login(&app, "shop-a", CASHIER_PHONE, Uuid::now_v7()).await;
    let owner = login(&app, "shop-a", OWNER_PHONE, Uuid::now_v7()).await;

    let c = Uuid::now_v7();
    let r = push(
        &app,
        &cashier.access_token,
        &[customer(c, "Ali"), payment(c, 1_500)],
    )
    .await;
    assert_eq!(statuses(&r), ["applied", "applied"]);
    assert_eq!(r.latest_seq, 2);

    let p = pull(&app, &owner.access_token, 0).await;
    assert_eq!(p.latest_seq, 2);
    assert!(!p.has_more);
    let seqs: Vec<i64> = p.changes.iter().map(|c| c.seq).collect();
    assert_eq!(seqs, [1, 2]);
    assert_eq!(p.changes[0].entity, "customer");
    assert_eq!(p.changes[0].entity_id, c);
    assert_eq!(p.changes[0].payload["data"]["name"], "Ali");
    assert_eq!(p.changes[1].entity, "journal_entry");
    assert_eq!(p.changes[1].device_id, Some(cashier.device.id));

    // Cursor: nothing new after seq 2.
    assert!(pull(&app, &owner.access_token, 2).await.changes.is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn replayed_push_applies_once(db: PgPool) {
    let s = shop(&db, "shop-a").await;
    let (app, _) = router(db.clone());
    let t = login(&app, "shop-a", CASHIER_PHONE, Uuid::now_v7()).await;
    let c = Uuid::now_v7();
    let batch = [customer(c, "Ali"), payment(c, 2_000)];
    push(&app, &t.access_token, &batch).await;
    for _ in 0..3 {
        let r = push(&app, &t.access_token, &batch).await;
        assert_eq!(statuses(&r), ["duplicate", "duplicate"]);
        assert_eq!(r.results[0].seq, Some(1));
    }
    assert_eq!(receivable(&db, s.tenant, c).await, -2_000);
    assert_eq!(pull(&app, &t.access_token, 0).await.changes.len(), 2);
}

#[sqlx::test(migrations = "./migrations")]
async fn bad_items_are_rejected_without_blocking_the_batch(db: PgPool) {
    shop(&db, "shop-a").await;
    let (app, _) = router(db);
    let t = login(&app, "shop-a", CASHIER_PHONE, Uuid::now_v7()).await;
    let c = Uuid::now_v7();
    let r = push(
        &app,
        &t.access_token,
        &[
            payment(Uuid::now_v7(), 100), // unknown customer
            customer(c, "Ali"),           // ok
            payment(c, 0),                // zero amount
            customer(Uuid::now_v7(), ""), // empty name (DB check)
            payment(c, 700),              // ok
            item(
                "payment",
                json!({ "payment_id": Uuid::now_v7(), "customer_id": c, "amount": -5 }),
            ),
        ],
    )
    .await;
    assert_eq!(
        statuses(&r),
        [
            "rejected", "applied", "rejected", "rejected", "applied", "rejected"
        ]
    );
    assert_eq!(r.results[0].reason.as_deref(), Some("customer not found"));
    assert_eq!(r.latest_seq, 2);
}

#[sqlx::test(migrations = "./migrations")]
async fn roles_are_enforced_and_agent_cash_is_tracked(db: PgPool) {
    let s = shop(&db, "shop-a").await;
    let (app, _) = router(db.clone());
    let cashier = login(&app, "shop-a", CASHIER_PHONE, Uuid::now_v7()).await;
    let agent = login(&app, "shop-a", AGENT_PHONE, Uuid::now_v7()).await;
    let c = Uuid::now_v7();
    push(
        &app,
        &cashier.access_token,
        &[assigned_customer(c, "Ali", s.agent)],
    )
    .await;

    let r = push(
        &app,
        &agent.access_token,
        &[customer(Uuid::now_v7(), "Agent-made"), payment(c, 3_000)],
    )
    .await;
    assert_eq!(statuses(&r), ["rejected", "applied"]);
    assert!(
        r.results[0]
            .reason
            .as_deref()
            .unwrap()
            .contains("role agent")
    );

    let mut tx = retailos_server::db::begin_tenant(&db, s.tenant)
        .await
        .unwrap();
    assert_eq!(
        balance(&mut tx, s.tenant, Account::AgentCash(s.agent))
            .await
            .unwrap(),
        3_000
    );
    assert_eq!(balance(&mut tx, s.tenant, Account::Cash).await.unwrap(), 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn installment_sale_and_payment_over_sync(db: PgPool) {
    let s = shop(&db, "shop-a").await;
    let (app, _) = router(db.clone());
    let t = login(&app, "shop-a", CASHIER_PHONE, Uuid::now_v7()).await;
    let (c, plan) = (Uuid::now_v7(), Uuid::now_v7());
    let r = push(
        &app,
        &t.access_token,
        &[
            customer(c, "Ali"),
            item(
                "installment_sale",
                json!({
                    "plan_id": plan, "sale_entry_id": Uuid::now_v7(), "customer_id": c,
                    "cash_price": 5_000_000, "markup": { "kind": "percent", "value": 2000 },
                    "advance": 1_000_000, "installments": 10, "frequency": "monthly",
                    "first_due": "2027-01-31",
                }),
            ),
            item(
                "installment_payment",
                json!({ "plan_id": plan, "payment_id": Uuid::now_v7(), "amount": 500_000 }),
            ),
            // Bad plan: advance above price; rejected by the shared rules.
            item(
                "installment_sale",
                json!({
                    "plan_id": Uuid::now_v7(), "sale_entry_id": Uuid::now_v7(), "customer_id": c,
                    "cash_price": 1_000, "markup": { "kind": "fixed", "value": 0 },
                    "advance": 5_000, "installments": 2, "frequency": "weekly",
                    "first_due": "2027-01-31",
                }),
            ),
        ],
    )
    .await;
    assert_eq!(statuses(&r), ["applied", "applied", "applied", "rejected"]);
    assert_eq!(receivable(&db, s.tenant, c).await, 4_500_000);
}

#[sqlx::test(migrations = "./migrations")]
async fn shops_never_see_or_touch_each_others_data(db: PgPool) {
    shop(&db, "shop-a").await;
    shop(&db, "shop-b").await;
    let (app, _) = router(db);
    let a = login(&app, "shop-a", CASHIER_PHONE, Uuid::now_v7()).await;
    let b = login(&app, "shop-b", CASHIER_PHONE, Uuid::now_v7()).await;
    let c = Uuid::now_v7();
    push(&app, &a.access_token, &[customer(c, "A's customer")]).await;

    let pulled = pull(&app, &b.access_token, 0).await;
    assert!(pulled.changes.is_empty());
    assert_eq!(pulled.latest_seq, 0);

    // B cannot pay into or overwrite A's customer.
    let r = push(
        &app,
        &b.access_token,
        &[payment(c, 100), customer(c, "Hijacked")],
    )
    .await;
    assert_eq!(statuses(&r), ["rejected", "rejected"]);
    let a_view = pull(&app, &a.access_token, 0).await;
    assert_eq!(a_view.changes.len(), 1);
    assert_eq!(a_view.changes[0].payload["data"]["name"], "A's customer");
}

/// Deterministic xorshift so failures are reproducible.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % n as u64).unwrap()
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn chaotic_delivery_still_balances_exactly(db: PgPool) {
    let s = shop(&db, "shop-a").await;
    let (app, _) = router(db.clone());
    let devices = [
        login(&app, "shop-a", CASHIER_PHONE, Uuid::now_v7()).await,
        login(&app, "shop-a", OWNER_PHONE, Uuid::now_v7()).await,
        login(&app, "shop-a", AGENT_PHONE, Uuid::now_v7()).await,
    ];
    let customers: Vec<Uuid> = (0..3).map(|_| Uuid::now_v7()).collect();
    let setup: Vec<Value> = customers
        .iter()
        .map(|c| assigned_customer(*c, "Chaos", s.agent))
        .collect();
    push(&app, &devices[0].access_token, &setup).await;

    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut expected = [0i64; 3];
    // Each device builds its own outbox of payments.
    let mut outboxes: Vec<Vec<Value>> = vec![Vec::new(); devices.len()];
    for outbox in &mut outboxes {
        for _ in 0..40 {
            let who = rng.below(3);
            let amount = i64::try_from(rng.below(10_000) + 1).unwrap();
            expected[who] -= amount;
            outbox.push(payment(customers[who], amount));
        }
    }
    // Deliver each outbox in random overlapping chunks, with resends.
    for _ in 0..30 {
        let d = rng.below(devices.len());
        let outbox = &outboxes[d];
        let start = rng.below(outbox.len());
        let len = 1 + rng.below(15);
        let mut chunk: Vec<Value> = outbox.iter().skip(start).take(len).cloned().collect();
        if rng.below(2) == 0 {
            chunk.reverse();
        }
        push(&app, &devices[d].access_token, &chunk).await;
    }
    // Finally every device flushes its whole outbox (as after reconnecting).
    for (d, outbox) in outboxes.iter().enumerate() {
        push(&app, &devices[d].access_token, outbox).await;
    }

    for (who, c) in customers.iter().enumerate() {
        assert_eq!(
            receivable(&db, s.tenant, *c).await,
            expected[who],
            "customer {who}"
        );
    }
    let mut conn = db.acquire().await.unwrap();
    assert_eq!(balance_mismatches(&mut conn).await.unwrap(), 0);
    let total = pull(&app, &devices[1].access_token, 0).await;
    assert_eq!(total.changes.len(), 3 + 120);
    assert!(total.changes.windows(2).all(|w| w[0].seq + 1 == w[1].seq));
}

#[sqlx::test(migrations = "./migrations")]
async fn push_notifies_stream_subscribers_of_the_same_shop(db: PgPool) {
    shop(&db, "shop-a").await;
    let (app, state) = router(db);
    let mut rx = state.changes.subscribe();
    let t = login(&app, "shop-a", CASHIER_PHONE, Uuid::now_v7()).await;
    push(&app, &t.access_token, &[customer(Uuid::now_v7(), "Ali")]).await;
    let hint = rx.try_recv().unwrap();
    assert_eq!(hint.latest_seq, 1);
    // Exactly one hint per push.
    assert!(rx.try_recv().is_err());
}

#[sqlx::test(migrations = "./migrations")]
async fn thousand_changes_push_and_pull(db: PgPool) {
    shop(&db, "shop-a").await;
    let (app, _) = router(db);
    let t = login(&app, "shop-a", CASHIER_PHONE, Uuid::now_v7()).await;
    let c = Uuid::now_v7();
    push(&app, &t.access_token, &[customer(c, "Bulk")]).await;
    let items: Vec<Value> = (0..1_000).map(|i| payment(c, i + 1)).collect();

    let started = Instant::now();
    for chunk in items.chunks(500) {
        let r = push(&app, &t.access_token, chunk).await;
        assert!(r.results.iter().all(|x| x.seq.is_some()));
    }
    let pushed = started.elapsed();
    let started = Instant::now();
    let p = pull(&app, &t.access_token, 1).await;
    let pulled = started.elapsed();
    assert_eq!(p.changes.len(), 1_000);
    println!("push 1000: {pushed:?}, pull 1000: {pulled:?}");
    // Target (docs/PERFORMANCE.md) is < 3 s on production builds; debug test
    // builds on shared CI runners get headroom so this only catches regressions.
    assert!(pushed.as_secs() < 15, "push took {pushed:?}");
    assert!(pulled.as_secs() < 5, "pull took {pulled:?}");
}

fn bill(
    number: &str,
    customer: Option<Uuid>,
    qty: i64,
    price: i64,
    discount: i64,
    paid: i64,
) -> Value {
    item(
        "bill",
        json!({
            "bill_id": Uuid::now_v7(), "number": number, "customer_id": customer,
            "lines": [{ "product_id": null, "description": "Door hinge", "quantity": qty,
                        "unit": "dz", "unit_factor": 12, "unit_price": price }],
            "discount": discount, "paid_now": paid,
        }),
    )
}

#[sqlx::test(migrations = "./migrations")]
async fn agents_cannot_touch_or_see_other_agents_customers(db: PgPool) {
    let s = shop(&db, "shop-a").await;
    let (app, _) = router(db);
    let owner = login(&app, "shop-a", OWNER_PHONE, Uuid::now_v7()).await;
    let agent = login(&app, "shop-a", AGENT_PHONE, Uuid::now_v7()).await;
    let (mine, other) = (Uuid::now_v7(), Uuid::now_v7());
    push(
        &app,
        &owner.access_token,
        &[
            assigned_customer(mine, "Mine", s.agent),
            customer(other, "Not mine"),
            payment(other, 900),
        ],
    )
    .await;

    let r = push(
        &app,
        &agent.access_token,
        &[payment(mine, 100), payment(other, 100)],
    )
    .await;
    assert_eq!(statuses(&r), ["applied", "rejected"]);
    assert_eq!(
        r.results[1].reason.as_deref(),
        Some("customer is not assigned to this agent")
    );

    let pulled = pull(&app, &agent.access_token, 0).await;
    let about: Vec<Uuid> = pulled.changes.iter().map(|c| c.entity_id).collect();
    assert_eq!(pulled.changes.len(), 2, "{about:?}"); // upsert of `mine` + own payment
    assert_eq!(pulled.changes[0].entity_id, mine);
    assert!(
        pulled
            .changes
            .iter()
            .all(|c| c.payload.to_string().contains(&mine.to_string()))
    );
    // Staff still see everything.
    assert_eq!(pull(&app, &owner.access_token, 0).await.changes.len(), 4);
}

#[sqlx::test(migrations = "./migrations")]
async fn bills_post_to_ledger_and_enforce_rules(db: PgPool) {
    let s = shop(&db, "shop-a").await;
    let (app, _) = router(db.clone());
    let cashier = login(&app, "shop-a", CASHIER_PHONE, Uuid::now_v7()).await;
    let prefix = cashier.device.bill_prefix.clone();
    let c = Uuid::now_v7();
    push(&app, &cashier.access_token, &[customer(c, "Ali")]).await;

    let r = push(
        &app,
        &cashier.access_token,
        &[
            // 2 dozen at Rs 150 = Rs 300; Rs 5 discount (1.7%); Rs 100 paid now.
            bill(&format!("{prefix}-000001"), Some(c), 2, 15_000, 500, 10_000),
            // Cash sale without customer must be fully paid.
            bill(&format!("{prefix}-000002"), None, 1, 5_000, 0, 5_000),
            bill(&format!("{prefix}-000003"), None, 1, 5_000, 0, 1_000),
            // Discount above the cashier's 2% limit.
            bill(&format!("{prefix}-000004"), Some(c), 1, 10_000, 300, 0),
            // Another device's number range.
            bill("D99-000001", Some(c), 1, 100, 0, 0),
            // Same number twice.
            bill(&format!("{prefix}-000001"), Some(c), 1, 100, 0, 0),
        ],
    )
    .await;
    assert_eq!(
        statuses(&r),
        [
            "applied", "applied", "rejected", "rejected", "rejected", "rejected"
        ]
    );
    assert_eq!(
        r.results[3].reason.as_deref(),
        Some("discount above the cashier limit needs approval")
    );
    assert_eq!(
        r.results[4].reason.as_deref(),
        Some("bill number must use this device's prefix")
    );

    assert_eq!(receivable(&db, s.tenant, c).await, 19_500);
    let mut tx = retailos_server::db::begin_tenant(&db, s.tenant)
        .await
        .unwrap();
    assert_eq!(
        balance(&mut tx, s.tenant, Account::Cash).await.unwrap(),
        15_000
    );
    assert_eq!(
        balance(&mut tx, s.tenant, Account::DiscountAllowed)
            .await
            .unwrap(),
        500
    );
    let lines: i64 = sqlx::query_scalar("SELECT count(*) FROM bill_lines")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(lines, 2);

    // The owner may give a larger discount.
    let owner = login(&app, "shop-a", OWNER_PHONE, Uuid::now_v7()).await;
    let r = push(
        &app,
        &owner.access_token,
        &[bill(
            &format!("{}-000001", owner.device.bill_prefix),
            Some(c),
            1,
            10_000,
            3_000,
            0,
        )],
    )
    .await;
    assert_eq!(statuses(&r), ["applied"]);
}

fn visit(customer: Uuid, outcome: &str, promise_date: Option<&str>) -> Value {
    item(
        "visit",
        json!({
            "visit_id": Uuid::now_v7(), "customer_id": customer, "outcome": outcome,
            "promise_date": promise_date, "promise_amount": 50_000, "note": "Will pay Friday",
            "latitude_e6": 24_860_734, "longitude_e6": 67_001_137, "accuracy_m": 12,
        }),
    )
}

#[sqlx::test(migrations = "./migrations")]
async fn agents_record_visits_and_promises(db: PgPool) {
    let s = shop(&db, "shop-a").await;
    let (app, _) = router(db.clone());
    let owner = login(&app, "shop-a", OWNER_PHONE, Uuid::now_v7()).await;
    let agent = login(&app, "shop-a", AGENT_PHONE, Uuid::now_v7()).await;
    let (mine, other) = (Uuid::now_v7(), Uuid::now_v7());
    push(
        &app,
        &owner.access_token,
        &[
            assigned_customer(mine, "Mine", s.agent),
            customer(other, "Other"),
        ],
    )
    .await;

    let r = push(
        &app,
        &agent.access_token,
        &[
            visit(mine, "promise", Some("2027-02-05")),
            visit(mine, "not_home", None),
            visit(mine, "promise", None),  // promise without date
            visit(other, "refused", None), // not assigned
        ],
    )
    .await;
    assert_eq!(statuses(&r), ["applied", "applied", "rejected", "rejected"]);

    // A malformed mutation makes the request itself invalid (422), so a
    // client bug can never be half-applied.
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/sync/push",
        Some(&agent.access_token),
        Some(json!({ "mutations": [visit(mine, "teleported", None)] })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let promises: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM visits WHERE outcome = 'promise' AND promise_date = '2027-02-05'",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(promises, 1);
    let agent_of_visits: Vec<Uuid> = sqlx::query_scalar("SELECT DISTINCT agent_id FROM visits")
        .fetch_all(&db)
        .await
        .unwrap();
    assert_eq!(agent_of_visits, vec![s.agent]);
}

#[sqlx::test(migrations = "./migrations")]
async fn pulled_changes_carry_the_balance_effect(db: PgPool) {
    shop(&db, "shop-a").await;
    let (app, _) = router(db);
    let cashier = login(&app, "shop-a", CASHIER_PHONE, Uuid::now_v7()).await;
    let c = Uuid::now_v7();
    let prefix = cashier.device.bill_prefix.clone();
    push(
        &app,
        &cashier.access_token,
        &[
            customer(c, "Ali"),
            bill(&format!("{prefix}-000001"), Some(c), 2, 15_000, 500, 10_000),
            payment(c, 4_000),
        ],
    )
    .await;
    let p = pull(&app, &cashier.access_token, 0).await;
    let deltas: Vec<Option<i64>> = p.changes.iter().map(|c| c.delta).collect();
    assert_eq!(deltas, [Some(0), Some(19_500), Some(-4_000)]);
    assert!(p.changes.iter().all(|x| x.customer_id == Some(c)));
}
