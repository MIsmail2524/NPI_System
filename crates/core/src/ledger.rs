//! Double-entry, append-only ledger rules.
//!
//! Every financial event is a [`JournalEntry`] whose debits equal its credits.
//! Entries are never edited or deleted: a mistake is undone by posting the
//! entry's [`JournalEntry::reversal`].
//!
//! Sign convention for balances: debit = +, credit = −. So a customer who owes
//! money has a positive receivable balance, and cash on hand is positive.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{CoreError, CoreResult};
use crate::money::Paisa;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum Account {
    /// Shop cash drawer.
    Cash,
    /// Cash collected by a recovery agent, not yet handed over.
    AgentCash(Uuid),
    /// What a customer owes the shop.
    CustomerReceivable(Uuid),
    /// What the shop owes a supplier.
    SupplierPayable(Uuid),
    /// Revenue from goods sold at cash price.
    Sales,
    /// Extra charged for selling on installments.
    InstallmentMarkup,
    /// Discounts given on bills (contra-revenue).
    DiscountAllowed,
    /// Goods returned by customers (contra-revenue).
    SalesReturns,
    /// Shop expense by category.
    Expense(Uuid),
    /// Agent handover shortage approved by the owner.
    CashShortage,
    /// Customer debt written off with owner approval.
    BadDebt,
    /// Sales tax collected, owed to the government.
    TaxPayable,
    /// Balancing account for balances imported from a previous system.
    OpeningEquity,
    /// Money received or paid other than cash: card, bank transfer, cheque,
    /// JazzCash / Easypaisa.
    Bank,
    /// Goods bought from suppliers.
    Purchases,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Debit,
    Credit,
}

