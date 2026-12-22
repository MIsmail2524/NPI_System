//! Phase 11: customers' bills, payments and products; the shop website
//! (integration keys, products, orders); order dispatch steps with WhatsApp
//! messages; order reminders; and the attacks against all of it.
#![allow(clippy::unwrap_used)]

mod common;

use axum::Router;
use axum::http::{Method, StatusCode};
use common::*;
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

fn at(mutation_type: &str, when: &str, data: Value) -> Value {
    json!({
        "idempotency_key": Uuid::now_v7(),
        "occurred_at": when,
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
    assert!(
        body["results"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["status"] == "applied"),
        "{body}"
    );
}

fn product(id: Uuid, code: &str, name: &str, retail: i64, wholesale: Option<i64>) -> Value {
    item(
        "product_upsert",
        json!({ "id": id, "name": name, "code": code, "category": "Hardware", "base_unit": "pc",
                "retail_price": retail, "wholesale_price": wholesale, "cost_price": retail / 2 }),
    )
}

struct World {
    app: Router,
    owner: String,
    customer: Uuid,
    hinge: Uuid,
}

/// Shop A with two products (one in stock), a customer with two credit
/// bills and a payment that clears the first bill and part of the second.
async fn world(db: &PgPool) -> World {
    shop(db, "shop-a").await;
    let (app, _) = router(db.clone());
    let owner_login = login(&app, "shop-a", OWNER_PHONE, Uuid::now_v7()).await;
    let owner = owner_login.access_token.clone();
    let prefix = owner_login.device.bill_prefix.clone();
    let (customer, hinge, tap) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let bill = |n: u32, when: &str, price: i64| {
        at(
            "bill",
            when,
            json!({ "bill_id": Uuid::now_v7(), "number": format!("{prefix}-00000{n}"), "customer_id": customer,
                    "discount": 0, "paid_now": 0,
                    "lines": [{ "product_id": hinge, "description": "Door hinge", "quantity": 2, "unit": "pc", "unit_factor": 1, "unit_price": price }] }),
        )
    };
    push(
        &app,
        &owner,
        &[
            product(hinge, "1001", "Door hinge", 15_000, Some(12_000)),
            product(tap, "1004", "Water tap", 120_000, None),
            item(
                "stock_move",
                json!({ "move_id": Uuid::now_v7(), "direction": "in", "party": "Supplier", "reference": "GP-1", "note": null,
                        "lines": [{ "product_id": hinge, "quantity": 50, "unit_factor": 1 }] }),
            ),
            item(
                "customer_upsert",
                json!({ "id": customer, "name": "Ali Raza", "phone": "03007778889" }),
            ),
            bill(1, "2027-01-10T10:00:00Z", 50_000), // Rs 1,000
            bill(2, "2027-01-12T10:00:00Z", 25_000), // Rs 500
            at(
                "payment",
                "2027-01-14T10:00:00Z",
                json!({ "payment_id": Uuid::now_v7(), "customer_id": customer, "amount": 120_000, "method": "bank" }),
            ),
        ],
    )
    .await;
    World {
        app,
        owner,
        customer,
        hinge,
    }
}

async fn customer_token(app: &Router, db: &PgPool, shop_code: &str, phone: &str) -> String {
    let (status, _) = call(
        app,
        Method::POST,
        "/v1/customer/code",
        None,
        Some(json!({ "shop_code": shop_code, "phone": phone })),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let code: String = sqlx::query_scalar(
        "SELECT params->>0 FROM notifications WHERE template = 'login_code' ORDER BY created_at DESC LIMIT 1",
    )
    .fetch_one(db)
    .await
    .unwrap();
    let (status, body) = call(
        app,
        Method::POST,
        "/v1/customer/login",
        None,
        Some(json!({ "shop_code": shop_code, "phone": phone, "code": code })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["access_token"].as_str().unwrap().to_owned()
}

async fn website_key(app: &Router, owner: &str) -> String {
    let (status, body) = call(
        app,
        Method::POST,
        "/v1/integrations",
        Some(owner),
        Some(json!({ "name": "NPI website" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body["key"].as_str().unwrap().to_owned()
}

fn web_order(reference: &str, phone: &str, lines: Value) -> Value {
    json!({
        "reference": reference,
        "customer": { "name": "Web Buyer", "phone": phone, "city": "Sargodha", "address": "Street 1" },
        "lines": lines,
        "note": "Call before coming",
        "delivery_address": "Street 1, Sargodha",
    })
}

#[sqlx::test(migrations = "./migrations")]
async fn customers_see_bills_with_items_payments_and_products(db: PgPool) {
    let w = world(&db).await;
    let me = customer_token(&w.app, &db, "shop-a", "03007778889").await;

    let (status, bills) = call(&w.app, Method::GET, "/v1/customer/bills", Some(&me), None).await;
    assert_eq!(status, StatusCode::OK, "{bills}");
    let bills = bills.as_array().unwrap();
    assert_eq!(bills.len(), 2);
    // Newest first; the Rs 1,200 payment cleared the older bill and Rs 200
    // of the newer one.
    assert_eq!(bills[0]["total"], 50_000);
    assert_eq!(bills[0]["remaining"], 30_000);
    assert_eq!(bills[1]["remaining"], 0);
    assert_eq!(bills[1]["lines"][0]["description"], "Door hinge");
    assert_eq!(bills[1]["lines"][0]["amount"], 100_000);
    let (_, unpaid) = call(
        &w.app,
        Method::GET,
        "/v1/customer/bills?unpaid=true",
        Some(&me),
        None,
    )
    .await;
    assert_eq!(unpaid.as_array().unwrap().len(), 1);

    let (_, payments) = call(
        &w.app,
        Method::GET,
        "/v1/customer/payments",
        Some(&me),
        None,
    )
    .await;
    assert_eq!(payments[0]["amount"], 120_000);
    assert_eq!(payments[0]["method"], "bank");
    assert_eq!(payments[0]["reversed"], false);

    // Products: retail prices, stock only as yes / no, never costs.
    let (_, products) = call(
        &w.app,
        Method::GET,
        "/v1/customer/products",
        Some(&me),
        None,
    )
    .await;
    let hinge = products
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["code"] == "1001")
        .unwrap();
    assert_eq!(hinge["price"], 15_000);
    assert_eq!(hinge["in_stock"], true);
    assert!(hinge.get("cost_price").is_none() && hinge.get("stock").is_none());
    let tap = products
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["code"] == "1004")
        .unwrap();
    assert_eq!(tap["in_stock"], false);
    let (_, found) = call(
        &w.app,
        Method::GET,
        "/v1/customer/products?q=tap",
        Some(&me),
        None,
    )
    .await;
    assert_eq!(found.as_array().unwrap().len(), 1);

    // A trade customer sees wholesale prices.
    let (status, _) = call(
        &w.app,
        Method::PUT,
        &format!("/v1/customers/{}/recovery", w.customer),
        Some(&w.owner),
        Some(json!({ "frequency": null, "amount": null, "anchor": null, "marketing_opt_in": false, "price_tier": "wholesale" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, products) = call(
        &w.app,
        Method::GET,
        "/v1/customer/products?q=hinge",
        Some(&me),
        None,
    )
    .await;
    assert_eq!(products[0]["price"], 12_000);
    let (_, statement) = call(
        &w.app,
        Method::GET,
        "/v1/customer/statement",
        Some(&me),
        None,
    )
    .await;
    assert_eq!(statement["wholesale"], true);
    assert_eq!(statement["balance"], 30_000);
    // Unknown tiers are refused.
    let (status, _) = call(
        &w.app,
        Method::PUT,
        &format!("/v1/customers/{}/recovery", w.customer),
        Some(&w.owner),
        Some(json!({ "frequency": null, "amount": null, "anchor": null, "marketing_opt_in": false, "price_tier": "free" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[sqlx::test(migrations = "./migrations")]
async fn website_orders_arrive_once_and_follow_dispatch(db: PgPool) {
    let w = world(&db).await;
    let key = website_key(&w.app, &w.owner).await;
    assert!(key.starts_with("rtl_"));

    // Catalogue for the website: codes, prices, stock; no cost prices.
    let (status, catalog) = call(
        &w.app,
        Method::GET,
        "/v1/integration/products",
        Some(&key),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{catalog}");
    assert_eq!(catalog[0]["code"], "1001");
    assert_eq!(catalog[0]["stock"], 46); // 50 in, 2 + 2 sold
    assert_eq!(catalog[0]["retail_price"], 15_000);
    assert!(catalog[0].get("cost_price").is_none());

    // An existing customer orders on the website by phone.
    let order = web_order(
        "NPI-0001",
        "+92 300 7778889",
        json!([{ "code": "1001", "quantity": 12 }, { "code": "1004", "quantity": 1 }]),
    );
    let (status, placed) = call(
        &w.app,
        Method::POST,
        "/v1/integration/orders",
        Some(&key),
        Some(order.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{placed}");
    assert_eq!(placed["status"], "open");
    // Sending it again (network retry) does not make a second order.
    let (status, again) = call(
        &w.app,
        Method::POST,
        "/v1/integration/orders",
        Some(&key),
        Some(order),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(again["number"], placed["number"]);

    let (_, orders) = call(&w.app, Method::GET, "/v1/orders", Some(&w.owner), None).await;
    let orders = orders.as_array().unwrap();
    assert_eq!(orders.len(), 1);
    assert_eq!(orders[0]["channel"], "website");
    assert_eq!(orders[0]["customer_id"], w.customer.to_string());
    assert_eq!(orders[0]["delivery_address"], "Street 1, Sargodha");
    assert_eq!(orders[0]["lines"][0]["quantity"], 12);
    let id = orders[0]["id"].as_str().unwrap().to_owned();

    // A new phone number becomes a new customer.
    let (status, _) = call(
        &w.app,
        Method::POST,
        "/v1/integration/orders",
        Some(&key),
        Some(web_order(
            "NPI-0002",
            "0321-5556667",
            json!([{ "code": "1001", "quantity": 1 }]),
        )),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let new_customer: String =
        sqlx::query_scalar("SELECT name FROM customers WHERE phone = '03215556667'")
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(new_customer, "Web Buyer");

    // Dispatch steps: confirmed → dispatched → delivered, each told to the
    // customer on WhatsApp; impossible steps are refused.
    let step = |status: &'static str, note: Option<&'static str>| {
        let app = w.app.clone();
        let owner = w.owner.clone();
        let id = id.clone();
        async move {
            call(
                &app,
                Method::POST,
                &format!("/v1/orders/{id}/status"),
                Some(&owner),
                Some(json!({ "status": status, "note": note })),
            )
            .await
            .0
        }
    };
    assert_eq!(step("delivered", None).await, StatusCode::NO_CONTENT);
    assert_eq!(step("dispatched", None).await, StatusCode::CONFLICT);
    let (_, statuses) = call(
        &w.app,
        Method::GET,
        "/v1/integration/orders?references=NPI-0001,NPI-0002,NPI-9999",
        Some(&key),
        None,
    )
    .await;
    let statuses = statuses.as_array().unwrap();
    assert_eq!(statuses.len(), 2);
    assert_eq!(statuses[0]["status"], "delivered");

    let templates: Vec<String> = sqlx::query_scalar(
        "SELECT template FROM notifications WHERE recipient = '923007778889' ORDER BY created_at",
    )
    .fetch_all(&db)
    .await
    .unwrap();
    assert!(
        templates.contains(&"order_received".to_owned()),
        "{templates:?}"
    );
    assert!(
        templates.contains(&"order_delivered".to_owned()),
        "{templates:?}"
    );

    // The customer sees the website order in their app.
    let me = customer_token(&w.app, &db, "shop-a", "03007778889").await;
    let (_, mine) = call(&w.app, Method::GET, "/v1/customer/orders", Some(&me), None).await;
    assert_eq!(mine[0]["channel"], "website");
    assert_eq!(mine[0]["status"], "delivered");
    assert_eq!(mine[0]["lines"].as_array().unwrap().len(), 2);
}

#[sqlx::test(migrations = "./migrations")]
async fn dispatch_note_reaches_the_customer(db: PgPool) {
    let w = world(&db).await;
    let me = customer_token(&w.app, &db, "shop-a", "03007778889").await;
    let order_id = Uuid::now_v7();
    let (status, _) = call(
        &w.app,
        Method::POST,
        "/v1/customer/orders",
        Some(&me),
        Some(json!({ "order_id": order_id, "lines": [{ "product_id": w.hinge, "description": "Door hinge", "quantity": 24, "unit": "pc" }], "note": null })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    for (status, note) in [
        ("confirmed", None),
        (
            "dispatched",
            Some("Loader rickshaw, driver Aslam 0300 1234567"),
        ),
    ] {
        let (code, body) = call(
            &w.app,
            Method::POST,
            &format!("/v1/orders/{order_id}/status"),
            Some(&w.owner),
            Some(json!({ "status": status, "note": note })),
        )
        .await;
        assert_eq!(code, StatusCode::NO_CONTENT, "{status}: {body}");
    }
    let params: Value =
        sqlx::query_scalar("SELECT params FROM notifications WHERE template = 'order_dispatched'")
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(params[2], "Loader rickshaw, driver Aslam 0300 1234567");
    let (_, active) = call(
        &w.app,
        Method::GET,
        "/v1/orders?status=active",
        Some(&w.owner),
        None,
    )
    .await;
    assert_eq!(active[0]["status"], "dispatched");
    let (_, mine) = call(&w.app, Method::GET, "/v1/customer/orders", Some(&me), None).await;
    assert_eq!(
        mine[0]["status_note"],
        "Loader rickshaw, driver Aslam 0300 1234567"
    );
    // Bad input.
    for body in [
        json!({ "status": "open" }),
        json!({ "status": "shipped" }),
        json!({ "status": "cancelled", "note": "x".repeat(301) }),
    ] {
        let (code, _) = call(
            &w.app,
            Method::POST,
            &format!("/v1/orders/{order_id}/status"),
            Some(&w.owner),
            Some(body.clone()),
        )
        .await;
        assert_eq!(code, StatusCode::BAD_REQUEST, "{body}");
    }
    let (code, _) = call(
        &w.app,
        Method::GET,
        "/v1/orders?status=everything",
        Some(&w.owner),
        None,
    )
    .await;
    assert_eq!(code, StatusCode::BAD_REQUEST);
}

#[sqlx::test(migrations = "./migrations")]
async fn unconfirmed_orders_remind_the_shop_once(db: PgPool) {
    let w = world(&db).await;
    let (status, _) = call(
        &w.app,
        Method::PUT,
        "/v1/notification-recipients",
        Some(&w.owner),
        Some(json!([{ "event": "order_pending", "phone": "03214445556", "label": "Counter" }])),
    )
    .await;
    assert!(status.is_success());
    push(
        &w.app,
        &w.owner,
        &[item(
            "order",
            json!({ "order_id": Uuid::now_v7(), "customer_id": w.customer, "note": null,
                    "lines": [{ "product_id": null, "description": "Cement bag", "quantity": 10, "unit": "bag" }] }),
        )],
    )
    .await;
    // Not old enough yet.
    assert_eq!(
        retailos_server::recovery::run_order_reminders(&db)
            .await
            .unwrap(),
        0
    );
    sqlx::query(
        "INSERT INTO tenant_settings (tenant_id) SELECT id FROM tenants ON CONFLICT DO NOTHING",
    )
    .execute(&db)
    .await
    .unwrap();
    sqlx::query("UPDATE orders SET created_at = now() - interval '3 hours'")
        .execute(&db)
        .await
        .unwrap();
    assert_eq!(
        retailos_server::recovery::run_order_reminders(&db)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        retailos_server::recovery::run_order_reminders(&db)
            .await
            .unwrap(),
        0
    );
    let params: Value =
        sqlx::query_scalar("SELECT params FROM notifications WHERE template = 'order_pending'")
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(params[1], "Ali Raza");
}

#[sqlx::test(migrations = "./migrations")]
async fn website_keys_cannot_be_abused(db: PgPool) {
    let w = world(&db).await;
    shop(&db, "shop-b").await;
    let owner_b = login(&w.app, "shop-b", OWNER_PHONE, Uuid::now_v7())
        .await
        .access_token;
    let key = website_key(&w.app, &w.owner).await;
    let key_b = website_key(&w.app, &owner_b).await;

    // Only the owner manages keys; the key is never listed again.
    let cashier = login(&w.app, "shop-a", CASHIER_PHONE, Uuid::now_v7())
        .await
        .access_token;
    let manager_like = [cashier.as_str()];
    for token in manager_like {
        let (status, _) = call(&w.app, Method::GET, "/v1/integrations", Some(token), None).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, _) = call(
            &w.app,
            Method::POST,
            "/v1/integrations",
            Some(token),
            Some(json!({ "name": "x" })),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    let (_, keys) = call(
        &w.app,
        Method::GET,
        "/v1/integrations",
        Some(&w.owner),
        None,
    )
    .await;
    assert_eq!(keys.as_array().unwrap().len(), 1);
    assert!(!keys.to_string().contains(&key));
    // Shop B's owner cannot revoke shop A's key.
    let key_id = keys[0]["id"].as_str().unwrap();
    let (status, _) = call(
        &w.app,
        Method::POST,
        &format!("/v1/integrations/{key_id}/revoke"),
        Some(&owner_b),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // A key is not a staff or customer login.
    for path in [
        "/v1/orders",
        "/v1/customer/statement",
        "/v1/customer/bills",
        "/v1/reports/dashboard",
        "/v1/sync/pull?since=0",
        "/v1/integrations",
    ] {
        let (status, _) = call(&w.app, Method::GET, path, Some(&key), None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{path}");
    }
    let (status, _) = call(
        &w.app,
        Method::POST,
        "/v1/sync/push",
        Some(&key),
        Some(json!({ "mutations": [item("payment", json!({ "payment_id": Uuid::now_v7(), "customer_id": w.customer, "amount": 100 }))] })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // Staff and customer tokens are not keys.
    let me = customer_token(&w.app, &db, "shop-a", "03007778889").await;
    for token in [
        w.owner.as_str(),
        me.as_str(),
        "rtl_",
        "rtl_guess",
        "garbage",
    ] {
        let (status, _) = call(
            &w.app,
            Method::GET,
            "/v1/integration/products",
            Some(token),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{token}");
    }

    // Shop B's key sees only shop B (no products) and cannot read shop A's
    // website orders.
    let (status, _) = call(
        &w.app,
        Method::POST,
        "/v1/integration/orders",
        Some(&key),
        Some(web_order(
            "NPI-0001",
            "03007778889",
            json!([{ "code": "1001", "quantity": 1 }]),
        )),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let (_, b_products) = call(
        &w.app,
        Method::GET,
        "/v1/integration/products",
        Some(&key_b),
        None,
    )
    .await;
    assert!(b_products.as_array().unwrap().is_empty());
    let (_, b_status) = call(
        &w.app,
        Method::GET,
        "/v1/integration/orders?references=NPI-0001",
        Some(&key_b),
        None,
    )
    .await;
    assert!(b_status.as_array().unwrap().is_empty());
    // Shop A's product codes do not exist for shop B.
    let (status, _) = call(
        &w.app,
        Method::POST,
        "/v1/integration/orders",
        Some(&key_b),
        Some(web_order(
            "NPI-0001",
            "03007778889",
            json!([{ "code": "1001", "quantity": 1 }]),
        )),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Bad orders are refused before anything is written.
    for body in [
        web_order(
            "x'; DROP TABLE orders;--",
            "03001234567",
            json!([{ "code": "1001", "quantity": 1 }]),
        ),
        web_order(
            &"A".repeat(41),
            "03001234567",
            json!([{ "code": "1001", "quantity": 1 }]),
        ),
        web_order("NPI-0003", "12", json!([{ "code": "1001", "quantity": 1 }])),
        web_order("NPI-0003", "03001234567", json!([])),
        web_order(
            "NPI-0003",
            "03001234567",
            json!([{ "code": "1001", "quantity": 0 }]),
        ),
        web_order(
            "NPI-0003",
            "03001234567",
            json!([{ "code": "1001", "quantity": -5 }]),
        ),
        web_order(
            "NPI-0003",
            "03001234567",
            json!([{ "code": "1001", "quantity": 9_000_000_000_i64 }]),
        ),
        web_order(
            "NPI-0003",
            "03001234567",
            json!([{ "code": "no-such", "quantity": 1 }]),
        ),
        web_order(
            "NPI-0003",
            "03001234567",
            Value::Array(
                (0..101)
                    .map(|_| json!({ "code": "1001", "quantity": 1 }))
                    .collect(),
            ),
        ),
    ] {
        let (status, _) = call(
            &w.app,
            Method::POST,
            "/v1/integration/orders",
            Some(&key),
            Some(body.clone()),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }
    let mut long_name = web_order(
        "NPI-0003",
        "03001234567",
        json!([{ "code": "1001", "quantity": 1 }]),
    );
    long_name["customer"]["name"] = json!("n".repeat(201));
    let (status, _) = call(
        &w.app,
        Method::POST,
        "/v1/integration/orders",
        Some(&key),
        Some(long_name),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let orders: i64 = sqlx::query_scalar("SELECT count(*) FROM orders")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(orders, 1);
    let (status, _) = call(
        &w.app,
        Method::GET,
        "/v1/integration/orders?references=a,b'--",
        Some(&key),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // A website order never changes an existing customer's details.
    let mut renamed = web_order(
        "NPI-0004",
        "03007778889",
        json!([{ "code": "1001", "quantity": 1 }]),
    );
    renamed["customer"]["name"] = json!("Someone Else");
    let (status, _) = call(
        &w.app,
        Method::POST,
        "/v1/integration/orders",
        Some(&key),
        Some(renamed),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let name: String = sqlx::query_scalar("SELECT name FROM customers WHERE id = $1")
        .bind(w.customer)
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(name, "Ali Raza");

    // Revoked keys stop working at once.
    let (status, _) = call(
        &w.app,
        Method::POST,
        &format!("/v1/integrations/{key_id}/revoke"),
        Some(&w.owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(
        &w.app,
        Method::GET,
        "/v1/integration/products",
        Some(&key),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // At most five live keys per shop.
    for _ in 0..5 {
        website_key(&w.app, &w.owner).await;
    }
    let (status, _) = call(
        &w.app,
        Method::POST,
        "/v1/integrations",
        Some(&w.owner),
        Some(json!({ "name": "sixth" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
}

#[sqlx::test(migrations = "./migrations")]
async fn customers_only_see_their_own_records(db: PgPool) {
    let w = world(&db).await;
    // Another customer of the same shop with their own bill.
    let other = Uuid::now_v7();
    push(
        &w.app,
        &w.owner,
        &[item(
            "customer_upsert",
            json!({ "id": other, "name": "Other", "phone": "03119998887" }),
        )],
    )
    .await;
    let theirs = customer_token(&w.app, &db, "shop-a", "03119998887").await;
    let (_, bills) = call(
        &w.app,
        Method::GET,
        "/v1/customer/bills",
        Some(&theirs),
        None,
    )
    .await;
    assert!(bills.as_array().unwrap().is_empty());
    let (_, payments) = call(
        &w.app,
        Method::GET,
        "/v1/customer/payments",
        Some(&theirs),
        None,
    )
    .await;
    assert!(payments.as_array().unwrap().is_empty());
    // Search text is plain text, not a pattern or SQL.
    for q in ["%25", "_", "'%20OR%201=1--", &"a".repeat(101)] {
        let (status, body) = call(
            &w.app,
            Method::GET,
            &format!("/v1/customer/products?q={q}"),
            Some(&theirs),
            None,
        )
        .await;
        if q.len() > 100 {
            assert_eq!(status, StatusCode::BAD_REQUEST);
        } else {
            assert_eq!(status, StatusCode::OK);
            assert!(body.as_array().unwrap().len() <= 2, "{q}: {body}");
        }
    }
    // Staff tokens are not customer tokens.
    let (status, _) = call(
        &w.app,
        Method::GET,
        "/v1/customer/bills",
        Some(&w.owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}
