//! Quotations and special orders: totals worked out by the server, steps,
//! WhatsApp messages, roles and shop isolation.
#![allow(clippy::unwrap_used)]

mod common;

use axum::http::{Method, StatusCode};
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

async fn templates_sent(app: &axum::Router, owner: &str) -> Vec<String> {
    let (status, body) = call(app, Method::GET, "/v1/notifications", Some(owner), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body.as_array()
        .unwrap()
        .iter()
        .map(|m| m["template"].as_str().unwrap().to_owned())
        .collect()
}

fn quote(id: Uuid) -> Value {
    json!({
        "id": id,
        "party_name": "Rashid Builders",
        "party_phone": "0300 1234567",
        "valid_days": 7,
        "note": "Site: Satellite Town",
        "lines": [
            { "description": "Door hinge 4 inch", "quantity": 24, "unit": "pc", "unit_price": 15_000, "discount": 0 },
            { "description": "Cement bag", "quantity": 10, "unit": "bag", "unit_price": 140_000, "discount": 20_000 }
        ]
    })
}

#[sqlx::test(migrations = "./migrations")]
async fn quotations_total_step_and_message(db: PgPool) {
    shop(&db, "shop-a").await;
    let (app, _) = router(db.clone());
    let owner = login(&app, "shop-a", OWNER_PHONE, Uuid::now_v7())
        .await
        .access_token;
    let cashier = login(&app, "shop-a", CASHIER_PHONE, Uuid::now_v7())
        .await
        .access_token;
    let agent = login(&app, "shop-a", AGENT_PHONE, Uuid::now_v7())
        .await
        .access_token;

    let ledger_before: i64 = sqlx::query_scalar("SELECT count(*) FROM journal_entries")
        .fetch_one(&db)
        .await
        .unwrap();

    // The server works out the lines: 24 × 150 + (10 × 1,400 − 200).
    let id = Uuid::now_v7();
    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/quotations",
        Some(&cashier),
        Some(quote(id)),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["number"], 1);
    assert_eq!(body["total"], 360_000 + 1_400_000 - 20_000);

    // Sending it again (a retry) does not make a second quotation.
    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/quotations",
        Some(&cashier),
        Some(quote(id)),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["number"], 1);

    let (_, list) = call(&app, Method::GET, "/v1/quotations", Some(&owner), None).await;
    let q = &list.as_array().unwrap()[0];
    assert_eq!(q["party_phone"], "03001234567");
    assert_eq!(q["status"], "open");
    assert_eq!(q["lines"].as_array().unwrap().len(), 2);
    assert_eq!(q["lines"][1]["amount"], 1_380_000);

    // A discount bigger than the line, no lines, or a bad validity are refused.
    let mut bad = quote(Uuid::now_v7());
    bad["lines"][0]["discount"] = json!(400_000);
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/quotations",
        Some(&owner),
        Some(bad),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let mut empty = quote(Uuid::now_v7());
    empty["lines"] = json!([]);
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/quotations",
        Some(&owner),
        Some(empty),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let mut long = quote(Uuid::now_v7());
    long["valid_days"] = json!(365);
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/quotations",
        Some(&owner),
        Some(long),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Recovery agents do not make quotations.
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/quotations",
        Some(&agent),
        Some(quote(Uuid::now_v7())),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = call(&app, Method::GET, "/v1/quotations", Some(&agent), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // WhatsApp the quotation once.
    let send = format!("/v1/quotations/{id}/send");
    let (status, body) = call(&app, Method::POST, &send, Some(&cashier), None).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    let (status, _) = call(&app, Method::POST, &send, Some(&cashier), None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(
        templates_sent(&app, &owner)
            .await
            .contains(&"quotation_sent".to_owned())
    );

    // Steps: accepted → billed (with the bill number); a billed quote stays billed.
    let step = format!("/v1/quotations/{id}/status");
    let (status, _) = call(
        &app,
        Method::POST,
        &step,
        Some(&cashier),
        Some(json!({ "status": "accepted" })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(
        &app,
        Method::POST,
        &step,
        Some(&cashier),
        Some(json!({ "status": "billed", "bill_number": "D01-000045" })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(
        &app,
        Method::POST,
        &step,
        Some(&cashier),
        Some(json!({ "status": "open" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (_, list) = call(
        &app,
        Method::GET,
        "/v1/quotations?status=billed",
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(list[0]["bill_number"], "D01-000045");
    let (_, active) = call(&app, Method::GET, "/v1/quotations", Some(&owner), None).await;
    assert!(active.as_array().unwrap().is_empty());

    // Quotations never touch money: no ledger entries were written.
    let entries: i64 = sqlx::query_scalar("SELECT count(*) FROM journal_entries")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(entries, ledger_before);
}

#[sqlx::test(migrations = "./migrations")]
async fn special_orders_follow_their_steps(db: PgPool) {
    shop(&db, "shop-a").await;
    let (app, _) = router(db.clone());
    let owner = login(&app, "shop-a", OWNER_PHONE, Uuid::now_v7())
        .await
        .access_token;
    let cashier = login(&app, "shop-a", CASHIER_PHONE, Uuid::now_v7())
        .await
        .access_token;

    let id = Uuid::now_v7();
    let body = json!({
        "id": id, "party_name": "Usman Khan", "party_phone": "03019998887",
        "item": "Grohe mixer, chrome", "quantity": 2, "unit": "pc", "quoted_price": 1_850_000,
        "supplier_id": null, "note": "Wants it before Friday"
    });
    let (status, created) = call(
        &app,
        Method::POST,
        "/v1/special-orders",
        Some(&cashier),
        Some(body.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["number"], 1);
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/special-orders",
        Some(&cashier),
        Some(body),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let step = format!("/v1/special-orders/{id}/status");
    // Cannot jump straight to arrived.
    let (status, _) = call(
        &app,
        Method::POST,
        &step,
        Some(&cashier),
        Some(json!({ "status": "arrived" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, body) = call(
        &app,
        Method::POST,
        &step,
        Some(&cashier),
        Some(json!({ "status": "ordered", "expected_on": "2027-01-10" })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (status, _) = call(
        &app,
        Method::POST,
        &step,
        Some(&cashier),
        Some(json!({ "status": "arrived" })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let sent = templates_sent(&app, &owner).await;
    assert!(sent.contains(&"special_order_ordered".to_owned()));
    assert!(sent.contains(&"special_order_arrived".to_owned()));

    let (_, list) = call(&app, Method::GET, "/v1/special-orders", Some(&owner), None).await;
    assert_eq!(list[0]["status"], "arrived");
    assert_eq!(list[0]["expected_on"], "2027-01-10");

    let (status, _) = call(
        &app,
        Method::POST,
        &step,
        Some(&cashier),
        Some(json!({ "status": "collected" })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(
        &app,
        Method::POST,
        &step,
        Some(&cashier),
        Some(json!({ "status": "cancelled" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Missing item or quantity is refused.
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/special-orders",
        Some(&cashier),
        Some(json!({ "id": Uuid::now_v7(), "party_name": "X", "item": " ", "quantity": 0, "unit": "pc" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[sqlx::test(migrations = "./migrations")]
async fn another_shop_cannot_see_or_change_them(db: PgPool) {
    shop(&db, "shop-a").await;
    shop(&db, "shop-b").await;
    let (app, _) = router(db.clone());
    let owner_a = login(&app, "shop-a", OWNER_PHONE, Uuid::now_v7())
        .await
        .access_token;
    let owner_b = login(&app, "shop-b", OWNER_PHONE, Uuid::now_v7())
        .await
        .access_token;

    let q = Uuid::now_v7();
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/quotations",
        Some(&owner_a),
        Some(quote(q)),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let s = Uuid::now_v7();
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/special-orders",
        Some(&owner_a),
        Some(
            json!({ "id": s, "party_name": "Usman", "item": "Mixer", "quantity": 1, "unit": "pc" }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let (_, list) = call(
        &app,
        Method::GET,
        "/v1/quotations?status=all",
        Some(&owner_b),
        None,
    )
    .await;
    assert!(list.as_array().unwrap().is_empty());
    let (_, list) = call(
        &app,
        Method::GET,
        "/v1/special-orders?status=all",
        Some(&owner_b),
        None,
    )
    .await;
    assert!(list.as_array().unwrap().is_empty());

    for path in [
        format!("/v1/quotations/{q}/status"),
        format!("/v1/special-orders/{s}/status"),
    ] {
        let (status, _) = call(
            &app,
            Method::POST,
            &path,
            Some(&owner_b),
            Some(json!({ "status": "cancelled" })),
        )
        .await;
        assert!(
            matches!(status, StatusCode::NOT_FOUND | StatusCode::CONFLICT),
            "{status}"
        );
        let (status, _) = call(
            &app,
            Method::POST,
            &path,
            Some(&owner_b),
            Some(json!({ "status": "accepted" })),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/v1/quotations/{q}/send"),
        Some(&owner_b),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Shop B cannot reuse shop A's id to overwrite it either.
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/quotations",
        Some(&owner_b),
        Some(quote(q)),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (_, list) = call(
        &app,
        Method::GET,
        "/v1/quotations?status=all",
        Some(&owner_a),
        None,
    )
    .await;
    assert_eq!(list[0]["party_name"], "Rashid Builders");
}
