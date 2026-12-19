//! Phase 8: staff management, plan limits, suspension and the platform
//! admin API.
#![allow(clippy::unwrap_used)]

mod common;

use axum::Router;
use axum::http::{Method, StatusCode};
use common::*;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

const ADMIN_TOKEN: &str = "admin-token-for-tests-0123456789abcdef";

fn admin_app(db: &PgPool) -> Router {
    let mut state = retailos_server::AppState::new(db.clone());
    state.admin_token = Some(ADMIN_TOKEN.into());
    retailos_server::app(state)
}

#[sqlx::test(migrations = "./migrations")]
async fn owners_and_managers_manage_staff_within_their_rights(db: PgPool) {
    shop(&db, "shop-a").await;
    let (app, _) = router(db.clone());
    let owner = login(&app, "shop-a", OWNER_PHONE, Uuid::now_v7())
        .await
        .access_token;
    let new = |name: &str, phone: &str, role: &str| json!({ "name": name, "phone": phone, "role": role, "password": "new staff password" });

    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/staff",
        Some(&owner),
        Some(new("Manager", "03000000010", "manager")),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let manager = login_with(&app, "03000000010", "new staff password").await;
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/staff",
        Some(&manager),
        Some(new("Cashier 2", "03000000011", "cashier")),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/staff",
        Some(&manager),
        Some(new("Boss 2", "03000000012", "manager")),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/staff",
        Some(&owner),
        Some(new("Twin", "03000000011", "agent")),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/staff",
        Some(&owner),
        Some(
            json!({ "name": "Weak", "phone": "03000000013", "role": "agent", "password": "short" }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let cashier = login(&app, "shop-a", CASHIER_PHONE, Uuid::now_v7())
        .await
        .access_token;
    let (status, _) = call(&app, Method::GET, "/v1/staff", Some(&cashier), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (_, list) = call(&app, Method::GET, "/v1/staff", Some(&owner), None).await;
    assert_eq!(list.as_array().unwrap().len(), 5);

    // User limit: 5 active users, limit 5.
    sqlx::query("UPDATE tenants SET max_users = 5")
        .execute(&db)
        .await
        .unwrap();
    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/staff",
        Some(&owner),
        Some(new("One more", "03000000014", "agent")),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"], "limit_reached");
}

async fn login_with(app: &Router, phone: &str, password: &str) -> String {
    let (status, body) = try_login(app, "shop-a", phone, password, Uuid::now_v7()).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["access_token"].as_str().unwrap().to_owned()
}

#[sqlx::test(migrations = "./migrations")]
async fn password_reset_and_deactivation_end_sessions(db: PgPool) {
    let s = shop(&db, "shop-a").await;
    let (app, _) = router(db.clone());
    let owner = login(&app, "shop-a", OWNER_PHONE, Uuid::now_v7())
        .await
        .access_token;
    let agent = login(&app, "shop-a", AGENT_PHONE, Uuid::now_v7())
        .await
        .access_token;

    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/v1/staff/{}/password", s.agent),
        Some(&owner),
        Some(json!({ "password": "a brand new password" })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        call(&app, Method::GET, "/v1/me", Some(&agent), None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        try_login(&app, "shop-a", AGENT_PHONE, PASSWORD, Uuid::now_v7())
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    let agent = login_with(&app, AGENT_PHONE, "a brand new password").await;

    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/v1/staff/{}/active", s.agent),
        Some(&owner),
        Some(json!({ "active": false })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        call(&app, Method::GET, "/v1/me", Some(&agent), None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    // The owner account cannot be managed through these endpoints.
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/v1/staff/{}/active", s.owner),
        Some(&owner),
        Some(json!({ "active": false })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrations = "./migrations")]
async fn own_password_change_signs_out_other_devices(db: PgPool) {
    shop(&db, "shop-a").await;
    let (app, _) = router(db);
    let here = login(&app, "shop-a", CASHIER_PHONE, Uuid::now_v7())
        .await
        .access_token;
    let elsewhere = login(&app, "shop-a", CASHIER_PHONE, Uuid::now_v7())
        .await
        .access_token;
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/me/password",
        Some(&here),
        Some(json!({ "current": "wrong", "new": "another long password" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/me/password",
        Some(&here),
        Some(json!({ "current": PASSWORD, "new": "another long password" })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        call(&app, Method::GET, "/v1/me", Some(&here), None).await.0,
        StatusCode::OK
    );
    assert_eq!(
        call(&app, Method::GET, "/v1/me", Some(&elsewhere), None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn device_limit_and_revocation(db: PgPool) {
    shop(&db, "shop-a").await;
    sqlx::query("UPDATE tenants SET max_devices = 2")
        .execute(&db)
        .await
        .unwrap();
    let (app, _) = router(db);
    let first = login(&app, "shop-a", OWNER_PHONE, Uuid::now_v7()).await;
    let second = login(&app, "shop-a", CASHIER_PHONE, Uuid::now_v7()).await;
    let (status, body) = try_login(&app, "shop-a", AGENT_PHONE, PASSWORD, Uuid::now_v7()).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"], "limit_reached");
    // Known devices keep working.
    login(&app, "shop-a", CASHIER_PHONE, second.device.id).await;

    let owner = first.access_token.as_str();
    let (_, devices) = call(&app, Method::GET, "/v1/devices", Some(owner), None).await;
    assert_eq!(devices.as_array().unwrap().len(), 2);
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/v1/devices/{}/revoke", first.device.id),
        Some(owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST); // not the device in use
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/v1/devices/{}/revoke", second.device.id),
        Some(owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        call(
            &app,
            Method::GET,
            "/v1/me",
            Some(&second.access_token),
            None
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    login(&app, "shop-a", AGENT_PHONE, Uuid::now_v7()).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn platform_admin_creates_lists_and_suspends_shops(db: PgPool) {
    let app = admin_app(&db);
    let shop = json!({
        "code": "Bilal-Traders", "name": "Bilal Traders", "owner_name": "Bilal",
        "owner_phone": "03001234567", "owner_password": "owner password 1", "plan": "starter",
    });
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/admin/shops",
        Some("wrong-token"),
        Some(shop.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, created) = call(
        &app,
        Method::POST,
        "/v1/admin/shops",
        Some(ADMIN_TOKEN),
        Some(shop.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["code"], "bilal-traders");
    assert_eq!(created["plan"], "starter");
    assert_eq!(created["active_users"], 1);
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/admin/shops",
        Some(ADMIN_TOKEN),
        Some(shop),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    let (status, body) = try_login(
        &app,
        "bilal-traders",
        "03001234567",
        "owner password 1",
        Uuid::now_v7(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let token = body["access_token"].as_str().unwrap().to_owned();

    let (status, updated) = call(
        &app,
        Method::PUT,
        "/v1/admin/shops/bilal-traders",
        Some(ADMIN_TOKEN),
        Some(json!({ "suspended": true, "plan": "pro" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["suspended"], true);
    assert_eq!(
        call(&app, Method::GET, "/v1/me", Some(&token), None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    let (status, body) = try_login(
        &app,
        "bilal-traders",
        "03001234567",
        "owner password 1",
        Uuid::now_v7(),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"], "shop_suspended");

    call(
        &app,
        Method::PUT,
        "/v1/admin/shops/bilal-traders",
        Some(ADMIN_TOKEN),
        Some(json!({ "suspended": false })),
    )
    .await;
    assert_eq!(
        try_login(
            &app,
            "bilal-traders",
            "03001234567",
            "owner password 1",
            Uuid::now_v7()
        )
        .await
        .0,
        StatusCode::OK
    );

    let (_, list) = call(
        &app,
        Method::GET,
        "/v1/admin/shops",
        Some(ADMIN_TOKEN),
        None,
    )
    .await;
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["plan"], "pro");

    // Without RETAILOS_ADMIN_TOKEN the admin API does not exist.
    let (plain, _) = router(db);
    assert_eq!(
        call(
            &plain,
            Method::GET,
            "/v1/admin/shops",
            Some(ADMIN_TOKEN),
            None
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
}
