//! Built-in Layer 0 [`Space`] declarations provided to `.ptg` programs.
//!
//! Two built-in arithmetic spaces are provided:
//! - **`"Grained Arithmetic"`** (shorthand **`"GRA"`**): value equality on grained
//!   amounts (ignoring whether a zero-valued grain is recorded or absent: `1px = 1px + 0tick`,
//!   `A + 0 = A`, `0 * A = 0`, and unrestricted `A + C = B + C => A = B`).
//! - **`"Recorded Zero Arithmetic"`** (shorthand **`"RZA"`**): recorded-zero equality on
//!   grained amounts (every zero keeps its recorded unit: `1px != 1px + 0tick`, `0px != 0`,
//!   `A + (0 * A) = A`, and recorded-zero cancellation `A + C = B + C => A + (0 * C) = B + (0 * C)`).

use std::collections::BTreeMap;

use pythagoras_core::{Claim, CoreResult, Expression, Notation, Space};

/// Canonical name of the built-in value-equality grained arithmetic space.
pub const GRAINED_ARITHMETIC_NAME: &str = "Grained Arithmetic";

/// Reserved shorthand alias for [`GRAINED_ARITHMETIC_NAME`].
pub const GRAINED_ARITHMETIC_SHORT: &str = "GRA";

/// Canonical name of the built-in recorded-zero arithmetic space.
pub const RECORDED_ZERO_ARITHMETIC_NAME: &str = "Recorded Zero Arithmetic";

/// Reserved shorthand alias for [`RECORDED_ZERO_ARITHMETIC_NAME`].
pub const RECORDED_ZERO_ARITHMETIC_SHORT: &str = "RZA";

/// Resolve built-in space shorthand aliases (`"GRA"` / `"RZA"`) to their canonical names.
pub fn resolve_builtin_space_alias(name: &str) -> &str {
    match name {
        GRAINED_ARITHMETIC_SHORT => GRAINED_ARITHMETIC_NAME,
        RECORDED_ZERO_ARITHMETIC_SHORT => RECORDED_ZERO_ARITHMETIC_NAME,
        other => other,
    }
}

/// Returns `true` if `name` is one of the reserved built-in arithmetic space names or shorthands.
pub fn is_reserved_builtin_space_name(name: &str) -> bool {
    matches!(
        name,
        GRAINED_ARITHMETIC_NAME
            | GRAINED_ARITHMETIC_SHORT
            | RECORDED_ZERO_ARITHMETIC_NAME
            | RECORDED_ZERO_ARITHMETIC_SHORT
    )
}

fn kind_vars(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect()
}

fn add_shared_amount_rules(space: &mut Space) -> CoreResult<()> {
    let va = Expression::var("A");
    let vb = Expression::var("B");
    let vc = Expression::var("C");
    let zero = Expression::symbol("0");
    let one = Expression::symbol("1");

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
        "mul_grouping",
        kind_vars(&[("A", "Amount"), ("B", "Amount"), ("C", "Amount")]),
        Expression::binary(
            "*",
            Expression::binary("*", va.clone(), vb.clone()),
            vc.clone(),
        ),
        Expression::binary(
            "*",
            va.clone(),
            Expression::binary("*", vb.clone(), vc.clone()),
        ),
    )?;
    space.add_rule(
        "mul_order",
        kind_vars(&[("A", "Amount"), ("B", "Amount")]),
        Expression::binary("*", va.clone(), vb.clone()),
        Expression::binary("*", vb.clone(), va.clone()),
    )?;
    space.add_rule(
        "mul_one_right",
        kind_vars(&[("A", "Amount")]),
        Expression::binary("*", va.clone(), one.clone()),
        va.clone(),
    )?;
    space.add_rule(
        "mul_one_left",
        kind_vars(&[("A", "Amount")]),
        Expression::binary("*", one.clone(), va.clone()),
        va.clone(),
    )?;
    space.add_rule(
        "distrib_left",
        kind_vars(&[("A", "Amount"), ("B", "Amount"), ("C", "Amount")]),
        Expression::binary(
            "*",
            va.clone(),
            Expression::binary("+", vb.clone(), vc.clone()),
        ),
        Expression::binary(
            "+",
            Expression::binary("*", va.clone(), vb.clone()),
            Expression::binary("*", va.clone(), vc),
        ),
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
    Ok(())
}

