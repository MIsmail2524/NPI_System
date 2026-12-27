//! Offline-first client core shared by RetailOS apps.
//!
//! Every command works offline: it validates with the shared `retailos-core`
//! rules, updates the local store and queues a mutation. [`Client::sync`]
//! pushes queued mutations and pulls everyone else's changes.

pub mod api;
pub mod error;
pub mod store;

use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use retailos_core::schedule::Frequency;
use retailos_core::sync::{
    BillData, BillLine, CustomerData, DayCloseData, ExpenseData, HandoverData,
    InstallmentPaymentData, InstallmentSaleData, MAX_PUSH, MarkupData, Mutation, PaymentData,
    PushItem, ReturnData, SupplierPaymentData, WriteOffData,
};
pub use retailos_core::sync::{
    PackUnitData, PaymentMethod, ProductData, PurchaseData, PurchaseLine, StockAdjustmentData,
    StockDirection, StockMoveData, StockMoveLine, SupplierData,
};
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

pub use api::{Api, Session};
pub use error::{ClientError, ClientResult};
pub use store::{
    CustomerRow, ProductRow, RejectedItem, SaleRow, StatementLine, Store, SupplierRow,
};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CustomerInput {
    /// `None` creates a new customer.
    pub id: Option<Uuid>,
    pub name: String,
    pub phone: Option<String>,
    pub cnic: Option<String>,
    pub address: Option<String>,
    pub area: Option<String>,
    pub assigned_agent_id: Option<Uuid>,
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default)]
    pub phone2: Option<String>,
    #[serde(default)]
    pub city: Option<String>,
    #[serde(default)]
    pub allow_credit: Option<bool>,
    /// Collection schedule for credit customers; `None` keeps the current one.
    #[serde(default)]
    pub recovery_frequency: Option<Frequency>,
    #[serde(default)]
    pub recovery_amount: Option<i64>,
    #[serde(default)]
    pub recovery_anchor: Option<Date>,
    /// Marketing consent; `None` keeps the current answer.
    #[serde(default)]
    pub marketing_opt_in: Option<bool>,
    /// Name in Urdu; `None` keeps the saved one, empty clears it.
    #[serde(default)]
    pub name_ur: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BillInput {
    pub customer_id: Option<Uuid>,
    pub lines: Vec<BillLine>,
    pub discount: i64,
    /// Cash received now.
    pub paid_now: i64,
    /// Card / bank / wallet received now.
    #[serde(default)]
    pub paid_bank: i64,
    #[serde(default)]
    pub walk_in_name: Option<String>,
    #[serde(default)]
    pub walk_in_phone: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallmentInput {
    pub customer_id: Uuid,
    pub cash_price: i64,
    pub markup: MarkupData,
    pub advance: i64,
    pub installments: u32,
    pub frequency: Frequency,
    pub first_due: Date,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncReport {
    pub pushed: usize,
    pub rejected: usize,
    pub pulled: usize,
    pub cursor: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    pub logged_in: bool,
    pub pending: i64,
    pub rejected: usize,
    pub cursor: i64,
}

pub struct Client {
    store: Mutex<Store>,
    api: Api,
}

impl Client {
    /// `db_path: None` keeps data in memory (tests).
    pub fn open(db_path: Option<&Path>, base_url: &str) -> ClientResult<Self> {
        let store = match db_path {
            Some(path) => Store::open(path)?,
            None => Store::open_in_memory()?,
        };
        Ok(Self {
            store: Mutex::new(store),
            api: Api::new(base_url)?,
        })
    }

    fn store(&self) -> ClientResult<MutexGuard<'_, Store>> {
        self.store
            .lock()
            .map_err(|_| ClientError::Corrupt("local store lock poisoned".into()))
    }

    // ------------------------------------------------------------ session

    pub async fn login(
        &self,
        shop_code: &str,
        phone: &str,
        password: &str,
        device_name: &str,
    ) -> ClientResult<Session> {
        let device_id = self.store()?.device_id()?;
        let session = self
            .api
            .login(shop_code, phone, password, device_id, device_name)
            .await?;
        self.store()?.set_bill_prefix(&session.device.bill_prefix)?;
        Ok(session)
    }

    pub async fn logout(&self) -> ClientResult<()> {
        self.api.logout().await
    }

    pub fn session(&self) -> Option<Session> {
        self.api.session()
    }

    // ------------------------------------------------------------ reads

    pub fn search_customers(&self, query: &str, limit: u32) -> ClientResult<Vec<CustomerRow>> {
        self.store()?.search_customers(query, limit.clamp(1, 500))
    }

    pub fn customer(&self, id: Uuid) -> ClientResult<Option<CustomerRow>> {
        self.store()?.customer(id)
    }

    pub fn statement(&self, customer: Uuid) -> ClientResult<Vec<StatementLine>> {
        self.store()?.statement(customer)
    }

    /// Bills for the sales list (newest first).
    pub fn sales(&self, query: &str, unpaid_only: bool) -> ClientResult<Vec<SaleRow>> {
        self.store()?.sales(query, unpaid_only, 300)
    }

    pub fn status(&self) -> ClientResult<Status> {
        let store = self.store()?;
        Ok(Status {
            logged_in: self.api.session().is_some(),
            pending: store.pending_count()?,
            rejected: store.rejected()?.len(),
            cursor: store.cursor()?,
        })
    }

    pub fn rejected(&self) -> ClientResult<Vec<RejectedItem>> {
        self.store()?.rejected()
    }

    // ------------------------------------------------------------ writes (offline)

    fn record(&self, mutation: Mutation) -> ClientResult<()> {
        let item = PushItem {
            idempotency_key: Uuid::now_v7(),
            occurred_at: OffsetDateTime::now_utc(),
            mutation,
        };
        self.store()?.record(&item)
    }

    pub fn save_customer(&self, input: CustomerInput) -> ClientResult<Uuid> {
        let name = input.name.trim();
        if name.is_empty() || name.chars().count() > 200 {
            return Err(ClientError::Invalid("customer name is required".into()));
        }
        if !retailos_core::sync::valid_urdu_name(input.name_ur.as_deref()) {
            return Err(ClientError::Invalid("Urdu name is too long".into()));
        }
        let id = input.id.unwrap_or_else(Uuid::now_v7);
        let clean = |v: Option<String>| v.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
        self.record(Mutation::CustomerUpsert(CustomerData {
            id,
            name: name.to_owned(),
            phone: clean(input.phone),
            cnic: clean(input.cnic),
            address: clean(input.address),
            area: clean(input.area),
            assigned_agent_id: input.assigned_agent_id,
            code: clean(input.code),
            phone2: clean(input.phone2),
            city: clean(input.city),
            allow_credit: input.allow_credit,
            recovery_frequency: input.recovery_frequency,
            recovery_amount: input.recovery_amount.filter(|a| *a > 0),
            recovery_anchor: input.recovery_anchor,
            marketing_opt_in: input.marketing_opt_in,
            // Sent even when empty, so clearing the Urdu name reaches the server.
            name_ur: input.name_ur.map(|n| n.trim().to_owned()),
        }))?;
        Ok(id)
    }

    /// Give an existing customer an Urdu name (empty clears it); every other
    /// detail is sent as this device has it, so nothing else changes.
    pub fn set_customer_urdu_name(&self, id: Uuid, name_ur: &str) -> ClientResult<()> {
        let name_ur = name_ur.trim();
        if !retailos_core::sync::valid_urdu_name(Some(name_ur)) {
            return Err(ClientError::Invalid("Urdu name is too long".into()));
        }
        let mut data = self
            .store()?
            .customer_data(id)?
            .ok_or_else(|| ClientError::Invalid("unknown customer".into()))?;
        data.name_ur = Some(name_ur.to_owned());
        self.record(Mutation::CustomerUpsert(data))
    }

    pub fn record_payment(&self, customer_id: Uuid, amount: i64) -> ClientResult<Uuid> {
        self.record_payment_by(customer_id, amount, PaymentMethod::Cash)
    }

    pub fn record_payment_by(
        &self,
        customer_id: Uuid,
        amount: i64,
        method: PaymentMethod,
    ) -> ClientResult<Uuid> {
        let payment_id = Uuid::now_v7();
        self.record(Mutation::Payment(PaymentData {
            payment_id,
            customer_id,
            amount,
            method,
        }))?;
        Ok(payment_id)
    }

    /// Returns the bill id and its printed number.
    pub fn create_bill(&self, input: BillInput) -> ClientResult<(Uuid, String)> {
        let bill_id = Uuid::now_v7();
        let mut data = BillData {
            bill_id,
            number: String::new(),
            customer_id: input.customer_id,
            lines: input.lines,
            discount: input.discount,
            paid_now: input.paid_now,
            paid_bank: input.paid_bank,
            walk_in_name: input
                .walk_in_name
                .map(|n| n.trim().to_owned())
                .filter(|n| !n.is_empty()),
            walk_in_phone: input
                .walk_in_phone
                .as_deref()
                .and_then(retailos_core::sync::clean_phone),
        };
        // Validate before consuming a bill number.
        Mutation::Bill(data.clone()).receivable_delta()?;
        let sale = data.to_sale()?;
        retailos_core::posting::sale(bill_id, &sale)?;
        data.number = self.store()?.next_bill_number()?;
        let number = data.number.clone();
        self.record(Mutation::Bill(data))?;
        Ok((bill_id, number))
    }

    pub fn create_installment_sale(&self, input: InstallmentInput) -> ClientResult<Uuid> {
        let plan_id = Uuid::now_v7();
        let data = InstallmentSaleData {
            plan_id,
            sale_entry_id: Uuid::now_v7(),
            customer_id: input.customer_id,
            cash_price: input.cash_price,
            markup: input.markup,
            advance: input.advance,
            installments: input.installments,
            frequency: input.frequency,
            first_due: input.first_due,
        };
        let terms_check = Mutation::InstallmentSale(data.clone());
        let financed = terms_check.receivable_delta()?;
        retailos_core::schedule::generate(
            financed,
            input.installments,
            input.frequency,
            input.first_due,
        )?;
        self.record(terms_check)?;
        Ok(plan_id)
    }

    pub fn record_installment_payment(&self, plan_id: Uuid, amount: i64) -> ClientResult<Uuid> {
        let payment_id = Uuid::now_v7();
        self.record(Mutation::InstallmentPayment(InstallmentPaymentData {
            plan_id,
            payment_id,
            amount,
            method: PaymentMethod::Cash,
        }))?;
        Ok(payment_id)
    }

    pub fn record_return(
        &self,
        customer_id: Option<Uuid>,
        amount: i64,
        refund_cash: bool,
        reason: &str,
    ) -> ClientResult<Uuid> {
        let return_id = Uuid::now_v7();
        self.record(Mutation::SalesReturn(ReturnData {
            return_id,
            customer_id,
            amount,
            refund_cash,
            reason: reason.trim().to_owned(),
        }))?;
        Ok(return_id)
    }

    pub fn record_write_off(
        &self,
        customer_id: Uuid,
        amount: i64,
        reason: &str,
    ) -> ClientResult<Uuid> {
        let write_off_id = Uuid::now_v7();
        self.record(Mutation::WriteOff(WriteOffData {
            write_off_id,
            customer_id,
            amount,
            reason: reason.trim().to_owned(),
        }))?;
        Ok(write_off_id)
    }

    pub fn record_expense(
        &self,
        category: &str,
        amount: i64,
        note: Option<String>,
    ) -> ClientResult<Uuid> {
        let expense_id = Uuid::now_v7();
        self.record(Mutation::Expense(ExpenseData {
            expense_id,
            category: category.trim().to_owned(),
            amount,
            note: note.map(|n| n.trim().to_owned()).filter(|n| !n.is_empty()),
        }))?;
        Ok(expense_id)
    }

    pub fn record_handover(&self, agent_id: Uuid, counted: i64) -> ClientResult<Uuid> {
        let handover_id = Uuid::now_v7();
        self.record(Mutation::AgentHandover(HandoverData {
            handover_id,
            agent_id,
            counted,
        }))?;
        Ok(handover_id)
    }

    pub fn record_day_close(
        &self,
        business_date: Date,
        counted_cash: i64,
        note: Option<String>,
    ) -> ClientResult<Uuid> {
        let close_id = Uuid::now_v7();
        self.record(Mutation::DayClose(DayCloseData {
            close_id,
            business_date,
            counted_cash,
            note,
        }))?;
        Ok(close_id)
    }

    pub fn bill(&self, bill_id: Uuid) -> ClientResult<Option<(BillData, Option<String>)>> {
        self.store()?.bill(bill_id)
    }

    pub fn count_print(&self, id: Uuid) -> ClientResult<u32> {
        self.store()?.count_print(id)
    }

    pub fn get_setting(&self, key: &str) -> ClientResult<Option<String>> {
        self.store()?.get_setting(key)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> ClientResult<()> {
        self.store()?.set_setting(key, value)
    }

    /// Online-only read (reports, settings).
    pub async fn get_json(&self, path: &str) -> ClientResult<serde_json::Value> {
        self.api.get_json(path).await
    }

    // ------------------------------------------------------------ catalog, stock, suppliers

    /// Create or update a product (owner, manager). `None` id creates one.
    pub fn save_product(&self, mut product: ProductData) -> ClientResult<Uuid> {
        if product.id.is_nil() {
            product.id = Uuid::now_v7();
        }
        product.name = product.name.trim().to_owned();
        product.name_ur = product.name_ur.map(|n| n.trim().to_owned());
        product.barcodes = product
            .barcodes
            .iter()
            .map(|b| b.trim().to_owned())
            .filter(|b| !b.is_empty())
            .collect();
        let id = product.id;
        self.record(Mutation::ProductUpsert(product))?;
        Ok(id)
    }

    pub fn search_products(&self, query: &str, limit: u32) -> ClientResult<Vec<ProductRow>> {
        self.store()?.search_products(query, limit.clamp(1, 200))
    }

    /// Search within an optional category (filters on product screens).
    pub fn find_products(
        &self,
        query: &str,
        category: Option<&str>,
        limit: u32,
    ) -> ClientResult<Vec<ProductRow>> {
        self.store()?
            .find_products(query, category, limit.clamp(1, 500))
    }

    pub fn product_categories(&self) -> ClientResult<Vec<String>> {
        self.store()?.product_categories()
    }

    /// Exact barcode or item-code match, for scanners.
    pub fn product_by_code(&self, code: &str) -> ClientResult<Option<ProductRow>> {
        self.store()?.product_by_code(code.trim())
    }

    pub fn save_supplier(&self, mut supplier: SupplierData) -> ClientResult<Uuid> {
        if supplier.id.is_nil() {
            supplier.id = Uuid::now_v7();
        }
        supplier.name = supplier.name.trim().to_owned();
        supplier.phone = supplier
            .phone
            .as_deref()
            .and_then(retailos_core::sync::clean_phone);
        let id = supplier.id;
        self.record(Mutation::SupplierUpsert(supplier))?;
        Ok(id)
    }

    pub fn suppliers(&self) -> ClientResult<Vec<SupplierRow>> {
        self.store()?.suppliers()
    }

    pub fn record_purchase(&self, mut purchase: PurchaseData) -> ClientResult<Uuid> {
        if purchase.purchase_id.is_nil() {
            purchase.purchase_id = Uuid::now_v7();
        }
        let id = purchase.purchase_id;
        self.record(Mutation::Purchase(purchase))?;
        Ok(id)
    }

    pub fn record_supplier_payment(
        &self,
        supplier_id: Uuid,
        amount: i64,
        method: PaymentMethod,
    ) -> ClientResult<Uuid> {
        let payment_id = Uuid::now_v7();
        self.record(Mutation::SupplierPayment(SupplierPaymentData {
            payment_id,
            supplier_id,
            amount,
            method,
        }))?;
        Ok(payment_id)
    }

    pub fn adjust_stock(
        &self,
        product_id: Uuid,
        quantity: i64,
        reason: &str,
        note: Option<String>,
    ) -> ClientResult<Uuid> {
        let adjustment_id = Uuid::now_v7();
        self.record(Mutation::StockAdjustment(StockAdjustmentData {
            adjustment_id,
            product_id,
            quantity,
            reason: reason.to_owned(),
            note,
        }))?;
        Ok(adjustment_id)
    }

    /// Goods received or sent out without an invoice (works offline).
    pub fn move_stock(&self, input: StockMoveData) -> ClientResult<Uuid> {
        let clean = |v: Option<String>| v.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
        let data = StockMoveData {
            move_id: Uuid::now_v7(),
            party: clean(input.party),
            reference: clean(input.reference),
            note: clean(input.note),
            ..input
        };
        let move_id = data.move_id;
        self.record(Mutation::StockMove(data))?;
        Ok(move_id)
    }

    /// Online-only call (staff, devices, orders, notifications).
    pub async fn request_json(
        &self,
        method: &str,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> ClientResult<serde_json::Value> {
        let method = reqwest::Method::from_bytes(method.as_bytes())
            .map_err(|_| ClientError::Invalid("bad method".into()))?;
        self.api.request_json(method, path, body).await
    }

    /// Online-only write (settings).
    pub async fn put_json(
        &self,
        path: &str,
        body: serde_json::Value,
    ) -> ClientResult<serde_json::Value> {
        self.api.put_json(path, body).await
    }

    // ------------------------------------------------------------ sync

    /// Push everything queued, then pull until up to date. Safe to call at
    /// any time; an interrupted sync resumes where it stopped.
    pub async fn sync(&self) -> ClientResult<SyncReport> {
        let mut report = SyncReport::default();
        loop {
            let batch = self.store()?.pending(MAX_PUSH)?;
            if batch.is_empty() {
                break;
            }
            let response = self.api.push(&batch).await?;
            report.pushed += batch.len();
            report.rejected += response
                .results
                .iter()
                .filter(|r| r.status == retailos_core::sync::ItemStatus::Rejected)
                .count();
            let before = self.store()?.pending_count()?;
            self.store()?
                .apply_push_results(&batch, &response.results)?;
            if self.store()?.pending_count()? >= before {
                return Err(ClientError::Invalid(
                    "server did not acknowledge pushed changes".into(),
                ));
            }
        }
        loop {
            let since = self.store()?.cursor()?;
            let page = self.api.pull(since).await?;
            report.pulled += page.changes.len();
            self.store()?.apply_changes(&page.changes)?;
            if !page.has_more {
                break;
            }
        }
        report.cursor = self.store()?.cursor()?;
        Ok(report)
    }
}
