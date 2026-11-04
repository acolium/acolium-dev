//! The four Unicode normalization forms over code points: decomposition, canonical reordering and
//! composition, as UAX #15 specifies them. The tables are in `normalization_data`. Hangul syllables
//! are decomposed and composed by arithmetic. A lone surrogate is a code point of its own, which
//! has no decomposition and so passes through unchanged.

use crate::normalization_data::{
    CANONICAL_DECOMPOSITIONS, COMBINING_CLASSES, COMPATIBILITY_DECOMPOSITIONS, COMPOSITIONS,
};

const SYLLABLE_BASE: u32 = 0xAC00;
const LEADING_BASE: u32 = 0x1100;
const VOWEL_BASE: u32 = 0x1161;
const TRAILING_BASE: u32 = 0x11A7;
const LEADING_COUNT: u32 = 19;
const VOWEL_COUNT: u32 = 21;
const TRAILING_COUNT: u32 = 28;
const SYLLABLE_COUNT: u32 = LEADING_COUNT * VOWEL_COUNT * TRAILING_COUNT;

/// A normalization form, named as `String.prototype.normalize` names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Form {
    Nfc,
    Nfd,
    Nfkc,
    Nfkd,
}

impl Form {
    /// The form with this name, or `None` for any other string.
    pub(crate) fn parse(name: &str) -> Option<Form> {
        match name {
            "NFC" => Some(Form::Nfc),
            "NFD" => Some(Form::Nfd),
            "NFKC" => Some(Form::Nfkc),
            "NFKD" => Some(Form::Nfkd),
            _ => None,
        }
    }

    fn composes(self) -> bool {
        matches!(self, Form::Nfc | Form::Nfkc)
    }

    fn compatibility(self) -> bool {
        matches!(self, Form::Nfkc | Form::Nfkd)
    }
}

/// The normalized form of `units`, a UTF-16 string.
pub(crate) fn normalize(units: &[u16], form: Form) -> Vec<u16> {
    let mut characters = Vec::with_capacity(units.len());
    let mut index = 0;
    while index < units.len() {
        let unit = u32::from(units[index]);
        match units.get(index + 1) {
            Some(&low) if (0xD800..0xDC00).contains(&unit) && (0xDC00..0xE000).contains(&low) => {
                characters.push(0x10000 + ((unit - 0xD800) << 10) + (u32::from(low) - 0xDC00));
                index += 2;
            }
            _ => {
                characters.push(unit);
                index += 1;
            }
        }
    }
    let mut decomposed = Vec::with_capacity(characters.len());
    for character in characters {
        decompose(character, form.compatibility(), &mut decomposed);
    }
    reorder(&mut decomposed);
    let normalized = if form.composes() {
        compose(&decomposed)
    } else {
        decomposed
    };
    let mut out = Vec::with_capacity(normalized.len());
    for character in normalized {
        if character < 0x10000 {
            out.push(character as u16);
        } else {
            let offset = character - 0x10000;
            out.push(0xD800 + (offset >> 10) as u16);
            out.push(0xDC00 + (offset & 0x3FF) as u16);
        }
    }
    out
}

/// The single-level mapping of `character` in one of the sorted tables.
fn lookup(table: &'static [(u32, &'static [u32])], character: u32) -> Option<&'static [u32]> {
    table
        .binary_search_by_key(&character, |&(code_point, _)| code_point)
        .ok()
        .map(|index| table[index].1)
}

/// Appends the full decomposition of `character`, compatibility mappings included when `compat`.
fn decompose(character: u32, compat: bool, out: &mut Vec<u32>) {
    if (SYLLABLE_BASE..SYLLABLE_BASE + SYLLABLE_COUNT).contains(&character) {
        let index = character - SYLLABLE_BASE;
        let leading = LEADING_BASE + index / (VOWEL_COUNT * TRAILING_COUNT);
        let vowel = VOWEL_BASE + (index % (VOWEL_COUNT * TRAILING_COUNT)) / TRAILING_COUNT;
        let trailing = TRAILING_BASE + index % TRAILING_COUNT;
        out.push(leading);
        out.push(vowel);
        if trailing != TRAILING_BASE {
            out.push(trailing);
        }
        return;
    }
    let mapping = if compat {
        lookup(COMPATIBILITY_DECOMPOSITIONS, character)
            .or_else(|| lookup(CANONICAL_DECOMPOSITIONS, character))
    } else {
        lookup(CANONICAL_DECOMPOSITIONS, character)
    };
    match mapping {
        Some(parts) => {
            for &part in parts {
                decompose(part, compat, out);
            }
        }
        None => out.push(character),
    }
}

/// The canonical combining class of `character`, which is zero for a starter.
fn combining_class(character: u32) -> u8 {
    COMBINING_CLASSES
        .binary_search_by_key(&character, |&(code_point, _)| code_point)
        .map_or(0, |index| COMBINING_CLASSES[index].1)
}

/// Canonical ordering: each run of non-starters is sorted by combining class, stably.
fn reorder(characters: &mut [u32]) {
    for index in 1..characters.len() {
        let class = combining_class(characters[index]);
        if class == 0 {
            continue;
        }
        let mut position = index;
        while position > 0 && combining_class(characters[position - 1]) > class {
            characters.swap(position - 1, position);
            position -= 1;
        }
    }
}

/// The primary composite of two characters, the Hangul syllable of a jamo pair included.
fn compose_pair(first: u32, second: u32) -> Option<u32> {
    if (LEADING_BASE..LEADING_BASE + LEADING_COUNT).contains(&first)
        && (VOWEL_BASE..VOWEL_BASE + VOWEL_COUNT).contains(&second)
    {
        let leading = first - LEADING_BASE;
        let vowel = second - VOWEL_BASE;
        return Some(SYLLABLE_BASE + (leading * VOWEL_COUNT + vowel) * TRAILING_COUNT);
    }
    if (SYLLABLE_BASE..SYLLABLE_BASE + SYLLABLE_COUNT).contains(&first)
        && (first - SYLLABLE_BASE).is_multiple_of(TRAILING_COUNT)
        && (TRAILING_BASE + 1..TRAILING_BASE + TRAILING_COUNT).contains(&second)
    {
        return Some(first + second - TRAILING_BASE);
    }
    COMPOSITIONS
        .binary_search_by_key(&(first, second), |&(a, b, _)| (a, b))
        .ok()
        .map(|index| COMPOSITIONS[index].2)
}

/// Canonical composition: each character that is not blocked from its starter combines with it.
fn compose(characters: &[u32]) -> Vec<u32> {
    let mut out: Vec<u32> = Vec::with_capacity(characters.len());
    let mut starter: Option<usize> = None;
    let mut last_class: u8 = 0;
    for &character in characters {
        let class = combining_class(character);
        if let Some(index) = starter {
            let adjacent = index + 1 == out.len();
            let blocked = !adjacent && (last_class == 0 || last_class >= class);
            if !blocked {
                if let Some(composite) = compose_pair(out[index], character) {
                    out[index] = composite;
                    continue;
                }
            }
        }
        if class == 0 {
            starter = Some(out.len());
        }
        out.push(character);
        last_class = class;
    }
    out
}
