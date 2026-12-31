//! Number formatting with locale data: from an Intl mathematical value and resolved options to
//! typed parts (ECMA-402 sections 16.5.4 to 16.5.21).

use super::cldr::{Locale, plural_text};
use super::decimal::{Decimal, Digits, Numeric, Precision};
use super::locale_data;
use super::plural;
use crate::packed::texts;
use crate::temporal::RoundingMode;

/// A piece of formatted text with its type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Part {
    pub(super) kind: &'static str,
    pub(super) value: String,
}

pub(super) fn part(kind: &'static str, value: impl Into<String>) -> Part {
    Part {
        kind,
        value: value.into(),
    }
}

pub(super) fn text_of(parts: &[Part]) -> String {
    parts.iter().map(|part| part.value.as_str()).collect()
}

/// Declares an option whose values have names, numbered in order.
macro_rules! named_options {
    ($($(#[$doc:meta])* $name:ident { $($variant:ident = $text:literal),* $(,)? })*) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(super) enum $name {
            $($variant),*
        }

        impl $name {
            pub(super) const NAMES: &'static [&'static str] = &[$($text),*];

            pub(super) fn from_index(index: usize) -> $name {
                [$($name::$variant),*].get(index).copied().unwrap_or(const {
                    [$($name::$variant),*][0]
                })
            }

            pub(super) fn name(self) -> &'static str {
                Self::NAMES[self as usize]
            }
        }
    )*};
}

pub(super) use named_options;

named_options! {
    Style { Decimal = "decimal", Percent = "percent", Currency = "currency", Unit = "unit" }
    CurrencyDisplay {
        Code = "code",
        Symbol = "symbol",
        Narrow = "narrowSymbol",
        Name = "name",
    }
    CurrencySign { Standard = "standard", Accounting = "accounting" }
    /// The lengths of a unit or another name.
    Width { Short = "short", Narrow = "narrow", Long = "long" }
    Notation {
        Standard = "standard",
        Scientific = "scientific",
        Engineering = "engineering",
        Compact = "compact",
    }
    CompactDisplay { Short = "short", Long = "long" }
    SignDisplay {
        Auto = "auto",
        Never = "never",
        Always = "always",
        ExceptZero = "exceptZero",
        Negative = "negative",
    }
    /// `useGrouping`, where `false` has no name.
    Grouping { Min2 = "min2", Auto = "auto", Always = "always", Never = "false" }
}

/// The resolved options of a number format.
#[derive(Clone, Debug)]
pub(super) struct NumberOptions {
    pub(super) locale: Locale,
    /// The index of the numbering system in [`DIGITS`].
    pub(super) numbering: usize,
    pub(super) style: Style,
    pub(super) currency: String,
    pub(super) currency_display: CurrencyDisplay,
    pub(super) currency_sign: CurrencySign,
    pub(super) unit: String,
    pub(super) unit_display: Width,
    pub(super) notation: Notation,
    pub(super) compact_display: CompactDisplay,
    pub(super) grouping: Grouping,
    pub(super) sign_display: SignDisplay,
    pub(super) precision: Precision,
}

impl NumberOptions {
    /// The options of `new Intl.NumberFormat(locale)`.
    pub(super) fn new(locale: Locale, numbering: usize) -> NumberOptions {
        NumberOptions {
            locale,
            numbering,
            style: Style::Decimal,
            currency: String::new(),
            currency_display: CurrencyDisplay::Symbol,
            currency_sign: CurrencySign::Standard,
            unit: String::new(),
            unit_display: Width::Short,
            notation: Notation::Standard,
            compact_display: CompactDisplay::Short,
            grouping: Grouping::Auto,
            sign_display: SignDisplay::Auto,
            precision: Precision {
                minimum_integer: 1,
                fraction: Some((0, 3)),
                significant: None,
                more_precision: false,
                increment: 1,
                mode: RoundingMode::HalfExpand,
                strip_if_integer: false,
            },
        }
    }
}

texts!(static DIGITS = locale_data::DIGITS, 0, 1);

