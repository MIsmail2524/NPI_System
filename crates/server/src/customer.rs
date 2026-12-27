//! Customer app API: sign in with a WhatsApp code, see the statement and
//! installment plans, bills with their items, payments, the shop's
//! products, place and track orders. A customer can never move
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
/// And per 24 hours: with 5 tries per code, at most 50 guesses a day at a
/// 6-digit code, so guessing someone's way in stays out of reach.
const MAX_CODES_PER_DAY: i64 = 10;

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
    let (recent, today): (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE created_at > now() - interval '15 minutes'), count(*)
           FROM customer_codes WHERE customer_id = $1 AND created_at > now() - interval '24 hours'",
    )
    .bind(c.customer_id)
    .fetch_one(&mut *tx)
    .await?;
    if recent >= MAX_CODES || today >= MAX_CODES_PER_DAY {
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
    pub(crate) fn as_auth(&self) -> AuthUser {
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
    /// Trade customer: sees wholesale prices.
    pub wholesale: bool,
    pub entries: Vec<StatementEntry>,
    pub plans: Vec<PlanView>,
}

/// `GET /v1/customer/statement`
pub async fn statement(
    State(state): State<AppState>,
    me: CustomerUser,
) -> ApiResult<Json<Statement>> {
    let mut tx = state.begin_tenant(me.tenant_id).await?;
    let (name, shop_name, wholesale): (String, String, bool) = sqlx::query_as(
        "SELECT c.name, t.name, c.price_tier = 'wholesale'
           FROM customers c JOIN tenants t ON t.id = c.tenant_id WHERE c.id = $1",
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
        wholesale,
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
    /// open, confirmed, dispatched, delivered, fulfilled (ready for pickup)
    /// or cancelled.
    pub status: String,
    /// Vehicle and driver when dispatched, the reason when cancelled.
    pub status_note: Option<String>,
    pub channel: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[sqlx(skip)]
    pub lines: Vec<crate::routes::notifications::OrderLineView>,
}

/// `GET /v1/customer/orders`
pub async fn my_orders(
    State(state): State<AppState>,
    me: CustomerUser,
) -> ApiResult<Json<Vec<MyOrder>>> {
    let mut tx = state.begin_tenant(me.tenant_id).await?;
    let mut rows: Vec<MyOrder> = sqlx::query_as(
        "SELECT id, number, status, status_note, channel, created_at FROM orders
          WHERE customer_id = $1 ORDER BY created_at DESC LIMIT 100",
    )
    .bind(me.customer_id)
    .fetch_all(&mut *tx)
    .await?;
    for order in &mut rows {
        order.lines = sqlx::query_as(
            "SELECT description, quantity, unit FROM order_lines WHERE order_id = $1 ORDER BY line_no",
        )
        .bind(order.id)
        .fetch_all(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(Json(rows))
}

/// What is still owed on each of a customer's debts (bills, opening
/// balance), paying the oldest first. Keyed by journal entry id.
pub async fn open_amounts(
    conn: &mut PgConnection,
    customer_id: Uuid,
) -> sqlx::Result<std::collections::HashMap<Uuid, i64>> {
    let entries: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT e.id, sum(CASE p.side WHEN 'debit' THEN p.amount ELSE -p.amount END)::bigint
           FROM postings p JOIN journal_entries e ON e.id = p.entry_id
          WHERE p.account_kind = 'customer_receivable' AND p.account_ref = $1
          GROUP BY e.id, e.occurred_at ORDER BY e.occurred_at, e.id",
    )
    .bind(customer_id)
    .fetch_all(conn)
    .await?;
    Ok(retailos_core::allocation::allocate_oldest_first(&entries))
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct BillLineView {
    pub description: String,
    pub quantity: i64,
    pub unit: String,
    pub unit_price: i64,
    pub amount: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct MyBill {
    pub id: Uuid,
    pub number: String,
    #[serde(with = "time::serde::rfc3339")]
    pub occurred_at: OffsetDateTime,
    /// Paisa after discount.
    pub total: i64,
    pub discount: i64,
    /// Paid in cash or bank at the counter.
    pub paid_at_sale: i64,
    /// Put on the customer's account.
    pub on_account: i64,
    /// Of `on_account`, what later payments have not yet covered.
    #[sqlx(skip)]
    pub remaining: i64,
    #[sqlx(skip)]
    pub lines: Vec<BillLineView>,
}

#[derive(Debug, Deserialize)]
pub struct BillsQuery {
    /// Only bills with something still owed.
    #[serde(default)]
    pub unpaid: bool,
}

/// `GET /v1/customer/bills` — newest first, with items and what is still
/// owed on each.
pub async fn my_bills(
    State(state): State<AppState>,
    me: CustomerUser,
    axum::extract::Query(q): axum::extract::Query<BillsQuery>,
) -> ApiResult<Json<Vec<MyBill>>> {
    let mut tx = state.begin_tenant(me.tenant_id).await?;
    let open = open_amounts(&mut tx, me.customer_id).await?;
    let mut bills: Vec<MyBill> = sqlx::query_as(
        "SELECT b.id, b.number, e.occurred_at, b.net AS total, b.discount,
                (b.paid_now + b.paid_bank) AS paid_at_sale,
                (b.net - b.paid_now - b.paid_bank) AS on_account
           FROM bills b JOIN journal_entries e ON e.id = b.id
          WHERE b.customer_id = $1
          ORDER BY e.occurred_at DESC LIMIT 200",
    )
    .bind(me.customer_id)
    .fetch_all(&mut *tx)
    .await?;
    for bill in &mut bills {
        bill.remaining = open.get(&bill.id).copied().unwrap_or(0).max(0);
    }
    if q.unpaid {
        bills.retain(|b| b.remaining > 0);
    }
    for bill in &mut bills {
        bill.lines = sqlx::query_as(
            "SELECT description, quantity, unit, unit_price, amount FROM bill_lines
              WHERE bill_id = $1 ORDER BY line_no",
        )
        .bind(bill.id)
        .fetch_all(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(Json(bills))
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct MyPayment {
    pub id: Uuid,
    #[serde(with = "time::serde::rfc3339")]
    pub occurred_at: OffsetDateTime,
    pub amount: i64,
    /// `cash` or `bank`.
    pub method: String,
    /// Staff or agent who took it.
    pub received_by: Option<String>,
    /// Cancelled by the shop afterwards.
    pub reversed: bool,
}

/// `GET /v1/customer/payments` — newest first.
pub async fn my_payments(
    State(state): State<AppState>,
    me: CustomerUser,
) -> ApiResult<Json<Vec<MyPayment>>> {
    let mut tx = state.begin_tenant(me.tenant_id).await?;
    let rows = sqlx::query_as(
        "SELECT e.id, e.occurred_at, p.amount,
                CASE WHEN EXISTS (SELECT 1 FROM postings x WHERE x.entry_id = e.id
                                     AND x.account_kind = 'bank' AND x.side = 'debit')
                     THEN 'bank' ELSE 'cash' END AS method,
                u.name AS received_by,
                EXISTS (SELECT 1 FROM journal_entries r WHERE r.reverses_id = e.id) AS reversed
           FROM journal_entries e
           JOIN postings p ON p.entry_id = e.id
           LEFT JOIN users u ON u.id = e.created_by
          WHERE e.kind = 'payment' AND p.account_kind = 'customer_receivable'
            AND p.account_ref = $1 AND p.side = 'credit'
          ORDER BY e.occurred_at DESC LIMIT 200",
    )
    .bind(me.customer_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ShopProduct {
    pub id: Uuid,
    pub code: Option<String>,
    pub name: String,
    /// Name in Urdu, if the shop gave one.
    pub name_ur: Option<String>,
    pub category: Option<String>,
    pub unit: String,
    /// The customer's price in paisa (wholesale for trade customers).
    pub price: i64,
    pub in_stock: bool,
}

#[derive(Debug, Deserialize)]
pub struct ProductsQuery {
    #[serde(default)]
    pub q: String,
    #[serde(default)]
    pub category: Option<String>,
}

/// `GET /v1/customer/products?q=&category=` — what the customer can order.
/// Never shows cost prices or exact stock.
pub async fn shop_products(
    State(state): State<AppState>,
    me: CustomerUser,
    axum::extract::Query(q): axum::extract::Query<ProductsQuery>,
) -> ApiResult<Json<Vec<ShopProduct>>> {
    if q.q.chars().count() > 100 || q.category.as_ref().is_some_and(|c| c.chars().count() > 100) {
        return Err(ApiError::BadRequest("search is too long".into()));
    }
    let mut tx = state.begin_tenant(me.tenant_id).await?;
    let rows = sqlx::query_as(
        "SELECT p.id, p.sku AS code, p.name, p.name_ur, p.category, p.base_unit AS unit,
                CASE WHEN c.price_tier = 'wholesale' AND p.wholesale_price IS NOT NULL
                     THEN p.wholesale_price ELSE p.retail_price END AS price,
                coalesce(s.quantity, 0) > 0 AS in_stock
           FROM products p
           JOIN customers c ON c.id = $1
           LEFT JOIN stock_balances s ON s.product_id = p.id
          WHERE p.active
            AND ($2 = '' OR p.name ILIKE '%' || $2 || '%' OR p.name_ur ILIKE '%' || $2 || '%'
                 OR p.sku = $2)
            AND ($3::text IS NULL OR p.category = $3)
          ORDER BY p.category NULLS LAST, p.name LIMIT 200",
    )
    .bind(me.customer_id)
    .bind(q.q.trim().replace(['%', '_', '\\'], ""))
    .bind(q.category.as_deref())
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
