//! Exact positive whole-number exponentiation (`^`, `exp >= 1`) across all Layer 1 types.
//!
//! Keeps repeated squaring and its explicit safety caps ([`MAX_POW_BITS`] and the per-step
//! term-multiplication cap) isolated from the core arithmetic definitions in [`crate::number`],
//! [`crate::quantity`], [`crate::ratio`], and [`crate::extension`].
//!
//! - Rejects `exp == 0` across every type.
//! - Returns `self.clone()` untouched when `exp == 1` (zero-growth identity preserving
//!   stored equality `p^1 == p`).
//! - Enforces [`MAX_POW_BITS`] and [`MAX_RATIO_TERMS`] on every newly computed product
//!   (`exp >= 2`).

use std::collections::BTreeMap;

use crate::error::{ArithError, ArithErrorCategory, ArithResult};
use crate::extension::AlgebraicExt;
use crate::grain::Unit;
use crate::number::{Count, SignedCount};
use crate::quantity::{Amount, Difference};
use crate::ratio::{Denominator, Ratio, MAX_RATIO_TERMS};

/// Maximum bit length allowed for any integer count produced by exponentiation (`^`),
/// preventing runaway allocations (such as `2^1000000000`) while keeping exact results
/// up to ~19,700 decimal digits.
pub const MAX_POW_BITS: usize = 65_536;

/// Maximum pairwise term multiplications allowed in a single exponentiation (`^`) step,
/// preventing quadratic blowup on dense multi-grain sums such as `(1a + 1b + 1c + 1d)^100`.
const MAX_POW_TERM_OPS: usize = 2_000_000;

fn check_pow_term_ops(lhs_terms: usize, rhs_terms: usize) -> ArithResult<()> {
    if lhs_terms.saturating_mul(rhs_terms) > MAX_POW_TERM_OPS {
        return Err(ArithError::new(
            ArithErrorCategory::InvalidInput,
            format!(
                "Exponentiation exceeded the safety limit of {MAX_POW_TERM_OPS} term multiplications in one step."
            ),
        ));
    }
    Ok(())
}

fn pow_zero_error() -> ArithError {
    ArithError::new(
        ArithErrorCategory::InvalidInput,
        "Exponent must be at least 1 (raising to the 0th power is not permitted).",
    )
}

fn pow_bits_error() -> ArithError {
    ArithError::new(
        ArithErrorCategory::InvalidInput,
        format!("Exponentiation exceeded the safety limit of {MAX_POW_BITS} bits per integer."),
    )
}

fn check_pow_initial_bits(max_bits: usize, exp: u32) -> ArithResult<()> {
    if max_bits >= 2 {
        // Any integer with bit length `b >= 2` is at least `2^(b - 1)`, so raising it
        // to `exp` produces at least `(b - 1) * exp + 1` bits (exact for `2^65535` = 65,536).
        let lower_bound = max_bits
            .saturating_sub(1)
            .saturating_mul(usize::try_from(exp).unwrap_or(usize::MAX))
            .saturating_add(1);
        if lower_bound > MAX_POW_BITS {
            return Err(pow_bits_error());
        }
    }
    Ok(())
}

