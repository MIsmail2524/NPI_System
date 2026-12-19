//! Posting rules: the one place that decides which accounts each business
//! event touches. Server and desktop both build entries through these.

use uuid::Uuid;

use crate::error::{CoreError, CoreResult};
use crate::ledger::{Account, EntryKind, JournalEntry, Posting};
use crate::money::Paisa;

/// Where money was received.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Till {
    /// Shop cash drawer.
    Shop,
    /// A recovery agent's cash in hand.
    Agent(Uuid),
    /// Card, bank transfer, cheque or mobile wallet into the shop's account.
    Bank,
}

impl Till {
    fn account(self) -> Account {
        match self {
            Till::Shop => Account::Cash,
            Till::Agent(agent) => Account::AgentCash(agent),
            Till::Bank => Account::Bank,
        }
    }
}

/// A bill: goods at `gross` (cash price), less `discount`, plus `markup`
/// (installment sales) and `tax`, of which `paid_now` is received in cash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sale {
    pub gross: Paisa,
    pub discount: Paisa,
    pub markup: Paisa,
    pub tax: Paisa,
    /// Cash received now.
    pub paid_now: Paisa,
    /// Card / bank / wallet received now.
    pub paid_bank: Paisa,
    /// Required when anything is left unpaid.
    pub customer: Option<Uuid>,
}

impl Sale {
    /// Total received now, cash and bank.
    pub fn paid_total(&self) -> CoreResult<Paisa> {
        self.paid_now.checked_add(self.paid_bank)
    }

    /// Amount the customer must pay in total.
    pub fn net(&self) -> CoreResult<Paisa> {
        self.gross
            .checked_sub(self.discount)?
            .checked_add(self.markup)?
            .checked_add(self.tax)
    }
}

fn push_if_positive(postings: &mut Vec<Posting>, posting: Posting) {
    if posting.amount.is_positive() {
        postings.push(posting);
    }
}

pub fn sale(id: Uuid, s: &Sale) -> CoreResult<JournalEntry> {
    for amount in [s.discount, s.markup, s.tax, s.paid_now, s.paid_bank] {
        if amount.is_negative() {
            return Err(CoreError::Invalid("sale amounts cannot be negative"));
        }
    }
    if !s.gross.is_positive() {
        return Err(CoreError::NonPositiveAmount);
    }
    if s.discount > s.gross {
        return Err(CoreError::Invalid("discount cannot exceed the bill"));
    }
    let net = s.net()?;
    let paid = s.paid_total()?;
    if paid > net {
        return Err(CoreError::Invalid(
            "payment exceeds the bill; record change separately",
        ));
    }
    let on_credit = net.checked_sub(paid)?;
    let mut postings = Vec::with_capacity(7);
    push_if_positive(&mut postings, Posting::debit(Account::Cash, s.paid_now));
    push_if_positive(&mut postings, Posting::debit(Account::Bank, s.paid_bank));
    if on_credit.is_positive() {
        let customer = s
            .customer
            .ok_or(CoreError::Invalid("credit sale needs a customer"))?;
        postings.push(Posting::debit(
            Account::CustomerReceivable(customer),
            on_credit,
        ));
    }
    push_if_positive(
        &mut postings,
        Posting::debit(Account::DiscountAllowed, s.discount),
    );
    postings.push(Posting::credit(Account::Sales, s.gross));
    push_if_positive(
        &mut postings,
        Posting::credit(Account::InstallmentMarkup, s.markup),
    );
    push_if_positive(&mut postings, Posting::credit(Account::TaxPayable, s.tax));
    JournalEntry::new(id, EntryKind::Sale, postings)
}

/// Customer pays towards what they owe.
pub fn payment(id: Uuid, customer: Uuid, amount: Paisa, till: Till) -> CoreResult<JournalEntry> {
    JournalEntry::new(
        id,
        EntryKind::Payment,
        vec![
            Posting::debit(till.account(), amount),
            Posting::credit(Account::CustomerReceivable(customer), amount),
        ],
    )
}

