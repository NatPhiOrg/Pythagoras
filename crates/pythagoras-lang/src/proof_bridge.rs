//! Layer 0 space/proof execution and Layer 1 `by arithmetic` bridge for `.ptg` (Layer 2).
//!
//! Isolated from arithmetic expression evaluation so the trust boundary between Layer 0
//! (`pythagoras-core` proof verification) and Layer 1 (`pythagoras-arith` concrete witnesses)
//! lives in one self-contained module.

use std::collections::{BTreeMap, BTreeSet};

use pythagoras_arith::{Amount, Count, GrainTable, Unit};
use pythagoras_core::{
    verify_proof, verify_proof_with_external, Claim, Expression, Fact, Notation, ProofScript,
    Space, Step, VerifiedProof, VerifiedStep,
};

use crate::ast::{
    NumberedStep, ProofClaim, ProofDecl, ProofReason, SpaceClaim, SpaceDecl, SpaceExpr, SpaceItem,
    StepRef,
};
use crate::builtin_spaces::{is_reserved_builtin_space_name, resolve_builtin_space_alias};
use crate::error::{LangError, LangResult};
use crate::eval::{tick_eval_step, Env};
use crate::lexer::{lex, TokenKind};
use crate::parser::{validate_binding_name, validate_infix_word_name};

/// Arithmetic equality mode for spaces bridged to Layer 1 (`pythagoras-arith`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArithMode {
    /// `"Grained Arithmetic"` (`"GRA"`): value equality (ignoring recorded zero-valued grains).
    Grained,
    /// `"Recorded Zero Arithmetic"` (`"RZA"`): recorded-zero equality (preserving every recorded zero grain).
    RecordedZero,
}

impl ArithMode {
    /// Short plain-English label for this arithmetic mode (`"GRA"` or `"RZA"`).
    pub fn label(self) -> &'static str {
        match self {
            Self::Grained => "GRA",
            Self::RecordedZero => "RZA",
        }
    }
}

/// One sealed Layer 1 calculation witness attached to a [`CheckedProof`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArithmeticWitness {
    id: usize,
    mode: ArithMode,
    left_value: Amount,
    right_value: Amount,
}

impl ArithmeticWitness {
    /// Unique proof-local external premise ID matching [`pythagoras_core::VerifiedStep::external_premise_id`].
    pub fn id(&self) -> usize {
        self.id
    }

    /// Arithmetic mode (`GRA` or `RZA`) under which this witness was checked.
    pub fn mode(&self) -> ArithMode {
        self.mode
    }

    /// Exact Layer 1 evaluated left-hand side (with full recorded domain).
    pub fn left_value(&self) -> &Amount {
        &self.left_value
    }

    /// Exact Layer 1 evaluated right-hand side (with full recorded domain).
    pub fn right_value(&self) -> &Amount {
        &self.right_value
    }

    /// Plain-English summary of this calculation for `ptg expand` comments and diagnostics.
    pub fn summary(&self) -> String {
        let mode = self.mode.label();
        if self.left_value == self.right_value {
            format!("both = {} ({mode})", self.left_value)
        } else if self.left_value.same_value(&self.right_value) {
            match self.mode {
                ArithMode::Grained => format!(
                    "same value: {} and {} ({mode})",
                    self.left_value, self.right_value
                ),
                ArithMode::RecordedZero => format!(
                    "different recorded zeros: {} vs {} ({mode})",
                    self.left_value, self.right_value
                ),
            }
        } else {
            format!("{} != {} ({mode})", self.left_value, self.right_value)
        }
    }
}

/// One verified Layer 0 proof paired with the exact 1-based step number(s)
/// cited in the `.ptg` `Conclusion:` clause, its arithmetic interpretation
/// (if checked inside `"GRA"`, `"RZA"`, or a descendant), and any sealed Layer 1
/// arithmetic witnesses.
#[derive(Debug, Clone)]
pub struct CheckedProof {
    proof: VerifiedProof,
    cited_steps: Vec<usize>,
    arithmetic_witnesses: Vec<ArithmeticWitness>,
    arith_mode: Option<ArithMode>,
    grain_table: Option<GrainTable>,
}

impl CheckedProof {
    /// Returns the underlying sealed Layer 0 proof record.
    pub fn proof(&self) -> &VerifiedProof {
        &self.proof
    }

    /// Returns the exact 1-based step numbers cited in `Conclusion:`.
    pub fn cited_steps(&self) -> &[usize] {
        &self.cited_steps
    }

    /// Returns the exact verified fact(s) cited in the `.ptg` `Conclusion:` clause.
    pub fn cited_facts(&self) -> Vec<&Fact> {
        self.cited_steps
            .iter()
            .filter_map(|&n| self.proof.fact(n))
            .collect()
    }

    /// Returns all sealed Layer 1 arithmetic witnesses used in this proof.
    pub fn arithmetic_witnesses(&self) -> &[ArithmeticWitness] {
        &self.arithmetic_witnesses
    }

    /// Look up one sealed Layer 1 arithmetic witness by its external premise ID.
    pub fn arithmetic_witness(&self, id: usize) -> Option<&ArithmeticWitness> {
        self.arithmetic_witnesses.iter().find(|w| w.id == id)
    }

    /// Returns the arithmetic mode (`GRA` or `RZA`) of the space in which this proof
    /// was checked, or `None` for pure symbolic spaces.
    pub fn arith_mode(&self) -> Option<ArithMode> {
        self.arith_mode
    }

    /// Returns a snapshot of the frozen [`GrainTable`] active when this proof was checked
    /// (always `None` for pure symbolic spaces or arithmetic spaces with no explicit `grains` block).
    pub fn grain_table(&self) -> Option<&GrainTable> {
        self.grain_table.as_ref()
    }

