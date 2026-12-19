//! WhatsApp notifications through Meta's official Cloud API.
//!
//! Business events write rows to the `notifications` outbox in the same
//! transaction as the event itself. A worker ([`run_once`]) sends due rows,
//! retries temporary failures with backoff and records the provider message
//! id. Delivery receipts arrive on the webhook ([`webhook_event`]).
//!
//! Delivery is at-least-once: if the process dies after Meta accepted a
//! message but before the row is marked sent, that message is sent again.

use std::time::Duration;

use hmac::{Hmac, KeyInit, Mac};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::Sha256;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

/// Delay before attempt n+1 (index n); after the last one a message fails.
const BACKOFF_SECS: [i64; 5] = [60, 300, 1_800, 7_200, 43_200];

/// Pakistani mobile numbers to WhatsApp's international format:
/// `0300-1234567` / `+92 300 1234567` → `923001234567`.
pub fn normalize_phone(raw: &str) -> Option<String> {
    let digits: String = raw.chars().filter(char::is_ascii_digit).collect();
    let international = if let Some(rest) = digits.strip_prefix("0092") {
        format!("92{rest}")
    } else if digits.starts_with("92") {
        digits
    } else if let Some(rest) = digits.strip_prefix('0') {
        format!("92{rest}")
    } else {
        digits
    };
    (10..=15)
        .contains(&international.len())
        .then_some(international)
}

/// Queue one message. Returns false if it was already queued (same source
/// event, recipient and template).
pub async fn enqueue(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    source_id: Uuid,
    event: &str,
    recipient: &str,
    template: &str,
    params: &[String],
) -> sqlx::Result<bool> {
    let Some(to) = normalize_phone(recipient) else {
        return Ok(false);
    };
    let inserted = sqlx::query(
        "INSERT INTO notifications (id, tenant_id, source_id, event, recipient, template, params)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         ON CONFLICT (tenant_id, source_id, recipient, template) DO NOTHING",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_id)
    .bind(source_id)
    .bind(event)
    .bind(to)
    .bind(template)
    .bind(json!(params))
    .execute(conn)
    .await?
    .rows_affected();
    Ok(inserted > 0)
}

/// Queue a message for every recipient the shop configured for `event`.
pub async fn enqueue_for_event(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    source_id: Uuid,
    event: &str,
    template: &str,
    params: &[String],
) -> sqlx::Result<usize> {
    let phones: Vec<String> =
        sqlx::query_scalar("SELECT phone FROM notification_recipients WHERE event = $1")
            .bind(event)
            .fetch_all(&mut *conn)
            .await?;
    let mut queued = 0;
    for phone in phones {
        if enqueue(conn, tenant_id, source_id, event, &phone, template, params).await? {
            queued += 1;
        }
    }
    Ok(queued)
}

// ------------------------------------------------------------------ sending

#[derive(Debug, Clone)]
pub struct Outgoing {
    pub phone_number_id: String,
    pub to: String,
    pub template: String,
    pub language: String,
    pub params: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum SendError {
    /// Worth retrying later (network, 429, 5xx).
    #[error("temporary: {0}")]
    Transient(String),
    /// Will never succeed as is (bad number, template not approved, 4xx).
    #[error("permanent: {0}")]
    Permanent(String),
}

pub trait Sender {
    /// Returns the provider's message id.
    fn send(&self, message: &Outgoing) -> impl Future<Output = Result<String, SendError>> + Send;
}

/// Meta WhatsApp Cloud API client.
#[derive(Clone)]
pub struct WhatsAppCloud {
    http: reqwest::Client,
    /// `https://graph.facebook.com/v23.0` in production; a fake in tests.
    base_url: String,
    token: String,
}

impl WhatsAppCloud {
    pub fn new(base_url: &str, token: &str) -> reqwest::Result<Self> {
        Ok(Self {
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(20))
                .build()?,
            base_url: base_url.trim_end_matches('/').to_owned(),
            token: token.to_owned(),
        })
    }
}

