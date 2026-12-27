//! Urdu names for customers and products: saved through sync, kept when an
//! older app does not send them, cleared when sent empty, length checked.
#![allow(clippy::unwrap_used)]

mod common;

use axum::http::{Method, StatusCode};
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;

fn item(mutation_type: &str, data: Value) -> Value {
    json!({
        "idempotency_key": Uuid::now_v7(),
        "occurred_at": OffsetDateTime::now_utc().format(&Rfc3339).unwrap(),
        "mutation": { "type": mutation_type, "data": data },
    })
}

async fn push(app: &axum::Router, token: &str, it: Value) -> String {
    let (status, body) = call(
        app,
        Method::POST,
        "/v1/sync/push",
        Some(token),
        Some(json!({ "mutations": [it] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["results"][0]["status"].as_str().unwrap().to_owned()
}

fn product(id: Uuid, name_ur: Option<&str>) -> Value {
    let mut p = json!({
        "id": id, "name": "Door hinge", "code": "1001", "barcodes": [], "category": "Hardware",
        "base_unit": "pc", "retail_price": 15_000, "wholesale_price": null, "cost_price": null, "pack_units": [],
    });
    if let Some(n) = name_ur {
        p["name_ur"] = json!(n);
    }
    p
}

#[sqlx::test(migrations = "./migrations")]
async fn urdu_names_round_trip(db: PgPool) {
    let shop = shop(&db, "shop-a").await;
    let (app, _) = router(db.clone());
    let owner = login(&app, "shop-a", OWNER_PHONE, Uuid::now_v7())
        .await
        .access_token;

    let p = Uuid::now_v7();
    assert_eq!(
        push(
            &app,
            &owner,
            item("product_upsert", product(p, Some(" قبضہ ")))
        )
        .await,
        "applied"
    );
    let ur = || async {
        sqlx::query_scalar::<_, Option<String>>("SELECT name_ur FROM products WHERE id = $1")
            .bind(p)
            .fetch_one(&db)
            .await
            .unwrap()
    };
    assert_eq!(ur().await.as_deref(), Some("قبضہ"));
    // An older app saves the product without the field: the Urdu name stays.
    assert_eq!(
        push(&app, &owner, item("product_upsert", product(p, None))).await,
        "applied"
    );
    assert_eq!(ur().await.as_deref(), Some("قبضہ"));
    // Sent empty: cleared.
    assert_eq!(
        push(&app, &owner, item("product_upsert", product(p, Some("")))).await,
        "applied"
    );
    assert_eq!(ur().await, None);
    // Too long: refused.
    let long = "ق".repeat(201);
    assert_eq!(
        push(
            &app,
            &owner,
            item("product_upsert", product(p, Some(&long)))
        )
        .await,
        "rejected"
    );

    let c = Uuid::now_v7();
    let customer = json!({ "id": c, "name": "Hamza Traders", "phone": null, "cnic": null, "address": null,
                           "area": null, "assigned_agent_id": null, "name_ur": "حمزہ ٹریڈرز" });
    assert_eq!(
        push(&app, &owner, item("customer_upsert", customer)).await,
        "applied"
    );
    let saved: Option<String> = sqlx::query_scalar("SELECT name_ur FROM customers WHERE id = $1")
        .bind(c)
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(saved.as_deref(), Some("حمزہ ٹریڈرز"));
    let too_long = json!({ "id": Uuid::now_v7(), "name": "X", "phone": null, "cnic": null, "address": null,
                           "area": null, "assigned_agent_id": null, "name_ur": long });
    assert_eq!(
        push(&app, &owner, item("customer_upsert", too_long)).await,
        "rejected"
    );

    // The Urdu name reaches other devices in the change log.
    let (_, pulled) = call(
        &app,
        Method::GET,
        "/v1/sync/pull?since=0",
        Some(&owner),
        None,
    )
    .await;
    assert!(pulled.to_string().contains("حمزہ ٹریڈرز"));
    let _ = shop.tenant;
}