    /// Returns `true` if this proof contains any top-level or assumption-independent contradiction.
    pub fn has_contradiction(&self) -> bool {
        self.proof.has_contradiction()
    }

    /// Returns plain-English alerts describing every contradiction detected in this
    /// proof together with the exact step number(s) where each conflict occurs.
    pub fn contradiction_warnings(&self) -> Vec<String> {
        self.proof.contradiction_warnings()
    }

    /// Render the verified proof in plain English, enriching steps backed by a
    /// matching sealed [`ArithmeticWitness`] with their verified arithmetic summary.
    pub fn render(&self) -> String {
        if self.arithmetic_witnesses.is_empty() {
            return self.proof.render();
        }
        let space = self.proof.space();
        let mut lines = Vec::with_capacity(self.proof.steps().len().saturating_add(4));
        lines.push(format!(
            "proof \"{}\" in space \"{}\":",
            self.proof.title(),
            space.name(),
        ));
        for warning in self.contradiction_warnings() {
            lines.push(format!("  WARNING: {warning}"));
        }
        render_checked_steps(self, space, self.proof.steps(), 2, &mut lines);
        lines.join("\n")
    }
}

fn render_checked_steps(
    checked: &CheckedProof,
    space: &Space,
    steps: &[VerifiedStep],
    indent: usize,
    out: &mut Vec<String>,
) {
    let pad = " ".repeat(indent);
    for step in steps {
        let label = if step.step_number() == 0 {
            "assumption".to_string()
        } else {
            format!("step {}", step.step_number())
        };
        let reason = match step
            .external_premise_id()
            .and_then(|id| checked.arithmetic_witness(id))
        {
            Some(witness) => format!(
                "by arithmetic ({}): {}",
                witness.mode().label(),
                witness.summary()
            ),
            None => step.reason().to_string(),
        };
        out.push(format!(
            "{pad}{label}: {}  [{reason}]",
            step.fact().format_in(space),
        ));
        if !step.sub_steps().is_empty() {
            render_checked_steps(
                checked,
                space,
                step.sub_steps(),
                indent.saturating_add(4),
                out,
            );
        }
    }
}

impl Env {
    // -------------------------------------------------------------------------
    // Layer 0 Space & Proof execution
    // -------------------------------------------------------------------------

    pub(crate) fn exec_space(&mut self, decl: &SpaceDecl) -> LangResult<()> {
        if is_reserved_builtin_space_name(&decl.name) {
            return Err(LangError::at(
                decl.line,
                format!(
                    "Cannot declare space \"{}\": that name is reserved for a built-in arithmetic space.",
                    decl.name
                ),
            ));
        }
        if self.spaces.contains_key(&decl.name) {
            return Err(LangError::at(
                decl.line,
                format!("Space \"{}\" is already declared.", decl.name),
            ));
        }
        let (mut space, arith_mode) = match &decl.extends {
            Some(parent_raw) => {
                let parent_name = resolve_builtin_space_alias(parent_raw);
                let Some(parent) = self.spaces.get(parent_name) else {
                    return Err(LangError::at(
                        decl.line,
                        format!("Cannot extend space \"{parent_raw}\" because it is not declared."),
                    ));
                };
                let mode = self.space_modes.get(parent_name).copied().flatten();
                (parent.extend(&decl.name), mode)
            }
            None => (Space::new(&decl.name), None),
        };

        let mut new_grains = BTreeSet::new();
        for item in &decl.items {
            match item {
                SpaceItem::Kinds { line, names } => {
                    for k in names {
                        validate_binding_name(*line, k, "kind name")?;
                        space
                            .add_kind(k)
                            .map_err(|e| LangError::at(*line, e.message))?;
                    }
                }
                SpaceItem::Symbols { line, names, kind } => {
                    for sym in names {
                        if !is_amount_literal_token(sym) {
                            validate_binding_name(*line, sym, "symbol name")?;
                        }
                        if arith_mode.is_some() && is_amount_literal_token(sym) {
                            if kind != "Amount" {
                                return Err(LangError::at(
                                    *line,
                                    format!(
                                        "Concrete literal \"{sym}\" in an arithmetic space must have kind \"Amount\", not \"{kind}\"."
                                    ),
                                ));
                            }
                            parse_amount_literal(
                                *line,
                                sym,
                                self.grain_table.as_ref(),
                                &self.extensions,
                                &mut new_grains,
                            )?;
                            if space.has_symbol(sym) {
                                continue;
                            }
                        }
                        space
                            .add_symbol(sym, kind)
                            .map_err(|e| LangError::at(*line, e.message))?;
                    }
                }
                SpaceItem::Op {
                    line,
                    notation,
                    name,
                    inputs,
                    output,
                } => {
                    match notation {
                        Notation::Call => {
                            validate_binding_name(*line, name, "call operation name")?;
                        }
                        Notation::Prefix => {
                            if name != "-"
                                && !name.chars().all(|c| !c.is_ascii_alphanumeric() && c != '_')
                            {
                                validate_binding_name(*line, name, "prefix operation name")?;
                            }
                        }
                        Notation::Infix => {
                            if name
                                .chars()
                                .next()
                                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                            {
                                validate_infix_word_name(*line, name)?;
                            }
                        }
                    }
                    space
                        .add_op(name, inputs.clone(), output, *notation)
                        .map_err(|e| LangError::at(*line, e.message))?;
                }
                SpaceItem::Rule {
                    line,
                    name,
                    vars,
                    conditions,
                    conclusion,
                } => {
                    validate_binding_name(*line, name, "rule name")?;
                    if is_reserved_proof_reason_name(name) {
                        return Err(LangError::at(
                            *line,
                            format!(
                                "Cannot name a rule \"{name}\" because \"{name}\" is a built-in proof step."
                            ),
                        ));
                    }
                    for vname in vars.keys() {
                        validate_binding_name(*line, vname, "variable name")?;
                    }
                    if arith_mode.is_some() {
                        for cond in conditions {
                            register_space_claim_literals(
                                *line,
                                cond,
                                vars,
                                &mut space,
                                self.grain_table.as_ref(),
                                &self.extensions,
                                &mut new_grains,
                            )?;
                        }
                        register_space_claim_literals(
                            *line,
                            conclusion,
                            vars,
                            &mut space,
                            self.grain_table.as_ref(),
                            &self.extensions,
                            &mut new_grains,
                        )?;
                    }
                    for cond in conditions {
                        validate_space_claim_notation(*line, &space, cond)?;
                    }
                    validate_space_claim_notation(*line, &space, conclusion)?;
                    let core_conds: Vec<Claim> =
                        conditions.iter().map(|c| lower_claim(c, vars)).collect();
                    let core_concl = lower_claim(conclusion, vars);
                    if core_conds.is_empty() {
                        match core_concl {
                            Claim::Equal { left, right } => space
                                .add_rule(name, vars.clone(), left, right)
                                .map_err(|e| LangError::at(*line, e.message))?,
                            Claim::Distinct { left, right } => space
                                .add_distinct(name, vars.clone(), left, right)
                                .map_err(|e| LangError::at(*line, e.message))?,
                        }
                    } else {
                        space
                            .add_if_then(name, vars.clone(), core_conds, core_concl)
                            .map_err(|e| LangError::at(*line, e.message))?;
                    }
                }
            }
        }

        if arith_mode.is_some() {
            self.has_run_arith = true;
            self.used_grains.extend(new_grains);
        }
        self.space_modes.insert(decl.name.clone(), arith_mode);
        self.spaces.insert(decl.name.clone(), space);
        Ok(())
    }

