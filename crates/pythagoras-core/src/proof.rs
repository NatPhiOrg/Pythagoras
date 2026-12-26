//! Equational, non-contradiction, and tree-structure proof checker (Layer 0 logical floor).
//!
//! Every proof step uses one of the minimal, plain-English logical operations:
//! - [`Step::Same`] — Reflexivity (`X = X`)
//! - [`Step::Flip`] — Symmetry (swaps sides of an `Equal`, `Distinct`, `SameStructure`, or
//!   `DifferentStructure` fact)
//! - [`Step::Chain`] — Transitivity (`X = Y` with `Y = Z` gives `X = Z`; `X = Y` with `Y != Z`
//!   or `X != Y` with `Y = Z` gives `X != Z`)
//! - [`Step::Replace`] — Congruence (replace equal inputs inside any operation)
//! - [`Step::ByRule`] — Apply any rule declared in the active [`Space`] (equality,
//!   distinctness, or conditional `if ... then ...` rule)
//! - [`Step::SameStructure`] / [`Step::DifferentStructure`] — Direct tree-structure inspection
//! - [`Step::Contradiction`] — Non-Contradiction (`X = Y` and `X != Y` cannot both hold)

use std::collections::BTreeMap;

use crate::error::{CoreError, CoreResult, ErrorCategory};
use crate::expr::{Expression, TreeStructure};
use crate::space::{Claim, Space};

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
    /// Two expressions have the exact same tree structure (independent of algebraic rules).
    SameStructure {
        /// First expression.
        left: Expression,
        /// Second expression.
        right: Expression,
        /// Common kind in the active space.
        kind: String,
    },
    /// Two expressions have different tree structures (independent of algebraic rules).
    DifferentStructure {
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
    /// Returns `true` if this fact is a derived contradiction.
    pub fn is_contradiction(&self) -> bool {
        matches!(self, Self::Contradiction { .. })
    }

    /// Format this fact in plain, parenthesized notation for humans.
    pub fn format_in(&self, space: &Space) -> String {
        match self {
            Self::Equal { left, right, .. } => {
                format!("{} = {}", space.format_expr(left), space.format_expr(right))
            }
            Self::Distinct { left, right, .. } => {
                format!(
                    "{} != {}",
                    space.format_expr(left),
                    space.format_expr(right)
                )
            }
            Self::SameStructure { left, right, .. } => format!(
                "{} has the same tree structure as {}",
                space.format_grouped(left),
                space.format_grouped(right),
            ),
            Self::DifferentStructure { left, right, .. } => format!(
                "{} has a different tree structure from {}",
                space.format_grouped(left),
                space.format_grouped(right),
            ),
            Self::Contradiction { left, right } => format!(
                "contradiction: {} cannot be both equal to and distinct from {}",
                space.format_expr(left),
                space.format_expr(right),
            ),
        }
    }

    fn matches_claim(&self, claim: &Claim, expected_kind: &str) -> bool {
        match (self, claim) {
            (
                Self::Equal {
                    left: pl,
                    right: pr,
                    kind: pk,
                },
                Claim::Equal {
                    left: el,
                    right: er,
                },
            )
            | (
                Self::Distinct {
                    left: pl,
                    right: pr,
                    kind: pk,
                },
                Claim::Distinct {
                    left: el,
                    right: er,
                },
            ) => pk == expected_kind && pl == el && pr == er,
            _ => false,
        }
    }
}

/// One step in a finite, human-readable proof (1-based step numbers).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Reflexivity: prove `expr = expr`.
    Same(Expression),
    /// Symmetry: swap the two sides of a prior `Equal`, `Distinct`, `SameStructure`,
    /// or `DifferentStructure` step.
    Flip(usize),
    /// Transitivity: chain `A = B` with `B = C` into `A = C`, or carry distinctness
    /// across an equality (`A = B` with `B != C`, or `A != B` with `B = C`).
    Chain(usize, usize),
    /// Congruence: combine prior `Equal` steps `A_i = B_i` into `op(A_1..) = op(B_1..)`.
    Replace {
        /// The operation receiving the equal inputs.
        op: String,
        /// 1-based step numbers, one per input of `op`.
        steps: Vec<usize>,
    },
    /// Apply any rule declared in the space (equality, distinctness, or conditional).
    ByRule {
        /// Name of the declared rule.
        rule: String,
        /// Expressions plugged in for each variable of the rule.
        bindings: BTreeMap<String, Expression>,
        /// 1-based step numbers proving each "if" condition in order (empty for unconditional rules).
        because_of: Vec<usize>,
    },
    /// Tree inspection: check that `left` and `right` have the exact same tree structure.
    SameStructure {
        /// First expression.
        left: Expression,
        /// Second expression.
        right: Expression,
    },
    /// Tree inspection: check that `left` and `right` have different tree structures.
    DifferentStructure {
        /// First expression.
        left: Expression,
        /// Second expression.
        right: Expression,
    },
    /// Non-Contradiction: combine an equality step `A = B` and a distinctness step `A != B`
    /// (or `B != A`) to establish a contradiction.
    Contradiction {
        /// 1-based step number of the `Equal` fact.
        equal_step: usize,
        /// 1-based step number of the `Distinct` fact.
        distinct_step: usize,
    },
    /// Optional proof by contradiction: suppose `left = right` (referenced as step `0`
    /// inside the subproof), run `steps` (numbered `1, 2, ...`), and if a contradiction
    /// is reached, establish `left != right`.
    ProveDistinct {
        /// First expression.
        left: Expression,
        /// Second expression.
        right: Expression,
        /// Derived subproof steps numbered `1, 2, ...` (step `0` refers to the temporary assumption `left = right`).
        steps: Vec<Step>,
    },
    /// An external verified premise supplied by a higher-layer checker (such as a
    /// concrete Layer 1 arithmetic calculation). Accepted only through
    /// [`verify_proof_with_external`]; pure [`verify_proof`] rejects external premises.
    /// Layer 0 type-checks the ground claim against the active [`Space`] and records
    /// its `id` inside [`VerifiedProof`].
    External {
        /// Unique caller-assigned identifier for this external premise within the proof.
        id: usize,
        /// The ground claim (`Equal` or `Distinct`) verified by the external checker.
        claim: Claim,
    },
}

