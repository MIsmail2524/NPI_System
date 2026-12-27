//! Phase 6 customer app API: WhatsApp code sign-in, statement, orders and
//! the boundaries that keep customers away from money and other people.
#![allow(clippy::unwrap_used)]

mod common;

use axum::Router;
use axum::http::{Method, StatusCode};
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

const CUSTOMER_PHONE: &str = "0300-7778889";

fn item(mutation_type: &str, data: Value) -> Value {
    json!({
        "idempotency_key": Uuid::now_v7(),
        "occurred_at": "2027-01-15T10:00:00Z",
        "mutation": { "type": mutation_type, "data": data },
    })
}

async fn staff_push(app: &Router, token: &str, items: &[Value]) {
    let (status, body) = call(
        app,
        Method::POST,
        "/v1/sync/push",
        Some(token),
        Some(json!({ "mutations": items })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        body["results"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["status"] == "applied"),
        "{body}"
    );
}

async fn last_code(db: &PgPool) -> String {
    sqlx::query_scalar("SELECT params->>0 FROM notifications WHERE template = 'login_code' ORDER BY created_at DESC LIMIT 1")
        .fetch_one(db)
        .await
        .unwrap()
}

async fn request_code(app: &Router, phone: &str) -> StatusCode {
    call(
        app,
        Method::POST,
        "/v1/customer/code",
        None,
        Some(json!({ "shop_code": "shop-a", "phone": phone })),
    )
    .await
    .0
}

async fn customer_login(app: &Router, phone: &str, code: &str) -> (StatusCode, Value) {
    call(
        app,
        Method::POST,
        "/v1/customer/login",
        None,
        Some(json!({ "shop_code": "shop-a", "phone": phone, "code": code })),
    )
    .await
}

/// Shop with one customer who has a credit bill and an installment plan.
async fn setup(db: &PgPool) -> (Router, String, Uuid) {
    shop(db, "shop-a").await;
    let (app, _) = router(db.clone());
    let cashier = login(&app, "shop-a", CASHIER_PHONE, Uuid::now_v7()).await;
    let c = Uuid::now_v7();
    let prefix = cashier.device.bill_prefix.clone();
    staff_push(&app, &cashier.access_token, &[
        item("customer_upsert", json!({ "id": c, "name": "Ali Raza", "phone": "03007778889" })),
        item("bill", json!({
            "bill_id": Uuid::now_v7(), "number": format!("{prefix}-000001"), "customer_id": c,
            "lines": [{ "product_id": null, "description": "Lock", "quantity": 1, "unit": "pc", "unit_factor": 1, "unit_price": 10_000 }],
            "discount": 0, "paid_now": 4_000,
        })),
        item("installment_sale", json!({
            "plan_id": Uuid::now_v7(), "sale_entry_id": Uuid::now_v7(), "customer_id": c,
            "cash_price": 100_000, "markup": { "kind": "fixed", "value": 20_000 }, "advance": 20_000,
            "installments": 4, "frequency": "monthly", "first_due": "2026-01-31",
        })),
    ])
    .await;
    (app, cashier.access_token, c)
}

async fn signed_in(app: &Router, db: &PgPool) -> String {
    assert_eq!(
        request_code(app, CUSTOMER_PHONE).await,
        StatusCode::ACCEPTED
    );
    let code = last_code(db).await;
    let (status, body) = customer_login(app, "+92 300 7778889", &code).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["name"], "Ali Raza");
    body["access_token"].as_str().unwrap().to_owned()
}

