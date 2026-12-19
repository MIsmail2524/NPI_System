//! Persisting journal entries built by `retailos_core` rules.

use retailos_core::ledger::{Account, EntryKind, JournalEntry, Side};
use sqlx::PgConnection;
use time::OffsetDateTime;
use uuid::Uuid;

/// Column values `(account_kind, account_ref)` for an account. Accounts not
/// tied to an entity use the nil UUID.
pub fn account_columns(account: Account) -> (&'static str, Uuid) {
    match account {
        Account::Cash => ("cash", Uuid::nil()),
        Account::AgentCash(id) => ("agent_cash", id),
        Account::CustomerReceivable(id) => ("customer_receivable", id),
        Account::SupplierPayable(id) => ("supplier_payable", id),
        Account::Sales => ("sales", Uuid::nil()),
        Account::InstallmentMarkup => ("installment_markup", Uuid::nil()),
        Account::DiscountAllowed => ("discount_allowed", Uuid::nil()),
        Account::SalesReturns => ("sales_returns", Uuid::nil()),
        Account::Expense(id) => ("expense", id),
        Account::CashShortage => ("cash_shortage", Uuid::nil()),
        Account::BadDebt => ("bad_debt", Uuid::nil()),
        Account::TaxPayable => ("tax_payable", Uuid::nil()),
        Account::OpeningEquity => ("opening_equity", Uuid::nil()),
        Account::Bank => ("bank", Uuid::nil()),
        Account::Purchases => ("purchases", Uuid::nil()),
    }
}

pub fn kind_name(kind: EntryKind) -> &'static str {
    match kind {
        EntryKind::Sale => "sale",
        EntryKind::Payment => "payment",
        EntryKind::AgentHandover => "agent_handover",
        EntryKind::SalesReturn => "sales_return",
        EntryKind::WriteOff => "write_off",
        EntryKind::Expense => "expense",
        EntryKind::Purchase => "purchase",
        EntryKind::SupplierPayment => "supplier_payment",
        EntryKind::OpeningBalance => "opening_balance",
        EntryKind::Reversal => "reversal",
    }
}

fn side_name(side: Side) -> &'static str {
    match side {
        Side::Debit => "debit",
        Side::Credit => "credit",
    }
}

#[derive(Debug, Clone)]
pub struct EntryMeta {
    pub tenant_id: Uuid,
    pub idempotency_key: Uuid,
    pub occurred_at: OffsetDateTime,
    pub created_by: Option<Uuid>,
    pub device_id: Option<Uuid>,
    pub memo: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InsertOutcome {
    Inserted,
    /// Same idempotency key and same entry id: a retry. Nothing was written.
    AlreadyRecorded,
}

#[derive(Debug, thiserror::Error)]
pub enum InsertError {
    #[error("idempotency key was already used for a different entry ({existing})")]
    KeyReused { existing: Uuid },
    #[error(transparent)]
    Db(#[from] sqlx::Error),
}

/// Insert an entry and its postings on `conn` (which must be inside a tenant
/// transaction, see [`crate::db::begin_tenant`]). Retries with the same
/// idempotency key are no-ops.
pub async fn insert_entry(
    conn: &mut PgConnection,
    entry: &JournalEntry,
    meta: &EntryMeta,
) -> Result<InsertOutcome, InsertError> {
    let inserted = sqlx::query(
        "INSERT INTO journal_entries
             (id, tenant_id, kind, reverses_id, idempotency_key, occurred_at, created_by, device_id, memo)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
         ON CONFLICT (tenant_id, idempotency_key) DO NOTHING",
    )
    .bind(entry.id())
    .bind(meta.tenant_id)
    .bind(kind_name(entry.kind()))
    .bind(entry.reverses())
    .bind(meta.idempotency_key)
    .bind(meta.occurred_at)
    .bind(meta.created_by)
    .bind(meta.device_id)
    .bind(meta.memo.as_deref())
    .execute(&mut *conn)
    .await?
    .rows_affected();

    if inserted == 0 {
        let existing: Uuid = sqlx::query_scalar(
            "SELECT id FROM journal_entries WHERE tenant_id = $1 AND idempotency_key = $2",
        )
        .bind(meta.tenant_id)
        .bind(meta.idempotency_key)
        .fetch_one(&mut *conn)
        .await?;
        return if existing == entry.id() {
            Ok(InsertOutcome::AlreadyRecorded)
        } else {
            Err(InsertError::KeyReused { existing })
        };
    }

    for posting in entry.postings() {
        let (kind, reference) = account_columns(posting.account);
        sqlx::query(
            "INSERT INTO postings (tenant_id, entry_id, account_kind, account_ref, side, amount)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(meta.tenant_id)
        .bind(entry.id())
        .bind(kind)
        .bind(reference)
        .bind(side_name(posting.side))
        .bind(posting.amount.get())
        .execute(&mut *conn)
        .await?;
    }
    Ok(InsertOutcome::Inserted)
}

/// Cached balance of one account (debit +, credit −), in paisa.
pub async fn balance(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    account: Account,
) -> sqlx::Result<i64> {
    let (kind, reference) = account_columns(account);
    let balance: Option<i64> = sqlx::query_scalar(
        "SELECT balance FROM account_balances
          WHERE tenant_id = $1 AND account_kind = $2 AND account_ref = $3",
    )
    .bind(tenant_id)
    .bind(kind)
    .bind(reference)
    .fetch_optional(&mut *conn)
    .await?;
    Ok(balance.unwrap_or(0))
}

/// Accounts whose cached balance differs from the sum of their postings.
/// Must always be empty; run nightly and in tests.
pub async fn balance_mismatches(conn: &mut PgConnection) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "SELECT count(*) FROM (
             SELECT tenant_id, account_kind, account_ref,
                    sum(CASE side WHEN 'debit' THEN amount ELSE -amount END) AS derived
               FROM postings GROUP BY 1, 2, 3
         ) d
         FULL JOIN account_balances b USING (tenant_id, account_kind, account_ref)
         WHERE coalesce(d.derived, 0) <> coalesce(b.balance, 0)",
    )
    .fetch_one(&mut *conn)
    .await
}