impl Step {
    /// Convenience constructor for applying an unconditional rule (equality or distinctness).
    pub fn by_rule(rule: impl Into<String>, bindings: BTreeMap<String, Expression>) -> Self {
        Self::ByRule {
            rule: rule.into(),
            bindings,
            because_of: Vec::new(),
        }
    }

    /// Convenience constructor for applying a conditional rule citing prior `because_of` steps.
    pub fn by_rule_because(
        rule: impl Into<String>,
        bindings: BTreeMap<String, Expression>,
        because_of: Vec<usize>,
    ) -> Self {
        Self::ByRule {
            rule: rule.into(),
            bindings,
            because_of,
        }
    }
}

/// A finite list of proof steps together with any free context variables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProofScript {
    /// Human-readable label for the proof.
    pub title: String,
    /// Free variables in scope across this proof and their declared kinds.
    pub vars: BTreeMap<String, String>,
    /// Ordered finite sequence of proof steps.
    pub steps: Vec<Step>,
}

impl ProofScript {
    /// Start a new proof script with a human-readable title.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            vars: BTreeMap::new(),
            steps: Vec::new(),
        }
    }

    /// Declare a schematic variable available across all steps of this proof.
    pub fn add_var(&mut self, name: impl Into<String>, kind: impl Into<String>) -> CoreResult<()> {
        let name = name.into();
        let kind = kind.into();
        if name.trim().is_empty() || name.chars().any(char::is_control) {
            return Err(CoreError::new(
                ErrorCategory::InvalidInput,
                "Proof variable name cannot be empty or contain control characters.",
            ));
        }
        if kind.trim().is_empty() || kind.chars().any(char::is_control) {
            return Err(CoreError::new(
                ErrorCategory::InvalidInput,
                format!("Kind for proof variable \"{name}\" cannot be empty or contain control characters."),
            ));
        }
        if self.vars.contains_key(&name) {
            return Err(CoreError::new(
                ErrorCategory::AlreadyDeclared,
                format!(
                    "Proof variable \"{name}\" is already declared in proof \"{}\".",
                    self.title
                ),
            ));
        }
        self.vars.insert(name, kind);
        Ok(())
    }

    /// Append a step and return its 1-based step number.
    pub fn push(&mut self, step: Step) -> usize {
        self.steps.push(step);
        self.steps.len()
    }
}

/// One checked step recorded inside a [`VerifiedProof`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedStep {
    step_number: usize,
    fact: Fact,
    reason: String,
    sub_steps: Vec<VerifiedStep>,
    uses_assumption: bool,
    has_independent_conflict: bool,
    external_premise_id: Option<usize>,
}

impl VerifiedStep {
    /// The 1-based step number of this step.
    pub fn step_number(&self) -> usize {
        self.step_number
    }

    /// The verified fact established by this step.
    pub fn fact(&self) -> &Fact {
        &self.fact
    }

    /// Plain-English explanation of why this step holds.
    pub fn reason(&self) -> &str {
        &self.reason
    }

    /// Inner verified steps for a [`Step::ProveDistinct`] subproof (empty for ordinary steps).
    pub fn sub_steps(&self) -> &[VerifiedStep] {
        &self.sub_steps
    }

    /// Returns `true` if a [`Step::ProveDistinct`] subproof derived a contradiction
    /// without relying on its temporary assumption (indicating conflicting space rules).
    pub fn has_independent_conflict(&self) -> bool {
        self.has_independent_conflict
    }

    /// Returns the caller-assigned external premise ID if this step came from [`Step::External`].
    pub fn external_premise_id(&self) -> Option<usize> {
        self.external_premise_id
    }
}

