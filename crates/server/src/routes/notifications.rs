//! Notification recipients, message log, orders queue and the WhatsApp
//! webhook.

use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::AppState;
use crate::auth::{AuthUser, Role, audit};
use crate::error::{ApiError, ApiResult};
use crate::notify;

const STAFF: &[Role] = &[Role::Owner, Role::Manager, Role::Cashier];
const MANAGERS: &[Role] = &[Role::Owner, Role::Manager];
const EVENTS: &[&str] = &[
    "order_placed",
    "payment_received",
    "day_closed",
    "low_stock",
    "order_pending",
];

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Recipient {
    pub event: String,
    pub phone: String,
    pub label: String,
}

/// `GET /v1/notification-recipients`
pub async fn recipients(
    State(state): State<AppState>,
    auth: AuthUser,
) -> ApiResult<Json<Vec<Recipient>>> {
    auth.require(MANAGERS)?;
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let rows = sqlx::query_as(
        "SELECT event, phone, label FROM notification_recipients ORDER BY event, phone",
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

/// `PUT /v1/notification-recipients` — replaces the whole list (owner).
pub async fn set_recipients(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(list): Json<Vec<Recipient>>,
) -> ApiResult<Json<Vec<Recipient>>> {
    auth.require(&[Role::Owner])?;
    if list.len() > 50 {
        return Err(ApiError::BadRequest("at most 50 recipients".into()));
    }
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    sqlx::query("DELETE FROM notification_recipients")
        .execute(&mut *tx)
        .await?;
    for r in &list {
        if !EVENTS.contains(&r.event.as_str()) {
            return Err(ApiError::BadRequest(format!("unknown event {}", r.event)));
        }
        let phone = notify::normalize_phone(&r.phone)
            .ok_or_else(|| ApiError::BadRequest(format!("invalid phone {}", r.phone)))?;
        sqlx::query(
            "INSERT INTO notification_recipients (id, tenant_id, event, phone, label)
             VALUES ($1, $2, $3, $4, $5) ON CONFLICT DO NOTHING",
        )
        .bind(Uuid::now_v7())
        .bind(auth.tenant_id)
        .bind(&r.event)
        .bind(phone)
        .bind(r.label.trim())
        .execute(&mut *tx)
        .await?;
    }
    audit(
        &mut tx,
        auth.tenant_id,
        Some(auth.user_id),
        Some(auth.device_id),
        "recipients_changed",
        "tenant",
        Some(auth.tenant_id),
    )
    .await?;
    tx.commit().await?;
    recipients(State(state), auth).await
}

#[derive(Debug, Deserialize)]
pub struct WhatsAppNumber {
    /// Phone number id from Meta's WhatsApp Manager (digits).
    pub phone_number_id: String,
}

/// `PUT /v1/settings/whatsapp` (owner)
pub async fn set_whatsapp(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(body): Json<WhatsAppNumber>,
) -> ApiResult<StatusCode> {
    auth.require(&[Role::Owner])?;
    let id = body.phone_number_id.trim();
    if !(5..=30).contains(&id.len()) || !id.chars().all(|c| c.is_ascii_digit()) {
        return Err(ApiError::BadRequest(
            "phone number id must be digits".into(),
        ));
    }
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    sqlx::query(
        "INSERT INTO tenant_settings (tenant_id, whatsapp_phone_number_id) VALUES ($1, $2)
         ON CONFLICT (tenant_id) DO UPDATE SET whatsapp_phone_number_id = EXCLUDED.whatsapp_phone_number_id,
                                               updated_at = now()",
    )
    .bind(auth.tenant_id)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Notification {
    pub id: Uuid,
    pub event: String,
    pub recipient: String,
    pub template: String,
    pub status: String,
    pub attempts: i32,
    pub last_error: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

/// `GET /v1/notifications` — latest 200 messages (owner, manager).
pub async fn list(
    State(state): State<AppState>,
    auth: AuthUser,
) -> ApiResult<Json<Vec<Notification>>> {
    auth.require(MANAGERS)?;
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let rows = sqlx::query_as(
        "SELECT id, event, recipient, template, status, attempts, last_error, created_at
           FROM notifications ORDER BY created_at DESC LIMIT 200",
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

/// `POST /v1/notifications/{id}/retry` — send a failed message again.
pub async fn retry(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    auth.require(MANAGERS)?;
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let updated = sqlx::query(
        "UPDATE notifications SET status = 'pending', attempts = 0, next_attempt_at = now()
          WHERE id = $1 AND status = 'failed'",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    tx.commit().await?;
    if updated == 0 {
        return Err(ApiError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}

// ------------------------------------------------------------------ orders

#[derive(Debug, Deserialize)]
pub struct OrdersQuery {
    /// One status, or `active` (open, confirmed or dispatched). Default open.
    pub status: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderView {
    pub id: Uuid,
    pub number: i64,
    pub customer_id: Uuid,
    pub customer_name: String,
    pub customer_phone: Option<String>,
    pub channel: String,
    pub status: String,
    pub note: Option<String>,
    pub delivery_address: Option<String>,
    pub status_note: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    pub lines: Vec<OrderLineView>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct OrderLineView {
    pub description: String,
    pub quantity: i64,
    pub unit: String,
}

#[derive(sqlx::FromRow)]
struct OrderRow {
    id: Uuid,
    number: i64,
    customer_id: Uuid,
    customer_name: String,
    customer_phone: Option<String>,
    channel: String,
    status: String,
    note: Option<String>,
    delivery_address: Option<String>,
    status_note: Option<String>,
    created_at: OffsetDateTime,
}

const STATUSES: &[&str] = &[
    "open",
    "confirmed",
    "dispatched",
    "delivered",
    "fulfilled",
    "cancelled",
];

/// `GET /v1/orders?status=open`
pub async fn orders(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<OrdersQuery>,
) -> ApiResult<Json<Vec<OrderView>>> {
    auth.require(STAFF)?;
    let status = q.status.unwrap_or_else(|| "open".into());
    let wanted: Vec<&str> = match status.as_str() {
        "active" => vec!["open", "confirmed", "dispatched"],
        s if STATUSES.contains(&s) => vec![s],
        _ => return Err(ApiError::BadRequest("unknown order status".into())),
    };
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let rows: Vec<OrderRow> = sqlx::query_as(
        "SELECT o.id, o.number, o.customer_id, c.name AS customer_name, c.phone AS customer_phone,
                o.channel, o.status, o.note, o.delivery_address, o.status_note, o.created_at
           FROM orders o JOIN customers c ON c.id = o.customer_id
          WHERE o.status = ANY($1) ORDER BY o.created_at DESC LIMIT 200",
    )
    .bind(&wanted)
    .fetch_all(&mut *tx)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let lines = sqlx::query_as(
            "SELECT description, quantity, unit FROM order_lines WHERE order_id = $1 ORDER BY line_no",
        )
        .bind(r.id)
        .fetch_all(&mut *tx)
        .await?;
        out.push(OrderView {
            id: r.id,
            number: r.number,
            customer_id: r.customer_id,
            customer_name: r.customer_name,
            customer_phone: r.customer_phone,
            channel: r.channel,
            status: r.status,
            note: r.note,
            delivery_address: r.delivery_address,
            status_note: r.status_note,
            created_at: r.created_at,
            lines,
        });
    }
    tx.commit().await?;
    Ok(Json(out))
}

#[derive(Debug, Deserialize)]
pub struct OrderStatus {
    pub status: String,
    /// Shown to the customer: vehicle and driver when dispatched, the reason
    /// when cancelled.
    #[serde(default)]
    pub note: Option<String>,
}

/// Which step may follow which. Ready for pickup (`fulfilled`) is the
/// counter-sale path; confirmed → dispatched → delivered is delivery.
pub fn may_move(from: &str, to: &str) -> bool {
    matches!(
        (from, to),
        (
            "open",
            "confirmed" | "dispatched" | "fulfilled" | "delivered" | "cancelled"
        ) | (
            "confirmed",
            "dispatched" | "fulfilled" | "delivered" | "cancelled"
        ) | ("dispatched", "delivered" | "cancelled")
            | ("fulfilled", "delivered")
    )
}

/// WhatsApp template telling the customer about a step, if any.
fn customer_template(status: &str) -> Option<&'static str> {
    match status {
        "confirmed" => Some("order_confirmed"),
        "dispatched" => Some("order_dispatched"),
        "delivered" => Some("order_delivered"),
        "fulfilled" => Some("order_ready"),
        "cancelled" => Some("order_cancelled"),
        _ => None,
    }
}

/// `POST /v1/orders/{id}/status` — move an order to its next step and tell
/// the customer on WhatsApp.
pub async fn set_order_status(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(body): Json<OrderStatus>,
) -> ApiResult<StatusCode> {
    auth.require(STAFF)?;
    let note = body
        .note
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty());
    if !STATUSES.contains(&body.status.as_str()) || body.status == "open" {
        return Err(ApiError::BadRequest("unknown order status".into()));
    }
    if note.is_some_and(|n| n.chars().count() > 300) {
        return Err(ApiError::BadRequest("note is too long".into()));
    }
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let row: Option<(String, i64, String, Option<String>)> = sqlx::query_as(
        "SELECT o.status, o.number, c.name, c.phone FROM orders o
           JOIN customers c ON c.id = o.customer_id
          WHERE o.id = $1 FOR UPDATE OF o",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let (from, number, name, phone) = row.ok_or(ApiError::NotFound)?;
    if !may_move(&from, &body.status) {
        return Err(ApiError::Conflict(format!(
            "an order that is {from} cannot become {}",
            body.status
        )));
    }
    sqlx::query(
        "UPDATE orders SET status = $2, status_note = coalesce($3, status_note), updated_at = now()
          WHERE id = $1",
    )
    .bind(id)
    .bind(&body.status)
    .bind(note)
    .execute(&mut *tx)
    .await?;
    if let (Some(template), Some(phone)) = (customer_template(&body.status), phone) {
        let mut params = vec![name, number.to_string()];
        if matches!(body.status.as_str(), "dispatched" | "cancelled") {
            params.push(note.unwrap_or("-").to_owned());
        }
        notify::enqueue(
            &mut tx,
            auth.tenant_id,
            id,
            &format!("order_{}", body.status),
            &phone,
            template,
            &params,
        )
        .await?;
    }
    audit(
        &mut tx,
        auth.tenant_id,
        Some(auth.user_id),
        Some(auth.device_id),
        &format!("order_{}", body.status),
        "order",
        Some(id),
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

// ------------------------------------------------------------------ webhook

#[derive(Debug, Deserialize)]
pub struct VerifyQuery {
    #[serde(rename = "hub.mode")]
    pub mode: Option<String>,
    #[serde(rename = "hub.verify_token")]
    pub verify_token: Option<String>,
    #[serde(rename = "hub.challenge")]
    pub challenge: Option<String>,
}

/// `GET /v1/webhooks/whatsapp` — Meta's subscription check.
pub async fn webhook_verify(
    State(state): State<AppState>,
    Query(q): Query<VerifyQuery>,
) -> Result<String, StatusCode> {
    match (
        &state.webhook.verify_token,
        q.mode.as_deref(),
        q.verify_token,
        q.challenge,
    ) {
        (Some(expected), Some("subscribe"), Some(given), Some(challenge)) if *expected == given => {
            Ok(challenge)
        }
        _ => Err(StatusCode::FORBIDDEN),
    }
}

/// `POST /v1/webhooks/whatsapp` — delivery statuses, signed by Meta.
pub async fn webhook_receive(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> StatusCode {
    let Some(secret) = state.webhook.app_secret.as_deref() else {
        return StatusCode::SERVICE_UNAVAILABLE;
    };
    let signature = headers
        .get("x-hub-signature-256")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !notify::signature_valid(secret, &body, signature) {
        return StatusCode::UNAUTHORIZED;
    }
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(&body) else {
        return StatusCode::BAD_REQUEST;
    };
    match notify::webhook_event(&state.db, &value).await {
        Ok(_) => StatusCode::OK,
        Err(err) => {
            tracing::error!(%err, "webhook processing failed");
            StatusCode::INTERNAL_SERVER_ERROR
        }
    }
}
