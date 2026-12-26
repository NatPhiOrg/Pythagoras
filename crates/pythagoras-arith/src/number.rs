//! Width-free exact whole numbers (`Count` and `SignedCount`).
//!
//! Built directly from positional base-2^64 chunks using plain schoolbook
//! addition, subtraction, multiplication, binary long division (`div_rem`),
//! and Euclid's algorithm (`gcd`). No fixed hardware bit ceiling, no floats,
//! and no decimal fractions.

use core::cmp::Ordering;
use core::fmt;

use crate::error::{ArithError, ArithErrorCategory, ArithResult};

/// Maximum bit length allowed for any integer count produced by exponentiation (`^`),
/// preventing runaway allocations (such as `2^1000000000`) while keeping exact results
/// up to ~19,700 decimal digits.
pub const MAX_POW_BITS: usize = 65_536;

/// Maximum pairwise term multiplications allowed in a single exponentiation (`^`) step,
/// preventing quadratic blowup on dense multi-grain sums such as `(1a + 1b + 1c + 1d)^100`.
pub(crate) const MAX_POW_TERM_OPS: usize = 2_000_000;

pub(crate) fn check_pow_term_ops(lhs_terms: usize, rhs_terms: usize) -> ArithResult<()> {
    if lhs_terms.saturating_mul(rhs_terms) > MAX_POW_TERM_OPS {
        return Err(ArithError::new(
            ArithErrorCategory::InvalidInput,
            format!(
                "Exponentiation exceeded the safety limit of {MAX_POW_TERM_OPS} term multiplications in one step."
            ),
        ));
    }
    Ok(())
}

pub(crate) fn pow_zero_error() -> ArithError {
    ArithError::new(
        ArithErrorCategory::InvalidInput,
        "Exponent must be at least 1 (raising to the 0th power is not permitted).",
    )
}

fn pow_bits_error() -> ArithError {
    ArithError::new(
        ArithErrorCategory::InvalidInput,
        format!("Exponentiation exceeded the safety limit of {MAX_POW_BITS} bits per integer."),
    )
}

pub(crate) fn check_pow_initial_bits(max_bits: usize, exp: u32) -> ArithResult<()> {
    if max_bits >= 2 {
        // Any integer with bit length `b >= 2` is at least `2^(b - 1)`, so raising it
        // to `exp` produces at least `(b - 1) * exp + 1` bits (exact for `2^65535` = 65,536).
        let lower_bound = max_bits
            .saturating_sub(1)
            .saturating_mul(usize::try_from(exp).unwrap_or(usize::MAX))
            .saturating_add(1);
        if lower_bound > MAX_POW_BITS {
            return Err(pow_bits_error());
        }
    }
    Ok(())
}

/// Shared exact positive whole-number exponentiation (`exp >= 1`) by repeated squaring.
///
/// - Rejects `exp == 0`.
/// - Returns `initial.clone()` untouched when `exp == 1` (preserving stored equality `p^1 == p`).
/// - Enforces `max_bits(out) <= MAX_POW_BITS` on every newly computed product after accumulation
///   and reduction, with an early pre-multiply guard to stop certain runaway allocations before
///   they happen.
pub(crate) fn pow_by_squaring<T: Clone>(
    initial: &T,
    exp: u32,
    strict_pre_lower_bound: bool,
    extra_law_bits: usize,
    max_bits: impl Fn(&T) -> usize,
    mut mul: impl FnMut(&T, &T) -> ArithResult<T>,
) -> ArithResult<T> {
    if exp == 0 {
        return Err(pow_zero_error());
    }
    if exp == 1 {
        return Ok(initial.clone());
    }
    let work_cap = MAX_POW_BITS.saturating_mul(2);
    let check_pre = |a: &T, b: &T| -> ArithResult<()> {
        let ab = max_bits(a);
        let bb = max_bits(b);
        if strict_pre_lower_bound && ab >= 2 && bb >= 2 {
            // For non-negative terms (no cancellation), a product of `ab`-bit and `bb`-bit
            // integers has at least `ab + bb - 1` bits.
            if ab.saturating_add(bb).saturating_sub(1) > MAX_POW_BITS {
                return Err(pow_bits_error());
            }
        }
        if ab.saturating_add(bb).saturating_add(extra_law_bits) > work_cap {
            return Err(pow_bits_error());
        }
        Ok(())
    };
    let check_post = |val: &T| -> ArithResult<()> {
        if max_bits(val) > MAX_POW_BITS {
            return Err(pow_bits_error());
        }
        Ok(())
    };

    let mut base = initial.clone();
    let mut acc: Option<T> = None;
    let mut e = exp;
    while e > 0 {
        if e & 1 == 1 {
            acc = Some(match acc {
                None => base.clone(),
                Some(prev) => {
                    check_pre(&prev, &base)?;
                    let prod = mul(&prev, &base)?;
                    check_post(&prod)?;
                    prod
                }
            });
        }
        e = e.wrapping_shr(1);
        if e > 0 {
            check_pre(&base, &base)?;
            let sq = mul(&base, &base)?;
            check_post(&sq)?;
            base = sq;
        }
    }
    Ok(acc.unwrap_or_else(|| initial.clone()))
}

