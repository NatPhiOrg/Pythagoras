//! Integration tests for `pythagoras-arith` (Layer 1 Grained Arithmetic).
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use pythagoras_arith::{
    measure, repeat, AlgebraicExt, Amount, ArithErrorCategory, Count, Difference, Direction,
    GrainTable, Ratio, SignedCount, Unit,
};

#[test]
fn width_free_counts_handle_large_exact_integers_and_reject_decimals() {
    let mut f50 = Count::one();
    for k in 2u64..=50 {
        f50 = f50.mul(&Count::from(k));
    }
    let expected = "30414093201713378043612608166064768844377641568960512000000000000";
    assert_eq!(f50.to_string(), expected);
    assert_eq!(Count::parse(expected).unwrap(), f50);

    let mut f49 = Count::one();
    for k in 2u64..=49 {
        f49 = f49.mul(&Count::from(k));
    }
    let (q, r) = f50.div_rem(&f49).unwrap();
    assert_eq!(q, Count::from(50u64));
    assert!(r.is_zero());

    let dividend = f50.add(&Count::from(12345u64));
    let (q2, r2) = dividend.div_rem(&f49).unwrap();
    assert_eq!(q2, Count::from(50u64));
    assert_eq!(r2, Count::from(12345u64));

    let trillion = Count::from(1_000_000_000_000u64);
    assert_eq!(Count::gcd(&f50, &trillion), trillion);
    assert_eq!(
        Count::gcd(&Count::from(48u64), &Count::from(18u64)),
        Count::from(6u64)
    );

    assert_eq!(
        Count::parse("4.7").unwrap_err().category,
        ArithErrorCategory::InvalidInput
    );
    assert_eq!(
        SignedCount::parse("-0.5").unwrap_err().category,
        ArithErrorCategory::InvalidInput
    );

    assert_eq!(SignedCount::parse("-0").unwrap(), SignedCount::zero());
    assert_eq!(SignedCount::zero().negate(), SignedCount::zero());
}

#[test]
fn amounts_differences_and_directions_keep_grains_distinct() {
    let a = Unit::of("a").unwrap();
    let b = Unit::of("b").unwrap();

    let three_a = Amount::grain(3u64, "a").unwrap();
    let four_a = Amount::grain(4u64, "a").unwrap();
    let five_a = Amount::grain(5u64, "a").unwrap();
    assert_eq!(three_a.add(&four_a).to_string(), "7a");

    let one_a = Amount::grain(1u64, "a").unwrap();
    let one_b = Amount::grain(1u64, "b").unwrap();
    let mixed = one_a.add(&one_b);
    assert_eq!(mixed.to_string(), "1a + 1b");
    assert_eq!(mixed.count_of(&a), Count::one());
    assert_eq!(mixed.count_of(&b), Count::one());

    let up = five_a.difference(&four_a);
    assert_eq!(up.to_string(), "+1a");
    assert_eq!(up.direction(), Some(Direction::Up));

    let down = four_a.difference(&five_a);
    assert_eq!(down.to_string(), "-1a");
    assert_eq!(down.direction(), Some(Direction::Down));

    let same = four_a.difference(&four_a);
    assert_eq!(same.to_string(), "+0a");
    assert_eq!(same.direction(), Some(Direction::Same));
    assert_eq!(Difference::zero().to_string(), "+0");
    assert_eq!(
        Difference::grain(0i64, "px")
            .unwrap()
            .add(&Difference::grain(2i64, "tick").unwrap())
            .to_string(),
        "+0px + 2tick"
    );
    assert_ne!(
        Difference::grain(0i64, "px")
            .unwrap()
            .add(&Difference::grain(2i64, "tick").unwrap())
            .to_string(),
        Amount::grain(0u64, "px")
            .unwrap()
            .add(&Amount::grain(2u64, "tick").unwrap())
            .to_string()
    );

    // Option A: every zero preserves its grain (including multi-grain zeros and sums).
    let zero_px = Amount::grain(0u64, "px").unwrap();
    let zero_tick = Amount::grain(0u64, "tick").unwrap();
    let five_tick = Amount::grain(5u64, "tick").unwrap();
    assert_eq!(zero_px.to_string(), "0px");
    assert_ne!(zero_px, Amount::zero());
    assert_ne!(zero_px, zero_tick);
    assert_eq!(zero_px.add(&zero_px), zero_px);
    assert_eq!(zero_px.add(&zero_tick).to_string(), "0px + 0tick");
    assert!(zero_px.same_value(&Amount::zero()));
    assert!(zero_px.same_value(&zero_tick));
    assert!(Amount::grain(1u64, "px")
        .unwrap()
        .same_value(&Amount::grain(1u64, "px").unwrap().add(&zero_tick)));
    assert!(!Amount::grain(1u64, "px")
        .unwrap()
        .same_value(&Amount::grain(1u64, "tick").unwrap()));
    assert_eq!(
        zero_px.add(&zero_px.add(&zero_tick)),
        zero_px.add(&zero_px).add(&zero_tick)
    );
    assert_eq!(zero_px.add(&five_tick).to_string(), "0px + 5tick");
    assert_eq!(
        zero_px.add(&five_tick).difference(&five_tick),
        Difference::from(&zero_px).add(&five_tick.difference(&five_tick))
    );
    assert_eq!(zero_px.pair(&zero_px).unwrap().to_string(), "0px^2");
    assert_eq!(
        Difference::grain(-3i64, "px")
            .unwrap()
            .pair(&Difference::grain(-3i64, "px").unwrap())
            .unwrap()
            .to_string(),
        "+9px^2"
    );
    assert_eq!(
        Difference::grain(-3i64, "px")
            .unwrap()
            .pair(&Difference::grain(4i64, "tick").unwrap())
            .unwrap()
            .to_string(),
        "-12px·tick"
    );

    // Componentwise Direction: all-up -> Up, all-down -> Down, opposing -> None.
    let both_up = Difference::grain(2i64, "a")
        .unwrap()
        .add(&Difference::grain(3i64, "b").unwrap());
    let both_down = Difference::grain(-2i64, "a")
        .unwrap()
        .add(&Difference::grain(-3i64, "b").unwrap());
    assert_eq!(both_up.direction(), Some(Direction::Up));
    assert_eq!(both_down.direction(), Some(Direction::Down));

    let cross = one_b.difference(&one_a);
    assert_eq!(cross.to_string(), "-1a + 1b");
    assert_eq!(cross.direction(), None);
    assert_eq!(cross.direction_of(&a), Direction::Down);
    assert_eq!(cross.direction_of(&b), Direction::Up);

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

    assert_eq!(four_px.scale(&Count::from(3u64)).to_string(), "12px");
    assert_eq!(three_px.pair(&four_px).unwrap().to_string(), "12px^2");
    assert_eq!(three_px.pair(&four_tick).unwrap().to_string(), "12px·tick");
}

