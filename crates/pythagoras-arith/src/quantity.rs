//! Grained quantities: [`Amount`], [`Difference`], and [`Direction`].
//!
//! Matching grains combine directly (`3a + 4a = 7a`), while different grains
//! stay distinct (`1a + 1b = 1a + 1b`, `0px + 0tick = 0px + 0tick`). Every
//! quantity—including zero—keeps its explicit grain (`0px` stays `0px`, bare
//! `0` stays dimensionless `0`). Directed difference (`A - B`) never clamps to
//! zero and separates signed changes from non-negative amounts.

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

/// A strictly non-negative multi-grain quantity (`0`, `0px`, `7a`, `1a + 1b`, `12px^2`).
///
/// Every unit present in an `Amount` is preserved explicitly even at count `0`,
/// so `0px` stays in `px`, `0px + 0tick` stays `0px + 0tick`, and bare `0` stays
/// dimensionless (`Unit::bare()`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Amount {
    terms: BTreeMap<Unit, Count>,
}

impl Default for Amount {
    fn default() -> Self {
        Self::zero()
    }
}

impl Amount {
    /// The bare dimensionless zero `0` (`0` of `Unit::bare()`).
    pub fn zero() -> Self {
        Self::of(Count::zero(), Unit::bare())
    }

    pub(crate) fn empty() -> Self {
        Self {
            terms: BTreeMap::new(),
        }
    }

