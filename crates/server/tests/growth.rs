//! Stock in/out register, recovery schedules and reminders, recovery
//! summary, insights, marketing campaigns and tasks.
#![allow(clippy::unwrap_used)]

mod common;

use axum::Router;
use axum::http::{Method, StatusCode};
use common::*;
use retailos_server::sync::PushResponse;
use serde_json::{Value, json};
use sqlx::PgPool;
use time::format_description::well_known::Rfc3339;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

/// Sync item that happened just now (reports look at recent days).
fn item(mutation_type: &str, data: Value) -> Value {
    json!({
        "idempotency_key": Uuid::now_v7(),
        "occurred_at": OffsetDateTime::now_utc().format(&Rfc3339).unwrap(),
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
            let s = serde_json::to_value(x.status).unwrap();
            format!(
                "{}{}",
                s.as_str().unwrap(),
                x.reason
                    .as_deref()
                    .map(|r| format!(": {r}"))
                    .unwrap_or_default()
            )
        })
        .collect()
}

fn product(id: Uuid, code: &str, reorder_level: i64) -> Value {
    item(
        "product_upsert",
        json!({
            "id": id, "name": format!("Item {code}"), "code": code, "barcodes": [],
            "category": "Hardware", "base_unit": "pc", "retail_price": 1_000, "wholesale_price": null,
            "cost_price": 600, "pack_units": [], "reorder_level": reorder_level,
        }),
    )
}

async fn shop_today(db: &PgPool) -> Date {
    sqlx::query_scalar("SELECT (now() AT TIME ZONE timezone)::date FROM tenants LIMIT 1")
        .fetch_one(db)
        .await
        .unwrap()
}

