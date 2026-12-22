//! Login, token rotation, request authentication and roles.
//! Design notes: `docs/research/02-auth-and-sync.md`.

use std::sync::LazyLock;

use argon2::{Algorithm, Argon2, Params, PasswordHasher, PasswordVerifier, Version};
use axum::extract::{FromRequestParts, State};
use axum::http::request::Parts;
use axum::{Json, http::header};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{PgConnection, Postgres, Transaction};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::AppState;
use crate::error::{ApiError, ApiResult};

pub const ACCESS_TTL: Duration = Duration::minutes(15);
pub const REFRESH_TTL: Duration = Duration::days(30);
pub const MAX_FAILED_LOGINS: i32 = 5;
pub const LOCKOUT: Duration = Duration::minutes(15);
const MAX_PASSWORD_LEN: usize = 256;
pub const MIN_PASSWORD_LEN: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Owner,
    Manager,
    Cashier,
    Agent,
    /// A shop's customer using the customer app (orders only).
    Customer,
    /// The shop's own website, signed in with an integration key: adds
    /// customers and places their orders. Never a staff account.
    #[serde(skip_deserializing)]
    Website,
}

impl Role {
    pub fn parse(value: &str) -> Option<Role> {
        match value {
            "owner" => Some(Role::Owner),
            "manager" => Some(Role::Manager),
            "cashier" => Some(Role::Cashier),
            "agent" => Some(Role::Agent),
            "customer" => Some(Role::Customer),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Role::Owner => "owner",
            Role::Manager => "manager",
            Role::Cashier => "cashier",
            Role::Agent => "agent",
            Role::Customer => "customer",
            Role::Website => "website",
        }
    }
}

// ------------------------------------------------------------------ passwords

fn hasher() -> Argon2<'static> {
    // OWASP baseline for Argon2id: 19 MiB, 2 iterations, 1 lane.
    let params = Params::new(19 * 1024, 2, 1, None).unwrap_or_default();
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
}

pub fn hash_password(password: &str) -> anyhow::Result<String> {
    if password.chars().count() < MIN_PASSWORD_LEN || password.len() > MAX_PASSWORD_LEN {
        anyhow::bail!("password must be {MIN_PASSWORD_LEN}-{MAX_PASSWORD_LEN} characters");
    }
    let hash = hasher()
        .hash_password(password.as_bytes())
        .map_err(|e| anyhow::anyhow!("hashing failed: {e}"))?;
    Ok(hash.to_string())
}

pub fn verify_password(password: &str, hash: &str) -> bool {
    hasher().verify_password(password.as_bytes(), hash).is_ok()
}

/// Hash checked when the user does not exist, so response time does not
/// reveal whether a phone number is registered.
static DUMMY_HASH: LazyLock<String> =
    LazyLock::new(|| hash_password("dummy-password-for-timing").unwrap_or_default());

// ------------------------------------------------------------------ tokens

/// A new random token and the SHA-256 hash that is stored.
pub fn new_token() -> anyhow::Result<(String, Vec<u8>)> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| anyhow::anyhow!("no randomness: {e}"))?;
    let token = URL_SAFE_NO_PAD.encode(bytes);
    let hash = token_hash(&token);
    Ok((token, hash))
}

