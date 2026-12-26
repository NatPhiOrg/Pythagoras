//! Format verified `.ptg` programs into either:
//! - **Expanded (human-readable) form** (`expand_source` / `ptg expand`): fills in every
//!   verified proof claim in aligned two-column format plus an automatic glossary of the
//!   symbols, operations, declared rules, and logical steps used in each proof.
//! - **Compact (terse/machine) form** (`compact_source` / `ptg compact`): strips redundant
//!   per-step claims while keeping the checked `prove` goal header and valid `.ptg` syntax.

use std::collections::{BTreeMap, BTreeSet};

use pythagoras_core::{Expression, Fact, Notation, Space, VerifiedProof, VerifiedStep};

use crate::ast::{
    format_unit_factors, ArithExpr, CondExpr, GrainDecl, NumberedStep, Program, ProofClaim,
    ProofDecl, ProofReason, SpaceClaim, SpaceDecl, SpaceExpr, SpaceItem, StepRef, Stmt,
};
use crate::error::LangResult;
use crate::eval::{eval_program, eval_program_with_notes, CheckedProof, StmtNote};
use crate::parser::parse;

/// Verify `source` and return the full human-readable (expanded) `.ptg` version,
/// including inline arithmetic evaluation notes and a plain-English glossary of
/// the terms, operations, and rules used in each proof.
pub fn expand_source(source: &str) -> LangResult<String> {
    let program = parse(source)?;
    let (report, notes) = eval_program_with_notes(&program)?;
    Ok(render_program(&program, &report.proofs, &notes, true))
}

/// Verify `source` and return the terse (compact) `.ptg` version with redundant
/// per-step claims and inline notes removed. The output remains a valid, checkable `.ptg` file.
pub fn compact_source(source: &str) -> LangResult<String> {
    Ok(compact_source_with_conflicts(source)?.0)
}

/// Verify `source` once and return both the compact `.ptg` output and the number of
/// proofs that contained a contradiction alert (so callers such as `ptg compact` do not
/// need to re-execute the program to warn on stderr).
pub fn compact_source_with_conflicts(source: &str) -> LangResult<(String, usize)> {
    let program = parse(source)?;
    let report = eval_program(&program)?;
    let conflicts = report.contradiction_count();
    let formatted = render_program(&program, &report.proofs, &[], false);
    Ok((formatted, conflicts))
}

