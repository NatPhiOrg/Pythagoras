//! End-to-end integration tests for `pythagoras-lang` (Layer 2 `.ptg` language).
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::fs;
use std::path::Path;

use pythagoras_lang::{compact_source, expand_source, run_source, Value};

#[test]
fn all_example_ptg_files_run_and_verify_cleanly() {
    let examples_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("examples");

    let arith_src = fs::read_to_string(examples_dir.join("grained_arithmetic.ptg")).unwrap();
    let arith_report = run_source(&arith_src).unwrap();
    assert_eq!(arith_report.checks_passed, 8);
    assert_eq!(arith_report.outputs.first().map(String::as_str), Some("7a"));
    assert!(arith_report.outputs.iter().any(|l| l == "1a + 1b"));
    assert!(arith_report.outputs.iter().any(|l| l == "-1a"));
    assert!(arith_report.outputs.iter().any(|l| l == "down"));
    assert!(arith_report.outputs.iter().any(|l| l == "12px^2"));
    assert!(arith_report.outputs.iter().any(|l| l == "15000px"));
    assert!(arith_report.outputs.iter().any(|l| l == "47/10 px/tick"));
    assert!(arith_report.outputs.iter().any(|l| l == "20/40"));
    assert!(arith_report.outputs.iter().any(|l| l == "1/2"));
    assert!(arith_report.outputs.iter().any(|l| l == "50000px"));

    let switches_src = fs::read_to_string(examples_dir.join("two_light_switches.ptg")).unwrap();
    let switches_report = run_source(&switches_src).unwrap();
    assert_eq!(switches_report.proofs.len(), 1);
    assert_eq!(switches_report.contradiction_count(), 0);
    let rendered = switches_report.proofs[0].render();
    assert!(rendered.contains("different tree structure"));
    assert!(rendered.contains("effect(flip_A then flip_B) = effect(flip_B then flip_A)"));

    let cancel_src = fs::read_to_string(examples_dir.join("cancellation_proof.ptg")).unwrap();
    let cancel_report = run_source(&cancel_src).unwrap();
    assert_eq!(cancel_report.proofs.len(), 2);
    assert_eq!(cancel_report.contradiction_count(), 0);
    assert!(cancel_report.proofs[0].render().contains("step 2: x = 4a"));
    let p2 = cancel_report.proofs[1].render();
    assert!(p2.contains("step 1: 1 + 1 != 1"));
    assert!(p2.contains("assumption: 1 + 1 = 1  [by temporary assumption]"));
    assert!(p2.contains("step 2: 1 + 1 != 0"));
}

#[test]
fn standalone_grained_math_works_without_a_grains_block() {
    let src = r#"
        let x = 3a + 4a
        let y = 1a + 1b
        let d = apply (4a - 5a) to 5a
        check x == 7a
        check y == 1a + 1b
        check d == 4a
    "#;
    let report = run_source(src).unwrap();
    assert_eq!(report.checks_passed, 3);
    assert_eq!(
        report.bindings.get("x").map(ToString::to_string).as_deref(),
        Some("7a")
    );
    assert!(matches!(report.bindings.get("d"), Some(Value::Amount(_))));
}

#[test]
fn decimal_fractions_and_ambiguous_zero_law_grouping_are_rejected_clearly() {
    let dec_err = run_source("let x = 4.7\n").unwrap_err();
    assert_eq!(dec_err.line, Some(1));
    assert!(dec_err.to_string().contains("Decimal fractions"));

    let group_err = run_source(
        r#"
        space "Trees"
        {
          kind Tree
          symbols:
            a, b, c : Tree
          op infix ★ : (Tree, Tree) -> Tree
          rule bad: a ★ b ★ c = a
        }
        "#,
    )
    .unwrap_err();
    assert!(group_err.to_string().contains("Ambiguous grouping"));
    assert!(group_err.to_string().contains("parentheses"));
}

