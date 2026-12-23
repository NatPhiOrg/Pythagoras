//! Integration tests for `pythagoras-arith` (Layer 1 Grained Arithmetic).
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::collections::BTreeMap;

use pythagoras_arith::{
    grained_arithmetic_space, measure_amount, measure_difference, repeat, Amount,
    ArithErrorCategory, Count, Difference, Direction, GrainTable, RateUnit, Ratio, SignedCount,
    Unit,
};
use pythagoras_core::{verify_proof, Expression, Fact, ProofScript, Step};

#[test]
fn width_free_counts_handle_large_exact_integers_and_reject_decimals() {
    // 50! is 215 bits (~3.04 x 10^64), well past u128's 128-bit ceiling.
    let mut f50 = Count::one();
    for k in 2u64..=50 {
        f50 = f50.mul(&Count::from(k));
    }
    let expected = "30414093201713378043612608166064768844377641568960512000000000000";
    assert_eq!(f50.to_string(), expected);
    assert_eq!(Count::parse_base10(expected).unwrap(), f50);

    // Multi-limb exact division: 50! / 49! == 50 with remainder 0.
    let mut f49 = Count::one();
    for k in 2u64..=49 {
        f49 = f49.mul(&Count::from(k));
    }
    let (q, r) = f50.div_rem(&f49).unwrap();
    assert_eq!(q, Count::from(50u64));
    assert!(r.is_zero());

    // Multi-limb binary long division with non-zero remainder.
    let dividend = f50.add(&Count::from(12345u64));
    let (q2, r2) = dividend.div_rem(&f49).unwrap();
    assert_eq!(q2, Count::from(50u64));
    assert_eq!(r2, Count::from(12345u64));

    // Exact gcd works cleanly across large numbers.
    let trillion = Count::from(1_000_000_000_000u64);
    assert_eq!(Count::gcd(&f50, &trillion), trillion);
    assert_eq!(Count::gcd(&Count::from(48u64), &Count::from(18u64)), Count::from(6u64));

    // Decimal fractions are strictly rejected.
    assert_eq!(Count::parse_base10("4.7").unwrap_err().category, ArithErrorCategory::ParseError);
    assert_eq!(
        SignedCount::parse_base10("-0.5").unwrap_err().category,
        ArithErrorCategory::ParseError
    );

    // Canonical zero: no -0.
    assert_eq!(SignedCount::parse_base10("-0").unwrap(), SignedCount::zero());
    assert_eq!(SignedCount::zero().negate(), SignedCount::zero());
}

#[test]
fn amounts_differences_and_directions_keep_grains_distinct() {
    let a = Unit::single("a").unwrap();
    let b = Unit::single("b").unwrap();

    // Same grain combines directly: 3 a + 4 a = 7 a.
    let three_a = Amount::grain(3u64, "a").unwrap();
    let four_a = Amount::grain(4u64, "a").unwrap();
    let five_a = Amount::grain(5u64, "a").unwrap();
    let seven_a = three_a.add(&four_a);
    assert_eq!(seven_a.to_string(), "7 a");

    // Different grains stay distinct: 1 a + 1 b = 1 a + 1 b.
    let one_a = Amount::grain(1u64, "a").unwrap();
    let one_b = Amount::grain(1u64, "b").unwrap();
    let mixed = one_a.add(&one_b);
    assert_eq!(mixed.to_string(), "1 a + 1 b");
    assert_eq!(mixed.count_of(&a), Count::one());
    assert_eq!(mixed.count_of(&b), Count::one());

    // Directed difference on one grain gives exact amount + direction automatically.
    let up = five_a.difference(&four_a);
    assert_eq!(up.to_string(), "+1 a");
    assert_eq!(up.direction(), Some(Direction::Up));

    let down = four_a.difference(&five_a);
    assert_eq!(down.to_string(), "-1 a");
    assert_eq!(down.direction(), Some(Direction::Down));

    let same = four_a.difference(&four_a);
    assert_eq!(same.to_string(), "0");
    assert_eq!(same.direction(), Some(Direction::Same));

    // Directed difference across different grains stays lossless: 1 b - 1 a = -1 a + 1 b.
    let cross = one_b.difference(&one_a);
    assert_eq!(cross.to_string(), "-1 a + 1 b");
    assert_eq!(cross.direction(), None);
    assert_eq!(cross.direction_of(&a), Direction::Down);
    assert_eq!(cross.direction_of(&b), Direction::Up);

    // Applying a difference to an amount succeeds when non-negative, fails cleanly otherwise.
    assert_eq!(five_a.apply(&down).unwrap(), four_a);
    let too_far = Difference::grain(-6i64, "a").unwrap();
    let err = five_a.apply(&too_far).unwrap_err();
    assert_eq!(err.category, ArithErrorCategory::NegativeAmount);
    assert!(err.to_string().contains("below zero"));
}