    pub(crate) fn exec_proof(&mut self, decl: &ProofDecl) -> LangResult<()> {
        if decl.goals.is_empty() {
            return Err(LangError::at(
                decl.line,
                "A proof must state at least one goal after `prove`.",
            ));
        }
        if decl.conclusions.is_empty() {
            return Err(LangError::at(
                decl.line,
                "A proof must end with a `Conclusion:` clause citing which line proved each goal.",
            ));
        }
        validate_step_numbers(&decl.steps)?;
        let space_key = resolve_builtin_space_alias(&decl.space_name);
        let Some(base_space) = self.spaces.get(space_key) else {
            return Err(LangError::at(
                decl.line,
                format!("Proof references undeclared space \"{}\".", decl.space_name),
            ));
        };
        let arith_mode = self.space_modes.get(space_key).copied().flatten();
        let mut working_space = base_space.clone();
        let mut new_grains = BTreeSet::new();

        if arith_mode.is_some() {
            for goal in &decl.goals {
                register_proof_claim_literals(
                    decl.line,
                    goal,
                    &decl.vars,
                    &mut working_space,
                    self.grain_table.as_ref(),
                    &self.extensions,
                    &mut new_grains,
                )?;
            }
            register_steps_literals(
                &decl.steps,
                &decl.vars,
                &mut working_space,
                self.grain_table.as_ref(),
                &self.extensions,
                &mut new_grains,
            )?;
            for item in &decl.conclusions {
                if let Some(claim) = &item.claim {
                    register_proof_claim_literals(
                        item.line,
                        claim,
                        &decl.vars,
                        &mut working_space,
                        self.grain_table.as_ref(),
                        &self.extensions,
                        &mut new_grains,
                    )?;
                }
            }
        }

        for goal in &decl.goals {
            validate_proof_claim_notation(decl.line, &working_space, goal)?;
        }
        validate_steps_notation(&decl.steps, &working_space)?;
        for item in &decl.conclusions {
            if let Some(claim) = &item.claim {
                validate_proof_claim_notation(item.line, &working_space, claim)?;
            }
        }

        let title = decl
            .goals
            .iter()
            .map(|g| format!("({})", format_proof_claim(g, &working_space, &decl.vars)))
            .collect::<Vec<_>>()
            .join(" and ");
        let mut script = ProofScript::new(title);
        for (vname, vkind) in &decl.vars {
            validate_binding_name(decl.line, vname, "variable name")?;
            script
                .add_var(vname, vkind)
                .map_err(|e| LangError::at(decl.line, e.message))?;
        }

        let mut witness_ctx = ProofWitnessCtx {
            arith_mode,
            grain_table: self.grain_table.as_ref(),
            extensions: &self.extensions,
            eval_steps: &mut self.eval_steps,
            next_id: 1,
            witnesses: Vec::new(),
        };
        for numbered in &decl.steps {
            script.push(lower_step(numbered, &decl.vars, false, &mut witness_ctx)?);
        }
        let verify_res = if witness_ctx.witnesses.is_empty() {
            verify_proof(&working_space, &script)
        } else {
            verify_proof_with_external(&working_space, &script)
        };
        let verified = verify_res.map_err(|e| {
            let line = if !e.step_path.is_empty() {
                resolve_step_path_line(&decl.steps, &e.step_path).unwrap_or(decl.line)
            } else {
                e.step
                    .and_then(|s| decl.steps.get(s.saturating_sub(1)))
                    .map_or(decl.line, |ns| ns.line)
            };
            LangError::at(line, e.to_string())
        })?;
        verify_written_claims(&working_space, &decl.vars, &decl.steps, verified.steps())?;
        let mut cited_facts: Vec<&Fact> = Vec::with_capacity(decl.conclusions.len());
        for item in &decl.conclusions {
            let Some(step) = verified.step(item.from_step) else {
                return Err(LangError::at(
                    item.line,
                    format!(
                        "`Conclusion:` cites line {}, but this proof only has {} line(s).",
                        item.from_step,
                        verified.steps().len(),
                    ),
                ));
            };
            if let Some(claim) = &item.claim {
                if !claim_matches_fact(claim, step.fact(), &decl.vars) {
                    return Err(LangError::at(
                        item.line,
                        format!(
                            "`Conclusion:` claims ({}) from line {}, but line {} proved ({}).",
                            format_proof_claim(claim, &working_space, &decl.vars),
                            item.from_step,
                            item.from_step,
                            step.fact().format_in(&working_space),
                        ),
                    ));
                }
            }
            cited_facts.push(step.fact());
        }
        for goal in &decl.goals {
            let satisfied = cited_facts
                .iter()
                .any(|fact| claim_matches_fact(goal, fact, &decl.vars));
            if !satisfied {
                return Err(LangError::at(
                    decl.line,
                    format!(
                        "Proof did not establish and cite its stated goal ({}) in `Conclusion:`.",
                        format_proof_claim(goal, &working_space, &decl.vars),
                    ),
                ));
            }
        }
        let proof_grain_table = if arith_mode.is_some() {
            self.has_run_arith = true;
            self.used_grains.extend(new_grains);
            self.grain_table.clone()
        } else {
            None
        };
        let cited_steps: Vec<usize> = decl.conclusions.iter().map(|c| c.from_step).collect();
        self.proofs.push(CheckedProof {
            proof: verified,
            cited_steps,
            arithmetic_witnesses: witness_ctx.witnesses,
            arith_mode,
            grain_table: proof_grain_table,
        });
        Ok(())
    }
}

