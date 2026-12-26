//! Integration tests for `pythagoras-core` (Layer 0 zero-law algebraic floor).
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::collections::BTreeMap;

use pythagoras_core::{
    verify_proof, Claim, ErrorCategory, Expression, Fact, Notation, ProofScript, Space, Step,
    TreeStructure,
};

fn vars(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect()
}

fn bind(pairs: &[(&str, Expression)]) -> BTreeMap<String, Expression> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_string(), v.clone()))
        .collect()
}

#[test]
fn zero_law_trees_preserve_grouping_and_order() {
    let mut trees = Space::new("Zero-Law Trees");
    trees.add_kind("Tree").unwrap();
    for s in ["a", "b", "c"] {
        trees.add_symbol(s, "Tree").unwrap();
    }
    trees
        .add_op(
            "★",
            vec!["Tree".into(), "Tree".into()],
            "Tree",
            Notation::Infix,
        )
        .unwrap();

    let a = Expression::symbol("a");
    let b = Expression::symbol("b");
    let c = Expression::symbol("c");

    let ab = Expression::binary("★", a.clone(), b.clone());
    let ba = Expression::binary("★", b.clone(), a.clone());
    let left_grouped = Expression::binary("★", ab.clone(), c.clone());
    let right_grouped = Expression::binary(
        "★",
        a.clone(),
        Expression::binary("★", b.clone(), c.clone()),
    );

    assert_eq!(
        left_grouped.compare_structure(&left_grouped),
        TreeStructure::Same
    );
    assert_eq!(
        left_grouped.compare_structure(&right_grouped),
        TreeStructure::Different
    );
    assert_eq!(ab.compare_structure(&ba), TreeStructure::Different);

    assert_eq!(trees.format_expr(&left_grouped), "(a ★ b) ★ c");
    assert_eq!(trees.format_expr(&right_grouped), "a ★ (b ★ c)");

    let mut script = ProofScript::new("Inspect zero-law trees");
    script.push(Step::Same(left_grouped.clone()));
    script.push(Step::SameStructure {
        left: left_grouped.clone(),
        right: left_grouped.clone(),
    });
    script.push(Step::DifferentStructure {
        left: left_grouped.clone(),
        right: right_grouped.clone(),
    });
    let verified = verify_proof(&trees, &script).unwrap();

    assert_eq!(
        verified.fact(1),
        Some(&Fact::Equal {
            left: left_grouped.clone(),
            right: left_grouped.clone(),
            kind: "Tree".into(),
        })
    );
    assert_eq!(
        verified.fact(2),
        Some(&Fact::SameStructure {
            left: left_grouped.clone(),
            right: left_grouped.clone(),
            kind: "Tree".into(),
        })
    );
    assert_eq!(
        verified.conclusion(),
        Some(&Fact::DifferentStructure {
            left: left_grouped.clone(),
            right: right_grouped.clone(),
            kind: "Tree".into(),
        })
    );

    let rendered = verified.render();
    assert!(rendered.contains(
        "step 2: ((a ★ b) ★ c) has the same tree structure as ((a ★ b) ★ c)  [by inspecting tree structure]"
    ));
    assert!(rendered.contains(
        "step 3: ((a ★ b) ★ c) has a different tree structure from (a ★ (b ★ c))  [by inspecting tree structure]"
    ));

    let mut wrong_same = ProofScript::new("Wrongly claim same tree structure");
    wrong_same.push(Step::SameStructure {
        left: left_grouped,
        right: right_grouped,
    });
    let err = verify_proof(&trees, &wrong_same).unwrap_err();
    assert_eq!(err.category, ErrorCategory::InvalidProof);
    assert!(err.to_string().contains("built differently"));

    let mut wrong_diff = ProofScript::new("Wrongly claim different tree structure");
    wrong_diff.push(Step::DifferentStructure {
        left: ab.clone(),
        right: ab,
    });
    let err = verify_proof(&trees, &wrong_diff).unwrap_err();
    assert_eq!(err.category, ErrorCategory::InvalidProof);
    assert!(err.to_string().contains("exact same tree structure"));

    let mut bad = ProofScript::new("Sneak in associativity");
    bad.push(Step::by_rule(
        "grouping",
        bind(&[("A", a), ("B", b), ("C", c)]),
    ));
    let err = verify_proof(&trees, &bad).unwrap_err();
    assert_eq!(err.category, ErrorCategory::NotDeclared);
    assert_eq!(err.step, Some(1));
    assert!(err.to_string().contains("not declared"));
}

