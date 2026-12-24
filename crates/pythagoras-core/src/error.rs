//! Plain-English errors for `pythagoras-core`.

use core::fmt;

/// A structured, human-readable error returned by `pythagoras-core`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoreError {
    /// Machine-readable category for programmatic handling.
    pub category: ErrorCategory,
    /// Optional 1-based proof step number where the error occurred.
    pub step: Option<usize>,
    /// Plain-English explanation written for humans.
    pub message: String,
}

/// High-level error categories in Layer 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorCategory {
    /// A name, input count, binding, or declaration was invalid.
    InvalidInput,
    /// A kind, symbol, operation, rule, or variable was declared twice.
    AlreadyDeclared,
    /// A referenced kind, symbol, variable, operation, or rule does not exist.
    NotDeclared,
    /// An expression's kind did not match what an operation, rule, or step expected.
    KindMismatch,
    /// A proof step was invalid or did not match the required expressions.
    InvalidProof,
}

impl CoreError {
    /// Construct a new error with a plain-English message.
    pub fn new(category: ErrorCategory, message: impl Into<String>) -> Self {
        Self {
            category,
            step: None,
            message: message.into(),
        }
    }

    /// Attach a 1-based proof step number to this error.
    pub fn at_step(mut self, step: usize) -> Self {
        self.step = Some(step);
        self
    }
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.step {
            Some(n) => write!(f, "Step {n}: {}", self.message),
            None => write!(f, "{}", self.message),
        }
    }
}

impl std::error::Error for CoreError {}

/// Convenience result alias for `pythagoras-core`.
pub type CoreResult<T> = Result<T, CoreError>;
