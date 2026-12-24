//! Plain-English errors for `pythagoras-arith` (Layer 1 grained arithmetic).

use core::fmt;

/// A structured, human-readable error returned by `pythagoras-arith`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArithError {
    /// Machine-readable category for programmatic handling.
    pub category: ArithErrorCategory,
    /// Plain-English explanation written for humans.
    pub message: String,
}

/// High-level error categories in Layer 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArithErrorCategory {
    /// An input name, number string, conversion factor, or multi-grain shape was invalid.
    InvalidInput,
    /// A unit name has not been declared in the active [`crate::GrainTable`].
    UnknownUnit,
    /// An operation required matching units, but received different ones.
    GrainMismatch,
    /// Attempted to measure or divide by zero.
    DivisionByZero,
    /// Attempted to divide by a non-zero algebraic element whose determinant is zero
    /// (for example `3*eps` when `eps^2 = 0`, or `1 + t` when `t^2 = 1`).
    NonInvertible,
    /// Applying a directed difference would push an [`crate::Amount`] below zero.
    NegativeAmount,
}

impl ArithError {
    /// Construct a new error with a plain-English message.
    pub fn new(category: ArithErrorCategory, message: impl Into<String>) -> Self {
        Self {
            category,
            message: message.into(),
        }
    }
}

impl fmt::Display for ArithError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for ArithError {}

/// Convenience result alias for `pythagoras-arith`.
pub type ArithResult<T> = Result<T, ArithError>;