#[test]
fn order_without_grouping_rock_paper_scissors() {
    let mut rps = Space::new("Rock Paper Scissors");
    rps.add_kind("Move").unwrap();
    for m in ["rock", "paper", "scissors"] {
        rps.add_symbol(m, "Move").unwrap();
    }
    rps.add_op(
        "vs",
        vec!["Move".into(), "Move".into()],
        "Move",
        Notation::Infix,
    )
    .unwrap();

    let va = Expression::var("A");
    let vb = Expression::var("B");
    rps.add_rule(
        "order",
        vars(&[("A", "Move"), ("B", "Move")]),
        Expression::binary("vs", va.clone(), vb.clone()),
        Expression::binary("vs", vb, va),
    )
    .unwrap();

    let rock = Expression::symbol("rock");
    let paper = Expression::symbol("paper");
    let scissors = Expression::symbol("scissors");

    let left_bracket = Expression::binary(
        "vs",
        Expression::binary("vs", rock.clone(), paper.clone()),
        scissors.clone(),
    );
    let right_bracket = Expression::binary(
        "vs",
        rock.clone(),
        Expression::binary("vs", paper.clone(), scissors.clone()),
    );

    let mut script = ProofScript::new("Order works while brackets stay distinct");
    script.push(Step::by_rule(
        "order",
        bind(&[("A", rock.clone()), ("B", paper.clone())]),
    ));
    script.push(Step::DifferentStructure {
        left: left_bracket,
        right: right_bracket,
    });
    let verified = verify_proof(&rps, &script).unwrap();
    assert_eq!(
        verified.fact(1),
        Some(&Fact::Equal {
            left: Expression::binary("vs", rock.clone(), paper.clone()),
            right: Expression::binary("vs", paper.clone(), rock.clone()),
            kind: "Move".into(),
        })
    );

    let mut bad = ProofScript::new("Try to regroup matches");
    bad.push(Step::by_rule(
        "grouping",
        bind(&[("A", rock), ("B", paper), ("C", scissors)]),
    ));
    assert_eq!(
        verify_proof(&rps, &bad).unwrap_err().category,
        ErrorCategory::NotDeclared
    );
}

#[test]
fn grouping_without_order_path_composition() {
    let mut paths = Space::new("Directed Steps");
    paths.add_kind("Step").unwrap();
    for s in ["north", "east", "up"] {
        paths.add_symbol(s, "Step").unwrap();
    }
    paths
        .add_op(
            "then",
            vec!["Step".into(), "Step".into()],
            "Step",
            Notation::Infix,
        )
        .unwrap();

    let va = Expression::var("A");
    let vb = Expression::var("B");
    let vc = Expression::var("C");
    paths
        .add_rule(
            "grouping",
            vars(&[("A", "Step"), ("B", "Step"), ("C", "Step")]),
            Expression::binary(
                "then",
                Expression::binary("then", va.clone(), vb.clone()),
                vc.clone(),
            ),
            Expression::binary("then", va, Expression::binary("then", vb, vc)),
        )
        .unwrap();

    let north = Expression::symbol("north");
    let east = Expression::symbol("east");
    let up = Expression::symbol("up");

    let mut script = ProofScript::new("Regroup three steps");
    script.push(Step::by_rule(
        "grouping",
        bind(&[("A", north.clone()), ("B", east.clone()), ("C", up)]),
    ));
    let verified = verify_proof(&paths, &script).unwrap();
    assert!(verified
        .render()
        .contains("(north then east) then up = north then (east then up)  [by rule \"grouping\"]"));

    let mut bad = ProofScript::new("Try to swap north and east");
    bad.push(Step::by_rule("order", bind(&[("A", north), ("B", east)])));
    assert_eq!(
        verify_proof(&paths, &bad).unwrap_err().category,
        ErrorCategory::NotDeclared
    );
}

#[test]
fn two_light_switches_separate_paths_from_effects() {
    let mut room = Space::new("Two Light Switches");
    room.add_kind("Path").unwrap();
    room.add_kind("Effect").unwrap();
    room.add_symbol("flip_A", "Path").unwrap();
    room.add_symbol("flip_B", "Path").unwrap();
    room.add_op(
        "then",
        vec!["Path".into(), "Path".into()],
        "Path",
        Notation::Infix,
    )
    .unwrap();
    room.add_op("effect", vec!["Path".into()], "Effect", Notation::Call)
        .unwrap();

    let a_then_b = Expression::binary(
        "then",
        Expression::symbol("flip_A"),
        Expression::symbol("flip_B"),
    );
    let b_then_a = Expression::binary(
        "then",
        Expression::symbol("flip_B"),
        Expression::symbol("flip_A"),
    );

    room.add_distinct(
        "different_action_order",
        BTreeMap::new(),
        a_then_b.clone(),
        b_then_a.clone(),
    )
    .unwrap();
    room.add_rule(
        "same_lights_on",
        BTreeMap::new(),
        Expression::unary("effect", a_then_b.clone()),
        Expression::unary("effect", b_then_a.clone()),
    )
    .unwrap();

    let mut script = ProofScript::new("Different paths, same room effect");
    script.push(Step::DifferentStructure {
        left: a_then_b,
        right: b_then_a,
    });
    script.push(Step::by_rule("different_action_order", BTreeMap::new()));
    script.push(Step::by_rule("same_lights_on", BTreeMap::new()));

    let verified = verify_proof(&room, &script).unwrap();
    assert!(!verified.has_contradiction());
    let rendered = verified.render();
    assert!(rendered
        .contains("(flip_A then flip_B) has a different tree structure from (flip_B then flip_A)"));
    assert!(rendered.contains("flip_A then flip_B != flip_B then flip_A"));
    assert!(rendered.contains("effect(flip_A then flip_B) = effect(flip_B then flip_A)"));
}

