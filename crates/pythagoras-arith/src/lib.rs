//! `pythagoras-arith` — Layer 1 Grained Arithmetic for Project Pythagoras (`ptg`).
//!
//! - **Width-free whole numbers:** [`Count`] and [`SignedCount`].
//! - **Grains & base-unit resolution:** [`Unit`] and [`GrainTable`].
//! - **Amount · Difference · Direction:** [`Amount`], [`Difference`], and [`Direction`].
//! - **Measurement, unreduced ratios & repetition:** [`measure()`], [`Measurement`],
//!   [`Ratio`], and [`repeat`].
//! - **Explicit Layer 0 bridge:** [`grained_arithmetic_space`].

pub mod error;
pub mod extension;
pub mod grain;
pub mod measure;
pub mod number;
pub mod quantity;
pub mod space;

pub use error::{ArithError, ArithErrorCategory, ArithResult};
pub use extension::AlgebraicExt;
pub use grain::{GrainTable, Unit};
pub use measure::{measure, repeat, Measurement, Ratio};
pub use number::{Count, SignedCount};
pub use quantity::{Amount, Difference, Direction};
pub use space::grained_arithmetic_space;
