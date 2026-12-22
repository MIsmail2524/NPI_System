//! Phase 5: orders and WhatsApp notifications against a fake Graph API.
#![allow(clippy::unwrap_used)]

mod common;

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, Method, StatusCode};
use common::*;
use hmac::{Hmac, KeyInit, Mac};
use retailos_server::notify::{RunReport, WhatsAppCloud, run_once};
use retailos_server::sync::PushResponse;
use serde_json::{Value, json};
use sha2::Sha256;
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Clone, Default)]
struct Meta {
    requests: Arc<Mutex<Vec<(String, String, Value)>>>,
    /// Status code to answer with (200 = accept).
    reply: Arc<Mutex<u16>>,
}

async fn fake_meta() -> (String, Meta) {
    let meta = Meta {
        reply: Arc::new(Mutex::new(200)),
        ..Meta::default()
    };
    async fn messages(
        State(meta): State<Meta>,
        Path(phone_number_id): Path<String>,
        headers: HeaderMap,
        body: axum::Json<Value>,
    ) -> (StatusCode, axum::Json<Value>) {
        let auth = headers
            .get("authorization")
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned();
        let mut requests = meta.requests.lock().unwrap();
        requests.push((phone_number_id, auth, body.0));
        let code = *meta.reply.lock().unwrap();
        let body = if code == 200 {
            json!({ "messages": [{ "id": format!("wamid.{}", requests.len()) }] })
        } else {
            json!({ "error": { "message": "simulated" } })
        };
        (StatusCode::from_u16(code).unwrap(), axum::Json(body))
    }
    let app = Router::new()
        .route("/{phone_number_id}/messages", axum::routing::post(messages))
        .with_state(meta.clone());
    let listener = tokio::net::TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0)))
        .await
        .unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (url, meta)
}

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