#[test]
fn non_commutative_clifford_space_checks_anti_commutation() {
    let mut clifford = Space::new("Plane Blades");
    clifford.add_kind("Blade").unwrap();
    clifford.add_symbol("e1", "Blade").unwrap();
    clifford.add_symbol("e2", "Blade").unwrap();
    clifford
        .add_op(
            "·",
            vec!["Blade".into(), "Blade".into()],
            "Blade",
            Notation::Infix,
        )
        .unwrap();
    clifford
        .add_op("-", vec!["Blade".into()], "Blade", Notation::Prefix)
        .unwrap();

    let e1 = Expression::symbol("e1");
    let e2 = Expression::symbol("e2");
    let e1_e2 = Expression::binary("·", e1, e2);
    let e2_e1 = Expression::binary("·", Expression::symbol("e2"), Expression::symbol("e1"));
    let neg_e2_e1 = Expression::unary("-", e2_e1.clone());

    clifford
        .add_rule(
            "anti_commute",
            BTreeMap::new(),
            e1_e2.clone(),
            neg_e2_e1.clone(),
        )
        .unwrap();
    clifford
        .add_distinct(
            "order_matters",
            BTreeMap::new(),
            e1_e2.clone(),
            e2_e1.clone(),
        )
        .unwrap();

    assert_eq!(clifford.format_expr(&neg_e2_e1), "-(e2 · e1)");

    let mut script = ProofScript::new("Flip anti-commutation and check distinctness");
    let s1 = script.push(Step::by_rule("anti_commute", BTreeMap::new()));
    let s2 = script.push(Step::Flip(s1));
    let _s3 = script.push(Step::by_rule("order_matters", BTreeMap::new()));
    let verified = verify_proof(&clifford, &script).unwrap();

    assert_eq!(
        verified.fact(s2),
        Some(&Fact::Equal {
            left: neg_e2_e1,
            right: e1_e2.clone(),
            kind: "Blade".into()
        })
    );
    assert_eq!(
        verified.conclusion(),
        Some(&Fact::Distinct {
            left: e1_e2,
            right: e2_e1,
            kind: "Blade".into()
        })
    );
}

#[test]
fn declared_associative_commutative_space_proves_reordering_and_keeps_structure_separate() {
    let mut add_space = Space::new("Everyday Addition");
    add_space.add_kind("Amount").unwrap();
    add_space
        .add_op(
            "+",
            vec!["Amount".into(), "Amount".into()],
            "Amount",
            Notation::Infix,
        )
        .unwrap();

    let va = Expression::var("A");
    let vb = Expression::var("B");
    let vc = Expression::var("C");

    add_space
        .add_rule(
            "grouping",
            vars(&[("A", "Amount"), ("B", "Amount"), ("C", "Amount")]),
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
        )
        .unwrap();
    add_space
        .add_rule(
            "order",
            vars(&[("A", "Amount"), ("B", "Amount")]),
            Expression::binary("+", va.clone(), vb.clone()),
            Expression::binary("+", vb.clone(), va.clone()),
        )
        .unwrap();

    let mut script = ProofScript::new("Reverse three combined amounts");
    script.add_var("A", "Amount").unwrap();
    script.add_var("B", "Amount").unwrap();
    script.add_var("C", "Amount").unwrap();

    let ab = Expression::binary("+", va.clone(), vb.clone());
    let ba = Expression::binary("+", vb.clone(), va.clone());

    let s1 = script.push(Step::by_rule(
        "order",
        bind(&[("A", ab.clone()), ("B", vc.clone())]),
    ));
    let s2 = script.push(Step::Same(vc.clone()));
    let s3 = script.push(Step::by_rule(
        "order",
        bind(&[("A", va.clone()), ("B", vb.clone())]),
    ));
    let s4 = script.push(Step::Replace {
        op: "+".into(),
        steps: vec![s2, s3],
    });
    let s5 = script.push(Step::Chain(s1, s4));
    let _s6 = script.push(Step::DifferentStructure {
        left: ab.clone(),
        right: ba.clone(),
    });

    let verified = verify_proof(&add_space, &script).unwrap();
    assert_eq!(
        verified.fact(s5),
        Some(&Fact::Equal {
            left: Expression::binary("+", ab.clone(), vc.clone()),
            right: Expression::binary("+", vc, ba.clone()),
            kind: "Amount".into(),
        })
    );
    assert!(!verified.has_contradiction());

    let rendered = verified.render();
    assert!(rendered.contains("step 5: (A + B) + C = C + (B + A)  [by chaining step 1 and step 4]"));
    assert!(rendered.contains(
        "step 6: (A + B) has a different tree structure from (B + A)  [by inspecting tree structure]"
    ));

    let mut bad_contra = ProofScript::new("Confuse tree structure with distinctness");
    bad_contra.add_var("A", "Amount").unwrap();
    bad_contra.add_var("B", "Amount").unwrap();
    let eq_step = bad_contra.push(Step::by_rule("order", bind(&[("A", va), ("B", vb)])));
    let struct_step = bad_contra.push(Step::DifferentStructure {
        left: ab,
        right: ba,
    });
    bad_contra.push(Step::Contradiction {
        equal_step: eq_step,
        distinct_step: struct_step,
    });

    let err = verify_proof(&add_space, &bad_contra).unwrap_err();
    assert_eq!(err.category, ErrorCategory::InvalidProof);
    assert!(err
        .to_string()
        .contains("different tree structures does not contradict value equality"));
}