    /// Construct a single-unit amount (for example `Amount::of(12u64, px2)` or `Amount::of(0u64, px)`).
    pub fn of(count: impl Into<Count>, unit: Unit) -> Self {
        let mut terms = BTreeMap::new();
        terms.insert(unit, count.into());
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

    /// Returns `true` if every grain present in this amount has count `0`.
    pub fn is_zero(&self) -> bool {
        self.terms.values().all(Count::is_zero)
    }

    /// Returns `true` when two amounts have the exact same nonzero count for every unit,
    /// ignoring recorded zero-valued grains (`1px` and `1px + 0tick` have the same value;
    /// `0px` and `0` have the same value).
    pub fn same_value(&self, other: &Self) -> bool {
        self.terms
            .iter()
            .filter(|(_, count)| !count.is_zero())
            .eq(other.terms.iter().filter(|(_, count)| !count.is_zero()))
    }

    /// All `(unit, count)` terms in canonical unit order (including explicit zero terms).
    pub fn terms(&self) -> &BTreeMap<Unit, Count> {
        &self.terms
    }

    /// Exact count present for one specific `unit` (`0` if absent).
    pub fn count_of(&self, unit: &Unit) -> Count {
        self.terms.get(unit).cloned().unwrap_or_else(Count::zero)
    }

    /// If this amount carries exactly one unit term (even at count `0`), return `Some((unit, count))`.
    pub fn single_term(&self) -> Option<(&Unit, &Count)> {
        if self.terms.len() == 1 {
            self.terms.iter().next()
        } else {
            None
        }
    }

    pub(crate) fn add_term(&mut self, unit: Unit, count: Count) {
        let updated = match self.terms.get(&unit) {
            Some(existing) => existing.add(&count),
            None => count,
        };
        self.terms.insert(unit, updated);
    }

    /// Combine two amounts (`+`): matching grains add directly; different grains stay separate
    /// (including typed zeros: `0px + 0tick = 0px + 0tick`).
    pub fn add(&self, other: &Self) -> Self {
        let mut out = self.clone();
        for (unit, count) in &other.terms {
            out.add_term(unit.clone(), count.clone());
        }
        out
    }

    /// Directed difference `self - other` (lossless, preserves units even when cancelling to zero).
    pub fn difference(&self, other: &Self) -> Difference {
        Difference::from(self).sub(&Difference::from(other))
    }

    /// Bounded repetition (scaling): repeat this amount `factor` times (preserving all units).
    pub fn scale(&self, factor: &Count) -> Self {
        let terms = self
            .terms
            .iter()
            .map(|(unit, count)| (unit.clone(), count.mul(factor)))
            .collect();
        Self { terms }
    }

    /// Pairing (product grains): pairs every unit of `self` with every unit of `other`
    /// (`3px` paired with `4px` gives `12px^2`; `0px` paired with `0px` gives `0px^2`).
    pub fn pair(&self, other: &Self) -> ArithResult<Self> {
        let mut out = Self::empty();
        for (u1, c1) in &self.terms {
            for (u2, c2) in &other.terms {
                out.add_term(u1.pair(u2)?, c1.mul(c2));
            }
        }
        if out.terms.is_empty() {
            Ok(Self::zero())
        } else {
            Ok(out)
        }
    }

    fn pair_bounded(&self, other: &Self) -> ArithResult<Self> {
        use crate::measure::MAX_RATIO_TERMS;
        use crate::number::check_pow_term_ops;
        check_pow_term_ops(self.terms.len(), other.terms.len())?;
        let mut out = Self::empty();
        for (u1, c1) in &self.terms {
            for (u2, c2) in &other.terms {
                let unit = u1.pair(u2)?;
                let prod = c1.mul(c2);
                if let Some(existing) = out.terms.get_mut(&unit) {
                    *existing = existing.add(&prod);
                } else {
                    if out.terms.len() >= MAX_RATIO_TERMS {
                        return Err(ArithError::new(
                            ArithErrorCategory::InvalidInput,
                            format!(
                                "Exponentiation exceeded the limit of {MAX_RATIO_TERMS} distinct terms."
                            ),
                        ));
                    }
                    out.terms.insert(unit, prod);
                }
            }
        }
        if out.terms.is_empty() {
            Ok(Self::zero())
        } else {
            Ok(out)
        }
    }

    fn max_bits(&self) -> usize {
        self.terms.values().map(Count::bit_len).max().unwrap_or(0)
    }

    /// Exact positive whole-number exponentiation (`self^exp`, `exp >= 1`) by repeated squaring.
    ///
    /// Preserves all grains and recorded zeros (`p^1 == p`, `p^2 == p * p`).
    /// Rejects `exp == 0` and enforces bit-length and term-count safety limits.
    pub fn pow(&self, exp: u32) -> ArithResult<Self> {
        use crate::number::{check_pow_bit_budget, check_pow_initial_bits, pow_zero_error};
        if exp == 0 {
            return Err(pow_zero_error());
        }
        if exp == 1 {
            return Ok(self.clone());
        }
        check_pow_initial_bits(self.max_bits(), exp)?;
        let mut base = self.clone();
        let mut acc: Option<Self> = None;
        let mut e = exp;
        while e > 0 {
            if e & 1 == 1 {
                acc = Some(match acc {
                    None => base.clone(),
                    Some(prev) => {
                        check_pow_bit_budget(prev.max_bits(), base.max_bits())?;
                        prev.pair_bounded(&base)?
                    }
                });
            }
            e = e.wrapping_shr(1);
            if e > 0 {
                let b = base.max_bits();
                check_pow_bit_budget(b, b)?;
                base = base.pair_bounded(&base)?;
            }
        }
        Ok(acc.unwrap_or_else(|| self.clone()))
    }

    /// Apply a signed [`Difference`] to this [`Amount`], failing cleanly if any
    /// grain would drop below zero. Units are preserved even when a grain reaches zero.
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
            result_terms.insert(unit.clone(), nonneg);
        }
        Ok(Self {
            terms: result_terms,
        })
    }
}

fn format_term(count: &Count, unit: &Unit) -> String {
    if unit.is_bare() {
        count.to_string()
    } else {
        format!("{count}{unit}")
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
            write!(f, "{}", format_term(count, unit))?;
        }
        Ok(())
    }
}