fn render_program(
    program: &Program,
    proofs: &[CheckedProof],
    notes: &[StmtNote],
    expanded: bool,
) -> String {
    let mut blocks = Vec::new();
    let mut proof_idx = 0usize;

    let mut i = 0usize;
    while i < program.statements.len() {
        let Some(stmt) = program.statements.get(i) else {
            break;
        };
        match stmt {
            Stmt::Let { .. } | Stmt::Show { .. } | Stmt::Expr { .. } | Stmt::Check { .. } => {
                // Group consecutive statements of the same kind (`let` with `let`,
                // `show` with `show`, `check` with `check`) so each section stays
                // separated by blank lines and aligns tightly to its own width.
                let group_kind = core::mem::discriminant(stmt);
                let start = i;
                while let Some(s) = program.statements.get(i) {
                    if core::mem::discriminant(s) == group_kind {
                        i = i.saturating_add(1);
                    } else {
                        break;
                    }
                }
                blocks.push(render_arith_group(
                    program.statements.get(start..i).unwrap_or(&[]),
                    notes.get(start..i).unwrap_or(&[]),
                    expanded,
                ));
            }
            Stmt::Grains { decls, .. } => {
                let mut lines = vec!["grains".to_string(), "{".to_string()];
                for d in decls {
                    match d {
                        GrainDecl::Base { name, .. } => lines.push(format!("  base {name}")),
                        GrainDecl::Derived {
                            name,
                            factor,
                            of_unit,
                            ..
                        } => lines.push(format!("  1{name} = {factor}{of_unit}")),
                    }
                }
                lines.push("}".to_string());
                blocks.push(lines.join("\n"));
                i = i.saturating_add(1);
            }
            Stmt::DefineFn {
                name,
                params,
                locals,
                body,
                ..
            } => {
                if locals.is_empty() {
                    blocks.push(format!(
                        "define {name}({}) = {}",
                        params.join(", "),
                        fmt_arith(body)
                    ));
                } else {
                    let mut lines = vec![
                        format!("define {name}({})", params.join(", ")),
                        "{".to_string(),
                    ];
                    for (_, lname, lexpr) in locals {
                        lines.push(format!("  let {lname} = {}", fmt_arith(lexpr)));
                    }
                    lines.push(format!("  {}", fmt_arith(body)));
                    lines.push("}".to_string());
                    blocks.push(lines.join("\n"));
                }
                i = i.saturating_add(1);
            }
            Stmt::DefineExt {
                symbol, square_law, ..
            } => {
                blocks.push(format!("define {symbol} as {symbol}^2 = {square_law}"));
                i = i.saturating_add(1);
            }
            Stmt::Space(space) => {
                blocks.push(fmt_space_decl(space));
                i = i.saturating_add(1);
            }
            Stmt::Proof(decl) => {
                if let Some(checked) = proofs.get(proof_idx) {
                    blocks.push(fmt_proof_decl(decl, checked, expanded));
                    proof_idx = proof_idx.saturating_add(1);
                }
                i = i.saturating_add(1);
            }
        }
    }

    let mut out = blocks.join("\n\n");
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

fn render_arith_group(stmts: &[Stmt], notes: &[StmtNote], expanded: bool) -> String {
    let mut rendered: Vec<String> = Vec::with_capacity(stmts.len());
    let mut max_inline_width = 0usize;

    for (idx, stmt) in stmts.iter().enumerate() {
        let line = match stmt {
            Stmt::Let { name, expr, .. } => format!("let {name} = {}", fmt_arith(expr)),
            Stmt::Show { expr, .. } => format!("show {}", fmt_arith(expr)),
            Stmt::Expr { expr, .. } => fmt_arith(expr),
            Stmt::Check { check, .. } => format!("check {}", fmt_cond(check)),
            _ => String::new(),
        };
        if expanded && matches!(notes.get(idx), Some(StmtNote::Inline(_))) {
            max_inline_width = max_inline_width.max(line.len());
        }
        rendered.push(line);
    }

    let mut out_lines = Vec::with_capacity(stmts.len());
    for (idx, line) in rendered.into_iter().enumerate() {
        if !expanded {
            out_lines.push(line);
            continue;
        }
        match notes.get(idx) {
            Some(StmtNote::Inline(comment)) => {
                let gap = max_inline_width
                    .saturating_sub(line.len())
                    .saturating_add(3);
                let pad = " ".repeat(gap);
                out_lines.push(format!("{line}{pad}# {comment}"));
            }
            Some(StmtNote::Lines(sub_lines)) => {
                out_lines.push(line);
                for sl in sub_lines {
                    out_lines.push(format!("#   {sl}"));
                }
            }
            _ => out_lines.push(line),
        }
    }
    out_lines.join("\n")
}

fn quote_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len().saturating_add(2));
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn fmt_space_decl(decl: &SpaceDecl) -> String {
    let header = match &decl.extends {
        Some(parent) => format!(
            "space {} starts with {}",
            quote_str(&decl.name),
            quote_str(parent)
        ),
        None => format!("space {}", quote_str(&decl.name)),
    };
    let mut lines = vec![header, "{".to_string()];
    let mut in_symbols_block = false;
    for item in &decl.items {
        match item {
            SpaceItem::Symbols { names, kind, .. } => {
                if !in_symbols_block {
                    lines.push("  symbols:".to_string());
                    in_symbols_block = true;
                }
                lines.push(format!("    {} : {kind}", names.join(", ")));
            }
            SpaceItem::Kinds { names, .. } => {
                in_symbols_block = false;
                lines.push(format!("  kind {}", names.join(", ")));
            }
            SpaceItem::Op {
                notation,
                name,
                inputs,
                output,
                ..
            } => {
                in_symbols_block = false;
                let style = match notation {
                    Notation::Call => "call",
                    Notation::Infix => "infix",
                    Notation::Prefix => "prefix",
                };
                lines.push(format!(
                    "  op {style} {name} : ({}) -> {output}",
                    inputs.join(", ")
                ));
            }
            SpaceItem::Rule {
                name,
                vars,
                conditions,
                conclusion,
                ..
            } => {
                in_symbols_block = false;
                let kw =
                    if conditions.is_empty() && matches!(conclusion, SpaceClaim::Distinct(_, _)) {
                        "distinct"
                    } else {
                        "rule"
                    };
                let var_part = if vars.is_empty() {
                    String::new()
                } else {
                    let parts: Vec<String> =
                        vars.iter().map(|(k, v)| format!("{k}: {v}")).collect();
                    format!(" ({})", parts.join(", "))
                };
                if conditions.is_empty() {
                    lines.push(format!(
                        "  {kw} {name}{var_part}: {}",
                        fmt_space_claim(conclusion)
                    ));
                } else {
                    let conds: Vec<String> = conditions.iter().map(fmt_space_claim).collect();
                    lines.push(format!(
                        "  {kw} {name}{var_part}: if {} then {}",
                        conds.join(" and "),
                        fmt_space_claim(conclusion)
                    ));
                }
            }
        }
    }
    lines.push("}".to_string());
    lines.join("\n")
}