#[test]
fn chain_carries_distinctness_across_equalities_but_forbids_distinct_chains() {
    let mut s = Space::new("Amounts");
    s.add_kind("Amount").unwrap();
    for sym in ["0", "1", "2", "1+0"] {
        s.add_symbol(sym, "Amount").unwrap();
    }
    s.add_op("double", vec!["Amount".into()], "Amount", Notation::Call)
        .unwrap();

    let zero = Expression::symbol("0");
    let one = Expression::symbol("1");
    let two = Expression::symbol("2");
    let one_plus_zero = Expression::symbol("1+0");

    s.add_rule(
        "add_zero",
        BTreeMap::new(),
        one_plus_zero.clone(),
        one.clone(),
    )
    .unwrap();
    s.add_distinct("one_not_zero", BTreeMap::new(), one, zero.clone())
        .unwrap();
    s.add_distinct("zero_not_two", BTreeMap::new(), zero.clone(), two)
        .unwrap();

    let mut script = ProofScript::new("Carry distinctness across equality");
    let s1 = script.push(Step::by_rule("add_zero", BTreeMap::new()));
    let s2 = script.push(Step::by_rule("one_not_zero", BTreeMap::new()));
    let s3 = script.push(Step::Chain(s1, s2));
    let s4 = script.push(Step::Flip(s2));
    let s5 = script.push(Step::Flip(s1));
    let s6 = script.push(Step::Chain(s4, s5));

    let verified = verify_proof(&s, &script).unwrap();
    assert_eq!(
        verified.fact(s3),
        Some(&Fact::Distinct {
            left: one_plus_zero.clone(),
            right: zero.clone(),
            kind: "Amount".into()
        })
    );
    assert_eq!(
        verified.fact(s6),
        Some(&Fact::Distinct {
            left: zero,
            right: one_plus_zero,
            kind: "Amount".into()
        })
    );

    let mut bad_chain = ProofScript::new("Invalid distinctness chain");
    let d1 = bad_chain.push(Step::by_rule("one_not_zero", BTreeMap::new()));
    let d2 = bad_chain.push(Step::by_rule("zero_not_two", BTreeMap::new()));
    bad_chain.push(Step::Chain(d1, d2));
    let err = verify_proof(&s, &bad_chain).unwrap_err();
    assert_eq!(err.category, ErrorCategory::InvalidProof);
    assert!(err
        .to_string()
        .contains("Cannot chain two distinctness steps"));

    let mut bad_replace = ProofScript::new("Invalid replace on distinctness");
    let d1 = bad_replace.push(Step::by_rule("one_not_zero", BTreeMap::new()));
    bad_replace.push(Step::Replace {
        op: "double".into(),
        steps: vec![d1],
    });
    assert_eq!(
        verify_proof(&s, &bad_replace).unwrap_err().category,
        ErrorCategory::InvalidProof
    );
}

#[test]
fn non_contradiction_catches_zero_equals_one_and_surfaces_buried_contradiction() {
    let mut broken = Space::new("Collapsed World");
    broken.add_kind("Amount").unwrap();
    broken.add_symbol("0", "Amount").unwrap();
    broken.add_symbol("1", "Amount").unwrap();

    let zero = Expression::symbol("0");
    let one = Expression::symbol("1");

    broken
        .add_distinct("zero_isnt_one", BTreeMap::new(), zero.clone(), one.clone())
        .unwrap();
    broken
        .add_rule("bad_collapse", BTreeMap::new(), one.clone(), zero.clone())
        .unwrap();

    let mut script = ProofScript::new("Detect 0 = 1 contradiction");
    let s1 = script.push(Step::by_rule("bad_collapse", BTreeMap::new()));
    let s2 = script.push(Step::by_rule("zero_isnt_one", BTreeMap::new()));
    let s3 = script.push(Step::Contradiction {
        equal_step: s1,
        distinct_step: s2,
    });
    let _s4 = script.push(Step::Same(zero.clone()));

    let verified = verify_proof(&broken, &script).unwrap();
    assert!(verified.has_contradiction());
    assert_eq!(verified.contradictions().len(), 1);
    assert_eq!(verified.contradictions()[0].step_number(), s3);
    assert_eq!(
        verified.fact(s3),
        Some(&Fact::Contradiction {
            left: one,
            right: zero
        })
    );
    assert_eq!(verified.space().name(), "Collapsed World");

    let rendered = verified.render();
    assert!(rendered.contains("WARNING: this proof derived a contradiction at step 3"));
    assert!(rendered.contains("contradiction:"));
}

#[test]
fn kinds_prevent_mixing_amounts_and_differences_and_self_distinctness() {
    let mut s = Space::new("Typed Quantities");
    s.add_kind("Amount").unwrap();
    s.add_kind("Difference").unwrap();
    s.add_symbol("5px", "Amount").unwrap();
    s.add_symbol("-1px", "Difference").unwrap();
    s.add_op(
        "+",
        vec!["Amount".into(), "Amount".into()],
        "Amount",
        Notation::Infix,
    )
    .unwrap();

    assert_eq!(s.format_expr(&Expression::symbol("5px")), "5px");

    let mixed = Expression::binary("+", Expression::symbol("5px"), Expression::symbol("-1px"));
    let err = s.check_expr(&mixed, &BTreeMap::new()).unwrap_err();
    assert_eq!(err.category, ErrorCategory::KindMismatch);
    assert!(err.to_string().contains("expects kind \"Amount\""));

    let ghost_err = s
        .check_expr(&Expression::var("x"), &vars(&[("x", "Ghost")]))
        .unwrap_err();
    assert_eq!(ghost_err.category, ErrorCategory::NotDeclared);
    assert!(ghost_err.to_string().contains("Ghost"));

    let self_neq = s.add_distinct(
        "impossible",
        BTreeMap::new(),
        Expression::symbol("5px"),
        Expression::symbol("5px"),
    );
    assert_eq!(self_neq.unwrap_err().category, ErrorCategory::InvalidInput);
}

