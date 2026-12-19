//! Installment sale end-to-end: plan creation, agent collections, status,
//! idempotent retries and tenant isolation.

// Test helpers may panic on unexpected states; that is a test failure.
#![allow(clippy::unwrap_used)]

use retailos_core::Paisa;
use retailos_core::ledger::Account;
use retailos_core::money::Bps;
use retailos_core::posting::Till;
use retailos_core::schedule::{Frequency, Markup, PlanTerms};
use retailos_server::db::begin_tenant;
use retailos_server::installments::{NewPlan, PlanError, create_plan, plan_status, record_payment};
use retailos_server::ledger::{EntryMeta, InsertOutcome, balance, balance_mismatches};
use sqlx::PgPool;
use time::{Date, Month, OffsetDateTime};
use uuid::Uuid;

struct Shop {
    tenant: Uuid,
    customer: Uuid,
    agent: Uuid,
}

async fn shop(db: &PgPool) -> Shop {
    let s = Shop {
        tenant: Uuid::now_v7(),
        customer: Uuid::now_v7(),
        agent: Uuid::now_v7(),
    };
    sqlx::query("INSERT INTO tenants (id, name) VALUES ($1, 'Shop')")
        .bind(s.tenant)
        .execute(db)
        .await
        .unwrap();
    sqlx::query("INSERT INTO users (id, tenant_id, name, role) VALUES ($1, $2, 'Agent', 'agent')")
        .bind(s.agent)
        .bind(s.tenant)
        .execute(db)
        .await
        .unwrap();
    sqlx::query("INSERT INTO customers (id, tenant_id, name) VALUES ($1, $2, 'Customer')")
        .bind(s.customer)
        .bind(s.tenant)
        .execute(db)
        .await
        .unwrap();
    s
}

fn meta(tenant: Uuid) -> EntryMeta {
    EntryMeta {
        tenant_id: tenant,
        idempotency_key: Uuid::now_v7(),
        occurred_at: OffsetDateTime::now_utc(),
        created_by: None,
        device_id: None,
        memo: None,
    }
}

fn date(y: i32, m: Month, d: u8) -> Date {
    Date::from_calendar_date(y, m, d).unwrap()
}

