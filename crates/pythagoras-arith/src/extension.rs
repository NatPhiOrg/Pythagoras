//! Exact finite 2D algebraic extensions (`a + b*t` obeying `t^2 = k`).
//!
//! Isomorphic to the 2×2 rational operator matrix `[[a, k*b], [b, a]]`:
//! - `k = -1` → 90° discrete quarter-turn (exact complex arithmetic)
//! - `k = 0`  → 1-step tangent / shear operator (exact formal derivatives)
//! - `k = 2`  → scaling-swap operator (`t^2 = 2`, Pell lattice `a^2 - 2*b^2`)
//!
//! Unlike physical measurement [`Ratio`]s (which preserve unreduced denominators),
//! algebraic extension components live in the dimensionless rational ring
//! `Q[t] / (t^2 - k)` and are canonically reduced to lowest terms on every
//! operation so repeated multiplication never explodes denominators and
//! structural `==` matches exact mathematical equality.

use core::fmt;

use crate::error::{ArithError, ArithErrorCategory, ArithResult};
use crate::grain::validate_grain_name;
use crate::measure::Ratio;
use crate::number::SignedCount;

/// An exact algebraic extension element `base + coeff * symbol` obeying
/// `symbol^2 = square_law`, with canonically reduced dimensionless [`Ratio`] components.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AlgebraicExt {
    symbol: String,
    square_law: SignedCount,
    base: Ratio,
    coeff: Ratio,
}

impl AlgebraicExt {
    /// Construct `base + coeff * symbol` obeying `symbol^2 = square_law`.
    ///
    /// Both `base` and `coeff` must be dimensionless ratios (physical measurement
    /// grains stay strictly separate from algebraic extension symbols). Both
    /// components are reduced to canonical lowest terms with positive denominators.
    pub fn new(
        symbol: impl Into<String>,
        square_law: impl Into<SignedCount>,
        base: Ratio,
        coeff: Ratio,
    ) -> ArithResult<Self> {
        let symbol = symbol.into();
        validate_grain_name(&symbol)?;
        if !base.is_bare_single() || !coeff.is_bare_single() {
            return Err(ArithError::new(
                ArithErrorCategory::InvalidInput,
                format!(
                    "Algebraic extension \"{symbol}\" requires dimensionless numeric components, not grained quantities."
                ),
            ));
        }
        Ok(Self {
            symbol,
            square_law: square_law.into(),
            base: base.simplify().0,
            coeff: coeff.simplify().0,
        })
    }

    fn with_components(&self, base: Ratio, coeff: Ratio) -> Self {
        Self {
            symbol: self.symbol.clone(),
            square_law: self.square_law.clone(),
            base: base.simplify().0,
            coeff: coeff.simplify().0,
        }
    }

    /// The generator element `0 + 1 * symbol` obeying `symbol^2 = square_law`.
    pub fn generator(
        symbol: impl Into<String>,
        square_law: impl Into<SignedCount>,
    ) -> ArithResult<Self> {
        Self::new(
            symbol,
            square_law,
            Ratio::new(0i64, 1i64)?,
            Ratio::new(1i64, 1i64)?,
        )
    }

    /// Lift a dimensionless [`Ratio`] into `value + 0 * symbol` matching `self`'s extension law.
    pub fn lift_ratio(&self, value: Ratio) -> ArithResult<Self> {
        Self::new(
            self.symbol.clone(),
            self.square_law.clone(),
            value,
            Ratio::new(0i64, 1i64)?,
        )
    }

    /// The declared symbol name (for example `"i"`, `"dx"`, `"t"`).
    pub fn symbol(&self) -> &str {
        &self.symbol
    }

    /// The integer `k` in `symbol^2 = k`.
    pub fn square_law(&self) -> &SignedCount {
        &self.square_law
    }

    /// The canonically reduced base component `a` in `a + b*t`.
    pub fn base(&self) -> &Ratio {
        &self.base
    }

    /// The canonically reduced extension component `b` in `a + b*t`.
    pub fn coeff(&self) -> &Ratio {
        &self.coeff
    }

    fn require_compatible(&self, other: &Self, verb: &str) -> ArithResult<()> {
        if self.symbol != other.symbol || self.square_law != other.square_law {
            return Err(ArithError::new(
                ArithErrorCategory::GrainMismatch,
                format!(
                    "Cannot {verb} values from different algebraic extensions: \"{}^2 = {}\" and \"{}^2 = {}\".",
                    self.symbol, self.square_law, other.symbol, other.square_law,
                ),
            ));
        }
        Ok(())
    }

    /// Exact negation `-(a + b*t) = (-a) + (-b)*t`.
    pub fn negate(&self) -> Self {
        self.with_components(self.base.negate(), self.coeff.negate())
    }

