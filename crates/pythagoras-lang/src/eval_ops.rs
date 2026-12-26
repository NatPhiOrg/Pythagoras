//! Stateless arithmetic operators, kind checks, and comparison helpers for `.ptg` (Layer 2).
//!
//! Separated from [`crate::eval`] so every pure Layer 1 operator dispatch (`+`, `-`, `*`, `/`,
//! `^`, `combine`, `simplify`, `direction`, `apply`, `cancel`, `<prop> of`, `==`, `<`) and its
//! diagnostics can be audited independently of evaluator state and Layer 0 proof bridging.

use core::cmp::Ordering;
use std::collections::BTreeMap;
use std::rc::Rc;

use pythagoras_arith::{
    AlgebraicExt, Amount, Count, Difference, Direction, Ratio, SignedCount, Unit, MAX_RATIO_TERMS,
};

use crate::ast::ArithExpr;
use crate::error::{LangError, LangResult};
use crate::eval::{Value, MAX_VALUE_DEPTH};

pub(crate) fn eval_int(line: usize, digits: &str) -> LangResult<Value> {
    let c = Count::parse(digits).map_err(|e| LangError::at(line, e.message))?;
    Ok(Value::Amount(Amount::bare(c)))
}

pub(crate) fn apply_unary(expr: &ArithExpr, val: Value) -> LangResult<Value> {
    match expr {
        ArithExpr::Pos { line, .. } => apply_pos(*line, val),
        ArithExpr::Neg { line, .. } => apply_neg(*line, val),
        ArithExpr::Combine { line, .. } => apply_combine(*line, val),
        ArithExpr::Simplify { line, .. } => apply_simplify(*line, val),
        ArithExpr::Direction { line, .. } => apply_direction(*line, val),
        ArithExpr::PropOf { line, prop, .. } => eval_prop_of(*line, prop, val),
        _ => Ok(val),
    }
}

pub(crate) fn apply_binary(expr: &ArithExpr, left: Value, right: Value) -> LangResult<Value> {
    match expr {
        ArithExpr::Add { line, .. } => apply_add(*line, left, right),
        ArithExpr::Sub { line, .. } => apply_sub(*line, left, right),
        ArithExpr::Mul { line, .. } => apply_mul(*line, left, right),
        ArithExpr::Div { line, .. } => apply_div(*line, left, right),
        ArithExpr::Pow { line, .. } => apply_pow(*line, left, right),
        ArithExpr::Apply { line, .. } => apply_change(*line, left, right),
        ArithExpr::Cancel { line, .. } => apply_cancel(*line, left, right),
        _ => Ok(left),
    }
}

fn apply_pow(line: usize, base: Value, exp: Value) -> LangResult<Value> {
    let Value::Amount(exp_amt) = exp else {
        return Err(LangError::at(
            line,
            format!(
                "Exponent must be a positive bare whole number (Amount >= 1), but got {} ({exp}).",
                exp.kind_name()
            ),
        ));
    };
    let Some(exp_count) = as_bare_count(&exp_amt) else {
        return Err(LangError::at(
            line,
            format!(
                "Exponent must be a bare whole number (dimensionless repetition count), not ({exp_amt})."
            ),
        ));
    };
    if exp_count.is_zero() {
        return Err(LangError::at(
            line,
            "Exponent must be at least 1 (raising to the 0th power is not permitted).",
        ));
    }
    let Some(exp_u32) = exp_count.to_u32() else {
        return Err(LangError::at(
            line,
            format!("Exponent ({exp_count}) exceeds the supported exponent limit."),
        ));
    };
    match base {
        Value::Amount(a) => a
            .pow(exp_u32)
            .map(Value::Amount)
            .map_err(|e| LangError::at(line, e.message)),
        Value::Difference(d) => d
            .pow(exp_u32)
            .map(Value::Difference)
            .map_err(|e| LangError::at(line, e.message)),
        Value::Ratio(r) => r
            .pow(exp_u32)
            .map(Value::Ratio)
            .map_err(|e| LangError::at(line, e.message)),
        Value::Extension(e) => e
            .pow(exp_u32)
            .map(Value::Extension)
            .map_err(|e| LangError::at(line, e.message)),
        other => Err(LangError::at(
            line,
            format!(
                "Cannot raise {} ({other}) to a power; expected an Amount, Difference, Ratio, or Extension.",
                other.kind_name()
            ),
        )),
    }
}