fn fmt_proof_decl(decl: &ProofDecl, checked: &CheckedProof, expanded: bool) -> String {
    let verified = checked.proof();
    let space = verified.space();
    let mut lines = Vec::new();

    if expanded {
        let warnings = verified.contradiction_warnings();
        if !warnings.is_empty() {
            lines.push(
                "# WARNING: Contradiction detected in this proof's premises or space rules:"
                    .to_string(),
            );
            for w in warnings {
                lines.push(format!("# WARNING:   - {w}"));
            }
            lines.push(String::new());
        }
        append_glossary(decl, verified, &mut lines);
    }

    let goals: Vec<String> = decl
        .goals
        .iter()
        .map(|g| format!("({})", fmt_proof_claim_ast(g)))
        .collect();
    let for_part = if decl.vars.is_empty() {
        String::new()
    } else {
        let parts: Vec<String> = decl.vars.iter().map(|(k, v)| format!("{k}: {v}")).collect();
        format!(" for ({})", parts.join(", "))
    };
    lines.push(format!(
        "prove {} in {}{for_part}",
        goals.join(" and "),
        quote_str(&decl.space_name)
    ));
    if expanded {
        lines.push(String::new());
    }
    lines.push("{".to_string());
    fmt_steps(
        space,
        checked,
        &decl.steps,
        verified.steps(),
        2,
        expanded,
        &mut lines,
    );
    if !decl.conclusions.is_empty() {
        if expanded {
            lines.push(String::new());
            for (idx, item) in decl.conclusions.iter().enumerate() {
                let claim_str = verified
                    .step(item.from_step)
                    .map(|s| fmt_fact_as_claim(space, s.fact()))
                    .unwrap_or_default();
                let prefix = if idx == 0 {
                    "  Conclusion: "
                } else {
                    "          and "
                };
                lines.push(format!(
                    "{prefix}({claim_str}) from line {}",
                    item.from_step
                ));
            }
        } else {
            let nums: Vec<String> = decl
                .conclusions
                .iter()
                .map(|c| c.from_step.to_string())
                .collect();
            lines.push(format!("  Conclusion: from {}", nums.join(", ")));
        }
    }
    lines.push("}".to_string());
    lines.join("\n")
}

