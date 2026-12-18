//! Background worker: notification outbox, scheduled reminders (from Phase 5).

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt().init();
    tracing::info!("npi-worker has no jobs yet");
    Ok(())
}