/// The sealed, tamper-proof record of a valid proof, bound to the exact [`Space`]
/// in which it was verified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedProof {
    title: String,
    space: Space,
    vars: BTreeMap<String, String>,
    steps: Vec<VerifiedStep>,
    external_premises: Vec<(usize, Fact)>,
}

impl VerifiedProof {
    /// Human-readable title of the proof.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Snapshot of the exact [`Space`] in which this proof was checked.
    pub fn space(&self) -> &Space {
        &self.space
    }

    /// Declared schematic variables and their kinds for this proof.
    pub fn vars(&self) -> &BTreeMap<String, String> {
        &self.vars
    }

    /// All verified steps in order (`steps()[0]` is step 1).
    pub fn steps(&self) -> &[VerifiedStep] {
        &self.steps
    }

    /// Every external premise `(id, fact)` relied upon anywhere in this proof
    /// (empty for pure Layer 0 proofs with no [`Step::External`] steps).
    pub fn external_premises(&self) -> &[(usize, Fact)] {
        &self.external_premises
    }

    /// Look up one verified step by its 1-based step number.
    pub fn step(&self, step_number: usize) -> Option<&VerifiedStep> {
        if step_number == 0 {
            return None;
        }
        self.steps.get(step_number.saturating_sub(1))
    }

    /// Look up one verified fact by its 1-based step number.
    pub fn fact(&self, step_number: usize) -> Option<&Fact> {
        self.step(step_number).map(VerifiedStep::fact)
    }

    /// The final conclusion proved by the last step.
    pub fn conclusion(&self) -> Option<&Fact> {
        self.steps.last().map(VerifiedStep::fact)
    }

    /// Returns `true` if this proof contains any explicit contradiction,
    /// any direct self-contradiction (`X != X`), any conflicting `A = B`
    /// and `A != B` pair, or any contradiction subproof whose conflict
    /// did not depend on its temporary assumption.
    pub fn has_contradiction(&self) -> bool {
        has_any_contradiction(&self.steps) || self.steps.iter().any(|s| s.has_independent_conflict)
    }

    /// Returns every step in this proof that explicitly recorded [`Fact::Contradiction`].
    pub fn contradictions(&self) -> Vec<&VerifiedStep> {
        self.steps
            .iter()
            .filter(|s| s.fact.is_contradiction())
            .collect()
    }

    /// Returns plain-English alerts describing every contradiction detected in this
    /// proof together with the exact step number(s) where each conflict occurs.
    pub fn contradiction_warnings(&self) -> Vec<String> {
        contradiction_warnings(&self.steps)
    }

    /// Render the verified proof step-by-step in plain English using its checked [`Space`].
    pub fn render(&self) -> String {
        let mut lines = Vec::with_capacity(self.steps.len().saturating_add(4));
        lines.push(format!(
            "proof \"{}\" in space \"{}\":",
            sanitize_header(&self.title),
            sanitize_header(self.space.name()),
        ));

        for warning in self.contradiction_warnings() {
            lines.push(format!("  WARNING: {warning}"));
        }

        render_steps(&self.space, &self.steps, 2, &mut lines);
        lines.join("\n")
    }
}

fn render_steps(space: &Space, steps: &[VerifiedStep], indent: usize, out: &mut Vec<String>) {
    let pad = " ".repeat(indent);
    for step in steps {
        let label = if step.step_number == 0 {
            "assumption".to_string()
        } else {
            format!("step {}", step.step_number)
        };
        out.push(format!(
            "{pad}{label}: {}  [{}]",
            step.fact.format_in(space),
            step.reason,
        ));
        if !step.sub_steps.is_empty() {
            render_steps(space, &step.sub_steps, indent.saturating_add(4), out);
        }
    }
}

fn equal_conflicts_distinct(eq_fact: &Fact, neq_fact: &Fact) -> bool {
    matches!(
        (eq_fact, neq_fact),
        (
            Fact::Equal { left: a, right: b, kind: k1 },
            Fact::Distinct { left: c, right: d, kind: k2 },
        ) if k1 == k2 && ((a == c && b == d) || (a == d && b == c))
    )
}

fn is_self_distinct(fact: &Fact) -> bool {
    matches!(fact, Fact::Distinct { left, right, .. } if left == right)
}

fn has_any_contradiction(steps: &[VerifiedStep]) -> bool {
    for step in steps {
        if step.fact.is_contradiction() || is_self_distinct(&step.fact) {
            return true;
        }
    }
    for eq_step in steps {
        if matches!(eq_step.fact, Fact::Equal { .. }) {
            for neq_step in steps {
                if equal_conflicts_distinct(&eq_step.fact, &neq_step.fact) {
                    return true;
                }
            }
        }
    }
    false
}