fn resolve_step_path_line(steps: &[NumberedStep], path: &[usize]) -> Option<usize> {
    let (&first, rest) = path.split_first()?;
    let step = steps.get(first.checked_sub(1)?)?;
    if rest.is_empty() {
        return Some(step.line);
    }
    if let ProofReason::Contradiction { steps: sub, .. } = &step.reason {
        if let Some(inner_line) = resolve_step_path_line(sub, rest) {
            return Some(inner_line);
        }
    }
    Some(step.line)
}

fn validate_space_expr_notation(line: usize, space: &Space, expr: &SpaceExpr) -> LangResult<()> {
    match expr {
        SpaceExpr::Atom(_) => Ok(()),
        SpaceExpr::Prefix { op, arg } => {
            if let Some(decl) = space.op(op) {
                if decl.notation != Notation::Prefix {
                    let style = match decl.notation {
                        Notation::Call => format!("`op call` — write `{op}(...)`"),
                        Notation::Infix => format!("`op infix` — write `... {op} ...`"),
                        Notation::Prefix => String::new(),
                    };
                    return Err(LangError::at(
                        line,
                        format!(
                            "Operation \"{op}\" in space \"{}\" was declared as {style}, not prefix `{op} ...`.",
                            space.name()
                        ),
                    ));
                }
            }
            validate_space_expr_notation(line, space, arg)
        }
        SpaceExpr::Infix { op, left, right } => {
            if let Some(decl) = space.op(op) {
                if decl.notation != Notation::Infix {
                    let style = match decl.notation {
                        Notation::Call => format!("`op call` — write `{op}(...)`"),
                        Notation::Prefix => {
                            format!("`op prefix` — write `{op}(...)` or `{op} ...`")
                        }
                        Notation::Infix => String::new(),
                    };
                    return Err(LangError::at(
                        line,
                        format!(
                            "Operation \"{op}\" in space \"{}\" was declared as {style}, not infix `... {op} ...`.",
                            space.name()
                        ),
                    ));
                }
            }
            validate_space_expr_notation(line, space, left)?;
            validate_space_expr_notation(line, space, right)
        }
        SpaceExpr::Call { op, args } => {
            if let Some(decl) = space.op(op) {
                let word_prefix_ok = decl.notation == Notation::Prefix
                    && op
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
                if decl.notation != Notation::Call && !word_prefix_ok {
                    let style = match decl.notation {
                        Notation::Infix => format!("`op infix` — write `... {op} ...`"),
                        Notation::Prefix => format!("`op prefix` — write `{op} ...`"),
                        Notation::Call => String::new(),
                    };
                    return Err(LangError::at(
                        line,
                        format!(
                            "Operation \"{op}\" in space \"{}\" was declared as {style}, not call `{op}(...)`.",
                            space.name()
                        ),
                    ));
                }
            }
            for arg in args {
                validate_space_expr_notation(line, space, arg)?;
            }
            Ok(())
        }
    }
}

fn validate_space_claim_notation(line: usize, space: &Space, claim: &SpaceClaim) -> LangResult<()> {
    match claim {
        SpaceClaim::Equal(l, r) | SpaceClaim::Distinct(l, r) => {
            validate_space_expr_notation(line, space, l)?;
            validate_space_expr_notation(line, space, r)
        }
    }
}

fn validate_proof_claim_notation(line: usize, space: &Space, claim: &ProofClaim) -> LangResult<()> {
    match claim {
        ProofClaim::Equal(l, r)
        | ProofClaim::Distinct(l, r)
        | ProofClaim::SameStructure(l, r)
        | ProofClaim::DifferentStructure(l, r) => {
            validate_space_expr_notation(line, space, l)?;
            validate_space_expr_notation(line, space, r)
        }
        ProofClaim::Contradiction => Ok(()),
    }
}

