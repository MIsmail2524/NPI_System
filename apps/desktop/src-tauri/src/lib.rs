//! Desktop shell: exposes `retailos-client` to the UI as Tauri commands and runs
//! background sync. The UI never talks to the network itself.

use std::sync::Arc;
use std::time::Duration;

use retailos_client::{
    BillInput, Client, ClientError, CustomerInput, CustomerRow, InstallmentInput, PaymentMethod,
    ProductData, ProductRow, PurchaseData, RejectedItem, SaleRow, StatementLine, Status,
    StockMoveData, SupplierData, SupplierRow, SyncReport,
};
use retailos_core::Paisa;
use retailos_core::money::Bps;
use retailos_core::receipt;
use retailos_core::schedule::{self, Due, Frequency, Markup, PlanAmounts, PlanTerms};
use serde::Serialize;
use tauri::{Emitter, Manager, State};
use time::Date;
use uuid::Uuid;

type Shared = Arc<Client>;

/// Errors cross to the UI as plain messages.
fn msg(err: ClientError) -> String {
    match err {
        ClientError::Server {
            status: 401, code, ..
        } if code == "invalid_credentials" => "Wrong shop code, phone or password.".into(),
        // Any other 401 is an expired or ended session, not a wrong password.
        ClientError::Server { status: 401, .. } => {
            "You have been signed out. Sign in again; nothing you saved is lost.".into()
        }
        ClientError::Server {
            status: 403, code, ..
        } if code == "device_revoked" => "This computer has been blocked by the owner.".into(),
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
    retailos_core::VERSION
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
fn set_customer_urdu_name(
    client: State<'_, Shared>,
    id: Uuid,
    name_ur: String,
) -> Result<(), String> {
    client.set_customer_urdu_name(id, &name_ur).map_err(msg)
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

#[tauri::command]
fn record_return(
    client: State<'_, Shared>,
    customer_id: Option<Uuid>,
    amount: i64,
    refund_cash: bool,
    reason: String,
) -> Result<Uuid, String> {
    client
        .record_return(customer_id, amount, refund_cash, &reason)
        .map_err(msg)
}

#[tauri::command]
fn record_write_off(
    client: State<'_, Shared>,
    customer_id: Uuid,
    amount: i64,
    reason: String,
) -> Result<Uuid, String> {
    client
        .record_write_off(customer_id, amount, &reason)
        .map_err(msg)
}

#[tauri::command]
fn record_expense(
    client: State<'_, Shared>,
    category: String,
    amount: i64,
    note: Option<String>,
) -> Result<Uuid, String> {
    client.record_expense(&category, amount, note).map_err(msg)
}

#[tauri::command]
fn record_handover(
    client: State<'_, Shared>,
    agent_id: Uuid,
    counted: i64,
) -> Result<Uuid, String> {
    client.record_handover(agent_id, counted).map_err(msg)
}

#[tauri::command]
fn record_day_close(
    client: State<'_, Shared>,
    business_date: Date,
    counted_cash: i64,
    note: Option<String>,
) -> Result<Uuid, String> {
    client
        .record_day_close(business_date, counted_cash, note)
        .map_err(msg)
}

/// Online report or settings read; `path` is limited to known endpoints.
#[tauri::command]
async fn fetch_report(
    client: State<'_, Shared>,
    path: String,
) -> Result<serde_json::Value, String> {
    let allowed = [
        "/v1/reports/day",
        "/v1/reports/promises",
        "/v1/reports/dashboard",
        "/v1/settings",
    ];
    let base = path.split('?').next().unwrap_or("");
    if !allowed.contains(&base) {
        return Err("unknown report".into());
    }
    let value = client.get_json(&path).await.map_err(msg)?;
    if base == "/v1/settings" {
        // Cache receipt settings so receipts print offline.
        let _ = client.set_setting("receipt", &value.to_string());
    }
    Ok(value)
}

#[tauri::command]
async fn save_settings(
    client: State<'_, Shared>,
    settings: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let value = client
        .put_json("/v1/settings", settings)
        .await
        .map_err(msg)?;
    let _ = client.set_setting("receipt", &value.to_string());
    Ok(value)
}

#[tauri::command]
fn get_printer(client: State<'_, Shared>) -> Result<Option<String>, String> {
    client.get_setting("printer").map_err(msg)
}

#[tauri::command]
fn set_printer(client: State<'_, Shared>, printer: String) -> Result<(), String> {
    client.set_setting("printer", printer.trim()).map_err(msg)
}

struct ReceiptSettings {
    header: String,
    footer: String,
    width: usize,
}

fn receipt_settings(client: &Client) -> ReceiptSettings {
    let cached = client
        .get_setting("receipt")
        .ok()
        .flatten()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
    let text = |key: &str, default: &str| {
        cached
            .as_ref()
            .and_then(|v| v[key].as_str())
            .unwrap_or(default)
            .to_owned()
    };
    let shop = text("shop_name", "");
    let header = text("receipt_header", "");
    ReceiptSettings {
        header: if header.is_empty() { shop } else { header },
        footer: text("receipt_footer", "Thank you!"),
        width: cached
            .as_ref()
            .and_then(|v| v["receipt_width"].as_u64())
            .and_then(|w| usize::try_from(w).ok())
            .unwrap_or(48),
    }
}

fn now_text() -> String {
    let now = time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc());
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        now.year(),
        u8::from(now.month()),
        now.day(),
        now.hour(),
        now.minute()
    )
}

/// Receipt text for on-screen preview (does not count as a print).
#[tauri::command]
fn receipt_preview(client: State<'_, Shared>, bill_id: Uuid) -> Result<Vec<String>, String> {
    let (bill, customer) = client.bill(bill_id).map_err(msg)?.ok_or("bill not found")?;
    let settings = receipt_settings(&client);
    let printed_at = now_text();
    receipt::receipt_lines(&receipt::ReceiptInput {
        header: &settings.header,
        footer: &settings.footer,
        width: settings.width,
        bill: &bill,
        customer_name: customer.as_deref(),
        printed_at: &printed_at,
        duplicate: false,
    })
    .map_err(|e| e.to_string())
}

/// Send a receipt to the thermal printer. Reprints are marked DUPLICATE.
#[tauri::command]
fn print_receipt(client: State<'_, Shared>, bill_id: Uuid) -> Result<(), String> {
    let printer = client
        .get_setting("printer")
        .map_err(msg)?
        .filter(|p| !p.is_empty())
        .ok_or("Set the receipt printer in Settings first.")?;
    let (bill, customer) = client.bill(bill_id).map_err(msg)?.ok_or("bill not found")?;
    let settings = receipt_settings(&client);
    let printed_at = now_text();
    let previous = client.count_print(bill_id).map_err(msg)?;
    let bytes = receipt::render_escpos(&receipt::ReceiptInput {
        header: &settings.header,
        footer: &settings.footer,
        width: settings.width,
        bill: &bill,
        customer_name: customer.as_deref(),
        printed_at: &printed_at,
        duplicate: previous > 0,
    })
    .map_err(|e| e.to_string())?;
    send_to_printer(&printer, &bytes)
}

/// Raw bytes to a printer: a device or share path (`/dev/usb/lp0`,
/// `\\localhost\POS80`) is written directly; otherwise the value is a
/// printer name (CUPS raw queue on Linux/macOS, shared printer on Windows).
fn send_to_printer(printer: &str, bytes: &[u8]) -> Result<(), String> {
    if printer.contains('/') || printer.contains('\\') {
        return std::fs::write(printer, bytes).map_err(|e| format!("printer {printer}: {e}"));
    }
    if cfg!(windows) {
        let share = format!(r"\\localhost\{printer}");
        return std::fs::write(&share, bytes).map_err(|e| format!("printer {share}: {e}"));
    }
    let file = std::env::temp_dir().join(format!("retailos-receipt-{}.bin", Uuid::now_v7()));
    std::fs::write(&file, bytes).map_err(|e| e.to_string())?;
    let status = std::process::Command::new("lp")
        .args(["-d", printer, "-o", "raw"])
        .arg(&file)
        .status()
        .map_err(|e| format!("lp: {e}"));
    let _ = std::fs::remove_file(&file);
    match status? {
        s if s.success() => Ok(()),
        s => Err(format!("lp failed: {s}")),
    }
}

#[tauri::command]
fn record_payment_by(
    client: State<'_, Shared>,
    customer_id: Uuid,
    amount: i64,
    method: PaymentMethod,
) -> Result<Uuid, String> {
    client
        .record_payment_by(customer_id, amount, method)
        .map_err(msg)
}

#[tauri::command]
fn search_products(client: State<'_, Shared>, query: String) -> Result<Vec<ProductRow>, String> {
    client.search_products(&query, 50).map_err(msg)
}

#[tauri::command]
fn find_products(
    client: State<'_, Shared>,
    query: String,
    category: Option<String>,
) -> Result<Vec<ProductRow>, String> {
    client
        .find_products(&query, category.as_deref().filter(|c| !c.is_empty()), 200)
        .map_err(msg)
}

#[tauri::command]
fn product_categories(client: State<'_, Shared>) -> Result<Vec<String>, String> {
    client.product_categories().map_err(msg)
}

#[tauri::command]
fn product_by_code(client: State<'_, Shared>, code: String) -> Result<Option<ProductRow>, String> {
    client.product_by_code(&code).map_err(msg)
}

#[tauri::command]
fn save_product(client: State<'_, Shared>, product: ProductData) -> Result<Uuid, String> {
    client.save_product(product).map_err(msg)
}

#[tauri::command]
fn sales(
    client: State<'_, Shared>,
    query: String,
    unpaid_only: bool,
) -> Result<Vec<SaleRow>, String> {
    client.sales(&query, unpaid_only).map_err(msg)
}

#[tauri::command]
fn move_stock(client: State<'_, Shared>, stock_move: StockMoveData) -> Result<Uuid, String> {
    client.move_stock(stock_move).map_err(msg)
}

#[tauri::command]
fn adjust_stock(
    client: State<'_, Shared>,
    product_id: Uuid,
    quantity: i64,
    reason: String,
    note: Option<String>,
) -> Result<Uuid, String> {
    client
        .adjust_stock(product_id, quantity, &reason, note)
        .map_err(msg)
}

#[tauri::command]
fn suppliers(client: State<'_, Shared>) -> Result<Vec<SupplierRow>, String> {
    client.suppliers().map_err(msg)
}

#[tauri::command]
fn save_supplier(client: State<'_, Shared>, supplier: SupplierData) -> Result<Uuid, String> {
    client.save_supplier(supplier).map_err(msg)
}

#[tauri::command]
fn record_purchase(client: State<'_, Shared>, purchase: PurchaseData) -> Result<Uuid, String> {
    client.record_purchase(purchase).map_err(msg)
}

#[tauri::command]
fn record_supplier_payment(
    client: State<'_, Shared>,
    supplier_id: Uuid,
    amount: i64,
    method: PaymentMethod,
) -> Result<Uuid, String> {
    client
        .record_supplier_payment(supplier_id, amount, method)
        .map_err(msg)
}

/// Online calls the UI may make, by path prefix. Everything else is refused.
const ONLINE_PATHS: &[&str] = &[
    "/v1/staff",
    "/v1/devices",
    "/v1/me/password",
    "/v1/orders",
    "/v1/notifications",
    "/v1/notification-recipients",
    "/v1/settings/whatsapp",
    "/v1/stock/movements",
    "/v1/recovery/today",
    "/v1/recovery/summary",
    "/v1/reports/insights",
    "/v1/campaigns",
    "/v1/reminders/run",
    "/v1/tasks",
    "/v1/customers",
    "/v1/integrations",
    "/v1/history/sales",
    "/v1/quotations",
    "/v1/special-orders",
];

#[tauri::command]
async fn online(
    client: State<'_, Shared>,
    method: String,
    path: String,
    body: Option<serde_json::Value>,
) -> Result<serde_json::Value, String> {
    let allowed = ONLINE_PATHS.iter().any(|p| {
        path == *p || path.starts_with(&format!("{p}/")) || path.starts_with(&format!("{p}?"))
    });
    // Only known API paths: no parent steps, encoded characters, backslashes
    // or full addresses that could reach another server or endpoint.
    // (Query values may be percent-encoded, e.g. Urdu names; the path may not.)
    let route = path.split('?').next().unwrap_or_default();
    let suspicious =
        path.contains("..") || route.contains('%') || path.contains('\\') || path.contains("://");
    if !allowed || suspicious || !["GET", "POST", "PUT"].contains(&method.as_str()) {
        return Err("not allowed".into());
    }
    client.request_json(&method, &path, body).await.map_err(msg)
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

/// Server address: `RETAILOS_API_URL` (development), then `server-url.txt` in
/// the app's data folder (change the server without reinstalling), then the
/// address built into the installer, then this computer.
fn server_url(data_dir: &std::path::Path) -> String {
    if let Ok(url) = std::env::var("RETAILOS_API_URL") {
        return url;
    }
    if let Ok(text) = std::fs::read_to_string(data_dir.join("server-url.txt")) {
        let url = text.trim();
        if url.starts_with("http://") || url.starts_with("https://") {
            return url.to_owned();
        }
    }
    option_env!("RETAILOS_DEFAULT_API_URL")
        .filter(|u| !u.is_empty())
        .unwrap_or("http://127.0.0.1:8080")
        .to_owned()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let result = tauri::Builder::default()
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let api_url = server_url(&dir);
            let client: Shared = Arc::new(Client::open(Some(&dir.join("retailos.db")), &api_url)?);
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
            set_customer_urdu_name,
            record_payment,
            create_bill,
            create_installment_sale,
            preview_schedule,
            plan_amounts,
            rejected,
            record_return,
            record_write_off,
            record_expense,
            record_handover,
            record_day_close,
            fetch_report,
            save_settings,
            get_printer,
            set_printer,
            receipt_preview,
            print_receipt,
            online,
            record_payment_by,
            search_products,
            product_by_code,
            save_product,
            adjust_stock,
            move_stock,
            sales,
            find_products,
            product_categories,
            suppliers,
            save_supplier,
            record_purchase,
            record_supplier_payment,
        ])
        .run(tauri::generate_context!());
    if let Err(err) = result {
        eprintln!("failed to start RetailOS: {err}");
        std::process::exit(1);
    }
}
