//! Exact measurement (Euclidean division), unreduced recorded ratios, and bounded repetition.
//!
//! - [`measure`] divides any single-grain [`Amount`] or [`Difference`] by a positive
//!   same-grain step, returning exact whole steps and non-negative leftover.
//! - [`Ratio`] is an exact **unreduced** sum over `(bottom_unit, top_unit, denominator)`
//!   records (`20/40`, `47px/10tick`, `42/3y`, `1/3 + 2/4`, `33x + 14y + 33/4q`). Neither
//!   downward reduction nor upward common-denominator scaling happens silently:
//!   [`Ratio::combine`] aligns matching-unit terms via least common multiple,
//!   [`Ratio::simplify`] combines and reduces to lowest terms, and [`Ratio::cancel`]
//!   removes a chosen factor or matching unit explicitly.
//! - [`repeat`] runs any finite step function a declared [`Count`] of times.

use core::cmp::Ordering;
use core::fmt;
use std::collections::{BTreeMap, BTreeSet};

use crate::error::{ArithError, ArithErrorCategory, ArithResult};
use crate::grain::Unit;
use crate::number::{Count, SignedCount};
use crate::quantity::{Amount, Difference, Direction};

/// The exact result of measuring a total quantity by a positive step:
/// `total = steps * step_unit + remainder`, with `0 <= remainder < step_unit`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Measurement {
    steps: SignedCount,
    step_unit: Amount,
    remainder: Amount,
}

impl Measurement {
    /// Whole number of `step_unit` copies fitting underneath the measured total.
    pub fn steps(&self) -> &SignedCount {
        &self.steps
    }

    /// The positive measuring step that was used (for example `10mm`).
    pub fn step_unit(&self) -> &Amount {
        &self.step_unit
    }

    /// Exact non-negative leftover (`0 <= remainder < step_unit`, same grain).
    pub fn remainder(&self) -> &Amount {
        &self.remainder
    }

    /// Reconstruct `steps * step_unit + remainder` identically as a [`Difference`].
    pub fn reconstruct(&self) -> Difference {
        Difference::from(&self.step_unit)
            .scale(&self.steps)
            .add(&Difference::from(&self.remainder))
    }
}

impl fmt::Display for Measurement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} step(s) of ({}) with ({}) leftover",
            self.steps, self.step_unit, self.remainder
        )
    }
}

fn require_positive_single_grain<'a>(
    amount: &'a Amount,
    label: &str,
) -> ArithResult<(&'a Unit, &'a Count)> {
    if amount.is_zero() {
        return Err(ArithError::new(
            ArithErrorCategory::DivisionByZero,
            format!("{label} cannot be zero."),
        ));
    }
    amount.single_term().ok_or_else(|| {
        ArithError::new(
            ArithErrorCategory::InvalidInput,
            format!("{label} ({amount}) must be a single-grain amount."),
        )
    })
}

/// Measure any single-grain [`Amount`] or [`Difference`] by a positive same-grain `step`
/// using exact Euclidean division.
///
/// Examples:
/// - `measure(&47_mm, &10_mm)` → `4` steps, `7mm` leftover.
/// - `measure(&neg_47_mm, &10_mm)` → `-5` steps, `3mm` leftover.
pub fn measure(total: impl Into<Difference>, step: &Amount) -> ArithResult<Measurement> {
    let total = total.into();
    let (step_unit, step_count) = require_positive_single_grain(step, "Measuring step")?;
    let Some((total_unit, total_count)) = total.single_term() else {
        return Err(ArithError::new(
            ArithErrorCategory::InvalidInput,
            format!("Cannot measure multi-grain quantity ({total}) by ({step})."),
        ));
    };
    if total_unit != step_unit {
        return Err(ArithError::new(
            ArithErrorCategory::GrainMismatch,
            format!(
                "Cannot measure ({total}) using step ({step}) because their grains \"{total_unit}\" and \"{step_unit}\" do not match."
            ),
        ));
    }
    let (steps, rem_count) = total_count.div_rem_euclid(step_count)?;
    Ok(Measurement {
        steps,
        step_unit: step.clone(),
        remainder: Amount::of(rem_count, step_unit.clone()),
    })
}

