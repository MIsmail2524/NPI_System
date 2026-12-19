//! Staff accounts and devices, managed by the shop owner (and managers for
//! cashiers and agents).

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::AppState;
use crate::auth::{AuthUser, Role, audit, hash_password, verify_password};
use crate::error::{ApiError, ApiResult};

const MANAGERS: &[Role] = &[Role::Owner, Role::Manager];

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct StaffMember {
    pub id: Uuid,
    pub name: String,
    pub phone: Option<String>,
    pub role: String,
    pub active: bool,
}

/// `GET /v1/staff`
pub async fn list(
    State(state): State<AppState>,
    auth: AuthUser,
) -> ApiResult<Json<Vec<StaffMember>>> {
    auth.require(MANAGERS)?;
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let rows = sqlx::query_as(
        "SELECT id, name, phone, role, active FROM users ORDER BY active DESC, role, name",
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Debug, Deserialize)]
pub struct NewStaff {
    pub name: String,
    pub phone: String,
    pub role: Role,
    pub password: String,
}

/// Who may create or change accounts with `role`.
fn may_manage(actor: Role, role: Role) -> bool {
    match actor {
        Role::Owner => role != Role::Owner && role != Role::Customer,
        Role::Manager => matches!(role, Role::Cashier | Role::Agent),
        _ => false,
    }
}

async fn hash(password: String) -> ApiResult<String> {
    tokio::task::spawn_blocking(move || hash_password(&password))
        .await
        .map_err(|e| ApiError::Internal(e.into()))?
        .map_err(|e| ApiError::BadRequest(e.to_string()))
}

/// `POST /v1/staff`
pub async fn create(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(new): Json<NewStaff>,
) -> ApiResult<(StatusCode, Json<StaffMember>)> {
    if !may_manage(auth.role, new.role) {
        return Err(ApiError::Forbidden);
    }
    let name = new.name.trim().to_owned();
    if name.is_empty() || name.chars().count() > 200 {
        return Err(ApiError::BadRequest("name is required".into()));
    }
    let password_hash = hash(new.password).await?;
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let (users, limit): (i64, i32) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM users WHERE active), max_users FROM tenants WHERE id = $1",
    )
    .bind(auth.tenant_id)
    .fetch_one(&mut *tx)
    .await?;
    if users >= i64::from(limit) {
        return Err(ApiError::LimitReached(format!("{limit} active users")));
    }
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO users (id, tenant_id, name, phone, role, password_hash) VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(id)
    .bind(auth.tenant_id)
    .bind(&name)
    .bind(new.phone.trim())
    .bind(new.role.as_str())
    .bind(password_hash)
    .execute(&mut *tx)
    .await
    .map_err(|e| match e.as_database_error().map(|d| (d.is_unique_violation(), d.is_check_violation())) {
        Some((true, _)) => ApiError::Conflict("this phone number already has an account".into()),
        Some((_, true)) => ApiError::BadRequest("invalid phone number".into()),
        _ => e.into(),
    })?;
    audit(
        &mut tx,
        auth.tenant_id,
        Some(auth.user_id),
        Some(auth.device_id),
        "staff_created",
        "user",
        Some(id),
    )
    .await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(StaffMember {
            id,
            name,
            phone: Some(new.phone.trim().to_owned()),
            role: new.role.as_str().to_owned(),
            active: true,
        }),
    ))
}

async fn target_role(tx: &mut sqlx::PgConnection, id: Uuid) -> ApiResult<Role> {
    let role: Option<String> = sqlx::query_scalar("SELECT role FROM users WHERE id = $1")
        .bind(id)
        .fetch_optional(tx)
        .await?;
    role.and_then(|r| Role::parse(&r)).ok_or(ApiError::NotFound)
}

async fn end_sessions(tx: &mut sqlx::PgConnection, user: Uuid) -> sqlx::Result<()> {
    sqlx::query("UPDATE sessions SET revoked_at = coalesce(revoked_at, now()) WHERE user_id = $1")
        .bind(user)
        .execute(tx)
        .await
        .map(|_| ())
}

#[derive(Debug, Deserialize)]
pub struct NewPassword {
    pub password: String,
}

