//! Sync protocol: push mutations, pull ordered changes, WebSocket hints.
//! Protocol and conflict rules: `docs/SYNC.md`.

use axum::Json;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::response::Response;
use retailos_core::Paisa;
use retailos_core::ledger::Account;
use retailos_core::money::Bps;
use retailos_core::posting::{self, Till};
use retailos_core::schedule::{Markup, PlanTerms};
use serde::Deserialize;
use sqlx::{Acquire, PgConnection};
use time::OffsetDateTime;
use tokio::sync::broadcast;
use uuid::Uuid;

use crate::auth::{AuthUser, Role};
use crate::error::{ApiError, ApiResult};
use crate::installments::{self, NewPlan, PlanError};
use crate::ledger::{EntryMeta, InsertError, insert_entry};
use crate::{AppState, ChangeHint};

pub use retailos_core::sync::*;

const STAFF: &[Role] = &[Role::Owner, Role::Manager, Role::Cashier];

// ------------------------------------------------------------------ push

#[derive(Debug, thiserror::Error)]
enum ItemError {
    #[error("{0}")]
    Rejected(String),
    #[error(transparent)]
    Db(#[from] sqlx::Error),
}

impl From<PlanError> for ItemError {
    fn from(err: PlanError) -> Self {
        match err {
            PlanError::Db(e) | PlanError::Insert(InsertError::Db(e)) => ItemError::Db(e),
            other => ItemError::Rejected(other.to_string()),
        }
    }
}

impl From<InsertError> for ItemError {
    fn from(err: InsertError) -> Self {
        match err {
            InsertError::Db(e) => ItemError::Db(e),
            other => ItemError::Rejected(other.to_string()),
        }
    }
}

fn reject(message: impl Into<String>) -> ItemError {
    ItemError::Rejected(message.into())
}

fn require(auth: &AuthUser, roles: &[Role]) -> Result<(), ItemError> {
    if roles.contains(&auth.role) {
        Ok(())
    } else {
        Err(reject(format!(
            "role {} may not do this",
            auth.role.as_str()
        )))
    }
}

/// Where received money goes: bank payments to the bank account, cash to
/// the agent's hand or the shop drawer.
fn till_for(auth: &AuthUser, method: PaymentMethod) -> Till {
    match (method, auth.role) {
        (PaymentMethod::Bank, _) => Till::Bank,
        (PaymentMethod::Cash, Role::Agent) => Till::Agent(auth.user_id),
        (PaymentMethod::Cash, _) => Till::Shop,
    }
}

/// Write stock movements for a mutation's stock effects.
async fn record_stock(
    conn: &mut PgConnection,
    auth: &AuthUser,
    mutation: &Mutation,
    kind: &str,
    occurred_at: OffsetDateTime,
    reason: Option<&str>,
) -> Result<(), ItemError> {
    record_stock_with(
        conn,
        auth,
        mutation,
        kind,
        occurred_at,
        reason,
        None,
        None,
        None,
    )
    .await
}

/// Name of the person acting (staff name, or "customer" for the customer app).
fn channel_label(role: Role) -> &'static str {
    if role == Role::Website {
        "website"
    } else {
        "customer app"
    }
}

async fn actor_name(conn: &mut PgConnection, auth: &AuthUser) -> sqlx::Result<String> {
    if matches!(auth.role, Role::Customer | Role::Website) {
        return Ok(channel_label(auth.role).into());
    }
    let name: Option<String> = sqlx::query_scalar("SELECT name FROM users WHERE id = $1")
        .bind(auth.user_id)
        .fetch_optional(conn)
        .await?;
    Ok(name.unwrap_or_else(|| "staff".into()))
}

#[allow(clippy::too_many_arguments)]
async fn record_stock_with(
    conn: &mut PgConnection,
    auth: &AuthUser,
    mutation: &Mutation,
    kind: &str,
    occurred_at: OffsetDateTime,
    reason: Option<&str>,
    party: Option<&str>,
    reference: Option<&str>,
    location: Option<&str>,
) -> Result<(), ItemError> {
    let effects = mutation
        .stock_effects()
        .map_err(|e| reject(e.to_string()))?;
    for (product, quantity) in effects {
        sqlx::query(
            "INSERT INTO stock_movements (tenant_id, product_id, quantity, kind, source_id, reason,
                                          occurred_at, created_by, party, reference, location)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
        )
        .bind(auth.tenant_id)
        .bind(product)
        .bind(quantity)
        .bind(kind)
        .bind(mutation.record_id())
        .bind(reason)
        .bind(occurred_at)
        .bind(auth.user_id)
        .bind(party)
        .bind(reference)
        .bind(location)
        .execute(&mut *conn)
        .await?;
        if quantity < 0 {
            low_stock_alert(conn, auth, product, quantity, mutation.record_id()).await?;
        }
    }
    Ok(())
}

/// Tell the shop's `low_stock` recipients when stock going out takes a
/// product down to its reorder level (only on the crossing, not every sale).
async fn low_stock_alert(
    conn: &mut PgConnection,
    auth: &AuthUser,
    product: Uuid,
    quantity: i64,
    source: Uuid,
) -> sqlx::Result<()> {
    let row: Option<(String, i64, i64, String)> = sqlx::query_as(
        "SELECT p.name, coalesce(b.quantity, 0), p.reorder_level, p.base_unit
           FROM products p LEFT JOIN stock_balances b ON b.product_id = p.id
          WHERE p.id = $1",
    )
    .bind(product)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((name, stock, level, unit)) = row else {
        return Ok(());
    };
    let before = stock.saturating_sub(quantity);
    if level > 0 && stock <= level && before > level {
        crate::notify::enqueue_for_event(
            conn,
            auth.tenant_id,
            Uuid::new_v5(&product, source.as_bytes()),
            "low_stock",
            "low_stock",
            &[name, format!("{stock} {unit}"), format!("{level} {unit}")],
        )
        .await?;
    }
    Ok(())
}

fn positive(amount: i64) -> Result<Paisa, ItemError> {
    if amount <= 0 {
        Err(reject("amount must be greater than zero"))
    } else if amount > MAX_AMOUNT {
        Err(reject("amount is more than Rs 1,000,000,000"))
    } else {
        Ok(Paisa::new(amount))
    }
}