/// The numbering systems with simple digits.
pub(super) fn numbering_names() -> Vec<&'static str> {
    DIGITS.names().collect()
}

/// The index of a numbering system with simple digits in [`DIGITS`].
pub(super) fn numbering_index(name: &str) -> Option<usize> {
    DIGITS.names().position(|known| known == name)
}

pub(super) fn numbering_name(index: usize) -> &'static str {
    DIGITS.text(index, 0).unwrap_or("latn")
}

/// The numbering system a locale uses by default.
pub(super) fn default_numbering(locale: Locale) -> usize {
    let name = locale.parts("nu").first().copied().unwrap_or("latn");
    let index = numbering_index(name).or_else(|| numbering_index("latn"));
    index.unwrap_or_default()
}

/// `text` with its ASCII digits replaced by those of a numbering system.
pub(super) fn localize_digits(text: &str, numbering: usize) -> String {
    let digits = DIGITS.text(numbering, 1).unwrap_or("0123456789");
    if digits.starts_with('0') {
        return text.to_owned();
    }
    text.chars()
        .map(|character| {
            let digit = character.to_digit(10);
            digit
                .and_then(|digit| digits.chars().nth(digit as usize))
                .unwrap_or(character)
        })
        .collect()
}

// Positions in the values of the `symbols` and `patterns` keys.
const DECIMAL: usize = 0;
const GROUP: usize = 1;
const PERCENT: usize = 2;
const PLUS: usize = 3;
const MINUS: usize = 4;
const APPROXIMATELY: usize = 5;
const EXPONENTIAL: usize = 6;
const INFINITY: usize = 7;
const NAN: usize = 8;
const TIME_SEPARATOR: usize = 9;
const CURRENCY_DECIMAL: usize = 10;
const CURRENCY_GROUP: usize = 11;

const PATTERN_DECIMAL: usize = 0;
const PATTERN_PERCENT: usize = 1;
const PATTERN_CURRENCY: usize = 2;
const PATTERN_ACCOUNTING: usize = 4;
const PATTERN_RANGE: usize = 6;

/// The parts of `<key>.<numbering system>`, or of `<key>.latn` for systems without their own.
fn by_system(options: &NumberOptions, key: &str) -> Vec<&'static str> {
    parts_by_system(options.locale, options.numbering, key)
}

fn parts_by_system(locale: Locale, numbering: usize, key: &str) -> Vec<&'static str> {
    let system = numbering_name(numbering);
    let own = locale.parts(&format!("{key}.{system}"));
    if !own.is_empty() {
        return own;
    }
    let common = COMMON_SYMBOLS.iter().find(|(name, _)| *name == system);
    match common.filter(|_| key == "symbols") {
        Some((_, symbols)) => symbols.split('|').collect(),
        None => locale.parts(&format!("{key}.latn")),
    }
}

/// The symbols that go with the digits of a numbering system in every locale that has no others,
/// as in the root locale of CLDR.
const COMMON_SYMBOLS: [(&str, &str); 2] = [
    (
        "arab",
        "\u{66b}|\u{66c}|\u{66a}\u{61c}|\u{61c}+|\u{61c}-|~|\u{623}\u{633}|\u{221e}|NaN|:||",
    ),
    (
        "arabext",
        "\u{66b}|\u{66c}|\u{66a}|\u{200e}+\u{200e}|\u{200e}-\u{200e}|~|\u{d7}\u{6f1}\u{6f0}^|\u{221e}|NaN|:||",
    ),
];

/// The sign before a fraction.
pub(super) fn decimal_sign(locale: Locale, numbering: usize) -> &'static str {
    let symbols = parts_by_system(locale, numbering, "symbols");
    symbols.get(DECIMAL).copied().unwrap_or(".")
}

/// The separator of the hours and minutes of digital times.
pub(super) fn time_separator(options: &NumberOptions) -> &'static str {
    by_system(options, "symbols")
        .get(TIME_SEPARATOR)
        .copied()
        .unwrap_or(":")
}

