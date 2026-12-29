//! Comparison of strings by the Unicode Collation Algorithm (UTS 10) with the root order and the
//! tailorings of CLDR (UTS 35 part 5).
//!
//! A string becomes a sequence of collation elements, each with a primary, a secondary and a
//! tertiary weight, and strings are compared by one level of weights after another. The data is
//! decoded when it is first used and then shared by all threads.

mod root;
mod tailoring;

use crate::normalization::{combining_class, decomposed_points};
use crate::unicode_property::decimal_digits;
use root::{COMMON_SECONDARY, COMMON_TERTIARY, HANI_FIRST, NUMBER, UNASSIGNED, VARIABLE_LAST};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::OnceLock;

pub(super) use tailoring::{Tailoring, all_kinds, kinds, tailoring, tailoring_at};

/// A collation element. Weights of the root order leave room after them for those of tailored
/// characters: 32 bits in the primary and 16 in the others. The top two bits of the tertiary are
/// the case: 0 for lower, 1 for mixed and 2 for upper.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Element {
    primary: u64,
    secondary: u32,
    tertiary: u32,
}

const CASE: u32 = 3 << 30;

impl Element {
    /// The element of ranks in the root order. Bits 6 and 7 of the tertiary are the case.
    fn root(primary: u32, secondary: u32, tertiary: u32) -> Element {
        Element {
            primary: u64::from(primary) << 32,
            secondary: secondary << 16,
            tertiary: (tertiary & 63) << 16 | (tertiary >> 6) << 30,
        }
    }

    fn common(primary: u32) -> Element {
        Element::root(primary, COMMON_SECONDARY, COMMON_TERTIARY)
    }
}

/// A sequence of characters that sorts as a unit, after some others if it has a prefix.
#[derive(Clone, Debug)]
struct Contraction {
    prefix: Vec<u32>,
    /// The characters after the first one.
    suffix: Vec<u32>,
    elements: Vec<Element>,
}

/// What characters and contractions sort as.
#[derive(Clone, Debug, Default)]
struct Mappings {
    /// For each block of 256 code points, one more than its index in `blocks`, or 0.
    index: Vec<u16>,
    /// Where the elements of each code point are: the index in `elements` times 64 plus one more
    /// than the number, or 0 for a character that is not here.
    blocks: Vec<[u32; 256]>,
    elements: Vec<Element>,
    /// The contractions by their first character.
    contractions: HashMap<u32, Vec<Contraction>>,
}

impl Mappings {
    fn is_empty(&self) -> bool {
        self.index.is_empty() && self.contractions.is_empty()
    }

    fn single(&self, point: u32) -> Option<&[Element]> {
        let block = *self.index.get((point >> 8) as usize)?;
        let block = self.blocks.get(usize::from(block.checked_sub(1)?))?;
        let place = block[(point & 255) as usize];
        let length = (place & 63).checked_sub(1)? as usize;
        let start = (place >> 6) as usize;
        self.elements.get(start..start + length)
    }

    fn set_single(&mut self, point: u32, elements: &[Element]) {
        let page = (point >> 8) as usize;
        if self.index.len() <= page {
            self.index.resize(page + 1, 0);
        }
        if self.index[page] == 0 {
            self.blocks.push([0; 256]);
            self.index[page] = self.blocks.len() as u16;
        }
        let block = usize::from(self.index[page] - 1);
        let place = (self.elements.len() as u32) << 6 | (elements.len() as u32 + 1);
        self.blocks[block][(point & 255) as usize] = place;
        self.elements.extend_from_slice(elements);
    }
}

