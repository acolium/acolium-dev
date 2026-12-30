//! Arbitrary-precision integers as a sign and a magnitude of 64-bit limbs, least significant first.
//! A magnitude has no high zero limbs, and zero is never negative, so equal values have equal
//! representations. These functions implement the operations of ECMA-262's BigInt type on values
//! that the VM has already checked.

use core::cmp::Ordering;

use crate::string::JsStr;
use crate::vm::{Exn, VmResult};

/// Is told of the steps of an operation that takes more time than its operands are long, and ends
/// it with an error.
pub(crate) type Meter<'a> = &'a mut dyn FnMut(usize) -> VmResult<()>;

/// For what is known to be short.
pub(crate) fn unmetered(_: usize) -> VmResult<()> {
    Ok(())
}

/// A product with more steps than this is metered.
const LONG_WORK: usize = 1 << 14;

/// The work on BigInts with more limbs than this is counted.
const LONG_BIGINT_LIMBS: usize = 128;

/// A BigInt value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BigNum {
    pub negative: bool,
    pub limbs: Vec<u64>,
}

impl BigNum {
    pub fn zero() -> Self {
        Self {
            negative: false,
            limbs: Vec::new(),
        }
    }

    fn from_parts(negative: bool, mut limbs: Vec<u64>) -> Self {
        trim(&mut limbs);
        let negative = negative && !limbs.is_empty();
        Self { negative, limbs }
    }

    pub fn from_u64(value: u64) -> Self {
        Self::from_parts(false, vec![value])
    }

    /// The BigInt of an integral finite number. `None` for a fraction, NaN or an infinity.
    pub fn from_f64(value: f64) -> Option<Self> {
        if !value.is_finite() || value.trunc() != value {
            return None;
        }
        let negative = value < 0.0;
        let magnitude = value.abs();
        if magnitude < 1.0 {
            return Some(Self::zero());
        }
        let bits = magnitude.to_bits();
        let exponent = ((bits >> 52) & 0x7ff) as i64 - 1075;
        let mantissa = (bits & ((1 << 52) - 1)) | (1 << 52);
        let base = Self::from_u64(mantissa);
        let shifted = if exponent >= 0 {
            base.shl(exponent as u64)
        } else {
            base.shr_magnitude((-exponent) as u64)
        };
        Some(Self::from_parts(negative, shifted.limbs))
    }

    pub fn is_zero(&self) -> bool {
        self.limbs.is_empty()
    }

    /// The bit length of the magnitude.
    pub fn bit_length(&self) -> u64 {
        match self.limbs.last() {
            None => 0,
            Some(&top) => (self.limbs.len() as u64 - 1) * 64 + u64::from(64 - top.leading_zeros()),
        }
    }

    /// The nearest number, ties to even, with overflow to an infinity.
    pub fn to_f64(&self) -> f64 {
        let length = self.bit_length();
        if length <= 64 {
            return signed(self.negative, self.low_word() as f64);
        }
        // The top 54 bits decide the rounding, and any lower set bit makes the value above a tie.
        let shift = length - 54;
        let top_bits = self.shr_magnitude(shift).low_word();
        let sticky = self.low_bits_nonzero(shift);
        let mut mantissa = top_bits >> 1;
        let round_bit = top_bits & 1 == 1;
        if round_bit && (sticky || mantissa & 1 == 1) {
            mantissa += 1;
        }
        let value = (mantissa as f64) * 2f64.powi(shift as i32 + 1);
        signed(self.negative, value)
    }

    /// The low 64 bits of the magnitude.
    fn low_word(&self) -> u64 {
        self.limbs.first().copied().unwrap_or(0)
    }

    fn low_bits_nonzero(&self, bits: u64) -> bool {
        let whole = (bits / 64) as usize;
        let part = bits % 64;
        if self.limbs[..whole.min(self.limbs.len())]
            .iter()
            .any(|&limb| limb != 0)
        {
            return true;
        }
        part > 0
            && self
                .limbs
                .get(whole)
                .is_some_and(|&limb| limb & ((1u64 << part) - 1) != 0)
    }

    pub fn negate(&self) -> Self {
        Self::from_parts(!self.negative, self.limbs.clone())
    }

    pub fn add(&self, other: &Self) -> Self {
        if self.negative == other.negative {
            return Self::from_parts(self.negative, add_magnitudes(&self.limbs, &other.limbs));
        }
        match cmp_magnitudes(&self.limbs, &other.limbs) {
            Ordering::Less => {
                Self::from_parts(other.negative, sub_magnitudes(&other.limbs, &self.limbs))
            }
            _ => Self::from_parts(self.negative, sub_magnitudes(&self.limbs, &other.limbs)),
        }
    }

    pub fn sub(&self, other: &Self) -> Self {
        self.add(&other.negate())
    }

    pub fn mul(&self, other: &Self, meter: Meter<'_>) -> VmResult<Self> {
        let mut limbs = Vec::new();
        mul_into(&self.limbs, &other.limbs, &mut limbs, meter)?;
        Ok(Self::from_parts(self.negative != other.negative, limbs))
    }

    /// Division truncating toward zero, and the remainder with the dividend's sign. `None` when the
    /// divisor is zero.
    pub fn divrem(&self, other: &Self, meter: Meter<'_>) -> VmResult<Option<(Self, Self)>> {
        if other.is_zero() {
            return Ok(None);
        }
        let (quotient, remainder) = divrem_magnitudes(&self.limbs, &other.limbs, meter)?;
        Ok(Some((
            Self::from_parts(self.negative != other.negative, quotient),
            Self::from_parts(self.negative, remainder),
        )))
    }

    /// The power with a non-negative exponent, by repeated squaring.
    pub fn pow(&self, exponent: u64, meter: Meter<'_>) -> VmResult<Self> {
        let mut result = Self::from_u64(1);
        let mut base = self.clone();
        let mut remaining = exponent;
        while remaining > 0 {
            if remaining & 1 == 1 {
                result = result.mul(&base, meter)?;
            }
            remaining >>= 1;
            if remaining > 0 {
                base = base.mul(&base, meter)?;
            }
        }
        Ok(result)
    }