async fn queued(db: &PgPool, template: &str) -> Vec<Value> {
    sqlx::query_scalar("SELECT params FROM notifications WHERE template = $1 ORDER BY created_at")
        .bind(template)
        .fetch_all(db)
        .await
        .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn stock_in_and_out_keep_a_full_register(db: PgPool) {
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
    let (status, _) = call(
        &app,
        Method::PUT,
        "/v1/notification-recipients",
        Some(&owner),
        Some(json!([{ "event": "low_stock", "phone": "03214445556", "label": "Owner" }])),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let pipe = Uuid::now_v7();
    assert_eq!(
        push(&app, &owner, &[product(pipe, "2001", 5)]).await,
        ["applied"]
    );

    let mv = |direction: &str, quantity: i64, factor: u32, party: &str, reference: &str| {
        item(
            "stock_move",
            json!({
                "move_id": Uuid::now_v7(), "direction": direction,
                "lines": [{ "product_id": pipe, "quantity": quantity, "unit_factor": factor }],
                "party": party, "reference": reference, "note": "  ",
                "location": if direction == "in" { "Godam 1" } else { "Sargodha Dukan" },
            }),
        )
    };
    // Agents do not move shop stock.
    assert!(push(&app, &agent, &[mv("in", 1, 1, "x", "y")]).await[0].starts_with("rejected"));
    let r = push(
        &app,
        &cashier,
        &[
            mv("in", 2, 12, "Karachi Traders", "GP-101"), // 2 dozen in
            mv("out", 20, 1, "Branch 2", "DN-7"),         // 20 out: 4 left, below reorder level
            mv("out", 0, 1, "Nobody", "-"),
        ],
    )
    .await;
    assert_eq!(r[..2], ["applied", "applied"]);
    assert!(r[2].starts_with("rejected"));

    let (status, register) = call(
        &app,
        Method::GET,
        &format!("/v1/stock/movements?product_id={pipe}"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{register}");
    let rows = register.as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["kind"], "stock_out");
    assert_eq!(rows[0]["quantity"], -20);
    assert_eq!(rows[0]["party"], "Branch 2");
    assert_eq!(rows[0]["reference"], "DN-7");
    assert_eq!(rows[0]["balance_after"], 4);
    assert_eq!(rows[0]["user_name"], "User cashier");
    assert_eq!(rows[1]["kind"], "stock_in");
    assert_eq!(rows[1]["quantity"], 24);
    assert_eq!(rows[1]["party"], "Karachi Traders");
    assert_eq!(rows[1]["reason"], Value::Null); // blank note is not stored
    assert_eq!(rows[1]["location"], "Godam 1");
    assert_eq!(rows[0]["location"], "Sargodha Dukan");
    let (_, godam) = call(
        &app,
        Method::GET,
        &format!("/v1/stock/movements?product_id={pipe}&location=Godam%201"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(godam.as_array().unwrap().len(), 1);

    // The shop names its godowns once; the list is offered on stock in / out.
    let (status, settings) = call(
        &app,
        Method::PUT,
        "/v1/settings",
        Some(&owner),
        Some(json!({
            "cashier_discount_bps": 200, "receipt_header": "", "receipt_footer": "Thank you!", "receipt_width": 48,
            "stock_locations": ["Sargodha Dukan", " Godam 1 ", "Godam 2"],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{settings}");
    assert_eq!(
        settings["stock_locations"],
        json!(["Sargodha Dukan", "Godam 1", "Godam 2"])
    );
    let (status, _) = call(
        &app,
        Method::PUT,
        "/v1/settings",
        Some(&owner),
        Some(json!({
            "cashier_discount_bps": 200, "receipt_header": "", "receipt_footer": "", "receipt_width": 48,
            "stock_locations": ["  "],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        call(&app, Method::GET, "/v1/stock/movements", Some(&agent), None)
            .await
            .0,
        StatusCode::FORBIDDEN
    );

    // The owner hears about the item running low once, on the crossing.
    let alerts = queued(&db, "low_stock").await;
    assert_eq!(alerts, [json!(["Item 2001", "4 pc", "5 pc"])]);
    push(&app, &cashier, &[mv("out", 1, 1, "Walk-in", "-")]).await;
    assert_eq!(queued(&db, "low_stock").await.len(), 1);

    let (_, insights) = call(
        &app,
        Method::GET,
        "/v1/reports/insights",
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(insights["low_stock"][0]["stock"], 3);
    assert_eq!(insights["stock_value"], 3 * 600);
}

#[sqlx::test(migrations = "./migrations")]
async fn recovery_schedule_reminders_and_summary(db: PgPool) {
    let s = shop(&db, "shop-a").await;
    let (app, _) = router(db.clone());
    let owner_login = login(&app, "shop-a", OWNER_PHONE, Uuid::now_v7()).await;
    let owner = owner_login.access_token.as_str();
    let agent = login(&app, "shop-a", AGENT_PHONE, Uuid::now_v7())
        .await
        .access_token;
    let today = shop_today(&db).await;
    let c = Uuid::now_v7();
    let r = push(
        &app,
        owner,
        &[
            item(
                "customer_upsert",
                json!({
                    "id": c, "name": "Ali Raza", "phone": "03007778889", "assigned_agent_id": s.agent,
                    "recovery_frequency": "daily", "recovery_amount": 100_000,
                    "recovery_anchor": (today - time::Duration::days(3)).to_string(),
                }),
            ),
            item(
                "bill",
                json!({
                    "bill_id": Uuid::now_v7(), "number": format!("{}-000001", owner_login.device.bill_prefix),
                    "customer_id": c, "discount": 0, "paid_now": 0,
                    "lines": [{ "product_id": null, "description": "Goods", "quantity": 1, "unit": "pc", "unit_factor": 1, "unit_price": 500_000 }],
                }),
            ),
        ],
    )
    .await;
    assert_eq!(r, ["applied", "applied"]);

    let (status, due) = call(&app, Method::GET, "/v1/recovery/today", Some(&agent), None).await;
    assert_eq!(status, StatusCode::OK, "{due}");
    let due = due.as_array().unwrap();
    assert_eq!(due.len(), 1);
    assert_eq!(due[0]["reason"], "schedule");
    assert_eq!(due[0]["amount_due"], 100_000);
    assert_eq!(due[0]["balance"], 500_000);
    assert_eq!(due[0]["days_late"], 0);

    // Reminders: one per customer per day, however often it runs.
    let (_, r) = call(&app, Method::POST, "/v1/reminders/run", Some(owner), None).await;
    assert_eq!(r["queued"], 1);
    let (_, r) = call(&app, Method::POST, "/v1/reminders/run", Some(owner), None).await;
    assert_eq!(r["queued"], 0);
    assert_eq!(
        queued(&db, "payment_reminder").await,
        [json!([
            "Ali Raza",
            "Rs 1,000.00",
            today.to_string(),
            "Rs 5,000.00"
        ])]
    );
    assert_eq!(
        call(&app, Method::POST, "/v1/reminders/run", Some(&agent), None)
            .await
            .0,
        StatusCode::FORBIDDEN
    );

    // The worker job only runs for shops that turned reminders on.
    assert_eq!(
        retailos_server::recovery::run_reminders(&db).await.unwrap(),
        0
    );

    // The agent collects: the customer drops off today's list.
    let r = push(
        &app,
        &agent,
        &[item(
            "payment",
            json!({ "payment_id": Uuid::now_v7(), "customer_id": c, "amount": 100_000 }),
        )],
    )
    .await;
    assert_eq!(r, ["applied"]);
    let (_, due) = call(&app, Method::GET, "/v1/recovery/today", Some(owner), None).await;
    assert!(due.as_array().unwrap().is_empty(), "{due}");

    let (_, summary) = call(&app, Method::GET, "/v1/recovery/summary", Some(owner), None).await;
    assert_eq!(summary["collected"], 100_000);
    let agent_line = summary["by_person"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["role"] == "agent")
        .unwrap();
    assert_eq!(agent_line["collected"], 100_000);
    assert_eq!(agent_line["payments"], 1);
    // The schedule can be changed or cleared later.
    let path = format!("/v1/customers/{c}/recovery");
    let (status, plan) = call(&app, Method::GET, &path, Some(owner), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(plan["frequency"], "daily");
    let set = |body: Value| call(&app, Method::PUT, &path, Some(owner), Some(body));
    let (status, plan) = set(json!({ "frequency": "weekly", "amount": 250_000, "anchor": today.to_string(), "marketing_opt_in": true })).await;
    assert_eq!(status, StatusCode::OK, "{plan}");
    assert_eq!(plan["amount"], 250_000);
    let (status, _) = set(
        json!({ "frequency": "yearly", "amount": null, "anchor": null, "marketing_opt_in": false }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, plan) = set(
        json!({ "frequency": null, "amount": null, "anchor": null, "marketing_opt_in": false }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(plan["anchor"], Value::Null);
    let (status, _) = call(&app, Method::PUT, &path, Some(&agent), Some(plan)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Agents see only their own line.
    let (_, mine) = call(
        &app,
        Method::GET,
        "/v1/recovery/summary",
        Some(&agent),
        None,
    )
    .await;
    assert_eq!(mine["by_person"].as_array().unwrap().len(), 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn insights_campaigns_and_tasks(db: PgPool) {
    shop(&db, "shop-a").await;
    let (app, _) = router(db.clone());
    let owner_login = login(&app, "shop-a", OWNER_PHONE, Uuid::now_v7()).await;
    let owner = owner_login.access_token.as_str();
    let cashier = login(&app, "shop-a", CASHIER_PHONE, Uuid::now_v7())
        .await
        .access_token;
    let (selling, idle) = (Uuid::now_v7(), Uuid::now_v7());
    let (keen, quiet) = (Uuid::now_v7(), Uuid::now_v7());
    let r = push(
        &app,
        owner,
        &[
            product(selling, "3001", 0),
            product(idle, "3002", 0),
            item("stock_move", json!({
                "move_id": Uuid::now_v7(), "direction": "in", "party": "Supplier", "reference": null, "note": null,
                "lines": [{ "product_id": selling, "quantity": 10 }, { "product_id": idle, "quantity": 7 }],
            })),
            item("customer_upsert", json!({
                "id": keen, "name": "Bilal", "phone": "03001234567", "area": "Saddar", "marketing_opt_in": true,
            })),
            item("customer_upsert", json!({ "id": quiet, "name": "Hamza", "phone": "03007654321", "area": "Saddar" })),
            item("bill", json!({
                "bill_id": Uuid::now_v7(), "number": format!("{}-000001", owner_login.device.bill_prefix),
                "customer_id": keen, "discount": 0, "paid_now": 3_000,
                "lines": [{ "product_id": selling, "description": "Item 3001", "quantity": 3, "unit": "pc", "unit_factor": 1, "unit_price": 1_000 }],
            })),
        ],
    )
    .await;
    assert!(r.iter().all(|s| s == "applied"), "{r:?}");

    let (status, insights) = call(
        &app,
        Method::GET,
        "/v1/reports/insights?days=7",
        Some(owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{insights}");
    assert_eq!(insights["top_products"][0]["name"], "Item 3001");
    assert_eq!(insights["top_products"][0]["quantity"], 3);
    assert_eq!(insights["top_products"][0]["stock"], 7);
    assert_eq!(insights["not_selling"][0]["name"], "Item 3002");
    assert_eq!(insights["top_customers"][0]["name"], "Bilal");
    assert_eq!(insights["new_customers"], 2);
    assert_eq!(insights["sales_by_day"][0]["amount"], 3_000);
    assert_eq!(
        call(
            &app,
            Method::GET,
            "/v1/reports/insights",
            Some(&cashier),
            None
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );

    // Campaigns reach only customers who agreed to marketing messages.
    let campaign = Uuid::now_v7();
    let body = |dry_run: bool| {
        json!({
            "id": campaign, "name": "New taps", "template": "new_arrival",
            "params": ["{name}", "New taps in stock"], "audience": { "kind": "area", "area": "saddar" },
            "dry_run": dry_run,
        })
    };
    let (status, r) = call(
        &app,
        Method::POST,
        "/v1/campaigns",
        Some(owner),
        Some(body(true)),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{r}");
    assert_eq!(r["audience"], 1);
    assert!(queued(&db, "new_arrival").await.is_empty());
    let (status, r) = call(
        &app,
        Method::POST,
        "/v1/campaigns",
        Some(owner),
        Some(body(false)),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{r}");
    assert_eq!(r["queued"], 1);
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/campaigns",
        Some(owner),
        Some(body(false)),
    )
    .await;
    assert_eq!(status, StatusCode::OK); // retry: nothing new
    assert_eq!(
        queued(&db, "new_arrival").await,
        [json!(["Bilal", "New taps in stock"])]
    );
    let (_, list) = call(&app, Method::GET, "/v1/campaigns", Some(owner), None).await;
    assert_eq!(list[0]["queued"], 1);
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/campaigns",
        Some(&cashier),
        Some(body(true)),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let mut bad = body(false);
    bad["template"] = json!("Bad Name");
    let (status, _) = call(&app, Method::POST, "/v1/campaigns", Some(owner), Some(bad)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Follow-up tasks.
    let task = Uuid::now_v7();
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/tasks",
        Some(&cashier),
        Some(json!({ "id": task, "title": "Call Hamza about the order", "due_date": "2027-01-20", "customer_id": quiet, "assigned_to": null })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let (_, tasks) = call(&app, Method::GET, "/v1/tasks", Some(owner), None).await;
    assert_eq!(tasks[0]["customer_name"], "Hamza");
    assert_eq!(tasks[0]["done"], false);
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/v1/tasks/{task}/done"),
        Some(&cashier),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, tasks) = call(&app, Method::GET, "/v1/tasks", Some(owner), None).await;
    assert!(tasks.as_array().unwrap().is_empty());
    let (_, tasks) = call(&app, Method::GET, "/v1/tasks?all=true", Some(owner), None).await;
    assert_eq!(tasks[0]["done"], true);
}