/// A signed per-grain directed change (`+0`, `+0px`, `+1a`, `-1a`, `-1a + 1b`).
///
/// Every unit present in a `Difference` is preserved explicitly even at count `0`,
/// and every `Difference` always displays a leading `+` or `-` sign so it stays
/// visually distinct from a non-negative [`Amount`] (`4a - 4a = +0a`,
/// `(+0px) + (+2tick) = +0px + 2tick`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Difference {
    terms: BTreeMap<Unit, SignedCount>,
}

impl Default for Difference {
    fn default() -> Self {
        Self::zero()
    }
}

impl Difference {
    /// Bare dimensionless zero difference (`+0`, direction [`Direction::Same`]).
    pub fn zero() -> Self {
        Self::of(SignedCount::zero(), Unit::bare())
    }

    pub(crate) fn empty() -> Self {
        Self {
            terms: BTreeMap::new(),
        }
    }

    /// Construct a single-unit directed difference (preserving the unit even at `0`).
    pub fn of(count: impl Into<SignedCount>, unit: Unit) -> Self {
        let mut terms = BTreeMap::new();
        terms.insert(unit, count.into());
        Self { terms }
    }

    /// Construct a single-grain directed difference by name.
    pub fn grain(count: impl Into<SignedCount>, grain_name: &str) -> ArithResult<Self> {
        Ok(Self::of(count, Unit::of(grain_name)?))
    }

    /// Returns `true` if every grain present has zero change.
    pub fn is_zero(&self) -> bool {
        self.terms.values().all(SignedCount::is_zero)
    }

    /// All `(unit, signed_count)` terms in canonical unit order (including explicit zero terms).
    pub fn terms(&self) -> &BTreeMap<Unit, SignedCount> {
        &self.terms
    }

    /// Signed count for one specific `unit` (`0` if absent).
    pub fn count_of(&self, unit: &Unit) -> SignedCount {
        self.terms
            .get(unit)
            .cloned()
            .unwrap_or_else(SignedCount::zero)
    }

    /// If this difference carries exactly one unit term (even at `0`), return `Some((unit, signed_count))`.
    pub fn single_term(&self) -> Option<(&Unit, &SignedCount)> {
        if self.terms.len() == 1 {
            self.terms.iter().next()
        } else {
            None
        }
    }