async fn setup(db: &PgPool) -> (Router, Shop, String, Uuid) {
    let s = shop(db, "shop-a").await;
    let (app, _) = router(db.clone());
    let owner = login(&app, "shop-a", OWNER_PHONE, Uuid::now_v7())
        .await
        .access_token;
    let (status, _) = call(
        &app,
        Method::PUT,
        "/v1/settings/whatsapp",
        Some(&owner),
        Some(json!({ "phone_number_id": "1234567890" })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, body) = call(
        &app,
        Method::PUT,
        "/v1/notification-recipients",
        Some(&owner),
        Some(json!([
            { "event": "order_placed", "phone": "0300-1112223", "label": "Counter" },
            { "event": "payment_received", "phone": "+92 321 4445556", "label": "Owner" },
        ])),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body[0]["phone"], "923001112223");
    let c = Uuid::now_v7();
    push(
        &app,
        &owner,
        &[item(
            "customer_upsert",
            json!({
                "id": c, "name": "Ali Raza", "phone": "03007778889", "assigned_agent_id": s.agent,
            }),
        )],
    )
    .await;
    (app, s, owner, c)
}

fn order(customer: Uuid) -> Value {
    item(
        "order",
        json!({
            "order_id": Uuid::now_v7(), "customer_id": customer, "note": "Deliver by Friday",
            "lines": [
                { "product_id": null, "description": "Door hinge", "quantity": 2, "unit": "dz" },
                { "product_id": null, "description": "Screws", "quantity": 1, "unit": "box" },
            ],
        }),
    )
}

#[sqlx::test(migrations = "./migrations")]
async fn agent_order_reaches_the_shop_on_whatsapp(db: PgPool) {
    let (app, _, owner, c) = setup(&db).await;
    let agent = login(&app, "shop-a", AGENT_PHONE, Uuid::now_v7())
        .await
        .access_token;
    let o = order(c);
    let r = push(&app, &agent, std::slice::from_ref(&o)).await;
    assert!(r.results[0].seq.is_some(), "{:?}", r.results);
    push(&app, &agent, &[o]).await; // retry: no second message

    let (url, meta) = fake_meta().await;
    let sender = WhatsAppCloud::new(&url, "test-token").unwrap();
    let report = run_once(&db, &sender, 50).await.unwrap();
    // One to the shop, one confirmation to the customer.
    assert_eq!(
        report,
        RunReport {
            sent: 2,
            retrying: 0,
            failed: 0
        }
    );

    let requests = meta.requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 2);
    let received = requests
        .iter()
        .find(|r| r.2["template"]["name"] == "order_received")
        .unwrap();
    assert_eq!(received.2["to"], "923007778889");
    assert_eq!(
        received.2["template"]["components"][0]["parameters"][1]["text"],
        "1"
    );
    let (phone_number_id, auth, body) = requests
        .iter()
        .find(|r| r.2["template"]["name"] == "order_placed")
        .unwrap();
    assert_eq!(phone_number_id, "1234567890");
    assert_eq!(auth, "Bearer test-token");
    assert_eq!(body["messaging_product"], "whatsapp");
    assert_eq!(body["to"], "923001112223");
    assert_eq!(body["template"]["name"], "order_placed");
    let params: Vec<&str> = body["template"]["components"][0]["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["text"].as_str().unwrap())
        .collect();
    assert_eq!(
        params,
        [
            "1",
            "Ali Raza",
            "2 dz Door hinge, 1 box Screws",
            "User agent (agent)"
        ]
    );

    // The counter sees the order and can close it.
    let (_, orders) = call(&app, Method::GET, "/v1/orders", Some(&owner), None).await;
    assert_eq!(orders.as_array().unwrap().len(), 1);
    assert_eq!(orders[0]["number"], 1);
    assert_eq!(orders[0]["lines"][1]["description"], "Screws");
    let id = orders[0]["id"].as_str().unwrap();
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/v1/orders/{id}/status"),
        Some(&owner),
        Some(json!({ "status": "fulfilled" })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, open) = call(&app, Method::GET, "/v1/orders", Some(&owner), None).await;
    assert!(open.as_array().unwrap().is_empty());

    // Fulfilling the order tells the customer it is ready.
    run_once(&db, &sender, 50).await.unwrap();
    let requests = meta.requests.lock().unwrap().clone();
    let ready = requests.last().unwrap();
    assert_eq!(ready.2["to"], "923007778889");
    assert_eq!(ready.2["template"]["name"], "order_ready");
}

#[sqlx::test(migrations = "./migrations")]
async fn payments_send_a_receipt_to_the_customer_and_the_owner(db: PgPool) {
    let (app, _, _, c) = setup(&db).await;
    let agent = login(&app, "shop-a", AGENT_PHONE, Uuid::now_v7())
        .await
        .access_token;
    let pay = item(
        "payment",
        json!({ "payment_id": Uuid::now_v7(), "customer_id": c, "amount": 150_050 }),
    );
    push(&app, &agent, std::slice::from_ref(&pay)).await;
    push(&app, &agent, &[pay]).await;

    let (url, meta) = fake_meta().await;
    let sender = WhatsAppCloud::new(&url, "t").unwrap();
    assert_eq!(run_once(&db, &sender, 50).await.unwrap().sent, 2);
    let requests = meta.requests.lock().unwrap().clone();
    let mut to: Vec<&str> = requests
        .iter()
        .map(|r| r.2["to"].as_str().unwrap())
        .collect();
    to.sort_unstable();
    assert_eq!(to, ["923007778889", "923214445556"]);
    for request in &requests {
        let params = &request.2["template"]["components"][0]["parameters"];
        assert_eq!(params[0]["text"], "Ali Raza");
        assert_eq!(params[1]["text"], "Rs 1,500.50");
        assert_eq!(params[2]["text"], "-Rs 1,500.50"); // customer now has credit
        if request.2["to"] == "923214445556" {
            // The shop's number also learns who collected it and how.
            assert_eq!(request.2["template"]["name"], "payment_collected");
            assert_eq!(params[3]["text"], "User agent");
            assert_eq!(params[4]["text"], "cash");
        } else {
            assert_eq!(request.2["template"]["name"], "payment_receipt");
        }
    }
    // Nothing left to send.
    assert_eq!(
        run_once(&db, &sender, 50).await.unwrap(),
        RunReport::default()
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn failures_retry_or_fail_and_can_be_resent(db: PgPool) {
    let (app, _, owner, c) = setup(&db).await;
    push(&app, &owner, &[order(c)]).await;
    let (url, meta) = fake_meta().await;
    let sender = WhatsAppCloud::new(&url, "t").unwrap();

    // Two messages: the shop's and the customer's confirmation.
    *meta.reply.lock().unwrap() = 503;
    assert_eq!(run_once(&db, &sender, 50).await.unwrap().retrying, 2);
    // Not due again yet.
    assert_eq!(
        run_once(&db, &sender, 50).await.unwrap(),
        RunReport::default()
    );

    sqlx::query("UPDATE notifications SET next_attempt_at = now()")
        .execute(&db)
        .await
        .unwrap();
    *meta.reply.lock().unwrap() = 400;
    assert_eq!(run_once(&db, &sender, 50).await.unwrap().failed, 2);

    let (_, list) = call(&app, Method::GET, "/v1/notifications", Some(&owner), None).await;
    assert_eq!(list[0]["status"], "failed");
    assert_eq!(list[0]["attempts"], 2);
    let id = list[0]["id"].as_str().unwrap();
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/v1/notifications/{id}/retry"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    *meta.reply.lock().unwrap() = 200;
    assert_eq!(run_once(&db, &sender, 50).await.unwrap().sent, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn shop_without_whatsapp_number_fails_clearly(db: PgPool) {
    let (app, _, owner, c) = setup(&db).await;
    sqlx::query("UPDATE tenant_settings SET whatsapp_phone_number_id = NULL")
        .execute(&db)
        .await
        .unwrap();
    push(&app, &owner, &[order(c)]).await;
    let (url, _) = fake_meta().await;
    let sender = WhatsAppCloud::new(&url, "t").unwrap();
    assert_eq!(run_once(&db, &sender, 50).await.unwrap().failed, 2);
    let error: String = sqlx::query_scalar("SELECT last_error FROM notifications LIMIT 1")
        .fetch_one(&db)
        .await
        .unwrap();
    assert!(error.contains("no WhatsApp number"), "{error}");
}

fn sign(secret: &str, body: &[u8]) -> String {
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(body);
    let hex: String = mac
        .finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    format!("sha256={hex}")
}

#[sqlx::test(migrations = "./migrations")]
async fn webhook_verifies_and_records_delivery(db: PgPool) {
    let (_, _, owner, c) = {
        let (app, s, owner, c) = setup(&db).await;
        push(&app, &owner, &[order(c)]).await;
        (app, s, owner, c)
    };
    let _ = (owner, c);
    let (url, _) = fake_meta().await;
    run_once(&db, &WhatsAppCloud::new(&url, "t").unwrap(), 50)
        .await
        .unwrap();

    let mut state = retailos_server::AppState::new(db.clone());
    state.webhook.verify_token = Some("verify-me".into());
    state.webhook.app_secret = Some("app-secret".into());
    let app = retailos_server::app(state);

    let (status, _) = call(
        &app,
        Method::GET,
        "/v1/webhooks/whatsapp?hub.mode=subscribe&hub.verify_token=wrong&hub.challenge=42",
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let response = tower::ServiceExt::oneshot(
        app.clone(),
        axum::http::Request::get(
            "/v1/webhooks/whatsapp?hub.mode=subscribe&hub.verify_token=verify-me&hub.challenge=42",
        )
        .body(axum::body::Body::empty())
        .unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let post = |status: &'static str, signature: Option<String>| {
        let body = json!({ "entry": [{ "changes": [{ "value": { "statuses": [{ "id": "wamid.1", "status": status }] } }] }] })
            .to_string();
        let sig = signature.unwrap_or_else(|| sign("app-secret", body.as_bytes()));
        let app = app.clone();
        async move {
            let req = axum::http::Request::post("/v1/webhooks/whatsapp")
                .header("content-type", "application/json")
                .header("x-hub-signature-256", sig)
                .body(axum::body::Body::from(body))
                .unwrap();
            tower::ServiceExt::oneshot(app, req).await.unwrap().status()
        }
    };
    assert_eq!(
        post("delivered", Some("sha256=00".into())).await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(post("read", None).await, StatusCode::OK);
    assert_eq!(post("delivered", None).await, StatusCode::OK); // late, must not go backwards
    let status: String =
        sqlx::query_scalar("SELECT status FROM notifications WHERE provider_id = 'wamid.1'")
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(status, "read");
}
