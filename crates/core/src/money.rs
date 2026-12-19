//! Money is always an integer number of paisa (1 rupee = 100 paisa).
//!
//! Rounding rule (the only one in the system, see `docs/MONEY.md`):
//! percentages are applied in basis points and rounded **half away from
//! zero** to the nearest paisa.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};

/// Amount of money in paisa. Arithmetic is checked; overflow is an error,
/// never a silent wrap.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct Paisa(i64);

/// Percentage in basis points: 100 bps = 1%, 10_000 bps = 100%.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct Bps(pub u32);

impl Bps {
    pub const HUNDRED_PERCENT: Bps = Bps(10_000);
}

impl Paisa {
    pub const ZERO: Paisa = Paisa(0);

    pub const fn new(paisa: i64) -> Self {
        Paisa(paisa)
    }

    pub const fn get(self) -> i64 {
        self.0
    }

    pub fn from_rupees(rupees: i64) -> CoreResult<Self> {
        rupees
            .checked_mul(100)
            .map(Paisa)
            .ok_or(CoreError::Overflow)
    }

    pub fn is_positive(self) -> bool {
        self.0 > 0
    }

    pub fn is_negative(self) -> bool {
        self.0 < 0
    }

    pub fn checked_add(self, other: Paisa) -> CoreResult<Paisa> {
        self.0
            .checked_add(other.0)
            .map(Paisa)
            .ok_or(CoreError::Overflow)
    }

    pub fn checked_sub(self, other: Paisa) -> CoreResult<Paisa> {
        self.0
            .checked_sub(other.0)
            .map(Paisa)
            .ok_or(CoreError::Overflow)
    }

    pub fn checked_neg(self) -> CoreResult<Paisa> {
        self.0.checked_neg().map(Paisa).ok_or(CoreError::Overflow)
    }

    /// Price × quantity.
    pub fn checked_mul(self, factor: i64) -> CoreResult<Paisa> {
        self.0
            .checked_mul(factor)
            .map(Paisa)
            .ok_or(CoreError::Overflow)
    }

    /// Apply a percentage, rounding half away from zero.
    pub fn percent(self, bps: Bps) -> CoreResult<Paisa> {
        let scaled = i128::from(self.0) * i128::from(bps.0);
        let half = if scaled < 0 { -5_000 } else { 5_000 };
        let rounded = (scaled + half) / 10_000;
        i64::try_from(rounded)
            .map(Paisa)
            .map_err(|_| CoreError::Overflow)
    }

    /// Split into `parts` amounts that sum exactly to `self`. Every part gets
    /// the same floor amount; the **last** part absorbs the remainder.
    pub fn split_last_absorbs(self, parts: u32) -> CoreResult<Vec<Paisa>> {
        if parts == 0 {
            return Err(CoreError::Invalid("cannot split into zero parts"));
        }
        if !self.is_positive() {
            return Err(CoreError::NonPositiveAmount);
        }
        let n = i64::from(parts);
        let base = self.0 / n;
        let last = self.0 - base * (n - 1);
        let mut out = vec![Paisa(base); parts as usize];
        if let Some(slot) = out.last_mut() {
            *slot = Paisa(last);
        }
        Ok(out)
    }

    /// Checked sum of many amounts.
    pub fn checked_sum<I: IntoIterator<Item = Paisa>>(items: I) -> CoreResult<Paisa> {
        items
            .into_iter()
            .try_fold(Paisa::ZERO, |acc, p| acc.checked_add(p))
    }
}