async fn next_seq(conn: &mut PgConnection, tenant_id: Uuid) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "INSERT INTO tenant_counters (tenant_id, change_seq) VALUES ($1, 1)
         ON CONFLICT (tenant_id) DO UPDATE SET change_seq = tenant_counters.change_seq + 1
         RETURNING change_seq",
    )
    .bind(tenant_id)
    .fetch_one(conn)
    .await
}

pub async fn latest_seq(conn: &mut PgConnection, tenant_id: Uuid) -> sqlx::Result<i64> {
    let seq: Option<i64> =
        sqlx::query_scalar("SELECT change_seq FROM tenant_counters WHERE tenant_id = $1")
            .bind(tenant_id)
            .fetch_optional(conn)
            .await?;
    Ok(seq.unwrap_or(0))
}

/// What an applied mutation changed, for the change log.
struct Applied {
    entity: &'static str,
    entity_id: Uuid,
    op: &'static str,
    /// Customer the change concerns; agents only pull their own customers.
    customer_id: Option<Uuid>,
}

/// Highest discount a cashier may give without approval (2%).
const MANAGERS: &[Role] = &[Role::Owner, Role::Manager];

/// Highest discount a cashier may give without a manager (shop setting,
/// default 2%).
async fn cashier_discount_limit(conn: &mut PgConnection) -> sqlx::Result<Bps> {
    let bps: Option<i32> = sqlx::query_scalar("SELECT cashier_discount_bps FROM tenant_settings")
        .fetch_optional(&mut *conn)
        .await?;
    Ok(Bps(bps.and_then(|b| u32::try_from(b).ok()).unwrap_or(200)))
}

async fn account_balance(
    conn: &mut PgConnection,
    auth: &AuthUser,
    account: Account,
) -> Result<Paisa, ItemError> {
    Ok(Paisa::new(
        crate::ledger::balance(conn, auth.tenant_id, account).await?,
    ))
}

/// Agents may only touch customers assigned to them.
async fn check_customer(
    conn: &mut PgConnection,
    auth: &AuthUser,
    id: Uuid,
) -> Result<(), ItemError> {
    let assigned: Option<Option<Uuid>> =
        sqlx::query_scalar("SELECT assigned_agent_id FROM customers WHERE id = $1")
            .bind(id)
            .fetch_optional(&mut *conn)
            .await?;
    if auth.role == Role::Customer && id != auth.user_id {
        return Err(reject("customer not found"));
    }
    match assigned {
        None => Err(reject("customer not found")),
        Some(agent) if auth.role == Role::Agent && agent != Some(auth.user_id) => {
            Err(reject("customer is not assigned to this agent"))
        }
        Some(_) => Ok(()),
    }
}