fn validate_steps_notation(steps: &[NumberedStep], space: &Space) -> LangResult<()> {
    for step in steps {
        if let Some(claim) = &step.claim {
            validate_proof_claim_notation(step.line, space, claim)?;
        }
        match &step.reason {
            ProofReason::Same(Some(e)) => validate_space_expr_notation(step.line, space, e)?,
            ProofReason::ByRule { bindings, .. } => {
                for e in bindings.values() {
                    validate_space_expr_notation(step.line, space, e)?;
                }
            }
            ProofReason::Contradiction {
                assumption_left,
                assumption_right,
                steps: sub,
            } => {
                validate_space_expr_notation(step.line, space, assumption_left)?;
                validate_space_expr_notation(step.line, space, assumption_right)?;
                validate_steps_notation(sub, space)?;
            }
            _ => {}
        }
    }
    Ok(())
}

fn validate_step_numbers(steps: &[NumberedStep]) -> LangResult<()> {
    for (idx, step) in steps.iter().enumerate() {
        let expected = idx.saturating_add(1);
        if step.number != expected {
            return Err(LangError::at(
                step.line,
                format!("Expected step {expected}., but found step {}.", step.number),
            ));
        }
        if let ProofReason::Contradiction { steps: sub, .. } = &step.reason {
            validate_step_numbers(sub)?;
        }
    }
    Ok(())
}

fn lower_expr(expr: &SpaceExpr, vars: &BTreeMap<String, String>) -> Expression {
    match expr {
        SpaceExpr::Atom(name) => {
            if vars.contains_key(name) {
                Expression::var(name)
            } else {
                Expression::symbol(name)
            }
        }
        SpaceExpr::Prefix { op, arg } => Expression::unary(op, lower_expr(arg, vars)),
        SpaceExpr::Infix { op, left, right } => {
            Expression::binary(op, lower_expr(left, vars), lower_expr(right, vars))
        }
        SpaceExpr::Call { op, args } => {
            Expression::combine(op, args.iter().map(|a| lower_expr(a, vars)).collect())
        }
    }
}

fn lower_claim(claim: &SpaceClaim, vars: &BTreeMap<String, String>) -> Claim {
    match claim {
        SpaceClaim::Equal(l, r) => Claim::equal(lower_expr(l, vars), lower_expr(r, vars)),
        SpaceClaim::Distinct(l, r) => Claim::distinct(lower_expr(l, vars), lower_expr(r, vars)),
    }
}

fn resolve_step_ref(
    step_ref: StepRef,
    in_contradiction: bool,
    line: usize,
    step_num: usize,
) -> LangResult<usize> {
    match step_ref {
        StepRef::Assumption => {
            if in_contradiction {
                Ok(0)
            } else {
                Err(LangError::at(
                    line,
                    format!(
                        "Step {step_num}: `assumption` can only be used inside a `by contradiction assuming ...` block."
                    ),
                ))
            }
        }
        StepRef::Number(k) => {
            if k == 0 {
                return Err(LangError::at(
                    line,
                    format!("Step {step_num}: step numbers start at 1, not 0."),
                ));
            }
            Ok(k)
        }
    }
}

struct ProofWitnessCtx<'a> {
    arith_mode: Option<ArithMode>,
    grain_table: Option<&'a GrainTable>,
    extensions: &'a BTreeMap<String, String>,
    eval_steps: &'a mut usize,
    next_id: usize,
    witnesses: Vec<ArithmeticWitness>,
}

fn is_reserved_proof_reason_name(name: &str) -> bool {
    matches!(
        name,
        "same"
            | "flip"
            | "chain"
            | "replace"
            | "tree"
            | "arithmetic"
            | "conflict"
            | "contradiction"
    )
}

fn is_amount_literal_token(name: &str) -> bool {
    name.chars().next().is_some_and(|c| c.is_ascii_digit())
}

fn parse_amount_literal(
    line: usize,
    raw: &str,
    grain_table: Option<&GrainTable>,
    extensions: &BTreeMap<String, String>,
    used_grains: &mut BTreeSet<String>,
) -> LangResult<Amount> {
    let tokens = lex(raw).map_err(|e| LangError::at(line, e.message))?;
    match tokens.as_slice() {
        [tok, eof] if matches!(eof.kind, TokenKind::Eof) => match &tok.kind {
            TokenKind::Int(digits) if digits == raw => {
                let count = Count::parse(digits).map_err(|e| LangError::at(line, e.message))?;
                Ok(Amount::bare(count))
            }
            TokenKind::Grained {
                digits,
                factors,
                raw: spelling,
            } if spelling == raw => {
                for (name, _) in factors {
                    if let Some(law) = extensions.get(name) {
                        return Err(LangError::at(
                            line,
                            format!(
                                "\"{name}\" is an algebraic extension ({name}^2 = {law}), not a physical grain."
                            ),
                        ));
                    }
                }
                let count = Count::parse(digits).map_err(|e| LangError::at(line, e.message))?;
                let mut unit = Unit::bare();
                for (name, exp) in factors {
                    let single = Unit::of(name)
                        .and_then(|u| u.pow(*exp))
                        .map_err(|e| LangError::at(line, e.message))?;
                    unit = unit
                        .pair(&single)
                        .map_err(|e| LangError::at(line, e.message))?;
                    used_grains.insert(name.clone());
                }
                if let Some(table) = grain_table {
                    let (base_unit, scale) = table
                        .resolve_unit(&unit)
                        .map_err(|e| LangError::at(line, e.message))?;
                    Ok(Amount::of(count.mul(&scale), base_unit))
                } else {
                    Ok(Amount::of(count, unit))
                }
            }
            _ => Err(LangError::at(
                line,
                format!("\"{raw}\" is not a valid concrete Amount literal."),
            )),
        },
        _ => Err(LangError::at(
            line,
            format!("\"{raw}\" is not a valid concrete Amount literal."),
        )),
    }
}

