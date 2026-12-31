//! Exact decimal numbers for Intl: Intl mathematical values, rounding, and digit strings
//! (ECMA-402 section 16.5: ToRawPrecision, ToRawFixed, FormatNumericToString).

use crate::temporal::{RoundingMode, UnsignedRounding, unsigned_rounding};
use core::cmp::Ordering;

/// An Intl mathematical value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Numeric {
    NaN,
    /// An infinity, negative when the flag is set.
    Infinity(bool),
    Finite(Decimal),
}

/// The number `0.DIGITS * 10^exponent`. The digits are 0 to 9 without zeros at either end, so
/// zero has none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Decimal {
    pub(super) negative: bool,
    digits: Vec<u8>,
    exponent: i32,
}

impl Decimal {
    fn new(negative: bool, mut digits: Vec<u8>, mut exponent: i32) -> Decimal {
        while digits.last() == Some(&0) {
            digits.pop();
        }
        let zeros = digits.iter().take_while(|&&digit| digit == 0).count();
        digits.drain(..zeros);
        exponent = if digits.is_empty() {
            0
        } else {
            exponent.saturating_sub(zeros as i32)
        };
        Decimal {
            negative,
            digits,
            exponent,
        }
    }

    /// A decimal literal: a sign, digits with an optional point, and an optional exponent.
    /// `None` when the text is anything else, or its exponent is absurd.
    pub(super) fn parse(text: &str) -> Option<Decimal> {
        let (negative, text) = match text.as_bytes().first() {
            Some(b'-') => (true, text.get(1..)?),
            Some(b'+') => (false, text.get(1..)?),
            _ => (false, text),
        };
        let (mantissa, power) = match text.split_once(['e', 'E']) {
            Some((mantissa, power)) => (mantissa, power.parse::<i32>().ok()?),
            None => (text, 0),
        };
        let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        if whole.is_empty() && fraction.is_empty() {
            return None;
        }
        let mut digits = Vec::with_capacity(whole.len() + fraction.len());
        for byte in whole.bytes().chain(fraction.bytes()) {
            if !byte.is_ascii_digit() {
                return None;
            }
            digits.push(byte - b'0');
        }
        let exponent = i32::try_from(whole.len()).ok()?.checked_add(power)?;
        Some(Decimal::new(negative, digits, exponent))
    }

    pub(super) fn is_zero(&self) -> bool {
        self.digits.is_empty()
    }

    /// The power of ten of the first digit, or 0 for zero.
    pub(super) fn magnitude(&self) -> i32 {
        if self.is_zero() { 0 } else { self.exponent - 1 }
    }

    /// This number times a power of ten.
    pub(super) fn scaled(mut self, power: i32) -> Decimal {
        if !self.is_zero() {
            self.exponent = self.exponent.saturating_add(power);
        }
        self
    }

    /// The digit for a power of ten.
    fn digit(&self, power: i32) -> u8 {
        let index = i64::from(self.exponent) - 1 - i64::from(power);
        usize::try_from(index)
            .ok()
            .and_then(|index| self.digits.get(index))
            .copied()
            .unwrap_or(0)
    }

    /// The number of digits after the point.
    pub(super) fn fraction_length(&self) -> i32 {
        (self.digits.len() as i32 - self.exponent).max(0)
    }

