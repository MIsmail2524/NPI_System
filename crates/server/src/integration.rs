//! The shop's own website: integration keys (owner creates and revokes
//! them), product and stock list, website orders and their status.
//!
//! A key is not a staff login. It can only read the public catalogue, add
//! customers and place their orders, and read the status of orders it
//! placed. Customer account data (bills, payments) is never available with
//! a key: the website shows it only after the customer confirms their phone
//! with a WhatsApp code (customer sign-in).

use axum::Json;
use axum::extract::{FromRequestParts, Path, Query, State};
use axum::http::request::Parts;
use axum::http::{StatusCode, header};
use retailos_core::sync::{
    CustomerData, ItemStatus, Mutation, OrderData, OrderLine, PushItem, clean_phone,
};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::AppState;
use crate::auth::{AuthUser, Role, audit, token_hash};
use crate::error::{ApiError, ApiResult};

/// Every key starts with this, so leaked keys are easy to recognise.
pub const KEY_PREFIX: &str = "rtl_";
const MAX_ACTIVE_KEYS: i64 = 5;

async fn as_app(conn: &mut PgConnection) -> sqlx::Result<()> {
    sqlx::query("SET LOCAL ROLE retailos_app")
        .execute(conn)
        .await
        .map(|_| ())
}

// ------------------------------------------------------------------ keys

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct KeyView {
    pub id: Uuid,
    pub name: String,
    /// Last characters of the key, to tell keys apart.
    pub hint: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    pub last_used_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub revoked_at: Option<OffsetDateTime>,
}

#[derive(Debug, Deserialize)]
pub struct NewKey {
    pub name: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CreatedKey {
    pub id: Uuid,
    /// Shown once; only its hash is stored.
    pub key: String,
}

/// `GET /v1/integrations` (owner)
pub async fn list_keys(
    State(state): State<AppState>,
    auth: AuthUser,
) -> ApiResult<Json<Vec<KeyView>>> {
    auth.require(&[Role::Owner])?;
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let keys = sqlx::query_as(
        "SELECT id, name, hint, created_at, last_used_at, revoked_at FROM integration_keys
          ORDER BY created_at DESC",
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(keys))
}

/// `POST /v1/integrations` (owner) — create a website key.
pub async fn create_key(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(body): Json<NewKey>,
) -> ApiResult<(StatusCode, Json<CreatedKey>)> {
    auth.require(&[Role::Owner])?;
    let name = body.name.trim();
    if name.is_empty() || name.chars().count() > 60 {
        return Err(ApiError::BadRequest("name must be 1-60 characters".into()));
    }
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let active: i64 =
        sqlx::query_scalar("SELECT count(*) FROM integration_keys WHERE revoked_at IS NULL")
            .fetch_one(&mut *tx)
            .await?;
    if active >= MAX_ACTIVE_KEYS {
        return Err(ApiError::Conflict(
            "revoke an old key before adding another".into(),
        ));
    }
    let (secret, _) = crate::auth::new_token().map_err(ApiError::Internal)?;
    let key = format!("{KEY_PREFIX}{secret}");
    let hint: String = key.chars().skip(key.chars().count() - 4).collect();
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO integration_keys (id, tenant_id, name, key_hash, hint, created_by)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(id)
    .bind(auth.tenant_id)
    .bind(name)
    .bind(token_hash(&key))
    .bind(&hint)
    .bind(auth.user_id)
    .execute(&mut *tx)
    .await?;
    audit(
        &mut tx,
        auth.tenant_id,
        Some(auth.user_id),
        Some(auth.device_id),
        "integration_key_created",
        "integration_key",
        Some(id),
    )
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(CreatedKey { id, key })))
}

