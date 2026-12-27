//! Import from Candela's CSV export (`D:\CandelaExport\csv\`, UTF-8 with
//! headers). Only tables whose columns are verified are read directly
//! (docs/research/03-real-data-candela.md):
//!
//! | File | Becomes |
//! |---|---|
//! | `tblMemberInfo.csv` | customers (number, phones, CNIC, address, credit limit, credit flag) |
//! | `tblDefSuppliers.csv` | suppliers |
//! | `tblDefCityAreas.csv` | customer area (`City_Area_ID`) |
//! | `tblDefProducts.csv` | products (code, name, category, average cost, pack size) |
//! | `tblDefCategory.csv` | product category names |
//! | `tblProductItem.csv` | item → product link (prices, stock and sales use items), extra SKU codes as barcodes |
//! | `tblDefProductPrice.csv` | retail price: the price in force today (latest start date) |
//! | `tblDefProductPriceShopBased.csv` | shop's own price, wins over the general price |
//! | `tblShopProductInventory.csv` | opening stock (all shop rows added) |
//! | `tblCustomerReceiveable.csv` | customer opening balances (`Current_Balance`, positive = owes) |
//! | `tblSupplierClosingBalance.csv` | supplier opening balances (latest closing per supplier) |
//! | `tblSales.csv` + `tblSalesLineItems.csv` | read-only archive of old bills (not posted to the ledger) |
//!
//! Hand-made files win over the native tables when both are present:
//!
//! | File | Becomes |
//! |---|---|
//! | `prices.csv` (`code,retail_price[,wholesale_price]`) | product prices |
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

use retailos_core::sync::{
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

/// Id of an imported record: stable per shop and Candela record, so
/// importing again updates, and two shops never share an id.
fn key_in(shop: &Uuid, table: &str, legacy: &str, purpose: &str) -> Uuid {
    Uuid::new_v5(
        shop,
        format!("candela:{table}:{legacy}:{purpose}").as_bytes(),
    )
}

fn shop_namespace(tenant_id: Uuid) -> Uuid {
    Uuid::new_v5(&NS, tenant_id.as_bytes())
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
    /// Old bills in the archive (new on this run when committed).
    pub old_bills: usize,
    pub old_bill_lines: usize,
    pub old_bills_added: u64,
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

/// Candela (SQL Server) date text, shop time (Pakistan, UTC+5, no daylight
/// saving): `2019-05-10 13:45:00.000`, `2019-05-10T13:45:00` or
/// `5/10/2019 1:45:00 PM`.
pub fn parse_date(text: &str) -> Option<OffsetDateTime> {
    use time::{Date, Month, PrimitiveDateTime, Time, UtcOffset};
    let t = text.trim();
    let (date_part, time_part) = match t.split_once([' ', 'T']) {
        Some((d, rest)) => (d, rest.trim()),
        None => (t, ""),
    };
    let nums = |s: &str, sep: char| -> Option<Vec<u32>> {
        s.split(sep).map(|n| n.trim().parse::<u32>().ok()).collect()
    };
    let (y, m, d) = if date_part.contains('-') {
        match nums(date_part, '-')?.as_slice() {
            [y, m, d] => (*y, *m, *d),
            _ => return None,
        }
    } else {
        match nums(date_part, '/')?.as_slice() {
            [m, d, y] => (*y, *m, *d),
            _ => return None,
        }
    };
    let date = Date::from_calendar_date(
        i32::try_from(y).ok()?,
        Month::try_from(u8::try_from(m).ok()?).ok()?,
        u8::try_from(d).ok()?,
    )
    .ok()?;
    let (clock, pm) = match time_part.rsplit_once(' ') {
        Some((c, ampm)) if ampm.eq_ignore_ascii_case("pm") => (c, Some(true)),
        Some((c, ampm)) if ampm.eq_ignore_ascii_case("am") => (c, Some(false)),
        _ => (time_part, None),
    };
    let mut parts = clock.split(':');
    let mut hour: u8 = parts
        .next()
        .filter(|h| !h.is_empty())
        .map_or(Some(0), |h| h.parse().ok())?;
    let minute: u8 = parts.next().map_or(Some(0), |m| m.parse().ok())?;
    let second: u8 = parts
        .next()
        .map_or(Some(0), |s| s.split('.').next().unwrap_or("0").parse().ok())?;
    match pm {
        Some(true) if hour < 12 => hour += 12,
        Some(false) if hour == 12 => hour = 0,
        _ => {}
    }
    let local = PrimitiveDateTime::new(date, Time::from_hms(hour, minute, second).ok()?);
    Some(local.assume_offset(UtcOffset::from_hms(5, 0, 0).ok()?))
}

/// Candela quantity (`numeric`, e.g. `12.000`) in thousandths; returns
/// (thousandths, whole number?).
pub fn parse_quantity(text: &str) -> Option<(i64, bool)> {
    let t = text.trim();
    let (negative, t) = match t.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, t),
    };
    let (whole, frac) = t.split_once('.').unwrap_or((t, ""));
    if whole.is_empty()
        || !whole.chars().all(|c| c.is_ascii_digit())
        || !frac.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let frac3: String = format!("{frac:0<3}").chars().take(3).collect();
    let milli = whole
        .parse::<i64>()
        .ok()?
        .checked_mul(1_000)?
        .checked_add(frac3.parse::<i64>().ok()?)?;
    let whole_number = milli % 1_000 == 0 && frac.chars().skip(3).all(|c| c == '0');
    Some((if negative { -milli } else { milli }, whole_number))
}