#[sqlx::test(migrations = "./migrations")]
async fn code_sign_in_and_statement(db: PgPool) {
    let (app, _, _) = setup(&db).await;
    let token = signed_in(&app, &db).await;
    let (status, st) = call(
        &app,
        Method::GET,
        "/v1/customer/statement",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{st}");
    // 6,000 on the bill + 100,000 financed on the plan.
    assert_eq!(st["balance"], 106_000);
    assert_eq!(st["entries"].as_array().unwrap().len(), 2);
    let plan = &st["plans"][0];
    assert_eq!(plan["financed"], 100_000);
    assert_eq!(plan["outstanding"], 100_000);
    assert!(
        plan["overdue"].as_i64().unwrap() > 0,
        "first dues are in the past: {plan}"
    );
    assert_eq!(plan["next_due"]["amount"], 25_000);
}

#[sqlx::test(migrations = "./migrations")]
async fn codes_do_not_leak_and_are_limited(db: PgPool) {
    let (app, _, _) = setup(&db).await;
    // Unknown phone and unknown shop look exactly like success.
    assert_eq!(
        request_code(&app, "03001231231").await,
        StatusCode::ACCEPTED
    );
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/customer/code",
        None,
        Some(json!({ "shop_code": "nope", "phone": CUSTOMER_PHONE })),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let codes: i64 = sqlx::query_scalar("SELECT count(*) FROM customer_codes")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(codes, 0);

    // Three codes per 15 minutes.
    for _ in 0..5 {
        assert_eq!(
            request_code(&app, CUSTOMER_PHONE).await,
            StatusCode::ACCEPTED
        );
    }
    let codes: i64 = sqlx::query_scalar("SELECT count(*) FROM customer_codes")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(codes, 3);
    // Older codes still count toward a daily cap: move them back past the
    // 15-minute window, fill the day up to 10, and no more are made.
    sqlx::query("UPDATE customer_codes SET created_at = now() - interval '1 hour'")
        .execute(&db)
        .await
        .unwrap();
    for _ in 0..3 {
        for _ in 0..3 {
            request_code(&app, CUSTOMER_PHONE).await;
        }
        sqlx::query("UPDATE customer_codes SET created_at = now() - interval '1 hour'")
            .execute(&db)
            .await
            .unwrap();
    }
    let day: i64 = sqlx::query_scalar("SELECT count(*) FROM customer_codes")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(day, 10);
    assert_eq!(
        request_code(&app, CUSTOMER_PHONE).await,
        StatusCode::ACCEPTED
    );
    let still: i64 = sqlx::query_scalar("SELECT count(*) FROM customer_codes")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(still, 10);
    // Codes are stored hashed.
    let code = last_code(&db).await;
    let plain: i64 = sqlx::query_scalar("SELECT count(*) FROM customer_codes WHERE position(convert_to($1, 'UTF8') IN code_hash) > 0")
        .bind(&code)
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(plain, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn wrong_codes_are_limited(db: PgPool) {
    let (app, _, _) = setup(&db).await;
    assert_eq!(
        request_code(&app, CUSTOMER_PHONE).await,
        StatusCode::ACCEPTED
    );
    let code = last_code(&db).await;
    let wrong = if code == "000000" { "111111" } else { "000000" };
    for _ in 0..5 {
        let (status, body) = customer_login(&app, CUSTOMER_PHONE, wrong).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["error"], "invalid_credentials");
    }
    // The right code no longer works after five wrong tries.
    assert_eq!(
        customer_login(&app, CUSTOMER_PHONE, &code).await.0,
        StatusCode::UNAUTHORIZED
    );
    // A code works only once.
    assert_eq!(
        request_code(&app, CUSTOMER_PHONE).await,
        StatusCode::ACCEPTED
    );
    let fresh = last_code(&db).await;
    assert_eq!(
        customer_login(&app, CUSTOMER_PHONE, &fresh).await.0,
        StatusCode::OK
    );
    assert_eq!(
        customer_login(&app, CUSTOMER_PHONE, &fresh).await.0,
        StatusCode::UNAUTHORIZED
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn customers_place_orders_and_never_reach_staff_apis(db: PgPool) {
    let (app, staff, _) = setup(&db).await;
    let token = signed_in(&app, &db).await;
    let order_id = Uuid::now_v7();
    let order = json!({
        "order_id": order_id, "note": null,
        "lines": [{ "product_id": null, "description": "Padlock", "quantity": 3, "unit": "pc" }],
    });
    for _ in 0..2 {
        let (status, body) = call(
            &app,
            Method::POST,
            "/v1/customer/orders",
            Some(&token),
            Some(order.clone()),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }
    let (_, mine) = call(&app, Method::GET, "/v1/customer/orders", Some(&token), None).await;
    assert_eq!(mine.as_array().unwrap().len(), 1);
    let (_, queue) = call(&app, Method::GET, "/v1/orders", Some(&staff), None).await;
    assert_eq!(queue[0]["channel"], "customer");
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/customer/orders",
        Some(&token),
        Some(json!({ "order_id": Uuid::now_v7(), "note": null, "lines": [] })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // A customer token is worthless on staff endpoints.
    for path in [
        "/v1/me",
        "/v1/sync/pull",
        "/v1/reports/promises",
        "/v1/settings",
    ] {
        let (status, _) = call(&app, Method::GET, path, Some(&token), None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{path}");
    }
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/sync/push",
        Some(&token),
        Some(json!({ "mutations": [] })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // And a staff token is worthless on the customer API.
    let (status, _) = call(
        &app,
        Method::GET,
        "/v1/customer/statement",
        Some(&staff),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/customer/logout",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(
        &app,
        Method::GET,
        "/v1/customer/statement",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrations = "./migrations")]
async fn shared_phone_numbers_cannot_sign_in(db: PgPool) {
    let (app, staff, _) = setup(&db).await;
    staff_push(
        &app,
        &staff,
        &[item(
            "customer_upsert",
            json!({
                "id": Uuid::now_v7(), "name": "Brother", "phone": "0300 7778889",
            }),
        )],
    )
    .await;
    assert_eq!(
        request_code(&app, CUSTOMER_PHONE).await,
        StatusCode::ACCEPTED
    );
    let codes: i64 = sqlx::query_scalar("SELECT count(*) FROM customer_codes")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(codes, 0);
}