fn register_space_expr_literals(
    line: usize,
    expr: &SpaceExpr,
    vars: &BTreeMap<String, String>,
    space: &mut Space,
    grain_table: Option<&GrainTable>,
    extensions: &BTreeMap<String, String>,
    used_grains: &mut BTreeSet<String>,
) -> LangResult<()> {
    match expr {
        SpaceExpr::Atom(name) => {
            if !vars.contains_key(name) && is_amount_literal_token(name) {
                parse_amount_literal(line, name, grain_table, extensions, used_grains)?;
                if let Some(kind) = space.symbol_kind(name) {
                    if kind != "Amount" {
                        return Err(LangError::at(
                            line,
                            format!(
                                "Concrete literal \"{name}\" in an arithmetic space must have kind \"Amount\", not \"{kind}\"."
                            ),
                        ));
                    }
                } else {
                    space
                        .add_symbol(name, "Amount")
                        .map_err(|e| LangError::at(line, e.message))?;
                }
            }
            Ok(())
        }
        SpaceExpr::Prefix { arg, .. } => register_space_expr_literals(
            line,
            arg,
            vars,
            space,
            grain_table,
            extensions,
            used_grains,
        ),
        SpaceExpr::Infix { left, right, .. } => {
            register_space_expr_literals(
                line,
                left,
                vars,
                space,
                grain_table,
                extensions,
                used_grains,
            )?;
            register_space_expr_literals(
                line,
                right,
                vars,
                space,
                grain_table,
                extensions,
                used_grains,
            )
        }
        SpaceExpr::Call { args, .. } => {
            for arg in args {
                register_space_expr_literals(
                    line,
                    arg,
                    vars,
                    space,
                    grain_table,
                    extensions,
                    used_grains,
                )?;
            }
            Ok(())
        }
    }
}

fn register_space_claim_literals(
    line: usize,
    claim: &SpaceClaim,
    vars: &BTreeMap<String, String>,
    space: &mut Space,
    grain_table: Option<&GrainTable>,
    extensions: &BTreeMap<String, String>,
    used_grains: &mut BTreeSet<String>,
) -> LangResult<()> {
    match claim {
        SpaceClaim::Equal(l, r) | SpaceClaim::Distinct(l, r) => {
            register_space_expr_literals(
                line,
                l,
                vars,
                space,
                grain_table,
                extensions,
                used_grains,
            )?;
            register_space_expr_literals(line, r, vars, space, grain_table, extensions, used_grains)
        }
    }
}

fn register_proof_claim_literals(
    line: usize,
    claim: &ProofClaim,
    vars: &BTreeMap<String, String>,
    space: &mut Space,
    grain_table: Option<&GrainTable>,
    extensions: &BTreeMap<String, String>,
    used_grains: &mut BTreeSet<String>,
) -> LangResult<()> {
    match claim {
        ProofClaim::Equal(l, r)
        | ProofClaim::Distinct(l, r)
        | ProofClaim::SameStructure(l, r)
        | ProofClaim::DifferentStructure(l, r) => {
            register_space_expr_literals(
                line,
                l,
                vars,
                space,
                grain_table,
                extensions,
                used_grains,
            )?;
            register_space_expr_literals(line, r, vars, space, grain_table, extensions, used_grains)
        }
        ProofClaim::Contradiction => Ok(()),
    }
}

fn register_steps_literals(
    steps: &[NumberedStep],
    vars: &BTreeMap<String, String>,
    space: &mut Space,
    grain_table: Option<&GrainTable>,
    extensions: &BTreeMap<String, String>,
    used_grains: &mut BTreeSet<String>,
) -> LangResult<()> {
    for step in steps {
        if let Some(claim) = &step.claim {
            register_proof_claim_literals(
                step.line,
                claim,
                vars,
                space,
                grain_table,
                extensions,
                used_grains,
            )?;
        }
        match &step.reason {
            ProofReason::Same(Some(expr)) => register_space_expr_literals(
                step.line,
                expr,
                vars,
                space,
                grain_table,
                extensions,
                used_grains,
            )?,
            ProofReason::ByRule { bindings, .. } => {
                for expr in bindings.values() {
                    register_space_expr_literals(
                        step.line,
                        expr,
                        vars,
                        space,
                        grain_table,
                        extensions,
                        used_grains,
                    )?;
                }
            }
            ProofReason::Contradiction {
                assumption_left,
                assumption_right,
                steps: sub_steps,
            } => {
                register_space_expr_literals(
                    step.line,
                    assumption_left,
                    vars,
                    space,
                    grain_table,
                    extensions,
                    used_grains,
                )?;
                register_space_expr_literals(
                    step.line,
                    assumption_right,
                    vars,
                    space,
                    grain_table,
                    extensions,
                    used_grains,
                )?;
                register_steps_literals(
                    sub_steps,
                    vars,
                    space,
                    grain_table,
                    extensions,
                    used_grains,
                )?;
            }
            _ => {}
        }
    }
    Ok(())
}

