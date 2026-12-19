//! Installment (qist) plans: schedule generation and payment allocation.
//!
//! Rules (see `docs/plan/BUSINESS-RULES.md`):
//! - Fixed amount per installment; the **last** installment absorbs rounding.
//! - Monthly dues keep the first due's day of month, clamped to month end
//!   (Jan 31 → Feb 28/29 → Mar 31).
//! - Payments of any amount are applied to the oldest unpaid due first (FIFO);
//!   money beyond the plan total is reported as `excess`, never lost.

use serde::{Deserialize, Serialize};
use time::{Date, Month, SignedDuration};

use crate::error::{CoreError, CoreResult};
use crate::money::{Bps, Paisa};

/// Upper bound on installments in one plan (≈ 2.7 years of daily dues).
pub const MAX_INSTALLMENTS: u32 = 1_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Frequency {
    Daily,
    Weekly,
    /// Every 15 days.
    Fortnightly,
    Monthly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Due {
    /// 1-based position in the plan.
    pub seq: u32,
    pub date: Date,
    pub amount: Paisa,
}

/// Pricing of an installment sale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Markup {
    Percent(Bps),
    Fixed(Paisa),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanTerms {
    pub cash_price: Paisa,
    pub markup: Markup,
    pub advance: Paisa,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanAmounts {
    pub cash_price: Paisa,
    pub markup: Paisa,
    /// cash price + markup
    pub installment_price: Paisa,
    pub advance: Paisa,
    /// installment price − advance; paid through the schedule
    pub financed: Paisa,
}

impl PlanTerms {
    pub fn amounts(&self) -> CoreResult<PlanAmounts> {
        if !self.cash_price.is_positive() {
            return Err(CoreError::NonPositiveAmount);
        }
        if self.advance.is_negative() {
            return Err(CoreError::Invalid("advance cannot be negative"));
        }
        let markup = match self.markup {
            Markup::Percent(bps) => self.cash_price.percent(bps)?,
            Markup::Fixed(amount) => amount,
        };
        if markup.is_negative() {
            return Err(CoreError::Invalid("markup cannot be negative"));
        }
        let installment_price = self.cash_price.checked_add(markup)?;
        let financed = installment_price.checked_sub(self.advance)?;
        if !financed.is_positive() {
            return Err(CoreError::Invalid(
                "advance must be less than the installment price",
            ));
        }
        Ok(PlanAmounts {
            cash_price: self.cash_price,
            markup,
            installment_price,
            advance: self.advance,
            financed,
        })
    }
}

/// Build the due list for `financed` paid in `count` installments.
pub fn generate(
    financed: Paisa,
    count: u32,
    frequency: Frequency,
    first_due: Date,
) -> CoreResult<Vec<Due>> {
    if count == 0 || count > MAX_INSTALLMENTS {
        return Err(CoreError::InvalidInstallmentCount {
            max: MAX_INSTALLMENTS,
        });
    }
    let amounts = financed.split_last_absorbs(count)?;
    if amounts.first().is_some_and(|a| !a.is_positive()) {
        return Err(CoreError::InstallmentTooSmall { count });
    }
    amounts
        .into_iter()
        .zip(0u32..)
        .map(|(amount, i)| {
            Ok(Due {
                seq: i + 1,
                date: due_date(first_due, frequency, i)?,
                amount,
            })
        })
        .collect()
}

fn due_date(first: Date, frequency: Frequency, index: u32) -> CoreResult<Date> {
    let date = match frequency {
        Frequency::Daily => first.checked_add(SignedDuration::days(i64::from(index))),
        Frequency::Weekly => first.checked_add(SignedDuration::days(7 * i64::from(index))),
        Frequency::Fortnightly => first.checked_add(SignedDuration::days(15 * i64::from(index))),
        // Always offset from the first due, so the day-of-month anchor is kept.
        Frequency::Monthly => add_months(first, index),
    };
    date.ok_or(CoreError::DateOutOfRange)
}

/// Same day of month `months` later, clamped to the last day of that month.
fn add_months(date: Date, months: u32) -> Option<Date> {
    let (year, month, day) = date.to_calendar_date();
    let index = i64::from(year) * 12 + i64::from(u8::from(month)) - 1 + i64::from(months);
    let year = i32::try_from(index.div_euclid(12)).ok()?;
    let month = Month::try_from(u8::try_from(index.rem_euclid(12) + 1).ok()?).ok()?;
    let day = day.min(time::util::days_in_month(month, year));
    Date::from_calendar_date(year, month, day).ok()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DueState {
    pub due: Due,
    pub paid: Paisa,
    pub remaining: Paisa,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleStatus {
    pub dues: Vec<DueState>,
    pub total: Paisa,
    pub paid: Paisa,
    pub outstanding: Paisa,
    /// Money paid beyond the plan total (customer credit).
    pub excess: Paisa,
    /// Unpaid amount of dues dated before `as_of`.
    pub overdue: Paisa,
    /// Days since the oldest unpaid due that is before `as_of` (0 if none).
    pub days_overdue: i64,
}

/// State of a plan after `total_paid` has been received, as of `as_of`.
pub fn status(dues: &[Due], total_paid: Paisa, as_of: Date) -> CoreResult<ScheduleStatus> {
    if total_paid.is_negative() {
        return Err(CoreError::Invalid("total paid cannot be negative"));
    }
    let total = Paisa::checked_sum(dues.iter().map(|d| d.amount))?;
    let mut left = total_paid;
    let mut states = Vec::with_capacity(dues.len());
    let mut overdue = Paisa::ZERO;
    let mut oldest_unpaid: Option<Date> = None;
    for due in dues {
        let paid = if left >= due.amount { due.amount } else { left };
        left = left.checked_sub(paid)?;
        let remaining = due.amount.checked_sub(paid)?;
        if remaining.is_positive() && due.date < as_of {
            overdue = overdue.checked_add(remaining)?;
            oldest_unpaid.get_or_insert(due.date);
        }
        states.push(DueState {
            due: *due,
            paid,
            remaining,
        });
    }
    let applied = total_paid.checked_sub(left)?;
    Ok(ScheduleStatus {
        dues: states,
        total,
        paid: applied,
        outstanding: total.checked_sub(applied)?,
        excess: left,
        overdue,
        days_overdue: oldest_unpaid.map_or(0, |d| (as_of - d).whole_days()),
    })
}

/// How one payment is split across dues.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Allocation {
    /// `(due seq, amount applied)` in order.
    pub applied: Vec<(u32, Paisa)>,
    pub excess: Paisa,
}

/// Allocate a new `payment` given what was already paid (FIFO).
pub fn allocate(dues: &[Due], already_paid: Paisa, payment: Paisa) -> CoreResult<Allocation> {
    if !payment.is_positive() {
        return Err(CoreError::NonPositiveAmount);
    }
    let day = Date::MIN;
    let before = status(dues, already_paid, day)?;
    let after = status(dues, already_paid.checked_add(payment)?, day)?;
    let applied = before
        .dues
        .iter()
        .zip(&after.dues)
        .filter_map(|(b, a)| {
            let delta = a.paid.get() - b.paid.get();
            (delta > 0).then(|| (a.due.seq, Paisa::new(delta)))
        })
        .collect();
    Ok(Allocation {
        applied,
        excess: after.excess.checked_sub(before.excess)?,
    })
}

/// Overdue ageing bucket label used in reports.
pub fn ageing_bucket(days_overdue: i64) -> &'static str {
    match days_overdue {
        i64::MIN..=0 => "current",
        1..=7 => "1-7",
        8..=15 => "8-15",
        16..=30 => "16-30",
        31..=60 => "31-60",
        _ => "60+",
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::from_calendar_date(y, Month::try_from(m).unwrap(), day).unwrap()
    }

    fn p(n: i64) -> Paisa {
        Paisa::new(n)
    }

    #[test]
    fn plan_amounts_with_percent_markup_and_advance() {
        let terms = PlanTerms {
            cash_price: Paisa::from_rupees(50_000).unwrap(),
            markup: Markup::Percent(Bps(2_000)), // 20%
            advance: Paisa::from_rupees(10_000).unwrap(),
        };
        let a = terms.amounts().unwrap();
        assert_eq!(a.markup, Paisa::from_rupees(10_000).unwrap());
        assert_eq!(a.installment_price, Paisa::from_rupees(60_000).unwrap());
        assert_eq!(a.financed, Paisa::from_rupees(50_000).unwrap());
    }

    #[test]
    fn plan_terms_reject_bad_input() {
        let base = PlanTerms {
            cash_price: p(1_000),
            markup: Markup::Fixed(p(0)),
            advance: p(0),
        };
        assert!(
            PlanTerms {
                cash_price: p(0),
                ..base
            }
            .amounts()
            .is_err()
        );
        assert!(
            PlanTerms {
                advance: p(-1),
                ..base
            }
            .amounts()
            .is_err()
        );
        assert!(
            PlanTerms {
                markup: Markup::Fixed(p(-1)),
                ..base
            }
            .amounts()
            .is_err()
        );
        assert!(
            PlanTerms {
                advance: p(1_000),
                ..base
            }
            .amounts()
            .is_err()
        );
        assert!(base.amounts().is_ok());
    }

    #[test]
    fn monthly_keeps_anchor_day_and_clamps_month_end() {
        let dues = generate(p(1_200), 4, Frequency::Monthly, d(2027, 1, 31)).unwrap();
        let dates: Vec<_> = dues.iter().map(|x| x.date).collect();
        assert_eq!(
            dates,
            vec![
                d(2027, 1, 31),
                d(2027, 2, 28),
                d(2027, 3, 31),
                d(2027, 4, 30)
            ]
        );
        let leap = generate(p(200), 2, Frequency::Monthly, d(2028, 1, 31)).unwrap();
        assert_eq!(leap[1].date, d(2028, 2, 29));
    }

    #[test]
    fn monthly_crosses_year_end() {
        let dues = generate(p(300), 3, Frequency::Monthly, d(2027, 11, 30)).unwrap();
        assert_eq!(dues[1].date, d(2027, 12, 30));
        assert_eq!(dues[2].date, d(2028, 1, 30));
        assert_eq!(add_months(d(2027, 1, 15), 25), Some(d(2029, 2, 15)));
    }

    #[test]
    fn daily_weekly_fortnightly_steps() {
        let start = d(2027, 12, 30);
        let daily = generate(p(300), 3, Frequency::Daily, start).unwrap();
        assert_eq!(daily[2].date, d(2028, 1, 1));
        let weekly = generate(p(300), 3, Frequency::Weekly, start).unwrap();
        assert_eq!(weekly[2].date, d(2028, 1, 13));
        let fortnightly = generate(p(300), 3, Frequency::Fortnightly, start).unwrap();
        assert_eq!(fortnightly[1].date, d(2028, 1, 14));
        assert_eq!(fortnightly[2].date, d(2028, 1, 29));
    }

    #[test]
    fn last_installment_absorbs_rounding() {
        let dues = generate(p(1_000), 3, Frequency::Weekly, d(2027, 1, 1)).unwrap();
        let amounts: Vec<_> = dues.iter().map(|x| x.amount.get()).collect();
        assert_eq!(amounts, vec![333, 333, 334]);
        assert_eq!(
            dues.iter().map(|x| x.seq).collect::<Vec<_>>(),
            vec![1, 2, 3]
        );
    }

    #[test]
    fn generate_rejects_bad_counts() {
        let day = d(2027, 1, 1);
        assert!(generate(p(100), 0, Frequency::Daily, day).is_err());
        assert!(generate(p(100_000), MAX_INSTALLMENTS + 1, Frequency::Daily, day).is_err());
        assert_eq!(
            generate(p(2), 3, Frequency::Daily, day),
            Err(CoreError::InstallmentTooSmall { count: 3 })
        );
        assert_eq!(
            generate(p(100), 2, Frequency::Monthly, Date::MAX),
            Err(CoreError::DateOutOfRange)
        );
    }

    #[test]
    fn status_tracks_partial_overdue_and_excess() {
        let dues = generate(p(3_000), 3, Frequency::Monthly, d(2027, 1, 10)).unwrap();
        let s = status(&dues, p(1_500), d(2027, 3, 1)).unwrap();
        assert_eq!(s.dues[0].remaining, p(0));
        assert_eq!(s.dues[1].paid, p(500));
        assert_eq!(s.dues[1].remaining, p(500));
        assert_eq!(s.outstanding, p(1_500));
        assert_eq!(s.overdue, p(500)); // due 2 (Feb 10) is late; due 3 not yet
        assert_eq!(s.days_overdue, 19);
        assert_eq!(s.excess, p(0));

        let over = status(&dues, p(3_250), d(2027, 3, 1)).unwrap();
        assert_eq!(over.outstanding, p(0));
        assert_eq!(over.excess, p(250));
        assert_eq!(over.overdue, p(0));
        assert_eq!(over.days_overdue, 0);
        assert!(status(&dues, p(-1), d(2027, 3, 1)).is_err());
    }

    #[test]
    fn allocation_is_fifo_with_excess() {
        let dues = generate(p(3_000), 3, Frequency::Weekly, d(2027, 1, 1)).unwrap();
        let a = allocate(&dues, p(700), p(1_500)).unwrap();
        assert_eq!(a.applied, vec![(1, p(300)), (2, p(1_000)), (3, p(200))]);
        assert_eq!(a.excess, p(0));
        let b = allocate(&dues, p(2_900), p(500)).unwrap();
        assert_eq!(b.applied, vec![(3, p(100))]);
        assert_eq!(b.excess, p(400));
        assert!(allocate(&dues, p(0), p(0)).is_err());
    }

    #[test]
    fn ageing_buckets() {
        assert_eq!(ageing_bucket(0), "current");
        assert_eq!(ageing_bucket(7), "1-7");
        assert_eq!(ageing_bucket(8), "8-15");
        assert_eq!(ageing_bucket(30), "16-30");
        assert_eq!(ageing_bucket(31), "31-60");
        assert_eq!(ageing_bucket(61), "60+");
    }

    fn arb_freq() -> impl Strategy<Value = Frequency> {
        prop_oneof![
            Just(Frequency::Daily),
            Just(Frequency::Weekly),
            Just(Frequency::Fortnightly),
            Just(Frequency::Monthly),
        ]
    }

    proptest! {
        #[test]
        fn schedule_sums_exactly_and_dates_increase(
            financed in 1_000i64..100_000_000_000,
            count in 1u32..200,
            freq in arb_freq(),
            day in 1u8..=28,
        ) {
            let dues = generate(Paisa::new(financed), count, freq, d(2027, 1, day)).unwrap();
            prop_assert_eq!(Paisa::checked_sum(dues.iter().map(|x| x.amount)).unwrap(), Paisa::new(financed));
            prop_assert!(dues.windows(2).all(|w| w[0].date < w[1].date));
        }

        #[test]
        fn allocation_conserves_money(
            financed in 1_000i64..10_000_000,
            count in 1u32..50,
            paid in 0i64..12_000_000,
            payment in 1i64..12_000_000,
        ) {
            let dues = generate(Paisa::new(financed), count, Frequency::Weekly, d(2027, 1, 1)).unwrap();
            let a = allocate(&dues, Paisa::new(paid), Paisa::new(payment)).unwrap();
            let applied = Paisa::checked_sum(a.applied.iter().map(|(_, x)| *x)).unwrap();
            prop_assert_eq!(applied.checked_add(a.excess).unwrap(), Paisa::new(payment));
            prop_assert!(a.applied.windows(2).all(|w| w[0].0 < w[1].0));
        }
    }
}