async fn apply(
    conn: &mut PgConnection,
    auth: &AuthUser,
    item: &PushItem,
) -> Result<Applied, ItemError> {
    let meta = EntryMeta {
        tenant_id: auth.tenant_id,
        idempotency_key: item.idempotency_key,
        occurred_at: item.occurred_at,
        created_by: Some(auth.user_id),
        device_id: Some(auth.device_id),
        memo: None,
    };
    // Customers may only place orders for themselves; nothing that moves money.
    if auth.role == Role::Customer && !matches!(item.mutation, Mutation::Order(_)) {
        return Err(reject("not allowed from the customer app"));
    }
    // The shop website may add customers and place orders, nothing else.
    if auth.role == Role::Website
        && !matches!(
            item.mutation,
            Mutation::Order(_) | Mutation::CustomerUpsert(_)
        )
    {
        return Err(reject("not allowed from the website"));
    }
    match &item.mutation {
        Mutation::CustomerUpsert(c) => {
            if auth.role == Role::Website {
                // New customers only: the website never edits existing ones.
                let exists: bool =
                    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM customers WHERE id = $1)")
                        .bind(c.id)
                        .fetch_one(&mut *conn)
                        .await?;
                if exists {
                    return Err(reject("the website may only add new customers"));
                }
            } else {
                require(auth, STAFF)?;
            }
            if !retailos_core::sync::valid_urdu_name(c.name_ur.as_deref()) {
                return Err(reject("Urdu name is too long"));
            }
            sqlx::query(
                "INSERT INTO customers (id, tenant_id, name, phone, cnic, address, area, assigned_agent_id,
                                        code, phone2, city, allow_credit, recovery_frequency,
                                        recovery_amount, recovery_anchor, marketing_opt_in, name_ur)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, coalesce($12, true),
                         $13, $14, $15, coalesce($16, false), nullif(btrim($17), ''))
                 ON CONFLICT (id) DO UPDATE SET
                     name = EXCLUDED.name, phone = EXCLUDED.phone, cnic = EXCLUDED.cnic,
                     address = EXCLUDED.address, area = EXCLUDED.area,
                     assigned_agent_id = EXCLUDED.assigned_agent_id,
                     -- Fields older clients do not send are kept, not cleared.
                     code = coalesce($9, customers.code),
                     phone2 = coalesce($10, customers.phone2),
                     city = coalesce($11, customers.city),
                     allow_credit = coalesce($12, customers.allow_credit),
                     recovery_frequency = CASE WHEN $13::text IS NULL AND $14::bigint IS NULL
                                               THEN customers.recovery_frequency ELSE $13 END,
                     recovery_amount = CASE WHEN $13::text IS NULL AND $14::bigint IS NULL
                                            THEN customers.recovery_amount ELSE $14 END,
                     recovery_anchor = coalesce($15, customers.recovery_anchor),
                     marketing_opt_in = coalesce($16, customers.marketing_opt_in),
                     -- Absent keeps the saved Urdu name; empty clears it.
                     name_ur = CASE WHEN $17::text IS NULL THEN customers.name_ur
                                    ELSE nullif(btrim($17), '') END,
                     updated_at = now()",
            )
            .bind(c.id)
            .bind(auth.tenant_id)
            .bind(c.name.trim())
            .bind(c.phone.as_deref().and_then(clean_phone))
            .bind(c.cnic.as_deref())
            .bind(c.address.as_deref())
            .bind(c.area.as_deref())
            .bind(c.assigned_agent_id)
            .bind(c.code.as_deref().map(str::trim).filter(|v| !v.is_empty()))
            .bind(c.phone2.as_deref().and_then(clean_phone))
            .bind(c.city.as_deref().map(str::trim).filter(|v| !v.is_empty()))
            .bind(c.allow_credit)
            .bind(c.recovery_frequency.map(crate::installments::frequency_name))
            .bind(c.recovery_amount)
            .bind(c.recovery_anchor)
            .bind(c.marketing_opt_in)
            .bind(c.name_ur.as_deref())
            .execute(&mut *conn)
            .await?;
            Ok(Applied {
                entity: "customer",
                entity_id: c.id,
                op: "upsert",
                customer_id: Some(c.id),
            })
        }
        Mutation::Payment(p) => {
            check_customer(conn, auth, p.customer_id).await?;
            let entry = posting::payment(
                p.payment_id,
                p.customer_id,
                positive(p.amount)?,
                till_for(auth, p.method),
            )
            .map_err(|e| reject(e.to_string()))?;
            insert_entry(conn, &entry, &meta).await?;
            payment_messages(
                conn,
                auth,
                p.payment_id,
                p.customer_id,
                Paisa::new(p.amount),
                p.method,
            )
            .await?;
            Ok(Applied {
                entity: "journal_entry",
                entity_id: p.payment_id,
                op: "insert",
                customer_id: Some(p.customer_id),
            })
        }
        Mutation::InstallmentSale(s) => {
            require(auth, STAFF)?;
            check_customer(conn, auth, s.customer_id).await?;
            let markup = match s.markup {
                MarkupData::Percent(bps) => Markup::Percent(Bps(bps)),
                MarkupData::Fixed(amount) => Markup::Fixed(Paisa::new(amount)),
            };
            let plan = NewPlan {
                plan_id: s.plan_id,
                sale_entry_id: s.sale_entry_id,
                customer_id: s.customer_id,
                terms: PlanTerms {
                    cash_price: Paisa::new(s.cash_price),
                    markup,
                    advance: Paisa::new(s.advance),
                },
                installments: s.installments,
                frequency: s.frequency,
                first_due: s.first_due,
            };
            installments::create_plan(conn, &plan, &meta).await?;
            Ok(Applied {
                entity: "installment_plan",
                entity_id: s.plan_id,
                op: "insert",
                customer_id: Some(s.customer_id),
            })
        }
        Mutation::InstallmentPayment(p) => {
            let customer: Option<Uuid> =
                sqlx::query_scalar("SELECT customer_id FROM installment_plans WHERE id = $1")
                    .bind(p.plan_id)
                    .fetch_optional(&mut *conn)
                    .await?;
            let customer = customer.ok_or_else(|| reject("installment plan not found"))?;
            check_customer(conn, auth, customer).await?;
            installments::record_payment(
                conn,
                p.plan_id,
                p.payment_id,
                positive(p.amount)?,
                till_for(auth, p.method),
                &meta,
            )
            .await?;
            payment_messages(
                conn,
                auth,
                p.payment_id,
                customer,
                Paisa::new(p.amount),
                p.method,
            )
            .await?;
            Ok(Applied {
                entity: "journal_entry",
                entity_id: p.payment_id,
                op: "insert",
                customer_id: Some(customer),
            })
        }
        Mutation::Order(o) => {
            o.validate().map_err(|e| reject(e.to_string()))?;
            check_customer(conn, auth, o.customer_id).await?;
            place_order(conn, auth, o).await?;
            Ok(Applied {
                entity: "order",
                entity_id: o.order_id,
                op: "insert",
                customer_id: Some(o.customer_id),
            })
        }
        Mutation::Visit(v) => {
            v.validate().map_err(|e| reject(e.to_string()))?;
            check_customer(conn, auth, v.customer_id).await?;
            sqlx::query(
                "INSERT INTO visits (id, tenant_id, customer_id, agent_id, outcome, promise_date,
                                     promise_amount, note, latitude_e6, longitude_e6, accuracy_m,
                                     occurred_at, device_id)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
            )
            .bind(v.visit_id)
            .bind(auth.tenant_id)
            .bind(v.customer_id)
            .bind(auth.user_id)
            .bind(v.outcome.as_str())
            .bind(v.promise_date)
            .bind(v.promise_amount)
            .bind(v.note.as_deref().map(str::trim))
            .bind(v.latitude_e6)
            .bind(v.longitude_e6)
            .bind(v.accuracy_m.map(i64::from))
            .bind(item.occurred_at)
            .bind(auth.device_id)
            .execute(&mut *conn)
            .await?;
            Ok(Applied {
                entity: "visit",
                entity_id: v.visit_id,
                op: "insert",
                customer_id: Some(v.customer_id),
            })
        }
        Mutation::OpeningBalance(o) => {
            require(auth, &[Role::Owner]).map_err(|_| reject("opening balances need the owner"))?;
            check_customer(conn, auth, o.customer_id).await?;
            item.mutation
                .receivable_delta()
                .map_err(|e| reject(e.to_string()))?;
            let entry = posting::opening_balance(o.entry_id, o.customer_id, Paisa::new(o.amount))
                .map_err(|e| reject(e.to_string()))?;
            insert_entry(conn, &entry, &meta).await?;
            Ok(Applied {
                entity: "journal_entry",
                entity_id: o.entry_id,
                op: "insert",
                customer_id: Some(o.customer_id),
            })
        }
        Mutation::ProductUpsert(p) => {
            require(auth, MANAGERS)
                .map_err(|_| reject("products are managed by a manager or owner"))?;
            p.validate().map_err(|e| reject(e.to_string()))?;
            sqlx::query(
                "INSERT INTO products (id, tenant_id, name, sku, category, base_unit, retail_price,
                                       wholesale_price, cost_price, active, reorder_level, name_ur)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, coalesce($11, 0), nullif(btrim($12), ''))
                 ON CONFLICT (id) DO UPDATE SET
                     name = EXCLUDED.name, sku = EXCLUDED.sku, category = EXCLUDED.category,
                     base_unit = EXCLUDED.base_unit, retail_price = EXCLUDED.retail_price,
                     wholesale_price = EXCLUDED.wholesale_price, cost_price = EXCLUDED.cost_price,
                     active = EXCLUDED.active,
                     reorder_level = coalesce($11, products.reorder_level),
                     name_ur = CASE WHEN $12::text IS NULL THEN products.name_ur
                                    ELSE nullif(btrim($12), '') END,
                     updated_at = now()",
            )
            .bind(p.id)
            .bind(auth.tenant_id)
            .bind(p.name.trim())
            .bind(p.code.as_deref().map(str::trim).filter(|c| !c.is_empty()))
            .bind(
                p.category
                    .as_deref()
                    .map(str::trim)
                    .filter(|c| !c.is_empty()),
            )
            .bind(p.base_unit.trim())
            .bind(p.retail_price)
            .bind(p.wholesale_price)
            .bind(p.cost_price)
            .bind(p.active)
            .bind(p.reorder_level)
            .bind(p.name_ur.as_deref())
            .execute(&mut *conn)
            .await?;
            sqlx::query("DELETE FROM product_barcodes WHERE product_id = $1")
                .bind(p.id)
                .execute(&mut *conn)
                .await?;
            for barcode in &p.barcodes {
                sqlx::query(
                    "INSERT INTO product_barcodes (tenant_id, barcode, product_id) VALUES ($1, $2, $3)",
                )
                .bind(auth.tenant_id)
                .bind(barcode.trim())
                .bind(p.id)
                .execute(&mut *conn)
                .await?;
            }
            sqlx::query("DELETE FROM product_units WHERE product_id = $1")
                .bind(p.id)
                .execute(&mut *conn)
                .await?;
            for unit in &p.pack_units {
                sqlx::query(
                    "INSERT INTO product_units (id, tenant_id, product_id, name, factor, price)
                     VALUES ($1, $2, $3, $4, $5, $6)",
                )
                .bind(Uuid::now_v7())
                .bind(auth.tenant_id)
                .bind(p.id)
                .bind(unit.name.trim())
                .bind(i32::try_from(unit.factor).map_err(|_| reject("pack too large"))?)
                .bind(unit.price)
                .execute(&mut *conn)
                .await?;
            }
            Ok(Applied {
                entity: "product",
                entity_id: p.id,
                op: "upsert",
                customer_id: None,
            })
        }
        Mutation::SupplierUpsert(sup) => {
            require(auth, STAFF)?;
            item.mutation
                .receivable_delta()
                .map_err(|e| reject(e.to_string()))?;
            sqlx::query(
                "INSERT INTO suppliers (id, tenant_id, name, phone, address, code)
                 VALUES ($1, $2, $3, $4, $5, $6)
                 ON CONFLICT (id) DO UPDATE SET name = EXCLUDED.name, phone = EXCLUDED.phone,
                     address = EXCLUDED.address, code = EXCLUDED.code, updated_at = now()",
            )
            .bind(sup.id)
            .bind(auth.tenant_id)
            .bind(sup.name.trim())
            .bind(sup.phone.as_deref().and_then(clean_phone))
            .bind(sup.address.as_deref())
            .bind(sup.code.as_deref())
            .execute(&mut *conn)
            .await?;
            Ok(Applied {
                entity: "supplier",
                entity_id: sup.id,
                op: "upsert",
                customer_id: None,
            })
        }
        Mutation::Purchase(pur) => {
            require(auth, MANAGERS)
                .map_err(|_| reject("purchases are recorded by a manager or owner"))?;
            item.mutation
                .receivable_delta()
                .map_err(|e| reject(e.to_string()))?;
            let total = pur.total().map_err(|e| reject(e.to_string()))?;
            let entry = posting::purchase(
                pur.purchase_id,
                pur.supplier_id,
                total,
                Paisa::new(pur.paid_cash),
                Paisa::new(pur.paid_bank),
            )
            .map_err(|e| reject(e.to_string()))?;
            let memo = pur
                .invoice_no
                .as_deref()
                .map(|n| format!("Supplier invoice {n}"));
            insert_entry(conn, &entry, &EntryMeta { memo, ..meta }).await?;
            sqlx::query(
                "INSERT INTO purchases (id, tenant_id, supplier_id, invoice_no, total, paid_cash, paid_bank, created_by)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            )
            .bind(pur.purchase_id)
            .bind(auth.tenant_id)
            .bind(pur.supplier_id)
            .bind(pur.invoice_no.as_deref().map(str::trim))
            .bind(total.get())
            .bind(pur.paid_cash)
            .bind(pur.paid_bank)
            .bind(auth.user_id)
            .execute(&mut *conn)
            .await?;
            for (i, line) in pur.lines.iter().enumerate() {
                sqlx::query(
                    "INSERT INTO purchase_lines (tenant_id, purchase_id, line_no, product_id, quantity,
                                                 unit_factor, unit_cost)
                     VALUES ($1, $2, $3, $4, $5, $6, $7)",
                )
                .bind(auth.tenant_id)
                .bind(pur.purchase_id)
                .bind(i32::try_from(i + 1).map_err(|_| reject("too many lines"))?)
                .bind(line.product_id)
                .bind(line.quantity)
                .bind(i32::try_from(line.unit_factor).map_err(|_| reject("pack too large"))?)
                .bind(line.unit_cost)
                .execute(&mut *conn)
                .await?;
            }
            record_stock(
                conn,
                auth,
                &item.mutation,
                "purchase",
                item.occurred_at,
                None,
            )
            .await?;
            Ok(Applied {
                entity: "purchase",
                entity_id: pur.purchase_id,
                op: "insert",
                customer_id: None,
            })
        }
        Mutation::SupplierPayment(sp) => {
            require(auth, MANAGERS)
                .map_err(|_| reject("supplier payments are made by a manager or owner"))?;
            item.mutation
                .receivable_delta()
                .map_err(|e| reject(e.to_string()))?;
            let entry = posting::supplier_payment(
                sp.payment_id,
                sp.supplier_id,
                Paisa::new(sp.amount),
                sp.method == PaymentMethod::Bank,
            )
            .map_err(|e| reject(e.to_string()))?;
            insert_entry(conn, &entry, &meta).await?;
            Ok(Applied {
                entity: "journal_entry",
                entity_id: sp.payment_id,
                op: "insert",
                customer_id: None,
            })
        }
        Mutation::SupplierOpeningBalance(o) => {
            require(auth, &[Role::Owner]).map_err(|_| reject("opening balances need the owner"))?;
            item.mutation
                .receivable_delta()
                .map_err(|e| reject(e.to_string()))?;
            let entry =
                posting::supplier_opening_balance(o.entry_id, o.supplier_id, Paisa::new(o.amount))
                    .map_err(|e| reject(e.to_string()))?;
            insert_entry(conn, &entry, &meta).await?;
            Ok(Applied {
                entity: "journal_entry",
                entity_id: o.entry_id,
                op: "insert",
                customer_id: None,
            })
        }
        Mutation::StockMove(mv) => {
            require(auth, STAFF)?;
            item.mutation
                .receivable_delta()
                .map_err(|e| reject(e.to_string()))?;
            let kind = match mv.direction {
                StockDirection::In => "stock_in",
                StockDirection::Out => "stock_out",
            };
            let clean = |v: &Option<String>| {
                v.as_deref()
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .map(str::to_owned)
            };
            let (party, reference, note) =
                (clean(&mv.party), clean(&mv.reference), clean(&mv.note));
            record_stock_with(
                conn,
                auth,
                &item.mutation,
                kind,
                item.occurred_at,
                note.as_deref(),
                party.as_deref(),
                reference.as_deref(),
                mv.location.as_deref().map(str::trim),
            )
            .await?;
            Ok(Applied {
                entity: "stock_move",
                entity_id: mv.move_id,
                op: "insert",
                customer_id: None,
            })
        }
        Mutation::StockAdjustment(adj) => {
            require(auth, MANAGERS)
                .map_err(|_| reject("stock adjustments need a manager or owner"))?;
            item.mutation
                .receivable_delta()
                .map_err(|e| reject(e.to_string()))?;
            let kind = if adj.reason == "opening" {
                "opening"
            } else {
                "adjustment"
            };
            let reason = match adj.note.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
                Some(note) => format!("{}: {note}", adj.reason),
                None => adj.reason.clone(),
            };
            record_stock(
                conn,
                auth,
                &item.mutation,
                kind,
                item.occurred_at,
                Some(&reason),
            )
            .await?;
            Ok(Applied {
                entity: "stock_adjustment",
                entity_id: adj.adjustment_id,
                op: "insert",
                customer_id: None,
            })
        }
        Mutation::SalesReturn(ret) => {
            require(auth, MANAGERS).map_err(|_| reject("returns need a manager or owner"))?;
            if let Some(customer) = ret.customer_id {
                check_customer(conn, auth, customer).await?;
            }
            item.mutation
                .receivable_delta()
                .map_err(|e| reject(e.to_string()))?;
            let entry = posting::sales_return(
                ret.return_id,
                Paisa::new(ret.amount),
                ret.refund_cash,
                ret.customer_id,
            )
            .map_err(|e| reject(e.to_string()))?;
            let meta = EntryMeta {
                memo: Some(ret.reason.trim().to_owned()),
                ..meta
            };
            insert_entry(conn, &entry, &meta).await?;
            Ok(Applied {
                entity: "sales_return",
                entity_id: ret.return_id,
                op: "insert",
                customer_id: ret.customer_id,
            })
        }
        Mutation::WriteOff(w) => {
            require(auth, &[Role::Owner]).map_err(|_| reject("write-offs need the owner"))?;
            check_customer(conn, auth, w.customer_id).await?;
            item.mutation
                .receivable_delta()
                .map_err(|e| reject(e.to_string()))?;
            let entry = posting::write_off(w.write_off_id, w.customer_id, Paisa::new(w.amount))
                .map_err(|e| reject(e.to_string()))?;
            let meta = EntryMeta {
                memo: Some(w.reason.trim().to_owned()),
                ..meta
            };
            insert_entry(conn, &entry, &meta).await?;
            Ok(Applied {
                entity: "write_off",
                entity_id: w.write_off_id,
                op: "insert",
                customer_id: Some(w.customer_id),
            })
        }
        Mutation::Expense(e) => {
            require(auth, STAFF)?;
            item.mutation
                .receivable_delta()
                .map_err(|err| reject(err.to_string()))?;
            let name = e.category.trim();
            sqlx::query(
                "INSERT INTO expense_categories (id, tenant_id, name) VALUES ($1, $2, $3)
                 ON CONFLICT (tenant_id, name) DO NOTHING",
            )
            .bind(Uuid::now_v7())
            .bind(auth.tenant_id)
            .bind(name)
            .execute(&mut *conn)
            .await?;
            let category: Uuid =
                sqlx::query_scalar("SELECT id FROM expense_categories WHERE name = $1")
                    .bind(name)
                    .fetch_one(&mut *conn)
                    .await?;
            let entry = posting::expense(e.expense_id, category, Paisa::new(e.amount))
                .map_err(|err| reject(err.to_string()))?;
            let memo = match e.note.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
                Some(note) => format!("{name}: {note}"),
                None => name.to_owned(),
            };
            insert_entry(
                conn,
                &entry,
                &EntryMeta {
                    memo: Some(memo),
                    ..meta
                },
            )
            .await?;
            Ok(Applied {
                entity: "expense",
                entity_id: e.expense_id,
                op: "insert",
                customer_id: None,
            })
        }
        Mutation::AgentHandover(h) => {
            require(auth, MANAGERS)
                .map_err(|_| reject("handovers are received by a manager or owner"))?;
            item.mutation
                .receivable_delta()
                .map_err(|e| reject(e.to_string()))?;
            let role: Option<String> = sqlx::query_scalar("SELECT role FROM users WHERE id = $1")
                .bind(h.agent_id)
                .fetch_optional(&mut *conn)
                .await?;
            if role.as_deref() != Some("agent") {
                return Err(reject("not an agent of this shop"));
            }
            let expected = account_balance(conn, auth, Account::AgentCash(h.agent_id)).await?;
            if !expected.is_positive() {
                return Err(reject("agent is not holding any cash"));
            }
            let counted = Paisa::new(h.counted);
            if counted > expected {
                return Err(reject("counted cash is more than the agent collected"));
            }
            if counted < expected && auth.role != Role::Owner {
                return Err(reject("a shortage needs the owner"));
            }
            let entry = posting::agent_handover(h.handover_id, h.agent_id, expected, counted)
                .map_err(|e| reject(e.to_string()))?;
            insert_entry(conn, &entry, &meta).await?;
            let shortage = expected
                .checked_sub(counted)
                .map_err(|e| reject(e.to_string()))?;
            sqlx::query(
                "INSERT INTO handovers (id, tenant_id, agent_id, expected, counted, shortage, received_by)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)",
            )
            .bind(h.handover_id)
            .bind(auth.tenant_id)
            .bind(h.agent_id)
            .bind(expected.get())
            .bind(counted.get())
            .bind(shortage.get())
            .bind(auth.user_id)
            .execute(&mut *conn)
            .await?;
            Ok(Applied {
                entity: "handover",
                entity_id: h.handover_id,
                op: "insert",
                customer_id: None,
            })
        }
        Mutation::DayClose(d) => {
            require(auth, STAFF)?;
            item.mutation
                .receivable_delta()
                .map_err(|e| reject(e.to_string()))?;
            let expected = account_balance(conn, auth, Account::Cash).await?;
            let counted = Paisa::new(d.counted_cash);
            let variance = counted
                .checked_sub(expected)
                .map_err(|e| reject(e.to_string()))?;
            let adjustment = posting::cash_count_adjustment(d.close_id, expected, counted)
                .map_err(|e| reject(e.to_string()))?;
            if let Some(entry) = adjustment {
                if auth.role == Role::Cashier {
                    return Err(reject("a cash difference needs a manager or owner"));
                }
                let memo = Some(format!("Day close {}", d.business_date));
                insert_entry(conn, &entry, &EntryMeta { memo, ..meta }).await?;
            }
            sqlx::query(
                "INSERT INTO day_closings (id, tenant_id, business_date, expected_cash, counted_cash,
                                           variance, note, closed_by, device_id)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
            )
            .bind(d.close_id)
            .bind(auth.tenant_id)
            .bind(d.business_date)
            .bind(expected.get())
            .bind(counted.get())
            .bind(variance.get())
            .bind(d.note.as_deref())
            .bind(auth.user_id)
            .bind(auth.device_id)
            .execute(&mut *conn)
            .await?;
            let closed_by = actor_name(conn, auth).await?;
            crate::notify::enqueue_for_event(
                conn,
                auth.tenant_id,
                d.close_id,
                "day_closed",
                "day_closed",
                &[
                    d.business_date.to_string(),
                    counted.to_string(),
                    variance.to_string(),
                    closed_by,
                ],
            )
            .await?;
            Ok(Applied {
                entity: "day_close",
                entity_id: d.close_id,
                op: "insert",
                customer_id: None,
            })
        }
        Mutation::Bill(b) => {
            require(auth, STAFF)?;
            apply_bill(conn, auth, b, &meta).await?;
            Ok(Applied {
                entity: "bill",
                entity_id: b.bill_id,
                op: "insert",
                customer_id: b.customer_id,
            })
        }
    }
}