/// The sign that a formatted number has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sign {
    None,
    Plus,
    Minus,
}

/// Text on both sides of a number.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Affixes {
    before: Vec<Part>,
    after: Vec<Part>,
}

impl Affixes {
    fn length(&self) -> usize {
        let parts = self.before.iter().chain(&self.after);
        parts.map(|part| part.value.chars().count()).sum()
    }
}

/// A formatted number in layers, which a range can share: the name of a unit or currency
/// outside, then what the pattern has (sign, symbols and compact names), then an exponent.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Formatted {
    outer: Affixes,
    middle: Affixes,
    exponent: Vec<Part>,
    number: Vec<Part>,
    category: &'static str,
}

impl Formatted {
    fn parts(self) -> Vec<Part> {
        let mut parts = self.outer.before;
        parts.extend(self.middle.before);
        parts.extend(self.number);
        parts.extend(self.exponent);
        parts.extend(self.middle.after);
        parts.extend(self.outer.after);
        parts
    }
}

/// Whether a character at the edge of a name is not part of it: a space or a direction mark.
fn is_edge(character: char) -> bool {
    character.is_whitespace() || matches!(character, '\u{200e}' | '\u{200f}' | '\u{61c}')
}

/// Adds `text` as a part of type `kind`, with the spaces and direction marks around it as
/// literals, which join a literal before them.
pub(super) fn push_name(parts: &mut Vec<Part>, text: &str, kind: &'static str) {
    let name = text.trim_matches(is_edge);
    let start = if name.is_empty() {
        text.len()
    } else {
        text.find(name).unwrap_or(0)
    };
    let (before, rest) = text.split_at(start);
    push_literal(parts, before);
    if !name.is_empty() {
        parts.push(part(kind, name));
        push_literal(parts, rest.get(name.len()..).unwrap_or_default());
    }
}

pub(super) fn push_literal(parts: &mut Vec<Part>, text: &str) {
    match parts.last_mut() {
        _ if text.is_empty() => {}
        Some(last) if last.kind == "literal" => last.value.push_str(text),
        _ => parts.push(part("literal", text)),
    }
}

/// An affix with its names set apart from the literals around them.
fn separated(affix: Vec<Part>) -> Vec<Part> {
    let mut parts = Vec::with_capacity(affix.len());
    for piece in affix {
        if piece.kind == "literal" {
            push_literal(&mut parts, &piece.value);
        } else {
            push_name(&mut parts, &piece.value, piece.kind);
        }
    }
    parts
}

/// The affixes of a pattern `before{0}after`.
fn name_affixes(pattern: &str, kind: &'static str) -> Affixes {
    let (before, after) = pattern.split_once("{0}").unwrap_or(("", pattern));
    let mut affixes = Affixes::default();
    push_name(&mut affixes.before, before, kind);
    push_name(&mut affixes.after, after, kind);
    affixes
}

/// Whether a currency text needs a space between this character of it and a digit: it is
/// neither a symbol nor a space.
fn needs_space(character: char) -> bool {
    let symbol = matches!(
        character,
        '$' | '+' | '<'..='>' | '¢'..='©' | '®'..='±' | '֏' | '؋' | '৲' | '৳' | '૱' | '฿' | '៛'
            | '₠'..='⃀' | '℃'..='⟿' | '﷼' | '﹩' | '＄' | '￠'..='￦'
    );
    !symbol && !character.is_whitespace()
}

/// The shape of the integer digits of a pattern such as `#,##,##0`: the sizes of the lowest
/// group and of the others.
fn group_sizes(body: &str) -> Option<(usize, usize)> {
    let integer = body.split('.').next().unwrap_or(body);
    let mut groups = integer.rsplit(',');
    let primary = groups.next()?.len();
    let secondary = groups.next()?.len();
    let last = groups.next().is_none();
    Some((primary, if last { primary } else { secondary }))
}

