//! Grains, compound units, rate units, and base-unit resolution tables.
//!
//! Every measured quantity carries an explicit indivisible unit (a **grain**,
//! such as `a`, `px`, `mm`, `tick`). Convertible units within the same family
//! resolve down to their finest shared base grain via [`GrainTable`]—for example,
//! `1 mm := 1,000 px` and `1 cm := 10 mm` resolve both `1 cm` and `10 mm` to
//! `10,000 px`.

use core::cmp::Ordering;
use core::fmt;
use std::collections::BTreeMap;

use crate::error::{ArithError, ArithErrorCategory, ArithResult};
use crate::number::Count;
use crate::quantity::{Amount, Difference};

/// Validate a single base grain name (non-empty, starts with an ASCII letter,
/// remaining characters in `[A-Za-z0-9_-]`).
pub(crate) fn validate_grain_name(name: &str) -> ArithResult<()> {
    let bytes = name.as_bytes();
    let Some(&first) = bytes.first() else {
        return Err(ArithError::new(
            ArithErrorCategory::InvalidName,
            "Grain name cannot be empty.",
        ));
    };
    if !first.is_ascii_alphabetic() {
        return Err(ArithError::new(
            ArithErrorCategory::InvalidName,
            format!("Grain name \"{name}\" must start with a letter."),
        ));
    }
    if !bytes.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-') {
        return Err(ArithError::new(
            ArithErrorCategory::InvalidName,
            format!(
                "Grain name \"{name}\" may only contain letters, digits, underscores, and hyphens."
            ),
        ));
    }
    Ok(())
}

/// A unit for measured [`Amount`]s and [`Difference`]s: either the bare dimensionless
/// unit (`1`) or a product of named base grains with positive whole exponents
/// (`px`, `px^2`, `px·tick`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Unit {
    factors: BTreeMap<String, u32>,
}

impl Unit {
    /// The bare dimensionless unit `1` (used for pure counts).
    pub fn bare() -> Self {
        Self { factors: BTreeMap::new() }
    }