    /// The value times 2^bits.
    pub fn shl(&self, bits: u64) -> Self {
        if self.is_zero() {
            return self.clone();
        }
        let whole = (bits / 64) as usize;
        let part = (bits % 64) as u32;
        let mut limbs = Vec::with_capacity(whole + self.limbs.len() + 1);
        limbs.resize(whole, 0u64);
        let mut carry = 0u64;
        for &limb in &self.limbs {
            if part == 0 {
                limbs.push(limb);
            } else {
                limbs.push((limb << part) | carry);
                carry = limb >> (64 - part);
            }
        }
        if carry != 0 {
            limbs.push(carry);
        }
        Self::from_parts(self.negative, limbs)
    }

    /// The magnitude shifted right, dropping the bits below. The sign is kept only for the caller.
    fn shr_magnitude(&self, bits: u64) -> Self {
        let whole = (bits / 64) as usize;
        if whole >= self.limbs.len() {
            return Self::zero();
        }
        let part = (bits % 64) as u32;
        let source = &self.limbs[whole..];
        let mut limbs = Vec::with_capacity(source.len());
        for index in 0..source.len() {
            let low = source[index] >> part;
            let high = if part == 0 {
                0
            } else {
                source.get(index + 1).map_or(0, |&next| next << (64 - part))
            };
            limbs.push(low | high);
        }
        Self::from_parts(false, limbs)
    }

    /// Right shift that rounds toward negative infinity, as the `>>` operator does.
    pub fn shr(&self, bits: u64) -> Self {
        if !self.negative {
            return self.shr_magnitude(bits);
        }
        // For a negative value, floor(-m / 2^k) is -(((m - 1) >> k) + 1).
        let magnitude = Self::from_parts(false, self.limbs.clone());
        let minus_one = magnitude.sub(&Self::from_u64(1));
        let shifted = minus_one.shr_magnitude(bits).add(&Self::from_u64(1));
        shifted.negate()
    }

    /// The two's-complement limbs of the value, `width` of them, with the sign in the top bit.
    fn twos_complement(&self, width: usize) -> Vec<u64> {
        let mut limbs = self.limbs.clone();
        limbs.resize(width, 0);
        if self.negative {
            complement(&mut limbs);
        }
        limbs
    }

    /// The value from `width` two's-complement limbs.
    fn from_twos_complement(mut limbs: Vec<u64>) -> Self {
        let negative = limbs.last().is_some_and(|&top| top >> 63 != 0);
        if negative {
            complement(&mut limbs);
        }
        Self::from_parts(negative, limbs)
    }

    fn bitwise(&self, other: &Self, op: impl Fn(u64, u64) -> u64) -> Self {
        let width = self.limbs.len().max(other.limbs.len()) + 1;
        let left = self.twos_complement(width);
        let right = other.twos_complement(width);
        let limbs = left.iter().zip(&right).map(|(&x, &y)| op(x, y)).collect();
        Self::from_twos_complement(limbs)
    }

    pub fn bit_and(&self, other: &Self) -> Self {
        self.bitwise(other, |x, y| x & y)
    }

    pub fn bit_or(&self, other: &Self) -> Self {
        self.bitwise(other, |x, y| x | y)
    }

    pub fn bit_xor(&self, other: &Self) -> Self {
        self.bitwise(other, |x, y| x ^ y)
    }

    /// `~x`, which is `-x - 1`.
    pub fn bit_not(&self) -> Self {
        self.negate().sub(&Self::from_u64(1))
    }

    /// The value modulo 2^bits, in the range [0, 2^bits).
    pub fn as_uint_n(&self, bits: u64) -> Self {
        if bits == 0 {
            return Self::zero();
        }
        let width = (bits.div_ceil(64)) as usize;
        let mut limbs = self.twos_complement(width.max(self.limbs.len() + 1));
        limbs.truncate(width);
        let extra = (width as u64 * 64) - bits;
        if extra > 0 {
            if let Some(top) = limbs.last_mut() {
                *top &= u64::MAX >> extra;
            }
        }
        Self::from_parts(false, limbs)
    }

    /// The value modulo 2^bits, in the range [-2^(bits-1), 2^(bits-1)).
    pub fn as_int_n(&self, bits: u64) -> Self {
        if bits == 0 {
            return Self::zero();
        }
        let unsigned = self.as_uint_n(bits);
        let half = Self::from_u64(1).shl(bits - 1);
        if unsigned.compare(&half) != Ordering::Less {
            unsigned.sub(&Self::from_u64(1).shl(bits))
        } else {
            unsigned
        }
    }

    /// The digits of the value in `radix`, lower case, with a leading minus for a negative value.
    pub fn to_string_radix(&self, radix: u32, meter: Meter<'_>) -> VmResult<String> {
        if self.is_zero() {
            return Ok("0".to_string());
        }
        // The largest power of the radix that fits a limb, so each division removes that many digits.
        let (chunk, digits_per_chunk) = chunk_of(radix);
        let divisor = Divisor::new(chunk);
        let mut parts = Vec::new();
        let mut magnitude = self.limbs.clone();
        while !magnitude.is_empty() {
            meter(magnitude.len())?;
            parts.push(divisor.divide(&mut magnitude));
            trim(&mut magnitude);
        }
        let mut text = String::new();
        if self.negative {
            text.push('-');
        }
        for (index, &part) in parts.iter().rev().enumerate() {
            let digits = to_radix_digits(part, radix);
            if index > 0 {
                for _ in digits.len()..digits_per_chunk {
                    text.push('0');
                }
            }
            text.push_str(&digits);
        }
        Ok(text)
    }

    /// The value of `digits` in `radix`, with no sign and no prefix. `None` when a digit is not in
    /// the radix or there are no digits.
    pub fn parse_digits(digits: &str, radix: u32, meter: Meter<'_>) -> VmResult<Option<Self>> {
        if digits.is_empty() {
            return Ok(None);
        }
        let (_, digits_per_chunk) = chunk_of(radix);
        let mut limbs = Vec::new();
        let (mut chunk, mut scale, mut count) = (0u64, 1u64, 0);
        for character in digits.chars() {
            let Some(digit) = character.to_digit(radix) else {
                return Ok(None);
            };
            chunk = chunk * u64::from(radix) + u64::from(digit);
            scale *= u64::from(radix);
            count += 1;
            if count == digits_per_chunk {
                meter(limbs.len())?;
                mul_add_small(&mut limbs, scale, chunk);
                (chunk, scale, count) = (0, 1, 0);
            }
        }
        if count > 0 {
            mul_add_small(&mut limbs, scale, chunk);
        }
        Ok(Some(Self::from_parts(false, limbs)))
    }

