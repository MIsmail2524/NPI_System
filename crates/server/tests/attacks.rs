//! Attacks that must fail: password spraying, overwriting another shop's
//! records by reusing their ids, reading another shop's data through the
//! newer endpoints, absurd amounts, malformed or oversized requests, and
//! injection text. Each test is the attack plus the safe outcome.
#![allow(clippy::unwrap_used)]

mod common;

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use common::*;
use http_body_util::BodyExt;
use retailos_server::ratelimit::RateLimiter;
use retailos_server::sync::PushResponse;
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

fn item(mutation_type: &str, data: Value) -> Value {
    json!({
        "idempotency_key": Uuid::now_v7(),
        "occurred_at": "2027-01-15T10:00:00Z",
        "mutation": { "type": mutation_type, "data": data },
    })
}

async fn push(app: &Router, token: &str, items: &[Value]) -> Vec<String> {
    let (status, body) = call(
        app,
        Method::POST,
        "/v1/sync/push",
        Some(token),
        Some(json!({ "mutations": items })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let r: PushResponse = serde_json::from_value(body).unwrap();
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

async fn raw(app: &Router, req: Request<Body>) -> (StatusCode, Value) {
    let response = app.clone().oneshot(req).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

fn login_from(ip_header: &str, phone: &str) -> Request<Body> {
    Request::builder()
        .method(Method::POST)
        .uri("/v1/auth/login")
        .header(header::CONTENT_TYPE, "application/json")
        .header("x-forwarded-for", ip_header)
        .body(Body::from(
            json!({ "shop_code": "shop-a", "phone": phone, "password": "guess-123456",
                    "device_id": Uuid::now_v7(), "device_name": "attacker" })
            .to_string(),
        ))
        .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn password_spraying_from_one_address_is_slowed_down(db: PgPool) {
    shop(&db, "shop-a").await;
    let mut state = retailos_server::AppState::new(db);
    state.auth_limit = Arc::new(RateLimiter::new(5));
    state.trust_proxy = true;
    let app = retailos_server::app(state);

    // One password tried against many accounts from the same address.
    let mut statuses = Vec::new();
    for n in 0..7 {
        let (status, _) = raw(&app, login_from("203.0.113.9", &format!("030000001{n:02}"))).await;
        statuses.push(status);
    }
    assert!(statuses[..5].iter().all(|s| *s == StatusCode::UNAUTHORIZED));
    assert_eq!(statuses[5], StatusCode::TOO_MANY_REQUESTS);
    // Faking extra addresses in front of the real one does not help: the
    // proxy's own (last) entry is the one counted.
    let (status, body) = raw(&app, login_from("198.51.100.1, 203.0.113.9", "03000000999")).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(body["error"], "too_many_requests");
    // Another shop computer is not affected.
    let (status, _) = raw(&app, login_from("192.0.2.44", OWNER_PHONE)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrations = "./migrations")]
async fn reusing_another_shops_ids_cannot_overwrite_their_records(db: PgPool) {
    shop(&db, "shop-a").await;
    shop(&db, "shop-b").await;
    let (app, _) = router(db.clone());
    let a = login(&app, "shop-a", OWNER_PHONE, Uuid::now_v7())
        .await
        .access_token;
    let b = login(&app, "shop-b", OWNER_PHONE, Uuid::now_v7())
        .await
        .access_token;
    let (customer, product) = (Uuid::now_v7(), Uuid::now_v7());
    let product_data = |name: &str| {
        json!({ "id": product, "name": name, "code": null, "barcodes": [], "category": null, "base_unit": "pc",
                "retail_price": 1000, "wholesale_price": null, "cost_price": null, "pack_units": [] })
    };
    assert_eq!(
        push(
            &app,
            &a,
            &[
                item(
                    "customer_upsert",
                    json!({ "id": customer, "name": "Ali Raza" })
                ),
                item("product_upsert", product_data("Door hinge")),
            ],
        )
        .await,
        ["applied", "applied"]
    );

    // Shop B learns the ids and sends records with them.
    let r = push(
        &app,
        &b,
        &[
            item(
                "customer_upsert",
                json!({ "id": customer, "name": "Hacked" }),
            ),
            item("product_upsert", product_data("Hacked")),
        ],
    )
    .await;
    assert_eq!(r, ["rejected", "rejected"]);
    let name: String = sqlx::query_scalar("SELECT name FROM customers WHERE id = $1")
        .bind(customer)
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(name, "Ali Raza");
    let product_name: String = sqlx::query_scalar("SELECT name FROM products WHERE id = $1")
        .bind(product)
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(product_name, "Door hinge");
}

#[sqlx::test(migrations = "./migrations")]
async fn another_shops_records_are_invisible_on_newer_endpoints(db: PgPool) {
    shop(&db, "shop-a").await;
    shop(&db, "shop-b").await;
    let (app, _) = router(db.clone());
    let a = login(&app, "shop-a", OWNER_PHONE, Uuid::now_v7())
        .await
        .access_token;
    let b = login(&app, "shop-b", OWNER_PHONE, Uuid::now_v7())
        .await
        .access_token;
    let (customer, task) = (Uuid::now_v7(), Uuid::now_v7());
    push(
        &app,
        &a,
        &[item(
            "customer_upsert",
            json!({ "id": customer, "name": "Ali Raza" }),
        )],
    )
    .await;
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/tasks",
        Some(&a),
        Some(json!({ "id": task, "title": "Call Ali", "due_date": "2027-01-20", "customer_id": customer, "assigned_to": null })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let path = format!("/v1/customers/{customer}/recovery");
    assert_eq!(
        call(&app, Method::GET, &path, Some(&b), None).await.0,
        StatusCode::NOT_FOUND
    );
    let (status, _) = call(
        &app,
        Method::PUT,
        &path,
        Some(&b),
        Some(json!({ "frequency": "daily", "amount": null, "anchor": null, "marketing_opt_in": true })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let done = format!("/v1/tasks/{task}/done");
    assert_eq!(
        call(&app, Method::POST, &done, Some(&b), None).await.0,
        StatusCode::NOT_FOUND
    );
    let (_, tasks) = call(&app, Method::GET, "/v1/tasks", Some(&b), None).await;
    assert_eq!(tasks.as_array().unwrap().len(), 0);
    // A task in shop B cannot point at shop A's customer.
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/tasks",
        Some(&b),
        Some(json!({ "id": Uuid::now_v7(), "title": "x", "due_date": "2027-01-20", "customer_id": customer, "assigned_to": null })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (_, register) = call(&app, Method::GET, "/v1/stock/movements", Some(&b), None).await;
    assert_eq!(register.as_array().unwrap().len(), 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn absurd_amounts_are_refused_without_crashing(db: PgPool) {
    let s = shop(&db, "shop-a").await;
    let (app, _) = router(db.clone());
    let owner = login(&app, "shop-a", OWNER_PHONE, Uuid::now_v7()).await;
    let token = owner.access_token.as_str();
    let c = Uuid::now_v7();
    push(
        &app,
        token,
        &[item(
            "customer_upsert",
            json!({ "id": c, "name": "Ali", "assigned_agent_id": s.agent }),
        )],
    )
    .await;
    let pay = |amount: i64| {
        item(
            "payment",
            json!({ "payment_id": Uuid::now_v7(), "customer_id": c, "amount": amount }),
        )
    };
    let bill = |qty: i64, price: i64| {
        item(
            "bill",
            json!({
                "bill_id": Uuid::now_v7(), "number": format!("{}-0000{}", owner.device.bill_prefix, qty.rem_euclid(90) + 10),
                "customer_id": c, "discount": 0, "paid_now": 0,
                "lines": [{ "product_id": null, "description": "x", "quantity": qty, "unit": "pc", "unit_factor": 1, "unit_price": price }],
            }),
        )
    };
    let r = push(
        &app,
        token,
        &[
            pay(0),
            pay(-5_000),
            pay(i64::MAX),
            bill(i64::MAX, i64::MAX),
            bill(-3, 1000),
            bill(2, -1000),
        ],
    )
    .await;
    assert!(r.iter().all(|s| s == "rejected"), "{r:?}");
    // The books are untouched and still balance.
    let entries: i64 = sqlx::query_scalar("SELECT count(*) FROM journal_entries")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(entries, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn malformed_and_oversized_requests_are_refused_cleanly(db: PgPool) {
    shop(&db, "shop-a").await;
    let (app, _) = router(db.clone());
    let token = login(&app, "shop-a", OWNER_PHONE, Uuid::now_v7())
        .await
        .access_token;
    let post = |body: Body| {
        Request::builder()
            .method(Method::POST)
            .uri("/v1/sync/push")
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(body)
            .unwrap()
    };
    let (status, _) = raw(&app, post(Body::from("{ not json"))).await;
    assert!(status.is_client_error(), "{status}");
    let (status, _) = raw(
        &app,
        post(Body::from(
            json!({ "mutations": [{ "mutation": { "type": "drop_tables" } }] }).to_string(),
        )),
    )
    .await;
    assert!(status.is_client_error(), "{status}");
    let big = format!(
        "{{\"mutations\":[],\"pad\":\"{}\"}}",
        "x".repeat(3 * 1024 * 1024)
    );
    let (status, _) = raw(&app, post(Body::from(big))).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
}

#[sqlx::test(migrations = "./migrations")]
async fn injection_text_is_stored_as_plain_text(db: PgPool) {
    shop(&db, "shop-a").await;
    let (app, _) = router(db.clone());
    let token = login(&app, "shop-a", OWNER_PHONE, Uuid::now_v7())
        .await
        .access_token;
    let nasty = "Robert'); DROP TABLE customers;-- <script>alert(1)</script>";
    let c = Uuid::now_v7();
    assert_eq!(
        push(
            &app,
            &token,
            &[item("customer_upsert", json!({ "id": c, "name": nasty }))]
        )
        .await,
        ["applied"]
    );
    let name: String = sqlx::query_scalar("SELECT name FROM customers WHERE id = $1")
        .bind(c)
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(name, nasty);
    // Search with SQL and full-text operators neither fails nor leaks.
    for q in ["' OR 1=1 --", "\" OR \"\"=\"", "*", "NEAR(a b)"] {
        let (status, _) = call(
            &app,
            Method::GET,
            &format!("/v1/stock/movements?kind={}", urlencode(q)),
            Some(&token),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{q}");
    }
}

fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}
