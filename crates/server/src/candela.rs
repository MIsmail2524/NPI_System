//! Import from Candela's CSV export (`D:\CandelaExport\csv\`, UTF-8 with
//! headers). Only tables whose columns are verified are read directly
//! (docs/research/03-real-data-candela.md):
//!
//! | File | Becomes |
//! |---|---|
//! | `tblMemberInfo.csv` | customers (number, phones, CNIC, address, credit limit, credit flag) |
//! | `tblDefSuppliers.csv` | suppliers |
//! | `tblDefProducts.csv` | products (code, name, average cost, pack size) |
//! | `prices.csv` (`code,retail_price[,wholesale_price]`) | product prices, from Candela's price list |
//! | `customer_balances.csv` (`member_no,balance`) | customer opening balances, from Candela's receivables report |
//! | `supplier_balances.csv` (`supplier_id,balance`) | supplier opening balances, from Candela's payables report |
//! | `stock.csv` (`code,quantity`) | opening stock, from Candela's stock report |
//!
//! Every record's id comes from its Candela id (UUIDv5), so importing the
//! same or a corrected export again updates instead of duplicating.
//! Opening balances and opening stock are posted once: correct them later
//! with an adjustment in the app, never by re-importing a different figure.
//! All
//! writes go through the same mutation logic as devices, inside one
//! transaction: any rejected row rolls back the whole import.

use std::collections::HashMap;
use std::path::Path;

use npi_core::sync::{
    CustomerData, ItemStatus, Mutation, OpeningBalanceData, PackUnitData, ProductData, PushItem,
    StockAdjustmentData, SupplierData, SupplierOpeningData, clean_phone,
};
use serde::Serialize;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::admin::AdminError;
use crate::auth::{AuthUser, Role};

const NS: Uuid = Uuid::from_u128(0x6e70_6900_0000_7000_8000_0000_0000_00ca);

fn key(table: &str, legacy: &str, purpose: &str) -> Uuid {
    Uuid::new_v5(
        &NS,
        format!("candela:{table}:{legacy}:{purpose}").as_bytes(),
    )
}

#[derive(Debug, Default, Clone, Serialize)]
pub struct FileReport {
    pub file: String,
    pub rows: usize,
    pub imported: usize,
    pub skipped: Vec<String>,
}

#[derive(Debug, Default, Clone, Serialize)]
pub struct CandelaReport {
    pub files: Vec<FileReport>,
    /// Values that had to be rounded or were missing (owner should review).
    pub warnings: Vec<String>,
    pub customers_owed: i64,
    pub customer_advances: i64,
    pub suppliers_owed: i64,
    /// First rows of each entity as they will be imported.
    pub samples: Vec<String>,
    pub applied: usize,
    pub unchanged: usize,
    pub rejected: Vec<String>,
    pub committed: bool,
}

/// Rupee text with up to 4 decimals (SQL Server `money`) to paisa, rounding
/// half away from zero. Returns (paisa, exact).
pub fn parse_money(text: &str) -> Option<(i64, bool)> {
    let t = text.trim().replace(',', "");
    if t.is_empty() {
        return Some((0, true));
    }
    let (negative, t) = match t.strip_prefix('-') {
        Some(rest) => (true, rest.to_owned()),
        None => (false, t),
    };
    let (whole, frac) = t.split_once('.').unwrap_or((t.as_str(), ""));
    if whole.is_empty()
        || !whole.chars().all(|c| c.is_ascii_digit())
        || !frac.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let frac4: String = format!("{frac:0<4}").chars().take(4).collect();
    let exact_beyond_four = frac.chars().skip(4).all(|c| c == '0');
    let ten_thousandths = whole
        .parse::<i64>()
        .ok()?
        .checked_mul(10_000)?
        .checked_add(frac4.parse::<i64>().ok()?)?;
    let paisa = (ten_thousandths + 50) / 100;
    let exact = ten_thousandths % 100 == 0 && exact_beyond_four;
    Some((if negative { -paisa } else { paisa }, exact))
}

fn parse_bool(text: &str) -> Option<bool> {
    match text.trim().to_lowercase().as_str() {
        "1" | "true" | "t" | "y" | "yes" => Some(true),
        "0" | "false" | "f" | "n" | "no" => Some(false),
        _ => None,
    }
}