    /// The total order of two values.
    pub fn compare(&self, other: &Self) -> Ordering {
        match (self.negative, other.negative) {
            (false, true) => Ordering::Greater,
            (true, false) => Ordering::Less,
            (false, false) => cmp_magnitudes(&self.limbs, &other.limbs),
            (true, true) => cmp_magnitudes(&other.limbs, &self.limbs),
        }
    }

    /// The order of a BigInt against a number. `None` when the number is NaN.
    pub fn compare_f64(&self, number: f64) -> Option<Ordering> {
        if number.is_nan() {
            return None;
        }
        if number == f64::INFINITY {
            return Some(Ordering::Less);
        }
        if number == f64::NEG_INFINITY {
            return Some(Ordering::Greater);
        }
        let floor = number.floor();
        let whole = Self::from_f64(floor).unwrap_or_else(Self::zero);
        Some(match self.compare(&whole) {
            Ordering::Equal if floor != number => Ordering::Less,
            order => order,
        })
    }
}

fn signed(negative: bool, value: f64) -> f64 {
    if negative { -value } else { value }
}

fn trim(limbs: &mut Vec<u64>) {
    while limbs.last() == Some(&0) {
        limbs.pop();
    }
}

fn cmp_magnitudes(left: &[u64], right: &[u64]) -> Ordering {
    if left.len() != right.len() {
        return left.len().cmp(&right.len());
    }
    for (x, y) in left.iter().rev().zip(right.iter().rev()) {
        if x != y {
            return x.cmp(y);
        }
    }
    Ordering::Equal
}

/// Negates a two's-complement value.
fn complement(limbs: &mut [u64]) {
    let mut carry = true;
    for limb in limbs {
        (*limb, carry) = (!*limb).overflowing_add(u64::from(carry));
    }
}

/// The largest power of `radix` that fits a limb, and its exponent.
fn chunk_of(radix: u32) -> (u64, usize) {
    let mut chunk = u64::from(radix);
    let mut digits = 1;
    while let Some(next) = chunk.checked_mul(u64::from(radix)) {
        chunk = next;
        digits += 1;
    }
    (chunk, digits)
}

fn add_magnitudes(left: &[u64], right: &[u64]) -> Vec<u64> {
    let mut result = Vec::new();
    add_into(left, right, &mut result);
    result
}

/// `left + right`, in place of what `result` holds.
fn add_into(left: &[u64], right: &[u64], result: &mut Vec<u64>) {
    let (long, short) = if left.len() < right.len() {
        (right, left)
    } else {
        (left, right)
    };
    result.clear();
    result.reserve(long.len() + 1);
    let (low, high) = long.split_at(short.len());
    let mut carry = false;
    result.extend(low.iter().zip(short).map(|(&x, &y)| {
        let (sum, first) = x.overflowing_add(y);
        let (sum, second) = sum.overflowing_add(u64::from(carry));
        carry = first | second;
        sum
    }));
    result.extend(high.iter().map(|&x| {
        let (sum, over) = x.overflowing_add(u64::from(carry));
        carry = over;
        sum
    }));
    if carry {
        result.push(1);
    }
}

/// `left - right` for a left magnitude that is at least the right one.
fn sub_magnitudes(left: &[u64], right: &[u64]) -> Vec<u64> {
    let mut result = Vec::new();
    sub_into(left, right, &mut result);
    result
}

/// As [`sub_magnitudes`], in place of what `result` holds.
fn sub_into(left: &[u64], right: &[u64], result: &mut Vec<u64>) {
    result.clear();
    result.reserve(left.len());
    let (low, high) = left.split_at(right.len().min(left.len()));
    let mut borrow = false;
    result.extend(low.iter().zip(right).map(|(&x, &y)| {
        let (rest, first) = x.overflowing_sub(y);
        let (rest, second) = rest.overflowing_sub(u64::from(borrow));
        borrow = first | second;
        rest
    }));
    result.extend(high.iter().map(|&x| {
        let (rest, under) = x.overflowing_sub(u64::from(borrow));
        borrow = under;
        rest
    }));
    trim(result);
}

/// `left * right`, in place of what `result` holds.
fn mul_into(left: &[u64], right: &[u64], result: &mut Vec<u64>, meter: Meter<'_>) -> VmResult<()> {
    // The inner loop is the longer one.
    let (long, short) = if left.len() < right.len() {
        (right, left)
    } else {
        (left, right)
    };
    let count = long.len() + short.len();
    result.clear();
    result.try_reserve(count).map_err(|_| Exn::OUT_OF_MEMORY)?;
    result.resize(count, 0);
    for (place, &x) in short.iter().enumerate() {
        meter(long.len())?;
        let (cells, rest) = result[place..].split_at_mut(long.len());
        let mut carry = 0u64;
        for (cell, &y) in cells.iter_mut().zip(long) {
            let product = u128::from(x) * u128::from(y) + u128::from(*cell) + u128::from(carry);
            *cell = product as u64;
            carry = (product >> 64) as u64;
        }
        rest[0] = carry;
    }
    trim(result);
    Ok(())
}

/// `value * multiplier + addend` for a magnitude.
fn mul_add_small(value: &mut Vec<u64>, multiplier: u64, addend: u64) {
    let mut carry = addend;
    for limb in value.iter_mut() {
        let product = u128::from(*limb) * u128::from(multiplier) + u128::from(carry);
        *limb = product as u64;
        carry = (product >> 64) as u64;
    }
    if carry != 0 {
        value.push(carry);
    }
}

/// A divisor of one limb whose reciprocal is known, so that a division is two multiplications.
/// The method is the one of N. Möller and T. Granlund, "Improved division by invariant integers"
/// (IEEE Transactions on Computers, 2011).
#[derive(Clone, Copy)]
struct Divisor {
    /// The divisor, shifted left until its top bit is set.
    normal: u64,
    shift: u32,
    /// (2^128 - 1) / `normal` - 2^64.
    reciprocal: u64,
}

