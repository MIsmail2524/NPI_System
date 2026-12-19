//! Quantities are whole numbers of a product's base unit (e.g. pieces).
//! Pack units (dozen, box, carton) convert to the base unit by a factor.

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};
use crate::money::Paisa;

/// Quantity in base units.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct Qty(i64);

impl Qty {
    pub const ZERO: Qty = Qty(0);

    pub const fn new(base_units: i64) -> Self {
        Qty(base_units)
    }

    pub const fn get(self) -> i64 {
        self.0
    }

    pub fn checked_add(self, other: Qty) -> CoreResult<Qty> {
        self.0
            .checked_add(other.0)
            .map(Qty)
            .ok_or(CoreError::Overflow)
    }
}

/// A selling unit of a product, e.g. `Dozen = 12 × piece`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackUnit {
    pub name: String,
    pub factor: u32,
    /// Price for one pack. `None` means `factor × base price`.
    pub price: Option<Paisa>,
}

impl PackUnit {
    pub fn new(name: impl Into<String>, factor: u32, price: Option<Paisa>) -> CoreResult<Self> {
        if factor == 0 {
            return Err(CoreError::InvalidUnitFactor);
        }
        if price.is_some_and(|p| p.is_negative()) {
            return Err(CoreError::Invalid("pack price cannot be negative"));
        }
        Ok(Self {
            name: name.into(),
            factor,
            price,
        })
    }

    /// Base units in `count` packs.
    pub fn to_base(&self, count: i64) -> CoreResult<Qty> {
        count
            .checked_mul(i64::from(self.factor))
            .map(Qty)
            .ok_or(CoreError::Overflow)
    }

    /// Price of one pack given the product's base-unit price.
    pub fn unit_price(&self, base_price: Paisa) -> CoreResult<Paisa> {
        match self.price {
            Some(price) => Ok(price),
            None => base_price.checked_mul(i64::from(self.factor)),
        }
    }
}

/// One entered line part, e.g. "2 dozen" or "5 pieces".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entered<'a> {
    pub count: i64,
    /// `None` = base unit.
    pub unit: Option<&'a PackUnit>,
}

/// Total base quantity and price for a mixed entry like "2 dz + 5 pc".
pub fn price_entry(parts: &[Entered<'_>], base_price: Paisa) -> CoreResult<(Qty, Paisa)> {
    let mut qty = Qty::ZERO;
    let mut amount = Paisa::ZERO;
    for part in parts {
        if part.count <= 0 {
            return Err(CoreError::NonPositiveQuantity);
        }
        let (part_qty, unit_price) = match part.unit {
            Some(unit) => (unit.to_base(part.count)?, unit.unit_price(base_price)?),
            None => (Qty(part.count), base_price),
        };
        qty = qty.checked_add(part_qty)?;
        amount = amount.checked_add(unit_price.checked_mul(part.count)?)?;
    }
    if qty.0 <= 0 {
        return Err(CoreError::NonPositiveQuantity);
    }
    Ok((qty, amount))
}

/// Show a base quantity using the largest packs first: `29` with a dozen
/// unit → `"2 dz 5 pc"`. Negative quantities keep a leading minus.
pub fn format_mixed(qty: Qty, packs: &[(&str, u32)], base_label: &str) -> String {
    let mut sorted: Vec<_> = packs.iter().filter(|(_, f)| *f > 1).collect();
    sorted.sort_by_key(|(_, factor)| std::cmp::Reverse(*factor));
    let sign = if qty.0 < 0 { "-" } else { "" };
    let mut rest = qty.0.unsigned_abs();
    let mut parts = Vec::new();
    for (label, factor) in sorted {
        let factor = u64::from(*factor);
        let n = rest / factor;
        if n > 0 {
            parts.push(format!("{n} {label}"));
            rest %= factor;
        }
    }
    if rest > 0 || parts.is_empty() {
        parts.push(format!("{rest} {base_label}"));
    }
    format!("{sign}{}", parts.join(" "))
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn dozen(price: Option<i64>) -> PackUnit {
        PackUnit::new("dz", 12, price.map(Paisa::new)).unwrap()
    }

    #[test]
    fn rejects_bad_units() {
        assert_eq!(
            PackUnit::new("x", 0, None),
            Err(CoreError::InvalidUnitFactor)
        );
        assert!(PackUnit::new("x", 2, Some(Paisa::new(-1))).is_err());
    }

    #[test]
    fn two_dozen_and_five_pieces() {
        let dz = dozen(None);
        let parts = [
            Entered {
                count: 2,
                unit: Some(&dz),
            },
            Entered {
                count: 5,
                unit: None,
            },
        ];
        let (qty, amount) = price_entry(&parts, Paisa::new(1_000)).unwrap();
        assert_eq!(qty, Qty::new(29));
        assert_eq!(amount, Paisa::new(29_000));
    }

    #[test]
    fn pack_price_overrides_factor_price() {
        let dz = dozen(Some(10_000)); // Rs 100 per dozen instead of Rs 120
        let parts = [Entered {
            count: 1,
            unit: Some(&dz),
        }];
        let (qty, amount) = price_entry(&parts, Paisa::new(1_000)).unwrap();
        assert_eq!(qty, Qty::new(12));
        assert_eq!(amount, Paisa::new(10_000));
    }

    #[test]
    fn rejects_empty_and_non_positive_counts() {
        assert_eq!(
            price_entry(&[], Paisa::new(1)),
            Err(CoreError::NonPositiveQuantity)
        );
        assert_eq!(
            price_entry(
                &[Entered {
                    count: 0,
                    unit: None
                }],
                Paisa::new(1)
            ),
            Err(CoreError::NonPositiveQuantity)
        );
    }

    #[test]
    fn overflow_is_an_error() {
        let dz = dozen(None);
        assert_eq!(dz.to_base(i64::MAX), Err(CoreError::Overflow));
    }

    #[test]
    fn formats_mixed_quantities() {
        let packs = [("dz", 12), ("box", 144)];
        assert_eq!(format_mixed(Qty::new(29), &packs, "pc"), "2 dz 5 pc");
        assert_eq!(format_mixed(Qty::new(150), &packs, "pc"), "1 box 6 pc");
        assert_eq!(format_mixed(Qty::new(24), &packs, "pc"), "2 dz");
        assert_eq!(format_mixed(Qty::new(0), &packs, "pc"), "0 pc");
        assert_eq!(format_mixed(Qty::new(-13), &packs, "pc"), "-1 dz 1 pc");
    }

    proptest! {
        #[test]
        fn mixed_entry_quantity_matches_parts(dz in 0i64..10_000, pc in 0i64..10_000) {
            prop_assume!(dz + pc > 0);
            let unit = dozen(None);
            let mut parts = Vec::new();
            if dz > 0 { parts.push(Entered { count: dz, unit: Some(&unit) }); }
            if pc > 0 { parts.push(Entered { count: pc, unit: None }); }
            let (qty, amount) = price_entry(&parts, Paisa::new(7)).unwrap();
            prop_assert_eq!(qty.get(), dz * 12 + pc);
            prop_assert_eq!(amount.get(), (dz * 12 + pc) * 7);
        }
    }
}