/// An old Candela bill, kept for viewing only.
#[derive(Debug, Clone)]
pub struct LegacySale {
    pub id: Uuid,
    pub legacy_id: String,
    pub invoice_no: Option<String>,
    pub sold_at: OffsetDateTime,
    pub customer_id: Option<Uuid>,
    pub walk_in_name: Option<String>,
    pub walk_in_phone: Option<String>,
    pub gross: i64,
    pub discount: i64,
    pub net: i64,
    pub cash: i64,
    pub card: i64,
    pub credit: i64,
    pub voided: bool,
}

#[derive(Debug, Clone)]
pub struct LegacyLine {
    pub sale_id: Uuid,
    pub line_no: i32,
    pub product_id: Option<Uuid>,
    pub code: Option<String>,
    pub description: String,
    pub quantity_milli: i64,
    pub unit_price: i64,
    pub discount: i64,
    pub amount: i64,
    pub is_return: bool,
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
    sales: Vec<LegacySale>,
    lines: Vec<LegacyLine>,
}

/// Key for an upsert: changes when the record's content changes, so a
/// corrected export updates the record while an identical one is a no-op.
fn upsert_key(shop: &Uuid, table: &str, legacy: &str, mutation: &Mutation) -> Uuid {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(serde_json::to_vec(mutation).unwrap_or_default());
    let hex: String = digest.iter().take(16).map(|b| format!("{b:02x}")).collect();
    key_in(shop, table, legacy, &format!("upsert:{hex}"))
}

fn item(idempotency: Uuid, mutation: Mutation) -> PushItem {
    PushItem {
        idempotency_key: idempotency,
        occurred_at: OffsetDateTime::now_utc(),
        mutation,
    }
}

