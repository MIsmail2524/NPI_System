//! NPI System API server.

pub mod admin;
pub mod auth;
pub mod config;
pub mod db;
pub mod error;
pub mod installments;
pub mod ledger;
pub mod routes;
pub mod sync;

use std::time::Duration;

use axum::Router;
use axum::routing::{get, post};
use sqlx::{PgPool, Postgres, Transaction};
use tokio::sync::broadcast;
use tower_http::{limit::RequestBodyLimitLayer, timeout::TimeoutLayer, trace::TraceLayer};
use uuid::Uuid;

/// "Tenant X has changes up to seq N" — pushed to connected clients.
#[derive(Debug, Clone, Copy)]
pub struct ChangeHint {
    pub tenant_id: Uuid,
    pub latest_seq: i64,
}

/// Shared state handed to every request handler.
#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub changes: broadcast::Sender<ChangeHint>,
}

impl AppState {
    pub fn new(db: PgPool) -> Self {
        let (changes, _) = broadcast::channel(1024);
        Self { db, changes }
    }

    /// Transaction scoped to one tenant (see [`db::begin_tenant`]).
    pub async fn begin_tenant(
        &self,
        tenant_id: Uuid,
    ) -> sqlx::Result<Transaction<'static, Postgres>> {
        db::begin_tenant(&self.db, tenant_id).await
    }
}

/// Largest request body the API accepts (sync batches included).
const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;

pub fn app(state: AppState) -> Router {
    let v1 = Router::new()
        .route("/health", get(routes::health::health))
        .route("/auth/login", post(auth::login))
        .route("/auth/refresh", post(auth::refresh))
        .route("/auth/logout", post(auth::logout))
        .route("/me", get(auth::me))
        .route("/sync/push", post(sync::push))
        .route("/sync/pull", get(sync::pull))
        .route("/stream", get(sync::stream))
        .route(
            "/settings",
            get(routes::settings::get).put(routes::settings::put),
        )
        .route("/reports/day", get(routes::reports::day))
        .route("/reports/promises", get(routes::reports::promises))
        .route("/reports/dashboard", get(routes::reports::dashboard));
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
