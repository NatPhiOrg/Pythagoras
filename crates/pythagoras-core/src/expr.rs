//! Finite discrete expression trees (zero laws assumed).
//!
//! At Layer 0, an [`Expression`] remembers its exact grouping and argument order.
//! `(A then B) then C` and `A then (B then C)` are two distinct trees unless a
//! [`crate::Space`] explicitly declares a grouping rule equating them.

use core::fmt;
use std::collections::{BTreeMap, BTreeSet};

/// Result of directly comparing how two expressions are constructed.
///
/// Tree structure depends only on the shape, operation names, grouping, argument
/// order, and leaves of the two expressions—never on algebraic rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TreeStructure {
    /// Both expressions have the exact same tree shape, operation names, and leaves.
    Same,
    /// The two expressions differ in shape, grouping, argument order, operations, or leaves.
    Different,
}

/// A finite discrete expression in a declared algebraic space.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Expression {
    /// A concrete named constant or grain symbol (for example `0`, `1`, `a`, `e1`).
    Symbol(String),
    /// A placeholder variable used inside general rules and proofs (for example `A`, `B`, `X`).
    Variable(String),
    /// Applying a named operation to an ordered list of finite sub-expressions.
    Combine {
        /// The declared name of the operation (for example `"+"`, `"then"`, `"pair"`).
        op: String,
        /// Ordered input expressions (grouping and order are preserved exactly).
        args: Vec<Expression>,
    },
}

impl Expression {
    /// Create a concrete symbol expression.
    pub fn symbol(name: impl Into<String>) -> Self {
        Self::Symbol(name.into())
    }

    /// Create a placeholder variable expression.
    pub fn var(name: impl Into<String>) -> Self {
        Self::Variable(name.into())
    }

    /// Apply an operation to an ordered list of arguments.
    pub fn combine(op: impl Into<String>, args: Vec<Expression>) -> Self {
        Self::Combine { op: op.into(), args }
    }

    /// Shorthand for applying a unary operation to one expression.
    pub fn unary(op: impl Into<String>, arg: Expression) -> Self {
        Self::Combine { op: op.into(), args: vec![arg] }
    }

    /// Shorthand for applying a binary operation to `(left, right)`.
    pub fn binary(op: impl Into<String>, left: Expression, right: Expression) -> Self {
        Self::Combine { op: op.into(), args: vec![left, right] }
    }

    /// Returns `true` if this expression is a compound operation call.
    pub fn is_compound(&self) -> bool {
        matches!(self, Self::Combine { .. })
    }

    /// Compare the exact tree structure of two expressions without using any algebraic rules.
    pub fn compare_structure(&self, other: &Self) -> TreeStructure {
        if self == other {
            TreeStructure::Same
        } else {
            TreeStructure::Different
        }
    }

    /// Collect all placeholder variable names occurring anywhere in this expression.
    pub fn variables(&self) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        self.collect_vars(&mut out);
        out
    }

    fn collect_vars(&self, out: &mut BTreeSet<String>) {
        match self {
            Self::Symbol(_) => {}
            Self::Variable(name) => {
                out.insert(name.clone());
            }
            Self::Combine { args, .. } => {
                for arg in args {
                    arg.collect_vars(out);
                }
            }
        }
    }

    /// Simultaneously replace every variable found in `bindings` with its mapped expression.
    pub fn substitute(&self, bindings: &BTreeMap<String, Expression>) -> Self {
        match self {
            Self::Symbol(_) => self.clone(),
            Self::Variable(name) => bindings.get(name).cloned().unwrap_or_else(|| self.clone()),
            Self::Combine { op, args } => Self::Combine {
                op: op.clone(),
                args: args.iter().map(|a| a.substitute(bindings)).collect(),
            },
        }
    }
}

impl fmt::Display for Expression {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Symbol(name) | Self::Variable(name) => write!(f, "{name}"),
            Self::Combine { op, args } => {
                write!(f, "{op}(")?;
                for (idx, arg) in args.iter().enumerate() {
                    if idx > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{arg}")?;
                }
                write!(f, ")")
            }
        }
    }
}
