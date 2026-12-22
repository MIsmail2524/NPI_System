//! Production parity: every other test connects as a Postgres superuser,
//! which bypasses row-level security. Production runs as a normal owner
//! role, so here migrations and the full business flow run as one.
#![allow(clippy::unwrap_used)]

mod common;

use axum::http::{Method, StatusCode};
use common::*;
use retailos_server::notify::{Outgoing, SendError, Sender, run_once};
use retailos_server::{AppState, admin, app};
use serde_json::{Value, json};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use uuid::Uuid;

struct AcceptAll;

impl Sender for AcceptAll {
    async fn send(&self, _: &Outgoing) -> Result<String, SendError> {
        Ok(format!("wamid.{}", Uuid::now_v7()))
    }
}

fn item(mutation_type: &str, data: Value) -> Value {
    json!({
        "idempotency_key": Uuid::now_v7(),
        "occurred_at": "2027-01-15T10:00:00Z",
        "mutation": { "type": mutation_type, "data": data },
    })
}

/// Create a non-superuser owner of this test database and connect as it.
async fn owner_pool(admin_pool: &PgPool) -> PgPool {
    let role = format!("retailos_owner_{}", Uuid::now_v7().simple());
    let database: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(admin_pool)
        .await
        .unwrap();
    for sql in [
        format!("CREATE ROLE {role} LOGIN PASSWORD 'owner-password' NOSUPERUSER CREATEROLE NOBYPASSRLS"),
        "DO $$ BEGIN CREATE ROLE retailos_app NOLOGIN; EXCEPTION WHEN duplicate_object OR unique_violation THEN NULL; END $$".to_owned(),
        // On a fresh production cluster the owner creates retailos_app itself and
        // gets this automatically.
        format!("GRANT retailos_app TO {role} WITH ADMIN OPTION"),
        format!("ALTER DATABASE \"{database}\" OWNER TO {role}"),
        format!("ALTER SCHEMA public OWNER TO {role}"),
    ] {
        // Role and database names are generated above, never user input.
        sqlx::query(sqlx::AssertSqlSafe(sql)).execute(admin_pool).await.unwrap();
    }
    let options = admin_pool
        .connect_options()
        .as_ref()
        .clone()
        .username(&role)
        .password("owner-password");
    let owner = PgPoolOptions::new()
        .max_connections(5)
        .connect_with(options)
        .await
        .unwrap();
    let is_super: bool =
        sqlx::query_scalar("SELECT rolsuper FROM pg_roles WHERE rolname = current_user")
            .fetch_one(&owner)
            .await
            .unwrap();
    assert!(!is_super);
    sqlx::migrate!("./migrations").run(&owner).await.unwrap();
    owner
}

