//! Declared algebraic spaces (Layer 0: zero laws assumed by default).
//!
//! A [`Space`] declares the kinds, symbols, operations, and rules of a
//! mathematical world. Nothing—not even associativity or commutativity—is
//! assumed unless explicitly declared.
//!
//! Every rule in a space has one uniform shape: an optional list of `if`
//! conditions (`conditions`, empty for unconditional laws) and one `then`
//! conclusion (`Claim::Equal` or `Claim::Distinct`).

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
    /// Unary prefix: `-(e2 · e1)`.
    Prefix,
}

/// A declared operation inside a [`Space`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Operation {
    /// Operation name (for example `"+"`, `"then"`, `"pair"`).
    pub name: String,
    /// Expected kind for each input position.
    pub inputs: Vec<String>,
    /// Kind of the resulting expression.
    pub output: String,
    /// Human-friendly display style.
    pub notation: Notation,
}

/// One equality (`left = right`) or distinctness (`left != right`) claim used in
/// a [`Rule`].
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

    /// Substitute variable bindings into both sides of this claim.
    pub fn substitute(&self, bindings: &BTreeMap<String, Expression>) -> Self {
        match self {
            Self::Equal { left, right } => Self::Equal {
                left: left.substitute(bindings),
                right: right.substitute(bindings),
            },
            Self::Distinct { left, right } => Self::Distinct {
                left: left.substitute(bindings),
                right: right.substitute(bindings),
            },
        }
    }

    /// Format this claim in plain English inside `space`.
    pub fn format_in(&self, space: &Space) -> String {
        match self {
            Self::Equal { left, right } => {
                format!("{} = {}", space.format_expr(left), space.format_expr(right))
            }
            Self::Distinct { left, right } => {
                format!(
                    "{} != {}",
                    space.format_expr(left),
                    space.format_expr(right)
                )
            }
        }
    }
}

/// An explicitly declared rule inside a [`Space`].
///
/// Covers all three forms with one structure:
/// - Unconditional equality (`conditions` empty, `conclusion` is `Equal`)
/// - Unconditional distinctness (`conditions` empty, `conclusion` is `Distinct`)
/// - Conditional `if ... then ...` rule (`conditions` non-empty)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    /// Human-readable rule name (for example `"order"`, `"cancel_add"`).
    pub name: String,
    /// Declared kind of every placeholder variable used in this rule.
    pub vars: BTreeMap<String, String>,
    /// Required "if" conditions (empty for unconditional rules).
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
}

