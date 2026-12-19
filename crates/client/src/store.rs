//! Local SQLite store: customers, money events, outbox and sync cursor.
//!
//! Every write that must reach the server goes into `outbox` in the same
//! SQLite transaction as its local effect, so a crash or power cut never
//! leaves one without the other.

use std::path::Path;

use npi_core::Paisa;
use npi_core::sync::{Change, CustomerData, ItemStatus, Mutation, PushItem, PushResult};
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

const CURSOR: &str = "sync_cursor";
const BILL_PREFIX: &str = "bill_prefix";
const BILL_COUNTER: &str = "bill_counter";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomerRow {
    pub id: Uuid,
    pub name: String,
    pub phone: Option<String>,
    pub area: Option<String>,
    /// Paisa the customer owes (negative = advance/credit).
    pub balance: i64,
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
            "INSERT INTO customers (id, name, phone, cnic, address, area, assigned_agent_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT (id) DO UPDATE SET
                 name = excluded.name, phone = excluded.phone, cnic = excluded.cnic,
                 address = excluded.address, area = excluded.area,
                 assigned_agent_id = excluded.assigned_agent_id",
            params![
                c.id.to_string(),
                c.name.trim(),
                c.phone,
                c.cnic,
                c.address,
                c.area,
                c.assigned_agent_id.map(|a| a.to_string()),
            ],
        )?;
        Ok(())
    }

    pub fn customer(&self, id: Uuid) -> ClientResult<Option<CustomerRow>> {
        let row = self
            .conn
            .query_row(
                "SELECT id, name, phone, area, balance FROM customers WHERE id = ?1",
                params![id.to_string()],
                Self::customer_tuple,
            )
            .optional()?;
        match row {
            None => Ok(None),
            Some((id, name, phone, area, balance)) => Ok(Some(CustomerRow {
                id: parse_uuid(&id)?,
                name,
                phone,
                area,
                balance,
            })),
        }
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
                "SELECT id, name, phone, area, balance FROM customers ORDER BY name LIMIT ?1",
            )?;
            stmt.query_map(params![limit], Self::customer_tuple)?
                .collect::<Result<Vec<_>, _>>()?
        } else {
            let mut stmt = self.conn.prepare_cached(
                "SELECT c.id, c.name, c.phone, c.area, c.balance
                   FROM customers_fts f JOIN customers c ON c.rowid = f.rowid
                  WHERE customers_fts MATCH ?1
                  ORDER BY rank LIMIT ?2",
            )?;
            stmt.query_map(params![terms.join(" "), limit], Self::customer_tuple)?
                .collect::<Result<Vec<_>, _>>()?
        };
        rows.into_iter()
            .map(|(id, name, phone, area, balance)| {
                Ok(CustomerRow {
                    id: parse_uuid(&id)?,
                    name,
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
    ) -> rusqlite::Result<(String, String, Option<String>, Option<String>, i64)> {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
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
        Ok(true)
    }

    /// Undo a local event the server rejected.
    fn remove_event(tx: &Transaction<'_>, id: Uuid) -> ClientResult<()> {
        let row: Option<(Option<String>, i64)> = tx
            .query_row(
                "SELECT customer_id, delta FROM events WHERE id = ?1 AND seq IS NULL",
                params![id.to_string()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        if let Some((customer, delta)) = row {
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

    // -------------------------------------------------------------- outbox

    /// Apply a mutation locally and queue it for the server, atomically.
    pub fn record(&mut self, item: &PushItem) -> ClientResult<()> {
        // Validate with the shared rules before touching anything.
        item.mutation.receivable_delta()?;
        let tx = self.conn.transaction()?;
        match &item.mutation {
            Mutation::CustomerUpsert(c) => Self::upsert_customer(&tx, c)?,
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
                        && !matches!(item.mutation, Mutation::CustomerUpsert(_))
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
    ) -> ClientResult<Option<(npi_core::sync::BillData, Option<String>)>> {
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