impl NumberOptions {
    /// ComputeExponent and FormatNumericToString: the digits and the exponent taken out.
    fn round(&self, number: &Decimal) -> (Digits, i32) {
        let exponent = self.exponent(number.magnitude());
        let digits = self.precision.digits(&number.clone().scaled(-exponent));
        if self.notation == Notation::Standard || digits.value.is_zero() {
            return (digits, exponent);
        }
        let magnitude = digits.value.magnitude() + exponent;
        if magnitude <= number.magnitude() {
            return (digits, exponent);
        }
        // Rounding made one more digit, which can have another exponent.
        let exponent = self.exponent(magnitude);
        let digits = self.precision.digits(&number.clone().scaled(-exponent));
        (digits, exponent)
    }

    /// ComputeExponentForMagnitude.
    fn exponent(&self, magnitude: i32) -> i32 {
        match self.notation {
            Notation::Standard => 0,
            Notation::Scientific => magnitude,
            Notation::Engineering => magnitude.div_euclid(3) * 3,
            Notation::Compact => {
                let Some((power, parts)) = self.compact_patterns(magnitude) else {
                    return 0;
                };
                let zeros = parts[0].bytes().filter(|&byte| byte == b'0').count() as i32;
                // A pattern of only zeros stands for a number without a compact name.
                if zeros == parts[0].chars().filter(|&c| c != '¤').count() as i32 {
                    return 0;
                }
                power - (zeros - 1)
            }
        }
    }

    /// The compact patterns for a power of ten, and the power they are for.
    fn compact_patterns(&self, magnitude: i32) -> Option<(i32, Vec<&'static str>)> {
        // CLDR names the powers up to 14; larger numbers have more digits before the name.
        let power = magnitude.min(14);
        if power < 3 {
            return None;
        }
        let kind = match (self.compact_display, self.currency_in_pattern()) {
            (_, true) => "currency",
            (CompactDisplay::Short, _) => "short",
            (CompactDisplay::Long, _) => "long",
        };
        let name = numbering_name(self.numbering);
        let find = |system: &str| {
            let parts = self
                .locale
                .parts(&format!("compact.{kind}.{system}.{power:02}"));
            (!parts.is_empty()).then_some(parts)
        };
        find(name)
            .or_else(|| find("latn"))
            .map(|parts| (power, parts))
    }

    /// Whether the currency is part of the number pattern, not a name around it.
    fn currency_in_pattern(&self) -> bool {
        self.style == Style::Currency && self.currency_display != CurrencyDisplay::Name
    }

    fn sign_of(&self, negative: bool, zero: bool) -> Sign {
        match self.sign_display {
            SignDisplay::Never => Sign::None,
            SignDisplay::Auto if negative => Sign::Minus,
            SignDisplay::Always if negative => Sign::Minus,
            SignDisplay::Always => Sign::Plus,
            SignDisplay::ExceptZero | SignDisplay::Negative if zero => Sign::None,
            SignDisplay::ExceptZero if !negative => Sign::Plus,
            SignDisplay::ExceptZero | SignDisplay::Negative if negative => Sign::Minus,
            _ => Sign::None,
        }
    }