#[inline]
fn low_u64(x: u128) -> u64 {
    let [b0, b1, b2, b3, b4, b5, b6, b7, ..] = x.to_le_bytes();
    u64::from_le_bytes([b0, b1, b2, b3, b4, b5, b6, b7])
}

#[inline]
fn high_u64(x: u128) -> u64 {
    let [.., b8, b9, b10, b11, b12, b13, b14, b15] = x.to_le_bytes();
    u64::from_le_bytes([b8, b9, b10, b11, b12, b13, b14, b15])
}

/// An exact, width-free non-negative whole number (`0, 1, 2, ...`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Count {
    /// Little-endian base-2^64 chunks, with trailing zero chunks always stripped.
    limbs: Vec<u64>,
}

impl Count {
    /// Zero (`0`).
    pub fn zero() -> Self {
        Self { limbs: Vec::new() }
    }

    /// One (`1`).
    pub fn one() -> Self {
        Self { limbs: vec![1] }
    }

    fn from_limbs(mut limbs: Vec<u64>) -> Self {
        while limbs.last() == Some(&0) {
            limbs.pop();
        }
        Self { limbs }
    }

    /// Parse a non-negative base-10 whole number (digits `0..=9` only; rejects decimal fractions).
    pub fn parse(text: &str) -> ArithResult<Self> {
        if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
            return Err(ArithError::new(
                ArithErrorCategory::InvalidInput,
                format!("Expected a non-negative whole number, but got \"{text}\"."),
            ));
        }
        let mut acc = Self::zero();
        // Process up to 19 base-10 digits per pass (10^19 < 2^64).
        for chunk in text.as_bytes().chunks(19) {
            let mut pow10: u64 = 1;
            let mut val: u64 = 0;
            for &b in chunk {
                pow10 = pow10.saturating_mul(10);
                val = val
                    .saturating_mul(10)
                    .saturating_add(u64::from(b.saturating_sub(b'0')));
            }
            acc.mul_add_u64(pow10, val);
        }
        Ok(acc)
    }

    fn mul_add_u64(&mut self, mul: u64, add: u64) {
        let mut carry = u128::from(add);
        let m = u128::from(mul);
        for slot in &mut self.limbs {
            let total = u128::from(*slot).saturating_mul(m).saturating_add(carry);
            *slot = low_u64(total);
            carry = u128::from(high_u64(total));
        }
        if carry != 0 {
            self.limbs.push(low_u64(carry));
        }
        while self.limbs.last() == Some(&0) {
            self.limbs.pop();
        }
    }

    /// Decrement `self` by `1` in place, returning `true` if `self` was positive
    /// (and `false` without changing `self` if it was already `0`).
    pub(crate) fn decrement_in_place(&mut self) -> bool {
        if self.limbs.is_empty() {
            return false;
        }
        for slot in &mut self.limbs {
            if *slot > 0 {
                *slot = slot.saturating_sub(1);
                break;
            }
            *slot = u64::MAX;
        }
        while self.limbs.last() == Some(&0) {
            self.limbs.pop();
        }
        true
    }

    /// Exact schoolbook base-2^64 long division by a non-zero `u64` divisor.
    fn div_rem_u64(&self, divisor: u64) -> (Self, u64) {
        let d = u128::from(divisor);
        let mut q = vec![0u64; self.limbs.len()];
        let mut rem: u128 = 0;
        for (i, &limb) in self.limbs.iter().enumerate().rev() {
            let cur = rem.wrapping_shl(64) | u128::from(limb);
            let digit = cur.checked_div(d).unwrap_or(0);
            rem = cur.checked_rem(d).unwrap_or(0);
            if let Some(slot) = q.get_mut(i) {
                *slot = low_u64(digit);
            }
        }
        (Self::from_limbs(q), low_u64(rem))
    }

    /// Returns `true` if this count is `0`.
    pub fn is_zero(&self) -> bool {
        self.limbs.is_empty()
    }

    /// Returns `true` if this count is `1`.
    pub fn is_one(&self) -> bool {
        self.limbs.as_slice() == [1]
    }

    /// Convert to `usize` directly in O(1) when this count fits in a platform index.
    pub fn to_usize(&self) -> Option<usize> {
        match self.limbs.as_slice() {
            [] => Some(0),
            [n] => usize::try_from(*n).ok(),
            _ => None,
        }
    }

    /// Convert to `u32` directly in O(1) when this count fits in 32 bits.
    pub fn to_u32(&self) -> Option<u32> {
        match self.limbs.as_slice() {
            [] => Some(0),
            [n] => u32::try_from(*n).ok(),
            _ => None,
        }
    }

    /// Number of significant binary bits in this count (`0` for `0`, `1` for `1`, `2` for `2` or `3`, …).
    pub fn bit_len(&self) -> usize {
        let Some(&top) = self.limbs.last() else {
            return 0;
        };
        let top_bits = 64usize.saturating_sub(usize::try_from(top.leading_zeros()).unwrap_or(64));
        self.limbs
            .len()
            .saturating_sub(1)
            .saturating_mul(64)
            .saturating_add(top_bits)
    }

    /// Exact addition `self + other`.
    pub fn add(&self, other: &Self) -> Self {
        let max_len = self.limbs.len().max(other.limbs.len());
        let mut out = Vec::with_capacity(max_len.saturating_add(1));
        let mut carry: u128 = 0;
        for i in 0..max_len {
            let a = u128::from(self.limbs.get(i).copied().unwrap_or(0));
            let b = u128::from(other.limbs.get(i).copied().unwrap_or(0));
            let sum = a.saturating_add(b).saturating_add(carry);
            out.push(low_u64(sum));
            carry = u128::from(high_u64(sum));
        }
        if carry != 0 {
            out.push(low_u64(carry));
        }
        Self::from_limbs(out)
    }

    fn sub_unchecked_ge(&self, other: &Self) -> Self {
        let mut out = Vec::with_capacity(self.limbs.len());
        let mut borrow: u128 = 0;
        let base: u128 = 1u128.wrapping_shl(64);
        for (i, &a_raw) in self.limbs.iter().enumerate() {
            let a = u128::from(a_raw);
            let b = u128::from(other.limbs.get(i).copied().unwrap_or(0)).saturating_add(borrow);
            if a >= b {
                out.push(low_u64(a.saturating_sub(b)));
                borrow = 0;
            } else {
                out.push(low_u64(base.saturating_add(a).saturating_sub(b)));
                borrow = 1;
            }
        }
        Self::from_limbs(out)
    }

    /// Returns `Some(self - other)` when `self >= other`, or `None` when `self < other`.
    pub fn checked_sub(&self, other: &Self) -> Option<Self> {
        if self >= other {
            Some(self.sub_unchecked_ge(other))
        } else {
            None
        }
    }

    /// Exact directed difference `self - other` as a [`SignedCount`] (never clamps to zero).
    pub fn difference(&self, other: &Self) -> SignedCount {
        match self.cmp(other) {
            Ordering::Equal => SignedCount::zero(),
            Ordering::Greater => SignedCount::from_parts(false, self.sub_unchecked_ge(other)),
            Ordering::Less => SignedCount::from_parts(true, other.sub_unchecked_ge(self)),
        }
    }

    /// Exact schoolbook multiplication `self * other`.
    pub fn mul(&self, other: &Self) -> Self {
        if self.is_zero() || other.is_zero() {
            return Self::zero();
        }
        let mut out = vec![0u64; self.limbs.len().saturating_add(other.limbs.len())];
        for (i, &a_raw) in self.limbs.iter().enumerate() {
            let a = u128::from(a_raw);
            let mut carry: u128 = 0;
            for (j, &b_raw) in other.limbs.iter().enumerate() {
                let k = i.saturating_add(j);
                let existing = u128::from(out.get(k).copied().unwrap_or(0));
                let total = a
                    .saturating_mul(u128::from(b_raw))
                    .saturating_add(existing)
                    .saturating_add(carry);
                if let Some(slot) = out.get_mut(k) {
                    *slot = low_u64(total);
                }
                carry = u128::from(high_u64(total));
            }
            let mut k = i.saturating_add(other.limbs.len());
            while carry != 0 {
                let existing = u128::from(out.get(k).copied().unwrap_or(0));
                let total = existing.saturating_add(carry);
                if let Some(slot) = out.get_mut(k) {
                    *slot = low_u64(total);
                } else {
                    out.push(low_u64(total));
                }
                carry = u128::from(high_u64(total));
                k = k.saturating_add(1);
            }
        }
        Self::from_limbs(out)
    }

    /// Exact exponentiation `self^exp` by repeated squaring.
    pub fn pow(&self, mut exp: u32) -> Self {
        let mut base = self.clone();
        let mut acc = Self::one();
        while exp > 0 {
            if exp & 1 == 1 {
                acc = acc.mul(&base);
            }
            exp = exp.wrapping_shr(1);
            if exp > 0 {
                base = base.mul(&base);
            }
        }
        acc
    }

    /// Exact division with remainder `(quotient, remainder)` via binary long division,
    /// satisfying `self = quotient * divisor + remainder` and `0 <= remainder < divisor`.
    pub fn div_rem(&self, divisor: &Self) -> ArithResult<(Self, Self)> {
        if divisor.is_zero() {
            return Err(ArithError::new(
                ArithErrorCategory::DivisionByZero,
                format!("Cannot divide {self} by zero."),
            ));
        }
        Ok(self.div_rem_nonzero(divisor))
    }

    /// Total binary long division when the caller has already established `divisor > 0`.
    pub(crate) fn div_rem_nonzero(&self, divisor: &Self) -> (Self, Self) {
        if divisor.is_one() {
            return (self.clone(), Self::zero());
        }
        if self < divisor {
            return (Self::zero(), self.clone());
        }
        let mut q = vec![0u64; self.limbs.len()];
        let mut rem = Self::zero();
        for bit in (0..self.bit_len()).rev() {
            let word = bit.checked_div(64).unwrap_or(0);
            let shift = u32::try_from(bit.checked_rem(64).unwrap_or(0)).unwrap_or(0);
            let next_bit = self
                .limbs
                .get(word)
                .copied()
                .unwrap_or(0)
                .wrapping_shr(shift)
                & 1;

            // rem = rem * 2 + next_bit
            let mut carry = next_bit;
            for slot in &mut rem.limbs {
                let next_carry = slot.wrapping_shr(63);
                *slot = slot.wrapping_shl(1) | carry;
                carry = next_carry;
            }
            if carry != 0 {
                rem.limbs.push(carry);
            }

            if rem >= *divisor {
                rem = rem.sub_unchecked_ge(divisor);
                if let Some(slot) = q.get_mut(word) {
                    *slot |= 1u64.wrapping_shl(shift);
                }
            }
        }
        (Self::from_limbs(q), rem)
    }

    /// Exact greatest common divisor computed by Euclid's algorithm.
    pub fn gcd(a: &Self, b: &Self) -> Self {
        if a.is_one() || b.is_one() {
            return Self::one();
        }
        let mut x = a.clone();
        let mut y = b.clone();
        while !y.is_zero() {
            if y.is_one() {
                return Self::one();
            }
            let (_, r) = x.div_rem_nonzero(&y);
            x = y;
            y = r;
        }
        x
    }

    /// Exact least common multiple of two counts (`0` if either input is `0`).
    pub fn lcm(a: &Self, b: &Self) -> Self {
        if a.is_zero() || b.is_zero() {
            return Self::zero();
        }
        let g = Self::gcd(a, b);
        a.div_rem_nonzero(&g).0.mul(b)
    }
}

