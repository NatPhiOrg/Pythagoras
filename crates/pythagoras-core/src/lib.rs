//! `pythagoras-core` — Layer 0 zero-law algebraic floor for Project Pythagoras (`ptg`).
//!
//! This crate implements the minimal logical and algebraic foundation described in
//! `README.md`:
//!
//! - **Zero assumed laws:** neither associativity nor commutativity is built in.
//!   Expressions preserve their exact grouping and argument order unless a [`Space`]
//!   explicitly declares rules equating them.
//! - **Minimal logical floor:** Identity (`Same`, `Flip`, `Chain`, `Replace`, `ByRule`),
//!   Non-Contradiction (`ByDistinct`, `Contradiction`), and explicit Tree Structure
//!   inspection (`SameStructure`, `DifferentStructure`).
//! - **Human-friendly everywhere:** plain-English names, unambiguous parenthesized
//!   formatting, and readable error messages.
//! - **Strictly float-free:** `#![forbid(unsafe_code)]`, zero external dependencies,
//!   and `f32`/`f64` banned at compile time.

pub mod error;
pub mod expr;
pub mod proof;
pub mod space;

pub use error::{CoreError, CoreResult, ErrorCategory};
pub use expr::{Expression, TreeStructure};
pub use proof::{verify_proof, Fact, ProofScript, Step, VerifiedProof, VerifiedStep};
pub use space::{Claim, ConditionalRule, DistinctRule, Notation, Operation, Rule, Space};