/// `POST /v1/staff/{id}/password` — set a new password; signs them out everywhere.
pub async fn reset_password(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(body): Json<NewPassword>,
) -> ApiResult<StatusCode> {
    let password_hash = hash(body.password).await?;
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    if !may_manage(auth.role, target_role(&mut tx, id).await?) {
        return Err(ApiError::Forbidden);
    }
    sqlx::query(
        "UPDATE users SET password_hash = $2, failed_logins = 0, locked_until = NULL WHERE id = $1",
    )
    .bind(id)
    .bind(password_hash)
    .execute(&mut *tx)
    .await?;
    end_sessions(&mut tx, id).await?;
    audit(
        &mut tx,
        auth.tenant_id,
        Some(auth.user_id),
        Some(auth.device_id),
        "password_reset",
        "user",
        Some(id),
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
pub struct ActiveFlag {
    pub active: bool,
}

/// `POST /v1/staff/{id}/active` — deactivate (signs them out) or reactivate.
pub async fn set_active(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(body): Json<ActiveFlag>,
) -> ApiResult<StatusCode> {
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    if !may_manage(auth.role, target_role(&mut tx, id).await?) {
        return Err(ApiError::Forbidden);
    }
    sqlx::query("UPDATE users SET active = $2 WHERE id = $1")
        .bind(id)
        .bind(body.active)
        .execute(&mut *tx)
        .await?;
    if !body.active {
        end_sessions(&mut tx, id).await?;
    }
    let action = if body.active {
        "staff_activated"
    } else {
        "staff_deactivated"
    };
    audit(
        &mut tx,
        auth.tenant_id,
        Some(auth.user_id),
        Some(auth.device_id),
        action,
        "user",
        Some(id),
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
pub struct ChangeOwnPassword {
    pub current: String,
    pub new: String,
}

/// `POST /v1/me/password` — any staff member changes their own password.
pub async fn change_own_password(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(body): Json<ChangeOwnPassword>,
) -> ApiResult<StatusCode> {
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let current_hash: Option<String> =
        sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1")
            .bind(auth.user_id)
            .fetch_one(&mut *tx)
            .await?;
    let current = body.current;
    let ok = match current_hash {
        Some(h) => tokio::task::spawn_blocking(move || verify_password(&current, &h))
            .await
            .map_err(|e| ApiError::Internal(e.into()))?,
        None => false,
    };
    if !ok {
        return Err(ApiError::InvalidCredentials);
    }
    let new_hash = hash(body.new).await?;
    sqlx::query("UPDATE users SET password_hash = $2 WHERE id = $1")
        .bind(auth.user_id)
        .bind(new_hash)
        .execute(&mut *tx)
        .await?;
    // Other devices must sign in again; this session stays.
    sqlx::query("UPDATE sessions SET revoked_at = now() WHERE user_id = $1 AND id <> $2 AND revoked_at IS NULL")
        .bind(auth.user_id)
        .bind(auth.session_id)
        .execute(&mut *tx)
        .await?;
    audit(
        &mut tx,
        auth.tenant_id,
        Some(auth.user_id),
        Some(auth.device_id),
        "password_changed",
        "user",
        Some(auth.user_id),
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Device {
    pub id: Uuid,
    pub name: String,
    pub bill_prefix: String,
    pub last_user: Option<String>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub last_seen_at: Option<OffsetDateTime>,
    pub revoked: bool,
}

/// `GET /v1/devices` (owner)
pub async fn devices(
    State(state): State<AppState>,
    auth: AuthUser,
) -> ApiResult<Json<Vec<Device>>> {
    auth.require(&[Role::Owner])?;
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let rows = sqlx::query_as(
        "SELECT d.id, d.name, d.bill_prefix, u.name AS last_user, d.last_seen_at,
                d.revoked_at IS NOT NULL AS revoked
           FROM devices d LEFT JOIN users u ON u.id = d.last_user_id
          ORDER BY d.revoked_at NULLS FIRST, d.bill_prefix",
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

/// `POST /v1/devices/{id}/revoke` (owner) — lost or stolen device.
pub async fn revoke_device(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    auth.require(&[Role::Owner])?;
    if id == auth.device_id {
        return Err(ApiError::BadRequest(
            "cannot revoke the device you are using".into(),
        ));
    }
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let updated =
        sqlx::query("UPDATE devices SET revoked_at = now() WHERE id = $1 AND revoked_at IS NULL")
            .bind(id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
    if updated == 0 {
        return Err(ApiError::NotFound);
    }
    sqlx::query(
        "UPDATE sessions SET revoked_at = coalesce(revoked_at, now()) WHERE device_id = $1",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;
    audit(
        &mut tx,
        auth.tenant_id,
        Some(auth.user_id),
        Some(auth.device_id),
        "device_revoked",
        "device",
        Some(id),
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn role_management_rules() {
        assert!(may_manage(Role::Owner, Role::Manager));
        assert!(may_manage(Role::Owner, Role::Agent));
        assert!(!may_manage(Role::Owner, Role::Owner));
        assert!(may_manage(Role::Manager, Role::Cashier));
        assert!(!may_manage(Role::Manager, Role::Manager));
        assert!(!may_manage(Role::Manager, Role::Owner));
        assert!(!may_manage(Role::Cashier, Role::Agent));
        assert!(!may_manage(Role::Agent, Role::Agent));
    }
}
