//! Customer app API: sign in with a WhatsApp code, see the statement and
//! installment plans, place and track orders. A customer can never move
//! money or see anyone else's data.

use axum::Json;
use axum::extract::{FromRequestParts, State};
use axum::http::request::Parts;
use axum::http::{StatusCode, header};
use retailos_core::schedule::Due;
use retailos_core::sync::{ItemStatus, Mutation, OrderData, OrderLine, PushItem};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

use crate::AppState;
use crate::auth::{AuthUser, Role, new_token, token_hash};
use crate::error::{ApiError, ApiResult};

const CODE_TTL: Duration = Duration::minutes(10);
const SESSION_TTL: Duration = Duration::days(30);
const MAX_CODE_ATTEMPTS: i32 = 5;
/// Codes a customer may request per 15 minutes.
const MAX_CODES: i64 = 3;

fn code_hash(id: Uuid, code: &str) -> Vec<u8> {
    let mut h = Sha256::new();
    h.update(id.as_bytes());
    h.update(code.as_bytes());
    h.finalize().to_vec()
}

/// Equal-time comparison of two hashes.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

async fn as_app(conn: &mut PgConnection) -> sqlx::Result<()> {
    sqlx::query("SET LOCAL ROLE retailos_app")
        .execute(conn)
        .await
        .map(|_| ())
}

#[derive(sqlx::FromRow)]
struct Found {
    tenant_id: Uuid,
    customer_id: Uuid,
    name: String,
    phone: String,
}

async fn find(
    conn: &mut PgConnection,
    shop_code: &str,
    phone: &str,
) -> sqlx::Result<Option<Found>> {
    if shop_code.len() > 32 || phone.len() > 20 {
        return Ok(None);
    }
    sqlx::query_as("SELECT * FROM customer_find($1, $2)")
        .bind(shop_code.trim().to_lowercase())
        .bind(phone)
        .fetch_optional(conn)
        .await
}

#[derive(Debug, Deserialize)]
pub struct CodeRequest {
    pub shop_code: String,
    pub phone: String,
}

/// `POST /v1/customer/code` — always 202, so the answer never reveals
/// whether a phone number belongs to a customer.
pub async fn request_code(
    State(state): State<AppState>,
    Json(req): Json<CodeRequest>,
) -> ApiResult<StatusCode> {
    let mut tx = state.db.begin().await?;
    as_app(&mut tx).await?;
    let Some(c) = find(&mut tx, &req.shop_code, &req.phone).await? else {
        return Ok(StatusCode::ACCEPTED);
    };
    let recent: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM customer_codes WHERE customer_id = $1 AND created_at > now() - interval '15 minutes'",
    )
    .bind(c.customer_id)
    .fetch_one(&mut *tx)
    .await?;
    if recent >= MAX_CODES {
        return Ok(StatusCode::ACCEPTED);
    }
    let n = loop {
        let mut bytes = [0u8; 4];
        getrandom::fill(&mut bytes)
            .map_err(|e| ApiError::Internal(anyhow::anyhow!("no randomness: {e}")))?;
        let n = u32::from_le_bytes(bytes);
        // Reject the top sliver so every code is equally likely.
        if n < u32::MAX - (u32::MAX % 1_000_000) {
            break n % 1_000_000;
        }
    };
    let code = format!("{n:06}");
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO customer_codes (id, tenant_id, customer_id, code_hash, expires_at)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(id)
    .bind(c.tenant_id)
    .bind(c.customer_id)
    .bind(code_hash(id, &code))
    .bind(OffsetDateTime::now_utc() + CODE_TTL)
    .execute(&mut *tx)
    .await?;
    crate::notify::enqueue(
        &mut tx,
        c.tenant_id,
        id,
        "login_code",
        &c.phone,
        "login_code",
        &[code],
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::ACCEPTED)
}