fn fmt_steps(
    space: &Space,
    checked: &CheckedProof,
    ast_steps: &[NumberedStep],
    verified_steps: &[VerifiedStep],
    indent: usize,
    expanded: bool,
    out: &mut Vec<String>,
) {
    let pad = " ".repeat(indent);

    // Pre-compute alignment width for clean two-column expanded proofs, capped so one
    // unusually long claim never pushes every other step far off to the right.
    const MAX_ALIGN_WIDTH: usize = 80;
    let mut rendered_claims: Vec<String> = Vec::with_capacity(ast_steps.len());
    let mut max_claim_width = 0usize;
    if expanded {
        for (ast, ver) in ast_steps.iter().zip(verified_steps.iter()) {
            let claim_str = fmt_fact_as_claim(space, ver.fact());
            if !matches!(ast.reason, ProofReason::Contradiction { .. })
                && claim_str.len() <= MAX_ALIGN_WIDTH
            {
                max_claim_width = max_claim_width.max(claim_str.len());
            }
            rendered_claims.push(claim_str);
        }
    }

    let total_steps = ast_steps.len();
    for (idx, (ast, ver)) in ast_steps.iter().zip(verified_steps.iter()).enumerate() {
        match &ast.reason {
            ProofReason::Contradiction {
                assumption_left,
                assumption_right,
                steps: sub_ast,
            } => {
                if expanded {
                    let claim_str = rendered_claims.get(idx).cloned().unwrap_or_default();
                    out.push(format!(
                        "{pad}{}. {claim_str}   by contradiction",
                        ast.number
                    ));
                    out.push(format!(
                        "{pad}   assuming {assumption_left} = {assumption_right}"
                    ));
                } else {
                    out.push(format!(
                        "{pad}{}. by contradiction assuming {assumption_left} = {assumption_right}",
                        ast.number
                    ));
                }
                out.push(format!("{pad}{{"));
                let derived_ver = ver
                    .sub_steps()
                    .split_first()
                    .map_or(&[][..], |(_, rest)| rest);
                fmt_steps(
                    space,
                    checked,
                    sub_ast,
                    derived_ver,
                    indent.saturating_add(2),
                    expanded,
                    out,
                );
                out.push(format!("{pad}}}"));
                if expanded && idx.saturating_add(1) < total_steps {
                    out.push(String::new());
                }
            }
            _ => {
                if expanded {
                    let claim_str = rendered_claims.get(idx).cloned().unwrap_or_default();
                    let gap = max_claim_width
                        .saturating_sub(claim_str.len())
                        .saturating_add(3);
                    let spaces = " ".repeat(gap);
                    let reason_str = fmt_reason(&ast.reason, true, ver.fact(), space);
                    let suffix = if matches!(ast.reason, ProofReason::Arithmetic) {
                        ver.external_premise_id()
                            .and_then(|id| checked.arithmetic_witness(id))
                            .map(|w| format!("  # {}", w.summary()))
                            .unwrap_or_default()
                    } else {
                        String::new()
                    };
                    out.push(format!(
                        "{pad}{}. {claim_str}{spaces}by {reason_str}{suffix}",
                        ast.number
                    ));
                } else {
                    match &ast.reason {
                        ProofReason::Tree => {
                            let claim_str = fmt_fact_as_claim(space, ver.fact());
                            out.push(format!("{pad}{}. {claim_str} by tree", ast.number));
                        }
                        ProofReason::Arithmetic => {
                            let claim_str = fmt_fact_as_claim(space, ver.fact());
                            out.push(format!("{pad}{}. {claim_str} by arithmetic", ast.number));
                        }
                        _ => {
                            let reason_str = fmt_reason(&ast.reason, false, ver.fact(), space);
                            out.push(format!("{pad}{}. by {reason_str}", ast.number));
                        }
                    }
                }
            }
        }
    }
}

