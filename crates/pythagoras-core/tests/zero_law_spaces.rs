//! Integration tests for `pythagoras-core` (Layer 0 zero-law algebraic floor).
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::collections::BTreeMap;

use pythagoras_core::{
    verify_proof, ErrorCategory, Expression, Fact, Notation, ProofScript, Space, Step,
};

fn vars(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs.iter().map(|(k, v)| ((*k).to_string(), (*v).to_string())).collect()
}

fn bind(pairs: &[(&str, Expression)]) -> BTreeMap<String, Expression> {
    pairs.iter().map(|(k, v)| ((*k).to_string(), v.clone())).collect()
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

    let left_grouped = Expression::binary("★", Expression::binary("★", a.clone(), b.clone()), c.clone());
    let right_grouped = Expression::binary("★", a.clone(), Expression::binary("★", b.clone(), c.clone()));
    let swapped = Expression::binary("★", b.clone(), a.clone());

    // Grouping and order are structurally distinct when no rules are declared.
    assert_ne!(left_grouped, right_grouped);
    assert_ne!(Expression::binary("★", a.clone(), b.clone()), swapped);

    // Clear parentheses make grouping unmistakable to human readers.
    assert_eq!(trees.format_expr(&left_grouped), "(a ★ b) ★ c");
    assert_eq!(trees.format_expr(&right_grouped), "a ★ (b ★ c)");

    // Reflexivity (`Same`) works with zero declared laws.
    let mut script = ProofScript::new("A tree equals itself");
    script.push(Step::Same(left_grouped.clone()));
    let verified = verify_proof(&trees, &script).unwrap();
    assert_eq!(
        verified.conclusion(),
        Some(&Fact::Equal {
            left: left_grouped.clone(),
            right: left_grouped,
            kind: "Tree".into(),
        })
    );

    // Attempting to invoke an undeclared grouping rule fails cleanly in plain English.
    let mut bad = ProofScript::new("Sneak in associativity");
    bad.push(Step::ByRule {
        rule: "grouping".into(),
        bindings: bind(&[("A", a), ("B", b), ("C", c)]),
    });
    let err = verify_proof(&trees, &bad).unwrap_err();
    assert_eq!(err.category, ErrorCategory::NotDeclared);
    assert_eq!(err.step, Some(1));
    assert!(err.to_string().contains("not declared"));
}

#[test]
fn non_commutative_clifford_space_checks_anti_commutation() {
    let mut clifford = Space::new("Plane Blades");
    clifford.add_kind("Blade").unwrap();
    clifford.add_symbol("e1", "Blade").unwrap();
    clifford.add_symbol("e2", "Blade").unwrap();
    clifford
        .add_op("·", vec!["Blade".into(), "Blade".into()], "Blade", Notation::Infix)
        .unwrap();
    clifford
        .add_op("-", vec!["Blade".into()], "Blade", Notation::Prefix)
        .unwrap();

    let e1 = Expression::symbol("e1");
    let e2 = Expression::symbol("e2");
    let e1_e2 = Expression::binary("·", e1.clone(), e2.clone());
    let e2_e1 = Expression::binary("·", e2.clone(), e1.clone());
    let neg_e2_e1 = Expression::unary("-", e2_e1.clone());

    clifford
        .add_rule("anti_commute", BTreeMap::new(), e1_e2.clone(), neg_e2_e1.clone())
        .unwrap();
    clifford
        .add_distinct("order_matters", BTreeMap::new(), e1_e2.clone(), e2_e1.clone())
        .unwrap();

    assert_eq!(clifford.format_expr(&neg_e2_e1), "-(e2 · e1)");

    let mut script = ProofScript::new("Flip anti-commutation and check distinctness");
    let s1 = script.push(Step::ByRule { rule: "anti_commute".into(), bindings: BTreeMap::new() });
    let s2 = script.push(Step::Flip(s1));
    let _s3 = script.push(Step::ByDistinct { rule: "order_matters".into(), bindings: BTreeMap::new() });
    let verified = verify_proof(&clifford, &script).unwrap();

    assert_eq!(
        verified.facts[s2 - 1],
        Fact::Equal { left: neg_e2_e1, right: e1_e2.clone(), kind: "Blade".into() }
    );
    assert_eq!(
        verified.conclusion(),
        Some(&Fact::Distinct { left: e1_e2, right: e2_e1, kind: "Blade".into() })
    );
}