/// Reads the integers of `root.bin`.
struct Reader(&'static [u8]);

impl Reader {
    fn next(&mut self) -> u32 {
        let mut value = 0;
        let mut shift = 0;
        while let Some((&byte, rest)) = self.0.split_first() {
            self.0 = rest;
            value |= u32::from(byte & 127) << shift;
            shift += 7;
            if byte < 128 {
                break;
            }
        }
        value
    }

    /// A primary, stored as the zigzag difference from the `last` one.
    fn primary(&mut self, last: &mut u32) -> u32 {
        let value = self.next();
        let difference = value >> 1;
        *last = if value & 1 == 0 {
            last.wrapping_add(difference)
        } else {
            last.wrapping_sub(difference + 1)
        };
        *last
    }

    fn elements(&mut self, count: u32, last: &mut u32, out: &mut Vec<Element>) {
        out.clear();
        for _ in 0..count {
            let primary = self.primary(last);
            let secondary = self.next();
            out.push(Element::root(primary, secondary, self.next()));
        }
    }
}

impl Mappings {
    /// The root order.
    fn root() -> &'static Mappings {
        static ROOT: OnceLock<Mappings> = OnceLock::new();
        ROOT.get_or_init(Mappings::read_root)
    }

    fn read_root() -> Mappings {
        let mut reader = Reader(include_bytes!("root.bin"));
        let mut mappings = Mappings::default();
        let mut elements = Vec::new();
        let mut last = 0;
        let mut point = 0;
        for _ in 0..reader.next() {
            point += reader.next();
            let length = reader.next();
            let kind = reader.next();
            if kind == 0 {
                reader.primary(&mut last);
                last -= 1;
            }
            for _ in 0..length {
                match kind {
                    0 => {
                        last += 1;
                        mappings.set_single(point, &[Element::common(last)]);
                    }
                    63 => mappings.set_single(point, &[]),
                    _ => {
                        reader.elements(kind, &mut last, &mut elements);
                        mappings.set_single(point, &elements);
                    }
                }
                point += 1;
            }
        }
        for _ in 0..reader.next() {
            let prefix = reader.next();
            let suffix = reader.next();
            let prefix = (0..prefix).map(|_| reader.next()).collect();
            let first = reader.next();
            let suffix = (0..suffix).map(|_| reader.next()).collect();
            let count = reader.next();
            reader.elements(count, &mut last, &mut elements);
            let contractions = mappings.contractions.entry(first).or_default();
            contractions.push(Contraction {
                prefix,
                suffix,
                elements: elements.clone(),
            });
        }
        mappings
    }
}

/// The index of a unified ideograph in [`ideograph_order`], or `None` for any other character.
fn ideograph_index(point: u32) -> Option<usize> {
    const FIRST_PLANE: u32 = 0xA000 - 0x3400;
    let index = match point {
        0x3400..=0x9FFF => point - 0x3400,
        0xFA00..=0xFA2F => FIRST_PLANE + point - 0xFA00,
        0x20000..=0x3347F => FIRST_PLANE + 0x30 + point - 0x20000,
        _ => return None,
    };
    Some(index as usize)
}

/// One more than the position of each unified ideograph in the order by radical and stroke, or 0
/// for a character that is not one.
fn ideograph_order() -> &'static [u32] {
    static ORDER: OnceLock<Vec<u32>> = OnceLock::new();
    ORDER.get_or_init(|| {
        let mut out = vec![0; ideograph_index(0x3347F).map_or(0, |last| last + 1)];
        let mut order = 0;
        let mut characters = include_str!("han.txt").chars().map(u32::from).peekable();
        while let Some(first) = characters.next() {
            let is_range = characters.next_if_eq(&u32::from('-')).is_some();
            let last = if is_range { characters.next() } else { None };
            for point in first..=last.unwrap_or(first) {
                order += 1;
                if let Some(place) = ideograph_index(point).and_then(|index| out.get_mut(index)) {
                    *place = order;
                }
            }
        }
        out
    })
}

/// The element of a character that has no entry: a unified ideograph or an unassigned one.
fn implicit(point: u32) -> Element {
    let order = ideograph_index(point).and_then(|index| ideograph_order().get(index));
    match order {
        Some(&order) if order > 0 => Element::common(HANI_FIRST + order),
        _ => Element::common(UNASSIGNED + point),
    }
}

/// The value of a decimal digit.
fn digit_value(point: u32) -> Option<u32> {
    if point < 128 {
        return char::from_u32(point)?.to_digit(10);
    }
    // The digits of a numbering system are consecutive, and every range starts with a zero.
    let ranges = decimal_digits();
    let range = ranges.chunks_exact(2).find(|range| point <= range[1])?;
    let distance = point.checked_sub(range[0])?;
    Some(distance % 10)
}

/// The elements of decomposed text. A tailored character hides the one of the root order.
fn elements_of(tailored: &Mappings, numeric: bool, mut text: Vec<u32>) -> Vec<Element> {
    let root = Mappings::root();
    let mut out = Vec::with_capacity(text.len());
    let mut index = 0;
    while let Some(&point) = text.get(index) {
        if numeric && digit_value(point).is_some() {
            index = push_number(&text, index, &mut out);
            continue;
        }
        let contractions = tailored.contractions.get(&point);
        let contractions = contractions.or_else(|| root.contractions.get(&point));
        let found = contractions.and_then(|all| longest_match(all, &mut text, index));
        if let Some((length, elements)) = found {
            out.extend_from_slice(elements);
            index += length;
            continue;
        }
        match tailored.single(point).or_else(|| root.single(point)) {
            Some(elements) => out.extend_from_slice(elements),
            None => out.push(implicit(point)),
        }
        index += 1;
    }
    out
}