/// CNIC as `XXXXX-XXXXXXX-X` when it has 13 digits; otherwise `None`.
fn clean_cnic(text: &str) -> Option<String> {
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    (digits.len() == 13).then(|| format!("{}-{}-{}", &digits[..5], &digits[5..12], &digits[12..]))
}

/// At most `max` characters.
fn clip(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// A CSV file read into header-indexed rows. Empty cells are `None`.
struct Table {
    headers: HashMap<String, usize>,
    rows: Vec<(u64, csv::StringRecord)>,
}

impl Table {
    fn read(path: &Path) -> Result<Option<Table>, AdminError> {
        if !path.exists() {
            return Ok(None);
        }
        let mut reader = csv::ReaderBuilder::new()
            .flexible(true)
            .trim(csv::Trim::All)
            .from_path(path)
            .map_err(|e| AdminError::Invalid(format!("{}: {e}", path.display())))?;
        let headers = reader
            .headers()
            .map_err(|e| AdminError::Invalid(format!("{}: {e}", path.display())))?
            .iter()
            .enumerate()
            // Strip a UTF-8 byte-order mark from the first header.
            .map(|(i, h)| (h.trim_start_matches('\u{feff}').to_lowercase(), i))
            .collect();
        let mut rows = Vec::new();
        for (i, record) in reader.records().enumerate() {
            let record = record.map_err(|e| {
                AdminError::Invalid(format!("{} line {}: {e}", path.display(), i + 2))
            })?;
            rows.push((i as u64 + 2, record));
        }
        Ok(Some(Table { headers, rows }))
    }

    fn get<'a>(&self, row: &'a csv::StringRecord, column: &str) -> Option<&'a str> {
        self.headers
            .get(&column.to_lowercase())
            .and_then(|i| row.get(*i))
            .map(str::trim)
            .filter(|v| !v.is_empty() && !v.eq_ignore_ascii_case("null"))
    }

    fn require(&self, columns: &[&str]) -> Result<(), String> {
        let missing: Vec<&str> = columns
            .iter()
            .copied()
            .filter(|c| !self.headers.contains_key(&c.to_lowercase()))
            .collect();
        if missing.is_empty() {
            Ok(())
        } else {
            Err(format!("missing columns: {}", missing.join(", ")))
        }
    }
}