    /// Overall [`Direction`] of this change:
    /// - `Some(Same)` when every present grain has zero change
    /// - `Some(Up)` when every non-zero grain moved upward (e.g. `+2a + 3b`, `0a + 3b`)
    /// - `Some(Down)` when every non-zero grain moved downward (e.g. `-2a - 3b`, `0a - 3b`)
    /// - `None` when grains moved in opposing directions (e.g. `+2a - 3b`)
    pub fn direction(&self) -> Option<Direction> {
        if self.is_zero() {
            return Some(Direction::Same);
        }
        let has_pos = self.terms.values().any(SignedCount::is_positive);
        let has_neg = self.terms.values().any(SignedCount::is_negative);
        match (has_pos, has_neg) {
            (true, false) => Some(Direction::Up),
            (false, true) => Some(Direction::Down),
            _ => None,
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

    /// Reverse every direction (`+1a` becomes `-1a`; `0px` stays `0px`).
    pub fn negate(&self) -> Self {
        let terms = self
            .terms
            .iter()
            .map(|(unit, count)| (unit.clone(), count.negate()))
            .collect();
        Self { terms }
    }

    pub(crate) fn add_term(&mut self, unit: Unit, delta: SignedCount) {
        let updated = match self.terms.get(&unit) {
            Some(existing) => existing.add(&delta),
            None => delta,
        };
        self.terms.insert(unit, updated);
    }

    /// Combine two directed differences (`+`).
    pub fn add(&self, other: &Self) -> Self {
        let mut out = self.clone();
        for (unit, delta) in &other.terms {
            out.add_term(unit.clone(), delta.clone());
        }
        out
    }

    /// Subtract two directed differences (`self - other`).
    pub fn sub(&self, other: &Self) -> Self {
        self.add(&other.negate())
    }

    /// Scale a directed difference by a [`SignedCount`] (preserving all units).
    pub fn scale(&self, factor: &SignedCount) -> Self {
        let terms = self
            .terms
            .iter()
            .map(|(unit, count)| (unit.clone(), count.mul(factor)))
            .collect();
        Self { terms }
    }

    /// Pairing (bilinear product of signed differences): pairs every unit of `self`
    /// with every unit of `other` (`(-3px)` paired with `(-3px)` gives `+9px^2`;
    /// `(-3px)` paired with `(+4tick)` gives `-12px·tick`; `0px` paired with `0px` gives `0px^2`).
    pub fn pair(&self, other: &Self) -> ArithResult<Self> {
        let mut out = Self::empty();
        for (u1, c1) in &self.terms {
            for (u2, c2) in &other.terms {
                out.add_term(u1.pair(u2)?, c1.mul(c2));
            }
        }
        if out.terms.is_empty() {
            Ok(Self::zero())
        } else {
            Ok(out)
        }
    }

    fn pair_bounded(&self, other: &Self) -> ArithResult<Self> {
        use crate::measure::MAX_RATIO_TERMS;
        use crate::number::check_pow_term_ops;
        check_pow_term_ops(self.terms.len(), other.terms.len())?;
        let mut out = Self::empty();
        for (u1, c1) in &self.terms {
            for (u2, c2) in &other.terms {
                let unit = u1.pair(u2)?;
                let prod = c1.mul(c2);
                if let Some(existing) = out.terms.get_mut(&unit) {
                    *existing = existing.add(&prod);
                } else {
                    if out.terms.len() >= MAX_RATIO_TERMS {
                        return Err(ArithError::new(
                            ArithErrorCategory::InvalidInput,
                            format!(
                                "Exponentiation exceeded the limit of {MAX_RATIO_TERMS} distinct terms."
                            ),
                        ));
                    }
                    out.terms.insert(unit, prod);
                }
            }
        }
        if out.terms.is_empty() {
            Ok(Self::zero())
        } else {
            Ok(out)
        }
    }

    fn max_bits(&self) -> usize {
        self.terms
            .values()
            .map(SignedCount::bit_len)
            .max()
            .unwrap_or(0)
    }

    /// Exact positive whole-number exponentiation (`self^exp`, `exp >= 1`) by repeated squaring.
    ///
    /// Preserves signs, grains, and recorded zeros (`(-2)^2 == +4`, `(-2)^3 == -8`, `d^1 == d`).
    /// Rejects `exp == 0` and enforces bit-length and term-count safety limits.
    pub fn pow(&self, exp: u32) -> ArithResult<Self> {
        use crate::number::{check_pow_bit_budget, check_pow_initial_bits, pow_zero_error};
        if exp == 0 {
            return Err(pow_zero_error());
        }
        if exp == 1 {
            return Ok(self.clone());
        }
        if let Some((_, c)) = self.single_term() {
            check_pow_initial_bits(c.bit_len(), exp)?;
        }
        let mut base = self.clone();
        let mut acc: Option<Self> = None;
        let mut e = exp;
        while e > 0 {
            if e & 1 == 1 {
                acc = Some(match acc {
                    None => base.clone(),
                    Some(prev) => {
                        check_pow_bit_budget(prev.max_bits(), base.max_bits())?;
                        prev.pair_bounded(&base)?
                    }
                });
            }
            e = e.wrapping_shr(1);
            if e > 0 {
                let b = base.max_bits();
                check_pow_bit_budget(b, b)?;
                base = base.pair_bounded(&base)?;
            }
        }
        Ok(acc.unwrap_or_else(|| self.clone()))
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
            return write!(f, "+0");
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