    /// The integer and fraction digits with their separators.
    fn digit_parts(&self, digits: &Digits, body: &str, symbols: &[&str]) -> Vec<Part> {
        let symbol = |index: usize, special: usize| {
            let special = symbols.get(special).copied().unwrap_or_default();
            if self.style == Style::Currency && !special.is_empty() {
                special
            } else {
                symbols.get(index).copied().unwrap_or_default()
            }
        };
        let localized = |text: &str| localize_digits(text, self.numbering);
        let integer = digits.integer.as_str();
        let minimum = match self.grouping {
            Grouping::Never => None,
            Grouping::Always => Some(1),
            Grouping::Auto | Grouping::Min2 => {
                let own = self
                    .locale
                    .get("grouping")
                    .and_then(|text| text.parse().ok());
                let own: usize = own.unwrap_or(1);
                Some(if self.grouping == Grouping::Min2 {
                    own.max(2)
                } else {
                    own
                })
            }
        };
        let mut parts = Vec::new();
        // The lengths of the groups from the lowest.
        let mut groups = Vec::new();
        let mut rest = integer.len();
        if let (Some(minimum), Some((primary, secondary))) = (minimum, group_sizes(body)) {
            if primary > 0 && secondary > 0 && rest >= primary + minimum {
                groups.push(primary);
                rest -= primary;
                while rest > secondary {
                    groups.push(secondary);
                    rest -= secondary;
                }
            }
        }
        groups.push(rest);
        let mut start = 0;
        for length in groups.into_iter().rev() {
            if start > 0 {
                parts.push(part("group", symbol(GROUP, CURRENCY_GROUP)));
            }
            let group = integer.get(start..start + length).unwrap_or_default();
            parts.push(part("integer", localized(group)));
            start += length;
        }
        if !digits.fraction.is_empty() {
            parts.push(part("decimal", symbol(DECIMAL, CURRENCY_DECIMAL)));
            parts.push(part("fraction", localized(&digits.fraction)));
        }
        parts
    }

    /// The symbol or code of the currency.
    fn currency_text(&self) -> String {
        if self.currency_display == CurrencyDisplay::Code {
            return self.currency.clone();
        }
        let parts = self.locale.parts(&format!("currency.{}", self.currency));
        let field = |index: usize| parts.get(index).copied().unwrap_or_default();
        let narrow = self.currency_display == CurrencyDisplay::Narrow;
        let own = if narrow && !field(2).is_empty() {
            field(2)
        } else {
            field(1)
        };
        if own.is_empty() {
            self.currency.clone()
        } else {
            own.to_owned()
        }
    }

    /// Splits a pattern into its affixes and digits, with the sign placed.
    fn pattern_affixes(
        &self,
        pattern: &'static str,
        sign: Sign,
        approximate: bool,
        symbols: &[&str],
    ) -> (Affixes, &'static str) {
        let (positive, negative) = match pattern.split_once(';') {
            Some((positive, negative)) => (positive, Some(negative)),
            None => (pattern, None),
        };
        let has_minus = negative.is_some_and(|negative| negative.contains('-'));
        let marked = sign != Sign::None || approximate;
        // The negative pattern says where any sign goes when it has a minus sign; without one it
        // marks negative numbers in another way.
        let (chosen, prepend) = match negative {
            Some(negative) if sign == Sign::Minus && !approximate || marked && has_minus => {
                (negative, false)
            }
            _ => (positive, marked),
        };
        let (start, end) = digit_span(chosen);
        let currency = if chosen.contains('¤') {
            self.currency_text()
        } else {
            String::new()
        };
        let symbol = |index: usize| symbols.get(index).copied().unwrap_or_default();
        let sign_parts = |parts: &mut Vec<Part>| {
            if approximate {
                parts.push(part("approximatelySign", symbol(APPROXIMATELY)));
            }
            match sign {
                Sign::None => {}
                Sign::Plus => parts.push(part("plusSign", symbol(PLUS))),
                Sign::Minus => parts.push(part("minusSign", symbol(MINUS))),
            }
        };
        let affix = |text: &str| {
            let mut parts = Vec::new();
            let mut literal = String::new();
            for character in text.chars() {
                if matches!(character, '-' | '%' | '¤') && !literal.is_empty() {
                    parts.push(part("literal", core::mem::take(&mut literal)));
                }
                match character {
                    '-' => sign_parts(&mut parts),
                    '%' => parts.push(part("percentSign", symbol(PERCENT))),
                    '¤' => parts.push(part("currency", currency.as_str())),
                    _ => literal.push(character),
                }
            }
            if !literal.is_empty() {
                parts.push(part("literal", literal));
            }
            parts
        };
        let mut affixes = Affixes {
            before: affix(chosen.get(..start).unwrap_or_default()),
            after: affix(chosen.get(end..).unwrap_or_default()),
        };
        // A currency text that ends in a letter is kept apart from the digits.
        let space = || part("literal", "\u{a0}");
        if let Some(last) = affixes.before.last() {
            if last.kind == "currency" && last.value.chars().next_back().is_some_and(needs_space) {
                affixes.before.push(space());
            }
        }
        if let Some(first) = affixes.after.first() {
            if first.kind == "currency" && first.value.chars().next().is_some_and(needs_space) {
                affixes.after.insert(0, space());
            }
        }
        if prepend {
            let mut signs = Vec::new();
            sign_parts(&mut signs);
            affixes.before.splice(0..0, signs);
        }
        (affixes, chosen.get(start..end).unwrap_or_default())
    }

