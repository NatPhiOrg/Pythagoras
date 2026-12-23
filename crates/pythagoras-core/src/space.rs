//! Declared algebraic spaces (Layer 0: zero laws assumed by default).
//!
//! A [`Space`] declares the kinds (types), symbols, operations, equality rules,
//! and distinctness rules of a mathematical world. Nothing—not even associativity
//! or commutativity—is assumed unless explicitly declared.

use std::collections::{BTreeMap, BTreeSet};

use crate::error::{CoreError, CoreResult, ErrorCategory};
use crate::expr::Expression;

/// How an operation should be displayed to humans.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Notation {
    /// Call style with parentheses: `measure(x, y)`.
    Call,
    /// Binary infix with clear parentheses around compound inputs: `(A then B) then C`.
    Infix,
    /// Unary prefix: `-(x)` or `-x`.
    Prefix,
}

/// A declared operation inside a [`Space`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Operation {
    /// Operation name (for example `"+"`, `"then"`, `"neg"`, `"pair"`).
    pub name: String,
    /// Expected kind for each input position.
    pub inputs: Vec<String>,
    /// Kind of the resulting expression.
    pub output: String,
    /// Human-friendly display style.
    pub notation: Notation,
}

/// An explicitly declared equality rule (`left = right`) inside a [`Space`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    /// Human-readable rule name (for example `"grouping"`, `"order"`, `"flip_product"`).
    pub name: String,
    /// Declared kind of every placeholder variable used in `left` or `right`.
    pub vars: BTreeMap<String, String>,
    /// Left-hand side of the equation.
    pub left: Expression,
    /// Right-hand side of the equation.
    pub right: Expression,
    /// Common kind of both sides.
    pub kind: String,
}

/// An explicitly declared distinctness rule (`left != right`) inside a [`Space`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DistinctRule {
    /// Human-readable name (for example `"absence_is_not_presence"`).
    pub name: String,
    /// Declared kind of every placeholder variable used in `left` or `right`.
    pub vars: BTreeMap<String, String>,
    /// First expression.
    pub left: Expression,
    /// Second expression guaranteed not to equal `left`.
    pub right: Expression,
    /// Common kind of both expressions.
    pub kind: String,
}

/// One equality (`left = right`) or distinctness (`left != right`) claim used as
/// an "if" condition or "then" conclusion of a [`ConditionalRule`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Claim {
    /// An equality claim (`left = right`).
    Equal {
        /// Left-hand expression.
        left: Expression,
        /// Right-hand expression.
        right: Expression,
    },
    /// A distinctness claim (`left != right`).
    Distinct {
        /// First expression.
        left: Expression,
        /// Second expression.
        right: Expression,
    },
}

impl Claim {
    /// Build an equality claim `left = right`.
    pub fn equal(left: Expression, right: Expression) -> Self {
        Self::Equal { left, right }
    }

    /// Build a distinctness claim `left != right`.
    pub fn distinct(left: Expression, right: Expression) -> Self {
        Self::Distinct { left, right }
    }
}

/// An explicitly declared conditional rule (`if [conditions], then conclusion`)
/// inside a [`Space`] (for example cancellation: `if A + C = B + C, then A = B`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConditionalRule {
    /// Human-readable rule name (for example `"cancel_add"`).
    pub name: String,
    /// Declared kind of every placeholder variable used in this rule.
    pub vars: BTreeMap<String, String>,
    /// Required "if" conditions that must be proved before this rule applies.
    pub conditions: Vec<Claim>,
    /// Verified kind of each condition (aligned with `conditions`).
    pub condition_kinds: Vec<String>,
    /// The "then" conclusion established when every condition holds.
    pub conclusion: Claim,
    /// Verified kind of `conclusion`.
    pub conclusion_kind: String,
}

/// A declared algebraic space. Starts completely empty with zero assumed laws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Space {
    name: String,
    kinds: BTreeSet<String>,
    symbols: BTreeMap<String, String>,
    ops: BTreeMap<String, Operation>,
    rules: BTreeMap<String, Rule>,
    distinct_rules: BTreeMap<String, DistinctRule>,
    conditional_rules: BTreeMap<String, ConditionalRule>,
}

fn validate_nonempty(what: &str, name: &str) -> CoreResult<()> {
    if name.trim().is_empty() {
        return Err(CoreError::new(
            ErrorCategory::InvalidName,
            format!("{what} name cannot be empty."),
        ));
    }
    Ok(())
}