impl Ord for Count {
    fn cmp(&self, other: &Self) -> Ordering {
        match self.limbs.len().cmp(&other.limbs.len()) {
            Ordering::Equal => self.limbs.iter().rev().cmp(other.limbs.iter().rev()),
            ord => ord,
        }
    }
}

impl PartialOrd for Count {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl From<u64> for Count {
    fn from(n: u64) -> Self {
        if n == 0 {
            Self::zero()
        } else {
            Self { limbs: vec![n] }
        }
    }
}

impl From<u128> for Count {
    fn from(n: u128) -> Self {
        Self::from_limbs(vec![low_u64(n), high_u64(n)])
    }
}

impl From<usize> for Count {
    fn from(n: usize) -> Self {
        Self::from(u128::try_from(n).unwrap_or(0))
    }
}

impl fmt::Display for Count {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_zero() {
            return write!(f, "0");
        }
        const CHUNK_BASE: u64 = 10_000_000_000_000_000_000; // 10^19 < 2^64
        let mut cur = self.clone();
        let mut chunks: Vec<u64> = Vec::new();
        while !cur.is_zero() {
            let (q, r) = cur.div_rem_u64(CHUNK_BASE);
            chunks.push(r);
            cur = q;
        }
        let mut iter = chunks.iter().rev();
        if let Some(&first) = iter.next() {
            write!(f, "{first}")?;
        }
        for &chunk in iter {
            write!(f, "{chunk:019}")?;
        }
        Ok(())
    }
}