/// Agent hands collected cash to the shop. `counted` is what the shop
/// actually received; any shortage against `expected` is posted to
/// [`Account::CashShortage`] — callers must hold owner approval for that.
pub fn agent_handover(
    id: Uuid,
    agent: Uuid,
    expected: Paisa,
    counted: Paisa,
) -> CoreResult<JournalEntry> {
    if counted.is_negative() || !expected.is_positive() {
        return Err(CoreError::NonPositiveAmount);
    }
    if counted > expected {
        return Err(CoreError::Invalid(
            "counted cash exceeds agent balance; record the excess as a payment first",
        ));
    }
    let shortage = expected.checked_sub(counted)?;
    let mut postings = Vec::with_capacity(3);
    push_if_positive(&mut postings, Posting::debit(Account::Cash, counted));
    push_if_positive(
        &mut postings,
        Posting::debit(Account::CashShortage, shortage),
    );
    postings.push(Posting::credit(Account::AgentCash(agent), expected));
    JournalEntry::new(id, EntryKind::AgentHandover, postings)
}

/// Goods returned: reduce what the customer owes, or refund cash.
pub fn sales_return(
    id: Uuid,
    amount: Paisa,
    refund_cash: bool,
    customer: Option<Uuid>,
) -> CoreResult<JournalEntry> {
    let credit_account = if refund_cash {
        Account::Cash
    } else {
        Account::CustomerReceivable(
            customer.ok_or(CoreError::Invalid("return to account needs a customer"))?,
        )
    };
    JournalEntry::new(
        id,
        EntryKind::SalesReturn,
        vec![
            Posting::debit(Account::SalesReturns, amount),
            Posting::credit(credit_account, amount),
        ],
    )
}

/// Owner-approved write-off of a customer's debt.
pub fn write_off(id: Uuid, customer: Uuid, amount: Paisa) -> CoreResult<JournalEntry> {
    JournalEntry::new(
        id,
        EntryKind::WriteOff,
        vec![
            Posting::debit(Account::BadDebt, amount),
            Posting::credit(Account::CustomerReceivable(customer), amount),
        ],
    )
}

/// Opening balance imported from the previous system. Positive: the
/// customer owes `amount`; negative: the shop holds the customer's advance.
/// Balanced against opening equity, never against sales.
pub fn opening_balance(id: Uuid, customer: Uuid, amount: Paisa) -> CoreResult<JournalEntry> {
    let receivable = Account::CustomerReceivable(customer);
    let postings = if amount.is_negative() {
        let advance = amount.checked_neg()?;
        vec![
            Posting::debit(Account::OpeningEquity, advance),
            Posting::credit(receivable, advance),
        ]
    } else {
        vec![
            Posting::debit(receivable, amount),
            Posting::credit(Account::OpeningEquity, amount),
        ]
    };
    JournalEntry::new(id, EntryKind::OpeningBalance, postings)
}

/// Shop expense paid in cash.
pub fn expense(id: Uuid, category: Uuid, amount: Paisa) -> CoreResult<JournalEntry> {
    JournalEntry::new(
        id,
        EntryKind::Expense,
        vec![
            Posting::debit(Account::Expense(category), amount),
            Posting::credit(Account::Cash, amount),
        ],
    )
}

/// Day-end cash count. `counted` minus `expected` is posted against the
/// cash-shortage account (a shortage increases it, an excess reduces it).
/// Returns `None` when the drawer matches.
pub fn cash_count_adjustment(
    id: Uuid,
    expected: Paisa,
    counted: Paisa,
) -> CoreResult<Option<JournalEntry>> {
    if counted.is_negative() {
        return Err(CoreError::Invalid("counted cash cannot be negative"));
    }
    let diff = counted.checked_sub(expected)?;
    if diff == Paisa::ZERO {
        return Ok(None);
    }
    let postings = if diff.is_negative() {
        let short = diff.checked_neg()?;
        vec![
            Posting::debit(Account::CashShortage, short),
            Posting::credit(Account::Cash, short),
        ]
    } else {
        vec![
            Posting::debit(Account::Cash, diff),
            Posting::credit(Account::CashShortage, diff),
        ]
    };
    JournalEntry::new(id, EntryKind::Expense, postings).map(Some)
}

