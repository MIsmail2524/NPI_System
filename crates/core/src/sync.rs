//! Sync wire format shared by the server and every client.
//! Protocol: `docs/SYNC.md`.

use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::error::{CoreError, CoreResult};
use crate::money::Paisa;
use crate::schedule::Frequency;

pub const MAX_PUSH: usize = 500;
pub const MAX_PULL: i64 = 1_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum Mutation {
    CustomerUpsert(CustomerData),
    Payment(PaymentData),
    InstallmentSale(InstallmentSaleData),
    InstallmentPayment(InstallmentPaymentData),
    Bill(BillData),
    Visit(VisitData),
    SalesReturn(ReturnData),
    WriteOff(WriteOffData),
    Expense(ExpenseData),
    AgentHandover(HandoverData),
    DayClose(DayCloseData),
    OpeningBalance(OpeningBalanceData),
    Order(OrderData),
    ProductUpsert(ProductData),
    SupplierUpsert(SupplierData),
    Purchase(PurchaseData),
    SupplierPayment(SupplierPaymentData),
    StockAdjustment(StockAdjustmentData),
    SupplierOpeningBalance(SupplierOpeningData),
    StockMove(StockMoveData),
}

/// How money was received or paid.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaymentMethod {
    #[default]
    Cash,
    /// Card, bank transfer, cheque, JazzCash / Easypaisa.
    Bank,
}

impl PaymentMethod {
    pub fn is_cash(&self) -> bool {
        *self == PaymentMethod::Cash
    }
}

fn is_zero(v: &i64) -> bool {
    *v == 0
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CustomerData {
    pub id: Uuid,
    pub name: String,
    pub phone: Option<String>,
    pub cnic: Option<String>,
    pub address: Option<String>,
    pub area: Option<String>,
    pub assigned_agent_id: Option<Uuid>,
    /// Shop's own customer number (Candela `member_no`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phone2: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub city: Option<String>,
    /// `false` blocks credit bills (managers can override). Absent = allowed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_credit: Option<bool>,
    /// Collection schedule for a credit customer (daily/weekly/15-day/monthly).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recovery_frequency: Option<Frequency>,
    /// Paisa expected per collection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recovery_amount: Option<i64>,
    /// First collection date; later ones follow the frequency.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recovery_anchor: Option<Date>,
    /// Customer agreed to WhatsApp offers and news.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub marketing_opt_in: Option<bool>,
    /// Name in Urdu. Absent keeps the saved one; empty clears it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_ur: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PaymentData {
    pub payment_id: Uuid,
    pub customer_id: Uuid,
    /// Paisa.
    pub amount: i64,
    #[serde(default, skip_serializing_if = "PaymentMethod::is_cash")]
    pub method: PaymentMethod,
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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InstallmentPaymentData {
    pub plan_id: Uuid,
    pub payment_id: Uuid,
    pub amount: i64,
    #[serde(default, skip_serializing_if = "PaymentMethod::is_cash")]
    pub method: PaymentMethod,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VisitOutcome {
    Paid,
    Partial,
    Promise,
    NotHome,
    Refused,
    Shifted,
}

impl VisitOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            VisitOutcome::Paid => "paid",
            VisitOutcome::Partial => "partial",
            VisitOutcome::Promise => "promise",
            VisitOutcome::NotHome => "not_home",
            VisitOutcome::Refused => "refused",
            VisitOutcome::Shifted => "shifted",
        }
    }
}

/// A recovery agent's visit to a customer. Money collected on the visit is a
/// separate `payment` mutation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisitData {
    pub visit_id: Uuid,
    pub customer_id: Uuid,
    pub outcome: VisitOutcome,
    /// Required for `promise`.
    pub promise_date: Option<Date>,
    /// Paisa promised.
    pub promise_amount: Option<i64>,
    pub note: Option<String>,
    /// GPS position in microdegrees (degrees × 1,000,000); no floating point.
    pub latitude_e6: Option<i32>,
    pub longitude_e6: Option<i32>,
    pub accuracy_m: Option<u32>,
}

impl VisitData {
    pub fn validate(&self) -> CoreResult<()> {
        if self.outcome == VisitOutcome::Promise && self.promise_date.is_none() {
            return Err(CoreError::Invalid("a promise needs a date"));
        }
        if self.promise_amount.is_some_and(|a| a <= 0) {
            return Err(CoreError::NonPositiveAmount);
        }
        if self.note.as_ref().is_some_and(|n| n.chars().count() > 500) {
            return Err(CoreError::Invalid("note is too long"));
        }
        match (self.latitude_e6, self.longitude_e6) {
            (None, None) => Ok(()),
            (Some(lat), Some(lng))
                if (-90_000_000..=90_000_000).contains(&lat)
                    && (-180_000_000..=180_000_000).contains(&lng) =>
            {
                Ok(())
            }
            _ => Err(CoreError::Invalid("invalid GPS position")),
        }
    }
}

