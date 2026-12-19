//! Phase 3 shop operations: returns, write-offs, expenses, agent handover,
//! day-end closing, settings, reports and the customer import.
#![allow(clippy::unwrap_used)]

mod common;

use axum::Router;
use axum::http::{Method, StatusCode};
use common::*;
use retailos_core::ledger::Account;
use retailos_server::admin;
use retailos_server::ledger::{balance, balance_mismatches};
use retailos_server::sync::PushResponse;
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

fn customer(id: Uuid, agent: Option<Uuid>) -> Value {
    item(
        "customer_upsert",
        json!({ "id": id, "name": "Ali", "assigned_agent_id": agent }),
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

async fn bal(db: &PgPool, tenant: Uuid, account: Account) -> i64 {
    let mut tx = retailos_server::db::begin_tenant(db, tenant).await.unwrap();
    balance(&mut tx, tenant, account).await.unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn returns_and_write_offs_need_the_right_role(db: PgPool) {
    let s = shop(&db, "shop-a").await;
    sqlx::query("INSERT INTO users (id, tenant_id, name, phone, role) VALUES ($1, $2, 'Mgr', '03000000009', 'manager')")
        .bind(Uuid::now_v7())
        .bind(s.tenant)
        .execute(&db)
        .await
        .unwrap();
    sqlx::query("UPDATE users SET password_hash = (SELECT password_hash FROM users WHERE phone = $1 LIMIT 1) WHERE phone = '03000000009'")
        .bind(OWNER_PHONE)
        .execute(&db)
        .await
        .unwrap();
    let (app, _) = router(db.clone());
    let cashier = login(&app, "shop-a", CASHIER_PHONE, Uuid::now_v7()).await;
    let manager = login(&app, "shop-a", "03000000009", Uuid::now_v7()).await;
    let owner = login(&app, "shop-a", OWNER_PHONE, Uuid::now_v7()).await;
    let c = Uuid::now_v7();
    push(
        &app,
        &owner.access_token,
        &[
            customer(c, None),
            item(
                "opening_balance",
                json!({ "entry_id": Uuid::now_v7(), "customer_id": c, "amount": 10_000 }),
            ),
        ],
    )
    .await;

    let ret = |refund_cash: bool| {
        item(
            "sales_return",
            json!({
                "return_id": Uuid::now_v7(), "customer_id": c, "amount": 1_000,
                "refund_cash": refund_cash, "reason": "Damaged",
            }),
        )
    };
    let write_off = item(
        "write_off",
        json!({ "write_off_id": Uuid::now_v7(), "customer_id": c, "amount": 2_000, "reason": "Moved away" }),
    );

    let r = push(
        &app,
        &cashier.access_token,
        &[ret(false), write_off.clone()],
    )
    .await;
    assert_eq!(statuses(&r), ["rejected", "rejected"]);
    assert_eq!(
        r.results[0].reason.as_deref(),
        Some("returns need a manager or owner")
    );

    let r = push(
        &app,
        &manager.access_token,
        &[ret(false), write_off.clone()],
    )
    .await;
    assert_eq!(statuses(&r), ["applied", "rejected"]);
    assert_eq!(
        r.results[1].reason.as_deref(),
        Some("write-offs need the owner")
    );
    let r = push(&app, &owner.access_token, &[write_off]).await;
    assert_eq!(statuses(&r), ["applied"]);

    assert_eq!(
        bal(&db, s.tenant, Account::CustomerReceivable(c)).await,
        7_000
    );
    assert_eq!(bal(&db, s.tenant, Account::BadDebt).await, 2_000);
    assert_eq!(bal(&db, s.tenant, Account::SalesReturns).await, 1_000);
    assert_eq!(bal(&db, s.tenant, Account::OpeningEquity).await, -10_000);
    assert_eq!(bal(&db, s.tenant, Account::Sales).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn agent_handover_and_shortage(db: PgPool) {
    let s = shop(&db, "shop-a").await;
    let (app, _) = router(db.clone());
    let owner = login(&app, "shop-a", OWNER_PHONE, Uuid::now_v7()).await;
    let agent = login(&app, "shop-a", AGENT_PHONE, Uuid::now_v7()).await;
    let cashier = login(&app, "shop-a", CASHIER_PHONE, Uuid::now_v7()).await;
    let c = Uuid::now_v7();
    push(&app, &owner.access_token, &[customer(c, Some(s.agent))]).await;
    push(
        &app,
        &agent.access_token,
        &[item(
            "payment",
            json!({ "payment_id": Uuid::now_v7(), "customer_id": c, "amount": 5_000 }),
        )],
    )
    .await;

    let handover = |counted: i64| {
        item(
            "agent_handover",
            json!({ "handover_id": Uuid::now_v7(), "agent_id": s.agent, "counted": counted }),
        )
    };
    let r = push(&app, &cashier.access_token, &[handover(5_000)]).await;
    assert_eq!(statuses(&r), ["rejected"]);
    let r = push(
        &app,
        &owner.access_token,
        &[handover(6_000), handover(4_900)],
    )
    .await;
    assert_eq!(statuses(&r), ["rejected", "applied"]);
    assert_eq!(
        r.results[0].reason.as_deref(),
        Some("counted cash is more than the agent collected")
    );

    assert_eq!(bal(&db, s.tenant, Account::AgentCash(s.agent)).await, 0);
    assert_eq!(bal(&db, s.tenant, Account::Cash).await, 4_900);
    assert_eq!(bal(&db, s.tenant, Account::CashShortage).await, 100);
    let r = push(&app, &owner.access_token, &[handover(1)]).await;
    assert_eq!(
        r.results[0].reason.as_deref(),
        Some("agent is not holding any cash")
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn expenses_day_close_and_day_report(db: PgPool) {
    let s = shop(&db, "shop-a").await;
    let (app, _) = router(db.clone());
    let cashier = login(&app, "shop-a", CASHIER_PHONE, Uuid::now_v7()).await;
    let owner = login(&app, "shop-a", OWNER_PHONE, Uuid::now_v7()).await;
    let prefix = cashier.device.bill_prefix.clone();
    let c = Uuid::now_v7();
    let bill = item(
        "bill",
        json!({
            "bill_id": Uuid::now_v7(), "number": format!("{prefix}-000001"), "customer_id": c,
            "lines": [{ "product_id": null, "description": "Lock", "quantity": 2, "unit": "pc", "unit_factor": 1, "unit_price": 10_000 }],
            "discount": 0, "paid_now": 15_000,
        }),
    );
    let expense = |amount: i64, category: &str| {
        item(
            "expense",
            json!({ "expense_id": Uuid::now_v7(), "category": category, "amount": amount, "note": null }),
        )
    };
    let r = push(
        &app,
        &cashier.access_token,
        &[
            customer(c, None),
            bill,
            expense(500, "Tea"),
            expense(300, "Tea"),
            expense(0, "Tea"),
        ],
    )
    .await;
    assert_eq!(
        statuses(&r),
        ["applied", "applied", "applied", "applied", "rejected"]
    );
    assert_eq!(bal(&db, s.tenant, Account::Cash).await, 14_200);
    let categories: i64 = sqlx::query_scalar("SELECT count(*) FROM expense_categories")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(categories, 1);

    let close = |counted: i64| {
        item(
            "day_close",
            json!({ "close_id": Uuid::now_v7(), "business_date": "2027-01-15", "counted_cash": counted, "note": null }),
        )
    };
    let r = push(&app, &cashier.access_token, &[close(14_000), close(14_200)]).await;
    assert_eq!(statuses(&r), ["rejected", "applied"]);
    assert_eq!(
        r.results[0].reason.as_deref(),
        Some("a cash difference needs a manager or owner")
    );
    let r = push(&app, &owner.access_token, &[close(14_000)]).await;
    assert_eq!(statuses(&r), ["applied"]);
    assert_eq!(bal(&db, s.tenant, Account::Cash).await, 14_000);
    assert_eq!(bal(&db, s.tenant, Account::CashShortage).await, 200);

    let (status, report) = call(
        &app,
        Method::GET,
        "/v1/reports/day?date=2027-01-15",
        Some(&owner.access_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{report}");
    let t = &report["totals"];
    assert_eq!(t["sales"], 20_000);
    assert_eq!(t["credit_given"], 5_000);
    assert_eq!(t["expenses"], 800);
    assert_eq!(t["cash_movement"], 14_000);
    assert_eq!(report["cash_balance"], 14_000);
    assert_eq!(report["closings"].as_array().unwrap().len(), 2);

    let (status, _) = call(
        &app,
        Method::GET,
        "/v1/reports/dashboard",
        Some(&cashier.access_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, dash) = call(
        &app,
        Method::GET,
        "/v1/reports/dashboard",
        Some(&owner.access_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{dash}");
    assert_eq!(dash["receivable"], 5_000);
    assert_eq!(dash["customers_owing"], 1);
    assert_eq!(dash["cash_in_drawer"], 14_000);

    let mut conn = db.acquire().await.unwrap();
    assert_eq!(balance_mismatches(&mut conn).await.unwrap(), 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn promises_are_tracked_as_kept_broken_or_upcoming(db: PgPool) {
    let s = shop(&db, "shop-a").await;
    let (app, _) = router(db.clone());
    let owner = login(&app, "shop-a", OWNER_PHONE, Uuid::now_v7()).await;
    let agent = login(&app, "shop-a", AGENT_PHONE, Uuid::now_v7()).await;
    let (kept, broken, upcoming) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    push(
        &app,
        &owner.access_token,
        &[
            customer(kept, Some(s.agent)),
            customer(broken, Some(s.agent)),
            customer(upcoming, Some(s.agent)),
        ],
    )
    .await;
    let promise = |c: Uuid, date: &str| {
        item(
            "visit",
            json!({
                "visit_id": Uuid::now_v7(), "customer_id": c, "outcome": "promise",
                "promise_date": date, "promise_amount": 1_000, "note": null,
                "latitude_e6": null, "longitude_e6": null, "accuracy_m": null,
            }),
        )
    };
    let today: time::Date = sqlx::query_scalar("SELECT (now() AT TIME ZONE 'Asia/Karachi')::date")
        .fetch_one(&db)
        .await
        .unwrap();
    let past = (today - time::Duration::days(2)).to_string();
    let future = (today + time::Duration::days(3)).to_string();
    // Visits are stamped "occurred_at 2027-01-15"; payments after that count.
    push(
        &app,
        &agent.access_token,
        &[
            promise(kept, &past),
            promise(broken, &past),
            promise(upcoming, &future),
            item(
                "payment",
                json!({ "payment_id": Uuid::now_v7(), "customer_id": kept, "amount": 1_000 }),
            ),
        ],
    )
    .await;
    let (status, list) = call(
        &app,
        Method::GET,
        "/v1/reports/promises",
        Some(&agent.access_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{list}");
    let by_customer = |c: Uuid| {
        list.as_array()
            .unwrap()
            .iter()
            .find(|p| p["customer_id"] == json!(c))
            .unwrap()["status"]
            .clone()
    };
    assert_eq!(by_customer(kept), "kept");
    assert_eq!(by_customer(broken), "broken");
    assert_eq!(by_customer(upcoming), "upcoming");
}

#[sqlx::test(migrations = "./migrations")]
async fn settings_control_the_cashier_discount_limit(db: PgPool) {
    shop(&db, "shop-a").await;
    let (app, _) = router(db.clone());
    let owner = login(&app, "shop-a", OWNER_PHONE, Uuid::now_v7()).await;
    let cashier = login(&app, "shop-a", CASHIER_PHONE, Uuid::now_v7()).await;
    let update = json!({ "cashier_discount_bps": 1000, "receipt_header": "Ali Hardware\nSaddar", "receipt_footer": "Shukriya", "receipt_width": 42 });

    let (status, _) = call(
        &app,
        Method::PUT,
        "/v1/settings",
        Some(&cashier.access_token),
        Some(update.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, body) = call(
        &app,
        Method::PUT,
        "/v1/settings",
        Some(&owner.access_token),
        Some(update),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, read) = call(
        &app,
        Method::GET,
        "/v1/settings",
        Some(&cashier.access_token),
        None,
    )
    .await;
    assert_eq!(read["receipt_footer"], "Shukriya");
    assert_eq!(read["cashier_discount_bps"], 1000);
    let (status, _) = call(&app, Method::PUT, "/v1/settings", Some(&owner.access_token),
        Some(json!({ "cashier_discount_bps": 1000, "receipt_header": "", "receipt_footer": "", "receipt_width": 50 }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // 8% discount is now within the cashier's 10% limit.
    let c = Uuid::now_v7();
    let prefix = cashier.device.bill_prefix.clone();
    let r = push(&app, &cashier.access_token, &[
        customer(c, None),
        item("bill", json!({
            "bill_id": Uuid::now_v7(), "number": format!("{prefix}-000001"), "customer_id": c,
            "lines": [{ "product_id": null, "description": "Lock", "quantity": 1, "unit": "pc", "unit_factor": 1, "unit_price": 10_000 }],
            "discount": 800, "paid_now": 0,
        })),
    ])
    .await;
    assert_eq!(statuses(&r), ["applied", "applied"]);
}

#[sqlx::test(migrations = "./migrations")]
async fn customer_import_dry_run_commit_and_rerun(db: PgPool) {
    let tenant = admin::create_shop(
        &db,
        "Import-Shop",
        "Import Shop",
        "Owner",
        "03000000001",
        "owner password 1",
    )
    .await
    .unwrap();
    assert!(
        admin::create_shop(
            &db,
            "import-shop",
            "Again",
            "Owner",
            "03000000002",
            "owner password 1"
        )
        .await
        .is_err()
    );
    let csv = "name,phone,cnic,area,address,opening_balance\n\
               \"Raza, Ali\",03001234567,,Saddar,,\"1,500\"\n\
               Ayesha,03111234567,,Gulberg,,-200.50\n\
               Bilal,03221234567,,Johar,,0\n";

    let dry = admin::import_customers(&db, "import-shop", csv, false)
        .await
        .unwrap();
    assert_eq!(dry.rows, 3);
    assert_eq!(dry.total_owed, 150_000);
    assert_eq!(dry.total_advances, 20_050);
    assert!(!dry.committed);
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM customers")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(count, 0);

    let done = admin::import_customers(&db, "import-shop", csv, true)
        .await
        .unwrap();
    assert!(done.committed, "{done:?}");
    assert_eq!(done.applied, 5); // 3 customers + 2 non-zero balances
    let again = admin::import_customers(&db, "import-shop", csv, true)
        .await
        .unwrap();
    assert_eq!(again.applied, 0);
    assert_eq!(again.duplicates, 5);

    // Ledger totals reconcile with the file, and nothing landed in sales.
    let owed: i64 = sqlx::query_scalar(
        "SELECT coalesce(sum(balance) FILTER (WHERE balance > 0), 0)::bigint FROM account_balances
          WHERE tenant_id = $1 AND account_kind = 'customer_receivable'",
    )
    .bind(tenant)
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(owed, 150_000);
    assert_eq!(bal(&db, tenant, Account::Sales).await, 0);
    assert_eq!(
        bal(&db, tenant, Account::OpeningEquity).await,
        -(150_000 - 20_050)
    );

    // A file with a bad row writes nothing.
    let bad = admin::import_customers(&db, "import-shop", "name,opening_balance\nX,abc\n", true)
        .await
        .unwrap();
    assert!(!bad.committed);
    assert_eq!(bad.errors.len(), 1);
}