fn apply_pos(line: usize, val: Value) -> LangResult<Value> {
    match val {
        Value::Amount(a) => Ok(Value::Difference(Difference::from(&a))),
        Value::Difference(d) => Ok(Value::Difference(d)),
        Value::Ratio(r) => Ok(Value::Ratio(r)),
        Value::Extension(e) => Ok(Value::Extension(e)),
        other => Err(LangError::at(
            line,
            format!("Cannot apply unary '+' to ({other})."),
        )),
    }
}

fn apply_neg(line: usize, val: Value) -> LangResult<Value> {
    match val {
        Value::Amount(a) => Ok(Value::Difference(Difference::from(&a).negate())),
        Value::Difference(d) => Ok(Value::Difference(d.negate())),
        Value::Ratio(r) => Ok(Value::Ratio(r.negate())),
        Value::Extension(e) => Ok(Value::Extension(e.negate())),
        other => Err(LangError::at(line, format!("Cannot negate ({other})."))),
    }
}

fn apply_combine(line: usize, val: Value) -> LangResult<Value> {
    match val {
        Value::Ratio(r) => Ok(Value::Ratio(r.combine())),
        other => Err(LangError::at(
            line,
            format!(
                "`combine` expects a Ratio, but got {} ({other}). To combine a sum or compound expression, wrap it in parentheses: `combine (1/3 + 2/4)`.",
                other.kind_name()
            ),
        )),
    }
}

fn apply_simplify(line: usize, val: Value) -> LangResult<Value> {
    match val {
        Value::Ratio(r) => Ok(Value::Ratio(r.simplify().0)),
        other => Err(LangError::at(
            line,
            format!(
                "`simplify` expects a Ratio, but got {} ({other}). To simplify a fraction or compound expression, wrap it in parentheses: `simplify (6/10)`.",
                other.kind_name()
            ),
        )),
    }
}

pub(crate) fn check_ratio_terms(line: usize, r: Ratio) -> LangResult<Value> {
    if r.terms().len() > MAX_RATIO_TERMS {
        return Err(LangError::at(
            line,
            format!(
                "Ratio exceeded the limit of {MAX_RATIO_TERMS} distinct terms (use `combine` or `simplify` when terms share units with different denominators)."
            ),
        ));
    }
    Ok(Value::Ratio(r))
}

fn apply_direction(line: usize, val: Value) -> LangResult<Value> {
    match val {
        Value::Difference(d) => Ok(Value::Direction(d.direction())),
        Value::Ratio(r) => Ok(Value::Direction(r.direction())),
        other => Err(LangError::at(
            line,
            format!(
                "`direction` expects a Difference or Ratio, but got {} ({other}). To inspect a difference or compound expression, wrap it in parentheses: `direction (4a - 5a)`.",
                other.kind_name()
            ),
        )),
    }
}

pub(crate) fn apply_add(line: usize, left: Value, right: Value) -> LangResult<Value> {
    match (left, right) {
        (Value::Amount(a), Value::Amount(b)) => Ok(Value::Amount(a.add(&b))),
        (Value::Difference(a), Value::Difference(b)) => Ok(Value::Difference(a.add(&b))),
        (Value::Ratio(a), Value::Ratio(b)) => check_ratio_terms(line, a.add(&b)),
        (Value::Ratio(r), Value::Amount(a)) | (Value::Amount(a), Value::Ratio(r)) => {
            check_ratio_terms(line, r.add(&Ratio::from_quantity(a)))
        }
        (Value::Ratio(r), Value::Difference(d)) | (Value::Difference(d), Value::Ratio(r)) => {
            check_ratio_terms(line, r.add(&Ratio::from_quantity(d)))
        }
        (Value::Extension(a), Value::Extension(b)) => Ok(Value::Extension(
            a.add(&b).map_err(|e| LangError::at(line, e.message))?,
        )),
        (Value::Extension(e), other) | (other, Value::Extension(e)) => {
            let lifted = lift_scalar_to_ext(&e, &other, line)?;
            Ok(Value::Extension(
                e.add(&lifted).map_err(|e| LangError::at(line, e.message))?,
            ))
        }
        (Value::List(a), Value::List(b)) => {
            if a.len() != b.len() {
                return Err(LangError::at(
                    line,
                    format!(
                        "Cannot add lists of different lengths ({} and {}).",
                        a.len(),
                        b.len()
                    ),
                ));
            }
            let mut out = Vec::with_capacity(a.len());
            for (x, y) in a.iter().zip(b.iter()) {
                out.push(apply_add(line, x.clone(), y.clone())?);
            }
            make_list(line, out)
        }
        (Value::Difference(d), Value::Amount(a)) | (Value::Amount(a), Value::Difference(d)) => {
            Ok(Value::Difference(d.add(&Difference::from(a))))
        }
        (a, b) => Err(LangError::at(line, format!("Cannot add ({a}) and ({b})."))),
    }
}