fn validate_nonempty(what: &str, name: &str) -> CoreResult<()> {
    if name.trim().is_empty() {
        return Err(CoreError::new(
            ErrorCategory::InvalidInput,
            format!("{what} name cannot be empty."),
        ));
    }
    if name.chars().any(char::is_control) {
        return Err(CoreError::new(
            ErrorCategory::InvalidInput,
            format!("{what} name cannot contain control characters."),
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
        }
    }

    /// Create a new space inheriting all declarations from `self`.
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
                format!(
                    "Kind \"{kind}\" is already declared in space \"{}\".",
                    self.name
                ),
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
                format!(
                    "{context}: kind \"{kind}\" is not declared in space \"{}\".",
                    self.name
                ),
            ));
        }
        Ok(())
    }

    /// Declare a concrete symbol belonging to a declared kind.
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
                format!(
                    "Symbol \"{symbol}\" is already declared in space \"{}\".",
                    self.name
                ),
            ));
        }
        self.symbols.insert(symbol, kind);
        Ok(())
    }

    /// Returns `true` if a concrete symbol with `name` is declared in this space.
    pub fn has_symbol(&self, name: &str) -> bool {
        self.symbols.contains_key(name)
    }

    /// Look up the declared kind of a concrete symbol by name.
    pub fn symbol_kind(&self, name: &str) -> Option<&str> {
        self.symbols.get(name).map(String::as_str)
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
                format!(
                    "Operation \"{name}\" is already declared in space \"{}\".",
                    self.name
                ),
            ));
        }
        for input_kind in &inputs {
            self.require_kind(input_kind, &format!("Operation \"{name}\" input"))?;
        }
        self.require_kind(&output, &format!("Operation \"{name}\" output"))?;
        if notation == Notation::Infix && inputs.len() != 2 {
            return Err(CoreError::new(
                ErrorCategory::InvalidInput,
                format!(
                    "Infix operation \"{name}\" must take exactly 2 inputs, but declared {}.",
                    inputs.len()
                ),
            ));
        }
        if notation == Notation::Prefix && inputs.len() != 1 {
            return Err(CoreError::new(
                ErrorCategory::InvalidInput,
                format!(
                    "Prefix operation \"{name}\" must take exactly 1 input, but declared {}.",
                    inputs.len()
                ),
            ));
        }
        self.ops.insert(
            name.clone(),
            Operation {
                name,
                inputs,
                output,
                notation,
            },
        );
        Ok(())
    }

    /// Look up a declared operation by name.
    pub fn op(&self, name: &str) -> Option<&Operation> {
        self.ops.get(name)
    }

    /// Declare an unconditional equality rule (`left = right`).
    pub fn add_rule(
        &mut self,
        name: impl Into<String>,
        vars: BTreeMap<String, String>,
        left: Expression,
        right: Expression,
    ) -> CoreResult<()> {
        self.insert_rule(name.into(), vars, Vec::new(), Claim::equal(left, right))
    }

    /// Declare an unconditional distinctness rule (`left != right`).
    pub fn add_distinct(
        &mut self,
        name: impl Into<String>,
        vars: BTreeMap<String, String>,
        left: Expression,
        right: Expression,
    ) -> CoreResult<()> {
        self.insert_rule(name.into(), vars, Vec::new(), Claim::distinct(left, right))
    }

    /// Declare a conditional rule (`if [conditions], then conclusion`).
    ///
    /// Example: `if [A + C = B + C], then A = B`.
    pub fn add_if_then(
        &mut self,
        name: impl Into<String>,
        vars: BTreeMap<String, String>,
        conditions: Vec<Claim>,
        conclusion: Claim,
    ) -> CoreResult<()> {
        let name = name.into();
        if conditions.is_empty() {
            return Err(CoreError::new(
                ErrorCategory::InvalidInput,
                format!(
                    "Conditional rule \"{name}\" must have at least one condition; use add_rule or add_distinct for unconditional rules."
                ),
            ));
        }
        self.insert_rule(name, vars, conditions, conclusion)
    }

    fn insert_rule(
        &mut self,
        name: String,
        vars: BTreeMap<String, String>,
        conditions: Vec<Claim>,
        conclusion: Claim,
    ) -> CoreResult<()> {
        validate_nonempty("Rule", &name)?;
        if self.rules.contains_key(&name) {
            return Err(CoreError::new(
                ErrorCategory::AlreadyDeclared,
                format!(
                    "Rule \"{name}\" is already declared in space \"{}\".",
                    self.name
                ),
            ));
        }
        for (vname, vkind) in &vars {
            validate_nonempty("Variable", vname)?;
            if self.symbols.contains_key(vname) {
                return Err(CoreError::new(
                    ErrorCategory::AlreadyDeclared,
                    format!(
                        "Rule \"{name}\" variable \"{vname}\" cannot share a name with declared symbol \"{vname}\" in space \"{}\".",
                        self.name
                    ),
                ));
            }
            self.require_kind(vkind, &format!("Rule \"{name}\" variable \"{vname}\""))?;
        }
        let mut condition_kinds = Vec::with_capacity(conditions.len());
        for cond in &conditions {
            condition_kinds.push(self.check_claim(&name, &vars, cond)?);
        }
        let conclusion_kind = self.check_claim(&name, &vars, &conclusion)?;
        self.rules.insert(
            name.clone(),
            Rule {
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

    /// Look up any declared rule (equality, distinctness, or conditional) by name.
    pub fn rule(&self, name: &str) -> Option<&Rule> {
        self.rules.get(name)
    }

    fn check_claim(
        &self,
        rule_name: &str,
        vars: &BTreeMap<String, String>,
        claim: &Claim,
    ) -> CoreResult<String> {
        let (left, right, is_distinct) = match claim {
            Claim::Equal { left, right } => (left, right, false),
            Claim::Distinct { left, right } => (left, right, true),
        };
        if is_distinct && left == right {
            return Err(CoreError::new(
                ErrorCategory::InvalidInput,
                format!(
                    "Rule \"{rule_name}\" cannot claim an expression is distinct from itself ({}).",
                    self.format_expr(left)
                ),
            ));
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

    /// Check that `expr` is well-typed in this space under variable bindings `var_kinds`.
    pub fn check_expr(
        &self,
        expr: &Expression,
        var_kinds: &BTreeMap<String, String>,
    ) -> CoreResult<String> {
        match expr {
            Expression::Symbol(name) => self.symbols.get(name).cloned().ok_or_else(|| {
                CoreError::new(
                    ErrorCategory::NotDeclared,
                    format!(
                        "Symbol \"{name}\" is not declared in space \"{}\".",
                        self.name
                    ),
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
                        format!(
                            "Operation \"{op}\" is not declared in space \"{}\".",
                            self.name
                        ),
                    )
                })?;
                if args.len() != decl.inputs.len() {
                    return Err(CoreError::new(
                        ErrorCategory::InvalidInput,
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

    /// Format an expression for humans using declared notations and explicit parentheses.
    pub fn format_expr(&self, expr: &Expression) -> String {
        match expr {
            Expression::Symbol(name) | Expression::Variable(name) => self.format_symbol_name(name),
            Expression::Combine { op, args } => {
                let op_display = format_op_name(op);
                let notation = self.ops.get(op).map_or(Notation::Call, |o| o.notation);
                match (notation, args.as_slice()) {
                    (Notation::Infix, [left, right]) => {
                        format!(
                            "{} {op_display} {}",
                            self.format_grouped(left),
                            self.format_grouped(right),
                        )
                    }
                    (Notation::Prefix, [inner]) => {
                        if is_word_prefix(&op_display) {
                            format!("{op_display}({})", self.format_expr(inner))
                        } else {
                            format!("{op_display}{}", self.format_grouped(inner))
                        }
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

    /// Format an expression for humans, wrapping compound expressions in parentheses.
    pub fn format_grouped(&self, expr: &Expression) -> String {
        let s = self.format_expr(expr);
        if expr.is_compound() {
            format!("({s})")
        } else {
            s
        }
    }

    fn format_symbol_name(&self, name: &str) -> String {
        let clashes_with_prefix = self.ops.values().any(|decl| {
            decl.notation == Notation::Prefix
                && !decl.name.is_empty()
                && !is_word_prefix(&decl.name)
                && name.starts_with(&decl.name)
        });
        let needs_quotes = name.is_empty()
            || clashes_with_prefix
            || name.chars().any(|c| {
                c.is_whitespace()
                    || c.is_control()
                    || matches!(c, '"' | '(' | ')' | ',' | '=' | '!' | '+' | '-' | '*' | '/')
            });
        if needs_quotes {
            format!("{name:?}")
        } else {
            name.to_string()
        }
    }
}

fn is_word_prefix(op_display: &str) -> bool {
    op_display
        .chars()
        .last()
        .is_some_and(|c| c.is_alphanumeric() || c == '_')
}

fn format_op_name(name: &str) -> String {
    let needs_quotes = name != name.trim()
        || name
            .chars()
            .any(|c| c.is_control() || matches!(c, '"' | '(' | ')' | ','));
    if needs_quotes {
        format!("{name:?}")
    } else {
        name.to_string()
    }
}