/// Maximum number of distinct `(bottom_unit, top_unit, denominator)` terms permitted in a
/// single [`Ratio`] before requiring explicit [`Ratio::combine`] or [`Ratio::simplify`].
pub const MAX_RATIO_TERMS: usize = 100_000;

/// Recorded denominator of a single term inside a [`Ratio`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Denominator {
    /// A plain quantity that has never undergone division (for example `33x` or `11`),
    /// always paired with a bare bottom unit.
    Plain,
    /// An explicitly recorded non-zero denominator count (for example `/1`, `/2`, `/4q`,
    /// or `/-5tick`).
    Recorded(SignedCount),
}

impl Denominator {
    /// Returns `true` if this denominator is a recorded negative count.
    pub fn is_negative(&self) -> bool {
        matches!(self, Self::Recorded(d) if d.is_negative())
    }

    /// Returns the effective signed denominator count (`+1` for [`Denominator::Plain`]).
    pub fn effective_count(&self) -> SignedCount {
        match self {
            Self::Plain => SignedCount::one(),
            Self::Recorded(d) => d.clone(),
        }
    }
}

/// An exact, **unreduced** multi-term ratio over `(bottom_unit, top_unit, denominator)`
/// records (for example `20/40`, `47px/10tick`, `42/3y`, `1/3 + 2/4`, `33x + 14y + 33/4q`,
/// `16/2 + 4/3 + 1/7 + 8dx/2 + 1dx/3 + 1dx^2/2`).
///
/// Every term keeps its own `(bottom_unit, top_unit)` pair and its own [`Denominator`]
/// (`Plain` for untouched quantities, or `Recorded(d)` for explicit non-zero denominators).
/// Neither downward simplification (`2/6 -> 1/3`), upward scaling (`1/2 + 1/3 -> 5/6`),
/// denominator signs (`10/-5 != -10/5`), nor matching units (`20mm/40mm`) are ever silently
/// altered. Only terms with identical units and identical denominators accumulate directly,
/// keeping `+` and `*` strictly commutative, associative, and distributive under stored `==`.
///
/// Use [`Ratio::combine`] to align matching-unit terms onto their least common denominator,
/// [`Ratio::simplify`] to combine and reduce to lowest terms with positive denominators,
/// [`Ratio::cancel`] to remove a specific factor or unit, and [`Ratio::same_proportion`] /
/// [`Ratio::compare_proportion`] to compare rational values across matching unit domains.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Ratio {
    terms: BTreeMap<(Unit, Unit, Denominator), SignedCount>,
}

fn term_direction(num: &SignedCount, den: &SignedCount) -> Direction {
    if num.is_zero() {
        Direction::Same
    } else if num.is_negative() == den.is_negative() {
        Direction::Up
    } else {
        Direction::Down
    }
}

fn compare_fraction_pair(
    (a, b): (&SignedCount, &SignedCount),
    (c, d): (&SignedCount, &SignedCount),
) -> Direction {
    let lhs = a.mul(d);
    let rhs = c.mul(b);
    let ord = if b.is_negative() != d.is_negative() {
        rhs.cmp(&lhs)
    } else {
        lhs.cmp(&rhs)
    };
    match ord {
        Ordering::Less => Direction::Down,
        Ordering::Equal => Direction::Same,
        Ordering::Greater => Direction::Up,
    }
}

fn format_unit_pair_label(top: &Unit, bottom: &Unit) -> String {
    if top.is_bare() && bottom.is_bare() {
        "dimensionless".to_string()
    } else if bottom.is_bare() {
        top.to_string()
    } else if top.is_bare() {
        if bottom.factors().len() == 1 {
            format!("per {bottom}")
        } else {
            format!("per ({bottom})")
        }
    } else if bottom.factors().len() == 1 {
        format!("{top}/{bottom}")
    } else {
        format!("{top}/({bottom})")
    }
}

fn format_ratio_term(
    f: &mut fmt::Formatter<'_>,
    top: &Unit,
    bottom: &Unit,
    den: &Denominator,
    num: &SignedCount,
) -> fmt::Result {
    match den {
        Denominator::Plain => {
            if top.is_bare() {
                write!(f, "{num}")
            } else {
                write!(f, "{num}{top}")
            }
        }
        Denominator::Recorded(d) => {
            if top.is_bare() {
                write!(f, "{num}")?;
            } else {
                write!(f, "{num}{top}")?;
            }
            write!(f, "/")?;
            if bottom.is_bare() {
                write!(f, "{d}")
            } else if bottom.factors().len() == 1 {
                write!(f, "{d}{bottom}")
            } else {
                write!(f, "({d}{bottom})")
            }
        }
    }
}