    /// A single indivisible base grain (for example `"px"`, `"mm"`, `"tick"`, `"a"`).
    pub fn single(name: &str) -> ArithResult<Self> {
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

    /// Pair two units into their product unit (for example `px` paired with `px`
    /// gives `px^2`; `px` paired with `tick` gives `px·tick`).
    pub fn pair(&self, other: &Self) -> ArithResult<Self> {
        let mut factors = self.factors.clone();
        for (name, &exp) in &other.factors {
            let slot = factors.entry(name.clone()).or_insert(0);
            *slot = slot.checked_add(exp).ok_or_else(|| {
                ArithError::new(
                    ArithErrorCategory::ExponentOverflow,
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
                    ArithErrorCategory::ExponentOverflow,
                    format!("Exponent for grain \"{name}\" exceeded supported range."),
                )
            })?;
            if powered > 0 {
                factors.insert(name.clone(), powered);
            }
        }
        Ok(Self { factors })
    }

    /// Convert this positive-exponent unit into a [`RateUnit`].
    pub fn to_rate_unit(&self) -> ArithResult<RateUnit> {
        let mut factors = BTreeMap::new();
        for (name, &e) in &self.factors {
            let signed = i32::try_from(e).map_err(|_| {
                ArithError::new(
                    ArithErrorCategory::ExponentOverflow,
                    format!("Exponent for grain \"{name}\" exceeded rate-unit range."),
                )
            })?;
            if signed != 0 {
                factors.insert(name.clone(), signed);
            }
        }
        Ok(RateUnit { factors })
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

/// A unit for exact [`crate::Ratio`]s and rates, allowing signed whole-number
/// exponents (`1`, `px`, `px/tick`, `m/s^2`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct RateUnit {
    factors: BTreeMap<String, i32>,
}

impl RateUnit {
    /// The dimensionless rate unit `1`.
    pub fn bare() -> Self {
        Self { factors: BTreeMap::new() }
    }

    /// A single positive grain as a rate unit (for example `"px"`).
    pub fn single(name: &str) -> ArithResult<Self> {
        validate_grain_name(name)?;
        let mut factors = BTreeMap::new();
        factors.insert(name.to_string(), 1);
        Ok(Self { factors })
    }

    /// Promote a [`Unit`] into a [`RateUnit`].
    pub fn from_unit(unit: &Unit) -> ArithResult<Self> {
        unit.to_rate_unit()
    }

    /// Parse a human-readable rate unit expression such as `"1"`, `"px"`,
    /// `"px/tick"`, `"m/s^2"`, or `"px^2*tick^-1"`.
    pub fn parse(text: &str) -> ArithResult<Self> {
        let s = text.trim();
        if s.is_empty() {
            return Err(ArithError::new(
                ArithErrorCategory::ParseError,
                "Rate unit expression cannot be empty.",
            ));
        }
        if s == "1" {
            return Ok(Self::bare());
        }
        let mut acc = Self::bare();
        let mut dividing = false;
        let mut start = 0usize;
        let bytes = s.as_bytes();
        let mut idx = 0usize;
        while idx <= bytes.len() {
            let at_end = idx == bytes.len();
            let sep = if at_end { None } else { bytes.get(idx).copied() };
            let is_sep = matches!(sep, Some(b'*' | b'/'));
            if at_end || is_sep {
                let tok = s.get(start..idx).unwrap_or("").trim();
                if tok.is_empty() {
                    return Err(ArithError::new(
                        ArithErrorCategory::ParseError,
                        format!("Malformed rate unit \"{text}\"."),
                    ));
                }
                let factor = parse_rate_factor(tok)?;
                acc = if dividing { acc.div(&factor)? } else { acc.mul(&factor)? };
                if let Some(ch) = sep {
                    dividing = ch == b'/';
                }
                start = idx.saturating_add(1);
            }
            idx = idx.saturating_add(1);
        }
        Ok(acc)
    }

    /// Returns `true` if this rate unit is dimensionless (`1`).
    pub fn is_bare(&self) -> bool {
        self.factors.is_empty()
    }

    /// Signed exponents of each grain factor.
    pub fn factors(&self) -> &BTreeMap<String, i32> {
        &self.factors
    }

    /// Multiply two rate units by adding their exponents (`(px/tick) * tick = px`).
    pub fn mul(&self, other: &Self) -> ArithResult<Self> {
        let mut factors = self.factors.clone();
        for (name, &exp) in &other.factors {
            let slot = factors.entry(name.clone()).or_insert(0);
            *slot = slot.checked_add(exp).ok_or_else(|| {
                ArithError::new(
                    ArithErrorCategory::ExponentOverflow,
                    format!("Exponent for grain \"{name}\" exceeded supported range."),
                )
            })?;
        }
        factors.retain(|_, e| *e != 0);
        Ok(Self { factors })
    }

    /// Invert a rate unit (`px/tick` becomes `tick/px`).
    pub fn inv(&self) -> ArithResult<Self> {
        let mut factors = BTreeMap::new();
        for (name, &exp) in &self.factors {
            let neg = exp.checked_neg().ok_or_else(|| {
                ArithError::new(
                    ArithErrorCategory::ExponentOverflow,
                    format!("Cannot invert exponent for grain \"{name}\"."),
                )
            })?;
            if neg != 0 {
                factors.insert(name.clone(), neg);
            }
        }
        Ok(Self { factors })
    }

    /// Divide two rate units by subtracting their exponents (`px / tick = px/tick`, `mm / mm = 1`).
    pub fn div(&self, other: &Self) -> ArithResult<Self> {
        self.mul(&other.inv()?)
    }

    /// Raise a rate unit to any signed integer power.
    pub fn pow(&self, exp: i32) -> ArithResult<Self> {
        if exp == 0 {
            return Ok(Self::bare());
        }
        let mut factors = BTreeMap::new();
        for (name, &e) in &self.factors {
            let powered = e.checked_mul(exp).ok_or_else(|| {
                ArithError::new(
                    ArithErrorCategory::ExponentOverflow,
                    format!("Exponent for grain \"{name}\" exceeded supported range."),
                )
            })?;
            if powered != 0 {
                factors.insert(name.clone(), powered);
            }
        }
        Ok(Self { factors })
    }
}

fn parse_rate_factor(tok: &str) -> ArithResult<RateUnit> {
    let (name, exp) = if let Some((base, exp_str)) = tok.split_once('^') {
        let parsed: i32 = exp_str.trim().parse().map_err(|_| {
            ArithError::new(
                ArithErrorCategory::ParseError,
                format!("Invalid exponent in rate unit factor \"{tok}\"."),
            )
        })?;
        (base.trim(), parsed)
    } else {
        (tok, 1)
    };
    if name == "1" {
        return Ok(RateUnit::bare());
    }
    RateUnit::single(name)?.pow(exp)
}

impl fmt::Display for RateUnit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.factors.is_empty() {
            return write!(f, "1");
        }
        let mut numer: Vec<String> = Vec::new();
        let mut denom: Vec<String> = Vec::new();
        for (name, &exp) in &self.factors {
            match exp.cmp(&0) {
                Ordering::Greater => {
                    if exp == 1 {
                        numer.push(name.clone());
                    } else {
                        numer.push(format!("{name}^{exp}"));
                    }
                }
                Ordering::Less => {
                    let mag = exp.unsigned_abs();
                    if mag == 1 {
                        denom.push(name.clone());
                    } else {
                        denom.push(format!("{name}^{mag}"));
                    }
                }
                Ordering::Equal => {}
            }
        }
        let top = if numer.is_empty() { "1".to_string() } else { numer.join("·") };
        match denom.as_slice() {
            [] => write!(f, "{top}"),
            [single] => write!(f, "{top}/{single}"),
            many => write!(f, "{top}/({})", many.join("·")),
        }
    }
}

