//! Background worker: sends queued WhatsApp notifications and queues the
//! daily payment reminders and reminders about unconfirmed orders.
//!
//! Environment: `DATABASE_URL` (database owner role, not `retailos_app`),
//! `RETAILOS_WHATSAPP_TOKEN` (permanent system-user token from Meta),
//! `RETAILOS_WHATSAPP_API_URL` (default `https://graph.facebook.com/v23.0`).

use std::time::Duration;

use anyhow::{Context, Result};
use retailos_server::notify::{WhatsAppCloud, run_once};
use retailos_server::recovery::{run_order_reminders, run_reminders};
use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::EnvFilter;

const BATCH: i64 = 50;

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();
    let db = PgPoolOptions::new()
        .max_connections(2)
        .connect(&std::env::var("DATABASE_URL").context("DATABASE_URL is required")?)
        .await?;
    let api = std::env::var("RETAILOS_WHATSAPP_API_URL")
        .unwrap_or_else(|_| "https://graph.facebook.com/v23.0".into());
    let token = std::env::var("RETAILOS_WHATSAPP_TOKEN")
        .ok()
        .filter(|t| !t.is_empty());
    let Some(token) = token else {
        tracing::warn!("RETAILOS_WHATSAPP_TOKEN is not set; notifications stay queued until it is");
        loop {
            tokio::time::sleep(Duration::from_secs(3600)).await;
        }
    };
    let sender = WhatsAppCloud::new(&api, &token)?;
    tracing::info!("notification worker started");
    let mut next_reminders = tokio::time::Instant::now();
    loop {
        // Reminder runs are idempotent per customer and day; every 10 minutes
        // is enough to catch each shop's reminder hour.
        if tokio::time::Instant::now() >= next_reminders {
            match run_reminders(&db).await {
                Ok(0) => {}
                Ok(queued) => tracing::info!(queued, "payment reminders queued"),
                Err(err) => tracing::error!(%err, "reminder run failed"),
            }
            match run_order_reminders(&db).await {
                Ok(0) => {}
                Ok(queued) => tracing::info!(queued, "order reminders queued"),
                Err(err) => tracing::error!(%err, "order reminder run failed"),
            }
            next_reminders = tokio::time::Instant::now() + Duration::from_secs(600);
        }
        match run_once(&db, &sender, BATCH).await {
            Ok(report) if report.sent + report.retrying + report.failed > 0 => {
                tracing::info!(?report, "notifications processed");
                continue; // more may be waiting
            }
            Ok(_) => {}
            Err(err) => tracing::error!(%err, "notification run failed"),
        }
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
}