fn fmt_reason(reason: &ProofReason, expanded: bool, fact: &Fact, space: &Space) -> String {
    match reason {
        ProofReason::Same(_) => {
            if expanded {
                "same".to_string()
            } else if let Fact::Equal { left, .. } = fact {
                format!("same {}", fmt_expr_side(space, left))
            } else {
                "same".to_string()
            }
        }
        ProofReason::Flip(r) => {
            if expanded {
                format!("flip on {}", fmt_step_ref_expanded(*r))
            } else {
                format!("flip {}", fmt_step_ref_compact(*r))
            }
        }
        ProofReason::Chain(a, b) => {
            if expanded {
                format!(
                    "chain on ({}, {})",
                    fmt_step_ref_expanded(*a),
                    fmt_step_ref_expanded(*b)
                )
            } else {
                format!(
                    "chain {}, {}",
                    fmt_step_ref_compact(*a),
                    fmt_step_ref_compact(*b)
                )
            }
        }
        ProofReason::Replace { op, steps } => {
            if expanded {
                let refs: Vec<String> = steps.iter().map(|r| fmt_step_ref_expanded(*r)).collect();
                format!("replace {op} on ({})", refs.join(", "))
            } else {
                let refs: Vec<String> = steps.iter().map(|r| fmt_step_ref_compact(*r)).collect();
                format!("replace {op} ({})", refs.join(", "))
            }
        }
        ProofReason::ByRule {
            rule,
            bindings,
            because_of,
        } => {
            let mut out = rule.clone();
            if !bindings.is_empty() {
                let parts: Vec<String> =
                    bindings.iter().map(|(k, v)| format!("{k} = {v}")).collect();
                out.push_str(&format!(" ({})", parts.join(", ")));
            }
            if !because_of.is_empty() {
                if expanded {
                    out.push_str(&format!(" because of {}", fmt_because_expanded(because_of)));
                } else {
                    let refs: Vec<String> = because_of
                        .iter()
                        .map(|r| fmt_step_ref_compact(*r))
                        .collect();
                    out.push_str(&format!(" because {}", refs.join(", ")));
                }
            }
            out
        }
        ProofReason::Tree => "tree".to_string(),
        ProofReason::Arithmetic => "arithmetic".to_string(),
        ProofReason::Conflict(a, b) => {
            if expanded {
                match (*a, *b) {
                    (StepRef::Number(x), StepRef::Number(y)) => {
                        format!("conflict on lines {x}, {y}")
                    }
                    _ => format!(
                        "conflict on ({}, {})",
                        fmt_step_ref_expanded(*a),
                        fmt_step_ref_expanded(*b)
                    ),
                }
            } else {
                format!(
                    "conflict {}, {}",
                    fmt_step_ref_compact(*a),
                    fmt_step_ref_compact(*b)
                )
            }
        }
        ProofReason::Contradiction { .. } => "contradiction".to_string(),
    }
}

fn fmt_step_ref_compact(r: StepRef) -> String {
    match r {
        StepRef::Number(n) => n.to_string(),
        StepRef::Assumption => "assumption".to_string(),
    }
}

fn fmt_step_ref_expanded(r: StepRef) -> String {
    match r {
        StepRef::Number(n) => format!("line {n}"),
        StepRef::Assumption => "assumption".to_string(),
    }
}

fn fmt_because_expanded(refs: &[StepRef]) -> String {
    match refs {
        [single] => fmt_step_ref_expanded(*single),
        many if many.iter().all(|r| matches!(r, StepRef::Number(_))) => {
            let nums: Vec<String> = many.iter().map(|r| fmt_step_ref_compact(*r)).collect();
            format!("lines {}", nums.join(", "))
        }
        many => {
            let parts: Vec<String> = many.iter().map(|r| fmt_step_ref_expanded(*r)).collect();
            format!("({})", parts.join(", "))
        }
    }
}

fn fmt_expr_side(space: &Space, expr: &Expression) -> String {
    let rendered = space.format_expr(expr);
    if let Expression::Combine { op, .. } = expr {
        if let Some(decl) = space.op(op) {
            if decl.notation == Notation::Infix {
                return format!("({rendered})");
            }
        }
    }
    rendered
}

fn fmt_fact_as_claim(space: &Space, fact: &Fact) -> String {
    match fact {
        Fact::Equal { left, right, .. } => {
            format!("{} = {}", space.format_expr(left), space.format_expr(right))
        }
        Fact::Distinct { left, right, .. } => {
            format!(
                "{} != {}",
                space.format_expr(left),
                space.format_expr(right)
            )
        }
        Fact::SameStructure { left, right, .. } => {
            format!(
                "{} has same structure as {}",
                fmt_expr_side(space, left),
                fmt_expr_side(space, right)
            )
        }
        Fact::DifferentStructure { left, right, .. } => {
            format!(
                "{} has different structure from {}",
                fmt_expr_side(space, left),
                fmt_expr_side(space, right)
            )
        }
        Fact::Contradiction { .. } => "contradiction".to_string(),
    }
}

// -----------------------------------------------------------------------------
// Automatic plain-English glossary for expanded proofs
// -----------------------------------------------------------------------------

#[derive(Default)]
struct ProofUsage {
    symbols: BTreeSet<String>,
    ops: BTreeSet<String>,
    rules: BTreeSet<String>,
    used_same: bool,
    used_flip: bool,
    used_chain: bool,
    used_replace: bool,
    used_tree: bool,
    used_arithmetic: bool,
    used_conflict: bool,
    used_contradiction: bool,
}

