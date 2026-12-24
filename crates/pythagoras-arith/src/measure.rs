//! Exact measurement (Euclidean division), unreduced ratios, and bounded repetition.
//!
//! - [`measure`] divides any single-grain [`Amount`] or [`Difference`] by a positive
//!   same-grain step, returning exact whole steps and non-negative leftover.
//! - [`Ratio`] is an exact **unreduced** pair `A / B` (`B != 0`) with top and bottom
//!   [`Unit`]s (`20/40`, `47/10 px/tick`). Common numeric factors are never silently
//!   divided out; [`Ratio::simplify`] is strictly opt-in.
//! - [`repeat`] runs any finite step function a declared [`Count`] of times.

use core::cmp::Ordering;
use core::fmt;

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
    if total.is_zero() {
        return Ok(Measurement {
            steps: SignedCount::zero(),
            step_unit: step.clone(),
            remainder: Amount::zero(),
        });
    }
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

/// An exact, **unreduced** ratio `numerator / denominator` (`denominator != 0`)
/// carrying numerator and denominator [`Unit`]s (for example `20/40`, `47/10 px/tick`,
/// `10/-5 px/tick`).
///
/// Neither numeric factors nor denominator signs are silently altered (`20/40 != 1/2`,
/// `10/-5 != -10/5` structurally). Use [`Ratio::same_proportion`] or
/// [`Ratio::compare_proportion`] to compare proportions, and [`Ratio::simplify`]
/// explicitly when you choose to reduce factors and normalize the sign.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Ratio {
    numerator: SignedCount,
    denominator: SignedCount,
    top_unit: Unit,
    bottom_unit: Unit,
}

impl Ratio {
    /// Construct an unreduced dimensionless ratio `numerator / denominator` (`denominator != 0`).
    pub fn new(
        numerator: impl Into<SignedCount>,
        denominator: impl Into<SignedCount>,
    ) -> ArithResult<Self> {
        Self::rate(numerator, denominator, Unit::bare(), Unit::bare())
    }