fn eval_space_amount(
    line: usize,
    expr: &SpaceExpr,
    vars: &BTreeMap<String, String>,
    grain_table: Option<&GrainTable>,
    extensions: &BTreeMap<String, String>,
    eval_steps: &mut usize,
) -> LangResult<Amount> {
    tick_eval_step(line, eval_steps)?;
    match expr {
        SpaceExpr::Atom(name) => {
            if vars.contains_key(name) {
                return Err(LangError::at(
                    line,
                    format!(
                        "`by arithmetic` only verifies concrete calculations, not proof variable \"{name}\"."
                    ),
                ));
            }
            if !is_amount_literal_token(name) {
                return Err(LangError::at(
                    line,
                    format!(
                        "`by arithmetic` cannot evaluate symbolic constant \"{name}\" because it has no fixed numeric value."
                    ),
                ));
            }
            let mut ignored = BTreeSet::new();
            parse_amount_literal(line, name, grain_table, extensions, &mut ignored)
        }
        SpaceExpr::Infix { op, left, right } => {
            let l = eval_space_amount(line, left, vars, grain_table, extensions, eval_steps)?;
            let r = eval_space_amount(line, right, vars, grain_table, extensions, eval_steps)?;
            match op.as_str() {
                "+" => Ok(l.add(&r)),
                "*" => l.pair(&r).map_err(|e| LangError::at(line, e.message)),
                other => Err(LangError::at(
                    line,
                    format!(
                        "`by arithmetic` currently supports concrete `Amount` literals, `+`, and `*`, not operation \"{other}\"."
                    ),
                )),
            }
        }
        SpaceExpr::Prefix { op, .. } | SpaceExpr::Call { op, .. } => Err(LangError::at(
            line,
            format!(
                "`by arithmetic` cannot evaluate operation \"{op}\"; only concrete `Amount` literals, `+`, and `*` are evaluated."
            ),
        )),
    }
}

fn lower_step(
    numbered: &NumberedStep,
    vars: &BTreeMap<String, String>,
    in_contradiction: bool,
    witness_ctx: &mut ProofWitnessCtx<'_>,
) -> LangResult<Step> {
    let line = numbered.line;
    let n = numbered.number;
    match &numbered.reason {
        ProofReason::Same(compact_expr) => match (&numbered.claim, compact_expr) {
            (Some(ProofClaim::Equal(l, r)), None) if l == r => Ok(Step::Same(lower_expr(l, vars))),
            (None, Some(expr)) => Ok(Step::Same(lower_expr(expr, vars))),
            _ => Err(LangError::at(
                line,
                format!(
                    "Step {n}: `by same` requires an identical claim (`X = X  by same`) or compact form (`by same X`)."
                ),
            )),
        },
        ProofReason::Flip(s) => Ok(Step::Flip(resolve_step_ref(*s, in_contradiction, line, n)?)),
        ProofReason::Chain(a, b) => Ok(Step::Chain(
            resolve_step_ref(*a, in_contradiction, line, n)?,
            resolve_step_ref(*b, in_contradiction, line, n)?,
        )),
        ProofReason::Replace { op, steps } => {
            let mut resolved = Vec::with_capacity(steps.len());
            for s in steps {
                resolved.push(resolve_step_ref(*s, in_contradiction, line, n)?);
            }
            Ok(Step::Replace {
                op: op.clone(),
                steps: resolved,
            })
        }
        ProofReason::ByRule {
            rule,
            bindings,
            because_of,
        } => {
            let mut resolved = Vec::with_capacity(because_of.len());
            for s in because_of {
                resolved.push(resolve_step_ref(*s, in_contradiction, line, n)?);
            }
            Ok(Step::ByRule {
                rule: rule.clone(),
                bindings: bindings
                    .iter()
                    .map(|(k, v)| (k.clone(), lower_expr(v, vars)))
                    .collect(),
                because_of: resolved,
            })
        }
        ProofReason::Tree => match &numbered.claim {
            Some(ProofClaim::SameStructure(l, r)) => Ok(Step::SameStructure {
                left: lower_expr(l, vars),
                right: lower_expr(r, vars),
            }),
            Some(ProofClaim::DifferentStructure(l, r)) => Ok(Step::DifferentStructure {
                left: lower_expr(l, vars),
                right: lower_expr(r, vars),
            }),
            _ => Err(LangError::at(
                line,
                format!(
                    "Step {n}: `by tree` requires a `has same structure as` or `has different structure from` claim."
                ),
            )),
        },
        ProofReason::Arithmetic => {
            let Some(mode) = witness_ctx.arith_mode else {
                return Err(LangError::at(
                    line,
                    format!(
                        "Step {n}: `by arithmetic` can only be used in \"Grained Arithmetic\" (\"GRA\"), \"Recorded Zero Arithmetic\" (\"RZA\"), or a space starting with one of them."
                    ),
                ));
            };
            let (left_expr, right_expr, expect_equal) = match &numbered.claim {
                Some(ProofClaim::Equal(l, r)) => (l, r, true),
                Some(ProofClaim::Distinct(l, r)) => (l, r, false),
                _ => {
                    return Err(LangError::at(
                        line,
                        format!(
                            "Step {n}: `by arithmetic` requires an explicit `left = right` or `left != right` claim."
                        ),
                    ));
                }
            };
            let left_val = eval_space_amount(
                line,
                left_expr,
                vars,
                witness_ctx.grain_table,
                witness_ctx.extensions,
                witness_ctx.eval_steps,
            )?;
            let right_val = eval_space_amount(
                line,
                right_expr,
                vars,
                witness_ctx.grain_table,
                witness_ctx.extensions,
                witness_ctx.eval_steps,
            )?;
            let is_equal = match mode {
                ArithMode::Grained => left_val.same_value(&right_val),
                ArithMode::RecordedZero => left_val == right_val,
            };
            if expect_equal != is_equal {
                let mode_label = mode.label();
                let detail = if is_equal {
                    if left_val == right_val {
                        format!(
                            "both ({left_expr}) and ({right_expr}) evaluate to {left_val}"
                        )
                    } else {
                        format!(
                            "({left_expr}) evaluates to {left_val} and ({right_expr}) evaluates to {right_val}, which have the same value in {mode_label} (use \"RZA\" if recorded zeros must stay distinct)"
                        )
                    }
                } else if left_val.same_value(&right_val) {
                    format!(
                        "({left_expr}) evaluates to {left_val} and ({right_expr}) evaluates to {right_val} (same counts, but different recorded zero grains in {mode_label})"
                    )
                } else {
                    format!(
                        "({left_expr}) evaluates to {left_val}, which does not equal ({right_expr}) = {right_val}"
                    )
                };
                return Err(LangError::at(
                    line,
                    format!("Step {n}: arithmetic check failed in {mode_label}: {detail}."),
                ));
            }
            let id = witness_ctx.next_id;
            witness_ctx.next_id = witness_ctx.next_id.saturating_add(1);
            witness_ctx.witnesses.push(ArithmeticWitness {
                id,
                mode,
                left_value: left_val,
                right_value: right_val,
            });
            let claim = if expect_equal {
                Claim::equal(lower_expr(left_expr, vars), lower_expr(right_expr, vars))
            } else {
                Claim::distinct(lower_expr(left_expr, vars), lower_expr(right_expr, vars))
            };
            Ok(Step::External { id, claim })
        }
        ProofReason::Conflict(eq, neq) => {
            if let Some(claim) = &numbered.claim {
                if !matches!(claim, ProofClaim::Contradiction) {
                    return Err(LangError::at(
                        line,
                        format!("Step {n}: `by conflict` must pair with the claim `contradiction`."),
                    ));
                }
            }
            Ok(Step::Contradiction {
                equal_step: resolve_step_ref(*eq, in_contradiction, line, n)?,
                distinct_step: resolve_step_ref(*neq, in_contradiction, line, n)?,
            })
        }
        ProofReason::Contradiction {
            assumption_left,
            assumption_right,
            steps,
        } => {
            if let Some(claim) = &numbered.claim {
                match claim {
                    ProofClaim::Distinct(cl, cr)
                        if cl == assumption_left && cr == assumption_right => {}
                    _ => {
                        return Err(LangError::at(
                            line,
                            format!(
                                "Step {n}: `by contradiction assuming ({assumption_left} = {assumption_right})` proves `{assumption_left} != {assumption_right}`."
                            ),
                        ));
                    }
                }
            }
            let mut lowered_steps = Vec::with_capacity(steps.len());
            for sub in steps {
                lowered_steps.push(lower_step(sub, vars, true, witness_ctx)?);
            }
            Ok(Step::ProveDistinct {
                left: lower_expr(assumption_left, vars),
                right: lower_expr(assumption_right, vars),
                steps: lowered_steps,
            })
        }
    }
}

