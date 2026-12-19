//! NPI System API server.

pub mod config;
pub mod db;
pub mod installments;
pub mod ledger;
pub mod routes;

use std::time::Duration;

use axum::{Router, routing::get};
use sqlx::PgPool;
use tower_http::{limit::RequestBodyLimitLayer, timeout::TimeoutLayer, trace::TraceLayer};

/// Shared state handed to every request handler.
#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
}

/// Largest request body the API accepts (sync batches included).
const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;

pub fn app(state: AppState) -> Router {
    let v1 = Router::new().route("/health", get(routes::health::health));
    Router::new()
        .nest("/v1", v1)
        .layer(TraceLayer::new_for_http())
        .layer(TimeoutLayer::with_status_code(
            axum::http::StatusCode::REQUEST_TIMEOUT,
            Duration::from_secs(30),
        ))
        .layer(RequestBodyLimitLayer::new(MAX_BODY_BYTES))
        .with_state(state)
}