/// Shared exact positive whole-number exponentiation (`exp >= 1`) by repeated squaring.
///
/// - Rejects `exp == 0`.
/// - Returns `initial.clone()` untouched when `exp == 1` (preserving stored equality `p^1 == p`).
/// - Enforces `max_bits(out) <= MAX_POW_BITS` on every newly computed product after accumulation
///   and reduction, with an early pre-multiply guard to stop certain runaway allocations before
///   they happen.
fn pow_by_squaring<T: Clone>(
    initial: &T,
    exp: u32,
    strict_pre_lower_bound: bool,
    extra_law_bits: usize,
    max_bits: impl Fn(&T) -> usize,
    mut mul: impl FnMut(&T, &T) -> ArithResult<T>,
) -> ArithResult<T> {
    if exp == 0 {
        return Err(pow_zero_error());
    }
    if exp == 1 {
        return Ok(initial.clone());
    }
    let work_cap = MAX_POW_BITS.saturating_mul(2);
    let check_pre = |a: &T, b: &T| -> ArithResult<()> {
        let ab = max_bits(a);
        let bb = max_bits(b);
        if strict_pre_lower_bound && ab >= 2 && bb >= 2 {
            // For non-negative terms (no cancellation), a product of `ab`-bit and `bb`-bit
            // integers has at least `ab + bb - 1` bits.
            if ab.saturating_add(bb).saturating_sub(1) > MAX_POW_BITS {
                return Err(pow_bits_error());
            }
        }
        if ab.saturating_add(bb).saturating_add(extra_law_bits) > work_cap {
            return Err(pow_bits_error());
        }
        Ok(())
    };
    let check_post = |val: &T| -> ArithResult<()> {
        if max_bits(val) > MAX_POW_BITS {
            return Err(pow_bits_error());
        }
        Ok(())
    };

    let mut base = initial.clone();
    let mut acc: Option<T> = None;
    let mut e = exp;
    while e > 0 {
        if e & 1 == 1 {
            acc = Some(match acc {
                None => base.clone(),
                Some(prev) => {
                    check_pre(&prev, &base)?;
                    let prod = mul(&prev, &base)?;
                    check_post(&prod)?;
                    prod
                }
            });
        }
        e = e.wrapping_shr(1);
        if e > 0 {
            check_pre(&base, &base)?;
            let sq = mul(&base, &base)?;
            check_post(&sq)?;
            base = sq;
        }
    }
    Ok(acc.unwrap_or_else(|| initial.clone()))
}

/// Compute `base^exp` (`exp >= 1`) bounded by [`MAX_POW_BITS`], used by unit conversion
/// in [`crate::grain::GrainTable::resolve_unit`].
pub(crate) fn pow_count_bounded(base: &Count, exp: u32) -> ArithResult<Count> {
    if exp == 0 {
        return Err(pow_zero_error());
    }
    if base.is_one() {
        return Ok(Count::one());
    }
    if exp > 1 {
        check_pow_initial_bits(base.bit_len(), exp)?;
    }
    pow_by_squaring(base, exp, true, 0, Count::bit_len, |a, b| Ok(a.mul(b)))
}

/// Multiply two [`Count`] scale factors while enforcing [`MAX_POW_BITS`] before and after
/// the product (preventing combined factor blowups such as `1mm^3600·cm^2700`).
pub(crate) fn mul_count_bounded(lhs: &Count, rhs: &Count) -> ArithResult<Count> {
    let ab = lhs.bit_len();
    let bb = rhs.bit_len();
    if ab >= 2 && bb >= 2 && ab.saturating_add(bb).saturating_sub(1) > MAX_POW_BITS {
        return Err(pow_bits_error());
    }
    let prod = lhs.mul(rhs);
    if prod.bit_len() > MAX_POW_BITS {
        return Err(pow_bits_error());
    }
    Ok(prod)
}

fn amount_pair_bounded(lhs: &Amount, rhs: &Amount) -> ArithResult<Amount> {
    check_pow_term_ops(lhs.terms().len(), rhs.terms().len())?;
    let mut terms: BTreeMap<Unit, Count> = BTreeMap::new();
    for (u1, c1) in lhs.terms() {
        for (u2, c2) in rhs.terms() {
            let unit = u1.pair(u2)?;
            let prod = c1.mul(c2);
            if let Some(existing) = terms.get_mut(&unit) {
                *existing = existing.add(&prod);
            } else {
                if terms.len() >= MAX_RATIO_TERMS {
                    return Err(ArithError::new(
                        ArithErrorCategory::InvalidInput,
                        format!(
                            "Exponentiation exceeded the limit of {MAX_RATIO_TERMS} distinct terms."
                        ),
                    ));
                }
                terms.insert(unit, prod);
            }
        }
    }
    if terms.is_empty() {
        Ok(Amount::zero())
    } else {
        Ok(Amount::from_terms(terms))
    }
}

fn amount_max_bits(amount: &Amount) -> usize {
    amount
        .terms()
        .values()
        .map(Count::bit_len)
        .max()
        .unwrap_or(0)
}

impl Amount {
    /// Exact positive whole-number exponentiation (`self^exp`, `exp >= 1`) by repeated squaring.
    ///
    /// Preserves all grains and recorded zeros (`p^1 == p`, `p^2 == p * p`).
    /// Rejects `exp == 0` and enforces bit-length and term-count safety limits.
    pub fn pow(&self, exp: u32) -> ArithResult<Self> {
        if exp > 1 {
            check_pow_initial_bits(amount_max_bits(self), exp)?;
        }
        pow_by_squaring(self, exp, true, 0, amount_max_bits, amount_pair_bounded)
    }
}

