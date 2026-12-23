//! Width-free exact whole numbers (`Count` and `SignedCount`).
//!
//! Layer 1 arithmetic has no hidden 64-bit or 128-bit ceiling: both [`Count`]
//! (non-negative whole numbers) and [`SignedCount`] (signed whole numbers) grow
//! finitely to hold any exact whole-number result, with zero external crates
//! and zero floating-point arithmetic.
//!
//! Under the hood, every operation is built directly from positional base-2^64
//! chunks using plain schoolbook addition, subtraction, multiplication, binary
//! long division (`div_rem`), and Euclid's algorithm (`gcd`).

use core::cmp::Ordering;
use core::fmt;

use crate::error::{ArithError, ArithErrorCategory, ArithResult};

const LOW_MASK: u128 = 0xFFFF_FFFF_FFFF_FFFF;

#[inline]
fn low_u64(x: u128) -> u64 {
    u64::try_from(x & LOW_MASK).unwrap_or(0)
}

#[inline]
fn high_u64(x: u128) -> u64 {
    u64::try_from(x.wrapping_shr(64)).unwrap_or(0)
}

/// An exact, width-free non-negative whole number (`0, 1, 2, ...`).
///
/// Stored canonically with trailing zero chunks stripped, so zero is always
/// empty and structural equality matches numeric equality.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Count {
    /// Little-endian base-2^64 chunks (`limbs[0]` is least significant).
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

    /// Parse a non-negative base-10 whole number string (digits `0..=9` only;
    /// rejects signs, whitespace, and decimal fractions).
    pub fn parse_base10(text: &str) -> ArithResult<Self> {
        if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
            return Err(ArithError::new(
                ArithErrorCategory::ParseError,
                format!("Expected a non-negative whole number, but got \"{text}\"."),
            ));
        }
        let mut acc = Self::zero();
        let ten = Self::from(10u64);
        for b in text.bytes() {
            let digit = u64::from(b.saturating_sub(b'0'));
            acc = acc.mul(&ten).add(&Self::from(digit));
        }
        Ok(acc)
    }

    /// Returns `true` if this count is `0`.
    pub fn is_zero(&self) -> bool {
        self.limbs.is_empty()
    }

    /// Returns `true` if this count is `1`.
    pub fn is_one(&self) -> bool {
        self.limbs.as_slice() == [1]
    }

    /// Convert to `u64` if this count fits in `0..=u64::MAX`.
    pub fn to_u64(&self) -> Option<u64> {
        match self.limbs.as_slice() {
            [] => Some(0),
            [lo] => Some(*lo),
            _ => None,
        }
    }

    /// Convert to `u128` if this count fits in `0..=u128::MAX`.
    pub fn to_u128(&self) -> Option<u128> {
        match self.limbs.as_slice() {
            [] => Some(0),
            [lo] => Some(u128::from(*lo)),
            [lo, hi] => Some(u128::from(*lo) | u128::from(*hi).wrapping_shl(64)),
            _ => None,
        }
    }

    /// Number of significant binary bits (`0` for `0`).
    pub fn bit_len(&self) -> usize {
        let Some(&top) = self.limbs.last() else {
            return 0;
        };
        let top_bits = 64usize.saturating_sub(usize::try_from(top.leading_zeros()).unwrap_or(64));
        self.limbs.len().saturating_sub(1).saturating_mul(64).saturating_add(top_bits)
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

    /// Subtract `other` from `self`, requiring `self >= other`.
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

    /// Exact non-negative subtraction: returns `Some(self - other)` when `self >= other`,
    /// or `None` when `self < other`.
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
                let prod = a.saturating_mul(u128::from(b_raw));
                let total = prod.saturating_add(existing).saturating_add(carry);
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

    /// Exact division with remainder `(quotient, remainder)` satisfying
    /// `self = quotient * divisor + remainder` and `0 <= remainder < divisor`.
    pub fn div_rem(&self, divisor: &Self) -> ArithResult<(Self, Self)> {
        if divisor.is_zero() {
            return Err(ArithError::new(
                ArithErrorCategory::DivisionByZero,
                format!("Cannot divide {self} by zero."),
            ));
        }
        if self.is_zero() {
            return Ok((Self::zero(), Self::zero()));
        }
        match self.cmp(divisor) {
            Ordering::Less => return Ok((Self::zero(), self.clone())),
            Ordering::Equal => return Ok((Self::one(), Self::zero())),
            Ordering::Greater => {}
        }

        // Fast path: single-chunk divisor.
        if let [d_raw] = divisor.limbs.as_slice() {
            let d = u128::from(*d_raw);
            let mut q = vec![0u64; self.limbs.len()];
            let mut rem: u128 = 0;
            for i in (0..self.limbs.len()).rev() {
                let cur = rem.wrapping_shl(64) | u128::from(self.limbs.get(i).copied().unwrap_or(0));
                let qi = cur.checked_div(d).unwrap_or(0);
                rem = cur.checked_rem(d).unwrap_or(0);
                if let Some(slot) = q.get_mut(i) {
                    *slot = low_u64(qi);
                }
            }
            return Ok((Self::from_limbs(q), Self::from(low_u64(rem))));
        }

        // General path: exact binary long division (doubling, comparing, and subtracting).
        let mut q = vec![0u64; self.limbs.len()];
        let mut rem = Self::zero();
        let nbits = self.bit_len();
        for bit in (0..nbits).rev() {
            let word = bit.checked_div(64).unwrap_or(0);
            let shift = u32::try_from(bit.checked_rem(64).unwrap_or(0)).unwrap_or(0);
            let next_bit = self.limbs.get(word).copied().unwrap_or(0).wrapping_shr(shift) & 1;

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
        Ok((Self::from_limbs(q), rem))
    }

    /// Exact greatest common divisor computed by Euclid's algorithm.
    pub fn gcd(a: &Self, b: &Self) -> Self {
        let mut x = a.clone();
        let mut y = b.clone();
        while !y.is_zero() {
            let Ok((_, r)) = x.div_rem(&y) else {
                break;
            };
            x = y;
            y = r;
        }
        x
    }
}

impl Ord for Count {
    fn cmp(&self, other: &Self) -> Ordering {
        match self.limbs.len().cmp(&other.limbs.len()) {
            Ordering::Equal => {
                for (a, b) in self.limbs.iter().rev().zip(other.limbs.iter().rev()) {
                    match a.cmp(b) {
                        Ordering::Equal => continue,
                        ord => return ord,
                    }
                }
                Ordering::Equal
            }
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
        if n == 0 {
            return Self::zero();
        }
        let lo = low_u64(n);
        let hi = high_u64(n);
        if hi == 0 {
            Self { limbs: vec![lo] }
        } else {
            Self { limbs: vec![lo, hi] }
        }
    }
}

impl From<usize> for Count {
    fn from(n: usize) -> Self {
        let wide = u128::try_from(n).unwrap_or(0);
        Self::from(wide)
    }
}

impl fmt::Display for Count {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_zero() {
            return write!(f, "0");
        }
        if let Some(u) = self.to_u128() {
            return write!(f, "{u}");
        }
        // Print in base-10^18 chunks (whole numbers only, never decimal fractions).
        const CHUNK: u64 = 1_000_000_000_000_000_000;
        let divisor = Self::from(CHUNK);
        let mut cur = self.clone();
        let mut parts: Vec<u64> = Vec::new();
        while !cur.is_zero() {
            let Ok((q, r)) = cur.div_rem(&divisor) else {
                break;
            };
            parts.push(r.to_u64().unwrap_or(0));
            cur = q;
        }
        if let Some((&top, rest)) = parts.split_last() {
            write!(f, "{top}")?;
            for &chunk in rest.iter().rev() {
                write!(f, "{chunk:018}")?;
            }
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
        Self { negative: false, magnitude: Count::zero() }
    }

    /// One (`1`).
    pub fn one() -> Self {
        Self { negative: false, magnitude: Count::one() }
    }

    /// Construct from a sign flag and magnitude (canonicalizes zero automatically).
    pub fn from_parts(negative: bool, magnitude: Count) -> Self {
        if magnitude.is_zero() {
            Self::zero()
        } else {
            Self { negative, magnitude }
        }
    }

    /// Promote a non-negative [`Count`] into a [`SignedCount`].
    pub fn from_count(count: Count) -> Self {
        Self::from_parts(false, count)
    }

    /// Parse a signed base-10 whole number string (optional leading `+` or `-`,
    /// followed by digits `0..=9`; rejects decimal fractions).
    pub fn parse_base10(text: &str) -> ArithResult<Self> {
        let (neg, digits) = if let Some(rest) = text.strip_prefix('-') {
            (true, rest)
        } else if let Some(rest) = text.strip_prefix('+') {
            (false, rest)
        } else {
            (false, text)
        };
        let mag = Count::parse_base10(digits).map_err(|_| {
            ArithError::new(
                ArithErrorCategory::ParseError,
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

    /// Owned non-negative magnitude `|self|`.
    pub fn abs(&self) -> Count {
        self.magnitude.clone()
    }

    /// Convert to [`Count`] if this value is non-negative (`>= 0`).
    pub fn to_count(&self) -> Option<Count> {
        if self.negative {
            None
        } else {
            Some(self.magnitude.clone())
        }
    }

    /// Convert to `i128` if this value fits in `i128::MIN..=i128::MAX`.
    pub fn to_i128(&self) -> Option<i128> {
        let mag = self.magnitude.to_u128()?;
        let max_pos = i128::MAX.unsigned_abs();
        if !self.negative {
            if mag <= max_pos {
                Some(i128::from_le_bytes(mag.to_le_bytes()))
            } else {
                None
            }
        } else {
            let min_mag = i128::MIN.unsigned_abs();
            match mag.cmp(&min_mag) {
                Ordering::Less => Some(i128::from_le_bytes(mag.to_le_bytes()).wrapping_neg()),
                Ordering::Equal => Some(i128::MIN),
                Ordering::Greater => None,
            }
        }
    }

    /// Exact negation `-self`.
    pub fn negate(&self) -> Self {
        Self::from_parts(!self.negative, self.magnitude.clone())
    }

    /// Exact addition `self + other`.
    pub fn add(&self, other: &Self) -> Self {
        if self.is_zero() {
            return other.clone();
        }
        if other.is_zero() {
            return self.clone();
        }
        if self.negative == other.negative {
            Self::from_parts(self.negative, self.magnitude.add(&other.magnitude))
        } else {
            match self.magnitude.cmp(&other.magnitude) {
                Ordering::Equal => Self::zero(),
                Ordering::Greater => {
                    Self::from_parts(self.negative, self.magnitude.sub_unchecked_ge(&other.magnitude))
                }
                Ordering::Less => {
                    Self::from_parts(other.negative, other.magnitude.sub_unchecked_ge(&self.magnitude))
                }
            }
        }
    }

    /// Exact subtraction `self - other`.
    pub fn sub(&self, other: &Self) -> Self {
        self.add(&other.negate())
    }

    /// Exact multiplication `self * other`.
    pub fn mul(&self, other: &Self) -> Self {
        let prod = self.magnitude.mul(&other.magnitude);
        Self::from_parts(self.negative != other.negative, prod)
    }

    /// Exact Euclidean division by a positive [`Count`] `divisor`:
    /// returns `(steps, remainder)` such that `self = steps * divisor + remainder`
    /// and `0 <= remainder < divisor`.
    ///
    /// Example: `-47` divided by `10` returns `(-5, 3)`, since `(-5) * 10 + 3 = -47`.
    pub fn div_rem_euclid(&self, divisor: &Count) -> ArithResult<(Self, Count)> {
        if divisor.is_zero() {
            return Err(ArithError::new(
                ArithErrorCategory::DivisionByZero,
                format!("Cannot divide {self} by zero."),
            ));
        }
        let (q_mag, r_mag) = self.magnitude.div_rem(divisor)?;
        if !self.negative {
            Ok((Self::from_parts(false, q_mag), r_mag))
        } else if r_mag.is_zero() {
            Ok((Self::from_parts(true, q_mag), Count::zero()))
        } else {
            let q = Self::from_parts(true, q_mag.add(&Count::one()));
            let r = divisor.sub_unchecked_ge(&r_mag);
            Ok((q, r))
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