fn collect_expr_usage(expr: &Expression, usage: &mut ProofUsage) {
    match expr {
        Expression::Symbol(name) => {
            usage.symbols.insert(name.clone());
        }
        Expression::Variable(_) => {}
        Expression::Combine { op, args } => {
            usage.ops.insert(op.clone());
            for a in args {
                collect_expr_usage(a, usage);
            }
        }
    }
}

fn collect_fact_usage(fact: &Fact, usage: &mut ProofUsage) {
    match fact {
        Fact::Equal { left, right, .. }
        | Fact::Distinct { left, right, .. }
        | Fact::SameStructure { left, right, .. }
        | Fact::DifferentStructure { left, right, .. }
        | Fact::Contradiction { left, right } => {
            collect_expr_usage(left, usage);
            collect_expr_usage(right, usage);
        }
    }
}

fn collect_steps_usage(
    ast_steps: &[NumberedStep],
    ver_steps: &[VerifiedStep],
    usage: &mut ProofUsage,
) {
    for (ast, ver) in ast_steps.iter().zip(ver_steps.iter()) {
        collect_fact_usage(ver.fact(), usage);
        match &ast.reason {
            ProofReason::Same(_) => usage.used_same = true,
            ProofReason::Flip(_) => usage.used_flip = true,
            ProofReason::Chain(_, _) => usage.used_chain = true,
            ProofReason::Replace { op, .. } => {
                usage.used_replace = true;
                usage.ops.insert(op.clone());
            }
            ProofReason::ByRule { rule, .. } => {
                usage.rules.insert(rule.clone());
            }
            ProofReason::Tree => usage.used_tree = true,
            ProofReason::Arithmetic => usage.used_arithmetic = true,
            ProofReason::Conflict(_, _) => usage.used_conflict = true,
            ProofReason::Contradiction { steps, .. } => {
                usage.used_contradiction = true;
                if let Some((assump, rest)) = ver.sub_steps().split_first() {
                    collect_fact_usage(assump.fact(), usage);
                    collect_steps_usage(steps, rest, usage);
                }
            }
        }
    }
}

fn append_glossary(decl: &ProofDecl, verified: &VerifiedProof, out: &mut Vec<String>) {
    let space = verified.space();
    let mut usage = ProofUsage::default();
    collect_steps_usage(&decl.steps, verified.steps(), &mut usage);

    out.push(format!("# Terms & Rules Used (space {:?}):", space.name()));
    out.push(String::new());

    if !usage.symbols.is_empty() {
        let mut by_kind: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for sym in &usage.symbols {
            let kind = space.symbol_kind(sym).unwrap_or("?").to_string();
            by_kind.entry(kind).or_default().push(sym.clone());
        }
        out.push("#   symbols:".to_string());
        for (kind, syms) in by_kind {
            out.push(format!("#     {} : {kind}", syms.join(", ")));
        }
        out.push(String::new());
    }

    if !usage.ops.is_empty() {
        out.push("#   operations:".to_string());
        for op_name in &usage.ops {
            if let Some(op) = space.op(op_name) {
                let style = match op.notation {
                    Notation::Call => "call",
                    Notation::Infix => "infix",
                    Notation::Prefix => "prefix",
                };
                out.push(format!(
                    "#     {style} {} : ({}) -> {}",
                    op.name,
                    op.inputs.join(", "),
                    op.output
                ));
            }
        }
        out.push(String::new());
    }

    if !usage.rules.is_empty() {
        out.push("#   rules:".to_string());
        for rule_name in &usage.rules {
            if let Some(rule) = space.rule(rule_name) {
                let statement = if rule.conditions.is_empty() {
                    rule.conclusion.format_in(space)
                } else {
                    let conds: Vec<String> =
                        rule.conditions.iter().map(|c| c.format_in(space)).collect();
                    format!(
                        "if {}, then {}",
                        conds.join(" and "),
                        rule.conclusion.format_in(space)
                    )
                };
                out.push(format!("#     {rule_name}: {statement}"));
            }
        }
        out.push(String::new());
    }

    let mut logic_notes = Vec::new();
    if usage.used_same {
        logic_notes.push("same                       every expression equals itself (X = X)");
    }
    if usage.used_flip {
        logic_notes.push("flip on line <n>           swap both sides of line n");
    }
    if usage.used_chain {
        logic_notes.push("chain on (<a>, <b>)        link A = B and B = C (or B != C)");
    }
    if usage.used_replace {
        logic_notes.push("replace <op> on (...)      substitute equal inputs inside an operation");
    }
    if usage.used_tree {
        logic_notes.push("tree                       inspect expression tree shape directly");
    }
    if usage.used_arithmetic {
        logic_notes.push("arithmetic                 verify a concrete Layer 1 calculation");
    }
    if usage.used_conflict {
        logic_notes
            .push("conflict on lines <a>, <b> show an equality and distinctness line contradict");
    }
    if usage.used_contradiction {
        logic_notes
            .push("contradiction              assume the opposite and derive a contradiction");
    }
    if !logic_notes.is_empty() {
        out.push("#   logical steps:".to_string());
        for note in logic_notes {
            out.push(format!("#     {note}"));
        }
        out.push(String::new());
    }
}