#[test]
fn grains_block_catches_zero_typos_and_general_for_proofs_work() {
    let typo_err = run_source(
        r#"
        grains
        {
          base px
          1mm = 1000px
        }
        let bad = 0mn
        "#,
    )
    .unwrap_err();
    assert!(typo_err.to_string().contains("\"mn\""));

    // General schematic proof with `for (A: Amount, B: Amount, C: Amount)` and `by replace`.
    let general = r#"
        prove (((A + B) + C) = (C + (B + A))) in "Grained Arithmetic" for (A: Amount, B: Amount, C: Amount)
        {
          1. ((A + B) + C) = (C + (A + B))   by order (A = (A + B), B = C)
          2. C = C                           by same
          3. (A + B) = (B + A)               by order (A = A, B = B)
          4. (C + (A + B)) = (C + (B + A))   by replace + on (line 2, line 3)
          5. ((A + B) + C) = (C + (B + A))   by chain on (line 1, line 4)

          Conclusion: (((A + B) + C) = (C + (B + A))) from line 5
        }
    "#;
    let report = run_source(general).unwrap();
    assert_eq!(report.proofs.len(), 1);
    assert!(report.proofs[0]
        .render()
        .contains("step 5: (A + B) + C = C + (B + A)"));

    // Writing a claim that does not match what the reason actually proved is caught cleanly.
    let bad_claim = r#"
        prove ((0 + 1) = 1) in "Grained Arithmetic"
        {
          1. 1 = (0 + 1)   by add_zero_left (A = 1)
          Conclusion: ((0 + 1) = 1) from line 1
        }
    "#;
    let mismatch = run_source(bad_claim).unwrap_err();
    assert!(mismatch.to_string().contains("Step 1 claims"));
    assert!(mismatch.to_string().contains("actually proved"));

    // A mismatched claim inside a `by contradiction` subproof is caught too.
    let bad_sub = r#"
        prove ((1 + 1) != 0) in "Grained Arithmetic"
        {
          1. (1 + 1) != 0   by contradiction
             assuming (1 + 1) = 0
          {
            1. 0 = 1           by no_cancel_to_zero (A = 1, B = 1) because of assumption
            2. 0 != 1          by zero_isnt_one
            3. contradiction   by conflict on lines 1, 2
          }
          Conclusion: ((1 + 1) != 0) from line 1
        }
    "#;
    let sub_err = run_source(bad_sub).unwrap_err();
    assert!(sub_err.to_string().contains("Step 1 claims"));
    assert!(sub_err.to_string().contains("actually proved (1 = 0)"));

    // Unproved stated goal is caught cleanly.
    let missing_goal = r#"
        prove ((1 + 1) != 0) in "Grained Arithmetic"
        {
          1. 0 = 0   by same
          Conclusion: from 1
        }
    "#;
    let goal_err = run_source(missing_goal).unwrap_err();
    assert!(goal_err
        .to_string()
        .contains("did not establish and cite its stated goal"));

    // Compact <-> expand round-trip for proofs produces valid .ptg files plus glossary and natural prepositions.
    let examples_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("examples");
    let cancel_src = fs::read_to_string(examples_dir.join("cancellation_proof.ptg")).unwrap();

    let compacted = compact_source(&cancel_src).unwrap();
    assert!(compacted.contains("starts with \"Grained Arithmetic\""));
    assert!(compacted.contains("symbols:"));
    assert!(compacted.contains("1. by contradiction assuming (1 + 1) = 1"));
    assert!(compacted.contains("2. by flip 1"));
    assert!(compacted.contains("Conclusion: from 1, 2"));
    let compacted_report = run_source(&compacted).unwrap();
    assert_eq!(compacted_report.proofs.len(), 2);

    let expanded = expand_source(&compacted).unwrap();
    assert!(expanded.contains("# Terms & Rules Used"));
    assert!(expanded.contains("add_zero_left: 0 + A = A"));
    assert!(expanded.contains("zero_isnt_one: 0 != 1"));
    assert!(expanded.contains("by flip on line 1"));
    assert!(expanded.contains("by chain on (assumption, line 2)"));
    assert!(expanded.contains("because of line 3"));
    assert!(expanded.contains("by conflict on lines 4, 5"));
    assert!(expanded.contains("assuming (1 + 1) = 1"));
    assert!(expanded.contains("Conclusion: ((1 + 1) != 1) from line 1"));
    let expanded_report = run_source(&expanded).unwrap();
    assert_eq!(expanded_report.proofs.len(), 2);

    // Arithmetic expansion shows inline values, unit conversions, simplify factors, and repeat traces.
    let arith_src = fs::read_to_string(examples_dir.join("grained_arithmetic.ptg")).unwrap();
    let arith_expanded = expand_source(&arith_src).unwrap();
    assert!(arith_expanded.contains("# = 7a"));
    assert!(arith_expanded.contains("# = -1a (direction: down)"));
    assert!(arith_expanded.contains("# = 10000px + 5000px = 15000px"));
    assert!(arith_expanded.contains("# = 1/2 (dropped factor: 20)"));
    assert!(arith_expanded.contains("#   step 5: 50000px"));
    assert!(arith_expanded.contains("# OK: 20 * 2 == 1 * 40 (both 40)"));
    let arith_rechecked = run_source(&arith_expanded).unwrap();
    assert_eq!(arith_rechecked.checks_passed, 8);
}

