//! `pythagoras-arith` — Layer 1 Grained Arithmetic for Project Pythagoras (`ptg`).
//!
//! Built directly above the zero-law algebraic floor (`pythagoras-core`), this
//! crate provides exact, float-free, width-free discrete arithmetic:
//!
//! - **Width-free whole numbers:** [`Count`] (non-negative) and [`SignedCount`]
//!   (signed), with exact base-10 whole-number parsing and display.
//! - **Grains & base-unit resolution:** [`Unit`], [`RateUnit`], and [`GrainTable`]
//!   resolving convertible unit families down to their finest shared base grain.
//! - **Amount · Difference · Direction:** strictly non-negative multi-grain
//!   [`Amount`]s, lossless signed [`Difference`]s, and three-way [`Direction`].
//! - **Exact measurement, unreduced ratios & bounded repetition:** Euclidean
//!   [`measure_amount`] / [`measure_difference`], resolution-preserving unreduced
//!   [`Ratio`]s (with opt-in [`Ratio::simplify`]), and finite [`repeat`].
//! - **Explicit Layer 0 bridge:** [`grained_arithmetic_space`] declares the
//!   practical default arithmetic laws inside `pythagoras-core`.

pub mod error;
pub mod grain;
pub mod measure;
pub mod number;
pub mod quantity;
pub mod space;

pub use error::{ArithError, ArithErrorCategory, ArithResult};
pub use grain::{GrainTable, RateUnit, Unit};
pub use measure::{measure_amount, measure_difference, repeat, Measurement, Ratio};
pub use number::{Count, SignedCount};
pub use quantity::{Amount, Difference, Direction};
pub use space::grained_arithmetic_space;