    /// Exact addition `(a + b*t) + (c + d*t) = (a + c) + (b + d)*t`.
    pub fn add(&self, other: &Self) -> ArithResult<Self> {
        self.require_compatible(other, "add")?;
        Ok(self.with_components(self.base.add(&other.base), self.coeff.add(&other.coeff)))
    }

    /// Exact subtraction `(a + b*t) - (c + d*t) = (a - c) + (b - d)*t`.
    pub fn sub(&self, other: &Self) -> ArithResult<Self> {
        self.require_compatible(other, "subtract")?;
        Ok(self.with_components(self.base.sub(&other.base), self.coeff.sub(&other.coeff)))
    }

    /// Exact multiplication `(a + b*t) * (c + d*t) = (a*c + k*b*d) + (a*d + b*c)*t`.
    pub fn mul(&self, other: &Self) -> ArithResult<Self> {
        self.require_compatible(other, "multiply")?;
        let k = Ratio::new(self.square_law.clone(), 1i64)?;
        let ac = self.base.mul(&other.base)?;
        let kbd = k.mul(&self.coeff)?.mul(&other.coeff)?;
        let ad = self.base.mul(&other.coeff)?;
        let bc = self.coeff.mul(&other.base)?;
        Ok(self.with_components(ac.add(&kbd), ad.add(&bc)))
    }

    /// Exact reduced determinant / norm `a^2 - k * b^2` of the 2×2 operator `[[a, k*b], [b, a]]`.
    pub fn determinant(&self) -> ArithResult<Ratio> {
        let k = Ratio::new(self.square_law.clone(), 1i64)?;
        let a2 = self.base.mul(&self.base)?;
        let kb2 = k.mul(&self.coeff)?.mul(&self.coeff)?;
        Ok(a2.sub(&kb2).simplify().0)
    }

    /// Exact division `(a + b*t) / (c + d*t) = (a + b*t)(c - d*t) / (c^2 - k*d^2)`.
    ///
    /// Fails cleanly with [`ArithErrorCategory::DivisionByZero`] when `other` is zero
    /// (`0 + 0*t`), and with [`ArithErrorCategory::NonInvertible`] when `other` is
    /// non-zero yet has zero determinant `c^2 - k*d^2` (for example `3*dx` when
    /// `dx^2 = 0`, or `1 + t` when `t^2 = 1`).
    pub fn divide(&self, other: &Self) -> ArithResult<Self> {
        self.require_compatible(other, "divide")?;
        let det = other.determinant()?;
        if det.is_zero() {
            if other.base.is_zero() && other.coeff.is_zero() {
                return Err(ArithError::new(
                    ArithErrorCategory::DivisionByZero,
                    format!("Cannot divide by zero ({other})."),
                ));
            }
            return Err(ArithError::new(
                ArithErrorCategory::NonInvertible,
                format!(
                    "Cannot divide by non-invertible ({other}): its determinant (c^2 - k*d^2) is zero."
                ),
            ));
        }
        let conj = other.with_components(other.base.clone(), other.coeff.negate());
        let top = self.mul(&conj)?;
        Ok(self.with_components(top.base.divide(&det)?, top.coeff.divide(&det)?))
    }
}

fn is_unit_ratio(r: &Ratio) -> bool {
    matches!(r.single_term(), Some((_, _, n, d)) if *d == SignedCount::one() && *n == SignedCount::one())
}

fn fmt_ext_ratio(r: &Ratio) -> String {
    if let Some((_, _, n, d)) = r.single_term() {
        if *d == SignedCount::one() {
            return n.to_string();
        }
    }
    r.to_string()
}

fn ratio_is_negative(r: &Ratio) -> bool {
    matches!(r.single_term(), Some((_, _, n, _)) if n.is_negative())
}

impl fmt::Display for AlgebraicExt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.coeff.is_zero() {
            return write!(f, "{} + 0*{}", fmt_ext_ratio(&self.base), self.symbol);
        }
        if self.base.is_zero() {
            if is_unit_ratio(&self.coeff) {
                return write!(f, "{}", self.symbol);
            }
            if is_unit_ratio(&self.coeff.negate()) {
                return write!(f, "-{}", self.symbol);
            }
            return write!(f, "{}*{}", fmt_ext_ratio(&self.coeff), self.symbol);
        }
        let base_s = fmt_ext_ratio(&self.base);
        if ratio_is_negative(&self.coeff) {
            let pos = self.coeff.negate();
            if is_unit_ratio(&pos) {
                write!(f, "{base_s} - {}", self.symbol)
            } else {
                write!(f, "{base_s} - {}*{}", fmt_ext_ratio(&pos), self.symbol)
            }
        } else if is_unit_ratio(&self.coeff) {
            write!(f, "{base_s} + {}", self.symbol)
        } else {
            write!(
                f,
                "{base_s} + {}*{}",
                fmt_ext_ratio(&self.coeff),
                self.symbol
            )
        }
    }
}
