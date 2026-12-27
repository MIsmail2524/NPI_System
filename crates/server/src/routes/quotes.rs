//! Quotations (estimates for contractors and builders) and special orders
//! (items not in stock, ordered from a supplier for one customer).
//!
//! Neither touches the money ledger or stock. A quotation becomes money only
//! when the counter bills it through the normal (offline, idempotent) sale;
//! special-order goods come in through Purchases.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use retailos_core::Paisa;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

use crate::AppState;
use crate::auth::{AuthUser, Role, audit};
use crate::error::{ApiError, ApiResult};
use crate::notify;

const STAFF: &[Role] = &[Role::Owner, Role::Manager, Role::Cashier];
const MAX_LINES: usize = 200;

async fn local_today(conn: &mut PgConnection) -> sqlx::Result<Date> {
    sqlx::query_scalar("SELECT (now() AT TIME ZONE timezone)::date FROM tenants")
        .fetch_one(conn)
        .await
}

/// Next human number for a table, one at a time per shop.
async fn next_number(conn: &mut PgConnection, tenant_id: Uuid, table: &str) -> sqlx::Result<i64> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1 || $2::text))")
        .bind(table)
        .bind(tenant_id)
        .execute(&mut *conn)
        .await?;
    let sql = match table {
        "quotations" => "SELECT coalesce(max(number), 0) + 1 FROM quotations",
        _ => "SELECT coalesce(max(number), 0) + 1 FROM special_orders",
    };
    sqlx::query_scalar(sql).fetch_one(conn).await
}

fn trimmed(s: Option<&str>) -> Option<&str> {
    s.map(str::trim).filter(|v| !v.is_empty())
}

fn valid_phone(p: &str) -> bool {
    let digits = p.strip_prefix('+').unwrap_or(p);
    (7..=15).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit())
}

/// Who the paper is for: a saved customer, or a name (and phone) typed in.
async fn party(
    conn: &mut PgConnection,
    customer_id: Option<Uuid>,
    name: Option<&str>,
    phone: Option<&str>,
) -> ApiResult<(String, Option<String>)> {
    let phone = trimmed(phone).map(|p| p.replace([' ', '-'], ""));
    if phone.as_deref().is_some_and(|p| !valid_phone(p)) {
        return Err(ApiError::BadRequest("phone number is not valid".into()));
    }
    if let Some(id) = customer_id {
        let row: Option<(String, Option<String>)> =
            sqlx::query_as("SELECT name, phone FROM customers WHERE id = $1")
                .bind(id)
                .fetch_optional(&mut *conn)
                .await?;
        let (c_name, c_phone) = row.ok_or(ApiError::BadRequest("unknown customer".into()))?;
        return Ok((
            trimmed(name).map_or(c_name, str::to_owned),
            phone.or(c_phone),
        ));
    }
    let name = trimmed(name).ok_or(ApiError::BadRequest("customer name is required".into()))?;
    if name.chars().count() > 200 {
        return Err(ApiError::BadRequest("name is too long".into()));
    }
    Ok((name.to_owned(), phone))
}

/// Database errors a client can fix, in plain words.
fn insert_error(e: sqlx::Error, fk: &str) -> ApiError {
    match e.as_database_error() {
        Some(d) if d.is_foreign_key_violation() => ApiError::BadRequest(fk.into()),
        // The id is taken (by another shop, as RLS hides other shops' rows).
        Some(d) if d.is_unique_violation() => ApiError::Conflict("this id is already used".into()),
        _ => e.into(),
    }
}

// ------------------------------------------------------------- quotations

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuoteLine {
    pub product_id: Option<Uuid>,
    pub description: String,
    pub quantity: i64,
    pub unit: String,
    /// Paisa per unit.
    pub unit_price: i64,
    /// Paisa off this line.
    #[serde(default)]
    pub discount: i64,
    /// Filled by the server: quantity × unit price − discount.
    #[serde(default)]
    pub amount: i64,
}

/// Line amount in whole paisa; `None` when the line is not valid.
pub fn line_amount(l: &QuoteLine) -> Option<i64> {
    if l.quantity <= 0 || l.unit_price < 0 || l.discount < 0 {
        return None;
    }
    let gross = l.quantity.checked_mul(l.unit_price)?;
    let net = gross.checked_sub(l.discount)?;
    (net >= 0).then_some(net)
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Quotation {
    pub id: Uuid,
    pub number: i64,
    pub customer_id: Option<Uuid>,
    pub party_name: String,
    pub party_phone: Option<String>,
    pub valid_until: Date,
    pub note: Option<String>,
    pub total: i64,
    pub status: String,
    pub bill_number: Option<String>,
    pub created_by_name: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    pub lines: sqlx::types::Json<Vec<QuoteLine>>,
}

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    /// One status, `active` (default: open and accepted) or `all`.
    pub status: Option<String>,
}