/// Goods bought on a supplier invoice. `paid_cash` and `paid_bank` are
/// paid immediately; the rest is owed to the supplier.
pub fn purchase(
    id: Uuid,
    supplier: Uuid,
    amount: Paisa,
    paid_cash: Paisa,
    paid_bank: Paisa,
) -> CoreResult<JournalEntry> {
    if !amount.is_positive() {
        return Err(CoreError::NonPositiveAmount);
    }
    if paid_cash.is_negative() || paid_bank.is_negative() {
        return Err(CoreError::Invalid("payments cannot be negative"));
    }
    let paid = paid_cash.checked_add(paid_bank)?;
    if paid > amount {
        return Err(CoreError::Invalid("payment exceeds the invoice"));
    }
    let owed = amount.checked_sub(paid)?;
    let mut postings = vec![Posting::debit(Account::Purchases, amount)];
    push_if_positive(&mut postings, Posting::credit(Account::Cash, paid_cash));
    push_if_positive(&mut postings, Posting::credit(Account::Bank, paid_bank));
    push_if_positive(
        &mut postings,
        Posting::credit(Account::SupplierPayable(supplier), owed),
    );
    JournalEntry::new(id, EntryKind::Purchase, postings)
}

/// The shop pays a supplier what it owes.
pub fn supplier_payment(
    id: Uuid,
    supplier: Uuid,
    amount: Paisa,
    bank: bool,
) -> CoreResult<JournalEntry> {
    let from = if bank { Account::Bank } else { Account::Cash };
    JournalEntry::new(
        id,
        EntryKind::SupplierPayment,
        vec![
            Posting::debit(Account::SupplierPayable(supplier), amount),
            Posting::credit(from, amount),
        ],
    )
}