impl Ratio {
    /// Construct an unreduced dimensionless ratio `numerator / denominator` (`denominator != 0`).
    pub fn new(
        numerator: impl Into<SignedCount>,
        denominator: impl Into<SignedCount>,
    ) -> ArithResult<Self> {
        Self::rate(numerator, denominator, Unit::bare(), Unit::bare())
    }

    /// Construct an unreduced single-term ratio `numerator / denominator` (`denominator != 0`)
    /// with `top_unit / bottom_unit`. Units are never cancelled (`mm / mm` stays `mm/mm`;
    /// `px·tick / tick` stays `px·tick/tick`), and neither numeric factors nor signs are
    /// silently altered.
    pub fn rate(
        numerator: impl Into<SignedCount>,
        denominator: impl Into<SignedCount>,
        top_unit: Unit,
        bottom_unit: Unit,
    ) -> ArithResult<Self> {
        let numerator = numerator.into();
        let denominator = denominator.into();
        if denominator.is_zero() {
            return Err(ArithError::new(
                ArithErrorCategory::DivisionByZero,
                format!("Ratio denominator cannot be zero ({numerator}/0)."),
            ));
        }
        let mut terms = BTreeMap::new();
        terms.insert(
            (bottom_unit, top_unit, Denominator::Recorded(denominator)),
            numerator,
        );
        Ok(Self { terms })
    }

    /// Lift any [`Amount`] or [`Difference`] (single-grain or multi-grain) into a [`Ratio`]
    /// keeping every term as a plain, undivided quantity ([`Denominator::Plain`]).
    pub fn from_quantity(qty: impl Into<Difference>) -> Self {
        let diff = qty.into();
        let mut terms = BTreeMap::new();
        for (unit, count) in diff.terms() {
            terms.insert(
                (Unit::bare(), unit.clone(), Denominator::Plain),
                count.clone(),
            );
        }
        if terms.is_empty() {
            terms.insert(
                (Unit::bare(), Unit::bare(), Denominator::Plain),
                SignedCount::zero(),
            );
        }
        Self { terms }
    }

    /// Construct an unreduced ratio between a numerator quantity (single-grain or multi-grain
    /// [`Amount`] or [`Difference`]) and a single-grain non-zero denominator quantity
    /// (preserving all recorded units—including zero terms—and both signs).
    pub fn between(
        numerator: impl Into<Difference>,
        denominator: impl Into<Difference>,
    ) -> ArithResult<Self> {
        let numerator = numerator.into();
        let denominator = denominator.into();
        if denominator.is_zero() {
            return Err(ArithError::new(
                ArithErrorCategory::DivisionByZero,
                "Ratio denominator cannot be zero.",
            ));
        }
        let Some((den_unit, den_count)) = denominator.single_term() else {
            return Err(ArithError::new(
                ArithErrorCategory::InvalidInput,
                format!("Ratio denominator ({denominator}) must be a single-grain quantity."),
            ));
        };
        if numerator.terms().len() > MAX_RATIO_TERMS {
            return Err(ArithError::new(
                ArithErrorCategory::InvalidInput,
                format!(
                    "Ratio exceeded the limit of {MAX_RATIO_TERMS} distinct terms (use `combine` or `simplify` when terms share units with different denominators)."
                ),
            ));
        }
        let mut terms = BTreeMap::new();
        for (num_unit, num_count) in numerator.terms() {
            terms.insert(
                (
                    den_unit.clone(),
                    num_unit.clone(),
                    Denominator::Recorded(den_count.clone()),
                ),
                num_count.clone(),
            );
        }
        if terms.is_empty() {
            terms.insert(
                (
                    den_unit.clone(),
                    Unit::bare(),
                    Denominator::Recorded(den_count.clone()),
                ),
                SignedCount::zero(),
            );
        }
        Ok(Self { terms })
    }

    /// All `((bottom_unit, top_unit, denominator), numerator)` entries in canonical order.
    pub fn terms(&self) -> &BTreeMap<(Unit, Unit, Denominator), SignedCount> {
        &self.terms
    }