/// `POST /v1/integrations/{id}/revoke` (owner)
pub async fn revoke_key(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    auth.require(&[Role::Owner])?;
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let updated = sqlx::query(
        "UPDATE integration_keys SET revoked_at = now() WHERE id = $1 AND revoked_at IS NULL",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if updated == 0 {
        return Err(ApiError::NotFound);
    }
    audit(
        &mut tx,
        auth.tenant_id,
        Some(auth.user_id),
        Some(auth.device_id),
        "integration_key_revoked",
        "integration_key",
        Some(id),
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

// ------------------------------------------------------------------ website

/// A request signed with a live integration key.
#[derive(Debug, Clone, Copy)]
pub struct Website {
    pub key_id: Uuid,
    pub tenant_id: Uuid,
}

impl Website {
    /// Acting identity for the shared mutation logic.
    fn as_auth(&self) -> AuthUser {
        AuthUser {
            session_id: self.key_id,
            tenant_id: self.tenant_id,
            user_id: self.key_id,
            role: Role::Website,
            device_id: Uuid::nil(),
        }
    }
}

impl FromRequestParts<AppState> for Website {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let key = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .filter(|k| k.starts_with(KEY_PREFIX) && k.len() <= 80)
            .ok_or(ApiError::Unauthorized)?;
        let mut tx = state.db.begin().await?;
        as_app(&mut tx).await?;
        let row: Option<(Uuid, Uuid)> = sqlx::query_as("SELECT * FROM integration_access($1)")
            .bind(token_hash(key))
            .fetch_optional(&mut *tx)
            .await?;
        tx.commit().await?;
        let (key_id, tenant_id) = row.ok_or(ApiError::Unauthorized)?;
        Ok(Website { key_id, tenant_id })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct CatalogItem {
    /// The shop's product code (the website's SKU).
    pub code: String,
    pub name: String,
    /// Name in Urdu, if the shop gave one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_ur: Option<String>,
    pub category: Option<String>,
    pub unit: String,
    /// Paisa.
    pub retail_price: i64,
    pub wholesale_price: Option<i64>,
    /// In base units; never below zero.
    pub stock: i64,
    pub active: bool,
}

/// `GET /v1/integration/products` — every product with a code. No cost
/// prices.
pub async fn products(
    State(state): State<AppState>,
    site: Website,
) -> ApiResult<Json<Vec<CatalogItem>>> {
    let mut tx = state.begin_tenant(site.tenant_id).await?;
    let items = sqlx::query_as(
        "SELECT p.sku AS code, p.name, p.name_ur, p.category, p.base_unit AS unit, p.retail_price,
                p.wholesale_price, greatest(coalesce(s.quantity, 0), 0) AS stock, p.active
           FROM products p LEFT JOIN stock_balances s ON s.product_id = p.id
          WHERE p.sku IS NOT NULL AND p.sku <> ''
          ORDER BY p.sku LIMIT 10000",
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(items))
}

#[derive(Debug, Clone, Deserialize)]
pub struct WebsiteCustomer {
    pub name: String,
    pub phone: String,
    #[serde(default)]
    pub city: Option<String>,
    #[serde(default)]
    pub address: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WebsiteLine {
    /// Product code; unknown codes are refused.
    pub code: String,
    pub quantity: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WebsiteOrder {
    /// The website's own order code; sending it again is safe.
    pub reference: String,
    pub customer: WebsiteCustomer,
    pub lines: Vec<WebsiteLine>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub delivery_address: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct WebsiteOrderStatus {
    pub reference: String,
    pub number: i64,
    pub status: String,
    pub status_note: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

fn valid_reference(r: &str) -> bool {
    (1..=40).contains(&r.len())
        && r.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn short(value: Option<&str>, max: usize) -> Option<String> {
    value
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(|v| v.chars().take(max).collect())
}

async fn status_of(
    conn: &mut PgConnection,
    reference: &str,
) -> sqlx::Result<Option<WebsiteOrderStatus>> {
    sqlx::query_as(
        "SELECT i.external_ref AS reference, o.number, o.status, o.status_note, o.updated_at
           FROM integration_orders i JOIN orders o ON o.id = i.order_id
          WHERE i.external_ref = $1",
    )
    .bind(reference)
    .fetch_optional(conn)
    .await
}

/// The shop's customer with this phone (last 10 digits; the oldest if
/// several share it), or a new customer.
async fn customer_for(
    conn: &mut PgConnection,
    auth: &AuthUser,
    c: &WebsiteCustomer,
) -> ApiResult<Uuid> {
    let phone = clean_phone(&c.phone)
        .filter(|p| p.len() >= 10)
        .ok_or_else(|| ApiError::BadRequest("phone number is not valid".into()))?;
    let name = c.name.trim();
    if name.is_empty() || name.chars().count() > 200 {
        return Err(ApiError::BadRequest("name must be 1-200 characters".into()));
    }
    let existing: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM customers
          WHERE right(regexp_replace(phone, '[^0-9]', '', 'g'), 10) = right($1, 10)
          ORDER BY created_at LIMIT 1",
    )
    .bind(phone.trim_start_matches('+'))
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(id) = existing {
        return Ok(id);
    }
    let id = Uuid::now_v7();
    let item = PushItem {
        idempotency_key: id,
        occurred_at: OffsetDateTime::now_utc(),
        mutation: Mutation::CustomerUpsert(CustomerData {
            id,
            name: name.to_owned(),
            phone: Some(phone),
            address: short(c.address.as_deref(), 300),
            city: short(c.city.as_deref(), 100),
            ..CustomerData::default()
        }),
    };
    let (results, _) = crate::sync::apply_batch(conn, auth, std::slice::from_ref(&item)).await?;
    match results.first() {
        Some(r) if r.status == ItemStatus::Rejected => Err(ApiError::BadRequest(
            r.reason
                .clone()
                .unwrap_or_else(|| "customer refused".into()),
        )),
        _ => Ok(id),
    }
}

/// `POST /v1/integration/orders` — 201 with the order, or 200 with the
/// existing one when the reference was sent before.
pub async fn place_order(
    State(state): State<AppState>,
    site: Website,
    Json(o): Json<WebsiteOrder>,
) -> ApiResult<(StatusCode, Json<WebsiteOrderStatus>)> {
    if !valid_reference(&o.reference) {
        return Err(ApiError::BadRequest(
            "reference must be 1-40 letters, digits, - or _".into(),
        ));
    }
    if o.lines.is_empty() || o.lines.len() > 100 {
        return Err(ApiError::BadRequest("an order needs 1-100 lines".into()));
    }
    if o.lines
        .iter()
        .any(|l| l.quantity <= 0 || l.quantity > 1_000_000)
    {
        return Err(ApiError::BadRequest(
            "quantities must be 1-1,000,000".into(),
        ));
    }
    if o.note.as_ref().is_some_and(|n| n.chars().count() > 1_000)
        || o.delivery_address
            .as_ref()
            .is_some_and(|a| a.chars().count() > 300)
    {
        return Err(ApiError::BadRequest("note or address is too long".into()));
    }
    let auth = site.as_auth();
    let mut tx = state.begin_tenant(site.tenant_id).await?;
    // One website order at a time per shop, so a resend never races.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('website-orders' || $1::text))")
        .bind(site.tenant_id)
        .execute(&mut *tx)
        .await?;
    if let Some(existing) = status_of(&mut tx, &o.reference).await? {
        tx.commit().await?;
        return Ok((StatusCode::OK, Json(existing)));
    }
    let mut lines = Vec::with_capacity(o.lines.len());
    for line in &o.lines {
        let product: Option<(Uuid, String, String)> = sqlx::query_as(
            "SELECT id, name, base_unit FROM products WHERE sku = $1 AND active LIMIT 1",
        )
        .bind(line.code.trim())
        .fetch_optional(&mut *tx)
        .await?;
        let (id, name, unit) = product.ok_or_else(|| {
            ApiError::BadRequest(format!(
                "unknown product code {}",
                line.code.chars().take(40).collect::<String>()
            ))
        })?;
        lines.push(OrderLine {
            product_id: Some(id),
            description: name,
            quantity: line.quantity,
            unit,
        });
    }
    let customer_id = customer_for(&mut tx, &auth, &o.customer).await?;
    let order_id = Uuid::now_v7();
    let note = short(o.note.as_deref(), 1_000)
        .map(|n| format!("Website order {}: {n}", o.reference))
        .or_else(|| Some(format!("Website order {}", o.reference)));
    let item = PushItem {
        idempotency_key: order_id,
        occurred_at: OffsetDateTime::now_utc(),
        mutation: Mutation::Order(OrderData {
            order_id,
            customer_id,
            lines,
            note: note.map(|n| n.chars().take(1_000).collect()),
        }),
    };
    let (results, _) =
        crate::sync::apply_batch(&mut tx, &auth, std::slice::from_ref(&item)).await?;
    if let Some(r) = results.first()
        && r.status == ItemStatus::Rejected
    {
        return Err(ApiError::BadRequest(r.reason.clone().unwrap_or_default()));
    }
    sqlx::query("UPDATE orders SET delivery_address = $2 WHERE id = $1")
        .bind(order_id)
        .bind(short(o.delivery_address.as_deref(), 300))
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO integration_orders (tenant_id, external_ref, order_id, key_id)
         VALUES ($1, $2, $3, $4)",
    )
    .bind(site.tenant_id)
    .bind(&o.reference)
    .bind(order_id)
    .bind(site.key_id)
    .execute(&mut *tx)
    .await?;
    let placed = status_of(&mut tx, &o.reference)
        .await?
        .ok_or_else(|| ApiError::Internal(anyhow::anyhow!("website order vanished")))?;
    let latest = crate::sync::latest_seq(&mut tx, site.tenant_id).await?;
    tx.commit().await?;
    crate::sync::notify(&state, site.tenant_id, latest);
    Ok((StatusCode::CREATED, Json(placed)))
}

#[derive(Debug, Deserialize)]
pub struct StatusQuery {
    /// Comma-separated references, at most 100.
    pub references: String,
}

/// `GET /v1/integration/orders?references=A,B` — status of website orders.
/// Unknown references are left out.
pub async fn order_statuses(
    State(state): State<AppState>,
    site: Website,
    Query(q): Query<StatusQuery>,
) -> ApiResult<Json<Vec<WebsiteOrderStatus>>> {
    let refs: Vec<&str> = q
        .references
        .split(',')
        .map(str::trim)
        .filter(|r| !r.is_empty())
        .collect();
    if refs.len() > 100 || refs.iter().any(|r| !valid_reference(r)) {
        return Err(ApiError::BadRequest("up to 100 valid references".into()));
    }
    let mut tx = state.begin_tenant(site.tenant_id).await?;
    let rows = sqlx::query_as(
        "SELECT i.external_ref AS reference, o.number, o.status, o.status_note, o.updated_at
           FROM integration_orders i JOIN orders o ON o.id = i.order_id
          WHERE i.external_ref = ANY($1) ORDER BY i.created_at",
    )
    .bind(&refs)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn references_are_plain() {
        assert!(valid_reference("NPI-20261223-0001"));
        assert!(valid_reference("a_b"));
        assert!(!valid_reference(""));
        assert!(!valid_reference("x'; DROP TABLE orders;--"));
        assert!(!valid_reference(&"a".repeat(41)));
        assert!(!valid_reference("ا"));
    }

    #[test]
    fn short_trims_and_cuts() {
        assert_eq!(short(Some("  "), 5), None);
        assert_eq!(short(Some(" abcdef "), 3).as_deref(), Some("abc"));
        assert_eq!(short(None, 3), None);
    }
}