// -----------------------------------------------------------------------------
// AST formatting helpers for arithmetic, spaces, and goals
// -----------------------------------------------------------------------------

fn fmt_space_claim(claim: &SpaceClaim) -> String {
    match claim {
        SpaceClaim::Equal(l, r) => format!("{l} = {r}"),
        SpaceClaim::Distinct(l, r) => format!("{l} != {r}"),
    }
}

fn fmt_space_expr_top(expr: &SpaceExpr) -> String {
    match expr {
        SpaceExpr::Infix { op, left, right } => format!("{left} {op} {right}"),
        other => other.to_string(),
    }
}

fn fmt_proof_claim_ast(claim: &ProofClaim) -> String {
    match claim {
        ProofClaim::Equal(l, r) => format!("{} = {}", fmt_space_expr_top(l), fmt_space_expr_top(r)),
        ProofClaim::Distinct(l, r) => {
            format!("{} != {}", fmt_space_expr_top(l), fmt_space_expr_top(r))
        }
        ProofClaim::SameStructure(l, r) => format!("{l} has same structure as {r}"),
        ProofClaim::DifferentStructure(l, r) => format!("{l} has different structure from {r}"),
        ProofClaim::Contradiction => "contradiction".to_string(),
    }
}

fn arith_prec(expr: &ArithExpr) -> u8 {
    match expr {
        ArithExpr::If { .. }
        | ArithExpr::Measure { .. }
        | ArithExpr::Apply { .. }
        | ArithExpr::Cancel { .. }
        | ArithExpr::Repeat { .. }
        | ArithExpr::Map { .. }
        | ArithExpr::Zip { .. } => 0,
        ArithExpr::Range { .. } => 1,
        ArithExpr::Add { .. } | ArithExpr::Sub { .. } => 2,
        ArithExpr::Mul { .. } | ArithExpr::Div { .. } => 3,
        ArithExpr::Pos { .. }
        | ArithExpr::Neg { .. }
        | ArithExpr::Combine { .. }
        | ArithExpr::Simplify { .. }
        | ArithExpr::Direction { .. }
        | ArithExpr::PropOf { .. } => 4,
        ArithExpr::Pow { .. } => 5,
        ArithExpr::Int { .. }
        | ArithExpr::Grained { .. }
        | ArithExpr::Var { .. }
        | ArithExpr::Call { .. }
        | ArithExpr::List { .. }
        | ArithExpr::Index { .. } => 6,
    }
}

fn fmt_child(expr: &ArithExpr, min_prec: u8) -> String {
    if arith_prec(expr) < min_prec {
        format!("({})", fmt_arith(expr))
    } else {
        fmt_arith(expr)
    }
}