/// Goods returned: either cash refunded or the customer's account reduced.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReturnData {
    pub return_id: Uuid,
    pub customer_id: Option<Uuid>,
    /// Paisa.
    pub amount: i64,
    pub refund_cash: bool,
    pub reason: String,
}

/// Owner-approved write-off of a customer's debt.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WriteOffData {
    pub write_off_id: Uuid,
    pub customer_id: Uuid,
    /// Paisa.
    pub amount: i64,
    pub reason: String,
}

/// Shop expense paid from the cash drawer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExpenseData {
    pub expense_id: Uuid,
    /// Free text, e.g. "Electricity", "Tea", "Rent".
    pub category: String,
    /// Paisa.
    pub amount: i64,
    pub note: Option<String>,
}

/// An agent hands collected cash to the shop. The server knows how much the
/// agent should be holding; any shortage needs the owner.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HandoverData {
    pub handover_id: Uuid,
    pub agent_id: Uuid,
    /// Paisa actually received at the counter.
    pub counted: i64,
}

/// Balance carried over from the previous system (owner only). Positive:
/// the customer owes; negative: the shop holds an advance.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpeningBalanceData {
    pub entry_id: Uuid,
    pub customer_id: Uuid,
    /// Paisa, non-zero.
    pub amount: i64,
}

/// An order for goods, placed by staff, an agent in the field or the
/// customer. Not money until it is billed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderData {
    pub order_id: Uuid,
    pub customer_id: Uuid,
    pub lines: Vec<OrderLine>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderLine {
    pub product_id: Option<Uuid>,
    pub description: String,
    pub quantity: i64,
    pub unit: String,
}

impl OrderData {
    pub fn validate(&self) -> CoreResult<()> {
        if self.lines.is_empty() || self.lines.len() > 100 {
            return Err(CoreError::Invalid("an order needs 1-100 lines"));
        }
        for line in &self.lines {
            let d = line.description.trim().chars().count();
            let u = line.unit.trim().chars().count();
            if d == 0 || d > 200 || u == 0 || u > 40 {
                return Err(CoreError::Invalid("each line needs a description and unit"));
            }
            if line.quantity <= 0 {
                return Err(CoreError::NonPositiveQuantity);
            }
        }
        if self
            .note
            .as_ref()
            .is_some_and(|n| n.chars().count() > 1_000)
        {
            return Err(CoreError::Invalid("note is too long"));
        }
        Ok(())
    }

    /// One-line summary for notifications, e.g. "2 dz Hinge, 1 box Screws".
    pub fn summary(&self, max_chars: usize) -> String {
        let text = self
            .lines
            .iter()
            .map(|l| format!("{} {} {}", l.quantity, l.unit.trim(), l.description.trim()))
            .collect::<Vec<_>>()
            .join(", ");
        if text.chars().count() <= max_chars {
            text
        } else {
            let cut: String = text.chars().take(max_chars.saturating_sub(1)).collect();
            format!("{cut}…")
        }
    }
}

/// End-of-day drawer count.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DayCloseData {
    pub close_id: Uuid,
    pub business_date: Date,
    /// Paisa counted in the drawer.
    pub counted_cash: i64,
    pub note: Option<String>,
}

/// Clean a phone number as typed or imported ("0300-123 4567",
/// "(0300) 1234567") to digits with an optional leading `+`. Returns `None`
/// when nothing usable is left.
pub fn clean_phone(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let plus = trimmed.starts_with('+');
    let digits: String = trimmed.chars().filter(char::is_ascii_digit).collect();
    if digits.len() < 7 || digits.len() > 15 {
        return None;
    }
    Some(if plus { format!("+{digits}") } else { digits })
}

/// Largest amount of one payment or bill: Rs 1,000,000,000 (100 crore).
/// Far above any real shop transaction; stops typos and abuse from creating
/// amounts that could overflow totals.
pub const MAX_AMOUNT: i64 = 100_000_000_000;

fn positive(amount: i64) -> CoreResult<Paisa> {
    if amount <= 0 {
        Err(CoreError::NonPositiveAmount)
    } else if amount > MAX_AMOUNT {
        Err(CoreError::Invalid("amount is more than Rs 1,000,000,000"))
    } else {
        Ok(Paisa::new(amount))
    }
}

fn reason_ok(reason: &str) -> CoreResult<()> {
    let len = reason.trim().chars().count();
    if len == 0 || len > 500 {
        return Err(CoreError::Invalid(
            "a reason is required (max 500 characters)",
        ));
    }
    Ok(())
}

/// A bill from the counter: cash, credit or partly paid.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BillData {
    /// Also the id of the ledger entry.
    pub bill_id: Uuid,
    /// Human-readable number from the device's range, e.g. `D01-000123`.
    pub number: String,
    pub customer_id: Option<Uuid>,
    pub lines: Vec<BillLine>,
    /// Paisa.
    pub discount: i64,
    /// Paisa received now in cash; the rest goes on the customer's account.
    pub paid_now: i64,
    /// Paisa received now by card / bank / wallet.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub paid_bank: i64,
    /// Name and phone of a buyer who is not a registered customer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub walk_in_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub walk_in_phone: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BillLine {
    pub product_id: Option<Uuid>,
    pub description: String,
    /// Count of `unit` (e.g. 2 dozen).
    pub quantity: i64,
    pub unit: String,
    /// Base units per `unit` (dozen = 12).
    pub unit_factor: u32,
    /// Paisa per `unit`.
    pub unit_price: i64,
}

