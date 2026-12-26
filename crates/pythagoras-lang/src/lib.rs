//! `pythagoras-lang` — Layer 2 human-readable language (`.ptg`) for Project Pythagoras.
//!
//! Connects Layer 0 (`pythagoras-core`) zero-law algebraic proofs and Layer 1
//! (`pythagoras-arith`) exact grained arithmetic under one clean, float-free syntax.

pub mod ast;
pub mod builtin_spaces;
pub mod error;
pub mod eval;
mod eval_ops;
pub mod format;
pub mod lexer;
pub mod parser;
pub mod proof_bridge;

pub use builtin_spaces::{grained_arithmetic_space, recorded_zero_arithmetic_space};
pub use error::{LangError, LangResult};
pub use eval::{eval_program, run_source, RunReport, Session, Value};
pub use format::{compact_source, compact_source_with_conflicts, expand_source};
pub use parser::parse;
pub use proof_bridge::{ArithMode, ArithmeticWitness, CheckedProof};