#[test]
fn hygiene_rejects_bad_proof_variables_duplicate_rule_names_and_quotes_unusual_names() {
    let mut script = ProofScript::new("Variable hygiene");
    assert_eq!(
        script.add_var("   ", "Amount").unwrap_err().category,
        ErrorCategory::InvalidInput
    );
    assert_eq!(
        script.add_var("A", "").unwrap_err().category,
        ErrorCategory::InvalidInput
    );
    script.add_var("A", "Amount").unwrap();
    assert_eq!(
        script.add_var("A", "Amount").unwrap_err().category,
        ErrorCategory::AlreadyDeclared
    );

    let mut s = Space::new("Quoting & unified rule names");
    s.add_kind("Tag").unwrap();
    // Control characters (such as newlines) are rejected in names so rendered proofs cannot be spoofed.
    assert_eq!(
        s.add_symbol("line1\nline2", "Tag").unwrap_err().category,
        ErrorCategory::InvalidInput
    );
    assert_eq!(
        s.add_rule(
            "bad\nstep 9: 0 = 1",
            BTreeMap::new(),
            Expression::symbol("x"),
            Expression::symbol("x"),
        )
        .unwrap_err()
        .category,
        ErrorCategory::InvalidInput
    );

    s.add_symbol("padded ", "Tag").unwrap();
    s.add_symbol("a(b)", "Tag").unwrap();
    assert_eq!(s.format_expr(&Expression::symbol("padded ")), "\"padded \"");
    assert_eq!(s.format_expr(&Expression::symbol("a(b)")), "\"a(b)\"");

    // Equality and distinctness share one rule namespace so duplicate names are rejected.
    s.add_rule(
        "same_name",
        BTreeMap::new(),
        Expression::symbol("padded "),
        Expression::symbol("padded "),
    )
    .unwrap();
    let dup = s.add_distinct(
        "same_name",
        BTreeMap::new(),
        Expression::symbol("padded "),
        Expression::symbol("a(b)"),
    );
    assert_eq!(dup.unwrap_err().category, ErrorCategory::AlreadyDeclared);
}

#[test]
fn contradictions_are_auto_detected_without_explicit_contradiction_step() {
    let mut s = Space::new("Inconsistent Space");
    s.add_kind("Amount").unwrap();
    s.add_symbol("0", "Amount").unwrap();
    s.add_symbol("1", "Amount").unwrap();

    let zero = Expression::symbol("0");
    let one = Expression::symbol("1");
    s.add_distinct("zero_neq_one", BTreeMap::new(), zero.clone(), one.clone())
        .unwrap();
    s.add_rule("one_eq_zero", BTreeMap::new(), one, zero.clone())
        .unwrap();

    // Case 1: 0 != 1, 1 = 0, 0 != 0 without writing Step::Contradiction.
    let mut script = ProofScript::new("Unflagged conflict and self-contradiction");
    let s1 = script.push(Step::by_rule("zero_neq_one", BTreeMap::new()));
    let s2 = script.push(Step::by_rule("one_eq_zero", BTreeMap::new()));
    let _s3 = script.push(Step::Chain(s1, s2));

    let verified = verify_proof(&s, &script).unwrap();
    assert!(verified.has_contradiction());
    let rendered = verified.render();
    assert!(rendered.contains("WARNING: step 3 proved a self-contradiction"));
    assert!(rendered.contains("WARNING: step 2 and step 1 directly contradict each other"));

    // Case 2: bad rule X != Y instantiated as 0 != 0 in one step.
    let mut bad_space = Space::new("Bad Axiom");
    bad_space.add_kind("Amount").unwrap();
    bad_space.add_symbol("0", "Amount").unwrap();
    bad_space
        .add_distinct(
            "all_distinct",
            vars(&[("X", "Amount"), ("Y", "Amount")]),
            Expression::var("X"),
            Expression::var("Y"),
        )
        .unwrap();
    let mut single = ProofScript::new("Instantiate 0 != 0");
    single.push(Step::by_rule(
        "all_distinct",
        bind(&[("X", zero.clone()), ("Y", zero)]),
    ));
    let v2 = verify_proof(&bad_space, &single).unwrap();
    assert!(v2.has_contradiction());
    assert!(v2
        .render()
        .contains("WARNING: step 1 proved a self-contradiction"));
}

