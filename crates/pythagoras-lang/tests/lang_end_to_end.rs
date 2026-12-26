//! End-to-end integration tests for `pythagoras-lang` (Layer 2 `.ptg` language).
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use pythagoras_core::{verify_proof, Expression, Fact, ProofScript, Step};
use pythagoras_lang::{
    compact_source, expand_source, grained_arithmetic_space, run_source, Session, Value,
};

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
    assert_eq!(arith_report.checks_passed, 10);
    assert_eq!(arith_report.outputs.first().map(String::as_str), Some("7a"));
    assert!(arith_report.outputs.iter().any(|l| l == "1a + 1b"));
    assert!(arith_report.outputs.iter().any(|l| l == "-1a"));
    assert!(arith_report.outputs.iter().any(|l| l == "down"));
    assert!(arith_report.outputs.iter().any(|l| l == "12px^2"));
    assert!(arith_report.outputs.iter().any(|l| l == "15000px"));
    assert!(arith_report.outputs.iter().any(|l| l == "47px/10tick"));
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
    assert!(expanded.contains("Conclusion: (1 + 1 != 1) from line 1"));
    let expanded_report = run_source(&expanded).unwrap();
    assert_eq!(expanded_report.proofs.len(), 2);

    // Arithmetic expansion shows inline values, unit conversions, simplify factors, and repeat traces.
    let arith_src = fs::read_to_string(examples_dir.join("grained_arithmetic.ptg")).unwrap();
    let arith_expanded = expand_source(&arith_src).unwrap();
    assert!(arith_expanded.contains("# = 7a"));
    assert!(arith_expanded.contains("# = -1a (Difference, direction: down)"));
    assert!(arith_expanded.contains("# = 10000px + 5000px = 15000px"));
    assert!(arith_expanded.contains("# = 1/2 (dropped factor: 20)"));
    assert!(arith_expanded.contains("#   step 5: 50000px"));
    assert!(arith_expanded.contains("# OK: 20 * 2 == 1 * 40 (both 40)"));
    let arith_rechecked = run_source(&arith_expanded).unwrap();
    assert_eq!(arith_rechecked.checks_passed, 10);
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

    // Exact Amount -> Difference widening in +, -, and * (preserving all grains and recorded zeros),
    // while keeping comparisons, apply, and non-negative-only operations strictly checked.
    let widened_ok = r#"
        check -3a + 4a == +1a
        check (-3) * 4px == -12px
        check (3px - 1px) * 2px == 3px * 2px - 1px * 2px
        check 100 - 30 - 20 == 100 - (30 + 20)
        check 100 + 50 - 30 + 20 == +140
        check +131385 - 13113 + -13513 == +104759
        check (3a + 233e + 22) - (4t - 4e) == +22 + 3a + 237e - 4t
        check -4e + 4t == 4t - 4e
        check 5px + (-5px) + 0tick == +0px + 0tick
        check (0px + 3) * (-4tick) == +0px·tick - 12tick
        check sum of [5px, -1px, 3px] == +7px
        let x = 5px
        let h = 2px
        check (x - h) * (x + h) == x * x - h * h
        check repeat 3 times from 2px with v -> v - 1px == -1px
    "#;
    assert_eq!(run_source(widened_ok).unwrap().checks_passed, 13);

    // Strict boundaries remain intact: comparisons, apply target, repeat count, indexing, measure, cancel.
    assert!(run_source("check +4px == 4px\n")
        .unwrap_err()
        .to_string()
        .contains("Cannot compare Difference (+4px) with Amount (4px)"));
    let ord_err = run_source("check 1px + 2tick < +3px + +4tick\n")
        .unwrap_err()
        .to_string();
    assert!(ord_err.contains("non-negative Amount (1px + 2tick) against signed Difference"));
    assert!(ord_err.contains("+(1px + 2tick)"));
    assert!(run_source("show apply (-6px) to 5px\n").is_err());
    assert!(run_source("show apply (-3px) to (5px + -1px)\n").is_err());
    assert!(run_source("show repeat (+2) times from 5px with x -> x - 1px\n").is_err());
    assert!(run_source("show [1, 2][+1]\n").is_err());
    assert!(run_source("show measure 7mm by +2mm\n").is_err());
    assert!(run_source("show cancel +2 in (2/4)\n").is_err());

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
fn layer_2b_examples_functions_extensions_lists_and_repl_session_work() {
    let examples_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("examples");

    // 1. All three new Layer 2B flagship examples run, check, compact, and expand cleanly!
    for (filename, expected_checks) in [
        ("rational_geometry.ptg", 7usize),
        ("algebraic_extensions.ptg", 9usize),
        ("vectors_and_automata.ptg", 8usize),
    ] {
        let src = fs::read_to_string(examples_dir.join(filename)).unwrap();
        let report = run_source(&src).unwrap();
        assert_eq!(
            report.checks_passed, expected_checks,
            "check count mismatch in {filename}"
        );

        let compacted = compact_source(&src).unwrap();
        assert_eq!(
            run_source(&compacted).unwrap().checks_passed,
            expected_checks
        );

        let expanded = expand_source(&compacted).unwrap();
        assert_eq!(
            run_source(&expanded).unwrap().checks_passed,
            expected_checks
        );
    }

    // 2. Recursion is rejected cleanly to guarantee finite termination.
    let rec_err = run_source(
        r#"
        define loop_forever(n) = loop_forever(n)
        let x = loop_forever(1)
        "#,
    )
    .unwrap_err();
    assert!(rec_err.to_string().contains("cannot call themselves"));

    // 3. Exact ordering checks (`<`, `>`, `<=`, `>=`) and out-of-bounds list offset errors.
    let cmp_src = r#"
        define clamp(x, hi) = if x > hi then hi else x
        check clamp(15px, 10px) == 10px
        check clamp(4px, 10px) == 4px
        check 3a < 5a
        check 5a >= 5a
        check 1 / 3 < 1 / 2
    "#;
    assert_eq!(run_source(cmp_src).unwrap().checks_passed, 5);

    let oob_err = run_source("let v = [10px, 20px]\nlet bad = v[2]\n").unwrap_err();
    assert!(oob_err.to_string().contains("valid offsets: 0..1"));

    // 4. Interactive REPL `Session` maintains state across bare expressions and definitions,
    //    allows redefining functions/extensions interactively, and hints `check` on bare comparisons.
    let mut session = Session::new().unwrap();
    assert_eq!(session.eval_input("3a + 4a").unwrap(), vec!["= 7a"]);
    assert_eq!(
        session.eval_input("define dx as dx^2 = 0").unwrap(),
        vec!["defined dx with dx^2 = 0"]
    );
    assert_eq!(
        session.eval_input("define f(x) = x * x").unwrap(),
        vec!["defined f(x)"]
    );
    assert_eq!(
        session.eval_input("f(4 + dx)").unwrap(),
        vec!["= 16 + 8*dx"]
    );
    assert_eq!(
        session.eval_input("f(5) - f(4)").unwrap(),
        vec!["= +9 (Difference, direction: up)"]
    );
    assert_eq!(
        session.eval_input("4t - 4e").unwrap(),
        vec!["= -4e + 4t (Difference)"]
    );
    // Redefining in REPL works seamlessly.
    assert_eq!(
        session.eval_input("define f(x) = x + 1").unwrap(),
        vec!["defined f(x)"]
    );
    assert_eq!(session.eval_input("f(4)").unwrap(), vec!["= 5"]);
    let bare_cmp = session.eval_input("3a + 4a == 7a").unwrap_err();
    assert!(bare_cmp.to_string().contains("check 3a + 4a == 7a"));

    // 5. Lexical scoping: caller params & loop vars NEVER leak into callees.
    let scope_src = r#"
        let k = 10px
        define add_k(x) = x + k
        define caller(k) = add_k(1px)
        check caller(999px) == 11px
        check (map [1px, 2px] with k -> add_k(k)) == [11px, 12px]
    "#;
    assert_eq!(run_source(scope_src).unwrap().checks_passed, 2);

    // 6. Strict equality transitivity & consistent return types (no silent cross-type coercion).
    let type_consistency = r#"
        define i as i^2 = -1
        let z1 = 3 + i
        let z2 = -2 + i
        let z3 = (1 / 2) + i
        check (base of z1) + (base of z2) == 1 / 1
        check combine ((base of z1) + (base of z3)) == 7 / 2
        check combine ((base of z1) + 1) == 4 / 1
        check 1 / (1 / 2) == 2 / 1
        check steps of (measure 47px by 10px) == +4
        check steps of (measure -3px by 10px) == -1
        check (steps of (measure 47px by 10px)) + (steps of (measure -3px by 10px)) == +3
    "#;
    assert_eq!(run_source(type_consistency).unwrap().checks_passed, 7);

    // Cross-type `==` and `!=` fail with clear kind names (preventing silent wrong branches).
    let kind_err = run_source("check simplify (6 / 3) == 2\n").unwrap_err();
    assert!(kind_err
        .to_string()
        .contains("Cannot compare Ratio (2/1) with Amount (2)"));
    let ext_neq_err = run_source("define i as i^2 = -1\ncheck i * i != -1\n").unwrap_err();
    assert!(ext_neq_err
        .to_string()
        .contains("Cannot compare Extension (-1 + 0*i) with Difference (-1)"));
    let guard_err =
        run_source("define i as i^2 = -1\nlet z = i * i + 1\nshow if z != 0 then 1 / z else 42\n")
            .unwrap_err();
    assert!(guard_err
        .to_string()
        .contains("Cannot compare Extension (0 + 0*i) with Amount (0)"));

    // same_proportion works inside `if` as well as `check`.
    let prop_if =
        run_source("let x = if same_proportion(2 / 4, 1 / 2) then 1 else 0\ncheck x == 1\n")
            .unwrap();
    assert_eq!(prop_if.checks_passed, 1);

    // 7. Catching the `2i` vs `2 * i` trap, reserved keywords, and duplicate zip vars.
    let glued_ext_err = run_source("define i as i^2 = -1\nlet bad = 3 + 2i\n").unwrap_err();
    assert!(glued_ext_err.to_string().contains("2 * i"));

    let reserved_err = run_source("define map(x) = x\n").unwrap_err();
    assert!(reserved_err.to_string().contains("reserved keyword"));
    let reserved_let = run_source("let map = 11\n").unwrap_err();
    assert!(reserved_let.to_string().contains("reserved keyword"));

    let dup_zip_err =
        run_source("let bad = zip [1, 2], [3, 4] with (x, x) -> x + x\n").unwrap_err();
    assert!(dup_zip_err.to_string().contains("same variable name"));

    // 8. Formatter precedence round-trip preserves `(if ...) + 3`, `(0 to 2) + (0 to 2)`,
    //    `2px * (3px / 4tick)`, and ALL 512 unreduced ratio sums `1/a + (1/b + 1/c)`.
    let prec_src = r#"
        let a = (if 1 == 1 then 2 else 9) + 3
        let b = (0 to 2) + (0 to 2)
        let c = 2px * (3px / 4tick)
        check a == 5
        check b == [0, 2, 4]
        check c == 6px^2 / 4tick
    "#;
    let prec_compact = compact_source(prec_src).unwrap();
    assert_eq!(run_source(&prec_compact).unwrap().checks_passed, 3);
    let prec_expand = expand_source(&prec_compact).unwrap();
    assert_eq!(run_source(&prec_expand).unwrap().checks_passed, 3);

    let mut ratio_lines = String::new();
    for a in 1u64..=8 {
        for b in 1u64..=8 {
            for c in 1u64..=8 {
                ratio_lines.push_str(&format!("show 1 / {a} + (1 / {b} + 1 / {c})\n"));
            }
        }
    }
    let orig_512 = run_source(&ratio_lines).unwrap().outputs;
    let compact_512 = compact_source(&ratio_lines).unwrap();
    let expand_512 = expand_source(&ratio_lines).unwrap();
    assert_eq!(run_source(&compact_512).unwrap().outputs, orig_512);
    assert_eq!(run_source(&expand_512).unwrap().outputs, orig_512);

    // 9. Option A zero unit discipline + full 4x4 grid horizontal spread check.
    let zero_src = r#"
        let z = 0px
        check z == 0px
        check z / 1tick == 0px / 1tick
        check 0px * 1tick == 0px·tick
        check 0px + 0tick == 0px + 0tick
        check 0px + (0px + 0tick) == (0px + 0px) + 0tick
        check (+0px) + (5tick - 5tick) == (0px + 5tick) - 5tick
    "#;
    assert_eq!(run_source(zero_src).unwrap().checks_passed, 6);
    assert!(run_source("let bad = [4, 5][0px]\n").is_err());
    assert!(run_source("let bad = measure 0tick by 5px\n").is_err());
    assert!(run_source("check 0px < 0tick\n").is_err());

    let mut grid_src = String::from(
        "grains { base px }\ndefine spread(p1, p2) {\n  let dx = p2[0] - p1[0]\n  let dy = p2[1] - p1[1]\n  let qx = dx * dx\n  let qy = dy * dy\n  qy / (qx + qy)\n}\n",
    );
    let mut horiz_checks = 0usize;
    for x1 in 0..4 {
        for y1 in 0..4 {
            for x2 in 0..4 {
                if x1 != x2 {
                    let dx = (x2 as i64 - x1 as i64).unsigned_abs();
                    let qx = dx * dx;
                    grid_src.push_str(&format!(
                        "check spread([{x1}px, {y1}px], [{x2}px, {y1}px]) == 0px^2 / {qx}px^2\n"
                    ));
                    horiz_checks += 1;
                }
            }
        }
    }
    assert_eq!(horiz_checks, 48);
    assert_eq!(run_source(&grid_src).unwrap().checks_passed, 48);

    // 10. Immutable file `let`, dedicated generator registry, and static validation of unused `define`.
    let rebind_err = run_source("let k = 2\ndefine f(x) = k * x\nlet k = 4\n").unwrap_err();
    assert!(rebind_err.to_string().contains("immutable"));

    let clobber_ext = run_source("define i as i^2 = -1\nlet i = 2\n").unwrap_err();
    assert!(clobber_ext.to_string().contains("generator"));

    // A variable holding an extension does NOT break an unrelated physical grain of the same name.
    let grain_vs_var = run_source(
        "grains { base z }\ndefine i as i^2 = -1\nlet z = 1 + i\nlet dist = 2z\ncheck dist == 2z\n",
    )
    .unwrap();
    assert_eq!(grain_vs_var.checks_passed, 1);

    // Unused recursive function and unused typo unit fail immediately on check.
    assert!(run_source("define unused_rec(x) = unused_rec(x)\n").is_err());
    assert!(run_source("grains { base x }\ndefine unused_typo(v) = v + 1xy\n").is_err());

    // 11. Prefix word op, `distinct` rejecting `=`, string backslash round-trip, cited proof facts,
    //     and assumption-independent subproof conflict reporting.
    let prefix_src = r#"
        space "Pre\\Test"
        {
          kind T
          symbols:
            a, nega : T
          op prefix neg : (T) -> T
          distinct d: neg(a) != nega
        }
        prove (neg(a) != nega) in "Pre\\Test"
        {
          1. by d
          Conclusion: from 1
        }
    "#;
    let pre_exp = expand_source(prefix_src).unwrap();
    assert!(pre_exp.contains("neg(a) != nega"));
    assert_eq!(run_source(&pre_exp).unwrap().proofs.len(), 1);
    let pre_comp = compact_source(&pre_exp).unwrap();
    assert_eq!(run_source(&pre_comp).unwrap().proofs.len(), 1);

    let bad_distinct =
        run_source("space \"S\" {\n  kind T\n  symbols:\n    a, b : T\n  distinct bad: a = b\n}\n")
            .unwrap_err();
    assert!(bad_distinct
        .to_string()
        .contains("must declare a distinctness"));

    let cited_src = r#"
        prove (0 != 1) in "Grained Arithmetic"
        {
          1. by zero_isnt_one
          2. by add_zero_left (A = 1)
          Conclusion: from 1
        }
    "#;
    let cited_report = run_source(cited_src).unwrap();
    assert_eq!(cited_report.proofs[0].cited_steps(), &[1]);
    assert_eq!(
        cited_report.proofs[0].cited_facts()[0].format_in(cited_report.proofs[0].proof().space()),
        "0 != 1"
    );

    let broken_subproof = r#"
        space "Broken" starts with "Grained Arithmetic"
        {
          rule collapse: 0 = 1
        }
        prove ((0 + 1) != 1) in "Broken"
        {
          1. by contradiction assuming (0 + 1) = 1
          {
            1. by collapse
            2. by zero_isnt_one
          }
          Conclusion: from 1
        }
    "#;
    let broken_report = run_source(broken_subproof).unwrap();
    assert_eq!(broken_report.contradiction_count(), 1);

    // 12. Flat 1,000-term sum returns a clean error instead of overflowing the stack,
    //     and a failed first REPL expression does not block a later `grains` block.
    let flat_sum = format!("let s = {}\n", vec!["1"; 1000].join(" + "));
    let depth_err = run_source(&flat_sum).unwrap_err();
    assert!(depth_err.to_string().contains("too many chained or nested"));

    let mut fresh_repl = Session::new().unwrap();
    assert!(fresh_repl.eval_input("missing_var").is_err());
    assert!(fresh_repl.eval_input("grains { base px }").is_ok());
    assert_eq!(fresh_repl.eval_input("3px + 4px").unwrap(), vec!["= 7px"]);

    // 13. Explicit `cancel <amount> in <ratio>`: unit-only, partial numeric, combined,
    //     bare extraction, zero numerator, resolution invariance, and expand annotations.
    let cancel_src = r#"
        grains
        {
          base px
          base tick
          1mm = 1000px
        }
        let raw = (47px / 10tick) * 10tick
        let dist_units = cancel 1tick in raw
        let dist_num = cancel 10 in raw
        let dist_both = cancel 10tick in raw
        let total_dist = combine (dist_both + 5px)

        let partial = cancel 10 in (20 / 40)
        let mm_ratio = 20mm / 40mm
        let bare_from_mm = cancel 1mm in mm_ratio
        let bare_half = cancel 20mm in mm_ratio
        let bare_zero = cancel 1px^2 in (0px^2 / 9px^2)

        check dist_units == 470px / 10
        check dist_num == 47px·tick / 1tick
        check dist_both == 47px / 1
        check total_dist == 52px / 1
        check partial == 2 / 4
        check bare_from_mm == 20 / 40
        check bare_half == 1 / 2
        check bare_zero == 0 / 9
    "#;
    assert_eq!(run_source(cancel_src).unwrap().checks_passed, 8);
    let cancel_expanded = expand_source(cancel_src).unwrap();
    assert!(cancel_expanded.contains("(cancelled: 10tick)"));
    assert_eq!(run_source(&cancel_expanded).unwrap().checks_passed, 8);
    let cancel_compacted = compact_source(&cancel_expanded).unwrap();
    assert_eq!(run_source(&cancel_compacted).unwrap().checks_passed, 8);

    // Invalid cancellations fail clearly (non-dividing factor, unit missing from numerator).
    assert!(run_source("let bad = cancel 3 in (20 / 40)\n").is_err());
    assert!(run_source("let bad = cancel 1tick in (47px / 10tick)\n").is_err());
}

