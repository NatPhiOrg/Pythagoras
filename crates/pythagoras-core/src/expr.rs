//! Finite discrete expression trees (zero laws assumed).
//!
//! At Layer 0, an [`Expression`] remembers its exact grouping and argument order.
//! `(A then B) then C` and `A then (B then C)` always remain two distinct trees,
//! even if a [`crate::Space`] declares a rule equating their values.

use core::fmt;
use std::collections::BTreeMap;

/// Result of directly comparing how two expressions are constructed.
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
        Self::Combine {
            op: op.into(),
            args,
        }
    }

    /// Shorthand for applying a unary operation to one expression.
    pub fn unary(op: impl Into<String>, arg: Expression) -> Self {
        Self::Combine {
            op: op.into(),
            args: vec![arg],
        }
    }

    /// Shorthand for applying a binary operation to `(left, right)`.
    pub fn binary(op: impl Into<String>, left: Expression, right: Expression) -> Self {
        Self::Combine {
            op: op.into(),
            args: vec![left, right],
        }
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