/// WhatsApp receipt to the customer and a note to the shop's configured
/// recipients, queued in the same transaction as the payment.
async fn payment_messages(
    conn: &mut PgConnection,
    auth: &AuthUser,
    payment_id: Uuid,
    customer_id: Uuid,
    amount: Paisa,
    method: PaymentMethod,
) -> Result<(), ItemError> {
    let (name, phone): (String, Option<String>) =
        sqlx::query_as("SELECT name, phone FROM customers WHERE id = $1")
            .bind(customer_id)
            .fetch_one(&mut *conn)
            .await?;
    let balance = account_balance(conn, auth, Account::CustomerReceivable(customer_id)).await?;
    let receipt = [name.clone(), amount.to_string(), balance.to_string()];
    if let Some(phone) = phone {
        crate::notify::enqueue(
            conn,
            auth.tenant_id,
            payment_id,
            "payment_received",
            &phone,
            "payment_receipt",
            &receipt,
        )
        .await?;
    }
    // The shop's numbers also learn who collected it and how.
    let collector = actor_name(conn, auth).await?;
    let how = match method {
        PaymentMethod::Cash => "cash",
        PaymentMethod::Bank => "bank",
    };
    crate::notify::enqueue_for_event(
        conn,
        auth.tenant_id,
        payment_id,
        "payment_received",
        "payment_collected",
        &[
            name,
            amount.to_string(),
            balance.to_string(),
            collector,
            how.to_owned(),
        ],
    )
    .await?;
    Ok(())
}

