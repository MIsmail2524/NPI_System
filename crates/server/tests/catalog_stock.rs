//! Real-data adjustments: catalog, stock, suppliers and purchases, bank
//! payments, walk-in buyers, customer numbers and credit rules.
#![allow(clippy::unwrap_used)]

mod common;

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

fn product(id: Uuid, code: &str, price: i64) -> Value {
    item(
        "product_upsert",
        json!({
            "id": id, "name": format!("Item {code}"), "code": code, "barcodes": [format!("896{code}")],
            "category": "Hardware", "base_unit": "pc", "retail_price": price, "wholesale_price": null,
            "cost_price": price / 2, "pack_units": [{ "name": "dz", "factor": 12, "price": null }],
        }),
    )
}

async fn stock(db: &PgPool, product: Uuid) -> i64 {
    sqlx::query_scalar(
        "SELECT coalesce((SELECT quantity FROM stock_balances WHERE product_id = $1), 0)",
    )
    .bind(product)
    .fetch_one(db)
    .await
    .unwrap()
}

async fn bal(db: &PgPool, tenant: Uuid, account: Account) -> i64 {
    let mut tx = retailos_server::db::begin_tenant(db, tenant).await.unwrap();
    balance(&mut tx, tenant, account).await.unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn catalog_purchases_sales_and_stock(db: PgPool) {
    let s = shop(&db, "shop-a").await;
    let (app, _) = router(db.clone());
    let owner = login(&app, "shop-a", OWNER_PHONE, Uuid::now_v7()).await;
    let cashier = login(&app, "shop-a", CASHIER_PHONE, Uuid::now_v7()).await;
    let (hinge, lock, supplier) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());

    // Only managers/owners maintain the catalog.
    let r = push(
        &app,
        &cashier.access_token,
        &[product(hinge, "1001", 1_500)],
    )
    .await;
    assert_eq!(statuses(&r), ["rejected"]);
    let r = push(&app, &owner.access_token, &[
        product(hinge, "1001", 1_500),
        product(lock, "1002", 9_000),
        item("supplier_upsert", json!({ "id": supplier, "name": "Karachi Traders", "phone": "021-3456 7890", "address": null })),
        // 5 dozen hinges at Rs 100/dozen and 10 locks at Rs 50; Rs 300 cash, Rs 200 by bank.
        item("purchase", json!({
            "purchase_id": Uuid::now_v7(), "supplier_id": supplier, "invoice_no": "KT-77",
            "lines": [
                { "product_id": hinge, "quantity": 5, "unit_factor": 12, "unit_cost": 10_000 },
                { "product_id": lock, "quantity": 10, "unit_cost": 5_000 },
            ],
            "paid_cash": 30_000, "paid_bank": 20_000,
        })),
    ])
    .await;
    assert_eq!(statuses(&r), ["applied", "applied", "applied", "applied"]);
    assert_eq!(stock(&db, hinge).await, 60);
    assert_eq!(stock(&db, lock).await, 10);
    assert_eq!(bal(&db, s.tenant, Account::Purchases).await, 100_000);
    assert_eq!(
        bal(&db, s.tenant, Account::SupplierPayable(supplier)).await,
        -50_000
    );

    // A walk-in buys 2 dozen hinges and a lock, paying cash and card.
    let prefix = cashier.device.bill_prefix.clone();
    let r = push(&app, &cashier.access_token, &[item("bill", json!({
        "bill_id": Uuid::now_v7(), "number": format!("{prefix}-000001"), "customer_id": null,
        "lines": [
            { "product_id": hinge, "description": "Item 1001", "quantity": 2, "unit": "dz", "unit_factor": 12, "unit_price": 18_000 },
            { "product_id": lock, "description": "Item 1002", "quantity": 1, "unit": "pc", "unit_factor": 1, "unit_price": 9_000 },
            { "product_id": null, "description": "Cutting service", "quantity": 1, "unit": "job", "unit_factor": 1, "unit_price": 1_000 },
        ],
        "discount": 0, "paid_now": 20_000, "paid_bank": 26_000,
        "walk_in_name": "Bilal", "walk_in_phone": "0333-1234567",
    }))])
    .await;
    assert_eq!(statuses(&r), ["applied"], "{:?}", r.results);
    assert_eq!(stock(&db, hinge).await, 36);
    assert_eq!(stock(&db, lock).await, 9);
    assert_eq!(bal(&db, s.tenant, Account::Bank).await, 26_000 - 20_000);
    let (name, phone): (String, String) =
        sqlx::query_as("SELECT walk_in_name, walk_in_phone FROM bills")
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!((name.as_str(), phone.as_str()), ("Bilal", "03331234567"));

    // Supplier payment by bank; damage write-off of stock.
    let r = push(&app, &owner.access_token, &[
        item("supplier_payment", json!({ "payment_id": Uuid::now_v7(), "supplier_id": supplier, "amount": 40_000, "method": "bank" })),
        item("stock_adjustment", json!({ "adjustment_id": Uuid::now_v7(), "product_id": lock, "quantity": -1, "reason": "damage", "note": "Broken key" })),
        item("stock_adjustment", json!({ "adjustment_id": Uuid::now_v7(), "product_id": lock, "quantity": 0, "reason": "damage", "note": null })),
    ])
    .await;
    assert_eq!(statuses(&r), ["applied", "applied", "rejected"]);
    assert_eq!(
        bal(&db, s.tenant, Account::SupplierPayable(supplier)).await,
        -10_000
    );
    assert_eq!(stock(&db, lock).await, 8);

    // Stock ledger: cache equals movements; movements are append-only.
    let mismatches: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM stock_balances b
          WHERE b.quantity <> (SELECT sum(quantity) FROM stock_movements m WHERE m.product_id = b.product_id)",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(mismatches, 0);
    let err = sqlx::query("UPDATE stock_movements SET quantity = 1")
        .execute(&db)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("append-only"), "{err}");
    let mut conn = db.acquire().await.unwrap();
    assert_eq!(balance_mismatches(&mut conn).await.unwrap(), 0);

    // Other devices receive the catalog.
    let (_, body) = call(
        &app,
        Method::GET,
        "/v1/sync/pull?since=0",
        Some(&cashier.access_token),
        None,
    )
    .await;
    let pulled: PullResponse = serde_json::from_value(body).unwrap();
    assert!(
        pulled
            .changes
            .iter()
            .any(|c| c.entity == "product" && c.entity_id == hinge)
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn credit_rules_and_bank_payments(db: PgPool) {
    let s = shop(&db, "shop-a").await;
    let (app, _) = router(db.clone());
    let owner = login(&app, "shop-a", OWNER_PHONE, Uuid::now_v7()).await;
    let cashier = login(&app, "shop-a", CASHIER_PHONE, Uuid::now_v7()).await;
    let (no_credit, limited) = (Uuid::now_v7(), Uuid::now_v7());
    push(&app, &owner.access_token, &[
        item("customer_upsert", json!({ "id": no_credit, "name": "Cash only", "code": "M-0007", "allow_credit": false })),
        item("customer_upsert", json!({ "id": limited, "name": "Limited", "code": "M-0008", "phone": "0300 111 2222", "phone2": "042-35123456", "city": "Lahore" })),
    ])
    .await;
    sqlx::query("UPDATE customers SET credit_limit = 10000 WHERE id = $1")
        .bind(limited)
        .execute(&db)
        .await
        .unwrap();
    let prefix = cashier.device.bill_prefix.clone();
    let bill = |n: u32, customer: Uuid, price: i64, paid: i64| {
        item(
            "bill",
            json!({
                "bill_id": Uuid::now_v7(), "number": format!("{prefix}-{n:06}"), "customer_id": customer,
                "lines": [{ "product_id": null, "description": "Goods", "quantity": 1, "unit": "pc", "unit_factor": 1, "unit_price": price }],
                "discount": 0, "paid_now": paid,
            }),
        )
    };
    let r = push(
        &app,
        &cashier.access_token,
        &[
            bill(1, no_credit, 5_000, 0),     // no credit allowed
            bill(2, no_credit, 5_000, 5_000), // fully paid: fine
            bill(3, limited, 8_000, 0),       // within 10,000
            bill(4, limited, 3_000, 0),       // would make 11,000
        ],
    )
    .await;
    assert_eq!(statuses(&r), ["rejected", "applied", "applied", "rejected"]);
    assert!(
        r.results[0]
            .reason
            .as_deref()
            .unwrap()
            .contains("credit is not allowed")
    );
    assert!(
        r.results[3]
            .reason
            .as_deref()
            .unwrap()
            .contains("credit limit")
    );

    // The owner may override; the customer pays part by bank.
    let owner_prefix = owner.device.bill_prefix.clone();
    let r = push(&app, &owner.access_token, &[
        item("bill", json!({
            "bill_id": Uuid::now_v7(), "number": format!("{owner_prefix}-000001"), "customer_id": limited,
            "lines": [{ "product_id": null, "description": "Goods", "quantity": 1, "unit": "pc", "unit_factor": 1, "unit_price": 3_000 }],
            "discount": 0, "paid_now": 0,
        })),
        item("payment", json!({ "payment_id": Uuid::now_v7(), "customer_id": limited, "amount": 4_000, "method": "bank" })),
    ])
    .await;
    assert_eq!(statuses(&r), ["applied", "applied"]);
    assert_eq!(
        bal(&db, s.tenant, Account::CustomerReceivable(limited)).await,
        7_000
    );
    assert_eq!(bal(&db, s.tenant, Account::Bank).await, 4_000);

    // Customer number, cleaned phones; an older client's update keeps them.
    let (code, phone, phone2): (String, String, String) =
        sqlx::query_as("SELECT code, phone, phone2 FROM customers WHERE id = $1")
            .bind(limited)
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(
        (code.as_str(), phone.as_str(), phone2.as_str()),
        ("M-0008", "03001112222", "04235123456")
    );
    push(
        &app,
        &owner.access_token,
        &[item(
            "customer_upsert",
            json!({ "id": limited, "name": "Limited (renamed)" }),
        )],
    )
    .await;
    let code: String = sqlx::query_scalar("SELECT code FROM customers WHERE id = $1")
        .bind(limited)
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(code, "M-0008");
}
