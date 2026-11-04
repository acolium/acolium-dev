//! Exact summation for Math.sumPrecise. Finite doubles are added without rounding into two wide
//! integers, one for the positive parts and one for the negative parts, in units of 2^-1074. The
//! difference is then rounded to the nearest double, with ties to even, exactly once.

use std::cmp::Ordering;

/// Words in each wide integer. A double spans at most 2098 bits from 2^-1074 to 2^1024, and the
/// rest of the words absorb carries from many additions.
const WORDS: usize = 40;

type Wide = [u64; WORDS];

/// The sum of finite doubles, rounded once. The sum of no values, or one that is exactly zero, is
/// +0. The caller handles infinities, NaN and negative zero.
pub(crate) fn sum_finite(values: &[f64]) -> f64 {
    let mut positive: Wide = [0; WORDS];
    let mut negative: Wide = [0; WORDS];
    for &value in values {
        let bits = value.to_bits();
        let biased = ((bits >> 52) & 0x7FF) as i64;
        let fraction = bits & ((1 << 52) - 1);
        if biased == 0 && fraction == 0 {
            continue;
        }
        // A double is `mantissa * 2^exponent`; a subnormal has no implicit bit.
        let (mantissa, exponent) = if biased == 0 {
            (fraction, -1074)
        } else {
            (fraction | (1 << 52), biased - 1075)
        };
        let target = if bits >> 63 != 0 {
            &mut negative
        } else {
            &mut positive
        };
        add_shifted(target, mantissa, (exponent + 1074) as usize);
    }
    let (negative_result, magnitude) = if compare(&positive, &negative) == Ordering::Less {
        (true, subtract(&negative, &positive))
    } else {
        (false, subtract(&positive, &negative))
    };
    round_to_double(&magnitude, negative_result)
}

/// Adds `mantissa << shift` to `words`, carrying into the words above.
fn add_shifted(words: &mut Wide, mantissa: u64, shift: usize) {
    let index = shift / 64;
    let bit = shift % 64;
    add_word(words, index, mantissa << bit);
    if bit != 0 {
        add_word(words, index + 1, mantissa >> (64 - bit));
    }
}

fn add_word(words: &mut Wide, index: usize, value: u64) {
    let (sum, mut carry) = words[index].overflowing_add(value);
    words[index] = sum;
    let mut next = index + 1;
    while carry && next < WORDS {
        let (sum, overflowed) = words[next].overflowing_add(1);
        words[next] = sum;
        carry = overflowed;
        next += 1;
    }
}

fn compare(a: &Wide, b: &Wide) -> Ordering {
    for index in (0..WORDS).rev() {
        match a[index].cmp(&b[index]) {
            Ordering::Equal => continue,
            other => return other,
        }
    }
    Ordering::Equal
}

/// `a - b` for `a >= b`.
fn subtract(a: &Wide, b: &Wide) -> Wide {
    let mut out: Wide = [0; WORDS];
    let mut borrow = false;
    for index in 0..WORDS {
        let (difference, first) = a[index].overflowing_sub(b[index]);
        let (difference, second) = difference.overflowing_sub(u64::from(borrow));
        out[index] = difference;
        borrow = first || second;
    }
    out
}

fn bit(words: &Wide, index: usize) -> bool {
    words
        .get(index / 64)
        .is_some_and(|word| (word >> (index % 64)) & 1 == 1)
}

/// Rounds `magnitude * 2^-1074`, with the given sign, to the nearest double.
fn round_to_double(magnitude: &Wide, negative: bool) -> f64 {
    let Some(top) = (0..WORDS).rev().find(|&index| magnitude[index] != 0) else {
        return 0.0;
    };
    let length = top * 64 + (63 - magnitude[top].leading_zeros() as usize) + 1;
    let mut shift = length.saturating_sub(53);
    // The 53 bits from `shift` up; a subnormal result keeps fewer, because its shift is larger.
    let mut significand = 0u64;
    for index in 0..53 {
        if bit(magnitude, shift + index) {
            significand |= 1 << index;
        }
    }
    if shift > 0 {
        let round = bit(magnitude, shift - 1);
        let sticky = (0..shift - 1).any(|index| bit(magnitude, index));
        if round && (sticky || significand & 1 == 1) {
            significand += 1;
            if significand == 1 << 53 {
                significand >>= 1;
                shift += 1;
            }
        }
    }
    let exponent = shift as i64 - 1074;
    let value = if exponent + 52 > 1023 {
        f64::INFINITY
    } else {
        significand as f64 * power_of_two(exponent)
    };
    if negative { -value } else { value }
}

/// 2^exponent for an exponent that is a normal or subnormal power of two.
fn power_of_two(exponent: i64) -> f64 {
    if exponent >= -1022 {
        f64::from_bits(((exponent + 1023) as u64) << 52)
    } else {
        f64::from_bits(1u64 << (exponent + 1074))
    }
}
