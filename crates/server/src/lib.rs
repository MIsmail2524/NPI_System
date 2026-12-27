//! RetailOS API server.

pub mod admin;
pub mod auth;
pub mod candela;
pub mod config;
pub mod customer;
pub mod db;
pub mod error;
pub mod installments;
pub mod integration;
pub mod ledger;
pub mod notify;
pub mod ratelimit;
pub mod recovery;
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

/// WhatsApp webhook secrets (from the environment; never stored in code).
#[derive(Clone, Default)]
pub struct WebhookConfig {
    /// `RETAILOS_WHATSAPP_VERIFY_TOKEN`: echoed back to Meta when subscribing.
    pub verify_token: Option<String>,
    /// `RETAILOS_WHATSAPP_APP_SECRET`: checks `X-Hub-Signature-256`.
    pub app_secret: Option<String>,
}

impl WebhookConfig {
    pub fn from_env() -> Self {
        let get = |key: &str| std::env::var(key).ok().filter(|v| !v.is_empty());
        Self {
            verify_token: get("RETAILOS_WHATSAPP_VERIFY_TOKEN"),
            app_secret: get("RETAILOS_WHATSAPP_APP_SECRET"),
        }
    }
}

/// Shared state handed to every request handler.
#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub changes: broadcast::Sender<ChangeHint>,
    pub webhook: WebhookConfig,
    /// `RETAILOS_ADMIN_TOKEN` (at least 32 characters) enables `/v1/admin/*`.
    pub admin_token: Option<String>,
    /// Sign-in and code requests allowed per address per minute
    /// (`RETAILOS_AUTH_RATE_PER_MIN`, default 30).
    pub auth_limit: std::sync::Arc<ratelimit::RateLimiter>,
    /// Website (integration key) requests per address per minute
    /// (`RETAILOS_SITE_RATE_PER_MIN`, default 600).
    pub site_limit: std::sync::Arc<ratelimit::RateLimiter>,
    /// `RETAILOS_TRUST_PROXY=1` when the API sits behind our own proxy
    /// (Caddy), so the forwarded client address can be used.
    pub trust_proxy: bool,
}

impl AppState {
    pub fn new(db: PgPool) -> Self {
        let (changes, _) = broadcast::channel(1024);
        Self {
            db,
            changes,
            webhook: WebhookConfig::from_env(),
            admin_token: std::env::var("RETAILOS_ADMIN_TOKEN")
                .ok()
                .filter(|t| t.len() >= 32),
            auth_limit: std::sync::Arc::new(ratelimit::RateLimiter::new(
                std::env::var("RETAILOS_AUTH_RATE_PER_MIN")
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(30),
            )),
            site_limit: std::sync::Arc::new(ratelimit::RateLimiter::new(
                std::env::var("RETAILOS_SITE_RATE_PER_MIN")
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(600),
            )),
            trust_proxy: std::env::var("RETAILOS_TRUST_PROXY")
                .is_ok_and(|v| v == "1" || v == "true"),
        }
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
        .route("/reports/dashboard", get(routes::reports::dashboard))
        .route("/reports/insights", get(routes::growth::insights))
        .route("/stock/movements", get(routes::growth::stock_movements))
        .route("/recovery/today", get(routes::growth::recovery_today))
        .route("/recovery/summary", get(routes::growth::recovery_summary))
        .route(
            "/customers/{id}/recovery",
            get(routes::growth::get_recovery_plan).put(routes::growth::set_recovery_plan),
        )
        .route(
            "/campaigns",
            get(routes::growth::campaigns).post(routes::growth::create_campaign),
        )
        .route("/reminders/run", post(routes::growth::run_reminders))
        .route(
            "/tasks",
            get(routes::growth::tasks).post(routes::growth::create_task),
        )
        .route("/tasks/{id}/done", post(routes::growth::finish_task))
        .route(
            "/notification-recipients",
            get(routes::notifications::recipients).put(routes::notifications::set_recipients),
        )
        .route(
            "/settings/whatsapp",
            axum::routing::put(routes::notifications::set_whatsapp),
        )
        .route("/notifications", get(routes::notifications::list))
        .route(
            "/notifications/{id}/retry",
            post(routes::notifications::retry),
        )
        .route(
            "/quotations",
            get(routes::quotes::quotations).post(routes::quotes::create_quotation),
        )
        .route(
            "/quotations/{id}/status",
            post(routes::quotes::set_quotation_status),
        )
        .route(
            "/quotations/{id}/send",
            post(routes::quotes::send_quotation),
        )
        .route(
            "/special-orders",
            get(routes::quotes::special_orders).post(routes::quotes::create_special_order),
        )
        .route(
            "/special-orders/{id}/status",
            post(routes::quotes::set_special_status),
        )
        .route("/orders", get(routes::notifications::orders))
        .route(
            "/orders/{id}/status",
            post(routes::notifications::set_order_status),
        )
        .route(
            "/staff",
            get(routes::staff::list).post(routes::staff::create),
        )
        .route("/staff/{id}/password", post(routes::staff::reset_password))
        .route("/staff/{id}/active", post(routes::staff::set_active))
        .route("/me/password", post(routes::staff::change_own_password))
        .route("/devices", get(routes::staff::devices))
        .route("/devices/{id}/revoke", post(routes::staff::revoke_device))
        .route(
            "/admin/shops",
            get(routes::admin::list).post(routes::admin::create),
        )
        .route(
            "/admin/shops/{code}",
            axum::routing::put(routes::admin::update),
        )
        .route(
            "/integrations",
            get(integration::list_keys).post(integration::create_key),
        )
        .route("/integrations/{id}/revoke", post(integration::revoke_key))
        .route("/customer/logout", post(customer::logout))
        .route("/customer/statement", get(customer::statement))
        .route("/customer/bills", get(customer::my_bills))
        .route("/customer/payments", get(customer::my_payments))
        .route("/customer/products", get(customer::shop_products))
        .route("/customer/history", get(routes::history::mine))
        .route("/history/sales", get(routes::history::sales))
        .route("/customers/{id}/history", get(routes::history::customer))
        .route(
            "/customer/orders",
            get(customer::my_orders).post(customer::place_order),
        )
        .route(
            "/webhooks/whatsapp",
            get(routes::notifications::webhook_verify).post(routes::notifications::webhook_receive),
        );
    // Sign-in and code endpoints get a per-address limit on top of the
    // per-account lockout.
    let limited = Router::new()
        .route("/auth/login", post(auth::login))
        .route("/auth/refresh", post(auth::refresh))
        .route("/customer/code", post(customer::request_code))
        .route("/customer/login", post(customer::login))
        .route_layer(axum::middleware::from_fn_with_state(
            state.clone(),
            ratelimit::limit_auth,
        ));
    let website = Router::new()
        .route("/integration/products", get(integration::products))
        .route(
            "/integration/orders",
            get(integration::order_statuses).post(integration::place_order),
        )
        .route_layer(axum::middleware::from_fn_with_state(
            state.clone(),
            ratelimit::limit_site,
        ));
    let v1 = v1.merge(limited).merge(website);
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