impl BillLine {
    pub fn amount(&self) -> CoreResult<Paisa> {
        if self.quantity <= 0 {
            return Err(CoreError::NonPositiveQuantity);
        }
        if self.unit_price < 0 {
            return Err(CoreError::Invalid("price cannot be negative"));
        }
        if self.unit_factor == 0 {
            return Err(CoreError::InvalidUnitFactor);
        }
        if self.description.trim().is_empty() || self.description.len() > 200 {
            return Err(CoreError::Invalid("line needs a description"));
        }
        Paisa::new(self.unit_price).checked_mul(self.quantity)
    }

    /// Quantity in the product's base unit.
    pub fn base_quantity(&self) -> CoreResult<i64> {
        self.quantity
            .checked_mul(i64::from(self.unit_factor))
            .ok_or(CoreError::Overflow)
    }
}

impl BillData {
    /// Sum of line amounts (before discount).
    pub fn gross(&self) -> CoreResult<Paisa> {
        if self.lines.is_empty() || self.lines.len() > 500 {
            return Err(CoreError::Invalid("a bill needs 1-500 lines"));
        }
        let mut total = Paisa::ZERO;
        for line in &self.lines {
            total = total.checked_add(line.amount()?)?;
        }
        if total.get() > MAX_AMOUNT {
            return Err(CoreError::Invalid("bill is more than Rs 1,000,000,000"));
        }
        Ok(total)
    }

    /// The ledger entry for this bill.
    pub fn to_sale(&self) -> CoreResult<crate::posting::Sale> {
        if self.discount < 0 || self.paid_now < 0 || self.paid_bank < 0 {
            return Err(CoreError::Invalid("amounts cannot be negative"));
        }
        Ok(crate::posting::Sale {
            gross: self.gross()?,
            discount: Paisa::new(self.discount),
            markup: Paisa::ZERO,
            tax: Paisa::ZERO,
            paid_now: Paisa::new(self.paid_now),
            paid_bank: Paisa::new(self.paid_bank),
            customer: self.customer_id,
        })
    }
}

impl Mutation {
    /// Customer this mutation concerns, when it is in the payload. (An
    /// installment payment names only its plan.)
    pub fn customer_id(&self) -> Option<Uuid> {
        match self {
            Mutation::CustomerUpsert(c) => Some(c.id),
            Mutation::Payment(p) => Some(p.customer_id),
            Mutation::InstallmentSale(s) => Some(s.customer_id),
            Mutation::InstallmentPayment(_) => None,
            Mutation::Bill(b) => b.customer_id,
            Mutation::Visit(v) => Some(v.customer_id),
            Mutation::SalesReturn(r) => r.customer_id,
            Mutation::WriteOff(w) => Some(w.customer_id),
            Mutation::OpeningBalance(o) => Some(o.customer_id),
            Mutation::Order(o) => Some(o.customer_id),
            Mutation::ProductUpsert(_)
            | Mutation::SupplierUpsert(_)
            | Mutation::Purchase(_)
            | Mutation::SupplierPayment(_)
            | Mutation::StockAdjustment(_)
            | Mutation::SupplierOpeningBalance(_)
            | Mutation::StockMove(_) => None,
            Mutation::Expense(_) | Mutation::AgentHandover(_) | Mutation::DayClose(_) => None,
        }
    }

    /// Id of the record this mutation creates or updates.
    pub fn record_id(&self) -> Uuid {
        match self {
            Mutation::CustomerUpsert(c) => c.id,
            Mutation::Payment(p) => p.payment_id,
            Mutation::InstallmentSale(s) => s.plan_id,
            Mutation::InstallmentPayment(p) => p.payment_id,
            Mutation::Bill(b) => b.bill_id,
            Mutation::Visit(v) => v.visit_id,
            Mutation::SalesReturn(r) => r.return_id,
            Mutation::WriteOff(w) => w.write_off_id,
            Mutation::Expense(e) => e.expense_id,
            Mutation::AgentHandover(h) => h.handover_id,
            Mutation::DayClose(d) => d.close_id,
            Mutation::OpeningBalance(o) => o.entry_id,
            Mutation::Order(o) => o.order_id,
            Mutation::ProductUpsert(p) => p.id,
            Mutation::SupplierUpsert(s) => s.id,
            Mutation::Purchase(p) => p.purchase_id,
            Mutation::SupplierPayment(p) => p.payment_id,
            Mutation::StockAdjustment(a) => a.adjustment_id,
            Mutation::SupplierOpeningBalance(o) => o.entry_id,
            Mutation::StockMove(m) => m.move_id,
        }
    }

