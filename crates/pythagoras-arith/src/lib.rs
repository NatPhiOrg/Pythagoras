//! `pythagoras-arith` — Layer 1 Grained Arithmetic for Project Pythagoras (`ptg`).
//!
//! - **Width-free whole numbers:** [`Count`] and [`SignedCount`].
//! - **Grains & base-unit resolution:** [`Unit`] and [`GrainTable`].
//! - **Amount · Difference · Direction:** [`Amount`], [`Difference`], and [`Direction`].
//! - **Measurement, unreduced ratios & repetition:** [`measure()`], [`Measurement`],
//!   [`Ratio`], and [`repeat`].

pub mod error;
pub mod extension;
pub mod grain;
pub mod measure;
pub mod number;
pub mod quantity;

pub use error::{ArithError, ArithErrorCategory, ArithResult};
pub use extension::AlgebraicExt;
pub use grain::{GrainTable, Unit};
pub use measure::{measure, repeat, Denominator, Measurement, Ratio, MAX_RATIO_TERMS};
pub use number::{Count, SignedCount, MAX_POW_BITS};
pub use quantity::{Amount, Difference, Direction};