    /// If this ratio carries exactly one stored term, return
    /// `Some((top_unit, bottom_unit, denominator, numerator))`.
    pub fn single_term(&self) -> Option<(&Unit, &Unit, &Denominator, &SignedCount)> {
        if self.terms.len() == 1 {
            self.terms.iter().next().map(|((b, t, d), n)| (t, b, d, n))
        } else {
            None
        }
    }

    /// Returns `true` if this ratio has a single dimensionless term.
    pub fn is_bare_single(&self) -> bool {
        matches!(self.single_term(), Some((t, b, _, _)) if t.is_bare() && b.is_bare())
    }

    /// Returns `true` if every recorded term is dimensionless (`top` and `bottom` both bare).
    pub fn is_dimensionless(&self) -> bool {
        self.terms
            .keys()
            .all(|(b, t, _)| b.is_bare() && t.is_bare())
    }

    /// Returns `true` if every individually recorded term has a zero numerator
    /// (`0/2 + 0/4` is `true`, whereas `1/2 - 2/4` is `false`).
    pub fn has_all_zero_terms(&self) -> bool {
        self.terms.values().all(SignedCount::is_zero)
    }

    /// Returns `true` if every recorded `(bottom_unit, top_unit)` group sums to rational zero
    /// (`true` for both `0/2 + 0/4` and `1/2 - 2/4`).
    pub fn is_proportionally_zero(&self) -> bool {
        self.combine().terms.values().all(SignedCount::is_zero)
    }

    /// Alias for [`Ratio::is_proportionally_zero`]: returns `true` when the represented
    /// rational value is zero on every recorded unit pair.
    pub fn is_zero(&self) -> bool {
        self.is_proportionally_zero()
    }

    fn unit_groups(&self) -> BTreeMap<(Unit, Unit), (SignedCount, SignedCount)> {
        let combined = self.combine();
        let mut groups = BTreeMap::new();
        for ((b, t, d), n) in combined.terms {
            groups.insert((b, t), (n, d.effective_count()));
        }
        groups
    }

    /// Overall sign direction (`Some(Down)`, `Some(Same)`, `Some(Up)`) across all recorded
    /// unit pairs after projecting each unit pair's exact rational sum (`direction(1/2 - 2/4)
    /// = Same`, `direction(1/2 - 1/3) = Up`), or `None` when different unit pairs have
    /// opposing signs (`1/2 - 1px`).
    pub fn direction(&self) -> Option<Direction> {
        let groups = self.unit_groups();
        let mut saw_up = false;
        let mut saw_down = false;
        for (num, den) in groups.values() {
            match term_direction(num, den) {
                Direction::Up => saw_up = true,
                Direction::Down => saw_down = true,
                Direction::Same => {}
            }
        }
        match (saw_up, saw_down) {
            (false, false) => Some(Direction::Same),
            (true, false) => Some(Direction::Up),
            (false, true) => Some(Direction::Down),
            (true, true) => None,
        }
    }

    fn require_same_unit_groups(
        &self,
        other: &Self,
        g1: &BTreeMap<(Unit, Unit), (SignedCount, SignedCount)>,
        g2: &BTreeMap<(Unit, Unit), (SignedCount, SignedCount)>,
        verb: &str,
    ) -> ArithResult<()> {
        if !g1.keys().eq(g2.keys()) {
            if g1.len() == 1 && g2.len() == 1 {
                if let (Some((b1, t1)), Some((b2, t2))) = (g1.keys().next(), g2.keys().next()) {
                    return Err(ArithError::new(
                        ArithErrorCategory::GrainMismatch,
                        format!(
                            "Cannot {verb} ratios with different units: \"{}\" and \"{}\".",
                            format_unit_pair_label(t1, b1),
                            format_unit_pair_label(t2, b2),
                        ),
                    ));
                }
            }
            return Err(ArithError::new(
                ArithErrorCategory::GrainMismatch,
                format!(
                    "Cannot {verb} ratios ({self}) and ({other}) because their units do not match."
                ),
            ));
        }
        Ok(())
    }