/// How many combining marks can be between the parts of a contraction. This is what the
/// Stream-Safe Text Format of UAX 15 allows in a row, and it keeps the search linear.
const MARKS: usize = 30;

/// The contraction for the character at `index` of `text` with the longest prefix and then the
/// longest suffix, and the number of characters it takes. Combining marks of its suffix that come
/// after others which do not block them are first moved before those.
fn longest_match<'c>(
    contractions: &'c [Contraction],
    text: &mut [u32],
    index: usize,
) -> Option<(usize, &'c [Element])> {
    let after = index + 1;
    let candidates: Vec<&Contraction> = contractions
        .iter()
        .filter(|contraction| text[..index].ends_with(&contraction.prefix))
        .collect();
    let mut found = candidates
        .iter()
        .copied()
        .filter(|contraction| text[after..].starts_with(&contraction.suffix))
        .max_by_key(|contraction| (contraction.prefix.len(), contraction.suffix.len()));
    let prefixes = candidates
        .iter()
        .map(|contraction| contraction.prefix.len());
    let prefix = found.map_or_else(|| prefixes.max(), |found| Some(found.prefix.len()))?;
    let mut end = after + found.map_or(0, |contraction| contraction.suffix.len());
    let mut suffix = text[after..end].to_vec();
    let mut skipped = 0;
    for at in (end..text.len()).take(MARKS) {
        let mark = text[at];
        let class = combining_class(mark);
        if class == 0 {
            break;
        }
        if class == skipped {
            continue;
        }
        suffix.push(mark);
        let longer = candidates
            .iter()
            .copied()
            .find(|contraction| contraction.prefix.len() == prefix && contraction.suffix == suffix);
        if longer.is_some() {
            found = longer;
            text[end..=at].rotate_right(1);
            end += 1;
        } else {
            suffix.pop();
            skipped = class;
        }
    }
    found.map(|contraction| (end - index, contraction.elements.as_slice()))
}

/// Appends the elements of the digits from `index`, which sort by the value of the number, and
/// returns the index after them.
fn push_number(text: &[u32], index: usize, out: &mut Vec<Element>) -> usize {
    let digits = text[index..].iter().map_while(|&point| digit_value(point));
    let digits: Vec<u32> = digits.collect();
    let zeros = digits.iter().take_while(|&&digit| digit == 0).count();
    let significant = &digits[zeros..];
    let mut push = |value: u32| {
        let mut element = Element::common(NUMBER);
        element.primary |= u64::from(value);
        out.push(element);
    };
    // A longer number is greater; between those of one length, the first difference decides.
    push(significant.len() as u32);
    for group in significant.chunks(9) {
        push(group.iter().fold(0, |value, digit| value * 10 + digit) + 1);
    }
    index + digits.len()
}

/// Which differences count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sensitivity {
    /// Only base letters.
    Base,
    /// Base letters and accents.
    Accent,
    /// Base letters and case.
    Case,
    /// Everything.
    Variant,
}

/// Which case comes first where nothing else but the case differs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CaseFirst {
    Upper,
    Lower,
    /// The order of the tailoring: lower case, but as a tertiary difference like any other.
    Default,
}

/// How to compare strings.
#[derive(Clone, Copy)]
pub(super) struct Collation {
    pub(super) tailoring: &'static Tailoring,
    pub(super) sensitivity: Sensitivity,
    pub(super) case_first: CaseFirst,
    pub(super) ignore_punctuation: bool,
    pub(super) numeric: bool,
}

impl Collation {
    fn elements(&self, text: &[u16]) -> Vec<Element> {
        let text = decomposed_points(text);
        let mut elements = elements_of(&self.tailoring.mappings, self.numeric, text);
        if self.ignore_punctuation {
            // Marks go with the punctuation before them.
            let variable = 1 << 32..u64::from(VARIABLE_LAST + 1) << 32;
            let mut ignoring = false;
            elements.retain(|element| {
                if element.primary != 0 {
                    ignoring = variable.contains(&element.primary);
                }
                !ignoring
            });
        }
        self.tailoring.reorder(&mut elements);
        elements
    }

