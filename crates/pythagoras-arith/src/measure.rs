//! Exact measurement (Euclidean division), unreduced ratios, and bounded repetition.
//!
//! - [`measure_amount`] and [`measure_difference`] divide a single-grain total by a
//!   positive same-grain step, returning exact whole steps and a non-negative leftover
//!   (`total = steps * step + remainder`, `0 <= remainder < step`).
//! - [`Ratio`] is an exact **unreduced** pair `numerator / denominator` (`denominator > 0`)
//!   with an optional [`RateUnit`] (such as `20/40` or `47/10 px/tick`). Common factors
//!   are never silently discarded, preserving resolution; [`Ratio::same_proportion`]
//!   compares proportions cleanly, and [`Ratio::simplify`] is strictly opt-in.
//! - [`repeat`] executes any finite step function a declared [`Count`] of times.

use core::cmp::Ordering;
use core::fmt;

use crate::error::{ArithError, ArithErrorCategory, ArithResult};
use crate::grain::{RateUnit, Unit};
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
    /// Whole number of `step_unit` copies fitting underneath the measured total
    /// (negative for negative totals, e.g. `-5` when measuring `-47 mm` by `10 mm`).
    pub fn steps(&self) -> &SignedCount {
        &self.steps
    }

    /// The positive measuring step that was used (for example `10 mm`).
    pub fn step_unit(&self) -> &Amount {
        &self.step_unit
    }

    /// Exact non-negative leftover (`0 <= remainder < step_unit`, same grain).
    pub fn remainder(&self) -> &Amount {
        &self.remainder
    }

    /// Reconstruct `steps * step_unit + remainder` as an exact [`Difference`],
    /// matching the original measured total identically.
    pub fn reconstruct(&self) -> Difference {
        let stepped = Difference::from_amount(&self.step_unit).scale(&self.steps);
        stepped.add(&Difference::from_amount(&self.remainder))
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

fn extract_positive_step(step: &Amount) -> ArithResult<(&Unit, &Count)> {
    if step.is_zero() {
        return Err(ArithError::new(
            ArithErrorCategory::DivisionByZero,
            "Cannot measure by a zero step.",
        ));
    }
    step.single_term().ok_or_else(|| {
        ArithError::new(
            ArithErrorCategory::NotSingleGrain,
            format!("Measuring step ({step}) must be a single-grain amount."),
        )
    })
}

/// Measure a single-grain [`Amount`] by a positive same-grain `step`.
///
/// Example: `measure_amount(47 mm, 10 mm)` returns `4` steps with `7 mm` leftover.
pub fn measure_amount(total: &Amount, step: &Amount) -> ArithResult<Measurement> {
    measure_difference(&Difference::from_amount(total), step)
}

/// Measure a single-grain [`Difference`] (positive, zero, or negative) by a positive
/// same-grain `step` using Euclidean division.
///
/// Example: `measure_difference(-47 mm, 10 mm)` returns `-5` steps with `3 mm` leftover.
pub fn measure_difference(total: &Difference, step: &Amount) -> ArithResult<Measurement> {
    let (step_unit, step_count) = extract_positive_step(step)?;
    if total.is_zero() {
        return Ok(Measurement {
            steps: SignedCount::zero(),
            step_unit: step.clone(),
            remainder: Amount::zero(),
        });
    }
    let Some((total_unit, total_count)) = total.single_term() else {
        return Err(ArithError::new(
            ArithErrorCategory::NotSingleGrain,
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

/// An exact, **unreduced** ratio `numerator / denominator` (`denominator > 0`)
/// carrying a [`RateUnit`] (such as `20/40`, `47/10`, or `47/10 px/tick`).
///
/// Common factors are **never** silently divided out, so higher-resolution ratios
/// keep their exact scale (`20/40 != 1/2` structurally). Use [`Ratio::same_proportion`]
/// or [`Ratio::compare_proportion`] to compare proportional values, and call
/// [`Ratio::simplify`] explicitly only when you choose to discard a shared scale factor.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Ratio {
    numerator: SignedCount,
    denominator: Count,
    unit: RateUnit,
}

impl Ratio {
    /// Construct an unreduced dimensionless ratio `numerator / denominator`.
    /// Rejects `denominator == 0`.
    pub fn new(
        numerator: impl Into<SignedCount>,
        denominator: impl Into<Count>,
    ) -> ArithResult<Self> {
        Self::with_unit(numerator, denominator, RateUnit::bare())
    }

    /// Construct an unreduced ratio `numerator / denominator` carrying an explicit [`RateUnit`].
    /// Rejects `denominator == 0`.
    pub fn with_unit(
        numerator: impl Into<SignedCount>,
        denominator: impl Into<Count>,
        unit: RateUnit,
    ) -> ArithResult<Self> {
        let numerator = numerator.into();
        let denominator = denominator.into();
        if denominator.is_zero() {
            return Err(ArithError::new(
                ArithErrorCategory::DivisionByZero,
                format!("Ratio denominator cannot be zero ({numerator}/0)."),
            ));
        }
        Ok(Self { numerator, denominator, unit })
    }

    /// Construct an unreduced ratio from a single-grain numerator [`Amount`] and
    /// positive single-grain denominator [`Amount`].
    ///
    /// Examples:
    /// - `47 mm` over `10 mm` → `47/10` (dimensionless)
    /// - `20 mm` over `40 mm` → `20/40` (unreduced, preserving resolution)
    /// - `47 px` over `10 tick` → `47/10 px/tick`
    pub fn from_amounts(numerator: &Amount, denominator: &Amount) -> ArithResult<Self> {
        Self::from_difference_and_amount(&Difference::from_amount(numerator), denominator)
    }

    /// Construct an unreduced ratio from a single-grain (or zero) [`Difference`]
    /// and a positive single-grain [`Amount`].
    pub fn from_difference_and_amount(
        numerator: &Difference,
        denominator: &Amount,
    ) -> ArithResult<Self> {
        let (den_unit, den_count) = extract_positive_step(denominator)?;
        let (num_unit, num_count) = if numerator.is_zero() {
            if !den_unit.is_bare() {
                return Err(ArithError::new(
                    ArithErrorCategory::GrainMismatch,
                    format!(
                        "Cannot determine the rate unit of (0) divided by ({denominator}) because zero has no grain. Use Ratio::with_unit(0, {den_count}, ...) to state the exact unit."
                    ),
                ));
            }
            (Unit::bare(), SignedCount::zero())
        } else if let Some((u, c)) = numerator.single_term() {
            (u.clone(), c.clone())
        } else {
            return Err(ArithError::new(
                ArithErrorCategory::NotSingleGrain,
                format!("Ratio numerator ({numerator}) must be a single-grain quantity."),
            ));
        };
        let unit = num_unit.to_rate_unit()?.div(&den_unit.to_rate_unit()?)?;
        Self::with_unit(num_count, den_count.clone(), unit)
    }

    /// Exact numerator (`A` in `A/B`).
    pub fn numerator(&self) -> &SignedCount {
        &self.numerator
    }

    /// Exact positive denominator (`B` in `A/B`, always `>= 1`).
    pub fn denominator(&self) -> &Count {
        &self.denominator
    }

    /// The rate unit of this ratio (`1`, `px/tick`, `m/s^2`, ...).
    pub fn unit(&self) -> &RateUnit {
        &self.unit
    }

    /// Returns `true` if the numerator is zero.
    pub fn is_zero(&self) -> bool {
        self.numerator.is_zero()
    }

    /// Sign direction of this ratio (`Down`, `Same`, or `Up`).
    pub fn direction(&self) -> Direction {
        if self.numerator.is_positive() {
            Direction::Up
        } else if self.numerator.is_negative() {
            Direction::Down
        } else {
            Direction::Same
        }
    }

    /// Check whether `self` and `other` represent the exact same proportion
    /// (`self.numerator * other.denominator == other.numerator * self.denominator`),
    /// requiring matching rate units. Does not discard resolution from either ratio.
    pub fn same_proportion(&self, other: &Self) -> ArithResult<bool> {
        Ok(self.compare_proportion(other)? == Direction::Same)
    }

    /// Compare two ratios of the same rate unit by checking `self.numerator * other.denominator`
    /// against `other.numerator * self.denominator`:
    /// - `Direction::Up` if `self > other`
    /// - `Direction::Same` if `self` and `other` have the same proportion
    /// - `Direction::Down` if `self < other`
    pub fn compare_proportion(&self, other: &Self) -> ArithResult<Direction> {
        if self.unit != other.unit {
            return Err(ArithError::new(
                ArithErrorCategory::GrainMismatch,
                format!(
                    "Cannot compare ratios with different units: \"{}\" and \"{}\".",
                    self.unit, other.unit
                ),
            ));
        }
        let lhs = self.numerator.mul(&SignedCount::from_count(other.denominator.clone()));
        let rhs = other.numerator.mul(&SignedCount::from_count(self.denominator.clone()));
        Ok(match lhs.cmp(&rhs) {
            Ordering::Less => Direction::Down,
            Ordering::Equal => Direction::Same,
            Ordering::Greater => Direction::Up,
        })
    }

    /// Negate this ratio (`-A/B`, keeping the exact denominator and unit).
    pub fn negate(&self) -> Self {
        Self {
            numerator: self.numerator.negate(),
            denominator: self.denominator.clone(),
            unit: self.unit.clone(),
        }
    }

    /// Exact addition of two ratios with matching units (never auto-reduces).
    ///
    /// When denominators already match (`1/10 + 2/10`), keeps that shared denominator (`3/10`);
    /// otherwise uses the direct cross-product `(a*d + c*b) / (b*d)`.
    pub fn add(&self, other: &Self) -> ArithResult<Self> {
        if self.unit != other.unit {
            return Err(ArithError::new(
                ArithErrorCategory::GrainMismatch,
                format!(
                    "Cannot add ratios with different units: \"{}\" and \"{}\".",
                    self.unit, other.unit
                ),
            ));
        }
        if self.denominator == other.denominator {
            return Self::with_unit(
                self.numerator.add(&other.numerator),
                self.denominator.clone(),
                self.unit.clone(),
            );
        }
        let left = self.numerator.mul(&SignedCount::from_count(other.denominator.clone()));
        let right = other.numerator.mul(&SignedCount::from_count(self.denominator.clone()));
        let den = self.denominator.mul(&other.denominator);
        Self::with_unit(left.add(&right), den, self.unit.clone())
    }

    /// Exact subtraction `self - other` of two ratios with matching units (never auto-reduces).
    pub fn sub(&self, other: &Self) -> ArithResult<Self> {
        self.add(&other.negate())
    }

    /// Exact multiplication `(a * c) / (b * d)` combining rate units (never auto-reduces).
    pub fn mul(&self, other: &Self) -> ArithResult<Self> {
        let num = self.numerator.mul(&other.numerator);
        let den = self.denominator.mul(&other.denominator);
        let unit = self.unit.mul(&other.unit)?;
        Self::with_unit(num, den, unit)
    }

    /// Exact division `(a * d) / (b * c)` dividing rate units (never auto-reduces).
    /// Rejects division by a zero ratio.
    pub fn divide(&self, other: &Self) -> ArithResult<Self> {
        if other.is_zero() {
            return Err(ArithError::new(
                ArithErrorCategory::DivisionByZero,
                format!("Cannot divide ratio ({self}) by zero ratio ({other})."),
            ));
        }
        let raw_num = self.numerator.mul(&SignedCount::from_count(other.denominator.clone()));
        let num = if other.numerator.is_negative() { raw_num.negate() } else { raw_num };
        let den = self.denominator.mul(other.numerator.magnitude());
        let unit = self.unit.div(&other.unit)?;
        Self::with_unit(num, den, unit)
    }

    /// Explicit, opt-in simplification to lowest terms by dividing numerator and
    /// denominator by their greatest common divisor.
    ///
    /// Returns `(simplified_ratio, dropped_scale_factor)` so any discarded scale
    /// factor is reported openly.
    pub fn simplify(&self) -> (Self, Count) {
        let g = Count::gcd(self.numerator.magnitude(), &self.denominator);
        if g.is_zero() || g.is_one() {
            return (self.clone(), Count::one());
        }
        let num_mag = self
            .numerator
            .magnitude()
            .div_rem(&g)
            .map_or_else(|_| self.numerator.abs(), |(q, _)| q);
        let den = self
            .denominator
            .div_rem(&g)
            .map_or_else(|_| self.denominator.clone(), |(q, _)| q);
        let reduced = Self {
            numerator: SignedCount::from_parts(self.numerator.is_negative(), num_mag),
            denominator: den,
            unit: self.unit.clone(),
        };
        (reduced, g)
    }
}

impl fmt::Display for Ratio {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.denominator.is_one() {
            if self.unit.is_bare() {
                write!(f, "{}", self.numerator)
            } else {
                write!(f, "{} {}", self.numerator, self.unit)
            }
        } else if self.unit.is_bare() {
            write!(f, "{}/{}", self.numerator, self.denominator)
        } else {
            write!(f, "{}/{} {}", self.numerator, self.denominator, self.unit)
        }
    }
}

/// Finite bounded repetition: apply `step_fn` to `initial` exactly `times` times.
///
/// Guaranteed to terminate whenever `step_fn` terminates.
pub fn repeat<T>(times: &Count, initial: T, mut step_fn: impl FnMut(T) -> T) -> T {
    let mut state = initial;
    let mut remaining = times.clone();
    let one = Count::one();
    while let Some(next) = remaining.checked_sub(&one) {
        state = step_fn(state);
        remaining = next;
    }
    state
}
