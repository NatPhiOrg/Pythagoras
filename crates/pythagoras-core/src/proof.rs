//! Equational & non-contradiction proof checker (Layer 0 logical floor).
//!
//! Every proof step uses one of the minimal, plain-English logical rules:
//! - [`Step::Same`] — Reflexivity (`X = X`)
//! - [`Step::Flip`] — Symmetry (`X = Y` gives `Y = X`; `X != Y` gives `Y != X`)
//! - [`Step::Chain`] — Transitivity (`X = Y` and `Y = Z` give `X = Z`)
//! - [`Step::Replace`] — Congruence (replace equal inputs inside any operation)
//! - [`Step::ByRule`] — Instantiation of a rule declared in the active [`Space`]
//! - [`Step::ByDistinct`] — Instantiation of a distinctness rule declared in the active [`Space`]
//! - [`Step::Contradiction`] — Non-Contradiction (`X = Y` and `X != Y` cannot both hold)

use std::collections::BTreeMap;

use crate::error::{CoreError, CoreResult, ErrorCategory};
use crate::expr::Expression;
use crate::space::Space;

/// A verified logical fact established by a proof step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fact {
    /// Two expressions are proved equal (`left = right`).
    Equal {
        /// Left-hand expression.
        left: Expression,
        /// Right-hand expression.
        right: Expression,
        /// Common kind in the active space.
        kind: String,
    },
    /// Two expressions are proved distinct (`left != right`).
    Distinct {
        /// First expression.
        left: Expression,
        /// Second expression.
        right: Expression,
        /// Common kind in the active space.
        kind: String,
    },
    /// A contradiction was derived from proving both `left = right` and `left != right`.
    Contradiction {
        /// First expression.
        left: Expression,
        /// Second expression.
        right: Expression,
    },
}

impl Fact {
    /// Format this fact in plain, parenthesized notation for humans.
    pub fn format_in(&self, space: &Space) -> String {
        match self {
            Self::Equal { left, right, .. } => {
                format!("{} = {}", space.format_expr(left), space.format_expr(right))
            }
            Self::Distinct { left, right, .. } => {
                format!("{} != {}", space.format_expr(left), space.format_expr(right))
            }
            Self::Contradiction { left, right } => format!(
                "contradiction: {} cannot be both equal to and distinct from {}",
                space.format_expr(left),
                space.format_expr(right),
            ),
        }
    }
}

/// One step in a finite, human-readable proof.
///
/// Prior steps are referenced by **1-based step numbers** (matching how humans
/// number steps: `step 1`, `step 2`, ...).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Reflexivity: prove `expr = expr`.
    Same(Expression),
    /// Symmetry: flip a previous `Equal` or `Distinct` step (`step_num` is 1-based).
    Flip(usize),
    /// Transitivity: chain two previous `Equal` steps `A = B` and `B = C` into `A = C`.
    Chain(usize, usize),
    /// Congruence: combine previous `Equal` steps `A_i = B_i` into `op(A_1..) = op(B_1..)`.
    Replace {
        /// The operation receiving the equal inputs.
        op: String,
        /// 1-based step numbers, one per input of `op`.
        steps: Vec<usize>,
    },
    /// Instantiate a named equality rule declared in the space.
    ByRule {
        /// Name of the declared rule.
        rule: String,
        /// Expressions plugged in for each variable of the rule.
        bindings: BTreeMap<String, Expression>,
    },
    /// Instantiate a named distinctness rule declared in the space.
    ByDistinct {
        /// Name of the declared distinctness rule.
        rule: String,
        /// Expressions plugged in for each variable of the rule.
        bindings: BTreeMap<String, Expression>,
    },
    /// Non-Contradiction: combine an equality step `A = B` and a distinctness step `A != B`
    /// (or `B != A`) to establish a contradiction.
    Contradiction {
        /// 1-based step number of the `Equal` fact.
        equal_step: usize,
        /// 1-based step number of the `Distinct` fact.
        distinct_step: usize,
    },
}