fn fmt_arith(expr: &ArithExpr) -> String {
    match expr {
        ArithExpr::Int { digits, .. } => digits.clone(),
        ArithExpr::Grained {
            digits, factors, ..
        } => format!("{digits}{}", format_unit_factors(factors)),
        ArithExpr::Var { name, .. } => name.clone(),
        ArithExpr::Pos { inner, .. } => format!("+{}", fmt_child(inner, 4)),
        ArithExpr::Neg { inner, .. } => format!("-{}", fmt_child(inner, 4)),
        ArithExpr::Add { left, right, .. } => {
            format!("{} + {}", fmt_child(left, 2), fmt_child(right, 3))
        }
        ArithExpr::Sub { left, right, .. } => {
            format!("{} - {}", fmt_child(left, 2), fmt_child(right, 3))
        }
        ArithExpr::Mul { left, right, .. } => {
            format!("{} * {}", fmt_child(left, 3), fmt_child(right, 4))
        }
        ArithExpr::Div { left, right, .. } => {
            format!("{} / {}", fmt_child(left, 3), fmt_child(right, 4))
        }
        ArithExpr::Pow { base, exp, .. } => {
            let left = if matches!(base.as_ref(), ArithExpr::Grained { .. }) {
                format!("({})", fmt_arith(base))
            } else {
                fmt_child(base, 6)
            };
            format!("{left}^{}", fmt_child(exp, 5))
        }
        ArithExpr::Measure { total, step, .. } => {
            format!("measure {} by {}", fmt_arith(total), fmt_arith(step))
        }
        ArithExpr::Combine { inner, .. } => format!("combine {}", fmt_child(inner, 4)),
        ArithExpr::Simplify { inner, .. } => format!("simplify {}", fmt_child(inner, 4)),
        ArithExpr::Direction { inner, .. } => format!("direction {}", fmt_child(inner, 4)),
        ArithExpr::Apply { change, target, .. } => {
            format!("apply {} to {}", fmt_child(change, 2), fmt_arith(target))
        }
        ArithExpr::Cancel { factor, ratio, .. } => {
            format!("cancel {} in {}", fmt_child(factor, 2), fmt_arith(ratio))
        }
        ArithExpr::Repeat {
            times,
            start,
            var,
            body,
            ..
        } => format!(
            "repeat {} times from {} with {var} -> {}",
            fmt_arith(times),
            fmt_arith(start),
            fmt_arith(body)
        ),
        ArithExpr::If {
            cond,
            then_branch,
            else_branch,
            ..
        } => format!(
            "if {} then {} else {}",
            fmt_cond(cond),
            fmt_arith(then_branch),
            fmt_arith(else_branch)
        ),
        ArithExpr::Call { name, args, .. } => {
            let rendered: Vec<String> = args.iter().map(fmt_arith).collect();
            format!("{name}({})", rendered.join(", "))
        }
        ArithExpr::List { items, .. } => {
            let rendered: Vec<String> = items.iter().map(fmt_arith).collect();
            format!("[{}]", rendered.join(", "))
        }
        ArithExpr::Index { target, index, .. } => {
            format!("{}[{}]", fmt_child(target, 6), fmt_arith(index))
        }
        ArithExpr::Range { start, end, .. } => {
            format!("{} to {}", fmt_child(start, 2), fmt_child(end, 2))
        }
        ArithExpr::PropOf { prop, inner, .. } => format!("{prop} of {}", fmt_child(inner, 4)),
        ArithExpr::Map {
            list, var, body, ..
        } => format!(
            "map {} with {var} -> {}",
            fmt_child(list, 1),
            fmt_arith(body)
        ),
        ArithExpr::Zip {
            left,
            right,
            left_var,
            right_var,
            body,
            ..
        } => format!(
            "zip {}, {} with ({left_var}, {right_var}) -> {}",
            fmt_child(left, 1),
            fmt_child(right, 1),
            fmt_arith(body)
        ),
    }
}

fn fmt_cond(cond: &CondExpr) -> String {
    match cond {
        CondExpr::Equal(a, b) => format!("{} == {}", fmt_arith(a), fmt_arith(b)),
        CondExpr::NotEqual(a, b) => format!("{} != {}", fmt_arith(a), fmt_arith(b)),
        CondExpr::Less(a, b) => format!("{} < {}", fmt_arith(a), fmt_arith(b)),
        CondExpr::LessEq(a, b) => format!("{} <= {}", fmt_arith(a), fmt_arith(b)),
        CondExpr::Greater(a, b) => format!("{} > {}", fmt_arith(a), fmt_arith(b)),
        CondExpr::GreaterEq(a, b) => format!("{} >= {}", fmt_arith(a), fmt_arith(b)),
        CondExpr::SameProportion(a, b) => {
            format!("same_proportion({}, {})", fmt_arith(a), fmt_arith(b))
        }
    }
}