/// A resolved entry in a [`GrainTable`]: every registered unit maps to an exact
/// positive whole multiple of one indivisible base grain.
#[derive(Debug, Clone, PartialEq, Eq)]
struct UnitDef {
    base_grain: String,
    to_base: Count,
}

/// Optional unit-conversion table enforcing the **Base-Unit Rule**:
/// convertible units within the same family always resolve down to their finest
/// shared base grain.
///
/// Example:
/// - `add_base("px")`
/// - `add_derived("mm", 1000, "px")`
/// - `add_derived("cm", 10, "mm")`
///
/// Both `1 cm` and `10 mm` resolve to `10000 px`, and `1 cm^2` resolves to
/// `100000000 px^2`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GrainTable {
    defs: BTreeMap<String, UnitDef>,
}

impl GrainTable {
    /// Create an empty unit table.
    pub fn new() -> Self {
        Self { defs: BTreeMap::new() }
    }

    /// Declare an indivisible base grain (for example `"px"` or `"tick"`).
    pub fn add_base(&mut self, name: &str) -> ArithResult<()> {
        validate_grain_name(name)?;
        if self.defs.contains_key(name) {
            return Err(ArithError::new(
                ArithErrorCategory::AlreadyDeclared,
                format!("Grain \"{name}\" is already declared in this grain table."),
            ));
        }
        self.defs.insert(
            name.to_string(),
            UnitDef { base_grain: name.to_string(), to_base: Count::one() },
        );
        Ok(())
    }