pub(crate) fn apply_sub(line: usize, left: Value, right: Value) -> LangResult<Value> {
    match (left, right) {
        (Value::Amount(a), Value::Amount(b)) => Ok(Value::Difference(a.difference(&b))),
        (Value::Difference(a), Value::Difference(b)) => Ok(Value::Difference(a.sub(&b))),
        (Value::Ratio(a), Value::Ratio(b)) => check_ratio_terms(line, a.sub(&b)),
        (Value::Ratio(a), Value::Amount(b)) => {
            check_ratio_terms(line, a.sub(&Ratio::from_quantity(b)))
        }
        (Value::Amount(a), Value::Ratio(b)) => {
            check_ratio_terms(line, Ratio::from_quantity(a).sub(&b))
        }
        (Value::Ratio(a), Value::Difference(d)) => {
            check_ratio_terms(line, a.sub(&Ratio::from_quantity(d)))
        }
        (Value::Difference(d), Value::Ratio(b)) => {
            check_ratio_terms(line, Ratio::from_quantity(d).sub(&b))
        }
        (Value::Extension(a), Value::Extension(b)) => Ok(Value::Extension(
            a.sub(&b).map_err(|e| LangError::at(line, e.message))?,
        )),
        (Value::Extension(a), other) => {
            let b = lift_scalar_to_ext(&a, &other, line)?;
            Ok(Value::Extension(
                a.sub(&b).map_err(|e| LangError::at(line, e.message))?,
            ))
        }
        (other, Value::Extension(b)) => {
            let a = lift_scalar_to_ext(&b, &other, line)?;
            Ok(Value::Extension(
                a.sub(&b).map_err(|e| LangError::at(line, e.message))?,
            ))
        }
        (Value::List(a), Value::List(b)) => {
            if a.len() != b.len() {
                return Err(LangError::at(
                    line,
                    format!(
                        "Cannot subtract lists of different lengths ({} and {}).",
                        a.len(),
                        b.len()
                    ),
                ));
            }
            let mut out = Vec::with_capacity(a.len());
            for (x, y) in a.iter().zip(b.iter()) {
                out.push(apply_sub(line, x.clone(), y.clone())?);
            }
            make_list(line, out)
        }
        (Value::Difference(d), Value::Amount(a)) => {
            Ok(Value::Difference(d.sub(&Difference::from(a))))
        }
        (Value::Amount(a), Value::Difference(d)) => {
            Ok(Value::Difference(Difference::from(a).sub(&d)))
        }
        (a, b) => Err(LangError::at(
            line,
            format!("Cannot subtract ({b}) from ({a})."),
        )),
    }
}

pub(crate) fn append_difference_note(note: &mut String, d: &Difference) {
    match d.direction() {
        Some(dir) => note.push_str(&format!(" (Difference, direction: {dir})")),
        None => note.push_str(" (Difference)"),
    }
}

fn fmt_amount_as_diff_hint(a: &Amount) -> String {
    if a.terms().len() <= 1 {
        format!("+{a}")
    } else {
        format!("+({a})")
    }
}

