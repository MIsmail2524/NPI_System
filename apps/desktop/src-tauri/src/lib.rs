//! Desktop shell: exposes `npi-client` to the UI as Tauri commands and runs
//! background sync. The UI never talks to the network itself.

use std::sync::Arc;
use std::time::Duration;

use npi_client::{
    BillInput, Client, ClientError, CustomerInput, CustomerRow, InstallmentInput, RejectedItem,
    StatementLine, Status, SyncReport,
};
use npi_core::Paisa;
use npi_core::money::Bps;
use npi_core::schedule::{self, Due, Frequency, Markup, PlanAmounts, PlanTerms};
use serde::Serialize;
use tauri::{Emitter, Manager, State};
use time::Date;
use uuid::Uuid;

type Shared = Arc<Client>;

/// Errors cross to the UI as plain messages.
fn msg(err: ClientError) -> String {
    match err {
        ClientError::Server { status: 401, .. } => "Wrong shop code, phone or password.".into(),
        ClientError::Server { status: 403, code } if code == "device_revoked" => {
            "This computer has been blocked by the owner.".into()
        }
        e if e.is_transient() => format!("Offline: {e}. Your work is saved and will sync later."),
        e => e.to_string(),
    }
}

#[derive(Serialize)]
struct SessionView {
    user_name: String,
    role: String,
    bill_prefix: String,
}

#[tauri::command]
fn core_version() -> &'static str {
    npi_core::VERSION
}

#[tauri::command]
async fn login(
    client: State<'_, Shared>,
    shop_code: String,
    phone: String,
    password: String,
) -> Result<SessionView, String> {
    let device_name = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "Desktop".into());
    let session = client
        .login(&shop_code, &phone, &password, &device_name)
        .await
        .map_err(msg)?;
    Ok(SessionView {
        user_name: session.user.name,
        role: session.user.role,
        bill_prefix: session.device.bill_prefix,
    })
}

#[tauri::command]
async fn logout(client: State<'_, Shared>) -> Result<(), String> {
    client.logout().await.map_err(msg)
}

#[tauri::command]
fn status(client: State<'_, Shared>) -> Result<Status, String> {
    client.status().map_err(msg)
}

#[tauri::command]
async fn sync_now(client: State<'_, Shared>) -> Result<SyncReport, String> {
    client.sync().await.map_err(msg)
}

#[tauri::command]
fn search_customers(client: State<'_, Shared>, query: String) -> Result<Vec<CustomerRow>, String> {
    client.search_customers(&query, 100).map_err(msg)
}

#[tauri::command]
fn customer(client: State<'_, Shared>, id: Uuid) -> Result<Option<CustomerRow>, String> {
    client.customer(id).map_err(msg)
}

#[tauri::command]
fn statement(client: State<'_, Shared>, id: Uuid) -> Result<Vec<StatementLine>, String> {
    client.statement(id).map_err(msg)
}

#[tauri::command]
fn save_customer(client: State<'_, Shared>, input: CustomerInput) -> Result<Uuid, String> {
    client.save_customer(input).map_err(msg)
}

#[tauri::command]
fn record_payment(
    client: State<'_, Shared>,
    customer_id: Uuid,
    amount: i64,
) -> Result<Uuid, String> {
    client.record_payment(customer_id, amount).map_err(msg)
}

#[derive(Serialize)]
struct BillCreated {
    id: Uuid,
    number: String,
}

#[tauri::command]
fn create_bill(client: State<'_, Shared>, input: BillInput) -> Result<BillCreated, String> {
    let (id, number) = client.create_bill(input).map_err(msg)?;
    Ok(BillCreated { id, number })
}

#[tauri::command]
fn create_installment_sale(
    client: State<'_, Shared>,
    input: InstallmentInput,
) -> Result<Uuid, String> {
    client.create_installment_sale(input).map_err(msg)
}

/// Schedule preview shown before an installment sale is saved, computed with
/// the same rules the server uses.
#[tauri::command]
fn preview_schedule(
    financed: i64,
    installments: u32,
    frequency: Frequency,
    first_due: Date,
) -> Result<Vec<Due>, String> {
    schedule::generate(Paisa::new(financed), installments, frequency, first_due)
        .map_err(|e| e.to_string())
}

/// Markup, installment price and financed amount for a plan.
#[tauri::command]
fn plan_amounts(cash_price: i64, markup_bps: u32, advance: i64) -> Result<PlanAmounts, String> {
    PlanTerms {
        cash_price: Paisa::new(cash_price),
        markup: Markup::Percent(Bps(markup_bps)),
        advance: Paisa::new(advance),
    }
    .amounts()
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn rejected(client: State<'_, Shared>) -> Result<Vec<RejectedItem>, String> {
    client.rejected().map_err(msg)
}

/// Sync every 20 seconds while logged in; tell the UI when something changed.
fn spawn_background_sync(app: tauri::AppHandle, client: Shared) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(20)).await;
            if client.session().is_none() {
                continue;
            }
            match client.sync().await {
                Ok(report) if report.pushed > 0 || report.pulled > 0 => {
                    let _ = app.emit("synced", &report);
                }
                Ok(_) => {}
                Err(err) => {
                    let _ = app.emit("sync-error", msg(err));
                }
            }
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let result = tauri::Builder::default()
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let api_url =
                std::env::var("NPI_API_URL").unwrap_or_else(|_| "http://127.0.0.1:8080".into());
            let client: Shared = Arc::new(Client::open(Some(&dir.join("npi.db")), &api_url)?);
            spawn_background_sync(app.handle().clone(), client.clone());
            app.manage(client);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            core_version,
            login,
            logout,
            status,
            sync_now,
            search_customers,
            customer,
            statement,
            save_customer,
            record_payment,
            create_bill,
            create_installment_sale,
            preview_schedule,
            plan_amounts,
            rejected,
        ])
        .run(tauri::generate_context!());
    if let Err(err) = result {
        eprintln!("failed to start NPI System: {err}");
        std::process::exit(1);
    }
}