    /// Declare a coarser unit as an exact positive whole multiple of an already
    /// declared unit (for example `1 mm := 1000 px`, or `1 cm := 10 mm`).
    ///
    /// Requiring `of_unit` to already exist guarantees that circular definitions
    /// can never be formed.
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
                ArithErrorCategory::InvalidConversion,
                format!("Conversion factor for \"{name}\" cannot be zero."),
            ));
        }
        if self.defs.contains_key(name) {
            return Err(ArithError::new(
                ArithErrorCategory::AlreadyDeclared,
                format!("Unit \"{name}\" is already declared in this grain table."),
            ));
        }
        let Some(parent) = self.defs.get(of_unit).cloned() else {
            return Err(ArithError::new(
                ArithErrorCategory::NotDeclared,
                format!(
                    "Cannot define \"{name}\" in terms of \"{of_unit}\" because \"{of_unit}\" is not declared yet."
                ),
            ));
        };
        let to_base = factor.mul(&parent.to_base);
        self.defs.insert(
            name.to_string(),
            UnitDef { base_grain: parent.base_grain, to_base },
        );
        Ok(())
    }

    /// Resolve a declared grain name to `(base_grain, multiplier_to_base)`.
    ///
    /// Returns [`ArithErrorCategory::NotDeclared`] if `name` has not been
    /// registered in this table (catching unit typos such as `"mn"` instead of `"mm"`).
    pub fn resolve_grain(&self, name: &str) -> ArithResult<(String, Count)> {
        match self.defs.get(name) {
            Some(def) => Ok((def.base_grain.clone(), def.to_base.clone())),
            None => Err(ArithError::new(
                ArithErrorCategory::NotDeclared,
                format!("Unit \"{name}\" is not declared in this grain table."),
            )),
        }
    }

    /// Resolve a compound [`Unit`] down to its base-grain unit and exact scale factor.
    ///
    /// Example: with `1 cm := 10,000 px`, `cm^2` resolves to `(px^2, 100_000_000)`.
    pub fn resolve_unit(&self, unit: &Unit) -> ArithResult<(Unit, Count)> {
        let mut base_unit = Unit::bare();
        let mut scale = Count::one();
        for (name, &exp) in unit.factors() {
            let (base_name, mult) = self.resolve_grain(name)?;
            let single = Unit::single(&base_name)?.pow(exp)?;
            base_unit = base_unit.pair(&single)?;
            scale = scale.mul(&mult.pow(exp));
        }
        Ok((base_unit, scale))
    }

    /// Resolve every term in an [`Amount`] down to its finest shared base grain.
    ///
    /// Example: `1 cm + 5 mm` resolves to `15000 px`.
    pub fn resolve_amount(&self, amount: &Amount) -> ArithResult<Amount> {
        let mut out = Amount::zero();
        for (unit, count) in amount.terms() {
            let (base_unit, scale) = self.resolve_unit(unit)?;
            out = out.add(&Amount::of(count.mul(&scale), base_unit));
        }
        Ok(out)
    }

    /// Resolve every term in a [`Difference`] down to its finest shared base grain.
    pub fn resolve_difference(&self, diff: &Difference) -> ArithResult<Difference> {
        let mut out = Difference::zero();
        for (unit, signed_count) in diff.terms() {
            let (base_unit, scale) = self.resolve_unit(unit)?;
            let scaled = signed_count.mul(&crate::number::SignedCount::from_count(scale));
            out = out.add(&Difference::of(scaled, base_unit));
        }
        Ok(out)
    }

    /// Express a single-grain [`Amount`] in a declared coarser unit of the same
    /// family, returning `(whole_target_units, leftover_base_amount)` with zero loss.
    ///
    /// Example: `10500 px` expressed in `"mm"` (where `1 mm = 1000 px`) returns
    /// `(10, 500 px)`.
    pub fn express_in(&self, amount: &Amount, target_unit: &str) -> ArithResult<(Count, Amount)> {
        let Some(target_def) = self.defs.get(target_unit) else {
            return Err(ArithError::new(
                ArithErrorCategory::NotDeclared,
                format!("Unit \"{target_unit}\" is not declared in this grain table."),
            ));
        };
        let resolved = self.resolve_amount(amount)?;
        if resolved.is_zero() {
            return Ok((Count::zero(), Amount::zero()));
        }
        let Some((unit, count)) = resolved.single_term() else {
            return Err(ArithError::new(
                ArithErrorCategory::NotSingleGrain,
                format!("Cannot express multi-grain amount ({amount}) in unit \"{target_unit}\"."),
            ));
        };
        let expected_base = Unit::single(&target_def.base_grain)?;
        if unit != &expected_base {
            return Err(ArithError::new(
                ArithErrorCategory::GrainMismatch,
                format!(
                    "Cannot express ({amount}) in \"{target_unit}\": base grains \"{unit}\" and \"{expected_base}\" are in different families."
                ),
            ));
        }
        let (whole, rem) = count.div_rem(&target_def.to_base)?;
        Ok((whole, Amount::of(rem, expected_base)))
    }
}