    /// PartitionNumberPattern, in layers.
    fn layers(&self, number: &Numeric, approximate: bool) -> Formatted {
        let symbols = by_system(self, "symbols");
        let patterns = by_system(self, "patterns");
        let symbol = |index: usize| symbols.get(index).copied().unwrap_or_default();
        let (sign, digits, exponent) = match number {
            Numeric::NaN => (self.sign_of(false, true), None, 0),
            Numeric::Infinity(negative) => (self.sign_of(*negative, false), None, 0),
            Numeric::Finite(number) => {
                let number = number.clone();
                let percent = self.style == Style::Percent;
                let number = number.scaled(if percent { 2 } else { 0 });
                let (digits, exponent) = self.round(&number);
                let value = &digits.value;
                let sign = self.sign_of(value.negative, value.is_zero());
                (sign, Some(digits), exponent)
            }
        };
        let category = digits.as_ref().map_or("other", |digits| {
            let compact = self.notation == Notation::Compact;
            plural::category(
                self.locale,
                false,
                digits,
                if compact { exponent } else { 0 },
            )
        });
        let pattern = patterns
            .get(match self.style {
                Style::Percent => PATTERN_PERCENT,
                Style::Currency if !self.currency_in_pattern() => PATTERN_DECIMAL,
                Style::Currency if self.currency_sign == CurrencySign::Accounting => {
                    PATTERN_ACCOUNTING
                }
                Style::Currency => PATTERN_CURRENCY,
                Style::Decimal | Style::Unit => PATTERN_DECIMAL,
            })
            .copied()
            .unwrap_or("0");
        let compact = if self.notation == Notation::Compact && exponent != 0 {
            let magnitude = digits
                .as_ref()
                .map_or(0, |digits| digits.value.magnitude() + exponent);
            self.compact_patterns(magnitude)
        } else {
            None
        };
        // The name follows the digits shown: one million, but 1.5 millions.
        let compact = compact.map(|(_, parts)| {
            let exactly_one =
                |digits: &&Digits| digits.integer == "1" && digits.fraction.is_empty();
            let exact = digits.as_ref().filter(exactly_one);
            let exact = exact.and_then(|_| parts.iter().find_map(|part| part.strip_prefix("1=")));
            let shown = digits.as_ref().map_or("other", |digits| {
                plural::category(self.locale, false, digits, 0)
            });
            exact.unwrap_or_else(|| plural_text(&parts, shown))
        });
        let shape = match compact {
            // The currency pattern of a compact number has the currency in place.
            Some(compact) if self.currency_in_pattern() => compact,
            _ => pattern,
        };
        let (mut middle, body) = self.pattern_affixes(shape, sign, approximate, &symbols);
        match compact {
            Some(_) if self.currency_in_pattern() => {
                for affix in [&mut middle.before, &mut middle.after] {
                    let mut named = Vec::new();
                    for piece in affix.drain(..) {
                        if piece.kind == "literal" {
                            push_name(&mut named, &piece.value, "compact");
                        } else {
                            named.push(piece);
                        }
                    }
                    *affix = named;
                }
            }
            Some(compact) => {
                let (start, end) = digit_span(compact);
                push_name(
                    &mut middle.before,
                    compact.get(..start).unwrap_or_default(),
                    "compact",
                );
                let mut after = Vec::new();
                push_name(
                    &mut after,
                    compact.get(end..).unwrap_or_default(),
                    "compact",
                );
                middle.after.splice(0..0, after);
            }
            None => {}
        }
        middle.before = separated(middle.before);
        middle.after = separated(middle.after);
        let body = if compact.is_some() {
            pattern_body(pattern)
        } else {
            body
        };
        let unnumbered = compact.is_some_and(|compact| !compact.contains('0'));
        let mut exponent_parts = Vec::new();
        let number = match (number, &digits) {
            (Numeric::NaN, _) => vec![part("nan", symbol(NAN))],
            // A name such as `mille` includes the number.
            (_, Some(_)) if unnumbered => Vec::new(),
            (_, Some(digits)) => {
                if matches!(self.notation, Notation::Scientific | Notation::Engineering) {
                    exponent_parts.push(part("exponentSeparator", symbol(EXPONENTIAL)));
                    if exponent < 0 {
                        exponent_parts.push(part("exponentMinusSign", symbol(MINUS)));
                    }
                    let power = exponent.unsigned_abs().to_string();
                    exponent_parts.push(part(
                        "exponentInteger",
                        localize_digits(&power, self.numbering),
                    ));
                }
                self.digit_parts(digits, body, &symbols)
            }
            _ => vec![part("infinity", symbol(INFINITY))],
        };
        Formatted {
            outer: self.outer(category),
            middle,
            exponent: exponent_parts,
            number,
            category,
        }
    }

