//! Which bills a customer's payments have paid. The account is one balance
//! in the ledger; this only shows, bill by bill, what is still owed, by
//! applying payments to the oldest bills first. Used by the desktop sales
//! list and the customer app and website.

use std::collections::{HashMap, VecDeque};

use uuid::Uuid;

/// Oldest-first allocation of a customer's account: positive amounts are
/// debts in date order, negative amounts are credits that pay the oldest open
/// debt first (an advance waits for later debts). Returns what is still open
/// of each debt.
pub fn allocate_oldest_first(entries: &[(Uuid, i64)]) -> HashMap<Uuid, i64> {
    let mut open: VecDeque<(Uuid, i64)> = VecDeque::new();
    let mut remaining = HashMap::new();
    let mut credit: i64 = 0;
    for &(id, delta) in entries {
        if delta > 0 {
            let paid = credit.min(delta);
            credit -= paid;
            let left = delta - paid;
            remaining.insert(id, left);
            if left > 0 {
                open.push_back((id, left));
            }
        } else if delta < 0 {
            let mut pay = delta.saturating_neg();
            while pay > 0 {
                let Some(front) = open.front_mut() else {
                    break;
                };
                let used = pay.min(front.1);
                front.1 -= used;
                pay -= used;
                remaining.insert(front.0, front.1);
                if front.1 == 0 {
                    open.pop_front();
                }
            }
            credit = credit.saturating_add(pay);
        }
    }
    remaining
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    #[test]
    fn payments_close_the_oldest_bills_first() {
        let left =
            allocate_oldest_first(&[(id(1), 1_000), (id(2), 500), (id(3), -1_200), (id(4), 300)]);
        assert_eq!(left[&id(1)], 0);
        assert_eq!(left[&id(2)], 300);
        assert_eq!(left[&id(4)], 300);
    }

    #[test]
    fn an_advance_waits_for_later_bills() {
        let left = allocate_oldest_first(&[(id(1), -700), (id(2), 500), (id(3), 400)]);
        assert_eq!(left[&id(2)], 0);
        assert_eq!(left[&id(3)], 200);
    }

    #[test]
    fn exact_payment_clears_everything() {
        let left = allocate_oldest_first(&[(id(1), 250), (id(2), 750), (id(3), -1_000)]);
        assert_eq!(left[&id(1)], 0);
        assert_eq!(left[&id(2)], 0);
    }
}
