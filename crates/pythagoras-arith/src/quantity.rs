//! Grained quantities: [`Amount`], [`Difference`], and [`Direction`].
//!
//! Matching grains combine directly (`3 a + 4 a = 7 a`), while different grains
//! stay distinct (`1 a + 1 b = 1 a + 1 b`). Directed difference (`A - B`) never
//! clamps to zero and separates signed changes from non-negative amounts.

use core::fmt;
use std::collections::BTreeMap;

use crate::error::{ArithError, ArithErrorCategory, ArithResult};
use crate::grain::Unit;
use crate::number::{Count, SignedCount};

/// Three-way direction (`Down`, `Same`, or `Up`).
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
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Amount {
    terms: BTreeMap<Unit, Count>,
}

impl Amount {
    /// The empty amount `0`.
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
        Ok(Self::of(count, Unit::of(grain_name)?))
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
        if self.terms.len() == 1 { self.terms.iter().next() } else { None }
    }

    /// Combine two amounts (`+`): matching grains add directly; different grains stay separate.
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

    /// Directed difference `self - other` (lossless, never clamps to zero).
    pub fn difference(&self, other: &Self) -> Difference {
        Difference::from(self).sub(&Difference::from(other))
    }

    /// Bounded repetition (scaling): repeat this amount `factor` times (same units).
    pub fn scale(&self, factor: &Count) -> Self {
        if factor.is_zero() || self.is_zero() {
            return Self::zero();
        }
        let terms = self
            .terms
            .iter()
            .map(|(unit, count)| (unit.clone(), count.mul(factor)))
            .collect();
        Self { terms }
    }

    /// Pairing (product grains): pairs every unit of `self` with every unit of `other`
    /// (`3 px` paired with `4 px` gives `12 px^2`).
    pub fn pair(&self, other: &Self) -> ArithResult<Self> {
        let mut out = Self::zero();
        for (u1, c1) in &self.terms {
            for (u2, c2) in &other.terms {
                out = out.add(&Self::of(c1.mul(c2), u1.pair(u2)?));
            }
        }
        Ok(out)
    }

    /// Apply a signed [`Difference`] to this [`Amount`], failing cleanly if any
    /// grain would drop below zero.
    pub fn apply(&self, change: &Difference) -> ArithResult<Self> {
        let mut result_terms = self.terms.clone();
        for (unit, delta) in &change.terms {
            let updated = SignedCount::from_count(self.count_of(unit)).add(delta);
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

fn format_term(count: &Count, unit: &Unit) -> String {
    if unit.is_bare() { count.to_string() } else { format!("{count} {unit}") }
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
            write!(f, "{}", format_term(count, unit))?;
        }
        Ok(())
    }
}

/// A signed per-grain directed change (`0`, `+1 a`, `-1 a`, `-1 a + 1 b`).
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

    /// Construct a single-grain directed difference by name.
    pub fn grain(count: impl Into<SignedCount>, grain_name: &str) -> ArithResult<Self> {
        Ok(Self::of(count, Unit::of(grain_name)?))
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
        if self.terms.len() == 1 { self.terms.iter().next() } else { None }
    }

    /// Overall [`Direction`] when this difference is zero or single-grain (`None` for mixed grains).
    pub fn direction(&self) -> Option<Direction> {
        if self.terms.is_empty() {
            return Some(Direction::Same);
        }
        let (_, count) = self.single_term()?;
        Some(if count.is_positive() {
            Direction::Up
        } else if count.is_negative() {
            Direction::Down
        } else {
            Direction::Same
        })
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

    /// Reverse every direction (`+1 a` becomes `-1 a`).
    pub fn negate(&self) -> Self {
        let terms = self
            .terms
            .iter()
            .map(|(unit, count)| (unit.clone(), count.negate()))
            .collect();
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
        let terms = self
            .terms
            .iter()
            .map(|(unit, count)| (unit.clone(), count.mul(factor)))
            .collect();
        Self { terms }
    }
}

impl From<&Amount> for Difference {
    fn from(amount: &Amount) -> Self {
        let terms = amount
            .terms
            .iter()
            .map(|(unit, count)| (unit.clone(), SignedCount::from_count(count.clone())))
            .collect();
        Self { terms }
    }
}

impl From<Amount> for Difference {
    fn from(amount: Amount) -> Self {
        Self::from(&amount)
    }
}

impl From<&Difference> for Difference {
    fn from(diff: &Difference) -> Self {
        diff.clone()
    }
}

impl fmt::Display for Difference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.terms.is_empty() {
            return write!(f, "0");
        }
        for (idx, (unit, count)) in self.terms.iter().enumerate() {
            let body = format_term(count.magnitude(), unit);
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