fn apply_mul(line: usize, left: Value, right: Value) -> LangResult<Value> {
    match (left, right) {
        (Value::Amount(a), Value::Amount(b)) => Ok(Value::Amount(
            a.pair(&b).map_err(|e| LangError::at(line, e.message))?,
        )),
        (Value::Difference(d1), Value::Difference(d2)) => Ok(Value::Difference(
            d1.pair(&d2).map_err(|e| LangError::at(line, e.message))?,
        )),
        (Value::Amount(a), Value::Difference(d)) | (Value::Difference(d), Value::Amount(a)) => {
            Ok(Value::Difference(
                Difference::from(a)
                    .pair(&d)
                    .map_err(|e| LangError::at(line, e.message))?,
            ))
        }
        (Value::Ratio(a), Value::Ratio(b)) => Ok(Value::Ratio(
            a.mul(&b).map_err(|e| LangError::at(line, e.message))?,
        )),
        (Value::Ratio(r), Value::Amount(a)) | (Value::Amount(a), Value::Ratio(r)) => {
            let rhs = Ratio::from_quantity(a);
            Ok(Value::Ratio(
                r.mul(&rhs).map_err(|e| LangError::at(line, e.message))?,
            ))
        }
        (Value::Ratio(r), Value::Difference(d)) | (Value::Difference(d), Value::Ratio(r)) => {
            let rhs = Ratio::from_quantity(d);
            Ok(Value::Ratio(
                r.mul(&rhs).map_err(|e| LangError::at(line, e.message))?,
            ))
        }
        (Value::Extension(a), Value::Extension(b)) => Ok(Value::Extension(
            a.mul(&b).map_err(|e| LangError::at(line, e.message))?,
        )),
        (Value::Extension(e), other) | (other, Value::Extension(e)) => {
            let lifted = lift_scalar_to_ext(&e, &other, line)?;
            Ok(Value::Extension(
                e.mul(&lifted).map_err(|e| LangError::at(line, e.message))?,
            ))
        }
        (a, b) => Err(LangError::at(
            line,
            format!("Cannot multiply ({a}) and ({b})."),
        )),
    }
}

fn apply_div(line: usize, left: Value, right: Value) -> LangResult<Value> {
    match (left, right) {
        (Value::Ratio(a), Value::Ratio(b)) => Ok(Value::Ratio(
            a.divide(&b).map_err(|e| LangError::at(line, e.message))?,
        )),
        (Value::Ratio(a), Value::Amount(b)) => {
            let rhs = Ratio::from_quantity(b);
            Ok(Value::Ratio(
                a.divide(&rhs).map_err(|e| LangError::at(line, e.message))?,
            ))
        }
        (Value::Ratio(a), Value::Difference(d)) => {
            let rhs = Ratio::from_quantity(d);
            Ok(Value::Ratio(
                a.divide(&rhs).map_err(|e| LangError::at(line, e.message))?,
            ))
        }
        (Value::Amount(a), Value::Ratio(b)) => {
            let lhs = Ratio::from_quantity(a);
            Ok(Value::Ratio(
                lhs.divide(&b).map_err(|e| LangError::at(line, e.message))?,
            ))
        }
        (Value::Difference(d), Value::Ratio(b)) => {
            let lhs = Ratio::from_quantity(d);
            Ok(Value::Ratio(
                lhs.divide(&b).map_err(|e| LangError::at(line, e.message))?,
            ))
        }
        (Value::Amount(a), Value::Amount(b)) => Ok(Value::Ratio(
            Ratio::between(a, b).map_err(|e| LangError::at(line, e.message))?,
        )),
        (Value::Difference(d), Value::Amount(b)) => Ok(Value::Ratio(
            Ratio::between(d, b).map_err(|e| LangError::at(line, e.message))?,
        )),
        (Value::Amount(a), Value::Difference(d)) => Ok(Value::Ratio(
            Ratio::between(a, d).map_err(|e| LangError::at(line, e.message))?,
        )),
        (Value::Difference(d1), Value::Difference(d2)) => Ok(Value::Ratio(
            Ratio::between(d1, d2).map_err(|e| LangError::at(line, e.message))?,
        )),
        (Value::Extension(a), Value::Extension(b)) => Ok(Value::Extension(
            a.divide(&b).map_err(|e| LangError::at(line, e.message))?,
        )),
        (Value::Extension(a), other) => {
            let b = lift_scalar_to_ext(&a, &other, line)?;
            Ok(Value::Extension(
                a.divide(&b).map_err(|e| LangError::at(line, e.message))?,
            ))
        }
        (other, Value::Extension(b)) => {
            let a = lift_scalar_to_ext(&b, &other, line)?;
            Ok(Value::Extension(
                a.divide(&b).map_err(|e| LangError::at(line, e.message))?,
            ))
        }
        (a, b) => Err(LangError::at(
            line,
            format!("Cannot form ratio ({a}) / ({b})."),
        )),
    }
}

