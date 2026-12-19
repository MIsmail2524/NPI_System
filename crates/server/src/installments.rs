//! Installment (qist) sales: persist the sale, plan and dues together, record
//! payments against a plan, and report plan status.

use retailos_core::posting::{self, Sale, Till};
use retailos_core::schedule::{self, Due, Frequency, PlanTerms, ScheduleStatus};
use retailos_core::{CoreError, Paisa};
use sqlx::PgConnection;
use time::Date;
use uuid::Uuid;

use crate::ledger::{EntryMeta, InsertError, InsertOutcome, insert_entry};

#[derive(Debug, thiserror::Error)]
pub enum PlanError {
    #[error(transparent)]
    Rule(#[from] CoreError),
    #[error(transparent)]
    Insert(#[from] InsertError),
    #[error(transparent)]
    Db(#[from] sqlx::Error),
    #[error("installment plan not found")]
    NotFound,
    #[error("installment plan is closed")]
    Closed,
}

#[derive(Debug, Clone)]
pub struct NewPlan {
    pub plan_id: Uuid,
    pub sale_entry_id: Uuid,
    pub customer_id: Uuid,
    pub terms: PlanTerms,
    pub installments: u32,
    pub frequency: Frequency,
    pub first_due: Date,
}

pub fn frequency_name(frequency: Frequency) -> &'static str {
    match frequency {
        Frequency::Daily => "daily",
        Frequency::Weekly => "weekly",
        Frequency::Fortnightly => "fortnightly",
        Frequency::Monthly => "monthly",
    }
}

/// Record an installment sale: ledger entry (advance in cash, the rest on the
/// customer's account), the plan and its dues. Idempotent on `meta`.
pub async fn create_plan(
    conn: &mut PgConnection,
    plan: &NewPlan,
    meta: &EntryMeta,
) -> Result<InsertOutcome, PlanError> {
    let amounts = plan.terms.amounts()?;
    let dues = schedule::generate(
        amounts.financed,
        plan.installments,
        plan.frequency,
        plan.first_due,
    )?;
    let entry = posting::sale(
        plan.sale_entry_id,
        &Sale {
            gross: amounts.cash_price,
            discount: Paisa::ZERO,
            markup: amounts.markup,
            tax: Paisa::ZERO,
            paid_now: amounts.advance,
            paid_bank: Paisa::ZERO,
            customer: Some(plan.customer_id),
        },
    )?;
    if insert_entry(conn, &entry, meta).await? == InsertOutcome::AlreadyRecorded {
        return Ok(InsertOutcome::AlreadyRecorded);
    }

    sqlx::query(
        "INSERT INTO installment_plans
             (id, tenant_id, customer_id, sale_entry_id, cash_price, markup, advance, financed,
              frequency, installments, first_due)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(plan.plan_id)
    .bind(meta.tenant_id)
    .bind(plan.customer_id)
    .bind(plan.sale_entry_id)
    .bind(amounts.cash_price.get())
    .bind(amounts.markup.get())
    .bind(amounts.advance.get())
    .bind(amounts.financed.get())
    .bind(frequency_name(plan.frequency))
    .bind(i32::try_from(plan.installments).map_err(|_| CoreError::Overflow)?)
    .bind(plan.first_due)
    .execute(&mut *conn)
    .await?;

    for due in &dues {
        sqlx::query(
            "INSERT INTO installment_dues (tenant_id, plan_id, seq, due_date, amount)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(meta.tenant_id)
        .bind(plan.plan_id)
        .bind(i32::try_from(due.seq).map_err(|_| CoreError::Overflow)?)
        .bind(due.date)
        .bind(due.amount.get())
        .execute(&mut *conn)
        .await?;
    }
    Ok(InsertOutcome::Inserted)
}

/// Customer pays towards a plan. Idempotent on `meta`.
pub async fn record_payment(
    conn: &mut PgConnection,
    plan_id: Uuid,
    payment_id: Uuid,
    amount: Paisa,
    till: Till,
    meta: &EntryMeta,
) -> Result<InsertOutcome, PlanError> {
    let row: Option<(Uuid, Option<time::OffsetDateTime>)> =
        sqlx::query_as("SELECT customer_id, closed_at FROM installment_plans WHERE id = $1")
            .bind(plan_id)
            .fetch_optional(&mut *conn)
            .await?;
    let (customer_id, closed_at) = row.ok_or(PlanError::NotFound)?;
    if closed_at.is_some() {
        return Err(PlanError::Closed);
    }
    let entry = posting::payment(payment_id, customer_id, amount, till)?;
    if insert_entry(conn, &entry, meta).await? == InsertOutcome::AlreadyRecorded {
        return Ok(InsertOutcome::AlreadyRecorded);
    }
    sqlx::query(
        "INSERT INTO plan_payments (tenant_id, entry_id, plan_id, amount) VALUES ($1, $2, $3, $4)",
    )
    .bind(meta.tenant_id)
    .bind(payment_id)
    .bind(plan_id)
    .bind(amount.get())
    .execute(&mut *conn)
    .await?;
    Ok(InsertOutcome::Inserted)
}

/// Plan status as of `as_of`, computed by the shared core rules.
pub async fn plan_status(
    conn: &mut PgConnection,
    plan_id: Uuid,
    as_of: Date,
) -> Result<ScheduleStatus, PlanError> {
    let rows: Vec<(i32, Date, i64)> = sqlx::query_as(
        "SELECT seq, due_date, amount FROM installment_dues WHERE plan_id = $1 ORDER BY seq",
    )
    .bind(plan_id)
    .fetch_all(&mut *conn)
    .await?;
    if rows.is_empty() {
        return Err(PlanError::NotFound);
    }
    let dues = rows
        .into_iter()
        .map(|(seq, date, amount)| {
            Ok(Due {
                seq: u32::try_from(seq).map_err(|_| CoreError::Overflow)?,
                date,
                amount: Paisa::new(amount),
            })
        })
        .collect::<Result<Vec<_>, CoreError>>()?;
    let paid: Option<i64> =
        sqlx::query_scalar("SELECT sum(amount)::bigint FROM plan_payments WHERE plan_id = $1")
            .bind(plan_id)
            .fetch_one(&mut *conn)
            .await?;
    Ok(schedule::status(
        &dues,
        Paisa::new(paid.unwrap_or(0)),
        as_of,
    )?)
}