impl Divisor {
    /// `divisor` is not zero.
    fn new(divisor: u64) -> Self {
        let shift = divisor.leading_zeros();
        let normal = divisor << shift;
        Self {
            normal,
            shift,
            reciprocal: (u128::MAX / u128::from(normal)) as u64,
        }
    }

    /// The quotient and the remainder of `high * 2^64 + low` by `normal`. `high` is below it.
    #[inline]
    fn step(self, high: u64, low: u64) -> (u64, u64) {
        let product = u128::from(self.reciprocal) * u128::from(high)
            + ((u128::from(high) << 64) | u128::from(low));
        let mut quotient = ((product >> 64) as u64).wrapping_add(1);
        let mut rest = low.wrapping_sub(quotient.wrapping_mul(self.normal));
        if rest > product as u64 {
            quotient = quotient.wrapping_sub(1);
            rest = rest.wrapping_add(self.normal);
        }
        if rest >= self.normal {
            quotient = quotient.wrapping_add(1);
            rest -= self.normal;
        }
        (quotient, rest)
    }

    /// Divides `value` and returns the remainder. The quotient may end in a zero limb.
    fn divide(self, value: &mut [u64]) -> u64 {
        // The part that the shift moves out of a limb belongs to the one above.
        let carried = |limb: u64| (limb >> 1) >> (63 - self.shift);
        let mut rest = value.last().map_or(0, |&top| carried(top));
        for index in (0..value.len()).rev() {
            let below = if index == 0 { 0 } else { value[index - 1] };
            let low = (value[index] << self.shift) | carried(below);
            (value[index], rest) = self.step(rest, low);
        }
        rest >> self.shift
    }

    /// The remainder of `value`.
    fn remainder(self, value: &[u64]) -> u64 {
        let carried = |limb: u64| (limb >> 1) >> (63 - self.shift);
        let mut rest = value.last().map_or(0, |&top| carried(top));
        for (index, &limb) in value.iter().enumerate().rev() {
            let below = if index == 0 { 0 } else { value[index - 1] };
            rest = self.step(rest, (limb << self.shift) | carried(below)).1;
        }
        rest >> self.shift
    }
}

/// The quotient and remainder of magnitudes (Knuth's algorithm D, on 64-bit limbs). The divisor is
/// not zero.
fn divrem_magnitudes(
    dividend: &[u64],
    divisor: &[u64],
    meter: Meter<'_>,
) -> VmResult<(Vec<u64>, Vec<u64>)> {
    if cmp_magnitudes(dividend, divisor) == Ordering::Less {
        return Ok((Vec::new(), dividend.to_vec()));
    }
    if let &[divisor] = divisor {
        let mut quotient = dividend.to_vec();
        let mut rest = vec![Divisor::new(divisor).divide(&mut quotient)];
        trim(&mut quotient);
        trim(&mut rest);
        return Ok((quotient, rest));
    }
    // Normalize so that the divisor's top limb has its high bit set.
    let shift = divisor.last().map_or(0, |top| top.leading_zeros());
    let normal_divisor = BigNum::from_parts(false, divisor.to_vec())
        .shl(u64::from(shift))
        .limbs;
    let mut rest = BigNum::from_parts(false, dividend.to_vec())
        .shl(u64::from(shift))
        .limbs;
    let n = normal_divisor.len();
    rest.resize(dividend.len() + 1, 0);
    let m = rest.len() - n - 1;
    let mut quotient = vec![0u64; m + 1];
    let top = Divisor::new(normal_divisor[n - 1]);
    let second = u128::from(normal_divisor[n - 2]);
    for j in (0..=m).rev() {
        meter(n)?;
        let (high, low, next) = (rest[j + n], rest[j + n - 1], rest[j + n - 2]);
        // The estimate from the top limbs, which is at most two too large. It never needs more
        // than one limb: equal top limbs give the largest.
        let (mut digit, mut left) = if high >= top.normal {
            let (left, over) = low.overflowing_add(top.normal);
            (u64::MAX, (!over).then_some(left))
        } else {
            let (digit, left) = top.step(high, low);
            (digit, Some(left))
        };
        while let Some(part) = left {
            if u128::from(digit) * second <= (u128::from(part) << 64) | u128::from(next) {
                break;
            }
            digit -= 1;
            left = part.checked_add(top.normal);
        }
        // Multiply and subtract.
        let (cells, above) = rest[j..].split_at_mut(n);
        let mut carry = 0u64;
        for (cell, &limb) in cells.iter_mut().zip(&normal_divisor) {
            let product = u128::from(digit) * u128::from(limb) + u128::from(carry);
            let (difference, under) = cell.overflowing_sub(product as u64);
            *cell = difference;
            carry = (product >> 64) as u64 + u64::from(under);
        }
        let (difference, under) = above[0].overflowing_sub(carry);
        above[0] = difference;
        if under {
            // The estimate was one too large: add the divisor back.
            digit -= 1;
            let mut carry = 0u64;
            for (cell, &limb) in cells.iter_mut().zip(&normal_divisor) {
                let sum = u128::from(*cell) + u128::from(limb) + u128::from(carry);
                *cell = sum as u64;
                carry = (sum >> 64) as u64;
            }
            above[0] = above[0].wrapping_add(carry);
        }
        quotient[j] = digit;
    }
    trim(&mut quotient);
    rest.truncate(n);
    let remainder = BigNum::from_parts(false, rest)
        .shr_magnitude(u64::from(shift))
        .limbs;
    Ok((quotient, remainder))
}

/// The digits of one limb in `radix`, without leading zeros (and "0" for zero).
fn to_radix_digits(mut value: u64, radix: u32) -> String {
    if value == 0 {
        return "0".to_string();
    }
    let mut digits = Vec::new();
    while value > 0 {
        digits
            .push(core::char::from_digit((value % u64::from(radix)) as u32, radix).unwrap_or('0'));
        value /= u64::from(radix);
    }
    digits.iter().rev().collect()
}

/// The most limbs of a literal that are known when its code is made.
const MOST_LITERAL_LIMBS: usize = 32;