impl Space {
    /// Create a brand-new empty space with zero kinds, symbols, operations, or laws.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            kinds: BTreeSet::new(),
            symbols: BTreeMap::new(),
            ops: BTreeMap::new(),
            rules: BTreeMap::new(),
            distinct_rules: BTreeMap::new(),
            conditional_rules: BTreeMap::new(),
        }
    }

    /// Create a new space by inheriting all declarations from `parent`.
    pub fn extend(&self, new_name: impl Into<String>) -> Self {
        let mut child = self.clone();
        child.name = new_name.into();
        child
    }

    /// The human-readable name of this space.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Declare a kind (type) of discrete object (for example `"Amount"`, `"Rotation"`).
    pub fn add_kind(&mut self, kind: impl Into<String>) -> CoreResult<()> {
        let kind = kind.into();
        validate_nonempty("Kind", &kind)?;
        if !self.kinds.insert(kind.clone()) {
            return Err(CoreError::new(
                ErrorCategory::AlreadyDeclared,
                format!("Kind \"{kind}\" is already declared in space \"{}\".", self.name),
            ));
        }
        Ok(())
    }

    /// Returns `true` if `kind` is declared in this space.
    pub fn has_kind(&self, kind: &str) -> bool {
        self.kinds.contains(kind)
    }

    fn require_kind(&self, kind: &str, context: &str) -> CoreResult<()> {
        if !self.kinds.contains(kind) {
            return Err(CoreError::new(
                ErrorCategory::NotDeclared,
                format!("{context}: kind \"{kind}\" is not declared in space \"{}\".", self.name),
            ));
        }
        Ok(())
    }

    /// Declare a concrete symbol belonging to a declared kind (for example `"0"` of kind `"Amount"`).
    pub fn add_symbol(
        &mut self,
        symbol: impl Into<String>,
        kind: impl Into<String>,
    ) -> CoreResult<()> {
        let symbol = symbol.into();
        let kind = kind.into();
        validate_nonempty("Symbol", &symbol)?;
        self.require_kind(&kind, &format!("Symbol \"{symbol}\""))?;
        if self.symbols.contains_key(&symbol) {
            return Err(CoreError::new(
                ErrorCategory::AlreadyDeclared,
                format!("Symbol \"{symbol}\" is already declared in space \"{}\".", self.name),
            ));
        }
        self.symbols.insert(symbol, kind);
        Ok(())
    }

    /// Declare an operation with typed inputs, typed output, and display notation.
    pub fn add_op(
        &mut self,
        name: impl Into<String>,
        inputs: Vec<String>,
        output: impl Into<String>,
        notation: Notation,
    ) -> CoreResult<()> {
        let name = name.into();
        let output = output.into();
        validate_nonempty("Operation", &name)?;
        if self.ops.contains_key(&name) {
            return Err(CoreError::new(
                ErrorCategory::AlreadyDeclared,
                format!("Operation \"{name}\" is already declared in space \"{}\".", self.name),
            ));
        }
        for input_kind in &inputs {
            self.require_kind(input_kind, &format!("Operation \"{name}\" input"))?;
        }
        self.require_kind(&output, &format!("Operation \"{name}\" output"))?;
        if notation == Notation::Infix && inputs.len() != 2 {
            return Err(CoreError::new(
                ErrorCategory::WrongInputCount,
                format!(
                    "Infix operation \"{name}\" must take exactly 2 inputs, but declared {}.",
                    inputs.len()
                ),
            ));
        }
        if notation == Notation::Prefix && inputs.len() != 1 {
            return Err(CoreError::new(
                ErrorCategory::WrongInputCount,
                format!(
                    "Prefix operation \"{name}\" must take exactly 1 input, but declared {}.",
                    inputs.len()
                ),
            ));
        }
        self.ops.insert(name.clone(), Operation { name, inputs, output, notation });
        Ok(())
    }

    /// Look up a declared operation by name.
    pub fn op(&self, name: &str) -> Option<&Operation> {
        self.ops.get(name)
    }

    /// Declare an equality rule (`left = right`) with typed placeholder variables.
    pub fn add_rule(
        &mut self,
        name: impl Into<String>,
        vars: BTreeMap<String, String>,
        left: Expression,
        right: Expression,
    ) -> CoreResult<()> {
        let name = name.into();
        validate_nonempty("Rule", &name)?;
        if self.rules.contains_key(&name) {
            return Err(CoreError::new(
                ErrorCategory::AlreadyDeclared,
                format!("Rule \"{name}\" is already declared in space \"{}\".", self.name),
            ));
        }
        let kind = self.check_pair(&name, &vars, &left, &right)?;
        self.rules.insert(name.clone(), Rule { name, vars, left, right, kind });
        Ok(())
    }

    /// Look up a declared equality rule by name.
    pub fn rule(&self, name: &str) -> Option<&Rule> {
        self.rules.get(name)
    }

    /// Declare a distinctness rule (`left != right`) with typed placeholder variables.
    pub fn add_distinct(
        &mut self,
        name: impl Into<String>,
        vars: BTreeMap<String, String>,
        left: Expression,
        right: Expression,
    ) -> CoreResult<()> {
        let name = name.into();
        validate_nonempty("Distinctness rule", &name)?;
        if self.distinct_rules.contains_key(&name) {
            return Err(CoreError::new(
                ErrorCategory::AlreadyDeclared,
                format!(
                    "Distinctness rule \"{name}\" is already declared in space \"{}\".",
                    self.name
                ),
            ));
        }
        if left == right {
            return Err(CoreError::new(
                ErrorCategory::Mismatch,
                format!(
                    "Distinctness rule \"{name}\" cannot claim an expression is distinct from itself ({}).",
                    self.format_expr(&left)
                ),
            ));
        }
        let kind = self.check_pair(&name, &vars, &left, &right)?;
        self.distinct_rules.insert(name.clone(), DistinctRule { name, vars, left, right, kind });
        Ok(())
    }

    /// Look up a declared distinctness rule by name.
    pub fn distinct_rule(&self, name: &str) -> Option<&DistinctRule> {
        self.distinct_rules.get(name)
    }

    /// Declare a conditional rule (`if [conditions], then conclusion`) with typed
    /// placeholder variables.
    ///
    /// Example: addition cancellation declares `if [A + C = B + C], then A = B`.
    pub fn add_conditional_rule(
        &mut self,
        name: impl Into<String>,
        vars: BTreeMap<String, String>,
        conditions: Vec<Claim>,
        conclusion: Claim,
    ) -> CoreResult<()> {
        let name = name.into();
        validate_nonempty("Conditional rule", &name)?;
        if self.conditional_rules.contains_key(&name) {
            return Err(CoreError::new(
                ErrorCategory::AlreadyDeclared,
                format!(
                    "Conditional rule \"{name}\" is already declared in space \"{}\".",
                    self.name
                ),
            ));
        }
        if conditions.is_empty() {
            return Err(CoreError::new(
                ErrorCategory::WrongInputCount,
                format!(
                    "Conditional rule \"{name}\" must have at least one condition; use add_rule or add_distinct for unconditional rules."
                ),
            ));
        }
        for (vname, vkind) in &vars {
            validate_nonempty("Variable", vname)?;
            self.require_kind(vkind, &format!("Conditional rule \"{name}\" variable \"{vname}\""))?;
        }
        let mut condition_kinds = Vec::with_capacity(conditions.len());
        for cond in &conditions {
            let kind = self.check_claim(&name, &vars, cond)?;
            condition_kinds.push(kind);
        }
        let conclusion_kind = self.check_claim(&name, &vars, &conclusion)?;
        self.conditional_rules.insert(
            name.clone(),
            ConditionalRule {
                name,
                vars,
                conditions,
                condition_kinds,
                conclusion,
                conclusion_kind,
            },
        );
        Ok(())
    }

    /// Look up a declared conditional rule by name.
    pub fn conditional_rule(&self, name: &str) -> Option<&ConditionalRule> {
        self.conditional_rules.get(name)
    }

    fn check_claim(
        &self,
        rule_name: &str,
        vars: &BTreeMap<String, String>,
        claim: &Claim,
    ) -> CoreResult<String> {
        match claim {
            Claim::Equal { left, right } => self.check_pair(rule_name, vars, left, right),
            Claim::Distinct { left, right } => {
                if left == right {
                    return Err(CoreError::new(
                        ErrorCategory::Mismatch,
                        format!(
                            "Rule \"{rule_name}\" cannot claim an expression is distinct from itself ({}).",
                            self.format_expr(left)
                        ),
                    ));
                }
                self.check_pair(rule_name, vars, left, right)
            }
        }
    }

    fn check_pair(
        &self,
        rule_name: &str,
        vars: &BTreeMap<String, String>,
        left: &Expression,
        right: &Expression,
    ) -> CoreResult<String> {
        for (vname, vkind) in vars {
            validate_nonempty("Variable", vname)?;
            self.require_kind(vkind, &format!("Rule \"{rule_name}\" variable \"{vname}\""))?;
        }
        let left_kind = self.check_expr(left, vars)?;
        let right_kind = self.check_expr(right, vars)?;
        if left_kind != right_kind {
            return Err(CoreError::new(
                ErrorCategory::KindMismatch,
                format!(
                    "Rule \"{rule_name}\" connects different kinds: left side ({}) has kind \"{left_kind}\", right side ({}) has kind \"{right_kind}\".",
                    self.format_expr(left),
                    self.format_expr(right),
                ),
            ));
        }
        Ok(left_kind)
    }

    /// Check that `expr` is well-typed in this space under variable bindings `var_kinds`,
    /// returning its inferred kind.
    pub fn check_expr(
        &self,
        expr: &Expression,
        var_kinds: &BTreeMap<String, String>,
    ) -> CoreResult<String> {
        match expr {
            Expression::Symbol(name) => self.symbols.get(name).cloned().ok_or_else(|| {
                CoreError::new(
                    ErrorCategory::NotDeclared,
                    format!("Symbol \"{name}\" is not declared in space \"{}\".", self.name),
                )
            }),
            Expression::Variable(name) => {
                let kind = var_kinds.get(name).ok_or_else(|| {
                    CoreError::new(
                        ErrorCategory::NotDeclared,
                        format!("Variable \"{name}\" is not declared in this scope."),
                    )
                })?;
                self.require_kind(kind, &format!("Variable \"{name}\""))?;
                Ok(kind.clone())
            }
            Expression::Combine { op, args } => {
                let decl = self.ops.get(op).ok_or_else(|| {
                    CoreError::new(
                        ErrorCategory::NotDeclared,
                        format!("Operation \"{op}\" is not declared in space \"{}\".", self.name),
                    )
                })?;
                if args.len() != decl.inputs.len() {
                    return Err(CoreError::new(
                        ErrorCategory::WrongInputCount,
                        format!(
                            "Operation \"{op}\" expects {} input(s), but was given {}.",
                            decl.inputs.len(),
                            args.len()
                        ),
                    ));
                }
                for (pos, (arg, expected_kind)) in args.iter().zip(&decl.inputs).enumerate() {
                    let actual_kind = self.check_expr(arg, var_kinds)?;
                    if &actual_kind != expected_kind {
                        let human_pos = pos.saturating_add(1);
                        return Err(CoreError::new(
                            ErrorCategory::KindMismatch,
                            format!(
                                "Input {human_pos} of \"{op}\" expects kind \"{expected_kind}\", but ({}) has kind \"{actual_kind}\".",
                                self.format_expr(arg),
                            ),
                        ));
                    }
                }
                Ok(decl.output.clone())
            }
        }
    }

    /// Format an expression for humans using this space's declared notations and explicit parentheses
    /// so grouping is always unmistakable.
    pub fn format_expr(&self, expr: &Expression) -> String {
        match expr {
            Expression::Symbol(name) | Expression::Variable(name) => format_atom(name),
            Expression::Combine { op, args } => {
                let op_display = format_atom(op);
                let notation = self.ops.get(op).map_or(Notation::Call, |o| o.notation);
                match (notation, args.as_slice()) {
                    (Notation::Infix, [left, right]) => {
                        let l = self.format_grouped(left);
                        let r = self.format_grouped(right);
                        format!("{l} {op_display} {r}")
                    }
                    (Notation::Prefix, [inner]) => {
                        let x = self.format_grouped(inner);
                        format!("{op_display}{x}")
                    }
                    _ => {
                        let rendered: Vec<String> =
                            args.iter().map(|a| self.format_expr(a)).collect();
                        format!("{op_display}({})", rendered.join(", "))
                    }
                }
            }
        }
    }

    /// Format an expression for humans, wrapping compound expressions in parentheses
    /// so they stand out cleanly inside surrounding text or larger operations.
    pub fn format_grouped(&self, expr: &Expression) -> String {
        let s = self.format_expr(expr);
        if expr.is_compound() {
            format!("({s})")
        } else {
            s
        }
    }
}

fn format_atom(name: &str) -> String {
    let needs_quotes = name != name.trim()
        || name.chars().any(|c| c.is_control() || matches!(c, '"' | '(' | ')' | ','));
    if needs_quotes {
        format!("{name:?}")
    } else {
        name.to_string()
    }
}
