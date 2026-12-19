//! Database guarantees for money: tenant isolation, append-only ledger,
//! balanced entries, idempotency and the balance cache.

// Test helpers may panic on unexpected states; that is a test failure.
#![allow(clippy::unwrap_used)]

use retailos_core::Paisa;
use retailos_core::ledger::{Account, EntryKind, JournalEntry, Posting};
use retailos_core::posting::{self, Sale, Till};
use retailos_server::db::begin_tenant;
use retailos_server::ledger::{
    EntryMeta, InsertError, InsertOutcome, balance, balance_mismatches, insert_entry,
};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

struct Shop {
    tenant: Uuid,
    customer: Uuid,
    agent: Uuid,
}

/// Seed two shops as the privileged test user (bypasses RLS).
async fn seed(db: &PgPool) -> (Shop, Shop) {
    let mut shops = Vec::new();
    for name in ["Shop A", "Shop B"] {
        let shop = Shop {
            tenant: Uuid::now_v7(),
            customer: Uuid::now_v7(),
            agent: Uuid::now_v7(),
        };
        sqlx::query("INSERT INTO tenants (id, name) VALUES ($1, $2)")
            .bind(shop.tenant)
            .bind(name)
            .execute(db)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO users (id, tenant_id, name, role) VALUES ($1, $2, 'Agent', 'agent')",
        )
        .bind(shop.agent)
        .bind(shop.tenant)
        .execute(db)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO customers (id, tenant_id, name, phone, assigned_agent_id)
             VALUES ($1, $2, 'Customer', '03001234567', $3)",
        )
        .bind(shop.customer)
        .bind(shop.tenant)
        .bind(shop.agent)
        .execute(db)
        .await
        .unwrap();
        shops.push(shop);
    }
    let b = shops.pop().unwrap();
    let a = shops.pop().unwrap();
    (a, b)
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

fn credit_sale(customer: Uuid, gross: i64, paid: i64) -> JournalEntry {
    posting::sale(
        Uuid::now_v7(),
        &Sale {
            gross: Paisa::new(gross),
            discount: Paisa::ZERO,
            markup: Paisa::ZERO,
            tax: Paisa::ZERO,
            paid_now: Paisa::new(paid),
            paid_bank: Paisa::ZERO,
            customer: Some(customer),
        },
    )
    .unwrap()
}

// ------------------------------------------------------------ tenant isolation

#[sqlx::test(migrations = "./migrations")]
async fn tenant_sees_only_its_own_rows(db: PgPool) {
    let (a, b) = seed(&db).await;
    let mut tx = begin_tenant(&db, a.tenant).await.unwrap();
    let ids: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM customers")
        .fetch_all(&mut *tx)
        .await
        .unwrap();
    assert_eq!(ids, vec![a.customer]);
    let users: i64 = sqlx::query_scalar("SELECT count(*) FROM users WHERE id = $1")
        .bind(b.agent)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(users, 0);
    let tenants: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM tenants")
        .fetch_all(&mut *tx)
        .await
        .unwrap();
    assert_eq!(tenants, vec![a.tenant]);
}

#[sqlx::test(migrations = "./migrations")]
async fn no_tenant_context_sees_nothing(db: PgPool) {
    seed(&db).await;
    let mut tx = db.begin().await.unwrap();
    sqlx::query("SET LOCAL ROLE retailos_app")
        .execute(&mut *tx)
        .await
        .unwrap();
    // Table names come from this fixed list, never from input.
    for table in [
        "tenants",
        "users",
        "customers",
        "journal_entries",
        "account_balances",
    ] {
        let n: i64 =
            sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
                .fetch_one(&mut *tx)
                .await
                .unwrap();
        assert_eq!(n, 0, "{table} leaked rows without a tenant context");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn tenant_cannot_write_into_another_tenant(db: PgPool) {
    let (a, b) = seed(&db).await;

    // Insert a row claiming to belong to B while acting as A.
    let mut tx = begin_tenant(&db, a.tenant).await.unwrap();
    let err = sqlx::query("INSERT INTO customers (id, tenant_id, name) VALUES ($1, $2, 'Spy')")
        .bind(Uuid::now_v7())
        .bind(b.tenant)
        .execute(&mut *tx)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("row-level security"), "{err}");
    tx.rollback().await.unwrap();

    // Update / delete of B's rows silently match nothing.
    let mut tx = begin_tenant(&db, a.tenant).await.unwrap();
    let updated = sqlx::query("UPDATE customers SET name = 'Hacked' WHERE id = $1")
        .bind(b.customer)
        .execute(&mut *tx)
        .await
        .unwrap()
        .rows_affected();
    assert_eq!(updated, 0);
    tx.commit().await.unwrap();
    let name: String = sqlx::query_scalar("SELECT name FROM customers WHERE id = $1")
        .bind(b.customer)
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(name, "Customer");

    // Moving one of A's rows to B is rejected by WITH CHECK.
    let mut tx = begin_tenant(&db, a.tenant).await.unwrap();
    let err = sqlx::query("UPDATE customers SET tenant_id = $1 WHERE id = $2")
        .bind(b.tenant)
        .bind(a.customer)
        .execute(&mut *tx)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("row-level security"), "{err}");
}