/// What a string constant holds for a BigInt literal, given the text of its token: a zero and the
/// limbs in units of 16 bits, or the digits for a very long one, whose conversion takes long, and
/// in the rare case that all these units are below 256, which is another kind of string.
pub(crate) fn literal_units(digits: &str) -> Vec<u16> {
    // 19 digits and a third make up a limb.
    let number = (digits.len() <= 19 * MOST_LITERAL_LIMBS)
        .then(|| {
            BigNum::parse_digits(digits, 10, &mut unmetered)
                .ok()
                .flatten()
        })
        .flatten();
    let Some(number) = number else {
        return digits.encode_utf16().collect();
    };
    let limbs = number.limbs.iter();
    let units = limbs.flat_map(|limb| [0, 16, 32, 48].map(|shift| (limb >> shift) as u16));
    let units: Vec<u16> = core::iter::once(0).chain(units).collect();
    if units.iter().all(|&unit| unit < 256) {
        return digits.encode_utf16().collect();
    }
    units
}

impl crate::vm::Vm {
    /// A BigInt value holding `number`. Its limbs are stored as the object's elements.
    pub(crate) fn bigint_value(&mut self, number: &BigNum) -> VmResult<crate::value::Value> {
        self.bigint_of_limbs(number.negative, &number.limbs)
    }

    /// The BigInt of a literal from the string with its [`literal_units`].
    pub(crate) fn bigint_of_literal(
        &mut self,
        literal: crate::value::Value,
    ) -> VmResult<crate::value::Value> {
        let mut limbs = [0; MOST_LITERAL_LIMBS];
        let text = literal.as_string().map(|text| self.heap.flat(text));
        if let Some(Ok(JsStr::Utf16(units))) = text {
            if let Some((0, units)) = units.split_first() {
                let count = units.len() / 4;
                for (limb, units) in limbs.iter_mut().zip(units.chunks_exact(4)) {
                    *limb = units
                        .iter()
                        .rev()
                        .fold(0, |limb, &unit| limb << 16 | u64::from(unit));
                }
                return self.bigint_of_limbs(false, limbs.get(..count).unwrap_or_default());
            }
        }
        // The digits, of a very long literal or of one whose limbs would not make such a string.
        let digits = self.coerce_js_string(literal)?;
        let number = parse_bigint_text(&digits, &mut self.meter())?;
        let number = number.unwrap_or_else(BigNum::zero);
        self.bigint_value(&number)
    }

    /// The BigInt with these limbs, the last of which is not zero.
    fn bigint_of_limbs(&mut self, negative: bool, limbs: &[u64]) -> VmResult<crate::value::Value> {
        // At most 64 bits, so there is no i128 that this does not fit.
        if limbs.len() <= 1 {
            let magnitude = i128::from(limbs.first().copied().unwrap_or(0));
            return self.bigint_from_i128(if negative { -magnitude } else { magnitude });
        }
        let object = self.heap.alloc_bigint(negative, limbs)?;
        Ok(crate::value::Value::bigint(object))
    }

    /// A BigInt value holding `number`.
    pub(crate) fn bigint_from_i128(&mut self, number: i128) -> VmResult<crate::value::Value> {
        use crate::value::{SmallBigInt, Value};
        if let Some(small) = i64::try_from(number).ok().and_then(SmallBigInt::new) {
            return Ok(Value::small_bigint(small));
        }
        let magnitude = number.unsigned_abs();
        let limbs = [magnitude as u64, (magnitude >> 64) as u64];
        let count = if limbs[1] == 0 { 1 } else { 2 };
        let object = self.heap.alloc_bigint(number < 0, &limbs[..count])?;
        Ok(Value::bigint(object))
    }

    /// The value of a BigInt whose magnitude is below 2^126, and `None` for a larger one.
    #[inline]
    pub(crate) fn bigint_i128(&self, value: crate::value::Value) -> VmResult<Option<i128>> {
        if let Some(small) = value.as_small_bigint() {
            return Ok(Some(i128::from(small)));
        }
        match value.bigint_object() {
            Some(object) => Ok(self.heap.bigint_i128(object)?),
            None => Err(crate::vm::Exn(&crate::vm::Failure::Internal(
                "bigint operand",
            ))),
        }
    }

    /// The number a BigInt value holds. `value` must be a BigInt.
    pub(crate) fn read_bigint(&self, value: crate::value::Value) -> VmResult<BigNum> {
        if let Some(small) = value.as_small_bigint() {
            let magnitude = BigNum::from_u64(small.unsigned_abs());
            return Ok(if small < 0 {
                magnitude.negate()
            } else {
                magnitude
            });
        }
        let object = value
            .bigint_object()
            .ok_or(crate::vm::Exn(&crate::vm::Failure::Internal(
                "bigint operand",
            )))?;
        let (negative, limbs) = self.heap.bigint_limbs(object)?;
        Ok(BigNum {
            negative,
            limbs: limbs.to_vec(),
        })
    }

