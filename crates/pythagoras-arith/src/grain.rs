//! Grains, units, and base-unit resolution tables.
//!
//! Every measured quantity carries an explicit indivisible unit (a **grain**,
//! such as `a`, `px`, `mm`, `tick`). Convertible units within the same family
//! resolve down to their finest shared base grain via [`GrainTable`].

use core::fmt;
use std::collections::BTreeMap;

use crate::error::{ArithError, ArithErrorCategory, ArithResult};
use crate::measure::measure;
use crate::number::{Count, SignedCount};
use crate::quantity::{Amount, Difference};

pub(crate) fn validate_grain_name(name: &str) -> ArithResult<()> {
    let bytes = name.as_bytes();
    let Some(&first) = bytes.first() else {
        return Err(ArithError::new(
            ArithErrorCategory::InvalidInput,
            "Grain name cannot be empty.",
        ));
    };
    if !first.is_ascii_alphabetic() {
        return Err(ArithError::new(
            ArithErrorCategory::InvalidInput,
            format!("Grain name \"{name}\" must start with a letter."),
        ));
    }
    if !bytes
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || *b == b'_')
    {
        return Err(ArithError::new(
            ArithErrorCategory::InvalidInput,
            format!("Grain name \"{name}\" may only contain letters, digits, and underscores."),
        ));
    }
    Ok(())
}

/// A discrete unit: either the bare dimensionless unit (`1`) or a product of
/// named base grains with positive whole-number exponents (`px`, `px^2`, `px·tick`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Unit {
    factors: BTreeMap<String, u32>,
}

impl Unit {
    /// The bare dimensionless unit `1`.
    pub fn bare() -> Self {
        Self {
            factors: BTreeMap::new(),
        }
    }

    /// A single indivisible grain (for example `Unit::of("px")`).
    pub fn of(name: &str) -> ArithResult<Self> {
        validate_grain_name(name)?;
        let mut factors = BTreeMap::new();
        factors.insert(name.to_string(), 1);
        Ok(Self { factors })
    }

    /// Returns `true` if this is the bare dimensionless unit `1`.
    pub fn is_bare(&self) -> bool {
        self.factors.is_empty()
    }

    /// The base grain factors and their positive whole-number exponents.
    pub fn factors(&self) -> &BTreeMap<String, u32> {
        &self.factors
    }

    /// Multiply/pair two units (`px` paired with `px` gives `px^2`; `px` paired
    /// with `tick` gives `px·tick`).
    pub fn pair(&self, other: &Self) -> ArithResult<Self> {
        let mut factors = self.factors.clone();
        for (name, &exp) in &other.factors {
            let slot = factors.entry(name.clone()).or_insert(0);
            *slot = slot.checked_add(exp).ok_or_else(|| {
                ArithError::new(
                    ArithErrorCategory::InvalidInput,
                    format!("Exponent for grain \"{name}\" exceeded supported range."),
                )
            })?;
        }
        factors.retain(|_, e| *e > 0);
        Ok(Self { factors })
    }

    /// Raise this unit to a non-negative whole-number power (`px` to `2` gives `px^2`).
    pub fn pow(&self, exp: u32) -> ArithResult<Self> {
        if exp == 0 {
            return Ok(Self::bare());
        }
        let mut factors = BTreeMap::new();
        for (name, &e) in &self.factors {
            let powered = e.checked_mul(exp).ok_or_else(|| {
                ArithError::new(
                    ArithErrorCategory::InvalidInput,
                    format!("Exponent for grain \"{name}\" exceeded supported range."),
                )
            })?;
            if powered > 0 {
                factors.insert(name.clone(), powered);
            }
        }
        Ok(Self { factors })
    }

    /// Divide out every grain factor of `factor` from `self`, returning `Some(remaining)`
    /// if every grain in `factor` appears in `self` with at least the requested exponent.
    pub(crate) fn strip_factors(&self, factor: &Self) -> Option<Self> {
        let mut out = self.factors.clone();
        for (name, &req_exp) in &factor.factors {
            let existing = out.get_mut(name)?;
            if *existing < req_exp {
                return None;
            }
            *existing = existing.saturating_sub(req_exp);
        }
        out.retain(|_, e| *e > 0);
        Some(Self { factors: out })
    }
}

