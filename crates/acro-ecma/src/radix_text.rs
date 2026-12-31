//! The text of a Number in a radix other than 10: the fewest digits that read as the same Number,
//! and of these the nearest to it (ECMA-262 21.1.3.6, as Number::toString does for radix 10). All
//! arithmetic is exact, with integers of some words.

const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
/// Enough words for the largest Number, and for the smallest with two bits below its last one.
const WORDS: usize = 17;

/// The low word is the first one.
type Words = [u64; WORDS];

fn bit_at(index: usize) -> Words {
    let mut words = [0; WORDS];
    words[index / 64] = 1 << (index % 64);
    words
}

fn shifted(value: u64, by: usize) -> Words {
    let mut words = [0; WORDS];
    let wide = u128::from(value) << (by % 64);
    words[by / 64] = wide as u64;
    if let Some(high) = words.get_mut(by / 64 + 1) {
        *high = (wide >> 64) as u64;
    }
    words
}

/// Multiplies `words` and gives what does not fit.
fn multiply(words: &mut [u64], by: u32) -> u64 {
    words.iter_mut().fold(0, |carry, word| {
        let product = u128::from(*word) * u128::from(by) + u128::from(carry);
        *word = product as u64;
        (product >> 64) as u64
    })
}

/// Divides `words` and gives the remainder.
fn divide(words: &mut Words, by: u32) -> u8 {
    let rest = words.iter_mut().rev().fold(0, |rest, word| {
        let part = u128::from(rest) << 64 | u128::from(*word);
        *word = (part / u128::from(by)) as u64;
        (part % u128::from(by)) as u64
    });
    rest as u8
}

fn add(words: &mut [u64], more: &[u64]) -> bool {
    let mut carry = false;
    for (word, more) in words.iter_mut().zip(more) {
        let (sum, first) = word.overflowing_add(*more);
        let (sum, second) = sum.overflowing_add(u64::from(carry));
        (*word, carry) = (sum, first | second);
    }
    carry
}

fn subtract(words: &mut Words, less: &Words) {
    let mut borrow = false;
    for (word, less) in words.iter_mut().zip(less) {
        let (rest, first) = word.overflowing_sub(*less);
        let (rest, second) = rest.overflowing_sub(u64::from(borrow));
        (*word, borrow) = (rest, first | second);
    }
}

pub(crate) fn number_text(value: f64, radix: u32) -> String {
    if !value.is_finite() {
        return crate::string::number_to_string(value);
    }
    let bits = value.abs().to_bits();
    let (field, fraction) = ((bits >> 52) as usize, bits & ((1 << 52) - 1));
    // The value is `whole` times 2 to the power of `field - 1075`.
    let (whole, field) = match field {
        0 => (fraction, 1),
        _ => (fraction | 1 << 52, field),
    };
    // The next Number below a power of two is half as far as the one above.
    let near = fraction == 0 && field > 1;
    let mut digits = Vec::new();
    if field > 1075 {
        large_integer(whole, field - 1075, near, radix, &mut digits);
    } else {
        let below = 1075 - field;
        let mut integer = whole.checked_shr(below as u32).unwrap_or(0);
        while integer != 0 || digits.is_empty() {
            digits.push((integer % u64::from(radix)) as u8);
            integer /= u64::from(radix);
        }
        digits.reverse();
        let fraction = match below {
            0..=63 => whole & ((1 << below) - 1),
            _ => whole,
        };
        if fraction != 0 {
            digits.push(b'.');
            fraction_digits(
                fraction,
                below,
                near,
                whole.is_multiple_of(2),
                radix,
                &mut digits,
            );
        }
    }
    let sign = (value < 0.0).then_some('-');
    let digit = |&digit: &u8| match digit {
        b'.' => '.',
        digit => char::from(DIGITS[usize::from(digit)]),
    };
    sign.into_iter().chain(digits.iter().map(digit)).collect()
}