#[sqlx::test(migrations = "./migrations")]
async fn tenant_cannot_post_to_another_tenants_ledger(db: PgPool) {
    let (a, b) = seed(&db).await;
    let mut tx = begin_tenant(&db, a.tenant).await.unwrap();
    let entry = credit_sale(b.customer, 1_000, 0);
    let err = insert_entry(&mut tx, &entry, &meta(b.tenant))
        .await
        .unwrap_err();
    assert!(err.to_string().contains("row-level security"), "{err}");
}

// ------------------------------------------------------------ ledger rules

#[sqlx::test(migrations = "./migrations")]
async fn balanced_entries_update_balance_cache(db: PgPool) {
    let (a, _) = seed(&db).await;
    let mut tx = begin_tenant(&db, a.tenant).await.unwrap();
    let sale = credit_sale(a.customer, 10_000, 4_000);
    let collect = posting::payment(
        Uuid::now_v7(),
        a.customer,
        Paisa::new(2_500),
        Till::Agent(a.agent),
    )
    .unwrap();
    for entry in [&sale, &collect] {
        let outcome = insert_entry(&mut tx, entry, &meta(a.tenant)).await.unwrap();
        assert_eq!(outcome, InsertOutcome::Inserted);
    }
    tx.commit().await.unwrap();

    let mut tx = begin_tenant(&db, a.tenant).await.unwrap();
    let receivable = balance(&mut tx, a.tenant, Account::CustomerReceivable(a.customer))
        .await
        .unwrap();
    assert_eq!(receivable, 3_500);
    assert_eq!(
        balance(&mut tx, a.tenant, Account::Cash).await.unwrap(),
        4_000
    );
    assert_eq!(
        balance(&mut tx, a.tenant, Account::AgentCash(a.agent))
            .await
            .unwrap(),
        2_500
    );
    assert_eq!(
        balance(&mut tx, a.tenant, Account::Sales).await.unwrap(),
        -10_000
    );
    tx.commit().await.unwrap();

    let mut conn = db.acquire().await.unwrap();
    assert_eq!(balance_mismatches(&mut conn).await.unwrap(), 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn unbalanced_entry_fails_at_commit(db: PgPool) {
    let (a, _) = seed(&db).await;
    let mut tx = begin_tenant(&db, a.tenant).await.unwrap();
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO journal_entries (id, tenant_id, kind, idempotency_key, occurred_at)
         VALUES ($1, $2, 'sale', $3, now())",
    )
    .bind(id)
    .bind(a.tenant)
    .bind(Uuid::now_v7())
    .execute(&mut *tx)
    .await
    .unwrap();
    for (side, amount) in [("debit", 1_000_i64), ("credit", 900)] {
        sqlx::query(
            "INSERT INTO postings (tenant_id, entry_id, account_kind, side, amount)
             VALUES ($1, $2, 'cash', $3, $4)",
        )
        .bind(a.tenant)
        .bind(id)
        .bind(side)
        .bind(amount)
        .execute(&mut *tx)
        .await
        .unwrap();
    }
    let err = tx.commit().await.unwrap_err();
    assert!(err.to_string().contains("unbalanced"), "{err}");
}

#[sqlx::test(migrations = "./migrations")]
async fn entry_without_postings_fails_at_commit(db: PgPool) {
    let (a, _) = seed(&db).await;
    let mut tx = begin_tenant(&db, a.tenant).await.unwrap();
    sqlx::query(
        "INSERT INTO journal_entries (id, tenant_id, kind, idempotency_key, occurred_at)
         VALUES ($1, $2, 'sale', $3, now())",
    )
    .bind(Uuid::now_v7())
    .bind(a.tenant)
    .bind(Uuid::now_v7())
    .execute(&mut *tx)
    .await
    .unwrap();
    assert!(tx.commit().await.is_err());
}

#[sqlx::test(migrations = "./migrations")]
async fn ledger_rejects_update_delete_and_truncate_for_everyone(db: PgPool) {
    let (a, _) = seed(&db).await;
    let mut tx = begin_tenant(&db, a.tenant).await.unwrap();
    let sale = credit_sale(a.customer, 1_000, 1_000);
    insert_entry(&mut tx, &sale, &meta(a.tenant)).await.unwrap();
    tx.commit().await.unwrap();

    // Even the privileged test user (owner/superuser) is blocked by triggers.
    for sql in [
        "UPDATE postings SET amount = 1",
        "DELETE FROM postings",
        "UPDATE journal_entries SET memo = 'edited'",
        "DELETE FROM journal_entries",
        "TRUNCATE postings CASCADE",
        "TRUNCATE journal_entries CASCADE",
    ] {
        let err = sqlx::query(sql).execute(&db).await.unwrap_err();
        assert!(err.to_string().contains("append-only"), "{sql}: {err}");
    }

    // The app role additionally has no UPDATE/DELETE privilege at all.
    let mut tx = begin_tenant(&db, a.tenant).await.unwrap();
    let err = sqlx::query("DELETE FROM postings")
        .execute(&mut *tx)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("permission denied"), "{err}");
}