pub fn token_hash(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

async fn as_app(conn: &mut PgConnection) -> sqlx::Result<()> {
    sqlx::query("SET LOCAL ROLE retailos_app")
        .execute(conn)
        .await
        .map(|_| ())
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TokenResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub token_type: String,
    pub expires_in: i64,
    pub user: UserInfo,
    pub device: DeviceInfo,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct UserInfo {
    pub id: Uuid,
    pub name: String,
    pub role: Role,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub id: Uuid,
    pub bill_prefix: String,
}

struct Issued {
    access: String,
    refresh: String,
}

async fn issue_session(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: Uuid,
    user_id: Uuid,
    device_id: Uuid,
    family_id: Uuid,
) -> ApiResult<Issued> {
    let (access, access_hash) = new_token().map_err(ApiError::Internal)?;
    let (refresh, refresh_hash) = new_token().map_err(ApiError::Internal)?;
    let now = OffsetDateTime::now_utc();
    sqlx::query(
        "INSERT INTO sessions (id, tenant_id, user_id, device_id, family_id,
                               access_hash, access_expires_at, refresh_hash, refresh_expires_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_id)
    .bind(user_id)
    .bind(device_id)
    .bind(family_id)
    .bind(access_hash)
    .bind(now + ACCESS_TTL)
    .bind(refresh_hash)
    .bind(now + REFRESH_TTL)
    .execute(&mut **tx)
    .await?;
    Ok(Issued { access, refresh })
}

pub async fn audit(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    actor_id: Option<Uuid>,
    device_id: Option<Uuid>,
    action: &str,
    entity: &str,
    entity_id: Option<Uuid>,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO audit_log (tenant_id, actor_id, device_id, action, entity, entity_id)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(tenant_id)
    .bind(actor_id)
    .bind(device_id)
    .bind(action)
    .bind(entity)
    .bind(entity_id)
    .execute(conn)
    .await
    .map(|_| ())
}

// ------------------------------------------------------------------ login

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    pub shop_code: String,
    pub phone: String,
    pub password: String,
    pub device_id: Uuid,
    pub device_name: String,
}

#[derive(sqlx::FromRow)]
struct FoundUser {
    tenant_id: Uuid,
    user_id: Uuid,
    name: String,
    role: String,
    password_hash: Option<String>,
    active: bool,
    locked_until: Option<OffsetDateTime>,
}

async fn check_password(password: String, hash: String) -> ApiResult<bool> {
    tokio::task::spawn_blocking(move || verify_password(&password, &hash))
        .await
        .map_err(|e| ApiError::Internal(e.into()))
}

/// `POST /v1/auth/login`
pub async fn login(
    State(state): State<AppState>,
    Json(req): Json<LoginRequest>,
) -> ApiResult<Json<TokenResponse>> {
    if req.password.len() > MAX_PASSWORD_LEN
        || req.shop_code.len() > 32
        || req.phone.len() > 16
        || req.device_name.trim().is_empty()
        || req.device_name.len() > 100
    {
        return Err(ApiError::InvalidCredentials);
    }
    let mut tx = state.db.begin().await?;
    as_app(&mut tx).await?;
    let found: Option<FoundUser> = sqlx::query_as("SELECT * FROM auth_find_user($1, $2)")
        .bind(req.shop_code.trim().to_lowercase())
        .bind(req.phone.trim())
        .fetch_optional(&mut *tx)
        .await?;

    let Some(user) = found else {
        check_password(req.password, DUMMY_HASH.clone()).await?;
        return Err(ApiError::InvalidCredentials);
    };
    let hash = user
        .password_hash
        .clone()
        .unwrap_or_else(|| DUMMY_HASH.clone());
    let password_ok = check_password(req.password, hash).await?;
    let now = OffsetDateTime::now_utc();
    let locked = user.locked_until.is_some_and(|until| until > now);
    if locked || !user.active || user.password_hash.is_none() {
        return Err(ApiError::InvalidCredentials);
    }
    if !password_ok {
        sqlx::query(
            "UPDATE users
                SET failed_logins = CASE WHEN failed_logins + 1 >= $2 THEN 0 ELSE failed_logins + 1 END,
                    locked_until  = CASE WHEN failed_logins + 1 >= $2 THEN $3 ELSE locked_until END
              WHERE id = $1",
        )
        .bind(user.user_id)
        .bind(MAX_FAILED_LOGINS)
        .bind(now + LOCKOUT)
        .execute(&mut *tx)
        .await?;
        audit(
            &mut tx,
            user.tenant_id,
            Some(user.user_id),
            None,
            "login_failed",
            "user",
            Some(user.user_id),
        )
        .await?;
        tx.commit().await?;
        return Err(ApiError::InvalidCredentials);
    }
    let role = Role::parse(&user.role)
        .ok_or_else(|| ApiError::Internal(anyhow::anyhow!("unknown role {}", user.role)))?;
    let suspended: bool =
        sqlx::query_scalar("SELECT suspended_at IS NOT NULL FROM tenants WHERE id = $1")
            .bind(user.tenant_id)
            .fetch_one(&mut *tx)
            .await?;
    if suspended {
        return Err(ApiError::ShopSuspended);
    }

    sqlx::query("UPDATE users SET failed_logins = 0, locked_until = NULL WHERE id = $1")
        .bind(user.user_id)
        .execute(&mut *tx)
        .await?;

    let device = register_device(
        &mut tx,
        user.tenant_id,
        user.user_id,
        req.device_id,
        req.device_name.trim(),
    )
    .await?;
    let issued = issue_session(
        &mut tx,
        user.tenant_id,
        user.user_id,
        device.id,
        Uuid::now_v7(),
    )
    .await?;
    audit(
        &mut tx,
        user.tenant_id,
        Some(user.user_id),
        Some(device.id),
        "login",
        "user",
        Some(user.user_id),
    )
    .await?;
    tx.commit().await?;

    Ok(Json(TokenResponse {
        access_token: issued.access,
        refresh_token: issued.refresh,
        token_type: "Bearer".into(),
        expires_in: ACCESS_TTL.whole_seconds(),
        user: UserInfo {
            id: user.user_id,
            name: user.name,
            role,
        },
        device,
    }))
}

async fn register_device(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: Uuid,
    user_id: Uuid,
    device_id: Uuid,
    name: &str,
) -> ApiResult<DeviceInfo> {
    let existing: Option<(String, Option<OffsetDateTime>)> =
        sqlx::query_as("SELECT bill_prefix, revoked_at FROM devices WHERE id = $1")
            .bind(device_id)
            .fetch_optional(&mut **tx)
            .await?;
    let bill_prefix =
        match existing {
            Some((_, Some(_))) => return Err(ApiError::DeviceRevoked),
            Some((prefix, None)) => prefix,
            None => {
                let (active, limit): (i64, i32) = sqlx::query_as(
                    "SELECT (SELECT count(*) FROM devices WHERE revoked_at IS NULL), max_devices
                       FROM tenants WHERE id = $1",
                )
                .bind(tenant_id)
                .fetch_one(&mut **tx)
                .await?;
                if active >= i64::from(limit) {
                    return Err(ApiError::LimitReached(format!(
                        "{limit} devices; revoke an old device or upgrade the plan"
                    )));
                }
                // Serialise prefix assignment within the tenant.
                sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1::text))")
                    .bind(tenant_id)
                    .execute(&mut **tx)
                    .await?;
                let count: i64 = sqlx::query_scalar("SELECT count(*) FROM devices")
                    .fetch_one(&mut **tx)
                    .await?;
                let prefix = format!("D{:02}", count + 1);
                sqlx::query(
                "INSERT INTO devices (id, tenant_id, name, bill_prefix) VALUES ($1, $2, $3, $4)",
            )
            .bind(device_id)
            .bind(tenant_id)
            .bind(name)
            .bind(&prefix)
            .execute(&mut **tx)
            .await
            .map_err(|e| match e.as_database_error().map(|d| d.is_unique_violation()) {
                Some(true) => ApiError::Conflict("device id already registered".into()),
                _ => e.into(),
            })?;
                prefix
            }
        };
    sqlx::query("UPDATE devices SET last_user_id = $2, last_seen_at = now() WHERE id = $1")
        .bind(device_id)
        .bind(user_id)
        .execute(&mut **tx)
        .await?;
    Ok(DeviceInfo {
        id: device_id,
        bill_prefix,
    })
}