    /// The tertiary weight for comparison, with the case as `caseFirst` wants it.
    fn tertiary(&self, element: &Element) -> u32 {
        let weight = element.tertiary & !CASE;
        let case = element.tertiary & CASE;
        match self.case_first {
            _ if weight == 0 => 0,
            CaseFirst::Default => weight,
            CaseFirst::Lower => element.tertiary,
            CaseFirst::Upper if element.secondary != 0 => weight | (case ^ CASE),
            // A tertiary difference stays after those of whole characters.
            CaseFirst::Upper => element.tertiary | CASE,
        }
    }

    /// [`Collation::compare`] for ASCII text in the root order, where each character has a weight
    /// at every level or none at all, and depends on no other. `None` if this is another order.
    pub(super) fn compare_ascii(&self, left: &[u8], right: &[u8]) -> Option<Ordering> {
        let plain = !self.numeric
            && !self.ignore_punctuation
            && self.case_first == CaseFirst::Default
            && matches!(self.sensitivity, Sensitivity::Variant | Sensitivity::Base)
            && self.tailoring.is_root();
        let weights = ascii_weights().filter(|_| plain)?;
        let element = |&unit: &u8| weights.get(usize::from(unit)).copied().flatten();
        let mut left = left.iter().filter_map(element);
        let mut right = right.iter().filter_map(element);
        let mut minor = Ordering::Equal;
        let order = loop {
            let (x, y) = match (left.next(), right.next()) {
                (Some(x), Some(y)) => (x, y),
                (None, None) => break minor,
                (Some(_), None) => return Some(Ordering::Greater),
                (None, Some(_)) => return Some(Ordering::Less),
            };
            if x.primary != y.primary {
                return Some(x.primary.cmp(&y.primary));
            }
            if minor.is_eq() {
                minor = self.tertiary(&x).cmp(&self.tertiary(&y));
            }
        };
        Some(match self.sensitivity {
            Sensitivity::Variant => order,
            _ => Ordering::Equal,
        })
    }

    pub(super) fn compare(&self, left: &[u16], right: &[u16]) -> Ordering {
        if left == right {
            return Ordering::Equal;
        }
        let left = self.elements(left);
        let right = self.elements(right);
        let order = compare_level(&left, &right, |element| {
            (element.primary != 0).then_some(element.primary)
        });
        if order != Ordering::Equal || self.sensitivity == Sensitivity::Base {
            return order;
        }
        if self.sensitivity == Sensitivity::Case {
            let order = compare_level(&left, &right, |element| {
                (element.primary != 0).then_some(element.tertiary & CASE)
            });
            return match self.case_first {
                CaseFirst::Upper => order.reverse(),
                _ => order,
            };
        }
        let secondary = |element: &Element| (element.secondary != 0).then_some(element.secondary);
        let order = if self.tailoring.backwards {
            let level = |elements: &[Element]| -> Vec<u32> {
                elements.iter().rev().filter_map(secondary).collect()
            };
            level(&left).cmp(&level(&right))
        } else {
            compare_level(&left, &right, secondary)
        };
        if order != Ordering::Equal || self.sensitivity == Sensitivity::Accent {
            return order;
        }
        compare_level(&left, &right, |element| {
            let weight = self.tertiary(element);
            (weight != 0).then_some(weight)
        })
    }
}

/// The element of each ASCII character, `None` for those that are ignored. There is no table if
/// the root order has anything else for one of them, which it has not.
fn ascii_weights() -> Option<&'static [Option<Element>; 128]> {
    static WEIGHTS: OnceLock<Option<[Option<Element>; 128]>> = OnceLock::new();
    let read = || {
        let root = Mappings::root();
        let mut weights = [None; 128];
        for (point, weight) in (0_u32..).zip(&mut weights) {
            let others = root.contractions.get(&point);
            let depends = others.into_iter().flatten().any(|other| {
                let mut points = other.prefix.iter().chain(&other.suffix);
                points.all(|&point| point < 128)
            });
            *weight = match root.single(point)? {
                _ if depends => return None,
                [] => None,
                [element] if *element == Element::default() => None,
                [element]
                    if element.primary != 0 && element.secondary == COMMON_SECONDARY << 16 =>
                {
                    Some(*element)
                }
                _ => return None,
            };
        }
        Some(weights)
    };
    WEIGHTS.get_or_init(read).as_ref()
}

/// Compares the weights that `weight` finds in two sequences of elements.
fn compare_level<W: Ord>(
    left: &[Element],
    right: &[Element],
    weight: impl Fn(&Element) -> Option<W>,
) -> Ordering {
    left.iter()
        .filter_map(&weight)
        .cmp(right.iter().filter_map(&weight))
}