fn claim_matches_fact(claim: &ProofClaim, actual: &Fact, vars: &BTreeMap<String, String>) -> bool {
    match (claim, actual) {
        (ProofClaim::Equal(l, r), Fact::Equal { left, right, .. })
        | (ProofClaim::Distinct(l, r), Fact::Distinct { left, right, .. })
        | (ProofClaim::SameStructure(l, r), Fact::SameStructure { left, right, .. })
        | (ProofClaim::DifferentStructure(l, r), Fact::DifferentStructure { left, right, .. }) => {
            &lower_expr(l, vars) == left && &lower_expr(r, vars) == right
        }
        (ProofClaim::Contradiction, Fact::Contradiction { .. }) => true,
        _ => false,
    }
}

fn verify_written_claims(
    space: &Space,
    vars: &BTreeMap<String, String>,
    written: &[NumberedStep],
    verified: &[VerifiedStep],
) -> LangResult<()> {
    for (step_ast, verified_step) in written.iter().zip(verified.iter()) {
        let actual = verified_step.fact();
        if let Some(claim) = &step_ast.claim {
            if !claim_matches_fact(claim, actual, vars) {
                return Err(LangError::at(
                    step_ast.line,
                    format!(
                        "Step {} claims ({}), but this step actually proved ({}).",
                        step_ast.number,
                        format_proof_claim(claim, space, vars),
                        actual.format_in(space),
                    ),
                ));
            }
        }
        if let ProofReason::Contradiction { steps, .. } = &step_ast.reason {
            // sub_steps[0] is the temporary assumption; sub_steps[1..] are the derived steps 1..N.
            if let Some((_, derived_verified)) = verified_step.sub_steps().split_first() {
                verify_written_claims(space, vars, steps, derived_verified)?;
            }
        }
    }
    Ok(())
}

fn format_proof_claim(
    claim: &ProofClaim,
    space: &Space,
    vars: &BTreeMap<String, String>,
) -> String {
    match claim {
        ProofClaim::Equal(l, r) => format!(
            "{} = {}",
            space.format_expr(&lower_expr(l, vars)),
            space.format_expr(&lower_expr(r, vars)),
        ),
        ProofClaim::Distinct(l, r) => format!(
            "{} != {}",
            space.format_expr(&lower_expr(l, vars)),
            space.format_expr(&lower_expr(r, vars)),
        ),
        ProofClaim::SameStructure(l, r) => format!(
            "{} has the same tree structure as {}",
            space.format_grouped(&lower_expr(l, vars)),
            space.format_grouped(&lower_expr(r, vars)),
        ),
        ProofClaim::DifferentStructure(l, r) => format!(
            "{} has a different tree structure from {}",
            space.format_grouped(&lower_expr(l, vars)),
            space.format_grouped(&lower_expr(r, vars)),
        ),
        ProofClaim::Contradiction => "contradiction".to_string(),
    }
}