/// The digits of `fraction / 2^below`, up to where they are nearer to it than to the middle
/// between it and the next Number.
fn fraction_digits(
    fraction: u64,
    below: usize,
    near: bool,
    even: bool,
    radix: u32,
    digits: &mut Vec<u8>,
) {
    let used = (below + 2).div_ceil(64);
    let last = used * 64 - below;
    let mut rest = shifted(fraction, last);
    let mut upper = bit_at(last - 1);
    let mut lower = bit_at(last - 1 - usize::from(near));
    let (rest, upper, lower) = (&mut rest[..used], &mut upper[..used], &mut lower[..used]);
    loop {
        let digit = multiply(rest, radix) as u8;
        let wide_up = multiply(upper, radix) != 0;
        let wide_down = multiply(lower, radix) != 0;
        // A Number with an even significand also has the middles.
        let order = rest.iter().rev().cmp(lower.iter().rev());
        let down = wide_down || order.is_lt() || (even && order.is_eq());
        let up = wide_up || {
            let mut sum = [0; WORDS];
            sum[..used].copy_from_slice(rest);
            add(&mut sum[..used], upper) && (even || sum.iter().any(|&word| word != 0))
        };
        if down || up {
            // The digit is not the highest one if it is to be rounded up: the text without it
            // would have been near enough.
            let above = up && (!down || rest[used - 1] >> 63 != 0);
            digits.push(digit + u8::from(above));
            return;
        }
        digits.push(digit);
    }
}

/// The digits of `whole * 2^above`. Those after the ones that are needed are zeros.
fn large_integer(whole: u64, above: usize, near: bool, radix: u32, digits: &mut Vec<u8>) {
    let value = shifted(whole, above);
    let (mut low, mut high) = (value, value);
    add(&mut high, &bit_at(above - 1));
    // This is half a unit too much for 2^53, for which it leaves the value itself.
    if let Some(half) = (above - 1).checked_sub(usize::from(near)) {
        subtract(&mut low, &bit_at(half));
    }
    if !whole.is_multiple_of(2) {
        subtract(&mut high, &bit_at(0));
        add(&mut low, &bit_at(0));
    }
    let all = |mut words: Words| {
        let mut digits = Vec::new();
        while words.iter().any(|&word| word != 0) {
            digits.push(divide(&mut words, radix));
        }
        digits
    };
    let (exact, mut low, high) = (all(value), all(low), all(high));
    low.resize(high.len(), 0);
    let mut exact = exact;
    exact.resize(high.len(), 0);
    // From the end: how many digits can be zeros, rounding down or up.
    let length = exact.len();
    let ends = |digits: &[u8], count: usize| digits[..count].iter().any(|&digit| digit != 0);
    // Rounded down to `count` zeros, `x` is not below `low` if the digits above are more than those
    // of `low`, or the same while `low` ends in zeros too. The same for `high`, rounded up.
    let mut best = (0, false);
    for count in 1..length {
        let top = exact[count..].iter().rev();
        let down = match top.clone().cmp(low[count..].iter().rev()) {
            core::cmp::Ordering::Greater => true,
            core::cmp::Ordering::Equal => !ends(&low, count),
            core::cmp::Ordering::Less => false,
        };
        // One more than the digits above is at most those of `high` if they are less than these.
        let up = top.cmp(high[count..].iter().rev()).is_lt();
        if !down && !up {
            break;
        }
        let half = twice_is_more(&exact[..count], radix);
        best = (count, up && (!down || half));
    }
    let (zeros, up) = best;
    exact[..zeros].fill(0);
    if up {
        for digit in &mut exact[zeros..] {
            *digit += 1;
            if u32::from(*digit) < radix {
                break;
            }
            *digit = 0;
        }
    }
    let used = exact.iter().rposition(|&digit| digit != 0);
    exact.truncate(used.map_or(0, |at| at + 1));
    digits.extend(exact.iter().rev());
}

/// Whether the number with these digits, the lowest first, is more than half of the next digit.
fn twice_is_more(digits: &[u8], radix: u32) -> bool {
    for &digit in digits.iter().rev() {
        let twice = 2 * u32::from(digit);
        // The middle is half of the radix, or for an odd one a row of the middle digit.
        if radix.is_multiple_of(2) || twice != radix - 1 {
            return twice >= radix;
        }
    }
    false
}
