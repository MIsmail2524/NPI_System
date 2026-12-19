//! Sync protocol: push mutations, pull ordered changes, WebSocket hints.
//! Protocol and conflict rules: `docs/SYNC.md`.

use axum::Json;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::response::Response;
use npi_core::Paisa;
use npi_core::money::Bps;
use npi_core::posting::{self, Till};
use npi_core::schedule::{Frequency, Markup, PlanTerms};
use serde::{Deserialize, Serialize};
use sqlx::{Acquire, PgConnection};
use time::{Date, OffsetDateTime};
use tokio::sync::broadcast;
use uuid::Uuid;

use crate::auth::{AuthUser, Role};
use crate::error::{ApiError, ApiResult};
use crate::installments::{self, NewPlan, PlanError};
use crate::ledger::{EntryMeta, InsertError, insert_entry};
use crate::{AppState, ChangeHint};

pub const MAX_PUSH: usize = 500;
pub const MAX_PULL: i64 = 1_000;

const STAFF: &[Role] = &[Role::Owner, Role::Manager, Role::Cashier];

// ------------------------------------------------------------------ wire types

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum Mutation {
    CustomerUpsert(CustomerData),
    Payment(PaymentData),
    InstallmentSale(InstallmentSaleData),
    InstallmentPayment(InstallmentPaymentData),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomerData {
    pub id: Uuid,
    pub name: String,
    pub phone: Option<String>,
    pub cnic: Option<String>,
    pub address: Option<String>,
    pub area: Option<String>,
    pub assigned_agent_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaymentData {
    pub payment_id: Uuid,
    pub customer_id: Uuid,
    /// Paisa.
    pub amount: i64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum MarkupData {
    /// Basis points (2000 = 20%).
    Percent(u32),
    /// Paisa.
    Fixed(i64),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallmentSaleData {
    pub plan_id: Uuid,
    pub sale_entry_id: Uuid,
    pub customer_id: Uuid,
    pub cash_price: i64,
    pub markup: MarkupData,
    pub advance: i64,
    pub installments: u32,
    pub frequency: Frequency,
    pub first_due: Date,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallmentPaymentData {
    pub plan_id: Uuid,
    pub payment_id: Uuid,
    pub amount: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PushItem {
    /// Client-generated (UUIDv7); replaying the same key is a no-op.
    pub idempotency_key: Uuid,
    #[serde(with = "time::serde::rfc3339")]
    pub occurred_at: OffsetDateTime,
    pub mutation: Mutation,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PushRequest {
    pub mutations: Vec<PushItem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemStatus {
    Applied,
    Duplicate,
    Rejected,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PushResult {
    pub idempotency_key: Uuid,
    pub status: ItemStatus,
    pub seq: Option<i64>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PushResponse {
    pub results: Vec<PushResult>,
    pub latest_seq: i64,
}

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

fn till_for(auth: &AuthUser) -> Till {
    match auth.role {
        Role::Agent => Till::Agent(auth.user_id),
        _ => Till::Shop,
    }
}

fn positive(amount: i64) -> Result<Paisa, ItemError> {
    if amount > 0 {
        Ok(Paisa::new(amount))
    } else {
        Err(reject("amount must be greater than zero"))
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

async fn latest_seq(conn: &mut PgConnection, tenant_id: Uuid) -> sqlx::Result<i64> {
    let seq: Option<i64> =
        sqlx::query_scalar("SELECT change_seq FROM tenant_counters WHERE tenant_id = $1")
            .bind(tenant_id)
            .fetch_optional(conn)
            .await?;
    Ok(seq.unwrap_or(0))
}

async fn customer_exists(conn: &mut PgConnection, id: Uuid) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM customers WHERE id = $1)")
        .bind(id)
        .fetch_one(conn)
        .await
}

/// Apply one mutation and record its change. Returns (entity, entity_id, op).
async fn apply(
    conn: &mut PgConnection,
    auth: &AuthUser,
    item: &PushItem,
) -> Result<(&'static str, Uuid, &'static str), ItemError> {
    let meta = EntryMeta {
        tenant_id: auth.tenant_id,
        idempotency_key: item.idempotency_key,
        occurred_at: item.occurred_at,
        created_by: Some(auth.user_id),
        device_id: Some(auth.device_id),
        memo: None,
    };
    match &item.mutation {
        Mutation::CustomerUpsert(c) => {
            require(auth, STAFF)?;
            sqlx::query(
                "INSERT INTO customers (id, tenant_id, name, phone, cnic, address, area, assigned_agent_id)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
                 ON CONFLICT (id) DO UPDATE SET
                     name = EXCLUDED.name, phone = EXCLUDED.phone, cnic = EXCLUDED.cnic,
                     address = EXCLUDED.address, area = EXCLUDED.area,
                     assigned_agent_id = EXCLUDED.assigned_agent_id, updated_at = now()",
            )
            .bind(c.id)
            .bind(auth.tenant_id)
            .bind(c.name.trim())
            .bind(c.phone.as_deref())
            .bind(c.cnic.as_deref())
            .bind(c.address.as_deref())
            .bind(c.area.as_deref())
            .bind(c.assigned_agent_id)
            .execute(&mut *conn)
            .await?;
            Ok(("customer", c.id, "upsert"))
        }
        Mutation::Payment(p) => {
            if !customer_exists(conn, p.customer_id).await? {
                return Err(reject("customer not found"));
            }
            let entry = posting::payment(
                p.payment_id,
                p.customer_id,
                positive(p.amount)?,
                till_for(auth),
            )
            .map_err(|e| reject(e.to_string()))?;
            insert_entry(conn, &entry, &meta).await?;
            Ok(("journal_entry", p.payment_id, "insert"))
        }
        Mutation::InstallmentSale(s) => {
            require(auth, STAFF)?;
            if !customer_exists(conn, s.customer_id).await? {
                return Err(reject("customer not found"));
            }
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
            Ok(("installment_plan", s.plan_id, "insert"))
        }
        Mutation::InstallmentPayment(p) => {
            installments::record_payment(
                conn,
                p.plan_id,
                p.payment_id,
                positive(p.amount)?,
                till_for(auth),
                &meta,
            )
            .await?;
            Ok(("journal_entry", p.payment_id, "insert"))
        }
    }
}

async fn apply_item(
    conn: &mut PgConnection,
    auth: &AuthUser,
    item: &PushItem,
) -> Result<i64, ItemError> {
    let (entity, entity_id, op) = apply(conn, auth, item).await?;
    let seq = next_seq(conn, auth.tenant_id).await?;
    let payload = serde_json::to_value(&item.mutation).map_err(|e| reject(e.to_string()))?;
    sqlx::query(
        "INSERT INTO changes (tenant_id, seq, entity, entity_id, op, payload, device_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(auth.tenant_id)
    .bind(seq)
    .bind(entity)
    .bind(entity_id)
    .bind(op)
    .bind(payload)
    .bind(auth.device_id)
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
    let mut results = Vec::with_capacity(req.mutations.len());
    let mut applied_any = false;
    for item in &req.mutations {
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
        let outcome = apply_item(&mut savepoint, &auth, item).await;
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
            Err(ItemError::Db(err)) => return Err(err.into()),
        };
        results.push(PushResult {
            idempotency_key: item.idempotency_key,
            status,
            seq,
            reason,
        });
    }
    let latest = latest_seq(&mut tx, auth.tenant_id).await?;
    tx.commit().await?;
    if applied_any {
        // No receivers is fine: nobody is listening.
        let _ = state.changes.send(ChangeHint {
            tenant_id: auth.tenant_id,
            latest_seq: latest,
        });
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

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Change {
    pub seq: i64,
    pub entity: String,
    pub entity_id: Uuid,
    pub op: String,
    pub payload: serde_json::Value,
    pub device_id: Option<Uuid>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PullResponse {
    pub changes: Vec<Change>,
    pub latest_seq: i64,
    pub has_more: bool,
}

/// `GET /v1/sync/pull?since=<seq>&limit=<n>`
pub async fn pull(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<PullQuery>,
) -> ApiResult<Json<PullResponse>> {
    if q.since < 0 {
        return Err(ApiError::BadRequest("since must be >= 0".into()));
    }
    let limit = q.limit.unwrap_or(MAX_PULL).clamp(1, MAX_PULL);
    let mut tx = state.begin_tenant(auth.tenant_id).await?;
    let mut changes: Vec<Change> = sqlx::query_as(
        "SELECT seq, entity, entity_id, op, payload, device_id, created_at
           FROM changes WHERE tenant_id = $1 AND seq > $2 ORDER BY seq LIMIT $3",
    )
    .bind(auth.tenant_id)
    .bind(q.since)
    .bind(limit + 1)
    .fetch_all(&mut *tx)
    .await?;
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

#[derive(Debug, Serialize, Deserialize)]
pub struct StreamHint {
    pub latest_seq: i64,
}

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