#[test]
fn grain_table_resolves_convertible_units_and_catches_typos() {
    let mut table = GrainTable::new();
    table.add_base("px").unwrap();
    table.add_base("tick").unwrap();
    table.add_derived("mm", 1_000u64, "px").unwrap();
    table.add_derived("cm", 10u64, "mm").unwrap();

    // Quantities built through the table are immediately resolved to base grains.
    assert_eq!(
        table.amount(1u64, "cm").unwrap(),
        table.amount(10u64, "mm").unwrap()
    );
    assert_eq!(table.amount(1u64, "cm").unwrap().to_string(), "10000px");
    assert_eq!(
        table
            .amount(1u64, "cm")
            .unwrap()
            .apply(&table.difference(-1i64, "mm").unwrap())
            .unwrap(),
        table.amount(9u64, "mm").unwrap()
    );
    // Zero-count typos like table.amount(0, "mn") are caught immediately.
    assert_eq!(
        table.amount(0u64, "mn").unwrap_err().category,
        ArithErrorCategory::UnknownUnit
    );

    let one_cm = Amount::grain(1u64, "cm").unwrap();
    let ten_mm = Amount::grain(10u64, "mm").unwrap();
    assert_eq!(
        table.resolve_amount(&one_cm).unwrap(),
        table.resolve_amount(&ten_mm).unwrap()
    );
    assert_eq!(
        table.resolve_amount(&one_cm).unwrap().to_string(),
        "10000px"
    );

    let combined = one_cm.add(&Amount::grain(5u64, "mm").unwrap());
    assert_eq!(
        table.resolve_amount(&combined).unwrap().to_string(),
        "15000px"
    );

    let one_cm2 = one_cm.pair(&one_cm).unwrap();
    assert_eq!(
        table.resolve_amount(&one_cm2).unwrap().to_string(),
        "100000000px^2"
    );

    // Lock in the four GrainTable resolution laws across multi-grain and compound amounts:
    // R(A + B) = R(A) + R(B), R(A - B) = R(A) - R(B), R(A pair B) = R(A) pair R(B), R(R(A)) = R(A).
    let a = Amount::grain(2u64, "cm")
        .unwrap()
        .add(&Amount::grain(3u64, "mm").unwrap())
        .add(&Amount::grain(4u64, "tick").unwrap());
    let b = Amount::grain(1u64, "cm")
        .unwrap()
        .add(&Amount::grain(7u64, "mm").unwrap())
        .add(&Amount::grain(2u64, "tick").unwrap());
    let ra = table.resolve_amount(&a).unwrap();
    let rb = table.resolve_amount(&b).unwrap();
    assert_eq!(table.resolve_amount(&a.add(&b)).unwrap(), ra.add(&rb));
    assert_eq!(
        table.resolve_difference(&a.difference(&b)).unwrap(),
        ra.difference(&rb)
    );
    assert_eq!(
        table.resolve_amount(&a.pair(&b).unwrap()).unwrap(),
        ra.pair(&rb).unwrap()
    );
    assert_eq!(table.resolve_amount(&ra).unwrap(), ra);

    let raw = Amount::grain(10_500u64, "px").unwrap();
    let (whole_mm, rem_px) = table.express_in(&raw, "mm").unwrap();
    assert_eq!(whole_mm, Count::from(10u64));
    assert_eq!(rem_px.to_string(), "500px");

    assert_eq!(
        table.add_derived("bad", 0u64, "px").unwrap_err().category,
        ArithErrorCategory::InvalidInput
    );
    assert_eq!(
        table.add_derived("km", 1_000u64, "m").unwrap_err().category,
        ArithErrorCategory::UnknownUnit
    );
    let typo_err = table
        .resolve_amount(&Amount::grain(5u64, "mn").unwrap())
        .unwrap_err();
    assert_eq!(typo_err.category, ArithErrorCategory::UnknownUnit);
    assert!(typo_err.to_string().contains("\"mn\""));
}