/// `Rs 1,234.50`, `-Rs 15.00`.
impl fmt::Display for Paisa {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.0 < 0 { "-" } else { "" };
        let abs = self.0.unsigned_abs();
        let rupees = abs / 100;
        let paisa = abs % 100;
        let digits = rupees.to_string();
        let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
        for (i, ch) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i).is_multiple_of(3) {
                grouped.push(',');
            }
            grouped.push(ch);
        }
        write!(f, "{sign}Rs {grouped}.{paisa:02}")
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn displays_with_grouping_and_sign() {
        assert_eq!(Paisa::new(123_450).to_string(), "Rs 1,234.50");
        assert_eq!(Paisa::new(-1_500).to_string(), "-Rs 15.00");
        assert_eq!(Paisa::new(5).to_string(), "Rs 0.05");
        assert_eq!(Paisa::new(100_000_000).to_string(), "Rs 1,000,000.00");
        assert_eq!(
            Paisa::new(i64::MIN).to_string(),
            "-Rs 92,233,720,368,547,758.08"
        );
    }

    #[test]
    fn rupees_convert_and_overflow() {
        assert_eq!(Paisa::from_rupees(25).unwrap(), Paisa::new(2_500));
        assert_eq!(Paisa::from_rupees(i64::MAX), Err(CoreError::Overflow));
    }

    #[test]
    fn arithmetic_overflow_is_an_error() {
        assert_eq!(
            Paisa::new(i64::MAX).checked_add(Paisa::new(1)),
            Err(CoreError::Overflow)
        );
        assert_eq!(
            Paisa::new(i64::MIN).checked_sub(Paisa::new(1)),
            Err(CoreError::Overflow)
        );
        assert_eq!(Paisa::new(i64::MIN).checked_neg(), Err(CoreError::Overflow));
        assert_eq!(
            Paisa::new(i64::MAX).checked_mul(2),
            Err(CoreError::Overflow)
        );
    }

    #[test]
    fn percent_rounds_half_away_from_zero() {
        // 10% of 15 paisa = 1.5 → 2
        assert_eq!(Paisa::new(15).percent(Bps(1_000)).unwrap(), Paisa::new(2));
        assert_eq!(Paisa::new(-15).percent(Bps(1_000)).unwrap(), Paisa::new(-2));
        // 10% of 14 paisa = 1.4 → 1
        assert_eq!(Paisa::new(14).percent(Bps(1_000)).unwrap(), Paisa::new(1));
        // 2% of Rs 1,000
        assert_eq!(
            Paisa::new(100_000).percent(Bps(200)).unwrap(),
            Paisa::new(2_000)
        );
        // 100% is identity; 0% is zero
        assert_eq!(
            Paisa::new(987).percent(Bps::HUNDRED_PERCENT).unwrap(),
            Paisa::new(987)
        );
        assert_eq!(Paisa::new(987).percent(Bps(0)).unwrap(), Paisa::ZERO);
        // Large values do not overflow the intermediate product.
        assert_eq!(
            Paisa::new(i64::MAX).percent(Bps(10_000)).unwrap(),
            Paisa::new(i64::MAX)
        );
        assert_eq!(
            Paisa::new(i64::MAX).percent(Bps(20_000)),
            Err(CoreError::Overflow)
        );
    }

    #[test]
    fn split_last_absorbs_remainder() {
        let parts = Paisa::new(1_000).split_last_absorbs(3).unwrap();
        assert_eq!(
            parts,
            vec![Paisa::new(333), Paisa::new(333), Paisa::new(334)]
        );
        assert_eq!(
            Paisa::new(5).split_last_absorbs(1).unwrap(),
            vec![Paisa::new(5)]
        );
        assert!(Paisa::new(5).split_last_absorbs(0).is_err());
        assert_eq!(
            Paisa::ZERO.split_last_absorbs(2),
            Err(CoreError::NonPositiveAmount)
        );
    }

    #[test]
    fn checked_sum_detects_overflow() {
        assert_eq!(
            Paisa::checked_sum([Paisa::new(1), Paisa::new(2)]).unwrap(),
            Paisa::new(3)
        );
        assert_eq!(
            Paisa::checked_sum([Paisa::new(i64::MAX), Paisa::new(1)]),
            Err(CoreError::Overflow)
        );
    }

    proptest! {
        #[test]
        fn split_always_sums_to_total(total in 1i64..1_000_000_000_000, parts in 1u32..500) {
            let split = Paisa::new(total).split_last_absorbs(parts).unwrap();
            prop_assert_eq!(split.len(), parts as usize);
            prop_assert_eq!(Paisa::checked_sum(split.iter().copied()).unwrap(), Paisa::new(total));
            // All parts except the last are equal; the last is never smaller.
            let first = split[0];
            prop_assert!(split[..split.len() - 1].iter().all(|p| *p == first));
            prop_assert!(split[split.len() - 1] >= first);
        }

        #[test]
        fn percent_is_symmetric_for_negatives(amount in -1_000_000_000_000i64..1_000_000_000_000, bps in 0u32..50_000) {
            let pos = Paisa::new(amount).percent(Bps(bps)).unwrap();
            let neg = Paisa::new(-amount).percent(Bps(bps)).unwrap();
            prop_assert_eq!(pos.get(), -neg.get());
        }
    }
}