/// `GET /v1/quotations` (staff) — newest first.
pub async fn quotations(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<ListQuery>,
) -> ApiResult<Json<Vec<Quotation>>> {
    auth.require(STAFF)?;
    let status = q.status.unwrap_or_else(|| "active".into());
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let rows = sqlx::query_as(
        "SELECT q.id, q.number, q.customer_id, q.party_name, q.party_phone, q.valid_until, q.note,
                q.total, q.status, q.bill_number, u.name AS created_by_name, q.created_at,
                coalesce((SELECT json_agg(json_build_object(
                    'product_id', l.product_id, 'description', l.description, 'quantity', l.quantity,
                    'unit', l.unit, 'unit_price', l.unit_price, 'discount', l.discount, 'amount', l.amount)
                    ORDER BY l.line_no)
                  FROM quotation_lines l WHERE l.quotation_id = q.id), '[]'::json) AS lines
           FROM quotations q
           LEFT JOIN users u ON u.id = q.created_by
          WHERE $1 = 'all' OR q.status = $1 OR ($1 = 'active' AND q.status IN ('open', 'accepted'))
          ORDER BY q.created_at DESC LIMIT 300",
    )
    .bind(&status)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Debug, Deserialize)]
pub struct NewQuotation {
    pub id: Uuid,
    pub customer_id: Option<Uuid>,
    pub party_name: Option<String>,
    pub party_phone: Option<String>,
    /// How many days the prices hold (1–90).
    pub valid_days: i64,
    pub note: Option<String>,
    pub lines: Vec<QuoteLine>,
}

#[derive(Debug, Serialize)]
pub struct Created {
    pub id: Uuid,
    pub number: i64,
    pub total: i64,
}

/// `POST /v1/quotations` (staff) — idempotent on `id`; the server works out
/// every line amount and the total.
pub async fn create_quotation(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(new): Json<NewQuotation>,
) -> ApiResult<(StatusCode, Json<Created>)> {
    auth.require(STAFF)?;
    if new.lines.is_empty() || new.lines.len() > MAX_LINES {
        return Err(ApiError::BadRequest(
            "a quotation needs 1 to 200 lines".into(),
        ));
    }
    if !(1..=90).contains(&new.valid_days) {
        return Err(ApiError::BadRequest("valid for 1 to 90 days".into()));
    }
    let note = trimmed(new.note.as_deref());
    if note.is_some_and(|n| n.chars().count() > 500) {
        return Err(ApiError::BadRequest("note is too long".into()));
    }
    let mut lines = Vec::with_capacity(new.lines.len());
    let mut total: i64 = 0;
    for l in &new.lines {
        let description = l.description.trim();
        let unit = l.unit.trim();
        if description.is_empty() || description.chars().count() > 200 {
            return Err(ApiError::BadRequest("every line needs an item name".into()));
        }
        if unit.is_empty() || unit.chars().count() > 20 {
            return Err(ApiError::BadRequest("every line needs a unit".into()));
        }
        let amount = line_amount(l).ok_or(ApiError::BadRequest(
            "quantities must be above zero and discounts not more than the line".into(),
        ))?;
        total = total
            .checked_add(amount)
            .ok_or(ApiError::BadRequest("total is too large".into()))?;
        lines.push(QuoteLine {
            description: description.to_owned(),
            unit: unit.to_owned(),
            amount,
            ..l.clone()
        });
    }

    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let existing: Option<(i64, i64)> =
        sqlx::query_as("SELECT number, total FROM quotations WHERE id = $1")
            .bind(new.id)
            .fetch_optional(&mut *tx)
            .await?;
    if let Some((number, total)) = existing {
        tx.commit().await?;
        return Ok((
            StatusCode::OK,
            Json(Created {
                id: new.id,
                number,
                total,
            }),
        ));
    }
    let (name, phone) = party(
        &mut tx,
        new.customer_id,
        new.party_name.as_deref(),
        new.party_phone.as_deref(),
    )
    .await?;
    let valid_until = local_today(&mut tx).await? + Duration::days(new.valid_days);
    let number = next_number(&mut tx, auth.tenant_id, "quotations").await?;
    sqlx::query(
        "INSERT INTO quotations (id, tenant_id, number, customer_id, party_name, party_phone,
                                 valid_until, note, total, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(new.id)
    .bind(auth.tenant_id)
    .bind(number)
    .bind(new.customer_id)
    .bind(&name)
    .bind(&phone)
    .bind(valid_until)
    .bind(note)
    .bind(total)
    .bind(auth.user_id)
    .execute(&mut *tx)
    .await
    .map_err(|e| insert_error(e, "unknown customer"))?;
    for (i, l) in lines.iter().enumerate() {
        let line_no =
            i32::try_from(i + 1).map_err(|_| ApiError::BadRequest("too many lines".into()))?;
        sqlx::query(
            "INSERT INTO quotation_lines (tenant_id, quotation_id, line_no, product_id, description,
                                          quantity, unit, unit_price, discount, amount)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(auth.tenant_id)
        .bind(new.id)
        .bind(line_no)
        .bind(l.product_id)
        .bind(&l.description)
        .bind(l.quantity)
        .bind(&l.unit)
        .bind(l.unit_price)
        .bind(l.discount)
        .bind(l.amount)
        .execute(&mut *tx)
        .await
        .map_err(|e| insert_error(e, "unknown product"))?;
    }
    audit(
        &mut tx,
        auth.tenant_id,
        Some(auth.user_id),
        Some(auth.device_id),
        "quotation_created",
        "quotation",
        Some(new.id),
    )
    .await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(Created {
            id: new.id,
            number,
            total,
        }),
    ))
}