    /// The name of the unit or currency around a number of a plural category.
    fn outer(&self, category: &str) -> Affixes {
        match self.style {
            Style::Unit => name_affixes(&self.unit_pattern(category), "unit"),
            Style::Currency if !self.currency_in_pattern() => {
                let parts = self.locale.parts(&format!("currency.{}", self.currency));
                let name = match (parts.first(), parts.get(3..)) {
                    (Some(_), Some(plurals)) if !plurals.is_empty() => {
                        plural_text(plurals, category)
                    }
                    (Some(name), _) => name,
                    (None, _) => self.currency.as_str(),
                };
                let pattern = plural_text(&by_system(self, "currency-name"), category);
                name_affixes(&pattern.replace("{1}", name), "currency")
            }
            _ => Affixes::default(),
        }
    }

    /// The pattern of the unit for a plural category, with `{0}` for the number.
    fn unit_pattern(&self, category: &str) -> String {
        let width = self.unit_display.name();
        let entry = |unit: &str| self.locale.parts(&format!("unit.{width}.{unit}"));
        let own = entry(&self.unit);
        if let Some(plurals) = own.get(2..) {
            return plural_text(plurals, category).to_owned();
        }
        let Some((numerator, denominator)) = self.unit.split_once("-per-") else {
            return format!("{{0}} {}", self.unit);
        };
        let (numerator, denominator) = (entry(numerator), entry(denominator));
        let pattern = |parts: &[&'static str], category: &str| {
            plural_text(parts.get(2..).unwrap_or_default(), category)
        };
        let above = pattern(&numerator, category);
        match denominator.get(1) {
            Some(per) if !per.is_empty() => per.replace("{0}", above),
            _ => {
                let one = plural::category(self.locale, false, &one(), 0);
                let below = pattern(&denominator, one).replace("{0}", "");
                let per = self.locale.get(&format!("unit.{width}.per"));
                let per = per.unwrap_or("{0}/{1}").replace("{1}", below.trim());
                per.replace("{0}", above)
            }
        }
    }

