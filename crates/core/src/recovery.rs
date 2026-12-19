//! Recovery schedules for credit customers (daily / weekly / every 15 days /
//! monthly collection visits), separate from installment plans.
//!
//! A customer is **due** when a scheduled collection date has arrived and no
//! payment was received on or after it.

use serde::{Deserialize, Serialize};
use time::{Date, Duration, Month};

use crate::schedule::Frequency;

/// Latest scheduled date on or before `today`, or `None` before the start.
pub fn latest_due(frequency: Frequency, anchor: Date, today: Date) -> Option<Date> {
    if today < anchor {
        return None;
    }
    match frequency {
        Frequency::Daily => Some(today),
        Frequency::Weekly | Frequency::Fortnightly => {
            let step = if frequency == Frequency::Weekly {
                7
            } else {
                15
            };
            let days = (today - anchor).whole_days();
            Some(anchor + Duration::days(days - days % step))
        }
        Frequency::Monthly => {
            let months = (today.year() - anchor.year()) * 12 + i32::from(u8::from(today.month()))
                - i32::from(u8::from(anchor.month()));
            (0..=months)
                .rev()
                .filter_map(|m| add_months(anchor, m))
                .find(|d| *d <= today)
        }
    }
}

/// Next scheduled date strictly after `after`.
pub fn next_due(frequency: Frequency, anchor: Date, after: Date) -> Option<Date> {
    if after < anchor {
        return Some(anchor);
    }
    match frequency {
        Frequency::Daily => after.next_day(),
        Frequency::Weekly => latest_due(frequency, anchor, after).map(|d| d + Duration::days(7)),
        Frequency::Fortnightly => {
            latest_due(frequency, anchor, after).map(|d| d + Duration::days(15))
        }
        Frequency::Monthly => {
            let months = (after.year() - anchor.year()) * 12 + i32::from(u8::from(after.month()))
                - i32::from(u8::from(anchor.month()));
            (months..=months + 2)
                .filter_map(|m| add_months(anchor, m))
                .find(|d| *d > after)
        }
    }
}

fn add_months(date: Date, months: i32) -> Option<Date> {
    let index = date.year() * 12 + i32::from(u8::from(date.month())) - 1 + months;
    let year = index.div_euclid(12);
    let month = Month::try_from(u8::try_from(index.rem_euclid(12) + 1).ok()?).ok()?;
    let day = date.day().min(time::util::days_in_month(month, year));
    Date::from_calendar_date(year, month, day).ok()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DueStatus {
    /// Scheduled date that is unpaid.
    pub due_date: Date,
    pub days_late: i64,
}

/// Whether a collection is due on `today` for a customer who last paid on
/// `last_payment` (any amount counts as the visit's collection).
pub fn due_status(
    frequency: Frequency,
    anchor: Date,
    last_payment: Option<Date>,
    today: Date,
) -> Option<DueStatus> {
    let due = latest_due(frequency, anchor, today)?;
    match last_payment {
        Some(paid) if paid >= due => None,
        _ => Some(DueStatus {
            due_date: due,
            days_late: (today - due).whole_days(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::from_calendar_date(y, Month::try_from(m).unwrap(), day).unwrap()
    }

    #[test]
    fn weekly_and_fortnightly_steps_from_the_anchor() {
        let anchor = d(2027, 1, 4); // a Monday
        assert_eq!(
            latest_due(Frequency::Weekly, anchor, d(2027, 1, 10)),
            Some(d(2027, 1, 4))
        );
        assert_eq!(
            latest_due(Frequency::Weekly, anchor, d(2027, 1, 11)),
            Some(d(2027, 1, 11))
        );
        assert_eq!(
            latest_due(Frequency::Fortnightly, anchor, d(2027, 1, 18)),
            Some(d(2027, 1, 4))
        );
        assert_eq!(
            latest_due(Frequency::Fortnightly, anchor, d(2027, 1, 19)),
            Some(d(2027, 1, 19))
        );
        assert_eq!(
            next_due(Frequency::Weekly, anchor, d(2027, 1, 11)),
            Some(d(2027, 1, 18))
        );
        assert_eq!(latest_due(Frequency::Weekly, anchor, d(2027, 1, 3)), None);
        assert_eq!(
            next_due(Frequency::Weekly, anchor, d(2027, 1, 1)),
            Some(anchor)
        );
    }

    #[test]
    fn monthly_keeps_the_day_and_clamps_month_end() {
        let anchor = d(2027, 1, 31);
        assert_eq!(
            latest_due(Frequency::Monthly, anchor, d(2027, 2, 27)),
            Some(d(2027, 1, 31))
        );
        assert_eq!(
            latest_due(Frequency::Monthly, anchor, d(2027, 2, 28)),
            Some(d(2027, 2, 28))
        );
        assert_eq!(
            latest_due(Frequency::Monthly, anchor, d(2027, 4, 1)),
            Some(d(2027, 3, 31))
        );
        assert_eq!(
            next_due(Frequency::Monthly, anchor, d(2027, 2, 28)),
            Some(d(2027, 3, 31))
        );
        assert_eq!(
            latest_due(Frequency::Monthly, anchor, d(2028, 1, 31)),
            Some(d(2028, 1, 31))
        );
    }

    #[test]
    fn due_until_paid_on_or_after_the_scheduled_date() {
        let anchor = d(2027, 1, 4);
        let today = d(2027, 1, 13);
        let due = due_status(Frequency::Weekly, anchor, Some(d(2027, 1, 5)), today).unwrap();
        assert_eq!(due.due_date, d(2027, 1, 11));
        assert_eq!(due.days_late, 2);
        assert_eq!(
            due_status(Frequency::Weekly, anchor, Some(d(2027, 1, 12)), today),
            None
        );
        assert!(due_status(Frequency::Daily, anchor, Some(d(2027, 1, 12)), today).is_some());
        assert_eq!(
            due_status(Frequency::Daily, anchor, Some(today), today),
            None
        );
        assert!(due_status(Frequency::Weekly, anchor, None, today).is_some());
    }
}