fn has_assumption_independent_conflict(steps: &[VerifiedStep]) -> bool {
    for step in steps {
        if step.has_independent_conflict {
            return true;
        }
        if !step.uses_assumption && (step.fact.is_contradiction() || is_self_distinct(&step.fact)) {
            return true;
        }
    }
    for eq_step in steps {
        if !eq_step.uses_assumption && matches!(eq_step.fact, Fact::Equal { .. }) {
            for neq_step in steps {
                if !neq_step.uses_assumption
                    && equal_conflicts_distinct(&eq_step.fact, &neq_step.fact)
                {
                    return true;
                }
            }
        }
    }
    false
}

fn step_uses_assumption(
    assumption: Option<&VerifiedStep>,
    verified: &[VerifiedStep],
    step_num: usize,
) -> bool {
    if step_num == 0 {
        assumption.is_some()
    } else {
        verified
            .get(step_num.saturating_sub(1))
            .is_some_and(|s| s.uses_assumption)
    }
}

fn contradiction_warnings(steps: &[VerifiedStep]) -> Vec<String> {
    let mut warnings = Vec::new();
    let explicit: Vec<String> = steps
        .iter()
        .filter(|s| s.fact.is_contradiction())
        .map(|s| s.step_number.to_string())
        .collect();
    match explicit.as_slice() {
        [] => {}
        [single] => warnings.push(format!(
            "this proof derived a contradiction at step {single}"
        )),
        many => {
            warnings.push(format!(
                "this proof derived contradictions at steps {}",
                many.join(", ")
            ));
        }
    }

    let self_neq: Vec<String> = steps
        .iter()
        .filter(|s| is_self_distinct(&s.fact))
        .map(|s| s.step_number.to_string())
        .collect();
    match self_neq.as_slice() {
        [] => {}
        [single] => warnings.push(format!(
            "step {single} proved a self-contradiction (an expression distinct from itself)"
        )),
        many => warnings.push(format!(
            "steps {} proved self-contradictions (expressions distinct from themselves)",
            many.join(", ")
        )),
    }

    if explicit.is_empty() {
        'pair_search: for eq_step in steps {
            if matches!(eq_step.fact, Fact::Equal { .. }) {
                for neq_step in steps {
                    if equal_conflicts_distinct(&eq_step.fact, &neq_step.fact) {
                        warnings.push(format!(
                            "step {} and step {} directly contradict each other",
                            eq_step.step_number, neq_step.step_number
                        ));
                        break 'pair_search;
                    }
                }
            }
        }
    }

    for step in steps {
        if step.has_independent_conflict {
            warnings.push(format!(
                "step {}'s contradiction subproof derived a conflict without using its assumption (the space's own rules contradict each other)",
                step.step_number
            ));
        }
    }
    warnings
}

fn sanitize_header(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

fn step_label(step: usize) -> String {
    if step == 0 {
        "the temporary assumption".to_string()
    } else {
        format!("step {step}")
    }
}

fn fetch_step<'a>(
    assumption: Option<&'a VerifiedStep>,
    steps: &'a [VerifiedStep],
    target: usize,
    current: usize,
) -> CoreResult<&'a Fact> {
    if target == 0 {
        return assumption.map(VerifiedStep::fact).ok_or_else(|| {
            CoreError::new(
                ErrorCategory::InvalidProof,
                format!("Referenced step 0 before step {current}, but step numbers start at 1."),
            )
            .at_step(current)
        });
    }
    if target > steps.len() {
        return Err(CoreError::new(
            ErrorCategory::InvalidProof,
            format!(
                "Referenced step {target}, but only steps 1..={} exist before step {current}.",
                steps.len()
            ),
        )
        .at_step(current));
    }
    steps
        .get(target.saturating_sub(1))
        .map(VerifiedStep::fact)
        .ok_or_else(|| {
            CoreError::new(
                ErrorCategory::InvalidProof,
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
                ErrorCategory::InvalidInput,
                format!("Rule \"{rule_name}\" requires a value for variable \"{vname}\"."),
            )
            .at_step(step_num));
        };
        let actual_kind = space
            .check_expr(bound_expr, proof_vars)
            .map_err(|e| e.at_step(step_num))?;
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
                ErrorCategory::InvalidInput,
                format!("Rule \"{rule_name}\" has no variable named \"{provided}\"."),
            )
            .at_step(step_num));
        }
    }
    Ok(())
}

fn check_chain_middle(
    space: &Space,
    first: (usize, &str, &Expression),
    second: (usize, &str, &Expression),
    step_num: usize,
) -> CoreResult<()> {
    let (first_num, k1, b1) = first;
    let (second_num, k2, b2) = second;
    if k1 != k2 {
        return Err(CoreError::new(
            ErrorCategory::KindMismatch,
            format!(
                "Cannot chain {} (kind \"{k1}\") with {} (kind \"{k2}\").",
                step_label(first_num),
                step_label(second_num),
            ),
        )
        .at_step(step_num));
    }
    if b1 != b2 {
        return Err(CoreError::new(
            ErrorCategory::InvalidProof,
            format!(
                "Cannot chain {} and {}: right side of {} is ({}), but left side of {} is ({}).",
                step_label(first_num),
                step_label(second_num),
                step_label(first_num),
                space.format_expr(b1),
                step_label(second_num),
                space.format_expr(b2),
            ),
        )
        .at_step(step_num));
    }
    Ok(())
}