    /// The sign and the limbs of a BigInt, for which a small one borrows `small`.
    fn bigint_parts<'a>(
        &'a self,
        value: crate::value::Value,
        small: &'a mut [u64; 1],
    ) -> VmResult<(bool, &'a [u64])> {
        if let Some(number) = value.as_small_bigint() {
            small[0] = number.unsigned_abs();
            return Ok((number < 0, &small[..usize::from(number != 0)]));
        }
        let object = value
            .bigint_object()
            .ok_or(crate::vm::Exn(&crate::vm::Failure::Internal(
                "bigint operand",
            )))?;
        Ok(self.heap.bigint_limbs(object)?)
    }

    /// The order of two BigInts.
    pub(crate) fn compare_bigints(
        &self,
        left: crate::value::Value,
        right: crate::value::Value,
    ) -> VmResult<Ordering> {
        let (mut small_left, mut small_right) = ([0], [0]);
        let (left_negative, left) = self.bigint_parts(left, &mut small_left)?;
        let (right_negative, right) = self.bigint_parts(right, &mut small_right)?;
        Ok(match (left_negative, right_negative) {
            (false, true) => Ordering::Greater,
            (true, false) => Ordering::Less,
            (false, false) => cmp_magnitudes(left, right),
            (true, true) => cmp_magnitudes(right, left),
        })
    }

    /// Writes the limbs of the common operators on large BigInts to `limbs`, and returns the sign.
    /// The operands are read where they are. `None` leaves the operator to the general way.
    fn long_op(
        &self,
        op: NumericOp,
        left: crate::value::Value,
        right: crate::value::Value,
        limbs: &mut Vec<u64>,
    ) -> VmResult<Option<bool>> {
        let (mut small_left, mut small_right) = ([0], [0]);
        let (left_negative, left) = self.bigint_parts(left, &mut small_left)?;
        let (right_negative, right) = self.bigint_parts(right, &mut small_right)?;
        Ok(Some(match op {
            NumericOp::Add | NumericOp::Sub => {
                let right_negative = right_negative != (op == NumericOp::Sub);
                if left_negative == right_negative {
                    add_into(left, right, limbs);
                    left_negative
                } else if cmp_magnitudes(left, right).is_lt() {
                    sub_into(right, left, limbs);
                    right_negative
                } else {
                    sub_into(left, right, limbs);
                    left_negative
                }
            }
            // The meter needs the whole engine, so long ones go the general way.
            NumericOp::Mul if left.len() * right.len() > LONG_WORK => return Ok(None),
            NumericOp::Mul => {
                mul_into(left, right, limbs, &mut unmetered)?;
                left_negative != right_negative
            }
            NumericOp::Div | NumericOp::Mod => {
                let &[divisor] = right else {
                    return Ok(None);
                };
                let divisor = Divisor::new(divisor);
                limbs.clear();
                if op == NumericOp::Mod {
                    limbs.push(divisor.remainder(left));
                    trim(limbs);
                    left_negative
                } else {
                    limbs.extend_from_slice(left);
                    divisor.divide(limbs);
                    trim(limbs);
                    left_negative != right_negative
                }
            }
            _ => return Ok(None),
        }))
    }

    /// Counts the work of reading two BigInts, if they are long.
    #[inline]
    pub(crate) fn charge_bigints(
        &mut self,
        left: crate::value::Value,
        right: crate::value::Value,
    ) -> VmResult<()> {
        let mut count = 0;
        for value in [left, right] {
            if let Some(object) = value.bigint_object() {
                count += crate::heap::Heap::element_len(self.heap.object(object)?) as usize;
            }
        }
        if count > LONG_BIGINT_LIMBS {
            self.charge_native_work(count as u64)?;
        }
        Ok(())
    }

    /// Counts the steps of long arithmetic as work, so that it can be stopped.
    pub(crate) fn meter(&mut self) -> impl FnMut(usize) -> VmResult<()> + '_ {
        let mut pending = 0;
        move |steps| {
            pending += steps as u64;
            if pending < 4096 {
                return Ok(());
            }
            self.charge_native_work(core::mem::take(&mut pending))
        }
    }

    /// Fails if there is no memory for a BigInt of `bits`, and to work on it.
    fn bigint_room(&self, bits: u64) -> VmResult<()> {
        let bytes = usize::try_from(bits / 8).unwrap_or(usize::MAX);
        if bytes > self.heap.limit_bytes() {
            return Err(Exn::OUT_OF_MEMORY);
        }
        self.need(bytes.saturating_mul(3))
    }

    /// ToNumeric: a BigInt stays a BigInt, and anything else becomes a number.
    pub(crate) fn coerce_numeric(
        &mut self,
        value: crate::value::Value,
    ) -> VmResult<crate::value::Value> {
        if value.is_bigint() {
            return Ok(value);
        }
        let primitive = self.convert_to_primitive(value, "number")?;
        if primitive.is_bigint() {
            return Ok(primitive);
        }
        Ok(crate::value::Value::number(self.coerce_number(primitive)?))
    }
}

/// StringToBigInt: the BigInt a string spells, after JavaScript whitespace is trimmed. An empty
/// string is zero. The prefixes 0x, 0o and 0b select a radix without a sign, and a decimal may
/// carry a sign. `None` when the text is not a BigInt.
pub(crate) fn parse_bigint_text(
    text: &crate::string::JsStr,
    meter: Meter<'_>,
) -> VmResult<Option<BigNum>> {
    let source = text.to_rust_string();
    let trimmed = source.trim_matches(|c: char| {
        u16::try_from(u32::from(c)).is_ok_and(crate::string::is_js_whitespace)
    });
    if trimmed.is_empty() {
        return Ok(Some(BigNum::zero()));
    }
    for (prefix, radix) in [
        ("0x", 16),
        ("0X", 16),
        ("0o", 8),
        ("0O", 8),
        ("0b", 2),
        ("0B", 2),
    ] {
        if let Some(digits) = trimmed.strip_prefix(prefix) {
            return BigNum::parse_digits(digits, radix, meter);
        }
    }
    let (negative, digits) = match trimmed.as_bytes().first() {
        Some(b'-') => (true, &trimmed[1..]),
        Some(b'+') => (false, &trimmed[1..]),
        _ => (false, trimmed),
    };
    let number = BigNum::parse_digits(digits, 10, meter)?;
    Ok(number.map(|number| if negative { number.negate() } else { number }))
}

/// The binary numeric operators, which take ToNumeric operands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NumericOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Exp,
    Shl,
    Shr,
    UShr,
    BitAnd,
    BitOr,
    BitXor,
}

/// The unary numeric operators.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NumericUnary {
    Negate,
    Increment,
    Decrement,
    BitNot,
}

/// The most bits a BigInt result may have, past which an operation throws a RangeError.
const MAX_BIGINT_BITS: u64 = 1 << 30;

/// The most limbs for which the buffer of the results is kept.
const MAX_SCRATCH_LIMBS: usize = 1024;

/// The number an operator gives for two number operands.
fn number_op(op: NumericOp, a: f64, b: f64) -> f64 {
    use crate::string::{to_int32, to_uint32};
    match op {
        NumericOp::Add => a + b,
        NumericOp::Sub => a - b,
        NumericOp::Mul => a * b,
        NumericOp::Div => a / b,
        NumericOp::Mod => crate::ops::remainder(a, b),
        NumericOp::Exp => crate::ops::exponentiate(a, b),
        NumericOp::Shl => f64::from(to_int32(a).wrapping_shl(to_uint32(b) & 31)),
        NumericOp::Shr => f64::from(to_int32(a) >> (to_uint32(b) & 31)),
        NumericOp::UShr => f64::from(to_uint32(a) >> (to_uint32(b) & 31)),
        NumericOp::BitAnd => f64::from(to_int32(a) & to_int32(b)),
        NumericOp::BitOr => f64::from(to_int32(a) | to_int32(b)),
        NumericOp::BitXor => f64::from(to_int32(a) ^ to_int32(b)),
    }
}