#[sqlx::test(migrations = false)]
async fn full_flow_as_a_non_superuser_owner(admin_pool: PgPool) {
    let db = owner_pool(&admin_pool).await;
    let tenant = admin::create_shop(
        &db,
        "prod-shop",
        "Prod Shop",
        "Owner",
        "03000000001",
        PASSWORD,
    )
    .await
    .unwrap();
    admin::create_shop(&db, "other-shop", "Other", "Owner", "03000000001", PASSWORD)
        .await
        .unwrap();
    let router = app(AppState::new(db.clone()));
    let owner = login(&router, "prod-shop", "03000000001", Uuid::now_v7()).await;
    let other = login(&router, "other-shop", "03000000001", Uuid::now_v7()).await;
    let token = owner.access_token.as_str();

    // Money flow through every table with triggers and policies.
    let c = Uuid::now_v7();
    let plan = Uuid::now_v7();
    let prefix = owner.device.bill_prefix.clone();
    let (status, body) = call(&router, Method::POST, "/v1/sync/push", Some(token), Some(json!({ "mutations": [
        item("customer_upsert", json!({ "id": c, "name": "Ali", "phone": "03007778889" })),
        item("bill", json!({
            "bill_id": Uuid::now_v7(), "number": format!("{prefix}-000001"), "customer_id": c,
            "lines": [{ "product_id": null, "description": "Lock", "quantity": 1, "unit": "pc", "unit_factor": 1, "unit_price": 10_000 }],
            "discount": 0, "paid_now": 4_000,
        })),
        item("payment", json!({ "payment_id": Uuid::now_v7(), "customer_id": c, "amount": 1_000 })),
        item("installment_sale", json!({
            "plan_id": plan, "sale_entry_id": Uuid::now_v7(), "customer_id": c,
            "cash_price": 50_000, "markup": { "kind": "percent", "value": 1000 }, "advance": 5_000,
            "installments": 5, "frequency": "weekly", "first_due": "2027-02-01",
        })),
        item("installment_payment", json!({ "plan_id": plan, "payment_id": Uuid::now_v7(), "amount": 10_000 })),
        item("expense", json!({ "expense_id": Uuid::now_v7(), "category": "Tea", "amount": 200, "note": null })),
        item("order", json!({ "order_id": Uuid::now_v7(), "customer_id": c, "note": null,
            "lines": [{ "product_id": null, "description": "Hinge", "quantity": 2, "unit": "dz" }] })),
        item("day_close", json!({ "close_id": Uuid::now_v7(), "business_date": "2027-01-15", "counted_cash": 19_800, "note": null })),
    ] }))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let statuses: Vec<&str> = body["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["status"].as_str().unwrap())
        .collect();
    assert!(statuses.iter().all(|s| *s == "applied"), "{body}");

    // Balance cache matches the ledger and RLS still isolates shops.
    let mut tx = retailos_server::db::begin_tenant(&db, tenant)
        .await
        .unwrap();
    assert_eq!(
        retailos_server::ledger::balance_mismatches(&mut tx)
            .await
            .unwrap(),
        0
    );
    let receivable = retailos_server::ledger::balance(
        &mut tx,
        tenant,
        retailos_core::ledger::Account::CustomerReceivable(c),
    )
    .await
    .unwrap();
    // 6,000 bill − 1,000 + 50,000 financed − 10,000
    assert_eq!(receivable, 45_000);
    tx.commit().await.unwrap();
    let (_, pulled) = call(
        &router,
        Method::GET,
        "/v1/sync/pull",
        Some(&other.access_token),
        None,
    )
    .await;
    assert!(pulled["changes"].as_array().unwrap().is_empty());

    // Reports and append-only protection.
    let (status, report) = call(
        &router,
        Method::GET,
        "/v1/reports/day?date=2027-01-15",
        Some(token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(report["cash_balance"], 19_800);
    // TRUNCATE fires a statement trigger even where row-level security
    // hides every row from a row-level DELETE.
    let err = sqlx::query("TRUNCATE postings CASCADE")
        .execute(&db)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("append-only"), "{err}");

    // Notification worker (owner role, all shops).
    sqlx::query("UPDATE tenant_settings SET whatsapp_phone_number_id = '1234567'")
        .execute(&db)
        .await
        .unwrap();
    let sent = run_once(&db, &AcceptAll, 50).await.unwrap();
    // Two payment receipts and the order confirmation, all to the customer.
    assert_eq!(sent.sent, 3, "{sent:?}");

    // Customer app sign-in.
    let (status, _) = call(
        &router,
        Method::POST,
        "/v1/customer/code",
        None,
        Some(json!({ "shop_code": "prod-shop", "phone": "03007778889" })),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let code: String =
        sqlx::query_scalar("SELECT params->>0 FROM notifications WHERE template = 'login_code'")
            .fetch_one(&db)
            .await
            .unwrap();
    let (status, session) = call(
        &router,
        Method::POST,
        "/v1/customer/login",
        None,
        Some(json!({ "shop_code": "prod-shop", "phone": "03007778889", "code": code })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{session}");
    let (_, statement) = call(
        &router,
        Method::GET,
        "/v1/customer/statement",
        session["access_token"].as_str(),
        None,
    )
    .await;
    assert_eq!(statement["balance"], 45_000);

    // Import as the owner role.
    let report =
        admin::import_customers(&db, "prod-shop", "name,opening_balance\nBilal,500\n", true)
            .await
            .unwrap();
    assert!(report.committed, "{report:?}");
}