impl fmt::Display for Unit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.factors.is_empty() {
            return write!(f, "1");
        }
        for (idx, (name, &exp)) in self.factors.iter().enumerate() {
            if idx > 0 {
                write!(f, "·")?;
            }
            if exp == 1 {
                write!(f, "{name}")?;
            } else {
                write!(f, "{name}^{exp}")?;
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct UnitDef {
    base_grain: String,
    to_base: Count,
}

/// Optional unit-conversion table enforcing the **Base-Unit Rule**:
/// convertible units within the same family resolve down to their finest shared
/// base grain, and undeclared unit names (such as typos) are flagged cleanly.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GrainTable {
    defs: BTreeMap<String, UnitDef>,
}

impl GrainTable {
    /// Create an empty unit table.
    pub fn new() -> Self {
        Self {
            defs: BTreeMap::new(),
        }
    }

    /// Declare an indivisible base grain (for example `"px"` or `"tick"`).
    pub fn add_base(&mut self, name: &str) -> ArithResult<()> {
        validate_grain_name(name)?;
        if self.defs.contains_key(name) {
            return Err(ArithError::new(
                ArithErrorCategory::InvalidInput,
                format!("Grain \"{name}\" is already declared in this grain table."),
            ));
        }
        self.defs.insert(
            name.to_string(),
            UnitDef {
                base_grain: name.to_string(),
                to_base: Count::one(),
            },
        );
        Ok(())
    }

    /// Declare a coarser unit as an exact positive whole multiple of an already
    /// declared unit (for example `1mm := 1000px`, `1cm := 10mm`).
    pub fn add_derived(
        &mut self,
        name: &str,
        factor: impl Into<Count>,
        of_unit: &str,
    ) -> ArithResult<()> {
        validate_grain_name(name)?;
        let factor = factor.into();
        if factor.is_zero() {
            return Err(ArithError::new(
                ArithErrorCategory::InvalidInput,
                format!("Conversion factor for \"{name}\" cannot be zero."),
            ));
        }
        if self.defs.contains_key(name) {
            return Err(ArithError::new(
                ArithErrorCategory::InvalidInput,
                format!("Unit \"{name}\" is already declared in this grain table."),
            ));
        }
        let Some(parent) = self.defs.get(of_unit).cloned() else {
            return Err(ArithError::new(
                ArithErrorCategory::UnknownUnit,
                format!(
                    "Cannot define \"{name}\" in terms of \"{of_unit}\" because \"{of_unit}\" is not declared yet."
                ),
            ));
        };
        self.defs.insert(
            name.to_string(),
            UnitDef {
                base_grain: parent.base_grain,
                to_base: crate::pow::mul_count_bounded(&factor, &parent.to_base)?,
            },
        );
        Ok(())
    }

    /// Resolve a declared grain name to `(base_grain, multiplier_to_base)`.
    pub fn resolve_grain(&self, name: &str) -> ArithResult<(String, Count)> {
        match self.defs.get(name) {
            Some(def) => Ok((def.base_grain.clone(), def.to_base.clone())),
            None => Err(ArithError::new(
                ArithErrorCategory::UnknownUnit,
                format!("Unit \"{name}\" is not declared in this grain table."),
            )),
        }
    }

    /// Resolve a compound [`Unit`] down to its base-grain unit and exact scale factor.
    ///
    /// Enforces [`crate::MAX_POW_BITS`] on each unit power and on the combined scale product
    /// so glued powered literals like `1mm^7000` or `1mm^3600·cm^2700` fail cleanly rather
    /// than allocating runaway integers. Scale-1 base/alias units impose no bit growth.
    pub fn resolve_unit(&self, unit: &Unit) -> ArithResult<(Unit, Count)> {
        use crate::pow::{mul_count_bounded, pow_count_bounded};
        let mut base_unit = Unit::bare();
        let mut scale = Count::one();
        for (name, &exp) in unit.factors() {
            let (base_name, mult) = self.resolve_grain(name)?;
            base_unit = base_unit.pair(&Unit::of(&base_name)?.pow(exp)?)?;
            if !mult.is_one() {
                let factor_scale = pow_count_bounded(&mult, exp)?;
                scale = mul_count_bounded(&scale, &factor_scale)?;
            }
        }
        Ok((base_unit, scale))
    }

    /// Construct an [`Amount`] already resolved to its finest base grain through this table.
    ///
    /// Validates `unit_name` even when `count` is zero, catching typos like `table.amount(0, "mn")`.
    pub fn amount(&self, count: impl Into<Count>, unit_name: &str) -> ArithResult<Amount> {
        let (base_name, scale) = self.resolve_grain(unit_name)?;
        Ok(Amount::of(count.into().mul(&scale), Unit::of(&base_name)?))
    }

    /// Construct a [`Difference`] already resolved to its finest base grain through this table.
    pub fn difference(
        &self,
        count: impl Into<SignedCount>,
        unit_name: &str,
    ) -> ArithResult<Difference> {
        let (base_name, scale) = self.resolve_grain(unit_name)?;
        Ok(Difference::of(
            count.into().mul(&SignedCount::from_count(scale)),
            Unit::of(&base_name)?,
        ))
    }

    /// Resolve every term in an [`Amount`] down to its finest shared base grain.
    pub fn resolve_amount(&self, amount: &Amount) -> ArithResult<Amount> {
        let mut out = Amount::empty();
        for (unit, count) in amount.terms() {
            let (base_unit, scale) = self.resolve_unit(unit)?;
            out.add_term(base_unit, count.mul(&scale));
        }
        if out.terms().is_empty() {
            Ok(Amount::zero())
        } else {
            Ok(out)
        }
    }

    /// Resolve every term in a [`Difference`] down to its finest shared base grain.
    pub fn resolve_difference(&self, diff: &Difference) -> ArithResult<Difference> {
        let mut out = Difference::empty();
        for (unit, signed_count) in diff.terms() {
            let (base_unit, scale) = self.resolve_unit(unit)?;
            out.add_term(base_unit, signed_count.mul(&SignedCount::from_count(scale)));
        }
        if out.terms().is_empty() {
            Ok(Difference::zero())
        } else {
            Ok(out)
        }
    }

    /// Express a single-grain [`Amount`] in a declared coarser unit of the same
    /// family, returning `(whole_target_units, leftover_base_amount)` with zero loss.
    pub fn express_in(&self, amount: &Amount, target_unit: &str) -> ArithResult<(Count, Amount)> {
        let (base_grain, step_count) = self.resolve_grain(target_unit)?;
        let resolved = self.resolve_amount(amount)?;
        let step = Amount::of(step_count, Unit::of(&base_grain)?);
        let m = measure(&resolved, &step)?;
        let whole = m.steps().to_count().unwrap_or_else(Count::zero);
        Ok((whole, m.remainder().clone()))
    }
}