struct Plan {
    items: Vec<PushItem>,
    /// After the mutations: (customer id, credit limit paisa).
    credit_limits: Vec<(Uuid, i64)>,
    /// (table, record id, legacy id).
    legacy: Vec<(&'static str, Uuid, String)>,
}

/// Key for an upsert: changes when the record's content changes, so a
/// corrected export updates the record while an identical one is a no-op.
fn upsert_key(table: &str, legacy: &str, mutation: &Mutation) -> Uuid {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(serde_json::to_vec(mutation).unwrap_or_default());
    let hex: String = digest.iter().take(16).map(|b| format!("{b:02x}")).collect();
    key(table, legacy, &format!("upsert:{hex}"))
}

fn item(idempotency: Uuid, mutation: Mutation) -> PushItem {
    PushItem {
        idempotency_key: idempotency,
        occurred_at: OffsetDateTime::now_utc(),
        mutation,
    }
}

/// Read every known file in `dir` and build the import, without writing.
fn plan(dir: &Path, report: &mut CandelaReport) -> Result<Plan, AdminError> {
    let mut plan = Plan {
        items: Vec::new(),
        credit_limits: Vec::new(),
        legacy: Vec::new(),
    };
    let mut member_no_to_id: HashMap<String, Uuid> = HashMap::new();
    let mut code_to_product: HashMap<String, Uuid> = HashMap::new();
    let mut barcodes_seen: std::collections::HashSet<String> = std::collections::HashSet::new();

    if let Some(t) = Table::read(&dir.join("tblMemberInfo.csv"))? {
        let mut f = FileReport {
            file: "tblMemberInfo.csv".into(),
            rows: t.rows.len(),
            ..FileReport::default()
        };
        if let Err(e) = t.require(&["member_id", "member_name"]) {
            f.skipped.push(e);
        } else {
            for (line, row) in &t.rows {
                let (Some(legacy), Some(name)) =
                    (t.get(row, "member_id"), t.get(row, "member_name"))
                else {
                    f.skipped.push(format!("line {line}: no member_id or name"));
                    continue;
                };
                let id = key("tblMemberInfo", legacy, "customer");
                let phones: Vec<String> = ["phone_Mobile", "phone_Res", "phone_Off"]
                    .iter()
                    .filter_map(|c| t.get(row, c).and_then(clean_phone))
                    .collect();
                let address = {
                    let parts: Vec<&str> = ["house_address", "block_address", "street_address"]
                        .iter()
                        .filter_map(|c| t.get(row, c))
                        .collect();
                    if parts.is_empty() {
                        t.get(row, "Cust_Address").map(str::to_owned)
                    } else {
                        Some(parts.join(", "))
                    }
                };
                let mut code = t.get(row, "member_no").map(str::to_owned);
                if let Some(no) = &code {
                    if member_no_to_id.contains_key(no) {
                        report.warnings.push(format!("tblMemberInfo line {line}: customer number {no} used twice; second one left without a number"));
                        code = None;
                    } else {
                        member_no_to_id.insert(no.clone(), id);
                    }
                }
                let cnic = t.get(row, "nic_no").and_then(|raw| {
                    let cleaned = clean_cnic(raw);
                    if cleaned.is_none() {
                        report.warnings.push(format!(
                            "tblMemberInfo line {line}: CNIC {raw} is not 13 digits; left empty"
                        ));
                    }
                    cleaned
                });
                if name.chars().count() > 200 {
                    report.warnings.push(format!(
                        "tblMemberInfo line {line}: name shortened to 200 characters"
                    ));
                }
                member_no_to_id.insert(format!("id:{legacy}"), id);
                if let Some(text) = t.get(row, "credit_limit") {
                    match parse_money(text) {
                        Some((paisa, exact)) if paisa > 0 => {
                            if !exact {
                                report.warnings.push(format!(
                                    "tblMemberInfo line {line}: credit limit {text} rounded"
                                ));
                            }
                            plan.credit_limits.push((id, paisa));
                        }
                        Some(_) => {}
                        None => report.warnings.push(format!(
                            "tblMemberInfo line {line}: unreadable credit limit {text}"
                        )),
                    }
                }
                let customer = CustomerData {
                    id,
                    name: clip(name, 200),
                    phone: phones.first().cloned(),
                    cnic,
                    address,
                    area: None,
                    assigned_agent_id: None,
                    code,
                    phone2: phones.get(1).cloned(),
                    city: None,
                    allow_credit: t.get(row, "allow_credit").and_then(parse_bool),
                };
                if report
                    .samples
                    .iter()
                    .filter(|s| s.starts_with("customer"))
                    .count()
                    < 3
                {
                    report.samples.push(format!("customer {:?}", customer));
                }
                let m = Mutation::CustomerUpsert(customer);
                plan.items
                    .push(item(upsert_key("tblMemberInfo", legacy, &m), m));
                plan.legacy.push(("customers", id, legacy.to_owned()));
                f.imported += 1;
            }
        }
        report.files.push(f);
    }

    if let Some(t) = Table::read(&dir.join("tblDefSuppliers.csv"))? {
        let mut f = FileReport {
            file: "tblDefSuppliers.csv".into(),
            rows: t.rows.len(),
            ..FileReport::default()
        };
        for (line, row) in &t.rows {
            let Some(legacy) = t.get(row, "supplier_id") else {
                f.skipped.push(format!("line {line}: no supplier_id"));
                continue;
            };
            let Some(name) = t
                .get(row, "Company_Name")
                .or_else(|| t.get(row, "field_name"))
            else {
                f.skipped.push(format!("line {line}: no name"));
                continue;
            };
            let id = key("tblDefSuppliers", legacy, "supplier");
            let supplier = SupplierData {
                id,
                name: clip(name, 200),
                phone: t
                    .get(row, "mobile")
                    .or_else(|| t.get(row, "phone1"))
                    .and_then(clean_phone),
                address: t.get(row, "address").map(str::to_owned),
                code: t.get(row, "field_code").map(str::to_owned),
            };
            let m = Mutation::SupplierUpsert(supplier);
            plan.items
                .push(item(upsert_key("tblDefSuppliers", legacy, &m), m));
            plan.legacy.push(("suppliers", id, legacy.to_owned()));
            f.imported += 1;
        }
        report.files.push(f);
    }

    let mut prices: HashMap<String, (i64, Option<i64>)> = HashMap::new();
    if let Some(t) = Table::read(&dir.join("prices.csv"))? {
        let mut f = FileReport {
            file: "prices.csv".into(),
            rows: t.rows.len(),
            ..FileReport::default()
        };
        for (line, row) in &t.rows {
            let (Some(code), Some(retail)) = (
                t.get(row, "code"),
                t.get(row, "retail_price").and_then(parse_money),
            ) else {
                f.skipped
                    .push(format!("line {line}: needs code and retail_price"));
                continue;
            };
            let wholesale = t
                .get(row, "wholesale_price")
                .and_then(parse_money)
                .map(|(p, _)| p);
            prices.insert(code.to_owned(), (retail.0, wholesale));
            f.imported += 1;
        }
        report.files.push(f);
    }

    if let Some(t) = Table::read(&dir.join("tblDefProducts.csv"))? {
        let mut f = FileReport {
            file: "tblDefProducts.csv".into(),
            rows: t.rows.len(),
            ..FileReport::default()
        };
        let mut missing_prices = 0;
        for (line, row) in &t.rows {
            let (Some(legacy), Some(name)) = (t.get(row, "product_id"), t.get(row, "item_name"))
            else {
                f.skipped
                    .push(format!("line {line}: no product_id or item_name"));
                continue;
            };
            let id = key("tblDefProducts", legacy, "product");
            let mut code = t
                .get(row, "Product_code")
                .or_else(|| t.get(row, "Product_number"))
                .map(str::to_owned);
            if let Some(c) = &code {
                if code_to_product.contains_key(c) || c.len() > 64 {
                    report.warnings.push(format!("tblDefProducts line {line}: item code {c} used twice or too long; second one left without a code"));
                    code = None;
                }
            }
            let cost = match t.get(row, "Average_cost").map(|c| (c, parse_money(c))) {
                Some((_, Some((paisa, true)))) => Some(paisa),
                Some((text, Some((paisa, false)))) => {
                    report.warnings.push(format!(
                        "tblDefProducts line {line}: average cost {text} rounded to {paisa} paisa"
                    ));
                    Some(paisa)
                }
                Some((text, None)) => {
                    report.warnings.push(format!(
                        "tblDefProducts line {line}: unreadable cost {text}"
                    ));
                    None
                }
                None => None,
            };
            let (retail, wholesale) = match code.as_ref().and_then(|c| prices.get(c)) {
                Some(p) => *p,
                None => {
                    missing_prices += 1;
                    (0, None)
                }
            };
            let pieces = t
                .get(row, "number_of_pieces")
                .and_then(|n| n.parse::<u32>().ok())
                .unwrap_or(1);
            let product = ProductData {
                id,
                name: clip(name, 200),
                code: code.clone(),
                barcodes: code
                    .iter()
                    .filter(|c| barcodes_seen.insert((*c).clone()))
                    .cloned()
                    .collect(),
                category: None,
                base_unit: "pc".into(),
                retail_price: retail.max(0),
                wholesale_price: wholesale,
                cost_price: cost.filter(|c| *c >= 0),
                pack_units: if pieces > 1 {
                    vec![PackUnitData {
                        name: format!("pack of {pieces}"),
                        factor: pieces,
                        price: None,
                    }]
                } else {
                    Vec::new()
                },
                // Candela's `status`: treat 0 / false / "inactive" as inactive.
                active: !matches!(
                    t.get(row, "status").map(str::to_lowercase).as_deref(),
                    Some("0" | "false" | "inactive" | "n")
                ),
            };
            if let Some(c) = &code {
                code_to_product.insert(c.clone(), id);
            }
            if report
                .samples
                .iter()
                .filter(|s| s.starts_with("product"))
                .count()
                < 3
            {
                report.samples.push(format!("product {:?}", product));
            }
            let m = Mutation::ProductUpsert(product);
            plan.items
                .push(item(upsert_key("tblDefProducts", legacy, &m), m));
            plan.legacy.push(("products", id, legacy.to_owned()));
            f.imported += 1;
        }
        if missing_prices > 0 {
            report.warnings.push(format!(
                "{missing_prices} products have no price (add them to prices.csv or set them in the app)"
            ));
        }
        report.files.push(f);
    }

    if let Some(t) = Table::read(&dir.join("customer_balances.csv"))? {
        let mut f = FileReport {
            file: "customer_balances.csv".into(),
            rows: t.rows.len(),
            ..FileReport::default()
        };
        for (line, row) in &t.rows {
            let customer = t
                .get(row, "member_no")
                .and_then(|n| member_no_to_id.get(n))
                .or_else(|| {
                    t.get(row, "member_id")
                        .and_then(|n| member_no_to_id.get(&format!("id:{n}")))
                });
            let (Some(customer), Some((paisa, exact))) =
                (customer, t.get(row, "balance").and_then(parse_money))
            else {
                f.skipped.push(format!(
                    "line {line}: unknown customer or unreadable balance"
                ));
                continue;
            };
            if !exact {
                report
                    .warnings
                    .push(format!("customer_balances line {line}: balance rounded"));
            }
            if paisa == 0 {
                continue;
            }
            if paisa > 0 {
                report.customers_owed += paisa;
            } else {
                report.customer_advances -= paisa;
            }
            let legacy = customer.to_string();
            plan.items.push(item(
                key("customer_balance", &legacy, "opening"),
                Mutation::OpeningBalance(OpeningBalanceData {
                    entry_id: key("customer_balance", &legacy, "entry"),
                    customer_id: *customer,
                    amount: paisa,
                }),
            ));
            f.imported += 1;
        }
        report.files.push(f);
    }

    if let Some(t) = Table::read(&dir.join("supplier_balances.csv"))? {
        let mut f = FileReport {
            file: "supplier_balances.csv".into(),
            rows: t.rows.len(),
            ..FileReport::default()
        };
        for (line, row) in &t.rows {
            let (Some(legacy), Some((paisa, _))) = (
                t.get(row, "supplier_id"),
                t.get(row, "balance").and_then(parse_money),
            ) else {
                f.skipped
                    .push(format!("line {line}: needs supplier_id and balance"));
                continue;
            };
            if paisa == 0 {
                continue;
            }
            report.suppliers_owed += paisa;
            plan.items.push(item(
                key("supplier_balance", legacy, "opening"),
                Mutation::SupplierOpeningBalance(SupplierOpeningData {
                    entry_id: key("supplier_balance", legacy, "entry"),
                    supplier_id: key("tblDefSuppliers", legacy, "supplier"),
                    amount: paisa,
                }),
            ));
            f.imported += 1;
        }
        report.files.push(f);
    }

    if let Some(t) = Table::read(&dir.join("stock.csv"))? {
        let mut f = FileReport {
            file: "stock.csv".into(),
            rows: t.rows.len(),
            ..FileReport::default()
        };
        for (line, row) in &t.rows {
            let product = t.get(row, "code").and_then(|c| code_to_product.get(c));
            let quantity = t
                .get(row, "quantity")
                .and_then(|q| q.split('.').next()?.parse::<i64>().ok());
            let (Some(product), Some(quantity)) = (product, quantity) else {
                f.skipped
                    .push(format!("line {line}: unknown product code or quantity"));
                continue;
            };
            if quantity == 0 {
                continue;
            }
            let legacy = product.to_string();
            plan.items.push(item(
                key("stock", &legacy, "opening"),
                Mutation::StockAdjustment(StockAdjustmentData {
                    adjustment_id: key("stock", &legacy, "movement"),
                    product_id: *product,
                    quantity,
                    reason: "opening".into(),
                    note: Some("Opening stock from Candela".into()),
                }),
            ));
            f.imported += 1;
        }
        report.files.push(f);
    }
    Ok(plan)
}

/// Dry run unless `commit`. A commit only happens when no file has skipped
/// rows and the server accepts every record.
pub async fn import_candela(
    db: &PgPool,
    shop_code: &str,
    dir: &Path,
    commit: bool,
) -> Result<CandelaReport, AdminError> {
    let mut report = CandelaReport::default();
    let plan = plan(dir, &mut report)?;
    if report.files.is_empty() {
        return Err(AdminError::Invalid(format!(
            "no Candela export files found in {}",
            dir.display()
        )));
    }
    let has_skips = report.files.iter().any(|f| !f.skipped.is_empty());
    if !commit || has_skips {
        return Ok(report);
    }
    let owner: Option<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT t.id, u.id FROM tenants t JOIN users u ON u.tenant_id = t.id
          WHERE t.code = $1 AND u.role = 'owner' AND u.active ORDER BY u.created_at LIMIT 1",
    )
    .bind(shop_code.trim().to_lowercase())
    .fetch_optional(db)
    .await?;
    let (tenant_id, owner_id) = owner
        .ok_or_else(|| AdminError::Invalid(format!("no active owner for shop {shop_code}")))?;
    let auth = AuthUser {
        session_id: Uuid::nil(),
        tenant_id,
        user_id: owner_id,
        role: Role::Owner,
        device_id: Uuid::nil(),
    };
    let mut tx = crate::db::begin_tenant(db, tenant_id).await?;
    for chunk in plan.items.chunks(npi_core::sync::MAX_PUSH) {
        let (results, _) = crate::sync::apply_batch(&mut tx, &auth, chunk).await?;
        for (pushed, result) in chunk.iter().zip(results) {
            match result.status {
                ItemStatus::Applied => report.applied += 1,
                ItemStatus::Duplicate => report.unchanged += 1,
                ItemStatus::Rejected => report.rejected.push(format!(
                    "{}: {}",
                    pushed.mutation.record_id(),
                    result.reason.unwrap_or_default()
                )),
            }
        }
    }
    if !report.rejected.is_empty() {
        tx.rollback().await?;
        return Ok(report);
    }
    for (id, limit) in &plan.credit_limits {
        sqlx::query("UPDATE customers SET credit_limit = $2 WHERE id = $1")
            .bind(id)
            .bind(limit)
            .execute(&mut *tx)
            .await?;
    }
    for (table, id, legacy) in &plan.legacy {
        // Table names come from the fixed list in `plan`, never from input.
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE {table} SET legacy_id = $2 WHERE id = $1"
        )))
        .bind(id)
        .bind(legacy)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    report.committed = true;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candela_money_is_converted_exactly_or_flagged() {
        assert_eq!(parse_money("1500.0000"), Some((150_000, true)));
        assert_eq!(parse_money("1,234.50"), Some((123_450, true)));
        assert_eq!(parse_money("12.3456"), Some((1_235, false)));
        assert_eq!(parse_money("12.3449"), Some((1_234, false)));
        assert_eq!(parse_money("-250.5"), Some((-25_050, true)));
        assert_eq!(parse_money(""), Some((0, true)));
        assert_eq!(parse_money("abc"), None);
    }

    #[test]
    fn cnic_is_normalised_or_dropped() {
        assert_eq!(
            clean_cnic("3520212345671").as_deref(),
            Some("35202-1234567-1")
        );
        assert_eq!(
            clean_cnic("35202-1234567-1").as_deref(),
            Some("35202-1234567-1")
        );
        assert_eq!(clean_cnic("12345"), None);
    }

    #[test]
    fn booleans_in_any_common_spelling() {
        assert_eq!(parse_bool("1"), Some(true));
        assert_eq!(parse_bool("False"), Some(false));
        assert_eq!(parse_bool("maybe"), None);
    }

    #[test]
    fn ids_are_stable_per_candela_record() {
        assert_eq!(
            key("tblMemberInfo", "17", "customer"),
            key("tblMemberInfo", "17", "customer")
        );
        assert_ne!(
            key("tblMemberInfo", "17", "customer"),
            key("tblMemberInfo", "18", "customer")
        );
    }
}
