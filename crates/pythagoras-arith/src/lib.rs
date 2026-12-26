//! `pythagoras-arith` — Layer 1 Grained Arithmetic for Project Pythagoras (`ptg`).
//!
//! - **Width-free whole numbers & bounded repetition:** [`Count`], [`SignedCount`], and [`repeat`].
//! - **Grains & base-unit resolution:** [`Unit`] and [`GrainTable`].
//! - **Amount · Difference · Direction:** [`Amount`], [`Difference`], and [`Direction`].
//! - **Exact measurement:** [`measure()`] and [`Measurement`].
//! - **Unreduced ratios & rational polynomials:** [`Ratio`], [`Denominator`], and [`MAX_RATIO_TERMS`].
//! - **Finite 2D algebraic extensions:** [`AlgebraicExt`].
//! - **Positive whole-number exponentiation:** [`pow`] and [`MAX_POW_BITS`].

pub mod error;
pub mod extension;
pub mod grain;
pub mod measure;
pub mod number;
pub mod pow;
pub mod quantity;
pub mod ratio;

pub use error::{ArithError, ArithErrorCategory, ArithResult};
pub use extension::AlgebraicExt;
pub use grain::{GrainTable, Unit};
pub use measure::{measure, Measurement};
pub use number::{repeat, Count, SignedCount};
pub use pow::MAX_POW_BITS;
pub use quantity::{Amount, Difference, Direction};
pub use ratio::{Denominator, Ratio, MAX_RATIO_TERMS};