#[test]
fn prove_distinct_derives_new_inequalities_by_contradiction() {
    let mut s = Space::new("Simple Cancellation");
    s.add_kind("Amount").unwrap();
    s.add_symbol("0", "Amount").unwrap();
    s.add_symbol("1", "Amount").unwrap();
    s.add_op(
        "+",
        vec!["Amount".into(), "Amount".into()],
        "Amount",
        Notation::Infix,
    )
    .unwrap();

    let va = Expression::var("A");
    let vb = Expression::var("B");
    let vc = Expression::var("C");
    let zero = Expression::symbol("0");
    let one = Expression::symbol("1");
    let one_plus_one = Expression::binary("+", one.clone(), one.clone());

    s.add_rule(
        "add_zero_left",
        vars(&[("A", "Amount")]),
        Expression::binary("+", zero.clone(), va.clone()),
        va.clone(),
    )
    .unwrap();
    s.add_if_then(
        "cancel_add",
        vars(&[("A", "Amount"), ("B", "Amount"), ("C", "Amount")]),
        vec![Claim::equal(
            Expression::binary("+", va.clone(), vc.clone()),
            Expression::binary("+", vb.clone(), vc),
        )],
        Claim::equal(va, vb),
    )
    .unwrap();
    s.add_distinct("zero_isnt_one", BTreeMap::new(), zero.clone(), one.clone())
        .unwrap();

    // Prove 1 + 1 != 1 by supposing 1 + 1 = 1 (step 1 of the subproof).
    let mut script = ProofScript::new("Prove 1 + 1 != 1");
    script.push(Step::ProveDistinct {
        left: one_plus_one.clone(),
        right: one.clone(),
        steps: vec![
            // step 1: 0 + 1 = 1
            Step::by_rule("add_zero_left", bind(&[("A", one.clone())])),
            // step 2: 1 = 0 + 1
            Step::Flip(1),
            // step 3: 1 + 1 = 0 + 1  (chaining temporary assumption step 0 with step 2)
            Step::Chain(0, 2),
            // step 4: 1 = 0  (by cancel_add because of step 3)
            Step::by_rule_because(
                "cancel_add",
                bind(&[("A", one.clone()), ("B", zero.clone()), ("C", one.clone())]),
                vec![3],
            ),
            // step 5: 0 != 1
            Step::by_rule("zero_isnt_one", BTreeMap::new()),
            // step 6: contradiction between step 4 and step 5
            Step::Contradiction {
                equal_step: 4,
                distinct_step: 5,
            },
        ],
    });

    let verified = verify_proof(&s, &script).unwrap();
    assert!(!verified.has_contradiction());
    assert_eq!(
        verified.conclusion(),
        Some(&Fact::Distinct {
            left: one_plus_one.clone(),
            right: one.clone(),
            kind: "Amount".into()
        })
    );
    assert!(verified
        .render()
        .contains("1 + 1 != 1  [by contradiction from supposing (1 + 1 = 1)]"));

    // A ProveDistinct subproof that never hits a contradiction fails cleanly.
    let mut no_contra = ProofScript::new("Fails to reach contradiction");
    no_contra.push(Step::ProveDistinct {
        left: one_plus_one,
        right: one,
        steps: vec![Step::Same(zero)],
    });
    let err = verify_proof(&s, &no_contra).unwrap_err();
    assert_eq!(err.category, ErrorCategory::InvalidProof);
    assert!(err.to_string().contains("did not reach a contradiction"));

    // Rules and proofs cannot declare placeholder variables that shadow existing symbols.
    let shadow_rule = s.add_rule(
        "shadow_attempt",
        vars(&[("0", "Amount")]),
        Expression::var("0"),
        Expression::var("0"),
    );
    assert_eq!(
        shadow_rule.unwrap_err().category,
        ErrorCategory::AlreadyDeclared
    );

    let mut shadow_proof = ProofScript::new("Shadowing proof variable");
    shadow_proof.add_var("0", "Amount").unwrap();
    shadow_proof.push(Step::Same(Expression::var("0")));
    assert_eq!(
        verify_proof(&s, &shadow_proof).unwrap_err().category,
        ErrorCategory::AlreadyDeclared
    );
}

#[test]
fn conditional_rules_support_equality_and_distinctness_conditions() {
    let mut s = Space::new("Cancellative Algebra");
    s.add_kind("Amount").unwrap();
    for sym in ["0", "x", "3a", "4a"] {
        s.add_symbol(sym, "Amount").unwrap();
    }
    s.add_op(
        "+",
        vec!["Amount".into(), "Amount".into()],
        "Amount",
        Notation::Infix,
    )
    .unwrap();
    s.add_op(
        "*",
        vec!["Amount".into(), "Amount".into()],
        "Amount",
        Notation::Infix,
    )
    .unwrap();

    let va = Expression::var("A");
    let vb = Expression::var("B");
    let vc = Expression::var("C");
    let zero = Expression::symbol("0");
    let x = Expression::symbol("x");
    let three_a = Expression::symbol("3a");
    let four_a = Expression::symbol("4a");

    s.add_if_then(
        "cancel_add",
        vars(&[("A", "Amount"), ("B", "Amount"), ("C", "Amount")]),
        vec![Claim::equal(
            Expression::binary("+", va.clone(), vc.clone()),
            Expression::binary("+", vb.clone(), vc.clone()),
        )],
        Claim::equal(va.clone(), vb.clone()),
    )
    .unwrap();

    s.add_if_then(
        "cancel_mul",
        vars(&[("A", "Amount"), ("B", "Amount"), ("C", "Amount")]),
        vec![
            Claim::distinct(vc.clone(), zero.clone()),
            Claim::equal(
                Expression::binary("*", va.clone(), vc.clone()),
                Expression::binary("*", vb.clone(), vc),
            ),
        ],
        Claim::equal(va, vb),
    )
    .unwrap();

    s.add_rule(
        "given_add",
        BTreeMap::new(),
        Expression::binary("+", x.clone(), three_a.clone()),
        Expression::binary("+", four_a.clone(), three_a.clone()),
    )
    .unwrap();
    s.add_rule(
        "given_mul",
        BTreeMap::new(),
        Expression::binary("*", x.clone(), three_a.clone()),
        Expression::binary("*", four_a.clone(), three_a.clone()),
    )
    .unwrap();
    s.add_distinct("three_a_not_zero", BTreeMap::new(), three_a.clone(), zero)
        .unwrap();

    let mut script = ProofScript::new("Cancel common terms cleanly");
    let s1 = script.push(Step::by_rule("given_add", BTreeMap::new()));
    let s2 = script.push(Step::by_rule_because(
        "cancel_add",
        bind(&[
            ("A", x.clone()),
            ("B", four_a.clone()),
            ("C", three_a.clone()),
        ]),
        vec![s1],
    ));
    let s3 = script.push(Step::by_rule("three_a_not_zero", BTreeMap::new()));
    let s4 = script.push(Step::by_rule("given_mul", BTreeMap::new()));
    let s5 = script.push(Step::by_rule_because(
        "cancel_mul",
        bind(&[
            ("A", x.clone()),
            ("B", four_a.clone()),
            ("C", three_a.clone()),
        ]),
        vec![s3, s4],
    ));

    let verified = verify_proof(&s, &script).unwrap();
    assert_eq!(
        verified.fact(s2),
        Some(&Fact::Equal {
            left: x.clone(),
            right: four_a.clone(),
            kind: "Amount".into()
        })
    );
    assert_eq!(
        verified.fact(s5),
        Some(&Fact::Equal {
            left: x.clone(),
            right: four_a.clone(),
            kind: "Amount".into()
        })
    );
    let rendered = verified.render();
    assert!(rendered.contains("step 2: x = 4a  [by rule \"cancel_add\" because of step 1]"));
    assert!(rendered.contains("step 5: x = 4a  [by rule \"cancel_mul\" because of step 3, step 4]"));

    let mut wrong = ProofScript::new("Wrong condition step");
    let w1 = wrong.push(Step::Same(x.clone()));
    wrong.push(Step::by_rule_because(
        "cancel_add",
        bind(&[("A", x), ("B", four_a), ("C", three_a)]),
        vec![w1],
    ));
    let err = verify_proof(&s, &wrong).unwrap_err();
    assert_eq!(err.category, ErrorCategory::InvalidProof);
    assert!(err
        .to_string()
        .contains("Condition 1 of rule \"cancel_add\" requires proving (x + 3a = 4a + 3a)"));
}