/// Store an order and tell the shop on WhatsApp.
async fn place_order(
    conn: &mut PgConnection,
    auth: &AuthUser,
    o: &OrderData,
) -> Result<i64, ItemError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('orders' || $1::text))")
        .bind(auth.tenant_id)
        .execute(&mut *conn)
        .await?;
    let number: i64 = sqlx::query_scalar("SELECT coalesce(max(number), 0) + 1 FROM orders")
        .fetch_one(&mut *conn)
        .await?;
    let channel = match auth.role {
        Role::Agent => "agent",
        Role::Customer => "customer",
        Role::Website => "website",
        _ => "staff",
    };
    sqlx::query(
        "INSERT INTO orders (id, tenant_id, number, customer_id, placed_by, channel, note)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(o.order_id)
    .bind(auth.tenant_id)
    .bind(number)
    .bind(o.customer_id)
    .bind(
        matches!(
            auth.role,
            Role::Owner | Role::Manager | Role::Cashier | Role::Agent
        )
        .then_some(auth.user_id),
    )
    .bind(channel)
    .bind(o.note.as_deref().map(str::trim))
    .execute(&mut *conn)
    .await?;
    for (i, line) in o.lines.iter().enumerate() {
        sqlx::query(
            "INSERT INTO order_lines (tenant_id, order_id, line_no, product_id, description, quantity, unit)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(auth.tenant_id)
        .bind(o.order_id)
        .bind(i32::try_from(i + 1).map_err(|_| reject("too many lines"))?)
        .bind(line.product_id)
        .bind(line.description.trim())
        .bind(line.quantity)
        .bind(line.unit.trim())
        .execute(&mut *conn)
        .await?;
    }
    let (name, phone): (String, Option<String>) =
        sqlx::query_as("SELECT name, phone FROM customers WHERE id = $1")
            .bind(o.customer_id)
            .fetch_one(&mut *conn)
            .await?;
    // "Ali (agent)", "customer app" or "website": the shop sees who took
    // the order.
    let placed_by = match auth.role {
        Role::Customer | Role::Website => channel_label(auth.role).to_owned(),
        _ => format!("{} ({channel})", actor_name(conn, auth).await?),
    };
    let items = o.summary(900);
    crate::notify::enqueue_for_event(
        conn,
        auth.tenant_id,
        o.order_id,
        "order_placed",
        "order_placed",
        &[number.to_string(), name.clone(), items.clone(), placed_by],
    )
    .await?;
    // The customer gets a confirmation with the order number to quote.
    if let Some(phone) = phone {
        crate::notify::enqueue(
            conn,
            auth.tenant_id,
            o.order_id,
            "order_received",
            &phone,
            "order_received",
            &[name, number.to_string(), items],
        )
        .await?;
    }
    Ok(number)
}

async fn apply_bill(
    conn: &mut PgConnection,
    auth: &AuthUser,
    b: &BillData,
    meta: &EntryMeta,
) -> Result<(), ItemError> {
    if let Some(customer) = b.customer_id {
        check_customer(conn, auth, customer).await?;
    }
    let sale = b.to_sale().map_err(|e| reject(e.to_string()))?;
    if auth.role == Role::Cashier {
        let limit = sale
            .gross
            .percent(cashier_discount_limit(conn).await?)
            .map_err(|e| reject(e.to_string()))?;
        if sale.discount > limit {
            return Err(reject("discount above the cashier limit needs approval"));
        }
    }
    // Credit rules: customers marked "no credit", or a bill that takes them
    // over their limit, need a manager or owner (BUSINESS-RULES.md).
    let on_account = sale
        .net()
        .and_then(|n| n.checked_sub(sale.paid_total()?))
        .map_err(|e| reject(e.to_string()))?;
    if let (Some(customer), true) = (b.customer_id, on_account.is_positive()) {
        let (allow_credit, limit): (bool, i64) =
            sqlx::query_as("SELECT allow_credit, credit_limit FROM customers WHERE id = $1")
                .bind(customer)
                .fetch_one(&mut *conn)
                .await?;
        if !MANAGERS.contains(&auth.role) {
            if !allow_credit {
                return Err(reject(
                    "credit is not allowed for this customer; a manager must approve",
                ));
            }
            let owed = account_balance(conn, auth, Account::CustomerReceivable(customer)).await?;
            let after = owed
                .checked_add(on_account)
                .map_err(|e| reject(e.to_string()))?;
            if limit > 0 && after.get() > limit {
                return Err(reject(
                    "this bill takes the customer over their credit limit; a manager must approve",
                ));
            }
        }
    }
    let prefix: String = sqlx::query_scalar("SELECT bill_prefix FROM devices WHERE id = $1")
        .bind(auth.device_id)
        .fetch_one(&mut *conn)
        .await?;
    if !b.number.starts_with(&format!("{prefix}-")) {
        return Err(reject("bill number must use this device's prefix"));
    }
    let entry = posting::sale(b.bill_id, &sale).map_err(|e| reject(e.to_string()))?;
    insert_entry(conn, &entry, meta).await?;
    let net = sale.net().map_err(|e| reject(e.to_string()))?;
    sqlx::query(
        "INSERT INTO bills (id, tenant_id, number, customer_id, gross, discount, net, paid_now,
                            device_id, created_by, paid_bank, walk_in_name, walk_in_phone)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
    )
    .bind(b.bill_id)
    .bind(auth.tenant_id)
    .bind(&b.number)
    .bind(b.customer_id)
    .bind(sale.gross.get())
    .bind(sale.discount.get())
    .bind(net.get())
    .bind(sale.paid_now.get())
    .bind(auth.device_id)
    .bind(auth.user_id)
    .bind(sale.paid_bank.get())
    .bind(
        b.walk_in_name
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty()),
    )
    .bind(b.walk_in_phone.as_deref().and_then(clean_phone))
    .execute(&mut *conn)
    .await?;
    record_stock(
        conn,
        auth,
        &Mutation::Bill(b.clone()),
        "sale",
        meta.occurred_at,
        None,
    )
    .await?;
    for (i, line) in b.lines.iter().enumerate() {
        let amount = line.amount().map_err(|e| reject(e.to_string()))?;
        sqlx::query(
            "INSERT INTO bill_lines (tenant_id, bill_id, line_no, product_id, description, quantity,
                                     unit, unit_factor, unit_price, amount)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(auth.tenant_id)
        .bind(b.bill_id)
        .bind(i32::try_from(i + 1).map_err(|_| reject("too many lines"))?)
        .bind(line.product_id)
        .bind(line.description.trim())
        .bind(line.quantity)
        .bind(&line.unit)
        .bind(i32::try_from(line.unit_factor).map_err(|_| reject("unit factor too large"))?)
        .bind(line.unit_price)
        .bind(amount.get())
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

async fn apply_item(
    conn: &mut PgConnection,
    auth: &AuthUser,
    item: &PushItem,
) -> Result<i64, ItemError> {
    let applied = apply(conn, auth, item).await?;
    let seq = next_seq(conn, auth.tenant_id).await?;
    let payload = serde_json::to_value(&item.mutation).map_err(|e| reject(e.to_string()))?;
    let delta = item
        .mutation
        .receivable_delta()
        .map_err(|e| reject(e.to_string()))?
        .get();
    sqlx::query(
        "INSERT INTO changes (tenant_id, seq, entity, entity_id, op, payload, device_id, customer_id, delta)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(auth.tenant_id)
    .bind(seq)
    .bind(applied.entity)
    .bind(applied.entity_id)
    .bind(applied.op)
    .bind(payload)
    .bind(auth.device_id)
    .bind(applied.customer_id)
    .bind(delta)
    .execute(&mut *conn)
    .await?;
    sqlx::query("INSERT INTO sync_receipts (tenant_id, idempotency_key, seq) VALUES ($1, $2, $3)")
        .bind(auth.tenant_id)
        .bind(item.idempotency_key)
        .bind(seq)
        .execute(&mut *conn)
        .await?;
    // Run deferred checks (balanced entries, plan dues) now, so a violation
    // rejects this item instead of failing the whole batch at commit.
    sqlx::query("SET CONSTRAINTS ALL IMMEDIATE")
        .execute(&mut *conn)
        .await?;
    sqlx::query("SET CONSTRAINTS ALL DEFERRED")
        .execute(&mut *conn)
        .await?;
    Ok(seq)
}

/// Apply a batch inside the caller's tenant transaction. Each item gets its
/// own savepoint and result. Returns the results and whether any applied.
pub async fn apply_batch(
    tx: &mut PgConnection,
    auth: &AuthUser,
    items: &[PushItem],
) -> sqlx::Result<(Vec<PushResult>, bool)> {
    let mut results = Vec::with_capacity(items.len());
    let mut applied_any = false;
    for item in items {
        let seen: Option<i64> = sqlx::query_scalar(
            "SELECT seq FROM sync_receipts WHERE tenant_id = $1 AND idempotency_key = $2",
        )
        .bind(auth.tenant_id)
        .bind(item.idempotency_key)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(seq) = seen {
            results.push(PushResult {
                idempotency_key: item.idempotency_key,
                status: ItemStatus::Duplicate,
                seq: Some(seq),
                reason: None,
            });
            continue;
        }

        let mut savepoint = (&mut *tx).begin().await?;
        let outcome = apply_item(&mut savepoint, auth, item).await;
        let (status, seq, reason) = match outcome {
            Ok(seq) => {
                savepoint.commit().await?;
                applied_any = true;
                (ItemStatus::Applied, Some(seq), None)
            }
            Err(ItemError::Rejected(reason)) => {
                savepoint.rollback().await?;
                (ItemStatus::Rejected, None, Some(reason))
            }
            Err(ItemError::Db(err)) if err.as_database_error().is_some() => {
                savepoint.rollback().await?;
                tracing::info!(error = %err, key = %item.idempotency_key, "push item rejected by database");
                (
                    ItemStatus::Rejected,
                    None,
                    Some("rejected by database rules".to_owned()),
                )
            }
            Err(ItemError::Db(err)) => return Err(err),
        };
        results.push(PushResult {
            idempotency_key: item.idempotency_key,
            status,
            seq,
            reason,
        });
    }
    Ok((results, applied_any))
}

/// Tell connected clients of this shop that changes are available.
pub fn notify(state: &AppState, tenant_id: Uuid, latest_seq: i64) {
    // No receivers is fine: nobody is listening.
    let _ = state.changes.send(ChangeHint {
        tenant_id,
        latest_seq,
    });
}

/// `POST /v1/sync/push`
pub async fn push(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<PushRequest>,
) -> ApiResult<Json<PushResponse>> {
    if req.mutations.len() > MAX_PUSH {
        return Err(ApiError::BadRequest(format!(
            "at most {MAX_PUSH} mutations per push"
        )));
    }
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let (results, applied_any) = apply_batch(&mut tx, &auth, &req.mutations).await?;
    let latest = latest_seq(&mut tx, auth.tenant_id).await?;
    tx.commit().await?;
    if applied_any {
        notify(&state, auth.tenant_id, latest);
    }
    Ok(Json(PushResponse {
        results,
        latest_seq: latest,
    }))
}

// ------------------------------------------------------------------ pull

#[derive(Debug, Deserialize)]
pub struct PullQuery {
    #[serde(default)]
    pub since: i64,
    pub limit: Option<i64>,
}

#[derive(sqlx::FromRow)]
struct ChangeRow {
    seq: i64,
    entity: String,
    entity_id: Uuid,
    op: String,
    payload: serde_json::Value,
    device_id: Option<Uuid>,
    created_at: OffsetDateTime,
    delta: Option<i64>,
    customer_id: Option<Uuid>,
}

impl From<ChangeRow> for Change {
    fn from(r: ChangeRow) -> Self {
        Change {
            seq: r.seq,
            entity: r.entity,
            entity_id: r.entity_id,
            op: r.op,
            payload: r.payload,
            device_id: r.device_id,
            created_at: r.created_at,
            delta: r.delta,
            customer_id: r.customer_id,
        }
    }
}

/// `GET /v1/sync/pull?since=<seq>&limit=<n>`
pub async fn pull(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<PullQuery>,
) -> ApiResult<Json<PullResponse>> {
    // The customer app has its own endpoints; customers never see the
    // shop's change log.
    if matches!(auth.role, Role::Customer | Role::Website) {
        return Err(ApiError::Forbidden);
    }
    if q.since < 0 {
        return Err(ApiError::BadRequest("since must be >= 0".into()));
    }
    let limit = q.limit.unwrap_or(MAX_PULL).clamp(1, MAX_PULL);
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    // Agents only receive changes about customers assigned to them.
    let agent = (auth.role == Role::Agent).then_some(auth.user_id);
    let rows: Vec<ChangeRow> = sqlx::query_as(
        "SELECT seq, entity, entity_id, op, payload, device_id, created_at, delta, customer_id
           FROM changes c
          WHERE tenant_id = $1 AND seq > $2
            AND ($4::uuid IS NULL OR c.customer_id IN (
                    SELECT id FROM customers WHERE assigned_agent_id = $4))
          ORDER BY seq LIMIT $3",
    )
    .bind(auth.tenant_id)
    .bind(q.since)
    .bind(limit + 1)
    .bind(agent)
    .fetch_all(&mut *tx)
    .await?;
    let mut changes: Vec<Change> = rows.into_iter().map(Change::from).collect();
    let latest = latest_seq(&mut tx, auth.tenant_id).await?;
    tx.commit().await?;
    let has_more = changes.len() as i64 > limit;
    changes.truncate(usize::try_from(limit).unwrap_or(0));
    Ok(Json(PullResponse {
        changes,
        latest_seq: latest,
        has_more,
    }))
}

// ------------------------------------------------------------------ stream

/// `GET /v1/stream` (WebSocket). Sends `{"latest_seq": N}` whenever the
/// caller's shop has new changes; the client then pulls.
pub async fn stream(
    State(state): State<AppState>,
    auth: AuthUser,
    ws: WebSocketUpgrade,
) -> Response {
    let rx = state.changes.subscribe();
    ws.on_upgrade(move |socket| send_hints(socket, rx, auth.tenant_id))
}

async fn send_hints(
    mut socket: WebSocket,
    mut rx: broadcast::Receiver<ChangeHint>,
    tenant_id: Uuid,
) {
    loop {
        tokio::select! {
            hint = rx.recv() => match hint {
                Ok(hint) if hint.tenant_id == tenant_id => {
                    let Ok(text) = serde_json::to_string(&StreamHint { latest_seq: hint.latest_seq }) else {
                        break;
                    };
                    if socket.send(Message::Text(text.into())).await.is_err() {
                        break;
                    }
                }
                Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(broadcast::error::RecvError::Closed) => break,
            },
            incoming = socket.recv() => match incoming {
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                Some(Ok(_)) => {}
            },
        }
    }
}