fn check_tree_structure(
    space: &Space,
    proof_vars: &BTreeMap<String, String>,
    left: &Expression,
    right: &Expression,
    expected: TreeStructure,
    step_num: usize,
) -> CoreResult<Fact> {
    let left_kind = space
        .check_expr(left, proof_vars)
        .map_err(|e| e.at_step(step_num))?;
    let right_kind = space
        .check_expr(right, proof_vars)
        .map_err(|e| e.at_step(step_num))?;
    if left_kind != right_kind {
        return Err(CoreError::new(
            ErrorCategory::KindMismatch,
            format!(
                "Cannot compare tree structures of different kinds: {} has kind \"{left_kind}\", while {} has kind \"{right_kind}\".",
                space.format_grouped(left),
                space.format_grouped(right),
            ),
        )
        .at_step(step_num));
    }
    if left.compare_structure(right) != expected {
        let msg = match expected {
            TreeStructure::Same => format!(
                "Expected the same tree structure, but {} and {} are built differently.",
                space.format_grouped(left),
                space.format_grouped(right),
            ),
            TreeStructure::Different => format!(
                "Expected different tree structures, but {} and {} have the exact same tree structure.",
                space.format_grouped(left),
                space.format_grouped(right),
            ),
        };
        return Err(CoreError::new(ErrorCategory::InvalidProof, msg).at_step(step_num));
    }
    Ok(match expected {
        TreeStructure::Same => Fact::SameStructure {
            left: left.clone(),
            right: right.clone(),
            kind: left_kind,
        },
        TreeStructure::Different => Fact::DifferentStructure {
            left: left.clone(),
            right: right.clone(),
            kind: left_kind,
        },
    })
}

/// Mechanically verify a pure Layer 0 [`ProofScript`] inside `space` using only
/// the space's declared laws and basic logical steps (rejecting any [`Step::External`],
/// including inside contradiction subproofs).
pub fn verify_proof(space: &Space, script: &ProofScript) -> CoreResult<VerifiedProof> {
    let verified = verify_proof_with_external(space, script)?;
    if !verified.external_premises().is_empty() {
        return Err(CoreError::new(
            ErrorCategory::InvalidProof,
            "Pure `verify_proof` does not accept external premises; use `verify_proof_with_external` to verify proofs that rely on external premises.",
        ));
    }
    Ok(verified)
}

/// Mechanically verify a finite [`ProofScript`] inside `space`, allowing explicitly
/// supplied [`Step::External`] ground premises and recording every premise `(id, fact)`
/// on the returned [`VerifiedProof`].
pub fn verify_proof_with_external(
    space: &Space,
    script: &ProofScript,
) -> CoreResult<VerifiedProof> {
    for (vname, vkind) in &script.vars {
        if vname.trim().is_empty() || vname.chars().any(char::is_control) {
            return Err(CoreError::new(
                ErrorCategory::InvalidInput,
                "Proof variable name cannot be empty or contain control characters.",
            ));
        }
        if space.has_symbol(vname) {
            return Err(CoreError::new(
                ErrorCategory::AlreadyDeclared,
                format!(
                    "Proof variable \"{vname}\" cannot share a name with declared symbol \"{vname}\" in space \"{}\".",
                    space.name()
                ),
            ));
        }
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
            ErrorCategory::InvalidProof,
            format!("Proof \"{}\" has no steps.", script.title),
        ));
    }

    let mut external_premises = Vec::new();
    let verified_steps = verify_steps(
        space,
        &script.vars,
        &script.steps,
        None,
        &mut external_premises,
    )?;

    Ok(VerifiedProof {
        title: script.title.clone(),
        space: space.clone(),
        vars: script.vars.clone(),
        steps: verified_steps,
        external_premises,
    })
}