pub(crate) fn apply_change(line: usize, change: Value, target: Value) -> LangResult<Value> {
    match (change, target) {
        (Value::Difference(diff), Value::Amount(amt)) => Ok(Value::Amount(
            amt.apply(&diff)
                .map_err(|e| LangError::at(line, e.message))?,
        )),
        (c, t) => Err(LangError::at(
            line,
            format!("`apply` expects a difference and an amount, but got ({c}) and ({t})."),
        )),
    }
}

pub(crate) fn apply_cancel(line: usize, factor: Value, ratio: Value) -> LangResult<Value> {
    match (factor, ratio) {
        (Value::Amount(amt), Value::Ratio(r)) => Ok(Value::Ratio(
            r.cancel(&amt).map_err(|e| LangError::at(line, e.message))?,
        )),
        (f, r) => Err(LangError::at(
            line,
            format!(
                "`cancel` expects a positive amount and a ratio, but got {} ({f}) and {} ({r}).",
                f.kind_name(),
                r.kind_name(),
            ),
        )),
    }
}

fn scalar_value_to_bare_ratio(val: &Value) -> Option<Ratio> {
    match val {
        Value::Amount(a) => {
            let c = as_bare_count(a)?;
            Ratio::new(SignedCount::from_count(c), 1i64).ok()
        }
        Value::Difference(d) => {
            let s = as_bare_signed(d)?;
            Ratio::new(s, 1i64).ok()
        }
        Value::Ratio(r) if r.is_dimensionless() => Some(r.clone()),
        _ => None,
    }
}

fn lift_scalar_to_ext(ext: &AlgebraicExt, val: &Value, line: usize) -> LangResult<AlgebraicExt> {
    let Some(r) = scalar_value_to_bare_ratio(val) else {
        return Err(LangError::at(
            line,
            format!(
                "Cannot combine algebraic extension \"{}^2 = {}\" with ({val}); only bare numbers or dimensionless ratios combine with algebraic extensions.",
                ext.symbol(),
                ext.square_law_display(),
            ),
        ));
    };
    ext.lift_ratio(r)
        .map_err(|e| LangError::at(line, e.message))
}

fn eval_prop_of(line: usize, prop: &str, val: Value) -> LangResult<Value> {
    match (prop, val) {
        ("count", Value::List(items)) => Ok(Value::Amount(Amount::bare(Count::from(items.len())))),
        ("indices", Value::List(items)) => {
            let mut out = Vec::with_capacity(items.len());
            for i in 0..items.len() {
                out.push(Value::Amount(Amount::bare(Count::from(i))));
            }
            Ok(Value::List(Rc::new(out)))
        }
        ("sum", Value::List(items)) => {
            let mut iter = items.iter();
            let Some(first) = iter.next() else {
                return Err(LangError::at(
                    line,
                    "Cannot take `sum of []` (empty list has no grain or type).",
                ));
            };
            let mut acc = first.clone();
            for item in iter {
                acc = apply_add(line, acc, item.clone())?;
            }
            Ok(acc)
        }
        ("steps", Value::Measurement(m)) => Ok(Value::Difference(Difference::of(
            m.steps().clone(),
            Unit::bare(),
        ))),
        ("remainder", Value::Measurement(m)) => Ok(Value::Amount(m.remainder().clone())),
        ("base", Value::Extension(e)) => Ok(Value::Ratio(e.base().clone())),
        (sym, Value::Extension(e)) if e.symbol() == sym => Ok(Value::Ratio(e.coeff().clone())),
        (p, v) => Err(LangError::at(
            line,
            format!(
                "Cannot read `{p} of` on {} ({v}). If applying `{p} of` to a compound expression, wrap it in parentheses (for example `sum of (0 to 4)` or `steps of (measure 47mm by 10mm)`).",
                v.kind_name()
            ),
        )),
    }
}

