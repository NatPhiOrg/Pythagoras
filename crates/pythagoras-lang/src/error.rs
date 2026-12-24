//! Plain-English errors for `pythagoras-lang` (`.ptg`).

use core::fmt;

/// A structured, human-readable error returned when lexing, parsing, or running `.ptg`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LangError {
    /// Optional 1-based line number in the `.ptg` source file.
    pub line: Option<usize>,
    /// Plain-English explanation written for humans.
    pub message: String,
}

impl LangError {
    /// Construct a new error without a line number.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            line: None,
            message: message.into(),
        }
    }

    /// Construct a new error anchored to a 1-based source line.
    pub fn at(line: usize, message: impl Into<String>) -> Self {
        Self {
            line: Some(line),
            message: message.into(),
        }
    }
}

impl fmt::Display for LangError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(f, "Line {line}: {}", self.message),
            None => write!(f, "{}", self.message),
        }
    }
}

impl std::error::Error for LangError {}

/// Convenience result alias for `pythagoras-lang`.
pub type LangResult<T> = Result<T, LangError>;