fn difference_pair_bounded(lhs: &Difference, rhs: &Difference) -> ArithResult<Difference> {
    check_pow_term_ops(lhs.terms().len(), rhs.terms().len())?;
    let mut terms: BTreeMap<Unit, SignedCount> = BTreeMap::new();
    for (u1, c1) in lhs.terms() {
        for (u2, c2) in rhs.terms() {
            let unit = u1.pair(u2)?;
            let prod = c1.mul(c2);
            if let Some(existing) = terms.get_mut(&unit) {
                *existing = existing.add(&prod);
            } else {
                if terms.len() >= MAX_RATIO_TERMS {
                    return Err(ArithError::new(
                        ArithErrorCategory::InvalidInput,
                        format!(
                            "Exponentiation exceeded the limit of {MAX_RATIO_TERMS} distinct terms."
                        ),
                    ));
                }
                terms.insert(unit, prod);
            }
        }
    }
    if terms.is_empty() {
        Ok(Difference::zero())
    } else {
        Ok(Difference::from_terms(terms))
    }
}

fn difference_max_bits(diff: &Difference) -> usize {
    diff.terms()
        .values()
        .map(SignedCount::bit_len)
        .max()
        .unwrap_or(0)
}

impl Difference {
    /// Exact positive whole-number exponentiation (`self^exp`, `exp >= 1`) by repeated squaring.
    ///
    /// Preserves signs, grains, and recorded zeros (`(-2)^2 == +4`, `(-2)^3 == -8`, `d^1 == d`).
    /// Rejects `exp == 0` and enforces bit-length and term-count safety limits.
    pub fn pow(&self, exp: u32) -> ArithResult<Self> {
        if exp > 1 {
            if let Some((_, c)) = self.single_term() {
                check_pow_initial_bits(c.bit_len(), exp)?;
            }
        }
        pow_by_squaring(
            self,
            exp,
            false,
            0,
            difference_max_bits,
            difference_pair_bounded,
        )
    }
}

fn ratio_max_bits(ratio: &Ratio) -> usize {
    ratio
        .terms()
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

impl Ratio {
    /// Exact positive whole-number exponentiation (`self^exp`, `exp >= 1`) by repeated squaring.
    ///
    /// Never introduces synthetic `/1` denominators (`p^1 == p`, `p^2 == p * p`, `p^5 == p^2 * p^3`
    /// under stored `==`), rejects `exp == 0`, and enforces both `MAX_RATIO_TERMS` and `MAX_POW_BITS`.
    pub fn pow(&self, exp: u32) -> ArithResult<Self> {
        if exp > 1 {
            if let Some((_, _, den, num)) = self.single_term() {
                let d_bits = match den {
                    Denominator::Plain => 0,
                    Denominator::Recorded(d) => d.bit_len(),
                };
                check_pow_initial_bits(num.bit_len().max(d_bits), exp)?;
            }
        }
        pow_by_squaring(self, exp, false, 0, ratio_max_bits, |a, b| {
            check_pow_term_ops(a.terms().len(), b.terms().len())?;
            a.mul(b)
        })
    }
}

fn ext_max_bits(ext: &AlgebraicExt) -> usize {
    ratio_max_bits(ext.base()).max(ratio_max_bits(ext.coeff()))
}

impl AlgebraicExt {
    /// Exact positive whole-number exponentiation (`self^exp`, `exp >= 1`) by repeated squaring.
    ///
    /// Rejects `exp == 0` and enforces `MAX_POW_BITS`.
    pub fn pow(&self, exp: u32) -> ArithResult<Self> {
        if exp == 0 {
            return Err(pow_zero_error());
        }
        if exp == 1 {
            return Ok(self.clone());
        }
        if self.base().is_zero() && self.square_law().is_zero() {
            return self.lift_ratio(Ratio::new(0i64, 1i64)?);
        }
        let extra_law_bits = if self.square_law().is_zero() {
            0
        } else {
            ratio_max_bits(self.square_law())
        };
        pow_by_squaring(self, exp, false, extra_law_bits, ext_max_bits, Self::mul)
    }
}