#[test]
fn review_iii_depth_ordering_and_extension_regressions() {
    // (a) Nested sums (48 x 24) and long postfix indexing ([1][0][0]...) hit the AST height cap
    //     cleanly instead of overflowing the stack.
    let mut nested_sum = "1".to_string();
    let tail = " + 1".repeat(24);
    for _ in 0..48 {
        nested_sum = format!("({nested_sum}{tail})");
    }
    assert!(run_source(&format!("show {nested_sum}\n")).is_err());

    let deep_index = format!("show [1]{}\n", "[0]".repeat(1200));
    assert!(run_source(&deep_index).is_err());

    // (b) 100 chained unary `+` signs round-trip cleanly through expand and compact.
    let unary_chain = format!("let u = {}1\ncheck u == +1\n", "+".repeat(100));
    let unary_expanded = expand_source(&unary_chain).unwrap();
    assert_eq!(run_source(&unary_expanded).unwrap().checks_passed, 1);
    let unary_compacted = compact_source(&unary_expanded).unwrap();
    assert_eq!(run_source(&unary_compacted).unwrap().checks_passed, 1);

    // (c) Ordering incompatible domains (0px < 1tick, 0px < 0tick, 1px < 2px + 1tick) fails cleanly,
    //     while matching multi-grain domains (1px + 0tick < 2px + 1tick) succeed.
    assert!(run_source("check 0px < 1tick\n").is_err());
    assert!(run_source("check 0px < 0tick\n").is_err());
    assert!(run_source("check 1px < 2px + 1tick\n").is_err());
    assert!(run_source("check +0px < +1tick\n").is_err());
    assert_eq!(
        run_source("check 1px + 0tick < 2px + 1tick\ncheck +(1px + 0tick) < +(2px + 1tick)\n")
            .unwrap()
            .checks_passed,
        2
    );

    // (d) `define i as i^2 = -1` cannot precede `grains { ... }` and cannot shadow an earlier grain.
    assert!(run_source("define i as i^2 = -1\ngrains { base px }\n").is_err());
    assert!(run_source(
        "define distance(x) = x * 1i\nshow distance(3)\ndefine i as i^2 = -1\nshow distance(3)\n"
    )
    .is_err());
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

    let mut script = ProofScript::new("Verify zero identity, distinctness, and cancellation");
    script.add_var("A", "Amount").unwrap();

    let mut bind_a = BTreeMap::new();
    bind_a.insert("A".into(), va.clone());

    let s1 = script.push(Step::by_rule("add_zero_right", bind_a.clone()));
    let s2 = script.push(Step::by_rule("add_zero_left", bind_a));
    let s3 = script.push(Step::Flip(s2));
    let s4 = script.push(Step::Chain(s1, s3));
    let s5 = script.push(Step::by_rule("zero_isnt_one", BTreeMap::new()));
    let s6 = script.push(Step::by_rule("given", BTreeMap::new()));
    let mut bind_cancel = BTreeMap::new();
    bind_cancel.insert("A".into(), x.clone());
    bind_cancel.insert("B".into(), four_a.clone());
    bind_cancel.insert("C".into(), three_a);
    let s7 = script.push(Step::by_rule_because("cancel_add", bind_cancel, vec![s6]));

    let one_plus_one = Expression::binary("+", one.clone(), one.clone());
    let mut bind_no_zero = BTreeMap::new();
    bind_no_zero.insert("A".into(), one.clone());
    bind_no_zero.insert("B".into(), one.clone());
    let s8 = script.push(Step::ProveDistinct {
        left: one_plus_one.clone(),
        right: zero.clone(),
        steps: vec![
            Step::by_rule_because("no_cancel_to_zero", bind_no_zero, vec![0]),
            Step::by_rule("zero_isnt_one", BTreeMap::new()),
            Step::Contradiction {
                equal_step: 1,
                distinct_step: 2,
            },
        ],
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
        Some(&Fact::Distinct {
            left: zero.clone(),
            right: one,
            kind: "Amount".into()
        })
    );
    assert_eq!(
        verified.fact(s7),
        Some(&Fact::Equal {
            left: x,
            right: four_a,
            kind: "Amount".into()
        })
    );
    assert_eq!(
        verified.fact(s8),
        Some(&Fact::Distinct {
            left: one_plus_one,
            right: zero,
            kind: "Amount".into()
        })
    );
}

#[test]
fn review_iv_limits_formatting_contradictions_and_hygiene_regressions() {
    // 1. Expand comment parenthesizes multi-term operands in binary subtraction (no false equation).
    let sub_src = r#"
        grains {
          base mm
          base tick
          1cm = 10mm
        }
        let d = 1cm - (2mm + 3tick)
    "#;
    let expanded = expand_source(sub_src).unwrap();
    assert!(
        expanded.contains("= 10mm - (2mm + 3tick) = +8mm - 3tick"),
        "Expected parenthesized right operand in expand output, got:\n{expanded}"
    );
    assert!(
        !expanded.contains("10mm - 2mm + 3tick"),
        "False unparenthesized intermediate equation appeared:\n{expanded}"
    );

    // 2. Difference always displays its leading sign (+0, +0px, +0px + 2tick), distinct from Amount.
    let diff_src = r#"
        show 0
        show 0 - 0
        show 0px
        show 1px - 1px
        show 0px + 2tick
        show (+0px) + (+2tick)
    "#;
    let diff_report = run_source(diff_src).unwrap();
    assert_eq!(
        diff_report.outputs,
        vec!["0", "+0", "0px", "+0px", "0px + 2tick", "+0px + 2tick"]
    );

    // 3. Contradiction warnings surface in `expand_source` (preserving round-trip) and make
    //    `ptg check` exit non-zero with exact step alerts.
    let broken_src = r#"
        space "BrokenSpace" starts with "Grained Arithmetic" {
          rule collapse: 0 = 1
        }
        prove (0 != 0) in "BrokenSpace" {
          1. 0 != 0  by contradiction assuming 0 = 0 {
            1. 0 = 1   by collapse
            2. 0 != 1  by zero_isnt_one
            3. contradiction  by conflict on lines 1, 2
          }
          Conclusion: (0 != 0) from line 1
        }
    "#;
    let broken_expanded = expand_source(broken_src).unwrap();
    assert!(
        broken_expanded.contains("# WARNING: Contradiction detected")
            && broken_expanded.contains("step 1"),
        "Expected contradiction warning in expanded output, got:\n{broken_expanded}"
    );
    // Expanded output with `# WARNING:` comments must still parse and verify cleanly.
    let re_report = run_source(&broken_expanded).unwrap();
    assert_eq!(re_report.contradiction_count(), 1);

    let tmp_dir = std::env::temp_dir();
    let broken_file = tmp_dir.join(format!("pythagoras_broken_{}.ptg", std::process::id()));
    std::fs::write(&broken_file, broken_src).unwrap();
    let bin = env!("CARGO_BIN_EXE_ptg");
    let check_out = std::process::Command::new(bin)
        .args(["check", broken_file.to_str().unwrap()])
        .output()
        .unwrap();
    let _ = std::fs::remove_file(&broken_file);
    assert!(
        !check_out.status.success(),
        "`ptg check` must exit non-zero on contradictions"
    );
    let stderr = String::from_utf8_lossy(&check_out.stderr);
    assert!(
        stderr.contains("CONTRADICTION ALERT") && stderr.contains("step 1"),
        "Expected CONTRADICTION ALERT with step location on stderr, got:\n{stderr}"
    );

    // 4. Runtime list depth cap stops `x -> [x]` and DAG `x -> [x, x]` cleanly without stack overflow.
    let deep_list_err = run_source("show repeat 60000 times from 0 with x -> [x]\n").unwrap_err();
    assert!(
        deep_list_err.to_string().contains("List nesting depth"),
        "Unexpected error: {deep_list_err}"
    );
    let dag_list_err = run_source("show repeat 80 times from 0 with x -> [x, x]\n").unwrap_err();
    assert!(
        dag_list_err.to_string().contains("List nesting depth"),
        "Unexpected error: {dag_list_err}"
    );

    // 5. Symbolic expression depth & contradiction subproof nesting caps prevent stack overflow.
    let deep_prefix = format!(
        "space \"S\" {{\n  kind T\n  symbols:\n    a : T\n  op prefix - : (T) -> T\n  rule r: {}a = a\n}}\n",
        "- ".repeat(300)
    );
    assert!(run_source(&deep_prefix)
        .unwrap_err()
        .to_string()
        .contains("too many chained or nested"));

    let mut deep_call = "a".to_string();
    for _ in 0..300 {
        deep_call = format!("f({deep_call})");
    }
    let deep_sym_call = format!(
        "space \"S\" {{\n  kind T\n  symbols:\n    a : T\n  op call f : (T) -> T\n  rule r: {deep_call} = a\n}}\n"
    );
    assert!(run_source(&deep_sym_call)
        .unwrap_err()
        .to_string()
        .contains("too many chained or nested"));

    let mut deep_sub = String::from("prove (0 != 1) in \"Grained Arithmetic\" {\n");
    for _ in 0..70 {
        deep_sub.push_str("1. by contradiction assuming 0 = 1 {\n");
    }
    deep_sub.push_str("1. by zero_isnt_one\n");
    for _ in 0..70 {
        deep_sub.push_str("}\n");
    }
    deep_sub.push_str("Conclusion: from 1\n}\n");
    assert!(run_source(&deep_sub)
        .unwrap_err()
        .to_string()
        .contains("Contradiction subproof nesting"));

    // 6. Acyclic function call chain depth cap stops stack overflow cleanly.
    let mut chain_src = String::from("define f0(x) = x + 1\n");
    for i in 1..=70 {
        chain_src.push_str(&format!("define f{i}(x) = f{}(x)\n", i - 1));
    }
    chain_src.push_str("show f70(0)\n");
    let call_err = run_source(&chain_src).unwrap_err();
    assert!(
        call_err.to_string().contains("Function call depth"),
        "Unexpected error: {call_err}"
    );

    // 7. Parser/formatter op-name hygiene rejects unroundtrippable declarations.
    let bad_call_op =
        run_source("space \"S\" {\n  kind K\n  op call + : (K, K) -> K\n}\n").unwrap_err();
    assert!(bad_call_op
        .to_string()
        .contains("`op call` requires a word name"));

    let bad_prefix_op =
        run_source("space \"S\" {\n  kind K\n  op prefix + : (K) -> K\n}\n").unwrap_err();
    assert!(bad_prefix_op.to_string().contains("`op prefix` requires"));

    let bad_infix_op =
        run_source("space \"S\" {\n  kind K\n  op infix in : (K, K) -> K\n}\n").unwrap_err();
    assert!(bad_infix_op
        .to_string()
        .contains("separates proof or space clauses"));

    // 8. List equality checks element kinds across all positions without short-circuiting.
    let list_kind_err = run_source("check [1, 1] != [2, +1]\n").unwrap_err();
    assert!(
        list_kind_err
            .to_string()
            .contains("Cannot compare Amount (1) with Difference (+1)"),
        "Unexpected error: {list_kind_err}"
    );

    // 9. Reserved proof reason names & reserved keywords in space declarations are rejected.
    let bad_rule =
        run_source("space \"S\" {\n  kind K\n  symbols:\n    a : K\n  rule same: a = a\n}\n")
            .unwrap_err();
    assert!(bad_rule.to_string().contains("built-in proof step"));

    let bad_var =
        run_source("space \"S\" {\n  kind K\n  rule r (let: K): let = let\n}\n").unwrap_err();
    assert!(bad_var.to_string().contains("reserved keyword"));

    let bad_sym = run_source("space \"S\" {\n  kind K\n  symbols:\n    let : K\n}\n").unwrap_err();
    assert!(bad_sym.to_string().contains("reserved keyword"));

    // 10. `let` and `show` enforce the exact same step budget in `run_source` and `expand_source`.
    let let_budget_err =
        run_source("let v = repeat 999999 times from 0 with x -> +x\n").unwrap_err();
    let show_budget_err = run_source("show repeat 999999 times from 0 with x -> +x\n").unwrap_err();
    let expand_budget_err =
        expand_source("let v = repeat 999999 times from 0 with x -> +x\n").unwrap_err();
    assert!(let_budget_err.to_string().contains("Calculation stopped"));
    assert!(show_budget_err.to_string().contains("Calculation stopped"));
    assert!(expand_budget_err
        .to_string()
        .contains("Calculation stopped"));

    // 11. Direct `eval_program` enforces non-empty goals/conclusions even on mutated ASTs.
    let valid_proof = r#"
        prove (0 = 0) in "Grained Arithmetic" {
          1. 0 = 0  by same
          Conclusion: (0 = 0) from line 1
        }
    "#;
    let mut mutated = pythagoras_lang::parse(valid_proof).unwrap();
    if let pythagoras_lang::ast::Stmt::Proof(ref mut decl) = mutated.statements[0] {
        decl.goals.clear();
        decl.conclusions.clear();
    }
    let ast_err = pythagoras_lang::eval_program(&mutated).unwrap_err();
    assert!(
        ast_err.to_string().contains("at least one goal"),
        "Unexpected error: {ast_err}"
    );
}

#[test]
fn bridge_flagship_examples_and_round_trip() {
    let examples_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("examples");
    let bridge_src = fs::read_to_string(examples_dir.join("arithmetic_bridge.ptg")).unwrap();
    let bridge_report = run_source(&bridge_src).unwrap();
    assert_eq!(bridge_report.proofs.len(), 5);
    assert_eq!(bridge_report.contradiction_count(), 0);

    // Example A witness evaluated both sides to 10000px in GRA.
    let ex_a = &bridge_report.proofs[0];
    let ex_a_witnesses = ex_a.arithmetic_witnesses();
    assert_eq!(ex_a_witnesses.len(), 1);
    assert_eq!(
        ex_a_witnesses[0].mode(),
        pythagoras_lang::ArithMode::Grained
    );
    assert_eq!(ex_a_witnesses[0].left_value().to_string(), "10000px");
    assert_eq!(ex_a_witnesses[0].right_value().to_string(), "10000px");
    assert_eq!(ex_a.proof().external_premises().len(), 1);
    // Core renders deterministic `[external premise #1]`; CheckedProof enriches via sealed witness.
    assert!(ex_a.proof().render().contains("[external premise #1]"));
    assert!(ex_a
        .render()
        .contains("[by arithmetic (GRA): both = 10000px (GRA)]"));

    // Example B witness evaluated 9000px != 10000px with zero false independent conflict.
    let ex_b = &bridge_report.proofs[1];
    assert_eq!(ex_b.arithmetic_witnesses().len(), 1);
    assert_eq!(
        ex_b.arithmetic_witnesses()[0].left_value().to_string(),
        "9000px"
    );
    assert_eq!(
        ex_b.arithmetic_witnesses()[0].right_value().to_string(),
        "10000px"
    );
    assert!(!ex_b.has_contradiction());

    // Round-trip through compact and expand preserves explicit arithmetic claims and recomputes.
    let compacted = compact_source(&bridge_src).unwrap();
    assert!(compacted.contains("2. 1cm = 7mm + 3mm by arithmetic"));
    let re_compact = run_source(&compacted).unwrap();
    assert_eq!(re_compact.proofs.len(), 5);
    assert_eq!(re_compact.contradiction_count(), 0);

    let expanded = expand_source(&compacted).unwrap();
    assert!(expanded.contains("1. x + 3mm = 1cm"));
    assert!(expanded.contains("# both = 10000px (GRA)"));
    assert!(expanded.contains("# 9000px != 10000px (GRA)"));
    assert!(expanded.contains("# different recorded zeros: 1px vs 1px + 0tick (RZA)"));
    assert!(expanded.contains("# same value: 1px and 1px + 0tick (GRA)"));
    assert!(expanded.contains("arithmetic                 verify a concrete Layer 1 calculation"));

    // Tampering with comments has zero authority; tampering with the grain table breaks verification.
    let tampered_comment = expanded.replace("# both = 10000px (GRA)", "# fake comment");
    assert!(run_source(&tampered_comment).is_ok());
    let tampered_table = expanded.replace("1cm = 10mm", "1cm = 11mm");
    assert!(run_source(&tampered_table).is_err());

    // Example B also works identically in RZA (Recorded Zero Arithmetic).
    let ex_b_rza = r#"
        grains {
          base px
          1mm = 1000px
          1cm = 10mm
        }
        space "RzaSolver" starts with "Recorded Zero Arithmetic" {
          symbols:
            x : Amount
          rule given: x + 3mm = 1cm
        }
        prove (x != 6mm) in "RzaSolver" {
          1. x != 6mm  by contradiction assuming x = 6mm {
            1. x + 3mm = 1cm        by given
            2. 3mm = 3mm            by same
            3. x + 3mm = 6mm + 3mm  by replace + on (assumption, line 2)
            4. 6mm + 3mm = x + 3mm  by flip on line 3
            5. 6mm + 3mm = 1cm      by chain on lines 4, 1
            6. 6mm + 3mm != 1cm     by arithmetic
            7. contradiction        by conflict on lines 5, 6
          }
          Conclusion: (x != 6mm) from line 1
        }
    "#;
    let rza_b_report = run_source(ex_b_rza).unwrap();
    assert_eq!(rza_b_report.contradiction_count(), 0);
    assert_eq!(
        rza_b_report.proofs[0].arithmetic_witnesses()[0].mode(),
        pythagoras_lang::ArithMode::RecordedZero
    );

    // Altered tables (`1cm = 11mm` for A, `1cm = 9mm` for B) fail cleanly and do not cache in REPL.
    let bad_a = bridge_src.replace("1cm = 10mm", "1cm = 11mm");
    assert!(run_source(&bad_a)
        .unwrap_err()
        .to_string()
        .contains("arithmetic check failed"));
    let bad_b = ex_b_rza.replace("1cm = 10mm", "1cm = 9mm");
    assert!(run_source(&bad_b)
        .unwrap_err()
        .to_string()
        .contains("arithmetic check failed"));

    let mut session = Session::new().unwrap();
    session
        .eval_input("grains { base px\n 1mm = 1000px\n 1cm = 11mm }")
        .unwrap();
    assert!(session
        .eval_input(
            "prove (1cm = 7mm + 3mm) in \"GRA\" { 1. 1cm = 7mm + 3mm by arithmetic\n Conclusion: from 1 }"
        )
        .is_err());
    assert!(session
        .eval_input(
            "prove (1cm = 8mm + 3mm) in \"GRA\" { 1. 1cm = 8mm + 3mm by arithmetic\n Conclusion: from 1 }"
        )
        .is_ok());
}

#[test]
fn bridge_recorded_zeros_cancellation_and_modes() {
    // RZA cancellation requires explicit domain coverage to strengthen to `x = 7mm`.
    let rza_with_coverage = r#"
        grains {
          base px
          1mm = 1000px
          1cm = 10mm
        }
        space "Covered" starts with "RZA" {
          symbols:
            x : Amount
          rule given: x + 3mm = 1cm
          rule covers: x + (0 * 3mm) = x
        }
        prove (x = 7mm) in "Covered" {
          1. x + 3mm = 1cm                    by given
          2. 1cm = 7mm + 3mm                  by arithmetic
          3. x + 3mm = 7mm + 3mm              by chain on lines 1, 2
          4. x + (0 * 3mm) = 7mm + (0 * 3mm)  by cancel_add (A = x, B = 7mm, C = 3mm) because of line 3
          5. 7mm + (0 * 3mm) = 7mm            by arithmetic
          6. x + (0 * 3mm) = 7mm              by chain on lines 4, 5
          7. x + (0 * 3mm) = x                by covers
          8. x = x + (0 * 3mm)                by flip on line 7
          9. x = 7mm                          by chain on lines 8, 6
          Conclusion: (x = 7mm) from line 9
        }
    "#;
    assert_eq!(
        run_source(rza_with_coverage).unwrap().contradiction_count(),
        0
    );

    // Recorded zero pairs: equal ONLY in GRA, distinct ONLY in RZA.
    for (lhs, rhs) in [("1px", "1px + 0tick"), ("0", "0px"), ("0 + 1px", "1px")] {
        let gra_eq = format!(
            "prove (({lhs}) = ({rhs})) in \"GRA\" {{ 1. ({lhs}) = ({rhs}) by arithmetic\n Conclusion: from 1 }}"
        );
        let gra_neq = format!(
            "prove (({lhs}) != ({rhs})) in \"GRA\" {{ 1. ({lhs}) != ({rhs}) by arithmetic\n Conclusion: from 1 }}"
        );
        let rza_eq = format!(
            "prove (({lhs}) = ({rhs})) in \"RZA\" {{ 1. ({lhs}) = ({rhs}) by arithmetic\n Conclusion: from 1 }}"
        );
        let rza_neq = format!(
            "prove (({lhs}) != ({rhs})) in \"RZA\" {{ 1. ({lhs}) != ({rhs}) by arithmetic\n Conclusion: from 1 }}"
        );
        assert!(
            run_source(&gra_eq).is_ok(),
            "GRA = failed for {lhs} vs {rhs}"
        );
        assert!(
            run_source(&gra_neq)
                .unwrap_err()
                .to_string()
                .contains("GRA"),
            "GRA != should fail for {lhs} vs {rhs}"
        );
        assert!(
            run_source(&rza_eq).unwrap_err().to_string().contains("RZA"),
            "RZA = should fail for {lhs} vs {rhs}"
        );
        assert!(
            run_source(&rza_neq).is_ok(),
            "RZA != failed for {lhs} vs {rhs}"
        );
    }

    // `1cm` vs `10mm` and `01px` vs `1px`: equal by arithmetic while keeping distinct syntax trees!
    let tree_and_arith = r#"
        grains {
          base px
          1mm = 1000px
          1cm = 10mm
        }
        prove (1cm = 10mm) and (1cm has different structure from 10mm) in "RZA" {
          1. 1cm = 10mm                            by arithmetic
          2. 1cm has different structure from 10mm by tree
          Conclusion: from 1, 2
        }
        prove (01px = 1px) and (01px has different structure from 1px) in "RZA" {
          1. 01px = 1px                            by arithmetic
          2. 01px has different structure from 1px by tree
          Conclusion: from 1, 2
        }
    "#;
    assert!(run_source(tree_and_arith).is_ok());

    // Unrelated base grains (`1px` vs `1tick`): distinct in BOTH GRA and RZA.
    for space_name in ["GRA", "RZA"] {
        let neq = format!(
            "grains {{ base px\n base tick }}\nprove (1px != 1tick) in \"{space_name}\" {{ 1. 1px != 1tick by arithmetic\n Conclusion: from 1 }}"
        );
        let eq = format!(
            "grains {{ base px\n base tick }}\nprove (1px = 1tick) in \"{space_name}\" {{ 1. 1px = 1tick by arithmetic\n Conclusion: from 1 }}"
        );
        assert!(run_source(&neq).is_ok());
        assert!(run_source(&eq).is_err());
    }
}

#[test]
fn bridge_reserved_names_ast_hardening_and_formatter_round_trip() {
    // Reserved built-in space names and bare GRA/RZA/by/contradiction identifiers rejected everywhere.
    for reserved_space in [
        "GRA",
        "RZA",
        "Grained Arithmetic",
        "Recorded Zero Arithmetic",
    ] {
        let redef = format!("space \"{reserved_space}\" {{ kind K }}");
        assert!(run_source(&redef)
            .unwrap_err()
            .to_string()
            .contains("reserved"));
    }
    for bad_src in [
        "let GRA = 1\n",
        "let RZA = 1\n",
        "grains { base GRA }\n",
        "grains { base px\n 1RZA = 10px }\n",
        "space \"S\" starts with \"GRA\" { kind RZA }\n",
        "space \"S\" starts with \"GRA\" { op call GRA : (Amount) -> Amount }\n",
        "space \"S\" starts with \"RZA\" { op call by : (Amount) -> Amount }\n",
        "space \"S\" starts with \"GRA\" { op prefix GRA : (Amount) -> Amount }\n",
        "space \"S\" starts with \"GRA\" { op prefix by : (Amount) -> Amount }\n",
        "space \"S\" starts with \"GRA\" { op infix RZA : (Amount, Amount) -> Amount }\n",
        "prove ((contradiction) = contradiction) in \"RZA\" for (contradiction: Amount) { 1. by same contradiction\n Conclusion: from 1 }\n",
        "space \"S\" starts with \"GRA\" { rule arithmetic: 0 = 1 }\n",
    ] {
        assert!(
            run_source(bad_src).is_err(),
            "Expected reserved-name rejection for:\n{bad_src}"
        );
    }

    // Direct AST checks reject `1#suffix` comment-stripping, `let GRA`, variable `"3"`, and `rule arithmetic`.
    let mut suffix_prog = pythagoras_lang::parse(
        "prove (1 = 1) in \"GRA\" { 1. 1 = 1 by arithmetic\n Conclusion: from 1 }",
    )
    .unwrap();
    if let pythagoras_lang::ast::Stmt::Proof(ref mut decl) = suffix_prog.statements[0] {
        let fake = pythagoras_lang::ast::ProofClaim::Equal(
            pythagoras_lang::ast::SpaceExpr::Atom("1#suffix".into()),
            pythagoras_lang::ast::SpaceExpr::Atom("1".into()),
        );
        decl.goals[0] = fake.clone();
        decl.steps[0].claim = Some(fake);
    }
    assert!(pythagoras_lang::eval_program(&suffix_prog).is_err());

    let mut ast_let = pythagoras_lang::parse("let okname = 1").unwrap();
    if let pythagoras_lang::ast::Stmt::Let { ref mut name, .. } = ast_let.statements[0] {
        *name = "GRA".into();
    }
    assert!(pythagoras_lang::eval_program(&ast_let).is_err());

    let mut ast_var = pythagoras_lang::parse(
        "prove (x = x) in \"RZA\" for (x: Amount) { 1. by same x\n Conclusion: from 1 }",
    )
    .unwrap();
    if let pythagoras_lang::ast::Stmt::Proof(ref mut d) = ast_var.statements[0] {
        d.vars.remove("x");
        d.vars.insert("3".into(), "Amount".into());
        let e = pythagoras_lang::ast::SpaceExpr::Atom("3".into());
        d.goals[0] = pythagoras_lang::ast::ProofClaim::Equal(e.clone(), e.clone());
        d.steps[0].reason = pythagoras_lang::ast::ProofReason::Same(Some(e));
    }
    assert!(pythagoras_lang::eval_program(&ast_var).is_err());

    let mut ast_rule =
        pythagoras_lang::parse("space \"S\" starts with \"GRA\" { rule ok_name: 0 = 0 }").unwrap();
    if let pythagoras_lang::ast::Stmt::Space(ref mut sdecl) = ast_rule.statements[0] {
        if let pythagoras_lang::ast::SpaceItem::Rule { ref mut name, .. } = sdecl.items[0] {
            *name = "arithmetic".to_string();
        }
    }
    assert!(pythagoras_lang::eval_program(&ast_rule)
        .unwrap_err()
        .to_string()
        .contains("built-in proof step"));

    // Boundary 256-addition sum round-trips cleanly through BOTH expand and compact!
    let mut deep_sum = "1".to_string();
    for i in 0..256 {
        if i == 255 {
            deep_sum = format!("{deep_sum} + 1");
        } else {
            deep_sum = format!("({deep_sum} + 1)");
        }
    }
    let edge_proof = format!(
        "prove ({deep_sum} = 257) in \"GRA\" {{\n  1. {deep_sum} = 257 by arithmetic\n  Conclusion: from 1\n}}\n"
    );
    assert!(run_source(&edge_proof).is_ok());
    let edge_expanded = expand_source(&edge_proof).unwrap();
    assert!(run_source(&edge_expanded).is_ok());
    let edge_compacted = compact_source(&edge_proof).unwrap();
    assert!(run_source(&edge_compacted).is_ok());
}

#[test]
fn bridge_limits_isolation_repl_and_interpretation_snapshots() {
    // Unknown unit and exponent overflow (even at zero coeff) fail BOTH `=` and `!=`.
    for rel in ["=", "!="] {
        let typo = format!(
            "grains {{ base mm }}\nprove (1mm {rel} 1mn) in \"GRA\" {{ 1. 1mm {rel} 1mn by arithmetic\n Conclusion: from 1 }}"
        );
        assert!(run_source(&typo).is_err());

        let overflow = format!(
            "prove ((1px^2000000000 * 1px^3000000000) {rel} 1px) in \"GRA\" {{ 1. (1px^2000000000 * 1px^3000000000) {rel} 1px by arithmetic\n Conclusion: from 1 }}"
        );
        assert!(run_source(&overflow).is_err());

        let zero_overflow = format!(
            "prove ((0px^2000000000 * 0px^3000000000) {rel} 0px) in \"RZA\" {{ 1. (0px^2000000000 * 0px^3000000000) {rel} 0px by arithmetic\n Conclusion: from 1 }}"
        );
        assert!(run_source(&zero_overflow).is_err());
    }

    // Missing claim, proof variable, symbolic constant `x`, custom op, and tree claim are rejected.
    assert!(
        run_source("prove (0 = 0) in \"GRA\" { 1. by arithmetic\n Conclusion: from 1 }")
            .unwrap_err()
            .to_string()
            .contains("requires an explicit")
    );
    assert!(run_source(
        "prove (A = A) in \"GRA\" for (A: Amount) { 1. A = A by arithmetic\n Conclusion: from 1 }"
    )
    .unwrap_err()
    .to_string()
    .contains("proof variable"));
    assert!(run_source(
        "space \"S\" starts with \"GRA\" { symbols:\n x : Amount }\nprove (x = x) in \"S\" { 1. x = x by arithmetic\n Conclusion: from 1 }"
    )
    .unwrap_err()
    .to_string()
    .contains("symbolic constant"));
    assert!(run_source(
        "space \"S\" starts with \"GRA\" { op call inspect : (Amount) -> Amount }\nprove (inspect(1px) = inspect(1px)) in \"S\" { 1. inspect(1px) = inspect(1px) by arithmetic\n Conclusion: from 1 }"
    )
    .unwrap_err()
    .to_string()
    .contains("cannot evaluate operation"));
    assert!(run_source(
        "prove (1px has same structure as 1px) in \"GRA\" { 1. 1px has same structure as 1px by arithmetic\n Conclusion: from 1 }"
    )
    .is_err());

    // Ordinary custom space has zero arithmetic authority, keeps literals opaque, and records None/None interpretation.
    let custom_no_auth = r#"
        space "Grained Arithmetic 2" {
          kind Thing
          symbols:
            3mm : Thing
        }
        prove (3mm = 3mm) in "Grained Arithmetic 2" {
          1. 3mm = 3mm by arithmetic
          Conclusion: from 1
        }
    "#;
    assert!(run_source(custom_no_auth)
        .unwrap_err()
        .to_string()
        .contains("can only be used in"));
    let custom_opaque = r#"
        grains {
          base px
          1mm = 1000px
        }
        space "Grained Arithmetic 2" {
          kind Thing
          symbols:
            3mm : Thing
        }
        prove (3mm = 3mm) in "Grained Arithmetic 2" {
          1. 3mm = 3mm by same
          Conclusion: from 1
        }
    "#;
    let custom_report = run_source(custom_opaque).unwrap();
    assert_eq!(custom_report.proofs[0].arith_mode(), None);
    assert!(custom_report.proofs[0].grain_table().is_none());

    // Two levels of inheritance preserve exact root; manual Amount literal works, wrong kind fails.
    let two_level_rza = r#"
        space "RzaL1" starts with "RZA" {
          symbols:
            x : Amount
        }
        space "RzaL2" starts with "RzaL1" {
          rule given: x + 1px = 2px
        }
        prove (1px != (1px + 0tick)) in "RzaL2" {
          1. 1px != 1px + 0tick by arithmetic
          Conclusion: from 1
        }
    "#;
    assert!(run_source(two_level_rza).is_ok());
    let two_level_rza_bad = format!(
        "{two_level_rza}\nprove (1px = (1px + 0tick)) in \"RzaL2\" {{ 1. 1px = 1px + 0tick by arithmetic\n Conclusion: from 1 }}"
    );
    assert!(run_source(&two_level_rza_bad).is_err());
    assert!(run_source(
        "grains { base px\n 1mm = 1000px }\nspace \"S\" starts with \"GRA\" { symbols:\n 3mm : Amount }"
    )
    .is_ok());
    assert!(run_source(
        "grains { base px\n 1mm = 1000px }\nspace \"S\" starts with \"GRA\" { kind Path\n symbols:\n 3mm : Path }"
    )
    .unwrap_err()
    .to_string()
    .contains("must have kind \"Amount\""));

    // Late `grains { ... }` after an arithmetic space is rejected.
    let late_grain = r#"
        space "Child" starts with "GRA" {
          rule r: 1cm = 1cm
        }
        grains {
          base mm
          1cm = 10mm
        }
    "#;
    assert!(run_source(late_grain)
        .unwrap_err()
        .to_string()
        .contains("must appear before"));

    // Sibling contradiction subproofs both at local step `1.` get distinct witness IDs.
    let sibling_subproofs = r#"
        prove ((1 + 1) != 1) and ((1 + 1) != 0) in "GRA" {
          1. (1 + 1) != 1  by contradiction assuming (1 + 1) = 1 {
            1. 1 + 1 != 1     by arithmetic
            2. contradiction  by conflict on (assumption, line 1)
          }
          2. (1 + 1) != 0  by contradiction assuming (1 + 1) = 0 {
            1. 1 + 1 != 0     by arithmetic
            2. contradiction  by conflict on (assumption, line 1)
          }
          Conclusion: from 1, 2
        }
    "#;
    let sib_report = run_source(sibling_subproofs).unwrap();
    assert_eq!(sib_report.contradiction_count(), 0);
    let sib_witnesses = sib_report.proofs[0].arithmetic_witnesses();
    assert_eq!(sib_witnesses.len(), 2);
    assert_ne!(sib_witnesses[0].id(), sib_witnesses[1].id());

    // `CheckedProof` retains its frozen GrainTable and ArithMode (distinguishing different tables,
    // and preserving mode even on proofs with zero arithmetic witnesses).
    let env_a = run_source(
        "grains { base px\n 1u = 1px\n 1v = 3px }\nprove (1u + 1v = 4px) in \"RZA\" { 1. 1u + 1v = 4px by arithmetic\n Conclusion: from 1 }",
    )
    .unwrap();
    let env_b = run_source(
        "grains { base px\n 1u = 2px\n 1v = 2px }\nprove (1u + 1v = 4px) in \"RZA\" { 1. 1u + 1v = 4px by arithmetic\n Conclusion: from 1 }",
    )
    .unwrap();
    assert_eq!(
        env_a.proofs[0].arith_mode(),
        Some(pythagoras_lang::ArithMode::RecordedZero)
    );
    assert_ne!(env_a.proofs[0].grain_table(), env_b.proofs[0].grain_table());
    let no_witness_gra =
        run_source("prove (0 = 0) in \"GRA\" { 1. 0 = 0 by same\n Conclusion: from 1 }").unwrap();
    assert_eq!(
        no_witness_gra.proofs[0].arith_mode(),
        Some(pythagoras_lang::ArithMode::Grained)
    );
    assert!(no_witness_gra.proofs[0].arithmetic_witnesses().is_empty());

    // REPL forbids redefining an already-used grain `1i` as an algebraic extension `i`.
    let mut repl = Session::new().unwrap();
    repl.eval_input("space \"M\" starts with \"RZA\" { rule fixed: 1i = 1i }")
        .unwrap();
    let repl_ext_err = repl.eval_input("define i as i^2 = -1").unwrap_err();
    assert!(repl_ext_err.to_string().contains("already used as a grain"));

    // `by arithmetic` shares the MAX_EVAL_STEPS budget with ordinary arithmetic.
    let exhausted_budget = r#"
        let a = repeat 999998 times from 0 with x -> x
        let b = repeat 999998 times from 0 with x -> x
        prove (1 + 1 = 2) in "GRA" {
          1. 1 + 1 = 2 by arithmetic
          Conclusion: from 1
        }
    "#;
    assert!(run_source(exhausted_budget)
        .unwrap_err()
        .to_string()
        .contains("Calculation stopped"));

    // Child space with non-Value-congruent `inspect` exposes contradiction loudly once combined.
    let inspect_conflict = r#"
        space "InspectChild" starts with "GRA" {
          op call inspect : (Amount) -> Amount
          distinct separates: inspect(1px) != inspect(1px + 0tick)
        }
        prove (contradiction) in "InspectChild" {
          1. 1px = 1px + 0tick                    by arithmetic
          2. inspect(1px) = inspect(1px + 0tick)  by replace inspect on line 1
          3. inspect(1px) != inspect(1px + 0tick) by separates
          4. contradiction                        by conflict on lines 2, 3
          Conclusion: from 4
        }
    "#;
    let inspect_report = run_source(inspect_conflict).unwrap();
    assert_eq!(inspect_report.contradiction_count(), 1);
}

#[test]
fn bridge_rza_zero_law_derivations_and_impossible_child() {
    // Independent derivations of all three RZA zero laws + idempotence using only
    // `1 + 0 = 1` and `0 * 0 = 0` by arithmetic plus ordinary distribution/product rules.
    let derived_src = r#"
        prove (A + (0 * A) = A) in "RZA" for (A: Amount) {
          1. 1 + 0 = 1 by arithmetic
          2. A = A by same
          3. A * (1 + 0) = A * 1 by replace * (2, 1)
          4. A * 1 = A by mul_one_right (A = A)
          5. A * (1 + 0) = A by chain (3, 4)
          6. A * (1 + 0) = (A * 1) + (A * 0) by distrib_left (A = A, B = 1, C = 0)
          7. A * 0 = 0 * A by mul_order (A = A, B = 0)
          8. (A * 1) + (A * 0) = A + (0 * A) by replace + (4, 7)
          9. A * (1 + 0) = A + (0 * A) by chain (6, 8)
          10. A + (0 * A) = A * (1 + 0) by flip 9
          11. A + (0 * A) = A by chain (10, 5)
          Conclusion: from 11
        }
        prove ((0 * (0 * A)) = (0 * A)) in "RZA" for (A: Amount) {
          1. 0 * 0 = 0 by arithmetic
          2. by same A
          3. by replace * (1, 2)
          4. by mul_grouping (A = 0, B = 0, C = A)
          5. by flip 4
          6. by chain (5, 3)
          Conclusion: from 6
        }
        prove (0 * (A + B) = (0 * A) + (0 * B)) in "RZA" for (A: Amount, B: Amount) {
          1. by distrib_left (A = 0, B = A, C = B)
          Conclusion: from 1
        }
        prove (0 * (A * B) = (0 * A) * (0 * B)) in "RZA" for (A: Amount, B: Amount) {
          1. 0 * 0 = 0 by arithmetic
          2. by same A
          3. by same B
          4. (0 * 0) * A = 0 * A by replace * (1, 2)
          5. (0 * 0) * A = 0 * (0 * A) by mul_grouping (A = 0, B = 0, C = A)
          6. by flip 4
          7. 0 * A = 0 * (0 * A) by chain (6, 5)
          8. by mul_order (A = 0, B = 0 * A)
          9. 0 * A = (0 * A) * 0 by chain (7, 8)
          10. by replace * (9, 3)
          11. by mul_grouping (A = 0, B = A, C = B)
          12. by flip 11
          13. by chain (12, 10)
          14. by mul_grouping (A = 0 * A, B = 0, C = B)
          15. by chain (13, 14)
          Conclusion: from 15
        }
    "#;
    let derived_report = run_source(derived_src).unwrap();
    assert_eq!(derived_report.proofs.len(), 4);
    assert_eq!(derived_report.contradiction_count(), 0);
    assert!(run_source(&expand_source(derived_src).unwrap()).is_ok());
    assert!(run_source(&compact_source(derived_src).unwrap()).is_ok());

    // An impossible child rule (`x = x + 1`) derives a contradiction purely inside the math.
    let impossible = r#"
        space "Impossible" starts with "GRA" {
          symbols:
            x : Amount
          rule bad: x = x + 1
        }
        prove (contradiction) in "Impossible" {
          1. 0 + x = x      by add_zero_left (A = x)
          2. x = x + 1      by bad
          3. x + 1 = 1 + x  by order (A = x, B = 1)
          4. 0 + x = x + 1  by chain (1, 2)
          5. 0 + x = 1 + x  by chain (4, 3)
          6. 0 = 1          by cancel_add (A = 0, B = 1, C = x) because of 5
          7. 0 != 1         by zero_isnt_one
          8. contradiction  by conflict on lines 6, 7
          Conclusion: from 8
        }
    "#;
    let imp_report = run_source(impossible).unwrap();
    assert_eq!(imp_report.contradiction_count(), 1);
}

#[test]
fn multi_term_ratios_support_rational_polynomials_and_keep_units_distinct() {
    let src = r#"
        let mixed = 1/5 + 11 + 1a2b + 33f
        let mixed_combined = combine mixed
        let kept_den = 33x + 14y + 33/4q
        let kept_den2 = 31983 + 12183x + 42/3y
        let kept_den_simple = simplify (42/3y)
        let compound_den = 1 / (2px * 3tick)
        let poly = (1/2) * ((4 + 1dx) * (4 + 1dx))
        let poly_clean = simplify poly
        let half_sum = (1a + 1b) / 2
        let uncollapsed = 5px + ((47px / 10tick) * 20tick)
        let scaled_terms = (20 / 40) * 1px + (10 / 20) * 1tick
        let partial = cancel 10 in scaled_terms
        let neg_den_sum = (1/2) * 1px + (3 / -4) * 1tick
        let stoplights = 1/3 + 2/4
        let stoplights_combined = combine stoplights
        let stoplights_simple = simplify stoplights
        let balanced_zero = 1/2 - 2/4
        show mixed
        show mixed_combined
        show kept_den
        show kept_den2
        show kept_den_simple
        show compound_den
        show poly
        show poly_clean
        show half_sum
        show uncollapsed
        show partial
        show neg_den_sum
        show stoplights
        show stoplights_combined
        show stoplights_simple
        show direction balanced_zero
        show direction (1/2 - 1/3)
        show direction (1/2 - 1px)
        check same_proportion(poly, poly_clean)
        check same_proportion(stoplights, 10/12)
        check same_proportion(stoplights, 5/6)
        check stoplights != 10/12
        check stoplights != 5/6
        check (1/2 + 1/2) + 1/3 == 1/2 + (1/2 + 1/3)
        check combine balanced_zero == 0/4
        check simplify balanced_zero == 0/1
        check (1/4) * 1px + (1/3) * 1tick < (1/2) * 1px + (2/3) * 1tick
    "#;
    let report = run_source(src).unwrap();
    assert_eq!(report.checks_passed, 9);
    assert_eq!(
        report.outputs,
        vec![
            "11 + 1/5 + 1a2b + 33f",
            "56/5 + 1a2b + 33f",
            "33x + 14y + 33/4q",
            "31983 + 12183x + 42/3y",
            "14/1y",
            "1/(6px·tick)",
            "16/2 + 8dx/2 + 1dx^2/2",
            "8/1 + 4dx/1 + 1dx^2/2",
            "1a/2 + 1b/2",
            "5px + 940px·tick/10tick",
            "2px/4 + 1tick/2",
            "1px/2 + 3tick/-4",
            "1/3 + 2/4",
            "10/12",
            "5/6",
            "same",
            "up",
            "incomparable",
        ]
    );

    // Review counterexamples: commutativity of *, grain renaming, cancel symmetry,
    // polynomial calculus + dual agreement, and bounded power growth.
    let review_regressions = r#"
        let a = 1/2 + 1x/2 + 1x^2/3
        let b = (1 + 1x + 1x^2)/1
        check a * b == b * a

        let ca = 1 + 1x + 1x^2 + 1x^3/2
        let cb = 4/4 + 4x/3 + 4x^2/3 + 4x^3/2
        check ca * cb == cb * ca

        define f(x) = (1/2) * x * x + (1/3) * x + 1/7
        let p = f(4 + 1dx)
        show p
        show combine p
        show simplify p

        define eps as eps^2 = 0/7
        let dual = f(4 + eps)
        show dual
        check (1/2 + 1/3) + eps == 5/6 + eps

        let poly_p = 1/2 + 1x/3 + 1x^2/5
        let pow11_raw = repeat 11 times from 1/1 with v -> v * poly_p
        let pow11_sim = repeat 11 times from 1/1 with v -> simplify (v * poly_p)
        check same_proportion(pow11_raw, pow11_sim)
    "#;
    let rev_report = run_source(review_regressions).unwrap();
    assert_eq!(rev_report.checks_passed, 4);
    assert_eq!(
        rev_report.outputs,
        vec![
            "16/2 + 4/3 + 1/7 + 8dx/2 + 1dx/3 + 1dx^2/2",
            "398/42 + 26dx/6 + 1dx^2/2",
            "199/21 + 13dx/3 + 1dx^2/2",
            "199/21 + 13/3*eps",
        ]
    );

    // Dividing by an uncombined same-unit sum gives a clear scale-invariance hint;
    // dividing by a proportionally zero sum fails as division by zero;
    // dividing by a multi-unit sum is rejected cleanly.
    let uncombined_div = run_source("show 1 / (1/2 + 1/3)\n").unwrap_err();
    assert!(uncombined_div.to_string().contains("combine"));
    let zero_div = run_source("show 1 / (1/2 - 2/4)\n").unwrap_err();
    assert!(zero_div.to_string().contains("zero"));
    assert!(run_source("show 1 / (1a + 1b)\n").is_err());

    // Failing `check ==` on proportionally equal ratios gives a helpful hint.
    let prop_hint = run_source("check 1/2 + 1/3 == 5/6\n").unwrap_err();
    assert!(prop_hint.to_string().contains("same_proportion"));
    assert!(prop_hint.to_string().contains("check"));
    assert!(!prop_hint.to_string().contains("combine"));
    let single_prop_hint = run_source("check 3/5 == 9/15\n").unwrap_err();
    assert!(single_prop_hint.to_string().contains("same_proportion"));
    assert!(!single_prop_hint.to_string().contains("combine"));

    // `combine` is reserved as a keyword.
    assert!(run_source("let combine = 1\n")
        .unwrap_err()
        .to_string()
        .contains("reserved keyword"));

    // Opposing multi-term ratio ordering fails cleanly.
    assert!(
        run_source("check (1/2) * 1px + (2/3) * 1tick < (1/4) * 1px + (3/4) * 1tick\n").is_err()
    );

    // Exact Amount -> Difference widening lets displayed Differences round-trip as valid input.
    let rt_diff = run_source("show (3a + 233e + 22) - ((+4t) - (+4e))\n").unwrap();
    assert_eq!(rt_diff.outputs, vec!["+22 + 3a + 237e - 4t"]);
    assert_eq!(
        run_source(&format!("show {}\n", rt_diff.outputs[0]))
            .unwrap()
            .outputs,
        vec!["+22 + 3a + 237e - 4t"]
    );

    // Undefined variable hints suggest `1a` for standalone grains and `1px` for declared grains.
    let stray_grain = run_source("show 110a + 110/a\n").unwrap_err().to_string();
    assert!(stray_grain.contains("write `1a`"));
    let declared_grain = run_source("grains { base px }\nshow 10 / px\n")
        .unwrap_err()
        .to_string();
    assert!(declared_grain.contains("\"px\" is a declared grain — write `1px` instead of `px`"));
    let unknown_with_table = run_source("grains { base px }\nshow missing_var\n")
        .unwrap_err()
        .to_string();
    assert!(!unknown_with_table.contains("1missing_var"));

    // Expand + compact round-trip cleanly (including `combine` annotations).
    let expanded = expand_source(src).unwrap();
    assert!(expanded.contains("combined to common denominator"));
    assert_eq!(run_source(&expanded).unwrap().checks_passed, 9);
    let compacted = compact_source(&expanded).unwrap();
    assert_eq!(run_source(&compacted).unwrap().checks_passed, 9);
}

#[test]
fn rational_square_laws_work_end_to_end_and_reject_invalid_cases() {
    let src = r#"
        define h as h^2 = 3/4
        define c as c^2 = 1/2
        define q as q^2 = 1/-4

        let h2 = h * h
        let inv_v = 1 / (1/2 + h)
        let diag = (c + c) * (c + c)
        let q2 = q * q

        show h2
        show inv_v
        show diag
        show q2

        check base of h2 == 3/4
        check h of h2 == 0/1
        check inv_v * (1/2 + h) == 1 + 0 * h
        check base of diag == 2/1
        check base of q2 == -1/4
    "#;
    let report = run_source(src).unwrap();
    assert_eq!(report.checks_passed, 5);
    assert_eq!(
        report.outputs,
        vec!["3/4 + 0*h", "-1 + 2*h", "2 + 0*c", "-1/4 + 0*q"]
    );

    // Round-trip through both expand and compact.
    let expanded = expand_source(src).unwrap();
    assert!(expanded.contains("define h as h^2 = 3/4"));
    assert_eq!(run_source(&expanded).unwrap().checks_passed, 5);
    let compacted = compact_source(&expanded).unwrap();
    assert_eq!(run_source(&compacted).unwrap().checks_passed, 5);

    // Non-invertible element for rational square law `s^2 = 1/4`: `(1/2 + s)` has determinant 0.
    let non_inv = run_source("define s as s^2 = 1/4\nshow 1 / (1/2 + s)\n").unwrap_err();
    assert!(non_inv.to_string().contains("non-invertible"));

    // Zero denominator in square law is rejected cleanly.
    let div_zero = run_source("define bad as bad^2 = 1/0\n").unwrap_err();
    assert!(div_zero.to_string().contains("zero"));

    // Glued literal error mentions the clean rational law and preserves grouping with parens.
    let glued = run_source("define h as h^2 = 6/8\nshow 1/2h\n").unwrap_err();
    assert!(glued.to_string().contains("h^2 = 3/4"));
    assert!(glued.to_string().contains("(2 * h)"));

    // REPL supports rational square laws seamlessly.
    let mut repl = Session::new().unwrap();
    assert_eq!(
        repl.eval_input("define h as h^2 = 3/4").unwrap(),
        vec!["defined h with h^2 = 3/4"]
    );
    assert_eq!(repl.eval_input("h * h").unwrap(), vec!["= 3/4 + 0*h"]);
}

#[test]
fn diagnostics_cli_help_topics_and_howto_examples_verify_cleanly() {
    use std::io::Write;
    use std::process::{Command, Stdio};

    // 1. Glued-extension diagnostics only suggest `(digits * name)` for plain single-factor literals.
    let exp_err = run_source("define dx as dx^2 = 0\nshow 1dx^2\n")
        .unwrap_err()
        .to_string();
    assert!(exp_err.contains("dx^2 = 0"));
    assert!(!exp_err.contains("`(1 * dx)`"));
    assert!(exp_err.contains("`1 * dx^2`") && exp_err.contains("`(1 * dx)^2`"));

    let mixed_err = run_source("define dx as dx^2 = 0\nshow 2px·dx\n")
        .unwrap_err()
        .to_string();
    assert!(mixed_err.contains("dx^2 = 0"));
    assert!(!mixed_err.contains("(2 * dx)"));

    let fn_plain_err = run_source("define h as h^2 = 3/4\ndefine g(x) = x / 2h\n")
        .unwrap_err()
        .to_string();
    assert!(fn_plain_err.contains("(2 * h)"));

    let fn_exp_err = run_source("define dx as dx^2 = 0\ndefine g(x) = x + 1dx^2\n")
        .unwrap_err()
        .to_string();
    assert!(fn_exp_err.contains("dx^2 = 0"));
    assert!(!fn_exp_err.contains("`(1 * dx)`"));
    assert!(fn_exp_err.contains("`1 * dx^2`") && fn_exp_err.contains("`(1 * dx)^2`"));

    // 2. Multi-term division trace must not report a misleading single-term common factor.
    let multi_div_exp = expand_source("let m = (1/2 + 1/6) / 1\n").unwrap();
    assert!(!multi_div_exp.contains("common factor:"));
    let single_div_exp = expand_source("let s = 6 / 10\n").unwrap();
    assert!(single_div_exp.contains("unreduced, common factor: 2"));

    // 3. CLI `--help`, REPL `help <topic>` dispatch, and running every topic's examples.
    let bin = env!("CARGO_BIN_EXE_ptg");
    let help_flag = Command::new(bin).arg("--help").output().unwrap();
    assert!(help_flag.status.success());
    let help_flag_out = String::from_utf8(help_flag.stdout).unwrap();
    assert!(help_flag_out.contains("help <topic>"));

    let run_repl_stdin = |input: &str| -> (bool, String, String) {
        let mut child = Command::new(bin)
            .arg("repl")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        {
            let mut stdin = child.stdin.take().unwrap();
            stdin.write_all(input.as_bytes()).unwrap();
        }
        let out = child.wait_with_output().unwrap();
        (
            out.status.success(),
            String::from_utf8(out.stdout).unwrap(),
            String::from_utf8(out.stderr).unwrap(),
        )
    };

    // `let help = 5` followed by `help + 1` must evaluate as arithmetic, not `help` lookup.
    let (ok, stdout, stderr) = run_repl_stdin("let help = 5\nhelp + 1\nquit\n");
    assert!(ok, "stderr: {stderr}");
    assert!(stderr.is_empty(), "stderr: {stderr}");
    assert!(stdout.contains("= 6"), "stdout: {stdout}");

    // `help` lists all 7 topics including `help calculus`.
    let (ok, stdout, stderr) = run_repl_stdin("help\nquit\n");
    assert!(ok && stderr.is_empty(), "stderr: {stderr}");
    for topic in [
        "help grains",
        "help ratios",
        "help calculus",
        "help algebra",
        "help lists",
        "help proofs",
        "help spaces",
    ] {
        assert!(stdout.contains(topic), "missing {topic} in:\n{stdout}");
    }

    // Extract runnable code lines from every `help <topic>` and execute them in a fresh REPL.
    for topic in [
        "grains", "ratios", "calculus", "algebra", "lists", "proofs", "spaces",
    ] {
        let (ok, help_out, help_err) = run_repl_stdin(&format!("help {topic}\nquit\n"));
        assert!(ok && help_err.is_empty(), "help {topic} stderr: {help_err}");

        let mut script = String::new();
        let mut in_body = false;
        for line in help_out.lines() {
            if let Some(after_prompt) = line.strip_prefix("ptg> ") {
                if after_prompt.is_empty() {
                    continue;
                }
                in_body = true;
                continue;
            }
            if !in_body {
                continue;
            }
            if line.starts_with("Built-in arithmetic spaces:")
                || line.starts_with("Proof step reasons:")
            {
                break;
            }
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            script.push_str(line);
            script.push('\n');
        }
        assert!(
            !script.trim().is_empty(),
            "no runnable lines extracted for help {topic}:\n{help_out}"
        );
        script.push_str("quit\n");

        let (ok, run_out, run_err) = run_repl_stdin(&script);
        assert!(
            ok && run_err.is_empty(),
            "help {topic} lines failed in fresh REPL!\nScript:\n{script}\nStdout:\n{run_out}\nStderr:\n{run_err}"
        );
    }

    // 4. Every fenced ```ptg block in docs/HOWTO.md must verify cleanly with zero contradictions.
    let howto_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("docs")
        .join("HOWTO.md");
    let howto = fs::read_to_string(&howto_path).unwrap();
    let mut blocks = Vec::new();
    let mut current: Option<String> = None;
    for line in howto.lines() {
        if line.trim() == "```ptg" {
            current = Some(String::new());
        } else if line.trim() == "```" {
            if let Some(buf) = current.take() {
                blocks.push(buf);
            }
        } else if let Some(buf) = current.as_mut() {
            buf.push_str(line);
            buf.push('\n');
        }
    }
    assert!(
        blocks.len() >= 8,
        "expected >= 8 runnable ptg blocks in docs/HOWTO.md, found {}",
        blocks.len()
    );
    for (idx, block) in blocks.iter().enumerate() {
        let res = run_source(block);
        assert!(
            res.is_ok(),
            "docs/HOWTO.md ptg block #{} failed: {:?}\n{block}",
            idx.saturating_add(1),
            res.err()
        );
        let report = res.unwrap();
        assert_eq!(
            report.contradiction_count(),
            0,
            "docs/HOWTO.md ptg block #{} had unexpected contradiction",
            idx.saturating_add(1)
        );
    }
}

#[test]
fn bare_top_level_expressions_work_with_optional_show() {
    let bare_src = r#"
        let m = measure 47mm by 10mm
        steps of m
        remainder of m
        3a + 4a
        show 5a
    "#;
    let bare_report = run_source(bare_src).unwrap();
    assert_eq!(bare_report.outputs, vec!["+4", "7mm", "7a", "5a"]);

    let bare_exp = expand_source(bare_src).unwrap();
    assert!(bare_exp.contains("3a + 4a"));
    assert!(bare_exp.contains("# = 7a"));
    assert!(bare_exp.contains("show 5a"));
    assert_eq!(run_source(&bare_exp).unwrap().outputs, bare_report.outputs);

    let bare_cmp = compact_source(&bare_exp).unwrap();
    assert_eq!(run_source(&bare_cmp).unwrap().outputs, bare_report.outputs);

    // Bare comparison without `check` gives a friendly hint, and `grains` after a bare expr fails.
    let cmp_hint = run_source("3a + 4a == 7a\n").unwrap_err().to_string();
    assert!(cmp_hint.contains("check"), "{cmp_hint}");
    assert!(run_source("3px + 4px\ngrains { base px }\n").is_err());
}

#[test]
fn audit_review_validation_repl_reset_freeze_hints_and_cli_summaries() {
    use pythagoras_lang::ast::{ArithExpr, Program, Stmt};
    use pythagoras_lang::eval_program;
    use std::io::Write;
    use std::process::{Command, Stdio};

    // 1. Direct `eval_program` AST validation parity with the source parser.
    let malformed_asts = [
        // `map [2] with GRA -> GRA`
        Program {
            statements: vec![Stmt::Expr {
                line: 1,
                expr: ArithExpr::Map {
                    line: 1,
                    list: Box::new(ArithExpr::List {
                        line: 1,
                        items: vec![ArithExpr::Int {
                            line: 1,
                            digits: "2".into(),
                        }],
                    }),
                    var: "GRA".into(),
                    body: Box::new(ArithExpr::Var {
                        line: 1,
                        name: "GRA".into(),
                    }),
                },
            }],
        },
        // `repeat 2 times from 1 with if -> if + 1`
        Program {
            statements: vec![Stmt::Expr {
                line: 1,
                expr: ArithExpr::Repeat {
                    line: 1,
                    times: Box::new(ArithExpr::Int {
                        line: 1,
                        digits: "2".into(),
                    }),
                    start: Box::new(ArithExpr::Int {
                        line: 1,
                        digits: "1".into(),
                    }),
                    var: "if".into(),
                    body: Box::new(ArithExpr::Add {
                        line: 1,
                        left: Box::new(ArithExpr::Var {
                            line: 1,
                            name: "if".into(),
                        }),
                        right: Box::new(ArithExpr::Int {
                            line: 1,
                            digits: "1".into(),
                        }),
                    }),
                },
            }],
        },
        // `zip [2], [3] with (a, a) -> a`
        Program {
            statements: vec![Stmt::Expr {
                line: 1,
                expr: ArithExpr::Zip {
                    line: 1,
                    left: Box::new(ArithExpr::List {
                        line: 1,
                        items: vec![ArithExpr::Int {
                            line: 1,
                            digits: "2".into(),
                        }],
                    }),
                    right: Box::new(ArithExpr::List {
                        line: 1,
                        items: vec![ArithExpr::Int {
                            line: 1,
                            digits: "3".into(),
                        }],
                    }),
                    left_var: "a".into(),
                    right_var: "a".into(),
                    body: Box::new(ArithExpr::Var {
                        line: 1,
                        name: "a".into(),
                    }),
                },
            }],
        },
        // `define f(x, x) = x`
        Program {
            statements: vec![Stmt::DefineFn {
                line: 1,
                name: "f".into(),
                params: vec!["x".into(), "x".into()],
                locals: Vec::new(),
                body: ArithExpr::Var {
                    line: 1,
                    name: "x".into(),
                },
            }],
        },
        // Malformed Grained literal with exponent 0 (`1px^0`)
        Program {
            statements: vec![Stmt::Expr {
                line: 1,
                expr: ArithExpr::Grained {
                    line: 1,
                    digits: "1".into(),
                    factors: vec![("px".into(), 0)],
                },
            }],
        },
        // Malformed Grained literal with empty factors
        Program {
            statements: vec![Stmt::Expr {
                line: 1,
                expr: ArithExpr::Grained {
                    line: 1,
                    digits: "1".into(),
                    factors: Vec::new(),
                },
            }],
        },
        // Programmatic Call to `same_proportion`
        Program {
            statements: vec![Stmt::Expr {
                line: 1,
                expr: ArithExpr::Call {
                    line: 1,
                    name: "same_proportion".into(),
                    args: vec![
                        ArithExpr::Int {
                            line: 1,
                            digits: "1".into(),
                        },
                        ArithExpr::Int {
                            line: 1,
                            digits: "1".into(),
                        },
                    ],
                },
            }],
        },
    ];
    for (idx, bad) in malformed_asts.iter().enumerate() {
        assert!(
            eval_program(bad).is_err(),
            "expected direct eval_program to reject malformed AST #{idx}"
        );
    }

    // 2. REPL freezes extension generator laws until `:reset`.
    let mut sess = Session::new().unwrap();
    sess.eval_input("define i as i^2 = -1").unwrap();
    // Re-declaring the exact same law is idempotent; changing the law is rejected.
    sess.eval_input("define i as i^2 = -1").unwrap();
    let redef_err = sess
        .eval_input("define i as i^2 = 1")
        .unwrap_err()
        .to_string();
    assert!(redef_err.contains(":reset"), "{redef_err}");
    assert!(redef_err.contains("i^2 = -1"), "{redef_err}");
    sess.reset().unwrap();
    sess.eval_input("define i as i^2 = 1").unwrap();
    assert_eq!(sess.eval_input("i * i").unwrap(), vec!["= 1 + 0*i"]);

    // 3. Dedicated `same_proportion`, prefix grouping, and consistent type-mismatch hints.
    let sp_err = run_source("same_proportion(3/5, 9/15)\n")
        .unwrap_err()
        .to_string();
    assert!(sp_err.contains("check same_proportion"), "{sp_err}");
    assert!(
        !sp_err.contains("Function \"same_proportion\" is not defined"),
        "{sp_err}"
    );

    let simp_err = run_source("simplify 6/10\n").unwrap_err().to_string();
    assert!(simp_err.contains("simplify (6/10)"), "{simp_err}");
    let comb_err = run_source("combine 1/3 + 2/4\n").unwrap_err().to_string();
    assert!(comb_err.contains("combine (1/3 + 2/4)"), "{comb_err}");
    let dir_err = run_source("direction 4a - 5a\n").unwrap_err().to_string();
    assert!(dir_err.contains("direction (4a - 5a)"), "{dir_err}");
    let of_err = run_source("sum of 0 to 4\n").unwrap_err().to_string();
    assert!(of_err.contains("sum of (0 to 4)"), "{of_err}");

    let eq_diff_hint = run_source("check +4px == 4px\n").unwrap_err().to_string();
    assert!(eq_diff_hint.contains("+4px"), "{eq_diff_hint}");
    let eq_ratio_hint = run_source("check 8/1 == 8\n").unwrap_err().to_string();
    assert!(eq_ratio_hint.contains("8/1"), "{eq_ratio_hint}");
    let ord_ratio_hint = run_source("check 8/1 < 9\n").unwrap_err().to_string();
    assert!(ord_ratio_hint.contains("9/1"), "{ord_ratio_hint}");

    // 4. CLI `:reset` in REPL, quieter `ptg run`, and scoped contradiction wording.
    let bin = env!("CARGO_BIN_EXE_ptg");
    let mut repl = Command::new(bin)
        .arg("repl")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let mut stdin = repl.stdin.take().unwrap();
        stdin
            .write_all(
                b"3a + 4a\n:reset\ngrains {\n  base px\n  1mm = 1000px\n}\n1mm + 5px\nquit\n",
            )
            .unwrap();
    }
    let repl_out = repl.wait_with_output().unwrap();
    let repl_stdout = String::from_utf8(repl_out.stdout).unwrap();
    let repl_stderr = String::from_utf8(repl_out.stderr).unwrap();
    assert!(repl_out.status.success(), "stderr: {repl_stderr}");
    assert!(repl_stderr.is_empty(), "stderr: {repl_stderr}");
    assert!(repl_stdout.contains("Session cleared."), "{repl_stdout}");
    assert!(repl_stdout.contains("= 1005px"), "{repl_stdout}");

    // Pure calculation file: `ptg run` prints only results (no `OK (...): 0 check(s)...` noise).
    let tmp = std::env::temp_dir();
    let calc_path = tmp.join(format!("ptg_calc_only_{}.ptg", std::process::id()));
    fs::write(&calc_path, "3a + 4a\n").unwrap();
    let calc_run = Command::new(bin)
        .args(["run", calc_path.to_str().unwrap()])
        .output()
        .unwrap();
    let _ = fs::remove_file(&calc_path);
    assert!(calc_run.status.success());
    assert_eq!(String::from_utf8(calc_run.stdout).unwrap(), "7a\n");

    // Contradictory proof in `ptg compact`: stdout stays clean `.ptg`, stderr emits warning.
    let bad_proof_path = tmp.join(format!("ptg_conflict_{}.ptg", std::process::id()));
    fs::write(
        &bad_proof_path,
        "space \"Bad\" starts with \"GRA\" {\n  rule oops: 0 = 1\n}\nprove (contradiction) in \"Bad\" {\n  1. 0 = 1 by oops\n  2. 0 != 1 by zero_isnt_one\n  3. contradiction by conflict on lines 1, 2\n  Conclusion: from 3\n}\n",
    )
    .unwrap();
    let cmp_out = Command::new(bin)
        .args(["compact", bad_proof_path.to_str().unwrap()])
        .output()
        .unwrap();
    let _ = fs::remove_file(&bad_proof_path);
    assert!(cmp_out.status.success());
    let cmp_stderr = String::from_utf8(cmp_out.stderr).unwrap();
    assert!(cmp_stderr.contains("WARNING"), "{cmp_stderr}");
    let cmp_stdout = String::from_utf8(cmp_out.stdout).unwrap();
    assert!(run_source(&cmp_stdout).unwrap().contradiction_count() == 1);
}

