//! Exact measurement via Euclidean division ([`measure`], [`Measurement`]).
//!
//! Divides any single-grain [`Amount`] or [`Difference`] by a positive same-grain step,
//! returning exact whole steps and non-negative leftover.

use core::fmt;

use crate::error::{ArithError, ArithErrorCategory, ArithResult};
use crate::number::SignedCount;
use crate::quantity::{require_positive_single_grain, Amount, Difference};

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
