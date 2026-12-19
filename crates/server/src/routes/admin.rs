//! Platform operator API (the business selling RetailOS), protected by
//! `RETAILOS_ADMIN_TOKEN`. Not available to any shop account.

use axum::Json;
use axum::extract::{FromRequestParts, Path, State};
use axum::http::request::Parts;
use axum::http::{StatusCode, header};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::AppState;
use crate::admin::{AdminError, create_shop};
use crate::error::{ApiError, ApiResult};

const PLANS: &[&str] = &["starter", "standard", "pro"];

/// Caller presented the platform admin token.
pub struct PlatformAdmin;

fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

impl FromRequestParts<AppState> for PlatformAdmin {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let expected = state.admin_token.as_deref().ok_or(ApiError::NotFound)?;
        let given = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .unwrap_or("");
        if same(given.as_bytes(), expected.as_bytes()) {
            Ok(PlatformAdmin)
        } else {
            Err(ApiError::Unauthorized)
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct NewShop {
    pub code: String,
    pub name: String,
    pub owner_name: String,
    pub owner_phone: String,
    pub owner_password: String,
    pub plan: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShopSummary {
    pub id: Uuid,
    pub code: Option<String>,
    pub name: String,
    pub plan: String,
    pub max_devices: i32,
    pub max_users: i32,
    pub suspended: bool,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    pub active_users: i64,
    pub active_devices: i64,
    pub customers: i64,
}

#[derive(sqlx::FromRow)]
struct TenantRow {
    id: Uuid,
    code: Option<String>,
    name: String,
    plan: String,
    max_devices: i32,
    max_users: i32,
    suspended: bool,
    created_at: OffsetDateTime,
}

async fn summary(state: &AppState, t: TenantRow) -> ApiResult<ShopSummary> {
    // Counts need the shop's context (row-level security).
    let mut tx = state.begin_tenant(t.id).await?;
    let (active_users, active_devices, customers): (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM users WHERE active),
                (SELECT count(*) FROM devices WHERE revoked_at IS NULL),
                (SELECT count(*) FROM customers)",
    )
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(ShopSummary {
        id: t.id,
        code: t.code,
        name: t.name,
        plan: t.plan,
        max_devices: t.max_devices,
        max_users: t.max_users,
        suspended: t.suspended,
        created_at: t.created_at,
        active_users,
        active_devices,
        customers,
    })
}

const TENANT_COLUMNS: &str = "SELECT id, code, name, plan, max_devices, max_users,
        suspended_at IS NOT NULL AS suspended, created_at FROM tenants";

/// `GET /v1/admin/shops`
pub async fn list(
    State(state): State<AppState>,
    _: PlatformAdmin,
) -> ApiResult<Json<Vec<ShopSummary>>> {
    let rows: Vec<TenantRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{TENANT_COLUMNS} ORDER BY created_at"
    )))
    .fetch_all(&state.db)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        out.push(summary(&state, row).await?);
    }
    Ok(Json(out))
}

/// `POST /v1/admin/shops`
pub async fn create(
    State(state): State<AppState>,
    _: PlatformAdmin,
    Json(new): Json<NewShop>,
) -> ApiResult<(StatusCode, Json<ShopSummary>)> {
    let plan = new.plan.unwrap_or_else(|| "standard".into());
    if !PLANS.contains(&plan.as_str()) {
        return Err(ApiError::BadRequest("unknown plan".into()));
    }
    let id = create_shop(
        &state.db,
        &new.code,
        &new.name,
        &new.owner_name,
        &new.owner_phone,
        &new.owner_password,
    )
    .await
    .map_err(|e| match e {
        AdminError::Invalid(m) => ApiError::Conflict(m),
        AdminError::Other(e) => ApiError::BadRequest(e.to_string()),
        AdminError::Db(e) => e.into(),
    })?;
    sqlx::query("UPDATE tenants SET plan = $2 WHERE id = $1")
        .bind(id)
        .bind(&plan)
        .execute(&state.db)
        .await?;
    let row: TenantRow = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{TENANT_COLUMNS} WHERE id = $1"
    )))
    .bind(id)
    .fetch_one(&state.db)
    .await?;
    Ok((StatusCode::CREATED, Json(summary(&state, row).await?)))
}

#[derive(Debug, Deserialize)]
pub struct ShopUpdate {
    pub plan: Option<String>,
    pub max_devices: Option<i32>,
    pub max_users: Option<i32>,
    /// true suspends (all staff and customer sessions stop), false restores.
    pub suspended: Option<bool>,
}

/// `PUT /v1/admin/shops/{code}`
pub async fn update(
    State(state): State<AppState>,
    _: PlatformAdmin,
    Path(code): Path<String>,
    Json(u): Json<ShopUpdate>,
) -> ApiResult<Json<ShopSummary>> {
    if u.plan.as_deref().is_some_and(|p| !PLANS.contains(&p))
        || u.max_devices.is_some_and(|n| !(1..=1000).contains(&n))
        || u.max_users.is_some_and(|n| !(1..=1000).contains(&n))
    {
        return Err(ApiError::BadRequest("invalid plan or limits".into()));
    }
    let updated = sqlx::query(
        "UPDATE tenants SET
             plan = coalesce($2, plan),
             max_devices = coalesce($3, max_devices),
             max_users = coalesce($4, max_users),
             suspended_at = CASE WHEN $5::boolean IS NULL THEN suspended_at
                                 WHEN $5 THEN coalesce(suspended_at, now())
                                 ELSE NULL END
          WHERE code = $1",
    )
    .bind(code.to_lowercase())
    .bind(u.plan)
    .bind(u.max_devices)
    .bind(u.max_users)
    .bind(u.suspended)
    .execute(&state.db)
    .await?
    .rows_affected();
    if updated == 0 {
        return Err(ApiError::NotFound);
    }
    let row: TenantRow = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{TENANT_COLUMNS} WHERE code = $1"
    )))
    .bind(code.to_lowercase())
    .fetch_one(&state.db)
    .await?;
    Ok(Json(summary(&state, row).await?))
}