// ------------------------------------------------------------------ refresh / logout

#[derive(Debug, Deserialize)]
pub struct RefreshRequest {
    pub refresh_token: String,
}

#[derive(sqlx::FromRow)]
struct RefreshRow {
    session_id: Uuid,
    tenant_id: Uuid,
    user_id: Uuid,
    device_id: Uuid,
    family_id: Uuid,
    rotated_at: Option<OffsetDateTime>,
    revoked_at: Option<OffsetDateTime>,
    refresh_expires_at: OffsetDateTime,
}

async fn revoke_family(conn: &mut PgConnection, family_id: Uuid) -> sqlx::Result<()> {
    sqlx::query("UPDATE sessions SET revoked_at = coalesce(revoked_at, now()) WHERE family_id = $1")
        .bind(family_id)
        .execute(conn)
        .await
        .map(|_| ())
}

/// `POST /v1/auth/refresh` — rotate tokens. Reusing an old refresh token
/// revokes every session of that login (likely theft).
pub async fn refresh(
    State(state): State<AppState>,
    Json(req): Json<RefreshRequest>,
) -> ApiResult<Json<TokenResponse>> {
    if req.refresh_token.len() > 64 {
        return Err(ApiError::Unauthorized);
    }
    let mut tx = state.db.begin().await?;
    as_app(&mut tx).await?;
    let row: Option<RefreshRow> = sqlx::query_as("SELECT * FROM auth_refresh_lookup($1)")
        .bind(token_hash(&req.refresh_token))
        .fetch_optional(&mut *tx)
        .await?;
    let Some(row) = row else {
        return Err(ApiError::Unauthorized);
    };
    if row.rotated_at.is_some() {
        revoke_family(&mut tx, row.family_id).await?;
        audit(
            &mut tx,
            row.tenant_id,
            Some(row.user_id),
            Some(row.device_id),
            "refresh_reuse",
            "session",
            Some(row.session_id),
        )
        .await?;
        tx.commit().await?;
        return Err(ApiError::Unauthorized);
    }
    if row.revoked_at.is_some() || row.refresh_expires_at <= OffsetDateTime::now_utc() {
        return Err(ApiError::Unauthorized);
    }
    // Claim the token atomically; a concurrent refresh with the same token loses.
    let claimed = sqlx::query(
        "UPDATE sessions SET rotated_at = now(), revoked_at = now()
          WHERE id = $1 AND rotated_at IS NULL",
    )
    .bind(row.session_id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if claimed == 0 {
        revoke_family(&mut tx, row.family_id).await?;
        tx.commit().await?;
        return Err(ApiError::Unauthorized);
    }
    let who: Option<(String, String, bool, String, Option<OffsetDateTime>)> = sqlx::query_as(
        "SELECT u.name, u.role, u.active, d.bill_prefix, d.revoked_at
           FROM users u, devices d WHERE u.id = $1 AND d.id = $2",
    )
    .bind(row.user_id)
    .bind(row.device_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((name, role, active, bill_prefix, device_revoked)) = who else {
        return Err(ApiError::Unauthorized);
    };
    if !active || device_revoked.is_some() {
        tx.commit().await?;
        return Err(ApiError::Unauthorized);
    }
    let role = Role::parse(&role).ok_or(ApiError::Unauthorized)?;
    let issued = issue_session(
        &mut tx,
        row.tenant_id,
        row.user_id,
        row.device_id,
        row.family_id,
    )
    .await?;
    tx.commit().await?;
    Ok(Json(TokenResponse {
        access_token: issued.access,
        refresh_token: issued.refresh,
        token_type: "Bearer".into(),
        expires_in: ACCESS_TTL.whole_seconds(),
        user: UserInfo {
            id: row.user_id,
            name,
            role,
        },
        device: DeviceInfo {
            id: row.device_id,
            bill_prefix,
        },
    }))
}

/// `POST /v1/auth/logout` — ends this device's login.
pub async fn logout(
    State(state): State<AppState>,
    auth: AuthUser,
) -> ApiResult<axum::http::StatusCode> {
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let family: Uuid = sqlx::query_scalar("SELECT family_id FROM sessions WHERE id = $1")
        .bind(auth.session_id)
        .fetch_one(&mut *tx)
        .await?;
    revoke_family(&mut tx, family).await?;
    audit(
        &mut tx,
        auth.tenant_id,
        Some(auth.user_id),
        Some(auth.device_id),
        "logout",
        "session",
        Some(auth.session_id),
    )
    .await?;
    tx.commit().await?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}

// ------------------------------------------------------------------ request auth

/// The authenticated caller. Add it as a handler argument to require login.
#[derive(Debug, Clone, Copy)]
pub struct AuthUser {
    pub session_id: Uuid,
    pub tenant_id: Uuid,
    pub user_id: Uuid,
    pub role: Role,
    pub device_id: Uuid,
}

impl AuthUser {
    pub fn require(&self, allowed: &[Role]) -> ApiResult<()> {
        if allowed.contains(&self.role) {
            Ok(())
        } else {
            Err(ApiError::Forbidden)
        }
    }
}

#[derive(sqlx::FromRow)]
struct AccessRow {
    session_id: Uuid,
    tenant_id: Uuid,
    user_id: Uuid,
    role: String,
    device_id: Uuid,
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let token = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .filter(|t| !t.is_empty() && t.len() <= 64)
            .ok_or(ApiError::Unauthorized)?;
        let mut tx = state.db.begin().await?;
        as_app(&mut tx).await?;
        let row: Option<AccessRow> = sqlx::query_as("SELECT * FROM auth_access($1)")
            .bind(token_hash(token))
            .fetch_optional(&mut *tx)
            .await?;
        tx.commit().await?;
        let row = row.ok_or(ApiError::Unauthorized)?;
        Ok(AuthUser {
            session_id: row.session_id,
            tenant_id: row.tenant_id,
            user_id: row.user_id,
            role: Role::parse(&row.role).ok_or(ApiError::Unauthorized)?,
            device_id: row.device_id,
        })
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Me {
    pub user_id: Uuid,
    pub tenant_id: Uuid,
    pub role: Role,
    pub device_id: Uuid,
}

/// `GET /v1/me`
pub async fn me(auth: AuthUser) -> Json<Me> {
    Json(Me {
        user_id: auth.user_id,
        tenant_id: auth.tenant_id,
        role: auth.role,
        device_id: auth.device_id,
    })
}
