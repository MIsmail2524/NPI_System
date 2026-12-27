//! Local SQLite store: customers, money events, outbox and sync cursor.
//!
//! Every write that must reach the server goes into `outbox` in the same
//! SQLite transaction as its local effect, so a crash or power cut never
//! leaves one without the other.

use std::path::Path;

use retailos_core::Paisa;
use retailos_core::sync::{
    Change, CustomerData, ItemStatus, Mutation, ProductData, PushItem, PushResult, SupplierData,
};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;

use crate::error::{ClientError, ClientResult};

const SCHEMA: &str = r"
PRAGMA journal_mode = WAL;
PRAGMA synchronous = FULL;
PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS customers (
    id                TEXT PRIMARY KEY,
    name              TEXT NOT NULL,
    phone             TEXT,
    cnic              TEXT,
    address           TEXT,
    area              TEXT,
    assigned_agent_id TEXT,
    -- What the customer owes, in paisa, from confirmed + pending events.
    balance           INTEGER NOT NULL DEFAULT 0
);

CREATE VIRTUAL TABLE IF NOT EXISTS customers_fts USING fts5(
    name, phone, area, content = 'customers', content_rowid = 'rowid',
    tokenize = 'unicode61 remove_diacritics 2'
);
CREATE TRIGGER IF NOT EXISTS customers_ai AFTER INSERT ON customers BEGIN
    INSERT INTO customers_fts (rowid, name, phone, area)
    VALUES (new.rowid, new.name, new.phone, new.area);
END;
CREATE TRIGGER IF NOT EXISTS customers_ad AFTER DELETE ON customers BEGIN
    INSERT INTO customers_fts (customers_fts, rowid, name, phone, area)
    VALUES ('delete', old.rowid, old.name, old.phone, old.area);
END;
CREATE TRIGGER IF NOT EXISTS customers_au AFTER UPDATE OF name, phone, area ON customers BEGIN
    INSERT INTO customers_fts (customers_fts, rowid, name, phone, area)
    VALUES ('delete', old.rowid, old.name, old.phone, old.area);
    INSERT INTO customers_fts (rowid, name, phone, area)
    VALUES (new.rowid, new.name, new.phone, new.area);
END;

-- Money events (bills, payments, installment sales/payments) known locally.
CREATE TABLE IF NOT EXISTS events (
    id          TEXT PRIMARY KEY,
    kind        TEXT NOT NULL,
    customer_id TEXT,
    delta       INTEGER NOT NULL,
    occurred_at TEXT NOT NULL,
    mutation    TEXT NOT NULL,
    -- Server sequence once confirmed; NULL while only local.
    seq         INTEGER
);
CREATE INDEX IF NOT EXISTS events_customer ON events (customer_id, occurred_at);

-- Installment plans, so plan payments can be attributed to a customer.
CREATE TABLE IF NOT EXISTS plans (
    id          TEXT PRIMARY KEY,
    customer_id TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS outbox (
    n               INTEGER PRIMARY KEY AUTOINCREMENT,
    idempotency_key TEXT NOT NULL UNIQUE,
    item            TEXT NOT NULL,
    status          TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'rejected')),
    reason          TEXT
);
";

const SCHEMA_V2: &str = r"
ALTER TABLE customers ADD COLUMN code TEXT;
CREATE INDEX IF NOT EXISTS customers_code ON customers (code);

