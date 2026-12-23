//! Grained quantities: [`Amount`], [`Difference`], and [`Direction`].
//!
//! Pythagoras keeps three everyday ideas strictly separate:
//! - [`Amount`] — a non-negative multi-grain quantity (`7 a`, `1 a + 1 b`, `12 px^2`).
//! - [`Difference`] — a signed per-grain directed change (`+1 a`, `-1 a`, `-1 a + 1 b`).
//! - [`Direction`] — the three-way outcome `Down`, `Same`, or `Up`.
//!
//! Matching grains combine directly (`3 a + 4 a = 7 a`), while different grains
//! stay distinct (`1 a + 1 b = 1 a + 1 b`) unless explicitly resolved through a
//! [`crate::GrainTable`].

use core::fmt;
use std::collections::BTreeMap;

use crate::error::{ArithError, ArithErrorCategory, ArithResult};
use crate::grain::Unit;
use crate::number::{Count, SignedCount};

/// Three-way direction produced by comparing or taking the directed difference
/// of comparable quantities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Direction {
    /// Strictly less / negative change (`-`).
    Down,
    /// Equal / zero change (`0`).
    Same,
    /// Strictly greater / positive change (`+`).
    Up,
}

impl fmt::Display for Direction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Down => write!(f, "down"),
            Self::Same => write!(f, "same"),
            Self::Up => write!(f, "up"),
        }
    }
}

/// A strictly non-negative multi-grain quantity (`0`, `7 a`, `1 a + 1 b`, `12 px^2`).
///
/// Zero entries are always pruned, so structural equality matches mathematical
/// equality across all grains.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Amount {
    terms: BTreeMap<Unit, Count>,
}

impl Amount {
    /// The empty amount `0` (absence of any quantity).
    pub fn zero() -> Self {
        Self { terms: BTreeMap::new() }
    }

    /// Construct a single-unit amount (for example `Amount::of(12u64, px2)`).
    pub fn of(count: impl Into<Count>, unit: Unit) -> Self {
        let count = count.into();
        if count.is_zero() {
            return Self::zero();
        }
        let mut terms = BTreeMap::new();
        terms.insert(unit, count);
        Self { terms }
    }

    /// Construct a single-grain amount by name (for example `Amount::grain(47u64, "mm")`).
    pub fn grain(count: impl Into<Count>, grain_name: &str) -> ArithResult<Self> {
        let unit = Unit::single(grain_name)?;
        Ok(Self::of(count, unit))
    }

    /// Construct a bare dimensionless count amount (unit `1`).
    pub fn bare(count: impl Into<Count>) -> Self {
        Self::of(count, Unit::bare())
    }

    /// Returns `true` if this amount is zero across all grains.
    pub fn is_zero(&self) -> bool {
        self.terms.is_empty()
    }

    /// All non-zero `(unit, count)` terms in canonical unit order.
    pub fn terms(&self) -> &BTreeMap<Unit, Count> {
        &self.terms
    }

    /// Exact count present for one specific `unit` (`0` if absent).
    pub fn count_of(&self, unit: &Unit) -> Count {
        self.terms.get(unit).cloned().unwrap_or_else(Count::zero)
    }

    /// If this amount has exactly one non-zero unit term, return `Some((unit, count))`.
    pub fn single_term(&self) -> Option<(&Unit, &Count)> {
        if self.terms.len() == 1 {
            self.terms.iter().next()
        } else {
            None
        }
    }

    /// Combine two amounts (`+`): matching grains add directly (`3 a + 4 a = 7 a`),
    /// while different grains stay separate (`1 a + 1 b = 1 a + 1 b`).
    pub fn add(&self, other: &Self) -> Self {
        let mut terms = self.terms.clone();
        for (unit, count) in &other.terms {
            let updated = match terms.get(unit) {
                Some(existing) => existing.add(count),
                None => count.clone(),
            };
            if !updated.is_zero() {
                terms.insert(unit.clone(), updated);
            }
        }
        Self { terms }
    }

