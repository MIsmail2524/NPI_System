//! Second round of attacks: every role against the newer endpoints, agents
//! reaching other agents' customers, abusive inputs and forged tokens.
#![allow(clippy::unwrap_used)]

mod common;

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use common::*;
use http_body_util::BodyExt;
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

async fn push(app: &Router, token: &str, items: &[Value]) {
    let (status, body) = call(
        app,
        Method::POST,
        "/v1/sync/push",
        Some(token),
        Some(json!({ "mutations": items })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

struct Tokens {
    owner: String,
    cashier: String,
    agent: String,
    manager: String,
}

async fn tokens(app: &Router) -> Tokens {
    let owner = login(app, "shop-a", OWNER_PHONE, Uuid::now_v7())
        .await
        .access_token;
    let (status, body) = call(
        app,
        Method::POST,
        "/v1/staff",
        Some(&owner),
        Some(json!({ "name": "Manager", "phone": "03000000050", "role": "manager", "password": "manager password" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let (_, body) = try_login(
        app,
        "shop-a",
        "03000000050",
        "manager password",
        Uuid::now_v7(),
    )
    .await;
    Tokens {
        manager: body["access_token"].as_str().unwrap().to_owned(),
        cashier: login(app, "shop-a", CASHIER_PHONE, Uuid::now_v7())
            .await
            .access_token,
        agent: login(app, "shop-a", AGENT_PHONE, Uuid::now_v7())
            .await
            .access_token,
        owner,
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn each_role_only_reaches_its_own_screens(db: PgPool) {
    shop(&db, "shop-a").await;
    let (app, _) = router(db.clone());
    let t = tokens(&app).await;
    let c = Uuid::now_v7();
    push(
        &app,
        &t.owner,
        &[item("customer_upsert", json!({ "id": c, "name": "Ali" }))],
    )
    .await;
    let settings = json!({ "cashier_discount_bps": 200, "receipt_header": "", "receipt_footer": "", "receipt_width": 48 });
    let campaign = json!({ "id": Uuid::now_v7(), "name": "x", "template": "offer", "params": [], "audience": { "kind": "all" }, "dry_run": true });
    let plan =
        json!({ "frequency": "daily", "amount": null, "anchor": null, "marketing_opt_in": false });
    let task = json!({ "id": Uuid::now_v7(), "title": "x", "due_date": "2027-01-20", "customer_id": null, "assigned_to": null });
    let recovery = format!("/v1/customers/{c}/recovery");

    // (method, path, body, roles that must be refused)
    let cases: Vec<(Method, &str, Option<Value>, Vec<&str>)> = vec![
        (
            Method::GET,
            "/v1/reports/insights",
            None,
            vec!["cashier", "agent"],
        ),
        (
            Method::GET,
            "/v1/reports/dashboard",
            None,
            vec!["cashier", "agent"],
        ),
        (Method::GET, "/v1/campaigns", None, vec!["cashier", "agent"]),
        (
            Method::POST,
            "/v1/campaigns",
            Some(campaign),
            vec!["cashier", "agent"],
        ),
        (
            Method::POST,
            "/v1/reminders/run",
            None,
            vec!["cashier", "agent"],
        ),
        (Method::PUT, &recovery, Some(plan), vec!["cashier", "agent"]),
        (
            Method::PUT,
            "/v1/settings",
            Some(settings),
            vec!["cashier", "agent", "manager"],
        ),
        (Method::GET, "/v1/stock/movements", None, vec!["agent"]),
        (Method::POST, "/v1/tasks", Some(task), vec!["agent"]),
        (Method::GET, "/v1/staff", None, vec!["cashier", "agent"]),
        (
            Method::GET,
            "/v1/devices",
            None,
            vec!["cashier", "agent", "manager"],
        ),
        (
            Method::PUT,
            "/v1/notification-recipients",
            Some(json!([])),
            vec!["cashier", "agent"],
        ),
    ];
    for (method, path, body, refused) in cases {
        for role in refused {
            let token = match role {
                "cashier" => &t.cashier,
                "agent" => &t.agent,
                _ => &t.manager,
            };
            let (status, _) = call(&app, method.clone(), path, Some(token), body.clone()).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{role} {method} {path}");
        }
        // The owner may.
        let (status, out) = call(&app, method.clone(), path, Some(&t.owner), body.clone()).await;
        assert!(status.is_success(), "owner {method} {path}: {status} {out}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn agents_only_see_their_own_customers(db: PgPool) {
    let s = shop(&db, "shop-a").await;
    let (app, _) = router(db.clone());
    let owner_login = login(&app, "shop-a", OWNER_PHONE, Uuid::now_v7()).await;
    let owner = owner_login.access_token.as_str();
    let agent = login(&app, "shop-a", AGENT_PHONE, Uuid::now_v7())
        .await
        .access_token;
    let (mine, other) = (Uuid::now_v7(), Uuid::now_v7());
    let schedule = |id: Uuid, name: &str, agent_id: Option<Uuid>| {
        item(
            "customer_upsert",
            json!({ "id": id, "name": name, "assigned_agent_id": agent_id, "recovery_frequency": "daily", "recovery_anchor": "2020-01-01" }),
        )
    };
    let bill = |n: u32, c: Uuid| {
        item(
            "bill",
            json!({ "bill_id": Uuid::now_v7(), "number": format!("{}-00000{n}", owner_login.device.bill_prefix), "customer_id": c,
                    "discount": 0, "paid_now": 0,
                    "lines": [{ "product_id": null, "description": "x", "quantity": 1, "unit": "pc", "unit_factor": 1, "unit_price": 10000 }] }),
        )
    };
    push(
        &app,
        owner,
        &[
            schedule(mine, "Mine", Some(s.agent)),
            schedule(other, "Other", None),
            bill(1, mine),
            bill(2, other),
        ],
    )
    .await;

    let (_, today) = call(&app, Method::GET, "/v1/recovery/today", Some(&agent), None).await;
    let names: Vec<&str> = today
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Mine"]);
    // Asking for another agent's list in the query is ignored for agents.
    let (_, forced) = call(
        &app,
        Method::GET,
        &format!("/v1/recovery/today?agent_id={}", s.owner),
        Some(&agent),
        None,
    )
    .await;
    assert_eq!(forced.as_array().unwrap().len(), 1);
    // A payment for a customer not assigned to the agent is refused.
    let (_, r) = call(
        &app,
        Method::POST,
        "/v1/sync/push",
        Some(&agent),
        Some(json!({ "mutations": [item("payment", json!({ "payment_id": Uuid::now_v7(), "customer_id": other, "amount": 500 }))] })),
    )
    .await;
    assert_eq!(r["results"][0]["status"], "rejected");
}

#[sqlx::test(migrations = "./migrations")]
async fn abusive_inputs_are_refused(db: PgPool) {
    shop(&db, "shop-a").await;
    let (app, _) = router(db.clone());
    let owner = login(&app, "shop-a", OWNER_PHONE, Uuid::now_v7())
        .await
        .access_token;
    let o = Some(owner.as_str());
    for path in [
        "/v1/reports/insights?days=0",
        "/v1/reports/insights?days=100000",
        "/v1/reports/insights?days=abc",
        "/v1/recovery/summary?from=2027-02-01&to=2027-01-01",
        "/v1/recovery/summary?from=2020-01-01&to=2027-01-01",
        "/v1/recovery/summary?from=not-a-date",
        "/v1/stock/movements?from=2027-02-01&to=2027-01-01",
        "/v1/stock/movements?product_id=not-a-uuid",
    ] {
        let (status, _) = call(&app, Method::GET, path, o, None).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{path}");
    }
    let campaign = |template: &str, params: Value, audience: Value| json!({ "id": Uuid::now_v7(), "name": "x", "template": template, "params": params, "audience": audience, "dry_run": true });
    for body in [
        campaign(
            "x'; DROP TABLE customers;--",
            json!([]),
            json!({ "kind": "all" }),
        ),
        campaign(
            "offer",
            json!(["1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11"]),
            json!({ "kind": "all" }),
        ),
        campaign("offer", json!(["y".repeat(501)]), json!({ "kind": "all" })),
        campaign(
            "offer",
            json!([]),
            json!({ "kind": "inactive", "days": 999_999 }),
        ),
    ] {
        let (status, _) = call(&app, Method::POST, "/v1/campaigns", o, Some(body.clone())).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }
    let (status, _) = call(&app, Method::POST, "/v1/campaigns", o, Some(json!({ "id": Uuid::now_v7(), "name": "x", "template": "offer", "audience": { "kind": "everyone_in_pakistan" } }))).await;
    assert!(status.is_client_error());
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/tasks",
        o,
        Some(json!({ "id": Uuid::now_v7(), "title": "t".repeat(301), "due_date": "2027-01-20", "customer_id": null, "assigned_to": null })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let settings = |extra: Value| {
        let mut base = json!({ "cashier_discount_bps": 200, "receipt_header": "", "receipt_footer": "", "receipt_width": 48 });
        base.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        base
    };
    for extra in [
        json!({ "reminder_hour": 25 }),
        json!({ "cashier_discount_bps": 20_000 }),
        json!({ "receipt_width": 99 }),
        json!({ "stock_locations": (0..21).map(|i| format!("Godam {i}")).collect::<Vec<_>>() }),
        json!({ "stock_locations": ["x".repeat(61)] }),
        json!({ "receipt_header": "h".repeat(501) }),
    ] {
        let (status, _) = call(
            &app,
            Method::PUT,
            "/v1/settings",
            o,
            Some(settings(extra.clone())),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{extra}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn forged_tokens_are_refused(db: PgPool) {
    shop(&db, "shop-a").await;
    let (app, _) = router(db.clone());
    let real = login(&app, "shop-a", OWNER_PHONE, Uuid::now_v7())
        .await
        .access_token;
    let mut tampered = real.clone();
    tampered.pop();
    tampered.push(if real.ends_with('A') { 'B' } else { 'A' });
    for auth in [
        "Bearer ".to_owned(),
        "Bearer garbage".to_owned(),
        format!("Bearer {tampered}"),
        format!("Basic {real}"),
        real.clone(),
        format!("Bearer {real}{real}"),
    ] {
        let req = Request::builder()
            .uri("/v1/reports/insights")
            .header(header::AUTHORIZATION, auth.clone())
            .body(Body::empty())
            .unwrap();
        let response = app.clone().oneshot(req).await.unwrap();
        let status = response.status();
        let _ = response.into_body().collect().await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{auth}");
    }
}