    /// Stock changes this mutation causes: (product, base units, + in / − out).
    /// Lines without a product (free text) do not move stock.
    pub fn stock_effects(&self) -> CoreResult<Vec<(Uuid, i64)>> {
        Ok(match self {
            Mutation::Bill(b) => b
                .lines
                .iter()
                .filter_map(|l| l.product_id.map(|p| l.base_quantity().map(|q| (p, -q))))
                .collect::<CoreResult<_>>()?,
            Mutation::Purchase(p) => p
                .lines
                .iter()
                .map(|l| {
                    l.quantity
                        .checked_mul(i64::from(l.unit_factor))
                        .map(|q| (l.product_id, q))
                        .ok_or(CoreError::Overflow)
                })
                .collect::<CoreResult<_>>()?,
            Mutation::StockAdjustment(a) => vec![(a.product_id, a.quantity)],
            Mutation::StockMove(m) => {
                let sign = if m.direction == StockDirection::In {
                    1
                } else {
                    -1
                };
                m.lines
                    .iter()
                    .map(|l| {
                        l.quantity
                            .checked_mul(i64::from(l.unit_factor))
                            .map(|q| (l.product_id, q * sign))
                            .ok_or(CoreError::Overflow)
                    })
                    .collect::<CoreResult<_>>()?
            }
            _ => Vec::new(),
        })
    }

    /// Change in what the customer owes (positive = owes more), computed with
    /// the same rules the server posts to the ledger.
    pub fn receivable_delta(&self) -> CoreResult<Paisa> {
        match self {
            Mutation::CustomerUpsert(_) => Ok(Paisa::ZERO),
            Mutation::Visit(v) => {
                v.validate()?;
                Ok(Paisa::ZERO)
            }
            Mutation::SalesReturn(r) => {
                reason_ok(&r.reason)?;
                let amount = positive(r.amount)?;
                match (r.refund_cash, r.customer_id) {
                    (true, _) => Ok(Paisa::ZERO),
                    (false, Some(_)) => amount.checked_neg(),
                    (false, None) => Err(CoreError::Invalid("return to account needs a customer")),
                }
            }
            Mutation::WriteOff(w) => {
                reason_ok(&w.reason)?;
                positive(w.amount)?.checked_neg()
            }
            Mutation::Expense(e) => {
                let len = e.category.trim().chars().count();
                if len == 0 || len > 60 {
                    return Err(CoreError::Invalid("expense needs a category"));
                }
                positive(e.amount)?;
                Ok(Paisa::ZERO)
            }
            Mutation::AgentHandover(h) => {
                if h.counted < 0 {
                    return Err(CoreError::Invalid("counted cash cannot be negative"));
                }
                Ok(Paisa::ZERO)
            }
            Mutation::Order(o) => {
                o.validate()?;
                Ok(Paisa::ZERO)
            }
            Mutation::ProductUpsert(p) => {
                p.validate()?;
                Ok(Paisa::ZERO)
            }
            Mutation::SupplierUpsert(s) => {
                let len = s.name.trim().chars().count();
                if len == 0 || len > 200 {
                    return Err(CoreError::Invalid("supplier needs a name"));
                }
                Ok(Paisa::ZERO)
            }
            Mutation::Purchase(p) => {
                let total = p.total()?;
                if p.paid_cash < 0 || p.paid_bank < 0 {
                    return Err(CoreError::Invalid("payments cannot be negative"));
                }
                if Paisa::new(p.paid_cash).checked_add(Paisa::new(p.paid_bank))? > total {
                    return Err(CoreError::Invalid("payment exceeds the invoice"));
                }
                Ok(Paisa::ZERO)
            }
            Mutation::SupplierPayment(p) => {
                positive(p.amount)?;
                Ok(Paisa::ZERO)
            }
            Mutation::SupplierOpeningBalance(o) => {
                if o.amount == 0 {
                    return Err(CoreError::Invalid("opening balance cannot be zero"));
                }
                Ok(Paisa::ZERO)
            }
            Mutation::StockMove(m) => {
                if m.lines.is_empty() || m.lines.len() > 500 {
                    return Err(CoreError::Invalid("a stock movement needs 1-500 lines"));
                }
                if m.lines
                    .iter()
                    .any(|l| l.quantity <= 0 || l.unit_factor == 0)
                {
                    return Err(CoreError::NonPositiveQuantity);
                }
                if m.party.as_ref().is_some_and(|p| p.chars().count() > 200)
                    || m.reference
                        .as_ref()
                        .is_some_and(|r| r.chars().count() > 100)
                {
                    return Err(CoreError::Invalid("party or reference is too long"));
                }
                if m.location
                    .as_ref()
                    .is_some_and(|l| l.trim().is_empty() || l.chars().count() > 60)
                {
                    return Err(CoreError::Invalid("stock location must be 1-60 characters"));
                }
                Ok(Paisa::ZERO)
            }
            Mutation::StockAdjustment(a) => {
                if a.quantity == 0 {
                    return Err(CoreError::Invalid("adjustment cannot be zero"));
                }
                if !["count", "damage", "opening", "return", "other"].contains(&a.reason.as_str()) {
                    return Err(CoreError::Invalid("unknown adjustment reason"));
                }
                Ok(Paisa::ZERO)
            }
            Mutation::OpeningBalance(o) => {
                if o.amount == 0 {
                    return Err(CoreError::Invalid("opening balance cannot be zero"));
                }
                Ok(Paisa::new(o.amount))
            }
            Mutation::DayClose(d) => {
                if d.counted_cash < 0 {
                    return Err(CoreError::Invalid("counted cash cannot be negative"));
                }
                Ok(Paisa::ZERO)
            }
            Mutation::Payment(PaymentData { amount, .. })
            | Mutation::InstallmentPayment(InstallmentPaymentData { amount, .. }) => {
                if *amount <= 0 {
                    return Err(CoreError::NonPositiveAmount);
                }
                Paisa::new(*amount).checked_neg()
            }
            Mutation::InstallmentSale(s) => {
                let markup = match s.markup {
                    MarkupData::Percent(bps) => {
                        crate::schedule::Markup::Percent(crate::money::Bps(bps))
                    }
                    MarkupData::Fixed(amount) => crate::schedule::Markup::Fixed(Paisa::new(amount)),
                };
                let terms = crate::schedule::PlanTerms {
                    cash_price: Paisa::new(s.cash_price),
                    markup,
                    advance: Paisa::new(s.advance),
                };
                Ok(terms.amounts()?.financed)
            }
            Mutation::Bill(b) => {
                if b.customer_id.is_none() {
                    return Ok(Paisa::ZERO);
                }
                let sale = b.to_sale()?;
                sale.net()?.checked_sub(sale.paid_total()?)
            }
        }
    }
}