#[derive(Debug, Deserialize)]
pub struct CodeLogin {
    pub shop_code: String,
    pub phone: String,
    pub code: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CustomerSession {
    pub access_token: String,
    pub expires_in: i64,
    pub customer_id: Uuid,
    pub name: String,
    pub shop_name: String,
}

/// `POST /v1/customer/login`
pub async fn login(
    State(state): State<AppState>,
    Json(req): Json<CodeLogin>,
) -> ApiResult<Json<CustomerSession>> {
    let code = req.code.trim();
    if code.len() != 6 || !code.chars().all(|c| c.is_ascii_digit()) {
        return Err(ApiError::InvalidCredentials);
    }
    let mut tx = state.db.begin().await?;
    as_app(&mut tx).await?;
    let c = find(&mut tx, &req.shop_code, &req.phone)
        .await?
        .ok_or(ApiError::InvalidCredentials)?;
    let latest: Option<(Uuid, Vec<u8>, i32)> = sqlx::query_as(
        "SELECT id, code_hash, attempts FROM customer_codes
          WHERE customer_id = $1 AND used_at IS NULL AND expires_at > now()
          ORDER BY created_at DESC LIMIT 1 FOR UPDATE",
    )
    .bind(c.customer_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((id, hash, attempts)) = latest else {
        return Err(ApiError::InvalidCredentials);
    };
    if attempts >= MAX_CODE_ATTEMPTS {
        return Err(ApiError::InvalidCredentials);
    }
    if !same(&hash, &code_hash(id, code)) {
        sqlx::query("UPDATE customer_codes SET attempts = attempts + 1 WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        return Err(ApiError::InvalidCredentials);
    }
    sqlx::query("UPDATE customer_codes SET used_at = now() WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let (token, token_hash) = new_token().map_err(ApiError::Internal)?;
    sqlx::query(
        "INSERT INTO customer_sessions (id, tenant_id, customer_id, access_hash, expires_at)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(Uuid::now_v7())
    .bind(c.tenant_id)
    .bind(c.customer_id)
    .bind(token_hash)
    .bind(OffsetDateTime::now_utc() + SESSION_TTL)
    .execute(&mut *tx)
    .await?;
    let shop_name: String = sqlx::query_scalar("SELECT name FROM tenants WHERE id = $1")
        .bind(c.tenant_id)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(CustomerSession {
        access_token: token,
        expires_in: SESSION_TTL.whole_seconds(),
        customer_id: c.customer_id,
        name: c.name,
        shop_name,
    }))
}

/// The signed-in customer.
#[derive(Debug, Clone, Copy)]
pub struct CustomerUser {
    pub session_id: Uuid,
    pub tenant_id: Uuid,
    pub customer_id: Uuid,
}

impl CustomerUser {
    /// Acting identity for shared mutation logic: role `Customer`, whose
    /// only permitted mutation is an order for themself.
    fn as_auth(&self) -> AuthUser {
        AuthUser {
            session_id: self.session_id,
            tenant_id: self.tenant_id,
            user_id: self.customer_id,
            role: Role::Customer,
            device_id: Uuid::nil(),
        }
    }
}

impl FromRequestParts<AppState> for CustomerUser {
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
        let row: Option<(Uuid, Uuid, Uuid)> = sqlx::query_as("SELECT * FROM customer_access($1)")
            .bind(token_hash(token))
            .fetch_optional(&mut *tx)
            .await?;
        tx.commit().await?;
        let (session_id, tenant_id, customer_id) = row.ok_or(ApiError::Unauthorized)?;
        Ok(CustomerUser {
            session_id,
            tenant_id,
            customer_id,
        })
    }
}

/// `POST /v1/customer/logout`
pub async fn logout(State(state): State<AppState>, me: CustomerUser) -> ApiResult<StatusCode> {
    let mut tx = state.begin_tenant(me.tenant_id).await?;
    sqlx::query("UPDATE customer_sessions SET revoked_at = now() WHERE id = $1")
        .bind(me.session_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct StatementEntry {
    pub id: Uuid,
    pub kind: String,
    pub occurred_at: Date,
    /// Paisa; positive = owes more.
    pub amount: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanView {
    pub plan_id: Uuid,
    pub frequency: String,
    pub installments: i32,
    pub financed: i64,
    pub paid: i64,
    pub outstanding: i64,
    pub overdue: i64,
    pub next_due: Option<Due>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Statement {
    pub name: String,
    pub shop_name: String,
    /// Paisa the customer owes (negative = advance with the shop).
    pub balance: i64,
    pub entries: Vec<StatementEntry>,
    pub plans: Vec<PlanView>,
}

/// `GET /v1/customer/statement`
pub async fn statement(
    State(state): State<AppState>,
    me: CustomerUser,
) -> ApiResult<Json<Statement>> {
    let mut tx = state.begin_tenant(me.tenant_id).await?;
    let (name, shop_name): (String, String) = sqlx::query_as(
        "SELECT c.name, t.name FROM customers c JOIN tenants t ON t.id = c.tenant_id WHERE c.id = $1",
    )
    .bind(me.customer_id)
    .fetch_one(&mut *tx)
    .await?;
    let balance = crate::ledger::balance(
        &mut tx,
        me.tenant_id,
        retailos_core::ledger::Account::CustomerReceivable(me.customer_id),
    )
    .await?;
    let entries: Vec<StatementEntry> = sqlx::query_as(
        "SELECT e.id, e.kind, (e.occurred_at AT TIME ZONE t.timezone)::date AS occurred_at,
                sum(CASE p.side WHEN 'debit' THEN p.amount ELSE -p.amount END)::bigint AS amount
           FROM postings p
           JOIN journal_entries e ON e.id = p.entry_id
           JOIN tenants t ON t.id = e.tenant_id
          WHERE p.account_kind = 'customer_receivable' AND p.account_ref = $1
          GROUP BY e.id, e.kind, e.occurred_at, t.timezone
          ORDER BY e.occurred_at DESC LIMIT 200",
    )
    .bind(me.customer_id)
    .fetch_all(&mut *tx)
    .await?;
    let today: Date = sqlx::query_scalar("SELECT (now() AT TIME ZONE timezone)::date FROM tenants")
        .fetch_one(&mut *tx)
        .await?;
    let plan_rows: Vec<(Uuid, String, i32, i64)> = sqlx::query_as(
        "SELECT id, frequency, installments, financed FROM installment_plans
          WHERE customer_id = $1 AND closed_at IS NULL ORDER BY created_at",
    )
    .bind(me.customer_id)
    .fetch_all(&mut *tx)
    .await?;
    let mut plans = Vec::with_capacity(plan_rows.len());
    for (plan_id, frequency, installments, financed) in plan_rows {
        let status = crate::installments::plan_status(&mut tx, plan_id, today)
            .await
            .map_err(|e| ApiError::Internal(anyhow::anyhow!("{e}")))?;
        let next_due = status
            .dues
            .iter()
            .find(|d| d.remaining.is_positive())
            .map(|d| Due {
                amount: d.remaining,
                ..d.due
            });
        plans.push(PlanView {
            plan_id,
            frequency,
            installments,
            financed,
            paid: status.paid.get(),
            outstanding: status.outstanding.get(),
            overdue: status.overdue.get(),
            next_due,
        });
    }
    tx.commit().await?;
    Ok(Json(Statement {
        name,
        shop_name,
        balance,
        entries,
        plans,
    }))
}

#[derive(Debug, Deserialize)]
pub struct NewOrder {
    /// Client-generated; resending the same order id is safe.
    pub order_id: Uuid,
    pub lines: Vec<OrderLine>,
    pub note: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct OrderPlaced {
    pub order_id: Uuid,
    pub status: String,
}

/// `POST /v1/customer/orders` — goes through the same mutation logic as
/// devices (validation, change log, WhatsApp to the shop).
pub async fn place_order(
    State(state): State<AppState>,
    me: CustomerUser,
    Json(o): Json<NewOrder>,
) -> ApiResult<(StatusCode, Json<OrderPlaced>)> {
    let auth = me.as_auth();
    let item = PushItem {
        idempotency_key: o.order_id,
        occurred_at: OffsetDateTime::now_utc(),
        mutation: Mutation::Order(OrderData {
            order_id: o.order_id,
            customer_id: me.customer_id,
            lines: o.lines,
            note: o.note,
        }),
    };
    let mut tx = state.begin_tenant(me.tenant_id).await?;
    let (results, applied) =
        crate::sync::apply_batch(&mut tx, &auth, std::slice::from_ref(&item)).await?;
    let latest = crate::sync::latest_seq(&mut tx, me.tenant_id).await?;
    tx.commit().await?;
    if applied {
        crate::sync::notify(&state, me.tenant_id, latest);
    }
    match results.first() {
        Some(r) if r.status == ItemStatus::Rejected => {
            Err(ApiError::BadRequest(r.reason.clone().unwrap_or_default()))
        }
        _ => Ok((
            StatusCode::CREATED,
            Json(OrderPlaced {
                order_id: o.order_id,
                status: "open".into(),
            }),
        )),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct MyOrder {
    pub id: Uuid,
    pub number: i64,
    pub status: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

/// `GET /v1/customer/orders`
pub async fn my_orders(
    State(state): State<AppState>,
    me: CustomerUser,
) -> ApiResult<Json<Vec<MyOrder>>> {
    let mut tx = state.begin_tenant(me.tenant_id).await?;
    let rows = sqlx::query_as(
        "SELECT id, number, status, created_at FROM orders WHERE customer_id = $1
          ORDER BY created_at DESC LIMIT 100",
    )
    .bind(me.customer_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_hashes_are_bound_to_the_code_id() {
        let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
        assert!(same(&code_hash(a, "123456"), &code_hash(a, "123456")));
        assert!(!same(&code_hash(a, "123456"), &code_hash(b, "123456")));
        assert!(!same(&code_hash(a, "123456"), &code_hash(a, "123457")));
        assert!(!same(b"ab", b"abc"));
    }
}