#[test]
fn declared_associative_commutative_space_proves_reordering() {
    let mut add_space = Space::new("Everyday Addition");
    add_space.add_kind("Amount").unwrap();
    add_space
        .add_op("+", vec!["Amount".into(), "Amount".into()], "Amount", Notation::Infix)
        .unwrap();

    let va = Expression::var("A");
    let vb = Expression::var("B");
    let vc = Expression::var("C");

    // Explicitly declare grouping (associativity) and order (commutativity).
    add_space
        .add_rule(
            "grouping",
            vars(&[("A", "Amount"), ("B", "Amount"), ("C", "Amount")]),
            Expression::binary("+", Expression::binary("+", va.clone(), vb.clone()), vc.clone()),
            Expression::binary("+", va.clone(), Expression::binary("+", vb.clone(), vc.clone())),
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

    // Prove (A + B) + C = C + (B + A) for any amounts A, B, C.
    let mut script = ProofScript::new("Reverse three combined amounts")
        .with_var("A", "Amount")
        .with_var("B", "Amount")
        .with_var("C", "Amount");

    let ab = Expression::binary("+", va.clone(), vb.clone());
    let ba = Expression::binary("+", vb.clone(), va.clone());

    // Step 1: (A + B) + C = C + (A + B)  [by order]
    let s1 = script.push(Step::ByRule {
        rule: "order".into(),
        bindings: bind(&[("A", ab.clone()), ("B", vc.clone())]),
    });
    // Step 2: C = C                      [by same]
    let s2 = script.push(Step::Same(vc.clone()));
    // Step 3: A + B = B + A              [by order]
    let s3 = script.push(Step::ByRule {
        rule: "order".into(),
        bindings: bind(&[("A", va.clone()), ("B", vb.clone())]),
    });
    // Step 4: C + (A + B) = C + (B + A)  [by replace + (step 2, step 3)]
    let s4 = script.push(Step::Replace { op: "+".into(), steps: vec![s2, s3] });
    // Step 5: (A + B) + C = C + (B + A)  [by chain (step 1, step 4)]
    let _s5 = script.push(Step::Chain(s1, s4));

    let verified = verify_proof(&add_space, &script).unwrap();
    let expected_left = Expression::binary("+", ab, vc.clone());
    let expected_right = Expression::binary("+", vc, ba);
    assert_eq!(
        verified.conclusion(),
        Some(&Fact::Equal {
            left: expected_left,
            right: expected_right,
            kind: "Amount".into(),
        })
    );

    let rendered = verified.render(&add_space);
    assert!(rendered.contains("step 5: (A + B) + C = C + (B + A)"));
}

#[test]
fn non_contradiction_catches_zero_equals_one_collapse() {
    let mut broken = Space::new("Collapsed World");
    broken.add_kind("Amount").unwrap();
    broken.add_symbol("0", "Amount").unwrap();
    broken.add_symbol("1", "Amount").unwrap();

    let zero = Expression::symbol("0");
    let one = Expression::symbol("1");

    // Absence is not presence: 0 != 1.
    broken
        .add_distinct("absence_not_presence", BTreeMap::new(), zero.clone(), one.clone())
        .unwrap();
    // Suppose a bad rule tries to collapse 1 = 0.
    broken
        .add_rule("bad_collapse", BTreeMap::new(), one.clone(), zero.clone())
        .unwrap();

    let mut script = ProofScript::new("Detect 0 = 1 contradiction");
    let s1 = script.push(Step::ByRule { rule: "bad_collapse".into(), bindings: BTreeMap::new() });
    let s2 = script.push(Step::ByDistinct {
        rule: "absence_not_presence".into(),
        bindings: BTreeMap::new(),
    });
    // Note: Contradiction accepts 1 = 0 against 0 != 1 directly (order-insensitive).
    let _s3 = script.push(Step::Contradiction { equal_step: s1, distinct_step: s2 });

    let verified = verify_proof(&broken, &script).unwrap();
    assert_eq!(
        verified.conclusion(),
        Some(&Fact::Contradiction { left: one, right: zero })
    );
    assert!(verified.render(&broken).contains("contradiction:"));
}

#[test]
fn kinds_prevent_mixing_amounts_and_differences_and_self_distinctness() {
    let mut s = Space::new("Typed Quantities");
    s.add_kind("Amount").unwrap();
    s.add_kind("Difference").unwrap();
    s.add_symbol("5 px", "Amount").unwrap();
    s.add_symbol("-1 px", "Difference").unwrap();
    s.add_op("+", vec!["Amount".into(), "Amount".into()], "Amount", Notation::Infix)
        .unwrap();

    // Mixing Amount and Difference in Amount + Amount is rejected clearly.
    let mixed = Expression::binary("+", Expression::symbol("5 px"), Expression::symbol("-1 px"));
    let err = s.check_expr(&mixed, &BTreeMap::new()).unwrap_err();
    assert_eq!(err.category, ErrorCategory::KindMismatch);
    assert!(err.to_string().contains("expects kind \"Amount\""));

    // Declaring a symbol distinct from itself is rejected immediately.
    let self_neq = s.add_distinct(
        "impossible",
        BTreeMap::new(),
        Expression::symbol("5 px"),
        Expression::symbol("5 px"),
    );
    assert_eq!(self_neq.unwrap_err().category, ErrorCategory::Mismatch);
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