fn verify_steps(
    space: &Space,
    proof_vars: &BTreeMap<String, String>,
    steps: &[Step],
    assumption: Option<&VerifiedStep>,
    external_premises: &mut Vec<(usize, Fact)>,
) -> CoreResult<Vec<VerifiedStep>> {
    let mut verified_steps: Vec<VerifiedStep> = Vec::with_capacity(steps.len());
    for step in steps {
        let step_num = verified_steps.len().saturating_add(1);
        let uses_assumption = match step {
            Step::Same(_)
            | Step::SameStructure { .. }
            | Step::DifferentStructure { .. }
            | Step::ProveDistinct { .. }
            | Step::External { .. } => false,
            Step::Flip(prev) => step_uses_assumption(assumption, &verified_steps, *prev),
            Step::Chain(a, b) => {
                step_uses_assumption(assumption, &verified_steps, *a)
                    || step_uses_assumption(assumption, &verified_steps, *b)
            }
            Step::Replace { steps: refs, .. }
            | Step::ByRule {
                because_of: refs, ..
            } => refs
                .iter()
                .any(|&r| step_uses_assumption(assumption, &verified_steps, r)),
            Step::Contradiction {
                equal_step,
                distinct_step,
            } => {
                step_uses_assumption(assumption, &verified_steps, *equal_step)
                    || step_uses_assumption(assumption, &verified_steps, *distinct_step)
            }
        };
        let mut sub_steps = Vec::new();
        let mut has_independent_conflict = false;
        let mut external_premise_id = None;
        let (fact, reason) = match step {
            Step::Same(expr) => {
                let kind = space
                    .check_expr(expr, proof_vars)
                    .map_err(|e| e.at_step(step_num))?;
                (
                    Fact::Equal {
                        left: expr.clone(),
                        right: expr.clone(),
                        kind,
                    },
                    "by reflexivity".to_string(),
                )
            }
            Step::Flip(prev) => {
                let fact = match fetch_step(assumption, &verified_steps, *prev, step_num)? {
                    Fact::Equal { left, right, kind } => Fact::Equal {
                        left: right.clone(),
                        right: left.clone(),
                        kind: kind.clone(),
                    },
                    Fact::Distinct { left, right, kind } => Fact::Distinct {
                        left: right.clone(),
                        right: left.clone(),
                        kind: kind.clone(),
                    },
                    Fact::SameStructure { left, right, kind } => Fact::SameStructure {
                        left: right.clone(),
                        right: left.clone(),
                        kind: kind.clone(),
                    },
                    Fact::DifferentStructure { left, right, kind } => Fact::DifferentStructure {
                        left: right.clone(),
                        right: left.clone(),
                        kind: kind.clone(),
                    },
                    Fact::Contradiction { .. } => {
                        return Err(CoreError::new(
                            ErrorCategory::InvalidProof,
                            format!(
                                "Cannot flip {} because it is already a contradiction.",
                                step_label(*prev)
                            ),
                        )
                        .at_step(step_num));
                    }
                };
                (fact, format!("by flipping {}", step_label(*prev)))
            }
            Step::Chain(first, second) => {
                let f1 = fetch_step(assumption, &verified_steps, *first, step_num)?;
                let f2 = fetch_step(assumption, &verified_steps, *second, step_num)?;
                let fact = match (f1, f2) {
                    (
                        Fact::Equal {
                            left: a,
                            right: b1,
                            kind: k1,
                        },
                        Fact::Equal {
                            left: b2,
                            right: c,
                            kind: k2,
                        },
                    ) => {
                        check_chain_middle(space, (*first, k1, b1), (*second, k2, b2), step_num)?;
                        Fact::Equal {
                            left: a.clone(),
                            right: c.clone(),
                            kind: k1.clone(),
                        }
                    }
                    (
                        Fact::Equal {
                            left: a,
                            right: b1,
                            kind: k1,
                        },
                        Fact::Distinct {
                            left: b2,
                            right: c,
                            kind: k2,
                        },
                    )
                    | (
                        Fact::Distinct {
                            left: a,
                            right: b1,
                            kind: k1,
                        },
                        Fact::Equal {
                            left: b2,
                            right: c,
                            kind: k2,
                        },
                    ) => {
                        check_chain_middle(space, (*first, k1, b1), (*second, k2, b2), step_num)?;
                        Fact::Distinct {
                            left: a.clone(),
                            right: c.clone(),
                            kind: k1.clone(),
                        }
                    }
                    (Fact::Distinct { .. }, Fact::Distinct { .. }) => {
                        return Err(CoreError::new(
                            ErrorCategory::InvalidProof,
                            format!(
                                "Cannot chain two distinctness steps ({} and {}): knowing A != B and B != C does not prove A != C.",
                                step_label(*first),
                                step_label(*second)
                            ),
                        )
                        .at_step(step_num));
                    }
                    _ => {
                        return Err(CoreError::new(
                            ErrorCategory::InvalidProof,
                            format!(
                                "Chain requires two equality steps, or one equality step with one distinctness step (got {} and {}).",
                                step_label(*first),
                                step_label(*second)
                            ),
                        )
                        .at_step(step_num));
                    }
                };
                (
                    fact,
                    format!(
                        "by chaining {} and {}",
                        step_label(*first),
                        step_label(*second)
                    ),
                )
            }
            Step::Replace { op, steps } => {
                let decl = space.op(op).ok_or_else(|| {
                    CoreError::new(
                        ErrorCategory::NotDeclared,
                        format!(
                            "Operation \"{op}\" is not declared in space \"{}\".",
                            space.name()
                        ),
                    )
                    .at_step(step_num)
                })?;
                if steps.len() != decl.inputs.len() {
                    return Err(CoreError::new(
                        ErrorCategory::InvalidInput,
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
                    let prev = fetch_step(assumption, &verified_steps, *snum, step_num)?;
                    match prev {
                        Fact::Equal { left, right, kind } => {
                            if kind != expected_kind {
                                let human_pos = pos.saturating_add(1);
                                return Err(CoreError::new(
                                    ErrorCategory::KindMismatch,
                                    format!(
                                        "Input {human_pos} of \"{op}\" expects kind \"{expected_kind}\", but {} has kind \"{kind}\".",
                                        step_label(*snum)
                                    ),
                                )
                                .at_step(step_num));
                            }
                            left_args.push(left.clone());
                            right_args.push(right.clone());
                        }
                        _ => {
                            return Err(CoreError::new(
                                ErrorCategory::InvalidProof,
                                format!(
                                    "Replace requires equality steps, but {} is not an equality.",
                                    step_label(*snum)
                                ),
                            )
                            .at_step(step_num));
                        }
                    }
                }
                let reason = if steps.is_empty() {
                    format!("by zero-input operation \"{op}\"")
                } else {
                    let refs: Vec<String> = steps.iter().map(|s| step_label(*s)).collect();
                    format!("by replacing inputs of \"{op}\" using {}", refs.join(", "))
                };
                (
                    Fact::Equal {
                        left: Expression::combine(op.clone(), left_args),
                        right: Expression::combine(op.clone(), right_args),
                        kind: decl.output.clone(),
                    },
                    reason,
                )
            }
            Step::ByRule {
                rule,
                bindings,
                because_of,
            } => {
                let decl = space.rule(rule).ok_or_else(|| {
                    CoreError::new(
                        ErrorCategory::NotDeclared,
                        format!(
                            "Rule \"{rule}\" is not declared in space \"{}\".",
                            space.name()
                        ),
                    )
                    .at_step(step_num)
                })?;
                check_bindings(space, rule, &decl.vars, bindings, proof_vars, step_num)?;
                if because_of.len() != decl.conditions.len() {
                    return Err(CoreError::new(
                        ErrorCategory::InvalidInput,
                        format!(
                            "Rule \"{rule}\" requires {} condition step(s), but was given {}.",
                            decl.conditions.len(),
                            because_of.len()
                        ),
                    )
                    .at_step(step_num));
                }
                for (cond_idx, ((cond, cond_kind), &prev_step_num)) in decl
                    .conditions
                    .iter()
                    .zip(&decl.condition_kinds)
                    .zip(because_of)
                    .enumerate()
                {
                    let human_cond = cond_idx.saturating_add(1);
                    let prev = fetch_step(assumption, &verified_steps, prev_step_num, step_num)?;
                    let expected = cond.substitute(bindings);
                    if !prev.matches_claim(&expected, cond_kind) {
                        return Err(CoreError::new(
                            ErrorCategory::InvalidProof,
                            format!(
                                "Condition {human_cond} of rule \"{rule}\" requires proving ({}), but {} proved ({}).",
                                expected.format_in(space),
                                step_label(prev_step_num),
                                prev.format_in(space),
                            ),
                        )
                        .at_step(step_num));
                    }
                }
                let fact = match decl.conclusion.substitute(bindings) {
                    Claim::Equal { left, right } => Fact::Equal {
                        left,
                        right,
                        kind: decl.conclusion_kind.clone(),
                    },
                    Claim::Distinct { left, right } => Fact::Distinct {
                        left,
                        right,
                        kind: decl.conclusion_kind.clone(),
                    },
                };
                let reason = if because_of.is_empty() {
                    match &fact {
                        Fact::Distinct { .. } => format!("by distinctness rule \"{rule}\""),
                        _ => format!("by rule \"{rule}\""),
                    }
                } else {
                    let refs: Vec<String> = because_of.iter().map(|s| step_label(*s)).collect();
                    format!("by rule \"{rule}\" because of {}", refs.join(", "))
                };
                (fact, reason)
            }
            Step::SameStructure { left, right } => (
                check_tree_structure(
                    space,
                    proof_vars,
                    left,
                    right,
                    TreeStructure::Same,
                    step_num,
                )?,
                "by inspecting tree structure".to_string(),
            ),
            Step::DifferentStructure { left, right } => (
                check_tree_structure(
                    space,
                    proof_vars,
                    left,
                    right,
                    TreeStructure::Different,
                    step_num,
                )?,
                "by inspecting tree structure".to_string(),
            ),
            Step::Contradiction {
                equal_step,
                distinct_step,
            } => {
                let feq = fetch_step(assumption, &verified_steps, *equal_step, step_num)?;
                let fneq = fetch_step(assumption, &verified_steps, *distinct_step, step_num)?;
                match (feq, fneq) {
                    (
                        Fact::Equal {
                            left: a,
                            right: b,
                            kind: k1,
                        },
                        Fact::Distinct {
                            left: c,
                            right: d,
                            kind: k2,
                        },
                    ) => {
                        let matched = k1 == k2 && ((a == c && b == d) || (a == d && b == c));
                        if !matched {
                            return Err(CoreError::new(
                                ErrorCategory::InvalidProof,
                                format!(
                                    "{} ({}) does not contradict {} ({}).",
                                    step_label(*equal_step),
                                    feq.format_in(space),
                                    step_label(*distinct_step),
                                    fneq.format_in(space),
                                ),
                            )
                            .at_step(step_num));
                        }
                        (
                            Fact::Contradiction {
                                left: a.clone(),
                                right: b.clone(),
                            },
                            format!(
                                "contradiction between {} and {}",
                                step_label(*equal_step),
                                step_label(*distinct_step)
                            ),
                        )
                    }
                    _ => {
                        return Err(CoreError::new(
                            ErrorCategory::InvalidProof,
                            format!(
                                "Contradiction requires an equality step (got {}) and a distinctness step (got {}). Note: having different tree structures does not contradict value equality.",
                                step_label(*equal_step),
                                step_label(*distinct_step),
                            ),
                        )
                        .at_step(step_num));
                    }
                }
            }
            Step::ProveDistinct { left, right, steps } => {
                let left_kind = space
                    .check_expr(left, proof_vars)
                    .map_err(|e| e.at_step(step_num))?;
                let right_kind = space
                    .check_expr(right, proof_vars)
                    .map_err(|e| e.at_step(step_num))?;
                if left_kind != right_kind {
                    return Err(CoreError::new(
                        ErrorCategory::KindMismatch,
                        format!(
                            "ProveDistinct connects different kinds: {} has kind \"{left_kind}\", while {} has kind \"{right_kind}\".",
                            space.format_grouped(left),
                            space.format_grouped(right),
                        ),
                    )
                    .at_step(step_num));
                }
                if steps.is_empty() {
                    return Err(CoreError::new(
                        ErrorCategory::InvalidProof,
                        "ProveDistinct requires at least one subproof step reaching a contradiction.",
                    )
                    .at_step(step_num));
                }
                let temp_assumption = VerifiedStep {
                    step_number: 0,
                    fact: Fact::Equal {
                        left: left.clone(),
                        right: right.clone(),
                        kind: left_kind.clone(),
                    },
                    reason: "by temporary assumption".to_string(),
                    sub_steps: Vec::new(),
                    uses_assumption: true,
                    has_independent_conflict: false,
                    external_premise_id: None,
                };
                let derived = verify_steps(
                    space,
                    proof_vars,
                    steps,
                    Some(&temp_assumption),
                    external_premises,
                )
                .map_err(|e| e.with_outer_step(step_num))?;
                let mut combined = Vec::with_capacity(derived.len().saturating_add(1));
                combined.push(temp_assumption);
                combined.extend(derived);
                if !has_any_contradiction(&combined) {
                    return Err(CoreError::new(
                        ErrorCategory::InvalidProof,
                        format!(
                            "ProveDistinct did not reach a contradiction from supposing ({} = {}).",
                            space.format_expr(left),
                            space.format_expr(right),
                        ),
                    )
                    .at_step(step_num));
                }
                has_independent_conflict =
                    has_assumption_independent_conflict(combined.get(1..).unwrap_or(&[]));
                sub_steps = combined;
                (
                    Fact::Distinct {
                        left: left.clone(),
                        right: right.clone(),
                        kind: left_kind,
                    },
                    format!(
                        "by contradiction from supposing ({} = {})",
                        space.format_expr(left),
                        space.format_expr(right),
                    ),
                )
            }
            Step::External { id, claim } => {
                if external_premises
                    .iter()
                    .any(|(existing_id, _)| existing_id == id)
                {
                    return Err(CoreError::new(
                        ErrorCategory::InvalidProof,
                        format!(
                            "External premise ID #{id} is used more than once in the same proof."
                        ),
                    )
                    .at_step(step_num));
                }
                let no_vars = BTreeMap::new();
                let (left, right, is_equal) = match claim {
                    Claim::Equal { left, right } => (left, right, true),
                    Claim::Distinct { left, right } => (left, right, false),
                };
                let left_kind = space
                    .check_expr(left, &no_vars)
                    .map_err(|e| e.at_step(step_num))?;
                let right_kind = space
                    .check_expr(right, &no_vars)
                    .map_err(|e| e.at_step(step_num))?;
                if left_kind != right_kind {
                    return Err(CoreError::new(
                        ErrorCategory::KindMismatch,
                        format!(
                            "External premise #{id} connects different kinds: {} has kind \"{left_kind}\", while {} has kind \"{right_kind}\".",
                            space.format_grouped(left),
                            space.format_grouped(right),
                        ),
                    )
                    .at_step(step_num));
                }
                let fact = if is_equal {
                    Fact::Equal {
                        left: left.clone(),
                        right: right.clone(),
                        kind: left_kind,
                    }
                } else {
                    Fact::Distinct {
                        left: left.clone(),
                        right: right.clone(),
                        kind: left_kind,
                    }
                };
                external_premises.push((*id, fact.clone()));
                external_premise_id = Some(*id);
                (fact, format!("external premise #{id}"))
            }
        };

        verified_steps.push(VerifiedStep {
            step_number: step_num,
            fact,
            reason,
            sub_steps,
            uses_assumption,
            has_independent_conflict,
            external_premise_id,
        });
    }

    Ok(verified_steps)
}