#[test]
fn word_prefix_renders_unambiguously_and_independent_subproof_conflicts_are_flagged() {
    // 1. Word-like prefix ops render as `neg(a)` rather than joining into `nega`.
    let mut s = Space::new("Prefix Disambiguation");
    s.add_kind("T").unwrap();
    s.add_symbol("a", "T").unwrap();
    s.add_symbol("nega", "T").unwrap();
    s.add_symbol("-a", "T").unwrap();
    s.add_symbol("~a", "T").unwrap();
    s.add_op("neg", vec!["T".into()], "T", Notation::Prefix)
        .unwrap();
    s.add_op("-", vec!["T".into()], "T", Notation::Prefix)
        .unwrap();
    s.add_op("~", vec!["T".into()], "T", Notation::Prefix)
        .unwrap();

    let neg_a = Expression::unary("neg", Expression::symbol("a"));
    let minus_a = Expression::unary("-", Expression::symbol("a"));
    let tilde_a = Expression::unary("~", Expression::symbol("a"));
    let lit_minus_a = Expression::symbol("-a");
    let lit_tilde_a = Expression::symbol("~a");
    assert_eq!(s.format_expr(&neg_a), "neg(a)");
    assert_eq!(s.format_expr(&minus_a), "-a");
    assert_eq!(s.format_expr(&tilde_a), "~a");
    assert_eq!(s.format_expr(&lit_minus_a), "\"-a\"");
    assert_eq!(s.format_expr(&lit_tilde_a), "\"~a\"");
    assert_ne!(
        s.format_expr(&neg_a),
        s.format_expr(&Expression::symbol("nega"))
    );
    assert_ne!(s.format_expr(&minus_a), s.format_expr(&lit_minus_a));
    assert_ne!(s.format_expr(&tilde_a), s.format_expr(&lit_tilde_a));

    // 2. An assumption-independent conflict inside ProveDistinct is surfaced loudly.
    let mut broken = Space::new("Broken");
    broken.add_kind("Amount").unwrap();
    broken.add_symbol("0", "Amount").unwrap();
    broken.add_symbol("1", "Amount").unwrap();
    broken
        .add_distinct(
            "zero_isnt_one",
            BTreeMap::new(),
            Expression::symbol("0"),
            Expression::symbol("1"),
        )
        .unwrap();
    broken
        .add_rule(
            "collapse",
            BTreeMap::new(),
            Expression::symbol("0"),
            Expression::symbol("1"),
        )
        .unwrap();

    let mut script = ProofScript::new("Unrelated contradiction discharges assumption");
    script.push(Step::ProveDistinct {
        left: Expression::symbol("0"),
        right: Expression::symbol("0"),
        steps: vec![
            Step::by_rule("collapse", BTreeMap::new()),
            Step::by_rule("zero_isnt_one", BTreeMap::new()),
        ],
    });
    let verified = verify_proof(&broken, &script).unwrap();
    assert!(verified.steps()[0].has_independent_conflict());
    assert!(verified.has_contradiction());
    let warnings = verified.contradiction_warnings();
    assert!(!warnings.is_empty());
    assert!(warnings
        .iter()
        .any(|w| w.contains("step 1") && w.contains("without using its assumption")));
    assert!(verified
        .render()
        .contains("derived a conflict without using its assumption"));
}