/// Read every known file in `dir` and build the import, without writing.
fn plan(dir: &Path, shop: Uuid, report: &mut CandelaReport) -> Result<Plan, AdminError> {
    let key = |table: &str, legacy: &str, purpose: &str| key_in(&shop, table, legacy, purpose);
    let upsert_key = |table: &str, legacy: &str, m: &Mutation| upsert_key(&shop, table, legacy, m);
    let mut plan = Plan {
        items: Vec::new(),
        credit_limits: Vec::new(),
        legacy: Vec::new(),
        sales: Vec::new(),
        lines: Vec::new(),
    };
    let mut member_no_to_id: HashMap<String, Uuid> = HashMap::new();
    let mut code_to_product: HashMap<String, Uuid> = HashMap::new();
    let mut barcodes_seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let today = OffsetDateTime::now_utc();

    // City areas, for the customer's area.
    let mut areas: HashMap<String, String> = HashMap::new();
    if let Some(t) = Table::read(&dir.join("tblDefCityAreas.csv"))? {
        let mut f = FileReport {
            file: "tblDefCityAreas.csv".into(),
            rows: t.rows.len(),
            ..FileReport::default()
        };
        for (_, row) in &t.rows {
            if let (Some(id), Some(name)) = (t.get(row, "city_area_id"), t.get(row, "field_name")) {
                areas.insert(id.to_owned(), clip(name, 100));
                f.imported += 1;
            }
        }
        report.files.push(f);
    }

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
                    area: t
                        .get(row, "City_Area_ID")
                        .and_then(|a| areas.get(a))
                        .cloned(),
                    assigned_agent_id: None,
                    code,
                    phone2: phones.get(1).cloned(),
                    city: None,
                    allow_credit: t.get(row, "allow_credit").and_then(parse_bool),
                    ..CustomerData::default()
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

    // Category names.
    let mut categories: HashMap<String, String> = HashMap::new();
    if let Some(t) = Table::read(&dir.join("tblDefCategory.csv"))? {
        let mut f = FileReport {
            file: "tblDefCategory.csv".into(),
            rows: t.rows.len(),
            ..FileReport::default()
        };
        for (_, row) in &t.rows {
            if let (Some(id), Some(name)) = (t.get(row, "category_id"), t.get(row, "field_name")) {
                categories.insert(id.to_owned(), clip(name, 100));
                f.imported += 1;
            }
        }
        report.files.push(f);
    }

    // Items: prices, stock and sales point at an item, items at a product.
    let mut item_to_product: HashMap<String, String> = HashMap::new();
    let mut extra_codes: HashMap<String, Vec<String>> = HashMap::new();
    let mut item_cost: HashMap<String, String> = HashMap::new();
    if let Some(t) = Table::read(&dir.join("tblProductItem.csv"))? {
        let mut f = FileReport {
            file: "tblProductItem.csv".into(),
            rows: t.rows.len(),
            ..FileReport::default()
        };
        for (line, row) in &t.rows {
            let (Some(item), Some(product)) =
                (t.get(row, "Product_Item_ID"), t.get(row, "Product_ID"))
            else {
                f.skipped
                    .push(format!("line {line}: no Product_Item_ID or Product_ID"));
                continue;
            };
            if item_to_product.values().any(|p| p == product) {
                report.warnings.push(format!("tblProductItem line {line}: product {product} has more than one item (sizes); prices and stock of all its items are added to one product"));
            }
            item_to_product.insert(item.to_owned(), product.to_owned());
            let codes = extra_codes.entry(product.to_owned()).or_default();
            for c in [
                "CustomerSKUCode",
                "CustomerSKUCode2",
                "CustomerSKUCode3",
                "CustomerSKUCode4",
                "CustomerSKUCode5",
            ] {
                if let Some(code) = t.get(row, c)
                    && code.len() <= 64
                    && !codes.iter().any(|x| x == code)
                {
                    codes.push(code.to_owned());
                }
            }
            if let Some(cost) = t.get(row, "Avg_Cost_Price") {
                item_cost.insert(product.to_owned(), cost.to_owned());
            }
            f.imported += 1;
        }
        report.files.push(f);
    }

    // Price in force today per product: shop price, else the general price
    // whose start date is latest and not in the future (and not ended).
    let mut native_prices: HashMap<String, i64> = HashMap::new();
    if let Some(t) = Table::read(&dir.join("tblDefProductPrice.csv"))? {
        let mut f = FileReport {
            file: "tblDefProductPrice.csv".into(),
            rows: t.rows.len(),
            ..FileReport::default()
        };
        // product → (start, paisa)
        let mut best: HashMap<String, (OffsetDateTime, i64)> = HashMap::new();
        let epoch = OffsetDateTime::UNIX_EPOCH;
        for (line, row) in &t.rows {
            let product = t
                .get(row, "product_item_id")
                .and_then(|i| item_to_product.get(i));
            let price = t.get(row, "product_price").and_then(parse_money);
            let (Some(product), Some((paisa, _))) = (product, price) else {
                f.skipped
                    .push(format!("line {line}: unknown item or unreadable price"));
                continue;
            };
            let start = t
                .get(row, "start_date")
                .and_then(parse_date)
                .unwrap_or(epoch);
            let ended = t
                .get(row, "end_date")
                .and_then(parse_date)
                .is_some_and(|e| e < today);
            if start > today || ended || paisa < 0 {
                continue;
            }
            match best.get(product) {
                Some((s, _)) if *s > start => {}
                _ => {
                    best.insert(product.clone(), (start, paisa));
                }
            }
            f.imported += 1;
        }
        native_prices.extend(best.into_iter().map(|(p, (_, paisa))| (p, paisa)));
        report.files.push(f);
    }
    if let Some(t) = Table::read(&dir.join("tblDefProductPriceShopBased.csv"))? {
        let mut f = FileReport {
            file: "tblDefProductPriceShopBased.csv".into(),
            rows: t.rows.len(),
            ..FileReport::default()
        };
        let shops: std::collections::HashSet<&str> = t
            .rows
            .iter()
            .filter_map(|(_, r)| t.get(r, "Shop_id"))
            .collect();
        if shops.len() > 1 {
            report.warnings.push(format!(
                "tblDefProductPriceShopBased has prices for {} shops; the last one read wins",
                shops.len()
            ));
        }
        for (line, row) in &t.rows {
            let product = t.get(row, "Item_id").and_then(|i| item_to_product.get(i));
            match (product, t.get(row, "Price").and_then(parse_money)) {
                (Some(product), Some((paisa, _))) if paisa > 0 => {
                    native_prices.insert(product.clone(), paisa);
                    f.imported += 1;
                }
                _ => f
                    .skipped
                    .push(format!("line {line}: unknown item or unreadable price")),
            }
        }
        report.files.push(f);
    }
    if let Some(t) = Table::read(&dir.join("tblDefProductPriceCustomerBased.csv"))? {
        report.warnings.push(format!(
            "{} customer-specific prices in Candela are not imported; mark trade customers as Wholesale in RetailOS instead",
            t.rows.len()
        ));
    }

    let mut product_names: HashMap<Uuid, String> = HashMap::new();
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
            if let Some(c) = &code
                && (code_to_product.contains_key(c) || c.len() > 64)
            {
                report.warnings.push(format!("tblDefProducts line {line}: item code {c} used twice or too long; second one left without a code"));
                code = None;
            }
            let cost = match t
                .get(row, "Average_cost")
                .or_else(|| item_cost.get(legacy).map(String::as_str))
                .map(|c| (c, parse_money(c)))
            {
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
                None => match native_prices.get(legacy) {
                    Some(paisa) => (*paisa, None),
                    None => {
                        missing_prices += 1;
                        (0, None)
                    }
                },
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
                    .chain(extra_codes.get(legacy).into_iter().flatten())
                    .filter(|c| barcodes_seen.insert((*c).clone()))
                    .cloned()
                    .collect(),
                category: t
                    .get(row, "category_id")
                    .and_then(|c| categories.get(c))
                    .cloned(),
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
                reorder_level: None,
                name_ur: None,
            };
            if let Some(c) = &code {
                code_to_product.insert(c.clone(), id);
            }
            product_names.insert(id, clip(name, 200));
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
                "{missing_prices} products have no price (add them to prices.csv, export tblDefProductPrice, or set them in the app)"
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
    let has = |name: &str| dir.join(name).exists();
    let product_for_item = |item: &str| -> Option<Uuid> {
        item_to_product
            .get(item)
            .map(|p| key("tblDefProducts", p, "product"))
    };

    if !has("customer_balances.csv")
        && let Some(t) = Table::read(&dir.join("tblCustomerReceiveable.csv"))?
    {
        let mut f = FileReport {
            file: "tblCustomerReceiveable.csv".into(),
            rows: t.rows.len(),
            ..FileReport::default()
        };
        let mut seen: HashMap<String, u64> = HashMap::new();
        for (line, row) in &t.rows {
            let Some(member) = t.get(row, "Customer_id") else {
                f.skipped.push(format!("line {line}: no Customer_id"));
                continue;
            };
            if let Some(first) = seen.insert(member.to_owned(), *line) {
                f.skipped.push(format!("lines {first} and {line}: customer {member} listed twice; export one balance per customer"));
                continue;
            }
            let customer = member_no_to_id.get(&format!("id:{member}"));
            let (Some(customer), Some((paisa, exact))) = (
                customer,
                t.get(row, "Current_Balance").and_then(parse_money),
            ) else {
                f.skipped.push(format!(
                    "line {line}: unknown customer {member} or unreadable balance"
                ));
                continue;
            };
            // Cross-check: sales − receipts + payments (refunds) = balance.
            let part = |c: &str| t.get(row, c).and_then(parse_money).map(|m| m.0);
            if let (Some(sale), Some(receipt), Some(payment)) = (
                part("Total_Sale"),
                part("Total_Receipt"),
                part("Total_Payment"),
            ) && sale - receipt + payment != paisa
            {
                report.warnings.push(format!("tblCustomerReceiveable line {line}: balance {paisa} paisa is not sales − receipts + payments ({}); check this customer", sale - receipt + payment));
            }
            if !exact {
                report.warnings.push(format!(
                    "tblCustomerReceiveable line {line}: balance rounded"
                ));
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

    if !has("supplier_balances.csv")
        && let Some(t) = Table::read(&dir.join("tblSupplierClosingBalance.csv"))?
    {
        let mut f = FileReport {
            file: "tblSupplierClosingBalance.csv".into(),
            rows: t.rows.len(),
            ..FileReport::default()
        };
        let epoch = OffsetDateTime::UNIX_EPOCH;
        let mut latest: HashMap<String, (OffsetDateTime, i64)> = HashMap::new();
        for (line, row) in &t.rows {
            let (Some(supplier), Some((paisa, _))) = (
                t.get(row, "supplier_id"),
                t.get(row, "closing_balance").and_then(parse_money),
            ) else {
                f.skipped.push(format!(
                    "line {line}: needs supplier_id and closing_balance"
                ));
                continue;
            };
            let when = t
                .get(row, "closing_date")
                .and_then(parse_date)
                .unwrap_or(epoch);
            match latest.get(supplier) {
                Some((w, _)) if *w > when => {}
                _ => {
                    latest.insert(supplier.to_owned(), (when, paisa));
                }
            }
        }
        let mut suppliers: Vec<_> = latest.into_iter().collect();
        suppliers.sort();
        for (legacy, (_, paisa)) in suppliers {
            if paisa == 0 {
                continue;
            }
            report.suppliers_owed += paisa;
            plan.items.push(item(
                key("supplier_balance", &legacy, "opening"),
                Mutation::SupplierOpeningBalance(SupplierOpeningData {
                    entry_id: key("supplier_balance", &legacy, "entry"),
                    supplier_id: key("tblDefSuppliers", &legacy, "supplier"),
                    amount: paisa,
                }),
            ));
            f.imported += 1;
        }
        report.warnings.push("supplier balances come from the latest closing per supplier in tblSupplierClosingBalance; compare suppliers_owed with Candela's payables report before committing".into());
        report.files.push(f);
    }

    if !has("stock.csv")
        && let Some(t) = Table::read(&dir.join("tblShopProductInventory.csv"))?
    {
        let mut f = FileReport {
            file: "tblShopProductInventory.csv".into(),
            rows: t.rows.len(),
            ..FileReport::default()
        };
        let mut totals: HashMap<Uuid, i64> = HashMap::new();
        let shops: std::collections::HashSet<&str> = t
            .rows
            .iter()
            .filter_map(|(_, r)| t.get(r, "shop_id"))
            .collect();
        if shops.len() > 1 {
            report.warnings.push(format!(
                "stock of {} Candela shops added together (RetailOS keeps one shop-wide stock)",
                shops.len()
            ));
        }
        for (line, row) in &t.rows {
            let product = t.get(row, "Product_Item_ID").and_then(product_for_item);
            let quantity = t.get(row, "quantity").and_then(parse_quantity);
            let (Some(product), Some((milli, whole))) = (product, quantity) else {
                f.skipped
                    .push(format!("line {line}: unknown item or unreadable quantity"));
                continue;
            };
            if !whole {
                report.warnings.push(format!(
                    "tblShopProductInventory line {line}: quantity {}.{:03} rounded down to whole pieces",
                    milli / 1_000,
                    (milli % 1_000).abs()
                ));
            }
            *totals.entry(product).or_default() += milli / 1_000;
            f.imported += 1;
        }
        let mut totals: Vec<_> = totals.into_iter().filter(|(_, q)| *q != 0).collect();
        totals.sort();
        for (product, quantity) in totals {
            let legacy = product.to_string();
            plan.items.push(item(
                key("stock", &legacy, "opening"),
                Mutation::StockAdjustment(StockAdjustmentData {
                    adjustment_id: key("stock", &legacy, "movement"),
                    product_id: product,
                    quantity,
                    reason: "opening".into(),
                    note: Some("Opening stock from Candela".into()),
                }),
            ));
        }
        report.files.push(f);
    }

    // Old bills, for viewing only: balances already come from the
    // receivables, so history is never posted to the ledger again.
    if let Some(t) = Table::read(&dir.join("tblSales.csv"))? {
        let mut f = FileReport {
            file: "tblSales.csv".into(),
            rows: t.rows.len(),
            ..FileReport::default()
        };
        let earliest = time::macros::datetime!(2000-01-01 0:00 UTC);
        let mut quarantined = 0;
        let mut sale_ids: HashMap<String, Uuid> = HashMap::new();
        let money = |row: &csv::StringRecord, c: &str| {
            t.get(row, c).and_then(parse_money).map_or(0, |m| m.0)
        };
        for (line, row) in &t.rows {
            let Some(legacy) = t.get(row, "sale_id") else {
                f.skipped.push(format!("line {line}: no sale_id"));
                continue;
            };
            let Some(sold_at) = t.get(row, "sale_date").and_then(parse_date) else {
                quarantined += 1;
                continue;
            };
            if sold_at > today || sold_at < earliest {
                quarantined += 1;
                continue;
            }
            let id = key("tblSales", legacy, "sale");
            sale_ids.insert(legacy.to_owned(), id);
            let customer_id = t
                .get(row, "member_id")
                .filter(|m| *m != "0")
                .and_then(|m| member_no_to_id.get(&format!("id:{m}")))
                .copied();
            plan.sales.push(LegacySale {
                id,
                legacy_id: legacy.to_owned(),
                invoice_no: t.get(row, "invoice_no").map(|v| clip(v, 40)),
                sold_at,
                customer_id,
                walk_in_name: if customer_id.is_none() {
                    t.get(row, "Cust_name").map(|v| clip(v, 200))
                } else {
                    None
                },
                walk_in_phone: t.get(row, "MobileNumber").and_then(clean_phone),
                gross: money(row, "GT_amount"),
                discount: money(row, "Mark_Discount"),
                net: money(row, "NT_amount"),
                cash: money(row, "Cash_amt"),
                card: money(row, "Card_amt"),
                credit: money(row, "CreditAmount"),
                voided: t.get(row, "IsVoided").and_then(parse_bool).unwrap_or(false),
            });
            f.imported += 1;
        }
        if quarantined > 0 {
            report.warnings.push(format!("{quarantined} old bills have impossible or missing dates (before 2000 or in the future) and were left out of the archive"));
        }
        report.files.push(f);

        if let Some(t) = Table::read(&dir.join("tblSalesLineItems.csv"))? {
            let mut f = FileReport {
                file: "tblSalesLineItems.csv".into(),
                rows: t.rows.len(),
                ..FileReport::default()
            };
            let mut next_line: HashMap<Uuid, i32> = HashMap::new();
            let mut orphans = 0;
            for (_, row) in &t.rows {
                let Some(sale_id) = t.get(row, "sale_id").and_then(|s| sale_ids.get(s)).copied()
                else {
                    orphans += 1;
                    continue;
                };
                let product_id = t.get(row, "Product_Item_ID").and_then(product_for_item);
                let (milli, _) = t
                    .get(row, "qty")
                    .and_then(parse_quantity)
                    .unwrap_or((0, true));
                let unit_price = t
                    .get(row, "Unit_price")
                    .and_then(parse_money)
                    .map_or(0, |m| m.0);
                let discount = ["product_discount_amount", "mem_discount_amount"]
                    .iter()
                    .filter_map(|c| t.get(row, c).and_then(parse_money))
                    .map(|m| m.0)
                    .sum::<i64>();
                // unit price × quantity (thousandths), rounded half away from zero.
                let gross = (i128::from(unit_price) * i128::from(milli.abs()) + 500) / 1_000;
                let amount = i64::try_from(gross)
                    .unwrap_or(i64::MAX)
                    .saturating_sub(discount);
                let n = next_line.entry(sale_id).or_insert(0);
                *n += 1;
                plan.lines.push(LegacyLine {
                    sale_id,
                    line_no: *n,
                    product_id,
                    code: t.get(row, "Product_code").map(|c| clip(c, 64)),
                    description: product_id
                        .and_then(|p| product_names.get(&p).cloned())
                        .or_else(|| t.get(row, "Product_code").map(|c| clip(c, 200)))
                        .unwrap_or_else(|| "Item".into()),
                    quantity_milli: milli.abs(),
                    unit_price,
                    discount,
                    amount,
                    is_return: milli < 0
                        || t.get(row, "is_return_item")
                            .and_then(parse_quantity)
                            .is_some_and(|(v, _)| v != 0),
                });
                f.imported += 1;
            }
            if orphans > 0 {
                report.warnings.push(format!(
                    "{orphans} old bill lines belong to bills left out of the archive"
                ));
            }
            report.files.push(f);
        }
    }
    Ok(plan)
}

/// Write the old-bill archive (insert once; re-imports leave it as is).
async fn write_history(
    conn: &mut sqlx::PgConnection,
    tenant_id: Uuid,
    sales: &[LegacySale],
    lines: &[LegacyLine],
) -> sqlx::Result<u64> {
    let mut inserted = 0;
    for chunk in sales.chunks(2_000) {
        inserted += sqlx::query(
            "INSERT INTO legacy_sales (id, tenant_id, legacy_id, invoice_no, sold_at, customer_id,
                                       walk_in_name, walk_in_phone, gross, discount, net, cash, card,
                                       credit, voided)
             SELECT u.id, $1, u.legacy_id, u.invoice_no, u.sold_at, u.customer_id, u.walk_in_name,
                    u.walk_in_phone, u.gross, u.discount, u.net, u.cash, u.card, u.credit, u.voided
               FROM unnest($2::uuid[], $3::text[], $4::text[], $5::timestamptz[], $6::uuid[], $7::text[],
                           $8::text[], $9::bigint[], $10::bigint[], $11::bigint[], $12::bigint[],
                           $13::bigint[], $14::bigint[], $15::bool[])
                    AS u(id, legacy_id, invoice_no, sold_at, customer_id, walk_in_name, walk_in_phone,
                         gross, discount, net, cash, card, credit, voided)
             ON CONFLICT (id) DO NOTHING",
        )
        .bind(tenant_id)
        .bind(chunk.iter().map(|s| s.id).collect::<Vec<_>>())
        .bind(chunk.iter().map(|s| s.legacy_id.clone()).collect::<Vec<_>>())
        .bind(chunk.iter().map(|s| s.invoice_no.clone()).collect::<Vec<_>>())
        .bind(chunk.iter().map(|s| s.sold_at).collect::<Vec<_>>())
        .bind(chunk.iter().map(|s| s.customer_id).collect::<Vec<_>>())
        .bind(chunk.iter().map(|s| s.walk_in_name.clone()).collect::<Vec<_>>())
        .bind(chunk.iter().map(|s| s.walk_in_phone.clone()).collect::<Vec<_>>())
        .bind(chunk.iter().map(|s| s.gross).collect::<Vec<_>>())
        .bind(chunk.iter().map(|s| s.discount).collect::<Vec<_>>())
        .bind(chunk.iter().map(|s| s.net).collect::<Vec<_>>())
        .bind(chunk.iter().map(|s| s.cash).collect::<Vec<_>>())
        .bind(chunk.iter().map(|s| s.card).collect::<Vec<_>>())
        .bind(chunk.iter().map(|s| s.credit).collect::<Vec<_>>())
        .bind(chunk.iter().map(|s| s.voided).collect::<Vec<_>>())
        .execute(&mut *conn)
        .await?
        .rows_affected();
    }
    for chunk in lines.chunks(5_000) {
        sqlx::query(
            "INSERT INTO legacy_sale_lines (tenant_id, sale_id, line_no, product_id, code, description,
                                            quantity_milli, unit_price, discount, amount, is_return)
             SELECT $1, u.sale_id, u.line_no, u.product_id, u.code, u.description, u.quantity_milli,
                    u.unit_price, u.discount, u.amount, u.is_return
               FROM unnest($2::uuid[], $3::int[], $4::uuid[], $5::text[], $6::text[], $7::bigint[],
                           $8::bigint[], $9::bigint[], $10::bigint[], $11::bool[])
                    AS u(sale_id, line_no, product_id, code, description, quantity_milli, unit_price,
                         discount, amount, is_return)
             ON CONFLICT (sale_id, line_no) DO NOTHING",
        )
        .bind(tenant_id)
        .bind(chunk.iter().map(|l| l.sale_id).collect::<Vec<_>>())
        .bind(chunk.iter().map(|l| l.line_no).collect::<Vec<_>>())
        .bind(chunk.iter().map(|l| l.product_id).collect::<Vec<_>>())
        .bind(chunk.iter().map(|l| l.code.clone()).collect::<Vec<_>>())
        .bind(chunk.iter().map(|l| l.description.clone()).collect::<Vec<_>>())
        .bind(chunk.iter().map(|l| l.quantity_milli).collect::<Vec<_>>())
        .bind(chunk.iter().map(|l| l.unit_price).collect::<Vec<_>>())
        .bind(chunk.iter().map(|l| l.discount).collect::<Vec<_>>())
        .bind(chunk.iter().map(|l| l.amount).collect::<Vec<_>>())
        .bind(chunk.iter().map(|l| l.is_return).collect::<Vec<_>>())
        .execute(&mut *conn)
        .await?;
    }
    Ok(inserted)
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
    let (tenant_id, owner_id) = crate::admin::shop_owner(db, shop_code).await?;
    let plan = plan(dir, shop_namespace(tenant_id), &mut report)?;
    report.old_bills = plan.sales.len();
    report.old_bill_lines = plan.lines.len();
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
    let auth = AuthUser {
        session_id: Uuid::nil(),
        tenant_id,
        user_id: owner_id,
        role: Role::Owner,
        device_id: Uuid::nil(),
    };
    let mut tx = crate::db::begin_tenant(db, tenant_id).await?;
    for chunk in plan.items.chunks(retailos_core::sync::MAX_PUSH) {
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
    report.old_bills_added = write_history(&mut tx, tenant_id, &plan.sales, &plan.lines).await?;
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
    fn candela_dates_in_shop_time() {
        let d = parse_date("2019-05-10 13:45:00.000").unwrap();
        assert_eq!(d, time::macros::datetime!(2019-05-10 13:45 +5));
        assert_eq!(parse_date("2019-05-10T13:45:00"), Some(d));
        assert_eq!(parse_date("5/10/2019 1:45:00 PM"), Some(d));
        assert_eq!(
            parse_date("5/10/2019 12:05:00 AM"),
            Some(time::macros::datetime!(2019-05-10 0:05 +5))
        );
        assert_eq!(parse_date("2120-01-01").map(|d| d.year()), Some(2120));
        assert_eq!(parse_date("2019-02-30 10:00"), None);
        assert_eq!(parse_date("yesterday"), None);
    }

    #[test]
    fn candela_quantities_in_thousandths() {
        assert_eq!(parse_quantity("12.000"), Some((12_000, true)));
        assert_eq!(parse_quantity("7"), Some((7_000, true)));
        assert_eq!(parse_quantity("1.5"), Some((1_500, false)));
        assert_eq!(parse_quantity("-2.0000"), Some((-2_000, true)));
        assert_eq!(parse_quantity("x"), None);
    }

    #[test]
    fn ids_are_stable_per_candela_record() {
        let (a, b) = (
            shop_namespace(Uuid::from_u128(1)),
            shop_namespace(Uuid::from_u128(2)),
        );
        assert_eq!(
            key_in(&a, "tblMemberInfo", "17", "customer"),
            key_in(&a, "tblMemberInfo", "17", "customer")
        );
        assert_ne!(
            key_in(&a, "tblMemberInfo", "17", "customer"),
            key_in(&a, "tblMemberInfo", "18", "customer")
        );
        // The same Candela record in two shops gets two ids.
        assert_ne!(
            key_in(&a, "tblMemberInfo", "17", "customer"),
            key_in(&b, "tblMemberInfo", "17", "customer")
        );
    }
}