/// An exact, width-free signed whole number (`..., -2, -1, 0, 1, 2, ...`).
///
/// Zero is always stored canonically with `negative = false` (no `-0`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct SignedCount {
    negative: bool,
    magnitude: Count,
}

impl SignedCount {
    /// Zero (`0`).
    pub fn zero() -> Self {
        Self {
            negative: false,
            magnitude: Count::zero(),
        }
    }

    /// One (`1`).
    pub fn one() -> Self {
        Self {
            negative: false,
            magnitude: Count::one(),
        }
    }

    /// Construct from a sign flag and magnitude (canonicalizes zero automatically).
    pub fn from_parts(negative: bool, magnitude: Count) -> Self {
        if magnitude.is_zero() {
            Self::zero()
        } else {
            Self {
                negative,
                magnitude,
            }
        }
    }

    /// Promote a non-negative [`Count`] into a [`SignedCount`].
    pub fn from_count(count: Count) -> Self {
        Self::from_parts(false, count)
    }

    /// Parse a signed base-10 whole number (optional `+` or `-`, digits `0..=9` only).
    pub fn parse(text: &str) -> ArithResult<Self> {
        let (neg, digits) = if let Some(rest) = text.strip_prefix('-') {
            (true, rest)
        } else if let Some(rest) = text.strip_prefix('+') {
            (false, rest)
        } else {
            (false, text)
        };
        let mag = Count::parse(digits).map_err(|_| {
            ArithError::new(
                ArithErrorCategory::InvalidInput,
                format!("Expected a signed whole number, but got \"{text}\"."),
            )
        })?;
        Ok(Self::from_parts(neg, mag))
    }