    /// Check whether `self` and `other` have matching recorded unit pairs and represent the
    /// exact same proportion (`A * D == C * B`) on every unit pair, without altering either
    /// stored record.
    pub fn same_proportion(&self, other: &Self) -> ArithResult<bool> {
        Ok(self.compare_proportion(other)? == Some(Direction::Same))
    }

    /// Compare two ratios with matching recorded unit pairs via `A * D` vs `C * B` on every
    /// unit pair (accounting for denominator signs and multi-denominator sums without altering
    /// either stored record). Returns `Ok(None)` when different unit pairs disagree in direction.
    pub fn compare_proportion(&self, other: &Self) -> ArithResult<Option<Direction>> {
        let g1 = self.unit_groups();
        let g2 = other.unit_groups();
        self.require_same_unit_groups(other, &g1, &g2, "compare")?;
        let mut saw_up = false;
        let mut saw_down = false;
        for ((_, (a, b)), (_, (c, d))) in g1.iter().zip(g2.iter()) {
            match compare_fraction_pair((a, b), (c, d)) {
                Direction::Up => saw_up = true,
                Direction::Down => saw_down = true,
                Direction::Same => {}
            }
        }
        Ok(match (saw_up, saw_down) {
            (false, false) => Some(Direction::Same),
            (true, false) => Some(Direction::Up),
            (false, true) => Some(Direction::Down),
            (true, true) => None,
        })
    }

    /// Negate every term of this ratio (`-A/B`, keeping every denominator and unit intact).
    pub fn negate(&self) -> Self {
        let terms = self
            .terms
            .iter()
            .map(|(k, n)| (k.clone(), n.negate()))
            .collect();
        Self { terms }
    }

    /// Exact addition `self + other`: accumulates numerators strictly when both units and
    /// recorded denominators match; keeps distinct denominators and plain quantities separate
    /// without silent scaling (`1/2 + 1/3` stays `1/2 + 1/3`; `33x + 14y + 33/4q` stays
    /// `33x + 14y + 33/4q`). Strictly commutative and associative under stored `==`.
    pub fn add(&self, other: &Self) -> Self {
        let mut terms = self.terms.clone();
        for (key, num) in &other.terms {
            if let Some(existing) = terms.get_mut(key) {
                *existing = existing.add(num);
            } else {
                terms.insert(key.clone(), num.clone());
            }
        }
        Self { terms }
    }

    /// Exact subtraction `self - other` (strictly preserves distinct denominators and signs).
    pub fn sub(&self, other: &Self) -> Self {
        self.add(&other.negate())
    }

    /// Exact multiplication distributing across all `(bottom_unit, top_unit, denominator)`
    /// terms (never auto-reduces, never auto-scales across distinct denominators, and never
    /// cancels units). Strictly commutative, associative, and distributive over `+` under
    /// stored `==`.
    pub fn mul(&self, other: &Self) -> ArithResult<Self> {
        let mut terms: BTreeMap<(Unit, Unit, Denominator), SignedCount> = BTreeMap::new();
        for ((b1, t1, d1), a) in &self.terms {
            for ((b2, t2, d2), c) in &other.terms {
                let top = t1.pair(t2)?;
                let bottom = b1.pair(b2)?;
                let den = match (d1, d2) {
                    (Denominator::Plain, Denominator::Plain) => Denominator::Plain,
                    (Denominator::Plain, Denominator::Recorded(d))
                    | (Denominator::Recorded(d), Denominator::Plain) => {
                        Denominator::Recorded(d.clone())
                    }
                    (Denominator::Recorded(x), Denominator::Recorded(y)) => {
                        Denominator::Recorded(x.mul(y))
                    }
                };
                let prod = a.mul(c);
                let key = (bottom, top, den);
                if let Some(existing) = terms.get_mut(&key) {
                    *existing = existing.add(&prod);
                } else {
                    if terms.len() >= MAX_RATIO_TERMS {
                        return Err(ArithError::new(
                            ArithErrorCategory::InvalidInput,
                            format!(
                                "Ratio multiplication exceeded the limit of {MAX_RATIO_TERMS} distinct terms (use `combine` or `simplify` when terms share units with different denominators)."
                            ),
                        ));
                    }
                    terms.insert(key, prod);
                }
            }
        }
        Ok(Self { terms })
    }