/// Build the built-in Layer 0 [`Space`] for `"Grained Arithmetic"` (`"GRA"`).
///
/// Models value equality on grained amounts (ignoring recorded zero-valued grains):
/// grouping, order, multiplication laws, `A + 0 = A`, `0 + A = A`, `A * 0 = 0`,
/// `0 * A = 0`, `A - A = zero_diff`, unrestricted cancellation
/// (`if A + C = B + C, then A = B`), `no_cancel_to_zero`, and `0 != 1`.
pub fn grained_arithmetic_space() -> CoreResult<Space> {
    let mut space = Space::new(GRAINED_ARITHMETIC_NAME);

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
        "*",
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

    add_shared_amount_rules(&mut space)?;

    let va = Expression::var("A");
    let vb = Expression::var("B");
    let vc = Expression::var("C");
    let zero = Expression::symbol("0");
    let zero_diff = Expression::symbol("zero_diff");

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
        "mul_zero_right",
        kind_vars(&[("A", "Amount")]),
        Expression::binary("*", va.clone(), zero.clone()),
        zero.clone(),
    )?;
    space.add_rule(
        "mul_zero_left",
        kind_vars(&[("A", "Amount")]),
        Expression::binary("*", zero, va.clone()),
        Expression::symbol("0"),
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
        Claim::equal(va, vb),
    )?;

    Ok(space)
}

/// Build the built-in Layer 0 [`Space`] for `"Recorded Zero Arithmetic"` (`"RZA"`).
///
/// Models stored recorded-zero equality on grained amounts (`1px != 1px + 0tick`,
/// `0px != 0`): grouping, order, multiplication laws, local zero identity
/// `A + (0 * A) = A`, domain-zero propagation (`0 * (A + B) = (0 * A) + (0 * B)`,
/// `0 * (A * B) = (0 * A) * (0 * B)`), recorded-zero cancellation
/// (`if A + C = B + C, then A + (0 * C) = B + (0 * C)`), `no_cancel_to_zero`,
/// and `0 != 1`.
pub fn recorded_zero_arithmetic_space() -> CoreResult<Space> {
    let mut space = Space::new(RECORDED_ZERO_ARITHMETIC_NAME);

    space.add_kind("Amount")?;

    space.add_symbol("0", "Amount")?;
    space.add_symbol("1", "Amount")?;

    space.add_op(
        "+",
        vec!["Amount".into(), "Amount".into()],
        "Amount",
        Notation::Infix,
    )?;
    space.add_op(
        "*",
        vec!["Amount".into(), "Amount".into()],
        "Amount",
        Notation::Infix,
    )?;

    add_shared_amount_rules(&mut space)?;

    let va = Expression::var("A");
    let vb = Expression::var("B");
    let vc = Expression::var("C");
    let zero = Expression::symbol("0");

    space.add_rule(
        "zero_domain_id",
        kind_vars(&[("A", "Amount")]),
        Expression::binary(
            "+",
            va.clone(),
            Expression::binary("*", zero.clone(), va.clone()),
        ),
        va.clone(),
    )?;
    space.add_rule(
        "zero_domain_add",
        kind_vars(&[("A", "Amount"), ("B", "Amount")]),
        Expression::binary(
            "*",
            zero.clone(),
            Expression::binary("+", va.clone(), vb.clone()),
        ),
        Expression::binary(
            "+",
            Expression::binary("*", zero.clone(), va.clone()),
            Expression::binary("*", zero.clone(), vb.clone()),
        ),
    )?;
    space.add_rule(
        "zero_domain_mul",
        kind_vars(&[("A", "Amount"), ("B", "Amount")]),
        Expression::binary(
            "*",
            zero.clone(),
            Expression::binary("*", va.clone(), vb.clone()),
        ),
        Expression::binary(
            "*",
            Expression::binary("*", zero.clone(), va.clone()),
            Expression::binary("*", zero.clone(), vb.clone()),
        ),
    )?;
    space.add_if_then(
        "cancel_add",
        kind_vars(&[("A", "Amount"), ("B", "Amount"), ("C", "Amount")]),
        vec![Claim::equal(
            Expression::binary("+", va.clone(), vc.clone()),
            Expression::binary("+", vb.clone(), vc.clone()),
        )],
        Claim::equal(
            Expression::binary("+", va, Expression::binary("*", zero.clone(), vc.clone())),
            Expression::binary("+", vb, Expression::binary("*", zero, vc)),
        ),
    )?;

    Ok(space)
}