/// A product in the shop's catalog.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProductData {
    pub id: Uuid,
    pub name: String,
    /// Shop's item code (Candela `Product_code`).
    pub code: Option<String>,
    #[serde(default)]
    pub barcodes: Vec<String>,
    pub category: Option<String>,
    /// e.g. "pc", "kg", "ft".
    pub base_unit: String,
    /// Paisa per base unit.
    pub retail_price: i64,
    pub wholesale_price: Option<i64>,
    pub cost_price: Option<i64>,
    /// Bigger selling units, e.g. dozen = 12, box = 100.
    #[serde(default)]
    pub pack_units: Vec<PackUnitData>,
    #[serde(default = "yes")]
    pub active: bool,
    /// Alert when stock falls to this many base units (0 = no alert).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reorder_level: Option<i64>,
    /// Name in Urdu. Absent keeps the saved one; empty clears it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_ur: Option<String>,
}

/// An optional Urdu name must fit the same 200 characters as the English one.
pub fn valid_urdu_name(name_ur: Option<&str>) -> bool {
    name_ur.is_none_or(|n| n.trim().chars().count() <= 200)
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackUnitData {
    pub name: String,
    pub factor: u32,
    /// Paisa for one pack; absent = factor × retail price.
    pub price: Option<i64>,
}

impl ProductData {
    pub fn validate(&self) -> CoreResult<()> {
        let name = self.name.trim().chars().count();
        let unit = self.base_unit.trim().chars().count();
        if name == 0 || name > 200 || unit == 0 || unit > 20 {
            return Err(CoreError::Invalid("product needs a name and a unit"));
        }
        if !valid_urdu_name(self.name_ur.as_deref()) {
            return Err(CoreError::Invalid("Urdu name is too long"));
        }
        if self.retail_price < 0
            || self.wholesale_price.is_some_and(|p| p < 0)
            || self.cost_price.is_some_and(|p| p < 0)
        {
            return Err(CoreError::Invalid("prices cannot be negative"));
        }
        if self.barcodes.len() > 20
            || self
                .barcodes
                .iter()
                .any(|b| b.trim().is_empty() || b.len() > 64)
        {
            return Err(CoreError::Invalid("invalid barcode"));
        }
        for unit in &self.pack_units {
            crate::qty::PackUnit::new(unit.name.trim(), unit.factor, unit.price.map(Paisa::new))?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupplierData {
    pub id: Uuid,
    pub name: String,
    pub phone: Option<String>,
    pub address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

/// A supplier invoice: goods into stock and money owed to the supplier.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PurchaseData {
    pub purchase_id: Uuid,
    pub supplier_id: Uuid,
    /// Supplier's own invoice number.
    pub invoice_no: Option<String>,
    pub lines: Vec<PurchaseLine>,
    /// Paisa paid now in cash / by bank; the rest is owed.
    pub paid_cash: i64,
    #[serde(default)]
    pub paid_bank: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PurchaseLine {
    pub product_id: Uuid,
    /// Count of `unit_factor`-sized units received.
    pub quantity: i64,
    #[serde(default = "one")]
    pub unit_factor: u32,
    /// Paisa per unit received.
    pub unit_cost: i64,
}

fn one() -> u32 {
    1
}

impl PurchaseData {
    pub fn total(&self) -> CoreResult<Paisa> {
        if self.lines.is_empty() || self.lines.len() > 500 {
            return Err(CoreError::Invalid("a purchase needs 1-500 lines"));
        }
        let mut total = Paisa::ZERO;
        for l in &self.lines {
            if l.quantity <= 0 || l.unit_factor == 0 {
                return Err(CoreError::NonPositiveQuantity);
            }
            if l.unit_cost < 0 {
                return Err(CoreError::Invalid("cost cannot be negative"));
            }
            total = total.checked_add(Paisa::new(l.unit_cost).checked_mul(l.quantity)?)?;
        }
        Ok(total)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupplierPaymentData {
    pub payment_id: Uuid,
    pub supplier_id: Uuid,
    pub amount: i64,
    #[serde(default, skip_serializing_if = "PaymentMethod::is_cash")]
    pub method: PaymentMethod,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupplierOpeningData {
    pub entry_id: Uuid,
    pub supplier_id: Uuid,
    /// Paisa; positive = the shop owes the supplier.
    pub amount: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StockDirection {
    In,
    Out,
}

/// Goods received or issued without a sale or supplier invoice: gate pass,
/// transfer between shops, samples, goods for own use. Every movement keeps
/// who it came from / went to and a reference number.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockMoveData {
    pub move_id: Uuid,
    pub direction: StockDirection,
    pub lines: Vec<StockMoveLine>,
    /// Person, shop or company the goods came from / went to.
    pub party: Option<String>,
    /// Gate pass, bilty or delivery note number.
    pub reference: Option<String>,
    pub note: Option<String>,
    /// Shop or godown the goods went into / came out of (shop's own names).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockMoveLine {
    pub product_id: Uuid,
    pub quantity: i64,
    #[serde(default = "one")]
    pub unit_factor: u32,
}

/// Counted stock differs from the system, damage, opening stock, etc.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockAdjustmentData {
    pub adjustment_id: Uuid,
    pub product_id: Uuid,
    /// Base units, + or −.
    pub quantity: i64,
    /// "count", "damage", "opening", "return", "other".
    pub reason: String,
    pub note: Option<String>,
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub seq: i64,
    pub entity: String,
    pub entity_id: Uuid,
    pub op: String,
    pub payload: serde_json::Value,
    pub device_id: Option<Uuid>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    /// Effect on what the customer owes (paisa), computed by the server.
    /// Lets clients show balances without re-implementing money rules.
    #[serde(default)]
    pub delta: Option<i64>,
    /// Customer the change concerns (set by the server for every change).
    #[serde(default)]
    pub customer_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PullResponse {
    pub changes: Vec<Change>,
    pub latest_seq: i64,
    pub has_more: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct StreamHint {
    pub latest_seq: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(qty: i64, price: i64) -> BillLine {
        BillLine {
            product_id: None,
            description: "Hinge".into(),
            quantity: qty,
            unit: "dz".into(),
            unit_factor: 12,
            unit_price: price,
        }
    }

    fn bill(lines: Vec<BillLine>, discount: i64, paid: i64) -> BillData {
        BillData {
            bill_id: Uuid::nil(),
            number: "D01-000001".into(),
            customer_id: Some(Uuid::nil()),
            lines,
            discount,
            paid_now: paid,
            ..BillData::default()
        }
    }

    #[test]
    fn bill_totals_and_base_quantity() {
        let b = bill(vec![line(2, 1_500), line(1, 250)], 100, 3_000);
        assert_eq!(b.gross().unwrap(), Paisa::new(3_250));
        assert_eq!(b.lines[0].base_quantity().unwrap(), 24);
        let sale = b.to_sale().unwrap();
        assert_eq!(sale.net().unwrap(), Paisa::new(3_150));
    }

    #[test]
    fn bill_validation() {
        assert!(bill(vec![], 0, 0).gross().is_err());
        assert!(bill(vec![line(0, 10)], 0, 0).gross().is_err());
        assert!(bill(vec![line(1, -1)], 0, 0).gross().is_err());
        assert!(bill(vec![line(i64::MAX, 2)], 0, 0).gross().is_err());
        assert!(bill(vec![line(1, 10)], -1, 0).to_sale().is_err());
        let mut blank = line(1, 10);
        blank.description = "  ".into();
        assert!(bill(vec![blank], 0, 0).gross().is_err());
    }

    #[test]
    fn receivable_deltas_match_posting_rules() {
        let b = bill(vec![line(2, 1_500)], 100, 1_000);
        assert_eq!(
            Mutation::Bill(b).receivable_delta().unwrap(),
            Paisa::new(1_900)
        );
        let mut cash = bill(vec![line(1, 500)], 0, 500);
        cash.customer_id = None;
        assert_eq!(
            Mutation::Bill(cash).receivable_delta().unwrap(),
            Paisa::ZERO
        );
        let pay = Mutation::Payment(PaymentData {
            payment_id: Uuid::nil(),
            customer_id: Uuid::nil(),
            amount: 700,
            method: PaymentMethod::Cash,
        });
        assert_eq!(pay.receivable_delta().unwrap(), Paisa::new(-700));
        let sale = Mutation::InstallmentSale(InstallmentSaleData {
            plan_id: Uuid::nil(),
            sale_entry_id: Uuid::nil(),
            customer_id: Uuid::nil(),
            cash_price: 5_000_000,
            markup: MarkupData::Percent(2_000),
            advance: 1_000_000,
            installments: 10,
            frequency: Frequency::Monthly,
            first_due: Date::MIN,
        });
        assert_eq!(sale.receivable_delta().unwrap(), Paisa::new(5_000_000));
        let bad = Mutation::Payment(PaymentData {
            payment_id: Uuid::nil(),
            customer_id: Uuid::nil(),
            amount: 0,
            method: PaymentMethod::Cash,
        });
        assert!(bad.receivable_delta().is_err());
    }

    #[test]
    fn visit_validation() {
        let visit = VisitData {
            visit_id: Uuid::nil(),
            customer_id: Uuid::nil(),
            outcome: VisitOutcome::Promise,
            promise_date: None,
            promise_amount: Some(1_000),
            note: None,
            latitude_e6: Some(24_860_734),
            longitude_e6: Some(67_001_137),
            accuracy_m: Some(15),
        };
        assert!(visit.validate().is_err());
        let ok = VisitData {
            promise_date: Some(Date::MIN),
            ..visit.clone()
        };
        assert!(ok.validate().is_ok());
        assert_eq!(
            Mutation::Visit(ok.clone()).receivable_delta().unwrap(),
            Paisa::ZERO
        );
        assert!(
            VisitData {
                latitude_e6: Some(91_000_000),
                ..ok.clone()
            }
            .validate()
            .is_err()
        );
        assert!(
            VisitData {
                longitude_e6: None,
                ..ok.clone()
            }
            .validate()
            .is_err()
        );
        assert!(
            VisitData {
                promise_amount: Some(0),
                ..ok.clone()
            }
            .validate()
            .is_err()
        );
        assert!(
            VisitData {
                note: Some("x".repeat(501)),
                ..ok
            }
            .validate()
            .is_err()
        );
    }

    #[test]
    fn shop_operation_deltas() {
        let c = Some(Uuid::nil());
        let ret = |refund_cash, customer_id| {
            Mutation::SalesReturn(ReturnData {
                return_id: Uuid::nil(),
                customer_id,
                amount: 400,
                refund_cash,
                reason: "Wrong size".into(),
            })
            .receivable_delta()
        };
        assert_eq!(ret(false, c).unwrap(), Paisa::new(-400));
        assert_eq!(ret(true, None).unwrap(), Paisa::ZERO);
        assert!(ret(false, None).is_err());
        let w = Mutation::WriteOff(WriteOffData {
            write_off_id: Uuid::nil(),
            customer_id: Uuid::nil(),
            amount: 900,
            reason: " ".into(),
        });
        assert!(w.receivable_delta().is_err());
        let e = Mutation::Expense(ExpenseData {
            expense_id: Uuid::nil(),
            category: "Tea".into(),
            amount: 150,
            note: None,
        });
        assert_eq!(e.receivable_delta().unwrap(), Paisa::ZERO);
        assert_eq!(e.customer_id(), None);
    }

    #[test]
    fn order_validation_and_summary() {
        let line = |q: i64, d: &str| OrderLine {
            product_id: None,
            description: d.into(),
            quantity: q,
            unit: "dz".into(),
        };
        let order = OrderData {
            order_id: Uuid::nil(),
            customer_id: Uuid::nil(),
            lines: vec![line(2, "Hinge"), line(1, "Screws")],
            note: None,
        };
        assert!(order.validate().is_ok());
        assert_eq!(order.summary(100), "2 dz Hinge, 1 dz Screws");
        assert_eq!(order.summary(10), "2 dz Hing…");
        assert!(
            OrderData {
                lines: vec![],
                ..order.clone()
            }
            .validate()
            .is_err()
        );
        assert!(
            OrderData {
                lines: vec![line(0, "X")],
                ..order.clone()
            }
            .validate()
            .is_err()
        );
        assert!(
            OrderData {
                lines: vec![line(1, " ")],
                ..order
            }
            .validate()
            .is_err()
        );
    }

    #[test]
    fn phones_are_cleaned_not_rejected() {
        assert_eq!(clean_phone("0300-123 4567").as_deref(), Some("03001234567"));
        assert_eq!(
            clean_phone("(0300) 1234567").as_deref(),
            Some("03001234567")
        );
        assert_eq!(
            clean_phone(" +92 300 1234567 ").as_deref(),
            Some("+923001234567")
        );
        assert_eq!(clean_phone("n/a"), None);
        assert_eq!(clean_phone("123"), None);
    }

    #[test]
    fn bills_with_bank_payment_and_stock_effects() {
        let product = Uuid::from_u128(9);
        let mut b = bill(vec![line(2, 1_500)], 0, 1_000);
        b.paid_bank = 1_500;
        b.lines[0].product_id = Some(product);
        let m = Mutation::Bill(b);
        assert_eq!(m.receivable_delta().unwrap(), Paisa::new(500));
        assert_eq!(m.stock_effects().unwrap(), vec![(product, -24)]);

        let purchase = Mutation::Purchase(PurchaseData {
            purchase_id: Uuid::nil(),
            supplier_id: Uuid::nil(),
            invoice_no: None,
            lines: vec![PurchaseLine {
                product_id: product,
                quantity: 3,
                unit_factor: 12,
                unit_cost: 1_000,
            }],
            paid_cash: 0,
            paid_bank: 0,
        });
        assert_eq!(purchase.stock_effects().unwrap(), vec![(product, 36)]);
        assert_eq!(purchase.receivable_delta().unwrap(), Paisa::ZERO);
    }

    #[test]
    fn new_optional_fields_do_not_change_old_json() {
        let pay = PaymentData {
            payment_id: Uuid::nil(),
            customer_id: Uuid::nil(),
            amount: 5,
            method: PaymentMethod::Cash,
        };
        let json = serde_json::to_value(&pay).unwrap();
        assert!(json.get("method").is_none());
        let old: PaymentData = serde_json::from_str(
            r#"{"payment_id":"00000000-0000-0000-0000-000000000000","customer_id":"00000000-0000-0000-0000-000000000000","amount":5}"#,
        )
        .unwrap();
        assert_eq!(old.method, PaymentMethod::Cash);
    }

    #[test]
    fn stock_moves_in_and_out() {
        let p = Uuid::from_u128(5);
        let mv = |direction, quantity| {
            Mutation::StockMove(StockMoveData {
                move_id: Uuid::nil(),
                direction,
                lines: vec![StockMoveLine {
                    product_id: p,
                    quantity,
                    unit_factor: 12,
                }],
                party: Some("Branch 2".into()),
                reference: Some("GP-17".into()),
                note: None,
                location: None,
            })
        };
        assert_eq!(
            mv(StockDirection::In, 2).stock_effects().unwrap(),
            vec![(p, 24)]
        );
        assert_eq!(
            mv(StockDirection::Out, 1).stock_effects().unwrap(),
            vec![(p, -12)]
        );
        assert!(mv(StockDirection::Out, 0).receivable_delta().is_err());
        assert_eq!(
            mv(StockDirection::In, 1).receivable_delta().unwrap(),
            Paisa::ZERO
        );
    }

    #[test]
    fn product_validation() {
        let p = ProductData {
            id: Uuid::nil(),
            name: "Hinge".into(),
            code: Some("H-1".into()),
            barcodes: vec!["8961234567890".into()],
            category: None,
            base_unit: "pc".into(),
            retail_price: 1_500,
            wholesale_price: None,
            cost_price: Some(1_100),
            pack_units: vec![PackUnitData {
                name: "dz".into(),
                factor: 12,
                price: Some(16_000),
            }],
            active: true,
            reorder_level: None,
            name_ur: Some("قبضہ".into()),
        };
        assert!(p.validate().is_ok());
        assert!(
            ProductData {
                name_ur: Some("ق".repeat(201)),
                ..p.clone()
            }
            .validate()
            .is_err()
        );
        assert!(
            ProductData {
                retail_price: -1,
                ..p.clone()
            }
            .validate()
            .is_err()
        );
        assert!(
            ProductData {
                pack_units: vec![PackUnitData {
                    name: "x".into(),
                    factor: 0,
                    price: None
                }],
                ..p.clone()
            }
            .validate()
            .is_err()
        );
        assert!(
            ProductData {
                barcodes: vec![" ".into()],
                ..p
            }
            .validate()
            .is_err()
        );
    }

    #[test]
    fn mutation_wire_format_is_stable() {
        let item = PushItem {
            idempotency_key: Uuid::nil(),
            occurred_at: OffsetDateTime::UNIX_EPOCH,
            mutation: Mutation::Payment(PaymentData {
                payment_id: Uuid::nil(),
                customer_id: Uuid::nil(),
                amount: 500,
                method: PaymentMethod::Cash,
            }),
        };
        let json = serde_json::to_value(&item).unwrap();
        assert_eq!(json["mutation"]["type"], "payment");
        assert_eq!(json["mutation"]["data"]["amount"], 500);
        assert_eq!(json["occurred_at"], "1970-01-01T00:00:00Z");
        let back: PushItem = serde_json::from_value(json).unwrap();
        assert_eq!(back.idempotency_key, Uuid::nil());
    }

    #[test]
    fn amounts_have_a_ceiling() {
        assert!(positive(MAX_AMOUNT).is_ok());
        assert!(positive(MAX_AMOUNT + 1).is_err());
        assert!(positive(0).is_err());
    }
}