CREATE TABLE IF NOT EXISTS products (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL,
    code            TEXT,
    category        TEXT,
    base_unit       TEXT NOT NULL,
    retail_price    INTEGER NOT NULL,
    wholesale_price INTEGER,
    cost_price      INTEGER,
    pack_units      TEXT NOT NULL DEFAULT '[]',
    active          INTEGER NOT NULL DEFAULT 1,
    -- Base units on hand, from confirmed + pending movements.
    stock           INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS products_code ON products (code);
CREATE TABLE IF NOT EXISTS product_barcodes (
    barcode    TEXT PRIMARY KEY,
    product_id TEXT NOT NULL
);
CREATE VIRTUAL TABLE IF NOT EXISTS products_fts USING fts5(
    name, code, category, content = 'products', content_rowid = 'rowid',
    tokenize = 'unicode61 remove_diacritics 2'
);
CREATE TRIGGER IF NOT EXISTS products_ai AFTER INSERT ON products BEGIN
    INSERT INTO products_fts (rowid, name, code, category) VALUES (new.rowid, new.name, new.code, new.category);
END;
CREATE TRIGGER IF NOT EXISTS products_au AFTER UPDATE OF name, code, category ON products BEGIN
    INSERT INTO products_fts (products_fts, rowid, name, code, category)
    VALUES ('delete', old.rowid, old.name, old.code, old.category);
    INSERT INTO products_fts (rowid, name, code, category) VALUES (new.rowid, new.name, new.code, new.category);
END;

CREATE TABLE IF NOT EXISTS suppliers (
    id      TEXT PRIMARY KEY,
    name    TEXT NOT NULL,
    phone   TEXT,
    address TEXT,
    code    TEXT
);
";

/// v3: Urdu names, searched together with the English ones.
const SCHEMA_V3: &str = r"
ALTER TABLE customers ADD COLUMN name_ur TEXT;
ALTER TABLE products ADD COLUMN name_ur TEXT;

DROP TRIGGER IF EXISTS customers_ai;
DROP TRIGGER IF EXISTS customers_ad;
DROP TRIGGER IF EXISTS customers_au;
DROP TABLE IF EXISTS customers_fts;
CREATE VIRTUAL TABLE customers_fts USING fts5(
    name, name_ur, phone, area, content = 'customers', content_rowid = 'rowid',
    tokenize = 'unicode61 remove_diacritics 2'
);
CREATE TRIGGER customers_ai AFTER INSERT ON customers BEGIN
    INSERT INTO customers_fts (rowid, name, name_ur, phone, area)
    VALUES (new.rowid, new.name, new.name_ur, new.phone, new.area);
END;
CREATE TRIGGER customers_ad AFTER DELETE ON customers BEGIN
    INSERT INTO customers_fts (customers_fts, rowid, name, name_ur, phone, area)
    VALUES ('delete', old.rowid, old.name, old.name_ur, old.phone, old.area);
END;
CREATE TRIGGER customers_au AFTER UPDATE OF name, name_ur, phone, area ON customers BEGIN
    INSERT INTO customers_fts (customers_fts, rowid, name, name_ur, phone, area)
    VALUES ('delete', old.rowid, old.name, old.name_ur, old.phone, old.area);
    INSERT INTO customers_fts (rowid, name, name_ur, phone, area)
    VALUES (new.rowid, new.name, new.name_ur, new.phone, new.area);
END;
INSERT INTO customers_fts (customers_fts) VALUES ('rebuild');

DROP TRIGGER IF EXISTS products_ai;
DROP TRIGGER IF EXISTS products_au;
DROP TABLE IF EXISTS products_fts;
CREATE VIRTUAL TABLE products_fts USING fts5(
    name, name_ur, code, category, content = 'products', content_rowid = 'rowid',
    tokenize = 'unicode61 remove_diacritics 2'
);
CREATE TRIGGER products_ai AFTER INSERT ON products BEGIN
    INSERT INTO products_fts (rowid, name, name_ur, code, category)
    VALUES (new.rowid, new.name, new.name_ur, new.code, new.category);
END;
CREATE TRIGGER products_au AFTER UPDATE OF name, name_ur, code, category ON products BEGIN
    INSERT INTO products_fts (products_fts, rowid, name, name_ur, code, category)
    VALUES ('delete', old.rowid, old.name, old.name_ur, old.code, old.category);
    INSERT INTO products_fts (rowid, name, name_ur, code, category)
    VALUES (new.rowid, new.name, new.name_ur, new.code, new.category);
END;
INSERT INTO products_fts (products_fts) VALUES ('rebuild');
";

const CURSOR: &str = "sync_cursor";
const BILL_PREFIX: &str = "bill_prefix";
const BILL_COUNTER: &str = "bill_counter";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomerRow {
    pub id: Uuid,
    pub name: String,
    #[serde(default)]
    pub name_ur: Option<String>,
    pub phone: Option<String>,
    pub area: Option<String>,
    /// Paisa the customer owes (negative = advance/credit).
    pub balance: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductRow {
    pub id: Uuid,
    pub name: String,
    #[serde(default)]
    pub name_ur: Option<String>,
    pub code: Option<String>,
    pub category: Option<String>,
    pub base_unit: String,
    pub retail_price: i64,
    pub wholesale_price: Option<i64>,
    pub cost_price: Option<i64>,
    pub pack_units: Vec<retailos_core::sync::PackUnitData>,
    pub active: bool,
    pub stock: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SupplierRow {
    pub id: Uuid,
    pub name: String,
    pub phone: Option<String>,
    pub code: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatementLine {
    pub id: Uuid,
    pub kind: String,
    pub occurred_at: String,
    /// Paisa; positive = customer owes more.
    pub delta: i64,
    pub running_balance: i64,
    /// False while the event exists only on this device.
    pub synced: bool,
}

/// A bill in the sales list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaleRow {
    pub id: Uuid,
    pub number: String,
    pub occurred_at: String,
    pub customer_id: Option<Uuid>,
    pub customer_name: Option<String>,
    pub walk_in_name: Option<String>,
    /// Bill total after discount (paisa).
    pub total: i64,
    pub discount: i64,
    /// Cash + card received when the bill was made.
    pub paid_at_sale: i64,
    /// Part of the bill put on the customer's account at the sale.
    pub on_account: i64,
    /// What is still unpaid of this bill: the customer's later payments are
    /// applied to their oldest bills first. Display only; the ledger is the
    /// customer's account as a whole.
    pub remaining: i64,
    pub synced: bool,
}

pub use retailos_core::allocation::allocate_oldest_first;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RejectedItem {
    pub idempotency_key: Uuid,
    pub kind: String,
    pub reason: String,
}

pub struct Store {
    conn: Connection,
}

fn kind_of(mutation: &Mutation) -> &'static str {
    match mutation {
        Mutation::CustomerUpsert(_) => "customer_upsert",
        Mutation::Payment(_) => "payment",
        Mutation::InstallmentSale(_) => "installment_sale",
        Mutation::InstallmentPayment(_) => "installment_payment",
        Mutation::Bill(_) => "bill",
        Mutation::Visit(_) => "visit",
        Mutation::SalesReturn(_) => "sales_return",
        Mutation::WriteOff(_) => "write_off",
        Mutation::Expense(_) => "expense",
        Mutation::AgentHandover(_) => "agent_handover",
        Mutation::DayClose(_) => "day_close",
        Mutation::OpeningBalance(_) => "opening_balance",
        Mutation::Order(_) => "order",
        Mutation::ProductUpsert(_) => "product",
        Mutation::SupplierUpsert(_) => "supplier",
        Mutation::Purchase(_) => "purchase",
        Mutation::SupplierPayment(_) => "supplier_payment",
        Mutation::StockAdjustment(_) => "stock_adjustment",
        Mutation::SupplierOpeningBalance(_) => "supplier_opening_balance",
        Mutation::StockMove(_) => "stock_move",
    }
}

fn parse_uuid(value: &str) -> ClientResult<Uuid> {
    Uuid::parse_str(value).map_err(|e| ClientError::Corrupt(format!("bad uuid {value}: {e}")))
}

fn rfc3339(at: OffsetDateTime) -> ClientResult<String> {
    at.format(&Rfc3339)
        .map_err(|e| ClientError::Corrupt(e.to_string()))
}

impl Store {
    pub fn open(path: &Path) -> ClientResult<Self> {
        Self::init(Connection::open(path)?)
    }

    pub fn open_in_memory() -> ClientResult<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> ClientResult<Self> {
        conn.execute_batch(SCHEMA)?;
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version < 2 {
            // v2: catalog, stock, suppliers, customer numbers.
            conn.execute_batch(SCHEMA_V2)?;
            conn.execute_batch("PRAGMA user_version = 2")?;
        }
        if version < 3 {
            // One transaction: a power cut cannot leave search half rebuilt.
            conn.execute_batch(&format!(
                "BEGIN; {SCHEMA_V3} PRAGMA user_version = 3; COMMIT;"
            ))?;
        }
        Ok(Self { conn })
    }

    // -------------------------------------------------------------- meta

    fn get_meta(tx: &Connection, key: &str) -> ClientResult<Option<String>> {
        Ok(tx
            .query_row("SELECT value FROM meta WHERE key = ?1", params![key], |r| {
                r.get(0)
            })
            .optional()?)
    }

    fn set_meta(tx: &Connection, key: &str, value: &str) -> ClientResult<()> {
        tx.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn cursor(&self) -> ClientResult<i64> {
        Ok(Self::get_meta(&self.conn, CURSOR)?
            .and_then(|v| v.parse().ok())
            .unwrap_or(0))
    }

    /// This installation's device id, created on first use.
    pub fn device_id(&self) -> ClientResult<Uuid> {
        if let Some(id) = Self::get_meta(&self.conn, "device_id")? {
            return parse_uuid(&id);
        }
        let id = Uuid::now_v7();
        Self::set_meta(&self.conn, "device_id", &id.to_string())?;
        Ok(id)
    }

    pub fn set_bill_prefix(&self, prefix: &str) -> ClientResult<()> {
        Self::set_meta(&self.conn, BILL_PREFIX, prefix)
    }

    /// Next bill number from this device's range, e.g. `D01-000042`.
    /// The counter is persisted before the number is returned.
    pub fn next_bill_number(&mut self) -> ClientResult<String> {
        let tx = self.conn.transaction()?;
        let prefix = Self::get_meta(&tx, BILL_PREFIX)?
            .ok_or_else(|| ClientError::Invalid("log in once to get a bill number range".into()))?;
        let next = Self::get_meta(&tx, BILL_COUNTER)?
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(0)
            + 1;
        Self::set_meta(&tx, BILL_COUNTER, &next.to_string())?;
        tx.commit()?;
        Ok(format!("{prefix}-{next:06}"))
    }

    // -------------------------------------------------------------- customers

    fn upsert_customer(tx: &Connection, c: &CustomerData) -> ClientResult<()> {
        tx.execute(
            "INSERT INTO customers (id, name, phone, cnic, address, area, assigned_agent_id, code, name_ur)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, nullif(trim(?9), ''))
             ON CONFLICT (id) DO UPDATE SET
                 name = excluded.name, phone = excluded.phone, cnic = excluded.cnic,
                 address = excluded.address, area = excluded.area,
                 assigned_agent_id = excluded.assigned_agent_id, code = excluded.code,
                 -- Absent keeps the saved Urdu name; empty clears it.
                 name_ur = CASE WHEN ?9 IS NULL THEN customers.name_ur ELSE nullif(trim(?9), '') END",
            params![
                c.id.to_string(),
                c.name.trim(),
                c.phone,
                c.cnic,
                c.address,
                c.area,
                c.assigned_agent_id.map(|a| a.to_string()),
                c.code,
                c.name_ur,
            ],
        )?;
        Ok(())
    }

    fn upsert_product(tx: &Connection, p: &ProductData) -> ClientResult<()> {
        tx.execute(
            "INSERT INTO products (id, name, code, category, base_unit, retail_price, wholesale_price,
                                   cost_price, pack_units, active, name_ur)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, nullif(trim(?11), ''))
             ON CONFLICT (id) DO UPDATE SET
                 name = excluded.name, code = excluded.code, category = excluded.category,
                 base_unit = excluded.base_unit, retail_price = excluded.retail_price,
                 wholesale_price = excluded.wholesale_price, cost_price = excluded.cost_price,
                 pack_units = excluded.pack_units, active = excluded.active,
                 name_ur = CASE WHEN ?11 IS NULL THEN products.name_ur ELSE nullif(trim(?11), '') END",
            params![
                p.id.to_string(),
                p.name.trim(),
                p.code,
                p.category,
                p.base_unit,
                p.retail_price,
                p.wholesale_price,
                p.cost_price,
                serde_json::to_string(&p.pack_units)?,
                p.active,
                p.name_ur,
            ],
        )?;
        tx.execute(
            "DELETE FROM product_barcodes WHERE product_id = ?1",
            params![p.id.to_string()],
        )?;
        for barcode in &p.barcodes {
            tx.execute(
                "INSERT INTO product_barcodes (barcode, product_id) VALUES (?1, ?2)
                 ON CONFLICT (barcode) DO UPDATE SET product_id = excluded.product_id",
                params![barcode.trim(), p.id.to_string()],
            )?;
        }
        Ok(())
    }

    fn upsert_supplier(tx: &Connection, s: &SupplierData) -> ClientResult<()> {
        tx.execute(
            "INSERT INTO suppliers (id, name, phone, address, code) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (id) DO UPDATE SET name = excluded.name, phone = excluded.phone,
                 address = excluded.address, code = excluded.code",
            params![s.id.to_string(), s.name.trim(), s.phone, s.address, s.code],
        )?;
        Ok(())
    }

    const PRODUCT_COLUMNS: &str = "p.id, p.name, p.code, p.category, p.base_unit, p.retail_price,
        p.wholesale_price, p.cost_price, p.pack_units, p.active, p.stock, p.name_ur";

    fn product_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<(String, ProductRow)> {
        let units: String = r.get(8)?;
        Ok((
            r.get::<_, String>(0)?,
            ProductRow {
                id: Uuid::nil(),
                name: r.get(1)?,
                name_ur: r.get(11)?,
                code: r.get(2)?,
                category: r.get(3)?,
                base_unit: r.get(4)?,
                retail_price: r.get(5)?,
                wholesale_price: r.get(6)?,
                cost_price: r.get(7)?,
                pack_units: serde_json::from_str(&units).unwrap_or_default(),
                active: r.get(9)?,
                stock: r.get(10)?,
            },
        ))
    }

    fn finish_products(rows: Vec<(String, ProductRow)>) -> ClientResult<Vec<ProductRow>> {
        rows.into_iter()
            .map(|(id, mut p)| {
                p.id = parse_uuid(&id)?;
                Ok(p)
            })
            .collect()
    }

    /// Search active products by name, code or category (prefix per word).
    pub fn search_products(&self, query: &str, limit: u32) -> ClientResult<Vec<ProductRow>> {
        self.find_products(query, None, limit)
    }

    /// Distinct product categories, for filters.
    pub fn product_categories(&self) -> ClientResult<Vec<String>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT DISTINCT category FROM products
              WHERE active AND category IS NOT NULL AND category <> '' ORDER BY category",
        )?;
        Ok(stmt
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?)
    }

    /// Search by name, code or category words, optionally within one category.
    pub fn find_products(
        &self,
        query: &str,
        category: Option<&str>,
        limit: u32,
    ) -> ClientResult<Vec<ProductRow>> {
        let terms: Vec<String> = query
            .split_whitespace()
            .map(|t| {
                t.chars()
                    .filter(|c| c.is_alphanumeric())
                    .collect::<String>()
            })
            .filter(|t| !t.is_empty())
            .map(|t| format!("\"{t}\"*"))
            .collect();
        let rows = if terms.is_empty() {
            let mut stmt = self.conn.prepare_cached(&format!(
                "SELECT {} FROM products p WHERE p.active AND (?2 IS NULL OR p.category = ?2)
                  ORDER BY p.name LIMIT ?1",
                Self::PRODUCT_COLUMNS
            ))?;
            stmt.query_map(params![limit, category], Self::product_from_row)?
                .collect::<Result<Vec<_>, _>>()?
        } else {
            let mut stmt = self.conn.prepare_cached(&format!(
                "SELECT {} FROM products_fts f JOIN products p ON p.rowid = f.rowid
                  WHERE products_fts MATCH ?1 AND p.active AND (?3 IS NULL OR p.category = ?3)
                  ORDER BY rank LIMIT ?2",
                Self::PRODUCT_COLUMNS
            ))?;
            stmt.query_map(
                params![terms.join(" "), limit, category],
                Self::product_from_row,
            )?
            .collect::<Result<Vec<_>, _>>()?
        };
        Self::finish_products(rows)
    }

    /// Exact barcode, then exact item code.
    pub fn product_by_code(&self, code: &str) -> ClientResult<Option<ProductRow>> {
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT {} FROM products p
              WHERE p.id = (SELECT product_id FROM product_barcodes WHERE barcode = ?1)
                 OR p.code = ?1
              ORDER BY (p.id = (SELECT product_id FROM product_barcodes WHERE barcode = ?1)) DESC
              LIMIT 1",
            Self::PRODUCT_COLUMNS
        ))?;
        let rows = stmt
            .query_map(params![code], Self::product_from_row)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self::finish_products(rows)?.into_iter().next())
    }

    pub fn suppliers(&self) -> ClientResult<Vec<SupplierRow>> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT id, name, phone, code FROM suppliers ORDER BY name")?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get(2)?,
                    r.get(3)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        rows.into_iter()
            .map(|(id, name, phone, code)| {
                Ok(SupplierRow {
                    id: parse_uuid(&id)?,
                    name,
                    phone,
                    code,
                })
            })
            .collect()
    }

    fn apply_stock(tx: &Connection, mutation: &Mutation, sign: i64) -> ClientResult<()> {
        for (product, qty) in mutation.stock_effects()? {
            tx.execute(
                "UPDATE products SET stock = stock + ?2 WHERE id = ?1",
                params![product.to_string(), qty * sign],
            )?;
        }
        Ok(())
    }

    pub fn customer(&self, id: Uuid) -> ClientResult<Option<CustomerRow>> {
        let row = self
            .conn
            .query_row(
                "SELECT id, name, phone, area, balance, name_ur FROM customers WHERE id = ?1",
                params![id.to_string()],
                Self::customer_tuple,
            )
            .optional()?;
        match row {
            None => Ok(None),
            Some((id, name, phone, area, balance, name_ur)) => Ok(Some(CustomerRow {
                id: parse_uuid(&id)?,
                name,
                name_ur,
                phone,
                area,
                balance,
            })),
        }
    }

    /// Everything this device keeps about a customer, as an upsert would send
    /// it (fields the server keeps when absent are left out).
    pub fn customer_data(&self, id: Uuid) -> ClientResult<Option<CustomerData>> {
        let row = self
            .conn
            .query_row(
                "SELECT name, phone, cnic, address, area, assigned_agent_id, code, name_ur
                   FROM customers WHERE id = ?1",
                params![id.to_string()],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, Option<String>>(1)?,
                        r.get::<_, Option<String>>(2)?,
                        r.get::<_, Option<String>>(3)?,
                        r.get::<_, Option<String>>(4)?,
                        r.get::<_, Option<String>>(5)?,
                        r.get::<_, Option<String>>(6)?,
                        r.get::<_, Option<String>>(7)?,
                    ))
                },
            )
            .optional()?;
        let Some((name, phone, cnic, address, area, agent, code, name_ur)) = row else {
            return Ok(None);
        };
        Ok(Some(CustomerData {
            id,
            name,
            phone,
            cnic,
            address,
            area,
            assigned_agent_id: agent.as_deref().map(parse_uuid).transpose()?,
            code,
            name_ur,
            ..CustomerData::default()
        }))
    }

    /// Search by name, phone or area (prefix match on each word). An empty
    /// query lists customers by name.
    pub fn search_customers(&self, query: &str, limit: u32) -> ClientResult<Vec<CustomerRow>> {
        let terms: Vec<String> = query
            .split_whitespace()
            .map(|t| {
                t.chars()
                    .filter(|c| c.is_alphanumeric())
                    .collect::<String>()
            })
            .filter(|t| !t.is_empty())
            .map(|t| format!("\"{t}\"*"))
            .collect();
        let rows = if terms.is_empty() {
            let mut stmt = self.conn.prepare_cached(
                "SELECT id, name, phone, area, balance, name_ur FROM customers ORDER BY name LIMIT ?1",
            )?;
            stmt.query_map(params![limit], Self::customer_tuple)?
                .collect::<Result<Vec<_>, _>>()?
        } else {
            let mut stmt = self.conn.prepare_cached(
                "SELECT c.id, c.name, c.phone, c.area, c.balance, c.name_ur
                   FROM customers_fts f JOIN customers c ON c.rowid = f.rowid
                  WHERE customers_fts MATCH ?1
                  ORDER BY rank LIMIT ?2",
            )?;
            stmt.query_map(params![terms.join(" "), limit], Self::customer_tuple)?
                .collect::<Result<Vec<_>, _>>()?
        };
        rows.into_iter()
            .map(|(id, name, phone, area, balance, name_ur)| {
                Ok(CustomerRow {
                    id: parse_uuid(&id)?,
                    name,
                    name_ur,
                    phone,
                    area,
                    balance,
                })
            })
            .collect()
    }

    #[allow(clippy::type_complexity)]
    fn customer_tuple(
        r: &rusqlite::Row<'_>,
    ) -> rusqlite::Result<(
        String,
        String,
        Option<String>,
        Option<String>,
        i64,
        Option<String>,
    )> {
        Ok((
            r.get(0)?,
            r.get(1)?,
            r.get(2)?,
            r.get(3)?,
            r.get(4)?,
            r.get(5)?,
        ))
    }

    // -------------------------------------------------------------- events

    /// Record a money event once; returns false if it was already known.
    fn insert_event(
        tx: &Transaction<'_>,
        mutation: &Mutation,
        occurred_at: OffsetDateTime,
        seq: Option<i64>,
    ) -> ClientResult<bool> {
        let id = mutation.record_id().to_string();
        let customer = match mutation {
            Mutation::InstallmentPayment(p) => tx
                .query_row(
                    "SELECT customer_id FROM plans WHERE id = ?1",
                    params![p.plan_id.to_string()],
                    |r| r.get::<_, String>(0),
                )
                .optional()?,
            other => other.customer_id().map(|c| c.to_string()),
        };
        if let Mutation::InstallmentSale(s) = mutation {
            tx.execute(
                "INSERT OR IGNORE INTO plans (id, customer_id) VALUES (?1, ?2)",
                params![s.plan_id.to_string(), s.customer_id.to_string()],
            )?;
        }
        let delta = mutation.receivable_delta()?.get();
        let inserted = tx.execute(
            "INSERT OR IGNORE INTO events (id, kind, customer_id, delta, occurred_at, mutation, seq)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                id,
                kind_of(mutation),
                customer,
                delta,
                rfc3339(occurred_at)?,
                serde_json::to_string(mutation)?,
                seq,
            ],
        )?;
        if inserted == 0 {
            if let Some(seq) = seq {
                tx.execute(
                    "UPDATE events SET seq = ?2 WHERE id = ?1 AND seq IS NULL",
                    params![id, seq],
                )?;
            }
            return Ok(false);
        }
        if let Some(customer) = customer {
            tx.execute(
                "UPDATE customers SET balance = balance + ?2 WHERE id = ?1",
                params![customer, delta],
            )?;
        }
        Self::apply_stock(tx, mutation, 1)?;
        Ok(true)
    }

    /// Undo a local event the server rejected.
    fn remove_event(tx: &Transaction<'_>, id: Uuid) -> ClientResult<()> {
        let row: Option<(Option<String>, i64, String)> = tx
            .query_row(
                "SELECT customer_id, delta, mutation FROM events WHERE id = ?1 AND seq IS NULL",
                params![id.to_string()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        if let Some((customer, delta, mutation)) = row {
            let mutation: Mutation = serde_json::from_str(&mutation)?;
            Self::apply_stock(tx, &mutation, -1)?;
            if let Some(customer) = customer {
                tx.execute(
                    "UPDATE customers SET balance = balance - ?2 WHERE id = ?1",
                    params![customer, delta],
                )?;
            }
            tx.execute("DELETE FROM events WHERE id = ?1", params![id.to_string()])?;
        }
        Ok(())
    }

    /// Statement for one customer, oldest first, with a running balance.
    pub fn statement(&self, customer: Uuid) -> ClientResult<Vec<StatementLine>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT id, kind, occurred_at, delta, seq FROM events
              WHERE customer_id = ?1 ORDER BY occurred_at, coalesce(seq, 9223372036854775807), id",
        )?;
        let rows = stmt
            .query_map(params![customer.to_string()], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, Option<i64>>(4)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let mut running = Paisa::ZERO;
        rows.into_iter()
            .map(|(id, kind, occurred_at, delta, seq)| {
                running = running.checked_add(Paisa::new(delta))?;
                Ok(StatementLine {
                    id: parse_uuid(&id)?,
                    kind,
                    occurred_at,
                    delta,
                    running_balance: running.get(),
                    synced: seq.is_some(),
                })
            })
            .collect()
    }

    /// Latest bills, newest first. `query` matches the bill number, customer
    /// or walk-in name; `unpaid_only` keeps bills with something still owed.
    pub fn sales(&self, query: &str, unpaid_only: bool, limit: u32) -> ClientResult<Vec<SaleRow>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT e.id, e.occurred_at, e.mutation, e.delta, e.seq, c.name
               FROM events e LEFT JOIN customers c ON c.id = e.customer_id
              WHERE e.kind = 'bill'
              ORDER BY e.occurred_at DESC, coalesce(e.seq, 9223372036854775807) DESC
              LIMIT 5000",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, Option<i64>>(4)?,
                    r.get::<_, Option<String>>(5)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let needle = query.trim().to_lowercase();
        let mut out = Vec::new();
        let mut accounts: std::collections::HashMap<Uuid, std::collections::HashMap<Uuid, i64>> =
            std::collections::HashMap::new();
        for (id, occurred_at, json, delta, seq, customer_name) in rows {
            let Mutation::Bill(bill) = serde_json::from_str::<Mutation>(&json)? else {
                continue;
            };
            let matches = needle.is_empty()
                || bill.number.to_lowercase().contains(&needle)
                || customer_name
                    .as_deref()
                    .is_some_and(|n| n.to_lowercase().contains(&needle))
                || bill
                    .walk_in_name
                    .as_deref()
                    .is_some_and(|n| n.to_lowercase().contains(&needle));
            if !matches {
                continue;
            }
            let id = parse_uuid(&id)?;
            let remaining = match bill.customer_id {
                Some(customer) if delta > 0 => {
                    let account = match accounts.entry(customer) {
                        std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                        std::collections::hash_map::Entry::Vacant(e) => {
                            e.insert(allocate_oldest_first(&self.account_entries(customer)?))
                        }
                    };
                    account.get(&id).copied().unwrap_or(0)
                }
                _ => 0,
            };
            if unpaid_only && remaining == 0 {
                continue;
            }
            let gross = bill.gross()?.get();
            let total = gross
                .checked_sub(bill.discount)
                .ok_or(ClientError::Corrupt("bill amounts".into()))?;
            out.push(SaleRow {
                id,
                number: bill.number.clone(),
                occurred_at,
                customer_id: bill.customer_id,
                customer_name,
                walk_in_name: bill.walk_in_name.clone(),
                total,
                discount: bill.discount,
                paid_at_sale: bill.paid_now.saturating_add(bill.paid_bank),
                on_account: delta.max(0),
                remaining,
                synced: seq.is_some(),
            });
            if out.len() >= limit as usize {
                break;
            }
        }
        Ok(out)
    }

    /// A customer's account entries in date order, for allocation.
    fn account_entries(&self, customer: Uuid) -> ClientResult<Vec<(Uuid, i64)>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT id, delta FROM events WHERE customer_id = ?1
              ORDER BY occurred_at, coalesce(seq, 9223372036854775807), id",
        )?;
        let rows = stmt
            .query_map(params![customer.to_string()], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        rows.into_iter()
            .map(|(id, delta)| Ok((parse_uuid(&id)?, delta)))
            .collect()
    }

    // -------------------------------------------------------------- outbox

    /// Apply a mutation locally and queue it for the server, atomically.
    pub fn record(&mut self, item: &PushItem) -> ClientResult<()> {
        // Validate with the shared rules before touching anything.
        item.mutation.receivable_delta()?;
        let tx = self.conn.transaction()?;
        match &item.mutation {
            Mutation::CustomerUpsert(c) => Self::upsert_customer(&tx, c)?,
            Mutation::ProductUpsert(p) => Self::upsert_product(&tx, p)?,
            Mutation::SupplierUpsert(s) => Self::upsert_supplier(&tx, s)?,
            other => {
                if let Some(customer) = other.customer_id() {
                    let known: bool = tx.query_row(
                        "SELECT EXISTS (SELECT 1 FROM customers WHERE id = ?1)",
                        params![customer.to_string()],
                        |r| r.get(0),
                    )?;
                    if !known {
                        return Err(ClientError::Invalid("unknown customer".into()));
                    }
                }
                Self::insert_event(&tx, other, item.occurred_at, None)?;
            }
        }
        tx.execute(
            "INSERT INTO outbox (idempotency_key, item) VALUES (?1, ?2)",
            params![
                item.idempotency_key.to_string(),
                serde_json::to_string(item)?
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn pending(&self, limit: usize) -> ClientResult<Vec<PushItem>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT item FROM outbox WHERE status = 'pending' ORDER BY n LIMIT ?1",
        )?;
        let items = stmt
            .query_map(params![i64::try_from(limit).unwrap_or(i64::MAX)], |r| {
                r.get::<_, String>(0)
            })?
            .collect::<Result<Vec<_>, _>>()?;
        items
            .iter()
            .map(|json| serde_json::from_str(json).map_err(ClientError::from))
            .collect()
    }

    pub fn pending_count(&self) -> ClientResult<i64> {
        Ok(self.conn.query_row(
            "SELECT count(*) FROM outbox WHERE status = 'pending'",
            [],
            |r| r.get(0),
        )?)
    }

    /// Apply the server's verdicts for a pushed batch.
    pub fn apply_push_results(
        &mut self,
        items: &[PushItem],
        results: &[PushResult],
    ) -> ClientResult<()> {
        let tx = self.conn.transaction()?;
        for result in results {
            let key = result.idempotency_key.to_string();
            match result.status {
                ItemStatus::Applied | ItemStatus::Duplicate => {
                    tx.execute(
                        "DELETE FROM outbox WHERE idempotency_key = ?1",
                        params![key],
                    )?;
                }
                ItemStatus::Rejected => {
                    if let Some(item) = items
                        .iter()
                        .find(|i| i.idempotency_key == result.idempotency_key)
                        && !matches!(
                            item.mutation,
                            Mutation::CustomerUpsert(_)
                                | Mutation::ProductUpsert(_)
                                | Mutation::SupplierUpsert(_)
                        )
                    {
                        Self::remove_event(&tx, item.mutation.record_id())?;
                    }
                    tx.execute(
                        "UPDATE outbox SET status = 'rejected', reason = ?2 WHERE idempotency_key = ?1",
                        params![key, result.reason.clone().unwrap_or_default()],
                    )?;
                }
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn rejected(&self) -> ClientResult<Vec<RejectedItem>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT idempotency_key, item, coalesce(reason, '') FROM outbox WHERE status = 'rejected' ORDER BY n",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        rows.into_iter()
            .map(|(key, item, reason)| {
                let item: PushItem = serde_json::from_str(&item)?;
                Ok(RejectedItem {
                    idempotency_key: parse_uuid(&key)?,
                    kind: kind_of(&item.mutation).to_owned(),
                    reason,
                })
            })
            .collect()
    }

    // -------------------------------------------------------------- pull

    /// Apply pulled changes in order and advance the cursor, atomically.
    pub fn apply_changes(&mut self, changes: &[Change]) -> ClientResult<()> {
        let tx = self.conn.transaction()?;
        let mut cursor = Self::get_meta(&tx, CURSOR)?
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(0);
        for change in changes {
            if change.seq <= cursor {
                continue;
            }
            let mutation: Mutation = serde_json::from_value(change.payload.clone())?;
            match &mutation {
                Mutation::CustomerUpsert(c) => Self::upsert_customer(&tx, c)?,
                Mutation::ProductUpsert(p) => Self::upsert_product(&tx, p)?,
                Mutation::SupplierUpsert(s) => Self::upsert_supplier(&tx, s)?,
                other => {
                    Self::insert_event(&tx, other, change.created_at, Some(change.seq))?;
                }
            }
            cursor = change.seq;
        }
        Self::set_meta(&tx, CURSOR, &cursor.to_string())?;
        tx.commit()?;
        Ok(())
    }

    /// A bill known on this device, with its customer's name.
    pub fn bill(
        &self,
        bill_id: Uuid,
    ) -> ClientResult<Option<(retailos_core::sync::BillData, Option<String>)>> {
        let row: Option<String> = self
            .conn
            .query_row(
                "SELECT mutation FROM events WHERE id = ?1 AND kind = 'bill'",
                params![bill_id.to_string()],
                |r| r.get(0),
            )
            .optional()?;
        let Some(json) = row else {
            return Ok(None);
        };
        let Mutation::Bill(bill) = serde_json::from_str::<Mutation>(&json)? else {
            return Err(ClientError::Corrupt("event kind does not match".into()));
        };
        let name = match bill.customer_id {
            Some(c) => self.customer(c)?.map(|c| c.name),
            None => None,
        };
        Ok(Some((bill, name)))
    }

    /// Record one more print of a receipt; returns how many times it had
    /// been printed before (0 = original, more = duplicate).
    pub fn count_print(&self, id: Uuid) -> ClientResult<u32> {
        let key = format!("printed:{id}");
        let before = Self::get_meta(&self.conn, &key)?
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(0);
        Self::set_meta(&self.conn, &key, &(before + 1).to_string())?;
        Ok(before)
    }

    pub fn get_setting(&self, key: &str) -> ClientResult<Option<String>> {
        Self::get_meta(&self.conn, &format!("setting:{key}"))
    }

    pub fn set_setting(&self, key: &str, value: &str) -> ClientResult<()> {
        Self::set_meta(&self.conn, &format!("setting:{key}"), value)
    }

    /// For tests and benchmarks: bulk insert confirmed customers.
    pub fn import_customers(&mut self, customers: &[CustomerData]) -> ClientResult<()> {
        let tx = self.conn.transaction()?;
        for c in customers {
            Self::upsert_customer(&tx, c)?;
        }
        tx.commit()?;
        Ok(())
    }
}