#[test]
fn scaling_and_pairing_produce_expected_units() {
    let four_px = Amount::grain(4u64, "px").unwrap();
    let three_px = Amount::grain(3u64, "px").unwrap();
    let four_tick = Amount::grain(4u64, "tick").unwrap();

    // Scaling preserves the grain: 3 * 4 px = 12 px.
    assert_eq!(four_px.scale(&Count::from(3u64)).to_string(), "12 px");

    // Pairing multiplies grains: 3 px paired with 4 px = 12 px^2.
    let area = three_px.pair(&four_px).unwrap();
    assert_eq!(area.to_string(), "12 px^2");

    // Pairing distinct grains: 3 px paired with 4 tick = 12 px·tick.
    let px_tick = three_px.pair(&four_tick).unwrap();
    assert_eq!(px_tick.to_string(), "12 px·tick");
}

#[test]
fn grain_table_resolves_convertible_units_to_shared_base_grain() {
    let mut table = GrainTable::new();
    table.add_base("px").unwrap();
    table.add_derived("mm", 1_000u64, "px").unwrap();
    table.add_derived("cm", 10u64, "mm").unwrap();

    // 1 cm and 10 mm are literally the exact same base quantity: 10000 px.
    let one_cm = Amount::grain(1u64, "cm").unwrap();
    let ten_mm = Amount::grain(10u64, "mm").unwrap();
    assert_eq!(table.resolve_amount(&one_cm).unwrap(), table.resolve_amount(&ten_mm).unwrap());
    assert_eq!(table.resolve_amount(&one_cm).unwrap().to_string(), "10000 px");

    // Combining 1 cm + 5 mm resolves cleanly to 15000 px.
    let combined = one_cm.add(&Amount::grain(5u64, "mm").unwrap());
    assert_eq!(table.resolve_amount(&combined).unwrap().to_string(), "15000 px");

    // Compound unit conversion: 1 cm^2 resolves to 100,000,000 px^2.
    let one_cm2 = one_cm.pair(&one_cm).unwrap();
    assert_eq!(table.resolve_amount(&one_cm2).unwrap().to_string(), "100000000 px^2");

    // Expressing back in a coarser unit keeps the exact base remainder.
    let raw = Amount::grain(10_500u64, "px").unwrap();
    let (whole_mm, rem_px) = table.express_in(&raw, "mm").unwrap();
    assert_eq!(whole_mm, Count::from(10u64));
    assert_eq!(rem_px.to_string(), "500 px");

    // Zero scale factor, undeclared parents, and unit typos are rejected cleanly.
    assert_eq!(
        table.add_derived("bad", 0u64, "px").unwrap_err().category,
        ArithErrorCategory::InvalidConversion
    );
    assert_eq!(
        table.add_derived("km", 1_000u64, "m").unwrap_err().category,
        ArithErrorCategory::NotDeclared
    );
    let typo_amount = Amount::grain(5u64, "mn").unwrap();
    let typo_err = table.resolve_amount(&typo_amount).unwrap_err();
    assert_eq!(typo_err.category, ArithErrorCategory::NotDeclared);
    assert!(typo_err.to_string().contains("\"mn\""));
}

#[test]
fn exact_measurement_obeys_euclidean_division_and_resolution_invariance() {
    let mut table = GrainTable::new();
    table.add_base("px").unwrap();
    table.add_derived("mm", 1_000u64, "px").unwrap();
    table.add_derived("cm", 10u64, "mm").unwrap();

    // Positive: 47 mm measured by 10 mm -> 4 steps, 7 mm leftover.
    let m_pos = measure_amount(
        &Amount::grain(47u64, "mm").unwrap(),
        &Amount::grain(10u64, "mm").unwrap(),
    )
    .unwrap();
    assert_eq!(m_pos.steps(), &SignedCount::from(4i64));
    assert_eq!(m_pos.remainder().to_string(), "7 mm");
    assert_eq!(m_pos.reconstruct(), Difference::grain(47i64, "mm").unwrap());

    // Negative: -47 mm measured by 10 mm -> -5 steps underneath, +3 mm leftover.
    let m_neg = measure_difference(
        &Difference::grain(-47i64, "mm").unwrap(),
        &Amount::grain(10u64, "mm").unwrap(),
    )
    .unwrap();
    assert_eq!(m_neg.steps(), &SignedCount::from(-5i64));
    assert_eq!(m_neg.remainder().to_string(), "3 mm");
    assert_eq!(m_neg.reconstruct(), Difference::grain(-47i64, "mm").unwrap());

    // Resolution invariance: 47 cm / 10 cm, 470 mm / 100 mm, and 470000 px / 100000 px
    // all yield the exact same step count (4) and exact scaled remainders.
    let m_cm = measure_amount(
        &Amount::grain(47u64, "cm").unwrap(),
        &Amount::grain(10u64, "cm").unwrap(),
    )
    .unwrap();
    let m_mm = measure_amount(
        &Amount::grain(470u64, "mm").unwrap(),
        &Amount::grain(100u64, "mm").unwrap(),
    )
    .unwrap();
    let m_px = measure_amount(
        &table.resolve_amount(&Amount::grain(47u64, "cm").unwrap()).unwrap(),
        &table.resolve_amount(&Amount::grain(10u64, "cm").unwrap()).unwrap(),
    )
    .unwrap();
    assert_eq!(m_cm.steps(), m_mm.steps());
    assert_eq!(m_cm.steps(), m_px.steps());
    assert_eq!(
        table.resolve_amount(m_cm.remainder()).unwrap(),
        table.resolve_amount(m_mm.remainder()).unwrap()
    );
    assert_eq!(table.resolve_amount(m_cm.remainder()).unwrap(), *m_px.remainder());

    // Mismatched grains and zero step fail cleanly.
    let mismatch = measure_amount(
        &Amount::grain(47u64, "mm").unwrap(),
        &Amount::grain(10u64, "tick").unwrap(),
    )
    .unwrap_err();
    assert_eq!(mismatch.category, ArithErrorCategory::GrainMismatch);

    let div0 = measure_amount(&Amount::grain(47u64, "mm").unwrap(), &Amount::zero()).unwrap_err();
    assert_eq!(div0.category, ArithErrorCategory::DivisionByZero);
}