    pub(crate) fn max_bits(&self) -> usize {
        self.terms
            .iter()
            .map(|((_, _, den), num)| {
                let d_bits = match den {
                    Denominator::Plain => 0,
                    Denominator::Recorded(d) => d.bit_len(),
                };
                num.bit_len().max(d_bits)
            })
            .max()
            .unwrap_or(0)
    }

    /// Exact positive whole-number exponentiation (`self^exp`, `exp >= 1`) by repeated squaring.
    ///
    /// Never introduces synthetic `/1` denominators (`p^1 == p`, `p^2 == p * p`, `p^5 == p^2 * p^3`
    /// under stored `==`), rejects `exp == 0`, and enforces both `MAX_RATIO_TERMS` and `MAX_POW_BITS`.
    pub fn pow(&self, exp: u32) -> ArithResult<Self> {
        use crate::number::{
            check_pow_bit_budget, check_pow_initial_bits, check_pow_term_ops, pow_zero_error,
        };
        if exp == 0 {
            return Err(pow_zero_error());
        }
        if exp == 1 {
            return Ok(self.clone());
        }
        if let Some((_, _, den, num)) = self.single_term() {
            let d_bits = match den {
                Denominator::Plain => 0,
                Denominator::Recorded(d) => d.bit_len(),
            };
            check_pow_initial_bits(num.bit_len().max(d_bits), exp)?;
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
                        check_pow_term_ops(prev.terms.len(), base.terms.len())?;
                        prev.mul(&base)?
                    }
                });
            }
            e = e.wrapping_shr(1);
            if e > 0 {
                let b = base.max_bits();
                check_pow_bit_budget(b, b)?;
                check_pow_term_ops(base.terms.len(), base.terms.len())?;
                base = base.mul(&base)?;
            }
        }
        Ok(acc.unwrap_or_else(|| self.clone()))
    }

    /// Exact division by a single-term non-zero ratio `(a * d) / (b * c)` across every
    /// term of `self` (never auto-reduces or shifts signs).
    ///
    /// Rejects proportionally zero divisors with [`ArithErrorCategory::DivisionByZero`],
    /// and rejects uncombined multi-denominator or multi-unit divisors clearly.
    pub fn divide(&self, other: &Self) -> ArithResult<Self> {
        if other.is_proportionally_zero() {
            return Err(ArithError::new(
                ArithErrorCategory::DivisionByZero,
                format!("Cannot divide ratio ({self}) by zero ratio ({other})."),
            ));
        }
        let Some((top2, bot2, den2, c)) = other.single_term() else {
            let distinct_units: BTreeSet<(&Unit, &Unit)> =
                other.terms.keys().map(|(b, t, _)| (b, t)).collect();
            if distinct_units.len() == 1 {
                return Err(ArithError::new(
                    ArithErrorCategory::InvalidInput,
                    format!(
                        "Cannot divide by uncombined ratio sum ({other}) without assuming scale-invariance across denominators. Use `combine (...)` or `simplify (...)` first."
                    ),
                ));
            }
            return Err(ArithError::new(
                ArithErrorCategory::InvalidInput,
                format!(
                    "Cannot divide by multi-unit ratio ({other}); denominator must be a single unit term."
                ),
            ));
        };
        let d = den2.effective_count();
        let mut terms: BTreeMap<(Unit, Unit, Denominator), SignedCount> = BTreeMap::new();
        for ((bot1, top1, den1), a) in &self.terms {
            let num = a.mul(&d);
            let den = match den1 {
                Denominator::Plain => c.clone(),
                Denominator::Recorded(b) => b.mul(c),
            };
            let top = top1.pair(bot2)?;
            let bottom = bot1.pair(top2)?;
            let key = (bottom, top, Denominator::Recorded(den));
            if let Some(existing) = terms.get_mut(&key) {
                *existing = existing.add(&num);
            } else {
                if terms.len() >= MAX_RATIO_TERMS {
                    return Err(ArithError::new(
                        ArithErrorCategory::InvalidInput,
                        format!(
                            "Ratio division exceeded the limit of {MAX_RATIO_TERMS} distinct terms (use `combine` or `simplify` when terms share units with different denominators)."
                        ),
                    ));
                }
                terms.insert(key, num);
            }
        }
        Ok(Self { terms })
    }

    /// Explicit, opt-in cancellation of a specific positive single-grain (or bare)
    /// [`Amount`] from both numerator and denominator of every recorded term (`cancel 10 in
    /// (20/40)` → `2/4`, `cancel 1tick in (470px·tick/10tick)` → `470px/10`,
    /// `cancel 10tick in (470px·tick/10tick)` → `47px/1`,
    /// `cancel 1mm in (20mm/40mm)` → bare `20/40`).
    ///
    /// Fails cleanly if any term is a plain quantity (no denominator), if the numeric factor
    /// does not evenly divide both numerator and denominator of every term, or if the unit
    /// does not appear in both top and bottom units of every term with at least the requested
    /// exponent. Preserves signs.
    pub fn cancel(&self, factor: &Amount) -> ArithResult<Self> {
        let (unit, count) = require_positive_single_grain(factor, "Cancelled factor")?;
        let mut terms: BTreeMap<(Unit, Unit, Denominator), SignedCount> = BTreeMap::new();
        for ((bottom_unit, top_unit, den), numerator) in &self.terms {
            let Denominator::Recorded(denominator) = den else {
                return Err(ArithError::new(
                    ArithErrorCategory::InvalidInput,
                    format!(
                        "Cannot cancel ({factor}) in ({self}): plain quantity term has no denominator to cancel from."
                    ),
                ));
            };
            let (num_q, num_r) = numerator.magnitude().div_rem_nonzero(count);
            let (den_q, den_r) = denominator.magnitude().div_rem_nonzero(count);
            if !num_r.is_zero() || !den_r.is_zero() {
                return Err(ArithError::new(
                    ArithErrorCategory::InvalidInput,
                    format!(
                        "Cannot cancel ({factor}) in ({self}): numeric factor {count} does not evenly divide both {numerator} and {denominator}."
                    ),
                ));
            }
            let Some(new_top) = top_unit.strip_factors(unit) else {
                return Err(ArithError::new(
                    ArithErrorCategory::GrainMismatch,
                    format!(
                        "Cannot cancel ({factor}) in ({self}): unit \"{unit}\" must appear in both numerator ({top_unit}) and denominator ({bottom_unit})."
                    ),
                ));
            };
            let Some(new_bottom) = bottom_unit.strip_factors(unit) else {
                return Err(ArithError::new(
                    ArithErrorCategory::GrainMismatch,
                    format!(
                        "Cannot cancel ({factor}) in ({self}): unit \"{unit}\" must appear in both numerator ({top_unit}) and denominator ({bottom_unit})."
                    ),
                ));
            };
            let new_num = SignedCount::from_parts(numerator.is_negative(), num_q);
            let new_den = SignedCount::from_parts(denominator.is_negative(), den_q);
            let key = (new_bottom, new_top, Denominator::Recorded(new_den));
            if let Some(existing) = terms.get_mut(&key) {
                *existing = existing.add(&new_num);
            } else {
                terms.insert(key, new_num);
            }
        }
        Ok(Self { terms })
    }

    /// Explicit, opt-in alignment of matching `(bottom_unit, top_unit)` terms onto their
    /// least common denominator (`combine(1/3 + 2/4)` → `10/12`, `combine(1/2 + 1/4)` →
    /// `3/4`, `combine(11 + 1/5)` → `56/5`).
    ///
    /// Single-term unit groups (including `20/40`, `10px/-5tick`, and untouched `33x`) are
    /// kept completely unchanged—never reducing common numeric factors or cancelling units.
    /// Strictly associative, commutative, and idempotent.
    pub fn combine(&self) -> Self {
        let mut grouped: BTreeMap<(Unit, Unit), Vec<(&Denominator, &SignedCount)>> =
            BTreeMap::new();
        for ((b, t, d), n) in &self.terms {
            grouped
                .entry((b.clone(), t.clone()))
                .or_default()
                .push((d, n));
        }

        let mut out = BTreeMap::new();
        for ((b, t), entries) in grouped {
            if entries.len() == 1 {
                if let Some(&(den, num)) = entries.first() {
                    out.insert((b, t, den.clone()), num.clone());
                }
                continue;
            }
            let all_neg = entries.iter().all(|(d, _)| d.is_negative());
            let mut lcm_mag = Count::one();
            for (d, _) in &entries {
                if let Denominator::Recorded(sc) = d {
                    lcm_mag = Count::lcm(&lcm_mag, sc.magnitude());
                }
            }
            let mut total_num = SignedCount::zero();
            for (d, n) in entries {
                match d {
                    Denominator::Plain => {
                        let scaled = n.mul(&SignedCount::from_count(lcm_mag.clone()));
                        total_num = total_num.add(&scaled);
                    }
                    Denominator::Recorded(sc) => {
                        let mult = lcm_mag.div_rem_nonzero(sc.magnitude()).0;
                        let term = n.mul(&SignedCount::from_count(mult));
                        if all_neg || !sc.is_negative() {
                            total_num = total_num.add(&term);
                        } else {
                            total_num = total_num.add(&term.negate());
                        }
                    }
                }
            }
            let target_den = SignedCount::from_parts(all_neg, lcm_mag);
            out.insert((b, t, Denominator::Recorded(target_den)), total_num);
        }
        Self { terms: out }
    }

    /// Explicit, opt-in combination and full numeric reduction of every recorded term to
    /// lowest terms with a positive denominator (`simplify(1/3 + 2/4)` → `5/6`,
    /// `simplify(20/40)` → `1/2`, `simplify(1/2 - 2/4)` → `0/1`). Never cancels units.
    ///
    /// Returns `(simplified_ratio, common_dropped_factor)`, where `common_dropped_factor` is
    /// the greatest common divisor of the numeric factors divided out across all terms
    /// (plain quantity terms contribute `1`).
    pub fn simplify(&self) -> (Self, Count) {
        let combined = self.combine();
        let mut terms = BTreeMap::new();
        let mut common_factor: Option<Count> = None;
        for ((b, t, den), numerator) in combined.terms {
            match den {
                Denominator::Plain => {
                    terms.insert((b, t, Denominator::Plain), numerator);
                    common_factor = Some(Count::one());
                }
                Denominator::Recorded(denominator) => {
                    let g = Count::gcd(numerator.magnitude(), denominator.magnitude());
                    let (num_mag, den_mag) = if g.is_zero() || g.is_one() {
                        (
                            numerator.magnitude().clone(),
                            denominator.magnitude().clone(),
                        )
                    } else {
                        (
                            numerator.magnitude().div_rem_nonzero(&g).0,
                            denominator.magnitude().div_rem_nonzero(&g).0,
                        )
                    };
                    let result_neg = numerator.is_negative() != denominator.is_negative();
                    terms.insert(
                        (
                            b,
                            t,
                            Denominator::Recorded(SignedCount::from_count(den_mag)),
                        ),
                        SignedCount::from_parts(result_neg, num_mag),
                    );
                    let term_factor = if g.is_zero() { Count::one() } else { g };
                    common_factor = Some(match common_factor {
                        None => term_factor,
                        Some(prev) => Count::gcd(&prev, &term_factor),
                    });
                }
            }
        }
        (Self { terms }, common_factor.unwrap_or_else(Count::one))
    }
}