#[test]
fn exponentiation_precedence_stored_equality_limits_and_layer_zero_isolation() {
    let src = r#"
        # Precedence and grouping
        check -2^2 == -4
        check (-2)^2 == +4
        check 2 * 3^2 == 18
        check 2^3^2 == 512
        check (2^3)^2 == 64
        check 1 / 2^3 == 1/8
        check (1/2)^3 == 1/8

        # Unit powers vs. parenthesized quantity powers
        check 3px^2 == 3px^2
        check (3px)^2 == 9px^2
        check 3 * (1px)^2 == 3px^2
        check (5a)^4 == 625a^4

        # Stored equality on mixed plain + recorded ratios
        let p = 2 + 1/3
        check p^1 == p
        check p^2 == p * p
        check p^3 == p * p * p
        check p^5 == p^2 * p^3

        # Multinomial 11th power matches repeated multiplication exactly
        let poly = 1/2 + 1x/3 + 1x^2/5
        let pow11 = poly^11
        let pow11_rep = repeat 10 times from poly with v -> v * poly
        check pow11 == pow11_rep

        # Works with lists, functions, unary prefix ops, and algebraic extensions
        let xs = [3, 4]
        check xs[0]^2 + xs[1]^2 == 25
        check simplify (1/2 + 1/3)^2 == 25/36

        define f(x) = -x^2 + 5
        check f(2) == +1
        check (4 + 1h)^3 == 64 + 48h + 12h^2 + 1h^3

        define i as i^2 = -1
        check (1 + i)^4 == -4 + 0 * i
        check base of (1 + i)^4 == -4/1

        define dx as dx^2 = 0
        check (4 + dx)^3 == 64 + 48 * dx
    "#;
    let report = run_source(src).unwrap();
    assert_eq!(report.checks_passed, 23);

    // Round-trip through both expand and compact preserving every grouping and result.
    let expanded = expand_source(src).unwrap();
    assert!(expanded.contains("-2^2"));
    assert!(expanded.contains("(-2)^2"));
    assert!(expanded.contains("2^3^2"));
    assert!(expanded.contains("(2^3)^2"));
    assert!(expanded.contains("(3px)^2"));
    assert!(expanded.contains("(5a)^4"));
    assert_eq!(run_source(&expanded).unwrap().checks_passed, 23);
    let compacted = compact_source(&expanded).unwrap();
    assert_eq!(run_source(&compacted).unwrap().checks_passed, 23);

    // Ambiguous unparenthesized grained bases are rejected with dynamic, general wording.
    let ambig = run_source("show 5a ^ 4\n").unwrap_err().to_string();
    assert!(ambig.contains("5a^4"), "{ambig}");
    assert!(ambig.contains("(5a)^4"), "{ambig}");
    assert!(ambig.contains("`a`"), "{ambig}");
    assert!(
        !ambig.contains("square") && !ambig.contains("pixel"),
        "{ambig}"
    );

    let ambig_var = run_source("let n = 3\nshow 5a ^ n\n")
        .unwrap_err()
        .to_string();
    assert!(ambig_var.contains("(5a)^n"), "{ambig_var}");

    let ambig_pow = run_source("show 3px^2 ^ 3\n").unwrap_err().to_string();
    assert!(ambig_pow.contains("(3px^2)^3"), "{ambig_pow}");

    // Zero powers, negative exponents, grained exponents, ratio exponents, list bases,
    // and runaway powers are all rejected cleanly.
    for bad in [
        "show 2^0\n",
        "show 0^0\n",
        "show (3px)^0\n",
        "show (0px)^0\n",
        "show (1/2)^0\n",
        "define i as i^2 = -1\nshow i^0\n",
        "show 2^-3\n",
        "show 2^(-3)\n",
        "show 2^(1px)\n",
        "show 2^(1/2)\n",
        "show [1, 2]^2\n",
        "show 2^1000000000\n",
        "show 2^99999999999999999999\n",
    ] {
        assert!(
            run_source(bad).is_err(),
            "expected error for invalid power: {bad}"
        );
    }

    // Long right-associative chain hits MAX_EXPR_DEPTH cleanly instead of overflowing stack.
    let deep = format!("show {}\n", vec!["2"; 300].join("^"));
    assert!(run_source(&deep).is_err());

    // Layer 0 symbolic spaces keep full freedom to declare `^` as any custom operator.
    let layer0 = r#"
        space "Custom Power" {
          kind Thing
          symbols:
            a, b : Thing
          op infix ^ : (Thing, Thing) -> Thing
          distinct non_comm: (a ^ b) != (b ^ a)
        }

        prove ((a ^ b) != (b ^ a)) in "Custom Power" {
          1. (a ^ b) != (b ^ a) by non_comm
          Conclusion: from 1
        }
    "#;
    let l0_report = run_source(layer0).unwrap();
    assert_eq!(l0_report.proofs.len(), 1);
    assert_eq!(l0_report.contradiction_count(), 0);

    // P1: Repeated prefixed exponents and ambiguous grained chains return clean errors (no stack overflow).
    let neg_chain = format!("{}1\n", "1^-".repeat(2048));
    let neg_err = run_source(&neg_chain).unwrap_err().to_string();
    assert!(neg_err.contains("limit: 256"), "{neg_err}");

    let grained_chain = format!("{}1\n", "1a ^ ".repeat(2048));
    let grained_err = run_source(&grained_chain).unwrap_err().to_string();
    assert!(grained_err.contains("Ambiguous power"), "{grained_err}");

    // Valid prefixed exponent (`2^count of [5, 7]`) still works cleanly.
    assert_eq!(
        run_source("check 2^count of [5, 7] == 4\n")
            .unwrap()
            .checks_passed,
        1
    );

    // Zero/negative grained-power hints explain positive exponent rather than suggesting invalid `(5a)^0`.
    let zero_hint = run_source("5a ^ 0\n").unwrap_err().to_string();
    assert!(!zero_hint.contains("(5a)^0"), "{zero_hint}");
    assert!(zero_hint.contains("at least 1"), "{zero_hint}");
    let neg_hint = run_source("5a ^ -2\n").unwrap_err().to_string();
    assert!(!neg_hint.contains("(5a)^-2"), "{neg_hint}");

    // `2i^3` with `i` declared suggests `2 * i^3` or `(2 * i)^3` rather than `i * i`.
    let ext_pow_hint = run_source("define i as i^2 = -1\n2i^3\n")
        .unwrap_err()
        .to_string();
    assert!(ext_pow_hint.contains("2 * i^3"), "{ext_pow_hint}");
    assert!(ext_pow_hint.contains("(2 * i)^3"), "{ext_pow_hint}");

    // P2: Exact 65,536-bit boundary (`2^65535` fits, `2^65536` and 65,537+ bit sums/law squares reject).
    assert!(run_source("let ok = 2^65535\n").is_ok());
    assert!(run_source("let over = 2^65536\n").is_err());
    for over_expr in [
        "let a = 2^32767\nlet c = apply (-1) to (a + a)\n(c + c * 1x)^2\n",
        "let a = 2^32767\nlet c = apply (-1) to (a + a)\n(c - c * 1x)^2\n",
        "let a = 2^32767\nlet c = apply (-1) to (a + a)\n(c/1 + c * 1x/1)^2\n",
        "define t as t^2 = 16\n(t * 2^32767)^2\n",
        "let n = 3 * 2^32766\n(n + n * 1x)^2\n",
        "let n = 3 * 2^32766\n(n - n * 1x)^2\n",
        "let n = 3 * 2^32766\n(n/1 + n * 1x/1)^2\n",
        "define t as t^2 = 2\nlet n = 3 * 2^32766\n(n * t)^2\n",
    ] {
        let err = run_source(over_expr).unwrap_err().to_string();
        assert!(err.contains("65536"), "expected bit-limit error: {err}");
    }
    // Nilpotent `dx^2 = 0` with large `dx` coefficient (`40,002` bits) is NOT falsely rejected.
    assert!(run_source("define dx as dx^2 = 0\nlet z = (1 + 2^40000 * dx)^2\n").is_ok());

    // M1: Trailing tokens on the same line after a closing block `}` are rejected cleanly.
    for trailing in [
        "define f(x) { x * x } + 5\n",
        "grains { base px } + 1\n",
        "space \"S\" { kind K } + 1\n",
        "prove (1 = 1) in \"GRA\" {\n  1. 1 = 1 by same\n  Conclusion: from 1\n} + 1\n",
    ] {
        assert!(
            run_source(trailing).is_err(),
            "expected statement-end error for: {trailing}"
        );
    }

    // Distinct RZA amounts with identical squares and cubes (`{0,1,3,4}` vs `{0,1,2,3,4}`).
    let eq_sq = r#"
        let a = 1 + 1x + 1x^3 + 1x^4
        let b = a + 0x^2
        check a != b
        check a^2 == b^2
        check a^3 == b^3
    "#;
    assert_eq!(run_source(eq_sq).unwrap().checks_passed, 3);
}

