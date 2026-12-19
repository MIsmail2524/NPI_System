//! Read-only reports: day summary, promises, owner dashboard.

use axum::Json;
use axum::extract::{Query, State};
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::AppState;
use crate::auth::{AuthUser, Role};
use crate::error::{ApiError, ApiResult};

const STAFF: &[Role] = &[Role::Owner, Role::Manager, Role::Cashier];
const MANAGERS: &[Role] = &[Role::Owner, Role::Manager];

/// The shop's local calendar day for an instant.
async fn local_today(conn: &mut sqlx::PgConnection) -> sqlx::Result<Date> {
    sqlx::query_scalar("SELECT (now() AT TIME ZONE timezone)::date FROM tenants")
        .fetch_one(conn)
        .await
}

#[derive(Debug, Deserialize)]
pub struct DayQuery {
    pub date: Option<Date>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct DayLine {
    pub kind: String,
    pub account_kind: String,
    /// Signed paisa (debit +, credit −) for the day.
    pub amount: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct DayClosing {
    pub id: Uuid,
    pub expected_cash: i64,
    pub counted_cash: i64,
    pub variance: i64,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DayTotals {
    pub sales: i64,
    pub discounts: i64,
    pub credit_given: i64,
    pub collected_at_shop: i64,
    pub collected_by_agents: i64,
    pub agent_handovers: i64,
    pub expenses: i64,
    pub returns: i64,
    /// Net change of the cash drawer.
    pub cash_movement: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DayReport {
    pub date: Date,
    pub totals: DayTotals,
    pub lines: Vec<DayLine>,
    pub closings: Vec<DayClosing>,
    /// Cash in the drawer according to the ledger right now.
    pub cash_balance: i64,
}

fn totals(lines: &[DayLine]) -> DayTotals {
    let mut t = DayTotals::default();
    for l in lines {
        let a = l.amount;
        match (l.kind.as_str(), l.account_kind.as_str()) {
            (_, "sales") => t.sales -= a,
            (_, "discount_allowed") => t.discounts += a,
            ("sale", "customer_receivable") => t.credit_given += a,
            ("payment", "cash") => t.collected_at_shop += a,
            ("payment", "agent_cash") => t.collected_by_agents += a,
            ("agent_handover", "cash") => t.agent_handovers += a,
            (_, "expense") => t.expenses += a,
            (_, "sales_returns") => t.returns += a,
            _ => {}
        }
        if l.account_kind == "cash" {
            t.cash_movement += a;
        }
    }
    t
}

/// `GET /v1/reports/day?date=YYYY-MM-DD` (default: today in the shop's timezone)
pub async fn day(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<DayQuery>,
) -> ApiResult<Json<DayReport>> {
    auth.require(STAFF)?;
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let date = match q.date {
        Some(d) => d,
        None => local_today(&mut tx).await?,
    };
    let lines: Vec<DayLine> = sqlx::query_as(
        "SELECT e.kind, p.account_kind,
                sum(CASE p.side WHEN 'debit' THEN p.amount ELSE -p.amount END)::bigint AS amount
           FROM journal_entries e
           JOIN postings p ON p.entry_id = e.id
           JOIN tenants t ON t.id = e.tenant_id
          WHERE e.occurred_at >= ($1::date)::timestamp AT TIME ZONE t.timezone
            AND e.occurred_at <  ($1::date + 1)::timestamp AT TIME ZONE t.timezone
          GROUP BY 1, 2 ORDER BY 1, 2",
    )
    .bind(date)
    .fetch_all(&mut *tx)
    .await?;
    let closings: Vec<DayClosing> = sqlx::query_as(
        "SELECT id, expected_cash, counted_cash, variance, created_at
           FROM day_closings WHERE business_date = $1 ORDER BY created_at",
    )
    .bind(date)
    .fetch_all(&mut *tx)
    .await?;
    let cash_balance = crate::ledger::balance(
        &mut tx,
        auth.tenant_id,
        retailos_core::ledger::Account::Cash,
    )
    .await?;
    tx.commit().await?;
    Ok(Json(DayReport {
        date,
        totals: totals(&lines),
        lines,
        closings,
        cash_balance,
    }))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PromiseStatus {
    Kept,
    Broken,
    Upcoming,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Promise {
    pub visit_id: Uuid,
    pub customer_id: Uuid,
    pub customer_name: String,
    pub agent_id: Uuid,
    pub promise_date: Date,
    pub promise_amount: Option<i64>,
    /// Paisa paid by the customer since the promise was made.
    pub paid_since: i64,
    pub status: PromiseStatus,
}

#[derive(sqlx::FromRow)]
struct PromiseRow {
    visit_id: Uuid,
    customer_id: Uuid,
    customer_name: String,
    agent_id: Uuid,
    promise_date: Date,
    promise_amount: Option<i64>,
    paid_since: i64,
}

/// `GET /v1/reports/promises` — promises from the last 60 days. Agents see
/// their own customers only.
pub async fn promises(
    State(state): State<AppState>,
    auth: AuthUser,
) -> ApiResult<Json<Vec<Promise>>> {
    auth.require(&[Role::Owner, Role::Manager, Role::Cashier, Role::Agent])?;
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let today = local_today(&mut tx).await?;
    let agent = (auth.role == Role::Agent).then_some(auth.user_id);
    let rows: Vec<PromiseRow> = sqlx::query_as(
        "SELECT v.id AS visit_id, v.customer_id, c.name AS customer_name, v.agent_id,
                v.promise_date, v.promise_amount,
                coalesce((
                    SELECT sum(p.amount) FROM postings p JOIN journal_entries e ON e.id = p.entry_id
                     WHERE p.account_kind = 'customer_receivable' AND p.account_ref = v.customer_id
                       AND p.side = 'credit' AND e.kind = 'payment' AND e.occurred_at >= v.occurred_at
                ), 0)::bigint AS paid_since
           FROM visits v JOIN customers c ON c.id = v.customer_id
          WHERE v.outcome = 'promise' AND v.promise_date >= $1 - 60
            AND ($2::uuid IS NULL OR c.assigned_agent_id = $2)
          ORDER BY v.promise_date, c.name",
    )
    .bind(today)
    .bind(agent)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(
        rows.into_iter()
            .map(|r| {
                let kept = match r.promise_amount {
                    Some(amount) => r.paid_since >= amount,
                    None => r.paid_since > 0,
                };
                let status = if kept {
                    PromiseStatus::Kept
                } else if r.promise_date < today {
                    PromiseStatus::Broken
                } else {
                    PromiseStatus::Upcoming
                };
                Promise {
                    visit_id: r.visit_id,
                    customer_id: r.customer_id,
                    customer_name: r.customer_name,
                    agent_id: r.agent_id,
                    promise_date: r.promise_date,
                    promise_amount: r.promise_amount,
                    paid_since: r.paid_since,
                    status,
                }
            })
            .collect(),
    ))
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct AgentCash {
    pub agent_id: Uuid,
    pub name: String,
    pub holding: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Dashboard {
    pub today: DayTotals,
    /// Everything customers owe (paisa).
    pub receivable: i64,
    pub customers_owing: i64,
    /// Installment dues that are past their date and unpaid (paisa).
    pub overdue: i64,
    pub plans_overdue: i64,
    pub cash_in_drawer: i64,
    pub agents: Vec<AgentCash>,
    pub broken_promises: i64,
}

/// `GET /v1/reports/dashboard` (owner, manager)
pub async fn dashboard(
    State(state): State<AppState>,
    auth: AuthUser,
) -> ApiResult<Json<Dashboard>> {
    auth.require(MANAGERS)?;
    let report = day(State(state.clone()), auth, Query(DayQuery { date: None }))
        .await?
        .0;
    let promises = promises(State(state.clone()), auth).await?.0;
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let (receivable, customers_owing): (i64, i64) = sqlx::query_as(
        "SELECT coalesce(sum(balance) FILTER (WHERE balance > 0), 0)::bigint,
                count(*) FILTER (WHERE balance > 0)
           FROM account_balances WHERE account_kind = 'customer_receivable'",
    )
    .fetch_one(&mut *tx)
    .await?;
    let (overdue, plans_overdue): (i64, i64) = sqlx::query_as(
        "WITH per_plan AS (
             SELECT pl.id,
                    greatest(0,
                        (SELECT coalesce(sum(d.amount), 0) FROM installment_dues d
                          WHERE d.plan_id = pl.id AND d.due_date < $1)
                      - (SELECT coalesce(sum(pp.amount), 0) FROM plan_payments pp WHERE pp.plan_id = pl.id)
                    ) AS overdue
               FROM installment_plans pl WHERE pl.closed_at IS NULL)
         SELECT coalesce(sum(overdue), 0)::bigint, count(*) FILTER (WHERE overdue > 0) FROM per_plan",
    )
    .bind(report.date)
    .fetch_one(&mut *tx)
    .await?;
    let agents: Vec<AgentCash> = sqlx::query_as(
        "SELECT u.id AS agent_id, u.name, coalesce(b.balance, 0)::bigint AS holding
           FROM users u
           LEFT JOIN account_balances b ON b.account_kind = 'agent_cash' AND b.account_ref = u.id
          WHERE u.role = 'agent' AND u.active ORDER BY u.name",
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    if overdue < 0 {
        return Err(ApiError::Internal(anyhow::anyhow!("negative overdue")));
    }
    Ok(Json(Dashboard {
        today: report.totals,
        receivable,
        customers_owing,
        overdue,
        plans_overdue,
        cash_in_drawer: report.cash_balance,
        agents,
        broken_promises: promises
            .iter()
            .filter(|p| p.status == PromiseStatus::Broken)
            .count() as i64,
    }))
}
