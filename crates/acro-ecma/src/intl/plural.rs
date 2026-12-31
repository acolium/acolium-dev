//! Plural categories by the rules of CLDR (UTS #35 part 3, section 5).

use super::cldr::{CARDINALS, Locale, ORDINALS, PLURAL_RANGES};
use super::decimal::Digits;

/// The categories in the order that `resolvedOptions` lists them.
pub(super) const CATEGORIES: [&str; 6] = ["zero", "one", "two", "few", "many", "other"];

/// The operands of plural rules. Integers keep their last 17 digits, with a leading one when there
/// were more, which changes neither a remainder nor a comparison with the small numbers of rules.
struct Operands {
    integer: u64,
    /// The fraction digits, and the same without trailing zeros.
    fraction: u64,
    trimmed: u64,
    fraction_length: u64,
    trimmed_length: u64,
    exponent: u64,
}

fn low_digits(digits: &[u8]) -> u64 {
    const KEPT: usize = 17;
    let (first, kept) = match digits.len().checked_sub(KEPT) {
        Some(extra) if digits.iter().take(extra).any(|&digit| digit != b'0') => {
            (1, digits.get(extra..).unwrap_or_default())
        }
        Some(extra) => (0, digits.get(extra..).unwrap_or_default()),
        None => (0, digits),
    };
    kept.iter()
        .fold(first, |sum, digit| sum * 10 + u64::from(digit - b'0'))
}

impl Operands {
    /// The operands of the digits times ten to the power `exponent`, which compact notation
    /// takes out.
    fn new(digits: &Digits, exponent: i32) -> Operands {
        let mut whole = digits.integer.clone().into_bytes();
        let mut fraction = digits.fraction.as_bytes();
        for _ in 0..exponent.max(0) {
            match fraction.split_first() {
                Some((&digit, rest)) => {
                    whole.push(digit);
                    fraction = rest;
                }
                None => whole.push(b'0'),
            }
        }
        let zeros = fraction
            .iter()
            .rev()
            .take_while(|&&digit| digit == b'0')
            .count();
        let trimmed = fraction.get(..fraction.len() - zeros).unwrap_or_default();
        Operands {
            integer: low_digits(&whole),
            fraction: low_digits(fraction),
            trimmed: low_digits(trimmed),
            fraction_length: fraction.len() as u64,
            trimmed_length: trimmed.len() as u64,
            exponent: exponent.max(0) as u64,
        }
    }

    /// The value of an operand; `None` when it is not an integer, so equal to none.
    fn get(&self, name: &str) -> Option<u64> {
        match name {
            "n" => (self.trimmed_length == 0).then_some(self.integer),
            "i" => Some(self.integer),
            "v" => Some(self.fraction_length),
            "w" => Some(self.trimmed_length),
            "f" => Some(self.fraction),
            "t" => Some(self.trimmed),
            _ => Some(self.exponent),
        }
    }

    /// Whether a condition such as `v = 0 and i % 10 = 2..4,7 or f != 0` holds.
    fn meets(&self, condition: &str) -> bool {
        condition
            .split(" or ")
            .any(|all| all.split(" and ").all(|relation| self.relates(relation)))
    }

    fn relates(&self, relation: &str) -> bool {
        let (left, wanted, right) = match relation.split_once(" != ") {
            Some((left, right)) => (left, false, right),
            None => match relation.split_once(" = ") {
                Some((left, right)) => (left, true, right),
                None => return false,
            },
        };
        let (name, modulus) = match left.split_once(" % ") {
            Some((name, modulus)) => (name, modulus.trim().parse::<u64>().ok()),
            None => (left, None),
        };
        let value = self.get(name.trim());
        let value = value.map(|value| match modulus {
            Some(modulus) if modulus > 0 => value % modulus,
            _ => value,
        });
        let number = |text: &str| text.trim().parse::<u64>().unwrap_or(u64::MAX);
        let found = value.is_some_and(|value| {
            right.split(',').any(|range| match range.split_once("..") {
                Some((low, high)) => (number(low)..=number(high)).contains(&value),
                None => number(range) == value,
            })
        });
        found == wanted
    }
}