#[test]
fn unit_scale_bounds_nilpotent_pow_subproof_lines_notation_and_cli() {
    use std::io::Write;
    use std::process::{Command, Stdio};

    // 1. Glued unit exponents & compound unit products respect MAX_POW_BITS everywhere
    // (direct calculation, unused define, and proof literals), while base units stay uncapped.
    assert!(run_source("grains {\n  base px\n  1mm = 1000px\n}\n1px^7000\n").is_ok());
    for over_unit in [
        "grains {\n  base px\n  1mm = 1000px\n}\n1mm^7000\n",
        "grains {\n  base px\n  1mm = 1000px\n  1cm = 10mm\n}\n1mm^3600·cm^2700\n",
        "grains {\n  base px\n  1mm = 1000px\n}\ndefine f(x) = 1mm^100000000\n",
        "grains {\n  base px\n  1mm = 1000px\n}\n0mm^7000\n",
        "grains {\n  base px\n  1mm = 1000px\n}\nprove (1mm^7000 = 1mm^7000) in \"RZA\" {\n  1. 1mm^7000 = 1mm^7000 by arithmetic\n  Conclusion: from 1\n}\n",
    ] {
        let err = run_source(over_unit).unwrap_err().to_string();
        assert!(err.contains("65536"), "expected unit bit limit: {err}");
    }

    // 2. Nilpotent `dx^2 = 0` power matches `z * z` cleanly at 65,536 bits.
    let nilp = "define dx as dx^2 = 0\nlet z = 2^65535 * dx\ncheck z * z == 0 + 0 * dx\ncheck z^2 == 0 + 0 * dx\n";
    assert_eq!(run_source(nilp).unwrap().checks_passed, 2);

    // 3. Nested contradiction subproof error reports inner `.ptg` line and `Step 1.2:`.
    let inner_err_src = "space \"S\" {\n  kind T\n  symbols:\n    a, b : T\n}\nprove (a != b) in \"S\" {\n  1. a != b by contradiction assuming a = b {\n    1. a = a by same\n    2. a = b by bogus_rule\n  }\n  Conclusion: from 1\n}\n";
    let inner_err = run_source(inner_err_src).unwrap_err();
    assert_eq!(inner_err.line, Some(9), "{inner_err}");
    assert!(inner_err.to_string().contains("Step 1.2:"), "{inner_err}");

    // 4. Space operation Notation is enforced at call sites while preserving word-prefix `neg(a)`.
    let bad_call_as_infix = "space \"S\" {\n  kind T\n  symbols:\n    a, b : T\n  op call f : (T, T) -> T\n  rule r: (a f b) = f(a, b)\n}\n";
    assert!(run_source(bad_call_as_infix)
        .unwrap_err()
        .to_string()
        .contains("op call"));
    let bad_infix_as_call = "space \"S\" {\n  kind T\n  symbols:\n    a, b : T\n  op infix plus : (T, T) -> T\n  rule r: plus(a, b) = (a plus b)\n}\n";
    assert!(run_source(bad_infix_as_call)
        .unwrap_err()
        .to_string()
        .contains("op infix"));

    // 5. CLI `--help` lists `--version`, idle `:abort` is handled cleanly, and `prove(...)` without space opens multiline.
    let bin = env!("CARGO_BIN_EXE_ptg");
    let help_out = Command::new(bin).arg("--help").output().unwrap();
    assert!(help_out.status.success());
    assert!(String::from_utf8(help_out.stdout)
        .unwrap()
        .contains("--version"));

    let mut repl = Command::new(bin)
        .arg("repl")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let mut stdin = repl.stdin.take().unwrap();
        stdin
            .write_all(b":abort\nprove(1 = 1) in \"GRA\"\n{\n  1. 1 = 1 by same\n  Conclusion: from 1\n}\nquit\n")
            .unwrap();
    }
    let repl_out = repl.wait_with_output().unwrap();
    let repl_stdout = String::from_utf8(repl_out.stdout).unwrap();
    let repl_stderr = String::from_utf8(repl_out.stderr).unwrap();
    assert!(repl_out.status.success(), "stderr: {repl_stderr}");
    assert!(repl_stderr.is_empty(), "stderr: {repl_stderr}");
    assert!(repl_stdout.contains("Nothing to cancel"), "{repl_stdout}");
    assert!(repl_stdout.contains("proof \"(1 = 1)\""), "{repl_stdout}");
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
