//! `pythagoras-core` — Layer 0 zero-law algebraic floor for Project Pythagoras (`ptg`).
//!
//! - **Zero assumed laws:** neither associativity nor commutativity is built in.
//! - **Minimal logical floor:** Identity (`Same`, `Flip`, `Chain`, `Replace`, `ByRule`),
//!   Non-Contradiction (`Contradiction`), and explicit Tree Structure inspection
//!   (`SameStructure`, `DifferentStructure`).
//! - **Strictly float-free:** `#![forbid(unsafe_code)]`, zero external dependencies,
//!   and `f32`/`f64` banned at compile time.

pub mod error;
pub mod expr;
pub mod proof;
pub mod space;

pub use error::{CoreError, CoreResult, ErrorCategory};
pub use expr::{Expression, TreeStructure};
pub use proof::{
    verify_proof, verify_proof_with_external, Fact, ProofScript, Step, VerifiedProof, VerifiedStep,
};
pub use space::{Claim, Notation, Operation, Rule, Space};