/// The entry of a table by language for a locale: that of `pt-PT` before that of `pt`.
fn entry(table: &'static [(&str, &str)], locale: Locale) -> &'static str {
    let name = locale.name();
    let find = |wanted: &str| {
        table
            .iter()
            .find(|(languages, _)| languages.split(' ').any(|language| language == wanted))
            .map(|(_, rules)| *rules)
    };
    // The European rules of Portuguese are those of every locale that inherits from it.
    let european = name.starts_with("pt-") && name != "pt-BR";
    let special = if european { find("pt-PT") } else { None };
    special
        .or_else(|| find(locale.language()))
        .unwrap_or_default()
}

fn rules(locale: Locale, ordinal: bool) -> impl Iterator<Item = (&'static str, &'static str)> {
    let table: &'static [(&str, &str)] = if ordinal { &ORDINALS } else { &CARDINALS };
    entry(table, locale)
        .split('|')
        .filter_map(|rule| rule.split_once(':'))
}

/// The plural category of a number that is shown as `digits` with the exponent `exponent`.
pub(super) fn category(
    locale: Locale,
    ordinal: bool,
    digits: &Digits,
    exponent: i32,
) -> &'static str {
    let operands = Operands::new(digits, exponent);
    rules(locale, ordinal)
        .find(|(_, condition)| operands.meets(condition))
        .map_or("other", |(category, _)| category)
}

/// The category of a range between numbers of two categories.
pub(super) fn range_category(locale: Locale, start: &str, end: &'static str) -> &'static str {
    entry(&PLURAL_RANGES, locale)
        .split('|')
        .find_map(|range| {
            let mut words = range.split(' ');
            let same = words.next() == Some(start) && words.next() == Some(end);
            if same { words.next() } else { None }
        })
        .unwrap_or(end)
}

/// The categories that a locale uses, in the order of [`CATEGORIES`].
pub(super) fn categories(locale: Locale, ordinal: bool) -> Vec<&'static str> {
    CATEGORIES
        .into_iter()
        .filter(|&category| {
            category == "other" || rules(locale, ordinal).any(|(name, _)| name == category)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(
        locale: &str,
        ordinal: bool,
        integer: &str,
        fraction: &str,
        exponent: i32,
    ) -> &'static str {
        let digits = Digits {
            integer: integer.to_owned(),
            fraction: fraction.to_owned(),
            value: Default::default(),
        };
        let locale = Locale::named(locale).expect("is available");
        category(locale, ordinal, &digits, exponent)
    }

    #[test]
    fn cardinal_and_ordinal_rules() {
        assert_eq!(of("en", false, "1", "", 0), "one");
        assert_eq!(of("en", false, "1", "0", 0), "other");
        assert_eq!(of("ru", false, "21", "", 0), "one");
        assert_eq!(of("ru", false, "12", "", 0), "many");
        assert_eq!(
            of("ru", false, "100000000000000000000000000022", "", 0),
            "few"
        );
        assert_eq!(of("ar", false, "100000000000000000001", "", 0), "other");
        assert_eq!(of("fr", false, "1", "5", 0), "one");
        assert_eq!(of("fr", false, "1", "", 6), "many");
        assert_eq!(of("fr", false, "1", "5", 6), "many");
        assert_eq!(of("da", false, "0", "1", 0), "one");
        assert_eq!(of("en", true, "22", "", 0), "two");
        assert_eq!(of("en", true, "112", "", 0), "other");
        assert_eq!(of("pt", false, "0", "", 0), "one");
        assert_eq!(of("pt-PT", false, "0", "", 0), "other");
    }

    #[test]
    fn categories_and_ranges() {
        let named = |name| Locale::named(name).expect("is available");
        assert_eq!(
            categories(named("en"), true),
            ["one", "two", "few", "other"]
        );
        assert_eq!(categories(named("ja"), false), ["other"]);
        assert_eq!(range_category(named("en"), "other", "one"), "other");
        assert_eq!(range_category(named("ru"), "other", "one"), "one");
        assert_eq!(range_category(named("sl"), "one", "one"), "few");
    }
}