    /// Rounds to a multiple of `increment * 10^power`.
    fn rounded(&self, power: i32, increment: u16, mode: RoundingMode) -> Decimal {
        let increment = u32::from(increment);
        // The magnitude is `whole * 10^power` and a remainder below `10^power`.
        let kept = (i64::from(self.exponent) - i64::from(power)).max(0) as usize;
        let mut whole: Vec<u8> = self.digits.iter().take(kept).copied().collect();
        if kept > self.digits.len() && !self.is_zero() {
            // Every digit is kept, so only an increment can change the number.
            if increment == 1 {
                return self.clone();
            }
            whole.resize(kept, 0);
        }
        let below = self.digits.get(kept..).unwrap_or(&[]);
        let half = if self.exponent < power || below.is_empty() {
            Ordering::Less
        } else {
            below[0].cmp(&5).then(below.len().cmp(&1))
        };
        let modulo = |by: u32| {
            whole
                .iter()
                .fold(0, |rest, &digit| (rest * 10 + u32::from(digit)) % by)
        };
        let rest = modulo(increment);
        if rest == 0 && below.is_empty() {
            return self.clone();
        }
        // Twice the remainder against the increment.
        let middle = match increment.cmp(&(2 * rest)) {
            Ordering::Less => Ordering::Greater,
            Ordering::Equal if below.is_empty() => Ordering::Equal,
            Ordering::Equal => Ordering::Greater,
            Ordering::Greater if increment - 2 * rest == 1 => half,
            Ordering::Greater => Ordering::Less,
        };
        let up = match (unsigned_rounding(mode, self.negative), middle) {
            (UnsignedRounding::Zero, _) => false,
            (UnsignedRounding::Infinity, _) => true,
            (_, Ordering::Less) => false,
            (_, Ordering::Greater) => true,
            (UnsignedRounding::HalfZero, _) => false,
            (UnsignedRounding::HalfInfinity, _) => true,
            (UnsignedRounding::HalfEven, _) => modulo(2 * increment) >= increment,
        };
        // Take away the remainder, or replace it by the increment.
        let mut change = if up {
            i64::from(increment) - i64::from(rest)
        } else {
            -i64::from(rest)
        };
        for digit in whole.iter_mut().rev() {
            if change == 0 {
                break;
            }
            let sum = i64::from(*digit) + change;
            *digit = sum.rem_euclid(10) as u8;
            change = sum.div_euclid(10);
        }
        let mut exponent = power.saturating_add(whole.len() as i32);
        while change > 0 {
            whole.insert(0, (change % 10) as u8);
            change /= 10;
            exponent += 1;
        }
        Decimal::new(self.negative, whole, exponent)
    }
}

/// How a number is rounded and padded: the results of SetNumberFormatDigitOptions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Precision {
    pub(super) minimum_integer: u8,
    /// Minimum and maximum fraction digits, unless only significant digits count.
    pub(super) fraction: Option<(u8, u8)>,
    /// Minimum and maximum significant digits, unless only fraction digits count.
    pub(super) significant: Option<(u8, u8)>,
    /// With both, whether the more precise result wins rather than the less precise.
    pub(super) more_precision: bool,
    pub(super) increment: u16,
    pub(super) mode: RoundingMode,
    pub(super) strip_if_integer: bool,
}

/// A rounded number and its digits.
#[derive(Clone, Debug)]
pub(super) struct Digits {
    pub(super) value: Decimal,
    pub(super) integer: String,
    /// The fraction digits, without the point.
    pub(super) fraction: String,
}

impl Precision {
    /// Rounds a number: the result and its fewest fraction digits.
    fn round(&self, number: &Decimal) -> (Decimal, i32) {
        // ToRawPrecision: the result, its fewest fraction digits and its rounding magnitude.
        let significant = self.significant.map(|(minimum, maximum)| {
            let power = number.magnitude() - i32::from(maximum) + 1;
            let rounded = number.rounded(power, 1, self.mode);
            let shown = (i32::from(minimum) - 1 - rounded.magnitude()).max(0);
            let magnitude = rounded.magnitude() - i32::from(maximum) + 1;
            (rounded, shown, magnitude)
        });
        // ToRawFixed.
        let fraction = self.fraction.map(|(minimum, maximum)| {
            let power = -i32::from(maximum);
            let rounded = number.rounded(power, self.increment, self.mode);
            (rounded, i32::from(minimum), power)
        });
        match (significant, fraction) {
            (Some(significant), Some(fraction)) => {
                let finer = significant.2 <= fraction.2;
                let chosen = if finer == self.more_precision {
                    significant
                } else {
                    fraction
                };
                (chosen.0, chosen.1)
            }
            (Some(chosen), None) | (None, Some(chosen)) => (chosen.0, chosen.1),
            (None, None) => (number.clone(), 0),
        }
    }

