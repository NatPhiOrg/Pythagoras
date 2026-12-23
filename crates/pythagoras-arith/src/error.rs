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
    /// A grain or unit name was empty or contained unsupported characters.
    InvalidName,
    /// A grain or derived unit was declared twice in the same [`crate::GrainTable`].
    AlreadyDeclared,
    /// A referenced unit has not been declared in the active [`crate::GrainTable`].
    NotDeclared,
    /// A unit conversion factor was zero or invalid.
    InvalidConversion,
    /// An operation required matching grains/units, but received different ones.
    GrainMismatch,
    /// An operation required a single-grain quantity, but received a multi-grain sum.
    NotSingleGrain,
    /// Attempted to measure or divide by zero.
    DivisionByZero,
    /// Applying a directed difference would push an [`crate::Amount`] below zero.
    NegativeAmount,
    /// A base-10 whole number or unit expression could not be parsed.
    ParseError,
    /// A unit exponent exceeded the supported integer range.
    ExponentOverflow,
}

impl ArithError {
    /// Construct a new error with a plain-English message.
    pub fn new(category: ArithErrorCategory, message: impl Into<String>) -> Self {
        Self { category, message: message.into() }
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