    /// Directed difference `self - other`: *"how far away is `self` from `other`,
    /// and in what direction?"*
    ///
    /// Never clamps to zero (`4 a - 5 a = -1 a`, `1 b - 1 a = -1 a + 1 b`).
    pub fn difference(&self, other: &Self) -> Difference {
        let mut terms: BTreeMap<Unit, SignedCount> = BTreeMap::new();
        for (unit, a_count) in &self.terms {
            let b_count = other.count_of(unit);
            let d = a_count.difference(&b_count);
            if !d.is_zero() {
                terms.insert(unit.clone(), d);
            }
        }
        for (unit, b_count) in &other.terms {
            if !self.terms.contains_key(unit) {
                let d = SignedCount::from_parts(true, b_count.clone());
                if !d.is_zero() {
                    terms.insert(unit.clone(), d);
                }
            }
        }
        Difference { terms }
    }

    /// Bounded repetition (scaling): repeat this amount `factor` times (same units).
    ///
    /// Example: `4 px` scaled by `3` gives `12 px`.
    pub fn scale(&self, factor: &Count) -> Self {
        if factor.is_zero() || self.is_zero() {
            return Self::zero();
        }
        let mut terms = BTreeMap::new();
        for (unit, count) in &self.terms {
            let prod = count.mul(factor);
            if !prod.is_zero() {
                terms.insert(unit.clone(), prod);
            }
        }
        Self { terms }
    }

    /// Pairing (product grains): pairs every unit of `self` with every unit of `other`.
    ///
    /// Example: `3 px` paired with `4 px` gives `12 px^2`; `3 px` paired with `4 tick`
    /// gives `12 px·tick`.
    pub fn pair(&self, other: &Self) -> ArithResult<Self> {
        let mut out = Self::zero();
        for (u1, c1) in &self.terms {
            for (u2, c2) in &other.terms {
                let paired_unit = u1.pair(u2)?;
                let paired_count = c1.mul(c2);
                out = out.add(&Self::of(paired_count, paired_unit));
            }
        }
        Ok(out)
    }

    /// Apply a signed [`Difference`] to this [`Amount`], succeeding if every grain
    /// remains non-negative and returning [`ArithErrorCategory::NegativeAmount`] otherwise.
    pub fn apply(&self, change: &Difference) -> ArithResult<Self> {
        let mut result_terms = self.terms.clone();
        for (unit, delta) in &change.terms {
            let current = SignedCount::from_count(self.count_of(unit));
            let updated = current.add(delta);
            let Some(nonneg) = updated.to_count() else {
                return Err(ArithError::new(
                    ArithErrorCategory::NegativeAmount,
                    format!(
                        "Cannot apply change ({change}) to amount ({self}): grain \"{unit}\" would drop below zero ({updated})."
                    ),
                ));
            };
            if nonneg.is_zero() {
                result_terms.remove(unit);
            } else {
                result_terms.insert(unit.clone(), nonneg);
            }
        }
        Ok(Self { terms: result_terms })
    }
}

fn format_amount_term(count: &Count, unit: &Unit) -> String {
    if unit.is_bare() {
        count.to_string()
    } else {
        format!("{count} {unit}")
    }
}

impl fmt::Display for Amount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.terms.is_empty() {
            return write!(f, "0");
        }
        for (idx, (unit, count)) in self.terms.iter().enumerate() {
            if idx > 0 {
                write!(f, " + ")?;
            }
            write!(f, "{}", format_amount_term(count, unit))?;
        }
        Ok(())
    }
}

/// A signed per-grain directed change (`0`, `+1 a`, `-1 a`, `-1 a + 1 b`).
///
/// Produced by [`Amount::difference`] (`A - B`) and kept distinct from non-negative
/// [`Amount`]s.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Difference {
    terms: BTreeMap<Unit, SignedCount>,
}

impl Difference {
    /// Zero difference (`0`, direction [`Direction::Same`]).
    pub fn zero() -> Self {
        Self { terms: BTreeMap::new() }
    }

    /// Construct a single-unit directed difference.
    pub fn of(count: impl Into<SignedCount>, unit: Unit) -> Self {
        let count = count.into();
        if count.is_zero() {
            return Self::zero();
        }
        let mut terms = BTreeMap::new();
        terms.insert(unit, count);
        Self { terms }
    }

    /// Construct a single-grain directed difference by name (for example `Difference::grain(-47i64, "mm")`).
    pub fn grain(count: impl Into<SignedCount>, grain_name: &str) -> ArithResult<Self> {
        let unit = Unit::single(grain_name)?;
        Ok(Self::of(count, unit))
    }

