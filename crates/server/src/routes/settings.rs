//! Per-shop settings: discount limit and receipt text.

use axum::Json;
use axum::extract::State;
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::auth::{AuthUser, Role, audit};
use crate::error::{ApiError, ApiResult};

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Settings {
    pub shop_name: String,
    pub cashier_discount_bps: i32,
    pub receipt_header: String,
    pub receipt_footer: String,
    /// Characters per line: 32 (58 mm), 42 or 48 (80 mm).
    pub receipt_width: i32,
    /// WhatsApp payment reminders to customers on their due dates.
    pub payment_reminders: bool,
    /// Shop-local hour after which the day's reminders go out.
    pub reminder_hour: i32,
    /// Shop and godown names offered on stock in / out.
    pub stock_locations: Vec<String>,
    /// Remind the shop on WhatsApp about orders not confirmed after this
    /// many hours (0 = never).
    pub order_reminder_hours: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SettingsUpdate {
    pub cashier_discount_bps: i32,
    pub receipt_header: String,
    pub receipt_footer: String,
    pub receipt_width: i32,
    /// Left out by older clients: the stored value is kept.
    #[serde(default)]
    pub payment_reminders: Option<bool>,
    #[serde(default)]
    pub reminder_hour: Option<i32>,
    #[serde(default)]
    pub stock_locations: Option<Vec<String>>,
    #[serde(default)]
    pub order_reminder_hours: Option<i32>,
}

/// `GET /v1/settings`
pub async fn get(State(state): State<AppState>, auth: AuthUser) -> ApiResult<Json<Settings>> {
    auth.require(&[Role::Owner, Role::Manager, Role::Cashier, Role::Agent])?;
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let settings: Settings = sqlx::query_as(
        "SELECT t.name AS shop_name,
                coalesce(s.cashier_discount_bps, 200) AS cashier_discount_bps,
                coalesce(s.receipt_header, '') AS receipt_header,
                coalesce(s.receipt_footer, 'Thank you!') AS receipt_footer,
                coalesce(s.receipt_width, 48) AS receipt_width,
                coalesce(s.payment_reminders, false) AS payment_reminders,
                coalesce(s.reminder_hour, 10) AS reminder_hour,
                coalesce(s.stock_locations, '{}') AS stock_locations,
                coalesce(s.order_reminder_hours, 2) AS order_reminder_hours
           FROM tenants t LEFT JOIN tenant_settings s ON s.tenant_id = t.id
          WHERE t.id = $1",
    )
    .bind(auth.tenant_id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(settings))
}

/// `PUT /v1/settings` (owner only)
pub async fn put(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(update): Json<SettingsUpdate>,
) -> ApiResult<Json<Settings>> {
    auth.require(&[Role::Owner])?;
    if !(0..=10_000).contains(&update.cashier_discount_bps)
        || ![32, 42, 48].contains(&update.receipt_width)
        || update.receipt_header.chars().count() > 500
        || update.receipt_footer.chars().count() > 500
        || update.reminder_hour.is_some_and(|h| !(0..=23).contains(&h))
        || update
            .order_reminder_hours
            .is_some_and(|h| !(0..=72).contains(&h))
        || update.stock_locations.as_ref().is_some_and(|l| {
            l.len() > 20
                || l.iter()
                    .any(|n| n.trim().is_empty() || n.trim().chars().count() > 60)
        })
    {
        return Err(ApiError::BadRequest("invalid settings".into()));
    }
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    sqlx::query(
        "INSERT INTO tenant_settings (tenant_id, cashier_discount_bps, receipt_header, receipt_footer,
                                      receipt_width, payment_reminders, reminder_hour, stock_locations,
                                      order_reminder_hours)
         VALUES ($1, $2, $3, $4, $5, coalesce($6, false), coalesce($7, 10), coalesce($8, '{}'),
                 coalesce($9, 2))
         ON CONFLICT (tenant_id) DO UPDATE SET
             cashier_discount_bps = EXCLUDED.cashier_discount_bps,
             receipt_header = EXCLUDED.receipt_header,
             receipt_footer = EXCLUDED.receipt_footer,
             receipt_width = EXCLUDED.receipt_width,
             payment_reminders = coalesce($6, tenant_settings.payment_reminders),
             reminder_hour = coalesce($7, tenant_settings.reminder_hour),
             stock_locations = coalesce($8, tenant_settings.stock_locations),
             order_reminder_hours = coalesce($9, tenant_settings.order_reminder_hours),
             updated_at = now()",
    )
    .bind(auth.tenant_id)
    .bind(update.cashier_discount_bps)
    .bind(&update.receipt_header)
    .bind(&update.receipt_footer)
    .bind(update.receipt_width)
    .bind(update.payment_reminders)
    .bind(update.reminder_hour)
    .bind(
        update
            .stock_locations
            .as_ref()
            .map(|l| l.iter().map(|n| n.trim().to_owned()).collect::<Vec<_>>()),
    )
    .bind(update.order_reminder_hours)
    .execute(&mut *tx)
    .await?;
    audit(
        &mut tx,
        auth.tenant_id,
        Some(auth.user_id),
        Some(auth.device_id),
        "settings_changed",
        "tenant",
        Some(auth.tenant_id),
    )
    .await?;
    tx.commit().await?;
    get(State(state), auth).await
}
