//! Old Candela bills (read-only archive written by the importer).

use axum::Json;
use axum::extract::{Path, Query, State};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::AppState;
use crate::auth::{AuthUser, Role};
use crate::error::{ApiError, ApiResult};

const STAFF: &[Role] = &[Role::Owner, Role::Manager, Role::Cashier];

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct OldLine {
    pub description: String,
    pub code: Option<String>,
    /// Thousandths of a unit.
    pub quantity_milli: i64,
    pub unit_price: i64,
    pub discount: i64,
    pub amount: i64,
    pub is_return: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct OldBill {
    pub id: Uuid,
    pub invoice_no: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub sold_at: OffsetDateTime,
    pub customer_id: Option<Uuid>,
    pub customer_name: Option<String>,
    pub walk_in_name: Option<String>,
    pub walk_in_phone: Option<String>,
    pub gross: i64,
    pub discount: i64,
    pub net: i64,
    pub cash: i64,
    pub card: i64,
    pub credit: i64,
    pub voided: bool,
    #[sqlx(skip)]
    pub lines: Vec<OldLine>,
}

#[derive(Debug, Deserialize)]
pub struct HistoryQuery {
    /// Invoice number, walk-in name or phone.
    #[serde(default)]
    pub q: String,
    pub from: Option<time::Date>,
    pub to: Option<time::Date>,
    pub limit: Option<i64>,
}

async fn load(
    conn: &mut sqlx::PgConnection,
    customer: Option<Uuid>,
    q: &HistoryQuery,
) -> ApiResult<Vec<OldBill>> {
    let text = q.q.trim();
    if text.chars().count() > 100 {
        return Err(ApiError::BadRequest("search is too long".into()));
    }
    if let (Some(from), Some(to)) = (q.from, q.to)
        && from > to
    {
        return Err(ApiError::BadRequest("from is after to".into()));
    }
    let limit = q.limit.unwrap_or(50).clamp(1, 200);
    let pattern = text.replace(['%', '_', '\\'], "");
    let mut bills: Vec<OldBill> = sqlx::query_as(
        "SELECT s.id, s.invoice_no, s.sold_at, s.customer_id, c.name AS customer_name, s.walk_in_name,
                s.walk_in_phone, s.gross, s.discount, s.net, s.cash, s.card, s.credit, s.voided
           FROM legacy_sales s
           LEFT JOIN customers c ON c.id = s.customer_id
           CROSS JOIN tenants t
          WHERE ($1::uuid IS NULL OR s.customer_id = $1)
            AND ($2 = '' OR s.invoice_no = $2 OR s.walk_in_name ILIKE '%' || $2 || '%'
                 OR s.walk_in_phone LIKE '%' || $2 || '%' OR c.name ILIKE '%' || $2 || '%')
            AND ($3::date IS NULL OR s.sold_at >= ($3::date)::timestamp AT TIME ZONE t.timezone)
            AND ($4::date IS NULL OR s.sold_at < ($4::date + 1)::timestamp AT TIME ZONE t.timezone)
          ORDER BY s.sold_at DESC LIMIT $5",
    )
    .bind(customer)
    .bind(&pattern)
    .bind(q.from)
    .bind(q.to)
    .bind(limit)
    .fetch_all(&mut *conn)
    .await?;
    for bill in &mut bills {
        bill.lines = sqlx::query_as(
            "SELECT description, code, quantity_milli, unit_price, discount, amount, is_return
               FROM legacy_sale_lines WHERE sale_id = $1 ORDER BY line_no",
        )
        .bind(bill.id)
        .fetch_all(&mut *conn)
        .await?;
    }
    Ok(bills)
}

/// `GET /v1/history/sales?q=&from=&to=` — old bills, newest first.
pub async fn sales(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<HistoryQuery>,
) -> ApiResult<Json<Vec<OldBill>>> {
    auth.require(STAFF)?;
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let bills = load(&mut tx, None, &q).await?;
    tx.commit().await?;
    Ok(Json(bills))
}

/// `GET /v1/customers/{id}/history` — one customer's old bills.
pub async fn customer(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Query(q): Query<HistoryQuery>,
) -> ApiResult<Json<Vec<OldBill>>> {
    auth.require(STAFF)?;
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let bills = load(&mut tx, Some(id), &q).await?;
    tx.commit().await?;
    Ok(Json(bills))
}

/// `GET /v1/customer/history` — the signed-in customer's old bills.
pub async fn mine(
    State(state): State<AppState>,
    me: crate::customer::CustomerUser,
) -> ApiResult<Json<Vec<OldBill>>> {
    let mut tx = state.begin_tenant(me.tenant_id).await?;
    let q = HistoryQuery {
        q: String::new(),
        from: None,
        to: None,
        limit: Some(200),
    };
    let bills = load(&mut tx, Some(me.customer_id), &q).await?;
    tx.commit().await?;
    Ok(Json(bills))
}