/// Rs 50,000 cash price, 20% markup, Rs 10,000 advance, 10 monthly dues of Rs 5,000.
fn plan_for(s: &Shop) -> NewPlan {
    NewPlan {
        plan_id: Uuid::now_v7(),
        sale_entry_id: Uuid::now_v7(),
        customer_id: s.customer,
        terms: PlanTerms {
            cash_price: Paisa::from_rupees(50_000).unwrap(),
            markup: Markup::Percent(Bps(2_000)),
            advance: Paisa::from_rupees(10_000).unwrap(),
        },
        installments: 10,
        frequency: Frequency::Monthly,
        first_due: date(2027, Month::January, 31),
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn installment_sale_and_collections(db: PgPool) {
    let s = shop(&db).await;
    let plan = plan_for(&s);
    let mut tx = begin_tenant(&db, s.tenant).await.unwrap();
    assert_eq!(
        create_plan(&mut tx, &plan, &meta(s.tenant)).await.unwrap(),
        InsertOutcome::Inserted
    );
    tx.commit().await.unwrap();

    // Agent collects Rs 7,500 then Rs 5,000.
    for rupees in [7_500, 5_000] {
        let mut tx = begin_tenant(&db, s.tenant).await.unwrap();
        record_payment(
            &mut tx,
            plan.plan_id,
            Uuid::now_v7(),
            Paisa::from_rupees(rupees).unwrap(),
            Till::Agent(s.agent),
            &meta(s.tenant),
        )
        .await
        .unwrap();
        tx.commit().await.unwrap();
    }

    let mut tx = begin_tenant(&db, s.tenant).await.unwrap();
    let rs = |r: i64| Paisa::from_rupees(r).unwrap();
    let status = plan_status(&mut tx, plan.plan_id, date(2027, Month::April, 15))
        .await
        .unwrap();
    assert_eq!(status.total, rs(50_000));
    assert_eq!(status.paid, rs(12_500));
    assert_eq!(status.outstanding, rs(37_500));
    // Jan 31, Feb 28 paid; Mar 31 half paid and overdue on Apr 15.
    assert_eq!(status.dues[1].due.date, date(2027, Month::February, 28));
    assert_eq!(status.dues[2].remaining, rs(2_500));
    assert_eq!(status.overdue, rs(2_500));
    assert_eq!(status.days_overdue, 15);

    // Ledger agrees with the plan.
    let receivable = balance(&mut tx, s.tenant, Account::CustomerReceivable(s.customer))
        .await
        .unwrap();
    assert_eq!(receivable, rs(37_500).get());
    assert_eq!(
        balance(&mut tx, s.tenant, Account::Cash).await.unwrap(),
        rs(10_000).get()
    );
    assert_eq!(
        balance(&mut tx, s.tenant, Account::AgentCash(s.agent))
            .await
            .unwrap(),
        rs(12_500).get()
    );
    assert_eq!(
        balance(&mut tx, s.tenant, Account::InstallmentMarkup)
            .await
            .unwrap(),
        -rs(10_000).get()
    );
    tx.commit().await.unwrap();
    let mut conn = db.acquire().await.unwrap();
    assert_eq!(balance_mismatches(&mut conn).await.unwrap(), 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn retried_plan_and_payment_are_recorded_once(db: PgPool) {
    let s = shop(&db).await;
    let plan = plan_for(&s);
    let plan_meta = meta(s.tenant);
    let pay_meta = meta(s.tenant);
    let payment_id = Uuid::now_v7();
    for expected in [InsertOutcome::Inserted, InsertOutcome::AlreadyRecorded] {
        let mut tx = begin_tenant(&db, s.tenant).await.unwrap();
        assert_eq!(
            create_plan(&mut tx, &plan, &plan_meta).await.unwrap(),
            expected
        );
        let outcome = record_payment(
            &mut tx,
            plan.plan_id,
            payment_id,
            Paisa::from_rupees(1_000).unwrap(),
            Till::Shop,
            &pay_meta,
        )
        .await
        .unwrap();
        assert_eq!(outcome, expected);
        tx.commit().await.unwrap();
    }
    let mut tx = begin_tenant(&db, s.tenant).await.unwrap();
    let status = plan_status(&mut tx, plan.plan_id, date(2027, Month::January, 1))
        .await
        .unwrap();
    assert_eq!(status.paid, Paisa::from_rupees(1_000).unwrap());
    let plans: i64 = sqlx::query_scalar("SELECT count(*) FROM installment_plans")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(plans, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn overpayment_is_reported_as_excess(db: PgPool) {
    let s = shop(&db).await;
    let mut plan = plan_for(&s);
    plan.installments = 2;
    let mut tx = begin_tenant(&db, s.tenant).await.unwrap();
    create_plan(&mut tx, &plan, &meta(s.tenant)).await.unwrap();
    record_payment(
        &mut tx,
        plan.plan_id,
        Uuid::now_v7(),
        Paisa::from_rupees(51_000).unwrap(),
        Till::Shop,
        &meta(s.tenant),
    )
    .await
    .unwrap();
    let status = plan_status(&mut tx, plan.plan_id, date(2027, Month::June, 1))
        .await
        .unwrap();
    assert_eq!(status.outstanding, Paisa::ZERO);
    assert_eq!(status.excess, Paisa::from_rupees(1_000).unwrap());
}

#[sqlx::test(migrations = "./migrations")]
async fn invalid_plans_are_rejected_before_writing(db: PgPool) {
    let s = shop(&db).await;
    let mut plan = plan_for(&s);
    plan.terms.advance = Paisa::from_rupees(60_000).unwrap(); // >= installment price
    let mut tx = begin_tenant(&db, s.tenant).await.unwrap();
    assert!(matches!(
        create_plan(&mut tx, &plan, &meta(s.tenant)).await,
        Err(PlanError::Rule(_))
    ));
    let entries: i64 = sqlx::query_scalar("SELECT count(*) FROM journal_entries")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(entries, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn dues_that_do_not_match_plan_fail_at_commit(db: PgPool) {
    let s = shop(&db).await;
    let plan = plan_for(&s);
    let mut tx = begin_tenant(&db, s.tenant).await.unwrap();
    create_plan(&mut tx, &plan, &meta(s.tenant)).await.unwrap();
    // Sneak in an extra due inside the same transaction.
    sqlx::query(
        "INSERT INTO installment_dues (tenant_id, plan_id, seq, due_date, amount)
         VALUES ($1, $2, 99, '2030-01-01', 100)",
    )
    .bind(s.tenant)
    .bind(plan.plan_id)
    .execute(&mut *tx)
    .await
    .unwrap();
    let err = tx.commit().await.unwrap_err();
    assert!(err.to_string().contains("do not match plan"), "{err}");
}

#[sqlx::test(migrations = "./migrations")]
async fn other_tenant_cannot_pay_or_read_plan(db: PgPool) {
    let a = shop(&db).await;
    let b = shop(&db).await;
    let plan = plan_for(&a);
    let mut tx = begin_tenant(&db, a.tenant).await.unwrap();
    create_plan(&mut tx, &plan, &meta(a.tenant)).await.unwrap();
    tx.commit().await.unwrap();

    let mut tx = begin_tenant(&db, b.tenant).await.unwrap();
    assert!(matches!(
        plan_status(&mut tx, plan.plan_id, date(2027, Month::June, 1)).await,
        Err(PlanError::NotFound)
    ));
    assert!(matches!(
        record_payment(
            &mut tx,
            plan.plan_id,
            Uuid::now_v7(),
            Paisa::from_rupees(1).unwrap(),
            Till::Shop,
            &meta(b.tenant),
        )
        .await,
        Err(PlanError::NotFound)
    ));
}