#[test]
fn unreduced_ratios_preserve_resolution_and_support_rate_units() {
    // 20/40 stays 20/40 (zero silent gcd reduction).
    let twenty_fortieths = Ratio::from_amounts(
        &Amount::grain(20u64, "mm").unwrap(),
        &Amount::grain(40u64, "mm").unwrap(),
    )
    .unwrap();
    let one_half = Ratio::new(1i64, 2u64).unwrap();

    assert_eq!(twenty_fortieths.to_string(), "20/40");
    assert_ne!(twenty_fortieths, one_half);
    assert!(twenty_fortieths.same_proportion(&one_half).unwrap());

    // Opt-in simplify() explicitly reports the dropped scale factor (20).
    let (reduced, dropped) = twenty_fortieths.simplify();
    assert_eq!(reduced, one_half);
    assert_eq!(dropped, Count::from(20u64));

    // Adding matching denominators preserves resolution cleanly (1/10 + 2/10 = 3/10).
    let a = Ratio::new(1i64, 10u64).unwrap();
    let b = Ratio::new(2i64, 10u64).unwrap();
    assert_eq!(a.add(&b).unwrap().to_string(), "3/10");

    // Compound rate units: 47 px / 10 tick = 47/10 px/tick.
    let speed = Ratio::from_amounts(
        &Amount::grain(47u64, "px").unwrap(),
        &Amount::grain(10u64, "tick").unwrap(),
    )
    .unwrap();
    assert_eq!(speed.to_string(), "47/10 px/tick");

    // Multiplying (47/10 px/tick) by (10 tick) cancels tick cleanly -> 470/10 px.
    let duration = Ratio::with_unit(10i64, 1u64, RateUnit::single("tick").unwrap()).unwrap();
    let distance = speed.mul(&duration).unwrap();
    assert_eq!(distance.to_string(), "470/10 px");
    let (clean_dist, factor) = distance.simplify();
    assert_eq!(clean_dist.to_string(), "47 px");
    assert_eq!(factor, Count::from(10u64));

    // Acceleration rate unit parsing & display.
    let accel_unit = RateUnit::parse("px/tick^2").unwrap();
    let accel = speed.divide(&duration).unwrap();
    assert_eq!(accel.unit(), &accel_unit);
    assert_eq!(accel.to_string(), "47/100 px/tick^2");

    // Bare zero over a bare denominator succeeds cleanly (0/10);
    // bare zero over a grained denominator fails cleanly rather than fabricating 1/px or 1/tick.
    let zero_bare = Ratio::from_amounts(&Amount::zero(), &Amount::bare(10u64)).unwrap();
    assert_eq!(zero_bare.to_string(), "0/10");
    let ambiguous_px =
        Ratio::from_amounts(&Amount::zero(), &Amount::grain(10u64, "px").unwrap()).unwrap_err();
    assert_eq!(ambiguous_px.category, ArithErrorCategory::GrainMismatch);
    assert!(ambiguous_px.to_string().contains("Ratio::with_unit"));
    let zero_speed = Ratio::with_unit(0i64, 10u64, RateUnit::parse("px/tick").unwrap()).unwrap();
    assert_eq!(zero_speed.add(&speed).unwrap().to_string(), "47/10 px/tick");

    // Comparing or adding ratios with different rate units fails cleanly.
    assert_eq!(
        speed.same_proportion(&one_half).unwrap_err().category,
        ArithErrorCategory::GrainMismatch
    );
    assert_eq!(
        speed.divide(&Ratio::new(0i64, 5u64).unwrap()).unwrap_err().category,
        ArithErrorCategory::DivisionByZero
    );
}

