//! Stock register, recovery lists, sales insights, marketing campaigns,
//! payment reminders and staff follow-up tasks.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use sqlx::AssertSqlSafe;

use crate::AppState;
use crate::auth::{AuthUser, Role, audit};
use crate::error::{ApiError, ApiResult};
use crate::recovery::{DueItem, due_list};

const STAFF: &[Role] = &[Role::Owner, Role::Manager, Role::Cashier];
const MANAGERS: &[Role] = &[Role::Owner, Role::Manager];
const EVERYONE: &[Role] = &[Role::Owner, Role::Manager, Role::Cashier, Role::Agent];

async fn local_today(conn: &mut sqlx::PgConnection) -> sqlx::Result<Date> {
    sqlx::query_scalar("SELECT (now() AT TIME ZONE timezone)::date FROM tenants")
        .fetch_one(conn)
        .await
}

// ------------------------------------------------------------------ stock

#[derive(Debug, Deserialize)]
pub struct StockQuery {
    pub product_id: Option<Uuid>,
    pub from: Option<Date>,
    pub to: Option<Date>,
    pub kind: Option<String>,
    pub location: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct StockLine {
    pub id: i64,
    pub product_id: Uuid,
    pub product_name: String,
    /// Base units, + in, − out.
    pub quantity: i64,
    pub kind: String,
    pub party: Option<String>,
    pub reference: Option<String>,
    pub reason: Option<String>,
    pub location: Option<String>,
    pub source_id: Uuid,
    #[serde(with = "time::serde::rfc3339")]
    pub occurred_at: OffsetDateTime,
    pub user_name: Option<String>,
    /// Stock of this product after the movement.
    pub balance_after: i64,
}

/// `GET /v1/stock/movements?product_id&from&to&kind` — every unit that came
/// in or went out, with who, why, from/to whom and the running balance.
pub async fn stock_movements(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<StockQuery>,
) -> ApiResult<Json<Vec<StockLine>>> {
    auth.require(STAFF)?;
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let today = local_today(&mut tx).await?;
    let to = q.to.unwrap_or(today);
    let from = q.from.unwrap_or(to - time::Duration::days(30));
    if from > to {
        return Err(ApiError::BadRequest("from is after to".into()));
    }
    let rows = sqlx::query_as(
        "WITH running AS (
             SELECT m.*, sum(m.quantity) OVER (PARTITION BY m.product_id
                                               ORDER BY m.occurred_at, m.id) AS balance_after
               FROM stock_movements m
              WHERE ($1::uuid IS NULL OR m.product_id = $1))
         SELECT r.id, r.product_id, p.name AS product_name, r.quantity, r.kind, r.party,
                r.reference, r.reason, r.location, r.source_id, r.occurred_at, u.name AS user_name,
                r.balance_after::bigint AS balance_after
           FROM running r
           JOIN products p ON p.id = r.product_id
           JOIN tenants t ON t.id = r.tenant_id
           LEFT JOIN users u ON u.id = r.created_by
          WHERE r.occurred_at >= ($2::date)::timestamp AT TIME ZONE t.timezone
            AND r.occurred_at <  ($3::date + 1)::timestamp AT TIME ZONE t.timezone
            AND ($4::text IS NULL OR r.kind = $4)
            AND ($5::text IS NULL OR r.location = $5)
          ORDER BY r.occurred_at DESC, r.id DESC
          LIMIT 2000",
    )
    .bind(q.product_id)
    .bind(from)
    .bind(to)
    .bind(q.kind.as_deref())
    .bind(q.location.as_deref())
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

// ------------------------------------------------------------------ recovery

#[derive(Debug, Deserialize)]
pub struct TodayQuery {
    pub date: Option<Date>,
    pub agent_id: Option<Uuid>,
}

/// `GET /v1/recovery/today?date&agent_id` — who to collect from. Agents see
/// their own customers only.
pub async fn recovery_today(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<TodayQuery>,
) -> ApiResult<Json<Vec<DueItem>>> {
    auth.require(EVERYONE)?;
    let agent = if auth.role == Role::Agent {
        Some(auth.user_id)
    } else {
        q.agent_id
    };
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let date = match q.date {
        Some(d) => d,
        None => local_today(&mut tx).await?,
    };
    let items = due_list(&mut tx, date, agent).await?;
    tx.commit().await?;
    Ok(Json(items))
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct RecoveryPlan {
    /// `daily`, `weekly`, `fortnightly` or `monthly`; `None` = no schedule.
    pub frequency: Option<String>,
    pub amount: Option<i64>,
    pub anchor: Option<Date>,
    pub marketing_opt_in: bool,
    /// `retail` or `wholesale` (trade customer). Left out = unchanged.
    #[serde(default)]
    pub price_tier: Option<String>,
}

/// `GET /v1/customers/{id}/recovery`
pub async fn get_recovery_plan(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<RecoveryPlan>> {
    auth.require(STAFF)?;
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let plan: Option<RecoveryPlan> = sqlx::query_as(
        "SELECT recovery_frequency AS frequency, recovery_amount AS amount,
                recovery_anchor AS anchor, marketing_opt_in, price_tier
           FROM customers WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;
    plan.map(Json).ok_or(ApiError::NotFound)
}

/// `PUT /v1/customers/{id}/recovery` (owner, manager) — set or clear the
/// collection schedule and record marketing consent.
pub async fn set_recovery_plan(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(plan): Json<RecoveryPlan>,
) -> ApiResult<Json<RecoveryPlan>> {
    auth.require(MANAGERS)?;
    if plan
        .frequency
        .as_deref()
        .is_some_and(|f| crate::recovery::parse_frequency(f).is_none())
        || plan.amount.is_some_and(|a| a <= 0)
        || (plan.frequency.is_none() && plan.amount.is_some())
        || plan
            .price_tier
            .as_deref()
            .is_some_and(|t| !["retail", "wholesale"].contains(&t))
    {
        return Err(ApiError::BadRequest("invalid recovery schedule".into()));
    }
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let updated = sqlx::query(
        "UPDATE customers SET recovery_frequency = $2, recovery_amount = $3,
                recovery_anchor = CASE WHEN $2::text IS NULL THEN NULL ELSE $4 END,
                marketing_opt_in = $5, price_tier = coalesce($6, price_tier), updated_at = now()
          WHERE id = $1",
    )
    .bind(id)
    .bind(plan.frequency.as_deref())
    .bind(plan.amount)
    .bind(plan.anchor)
    .bind(plan.marketing_opt_in)
    .bind(plan.price_tier.as_deref())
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
        "recovery_plan_changed",
        "customer",
        Some(id),
    )
    .await?;
    tx.commit().await?;
    get_recovery_plan(State(state), auth, Path(id)).await
}

#[derive(Debug, Deserialize)]
pub struct RangeQuery {
    pub from: Option<Date>,
    pub to: Option<Date>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct CollectorTotals {
    pub user_id: Uuid,
    pub name: String,
    pub role: String,
    /// Paisa collected from customers (reversed payments excluded).
    pub collected: i64,
    pub payments: i64,
    pub visits: i64,
    pub promises: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct DayCollected {
    pub date: Date,
    pub collected: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecoverySummary {
    pub from: Date,
    pub to: Date,
    pub collected: i64,
    pub by_person: Vec<CollectorTotals>,
    pub by_day: Vec<DayCollected>,
}

/// Date range of a report: defaults to today; at most a year.
fn range(q: &RangeQuery, today: Date) -> ApiResult<(Date, Date)> {
    let to = q.to.unwrap_or(today);
    let from = q.from.unwrap_or(to);
    if from > to || (to - from).whole_days() > 366 {
        return Err(ApiError::BadRequest("invalid date range".into()));
    }
    Ok((from, to))
}

/// `GET /v1/recovery/summary?from&to` — daily, weekly or monthly recovery:
/// collections per person and per day. Agents see their own line only.
pub async fn recovery_summary(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<RangeQuery>,
) -> ApiResult<Json<RecoverySummary>> {
    auth.require(EVERYONE)?;
    let only = (auth.role == Role::Agent).then_some(auth.user_id);
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let (from, to) = range(&q, local_today(&mut tx).await?)?;
    let bounds = "b AS (SELECT ($1::date)::timestamp AT TIME ZONE timezone AS lo,
                               ($2::date + 1)::timestamp AT TIME ZONE timezone AS hi, timezone
                          FROM tenants)";
    let payments = "pay AS (
             SELECT e.created_by, e.occurred_at, p.amount
               FROM journal_entries e
               JOIN postings p ON p.entry_id = e.id
               CROSS JOIN b
              WHERE e.kind = 'payment' AND p.account_kind = 'customer_receivable'
                AND p.side = 'credit' AND e.occurred_at >= b.lo AND e.occurred_at < b.hi
                AND NOT EXISTS (SELECT 1 FROM journal_entries r WHERE r.reverses_id = e.id))";
    let by_person: Vec<CollectorTotals> = sqlx::query_as(AssertSqlSafe(format!(
        "WITH {bounds}, {payments}
         SELECT u.id AS user_id, u.name, u.role,
                coalesce((SELECT sum(amount) FROM pay WHERE pay.created_by = u.id), 0)::bigint AS collected,
                (SELECT count(*) FROM pay WHERE pay.created_by = u.id) AS payments,
                (SELECT count(*) FROM visits v, b
                  WHERE v.agent_id = u.id AND v.occurred_at >= b.lo AND v.occurred_at < b.hi) AS visits,
                (SELECT count(*) FROM visits v, b
                  WHERE v.agent_id = u.id AND v.outcome = 'promise'
                    AND v.occurred_at >= b.lo AND v.occurred_at < b.hi) AS promises
           FROM users u
          WHERE ($3::uuid IS NULL OR u.id = $3)
          ORDER BY collected DESC, u.name"
    )))
    .bind(from)
    .bind(to)
    .bind(only)
    .fetch_all(&mut *tx)
    .await?;
    let by_person: Vec<CollectorTotals> = by_person
        .into_iter()
        .filter(|p| p.role == "agent" || p.collected > 0 || p.visits > 0)
        .collect();
    let by_day: Vec<DayCollected> = sqlx::query_as(AssertSqlSafe(format!(
        "WITH {bounds}, {payments}
         SELECT (pay.occurred_at AT TIME ZONE b.timezone)::date AS date,
                sum(pay.amount)::bigint AS collected
           FROM pay CROSS JOIN b
          WHERE ($3::uuid IS NULL OR pay.created_by = $3)
          GROUP BY 1 ORDER BY 1"
    )))
    .bind(from)
    .bind(to)
    .bind(only)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(RecoverySummary {
        from,
        to,
        collected: by_day.iter().map(|d| d.collected).sum(),
        by_person,
        by_day,
    }))
}

// ------------------------------------------------------------------ insights

#[derive(Debug, Deserialize)]
pub struct InsightsQuery {
    /// Look-back window in days (default 30).
    pub days: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ProductSales {
    pub product_id: Uuid,
    pub name: String,
    pub category: Option<String>,
    /// Base units sold.
    pub quantity: i64,
    pub amount: i64,
    pub stock: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct StockAlert {
    pub product_id: Uuid,
    pub name: String,
    pub stock: i64,
    pub reorder_level: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct CustomerFigure {
    pub customer_id: Uuid,
    pub name: String,
    pub phone: Option<String>,
    pub area: Option<String>,
    /// Purchases in the window, or the balance owed, or days since last activity.
    pub value: i64,
    pub balance: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct DaySales {
    pub date: Date,
    pub bills: i64,
    pub amount: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Insights {
    pub days: i32,
    pub top_products: Vec<ProductSales>,
    /// In stock but nothing sold in the window.
    pub not_selling: Vec<ProductSales>,
    pub low_stock: Vec<StockAlert>,
    /// Stock on hand at cost price (paisa).
    pub stock_value: i64,
    pub top_customers: Vec<CustomerFigure>,
    pub top_debtors: Vec<CustomerFigure>,
    /// No bill or payment in the window (value = days since last activity).
    pub inactive_customers: Vec<CustomerFigure>,
    pub new_customers: i64,
    pub sales_by_day: Vec<DaySales>,
}

/// `GET /v1/reports/insights?days=30` (owner, manager) — what sells, what
/// does not, who buys, who owes, who stopped coming.
pub async fn insights(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<InsightsQuery>,
) -> ApiResult<Json<Insights>> {
    auth.require(MANAGERS)?;
    let days = q.days.unwrap_or(30);
    if !(1..=366).contains(&days) {
        return Err(ApiError::BadRequest("days must be 1 to 366".into()));
    }
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let since = "since AS (SELECT ((now() AT TIME ZONE timezone)::date - ($1::int - 1))::timestamp
                                  AT TIME ZONE timezone AS lo, timezone FROM tenants)";
    let sold = "sold AS (
             SELECT l.product_id, sum(l.quantity * l.unit_factor)::bigint AS quantity,
                    sum(l.amount)::bigint AS amount
               FROM bill_lines l
               JOIN journal_entries e ON e.id = l.bill_id
               CROSS JOIN since
              WHERE l.product_id IS NOT NULL AND e.occurred_at >= since.lo
              GROUP BY 1)";
    let top_products: Vec<ProductSales> = sqlx::query_as(AssertSqlSafe(format!(
        "WITH {since}, {sold}
         SELECT p.id AS product_id, p.name, p.category, s.quantity, s.amount,
                coalesce(sb.quantity, 0)::bigint AS stock
           FROM sold s JOIN products p ON p.id = s.product_id
           LEFT JOIN stock_balances sb ON sb.product_id = p.id
          ORDER BY s.amount DESC LIMIT 20"
    )))
    .bind(days)
    .fetch_all(&mut *tx)
    .await?;
    let not_selling: Vec<ProductSales> = sqlx::query_as(AssertSqlSafe(format!(
        "WITH {since}, {sold}
         SELECT p.id AS product_id, p.name, p.category, 0::bigint AS quantity, 0::bigint AS amount,
                sb.quantity AS stock
           FROM products p JOIN stock_balances sb ON sb.product_id = p.id
          WHERE p.active AND sb.quantity > 0
            AND NOT EXISTS (SELECT 1 FROM sold s WHERE s.product_id = p.id)
          ORDER BY sb.quantity * coalesce(p.cost_price, p.retail_price) DESC LIMIT 50"
    )))
    .bind(days)
    .fetch_all(&mut *tx)
    .await?;
    let low_stock: Vec<StockAlert> = sqlx::query_as(
        "SELECT p.id AS product_id, p.name, coalesce(sb.quantity, 0)::bigint AS stock, p.reorder_level
           FROM products p LEFT JOIN stock_balances sb ON sb.product_id = p.id
          WHERE p.active AND p.reorder_level > 0 AND coalesce(sb.quantity, 0) <= p.reorder_level
          ORDER BY coalesce(sb.quantity, 0) - p.reorder_level, p.name LIMIT 200",
    )
    .fetch_all(&mut *tx)
    .await?;
    let stock_value: i64 = sqlx::query_scalar(
        "SELECT coalesce(sum(sb.quantity * coalesce(p.cost_price, 0)), 0)::bigint
           FROM stock_balances sb JOIN products p ON p.id = sb.product_id
          WHERE sb.quantity > 0",
    )
    .fetch_one(&mut *tx)
    .await?;
    let balance = "LEFT JOIN account_balances ab
                          ON ab.account_kind = 'customer_receivable' AND ab.account_ref = c.id";
    let top_customers: Vec<CustomerFigure> = sqlx::query_as(AssertSqlSafe(format!(
        "WITH {since}
         SELECT c.id AS customer_id, c.name, c.phone, c.area, sum(b.net)::bigint AS value,
                coalesce(max(ab.balance), 0)::bigint AS balance
           FROM bills b JOIN journal_entries e ON e.id = b.id
           JOIN customers c ON c.id = b.customer_id
           {balance}
           CROSS JOIN since
          WHERE e.occurred_at >= since.lo
          GROUP BY c.id ORDER BY value DESC LIMIT 20"
    )))
    .bind(days)
    .fetch_all(&mut *tx)
    .await?;
    let top_debtors: Vec<CustomerFigure> = sqlx::query_as(AssertSqlSafe(format!(
        "SELECT c.id AS customer_id, c.name, c.phone, c.area, ab.balance AS value, ab.balance
           FROM customers c {balance}
          WHERE ab.balance > 0 ORDER BY ab.balance DESC LIMIT 20"
    )))
    .fetch_all(&mut *tx)
    .await?;
    let inactive_customers: Vec<CustomerFigure> = sqlx::query_as(AssertSqlSafe(format!(
        "WITH {since},
         last AS (
             SELECT p.account_ref AS customer_id, max(e.occurred_at) AS at
               FROM postings p JOIN journal_entries e ON e.id = p.entry_id
              WHERE p.account_kind = 'customer_receivable' GROUP BY 1)
         SELECT c.id AS customer_id, c.name, c.phone, c.area,
                ((now()::date - coalesce(l.at, c.created_at)::date))::bigint AS value,
                coalesce(ab.balance, 0)::bigint AS balance
           FROM customers c
           LEFT JOIN last l ON l.customer_id = c.id
           {balance}
           CROSS JOIN since
          WHERE coalesce(l.at, c.created_at) < since.lo
          ORDER BY coalesce(ab.balance, 0) DESC, value LIMIT 100"
    )))
    .bind(days)
    .fetch_all(&mut *tx)
    .await?;
    let new_customers: i64 = sqlx::query_scalar(AssertSqlSafe(format!(
        "WITH {since} SELECT count(*) FROM customers c CROSS JOIN since WHERE c.created_at >= since.lo"
    )))
    .bind(days)
    .fetch_one(&mut *tx)
    .await?;
    let sales_by_day: Vec<DaySales> = sqlx::query_as(AssertSqlSafe(format!(
        "WITH {since}
         SELECT (e.occurred_at AT TIME ZONE since.timezone)::date AS date, count(*) AS bills,
                sum(b.net)::bigint AS amount
           FROM bills b JOIN journal_entries e ON e.id = b.id CROSS JOIN since
          WHERE e.occurred_at >= since.lo
          GROUP BY 1 ORDER BY 1"
    )))
    .bind(days)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(Insights {
        days,
        top_products,
        not_selling,
        low_stock,
        stock_value,
        top_customers,
        top_debtors,
        inactive_customers,
        new_customers,
        sales_by_day,
    }))
}

// ------------------------------------------------------------------ marketing

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Audience {
    /// Every customer who agreed to marketing messages.
    All,
    Area {
        area: String,
    },
    /// No bill or payment for `days` days.
    Inactive {
        days: i32,
    },
    /// Bought something in this product category.
    Category {
        category: String,
    },
}

#[derive(Debug, Deserialize)]
pub struct NewCampaign {
    pub id: Uuid,
    pub name: String,
    /// Pre-approved WhatsApp template name (e.g. `new_arrival`, `offer`).
    pub template: String,
    /// Template parameters; `{name}` is replaced by the customer's name.
    #[serde(default)]
    pub params: Vec<String>,
    pub audience: Audience,
    /// Count the audience without sending anything.
    #[serde(default)]
    pub dry_run: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Campaign {
    pub id: Uuid,
    pub name: String,
    pub template: String,
    pub audience: serde_json::Value,
    pub queued: i32,
    pub sent: i64,
    pub failed: i64,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CampaignResult {
    pub id: Uuid,
    pub audience: usize,
    pub queued: usize,
}

const MAX_AUDIENCE: i64 = 5_000;

fn valid_template(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// `POST /v1/campaigns` (owner, manager) — WhatsApp marketing (new arrivals,
/// offers, Eid greetings) to customers who agreed to receive it.
pub async fn create_campaign(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(new): Json<NewCampaign>,
) -> ApiResult<(StatusCode, Json<CampaignResult>)> {
    auth.require(MANAGERS)?;
    let name = new.name.trim();
    if name.is_empty() || name.chars().count() > 120 {
        return Err(ApiError::BadRequest("campaign name is required".into()));
    }
    if !valid_template(&new.template) {
        return Err(ApiError::BadRequest("invalid template name".into()));
    }
    if new.params.len() > 10 || new.params.iter().any(|p| p.chars().count() > 500) {
        return Err(ApiError::BadRequest(
            "too many or too long parameters".into(),
        ));
    }
    let (kind, value, days) = match &new.audience {
        Audience::All => ("all", None, None),
        Audience::Area { area } => ("area", Some(area.trim().to_owned()), None),
        Audience::Category { category } => ("category", Some(category.trim().to_owned()), None),
        Audience::Inactive { days } if (1..=3650).contains(days) => ("inactive", None, Some(*days)),
        Audience::Inactive { .. } => {
            return Err(ApiError::BadRequest("days must be 1 to 3650".into()));
        }
    };
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let audience: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT c.id, c.name, c.phone FROM customers c
          WHERE c.marketing_opt_in AND c.phone IS NOT NULL
            AND CASE $1
                  WHEN 'all' THEN true
                  WHEN 'area' THEN lower(c.area) = lower($2)
                  WHEN 'category' THEN EXISTS (
                      SELECT 1 FROM bills b JOIN bill_lines l ON l.bill_id = b.id
                      JOIN products p ON p.id = l.product_id
                       WHERE b.customer_id = c.id AND lower(p.category) = lower($2))
                  WHEN 'inactive' THEN NOT EXISTS (
                      SELECT 1 FROM postings p JOIN journal_entries e ON e.id = p.entry_id
                       WHERE p.account_kind = 'customer_receivable' AND p.account_ref = c.id
                         AND e.occurred_at >= now() - make_interval(days => $3))
                     AND c.created_at < now() - make_interval(days => $3)
                  ELSE false END
          ORDER BY c.name LIMIT $4",
    )
    .bind(kind)
    .bind(value)
    .bind(days.unwrap_or(0))
    .bind(MAX_AUDIENCE + 1)
    .fetch_all(&mut *tx)
    .await?;
    if audience.len() as i64 > MAX_AUDIENCE {
        return Err(ApiError::BadRequest(format!(
            "audience is larger than {MAX_AUDIENCE}; narrow it down"
        )));
    }
    if new.dry_run {
        tx.commit().await?;
        return Ok((
            StatusCode::OK,
            Json(CampaignResult {
                id: new.id,
                audience: audience.len(),
                queued: 0,
            }),
        ));
    }
    let inserted = sqlx::query(
        "INSERT INTO campaigns (id, tenant_id, name, template, params, audience, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT (id) DO NOTHING",
    )
    .bind(new.id)
    .bind(auth.tenant_id)
    .bind(name)
    .bind(&new.template)
    .bind(serde_json::json!(new.params))
    .bind(serde_json::json!(new.audience))
    .bind(auth.user_id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if inserted == 0 {
        // Retry of a campaign that was already queued.
        let queued: i32 = sqlx::query_scalar("SELECT queued FROM campaigns WHERE id = $1")
            .bind(new.id)
            .fetch_one(&mut *tx)
            .await?;
        tx.commit().await?;
        return Ok((
            StatusCode::OK,
            Json(CampaignResult {
                id: new.id,
                audience: audience.len(),
                queued: usize::try_from(queued).unwrap_or(0),
            }),
        ));
    }
    let mut queued = 0usize;
    for (_, customer_name, phone) in &audience {
        let params: Vec<String> = new
            .params
            .iter()
            .map(|p| p.replace("{name}", customer_name))
            .collect();
        if crate::notify::enqueue(
            &mut tx,
            auth.tenant_id,
            new.id,
            "campaign",
            phone,
            &new.template,
            &params,
        )
        .await?
        {
            queued += 1;
        }
    }
    sqlx::query("UPDATE campaigns SET queued = $2 WHERE id = $1")
        .bind(new.id)
        .bind(i32::try_from(queued).unwrap_or(i32::MAX))
        .execute(&mut *tx)
        .await?;
    audit(
        &mut tx,
        auth.tenant_id,
        Some(auth.user_id),
        Some(auth.device_id),
        "campaign_sent",
        "campaign",
        Some(new.id),
    )
    .await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(CampaignResult {
            id: new.id,
            audience: audience.len(),
            queued,
        }),
    ))
}

/// `GET /v1/campaigns` (owner, manager) — with delivery counts.
pub async fn campaigns(
    State(state): State<AppState>,
    auth: AuthUser,
) -> ApiResult<Json<Vec<Campaign>>> {
    auth.require(MANAGERS)?;
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let rows = sqlx::query_as(
        "SELECT c.id, c.name, c.template, c.audience, c.queued,
                (SELECT count(*) FROM notifications n
                  WHERE n.source_id = c.id AND n.status IN ('sent', 'delivered', 'read')) AS sent,
                (SELECT count(*) FROM notifications n
                  WHERE n.source_id = c.id AND n.status = 'failed') AS failed,
                c.created_at
           FROM campaigns c ORDER BY c.created_at DESC LIMIT 100",
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemindersQueued {
    pub queued: usize,
}

/// `POST /v1/reminders/run` (owner, manager) — queue today's payment
/// reminders now instead of waiting for the reminder hour.
pub async fn run_reminders(
    State(state): State<AppState>,
    auth: AuthUser,
) -> ApiResult<Json<RemindersQueued>> {
    auth.require(MANAGERS)?;
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let today = local_today(&mut tx).await?;
    let queued = crate::recovery::queue_payment_reminders(&mut tx, auth.tenant_id, today).await?;
    tx.commit().await?;
    Ok(Json(RemindersQueued { queued }))
}

// ------------------------------------------------------------------ tasks

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Task {
    pub id: Uuid,
    pub title: String,
    pub due_date: Date,
    pub customer_id: Option<Uuid>,
    pub customer_name: Option<String>,
    pub assigned_to: Option<Uuid>,
    pub assigned_name: Option<String>,
    pub done: bool,
}

#[derive(Debug, Deserialize)]
pub struct TaskQuery {
    /// Include finished tasks of the last 30 days.
    #[serde(default)]
    pub all: bool,
}

/// `GET /v1/tasks` — open follow-ups. Agents and cashiers see their own and
/// unassigned ones.
pub async fn tasks(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<TaskQuery>,
) -> ApiResult<Json<Vec<Task>>> {
    auth.require(EVERYONE)?;
    let mine = (!MANAGERS.contains(&auth.role)).then_some(auth.user_id);
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let rows = sqlx::query_as(
        "SELECT t.id, t.title, t.due_date, t.customer_id, c.name AS customer_name, t.assigned_to,
                u.name AS assigned_name, t.done_at IS NOT NULL AS done
           FROM tasks t
           LEFT JOIN customers c ON c.id = t.customer_id
           LEFT JOIN users u ON u.id = t.assigned_to
          WHERE (t.done_at IS NULL OR ($1 AND t.done_at > now() - interval '30 days'))
            AND ($2::uuid IS NULL OR t.assigned_to IS NULL OR t.assigned_to = $2)
          ORDER BY t.done_at IS NOT NULL, t.due_date, t.created_at LIMIT 500",
    )
    .bind(q.all)
    .bind(mine)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Debug, Deserialize)]
pub struct NewTask {
    pub id: Uuid,
    pub title: String,
    pub due_date: Date,
    pub customer_id: Option<Uuid>,
    pub assigned_to: Option<Uuid>,
}

/// `POST /v1/tasks` (staff) — idempotent on `id`.
pub async fn create_task(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(new): Json<NewTask>,
) -> ApiResult<StatusCode> {
    auth.require(STAFF)?;
    let title = new.title.trim();
    if title.is_empty() || title.chars().count() > 300 {
        return Err(ApiError::BadRequest("task title is required".into()));
    }
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    sqlx::query(
        "INSERT INTO tasks (id, tenant_id, title, due_date, customer_id, assigned_to, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT (id) DO NOTHING",
    )
    .bind(new.id)
    .bind(auth.tenant_id)
    .bind(title)
    .bind(new.due_date)
    .bind(new.customer_id)
    .bind(new.assigned_to)
    .bind(auth.user_id)
    .execute(&mut *tx)
    .await
    .map_err(|e| match e.as_database_error() {
        Some(d) if d.is_foreign_key_violation() => {
            ApiError::BadRequest("unknown customer or staff member".into())
        }
        _ => e.into(),
    })?;
    tx.commit().await?;
    Ok(StatusCode::CREATED)
}

/// `POST /v1/tasks/{id}/done`
pub async fn finish_task(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    auth.require(EVERYONE)?;
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let updated = sqlx::query(
        "UPDATE tasks SET done_at = now(), done_by = $2
          WHERE id = $1 AND done_at IS NULL
            AND ($3 OR assigned_to IS NULL OR assigned_to = $2)",
    )
    .bind(id)
    .bind(auth.user_id)
    .bind(MANAGERS.contains(&auth.role))
    .execute(&mut *tx)
    .await?
    .rows_affected();
    tx.commit().await?;
    if updated == 0 {
        return Err(ApiError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_names() {
        assert!(valid_template("new_arrival"));
        assert!(!valid_template("New Arrival"));
        assert!(!valid_template(""));
    }

    #[test]
    fn audience_wire_format() {
        let a: Audience = serde_json::from_str(r#"{"kind":"area","area":"Saddar"}"#).unwrap();
        assert_eq!(
            a,
            Audience::Area {
                area: "Saddar".into()
            }
        );
        let a: Audience = serde_json::from_str(r#"{"kind":"inactive","days":60}"#).unwrap();
        assert_eq!(a, Audience::Inactive { days: 60 });
    }

    #[test]
    fn ranges() {
        let day = |d| Date::from_calendar_date(2027, time::Month::January, d).unwrap();
        let today = day(10);
        let q = RangeQuery {
            from: None,
            to: None,
        };
        assert_eq!(range(&q, today).unwrap(), (today, today));
        let q = RangeQuery {
            from: Some(day(11)),
            to: Some(today),
        };
        assert!(range(&q, today).is_err());
    }
}
