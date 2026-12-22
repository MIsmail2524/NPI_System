//! Recovery: who should pay today (credit schedules, installment dues,
//! promises) and the WhatsApp payment reminders built from that list.

use retailos_core::Paisa;
use retailos_core::recovery::due_status;
use retailos_core::schedule::Frequency;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use time::Date;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DueReason {
    /// Credit customer on a daily/weekly/15-day/monthly collection schedule.
    Schedule,
    /// Installment plan with unpaid dues up to today.
    Installment,
    /// The customer promised to pay today.
    Promise,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DueItem {
    pub customer_id: Uuid,
    pub name: String,
    pub phone: Option<String>,
    pub area: Option<String>,
    pub agent_id: Option<Uuid>,
    /// What the customer owes in total (paisa).
    pub balance: i64,
    pub reason: DueReason,
    /// What to collect now (paisa).
    pub amount_due: i64,
    pub due_date: Date,
    pub days_late: i64,
}

pub fn parse_frequency(value: &str) -> Option<Frequency> {
    match value {
        "daily" => Some(Frequency::Daily),
        "weekly" => Some(Frequency::Weekly),
        "fortnightly" => Some(Frequency::Fortnightly),
        "monthly" => Some(Frequency::Monthly),
        _ => None,
    }
}

#[derive(sqlx::FromRow)]
struct ScheduleRow {
    id: Uuid,
    name: String,
    phone: Option<String>,
    area: Option<String>,
    assigned_agent_id: Option<Uuid>,
    balance: i64,
    recovery_frequency: String,
    recovery_amount: Option<i64>,
    anchor: Date,
    last_paid: Option<Date>,
}

#[derive(sqlx::FromRow)]
struct InstallmentRow {
    id: Uuid,
    name: String,
    phone: Option<String>,
    area: Option<String>,
    assigned_agent_id: Option<Uuid>,
    balance: i64,
    due: i64,
    oldest_unpaid: Date,
}

#[derive(sqlx::FromRow)]
struct PromiseRow {
    id: Uuid,
    name: String,
    phone: Option<String>,
    area: Option<String>,
    assigned_agent_id: Option<Uuid>,
    balance: i64,
    promise_amount: Option<i64>,
    promise_date: Date,
}

/// Everything due on `today` (shop-local date). `agent` limits the list to
/// that agent's assigned customers. Runs inside a tenant transaction.
pub async fn due_list(
    conn: &mut PgConnection,
    today: Date,
    agent: Option<Uuid>,
) -> sqlx::Result<Vec<DueItem>> {
    let mut out = Vec::new();

    let schedules: Vec<ScheduleRow> = sqlx::query_as(
        "WITH last_pay AS (
             SELECT p.account_ref AS customer_id,
                    max((e.occurred_at AT TIME ZONE t.timezone)::date) AS last_paid
               FROM postings p
               JOIN journal_entries e ON e.id = p.entry_id
               JOIN tenants t ON t.id = e.tenant_id
              WHERE p.account_kind = 'customer_receivable' AND p.side = 'credit' AND e.kind = 'payment'
              GROUP BY 1)
         SELECT c.id, c.name, c.phone, c.area, c.assigned_agent_id,
                coalesce(b.balance, 0)::bigint AS balance,
                c.recovery_frequency, c.recovery_amount,
                coalesce(c.recovery_anchor, (c.created_at AT TIME ZONE t.timezone)::date) AS anchor,
                lp.last_paid
           FROM customers c
           JOIN tenants t ON t.id = c.tenant_id
           LEFT JOIN account_balances b
                  ON b.account_kind = 'customer_receivable' AND b.account_ref = c.id
           LEFT JOIN last_pay lp ON lp.customer_id = c.id
          WHERE c.recovery_frequency IS NOT NULL
            AND coalesce(b.balance, 0) > 0
            AND ($1::uuid IS NULL OR c.assigned_agent_id = $1)",
    )
    .bind(agent)
    .fetch_all(&mut *conn)
    .await?;
    for r in schedules {
        let Some(frequency) = parse_frequency(&r.recovery_frequency) else {
            continue;
        };
        let Some(status) = due_status(frequency, r.anchor, r.last_paid, today) else {
            continue;
        };
        let amount_due = r.recovery_amount.map_or(r.balance, |a| a.min(r.balance));
        out.push(DueItem {
            customer_id: r.id,
            name: r.name,
            phone: r.phone,
            area: r.area,
            agent_id: r.assigned_agent_id,
            balance: r.balance,
            reason: DueReason::Schedule,
            amount_due,
            due_date: status.due_date,
            days_late: status.days_late,
        });
    }

    // Per open plan: dues up to today minus what was paid into the plan; the
    // oldest unpaid due is the first whose running total exceeds the payments.
    let installments: Vec<InstallmentRow> = sqlx::query_as(
        "WITH per_plan AS (
             SELECT pl.id AS plan_id, pl.customer_id,
                    (SELECT coalesce(sum(pp.amount), 0) FROM plan_payments pp
                      WHERE pp.plan_id = pl.id) AS paid
               FROM installment_plans pl WHERE pl.closed_at IS NULL),
         running AS (
             SELECT pp.plan_id, pp.customer_id, pp.paid, d.due_date, d.amount,
                    sum(d.amount) OVER (PARTITION BY d.plan_id ORDER BY d.seq) AS upto
               FROM per_plan pp JOIN installment_dues d ON d.plan_id = pp.plan_id),
         owing AS (
             SELECT customer_id,
                    sum(greatest(0, least(amount, upto - paid)))::bigint AS due,
                    min(due_date) AS oldest_unpaid
               FROM running
              WHERE due_date <= $1 AND upto > paid
              GROUP BY customer_id)
         SELECT c.id, c.name, c.phone, c.area, c.assigned_agent_id,
                coalesce(b.balance, 0)::bigint AS balance, o.due, o.oldest_unpaid
           FROM owing o
           JOIN customers c ON c.id = o.customer_id
           LEFT JOIN account_balances b
                  ON b.account_kind = 'customer_receivable' AND b.account_ref = c.id
          WHERE o.due > 0 AND ($2::uuid IS NULL OR c.assigned_agent_id = $2)",
    )
    .bind(today)
    .bind(agent)
    .fetch_all(&mut *conn)
    .await?;
    for r in installments {
        out.push(DueItem {
            customer_id: r.id,
            name: r.name,
            phone: r.phone,
            area: r.area,
            agent_id: r.assigned_agent_id,
            balance: r.balance,
            reason: DueReason::Installment,
            amount_due: r.due,
            due_date: r.oldest_unpaid,
            days_late: (today - r.oldest_unpaid).whole_days(),
        });
    }

    let promises: Vec<PromiseRow> = sqlx::query_as(
        "SELECT DISTINCT ON (c.id) c.id, c.name, c.phone, c.area, c.assigned_agent_id,
                coalesce(b.balance, 0)::bigint AS balance, v.promise_amount, v.promise_date
           FROM visits v
           JOIN customers c ON c.id = v.customer_id
           LEFT JOIN account_balances b
                  ON b.account_kind = 'customer_receivable' AND b.account_ref = c.id
          WHERE v.outcome = 'promise' AND v.promise_date = $1
            AND coalesce(b.balance, 0) > 0
            AND ($2::uuid IS NULL OR c.assigned_agent_id = $2)
          ORDER BY c.id, v.occurred_at DESC",
    )
    .bind(today)
    .bind(agent)
    .fetch_all(&mut *conn)
    .await?;
    for r in promises {
        out.push(DueItem {
            customer_id: r.id,
            name: r.name,
            phone: r.phone,
            area: r.area,
            agent_id: r.assigned_agent_id,
            balance: r.balance,
            reason: DueReason::Promise,
            amount_due: r.promise_amount.map_or(r.balance, |a| a.min(r.balance)),
            due_date: r.promise_date,
            days_late: 0,
        });
    }

    out.sort_by(|a, b| {
        b.days_late
            .cmp(&a.days_late)
            .then_with(|| a.area.cmp(&b.area))
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(out)
}

/// Reminders go out on the due day and every third day while it stays unpaid.
fn remind_on(days_late: i64) -> bool {
    days_late >= 0 && days_late % 3 == 0
}

/// Queue one `payment_reminder` per customer due today (schedule and
/// installment dues; promises are the agent's job). Safe to run many times a
/// day: the message id is derived from customer and date.
pub async fn queue_payment_reminders(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    today: Date,
) -> sqlx::Result<usize> {
    let items = due_list(conn, today, None).await?;
    let mut per_customer: std::collections::BTreeMap<Uuid, (DueItem, i64)> =
        std::collections::BTreeMap::new();
    for item in items {
        if item.reason == DueReason::Promise || !remind_on(item.days_late) {
            continue;
        }
        per_customer
            .entry(item.customer_id)
            .and_modify(|(first, total)| {
                *total = total.saturating_add(item.amount_due);
                first.due_date = first.due_date.min(item.due_date);
            })
            .or_insert_with(|| {
                let amount = item.amount_due;
                (item, amount)
            });
    }
    let mut queued = 0;
    for (customer_id, (item, total)) in per_customer {
        let Some(phone) = item.phone.as_deref() else {
            continue;
        };
        let amount = total.min(item.balance);
        let source = Uuid::new_v5(&customer_id, format!("reminder:{today}").as_bytes());
        if crate::notify::enqueue(
            conn,
            tenant_id,
            source,
            "payment_reminder",
            phone,
            "payment_reminder",
            &[
                item.name.clone(),
                Paisa::new(amount).to_string(),
                item.due_date.to_string(),
                Paisa::new(item.balance).to_string(),
            ],
        )
        .await?
        {
            queued += 1;
        }
    }
    Ok(queued)
}

/// Worker job: every shop that turned reminders on and whose local time is
/// past its reminder hour gets today's reminders queued. Connects as the
/// database owner; each shop's work runs in its own tenant transaction.
pub async fn run_reminders(db: &PgPool) -> sqlx::Result<usize> {
    let shops: Vec<(Uuid, Date)> = sqlx::query_as(
        "SELECT t.id, (now() AT TIME ZONE t.timezone)::date
           FROM tenants t JOIN tenant_settings s ON s.tenant_id = t.id
          WHERE s.payment_reminders AND t.suspended_at IS NULL
            AND extract(hour FROM now() AT TIME ZONE t.timezone) >= s.reminder_hour",
    )
    .fetch_all(db)
    .await?;
    let mut total = 0;
    for (tenant_id, today) in shops {
        let mut tx = crate::db::begin_tenant(db, tenant_id).await?;
        total += queue_payment_reminders(&mut tx, tenant_id, today).await?;
        tx.commit().await?;
    }
    Ok(total)
}

/// Remind the shop about orders still open after the shop's
/// `order_reminder_hours` (once per order). Returns messages queued.
pub async fn run_order_reminders(db: &PgPool) -> sqlx::Result<usize> {
    let shops: Vec<(Uuid, i32)> = sqlx::query_as(
        "SELECT t.id, s.order_reminder_hours
           FROM tenants t JOIN tenant_settings s ON s.tenant_id = t.id
          WHERE s.order_reminder_hours > 0 AND t.suspended_at IS NULL",
    )
    .fetch_all(db)
    .await?;
    let mut total = 0;
    for (tenant_id, hours) in shops {
        let mut tx = crate::db::begin_tenant(db, tenant_id).await?;
        let waiting: Vec<(Uuid, i64, String, i64)> = sqlx::query_as(
            "UPDATE orders o SET reminded_at = now()
               FROM customers c
              WHERE c.id = o.customer_id AND o.status = 'open' AND o.reminded_at IS NULL
                AND o.created_at < now() - make_interval(hours => $1)
             RETURNING o.id, o.number, c.name,
                       (extract(epoch FROM now() - o.created_at) / 3600)::bigint",
        )
        .bind(hours)
        .fetch_all(&mut *tx)
        .await?;
        for (id, number, name, waited) in waiting {
            total += crate::notify::enqueue_for_event(
                &mut tx,
                tenant_id,
                id,
                "order_pending",
                "order_pending",
                &[number.to_string(), name, waited.to_string()],
            )
            .await?;
        }
        tx.commit().await?;
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reminder_cadence() {
        assert!(remind_on(0));
        assert!(!remind_on(1));
        assert!(!remind_on(2));
        assert!(remind_on(3));
        assert!(remind_on(6));
        assert!(!remind_on(-1));
    }

    #[test]
    fn frequencies_parse() {
        assert_eq!(parse_frequency("fortnightly"), Some(Frequency::Fortnightly));
        assert_eq!(parse_frequency("yearly"), None);
    }
}