/// The BigInt an operator gives for two operands of magnitude below 2^126. `None` leaves an error
/// or a result that may be too large for this to the general way.
fn short_op(op: NumericOp, a: i128, b: i128) -> Option<i128> {
    match op {
        NumericOp::Add => Some(a + b),
        NumericOp::Sub => Some(a - b),
        NumericOp::Mul => a.checked_mul(b),
        NumericOp::Div => match (i64::try_from(a), i64::try_from(b)) {
            // Division of 64 bits is one instruction.
            (Ok(a), Ok(b)) => a.checked_div(b).map(i128::from),
            _ => a.checked_div(b),
        },
        NumericOp::Mod => match (i64::try_from(a), i64::try_from(b)) {
            (Ok(a), Ok(b)) => a.checked_rem(b).map(i128::from),
            _ => a.checked_rem(b),
        },
        NumericOp::BitAnd => Some(a & b),
        NumericOp::BitOr => Some(a | b),
        NumericOp::BitXor => Some(a ^ b),
        NumericOp::Shl => shifted(a, b),
        NumericOp::Shr => shifted(a, -b),
        NumericOp::Exp | NumericOp::UShr => None,
    }
}

/// `a` times 2^`places`, rounded down.
fn shifted(a: i128, places: i128) -> Option<i128> {
    if places <= 0 {
        return Some(a >> places.unsigned_abs().min(127));
    }
    let places = u32::try_from(places).ok()?;
    let used = i128::BITS - a.unsigned_abs().leading_zeros();
    (places < i128::BITS && used + places < i128::BITS).then(|| a << places)
}

/// The magnitude of a BigInt when it fits in 64 bits.
fn small_magnitude(value: &BigNum) -> Option<u64> {
    match value.limbs.len() {
        0 => Some(0),
        1 => Some(value.limbs[0]),
        _ => None,
    }
}

impl crate::vm::Vm {
    /// A binary operator on two operands. Two numbers use the number operator, two BigInts the
    /// BigInt operator, and a mix is a TypeError.
    pub(crate) fn numeric_binary(
        &mut self,
        op: NumericOp,
        left: crate::value::Value,
        right: crate::value::Value,
    ) -> VmResult<crate::value::Value> {
        use crate::value::Value;
        use crate::vm::ErrorKind;
        let left = self.coerce_numeric(left)?;
        let right = self.coerce_numeric(right)?;
        if let (Some(a), Some(b)) = (left.as_number(), right.as_number()) {
            return Ok(Value::number(number_op(op, a, b)));
        }
        if !left.is_bigint() || !right.is_bigint() {
            return Err(self.throw_error(
                ErrorKind::Type,
                "Cannot mix BigInt and other types, use explicit conversions",
            ));
        }
        if let (Some(a), Some(b)) = (self.bigint_i128(left)?, self.bigint_i128(right)?) {
            if let Some(result) = short_op(op, a, b) {
                return self.bigint_from_i128(result);
            }
        }
        self.charge_bigints(left, right)?;
        let mut limbs = core::mem::take(&mut self.bigint_scratch);
        let sign = self.long_op(op, left, right, &mut limbs)?;
        let result = sign.map(|negative| self.bigint_of_limbs(negative, &limbs));
        if limbs.capacity() <= MAX_SCRATCH_LIMBS {
            self.bigint_scratch = limbs;
        }
        if let Some(result) = result {
            return result;
        }
        let a = self.read_bigint(left)?;
        let b = self.read_bigint(right)?;
        self.bigint_room(a.bit_length().saturating_add(b.bit_length()))?;
        let result = match op {
            NumericOp::Add => a.add(&b),
            NumericOp::Sub => a.sub(&b),
            NumericOp::Mul => a.mul(&b, &mut self.meter())?,
            NumericOp::Div | NumericOp::Mod => {
                let parts = a.divrem(&b, &mut self.meter())?;
                match parts {
                    Some((quotient, _)) if op == NumericOp::Div => quotient,
                    Some((_, remainder)) => remainder,
                    None => return Err(self.throw_error(ErrorKind::Range, "Division by zero")),
                }
            }
            NumericOp::Exp => {
                if b.negative {
                    return Err(self.throw_error(ErrorKind::Range, "Exponent must be non-negative"));
                }
                let exponent = small_magnitude(&b)
                    .filter(|&exponent| a.bit_length().saturating_mul(exponent) <= MAX_BIGINT_BITS);
                match exponent {
                    Some(exponent) => {
                        self.bigint_room(a.bit_length().saturating_mul(exponent))?;
                        a.pow(exponent, &mut self.meter())?
                    }
                    None => {
                        return Err(
                            self.throw_error(ErrorKind::Range, "Maximum BigInt size exceeded")
                        );
                    }
                }
            }
            NumericOp::Shl | NumericOp::Shr => {
                let left_shift = (op == NumericOp::Shl) != b.negative;
                match (small_magnitude(&b), left_shift) {
                    (Some(amount), true) if amount <= MAX_BIGINT_BITS => {
                        self.bigint_room(a.bit_length() + amount)?;
                        a.shl(amount)
                    }
                    (Some(amount), false) => a.shr(amount),
                    (None, false) => {
                        // Shifting right by more than any width leaves the sign bit alone.
                        if a.negative {
                            BigNum::from_u64(1).negate()
                        } else {
                            BigNum::zero()
                        }
                    }
                    _ => {
                        return Err(
                            self.throw_error(ErrorKind::Range, "Maximum BigInt size exceeded")
                        );
                    }
                }
            }
            NumericOp::UShr => {
                return Err(self.throw_error(
                    ErrorKind::Type,
                    "BigInts have no unsigned right shift, use >> instead",
                ));
            }
            NumericOp::BitAnd => a.bit_and(&b),
            NumericOp::BitOr => a.bit_or(&b),
            NumericOp::BitXor => a.bit_xor(&b),
        };
        self.bigint_value(&result)
    }

