//! Plain-English errors for `pythagoras-core`.

use core::fmt;

/// A structured, human-readable error returned by `pythagoras-core`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoreError {
    /// Machine-readable category for programmatic handling.
    pub category: ErrorCategory,
    /// Optional 1-based outermost proof step number where the error occurred.
    pub step: Option<usize>,
    /// Full 1-based step path from outermost step to innermost subproof step
    /// (for example `[1, 3]` for step 3 inside outer contradiction step 1).
    pub step_path: Vec<usize>,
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
            step_path: Vec::new(),
            message: message.into(),
        }
    }

    /// Attach a 1-based proof step number to this error.
    pub fn at_step(mut self, step: usize) -> Self {
        self.step = Some(step);
        self.step_path = vec![step];
        self
    }

    /// Prepend an enclosing 1-based proof step number when propagating an error out
    /// of a nested contradiction subproof (preserving the inner step path).
    pub fn with_outer_step(mut self, outer: usize) -> Self {
        if self.step_path.is_empty() {
            if let Some(inner) = self.step {
                self.step_path.push(inner);
            }
        }
        self.step_path.insert(0, outer);
        self.step = Some(outer);
        self
    }
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.step_path.len() > 1 {
            let joined = self
                .step_path
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(".");
            write!(f, "Step {joined}: {}", self.message)
        } else {
            match self.step {
                Some(n) => write!(f, "Step {n}: {}", self.message),
                None => write!(f, "{}", self.message),
            }
        }
    }
}

impl std::error::Error for CoreError {}

/// Convenience result alias for `pythagoras-core`.
pub type CoreResult<T> = Result<T, CoreError>;