pub(crate) fn kind_mismatch_hint(left: &Value, right: &Value) -> String {
    match (left, right) {
        (Value::Extension(e), _) | (_, Value::Extension(e)) => format!(
            " Compare against an extension value in `{}` (for example `... + 0 * {}`), or inspect `base of` / `{} of`.",
            e.symbol(),
            e.symbol(),
            e.symbol(),
        ),
        (Value::Difference(_), Value::Amount(a)) | (Value::Amount(a), Value::Difference(_)) => {
            let a_hint = fmt_amount_as_diff_hint(a);
            format!(" Write `{a_hint}` for a signed Difference comparison.")
        }
        (Value::Ratio(_), Value::Amount(a)) | (Value::Amount(a), Value::Ratio(_)) => {
            if a.single_term().is_some() {
                format!(" Write `{a}/1` for an exact Ratio comparison.")
            } else {
                format!(" Write `({a})/1` for an exact Ratio comparison.")
            }
        }
        (Value::Ratio(_), Value::Difference(d)) | (Value::Difference(d), Value::Ratio(_)) => {
            if d.single_term().is_some() {
                format!(" Write `{d}/1` for an exact Ratio comparison.")
            } else {
                format!(" Write `({d})/1` for an exact Ratio comparison.")
            }
        }
        _ => String::new(),
    }
}

pub(crate) fn values_equal(line: usize, op: &str, left: &Value, right: &Value) -> LangResult<bool> {
    if core::mem::discriminant(left) != core::mem::discriminant(right) {
        let hint = kind_mismatch_hint(left, right);
        return Err(LangError::at(
            line,
            format!(
                "Cannot compare {} ({left}) with {} ({right}) using '{op}'.{hint}",
                left.kind_name(),
                right.kind_name(),
            ),
        ));
    }
    match (left, right) {
        (Value::Extension(a), Value::Extension(b)) => {
            if a.symbol() != b.symbol() || a.square_law() != b.square_law() {
                return Err(LangError::at(
                    line,
                    format!(
                        "Cannot compare values from different algebraic extensions: \"{}^2 = {}\" and \"{}^2 = {}\".",
                        a.symbol(),
                        a.square_law_display(),
                        b.symbol(),
                        b.square_law_display(),
                    ),
                ));
            }
            Ok(a == b)
        }
        (Value::List(a), Value::List(b)) => {
            if a.len() != b.len() {
                return Ok(false);
            }
            let mut all_equal = true;
            for (x, y) in a.iter().zip(b.iter()) {
                if !values_equal(line, op, x, y)? {
                    all_equal = false;
                }
            }
            Ok(all_equal)
        }
        _ => Ok(left == right),
    }
}