/// Balance carried over from the previous system for a supplier: positive
/// means the shop owes the supplier.
pub fn supplier_opening_balance(
    id: Uuid,
    supplier: Uuid,
    amount: Paisa,
) -> CoreResult<JournalEntry> {
    let payable = Account::SupplierPayable(supplier);
    let postings = if amount.is_negative() {
        let advance = amount.checked_neg()?;
        vec![
            Posting::debit(payable, advance),
            Posting::credit(Account::OpeningEquity, advance),
        ]
    } else {
        vec![
            Posting::debit(Account::OpeningEquity, amount),
            Posting::credit(payable, amount),
        ]
    };
    JournalEntry::new(id, EntryKind::OpeningBalance, postings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger::Balances;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn p(n: i64) -> Paisa {
        Paisa::new(n)
    }

    fn base_sale() -> Sale {
        Sale {
            gross: p(10_000),
            discount: p(0),
            markup: p(0),
            tax: p(0),
            paid_now: p(10_000),
            paid_bank: p(0),
            customer: None,
        }
    }

    #[test]
    fn cash_sale() {
        let e = sale(id(1), &base_sale()).unwrap();
        let b = Balances::from_entries([&e]).unwrap();
        assert_eq!(b.get(Account::Cash), p(10_000));
        assert_eq!(b.get(Account::Sales), p(-10_000));
        assert_eq!(e.postings().len(), 2);
    }

    #[test]
    fn partial_credit_sale_with_discount() {
        let customer = id(7);
        let s = Sale {
            discount: p(200),
            paid_now: p(4_800),
            customer: Some(customer),
            ..base_sale()
        };
        let e = sale(id(1), &s).unwrap();
        let b = Balances::from_entries([&e]).unwrap();
        assert_eq!(b.get(Account::Cash), p(4_800));
        assert_eq!(b.get(Account::CustomerReceivable(customer)), p(5_000));
        assert_eq!(b.get(Account::DiscountAllowed), p(200));
        assert_eq!(b.get(Account::Sales), p(-10_000));
        assert_eq!(b.net().unwrap(), Paisa::ZERO);
    }

    #[test]
    fn installment_sale_with_advance_markup_and_tax() {
        let customer = id(7);
        let s = Sale {
            markup: p(2_000),
            tax: p(500),
            paid_now: p(3_000),
            customer: Some(customer),
            ..base_sale()
        };
        let e = sale(id(1), &s).unwrap();
        let b = Balances::from_entries([&e]).unwrap();
        assert_eq!(b.get(Account::CustomerReceivable(customer)), p(9_500));
        assert_eq!(b.get(Account::InstallmentMarkup), p(-2_000));
        assert_eq!(b.get(Account::TaxPayable), p(-500));
    }

    #[test]
    fn sale_validation() {
        assert!(
            sale(
                id(1),
                &Sale {
                    paid_now: p(0),
                    ..base_sale()
                }
            )
            .is_err()
        ); // no customer
        assert!(
            sale(
                id(1),
                &Sale {
                    discount: p(10_001),
                    ..base_sale()
                }
            )
            .is_err()
        );
        assert!(
            sale(
                id(1),
                &Sale {
                    paid_now: p(10_001),
                    ..base_sale()
                }
            )
            .is_err()
        );
        assert!(
            sale(
                id(1),
                &Sale {
                    gross: p(0),
                    paid_now: p(0),
                    ..base_sale()
                }
            )
            .is_err()
        );
        assert!(
            sale(
                id(1),
                &Sale {
                    tax: p(-1),
                    ..base_sale()
                }
            )
            .is_err()
        );
        // Full discount: nothing to collect, so only Dr discount / Cr sales.
        let free = Sale {
            discount: p(10_000),
            paid_now: p(0),
            ..base_sale()
        };
        let e = sale(id(1), &free).unwrap();
        assert_eq!(e.postings().len(), 2);
    }

    #[test]
    fn agent_collection_then_handover_with_shortage() {
        let (customer, agent) = (id(7), id(8));
        let open = opening_balance(id(1), customer, p(5_000)).unwrap();
        let collect = payment(id(2), customer, p(3_000), Till::Agent(agent)).unwrap();
        let hand = agent_handover(id(3), agent, p(3_000), p(2_900)).unwrap();
        let b = Balances::from_entries([&open, &collect, &hand]).unwrap();
        assert_eq!(b.get(Account::CustomerReceivable(customer)), p(2_000));
        assert_eq!(b.get(Account::AgentCash(agent)), Paisa::ZERO);
        assert_eq!(b.get(Account::Cash), p(2_900));
        assert_eq!(b.get(Account::CashShortage), p(100));
        assert_eq!(b.net().unwrap(), Paisa::ZERO);
    }

    #[test]
    fn opening_balances_use_equity_not_sales() {
        let customer = id(7);
        let owes = opening_balance(id(1), customer, p(5_000)).unwrap();
        let advance = opening_balance(id(2), customer, p(-1_200)).unwrap();
        let b = Balances::from_entries([&owes, &advance]).unwrap();
        assert_eq!(b.get(Account::CustomerReceivable(customer)), p(3_800));
        assert_eq!(b.get(Account::OpeningEquity), p(-3_800));
        assert_eq!(b.get(Account::Sales), Paisa::ZERO);
        assert!(opening_balance(id(3), customer, p(0)).is_err());
    }

    #[test]
    fn expenses_and_cash_counts() {
        let e = expense(id(1), id(50), p(700)).unwrap();
        let b = Balances::from_entries([&e]).unwrap();
        assert_eq!(b.get(Account::Expense(id(50))), p(700));
        assert_eq!(b.get(Account::Cash), p(-700));

        assert_eq!(
            cash_count_adjustment(id(2), p(1_000), p(1_000)).unwrap(),
            None
        );
        let short = cash_count_adjustment(id(3), p(1_000), p(950))
            .unwrap()
            .unwrap();
        let b = Balances::from_entries([&short]).unwrap();
        assert_eq!(b.get(Account::Cash), p(-50));
        assert_eq!(b.get(Account::CashShortage), p(50));
        let over = cash_count_adjustment(id(4), p(1_000), p(1_020))
            .unwrap()
            .unwrap();
        assert_eq!(
            Balances::from_entries([&over]).unwrap().get(Account::Cash),
            p(20)
        );
        assert!(cash_count_adjustment(id(5), p(1_000), p(-1)).is_err());
    }

    #[test]
    fn split_cash_and_bank_payment() {
        let customer = id(7);
        let s = Sale {
            paid_now: p(3_000),
            paid_bank: p(5_000),
            customer: Some(customer),
            ..base_sale()
        };
        let e = sale(id(1), &s).unwrap();
        let b = Balances::from_entries([&e]).unwrap();
        assert_eq!(b.get(Account::Cash), p(3_000));
        assert_eq!(b.get(Account::Bank), p(5_000));
        assert_eq!(b.get(Account::CustomerReceivable(customer)), p(2_000));
        assert!(
            sale(
                id(2),
                &Sale {
                    paid_now: p(6_000),
                    paid_bank: p(5_000),
                    ..base_sale()
                }
            )
            .is_err()
        );
        let by_bank = payment(id(3), customer, p(2_000), Till::Bank).unwrap();
        assert_eq!(
            Balances::from_entries([&by_bank])
                .unwrap()
                .get(Account::Bank),
            p(2_000)
        );
    }

    #[test]
    fn purchases_and_supplier_payments() {
        let supplier = id(20);
        let bought = purchase(id(1), supplier, p(50_000), p(10_000), p(15_000)).unwrap();
        let paid = supplier_payment(id(2), supplier, p(20_000), true).unwrap();
        let opening = supplier_opening_balance(id(3), supplier, p(-1_000)).unwrap();
        let b = Balances::from_entries([&bought, &paid, &opening]).unwrap();
        assert_eq!(b.get(Account::Purchases), p(50_000));
        assert_eq!(b.get(Account::Cash), p(-10_000));
        assert_eq!(b.get(Account::Bank), p(-35_000));
        // Owed 25,000, paid 20,000, advance 1,000 → shop owes 4,000 (credit −4,000).
        assert_eq!(b.get(Account::SupplierPayable(supplier)), p(-4_000));
        assert!(purchase(id(4), supplier, p(100), p(101), p(0)).is_err());
        assert!(purchase(id(5), supplier, p(0), p(0), p(0)).is_err());
        assert_eq!(b.net().unwrap(), Paisa::ZERO);
    }

    #[test]
    fn handover_validation() {
        assert!(agent_handover(id(1), id(8), p(100), p(101)).is_err());
        assert!(agent_handover(id(1), id(8), p(0), p(0)).is_err());
        assert!(agent_handover(id(1), id(8), p(100), p(-1)).is_err());
        // Full shortage (nothing handed over) is still a valid, balanced entry.
        let e = agent_handover(id(1), id(8), p(100), p(0)).unwrap();
        assert_eq!(e.postings().len(), 2);
    }

    #[test]
    fn returns_and_write_offs() {
        let customer = id(7);
        let r = sales_return(id(1), p(500), false, Some(customer)).unwrap();
        let b = Balances::from_entries([&r]).unwrap();
        assert_eq!(b.get(Account::CustomerReceivable(customer)), p(-500));
        assert!(sales_return(id(1), p(500), false, None).is_err());
        let cash = sales_return(id(2), p(500), true, None).unwrap();
        assert_eq!(
            Balances::from_entries([&cash]).unwrap().get(Account::Cash),
            p(-500)
        );
        let w = write_off(id(3), customer, p(500)).unwrap();
        assert_eq!(
            Balances::from_entries([&w]).unwrap().get(Account::BadDebt),
            p(500)
        );
        assert!(write_off(id(4), customer, p(0)).is_err());
        assert!(payment(id(5), customer, p(-1), Till::Shop).is_err());
    }
}