#[test]
fn audit_fixes_cover_precedence_prefix_ops_step_numbers_and_human_errors() {
    // Fix 1: error inside `by contradiction` reports exact 1-based user line numbers (no +1 shift).
    let bad_chain = r#"
        prove ((1 + 1) != 1) in "Grained Arithmetic"
        {
          1. (1 + 1) != 1   by contradiction
             assuming (1 + 1) = 1
          {
            1. (0 + 1) = 1         by add_zero_left (A = 1)
            2. (1 + 1) = (0 + 1)   by chain on (assumption, line 1)
          }
          Conclusion: from 1
        }
    "#;
    let chain_err = run_source(bad_chain).unwrap_err();
    assert!(chain_err.to_string().contains("the temporary assumption"));
    assert!(chain_err.to_string().contains("step 1"));
    assert!(!chain_err.to_string().contains("step 2"));

    // Fix 2: `simplify` works cleanly on either side of `+`.
    let simp_arith = r#"
        let a = simplify (20 / 40) + (1 / 2)
        let b = (1 / 2) + simplify (20 / 40)
        check a == 2 / 2
        check b == 2 / 2
    "#;
    let simp_report = run_source(simp_arith).unwrap();
    assert_eq!(simp_report.checks_passed, 2);

    // Fix 3: custom symbolic prefix operations like `~` parse and verify cleanly.
    let prefix_space = r#"
        space "Bits"
        {
          kind Bit
          symbols:
            zero, one : Bit
          op prefix ~ : (Bit) -> Bit
          rule flip_zero: ~zero = one
        }

        prove (~zero = one) in "Bits"
        {
          1. ~zero = one   by flip_zero
          Conclusion: (~zero = one) from line 1
        }
    "#;
    let prefix_report = run_source(prefix_space).unwrap();
    assert_eq!(prefix_report.proofs.len(), 1);

    // Fix 5: parser errors never leak raw Rust enum names like `Word(...)` or `RBrace`.
    let parse_err = run_source("let x = +\n").unwrap_err();
    let msg = parse_err.to_string();
    assert!(msg.contains("end of line"));
    assert!(!msg.contains("Newline"));

    // Strict Amount vs Difference separation + unary `+` for signed differences.
    let signed_ok = r#"
        let net = (-3a) + (+4a)
        let scaled = (-3) * (+4px)
        let rate_neg = 10px / (-5tick)
        let zero_rate = 0px / 10tick
        check net == +1a
        check scaled == -12px
        check rate_neg != (-10px) / 5tick
        check same_proportion(rate_neg, (-10px) / 5tick)
        check simplify rate_neg == (-2px) / 1tick
        check zero_rate + (5px / 10tick) == 5px / 10tick
    "#;
    let signed_report = run_source(signed_ok).unwrap();
    assert_eq!(signed_report.checks_passed, 6);

    let mix_err = run_source("let bad = -3a + 4a\n").unwrap_err();
    assert!(mix_err.to_string().contains("apply"));
    assert!(mix_err.to_string().contains("(+4a)"));

    let neg_scale_err = run_source("let bad = (-3) * 4px\n").unwrap_err();
    assert!(neg_scale_err.to_string().contains("(+4px)"));

    // Late `grains` block after arithmetic is rejected cleanly.
    let late_grains = r#"
        let x = 1mm
        grains
        {
          base px
          1mm = 1000px
        }
    "#;
    let late_err = run_source(late_grains).unwrap_err();
    assert!(late_err.to_string().contains("must appear before"));

    // Multi-line `if ... then ...` rule in a `space` parses and verifies cleanly.
    let multiline_rule = r#"
        space "Multi"
        {
          kind Thing
          symbols:
            a, b : Thing
          rule step_rule (X: Thing, Y: Thing):
            if X = Y
            then Y = X
          rule given: a = b
        }

        prove (b = a) in "Multi"
        {
          1. a = b   by given
          2. b = a   by step_rule (X = a, Y = b) because of line 1
          Conclusion: (b = a) from line 2
        }
    "#;
    let multi_report = run_source(multiline_rule).unwrap();
    assert_eq!(multi_report.proofs.len(), 1);
}

#[test]
fn lang_source_contains_zero_float_types() {
    let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for entry in fs::read_dir(&src_dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|s| s.to_str()) == Some("rs") {
            let text = fs::read_to_string(&path).unwrap();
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