    /// View a non-negative [`Amount`] as an upward (or zero) [`Difference`].
    pub fn from_amount(amount: &Amount) -> Self {
        let mut terms = BTreeMap::new();
        for (unit, count) in &amount.terms {
            if !count.is_zero() {
                terms.insert(unit.clone(), SignedCount::from_count(count.clone()));
            }
        }
        Self { terms }
    }

    /// Returns `true` if every grain has zero change.
    pub fn is_zero(&self) -> bool {
        self.terms.is_empty()
    }

    /// All non-zero `(unit, signed_count)` terms in canonical unit order.
    pub fn terms(&self) -> &BTreeMap<Unit, SignedCount> {
        &self.terms
    }

    /// Signed count for one specific `unit` (`0` if absent).
    pub fn count_of(&self, unit: &Unit) -> SignedCount {
        self.terms.get(unit).cloned().unwrap_or_else(SignedCount::zero)
    }

    /// If this difference has exactly one non-zero unit term, return `Some((unit, signed_count))`.
    pub fn single_term(&self) -> Option<(&Unit, &SignedCount)> {
        if self.terms.len() == 1 {
            self.terms.iter().next()
        } else {
            None
        }
    }

    /// Overall [`Direction`] when this difference is zero or single-grain.
    ///
    /// Returns `None` for multi-grain differences (such as `-1 a + 1 b`), where
    /// different grains move independently; inspect individual grains with [`Self::direction_of`].
    pub fn direction(&self) -> Option<Direction> {
        if self.terms.is_empty() {
            return Some(Direction::Same);
        }
        if let Some((_, count)) = self.single_term() {
            if count.is_positive() {
                Some(Direction::Up)
            } else if count.is_negative() {
                Some(Direction::Down)
            } else {
                Some(Direction::Same)
            }
        } else {
            None
        }
    }

    /// Direction of change along one specific `unit`.
    pub fn direction_of(&self, unit: &Unit) -> Direction {
        let c = self.count_of(unit);
        if c.is_positive() {
            Direction::Up
        } else if c.is_negative() {
            Direction::Down
        } else {
            Direction::Same
        }
    }

    /// Reverse every direction (`+1 a` becomes `-1 a`; `-1 a + 1 b` becomes `+1 a - 1 b`).
    pub fn negate(&self) -> Self {
        let mut terms = BTreeMap::new();
        for (unit, count) in &self.terms {
            terms.insert(unit.clone(), count.negate());
        }
        Self { terms }
    }

    /// Combine two directed differences (`+`).
    pub fn add(&self, other: &Self) -> Self {
        let mut terms = self.terms.clone();
        for (unit, delta) in &other.terms {
            let updated = match terms.get(unit) {
                Some(existing) => existing.add(delta),
                None => delta.clone(),
            };
            if updated.is_zero() {
                terms.remove(unit);
            } else {
                terms.insert(unit.clone(), updated);
            }
        }
        Self { terms }
    }

    /// Subtract two directed differences (`self - other`).
    pub fn sub(&self, other: &Self) -> Self {
        self.add(&other.negate())
    }

    /// Scale a directed difference by a [`SignedCount`].
    pub fn scale(&self, factor: &SignedCount) -> Self {
        if factor.is_zero() || self.is_zero() {
            return Self::zero();
        }
        let mut terms = BTreeMap::new();
        for (unit, count) in &self.terms {
            let prod = count.mul(factor);
            if !prod.is_zero() {
                terms.insert(unit.clone(), prod);
            }
        }
        Self { terms }
    }

    /// Pair two directed differences into product grains.
    pub fn pair(&self, other: &Self) -> ArithResult<Self> {
        let mut out = Self::zero();
        for (u1, c1) in &self.terms {
            for (u2, c2) in &other.terms {
                let paired_unit = u1.pair(u2)?;
                let paired_count = c1.mul(c2);
                out = out.add(&Self::of(paired_count, paired_unit));
            }
        }
        Ok(out)
    }
}

impl fmt::Display for Difference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.terms.is_empty() {
            return write!(f, "0");
        }
        for (idx, (unit, count)) in self.terms.iter().enumerate() {
            let mag = count.magnitude();
            let body = format_amount_term(mag, unit);
            if idx == 0 {
                if count.is_negative() {
                    write!(f, "-{body}")?;
                } else {
                    write!(f, "+{body}")?;
                }
            } else if count.is_negative() {
                write!(f, " - {body}")?;
            } else {
                write!(f, " + {body}")?;
            }
        }
        Ok(())
    }
}