    /// Returns `true` if this integer is `0`.
    pub fn is_zero(&self) -> bool {
        self.magnitude.is_zero()
    }

    /// Returns `true` if this integer is strictly greater than `0`.
    pub fn is_positive(&self) -> bool {
        !self.negative && !self.magnitude.is_zero()
    }

    /// Returns `true` if this integer is strictly less than `0`.
    pub fn is_negative(&self) -> bool {
        self.negative && !self.magnitude.is_zero()
    }

    /// Non-negative magnitude `|self|`.
    pub fn magnitude(&self) -> &Count {
        &self.magnitude
    }

    /// Convert to [`Count`] if this value is non-negative (`>= 0`).
    pub fn to_count(&self) -> Option<Count> {
        if self.negative {
            None
        } else {
            Some(self.magnitude.clone())
        }
    }

    /// Exact negation `-self`.
    pub fn negate(&self) -> Self {
        Self::from_parts(!self.negative, self.magnitude.clone())
    }

    /// Exact addition `self + other`.
    pub fn add(&self, other: &Self) -> Self {
        if self.negative == other.negative {
            Self::from_parts(self.negative, self.magnitude.add(&other.magnitude))
        } else {
            match self.magnitude.cmp(&other.magnitude) {
                Ordering::Equal => Self::zero(),
                Ordering::Greater => Self::from_parts(
                    self.negative,
                    self.magnitude.sub_unchecked_ge(&other.magnitude),
                ),
                Ordering::Less => Self::from_parts(
                    other.negative,
                    other.magnitude.sub_unchecked_ge(&self.magnitude),
                ),
            }
        }
    }