#[test]
fn exact_measurement_obeys_euclidean_division_and_resolution_invariance() {
    let mut table = GrainTable::new();
    table.add_base("px").unwrap();
    table.add_derived("mm", 1_000u64, "px").unwrap();
    table.add_derived("cm", 10u64, "mm").unwrap();

    // Unified `measure` works on both Amount and Difference.
    let m_pos = measure(
        Amount::grain(47u64, "mm").unwrap(),
        &Amount::grain(10u64, "mm").unwrap(),
    )
    .unwrap();
    assert_eq!(m_pos.steps(), &SignedCount::from(4i64));
    assert_eq!(m_pos.remainder().to_string(), "7mm");
    assert_eq!(m_pos.reconstruct(), Difference::grain(47i64, "mm").unwrap());

    let m_neg = measure(
        Difference::grain(-47i64, "mm").unwrap(),
        &Amount::grain(10u64, "mm").unwrap(),
    )
    .unwrap();
    assert_eq!(m_neg.steps(), &SignedCount::from(-5i64));
    assert_eq!(m_neg.remainder().to_string(), "3mm");
    assert_eq!(
        m_neg.reconstruct(),
        Difference::grain(-47i64, "mm").unwrap()
    );

    // Resolution invariance across cm, mm, and px.
    let m_cm = measure(
        Amount::grain(47u64, "cm").unwrap(),
        &Amount::grain(10u64, "cm").unwrap(),
    )
    .unwrap();
    let m_mm = measure(
        Amount::grain(470u64, "mm").unwrap(),
        &Amount::grain(100u64, "mm").unwrap(),
    )
    .unwrap();
    let m_px = measure(
        table
            .resolve_amount(&Amount::grain(47u64, "cm").unwrap())
            .unwrap(),
        &table
            .resolve_amount(&Amount::grain(10u64, "cm").unwrap())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(m_cm.steps(), m_mm.steps());
    assert_eq!(m_cm.steps(), m_px.steps());
    assert_eq!(
        table.resolve_amount(m_cm.remainder()).unwrap(),
        table.resolve_amount(m_mm.remainder()).unwrap()
    );
    assert_eq!(
        table.resolve_amount(m_cm.remainder()).unwrap(),
        *m_px.remainder()
    );

    let mismatch = measure(
        Amount::grain(47u64, "mm").unwrap(),
        &Amount::grain(10u64, "tick").unwrap(),
    )
    .unwrap_err();
    assert_eq!(mismatch.category, ArithErrorCategory::GrainMismatch);

    let div0 = measure(Amount::grain(47u64, "mm").unwrap(), &Amount::zero()).unwrap_err();
    assert_eq!(div0.category, ArithErrorCategory::DivisionByZero);
}

#[test]
fn unreduced_ratios_preserve_resolution_and_rates_using_one_unit_type() {
    // Grained ratios NEVER cancel matching units: mm/mm stays mm/mm, distinct from bare and tick/tick.
    let twenty_fortieths_mm = Ratio::between(
        Amount::grain(20u64, "mm").unwrap(),
        Amount::grain(40u64, "mm").unwrap(),
    )
    .unwrap();
    let one_half_mm = Ratio::between(
        Amount::grain(1u64, "mm").unwrap(),
        Amount::grain(2u64, "mm").unwrap(),
    )
    .unwrap();
    let twenty_fortieths_tick = Ratio::between(
        Amount::grain(20u64, "tick").unwrap(),
        Amount::grain(40u64, "tick").unwrap(),
    )
    .unwrap();
    let one_half = Ratio::new(1i64, 2u64).unwrap();

    assert_eq!(twenty_fortieths_mm.to_string(), "20mm/40mm");
    assert_ne!(twenty_fortieths_mm, one_half_mm);
    assert_ne!(twenty_fortieths_mm, twenty_fortieths_tick);
    assert_ne!(twenty_fortieths_mm, one_half);
    assert!(twenty_fortieths_mm.same_proportion(&one_half_mm).unwrap());
    assert_eq!(
        twenty_fortieths_mm
            .same_proportion(&twenty_fortieths_tick)
            .unwrap_err()
            .category,
        ArithErrorCategory::GrainMismatch
    );
    assert_eq!(
        twenty_fortieths_mm
            .same_proportion(&one_half)
            .unwrap_err()
            .category,
        ArithErrorCategory::GrainMismatch
    );

    let (reduced, dropped) = twenty_fortieths_mm.simplify();
    assert_eq!(reduced, one_half_mm);
    assert_eq!(reduced.to_string(), "1mm/2mm");
    assert_eq!(dropped, Count::from(20u64));

    // Bare ratios work directly when you don't want units.
    let bare_20_40 = Ratio::new(20i64, 40u64).unwrap();
    assert_eq!(bare_20_40.to_string(), "20/40");
    assert!(bare_20_40.same_proportion(&one_half).unwrap());
    assert_eq!(bare_20_40.simplify().0, one_half);

    // Matching denominators stay uninflated: 1/10 + 2/10 = 3/10.
    let a = Ratio::new(1i64, 10u64).unwrap();
    let b = Ratio::new(2i64, 10u64).unwrap();
    assert_eq!(a.add(&b).to_string(), "3/10");

    // Compound rates use ordinary Unit pairs and preserve every unit without cancellation.
    let px = Unit::of("px").unwrap();
    let tick = Unit::of("tick").unwrap();
    let speed = Ratio::between(
        Amount::grain(47u64, "px").unwrap(),
        Amount::grain(10u64, "tick").unwrap(),
    )
    .unwrap();
    assert_eq!(speed.to_string(), "47px/10tick");

    let duration = Ratio::rate(10i64, 1u64, tick.clone(), Unit::bare()).unwrap();
    let distance = speed.mul(&duration).unwrap();
    assert_eq!(distance.to_string(), "470px·tick/10tick");
    let (clean_dist, factor) = distance.simplify();
    assert_eq!(clean_dist.to_string(), "47px·tick/1tick");
    assert_eq!(factor, Count::from(10u64));

    // Explicit `cancel`: partial numeric, unit-only, combined, and opt-in bare extraction.
    assert_eq!(
        distance
            .cancel(&Amount::grain(1u64, "tick").unwrap())
            .unwrap()
            .to_string(),
        "470px/10"
    );
    assert_eq!(
        distance.cancel(&Amount::bare(10u64)).unwrap().to_string(),
        "47px·tick/1tick"
    );
    assert_eq!(
        distance
            .cancel(&Amount::grain(10u64, "tick").unwrap())
            .unwrap()
            .to_string(),
        "47px/1"
    );
    assert_eq!(
        twenty_fortieths_mm
            .cancel(&Amount::bare(10u64))
            .unwrap()
            .to_string(),
        "2mm/4mm"
    );
    assert_eq!(
        twenty_fortieths_mm
            .cancel(&Amount::grain(1u64, "mm").unwrap())
            .unwrap()
            .to_string(),
        "20/40"
    );
    assert_eq!(
        twenty_fortieths_mm
            .cancel(&Amount::grain(20u64, "mm").unwrap())
            .unwrap()
            .to_string(),
        "1/2"
    );
    assert_eq!(
        bare_20_40.cancel(&Amount::bare(3u64)).unwrap_err().category,
        ArithErrorCategory::InvalidInput
    );
    assert_eq!(
        speed
            .cancel(&Amount::grain(1u64, "tick").unwrap())
            .unwrap_err()
            .category,
        ArithErrorCategory::GrainMismatch
    );

    let accel = speed.divide(&duration).unwrap();
    assert_eq!(accel.to_string(), "47px/100tick^2");

    // Typed zeros carry their exact units directly through Ratio::between (never cancelled).
    let zero_px_speed = Ratio::between(
        Amount::grain(0u64, "px").unwrap(),
        Amount::grain(10u64, "tick").unwrap(),
    )
    .unwrap();
    assert_eq!(zero_px_speed.to_string(), "0px/10tick");
    assert_eq!(zero_px_speed.add(&speed).to_string(), "47px/10tick");
    let horiz_spread = Ratio::between(
        Amount::of(0u64, px.pow(2).unwrap()),
        Amount::of(9u64, px.pow(2).unwrap()),
    )
    .unwrap();
    assert_eq!(horiz_spread.to_string(), "0px^2/9px^2");
    let multi_zero = Amount::grain(0u64, "px")
        .unwrap()
        .add(&Amount::grain(0u64, "tick").unwrap());
    // Multi-grain numerator divides cleanly by a single-grain denominator,
    // while dividing by a multi-grain denominator is still rejected cleanly.
    assert_eq!(
        Ratio::between(multi_zero.clone(), Amount::grain(10u64, "tick").unwrap())
            .unwrap()
            .to_string(),
        "0px/10tick + 0tick/10tick"
    );
    let multi_nonzero = Amount::grain(1u64, "px")
        .unwrap()
        .add(&Amount::grain(1u64, "tick").unwrap());
    assert_eq!(
        Ratio::between(Amount::grain(10u64, "tick").unwrap(), multi_nonzero)
            .unwrap_err()
            .category,
        ArithErrorCategory::InvalidInput
    );
    // Dimensionless and bare-numerator unit-mismatch errors never fabricate `1/y`.
    let dim_err = Ratio::new(1i64, 2i64)
        .unwrap()
        .compare_proportion(&Ratio::rate(1i64, 1i64, px.clone(), Unit::bare()).unwrap())
        .unwrap_err();
    assert!(dim_err.to_string().contains("\"dimensionless\""));

    let per_y = Ratio::between(Amount::bare(42u64), Amount::grain(3u64, "y").unwrap()).unwrap();
    assert_eq!(per_y.to_string(), "42/3y");
    assert_eq!(per_y.simplify().0.to_string(), "14/1y");
    let per_y_err = per_y
        .compare_proportion(&Ratio::new(1i64, 2i64).unwrap())
        .unwrap_err();
    assert!(per_y_err.to_string().contains("\"per y\""));
    assert!(!per_y_err.to_string().contains("1/y"));
    let compound_den = Ratio::between(
        Amount::bare(1u64),
        Amount::grain(2u64, "px")
            .unwrap()
            .pair(&Amount::grain(3u64, "tick").unwrap())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(compound_den.to_string(), "1/(6px·tick)");

    // Multi-term ratios keep distinct unit pairs and plain quantities separate until `combine`.
    let mixed_ratio = Ratio::new(1i64, 5i64)
        .unwrap()
        .add(&Ratio::from_quantity(Amount::bare(11u64)))
        .add(&Ratio::from_quantity(Amount::grain(1u64, "a2b").unwrap()))
        .add(&Ratio::from_quantity(Amount::grain(33u64, "f").unwrap()));
    assert_eq!(mixed_ratio.to_string(), "11 + 1/5 + 1a2b + 33f");
    assert_eq!(mixed_ratio.combine().to_string(), "56/5 + 1a2b + 33f");
    assert_eq!(mixed_ratio.direction(), Some(Direction::Up));
    let opposing_ratio = Ratio::new(1i64, 2i64)
        .unwrap()
        .sub(&Ratio::from_quantity(Amount::grain(1u64, "px").unwrap()));
    assert_eq!(opposing_ratio.to_string(), "1/2 - 1px");
    assert_eq!(opposing_ratio.direction(), None);

    // Path A scale-invariance discipline: different denominators never scale silently,
    // `combine` uses LCM, `simplify` combines and reduces, and zeros carry their exact record.
    let one_third = Ratio::new(1i64, 3i64).unwrap();
    let two_fourths = Ratio::new(2i64, 4i64).unwrap();
    let uncombined = one_third.add(&two_fourths);
    assert_eq!(uncombined.to_string(), "1/3 + 2/4");
    assert_eq!(uncombined.combine().to_string(), "10/12");
    assert_eq!(uncombined.simplify().0.to_string(), "5/6");
    assert!(uncombined
        .same_proportion(&Ratio::new(5i64, 6i64).unwrap())
        .unwrap());
    assert_eq!(
        Ratio::new(1i64, 2i64)
            .unwrap()
            .add(&Ratio::new(1i64, 4i64).unwrap())
            .combine()
            .to_string(),
        "3/4"
    );
    assert_eq!(
        Ratio::new(2i64, 6i64)
            .unwrap()
            .add(&one_third)
            .combine()
            .to_string(),
        "4/6"
    );
    assert_eq!(
        Ratio::new(1i64, -2i64)
            .unwrap()
            .add(&Ratio::new(1i64, -4i64).unwrap())
            .combine()
            .to_string(),
        "3/-4"
    );
    assert_eq!(
        Ratio::new(1i64, 2i64)
            .unwrap()
            .add(&Ratio::new(1i64, -4i64).unwrap())
            .combine()
            .to_string(),
        "1/4"
    );
    assert_eq!(
        Ratio::from_quantity(Amount::bare(11u64))
            .add(&Ratio::new(1i64, -5i64).unwrap())
            .combine()
            .to_string(),
        "54/5"
    );

    // Recorded zero vs zero rational proportion (`1/2 - 2/4` vs `0/2 + 0/4` vs `0/4` vs `0/1`).
    let balanced_zero = one_half.sub(&two_fourths);
    assert_eq!(balanced_zero.to_string(), "1/2 - 2/4");
    assert!(!balanced_zero.has_all_zero_terms());
    assert!(balanced_zero.is_proportionally_zero());
    assert_eq!(balanced_zero.direction(), Some(Direction::Same));
    assert_eq!(balanced_zero.combine().to_string(), "0/4");
    assert_eq!(balanced_zero.simplify().0.to_string(), "0/1");
    assert!(balanced_zero
        .same_proportion(&Ratio::new(0i64, 1i64).unwrap())
        .unwrap());
    assert_eq!(
        one_half.divide(&balanced_zero).unwrap_err().category,
        ArithErrorCategory::DivisionByZero
    );
    assert_eq!(one_half.sub(&one_third).direction(), Some(Direction::Up));
    assert_eq!(one_third.sub(&one_half).direction(), Some(Direction::Down));

    // Strict stored algebraic laws: + and * are commutative, associative, and distributive.
    let half_plus_half = one_half.add(&one_half);
    assert_eq!(
        half_plus_half.add(&one_third),
        one_half.add(&one_half.add(&one_third))
    );
    let x_unit = Unit::of("x").unwrap();
    let x2_unit = x_unit.pow(2).unwrap();
    let pa = one_half
        .add(&Ratio::rate(1i64, 2i64, x_unit.clone(), Unit::bare()).unwrap())
        .add(&Ratio::rate(1i64, 3i64, x2_unit.clone(), Unit::bare()).unwrap());
    let pb = Ratio::new(1i64, 1i64)
        .unwrap()
        .add(&Ratio::rate(1i64, 1i64, x_unit, Unit::bare()).unwrap())
        .add(&Ratio::rate(1i64, 1i64, x2_unit, Unit::bare()).unwrap());
    assert_eq!(pa.mul(&pb).unwrap(), pb.mul(&pa).unwrap());
    assert_eq!(
        one_half.mul(&one_third.add(&two_fourths)).unwrap(),
        one_half
            .mul(&one_third)
            .unwrap()
            .add(&one_half.mul(&two_fourths).unwrap())
    );

    // Measuring a zero of the wrong grain fails with GrainMismatch.
    assert_eq!(
        measure(
            Amount::grain(0u64, "tick").unwrap(),
            &Amount::grain(5u64, "px").unwrap()
        )
        .unwrap_err()
        .category,
        ArithErrorCategory::GrainMismatch
    );
    let zero_meas = measure(
        Amount::grain(0u64, "px").unwrap(),
        &Amount::grain(5u64, "px").unwrap(),
    )
    .unwrap();
    assert_eq!(zero_meas.remainder().to_string(), "0px");

    // Negative denominators preserve directional sign losslessly until explicit simplify().
    let neg_den = Ratio::between(
        Amount::grain(10u64, "px").unwrap(),
        Difference::grain(-5i64, "tick").unwrap(),
    )
    .unwrap();
    let neg_num = Ratio::between(
        Difference::grain(-10i64, "px").unwrap(),
        Amount::grain(5u64, "tick").unwrap(),
    )
    .unwrap();
    assert_eq!(neg_den.to_string(), "10px/-5tick");
    assert_ne!(neg_den, neg_num);
    assert!(neg_den.same_proportion(&neg_num).unwrap());
    assert_eq!(neg_den.direction(), Some(Direction::Down));
    assert_eq!(
        Ratio::new(1i64, -2i64)
            .unwrap()
            .compare_proportion(&Ratio::new(1i64, 2i64).unwrap())
            .unwrap(),
        Some(Direction::Down)
    );
    let (norm, norm_factor) = neg_den.simplify();
    assert_eq!(norm.to_string(), "-2px/1tick");
    assert_eq!(norm_factor, Count::from(5u64));

    // Hyphens are rejected inside grain names so grains never collide with subtraction.
    assert_eq!(
        Unit::of("a-b").unwrap_err().category,
        ArithErrorCategory::InvalidInput
    );

    assert_eq!(
        speed.same_proportion(&one_half).unwrap_err().category,
        ArithErrorCategory::GrainMismatch
    );
    assert_eq!(
        speed
            .divide(&Ratio::new(0i64, 5u64).unwrap())
            .unwrap_err()
            .category,
        ArithErrorCategory::DivisionByZero
    );
}

#[test]
fn finite_2d_algebraic_extensions_cover_complex_dual_and_pell_operators() {
    // k = -1: 90-degree quarter-turn (exact complex arithmetic)
    let i = AlgebraicExt::generator("i", -1i64).unwrap();
    let z1 = AlgebraicExt::new(
        "i",
        -1i64,
        Ratio::new(3i64, 1i64).unwrap(),
        Ratio::new(2i64, 1i64).unwrap(),
    )
    .unwrap();
    let z2 = AlgebraicExt::new(
        "i",
        -1i64,
        Ratio::new(1i64, 1i64).unwrap(),
        Ratio::new(-4i64, 1i64).unwrap(),
    )
    .unwrap();
    assert_eq!(z1.mul(&z2).unwrap().to_string(), "11 - 10*i");
    assert_eq!(i.to_string(), "i");
    assert_eq!(i.negate().to_string(), "-i");
    assert_eq!(i.mul(&i).unwrap().to_string(), "-1 + 0*i");

    // Canonical reduction prevents denominator explosion and makes PartialEq exact.
    let unreduced_half = AlgebraicExt::new(
        "i",
        -1i64,
        Ratio::new(2i64, 4i64).unwrap(),
        Ratio::new(-2i64, 4i64).unwrap(),
    )
    .unwrap();
    let reduced_half = AlgebraicExt::new(
        "i",
        -1i64,
        Ratio::new(1i64, 2i64).unwrap(),
        Ratio::new(-1i64, 2i64).unwrap(),
    )
    .unwrap();
    assert_eq!(unreduced_half, reduced_half);

    // k = 0: algebraic calculus without limits (dx^2 = 0)
    let four_plus_dx = AlgebraicExt::new(
        "dx",
        0i64,
        Ratio::new(4i64, 1i64).unwrap(),
        Ratio::new(1i64, 1i64).unwrap(),
    )
    .unwrap();
    assert_eq!(four_plus_dx.to_string(), "4 + dx");
    let squared = four_plus_dx.mul(&four_plus_dx).unwrap();
    assert_eq!(squared.to_string(), "16 + 8*dx");
    // Dividing by non-zero 3*dx fails with NonInvertible (distinct from DivisionByZero).
    let zero_det = AlgebraicExt::new(
        "dx",
        0i64,
        Ratio::new(0i64, 1i64).unwrap(),
        Ratio::new(3i64, 1i64).unwrap(),
    )
    .unwrap();
    assert_eq!(
        squared.divide(&zero_det).unwrap_err().category,
        ArithErrorCategory::NonInvertible
    );
    let true_zero = AlgebraicExt::new(
        "dx",
        0i64,
        Ratio::new(0i64, 1i64).unwrap(),
        Ratio::new(0i64, 1i64).unwrap(),
    )
    .unwrap();
    assert_eq!(
        squared.divide(&true_zero).unwrap_err().category,
        ArithErrorCategory::DivisionByZero
    );

    // k = 2: finite scaling-swap operator (Pell norm a^2 - 2*b^2)
    let pell = AlgebraicExt::new(
        "t",
        2i64,
        Ratio::new(3i64, 1i64).unwrap(),
        Ratio::new(2i64, 1i64).unwrap(),
    )
    .unwrap();
    assert_eq!(pell.determinant().unwrap().to_string(), "1/1");
    assert_eq!(Count::from(42u64).to_usize(), Some(42));
    assert_eq!(Count::zero().to_usize(), Some(0));

    // Rational square law k = 3/4 (exact unit equilateral altitude h^2 = 3/4).
    let h = AlgebraicExt::generator("h", Ratio::new(3i64, 4i64).unwrap()).unwrap();
    assert_eq!(h.square_law_display(), "3/4");
    assert_eq!(h.mul(&h).unwrap().to_string(), "3/4 + 0*h");
    let h_unreduced = AlgebraicExt::generator("h", Ratio::new(6i64, 8i64).unwrap()).unwrap();
    assert_eq!(h, h_unreduced);
    let vertex = AlgebraicExt::new(
        "h",
        Ratio::new(3i64, 4i64).unwrap(),
        Ratio::new(1i64, 2i64).unwrap(),
        Ratio::new(1i64, 1i64).unwrap(),
    )
    .unwrap();
    let conj_vertex = AlgebraicExt::new(
        "h",
        Ratio::new(3i64, 4i64).unwrap(),
        Ratio::new(1i64, 2i64).unwrap(),
        Ratio::new(-1i64, 1i64).unwrap(),
    )
    .unwrap();
    assert_eq!(vertex.mul(&conj_vertex).unwrap().to_string(), "-1/2 + 0*h");
    assert_eq!(vertex.determinant().unwrap().to_string(), "-1/2");
    let inv = h
        .lift_ratio(Ratio::new(1i64, 1i64).unwrap())
        .unwrap()
        .divide(&vertex)
        .unwrap();
    assert_eq!(inv.mul(&vertex).unwrap().to_string(), "1 + 0*h");

    // Rational square law k = 1/4: 1/2 + s has determinant (1/4 - 1/4) = 0 -> NonInvertible.
    let s = AlgebraicExt::generator("s", Ratio::new(1i64, 4i64).unwrap()).unwrap();
    let zero_div = AlgebraicExt::new(
        "s",
        Ratio::new(1i64, 4i64).unwrap(),
        Ratio::new(1i64, 2i64).unwrap(),
        Ratio::new(1i64, 1i64).unwrap(),
    )
    .unwrap();
    assert_eq!(
        s.divide(&zero_div).unwrap_err().category,
        ArithErrorCategory::NonInvertible
    );

    // Negative denominator square law normalizes canonically (1/-4 -> -1/4).
    let neg_q = AlgebraicExt::generator("q", Ratio::new(1i64, -4i64).unwrap()).unwrap();
    assert_eq!(neg_q.square_law_display(), "-1/4");
    assert_eq!(neg_q.mul(&neg_q).unwrap().to_string(), "-1/4 + 0*q");

    // Grained square law is rejected cleanly (extensions are strictly dimensionless).
    let px = Unit::of("px").unwrap();
    let grained_law = Ratio::rate(3i64, 4i64, px, Unit::bare()).unwrap();
    assert_eq!(
        AlgebraicExt::generator("g", grained_law)
            .unwrap_err()
            .category,
        ArithErrorCategory::InvalidInput
    );

    // Mixing different extension symbols is rejected cleanly.
    assert_eq!(
        i.add(&pell).unwrap_err().category,
        ArithErrorCategory::GrainMismatch
    );
}

#[test]
fn bounded_repetition_runs_finite_steps_including_discrete_tick_evolution() {
    let four_px = Amount::grain(4u64, "px").unwrap();
    let zero_px = Amount::grain(0u64, "px").unwrap();
    let repeated = repeat(&Count::from(3u64), zero_px, |acc| acc.add(&four_px));
    assert_eq!(repeated, four_px.scale(&Count::from(3u64)));

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct Moment {
        tick: Amount,
        horizontal: bool,
    }

    let one_tick = Amount::grain(1u64, "tick").unwrap();
    let t0 = Moment {
        tick: Amount::grain(0u64, "tick").unwrap(),
        horizontal: true,
    };
    let t2 = repeat(&Count::from(2u64), t0.clone(), |m| Moment {
        tick: m.tick.add(&one_tick),
        horizontal: !m.horizontal,
    });

    assert_eq!(t2.horizontal, t0.horizontal);
    assert_ne!(t2, t0);
    assert_eq!(t2.tick.difference(&t0.tick).to_string(), "+2tick");
}

#[test]
fn domain_zero_laws_and_generalized_cancellation_hold_for_amounts_and_differences() {
    let bare_zero_amt = Amount::zero();
    let bare_zero_diff = Difference::zero();

    // Generate representative multi-grain Amounts over {px, tick} and {bare, px, tick}.
    let px = Unit::of("px").unwrap();
    let tick = Unit::of("tick").unwrap();
    let z_amt = |a: &Amount| bare_zero_amt.pair(a).unwrap();
    let z_diff = |d: &Difference| bare_zero_diff.pair(d).unwrap();

    let px_tick = Amount::of(3u64, px.clone()).add(&Amount::of(7u64, tick.clone()));
    assert_eq!(z_amt(&px_tick).to_string(), "0px + 0tick");
    assert_eq!(px_tick.add(&z_amt(&px_tick)), px_tick);
    assert_eq!(z_amt(&px_tick).add(&z_amt(&px_tick)), z_amt(&px_tick));

    // Domain inclusion via zero arithmetic: {px} subset of {px, tick}, not vice versa.
    let z_px = Amount::of(0u64, px.clone());
    let z_tick = Amount::of(0u64, tick.clone());
    let z_both = z_px.add(&z_tick);
    assert_eq!(z_px.add(&z_both), z_both);
    assert_ne!(z_tick.add(&z_px), z_px);

    // Exhaustive check over 2 grains (px, tick) with each grain in {absent, 0, 1} (3^2 - 1 = 8 Amounts)
    // and {absent, -1, 0, 1} (4^2 - 1 = 15 Differences).
    let mut amounts = Vec::new();
    for a in [None, Some(0u64), Some(1u64)] {
        for b in [None, Some(0u64), Some(1u64)] {
            if a.is_none() && b.is_none() {
                continue;
            }
            let mut val: Option<Amount> = None;
            if let Some(ca) = a {
                let term = Amount::of(ca, px.clone());
                val = Some(match val {
                    Some(prev) => prev.add(&term),
                    None => term,
                });
            }
            if let Some(cb) = b {
                let term = Amount::of(cb, tick.clone());
                val = Some(match val {
                    Some(prev) => prev.add(&term),
                    None => term,
                });
            }
            amounts.push(val.unwrap());
        }
    }

    for a in &amounts {
        let za = z_amt(a);
        assert_eq!(a.add(&za), *a);
        assert_eq!(za.add(&za), za);
        assert_eq!(z_amt(&za), za);
        for b in &amounts {
            let zb = z_amt(b);
            assert_eq!(z_amt(&a.add(b)), za.add(&zb));
            assert_eq!(z_amt(&a.pair(b).unwrap()), za.pair(&zb).unwrap());
            let a_subset_b = a.terms().keys().all(|k| b.terms().contains_key(k));
            assert_eq!(za.add(&zb) == zb, a_subset_b);
            for c in &amounts {
                let zc = z_amt(c);
                // Generalized cancellation: A + C == B + C  <=>  A + 0*C == B + 0*C
                assert_eq!(a.add(c) == b.add(c), a.add(&zc) == b.add(&zc));
            }
        }
    }

    let mut diffs = Vec::new();
    for a in [None, Some(-1i64), Some(0i64), Some(1i64)] {
        for b in [None, Some(-1i64), Some(0i64), Some(1i64)] {
            if a.is_none() && b.is_none() {
                continue;
            }
            let mut val: Option<Difference> = None;
            if let Some(ca) = a {
                let term = Difference::of(ca, px.clone());
                val = Some(match val {
                    Some(prev) => prev.add(&term),
                    None => term,
                });
            }
            if let Some(cb) = b {
                let term = Difference::of(cb, tick.clone());
                val = Some(match val {
                    Some(prev) => prev.add(&term),
                    None => term,
                });
            }
            diffs.push(val.unwrap());
        }
    }

    for a in &diffs {
        let za = z_diff(a);
        assert_eq!(a.sub(a), za);
        assert_eq!(a.add(&za), *a);
        for b in &diffs {
            let zb = z_diff(b);
            assert_eq!(z_diff(&a.add(b)), za.add(&zb));
            assert_eq!(z_diff(&a.pair(b).unwrap()), za.pair(&zb).unwrap());
            assert_eq!(a.add(b).sub(b), a.add(&zb));
            for c in &diffs {
                let zc = z_diff(c);
                assert_eq!(a.add(c) == b.add(c), a.add(&zc) == b.add(&zc));
            }
        }
    }
}

#[test]
fn ratio_between_and_divide_enforce_term_limit() {
    let x = Unit::of("x").unwrap();
    let mut big = Amount::bare(1u64);
    for k in 0u32..17 {
        let exp = 1u32.checked_shl(k).unwrap();
        let factor = Amount::bare(1u64).add(&Amount::of(1u64, x.pow(exp).unwrap()));
        big = big.pair(&factor).unwrap();
    }
    assert_eq!(big.terms().len(), 131_072);

    let between_err = Ratio::between(big.clone(), Amount::bare(2u64)).unwrap_err();
    assert_eq!(between_err.category, ArithErrorCategory::InvalidInput);
    assert!(between_err.to_string().contains("100000"));

    let divide_err = Ratio::from_quantity(big)
        .divide(&Ratio::from_quantity(Amount::bare(2u64)))
        .unwrap_err();
    assert_eq!(divide_err.category, ArithErrorCategory::InvalidInput);
    assert!(divide_err.to_string().contains("100000"));
}

#[test]
fn positive_exponentiation_preserves_stored_equality_and_enforces_limits() {
    // Amount powers (bare, grained, multi-grain, recorded zero).
    assert_eq!(Amount::bare(2u64).pow(10).unwrap(), Amount::bare(1024u64));
    let three_px = Amount::grain(3u64, "px").unwrap();
    assert_eq!(three_px.pow(1).unwrap(), three_px);
    assert_eq!(three_px.pow(2).unwrap().to_string(), "9px^2");
    assert_eq!(three_px.pow(3).unwrap().to_string(), "27px^3");
    let rec_zero = Amount::grain(0u64, "px")
        .unwrap()
        .add(&Amount::grain(0u64, "tick").unwrap());
    assert_eq!(rec_zero.pow(1).unwrap(), rec_zero);
    assert_eq!(rec_zero.pow(2).unwrap(), rec_zero.pair(&rec_zero).unwrap());

    // Difference powers (signs and units).
    let neg_two = Difference::of(-2i64, Unit::bare());
    assert_eq!(neg_two.pow(1).unwrap().to_string(), "-2");
    assert_eq!(neg_two.pow(2).unwrap().to_string(), "+4");
    assert_eq!(neg_two.pow(3).unwrap().to_string(), "-8");
    let neg_px = Difference::grain(-3i64, "px").unwrap();
    assert_eq!(neg_px.pow(2).unwrap().to_string(), "+9px^2");
    assert_eq!(neg_px.pow(3).unwrap().to_string(), "-27px^3");

    // Ratio powers: mandatory stored-equality regression checks (plain + recorded terms).
    let p = Ratio::from_quantity(Amount::bare(2u64)).add(&Ratio::new(1i64, 3i64).unwrap());
    assert_eq!(p.pow(1).unwrap(), p);
    let p2 = p.mul(&p).unwrap();
    let p3 = p2.mul(&p).unwrap();
    let p5 = p2.mul(&p3).unwrap();
    assert_eq!(p.pow(2).unwrap(), p2);
    assert_eq!(p.pow(3).unwrap(), p3);
    assert_eq!(p.pow(5).unwrap(), p5);
    assert_eq!(p.pow(1).unwrap().to_string(), "2 + 1/3");

    // Rational polynomial 11th power: exact match with repeated multiplication & 78/23 terms.
    let poly = Ratio::new(1i64, 2i64)
        .unwrap()
        .add(&Ratio::rate(1i64, 3i64, Unit::of("x").unwrap(), Unit::bare()).unwrap())
        .add(
            &Ratio::rate(
                1i64,
                5i64,
                Unit::of("x").unwrap().pow(2).unwrap(),
                Unit::bare(),
            )
            .unwrap(),
        );
    let poly11 = poly.pow(11).unwrap();
    let mut manual = poly.clone();
    for _ in 1..11 {
        manual = manual.mul(&poly).unwrap();
    }
    assert_eq!(poly11, manual);
    assert_eq!(poly11.terms().len(), 78);
    assert_eq!(poly11.simplify().0.terms().len(), 23);

    // AlgebraicExt powers (`i`, `t^2 = 2`, `dx^2 = 0`, `h^2 = 3/4`).
    let i = AlgebraicExt::generator("i", -1i64).unwrap();
    assert_eq!(i.pow(1).unwrap(), i);
    assert_eq!(i.pow(2).unwrap().to_string(), "-1 + 0*i");
    assert_eq!(i.pow(3).unwrap().to_string(), "-i");
    assert_eq!(i.pow(4).unwrap().to_string(), "1 + 0*i");
    let dx = AlgebraicExt::new("dx", 0i64, Ratio::from(4i64), Ratio::from(1i64)).unwrap();
    assert_eq!(dx.pow(3).unwrap().to_string(), "64 + 48*dx");

    // Zero exponent is rejected across every Layer 1 type.
    assert_eq!(
        Amount::bare(5u64).pow(0).unwrap_err().category,
        ArithErrorCategory::InvalidInput
    );
    assert_eq!(
        Amount::bare(0u64).pow(0).unwrap_err().category,
        ArithErrorCategory::InvalidInput
    );
    assert_eq!(
        neg_two.pow(0).unwrap_err().category,
        ArithErrorCategory::InvalidInput
    );
    assert_eq!(
        p.pow(0).unwrap_err().category,
        ArithErrorCategory::InvalidInput
    );
    assert_eq!(
        i.pow(0).unwrap_err().category,
        ArithErrorCategory::InvalidInput
    );

    // Bit-length safety cap (`MAX_POW_BITS`) rejects runaway powers instantly.
    assert_eq!(
        Amount::bare(2u64).pow(1_000_000_000).unwrap_err().category,
        ArithErrorCategory::InvalidInput
    );
    assert_eq!(
        neg_two.pow(1_000_000_000).unwrap_err().category,
        ArithErrorCategory::InvalidInput
    );
    assert_eq!(
        Ratio::new(1i64, 2i64)
            .unwrap()
            .pow(1_000_000_000)
            .unwrap_err()
            .category,
        ArithErrorCategory::InvalidInput
    );
    let sqrt2_unit = AlgebraicExt::new("t", 2i64, Ratio::from(3i64), Ratio::from(2i64)).unwrap();
    assert_eq!(
        sqrt2_unit.pow(200_000).unwrap_err().category,
        ArithErrorCategory::InvalidInput
    );

    // Term-count cap (`MAX_RATIO_TERMS`) also guards multi-grain Amount/Difference powers.
    let four_grains = Amount::grain(1u64, "a")
        .unwrap()
        .add(&Amount::grain(1u64, "b").unwrap())
        .add(&Amount::grain(1u64, "c").unwrap())
        .add(&Amount::grain(1u64, "d").unwrap());
    assert_eq!(
        four_grains.pow(100).unwrap_err().category,
        ArithErrorCategory::InvalidInput
    );

    // `p^1` returns `p` as a zero-growth identity even for an existing >100,000-term Amount/Difference,
    // while `p^2` enforces the term-multiplication and term-count safety limits immediately.
    let x = Unit::of("x").unwrap();
    let mut many = Amount::bare(1u64);
    for k in 0u32..17 {
        let exp = 1u32.checked_shl(k).unwrap();
        let factor = Amount::bare(1u64).add(&Amount::of(1u64, x.pow(exp).unwrap()));
        many = many.pair(&factor).unwrap();
    }
    assert_eq!(many.terms().len(), 131_072);
    assert_eq!(many.pow(1).unwrap(), many);
    assert_eq!(
        many.pow(2).unwrap_err().category,
        ArithErrorCategory::InvalidInput
    );
    let many_diff = Difference::from(&many);
    assert_eq!(many_diff.pow(1).unwrap(), many_diff);
    assert_eq!(
        many_diff.pow(2).unwrap_err().category,
        ArithErrorCategory::InvalidInput
    );
    // GrainTable::resolve_unit bounds each unit power and the running product at MAX_POW_BITS,
    // while keeping scale-1 units unrestricted and catching derived chains cleanly.
    let mut gt = GrainTable::new();
    gt.add_base("px").unwrap();
    gt.add_derived("alias", 1u64, "px").unwrap();
    gt.add_derived("d2", 2u64, "px").unwrap();
    gt.add_derived("d3", 3u64, "px").unwrap();
    gt.add_derived("mm", 1000u64, "px").unwrap();
    gt.add_derived("cm", 10u64, "mm").unwrap();

    // Scale 1 allows large unit exponents with zero bit growth.
    assert_eq!(
        gt.resolve_unit(&Unit::of("px").unwrap().pow(7000).unwrap())
            .unwrap()
            .1,
        Count::one()
    );
    assert_eq!(
        gt.resolve_unit(&Unit::of("alias").unwrap().pow(7000).unwrap())
            .unwrap()
            .1,
        Count::one()
    );

    // Exact 65,536-bit boundaries for scale 2 (`2^65535` ok, `2^65536` rejected)
    // and non-power-of-two scale 3 (`3^41348` ok, `3^41349` rejected).
    assert!(gt
        .resolve_unit(&Unit::of("d2").unwrap().pow(65_535).unwrap())
        .is_ok());
    assert!(gt
        .resolve_unit(&Unit::of("d2").unwrap().pow(65_536).unwrap())
        .is_err());
    assert!(gt
        .resolve_unit(&Unit::of("d3").unwrap().pow(41_348).unwrap())
        .is_ok());
    assert!(gt
        .resolve_unit(&Unit::of("d3").unwrap().pow(41_349).unwrap())
        .is_err());

    // Compound unit product where each factor fits alone, but their product exceeds 65,536 bits.
    let mm3600 = Unit::of("mm").unwrap().pow(3600).unwrap();
    let cm2700 = Unit::of("cm").unwrap().pow(2700).unwrap();
    assert!(gt.resolve_unit(&mm3600).is_ok());
    assert!(gt.resolve_unit(&cm2700).is_ok());
    assert!(gt.resolve_unit(&mm3600.pair(&cm2700).unwrap()).is_err());

    // Nilpotent `dx^2 = 0`: `(2^65535 * dx)^2` returns `0 + 0*dx` identically to `z * z`.
    let big_coeff = Ratio::from_quantity(Amount::bare(2u64).pow(65_535).unwrap());
    let z = AlgebraicExt::new("dx", 0i64, Ratio::from(0i64), big_coeff).unwrap();
    let zero_dx = AlgebraicExt::new("dx", 0i64, Ratio::from(0i64), Ratio::from(0i64)).unwrap();
    assert_eq!(z.mul(&z).unwrap(), zero_dx);
    assert_eq!(z.pow(2).unwrap(), zero_dx);
    assert_eq!(z.pow(5).unwrap(), zero_dx);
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