#[test]
fn external_premises_are_type_checked_tracked_and_isolated_from_assumptions() {
    let mut s = Space::new("ArithmeticLike");
    s.add_kind("Amount").unwrap();
    s.add_kind("Other").unwrap();
    s.add_symbol("1cm", "Amount").unwrap();
    s.add_symbol("7mm", "Amount").unwrap();
    s.add_symbol("3mm", "Amount").unwrap();
    s.add_symbol("6mm", "Amount").unwrap();
    s.add_symbol("x", "Amount").unwrap();
    s.add_symbol("other", "Other").unwrap();
    s.add_op(
        "+",
        vec!["Amount".into(), "Amount".into()],
        "Amount",
        Notation::Infix,
    )
    .unwrap();
    s.add_rule(
        "given",
        BTreeMap::new(),
        Expression::binary("+", Expression::symbol("x"), Expression::symbol("3mm")),
        Expression::symbol("1cm"),
    )
    .unwrap();

    // 1. Valid external premise inside ProveDistinct has uses_assumption = false,
    //    so conflicting against an assumption-derived equality discharges cleanly with no warning.
    //    Pure `verify_proof` rejects it; `verify_proof_with_external` accepts it and prints
    //    `[external premise #1]` deterministically.
    let mut script = ProofScript::new("Refute x = 6mm");
    script.push(Step::ProveDistinct {
        left: Expression::symbol("x"),
        right: Expression::symbol("6mm"),
        steps: vec![
            Step::by_rule("given", BTreeMap::new()),
            Step::Same(Expression::symbol("3mm")),
            Step::Replace {
                op: "+".into(),
                steps: vec![0, 2],
            },
            Step::Flip(3),
            Step::Chain(4, 1),
            Step::External {
                id: 1,
                claim: Claim::distinct(
                    Expression::binary("+", Expression::symbol("6mm"), Expression::symbol("3mm")),
                    Expression::symbol("1cm"),
                ),
            },
            Step::Contradiction {
                equal_step: 5,
                distinct_step: 6,
            },
        ],
    });
    assert!(verify_proof(&s, &script)
        .unwrap_err()
        .to_string()
        .contains("does not accept external premises"));

    let verified = pythagoras_core::verify_proof_with_external(&s, &script).unwrap();
    assert!(!verified.has_contradiction());
    assert_eq!(verified.external_premises().len(), 1);
    assert_eq!(verified.external_premises()[0].0, 1);
    assert!(verified.render().contains("[external premise #1]"));

    // Top-level Step::External is also rejected by pure `verify_proof`.
    let mut top_ext = ProofScript::new("Top-level external");
    top_ext.push(Step::External {
        id: 1,
        claim: Claim::equal(Expression::symbol("1cm"), Expression::symbol("1cm")),
    });
    assert!(verify_proof(&s, &top_ext)
        .unwrap_err()
        .to_string()
        .contains("does not accept external premises"));
    assert!(pythagoras_core::verify_proof_with_external(&s, &top_ext).is_ok());

    // 2. Duplicate external premise IDs are rejected.
    let mut dup = ProofScript::new("Duplicate ID");
    dup.push(Step::External {
        id: 7,
        claim: Claim::equal(Expression::symbol("1cm"), Expression::symbol("1cm")),
    });
    dup.push(Step::External {
        id: 7,
        claim: Claim::equal(Expression::symbol("3mm"), Expression::symbol("3mm")),
    });
    assert!(pythagoras_core::verify_proof_with_external(&s, &dup)
        .unwrap_err()
        .to_string()
        .contains("used more than once"));

    // 3. Free proof variables inside Step::External are rejected (must be ground).
    let mut free_var = ProofScript::new("Free var");
    free_var.add_var("A", "Amount").unwrap();
    free_var.push(Step::External {
        id: 1,
        claim: Claim::equal(Expression::var("A"), Expression::var("A")),
    });
    assert!(pythagoras_core::verify_proof_with_external(&s, &free_var).is_err());

    // 4. Kind mismatch inside Step::External is rejected.
    let mut bad_kind = ProofScript::new("Bad kind");
    bad_kind.push(Step::External {
        id: 1,
        claim: Claim::equal(Expression::symbol("1cm"), Expression::symbol("other")),
    });
    assert!(pythagoras_core::verify_proof_with_external(&s, &bad_kind)
        .unwrap_err()
        .to_string()
        .contains("different kinds"));
}

#[test]
fn subproof_error_paths_and_symbol_kind() {
    let mut s = Space::new("SubproofTest");
    s.add_kind("T").unwrap();
    s.add_symbol("a", "T").unwrap();
    s.add_symbol("b", "T").unwrap();

    // Space::symbol_kind returns declared kinds directly.
    assert_eq!(s.symbol_kind("a"), Some("T"));
    assert_eq!(s.symbol_kind("missing"), None);

    // Nested ProveDistinct error preserves full step_path [1, 2] and formats `Step 1.2:`.
    let mut nested = ProofScript::new("Nested error");
    nested.push(Step::ProveDistinct {
        left: Expression::symbol("a"),
        right: Expression::symbol("b"),
        steps: vec![
            Step::Same(Expression::symbol("a")),
            Step::ByRule {
                rule: "bogus_rule".into(),
                bindings: BTreeMap::new(),
                because_of: vec![],
            },
        ],
    });
    let err = verify_proof(&s, &nested).unwrap_err();
    assert_eq!(err.step, Some(1));
    assert_eq!(err.step_path, vec![1, 2]);
    assert!(err.to_string().starts_with("Step 1.2:"), "{err}");
}

#[test]
fn core_source_contains_zero_float_types() {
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