#[sqlx::test(migrations = "./migrations")]
async fn app_role_cannot_write_balance_cache(db: PgPool) {
    let (a, _) = seed(&db).await;
    let mut tx = begin_tenant(&db, a.tenant).await.unwrap();
    let err = sqlx::query(
        "INSERT INTO account_balances (tenant_id, account_kind, account_ref, balance)
         VALUES ($1, 'cash', $2, 999999)",
    )
    .bind(a.tenant)
    .bind(Uuid::nil())
    .execute(&mut *tx)
    .await
    .unwrap_err();
    assert!(err.to_string().contains("permission denied"), "{err}");
}

#[sqlx::test(migrations = "./migrations")]
async fn postings_cannot_be_added_to_an_existing_entry(db: PgPool) {
    let (a, _) = seed(&db).await;
    let mut tx = begin_tenant(&db, a.tenant).await.unwrap();
    let sale = credit_sale(a.customer, 1_000, 1_000);
    insert_entry(&mut tx, &sale, &meta(a.tenant)).await.unwrap();
    tx.commit().await.unwrap();

    let mut tx = begin_tenant(&db, a.tenant).await.unwrap();
    let err = sqlx::query(
        "INSERT INTO postings (tenant_id, entry_id, account_kind, side, amount)
         VALUES ($1, $2, 'cash', 'debit', 5)",
    )
    .bind(a.tenant)
    .bind(sale.id())
    .execute(&mut *tx)
    .await
    .unwrap_err();
    assert!(
        err.to_string()
            .contains("only be added with their journal entry"),
        "{err}"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn savepoints_do_not_break_new_entry_check(db: PgPool) {
    let (a, _) = seed(&db).await;
    let mut tx = begin_tenant(&db, a.tenant).await.unwrap();
    let mut nested = sqlx::Acquire::begin(&mut *tx).await.unwrap();
    let sale = credit_sale(a.customer, 1_000, 1_000);
    insert_entry(&mut nested, &sale, &meta(a.tenant))
        .await
        .unwrap();
    nested.commit().await.unwrap();
    tx.commit().await.unwrap();
}

// ------------------------------------------------------------ idempotency + reversals

#[sqlx::test(migrations = "./migrations")]
async fn retried_write_is_recorded_once(db: PgPool) {
    let (a, _) = seed(&db).await;
    let entry = credit_sale(a.customer, 5_000, 0);
    let m = meta(a.tenant);
    for expected in [
        InsertOutcome::Inserted,
        InsertOutcome::AlreadyRecorded,
        InsertOutcome::AlreadyRecorded,
    ] {
        let mut tx = begin_tenant(&db, a.tenant).await.unwrap();
        assert_eq!(insert_entry(&mut tx, &entry, &m).await.unwrap(), expected);
        tx.commit().await.unwrap();
    }
    let mut tx = begin_tenant(&db, a.tenant).await.unwrap();
    let receivable = balance(&mut tx, a.tenant, Account::CustomerReceivable(a.customer))
        .await
        .unwrap();
    assert_eq!(receivable, 5_000);

    // Same key, different entry: refused, never silently merged.
    let other = credit_sale(a.customer, 7_000, 0);
    match insert_entry(&mut tx, &other, &m).await {
        Err(InsertError::KeyReused { existing }) => assert_eq!(existing, entry.id()),
        other => panic!("expected KeyReused, got {other:?}"),
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn reversal_restores_balances(db: PgPool) {
    let (a, _) = seed(&db).await;
    let sale = credit_sale(a.customer, 8_000, 0);
    let reversal = sale.reversal(Uuid::now_v7()).unwrap();
    let mut tx = begin_tenant(&db, a.tenant).await.unwrap();
    insert_entry(&mut tx, &sale, &meta(a.tenant)).await.unwrap();
    insert_entry(&mut tx, &reversal, &meta(a.tenant))
        .await
        .unwrap();
    tx.commit().await.unwrap();

    let mut tx = begin_tenant(&db, a.tenant).await.unwrap();
    for account in [Account::CustomerReceivable(a.customer), Account::Sales] {
        assert_eq!(balance(&mut tx, a.tenant, account).await.unwrap(), 0);
    }
    // An entry can be reversed only once.
    let again = sale.reversal(Uuid::now_v7()).unwrap();
    let err = insert_entry(&mut tx, &again, &meta(a.tenant))
        .await
        .unwrap_err();
    assert!(err.to_string().contains("duplicate key"), "{err}");
}

#[sqlx::test(migrations = "./migrations")]
async fn hand_built_entry_kinds_match_database(db: PgPool) {
    // Every EntryKind and Account variant must be accepted by the CHECKs.
    let (a, _) = seed(&db).await;
    let mut tx = begin_tenant(&db, a.tenant).await.unwrap();
    let accounts = [
        Account::Cash,
        Account::AgentCash(a.agent),
        Account::CustomerReceivable(a.customer),
        Account::SupplierPayable(Uuid::now_v7()),
        Account::Sales,
        Account::InstallmentMarkup,
        Account::DiscountAllowed,
        Account::SalesReturns,
        Account::Expense(Uuid::now_v7()),
        Account::CashShortage,
        Account::BadDebt,
        Account::TaxPayable,
    ];
    let kinds = [
        EntryKind::Sale,
        EntryKind::Payment,
        EntryKind::AgentHandover,
        EntryKind::SalesReturn,
        EntryKind::WriteOff,
        EntryKind::Expense,
        EntryKind::Purchase,
        EntryKind::SupplierPayment,
        EntryKind::OpeningBalance,
    ];
    for (i, kind) in kinds.into_iter().enumerate() {
        let entry = JournalEntry::new(
            Uuid::now_v7(),
            kind,
            vec![
                Posting::debit(accounts[i % accounts.len()], Paisa::new(100)),
                Posting::credit(accounts[(i + 3) % accounts.len()], Paisa::new(100)),
            ],
        )
        .unwrap();
        insert_entry(&mut tx, &entry, &meta(a.tenant))
            .await
            .unwrap();
    }
    for account in accounts {
        let entry = JournalEntry::new(
            Uuid::now_v7(),
            EntryKind::OpeningBalance,
            vec![
                Posting::debit(account, Paisa::new(1)),
                Posting::credit(Account::Cash, Paisa::new(1)),
            ],
        )
        .unwrap();
        insert_entry(&mut tx, &entry, &meta(a.tenant))
            .await
            .unwrap();
    }
    tx.commit().await.unwrap();
}