    /// A unary numeric operator on one operand, after ToNumeric.
    pub(crate) fn numeric_unary(
        &mut self,
        op: NumericUnary,
        value: crate::value::Value,
    ) -> VmResult<crate::value::Value> {
        use crate::value::Value;
        let value = self.coerce_numeric(value)?;
        if let Some(number) = value.as_number() {
            return Ok(Value::number(match op {
                NumericUnary::Negate => -number,
                NumericUnary::Increment => number + 1.0,
                NumericUnary::Decrement => number - 1.0,
                NumericUnary::BitNot => f64::from(!crate::string::to_int32(number)),
            }));
        }
        if let Some(short) = self.bigint_i128(value)? {
            return self.bigint_from_i128(match op {
                NumericUnary::Negate => -short,
                NumericUnary::Increment => short + 1,
                NumericUnary::Decrement => short - 1,
                NumericUnary::BitNot => !short,
            });
        }
        self.charge_bigints(value, value)?;
        let big = self.read_bigint(value)?;
        let result = match op {
            NumericUnary::Negate => big.negate(),
            NumericUnary::Increment => big.add(&BigNum::from_u64(1)),
            NumericUnary::Decrement => big.sub(&BigNum::from_u64(1)),
            NumericUnary::BitNot => big.bit_not(),
        };
        self.bigint_value(&result)
    }
}

#[cfg(test)]
mod tests {
    use super::{BigNum, unmetered};

    #[test]
    fn short_operators_agree_with_the_general_ones() {
        use super::{NumericOp, short_op};
        fn big(value: i128) -> BigNum {
            let magnitude = value.unsigned_abs();
            let limbs = vec![magnitude as u64, (magnitude >> 64) as u64];
            BigNum::from_parts(value < 0, limbs)
        }
        let mut values = vec![0, 3, 10, 1_000_000_007];
        for power in [1, 31, 32, 33, 47, 48, 63, 64, 65, 95, 96, 125] {
            values.extend([(1i128 << power) - 1, 1 << power, (1 << power) + 1]);
        }
        values.retain(|value| *value < 1 << 126);
        values.extend(values.clone().iter().map(|value| -value));
        for &a in &values {
            for &b in &values {
                let (x, y) = (big(a), big(b));
                let general = [
                    (NumericOp::Add, Some(x.add(&y))),
                    (NumericOp::Sub, Some(x.sub(&y))),
                    (
                        NumericOp::Mul,
                        Some(x.mul(&y, &mut unmetered).expect("no limit")),
                    ),
                    (
                        NumericOp::Div,
                        x.divrem(&y, &mut unmetered)
                            .expect("no limit")
                            .map(|parts| parts.0),
                    ),
                    (
                        NumericOp::Mod,
                        x.divrem(&y, &mut unmetered)
                            .expect("no limit")
                            .map(|parts| parts.1),
                    ),
                    (NumericOp::BitAnd, Some(x.bit_and(&y))),
                    (NumericOp::BitOr, Some(x.bit_or(&y))),
                    (NumericOp::BitXor, Some(x.bit_xor(&y))),
                ];
                for (op, expected) in general {
                    if let Some(short) = short_op(op, a, b) {
                        assert_eq!(Some(big(short)), expected, "{a} {op:?} {b}");
                    } else {
                        // The remainder of the least i64 and -1 also takes the general way.
                        let small = expected.is_some_and(|number| number.bit_length() < 63);
                        assert!(!small || op == NumericOp::Mod && b == -1);
                    }
                }
                if (0..200).contains(&b) {
                    let places = b as u64;
                    if let Some(short) = short_op(NumericOp::Shl, a, b) {
                        assert_eq!(big(short), x.shl(places), "{a} << {b}");
                    }
                    let short = short_op(NumericOp::Shr, a, b).map(big);
                    assert_eq!(short, Some(x.shr(places)), "{a} >> {b}");
                }
            }
        }
    }

    /// Magnitudes whose limbs are the ones that carries and estimates go wrong for.
    fn awkward(seed: &mut u64, limbs: usize) -> BigNum {
        let limbs = (0..limbs).map(|_| {
            *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            let random = *seed ^ (*seed >> 33);
            match random % 7 {
                0 => 0,
                1 => u64::MAX,
                2 => 1 << 63,
                3 => (1 << 63) - 1,
                4 => 1,
                5 => u64::MAX - 1,
                _ => random,
            }
        });
        let limbs: Vec<u64> = limbs.collect();
        BigNum::from_parts(limbs.first().is_some_and(|low| low & 2 != 0), limbs)
    }

    #[test]
    fn long_operators_undo_each_other() {
        let mut seed = 1;
        for round in 0..20_000 {
            let a = awkward(&mut seed, round % 9);
            let b = awkward(&mut seed, round / 9 % 6);
            let c = awkward(&mut seed, round / 54 % 5);
            assert_eq!(a.add(&b).sub(&b), a);
            assert_eq!(a.sub(&b).negate(), b.sub(&a));
            let mul = |x: &BigNum, y: &BigNum| x.mul(y, &mut unmetered).expect("no limit");
            assert_eq!(mul(&a.add(&b), &c), mul(&c, &a).add(&mul(&b, &c)));
            if let Some((quotient, rest)) = a.divrem(&b, &mut unmetered).expect("no limit") {
                assert_eq!(mul(&quotient, &b).add(&rest), a, "{a:?} / {b:?}");
                assert!(super::cmp_magnitudes(&rest.limbs, &b.limbs).is_lt());
                assert!(rest.is_zero() || rest.negative == a.negative);
            }
            for radix in [2, 7, 10, 16, 36] {
                let text = a.to_string_radix(radix, &mut unmetered).expect("no limit");
                let digits = text.trim_start_matches('-');
                let read = BigNum::parse_digits(digits, radix, &mut unmetered).expect("no limit");
                let magnitude = if a.negative { a.negate() } else { a.clone() };
                assert_eq!(read, Some(magnitude), "{text}");
            }
        }
    }
}