/// A finite list of proof steps together with any free context variables (for general proofs).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProofScript {
    /// Optional human-readable label for the proof.
    pub title: String,
    /// Free variables in scope across this proof and their declared kinds.
    pub vars: BTreeMap<String, String>,
    /// Ordered finite sequence of proof steps.
    pub steps: Vec<Step>,
}

impl ProofScript {
    /// Start a new proof script with a human-readable title.
    pub fn new(title: impl Into<String>) -> Self {
        Self { title: title.into(), vars: BTreeMap::new(), steps: Vec::new() }
    }

    /// Declare a schematic variable available across all steps of this proof.
    pub fn with_var(mut self, name: impl Into<String>, kind: impl Into<String>) -> Self {
        self.vars.insert(name.into(), kind.into());
        self
    }

    /// Append a step and return its 1-based step number.
    pub fn push(&mut self, step: Step) -> usize {
        self.steps.push(step);
        self.steps.len()
    }
}

/// The checked record of a valid proof, storing the exact [`Fact`] proved at every step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedProof {
    /// Human-readable title of the proof.
    pub title: String,
    /// Verified fact for each step (`facts[0]` is step 1).
    pub facts: Vec<Fact>,
}

impl VerifiedProof {
    /// The final conclusion proved by the last step, if the proof has at least one step.
    pub fn conclusion(&self) -> Option<&Fact> {
        self.facts.last()
    }

    /// Render the verified proof step-by-step in plain English.
    pub fn render(&self, space: &Space) -> String {
        let mut lines = Vec::with_capacity(self.facts.len().saturating_add(1));
        lines.push(format!("proof \"{}\" in space \"{}\":", self.title, space.name()));
        for (idx, fact) in self.facts.iter().enumerate() {
            let num = idx.saturating_add(1);
            lines.push(format!("  step {num}: {}", fact.format_in(space)));
        }
        lines.join("\n")
    }
}

fn fetch_step(facts: &[Fact], target: usize, current: usize) -> CoreResult<&Fact> {
    if target == 0 || target > facts.len() {
        return Err(CoreError::new(
            ErrorCategory::InvalidProofStep,
            format!(
                "Referenced step {target}, but only steps 1..={} exist before step {current}.",
                facts.len()
            ),
        )
        .at_step(current));
    }
    let idx = target.saturating_sub(1);
    facts.get(idx).ok_or_else(|| {
        CoreError::new(
            ErrorCategory::InvalidProofStep,
            format!("Referenced step {target} could not be retrieved."),
        )
        .at_step(current)
    })
}

fn check_bindings(
    space: &Space,
    rule_name: &str,
    rule_vars: &BTreeMap<String, String>,
    bindings: &BTreeMap<String, Expression>,
    proof_vars: &BTreeMap<String, String>,
    step_num: usize,
) -> CoreResult<()> {
    for (vname, expected_kind) in rule_vars {
        let Some(bound_expr) = bindings.get(vname) else {
            return Err(CoreError::new(
                ErrorCategory::BindingError,
                format!("Rule \"{rule_name}\" requires a value for variable \"{vname}\"."),
            )
            .at_step(step_num));
        };
        let actual_kind =
            space.check_expr(bound_expr, proof_vars).map_err(|e| e.at_step(step_num))?;
        if &actual_kind != expected_kind {
            return Err(CoreError::new(
                ErrorCategory::KindMismatch,
                format!(
                    "Rule \"{rule_name}\" expects variable \"{vname}\" to have kind \"{expected_kind}\", but ({}) has kind \"{actual_kind}\".",
                    space.format_expr(bound_expr),
                ),
            )
            .at_step(step_num));
        }
    }
    for provided in bindings.keys() {
        if !rule_vars.contains_key(provided) {
            return Err(CoreError::new(
                ErrorCategory::BindingError,
                format!(
                    "Rule \"{rule_name}\" has no variable named \"{provided}\"."
                ),
            )
            .at_step(step_num));
        }
    }
    Ok(())
}

