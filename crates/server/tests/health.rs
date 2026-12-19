// Test helpers may panic on unexpected states; that is a test failure.
#![allow(clippy::unwrap_used)]

use std::time::Duration;

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use http_body_util::BodyExt;
use retailos_server::{AppState, app};
use sqlx::{PgPool, postgres::PgPoolOptions};
use tower::ServiceExt;

async fn get_health(state: AppState) -> (StatusCode, serde_json::Value) {
    let response = app(state)
        .oneshot(Request::get("/v1/health").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap())
}

#[sqlx::test(migrations = "./migrations")]
async fn health_is_ok_when_database_is_reachable(db: PgPool) {
    let (status, body) = get_health(AppState::new(db)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");
    assert_eq!(body["database"], "ok");
    assert_eq!(body["version"], retailos_core::VERSION);
}

#[tokio::test]
async fn health_is_degraded_when_database_is_unreachable() {
    // Port 1 is reserved and never has Postgres listening.
    let db = PgPoolOptions::new()
        .acquire_timeout(Duration::from_millis(500))
        .connect_lazy("postgres://nobody:nothing@127.0.0.1:1/none")
        .unwrap();
    let (status, body) = get_health(AppState::new(db)).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["status"], "degraded");
    assert_eq!(body["database"], "unreachable");
}