#[test]
fn bounded_repetition_runs_finite_steps_including_discrete_tick_evolution() {
    // Repeated addition matches scaling.
    let four_px = Amount::grain(4u64, "px").unwrap();
    let repeated = repeat(&Count::from(3u64), Amount::zero(), |acc| acc.add(&four_px));
    assert_eq!(repeated, four_px.scale(&Count::from(3u64)));

    // Discrete cellular-automaton blinker: pattern repeats every 2 ticks while time advances!
    #[derive(Debug, Clone, PartialEq, Eq)]
    struct Moment {
        tick: Amount,
        horizontal: bool,
    }

    let one_tick = Amount::grain(1u64, "tick").unwrap();
    let t0 = Moment { tick: Amount::zero(), horizontal: true };
    let t2 = repeat(&Count::from(2u64), t0.clone(), |m| Moment {
        tick: m.tick.add(&one_tick),
        horizontal: !m.horizontal,
    });

    // Same spatial pattern, distinct moments in time (+2 tick elapsed).
    assert_eq!(t2.horizontal, t0.horizontal);
    assert_ne!(t2, t0);
    assert_eq!(t2.tick.difference(&t0.tick).to_string(), "+2 tick");
}

#[test]
fn grained_arithmetic_space_verifies_explicit_laws_and_cancellation_in_layer_zero() {
    let mut space = grained_arithmetic_space().unwrap();
    space.add_symbol("x", "Amount").unwrap();
    space.add_symbol("3a", "Amount").unwrap();
    space.add_symbol("4a", "Amount").unwrap();

    let va = Expression::var("A");
    let zero = Expression::symbol("0");
    let one = Expression::symbol("1");
    let x = Expression::symbol("x");
    let three_a = Expression::symbol("3a");
    let four_a = Expression::symbol("4a");

    space
        .add_rule(
            "given",
            BTreeMap::new(),
            Expression::binary("+", x.clone(), three_a.clone()),
            Expression::binary("+", four_a.clone(), three_a.clone()),
        )
        .unwrap();

    // Prove A + 0 = 0 + A, cite 0 != 1, and cancel 3a from x + 3a = 4a + 3a to get x = 4a.
    let mut script = ProofScript::new("Verify zero identity, distinctness, and cancellation");
    script.add_var("A", "Amount").unwrap();

    let mut bind_a = BTreeMap::new();
    bind_a.insert("A".into(), va.clone());

    let s1 = script.push(Step::ByRule { rule: "zero_right".into(), bindings: bind_a.clone() });
    let s2 = script.push(Step::ByRule { rule: "zero_left".into(), bindings: bind_a });
    let s3 = script.push(Step::Flip(s2));
    let s4 = script.push(Step::Chain(s1, s3));
    let s5 = script.push(Step::ByDistinct {
        rule: "absence_not_presence".into(),
        bindings: BTreeMap::new(),
    });
    let s6 = script.push(Step::ByRule { rule: "given".into(), bindings: BTreeMap::new() });
    let mut bind_cancel = BTreeMap::new();
    bind_cancel.insert("A".into(), x.clone());
    bind_cancel.insert("B".into(), four_a.clone());
    bind_cancel.insert("C".into(), three_a);
    let s7 = script.push(Step::ByConditionalRule {
        rule: "cancel_add".into(),
        bindings: bind_cancel,
        because_of: vec![s6],
    });

    let verified = verify_proof(&space, &script).unwrap();
    assert!(!verified.has_contradiction());
    assert_eq!(
        verified.fact(s4),
        Some(&Fact::Equal {
            left: Expression::binary("+", va.clone(), zero.clone()),
            right: Expression::binary("+", zero.clone(), va),
            kind: "Amount".into(),
        })
    );
    assert_eq!(
        verified.fact(s5),
        Some(&Fact::Distinct { left: zero, right: one, kind: "Amount".into() })
    );
    assert_eq!(
        verified.fact(s7),
        Some(&Fact::Equal { left: x, right: four_a, kind: "Amount".into() })
    );
}

#[test]
fn arith_source_contains_zero_float_types() {
    let src_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for entry in std::fs::read_dir(&src_dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|s| s.to_str()) == Some("rs") {
            let text = std::fs::read_to_string(&path).unwrap();
            for line in text.lines() {
                let code = line.split("//").next().unwrap_or("");
                assert!(
                    !code.contains("f32") && !code.contains("f64"),
                    "Float type found in {}",
                    path.display()
                );
            }
        }
    }
}
