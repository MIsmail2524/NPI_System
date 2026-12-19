//! Operator tasks run from the command line: onboarding a shop and importing
//! customers with opening balances from the previous system (Candela).
//!
//! Imports go through the same mutation logic as device sync
//! ([`crate::sync::apply_batch`]), so they get the same validation, change
//! log and idempotency. Keys are derived from the file contents, so running
//! the same file twice changes nothing.

use retailos_core::Paisa;
use retailos_core::sync::{
    CustomerData, ItemStatus, Mutation, OpeningBalanceData, PushItem, PushResult,
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::auth::{AuthUser, Role, hash_password};

/// Namespace for deterministic import ids (UUIDv5).
const IMPORT_NS: Uuid = Uuid::from_u128(0x6e70_6900_0000_7000_8000_0000_0000_0001);

#[derive(Debug, thiserror::Error)]
pub enum AdminError {
    #[error("{0}")]
    Invalid(String),
    #[error(transparent)]
    Db(#[from] sqlx::Error),
    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

/// The shop's tenant id and its first active owner. Users are only visible
/// inside the shop's context (row-level security applies to the database
/// owner role in production), so the shop is resolved first.
pub async fn shop_owner(db: &PgPool, shop_code: &str) -> Result<(Uuid, Uuid), AdminError> {
    let code = shop_code.trim().to_lowercase();
    let tenant: Option<Uuid> = sqlx::query_scalar("SELECT id FROM tenants WHERE code = $1")
        .bind(&code)
        .fetch_optional(db)
        .await?;
    let tenant = tenant.ok_or_else(|| AdminError::Invalid(format!("no shop with code {code}")))?;
    let mut tx = crate::db::begin_tenant(db, tenant).await?;
    let owner: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM users WHERE role = 'owner' AND active ORDER BY created_at LIMIT 1",
    )
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;
    let owner =
        owner.ok_or_else(|| AdminError::Invalid(format!("no active owner for shop {code}")))?;
    Ok((tenant, owner))
}

/// Create a shop with its owner account. Returns the tenant id.
pub async fn create_shop(
    db: &PgPool,
    code: &str,
    name: &str,
    owner_name: &str,
    owner_phone: &str,
    owner_password: &str,
) -> Result<Uuid, AdminError> {
    let code = code.trim().to_lowercase();
    let hash = hash_password(owner_password)?;
    let tenant = Uuid::now_v7();
    let mut tx = db.begin().await?;
    // Row-level security applies to the owner role in production: act
    // inside the new shop's context.
    sqlx::query("SELECT set_config('app.tenant_id', $1, true)")
        .bind(tenant.to_string())
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO tenants (id, name, code) VALUES ($1, $2, $3)")
        .bind(tenant)
        .bind(name.trim())
        .bind(&code)
        .execute(&mut *tx)
        .await
        .map_err(
            |e| match e.as_database_error().map(|d| d.is_unique_violation()) {
                Some(true) => AdminError::Invalid(format!("shop code {code} is taken")),
                _ => e.into(),
            },
        )?;
    sqlx::query(
        "INSERT INTO users (id, tenant_id, name, phone, role, password_hash)
         VALUES ($1, $2, $3, $4, 'owner', $5)",
    )
    .bind(Uuid::now_v7())
    .bind(tenant)
    .bind(owner_name.trim())
    .bind(owner_phone.trim())
    .bind(hash)
    .execute(&mut *tx)
    .await?;
    sqlx::query("INSERT INTO tenant_settings (tenant_id) VALUES ($1)")
        .bind(tenant)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(tenant)
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportRow {
    pub line: u64,
    pub name: String,
    pub phone: Option<String>,
    /// Paisa; positive = customer owes.
    pub opening_balance: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportError {
    pub line: u64,
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ImportReport {
    pub rows: usize,
    pub errors: Vec<ImportError>,
    /// Sum of positive opening balances (paisa).
    pub total_owed: i64,
    /// Sum of advances held (paisa, positive number).
    pub total_advances: i64,
    pub applied: usize,
    pub duplicates: usize,
    pub rejected: Vec<ImportError>,
    pub committed: bool,
}

fn parse_rupees(text: &str) -> Option<i64> {
    let t = text.trim().replace(',', "");
    if t.is_empty() {
        return Some(0);
    }
    let (neg, t) = match t.strip_prefix('-') {
        Some(rest) => (true, rest.to_owned()),
        None => (false, t),
    };
    let (whole, frac) = t.split_once('.').unwrap_or((t.as_str(), ""));
    if whole.is_empty()
        || !whole.chars().all(|c| c.is_ascii_digit())
        || frac.len() > 2
        || !frac.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let rupees: i64 = whole.parse().ok()?;
    let paisa: i64 = format!("{frac:0<2}").parse().ok()?;
    let total = rupees.checked_mul(100)?.checked_add(paisa)?;
    Some(if neg { -total } else { total })
}

/// Parse a customer CSV with header
/// `name,phone,cnic,area,address,opening_balance` (balance in rupees,
/// negative for an advance). Extra columns are ignored.
pub fn parse_customers(csv_text: &str) -> (Vec<(ImportRow, CustomerData)>, Vec<ImportError>) {
    let mut reader = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .flexible(true)
        .from_reader(csv_text.as_bytes());
    let headers = match reader.headers() {
        Ok(h) => h.iter().map(|h| h.to_lowercase()).collect::<Vec<_>>(),
        Err(e) => {
            return (
                Vec::new(),
                vec![ImportError {
                    line: 1,
                    message: format!("cannot read header: {e}"),
                }],
            );
        }
    };
    let col = |name: &str| headers.iter().position(|h| h == name);
    let (Some(name_col), Some(balance_col)) = (col("name"), col("opening_balance")) else {
        return (
            Vec::new(),
            vec![ImportError {
                line: 1,
                message: "header must include name and opening_balance".into(),
            }],
        );
    };
    let digest = Sha256::digest(csv_text.as_bytes());
    let mut rows = Vec::new();
    let mut errors = Vec::new();
    for (i, record) in reader.records().enumerate() {
        let line = i as u64 + 2;
        let record = match record {
            Ok(r) => r,
            Err(e) => {
                errors.push(ImportError {
                    line,
                    message: e.to_string(),
                });
                continue;
            }
        };
        let get = |c: Option<usize>| {
            c.and_then(|c| record.get(c))
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_owned)
        };
        let Some(name) = get(Some(name_col)) else {
            errors.push(ImportError {
                line,
                message: "name is empty".into(),
            });
            continue;
        };
        let Some(balance) = parse_rupees(record.get(balance_col).unwrap_or("")) else {
            errors.push(ImportError {
                line,
                message: "opening_balance must be a rupee amount like 1500 or -250.50".into(),
            });
            continue;
        };
        let mut seed = digest.to_vec();
        seed.extend_from_slice(&line.to_be_bytes());
        let customer = CustomerData {
            id: Uuid::new_v5(&IMPORT_NS, &seed),
            name: name.clone(),
            phone: get(col("phone")),
            cnic: get(col("cnic")),
            address: get(col("address")),
            area: get(col("area")),
            assigned_agent_id: None,
            ..CustomerData::default()
        };
        rows.push((
            ImportRow {
                line,
                name,
                phone: customer.phone.clone(),
                opening_balance: balance,
            },
            customer,
        ));
    }
    (rows, errors)
}

/// Import customers into a shop. Without `commit` nothing is written and
/// the report shows what would happen (totals must be checked against the
/// old system before committing). With `commit`, rows are applied as the
/// shop owner; any row error aborts before writing.
pub async fn import_customers(
    db: &PgPool,
    shop_code: &str,
    csv_text: &str,
    commit: bool,
) -> Result<ImportReport, AdminError> {
    let (rows, errors) = parse_customers(csv_text);
    let mut report = ImportReport {
        rows: rows.len(),
        errors,
        ..ImportReport::default()
    };
    for (row, _) in &rows {
        if row.opening_balance > 0 {
            report.total_owed += row.opening_balance;
        } else {
            report.total_advances -= row.opening_balance;
        }
    }
    if !commit || !report.errors.is_empty() {
        return Ok(report);
    }

    let (tenant_id, owner_id) = shop_owner(db, shop_code).await?;
    let auth = AuthUser {
        session_id: Uuid::nil(),
        tenant_id,
        user_id: owner_id,
        role: Role::Owner,
        device_id: Uuid::nil(),
    };
    let now = OffsetDateTime::now_utc();
    let mut items = Vec::new();
    for (row, customer) in rows {
        let key = |kind: &[u8]| {
            let mut seed = customer.id.as_bytes().to_vec();
            seed.extend_from_slice(kind);
            Uuid::new_v5(&IMPORT_NS, &seed)
        };
        items.push(PushItem {
            idempotency_key: key(b"customer"),
            occurred_at: now,
            mutation: Mutation::CustomerUpsert(customer.clone()),
        });
        if row.opening_balance != 0 {
            items.push(PushItem {
                idempotency_key: key(b"opening"),
                occurred_at: now,
                mutation: Mutation::OpeningBalance(OpeningBalanceData {
                    entry_id: key(b"opening-entry"),
                    customer_id: customer.id,
                    amount: Paisa::new(row.opening_balance).get(),
                }),
            });
        }
    }
    let mut tx = crate::db::begin_tenant(db, tenant_id).await?;
    let mut results: Vec<PushResult> = Vec::new();
    for chunk in items.chunks(retailos_core::sync::MAX_PUSH) {
        let (chunk_results, _) = crate::sync::apply_batch(&mut tx, &auth, chunk).await?;
        results.extend(chunk_results);
    }
    for (item, result) in items.iter().zip(&results) {
        match result.status {
            ItemStatus::Applied => report.applied += 1,
            ItemStatus::Duplicate => report.duplicates += 1,
            ItemStatus::Rejected => report.rejected.push(ImportError {
                line: 0,
                message: format!(
                    "{}: {}",
                    item.mutation.record_id(),
                    result.reason.clone().unwrap_or_default()
                ),
            }),
        }
    }
    if report.rejected.is_empty() {
        tx.commit().await?;
        report.committed = true;
    } else {
        tx.rollback().await?;
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rupee_amounts_exactly() {
        assert_eq!(parse_rupees("1,500"), Some(150_000));
        assert_eq!(parse_rupees("-250.5"), Some(-25_050));
        assert_eq!(parse_rupees("0.29"), Some(29));
        assert_eq!(parse_rupees(""), Some(0));
        assert_eq!(parse_rupees("1.234"), None);
        assert_eq!(parse_rupees("abc"), None);
        assert_eq!(parse_rupees("--5"), None);
    }

    #[test]
    fn parses_csv_with_quotes_and_reports_bad_lines() {
        let csv = "name,phone,area,opening_balance\n\
                   \"Raza, Ali\",03001234567,Saddar,1500\n\
                   ,0300,Gulberg,10\n\
                   Bilal,,Johar,x\n\
                   Ayesha,03111234567,,-200.50\n";
        let (rows, errors) = parse_customers(csv);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].0.name, "Raza, Ali");
        assert_eq!(rows[0].0.opening_balance, 150_000);
        assert_eq!(rows[1].0.opening_balance, -20_050);
        assert_eq!(
            errors.iter().map(|e| e.line).collect::<Vec<_>>(),
            vec![3, 4]
        );
        // Same file → same ids (re-import is a no-op).
        let (again, _) = parse_customers(csv);
        assert_eq!(rows[0].1.id, again[0].1.id);
    }

    #[test]
    fn missing_columns_are_reported() {
        let (rows, errors) = parse_customers("name,phone\nAli,0300\n");
        assert!(rows.is_empty());
        assert_eq!(errors[0].line, 1);
    }
}