#[derive(Debug, Deserialize)]
pub struct QuoteStatus {
    pub status: String,
    pub bill_number: Option<String>,
}

/// Steps a quotation may take.
pub fn quote_may_move(from: &str, to: &str) -> bool {
    matches!(
        (from, to),
        ("open", "accepted" | "declined" | "billed")
            | ("accepted", "billed" | "declined")
            | ("declined", "open")
    )
}

/// `POST /v1/quotations/{id}/status` (staff)
pub async fn set_quotation_status(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(body): Json<QuoteStatus>,
) -> ApiResult<StatusCode> {
    auth.require(STAFF)?;
    let bill = trimmed(body.bill_number.as_deref());
    if bill.is_some_and(|b| b.chars().count() > 40) {
        return Err(ApiError::BadRequest("bill number is too long".into()));
    }
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let from: Option<String> =
        sqlx::query_scalar("SELECT status FROM quotations WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
    let from = from.ok_or(ApiError::NotFound)?;
    if from == body.status {
        tx.commit().await?;
        return Ok(StatusCode::NO_CONTENT);
    }
    if !quote_may_move(&from, &body.status) {
        return Err(ApiError::Conflict(format!(
            "a quotation that is {from} cannot become {}",
            body.status
        )));
    }
    sqlx::query(
        "UPDATE quotations SET status = $2, bill_number = coalesce($3, bill_number), updated_at = now()
          WHERE id = $1",
    )
    .bind(id)
    .bind(&body.status)
    .bind(bill)
    .execute(&mut *tx)
    .await?;
    audit(
        &mut tx,
        auth.tenant_id,
        Some(auth.user_id),
        Some(auth.device_id),
        &format!("quotation_{}", body.status),
        "quotation",
        Some(id),
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /v1/quotations/{id}/send` (staff) — WhatsApp the quotation summary to
/// the customer (template `quotation_sent`).
pub async fn send_quotation(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    auth.require(STAFF)?;
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let row: Option<(i64, String, Option<String>, i64, Date)> = sqlx::query_as(
        "SELECT number, party_name, party_phone, total, valid_until FROM quotations WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let (number, name, phone, total, valid_until) = row.ok_or(ApiError::NotFound)?;
    let phone = phone.ok_or(ApiError::BadRequest(
        "this quotation has no phone number".into(),
    ))?;
    let params = [
        name,
        number.to_string(),
        Paisa::new(total).to_string(),
        valid_until.to_string(),
    ];
    let queued = notify::enqueue(
        &mut tx,
        auth.tenant_id,
        id,
        "quotation_sent",
        &phone,
        "quotation_sent",
        &params,
    )
    .await?;
    if !queued {
        return Err(ApiError::Conflict("already sent to this number".into()));
    }
    tx.commit().await?;
    Ok(StatusCode::ACCEPTED)
}

// ---------------------------------------------------------- special orders

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct SpecialOrder {
    pub id: Uuid,
    pub number: i64,
    pub customer_id: Option<Uuid>,
    pub party_name: String,
    pub party_phone: Option<String>,
    pub item: String,
    pub quantity: i64,
    pub unit: String,
    pub quoted_price: Option<i64>,
    pub supplier_id: Option<Uuid>,
    pub supplier_name: Option<String>,
    pub expected_on: Option<Date>,
    pub note: Option<String>,
    pub status: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

/// `GET /v1/special-orders` (staff) — `active` (default) or `all`.
pub async fn special_orders(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<ListQuery>,
) -> ApiResult<Json<Vec<SpecialOrder>>> {
    auth.require(STAFF)?;
    let all = q.status.as_deref() == Some("all");
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let rows = sqlx::query_as(
        "SELECT o.id, o.number, o.customer_id, o.party_name, o.party_phone, o.item, o.quantity, o.unit,
                o.quoted_price, o.supplier_id, s.name AS supplier_name, o.expected_on, o.note, o.status,
                o.created_at, o.updated_at
           FROM special_orders o
           LEFT JOIN suppliers s ON s.id = o.supplier_id
          WHERE $1 OR o.status IN ('requested', 'ordered', 'arrived')
             OR o.updated_at > now() - interval '7 days'
          ORDER BY o.status IN ('collected', 'cancelled'), o.created_at DESC LIMIT 300",
    )
    .bind(all)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Debug, Deserialize)]
pub struct NewSpecialOrder {
    pub id: Uuid,
    pub customer_id: Option<Uuid>,
    pub party_name: Option<String>,
    pub party_phone: Option<String>,
    pub item: String,
    pub quantity: i64,
    pub unit: String,
    pub quoted_price: Option<i64>,
    pub supplier_id: Option<Uuid>,
    pub note: Option<String>,
}

/// `POST /v1/special-orders` (staff) — idempotent on `id`.
pub async fn create_special_order(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(new): Json<NewSpecialOrder>,
) -> ApiResult<(StatusCode, Json<Created>)> {
    auth.require(STAFF)?;
    let item = new.item.trim();
    let unit = new.unit.trim();
    if item.is_empty() || item.chars().count() > 200 {
        return Err(ApiError::BadRequest("say what the customer wants".into()));
    }
    if unit.is_empty() || unit.chars().count() > 20 || new.quantity <= 0 {
        return Err(ApiError::BadRequest(
            "quantity must be above zero, with a unit".into(),
        ));
    }
    if new.quoted_price.is_some_and(|p| p < 0) {
        return Err(ApiError::BadRequest("price cannot be below zero".into()));
    }
    let note = trimmed(new.note.as_deref());
    if note.is_some_and(|n| n.chars().count() > 500) {
        return Err(ApiError::BadRequest("note is too long".into()));
    }
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let existing: Option<i64> =
        sqlx::query_scalar("SELECT number FROM special_orders WHERE id = $1")
            .bind(new.id)
            .fetch_optional(&mut *tx)
            .await?;
    if let Some(number) = existing {
        tx.commit().await?;
        return Ok((
            StatusCode::OK,
            Json(Created {
                id: new.id,
                number,
                total: 0,
            }),
        ));
    }
    let (name, phone) = party(
        &mut tx,
        new.customer_id,
        new.party_name.as_deref(),
        new.party_phone.as_deref(),
    )
    .await?;
    let number = next_number(&mut tx, auth.tenant_id, "special_orders").await?;
    sqlx::query(
        "INSERT INTO special_orders (id, tenant_id, number, customer_id, party_name, party_phone, item,
                                     quantity, unit, quoted_price, supplier_id, note, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
    )
    .bind(new.id)
    .bind(auth.tenant_id)
    .bind(number)
    .bind(new.customer_id)
    .bind(&name)
    .bind(&phone)
    .bind(item)
    .bind(new.quantity)
    .bind(unit)
    .bind(new.quoted_price)
    .bind(new.supplier_id)
    .bind(note)
    .bind(auth.user_id)
    .execute(&mut *tx)
    .await
    .map_err(|e| insert_error(e, "unknown supplier"))?;
    audit(
        &mut tx,
        auth.tenant_id,
        Some(auth.user_id),
        Some(auth.device_id),
        "special_order_created",
        "special_order",
        Some(new.id),
    )
    .await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(Created {
            id: new.id,
            number,
            total: 0,
        }),
    ))
}

#[derive(Debug, Deserialize)]
pub struct SpecialStatus {
    pub status: String,
    pub supplier_id: Option<Uuid>,
    pub expected_on: Option<Date>,
    pub note: Option<String>,
}

/// Steps a special order may take: requested → ordered → arrived → collected,
/// or cancelled before it is collected.
pub fn special_may_move(from: &str, to: &str) -> bool {
    matches!(
        (from, to),
        ("requested", "ordered" | "cancelled")
            | ("ordered", "arrived" | "cancelled")
            | ("arrived", "collected" | "cancelled")
    )
}

/// `POST /v1/special-orders/{id}/status` (staff) — the customer hears on
/// WhatsApp when it is ordered (with the expected date) and when it arrives.
pub async fn set_special_status(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(body): Json<SpecialStatus>,
) -> ApiResult<StatusCode> {
    auth.require(STAFF)?;
    let note = trimmed(body.note.as_deref());
    if note.is_some_and(|n| n.chars().count() > 500) {
        return Err(ApiError::BadRequest("note is too long".into()));
    }
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let row: Option<(String, i64, String, Option<String>, String)> = sqlx::query_as(
        "SELECT status, number, party_name, party_phone, item FROM special_orders WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let (from, number, name, phone, item) = row.ok_or(ApiError::NotFound)?;
    if from == body.status {
        tx.commit().await?;
        return Ok(StatusCode::NO_CONTENT);
    }
    if !special_may_move(&from, &body.status) {
        return Err(ApiError::Conflict(format!(
            "a special order that is {from} cannot become {}",
            body.status
        )));
    }
    sqlx::query(
        "UPDATE special_orders
            SET status = $2, supplier_id = coalesce($3, supplier_id), expected_on = coalesce($4, expected_on),
                note = coalesce($5, note), updated_at = now()
          WHERE id = $1",
    )
    .bind(id)
    .bind(&body.status)
    .bind(body.supplier_id)
    .bind(body.expected_on)
    .bind(note)
    .execute(&mut *tx)
    .await
    .map_err(|e| match e.as_database_error() {
        Some(d) if d.is_foreign_key_violation() => ApiError::BadRequest("unknown supplier".into()),
        _ => e.into(),
    })?;
    let message = match body.status.as_str() {
        "ordered" => Some((
            "special_order_ordered",
            vec![
                name,
                item,
                number.to_string(),
                body.expected_on
                    .map_or_else(|| "-".to_owned(), |d| d.to_string()),
            ],
        )),
        "arrived" => Some((
            "special_order_arrived",
            vec![name, item, number.to_string()],
        )),
        _ => None,
    };
    if let (Some((template, params)), Some(phone)) = (message, phone) {
        notify::enqueue(
            &mut tx,
            auth.tenant_id,
            id,
            template,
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
        &format!("special_order_{}", body.status),
        "special_order",
        Some(id),
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(quantity: i64, unit_price: i64, discount: i64) -> QuoteLine {
        QuoteLine {
            product_id: None,
            description: "Door hinge".into(),
            quantity,
            unit: "pc".into(),
            unit_price,
            discount,
            amount: 0,
        }
    }

    #[test]
    fn line_amounts_are_whole_paisa() {
        assert_eq!(line_amount(&line(24, 15_000, 0)), Some(360_000));
        assert_eq!(line_amount(&line(2, 15_000, 5_000)), Some(25_000));
        assert_eq!(line_amount(&line(2, 15_000, 30_000)), Some(0));
        assert_eq!(line_amount(&line(2, 15_000, 30_001)), None);
        assert_eq!(line_amount(&line(0, 15_000, 0)), None);
        assert_eq!(line_amount(&line(1, -1, 0)), None);
        assert_eq!(line_amount(&line(1, 1, -1)), None);
        assert_eq!(line_amount(&line(i64::MAX, 2, 0)), None);
    }

    #[test]
    fn quotation_steps() {
        assert!(quote_may_move("open", "accepted"));
        assert!(quote_may_move("accepted", "billed"));
        assert!(quote_may_move("declined", "open"));
        assert!(!quote_may_move("billed", "open"));
        assert!(!quote_may_move("billed", "declined"));
    }

    #[test]
    fn special_order_steps() {
        assert!(special_may_move("requested", "ordered"));
        assert!(special_may_move("ordered", "arrived"));
        assert!(special_may_move("arrived", "collected"));
        assert!(special_may_move("ordered", "cancelled"));
        assert!(!special_may_move("requested", "arrived"));
        assert!(!special_may_move("collected", "cancelled"));
        assert!(!special_may_move("cancelled", "ordered"));
    }

    #[test]
    fn phones() {
        assert!(valid_phone("03001234567"));
        assert!(valid_phone("+923001234567"));
        assert!(!valid_phone("0300-123"));
        assert!(!valid_phone("abc"));
    }
}