impl From<SignedCount> for Ratio {
    fn from(n: SignedCount) -> Self {
        let mut terms = BTreeMap::new();
        terms.insert(
            (
                Unit::bare(),
                Unit::bare(),
                Denominator::Recorded(SignedCount::one()),
            ),
            n,
        );
        Self { terms }
    }
}

impl From<i64> for Ratio {
    fn from(n: i64) -> Self {
        Self::from(SignedCount::from(n))
    }
}

impl fmt::Display for Ratio {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (idx, ((bottom, top, den), num)) in self.terms.iter().enumerate() {
            if idx == 0 {
                format_ratio_term(f, top, bottom, den, num)?;
            } else if num.is_negative() && !den.is_negative() {
                write!(f, " - ")?;
                format_ratio_term(f, top, bottom, den, &num.negate())?;
            } else {
                write!(f, " + ")?;
                format_ratio_term(f, top, bottom, den, num)?;
            }
        }
        Ok(())
    }
}

/// Finite bounded repetition: apply `step_fn` to `initial` exactly `times` times.
pub fn repeat<T>(times: &Count, initial: T, mut step_fn: impl FnMut(T) -> T) -> T {
    let mut state = initial;
    let mut remaining = times.clone();
    while remaining.decrement_in_place() {
        state = step_fn(state);
    }
    state
}
