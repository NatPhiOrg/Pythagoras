//! Explicit Layer 0 [`Space`] declaration for Grained Arithmetic.

use std::collections::BTreeMap;

use pythagoras_core::{Claim, CoreResult, Expression, Notation, Space};

fn kind_vars(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect()
}

/// Build the explicitly declared Layer 0 [`Space`] for Grained Arithmetic.
///
/// Declares kinds (`Amount`, `Difference`), operations (`+`, `-`, `pair`),
/// equality rules (`grouping`, `order`, `add_zero_right`, `add_zero_left`, `self_difference`),
/// conditional rules (`cancel_add`: `if A + C = B + C, then A = B`, and
/// `no_cancel_to_zero`: `if A + B = 0, then A = 0`), and distinctness
/// (`zero_isnt_one`: `0 != 1`).
pub fn grained_arithmetic_space() -> CoreResult<Space> {
    let mut space = Space::new("Grained Arithmetic");

    space.add_kind("Amount")?;
    space.add_kind("Difference")?;

    space.add_symbol("0", "Amount")?;
    space.add_symbol("1", "Amount")?;
    space.add_symbol("zero_diff", "Difference")?;

    space.add_op(
        "+",
        vec!["Amount".into(), "Amount".into()],
        "Amount",
        Notation::Infix,
    )?;
    space.add_op(
        "-",
        vec!["Amount".into(), "Amount".into()],
        "Difference",
        Notation::Infix,
    )?;
    space.add_op(
        "pair",
        vec!["Amount".into(), "Amount".into()],
        "Amount",
        Notation::Call,
    )?;

    let va = Expression::var("A");
    let vb = Expression::var("B");
    let vc = Expression::var("C");
    let zero = Expression::symbol("0");
    let one = Expression::symbol("1");
    let zero_diff = Expression::symbol("zero_diff");

    space.add_rule(
        "grouping",
        kind_vars(&[("A", "Amount"), ("B", "Amount"), ("C", "Amount")]),
        Expression::binary(
            "+",
            Expression::binary("+", va.clone(), vb.clone()),
            vc.clone(),
        ),
        Expression::binary(
            "+",
            va.clone(),
            Expression::binary("+", vb.clone(), vc.clone()),
        ),
    )?;
    space.add_rule(
        "order",
        kind_vars(&[("A", "Amount"), ("B", "Amount")]),
        Expression::binary("+", va.clone(), vb.clone()),
        Expression::binary("+", vb.clone(), va.clone()),
    )?;
    space.add_rule(
        "add_zero_right",
        kind_vars(&[("A", "Amount")]),
        Expression::binary("+", va.clone(), zero.clone()),
        va.clone(),
    )?;
    space.add_rule(
        "add_zero_left",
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
    space.add_if_then(
        "cancel_add",
        kind_vars(&[("A", "Amount"), ("B", "Amount"), ("C", "Amount")]),
        vec![Claim::equal(
            Expression::binary("+", va.clone(), vc.clone()),
            Expression::binary("+", vb.clone(), vc),
        )],
        Claim::equal(va.clone(), vb.clone()),
    )?;
    space.add_if_then(
        "no_cancel_to_zero",
        kind_vars(&[("A", "Amount"), ("B", "Amount")]),
        vec![Claim::equal(
            Expression::binary("+", va.clone(), vb),
            zero.clone(),
        )],
        Claim::equal(va, zero.clone()),
    )?;
    space.add_distinct("zero_isnt_one", BTreeMap::new(), zero, one)?;

    Ok(space)
}