    /// Exact subtraction `self - other`.
    pub fn sub(&self, other: &Self) -> Self {
        self.add(&other.negate())
    }

    /// Exact multiplication `self * other`.
    pub fn mul(&self, other: &Self) -> Self {
        Self::from_parts(
            self.negative != other.negative,
            self.magnitude.mul(&other.magnitude),
        )
    }

    /// Number of significant binary bits in the magnitude of this signed count.
    pub fn bit_len(&self) -> usize {
        self.magnitude.bit_len()
    }

    /// Exact Euclidean division by a positive [`Count`] `divisor`:
    /// returns `(steps, remainder)` with `self = steps * divisor + remainder`
    /// and `0 <= remainder < divisor`.
    pub fn div_rem_euclid(&self, divisor: &Count) -> ArithResult<(Self, Count)> {
        let (q_mag, r_mag) = self.magnitude.div_rem(divisor)?;
        if !self.negative {
            Ok((Self::from_parts(false, q_mag), r_mag))
        } else if r_mag.is_zero() {
            Ok((Self::from_parts(true, q_mag), Count::zero()))
        } else {
            Ok((
                Self::from_parts(true, q_mag.add(&Count::one())),
                divisor.sub_unchecked_ge(&r_mag),
            ))
        }
    }
}

impl Ord for SignedCount {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self.is_negative(), other.is_negative()) {
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            (false, false) => self.magnitude.cmp(&other.magnitude),
            (true, true) => other.magnitude.cmp(&self.magnitude),
        }
    }
}

impl PartialOrd for SignedCount {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl From<Count> for SignedCount {
    fn from(c: Count) -> Self {
        Self::from_count(c)
    }
}

impl From<i64> for SignedCount {
    fn from(n: i64) -> Self {
        Self::from_parts(n < 0, Count::from(n.unsigned_abs()))
    }
}

impl From<i128> for SignedCount {
    fn from(n: i128) -> Self {
        Self::from_parts(n < 0, Count::from(n.unsigned_abs()))
    }
}

impl From<u64> for SignedCount {
    fn from(n: u64) -> Self {
        Self::from_count(Count::from(n))
    }
}

impl fmt::Display for SignedCount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_negative() {
            write!(f, "-{}", self.magnitude)
        } else {
            write!(f, "{}", self.magnitude)
        }
    }
}
