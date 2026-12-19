//! Shared helpers for API tests.
#![allow(clippy::unwrap_used, dead_code)]

use std::sync::LazyLock;

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use http_body_util::BodyExt;
use retailos_server::auth::{TokenResponse, hash_password};
use retailos_server::{AppState, app};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

pub const PASSWORD: &str = "correct horse battery";

/// Hashing is deliberately slow; hash the shared test password once.
static PASSWORD_HASH: LazyLock<String> = LazyLock::new(|| hash_password(PASSWORD).unwrap());

pub struct Shop {
    pub tenant: Uuid,
    pub code: String,
    pub owner: Uuid,
    pub cashier: Uuid,
    pub agent: Uuid,
}

pub const OWNER_PHONE: &str = "03000000001";
pub const CASHIER_PHONE: &str = "03000000002";
pub const AGENT_PHONE: &str = "03000000003";

/// Create a shop with an owner, a cashier and an agent (privileged user).
pub async fn shop(db: &PgPool, code: &str) -> Shop {
    let s = Shop {
        tenant: Uuid::now_v7(),
        code: code.to_owned(),
        owner: Uuid::now_v7(),
        cashier: Uuid::now_v7(),
        agent: Uuid::now_v7(),
    };
    sqlx::query("INSERT INTO tenants (id, name, code) VALUES ($1, $2, $3)")
        .bind(s.tenant)
        .bind(format!("Shop {code}"))
        .bind(code)
        .execute(db)
        .await
        .unwrap();
    for (id, phone, role) in [
        (s.owner, OWNER_PHONE, "owner"),
        (s.cashier, CASHIER_PHONE, "cashier"),
        (s.agent, AGENT_PHONE, "agent"),
    ] {
        sqlx::query(
            "INSERT INTO users (id, tenant_id, name, phone, role, password_hash)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(id)
        .bind(s.tenant)
        .bind(format!("User {role}"))
        .bind(phone)
        .bind(role)
        .bind(PASSWORD_HASH.as_str())
        .execute(db)
        .await
        .unwrap();
    }
    s
}

pub fn router(db: PgPool) -> (Router, AppState) {
    let state = AppState::new(db);
    (app(state.clone()), state)
}

pub async fn call(
    app: &Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut req = Request::builder().method(method).uri(uri);
    if let Some(token) = token {
        req = req.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let req = match body {
        Some(body) => req
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap(),
        None => req.body(Body::empty()).unwrap(),
    };
    let response = app.clone().oneshot(req).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    (status, value)
}

pub async fn try_login(
    app: &Router,
    code: &str,
    phone: &str,
    password: &str,
    device: Uuid,
) -> (StatusCode, Value) {
    call(
        app,
        Method::POST,
        "/v1/auth/login",
        None,
        Some(json!({
            "shop_code": code,
            "phone": phone,
            "password": password,
            "device_id": device,
            "device_name": "Test device",
        })),
    )
    .await
}

pub async fn login(app: &Router, code: &str, phone: &str, device: Uuid) -> TokenResponse {
    let (status, body) = try_login(app, code, phone, PASSWORD, device).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    serde_json::from_value(body).unwrap()
}