impl Sender for WhatsAppCloud {
    async fn send(&self, m: &Outgoing) -> Result<String, SendError> {
        let body = json!({
            "messaging_product": "whatsapp",
            "to": m.to,
            "type": "template",
            "template": {
                "name": m.template,
                "language": { "code": m.language },
                "components": [{
                    "type": "body",
                    "parameters": m.params.iter().map(|p| json!({ "type": "text", "text": p })).collect::<Vec<_>>(),
                }],
            },
        });
        let response = self
            .http
            .post(format!("{}/{}/messages", self.base_url, m.phone_number_id))
            .bearer_auth(&self.token)
            .json(&body)
            .send()
            .await
            .map_err(|e| SendError::Transient(e.to_string()))?;
        let status = response.status();
        let payload: Value = response.json().await.unwrap_or(Value::Null);
        if status.is_success() {
            return payload["messages"][0]["id"]
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| SendError::Transient("response had no message id".into()));
        }
        let detail = payload["error"]["message"]
            .as_str()
            .unwrap_or("unknown error")
            .to_owned();
        if status.as_u16() == 429 || status.is_server_error() {
            Err(SendError::Transient(format!("{status}: {detail}")))
        } else {
            Err(SendError::Permanent(format!("{status}: {detail}")))
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RunReport {
    pub sent: usize,
    pub retrying: usize,
    pub failed: usize,
}

#[derive(sqlx::FromRow)]
struct DueRow {
    id: Uuid,
    recipient: String,
    template: String,
    language: String,
    params: Value,
    attempts: i32,
    phone_number_id: Option<String>,
}

/// Send up to `limit` due messages across all shops. Must run on a
/// connection that is not restricted to one shop (the database owner).
pub async fn run_once<S: Sender + Sync>(
    db: &PgPool,
    sender: &S,
    limit: i64,
) -> sqlx::Result<RunReport> {
    let mut tx = db.begin().await?;
    let due: Vec<DueRow> = sqlx::query_as(
        "SELECT n.id, n.recipient, n.template, n.language, n.params, n.attempts,
                s.whatsapp_phone_number_id AS phone_number_id
           FROM notifications n LEFT JOIN tenant_settings s ON s.tenant_id = n.tenant_id
          WHERE n.status = 'pending' AND n.next_attempt_at <= now()
          ORDER BY n.next_attempt_at LIMIT $1
          FOR UPDATE OF n SKIP LOCKED",
    )
    .bind(limit)
    .fetch_all(&mut *tx)
    .await?;
    let mut report = RunReport::default();
    for row in due {
        let attempts = row.attempts + 1;
        let outcome = match row.phone_number_id {
            None => Err(SendError::Permanent(
                "shop has no WhatsApp number configured".into(),
            )),
            Some(phone_number_id) => {
                let params = row
                    .params
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|v| v.as_str().map(str::to_owned))
                            .collect()
                    })
                    .unwrap_or_default();
                sender
                    .send(&Outgoing {
                        phone_number_id,
                        to: row.recipient,
                        template: row.template,
                        language: row.language,
                        params,
                    })
                    .await
            }
        };
        match outcome {
            Ok(provider_id) => {
                sqlx::query(
                    "UPDATE notifications SET status = 'sent', attempts = $2, provider_id = $3,
                            sent_at = now(), last_error = NULL WHERE id = $1",
                )
                .bind(row.id)
                .bind(attempts)
                .bind(provider_id)
                .execute(&mut *tx)
                .await?;
                report.sent += 1;
            }
            Err(SendError::Transient(error))
                if usize::try_from(attempts).unwrap_or(usize::MAX) <= BACKOFF_SECS.len() =>
            {
                let delay = BACKOFF_SECS[usize::try_from(attempts - 1).unwrap_or(0)];
                sqlx::query(
                    "UPDATE notifications SET attempts = $2, last_error = $3,
                            next_attempt_at = now() + $4::bigint * interval '1 second' WHERE id = $1",
                )
                .bind(row.id)
                .bind(attempts)
                .bind(&error)
                .bind(delay)
                .execute(&mut *tx)
                .await?;
                tracing::warn!(id = %row.id, %error, "notification will be retried");
                report.retrying += 1;
            }
            Err(error) => {
                sqlx::query(
                    "UPDATE notifications SET status = 'failed', attempts = $2, last_error = $3 WHERE id = $1",
                )
                .bind(row.id)
                .bind(attempts)
                .bind(error.to_string())
                .execute(&mut *tx)
                .await?;
                tracing::error!(id = %row.id, %error, "notification failed");
                report.failed += 1;
            }
        }
    }
    tx.commit().await?;
    Ok(report)
}

// ------------------------------------------------------------------ webhook

/// Check Meta's `X-Hub-Signature-256: sha256=<hex>` header over the raw body.
pub fn signature_valid(app_secret: &str, body: &[u8], header: &str) -> bool {
    let Some(hex) = header.strip_prefix("sha256=") else {
        return false;
    };
    let Some(tag) = decode_hex(hex) else {
        return false;
    };
    let Ok(mut mac) = <Hmac<Sha256> as KeyInit>::new_from_slice(app_secret.as_bytes()) else {
        return false;
    };
    mac.update(body);
    mac.verify_slice(&tag).is_ok()
}

fn decode_hex(hex: &str) -> Option<Vec<u8>> {
    if !hex.len().is_multiple_of(2) {
        return None;
    }
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok())
        .collect()
}