pub(crate) fn compare_values(line: usize, left: &Value, right: &Value) -> LangResult<Ordering> {
    match (left, right) {
        (Value::Amount(a), Value::Amount(b)) => {
            if !a.terms().keys().eq(b.terms().keys()) {
                return Err(LangError::at(
                    line,
                    format!(
                        "Cannot order amounts ({a}) and ({b}) because they have incompatible grains."
                    ),
                ));
            }
            let diff = a.difference(b);
            match diff.direction() {
                Some(Direction::Down) => Ok(Ordering::Less),
                Some(Direction::Same) => Ok(Ordering::Equal),
                Some(Direction::Up) => Ok(Ordering::Greater),
                None => Err(LangError::at(
                    line,
                    format!(
                        "Cannot order amounts ({a}) and ({b}) because their grains move in opposing directions."
                    ),
                )),
            }
        }
        (Value::Difference(a), Value::Difference(b)) => {
            if !a.terms().keys().eq(b.terms().keys()) {
                return Err(LangError::at(
                    line,
                    format!(
                        "Cannot order differences ({a}) and ({b}) because they have incompatible grains."
                    ),
                ));
            }
            let diff = a.sub(b);
            match diff.direction() {
                Some(Direction::Down) => Ok(Ordering::Less),
                Some(Direction::Same) => Ok(Ordering::Equal),
                Some(Direction::Up) => Ok(Ordering::Greater),
                None => Err(LangError::at(
                    line,
                    format!(
                        "Cannot order differences ({a}) and ({b}) because their grains move in opposing directions."
                    ),
                )),
            }
        }
        (Value::Ratio(a), Value::Ratio(b)) => match a
            .compare_proportion(b)
            .map_err(|e| LangError::at(line, e.message))?
        {
            Some(Direction::Down) => Ok(Ordering::Less),
            Some(Direction::Same) => Ok(Ordering::Equal),
            Some(Direction::Up) => Ok(Ordering::Greater),
            None => Err(LangError::at(
                line,
                format!(
                    "Cannot order ratios ({a}) and ({b}) because their unit terms move in opposing directions."
                ),
            )),
        },
        (Value::Amount(a), Value::Difference(d)) | (Value::Difference(d), Value::Amount(a)) => {
            let a_hint = fmt_amount_as_diff_hint(a);
            Err(LangError::at(
                line,
                format!(
                    "Cannot order non-negative Amount ({a}) against signed Difference ({d}). Write `{a_hint}` for a signed Difference comparison."
                ),
            ))
        }
        (a, b) => {
            let hint = kind_mismatch_hint(a, b);
            Err(LangError::at(
                line,
                format!(
                    "Cannot order {} ({a}) and {} ({b}).{hint}",
                    a.kind_name(),
                    b.kind_name(),
                ),
            ))
        }
    }
}

pub(crate) fn build_grained_unit(line: usize, factors: &[(String, u32)]) -> LangResult<Unit> {
    if factors.is_empty() {
        return Err(LangError::at(
            line,
            "Grained literal must contain at least one unit factor.",
        ));
    }
    let mut unit = Unit::bare();
    for (name, exp) in factors {
        if *exp == 0 {
            return Err(LangError::at(
                line,
                format!("Exponent on grain \"{name}\" must be at least 1."),
            ));
        }
        let single = Unit::of(name)
            .and_then(|u| u.pow(*exp))
            .map_err(|e| LangError::at(line, e.message))?;
        unit = unit
            .pair(&single)
            .map_err(|e| LangError::at(line, e.message))?;
    }
    Ok(unit)
}

pub(crate) fn format_traced_operand(val: &Value) -> String {
    let needs_parens = match val {
        Value::Amount(a) => a.terms().len() > 1,
        Value::Difference(_) | Value::Ratio(_) | Value::Extension(_) => true,
        _ => false,
    };
    if needs_parens {
        format!("({val})")
    } else {
        val.to_string()
    }
}

fn value_nesting_depth(val: &Value, memo: &mut BTreeMap<usize, usize>) -> usize {
    let Value::List(items) = val else {
        return 0;
    };
    let key = Rc::as_ptr(items) as usize;
    if let Some(&cached) = memo.get(&key) {
        return cached;
    }
    let mut max_child = 0usize;
    for item in items.iter() {
        let d = value_nesting_depth(item, memo);
        if d > max_child {
            max_child = d;
        }
    }
    let depth = max_child.saturating_add(1);
    memo.insert(key, depth);
    depth
}

pub(crate) fn make_list(line: usize, items: Vec<Value>) -> LangResult<Value> {
    let mut memo = BTreeMap::new();
    let mut max_child = 0usize;
    for item in &items {
        let d = value_nesting_depth(item, &mut memo);
        if d > max_child {
            max_child = d;
        }
    }
    if max_child.saturating_add(1) > MAX_VALUE_DEPTH {
        return Err(LangError::at(
            line,
            format!("List nesting depth exceeds the safety limit of {MAX_VALUE_DEPTH}."),
        ));
    }
    Ok(Value::List(Rc::new(items)))
}

pub(crate) fn as_bare_count(amount: &Amount) -> Option<Count> {
    let (unit, count) = amount.single_term()?;
    if unit.is_bare() {
        Some(count.clone())
    } else {
        None
    }
}

pub(crate) fn as_bare_signed(diff: &Difference) -> Option<SignedCount> {
    let (unit, count) = diff.single_term()?;
    if unit.is_bare() {
        Some(count.clone())
    } else {
        None
    }
}