    /// The plural category of a number (ResolvePlural).
    pub(super) fn plural_category(&self, number: &Numeric, ordinal: bool) -> &'static str {
        let Numeric::Finite(number) = number else {
            return "other";
        };
        let (digits, exponent) = self.round(number);
        let compact = self.notation == Notation::Compact;
        plural::category(
            self.locale,
            ordinal,
            &digits,
            if compact { exponent } else { 0 },
        )
    }

    /// PartitionNumberPattern.
    pub(super) fn format(&self, number: &Numeric) -> Vec<Part> {
        let formatted = self.layers(number, false);
        let category = formatted.category;
        if self.style == Style::Unit && !self.unit_pattern(category).contains("{0}") {
            // A dual such as "two days" is one word, which includes the number.
            let outer = formatted.outer;
            return outer.before.into_iter().chain(outer.after).collect();
        }
        formatted.parts()
    }

    /// PartitionNumberRangePattern of two numbers other than NaN: the parts with their sources.
    pub(super) fn format_range(&self, x: &Numeric, y: &Numeric) -> Vec<(Part, &'static str)> {
        const SHARED: &str = "shared";
        let start = self.layers(x, false);
        let end = self.layers(y, false);
        if start == end {
            let parts = self.layers(x, true).parts();
            return parts.into_iter().map(|part| (part, SHARED)).collect();
        }
        // Each layer that is the same on both sides is shown once, from the outside in; a
        // single character is repeated all the same.
        let exponent_length: usize = start.exponent.iter().map(|part| part.value.len()).sum();
        let named = self.style == Style::Unit
            || self.style == Style::Currency && !self.currency_in_pattern();
        // The names can differ only by the plural category.
        let share_outer = named || start.outer == end.outer;
        let share_middle = share_outer && start.middle == end.middle && start.middle.length() > 1;
        let share_exponent = share_middle && start.exponent == end.exponent && exponent_length > 1;
        let repeats = !share_outer
            || !share_middle && start.middle.length() + end.middle.length() > 0
            || !share_exponent && exponent_length > 0;
        let patterns = by_system(self, "patterns");
        let range = patterns.get(PATTERN_RANGE).copied().unwrap_or("{0}–{1}");
        let infix = range.replace("{0}", "").replace("{1}", "");
        let spaced = infix.starts_with(char::is_whitespace) || infix.ends_with(char::is_whitespace);
        let infix = if repeats && !spaced {
            format!(" {infix} ")
        } else {
            infix
        };

        let mut parts = Vec::new();
        let mut push = |list: Vec<Part>, source: &'static str| {
            parts.extend(list.into_iter().map(|part| (part, source)));
        };
        let category = plural::range_category(self.locale, start.category, end.category);
        let shared_outer = if named {
            self.outer(category)
        } else {
            start.outer.clone()
        };
        if share_outer {
            push(shared_outer.before, SHARED);
        }
        if share_middle {
            push(start.middle.before.clone(), SHARED);
        }
        let mut side = |formatted: &Formatted, source: &'static str| {
            if !share_outer {
                push(formatted.outer.before.clone(), source);
            }
            if !share_middle {
                push(formatted.middle.before.clone(), source);
            }
            push(formatted.number.clone(), source);
            if !share_exponent {
                push(formatted.exponent.clone(), source);
            }
            if !share_middle {
                push(formatted.middle.after.clone(), source);
            }
            if !share_outer {
                push(formatted.outer.after.clone(), source);
            }
            if source == "startRange" {
                push(vec![part("literal", infix.as_str())], SHARED);
            }
        };
        side(&start, "startRange");
        side(&end, "endRange");
        if share_exponent {
            push(start.exponent, SHARED);
        }
        if share_middle {
            push(start.middle.after, SHARED);
        }
        if share_outer {
            push(shared_outer.after, SHARED);
        }
        parts
    }
}

/// The digits of the number one.
fn one() -> Digits {
    Digits {
        value: Decimal::default(),
        integer: "1".to_owned(),
        fraction: String::new(),
    }
}

/// Where the digits of a pattern start and end. A point or comma outside belongs to an affix.
fn digit_span(pattern: &str) -> (usize, usize) {
    let start = pattern.find(['#', '0']).unwrap_or(pattern.len());
    let end = pattern.rfind(['#', '0']).map_or(start, |at| at + 1);
    (start, end)
}

/// The digits of a pattern, without its affixes.
fn pattern_body(pattern: &'static str) -> &'static str {
    let positive = pattern.split(';').next().unwrap_or(pattern);
    let (start, end) = digit_span(positive);
    positive.get(start..end).unwrap_or_default()
}