    /// Construct an unreduced ratio `numerator / denominator` (`denominator != 0`) with
    /// `top_unit / bottom_unit`. Matching unit factors cancel (`mm / mm` becomes dimensionless),
    /// while numeric factors and signs stay strictly unreduced.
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
        let (top_unit, bottom_unit) = top_unit.cancel_with(&bottom_unit);
        Ok(Self {
            numerator,
            denominator,
            top_unit,
            bottom_unit,
        })
    }

    /// Construct an unreduced ratio between two non-zero single-grain quantities
    /// (each may be an [`Amount`] or [`Difference`], preserving both signs).
    ///
    /// For zero numerators, use [`Ratio::new`] or [`Ratio::rate`] so the intended unit is explicit.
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
        if numerator.is_zero() {
            return Err(ArithError::new(
                ArithErrorCategory::InvalidInput,
                format!(
                    "Cannot form Ratio::between with zero numerator over ({denominator}) because zero has no grain. Use Ratio::new(0, {den_count}) or Ratio::rate(0, {den_count}, top_unit, bottom_unit)."
                ),
            ));
        }
        let Some((num_unit, num_count)) = numerator.single_term() else {
            return Err(ArithError::new(
                ArithErrorCategory::InvalidInput,
                format!("Ratio numerator ({numerator}) must be a single-grain quantity."),
            ));
        };
        Self::rate(
            num_count.clone(),
            den_count.clone(),
            num_unit.clone(),
            den_unit.clone(),
        )
    }

    /// Exact numerator (`A` in `A/B`).
    pub fn numerator(&self) -> &SignedCount {
        &self.numerator
    }

    /// Exact non-zero denominator (`B` in `A/B`, preserving sign).
    pub fn denominator(&self) -> &SignedCount {
        &self.denominator
    }

    /// Numerator unit (`px` in `px/tick`).
    pub fn top_unit(&self) -> &Unit {
        &self.top_unit
    }

    /// Denominator unit (`tick` in `px/tick`).
    pub fn bottom_unit(&self) -> &Unit {
        &self.bottom_unit
    }

    /// Returns `true` if the numerator is zero.
    pub fn is_zero(&self) -> bool {
        self.numerator.is_zero()
    }

    /// Overall sign direction of this ratio (`Down`, `Same`, or `Up`).
    pub fn direction(&self) -> Direction {
        if self.numerator.is_zero() {
            Direction::Same
        } else if self.numerator.is_negative() == self.denominator.is_negative() {
            Direction::Up
        } else {
            Direction::Down
        }
    }

    fn require_same_units(&self, other: &Self, verb: &str) -> ArithResult<()> {
        if self.top_unit != other.top_unit || self.bottom_unit != other.bottom_unit {
            return Err(ArithError::new(
                ArithErrorCategory::GrainMismatch,
                format!(
                    "Cannot {verb} ratios with different units: \"{}\" and \"{}\".",
                    self.format_units(),
                    other.format_units(),
                ),
            ));
        }
        Ok(())
    }

    /// Check whether `self` and `other` represent the exact same proportion
    /// (`A * D == C * B`), without discarding resolution or signs from either ratio.
    pub fn same_proportion(&self, other: &Self) -> ArithResult<bool> {
        Ok(self.compare_proportion(other)? == Direction::Same)
    }

    /// Compare two ratios with matching units via `A * D` vs `C * B`
    /// (accounting for sign when one denominator is negative).
    pub fn compare_proportion(&self, other: &Self) -> ArithResult<Direction> {
        self.require_same_units(other, "compare")?;
        let lhs = self.numerator.mul(&other.denominator);
        let rhs = other.numerator.mul(&self.denominator);
        let ord = if self.denominator.is_negative() != other.denominator.is_negative() {
            rhs.cmp(&lhs)
        } else {
            lhs.cmp(&rhs)
        };
        Ok(match ord {
            Ordering::Less => Direction::Down,
            Ordering::Equal => Direction::Same,
            Ordering::Greater => Direction::Up,
        })
    }

    /// Negate this ratio (`-A/B`, keeping denominator and units).
    pub fn negate(&self) -> Self {
        Self {
            numerator: self.numerator.negate(),
            denominator: self.denominator.clone(),
            top_unit: self.top_unit.clone(),
            bottom_unit: self.bottom_unit.clone(),
        }
    }

    /// Exact addition of two ratios with matching units (never auto-reduces).
    pub fn add(&self, other: &Self) -> ArithResult<Self> {
        self.require_same_units(other, "add")?;
        if self.denominator == other.denominator {
            return Self::rate(
                self.numerator.add(&other.numerator),
                self.denominator.clone(),
                self.top_unit.clone(),
                self.bottom_unit.clone(),
            );
        }
        let left = self.numerator.mul(&other.denominator);
        let right = other.numerator.mul(&self.denominator);
        let den = self.denominator.mul(&other.denominator);
        Self::rate(
            left.add(&right),
            den,
            self.top_unit.clone(),
            self.bottom_unit.clone(),
        )
    }

    /// Exact subtraction `self - other` of two ratios with matching units (never auto-reduces).
    pub fn sub(&self, other: &Self) -> ArithResult<Self> {
        self.add(&other.negate())
    }

    /// Exact multiplication `(a * c) / (b * d)` combining units (never auto-reduces).
    pub fn mul(&self, other: &Self) -> ArithResult<Self> {
        let top = self.top_unit.pair(&other.top_unit)?;
        let bottom = self.bottom_unit.pair(&other.bottom_unit)?;
        Self::rate(
            self.numerator.mul(&other.numerator),
            self.denominator.mul(&other.denominator),
            top,
            bottom,
        )
    }

    /// Exact division `(a * d) / (b * c)` dividing units (never auto-reduces or shifts signs).
    pub fn divide(&self, other: &Self) -> ArithResult<Self> {
        if other.is_zero() {
            return Err(ArithError::new(
                ArithErrorCategory::DivisionByZero,
                format!("Cannot divide ratio ({self}) by zero ratio ({other})."),
            ));
        }
        let num = self.numerator.mul(&other.denominator);
        let den = self.denominator.mul(&other.numerator);
        let top = self.top_unit.pair(&other.bottom_unit)?;
        let bottom = self.bottom_unit.pair(&other.top_unit)?;
        Self::rate(num, den, top, bottom)
    }

    /// Explicit, opt-in simplification to lowest terms with a positive denominator,
    /// returning `(simplified_ratio, dropped_scale_factor)`.
    pub fn simplify(&self) -> (Self, Count) {
        let g = Count::gcd(self.numerator.magnitude(), self.denominator.magnitude());
        let (num_mag, den_mag) = if g.is_zero() || g.is_one() {
            (
                self.numerator.magnitude().clone(),
                self.denominator.magnitude().clone(),
            )
        } else {
            (
                self.numerator.magnitude().div_rem_nonzero(&g).0,
                self.denominator.magnitude().div_rem_nonzero(&g).0,
            )
        };
        let result_neg = self.numerator.is_negative() != self.denominator.is_negative();
        let reduced = Self {
            numerator: SignedCount::from_parts(result_neg, num_mag),
            denominator: SignedCount::from_count(den_mag),
            top_unit: self.top_unit.clone(),
            bottom_unit: self.bottom_unit.clone(),
        };
        let factor = if g.is_zero() { Count::one() } else { g };
        (reduced, factor)
    }

    fn format_units(&self) -> String {
        if self.bottom_unit.is_bare() {
            self.top_unit.to_string()
        } else if self.bottom_unit.factors().len() == 1 {
            format!("{}/{}", self.top_unit, self.bottom_unit)
        } else {
            format!("{}/({})", self.top_unit, self.bottom_unit)
        }
    }
}

impl fmt::Display for Ratio {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.denominator == SignedCount::one() {
            write!(f, "{}", self.numerator)?;
            if !self.top_unit.is_bare() && self.bottom_unit.is_bare() {
                write!(f, "{}", self.top_unit)?;
            } else if !self.top_unit.is_bare() || !self.bottom_unit.is_bare() {
                write!(f, " {}", self.format_units())?;
            }
        } else {
            write!(f, "{}/{}", self.numerator, self.denominator)?;
            if !self.top_unit.is_bare() || !self.bottom_unit.is_bare() {
                write!(f, " {}", self.format_units())?;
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