/// Mechanically verify a finite [`ProofScript`] inside `space`.
///
/// Only rules explicitly declared in `space` and the minimal logical floor
/// (`Same`, `Flip`, `Chain`, `Replace`, `ByRule`, `ByDistinct`, `Contradiction`)
/// are accepted.
pub fn verify_proof(space: &Space, script: &ProofScript) -> CoreResult<VerifiedProof> {
    for (vname, vkind) in &script.vars {
        if !space.has_kind(vkind) {
            return Err(CoreError::new(
                ErrorCategory::NotDeclared,
                format!(
                    "Proof variable \"{vname}\" has undeclared kind \"{vkind}\" in space \"{}\".",
                    space.name()
                ),
            ));
        }
    }
    if script.steps.is_empty() {
        return Err(CoreError::new(
            ErrorCategory::InvalidProofStep,
            format!("Proof \"{}\" has no steps.", script.title),
        ));
    }

    let mut facts: Vec<Fact> = Vec::with_capacity(script.steps.len());

    for (idx, step) in script.steps.iter().enumerate() {
        let step_num = idx.saturating_add(1);
        let fact = match step {
            Step::Same(expr) => {
                let kind = space.check_expr(expr, &script.vars).map_err(|e| e.at_step(step_num))?;
                Fact::Equal { left: expr.clone(), right: expr.clone(), kind }
            }
            Step::Flip(prev) => match fetch_step(&facts, *prev, step_num)? {
                Fact::Equal { left, right, kind } => {
                    Fact::Equal { left: right.clone(), right: left.clone(), kind: kind.clone() }
                }
                Fact::Distinct { left, right, kind } => {
                    Fact::Distinct { left: right.clone(), right: left.clone(), kind: kind.clone() }
                }
                Fact::Contradiction { .. } => {
                    return Err(CoreError::new(
                        ErrorCategory::InvalidProofStep,
                        format!("Cannot flip step {prev} because it is already a contradiction."),
                    )
                    .at_step(step_num));
                }
            },
            Step::Chain(first, second) => {
                let f1 = fetch_step(&facts, *first, step_num)?;
                let f2 = fetch_step(&facts, *second, step_num)?;
                match (f1, f2) {
                    (
                        Fact::Equal { left: a, right: b1, kind: k1 },
                        Fact::Equal { left: b2, right: c, kind: k2 },
                    ) => {
                        if k1 != k2 {
                            return Err(CoreError::new(
                                ErrorCategory::KindMismatch,
                                format!(
                                    "Cannot chain step {first} (kind \"{k1}\") with step {second} (kind \"{k2}\")."
                                ),
                            )
                            .at_step(step_num));
                        }
                        if b1 != b2 {
                            return Err(CoreError::new(
                                ErrorCategory::Mismatch,
                                format!(
                                    "Cannot chain step {first} and step {second}: right side of step {first} is ({}), but left side of step {second} is ({}).",
                                    space.format_expr(b1),
                                    space.format_expr(b2),
                                ),
                            )
                            .at_step(step_num));
                        }
                        Fact::Equal { left: a.clone(), right: c.clone(), kind: k1.clone() }
                    }
                    _ => {
                        return Err(CoreError::new(
                            ErrorCategory::InvalidProofStep,
                            format!("Chain requires two equality steps (got steps {first} and {second})."),
                        )
                        .at_step(step_num));
                    }
                }
            }
            Step::Replace { op, steps } => {
                let decl = space.op(op).ok_or_else(|| {
                    CoreError::new(
                        ErrorCategory::NotDeclared,
                        format!("Operation \"{op}\" is not declared in space \"{}\".", space.name()),
                    )
                    .at_step(step_num)
                })?;
                if steps.len() != decl.inputs.len() {
                    return Err(CoreError::new(
                        ErrorCategory::WrongInputCount,
                        format!(
                            "Replace for \"{op}\" expects {} equality step(s), but was given {}.",
                            decl.inputs.len(),
                            steps.len()
                        ),
                    )
                    .at_step(step_num));
                }
                let mut left_args = Vec::with_capacity(steps.len());
                let mut right_args = Vec::with_capacity(steps.len());
                for (pos, (snum, expected_kind)) in steps.iter().zip(&decl.inputs).enumerate() {
                    let prev = fetch_step(&facts, *snum, step_num)?;
                    match prev {
                        Fact::Equal { left, right, kind } => {
                            if kind != expected_kind {
                                let human_pos = pos.saturating_add(1);
                                return Err(CoreError::new(
                                    ErrorCategory::KindMismatch,
                                    format!(
                                        "Input {human_pos} of \"{op}\" expects kind \"{expected_kind}\", but step {snum} has kind \"{kind}\"."
                                    ),
                                )
                                .at_step(step_num));
                            }
                            left_args.push(left.clone());
                            right_args.push(right.clone());
                        }
                        _ => {
                            return Err(CoreError::new(
                                ErrorCategory::InvalidProofStep,
                                format!("Replace requires equality steps, but step {snum} is not an equality."),
                            )
                            .at_step(step_num));
                        }
                    }
                }
                Fact::Equal {
                    left: Expression::combine(op.clone(), left_args),
                    right: Expression::combine(op.clone(), right_args),
                    kind: decl.output.clone(),
                }
            }
            Step::ByRule { rule, bindings } => {
                let decl = space.rule(rule).ok_or_else(|| {
                    CoreError::new(
                        ErrorCategory::NotDeclared,
                        format!("Rule \"{rule}\" is not declared in space \"{}\".", space.name()),
                    )
                    .at_step(step_num)
                })?;
                check_bindings(space, rule, &decl.vars, bindings, &script.vars, step_num)?;
                Fact::Equal {
                    left: decl.left.substitute(bindings),
                    right: decl.right.substitute(bindings),
                    kind: decl.kind.clone(),
                }
            }
            Step::ByDistinct { rule, bindings } => {
                let decl = space.distinct_rule(rule).ok_or_else(|| {
                    CoreError::new(
                        ErrorCategory::NotDeclared,
                        format!(
                            "Distinctness rule \"{rule}\" is not declared in space \"{}\".",
                            space.name()
                        ),
                    )
                    .at_step(step_num)
                })?;
                check_bindings(space, rule, &decl.vars, bindings, &script.vars, step_num)?;
                Fact::Distinct {
                    left: decl.left.substitute(bindings),
                    right: decl.right.substitute(bindings),
                    kind: decl.kind.clone(),
                }
            }
            Step::Contradiction { equal_step, distinct_step } => {
                let feq = fetch_step(&facts, *equal_step, step_num)?;
                let fneq = fetch_step(&facts, *distinct_step, step_num)?;
                match (feq, fneq) {
                    (
                        Fact::Equal { left: a, right: b, kind: k1 },
                        Fact::Distinct { left: c, right: d, kind: k2 },
                    ) => {
                        let matched = k1 == k2 && ((a == c && b == d) || (a == d && b == c));
                        if !matched {
                            return Err(CoreError::new(
                                ErrorCategory::Mismatch,
                                format!(
                                    "Step {equal_step} ({}) does not contradict step {distinct_step} ({}).",
                                    feq.format_in(space),
                                    fneq.format_in(space),
                                ),
                            )
                            .at_step(step_num));
                        }
                        Fact::Contradiction { left: a.clone(), right: b.clone() }
                    }
                    _ => {
                        return Err(CoreError::new(
                            ErrorCategory::InvalidProofStep,
                            format!(
                                "Contradiction requires an equality step (got step {equal_step}) and a distinctness step (got step {distinct_step})."
                            ),
                        )
                        .at_step(step_num));
                    }
                }
            }
        };
        facts.push(fact);
    }

    Ok(VerifiedProof { title: script.title.clone(), facts })
}
