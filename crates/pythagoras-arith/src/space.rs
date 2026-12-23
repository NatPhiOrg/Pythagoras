//! Explicit Layer 0 [`Space`] declaration for Grained Arithmetic.
//!
//! In Project Pythagoras, Layer 0 (`pythagoras-core`) assumes zero algebraic laws.
//! [`grained_arithmetic_space`] declares the practical default arithmetic space
//! explicitly—grouping, order, zero identity, self-difference, and `0 != 1`—so
//! Layer 0 proofs can reason over grained arithmetic with every assumption visible.

use std::collections::BTreeMap;

use pythagoras_core::{Claim, CoreResult, Expression, Notation, Space};

fn kind_vars(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs.iter().map(|(k, v)| ((*k).to_string(), (*v).to_string())).collect()
}

/// Build the explicitly declared Layer 0 [`Space`] for Grained Arithmetic.
///
/// Declares:
/// - Kinds: `Amount`, `Difference`, `Count`
/// - Symbols: `0` and `1` (`Amount`), `zero_diff` (`Difference`), `0_count` and `1_count` (`Count`)
/// - Operations: `+`, `-`, `scale`, `pair`
/// - Equality rules: `grouping`, `order`, `zero_right`, `zero_left`, `self_difference`
/// - Conditional rules: `cancel_add` (`if A + C = B + C, then A = B`)
/// - Distinctness rule: `absence_not_presence` (`0 != 1`)
pub fn grained_arithmetic_space() -> CoreResult<Space> {
    let mut space = Space::new("Grained Arithmetic");

    space.add_kind("Amount")?;
    space.add_kind("Difference")?;
    space.add_kind("Count")?;

    space.add_symbol("0", "Amount")?;
    space.add_symbol("1", "Amount")?;
    space.add_symbol("zero_diff", "Difference")?;
    space.add_symbol("0_count", "Count")?;
    space.add_symbol("1_count", "Count")?;

    space.add_op("+", vec!["Amount".into(), "Amount".into()], "Amount", Notation::Infix)?;
    space.add_op("-", vec!["Amount".into(), "Amount".into()], "Difference", Notation::Infix)?;
    space.add_op("scale", vec!["Count".into(), "Amount".into()], "Amount", Notation::Call)?;
    space.add_op("pair", vec!["Amount".into(), "Amount".into()], "Amount", Notation::Call)?;

    let va = Expression::var("A");
    let vb = Expression::var("B");
    let vc = Expression::var("C");
    let zero = Expression::symbol("0");
    let one = Expression::symbol("1");
    let zero_diff = Expression::symbol("zero_diff");

    space.add_rule(
        "grouping",
        kind_vars(&[("A", "Amount"), ("B", "Amount"), ("C", "Amount")]),
        Expression::binary("+", Expression::binary("+", va.clone(), vb.clone()), vc.clone()),
        Expression::binary("+", va.clone(), Expression::binary("+", vb.clone(), vc.clone())),
    )?;
    space.add_rule(
        "order",
        kind_vars(&[("A", "Amount"), ("B", "Amount")]),
        Expression::binary("+", va.clone(), vb.clone()),
        Expression::binary("+", vb.clone(), va.clone()),
    )?;
    space.add_rule(
        "zero_right",
        kind_vars(&[("A", "Amount")]),
        Expression::binary("+", va.clone(), zero.clone()),
        va.clone(),
    )?;
    space.add_rule(
        "zero_left",
        kind_vars(&[("A", "Amount")]),
        Expression::binary("+", zero.clone(), va.clone()),
        va.clone(),
    )?;
    space.add_rule(
        "self_difference",
        kind_vars(&[("A", "Amount")]),
        Expression::binary("-", va.clone(), va.clone()),
        zero_diff,
    )?;
    space.add_conditional_rule(
        "cancel_add",
        kind_vars(&[("A", "Amount"), ("B", "Amount"), ("C", "Amount")]),
        vec![Claim::equal(
            Expression::binary("+", va.clone(), vc.clone()),
            Expression::binary("+", vb.clone(), vc),
        )],
        Claim::equal(va, vb),
    )?;
    space.add_distinct("absence_not_presence", BTreeMap::new(), zero, one)?;

    Ok(space)
}