impl Side {
    fn flipped(self) -> Side {
        match self {
            Side::Debit => Side::Credit,
            Side::Credit => Side::Debit,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Posting {
    pub account: Account,
    pub side: Side,
    /// Always > 0; the side carries the direction.
    pub amount: Paisa,
}

impl Posting {
    pub fn debit(account: Account, amount: Paisa) -> Self {
        Self {
            account,
            side: Side::Debit,
            amount,
        }
    }

    pub fn credit(account: Account, amount: Paisa) -> Self {
        Self {
            account,
            side: Side::Credit,
            amount,
        }
    }

    /// Signed effect on the account balance (debit +, credit −).
    pub fn signed(&self) -> CoreResult<Paisa> {
        match self.side {
            Side::Debit => Ok(self.amount),
            Side::Credit => self.amount.checked_neg(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    Sale,
    Payment,
    AgentHandover,
    SalesReturn,
    WriteOff,
    Expense,
    Purchase,
    SupplierPayment,
    OpeningBalance,
    Reversal,
}

/// A validated, balanced journal entry. Construct only through
/// [`JournalEntry::new`], so an unbalanced entry cannot exist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct JournalEntry {
    id: Uuid,
    kind: EntryKind,
    postings: Vec<Posting>,
    reverses: Option<Uuid>,
}

impl JournalEntry {
    pub fn new(id: Uuid, kind: EntryKind, postings: Vec<Posting>) -> CoreResult<Self> {
        Self::build(id, kind, postings, None)
    }

    fn build(
        id: Uuid,
        kind: EntryKind,
        postings: Vec<Posting>,
        reverses: Option<Uuid>,
    ) -> CoreResult<Self> {
        if postings.len() < 2 {
            return Err(CoreError::TooFewPostings);
        }
        let mut debits = Paisa::ZERO;
        let mut credits = Paisa::ZERO;
        for posting in &postings {
            if !posting.amount.is_positive() {
                return Err(CoreError::NonPositiveAmount);
            }
            match posting.side {
                Side::Debit => debits = debits.checked_add(posting.amount)?,
                Side::Credit => credits = credits.checked_add(posting.amount)?,
            }
        }
        if debits != credits {
            return Err(CoreError::Unbalanced { debits, credits });
        }
        Ok(Self {
            id,
            kind,
            postings,
            reverses,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn kind(&self) -> EntryKind {
        self.kind
    }

    pub fn postings(&self) -> &[Posting] {
        &self.postings
    }

    pub fn reverses(&self) -> Option<Uuid> {
        self.reverses
    }

    /// Total of the debit side (equals the credit side).
    pub fn total(&self) -> CoreResult<Paisa> {
        Paisa::checked_sum(
            self.postings
                .iter()
                .filter(|p| p.side == Side::Debit)
                .map(|p| p.amount),
        )
    }

    /// The entry that exactly cancels this one.
    pub fn reversal(&self, new_id: Uuid) -> CoreResult<JournalEntry> {
        if self.kind == EntryKind::Reversal {
            return Err(CoreError::Invalid("a reversal cannot itself be reversed"));
        }
        let postings = self
            .postings
            .iter()
            .map(|p| Posting {
                side: p.side.flipped(),
                ..*p
            })
            .collect();
        Self::build(new_id, EntryKind::Reversal, postings, Some(self.id))
    }
}

/// Running balances derived from entries (debit +, credit −).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Balances(BTreeMap<Account, Paisa>);

impl Balances {
    pub fn apply(&mut self, entry: &JournalEntry) -> CoreResult<()> {
        // Compute first, then commit, so a failed apply changes nothing.
        let mut next = self.0.clone();
        for posting in entry.postings() {
            let slot = next.entry(posting.account).or_default();
            *slot = slot.checked_add(posting.signed()?)?;
        }
        self.0 = next;
        Ok(())
    }

    pub fn from_entries<'a, I>(entries: I) -> CoreResult<Self>
    where
        I: IntoIterator<Item = &'a JournalEntry>,
    {
        let mut balances = Self::default();
        for entry in entries {
            balances.apply(entry)?;
        }
        Ok(balances)
    }

    pub fn get(&self, account: Account) -> Paisa {
        self.0.get(&account).copied().unwrap_or_default()
    }

    /// Sum of all balances; always zero for a correct ledger.
    pub fn net(&self) -> CoreResult<Paisa> {
        Paisa::checked_sum(self.0.values().copied())
    }

    pub fn iter(&self) -> impl Iterator<Item = (&Account, &Paisa)> {
        self.0.iter()
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn p(n: i64) -> Paisa {
        Paisa::new(n)
    }

    #[test]
    fn balanced_entry_is_accepted() {
        let entry = JournalEntry::new(
            id(1),
            EntryKind::Sale,
            vec![
                Posting::debit(Account::Cash, p(700)),
                Posting::debit(Account::CustomerReceivable(id(9)), p(300)),
                Posting::credit(Account::Sales, p(1_000)),
            ],
        )
        .unwrap();
        assert_eq!(entry.total().unwrap(), p(1_000));
        assert_eq!(entry.kind(), EntryKind::Sale);
        assert_eq!(entry.reverses(), None);
    }

    #[test]
    fn unbalanced_entry_is_rejected() {
        let err = JournalEntry::new(
            id(1),
            EntryKind::Sale,
            vec![
                Posting::debit(Account::Cash, p(700)),
                Posting::credit(Account::Sales, p(1_000)),
            ],
        )
        .unwrap_err();
        assert_eq!(
            err,
            CoreError::Unbalanced {
                debits: p(700),
                credits: p(1_000)
            }
        );
    }

    #[test]
    fn single_posting_and_non_positive_amounts_are_rejected() {
        assert_eq!(
            JournalEntry::new(
                id(1),
                EntryKind::Sale,
                vec![Posting::debit(Account::Cash, p(1))]
            ),
            Err(CoreError::TooFewPostings)
        );
        assert_eq!(
            JournalEntry::new(
                id(1),
                EntryKind::Sale,
                vec![
                    Posting::debit(Account::Cash, p(0)),
                    Posting::credit(Account::Sales, p(0))
                ]
            ),
            Err(CoreError::NonPositiveAmount)
        );
        assert_eq!(
            JournalEntry::new(
                id(1),
                EntryKind::Sale,
                vec![
                    Posting::debit(Account::Cash, p(-5)),
                    Posting::credit(Account::Sales, p(-5))
                ]
            ),
            Err(CoreError::NonPositiveAmount)
        );
    }

    #[test]
    fn overflowing_entry_is_rejected() {
        assert_eq!(
            JournalEntry::new(
                id(1),
                EntryKind::Sale,
                vec![
                    Posting::debit(Account::Cash, p(i64::MAX)),
                    Posting::debit(Account::Cash, p(1)),
                    Posting::credit(Account::Sales, p(i64::MAX)),
                ]
            ),
            Err(CoreError::Overflow)
        );
    }

    #[test]
    fn reversal_cancels_entry_and_cannot_be_reversed_again() {
        let customer = Account::CustomerReceivable(id(9));
        let sale = JournalEntry::new(
            id(1),
            EntryKind::Sale,
            vec![
                Posting::debit(customer, p(500)),
                Posting::credit(Account::Sales, p(500)),
            ],
        )
        .unwrap();
        let reversal = sale.reversal(id(2)).unwrap();
        assert_eq!(reversal.reverses(), Some(id(1)));
        assert_eq!(reversal.kind(), EntryKind::Reversal);

        let balances = Balances::from_entries([&sale, &reversal]).unwrap();
        assert_eq!(balances.get(customer), Paisa::ZERO);
        assert_eq!(balances.get(Account::Sales), Paisa::ZERO);
        assert!(reversal.reversal(id(3)).is_err());
    }

    #[test]
    fn failed_apply_leaves_balances_unchanged() {
        let big = JournalEntry::new(
            id(1),
            EntryKind::OpeningBalance,
            vec![
                Posting::debit(Account::Cash, p(i64::MAX)),
                Posting::credit(Account::Sales, p(i64::MAX)),
            ],
        )
        .unwrap();
        let mut balances = Balances::default();
        balances.apply(&big).unwrap();
        let before = balances.clone();
        let more = JournalEntry::new(
            id(2),
            EntryKind::Sale,
            vec![
                Posting::debit(Account::Cash, p(1)),
                Posting::credit(Account::Sales, p(1)),
            ],
        )
        .unwrap();
        assert_eq!(balances.apply(&more), Err(CoreError::Overflow));
        assert_eq!(balances, before);
    }

    #[test]
    fn accounts_serialize_with_stable_tags() {
        let json = serde_json::to_string(&Account::AgentCash(id(5))).unwrap();
        assert_eq!(
            json,
            r#"{"kind":"agent_cash","id":"00000000-0000-0000-0000-000000000005"}"#
        );
        assert_eq!(
            serde_json::to_string(&Account::Cash).unwrap(),
            r#"{"kind":"cash"}"#
        );
        let back: Account = serde_json::from_str(&json).unwrap();
        assert_eq!(back, Account::AgentCash(id(5)));
    }

    fn arb_account() -> impl Strategy<Value = Account> {
        prop_oneof![
            Just(Account::Cash),
            Just(Account::Sales),
            Just(Account::DiscountAllowed),
            (0u128..4).prop_map(|n| Account::CustomerReceivable(Uuid::from_u128(n))),
            (0u128..3).prop_map(|n| Account::AgentCash(Uuid::from_u128(n))),
        ]
    }

    /// A random balanced entry: random debit lines, one credit line per debit.
    fn arb_entry(n: u128) -> impl Strategy<Value = JournalEntry> {
        prop::collection::vec((arb_account(), arb_account(), 1i64..1_000_000), 1..6).prop_map(
            move |lines| {
                let postings = lines
                    .into_iter()
                    .flat_map(|(dr, cr, amt)| {
                        [
                            Posting::debit(dr, Paisa::new(amt)),
                            Posting::credit(cr, Paisa::new(amt)),
                        ]
                    })
                    .collect();
                JournalEntry::new(Uuid::from_u128(n), EntryKind::Sale, postings).unwrap()
            },
        )
    }

    proptest! {
        #[test]
        fn ledger_always_nets_to_zero(entries in prop::collection::vec(arb_entry(1), 1..30)) {
            let balances = Balances::from_entries(&entries).unwrap();
            prop_assert_eq!(balances.net().unwrap(), Paisa::ZERO);
        }

        #[test]
        fn reversing_everything_restores_zero(entries in prop::collection::vec(arb_entry(1), 1..30)) {
            let reversals: Vec<_> = entries
                .iter()
                .enumerate()
                .map(|(i, e)| e.reversal(Uuid::from_u128(1_000 + i as u128)).unwrap())
                .collect();
            let balances = Balances::from_entries(entries.iter().chain(&reversals)).unwrap();
            prop_assert!(balances.iter().all(|(_, b)| *b == Paisa::ZERO));
        }
    }
}