#[derive(Deserialize)]
struct StatusUpdate {
    id: String,
    status: String,
}

/// Apply delivery statuses from a verified webhook body. Statuses only move
/// forward (sent → delivered → read); `failed` is recorded at any point.
pub async fn webhook_event(db: &PgPool, body: &Value) -> sqlx::Result<usize> {
    let mut updated = 0;
    let entries = body["entry"].as_array().cloned().unwrap_or_default();
    for entry in entries {
        for change in entry["changes"].as_array().cloned().unwrap_or_default() {
            let statuses = change["value"]["statuses"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            for raw in statuses {
                let Ok(s) = serde_json::from_value::<StatusUpdate>(raw) else {
                    continue;
                };
                let rank = match s.status.as_str() {
                    "sent" => 1,
                    "delivered" => 2,
                    "read" => 3,
                    "failed" => 4,
                    _ => continue,
                };
                updated += sqlx::query(
                    "UPDATE notifications SET status = $2
                      WHERE provider_id = $1
                        AND ($3 = 4 OR (CASE status WHEN 'sent' THEN 1 WHEN 'delivered' THEN 2
                                                    WHEN 'read' THEN 3 ELSE 99 END) < $3)",
                )
                .bind(&s.id)
                .bind(&s.status)
                .bind(rank)
                .execute(db)
                .await?
                .rows_affected() as usize;
            }
            let phone_number_id = change["value"]["metadata"]["phone_number_id"]
                .as_str()
                .unwrap_or_default();
            let messages = change["value"]["messages"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            for message in messages {
                let (Some(from), Some(text)) =
                    (message["from"].as_str(), message["text"]["body"].as_str())
                else {
                    continue;
                };
                if let Some(opt_in) = consent_keyword(text) {
                    updated += set_marketing_consent(db, phone_number_id, from, opt_in).await?;
                }
            }
        }
    }
    Ok(updated)
}

/// A reply of STOP (or START) changes the customer's marketing consent.
/// Payment reminders and receipts are about their own account and continue.
pub fn consent_keyword(text: &str) -> Option<bool> {
    match text.trim().to_lowercase().as_str() {
        "stop" | "unsubscribe" | "band" | "بند" => Some(false),
        "start" | "subscribe" => Some(true),
        _ => None,
    }
}

async fn set_marketing_consent(
    db: &PgPool,
    phone_number_id: &str,
    from: &str,
    opt_in: bool,
) -> sqlx::Result<usize> {
    let tenant: Option<Uuid> = sqlx::query_scalar(
        "SELECT tenant_id FROM tenant_settings WHERE whatsapp_phone_number_id = $1",
    )
    .bind(phone_number_id)
    .fetch_optional(db)
    .await?;
    let (Some(tenant), Some(from)) = (tenant, normalize_phone(from)) else {
        return Ok(0);
    };
    let mut tx = crate::db::begin_tenant(db, tenant).await?;
    // Stored as 03001234567 or +923001234567; WhatsApp sends 923001234567.
    let changed = sqlx::query(
        "UPDATE customers SET marketing_opt_in = $2, updated_at = now()
          WHERE marketing_opt_in <> $2
            AND (ltrim(phone, '+') = $1 OR '92' || substr(phone, 2) = $1)",
    )
    .bind(&from)
    .bind(opt_in)
    .execute(&mut *tx)
    .await?
    .rows_affected() as usize;
    tx.commit().await?;
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phones_are_normalised_to_international_format() {
        assert_eq!(
            normalize_phone("0300-1234567").as_deref(),
            Some("923001234567")
        );
        assert_eq!(
            normalize_phone("+92 300 1234567").as_deref(),
            Some("923001234567")
        );
        assert_eq!(
            normalize_phone("0092 300 1234567").as_deref(),
            Some("923001234567")
        );
        assert_eq!(normalize_phone("12345"), None);
    }

    #[test]
    fn consent_keywords() {
        assert_eq!(consent_keyword(" STOP "), Some(false));
        assert_eq!(consent_keyword("بند"), Some(false));
        assert_eq!(consent_keyword("Start"), Some(true));
        assert_eq!(consent_keyword("stop sending please"), None);
    }

    #[test]
    fn webhook_signatures() {
        let body = br#"{"entry":[]}"#;
        let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(b"secret").unwrap();
        mac.update(body);
        let tag: String = mac
            .finalize()
            .into_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert!(signature_valid("secret", body, &format!("sha256={tag}")));
        assert!(!signature_valid("other", body, &format!("sha256={tag}")));
        assert!(!signature_valid(
            "secret",
            b"tampered",
            &format!("sha256={tag}")
        ));
        assert!(!signature_valid("secret", body, "sha256=zz"));
        assert!(!signature_valid("secret", body, tag.as_str()));
    }
}
