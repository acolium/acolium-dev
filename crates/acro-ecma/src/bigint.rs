//! Arbitrary-precision integers as a sign and a magnitude of 32-bit limbs, least significant first.
//! A magnitude has no high zero limbs, and zero is never negative, so equal values have equal
//! representations. These functions implement the operations of ECMA-262's BigInt type on values
//! that the VM has already checked.

use core::cmp::Ordering;

/// A BigInt value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BigNum {
    pub negative: bool,
    pub limbs: Vec<u32>,
}

impl BigNum {
    pub fn zero() -> Self {
        Self {
            negative: false,
            limbs: Vec::new(),
        }
    }

    fn from_parts(negative: bool, mut limbs: Vec<u32>) -> Self {
        trim(&mut limbs);
        let negative = negative && !limbs.is_empty();
        Self { negative, limbs }
    }

    pub fn from_u64(value: u64) -> Self {
        Self::from_parts(false, vec![value as u32, (value >> 32) as u32])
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
            Some(&top) => (self.limbs.len() as u64 - 1) * 32 + u64::from(32 - top.leading_zeros()),
        }
    }

    /// The nearest number, ties to even, with overflow to an infinity.
    pub fn to_f64(&self) -> f64 {
        let length = self.bit_length();
        if length <= 64 {
            let mut bits = 0u64;
            for (index, &limb) in self.limbs.iter().enumerate() {
                bits |= u64::from(limb) << (32 * index);
            }
            return signed(self.negative, bits as f64);
        }
        // The top 54 bits decide the rounding, and any lower set bit makes the value above a tie.
        let shift = length - 54;
        let top = self.shr_magnitude(shift);
        let mut top_bits = 0u64;
        for (index, &limb) in top.limbs.iter().enumerate() {
            top_bits |= u64::from(limb) << (32 * index);
        }
        let sticky = self.low_bits_nonzero(shift);
        let mut mantissa = top_bits >> 1;
        let round_bit = top_bits & 1 == 1;
        if round_bit && (sticky || mantissa & 1 == 1) {
            mantissa += 1;
        }
        let value = (mantissa as f64) * 2f64.powi(shift as i32 + 1);
        signed(self.negative, value)
    }

    fn low_bits_nonzero(&self, bits: u64) -> bool {
        let whole = (bits / 32) as usize;
        let part = bits % 32;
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
                .is_some_and(|&limb| limb & ((1u32 << part) - 1) != 0)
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

    pub fn mul(&self, other: &Self) -> Self {
        Self::from_parts(
            self.negative != other.negative,
            mul_magnitudes(&self.limbs, &other.limbs),
        )
    }

    /// Division truncating toward zero, and the remainder with the dividend's sign. `None` when the
    /// divisor is zero.
    pub fn divrem(&self, other: &Self) -> Option<(Self, Self)> {
        if other.is_zero() {
            return None;
        }
        let (quotient, remainder) = divrem_magnitudes(&self.limbs, &other.limbs);
        Some((
            Self::from_parts(self.negative != other.negative, quotient),
            Self::from_parts(self.negative, remainder),
        ))
    }

    /// The power with a non-negative exponent, by repeated squaring.
    pub fn pow(&self, exponent: u64) -> Self {
        let mut result = Self::from_u64(1);
        let mut base = self.clone();
        let mut remaining = exponent;
        while remaining > 0 {
            if remaining & 1 == 1 {
                result = result.mul(&base);
            }
            remaining >>= 1;
            if remaining > 0 {
                base = base.mul(&base);
            }
        }
        result
    }

    /// The value times 2^bits.
    pub fn shl(&self, bits: u64) -> Self {
        if self.is_zero() {
            return self.clone();
        }
        let whole = (bits / 32) as usize;
        let part = (bits % 32) as u32;
        let mut limbs = vec![0u32; whole];
        let mut carry = 0u32;
        for &limb in &self.limbs {
            if part == 0 {
                limbs.push(limb);
            } else {
                limbs.push((limb << part) | carry);
                carry = limb >> (32 - part);
            }
        }
        if carry != 0 {
            limbs.push(carry);
        }
        Self::from_parts(self.negative, limbs)
    }

    /// The magnitude shifted right, dropping the bits below. The sign is kept only for the caller.
    fn shr_magnitude(&self, bits: u64) -> Self {
        let whole = (bits / 32) as usize;
        if whole >= self.limbs.len() {
            return Self::zero();
        }
        let part = (bits % 32) as u32;
        let source = &self.limbs[whole..];
        let mut limbs = Vec::with_capacity(source.len());
        for index in 0..source.len() {
            let low = source[index] >> part;
            let high = if part == 0 {
                0
            } else {
                source.get(index + 1).map_or(0, |&next| next << (32 - part))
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
    fn twos_complement(&self, width: usize) -> Vec<u32> {
        let mut limbs = self.limbs.clone();
        limbs.resize(width, 0);
        if self.negative {
            for limb in &mut limbs {
                *limb = !*limb;
            }
            let mut carry = 1u64;
            for limb in &mut limbs {
                let sum = u64::from(*limb) + carry;
                *limb = sum as u32;
                carry = sum >> 32;
            }
        }
        limbs
    }

    /// The value from `width` two's-complement limbs.
    fn from_twos_complement(mut limbs: Vec<u32>) -> Self {
        let negative = limbs.last().is_some_and(|&top| top & 0x8000_0000 != 0);
        if negative {
            for limb in &mut limbs {
                *limb = !*limb;
            }
            let mut carry = 1u64;
            for limb in &mut limbs {
                let sum = u64::from(*limb) + carry;
                *limb = sum as u32;
                carry = sum >> 32;
            }
        }
        Self::from_parts(negative, limbs)
    }

    fn bitwise(&self, other: &Self, op: impl Fn(u32, u32) -> u32) -> Self {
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
        let width = (bits.div_ceil(32)) as usize;
        let mut limbs = self.twos_complement(width.max(self.limbs.len() + 1));
        limbs.truncate(width);
        let extra = (width as u64 * 32) - bits;
        if extra > 0 {
            if let Some(top) = limbs.last_mut() {
                *top &= u32::MAX >> extra;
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
    pub fn to_string_radix(&self, radix: u32) -> String {
        if self.is_zero() {
            return "0".to_string();
        }
        // The largest power of the radix that fits a limb, so each division removes that many digits.
        let mut chunk = radix;
        let mut digits_per_chunk = 1;
        while u64::from(chunk) * u64::from(radix) <= u64::from(u32::MAX) {
            chunk *= radix;
            digits_per_chunk += 1;
        }
        let mut parts = Vec::new();
        let mut magnitude = self.limbs.clone();
        while !magnitude.is_empty() {
            let (quotient, remainder) = divrem_small(&magnitude, chunk);
            parts.push(remainder);
            magnitude = quotient;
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
        text
    }

    /// The value of `digits` in `radix`, with no sign and no prefix. `None` when a digit is not in
    /// the radix or there are no digits.
    pub fn parse_digits(digits: &str, radix: u32) -> Option<Self> {
        if digits.is_empty() {
            return None;
        }
        let mut limbs: Vec<u32> = Vec::new();
        for character in digits.chars() {
            let digit = character.to_digit(radix)?;
            limbs = mul_add_small(&limbs, radix, digit);
        }
        Some(Self::from_parts(false, limbs))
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

fn trim(limbs: &mut Vec<u32>) {
    while limbs.last() == Some(&0) {
        limbs.pop();
    }
}

fn cmp_magnitudes(left: &[u32], right: &[u32]) -> Ordering {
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

fn add_magnitudes(left: &[u32], right: &[u32]) -> Vec<u32> {
    let mut result = Vec::with_capacity(left.len().max(right.len()) + 1);
    let mut carry = 0u64;
    for index in 0..left.len().max(right.len()) {
        let sum = u64::from(left.get(index).copied().unwrap_or(0))
            + u64::from(right.get(index).copied().unwrap_or(0))
            + carry;
        result.push(sum as u32);
        carry = sum >> 32;
    }
    if carry != 0 {
        result.push(carry as u32);
    }
    result
}

/// `left - right` for a left magnitude that is at least the right one.
fn sub_magnitudes(left: &[u32], right: &[u32]) -> Vec<u32> {
    let mut result = Vec::with_capacity(left.len());
    let mut borrow = 0i64;
    for (index, &limb) in left.iter().enumerate() {
        let mut difference =
            i64::from(limb) - i64::from(right.get(index).copied().unwrap_or(0)) - borrow;
        borrow = 0;
        if difference < 0 {
            difference += 1 << 32;
            borrow = 1;
        }
        result.push(difference as u32);
    }
    trim(&mut result);
    result
}

fn mul_magnitudes(left: &[u32], right: &[u32]) -> Vec<u32> {
    if left.is_empty() || right.is_empty() {
        return Vec::new();
    }
    let mut result = vec![0u32; left.len() + right.len()];
    for (i, &x) in left.iter().enumerate() {
        let mut carry = 0u64;
        for (j, &y) in right.iter().enumerate() {
            let product = u64::from(x) * u64::from(y) + u64::from(result[i + j]) + carry;
            result[i + j] = product as u32;
            carry = product >> 32;
        }
        result[i + right.len()] = carry as u32;
    }
    trim(&mut result);
    result
}

/// The quotient and remainder of a magnitude divided by a single limb.
fn divrem_small(dividend: &[u32], divisor: u32) -> (Vec<u32>, u32) {
    let mut quotient = vec![0u32; dividend.len()];
    let mut remainder = 0u64;
    for index in (0..dividend.len()).rev() {
        let current = (remainder << 32) | u64::from(dividend[index]);
        quotient[index] = (current / u64::from(divisor)) as u32;
        remainder = current % u64::from(divisor);
    }
    trim(&mut quotient);
    (quotient, remainder as u32)
}

/// `value * multiplier + addend` for a magnitude.
fn mul_add_small(value: &[u32], multiplier: u32, addend: u32) -> Vec<u32> {
    let mut result = Vec::with_capacity(value.len() + 1);
    let mut carry = u64::from(addend);
    for &limb in value {
        let product = u64::from(limb) * u64::from(multiplier) + carry;
        result.push(product as u32);
        carry = product >> 32;
    }
    if carry != 0 {
        result.push(carry as u32);
    }
    trim(&mut result);
    result
}

/// The quotient and remainder of magnitudes (Knuth's algorithm D, on 32-bit limbs). The divisor is
/// not zero.
fn divrem_magnitudes(dividend: &[u32], divisor: &[u32]) -> (Vec<u32>, Vec<u32>) {
    if cmp_magnitudes(dividend, divisor) == Ordering::Less {
        return (Vec::new(), dividend.to_vec());
    }
    if divisor.len() == 1 {
        let (quotient, remainder) = divrem_small(dividend, divisor[0]);
        let mut rest = Vec::new();
        if remainder != 0 {
            rest.push(remainder);
        }
        return (quotient, rest);
    }
    // Normalize so that the divisor's top limb has its high bit set.
    let shift = divisor.last().map_or(0, |top| top.leading_zeros());
    let normal_divisor = BigNum::from_parts(false, divisor.to_vec())
        .shl(u64::from(shift))
        .limbs;
    let mut normal_dividend = BigNum::from_parts(false, dividend.to_vec())
        .shl(u64::from(shift))
        .limbs;
    let n = normal_divisor.len();
    normal_dividend.resize(dividend.len() + 1, 0);
    let m = normal_dividend.len() - n - 1;
    let mut quotient = vec![0u32; m + 1];
    let base: u128 = 1 << 32;
    let top = u128::from(normal_divisor[n - 1]);
    let second = u128::from(normal_divisor[n - 2]);
    for j in (0..=m).rev() {
        let numerator =
            (u128::from(normal_dividend[j + n]) << 32) | u128::from(normal_dividend[j + n - 1]);
        let mut q_hat = numerator / top;
        let mut r_hat = numerator % top;
        while q_hat >= base
            || q_hat * second > ((r_hat << 32) | u128::from(normal_dividend[j + n - 2]))
        {
            q_hat -= 1;
            r_hat += top;
            if r_hat >= base {
                break;
            }
        }
        // Multiply and subtract.
        let mut carry: i64 = 0;
        for i in 0..n {
            let product = q_hat * u128::from(normal_divisor[i]);
            let low = (product as u64 & 0xffff_ffff) as i64;
            let difference = i64::from(normal_dividend[i + j]) - carry - low;
            normal_dividend[i + j] = difference as u32;
            carry = (product >> 32) as i64 - (difference >> 32);
        }
        let difference = i64::from(normal_dividend[j + n]) - carry;
        normal_dividend[j + n] = difference as u32;
        let mut digit = q_hat as u64;
        if difference < 0 {
            // The estimate was one too large: add the divisor back.
            digit -= 1;
            let mut add_carry = 0u64;
            for i in 0..n {
                let sum =
                    u64::from(normal_dividend[i + j]) + u64::from(normal_divisor[i]) + add_carry;
                normal_dividend[i + j] = sum as u32;
                add_carry = sum >> 32;
            }
            normal_dividend[j + n] = normal_dividend[j + n].wrapping_add(add_carry as u32);
        }
        quotient[j] = digit as u32;
    }
    trim(&mut quotient);
    normal_dividend.truncate(n);
    let remainder = BigNum::from_parts(false, normal_dividend)
        .shr_magnitude(u64::from(shift))
        .limbs;
    (quotient, remainder)
}

/// The digits of one limb in `radix`, without leading zeros (and "0" for zero).
fn to_radix_digits(mut value: u32, radix: u32) -> String {
    if value == 0 {
        return "0".to_string();
    }
    let mut digits = Vec::new();
    while value > 0 {
        digits.push(core::char::from_digit(value % radix, radix).unwrap_or('0'));
        value /= radix;
    }
    digits.iter().rev().collect()
}

impl crate::vm::Vm {
    /// A BigInt value holding `number`. Its limbs are stored as the object's elements.
    pub(crate) fn bigint_value(
        &mut self,
        number: &BigNum,
    ) -> crate::vm::VmResult<crate::value::Value> {
        use crate::heap::Kind;
        let object = self.heap.alloc_object(
            crate::value::Value::NULL,
            Kind::BigInt {
                negative: number.negative,
            },
        )?;
        for (index, &limb) in number.limbs.iter().enumerate() {
            self.heap.set_element(
                object,
                index as u32,
                crate::value::Value::number(f64::from(limb)),
            )?;
        }
        Ok(crate::value::Value::bigint(object))
    }

    /// The number a BigInt value holds. `value` must be a BigInt.
    pub(crate) fn read_bigint(&self, value: crate::value::Value) -> crate::vm::VmResult<BigNum> {
        use crate::heap::{Heap, Kind};
        let object = value
            .as_bigint()
            .ok_or(crate::vm::Exn::Internal("bigint operand"))?;
        let record = *self.heap.object(object)?;
        let Kind::BigInt { negative } = record.kind else {
            return Err(crate::vm::Exn::Internal("bigint kind"));
        };
        let length = Heap::element_len(&record);
        let mut limbs = Vec::new();
        limbs
            .try_reserve_exact(length as usize)
            .map_err(|_| crate::vm::Exn::OutOfMemory)?;
        for index in 0..length {
            let limb = self
                .heap
                .element(&record, index)?
                .and_then(|value| value.as_number())
                .unwrap_or(0.0);
            limbs.push(limb as u32);
        }
        Ok(BigNum { negative, limbs })
    }

    /// ToNumeric: a BigInt stays a BigInt, and anything else becomes a number.
    pub(crate) fn coerce_numeric(
        &mut self,
        value: crate::value::Value,
    ) -> crate::vm::VmResult<crate::value::Value> {
        if value.as_bigint().is_some() {
            return Ok(value);
        }
        let primitive = self.convert_to_primitive(value, "number")?;
        if primitive.as_bigint().is_some() {
            return Ok(primitive);
        }
        Ok(crate::value::Value::number(self.coerce_number(primitive)?))
    }
}

/// StringToBigInt: the BigInt a string spells, after JavaScript whitespace is trimmed. An empty
/// string is zero. The prefixes 0x, 0o and 0b select a radix without a sign, and a decimal may
/// carry a sign. `None` when the text is not a BigInt.
pub(crate) fn parse_bigint_text(text: &crate::string::JsStr) -> Option<BigNum> {
    let source = text.to_rust_string();
    let trimmed = source.trim_matches(|c: char| {
        u16::try_from(u32::from(c)).is_ok_and(crate::string::is_js_whitespace)
    });
    if trimmed.is_empty() {
        return Some(BigNum::zero());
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
            return BigNum::parse_digits(digits, radix);
        }
    }
    let (negative, digits) = match trimmed.as_bytes().first() {
        Some(b'-') => (true, &trimmed[1..]),
        Some(b'+') => (false, &trimmed[1..]),
        _ => (false, trimmed),
    };
    let number = BigNum::parse_digits(digits, 10)?;
    Some(if negative { number.negate() } else { number })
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

/// The magnitude of a BigInt when it fits in 64 bits.
fn small_magnitude(value: &BigNum) -> Option<u64> {
    match value.limbs.len() {
        0 => Some(0),
        1 => Some(u64::from(value.limbs[0])),
        2 => Some(u64::from(value.limbs[0]) | (u64::from(value.limbs[1]) << 32)),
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
    ) -> crate::vm::VmResult<crate::value::Value> {
        use crate::value::Value;
        use crate::vm::ErrorKind;
        let left = self.coerce_numeric(left)?;
        let right = self.coerce_numeric(right)?;
        if let (Some(a), Some(b)) = (left.as_number(), right.as_number()) {
            return Ok(Value::number(number_op(op, a, b)));
        }
        if left.as_bigint().is_none() || right.as_bigint().is_none() {
            return Err(self.throw_error(
                ErrorKind::Type,
                "Cannot mix BigInt and other types, use explicit conversions",
            ));
        }
        let a = self.read_bigint(left)?;
        let b = self.read_bigint(right)?;
        let result = match op {
            NumericOp::Add => a.add(&b),
            NumericOp::Sub => a.sub(&b),
            NumericOp::Mul => a.mul(&b),
            NumericOp::Div | NumericOp::Mod => match a.divrem(&b) {
                Some((quotient, _)) if op == NumericOp::Div => quotient,
                Some((_, remainder)) => remainder,
                None => return Err(self.throw_error(ErrorKind::Range, "Division by zero")),
            },
            NumericOp::Exp => {
                if b.negative {
                    return Err(self.throw_error(ErrorKind::Range, "Exponent must be non-negative"));
                }
                let exponent = small_magnitude(&b)
                    .filter(|&exponent| a.bit_length().saturating_mul(exponent) <= MAX_BIGINT_BITS);
                match exponent {
                    Some(exponent) => a.pow(exponent),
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
                    (Some(amount), true) if amount <= MAX_BIGINT_BITS => a.shl(amount),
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
    ) -> crate::vm::VmResult<crate::value::Value> {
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