    /// FormatNumericToString, without the sign.
    pub(super) fn digits(&self, number: &Decimal) -> Digits {
        let (value, minimum) = self.round(number);
        let mut length = value.fraction_length().max(minimum);
        if self.strip_if_integer && value.fraction_length() == 0 {
            length = 0;
        }
        let whole = value.exponent.max(1).max(i32::from(self.minimum_integer));
        let text = |powers: core::ops::Range<i32>| -> String {
            let digits = powers
                .rev()
                .map(|power| char::from(b'0' + value.digit(power)));
            digits.collect()
        };
        Digits {
            integer: text(0..whole),
            fraction: text(-length..0),
            value: value.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: Precision = Precision {
        minimum_integer: 1,
        fraction: Some((0, 3)),
        significant: None,
        more_precision: false,
        increment: 1,
        mode: RoundingMode::HalfExpand,
        strip_if_integer: false,
    };

    fn show(precision: Precision, number: &str) -> String {
        let digits = precision.digits(&Decimal::parse(number).expect("is a number"));
        let sign = if digits.value.negative { "-" } else { "" };
        let point = if digits.fraction.is_empty() { "" } else { "." };
        format!("{sign}{}{point}{}", digits.integer, digits.fraction)
    }

    #[test]
    fn fraction_digits() {
        for (number, expected) in [
            ("0", "0"),
            ("-0", "-0"),
            ("1234.5678", "1234.568"),
            ("0.0005", "0.001"),
            ("0.00049", "0"),
            ("999.9995", "1000"),
            ("1e21", "1000000000000000000000"),
            ("1e-400", "0"),
        ] {
            assert_eq!(show(PLAIN, number), expected);
        }
        let padded = Precision {
            minimum_integer: 3,
            fraction: Some((2, 2)),
            ..PLAIN
        };
        assert_eq!(show(padded, "1.5"), "001.50");
        let stripped = Precision {
            strip_if_integer: true,
            ..padded
        };
        assert_eq!(show(stripped, "1.001"), "001");
    }

    #[test]
    fn significant_digits() {
        let two = Precision {
            fraction: None,
            significant: Some((2, 2)),
            ..PLAIN
        };
        for (number, expected) in [
            ("0", "0.0"),
            ("0.996", "1.0"),
            ("9.96", "10"),
            ("99.6", "100"),
            ("0.01234", "0.012"),
            ("123456", "120000"),
        ] {
            assert_eq!(show(two, number), expected);
        }
        let compact = Precision {
            fraction: Some((0, 0)),
            significant: Some((1, 2)),
            more_precision: true,
            ..PLAIN
        };
        for (number, expected) in [("987.6", "988"), ("9.876", "9.9"), ("98.76", "99")] {
            assert_eq!(show(compact, number), expected);
        }
    }

    #[test]
    fn increments_and_modes() {
        let by = |increment, mode| Precision {
            fraction: Some((2, 2)),
            increment,
            mode,
            ..PLAIN
        };
        let even = RoundingMode::HalfEven;
        for (precision, number, expected) in [
            (by(25, RoundingMode::HalfExpand), "1.3750", "1.50"),
            (by(25, RoundingMode::HalfExpand), "1.3749", "1.25"),
            (by(5000, RoundingMode::HalfExpand), "25", "50.00"),
            (by(1, even), "1.005", "1.00"),
            (by(1, even), "1.015", "1.02"),
            (by(1, RoundingMode::Ceil), "-1.019", "-1.01"),
            (by(1, RoundingMode::Floor), "-1.011", "-1.02"),
            (by(1, RoundingMode::Expand), "0.0000001", "0.01"),
            (by(5, RoundingMode::Trunc), "9.99", "9.95"),
        ] {
            assert_eq!(show(precision, number), expected, "{precision:?} {number}");
        }
    }

    #[test]
    fn malformed_literals() {
        for text in ["", ".", "1e", "x", "1.2.3", "1e99999999999"] {
            assert_eq!(Decimal::parse(text), None, "{text}");
        }
    }
}
